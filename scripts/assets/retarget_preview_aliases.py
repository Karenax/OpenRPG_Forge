"""Retarget existing preview aliases to byte-identical, retained payloads."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import uuid

import vault_storage as storage
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from unity_shared_overlay import UnitySourceResolver, configured_resolver


def run(vault, rows_file, mapping_file, importer, apply):
    vault = vault.resolve(strict=True)
    rows_raw, mapping_raw = rows_file.read_bytes(), mapping_file.read_bytes()
    rows, mapping = json.loads(rows_raw), json.loads(mapping_raw)
    if mapping.get('state') != 'dependency_mapping_only' or not 1 <= len(rows) <= 100:
        raise ValueError('invalid selection')
    lookup = {r['old'].casefold(): r for r in rows}
    if len(lookup) != len(rows) or set(lookup) & {r['retained'].casefold() for r in rows}:
        raise ValueError('overlapping paths')
    for row in rows:
        hospital = (row['old'].startswith('originals/unity-purchased/hivemind/source-support-v1/hospital-rem21-material-v1/previews/') and
                    row['retained'].startswith('normalized/hivemind/modular-abandoned-hospital-v1/previews/') and
                    Path(row['old']).name == Path(row['retained']).name and row['old'].endswith('.png'))
        for key in ('old', 'retained'):
            path = row[key]
            if (not hospital and not path.startswith('candidates/hivemind/')) or any(p in ('', '.', '..') or '\\' in p for p in path.split('/')):
                raise ValueError('unsafe path')
        if not storage.valid_hex(row['sha256'], 64):
            raise ValueError('invalid hash')
    expected = {(x['overlay'].casefold(), x['logical'].casefold(), x['old'].casefold(), x['retained'].casefold())
                for x in mapping['references']}
    if len(expected) != len(mapping['references']) or {x[2] for x in expected} != set(lookup):
        raise ValueError('incomplete alias map')
    registry = storage.confined(vault, vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        before = registry.read_bytes()
        if storage.sha(before) != mapping['registry_sha256']:
            raise ValueError('registry changed')
        doc = json.loads(before)
        owner = 'candidates/hivemind/viking-native-geometry-reuse18-v1/previews'
        changes, found, records = [], set(), []
        for index, entry in enumerate(doc['overlays']):
            raw = storage.confined(vault, vault/entry['manifest']).read_bytes()
            if storage.sha(raw) != entry['sha256']:
                raise ValueError('overlay changed')
            old = json.loads(raw)
            new = json.loads(raw)
            for item in new['files']:
                row = lookup.get(item['vault_path'].casefold())
                if row is None or entry['source_root'].casefold() == owner.casefold():
                    continue
                if (entry['source_root'] + '/' + item['logical']).casefold() == row['old'].casefold():
                    raise ValueError('secondary reference is not an alias')
                key = (entry['source_root'].casefold(), item['logical'].casefold(), row['old'].casefold(), row['retained'].casefold())
                if key not in expected or (item['sha256'], item['bytes']) != (row['sha256'], row['bytes']):
                    raise ValueError('unexpected reference')
                item['vault_path'] = row['retained']
                found.add(key)
                changes.append({'root': entry['source_root'], 'logical': item['logical'], 'old': row['old'], 'retained': row['retained']})
            if new != old:
                out = (json.dumps(new, ensure_ascii=False, indent=2) + '\n').encode('utf8')
                records.append((index, entry['source_root'], out))
        if found != expected:
            raise ValueError('alias coverage changed')
        for row in rows:
            for key in ('old', 'retained'):
                f = stack.enter_context(storage.locked_source(storage.confined(vault, vault/row[key]), share_delete=False))
                if os.fstat(f.fileno()).st_size != row['bytes'] or hashlib.file_digest(f, 'sha256').hexdigest() != row['sha256']:
                    raise ValueError('payload changed')
        if registry.read_bytes() != before or rows_file.read_bytes() != rows_raw or mapping_file.read_bytes() != mapping_raw:
            raise ValueError('inputs changed')
        result = {'state': 'dry_run_passed', 'overlays': len(records), 'aliases': len(changes), 'files_removed': 0}
        if not apply:
            return result
        overlay_dir = ensure_vault_directory(vault, ['metadata', 'unity-shared-overlays'])
        updated = dict(doc, overlays=list(doc['overlays']))
        for index, root, raw in records:
            pin = storage.sha(raw)
            dest = overlay_dir/(pin+'.json')
            if dest.exists() and dest.read_bytes() != raw:
                raise ValueError('manifest collision')
            if not dest.exists():
                with dest.open('xb') as f:
                    f.write(raw); f.flush(); os.fsync(f.fileno())
            UnitySourceResolver(vault, dest, pin)
            updated['overlays'][index] = {'source_root':root, 'manifest':dest.relative_to(vault).as_posix(), 'sha256':pin}
        after = importer.canonical_json(updated)
        txid = uuid.uuid4().hex
        txdir = ensure_vault_directory(vault, ['metadata', 'unity-shared-overlay-transactions'])
        receipt = txdir/(txid+'.json')
        importer.atomic_write(receipt, importer.canonical_json({'state':'prepared','prior_registry':doc,
            'prior_sha256':storage.sha(before),'new_registry_sha256':storage.sha(after),'changes':changes,'files_removed':0}))
        if registry.read_bytes() != before:
            raise ValueError('registry changed before publication')
        importer.atomic_write(registry, after)
        if registry.read_bytes() != after:
            raise ValueError('registry readback failed')
        for _, root, raw in records:
            resolver = configured_resolver(vault, vault/root)
            if resolver is None or storage.sha(resolver.manifest_raw) != storage.sha(raw):
                raise ValueError('published overlay readback failed')
        return dict(result, state='published', transaction=txid)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--rows', type=Path, required=True)
    p.add_argument('--mapping', type=Path, required=True)
    p.add_argument('--importer-sha256', required=True)
    mode = p.add_mutually_exclusive_group(required=True)
    mode.add_argument('--dry-run', action='store_true')
    mode.add_argument('--apply', action='store_true')
    a = p.parse_args()
    print(json.dumps(run(a.vault, a.rows, a.mapping, importer_module(a.importer_sha256), a.apply)))
