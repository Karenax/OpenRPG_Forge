"""Publish a pinned candidate recipe view without removing or changing assets."""
import argparse
import json
import os
from pathlib import Path

import vault_storage as storage
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from candidate_legacy_models import chunks


def publish(vault, view_path, importer, apply=False):
    vault = vault.resolve(strict=True)
    raw = view_path.read_bytes()
    view = json.loads(raw)
    if (view.get('schema') != 'openrpg.candidate-single-version-view.v1' or
            view.get('state') != 'prepared_only' or
            view.get('recipe_validation', {}).get('state') != 'passed'):
        raise ValueError('candidate view not qualified')
    ids, count = set(), 0
    for entry in view.get('entries', []):
        for item in [entry['selected'], *entry['historical_aliases']]:
            ident = item['metadata']['id']
            if ident.casefold() in ids:
                raise ValueError('duplicate identity in view')
            ids.add(ident.casefold())
            card = storage.confined(vault, vault / item['card_path'])
            if storage.sha(card.read_bytes()) != item['card_sha256']:
                raise ValueError('candidate card changed')
            model = storage.confined(vault, vault / item['model_path'])
            if storage.digest(vault, model) != item['metadata']['model_sha256']:
                raise ValueError('candidate model changed')
            if 'legacy_recipe' in item:
                for _ in chunks(vault, item['legacy_recipe'], item['metadata']['model_sha256']):
                    pass
                count += 1
    if not count or count != len(view['entries']):
        raise ValueError('candidate recipes incomplete')
    pointer_path = vault / 'metadata/candidate-variant-views.v1.json'
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault):
        storage.confined(vault, vault / 'metadata')
        if pointer_path.exists():
            storage.confined(vault, pointer_path)
        old = pointer_path.read_bytes() if pointer_path.exists() else None
        pointer = json.loads(old) if old else {'schema':'openrpg.candidate-variant-views.v1','views':[]}
        if pointer.get('schema') != 'openrpg.candidate-variant-views.v1' or not isinstance(pointer.get('views'), list):
            raise ValueError('invalid candidate view registry')
        sha = storage.sha(raw)
        relative = 'metadata/candidate-variant-views/' + sha + '.json'
        matches = [x for x in pointer['views'] if x.get('sha256') == sha]
        if matches and matches != [{'sha256':sha,'path':relative}]:
            raise ValueError('candidate view registry conflict')
        if view_path.read_bytes() != raw:
            raise ValueError('candidate view changed')
        for entry in view['entries']:
            for item in [entry['selected'], *entry['historical_aliases']]:
                card = storage.confined(vault, vault / item['card_path'])
                model = storage.confined(vault, vault / item['model_path'])
                if (storage.sha(card.read_bytes()) != item['card_sha256'] or
                        storage.digest(vault, model) != item['metadata']['model_sha256']):
                    raise ValueError('candidate input changed under lock')
        if not apply:
            return {'state':'dry_run_passed','recipes':count,'sha256':sha}
        out = ensure_vault_directory(vault, ['metadata','candidate-variant-views'])
        target = out / (sha + '.json')
        if target.exists() and target.read_bytes() != raw:
            raise ValueError('candidate view collision')
        if not target.exists():
            with target.open('xb') as stream:
                stream.write(raw); stream.flush(); os.fsync(stream.fileno())
        if not matches:
            pointer['views'].append({'sha256':sha,'path':relative})
            if (pointer_path.read_bytes() if pointer_path.exists() else None) != old:
                raise ValueError('candidate view registry changed')
            importer.atomic_write(pointer_path, importer.canonical_json(pointer))
        return {'state':'published_no_deletion','recipes':count,'sha256':sha,'path':relative}


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--view', type=Path, required=True)
    p.add_argument('--importer-sha256', required=True)
    p.add_argument('--apply', action='store_true')
    a = p.parse_args()
    print(json.dumps(publish(a.vault, a.view, importer_module(a.importer_sha256), a.apply)))
