import contextlib
import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import install_model_source_counterpart_readers as installer


class ReaderInstallTests(unittest.TestCase):
    def setUp(self):
        base = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
        self.tmp = tempfile.TemporaryDirectory(dir=base)
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name).resolve()
        self.vault = self.root / 'vault'
        (self.vault / '.forge-storage').mkdir(parents=True)
        (self.vault / 'metadata').mkdir()
        model, source = b'old-model-registry', b'old-source-registry'
        (self.vault / 'metadata/asset-import-registry.v1.json').write_bytes(model)
        (self.vault / 'metadata/asset-source-support-registry.v1.json').write_bytes(source)
        self.stage = self.root / 'stage'
        self.stage.mkdir()
        manifest = {'state': 'prepared_only', 'model_registry_sha256': installer.storage.sha(model),
                    'source_registry_sha256': installer.storage.sha(source)}
        (self.stage / 'stage.json').write_text(json.dumps(manifest))
        self.installed = self.root / 'installed'
        self.candidate = self.root / 'candidate'
        self.installed.mkdir()
        self.candidate.mkdir()
        self.studio = self.installed / 'studio.exe'
        self.candidate_studio = self.candidate / 'studio.exe'
        self.studio.write_bytes(b'old-studio')
        self.candidate_studio.write_bytes(b'new-studio')
        for name in ('asset_import.py', 'source_support_import.py'):
            (self.installed / name).write_bytes(('old-' + name).encode())
            (self.candidate / name).write_bytes(('new-' + name).encode())
        self.reader = self.root / 'reader.exe'
        self.reader.write_bytes(b'reader')
        self.receipt = self.vault / '.forge-storage/deployed-readers.v1.json'
        self.old_receipt = json.dumps({'studio': str(self.studio), 'reader_cli': str(self.reader),
            'reader_cli_sha256': 'a' * 64, 'python_import_reader_sha256': 'b' * 64,
            'storage_writer_sha256': 'c' * 64, 'qualification_tests': []}).encode()
        self.receipt.write_bytes(self.old_receipt)
        self.native = self.root / 'native.log'
        self.native.write_text('converted_counterpart_keeps_source_details_and_search_identity ... ok\n1 passed; 0 failed')
        self.storage_log = self.root / 'storage.log'
        self.storage_log.write_text('compacted_vault_model_keeps_library_pins_and_exports_real_glb ... ok\n'
                                    'source_graph_private_export_reads_compacted_model_and_refuses_tampered_program ... ok')
        self.guards = self.root / 'guards.log'
        self.guards.write_text('Ran 2 tests\nOK')
        self.assets = self.root / 'assets.log'
        self.assets.write_text('Ran 27 tests\nOK')
        self.sources = self.root / 'sources.log'
        self.sources.write_text('Ran 2 tests\nOK')
        self.publisher = self.root / 'publisher.log'
        self.publisher.write_text('Ran 12 tests\nOK')
        self.test_binary = self.root / 'test.exe'
        self.test_binary.write_bytes(b'test')
        self.importer = SimpleNamespace(locked=lambda _vault: contextlib.nullcontext())

    def install(self):
        return installer.install(self.vault, self.stage, self.candidate_studio, self.studio,
            self.candidate, self.installed, self.native, self.storage_log, self.guards,
            self.assets, self.sources, self.publisher, self.test_binary,
            installer.storage.sha(b'new-studio'), installer.storage.sha(b'test'),
            installer.storage.sha(b'new-asset_import.py'), installer.storage.sha(b'new-source_support_import.py'),
            self.importer)

    def test_success_updates_receipt_and_keeps_backup(self):
        with patch.object(installer, 'OLD_MODEL_IMPORTER', installer.storage.sha(b'old-asset_import.py')), \
             patch.object(installer, 'OLD_SOURCE_IMPORTER', installer.storage.sha(b'old-source_support_import.py')), \
             patch.object(installer.storage, 'verify_deployed_readers'):
            self.assertEqual(self.install()['state'], 'committed')
        self.assertEqual(self.studio.read_bytes(), b'new-studio')
        self.assertEqual((self.stage / 'reader-install-backup/studio.exe').read_bytes(), b'old-studio')
        self.assertEqual(json.loads(self.receipt.read_bytes())['studio_sha256'], installer.storage.sha(b'new-studio'))
        self.assertEqual(json.loads((self.stage / 'reader-qualification.json').read_bytes())['state'], 'ready')

    def test_receipt_failure_restores_all_readers(self):
        with patch.object(installer, 'OLD_MODEL_IMPORTER', installer.storage.sha(b'old-asset_import.py')), \
             patch.object(installer, 'OLD_SOURCE_IMPORTER', installer.storage.sha(b'old-source_support_import.py')), \
             patch.object(installer.storage, 'verify_deployed_readers', side_effect=[None, ValueError('bad receipt')]):
            with self.assertRaisesRegex(ValueError, 'bad receipt'):
                self.install()
        self.assertEqual(self.studio.read_bytes(), b'old-studio')
        self.assertEqual((self.installed / 'asset_import.py').read_bytes(), b'old-asset_import.py')
        self.assertEqual((self.installed / 'source_support_import.py').read_bytes(), b'old-source_support_import.py')
        self.assertEqual(self.receipt.read_bytes(), self.old_receipt)
        self.assertEqual(json.loads((self.stage / 'reader-install.json').read_bytes())['state'], 'rolled_back')


if __name__ == '__main__':
    unittest.main()
