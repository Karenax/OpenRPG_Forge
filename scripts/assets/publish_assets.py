"""Publish with the canonical importer, then compact profitable, immutable models.

Normal publication uses the shared importer. A busy storage writer defers work into one small
SQLite queue; the running migration or the next publication drains that queue.
"""
import argparse
import contextlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import vault_storage as storage
import consolidated_owner_model_migration_publisher as owner_migration

def check_consolidated_identities(vault, stage):
    """Prevent a normal import from undoing a published consolidation.

    Only the current registry and immutable stage are consulted. The canonical
    importer rechecks the same registry SHA while holding its publication lock.
    """
    vault, stage = Path(vault), Path(stage)
    plan = storage.decode_json(storage.confined(vault, stage/'plan.json').read_bytes())
    merge = plan.get('merge')
    if isinstance(merge, dict) and merge.get('consolidated_owner_migration') is not None:
        raise ValueError('Consolidated-owner migration markers require the sealed v2 publisher route')
    staged_raw = storage.confined(vault, stage/'details.v1.json').read_bytes()
    if storage.sha(staged_raw) != plan['files']['details.v1.json']:
        raise ValueError('Publication stage details SHA differs')
    stage_doc = storage.decode_json(staged_raw)
    if stage_doc.get('pack_id') != plan['pack_id']:
        raise ValueError('Publication stage pack differs')
    index = vault/'metadata/asset-import-registry.v1.json'
    if not index.exists():
        before = b''
        registry = {'packs': {}}
    else:
        before = storage.confined(vault, index).read_bytes()
        registry = storage.decode_json(before)
    packs = registry.get('packs') if isinstance(registry, dict) else None
    if not isinstance(packs, dict):
        raise ValueError('Registry changed or missing its active packs; prepare a new plan')
    if storage.sha(before) != plan['expected_registry_sha256']:
        # Replaying an already applied stage is safe only when the active
        # immutable snapshot is exactly that stage. This lets the canonical
        # importer return "unchanged" and drain deferred storage work, while
        # a later revision or altered metadata still fails closed.
        current = packs.get(plan['pack_id'])
        if (not isinstance(current, dict) or not isinstance(plan.get('revision'), str)
                or not plan['revision'] or current.get('revision') != plan['revision']
                or current.get('files') != plan['files'] or not isinstance(current.get('path'), str)):
            raise ValueError('Registry changed; prepare a new plan')
        for name, pin in plan['files'].items():
            staged = storage.confined(vault, stage/name).read_bytes()
            active = storage.confined(vault, vault/current['path']/name).read_bytes()
            if storage.sha(staged) != pin or storage.sha(active) != pin:
                raise ValueError('Already applied snapshot differs from stage')
        if storage.confined(vault,index).read_bytes() != before:
            raise ValueError('Registry changed during replay verification')
        return {'state':'already_applied','revision':plan['revision']}
    current, resulting = {}, {}
    def add(target, card):
        ident = card['id']
        if ident in target:
            raise ValueError('Duplicate active asset identity')
        target[ident] = card
    for pack, entry in packs.items():
        if (not isinstance(entry, dict) or not isinstance(entry.get('path'), str)
                or not isinstance(entry.get('files'), dict)
                or not isinstance(entry['files'].get('details.v1.json'), str)):
            raise ValueError('Invalid active registry entry for ' + pack)
        data = storage.confined(vault, vault/entry['path']/'details.v1.json').read_bytes()
        if storage.sha(data) != entry['files']['details.v1.json']:
            raise ValueError('Active details SHA differs')
        for card in storage.decode_json(data)['assets']:
            add(current, card)
            if pack != plan['pack_id']:
                add(resulting, card)
    for card in stage_doc['assets']:
        add(resulting, card)
    for ident, card in current.items():
        aliases = card.get('consolidated_variants', [])
        if aliases and (ident not in resulting or resulting[ident].get('consolidated_variants') != aliases):
            raise ValueError('Publication would discard consolidated historical references: ' + ident)
    seen = set()
    for card in resulting.values():
        aliases = card.get('consolidated_variants', [])
        if not isinstance(aliases, list):
            raise ValueError('Invalid consolidated reference list')
        for alias in aliases:
            ident = alias.get('retired_id')
            if not isinstance(ident, str) or ident in seen or ident in resulting:
                raise ValueError('Publication would recreate or duplicate a consolidated identity: ' + str(ident))
            seen.add(ident)
    return {'active_assets': len(resulting), 'historical_ids': len(seen)}

