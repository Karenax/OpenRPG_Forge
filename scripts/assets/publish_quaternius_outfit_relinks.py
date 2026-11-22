"""Publish the checked URI-only outfit glTF changes with recoverable rollback."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import urllib.parse
import uuid
import zipfile

import vault_storage as storage
from publish_model_preview_relinks import load_importer
from publish_variant_transition import exclusive_storage_lock
from retire_relinked_source_copies import active_references
from stage_quaternius_outfit_relinks import PACK, ARCHIVE, ARCHIVE_SHA, digest


def run(vault, stage, structural, blender, fbx, rollback, importer, apply):
    vault = vault.resolve(strict=True); stage = stage.resolve(strict=True)
    work = Path('E:/OpenRPG_Forge/.build/asset-conversion').resolve(strict=True)
    if stage.parent != work or rollback.resolve(strict=False).parent != work or (apply and rollback.exists()):
        raise ValueError('invalid work or rollback path')
    raw_plan = (stage/'plan.json').read_bytes(); plan = json.loads(raw_plan)
    structure = json.loads(structural.read_bytes()); visual = json.loads(blender.read_bytes()); other = json.loads(fbx.read_bytes())
    records = plan['documents']; mappings = plan['mappings']
    if (plan.get('state') != 'prepared_only' or len(records) != 24 or len(mappings) != 24 or
        structure.get('state') != 'passed' or structure.get('documents') != 24 or structure.get('uri_changes') != 90 or
        visual.get('state') != 'passed' or visual.get('documents') != 24 or
        {x['path'].casefold() for x in visual.get('comparisons', [])} != {x['path'].casefold() for x in records} or
        other.get('state') != 'passed' or other.get('files') != 24 or other.get('old_textures_locked') != 24):
        raise ValueError('incomplete staged checks')
    root = storage.confined(vault, vault/PACK)
    with importer.locked(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        modelptr = vault/'metadata/asset-import-registry.v1.json'; sourceptr = vault/'metadata/asset-source-support-registry.v1.json'
        if storage.sha(modelptr.read_bytes()) != plan['model_registry_sha256'] or storage.sha(sourceptr.read_bytes()) != plan['source_registry_sha256']:
            raise ValueError('active catalog changed')
        overlay_registry = json.loads((vault/'metadata/unity-shared-overlay-registry.v1.json').read_bytes())
        target = root.relative_to(vault).as_posix().casefold().rstrip('/')+'/'
        for entry in overlay_registry['overlays']:
            other_root = entry['source_root'].casefold().rstrip('/')+'/'
            if target.startswith(other_root) or other_root.startswith(target):
                raise ValueError('an overlay pins the package; coordinated update required')
        active_references(vault, {Path(r['path']).relative_to(vault).as_posix().casefold() for r in records})
        for row in mappings:
            for key in ('old','retained'):
                f = stack.enter_context(storage.locked_source(storage.confined(vault, Path(row[key])), share_delete=False))
                if os.fstat(f.fileno()).st_size != row['bytes'] or hashlib.file_digest(f,'sha256').hexdigest() != row['sha256']:
                    raise ValueError('texture changed')
        archive = storage.confined(vault,vault/ARCHIVE)
        if digest(archive)[0] != ARCHIVE_SHA:
            raise ValueError('archive changed')
        pairs = []
        with zipfile.ZipFile(archive) as z:
            names = {n.casefold():n for n in z.namelist()}
            for record in records:
                path = storage.confined(vault,Path(record['path']))
                if not path.is_relative_to(root) or path.suffix.casefold() != '.gltf' or Path(record['stage_file']).name != record['stage_file']:
                    raise ValueError('unsafe model path')
                old = path.read_bytes(); new = (stage/record['stage_file']).read_bytes()
                if storage.sha(old) != record['old_sha256'] or storage.sha(new) != record['new_sha256']:
                    raise ValueError('model changed')
                name = names.get(path.relative_to(root).as_posix().casefold())
                if not name or z.read(name) != old:
                    raise ValueError('archive model differs')
                a, b = json.loads(old), json.loads(new)
                for change in record['changes']:
                    i = change['index']; olduri = change['old']; newuri = change['new']
                    if a['images'][i]['uri'] != olduri or b['images'][i]['uri'] != newuri:
                        raise ValueError('image URI changed')
                    before = (path.parent/urllib.parse.unquote(olduri)).resolve(strict=True)
                    after = (path.parent/urllib.parse.unquote(newuri)).resolve(strict=True)
                    matches = [m for m in mappings if Path(m['old']) == before and Path(m['retained']) == after and m['sha256'] == change['sha256']]
                    if len(matches) != 1:
                        raise ValueError('unexpected texture mapping')
                    b['images'][i]['uri'] = olduri
                if a != b:
                    raise ValueError('non-URI model modification')
                pairs.append((path, old, new))
        if (stage/'plan.json').read_bytes() != raw_plan:
            raise ValueError('stage changed')
        if not apply:
            return {'state':'dry_run_passed', 'models':len(pairs), 'textures_removed':0}
        rollback.mkdir(); (rollback/'plan.json').write_bytes(raw_plan)
        for i,(_,old,_) in enumerate(pairs):
            (rollback/('%03d.gltf'%i)).write_bytes(old)
        changed = []
        try:
            for path,old,new in pairs:
                if path.read_bytes() != old:
                    raise ValueError('model changed before replacement')
                token = uuid.uuid4().hex[:10]; tmp = path.with_name('.orp-'+token+'.tmp'); saved = path.with_name('.orp-'+token+'.bak')
                with tmp.open('xb') as f:
                    f.write(new); f.flush(); os.fsync(f.fileno())
                with (rollback/'journal.jsonl').open('a', encoding='utf8') as j:
                    j.write(json.dumps({'target':str(path),'replacement':str(tmp),'backup':str(saved)})+'\n'); j.flush(); os.fsync(j.fileno())
                storage.replace_with_backup(path,tmp,saved); changed.append((path,saved,new))
                if path.read_bytes() != new:
                    raise ValueError('replacement readback failed')
        except BaseException:
            for path,saved,new in reversed(changed):
                if saved.exists() and path.read_bytes() == new:
                    discard = path.with_name('.orp-'+uuid.uuid4().hex[:10]+'.del')
                    storage.replace_with_backup(path,saved,discard); discard.unlink()
            raise
        for _,saved,_ in changed:
            saved.unlink()
        return {'state':'published', 'models':len(changed), 'textures_removed':0, 'rollback':str(rollback)}


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','structural','blender','fbx','rollback','output'):
        p.add_argument('--'+name,required=True,type=Path)
    p.add_argument('--importer-sha256',required=True); p.add_argument('--apply',action='store_true')
    a=p.parse_args()
    if a.output.exists():p.error('output exists')
    result=run(a.vault,a.stage,a.structural,a.blender,a.fbx,a.rollback,load_importer(a.importer_sha256),a.apply)
    a.output.write_text(json.dumps(result,indent=2)+'\n',encoding='utf8');print(json.dumps(result))
