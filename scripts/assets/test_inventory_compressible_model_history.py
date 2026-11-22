import json
import tempfile
import unittest
from pathlib import Path

from inventory_compressible_model_history import inventory


class HistoricalInventoryTests(unittest.TestCase):
    def test_includes_registered_history_only_and_excludes_prior_scope(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            paths = ['metadata/asset-import-revisions/demo/' + c * 64 for c in 'ab']
            for path in paths:
                folder = root / path
                folder.mkdir(parents=True)
                for name in ('details.v1.json', 'profiles.v1.json'):
                    (folder / name).write_bytes(b'{}')
            prior = {'path': paths[1], 'revision': 'b' * 64,
                     'files': {'details.v1.json': 'c' * 64, 'profiles.v1.json': 'd' * 64}}
            reg = {'packs': {'demo': {'path': paths[0], 'history': [prior]},
                             'demo.witch': {'path': 'ignored', 'history': [prior]}}}
            (root / 'metadata/asset-import-registry.v1.json').write_text(json.dumps(reg))
            result = inventory(root)
            self.assertEqual(len(result['rows']), 2)
            self.assertTrue(all(row['revision'] == 'b' * 64 for row in result['rows']))
            self.assertEqual(len(result['skipped']), 1)

    def test_already_compressed_history_is_skipped_without_original(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            active = 'metadata/asset-import-revisions/demo/' + 'a' * 64
            history = 'metadata/asset-import-revisions/demo/' + 'b' * 64
            for rel in (active, history):
                (root / rel).mkdir(parents=True)
            (root / history / 'details.v1.json.gz').write_bytes(b'compressed')
            (root / history / 'profiles.v1.json').write_bytes(b'{}')
            prior = {'path': history, 'revision': 'b' * 64,
                     'files': {'details.v1.json': 'c' * 64, 'profiles.v1.json': 'd' * 64}}
            (root / 'metadata/asset-import-registry.v1.json').write_text(json.dumps(
                {'packs': {'demo': {'path': active, 'history': [prior]}}}))
            result = inventory(root)
            self.assertEqual([r['path'] for r in result['rows']], [history + '/profiles.v1.json'])
            self.assertEqual(result['skipped'][0]['reason'], 'compressed copy exists')


if __name__ == '__main__':
    unittest.main()
