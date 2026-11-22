import unittest
from compare_unity_local_ids import compare, local_id_mapping


class CompareLocalIds(unittest.TestCase):
    def test_local_ids_only(self):
        a = '--- !u!1 &101\n  component: {fileID: 102}\n--- !u!4 &102\n  owner: {fileID: 101}\n'
        b = '--- !u!1 &201\n  component: {fileID: 202}\n--- !u!4 &202\n  owner: {fileID: 201}\n'
        self.assertTrue(compare(a, b))
        self.assertEqual(local_id_mapping(a, b), {'101': '201', '102': '202'})
        self.assertFalse(compare(a, b.replace('{fileID: 201}', '{fileID: 202}')))
        self.assertFalse(compare(a, b.replace('!u!4', '!u!198')))

    def test_external_references_are_not_rewritten(self):
        a = '--- !u!1 &101\n  asset: {fileID: 101, guid: abc, type: 3}\n'
        b = '--- !u!1 &201\n  asset: {fileID: 201, guid: abc, type: 3}\n'
        self.assertFalse(compare(a, b))

    def test_duplicate_anchor_refused(self):
        a = '--- !u!1 &101\n--- !u!4 &101\n'
        with self.assertRaises(ValueError):
            compare(a, a)
