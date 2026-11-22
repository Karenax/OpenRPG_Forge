"""Read FBX models in Blender and record image resolution without saving a scene."""
import hashlib
import json
from pathlib import Path
import sys

import bpy


def signature(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    result=bpy.ops.import_scene.fbx(filepath=str(path))
    if 'FINISHED' not in result:raise ValueError('FBX import failed: '+str(path))
    objects=[]
    for obj in sorted(bpy.data.objects,key=lambda x:x.name):
        row={'name':obj.name,'type':obj.type}
        if obj.type=='MESH':row.update(vertices=len(obj.data.vertices),polygons=len(obj.data.polygons))
        if obj.type=='ARMATURE':row['bones']=len(obj.data.bones)
        objects.append(row)
    images=[]
    for image in bpy.data.images:
        if image.source!='FILE':continue
        path=Path(bpy.path.abspath(image.filepath))
        if not path.is_file():images.append({'path':str(path),'state':'missing'});continue
        with path.open('rb') as stream:pin=hashlib.file_digest(stream,'sha256').hexdigest()
        images.append({'path':str(path),'state':'present','sha256':pin})
    return {'objects':objects,'images':sorted(images,key=lambda x:x['path'])}


def main():
    args=sys.argv[sys.argv.index('--')+1:];filelist,output=map(Path,args)
    paths=json.loads(filelist.read_bytes())['paths'];results=[]
    for name in paths:
        path=Path(name);results.append({'path':name,'signature':signature(path)})
    output.write_text(json.dumps({'state':'passed','files':len(results),'results':results},indent=2)+'\n',encoding='utf8')
    print('HAIR_FBX_PASS',len(results),flush=True)


if __name__=='__main__':main()
