"""Compare original and staged hair glTF imports in Blender without saving a scene."""
import array
import hashlib
import json
from pathlib import Path
import sys

import bpy


def signature(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    result=bpy.ops.import_scene.gltf(filepath=str(path))
    if 'FINISHED' not in result:raise ValueError('glTF import failed: '+str(path))
    objects=[]
    for obj in sorted(bpy.data.objects,key=lambda x:x.name):
        row={'name':obj.name,'type':obj.type,'matrix':[round(x,8) for r in obj.matrix_world for x in r]}
        if obj.type=='MESH':
            mesh=obj.data;coords=array.array('f',[0.0])*(len(mesh.vertices)*3);mesh.vertices.foreach_get('co',coords)
            weights=[]
            for vertex in mesh.vertices:
                weights.append([(g.group,round(g.weight,8)) for g in vertex.groups])
            row.update(vertices=len(mesh.vertices),polygons=len(mesh.polygons),loops=len(mesh.loops),
                       coordinate_sha256=hashlib.sha256(coords.tobytes()).hexdigest(),weights=weights,
                       materials=[m.name if m else None for m in mesh.materials])
        if obj.type=='ARMATURE':
            row['bones']=[(bone.name,bone.parent.name if bone.parent else None) for bone in obj.data.bones]
        objects.append(row)
    images=[]
    for image in bpy.data.images:
        if image.source!='FILE':continue
        source=Path(bpy.path.abspath(image.filepath))
        if not source.is_file():raise ValueError('missing imported image: '+str(source))
        images.append(hashlib.sha256(source.read_bytes()).hexdigest())
    actions=sorted((a.name,tuple(round(x,5) for x in a.frame_range)) for a in bpy.data.actions)
    return {'objects':objects,'images':sorted(images),'actions':actions}


def main():
    args=sys.argv[sys.argv.index('--')+1:];plan_path,root,mirror,output=map(Path,args)
    plan=json.loads(plan_path.read_bytes());comparisons=[]
    for item in plan['documents']:
        source=Path(item['path']);staged=mirror/source.relative_to(root)
        a,b=signature(source),signature(staged)
        if a!=b:raise ValueError('imported data differs: '+str(source))
        comparisons.append({'path':str(source),'objects':len(a['objects']),'images':len(a['images']),'actions':len(a['actions'])})
    result={'state':'passed','documents':len(comparisons),'comparisons':comparisons,
            'limitations':'Blender import structure and image bytes; no rendered image or Forge Studio test.'}
    output.write_text(json.dumps(result,indent=2)+'\n',encoding='utf8')
    print('HAIR_GLTF_COMPARISON_PASS',len(comparisons),flush=True)


if __name__=='__main__':main()
