import json
import tempfile
import unittest
from pathlib import Path

from register_rural_lod2_overlay import ROOT, register
from test_publish_candidate_variant_view import Importer


class RuralLod2RegistrationTests(unittest.TestCase):
    def test_registers_only_once_and_preserves_files(self):
        with tempfile.TemporaryDirectory() as temp:
            vault=Path(temp).resolve()/'vault'
            root=vault/ROOT
            (root/'models').mkdir(parents=True)
            (root/'cards').mkdir()
            (root/'previews').mkdir()
            for name in ('models/lamp02-lod2.glb','cards/a.json','previews/a.png','previews/b.png','catalog.v1.json'):
                (root/name).write_bytes(name.encode())
            (vault/'.forge-storage').mkdir()
            (vault/'metadata').mkdir()
            (vault/'metadata/unity-shared-overlay-registry.v1.json').write_text(
                json.dumps({'schema':'openrpg.unity-shared-overlay-registry.v1','overlays':[]}),encoding='utf8')
            self.assertEqual(register(vault,Importer)['state'],'dry_run_passed')
            self.assertEqual(register(vault,Importer,True)['state'],'published_no_deletion')
            self.assertTrue((root/'models/lamp02-lod2.glb').is_file())
            with self.assertRaisesRegex(ValueError,'already registered'):
                register(vault,Importer)


if __name__=='__main__':unittest.main()
