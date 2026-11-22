"""Verify a staged preview-path redirect and unchanged model metadata."""
import json
from pathlib import Path

import vault_storage as storage
from prepare_variant_metadata_transition import encoded
from retire_relinked_source_copies import contains_reference
from stage_nested_preview_relinks import replace_nested_catalog


def verify(vault, stage):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    plan_raw = (stage / 'plan.json').read_bytes()
    meta_raw = (stage / 'model-metadata-plan.json').read_bytes()
    plan, meta = json.loads(plan_raw), json.loads(meta_raw)
    if plan.get('kind') != 'primary-preview-paths':
        raise ValueError('unexpected stage kind')
    reg, source = vault/'metadata/asset-import-registry.v1.json', vault/'metadata/asset-source-support-registry.v1.json'
    mr, sr = reg.read_bytes(), source.read_bytes()
    if storage.sha(mr) != plan['model_registry_sha256'] or storage.sha(sr) != plan['source_registry_sha256']:
        raise ValueError('registry changed')
    old = storage.confined(vault, Path(plan['old_catalog']))
    new = storage.confined(vault, Path(plan['new_catalog']))
    old_raw, new_raw = old.read_bytes(), new.read_bytes()
    if (storage.sha(old_raw) != plan['old_catalog_sha256'] or storage.sha(new_raw) != plan['new_catalog_sha256']
            or new_raw != (stage/'catalog.json').read_bytes()):
        raise ValueError('catalog changed')
    expected = json.loads(old_raw)
    items = {x['id']: x for x in expected['assets']}
    ids, targets = set(), set()
    for change in plan['changes']:
        ident = change['id']
        if ident in ids or ident not in items:
            raise ValueError('duplicate or missing model')
        ids.add(ident)
        item = items[ident]
        old_file = storage.confined(vault, vault/change['old'])
        keep = storage.confined(vault, vault/change['retained'])
        if (Path(item['preview']).name.casefold() != old_file.name.casefold()
                or item.get('preview_vault', '').casefold() != change['retained'].casefold()
                or item.get('preview_sha256') != change['sha256']
                or storage.sha(old_file.read_bytes()) != change['sha256']
                or storage.sha(keep.read_bytes()) != change['sha256']
                or keep.relative_to(old.parent).as_posix() != change['preview']):
            raise ValueError('preview mapping differs')
        item['preview'] = change['preview']
        targets.add(change['old'].casefold())
    if expected != json.loads(new_raw) or contains_reference(expected, new, vault, targets):
        raise ValueError('catalog contains other changes or old references')
    if meta['candidate_catalog'] != str(new) or meta['candidate_catalog_sha256'] != storage.sha(new_raw):
        raise ValueError('metadata catalog mismatch')
    found = []
    for pack, pins in meta['packs'].items():
        entry = json.loads(mr)['packs'][pack]
        docs = {}
        for key, name in (('details', 'details.v1.json'), ('profiles', 'profiles.v1.json')):
            original = storage.confined(vault, vault/entry['path']/name).read_bytes()
            staged = (stage/pack/name).read_bytes()
            if storage.sha(original) != entry['files'][name] or storage.sha(staged) != pins[name]:
                raise ValueError('model metadata changed')
            doc = json.loads(original)
            if key == 'details':
                for card in doc['assets']:
                    replace_nested_catalog(card, old, new, found, plan['old_catalog_sha256'])
            if doc != json.loads(staged):
                raise ValueError('unexpected metadata change')
            docs[key] = doc
        if storage.sha(encoded(docs)) != pins['revision']:
            raise ValueError('revision differs')
    if set(found) != ids or set(found) != set(meta['changed_ids']) or len(found) != len(set(found)):
        raise ValueError('model coverage differs')
    if reg.read_bytes() != mr or source.read_bytes() != sr or (stage/'plan.json').read_bytes() != plan_raw or (stage/'model-metadata-plan.json').read_bytes() != meta_raw:
        raise ValueError('inputs changed during verification')
    return {'state': 'verified_not_published', 'previews': len(targets), 'models': len(ids)}
