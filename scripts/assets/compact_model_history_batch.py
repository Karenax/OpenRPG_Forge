"""Compress registered historical model metadata with transparent Studio reads.

The current registry is pinned, active consumers are rechecked in batches,
and every gzip is decoded and hash-checked before the original is retired.
"""
import argparse
import ctypes
import gzip
import json
import os
import shutil
import sys
from pathlib import Path

import audit_compressible_model_history as audit_tool
import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_variant_transition import exclusive_storage_lock

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
INVENTORY = WORK / 'compressible-model-history-20261115.json'
AUDIT = WORK / 'compressible-model-history-audit-20261115.json'
JOURNAL = WORK / 'compressible-model-history-retirement-20261115.jsonl'
SCRIPTS = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts')
IMPORTER_SHA = 'fcd7a301ab6c6b6ddfac44953e1225272ac8551f1a0b25c53a85385713c9535e'
STUDIO_SHA = 'fdadc2def322c8066f5e4a83bc278e023c217ea5c5afb3b0d541f40496433199'
LIMIT = 64 * 1024 * 1024


def cluster_size(root):
    sectors = ctypes.c_uint32()
    bytes_per_sector = ctypes.c_uint32()
    free = ctypes.c_uint32()
    total = ctypes.c_uint32()
    api = ctypes.WinDLL('kernel32', use_last_error=True).GetDiskFreeSpaceW
    api.argtypes = [ctypes.c_wchar_p, ctypes.POINTER(ctypes.c_uint32), ctypes.POINTER(ctypes.c_uint32),
                    ctypes.POINTER(ctypes.c_uint32), ctypes.POINTER(ctypes.c_uint32)]
    api.restype = ctypes.c_int
    if not api(root.anchor, ctypes.byref(sectors), ctypes.byref(bytes_per_sector), ctypes.byref(free), ctypes.byref(total)):
        raise ctypes.WinError(ctypes.get_last_error())
    return sectors.value * bytes_per_sector.value


