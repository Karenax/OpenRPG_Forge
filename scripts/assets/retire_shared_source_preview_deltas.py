"""Retire shared source preview PNGs after a recoverable two-registry publish."""
import argparse
import collections
import contextlib
import json
import os
import shutil
import sys
import uuid
from pathlib import Path

import audit_shared_source_preview_deltas as consumers
import png_exact_metadata_delta as delta
import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
STAGE = WORK / 'shared-source-preview-deltas-r03-20261115'
SCRIPTS = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts')
TRANSACTION = '5f70ce53a28c40d3898e7148b90f1151'
JOURNAL = WORK / 'shared-preview-r03-retirement.jsonl'


def check_recovery_references(catalog, docs, plan):
    rows = {r['old'].casefold(): r for r in plan['rows']}
    counts = collections.Counter()
    def check(card, recovery):
        if not isinstance(recovery, dict):
            return
        row = rows.get(str(recovery.get('original_path', '')).casefold())
        if row is None:
            return
        if (recovery != {'original_path': row['old'], 'base_path': row['retained'], 'recipe': row['recipe']}
                or card.get('preview') != row['retained'] or card.get('preview_sha256') != row['retained_sha256']):
            raise ValueError('recovery metadata differs')
        counts[row['old'].casefold()] += 1
    for card in catalog['assets']:
        for recovery in card.get('preview_reconstruction_history', []):
            check(card, recovery)
        for alias in card.get('consolidated_sources', []):
            check(alias['original_detail'], alias.get('original_preview_reconstruction'))
    for details in docs.values():
        for card in details['assets']:
            for alias in card.get('consolidated_sources', []):
                check(alias['original_detail'], alias.get('original_preview_reconstruction'))
    if dict(counts) != plan['reference_counts']:
        raise ValueError('recovery reference coverage differs')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--apply', action='store_true')
    args = p.parse_args()
    vault = VAULT.resolve(strict=True)
    plan_raw = (STAGE / 'plan.json').read_bytes()
    plan = json.loads(plan_raw)
    journal_path = vault / 'metadata/asset-consolidation-history' / (TRANSACTION + '.json')
    publication = json.loads(journal_path.read_bytes())
    source_test = (WORK / 'shared-preview-r03-source-native-published.log').read_text(encoding='utf8')
    model_test = (WORK / 'shared-preview-r03-model-native-published.log').read_text(encoding='utf8')
    if (publication.get('state') != 'committed' or publication.get('stage_sha256') != storage.sha(plan_raw)
            or len(plan['rows']) != 238 or 'Verified 8 published source aliases' not in source_test
            or 'Verified 8 converted-source aliases and 8 source previews' not in model_test
            or '1 passed; 0 failed' not in source_test or '1 passed; 0 failed' not in model_test):
        raise ValueError('publication or native verification missing')
    if args.apply and JOURNAL.exists():
        raise ValueError('retirement journal already exists')
    sys.path.insert(0, str(SCRIPTS))
    import asset_import
    import source_support_import
    with asset_import.locked(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        mr = (vault / 'metadata/asset-import-registry.v1.json').read_bytes()
        sr = (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes()
        if mr.hex() != publication['model_new_hex'] or sr.hex() != publication['source_new_hex']:
            raise ValueError('another registry revision was published')
        audit = consumers.audit(vault, STAGE, published=True)
        if audit['state'] != 'active_consumers_clear':
            raise ValueError('active consumers still reference candidates')
        catalog_raw = (STAGE / 'catalog.json').read_bytes()
        if storage.sha(catalog_raw) != plan['new_catalog_sha256']:
            raise ValueError('source stage changed')
        docs = {}
        for pack, pin in plan['packs'].items():
            raw = (STAGE / pin['file']).read_bytes()
            if storage.sha(raw) != pin['sha256']:
                raise ValueError('model stage changed')
            docs[pack] = json.loads(raw)
        check_recovery_references(json.loads(catalog_raw), docs, plan)
        old_names = {r['old'].casefold() for r in plan['rows']}
        if len(old_names) != 238 or any(r['retained'].casefold() in old_names for r in plan['rows']):
            raise ValueError('overlapping candidates')
        handles, bases = [], {}
        for row in plan['rows']:
            old, keep = row['old'], row['retained']
            if (any(x in (old + keep).casefold() for x in ('witch', 'military', 'authored-frame-batch56'))
                    or not old.casefold().endswith('.png') or not keep.casefold().endswith('.png')
                    or not old.startswith(('normalized/hivemind/', 'originals/unity-purchased/hivemind/'))):
                raise ValueError('candidate outside authorized scope')
            old_path = storage.confined(vault, vault / old)
            keep_path = storage.confined(vault, vault / keep)
            handle = stack.enter_context(ExclusiveSource(old_path))
            if keep_path not in bases:
                bases[keep_path] = stack.enter_context(storage.locked_source(keep_path, share_delete=False))
            stream = bases[keep_path]
            stream.seek(0)
            kept = stream.read()
            if (storage.sha(kept) != row['retained_sha256'] or handle.sha256() != row['old_sha256']
                    or storage.sha(delta.restore(kept, row['recipe'])) != row['old_sha256']):
                raise ValueError('preview or reconstruction differs')
            handles.append(handle)
        if ((vault / 'metadata/asset-import-registry.v1.json').read_bytes() != mr
                or (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != sr):
            raise ValueError('registries changed')
        result = {'state': 'dry_run_passed', 'files': len(handles),
                  'logical_bytes': sum(r['old_bytes'] for r in plan['rows']),
                  'promotion_catalogs': audit['promotion_catalogs']}
        if not args.apply:
            print(json.dumps(result))
            return
        directory = ensure_vault_directory(vault, ['metadata', 'asset-source-support-transactions'])
        recovery = directory / ('source-preview-png-recovery-' + uuid.uuid4().hex + '.json')
        source_support_import.atomic_write(recovery, source_support_import.canonical_json({
            'schema': 'openrpg.source-preview-png-recovery.v1', 'transaction': TRANSACTION,
            'plan_sha256': storage.sha(plan_raw), 'rows': plan['rows']}))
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
            raise ValueError('post-retirement recovery mismatch')
    result.update(state='removed_verified', recovery=str(recovery),
                  free_delta_observed=shutil.disk_usage(vault).free - before)
    with JOURNAL.open('a', encoding='utf8') as out:
        out.write(json.dumps(result) + '\n')
        out.flush()
        os.fsync(out.fileno())
    print(json.dumps(result))


if __name__ == '__main__':
    main()
