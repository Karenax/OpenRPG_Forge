"""Compress inactive source catalogs individually, retaining exact restoration.

Run once from a pinned inventory. Work is sequential and Vault locks are
released after each small batch. Interrupted runs can resume from the journal.
"""
import argparse
import contextlib
import json
import os
import shutil
import sys
import uuid
from pathlib import Path

import audit_prior_source_catalogs as audit_tool
import compact_prior_source_catalog as compact
import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_variant_transition import exclusive_storage_lock

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
INVENTORY = WORK / 'prior-source-catalogs-inventory-20261115.json'
AUDIT = WORK / 'prior-source-catalogs-active-audit-20261115.json'
JOURNAL = WORK / 'prior-source-catalogs-compaction-20261115.jsonl'
TEMP = WORK / 'prior-source-catalogs-batch-temp.zip'
SCRIPTS = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts')


def read_completed(journal):
    done = {}
    if journal.exists():
        for line in journal.read_text(encoding='utf8').splitlines():
            item = json.loads(line)
            if item.get('state') == 'removed_verified':
                done[item['sha256']] = item
    return done


def record(stream, item):
    stream.write(json.dumps(item, ensure_ascii=False) + '\n')
    stream.flush()
    os.fsync(stream.fileno())


def validate_completed(vault, row, item):
    old = vault / row['path']
    archive = vault / row['archive']
    if old.exists():
        raise ValueError('completed original reappeared: ' + row['path'])
    archive = storage.confined(vault, archive)
    if storage.sha(archive.read_bytes()) != item['archive_sha256']:
        raise ValueError('completed archive differs: ' + row['archive'])
    compact.validate(archive, row['sha256'], row['path'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apply', action='store_true')
    parser.add_argument('--batch-size', type=int, default=25)
    a = parser.parse_args()
    if not 1 <= a.batch_size <= 50:
        raise ValueError('batch size must be 1..50')
    vault = VAULT.resolve(strict=True)
    inventory_raw, audit_raw = INVENTORY.read_bytes(), AUDIT.read_bytes()
    inventory, initial = json.loads(inventory_raw), json.loads(audit_raw)
    if (initial['state'] != 'audited' or initial['source_registry_sha256'] != inventory['source_registry_sha256']
            or initial['model_registry_sha256'] != inventory['model_registry_sha256']):
        raise ValueError('inventory and audit differ')
    eligible = set(initial['eligible_paths'])
    rows = [r for r in inventory['rows'] if r['path'].casefold() in eligible]
    if len(rows) != len(eligible) or len({r['archive'].casefold() for r in rows}) != len(rows):
        raise ValueError('eligible inventory is ambiguous')
    done = read_completed(JOURNAL)
    # Check prior results only when resuming; never infer completion from a lock.
    for row in rows:
        if row['sha256'] in done:
            validate_completed(vault, row, done[row['sha256']])
    pending = [r for r in rows if r['sha256'] not in done]
    if TEMP.exists():
        raise ValueError('temporary archive remains from an interrupted run')
    if not a.apply:
        print(json.dumps({'state': 'plan_only', 'pending': len(pending),
                          'logical_bytes': sum(r['bytes'] for r in pending), 'already_done': len(done)}))
        return
    sys.path.insert(0, str(SCRIPTS))
    import source_support_import
    before = shutil.disk_usage(vault).free
    total = len(rows)
    for offset in range(0, len(pending), a.batch_size):
        subset = pending[offset:offset + a.batch_size]
        with source_support_import.shared_import_lock(vault), exclusive_storage_lock(vault):
            fresh = audit_tool.audit(vault, inventory)
            if (fresh['source_registry_sha256'] != initial['source_registry_sha256']
                    or fresh['model_registry_sha256'] != initial['model_registry_sha256']
                    or fresh['overlay_registry_sha256'] != initial['overlay_registry_sha256']
                    or not {r['path'].casefold() for r in subset} <= set(fresh['eligible_paths'])):
                raise ValueError('active reference state changed')
            if INVENTORY.read_bytes() != inventory_raw or AUDIT.read_bytes() != audit_raw:
                raise ValueError('pinned inventory changed')
            with JOURNAL.open('a', encoding='utf8') as journal:
                for row in subset:
                    old = storage.confined(vault, vault / row['path'])
                    archive = vault / row['archive']
                    if archive.exists():
                        raise ValueError('archive exists before retirement: ' + row['archive'])
                    with ExclusiveSource(old) as handle:
                        handle.stream.seek(0)
                        raw = handle.stream.read()
                        if len(raw) != row['bytes'] or storage.sha(raw) != row['sha256']:
                            raise ValueError('historic catalog differs: ' + row['path'])
                        compact.create_bytes(raw, TEMP, row['path'], row['sha256'])
                        prepared = TEMP.read_bytes()
                        archive_parent = storage.confined(vault, archive.parent)
                        partial = archive_parent / (archive.name + '.partial-' + uuid.uuid4().hex)
                        with partial.open('xb') as out:
                            out.write(prepared)
                            out.flush()
                            os.fsync(out.fileno())
                        if partial.read_bytes() != prepared or compact.validate(partial, row['sha256'], row['path']) != raw:
                            raise ValueError('archive verification failed: ' + row['archive'])
                        if archive.exists():
                            raise ValueError('archive appeared during preparation')
                        os.replace(partial, archive)
                        record(journal, {'state': 'archive_verified', 'sha256': row['sha256'],
                                         'original': row['path'], 'archive': row['archive'],
                                         'archive_sha256': storage.sha(prepared)})
                        if handle.sha256() != row['sha256']:
                            raise ValueError('historic catalog changed before removal')
                        handle.mark_delete()
                    if (vault / row['path']).exists():
                        raise ValueError('catalog remains after removal')
                    compact.validate(archive, row['sha256'], row['path'])
                    item = {'state': 'removed_verified', 'sha256': row['sha256'],
                            'original': row['path'], 'archive': row['archive'],
                            'original_bytes': row['bytes'], 'archive_bytes': len(prepared),
                            'archive_sha256': storage.sha(prepared)}
                    record(journal, item)
                    TEMP.unlink()
                    done[row['sha256']] = item
                    if len(done) % 10 == 0 or len(done) == total:
                        print(f'Historical catalogs compacted: {len(done)}/{total}', flush=True)
    print(json.dumps({'state': 'completed_inventory', 'compacted': len(done),
                      'free_delta_observed': shutil.disk_usage(vault).free - before}))


if __name__ == '__main__':
    main()
