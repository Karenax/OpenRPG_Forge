"""Publish pinned overlay extensions without deleting candidate files."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import uuid

from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from unity_shared_overlay import UnitySourceResolver, changed_overlay_rows, configured_resolver
import vault_storage as storage


def publish(vault, manifests, importer, apply=False):
    vault = vault.resolve(strict=True)
    registry = storage.confined(vault, vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        prior = registry.read_bytes()
        doc = json.loads(prior)
        if doc.get('schema') != 'openrpg.unity-shared-overlay-registry.v1':
            raise ValueError('invalid registry')
        changes, old_paths, records = [], set(), []
        for path in manifests:
            raw = path.read_bytes()
            new = json.loads(raw)
            root = new['source_root']
            matches = [(i, r) for i, r in enumerate(doc['overlays']) if r['source_root'].casefold() == root.casefold()]
            if len(matches) != 1:
                raise ValueError('existing root not unique')
            index, previous_record = matches[0]
            previous_raw = storage.confined(vault, vault/previous_record['manifest']).read_bytes()
            if storage.sha(previous_raw) != previous_record['sha256']:
                raise ValueError('previous manifest changed')
            previous = json.loads(previous_raw)
            for key in ('directories', 'logical_bytes', 'source_registry_sha256', 'comparison_sha256'):
                if new.get(key) != previous.get(key):
                    raise ValueError('overlay contract changed')
            count = new['shared_files'] - previous['shared_files']
            if count <= 0:
                raise ValueError('empty extension')
            selected = changed_overlay_rows(new, previous, count)
            for item in selected:
                old = (Path(root)/item['logical']).as_posix()
                key = old.casefold()
                if key in old_paths:
                    raise ValueError('duplicate original path')
                old_paths.add(key)
                changes.append({'old':old, 'retained':item['vault_path'],
                                'sha256':item['sha256'], 'bytes':item['bytes']})
            records.append((index, path, raw, root))
        if any(row['retained'].casefold() in old_paths for row in changes):
            raise ValueError('retained file is being redirected')
        for row in changes:
            for rel in (row['old'], row['retained']):
                path = storage.confined(vault, vault/rel)
                stream = stack.enter_context(storage.locked_source(path, share_delete=False))
                if (os.fstat(stream.fileno()).st_size != row['bytes'] or
                        hashlib.file_digest(stream, 'sha256').hexdigest() != row['sha256']):
                    raise ValueError('payload changed: '+rel)
        replacing = {x[0] for x in records}
        for index, record in enumerate(doc['overlays']):
            if index in replacing:
                continue
            raw = storage.confined(vault, vault/record['manifest']).read_bytes()
            if storage.sha(raw) != record['sha256']:
                raise ValueError('registered manifest changed')
            if any(x['vault_path'].casefold() in old_paths for x in json.loads(raw)['files']):
                raise ValueError('other overlay uses old payload')
        if registry.read_bytes() != prior or any(p.read_bytes() != raw for _,p,raw,_ in records):
            raise ValueError('inputs changed')
        result = {'state':'dry_run_passed', 'packages':len(records), 'aliases':len(changes), 'files_removed':0}
        if not apply:
            return result
        out = ensure_vault_directory(vault, ['metadata', 'unity-shared-overlays'])
        updated = dict(doc, overlays=list(doc['overlays']))
        for index, _, raw, root in records:
            pin = storage.sha(raw)
            dest = out/(pin+'.json')
            if dest.exists() and dest.read_bytes() != raw:
                raise ValueError('manifest collision')
            if not dest.exists():
                with dest.open('xb') as f:
                    f.write(raw); f.flush(); os.fsync(f.fileno())
            UnitySourceResolver(vault, dest, pin)
            updated['overlays'][index] = {'source_root':root, 'manifest':dest.relative_to(vault).as_posix(), 'sha256':pin}
        new_raw = importer.canonical_json(updated)
        txdir = ensure_vault_directory(vault, ['metadata', 'unity-shared-overlay-transactions'])
        txid = uuid.uuid4().hex
        tx = txdir/(txid+'.json')
        receipt = {'schema':'openrpg.unity-shared-overlay-transaction.v1', 'state':'prepared',
                   'transaction':txid, 'prior_registry':doc, 'prior_sha256':storage.sha(prior),
                   'new_registry_sha256':storage.sha(new_raw), 'changes':changes, 'files_removed':0}
        importer.atomic_write(tx, importer.canonical_json(receipt))
        if registry.read_bytes() != prior:
            raise ValueError('registry changed before publication')
        importer.atomic_write(registry, new_raw)
        if registry.read_bytes() != new_raw:
            raise ValueError('registry readback differs')
        for _,_,raw,root in records:
            resolver = configured_resolver(vault, vault/root)
            if resolver is None or storage.sha(resolver.manifest_raw) != storage.sha(raw):
                raise ValueError('published resolver differs')
        receipt['state'] = 'committed'
        importer.atomic_write(tx, importer.canonical_json(receipt))
        return dict(result, state='published', transaction=txid, registry_sha256=storage.sha(new_raw))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--manifest', type=Path, action='append', required=True)
    parser.add_argument('--importer-sha256', required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--apply', action='store_true')
    mode.add_argument('--dry-run', action='store_true', help='Validate only; do not modify the Vault')
    args = parser.parse_args()
    print(json.dumps(publish(args.vault, args.manifest, importer_module(args.importer_sha256), args.apply)))
