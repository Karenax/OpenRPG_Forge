"""Relink pinned diagnostic texture bytes while retaining original provenance."""
import argparse,contextlib,copy,hashlib,importlib.util,json,os,sys,uuid
from pathlib import Path
import vault_storage as storage
from publish_variant_transition import ensure_vault_directory,exclusive_storage_lock

ROOT=Path(r'F:\OpenRPG_ImportWork\hivemind-run');VAULT=Path(r'F:\OpenRPG_AssetVault');WORK=Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
IMPORTER=Path(r'E:\CodexData\skills\openrpg-import-assets\scripts\source_support_import.py')
def norm(s):return str(s).replace('\\','/').casefold()
def encode(obj):return (json.dumps(obj,indent=2,ensure_ascii=False,sort_keys=True)+'\n').encode('utf8')

def rewrite(catalog,old,new,pin,meta_pin):
    result=copy.deepcopy(catalog);changed=[];count=0
    for owner in result['assets']:
        local=0
        for alias in owner.get('consolidated_sources',[]):
            detail=alias.get('original_detail',{});limitations=detail.get('preview_source_limitations',{})
            for texture in limitations.get('textures',[]):
                if norm(texture.get('source',''))!=norm(old):continue
                if (texture.get('source_sha256')!=pin or texture.get('archived_sha256')!=pin or texture.get('source_meta_sha256')!=meta_pin
                    or norm(texture.get('source_meta',''))!=norm(str(old)+'.meta') or 'original_source_path' in texture):raise ValueError('diagnostic texture metadata differs')
                texture['original_source_path']=texture['source'];texture['source']=str(new);local+=1
        if local:changed.append(owner['id']);count+=local
    if not count:raise ValueError('no supported diagnostic texture references')
    return result,changed,count

def prepare(stage,old,new):
    vault=VAULT.resolve(strict=True);root=ROOT.resolve(strict=True);work=WORK.resolve(strict=True);stage=Path(stage)
    if stage.parent.resolve(strict=True)!=work or stage.exists():raise ValueError('invalid stage')
    old=storage.confined(root,Path(old));new=storage.confined(root,Path(new))
    if old==new or old.suffix.casefold()!='.png' or new.suffix.casefold()!='.png':raise ValueError('invalid texture paths')
    with storage.locked_source(old,share_delete=False) as f:pin=hashlib.file_digest(f,'sha256').hexdigest()
    with storage.locked_source(new,share_delete=False) as f:
        if hashlib.file_digest(f,'sha256').hexdigest()!=pin:raise ValueError('texture bytes differ')
    meta=storage.confined(root,Path(str(old)+'.meta'))
    with storage.locked_source(meta,share_delete=False) as f:meta_pin=hashlib.file_digest(f,'sha256').hexdigest()
    pointer=storage.confined(vault,vault/'metadata/asset-source-support-registry.v1.json');asset=storage.confined(vault,vault/'metadata/asset-import-registry.v1.json');praw=pointer.read_bytes();araw=asset.read_bytes();record=json.loads(praw)
    source=storage.confined(vault,vault/record['path']);sraw=source.read_bytes()
    if storage.sha(sraw)!=record['sha256']:raise ValueError('source catalog changed')
    proposed,ids,count=rewrite(json.loads(sraw),old,new,pin,meta_pin);catalog=encode(proposed)
    if len(catalog)>64*1024*1024:raise ValueError('catalog exceeds reader limit')
    if pointer.read_bytes()!=praw or asset.read_bytes()!=araw:raise ValueError('registry changed')
    plan={'schema':'openrpg.source-diagnostic-texture-relink.v1','state':'prepared_only','old':str(old),'retained':str(new),'sha256':pin,'old_meta_sha256':meta_pin,
          'source_registry_sha256':storage.sha(praw),'asset_registry_sha256':storage.sha(araw),'prior_catalog_sha256':storage.sha(sraw),'new_catalog_sha256':storage.sha(catalog),'changed_ids':ids,'references':count}
    stage.mkdir();(stage/'plan.json').write_bytes(encode(plan));(stage/'source-support.v1.json').write_bytes(catalog)
    return {'state':'prepared_only','cards':len(ids),'references':count,'catalog_bytes':len(catalog)}

