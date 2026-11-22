import json
import tempfile
import unittest
from pathlib import Path

import vault_storage as storage
from unity_shared_overlay import UnitySourceResolver
from viking_lod_preview_reader import open_preview, open_revision_preview


class VikingLodPreviewReaderTests(unittest.TestCase):
    def test_raw37_v2_can_read_only_its_specific_sibling_preview(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve() / 'vault'
            parent = vault / 'candidates/hivemind'
            v1 = parent / 'viking-raw37-prefab-assemblies-v1'
            v2 = parent / 'viking-raw37-prefab-assemblies-v2'
            (v1 / 'previews').mkdir(parents=True)
            v2.mkdir()
            (vault / 'shared').mkdir()
            payload = b'sibling preview'
            (vault / 'shared/image.png').write_bytes(payload)
            item = {'file':'../viking-raw37-prefab-assemblies-v1/previews/old.png', 'sha256':storage.sha(payload)}
            catalog = v2 / 'catalog.json'
            manifest = Path(temp) / 'manifest.json'
            manifest.write_text(json.dumps({'schema':'openrpg.unity-shared-overlay.v1',
                'source_root':'candidates/hivemind/viking-raw37-prefab-assemblies-v1/previews',
                'files':[{'logical':'old.png', 'vault_path':'shared/image.png',
                          'sha256':storage.sha(payload), 'bytes':len(payload)}]}), encoding='utf8')
            resolver = UnitySourceResolver(vault, manifest, storage.sha(manifest.read_bytes()))
            def pin():
                catalog.write_text(json.dumps({'models':[{'forge_previews':[item]}]}), encoding='utf8')
                return storage.sha(catalog.read_bytes())
            with open_revision_preview(vault, catalog, 0, 0, pin(), resolver) as stream:
                self.assertEqual(stream.read(), payload)
            item['file'] = '../other/previews/old.png'
            with self.assertRaises(ValueError):
                with open_revision_preview(vault, catalog, 0, 0, pin(), resolver):
                    pass

    def test_revision_preview_uses_overlay_and_checks_scope(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve() / 'vault'
            root = vault / 'candidate'
            (root / 'previews').mkdir(parents=True)
            (vault / 'shared').mkdir()
            payload = b'revision preview'
            (vault / 'shared/image.png').write_bytes(payload)
            item = {'file':'previews/old.png', 'sha256':storage.sha(payload)}
            catalog = root / 'catalog.json'
            manifest = Path(temp) / 'manifest.json'
            manifest.write_text(json.dumps({'schema':'openrpg.unity-shared-overlay.v1',
                'source_root':'candidate/previews', 'files':[{'logical':'old.png',
                'vault_path':'shared/image.png', 'sha256':storage.sha(payload), 'bytes':len(payload)}]}), encoding='utf8')
            resolver = UnitySourceResolver(vault, manifest, storage.sha(manifest.read_bytes()))
            def pin():
                catalog.write_text(json.dumps({'models':[{'forge_previews':[item]}]}), encoding='utf8')
                return storage.sha(catalog.read_bytes())
            with open_revision_preview(vault, catalog, 0, 0, pin(), resolver) as stream:
                self.assertEqual(stream.read(), payload)
            item['file'] = '../shared/image.png'
            with self.assertRaises(ValueError):
                with open_revision_preview(vault, catalog, 0, 0, pin(), resolver):
                    pass
            item['file'] = 'previews/old.png'
            item['sha256'] = '0' * 64
            with self.assertRaises(ValueError):
                with open_revision_preview(vault, catalog, 0, 0, pin(), resolver):
                    pass

    def test_reads_shared_image_and_rejects_bad_paths_and_pins(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve() / 'vault'
            root = vault / 'previews'
            (root / 'images').mkdir(parents=True)
            (vault / 'shared').mkdir()
            payload = b'PNG payload'
            (vault / 'shared/image.png').write_bytes(payload)
            item = {'file':'images/old.png', 'sha256':storage.sha(payload)}
            catalog = root / 'catalog.json'
            manifest = Path(temp) / 'manifest.json'
            manifest.write_text(json.dumps({'schema':'openrpg.unity-shared-overlay.v1',
                'source_root':'previews/images', 'files':[{'logical':'old.png',
                'vault_path':'shared/image.png', 'sha256':storage.sha(payload), 'bytes':len(payload)}]}), encoding='utf8')
            resolver = UnitySourceResolver(vault, manifest, storage.sha(manifest.read_bytes()))
            def write_catalog():
                catalog.write_text(json.dumps({'previews':[item]}), encoding='utf8')
                return storage.sha(catalog.read_bytes())
            pin = write_catalog()
            with open_preview(vault, catalog, 0, pin, resolver) as stream:
                self.assertEqual(stream.read(), payload)
            item['file'] = '../shared/image.png'
            with self.assertRaises(ValueError):
                with open_preview(vault, catalog, 0, write_catalog(), resolver):
                    pass
            item['file'] = 'images/old.png'
            item['sha256'] = '0' * 64
            with self.assertRaises(ValueError):
                with open_preview(vault, catalog, 0, write_catalog(), resolver):
                    pass


if __name__ == '__main__':
    unittest.main()
