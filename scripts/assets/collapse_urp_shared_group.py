"""Retarget shared Unity recovery manifests before retiring duplicate URP bytes."""
import argparse,collections,contextlib,hashlib,json,os,shutil,sys
from pathlib import Path
sys.path.insert(0,r'E:\CodexData\skills\openrpg-import-assets\scripts')
import asset_import
import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_variant_transition import exclusive_storage_lock
from retire_relinked_source_copies import active_references
from retire_unity_work_texture_batch import check_processes
from unity_work_shared_registry import load as load_shared,assert_not_retained
from unity_work_retained_registry import load as load_kept
from unity_work_archive_registry import load as load_archives
from unity_work_shared_paths import relative
from plan_urp_shared_group import plan as rebuild_plan

ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run');VAULT=Path(r'F:\OpenRPG_AssetVault');WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
def norm(p):return str(p).replace('\\','/').casefold()
def encoded(doc):return (json.dumps(doc,indent=2)+'\n').encode('utf8')

def retarget_document(document,targets,canonical):
    """Copy one immutable overlay, changing only retained data paths."""
    result=json.loads(json.dumps(document));hits=[]
    for row in result['files']:
        if row['retained'].casefold() in targets:
            hits.append(row['retained'].casefold());row['retained']=canonical
    return result,hits

