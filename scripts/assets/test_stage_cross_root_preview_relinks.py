import unittest
from stage_cross_root_preview_relinks import select


class CrossRootTests(unittest.TestCase):
    def test_preferred_preview_retains_the_requested_path(self):
        rows=[{'path':r'F:\Vault\hdrp\image.png','models':[{'id':'hdrp'}]},
              {'path':r'F:\Vault\urp\image.png','models':[{'id':'urp'}],'preferred':True}]
        inv={'groups':[{'sha256':'a'*64,'paths':rows}]}
        paths,ids=select(inv)
        self.assertEqual(set(ids),{'hdrp'})
        self.assertEqual(next(iter(paths.values()))['retained'],rows[1]['path'])
        rows[0]['preferred']=True
        with self.assertRaisesRegex(ValueError,'ambiguous preferred preview'):
            select(inv)

    def test_selects_one_retained_path_without_duplicate_model_ids(self):
        inv={'groups':[{'sha256':'a'*64,'paths':[
            {'path':r'F:\Vault\a\one.png','models':[{'id':'a'}]},
            {'path':r'F:\Vault\b\two.png','models':[{'id':'b'}]},
            {'path':r'F:\Vault\c\three.png','models':[{'id':'c'}]}]}]}
        paths,ids=select(inv)
        self.assertEqual(len(paths),2)
        self.assertEqual(set(ids),{'b','c'})
        self.assertTrue(all(x['retained'].endswith('one.png') for x in paths.values()))

    def test_rejects_model_identity_reused_across_candidates(self):
        inv={'groups':[{'sha256':'a'*64,'paths':[
            {'path':r'F:\Vault\a\one.png','models':[{'id':'a'}]},
            {'path':r'F:\Vault\b\two.png','models':[{'id':'b'}]},
            {'path':r'F:\Vault\c\three.png','models':[{'id':'b'}]}]}]}
        with self.assertRaisesRegex(ValueError,'duplicate model identity'):
            select(inv)


if __name__=='__main__':
    unittest.main()
