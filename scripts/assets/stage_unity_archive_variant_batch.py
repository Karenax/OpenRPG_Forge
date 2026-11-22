"""Stage one pack's differing HDRP work files and preserved URP counterparts."""
import argparse,hashlib,json,re
from pathlib import Path
import vault_storage as storage
from unity_work_archive_registry import load as load_archives
from unity_work_retained_registry import load as load_retained

ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run');VAULT=Path(r'F:\OpenRPG_AssetVault');WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
def norm(p):return str(p).replace('\\','/').casefold()
def digest(path):
    with storage.locked_source(path,share_delete=False) as stream:return hashlib.file_digest(stream,'sha256').hexdigest()

def stage(family,output,retained_output,provenance_map=None,inventory_path=None,audit_path=None):
    if not re.fullmatch(r'[a-z0-9-]+',family):raise ValueError('invalid family')
    root=ROOT.resolve(strict=True);vault=VAULT.resolve(strict=True);work=WORK.resolve(strict=True)
    output=Path(output);retained_output=Path(retained_output)
    if any(p.parent.resolve(strict=True)!=work or p.exists() for p in (output,retained_output)):raise ValueError('invalid output')
    data_path=Path(inventory_path) if inventory_path else work/'pipeline-index-different-asset-leads-20261115.json'
    ref_path=Path(audit_path) if audit_path else work/'unity-work-different-pipeline-active-references-20261115.json'
    if data_path.resolve(strict=True).parent!=work or ref_path.resolve(strict=True).parent!=work:raise ValueError('inventory outside work root')
    data_raw=data_path.read_bytes();data=json.loads(data_raw);ref_raw=ref_path.read_bytes();refs=json.loads(ref_raw)
    if refs.get('state')!='classified':raise ValueError('reference audit incomplete')
    blocked=set(refs['blocked_paths']);source=storage.confined(root,root/family/'source.v1.json');source_raw=source.read_bytes()
    overrides={};used_overrides=set()
    if provenance_map is not None:
        map_path=Path(provenance_map).resolve(strict=True)
        if map_path.parent!=work:raise ValueError('provenance map outside work root')
        mapping=json.loads(map_path.read_bytes())
        if mapping.get('state')!='verified_provenance_copy' or not isinstance(mapping.get('rows'),list):raise ValueError('invalid provenance map')
        for item in mapping['rows']:
            key=norm(item['old'])
            if key in overrides or key not in blocked:raise ValueError('invalid provenance exception scope')
            overrides[key]=item
    if storage.sha(source_raw)!=data['indexes'].get(family):raise ValueError('source index changed')
    index=json.loads(source_raw);archive=storage.confined(vault,vault/'originals/unity-purchased/hivemind'/family/Path(index['archive_path']).name)
    archive_rel=archive.relative_to(vault).as_posix();archive_pin=index['archive_sha256']
    old_index={norm(root/family/x['stored_path']):x for x in index['files'] if x.get('kind')=='asset'}
    _,_,registered=load_archives(vault,root);archived={norm(root/r['old']) for _,_,d in registered for r in d['rows']}
    _,_,keep=load_retained(vault,root);already_kept={norm(root/r['path']) for _,_,d in keep for r in d['files']}
    rows=[];retained=[];skipped=[];seen_keep=set()
    for r in (x for x in data['rows'] if x['hdrp']['index']==family):
        old=Path(r['hdrp']['path']);new=Path(r['urp']['path']);oldkey=norm(old)
        if oldkey in archived:skipped.append({'path':str(old),'reason':'already_archived'});continue
        if (oldkey in blocked and oldkey not in overrides) or oldkey+'.meta' in blocked:skipped.append({'path':str(old),'reason':'active_reference'});continue
        if not all(p.is_file() for p in (old,new,Path(str(old)+'.meta'),Path(str(new)+'.meta'))):skipped.append({'path':str(old),'reason':'missing_source'});continue
        old=storage.confined(root,old);new=storage.confined(root,new);om=storage.confined(root,Path(str(old)+'.meta'));nm=storage.confined(root,Path(str(new)+'.meta'))
        x=old_index.get(norm(old))
        if not x or x.get('guid')!=r['hdrp']['guid'] or x.get('sha256')!=r['hdrp']['sha256']:raise ValueError('index source differs')
        if '/hdrp' not in norm(old) or '/urp/' not in norm(new):raise ValueError('pipeline scope differs')
        if old.stat().st_size!=r['hdrp']['bytes'] or digest(old)!=r['hdrp']['sha256'] or new.stat().st_size!=r['urp']['bytes'] or digest(new)!=r['urp']['sha256']:raise ValueError('source bytes differ from index')
        meta_pins=[]
        for p,guid in ((om,r['hdrp']['guid']),(nm,r['urp']['guid'])):
            with storage.locked_source(p,share_delete=False) as f:raw=f.read(1024*1024+1)
            if len(raw)>1024*1024 or not re.search(rb'(?m)^guid: '+guid.encode()+rb'\s*$',raw):raise ValueError('metadata GUID differs')
            meta_pins.append(storage.sha(raw))
        row={'old':old.relative_to(root).as_posix(),'archive':archive_rel,'archive_sha256':archive_pin,'guid':x['guid'],'archive_member':'asset','sha256':x['sha256'],'bytes':x['bytes'],'source_asset_path':x['source_path'],'old_meta_sha256':meta_pins[0]}
        if oldkey in overrides:
            copy=storage.confined(vault,Path(overrides[oldkey]['copy']))
            if overrides[oldkey].get('sha256')!=x['sha256'] or digest(copy)!=x['sha256']:raise ValueError('provenance copy differs')
            row['provenance_copy']=str(copy);used_overrides.add(oldkey)
        rows.append(row)
        for p,pin in ((new,r['urp']['sha256']),(nm,meta_pins[1])):
            key=norm(p)
            if key not in already_kept and key not in seen_keep:
                retained.append({'path':p.relative_to(root).as_posix(),'sha256':pin,'bytes':p.stat().st_size});seen_keep.add(key)
    if len(rows)>500:raise ValueError('batch too large')
    if set(overrides)!=used_overrides:raise ValueError('provenance exceptions not fully applied')
    if not rows:return {'state':'no_candidates','skipped':skipped}
    if source.read_bytes()!=source_raw or data_path.read_bytes()!=data_raw or ref_path.read_bytes()!=ref_raw:raise ValueError('input changed')
    archive_doc={'schema':'openrpg.unity-work-archive-paths.v1','work_root':str(root),'state':'prepared_only','rows':rows}
    keep_doc={'schema':'openrpg.unity-work-retained-paths.v1','work_root':str(root),'files':retained}
    for p,d in ((output,archive_doc),(retained_output,keep_doc)):
        with p.open('xb') as f:f.write((json.dumps(d,indent=2)+'\n').encode('utf8'))
    return {'state':'prepared_only','family':family,'files':len(rows),'retained_pins':len(retained),'bytes':sum(x['bytes'] for x in rows),'skipped':len(skipped)}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--family',required=True);p.add_argument('--output',type=Path,required=True);p.add_argument('--retained-output',type=Path,required=True);p.add_argument('--provenance-map',type=Path);p.add_argument('--inventory',type=Path);p.add_argument('--audit',type=Path)
    a=p.parse_args();print(json.dumps(stage(a.family,a.output,a.retained_output,a.provenance_map,a.inventory,a.audit)),flush=True)
