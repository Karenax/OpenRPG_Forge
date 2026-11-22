"""Stage identical HDRP/URP bytes across packs while preserving both metadata files."""
import argparse,hashlib,json,re
from pathlib import Path
import vault_storage as storage
from unity_work_shared_registry import load

ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run');VAULT=Path(r'F:\OpenRPG_AssetVault');WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
def stage(extension,output,provenance_map=None):
    root=ROOT.resolve(strict=True);vault=VAULT.resolve(strict=True);work=WORK.resolve(strict=True);output=Path(output)
    if extension not in ('.png','.tga','.mat','.shadersubgraph','.exr','.prefab','.fbx') or output.parent.resolve(strict=True)!=work or output.exists():raise ValueError('invalid output or extension')
    leads=work/'crosspack-identical-unity-leads-20261115.json';raw=leads.read_bytes();doc=json.loads(raw)
    if doc.get('state')!='historical_crosspath_identical_leads':raise ValueError('invalid lead inventory')
    audit=work/'crosspack-all-active-references-20261115.json';audit_raw=audit.read_bytes();reference_audit=json.loads(audit_raw)
    if reference_audit.get('state')!='classified':raise ValueError('active reference audit incomplete')
    blocked=set(reference_audit['blocked_paths'])
    overrides={}
    if provenance_map is not None:
        map_path=Path(provenance_map).resolve(strict=True)
        if map_path.parent!=work:raise ValueError('provenance map outside work root')
        mapping=json.loads(map_path.read_bytes())
        if mapping.get('state')!='verified_provenance_copy' or not isinstance(mapping.get('rows'),list):raise ValueError('invalid provenance map')
        for row in mapping['rows']:
            key=str(row['old']).replace('\\','/').casefold()
            if key in overrides or key not in blocked:raise ValueError('invalid provenance exception')
            overrides[key]=row
    _,_,overlays=load(vault,root);norm=lambda p:str(p).replace('\\','/').casefold()
    registered={norm(root.joinpath(*r[0].parts)) for o in overlays for r in o.rows.values()}
    files=[];assets=[];protected=[];used=set();skipped=[]
    for item in (r for r in doc['rows'] if r['suffix']==extension):
        old=Path(item['old']['path']);oldkey=norm(old)
        if oldkey in blocked and oldkey not in overrides:skipped.append({'path':str(old),'reason':'active_reference'});continue
        if oldkey in registered:skipped.append({'path':str(old),'reason':'already_registered'});continue
        if not old.is_file() or not Path(str(old)+'.meta').is_file():skipped.append({'path':str(old),'reason':'old_missing'});continue
        old=storage.confined(root,old);pin=item['old']['sha256'];guid=item['old']['guid']
        chosen=None
        for candidate in sorted(item['retained_candidates'],key=lambda x:x['path'].casefold()):
            path=Path(candidate['path']);meta=Path(str(path)+'.meta')
            if norm(path) in used or not path.is_file() or not meta.is_file():continue
            chosen=(storage.confined(root,path),candidate);break
        if chosen is None:skipped.append({'path':str(old),'reason':'no_available_distinct_retained'});continue
        kept,candidate=chosen;kguid=candidate['guid'];meta_info=[]
        for path in (old,kept):
            with storage.locked_source(path,share_delete=False) as f:
                if path.stat().st_size!=item['old']['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=pin:raise ValueError('asset bytes differ')
        for path,g in ((old,guid),(kept,kguid)):
            meta=storage.confined(root,Path(str(path)+'.meta'))
            with storage.locked_source(meta,share_delete=False) as f:payload=f.read(1024*1024+1)
            if len(payload)>1024*1024 or not isinstance(g,str) or not re.search(rb'(?m)^guid: '+g.encode()+rb'\s*$',payload):raise ValueError('metadata GUID differs')
            meta_info.append(storage.sha(payload));protected.append({'path':meta.relative_to(root).as_posix(),'sha256':storage.sha(payload)})
        files.append({'old':old.relative_to(root).as_posix(),'retained':kept.relative_to(root).as_posix(),'sha256':pin,'bytes':item['old']['bytes']})
        asset={'old':str(old),'retained':str(kept),'guid':guid,'retained_guid':kguid,'old_meta_sha256':meta_info[0],'retained_meta_sha256':meta_info[1]}
        if oldkey in overrides:
            provenance=storage.confined(vault,Path(overrides[oldkey]['copy']))
            with storage.locked_source(provenance,share_delete=False) as f:
                if overrides[oldkey].get('sha256')!=pin or hashlib.file_digest(f,'sha256').hexdigest()!=pin:raise ValueError('provenance copy differs')
            asset['provenance_copy']=str(provenance)
        assets.append(asset);used.add(norm(kept))
    if leads.read_bytes()!=raw or audit.read_bytes()!=audit_raw:raise ValueError('inventory changed')
    if not files:return {'state':'no_candidates','skipped':skipped}
    result={'schema':'openrpg.unity-work-shared-paths.v1','work_root':str(root),'state':'prepared_only','extension':extension,'preserve_metadata':True,'files':files,'assets':assets,'protected_metadata':protected,'skipped':skipped}
    encoded=(json.dumps(result,indent=2)+'\n').encode('utf8')
    with output.open('xb') as f:f.write(encoded)
    return {'state':'prepared_only','assets':len(assets),'bytes':sum(x['bytes'] for x in files),'sha256':storage.sha(encoded),'skipped':len(skipped)}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--extension',required=True);p.add_argument('--output',type=Path,required=True);p.add_argument('--provenance-map',type=Path);a=p.parse_args();print(json.dumps(stage(a.extension,a.output,a.provenance_map)),flush=True)
