"""Retire selected exact copies after a nested overlay merge."""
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
from unity_shared_overlay import assert_no_shared_payload_references, configured_resolver


def run(vault, stage, plan_file, journal, importer, apply):
    vault=vault.resolve(strict=True);stage_raw=stage.read_bytes();plan_raw=plan_file.read_bytes()
    doc=json.loads(stage_raw);plan=json.loads(plan_raw);root=doc['source_root'];rows=plan['rows']
    if (root!='quarantine/hivemind-cyberpunk-city-urp-3f4d9d82fe1271c7-exact132-color-branch-blocked-v1/source/Assets/HIVEMIND/CyberpunkCity/URP/Art/Meshes' or
        plan.get('state')!='prepared_only' or len(rows)!=4 or len({r['old'].casefold() for r in rows})!=4):
        raise ValueError('invalid retirement selection')
    for r in rows:
        if (not r['old'].startswith(root+'/') or '/' in r['old'][len(root)+1:] or
            not r['retained'].startswith('originals/unity-purchased/') or
            any(x in ('','.','..') or '\\' in x for k in ('old','retained') for x in r[k].split('/')) or
            not storage.valid_hex(r['sha256'],64)):
            raise ValueError('unsafe mapping')
    if apply and journal.exists():raise ValueError('journal exists')
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        old_keys={x['old'].casefold() for x in rows}
        source,models=active_references(vault,old_keys)
        assert_no_shared_payload_references(vault,(x['old'] for x in rows))
        resolver=configured_resolver(vault,vault/root)
        if resolver is None or storage.sha(resolver.manifest_raw)!=storage.sha(stage_raw):raise ValueError('merged manifest changed')
        handles=[]
        for row in rows:
            old=storage.confined(vault,vault/row['old']);keep=storage.confined(vault,vault/row['retained'])
            h=stack.enter_context(ExclusiveSource(old)); f=stack.enter_context(storage.locked_source(keep,share_delete=False))
            if (old.stat().st_size!=row['bytes'] or h.sha256()!=row['sha256'] or os.fstat(f.fileno()).st_size!=row['bytes'] or
                hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']):raise ValueError('payload changed')
            with resolver.open_verified(row['old'][len(root)+1:]) as shared:
                if hashlib.file_digest(shared,'sha256').hexdigest()!=row['sha256']:raise ValueError('shared payload differs')
            handles.append(h)
        if (stage.read_bytes()!=stage_raw or plan_file.read_bytes()!=plan_raw or
            (vault/'metadata/asset-import-registry.v1.json').read_bytes()!=models or
            (vault/'metadata/asset-source-support-registry.v1.json').read_bytes()!=source):raise ValueError('inputs changed')
        result={'state':'dry_run_passed','files':len(rows),'logical_bytes':sum(r['bytes'] for r in rows)}
        if not apply:return result
        txdir=ensure_vault_directory(vault,['metadata','asset-source-support-transactions']);recovery=txdir/('nested-merge-recovery-'+uuid.uuid4().hex+'.json')
        importer.atomic_write(recovery,importer.canonical_json({'state':'prepared','rows':rows,'overlay_sha256':storage.sha(stage_raw)}))
        before=shutil.disk_usage(vault).free
        with journal.open('x',encoding='utf8') as out:
            for row,h in zip(rows,handles):
                out.write(json.dumps({'state':'verified','old':row['old']})+'\n');out.flush();os.fsync(out.fileno())
                h.mark_delete();out.write(json.dumps({'state':'marked_delete','old':row['old']})+'\n');out.flush();os.fsync(out.fileno())
    for row in rows:
        if (vault/row['old']).exists():raise ValueError('old file remains')
        with resolver.open_verified(row['old'][len(root)+1:]) as f:
            if hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:raise ValueError('shared access failed')
    return dict(result,state='removed_verified',recovery=str(recovery),free_delta_observed=shutil.disk_usage(vault).free-before)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','plan','journal'):p.add_argument('--'+name,type=Path,required=True)
    p.add_argument('--importer-sha256',required=True)
    m=p.add_mutually_exclusive_group(required=True);m.add_argument('--dry-run',action='store_true');m.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(run(a.vault,a.stage,a.plan,a.journal,importer_module(a.importer_sha256),a.apply)))