def _qualified_ids(rows, key, pack):
    if not isinstance(rows, list):
        raise ValueError('Missing Studio metadata rows for ' + pack)
    identifiers = set()
    for row in rows:
        ident = row.get(key) if isinstance(row, dict) else None
        if not isinstance(ident, str) or not ident.startswith(pack + '.') or ident in identifiers:
            raise ValueError('Invalid or duplicate Studio identity for ' + pack)
        identifiers.add(ident)
    return identifiers


def _measured_ids(stage_plan, identifiers):
    merge = stage_plan.get('merge')
    if merge is None:
        return identifiers
    measured = merge.get('measured_asset_ids') if isinstance(merge, dict) else None
    if not isinstance(measured, list) or not measured or any(not isinstance(i, str) for i in measured):
        raise ValueError('Invalid measured asset IDs in publication stage')
    selected = set(measured)
    if len(selected) != len(measured):
        raise ValueError('Invalid measured asset IDs in publication stage')
    if not selected.issubset(identifiers):
        raise ValueError('Publication stage asset IDs do not match published details')
    return selected


def _check_import_claims(card, license_id, measured):
    if not isinstance(license_id, str) or not license_id.strip() or card.get('license') != license_id:
        raise ValueError('Missing or inconsistent source licence: ' + card['id'])
    if not measured:
        return  # Unchanged entries can carry evidence from an earlier, dedicated route.
    if card.get('private_only') is not True:
        raise ValueError('Metadata import cannot authorize distribution: ' + card['id'])
    readiness = card.get('readiness')
    if not isinstance(readiness, dict) or readiness.get('geometry_measured') is not True:
        raise ValueError('Missing measured geometry: ' + card['id'])
    for claim in ('placement_qualified', 'runtime_qualified', 'full_import'):
        if readiness.get(claim) is not False:
            raise ValueError('Metadata import cannot attest ' + claim + ': ' + card['id'])


def check_studio_stage(vault, stage, handles):
    """Keep the native reader's pack, profile and source invariants until apply returns."""
    plan = storage.decode_json(storage.confined(vault, stage/'plan.json').read_bytes())
    pack = plan.get('pack_id')
    if not isinstance(pack, str) or not pack or not isinstance(plan.get('files'), dict):
        raise ValueError('Missing Studio pack or file pins')
    limit = 64 * 1024 * 1024  # asset_library_native::MAX_JSON
    def pinned(name):
        path = storage.confined(vault, stage/name)
        if path.stat().st_size > limit:
            raise ValueError('Studio metadata over budget: ' + name)
        raw = path.read_bytes()
        if storage.sha(raw) != plan['files'].get(name):
            raise ValueError('Publication stage SHA differs: ' + name)
        doc = storage.decode_json(raw)
        if not isinstance(doc, dict):
            raise ValueError('Invalid Studio metadata: ' + name)
        return doc
    details = pinned('details.v1.json')
    profiles = pinned('profiles.v1.json')
    if details.get('pack_id') != pack:
        raise ValueError('Publication stage pack differs')
    ids = _qualified_ids(details.get('assets'), 'id', pack)
    if ids != _qualified_ids(profiles.get('profiles'), 'external_id', pack):
        raise ValueError('Studio profile set differs for ' + pack)
    measured = _measured_ids(plan, ids)
    catalogs = {}
    for card in details['assets']:
        ref = card.get('source_catalog')
        if not isinstance(ref, str) or not ref:
            raise ValueError('Missing Studio source catalogue for ' + card['id'])
        path = Path(ref)
        if path not in catalogs:
            # One read handle per source, including catalogues of retained cards.
            # A second import must not replace the first catalogue in place.
            stream = handles.enter_context(storage.locked_source(
                storage.confined(vault, path), share_delete=False))
            raw = stream.read(limit + 1)
            if len(raw) > limit:
                raise ValueError('Studio source catalogue over budget')
            doc = storage.decode_json(raw)
            if not isinstance(doc, dict) or doc.get('id') != pack:
                raise ValueError('Studio catalogue pack differs for ' + pack)
            catalogs[path] = (_qualified_ids(doc.get('assets'), 'id', pack), doc.get('license'))
        catalog_ids, license_id = catalogs[path]
        if card['id'] not in catalog_ids:
            raise ValueError('Card missing from Studio source catalogue: ' + card['id'])
        _check_import_claims(card, license_id, card['id'] in measured)


