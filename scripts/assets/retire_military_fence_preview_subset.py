"""Retire six independently unreferenced images from a verified Military stage."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import shutil

import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_model_preview_relinks import load_importer
from publish_variant_transition import exclusive_storage_lock
from retire_cross_root_preview_copies import active_audit
from unity_shared_overlay import assert_no_shared_payload_references


def run(vault,stage,secondary,binary,journal,importer,apply):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    raw=(stage/'plan.json').read_bytes();plan=json.loads(raw);proof=json.loads((stage/'published-proof.json').read_bytes());other=json.loads(secondary.read_bytes())
    if (plan.get('schema')!='openrpg.cross-root-preview-stage.v1' or len(plan['candidate_paths'])!=8 or
        proof.get('state')!='passed' or proof.get('published') is not True or proof.get('old_paths_locked')!=8 or
        proof.get('models')!=20 or proof.get('stage_plan_sha256')!=storage.sha(raw) or proof.get('native_test_sha256')!=storage.sha(binary.read_bytes()) or
        len(other.get('groups',[]))!=2):raise ValueError('invalid stage proof')
    excluded=set()
    for group in other['groups']:
        old=[x['path'].casefold() for x in group['paths'] if not x.get('preferred')]
        if len(old)!=1:raise ValueError('invalid excluded group')
        excluded.update(old)
    rows=[r for r in plan['candidate_paths'] if r['old'].casefold() not in excluded]
    if len(rows)!=6 or len(excluded)!=2 or len({r['old'].casefold() for r in rows})!=6:raise ValueError('invalid subset')
    for row in rows:
        old,keep=Path(row['old']),Path(row['retained'])
        if (not old.is_absolute() or not old.is_relative_to(vault/'candidates/hivemind') or old.suffix.casefold()!='.png' or
            not keep.is_absolute() or not keep.is_relative_to(vault/'originals/unity-purchased/hivemind') or keep.suffix.casefold()!='.png' or
            not storage.valid_hex(row['sha256'],64)):raise ValueError('unsafe mapping')
    if apply and journal.exists():raise ValueError('journal exists')
    with importer.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        rp=vault/'metadata/asset-import-registry.v1.json';sp=vault/'metadata/asset-source-support-registry.v1.json';rb,sb=rp.read_bytes(),sp.read_bytes()
        if storage.sha(rb)!=proof['registry_sha256'] or storage.sha(sb)!=proof['source_registry_sha256']:raise ValueError('registry changed')
        current=json.loads(rb)
        for pack,pin in plan['packs'].items():
            if current['packs'][pack]['revision']!=pin['revision']:raise ValueError('catalog no longer active')
        subset=dict(plan,candidate_paths=rows);cards,catalogs=active_audit(vault,subset,rb,sb)
        assert_no_shared_payload_references(vault,(Path(r['old']).relative_to(vault).as_posix() for r in rows))
        handles=[]
        for row in rows:
            old=storage.confined(vault,Path(row['old']));keep=storage.confined(vault,Path(row['retained']))
            a=stack.enter_context(ExclusiveSource(old));b=stack.enter_context(storage.locked_source(keep,share_delete=False))
            if a.sha256()!=row['sha256'] or hashlib.file_digest(b,'sha256').hexdigest()!=row['sha256']:raise ValueError('image changed')
            handles.append(a)
        if rp.read_bytes()!=rb or sp.read_bytes()!=sb or (stage/'plan.json').read_bytes()!=raw:raise ValueError('inputs changed')
        result={'state':'dry_run_passed','files':len(rows),'remaining_dependent':len(excluded),'cards_checked':cards,'catalogs_checked':catalogs}
        if not apply:return result
        txid=storage.sha(raw+json.dumps(rows,sort_keys=True).encode());txdir=vault/'metadata/asset-source-support-transactions';txdir=storage.confined(vault,txdir)
        recovery=txdir/('military-preview-subset-recovery-'+txid+'.json')
        if recovery.exists():raise ValueError('recovery exists')
        importer.atomic(recovery,{'state':'prepared','rows':rows,'source_registry_sha256':storage.sha(sb),'model_registry_sha256':storage.sha(rb)})
        before=shutil.disk_usage(vault).free
        with journal.open('x',encoding='utf8') as out:
            for row,h in zip(rows,handles):
                out.write(json.dumps({'state':'verified','old':row['old']})+'\n');out.flush();os.fsync(out.fileno());h.mark_delete()
                out.write(json.dumps({'state':'marked_delete','old':row['old']})+'\n');out.flush();os.fsync(out.fileno())
    for row in rows:
        if Path(row['old']).exists():raise ValueError('old image remains')
        with Path(row['retained']).open('rb') as f:
            if hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:raise ValueError('retained image changed')
    return dict(result,state='removed_verified',logical_bytes=sum(Path(r['retained']).stat().st_size for r in rows),
                recovery=str(recovery),free_delta_observed=shutil.disk_usage(vault).free-before)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('vault','stage','secondary','binary','journal'):p.add_argument('--'+n,type=Path,required=True)
    p.add_argument('--importer-sha256',required=True);m=p.add_mutually_exclusive_group(required=True);m.add_argument('--dry-run',action='store_true');m.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(run(a.vault,a.stage,a.secondary,a.binary,a.journal,load_importer(a.importer_sha256),a.apply)))
