"""Atomically retarget all existing secondary aliases; never remove payloads."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import uuid

import vault_storage as storage
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from unity_shared_overlay import configured_resolver


def allowed_cyber_prefabs(owner, rows):
    return (owner == 'normalized/hivemind/cyberpunk-city-hdrp-s-basictextured-exact11-v1' and len(rows) == 3 and
        all(x['old'].startswith(owner+'/source/Assets/HIVEMIND/CyberpunkCity/HDRP(Default)/Art/Prefabs/') and
            x['old'].endswith('.prefab') and x['retained'].startswith('originals/unity-purchased/hivemind/') and
            x['retained'].endswith('.prefab') and '..' not in Path(x['old']).parts and
            '..' not in Path(x['retained']).parts for x in rows))


def allowed_haunted_prefabs(owner, rows):
    return (owner=='candidates/hivemind/haunted-village-beech-small-b02-reserved-v1' and
        len(rows)==2 and all(x['old'].startswith(owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Prefabs/') and
        x['old'].endswith('/SM_EuropeanBeech_XS_02.prefab') and
        x['retained'].startswith('originals/hv427-v1/Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Prefabs/') and
        x['retained'].endswith('/SM_EuropeanBeech_XS_02.prefab') and '..' not in Path(x['old']).parts and
        '..' not in Path(x['retained']).parts for x in rows))


def allowed_haunted_roof_prefab(owner, rows):
    return (owner=='candidates/hivemind/haunted-village-roof-b01-reserved-v1' and len(rows)==1 and
        rows[0]['old']==owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Prefabs/SM_Roof_Cut_Mirror.prefab' and
        rows[0]['retained']=='originals/hv427-v1/Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Prefabs/SM_Roof_Cut_Mirror.prefab')


def allowed_rural_toplight_material(owner, rows):
    return (owner=='candidates/hivemind/rural-town-hdrp-toplight-assembly-v1' and len(rows)==1 and
        rows[0]['old']==owner+'/sources/material-1.mat' and
        rows[0]['retained']=='originals/unity-purchased/hivemind/source-support-v1/modular-rural-town-material-dependencies-v1/URP/Assets/HIVEMIND/RuralTown/URP/Art/Materials/Instances/M_TopLight.mat')


def allowed_rural_lamp02_material(owner, rows):
    return (owner=='candidates/hivemind/rural-town-hdrp-lamp02-assembly-v1' and len(rows)==1 and
        rows[0]['old']==owner+'/sources/material-0.mat' and
        rows[0]['retained']=='originals/unity-purchased/hivemind/source-support-v1/modular-rural-town-material-dependencies-v1/URP/Assets/HIVEMIND/RuralTown/URP/Art/Materials/Instances/M_Lamp_02.mat')


def publish(vault, stage, importer, apply, cyber_prefabs=False, haunted_prefabs=False, haunted_roof_prefab=False, rural_toplight_material=False, rural_lamp02_material=False):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    plan_raw=(stage/'plan.json').read_bytes();plan=json.loads(plan_raw)
    proof_raw=(stage/'reconstruction-proof.json').read_bytes();proof=json.loads(proof_raw)
    rows=plan.get('rows',[]);overlays=plan.get('overlays',[])
    if (plan.get('state')!='prepared_only' or not 1<=len(rows)<=16 or not 2<=len(overlays)<=10 or
            proof.get('state')!='passed' or {x['package'] for x in proof.get('packages',[])}!={x['package'] for x in overlays} or
            any(x['old_locked']!=len(rows) or x['full_import'] is not False for x in proof['packages'])):
        raise ValueError('incomplete reconstruction proof')
    roots={'/'.join(x['old'].split('/')[:3]) for x in rows}
    if len(roots)!=1:raise ValueError('originals must share one package')
    owner=next(iter(roots));lookup={x['old'].casefold():x for x in rows}
    cyber_scope = cyber_prefabs and allowed_cyber_prefabs(owner, rows)
    haunted_scope = haunted_prefabs and allowed_haunted_prefabs(owner, rows)
    roof_scope = haunted_roof_prefab and allowed_haunted_roof_prefab(owner, rows)
    rural_scope = rural_toplight_material and allowed_rural_toplight_material(owner, rows)
    lamp_scope = rural_lamp02_material and allowed_rural_lamp02_material(owner, rows)
    if ((not cyber_scope and not owner.startswith('candidates/hivemind/')) or len(lookup)!=len(rows) or
            set(lookup)&{x['retained'].casefold() for x in rows} or
            any(not (cyber_scope or haunted_scope or roof_scope or rural_scope or lamp_scope or x['old'].startswith(owner+'/dependencies/') or
                     (owner=='candidates/hivemind/haunted-village-roof-b01-reserved-v1' and
                      x['old']==owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Textures/T_House_BC_02.png' and
                      x['retained']==owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Textures/T_House_BC.png')) or
                (not cyber_scope and not haunted_scope and not roof_scope and not rural_scope and not lamp_scope and not x['retained'].startswith('candidates/hivemind/')) or
                '..' in Path(x['old']).parts or '..' in Path(x['retained']).parts for x in rows)):
        raise ValueError('unsafe mappings')
    owner_root=plan.get('owner_root',owner)
    if owner_root not in (owner,owner+'/dependencies') and not (lamp_scope and owner_root==owner+'/sources'):
        raise ValueError('invalid owner overlay root')
    secondary=[x for x in overlays if x['package']!=owner_root]
    if len(secondary)!=len(overlays)-1 or not secondary:raise ValueError('owner overlay missing')
    registry=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        before=registry.read_bytes();doc=json.loads(before)
        if storage.sha(before)!=plan['overlay_registry_sha256']:raise ValueError('registry changed')
        updates=[]
        for record in secondary:
            indices=[i for i,x in enumerate(doc['overlays']) if x['source_root']==record['package']]
            if len(indices)!=1:raise ValueError('registered package not unique')
            index=indices[0];current=doc['overlays'][index]
            if (current['manifest'],current['sha256'])!=(record['old_manifest'],record['old_sha256']):raise ValueError('old manifest changed')
            original_raw=storage.confined(vault,vault/current['manifest']).read_bytes()
            if storage.sha(original_raw)!=current['sha256']:raise ValueError('old manifest SHA changed')
            if Path(record['new_stage']).name!=record['new_stage']:raise ValueError('unsafe staged manifest')
            new_raw=(stage/record['new_stage']).read_bytes()
            if storage.sha(new_raw)!=record['new_sha256']:raise ValueError('staged manifest changed')
            old=json.loads(original_raw);new=json.loads(new_raw)
            if {k:v for k,v in old.items() if k!='files'}!={k:v for k,v in new.items() if k!='files'} or len(old['files'])!=len(new['files']):
                raise ValueError('overlay metadata or count changed')
            changed=[]
            for a,b in zip(old['files'],new['files']):
                if {k:v for k,v in a.items() if k!='vault_path'}!={k:v for k,v in b.items() if k!='vault_path'}:
                    raise ValueError('entry changed beyond path')
                if a['vault_path']!=b['vault_path']:
                    row=lookup.get(a['vault_path'].casefold())
                    if row is None or b['vault_path']!=row['retained'] or (a['sha256'],a['bytes'])!=(row['sha256'],row['bytes']):
                        raise ValueError('unplanned alias change')
                    changed.append(a['vault_path'].casefold())
            if set(changed)!=set(lookup) or len(changed)!=len(rows):raise ValueError('alias coverage differs')
            updates.append((index,record,new_raw))
        for row in rows:
            for key in ('old','retained'):
                path=storage.confined(vault,vault/row[key]);f=stack.enter_context(storage.locked_source(path,share_delete=False))
                if os.fstat(f.fileno()).st_size!=row['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:
                    raise ValueError('payload changed')
        if registry.read_bytes()!=before or (stage/'plan.json').read_bytes()!=plan_raw or (stage/'reconstruction-proof.json').read_bytes()!=proof_raw:
            raise ValueError('publication inputs changed')
        if not apply:return {'state':'dry_run_passed','packages':len(updates),'aliases':len(rows)*len(updates),'files_removed':0}
        out=ensure_vault_directory(vault,['metadata','unity-shared-overlays']);updated=dict(doc,overlays=list(doc['overlays']))
        for index,record,new_raw in updates:
            dest=out/(record['new_sha256']+'.json')
            if dest.exists() and dest.read_bytes()!=new_raw:raise ValueError('manifest collision')
            if not dest.exists():
                with dest.open('xb') as f:f.write(new_raw);f.flush();os.fsync(f.fileno())
            updated['overlays'][index]={'source_root':record['package'],'manifest':dest.relative_to(vault).as_posix(),'sha256':record['new_sha256']}
        new_registry=importer.canonical_json(updated);txid=uuid.uuid4().hex
        txdir=ensure_vault_directory(vault,['metadata','unity-shared-overlay-transactions']);tx=txdir/(txid+'.json')
        importer.atomic_write(tx,importer.canonical_json({'state':'prepared','prior_registry':doc,'prior_sha256':storage.sha(before),
            'new_registry_sha256':storage.sha(new_registry),'files_removed':0}))
        if registry.read_bytes()!=before:raise ValueError('registry changed')
        importer.atomic_write(registry,new_registry)
        for _,record,_ in updates:
            resolver=configured_resolver(vault,vault/record['package'])
            if resolver is None or storage.sha(resolver.manifest_raw)!=record['new_sha256']:raise ValueError('published alias readback failed')
        if registry.read_bytes()!=new_registry:raise ValueError('registry readback failed')
        return {'state':'published','transaction':txid,'packages':len(updates),'aliases':len(rows)*len(updates),'files_removed':0}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True)
    p.add_argument('--stage',type=Path,required=True);p.add_argument('--importer-sha256',required=True)
    p.add_argument('--cyber-prefabs',action='store_true')
    p.add_argument('--haunted-prefabs',action='store_true')
    p.add_argument('--haunted-roof-prefab',action='store_true')
    p.add_argument('--rural-toplight-material',action='store_true')
    p.add_argument('--rural-lamp02-material',action='store_true')
    mode=p.add_mutually_exclusive_group()
    mode.add_argument('--apply',action='store_true')
    mode.add_argument('--dry-run',action='store_true',help='Validate only; do not publish or remove files')
    a=p.parse_args();print(json.dumps(publish(a.vault,a.stage,importer_module(a.importer_sha256),a.apply,a.cyber_prefabs,a.haunted_prefabs,a.haunted_roof_prefab,a.rural_toplight_material,a.rural_lamp02_material)))
