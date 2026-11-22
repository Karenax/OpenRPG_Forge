"""Stage registered normalized-texture aliases without modifying the Vault."""
import collections
import hashlib
import json
from pathlib import Path

import vault_storage as storage
from unity_shared_overlay import file_pin


def prepare(vault, leads, stage):
    vault=vault.resolve(strict=True);data=leads.read_bytes();doc=json.loads(data)
    if doc.get('state')!='leads_only' or not doc.get('rows'):raise ValueError('invalid leads')
    pointer=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json');before=pointer.read_bytes();registry=json.loads(before)
    grouped=collections.defaultdict(list);old=set()
    for row in doc['rows']:
        a,b=Path(row['old']),Path(row['retained'])
        if (len(a.parts)<5 or len(b.parts)<5 or a.parts[:2]!=('normalized','hivemind') or
            b.parts[:2]!=('normalized','hivemind') or 'textures' not in (x.casefold() for x in a.parts[3:]) or
            'textures' not in (x.casefold() for x in b.parts[3:]) or
            a.suffix.casefold()!='.png' or b.suffix.casefold()!='.png' or a==b or
            not storage.valid_hex(row['sha256'],64) or type(row['bytes']) is not int or row['bytes']<=0):
            raise ValueError('invalid texture mapping')
        key=a.as_posix().casefold()
        if key in old:raise ValueError('repeated old path')
        old.add(key);grouped[Path(*a.parts[:3]).as_posix()].append(row)
    if old.intersection(r['retained'].casefold() for r in doc['rows']):raise ValueError('overlapping retained path')
    if stage.exists():raise ValueError('stage exists')
    prepared=[]; retained_pins={}
    for root,rows in sorted(grouped.items()):
        matches=[x for x in registry['overlays'] if x['source_root']==root]
        if len(matches)!=1:raise ValueError('overlay root ambiguous')
        entry=matches[0];raw=storage.confined(vault,vault/entry['manifest']).read_bytes()
        if storage.sha(raw)!=entry['sha256']:raise ValueError('overlay changed')
        overlay=json.loads(raw);items={x['logical'].casefold():x for x in overlay['files']}
        for row in rows:
            rel=row['old'][len(root)+1:];item=items.get(rel.casefold())
            if item is None or item['vault_path'].casefold()!=row['old'].casefold() or (item['sha256'],item['bytes'])!=(row['sha256'],row['bytes']):raise ValueError('entry changed')
            if file_pin(storage.confined(vault,vault/row['old']))!=(row['sha256'],row['bytes']):raise ValueError('payload changed')
            retained=row['retained']
            if retained not in retained_pins:
                retained_pins[retained]=file_pin(storage.confined(vault,vault/retained))
            if retained_pins[retained]!=(row['sha256'],row['bytes']):raise ValueError('payload changed')
            item['vault_path']=row['retained'];overlay['shared_files']+=1
        encoded=(json.dumps(overlay,ensure_ascii=False,indent=2)+'\n').encode('utf8')
        prepared.append((root,rows,encoded))
    if pointer.read_bytes()!=before or leads.read_bytes()!=data:raise ValueError('inputs changed')
    stage.mkdir();records=[]
    for index,(root,rows,raw) in enumerate(prepared,1):
        name=f'{index:03}-'+root.split('/')[-1]+'.json';(stage/name).write_bytes(raw)
        records.append({'package':root,'manifest':name,'sha256':hashlib.sha256(raw).hexdigest(),'files':len(rows)})
    result={'state':'prepared_only','prior_registry_sha256':storage.sha(before),'records':records,'rows':doc['rows']}
    (stage/'index.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf8')
    return {'state':'prepared_only','packages':len(records),'files':len(doc['rows']),'bytes':sum(r['bytes'] for r in doc['rows'])}


if __name__=='__main__':
    import argparse
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','leads','stage'):p.add_argument('--'+name,required=True,type=Path)
    a=p.parse_args();work=Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if a.stage.resolve(strict=False).parent!=work:p.error('stage must be a direct child of work')
    print(json.dumps(prepare(a.vault,a.leads,a.stage)))
