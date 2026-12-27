"""Promote source-support cards into brand-new converted model cards.

`promote_source_duplicates.py` handles the case where a converted model card
already owns the source-support identity: it embeds the source card as
`source_support_provenance` and publishes a metadata-only model revision.

This tool handles the missing predecessor case.  The selected identities exist
only as active source-support cards and are absent from the target model pack.
Under the shared importer lock it:

  1. begin    -> validate the exact source cards and the supplied new-model
                 catalog, write the immutable reduced source-support revision,
                 journal every previous/reduced pin, and switch the source
                 pointer first;
  2. prepare  -> run the canonical `asset_import.prepare --merge-existing` on
                 the target pack (the collision is now gone), then add the full
                 source card to each new model card as
                 `source_support_provenance` and repin the stage;
  3. publish  -> scripts/assets/publish_assets.py, which delegates to the
                 canonical importer `apply`;
  4. finalize -> re-verify the exact journaled final revision/details and the
                 logical model hash (including ORPVLT1 storage), then commit.

No purchased source byte, preview, package, licence or existing model is
deleted or rewritten.  A failed transaction is recovered through the journal:
before the model revision is applied the previous source pointer is restored;
after it is applied the same publication is finalized instead.  Large shared
source archives are existence/size checked and are not rehashed by default.

The whole source-first/model-second sequence is owned by one retained sequence
lock until finalize or recover.  Each mutating step holds the canonical import
lock while it re-reads the journaled model inputs and the complete source
identity.  If a concurrent writer has advanced the source catalog before
publication, recovery composes the selected cards back into that catalog instead
of replacing it.  A concurrent model publication is never adopted: finalize and
recover require the exact `final_revision` and `final_details_sha256` recorded
by prepare.  When the model registry advances while no stage was ever prepared,
recover still restores the selected source cards, but only after proving the
concurrent revision did not create one of them; that foreign revision is
recorded in the journal, never attributed to this promotion. A sequence lock
belonging to a different transaction is never automatically reclaimed; that
transaction must be recovered or finalized separately.

The tool reads only the target model pack and the active source-support catalog
for selection.  The canonical importer still performs its contractual read-only
identity checks over the global registry when it prepares or applies a stage;
that global check is not used to discover work in other packs.
"""
from __future__ import annotations

import argparse
import base64
import copy
import json
import os
import re
from datetime import date, datetime, timezone
from pathlib import Path
import sys
import uuid

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import promote_source_duplicates as promote  # noqa: E402

model_import = promote.model_import
support_import = promote.support_import

MODE = "source-support-to-new-model-cards"
VERSION = "1.0.0"
ARCHIVE_REHASH_LIMIT = 256 * 1024 * 1024
SEQUENCE_LOCK_REL = Path("metadata/asset-source-support-promotion.lock")
SEQUENCE_LOCK_SCHEMA = "openrpg.source-support-promotion-sequence.v1"


def _pid_alive(pid):
    """Report whether a PID is still running without terminating it on Windows."""
    if pid == os.getpid():
        return True
    if os.name == "nt":
        # os.kill(pid, 0) terminates the process on Windows. Only request
        # synchronization; inaccessible or ambiguous processes count as alive.
        import ctypes
        from ctypes import wintypes

        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.OpenProcess.argtypes = (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
        kernel.OpenProcess.restype = wintypes.HANDLE
        kernel.WaitForSingleObject.argtypes = (wintypes.HANDLE, wintypes.DWORD)
        kernel.WaitForSingleObject.restype = wintypes.DWORD
        kernel.CloseHandle.argtypes = (wintypes.HANDLE,)
        kernel.CloseHandle.restype = wintypes.BOOL
        handle = kernel.OpenProcess(0x00100000, False, pid)  # SYNCHRONIZE
        if not handle:
            return ctypes.get_last_error() != 87  # ERROR_INVALID_PARAMETER: no such PID
        try:
            return kernel.WaitForSingleObject(handle, 0) != 0  # WAIT_OBJECT_0 means exited
        finally:
            kernel.CloseHandle(handle)
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    except OSError:
        return False
    return True


def _sequence_lock_path(vault):
    path = model_import.under(vault, Path(vault) / SEQUENCE_LOCK_REL)
    if not path.is_relative_to((Path(vault) / "metadata").resolve()):
        raise ValueError("Sequence lock must be inside Vault metadata")
    return path


def _read_sequence_lock(path):
    raw = path.read_bytes()
    if len(raw) > 64 * 1024:
        raise ValueError("Sequence lock record is oversized")
    record = json.loads(raw)
    if (not isinstance(record, dict) or record.get("schema") != SEQUENCE_LOCK_SCHEMA
            or not isinstance(record.get("transaction"), str)
            or not isinstance(record.get("pid"), int) or record["pid"] <= 0):
        raise ValueError("Sequence lock record is invalid")
    return record


def _sequence_lock_record(transaction, pack_id, phase, journal=None):
    record = {
        "schema": SEQUENCE_LOCK_SCHEMA,
        "transaction": transaction,
        "pack_id": pack_id,
        "pid": os.getpid(),
        "phase": phase,
        "created_utc": utc_now(),
    }
    if journal is not None:
        record["journal"] = journal
    return record


def _write_sequence_lock(path, record):
    raw = support_import.canonical_json(record)
    with path.open("xb") as stream:
        stream.write(raw)
        stream.flush()
        os.fsync(stream.fileno())
    if path.read_bytes() != raw:
        raise ValueError("Sequence lock readback mismatch")


def _replace_sequence_lock(path, record):
    raw = support_import.canonical_json(record)
    temp = path.with_name(path.name + f".adopt-{uuid.uuid4().hex}")
    try:
        with temp.open("xb") as stream:
            stream.write(raw)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temp, path)
    finally:
        if temp.exists():
            temp.unlink()
    current = _read_sequence_lock(path)
    if (current.get("transaction") != record["transaction"]
            or current.get("pid") != record["pid"]):
        raise ValueError("Sequence lock changed during acquisition")


def _journal_owner(path, transaction):
    """Return (path, record) when the file is the given transaction's journal."""
    try:
        if path.stat().st_size > 64 * 1024 * 1024:
            return None
        raw = path.read_bytes()
    except OSError:
        return None
    if transaction.encode("utf-8", "surrogatepass") not in raw:
        return None
    try:
        record = json.loads(raw)
    except ValueError:
        return None
    if (isinstance(record, dict)
            and record.get("schema") == promote.JOURNAL_SCHEMA
            and record.get("mode") == MODE
            and record.get("transaction") == transaction):
        return path, record
    return None


def _journal_search_paths(vault, limit=2048):
    """Yield bounded, conventional journal locations without scanning payloads."""
    metadata = (vault / "metadata").resolve()
    seen = set()
    count = 0
    promotions = metadata / "promotions"
    if promotions.is_dir():
        for path in sorted(promotions.rglob("*.json")):
            if count >= limit:
                return
            if path.is_file() and path not in seen:
                seen.add(path)
                count += 1
                yield path
    for path in sorted(metadata.glob("*.json")):
        if count >= limit:
            return
        if path.is_file() and path not in seen:
            seen.add(path)
            count += 1
            yield path


def _abandoned_sequence(vault, lock_record):
    """Classify a dead owner's sequence without resuming or mutating it."""
    transaction = lock_record["transaction"]
    recorded = lock_record.get("journal")
    found = None
    if recorded is not None:
        if not isinstance(recorded, str) or not recorded:
            raise ValueError("Sequence lock journal reference is invalid")
        try:
            journal = support_import.safe_relative(vault, recorded, "sequence lock journal")
        except ValueError as error:
            raise ValueError("Sequence lock journal escapes the Vault: " + recorded) from error
        if not journal.is_relative_to((vault / "metadata").resolve()):
            raise ValueError("Sequence lock journal must be inside Vault metadata")
        if journal.exists():
            found = _journal_owner(journal, transaction)
            if found is None:
                raise ValueError("Sequence lock names a journal that is not its own: " + recorded)
        elif lock_record.get("phase") not in (None, "begin"):
            # The journal is written before the source pointer is swapped. A
            # later phase without its journal cannot be classified safely.
            raise ValueError(
                "Sequence lock phase " + str(lock_record.get("phase"))
                + " has no journal to inspect: " + recorded
            )
    if found is None:
        for candidate in _journal_search_paths(vault):
            found = _journal_owner(candidate, transaction)
            if found is not None:
                break
    if found is None:
        # begin journals the swap before performing it: no journal means no
        # source pointer was ever switched by that transaction.
        return {"unfinished": False, "journal": None, "state": None}
    path, record = found
    state = record.get("state")
    reference = path.relative_to(vault).as_posix()
    if state in ("committed", "source_cards_restored"):
        return {"unfinished": False, "journal": reference, "state": state}
    if state in ("prepared", "source_cards_removed_model_not_yet_published"):
        return {"unfinished": True, "journal": reference, "state": state}
    raise ValueError("Sequence lock journal has an unknown state: " + str(state))


def _ensure_sequence_lock(vault, transaction, pack_id, phase, journal_path=None):
    """Hold one source-support promotion sequence for its whole transaction.

    The canonical import lock only covers individual publication steps. This
    record keeps the source-first/model-second sequence owned by one transaction
    until finalize or recover, and lets a later process resume only after the
    previous owner is proven dead. A lock belonging to another transaction is
    never automatically reclaimed; recover that transaction explicitly.
    """
    path = _sequence_lock_path(vault)
    reference = None
    if journal_path is not None:
        journal_path = Path(journal_path).resolve()
        if not journal_path.is_relative_to(vault):
            raise ValueError("Sequence journal must be inside the Vault")
        reference = journal_path.relative_to(vault).as_posix()
    wanted = _sequence_lock_record(transaction, pack_id, phase, reference)
    for _attempt in range(2):
        try:
            existing = _read_sequence_lock(path)
        except FileNotFoundError:
            try:
                _write_sequence_lock(path, wanted)
            except FileExistsError:
                continue
            return
        if (existing.get("transaction") == transaction
                and existing.get("pack_id") == pack_id):
            if existing.get("pid") == os.getpid():
                return
            if _pid_alive(existing["pid"]):
                raise ValueError(
                    "Source-support promotion sequence is held by another process: "
                    + str(existing["pid"])
                )
            wanted["adopted_from_pid"] = existing["pid"]
        else:
            if _pid_alive(existing["pid"]):
                raise ValueError(
                    "Another source-support promotion sequence is active: "
                    + str(existing.get("transaction"))
                )
            raise ValueError(
                "A different source-support sequence left a lock; recover or "
                "finalize its own journal before beginning another promotion: "
                + str(existing.get("transaction"))
            )
        _replace_sequence_lock(path, wanted)
        return
    raise ValueError("Source-support promotion sequence changed during acquisition")


