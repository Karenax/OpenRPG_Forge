"""Build a reviewable single-card candidate view without modifying the Vault."""
import argparse
import hashlib
import json
from pathlib import Path

import vault_storage as storage


def build(vault, inventory):
    vault = vault.resolve(strict=True)
    raw = inventory.read_bytes()
    document = json.loads(raw)
    if document.get('state') != 'inventory_only' or document.get('errors'):
        raise ValueError('candidate inventory is invalid')
    entries, seen = [], set()
    for group in document['groups']:
        cards = group['cards']
        if len(cards) != 2:
            raise ValueError('candidate group is not a pair')
        primary = [x for x in cards if '.variant-' not in x['id'].lower()]
        variant = [x for x in cards if '.variant-' in x['id'].lower()]
        if len(primary) != 1 or len(variant) != 1:
            raise ValueError('candidate pair lacks one primary and one variant')
        validated = []
        for row in (primary[0], variant[0]):
            relative = Path(row['card'])
            if relative.is_absolute() or '..' in relative.parts or relative.parts[:2] != ('candidates', 'hivemind'):
                raise ValueError('candidate card outside scope')
            card_path = storage.confined(vault, vault / relative)
            card_raw = card_path.read_bytes()
            card = json.loads(card_raw)
            if card.get('id') != row['id'] or card.get('model') != row['model']:
                raise ValueError('candidate card changed')
            model_relative = Path(card['model'])
            if model_relative.is_absolute() or '..' in model_relative.parts or model_relative.suffix.lower() != '.glb':
                raise ValueError('invalid model path')
            package = vault / 'candidates' / 'hivemind' / row['package']
            if card_path.parent.parent != package:
                raise ValueError('candidate package differs')
            model = storage.confined(vault, package / model_relative)
            digest = hashlib.sha256()
            for block in storage.chunks(vault, model):
                digest.update(block)
            if digest.hexdigest() != card.get('model_sha256'):
                raise ValueError('candidate model SHA differs')
            validated.append({'card_path': relative.as_posix(), 'card_sha256': storage.sha(card_raw),
                              'model_path': model.relative_to(vault).as_posix(), 'metadata': card})
        key = primary[0]['id'].casefold()
        if key in seen:
            raise ValueError('duplicate primary identity')
        seen.add(key)
        entries.append({'id': primary[0]['id'], 'selected': validated[0],
                        'historical_aliases': [validated[1]],
                        'selection_reason': 'non-variant candidate identity; rendering differences remain'})
    if inventory.read_bytes() != raw:
        raise ValueError('candidate inventory changed')
    return {'schema': 'openrpg.candidate-single-version-view.v1', 'state': 'prepared_only',
            'inventory_sha256': storage.sha(raw), 'entries': entries,
            'limitations': 'Not published; no models removed; material and render equivalence not established.'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--inventory', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    result = build(args.vault, args.inventory)
    with args.output.open('x', encoding='utf8', newline='\n') as stream:
        json.dump(result, stream, indent=2, ensure_ascii=False)
        stream.write('\n')
    print(json.dumps({'state': result['state'], 'single_cards': len(result['entries'])}))
