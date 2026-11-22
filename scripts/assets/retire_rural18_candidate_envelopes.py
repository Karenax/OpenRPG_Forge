"""Retire nine candidate envelopes only after pinning exact recovery recipes."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import shutil
import uuid

import vault_storage as storage
from candidate_legacy_models import chunks, descriptor_envelope
from exclusive_source_delete import ExclusiveSource
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from retire_relinked_source_copies import active_references

ROOT = 'candidates/hivemind/rural-town-remaining18-native-pending-v1/'
LAMP_ROOTS = tuple('candidates/hivemind/'+name+'/' for name in (
    'rural-town-lamp02-assembly-v1', 'rural-town-lamppost-assembly-v1',
    'rural-town-lantern-assembly-v1', 'rural-town-toplight-assembly-v1'))


def run(vault, importer, journal, apply=False, lamp_packages=False, lamp_lod2=False):
    vault = vault.resolve(strict=True)
    if lamp_packages and lamp_lod2:
        raise ValueError('select only one candidate lot')
    pointer = storage.confined(vault, vault/'metadata/candidate-variant-views.v1.json')
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        pointer_raw = pointer.read_bytes()
        registry = json.loads(pointer_raw)
        if registry.get('schema') != 'openrpg.candidate-variant-views.v1':
            raise ValueError('candidate view registry differs')
        choices = []
        for record in registry['views']:
            pin, rel = record.get('sha256'), record.get('path')
            if not storage.valid_hex(pin,64) or rel != 'metadata/candidate-variant-views/'+pin+'.json':
                raise ValueError('invalid candidate view pointer')
            raw = storage.confined(vault,vault/rel).read_bytes()
            if storage.sha(raw) != pin:
                raise ValueError('candidate view SHA differs')
            view = json.loads(raw)
            if view.get('schema') != 'openrpg.candidate-single-version-view.v1' or view.get('recipe_validation',{}).get('state') != 'passed':
                raise ValueError('candidate view not qualified')
            roots = (('candidates/hivemind/rural-town-lamp02-lod2-assembly-v1/',) if lamp_lod2 else
                     LAMP_ROOTS if lamp_packages else (ROOT,))
            matches = [(entry, alias) for entry in view['entries'] for alias in entry['historical_aliases']
                       if alias['model_path'].replace('\\','/').startswith(roots)]
            if matches:
                choices.append((pin, matches))
        expected_count = 1 if lamp_lod2 else 12 if lamp_packages else 9
        if len(choices) != 1 or len(choices[0][1]) != expected_count:
            raise ValueError('candidate view count differs')
        view_sha, matches = choices[0]
        rows = []
        for entry, alias in matches:
            old_rel = alias['model_path'].replace('\\','/')
            old_root = next((r for r in roots if old_rel.startswith(r)), None)
            if (old_root is None or not old_rel.startswith(old_root+'models/') or
                    (not lamp_packages and not lamp_lod2 and not old_rel.startswith(ROOT+'models/urp-')) or
                    not old_rel.lower().endswith('.glb') or '..' in Path(old_rel).parts):
                raise ValueError('candidate path outside approved scope')
            old = storage.confined(vault, vault/old_rel)
            card = storage.confined(vault, vault/alias['card_path'])
            selected = storage.confined(vault, vault/entry['selected']['model_path'])
            if storage.sha(card.read_bytes()) != alias['card_sha256'] or storage.digest(vault,selected) != entry['selected']['metadata']['model_sha256']:
                raise ValueError('candidate metadata or selected model changed')
            handle = stack.enter_context(ExclusiveSource(old))
            physical_sha = handle.sha256()
            recipe = alias['legacy_recipe']
            pin = alias['metadata']['model_sha256']
            if recipe.get('logical_sha256') != pin:
                raise ValueError('historical logical pin differs')
            descriptor_envelope(vault,recipe,physical_sha,old.stat().st_size)
            digest = hashlib.sha256()
            for block in chunks(vault,recipe,pin):
                digest.update(block)
            if digest.hexdigest() != pin:
                raise ValueError('historical reconstruction differs')
            rows.append({'old':old_rel,'physical_sha256':physical_sha,'physical_bytes':old.stat().st_size,
                         'logical_sha256':pin,'identity':alias['metadata']['id'],'handle':handle})
        if len({x['old'].casefold() for x in rows}) != expected_count:
            raise ValueError('duplicate candidate paths')
        overlay_pointer = storage.confined(vault, vault/'metadata/unity-shared-overlay-registry.v1.json')
        overlay_raw = overlay_pointer.read_bytes()
        overlay_registry = json.loads(overlay_raw)
        targets = {x['old'].casefold() for x in rows}
        referenced = set()
        for record in overlay_registry['overlays']:
            manifest = storage.confined(vault, vault/record['manifest']).read_bytes()
            if storage.sha(manifest) != record['sha256']:
                raise ValueError('registered overlay changed')
            for item in json.loads(manifest)['files']:
                if item['vault_path'].casefold() in targets:
                    expected_root = '/'.join(item['vault_path'].split('/')[:3])
                    if record['source_root'] != expected_root or expected_root+'/' not in roots:
                        raise ValueError('another package still uses candidate envelope')
                    referenced.add(item['vault_path'].casefold())
        if referenced != targets:
            raise ValueError('candidate overlay coverage differs')
        source_raw, model_raw = active_references(vault,{x['old'].casefold() for x in rows})
        if pointer.read_bytes()!=pointer_raw or overlay_pointer.read_bytes()!=overlay_raw:
            raise ValueError('candidate view changed during verification')
        result={'files':len(rows),'physical_bytes':sum(x['physical_bytes'] for x in rows),'view_sha256':view_sha}
        if not apply:
            return dict(result,state='dry_run_passed')
        if journal.exists():
            raise ValueError('journal already exists')
        txdir=ensure_vault_directory(vault,['metadata','asset-source-support-transactions'])
        recovery=txdir/('candidate-envelope-recovery-'+uuid.uuid4().hex+'.json')
        serializable=[{k:v for k,v in row.items() if k!='handle'} for row in rows]
        importer.atomic_write(recovery,importer.canonical_json({'state':'prepared','view_sha256':view_sha,'rows':serializable}))
        if (pointer.read_bytes()!=pointer_raw or overlay_pointer.read_bytes()!=overlay_raw or (vault/'metadata/asset-source-support-registry.v1.json').read_bytes()!=source_raw or
                (vault/'metadata/asset-import-registry.v1.json').read_bytes()!=model_raw):
            raise ValueError('registry changed before removal')
        before=shutil.disk_usage(vault).free
        with journal.open('x',encoding='utf8') as log:
            for row in rows:
                log.write(json.dumps({'state':'verified','old':row['old']})+'\n');log.flush();os.fsync(log.fileno())
                row['handle'].mark_delete()
                log.write(json.dumps({'state':'marked_delete','old':row['old']})+'\n');log.flush();os.fsync(log.fileno())
    if any((vault/row['old']).exists() for row in rows):
        raise ValueError('candidate envelope remains')
    return dict(result,state='removed_verified',recovery=str(recovery),free_delta_observed=shutil.disk_usage(vault).free-before)


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault',type=Path,required=True)
    p.add_argument('--journal',type=Path,required=True)
    p.add_argument('--importer-sha256',required=True)
    p.add_argument('--apply',action='store_true')
    p.add_argument('--lamp-packages',action='store_true')
    p.add_argument('--lamp-lod2',action='store_true')
    a=p.parse_args()
    print(json.dumps(run(a.vault,importer_module(a.importer_sha256),a.journal,a.apply,a.lamp_packages,a.lamp_lod2)))
