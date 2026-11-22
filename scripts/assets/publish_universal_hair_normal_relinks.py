"""Coordinate URI-only hair glTF updates with their pinned overlays."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import urllib.parse
import uuid

import vault_storage as storage
from publish_model_preview_relinks import load_importer
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from retire_relinked_source_copies import active_references
from unity_shared_overlay import configured_resolver


def run(vault,stage,blender,fbx,rollback,importer,apply):
    vault=vault.resolve(strict=True);stage=stage.resolve(strict=True)
    work=Path('E:/OpenRPG_Forge/.build/asset-conversion').resolve(strict=True)
    if stage.parent!=work or rollback.resolve(strict=False).parent!=work or (apply and rollback.exists()):raise ValueError('invalid work paths')
    raw=(stage/'plan.json').read_bytes();plan=json.loads(raw);overlay_plan=json.loads((stage/'overlays-plan.json').read_bytes())
    b=json.loads(blender.read_bytes());f=json.loads(fbx.read_bytes());records=plan['documents'];maps=plan['mappings']
    if (plan['state']!='prepared_only' or len(records)!=16 or len(maps)!=4 or b.get('state')!='passed' or b.get('documents')!=16 or
        {x['path'].casefold() for x in b.get('comparisons',[])}!={x['path'].casefold() for x in records} or
        f.get('state')!='passed' or f.get('files')!=26 or f.get('old_textures_locked')!=4):raise ValueError('verification incomplete')
    writer=importer_module('809f5a1c23ba2eb7381d31d6b20822ec39227ab23e3ffd7fbe91e9db067be22a')
    with importer.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        model=(vault/'metadata/asset-import-registry.v1.json').read_bytes();source=(vault/'metadata/asset-source-support-registry.v1.json').read_bytes()
        regpath=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json');regraw=regpath.read_bytes();reg=json.loads(regraw)
        if (storage.sha(model)!=plan['model_registry_sha256'] or storage.sha(source)!=plan['source_registry_sha256'] or
            storage.sha(regraw)!=plan['overlay_registry_sha256'] or storage.sha(regraw)!=overlay_plan['registry_sha256']):raise ValueError('registry changed')
        active_references(vault,{Path(x['path']).relative_to(vault).as_posix().casefold() for x in records})
        lookup={str(Path(x['path'])).casefold():x for x in records};changes=[];owners=[]
        if len(lookup)!=16 or len(overlay_plan['overlays'])!=2:raise ValueError('invalid stage coverage')
        for record in overlay_plan['overlays']:
            entry=record['old'];indices=[i for i,x in enumerate(reg['overlays']) if x==entry]
            if len(indices)!=1:raise ValueError('overlay changed')
            oldraw=storage.confined(vault,vault/entry['manifest']).read_bytes();newraw=(stage/record['staged_file']).read_bytes()
            if storage.sha(oldraw)!=entry['sha256'] or storage.sha(newraw)!=record['new_sha256']:raise ValueError('overlay bytes changed')
            a,bdoc=json.loads(oldraw),json.loads(newraw)
            if {k:v for k,v in a.items() if k not in ('files','logical_bytes')}!={k:v for k,v in bdoc.items() if k not in ('files','logical_bytes')} or len(a['files'])!=len(bdoc['files']):raise ValueError('overlay metadata changed')
            count=0
            for x,y in zip(a['files'],bdoc['files']):
                if x==y:continue
                path=str(vault/entry['source_root']/x['logical']).casefold();modelrow=lookup.get(path)
                if (not modelrow or x['sha256']!=modelrow['old_sha256'] or y['sha256']!=modelrow['new_sha256'] or
                    y['bytes']!=len((stage/modelrow['stage_file']).read_bytes()) or
                    {k:v for k,v in x.items() if k not in ('sha256','bytes')}!={k:v for k,v in y.items() if k not in ('sha256','bytes')}):raise ValueError('unexpected overlay difference')
                count+=1
            if count!=8 or sum(x['bytes'] for x in bdoc['files'])!=bdoc['logical_bytes']:raise ValueError('overlay coverage differs')
            owners.append((indices[0],entry,record,newraw))
        target_models={Path(x['path']).relative_to(vault).as_posix().casefold() for x in records}
        target_textures={Path(x['old']).relative_to(vault).as_posix().casefold() for x in maps}
        for i,e in enumerate(reg['overlays']):
            eraw=storage.confined(vault,vault/e['manifest']).read_bytes()
            if storage.sha(eraw)!=e['sha256']:raise ValueError('registered overlay changed')
            if i not in {x[0] for x in owners} and any(x['vault_path'].casefold() in target_models|target_textures for x in json.loads(eraw)['files']):raise ValueError('another overlay uses a target')
        for m in maps:
            for k in ('old','retained'):
                h=stack.enter_context(storage.locked_source(storage.confined(vault,Path(m[k])),share_delete=False))
                if os.fstat(h.fileno()).st_size!=m['bytes'] or hashlib.file_digest(h,'sha256').hexdigest()!=m['sha256']:raise ValueError('texture changed')
        for item in records:
            path=storage.confined(vault,Path(item['path']));old=path.read_bytes();new=(stage/item['stage_file']).read_bytes()
            if storage.sha(old)!=item['old_sha256'] or storage.sha(new)!=item['new_sha256'] or len(item['changes'])!=1:raise ValueError('model changed')
            a,bdoc=json.loads(old),json.loads(new)
            for c in item['changes']:
                i=c['index'];olduri=c['old'];newuri=c['new'];before=(path.parent/urllib.parse.unquote(olduri)).resolve(strict=True);after=(path.parent/urllib.parse.unquote(newuri)).resolve(strict=True)
                if (a['images'][i]['uri']!=olduri or bdoc['images'][i]['uri']!=newuri or
                    len([m for m in maps if Path(m['old'])==before and Path(m['retained'])==after and m['sha256']==c['sha256']])!=1):raise ValueError('unplanned image URI')
                bdoc['images'][i]['uri']=olduri
            if a!=bdoc:raise ValueError('non-URI change')
            changes.append((path,old,new))
        if (stage/'plan.json').read_bytes()!=raw:raise ValueError('stage changed')
        if not apply:return {'state':'dry_run_passed','models':16,'overlays':2,'textures_removed':0}
        rollback.mkdir();(rollback/'plan.json').write_bytes(raw);(rollback/'registry-before.json').write_bytes(regraw)
        for i,(_,old,_) in enumerate(changes):(rollback/('%03d.gltf'%i)).write_bytes(old)
        home=ensure_vault_directory(vault,['metadata','unity-shared-overlays']);updated=dict(reg,overlays=list(reg['overlays']))
        for index,entry,record,newraw in owners:
            dest=home/(record['new_sha256']+'.json')
            if dest.exists() and dest.read_bytes()!=newraw:raise ValueError('overlay collision')
            if not dest.exists():
                with dest.open('xb') as h:h.write(newraw);h.flush();os.fsync(h.fileno())
            updated['overlays'][index]={'source_root':entry['source_root'],'manifest':dest.relative_to(vault).as_posix(),'sha256':record['new_sha256']}
        newreg=writer.canonical_json(updated);txid=uuid.uuid4().hex;tx=ensure_vault_directory(vault,['metadata','unity-shared-overlay-transactions'])/(txid+'.json')
        writer.atomic_write(tx,writer.canonical_json({'state':'prepared','prior_registry':reg,'prior_sha256':storage.sha(regraw),'new_registry_sha256':storage.sha(newreg),'rollback':str(rollback),'models_before':{str(p):storage.sha(old) for p,old,_ in changes}}))
        changed=[];published=False
        try:
            for path,old,new in changes:
                if path.read_bytes()!=old:raise ValueError('model changed')
                token=uuid.uuid4().hex[:10];tmp=path.with_name('.orp-'+token+'.tmp');saved=path.with_name('.orp-'+token+'.bak')
                with tmp.open('xb') as h:h.write(new);h.flush();os.fsync(h.fileno())
                with (rollback/'journal.jsonl').open('a',encoding='utf8') as j:j.write(json.dumps({'target':str(path),'replacement':str(tmp),'backup':str(saved)})+'\n');j.flush();os.fsync(j.fileno())
                storage.replace_with_backup(path,tmp,saved);changed.append((path,saved,new))
                if path.read_bytes()!=new:raise ValueError('model readback failed')
            if regpath.read_bytes()!=regraw:raise ValueError('registry changed')
            writer.atomic_write(regpath,newreg);published=True
            for _,entry,record,_ in owners:
                resolver=configured_resolver(vault,vault/entry['source_root'])
                if resolver is None or storage.sha(resolver.manifest_raw)!=record['new_sha256']:raise ValueError('overlay readback failed')
                for path,_,_ in changes:
                    if path.is_relative_to(vault/entry['source_root']):resolver.resolve_absolute(path)
            if regpath.read_bytes()!=newreg:raise ValueError('registry readback failed')
        except BaseException:
            if published and regpath.read_bytes()==newreg:writer.atomic_write(regpath,regraw)
            for path,saved,new in reversed(changed):
                if saved.exists() and path.read_bytes()==new:
                    discard=path.with_name('.orp-'+uuid.uuid4().hex[:10]+'.del');storage.replace_with_backup(path,saved,discard);discard.unlink()
            raise
        for _,saved,_ in changed:saved.unlink()
        return {'state':'published','models':len(changed),'overlays':2,'transaction':txid,'rollback':str(rollback),'textures_removed':0}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','blender','fbx','rollback','output'):p.add_argument('--'+name,required=True,type=Path)
    p.add_argument('--importer-sha256',required=True);p.add_argument('--apply',action='store_true');a=p.parse_args()
    if a.output.exists():p.error('output exists')
    result=run(a.vault,a.stage,a.blender,a.fbx,a.rollback,load_importer(a.importer_sha256),a.apply)
    a.output.write_text(json.dumps(result,indent=2)+'\n',encoding='utf8');print(json.dumps(result))
