"""Find source cards sharing the same declared geometry, without assuming parity."""
import argparse
import collections
import json
import re
from pathlib import Path

import vault_storage as storage


def inventory(cards):
    groups = collections.defaultdict(list)
    for card in cards:
        ident = card.get('id', '')
        lod = re.search(r'(-lod[0-9]+)$', ident)
        key = (card.get('source_sha256'), card.get('source_meta_sha256'),
               lod.group(1) if lod else '', card.get('license'))
        if key[0] and key[1]:
            groups[key].append(card)
    pairs = []
    for key, values in sorted(groups.items(), key=lambda x: str(x[0])):
        if len(values) < 2:
            continue
        first = values[0]
        for other in values[1:]:
            pairs.append({'first_id': first['id'], 'second_id': other['id'],
                          'source_sha256': key[0], 'source_meta_sha256': key[1],
                          'same_prefab_sha256': bool(first.get('source_prefab_sha256'))
                              and first.get('source_prefab_sha256') == other.get('source_prefab_sha256'),
                          'same_material_declarations': first.get('source_materials') == other.get('source_materials'),
                          'same_component_declarations': first.get('source_components') == other.get('source_components'),
                          'same_preview_sha256': bool(first.get('preview_sha256'))
                              and first.get('preview_sha256') == other.get('preview_sha256')})
    return pairs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    vault = args.vault.resolve(strict=True)
    registry_path = storage.confined(vault, vault / 'metadata/asset-source-support-registry.v1.json')
    raw = registry_path.read_bytes()
    pointer = json.loads(raw)
    catalog = storage.confined(vault, vault / pointer['path']).read_bytes()
    if storage.sha(catalog) != pointer['sha256']:
        raise ValueError('catalog hash mismatch')
    cards = json.loads(catalog)['assets']
    pairs = inventory(cards)
    if registry_path.read_bytes() != raw:
        raise ValueError('registry changed')
    result = {'state': 'inventory_only', 'registry_sha256': storage.sha(raw),
              'source_cards': len(cards), 'pairs': pairs,
              'limitations': 'Declared hashes and fields, not a fresh file or renderer comparison. '
                             'Shared geometry alone does not prove equivalent prefabs.'}
    with args.output.open('x', encoding='utf8') as file:
        json.dump(result, file, ensure_ascii=False, indent=2)
        file.write('\n')
    print(json.dumps({'cards': len(cards), 'pairs': len(pairs),
                      'same_prefab_sha256': sum(p['same_prefab_sha256'] for p in pairs),
                      'same_material_declarations': sum(p['same_material_declarations'] for p in pairs)}))


if __name__ == '__main__':
    main()
