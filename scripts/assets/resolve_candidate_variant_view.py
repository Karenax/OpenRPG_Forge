"""Resolve a prepared candidate identity to its chosen model, without Vault writes."""
import argparse
import hashlib
import json
import os
from pathlib import Path

import vault_storage as storage


def export(vault, view_path, identity, destination, work_root):
    vault, work_root = vault.resolve(strict=True), work_root.resolve(strict=True)
    if destination.parent.resolve(strict=True) != work_root or destination.exists():
        raise ValueError('destination must be a new direct work-root file')
    view_raw = view_path.read_bytes()
    view = json.loads(view_raw)
    if view.get('schema') != 'openrpg.candidate-single-version-view.v1' or view.get('state') != 'prepared_only':
        raise ValueError('invalid prepared candidate view')
    matches = []
    for entry in view['entries']:
        identities = [entry['id']] + [x['metadata']['id'] for x in entry['historical_aliases']]
        if identity in identities:
            matches.append(entry)
    if len(matches) != 1:
        raise ValueError('candidate identity missing or ambiguous')
    entry = matches[0]
    selected = entry['selected']
    card = storage.confined(vault, vault / selected['card_path'])
    if storage.sha(card.read_bytes()) != selected['card_sha256']:
        raise ValueError('selected card changed')
    model = storage.confined(vault, vault / selected['model_path'])
    expected = selected['metadata']['model_sha256']
    digest = hashlib.sha256()
    created = False
    try:
        with destination.open('xb') as stream:
            created = True
            for block in storage.chunks(vault, model):
                stream.write(block)
                digest.update(block)
            stream.flush()
            os.fsync(stream.fileno())
        if digest.hexdigest() != expected or view_path.read_bytes() != view_raw:
            raise ValueError('selected model or view changed')
    except BaseException:
        if created and destination.exists():
            destination.unlink()
        raise
    return {'state': 'exported_selected_model', 'requested_id': identity,
            'selected_id': entry['id'], 'selected_sha256': expected,
            'historical_variant_bytes_preserved_by_export': identity == entry['id'],
            'view_sha256': storage.sha(view_raw), 'output': str(destination)}


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--view', type=Path, required=True)
    p.add_argument('--id', required=True)
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--work-root', type=Path, required=True)
    a = p.parse_args()
    print(json.dumps(export(a.vault, a.view, a.id, a.output, a.work_root), ensure_ascii=False))
