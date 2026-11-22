"""Retire the 25 pinned duplicate collision files in one delivery package."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import shutil
import uuid

import vault_storage as storage
from delivery_shared_reader import DeliverySharedReader
from exclusive_source_delete import ExclusiveSource
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from retire_relinked_source_copies import active_references

ROOT = 'normalized/hivemind/authored-frame-batch56-v2'


def run(vault, plan_path, proof_path, importer, journal, apply):
    vault = vault.resolve(strict=True)
    if os.name != 'nt' or str(vault).casefold() != r'f:\openrpg_assetvault':
        raise ValueError('unexpected vault')
    raw = plan_path.read_bytes(); plan = json.loads(raw); rows = plan['rows']
    proof_raw = proof_path.read_bytes(); proof = json.loads(proof_raw)
    targets = {row['old'].casefold() for row in rows}
    if (plan.get('schema') != 'openrpg.delivery-dependency-sharing-plan.v1' or len(rows) != 25 or
            len(targets) != len(rows) or targets & {row['retained'].casefold() for row in rows} or
            proof.get('state') != 'published_delivery_reader_verified' or proof.get('pairs') != len(rows) or
            proof.get('entries_verified') != 2 * len(rows) or proof.get('old_paths_locked') != len(rows)):
        raise ValueError('invalid delivery sharing proof')
    for row in rows:
        old, keep = Path(row['old']), Path(row['retained'])
        if (not row['old'].startswith(ROOT + '/assets/') or not row['retained'].startswith(ROOT + '/assets/') or
                '/collisions/' not in row['old'] or '/collisions/' not in row['retained'] or
                old.name.casefold() != keep.name.casefold() or old.suffix.casefold() != '.glb' or
                '..' in old.parts or '..' in keep.parts or not storage.valid_hex(row['sha256'],64) or
                type(row['bytes']) is not int or row['bytes'] < 1):
            raise ValueError('mapping outside duplicate-collision scope')
    registry = storage.confined(vault, vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        overlay_raw = registry.read_bytes()
        reader = DeliverySharedReader.from_package(vault, vault/ROOT)
        if storage.sha(reader.resolver.manifest_raw) != proof['published_manifest_sha256']:
            raise ValueError('published overlay changed')
        source, models = active_references(vault, targets)
        handles = []
        for row in rows:
            old = storage.confined(vault,vault/row['old'])
            keep = storage.confined(vault,vault/row['retained'])
            relative = row['old'][len(ROOT)+1:]
            if reader.resolver.entries.get(relative.casefold()) != (Path(row['retained']),row['sha256'],row['bytes']):
                raise ValueError('published sharing differs')
            original = stack.enter_context(ExclusiveSource(old))
            retained = stack.enter_context(storage.locked_source(keep,share_delete=False))
            if (old.stat().st_size != row['bytes'] or keep.stat().st_size != row['bytes'] or
                    original.sha256() != row['sha256'] or hashlib.file_digest(retained,'sha256').hexdigest() != row['sha256']):
                raise ValueError('collision payload changed')
            check = reader.verify_entry(relative)
            if (check['sha256'],check['bytes']) != (row['sha256'],row['bytes']):
                raise ValueError('delivery reader differs')
            handles.append(original)
        if (registry.read_bytes()!=overlay_raw or plan_path.read_bytes()!=raw or proof_path.read_bytes()!=proof_raw or
                (vault/'metadata/asset-source-support-registry.v1.json').read_bytes()!=source or
                (vault/'metadata/asset-import-registry.v1.json').read_bytes()!=models):
            raise ValueError('inputs changed during checks')
        result = {'files':len(rows),'logical_bytes':sum(row['bytes'] for row in rows)}
        if not apply:return dict(result,state='dry_run_passed')
        if journal.exists():raise ValueError('journal already exists')
        txdir = ensure_vault_directory(vault,['metadata','asset-source-support-transactions'])
        recovery = txdir/('delivery-collision-recovery-'+uuid.uuid4().hex+'.json')
        importer.atomic_write(recovery,importer.canonical_json({'state':'prepared','rows':rows,
            'overlay_registry_sha256':storage.sha(overlay_raw),'source_registry_sha256':storage.sha(source),
            'model_registry_sha256':storage.sha(models),'plan_sha256':storage.sha(raw)}))
        before = shutil.disk_usage(vault).free
        with journal.open('x',encoding='utf8') as out:
            for row,handle in zip(rows,handles):
                out.write(json.dumps({'state':'verified','old':row['old']})+'\n');out.flush();os.fsync(out.fileno())
                handle.mark_delete()
                out.write(json.dumps({'state':'marked_delete','old':row['old']})+'\n');out.flush();os.fsync(out.fileno())
    reader = DeliverySharedReader.from_package(vault,vault/ROOT)
    for row in rows:
        if (vault/row['old']).exists():raise ValueError('old duplicate remains')
        check = reader.verify_entry(row['old'][len(ROOT)+1:])
        if (check['sha256'],check['bytes']) != (row['sha256'],row['bytes']):raise ValueError('post-retirement reader differs')
    return dict(result,state='removed_verified',recovery=str(recovery),
                free_delta_observed=shutil.disk_usage(vault).free-before)


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','plan','proof','journal'):parser.add_argument('--'+name,type=Path,required=True)
    parser.add_argument('--importer-sha256',required=True)
    parser.add_argument('--apply',action='store_true')
    args=parser.parse_args()
    print(json.dumps(run(args.vault,args.plan,args.proof,importer_module(args.importer_sha256),args.journal,args.apply)))
