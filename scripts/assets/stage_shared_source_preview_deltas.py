"""Prepare lossless source-preview sharing across owners and model aliases.

Only source references are retargeted; a preview used by a model catalog or as
the base of an earlier recovery recipe is always retained. The output is a
stage on E:, with no Vault mutation.
"""
import argparse
import collections
import copy
import json
from pathlib import Path

import png_exact_metadata_delta as delta
import vault_storage as storage


def relative(vault, path):
    path = Path(path)
    if not path.is_absolute() or not path.is_relative_to(vault):
        raise ValueError('preview outside Vault')
    return path.relative_to(vault).as_posix()


def recovery_bases(value):
    if isinstance(value, dict):
        for key, child in value.items():
            if key in ('original_preview_reconstruction', 'preview_reconstruction_history'):
                entries = child if isinstance(child, list) else [child]
                for entry in entries:
                    if isinstance(entry, dict) and isinstance(entry.get('base_path'), str):
                        yield entry['base_path'].casefold()
            yield from recovery_bases(child)
    elif isinstance(value, list):
        for child in value:
            yield from recovery_bases(child)


def retarget_documents(catalog, docs, mapping):
    catalog, docs = copy.deepcopy(catalog), copy.deepcopy(docs)
    counts = collections.Counter()
    changed_packs = set()
    changed_owners = set()

    def update(card, holder, owner):
        path = card.get('preview')
        if not isinstance(path, str) or path.casefold() not in mapping:
            return False
        row = mapping[path.casefold()]
        if card.get('preview_sha256') != row['old_sha256']:
            raise ValueError('source preview pin differs: ' + owner)
        if holder is not card:
            if 'original_preview_reconstruction' in holder:
                raise ValueError('alias already has a reconstruction recipe')
            holder['original_preview_reconstruction'] = {
                'original_path': row['old'], 'base_path': row['retained'], 'recipe': row['recipe']}
        else:
            card.setdefault('preview_reconstruction_history', []).append({
                'original_path': row['old'], 'base_path': row['retained'], 'recipe': row['recipe']})
        card['preview'] = row['retained']
        card['preview_sha256'] = row['retained_sha256']
        counts[path.casefold()] += 1
        changed_owners.add(owner)
        return True

    for card in catalog['assets']:
        update(card, card, card['id'])
        for alias in card.get('consolidated_sources', []):
            update(alias['original_detail'], alias, card['id'])
    for pack, details in docs.items():
        for card in details['assets']:
            for alias in card.get('consolidated_sources', []):
                if update(alias['original_detail'], alias, card['id']):
                    changed_packs.add(pack)
    if set(counts) != set(mapping):
        raise ValueError('one or more preview paths have no mutable source reference')
    return catalog, {k: docs[k] for k in sorted(changed_packs)}, dict(counts), sorted(changed_owners)


