"""Restore exact model history JSON files from their pinned gzip sidecars."""
import argparse
import gzip
import json
import os
import sys
from pathlib import Path

import vault_storage as storage
from publish_variant_transition import exclusive_storage_lock

MAX_JSON = 64 * 1024 * 1024


def recover(vault, entry, apply=False):
    vault = vault.resolve(strict=True)
    root = storage.confined(vault, vault / entry['path'])
    prepared = []
    for name in ('details.v1.json', 'profiles.v1.json'):
        expected = entry['files'][name]
        if not storage.valid_hex(expected, 64):
            raise ValueError('invalid historical SHA')
        target = root / name
        if target.exists():
            raw = storage.confined(vault, target).read_bytes()
            state = 'already_present'
        else:
            compressed = storage.confined(vault, root / (name + '.gz'))
            if compressed.stat().st_size > MAX_JSON:
                raise ValueError('gzip input exceeds limit')
            with gzip.open(compressed, 'rb') as stream:
                raw = stream.read(MAX_JSON + 1)
            state = 'restorable'
        if len(raw) > MAX_JSON or storage.sha(raw) != expected:
            raise ValueError('historical metadata hash or size differs')
        prepared.append((target, raw, state))
    if apply:
        for target, raw, state in prepared:
            if state != 'restorable':
                continue
            with target.open('xb') as stream:
                stream.write(raw)
                stream.flush()
                os.fsync(stream.fileno())
            if target.read_bytes() != raw:
                raise ValueError('historical restore readback failed')
    return [state if not apply or state == 'already_present' else 'restored' for _, _, state in prepared]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--pack', required=True)
    p.add_argument('--revision', required=True)
    p.add_argument('--apply', action='store_true')
    a = p.parse_args()
    vault = a.vault.resolve(strict=True)
    sys.path.insert(0, r'E:\CodexData\skills\openrpg-import-assets\scripts')
    import asset_import
    with asset_import.locked(vault), exclusive_storage_lock(vault):
        raw = (vault / 'metadata/asset-import-registry.v1.json').read_bytes()
        pack = json.loads(raw)['packs'][a.pack]
        entries = [x for x in [pack] + pack.get('history', []) if x['revision'] == a.revision]
        if len(entries) != 1:
            raise ValueError('revision missing or ambiguous')
        states = recover(vault, entries[0], a.apply)
        if (vault / 'metadata/asset-import-registry.v1.json').read_bytes() != raw:
            raise ValueError('registry changed')
    print(json.dumps({'states': states, 'revision': a.revision}))


if __name__ == '__main__':
    main()
