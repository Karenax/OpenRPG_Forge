import unittest
from relink_source_diagnostic_texture import rewrite

class DiagnosticRelinkTests(unittest.TestCase):
    def test_only_diagnostic_path_changes_and_original_is_preserved(self):
        old='F:/work/old.png';new='F:/work/new.png';pin='a'*64;meta='b'*64
        texture={'source':old,'source_sha256':pin,'archived_sha256':pin,'source_meta':old+'.meta','source_meta_sha256':meta,'archive_member':'guid/asset'}
        catalog={'assets':[{'id':'a','consolidated_sources':[{'original_detail':{'preview_source_limitations':{'textures':[texture]}}}]},{'id':'b','note':'unchanged'}]}
        updated,ids,count=rewrite(catalog,old,new,pin,meta);changed=updated['assets'][0]['consolidated_sources'][0]['original_detail']['preview_source_limitations']['textures'][0]
        self.assertEqual(ids,['a']);self.assertEqual(count,1);self.assertEqual(changed['source'],new);self.assertEqual(changed['original_source_path'],old)
        self.assertEqual(changed['source_meta'],old+'.meta');self.assertEqual(changed['archive_member'],'guid/asset');self.assertEqual(texture['source'],old)
        with self.assertRaisesRegex(ValueError,'metadata differs'):rewrite(catalog,old,new,pin,'c'*64)

if __name__=='__main__':unittest.main()
