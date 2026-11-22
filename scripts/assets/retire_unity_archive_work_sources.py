"""Retire archive-reconstructible Unity work files after a pinned extraction proof."""
import argparse,contextlib,hashlib,json,os,shutil,sys
from pathlib import Path
sys.path.insert(0,r'E:\CodexData\skills\openrpg-import-assets\scripts')
import asset_import
import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_variant_transition import exclusive_storage_lock
from retire_relinked_source_copies import active_references
from retire_unity_work_texture_batch import check_processes
from unity_work_shared_paths import relative
from unity_work_shared_registry import assert_not_retained
from unity_work_archive_registry import load

ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run')
VAULT=Path(r'F:\OpenRPG_AssetVault')
WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')

def allowed_scope(key,row):
    return '/hdrp' in key or (row.get('nested_archive') is True and '/urp/' in key and key.endswith('.unitypackage'))

def run(manifest,proof_path,reconstruction,journal,apply):
    if os.name=='nt':
        import ctypes
        runtime=ctypes.CDLL('ucrtbase')
        if runtime._getmaxstdio()<4096 and runtime._setmaxstdio(4096)<4096:raise ValueError('unable to increase the open file limit')
    root=ROOT.resolve(strict=True);vault=VAULT.resolve(strict=True);work=WORK.resolve(strict=True)
    manifest=Path(manifest).resolve(strict=True);proof_path=Path(proof_path).resolve(strict=True)
    reconstruction=Path(reconstruction).resolve(strict=True);journal=Path(journal)
    if manifest.parent!=work or proof_path.parent!=work or reconstruction.parent!=work or journal.parent.resolve(strict=True)!=work or journal.exists():raise ValueError('invalid work paths')
    raw=manifest.read_bytes();pin=storage.sha(raw);doc=json.loads(raw);proof=json.loads(proof_path.read_bytes());rows=doc.get('rows')
    if (doc.get('schema')!='openrpg.unity-work-archive-paths.v1' or Path(doc.get('work_root','')).resolve(strict=True)!=root
        or not isinstance(rows,list) or not 1<=len(rows)<=500 or proof.get('state')!='passed' or proof.get('recovery_sha256')!=pin or proof.get('files')!=len(rows)):
        raise ValueError('archive reconstruction proof differs')
    targets={};archives={}
    for row in rows:
        rel=relative(row.get('old'));old=storage.confined(root,root.joinpath(*rel.parts));key=str(old).replace('\\','/').casefold()
        if key in targets or not allowed_scope(key,row) or not storage.valid_hex(row.get('old_meta_sha256'),64):raise ValueError('invalid archive retirement scope')
        candidate=storage.confined(reconstruction,reconstruction.joinpath(*rel.parts))
        with storage.locked_source(candidate,share_delete=False) as stream:
            if candidate.stat().st_size!=row['bytes'] or hashlib.file_digest(stream,'sha256').hexdigest()!=row['sha256']:raise ValueError('reconstructed source differs')
        archive=storage.confined(vault,vault.joinpath(*relative(row['archive']).parts))
        if archive in archives and archives[archive]!=row['archive_sha256']:raise ValueError('conflicting archive pin')
        archives[archive]=row['archive_sha256'];targets[key]=(old,row)
    check_processes();before=shutil.disk_usage(root).free
    with asset_import.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        registry,registry_raw,existing=load(vault,root);covered={row['old'].casefold() for _,_,d in existing for row in d['rows']}
        if any(row['old'].casefold() in covered for _,row in targets.values()):raise ValueError('source already archived')
        provenance={}
        for key,(old,row) in targets.items():
            if 'provenance_copy' not in row:continue
            copy=storage.confined(vault,Path(row['provenance_copy']))
            stream=stack.enter_context(storage.locked_source(copy,share_delete=False))
            if hashlib.file_digest(stream,'sha256').hexdigest()!=row['sha256']:raise ValueError('provenance copy differs')
            provenance[key]={'path':str(copy).replace('\\','/').casefold(),'sha256':row['sha256']}
        assert_not_retained(vault,root,[old for old,_ in targets.values()]);source_raw,model_raw=active_references(vault,set(targets),provenance);check_processes()
        for archive,archive_pin in archives.items():
            stream=stack.enter_context(storage.locked_source(archive,share_delete=False))
            if hashlib.file_digest(stream,'sha256').hexdigest()!=archive_pin:raise ValueError('archive changed')
        handles=[]
        for old,row in targets.values():
            meta=storage.confined(root,Path(str(old)+'.meta'));sidecar=stack.enter_context(storage.locked_source(meta,share_delete=False))
            if hashlib.file_digest(sidecar,'sha256').hexdigest()!=row['old_meta_sha256']:raise ValueError('original metadata changed')
            handle=stack.enter_context(ExclusiveSource(old))
            if old.stat().st_size!=row['bytes'] or handle.sha256()!=row['sha256']:raise ValueError('source changed')
            handles.append((old,handle))
        if manifest.read_bytes()!=raw or (registry.exists() and registry.read_bytes()!=registry_raw) or (vault/'metadata/asset-import-registry.v1.json').read_bytes()!=model_raw or (vault/'metadata/asset-source-support-registry.v1.json').read_bytes()!=source_raw:raise ValueError('inputs changed')
        result={'state':'verified_only','files':len(handles),'logical_bytes':sum(r['bytes'] for _,r in targets.values()),'manifest_sha256':pin}
        if not apply:return result
        rel='metadata/asset-source-support-transactions/unity-work-archive-'+pin+'.json';receipt=vault/rel
        if receipt.exists():
            if receipt.read_bytes()!=raw:raise ValueError('archive receipt conflict')
        else:
            with receipt.open('xb') as output:output.write(raw);output.flush();os.fsync(output.fileno())
        registered=json.loads(registry_raw) if registry_raw else {'schema':'openrpg.unity-work-archive-registry.v1','manifests':[]}
        registered['manifests'].append({'manifest':rel,'sha256':pin});asset_import.atomic(registry,registered)
        if not any(p==receipt for p,_,_ in load(vault,root)[2]):raise ValueError('archive registry publication failed')
        with journal.open('x',encoding='utf8') as output:
            for old,handle in handles:
                output.write(json.dumps({'state':'verified','old':str(old)})+'\n');output.flush();os.fsync(output.fileno())
                handle.mark_delete();output.write(json.dumps({'state':'marked_delete','old':str(old)})+'\n');output.flush();os.fsync(output.fileno())
    if any(old.exists() for old,_ in targets.values()):raise ValueError('retired source still exists')
    return dict(result,state='removed_verified',manifest=str(receipt),free_delta_observed=shutil.disk_usage(root).free-before)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('manifest','proof','reconstruction','journal'):p.add_argument('--'+name,type=Path,required=True)
    p.add_argument('--apply',action='store_true');a=p.parse_args()
    print(json.dumps(run(a.manifest,a.proof,a.reconstruction,a.journal,a.apply)),flush=True)
