"""Stage, reconstruct, protect, retire and verify one Unity variant pack."""
import argparse,hashlib,json,re
from pathlib import Path
import cleanup_unity_reconstruction as cleanup
import publish_unity_work_retained as publish
import reconstruct_unity_archive_sources as reconstruction
import retire_unity_archive_work_sources as retire
import stage_unity_archive_variant_batch as stage
import verify_unity_archive_variant_batch as verify

WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run');VAULT=Path(r'F:\OpenRPG_AssetVault')

def run(family,prefix,resume=False,provenance_map=None,inventory=None,audit=None):
    if not re.fullmatch(r'[a-z0-9-]+',family) or not re.fullmatch(r'[a-z0-9-]+',prefix):raise ValueError('invalid family or prefix')
    work=WORK.resolve(strict=True);vault=VAULT.resolve(strict=True);root=ROOT.resolve(strict=True)
    path=lambda suffix:work/(prefix+'-'+suffix)
    manifest=path('archive.json');retained=path('retained.json');dest=work/('r-'+hashlib.sha256(prefix.encode()).hexdigest()[:12]);proof=path('proof.json');journal=path('retirement.jsonl');summary=path('summary.json')
    if resume:
        if not manifest.is_file() or not retained.is_file() or any(p.exists() for p in (dest,proof,journal,summary)):raise ValueError('run is not safely resumable')
        prior=json.loads(manifest.read_bytes());rows=prior.get('rows',[])
        if prior.get('schema')!='openrpg.unity-work-archive-paths.v1' or not rows or any(not x['old'].casefold().startswith(family.casefold()+'/') for x in rows):raise ValueError('resume scope differs')
        prepared={'state':'prepared_only','family':family,'files':len(rows),'bytes':sum(x['bytes'] for x in rows),'resumed':True}
    else:
        if any(p.exists() for p in (manifest,retained,dest,proof,journal,summary)):raise ValueError('existing run: inspect before resuming')
        prepared=stage.stage(family,manifest,retained,provenance_map,inventory,audit) if any((provenance_map,inventory,audit)) else stage.stage(family,manifest,retained)
    print(json.dumps({'phase':'staged',**prepared}),flush=True)
    if prepared['state']=='no_candidates':return prepared
    tested=reconstruction.reconstruct(vault,manifest,dest,work)
    with proof.open('x',encoding='utf8') as f:json.dump(tested,f,indent=2);f.write('\n')
    print(json.dumps({'phase':'reconstructed','files':tested['files']}),flush=True)
    keep=json.loads(retained.read_bytes())
    published=publish.publish(retained) if keep['files'] else {'state':'already_protected','files':0}
    print(json.dumps({'phase':'retained',**published}),flush=True)
    removed=retire.run(manifest,proof,dest,journal,True);print(json.dumps({'phase':'retired',**removed}),flush=True)
    checked=verify.verify(vault,root,manifest,retained);print(json.dumps({'phase':'verified',**checked}),flush=True)
    cleaned=cleanup.cleanup(dest,proof);result={'state':'completed','family':family,'prepared':prepared,'retained':published,'retired':removed,'verified':checked,'temporary_cleanup':cleaned}
    with summary.open('x',encoding='utf8') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps({'phase':'completed','family':family,'files':removed['files'],'free_delta_observed':removed['free_delta_observed']}),flush=True)
    return result

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--family',required=True);p.add_argument('--prefix',required=True);p.add_argument('--resume',action='store_true');p.add_argument('--provenance-map',type=Path);p.add_argument('--inventory',type=Path);p.add_argument('--audit',type=Path);a=p.parse_args();run(a.family,a.prefix,a.resume,a.provenance_map,a.inventory,a.audit)
