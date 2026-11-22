import unittest

from inventory_cross_identity_prefab_counterparts import key


class PrefabPathTests(unittest.TestCase):
    def test_pipeline_path_and_lod_match_but_pack_and_lod_stay_distinct(self):
        a = key('demo.variant-abcd', 'Assets/Foo/URP/Prefab/Wall.prefab', 'demo.foo-lod1')
        b = key('demo', 'Assets/Foo/HDRP(Default)/Prefab/Wall.prefab', 'demo.bar-lod1')
        self.assertEqual(a, b)
        self.assertNotEqual(a, key('demo', 'Assets/Foo/URP/Prefab/Wall.prefab', 'demo.bar-lod2'))
        self.assertNotEqual(a, key('other', 'Assets/Foo/URP/Prefab/Wall.prefab', 'demo.bar-lod1'))
        self.assertIsNone(key('demo', 'Assets/Foo/Prefab/Wall.prefab', 'demo.bar'))


if __name__ == '__main__':
    unittest.main()
