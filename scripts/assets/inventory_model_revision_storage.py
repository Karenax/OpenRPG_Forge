"""Inventory model revision metadata by registry role, without following links."""
import json
import os
from pathlib import Path

import vault_storage as storage


def is_directory(entry):
    return entry.is_dir(follow_symlinks=False) and not entry.stat(follow_symlinks=False).st_file_attributes & 0x400


def inventory(vault):
    vault = vault.resolve(strict=True)
    ptr = vault / 'metadata/asset-import-registry.v1.json'
    raw = ptr.read_bytes()
    registry = json.loads(raw)
    roles = {}
    for pack, entry in registry['packs'].items():
        current = entry['path'].casefold()
        if current in roles:
            raise ValueError('duplicate active revision path')
        roles[current] = 'active'
        for old in entry.get('history', []):
            path = old['path'].casefold()
            if path in roles:
                raise ValueError('duplicate registered revision path')
            roles[path] = 'history'
    root = storage.confined(vault, vault / 'metadata/asset-import-revisions')
    rows, errors = [], []
    with os.scandir(root) as packs:
        for pack in packs:
            if not is_directory(pack):
                continue
            with os.scandir(pack.path) as revisions:
                for revision in revisions:
                    if not is_directory(revision) or not storage.valid_hex(revision.name, 64):
                        continue
                    rel = f'metadata/asset-import-revisions/{pack.name}/{revision.name}'
                    role = roles.get(rel.casefold(), 'unregistered')
                    files = {}
                    for name in ('details.v1.json', 'profiles.v1.json'):
                        path = Path(revision.path) / name
                        try:
                            st = path.lstat()
                            if st.st_file_attributes & 0x400 or not path.is_file():
                                raise ValueError('nonregular or reparse point')
                            files[name] = st.st_size
                        except (FileNotFoundError, ValueError) as exc:
                            errors.append({'path': rel + '/' + name, 'reason': str(exc)})
                    rows.append({'path': rel, 'role': role, 'files': files})
    if ptr.read_bytes() != raw:
        raise ValueError('registry changed')
    return {'state': 'inventory_only', 'registry_sha256': storage.sha(raw), 'rows': rows,
            'errors': errors, 'limitations': 'Sizes and registry roles only. Historical model lookups '
                    'use these files; presence alone does not make a revision removable.'}


if __name__ == '__main__':
    vault = (Path(__file__).resolve().parents[2] / 'OpenRPG_AssetVault')
    out = (Path(__file__).resolve().parents[2] / '.build/asset-conversion/model-revision-storage-20261115.json')
    result = inventory(vault)
    with out.open('x', encoding='utf8') as stream:
        json.dump(result, stream, indent=2)
        stream.write('\n')
    summary = {}
    for row in result['rows']:
        value = summary.setdefault(row['role'], {'revisions': 0, 'bytes': 0})
        value['revisions'] += 1
        value['bytes'] += sum(row['files'].values())
    print(json.dumps({'roles': summary, 'errors': len(result['errors'])}))
