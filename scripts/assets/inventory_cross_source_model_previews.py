"""Find model and source preview paths with matching declared hashes."""
import argparse
import collections
import json
from pathlib import Path

import vault_storage as storage
from stage_model_preview_relinks import asset_root
from stage_source_support_relinks import digest_file


def inventory(vault):
    vault = vault.resolve(strict=True)
    model_path = vault / 'metadata/asset-import-registry.v1.json'
    source_path = vault / 'metadata/asset-source-support-registry.v1.json'
    mr, sr = model_path.read_bytes(), source_path.read_bytes()
    model, source = json.loads(mr), json.loads(sr)
    source_raw = storage.confined(vault, vault / source['path']).read_bytes()
    if storage.sha(source_raw) != source['sha256']:
        raise ValueError('source hash mismatch')
    groups = collections.defaultdict(list)
    def add_source(card, owner):
        path, sha = card.get('preview'), card.get('preview_sha256')
        if isinstance(path, str) and path and storage.valid_hex(sha, 64):
            p = Path(path)
            if p.is_absolute() or '..' in p.parts:
                raise ValueError('invalid source preview path')
            groups[sha].append({'kind': 'source', 'path': str(vault / p), 'id': card['id'], 'owner': owner})
    for card in json.loads(source_raw)['assets']:
        add_source(card, card['id'])
        for alias in card.get('consolidated_sources', []):
            add_source(alias['original_detail'], card['id'])
    catalog_cache = {}
    for pack, entry in model['packs'].items():
        raw = storage.confined(vault, vault / entry['path'] / 'details.v1.json').read_bytes()
        if storage.sha(raw) != entry['files']['details.v1.json']:
            raise ValueError('details mismatch')
        for card in json.loads(raw)['assets']:
            for alias in card.get('consolidated_sources', []):
                add_source(alias['original_detail'], card['id'])
            catalog = storage.confined(vault, Path(card['source_catalog']))
            if catalog not in catalog_cache:
                data = catalog.read_bytes()
                rows = json.loads(data)['assets']
                by_id = {x['id']: x for x in rows}
                if len(rows) != len(by_id):
                    raise ValueError('duplicate catalog ID')
                catalog_cache[catalog] = (storage.sha(data), by_id)
            row = catalog_cache[catalog][1].get(card['id'])
            if row is None or row.get('sha256') != card.get('model_sha256'):
                raise ValueError('catalog/model mismatch')
            rel, sha = row.get('preview'), row.get('preview_sha256')
            if rel is None and sha is None:
                continue
            if not isinstance(rel, str) or not storage.valid_hex(sha, 64):
                raise ValueError('invalid preview')
            path = (vault / row['preview_vault'] if row.get('preview_vault')
                    else asset_root(catalog, card, row) / rel)
            if not path.is_absolute() or not path.is_relative_to(vault):
                raise ValueError('preview outside vault')
            groups[sha].append({'kind': 'model', 'path': str(path), 'id': card['id'], 'owner': card['id']})
    if model_path.read_bytes() != mr or source_path.read_bytes() != sr:
        raise ValueError('registries changed')
    for catalog, (sha, _) in catalog_cache.items():
        if storage.sha(catalog.read_bytes()) != sha:
            raise ValueError('catalog changed')
    rows = []
    for sha, items in groups.items():
        if {x['kind'] for x in items} != {'source', 'model'}:
            continue
        paths = {x['path'].replace('\\', '/').casefold() for x in items}
        if len(paths) < 2:
            continue
        # Do not access previously denied Witch or Military scopes here.
        if any('witch' in x['path'].casefold() or 'military' in x['path'].casefold() for x in items):
            continue
        for path in {x['path'] for x in items}:
            p = storage.confined(vault, Path(path))
            if digest_file(p) != sha:
                raise ValueError('preview SHA mismatch: ' + path)
        rows.append({'sha256': sha, 'items': items, 'distinct_paths': len(paths)})
    if model_path.read_bytes() != mr or source_path.read_bytes() != sr:
        raise ValueError('registries changed during verification')
    all_records = [dict(item, sha256=sha) for sha, items in groups.items() for item in items]
    return {'state': 'inventory_only', 'model_registry_sha256': storage.sha(mr),
            'source_registry_sha256': storage.sha(sr), 'groups': rows, 'records': all_records,
            'limitations': 'Only active model and source previews with declared SHA. '
                           'Witch and Military paths, external consumers and nonidentical encodings excluded.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    result = inventory(a.vault)
    with a.output.open('x', encoding='utf8') as f:
        json.dump(result, f, ensure_ascii=False, indent=2)
        f.write('\n')
    print(json.dumps({'groups': len(result['groups']),
                      'extra_paths': sum(x['distinct_paths'] - 1 for x in result['groups'])}))


if __name__ == '__main__':
    main()