def _release_sequence_lock(vault, transaction):
    path = _sequence_lock_path(vault)
    try:
        existing = _read_sequence_lock(path)
    except FileNotFoundError:
        return False
    if existing.get("transaction") != transaction:
        raise ValueError("Sequence lock belongs to another promotion transaction")
    path.unlink()
    return True


def preserved_source_aliases(card):
    """Retain only aliases proven to be the very same source and identity."""
    def counterpart(ident):
        return re.sub(r"\.variant-[0-9a-fA-F]+\.", ".", ident, count=1)
    result = []
    for alias in card.get("consolidated_sources", []):
        original = alias.get("original_detail", {})
        retired = alias.get("retired_id")
        if (not isinstance(retired, str) or original.get("id") != retired
                or counterpart(retired) != counterpart(card["id"])
                or any(original.get(key) != card.get(key) for key in
                       ("source_sha256", "source_meta_sha256", "source_guid", "license"))
                or original.get("availability") != "source_support"
                or alias.get("preserve_distinct_preview") is not True
                or alias.get("source_variation") not in (None, {"kind": "converted_counterpart"})):
            raise ValueError("Nested source alias cannot be safely preserved: " + str(retired))
        preserved = copy.deepcopy(alias)
        preserved["source_variation"] = {"kind": "converted_counterpart"}
        result.append(preserved)
    return result


def utc_now():
    return datetime.now(timezone.utc).isoformat()


def digest_bytes(raw):
    return promote.digest(raw)


def safe_vault_path(vault, raw, label, *, must_exist=False):
    """Resolve one explicit path and require it to stay inside the Vault."""
    path = model_import.under(vault, Path(raw))
    if must_exist and not path.exists():
        raise ValueError(label + " does not exist: " + str(path))
    return path


def safe_new_path(vault, raw, label):
    path = model_import.under(vault, Path(raw))
    if path.exists():
        raise ValueError(label + " already exists: " + str(path))
    return path


def load_target_state(vault, pack_id):
    """Read the target pack and source-support catalog without scanning packs."""
    model_import.safe_id(pack_id)
    lock_owner = support_import.publication_lock_owner(vault)
    try:
        pack = promote.current_pack(vault, pack_id)
    except KeyError as error:
        raise ValueError("Pack not indexed: " + pack_id) from error
    support_registry_path = vault / support_import.REGISTRY_REL
    support_registry_raw = support_registry_path.read_bytes()
    support_registry = json.loads(support_registry_raw)
    if support_registry.get("schema_version") != 1:
        raise ValueError("Unsupported source-support registry schema")
    catalog_path = support_import.safe_relative(
        vault, support_import.require(support_registry, "path"), "source-support catalog"
    )
    catalog_raw = catalog_path.read_bytes()
    catalog_sha = digest_bytes(catalog_raw)
    if catalog_sha != support_registry.get("sha256") or catalog_sha != support_registry.get("revision"):
        raise ValueError("Active source-support catalog hash differs")
    catalog = json.loads(catalog_raw)
    if catalog.get("schema_version") != 1 or not isinstance(catalog.get("assets"), list):
        raise ValueError("Unsupported source-support catalog schema")
    target_cards = {}
    for card in pack["details"].get("assets", []):
        ident = support_import.require(card, "id")
        if ident in target_cards:
            raise ValueError("Duplicate model identity in target pack: " + ident)
        target_cards[ident] = card
    model_ids = set(target_cards)
    for card in target_cards.values():
        for key in ("consolidated_variants", "consolidated_sources"):
            aliases = card.get(key, [])
            if not isinstance(aliases, list):
                raise ValueError("Invalid consolidated references: " + card["id"])
            for alias in aliases:
                retired = alias.get("retired_id") if isinstance(alias, dict) else None
                if not isinstance(retired, str) or not retired:
                    raise ValueError("Invalid consolidated retired identity: " + card["id"])
                model_ids.add(retired)
    source_cards = {}
    for card in catalog["assets"]:
        ident = support_import.require(card, "id")
        if ident in source_cards:
            raise ValueError("Duplicate source-support identity: " + ident)
        source_cards[ident] = card
    if support_import.publication_lock_owner(vault) != lock_owner:
        raise ValueError("Asset publication changed during the read; retry")
    if model_import.index_path(vault).read_bytes() != pack["registry_raw"]:
        raise ValueError("Asset registry changed during the read; retry")
    if support_registry_path.read_bytes() != support_registry_raw:
        raise ValueError("Source-support registry changed during the read; retry")
    return {
        "pack": pack,
        "target_cards": target_cards,
        "model_ids": model_ids,
        "source_cards": source_cards,
        "catalog_path": catalog_path,
        "catalog_raw": catalog_raw,
        "catalog": catalog,
        "support_registry_path": support_registry_path,
        "support_registry_raw": support_registry_raw,
        "support_registry": support_registry,
        "asset_registry_raw": pack["registry_raw"],
    }


def _hash_file_once(vault, card, path_key, hash_key, limit, caches, label):
    path = support_import.safe_relative(vault, support_import.require(card, path_key), path_key)
    expected = support_import.require(card, hash_key)
    if not support_import.valid_hash(expected) or not path.is_file() or path.stat().st_size > limit:
        raise ValueError("missing/oversized/invalid " + label + ": " + card["id"])
    if path not in caches:
        caches[path] = promote.sha_file(path)
    if caches[path] != expected:
        raise ValueError("hash mismatch for " + label + ": " + card["id"])
    return path


def _check_archive(vault, card, caches):
    archive = support_import.safe_relative(
        vault, support_import.require(card, "source_archive"), "source_archive"
    )
    expected = support_import.require(card, "source_archive_sha256")
    if not support_import.valid_hash(expected) or not archive.is_file():
        raise ValueError("archive missing/invalid: " + card["id"])
    declared = card.get("source_archive_bytes")
    if declared is not None and archive.stat().st_size != declared:
        raise ValueError("archive size mismatch: " + card["id"])
    verified = False
    if archive.stat().st_size <= ARCHIVE_REHASH_LIMIT:
        if archive not in caches:
            caches[archive] = promote.sha_file(archive)
        if caches[archive] != expected:
            raise ValueError("archive hash mismatch: " + card["id"])
        verified = True
    return archive, verified


def validate_source_card(vault, pack_id, card, model_ids, caches):
    """Validate one selected card with the importer's source-support contract."""
    ident = support_import.require(card, "id")
    preserved_source_aliases(card)
    if not isinstance(ident, str) or not ident.startswith(pack_id + "."):
        raise ValueError("ID outside pack: " + str(ident))
    if ident in model_ids:
        raise ValueError("Source-support ID collides with converted model: " + ident)
    if card.get("pack_id") != pack_id:
        raise ValueError("Source card belongs to another pack: " + ident)
    if card.get("availability") != "source_support":
        raise ValueError("invalid availability: " + ident)
    if card.get("private_only") is not True or not isinstance(card.get("license"), str):
        raise ValueError("missing private license metadata: " + ident)
    for field in ("names", "descriptions", "taxonomy", "readiness"):
        if not isinstance(card.get(field), dict):
            raise ValueError("invalid " + field + ": " + ident)
    readiness = card["readiness"]
    if readiness.get("source_preserved") is not True or readiness.get("metadata_ready") is not True:
        raise ValueError("source-support readiness incomplete: " + ident)
    if readiness.get("converted") is not False or readiness.get("studio_visible") is not True:
        raise ValueError("source-support must be visible and unconverted: " + ident)
    tags = card.get("tags")
    if not isinstance(tags, list) or "source-support" not in tags or "not-placeable" not in tags:
        raise ValueError("source-support tags incomplete: " + ident)
    _hash_file_once(vault, card, "source_file", "source_sha256",
                    support_import.MAX_SOURCE, caches, "source_file")
    _hash_file_once(vault, card, "source_meta_file", "source_meta_sha256",
                    support_import.MAX_JSON, caches, "source_meta_file")
    preview = card.get("preview")
    preview_hash = card.get("preview_sha256")
    if (preview is None) != (preview_hash is None):
        raise ValueError("incomplete preview pair: " + ident)
    if preview is not None:
        _hash_file_once(vault, card, "preview", "preview_sha256",
                        support_import.MAX_PREVIEW, caches, "preview")
    archive, archive_verified = _check_archive(vault, card, caches)
    aliases = card.get("consolidated_sources", [])
    if not isinstance(aliases, list):
        raise ValueError("invalid consolidated source aliases: " + ident)
    nested = []
    for alias in aliases:
        original = alias.get("original_detail") if isinstance(alias, dict) else None
        if not isinstance(original, dict):
            raise ValueError("invalid consolidated source alias: " + ident)
        retired = alias.get("retired_id")
        if retired != original.get("id") or not isinstance(retired, str):
            raise ValueError("invalid consolidated source identity: " + ident)
        if retired in model_ids or retired == ident:
            raise ValueError("nested source alias collides with an active identity: " + retired)
        if original.get("availability") != "source_support" or original.get("private_only") is not True:
            raise ValueError("nested source alias is not a private source: " + retired)
        if original.get("consolidated_sources") is not None:
            raise ValueError("nested source alias is itself consolidated: " + retired)
        if isinstance(original.get("source_file"), str):
            source = support_import.safe_relative(vault, original["source_file"], "nested source_file")
            if not source.is_file() or promote.sha_file(source) != original.get("source_sha256"):
                raise ValueError("nested source prefab missing or changed: " + retired)
        if isinstance(original.get("source_meta_file"), str):
            meta = support_import.safe_relative(vault, original["source_meta_file"], "nested source_meta_file")
            if not meta.is_file() or promote.sha_file(meta) != original.get("source_meta_sha256"):
                raise ValueError("nested source metadata missing or changed: " + retired)
        nested_preview = original.get("preview")
        if (nested_preview is None) != (original.get("preview_sha256") is None):
            raise ValueError("incomplete nested preview pair: " + retired)
        if nested_preview is not None:
            _hash_file_once(vault, original, "preview", "preview_sha256",
                            support_import.MAX_PREVIEW, caches, "nested preview")
        _check_archive(vault, original, caches)
        nested.append(retired)
    return {
        "id": ident,
        "pack_id": card["pack_id"],
        "license": card["license"],
        "source_file": card["source_file"],
        "source_sha256": card["source_sha256"],
        "source_meta_file": card["source_meta_file"],
        "source_meta_sha256": card["source_meta_sha256"],
        "preview": card.get("preview"),
        "preview_sha256": card.get("preview_sha256"),
        "source_archive": card["source_archive"],
        "source_archive_bytes": card["source_archive_bytes"],
        "source_archive_sha256": card["source_archive_sha256"],
        "archive_hashed": archive_verified,
        "archive_path": str(archive.resolve()),
        "nested_source_aliases": nested,
    }


