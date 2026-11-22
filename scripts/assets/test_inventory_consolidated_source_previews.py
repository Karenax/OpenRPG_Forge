import json
import tempfile
import unittest
from pathlib import Path

import inventory_consolidated_source_previews as inventory
import vault_storage as storage


class PreviewInventoryTests(unittest.TestCase):
    def test_finds_different_paths_and_counts_missing_previews(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'metadata/model').mkdir(parents=True)
            digest = 'a' * 64
            card = {'id': 'src', 'preview_sha256': digest, 'preview': 'a.png'}
            source = json.dumps({'assets': [card, {'id': 'no-preview'}]}).encode()
            (root / 'metadata/source.json').write_bytes(source)
            (root / 'metadata/asset-source-support-registry.v1.json').write_text(json.dumps({
                'path': 'metadata/source.json', 'sha256': storage.sha(source)}))
            alias = dict(card, id='old', preview='b.png')
            details = json.dumps({'assets': [{'id': 'owner', 'consolidated_sources': [
                {'original_detail': alias}]}]}).encode()
            (root / 'metadata/model/details.v1.json').write_bytes(details)
            (root / 'metadata/asset-import-registry.v1.json').write_text(json.dumps({
                'packs': {'demo': {'path': 'metadata/model',
                                   'files': {'details.v1.json': storage.sha(details)}}}}))
            result = inventory.inventory(root)
            self.assertEqual(len(result['groups']), 1)
            self.assertEqual(result['groups'][0]['distinct_paths'], 2)
            self.assertEqual(result['coverage']['standalone_cards'], 2)
            self.assertEqual(result['coverage']['standalone_with_declared_preview'], 1)
            self.assertEqual(result['coverage']['model_alias_with_declared_preview'], 1)


if __name__ == '__main__':
    unittest.main()
