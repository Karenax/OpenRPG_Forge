"""Synthetic-only tests for the not-yet-publishing coexistence seal prototype."""
import json
import copy
import hashlib
import os
import subprocess
import threading
import sys
from pathlib import Path
import unittest
from unittest import mock
import pipeline_coexistence_seal as seal
from test_pipeline_lod_canonical_import import PipelineLodImportTests

class CoexistenceSealTests(unittest.TestCase):
    def setUp(self):
        self.fixture = PipelineLodImportTests('test_missing_lod_dependency_refused')
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.prepare()
        self.vault, self.stage, self.api = self.fixture.vault, self.fixture.stage, self.fixture.api
        self.registry = self.vault / 'metadata/asset-import-registry.v1.json'
        self.before = self.registry.read_bytes()
    def assert_unchanged(self):
        self.assertEqual(self.registry.read_bytes(), self.before)
    def test_metadata_hash_enforces_bounded_read(self):
        path = self.vault / 'metadata' / 'oversized-synthetic.json'
        path.write_bytes(b'123456789')
        with mock.patch.object(seal, 'MAX_METADATA_BYTES', 8):
            with self.assertRaisesRegex(ValueError, 'bounded single-link regular file'):
                seal._hash(path)
        self.assertEqual(path.read_bytes(), b'123456789')
        self.assert_unchanged()

    def test_details_are_parsed_and_hashed_from_the_same_read(self):
        details_path = self.stage / 'details.v1.json'
        original = seal._read_single_link_file
        calls = []
        def observe(path, *args, **kwargs):
            data = original(path, *args, **kwargs)
            if Path(path) == details_path:
                calls.append(data)
            return data
        with mock.patch.object(seal, '_read_single_link_file', side_effect=observe):
            pins = seal.inspect_stage(self.api, self.vault, self.stage)
        self.assertEqual(len(calls), 1)
        self.assertEqual(pins['details_sha256'], hashlib.sha256(calls[0]).hexdigest())
        self.assert_unchanged()

    def test_details_changed_after_canonical_check_are_refused(self):
        original = self.api.check_stage
        def change_after_check(*args):
            checked = original(*args)
            path = self.stage / 'details.v1.json'
            path.write_bytes(path.read_bytes() + b' ')
            return checked
        with mock.patch.object(self.api, 'check_stage', side_effect=change_after_check):
            with self.assertRaisesRegex(ValueError, 'stage details changed after canonical validation'):
                seal.inspect_stage(self.api, self.vault, self.stage)
        self.assert_unchanged()
    def assert_foreign_lock_preserves_lease_record(self, lock_path, lock_content, token):
        record = self.vault / seal.TX_ROOT / (token + '.lease.json')
        record.parent.mkdir(parents=True, exist_ok=True)
        original = json.dumps({'schema': seal.LEASE_SCHEMA, 'transaction': token,
                               'owner_pid': 1, 'owner_nonce_sha256': '0' * 64}).encode()
        record.write_bytes(original)
        lock_path.parent.mkdir(parents=True, exist_ok=True)
        lock_path.write_bytes(lock_content)
        with self.assertRaises((FileExistsError, ValueError)):
            with seal.held_locks(self.vault, token):
                self.fail('foreign lock was not rejected')
        self.assertEqual(record.read_bytes(), original)
        self.assertEqual(lock_path.read_bytes(), lock_content)
        self.assert_unchanged()

    def test_foreign_writer_does_not_replace_lease_record(self):
        self.assert_foreign_lock_preserves_lease_record(
            self.vault / seal.WRITER_LOCK, b'{"owner":"foreign","pid":1}', 'pc-' + 'f' * 32)

    def test_foreign_importer_does_not_replace_lease_record(self):
        self.assert_foreign_lock_preserves_lease_record(
            self.vault / seal.IMPORT_LOCK, b'1\nforeign', 'pc-' + 'f' * 32)
        self.assertFalse((self.vault / seal.WRITER_LOCK).exists())
    def test_retired_alias_recreated_in_stage_is_refused(self):
        def add_historical_identity(details):
            card = copy.deepcopy(next(item for item in details['assets'] if item['id'] == self.fixture.owner0['id']))
            card['id'] = self.fixture.f.retired_id
            card['consolidated_sources'] = []
            card['consolidated_variants'] = []
            details['assets'].append(card)
        self.fixture.rewrite_stage(add_historical_identity)
        self.api.check_stage(self.vault, self.stage)
        with self.assertRaisesRegex(ValueError, 'recreate a consolidated identity'):
            seal.inspect_stage(self.api, self.vault, self.stage)
        self.assert_unchanged()

    def test_owner_migration_marker_is_refused(self):
        path = self.stage / 'plan.json'
        plan = self.api.read(path)
        plan['merge']['consolidated_owner_migration'] = {}
        self.api.atomic(path, plan)
        self.api.check_stage(self.vault, self.stage)
        with self.assertRaisesRegex(ValueError, 'owner migration marker is forbidden'):
            seal.inspect_stage(self.api, self.vault, self.stage)
        self.assert_unchanged()

    def test_consolidated_identity_check_runs_while_both_locks_held(self):
        original = self.api.check_consolidated_identities
        calls = []
        def observe(*args, **kwargs):
            calls.append(((self.vault / seal.WRITER_LOCK).exists(),
                          (self.vault / seal.IMPORT_LOCK).exists()))
            return original(*args, **kwargs)
        with mock.patch.object(self.api, 'check_consolidated_identities', side_effect=observe):
            seal.prepare_seal(self.api, self.vault, self.stage, 'pc-' + 'e' * 32)
        self.assertGreaterEqual(len(calls), 2)
        self.assertIn((True, True), calls)
        self.assert_unchanged()

    def test_crash_before_lease_record_preserves_locks_for_review(self):
        code = '''
import os,sys
from pathlib import Path
sys.path.insert(0,sys.argv[2])
import pipeline_coexistence_seal as seal
def crash_before_record(*_args, **_kwargs):
    os._exit(73)
seal._atomic_json=crash_before_record
with seal.held_locks(Path(sys.argv[1]), 'pc-' + '0' * 32):
    raise SystemExit(90)
'''
        run = subprocess.run([sys.executable, '-B', '-c', code, str(self.vault), str(Path(seal.__file__).parent)],
                             capture_output=True, timeout=30, check=False)
        self.assertEqual(run.returncode, 73, run.stderr.decode(errors='replace'))
        token = 'pc-' + '0' * 32
        lease = self.vault / seal.TX_ROOT / (token + '.lease.lock')
        record = self.vault / seal.TX_ROOT / (token + '.lease.json')
        journal = self.vault / seal.TX_ROOT / (token + '.json')
        locks = [self.vault / seal.WRITER_LOCK, self.vault / seal.IMPORT_LOCK, lease]
        before = {path: path.read_bytes() for path in locks}
        self.assertFalse(record.exists())
        self.assertFalse(journal.exists())
        with self.assertRaisesRegex(ValueError, 'recovery evidence missing'):
            seal.abort_interrupted_prepare(self.vault, token)
        self.assertEqual(before, {path: path.read_bytes() for path in locks})
        self.assertFalse(record.exists())
        self.assertFalse(journal.exists())
        self.assert_unchanged()
    def test_prepare_seal_retains_registry_and_rejects_reuse(self):
        result = seal.prepare_seal(self.api, self.vault, self.stage, ('pc-' + '1' * 32))
        journal = json.loads(Path(result['journal']).read_text(encoding='utf-8'))
        self.assertEqual(journal['state'], 'prepared_only')
        self.assertFalse(journal['commit_authorized'])
        self.assertEqual(journal['stage_pins']['variant_id'], self.fixture.new)
        self.assert_unchanged()
        self.assertFalse((self.vault / seal.IMPORT_LOCK).exists())
        self.assertFalse((self.vault / seal.WRITER_LOCK).exists())
        record = self.vault / seal.TX_ROOT / (('pc-' + '1' * 32) + '.lease.json')
        before_record = record.read_bytes()
        with self.assertRaisesRegex(ValueError, 'journal already exists'):
            seal.prepare_seal(self.api, self.vault, self.stage, ('pc-' + '1' * 32))
        self.assertEqual(record.read_bytes(), before_record)
        self.assert_unchanged()
    def test_foreign_writer_and_import_locks_fail_without_theft(self):
        for path, content in ((self.vault / seal.WRITER_LOCK, b'{"owner":"foreign","pid":1}'),
                              (self.vault / seal.IMPORT_LOCK, b'1\nforeign')):
            with self.subTest(path=path.name):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(content)
                with self.assertRaises((FileExistsError, ValueError)):
                    seal.prepare_seal(self.api, self.vault, self.stage, ('pc-' + '2' * 32))
                self.assertEqual(path.read_bytes(), content)
                path.unlink()
                self.assert_unchanged()
    def test_reentry_and_stage_change_are_refused(self):
        with seal.held_locks(self.vault, ('pc-' + '3' * 32)):
            with self.assertRaisesRegex(ValueError, 'already held'):
                with seal.held_locks(self.vault, ('pc-' + '3' * 32)):
                    pass
        original = seal.inspect_stage
        calls = 0
        def changed(*args):
            nonlocal calls
            calls += 1
            result = original(*args)
            if calls == 2:
                result['revision'] = '0' * 64
            return result
        with mock.patch.object(seal, 'inspect_stage', side_effect=changed):
            with self.assertRaisesRegex(ValueError, 'changed across lock'):
                seal.prepare_seal(self.api, self.vault, self.stage, ('pc-' + '4' * 32))
        self.assertFalse((self.vault / seal.TX_ROOT / (('pc-' + '4' * 32) + '.json')).exists())
        self.assert_unchanged()
    def test_stage_and_journal_tamper_after_seal_are_detected(self):
        def alter_journal(_state, journal):
            journal.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'journal changed'):
            seal.prepare_seal(self.api, self.vault, self.stage, ('pc-' + '6' * 32), checkpoint=alter_journal)
        self.assert_unchanged()
        def alter_stage(_state, _journal):
            path = self.stage / 'details.v1.json'
            path.write_bytes(path.read_bytes() + b' ')
        with self.assertRaises(ValueError):
            seal.prepare_seal(self.api, self.vault, self.stage, ('pc-' + '7' * 32), checkpoint=alter_stage)
        self.assert_unchanged()
    def test_competing_process_cannot_reenter_same_live_lease(self):
        code = """
import sys
from pathlib import Path
import pipeline_coexistence_seal as seal
try:
    with seal.held_locks(Path(sys.argv[1]),sys.argv[2]):
        raise SystemExit(90)
except ValueError as error:
    if 'lease held by another process' not in str(error):
        raise
"""
        token = 'pc-' + '9' * 32
        with seal.held_locks(self.vault, token):
            child = subprocess.run([sys.executable, '-B', '-c', code, str(self.vault), token],
                                   capture_output=True, timeout=30, check=False)
            self.assertEqual(child.returncode, 0, child.stderr.decode(errors='replace'))
            self.assertTrue((self.vault / seal.IMPORT_LOCK).is_file())
            self.assertTrue((self.vault / seal.WRITER_LOCK).is_file())
        self.assert_unchanged()
    def test_live_proof_requires_active_context_and_both_locks(self):
        token = 'pc-' + 'a' * 32
        observed = []
        def check_live(_state, _journal):
            proof = seal.observe_live_preparation(self.api, self.vault, self.stage, token)
            observed.append(proof['status'])
            record = self.vault / seal.TX_ROOT / (token + '.lease.json')
            original_record = record.read_bytes()
            try:
                modified = json.loads(original_record)
                modified['owner_nonce_sha256'] = '0' * 64
                record.write_text(json.dumps(modified), encoding='utf-8')
                with self.assertRaisesRegex(ValueError, 'lease record differs'):
                    seal.observe_live_preparation(self.api, self.vault, self.stage, token)
            finally:
                record.write_bytes(original_record)
            errors = []
            def foreign_thread():
                try:
                    seal.observe_live_preparation(self.api, self.vault, self.stage, token)
                except ValueError as error:
                    errors.append(str(error))
            thread = threading.Thread(target=foreign_thread)
            thread.start(); thread.join(timeout=10)
            self.assertFalse(thread.is_alive())
            self.assertEqual(len(errors), 1)
            self.assertIn('lease absent or foreign', errors[0])
            writer = self.vault / seal.WRITER_LOCK
            original = writer.read_bytes()
            try:
                writer.write_bytes(b'{"owner":"foreign","pid":1}')
                with self.assertRaisesRegex(ValueError, 'locks differ'):
                    seal.observe_live_preparation(self.api, self.vault, self.stage, token)
            finally:
                writer.write_bytes(original)
        seal.prepare_seal(self.api, self.vault, self.stage, token, checkpoint=check_live)
        self.assertEqual(observed, ['live_preparation_verified_not_authorized'])
        with self.assertRaisesRegex(ValueError, 'lease absent'):
            seal.observe_live_preparation(self.api, self.vault, self.stage, token)
        self.assert_unchanged()
    def test_preexisting_hardlinked_lease_refused_without_touching_target(self):
        token = 'pc-' + 'b' * 32
        target = self.vault.parent / 'synthetic-hardlink-target.bin'
        target.write_bytes(b'fixture-only')
        lease = self.vault / seal.TX_ROOT / (token + '.lease.lock')
        lease.parent.mkdir(parents=True, exist_ok=True)
        os.link(target, lease)
        before = target.read_bytes()
        with self.assertRaisesRegex(ValueError, 'single-link regular'):
            with seal.held_locks(self.vault, token):
                pass
        self.assertEqual(target.read_bytes(), before)
        self.assert_unchanged()
    def test_live_probe_rejects_substituted_hardlink_before_lock_write(self):
        token = 'pc-' + 'd' * 32
        target = self.vault.parent / 'synthetic-probe-target.bin'
        target.write_bytes(b'fixture-only')
        link = self.vault.parent / 'synthetic-probe-link.bin'
        os.link(target, link)
        original_open = Path.open
        def substitute(path, mode='r', *args, **kwargs):
            if path.name == token + '.lease.lock' and mode == 'r+b':
                return original_open(link, mode, *args, **kwargs)
            return original_open(path, mode, *args, **kwargs)
        def check_live(_state, _journal):
            with mock.patch.object(Path, 'open', substitute):
                with self.assertRaisesRegex(ValueError, 'probe is not the held'):
                    seal.observe_live_preparation(self.api, self.vault, self.stage, token)
        before = target.read_bytes()
        seal.prepare_seal(self.api, self.vault, self.stage, token, checkpoint=check_live)
        self.assertEqual(target.read_bytes(), before)
        self.assert_unchanged()
    def test_preexisting_hardlinked_lease_record_is_refused(self):
        token = 'pc-' + 'c' * 32
        target = self.vault.parent / 'synthetic-lease-record-target.json'
        target.write_text(json.dumps({'schema':seal.LEASE_SCHEMA,'transaction':token}), encoding='utf-8')
        record = self.vault / seal.TX_ROOT / (token + '.lease.json')
        record.parent.mkdir(parents=True, exist_ok=True)
        os.link(target, record)
        before = target.read_bytes()
        with self.assertRaisesRegex(ValueError, 'single-link regular'):
            with seal.held_locks(self.vault, token):
                pass
        self.assertEqual(target.read_bytes(), before)
        self.assert_unchanged()
    def test_owner_migration_domain_token_is_not_accepted(self):
        with self.assertRaisesRegex(ValueError, 'invalid coexistence transaction'):
            with seal.held_locks(self.vault, 'a' * 32):
                pass
        self.assert_unchanged()
    def test_only_new_measured_variant_can_be_sealed(self):
        original = self.api.check_stage
        def changed(*args):
            stage, plan = original(*args)
            plan['merge']['measured_asset_ids'] = [self.fixture.owner0['id']]
            return stage, plan
        with mock.patch.object(self.api, 'check_stage', side_effect=changed):
            with self.assertRaisesRegex(ValueError, 'newly measured'):
                seal.inspect_stage(self.api, self.vault, self.stage)
        self.assert_unchanged()
    def test_process_crash_leaves_prepared_evidence_and_no_registry_commit(self):
        code = """
import os,sys
from pathlib import Path
import coexistence_preflight as check
import pipeline_coexistence_seal as seal
api=check.importer_module(Path.home()/'.codex/skills/openrpg-import-assets/scripts')
seal.prepare_seal(api,Path(sys.argv[1]),Path(sys.argv[2]),'pc-'+'8'*32,checkpoint=lambda *_:os._exit(73))
"""
        run = subprocess.run([sys.executable, '-B', '-c', code, str(self.vault), str(self.stage)],
                             capture_output=True, timeout=30, check=False)
        self.assertEqual(run.returncode, 73, run.stderr.decode(errors='replace'))
        token = 'pc-' + '8' * 32
        journal = self.vault / seal.TX_ROOT / (token + '.json')
        self.assertEqual(json.loads(journal.read_text(encoding='utf-8'))['state'], 'prepared_only')
        self.assertTrue((self.vault / seal.IMPORT_LOCK).is_file())
        self.assertTrue((self.vault / seal.WRITER_LOCK).is_file())
        self.assert_unchanged()
        with self.assertRaises((ValueError, FileExistsError)):
            seal.prepare_seal(self.api, self.vault, self.stage, token)
        self.assert_unchanged()
        def stop_after_first_unlock(state, _journal):
            if state == 'lock_released':
                raise RuntimeError('simulated interruption during abort')
        with self.assertRaisesRegex(RuntimeError, 'simulated interruption'):
            seal.abort_interrupted_prepare(self.vault, token, checkpoint=stop_after_first_unlock)
        self.assertEqual(json.loads(journal.read_text(encoding='utf-8'))['state'], 'abort_started')
        self.assert_unchanged()
        writer = self.vault / seal.WRITER_LOCK
        import_lock = self.vault / seal.IMPORT_LOCK
        original_writer = writer.read_bytes()
        self.assertFalse(import_lock.exists())
        writer.write_text(json.dumps({'owner': 'foreign', 'pid': 1}), encoding='utf-8')
        foreign = writer.read_bytes()
        try:
            with self.assertRaisesRegex(ValueError, 'another transaction'):
                seal.abort_interrupted_prepare(self.vault, token)
            self.assertFalse(import_lock.exists())
            self.assertEqual(writer.read_bytes(), foreign)
        finally:
            writer.write_bytes(original_writer)
        result = seal.abort_interrupted_prepare(self.vault, token)
        self.assertEqual(result['status'], 'aborted_before_commit')
        self.assertFalse((self.vault / seal.IMPORT_LOCK).exists())
        self.assertFalse((self.vault / seal.WRITER_LOCK).exists())
        self.assert_unchanged()
    def test_interruption_after_prepared_never_commits_and_is_not_replayed(self):
        def stop(*_):
            raise RuntimeError('simulated stop')
        with self.assertRaisesRegex(RuntimeError, 'simulated stop'):
            seal.prepare_seal(self.api, self.vault, self.stage, ('pc-' + '5' * 32), checkpoint=stop)
        journal = self.vault / seal.TX_ROOT / (('pc-' + '5' * 32) + '.json')
        self.assertEqual(json.loads(journal.read_text(encoding='utf-8'))['state'], 'prepared_only')
        self.assert_unchanged()
        with self.assertRaisesRegex(ValueError, 'journal already exists'):
            seal.prepare_seal(self.api, self.vault, self.stage, ('pc-' + '5' * 32))
        self.assert_unchanged()

if __name__ == '__main__':
    unittest.main()