def _normalized_path(value):
    if not isinstance(value, str):
        return None
    return value.replace("\\", "/").casefold()


def _source_paths(card):
    paths = set()
    for key in ("source_asset_path", "source_file"):
        value = _normalized_path(card.get(key))
        if value:
            paths.add(value)
    return paths


def _source_mesh_hashes(card):
    hashes = set()
    components = card.get("source_components", [])
    if isinstance(components, list):
        for component in components:
            if isinstance(component, dict) and isinstance(component.get("mesh_sha256"), str):
                hashes.add(component["mesh_sha256"].lower())
    return hashes


def validate_model_inputs(vault, pack_id, ids, source_cards,
                          catalog_path, annotations_path, validation_path):
    """Validate the new model catalog before any source card is removed."""
    catalog_file = model_import.read_under(vault, catalog_path)
    annotations_file = model_import.read_under(vault, annotations_path)
    validation_file = model_import.read_under(vault, validation_path)
    for label, path in (("catalog", catalog_file), ("annotations", annotations_file),
                        ("validation", validation_file)):
        if not path.is_file():
            raise ValueError(label + " does not exist: " + str(path))
    catalog_raw = catalog_file.read_bytes()
    annotations_raw = annotations_file.read_bytes()
    validation_raw = validation_file.read_bytes()
    catalog = json.loads(catalog_raw)
    annotations = json.loads(annotations_raw)
    validation = json.loads(validation_raw)
    if catalog.get("id") != pack_id:
        raise ValueError("New model catalog belongs to another pack")
    license_id = catalog.get("license")
    if not isinstance(license_id, str) or not license_id:
        raise ValueError("New model catalog has no licence")
    assets = catalog.get("assets")
    if not isinstance(assets, list) or not assets:
        raise ValueError("New model catalog has no assets")
    by_id = {}
    for asset in assets:
        ident = model_import.safe_id(asset.get("id"))
        if ident in by_id:
            raise ValueError("Duplicate new model identity: " + ident)
        by_id[ident] = asset
    if set(by_id) != set(ids):
        raise ValueError("New model catalog must contain exactly the selected source IDs")
    if annotations.get("schema_version") != 1 or annotations.get("pack_id") != pack_id:
        raise ValueError("Annotation pack mismatch")
    if set(annotations.get("assets", {})) - set(ids):
        raise ValueError("Annotations contain unknown new model identities")
    reports = {}
    for row in validation.get("reports", []):
        if isinstance(row, dict) and isinstance(row.get("asset_id"), str):
            if row["asset_id"] in reports:
                raise ValueError("Duplicate validation report: " + row["asset_id"])
            reports[row["asset_id"]] = row
    evidence = {}
    for ident in sorted(ids):
        asset = by_id[ident]
        card = source_cards[ident]
        if "pipeline_lod_binding" in asset:
            raise ValueError("Pipeline LOD binding requires the sealed coexistence publisher: " + ident)
        if asset.get("license", license_id) != license_id:
            raise ValueError("Per-asset licence differs from the catalog licence: " + ident)
        if card["license"] != license_id:
            raise ValueError("Source and model licences differ: " + ident)
        model_ref = asset.get("model")
        if not isinstance(model_ref, str) or not model_ref:
            raise ValueError("Model path missing: " + ident)
        model_path_ref = Path(model_ref)
        if model_path_ref.is_absolute() or any(part in ("..", "") for part in model_path_ref.parts):
            raise ValueError("Studio requires a relative model path inside the catalog: " + ident)
        model_path = model_import.read_under(vault, catalog_file.parent / model_path_ref)
        if not model_path.is_file():
            raise ValueError("Model file missing: " + ident)
        measured = model_import.inspect(model_path)
        physical = promote.sha_file(model_path)
        logical = measured["sha256"]
        if asset.get("sha256") != logical:
            raise ValueError("Declared model hash differs from the measured GLB: " + ident)
        prefab = asset.get("source_prefab")
        if not isinstance(prefab, dict) or prefab.get("sha256") != card["source_sha256"]:
            raise ValueError("Catalog source_prefab pin differs from the source card: " + ident)
        if _normalized_path(prefab.get("path")) not in _source_paths(card):
            raise ValueError("Catalog source_prefab path differs from the source card: " + ident)
        fbx = asset.get("source_fbx")
        if isinstance(fbx, dict):
            fbx = [fbx]
        if fbx is not None:
            if not isinstance(fbx, list):
                raise ValueError("Invalid catalog source_fbx: " + ident)
            pinned_meshes = _source_mesh_hashes(card)
            for row in fbx:
                if not isinstance(row, dict) or not support_import.valid_hash(row.get("sha256")):
                    raise ValueError("Invalid catalog source_fbx pin: " + ident)
                if pinned_meshes and row["sha256"].lower() not in pinned_meshes:
                    raise ValueError("Catalog source_fbx pin differs from the source card: " + ident)
        if (asset.get("source_guid") is not None and card.get("source_guid") is not None
                and asset["source_guid"] != card["source_guid"]):
            raise ValueError("Catalog source GUID differs from the source card: " + ident)
        if (asset.get("lod_level") is not None and card.get("source_lod_level") is not None
                and asset["lod_level"] != card["source_lod_level"]):
            raise ValueError("Catalog LOD level differs from the source card: " + ident)
        report = reports.get(ident)
        if (not report or report.get("sha256") != logical
                or report.get("report", {}).get("issues", {}).get("numErrors") != 0):
            raise ValueError("New model has no passing Khronos report: " + ident)
        evidence[ident] = {
            "model_path": str(model_path.resolve()),
            "model_physical_sha256": physical,
            "model_logical_sha256": logical,
            "model_bytes": model_path.stat().st_size,
            "catalog_asset_sha256": asset["sha256"],
            "source_prefab_path": prefab["path"],
            "source_prefab_sha256": prefab["sha256"],
            "source_fbx_sha256": sorted(row["sha256"].lower() for row in fbx or []),
            "source_guid": card.get("source_guid"),
            "source_lod_level": card.get("source_lod_level"),
        }
    return {
        "catalog": {"path": str(catalog_file.resolve()), "sha256": digest_bytes(catalog_raw)},
        "annotations": {"path": str(annotations_file.resolve()), "sha256": digest_bytes(annotations_raw)},
        "validation": {"path": str(validation_file.resolve()), "sha256": digest_bytes(validation_raw)},
        "license": license_id,
        "evidence": evidence,
    }


def validate_selection(vault, pack_id, ids, state):
    if not isinstance(ids, (list, tuple)) or not ids:
        raise ValueError("At least one source identity is required")
    if len(set(ids)) != len(ids) or not all(isinstance(ident, str) and ident for ident in ids):
        raise ValueError("Source identities must be unique non-empty strings")
    missing = set(ids) - set(state["source_cards"])
    if missing:
        raise ValueError("Selected source card absent from the active catalog: " + ", ".join(sorted(missing)))
    if set(ids) & state["model_ids"]:
        raise ValueError("Selected identity is already a converted model or historical alias")
    caches = {}
    evidence = {}
    nested = {}
    for ident in sorted(ids):
        card = state["source_cards"][ident]
        evidence[ident] = validate_source_card(vault, pack_id, card, state["model_ids"], caches)
        if evidence[ident]["nested_source_aliases"]:
            nested[ident] = evidence[ident]["nested_source_aliases"]
    # The importer's alias contract checks uniqueness, retired IDs and model
    # collisions without reading pack payloads.
    aliases = support_import.source_alias_ids(state["catalog"], state["model_ids"])
    if set(ids) & aliases:
        raise ValueError("A selected source identity is also a nested source alias")
    return evidence, nested, aliases


