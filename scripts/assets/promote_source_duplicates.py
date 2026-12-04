"""Promote same-identity source-support cards into their converted model cards.

A source card whose id equals a converted model id cannot be stored as a
`consolidated_sources` alias: the Studio snapshot rejects an alias that reuses
an active identity. The canonical plan (`plan_source_support_promotion_v1`)
instead embeds the complete active source card as `source_support_provenance`
on the model and removes the source card. This tool performs that transition
with a recoverable journal.

Order, under the importer lock:
  1. begin    -> validate every selected source card and model, write the new
                 immutable reduced source-support revision, journal the exact
                 previous/reduced pointers, then switch the source pointer;
  2. stage    -> build and self-check a metadata-only stage inside the Vault
                 whose details carry the provenance and unchanged profiles;
  3. publish  -> scripts/assets/publish_assets.py (canonical importer checks);
  4. finalize -> re-verify the published revision, pins and provenance, then
                 mark the journal committed.

No model, package, preview or purchased source byte is written or deleted.
`recover` restores the previous source pointer only when the promoted model
revision was not applied; if it was applied the promotion is finalized instead.
"""
from __future__ import annotations

import argparse
import base64
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import uuid

SKILL = Path(os.environ.get(
    "OPENRPG_IMPORTER_SCRIPTS",
    str(Path.home() / ".codex/skills/openrpg-import-assets/scripts"),
))
sys.path.insert(0, str(SKILL))
import asset_import as model_import
import source_support_import as support_import

