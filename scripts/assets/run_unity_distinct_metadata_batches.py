"""Sequentially retire verified identical Unity bytes while keeping distinct metadata."""
import argparse,json,os
from pathlib import Path
import retire_unity_work_texture_batch as retire
import stage_unity_distinct_metadata_batch as stage

WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')

def run(prefix,extension,batches,limit):
    if not prefix or not all(c.isascii() and (c.isalnum() or c=='-') for c in prefix):raise ValueError('invalid prefix')
    if extension not in ('.png','.fbx','.tga','.asset') or not 1<=batches<=10 or not 1<=limit<=200:raise ValueError('invalid scope')
    work=WORK.resolve(strict=True);summary=work/(prefix+'-summary.jsonl');results=[]
    with summary.open('x',encoding='utf8') as output:
        for number in range(1,batches+1):
            name=f'{prefix}-{number:03d}';manifest=work/(name+'.json');journal=work/(name+'-retirement.jsonl')
            prepared=stage.prepare(manifest,extension,limit)
            if prepared['state']=='no_candidates':break
            result=retire.run(manifest,prepared['sha256'],journal,True);result['batch']=number
            output.write(json.dumps(result)+'\n');output.flush();os.fsync(output.fileno());results.append(result)
            print(json.dumps(result),flush=True)
    return {'state':'completed_bounded_run','assets':sum(x['assets'] for x in results),'batches':len(results),
            'logical_bytes':sum(x['logical_bytes'] for x in results),'free_delta_observed_sum':sum(x['free_delta_observed'] for x in results),'summary':str(summary)}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--prefix',required=True)
    p.add_argument('--extension',choices=('.png','.fbx','.tga','.asset'),required=True)
    p.add_argument('--batches',type=int,default=1);p.add_argument('--limit',type=int,default=100)
    a=p.parse_args();print(json.dumps(run(a.prefix,a.extension,a.batches,a.limit)),flush=True)
