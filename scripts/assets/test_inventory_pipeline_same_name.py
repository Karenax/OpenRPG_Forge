import tempfile,unittest
from pathlib import Path
from inventory_pipeline_same_name import inventory


class InventoryTests(unittest.TestCase):
    def test_extension_and_size_filters_preserve_exact_matches(self):
        with tempfile.TemporaryDirectory() as temp:
            vault=Path(temp).resolve()/'vault';a=vault/'one';b=vault/'two';a.mkdir(parents=True);b.mkdir()
            for d in (a,b):
                (d/'asset.fbx').write_bytes(b'12345')
                (d/'big.fbx').write_bytes(b'abcdefghijk')
                (d/'asset.json').write_bytes(b'12345')
            (a/'other.png').write_bytes(b'12345');(b/'other.png').write_bytes(b'54321')
            result=inventory(vault,vault,1,True,{'.fbx','.png'},10)
            self.assertEqual([g['name'] for g in result['groups']],['asset.fbx'])
            self.assertEqual(result['extensions'],['.fbx','.png'])
            self.assertEqual(result['max_size'],10)
            unfiltered=inventory(vault,vault,1,True)
            self.assertEqual({g['name'] for g in unfiltered['groups']},{'asset.fbx','big.fbx','asset.json'})


if __name__=='__main__':unittest.main()
