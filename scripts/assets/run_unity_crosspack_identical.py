"""Retire one staged class of exact cross-pack Unity bytes, preserving metadata."""
import argparse,json
from pathlib import Path
import stage_unity_crosspack_identical as stage
import retire_unity_work_texture_batch as retire

WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
def run(extension,prefix,provenance_map=None):
    if not prefix or not all(c.isascii() and (c.isalnum() or c=='-') for c in prefix):raise ValueError('invalid prefix')
    work=WORK.resolve(strict=True);manifest=work/(prefix+'.json');journal=work/(prefix+'-retirement.jsonl');summary=work/(prefix+'-summary.json')
    if any(p.exists() for p in (manifest,journal,summary)):raise ValueError('existing run')
    prepared=stage.stage(extension,manifest,provenance_map);print(json.dumps({'phase':'staged',**prepared}),flush=True)
    if prepared['state']=='no_candidates':return prepared
    removed=retire.run(manifest,prepared['sha256'],journal,True)
    result={'state':'completed','extension':extension,'prepared':prepared,'retired':removed}
    with summary.open('x',encoding='utf8') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps({'phase':'completed','extension':extension,'assets':removed['assets'],'free_delta_observed':removed['free_delta_observed']}),flush=True)
    return result

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--extension',required=True);p.add_argument('--prefix',required=True);p.add_argument('--provenance-map',type=Path);a=p.parse_args();run(a.extension,a.prefix,a.provenance_map)
