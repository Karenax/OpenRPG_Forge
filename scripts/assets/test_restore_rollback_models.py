import contextlib
import json
import pathlib
import tempfile
import unittest
from unittest.mock import patch

import restore_rollback_models as tool


class FakeImporter:
    def safe_id(self, value):
        if value != 'pack':
            raise ValueError('invalid pack')

    @contextlib.contextmanager
    def locked(self, vault):
        yield

    def registry(self, vault):
        return json.loads((vault / 'metadata/asset-import-registry.v1.json').read_bytes())

    def read(self, path):
        return json.loads(path.read_bytes())

    def historical_snapshot_bytes(self, vault, root, name, expected):
        data = (root / name).read_bytes()
        if tool.storage.sha(data) != expected:
            raise ValueError('historical SHA mismatch')
        return root / name, data

    def check_consolidated_cards(self, vault, pack, details, registry):
        if details['pack_id'] != pack:
            raise ValueError('invalid historical pack')


class RestoreRollbackTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.vault = pathlib.Path(self.temp.name).resolve()
        (self.vault / 'metadata/asset-import-history').mkdir(parents=True)
        (self.vault / '.forge-storage').mkdir()
        (self.vault / 'models').mkdir()
        self.cli = self.vault / 'reader.exe'
        self.cli.write_bytes(b'reader')
        self.missing = self.vault / 'models/missing.glb'
        self.existing = self.vault / 'models/existing.glb'
        self.existing.write_bytes(b'existing')
        snapshot = self.vault / 'metadata/previous'
        snapshot.mkdir()
        details = {'pack_id': 'pack', 'assets': [
            {'id': 'a', 'model_path': str(self.missing), 'model_sha256': 'b' * 64},
            {'id': 'b', 'model_path': str(self.existing), 'model_sha256': 'c' * 64}]}
        for name, value in [('details.v1.json', details), ('profiles.v1.json', {'profiles': []})]:
            (snapshot / name).write_text(json.dumps(value), encoding='utf8')
        previous = {'revision': 'd' * 64, 'path': 'metadata/previous', 'files': {
            name: tool.storage.sha((snapshot / name).read_bytes())
            for name in ('details.v1.json', 'profiles.v1.json')}}
        self.current = {'revision': 'a' * 64, 'transaction': '1' * 32}
        self.index = self.vault / 'metadata/asset-import-registry.v1.json'
        self.index.write_text(json.dumps({'packs': {'pack': self.current}}), encoding='utf8')
        self.journal = self.vault / ('metadata/asset-import-history/' + '1' * 32 + '.json')
        self.journal.write_text(json.dumps({'state': 'committed', 'pack_id': 'pack',
                                            'next': self.current, 'previous': previous}), encoding='utf8')

    def test_restores_only_missing_descriptor_without_changing_registry(self):
        before = self.index.read_bytes()
        def restore(vault, path, sha, cli):
            self.assertEqual((path, sha), (self.missing, 'b' * 64))
            path.write_bytes(b'descriptor')
            return {'path': str(path), 'state': 'restored'}
        with patch.object(tool.storage, 'restore_descriptor', side_effect=restore):
            result = tool.restore_previous(self.vault, 'pack', 'a' * 64, FakeImporter(), self.cli)
        self.assertEqual(len(result['restored']), 1)
        self.assertFalse(result['rollback_applied'])
        self.assertEqual(self.existing.read_bytes(), b'existing')
        self.assertEqual(self.index.read_bytes(), before)

    def test_refuses_stale_revision_before_restoring(self):
        with patch.object(tool.storage, 'restore_descriptor') as restore:
            with self.assertRaisesRegex(ValueError, 'revision conflict'):
                tool.restore_previous(self.vault, 'pack', 'e' * 64, FakeImporter(), self.cli)
        restore.assert_not_called()

    def test_refuses_uncommitted_journal_before_restoring(self):
        data = json.loads(self.journal.read_bytes())
        data['state'] = 'prepared'
        self.journal.write_text(json.dumps(data), encoding='utf8')
        with patch.object(tool.storage, 'restore_descriptor') as restore:
            with self.assertRaisesRegex(ValueError, 'rollback journal'):
                tool.restore_previous(self.vault, 'pack', 'a' * 64, FakeImporter(), self.cli)
        restore.assert_not_called()


if __name__ == '__main__':
    unittest.main()
