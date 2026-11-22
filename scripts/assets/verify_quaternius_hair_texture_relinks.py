"""Independently verify a staged Quaternius glTF texture-path transition."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
from urllib.parse import unquote

import vault_storage as storage


def pin(path):
    with storage.locked_source(path,share_delete=False) as f:
        return hashlib.file_digest(f,'sha256').hexdigest()


def verify(vault,stage,audit):
    vault=vault.resolve(strict=True);stage=stage.resolve(strict=True)
    plan_raw=(stage/'plan.json').read_bytes();plan=json.loads(plan_raw);audit_raw=audit.read_bytes();check=json.loads(audit_raw)
    if plan.get('schema')!='openrpg.quaternius-hair-texture-relink-stage.v1' or plan.get('state')!='prepared_only':raise ValueError('invalid stage')
    reg=storage.confined(vault,vault/'metadata/asset-import-registry.v1.json');before=reg.read_bytes()
    if storage.sha(before)!=plan['registry_sha256'] or storage.sha(before)!=check['registry_sha256'] or check.get('unresolved_catalogs'):
        raise ValueError('active registry or audit changed')
    if {x['path'].casefold() for x in check['archives']}!={x['path'].casefold() for x in plan['documents']} or any(x['references'] for x in check['archives']):
        raise ValueError('active catalog coverage differs')
    archive=storage.confined(vault,vault/'originals/quaternius/universal-base-characters-standard/Universal Base Characters[Standard].zip')
    if pin(archive)!=plan['archive_sha256']:raise ValueError('source archive changed')
    mapping={x['old'].casefold():x for x in plan['mappings']};hits={key:0 for key in mapping}
    for row in mapping.values():
        old=storage.confined(vault,Path(row['old']));keep=storage.confined(vault,Path(row['retained']))
        if old.stat().st_size!=row['bytes'] or keep.stat().st_size!=row['bytes'] or pin(old)!=row['sha256'] or pin(keep)!=row['sha256']:
            raise ValueError('texture differs')
    for row in plan['documents']:
        path=storage.confined(vault,Path(row['path']));original=path.read_bytes();new=(stage/row['stage_file']).read_bytes()
        if storage.sha(original)!=row['old_sha256'] or storage.sha(new)!=row['new_sha256']:raise ValueError('glTF changed')
        a=json.loads(original.decode('utf-8-sig'));b=json.loads(new.decode('utf-8-sig'));expected=copy.deepcopy(a);changes=[]
        if len(a.get('images',[]))!=len(b.get('images',[])):raise ValueError('image count differs')
        for i,(old,new_image) in enumerate(zip(a.get('images',[]),b.get('images',[]))):
            if old==new_image:continue
            uri=old.get('uri');new_uri=new_image.get('uri')
            if not isinstance(uri,str) or not isinstance(new_uri,str):raise ValueError('invalid image URI')
            old_path=storage.confined(vault,(path.parent/unquote(uri)).resolve(strict=True));key=str(old_path).casefold()
            if key not in mapping:raise ValueError('unexpected texture change')
            target=storage.confined(vault,(path.parent/unquote(new_uri)).resolve(strict=True));entry=mapping[key]
            if target!=Path(entry['retained']) or pin(target)!=entry['sha256']:raise ValueError('new URI differs')
            expected['images'][i]['uri']=new_uri;hits[key]+=1;changes.append({'old':uri,'new':new_uri,'texture_sha256':entry['sha256']})
        if expected!=b or changes!=row['changes']:raise ValueError('glTF changed beyond image URI')
        for buffer in a.get('buffers',[]):
            uri=buffer.get('uri')
            if isinstance(uri,str) and not uri.startswith('data:'):
                item=storage.confined(vault,(path.parent/unquote(uri)).resolve(strict=True))
                if not item.is_file() or item.stat().st_size < buffer.get('byteLength',0):raise ValueError('buffer unavailable')
    if any(count==0 for count in hits.values()):raise ValueError('unused texture mapping')
    if reg.read_bytes()!=before or (stage/'plan.json').read_bytes()!=plan_raw or audit.read_bytes()!=audit_raw:raise ValueError('inputs changed')
    return {'state':'stage_verified','plan_sha256':storage.sha(plan_raw),'documents':len(plan['documents']),'textures':len(mapping),
            'uri_relinks':sum(hits.values()),'limitations':'JSON and payload verification; real editor, FBX and external consumers not tested; no changes published.'}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','audit','output'):p.add_argument('--'+name,required=True,type=Path)
    a=p.parse_args();result=verify(a.vault,a.stage,a.audit)
    with a.output.open('x',encoding='utf8') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps(result))
