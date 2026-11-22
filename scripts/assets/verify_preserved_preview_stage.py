"""Verify the exact changes in a staged preserved-preview transition."""
import hashlib
import json
from pathlib import Path

import vault_storage as storage
from prepare_variant_metadata_transition import encoded
from verify_nested_preview_stage import compare


def verify(vault, stage):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    raw = (stage/'plan.json').read_bytes(); plan = json.loads(raw)
    if plan.get('schema') != 'openrpg.preserved-preview-stage.v1' or plan.get('state') != 'prepared_only':
        raise ValueError('invalid stage')
    reg = storage.confined(vault, vault/'metadata/asset-import-registry.v1.json')
    support = storage.confined(vault, vault/'metadata/asset-source-support-registry.v1.json')
    before, sbefore = reg.read_bytes(), support.read_bytes()
    if (storage.sha(before),storage.sha(sbefore)) != (plan['registry_sha256'],plan['source_registry_sha256']):
        raise ValueError('registries changed')
    rows = {r['old'].casefold():r for r in plan['candidate_paths']}
    if len(rows)!=8 or len(plan['catalogs'])!=3:
        raise ValueError('unexpected coverage')
    found, primary, catalogs = set(), set(), {}
    for c in plan['catalogs']:
        old = storage.confined(vault, Path(c['old'])); target = Path(c['new'])
        a, b = old.read_bytes(), (stage/c['stage_file']).read_bytes()
        if storage.sha(a)!=c['old_sha256'] or storage.sha(b)!=c['new_sha256']:
            raise ValueError('catalog pin changed')
        if target.parent!=old.parent or target.name!='openrpg-archive-'+c['new_sha256']+'.json':
            raise ValueError('invalid catalog target')
        catalogs[str(old).casefold()] = c
        source, modified = json.loads(a), json.loads(b)
        for path, previous, current in compare(source, modified):
            if len(path)==5 and path[0]=='assets' and path[2:4]==('candidate_card_preserved','previews'):
                if not isinstance(previous,str) or not isinstance(current,dict) or set(current)!={'vault_path','sha256'}:
                    raise ValueError('invalid preserved preview change')
                absolute = old.parent/Path(previous)
                if not absolute.is_relative_to(vault): raise ValueError('preview outside vault')
                key = absolute.relative_to(vault).as_posix().casefold(); row = rows.get(key)
                if row is None or key in found or current!={'vault_path':row['retained'],'sha256':row['sha256']}:
                    raise ValueError('preview mapping differs')
                for side in ('old','retained'):
                    with storage.locked_source(storage.confined(vault,vault/row[side]),share_delete=False) as f:
                        if hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:
                            raise ValueError('preview payload changed')
                found.add(key)
            elif len(path)==3 and path[0]=='assets' and path[2]=='preview_vault' and previous is None:
                item = source['assets'][path[1]]; absolute = old.parent/Path(item['preview'])
                key = absolute.relative_to(vault).as_posix().casefold(); row = rows.get(key)
                if row is None or current!=row['retained'] or item['preview_sha256']!=row['sha256']:
                    raise ValueError('primary mapping differs')
                primary.add(key)
            else:
                raise ValueError('unexpected catalog change')
    if found!=set(rows) or len(primary)!=2: raise ValueError('preview coverage differs')
    registry=json.loads(before);changed=[]
    for pack,pins in plan['packs'].items():
        docs={}
        for key,name in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            a=storage.confined(vault,vault/registry['packs'][pack]['path']/name).read_bytes();b=(stage/pack/name).read_bytes()
            if storage.sha(a)!=registry['packs'][pack]['files'][name] or storage.sha(b)!=pins[name]:
                raise ValueError('snapshot pin changed')
            source,modified=json.loads(a),json.loads(b)
            for path,previous,current in compare(source,modified):
                node=modified
                for part in path[:-1]:node=node[part]
                if path[-1]=='source_catalog':
                    c=catalogs.get(str(previous).casefold())
                    if c is None or current!=c['new'] or node.get('source_catalog_archive_origin')!={'path':c['old'],'sha256':c['old_sha256']}:
                        raise ValueError('catalog pointer differs')
                    changed.append(node.get('id'))
                elif path[-1]=='source_catalog_archive_origin' and previous is None:
                    if not isinstance(current,dict):raise ValueError('origin differs')
                else:raise ValueError('unexpected snapshot change')
            docs[key]=modified
        if storage.sha(encoded({'profiles':docs['profiles'],'details':docs['details']}))!=pins['revision']:
            raise ValueError('revision differs')
    if sorted(changed)!=plan['changed_ids'] or len(set(changed))!=6:
        raise ValueError('identity coverage differs')
    if reg.read_bytes()!=before or support.read_bytes()!=sbefore or (stage/'plan.json').read_bytes()!=raw:
        raise ValueError('inputs changed')
    return {'state':'stage_verified','previews':len(found),'primary':len(primary),
            'identities':len(changed),'plan_sha256':storage.sha(raw)}


if __name__=='__main__':
    import argparse
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault',required=True,type=Path);p.add_argument('--stage',required=True,type=Path)
    a=p.parse_args();print(json.dumps(verify(a.vault,a.stage)))
