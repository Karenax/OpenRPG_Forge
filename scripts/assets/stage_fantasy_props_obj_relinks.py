"""Prepare exact OBJ material texture relinks without modifying Vault files."""
import argparse
import hashlib
import json
import re
from pathlib import Path
import zipfile

import vault_storage as storage

PACK = Path('normalized/quaternius/fantasy-props-megakit-standard-1.0')
ARCHIVE = Path('originals/quaternius/fantasy-props-megakit-standard-1.0/Fantasy_Props_MegaKitStandard.zip')
ARCHIVE_SHA = '8b6f7e806d222e585478f0e1bdc6b271bbc7bc6f84dd6af8ca703a7c64f0cb1e'
LINE = re.compile(rb'(?i)^(map_[a-z0-9_]+[ \t]+.*?)(T_[a-z0-9_]+\.png)([ \t]*(?:\r?\n)?)$')


def prepare(vault, inventory, stage):
    vault = vault.resolve(strict=True)
    work = Path('E:/OpenRPG_Forge/.build/asset-conversion').resolve(strict=True)
    if stage.resolve(strict=False).parent != work or stage.exists():
        raise ValueError('stage must be a new work-root child')
    raw_inventory = inventory.read_bytes(); data = json.loads(raw_inventory); mappings = {}
    root = storage.confined(vault,vault/PACK); archive = storage.confined(vault,vault/ARCHIVE)
    with archive.open('rb') as f:
        if hashlib.file_digest(f,'sha256').hexdigest() != ARCHIVE_SHA:
            raise ValueError('archive changed')
    for row in data['mappings']:
        old, kept = storage.confined(vault,Path(row['old'])), storage.confined(vault,Path(row['retained']))
        if old.parent.name != 'OBJ' or kept.parent.name != 'glTF' or old.name != kept.name or not old.is_relative_to(root) or not kept.is_relative_to(root):
            raise ValueError('invalid texture mapping')
        for path in (old, kept):
            with path.open('rb') as f:
                if hashlib.file_digest(f,'sha256').hexdigest() != row['sha256']:
                    raise ValueError('texture changed')
        if old.name.casefold() in mappings:
            raise ValueError('ambiguous texture name')
        mappings[old.name.casefold()] = row
    if len(mappings) != 13:
        raise ValueError('unexpected texture count')
    ptrs = [vault/'metadata/asset-import-registry.v1.json', vault/'metadata/asset-source-support-registry.v1.json']
    pins = [p.read_bytes() for p in ptrs]; records = []
    with zipfile.ZipFile(archive) as z:
        names = {x.casefold():x for x in z.namelist()}
        for path in sorted(root.rglob('*.mtl')):
            path = storage.confined(vault,path); raw = path.read_bytes(); rel = path.relative_to(root).as_posix().casefold()
            matches = [n for key,n in names.items() if key == rel or key.endswith('/'+rel)]
            if len(matches) != 1 or z.read(matches[0]) != raw:
                raise ValueError('MTL differs from source archive')
            output = []; changes = []
            for i,line in enumerate(raw.splitlines(keepends=True)):
                match = LINE.fullmatch(line)
                if match and (entry := mappings.get(match.group(2).decode('ascii').casefold())):
                    new = match.group(1)+b'../glTF/'+match.group(2)+match.group(3)
                    changes.append({'line':i,'old':line.decode('utf8'),'new':new.decode('utf8'),'texture_sha256':entry['sha256']})
                    output.append(new)
                else:
                    output.append(line)
            if changes:
                new = b''.join(output)
                records.append((path,raw,new,changes))
    if len(records) != 94 or sum(len(x[3]) for x in records) != 293:
        raise ValueError('unexpected material coverage')
    if any(p.read_bytes()!=raw for p,raw in zip(ptrs,pins)) or inventory.read_bytes()!=raw_inventory:
        raise ValueError('catalogue or inventory changed')
    stage.mkdir(); docs=[]
    for i,(path,old,new,changes) in enumerate(records):
        if path.read_bytes() != old:
            raise ValueError('material changed')
        name = 'material-%03d.mtl' % i; (stage/name).write_bytes(new)
        docs.append({'path':str(path),'stage_file':name,'old_sha256':storage.sha(old),
                     'new_sha256':storage.sha(new),'changes':changes})
    plan={'state':'prepared_only','archive_sha256':ARCHIVE_SHA,'inventory_sha256':storage.sha(raw_inventory),
          'model_registry_sha256':storage.sha(pins[0]),'source_registry_sha256':storage.sha(pins[1]),
          'mappings':list(mappings.values()),'documents':docs,
          'limitations':'Prepared only; publication, OBJ/FBX consumers and removal not qualified.'}
    (stage/'plan.json').write_text(json.dumps(plan,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
    return plan


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','inventory','stage'):
        p.add_argument('--'+name,required=True,type=Path)
    a=p.parse_args(); result=prepare(a.vault,a.inventory,a.stage)
    print(json.dumps({'state':result['state'],'textures':len(result['mappings']),
                      'materials':len(result['documents']),'uri_changes':sum(len(x['changes']) for x in result['documents'])}))