def _journal_record(vault, pack_id, ids, state, reduced, reduced_raw, revision,
                    pointer_raw, evidence, nested, transaction):
    previous_pointer_raw = state["support_registry_raw"]
    return {
        "schema": promote.JOURNAL_SCHEMA,
        "mode": MODE,
        "tool_version": VERSION,
        "state": "prepared",
        "vault": str(vault),
        "transaction": transaction,
        "owner_pid": os.getpid(),
        "date": date.today().isoformat(),
        "created_utc": utc_now(),
        "pack_id": pack_id,
        "ids": sorted(ids),
        "count": len(ids),
        "previous_source_count": len(state["catalog"]["assets"]),
        "reduced_source_count": len(reduced["assets"]),
        "previous_pointer_b64": base64.b64encode(previous_pointer_raw).decode("ascii"),
        "previous_pointer_sha256": digest_bytes(previous_pointer_raw),
        "previous_catalog_sha256": state["support_registry"]["sha256"],
        "reduced_pointer_b64": base64.b64encode(pointer_raw).decode("ascii"),
        "reduced_pointer_sha256": digest_bytes(pointer_raw),
        "reduced_catalog_sha256": revision,
        "asset_registry_before_sha256": digest_bytes(state["asset_registry_raw"]),
        "model_revision_before": state["pack"]["entry"]["revision"],
        "model_card_count_before": len(state["pack"]["details"]["assets"]),
        "details_before_sha256": digest_bytes(state["pack"]["details_raw"]),
        "profiles_before_sha256": digest_bytes(state["pack"]["profiles_raw"]),
        "evidence": evidence,
        "nested_source_aliases": nested,
        "source_identities": {
            ident: {
                "card": copy.deepcopy(state["source_cards"][ident]),
                "card_sha256": digest_bytes(
                    support_import.canonical_json(state["source_cards"][ident])
                ),
            }
            for ident in sorted(ids)
        },
        "source_archives": {
            ident: {
                "path": row["archive_path"],
                "sha256": row["source_archive_sha256"],
                "bytes": row["source_archive_bytes"],
                "hashed": row["archive_hashed"],
            }
            for ident, row in evidence.items()
        },
        "archive_rehash": (
            "hash_verified_for_archives_under_limit; existence_and_size_only_above_limit"
        ),
        "full_import": False,
        "runtime_qualified": False,
        "qualification": "not_qualified",
    }


def begin(vault, pack_id, ids, catalog_path, annotations_path, validation_path,
          journal_path, record_inputs=None):
    vault = Path(vault).resolve(strict=True)
    journal_path = safe_vault_path(vault, journal_path, "promotion journal")
    if not journal_path.is_relative_to(vault / "metadata"):
        raise ValueError("Promotion journal must be inside Vault metadata")
    if journal_path.exists():
        raise ValueError("Promotion journal already exists")
    transaction = uuid.uuid4().hex
    _ensure_sequence_lock(vault, transaction, pack_id, "begin", journal_path)
    swapped = False
    try:
        with model_import.locked(vault):
            state = load_target_state(vault, pack_id)
            evidence, nested, aliases = validate_selection(vault, pack_id, ids, state)
            model_inputs = record_inputs or validate_model_inputs(
                vault, pack_id, ids, state["source_cards"],
                catalog_path, annotations_path, validation_path,
            )
            reduced, reduced_raw, revision = promote.build_reduced(state, ids)
            support_import.validate_catalog(
                reduced, vault, {pack_id}, state["model_ids"], []
            )
            target = vault / support_import.REVISIONS_REL / revision / "source-support.v1.json"
            promote.write_new(target, reduced_raw)
            pointer = {
                "path": target.relative_to(vault).as_posix(),
                "revision": revision,
                "schema_version": 1,
                "sha256": revision,
            }
            pointer_raw = support_import.canonical_json(pointer)
            record = _journal_record(
                vault, pack_id, ids, state, reduced, reduced_raw, revision,
                pointer_raw, evidence, nested, transaction,
            )
            for ident, model_row in model_inputs["evidence"].items():
                record["evidence"][ident].update(model_row)
            record.update({
                "catalog": model_inputs["catalog"],
                "annotations": model_inputs["annotations"],
                "validation": model_inputs["validation"],
                "license": model_inputs["license"],
                "model_inputs": model_inputs["evidence"],
                "nested_source_aliases_verified": True,
            })
            model_import.atomic(journal_path, record)
            if (state["support_registry_path"].read_bytes() != state["support_registry_raw"]
                    or model_import.index_path(vault).read_bytes() != state["asset_registry_raw"]):
                raise ValueError("A registry changed before the promotion")
            support_import.atomic_write(state["support_registry_path"], pointer_raw)
            swapped = True
            record["state"] = "source_cards_removed_model_not_yet_published"
            record["source_pointer_swapped_utc"] = utc_now()
            model_import.atomic(journal_path, record)
            return record
    except BaseException:
        if not swapped:
            try:
                _release_sequence_lock(vault, transaction)
            except (OSError, ValueError):
                pass
        raise


def _read_journal(vault, journal_path):
    journal_path = safe_vault_path(vault, journal_path, "promotion journal", must_exist=True)
    record = json.loads(journal_path.read_text(encoding="utf-8-sig"))
    if record.get("schema") != promote.JOURNAL_SCHEMA or record.get("mode") != MODE:
        raise ValueError("Promotion journal mismatch")
    if Path(record.get("vault", "")).resolve() != vault:
        raise ValueError("Promotion journal Vault mismatch")
    return journal_path, record


def _previous_catalog(vault, record):
    previous_pointer_raw = base64.b64decode(record["previous_pointer_b64"])
    if digest_bytes(previous_pointer_raw) != record["previous_pointer_sha256"]:
        raise ValueError("Previous source pointer pin mismatch")
    previous = json.loads(previous_pointer_raw)
    path = vault / support_import.safe_relative(vault, previous["path"], "previous source catalog")
    raw = path.read_bytes()
    if digest_bytes(raw) != record["previous_catalog_sha256"]:
        raise ValueError("Previous source catalog changed")
    if digest_bytes(raw) != previous.get("sha256"):
        raise ValueError("Previous source catalog pointer mismatch")
    return json.loads(raw)


def _check_reduced_pointer(vault, record):
    reduced = base64.b64decode(record["reduced_pointer_b64"])
    if digest_bytes(reduced) != record["reduced_pointer_sha256"]:
        raise ValueError("Reduced source pointer pin mismatch")
    pointer_path = vault / support_import.REGISTRY_REL
    if pointer_path.read_bytes() != reduced:
        raise ValueError("Source-support pointer is not the reduced promotion pointer")
    pointer = json.loads(reduced)
    catalog_path = vault / support_import.safe_relative(vault, pointer["path"], "reduced catalog")
    raw = catalog_path.read_bytes()
    if digest_bytes(raw) != record["reduced_catalog_sha256"]:
        raise ValueError("Reduced source catalog changed")
    return pointer, catalog_path, json.loads(raw)


def _check_model_registry(vault, record):
    current = model_import.index_path(vault).read_bytes()
    if digest_bytes(current) != record["asset_registry_before_sha256"]:
        raise ValueError("Model registry changed since the promotion began")
    pack = promote.current_pack(vault, record["pack_id"])
    if pack["entry"]["revision"] != record["model_revision_before"]:
        raise ValueError("Target model revision changed since the promotion began")
    if digest_bytes(pack["details_raw"]) != record["details_before_sha256"]:
        raise ValueError("Target model details changed since the promotion began")
    if digest_bytes(pack["profiles_raw"]) != record["profiles_before_sha256"]:
        raise ValueError("Target model profiles changed since the promotion began")
    return pack


def _pinned_hash(record, key):
    value = record.get(key)
    if not isinstance(value, str) or not support_import.valid_hash(value):
        raise ValueError("Journal has no exact " + key)
    return value


def _verify_model_inputs(vault, record):
    """Re-read every model input at its journaled path and exact hash."""
    result = {}
    for key in ("catalog", "annotations", "validation"):
        entry = record.get(key)
        if (not isinstance(entry, dict) or not isinstance(entry.get("path"), str)
                or not support_import.valid_hash(entry.get("sha256"))):
            raise ValueError("Journal has no pinned " + key)
        path = model_import.read_under(vault, Path(entry["path"]))
        if not path.is_file():
            raise ValueError(key + " does not exist: " + str(path))
        raw = path.read_bytes()
        if digest_bytes(raw) != entry["sha256"]:
            raise ValueError(key + " changed since it was journaled")
        result[key] = path
    return result


def _verify_model_files(record):
    for ident, evidence in record.get("model_inputs", {}).items():
        path = Path(evidence.get("model_path", ""))
        if not path.is_file() or model_import.file_hash(path) != evidence.get("model_logical_sha256"):
            raise ValueError("New model changed since it was journaled: " + ident)


def _pinned_source_cards(record, previous_catalog):
    """Require the complete, byte-exact source identity journaled by begin."""
    pinned = record.get("source_identities")
    if not isinstance(pinned, dict):
        raise ValueError("Journal has no complete source identities")
    by_id = {card["id"]: card for card in previous_catalog.get("assets", [])}
    cards = {}
    for ident in record["ids"]:
        entry = pinned.get(ident)
        if not isinstance(entry, dict) or not isinstance(entry.get("card"), dict):
            raise ValueError("Journal has no complete source identity: " + ident)
        card = by_id.get(ident)
        if card is None:
            raise ValueError("Source card missing from the pinned previous catalog: " + ident)
        if digest_bytes(support_import.canonical_json(card)) != entry.get("card_sha256"):
            raise ValueError("Pinned source identity changed: " + ident)
        if card != entry["card"]:
            raise ValueError("Pinned source identity differs from the journal: " + ident)
        cards[ident] = card
    return cards


def _provenance_map(pack):
    result = {}
    for card in pack["details"].get("assets", []):
        if card.get("source_support_provenance") is not None:
            result[card["id"]] = card["source_support_provenance"]
    return result


def _verify_provenance_preserved(provenance_before, detail_by_id):
    for ident, provenance in provenance_before.items():
        card = detail_by_id.get(ident)
        if card is None or card.get("source_support_provenance") != provenance:
            raise ValueError(
                "Generic reimport would discard source-support provenance: " + ident
            )


