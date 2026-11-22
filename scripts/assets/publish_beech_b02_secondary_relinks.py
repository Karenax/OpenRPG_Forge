"""Publish verified secondary Beech overlay relinks without removing files."""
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

OWNER='candidates/hivemind/haunted-village-beech-b02-reserved-v1'


def publish(vault,stage,importer,apply):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    plan_raw=(stage/'plan.json').read_bytes();plan=json.loads(plan_raw)
    proof_raw=(stage/'reconstruction-proof.json').read_bytes();proof=json.loads(proof_raw)
    rows=plan.get('rows',[]);records=plan.get('secondary_overlays',[])
    wanted={OWNER}|{x['package'] for x in records}
    if (plan.get('state')!='prepared_only' or plan.get('owner')!=OWNER or len(rows)!=9 or len(records)!=10 or
            proof.get('state')!='passed' or {x['package'] for x in proof.get('packages',[])}!=wanted or
            any(x['old_locked']!=9 or x['full_import'] is not False for x in proof['packages'])):
        raise ValueError('incomplete package reconstruction proof')
    lookup={x['old'].casefold():x for x in rows}
    if (len(lookup)!=9 or set(lookup)&{x['retained'].casefold() for x in rows} or
            any(not x['old'].startswith(OWNER+'/dependencies/') or not x['retained'].startswith(OWNER+'/sources/') for x in rows)):
        raise ValueError('unsafe source mappings')
    registry=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        before=registry.read_bytes();doc=json.loads(before)
        if storage.sha(before)!=plan['overlay_registry_sha256']:raise ValueError('registry changed')
        expected_packages={x['package'] for x in records}; actual_packages=set();updates=[]
        for index,current in enumerate(doc['overlays']):
            raw=storage.confined(vault,vault/current['manifest']).read_bytes()
            if storage.sha(raw)!=current['sha256']:raise ValueError('registered overlay changed')
            old=json.loads(raw);hits=[x for x in old['files'] if x['vault_path'].casefold() in lookup]
            if not hits:continue
            actual_packages.add(current['source_root'])
            matches=[x for x in records if x['package']==current['source_root']]
            if len(matches)!=1:raise ValueError('unplanned overlay consumer')
            record=matches[0]
            if (current['manifest'],current['sha256'])!=(record['old_manifest'],record['old_sha256']):raise ValueError('old manifest differs')
            if Path(record['new_stage']).name!=record['new_stage']:raise ValueError('unsafe staged filename')
            new_raw=(stage/record['new_stage']).read_bytes()
            if storage.sha(new_raw)!=record['new_sha256']:raise ValueError('staged overlay changed')
            new=json.loads(new_raw)
            if {k:v for k,v in old.items() if k!='files'}!={k:v for k,v in new.items() if k!='files'} or len(old['files'])!=len(new['files']):
                raise ValueError('overlay metadata or count changed')
            changed=[]
            for a,b in zip(old['files'],new['files']):
                if {k:v for k,v in a.items() if k!='vault_path'}!={k:v for k,v in b.items() if k!='vault_path'}:
                    raise ValueError('overlay entry changed beyond path')
                if a['vault_path']!=b['vault_path']:
                    row=lookup.get(a['vault_path'].casefold())
                    if row is None or b['vault_path']!=row['retained'] or (a['sha256'],a['bytes'])!=(row['sha256'],row['bytes']):
                        raise ValueError('unplanned alias change')
                    changed.append(a['logical'])
            if set(changed)!=set(record['changed_logicals']) or len(changed)!=len(hits):raise ValueError('alias coverage differs')
            updates.append((index,record,new_raw))
        if actual_packages!=expected_packages:raise ValueError('overlay coverage differs')
        for row in rows:
            for key in ('old','retained'):
                p=storage.confined(vault,vault/row[key]);f=stack.enter_context(storage.locked_source(p,share_delete=False))
                if os.fstat(f.fileno()).st_size!=row['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:
                    raise ValueError('payload changed')
        if registry.read_bytes()!=before or (stage/'plan.json').read_bytes()!=plan_raw or (stage/'reconstruction-proof.json').read_bytes()!=proof_raw:
            raise ValueError('publication inputs changed')
        if not apply:return {'state':'dry_run_passed','packages':len(updates),'aliases':sum(len(x['changed_logicals']) for _,x,_ in updates),'files_removed':0}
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
        return {'state':'published','transaction':txid,'packages':len(updates),'aliases':sum(len(x['changed_logicals']) for _,x,_ in updates),'files_removed':0}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True)
    p.add_argument('--stage',type=Path,required=True);p.add_argument('--importer-sha256',required=True);p.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(publish(a.vault,a.stage,importer_module(a.importer_sha256),a.apply)))
