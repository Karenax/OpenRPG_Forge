import json
import tempfile
import unittest
from pathlib import Path

from inventory_prior_source_catalogs import inventory


class PriorCatalogTests(unittest.TestCase):
    def test_excludes_active_revision_and_invalid_directories(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            revisions = root / 'metadata/asset-source-support-revisions'
            (root / 'metadata/asset-source-support-transactions').mkdir(parents=True)
            for key in ('a' * 64, 'b' * 64, 'invalid'):
                folder = revisions / key
                folder.mkdir(parents=True)
                (folder / 'source-support.v1.json').write_bytes(b'{}')
            (root / 'metadata/asset-source-support-registry.v1.json').write_text(json.dumps({
                'path': 'metadata/asset-source-support-revisions/' + 'a' * 64 + '/source-support.v1.json'}))
            (root / 'metadata/asset-import-registry.v1.json').write_text('{}')
            result = inventory(root)
            self.assertEqual([r['sha256'] for r in result['rows']], ['b' * 64])


if __name__ == '__main__':
    unittest.main()
