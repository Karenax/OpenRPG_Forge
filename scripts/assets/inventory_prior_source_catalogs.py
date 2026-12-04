"""Inventory inactive source-support revisions without following reparse points."""
import json
import os
from pathlib import Path

import vault_storage as storage

VAULT = (Path(__file__).resolve().parents[2] / 'OpenRPG_AssetVault')
OUTPUT = (Path(__file__).resolve().parents[2] / '.build/asset-conversion/prior-source-catalogs-inventory-20261115.json')


def inventory(vault):
    vault = vault.resolve(strict=True)
    pointer_path = vault / 'metadata/asset-source-support-registry.v1.json'
    model_path = vault / 'metadata/asset-import-registry.v1.json'
    pointer_raw, model_raw = pointer_path.read_bytes(), model_path.read_bytes()
    active = json.loads(pointer_raw)['path'].casefold()
    root = storage.confined(vault, vault / 'metadata/asset-source-support-revisions')
    rows, skipped = [], []
    with os.scandir(root) as entries:
        for entry in entries:
            if not entry.is_dir(follow_symlinks=False) or entry.stat(follow_symlinks=False).st_file_attributes & 0x400:
                continue
            sha = entry.name.lower()
            if not storage.valid_hex(sha, 64):
                continue
            rel = f'metadata/asset-source-support-revisions/{sha}/source-support.v1.json'
            if rel.casefold() == active:
                continue
            path = Path(entry.path) / 'source-support.v1.json'
            try:
                stat = path.lstat()
            except FileNotFoundError:
                continue
            if stat.st_file_attributes & 0x400 or not path.is_file():
                skipped.append({'path': rel, 'reason': 'nonregular or reparse point'})
                continue
            archive_rel = f'metadata/asset-source-support-transactions/compressed-source-catalog-{sha[:8]}.zip'
            if (vault / archive_rel).exists():
                skipped.append({'path': rel, 'reason': 'archive name already exists'})
                continue
            rows.append({'path': rel, 'sha256': sha, 'bytes': stat.st_size, 'archive': archive_rel})
    rows.sort(key=lambda row: (-row['bytes'], row['path']))
    if pointer_path.read_bytes() != pointer_raw or model_path.read_bytes() != model_raw:
        raise ValueError('registry changed')
    return {'state': 'inventory_only', 'source_registry_sha256': storage.sha(pointer_raw),
            'model_registry_sha256': storage.sha(model_raw), 'active_path': active,
            'rows': rows, 'skipped': skipped,
            'limitations': 'Presence and directory names only; file hashes and consumers must be checked before retirement.'}


def main():
    result = inventory(VAULT)
    with OUTPUT.open('x', encoding='utf8') as out:
        json.dump(result, out, ensure_ascii=False, indent=2)
        out.write('\n')
    print(json.dumps({'inactive_revisions': len(result['rows']),
                      'logical_bytes': sum(r['bytes'] for r in result['rows']),
                      'skipped': len(result['skipped'])}))


if __name__ == '__main__':
    main()
