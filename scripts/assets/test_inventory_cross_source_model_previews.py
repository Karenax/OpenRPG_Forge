import json
import tempfile
import unittest
from pathlib import Path

import inventory_cross_source_model_previews as check
import vault_storage as storage


class CrossPreviewTests(unittest.TestCase):
    def test_same_image_in_model_and_source_detected_and_rehashed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'metadata/model').mkdir(parents=True)
            (root / 'assets').mkdir()
            payload = b'preview'
            (root / 'assets/source.png').write_bytes(payload)
            (root / 'assets/model.png').write_bytes(payload)
            sha = storage.sha(payload)
            source = json.dumps({'assets': [{'id': 'source', 'preview': 'assets/source.png',
                                             'preview_sha256': sha}]}).encode()
            (root / 'metadata/source.json').write_bytes(source)
            (root / 'metadata/asset-source-support-registry.v1.json').write_text(json.dumps({
                'path': 'metadata/source.json', 'sha256': storage.sha(source)}))
            catalog = {'assets': [{'id': 'model', 'sha256': 'modelsha', 'model': 'thing.glb',
                                   'preview': 'model.png', 'preview_sha256': sha}]}
            (root / 'assets/catalog.json').write_text(json.dumps(catalog))
            details = {'assets': [{'id': 'model', 'model_sha256': 'modelsha',
                                   'model_path': str(root / 'assets/thing.glb'),
                                   'source_catalog': str(root / 'assets/catalog.json')}]}
            raw = json.dumps(details).encode()
            (root / 'metadata/model/details.v1.json').write_bytes(raw)
            (root / 'metadata/asset-import-registry.v1.json').write_text(json.dumps({
                'packs': {'demo': {'path': 'metadata/model',
                                   'files': {'details.v1.json': storage.sha(raw)}}}}))
            result = check.inventory(root)
            self.assertEqual(len(result['groups']), 1)
            self.assertEqual(len(result['records']), 2)
            (root / 'assets/source.png').write_bytes(b'tampered')
            with self.assertRaisesRegex(ValueError, 'SHA mismatch'):
                check.inventory(root)


if __name__ == '__main__':
    unittest.main()
