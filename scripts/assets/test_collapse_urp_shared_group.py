import unittest
from collapse_urp_shared_group import retarget_document

class RetargetTests(unittest.TestCase):
    def test_only_matching_retained_paths_change(self):
        doc={'schema':'v1','files':[{'old':'hdrp/a','retained':'urp/remove','sha256':'a'*64,'bytes':5},
                                    {'old':'hdrp/b','retained':'urp/other','sha256':'b'*64,'bytes':6}],
             'protected_metadata':[{'path':'urp/remove.meta','sha256':'c'*64}],'license':'kept'}
        result,hits=retarget_document(doc,{'urp/remove'},'urp/canonical')
        self.assertEqual(hits,['urp/remove']);self.assertEqual(result['files'][0]['retained'],'urp/canonical')
        self.assertEqual(doc['files'][0]['retained'],'urp/remove');self.assertEqual(result['files'][1],doc['files'][1])
        self.assertEqual(result['protected_metadata'],doc['protected_metadata']);self.assertEqual(result['license'],'kept')

if __name__=='__main__':unittest.main()
