"""Verify a retired archive-backed batch and its retained Unity counterparts."""
import argparse,hashlib,json
from pathlib import Path
from unity_work_archive_registry import load as load_archive
from unity_work_retained_registry import load as load_retained

def verify(vault,root,manifest,retained):
    root=Path(root).resolve(strict=True);vault=Path(vault).resolve(strict=True);a=json.loads(Path(manifest).read_bytes());k=json.loads(Path(retained).read_bytes())
    _,_,archives=load_archive(vault,root);_,_,keeps=load_retained(vault,root)
    archived={r['old'].casefold():r for _,_,d in archives for r in d['rows']};protected={r['path'].casefold():r for _,_,d in keeps for r in d['files']}
    for row in a['rows']:
        if archived.get(row['old'].casefold())!=row:raise ValueError('archive mapping missing')
        old=root/row['old'];meta=Path(str(old)+'.meta')
        if old.exists() or not meta.is_file() or hashlib.sha256(meta.read_bytes()).hexdigest()!=row['old_meta_sha256']:raise ValueError('retired file or metadata differs')
    for row in k['files']:
        if protected.get(row['path'].casefold())!=row:raise ValueError('retained mapping missing')
        path=root/row['path']
        with path.open('rb') as f:
            if path.stat().st_size!=row['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:raise ValueError('retained file differs')
    return {'state':'verified','archived_files':len(a['rows']),'retained_files':len(k['files'])}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('vault','root','manifest','retained'):p.add_argument('--'+n,type=Path,required=True)
    a=p.parse_args();print(json.dumps(verify(a.vault,a.root,a.manifest,a.retained)))
