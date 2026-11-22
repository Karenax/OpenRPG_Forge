import io
import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image, PngImagePlugin
import png_exact_metadata_delta as delta
import stage_source_preview_png_deltas as stage
import vault_storage as storage


def png(date):
    image = Image.new('RGBA', (4, 4), (1, 2, 3, 4))
    info = PngImagePlugin.PngInfo()
    info.add_text('Date', date)
    output = io.BytesIO()
    image.save(output, 'PNG', pnginfo=info)
    return output.getvalue()


class PreviewStageTests(unittest.TestCase):
    def test_stages_one_alias_with_exact_reconstruction_without_mutating_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'metadata').mkdir()
            (root / 'previews').mkdir()
            new, old = png('new'), png('old')
            (root / 'previews/new.png').write_bytes(new)
            (root / 'previews/old.png').write_bytes(old)
            owner = {'id': 'asset', 'preview': 'previews/new.png', 'preview_sha256': storage.sha(new),
                     'consolidated_sources': [{'retired_id': 'legacy', 'original_detail': {
                         'id': 'legacy', 'preview': 'previews/old.png', 'preview_sha256': storage.sha(old)}}]}
            original = json.dumps({'assets': [owner]}).encode()
            (root / 'metadata/catalog.json').write_bytes(original)
            source = json.dumps({'path': 'metadata/catalog.json', 'sha256': storage.sha(original)}).encode()
            model = b'{}'
            (root / 'metadata/asset-source-support-registry.v1.json').write_bytes(source)
            (root / 'metadata/asset-import-registry.v1.json').write_bytes(model)
            def row(name, sha, ident):
                return {'path': str(root / 'previews' / name), 'sha256': sha,
                        'ids': [{'id': ident, 'owner': 'asset', 'kind': 'source'}]}
            classification = {'source_registry_sha256': storage.sha(source), 'model_registry_sha256': storage.sha(model),
                              'groups': [{'same_color_metadata': True, 'common_owners': ['asset'],
                                          'paths': [row('new.png', storage.sha(new), 'asset'),
                                                    row('old.png', storage.sha(old), 'legacy')]}]}
            catalog, plan = stage.prepare(root, classification)
            self.assertEqual(len(plan['rows']), 1)
            alias = catalog['assets'][0]['consolidated_sources'][0]
            self.assertEqual(alias['original_detail']['preview'], 'previews/new.png')
            self.assertEqual(delta.restore(new, alias['original_preview_reconstruction']['recipe']), old)
            self.assertEqual((root / 'metadata/catalog.json').read_bytes(), original)
            self.assertEqual((root / 'previews/old.png').read_bytes(), old)


if __name__ == '__main__':
    unittest.main()
