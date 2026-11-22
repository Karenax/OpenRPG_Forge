import unittest
from relink_unity_object_refs import relink


class RelinkUnityReferences(unittest.TestCase):
    old = 'a' * 32
    new = 'b' * 32

    def test_multiline_and_prefab_root(self):
        text = ('ref: {fileID: 111, guid: ' + self.old + ',\n  type: 3}\n'
                'root: {fileID: 100100000, guid: ' + self.old + ', type: 3}\n')
        output, counts = relink(text, self.old, self.new, {'111': '222'})
        self.assertEqual(counts, {'111': 1, '100100000': 1})
        self.assertEqual(output, text.replace('111', '222').replace(self.old, self.new))

    def test_unknown_and_unparsed_references_fail(self):
        with self.assertRaises(ValueError):
            relink('ref: {fileID: 999, guid: ' + self.old + ', type: 3}', self.old, self.new, {'111': '222'})
        with self.assertRaises(ValueError):
            relink('other: ' + self.old, self.old, self.new, {'111': '222'})

    def test_colliding_ids_fail(self):
        with self.assertRaises(ValueError):
            relink('', self.old, self.new, {'111': '222', '333': '222'})
        with self.assertRaises(ValueError):
            relink('', self.old, self.new, {'111': '100100000'})
