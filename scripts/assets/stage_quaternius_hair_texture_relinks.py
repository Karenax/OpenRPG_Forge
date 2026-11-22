"""Prepare lossless glTF URI relinks for Quaternius hair texture duplicates.

This stages changes outside the Vault and never modifies or removes assets.
FBX and all other source formats are intentionally outside its coverage.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
from urllib.parse import quote, unquote

import vault_storage as storage

ARCHIVE_SHA = 'fdbf1804c90dfc1ea03e992bff7da2dfd1a79318e13270a660180f9308455f40'
ROOT = Path('normalized/quaternius/universal-base-characters-standard/Universal Base Characters[Standard]')
FOLDERS = (Path('Hairstyles/Origin at 0/glTF (Godot)'),
           Path('Hairstyles/Rigged to Head Bone/glTF (Godot -Unreal)'))
TEXTURES = ('T_Hair_1_BaseColor.png', 'T_Hair_2_BaseColor.png')


def sha(path):
    with storage.locked_source(path, share_delete=False) as f:
        before=os.fstat(f.fileno()); result=hashlib.file_digest(f,'sha256').hexdigest(); after=os.fstat(f.fileno())
    if (before.st_size,before.st_mtime_ns)!=(after.st_size,after.st_mtime_ns):
        raise ValueError('source changed while reading')
    return result,before.st_size


def prepare(vault,stage):
    vault=vault.resolve(strict=True);root=storage.confined(vault,vault/ROOT)
    if stage.exists():raise ValueError('stage already exists')
    archive=storage.confined(vault,vault/'originals/quaternius/universal-base-characters-standard/Universal Base Characters[Standard].zip')
    if sha(archive)[0]!=ARCHIVE_SHA:raise ValueError('source archive differs')
    registry=storage.confined(vault,vault/'metadata/asset-import-registry.v1.json');before=registry.read_bytes()
    mappings=[];changes=[];documents=[]
    for folder in FOLDERS:
        directory=storage.confined(vault,root/folder)
        for name in TEXTURES:
            old=storage.confined(vault,directory/name);keep=storage.confined(vault,root/'Hairstyles/Textures'/name)
            pin,size=sha(old)
            if sha(keep)!=(pin,size):raise ValueError('texture copies differ')
            mappings.append({'old':str(old),'retained':str(keep),'sha256':pin,'bytes':size})
        for gltf in sorted(directory.glob('*.gltf')):
            gltf=storage.confined(vault,gltf);raw=gltf.read_bytes();doc=json.loads(raw.decode('utf-8-sig')); changed=[]
            for image in doc.get('images',[]):
                uri=image.get('uri')
                if not isinstance(uri,str) or uri.startswith('data:'):continue
                decoded=unquote(uri)
                if decoded not in TEXTURES:continue
                old=storage.confined(vault,directory/decoded);keep=storage.confined(vault,root/'Hairstyles/Textures'/decoded)
                relative=Path(os.path.relpath(keep,directory)).as_posix()
                image['uri']=quote(relative,safe='/.-_')
                if storage.confined(vault,(directory/unquote(image['uri'])).resolve(strict=True))!=keep:
                    raise ValueError('rewritten URI does not resolve')
                changed.append({'old':uri,'new':image['uri'],'texture_sha256':sha(old)[0]})
            if changed:
                encoded=(json.dumps(doc,ensure_ascii=False,indent=2)+'\n').encode('utf8')
                documents.append((gltf,raw,encoded,changed))
    if len(mappings)!=4 or not documents:raise ValueError('unexpected texture coverage')
    if registry.read_bytes()!=before:raise ValueError('registry changed')
    stage.mkdir();records=[]
    for i,(path,raw,new,changed) in enumerate(documents):
        if path.read_bytes()!=raw:raise ValueError('glTF changed before staging')
        file=f'gltf-{i:04d}.json';(stage/file).write_bytes(new)
        records.append({'path':str(path),'old_sha256':storage.sha(raw),'new_sha256':storage.sha(new),
                        'stage_file':file,'changes':changed})
    plan={'schema':'openrpg.quaternius-hair-texture-relink-stage.v1','state':'prepared_only',
          'registry_sha256':storage.sha(before),'archive_sha256':ARCHIVE_SHA,'mappings':mappings,'documents':records,
          'limitations':'Staged only; FBX/other consumers, active catalog use, publication and deletion not qualified.'}
    (stage/'plan.json').write_text(json.dumps(plan,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
    return plan


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',required=True,type=Path);p.add_argument('--stage',required=True,type=Path)
    a=p.parse_args();work=Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if a.stage.resolve(strict=False).parent!=work:p.error('stage must be a new direct work-root child')
    result=prepare(a.vault,a.stage)
    print(json.dumps({'state':result['state'],'textures':len(result['mappings']),'gltf_documents':len(result['documents'])}))
