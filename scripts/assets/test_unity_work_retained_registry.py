import hashlib,json,tempfile,unittest
from pathlib import Path
from unity_work_retained_registry import load
from unity_work_shared_registry import assert_not_retained

class RetainedRegistryTests(unittest.TestCase):
    def test_retained_asset_and_metadata_cannot_be_retired(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp).resolve();vault=root/'vault';work=root/'work';(vault/'metadata').mkdir(parents=True);(work/'urp').mkdir(parents=True)
            data=b'asset';meta=b'metadata';(work/'urp/a.mat').write_bytes(data);(work/'urp/a.mat.meta').write_bytes(meta)
            manifest={'schema':'openrpg.unity-work-retained-paths.v1','work_root':str(work),'files':[{'path':'urp/a.mat','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)},{'path':'urp/a.mat.meta','sha256':hashlib.sha256(meta).hexdigest(),'bytes':len(meta)}]}
            p=vault/'metadata/retained.json';p.write_text(json.dumps(manifest),encoding='utf8')
            registry={'schema':'openrpg.unity-work-retained-registry.v1','manifests':[{'manifest':'metadata/retained.json','sha256':hashlib.sha256(p.read_bytes()).hexdigest()}]}
            (vault/'metadata/unity-work-retained-paths-registry.v1.json').write_text(json.dumps(registry),encoding='utf8')
            (vault/'metadata/unity-work-shared-paths-registry.v1.json').write_text(json.dumps({'schema':'openrpg.unity-work-shared-paths-registry.v1','manifests':[]}),encoding='utf8')
            self.assertEqual(len(load(vault,work)[2]),1)
            for candidate in (work/'urp/a.mat',work/'urp/a.mat.meta'):
                with self.assertRaisesRegex(ValueError,'retained'):assert_not_retained(vault,work,[candidate])
            p.write_text('{}',encoding='utf8')
            with self.assertRaisesRegex(ValueError,'SHA differs'):load(vault,work)

if __name__=='__main__':unittest.main()