def _active_source_catalog(vault):
    pointer_path = vault / support_import.REGISTRY_REL
    pointer_raw = pointer_path.read_bytes()
    pointer = json.loads(pointer_raw)
    if not isinstance(pointer, dict) or pointer.get("schema_version") != 1:
        raise ValueError("Invalid active source-support pointer")
    catalog_path = vault / support_import.safe_relative(
        vault, support_import.require(pointer, "path"), "active source catalog"
    )
    catalog_raw = catalog_path.read_bytes()
    catalog_sha = digest_bytes(catalog_raw)
    if catalog_sha != pointer.get("sha256") or catalog_sha != pointer.get("revision"):
        raise ValueError("Active source-support catalog hash differs")
    catalog = json.loads(catalog_raw)
    if catalog.get("schema_version") != 1 or not isinstance(catalog.get("assets"), list):
        raise ValueError("Unsupported active source-support catalog")
    return pointer_raw, catalog_path, catalog_raw, catalog


def _compose_restored_catalog(vault, record, current_pointer_raw):
    """Restore selected source cards without discarding a concurrent catalog.

    A concurrent writer can legitimately build a new source revision on top of
    the reduced catalog. Replacing its pointer with the old one would lose that
    work; this composes the selected cards back into the active catalog instead.
    """
    pointer = json.loads(current_pointer_raw)
    catalog_path = vault / support_import.safe_relative(
        vault, support_import.require(pointer, "path"), "active source catalog"
    )
    catalog_raw = catalog_path.read_bytes()
    catalog_sha = digest_bytes(catalog_raw)
    if catalog_sha != pointer.get("sha256") or catalog_sha != pointer.get("revision"):
        raise ValueError("Active source-support catalog hash differs")
    catalog = json.loads(catalog_raw)
    if catalog.get("schema_version") != 1 or not isinstance(catalog.get("assets"), list):
        raise ValueError("Unsupported active source-support catalog")
    pinned = record.get("source_identities") or {}
    by_id = {}
    for card in catalog["assets"]:
        ident = support_import.require(card, "id")
        if ident in by_id:
            raise ValueError("Duplicate active source-support identity: " + ident)
        by_id[ident] = card
    restored = dict(catalog)
    restored["assets"] = list(catalog["assets"])
    for ident in record["ids"]:
        expected = pinned.get(ident, {}).get("card")
        if not isinstance(expected, dict):
            raise ValueError("Journal has no complete source identity: " + ident)
        current = by_id.get(ident)
        if current is not None:
            if current != expected:
                raise ValueError(
                    "A concurrent source catalog re-created a different selected identity: " + ident
                )
            continue
        restored["assets"].append(copy.deepcopy(expected))
    restored["assets"].sort(key=lambda card: card["id"])
    global_state = support_import.load_state(vault)
    support_import.validate_catalog(
        restored, vault, global_state["packs"], global_state["model_ids"], set(record["ids"])
    )
    raw = support_import.canonical_json(restored)
    revision = digest_bytes(raw)
    target = vault / support_import.REVISIONS_REL / revision / "source-support.v1.json"
    promote.write_new(target, raw)
    new_pointer = {
        "path": target.relative_to(vault).as_posix(),
        "revision": revision,
        "schema_version": 1,
        "sha256": revision,
    }
    new_pointer_raw = support_import.canonical_json(new_pointer)
    support_import.atomic_write(vault / support_import.REGISTRY_REL, new_pointer_raw)
    return new_pointer_raw, revision


def _verify_published_exact(vault, record):
    """Verify the active publication is exactly the journaled final stage."""
    final_revision = _pinned_hash(record, "final_revision")
    final_details = _pinned_hash(record, "final_details_sha256")
    final_profiles = _pinned_hash(record, "final_profiles_sha256")
    registry = model_import.registry(vault)
    entry = registry.get("packs", {}).get(record["pack_id"])
    if not isinstance(entry, dict):
        raise ValueError("Pack missing from the active registry")
    if entry.get("revision") != final_revision:
        raise ValueError(
            "Published model revision is not this promotion's final stage; "
            "refusing a concurrent publication"
        )
    root = vault / entry["path"]
    details_raw = (root / "details.v1.json").read_bytes()
    profiles_raw = (root / "profiles.v1.json").read_bytes()
    if digest_bytes(details_raw) != entry["files"]["details.v1.json"]:
        raise ValueError("Published details hash differs")
    if digest_bytes(profiles_raw) != entry["files"]["profiles.v1.json"]:
        raise ValueError("Published profiles hash differs")
    if digest_bytes(details_raw) != final_details:
        raise ValueError("Published details differ from the journaled final stage")
    if digest_bytes(profiles_raw) != final_profiles:
        raise ValueError("Published profiles differ from the journaled final stage")
    details = json.loads(details_raw)
    by_id = {card["id"]: card for card in details.get("assets", [])}
    pinned = record.get("source_identities") or {}
    _pointer_raw, _path, _catalog_raw, active_catalog = _active_source_catalog(vault)
    active_source_ids = {card["id"] for card in active_catalog.get("assets", [])}
    for ident in record["ids"]:
        if ident in active_source_ids:
            raise ValueError(
                "A promoted identity reappeared in the active source-support catalog: " + ident
            )
        card = by_id.get(ident)
        if card is None:
            raise ValueError("Promoted identity missing after publication: " + ident)
        provenance = card.get("source_support_provenance")
        if not isinstance(provenance, dict) or provenance.get("id") != ident:
            raise ValueError("Published provenance missing: " + ident)
        if provenance.get("license") != card.get("license"):
            raise ValueError("Published provenance licence differs: " + ident)
        if provenance.get("source_sha256") != card.get("source_sha256"):
            raise ValueError("Published provenance source differs: " + ident)
        expected = pinned.get(ident, {}).get("card")
        if isinstance(expected, dict) and provenance != expected:
            raise ValueError(
                "Published provenance differs from the journaled source identity: " + ident
            )
        evidence = record["evidence"][ident]
        if card.get("model_sha256") != evidence["model_logical_sha256"]:
            raise ValueError("Published model pin changed: " + ident)
        model_path = Path(card["model_path"])
        if (not model_path.is_file()
                or model_import.file_hash(model_path) != evidence["model_logical_sha256"]):
            raise ValueError("Published model logical hash changed: " + ident)
    return entry, details


def _verify_source_pointer_after_publish(vault, record):
    pointer_raw, _path, catalog_raw, catalog = _active_source_catalog(vault)
    active = {card["id"] for card in catalog.get("assets", [])}
    for ident in record["ids"]:
        if ident in active:
            raise ValueError(
                "A promoted identity reappeared in the active source-support catalog: " + ident
            )
    record["final_source_pointer_sha256"] = digest_bytes(pointer_raw)
    record["final_source_catalog_sha256"] = digest_bytes(catalog_raw)
    record["final_source_pointer_is_reduced"] = (
        pointer_raw == base64.b64decode(record["reduced_pointer_b64"])
    )
    return pointer_raw, catalog


def _verify_active_model_is_expected(vault, record, require_final=False, require_base=False):
    """Refuse a model revision that is neither our base nor our final stage."""
    registry = model_import.registry(vault)
    entry = registry.get("packs", {}).get(record["pack_id"])
    if not isinstance(entry, dict):
        raise ValueError("Pack missing from the active registry")
    details_raw = (vault / entry["path"] / "details.v1.json").read_bytes()
    base = (
        entry.get("revision") == record.get("model_revision_before")
        and digest_bytes(details_raw) == record.get("details_before_sha256")
    )
    final = (
        record.get("final_revision") is not None
        and entry.get("revision") == record.get("final_revision")
        and digest_bytes(details_raw) == record.get("final_details_sha256")
    )
    if require_base and not base:
        raise ValueError(
            "Restored transaction has a published model revision; refusing to hide it"
        )
    if require_final and not final:
        raise ValueError(
            "Published model revision is not this promotion's final stage; "
            "refusing a concurrent publication"
        )
    if not require_final and not require_base and not base and not final:
        raise ValueError(
            "Active model revision is neither the pinned base nor the journaled final stage"
        )
    return entry


def _verify_foreign_model_revision(vault, record, entry):
    """Check that a concurrent model revision consumed none of our identities.

    A same-pack import between begin and prepare legitimately advances the
    model registry. Rolling the source pointer back is safe only when that
    revision does not already create one of the identities this transaction was
    about to publish; otherwise the restored source card would collide with the
    active model and two different models would share one identity.
    """
    if entry.get("revision") == record.get("model_revision_before"):
        raise ValueError(
            "Active model revision reuses the pinned base with different details"
        )
    root = vault / entry["path"]
    details_raw = (root / "details.v1.json").read_bytes()
    profiles_raw = (root / "profiles.v1.json").read_bytes()
    files = entry.get("files", {})
    if digest_bytes(details_raw) != files.get("details.v1.json"):
        raise ValueError("Active model details hash differs")
    if digest_bytes(profiles_raw) != files.get("profiles.v1.json"):
        raise ValueError("Active model profiles hash differs")
    details = json.loads(details_raw)
    if details.get("pack_id") != record["pack_id"]:
        raise ValueError("Active model details belong to another pack")
    cards = details.get("assets")
    if not isinstance(cards, list):
        raise ValueError("Active model details have no asset list")
    active = set()
    for card in cards:
        active.add(support_import.require(card, "id"))
        for key in ("consolidated_variants", "consolidated_sources"):
            aliases = card.get(key, [])
            if not isinstance(aliases, list):
                raise ValueError("Invalid consolidated references: " + card["id"])
            for alias in aliases:
                active.add(support_import.require(alias, "retired_id"))
        provenance = card.get("source_support_provenance")
        if isinstance(provenance, dict) and isinstance(provenance.get("id"), str):
            active.add(provenance["id"])
    consumed = sorted(set(record["ids"]) & active)
    if consumed:
        raise ValueError(
            "A concurrent model import published an identity this promotion "
            "expected to create (" + ", ".join(consumed) + "); refusing to restore "
            "its source card or attribute the foreign revision"
        )
    return details_raw


