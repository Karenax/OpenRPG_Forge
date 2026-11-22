"""Atomically retarget existing shared aliases without deleting payloads."""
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


def publish(vault, stage, importer, apply):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    plan_raw=(stage/'plan.json').read_bytes();plan=json.loads(plan_raw)
    proof_raw=(stage/'reconstruction-proof.json').read_bytes();proof=json.loads(proof_raw)
    if (plan.get('state')!='prepared_only' or len(plan.get('rows',[]))!=3 or len(plan.get('overlays',[]))!=2 or
            proof.get('state')!='passed' or {x['package'] for x in proof.get('packages',[])}!={x['package'] for x in plan['overlays']} or
            any(x['old_locked']!=3 or x['full_import'] is not False for x in proof['packages'])):
        raise ValueError('incomplete reconstruction proof')
    registry=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        before=registry.read_bytes();doc=json.loads(before)
        if storage.sha(before)!=plan['overlay_registry_sha256']:raise ValueError('registry changed')
        rows={x['old'].casefold():x for x in plan['rows']}
        if len(rows)!=3 or set(rows)&{x['retained'].casefold() for x in rows.values()}:raise ValueError('unsafe mappings')
        # Publish only the already-shared references in the stump package;
        # original paths in the log package remain until separately retired.
        record=next(x for x in plan['overlays'] if 'beech-stump-b01-reserved-v1' in x['package'])
        indices=[i for i,x in enumerate(doc['overlays']) if x['source_root']==record['package']]
        if len(indices)!=1:raise ValueError('registered package not unique')
        index=indices[0];current=doc['overlays'][index]
        if (current['manifest'],current['sha256'])!=(record['old_manifest'],record['old_sha256']):raise ValueError('old manifest changed')
        original_raw=storage.confined(vault,vault/current['manifest']).read_bytes()
        if storage.sha(original_raw)!=current['sha256']:raise ValueError('old manifest SHA changed')
        new_raw=(stage/record['new_stage']).read_bytes()
        if storage.sha(new_raw)!=record['new_sha256']:raise ValueError('staged manifest changed')
        old=json.loads(original_raw);new=json.loads(new_raw)
        if {k:v for k,v in old.items() if k!='files'}!={k:v for k,v in new.items() if k!='files'}:
            raise ValueError('overlay metadata changed')
        if len(old['files'])!=len(new['files']):raise ValueError('entry count changed')
        changed=[]
        for a,b in zip(old['files'],new['files']):
            if {k:v for k,v in a.items() if k!='vault_path'}!={k:v for k,v in b.items() if k!='vault_path'}:
                raise ValueError('overlay entry changed beyond path')
            if a['vault_path']!=b['vault_path']:
                row=rows.get(a['vault_path'].casefold())
                if row is None or b['vault_path']!=row['retained'] or (a['sha256'],a['bytes'])!=(row['sha256'],row['bytes']):
                    raise ValueError('unplanned alias change')
                changed.append(a['vault_path'].casefold())
        if set(changed)!=set(rows) or len(changed)!=3:raise ValueError('alias coverage differs')
        for row in rows.values():
            for key in ('old','retained'):
                path=storage.confined(vault,vault/row[key]);f=stack.enter_context(storage.locked_source(path,share_delete=False))
                if (os.fstat(f.fileno()).st_size!=row['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']):
                    raise ValueError('payload changed')
        if registry.read_bytes()!=before or (stage/'plan.json').read_bytes()!=plan_raw or (stage/'reconstruction-proof.json').read_bytes()!=proof_raw:
            raise ValueError('publication inputs changed')
        if not apply:return {'state':'dry_run_passed','aliases':len(changed),'files_removed':0}
        out=ensure_vault_directory(vault,['metadata','unity-shared-overlays']);dest=out/(record['new_sha256']+'.json')
        if dest.exists() and dest.read_bytes()!=new_raw:raise ValueError('manifest collision')
        if not dest.exists():
            with dest.open('xb') as f:f.write(new_raw);f.flush();os.fsync(f.fileno())
        updated=dict(doc,overlays=list(doc['overlays']));updated['overlays'][index]={'source_root':record['package'],
            'manifest':dest.relative_to(vault).as_posix(),'sha256':record['new_sha256']};new_registry=importer.canonical_json(updated)
        txid=uuid.uuid4().hex;txdir=ensure_vault_directory(vault,['metadata','unity-shared-overlay-transactions']);tx=txdir/(txid+'.json')
        importer.atomic_write(tx,importer.canonical_json({'state':'prepared','prior_registry':doc,'prior_sha256':storage.sha(before),
            'new_registry_sha256':storage.sha(new_registry),'aliases':changed,'files_removed':0}))
        if registry.read_bytes()!=before:raise ValueError('registry changed')
        importer.atomic_write(registry,new_registry)
        resolver=configured_resolver(vault,vault/record['package'])
        if registry.read_bytes()!=new_registry or resolver is None or storage.sha(resolver.manifest_raw)!=record['new_sha256']:
            raise ValueError('published alias readback failed')
        return {'state':'published','transaction':txid,'aliases':len(changed),'files_removed':0}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True)
    p.add_argument('--stage',type=Path,required=True);p.add_argument('--importer-sha256',required=True);p.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(publish(a.vault,a.stage,importer_module(a.importer_sha256),a.apply)))
