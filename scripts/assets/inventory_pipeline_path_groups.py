"""Find HDRP/URP source-card path matches missed by identity-based inventory.

Produces leads only: shared normalized path does not prove equivalence or permit
removal. Reads the pinned active support catalogue without changing the Vault.
"""
import argparse
import collections
import json
from pathlib import Path

from inventory_source_support_variant_pairs import PIPELINE, classify
import vault_storage as storage


def inventory(vault):
    vault = vault.resolve(strict=True)
    pointer = storage.confined(vault, vault / 'metadata/asset-source-support-registry.v1.json')
    before = pointer.read_bytes()
    record = json.loads(before)
    catalog = storage.confined(vault, vault / record['path']).read_bytes()
    if storage.sha(catalog) != record['sha256']:
        raise ValueError('catalog SHA differs')
    cards = json.loads(catalog)['assets']
    previously = {(p['hdrp_id'], p['urp_id']) for p in classify(cards)}
    groups = collections.defaultdict(lambda: {'hdrp': [], 'urp': []})
    for card in cards:
        path = card.get('source_asset_path')
        if not isinstance(path, str) or not isinstance(card.get('id'), str):
            continue
        path = path.replace('\\', '/')
        matches = list(PIPELINE.finditer(path))
        if len(matches) != 1:
            continue
        m = matches[0]
        side = 'hdrp' if m.group().casefold().startswith('hdrp') else 'urp'
        key = (path[:m.start()] + '<pipeline>' + path[m.end():]).casefold()
        groups[key][side].append(card)
    leads = []
    for path, sides in sorted(groups.items()):
        if not sides['hdrp'] or not sides['urp']:
            continue
        left, right = sides['hdrp'], sides['urp']
        if len(left) == len(right) == 1 and (left[0]['id'], right[0]['id']) in previously:
            continue
        def describe(items):
            return [{k: item.get(k) for k in ('id', 'source_asset_path', 'source_sha256', 'source_meta_sha256')} for item in items]
        leads.append({'normalized_source_path': path, 'hdrp': describe(left), 'urp': describe(right)})
    if pointer.read_bytes() != before:
        raise ValueError('registry changed during inventory')
    return {'state': 'leads_only', 'registry_sha256': storage.sha(before),
            'catalogue_sha256': record['sha256'], 'cards': len(cards),
            'identity_matched_pairs_excluded': len(previously), 'groups': leads}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    result = inventory(args.vault)
    with args.output.open('x', encoding='utf-8', newline='\n') as out:
        json.dump(result, out, ensure_ascii=False, indent=2)
        out.write('\n')
    print(json.dumps({'cards': result['cards'], 'additional_groups': len(result['groups']),
                      'identity_pairs_excluded': result['identity_matched_pairs_excluded']}))
