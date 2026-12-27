"""Synthetic crash/recovery tests for the sealed consolidated-owner publisher."""
from __future__ import annotations

import copy
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))

import consolidated_owner_model_migration_publisher as publisher
import prepare_consolidated_owner_model_migration as migration
import publish_assets as pilot
import vault_storage as storage
import audit_revision_chain
from test_prepare_consolidated_owner_model_migration import SyntheticWorkspace, write_orpvlt1_model


IMPORTER_SCRIPTS = Path.home() / ".codex/skills/openrpg-import-assets/scripts"


class SimulatedProcessCrash(RuntimeError):
    pass


class ConsolidatedOwnerPublisherTests(unittest.TestCase):
    def setUp(self):
        self.fixture = SyntheticWorkspace()
        self.addCleanup(self.fixture.close)
        (self.fixture.vault / ".forge-storage").mkdir(exist_ok=True)
        self.importer_scripts = IMPORTER_SCRIPTS.resolve(strict=True)
        self.plan_path = self.fixture.evidence_root / "input-plan.v2.json"
        self.plan_path.write_bytes(migration.encoded(self.fixture.plan))
        self.stage, self.prepared = migration.prepare_stage(
            self.fixture.vault, self.fixture.plan, self.fixture.work_root, "publisher-stage",
            inspector=self.fixture.inspector, repo_root=self.fixture.root,
        )
        self.manifest = migration.read_json(self.stage / "migration.json")
        self.registry_path = self.fixture.registry_path
        self.registry_before = self.registry_path.read_bytes()

    def crash_at(self, label):
        def hook(current, journal):
            if current == label:
                raise SimulatedProcessCrash(label)
        return hook

    def run_publish(self, *, checkpoint=None):
        return publisher.publish(self.fixture.vault, self.stage, self.plan_path, self.importer_scripts,
                                 repo_root=self.fixture.root, inspector=self.fixture.inspector,
                                 checkpoint=checkpoint)

    def run_recover(self, token, mode="resume"):
        return publisher.recover(self.fixture.vault, token, self.stage, self.plan_path,
                                 self.importer_scripts, mode, repo_root=self.fixture.root,
                                 inspector=self.fixture.inspector)

    def audit_chain(self):
        result = audit_revision_chain.audit(self.fixture.vault)
        self.assertTrue(all(not row["issues"] for row in result["packs"]), result)
        return result

    def generic_owner_change_stage(self):
        importer = publisher._load_importer(self.importer_scripts)
        stage = self.fixture.vault / "metadata/direct-apply-owner-change"
        stage.mkdir()
        details = migration.read_json(self.stage / "details.v1.json")
        profiles = migration.read_json(self.stage / "profiles.v1.json")
        (stage / "details.v1.json").write_bytes(migration.encoded(details))
        (stage / "profiles.v1.json").write_bytes(migration.encoded(profiles))
        inputs = {}
        png_inputs = {}
        for card in details["assets"]:
            guarded, physical = importer.guarded_preview_inputs(self.fixture.vault, card)
            inputs.update(guarded)
            png_inputs.update(physical)
        files = {name: storage.sha((stage / name).read_bytes()) for name in ("details.v1.json", "profiles.v1.json")}
        plan = {"schema_version": 1, "pack_id": self.fixture.pack_id,
                "revision": importer.content_hash({"profiles": profiles, "details": details}),
                "vault": str(self.fixture.vault), "expected_registry_sha256": storage.sha(self.registry_before),
                "inputs": inputs, "physical_png_inputs": png_inputs, "files": files}
        (stage / "plan.json").write_bytes(migration.encoded(plan))
        return stage

    def crashing_canonical_runner(self, crash_point):
        wrapper = r'''
import importlib.util, os, pathlib, sys
script=pathlib.Path(sys.argv[1]); mode=sys.argv[2]; pack=sys.argv[3]; revision=sys.argv[4]; cli=sys.argv[5:]
sys.path.insert(0,str(script.parent))
spec=importlib.util.spec_from_file_location("crash_injected_asset_import", script)
module=importlib.util.module_from_spec(spec); spec.loader.exec_module(module)
original=module.atomic
def injected_atomic(path,value):
    original(path,value)
    path=pathlib.Path(path)
    if mode=="before-pointer" and path.parent.name=="asset-import-history" and value.get("state")=="prepared":
        os._exit(71)
    if mode=="after-pointer" and path.name=="asset-import-registry.v1.json":
        if value.get("packs",{}).get(pack,{}).get("revision")==revision:
            os._exit(72)
module.atomic=injected_atomic
sys.argv=[str(script),*cli]
raise SystemExit(module.main())
'''

        def runner(verified, command, token, env):
            args = [sys.executable, "-c", wrapper, command[1], crash_point,
                    self.fixture.pack_id, self.prepared["new_revision"], *command[2:]]
            result = subprocess.run(args, capture_output=True, text=True, env=env)
            raise ValueError(f"synthetic canonical importer process exited {result.returncode}: {result.stdout}{result.stderr}")
        return runner

    def journal(self):
        root = self.fixture.vault / publisher.TRANSACTION_ROOT
        paths = [path for path in root.glob("*.json") if not path.name.endswith(publisher.LEASE_RECORD_SUFFIX)]
        self.assertEqual(len(paths), 1)
        return paths[0], storage.decode_json(paths[0].read_bytes())

    def assert_locks_released(self):
        self.assertFalse((self.fixture.vault / publisher.IMPORT_LOCK).exists())
        self.assertFalse((self.fixture.vault / publisher.WRITER_LOCK).exists())

    def test_generic_pilot_refuses_v2_stage_without_exact_input_plan(self):
        with self.assertRaisesRegex(ValueError, "requires --migration-plan"):
            pilot.publish(self.fixture.vault, self.stage, self.importer_scripts,
                          self.fixture.root / "missing-verifier.exe", self.fixture.root / ".build/tmp")
        self.assertEqual(self.registry_path.read_bytes(), self.registry_before)
        self.assertFalse((self.fixture.vault / publisher.IMPORT_LOCK).exists())

    def test_publishes_sealed_v2_through_canonical_importer_and_invalidates_index(self):
        result = self.run_publish()
        self.assertEqual(result["status"], "published")
        self.assertFalse(result["semantic_index_updated"])
        self.assertEqual(result["semantic_index_invalidation"]["state"], "pending_full_active_catalog_refresh")
        registry = storage.decode_json(self.registry_path.read_bytes())
        entry = registry["packs"][self.fixture.pack_id]
        self.assertEqual(entry["revision"], self.prepared["new_revision"])
        details_path = self.fixture.vault / entry["path"] / "details.v1.json"
        details = migration.read_json(details_path)
        card = details["assets"][0]
        self.assertEqual(card["id"], self.fixture.owner_id)
        self.assertEqual(card["model_sha256"], self.fixture.candidate_sha256)
        self.assertEqual(card["consolidated_sources"], self.fixture.card["consolidated_sources"])
        target = self.fixture.vault / "normalized/models" / (self.fixture.candidate_sha256 + ".glb")
        self.assertEqual(storage.digest(self.fixture.vault, target), self.fixture.candidate_sha256)
        self.assert_locks_released()
        _, journal = self.journal()
        self.assertEqual(journal["state"], "committed")
        self.assertFalse(journal["semantic_index_invalidation"]["index_revision_verified"])

    def test_resume_after_model_install_crash(self):
        with self.assertRaisesRegex(SimulatedProcessCrash, "after_models_installed"):
            self.run_publish(checkpoint=self.crash_at("after_models_installed"))
        token_path, journal = self.journal()
        token = journal["transaction"]
        target = self.fixture.vault / "normalized/models" / (self.fixture.candidate_sha256 + ".glb")
        self.assertEqual(storage.digest(self.fixture.vault, target), self.fixture.candidate_sha256)
        self.assertEqual(self.registry_path.read_bytes(), self.registry_before)
        self.assertTrue((self.fixture.vault / publisher.IMPORT_LOCK).exists())
        resumed = self.run_recover(token)
        self.assertEqual(resumed["status"], "published")
        self.assert_locks_released()
        self.assertEqual(storage.decode_json(self.registry_path.read_bytes())["packs"][self.fixture.pack_id]["revision"],
                         self.prepared["new_revision"])

    def test_resume_after_atomic_snapshot_stage_crash(self):
        with self.assertRaisesRegex(SimulatedProcessCrash, "after_snapshot_install"):
            self.run_publish(checkpoint=self.crash_at("after_snapshot_install"))
        _, journal = self.journal()
        token = journal["transaction"]
        snapshot = Path(journal["canonical_snapshot_path"])
        self.assertTrue((snapshot / "details.v1.json").is_file())
        self.assertTrue((snapshot / "profiles.v1.json").is_file())
        self.assertEqual(self.registry_path.read_bytes(), self.registry_before)
        result = self.run_recover(token)
        self.assertEqual(result["status"], "published")
        self.assert_locks_released()

    def test_resume_rebuilds_owned_partial_snapshot_temporary(self):
        with self.assertRaisesRegex(SimulatedProcessCrash, "after_models_installed"):
            self.run_publish(checkpoint=self.crash_at("after_models_installed"))
        _, journal = self.journal()
        token = journal["transaction"]
        pack_root = self.fixture.vault / "metadata/asset-import-revisions" / self.fixture.pack_id
        pack_root.mkdir(parents=True, exist_ok=True)
        temp = pack_root / (".m-" + token + ".tmp")
        temp.mkdir()
        (temp / "details.v1.json").write_bytes(b"interrupted partial write")
        result = self.run_recover(token)
        self.assertEqual(result["status"], "published")
        self.assertFalse(temp.exists())
        self.assert_locks_released()

    def test_resume_rebuilds_owned_partial_model_temporary(self):
        with self.assertRaisesRegex(SimulatedProcessCrash, "after_models_installed"):
            self.run_publish(checkpoint=self.crash_at("after_models_installed"))
        _, journal = self.journal()
        token = journal["transaction"]
        target = self.fixture.vault / "normalized/models" / (self.fixture.candidate_sha256 + ".glb")
        target.unlink()
        temp = target.with_name("." + target.name + "." + token + ".tmp")
        temp.write_bytes(b"interrupted model copy")
        result = self.run_recover(token)
        self.assertEqual(result["status"], "published")
        self.assertEqual(storage.digest(self.fixture.vault, target), self.fixture.candidate_sha256)
        self.assert_locks_released()

    def test_existing_orpvlt1_candidate_is_reused_by_logical_hash(self):
        target = self.fixture.vault / "normalized/models" / (self.fixture.candidate_sha256 + ".glb")
        payload = (self.stage / "models" / (self.fixture.candidate_sha256 + ".glb")).read_bytes()
        write_orpvlt1_model(self.fixture.vault, target, payload)
        physical_before = target.read_bytes()
        result = self.run_publish()
        self.assertEqual(result["status"], "published")
        self.assertEqual(target.read_bytes(), physical_before)
        self.assertEqual(storage.digest(self.fixture.vault, target), self.fixture.candidate_sha256)
        _, journal = self.journal()
        self.assertEqual(journal["model_progress"][0]["storage_format"], "ORPVLT1")

    def test_lod1_dependency_equivalence_can_publish_under_the_same_owner(self):
        fixture = SyntheticWorkspace()
        self.addCleanup(fixture.close)
        (fixture.vault / ".forge-storage").mkdir(exist_ok=True)
        fixture.configure_lod1()
        plan_path = fixture.evidence_root / "input-plan-lod1.v2.json"
        plan_path.write_bytes(migration.encoded(fixture.plan))
        stage, prepared = migration.prepare_stage(
            fixture.vault, fixture.plan, fixture.work_root, "publisher-lod1-stage",
            inspector=fixture.inspector, repo_root=fixture.root,
        )
        result = publisher.publish(fixture.vault, stage, plan_path, self.importer_scripts,
                                   repo_root=fixture.root, inspector=fixture.inspector)
        self.assertEqual(result["status"], "published")
        registry = storage.decode_json(fixture.registry_path.read_bytes())
        entry = registry["packs"][fixture.pack_id]
        self.assertEqual(entry["revision"], prepared["new_revision"])
        details = migration.read_json(fixture.vault / entry["path"] / "details.v1.json")
        self.assertEqual(details["assets"][0]["id"], fixture.owner_id)
        self.assertEqual(details["assets"][0]["consolidated_sources"], fixture.card["consolidated_sources"])

    def test_resume_after_canonical_pointer_commit_crash_is_idempotent(self):
        with self.assertRaisesRegex(SimulatedProcessCrash, "after_importer_apply"):
            self.run_publish(checkpoint=self.crash_at("after_importer_apply"))
        _, journal = self.journal()
        token = journal["transaction"]
        new_registry_raw = self.registry_path.read_bytes()
        self.assertNotEqual(new_registry_raw, self.registry_before)
        resumed = self.run_recover(token)
        self.assertEqual(resumed["status"], "already_published")
        self.assertEqual(self.registry_path.read_bytes(), new_registry_raw)
        self.assert_locks_released()
        replay = self.run_publish()
        self.assertEqual(replay["status"], "already_published")
        self.assertEqual(replay["semantic_index_invalidation"]["state"], "pending_full_active_catalog_refresh")
        self.assertEqual(self.registry_path.read_bytes(), new_registry_raw)
        self.audit_chain()

    def test_real_importer_crash_before_pointer_reuses_prepared_event(self):
        with self.assertRaisesRegex(ValueError, "process exited 71"):
            publisher.publish(self.fixture.vault, self.stage, self.plan_path, self.importer_scripts,
                              repo_root=self.fixture.root, inspector=self.fixture.inspector,
                              canonical_runner=self.crashing_canonical_runner("before-pointer"))
        _, journal = self.journal()
        token = journal["transaction"]
        prepared = publisher._find_prepared_import_event(
            self.fixture.vault, self.fixture.pack_id, self.fixture.base_revision,
            self.prepared["new_revision"], {name: self.manifest["pack"][name]
                                             for name in ("details.v1.json", "profiles.v1.json")})
        self.assertIsNotNone(prepared)
        event_path, _ = prepared
        self.assertEqual(self.registry_path.read_bytes(), self.registry_before)
        resumed = self.run_recover(token)
        self.assertEqual(resumed["status"], "published")
        committed = storage.decode_json(event_path.read_bytes())
        self.assertEqual(committed["state"], "committed")
        self.assertEqual(event_path.stem, committed["next"]["transaction"])
        self.assertEqual(len(list((self.fixture.vault / "metadata/asset-import-history").glob("*.json"))), 2)
        self.assertEqual(len(publisher._matching_import_events(
            self.fixture.vault, self.fixture.pack_id, self.fixture.base_revision,
            self.prepared["new_revision"], {name: self.manifest["pack"][name]
                                             for name in ("details.v1.json", "profiles.v1.json")},
            states=("committed",))), 1)
        self.audit_chain()

    def test_real_importer_crash_after_pointer_finalizes_same_prepared_event(self):
        with self.assertRaisesRegex(ValueError, "process exited 72"):
            publisher.publish(self.fixture.vault, self.stage, self.plan_path, self.importer_scripts,
                              repo_root=self.fixture.root, inspector=self.fixture.inspector,
                              canonical_runner=self.crashing_canonical_runner("after-pointer"))
        _, journal = self.journal()
        token = journal["transaction"]
        prepared = publisher._find_prepared_import_event(
            self.fixture.vault, self.fixture.pack_id, self.fixture.base_revision,
            self.prepared["new_revision"], {name: self.manifest["pack"][name]
                                             for name in ("details.v1.json", "profiles.v1.json")})
        self.assertIsNotNone(prepared)
        event_path, event = prepared
        event_id = event_path.stem
        resumed = self.run_recover(token)
        self.assertEqual(resumed["status"], "already_published")
        committed = storage.decode_json(event_path.read_bytes())
        self.assertEqual(committed["state"], "committed")
        self.assertEqual(event_id, committed["next"]["transaction"])
        self.assertEqual(len(list((self.fixture.vault / "metadata/asset-import-history").glob("*.json"))), 2)
        self.audit_chain()

    def test_tampered_empty_journal_model_set_is_rejected_before_recovery(self):
        with self.assertRaisesRegex(SimulatedProcessCrash, "after_models_installed"):
            self.run_publish(checkpoint=self.crash_at("after_models_installed"))
        path, journal = self.journal()
        journal["models"] = []
        path.write_bytes(migration.encoded(journal))
        with self.assertRaisesRegex(ValueError, "exact migration stage/plan/transition"):
            self.run_recover(journal["transaction"])
        self.assertEqual(self.registry_path.read_bytes(), self.registry_before)

    def test_direct_canonical_apply_cannot_change_consolidated_owner_hash(self):
        importer = publisher._load_importer(self.importer_scripts)
        stage = self.generic_owner_change_stage()
        with self.assertRaisesRegex(ValueError, "sealed v2 migration"):
            importer.apply(self.fixture.vault, stage)
        self.assertEqual(self.registry_path.read_bytes(), self.registry_before)
        self.assertFalse((self.fixture.vault / publisher.IMPORT_LOCK).exists())

    def test_second_process_same_token_cannot_reenter_generic_apply_or_rollback(self):
        stage = self.generic_owner_change_stage()
        token = "a" * 32
        lock_path = self.fixture.vault / publisher.IMPORT_LOCK
        lock_path.write_text(f"{os.getpid()}\n{token}", encoding="ascii")
        env = dict(os.environ, OPENRPG_ASSET_IMPORT_TRANSACTION=token,
                   OPENRPG_ASSET_VAULT=str(self.fixture.vault),
                   OPENRPG_FORGE_ROOT=str(self.fixture.root))
        importer = self.importer_scripts / "asset_import.py"
        release_code = r'''
import importlib.util,json,sys
from pathlib import Path
sys.path.insert(0,sys.argv[1])
spec=importlib.util.spec_from_file_location("release_test_importer",Path(sys.argv[1])/"asset_import.py")
module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
try:
    module.release_transaction_lock(Path(sys.argv[2]),sys.argv[3])
except Exception as error:
    print(json.dumps({"error":str(error)}));raise SystemExit(7)
print(json.dumps({"status":"unexpected_release"}))
'''
        release = subprocess.run(
            [sys.executable, "-c", release_code, str(self.importer_scripts),
             str(self.fixture.vault), token],
            capture_output=True, text=True, env=env,
        )
        self.assertEqual(release.returncode, 7, release.stdout + release.stderr)
        self.assertIn("owner process does not match", json.loads(release.stdout)["error"])
        self.assertEqual(lock_path.read_text(encoding="ascii"), f"{os.getpid()}\n{token}")
        commands = (["apply", "--stage", str(stage)],
                    ["rollback", "--pack", self.fixture.pack_id, "--expected-revision", self.fixture.base_revision])
        for command in commands:
            result = subprocess.run([sys.executable, str(importer), "--vault", str(self.fixture.vault), *command],
                                    capture_output=True, text=True, env=env)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            payload = json.loads(result.stdout)
            self.assertIn("Same-token asset import lock reentry requires a live sealed migration lease",
                          payload["reason"])
            self.assertEqual(self.registry_path.read_bytes(), self.registry_before)
        self.assertTrue(lock_path.is_file())

    def test_true_process_contender_cannot_acquire_transaction_mutex(self):
        contender = r'''
import importlib.util,json,sys
from pathlib import Path
sys.path.insert(0,sys.argv[1])
import consolidated_owner_model_migration_publisher as p
import prepare_consolidated_owner_model_migration as m
spec=importlib.util.spec_from_file_location("contender_glb_inspect",Path(sys.argv[6])/"scripts/assets/glb_inspect.py")
glb=importlib.util.module_from_spec(spec);spec.loader.exec_module(glb)
def inspect(path):
 h=m.sha256_file(path)
 if h in (sys.argv[7],sys.argv[8]):return glb.inspect(path)
 raise ValueError("unpin")
try:
 p.publish(Path(sys.argv[2]),Path(sys.argv[3]),Path(sys.argv[4]),Path(sys.argv[5]),
           repo_root=Path(sys.argv[6]),inspector=inspect)
 print(json.dumps({"status":"unexpected"}))
except Exception as e: print(json.dumps({"error":str(e)}))
'''
        outcomes = []

        def contender_during_install(label, journal):
            if label != "after_models_installed":
                return
            args = [sys.executable, "-c", contender, str(SCRIPT_DIR), str(self.fixture.vault),
                    str(self.stage), str(self.plan_path), str(self.importer_scripts), str(self.fixture.root),
                    self.fixture.candidate_sha256, self.fixture.old_model_sha256]
            result = subprocess.run(args, capture_output=True, text=True, check=True)
            outcomes.append(json.loads(result.stdout))

        with self.assertRaisesRegex(ValueError, "synthetic canonical importer process exited"):
            publisher.publish(self.fixture.vault, self.stage, self.plan_path, self.importer_scripts,
                              repo_root=self.fixture.root, inspector=self.fixture.inspector,
                              checkpoint=contender_during_install,
                              canonical_runner=self.crashing_canonical_runner("before-pointer"))
        self.assertEqual(len(outcomes), 1)
        self.assertIn("transaction mutex is held by another process", outcomes[0]["error"])

    def test_rollback_uses_canonical_pointer_and_preserves_aliases(self):
        result = self.run_publish()
        token = result["transaction"]
        rolled_back = self.run_recover(token, "rollback")
        self.assertEqual(rolled_back["status"], "rolled_back")
        self.assertFalse(rolled_back["semantic_index_updated"])
        self.assertEqual(rolled_back["semantic_index_invalidation"]["state"], "pending_full_active_catalog_refresh")
        registry = storage.decode_json(self.registry_path.read_bytes())
        entry = registry["packs"][self.fixture.pack_id]
        self.assertEqual(entry["revision"], self.fixture.base_revision)
        details = migration.read_json(self.fixture.vault / entry["path"] / "details.v1.json")
        self.assertEqual(details["assets"][0]["consolidated_sources"], self.fixture.card["consolidated_sources"])
        self.assert_locks_released()

    def test_concurrent_registry_commit_is_preserved_and_refused(self):
        def concurrent(label, journal):
            if label == "after_models_installed":
                changed = storage.decode_json(self.registry_path.read_bytes())
                changed["synthetic_concurrent_commit"] = "preserve-me"
                self.registry_path.write_bytes(migration.encoded(changed))

        with self.assertRaisesRegex(ValueError, "registry changed after model installation"):
            self.run_publish(checkpoint=concurrent)
        current = storage.decode_json(self.registry_path.read_bytes())
        self.assertEqual(current["synthetic_concurrent_commit"], "preserve-me")
        self.assertEqual(current["packs"][self.fixture.pack_id]["revision"], self.fixture.base_revision)
        _, journal = self.journal()
        self.assertEqual(journal["state"], "concurrent_registry_conflict")
        self.assert_locks_released()

    def test_tampered_plan_or_stage_manifest_cannot_apply(self):
        self.fixture.plan["updates"][0]["candidate_model_sha256"] = "0" * 64
        self.plan_path.write_bytes(migration.encoded(self.fixture.plan))
        with self.assertRaisesRegex(ValueError, "migration stage model set is incomplete|migration manifest"):
            self.run_publish()
        self.assertEqual(self.registry_path.read_bytes(), self.registry_before)
        self.assertFalse((self.fixture.vault / publisher.IMPORT_LOCK).exists())

    def test_generic_pilot_rejects_a_standard_plan_added_to_v2_stage(self):
        (self.stage / "plan.json").write_text("{}", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "cannot be routed through a generic importer plan"):
            pilot.publish(self.fixture.vault, self.stage, self.importer_scripts,
                          self.fixture.root / "missing-verifier.exe", self.fixture.root / ".build/tmp",
                          migration_plan=self.plan_path)
        self.assertEqual(self.registry_path.read_bytes(), self.registry_before)

    def test_generic_publisher_rejects_migration_marker_even_with_valid_aliases(self):
        stage = self.fixture.vault / "metadata/generic-migration-attempt"
        stage.mkdir()
        details = self.fixture.details_path.read_bytes()
        profiles = self.fixture.profiles_path.read_bytes()
        (stage / "details.v1.json").write_bytes(details)
        (stage / "profiles.v1.json").write_bytes(profiles)
        plan = {"pack_id": self.fixture.pack_id, "revision": self.fixture.base_revision,
                "expected_registry_sha256": storage.sha(self.registry_before),
                "files": {"details.v1.json": storage.sha(details), "profiles.v1.json": storage.sha(profiles)},
                "merge": {"measured_asset_ids": [self.fixture.owner_id],
                          "consolidated_owner_migration": "sealed-v2-only"}}
        (stage / "plan.json").write_bytes(migration.encoded(plan))
        with self.assertRaisesRegex(ValueError, "sealed v2 publisher route"):
            pilot.check_consolidated_identities(self.fixture.vault, stage)
        self.assertEqual(self.registry_path.read_bytes(), self.registry_before)


if __name__ == "__main__":
    unittest.main()