def publish(stage,importer_sha):
    vault=VAULT.resolve(strict=True);root=ROOT.resolve(strict=True);stage=Path(stage).resolve(strict=True);work=WORK.resolve(strict=True)
    if stage.parent!=work or storage.sha(IMPORTER.read_bytes())!=importer_sha:raise ValueError('stage or importer differs')
    spec=importlib.util.spec_from_file_location('source_support_canonical',IMPORTER);importer=importlib.util.module_from_spec(spec);spec.loader.exec_module(importer)
    plan_raw=(stage/'plan.json').read_bytes();plan=json.loads(plan_raw);catalog=(stage/'source-support.v1.json').read_bytes()
    if plan.get('schema')!='openrpg.source-diagnostic-texture-relink.v1' or storage.sha(catalog)!=plan['new_catalog_sha256']:raise ValueError('stage changed')
    with importer.shared_import_lock(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        state=importer.load_state(vault)
        if storage.sha(state['support_registry_raw'])!=plan['source_registry_sha256'] or storage.sha(state['asset_registry_raw'])!=plan['asset_registry_sha256'] or storage.sha(state['catalog_raw'])!=plan['prior_catalog_sha256']:raise ValueError('registry changed')
        for name in ('old','retained'):
            path=storage.confined(root,Path(plan[name]));f=stack.enter_context(storage.locked_source(path,share_delete=False))
            if hashlib.file_digest(f,'sha256').hexdigest()!=plan['sha256']:raise ValueError('texture changed')
        meta=storage.confined(root,Path(plan['old']+'.meta'));f=stack.enter_context(storage.locked_source(meta,share_delete=False))
        if hashlib.file_digest(f,'sha256').hexdigest()!=plan['old_meta_sha256']:raise ValueError('metadata changed')
        expected,ids,count=rewrite(json.loads(state['catalog_raw']),plan['old'],plan['retained'],plan['sha256'],plan['old_meta_sha256'])
        if encode(expected)!=catalog or ids!=plan['changed_ids'] or count!=plan['references'] or (stage/'plan.json').read_bytes()!=plan_raw:raise ValueError('stage no longer reproducible')
        revision=plan['new_catalog_sha256'];directory=ensure_vault_directory(vault,['metadata','asset-source-support-revisions'])/revision
        if directory.exists():
            if storage.sha(storage.confined(vault,directory/'source-support.v1.json').read_bytes())!=revision:raise ValueError('revision conflict')
        else:
            partial=directory.with_name(revision+'.partial-'+uuid.uuid4().hex);partial.mkdir();dest=partial/'source-support.v1.json'
            with dest.open('xb') as f:f.write(catalog);f.flush();os.fsync(f.fileno())
            os.replace(partial,directory)
        if state['support_registry_path'].read_bytes()!=state['support_registry_raw'] or state['asset_registry_path'].read_bytes()!=state['asset_registry_raw']:raise ValueError('registry changed before publication')
        pointer={'path':(directory/'source-support.v1.json').relative_to(vault).as_posix(),'revision':revision,'schema_version':1,'sha256':revision}
        txdir=ensure_vault_directory(vault,['metadata','asset-source-support-transactions']);tx=txdir/(uuid.uuid4().hex+'.json')
        receipt={'schema':'openrpg.source-diagnostic-texture-relink-transaction.v1','state':'prepared','prior_pointer':state['support_registry'],'new_pointer':pointer,'plan_sha256':storage.sha(plan_raw)}
        importer.atomic_write(tx,importer.canonical_json(receipt));importer.atomic_write(state['support_registry_path'],importer.canonical_json(pointer))
        if json.loads(state['support_registry_path'].read_bytes())!=pointer:raise ValueError('pointer readback differs')
        receipt['state']='committed';importer.atomic_write(tx,importer.canonical_json(receipt))
    return {'state':'committed','revision':revision,'cards':len(ids),'references':count,'transaction':str(tx)}

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('action',choices=('prepare','publish'));p.add_argument('--stage',type=Path,required=True);p.add_argument('--old',type=Path);p.add_argument('--retained',type=Path);p.add_argument('--importer-sha256')
    a=p.parse_args();print(json.dumps(prepare(a.stage,a.old,a.retained) if a.action=='prepare' else publish(a.stage,a.importer_sha256)))
