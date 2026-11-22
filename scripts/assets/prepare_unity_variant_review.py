"""Prepare and reconstruct differing Unity variants without publishing or retiring."""
import argparse,json,re
from pathlib import Path
import cleanup_unity_reconstruction as cleanup
import reconstruct_unity_archive_sources as reconstruction
import stage_unity_archive_variant_batch as stage

WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion');VAULT=Path(r'F:\OpenRPG_AssetVault')
def run(family):
    if not re.fullmatch(r'[a-z0-9-]+',family):raise ValueError('invalid family')
    work=WORK.resolve(strict=True);vault=VAULT.resolve(strict=True);stem='crosspath-review-'+family+'-20261115'
    archive=work/(stem+'-archive.json');retained=work/(stem+'-retained.json');proof=work/(stem+'-proof.json');dest=work/('r-review-'+family)
    if any(p.exists() for p in (archive,retained,proof,dest)):raise ValueError('review already exists')
    result=stage.stage(family,archive,retained,None,work/'crosspath-guid-enriched-20261115.json',work/'crosspath-guid-active-references-20261115.json')
    if result['state']!='prepared_only':raise ValueError('review has no eligible files')
    print(json.dumps({'family':family,'phase':'staged','files':result['files']}),flush=True)
    reconstructed=reconstruction.reconstruct(vault,archive,dest,work)
    with proof.open('x',encoding='utf8') as f:json.dump(reconstructed,f,indent=2);f.write('\n')
    cleaned=cleanup.cleanup(dest,proof)
    return {'family':family,'state':'reconstruction_verified_no_retirement','files':result['files'],'logical_bytes':result['bytes'],'temporary_cleanup':cleaned}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--family',required=True);a=p.parse_args();print(json.dumps(run(a.family)),flush=True)
