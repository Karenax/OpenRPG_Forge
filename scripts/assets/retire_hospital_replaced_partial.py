"""Remove one completely duplicated interrupted Hospital attempt.

This narrowly scoped operation keeps the more complete attempt and records a
recovery map. Registry references, exact contents and bytes are checked again
under locks immediately before deleting each old file.
"""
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

PREFIX = 'normalized/hivemind/modular-abandoned-hospital-builtin-constant-material-remainder2-v1.partial-'
OLD = PREFIX + '39d143777d904e2cb3a9230974677aa0'
KEEP = PREFIX + '3cc60b7fb6d1460090a12b8494012889'
EXPECTED = {
    'models/prefab-sm-cablemesh-68670d804c3ead447ae22759099f3031.glb': '646507b72de01ac765cdc2cded198adb835e16e4e93ced968c56d2c6cd128a66',
    'models/prefab-sm-lightblockercube-abc00000000016807694666305441489.glb': 'edd083b94f81bf3634bb025aa871d9bc70a00c1183651614d35691008d0a89f6',
    'previews/prefab-sm-cablemesh-68670d804c3ead447ae22759099f3031.png': '61b7dc4e685d9f8b88c1815e680f30c918ff923b21303eaca1947170f2b3708c',
    'previews/prefab-sm-lightblockercube-abc00000000016807694666305441489.png': '05080661c62fd3a25d76cac027392e593dbe18bd6e0ae26475ea5f379e27a181',
}


def run(vault, importer, journal, apply):
    vault = vault.resolve(strict=True)
    if os.name != 'nt' or str(vault).casefold() != 'f:\\openrpg_assetvault':
        raise ValueError('unexpected vault')
    old = storage.confined(vault, vault / OLD)
    keep = storage.confined(vault, vault / KEEP)
    files, _ = inventory_tree(old)
    if set(files) != set(EXPECTED):
        raise ValueError('interrupted attempt contents changed')
    retained, _ = inventory_tree(keep)
    if not set(EXPECTED) < set(retained):
        raise ValueError('retained attempt is not more complete')
    rows = [{'old': OLD + '/' + rel, 'retained': KEEP + '/' + rel, 'sha256': sha}
            for rel, sha in EXPECTED.items()]
    before = shutil.disk_usage(vault).free
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        src, models = active_references(vault, {row['old'].casefold() for row in rows})
        handles = []
        for row in rows:
            source = stack.enter_context(ExclusiveSource(storage.confined(vault, vault / row['old'])))
            target = stack.enter_context(storage.locked_source(storage.confined(vault, vault / row['retained']), share_delete=False))
            if source.sha256() != row['sha256'] or hashlib.file_digest(target, 'sha256').hexdigest() != row['sha256']:
                raise ValueError('file SHA differs')
            handles.append(source)
        if ((vault/'metadata/asset-source-support-registry.v1.json').read_bytes() != src or
                (vault/'metadata/asset-import-registry.v1.json').read_bytes() != models):
            raise ValueError('active registry changed')
        if not apply:
            return {'state': 'dry_run_passed', 'files': len(rows)}
        if journal.exists():
            raise ValueError('journal already exists')
        txdir = ensure_vault_directory(vault, ['metadata', 'asset-source-support-transactions'])
        recovery = txdir / ('hospital-partial-recovery-' + uuid.uuid4().hex + '.json')
        importer.atomic_write(recovery, importer.canonical_json({'state':'prepared', 'rows':rows,
            'source_registry_sha256':storage.sha(src), 'model_registry_sha256':storage.sha(models)}))
        with journal.open('x', encoding='utf8') as out:
            for row, handle in zip(rows, handles):
                out.write(json.dumps({'state':'verified', **row}) + '\n'); out.flush(); os.fsync(out.fileno())
                handle.mark_delete()
                out.write(json.dumps({'state':'marked_delete', 'old':row['old']}) + '\n'); out.flush(); os.fsync(out.fileno())
    if any((vault / row['old']).exists() or not (vault / row['retained']).is_file() for row in rows):
        raise ValueError('post-deletion check failed')
    return {'state':'removed_verified', 'files':len(rows), 'recovery':str(recovery),
            'free_delta_observed':shutil.disk_usage(vault).free - before}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--journal', type=Path, required=True)
    parser.add_argument('--importer-sha256', required=True)
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    print(json.dumps(run(args.vault, importer_module(args.importer_sha256), args.journal, args.apply)))