def _restore_previous_source_pointer(vault, record, current, previous, reduced):
    """Restore selected source cards without discarding concurrent source work."""
    _previous_catalog(vault, record)
    if current == previous:
        return
    if current == reduced:
        support_import.atomic_write(vault / support_import.REGISTRY_REL, previous)
        return
    # A concurrent source revision was built on top of the reduced catalog.
    # Restoring the old pointer would discard that work; compose the selected
    # cards back into the active catalog instead.
    restored_pointer, restored_revision = _compose_restored_catalog(vault, record, current)
    record["restored_pointer_b64"] = base64.b64encode(restored_pointer).decode("ascii")
    record["restored_pointer_sha256"] = digest_bytes(restored_pointer)
    record["restored_catalog_sha256"] = restored_revision


def _assert_restorable_global_identities(vault, record, registry):
    """Refuse rollback if any active model or alias claims a restored identity."""
    identities = set(record["ids"])
    for aliases in record.get("nested_source_aliases", {}).values():
        identities.update(aliases)
    for pack, entry in registry.get("packs", {}).items():
        details_path = model_import.read_under(vault, vault / entry["path"] / "details.v1.json")
        raw = details_path.read_bytes()
        if digest_bytes(raw) != entry.get("files", {}).get("details.v1.json"):
            raise ValueError("Active model details hash differs: " + pack)
        details = json.loads(raw)
        if details.get("pack_id") != pack or not isinstance(details.get("assets"), list):
            raise ValueError("Invalid active model details: " + pack)
        for card in details["assets"]:
            claimed = {support_import.require(card, "id")}
            for key in ("consolidated_variants", "consolidated_sources"):
                aliases = card.get(key, [])
                if not isinstance(aliases, list):
                    raise ValueError("Invalid active model aliases: " + pack)
                claimed.update(support_import.require(alias, "retired_id") for alias in aliases)
            provenance = card.get("source_support_provenance")
            if isinstance(provenance, dict) and isinstance(provenance.get("id"), str):
                claimed.add(provenance["id"])
            conflict = identities & claimed
            if conflict:
                raise ValueError("Active model conflicts with restored source: " + ", ".join(sorted(conflict)))


def _verify_restored_state(vault, record, entry, *, require_recorded_pointer):
    """Re-verify a completed rollback without recreating its immutable revision."""
    pointer_raw = (vault / support_import.REGISTRY_REL).read_bytes()
    previous = base64.b64decode(record["previous_pointer_b64"])
    restored = None
    if record.get("restored_pointer_b64"):
        restored = base64.b64decode(record["restored_pointer_b64"])
        if digest_bytes(restored) != record.get("restored_pointer_sha256"):
            raise ValueError("Restored source pointer pin mismatch")
    if require_recorded_pointer:
        expected = restored if restored is not None else previous
        if pointer_raw != expected:
            raise ValueError("Active source pointer is not the recorded rollback pointer")
    _pointer_raw, _path, _catalog_raw, catalog = _active_source_catalog(vault)
    active = {card["id"]: card for card in catalog.get("assets", [])}
    for ident in record["ids"]:
        pinned_card = (record.get("source_identities") or {}).get(ident, {}).get("card")
        if not isinstance(pinned_card, dict) or active.get(ident) != pinned_card:
            raise ValueError("Restored source card differs from the journaled identity: " + ident)
    if record.get("concurrent_model_revision") is not None:
        if entry.get("revision") != record["concurrent_model_revision"]:
            raise ValueError("Concurrent model revision changed after recovery")
        details_raw = _verify_foreign_model_revision(vault, record, entry)
        if digest_bytes(details_raw) != record.get("concurrent_model_details_sha256"):
            raise ValueError("Concurrent model details changed after recovery")
    else:
        _verify_active_model_is_expected(vault, record, require_base=True)
    return catalog


def prepare_stage(vault, pack_id, ids, journal_path, prepared_stage_path,
                  final_stage_path, record=None):
    vault = Path(vault).resolve(strict=True)
    journal_path, stored = _read_journal(vault, journal_path)
    if record is not None and record.get("transaction") != stored.get("transaction"):
        raise ValueError("Promotion journal transaction differs")
    with model_import.locked(vault):
        journal_path, record = _read_journal(vault, journal_path)
        _ensure_sequence_lock(vault, record["transaction"], pack_id, "prepare", journal_path)
        if record.get("pack_id") != pack_id or record.get("ids") != sorted(ids):
            raise ValueError("Journal selection differs")
        if record.get("state") != "source_cards_removed_model_not_yet_published":
            raise ValueError("Journal is not awaiting a new model stage")
        prepared_stage_path = safe_new_path(vault, prepared_stage_path, "Prepared model stage")
        final_stage_path = safe_new_path(vault, final_stage_path, "Final model stage")
        if prepared_stage_path == final_stage_path:
            raise ValueError("Prepared and final stages must differ")
        if (prepared_stage_path.is_relative_to(final_stage_path)
                or final_stage_path.is_relative_to(prepared_stage_path)):
            raise ValueError("Prepared and final stages must not nest")
        # Every journaled model input and source identity is re-read before
        # the canonical prepare creates the first new stage directory.
        model_paths = _verify_model_inputs(vault, record)
        _check_reduced_pointer(vault, record)
        pack = _check_model_registry(vault, record)
        provenance_before = _provenance_map(pack)
        for ident in ids:
            if ident in provenance_before:
                raise ValueError("Selected identity already carries source provenance: " + ident)
        _verify_model_files(record)
        previous_catalog = _previous_catalog(vault, record)
        source_cards = _pinned_source_cards(record, previous_catalog)
        prepared = model_import.prepare(
            vault,
            model_paths["catalog"],
            model_paths["annotations"],
            prepared_stage_path,
            merge_existing=True,
            validation_report=model_paths["validation"],
        )
        plan = model_import.read(prepared_stage_path / "plan.json")
        details = model_import.read(prepared_stage_path / "details.v1.json")
        profiles = model_import.read(prepared_stage_path / "profiles.v1.json")
        if plan.get("pack_id") != pack_id or details.get("pack_id") != pack_id:
            raise ValueError("Canonical prepared stage belongs to another pack")
        if plan.get("expected_registry_sha256") != record["asset_registry_before_sha256"]:
            raise ValueError("Canonical prepared stage pinned another registry")
        merge = plan.get("merge")
        if not isinstance(merge, dict) or set(merge.get("measured_asset_ids", [])) != set(ids):
            raise ValueError("Canonical prepared stage did not measure exactly the selected identities")
        if merge.get("retained_assets") != record["model_card_count_before"]:
            raise ValueError("Canonical prepared stage retained another card count")
        detail_by_id = {}
        for card in details.get("assets", []):
            ident = card.get("id")
            if ident in detail_by_id:
                raise ValueError("Duplicate identity in the canonical prepared stage")
            detail_by_id[ident] = card
        # A generic re-import must never silently drop provenance already
        # published on retained model cards.
        _verify_provenance_preserved(provenance_before, detail_by_id)
        profile_by_id = {row.get("external_id"): row for row in profiles.get("profiles", [])}
        if len(profile_by_id) != len(profiles.get("profiles", [])):
            raise ValueError("Duplicate profile identity in the canonical prepared stage")
        for ident in ids:
            card = detail_by_id.get(ident)
            row = profile_by_id.get(ident)
            model_evidence = record["model_inputs"][ident]
            if card is None or row is None:
                raise ValueError("Canonical prepared stage is missing a selected identity: " + ident)
            if card.get("model_sha256") != model_evidence["model_logical_sha256"]:
                raise ValueError("Prepared model hash differs from the pinned model: " + ident)
            if row.get("model_content_sha256") != model_evidence["model_logical_sha256"]:
                raise ValueError("Prepared profile hash differs from the pinned model: " + ident)
            if card.get("license") != record["license"]:
                raise ValueError("Prepared model licence differs: " + ident)
            if card.get("source_support_provenance") is not None:
                raise ValueError("Prepared model already carries source provenance: " + ident)
            if "pipeline_lod_binding" in card:
                raise ValueError("Pipeline LOD binding requires the sealed coexistence publisher: " + ident)
        # Add the complete source card as provenance, exactly as the same-identity
        # promotion route does for an already-published model.
        details = copy.deepcopy(details)
        details["source_support_promotion"] = {
            "schema": "openrpg.source-support-to-model-promotion.v1",
            "tool_version": VERSION,
            "date": record["date"],
            "transaction": record["transaction"],
            "promoted_count": len(ids),
            "source_support_revision": record["reduced_catalog_sha256"],
            "source_ids": sorted(ids),
            "journal": str(journal_path.relative_to(vault).as_posix()),
            "note": (
                "The complete active source-support card is preserved on the new model as "
                "source_support_provenance. The source card is removed from the active "
                "source-support catalog and no source byte is modified or deleted. "
                "Matching nested source aliases remain directly resolvable as "
                "model consolidated_sources."
            ),
        }
        for card in details["assets"]:
            if card.get("id") in ids:
                source = source_cards[card["id"]]
                card["source_support_provenance"] = copy.deepcopy(source)
                card["source_sha256"] = source["source_sha256"]
                aliases = preserved_source_aliases(source)
                if aliases:
                    if card.get("consolidated_sources"):
                        raise ValueError("Prepared model unexpectedly already has source aliases")
                    card["consolidated_sources"] = aliases
        profiles_raw = model_import.encoded(profiles)
        details_raw = model_import.encoded(details)
        if digest_bytes(profiles_raw) != plan["files"]["profiles.v1.json"]:
            raise ValueError("Profiles changed during the provenance-only stage rewrite")
        revision = model_import.content_hash({"profiles": profiles, "details": details})
        plan = copy.deepcopy(plan)
        plan["revision"] = revision
        plan["files"] = {
            "profiles.v1.json": digest_bytes(profiles_raw),
            "details.v1.json": digest_bytes(details_raw),
        }
        plan["source_support_promotion"] = {
            "schema": "openrpg.source-support-to-model-promotion.v1",
            "tool_version": VERSION,
            "count": len(ids),
            "journal": str(journal_path.relative_to(vault).as_posix()),
            "source_support_revision": record["reduced_catalog_sha256"],
        }
        final_stage_path.mkdir(parents=True)
        promote.write_new(final_stage_path / "profiles.v1.json", profiles_raw)
        promote.write_new(final_stage_path / "details.v1.json", details_raw)
        promote.write_new(final_stage_path / "plan.json", model_import.encoded(plan))
        model_import.check_stage(vault, final_stage_path)
        model_import.check_consolidated_identities(
            vault, final_stage_path, plan, model_import.registry(vault)
        )
        record = json.loads(journal_path.read_text(encoding="utf-8-sig"))
        record.update({
            "prepared_stage": str(prepared_stage_path.relative_to(vault).as_posix()),
            "final_stage": str(final_stage_path.relative_to(vault).as_posix()),
            "prepared_revision": prepared["revision"],
            "prepared_details_sha256": digest_bytes((prepared_stage_path / "details.v1.json").read_bytes()),
            "prepared_profiles_sha256": digest_bytes((prepared_stage_path / "profiles.v1.json").read_bytes()),
            "final_revision": revision,
            "final_details_sha256": digest_bytes(details_raw),
            "final_profiles_sha256": digest_bytes(profiles_raw),
            "stage_prepared_utc": utc_now(),
        })
        model_import.atomic(journal_path, record)
        return plan


