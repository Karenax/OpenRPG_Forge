"""Publish verified shared-texture alias retargets without removing files."""
import contextlib
import hashlib
import json
import os
from pathlib import Path
import uuid

import vault_storage as storage
from unity_shared_overlay import UnitySourceResolver, configured_resolver
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock


def publish(vault,stage,importer,apply=False):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    raw=(stage/'plan.json').read_bytes();plan=json.loads(raw);proof=json.loads((stage/'proof.json').read_bytes())
    rows=plan.get('rows',[]);records=plan.get('overlays',[])
    expected_aliases=sum(len(x['changed_logicals']) for x in records)
    if (plan.get('state')!='prepared_only' or not 1<=len(rows)<=512 or not 1<=len(records)<=128 or
        proof!={'state':'passed','old_locked':len(rows),'packages':len(records),'aliases':expected_aliases} or not 1<=expected_aliases<=4096):
        raise ValueError('invalid bounded proof')
    lookup={x['old'].casefold():x for x in rows}
    if len(lookup)!=len(rows) or set(lookup).intersection(x['retained'].casefold() for x in rows):raise ValueError('unsafe paths')
    for row in rows:
        # These Unity metadata aliases share exact bytes and GUIDs.  Keep the
        # exception confined to the two previously inventoried source packs.
        source_meta = (row['old'].startswith('originals/unity-purchased/hivemind/source-support-v1/') and
                       row['retained'].startswith('originals/unity-purchased/hivemind/source-support-v1/medieval-kingdom-remainder926-source-v1/') and
                       any(('/' + name + '/') in row['old'] for name in
                           ('modular-gladiator-arena-variant153-v1', 'modular-rural-town-urp22-external-shader-v1')) and
                       row['old'].endswith('.prefab.meta') and row['retained'].endswith('.prefab.meta') and
                       Path(row['old']).name.casefold() == Path(row['retained']).name.casefold())
        for side in ('old','retained'):
            p=Path(row[side])
            townsmith_proof = p.as_posix() in (
                'normalized/hivemind/townsmith-v1/static-uv-library-v3/proofs/source-frames.v1.json',
                'normalized/hivemind/townsmith-urp-v1/static-uv-library-v3/proofs/source-frames.v1.json')
            if '..' in p.parts or (not source_meta and (len(p.parts)<5 or p.parts[:2]!=('normalized','hivemind') or (not townsmith_proof and ('textures' not in (x.casefold() for x in p.parts[3:]) or p.suffix.casefold()!='.png')))):
                raise ValueError('invalid texture path')
        if Path(row['old']).suffix.casefold()=='.json' and (row['old'],row['retained']) != (
                'normalized/hivemind/townsmith-v1/static-uv-library-v3/proofs/source-frames.v1.json',
                'normalized/hivemind/townsmith-urp-v1/static-uv-library-v3/proofs/source-frames.v1.json'):
            raise ValueError('invalid Townsmith proof pair')
    registry=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        before=registry.read_bytes();current=json.loads(before)
        if storage.sha(before)!=plan['overlay_registry_sha256']:raise ValueError('registry changed')
        for row in rows:
            for side in ('old','retained'):
                path=storage.confined(vault,vault/row[side]);f=stack.enter_context(storage.locked_source(path,share_delete=False))
                if os.fstat(f.fileno()).st_size!=row['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:
                    raise ValueError('texture changed')
        updates=[];count=0
        for record in records:
            indices=[i for i,x in enumerate(current['overlays']) if x['source_root']==record['package']]
            if len(indices)!=1:raise ValueError('overlay root changed')
            index=indices[0];entry=current['overlays'][index]
            if (entry['manifest'],entry['sha256'])!=(record['old_manifest'],record['old_sha256']):raise ValueError('overlay pin changed')
            previous_raw=storage.confined(vault,vault/entry['manifest']).read_bytes();new_raw=(stage/record['new_stage']).read_bytes()
            if storage.sha(previous_raw)!=entry['sha256'] or storage.sha(new_raw)!=record['new_sha256']:raise ValueError('overlay bytes changed')
            previous,new=json.loads(previous_raw),json.loads(new_raw)
            if {k:v for k,v in previous.items() if k!='files'}!={k:v for k,v in new.items() if k!='files'} or len(previous['files'])!=len(new['files']):raise ValueError('overlay structure changed')
            changed=[]
            for a,b in zip(previous['files'],new['files']):
                if {k:v for k,v in a.items() if k!='vault_path'}!={k:v for k,v in b.items() if k!='vault_path'}:raise ValueError('entry metadata changed')
                if a['vault_path']!=b['vault_path']:
                    row=lookup.get(a['vault_path'].casefold())
                    if row is None or b['vault_path']!=row['retained'] or (a['sha256'],a['bytes'])!=(row['sha256'],row['bytes']):raise ValueError('unplanned retarget')
                    if (record['package']+'/'+a['logical']).casefold()==row['old'].casefold():raise ValueError('owner path must remain until retirement')
                    changed.append(a['logical'])
            if changed!=record['changed_logicals']:raise ValueError('alias coverage changed')
            reader=UnitySourceResolver(vault,stage/record['new_stage'],record['new_sha256'])
            for logical in changed:
                with reader.open_verified(logical):pass
            count+=len(changed);updates.append((index,record,new_raw))
        if count!=expected_aliases or registry.read_bytes()!=before or (stage/'plan.json').read_bytes()!=raw:raise ValueError('publication inputs changed')
        if not apply:return {'state':'dry_run_passed','packages':len(updates),'aliases':count,'files_removed':0}
        out=ensure_vault_directory(vault,['metadata','unity-shared-overlays']);updated=dict(current,overlays=list(current['overlays']))
        for index,record,new_raw in updates:
            dest=out/(record['new_sha256']+'.json')
            if dest.exists() and dest.read_bytes()!=new_raw:raise ValueError('manifest collision')
            if not dest.exists():
                with dest.open('xb') as f:f.write(new_raw);f.flush();os.fsync(f.fileno())
            updated['overlays'][index]={'source_root':record['package'],'manifest':dest.relative_to(vault).as_posix(),'sha256':record['new_sha256']}
        new_registry=importer.canonical_json(updated);txid=uuid.uuid4().hex;txdir=ensure_vault_directory(vault,['metadata','unity-shared-overlay-transactions'])
        importer.atomic_write(txdir/(txid+'.json'),importer.canonical_json({'state':'prepared','prior_registry':current,'prior_sha256':storage.sha(before),'new_registry_sha256':storage.sha(new_registry),'files_removed':0}))
        if registry.read_bytes()!=before:raise ValueError('registry changed')
        importer.atomic_write(registry,new_registry)
        if registry.read_bytes()!=new_registry:raise ValueError('registry readback failed')
        for _,record,_ in updates:
            reader=configured_resolver(vault,vault/record['package'])
            if reader is None or storage.sha(reader.manifest_raw)!=record['new_sha256']:raise ValueError('published manifest differs')
            for logical in record['changed_logicals']:
                with reader.open_verified(logical):pass
        return {'state':'published','transaction':txid,'packages':len(updates),'aliases':count,'files_removed':0}


if __name__=='__main__':
    import argparse
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True);p.add_argument('--stage',type=Path,required=True);p.add_argument('--importer-sha256',required=True);p.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(publish(a.vault,a.stage,importer_module(a.importer_sha256),a.apply)))
