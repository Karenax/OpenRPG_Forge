"""Publish the verified Quaternius Nature glTF URI changes and overlay."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import uuid

import vault_storage as storage
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from retire_relinked_source_copies import active_references
from unity_shared_overlay import UnitySourceResolver, configured_resolver


def run(vault, stage, importer, apply):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    base = storage.confined(vault, vault/'normalized/quaternius/stylized-nature-megakit-standard-1.0')
    plan_raw = (stage/'plan.json').read_bytes(); plan = json.loads(plan_raw)
    proof = json.loads((stage/'blender-proof.json').read_bytes())
    audit = json.loads((stage/'model-audit.json').read_bytes())
    overlay_raw = (stage/'overlay-updated-stage.json').read_bytes(); new_overlay = json.loads(overlay_raw)
    documents, mappings = plan['documents'], plan['mappings']
    if (plan['state']!='prepared_only' or len(documents)!=21 or len(mappings)!=4 or plan['uri_changes']!=21 or
        proof['state']!='passed' or proof['documents']!=21 or len(proof['comparisons'])!=21 or
        audit.get('unresolved_catalogs') or any(x['references'] for x in audit['archives'])):
        raise ValueError('proof or scope mismatch')
    doc_paths={Path(x['path']).name.casefold() for x in documents}
    if len(doc_paths)!=21 or {x['name'].casefold() for x in proof['comparisons']}!=doc_paths:
        raise ValueError('proof coverage mismatch')
    root='normalized/quaternius/stylized-nature-megakit-standard-1.0/glTF'
    if new_overlay['source_root']!=root:raise ValueError('overlay root changed')
    registry=storage.confined(vault,vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        before=registry.read_bytes()
        if storage.sha(before)!=plan['overlay_registry_sha256']:raise ValueError('overlay registry changed')
        registry_doc=json.loads(before)
        indices=[i for i,e in enumerate(registry_doc['overlays']) if e['source_root']==root]
        if len(indices)!=1:raise ValueError('overlay root not unique')
        index=indices[0]; entry=registry_doc['overlays'][index]
        old_raw=storage.confined(vault,vault/entry['manifest']).read_bytes()
        if storage.sha(old_raw)!=entry['sha256']:raise ValueError('old overlay changed')
        old_overlay=json.loads(old_raw)
        old={x['logical'].casefold():x for x in old_overlay['files']}; new={x['logical'].casefold():x for x in new_overlay['files']}
        if len(old)!=len(old_overlay['files']) or set(old)!=set(new):raise ValueError('overlay coverage changed')
        if {k:v for k,v in old_overlay.items() if k not in ('files','shared_files','logical_bytes')} != {k:v for k,v in new_overlay.items() if k not in ('files','shared_files','logical_bytes')}:
            raise ValueError('overlay metadata changed')
        if new_overlay['shared_files']!=old_overlay['shared_files']+4 or new_overlay['logical_bytes']!=sum(x['bytes'] for x in new.values()):
            raise ValueError('overlay counts differ')
        texture_by_name={x['name'].casefold():x for x in mappings}; document_by_name={Path(x['path']).name.casefold():x for x in documents}
        if len(texture_by_name)!=4:raise ValueError('duplicate textures')
        handles={}; old_keys=set()
        for name,row in document_by_name.items():
            path=storage.confined(vault,Path(row['path']))
            if path.parent!=base/'glTF' or Path(row['stage_file']).name!=row['stage_file'] or Path(row['backup_file']).name!=row['backup_file']:
                raise ValueError('unsafe model path')
            prior=(stage/row['backup_file']).read_bytes(); updated=(stage/row['stage_file']).read_bytes()
            if storage.sha(prior)!=row['old_sha256'] or storage.sha(updated)!=row['new_sha256']:raise ValueError('stage changed')
            a,b=json.loads(prior),json.loads(updated)
            for image in b.get('images',[]):
                uri=image.get('uri','')
                if uri.startswith('../Textures/') and uri[len('../Textures/'):].casefold() in texture_by_name:
                    image['uri']=uri[len('../Textures/'):]
            if a!=b:raise ValueError('non URI modification')
            f=stack.enter_context(storage.locked_source(path,share_delete=True));handles[name]=f
            if hashlib.file_digest(f,'sha256').hexdigest()!=row['old_sha256']:raise ValueError('model changed')
            expected=dict(old[name],sha256=row['new_sha256'],bytes=len(updated))
            if new[name]!=expected or old[name]['sha256']!=row['old_sha256']:raise ValueError('model overlay differs')
            old_keys.add(path.relative_to(vault).as_posix().casefold())
        for name,row in texture_by_name.items():
            old_path=storage.confined(vault,Path(row['old']));kept=storage.confined(vault,Path(row['retained']))
            if old_path.parent!=base/'glTF' or kept.parent!=base/'Textures' or old_path.name!=kept.name:raise ValueError('unsafe texture path')
            for p in (old_path,kept):
                f=stack.enter_context(storage.locked_source(p,share_delete=False))
                if hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:raise ValueError('texture changed')
            if new[name]!=dict(old[name],vault_path=kept.relative_to(vault).as_posix()):raise ValueError('texture overlay differs')
        for name in set(old)-set(texture_by_name)-set(document_by_name):
            if old[name]!=new[name]:raise ValueError('unexpected overlay change')
        for e in registry_doc['overlays']:
            if e['source_root']==root:continue
            raw=storage.confined(vault,vault/e['manifest']).read_bytes()
            if storage.sha(raw)!=e['sha256']:raise ValueError('secondary overlay changed')
            if any(x['vault_path'].casefold() in old_keys for x in json.loads(raw)['files']):raise ValueError('secondary overlay references model')
        source,models=active_references(vault,old_keys)
        if (registry.read_bytes()!=before or (stage/'plan.json').read_bytes()!=plan_raw or
            (vault/'metadata/asset-source-support-registry.v1.json').read_bytes()!=source or
            (vault/'metadata/asset-import-registry.v1.json').read_bytes()!=models):raise ValueError('inputs changed')
        result={'state':'dry_run_passed','documents':21,'texture_mappings':4,'files_removed':0}
        if not apply:return result
        overlay_dir=ensure_vault_directory(vault,['metadata','unity-shared-overlays']);pin=storage.sha(overlay_raw);dest=overlay_dir/(pin+'.json')
        if dest.exists() and dest.read_bytes()!=overlay_raw:raise ValueError('overlay collision')
        if not dest.exists():
            with dest.open('xb') as f:f.write(overlay_raw);f.flush();os.fsync(f.fileno())
        txid=uuid.uuid4().hex;txdir=ensure_vault_directory(vault,['metadata','unity-shared-overlay-transactions']);tx=txdir/(txid+'.json')
        updated=dict(registry_doc,overlays=list(registry_doc['overlays']));updated['overlays'][index]={'source_root':root,'manifest':dest.relative_to(vault).as_posix(),'sha256':pin};after=importer.canonical_json(updated)
        importer.atomic_write(tx,importer.canonical_json({'state':'prepared','prior_registry':registry_doc,'prior_sha256':storage.sha(before),
            'new_registry_sha256':storage.sha(after),'stage':str(stage),'documents':documents,'files_removed':0}))
        changed=[];temps=[]
        try:
            for row in documents:
                path=Path(row['path']);data=(stage/row['stage_file']).read_bytes()
                temp=path.parent/(path.name+'.openrpg-'+uuid.uuid4().hex+'.tmp');backup=path.parent/(path.name+'.openrpg-backup-'+uuid.uuid4().hex+'.tmp')
                with temp.open('xb') as f:f.write(data);f.flush();os.fsync(f.fileno())
                temps.append(temp);storage.replace_with_backup(path,temp,backup);temps.remove(temp);changed.append((path,backup,row))
                if storage.sha(path.read_bytes())!=row['new_sha256']:raise ValueError('model readback failed')
            if registry.read_bytes()!=before:raise ValueError('registry changed before publish')
            importer.atomic_write(registry,after)
            resolver=configured_resolver(vault,base/'glTF')
            if resolver is None or storage.sha(resolver.manifest_raw)!=pin:raise ValueError('published overlay failed')
            for row in documents:
                with resolver.open_verified(Path(row['path']).name) as f:
                    if hashlib.file_digest(f,'sha256').hexdigest()!=row['new_sha256']:raise ValueError('model shared readback failed')
            importer.atomic_write(tx,importer.canonical_json({'state':'committed','prior_registry':registry_doc,'prior_sha256':storage.sha(before),
                'new_registry_sha256':storage.sha(after),'stage':str(stage),'documents':documents,'files_removed':0}))
        except BaseException:
            if registry.read_bytes()==after:importer.atomic_write(registry,before)
            stack.close()
            for path,backup,row in reversed(changed):
                if path.exists() and storage.sha(path.read_bytes())==row['new_sha256']:
                    discard=path.parent/(path.name+'.openrpg-discard-'+uuid.uuid4().hex+'.tmp')
                    storage.replace_with_backup(path,backup,discard);discard.unlink()
            raise
        finally:
            for temp in temps:
                if temp.exists():temp.unlink()
        stack.close()
        for _,backup,_ in changed:backup.unlink()
        return dict(result,state='published',transaction=txid,overlay_sha256=pin)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True);p.add_argument('--stage',type=Path,required=True)
    p.add_argument('--importer-sha256',required=True);m=p.add_mutually_exclusive_group(required=True);m.add_argument('--dry-run',action='store_true');m.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(run(a.vault,a.stage,importer_module(a.importer_sha256),a.apply)))