def publish_stage(vault, journal_path):
    vault = Path(vault).resolve(strict=True)
    with model_import.locked(vault):
        journal_path, record = _read_journal(vault, journal_path)
        _ensure_sequence_lock(
            vault, record["transaction"], record["pack_id"], "publish", journal_path
        )
        if record.get("state") != "source_cards_removed_model_not_yet_published":
            raise ValueError("Journal is not awaiting publication")
        final_stage = record.get("final_stage")
        if not isinstance(final_stage, str):
            raise ValueError("Journal has no final model stage")
        stage = vault / support_import.safe_relative(vault, final_stage, "final model stage")
        if not stage.is_dir():
            raise ValueError("Final model stage missing")
        if digest_bytes((stage / "details.v1.json").read_bytes()) != _pinned_hash(
                record, "final_details_sha256"):
            raise ValueError("Final model details changed before publication")
        if digest_bytes((stage / "profiles.v1.json").read_bytes()) != _pinned_hash(
                record, "final_profiles_sha256"):
            raise ValueError("Final model profiles changed before publication")
        # The canonical stage pins the reduced pointer; refuse before invoking
        # the publisher when a concurrent writer already replaced it.
        _check_reduced_pointer(vault, record)
        record["source_pointer_before_publish_sha256"] = record["reduced_pointer_sha256"]
        model_import.atomic(journal_path, record)
    result = promote.publish(vault, stage, journal_path)
    with model_import.locked(vault):
        journal_path, record = _read_journal(vault, journal_path)
        _ensure_sequence_lock(vault, record["transaction"], record["pack_id"], "publish")
        pointer_raw, _path, catalog_raw, _catalog = _active_source_catalog(vault)
        record["publication"] = result
        record["published_utc"] = utc_now()
        record["source_pointer_after_publish_sha256"] = digest_bytes(pointer_raw)
        record["source_catalog_after_publish_sha256"] = digest_bytes(catalog_raw)
        model_import.atomic(journal_path, record)
    return result


def _assert_nested_aliases_retired(vault, record):
    state = load_target_state(vault, record["pack_id"])
    active = set(state["target_cards"])
    for card in state["target_cards"].values():
        for key in ("consolidated_variants", "consolidated_sources"):
            for alias in card.get(key, []):
                active.add(alias["retired_id"])
    source_active = set(state["source_cards"])
    for card in state["source_cards"].values():
        for alias in card.get("consolidated_sources", []):
            source_active.add(alias["retired_id"])
    for ident, retired in record.get("nested_source_aliases", {}).items():
        owner = state["target_cards"].get(ident)
        actual = {a["retired_id"] for a in owner.get("consolidated_sources", [])} if owner else set()
        for old in retired:
            if old in source_active or (owner and old not in actual) or (not owner and old in active):
                raise ValueError("Nested source alias is missing or collides: " + old)
        if owner:
            provenance = owner.get("source_support_provenance")
            if not isinstance(provenance, dict) or owner.get("consolidated_sources", []) != preserved_source_aliases(provenance):
                raise ValueError("Nested source alias no longer matches preserved provenance")
            expected = (record.get("source_identities") or {}).get(ident, {}).get("card")
            if isinstance(expected, dict) and provenance != expected:
                raise ValueError("Published provenance differs from the journaled source identity: " + ident)


def _finalize_locked(vault, pack_id, journal_path, record):
    if record.get("pack_id") != pack_id:
        raise ValueError("Journal pack differs")
    if record.get("state") == "committed":
        _verify_published_exact(vault, record)
        _release_sequence_lock(vault, record["transaction"])
        return record
    if record.get("state") != "source_cards_removed_model_not_yet_published":
        raise ValueError("Journal is not awaiting finalization")
    _pinned_hash(record, "final_revision")
    _pinned_hash(record, "final_details_sha256")
    _pinned_hash(record, "final_profiles_sha256")
    # Exact final pins are checked before any journal mutation so a concurrent
    # publication can never be attributed to this transaction.
    _verify_published_exact(vault, record)
    _assert_nested_aliases_retired(vault, record)
    _verify_source_pointer_after_publish(vault, record)
    record["state"] = "committed"
    record["model_revision"] = record["final_revision"]
    record["published_details_sha256"] = record["final_details_sha256"]
    record["published_profiles_sha256"] = record["final_profiles_sha256"]
    record["nested_source_aliases_verified"] = True
    record["finalized_utc"] = utc_now()
    record["qualification"] = "not_qualified"
    record["runtime_qualified"] = False
    record["closure"] = "open; storage policy and Studio verification are separate"
    model_import.atomic(journal_path, record)
    _release_sequence_lock(vault, record["transaction"])
    return record


def finalize(vault, pack_id, journal_path):
    vault = Path(vault).resolve(strict=True)
    journal_path, record = _read_journal(vault, journal_path)
    if record.get("pack_id") != pack_id:
        raise ValueError("Journal pack differs")
    with model_import.locked(vault):
        journal_path, record = _read_journal(vault, journal_path)
        if record.get("pack_id") != pack_id:
            raise ValueError("Journal pack differs")
        _ensure_sequence_lock(vault, record["transaction"], pack_id, "finalize", journal_path)
        return _finalize_locked(vault, pack_id, journal_path, record)


def recover(vault, pack_id, journal_path):
    vault = Path(vault).resolve(strict=True)
    journal_path, record = _read_journal(vault, journal_path)
    if record.get("pack_id") != pack_id:
        raise ValueError("Journal pack differs")
    # Do not call promote.recover here: its published branch calls finalize
    # while still holding the same non-reentrant import lock.
    with model_import.locked(vault):
        journal_path, record = _read_journal(vault, journal_path)
        if record.get("pack_id") != pack_id:
            raise ValueError("Journal pack differs")
        _ensure_sequence_lock(vault, record["transaction"], pack_id, "recover", journal_path)
        if record.get("state") == "committed":
            _verify_published_exact(vault, record)
            _release_sequence_lock(vault, record["transaction"])
            return record
        if record.get("state") not in (
                "prepared", "source_cards_removed_model_not_yet_published", "source_cards_restored"):
            raise ValueError("Journal state is not recoverable")
        registry = model_import.registry(vault)
        entry = registry.get("packs", {}).get(pack_id)
        if not isinstance(entry, dict):
            raise ValueError("Pack missing from the active registry")
        if record.get("state") == "source_cards_restored":
            # A repeated recover only re-verifies the completed rollback; it
            # must not rebuild the immutable restored revision.
            _verify_restored_state(vault, record, entry, require_recorded_pointer=True)
            _release_sequence_lock(vault, record["transaction"])
            return record
        reduced = base64.b64decode(record["reduced_pointer_b64"])
        previous = base64.b64decode(record["previous_pointer_b64"])
        pointer_path = vault / support_import.REGISTRY_REL
        current = pointer_path.read_bytes()
        details_path = vault / entry["path"] / "details.v1.json"
        unchanged = (entry["revision"] == record.get("model_revision_before")
                     and digest_bytes(details_path.read_bytes()) == record["details_before_sha256"])
        if unchanged:
            _assert_restorable_global_identities(vault, record, registry)
            _restore_previous_source_pointer(vault, record, current, previous, reduced)
            _verify_restored_state(vault, record, entry, require_recorded_pointer=True)
            record["state"] = "source_cards_restored"
            record["model_revision"] = entry["revision"]
            record["recovery"] = (
                "selected source cards restored; a concurrent source revision, if any, "
                "was preserved and the unconsumed reduced revision left immutable"
            )
            model_import.atomic(journal_path, record)
            _release_sequence_lock(vault, record["transaction"])
            return record
        if record.get("final_revision") is None:
            # A same-pack model import advanced the registry after begin but no
            # stage was ever prepared, so there is no final stage to adopt.
            # Restoring the source cards stays safe only if that import did not
            # create an identity selected by this transaction; the foreign
            # revision is recorded, never attributed to this promotion.
            details_raw = _verify_foreign_model_revision(vault, record, entry)
            _assert_restorable_global_identities(vault, record, registry)
            _restore_previous_source_pointer(vault, record, current, previous, reduced)
            record["model_revision"] = entry["revision"]
            record["concurrent_model_revision"] = entry["revision"]
            record["concurrent_model_details_sha256"] = digest_bytes(details_raw)
            _verify_restored_state(vault, record, entry, require_recorded_pointer=True)
            record["state"] = "source_cards_restored"
            record["recovery"] = (
                "selected source cards restored; the concurrent model revision, which "
                "contains none of the selected identities, was preserved and is not "
                "attributed to this promotion"
            )
            model_import.atomic(journal_path, record)
            _release_sequence_lock(vault, record["transaction"])
            return record
        if entry.get("revision") != _pinned_hash(record, "final_revision"):
            raise ValueError(
                "Published model revision is not this promotion's final stage; "
                "refusing to attribute a concurrent publication"
            )
        if digest_bytes(details_path.read_bytes()) != _pinned_hash(record, "final_details_sha256"):
            raise ValueError(
                "Published details differ from the journaled final stage; "
                "refusing to attribute a concurrent publication"
            )
        return _finalize_locked(vault, pack_id, journal_path, record)


