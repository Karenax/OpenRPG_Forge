"""Publish the five independently staged bark URI relinks, with rollback."""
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
from stage_quaternius_bark_relinks import ARCHIVE, ARCHIVE_SHA, KEEP, OLD, ROOT, TEXTURE_SHA


def run(vault, stage, proof, rollback, importer, apply):
    vault = vault.resolve(strict=True)
    work = Path('E:/OpenRPG_Forge/.build/asset-conversion').resolve(strict=True)
    stage = stage.resolve(strict=True)
    if stage.parent != work or rollback.resolve(strict=False).parent != work:
        raise ValueError('paths must be direct children of work root')
    if apply and rollback.exists():
        raise ValueError('rollback already exists')
    plan = json.loads((stage / 'plan.json').read_bytes())
    records = plan['documents']
    results = json.loads(proof.read_bytes())
    if (plan['state'] != 'prepared_only' or len(records) != 5 or
            results.get('state') != 'passed' or results.get('documents') != 5 or
            {x['path'].casefold() for x in records} != {x['path'].casefold() for x in results['comparisons']}):
        raise ValueError('invalid stage or Blender proof')
    base = storage.confined(vault, vault / ROOT / 'glTF')
    with importer.locked(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        for name in (OLD, KEEP):
            f = stack.enter_context(storage.locked_source(storage.confined(vault, base / name), share_delete=False))
            if hashlib.file_digest(f, 'sha256').hexdigest() != TEXTURE_SHA:
                raise ValueError('texture changed')
        archive = storage.confined(vault, vault / ARCHIVE)
        af = stack.enter_context(storage.locked_source(archive, share_delete=False))
        if hashlib.file_digest(af, 'sha256').hexdigest() != ARCHIVE_SHA:
            raise ValueError('archive changed')
        af.seek(0)
        staged = []
        with zipfile.ZipFile(af) as z:
            for item in records:
                path = storage.confined(vault, Path(item['path']))
                if path.parent != base or not path.name.startswith('TwistedTree_') or path.suffix != '.gltf':
                    raise ValueError('unexpected target')
                new = Path(item['stage']).resolve(strict=True)
                if new.parent != stage or new.name != path.name:
                    raise ValueError('unexpected staged file')
                raw = path.read_bytes(); updated = new.read_bytes()
                if (storage.sha(raw) != item['old_sha256'] or storage.sha(updated) != item['new_sha256'] or
                        z.read('glTF/' + path.name) != raw):
                    raise ValueError('file or archive mismatch')
                original = json.loads(raw); changed = json.loads(updated)
                for i in item['image_indices']:
                    if original['images'][i]['uri'] != OLD or changed['images'][i]['uri'] != KEEP:
                        raise ValueError('unexpected URI')
                    changed['images'][i]['uri'] = OLD
                if changed != original:
                    raise ValueError('non-URI modification')
                staged.append((path, raw, updated))
        if not apply:
            return {'state': 'dry_run_passed', 'documents': len(staged)}
        rollback.mkdir()
        for path, raw, _ in staged:
            (rollback / path.name).write_bytes(raw)
        changed = []
        try:
            for path, raw, updated in staged:
                if path.read_bytes() != raw:
                    raise ValueError('target changed before replacement')
                tmp = path.with_name(path.name + '.openrpg-' + uuid.uuid4().hex + '.tmp')
                saved = path.with_name(path.name + '.openrpg-original-' + uuid.uuid4().hex + '.tmp')
                with tmp.open('xb') as f:
                    f.write(updated); f.flush(); os.fsync(f.fileno())
                with (rollback / 'journal.jsonl').open('a', encoding='utf8') as journal:
                    journal.write(json.dumps({'target': str(path), 'temp': str(tmp), 'backup': str(saved)}) + '\n')
                    journal.flush(); os.fsync(journal.fileno())
                storage.replace_with_backup(path, tmp, saved)
                changed.append((path, saved, updated))
                if path.read_bytes() != updated:
                    raise ValueError('readback mismatch')
        except BaseException:
            for path, saved, updated in reversed(changed):
                if path.read_bytes() == updated and saved.exists():
                    discard = path.with_name(path.name + '.openrpg-discard-' + uuid.uuid4().hex + '.tmp')
                    storage.replace_with_backup(path, saved, discard)
                    discard.unlink()
            raise
        for _, saved, _ in changed:
            saved.unlink()
        return {'state': 'published', 'documents': len(changed), 'rollback': str(rollback), 'textures_removed': 0}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'stage', 'proof', 'rollback', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    parser.add_argument('--importer-sha256', required=True)
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    if args.output.exists():
        parser.error('output already exists')
    result = run(args.vault, args.stage, args.proof, args.rollback, load_importer(args.importer_sha256), args.apply)
    args.output.write_text(json.dumps(result, indent=2) + '\n', encoding='utf8')
    print(json.dumps(result))
