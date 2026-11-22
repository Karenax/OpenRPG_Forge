"""Pinned work-tree files that must survive Unity archive-backed deduplication."""
import json
from pathlib import Path
import vault_storage as storage
from unity_work_shared_paths import relative

REGISTRY='metadata/unity-work-retained-paths-registry.v1.json'

def load(vault,root):
    vault=Path(vault).resolve(strict=True);root=Path(root).resolve(strict=True);path=vault/REGISTRY
    if not path.exists():return path,None,[]
    path=storage.confined(vault,path);raw=path.read_bytes();doc=json.loads(raw)
    if doc.get('schema')!='openrpg.unity-work-retained-registry.v1' or not isinstance(doc.get('manifests'),list):raise ValueError('invalid retained registry')
    results=[];seen=set();paths=set()
    for entry in doc['manifests']:
        if set(entry)!={'manifest','sha256'} or not storage.valid_hex(entry['sha256'],64):raise ValueError('invalid retained registry entry')
        rel=relative(entry['manifest']);key=rel.as_posix().casefold()
        if key in seen:raise ValueError('duplicate retained manifest')
        seen.add(key);manifest=storage.confined(vault,vault.joinpath(*rel.parts));data=manifest.read_bytes()
        if storage.sha(data)!=entry['sha256']:raise ValueError('retained manifest SHA differs')
        value=json.loads(data)
        if value.get('schema')!='openrpg.unity-work-retained-paths.v1' or Path(value.get('work_root','')).resolve(strict=True)!=root or not isinstance(value.get('files'),list) or not value['files']:
            raise ValueError('invalid retained paths manifest')
        for row in value['files']:
            name=relative(row.get('path'));pathkey=name.as_posix().casefold()
            if pathkey in paths or not storage.valid_hex(row.get('sha256'),64) or type(row.get('bytes')) is not int or row['bytes']<0:raise ValueError('invalid retained path')
            paths.add(pathkey)
        results.append((manifest,data,value))
    if path.read_bytes()!=raw:raise ValueError('retained registry changed')
    return path,raw,results
