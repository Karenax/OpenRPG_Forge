"""Register an identity overlay for the one remaining Rural Town LOD candidate."""
import argparse
import json
import os
import uuid
from pathlib import Path

import vault_storage as storage
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from unity_shared_overlay import inventory_tree, file_pin, UnitySourceResolver

ROOT='candidates/hivemind/rural-town-lamp02-lod2-assembly-v1'


def register(vault, importer, apply=False):
    vault=vault.resolve(strict=True)
    root=storage.confined(vault,vault/ROOT)
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault):
        pointer=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json')
        before=pointer.read_bytes();reg=json.loads(before)
        if reg.get('schema')!='openrpg.unity-shared-overlay-registry.v1':
            raise ValueError('invalid overlay registry')
        if any(x['source_root'].casefold().rstrip('/')==ROOT.casefold() for x in reg['overlays']):
            raise ValueError('package already registered')
        files,dirs=inventory_tree(root)
        rows=[]
        for _,(logical,path) in sorted(files.items()):
            pin,size=file_pin(storage.confined(vault,path))
            rows.append({'logical':logical,'vault_path':path.relative_to(vault).as_posix(),'sha256':pin,'bytes':size})
        if len(rows)!=5 or not any(x['logical'].casefold()=='models/lamp02-lod2.glb' for x in rows):
            raise ValueError('unexpected candidate contents')
        doc={'schema':'openrpg.unity-shared-overlay.v1','state':'prepared_only','source_root':ROOT,
             'directories':dirs,'files':rows,'shared_files':0,'logical_bytes':sum(x['bytes'] for x in rows),
             'limitations':'Identity mapping; no files removed.'}
        raw=(json.dumps(doc,ensure_ascii=False,sort_keys=True,indent=2)+'\n').encode('utf8')
        pin=storage.sha(raw)
        if pointer.read_bytes()!=before:
            raise ValueError('overlay registry changed')
        if not apply:
            return {'state':'dry_run_passed','files':len(rows),'manifest_sha256':pin}
        directory=ensure_vault_directory(vault,['metadata','unity-shared-overlays'])
        target=directory/(pin+'.json')
        if target.exists() and target.read_bytes()!=raw:
            raise ValueError('overlay SHA collision')
        if not target.exists():
            with target.open('xb') as f:
                f.write(raw);f.flush();os.fsync(f.fileno())
        UnitySourceResolver(vault,target,pin)
        if pointer.read_bytes()!=before:
            raise ValueError('overlay registry changed before publication')
        reg['overlays'].append({'source_root':ROOT,'manifest':target.relative_to(vault).as_posix(),'sha256':pin})
        new=importer.canonical_json(reg)
        txid=uuid.uuid4().hex
        transactions=ensure_vault_directory(vault,['metadata','unity-shared-overlay-transactions'])
        importer.atomic_write(transactions/(txid+'.json'),importer.canonical_json(
            {'state':'prepared','transaction':txid,'prior_registry':json.loads(before),
             'prior_sha256':storage.sha(before),'new_registry_sha256':storage.sha(new),'files_removed':0}))
        if pointer.read_bytes()!=before:
            raise ValueError('overlay registry changed before commit')
        importer.atomic_write(pointer,new)
        if pointer.read_bytes()!=new:
            raise ValueError('overlay registry readback differs')
        return {'state':'published_no_deletion','files':len(rows),'manifest_sha256':pin,'transaction':txid}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault',type=Path,required=True)
    p.add_argument('--importer-sha256',required=True)
    p.add_argument('--apply',action='store_true')
    a=p.parse_args()
    print(json.dumps(register(a.vault,importer_module(a.importer_sha256),a.apply)))