def run(plan_path,rebuild,journal,apply):
    root=ROOT.resolve(strict=True);vault=VAULT.resolve(strict=True);work=WORK.resolve(strict=True)
    plan_path=Path(plan_path).resolve(strict=True);rebuild=Path(rebuild);journal=Path(journal)
    if plan_path.parent!=work or rebuild.parent.resolve(strict=True)!=work or rebuild.exists() or journal.parent.resolve(strict=True)!=work or journal.exists():raise ValueError('invalid work paths')
    raw=plan_path.read_bytes();p=json.loads(raw)
    if p.get('schema')!='openrpg.urp-shared-group-plan.v1' or p.get('state')!='planning_only':raise ValueError('invalid plan')
    rebuild_plan(p['group'],rebuild)
    if rebuild.read_bytes()!=raw:raise ValueError('group plan no longer reproducible')
    rows=p['paths'];canonical=storage.confined(root,Path(p['canonical']));targets={norm(Path(x['path'])):x for x in rows if x['retire']}
    if not targets or len(targets)>=len(rows) or any(x['retained_dependencies'] for x in rows if x['retire']):raise ValueError('unsupported retained registry dependencies')
    relative_targets={Path(x['path']).relative_to(root).as_posix().casefold() for x in targets.values()};canonical_rel=canonical.relative_to(root).as_posix()
    before=shutil.disk_usage(root).free;check_processes()
    with asset_import.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        shared_path,shared_raw,overlays=load_shared(vault,root);kept_path,kept_raw,keeps=load_kept(vault,root);_,_,archives=load_archives(vault,root)
        if storage.sha(shared_raw)!=p['shared_registry_sha256'] or storage.sha(kept_raw)!=p['retained_registry_sha256']:raise ValueError('registry changed')
        if any(norm(root/r['old']) in targets for _,_,d in archives for r in d['rows']):raise ValueError('archive recovery depends on target')
        if any(norm(root/r['path']) in targets for _,_,d in keeps for r in d['files']):raise ValueError('retained registry depends on target')
        source_raw,model_raw=active_references(vault,set(targets));check_processes()
        held={};canon=stack.enter_context(storage.locked_source(canonical,share_delete=False))
        if hashlib.file_digest(canon,'sha256').hexdigest()!=p['sha256'] or canonical.stat().st_size!=p['bytes']:raise ValueError('canonical changed')
        for item in rows:
            path=storage.confined(root,Path(item['path']));meta=storage.confined(root,Path(str(path)+'.meta'))
            stream=stack.enter_context(storage.locked_source(meta,share_delete=False))
            if hashlib.file_digest(stream,'sha256').hexdigest()!=item['meta_sha256']:raise ValueError('metadata changed')
            if item['retire']:
                handle=stack.enter_context(ExclusiveSource(path))
                if handle.sha256()!=p['sha256'] or path.stat().st_size!=p['bytes']:raise ValueError('target changed')
                held[norm(path)]=(path,handle)
        registry=json.loads(shared_raw);entries={x['manifest'].casefold():x for x in registry['manifests']};changes=[];hits=collections.Counter()
        for overlay in overlays:
            doc=json.loads(overlay.raw);updated,found=retarget_document(doc,relative_targets,canonical_rel)
            if not found:continue
            hits.update(found);new_raw=encoded(updated);new_pin=storage.sha(new_raw);rel='metadata/asset-source-support-transactions/unity-work-shared-'+new_pin+'.json'
            key=overlay.manifest.relative_to(vault).as_posix().casefold()
            if key not in entries:raise ValueError('overlay registry entry missing')
            changes.append((entries[key],rel,new_pin,new_raw))
        expected=collections.Counter({Path(x['path']).relative_to(root).as_posix().casefold():len(x['shared_dependencies']) for x in targets.values()})
        if hits!=expected:raise ValueError('shared dependency scope differs')
        protected=[];asset_rows=[]
        for item in rows:
            if not item['retire'] and norm(item['path'])!=norm(canonical):continue
            path=Path(item['path']);protected.append({'path':Path(str(path)+'.meta').relative_to(root).as_posix(),'sha256':item['meta_sha256']})
            if item['retire']:asset_rows.append({'old':path.relative_to(root).as_posix(),'retained':canonical_rel,'sha256':p['sha256'],'bytes':p['bytes']})
        alias={'schema':'openrpg.unity-work-shared-paths.v1','work_root':str(root),'state':'prepared_only','files':asset_rows,'protected_metadata':protected}
        alias_raw=encoded(alias);alias_pin=storage.sha(alias_raw);alias_rel='metadata/asset-source-support-transactions/unity-work-shared-'+alias_pin+'.json'
        if plan_path.read_bytes()!=raw or shared_path.read_bytes()!=shared_raw or kept_path.read_bytes()!=kept_raw or (vault/'metadata/asset-import-registry.v1.json').read_bytes()!=model_raw or (vault/'metadata/asset-source-support-registry.v1.json').read_bytes()!=source_raw:raise ValueError('inputs changed')
        result={'state':'verified_only','files':len(targets),'logical_bytes':len(targets)*p['bytes'],'revised_manifests':len(changes)}
        if not apply:return result
        for _,rel,pin,data in changes+[(None,alias_rel,alias_pin,alias_raw)]:
            dest=vault/rel
            if dest.exists():
                if dest.read_bytes()!=data:raise ValueError('manifest conflict')
            else:
                with dest.open('xb') as out:out.write(data);out.flush();os.fsync(out.fileno())
        for entry,rel,pin,_ in changes:entry.update(manifest=rel,sha256=pin)
        registry['manifests'].append({'manifest':alias_rel,'sha256':alias_pin});asset_import.atomic(shared_path,registry)
        _,_,updated=load_shared(vault,root)
        if not any(o.manifest==vault/alias_rel for o in updated):raise ValueError('alias publication failed')
        assert_not_retained(vault,root,[path for path,_ in held.values()])
        with journal.open('x',encoding='utf8') as log:
            for path,handle in held.values():
                log.write(json.dumps({'state':'verified','old':str(path)})+'\n');log.flush();os.fsync(log.fileno())
                handle.mark_delete();log.write(json.dumps({'state':'marked_delete','old':str(path)})+'\n');log.flush();os.fsync(log.fileno())
    if any(path.exists() for path,_ in held.values()):raise ValueError('target still exists')
    _,_,updated=load_shared(vault,root);alias_overlay=next(o for o in updated if o.manifest==vault/alias_rel)
    for row in asset_rows:alias_overlay.verify(row['old'])
    return dict(result,state='removed_verified',manifest=str(vault/alias_rel),free_delta_observed=shutil.disk_usage(root).free-before)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('plan','rebuild','journal'):p.add_argument('--'+n,type=Path,required=True)
    p.add_argument('--apply',action='store_true');a=p.parse_args();print(json.dumps(run(a.plan,a.rebuild,a.journal,a.apply)))
