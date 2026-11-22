import json
import contextlib
import hashlib
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import publish_model_source_counterparts as publisher
import stage_model_source_counterparts as stager


class CounterpartSwapTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.source = self.root / 'source.json'
        self.model = self.root / 'model.json'
        self.journal = self.root / 'journal.json'
        self.source.write_bytes(b'old-source')
        self.model.write_bytes(b'old-model')
        self.record = {'state': 'prepared'}

    @staticmethod
    def atomic(path, data):
        path.write_bytes(data)

    def run_swap(self, atomic):
        publisher.commit_pointers(self.source, self.model, b'old-source', b'old-model',
                                  b'new-source', b'new-model', self.journal, self.record, atomic)

    def test_two_pointers_and_journal_commit(self):
        self.run_swap(self.atomic)
        self.assertEqual(self.source.read_bytes(), b'new-source')
        self.assertEqual(self.model.read_bytes(), b'new-model')
        self.assertEqual(json.loads(self.journal.read_bytes())['state'], 'committed')

    def test_second_pointer_failure_restores_source(self):
        def fail_model(path, data):
            if path == self.model:
                raise OSError('simulated write failure')
            self.atomic(path, data)
        with self.assertRaisesRegex(OSError, 'simulated'):
            self.run_swap(fail_model)
        self.assertEqual(self.source.read_bytes(), b'old-source')
        self.assertEqual(self.model.read_bytes(), b'old-model')
        self.assertEqual(json.loads(self.journal.read_bytes())['state'], 'aborted')

    def test_concurrent_registry_change_refuses_swap(self):
        self.model.write_bytes(b'other-writer')
        with self.assertRaisesRegex(ValueError, 'registry changed'):
            self.run_swap(self.atomic)
        self.assertEqual(self.source.read_bytes(), b'old-source')
        self.assertEqual(self.model.read_bytes(), b'other-writer')

    def test_recovery_restores_first_pointer_after_interruption(self):
        metadata = self.root / 'metadata'
        history = metadata / 'asset-consolidation-history'
        history.mkdir(parents=True)
        (metadata / 'asset-import-history').mkdir()
        (self.root / '.forge-storage').mkdir()
        source = metadata / 'asset-source-support-registry.v1.json'
        model = metadata / 'asset-import-registry.v1.json'
        source.write_bytes(b'new-source')
        model.write_bytes(b'old-model')
        journal = history / ('a' * 32 + '.json')
        journal.write_text(json.dumps({
            'schema': 'openrpg.model-source-counterpart-transaction.v1', 'state': 'prepared',
            'source_old_hex': b'old-source'.hex(), 'source_new_hex': b'new-source'.hex(),
            'model_old_hex': b'old-model'.hex(), 'model_new_hex': b'new-model'.hex(), 'events': [],
        }))
        importer = SimpleNamespace(locked=lambda _vault: contextlib.nullcontext())
        source_importer = SimpleNamespace(atomic_write=self.atomic)
        self.assertEqual(publisher.recover(self.root, journal, importer, source_importer), 'aborted')
        self.assertEqual(source.read_bytes(), b'old-source')
        self.assertEqual(model.read_bytes(), b'old-model')
        self.assertEqual(json.loads(journal.read_bytes())['state'], 'aborted')


class CounterpartPublisherTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name).resolve()
        (self.root / '.forge-storage').mkdir()
        pack = self.root / 'metadata' / 'rev'
        pack.mkdir(parents=True)
        self.source_id = 'demo.variant-deadbeef.prefab-one'
        source = {'id': self.source_id, 'pack_id': 'demo.variant-deadbeef',
                  'availability': 'source_support', 'license': 'CC0', 'reason': 'unconverted'}
        details = {'schema_version': 1, 'pack_id': 'demo', 'assets': [
            {'id': 'demo.prefab-one', 'license': 'CC0'}]}
        profiles = {'schema_version': 1, 'profiles': [{'external_id': 'demo.prefab-one'}]}
        d, p = stager.encoded(details), stager.encoded(profiles)
        (pack / 'details.v1.json').write_bytes(d)
        (pack / 'profiles.v1.json').write_bytes(p)
        registry = {'schema_version': 1, 'packs': {'demo': {'path': 'metadata/rev',
                    'files': {'details.v1.json': publisher.storage.sha(d),
                              'profiles.v1.json': publisher.storage.sha(p)}}}}
        self.mp = self.root / 'metadata/asset-import-registry.v1.json'
        self.mp.write_bytes(stager.encoded(registry))
        catalog = {'schema_version': 1, 'assets': [source]}
        source_raw = stager.encoded(catalog)
        (self.root / 'metadata/sources.json').write_bytes(source_raw)
        pointer = {'schema_version': 1, 'path': 'metadata/sources.json',
                   'sha256': publisher.storage.sha(source_raw), 'revision': publisher.storage.sha(source_raw)}
        self.sp = self.root / 'metadata/asset-source-support-registry.v1.json'
        self.sp.write_bytes(stager.encoded(pointer))
        mapping = {'model_registry_sha256': publisher.storage.sha(self.mp.read_bytes()),
                   'source_registry_sha256': publisher.storage.sha(self.sp.read_bytes()),
                   'rows': [{'source_id': self.source_id, 'model_ids': ['demo.prefab-one']}]}
        self.mapping = self.root / 'mapping.json'
        self.ids = self.root / 'ids.json'
        self.mapping.write_bytes(stager.encoded(mapping))
        self.ids.write_bytes(stager.encoded([self.source_id]))
        docs, new_catalog = stager.prepare(self.root, mapping, {self.source_id})
        self.stage = self.root / 'stage'
        self.stage.mkdir()
        model_stage = stager.encoded(docs['demo'])
        (self.stage / 'demo.details.json').write_bytes(model_stage)
        source_stage = stager.encoded(new_catalog)
        (self.stage / 'source-support.json').write_bytes(source_stage)
        manifest = {'state': 'prepared_only', 'model_registry_sha256': mapping['model_registry_sha256'],
                    'source_registry_sha256': mapping['source_registry_sha256'],
                    'mapping_sha256': publisher.storage.sha(self.mapping.read_bytes()),
                    'ids_sha256': publisher.storage.sha(self.ids.read_bytes()), 'source_count': 1,
                    'model_packs': {'demo': {'path': 'demo.details.json',
                                             'sha256': publisher.storage.sha(model_stage)}},
                    'source_catalog_sha256': publisher.storage.sha(source_stage)}
        (self.stage / 'stage.json').write_bytes(stager.encoded(manifest))
        self.studio = self.root / 'studio.exe'
        self.studio.write_bytes(b'studio')
        native = self.root / 'native.log'
        native.write_text('converted_counterpart_keeps_source_details_and_search_identity ... ok\n1 passed; 0 failed')
        imports = self.root / 'imports.log'
        imports.write_text('Ran 2 tests\nOK')
        binary = self.root / 'test.exe'
        binary.write_bytes(b'test')
        importer_file = self.root / 'asset_import.py'
        importer_file.write_bytes(b'model-importer')
        source_file = self.root / 'source_importer.py'
        source_file.write_bytes(b'source-importer')
        proof = {'state': 'ready', 'stage_sha256': publisher.storage.sha((self.stage / 'stage.json').read_bytes()),
                 'studio_sha256': publisher.storage.sha(self.studio.read_bytes()),
                 'model_importer_sha256': publisher.storage.sha(importer_file.read_bytes()),
                 'source_importer_sha256': publisher.storage.sha(source_file.read_bytes()),
                 'publisher_sha256': publisher.storage.sha(Path(publisher.__file__).read_bytes()),
                 'stager_sha256': publisher.storage.sha(Path(stager.__file__).read_bytes()),
                 'native_test': 'passed', 'importer_tests': 'passed',
                 'native_log': str(native), 'native_log_sha256': publisher.storage.sha(native.read_bytes()),
                 'importer_log': str(imports), 'importer_log_sha256': publisher.storage.sha(imports.read_bytes()),
                 'native_test_binary': str(binary), 'native_test_binary_sha256': publisher.storage.sha(binary.read_bytes())}
        self.proof = self.root / 'proof.json'
        self.proof.write_bytes(stager.encoded(proof))
        receipt = {'studio': str(self.studio), 'reader_cli': str(binary)}
        (self.root / '.forge-storage/deployed-readers.v1.json').write_bytes(stager.encoded(receipt))
        self.importer = SimpleNamespace(__file__=str(importer_file),
            locked=lambda _vault: contextlib.nullcontext(), retained_history=lambda _v, _old, _new: [])
        def load(vault):
            sr, mr = self.sp.read_bytes(), self.mp.read_bytes()
            sp = json.loads(sr)
            return {'catalog': json.loads((vault / sp['path']).read_bytes()), 'packs': {'demo'},
                    'model_ids': {'demo.prefab-one'}, 'asset_registry': json.loads(mr),
                    'support_registry_raw': sr, 'asset_registry_raw': mr,
                    'support_registry_path': self.sp, 'asset_registry_path': self.mp}
        self.source_importer = SimpleNamespace(__file__=str(source_file), load_state=load,
            validate_entry=lambda *args: None, validate_catalog=lambda *args: None,
            atomic_write=lambda path, raw: Path(path).write_bytes(raw))

    def test_publishes_both_registries_and_preserves_full_source(self):
        with patch.object(publisher.storage, 'verify_deployed_readers'):
            result = publisher.publish(self.root, self.stage, self.mapping, self.ids, self.proof,
                                       self.studio, self.importer, self.source_importer)
        self.assertEqual(result['source_cards'], 1)
        source_pointer = json.loads(self.sp.read_bytes())
        self.assertEqual(json.loads((self.root / source_pointer['path']).read_bytes())['assets'], [])
        model_pointer = json.loads(self.mp.read_bytes())['packs']['demo']
        detail = json.loads((self.root / model_pointer['path'] / 'details.v1.json').read_bytes())
        alias = detail['assets'][0]['consolidated_sources'][0]
        self.assertEqual(alias['retired_id'], self.source_id)
        self.assertEqual(alias['original_detail']['reason'], 'unconverted')
        self.assertTrue((self.root / 'metadata/sources.json').exists())

    def test_stage_tampering_cannot_publish(self):
        (self.stage / 'demo.details.json').write_text('{}')
        old_source, old_model = self.sp.read_bytes(), self.mp.read_bytes()
        with patch.object(publisher.storage, 'verify_deployed_readers'):
            with self.assertRaisesRegex(ValueError, 'changed'):
                publisher.publish(self.root, self.stage, self.mapping, self.ids, self.proof,
                                  self.studio, self.importer, self.source_importer)
        self.assertEqual(self.sp.read_bytes(), old_source)
        self.assertEqual(self.mp.read_bytes(), old_model)

    def test_rollback_restores_exact_prior_registries(self):
        old_source, old_model = self.sp.read_bytes(), self.mp.read_bytes()
        with patch.object(publisher.storage, 'verify_deployed_readers'):
            result = publisher.publish(self.root, self.stage, self.mapping, self.ids, self.proof,
                                       self.studio, self.importer, self.source_importer)
        journal = self.root / 'metadata/asset-consolidation-history' / (result['transaction'] + '.json')
        self.assertEqual(publisher.rollback(self.root, journal, self.importer, self.source_importer), 'rolled_back')
        self.assertEqual(self.sp.read_bytes(), old_source)
        self.assertEqual(self.mp.read_bytes(), old_model)
        self.assertEqual(json.loads(journal.read_bytes())['state'], 'rolled_back')

    def test_rollback_refuses_missing_prior_source_catalog_before_pointer_change(self):
        with patch.object(publisher.storage, 'verify_deployed_readers'):
            result = publisher.publish(self.root, self.stage, self.mapping, self.ids, self.proof,
                                       self.studio, self.importer, self.source_importer)
        journal = self.root / 'metadata/asset-consolidation-history' / (result['transaction'] + '.json')
        (self.root / 'metadata/sources.json').unlink()
        source, model = self.sp.read_bytes(), self.mp.read_bytes()
        with self.assertRaisesRegex(ValueError, 'restore its compressed revision'):
            publisher.rollback(self.root, journal, self.importer, self.source_importer)
        self.assertEqual((self.sp.read_bytes(), self.mp.read_bytes()), (source, model))

    def test_rollback_refuses_missing_prior_source_preview(self):
        old = {'schema_version': 1, 'assets': [{'availability': 'source_support',
            'preview': 'missing.png', 'preview_sha256': 'a' * 64}]}
        raw = stager.encoded(old)
        path = self.root / 'metadata/sources.json'
        path.write_bytes(raw)
        source = stager.encoded({'path': 'metadata/sources.json', 'sha256': publisher.storage.sha(raw)})
        model = stager.encoded({'packs': {}})
        with self.assertRaisesRegex(ValueError, 'restore it before rollback'):
            publisher.require_rollback_snapshots(self.root, source, model, model)


if __name__ == '__main__':
    unittest.main()
