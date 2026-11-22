import json
import tempfile
import unittest
from pathlib import Path

from inventory_model_revision_storage import inventory


class ModelRevisionStorageTests(unittest.TestCase):
    def test_distinguishes_active_history_and_unregistered(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            paths = ['metadata/asset-import-revisions/demo/' + char * 64 for char in 'abc']
            for path in paths:
                folder = root / path
                folder.mkdir(parents=True)
                (folder / 'details.v1.json').write_bytes(b'123')
                (folder / 'profiles.v1.json').write_bytes(b'45')
            registry = {'packs': {'demo': {'path': paths[0], 'history': [{'path': paths[1]}]}}}
            (root / 'metadata/asset-import-registry.v1.json').write_text(json.dumps(registry))
            result = inventory(root)
            self.assertEqual({row['role'] for row in result['rows']}, {'active', 'history', 'unregistered'})
            self.assertEqual(sum(sum(row['files'].values()) for row in result['rows']), 15)


if __name__ == '__main__':
    unittest.main()
