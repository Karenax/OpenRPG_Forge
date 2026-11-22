"""Publish two URI-only relinks while retaining existing model corrections."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import uuid

import vault_storage as storage
from publish_model_preview_relinks import load_importer
from publish_source_support_relinks import importer_module
from publish_variant_transition import exclusive_storage_lock, ensure_vault_directory
from unity_shared_overlay import configured_resolver

PACK = Path('normalized/quaternius/universal-base-characters-standard/Universal Base Characters[Standard]')
PINS = {'T_Hair_1_BaseColor.png': 'bc7aa863bd22ab0a995cd838cceb4d3a5186ee54ee2fb0108fad85d20c057e6e',
        'T_Hair_2_BaseColor.png': 'f9f4f2fb3eeeefb0b6f0fdef38b0770fd6607640c1c680b8139dd76697e9f9b3'}


def run(vault, stage, proof, rollback, importer, apply):
    vault = vault.resolve(strict=True)
    work = Path('E:/OpenRPG_Forge/.build/asset-conversion').resolve(strict=True)
    stage = stage.resolve(strict=True)
    writer = importer_module('809f5a1c23ba2eb7381d31d6b20822ec39227ab23e3ffd7fbe91e9db067be22a')
    if stage.parent != work or rollback.resolve(strict=False).parent != work or (apply and rollback.exists()):
        raise ValueError('invalid work or rollback path')
    plan = json.loads((stage / 'plan.json').read_bytes())
    records = plan['documents']
    check = json.loads(proof.read_bytes())
    if (plan['state'] != 'prepared_only' or len(records) != 2 or check.get('state') != 'passed' or
        check.get('documents') != 2 or {x['path'].casefold() for x in records} !=
        {x['path'].casefold() for x in check['comparisons']}):
        raise ValueError('stage or proof mismatch')
    base = storage.confined(vault, vault / PACK / 'Base Characters/Godot - UE')
    with importer.locked(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        registry_path = storage.confined(vault, vault / 'metadata/unity-shared-overlay-registry.v1.json')
        registry_raw = registry_path.read_bytes()
        registry = json.loads(registry_raw)
        overlay_plan = json.loads((work / 'quaternius-basehair-coordinated-overlay-plan-20261113.json').read_bytes())
        overlay_raw = (work / 'quaternius-basehair-coordinated-overlay-20261113.json').read_bytes()
        if storage.sha(registry_raw) != overlay_plan['old_registry_sha256'] or storage.sha(overlay_raw) != overlay_plan['new_overlay_sha256']:
            raise ValueError('overlay preparation is stale')
        expected_entry = overlay_plan['old_overlay']
        target = base.relative_to(vault).as_posix().casefold().rstrip('/') + '/'
        owners = []
        for index, entry in enumerate(registry['overlays']):
            root = entry['source_root'].casefold().rstrip('/') + '/'
            if target.startswith(root) or root.startswith(target):
                owners.append((index, entry))
        if len(owners) != 1 or owners[0][1] != expected_entry:
            raise ValueError('overlapping overlay changed')
        old_overlay_raw = storage.confined(vault, vault / expected_entry['manifest']).read_bytes()
        if storage.sha(old_overlay_raw) != expected_entry['sha256']:
            raise ValueError('original overlay changed')
        old_overlay, new_overlay = json.loads(old_overlay_raw), json.loads(overlay_raw)
        old_rows = {row['logical']: row for row in old_overlay['files']}
        new_rows = {row['logical']: row for row in new_overlay['files']}
        if set(old_rows) != set(new_rows) or len(old_rows) != len(old_overlay['files']) or len(new_rows) != len(new_overlay['files']):
            raise ValueError('overlay rows changed')
        if {k:v for k,v in old_overlay.items() if k not in ('files','logical_bytes')} != {k:v for k,v in new_overlay.items() if k not in ('files','logical_bytes')}:
            raise ValueError('overlay metadata changed')
        if sum(row['bytes'] for row in new_rows.values()) != new_overlay['logical_bytes']:
            raise ValueError('overlay byte total differs')
        changed_rows = {name for name in old_rows if old_rows[name] != new_rows[name]}
        expected_changed = {Path(x['path']).name for x in records} | {'T_Hair_1_BaseColor_png.png', 'T_Hair_2_BaseColor_png.png'}
        if changed_rows != expected_changed:
            raise ValueError('unexpected changed overlay rows')
        for name in ('T_Hair_1_BaseColor_png.png', 'T_Hair_2_BaseColor_png.png'):
            a, b = old_rows[name], new_rows[name]
            canonical = name.replace('_png.png', '.png')
            if ({k:v for k,v in a.items() if k != 'vault_path'} != {k:v for k,v in b.items() if k != 'vault_path'} or
                b['vault_path'] != (PACK / 'Hairstyles/Textures' / canonical).as_posix()):
                raise ValueError('unexpected texture alias')
        affected = {(base / name).relative_to(vault).as_posix().casefold() for name in expected_changed if name.endswith('.gltf')}
        for index, entry in enumerate(registry['overlays']):
            raw = storage.confined(vault, vault / entry['manifest']).read_bytes()
            if storage.sha(raw) != entry['sha256']:
                raise ValueError('registered overlay changed')
            if index != owners[0][0] and any(row['vault_path'].casefold() in affected for row in json.loads(raw)['files']):
                raise ValueError('another overlay references a model')
        for name, pin in PINS.items():
            for path in (base / name, vault / PACK / 'Hairstyles/Textures' / name):
                f = stack.enter_context(storage.locked_source(storage.confined(vault, path), share_delete=False))
                if hashlib.file_digest(f, 'sha256').hexdigest() != pin:
                    raise ValueError('texture changed')
        staged = []
        for item in records:
            path = storage.confined(vault, Path(item['path']))
            src = Path(item['stage']).resolve(strict=True)
            if path.parent != base or path.name not in ('Superhero_Female_FullBody.gltf', 'Superhero_Male_FullBody.gltf') or src.parent != stage or src.name != path.name:
                raise ValueError('unexpected path')
            raw, new = path.read_bytes(), src.read_bytes()
            if storage.sha(raw) != item['old_sha256'] or storage.sha(new) != item['new_sha256'] or len(item['changes']) != 1:
                raise ValueError('content changed')
            olddoc, newdoc = json.loads(raw), json.loads(new)
            c = item['changes'][0]; name = c['old']; index = c['index']
            if (name not in PINS or c['new'] != '../../Hairstyles/Textures/' + name or
                olddoc['images'][index]['uri'] != name or newdoc['images'][index]['uri'] != c['new']):
                raise ValueError('unexpected image URI')
            newdoc['images'][index]['uri'] = name
            if newdoc != olddoc:
                raise ValueError('existing correction would change')
            a, b = old_rows[path.name], new_rows[path.name]
            if (a['sha256'] != storage.sha(raw) or b['sha256'] != storage.sha(new) or b['bytes'] != len(new) or
                {k:v for k,v in a.items() if k not in ('sha256','bytes')} != {k:v for k,v in b.items() if k not in ('sha256','bytes')}):
                raise ValueError('model overlay pins differ')
            staged.append((path, raw, new))
        if not apply:
            return {'state': 'dry_run_passed', 'documents': len(staged)}
        rollback.mkdir()
        (rollback / 'registry-before.json').write_bytes(registry_raw)
        for path, raw, _ in staged:
            (rollback / path.name).write_bytes(raw)
        overlay_home = ensure_vault_directory(vault, ['metadata', 'unity-shared-overlays'])
        overlay_path = overlay_home / (storage.sha(overlay_raw) + '.json')
        if overlay_path.exists() and overlay_path.read_bytes() != overlay_raw:
            raise ValueError('overlay collision')
        if not overlay_path.exists():
            with overlay_path.open('xb') as f:
                f.write(overlay_raw); f.flush(); os.fsync(f.fileno())
        updated = dict(registry, overlays=list(registry['overlays']))
        updated['overlays'][owners[0][0]] = {'source_root': expected_entry['source_root'],
            'manifest': overlay_path.relative_to(vault).as_posix(), 'sha256': storage.sha(overlay_raw)}
        new_registry = writer.canonical_json(updated)
        transaction_dir = ensure_vault_directory(vault, ['metadata', 'unity-shared-overlay-transactions'])
        txid = uuid.uuid4().hex
        writer.atomic_write(transaction_dir / (txid + '.json'), writer.canonical_json({
            'state':'prepared', 'prior_registry':registry, 'prior_sha256':storage.sha(registry_raw),
            'new_registry_sha256':storage.sha(new_registry), 'rollback':str(rollback),
            'model_sha256_before':{p.name:storage.sha(raw) for p,raw,_ in staged},
            'model_sha256_after':{p.name:storage.sha(new) for p,_,new in staged}}))
        changed = []
        registry_changed = False
        try:
            for path, raw, new in staged:
                if path.read_bytes() != raw:
                    raise ValueError('target changed')
                tmp = path.with_name(path.name + '.openrpg-' + uuid.uuid4().hex + '.tmp')
                saved = path.with_name(path.name + '.openrpg-original-' + uuid.uuid4().hex + '.tmp')
                with tmp.open('xb') as f:
                    f.write(new); f.flush(); os.fsync(f.fileno())
                with (rollback / 'journal.jsonl').open('a', encoding='utf8') as f:
                    f.write(json.dumps({'target': str(path), 'replacement': str(tmp), 'backup': str(saved)}) + '\n')
                    f.flush(); os.fsync(f.fileno())
                storage.replace_with_backup(path, tmp, saved)
                changed.append((path, saved, new))
                if path.read_bytes() != new:
                    raise ValueError('readback failed')
            if registry_path.read_bytes() != registry_raw:
                raise ValueError('registry changed during transaction')
            writer.atomic_write(registry_path, new_registry)
            registry_changed = True
            if registry_path.read_bytes() != new_registry:
                raise ValueError('registry readback failed')
            resolver = configured_resolver(vault, base)
            if resolver is None or storage.sha(resolver.manifest_raw) != storage.sha(overlay_raw):
                raise ValueError('published overlay differs')
            for logical in sorted(expected_changed):
                resolver.resolve(logical)
        except BaseException:
            if registry_changed and registry_path.read_bytes() == new_registry:
                writer.atomic_write(registry_path, registry_raw)
            for path, saved, new in reversed(changed):
                if saved.exists() and path.read_bytes() == new:
                    discard = path.with_name(path.name + '.openrpg-discard-' + uuid.uuid4().hex + '.tmp')
                    storage.replace_with_backup(path, saved, discard); discard.unlink()
            raise
        for _, saved, _ in changed:
            saved.unlink()
        return {'state': 'published', 'documents': len(changed), 'rollback': str(rollback), 'transaction':txid, 'textures_removed': 0}


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'stage', 'proof', 'rollback', 'output'):
        p.add_argument('--' + name, type=Path, required=True)
    p.add_argument('--importer-sha256', required=True)
    p.add_argument('--apply', action='store_true')
    a = p.parse_args()
    if a.output.exists():
        p.error('output exists')
    result = run(a.vault, a.stage, a.proof, a.rollback, load_importer(a.importer_sha256), a.apply)
    a.output.write_text(json.dumps(result, indent=2) + '\n', encoding='utf8')
    print(json.dumps(result))
