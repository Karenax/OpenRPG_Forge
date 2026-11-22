import hashlib,io,json,pathlib,tarfile,tempfile,unittest
from unity_work_archive_registry import load,restore_all
from unity_work_shared_registry import assert_not_retained

def sha(b):return hashlib.sha256(b).hexdigest()

class ArchiveRegistryTests(unittest.TestCase):
    def test_restore_exact_and_protect_metadata(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=pathlib.Path(tmp).resolve();vault=root/'vault';work=root/'work';scratch=root/'scratch'
            for p in (vault/'metadata',work/'hdrp',scratch):p.mkdir(parents=True)
            guid='a'*32;asset=b'unique hdrp';meta=b'guid: '+guid.encode()+b'\n';archive=vault/'original.unitypackage'
            with tarfile.open(archive,'w:gz') as tar:
                for name,body in [('asset',asset),('pathname',b'Assets/HDRP/test.mat')]:
                    info=tarfile.TarInfo(guid+'/'+name);info.size=len(body);tar.addfile(info,io.BytesIO(body))
            (work/'hdrp/test.mat.meta').write_bytes(meta)
            row={'old':'hdrp/test.mat','archive':archive.name,'archive_sha256':sha(archive.read_bytes()),'guid':guid,
                 'archive_member':'asset','sha256':sha(asset),'bytes':len(asset),'source_asset_path':'Assets/HDRP/test.mat','old_meta_sha256':sha(meta)}
            manifest={'schema':'openrpg.unity-work-archive-paths.v1','work_root':str(work),'rows':[row]};m=vault/'metadata/archive.json';m.write_text(json.dumps(manifest),encoding='utf8')
            reg={'schema':'openrpg.unity-work-archive-registry.v1','manifests':[{'manifest':'metadata/archive.json','sha256':sha(m.read_bytes())}]}
            (vault/'metadata/unity-work-archive-paths-registry.v1.json').write_text(json.dumps(reg),encoding='utf8')
            shared={'schema':'openrpg.unity-work-shared-paths-registry.v1','manifests':[]}
            (vault/'metadata/unity-work-shared-paths-registry.v1.json').write_text(json.dumps(shared),encoding='utf8')
            for p in (work/'hdrp/test.mat',work/'hdrp/test.mat.meta'):
                with self.assertRaisesRegex(ValueError,'retained'):assert_not_retained(vault,work,[p])
            self.assertEqual(restore_all(vault,work,scratch,'another-pack')['manifests'],0)
            (work/'hdrp/test.mat.meta').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError,'metadata changed'):restore_all(vault,work,scratch)
            self.assertFalse((work/'hdrp/test.mat').exists())
            (work/'hdrp/test.mat.meta').write_bytes(meta);self.assertEqual(restore_all(vault,work,scratch,'hdrp')['files'],1)
            self.assertEqual((work/'hdrp/test.mat').read_bytes(),asset);self.assertEqual(restore_all(vault,work,scratch)['files'],0)
            (work/'hdrp/test.mat').write_bytes(b'conflict')
            with self.assertRaisesRegex(ValueError,'existing source differs'):restore_all(vault,work,scratch)
            m.write_text('{}',encoding='utf8')
            with self.assertRaisesRegex(ValueError,'manifest SHA differs'):load(vault,work)

if __name__=='__main__':unittest.main()
