"""Find source cards whose full pipeline-neutral ID has one converted owner.

This is a candidate inventory, not proof of identical shader output. The
original source cards and licenses must remain accessible during migration.
"""
import argparse
import collections
import json
from pathlib import Path

import stage_model_source_counterparts as stager
import vault_storage as storage


def inventory(vault):
    vault = vault.resolve(strict=True)
    model_path = vault / 'metadata/asset-import-registry.v1.json'
    source_path = vault / 'metadata/asset-source-support-registry.v1.json'
    model_raw, source_raw = model_path.read_bytes(), source_path.read_bytes()
    registry, pointer = json.loads(model_raw), json.loads(source_raw)
    source_catalog = storage.confined(vault, vault / pointer['path']).read_bytes()
    if storage.sha(source_catalog) != pointer['sha256']:
        raise ValueError('source catalog hash mismatch')
    owners = collections.defaultdict(set)
    cards = {}
    for pack, entry in registry['packs'].items():
        raw = storage.confined(vault, vault / entry['path'] / 'details.v1.json').read_bytes()
        if storage.sha(raw) != entry['files']['details.v1.json']:
            raise ValueError('model metadata hash mismatch: ' + pack)
        for card in json.loads(raw)['assets']:
            ident = card['id']
            if ident in cards:
                raise ValueError('duplicate model identity')
            cards[ident] = card
            owners[stager.counterpart_identity(ident)].add(ident)
            for alias in card.get('consolidated_variants', []):
                owners[stager.counterpart_identity(alias['retired_id'])].add(ident)
    rows = []
    for card in json.loads(source_catalog)['assets']:
        hits = sorted(owners[stager.counterpart_identity(card['id'])])
        if not hits:
            continue
        rows.append({'source_id': card['id'], 'source_pack': card['pack_id'], 'model_ids': hits,
                     'source_path': card.get('source_asset_path'), 'source_sha256': card.get('source_sha256'),
                     'same_license': len(hits) == 1 and card.get('license') == cards[hits[0]].get('license'),
                     'has_source_aliases': bool(card.get('consolidated_sources'))})
    if model_path.read_bytes() != model_raw or source_path.read_bytes() != source_raw:
        raise ValueError('registries changed during inventory')
    return {'model_registry_sha256': storage.sha(model_raw), 'source_registry_sha256': storage.sha(source_raw),
            'rows': rows, 'limitations': 'Full identity after removal of pipeline-pack marker only; '
            'not a claim of equal shader, appearance, source provenance or runtime behavior.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    allowed = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if not a.output.parent.resolve(strict=True).is_relative_to(allowed) or a.output.exists():
        raise ValueError('output must be new and inside conversion workspace')
    doc = inventory(a.vault)
    with a.output.open('xb') as f:
        f.write(stager.encoded(doc))
    print(json.dumps({'candidates': len(doc['rows']),
                      'unambiguous': sum(len(r['model_ids']) == 1 for r in doc['rows']),
                      'same_license': sum(r['same_license'] for r in doc['rows']),
                      'source_aliases': sum(r['has_source_aliases'] for r in doc['rows'])}))


if __name__ == '__main__':
    main()
