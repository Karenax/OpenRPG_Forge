import unittest
from collapse_urp_shared_batch import retarget_document

class BatchRetargetTests(unittest.TestCase):
    def test_multiple_groups_change_only_matching_pinned_paths(self):
        doc={'files':[{'old':'h/a','retained':'u/one','sha256':'a'*64,'bytes':10},{'old':'h/b','retained':'u/two','sha256':'b'*64,'bytes':20},{'old':'h/c','retained':'u/other','sha256':'c'*64,'bytes':30}],'protected_metadata':[{'path':'u/one.meta','sha256':'d'*64}]}
        mapping={'u/one':{'retained':'u/common-a','sha256':'a'*64,'bytes':10},'u/two':{'retained':'u/common-b','sha256':'b'*64,'bytes':20}}
        result,hits=retarget_document(doc,mapping)
        self.assertEqual([r['retained'] for r in result['files']],['u/common-a','u/common-b','u/other'])
        self.assertEqual(dict(hits),{'u/one':1,'u/two':1});self.assertEqual(result['protected_metadata'],doc['protected_metadata'])
        self.assertEqual(doc['files'][0]['retained'],'u/one')
        mapping['u/one']['sha256']='e'*64
        with self.assertRaisesRegex(ValueError,'pin differs'):retarget_document(doc,mapping)

if __name__=='__main__':unittest.main()
