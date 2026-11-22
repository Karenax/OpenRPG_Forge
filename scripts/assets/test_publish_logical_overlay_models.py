import contextlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import vault_storage as storage
from publish_logical_overlay_models import publish


class Importer:
    def shared_import_lock(self, vault):return contextlib.nullcontext()
    def canonical_json(self, doc):return (json.dumps(doc,sort_keys=True)+'\n').encode()
    def atomic_write(self, path, data):path.write_bytes(data)


class LogicalOverlayPublicationTests(unittest.TestCase):
    @patch('publish_logical_overlay_models.exclusive_storage_lock',return_value=contextlib.nullcontext())
    def test_publishes_only_flags_after_raw_model_and_registry_checks(self, _):
        with tempfile.TemporaryDirectory() as temp:
            base=Path(temp).resolve();vault=base/'vault';root=vault/'normalized/hivemind/villa-forge-static-orm-srgb-v2'
            (root/'models').mkdir(parents=True);(vault/'metadata/unity-shared-overlays').mkdir(parents=True)
            model=root/'models/a.glb';data=b'glTF test model';model.write_bytes(data)
            asset=vault/'metadata/asset-import-registry.v1.json';asset.write_bytes(b'{}')
            rel=model.relative_to(vault).as_posix();pin=storage.sha(data)
            original={'schema':'openrpg.unity-shared-overlay.v1','source_root':root.relative_to(vault).as_posix(),
                      'files':[{'logical':'models/a.glb','vault_path':rel,'sha256':pin,'bytes':len(data)}],
                      'directories':['models'],'shared_files':0,'logical_bytes':len(data)}
            overlay=vault/'metadata/unity-shared-overlays/original.json';overlay.write_text(json.dumps(original))
            registry=vault/'metadata/unity-shared-overlay-registry.v1.json'
            reg={'schema':'openrpg.unity-shared-overlay-registry.v1','overlays':[{'source_root':original['source_root'],
                 'manifest':overlay.relative_to(vault).as_posix(),'sha256':storage.sha(overlay.read_bytes())}]}
            registry.write_text(json.dumps(reg));before=registry.read_bytes()
            plan=base/'plan.json';plan.write_text(json.dumps({'policy':{'family':'villa-forge','registry_sha256':storage.sha(b'{}')},
                 'files':[{'path':str(model),'sha256':pin,'bytes':len(data)}]}))
            self.assertEqual(publish(vault,plan,Importer())['models'],1)
            self.assertEqual(registry.read_bytes(),before)
            result=publish(vault,plan,Importer(),True);self.assertEqual(result['state'],'published')
            record=json.loads(registry.read_bytes())['overlays'][0]
            current=json.loads((vault/record['manifest']).read_bytes())
            self.assertEqual(current['files'][0],dict(original['files'][0],logical_shared_model=True))
            self.assertEqual(model.read_bytes(),data)
            with self.assertRaisesRegex(ValueError,'overlay row'):
                publish(vault,plan,Importer())


if __name__=='__main__':unittest.main()
