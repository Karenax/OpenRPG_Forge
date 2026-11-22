import tempfile
import unittest
from pathlib import Path

from inventory_large_crossname_duplicates import inventory


class CrossNameInventoryTests(unittest.TestCase):
    def test_small_extension_filter_and_different_names(self):
        with tempfile.TemporaryDirectory() as tmp:
            vault=Path(tmp);root=vault/'normalized';root.mkdir()
            (root/'a.glb').write_bytes(b'abcdef')
            (root/'b.glb').write_bytes(b'abcdef')
            (root/'c.png').write_bytes(b'abcdef')
            (root/'d.glb').write_bytes(b'xyz')
            result=inventory(vault,root,min_size=1,max_size=10,extensions=['.glb'])
            self.assertEqual(len(result['groups']),1)
            self.assertEqual(set(result['groups'][0]['paths']),{'normalized/a.glb','normalized/b.glb'})
            self.assertEqual(result['extensions'],['.glb'])
            self.assertEqual(inventory(vault,root,min_size=7,extensions=['.glb'])['groups'],[])
            with self.assertRaises(ValueError):inventory(vault,root,min_size=10,max_size=9)


if __name__=='__main__':unittest.main()
