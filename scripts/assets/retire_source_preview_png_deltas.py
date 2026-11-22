"""Retire published preview copies with byte-exact, tested recovery recipes."""
import argparse
import contextlib
import importlib.util
import json
import os
import shutil
import uuid
from pathlib import Path

import audit_source_preview_delta_consumers as consumers
import png_exact_metadata_delta as delta
import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
STAGE = WORK / 'source-preview-png-deltas-stage-20261115'
IMPORTER = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts\source_support_import.py')
LOG = WORK / 'source-preview-deltas-native-published-20261115.log'
TRANSACTION = '736a28ff24e54b488b8fb42e80564381'
JOURNAL = WORK / 'source-preview-png-retirement-20261115.jsonl'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    vault = VAULT.resolve(strict=True)
    plan_raw = (STAGE / 'plan.json').read_bytes()
    plan = json.loads(plan_raw)
    transaction = json.loads((vault / 'metadata/asset-source-support-transactions' / (TRANSACTION + '.json')).read_bytes())
    log = LOG.read_text(encoding='utf8')
    if (transaction.get('state') != 'committed' or transaction.get('plan_sha256') != storage.sha(plan_raw)
            or transaction.get('preview_count') != 327 or len(plan['rows']) != 327
            or 'Verified 12 published source aliases' not in log or '1 passed; 0 failed' not in log):
        raise ValueError('published transaction or native verification missing')
    if args.apply and JOURNAL.exists():
        raise ValueError('retirement journal already exists')
    spec = importlib.util.spec_from_file_location('source_support_import', IMPORTER)
    importer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(importer)
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        audit = consumers.audit(vault, STAGE, published=True)
        pointer_raw = (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes()
        if storage.sha(pointer_raw) != transaction['new_registry_sha256']:
            raise ValueError('another source revision was published')
        catalog_raw = (STAGE / 'catalog.json').read_bytes()
        if storage.sha(catalog_raw) != plan['new_catalog_sha256']:
            raise ValueError('staged catalog changed')
        owners = {x['id']: x for x in json.loads(catalog_raw)['assets']}
        old_names = {r['old'].casefold() for r in plan['rows']}
        if len(old_names) != len(plan['rows']) or any(r['retained'].casefold() in old_names for r in plan['rows']):
            raise ValueError('overlapping preview paths')
        handles, bases = [], {}
        for row in plan['rows']:
            old_rel, keep_rel = row['old'], row['retained']
            if (any(x in (old_rel + keep_rel).casefold() for x in ('witch', 'military', 'authored-frame-batch56'))
                    or not old_rel.casefold().endswith('.png') or not keep_rel.casefold().endswith('.png')
                    or not old_rel.startswith(('normalized/hivemind/', 'originals/unity-purchased/hivemind/'))):
                raise ValueError('preview outside retirement scope')
            owner = owners[row['owner']]
            aliases = {x['retired_id']: x for x in owner['consolidated_sources']}
            for ident in row['aliases']:
                alias = aliases[ident]
                if (alias['original_detail']['preview'] != keep_rel
                        or alias['original_detail']['preview_sha256'] != row['retained_sha256']
                        or alias['original_preview_reconstruction'] != {
                            'original_path': old_rel, 'base_path': keep_rel, 'recipe': row['recipe']}):
                    raise ValueError('published recovery metadata differs')
            old = storage.confined(vault, vault / old_rel)
            keep = storage.confined(vault, vault / keep_rel)
            handle = stack.enter_context(ExclusiveSource(old))
            if keep not in bases:
                bases[keep] = stack.enter_context(storage.locked_source(keep, share_delete=False))
            stream = bases[keep]
            stream.seek(0)
            base_raw = stream.read()
            if (storage.sha(base_raw) != row['retained_sha256'] or handle.sha256() != row['old_sha256']
                    or storage.sha(delta.restore(base_raw, row['recipe'])) != row['old_sha256']):
                raise ValueError('image or reconstruction changed')
            handles.append(handle)
        if (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != pointer_raw:
            raise ValueError('source registry changed')
        result = {'state': 'dry_run_passed', 'files': len(handles),
                  'logical_bytes': sum(x['old_bytes'] for x in plan['rows']),
                  'promotion_catalogs': audit['promotion_catalogs']}
        if not args.apply:
            print(json.dumps(result))
            return
        directory = ensure_vault_directory(vault, ['metadata', 'asset-source-support-transactions'])
        recovery = directory / ('source-preview-png-recovery-' + uuid.uuid4().hex + '.json')
        doc = {'schema': 'openrpg.source-preview-png-recovery.v1', 'transaction': TRANSACTION,
               'plan_sha256': storage.sha(plan_raw), 'rows': plan['rows']}
        importer.atomic_write(recovery, importer.canonical_json(doc))
        before = shutil.disk_usage(vault).free
        with JOURNAL.open('x', encoding='utf8') as out:
            def record(item):
                out.write(json.dumps(item, ensure_ascii=False) + '\n')
                out.flush()
                os.fsync(out.fileno())
            record({'state': 'prepared', 'recovery': str(recovery), 'files': len(handles)})
            for row, handle in zip(plan['rows'], handles):
                record({'state': 'verified', 'old': row['old']})
                handle.mark_delete()
                record({'state': 'marked_delete', 'old': row['old']})
    for row in plan['rows']:
        if (vault / row['old']).exists():
            raise ValueError('old preview remains')
        base = storage.confined(vault, vault / row['retained']).read_bytes()
        if storage.sha(delta.restore(base, row['recipe'])) != row['old_sha256']:
            raise ValueError('post-retirement recovery failed')
    result.update(state='removed_verified', recovery=str(recovery),
                  free_delta_observed=shutil.disk_usage(vault).free - before)
    with JOURNAL.open('a', encoding='utf8') as out:
        out.write(json.dumps(result) + '\n')
        out.flush()
        os.fsync(out.fileno())
    print(json.dumps(result))


if __name__ == '__main__':
    main()
