"""Atomically retarget pinned Unity work overlays, then retire duplicate URP bytes."""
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
from plan_urp_shared_batch import plan as rebuild_plan

ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run');VAULT=Path(r'F:\OpenRPG_AssetVault');WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
def norm(p):return str(p).replace('\\','/').casefold()
def encoded(doc):return (json.dumps(doc,indent=2)+'\n').encode('utf8')

def retarget_document(document,replacements):
    result=json.loads(json.dumps(document));hits=collections.Counter()
    for row in result['files']:
        key=row['retained'].casefold()
        if key in replacements:
            target=replacements[key]
            if row['sha256']!=target['sha256'] or row['bytes']!=target['bytes']:raise ValueError('overlay pin differs')
            row['retained']=target['retained'];hits[key]+=1
    return result,hits

def run(plan_path,rebuild,journal,apply):
    if os.name=='nt':
        import ctypes
        runtime=ctypes.CDLL('ucrtbase')
        if runtime._getmaxstdio()<4096 and runtime._setmaxstdio(4096)<4096:raise ValueError('unable to increase open file limit')
    root=ROOT.resolve(strict=True);vault=VAULT.resolve(strict=True);work=WORK.resolve(strict=True)
    plan_path=Path(plan_path).resolve(strict=True);rebuild=Path(rebuild);journal=Path(journal)
    if plan_path.parent!=work or rebuild.parent.resolve(strict=True)!=work or rebuild.exists() or journal.parent.resolve(strict=True)!=work or journal.exists():raise ValueError('invalid work paths')
    raw=plan_path.read_bytes();plan=json.loads(raw)
    if plan.get('schema')!='openrpg.urp-shared-batch-plan.v1' or plan.get('state')!='planning_only' or not plan.get('groups'):raise ValueError('invalid batch plan')
    inventory_name=plan.get('inventory_name','urp-duplicate-bytes-inventory-20261115.json');audit_name=plan.get('audit_name','urp-duplicate-active-references-20261115.json')
    if Path(inventory_name).name!=inventory_name or Path(audit_name).name!=audit_name:raise ValueError('invalid inventory paths')
    rebuild_plan(rebuild,work/inventory_name,work/audit_name)
    if rebuild.read_bytes()!=raw:raise ValueError('batch plan no longer reproducible')
    targets={};canonical={};replacements={};protected={};expected=collections.Counter()
    for group in plan['groups']:
        c=storage.confined(root,Path(group['canonical']['path']));ckey=norm(c);crel=c.relative_to(root).as_posix()
        if ckey in canonical:raise ValueError('canonical repeated')
        canonical[ckey]=(c,group)
        for item in [group['canonical'],*group['targets']]:
            p=storage.confined(root,Path(item['path']));meta=Path(str(p)+'.meta').relative_to(root).as_posix();key=meta.casefold()
            if key in protected and protected[key]['sha256']!=item['meta_sha256']:raise ValueError('conflicting metadata pin')
            protected[key]={'path':meta,'sha256':item['meta_sha256']}
        for item in group['targets']:
            path=storage.confined(root,Path(item['path']));key=norm(path);rel=path.relative_to(root).as_posix().casefold()
            if key in targets or item['blocked'] or item['retained_dependencies']:raise ValueError('invalid target')
            targets[key]=(path,item,group);replacements[rel]={'retained':crel,'sha256':group['sha256'],'bytes':group['bytes']};expected[rel]=item['shared_dependencies']
    if not targets or set(targets)&set(canonical):raise ValueError('overlapping batch')
    before=shutil.disk_usage(root).free;check_processes()
    with asset_import.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        sp,sraw,overlays=load_shared(vault,root);kp,kraw,keeps=load_kept(vault,root);_,_,archives=load_archives(vault,root)
        if storage.sha(sraw)!=plan['shared_registry_sha256'] or storage.sha(kraw)!=plan['retained_registry_sha256']:raise ValueError('registry changed')
        if any(norm(root/r['old']) in targets for _,_,d in archives for r in d['rows']):raise ValueError('archive depends on target')
        if any(norm(root/r['path']) in targets for _,_,d in keeps for r in d['files']):raise ValueError('retained registry depends on target')
        for path,group in canonical.values():
            stream=stack.enter_context(storage.locked_source(path,share_delete=False))
            if path.stat().st_size!=group['bytes'] or hashlib.file_digest(stream,'sha256').hexdigest()!=group['sha256']:raise ValueError('canonical changed')
        provenance={key:{'path':norm(Path(group['canonical']['path'])),'sha256':group['sha256']} for key,(_,_,group) in targets.items()}
        source_raw,model_raw=active_references(vault,set(targets),provenance);check_processes()
        for row in protected.values():
            meta=storage.confined(root,root/row['path']);stream=stack.enter_context(storage.locked_source(meta,share_delete=False))
            if hashlib.file_digest(stream,'sha256').hexdigest()!=row['sha256']:raise ValueError('metadata changed')
        held={}
        for key,(path,item,group) in targets.items():
            handle=stack.enter_context(ExclusiveSource(path))
            if path.stat().st_size!=group['bytes'] or handle.sha256()!=group['sha256']:raise ValueError('target changed')
            held[key]=(path,handle)
        registry=json.loads(sraw);entries={x['manifest'].casefold():x for x in registry['manifests']};changes=[];hits=collections.Counter()
        for overlay in overlays:
            updated,found=retarget_document(json.loads(overlay.raw),replacements)
            if not found:continue
            hits.update(found);new_raw=encoded(updated);pin=storage.sha(new_raw);rel='metadata/asset-source-support-transactions/unity-work-shared-'+pin+'.json';key=overlay.manifest.relative_to(vault).as_posix().casefold()
            if key not in entries:raise ValueError('overlay entry missing')
            changes.append((entries[key],rel,pin,new_raw))
        if hits!=expected:raise ValueError('shared dependencies differ')
        asset_rows=[{'old':path.relative_to(root).as_posix(),'retained':replacements[path.relative_to(root).as_posix().casefold()]['retained'],'sha256':group['sha256'],'bytes':group['bytes']} for path,item,group in targets.values()]
        alias={'schema':'openrpg.unity-work-shared-paths.v1','work_root':str(root),'state':'prepared_only','files':asset_rows,'protected_metadata':list(protected.values())}
        alias_raw=encoded(alias);alias_pin=storage.sha(alias_raw);alias_rel='metadata/asset-source-support-transactions/unity-work-shared-'+alias_pin+'.json'
        for entry,rel,pin,_ in changes:entry.update(manifest=rel,sha256=pin)
        registry['manifests'].append({'manifest':alias_rel,'sha256':alias_pin})
        names=[x['manifest'].casefold() for x in registry['manifests']]
        if len(names)!=len(set(names)):raise ValueError('duplicate resulting manifest')
        if plan_path.read_bytes()!=raw or sp.read_bytes()!=sraw or kp.read_bytes()!=kraw or (vault/'metadata/asset-import-registry.v1.json').read_bytes()!=model_raw or (vault/'metadata/asset-source-support-registry.v1.json').read_bytes()!=source_raw:raise ValueError('inputs changed')
        result={'state':'verified_only','groups':len(plan['groups']),'files':len(targets),'logical_bytes':sum(g['bytes'] for _,_,g in targets.values()),'revised_manifests':len(changes)}
        if not apply:return result
        for _,rel,pin,data in changes+[(None,alias_rel,alias_pin,alias_raw)]:
            dest=vault/rel
            if dest.exists():
                if dest.read_bytes()!=data:raise ValueError('manifest conflict')
            else:
                with dest.open('xb') as out:out.write(data);out.flush();os.fsync(out.fileno())
        asset_import.atomic(sp,registry);_,_,updated=load_shared(vault,root)
        if not any(o.manifest==vault/alias_rel for o in updated):raise ValueError('alias publication failed')
        assert_not_retained(vault,root,[p for p,_ in held.values()])
        with journal.open('x',encoding='utf8') as log:
            for path,handle in held.values():
                log.write(json.dumps({'state':'verified','old':str(path)})+'\n');log.flush();os.fsync(log.fileno())
                handle.mark_delete();log.write(json.dumps({'state':'marked_delete','old':str(path)})+'\n');log.flush();os.fsync(log.fileno())
    if any(path.exists() for path,_ in held.values()):raise ValueError('target still exists')
    _,_,updated=load_shared(vault,root);overlay=next(o for o in updated if o.manifest==vault/alias_rel)
    for row in asset_rows:overlay.verify(row['old'])
    return dict(result,state='removed_verified',manifest=str(vault/alias_rel),free_delta_observed=shutil.disk_usage(root).free-before)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('plan','rebuild','journal'):p.add_argument('--'+n,type=Path,required=True)
    p.add_argument('--apply',action='store_true');a=p.parse_args();print(json.dumps(run(a.plan,a.rebuild,a.journal,a.apply)),flush=True)