def publication_models(stage_plan, details):
    """Queue only assets measured in this publication, not retained merge entries."""
    assets=details['assets']
    selected = _measured_ids(stage_plan, {row['id'] for row in assets})
    matches = [row for row in assets if row['id'] in selected]
    if len(matches) != len(selected):
        raise ValueError('Publication stage asset IDs do not match published details')
    return [(row['model_path'], row['model_sha256']) for row in matches]

def publish(vault,stage,importer,verifier,work_root,migration_plan=None,frame_repin_rollback=False):
    vault=Path(vault).absolute();storage.confined(vault,vault)
    stage=Path(stage)
    if not stage.is_absolute():stage=vault/stage
    migration_receipt=stage/'migration.json'
    migration_schema=None
    if migration_receipt.is_file():
        try:migration_schema=storage.decode_json(migration_receipt.read_bytes()).get('schema')
        except (ValueError,OSError):migration_schema=None
    if migration_schema==owner_migration.STAGE_SCHEMA:
        if frame_repin_rollback:
            raise ValueError('--frame-repin-rollback cannot be used with an owner migration stage')
        if migration_plan is None:
            raise ValueError('Consolidated-owner migration requires --migration-plan and its sealed v2 input plan')
        if Path(stage/'plan.json').exists():
            raise ValueError('Migration v2 cannot be routed through a generic importer plan')
        result=owner_migration.publish(vault,stage,migration_plan,importer,
                                       repo_root=Path(__file__).resolve().parents[2])
        result.update(storage='not_run',work_retirement='required',closure='open',
                      storage_policy='docs/ASSET_STORAGE_POLICY.md')
        return result
    if migration_plan is not None:
        raise ValueError('--migration-plan is valid only for a sealed consolidated-owner migration v2 stage')
    env=dict(os.environ,OPENRPG_ASSET_VAULT=str(vault),OPENRPG_FORGE_ROOT=str(Path(__file__).resolve().parents[2]))
    plan=storage.decode_json(storage.confined(vault,stage/'plan.json').read_bytes())
    merge=plan.get('merge')
    if isinstance(merge,dict) and 'frame_repin' in merge:
        command=[sys.executable,str(importer/'frame_repin_route.py'),'--vault',str(vault),'--stage',str(stage)]
        if frame_repin_rollback:
            command.append('--rollback')
        result=subprocess.run(command,capture_output=True,text=True,encoding='utf-8',env=env)
        if result.returncode:
            raise ValueError('Canonical frame re-pin refused: '+result.stderr.strip())
        return dict(publication=json.loads(result.stdout),storage='retained_raw',
                    semantic_index='pending_full_active_catalog_refresh',work_retirement='required',
                    closure='open',storage_policy='docs/ASSET_STORAGE_POLICY.md')
    if frame_repin_rollback:
        raise ValueError('--frame-repin-rollback requires the original sealed frame re-pin stage')
    command=[sys.executable,str(importer/'asset_import.py'),'--vault',str(vault),'apply','--stage',str(stage)]
    with contextlib.ExitStack() as handles:
        for name in ('plan.json', 'details.v1.json', 'profiles.v1.json'):
            handles.enter_context(storage.locked_source(storage.confined(vault, stage/name), share_delete=False))
        check_consolidated_identities(vault, stage)
        check_studio_stage(vault, stage, handles)
        result=subprocess.run(command,capture_output=True,text=True,encoding='utf-8',env=env)
    applied=json.loads(result.stdout)
    if result.returncode:raise ValueError('Canonical publication refused: '+json.dumps(applied,ensure_ascii=False))
    try:
        result=optimize_published(vault,stage,verifier,work_root,applied)
    except (ValueError,OSError,KeyError) as error:
        result=dict(publication=applied,storage='deferred',reason=str(error))
    # Publishing and compacting do not prove that E: staging copies were retired.
    # Keep this separate in the machine-readable result so callers cannot close
    # a conversion solely from publication=applied/storage=processed.
    result.update(semantic_index='pending_full_active_catalog_refresh',
                  work_retirement='required',closure='open',storage_policy='docs/ASSET_STORAGE_POLICY.md')
    return result

