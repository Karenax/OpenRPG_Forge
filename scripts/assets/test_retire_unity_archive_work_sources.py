import unittest
from retire_unity_archive_work_sources import allowed_scope

class ArchiveScopeTests(unittest.TestCase):
    def test_urp_exception_only_for_explicit_nested_unity_packages(self):
        self.assertTrue(allowed_scope('f:/work/hdrp/a.mat',{}))
        self.assertTrue(allowed_scope('f:/work/urp/a.unitypackage',{'nested_archive':True}))
        self.assertFalse(allowed_scope('f:/work/urp/a.unitypackage',{}))
        self.assertFalse(allowed_scope('f:/work/urp/a.prefab',{'nested_archive':True}))

if __name__=='__main__':unittest.main()
