"""Restore original preview PNGs byte-for-byte from a pinned recovery record."""
import argparse
import importlib.util
import json
import os
from pathlib import Path

import png_exact_metadata_delta as delta
import vault_storage as storage
from publish_variant_transition import exclusive_storage_lock


def restore_one(vault, row, dry_run=False):
    vault = vault.resolve(strict=True)
    old = vault / row['old']
    base = storage.confined(vault, vault / row['retained'])
    if (old.is_absolute() is False or not old.is_relative_to(vault) or '..' in Path(row['old']).parts
            or old == base):
        raise ValueError('unsafe recovery path')
    parent = storage.confined(vault, old.parent)
    raw = delta.restore(base.read_bytes(), row['recipe'])
    if storage.sha(raw) != row['old_sha256']:
        raise ValueError('reconstructed hash differs')
    if old.exists():
        if storage.confined(vault, old).read_bytes() != raw:
            raise ValueError('existing image differs')
        return 'already_present'
    if dry_run:
        return 'restorable'
    with (parent / old.name).open('xb') as out:
        out.write(raw)
        out.flush()
        os.fsync(out.fileno())
    if old.read_bytes() != raw:
        raise ValueError('recovery readback differs')
    return 'restored'


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--recovery', type=Path, required=True)
    p.add_argument('--apply', action='store_true')
    a = p.parse_args()
    vault = a.vault.resolve(strict=True)
    recovery = storage.confined(vault, a.recovery)
    if not recovery.is_relative_to(vault / 'metadata/asset-source-support-transactions'):
        raise ValueError('recovery outside transaction directory')
    doc = json.loads(recovery.read_bytes())
    if doc.get('schema') != 'openrpg.source-preview-png-recovery.v1':
        raise ValueError('invalid recovery schema')
    def run():
        counts = {}
        for row in doc['rows']:
            state = restore_one(vault, row, dry_run=not a.apply)
            counts[state] = counts.get(state, 0) + 1
        return counts
    if a.apply:
        importer_path = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts\source_support_import.py')
        spec = importlib.util.spec_from_file_location('source_support_import', importer_path)
        importer = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(importer)
        with importer.shared_import_lock(vault), exclusive_storage_lock(vault):
            counts = run()
    else:
        counts = run()
    print(json.dumps(counts))


if __name__ == '__main__':
    main()
