"""Exercise the Python Vault reader around the two-pointer publication fence."""
from __future__ import annotations

import hashlib
import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


IMPORTER_PATH = (
    Path.home() / ".codex" / "skills" / "openrpg-import-assets" / "scripts" / "source_support_import.py"
)
SPEC = importlib.util.spec_from_file_location("source_support_import_guard_test", IMPORTER_PATH)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError(f"cannot load canonical source-support reader: {IMPORTER_PATH}")
IMPORTER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(IMPORTER)

CANONICAL_SCRIPTS = IMPORTER_PATH.parent
if str(CANONICAL_SCRIPTS) not in sys.path:
    sys.path.insert(0, str(CANONICAL_SCRIPTS))
MODEL_SPEC = importlib.util.spec_from_file_location(
    "asset_import_guard_test", CANONICAL_SCRIPTS / "asset_import.py"
)
if MODEL_SPEC is None or MODEL_SPEC.loader is None:
    raise RuntimeError(f"cannot load canonical model reader: {CANONICAL_SCRIPTS / 'asset_import.py'}")
MODEL_IMPORTER = importlib.util.module_from_spec(MODEL_SPEC)
MODEL_SPEC.loader.exec_module(MODEL_IMPORTER)


class ReaderPublicationGuardTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.vault = Path(self.temporary.name)
        metadata = self.vault / "metadata"
        metadata.mkdir()
        catalog = {"schema_version": 1, "assets": []}
        catalog_raw = IMPORTER.canonical_json(catalog)
        revision = hashlib.sha256(catalog_raw).hexdigest()
        catalog_path = metadata / "asset-source-support-revisions" / revision / "source-support.v1.json"
        catalog_path.parent.mkdir(parents=True)
        catalog_path.write_bytes(catalog_raw)
        IMPORTER.atomic_write(
            metadata / "asset-source-support-registry.v1.json",
            IMPORTER.canonical_json(
                {
                    "schema_version": 1,
                    "path": catalog_path.relative_to(self.vault).as_posix(),
                    "revision": revision,
                    "sha256": revision,
                }
            ),
        )
        IMPORTER.atomic_write(
            metadata / "asset-import-registry.v1.json",
            IMPORTER.canonical_json({"schema_version": 1, "packs": {}}),
        )
        self.lock = metadata / "asset-import.lock"

    def make_model_pack(self):
        model = self.vault / "model.glb"
        model.write_bytes(b"synthetic-model")
        model_hash = MODEL_IMPORTER.digest(model)
        snapshot = self.vault / "metadata" / "asset-import-revisions" / "demo"
        snapshot.mkdir(parents=True)
        profiles = {"profiles": [{"external_id": "demo.sword"}]}
        details = {
            "assets": [
                {
                    "id": "demo.sword",
                    "names": {"fr": "Épée"},
                    "descriptions": {"fr": "Test"},
                    "taxonomy": {"family": "equipment", "subtype": "sword"},
                    "tags": ["sword"],
                    "readiness": {"metadata_ready": True},
                    "missing": [],
                    "model_path": str(model),
                    "model_sha256": model_hash,
                }
            ]
        }
        profiles_path = snapshot / "profiles.v1.json"
        details_path = snapshot / "details.v1.json"
        profiles_path.write_bytes(MODEL_IMPORTER.encoded(profiles))
        details_path.write_bytes(MODEL_IMPORTER.encoded(details))
        entry = {
            "path": snapshot.relative_to(self.vault).as_posix(),
            "revision": "demo",
            "files": {
                "profiles.v1.json": MODEL_IMPORTER.digest(profiles_path),
                "details.v1.json": MODEL_IMPORTER.digest(details_path),
            },
        }
        MODEL_IMPORTER.atomic(
            self.vault / "metadata" / "asset-import-registry.v1.json",
            {"schema_version": 1, "packs": {"demo.pack": entry}},
        )
        return model

    def test_foreign_lock_is_busy_and_does_not_expose_a_partial_state(self):
        self.lock.write_text(str(os.getpid() + 1), encoding="ascii")
        with self.assertRaisesRegex(ValueError, "publication in progress"):
            IMPORTER.load_state(self.vault)

    def test_lock_owned_by_writer_process_allows_its_internal_state_read(self):
        self.lock.write_text(str(os.getpid()), encoding="ascii")
        state = IMPORTER.load_state(self.vault)
        self.assertEqual(state["catalog"]["assets"], [])

    def test_transaction_token_allows_reentrant_writer_and_explicit_release(self):
        token = "walkway-test-transaction"
        with patch.dict(os.environ, {MODEL_IMPORTER.ASSET_IMPORT_TRANSACTION_ENV: token}):
            with MODEL_IMPORTER.locked(self.vault, retain=True):
                self.assertEqual(
                    self.lock.read_text(encoding="ascii").splitlines(),
                    [str(os.getpid()), token],
                )
                with MODEL_IMPORTER.locked(self.vault):
                    self.assertTrue(self.lock.exists())
                self.assertTrue(self.lock.exists())
            self.assertTrue(self.lock.exists())
            self.assertTrue(MODEL_IMPORTER.release_transaction_lock(self.vault, token))
        self.assertFalse(self.lock.exists())

    def test_source_support_shared_lock_reenters_only_in_owner_process(self):
        token = "walkway-source-writer"
        with patch.dict(os.environ, {IMPORTER.ASSET_IMPORT_TRANSACTION_ENV: token}):
            with IMPORTER.shared_import_lock(self.vault):
                with IMPORTER.shared_import_lock(self.vault):
                    self.assertEqual(self.lock.read_text(encoding="ascii"), f"{os.getpid()}\n{token}")
            self.assertFalse(self.lock.exists())

    def test_source_support_shared_lock_rejects_child_with_same_token(self):
        token = "walkway-source-child"
        self.lock.write_text(f"{os.getpid()}\n{token}", encoding="ascii")
        source_registry = self.vault / "metadata" / "asset-source-support-registry.v1.json"
        before_registry = source_registry.read_bytes()
        child_code = r'''
import sys
from pathlib import Path
sys.path.insert(0,sys.argv[1])
import source_support_import
try:
    with source_support_import.shared_import_lock(Path(sys.argv[2])):
        print("ACQUIRED")
except Exception as error:
    print(f"DENIED:{error}")
    raise SystemExit(7)
'''
        environment = dict(os.environ, OPENRPG_ASSET_IMPORT_TRANSACTION=token)
        result = subprocess.run(
            [sys.executable, "-c", child_code, str(CANONICAL_SCRIPTS), str(self.vault)],
            capture_output=True, text=True, env=environment,
        )
        self.assertEqual(result.returncode, 7, result.stdout + result.stderr)
        self.assertIn("DENIED:Import lock exists; inspect owner before retrying", result.stdout)
        self.assertEqual(self.lock.read_text(encoding="ascii"), f"{os.getpid()}\n{token}")
        self.assertEqual(source_registry.read_bytes(), before_registry)

    def test_source_reader_accepts_the_same_transaction_token_for_a_child_writer(self):
        token = "walkway-source-test"
        self.lock.write_text(f"{os.getpid() + 1}\n{token}", encoding="ascii")
        with patch.dict(os.environ, {IMPORTER.ASSET_IMPORT_TRANSACTION_ENV: token}):
            state = IMPORTER.load_state(self.vault)
        self.assertEqual(state["catalog"]["assets"], [])

    def test_lock_acquired_after_initial_check_is_detected_before_return(self):
        original = IMPORTER.read_limited
        calls = 0

        def read(path, limit=IMPORTER.MAX_JSON):
            nonlocal calls
            result = original(path, limit)
            calls += 1
            if calls == 1:
                self.lock.write_text(str(os.getpid() + 1), encoding="ascii")
            return result

        with patch.object(IMPORTER, "read_limited", side_effect=read):
            with self.assertRaisesRegex(ValueError, "publication in progress"):
                IMPORTER.load_state(self.vault)

    def test_source_reader_rejects_a_pointer_change_without_a_lock(self):
        original = IMPORTER.read_limited
        calls = 0

        def read(path, limit=IMPORTER.MAX_JSON):
            nonlocal calls
            result = original(path, limit)
            calls += 1
            if calls == 1:
                IMPORTER.atomic_write(
                    self.vault / "metadata" / "asset-source-support-registry.v1.json",
                    b"changed",
                )
            return result

        with patch.object(IMPORTER, "read_limited", side_effect=read):
            with self.assertRaisesRegex(ValueError, "registries changed"):
                IMPORTER.load_state(self.vault)

    def test_model_search_and_verify_refuse_a_foreign_publication_lock(self):
        self.make_model_pack()
        self.lock.write_text(str(os.getpid() + 1), encoding="ascii")
        for operation in (
            lambda: MODEL_IMPORTER.registry(self.vault),
            lambda: MODEL_IMPORTER.search(self.vault, "sword"),
            lambda: MODEL_IMPORTER.verify(self.vault, "demo.pack"),
        ):
            with self.subTest(operation=operation):
                with self.assertRaisesRegex(ValueError, "publication in progress"):
                    operation()

    def test_model_search_detects_lock_acquired_between_reads(self):
        self.make_model_pack()
        original = MODEL_IMPORTER.read
        calls = 0

        def read(path, max_bytes=32 * 1024 * 1024):
            nonlocal calls
            result = original(path, max_bytes)
            calls += 1
            if calls == 1:
                self.lock.write_text(str(os.getpid() + 1), encoding="ascii")
            return result

        with patch.object(MODEL_IMPORTER, "read", side_effect=read):
            with self.assertRaisesRegex(ValueError, "publication"):
                MODEL_IMPORTER.search(self.vault, "sword")

    def test_model_search_rejects_a_registry_change_without_a_lock(self):
        self.make_model_pack()
        original = MODEL_IMPORTER.read
        calls = 0

        def read(path, max_bytes=32 * 1024 * 1024):
            nonlocal calls
            result = original(path, max_bytes)
            calls += 1
            if calls == 1:
                MODEL_IMPORTER.atomic(
                    MODEL_IMPORTER.index_path(self.vault),
                    {"schema_version": 1, "packs": {}},
                )
            return result

        with patch.object(MODEL_IMPORTER, "read", side_effect=read):
            with self.assertRaisesRegex(ValueError, "registry changed"):
                MODEL_IMPORTER.search(self.vault, "sword")

    def test_model_verify_checks_publication_after_payload_reads(self):
        model = self.make_model_pack()
        original = MODEL_IMPORTER.digest

        def digest(path):
            result = original(path)
            if Path(path) == model:
                self.lock.write_text(str(os.getpid() + 1), encoding="ascii")
            return result

        with patch.object(MODEL_IMPORTER, "digest", side_effect=digest):
            with self.assertRaisesRegex(ValueError, "publication"):
                MODEL_IMPORTER.verify(self.vault, "demo.pack")

    def test_model_verify_rejects_both_pointer_changes_after_payload_reads(self):
        model = self.make_model_pack()
        original = MODEL_IMPORTER.digest

        def digest(path):
            result = original(path)
            if Path(path) == model:
                MODEL_IMPORTER.atomic(
                    MODEL_IMPORTER.index_path(self.vault),
                    {"schema_version": 1, "packs": {}},
                )
                IMPORTER.atomic_write(
                    self.vault / "metadata" / "asset-source-support-registry.v1.json",
                    b"changed",
                )
            return result

        with patch.object(MODEL_IMPORTER, "digest", side_effect=digest):
            with self.assertRaisesRegex(ValueError, "registry changed"):
                MODEL_IMPORTER.verify(self.vault, "demo.pack")


if __name__ == "__main__":
    unittest.main()
