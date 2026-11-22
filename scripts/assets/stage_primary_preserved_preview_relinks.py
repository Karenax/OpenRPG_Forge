"""Stage preserved-preview redirects in active primary model catalogs."""
import copy
import hashlib
import json
from pathlib import Path

import vault_storage as storage
from prepare_variant_metadata_transition import encoded


def prepare(vault, input_path, stage):
    vault=vault.resolve(strict=True); raw=input_path.read_bytes();source=json.loads(raw)
    reg=vault/'metadata/asset-import-registry.v1.json';support=vault/'metadata/asset-source-support-registry.v1.json'
    before,sb=reg.read_bytes(),support.read_bytes();registry=json.loads(before)
    rows=[r for r in source['candidate_paths'] if ('haunted-village-fern-b02-' in r['old'] or 'haunted-village-grass-b02-' in r['old'])]
    if len(rows)!=4:raise ValueError('unexpected preview selection')
    wanted={r['old'].casefold():r for r in rows}
    for row in rows:
        for name in ('old','retained'):
            with storage.locked_source(storage.confined(vault,vault/row[name]),share_delete=False) as stream:
                if hashlib.file_digest(stream,'sha256').hexdigest()!=row['sha256']:raise ValueError('preview changed')
    packs={};catalog_paths=set()
    for pack,entry in registry['packs'].items():
        docs={}
        for key,name in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            content=storage.confined(vault,vault/entry['path']/name).read_bytes()
            if storage.sha(content)!=entry['files'][name]:raise ValueError('snapshot changed')
            docs[key]=json.loads(content)
        for card in docs['details']['assets']:
            path=card.get('source_catalog','')
            if 'haunted-village-fern-b02-reserved-v1' in path or 'haunted-village-grass-b02-reserved-v1' in path:
                catalog_paths.add(path)
        packs[pack]=docs
    if len(catalog_paths)!=2:raise ValueError('unexpected active catalogs')
    records=[];found=set()
    for i,name in enumerate(sorted(catalog_paths)):
        old=storage.confined(vault,Path(name));original=old.read_bytes();derived=copy.deepcopy(json.loads(original))
        for item in derived['assets']:
            for index,value in enumerate(item.get('candidate_card_preserved',{}).get('previews',[])):
                if not isinstance(value,str):continue
                path=old.parent/Path(value)
                if not path.is_relative_to(vault):raise ValueError('preview outside Vault')
                key=path.relative_to(vault).as_posix().casefold();row=wanted.get(key)
                if row:
                    if key in found:raise ValueError('preview repeated')
                    item['candidate_card_preserved']['previews'][index]={'vault_path':row['retained'],'sha256':row['sha256']};found.add(key)
        rawcat=encoded(derived);pin=storage.sha(rawcat)
        records.append({'old':str(old),'old_sha256':storage.sha(original),'new':str(old.parent/('openrpg-preview-'+pin+'.json')),
                        'new_sha256':pin,'stage_file':f'catalog-{i:03}.json','_raw':rawcat})
    if found!=set(wanted):raise ValueError('preview coverage differs')
    lookup={r['old'].casefold():r for r in records};changed=[];changed_packs={}
    for pack,docs in packs.items():
        for card in docs['details']['assets']:
            record=lookup.get(str(card.get('source_catalog','')).casefold())
            if record is None:continue
            origin=card.get('source_catalog_preview_origin')
            if not isinstance(origin,dict) or set(origin)!={'path','sha256'}:raise ValueError('preview origin missing')
            card['source_catalog']=record['new'];changed.append(card['id']);changed_packs[pack]=docs
    if len(changed)!=8 or len(set(changed))!=8:raise ValueError('identity coverage differs')
    if reg.read_bytes()!=before or support.read_bytes()!=sb or input_path.read_bytes()!=raw:raise ValueError('inputs changed')
    stage.mkdir();pins={}
    for record in records:(stage/record['stage_file']).write_bytes(record.pop('_raw'))
    for pack,docs in changed_packs.items():
        out=stage/pack;out.mkdir();files={}
        for key,name in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            content=encoded(docs[key]);(out/name).write_bytes(content);files[name]=storage.sha(content)
        files['revision']=storage.sha(encoded({'profiles':docs['profiles'],'details':docs['details']}));pins[pack]=files
    plan={'schema':'openrpg.primary-preserved-preview-stage.v1','state':'prepared_only',
          'registry_sha256':storage.sha(before),'source_registry_sha256':storage.sha(sb),
          'catalogs':records,'candidate_paths':rows,'changed_ids':sorted(changed),'packs':pins}
    (stage/'plan.json').write_bytes(encoded(plan))
    return {'state':'prepared_only','catalogs':len(records),'previews':len(rows),'identities':len(changed)}


if __name__=='__main__':
    import argparse
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','input','stage'):p.add_argument('--'+name,required=True,type=Path)
    a=p.parse_args();work=Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if a.stage.resolve(strict=False).parent!=work or a.stage.exists():p.error('stage must be a new direct child of work')
    print(json.dumps(prepare(a.vault,a.input,a.stage)))
