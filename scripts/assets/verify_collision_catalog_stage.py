"""Verify a staged collision-only catalog redirect before publication."""
import argparse
import copy
import json
import os
from pathlib import Path

import vault_storage as storage
from prepare_variant_metadata_transition import encoded
from stage_nested_preview_relinks import replace_nested_catalog


def verify(vault, stage):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    plan_raw = (stage / 'plan.json').read_bytes()
    metadata_raw = (stage / 'model-metadata-plan.json').read_bytes()
    plan, metadata = json.loads(plan_raw), json.loads(metadata_raw)
    source = storage.confined(vault, vault / 'metadata/asset-source-support-registry.v1.json')
    registry = storage.confined(vault, vault / 'metadata/asset-import-registry.v1.json')
    sr, mr = source.read_bytes(), registry.read_bytes()
    if storage.sha(sr) != plan['source_registry_sha256'] or storage.sha(mr) != plan['model_registry_sha256']:
        raise ValueError('registry changed')
    old = storage.confined(vault, Path(plan['old_catalog']))
    previous = old.read_bytes()
    if storage.sha(previous) != plan['old_catalog_sha256']:
        raise ValueError('old catalog changed')
    proof = json.loads((stage / 'candidate-reader-proof.json').read_bytes())
    new = storage.confined(vault, Path(proof['candidate_catalog']))
    candidate = new.read_bytes()
    if storage.sha(candidate) != plan['new_catalog_sha256'] or candidate != (stage / 'catalog.json').read_bytes():
        raise ValueError('candidate catalog changed')
    expected = copy.deepcopy(json.loads(previous))
    assets = {item['id']: item for item in expected['assets']}
    ids = set()
    for row in plan['changed_collisions']:
        ident = row['id']
        if ident in ids or ident not in assets:
            raise ValueError('duplicate or missing collision identity')
        ids.add(ident)
        item = assets[ident]
        old_path = storage.confined(vault, old.parent / item['collision'])
        kept_path = storage.confined(vault, Path(row['retained']))
        if old_path != storage.confined(vault, Path(row['old'])) or item['collision_sha256'] != row['sha256']:
            raise ValueError('old collision reference changed')
        for path in (old_path, kept_path):
            if storage.sha(path.read_bytes()) != row['sha256']:
                raise ValueError('collision bytes differ')
        relative = os.path.relpath(kept_path, old.parent).replace('\\', '/')
        if relative != row['relative_collision']:
            raise ValueError('collision target differs')
        item['collision'] = relative
    if expected != json.loads(candidate):
        raise ValueError('candidate changes unrelated catalog data')
    if metadata['candidate_catalog'] != str(new) or metadata['candidate_catalog_sha256'] != storage.sha(candidate):
        raise ValueError('candidate metadata mismatch')
    found = []
    for pack, pins in metadata['packs'].items():
        entry = json.loads(mr)['packs'][pack]
        docs = {}
        for key, name in (('details', 'details.v1.json'), ('profiles', 'profiles.v1.json')):
            original = storage.confined(vault, vault / entry['path'] / name).read_bytes()
            staged = (stage / pack / name).read_bytes()
            if storage.sha(original) != entry['files'][name] or storage.sha(staged) != pins[name]:
                raise ValueError('model metadata changed')
            doc = json.loads(original)
            if key == 'details':
                for card in doc['assets']:
                    replace_nested_catalog(card, old, new, found, plan['old_catalog_sha256'])
            if doc != json.loads(staged):
                raise ValueError('model stage changes unrelated metadata')
            docs[key] = doc
        if storage.sha(encoded(docs)) != pins['revision']:
            raise ValueError('revision differs')
    if set(found) != set(plan['owners']) or set(found) != set(metadata['changed_ids']) or len(found) != len(set(found)):
        raise ValueError('active model coverage differs')
    if registry.read_bytes() != mr or source.read_bytes() != sr or (stage / 'plan.json').read_bytes() != plan_raw or (stage / 'model-metadata-plan.json').read_bytes() != metadata_raw:
        raise ValueError('inputs changed during verification')
    return {'state': 'verified_not_published', 'collisions': len(ids), 'models': len(found)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--stage', type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(verify(args.vault, args.stage)))
