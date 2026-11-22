"""Remove only an explicitly verified temporary Unity reconstruction on E:."""
import argparse,json,os,shutil,stat
from pathlib import Path

WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
def remove_checked(destination,expected,allow_partial=False):
    work=WORK.resolve(strict=True);destination=Path(destination).absolute()
    if destination.parent.resolve(strict=True)!=work or destination.resolve(strict=True)!=destination:raise ValueError('unexpected reconstruction path')
    seen=set();reparse=getattr(stat,'FILE_ATTRIBUTE_REPARSE_POINT',0x400)
    def check(path):
        info=os.lstat(path)
        if stat.S_ISLNK(info.st_mode) or getattr(info,'st_file_attributes',0)&reparse:raise ValueError('reparse point in reconstruction')
    check(destination)
    for directory,dirs,files in os.walk(destination,followlinks=False):
        base=Path(directory)
        for name in dirs:check(base/name)
        for name in files:
            path=base/name;check(path);seen.add(path)
    if (allow_partial and not seen.issubset(expected)) or (not allow_partial and seen!=expected):raise ValueError('reconstruction contents differ from proof')
    before=shutil.disk_usage(work).free;shutil.rmtree(destination)
    return {'state':'removed','files':len(seen),'free_delta_observed':shutil.disk_usage(work).free-before}

def cleanup(destination,proof_path):
    work=WORK.resolve(strict=True);destination=Path(destination).absolute();proof_path=Path(proof_path).resolve(strict=True)
    if proof_path.parent!=work:raise ValueError('unexpected proof path')
    doc=json.loads(proof_path.read_bytes());outputs=doc.get('outputs')
    if doc.get('state')!='passed' or not isinstance(outputs,list) or doc.get('files')!=len(outputs):raise ValueError('invalid reconstruction proof')
    expected=set()
    for row in outputs:
        path=Path(row['output']).absolute()
        if not path.is_relative_to(destination) or path in expected:raise ValueError('invalid reconstruction output')
        expected.add(path)
    return remove_checked(destination,expected)

def cleanup_partial(destination,manifest_path):
    from unity_work_shared_paths import relative
    work=WORK.resolve(strict=True);destination=Path(destination).absolute();manifest_path=Path(manifest_path).resolve(strict=True)
    if manifest_path.parent!=work:raise ValueError('unexpected manifest path')
    doc=json.loads(manifest_path.read_bytes());rows=doc.get('rows')
    if doc.get('schema')!='openrpg.unity-work-archive-paths.v1' or not isinstance(rows,list) or not rows:raise ValueError('invalid archive manifest')
    expected={destination.joinpath(*relative(row['old']).parts) for row in rows}
    if len(expected)!=len(rows):raise ValueError('duplicate archive destination')
    return remove_checked(destination,expected,allow_partial=True)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--destination',type=Path,required=True);p.add_argument('--proof',type=Path,required=True)
    a=p.parse_args();print(json.dumps(cleanup(a.destination,a.proof)))
