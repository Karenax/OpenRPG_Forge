"""Prepare exact Unity asset-byte duplicates while retaining both distinct metadata files."""
import argparse,hashlib,json
from pathlib import Path
import vault_storage as storage
from unity_work_shared_registry import load

WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run')
VAULT=Path(r'F:\OpenRPG_AssetVault')

def prepare(output,extension,limit):
    work=WORK.resolve(strict=True);root=ROOT.resolve(strict=True);vault=VAULT.resolve(strict=True)
    output=Path(output)
    if output.parent.resolve(strict=True)!=work or output.exists() or extension not in ('.png','.fbx','.tga','.asset') or not 1<=limit<=200:
        raise ValueError('invalid output, extension or batch size')
    audit=work/'identical-assets-different-meta-audit-20261115.json';raw=audit.read_bytes();doc=json.loads(raw)
    if doc.get('state')!='audited':raise ValueError('audit incomplete')
    _,_,overlays=load(vault,root)
    registered={str(root.joinpath(*r[0].parts)).replace('\\','/').casefold() for o in overlays for r in o.rows.values()}
    assets=[];files=[];protected=[]
    candidates=sorted((x for x in doc['rows'] if x.get('state')=='different_meta' and Path(x['path']).suffix.casefold()==extension),key=lambda x:-x['bytes'])
    for item in candidates:
        if len(assets)>=limit:break
        if str(Path(item['path'])).replace('\\','/').casefold() in registered:continue
        old=storage.confined(root,Path(item['path']));kept=storage.confined(root,Path(item['retained']))
        for path in (old,kept):
            with storage.locked_source(path,share_delete=False) as stream:
                if path.stat().st_size!=item['bytes'] or hashlib.file_digest(stream,'sha256').hexdigest()!=item['sha256']:
                    raise ValueError('asset changed '+str(path))
        for path,pin in ((Path(str(old)+'.meta'),item['old_meta_sha256']),(Path(str(kept)+'.meta'),item['retained_meta_sha256'])):
            path=storage.confined(root,path)
            with storage.locked_source(path,share_delete=False) as stream:
                if hashlib.file_digest(stream,'sha256').hexdigest()!=pin:raise ValueError('metadata changed '+str(path))
            protected.append({'path':path.relative_to(root).as_posix(),'sha256':pin})
        files.append({'old':old.relative_to(root).as_posix(),'retained':kept.relative_to(root).as_posix(),'sha256':item['sha256'],'bytes':item['bytes']})
        assets.append({'old':str(old),'retained':str(kept),'guid':item['old_guid'],'retained_guid':item['retained_guid'],
                       'old_meta_sha256':item['old_meta_sha256'],'retained_meta_sha256':item['retained_meta_sha256']})
    if audit.read_bytes()!=raw:raise ValueError('audit changed')
    if not assets:return {'state':'no_candidates'}
    manifest={'schema':'openrpg.unity-work-shared-paths.v1','work_root':str(root),'state':'prepared_only',
              'extension':extension,'preserve_metadata':True,'assets':assets,'files':files,'protected_metadata':protected}
    encoded=(json.dumps(manifest,indent=2)+'\n').encode('utf8')
    with output.open('xb') as f:f.write(encoded)
    return {'state':'prepared_only','assets':len(assets),'files':len(files),'logical_bytes':sum(x['bytes'] for x in files),'sha256':storage.sha(encoded)}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True)
    p.add_argument('--extension',choices=('.png','.fbx','.tga','.asset'),required=True);p.add_argument('--limit',type=int,default=100)
    a=p.parse_args();print(json.dumps(prepare(a.output,a.extension,a.limit)),flush=True)
