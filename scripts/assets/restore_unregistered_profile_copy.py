"""Restore one retired unregistered profile from a pinned identical copy."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import sys

import vault_storage as storage
from publish_variant_transition import exclusive_storage_lock


def restore(vault, receipt, old, apply=False):
    vault = vault.resolve(strict=True)
    receipt = storage.confined(vault, receipt)
    data = json.loads(receipt.read_bytes())
    matches = [x for x in data['rows'] if x['old'].casefold() == old.casefold()]
    if len(matches) != 1:
        raise ValueError('profile mapping missing or ambiguous')
    row = matches[0]
    a, b = PurePosixPath(row['old']), PurePosixPath(row['retained'])
    if (len(a.parts) != 5 or len(b.parts) != 5 or a.parts[:3] != b.parts[:3]
            or a.parts[:2] != ('metadata', 'asset-import-revisions')
            or a.name != 'profiles.v1.json' or b.name != a.name
            or not storage.valid_hex(row['sha256'], 64)):
        raise ValueError('invalid profile mapping')
    sys.path.insert(0, r'E:\CodexData\skills\openrpg-import-assets\scripts')
    import asset_import
    with asset_import.locked(vault), exclusive_storage_lock(vault):
        target_parent = storage.confined(vault, vault/Path(*a.parts[:-1]))
        source = storage.confined(vault, vault/Path(*b.parts))
        with storage.locked_source(source, share_delete=False) as stream:
            payload = stream.read(64*1024*1024 + 1)
        if len(payload) != row['bytes'] or hashlib.sha256(payload).hexdigest() != row['sha256']:
            raise ValueError('retained profile changed')
        target = target_parent/a.name
        if target.exists():
            if storage.sha(storage.confined(vault, target).read_bytes()) != row['sha256']:
                raise ValueError('existing profile differs')
            return {'state':'already_present'}
        if not apply:
            return {'state':'restorable', 'bytes':len(payload)}
        with target.open('xb') as stream:
            stream.write(payload)
            stream.flush()
            os.fsync(stream.fileno())
        if storage.sha(storage.confined(vault, target).read_bytes()) != row['sha256']:
            raise ValueError('restored profile differs')
        return {'state':'restored', 'bytes':len(payload)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--receipt', type=Path, required=True)
    parser.add_argument('--old', required=True)
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    print(json.dumps(restore(args.vault, args.receipt, args.old, args.apply)))
