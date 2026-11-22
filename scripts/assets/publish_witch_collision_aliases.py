"""Retarget five existing delivery aliases to byte-identical Witch collisions."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import uuid

import vault_storage as storage
from delivery_shared_reader import DeliverySharedReader
from exclusive_source_delete import ExclusiveSource
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock

ROOT = 'normalized/hivemind/authored-frame-batch56-v2'
KEPT = 'normalized/hivemind/witch-house-variant-7a87221d80c1a122-source-authored-frames-batch56-v3/collisions/'


def run(vault, audit, stage, importer, apply):
    vault, audit = vault.resolve(strict=True), audit.resolve(strict=True)
    audit_raw = audit.read_bytes()
    rows = [r for r in json.loads(audit_raw)['rows'] if '/assets/g06/collisions/' in r['old']]
    if (len(rows) != 5 or len({x['old'].casefold() for x in rows}) != 5
            or any(not x['old'].startswith(ROOT + '/assets/g06/collisions/')
                   or not x['retained'].startswith(KEPT)
                   or Path(x['old']).name != Path(x['retained']).name
                   or not storage.valid_hex(x['sha256'], 64) for x in rows)):
        raise ValueError('unexpected collision scope')
    registry = storage.confined(vault, vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        before = registry.read_bytes()
        doc = json.loads(before)
        indexes = [i for i, item in enumerate(doc['overlays']) if item['source_root'] == ROOT]
        if len(indexes) != 1:
            raise ValueError('delivery overlay is missing or ambiguous')
        index = indexes[0]
        current = doc['overlays'][index]
        old_raw = storage.confined(vault, vault/current['manifest']).read_bytes()
        if storage.sha(old_raw) != current['sha256']:
            raise ValueError('delivery overlay changed')
        overlay = json.loads(old_raw)
        targets = {r['old'].casefold(): r for r in rows}
        changed = []
        for entry in overlay['files']:
            row = targets.get(entry['vault_path'].casefold())
            if row is None:
                continue
            logical = entry['logical'].replace('\\', '/')
            if logical.startswith('assets/g06/collisions/'):
                continue
            if (not logical.startswith('assets/g14/collisions/') or Path(logical).name != Path(row['old']).name
                    or (entry['sha256'], entry['bytes']) != (row['sha256'], row['bytes'])):
                raise ValueError('unexpected collision alias')
            entry['vault_path'] = row['retained']
            changed.append(logical)
        if len(changed) != 5 or len(set(changed)) != 5:
            raise ValueError('secondary collision alias coverage differs')
        for row in rows:
            original = stack.enter_context(ExclusiveSource(storage.confined(vault, vault/row['old'])))
            if original.sha256() != row['sha256']:
                raise ValueError('original collision changed')
            with storage.locked_source(storage.confined(vault, vault/row['retained']), share_delete=False) as retained:
                if os.fstat(retained.fileno()).st_size != row['bytes'] or hashlib.file_digest(retained, 'sha256').hexdigest() != row['sha256']:
                    raise ValueError('retained collision changed')
        new_raw = importer.canonical_json(overlay)
        if stage.exists() and stage.read_bytes() != new_raw:
            raise ValueError('stage conflict')
        if not stage.exists():
            stage.write_bytes(new_raw)
        reader = DeliverySharedReader(vault, stage, storage.sha(new_raw))
        for logical in changed:
            result = reader.verify_entry(logical)
            row = next(r for r in rows if Path(r['old']).name == Path(logical).name)
            if (result['sha256'], result['bytes']) != (row['sha256'], row['bytes']):
                raise ValueError('staged delivery reader differs')
        if registry.read_bytes() != before or audit.read_bytes() != audit_raw:
            raise ValueError('input changed')
        if not apply:
            return {'state':'dry_run_passed', 'aliases':len(changed), 'files_removed':0}
        directory = ensure_vault_directory(vault, ['metadata','unity-shared-overlays'])
        pin = storage.sha(new_raw)
        target = directory/(pin+'.json')
        if target.exists() and target.read_bytes() != new_raw:
            raise ValueError('manifest conflict')
        if not target.exists():
            with target.open('xb') as f:
                f.write(new_raw); f.flush(); os.fsync(f.fileno())
        updated = dict(doc, overlays=list(doc['overlays']))
        updated['overlays'][index] = {'source_root':ROOT, 'manifest':target.relative_to(vault).as_posix(), 'sha256':pin}
        txid = uuid.uuid4().hex
        txdir = ensure_vault_directory(vault, ['metadata','unity-shared-overlay-transactions'])
        importer.atomic_write(txdir/(txid+'.json'), importer.canonical_json({'state':'prepared',
            'prior_registry':doc, 'prior_sha256':storage.sha(before), 'aliases':changed, 'files_removed':0}))
        if registry.read_bytes() != before:
            raise ValueError('registry changed before swap')
        importer.atomic_write(registry, importer.canonical_json(updated))
        if storage.sha(DeliverySharedReader.from_package(vault,vault/ROOT).resolver.manifest_raw) != pin:
            raise ValueError('published manifest differs')
        return {'state':'published', 'transaction':txid, 'aliases':len(changed), 'files_removed':0}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('vault','audit','stage'):
        parser.add_argument('--'+name, type=Path, required=True)
    parser.add_argument('--importer-sha256', required=True)
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    print(json.dumps(run(args.vault,args.audit,args.stage,importer_module(args.importer_sha256),args.apply)))
