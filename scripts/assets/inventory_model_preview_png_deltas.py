"""Plan reversible sharing of identical model-preview pixels across paths.

This creates candidates only. Source-referenced and recovery-base paths are
protected, and different critical PNG chunks are not eligible.
"""
import argparse
import collections
import json
from pathlib import Path

import png_exact_metadata_delta as delta
from stage_shared_source_preview_deltas import recovery_bases, relative
import vault_storage as storage


def inventory(vault, records_doc, groups_doc):
    vault = vault.resolve(strict=True)
    mp, sp = vault / 'metadata/asset-import-registry.v1.json', vault / 'metadata/asset-source-support-registry.v1.json'
    mr, sr = mp.read_bytes(), sp.read_bytes()
    if storage.sha(mr) != records_doc['model_registry_sha256'] or storage.sha(sr) != records_doc['source_registry_sha256']:
        raise ValueError('active preview inventory is stale')
    registry, source = json.loads(mr), json.loads(sr)
    source_raw = storage.confined(vault, vault / source['path']).read_bytes()
    if storage.sha(source_raw) != source['sha256']:
        raise ValueError('source catalog mismatch')
    protected = set(recovery_bases(json.loads(source_raw)))
    for pack, entry in registry['packs'].items():
        raw = storage.confined(vault, vault / entry['path'] / 'details.v1.json').read_bytes()
        if storage.sha(raw) != entry['files']['details.v1.json']:
            raise ValueError('model details mismatch: ' + pack)
        protected.update(recovery_bases(json.loads(raw)))
    records = collections.defaultdict(list)
    for item in records_doc['records']:
        records[relative(vault, item['path']).casefold()].append(item)
    rows, skipped = [], []
    for group in groups_doc['groups']:
        if not group['same_color_metadata']:
            continue
        paths = []
        for item in group['paths']:
            rel = relative(vault, item['path'])
            if rel.casefold() in records:
                paths.append((rel, item, records[rel.casefold()]))
        if len(paths) < 2 or any(r['kind'] != 'model' for path in paths for r in path[2]):
            continue
        keep_required = [p for p in paths if p[0].casefold() in protected]
        if len(keep_required) > 1:
            continue
        kept = keep_required[0] if keep_required else max(paths, key=lambda p: (len(p[2]), p[0].casefold()))
        keep_raw = storage.confined(vault, vault / kept[0]).read_bytes()
        if storage.sha(keep_raw) != kept[1]['sha256']:
            raise ValueError('retained preview changed')
        for old in paths:
            if old is kept:
                continue
            old_raw = storage.confined(vault, vault / old[0]).read_bytes()
            if storage.sha(old_raw) != old[1]['sha256']:
                raise ValueError('candidate preview changed')
            try:
                recipe = delta.make(keep_raw, old_raw)
            except ValueError as exc:
                skipped.append({'path': old[0], 'reason': str(exc)})
                continue
            rows.append({'old': old[0], 'retained': kept[0], 'old_sha256': old[1]['sha256'],
                         'retained_sha256': kept[1]['sha256'], 'old_bytes': len(old_raw),
                         'models': [r['id'] for r in old[2]], 'recipe': recipe})
    if len({r['old'].casefold() for r in rows}) != len(rows):
        raise ValueError('duplicate candidate path')
    if mp.read_bytes() != mr or sp.read_bytes() != sr:
        raise ValueError('registries changed')
    return {'state': 'inventory_only', 'model_registry_sha256': storage.sha(mr),
            'source_registry_sha256': storage.sha(sr), 'rows': rows, 'skipped': skipped,
            'limitations': 'No catalog rewrite or removal. Other catalog and overlay consumers, '
                           'historical revisions and Studio still need qualification.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'records', 'groups', 'output'):
        p.add_argument('--' + name, type=Path, required=True)
    a = p.parse_args()
    result = inventory(a.vault, json.loads(a.records.read_bytes()), json.loads(a.groups.read_bytes()))
    with a.output.open('x', encoding='utf8') as out:
        json.dump(result, out, ensure_ascii=False, indent=2)
        out.write('\n')
    print(json.dumps({'candidate_paths': len(result['rows']), 'models': sum(len(r['models']) for r in result['rows']),
                      'logical_bytes': sum(r['old_bytes'] for r in result['rows']), 'skipped': len(result['skipped'])}))


if __name__ == '__main__':
    main()