def optimize_published(vault,stage,verifier,work_root,applied):
    receipt=vault/'.forge-storage/deployed-readers.v1.json'
    if not receipt.exists():
        return dict(publication=applied,storage='deferred',reason='compatible storage readers not deployed')
    storage.confined(vault,receipt)
    readiness=storage.decode_json(receipt.read_bytes())
    storage.verify_deployed_readers(readiness,vault,verifier)
    # Resolve the current, pinned pack after publication; preserve all IDs and rights.
    stage_plan=storage.decode_json(storage.confined(vault,Path(stage)/'plan.json').read_bytes())
    registry=storage.decode_json(storage.confined(vault,vault/'metadata/asset-import-registry.v1.json').read_bytes())
    entry=registry['packs'][stage_plan['pack_id']]
    details_path=storage.confined(vault,vault/entry['path']/'details.v1.json')
    raw=details_path.read_bytes()
    if storage.sha(raw)!=entry['files']['details.v1.json']:raise ValueError('Published details pin changed')
    details=storage.decode_json(raw)
    models=publication_models(stage_plan,details)
    queued=storage.queue_models(vault,models)
    if (vault/'.forge-storage/WRITER.lock').exists():
        return dict(publication=applied,storage='queued',models_queued=queued)
    # The caller holds no importer lock here, so conversion publication remains independent.
    with tempfile.TemporaryDirectory(prefix='vault-publication-',dir=work_root) as work:
        work=Path(work);plan=work/'plan.json';report=work/'result.json'
        storage.atomic_json(plan,dict(schema=1,root=str(vault),logical_bytes=0,files=[],utc=storage.utc()))
        run=subprocess.run([sys.executable,str(Path(storage.__file__)),'apply','--plan',str(plan),'--verify-cli',str(verifier),'--readers-receipt',str(receipt),'--report',str(report)],capture_output=True,text=True,encoding='utf-8')
        if run.returncode:
            # Keep functional F: transaction records and queue entries for recovery.
            return dict(publication=applied,storage='deferred',reason=run.stderr[-2000:],models_queued=queued)
        summary=json.loads(run.stdout)
        return dict(publication=applied,storage='processed',compacted_models=summary['files'],pending_models=summary.get('pending_publications',0),skipped_models=len(json.loads(report.read_bytes()).get('skipped',[])))

def main():
    repository=Path(__file__).resolve().parents[2]
    p=argparse.ArgumentParser(description=__doc__)
    vault_default = os.environ.get('OPENRPG_ASSET_VAULT')
    p.add_argument('--vault', type=Path, default=vault_default, required=not vault_default)
    p.add_argument('--stage',type=Path,required=True)
    p.add_argument('--migration-plan',type=Path,help='Exact v2 owner-migration input plan; required for consolidated-owner migration publication.')
    p.add_argument('--recover-token',help='Resume or roll back a journaled consolidated-owner migration transaction.')
    p.add_argument('--recovery-mode',choices=('resume','rollback'))
    p.add_argument('--frame-repin-rollback',action='store_true',help='Restore the previous revision using the original sealed frame re-pin stage.')
    p.add_argument('--importer-scripts',type=Path,default=Path(os.environ.get('OPENRPG_IMPORTER_SCRIPTS',str(Path.home()/'.codex/skills/openrpg-import-assets/scripts'))))
    p.add_argument('--verify-cli',type=Path,default=repository/'.build/cargo-target/release/examples/vault_storage.exe')
    p.add_argument('--work-root',type=Path,default=repository/'.build/tmp')
    args=p.parse_args()
    if args.recover_token:
        if args.frame_repin_rollback:
            p.error('--frame-repin-rollback is independent of consolidated-owner migration recovery')
        if not args.migration_plan or not args.recovery_mode:
            p.error('--recover-token requires --migration-plan and --recovery-mode')
        result=owner_migration.recover(args.vault,args.recover_token,args.stage,args.migration_plan,
                                       args.importer_scripts,args.recovery_mode,
                                       repo_root=repository)
        result.update(storage='not_run',work_retirement='required',closure='open',
                      storage_policy='docs/ASSET_STORAGE_POLICY.md')
    else:
        if args.recovery_mode:
            p.error('--recovery-mode requires --recover-token')
        result=publish(args.vault,args.stage,args.importer_scripts,args.verify_cli,args.work_root,
                       args.migration_plan,args.frame_repin_rollback)
    print(json.dumps(result,ensure_ascii=False))

if __name__=='__main__':main()
