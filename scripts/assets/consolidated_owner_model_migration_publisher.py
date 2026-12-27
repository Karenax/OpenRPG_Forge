"""Sealed transactional publisher for consolidated-owner model migrations.

This is deliberately not a generic alias-preserving import path. It accepts
only a v2 prepared migration together with its exact input plan, re-runs the
source/owner proof under both Vault writer locks, and then delegates the active
snapshot pointer update to the canonical asset importer.
"""
from __future__ import annotations

import copy
import errno
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import uuid
import threading

import prepare_consolidated_owner_model_migration as migration
import vault_storage as storage


SCHEMA = "openrpg.consolidated-owner-model-migration-publication.v2"
STAGE_SCHEMA = migration.SCHEMA
TRANSACTION_ROOT = Path("metadata/asset-import-transactions")
CANONICAL_STAGE_ROOT = Path("metadata/asset-import-staging")
IMPORT_LOCK = Path("metadata/asset-import.lock")
WRITER_LOCK = Path(".forge-storage/WRITER.lock")
LEASE_SUFFIX = ".lease.lock"
LEASE_RECORD_SUFFIX = ".lease.json"
_LEASE_GUARD = threading.Lock()
_ACTIVE_LEASES: set[str] = set()


def _encoded(value):
    return (json.dumps(value, ensure_ascii=False, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf-8")


def _atomic_json(path: Path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(path.name + ".tmp-" + uuid.uuid4().hex)
    try:
        with temp.open("xb") as stream:
            stream.write(_encoded(value))
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temp, path)
    finally:
        if temp.exists():
            temp.unlink()


def _sha(path: Path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def _read_registry(vault: Path):
    raw_path = vault / "metadata/asset-import-registry.v1.json"
    parent = storage.confined(vault, raw_path.parent)
    path = storage.confined(vault, raw_path) if raw_path.exists() else parent / raw_path.name
    raw = path.read_bytes() if path.exists() else b""
    if not raw:
        return raw, {"schema_version": 1, "packs": {}}
    value = storage.decode_json(raw)
    if value.get("schema_version") != 1 or not isinstance(value.get("packs"), dict):
        raise ValueError("active asset registry is invalid")
    return raw, value


def _pid_alive(pid: int) -> bool:
    if pid == os.getpid():
        return True
    if os.name == "nt":
        # os.kill(pid, 0) terminates the process on Windows; it is not the
        # POSIX signal-zero existence check. Only request synchronization and
        # regard inaccessible or ambiguous processes as alive (fail closed).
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


def _read_import_lock(path: Path):
    try:
        rows = path.read_text(encoding="ascii").splitlines()
    except FileNotFoundError:
        return None
    if len(rows) not in (1, 2) or not rows[0].isdecimal() or int(rows[0]) <= 0:
        raise ValueError("asset import lock is malformed")
    token = rows[1] if len(rows) == 2 else None
    if token is not None and not re.fullmatch(r"[A-Za-z0-9._:-]{1,128}", token):
        raise ValueError("asset import lock token is malformed")
    return {"pid": int(rows[0]), "token": token}


def _read_writer_lock(path: Path):
    try:
        value = storage.decode_json(path.read_bytes())
    except FileNotFoundError:
        return None
    if not isinstance(value, dict) or not isinstance(value.get("owner"), str) or not isinstance(value.get("pid"), int):
        raise ValueError("Vault storage writer lock is malformed")
    return {"pid": value["pid"], "token": value["owner"]}


def _write_import_lock(path: Path, token: str):
    with path.open("x", encoding="ascii") as stream:
        stream.write(f"{os.getpid()}\n{token}")
        stream.flush()
        os.fsync(stream.fileno())


def _write_writer_lock(path: Path, token: str):
    with path.open("x", encoding="utf-8") as stream:
        json.dump({"owner": token, "pid": os.getpid(), "purpose": "consolidated-owner-model-migration"}, stream)
        stream.flush()
        os.fsync(stream.fileno())


def _lock_file(handle, *, nonblocking=True):
    try:
        if os.name == "nt":
            import msvcrt
            # Keep the byte-range lock outside the JSON record. Windows denies
            # reads that overlap a locked byte, and the canonical importer must
            # read the nonce/PID record while the owner holds this mutex.
            lock_offset = 4096
            handle.seek(0, os.SEEK_END)
            if handle.tell() <= lock_offset:
                handle.seek(lock_offset)
                handle.write(b"\0")
                handle.flush()
                os.fsync(handle.fileno())
            handle.seek(lock_offset)
            msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK if nonblocking else msvcrt.LK_LOCK, 1)
        else:
            import fcntl
            fcntl.flock(handle.fileno(), fcntl.LOCK_EX | (fcntl.LOCK_NB if nonblocking else 0))
    except OSError as error:
        if error.errno in (errno.EACCES, errno.EAGAIN) or getattr(error, "winerror", None) == 33:
            return False
        raise
    return True


def _unlock_file(handle):
    if os.name == "nt":
        import msvcrt
        handle.seek(4096)
        msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
    else:
        import fcntl
        fcntl.flock(handle.fileno(), fcntl.LOCK_UN)


def _acquire_transaction_lease(vault: Path, token: str):
    lock_path = vault / TRANSACTION_ROOT / (token + LEASE_SUFFIX)
    record_path = vault / TRANSACTION_ROOT / (token + LEASE_RECORD_SUFFIX)
    lock_path.parent.mkdir(parents=True, exist_ok=True)
    storage.confined(vault, lock_path.parent)
    with _LEASE_GUARD:
        if token in _ACTIVE_LEASES:
            raise ValueError("migration transaction mutex is already held in this process")
        _ACTIVE_LEASES.add(token)
    handle = None
    try:
        if lock_path.exists() or lock_path.is_symlink():
            storage.confined(vault, lock_path)
            if lock_path.is_symlink() or not lock_path.is_file():
                raise ValueError("migration transaction mutex is not a regular Vault file")
        try:
            handle = lock_path.open("x+b")
        except FileExistsError:
            handle = lock_path.open("r+b")
        storage.confined(vault, lock_path)
        if not _lock_file(handle):
            raise ValueError("migration transaction mutex is held by another process")
        if record_path.exists() or record_path.is_symlink():
            storage.confined(vault, record_path)
            if record_path.is_symlink() or not record_path.is_file():
                raise ValueError("migration lease record is not a regular Vault file")
        raw = record_path.read_bytes() if record_path.is_file() else b""
        if raw:
            existing = storage.decode_json(raw)
            if existing.get("transaction") != token:
                raise ValueError("migration transaction mutex belongs to another transaction")
        nonce = uuid.uuid4().hex
        record = {"schema": "openrpg.consolidated-owner-migration-lease.v1", "transaction": token,
                  "owner_pid": os.getpid(), "owner_nonce_sha256": hashlib.sha256(nonce.encode("ascii")).hexdigest()}
        _atomic_json(record_path, record)
        return {"path": record_path, "lock_path": lock_path, "handle": handle,
                "nonce": nonce, "owner_pid": os.getpid()}
    except BaseException:
        if handle is not None:
            try:
                if handle.closed is False:
                    handle.close()
            except OSError:
                pass
        with _LEASE_GUARD:
            _ACTIVE_LEASES.discard(token)
        raise


def _release_transaction_lease(token: str, lease):
    handle = lease.get("handle")
    if handle is not None and not handle.closed:
        try:
            _unlock_file(handle)
        except OSError:
            pass
        handle.close()
    with _LEASE_GUARD:
        _ACTIVE_LEASES.discard(token)


def _transaction_lease_is_held(path: Path, token: str, owner_pid: int, owner_nonce: str) -> bool:
    record_path = Path(path)
    if not record_path.name.endswith(LEASE_RECORD_SUFFIX):
        return False
    lock_path = record_path.with_name(record_path.name[:-len(LEASE_RECORD_SUFFIX)] + LEASE_SUFFIX)
    if not record_path.is_file() or record_path.is_symlink() or not lock_path.is_file() or lock_path.is_symlink():
        return False
    try:
        record = storage.decode_json(record_path.read_bytes())
    except (OSError, ValueError, TypeError):
        return False
    try:
        handle = lock_path.open("r+b")
    except OSError:
        return False
    try:
        if (record.get("schema") != "openrpg.consolidated-owner-migration-lease.v1"
                or record.get("transaction") != token or record.get("owner_pid") != owner_pid
                or record.get("owner_nonce_sha256") != hashlib.sha256(owner_nonce.encode("ascii")).hexdigest()):
            return False
        if _lock_file(handle):
            _unlock_file(handle)
            return False
        return True
    except (OSError, ValueError, TypeError):
        return False
    finally:
        handle.close()


def _acquire_locks(vault: Path, token: str):
    lease = _acquire_transaction_lease(vault, token)
    import_path = vault / IMPORT_LOCK
    writer_path = vault / WRITER_LOCK
    created = []
    try:
        storage.confined(vault, import_path.parent)
        storage.confined(vault, writer_path.parent)
        if import_path.exists():
            storage.confined(vault, import_path)
        if writer_path.exists():
            storage.confined(vault, writer_path)
        existing = [(_read_writer_lock(writer_path), writer_path, "writer"),
                    (_read_import_lock(import_path), import_path, "import")]
        for record, _, label in existing:
            if record is None:
                continue
            if record["token"] != token:
                raise ValueError(f"foreign {label} lock is present")
            if record["pid"] != os.getpid() and _pid_alive(record["pid"]):
                raise ValueError(f"migration transaction is still active in another process ({label} lock)")
        if _read_writer_lock(writer_path) is None:
            _write_writer_lock(writer_path, token)
            created.append(writer_path)
        elif _read_writer_lock(writer_path)["pid"] != os.getpid():
            _atomic_json(writer_path, {"owner": token, "pid": os.getpid(), "purpose": "consolidated-owner-model-migration-recovery"})
        if _read_import_lock(import_path) is None:
            _write_import_lock(import_path, token)
            created.append(import_path)
        elif _read_import_lock(import_path)["pid"] != os.getpid():
            temp = import_path.with_name(import_path.name + ".tmp-" + uuid.uuid4().hex)
            with temp.open("x", encoding="ascii") as stream:
                stream.write(f"{os.getpid()}\n{token}")
                stream.flush()
                os.fsync(stream.fileno())
            os.replace(temp, import_path)
        return import_path, writer_path, lease
    except BaseException:
        # A partial acquisition is safe to release only when it was created by
        # this invocation; previously retained crash locks remain for recovery.
        for path in reversed(created):
            try:
                if path == import_path:
                    record = _read_import_lock(path)
                else:
                    record = _read_writer_lock(path)
                if record is not None and record["pid"] == os.getpid() and record["token"] == token:
                    path.unlink()
            except FileNotFoundError:
                pass
        _release_transaction_lease(token, lease)
        raise


def _release_locks(paths, token: str):
    import_path, writer_path, lease = paths
    try:
        writer = _read_writer_lock(writer_path)
        importer = _read_import_lock(import_path)
        if writer is not None:
            if writer["token"] != token:
                raise ValueError("Vault writer lock changed before release")
            if writer["pid"] != os.getpid():
                raise ValueError("Vault writer lock owner process changed before release")
        if importer is not None:
            if importer["token"] != token:
                raise ValueError("asset import lock changed before release")
            if importer["pid"] != os.getpid():
                raise ValueError("asset import lock owner process changed before release")
        if writer is not None:
            writer_path.unlink()
        if importer is not None:
            import_path.unlink()
    finally:
        _release_transaction_lease(token, lease)


def _load_importer(importer_scripts: Path):
    importer_scripts = Path(importer_scripts).resolve(strict=True)
    sys.path.insert(0, str(importer_scripts))
    path = importer_scripts / "asset_import.py"
    spec = importlib.util.spec_from_file_location("openrpg_consolidated_owner_migration_importer", path)
    if spec is None or spec.loader is None:
        raise ValueError("canonical asset importer is unavailable")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def _transaction_identity(vault: Path, stage: Path, input_plan_path: Path, plan: dict, manifest: dict):
    basis = {
        "schema": SCHEMA,
        "vault": str(vault.resolve()),
        "pack_id": plan["pack_id"],
        "base_revision": plan["base_revision"],
        "base_registry_sha256": manifest["base_registry_sha256"],
        "migration_manifest_sha256": _sha(stage / "migration.json"),
        "input_plan_sha256": _sha(input_plan_path),
        "new_revision": manifest["pack"]["revision"],
    }
    token = hashlib.sha256(_encoded(basis)).hexdigest()[:32]
    return token, basis


def _verify_sealed_stage(vault: Path, stage: Path, input_plan_path: Path, importer_scripts: Path,
                         *, repo_root: Path, inspector=None, allow_published=False):
    vault = Path(vault).resolve(strict=True)
    stage = Path(stage).resolve(strict=True)
    repo_root = Path(repo_root).resolve(strict=True)
    asset_root = (repo_root / ".build/asset-conversion").resolve(strict=True)
    migration.confined(asset_root, stage)
    plan_path = Path(input_plan_path).resolve(strict=True)
    migration.confined(repo_root / ".build", plan_path)
    input_plan = migration.read_json(plan_path)
    if input_plan.get("schema") != migration.PLAN_SCHEMA:
        raise ValueError("migration publisher requires the exact v2 owner input plan")
    manifest = migration.read_json(stage / "migration.json")
    registry_raw, registry = _read_registry(vault)
    pack = registry.get("packs", {}).get(input_plan["pack_id"])
    base_entry_override = None
    published_history = None
    is_published = bool(pack and pack.get("revision") == manifest.get("pack", {}).get("revision"))
    if is_published:
        if not allow_published:
            raise ValueError("owner migration stage is already published; use sealed recovery/replay")
        expected_files = {name: manifest["pack"][name] for name in ("details.v1.json", "profiles.v1.json")}
        transition = _find_transition_import_event(vault, input_plan["pack_id"], manifest["base_revision"],
                                                  manifest["pack"]["revision"], expected_files)
        history_path = None
        history_event = None
        history_id = None
        if transition is not None:
            history_path, history_event = transition
            history_id = history_path.stem
        if history_id is None or history_event is None:
            raise ValueError("published owner transition lacks canonical history evidence")
        event = history_event
        base_entry_override = event.get("previous")
        if (not isinstance(base_entry_override, dict)
                or base_entry_override.get("revision") != manifest["base_revision"]
                or base_entry_override.get("files", {}).get("details.v1.json") != manifest["base_details_sha256"]
                or base_entry_override.get("files", {}).get("profiles.v1.json") != manifest["base_profiles_sha256"]):
            raise ValueError("canonical history does not prove the exact previous owner snapshot")
        published_history = {"path": history_path, "transaction": history_id, "event": event}
    elif allow_published and isinstance(pack, dict) and pack.get("revision") == manifest.get("base_revision"):
        if (pack.get("files", {}).get("details.v1.json") != manifest.get("base_details_sha256")
                or pack.get("files", {}).get("profiles.v1.json") != manifest.get("base_profiles_sha256")):
            raise ValueError("active rolled-back base differs from sealed owner snapshot")
        base_entry_override = pack
    result = migration.verify_stage(vault, input_plan, stage, inspector=inspector, repo_root=repo_root,
                                    base_entry_override=base_entry_override)
    manifest = migration.read_json(stage / "migration.json")
    if manifest.get("schema") != STAGE_SCHEMA or manifest.get("state") != "prepared_only":
        raise ValueError("publisher accepts only a prepared v2 migration stage")
    if manifest.get("published") is not False or manifest.get("models_removed") != 0:
        raise ValueError("migration stage has invalid publication/retirement flags")
    if result["new_revision"] != manifest["pack"]["revision"]:
        raise ValueError("verified migration revision differs from stage seal")
    if is_published:
        if (manifest.get("base_registry_sha256") != input_plan.get("registry_sha256")
                or not isinstance(pack, dict)
                or pack.get("files", {}).get("details.v1.json") != manifest["pack"]["details.v1.json"]
                or pack.get("files", {}).get("profiles.v1.json") != manifest["pack"]["profiles.v1.json"]):
            raise ValueError("active published snapshot differs from sealed migration transition")
    elif base_entry_override is not None:
        if (not isinstance(pack, dict)
                or pack.get("revision") != manifest["base_revision"]
                or pack.get("files", {}).get("details.v1.json") != manifest["base_details_sha256"]
                or pack.get("files", {}).get("profiles.v1.json") != manifest["base_profiles_sha256"]):
            raise ValueError("retained base snapshot differs from sealed owner pins")
    elif (storage.sha(registry_raw) != manifest["base_registry_sha256"]
          or not isinstance(pack, dict)
          or pack.get("revision") != manifest["base_revision"]
          or pack.get("files", {}).get("details.v1.json") != manifest["base_details_sha256"]
          or pack.get("files", {}).get("profiles.v1.json") != manifest["base_profiles_sha256"]):
        raise ValueError("active owner/base pins differ from the sealed migration stage")
    owners = {item["owner_id"] for item in input_plan["updates"]}
    operations = manifest.get("owner_model_migrations")
    if not isinstance(operations, list) or {item.get("owner_id") for item in operations} != owners:
        raise ValueError("migration transition owner IDs differ from input plan")
    details = migration.read_json(stage / "details.v1.json")
    details_by_id = {card.get("id"): card for card in details["assets"]}
    models = []
    for update, operation in zip(input_plan["updates"], operations, strict=True):
        owner_id = update["owner_id"]
        card = details_by_id.get(owner_id)
        expected_path = str(vault / "normalized/models" / (update["candidate_model_sha256"] + ".glb"))
        if (operation.get("owner_id") != owner_id
                or operation.get("retired_alias_id") != update["retired_alias_id"]
                or operation.get("lod") != update["lod"]
                or operation.get("previous_model", {}).get("sha256") != update["expected_old_model_sha256"]
                or operation.get("new_model", {}).get("sha256") != update["candidate_model_sha256"]
                or operation.get("new_model", {}).get("path") != expected_path
                or not isinstance(card, dict)
                or card.get("model_path") != expected_path
                or card.get("model_sha256") != update["candidate_model_sha256"]):
            raise ValueError("sealed owner transition differs from its stage/input plan")
        candidate = stage / "models" / (update["candidate_model_sha256"] + ".glb")
        if migration.sha256_file(candidate) != update["candidate_model_sha256"]:
            raise ValueError("sealed migration candidate model changed")
        models.append({"owner_id": owner_id, "candidate_sha256": update["candidate_model_sha256"],
                       "candidate_path": str(candidate), "target_path": expected_path,
                       "previous_model": copy.deepcopy(operation["previous_model"]),
                       "aliases_sha256": operation["alias_sha256"],
                       "source_metadata_sha256": operation["source_metadata_sha256"]})
    token, basis = _transaction_identity(vault, stage, plan_path, input_plan, manifest)
    return {"vault": vault, "stage": stage, "input_plan_path": plan_path, "input_plan": input_plan,
            "manifest": manifest, "result": result, "registry_raw": registry_raw, "registry": registry,
            "token": token, "basis": basis, "models": models, "importer": _load_importer(importer_scripts),
            "repo_root": repo_root, "is_published": is_published, "published_history": published_history}


def _target_digest(vault: Path, target: Path):
    return storage.digest(vault, target)


def _ensure_model_targets(verified, journal_path: Path, journal: dict, *, checkpoint=None):
    vault = verified["vault"]
    targets = journal["models"]
    progress_by_owner = {row["owner_id"]: row for row in journal["model_progress"]}
    for row in targets:
        progress = progress_by_owner[row["owner_id"]]
        target = Path(row["target_path"])
        candidate = Path(row["candidate_path"])
        if target.exists():
            storage.confined(vault, target)
            if _target_digest(vault, target) != row["candidate_sha256"]:
                raise ValueError("content-addressed model target has a different logical hash")
            progress["available"] = True
            with target.open("rb") as stream:
                progress["storage_format"] = "ORPVLT1" if stream.read(8) == storage.MAGIC else "raw"
            _atomic_json(journal_path, journal)
            continue
        if not candidate.is_file() or migration.sha256_file(candidate) != row["candidate_sha256"]:
            raise ValueError("sealed migration candidate is missing or changed")
        target.parent.mkdir(parents=True, exist_ok=True)
        storage.confined(vault, target.parent)
        temp = target.with_name("." + target.name + "." + journal["transaction"] + ".tmp")
        if temp.exists():
            storage.confined(vault, temp)
            if temp.is_symlink() or not temp.is_file():
                raise ValueError("transaction model temporary is not a regular file")
            if migration.sha256_file(temp) == row["candidate_sha256"]:
                os.rename(temp, target)
                progress["available"] = True
                progress["installed_by_transaction"] = True
                progress["storage_format"] = "raw"
                if str(target) not in journal["created_model_paths"]:
                    journal["created_model_paths"].append(str(target))
                _atomic_json(journal_path, journal)
                continue
            # This exact hidden sibling is reserved by the transaction token;
            # an interrupted partial copy can be safely rebuilt from its pin.
            temp.unlink()
        try:
            with candidate.open("rb") as source, temp.open("xb") as output:
                shutil.copyfileobj(source, output, 1024 * 1024)
                output.flush()
                os.fsync(output.fileno())
            if migration.sha256_file(temp) != row["candidate_sha256"]:
                raise ValueError("installed candidate physical hash differs")
            os.rename(temp, target)
        finally:
            if temp.exists():
                temp.unlink()
        if _target_digest(vault, target) != row["candidate_sha256"]:
            raise ValueError("installed candidate logical hash differs")
        progress["available"] = True
        progress["installed_by_transaction"] = True
        progress["storage_format"] = "raw"
        if str(target) not in journal["created_model_paths"]:
            journal["created_model_paths"].append(str(target))
        _atomic_json(journal_path, journal)
    journal["state"] = "models_installed"
    _atomic_json(journal_path, journal)
    if checkpoint:
        checkpoint("after_models_installed", journal)


def _canonical_plan(verified, journal):
    importer = verified["importer"]
    details_path = verified["stage"] / "details.v1.json"
    profiles_path = verified["stage"] / "profiles.v1.json"
    details = migration.read_json(details_path)
    details_ids = {row["id"] for row in details["assets"]}
    measured_ids = [row["owner_id"] for row in verified["models"]]
    if not set(measured_ids) <= details_ids:
        raise ValueError("migration owners are missing from staged details")
    inputs = {}
    pngs = {}
    for card in details["assets"]:
        guarded, physical = importer.guarded_preview_inputs(verified["vault"], card)
        inputs.update(guarded)
        pngs.update(physical)
    plan = {
        "schema_version": 1,
        "pack_id": verified["input_plan"]["pack_id"],
        "revision": verified["manifest"]["pack"]["revision"],
        "vault": str(verified["vault"]),
        "expected_registry_sha256": verified["manifest"]["base_registry_sha256"],
        "files": {"details.v1.json": verified["manifest"]["pack"]["details.v1.json"],
                  "profiles.v1.json": verified["manifest"]["pack"]["profiles.v1.json"]},
        "inputs": inputs,
        "physical_png_inputs": pngs,
        "merge": {"measured_asset_ids": measured_ids,
                  "consolidated_owner_migration": {
                      "schema": "openrpg.consolidated-owner-model-migration-seal.v1",
                      "transaction": journal["transaction"],
                      "stage": str(verified["stage"]),
                      "migration_manifest_sha256": _sha(verified["stage"] / "migration.json"),
                      "input_plan": str(verified["input_plan_path"]),
                      "input_plan_sha256": _sha(verified["input_plan_path"]),
                      "base_revision": verified["manifest"]["base_revision"],
                      "base_registry_sha256": verified["manifest"]["base_registry_sha256"],
                      "transition_sha256": migration.canonical_sha256(verified["manifest"]["owner_model_migrations"]),
                      "owner_ids": measured_ids,
                      "lease_path": str(verified["vault"] / TRANSACTION_ROOT / (journal["transaction"] + LEASE_RECORD_SUFFIX)),
                      "canonical_stage": str(verified["vault"] / CANONICAL_STAGE_ROOT / journal["transaction"]),
                  },
                  "migration_manifest_sha256": _sha(verified["stage"] / "migration.json"),
                  "migration_input_plan_sha256": _sha(verified["input_plan_path"])},
    }
    return plan


def _prepare_canonical_stage(verified, journal_path: Path, journal: dict):
    vault = verified["vault"]
    root = vault / CANONICAL_STAGE_ROOT
    root.mkdir(parents=True, exist_ok=True)
    storage.confined(vault, root)
    stage = root / journal["transaction"]
    plan = _canonical_plan(verified, journal)
    files = {"details.v1.json": (verified["stage"] / "details.v1.json").read_bytes(),
             "profiles.v1.json": (verified["stage"] / "profiles.v1.json").read_bytes()}
    encoded_plan = _encoded(plan)
    if stage.exists():
        if not stage.is_dir():
            raise ValueError("canonical migration stage path is not a directory")
        expected = {"plan.json": encoded_plan, **files}
        actual = {path.name: path.read_bytes() for path in stage.iterdir() if path.is_file()}
        if actual != expected:
            raise ValueError("existing canonical migration stage differs from sealed transition")
    else:
        temp = root / (".s-" + journal["transaction"] + ".tmp")
        if temp.exists():
            storage.confined(vault, temp)
            if temp.is_symlink() or not temp.is_dir():
                raise ValueError("canonical stage temporary is not a transaction directory")
            allowed = {"plan.json", "details.v1.json", "profiles.v1.json"}
            entries = list(temp.iterdir())
            for path in entries:
                storage.confined(vault, path)
            if any(path.name not in allowed or path.is_symlink() or not path.is_file() for path in entries):
                raise ValueError("canonical stage temporary contains an unowned entry")
            shutil.rmtree(temp)
        temp.mkdir(exist_ok=False)
        try:
            for name, raw in {"plan.json": encoded_plan, **files}.items():
                with (temp / name).open("xb") as stream:
                    stream.write(raw)
                    stream.flush()
                    os.fsync(stream.fileno())
            os.rename(temp, stage)
        except BaseException:
            if temp.exists():
                shutil.rmtree(temp)
            raise
    journal["canonical_stage"] = str(stage)
    journal["canonical_plan_sha256"] = hashlib.sha256(encoded_plan).hexdigest()
    journal["state"] = "canonical_stage_ready"
    _atomic_json(journal_path, journal)
    return stage, plan


def _ensure_canonical_snapshot(verified, journal_path: Path, journal: dict, *, checkpoint=None):
    """Atomically materialize the immutable importer snapshot before pointer swap."""
    vault = verified["vault"]
    pack_id = verified["input_plan"]["pack_id"]
    revision = verified["manifest"]["pack"]["revision"]
    pack_root = vault / "metadata/asset-import-revisions" / pack_id
    pack_root.mkdir(parents=True, exist_ok=True)
    storage.confined(vault, pack_root)
    target = pack_root / revision
    expected = {name: verified["manifest"]["pack"][name] for name in ("details.v1.json", "profiles.v1.json")}
    if target.exists():
        storage.confined(vault, target)
        names = {path.name for path in target.iterdir() if path.is_file()}
        if names != set(expected):
            raise ValueError("existing canonical revision snapshot has an unexpected file set")
        for name, pin in expected.items():
            if storage.sha((target / name).read_bytes()) != pin:
                raise ValueError("existing canonical revision snapshot differs from sealed stage")
    else:
        # Keep the temporary path short for Windows Vaults near MAX_PATH; the
        # transaction token still makes the sibling unique and recoverable.
        temp = pack_root / (".m-" + journal["transaction"] + ".tmp")
        if temp.exists():
            storage.confined(vault, temp)
            if temp.is_symlink() or not temp.is_dir():
                raise ValueError("canonical revision temporary is not a transaction directory")
            allowed = set(expected)
            entries = list(temp.iterdir())
            for path in entries:
                storage.confined(vault, path)
            if any(path.name not in allowed or path.is_symlink() or not path.is_file() for path in entries):
                raise ValueError("canonical revision temporary contains an unowned entry")
            shutil.rmtree(temp)
        temp.mkdir(exist_ok=False)
        try:
            for name in expected:
                raw = (verified["stage"] / name).read_bytes()
                if storage.sha(raw) != expected[name]:
                    raise ValueError("sealed snapshot metadata changed before canonical staging")
                with (temp / name).open("xb") as stream:
                    stream.write(raw)
                    stream.flush()
                    os.fsync(stream.fileno())
            try:
                os.rename(temp, target)
            except FileExistsError:
                if not target.is_dir():
                    raise
                for name, pin in expected.items():
                    if storage.sha((target / name).read_bytes()) != pin:
                        raise ValueError("concurrent canonical snapshot conflicts with sealed stage")
        finally:
            if temp.exists():
                shutil.rmtree(temp)
    journal["canonical_snapshot_path"] = str(target)
    journal["canonical_snapshot_files"] = expected
    journal["state"] = "canonical_snapshot_ready"
    _atomic_json(journal_path, journal)
    if checkpoint:
        checkpoint("after_snapshot_install", journal)


def _active_pack(vault: Path, pack_id: str):
    raw, registry = _read_registry(vault)
    return raw, registry, registry.get("packs", {}).get(pack_id)


def _verify_published_snapshot(vault: Path, pack_id: str, expected_revision: str, expected_files: dict):
    _, registry, entry = _active_pack(vault, pack_id)
    if not isinstance(entry, dict) or entry.get("revision") != expected_revision or entry.get("files") != expected_files:
        return None
    snapshot_root = storage.confined(vault, vault / entry["path"])
    for name, pin in expected_files.items():
        path = storage.confined(vault, snapshot_root / name)
        if storage.sha(path.read_bytes()) != pin:
            raise ValueError("published immutable snapshot hash differs")
    details = migration.read_json(snapshot_root / "details.v1.json")
    aliases = {}
    for row in details.get("assets", []):
        aliases[row["id"]] = {
            "consolidated_sources": migration.canonical_sha256(row.get("consolidated_sources", [])),
            "consolidated_variants": migration.canonical_sha256(row.get("consolidated_variants", [])),
        }
    return {"entry": entry, "aliases_sha256_by_owner": aliases}


def _base_pack_entry(verified):
    published = verified.get("published_history")
    if published is not None:
        return copy.deepcopy(published["event"].get("previous"))
    return copy.deepcopy(verified["registry"].get("packs", {}).get(verified["input_plan"]["pack_id"]))


def _expected_canonical_entry(importer, vault: Path, pack_id: str, revision: str,
                              files: dict, transaction: str, previous: dict):
    entry = {"revision": revision,
             "path": f"metadata/asset-import-revisions/{pack_id}/{revision}",
             "files": copy.deepcopy(files), "transaction": transaction}
    entry["history"] = importer.retained_history(vault, previous, entry)
    return entry


def _validate_canonical_event(verified, journal: dict, path: Path, event: dict, state: str):
    """Validate the complete canonical importer event before replay/finalization."""
    vault = verified["vault"]
    pack_id = journal["pack_id"]
    transaction = path.stem
    previous = journal.get("base_pack_entry")
    files = {name: verified["manifest"]["pack"][name] for name in ("details.v1.json", "profiles.v1.json")}
    expected_next = _expected_canonical_entry(verified["importer"], vault, pack_id,
                                               journal["new_revision"], files, transaction, previous)
    if (event.get("schema_version") != 1 or event.get("operation") != "apply"
            or event.get("state") != state or event.get("pack_id") != pack_id
            or event.get("previous") != previous or event.get("next") != expected_next):
        raise ValueError("canonical import event differs from exact sealed base/next pointers")
    root = storage.confined(vault, vault / expected_next["path"])
    for name, pin in files.items():
        if storage.sha((root / name).read_bytes()) != pin:
            raise ValueError("prepared canonical snapshot differs from sealed migration files")
    details = migration.read_json(root / "details.v1.json")
    aliases = {row["id"]: {"consolidated_sources": migration.canonical_sha256(row.get("consolidated_sources", [])),
                            "consolidated_variants": migration.canonical_sha256(row.get("consolidated_variants", []))}
               for row in details.get("assets", [])}
    for row in journal["models"]:
        if aliases.get(row["owner_id"]) != row["aliases_sha256"]:
            raise ValueError("prepared canonical snapshot changes sealed consolidated aliases")
    return expected_next


def _commit_prepared_import_event(verified, journal: dict, event_path: Path, event: dict,
                                  current_raw: bytes, registry: dict, current_entry: dict):
    expected_next = _validate_canonical_event(verified, journal, event_path, event, "prepared")
    if current_entry != journal.get("base_pack_entry"):
        raise ValueError("prepared canonical event no longer starts at its exact active base pointer")
    event_bytes = event_path.read_bytes()
    recheck_raw, recheck_registry, recheck_entry = _active_pack(verified["vault"], journal["pack_id"])
    if (recheck_raw != current_raw or recheck_registry != registry or recheck_entry != current_entry
            or event_path.read_bytes() != event_bytes):
        raise ValueError("canonical prepared-event recovery lost its active base/event compare-and-swap")
    next_registry = copy.deepcopy(registry)
    next_registry["packs"][journal["pack_id"]] = expected_next
    verified["importer"].atomic(verified["importer"].index_path(verified["vault"]), next_registry)
    active_raw, _, active_entry = _active_pack(verified["vault"], journal["pack_id"])
    if active_entry != expected_next:
        raise ValueError("canonical prepared-event pointer recovery did not activate its exact next pointer")
    current_event = storage.decode_json(event_path.read_bytes())
    if current_event != event:
        raise ValueError("canonical prepared event changed after pointer recovery")
    current_event["state"] = "committed"
    verified["importer"].atomic(event_path, current_event)
    committed = storage.decode_json(event_path.read_bytes())
    _validate_canonical_event(verified, journal, event_path, committed, "committed")
    return active_raw, expected_next, {"status": "recovered_prepared_apply", "transaction": event_path.stem,
                                      "revision": expected_next["revision"], "path": expected_next["path"]}


def _finalize_active_prepared_event(verified, journal: dict, event_path: Path, event: dict,
                                    current_raw: bytes, current_entry: dict):
    expected_next = _validate_canonical_event(verified, journal, event_path, event, "prepared")
    if current_entry != expected_next:
        raise ValueError("active registry does not match the prepared canonical event next pointer")
    registry_path = verified["importer"].index_path(verified["vault"])
    if registry_path.read_bytes() != current_raw or event_path.read_bytes() != _encoded(event):
        raise ValueError("prepared canonical event finalization lost its registry/event compare-and-swap")
    event["state"] = "committed"
    verified["importer"].atomic(event_path, event)
    committed = storage.decode_json(event_path.read_bytes())
    _validate_canonical_event(verified, journal, event_path, committed, "committed")
    return event_path.stem


def _record_index_invalidation(journal: dict, before_raw: bytes, after_raw: bytes):
    before_sha = journal.get("base_registry_sha256") or storage.sha(before_raw)
    after_sha = storage.sha(after_raw)
    journal["semantic_index_invalidation"] = {
        "state": "pending_full_active_catalog_refresh" if before_sha != after_sha else "unchanged_registry",
        "previous_registry_sha256": before_sha,
        "current_registry_sha256": after_sha,
        "required_scope": "entire active catalog",
        "semantic_index_updated": False,
        "index_revision_verified": False,
    }


def _matching_import_events(vault: Path, pack_id: str, base_revision: str, next_revision: str,
                            files: dict, states=("committed",)):
    root = vault / "metadata/asset-import-history"
    if not root.is_dir():
        return []
    matches = []
    for path in root.glob("*.json"):
        try:
            event = storage.decode_json(path.read_bytes())
        except (OSError, ValueError):
            continue
        previous = event.get("previous")
        next_entry = event.get("next")
        if (event.get("schema_version") == 1 and event.get("operation") == "apply"
                and event.get("state") in states and event.get("pack_id") == pack_id
                and isinstance(previous, dict) and previous.get("revision") == base_revision
                and isinstance(next_entry, dict) and next_entry.get("revision") == next_revision
                and next_entry.get("files") == files):
            if (next_entry.get("transaction") != path.stem
                    or next_entry.get("path") != f"metadata/asset-import-revisions/{pack_id}/{next_revision}"):
                continue
            matches.append((path, event))
    return matches


def _find_commit_journal(vault: Path, pack_id: str, base_revision: str, next_revision: str, files: dict):
    matches = _matching_import_events(vault, pack_id, base_revision, next_revision, files, states=("committed",))
    if len(matches) > 1:
        raise ValueError("multiple canonical history entries match the sealed migration")
    return matches[0][0].stem if matches else None


def _find_prepared_import_event(vault: Path, pack_id: str, base_revision: str, next_revision: str, files: dict):
    matches = _matching_import_events(vault, pack_id, base_revision, next_revision, files, states=("prepared",))
    if len(matches) > 1:
        raise ValueError("multiple prepared canonical importer events match the sealed migration")
    return matches[0] if matches else None


def _find_transition_import_event(vault: Path, pack_id: str, base_revision: str,
                                  next_revision: str, files: dict):
    matches = _matching_import_events(vault, pack_id, base_revision, next_revision, files,
                                      states=("prepared", "committed"))
    if len(matches) > 1:
        raise ValueError("multiple canonical history entries match the sealed migration transition")
    return matches[0] if matches else None


def _run_importer(verified, command, token, lease, canonical_runner=None):
    env = dict(os.environ, OPENRPG_ASSET_IMPORT_TRANSACTION=token,
               OPENRPG_ASSET_IMPORT_MIGRATION_NONCE=lease["nonce"],
               OPENRPG_ASSET_IMPORT_MIGRATION_OWNER_PID=str(lease["owner_pid"]),
               OPENRPG_ASSET_IMPORT_MIGRATION_STAGE=str(verified["stage"]),
               OPENRPG_ASSET_IMPORT_MIGRATION_INPUT_PLAN=str(verified["input_plan_path"]),
               OPENRPG_ASSET_IMPORT_MIGRATION_CANONICAL_STAGE=str(
                   verified["vault"] / CANONICAL_STAGE_ROOT / token),
               OPENRPG_IMPORTER_SCRIPTS=str(Path(verified["importer"].__file__).resolve().parent),
               OPENRPG_ASSET_VAULT=str(verified["vault"]),
               OPENRPG_FORGE_ROOT=str(verified["repo_root"]))
    if canonical_runner is not None:
        return canonical_runner(verified, command, token, env)
    result = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", env=env)
    try:
        payload = json.loads(result.stdout)
    except json.JSONDecodeError:
        payload = {"stdout": result.stdout[-2000:], "stderr": result.stderr[-2000:]}
    if result.returncode:
        raise ValueError("canonical importer refused sealed migration: " + json.dumps(payload, ensure_ascii=False))
    return payload


def _commit_locked(verified, journal_path: Path, journal: dict, locks, *, checkpoint=None, canonical_runner=None):
    vault = verified["vault"]
    importer_path = verified["importer"].__file__
    current_raw, registry, current_entry = _active_pack(vault, verified["input_plan"]["pack_id"])
    base_sha = verified["manifest"]["base_registry_sha256"]
    base_revision = verified["manifest"]["base_revision"]
    new_revision = verified["manifest"]["pack"]["revision"]
    file_pins = {name: verified["manifest"]["pack"][name] for name in ("details.v1.json", "profiles.v1.json")}
    published = _verify_published_snapshot(vault, verified["input_plan"]["pack_id"], new_revision, file_pins)
    if published is not None:
        transition = _find_transition_import_event(vault, verified["input_plan"]["pack_id"],
                                                  base_revision, new_revision, file_pins)
        if transition is not None and transition[1].get("state") == "committed":
            history_path, history_event = transition
            history_id = history_path.stem
            _validate_canonical_event(verified, journal, history_path, history_event, "committed")
        else:
            if transition is None:
                raise ValueError("active revision matches stage but no canonical history proves this migration transition")
            history_path, history_event = transition
            history_id = _finalize_active_prepared_event(verified, journal, history_path,
                                                         history_event, current_raw, current_entry)
            current_raw, _, current_entry = _active_pack(vault, verified["input_plan"]["pack_id"])
        for row in journal["models"]:
            target = Path(row["target_path"])
            if _target_digest(vault, target) != row["candidate_sha256"]:
                raise ValueError("published candidate model is missing or differs")
        journal["canonical_transaction"] = history_id or current_entry.get("transaction")
        journal["state"] = "committed"
        journal["published_registry_sha256"] = storage.sha(current_raw)
        _record_index_invalidation(journal, verified["registry_raw"], current_raw)
        _atomic_json(journal_path, journal)
        _release_locks(locks, journal["transaction"])
        return {"status": "already_published", "revision": new_revision,
                "transaction": journal["transaction"], "semantic_index_updated": False,
                "semantic_index_invalidation": journal["semantic_index_invalidation"]}
    if storage.sha(current_raw) != base_sha or not isinstance(current_entry, dict) or current_entry.get("revision") != base_revision:
        journal["state"] = "concurrent_registry_conflict"
        journal["concurrent_registry_sha256"] = storage.sha(current_raw)
        _atomic_json(journal_path, journal)
        _release_locks(locks, journal["transaction"])
        raise ValueError("concurrent registry commit detected; registry preserved and migration stopped")
    _ensure_model_targets(verified, journal_path, journal, checkpoint=checkpoint)
    # Recheck the sealed base immediately before creating a canonical importer
    # stage and again immediately before apply. The generic publisher cannot
    # consume a v2 stage without the input-plan seal this code verifies.
    current_raw, _, _ = _active_pack(vault, verified["input_plan"]["pack_id"])
    if storage.sha(current_raw) != base_sha:
        journal["state"] = "concurrent_registry_conflict"
        journal["concurrent_registry_sha256"] = storage.sha(current_raw)
        _atomic_json(journal_path, journal)
        _release_locks(locks, journal["transaction"])
        raise ValueError("registry changed after model installation; canonical apply refused")
    canonical_stage, plan = _prepare_canonical_stage(verified, journal_path, journal)
    # Verify the generated importer stage through the canonical importer before
    # invoking its apply entry point. This checks every guarded catalog input.
    _, canonical_plan = verified["importer"].check_stage(vault, canonical_stage)
    if canonical_plan != plan or _sha(canonical_stage / "plan.json") != journal["canonical_plan_sha256"]:
        raise ValueError("generated canonical plan differs from sealed migration transition")
    _ensure_canonical_snapshot(verified, journal_path, journal, checkpoint=checkpoint)
    current_raw, _, _ = _active_pack(vault, verified["input_plan"]["pack_id"])
    if storage.sha(current_raw) != base_sha:
        journal["state"] = "concurrent_registry_conflict"
        journal["concurrent_registry_sha256"] = storage.sha(current_raw)
        _atomic_json(journal_path, journal)
        _release_locks(locks, journal["transaction"])
        raise ValueError("concurrent registry commit detected before canonical apply")
    transition = _find_transition_import_event(vault, verified["input_plan"]["pack_id"],
                                               base_revision, new_revision, file_pins)
    if transition is not None and transition[1].get("state") == "prepared":
        event_path, event = transition
        published_raw, recovered_entry, payload = _commit_prepared_import_event(
            verified, journal, event_path, event, current_raw, registry, current_entry)
    elif transition is not None:
        raise ValueError("a committed migration event exists while its base pointer is active; refusing duplicate apply")
    else:
        command = [sys.executable, str(importer_path), "--vault", str(vault), "apply", "--stage", str(canonical_stage)]
        payload = _run_importer(verified, command, journal["transaction"], locks[2], canonical_runner)
        published_raw, _, recovered_entry = _active_pack(vault, verified["input_plan"]["pack_id"])
    if checkpoint:
        checkpoint("after_importer_apply", journal)
    published = _verify_published_snapshot(vault, verified["input_plan"]["pack_id"], new_revision, file_pins)
    if published is None:
        raise ValueError("canonical importer returned without activating the exact migration snapshot")
    if any(published["aliases_sha256_by_owner"].get(row["owner_id"]) != row["aliases_sha256"]
           for row in journal["models"]):
        raise ValueError("published consolidated aliases differ from sealed owner transition")
    for row in journal["models"]:
        target = Path(row["target_path"])
        if _target_digest(vault, target) != row["candidate_sha256"]:
            raise ValueError("published model logical hash differs from sealed candidate")
    journal["canonical_transaction"] = payload.get("transaction") or _find_commit_journal(
        vault, verified["input_plan"]["pack_id"], base_revision, new_revision, file_pins)
    journal["state"] = "committed"
    journal["published_registry_sha256"] = storage.sha(published_raw)
    journal["canonical_result"] = payload
    _record_index_invalidation(journal, verified["registry_raw"], published_raw)
    _atomic_json(journal_path, journal)
    _release_locks(locks, journal["transaction"])
    return {"status": "published", "revision": new_revision, "transaction": journal["transaction"],
            "semantic_index_updated": False, "semantic_index_invalidation": journal["semantic_index_invalidation"],
            "canonical_publication": payload}


def _new_journal(verified):
    token = verified["token"]
    manifest = verified["manifest"]
    base_raw = verified["registry_raw"]
    return {
        "schema": SCHEMA,
        "transaction": token,
        "state": "prepared",
        "vault": str(verified["vault"]),
        "pack_id": verified["input_plan"]["pack_id"],
        "base_revision": manifest["base_revision"],
        "base_registry_sha256": storage.sha(base_raw),
        "base_details_sha256": manifest["base_details_sha256"],
        "base_profiles_sha256": manifest["base_profiles_sha256"],
        "new_revision": manifest["pack"]["revision"],
        "migration_stage": str(verified["stage"]),
        "migration_manifest_sha256": _sha(verified["stage"] / "migration.json"),
        "migration_input_plan": str(verified["input_plan_path"]),
        "input_plan_sha256": _sha(verified["input_plan_path"]),
        "base_pack_entry": _base_pack_entry(verified),
        "transition_sha256": migration.canonical_sha256(manifest["owner_model_migrations"]),
        "models": copy.deepcopy(verified["models"]),
        "model_progress": [{"owner_id": row["owner_id"], "available": False,
                            "installed_by_transaction": False, "storage_format": None}
                           for row in verified["models"]],
        "created_model_paths": [],
        "created_model_paths_note": "Content-addressed models are preserved after commit or ambiguous recovery.",
        "semantic_index_invalidation": {"state": "not_yet_invalidated", "semantic_index_updated": False},
        "lease_path": str(verified["vault"] / TRANSACTION_ROOT / (token + LEASE_RECORD_SUFFIX)),
    }


def publish(vault: Path, stage: Path, input_plan_path: Path, importer_scripts: Path, *,
            repo_root: Path | None = None, inspector=None, checkpoint=None, canonical_runner=None):
    repo = Path(repo_root or Path(__file__).resolve().parents[2]).resolve(strict=True)
    vault_path = Path(vault).resolve(strict=True)
    stage_path = Path(stage).resolve(strict=True)
    plan_path = Path(input_plan_path).resolve(strict=True)
    raw_manifest = migration.read_json(stage_path / "migration.json")
    raw_plan = migration.read_json(plan_path)
    token, _ = _transaction_identity(vault_path, stage_path, plan_path, raw_plan, raw_manifest)
    journal_path = vault_path / TRANSACTION_ROOT / (token + ".json")
    existing_journal = storage.decode_json(journal_path.read_bytes()) if journal_path.exists() else None
    verified = _verify_sealed_stage(vault_path, stage_path, plan_path, importer_scripts,
                                    repo_root=repo, inspector=inspector,
                                    allow_published=bool(existing_journal))
    journal_path.parent.mkdir(parents=True, exist_ok=True)
    storage.confined(verified["vault"], journal_path.parent)
    locks = _acquire_locks(verified["vault"], verified["token"])
    journal = None
    try:
        if journal_path.exists():
            journal = storage.decode_json(journal_path.read_bytes())
            _validate_journal(verified, journal)
        else:
            journal = _new_journal(verified)
            _atomic_json(journal_path, journal)
        # The source, stage and active owner pins are checked again after lock
        # acquisition. This second check is the sealed apply guard.
        verified = _verify_sealed_stage(vault, stage, input_plan_path, importer_scripts,
                                        repo_root=repo, inspector=inspector,
                                        allow_published=True)
        _validate_journal(verified, journal)
        return _commit_locked(verified, journal_path, journal, locks, checkpoint=checkpoint,
                              canonical_runner=canonical_runner)
    except (ValueError, KeyError, OSError, TypeError, IndexError) as error:
        if journal is None:
            # A malformed or mismatched journal leaves the retained project
            # locks in place for inspection; only release this process mutex.
            raise
        # If the pointer is still the base (or a conflicting external registry),
        # the canonical operation did not commit and the readers may resume.
        # If the target revision is active, preserve both locks until explicit
        # replay/recovery resolves the canonical journal.
        try:
            current_raw, _, current = _active_pack(verified["vault"], journal["pack_id"])
            if isinstance(current, dict) and current.get("revision") == journal["new_revision"]:
                journal["state"] = "commit_uncertain"
                journal["failure"] = str(error)
                _atomic_json(journal_path, journal)
            else:
                if storage.sha(current_raw) != journal["base_registry_sha256"]:
                    journal["state"] = "concurrent_registry_conflict"
                    journal["concurrent_registry_sha256"] = storage.sha(current_raw)
                else:
                    journal["state"] = "refused_before_pointer_commit"
                journal["failure"] = str(error)
                _atomic_json(journal_path, journal)
                _release_locks(locks, journal["transaction"])
        except (OSError, ValueError, KeyError, TypeError):
            # Keep the transaction lock if even its recovery state is ambiguous.
            pass
        raise
    finally:
        _release_transaction_lease(journal["transaction"], locks[2])


def _validate_journal(verified, journal):
    token = verified["token"]
    if (journal.get("schema") != SCHEMA or journal.get("transaction") != token
            or journal.get("vault") != str(verified["vault"])
            or journal.get("pack_id") != verified["input_plan"]["pack_id"]
            or journal.get("base_revision") != verified["manifest"]["base_revision"]
            or journal.get("base_registry_sha256") != verified["manifest"]["base_registry_sha256"]
            or journal.get("new_revision") != verified["manifest"]["pack"]["revision"]
            or journal.get("migration_manifest_sha256") != _sha(verified["stage"] / "migration.json")
            or journal.get("input_plan_sha256") != _sha(verified["input_plan_path"])
            or journal.get("base_pack_entry") != _base_pack_entry(verified)
            or journal.get("transition_sha256") != migration.canonical_sha256(verified["manifest"]["owner_model_migrations"])
            or journal.get("models") != verified["models"]):
        raise ValueError("transaction journal does not match exact migration stage/plan/transition")
    if (not isinstance(journal.get("model_progress"), list)
            or [row.get("owner_id") for row in journal["model_progress"]] != [row["owner_id"] for row in verified["models"]]):
        raise ValueError("transaction journal model progress does not match sealed owner set")


def authorize_canonical_apply(vault: Path, canonical_stage: Path, canonical_plan: dict, registry: dict,
                              *, importer_scripts: Path):
    """Authorize only the canonical importer call launched under the active seal lease."""
    merge = canonical_plan.get("merge")
    marker = merge.get("consolidated_owner_migration") if isinstance(merge, dict) else None
    if not isinstance(marker, dict):
        raise ValueError("missing sealed consolidated-owner migration marker")
    token = marker.get("transaction")
    if not isinstance(token, str) or not re.fullmatch(r"[0-9a-f]{32}", token):
        raise ValueError("invalid sealed migration transaction identity")
    if os.environ.get("OPENRPG_ASSET_IMPORT_TRANSACTION") != token:
        raise ValueError("canonical apply transaction token differs from owner migration seal")
    try:
        owner_pid = int(os.environ.get("OPENRPG_ASSET_IMPORT_MIGRATION_OWNER_PID", ""))
    except ValueError as error:
        raise ValueError("canonical apply migration lease owner is missing") from error
    nonce = os.environ.get("OPENRPG_ASSET_IMPORT_MIGRATION_NONCE", "")
    vault = Path(vault).resolve(strict=True)
    expected_lease = vault / TRANSACTION_ROOT / (token + LEASE_RECORD_SUFFIX)
    supplied_lease = Path(marker.get("lease_path", "")).resolve(strict=True)
    if supplied_lease != expected_lease.resolve(strict=True) or not _transaction_lease_is_held(
            supplied_lease, token, owner_pid, nonce):
        raise ValueError("canonical apply has no live nonce/PID migration lease")
    repo_root = Path(os.environ.get("OPENRPG_FORGE_ROOT", "")).resolve(strict=True)
    verified = _verify_sealed_stage(vault, marker["stage"], marker["input_plan"], importer_scripts,
                                    repo_root=repo_root, allow_published=False)
    if verified["token"] != token:
        raise ValueError("canonical apply stage/input plan does not match transaction token")
    expected_plan = _canonical_plan(verified, {"transaction": token})
    if canonical_plan != expected_plan:
        raise ValueError("canonical apply plan differs from exact sealed v2 transition")
    if verified["registry"] != registry:
        raise ValueError("canonical apply registry snapshot changed during migration seal check")
    current_raw, current_registry = _read_registry(vault)
    if (current_raw != verified["registry_raw"]
            or storage.sha(current_raw) != verified["manifest"]["base_registry_sha256"]
            or current_registry != registry):
        raise ValueError("canonical apply registry no longer matches migration base pins")
    stage_path = Path(canonical_stage).resolve(strict=True)
    if stage_path != Path(marker.get("canonical_stage", "")).resolve(strict=True):
        raise ValueError("canonical apply stage identity changed")
    return set(verified["input_plan"]["updates"][i]["owner_id"]
               for i in range(len(verified["input_plan"]["updates"])))


def recover(vault: Path, token: str, stage: Path, input_plan_path: Path, importer_scripts: Path,
            mode: str, *, repo_root: Path | None = None, inspector=None, checkpoint=None, canonical_runner=None):
    if not re.fullmatch(r"[0-9a-f]{32}", token) or mode not in ("resume", "rollback"):
        raise ValueError("recovery requires a transaction token and resume/rollback mode")
    repo = Path(repo_root or Path(__file__).resolve().parents[2]).resolve(strict=True)
    vault_path = Path(vault).resolve(strict=True)
    journal_path = storage.confined(vault_path, vault_path / TRANSACTION_ROOT / (token + ".json"))
    journal = storage.decode_json(journal_path.read_bytes())
    verified = _verify_sealed_stage(vault_path, stage, input_plan_path, importer_scripts,
                                    repo_root=repo, inspector=inspector, allow_published=True)
    if verified["token"] != token:
        raise ValueError("recovery token does not match the sealed stage and input plan")
    _validate_journal(verified, journal)
    locks = _acquire_locks(verified["vault"], token)
    try:
        verified = _verify_sealed_stage(vault, stage, input_plan_path, importer_scripts,
                                        repo_root=repo, inspector=inspector, allow_published=True)
        _validate_journal(verified, journal)
        current_raw, _, current = _active_pack(verified["vault"], journal["pack_id"])
        if mode == "resume":
            return _commit_locked(verified, journal_path, journal, locks, checkpoint=checkpoint,
                                  canonical_runner=canonical_runner)
        published = _verify_published_snapshot(verified["vault"], journal["pack_id"], journal["new_revision"],
                                               {name: verified["manifest"]["pack"][name] for name in ("details.v1.json", "profiles.v1.json")})
        if published is not None:
            history = verified.get("published_history")
            if history is None:
                raise ValueError("rollback requires the exact canonical migration history event")
            event = history["event"]
            if event.get("state") == "prepared":
                _finalize_active_prepared_event(verified, journal, history["path"], event,
                                                current_raw, current)
            elif event.get("state") == "committed":
                _validate_canonical_event(verified, journal, history["path"], event, "committed")
            else:
                raise ValueError("rollback requires a prepared or committed canonical migration event")
            journal["canonical_transaction"] = history["transaction"]
            journal["published_registry_sha256"] = storage.sha(current_raw)
            if journal.get("state") != "committed":
                journal["state"] = "canonical_event_finalized_for_rollback"
            _atomic_json(journal_path, journal)
            command = [sys.executable, str(verified["importer"].__file__), "--vault", str(verified["vault"]),
                       "rollback", "--pack", journal["pack_id"], "--expected-revision", journal["new_revision"]]
            payload = _run_importer(verified, command, token, locks[2], canonical_runner)
            after_raw, _, after = _active_pack(verified["vault"], journal["pack_id"])
            if not isinstance(after, dict) or after.get("revision") != journal["base_revision"]:
                raise ValueError("canonical rollback did not restore the sealed base pack revision")
            base_details = storage.confined(verified["vault"], verified["vault"] / after["path"] / "details.v1.json")
            details = migration.read_json(base_details)
            for row in journal["models"]:
                card = next((item for item in details["assets"] if item.get("id") == row["owner_id"]), None)
                aliases = ({"consolidated_sources": migration.canonical_sha256(card.get("consolidated_sources", [])),
                           "consolidated_variants": migration.canonical_sha256(card.get("consolidated_variants", []))}
                          if card is not None else None)
                if card is None or aliases != row["aliases_sha256"]:
                    raise ValueError("canonical rollback changed consolidated aliases")
            journal["state"] = "rolled_back"
            journal["rollback_result"] = payload
            journal["rollback_registry_sha256"] = storage.sha(after_raw)
            _record_index_invalidation(journal, current_raw, after_raw)
            _atomic_json(journal_path, journal)
            _release_locks(locks, token)
            return {"status": "rolled_back", "revision": after["revision"], "transaction": token,
                    "semantic_index_updated": False, "semantic_index_invalidation": journal["semantic_index_invalidation"]}
        if (isinstance(current, dict) and current.get("revision") == journal["base_revision"]
                and current.get("files", {}).get("details.v1.json") == verified["manifest"]["base_details_sha256"]
                and current.get("files", {}).get("profiles.v1.json") == verified["manifest"]["base_profiles_sha256"]):
            journal["state"] = "rolled_back_before_pointer_commit"
            journal["semantic_index_invalidation"] = {"state": "registry_unchanged" if storage.sha(current_raw) == journal["base_registry_sha256"] else "pending_full_active_catalog_refresh",
                                                       "semantic_index_updated": False,
                                                       "index_revision_verified": False}
            _atomic_json(journal_path, journal)
            _release_locks(locks, token)
            return {"status": "already_rolled_back", "revision": journal["base_revision"], "transaction": token,
                    "semantic_index_updated": False}
        if storage.sha(current_raw) != journal["base_registry_sha256"]:
            raise ValueError("rollback refused: active registry is neither exact base nor sealed migration")
        progress_by_owner = {row["owner_id"]: row for row in journal["model_progress"]}
        for row in journal["models"]:
            if progress_by_owner[row["owner_id"]].get("installed_by_transaction"):
                target = Path(row["target_path"])
                if target.exists() and _target_digest(verified["vault"], target) == row["candidate_sha256"]:
                    # Preserve content-addressed model bytes; the stage may be
                    # replayed and the immutable object has no owner outside the
                    # registry after proving that the base snapshot is active.
                    journal.setdefault("preserved_unreferenced_models", []).append(str(target))
        journal["state"] = "rolled_back_before_pointer_commit"
        journal["semantic_index_invalidation"] = {"state": "registry_unchanged", "semantic_index_updated": False,
                                                   "index_revision_verified": False}
        _atomic_json(journal_path, journal)
        _release_locks(locks, token)
        return {"status": "rolled_back_before_commit", "revision": journal["base_revision"],
                "transaction": token, "preserved_models": journal.get("preserved_unreferenced_models", [])}
    except (ValueError, KeyError, OSError, TypeError, IndexError):
        if journal.get("state") in ("prepared", "concurrent_registry_conflict", "committed", "rolled_back", "rolled_back_before_pointer_commit"):
            try:
                _release_locks(locks, token)
            except (OSError, ValueError):
                pass
        raise
    finally:
        _release_transaction_lease(token, locks[2])


__all__ = ["publish", "recover", "STAGE_SCHEMA"]
