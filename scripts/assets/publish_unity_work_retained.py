"""Pin explicitly retained Unity work files before later cleanup."""
import argparse,contextlib,hashlib,json,os,sys
from pathlib import Path
sys.path.insert(0,r'E:\CodexData\skills\openrpg-import-assets\scripts')
import asset_import
import vault_storage as storage
from publish_variant_transition import exclusive_storage_lock
from unity_work_shared_paths import relative
from unity_work_retained_registry import load

ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run');VAULT=Path(r'F:\OpenRPG_AssetVault');WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')

def publish(manifest):
    if os.name=='nt':
        import ctypes
        runtime=ctypes.CDLL('ucrtbase')
        if runtime._getmaxstdio()<4096 and runtime._setmaxstdio(4096)<4096:raise ValueError('unable to increase the open file limit')
    vault=VAULT.resolve(strict=True);root=ROOT.resolve(strict=True);work=WORK.resolve(strict=True);manifest=Path(manifest).resolve(strict=True)
    if manifest.parent!=work:raise ValueError('manifest must be in work root')
    raw=manifest.read_bytes();doc=json.loads(raw);pin=storage.sha(raw)
    if doc.get('schema')!='openrpg.unity-work-retained-paths.v1' or Path(doc.get('work_root','')).resolve(strict=True)!=root or not isinstance(doc.get('files'),list) or not doc['files']:raise ValueError('invalid manifest')
    with asset_import.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        registry,regraw,existing=load(vault,root);seen={r['path'].casefold() for _,_,d in existing for r in d['files']};selected=set()
        for row in doc['files']:
            rel=relative(row.get('path'));key=rel.as_posix().casefold()
            if key in selected or key in seen or not storage.valid_hex(row.get('sha256'),64) or type(row.get('bytes')) is not int or row['bytes']<0:raise ValueError('invalid retained source')
            path=storage.confined(root,root.joinpath(*rel.parts));stream=stack.enter_context(storage.locked_source(path,share_delete=False))
            if os.fstat(stream.fileno()).st_size!=row['bytes'] or hashlib.file_digest(stream,'sha256').hexdigest()!=row['sha256']:raise ValueError('retained source changed')
            selected.add(key)
        if manifest.read_bytes()!=raw or (registry.exists() and registry.read_bytes()!=regraw):raise ValueError('inputs changed')
        rel='metadata/asset-source-support-transactions/unity-work-retained-'+pin+'.json';receipt=vault/rel
        if receipt.exists():
            if receipt.read_bytes()!=raw:raise ValueError('receipt conflict')
        else:
            with receipt.open('xb') as output:output.write(raw);output.flush();os.fsync(output.fileno())
        reg=json.loads(regraw) if regraw else {'schema':'openrpg.unity-work-retained-registry.v1','manifests':[]}
        reg['manifests'].append({'manifest':rel,'sha256':pin});asset_import.atomic(registry,reg)
        if not any(p==receipt for p,_,_ in load(vault,root)[2]):raise ValueError('retained publication failed')
    return {'state':'published','files':len(selected),'manifest_sha256':pin,'manifest':str(receipt)}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--manifest',type=Path,required=True);a=p.parse_args()
    print(json.dumps(publish(a.manifest)))
