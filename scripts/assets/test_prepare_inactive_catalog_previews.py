import copy
import tempfile
import unittest
from pathlib import Path

from prepare_inactive_catalog_previews import derive_catalog


class InactiveCatalogPreviewTests(unittest.TestCase):
    def test_only_adds_redirect_for_inactive_preview(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve()
            catalog = vault/'candidate/catalog.json'
            doc = {'assets':[{'id':'inactive', 'preview':'images/a.png', 'preview_sha256':'a'*64,
                              'license':'keep'}, {'id':'active', 'preview':'images/b.png'}]}
            original = copy.deepcopy(doc)
            pair = {'old':str(catalog.parent/'images/a.png'), 'retained':str(vault/'shared/a.png'), 'sha256':'a'*64}
            result, ids = derive_catalog(doc, catalog, vault, [pair], {'active'})
            self.assertEqual(ids, ['inactive'])
            self.assertEqual(result['assets'][0]['preview_vault'], 'shared/a.png')
            self.assertEqual(doc, original)
            del result['assets'][0]['preview_vault']
            self.assertEqual(result, original)

    def test_refuses_active_identity_and_wrong_hash(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve()
            catalog = vault/'candidate/catalog.json'
            doc = {'assets':[{'id':'x', 'preview':'a.png', 'preview_sha256':'a'*64}]}
            pair = {'old':str(catalog.parent/'a.png'), 'retained':str(vault/'shared.png'), 'sha256':'a'*64}
            with self.assertRaisesRegex(ValueError, 'active'):
                derive_catalog(doc, catalog, vault, [pair], {'x'})
            pair['sha256'] = 'b'*64
            with self.assertRaisesRegex(ValueError, 'pin'):
                derive_catalog(doc, catalog, vault, [pair], set())


if __name__ == '__main__':
    unittest.main()
