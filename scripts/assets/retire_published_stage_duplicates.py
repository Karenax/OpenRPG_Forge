"""Remove exact copies of already published import-stage files."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import uuid

import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from retire_relinked_source_copies import active_references
from unity_shared_overlay import assert_no_shared_payload_references


def run(vault, inventory, journal, importer, apply):
    vault = vault.resolve(strict=True)
    raw = inventory.read_bytes()
    data = json.loads(raw)
    rows = data['rows']
    if data.get('state') != 'candidate_only' or not 1 <= len(rows) <= 100:
        raise ValueError('invalid inventory')
    stages = {}
    for row in rows:
        old, keep = PurePosixPath(row['old']), PurePosixPath(row['retained'])
        old_skill = len(old.parts) == 5 and old.parts[:2] == ('cache', 'skill-tests') and old.parts[3] == 'stage'
        old_viking = (len(old.parts) == 6 and old.parts[:5] ==
                      ('metadata', 'staging', 'viking-colour-correction-20261108', 'derived', 'stage'))
        old_gothic = (len(old.parts) == 4 and old.parts[:3] ==
                      ('metadata', 'import-stages', 'gothic-basic25-v2'))
        if (not (old_skill or old_viking or old_gothic) or
            old.name not in ('profiles.v1.json', 'details.v1.json') or len(keep.parts) != 5 or
            keep.parts[:2] != ('metadata', 'asset-import-revisions') or keep.name != old.name or
            any(p in ('', '.', '..') or '\\' in p for p in (*old.parts, *keep.parts)) or
            not storage.valid_hex(row['sha256'], 64)):
            raise ValueError('unsafe mapping')
        stages.setdefault(str(old.parent), []).append(row)
    if len({r['old'].casefold() for r in rows}) != len(rows):
        raise ValueError('duplicate originals')
    for group in stages.values():
        if ({PurePosixPath(r['old']).name for r in group} != {'profiles.v1.json','details.v1.json'} or
            len(group) != 2 or len({str(PurePosixPath(r['retained']).parent) for r in group}) != 1):
            raise ValueError('stage not paired to a published revision')
    if apply and journal.exists():
        raise ValueError('journal exists')
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        source, models = active_references(vault, {r['old'].casefold() for r in rows})
        assert_no_shared_payload_references(vault, (r['old'] for r in rows))
        model_hash = storage.sha(models)
        for root, group in stages.items():
            plan = storage.confined(vault, vault/root/'plan.json')
            doc = json.loads(plan.read_bytes())
            if doc.get('expected_registry_sha256') == model_hash:
                raise ValueError('stage may still be actionable')
            for row in group:
                if doc['files'][PurePosixPath(row['old']).name] != row['sha256']:
                    raise ValueError('stage plan hash differs')
        handles = []
        for row in rows:
            old = storage.confined(vault, vault/row['old'])
            keep = storage.confined(vault, vault/row['retained'])
            a = stack.enter_context(ExclusiveSource(old))
            b = stack.enter_context(storage.locked_source(keep, share_delete=False))
            if (old.stat().st_size != row['bytes'] or os.fstat(b.fileno()).st_size != row['bytes'] or
                a.sha256() != row['sha256'] or hashlib.file_digest(b,'sha256').hexdigest() != row['sha256']):
                raise ValueError('payload changed')
            handles.append(a)
        if (inventory.read_bytes() != raw or (vault/'metadata/asset-import-registry.v1.json').read_bytes() != models or
            (vault/'metadata/asset-source-support-registry.v1.json').read_bytes() != source):
            raise ValueError('inputs changed')
        result = {'state':'dry_run_passed','files':len(rows),'stages':len(stages),
                  'logical_bytes':sum(r['bytes'] for r in rows)}
        if not apply:
            return result
        txdir = ensure_vault_directory(vault, ['metadata','asset-source-support-transactions'])
        recovery = txdir/('published-stage-recovery-'+uuid.uuid4().hex+'.json')
        importer.atomic_write(recovery, importer.canonical_json({'state':'prepared','rows':rows,'registry_sha256':model_hash}))
        before = shutil.disk_usage(vault).free
        with journal.open('x',encoding='utf8') as log:
            for row, handle in zip(rows,handles):
                log.write(json.dumps({'state':'verified','old':row['old']})+'\n');log.flush();os.fsync(log.fileno())
                handle.mark_delete()
                log.write(json.dumps({'state':'marked_delete','old':row['old']})+'\n');log.flush();os.fsync(log.fileno())
    for row in rows:
        if (vault/row['old']).exists():
            raise ValueError('old copy remains')
        with (vault/row['retained']).open('rb') as f:
            if hashlib.file_digest(f,'sha256').hexdigest() != row['sha256']:
                raise ValueError('published copy changed')
    return dict(result,state='removed_verified',recovery=str(recovery),free_delta_observed=shutil.disk_usage(vault).free-before)


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault',type=Path,required=True)
    p.add_argument('--inventory',type=Path,required=True)
    p.add_argument('--journal',type=Path,required=True)
    p.add_argument('--importer-sha256',required=True)
    mode=p.add_mutually_exclusive_group(required=True)
    mode.add_argument('--dry-run',action='store_true')
    mode.add_argument('--apply',action='store_true')
    a=p.parse_args()
    print(json.dumps(run(a.vault,a.inventory,a.journal,importer_module(a.importer_sha256),a.apply)))
