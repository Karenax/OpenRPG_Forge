"""Restore indexed model descriptors needed by the immediately previous revision.

The registry is not modified. This is a preparation step for the canonical
importer's existing rollback command, which still performs its own checks.
"""
import argparse
import importlib.util
import json
import pathlib
import sys

import vault_storage as storage
import restore_raw_legacy_glb
from publish_variant_transition import exclusive_storage_lock


def importer_module(path):
    path = pathlib.Path(path).resolve(strict=True)
    sys.path.insert(0, str(path.parent))
    spec = importlib.util.spec_from_file_location('openrpg_canonical_asset_import', path)
    if spec is None or spec.loader is None:
        raise ValueError('cannot load canonical importer')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def restore_previous(vault, pack, expected_revision, importer, verify_cli, raw_recoveries=()):
    vault = pathlib.Path(vault).resolve(strict=True)
    verify_cli = pathlib.Path(verify_cli).resolve(strict=True)
    importer.safe_id(pack)
    if not storage.valid_hex(expected_revision, 64):
        raise ValueError('invalid expected revision')
    with importer.locked(vault), exclusive_storage_lock(vault):
        raw_rows = {}
        for recovery in raw_recoveries:
            path = storage.confined(vault, pathlib.Path(recovery))
            doc = json.loads(path.read_bytes())
            if doc.get('schema') != 'openrpg.raw-glb-retirement-recovery.v1':
                raise ValueError('unsupported raw recovery record')
            for row in doc['rows']:
                key = (row['old'].replace('\\', '/').casefold(), row['old_sha256'])
                if key in raw_rows:
                    raise ValueError('ambiguous raw recovery record')
                raw_rows[key] = row
        index = storage.confined(vault, vault / 'metadata/asset-import-registry.v1.json')
        before = index.read_bytes()
        registry = importer.registry(vault)
        current = registry['packs'].get(pack)
        if not current or current.get('revision') != expected_revision:
            raise ValueError('rollback revision conflict')
        transaction = current.get('transaction')
        if not isinstance(transaction, str) or not storage.valid_hex(transaction, 32):
            raise ValueError('invalid current transaction')
        journal = importer.read(storage.confined(vault, vault / 'metadata/asset-import-history' / (transaction + '.json')))
        if journal.get('state') != 'committed' or journal.get('pack_id') != pack or journal.get('next') != current:
            raise ValueError('invalid rollback journal')
        previous = journal.get('previous')
        if previous is None:
            raise ValueError('previous revision is absent')
        root = storage.confined(vault, vault / previous['path'])
        _, details_raw = importer.historical_snapshot_bytes(vault, root, 'details.v1.json', previous['files']['details.v1.json'])
        importer.historical_snapshot_bytes(vault, root, 'profiles.v1.json', previous['files']['profiles.v1.json'])
        details = json.loads(details_raw)
        importer.check_consolidated_cards(vault, pack, details, registry)
        missing = []
        for card in details['assets']:
            path = pathlib.Path(card['model_path'])
            if not path.is_absolute() or '..' in path.parts or not path.is_relative_to(vault):
                raise ValueError('rollback model outside Vault')
            storage.confined(vault, path.parent)
            pin = card['model_sha256']
            if not storage.valid_hex(pin, 64):
                raise ValueError('invalid model SHA')
            if not path.exists():
                missing.append((path, pin))
        if index.read_bytes() != before:
            raise ValueError('registry changed during preparation')
        restored = []
        for path, pin in missing:
            if index.read_bytes() != before:
                raise ValueError('registry changed during restoration')
            key = (str(path).replace('\\', '/').casefold(), pin)
            if key in raw_rows:
                restored.append(restore_raw_legacy_glb.restore(vault, raw_rows[key], verify_cli))
            else:
                restored.append(storage.restore_descriptor(vault, path, pin, verify_cli))
        if index.read_bytes() != before:
            raise ValueError('registry changed during restoration')
    return {'state': 'prepared', 'pack_id': pack, 'expected_revision': expected_revision,
            'previous_revision': previous['revision'], 'restored': restored,
            'rollback_applied': False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=pathlib.Path, required=True)
    parser.add_argument('--pack', required=True)
    parser.add_argument('--expected-revision', required=True)
    parser.add_argument('--importer', type=pathlib.Path, required=True)
    parser.add_argument('--verify-cli', type=pathlib.Path, required=True)
    parser.add_argument('--raw-recovery', type=pathlib.Path, action='append', default=[])
    args = parser.parse_args()
    result = restore_previous(args.vault, args.pack, args.expected_revision,
                              importer_module(args.importer), args.verify_cli, args.raw_recovery)
    print(json.dumps(result, ensure_ascii=False))


if __name__ == '__main__':
    main()
