import copy
import tempfile
import threading
import os
import json
import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock
import coexistence_fixture_stage as stage
import test_coexistence_preflight as fixture

class SyntheticStageTests(unittest.TestCase):
    def setUp(self):
        real_temp = tempfile.TemporaryDirectory
        def temp(*args, **kwargs):
            kwargs['prefix'] = 'coexistence-fixture-'
            kwargs['dir'] = str(stage.TMP)
            return real_temp(*args, **kwargs)
        with mock.patch.object(fixture.tempfile, 'TemporaryDirectory', side_effect=temp):
            fixture.CoexistencePreflightTests.setUp(self)
        self.root = self.vault.parent
        (self.root / '.synthetic-only').write_bytes(b'SYNTHETIC ONLY\n')
        (self.vault / '.forge-storage').mkdir()

    def test_roundtrip_is_explicitly_non_applicable(self):
        path = stage.prepare(self.root, self.plan, self.api)
        manifest = stage.verify(self.root, path, self.plan, self.api)
        self.assertFalse(manifest['applicable'])
        self.assertFalse(manifest['dependency_closure_validated'])
        self.assertEqual(len(manifest['outputs']), 2)
        self.assertFalse((self.vault / 'metadata/asset-import.lock').exists())
        self.assertFalse((self.vault / '.forge-storage/WRITER.lock').exists())

    def test_existing_family_stage_rechecks_complete_incomplete_and_changed_candidates(self):
        # A verified synthetic stage can be inspected again without reconstructing it.
        path = stage.prepare(self.root, self.plan, self.api)
        before = {p.name: p.read_bytes() for p in path.iterdir()}
        receipt = stage.verify(self.root, path, self.plan, self.api)
        self.assertFalse(receipt['qualified'])
        self.assertFalse(receipt['dependency_closure_validated'])
        self.assertEqual(before, {p.name: p.read_bytes() for p in path.iterdir()})

        material = Path(self.plan['source']['material_path'])
        original_material = material.read_bytes()
        material.unlink()
        try:
            with self.assertRaises((ValueError, OSError)):
                stage.verify(self.root, path, self.plan, self.api)
        finally:
            material.write_bytes(original_material)

        candidate = Path(self.plan['lods'][0]['candidate_path'])
        candidate.write_bytes(b'changed candidate')
        with self.assertRaisesRegex(ValueError, 'candidate changed'):
            stage.verify(self.root, path, self.plan, self.api)
        self.assertEqual(before, {p.name: p.read_bytes() for p in path.iterdir()})

    def test_staged_bytes_and_plan_tampering_refused(self):
        path = stage.prepare(self.root, self.plan, self.api)
        altered = copy.deepcopy(self.plan)
        altered['lods'][0]['candidate_sha256'] = '0' * 64
        with self.assertRaises(ValueError):
            stage.verify(self.root, path, altered, self.api)
        (path / 'lod0.fixture').write_bytes(b'tampered')
        with self.assertRaisesRegex(ValueError, 'content changed'):
            stage.verify(self.root, path, self.plan, self.api)

    def test_foreign_lock_refuses_stage(self):
        held = stage.publisher._acquire_locks(self.vault, 'synthetic-foreign')
        try:
            with self.assertRaisesRegex(ValueError, 'foreign writer lock'):
                stage.prepare(self.root, self.plan, self.api)
        finally:
            stage.publisher._release_locks(held, 'synthetic-foreign')
        self.assertEqual(list(self.root.glob('stage-*')), [])

    def test_parallel_attempt_is_rejected_while_lock_is_held(self):
        held = threading.Event()
        release = threading.Event()
        errors = []
        def writer():
            locks = stage.publisher._acquire_locks(self.vault, 'synthetic-parallel')
            try:
                held.set()
                if not release.wait(5):
                    errors.append('release timed out')
            finally:
                stage.publisher._release_locks(locks, 'synthetic-parallel')
        thread = threading.Thread(target=writer)
        thread.start()
        try:
            self.assertTrue(held.wait(5))
            with self.assertRaisesRegex(ValueError, 'foreign writer lock'):
                stage.prepare(self.root, self.plan, self.api)
        finally:
            release.set()
            thread.join(5)
        self.assertFalse(thread.is_alive())
        self.assertFalse(errors)
        self.assertEqual(list(self.root.glob('stage-*')), [])

    @unittest.skipUnless(os.name == 'nt', 'Windows-specific liveness behavior')
    def test_same_token_live_foreign_pid_is_preserved_and_refused(self):
        child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'],
                                 creationflags=subprocess.CREATE_NO_WINDOW,
                                 stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                 stderr=subprocess.DEVNULL)
        token = 'synthetic-child'
        try:
            (self.vault / '.forge-storage/WRITER.lock').write_text(
                json.dumps({'owner': token, 'pid': child.pid}), encoding='utf-8')
            with mock.patch.object(stage.publisher.os, 'kill', side_effect=AssertionError('unsafe PID probe')):
                with self.assertRaisesRegex(ValueError, 'still active in another process'):
                    stage.publisher._acquire_locks(self.vault, token)
                self.assertIsNone(child.poll())
        finally:
            if child.poll() is None:
                child.terminate()  # only this test-owned child
            child.wait(timeout=10)

    def test_tamper_after_acquiring_locks_is_refused(self):
        real = stage.publisher._acquire_locks
        def mutate(vault, token):
            locks = real(vault, token)
            Path(self.plan['lods'][0]['candidate_path']).write_bytes(b'changed after preflight')
            return locks
        with mock.patch.object(stage.publisher, '_acquire_locks', side_effect=mutate):
            with self.assertRaisesRegex(ValueError, 'candidate changed'):
                stage.prepare(self.root, self.plan, self.api)
        self.assertFalse((self.vault / 'metadata/asset-import.lock').exists())
        self.assertEqual(list(self.root.glob('stage-*')), [])

    def test_real_vault_rejected_before_touch(self):
        with self.assertRaisesRegex(ValueError, 'synthetic fixture root'):
            stage.fixture_paths(Path('H:/OpenRPG/OpenRPG_AssetVault'))

    def test_identity_collision_refused(self):
        self.plan['proposed_id'] = self.plan['lods'][0]['retired_alias_id']
        with self.assertRaises(ValueError):
            stage.prepare(self.root, self.plan, self.api)
        self.assertEqual(list(self.root.glob('stage-*')), [])

if __name__ == '__main__':
    unittest.main()
