import copy
import tempfile
import unittest
from pathlib import Path

from stage_nested_preview_relinks import derive_catalog, replace_nested_catalog


class NestedPreviewStageTests(unittest.TestCase):
    def test_multiple_identities_can_share_one_preview(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve(); catalog = vault/'candidate/catalog.json'
            row = {'old':'candidate/images/a.png', 'retained':'shared/a.png', 'sha256':'a'*64}
            doc = {'assets':[{'id': ident, 'preview':'images/a.png', 'preview_sha256':'a'*64}
                             for ident in ('one', 'two', 'three')]}
            updated, ids = derive_catalog(doc, catalog, vault, [row])
            self.assertEqual(ids, ['one', 'three', 'two'])
            self.assertTrue(all(x['preview_vault'] == row['retained'] for x in updated['assets']))
            self.assertNotIn('preview_vault', doc['assets'][0])

    def test_preview_can_be_relative_to_package_parent(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve()
            catalog = vault/'candidates/hivemind/example/catalog.json'
            row = {'old':'candidates/hivemind/example/images/a.png',
                   'retained':'originals/shared/a.png', 'sha256':'a'*64}
            doc = {'assets':[{'id':'one', 'preview':'example/images/a.png', 'preview_sha256':'a'*64}]}
            updated, ids = derive_catalog(doc, catalog, vault, [row])
            self.assertEqual(ids, ['one'])
            self.assertEqual(updated['assets'][0]['preview_vault'], row['retained'])

    def test_catalog_under_subdirectory_resolves_package_relative_preview(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve()
            catalog = vault/'normalized/hivemind/birds-source-graph/promotion-urp/catalog.json'
            row = {'old':'normalized/hivemind/birds-source-graph/images/01.png',
                   'retained':'normalized/hivemind/birds-source-graph/images/00.png','sha256':'a'*64}
            doc = {'assets':[{'id':'bird','preview':'images/01.png','preview_sha256':'a'*64}]}
            result, ids = derive_catalog(doc,catalog,vault,[row])
            self.assertEqual(ids,['bird'])
            self.assertEqual(result['assets'][0]['preview_vault'],row['retained'])

    def test_redirect_keeps_catalog_fields_and_nested_origin(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve(); catalog = vault/'candidate/catalog.json'
            original = {'assets':[{'id':'old', 'preview':'images/a.png', 'preview_sha256':'a'*64}]}
            row = {'old':'candidate/images/a.png', 'retained':'shared/a.png', 'sha256':'a'*64}
            result, ids = derive_catalog(original, catalog, vault, [row])
            self.assertEqual(ids, ['old'])
            self.assertEqual(result['assets'][0].pop('preview_vault'), 'shared/a.png')
            self.assertEqual(result, original)
            details = {'assets':[{'id':'main', 'consolidated_variants':[{'original_detail':{
                'id':'old', 'source_catalog':str(catalog),
                'source_catalog_archive_origin':{'path':'original', 'sha256':'b'*64}}}]}]}
            old_details = copy.deepcopy(details); changed = []
            replace_nested_catalog(details, catalog, catalog.parent/'openrpg-archive-new.json', changed)
            self.assertEqual(changed, ['old'])
            detail = details['assets'][0]['consolidated_variants'][0]['original_detail']
            self.assertEqual(detail['source_catalog_archive_origin'], old_details['assets'][0]['consolidated_variants'][0]['original_detail']['source_catalog_archive_origin'])

    def test_missing_origin_is_rejected(self):
        value = {'id':'old', 'source_catalog':str(Path('C:/old.json'))}
        with self.assertRaisesRegex(ValueError, 'archive origin'):
            replace_nested_catalog(value, Path('C:/old.json'), Path('C:/new.json'), [])

    def test_explicit_new_origin_pins_the_original_catalog(self):
        old=Path('C:/old.json');new=Path('C:/new.json');value={'id':'old','source_catalog':str(old)};changed=[]
        replace_nested_catalog(value,old,new,changed,'a'*64)
        self.assertEqual(value['source_catalog'],str(new))
        self.assertEqual(value['source_catalog_archive_origin'],{'path':str(old),'sha256':'a'*64})
        self.assertEqual(changed,['old'])
        with self.assertRaisesRegex(ValueError,'invalid archive origin SHA'):
            replace_nested_catalog({'id':'x','source_catalog':str(old)},old,new,[],'bad')


if __name__ == '__main__':
    unittest.main()
