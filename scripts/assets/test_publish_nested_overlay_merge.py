import contextlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import vault_storage as storage
from publish_nested_overlay_merge import run


class Importer:
    def shared_import_lock(self, vault):return contextlib.nullcontext()
    def canonical_json(self, doc):return (json.dumps(doc,sort_keys=True)+'\n').encode()
    def atomic_write(self, path, data):path.write_bytes(data)


class VikingMergeTests(unittest.TestCase):
    @patch('publish_nested_overlay_merge.exclusive_storage_lock',return_value=contextlib.nullcontext())
    def test_merges_child_and_preserves_every_model_and_preview(self, _):
        with tempfile.TemporaryDirectory() as temp:
            work=Path(temp).resolve();vault=work/'vault';root='candidates/hivemind/viking-hdrp-supplement44-assemblies-v1'
            package=vault/root;(package/'sources').mkdir(parents=True);(package/'previews').mkdir()
            metadata=vault/'metadata/unity-shared-overlays';metadata.mkdir(parents=True)
            preview=b'preview';(package/'previews/a.png').write_bytes(preview)
            child={'schema':'openrpg.unity-shared-overlay.v1','source_root':root+'/previews','directories':[],
                   'files':[{'logical':'a.png','vault_path':root+'/previews/a.png','sha256':storage.sha(preview),'bytes':len(preview)}]}
            childpath=metadata/'child.json';childpath.write_text(json.dumps(child));entry={'source_root':child['source_root'],
                'manifest':childpath.relative_to(vault).as_posix(),'sha256':storage.sha(childpath.read_bytes())}
            registry=vault/'metadata/unity-shared-overlay-registry.v1.json';registry.write_text(json.dumps({'schema':'openrpg.unity-shared-overlay-registry.v1','overlays':[entry]}))
            rows=[];overlay=[]
            for i in range(43):
                data=('prefab-'+str(i)).encode();old=root+f'/sources/{i}.prefab';keep=f'originals/unity-purchased/hivemind/source-support-remaining-v1/files/aa/{i}.prefab'
                for rel in (old,keep):
                    path=vault/rel;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data)
                rows.append({'old':old,'retained':keep,'sha256':storage.sha(data),'bytes':len(data)})
                overlay.append({'logical':f'sources/{i}.prefab','vault_path':keep,'sha256':storage.sha(data),'bytes':len(data)})
            overlay.append({'logical':'previews/a.png','vault_path':root+'/previews/a.png','sha256':storage.sha(preview),'bytes':len(preview)})
            doc={'schema':'openrpg.unity-shared-overlay.v1','source_root':root,'directories':['sources','previews'],
                 'files':overlay,'shared_files':43,'logical_bytes':sum(x['bytes'] for x in overlay)}
            stage=work/'merged.json';stage.write_text(json.dumps(doc));plan=work/'plan.json'
            plan.write_text(json.dumps({'state':'prepared_only','registry_sha256':storage.sha(registry.read_bytes()),'child_overlays':[entry],'rows':rows}))
            (work/'merged-export-proof.json').write_text(json.dumps({'state':'candidate_materialized','manifest_sha256':storage.sha(stage.read_bytes()),'old_paths_locked':43}))
            self.assertEqual(run(vault,stage,plan,Importer(),False,True)['files'],44)
            self.assertEqual(run(vault,stage,plan,Importer(),True,True)['state'],'published')
            self.assertEqual(json.loads(registry.read_bytes())['overlays'][0]['source_root'],root)
            self.assertEqual((package/'previews/a.png').read_bytes(),preview)


if __name__=='__main__':unittest.main()
