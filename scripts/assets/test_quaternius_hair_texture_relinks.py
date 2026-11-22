import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import stage_quaternius_hair_texture_relinks as stage
import verify_quaternius_hair_texture_relinks as verify


class HairTextureRelinkTests(unittest.TestCase):
    def test_only_image_uris_change_and_tampering_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp).resolve();vault=base/'vault';root=vault/stage.ROOT
            (vault/'metadata').mkdir(parents=True)
            registry=b'{"packs":{}}';(vault/'metadata/asset-import-registry.v1.json').write_bytes(registry)
            archive=vault/'originals/quaternius/universal-base-characters-standard/Universal Base Characters[Standard].zip'
            archive.parent.mkdir(parents=True);archive.write_bytes(b'test archive')
            target=root/'Hairstyles/Textures';target.mkdir(parents=True)
            for name in stage.TEXTURES:(target/name).write_bytes(name.encode())
            for folder in stage.FOLDERS:
                directory=root/folder;directory.mkdir(parents=True)
                for name in stage.TEXTURES:(directory/name).write_bytes(name.encode())
                (directory/'mesh.bin').write_bytes(b'1234')
                doc={'asset':{'version':'2.0'},'images':[{'uri':x} for x in stage.TEXTURES],
                     'buffers':[{'uri':'mesh.bin','byteLength':4}],'nodes':[{'name':'keep'}]}
                (directory/'model.gltf').write_text(json.dumps(doc),encoding='utf8')
            out=base/'stage'
            with patch.object(stage,'ARCHIVE_SHA',hashlib.sha256(b'test archive').hexdigest()):
                result=stage.prepare(vault,out)
            audit={'registry_sha256':hashlib.sha256(registry).hexdigest(),'unresolved_catalogs':[],
                   'archives':[{'path':x['path'],'references':0} for x in result['documents']]}
            audit_path=base/'audit.json';audit_path.write_text(json.dumps(audit),encoding='utf8')
            proof=verify.verify(vault,out,audit_path)
            self.assertEqual((proof['documents'],proof['textures'],proof['uri_relinks']),(2,4,4))
            first=out/result['documents'][0]['stage_file'];data=json.loads(first.read_bytes());data['nodes'][0]['name']='changed'
            first.write_text(json.dumps(data),encoding='utf8')
            with self.assertRaisesRegex(ValueError,'glTF changed'):
                verify.verify(vault,out,audit_path)


if __name__=='__main__':unittest.main()
