import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from retire_unity_work_texture_batch import validate_scope
from unity_work_shared_paths import WorkSourceOverlay


class ScopeTests(unittest.TestCase):
    def test_scope_preserves_both_different_metadata_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp).resolve();old=root/'source/HDRP/a.png';kept=root/'source/URP/a.png';pin=hashlib.sha256(b'a').hexdigest()
            doc={'schema':'openrpg.unity-work-shared-paths.v1','work_root':str(root),'extension':'.png','preserve_metadata':True,
                 'files':[{'old':'source/HDRP/a.png','retained':'source/URP/a.png','sha256':pin,'bytes':1}],
                 'assets':[{'old':str(old),'retained':str(kept),'guid':'a'*32,'retained_guid':'b'*32,'old_meta_sha256':'c'*64,'retained_meta_sha256':'d'*64}],
                 'protected_metadata':[{'path':'source/HDRP/a.png.meta','sha256':'c'*64},{'path':'source/URP/a.png.meta','sha256':'d'*64}]}
            manifest=root/'manifest.json';manifest.write_text(json.dumps(doc),encoding='utf8')
            overlay=WorkSourceOverlay(root,manifest,hashlib.sha256(manifest.read_bytes()).hexdigest());validate_scope(overlay,doc)
            doc['assets'][0]['old_meta_sha256']='e'*64
            with self.assertRaisesRegex(ValueError,'protected metadata scope differs'):validate_scope(overlay,doc)

    def test_additional_texture_formats_restore_exact_bytes(self):
        for extension in ('.exr', '.tga', '.hdr', '.prefab', '.mat', '.asset', '.terrainlayer', '.shadersubgraph', '.shadergraph', '.controller', '.anim', '.cs', '.lighting', '.vfx'):
            with self.subTest(extension=extension), tempfile.TemporaryDirectory() as tmp:
                root=Path(tmp).resolve(); old=root/('source/HDRP/a'+extension); kept=root/('source/URP/a'+extension)
                kept.parent.mkdir(parents=True); old.parent.mkdir(parents=True); payload=b'format-independent bytes'; kept.write_bytes(payload)
                Path(str(kept)+'.meta').write_bytes(b'guid: '+b'a'*32+b'\n')
                files=[]
                for suffix in ('','.meta'):
                    contents=Path(str(kept)+suffix).read_bytes()
                    files.append({'old':Path(str(old)+suffix).relative_to(root).as_posix(),
                                  'retained':Path(str(kept)+suffix).relative_to(root).as_posix(),
                                  'sha256':hashlib.sha256(contents).hexdigest(),'bytes':len(contents)})
                doc={'schema':'openrpg.unity-work-shared-paths.v1','work_root':str(root),'extension':extension,
                     'assets':[{'old':str(old),'retained':str(kept),'guid':'a'*32}],'files':files}
                manifest=root/'manifest.json';manifest.write_text(json.dumps(doc),encoding='utf8')
                overlay=WorkSourceOverlay(root,manifest,hashlib.sha256(manifest.read_bytes()).hexdigest())
                validate_scope(overlay,doc);overlay.restore_all()
                self.assertEqual(old.read_bytes(),payload)
                self.assertEqual(Path(str(old)+'.meta').read_bytes(),Path(str(kept)+'.meta').read_bytes())

    def test_only_paired_hdrp_to_urp_textures_are_accepted(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            old = root / 'source/HDRP/texture.png'
            kept = root / 'source/URP/texture.png'
            pin = hashlib.sha256(b'a').hexdigest()
            doc = {'schema': 'openrpg.unity-work-shared-paths.v1', 'work_root': str(root),
                   'assets': [{'old': str(old), 'retained': str(kept), 'guid': 'a' * 32}],
                   'files': [{'old': 'source/HDRP/texture.png' + suffix,
                              'retained': 'source/URP/texture.png' + suffix,
                              'sha256': pin, 'bytes': 1} for suffix in ('', '.meta')]}
            manifest = root / 'manifest.json'
            manifest.write_text(json.dumps(doc), encoding='utf8')
            overlay = WorkSourceOverlay(root, manifest, hashlib.sha256(manifest.read_bytes()).hexdigest())
            validate_scope(overlay, doc)
            doc['assets'][0]['guid'] = 'bad'
            with self.assertRaisesRegex(ValueError, 'GUID'):
                validate_scope(overlay, doc)
            doc['assets'][0]['guid'] = 'a' * 32
            doc['assets'][0]['retained'] = str(root / 'source/URP/other.png')
            with self.assertRaisesRegex(ValueError, 'mapping'):
                validate_scope(overlay, doc)

    def test_fbx_requires_an_explicit_matching_extension(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            old, kept = root / 'source/HDRP/a.fbx', root / 'source/URP/a.fbx'
            pin = hashlib.sha256(b'a').hexdigest()
            doc = {'schema': 'openrpg.unity-work-shared-paths.v1', 'work_root': str(root), 'extension': '.fbx',
                   'assets': [{'old': str(old), 'retained': str(kept), 'guid': 'a' * 32}],
                   'files': [{'old': 'source/HDRP/a.fbx' + suffix, 'retained': 'source/URP/a.fbx' + suffix,
                              'sha256': pin, 'bytes': 1} for suffix in ('', '.meta')]}
            manifest = root / 'manifest.json'
            manifest.write_text(json.dumps(doc), encoding='utf8')
            overlay = WorkSourceOverlay(root, manifest, hashlib.sha256(manifest.read_bytes()).hexdigest())
            validate_scope(overlay, doc)
            doc['extension'] = '.png'
            with self.assertRaisesRegex(ValueError, 'extension'):
                validate_scope(overlay, doc)


if __name__ == '__main__':
    unittest.main()
