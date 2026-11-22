"""SHA-pinned recovery of archived Unity work files without replacing metadata."""
import argparse,hashlib,json,os,re,tempfile
from pathlib import Path
import vault_storage as storage
from unity_work_shared_paths import relative
from reconstruct_unity_archive_sources import reconstruct

REGISTRY='metadata/unity-work-archive-paths-registry.v1.json'

def load(vault,root):
    vault=Path(vault).resolve(strict=True);root=Path(root).resolve(strict=True);path=vault/REGISTRY
    if not path.exists():return path,None,[]
    path=storage.confined(vault,path);raw=path.read_bytes();doc=json.loads(raw)
    if doc.get('schema')!='openrpg.unity-work-archive-registry.v1' or not isinstance(doc.get('manifests'),list):raise ValueError('invalid archive registry')
    manifests=[];seen=set();paths=set()
    for entry in doc['manifests']:
        if set(entry)!={'manifest','sha256'} or not storage.valid_hex(entry['sha256'],64):raise ValueError('invalid archive registry entry')
        rel=relative(entry['manifest']);key=rel.as_posix().casefold()
        if key in seen:raise ValueError('duplicate archive manifest')
        seen.add(key);manifest=storage.confined(vault,vault.joinpath(*rel.parts));data=manifest.read_bytes()
        if storage.sha(data)!=entry['sha256']:raise ValueError('archive manifest SHA differs')
        item=json.loads(data)
        if item.get('schema')!='openrpg.unity-work-archive-paths.v1' or Path(item.get('work_root','')).resolve(strict=True)!=root:raise ValueError('archive work root differs')
        rows=item.get('rows')
        if not isinstance(rows,list) or not rows:raise ValueError('archive rows missing')
        for row in rows:
            old=relative(row.get('old'));archive=relative(row.get('archive'));oldkey=old.as_posix().casefold()
            if oldkey in paths or not re.fullmatch(r'[0-9a-f]{32}',row.get('guid','')) or row.get('archive_member')!='asset':raise ValueError('invalid archive source')
            if not all(storage.valid_hex(row.get(k),64) for k in ('sha256','archive_sha256','old_meta_sha256')) or type(row.get('bytes')) is not int or row['bytes']<0:raise ValueError('invalid archive source pins')
            if not isinstance(row.get('source_asset_path'),str) or not row['source_asset_path'].startswith('Assets/'):raise ValueError('invalid Unity source path')
            storage.confined(vault,vault.joinpath(*archive.parts));paths.add(oldkey)
        manifests.append((manifest,data,item))
    if path.read_bytes()!=raw:raise ValueError('archive registry changed')
    return path,raw,manifests

def restore_all(vault,root,scratch,family=None):
    vault=Path(vault).resolve(strict=True);root=Path(root).resolve(strict=True);scratch=Path(scratch).resolve(strict=True)
    if family is not None and not re.fullmatch(r'[a-z0-9-]+',family):raise ValueError('invalid family')
    registry,raw,manifests=load(vault,root);restored=0;selected=0
    for manifest,data,doc in manifests:
        if family is not None:
            families={relative(row['old']).parts[0].casefold() for row in doc['rows']}
            if family.casefold() not in families:continue
            if families!={family.casefold()}:raise ValueError('archive manifest spans multiple families')
        selected+=1
        with tempfile.TemporaryDirectory(prefix='r-',dir=scratch) as temporary:
            temp=Path(temporary);dest=temp/'r'
            result=reconstruct(vault,manifest,dest,temp)
            if result['files']!=len(doc['rows']) or manifest.read_bytes()!=data:raise ValueError('archive reconstruction incomplete')
            for row in doc['rows']:
                rel=relative(row['old']);target=root.joinpath(*rel.parts);parent=storage.confined(root,target.parent)
                target=parent/target.name;meta=storage.confined(root,Path(str(target)+'.meta'))
                with storage.locked_source(meta,share_delete=False) as sidecar:
                    if hashlib.file_digest(sidecar,'sha256').hexdigest()!=row['old_meta_sha256']:raise ValueError('original Unity metadata changed')
                    if target.exists():
                        with storage.locked_source(storage.confined(root,target),share_delete=False) as current:
                            if hashlib.file_digest(current,'sha256').hexdigest()!=row['sha256']:raise ValueError('existing source differs')
                        continue
                    source=dest.joinpath(*rel.parts);created=False
                    try:
                        with source.open('rb') as inp,target.open('xb') as out:
                            created=True;digest=hashlib.sha256()
                            while chunk:=inp.read(1024*1024):out.write(chunk);digest.update(chunk)
                            out.flush();os.fsync(out.fileno())
                        if digest.hexdigest()!=row['sha256'] or target.stat().st_size!=row['bytes']:raise ValueError('restored source differs')
                    except BaseException:
                        if created:target.unlink(missing_ok=True)
                        raise
                    restored+=1
        if registry.read_bytes()!=raw:raise ValueError('archive registry changed')
    return {'state':'restored','manifests':selected,'files':restored}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('action',choices=('restore-all',));p.add_argument('--vault',type=Path,required=True)
    p.add_argument('--work-root',type=Path,required=True);p.add_argument('--scratch',type=Path,required=True);p.add_argument('--family')
    a=p.parse_args();print(json.dumps(restore_all(a.vault,a.work_root,a.scratch,a.family)))
