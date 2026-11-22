"""Replace one overlay by a verified complete ancestor, without removing files."""
import argparse, json, uuid
from pathlib import Path
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory,exclusive_storage_lock
from unity_shared_overlay import UnitySourceResolver,configured_resolver,expand_source_root
import vault_storage as storage


def publish(vault, expanded, importer, apply=False):
    vault=vault.resolve(strict=True);expanded_raw=expanded.read_bytes();candidate=json.loads(expanded_raw)
    if candidate.get('state')!='prepared_only' or candidate.get('schema')!='openrpg.unity-shared-overlay.v1':raise ValueError('invalid expansion')
    registry=vault/'metadata/unity-shared-overlay-registry.v1.json'
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault):
        before=registry.read_bytes();doc=json.loads(before);newroot=storage.confined(vault,vault/candidate['source_root'])
        matches=[(i,x) for i,x in enumerate(doc['overlays']) if x['sha256']==candidate['overlay_manifest_sha256']]
        if len(matches)!=1:raise ValueError('original overlay not unique')
        index,record=matches[0];oldroot=storage.confined(vault,vault/record['source_root'])
        if oldroot==newroot or not oldroot.is_relative_to(newroot):raise ValueError('not an ancestor')
        oldpath=storage.confined(vault,vault/record['manifest']);oldraw=oldpath.read_bytes()
        if storage.sha(oldraw)!=record['sha256']:raise ValueError('original manifest changed')
        for i,item in enumerate(doc['overlays']):
            if i==index:continue
            root=storage.confined(vault,vault/item['source_root'])
            if root.is_relative_to(newroot) or newroot.is_relative_to(root):raise ValueError('other overlay overlaps expansion')
        rebuilt=expand_source_root(vault,oldpath,candidate['source_root'])
        if rebuilt!=candidate:raise ValueError('expansion changed')
        olddoc=json.loads(oldraw);result=dict(candidate)
        result['source_registry_sha256']=olddoc['source_registry_sha256']
        if 'model_registry_sha256' in olddoc:result['model_registry_sha256']=olddoc['model_registry_sha256']
        payload=importer.canonical_json(result);pin=storage.sha(payload)
        if registry.read_bytes()!=before or expanded.read_bytes()!=expanded_raw:raise ValueError('inputs changed')
        if not apply:return {'state':'dry_run_passed','logical_files':len(result['files']),'files_removed':0}
        output=ensure_vault_directory(vault,['metadata','unity-shared-overlays']);target=output/(pin+'.json')
        if target.exists() and target.read_bytes()!=payload:raise ValueError('manifest collision')
        if not target.exists():importer.atomic_write(target,payload)
        UnitySourceResolver(vault,target,pin)
        updated=dict(doc,overlays=list(doc['overlays']));updated['overlays'][index]={'source_root':candidate['source_root'],'manifest':target.relative_to(vault).as_posix(),'sha256':pin}
        after=importer.canonical_json(updated);txdir=ensure_vault_directory(vault,['metadata','unity-shared-overlay-transactions']);txid=uuid.uuid4().hex;tx=txdir/(txid+'.json')
        receipt={'state':'prepared','prior_registry':doc,'prior_sha256':storage.sha(before),'new_registry_sha256':storage.sha(after),'files_removed':0}
        importer.atomic_write(tx,importer.canonical_json(receipt))
        if registry.read_bytes()!=before:raise ValueError('registry changed')
        importer.atomic_write(registry,after)
        try:
            if registry.read_bytes()!=after:raise ValueError('registry readback failed')
            old=UnitySourceResolver(vault,oldpath,record['sha256']);scoped=configured_resolver(vault,oldroot);full=configured_resolver(vault,newroot)
            if scoped is None or full is None or scoped.entries!=old.entries:raise ValueError('child mappings changed')
            for key in old.entries:
                if scoped.resolve(key)!=old.resolve(key):raise ValueError('child resolution changed')
            if full.manifest_raw!=payload:raise ValueError('parent resolution changed')
        except BaseException:
            if registry.read_bytes()==after:importer.atomic_write(registry,before)
            raise
        receipt['state']='committed';importer.atomic_write(tx,importer.canonical_json(receipt))
        return {'state':'published','transaction':txid,'logical_files':len(result['files']),'files_removed':0}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True);p.add_argument('--expanded',type=Path,required=True);p.add_argument('--importer-sha256',required=True);p.add_argument('--apply',action='store_true');a=p.parse_args()
    print(json.dumps(publish(a.vault,a.expanded,importer_module(a.importer_sha256),a.apply)))