PUBLISH = Path(__file__).resolve().with_name("publish_assets.py")
DEFAULT_VAULT = Path(os.environ.get(
    "OPENRPG_ASSET_VAULT",
    str(Path(__file__).resolve().parents[2] / "OpenRPG_AssetVault"),
))
JOURNAL_SCHEMA = "openrpg.source-promotion-journal.v1"


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def sha_file(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for chunk in iter(lambda: stream.read(4 * 1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def write_new(path, raw):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        if path.read_bytes() != raw:
            raise ValueError("Existing immutable file conflicts: " + str(path))
        return False
    with path.open("xb") as stream:
        stream.write(raw)
        stream.flush()
        os.fsync(stream.fileno())
    if path.read_bytes() != raw:
        raise ValueError("Readback mismatch: " + str(path))
    return True


def current_pack(vault, pack_id):
    registry_raw = (vault / "metadata/asset-import-registry.v1.json").read_bytes()
    registry = json.loads(registry_raw)
    entry = registry["packs"][pack_id]
    details_path = vault / entry["path"] / "details.v1.json"
    profiles_path = vault / entry["path"] / "profiles.v1.json"
    details_raw = details_path.read_bytes()
    profiles_raw = profiles_path.read_bytes()
    if digest(details_raw) != entry["files"]["details.v1.json"]:
        raise ValueError("Active details hash differs")
    if digest(profiles_raw) != entry["files"]["profiles.v1.json"]:
        raise ValueError("Active profiles hash differs")
    return {
        "registry_raw": registry_raw,
        "registry": registry,
        "entry": entry,
        "details_raw": details_raw,
        "details": json.loads(details_raw),
        "profiles_raw": profiles_raw,
        "profiles": json.loads(profiles_raw),
    }


def validate_selection(vault, pack_id, ids, state, pack):
    """Refuse anything that is not an exact, licensed same-identity promotion."""
    source_cards = {card["id"]: card for card in state["catalog"]["assets"]}
    if len(source_cards) != len(state["catalog"]["assets"]):
        raise ValueError("Duplicate source-support identity")
    models = {card["id"]: card for card in pack["details"]["assets"]}
    profiles = {row["external_id"]: row for row in pack["profiles"]["profiles"]}
    if set(ids) - set(source_cards):
        raise ValueError("Selected source card absent from the active catalog")
    archives = {}
    evidence = {}
    for ident in sorted(ids):
        card = source_cards[ident]
        model = models.get(ident)
        if model is None:
            raise ValueError("No converted model owns this source identity: " + ident)
        if card.get("pack_id") != pack_id or model.get("id") != ident:
            raise ValueError("Pack or identity differs: " + ident)
        if card.get("availability") != "source_support" or card.get("private_only") is not True:
            raise ValueError("Source card is not a visible private source: " + ident)
        if card.get("license") != model.get("license") or not model.get("license"):
            raise ValueError("Licence differs: " + ident)
        if card.get("consolidated_sources"):
            raise ValueError("Nested source aliases must be promoted separately: " + ident)
        if model.get("source_support_provenance") is not None:
            raise ValueError("Model already carries source provenance: " + ident)
        if card.get("source_sha256") != model.get("source_sha256"):
            raise ValueError("Declared source prefab hash differs: " + ident)
        if ident not in profiles or profiles[ident].get("model_content_sha256") != model.get("model_sha256"):
            raise ValueError("Profile or model pin differs: " + ident)
        model_path = vault / model["model_path"]
        if not model_path.is_file():
            raise ValueError("Model file missing: " + ident)
        for path_key, hash_key in (("source_file", "source_sha256"), ("source_meta_file", "source_meta_sha256")):
            path = support_import.safe_relative(vault, card.get(path_key), path_key)
            if not path.is_file() or sha_file(path) != card.get(hash_key):
                raise ValueError(path_key + " missing or changed: " + ident)
        preview = card.get("preview")
        if preview is not None:
            path = support_import.safe_relative(vault, preview, "preview")
            if not path.is_file() or sha_file(path) != card.get("preview_sha256"):
                raise ValueError("Diagnostic preview missing or changed: " + ident)
        archive = support_import.safe_relative(vault, card["source_archive"], "source_archive")
        if not archive.is_file():
            raise ValueError("Preserved source archive missing: " + ident)
        if card.get("source_archive_bytes") is not None and archive.stat().st_size != card["source_archive_bytes"]:
            raise ValueError("Preserved source archive size differs: " + ident)
        # The 4.06 GiB purchased archive is shared by all cards. Its declared
        # SHA-256 was verified by its own publication lot; this metadata-only
        # transition re-checks existence and size and records that limit.
        archives.setdefault(str(archive), card["source_archive_sha256"])
        evidence[ident] = {
            "model_path": str(model_path.resolve()),
            "model_physical_sha256": sha_file(model_path),
            "model_logical_sha256": model["model_sha256"],
            "source_sha256": card["source_sha256"],
            "source_meta_sha256": card["source_meta_sha256"],
            "preview_sha256": card.get("preview_sha256"),
            "license": card["license"],
        }
    return source_cards, models, evidence, archives


def build_reduced(state, ids):
    ids = set(ids)
    catalog = copy.deepcopy(state["catalog"])
    catalog["assets"] = [card for card in catalog["assets"] if card["id"] not in ids]
    if {card["id"] for card in catalog["assets"]} & ids:
        raise ValueError("Reduced catalog still contains a selected identity")
    previous = {card["id"]: card for card in state["catalog"]["assets"]}
    for card in catalog["assets"]:
        if card != previous[card["id"]]:
            raise ValueError("An unselected source card changed")
    raw = support_import.canonical_json(catalog)
    return catalog, raw, digest(raw)


def begin(vault, pack_id, ids, journal_path):
    if journal_path.exists():
        raise ValueError("Promotion journal already exists")
    with model_import.locked(vault):
        state = support_import.load_state(vault)
        pack = current_pack(vault, pack_id)
        source_cards, models, evidence, archives = validate_selection(vault, pack_id, ids, state, pack)
        reduced, reduced_raw, revision = build_reduced(state, ids)
        # Structural and alias checks without rehashing the 4 164 retained cards,
        # whose bytes are proven identical by deep equality above.
        support_import.validate_catalog(
            reduced, vault.resolve(strict=True), state["packs"], state["model_ids"], []
        )
        target = vault / support_import.REVISIONS_REL / revision / "source-support.v1.json"
        write_new(target, reduced_raw)
        pointer = {
            "path": target.relative_to(vault).as_posix(),
            "revision": revision,
            "schema_version": 1,
            "sha256": revision,
        }
        pointer_raw = support_import.canonical_json(pointer)
        record = {
            "schema": JOURNAL_SCHEMA,
            "state": "prepared",
            "vault": str(vault),
            "transaction": uuid.uuid4().hex,
            "owner_pid": os.getpid(),
            "date": "2026-11-26",
            "pack_id": pack_id,
            "ids": sorted(ids),
            "source_ids": sorted(ids),
            "count": len(ids),
            "previous_source_count": len(state["catalog"]["assets"]),
            "reduced_source_count": len(reduced["assets"]),
            "previous_pointer_b64": base64.b64encode(state["support_registry_raw"]).decode("ascii"),
            "previous_pointer_sha256": digest(state["support_registry_raw"]),
            "reduced_pointer_b64": base64.b64encode(pointer_raw).decode("ascii"),
            "reduced_pointer_sha256": digest(pointer_raw),
            "reduced_catalog_sha256": revision,
            "asset_registry_before_sha256": digest(pack["registry_raw"]),
            "model_revision_before": pack["entry"]["revision"],
            "details_before_sha256": digest(pack["details_raw"]),
            "profiles_before_sha256": digest(pack["profiles_raw"]),
            "evidence": evidence,
            "source_archives": archives,
            "archive_rehash": "not_executed_metadata_only_existence_and_size_checked",
            "full_import": False,
            "runtime_qualified": False,
        }
        model_import.atomic(journal_path, record)
        if (
            state["support_registry_path"].read_bytes() != state["support_registry_raw"]
            or (vault / "metadata/asset-import-registry.v1.json").read_bytes() != pack["registry_raw"]
        ):
            raise ValueError("A registry changed before the promotion")
        support_import.atomic_write(state["support_registry_path"], pointer_raw)
        record["state"] = "source_cards_removed_model_not_yet_published"
        model_import.atomic(journal_path, record)
        return record


def build_stage(vault, pack_id, ids, stage, journal_path, record):
    if stage.exists():
        raise ValueError("Stage already exists")
    pack = current_pack(vault, pack_id)
    if digest(pack["registry_raw"]) != record["asset_registry_before_sha256"]:
        raise ValueError("Model registry changed since preparation")
    if (vault / support_import.REGISTRY_REL).read_bytes() != base64.b64decode(record["reduced_pointer_b64"]):
        raise ValueError("Source-support pointer is not the reduced promotion pointer")
    previous_pointer = base64.b64decode(record["previous_pointer_b64"])
    if digest(previous_pointer) != record["previous_pointer_sha256"]:
        raise ValueError("Previous source pointer pin mismatch")
    previous = json.loads(previous_pointer)
    previous_raw = (vault / previous["path"]).read_bytes()
    if digest(previous_raw) != previous["sha256"]:
        raise ValueError("Previous source catalog changed")
    source_cards = {card["id"]: card for card in json.loads(previous_raw)["assets"]}
    details = copy.deepcopy(pack["details"])
    details["source_duplicate_promotion"] = {
        "schema": "openrpg.medieval.source-duplicate-promotion.v1",
        "date": record["date"],
        "transaction": record["transaction"],
        "promoted_count": len(ids),
        "source_support_revision": record["reduced_catalog_sha256"],
        "source_ids": sorted(ids),
        "note": (
            "The active source-support card of each identity is preserved verbatim as "
            "source_support_provenance; the converted card remains the single active card. "
            "No model byte, licence, source file or diagnostic preview was modified."
        ),
    }
    promoted = {}
    for card in details["assets"]:
        if card["id"] in ids:
            original = record["evidence"][card["id"]]
            if original["model_logical_sha256"] != card.get("model_sha256"):
                raise ValueError("Model pin changed since preparation: " + card["id"])
            source_card = source_cards.get(card["id"])
            if source_card is None:
                raise ValueError("Source card missing from the previous catalog: " + card["id"])
            if (
                source_card.get("license") != card.get("license")
                or source_card.get("license") != original["license"]
                or source_card.get("source_sha256") != original["source_sha256"]
                or source_card.get("source_meta_sha256") != original["source_meta_sha256"]
                or source_card.get("preview_sha256") != original["preview_sha256"]
            ):
                raise ValueError("Source provenance differs from the recorded evidence: " + card["id"])
            card["source_support_provenance"] = copy.deepcopy(source_card)
            promoted[card["id"]] = card["source_support_provenance"]
    if set(promoted) != set(ids):
        raise ValueError("Stage does not carry every promoted identity")
    profiles = copy.deepcopy(pack["profiles"])
    profiles_raw = model_import.encoded(profiles)
    details_raw = model_import.encoded(details)
    if digest(profiles_raw) != record["profiles_before_sha256"]:
        raise ValueError("Profiles would change during a metadata-only promotion")
    revision = model_import.content_hash({"profiles": profiles, "details": details})
    reduced_pointer = json.loads(base64.b64decode(record["reduced_pointer_b64"]))
    reduced_catalog_path = vault / support_import.safe_relative(vault, reduced_pointer["path"], "reduced catalog")
    inputs = {
        str((vault / support_import.REGISTRY_REL).resolve()): record["reduced_pointer_sha256"],
        str(reduced_catalog_path.resolve()): record["reduced_catalog_sha256"],
    }
    for ident in ids:
        path = Path(record["evidence"][ident]["model_path"])
        logical = model_import.file_hash(path)
        if logical != record["evidence"][ident]["model_logical_sha256"]:
            raise ValueError("Model logical hash changed since preparation: " + ident)
        inputs[str(path)] = logical
    plan = {
        "schema_version": 1,
        "pack_id": pack_id,
        "revision": revision,
        "vault": str(vault),
        "expected_registry_sha256": record["asset_registry_before_sha256"],
        "inputs": inputs,
        "files": {
            "profiles.v1.json": digest(profiles_raw),
            "details.v1.json": digest(details_raw),
        },
        "missing_by_asset": {card["id"]: card["missing"] for card in details["assets"] if card.get("missing")},
        "count": len(details["assets"]),
        "duplicate_groups": details.get("duplicate_groups", []),
        "source_promotion": {
            "schema": "openrpg.medieval.source-duplicate-promotion.v1",
            "count": len(ids),
            "journal": str(journal_path.relative_to(vault).as_posix()),
            "source_support_revision": record["reduced_catalog_sha256"],
        },
    }
    stage.mkdir(parents=True)
    model_import.atomic(stage / "profiles.v1.json", profiles)
    model_import.atomic(stage / "details.v1.json", details)
    model_import.atomic(stage / "plan.json", plan)
    model_import.check_stage(vault, stage)
    model_import.check_consolidated_identities(vault, stage, plan, model_import.registry(vault))
    return plan


def publish(vault, stage, journal_path):
    env = dict(os.environ)
    env["OPENRPG_IMPORTER_SCRIPTS"] = str(SKILL)
    env["OPENRPG_PROMOTION_JOURNAL"] = str(journal_path)
    run = subprocess.run(
        [sys.executable, "-X", "utf8", "-B", str(PUBLISH), "--vault", str(vault), "--stage", str(stage)],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=env,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )
    if run.returncode:
        raise ValueError("Canonical publication failed: " + (run.stdout or "")[-1000:] + (run.stderr or "")[-2000:])
    result = json.loads(run.stdout)
    if result.get("publication", {}).get("status") not in ("applied", "unchanged"):
        raise ValueError("Canonical publication did not confirm application")
    return result


def finalize(vault, pack_id, journal_path):
    with model_import.locked(vault):
        record = read(journal_path)
        if record.get("schema") != JOURNAL_SCHEMA or Path(record["vault"]) != vault:
            raise ValueError("Promotion journal mismatch")
        reduced = base64.b64decode(record["reduced_pointer_b64"])
        if (vault / support_import.REGISTRY_REL).read_bytes() != reduced:
            raise ValueError("Source-support pointer is not the reduced promotion pointer")
        if digest(reduced) != record["reduced_pointer_sha256"]:
            raise ValueError("Reduced source pointer pin mismatch")
        registry = model_import.registry(vault)
        entry = registry["packs"][pack_id]
        details_path = vault / entry["path"] / "details.v1.json"
        details_raw = details_path.read_bytes()
        if digest(details_raw) != entry["files"]["details.v1.json"]:
            raise ValueError("Published details hash differs")
        details = json.loads(details_raw)
        by_id = {card["id"]: card for card in details["assets"]}
        for ident in record["ids"]:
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
            evidence = record["evidence"][ident]
            model_path = Path(card["model_path"])
            if not model_path.is_file() or sha_file(model_path) != evidence["model_physical_sha256"]:
                raise ValueError("Published model changed: " + ident)
            if card.get("model_sha256") != evidence["model_logical_sha256"]:
                raise ValueError("Published model pin changed: " + ident)
        reduced_pointer = json.loads(reduced)
        reduced_path = vault / support_import.safe_relative(vault, reduced_pointer["path"], "reduced catalog")
        catalog = json.loads(reduced_path.read_bytes())
        remaining = {card["id"] for card in catalog["assets"]}
        if remaining & set(record["ids"]):
            raise ValueError("A promoted identity is still active as source card")
        if len(remaining) != record["reduced_source_count"]:
            raise ValueError("Reduced source catalog count differs")
        record["state"] = "committed"
        record["model_revision"] = entry["revision"]
        record["published_details_sha256"] = digest(details_raw)
        record["closure"] = "open; storage policy and Studio verification are separate"
        model_import.atomic(journal_path, record)
        return record


def recover(vault, pack_id, journal_path):
    with model_import.locked(vault):
        record = read(journal_path)
        if record.get("schema") != JOURNAL_SCHEMA or Path(record["vault"]) != vault:
            raise ValueError("Promotion journal mismatch")
        if record.get("state") == "committed":
            return record
        registry = model_import.registry(vault)
        entry = registry["packs"][pack_id]
        reduced = base64.b64decode(record["reduced_pointer_b64"])
        previous = base64.b64decode(record["previous_pointer_b64"])
        pointer_path = vault / support_import.REGISTRY_REL
        current = pointer_path.read_bytes()
        if current not in (reduced, previous):
            raise ValueError("Source pointer changed outside this promotion")
        details_path = vault / entry["path"] / "details.v1.json"
        unchanged = (
            entry["revision"] == record.get("model_revision_before")
            and digest(details_path.read_bytes()) == record["details_before_sha256"]
        )
        if unchanged:
            if current != previous:
                support_import.atomic_write(pointer_path, previous)
            record["state"] = "source_cards_restored"
            record["model_revision"] = entry["revision"]
            record["recovery"] = "previous source pointer restored; unconsumed reduced revision left immutable"
            model_import.atomic(journal_path, record)
            return record
        # A model revision exists: the promotion must be finalized, never
        # rolled back into a duplicate identity.
        return finalize(vault, pack_id, journal_path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--vault", type=Path, default=DEFAULT_VAULT)
    parser.add_argument("--pack", required=True, help="Converted pack that owns the selected identities")
    sub = parser.add_subparsers(dest="action", required=True)
    dry = sub.add_parser("plan")
    dry.add_argument("--ids", type=Path, required=True)
    run = sub.add_parser("run")
    run.add_argument("--ids", type=Path, required=True)
    run.add_argument("--stage", type=Path, required=True)
    run.add_argument("--journal", type=Path, required=True)
    verify = sub.add_parser("finalize")
    verify.add_argument("--journal", type=Path, required=True)
    rec = sub.add_parser("recover")
    rec.add_argument("--journal", type=Path, required=True)
    args = parser.parse_args()
    vault = args.vault.resolve(strict=True)
    pack_id = args.pack
    if args.action == "plan":
        ids = json.loads(args.ids.read_text(encoding="utf-8"))
        state = support_import.load_state(vault)
        pack = current_pack(vault, pack_id)
        source_cards, models, evidence, archives = validate_selection(vault, pack_id, ids, state, pack)
        reduced, raw, revision = build_reduced(state, ids)
        support_import.validate_catalog(reduced, vault, state["packs"], state["model_ids"], [])
        print(json.dumps({
            "status": "PLAN_ONLY_NOT_APPLIED",
            "selected": len(ids),
            "source_cards_before": len(state["catalog"]["assets"]),
            "source_cards_after": len(reduced["assets"]),
            "reduced_revision": revision,
            "reduced_bytes": len(raw),
            "shared_archives": len(archives),
            "models_bytes": sum(Path(v["model_path"]).stat().st_size for v in evidence.values()),
            "full_import": False,
        }, ensure_ascii=False))
    elif args.action == "run":
        ids = json.loads(args.ids.read_text(encoding="utf-8"))
        record = begin(vault, pack_id, ids, args.journal)
        try:
            plan = build_stage(vault, pack_id, ids, args.stage, args.journal, record)
            publication = publish(vault, args.stage, args.journal)
            finished = finalize(vault, pack_id, args.journal)
            print(json.dumps({
                "status": "committed",
                "transaction": finished["transaction"],
                "model_revision": finished["model_revision"],
                "reduced_source_revision": finished["reduced_catalog_sha256"],
                "publication": publication,
            }, ensure_ascii=False))
        except Exception as error:
            try:
                finished = finalize(vault, pack_id, args.journal)
                print(json.dumps({"status": "committed_after_error", "error": str(error),
                                  "model_revision": finished["model_revision"]}, ensure_ascii=False))
            except Exception:
                try:
                    recovered = recover(vault, pack_id, args.journal)
                except Exception as recovery_error:
                    raise ValueError("Promotion failed; recovery refused: " + str(recovery_error)) from error
                raise ValueError("Promotion failed and recovered: " + str(error) + " / " + recovered["state"]) from error
    elif args.action == "finalize":
        print(json.dumps(finalize(vault, pack_id, args.journal), ensure_ascii=False))
    else:
        print(json.dumps(recover(vault, pack_id, args.journal), ensure_ascii=False))


if __name__ == "__main__":
    main()