def saved_allocation(old_bytes, compressed_bytes, cluster):
    allocated = lambda n: ((n + cluster - 1) // cluster) * cluster
    return allocated(old_bytes) - allocated(compressed_bytes)


def read_gzip(path, expected):
    path = Path(path)
    if path.stat().st_size > LIMIT:
        raise ValueError('compressed metadata exceeds limit')
    with gzip.open(path, 'rb') as stream:
        raw = stream.read(LIMIT + 1)
    if len(raw) > LIMIT or storage.sha(raw) != expected:
        raise ValueError('compressed metadata hash or size differs')
    return raw


def append(stream, item):
    stream.write(json.dumps(item, ensure_ascii=False) + '\n')
    stream.flush()
    os.fsync(stream.fileno())


def completed(journal):
    result = {}
    if journal.exists():
        for line in journal.read_text(encoding='utf8').splitlines():
            item = json.loads(line)
            if item.get('state') in ('removed_verified', 'no_allocation_gain'):
                result[item['path'].casefold()] = item
    return result


def gzip_verified_paths(journal):
    if not journal.exists():
        return set()
    return {item['path'].casefold() for line in journal.read_text(encoding='utf8').splitlines()
            if (item := json.loads(line)).get('state') == 'gzip_verified'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apply', action='store_true')
    parser.add_argument('--limit', type=int)
    parser.add_argument('--batch-size', type=int, default=50)
    args = parser.parse_args()
    if not 1 <= args.batch_size <= 50 or args.limit is not None and args.limit <= 0:
        raise ValueError('invalid batch or limit')
    vault = VAULT.resolve(strict=True)
    inv_raw, audit_raw = INVENTORY.read_bytes(), AUDIT.read_bytes()
    inventory, initial = json.loads(inv_raw), json.loads(audit_raw)
    if initial['state'] != 'audited' or initial['model_registry_sha256'] != inventory['registry_sha256']:
        raise ValueError('inventory and audit differ')
    eligible = set(initial['eligible_paths'])
    rows = [r for r in inventory['rows'] if r['path'].casefold() in eligible]
    if len(rows) != len(eligible):
        raise ValueError('eligible paths differ')
    done = completed(JOURNAL)
    previously_verified = gzip_verified_paths(JOURNAL)
    for row in rows:
        previous = done.get(row['path'].casefold())
        if previous and previous['state'] == 'removed_verified':
            if (vault / row['path']).exists():
                raise ValueError('compacted original was restored; inspect before resuming')
            archive = storage.confined(vault, vault / (row['path'] + '.gz'))
            if storage.sha(archive.read_bytes()) != previous['gzip_sha256']:
                raise ValueError('compacted sidecar changed')
            read_gzip(archive, row['sha256'])
    pending = [r for r in rows if r['path'].casefold() not in done]
    if args.limit:
        pending = pending[:args.limit]
    if not args.apply:
        print(json.dumps({'state': 'plan_only', 'selected': len(pending), 'total': len(rows),
                          'already_processed': len(done), 'logical_bytes': sum(x['bytes'] for x in pending)}))
        return
    reader_path = vault / '.forge-storage/deployed-readers.v1.json'
    receipt = json.loads(reader_path.read_bytes())
    storage.verify_deployed_readers(receipt, vault, Path(receipt['reader_cli']))
    if receipt['studio_sha256'] != STUDIO_SHA or storage.sha((SCRIPTS / 'asset_import.py').read_bytes()) != IMPORTER_SHA:
        raise ValueError('gzip-compatible readers are not installed')
    sys.path.insert(0, str(SCRIPTS))
    import asset_import
    cluster = cluster_size(vault)
    before = shutil.disk_usage(vault).free
    processed = 0
    for offset in range(0, len(pending), args.batch_size):
        batch = pending[offset:offset + args.batch_size]
        with asset_import.locked(vault), exclusive_storage_lock(vault):
            fresh = audit_tool.audit(vault, inventory)
            if (fresh['model_registry_sha256'] != initial['model_registry_sha256']
                    or fresh['source_registry_sha256'] != initial['source_registry_sha256']
                    or fresh['overlay_registry_sha256'] != initial['overlay_registry_sha256']
                    or not {r['path'].casefold() for r in batch} <= set(fresh['eligible_paths'])):
                raise ValueError('active consumer state changed')
            if INVENTORY.read_bytes() != inv_raw or AUDIT.read_bytes() != audit_raw:
                raise ValueError('inventory or audit changed')
            with JOURNAL.open('a', encoding='utf8') as journal:
                for row in batch:
                    rel = row['path']
                    if (not rel.startswith('metadata/asset-import-revisions/')
                            or any(x in (row['pack'] + rel).casefold() for x in ('witch', 'military'))
                            or Path(rel).name not in ('details.v1.json', 'profiles.v1.json')):
                        raise ValueError('history outside approved scope')
                    old = vault / rel
                    archive = old.with_name(old.name + '.gz')
                    partial = old.with_name(old.name + '.gz.partial')
                    if partial.exists():
                        raise ValueError('interrupted gzip partial requires inspection: ' + rel)
                    if archive.exists() and not old.exists():
                        if rel.casefold() not in previously_verified:
                            raise ValueError('missing original has no verified-gzip journal')
                        compressed = storage.confined(vault, archive).read_bytes()
                        raw = read_gzip(archive, row['sha256'])
                        if len(raw) != row['bytes']:
                            raise ValueError('recovered file size differs')
                        item = {'state': 'removed_verified', 'path': rel, 'sha256': row['sha256'],
                                'original_bytes': len(raw), 'gzip_bytes': len(compressed),
                                'gzip_sha256': storage.sha(compressed), 'recovered_after_interruption': True}
                        append(journal, item)
                        done[rel.casefold()] = item
                        processed += 1
                        continue
                    old = storage.confined(vault, old)
                    with ExclusiveSource(old) as handle:
                        handle.stream.seek(0)
                        raw = handle.stream.read()
                        if len(raw) != row['bytes'] or storage.sha(raw) != row['sha256']:
                            raise ValueError('historical metadata differs: ' + rel)
                        if archive.exists():
                            compressed = storage.confined(vault, archive).read_bytes()
                            if read_gzip(archive, row['sha256']) != raw:
                                raise ValueError('existing sidecar differs')
                        else:
                            compressed = gzip.compress(raw, compresslevel=6, mtime=0)
                        if saved_allocation(len(raw), len(compressed), cluster) <= 0:
                            if archive.exists():
                                raise ValueError('existing sidecar gives no allocation saving')
                            item = {'state': 'no_allocation_gain', 'path': rel, 'sha256': row['sha256']}
                            append(journal, item)
                            done[rel.casefold()] = item
                            processed += 1
                            continue
                        if not archive.exists():
                            with partial.open('xb') as out:
                                out.write(compressed)
                                out.flush()
                                os.fsync(out.fileno())
                            if partial.read_bytes() != compressed or read_gzip(partial, row['sha256']) != raw:
                                raise ValueError('gzip verification failed')
                            os.replace(partial, archive)
                        append(journal, {'state': 'gzip_verified', 'path': rel, 'sha256': row['sha256'],
                                         'gzip_sha256': storage.sha(compressed)})
                        if handle.sha256() != row['sha256']:
                            raise ValueError('historical original changed')
                        handle.mark_delete()
                    if (vault / rel).exists():
                        raise ValueError('original metadata remains after retirement')
                    if read_gzip(storage.confined(vault, archive), row['sha256']) != raw:
                        raise ValueError('post-retirement gzip verification failed')
                    item = {'state': 'removed_verified', 'path': rel, 'sha256': row['sha256'],
                            'original_bytes': len(raw), 'gzip_bytes': len(compressed),
                            'gzip_sha256': storage.sha(compressed)}
                    append(journal, item)
                    done[rel.casefold()] = item
                    processed += 1
                    if processed % 25 == 0 or processed == len(pending):
                        print(f'Historical model metadata processed: {processed}/{len(pending)}', flush=True)
    print(json.dumps({'state': 'selected_complete', 'processed': processed, 'total_processed': len(done),
                      'free_delta_observed': shutil.disk_usage(vault).free - before, 'cluster_bytes': cluster}))


if __name__ == '__main__':
    main()
