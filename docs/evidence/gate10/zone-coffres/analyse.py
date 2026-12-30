import sys,json,csv,math,statistics
from pathlib import Path
from collections import defaultdict, Counter
def percentile(values,p):
    return sorted(values)[math.ceil(len(values)*p)-1]
def med(values):
    return round(statistics.median(values),2) if values else None
def analyse(folder):
    folder=Path(folder)
    frames=json.loads((folder/'frame-timings.json').read_text(encoding='utf-8-sig'))
    assert not frames['truncated']
    times={s['frame']:s for s in frames['samples']}
    shots=defaultdict(list)
    with (folder/'bench.csv').open() as f:
        for x in csv.DictReader(f):
            if int(x['age'])>=40 and int(x['frame']) in times:
                shots[int(x['step'])].append(x)
    print(folder.name,len(times),'frames',len(shots),'steps')
    result=[]
    for step,rows in shots.items():
        samples=[times[int(r['frame'])] for r in rows]
        ms=[s['frame_ms'] for s in samples]
        bad=sum(not s['projection_ready'] or s['simulation_ready'] is not True for s in samples)
        slow=sorted(ms,reverse=True)[:math.ceil(len(ms)/100)]
        p95=percentile(ms,.95)
        low=1000/statistics.mean(slow)
        counts=[int(r['triangles']) for r in rows if int(r['mesh_count'])]
        missing=[int(r['unknown']) for r in rows if int(r['mesh_count'])]
        gpu=defaultdict(list)
        for r in rows:
            for item in r['gpu'].split(';'):
                if not item:continue
                k,v=item.rsplit('=',1)
                gpu[k].append(float(v))
        keys=['main_opaque_pass_3d','main_transparent_pass_3d','main_transmissive_pass_3d']
        def sums(suffix):
            return sum(med(v) for k,v in gpu.items() if k.endswith(suffix) and any(t in k for t in keys))
        inp=sums('clipper_invocations')
        out=sums('clipper_primitives_out')
        main_ms=sums('elapsed_gpu')
        sample=rows[0]
        record=[folder.name,step,int(sample['count']),int(sample['placed']),len(ms),bad,
                round(statistics.mean(ms),2),round(p95,2),round(percentile(ms,.99),2),round(max(ms),2),round(low,2),
                med(counts),max(missing,default=0),inp,out,round(main_ms,2),
                int(rows[-1]['colliders']),samples[-1]['tick']-samples[0]['tick'],
                med(gpu['render/camera_perf_gpu/elapsed_gpu']),med(gpu['render/early prepass/clipper_invocations']),
                med(gpu['render/source_object_shadow/elapsed_gpu']),min(counts,default=0),max(counts,default=0)]
        result.append(record)
        print(*record[1:])
    return result
if __name__=='__main__':
    data=[]
    for path in sys.argv[1:]:
        data.extend(analyse(path))
    with Path(__file__).with_name('mesures.csv').open('w',newline='',encoding='utf-8-sig') as f:
        w=csv.writer(f,delimiter=';')
        w.writerow('serie palier coffres triangles_places images indisponibles moyenne_ms p95_ms p99_ms max_ms bas_1pct_ips triangles_cpu_camera maillages_non_comptes primitives_gpu_entree primitives_gpu_sortie passes_principales_gpu_ms colliders ticks camera_gpu_ms primitives_prepass ombres_objets_ms camera_min camera_max'.split())
        w.writerows(data)
