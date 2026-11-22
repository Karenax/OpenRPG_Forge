"""Publish verified OBJ material URI-only changes with recoverable backups."""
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
from retire_relinked_source_copies import active_references
from stage_fantasy_props_obj_relinks import PACK, ARCHIVE, ARCHIVE_SHA


def run(vault,stage,structural,blender,fbx,rollback,importer,apply):
    vault=vault.resolve(strict=True);stage=stage.resolve(strict=True)
    work=Path('E:/OpenRPG_Forge/.build/asset-conversion').resolve(strict=True)
    if stage.parent!=work or rollback.resolve(strict=False).parent!=work or (apply and rollback.exists()):
        raise ValueError('invalid working path')
    plan_raw=(stage/'plan.json').read_bytes();plan=json.loads(plan_raw)
    a=json.loads(structural.read_bytes());b=json.loads(blender.read_bytes());c=json.loads(fbx.read_bytes())
    if (len(plan['documents'])!=94 or len(plan['mappings'])!=13 or a.get('state')!='passed' or a.get('materials')!=94 or a.get('uri_changes')!=293 or
        b.get('state')!='passed' or b.get('objects')!=94 or c.get('state')!='passed' or c.get('files')!=94 or c.get('old_textures_locked')!=13):
        raise ValueError('incomplete verification')
    root=storage.confined(vault,vault/PACK);obj=storage.confined(vault,root/'Exports/OBJ')
    with importer.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        if (storage.sha((vault/'metadata/asset-import-registry.v1.json').read_bytes())!=plan['model_registry_sha256'] or
            storage.sha((vault/'metadata/asset-source-support-registry.v1.json').read_bytes())!=plan['source_registry_sha256']):
            raise ValueError('catalog changed')
        reg=json.loads((vault/'metadata/unity-shared-overlay-registry.v1.json').read_bytes());target=obj.relative_to(vault).as_posix().casefold().rstrip('/')+'/'
        for e in reg['overlays']:
            p=e['source_root'].casefold().rstrip('/')+'/'
            if target.startswith(p) or p.startswith(target):raise ValueError('overlapping overlay')
        active_references(vault,{Path(x['path']).relative_to(vault).as_posix().casefold() for x in plan['documents']})
        mappings={Path(x['old']).name.casefold():x for x in plan['mappings']}
        if len(mappings)!=13:raise ValueError('duplicate texture names')
        for row in mappings.values():
            for key in ('old','retained'):
                f=stack.enter_context(storage.locked_source(storage.confined(vault,Path(row[key])),share_delete=False))
                if os.fstat(f.fileno()).st_size!=row['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:
                    raise ValueError('texture changed')
        archive=storage.confined(vault,vault/ARCHIVE)
        with archive.open('rb') as f:
            if hashlib.file_digest(f,'sha256').hexdigest()!=ARCHIVE_SHA:raise ValueError('archive changed')
        files=[]
        with zipfile.ZipFile(archive) as z:
            names={n.casefold():n for n in z.namelist()}
            for row in plan['documents']:
                path=storage.confined(vault,Path(row['path']));src=stage/row['stage_file']
                if path.parent!=obj or path.suffix.casefold()!='.mtl' or Path(row['stage_file']).name!=row['stage_file']:
                    raise ValueError('unsafe material path')
                old,new=path.read_bytes(),src.read_bytes()
                if storage.sha(old)!=row['old_sha256'] or storage.sha(new)!=row['new_sha256']:raise ValueError('material changed')
                rel=path.relative_to(root).as_posix().casefold();matches=[n for key,n in names.items() if key==rel or key.endswith('/'+rel)]
                if len(matches)!=1 or z.read(matches[0])!=old:raise ValueError('archive material differs')
                left,right=old.splitlines(keepends=True),new.splitlines(keepends=True)
                if len(left)!=len(right):raise ValueError('line count changed')
                for change in row['changes']:
                    i=change['line'];a=change['old'].encode();b=change['new'].encode()
                    if left[i]!=a or right[i]!=b:raise ValueError('line changed')
                    name=change['old'].split()[-1];m=mappings.get(name.casefold())
                    if not m or m['sha256']!=change['texture_sha256'] or change['new'].split()[-1]!='../glTF/'+name:
                        raise ValueError('unplanned texture link')
                    right[i]=left[i]
                if left!=right:raise ValueError('non-link material modification')
                files.append((path,old,new))
        if sum(len(x['changes']) for x in plan['documents'])!=293 or (stage/'plan.json').read_bytes()!=plan_raw:
            raise ValueError('stage changed')
        if not apply:return {'state':'dry_run_passed','materials':len(files),'textures_removed':0}
        rollback.mkdir();(rollback/'plan.json').write_bytes(plan_raw)
        for i,(_,old,_) in enumerate(files):(rollback/('%03d.mtl'%i)).write_bytes(old)
        changed=[]
        try:
            for path,old,new in files:
                if path.read_bytes()!=old:raise ValueError('material changed before replacement')
                token=uuid.uuid4().hex[:10];tmp=path.with_name('.orp-'+token+'.tmp');saved=path.with_name('.orp-'+token+'.bak')
                with tmp.open('xb') as f:f.write(new);f.flush();os.fsync(f.fileno())
                with (rollback/'journal.jsonl').open('a',encoding='utf8') as j:
                    j.write(json.dumps({'target':str(path),'replacement':str(tmp),'backup':str(saved)})+'\n');j.flush();os.fsync(j.fileno())
                storage.replace_with_backup(path,tmp,saved);changed.append((path,saved,new))
                if path.read_bytes()!=new:raise ValueError('readback failed')
        except BaseException:
            for path,saved,new in reversed(changed):
                if saved.exists() and path.read_bytes()==new:
                    discard=path.with_name('.orp-'+uuid.uuid4().hex[:10]+'.del');storage.replace_with_backup(path,saved,discard);discard.unlink()
            raise
        for _,saved,_ in changed:saved.unlink()
        return {'state':'published','materials':len(changed),'textures_removed':0,'rollback':str(rollback)}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','structural','blender','fbx','rollback','output'):p.add_argument('--'+name,required=True,type=Path)
    p.add_argument('--importer-sha256',required=True);p.add_argument('--apply',action='store_true');a=p.parse_args()
    if a.output.exists():p.error('output exists')
    result=run(a.vault,a.stage,a.structural,a.blender,a.fbx,a.rollback,load_importer(a.importer_sha256),a.apply)
    a.output.write_text(json.dumps(result,indent=2)+'\n',encoding='utf8');print(json.dumps(result))
