"""Inventory distinct preview paths sharing declared hashes in active source cards."""
import argparse
import collections
import json
from pathlib import Path

import vault_storage as storage


def inventory(vault):
    vault = vault.resolve(strict=True)
    model_path = vault / 'metadata/asset-import-registry.v1.json'
    source_path = vault / 'metadata/asset-source-support-registry.v1.json'
    model_raw, source_raw = model_path.read_bytes(), source_path.read_bytes()
    model, source = json.loads(model_raw), json.loads(source_raw)
    src_raw = storage.confined(vault, vault / source['path']).read_bytes()
    if storage.sha(src_raw) != source['sha256']:
        raise ValueError('source catalog hash mismatch')
    groups = collections.defaultdict(list)
    coverage = collections.Counter()
    def add(card, owner, kind):
        sha, path = card.get('preview_sha256'), card.get('preview')
        coverage[kind + '_cards'] += 1
        if storage.valid_hex(sha, 64) and isinstance(path, str) and path:
            coverage[kind + '_with_declared_preview'] += 1
            groups[sha].append({'id': card['id'], 'owner': owner, 'kind': kind, 'path': path})
    for card in json.loads(src_raw)['assets']:
        add(card, card['id'], 'standalone')
        for alias in card.get('consolidated_sources', []):
            add(alias['original_detail'], card['id'], 'source_alias')
    for pack, entry in model['packs'].items():
        details = storage.confined(vault, vault / entry['path'] / 'details.v1.json').read_bytes()
        if storage.sha(details) != entry['files']['details.v1.json']:
            raise ValueError('model details hash mismatch: ' + pack)
        for card in json.loads(details)['assets']:
            for alias in card.get('consolidated_sources', []):
                add(alias['original_detail'], card['id'], 'model_alias')
    if model_path.read_bytes() != model_raw or source_path.read_bytes() != source_raw:
        raise ValueError('registry changed during inventory')
    rows = []
    for sha, items in sorted(groups.items()):
        paths = {x['path'].replace('\\', '/').casefold() for x in items}
        if len(paths) > 1:
            rows.append({'sha256': sha, 'items': items, 'distinct_paths': len(paths)})
    return {'state': 'inventory_only', 'model_registry_sha256': storage.sha(model_raw),
            'source_registry_sha256': storage.sha(source_raw), 'coverage': dict(coverage), 'groups': rows,
            'limitations': 'Declared hashes only; file contents, sharing and consumers not checked.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    result = inventory(a.vault)
    with a.output.open('x', encoding='utf8') as f:
        json.dump(result, f, ensure_ascii=False, indent=2)
        f.write('\n')
    print(json.dumps({'coverage': result['coverage'], 'groups': len(result['groups']),
                      'extra_paths': sum(x['distinct_paths'] - 1 for x in result['groups'])}))


if __name__ == '__main__':
    main()
