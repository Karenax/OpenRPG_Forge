"""Publish verified glTF URI-only changes with guarded local rollback.

This changes the 16 selected glTF files but never removes a texture. Original
files are retained temporarily in a work-root rollback directory; the pinned
source archive also contains their original bytes.
"""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import uuid
import zipfile

import vault_storage as storage
from publish_model_preview_relinks import load_importer
from publish_variant_transition import exclusive_storage_lock
from verify_quaternius_hair_texture_relinks import verify


def publish(vault,stage,audit,blender_proof,fbx_proof,rollback,importer,apply=False):
    vault=vault.resolve(strict=True);stage=stage.resolve(strict=True);rollback=rollback.absolute()
    work=Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if rollback.parent.resolve(strict=True)!=work:raise ValueError('rollback must be a work-root child')
    plan_raw=(stage/'plan.json').read_bytes();plan=json.loads(plan_raw)
    if rollback.exists():
        if not rollback.is_dir() or (rollback/'plan.json').read_bytes()!=plan_raw:
            raise ValueError('existing rollback differs')
        expected={f'{i:04d}.gltf' for i in range(len(plan['documents']))}|{'plan.json'}
        if {p.name for p in rollback.iterdir()}!=expected:raise ValueError('existing rollback has unexpected files')
        for i,item in enumerate(plan['documents']):
            if storage.sha((rollback/f'{i:04d}.gltf').read_bytes())!=item['old_sha256']:
                raise ValueError('existing rollback changed')
    proof=json.loads(blender_proof.read_bytes());fbx=json.loads(fbx_proof.read_bytes())
    if (proof.get('state')!='passed' or proof.get('documents')!=len(plan['documents']) or
        {x['path'].casefold() for x in proof.get('comparisons',[])}!={x['path'].casefold() for x in plan['documents']} or
        fbx.get('state')!='passed' or fbx.get('files')!=24 or fbx.get('old_textures_locked')!=len(plan['mappings'])):
        raise ValueError('Blender validation coverage differs')
    with importer.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        result=verify(vault,stage,audit)
        if result['documents']!=16 or result['textures']!=4 or result['uri_relinks']!=16:
            raise ValueError('unexpected stage coverage')
        archive=storage.confined(vault,vault/'originals/quaternius/universal-base-characters-standard/Universal Base Characters[Standard].zip')
        base=storage.confined(vault,vault/'normalized/quaternius/universal-base-characters-standard')
        with zipfile.ZipFile(archive) as z:
            names={n.casefold():n for n in z.namelist()}
            for item in plan['documents']:
                path=storage.confined(vault,Path(item['path']));name=names.get(path.relative_to(base).as_posix().casefold())
                if not name:raise ValueError('original glTF missing from archive')
                with z.open(name) as f:
                    if hashlib.file_digest(f,'sha256').hexdigest()!=item['old_sha256']:raise ValueError('archive glTF differs')
        locked={}
        for item in plan['documents']:
            path=storage.confined(vault,Path(item['path']));locked[path]=stack.enter_context(storage.locked_source(path,share_delete=True))
            if hashlib.file_digest(locked[path],'sha256').hexdigest()!=item['old_sha256']:raise ValueError('original changed')
        for item in plan['mappings']:
            for name in ('old','retained'):
                path=storage.confined(vault,Path(item[name]));f=stack.enter_context(storage.locked_source(path,share_delete=False))
                if hashlib.file_digest(f,'sha256').hexdigest()!=item['sha256']:raise ValueError('texture changed')
        if (stage/'plan.json').read_bytes()!=plan_raw:raise ValueError('plan changed')
        if not apply:return {'state':'dry_run_passed','documents':len(locked),'textures_removed':0}
        if not rollback.exists():rollback.mkdir()
        backups={};changed=[];temporary=[];saved=[]
        try:
            for i,item in enumerate(plan['documents']):
                path=Path(item['path']);f=locked[path];f.seek(0);data=f.read()
                if storage.sha(data)!=item['old_sha256']:raise ValueError('original changed while backing up')
                backup=rollback/f'{i:04d}.gltf'
                if not backup.exists():backup.write_bytes(data)
                if backup.read_bytes()!=data:raise ValueError('rollback copy differs')
                backups[path]=backup
            if not (rollback/'plan.json').exists():(rollback/'plan.json').write_bytes(plan_raw)
            journal=rollback/'replacements.jsonl'
            if journal.exists():raise ValueError('unexpected prior replacement journal')
            for item in plan['documents']:
                path=Path(item['path']);src=(stage/item['stage_file']).read_bytes()
                if storage.sha(src)!=item['new_sha256'] or storage.sha(path.read_bytes())!=item['old_sha256']:
                    raise ValueError('file changed before replacement')
                temp=path.parent/(path.name+'.openrpg-'+uuid.uuid4().hex+'.tmp');temporary.append(temp)
                with temp.open('xb') as f:f.write(src);f.flush();os.fsync(f.fileno())
                backup_file=path.parent/(path.name+'.openrpg-original-'+uuid.uuid4().hex+'.tmp')
                with journal.open('a',encoding='utf8') as log:
                    log.write(json.dumps({'target':str(path),'replacement':str(temp),'backup':str(backup_file)})+'\n');log.flush();os.fsync(log.fileno())
                storage.replace_with_backup(path,temp,backup_file);temporary.remove(temp);saved.append(backup_file);changed.append((path,item,backup_file))
                if storage.sha(path.read_bytes())!=item['new_sha256']:raise ValueError('replacement readback failed')
            stack.close()
            for path in saved:path.unlink()
            saved.clear()
            return {'state':'published','documents':len(changed),'textures_removed':0,'rollback':str(rollback),
                    'limitations':'Four duplicate textures remain; FBX baseline has missing images; no Studio qualification.'}
        except BaseException:
            stack.close()
            for path,item,backup_file in reversed(changed):
                if path.exists() and storage.sha(path.read_bytes())==item['new_sha256']:
                    discard=path.parent/(path.name+'.openrpg-discard-'+uuid.uuid4().hex+'.tmp')
                    storage.replace_with_backup(path,backup_file,discard)
                    saved.remove(backup_file);discard.unlink()
            raise
        finally:
            for path in temporary:
                if path.exists():path.unlink()


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('vault','stage','audit','blender-proof','fbx-proof','rollback','output'):p.add_argument('--'+n,required=True,type=Path)
    p.add_argument('--importer-sha256',required=True);p.add_argument('--apply',action='store_true');a=p.parse_args()
    if a.output.exists():p.error('output exists')
    result=publish(a.vault,a.stage,a.audit,a.blender_proof,a.fbx_proof,a.rollback,load_importer(a.importer_sha256),a.apply)
    with a.output.open('x',encoding='utf8') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps(result))
