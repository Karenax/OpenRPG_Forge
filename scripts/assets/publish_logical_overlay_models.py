"""Opt existing raw-GLB overlay entries into logical shared-model reads.

This only publishes overlay metadata; it never changes model files. Every
selected file must still be a raw GLB matching both catalog and overlay pins.
"""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import uuid

from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from unity_shared_overlay import UnitySourceResolver
import vault_storage as storage


def publish(vault, plan_path, importer, apply=False):
    vault=vault.resolve(strict=True); plan_raw=plan_path.read_bytes();plan=json.loads(plan_raw)
    if plan.get('policy',{}).get('family')!='villa-forge' or not plan.get('files'):
        raise ValueError('unsupported plan')
    selected={}
    for row in plan['files']:
        path=storage.confined(vault,Path(row['path'])); rel=path.relative_to(vault).as_posix()
        if (not rel.startswith('normalized/hivemind/villa-forge-static-orm-srgb-v2/models/') or
                not rel.endswith('.glb') or not storage.valid_hex(row['sha256'],64) or
                rel.casefold() in selected):
            raise ValueError('invalid selected model')
        selected[rel.casefold()]=row
    registry=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json')
    models=storage.confined(vault,vault/'metadata/asset-import-registry.v1.json')
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        before=registry.read_bytes(); model_before=models.read_bytes();doc=json.loads(before)
        if storage.sha(model_before)!=plan['policy']['registry_sha256']:
            raise ValueError('model registry changed')
        root='normalized/hivemind/villa-forge-static-orm-srgb-v2'
        matches=[(i,x) for i,x in enumerate(doc['overlays']) if x['source_root']==root]
        if len(matches)!=1:raise ValueError('Villa overlay not unique')
        index,record=matches[0];prev_raw=storage.confined(vault,vault/record['manifest']).read_bytes()
        if storage.sha(prev_raw)!=record['sha256']:raise ValueError('overlay changed')
        updated=json.loads(prev_raw);found=set()
        for row in updated['files']:
            key=row['vault_path'].casefold()
            if key not in selected:continue
            expected=selected[key]
            if (key in found or row.get('logical_shared_model') is not None or
                    row['sha256']!=expected['sha256'] or row['bytes']!=expected['bytes']):
                raise ValueError('overlay row does not match plan')
            path=storage.confined(vault,vault/row['vault_path'])
            handle=stack.enter_context(storage.locked_source(path,share_delete=False))
            if (os.fstat(handle.fileno()).st_size!=row['bytes'] or handle.read(4)!=b'glTF'):
                raise ValueError('raw model differs')
            handle.seek(0)
            if hashlib.file_digest(handle,'sha256').hexdigest()!=row['sha256']:
                raise ValueError('model SHA differs')
            row['logical_shared_model']=True;found.add(key)
        if found!=set(selected):raise ValueError('selected entries not unique')
        for i,entry in enumerate(doc['overlays']):
            if i==index:continue
            raw=storage.confined(vault,vault/entry['manifest']).read_bytes()
            if storage.sha(raw)!=entry['sha256']:raise ValueError('other overlay changed')
            if any(x['vault_path'].casefold() in selected for x in json.loads(raw)['files']):
                raise ValueError('other overlay uses selected model')
        if registry.read_bytes()!=before or models.read_bytes()!=model_before or plan_path.read_bytes()!=plan_raw:
            raise ValueError('inputs changed')
        result={'state':'dry_run_passed','models':len(found),'files_changed':0}
        if not apply:return result
        raw=importer.canonical_json(updated);pin=storage.sha(raw)
        out=ensure_vault_directory(vault,['metadata','unity-shared-overlays']);target=out/(pin+'.json')
        if target.exists() and target.read_bytes()!=raw:raise ValueError('manifest collision')
        if not target.exists():
            with target.open('xb') as f:f.write(raw);f.flush();os.fsync(f.fileno())
        UnitySourceResolver(vault,target,pin)
        new=dict(doc,overlays=list(doc['overlays']))
        new['overlays'][index]={'source_root':root,'manifest':target.relative_to(vault).as_posix(),'sha256':pin}
        new_raw=importer.canonical_json(new);txid=uuid.uuid4().hex
        txdir=ensure_vault_directory(vault,['metadata','unity-shared-overlay-transactions']);tx=txdir/(txid+'.json')
        receipt={'schema':'openrpg.logical-model-overlay-transaction.v1','state':'prepared','transaction':txid,
                 'prior_registry':doc,'prior_sha256':storage.sha(before),'new_sha256':storage.sha(new_raw),
                 'plan_sha256':storage.sha(plan_raw),'models':sorted(selected),'files_changed':0}
        importer.atomic_write(tx,importer.canonical_json(receipt))
        if registry.read_bytes()!=before or models.read_bytes()!=model_before:raise ValueError('registry changed')
        importer.atomic_write(registry,new_raw)
        if registry.read_bytes()!=new_raw:raise ValueError('publication readback failed')
        receipt['state']='committed';importer.atomic_write(tx,importer.canonical_json(receipt))
        return dict(result,state='published',transaction=txid,manifest_sha256=pin)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault',type=Path,required=True);p.add_argument('--plan',type=Path,required=True)
    p.add_argument('--importer-sha256',required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--dry-run',action='store_true');mode.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(publish(a.vault,a.plan,importer_module(a.importer_sha256),a.apply)))
