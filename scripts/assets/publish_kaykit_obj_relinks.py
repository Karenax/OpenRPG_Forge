"""Publish texture-only OBJ material relinks with rollback and SHA guards."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import re
import uuid
import zipfile

import vault_storage as storage
from publish_model_preview_relinks import load_importer
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from retire_relinked_source_copies import active_references
from unity_shared_overlay import assert_no_shared_payload_references


def run(vault,stage,importer,apply):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    base=storage.confined(vault,vault/'normalized/kaykit/rpg-tools-bits-1.0-free/KayKit_RPGToolsBits_1.0_FREE')
    raw=(stage/'plan.json').read_bytes();plan=json.loads(raw);proof=json.loads((stage/'blender-proof.json').read_bytes());audit=json.loads((stage/'active-audit.json').read_bytes())
    if (plan.get('state')!='prepared_only' or len(plan['documents'])!=59 or len(plan['mappings'])!=4 or plan['texture_references']!=63 or
        proof.get('state')!='passed' or proof.get('models')!=4 or audit.get('unresolved_catalogs') or len(audit['archives'])!=63 or
        any(x['references'] for x in audit['archives'])):raise ValueError('stage proof differs')
    if {x['name'] for x in proof['comparisons']}!={'anvil.obj','blueprint.obj','map.obj','map_empty.obj'}:raise ValueError('sample coverage differs')
    journal=stage/'publication-journal.jsonl'
    if apply and journal.exists():raise ValueError('journal exists')
    with importer.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        rp=vault/'metadata/asset-import-registry.v1.json';sp=vault/'metadata/asset-source-support-registry.v1.json';op=vault/'metadata/unity-shared-overlay-registry.v1.json'
        rb,sb,ob=rp.read_bytes(),sp.read_bytes(),op.read_bytes()
        if storage.sha(ob)!=plan['overlay_registry_sha256']:raise ValueError('overlay registry changed')
        mappings={x['name']:x for x in plan['mappings']}
        if set(mappings)!={'tools_bits_texture.png','tools_bits_blueprint.png','tools_bits_map_empty.png','tools_bits_map.png'}:raise ValueError('texture selection differs')
        old_keys=set()
        for row in mappings.values():
            old,keep=Path(row['old']),Path(row['retained'])
            if old.parent!=base/'Assets/obj' or keep.parent!=base/'Assets/gltf' or old.name!=keep.name:raise ValueError('unsafe texture path')
            old_keys.add(old.relative_to(vault).as_posix().casefold())
            for p in (old,keep):
                f=stack.enter_context(storage.locked_source(storage.confined(vault,p),share_delete=False))
                if os.fstat(f.fileno()).st_size!=row['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:raise ValueError('texture changed')
        files=[];changes=0;archive=storage.confined(vault,Path(plan['archive']))
        with zipfile.ZipFile(archive) as z:
            for row in plan['documents']:
                path=storage.confined(vault,Path(row['path']))
                if path.parent!=base/'Assets/obj' or path.suffix.casefold()!='.mtl' or Path(row['stage_file']).name!=row['stage_file'] or Path(row['backup_file']).name!=row['backup_file']:
                    raise ValueError('unsafe material path')
                original=(stage/row['backup_file']).read_bytes();new=(stage/row['stage_file']).read_bytes()
                if storage.sha(original)!=row['old_sha256'] or storage.sha(new)!=row['new_sha256'] or z.read('KayKit_RPGToolsBits_1.0_FREE/Assets/obj/'+path.name)!=original:
                    raise ValueError('material or archive changed')
                f=stack.enter_context(storage.locked_source(path,share_delete=True))
                if hashlib.file_digest(f,'sha256').hexdigest()!=row['old_sha256']:raise ValueError('current material changed')
                expected=original.decode('utf8')
                for name in mappings:
                    pattern=r'(?m)^(map_[A-Za-z0-9_]+[ \t]+)'+re.escape(name)+r'(?=\r?$)'
                    expected,n=re.subn(pattern,lambda m:m.group(1)+'../gltf/'+name,expected);changes+=n
                if expected.encode('utf8')!=new:raise ValueError('unexpected material edit')
                old_keys.add(path.relative_to(vault).as_posix().casefold());files.append((path,original,new))
        if changes!=63 or len({str(x[0]).casefold() for x in files})!=59:raise ValueError('material coverage differs')
        active_references(vault,old_keys);assert_no_shared_payload_references(vault,old_keys)
        if rp.read_bytes()!=rb or sp.read_bytes()!=sb or op.read_bytes()!=ob or (stage/'plan.json').read_bytes()!=raw:raise ValueError('inputs changed')
        result={'state':'dry_run_passed','materials':59,'texture_references':63,'textures_removed':0}
        if not apply:return result
        txid=uuid.uuid4().hex;td=ensure_vault_directory(vault,['metadata','asset-source-support-transactions']);receipt=td/('kaykit-obj-relinks-'+txid+'.json')
        importer.atomic(receipt,{'state':'prepared','plan_sha256':storage.sha(raw),'stage':str(stage),'files_removed':0})
        changed=[];temps=[]
        try:
            for path,original,new in files:
                if path.read_bytes()!=original:raise ValueError('material changed before replace')
                token=uuid.uuid4().hex;tmp=path.parent/('.orp-'+token+'.tmp');backup=path.parent/('.orp-'+token+'.bak')
                with tmp.open('xb') as f:f.write(new);f.flush();os.fsync(f.fileno())
                temps.append(tmp)
                with journal.open('a',encoding='utf8') as log:
                    log.write(json.dumps({'target':str(path),'backup':str(backup),'replacement':str(tmp)})+'\n');log.flush();os.fsync(log.fileno())
                storage.replace_with_backup(path,tmp,backup);temps.remove(tmp);changed.append((path,backup,new))
                if path.read_bytes()!=new:raise ValueError('readback failed')
            importer.atomic(receipt,{'state':'committed','plan_sha256':storage.sha(raw),'stage':str(stage),'files_removed':0})
        except BaseException:
            stack.close()
            for path,backup,new in reversed(changed):
                if backup.exists() and path.read_bytes()==new:
                    discard=path.parent/('.orp-'+uuid.uuid4().hex+'.del');storage.replace_with_backup(path,backup,discard);discard.unlink()
            raise
        finally:
            for path in temps:
                if path.exists():path.unlink()
        stack.close()
        for _,backup,_ in changed:backup.unlink()
        return dict(result,state='published',transaction=txid)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True);p.add_argument('--stage',type=Path,required=True);p.add_argument('--importer-sha256',required=True)
    m=p.add_mutually_exclusive_group(required=True);m.add_argument('--dry-run',action='store_true');m.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(run(a.vault,a.stage,load_importer(a.importer_sha256),a.apply)))
