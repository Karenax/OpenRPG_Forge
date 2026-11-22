"""Plan one same-byte URP group and enumerate protected registry dependencies."""
import argparse,collections,hashlib,json,re
from pathlib import Path
import vault_storage as storage
from unity_work_shared_registry import load as load_shared
from unity_work_retained_registry import load as load_kept

ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run');VAULT=Path(r'F:\OpenRPG_AssetVault');WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
def norm(p):return str(p).replace('\\','/').casefold()
def plan(number,output):
    root=ROOT.resolve(strict=True);vault=VAULT.resolve(strict=True);work=WORK.resolve(strict=True);output=Path(output)
    if output.parent.resolve(strict=True)!=work or output.exists() or number<1:raise ValueError('invalid output or group')
    inventory=work/'urp-duplicate-bytes-inventory-20261115.json';audit=work/'urp-duplicate-active-references-20261115.json';iraw=inventory.read_bytes();araw=audit.read_bytes();data=json.loads(iraw);references=json.loads(araw)
    if data.get('state')!='urp_index_duplicate_leads' or references.get('state')!='classified':raise ValueError('inventory incomplete')
    group=data['groups'][number-1];blocked=set(references['blocked_paths']);sp,sraw,overlays=load_shared(vault,root);kp,kraw,keeps=load_kept(vault,root)
    members={norm(x['path']):x for x in group['members']};dependencies=collections.Counter();shared_deps=collections.defaultdict(list);keep_deps=collections.defaultdict(list)
    for overlay in overlays:
        for old,retained,pin,size in overlay.rows.values():
            key=norm(root.joinpath(*retained.parts))
            if key in members:
                if pin!=group['sha256'] or size!=group['bytes']:raise ValueError('shared dependency pin differs')
                dependencies[key]+=1;shared_deps[key].append({'manifest':str(overlay.manifest),'old':old.as_posix()})
    for manifest,_,doc in keeps:
        for row in doc['files']:
            key=norm(root/row['path'])
            if key in members:
                if row['sha256']!=group['sha256'] or row['bytes']!=group['bytes']:raise ValueError('retained dependency pin differs')
                dependencies[key]+=1;keep_deps[key].append(str(manifest))
    unblocked=[key for key in members if key not in blocked]
    if not unblocked:raise ValueError('all candidates actively referenced')
    canonical=max(members,key=lambda key:(key in blocked,dependencies[key],key));targets=[key for key in unblocked if key!=canonical]
    if not targets:raise ValueError('no removable candidates')
    paths=[]
    for key,item in members.items():
        p=storage.confined(root,Path(item['path']));meta=storage.confined(root,Path(str(p)+'.meta'))
        with storage.locked_source(p,share_delete=False) as f:
            if p.stat().st_size!=group['bytes'] or hashlib.file_digest(f,'sha256').hexdigest()!=group['sha256']:raise ValueError('asset differs '+str(p))
        with storage.locked_source(meta,share_delete=False) as f:m=f.read(1024*1024+1)
        if len(m)>1024*1024 or not isinstance(item.get('guid'),str) or not re.search(rb'(?m)^guid: '+item['guid'].encode()+rb'\s*$',m):raise ValueError('metadata GUID differs')
        paths.append({'path':str(p),'guid':item['guid'],'meta_sha256':storage.sha(m),'canonical':key==canonical,'retire':key in targets,
                      'shared_dependencies':shared_deps[key],'retained_dependencies':keep_deps[key]})
    if inventory.read_bytes()!=iraw or audit.read_bytes()!=araw or sp.read_bytes()!=sraw or kp.read_bytes()!=kraw:raise ValueError('planning inputs changed')
    result={'schema':'openrpg.urp-shared-group-plan.v1','state':'planning_only','group':number,'sha256':group['sha256'],'bytes':group['bytes'],
            'shared_registry_sha256':storage.sha(sraw),'retained_registry_sha256':storage.sha(kraw),'inventory_sha256':storage.sha(iraw),'audit_sha256':storage.sha(araw),
            'canonical':members[canonical]['path'],'paths':paths,'limits':'No registries changed or files retired; active references checked only by earlier audit.'}
    encoded=(json.dumps(result,indent=2)+'\n').encode('utf8')
    with output.open('xb') as f:f.write(encoded)
    return {'state':'planning_only','members':len(members),'targets':len(targets),'shared_dependencies':sum(len(x['shared_dependencies']) for x in paths if x['retire']),
            'retained_dependencies':sum(len(x['retained_dependencies']) for x in paths if x['retire']),'logical_bytes':group['bytes']*len(targets),'sha256':storage.sha(encoded)}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--group',type=int,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args();print(json.dumps(plan(a.group,a.output)))
