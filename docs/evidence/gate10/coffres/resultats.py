from pathlib import Path
import csv, sys
from collections import defaultdict
root=Path(sys.argv[1])
dest=Path(__file__).parent
records=[]
for w in (1920,2560,3840):
    for suffix in ('','-repeat','-confirm','-joueur','-forge'):
        path=root/f'{w}{suffix}.txt'
        if not path.exists():continue
        for line in path.read_text(encoding='utf-8-sig').splitlines():
            if line.startswith('RESULT '):
                row=line.split()[1:]
                assert len(row)==13
                records.append([path.stem,*row])
with (dest/'mesures.csv').open('w',encoding='utf-8-sig',newline='') as f:
    writer=csv.writer(f,delimiter=';')
    writer.writerow('chargeur serie largeur index modele instances triangles primitives images moyenne_ms mediane_ms p95_ms p99_ms max_ms bas_1pct_ips'.split())
    writer.writerows([['Forge' if '-' not in row[0] or row[0].endswith(('repeat','forge')) else 'Bevy',*row] for row in records])
print(len(records),'paliers')
groups=defaultdict(list)
for serie,w,index,name,n,tri,primitives,frames,mean,median,p95,p99,maximum,low in records:
    if serie.endswith('confirm'):continue
    if name=='joueur' and serie.endswith('forge'): name='joueur-forge'
    groups[int(w),name,int(n)].append((float(p95),float(low),int(tri),float(mean)))
for w in (1920,2560,3840):
    for name in ('three','blender','relief','mixte','joueur','joueur-forge'):
        ok=[]
        for (width,model,n),rows in groups.items():
            if width!=w or model!=name or len(rows)<2 and model!='joueur':continue
            if max(r[0] for r in rows)<=1000/60 and min(r[1] for r in rows)>=50:
                ok.append((n,rows))
        if ok:
            n,rows=max(ok)
            print(w,name,n,rows[0][2],max(r[0] for r in rows),min(r[1] for r in rows),len(rows))
