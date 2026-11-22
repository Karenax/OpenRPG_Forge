import json,tempfile,unittest
from pathlib import Path
import vault_storage as storage
from unity_shared_overlay import assert_no_shared_payload_references


class PreviewOverlayGuardTests(unittest.TestCase):
    def test_refuses_referenced_payload_and_accepts_retarget(self):
        with tempfile.TemporaryDirectory() as tmp:
            vault=Path(tmp);metadata=vault/'metadata';metadata.mkdir()
            overlay={'files':[{'vault_path':'normalized/hivemind/p/previews/old.png'}]}
            raw=json.dumps(overlay).encode();(metadata/'overlay.json').write_bytes(raw)
            registry={'schema':'openrpg.unity-shared-overlay-registry.v1','overlays':[{'manifest':'metadata/overlay.json','sha256':storage.sha(raw)}]}
            (metadata/'unity-shared-overlay-registry.v1.json').write_text(json.dumps(registry),encoding='utf8')
            with self.assertRaisesRegex(ValueError,'references a retiring preview'):
                assert_no_shared_payload_references(vault,['normalized/hivemind/p/previews/old.png'])
            assert_no_shared_payload_references(vault,['normalized/hivemind/p/previews/other.png'])
            (metadata/'overlay.json').write_bytes(b'{}')
            with self.assertRaisesRegex(ValueError,'overlay changed'):
                assert_no_shared_payload_references(vault,['normalized/hivemind/p/previews/other.png'])


if __name__=='__main__':unittest.main()
