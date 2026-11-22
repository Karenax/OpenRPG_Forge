"""Plan multiple disjoint URP duplicate groups with complete shared dependencies."""
import argparse,collections,hashlib,json,re
from pathlib import Path
import vault_storage as storage
from unity_work_shared_registry import load as load_shared
from unity_work_retained_registry import load as load_kept

ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run');VAULT=Path(r'F:\OpenRPG_AssetVault');WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
def norm(p):return str(p).replace('\\','/').casefold()
def plan(output,inventory_path=None,audit_path=None):
    root=ROOT.resolve(strict=True);vault=VAULT.resolve(strict=True);work=WORK.resolve(strict=True);output=Path(output)
    if output.parent.resolve(strict=True)!=work or output.exists():raise ValueError('invalid output')
    inventory=Path(inventory_path) if inventory_path else work/'urp-duplicate-bytes-inventory-20261115.json';audit=Path(audit_path) if audit_path else work/'urp-duplicate-active-references-20261115.json'
    if inventory.resolve(strict=True).parent!=work or audit.resolve(strict=True).parent!=work:raise ValueError('inventory outside work root')
    iraw=inventory.read_bytes();araw=audit.read_bytes();data=json.loads(iraw);refs=json.loads(araw)
    if data.get('state') not in ('urp_index_duplicate_leads','unity_index_duplicate_leads') or refs.get('state')!='classified':raise ValueError('inventory incomplete')
    blocked=set(refs['blocked_paths']);sp,sraw,overlays=load_shared(vault,root);kp,kraw,keeps=load_kept(vault,root)
    shared=collections.Counter(norm(root.joinpath(*r[1].parts)) for o in overlays for r in o.rows.values())
    kept=collections.Counter(norm(root/r['path']) for _,_,doc in keeps for r in doc['files'])
    groups=[];skipped=collections.Counter()
    for number,group in enumerate(data['groups'],1):
        available=[]
        for item in group['members']:
            path=Path(item['path']);meta=Path(str(path)+'.meta')
            if not path.is_file() or not meta.is_file():skipped['missing']+=1;continue
            path=storage.confined(root,path);meta=storage.confined(root,meta)
            with storage.locked_source(path,share_delete=False) as f:
                if path.stat().st_size!=group['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=group['sha256']:raise ValueError('asset differs '+str(path))
            with storage.locked_source(meta,share_delete=False) as f:payload=f.read(1024*1024+1)
            if len(payload)>1024*1024 or not isinstance(item.get('guid'),str) or not re.search(rb'(?m)^guid: '+item['guid'].encode()+rb'\s*$',payload):raise ValueError('metadata GUID differs '+str(meta))
            key=norm(path);available.append({'path':str(path),'guid':item['guid'],'meta_sha256':storage.sha(payload),'shared_dependencies':shared[key],'retained_dependencies':kept[key],'blocked':key in blocked})
        if len(available)<2:continue
        canonical=max(available,key=lambda x:(x['blocked'],x['retained_dependencies'],x['shared_dependencies'],'/urp/' in norm(x['path']),norm(x['path'])))
        targets=[x for x in available if x is not canonical and not x['blocked'] and not x['retained_dependencies']]
        if not targets:skipped['no_eligible_target']+=1;continue
        groups.append({'group':number,'sha256':group['sha256'],'bytes':group['bytes'],'canonical':canonical,'targets':targets})
        if number%25==0:print('Planned group',number,'/',len(data['groups']),flush=True)
    if inventory.read_bytes()!=iraw or audit.read_bytes()!=araw or sp.read_bytes()!=sraw or kp.read_bytes()!=kraw:raise ValueError('planning inputs changed')
    result={'schema':'openrpg.urp-shared-batch-plan.v1','state':'planning_only','shared_registry_sha256':storage.sha(sraw),'retained_registry_sha256':storage.sha(kraw),'inventory_sha256':storage.sha(iraw),'audit_sha256':storage.sha(araw),'inventory_name':inventory.name,'audit_name':audit.name,'groups':groups,'skipped':dict(skipped),'limits':'Planning only; bytes and metadata rehashed, no registry changes or removals.'}
    encoded=(json.dumps(result,indent=2)+'\n').encode('utf8')
    with output.open('xb') as f:f.write(encoded)
    return {'state':'planning_only','groups':len(groups),'targets':sum(len(x['targets']) for x in groups),'logical_bytes':sum(x['bytes']*len(x['targets']) for x in groups),'skipped':dict(skipped),'sha256':storage.sha(encoded)}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--inventory',type=Path);p.add_argument('--audit',type=Path);a=p.parse_args();print(json.dumps(plan(a.output,a.inventory,a.audit)),flush=True)
