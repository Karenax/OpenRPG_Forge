"""Enumerate registered historical model metadata, excluding active snapshots."""
import json
from pathlib import Path

import vault_storage as storage


def inventory(vault):
    vault = vault.resolve(strict=True)
    pointer = vault / 'metadata/asset-import-registry.v1.json'
    raw = pointer.read_bytes()
    registry = json.loads(raw)
    active = {entry['path'].casefold() for entry in registry['packs'].values()}
    rows, skipped = [], []
    seen = set()
    for pack, entry in sorted(registry['packs'].items()):
        if 'witch' in pack.casefold() or 'military' in pack.casefold():
            skipped.append({'pack': pack, 'reason': 'prior excluded scope'})
            continue
        for prior in entry.get('history', []):
            rel = prior['path']
            if rel.casefold() in active or rel.casefold() in seen:
                raise ValueError('historical path is active or duplicated')
            seen.add(rel.casefold())
            root = storage.confined(vault, vault / rel)
            for name in ('details.v1.json', 'profiles.v1.json'):
                expected = prior['files'][name]
                if not storage.valid_hex(expected, 64):
                    raise ValueError('invalid historical hash')
                if (root / (name + '.gz')).exists():
                    storage.confined(vault, root / (name + '.gz'))
                    skipped.append({'path': (root / name).relative_to(vault).as_posix(), 'reason': 'compressed copy exists'})
                    continue
                path = storage.confined(vault, root / name)
                size = path.stat().st_size
                if size > 64 * 1024 * 1024:
                    skipped.append({'path': path.relative_to(vault).as_posix(), 'reason': 'exceeds native JSON limit'})
                    continue
                rows.append({'pack': pack, 'revision': prior['revision'], 'path': path.relative_to(vault).as_posix(),
                             'sha256': expected, 'bytes': size})
    if pointer.read_bytes() != raw:
        raise ValueError('model registry changed')
    return {'state': 'inventory_only', 'registry_sha256': storage.sha(raw), 'rows': rows, 'skipped': skipped,
            'limitations': 'No payload was read or compressed; historical readers and rollback tools '
                           'must support transparent gzip before any original is retired.'}


if __name__ == '__main__':
    vault = (Path(__file__).resolve().parents[2] / 'OpenRPG_AssetVault')
    output = (Path(__file__).resolve().parents[2] / '.build/asset-conversion/compressible-model-history-20261115.json')
    result = inventory(vault)
    with output.open('x', encoding='utf8') as out:
        json.dump(result, out, indent=2)
        out.write('\n')
    print(json.dumps({'files': len(result['rows']), 'logical_bytes': sum(r['bytes'] for r in result['rows']),
                      'skipped': len(result['skipped'])}))
