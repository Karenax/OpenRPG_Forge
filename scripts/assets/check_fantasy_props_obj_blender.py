"""Compare OBJ imports before and after staged material relinks; no scene saved."""
import array
import hashlib
import json
from pathlib import Path
import sys
import bpy


def signature(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    result = bpy.ops.wm.obj_import(filepath=str(path))
    if 'FINISHED' not in result:
        raise ValueError('OBJ import failed: '+str(path))
    objects = []
    for obj in sorted(bpy.data.objects,key=lambda x:x.name):
        row={'name':obj.name,'type':obj.type,'matrix':[round(x,8) for r in obj.matrix_world for x in r]}
        if obj.type=='MESH':
            coords=array.array('f',[0.0])*(len(obj.data.vertices)*3)
            obj.data.vertices.foreach_get('co',coords)
            row.update(vertices=len(obj.data.vertices),polygons=len(obj.data.polygons),
                       coordinate_sha256=hashlib.sha256(coords.tobytes()).hexdigest(),
                       materials=[m.name if m else None for m in obj.data.materials])
        objects.append(row)
    images=[]
    for image in bpy.data.images:
        if image.source!='FILE':continue
        p=Path(bpy.path.abspath(image.filepath))
        if not p.is_file():
            images.append({'name':p.name.casefold(),'state':'missing'});continue
        with p.open('rb') as f:pin=hashlib.file_digest(f,'sha256').hexdigest()
        images.append({'name':p.name.casefold(),'state':'present','sha256':pin})
    return {'objects':objects,'images':sorted(images,key=lambda x:(x['name'],x['state']))}


def main():
    args=sys.argv[sys.argv.index('--')+1:];original,mirror,output=map(Path,args)
    paths=sorted(original.glob('*.obj'))
    if len(paths)!=94:raise ValueError('unexpected OBJ count')
    rows=[]
    for path in paths:
        left=signature(path);right=signature(mirror/'OBJ'/path.name)
        if left!=right:raise ValueError('OBJ import differs: '+path.name)
        rows.append({'name':path.name,'objects':len(left['objects']),'images':len(left['images'])})
    result={'state':'passed','objects':len(rows),'comparisons':rows,
            'limitations':'Import structures and loaded image hashes only; no Studio or rendered image.'}
    output.write_text(json.dumps(result,indent=2)+'\n',encoding='utf8')
    print('OBJ_COMPARISON_PASS',len(rows),flush=True)


if __name__=='__main__':main()
