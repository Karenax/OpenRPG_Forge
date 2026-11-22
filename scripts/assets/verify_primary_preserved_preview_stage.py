"""Verify staged primary-catalog preview changes and metadata pointers."""
import hashlib
import json
from pathlib import Path

import vault_storage as storage
from prepare_variant_metadata_transition import encoded
from verify_nested_preview_stage import compare


def verify(vault,stage):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    raw=(stage/'plan.json').read_bytes();plan=json.loads(raw)
    if plan.get('schema')!='openrpg.primary-preserved-preview-stage.v1' or plan.get('state')!='prepared_only':raise ValueError('invalid stage')
    reg=vault/'metadata/asset-import-registry.v1.json';support=vault/'metadata/asset-source-support-registry.v1.json'
    before,sb=reg.read_bytes(),support.read_bytes()
    if (storage.sha(before),storage.sha(sb))!=(plan['registry_sha256'],plan['source_registry_sha256']):raise ValueError('registry changed')
    rows={r['old'].casefold():r for r in plan['candidate_paths']};found=set();catalogs={}
    if len(rows)!=4 or len(plan['catalogs'])!=2:raise ValueError('unexpected selection')
    for cat in plan['catalogs']:
        old=storage.confined(vault,Path(cat['old']));new=Path(cat['new']);a=old.read_bytes();b=(stage/cat['stage_file']).read_bytes()
        if storage.sha(a)!=cat['old_sha256'] or storage.sha(b)!=cat['new_sha256'] or new.parent!=old.parent or new.name!='openrpg-preview-'+cat['new_sha256']+'.json':raise ValueError('catalog changed')
        catalogs[str(old).casefold()]=cat
        for path,previous,current in compare(json.loads(a),json.loads(b)):
            if len(path)!=5 or path[0]!='assets' or path[2:4]!=('candidate_card_preserved','previews') or not isinstance(previous,str):raise ValueError('unexpected catalog change')
            target=old.parent/Path(previous)
            if not target.is_relative_to(vault):raise ValueError('preview outside Vault')
            key=target.relative_to(vault).as_posix().casefold();row=rows.get(key)
            if row is None or key in found or current!={'vault_path':row['retained'],'sha256':row['sha256']}:raise ValueError('preview mapping differs')
            for side in ('old','retained'):
                with storage.locked_source(storage.confined(vault,vault/row[side]),share_delete=False) as f:
                    if hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:raise ValueError('preview changed')
            found.add(key)
    if found!=set(rows):raise ValueError('preview coverage differs')
    registry=json.loads(before);changed=[]
    for pack,pins in plan['packs'].items():
        docs={}
        for key,name in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            original=storage.confined(vault,vault/registry['packs'][pack]['path']/name).read_bytes();staged=(stage/pack/name).read_bytes()
            if storage.sha(original)!=registry['packs'][pack]['files'][name] or storage.sha(staged)!=pins[name]:raise ValueError('snapshot changed')
            a,b=json.loads(original),json.loads(staged)
            for path,previous,current in compare(a,b):
                cat=catalogs.get(str(previous).casefold())
                if not path or path[-1]!='source_catalog' or cat is None or current!=cat['new']:raise ValueError('unexpected metadata change')
                node=b
                for part in path[:-1]:node=node[part]
                origin=node.get('source_catalog_preview_origin')
                if not isinstance(origin,dict) or set(origin)!={'path','sha256'}:raise ValueError('origin missing')
                changed.append(node.get('id'))
            docs[key]=b
        if storage.sha(encoded({'profiles':docs['profiles'],'details':docs['details']}))!=pins['revision']:raise ValueError('revision changed')
    if sorted(changed)!=plan['changed_ids'] or len(set(changed))!=8:raise ValueError('identity coverage differs')
    if reg.read_bytes()!=before or support.read_bytes()!=sb or (stage/'plan.json').read_bytes()!=raw:raise ValueError('inputs changed')
    return {'state':'stage_verified','previews':len(found),'identities':len(changed),'plan_sha256':storage.sha(raw)}


if __name__=='__main__':
    import argparse
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault',type=Path,required=True);p.add_argument('--stage',type=Path,required=True)
    a=p.parse_args();print(json.dumps(verify(a.vault,a.stage)))
