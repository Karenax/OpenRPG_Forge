"""Retire exact matching files from the superseded Cathedral partial attempt."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import shutil
import uuid

import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from retire_relinked_source_copies import active_references
from unity_shared_overlay import inventory_tree

PREFIX = 'normalized/hivemind/modular-gothic-cathedral-variant-51ac51986debd0de-source-authored-frames-batch56-'
OLD = PREFIX + 'v1.partial'
KEEP = PREFIX + 'v2.partial'
UNIQUE = 'review/material-pixel-verification/5bc1966cc7e707e8b18b8a0e513190a1062b4547d10640cd51356c3b3455fc19.json'


def run(vault, importer, journal, apply):
    vault = vault.resolve(strict=True)
    if os.name != 'nt' or str(vault).casefold() != 'f:\\openrpg_assetvault':
        raise ValueError('unexpected vault')
    old = storage.confined(vault, vault / OLD)
    keep = storage.confined(vault, vault / KEEP)
    files, _ = inventory_tree(old)
    kept, _ = inventory_tree(keep)
    if len(files) != 14 or set(files) - set(kept) != {UNIQUE} or len(kept) <= len(files):
        raise ValueError('partial attempts changed since examination')
    matches = sorted(set(files) & set(kept))
    if len(matches) != 13 or not all(x.startswith(('models/', 'previews/', 'evidence/', 'review/')) for x in matches):
        raise ValueError('unexpected files in partial attempt')
    rows = [{'old': OLD + '/' + rel, 'retained': KEEP + '/' + rel} for rel in matches]
    before = shutil.disk_usage(vault).free
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        src, models = active_references(vault, {row['old'].casefold() for row in rows})
        handles = []
        for row in rows:
            old_path = storage.confined(vault, vault / row['old'])
            keep_path = storage.confined(vault, vault / row['retained'])
            source = stack.enter_context(ExclusiveSource(old_path))
            target = stack.enter_context(storage.locked_source(keep_path, share_delete=False))
            source_sha = source.sha256()
            if old_path.stat().st_size != keep_path.stat().st_size or source_sha != hashlib.file_digest(target, 'sha256').hexdigest():
                raise ValueError('file bytes differ')
            row.update(sha256=source_sha, bytes=old_path.stat().st_size)
            handles.append(source)
        if ((vault/'metadata/asset-source-support-registry.v1.json').read_bytes() != src or
                (vault/'metadata/asset-import-registry.v1.json').read_bytes() != models):
            raise ValueError('active registry changed')
        if not apply:
            return {'state':'dry_run_passed','files':len(rows),'bytes':sum(r['bytes'] for r in rows)}
        if journal.exists():
            raise ValueError('journal already exists')
        txdir = ensure_vault_directory(vault, ['metadata', 'asset-source-support-transactions'])
        recovery = txdir / ('cathedral-partial-recovery-' + uuid.uuid4().hex + '.json')
        importer.atomic_write(recovery, importer.canonical_json({'state':'prepared', 'rows':rows,
            'source_registry_sha256':storage.sha(src), 'model_registry_sha256':storage.sha(models)}))
        with journal.open('x', encoding='utf8') as out:
            for row, handle in zip(rows, handles):
                out.write(json.dumps({'state':'verified', **row}) + '\n'); out.flush(); os.fsync(out.fileno())
                handle.mark_delete()
                out.write(json.dumps({'state':'marked_delete', 'old':row['old']}) + '\n'); out.flush(); os.fsync(out.fileno())
    if any((vault / row['old']).exists() or not (vault / row['retained']).is_file() for row in rows):
        raise ValueError('post-deletion check failed')
    return {'state':'removed_verified','files':len(rows),'bytes':sum(r['bytes'] for r in rows),
            'recovery':str(recovery),'free_delta_observed':shutil.disk_usage(vault).free-before}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--journal', type=Path, required=True)
    parser.add_argument('--importer-sha256', required=True)
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    print(json.dumps(run(args.vault, importer_module(args.importer_sha256), args.journal, args.apply)))
