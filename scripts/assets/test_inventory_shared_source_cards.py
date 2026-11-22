import unittest

from inventory_shared_source_cards import inventory


class SourceCardsTest(unittest.TestCase):
    def test_same_mesh_does_not_claim_same_prefab(self):
        a = {'id': 'a-lod1', 'source_sha256': 'a', 'source_meta_sha256': 'b',
             'license': 'x', 'source_prefab_sha256': 'one', 'source_materials': ['red']}
        b = dict(a, id='b-lod1', source_prefab_sha256='two', source_materials=['blue'])
        c = dict(a, id='c-lod2')
        result = inventory([a, b, c])
        self.assertEqual(len(result), 1)
        self.assertFalse(result[0]['same_prefab_sha256'])
        self.assertFalse(result[0]['same_material_declarations'])

    def test_missing_source_or_different_rights_cannot_match(self):
        self.assertEqual(inventory([{'id': 'a'}, {'id': 'b'}]), [])
        a = {'id': 'a', 'source_sha256': 's', 'source_meta_sha256': 'm', 'license': 'a'}
        self.assertEqual(inventory([a, dict(a, id='b', license='b')]), [])


if __name__ == '__main__':
    unittest.main()
