"""Retire four shared Quaternius textures after glTF URI publication."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import shutil
import urllib.parse
import uuid

import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from retire_relinked_source_copies import active_references
from unity_shared_overlay import assert_no_shared_payload_references, configured_resolver


def run(vault,stage,journal,importer,apply):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    base=storage.confined(vault,vault/'normalized/quaternius/stylized-nature-megakit-standard-1.0')
    raw=(stage/'plan.json').read_bytes();plan=json.loads(raw);overlay_raw=(stage/'overlay-updated-stage.json').read_bytes()
    rows=plan['mappings'];docs=plan['documents']
    if plan['state']!='prepared_only' or len(rows)!=4 or len(docs)!=21:raise ValueError('invalid plan')
    if apply and journal.exists():raise ValueError('journal exists')
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        old_paths=[]
        for row in rows:
            old=storage.confined(vault,Path(row['old']));keep=storage.confined(vault,Path(row['retained']))
            if old.parent!=base/'glTF' or keep.parent!=base/'Textures' or old.name!=keep.name or not storage.valid_hex(row['sha256'],64):raise ValueError('unsafe mapping')
            old_paths.append(old.relative_to(vault).as_posix())
        if len({x.casefold() for x in old_paths})!=4:raise ValueError('duplicate mapping')
        source,models=active_references(vault,{x.casefold() for x in old_paths})
        assert_no_shared_payload_references(vault,old_paths)
        resolver=configured_resolver(vault,base/'glTF')
        if resolver is None or storage.sha(resolver.manifest_raw)!=storage.sha(overlay_raw):raise ValueError('published overlay changed')
        for row in docs:
            path=storage.confined(vault,Path(row['path']))
            if path.parent!=base/'glTF' or storage.sha(path.read_bytes())!=row['new_sha256']:raise ValueError('published model changed')
        names={Path(r['old']).name.casefold() for r in rows}; count=0
        for p in (base/'glTF').glob('*.gltf'):
            data=json.loads(p.read_bytes());count+=1
            for image in data.get('images',[]):
                uri=image.get('uri','')
                if uri and not uri.startswith('data:'):
                    resolved=(p.parent/urllib.parse.unquote(uri)).resolve(strict=False)
                    if resolved.parent==p.parent and resolved.name.casefold() in names:raise ValueError('model references old texture')
                    if not resolved.is_file():raise ValueError('model image missing')
        if count!=68:raise ValueError('unexpected model set')
        handles=[]
        for row in rows:
            old=storage.confined(vault,Path(row['old']));keep=storage.confined(vault,Path(row['retained']))
            h=stack.enter_context(ExclusiveSource(old));f=stack.enter_context(storage.locked_source(keep,share_delete=False))
            if h.sha256()!=row['sha256'] or hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:raise ValueError('texture changed')
            with resolver.open_verified(old.name) as shared:
                if hashlib.file_digest(shared,'sha256').hexdigest()!=row['sha256']:raise ValueError('shared image differs')
            handles.append(h)
        if ((stage/'plan.json').read_bytes()!=raw or (vault/'metadata/asset-source-support-registry.v1.json').read_bytes()!=source or
            (vault/'metadata/asset-import-registry.v1.json').read_bytes()!=models):raise ValueError('inputs changed')
        result={'state':'dry_run_passed','files':4,'models_checked':count,'logical_bytes':sum(Path(r['old']).stat().st_size for r in rows)}
        if not apply:return result
        txdir=ensure_vault_directory(vault,['metadata','asset-source-support-transactions']);recovery=txdir/('nature-texture-recovery-'+uuid.uuid4().hex+'.json')
        importer.atomic_write(recovery,importer.canonical_json({'state':'prepared','rows':rows,'overlay_sha256':storage.sha(overlay_raw)}));before=shutil.disk_usage(vault).free
        with journal.open('x',encoding='utf8') as log:
            for row,h in zip(rows,handles):
                log.write(json.dumps({'state':'verified','old':row['old']})+'\n');log.flush();os.fsync(log.fileno());h.mark_delete()
                log.write(json.dumps({'state':'marked_delete','old':row['old']})+'\n');log.flush();os.fsync(log.fileno())
    for row in rows:
        if Path(row['old']).exists():raise ValueError('old copy remains')
        with resolver.open_verified(Path(row['old']).name) as f:
            if hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:raise ValueError('shared image failed')
    return dict(result,state='removed_verified',recovery=str(recovery),free_delta_observed=shutil.disk_usage(vault).free-before)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True);p.add_argument('--stage',type=Path,required=True);p.add_argument('--journal',type=Path,required=True);p.add_argument('--importer-sha256',required=True)
    m=p.add_mutually_exclusive_group(required=True);m.add_argument('--dry-run',action='store_true');m.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(run(a.vault,a.stage,a.journal,importer_module(a.importer_sha256),a.apply)))
