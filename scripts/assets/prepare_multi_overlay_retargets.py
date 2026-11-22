"""Prepare and reconstruct a bounded multi-package shared-payload transition."""
import argparse
import contextlib
import json
from pathlib import Path
import subprocess
import sys

import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from materialize_candidate_overlay import export, cleanup_export
from unity_shared_overlay import file_pin


def prepare(vault,work,leads_path,owner,stage,importer,importer_sha,haunted_prefabs=False,haunted_roof_prefab=False,rural_toplight_material=False):
    vault,work=vault.resolve(strict=True),work.resolve(strict=True)
    if (not owner.startswith('candidates/hivemind/') or len(Path(owner).parts)!=3 or
            stage.parent.resolve(strict=True)!=work or stage.exists() or
            storage.sha(importer.read_bytes())!=importer_sha):raise ValueError('invalid preparation inputs')
    pointer=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json')
    registry_raw=pointer.read_bytes();registry=json.loads(registry_raw)
    leads_raw=leads_path.read_bytes()
    source_pair = (owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Textures/T_House_BC_02.png',
                   owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Textures/T_House_BC.png')
    haunted_scope = (haunted_prefabs and owner=='candidates/hivemind/haunted-village-beech-small-b02-reserved-v1')
    roof_scope = (haunted_roof_prefab and owner=='candidates/hivemind/haunted-village-roof-b01-reserved-v1')
    rural_scope = (rural_toplight_material and owner=='candidates/hivemind/rural-town-hdrp-toplight-assembly-v1')
    rows=[x for x in json.loads(leads_raw)['rows'] if (x['old'].startswith(owner+'/dependencies/') or
          (haunted_scope and x['old'].startswith(owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Prefabs/') and
           x['old'].endswith('/SM_EuropeanBeech_XS_02.prefab') and
           x['retained'].startswith('originals/hv427-v1/Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Prefabs/')) or
          (roof_scope and x['old']==owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Prefabs/SM_Roof_Cut_Mirror.prefab' and
           x['retained']=='originals/hv427-v1/Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Prefabs/SM_Roof_Cut_Mirror.prefab') or
          (rural_scope and x['old']==owner+'/sources/material-1.mat' and
           x['retained']=='originals/unity-purchased/hivemind/source-support-v1/modular-rural-town-material-dependencies-v1/URP/Assets/HIVEMIND/RuralTown/URP/Art/Materials/Instances/M_TopLight.mat') or
          (owner=='candidates/hivemind/haunted-village-roof-b01-reserved-v1' and (x['old'],x['retained'])==source_pair))
          and (vault/x['old']).is_file() and (vault/x['retained']).is_file()]
    if not 1<=len(rows)<=16:raise ValueError('invalid number of candidate rows')
    lookup={r['old'].casefold():r for r in rows}
    if len(lookup)!=len(rows) or set(lookup)&{r['retained'].casefold() for r in rows}:raise ValueError('unsafe mappings')
    records=[];documents=[]
    for entry in registry['overlays']:
        raw=storage.confined(vault,vault/entry['manifest']).read_bytes()
        if storage.sha(raw)!=entry['sha256']:raise ValueError('registered overlay changed')
        doc=json.loads(raw);updates=[]
        for item in doc['files']:
            row=lookup.get(item['vault_path'].casefold())
            if row is None and entry['source_root']==owner:
                candidate=lookup.get((owner+'/'+item['logical']).casefold())
                if candidate is not None and item['vault_path'].casefold()==candidate['retained'].casefold():
                    if (item['sha256'],item['bytes'])!=(candidate['sha256'],candidate['bytes']):raise ValueError('overlay pin differs')
                    updates.append(item['logical'])
                    continue
            if row is None:continue
            if (item['sha256'],item['bytes'])!=(row['sha256'],row['bytes']):raise ValueError('overlay pin differs')
            original=(entry['source_root']+'/'+item['logical']).casefold()
            was_shared=item['vault_path'].casefold()!=original
            item['vault_path']=row['retained'];doc['shared_files']+=0 if was_shared else 1;updates.append(item['logical'])
        if updates:records.append({'package':entry['source_root'],'old_manifest':entry['manifest'],
            'old_sha256':entry['sha256'],'new_stage':'overlay-'+str(len(records))+'.json','changed_logicals':updates});documents.append(doc)
    if not 2<=len(records)<=10 or owner not in {r['package'] for r in records} or any(len(r['changed_logicals'])!=len(rows) for r in records):
        raise ValueError('candidate files do not share identical bounded consumer set')
    for row in rows:
        for key in ('old','retained'):
            if file_pin(storage.confined(vault,vault/row[key]))!=(row['sha256'],row['bytes']):raise ValueError('payload changed')
    if pointer.read_bytes()!=registry_raw or leads_path.read_bytes()!=leads_raw:raise ValueError('inputs changed')
    stage.mkdir()
    for record,doc in zip(records,documents):
        raw=(json.dumps(doc,ensure_ascii=False,indent=2)+'\n').encode('utf8');(stage/record['new_stage']).write_bytes(raw);record['new_sha256']=storage.sha(raw)
    plan={'state':'prepared_only','overlay_registry_sha256':storage.sha(registry_raw),'rows':rows,'overlays':records}
    (stage/'plan.json').write_text(json.dumps(plan,indent=2,ensure_ascii=False)+'\n',encoding='utf8')
    results=[]
    for i,record in enumerate(records):
        manifest=stage/record['new_stage'];dest=work/(stage.name+'-export-'+str(i));receipt=stage/('export-proof-'+str(i)+'.json');import_stage=work/(stage.name+'-import-'+str(i))
        with contextlib.ExitStack() as stack:
            for row in rows:
                handle=stack.enter_context(ExclusiveSource(vault/row['old']))
                if handle.sha256()!=row['sha256']:raise ValueError('original changed')
            result=export(vault,manifest,dest,work);result['old_paths_locked']=len(rows)
            receipt.write_text(json.dumps(result,indent=2)+'\n',encoding='utf8')
            mode='index' if record['package'].split('/')[-1].startswith('military-') else 'promote'
            validation='validation.index.v1.json' if mode=='index' else 'validation.khronos.json'
            if result['catalog']=='catalog.v1.json':
                sys.path.insert(0,str(importer.parent))
                from glb_inspect import inspect
                if not result['models']:raise ValueError('legacy catalog contains no models')
                for model in result['models']:
                    if inspect(dest/model['logical'])['sha256']!=model['sha256']:raise ValueError('legacy model differs')
                parsed={'profiles':0,'full_import':False}; method='legacy_catalog_glb_inspection'
            else:
                cmd=[sys.executable,'-X','utf8','-B',str(importer),'--vault',str(work),'prepare',
                     '--catalog',str(dest/('catalog.'+mode+'.v1.json')),'--annotations',str(dest/('annotations.'+mode+'.v1.json')),
                     '--validation-report',str(dest/validation),'--output',str(import_stage)]
                proc=subprocess.run(cmd,capture_output=True,text=True,encoding='utf8')
                if proc.returncode:raise ValueError('importer failed: '+record['package']+' '+proc.stdout[-1000:]+' '+proc.stderr[-1000:])
                parsed=json.loads(proc.stdout);method='import_prepare'
                if {x.name for x in import_stage.iterdir()}!={'details.v1.json','profiles.v1.json','plan.json'}:raise ValueError('unexpected stage')
                for path in import_stage.iterdir():path.unlink()
                import_stage.rmdir()
            clean=cleanup_export(manifest,receipt,dest,work)
            results.append({'package':record['package'],'old_locked':len(rows),'files':result['files'],
                'models':len(result['models']),'profiles':parsed['profiles'],'full_import':parsed['full_import'],'validation':method,'cleaned':clean['files']})
            print(json.dumps(results[-1]),flush=True)
    if pointer.read_bytes()!=registry_raw or leads_path.read_bytes()!=leads_raw:raise ValueError('inputs changed')
    proof={'state':'passed','packages':results};(stage/'reconstruction-proof.json').write_text(json.dumps(proof,indent=2)+'\n',encoding='utf8')
    return {'state':'prepared_and_reconstructed','packages':len(records),'files':len(rows),'bytes':sum(x['bytes'] for x in rows)}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True)
    p.add_argument('--work',type=Path,required=True);p.add_argument('--leads',type=Path,required=True)
    p.add_argument('--owner',required=True);p.add_argument('--stage',type=Path,required=True)
    p.add_argument('--importer',type=Path,required=True);p.add_argument('--importer-sha256',required=True)
    p.add_argument('--haunted-prefabs',action='store_true')
    p.add_argument('--haunted-roof-prefab',action='store_true')
    p.add_argument('--rural-toplight-material',action='store_true')
    a=p.parse_args();print(json.dumps(prepare(a.vault,a.work,a.leads,a.owner,a.stage,a.importer,a.importer_sha256,a.haunted_prefabs,a.haunted_roof_prefab,a.rural_toplight_material)))
