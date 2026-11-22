import copy
import unittest
from pathlib import Path
from merge_preview_catalogs import merge_preview_catalogs, apply_preview_mappings


class MergePreviewCatalogTests(unittest.TestCase):
    def test_applies_exact_mappings_and_preserves_existing_redirects(self):
        vault=Path('F:/vault');cat=vault/'normalized/pack/catalog.json'
        original={'assets':[{'id':'a','preview':'previews/a.png','preview_sha256':'a'*64},
                            {'id':'b','preview':'previews/b.png','preview_sha256':'b'*64,'preview_vault':'normalized/other/b.png'}]}
        row={'old':str(cat.parent/'previews/a.png'),'retained':str(vault/'normalized/other/a.png'),'sha256':'a'*64}
        updated=apply_preview_mappings(original,cat,vault,[row])
        self.assertEqual(updated['assets'][0]['preview_vault'],'normalized/other/a.png')
        self.assertEqual(updated['assets'][1],original['assets'][1]);self.assertNotIn('preview_vault',original['assets'][0])
        with self.assertRaisesRegex(ValueError,'coverage'):apply_preview_mappings(original,cat,vault,[dict(row,old=str(cat.parent/'previews/missing.png'))])
        with self.assertRaisesRegex(ValueError,'conflicts'):apply_preview_mappings(original,cat,vault,[dict(row,sha256='f'*64)])

    def test_merges_distinct_redirects_without_mutating_inputs(self):
        a={'id':'pack','assets':[{'id':'a','preview_sha256':'a'*64,'preview_vault':'normalized/p/a.png'}, {'id':'b','preview_sha256':'b'*64}]}
        b={'id':'pack','assets':[{'id':'b','preview_sha256':'b'*64,'preview_vault':'normalized/p/b.png'}, {'id':'a','preview_sha256':'a'*64}]}
        before=copy.deepcopy((a,b));result=merge_preview_catalogs(a,b)
        self.assertEqual([x['preview_vault'] for x in result['assets']],['normalized/p/a.png','normalized/p/b.png'])
        self.assertEqual((a,b),before)

    def test_refuses_conflict_or_non_preview_differences(self):
        a={'assets':[{'id':'x','preview_sha256':'a'*64,'preview_vault':'normalized/p/a.png'}]}
        b=copy.deepcopy(a);b['assets'][0]['preview_vault']='normalized/p/b.png'
        with self.assertRaisesRegex(ValueError,'conflicting'):merge_preview_catalogs(a,b)
        b=copy.deepcopy(a);b['assets'][0]['preview_sha256']='b'*64
        with self.assertRaisesRegex(ValueError,'beyond preview'):merge_preview_catalogs(a,b)
        b=copy.deepcopy(a);b['assets'][0]['preview_vault']='../outside.png'
        with self.assertRaisesRegex(ValueError,'escapes'):merge_preview_catalogs(a,b)
        with self.assertRaisesRegex(ValueError,'identities differ'):merge_preview_catalogs(a,{'assets':[]})


if __name__=='__main__':unittest.main()
