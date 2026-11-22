"""Create an isolated mirror of staged glTF documents and their dependencies."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
from urllib.parse import unquote

import vault_storage as storage
from stage_quaternius_hair_texture_relinks import ROOT


def prepare(vault,stage,mirror):
    vault=vault.resolve(strict=True);stage=stage.resolve(strict=True)
    root=storage.confined(vault,vault/ROOT);raw=(stage/'plan.json').read_bytes();plan=json.loads(raw)
    if plan.get('schema')!='openrpg.quaternius-hair-texture-relink-stage.v1' or mirror.exists():
        raise ValueError('invalid stage or mirror already exists')
    copies={};documents=[]
    for item in plan['documents']:
        original=storage.confined(vault,Path(item['path']));new=(stage/item['stage_file']).read_bytes()
        if storage.sha(original.read_bytes())!=item['old_sha256'] or storage.sha(new)!=item['new_sha256']:
            raise ValueError('stage or original changed')
        doc=json.loads(new);destination=mirror/original.relative_to(root)
        if not destination.is_relative_to(mirror):raise ValueError('unsafe mirror path')
        for entry in [*doc.get('images',[]),*doc.get('buffers',[])]:
            uri=entry.get('uri')
            if not isinstance(uri,str) or uri.startswith('data:'):continue
            source=storage.confined(vault,(original.parent/unquote(uri)).resolve(strict=True))
            if not source.is_relative_to(root):raise ValueError('resource escapes pack')
            target=mirror/source.relative_to(root)
            if target in copies and copies[target]!=source:raise ValueError('mirror collision')
            copies[target]=source
        documents.append((destination,new))
    mirror.mkdir()
    for target,source in copies.items():
        target.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(source,target)
        if hashlib.sha256(target.read_bytes()).hexdigest()!=hashlib.sha256(source.read_bytes()).hexdigest():
            raise ValueError('mirror resource differs')
    for target,data in documents:
        target.parent.mkdir(parents=True,exist_ok=True);target.write_bytes(data)
    if (stage/'plan.json').read_bytes()!=raw:raise ValueError('stage changed')
    return {'state':'mirror_prepared','stage_plan_sha256':storage.sha(raw),'documents':len(documents),
            'resources':len(copies),'resource_bytes':sum(x.stat().st_size for x in copies),
            'limitations':'Temporary mirror only; no Vault changes or editor qualification.'}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('vault','stage','mirror','output'):p.add_argument('--'+n,required=True,type=Path)
    a=p.parse_args();work=Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if a.mirror.resolve(strict=False).parent!=work:p.error('mirror must be a new work-root child')
    result=prepare(a.vault,a.stage,a.mirror)
    with a.output.open('x',encoding='utf8') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps(result))