def prepare(vault, classification, inventory, excluded=None):
    vault = vault.resolve(strict=True)
    excluded = {x.casefold() for x in (excluded or [])}
    mp, sp = vault / 'metadata/asset-import-registry.v1.json', vault / 'metadata/asset-source-support-registry.v1.json'
    mr, sr = mp.read_bytes(), sp.read_bytes()
    if (storage.sha(mr) != inventory['model_registry_sha256']
            or storage.sha(sr) != inventory['source_registry_sha256']):
        raise ValueError('preview inventory is stale')
    registry, pointer = json.loads(mr), json.loads(sr)
    catalog_raw = storage.confined(vault, vault / pointer['path']).read_bytes()
    if storage.sha(catalog_raw) != pointer['sha256']:
        raise ValueError('source catalog mismatch')
    catalog = json.loads(catalog_raw)
    docs = {}
    for pack, entry in registry['packs'].items():
        raw = storage.confined(vault, vault / entry['path'] / 'details.v1.json').read_bytes()
        if storage.sha(raw) != entry['files']['details.v1.json']:
            raise ValueError('model details mismatch: ' + pack)
        docs[pack] = json.loads(raw)
    protected = set(recovery_bases(catalog))
    for details in docs.values():
        protected.update(recovery_bases(details))
    records = collections.defaultdict(list)
    for item in inventory['records']:
        records[relative(vault, item['path']).casefold()].append(item)
    mapping, skipped = {}, []
    for group in classification['groups']:
        if not group['same_color_metadata']:
            continue
        present = []
        for item in group['paths']:
            rel = relative(vault, item['path'])
            if rel.casefold() in records:
                present.append((rel, item, records[rel.casefold()]))
        if len(present) < 2:
            continue
        model_paths = [p for p in present if any(x['kind'] == 'model' for x in p[2])]
        protected_paths = [p for p in present if p[0].casefold() in protected]
        must_keep = {p[0].casefold() for p in model_paths + protected_paths}
        if len(must_keep) > 1:
            continue
        kept = (next(p for p in present if p[0].casefold() in must_keep) if must_keep
                else max(present, key=lambda p: (len(p[2]), p[0].casefold())))
        keep_raw = storage.confined(vault, vault / kept[0]).read_bytes()
        if storage.sha(keep_raw) != kept[1]['sha256']:
            raise ValueError('retained preview changed')
        for old in present:
            if old is kept or old[0].casefold() in protected or old[0].casefold() in excluded:
                continue
            if any(x['kind'] != 'source' for x in old[2]):
                continue
            old_raw = storage.confined(vault, vault / old[0]).read_bytes()
            if storage.sha(old_raw) != old[1]['sha256']:
                raise ValueError('old preview changed')
            try:
                recipe = delta.make(keep_raw, old_raw)
            except ValueError as exc:
                skipped.append({'old': old[0], 'reason': str(exc)})
                continue
            if old[0].casefold() in mapping:
                raise ValueError('duplicate preview candidate')
            mapping[old[0].casefold()] = {'old': old[0], 'retained': kept[0],
                'old_sha256': old[1]['sha256'], 'retained_sha256': kept[1]['sha256'],
                'old_bytes': len(old_raw), 'recipe': recipe}
    if not mapping or any(row['retained'].casefold() in mapping for row in mapping.values()):
        raise ValueError('empty or overlapping preview mapping')
    changed_catalog, changed_docs, counts, owners = retarget_documents(catalog, docs, mapping)
    if mp.read_bytes() != mr or sp.read_bytes() != sr:
        raise ValueError('registries changed')
    return changed_catalog, changed_docs, {'state': 'prepared_only',
        'model_registry_sha256': storage.sha(mr), 'source_registry_sha256': storage.sha(sr),
        'old_catalog_sha256': pointer['sha256'], 'rows': list(mapping.values()),
        'reference_counts': counts, 'changed_owners': owners, 'skipped': skipped, 'excluded_paths': sorted(excluded),
        'limitations': 'No publication or deletion; consumer and Studio checks remain.'}


def encode(value):
    return (json.dumps(value, ensure_ascii=False, sort_keys=True, indent=2) + '\n').encode('utf8')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'classification', 'inventory', 'stage'):
        p.add_argument('--' + name, type=Path, required=True)
    p.add_argument('--exclude', type=Path)
    a = p.parse_args()
    root = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if a.stage.exists() or a.stage.resolve(strict=False).parent != root:
        raise ValueError('stage must be new and under work root')
    excluded = json.loads(a.exclude.read_bytes()) if a.exclude else []
    if not isinstance(excluded, list) or not all(isinstance(x, str) for x in excluded):
        raise ValueError('exclusions must be a JSON list of paths')
    catalog, docs, plan = prepare(a.vault, json.loads(a.classification.read_bytes()),
                                  json.loads(a.inventory.read_bytes()), excluded)
    a.stage.mkdir()
    raw = encode(catalog)
    if len(raw) > 64 * 1024 * 1024:
        raise ValueError('source catalog too large')
    (a.stage / 'catalog.json').write_bytes(raw)
    plan['new_catalog_sha256'] = storage.sha(raw)
    plan['packs'] = {}
    for pack, details in docs.items():
        raw = encode(details)
        if len(raw) > 64 * 1024 * 1024:
            raise ValueError('model metadata too large')
        file = pack + '.details.json'
        (a.stage / file).write_bytes(raw)
        plan['packs'][pack] = {'file': file, 'sha256': storage.sha(raw)}
    (a.stage / 'plan.json').write_bytes(encode(plan))
    print(json.dumps({'previews': len(plan['rows']), 'model_packs': len(docs),
                      'source_references': sum(plan['reference_counts'].values()),
                      'skipped': len(plan['skipped']),
                      'logical_bytes': sum(x['old_bytes'] for x in plan['rows'])}))


if __name__ == '__main__':
    main()