def verify_journal(vault, journal_path):
    vault = Path(vault).resolve(strict=True)
    journal_path, record = _read_journal(vault, journal_path)
    result = {
        "status": "verified",
        "state": record.get("state"),
        "transaction": record.get("transaction"),
        "pack_id": record.get("pack_id"),
        "ids": record.get("ids"),
        "journal": str(journal_path),
    }
    pointer_path = vault / support_import.REGISTRY_REL
    current_pointer = pointer_path.read_bytes()
    previous_pointer_raw = base64.b64decode(record["previous_pointer_b64"])
    reduced_pointer_raw = base64.b64decode(record["reduced_pointer_b64"])
    restored_pointer_raw = None
    if record.get("restored_pointer_b64"):
        restored_pointer_raw = base64.b64decode(record["restored_pointer_b64"])
        if digest_bytes(restored_pointer_raw) != record.get("restored_pointer_sha256"):
            raise ValueError("Restored source pointer pin mismatch")
    if current_pointer == previous_pointer_raw:
        previous = json.loads(previous_pointer_raw)
        catalog_path = vault / support_import.safe_relative(
            vault, previous["path"], "previous source catalog"
        )
        catalog = json.loads(catalog_path.read_bytes())
        result["source_pointer"] = "previous"
    elif current_pointer == reduced_pointer_raw:
        _pointer, catalog_path, catalog = _check_reduced_pointer(vault, record)
        result["source_pointer"] = "reduced"
    elif restored_pointer_raw is not None and current_pointer == restored_pointer_raw:
        pointer = json.loads(restored_pointer_raw)
        catalog_path = vault / support_import.safe_relative(
            vault, pointer["path"], "restored source catalog"
        )
        catalog_raw = catalog_path.read_bytes()
        if digest_bytes(catalog_raw) != record.get("restored_catalog_sha256"):
            raise ValueError("Restored source catalog changed")
        catalog = json.loads(catalog_raw)
        result["source_pointer"] = "restored"
    else:
        _pointer_raw, catalog_path, _catalog_raw, catalog = _active_source_catalog(vault)
        active = {card["id"] for card in catalog.get("assets", [])}
        for ident in record["ids"]:
            if ident in active:
                raise ValueError(
                    "Source-support pointer was changed concurrently and a selected "
                    "identity is active: " + ident
                )
        result["source_pointer"] = "concurrent"
    result["reduced_catalog_sha256"] = record["reduced_catalog_sha256"]
    result["source_count"] = len(catalog.get("assets", []))
    result["remaining_ids"] = sorted(card["id"] for card in catalog.get("assets", []))
    if record.get("state") == "committed":
        entry, details = _verify_published_exact(vault, record)
        result["model_revision"] = entry["revision"]
        result["model_cards"] = len(details.get("assets", []))
    elif record.get("state") == "source_cards_restored":
        registry = model_import.registry(vault)
        entry = registry.get("packs", {}).get(record["pack_id"])
        if not isinstance(entry, dict):
            raise ValueError("Pack missing from the active registry")
        _verify_restored_state(vault, record, entry, require_recorded_pointer=False)
        result["model_revision"] = entry["revision"]
        if record.get("concurrent_model_revision") is not None:
            result["concurrent_model_revision"] = record["concurrent_model_revision"]
    elif record.get("state") not in ("prepared",):
        _verify_active_model_is_expected(vault, record)
        _assert_nested_aliases_retired(vault, record)
    result["sequence_lock"] = (
        "held" if (vault / SEQUENCE_LOCK_REL).exists() else "absent"
    )
    return result


def plan_summary(vault, pack_id, ids, catalog_path, annotations_path, validation_path):
    vault = Path(vault).resolve(strict=True)
    state = load_target_state(vault, pack_id)
    evidence, nested, aliases = validate_selection(vault, pack_id, ids, state)
    model_inputs = validate_model_inputs(
        vault, pack_id, ids, state["source_cards"],
        catalog_path, annotations_path, validation_path,
    )
    reduced, reduced_raw, revision = promote.build_reduced(state, ids)
    support_import.validate_catalog(reduced, vault, {pack_id}, state["model_ids"], [])
    return {
        "status": "PLAN_ONLY_NOT_APPLIED",
        "pack_id": pack_id,
        "selected": len(ids),
        "source_cards_before": len(state["catalog"]["assets"]),
        "source_cards_after": len(reduced["assets"]),
        "reduced_revision": revision,
        "reduced_bytes": len(reduced_raw),
        "model_cards_before": len(state["pack"]["details"]["assets"]),
        "model_cards_after": len(state["pack"]["details"]["assets"]) + len(ids),
        "nested_source_aliases": nested,
        "models_bytes": sum(row["model_bytes"] for row in model_inputs["evidence"].values()),
        "full_import": False,
        "qualification": "not_qualified",
    }


def run(vault, pack_id, ids, catalog_path, annotations_path, validation_path,
        prepared_stage_path, final_stage_path, journal_path):
    vault = Path(vault).resolve(strict=True)
    journal_path = safe_vault_path(vault, journal_path, "promotion journal")
    record = begin(
        vault, pack_id, ids, catalog_path, annotations_path, validation_path,
        journal_path,
    )
    try:
        plan = prepare_stage(
            vault, pack_id, ids, journal_path, prepared_stage_path,
            final_stage_path, record,
        )
        publication = publish_stage(vault, journal_path)
        finished = finalize(vault, pack_id, journal_path)
        return {
            "status": "committed",
            "transaction": finished["transaction"],
            "model_revision": finished.get("model_revision"),
            "reduced_source_revision": finished["reduced_catalog_sha256"],
            "publication": publication,
            "plan_revision": plan["revision"],
        }
    except Exception as error:
        try:
            finished = finalize(vault, pack_id, journal_path)
            return {
                "status": "committed_after_error",
                "error": str(error),
                "model_revision": finished.get("model_revision"),
            }
        except Exception:
            try:
                recovered = recover(vault, pack_id, journal_path)
            except Exception as recovery_error:
                raise ValueError(
                    "Promotion failed; recovery refused: " + str(recovery_error)
                ) from error
            raise ValueError(
                "Promotion failed and recovered: " + str(error) + " / " + recovered["state"]
            ) from error


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--vault", type=Path, default=promote.DEFAULT_VAULT)
    parser.add_argument("--pack", required=True, help="Target converted pack")
    sub = parser.add_subparsers(dest="action", required=True)
    for name in ("plan", "run", "prepare"):
        command = sub.add_parser(name)
        command.add_argument("--ids", type=Path, required=True,
                             help="JSON array of existing source-support IDs")
        command.add_argument("--catalog", type=Path, required=True,
                             help="Vault-contained catalog for the new model cards")
        command.add_argument("--annotations", type=Path, required=True)
        command.add_argument("--validation", type=Path, required=True,
                             help="Khronos validation report for the new models")
        if name != "plan":
            command.add_argument("--prepared-stage", type=Path, required=True)
            command.add_argument("--stage", type=Path, required=True)
            command.add_argument("--journal", type=Path, required=True)
    publish = sub.add_parser("publish")
    publish.add_argument("--journal", type=Path, required=True)
    for name in ("finalize", "recover", "verify"):
        command = sub.add_parser(name)
        command.add_argument("--journal", type=Path, required=True)
    args = parser.parse_args()
    vault = args.vault.resolve(strict=True)
    if args.action == "plan":
        ids = json.loads(args.ids.read_text(encoding="utf-8"))
        print(json.dumps(plan_summary(
            vault, args.pack, ids, args.catalog, args.annotations, args.validation
        ), ensure_ascii=False))
    elif args.action == "run":
        ids = json.loads(args.ids.read_text(encoding="utf-8"))
        print(json.dumps(run(
            vault, args.pack, ids, args.catalog, args.annotations, args.validation,
            args.prepared_stage, args.stage, args.journal,
        ), ensure_ascii=False))
    elif args.action == "prepare":
        ids = json.loads(args.ids.read_text(encoding="utf-8"))
        record = begin(
            vault, args.pack, ids, args.catalog, args.annotations, args.validation,
            args.journal,
        )
        plan = prepare_stage(
            vault, args.pack, ids, args.journal, args.prepared_stage,
            args.stage, record,
        )
        print(json.dumps({
            "status": "prepared_not_published",
            "transaction": record["transaction"],
            "model_revision": plan["revision"],
            "reduced_source_revision": record["reduced_catalog_sha256"],
            "journal": str(args.journal),
        }, ensure_ascii=False))
    elif args.action == "publish":
        print(json.dumps(publish_stage(vault, args.journal), ensure_ascii=False))
    elif args.action == "finalize":
        print(json.dumps(finalize(vault, args.pack, args.journal), ensure_ascii=False))
    elif args.action == "recover":
        print(json.dumps(recover(vault, args.pack, args.journal), ensure_ascii=False))
    else:
        print(json.dumps(verify_journal(vault, args.journal), ensure_ascii=False))


if __name__ == "__main__":
    main()
