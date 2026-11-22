"""Prepare immutable nested Viking catalog redirects for identical FBX sources."""
import argparse
import copy
import json
import os
import re
from pathlib import Path

import vault_storage as storage
from prepare_variant_metadata_transition import encoded
from stage_source_support_relinks import digest_file


def replace_direct_fbx(value, mapping, hits):
    if not isinstance(value,dict) or not isinstance(value.get('source_fbx'),str):return
    old=value['source_fbx'];key=os.path.normpath(old).replace('\\','/').casefold()
    if key not in mapping:return
    row=mapping[key]
    if not Path(old).is_absolute() or Path(old).suffix.casefold()!='.fbx' or Path(row['retained']).suffix.casefold()!='.fbx':
        raise ValueError('invalid direct FBX reference')
    value['source_fbx']=row['retained'];hits[key]=hits.get(key,0)+1


def replace_source_paths(value, document, vault, mapping, hits):
    if isinstance(value,list):
        for child in value:replace_source_paths(child,document,vault,mapping,hits)
    elif isinstance(value,dict):
        replace_direct_fbx(value,mapping,hits)
        evidence=value.get('embedded_pixel_evidence')
        if isinstance(evidence,str):
            raw=Path(evidence)
            key=os.path.normpath(str(raw if raw.is_absolute() else document.parent/raw)).replace('\\','/').casefold()
            if key in mapping:
                row=mapping[key]
                if Path(row['old']).suffix.casefold()!='.json':raise ValueError('embedded pixel evidence must be JSON')
                value['embedded_pixel_evidence']=row['retained'];hits[key]=hits.get(key,0)+1
        for field in ('source_manifest','source_queue'):
            text=value.get(field)
            if not isinstance(text,str):continue
            raw=Path(text)
            key=os.path.normpath(str(raw if raw.is_absolute() else document.parent/raw)).replace('\\','/').casefold()
            if key in mapping:
                row=mapping[key]
                if Path(row['old']).suffix.casefold()!='.json' or value.get(field+'_sha256')!=row['sha256']:
                    raise ValueError('source witness SHA differs')
                value[field]=row['retained'];hits[key]=hits.get(key,0)+1
        meta=value.get('meta_path')
        if isinstance(meta,str):
            raw=Path(meta);candidates=set()
            if raw.is_absolute():candidates.add(os.path.normpath(str(raw)).replace('\\','/').casefold())
            else:
                for base in (vault,*[x for x in document.parents if x.is_relative_to(vault)]):
                    candidates.add(os.path.normpath(str(base/raw)).replace('\\','/').casefold())
            found={key for key in candidates if key in mapping}
            if len(found)>1:raise ValueError('ambiguous metadata path')
            if found:
                key=next(iter(found));row=mapping[key]
                if value.get('meta_sha256')!=row['sha256'] or not storage.valid_hex(value.get('meta_guid',value.get('guid')),32):
                    raise ValueError('metadata GUID or SHA differs')
                value['meta_path']=row['retained'];hits[key]=hits.get(key,0)+1
        report=value.get('audit_report')
        if isinstance(report,str):
            raw=Path(report)
            key=os.path.normpath(str(raw if raw.is_absolute() else document.parent/raw)).replace('\\','/').casefold()
            if key in mapping:
                if Path(mapping[key]['old']).suffix.casefold()!='.json':raise ValueError('audit report must be JSON')
                value['audit_report']=mapping[key]['retained'];hits[key]=hits.get(key,0)+1
        preserved=value.get('preserved_source_files')
        if isinstance(preserved,dict):
            for origin, target in list(preserved.items()):
                if not isinstance(origin,str) or not isinstance(target,str):
                    raise ValueError('invalid preserved source mapping')
                raw=Path(target)
                if raw.is_absolute():
                    key=os.path.normpath(str(raw)).replace('\\','/').casefold()
                else:
                    key=os.path.normpath(str(document.parent/raw)).replace('\\','/').casefold()
                if key in mapping:
                    preserved[origin]=mapping[key]['retained']
                    hits[key]=hits.get(key,0)+1
        path=value.get('path')
        if isinstance(path,str):
            candidates=set()
            raw=Path(path)
            if raw.is_absolute():candidates.add(os.path.normpath(str(raw)).replace('\\','/').casefold())
            else:
                for base in (vault,*[x for x in document.parents if x.is_relative_to(vault)]):
                    candidates.add(os.path.normpath(str(base/raw)).replace('\\','/').casefold())
            found={key for key in candidates if key in mapping}
            if len(found)>1:raise ValueError('ambiguous source path')
            if found:
                old=next(iter(found));row=mapping[old]
                image_record = (Path(row.get('old',old)).suffix.casefold() == '.png'
                                and value.get('source_kind') is None
                                and storage.valid_hex(value.get('guid'),32)
                                and storage.valid_hex(value.get('meta_sha256'),64)
                                and isinstance(value.get('meta_path'),str)
                                and value.get('bytes') == row['bytes'])
                witness_record = (Path(row.get('old',old)).suffix.casefold() == '.json'
                                  and (set(value) in ({'path','sha256','bytes'}, {'path','sha256'})
                                       or (set(value) in ({'path','sha256','bytes','source_kind'},
                                                          {'path','sha256','bytes','source_kind','original_source_path'})
                                           and value['source_kind'] in ('source-manifest','source-queue')
                                           and ('original_source_path' not in value or isinstance(value['original_source_path'],str))))
                                  and ('bytes' not in value or value['bytes'] == row['bytes']))
                work_fbx_record = (row.get('work_fbx') is True and
                                   Path(row['old']).suffix.casefold() in ('.fbx', '.prefab') and
                                   value.get('guid') == row.get('guid') and
                                   storage.valid_hex(value.get('guid'), 32))
                if value.get('sha256')!=row['sha256'] or (value.get('source_kind')!='asset' and not image_record and not witness_record and not work_fbx_record):
                    raise ValueError('source metadata or SHA differs')
                value['path']=row['retained']
                hits[old]=hits.get(old,0)+1
        for child in value.values():
            if isinstance(child,(dict,list)):replace_source_paths(child,document,vault,mapping,hits)


def replace_catalog_paths(value, catalogs, changed, vault=None, mapping=None, source_hits=None, source_field='source_fbx', unified_origin=None):
    if isinstance(value,list):
        for child in value:replace_catalog_paths(child,catalogs,changed,vault,mapping,source_hits,source_field,unified_origin)
    elif isinstance(value,dict):
        path=value.get('source_catalog')
        if isinstance(path,str) and path.casefold() in catalogs:
            if unified_origin is None and value.get('source_catalog_preview_origin') is not None:
                raise ValueError('preview catalog redirect requires compatible chain before relinking')
            if unified_origin is not None:
                prior_preview=value.get('source_catalog_preview_origin')
                if prior_preview is not None and prior_preview != unified_origin:
                    raise ValueError('preview origin differs from unified origin')
                if value.get('source_catalog_prefab_origin') is not None:
                    raise ValueError('prefab origin requires separate migration')
            origin=value.get('source_catalog_prefab_origin')
            if origin is not None:
                if not isinstance(origin,dict) or set(origin)!={'path','sha256'}:
                    raise ValueError('invalid existing catalog origin')
                old_origin=storage.confined(vault,Path(origin['path']))
                if old_origin.parent!=Path(path).parent or digest_file(old_origin)!=origin['sha256']:
                    raise ValueError('existing catalog origin changed')
            if vault is not None and mapping is not None:
                # Paths in this metadata record are relative to its original
                # source catalog, not to the active metadata snapshot.
                replace_direct_fbx(value,mapping,source_hits)
                for field in source_field if isinstance(source_field,tuple) else (source_field,):
                    replace_source_paths(value.get(field,[]),Path(path),vault,mapping,source_hits)
            entry=catalogs[path.casefold()]
            if unified_origin is not None:
                value['source_catalog_preview_origin']=dict(unified_origin)
            elif origin is None:
                value['source_catalog_prefab_origin']={'path':entry['old'],'sha256':entry['old_sha256']}
            value['source_catalog']=entry['new'];changed.append(path)
        for child in list(value.values()):
            if isinstance(child,(dict,list)):replace_catalog_paths(child,catalogs,changed,vault,mapping,source_hits,source_field,unified_origin)


def prepare(vault, candidates_path, audit_path, stage):
    vault=vault.resolve(strict=True);candidate_raw=candidates_path.read_bytes();audit_raw=audit_path.read_bytes()
    candidates=json.loads(candidate_raw);audit=json.loads(audit_raw)
    source_type=candidates.get('source_type','fbx')
    if source_type not in ('fbx','fbx_preview','direct_fbx','metadata_preview','image_metadata_preview','images','images_preview','mixed','images_unified_preview','witness','witness_preview','work_fbx','work_prefab'):raise ValueError('unsupported source type')
    if candidates.get('state')!='planning_only' or audit.get('state')!='active_model_reference_audit' or audit['unresolved_catalogs']:
        raise ValueError('candidate or reference audit incomplete')
    registry=storage.confined(vault,vault/'metadata/asset-import-registry.v1.json')
    support=storage.confined(vault,vault/'metadata/asset-source-support-registry.v1.json')
    registry_raw,support_raw=registry.read_bytes(),support.read_bytes()
    if storage.sha(registry_raw)!=audit['registry_sha256'] or storage.sha(registry_raw)!=candidates['model_registry_sha256']:
        raise ValueError('model registry changed')
    if storage.sha(support_raw)!=candidates['source_registry_sha256']:
        raise ValueError('source registry changed')
    audit_rows={str(Path(x['path'])).replace('\\','/').casefold():x for x in audit['archives']}
    mapping={};catalog_paths=set()
    for row in candidates['rows']:
        if row.get('state')!='verified_bytes':raise ValueError('unverified FBX candidate')
        if source_type in ('work_fbx','work_prefab'):
            work_root = Path(r'F:\OpenRPG_ImportWork\hivemind-run').resolve(strict=True)
            old=storage.confined(work_root,Path(row['old']));new=storage.confined(work_root,Path(row['retained']))
            if not storage.valid_hex(row.get('guid'),32) or not storage.valid_hex(row.get('meta_sha256'),64):raise ValueError('work FBX metadata pin missing')
            if (digest_file(storage.confined(work_root,Path(str(old)+'.meta'))) != row['meta_sha256'] or
                    digest_file(storage.confined(work_root,Path(str(new)+'.meta'))) != row['meta_sha256']):raise ValueError('work FBX metadata differs')
            if not re.search(rb'(?m)^guid: '+row['guid'].encode()+rb'\s*$',Path(str(old)+'.meta').read_bytes()):raise ValueError('work FBX GUID differs')
        else:
            old=storage.confined(vault,Path(row['old']));new=storage.confined(vault,Path(row['retained']))
        if source_type in ('fbx','fbx_preview','direct_fbx','metadata_preview','work_fbx') and (old.suffix.casefold()!='.fbx' or new.suffix.casefold()!='.fbx'):
            raise ValueError('FBX mapping requires FBX sources')
        if source_type == 'work_prefab' and (old.suffix.casefold()!='.prefab' or new.suffix.casefold()!='.prefab'):
            raise ValueError('prefab mapping requires prefab sources')
        if source_type in ('images','images_preview','images_unified_preview','image_metadata_preview') and (old.suffix.casefold()!='.png' or new.suffix.casefold()!='.png'):
            raise ValueError('image mapping requires PNG sources')
        if source_type=='mixed' and (old.suffix.casefold() not in ('.png','.fbx') or old.suffix.casefold()!=new.suffix.casefold()):
            raise ValueError('mixed mapping requires matching PNG or FBX sources')
        if source_type in ('witness','witness_preview') and (old.suffix.casefold()!='.json' or new.suffix.casefold()!='.json'):
            raise ValueError('witness mapping requires JSON sources')
        if old.stat().st_size!=row['bytes'] or new.stat().st_size!=row['bytes'] or digest_file(old)!=row['sha256'] or digest_file(new)!=row['sha256']:
            raise ValueError('FBX pair differs')
        key=str(old).replace('\\','/').casefold()
        if key in mapping or key not in audit_rows or not audit_rows[key]['references']:
            raise ValueError('candidate reference coverage differs')
        mapping[key]={'old':str(old),'retained':str(new),'sha256':row['sha256'],'bytes':row['bytes']}
        if source_type in ('work_fbx','work_prefab'):mapping[key].update(work_fbx=True,guid=row['guid'],meta_sha256=row['meta_sha256'])
        # Active metadata snapshots are revised separately below; only source
        # catalogs become derived catalogs beside their originals.
        catalog_paths.update(name for name in audit_rows[key]['documents']
                             if 'asset-import-revisions' not in Path(name).parts)
    if len(mapping)!=len(audit_rows):raise ValueError('audit scope differs')
    catalogs={};hits={}
    for name in sorted(catalog_paths,key=str.casefold):
        path=storage.confined(vault,Path(name));before=path.read_bytes();doc=json.loads(before);updated=copy.deepcopy(doc)
        previous=sum(hits.values());replace_source_paths(updated,path,vault,mapping,hits)
        if sum(hits.values())==previous:raise ValueError('catalog has no replaceable FBX')
        raw=encoded(updated);pin=storage.sha(raw);new=path.parent/('openrpg-prefab-'+pin+'.json')
        catalogs[str(path).casefold()]={'old':str(path),'old_sha256':storage.sha(before),
                                      'new':str(new),'new_sha256':pin,'raw':raw}
    if set(hits)!=set(mapping):raise ValueError('not all FBX references changed')
    unified_origin=None
    if source_type in ('witness_preview','images_preview','fbx_preview','metadata_preview','image_metadata_preview'):
        if len(catalogs)!=1:raise ValueError('expected one active preview catalog')
        record=next(iter(catalogs.values()))
        if not Path(record['old']).name.startswith('openrpg-preview-'):raise ValueError('expected preview catalog')
        origins=[]
        def collect(value):
            if isinstance(value,list):
                for child in value:collect(child)
            elif isinstance(value,dict):
                if str(value.get('source_catalog','')).casefold()==record['old'].casefold():
                    origin=value.get('source_catalog_preview_origin')
                    if not isinstance(origin,dict) or set(origin)!={'path','sha256'}:raise ValueError('preview origin missing')
                    origins.append(origin)
                for child in value.values():
                    if isinstance(child,(dict,list)):collect(child)
        for entry in json.loads(registry_raw)['packs'].values():
            path=storage.confined(vault,vault/entry['path']/'details.v1.json');raw=path.read_bytes()
            if storage.sha(raw)!=entry['files']['details.v1.json']:raise ValueError('snapshot changed')
            collect(json.loads(raw))
        if not origins or any(x!=origins[0] for x in origins):raise ValueError('ambiguous preview origins')
        unified_origin=origins[0];origin=storage.confined(vault,Path(unified_origin['path']))
        if origin.parent!=Path(record['old']).parent or digest_file(origin)!=unified_origin['sha256']:
            raise ValueError('preview origin changed')
        record['new']=str(origin.parent/('openrpg-preview-'+record['new_sha256']+'.json'))
    if source_type=='images_unified_preview':
        if len(catalogs)!=2:raise ValueError('expected base and preview catalog')
        base=[x for x in catalogs.values() if not Path(x['old']).name.startswith('openrpg-preview-')]
        preview=[x for x in catalogs.values() if Path(x['old']).name.startswith('openrpg-preview-')]
        if len(base)!=1 or len(preview)!=1:raise ValueError('invalid preview catalog pair')
        a=json.loads(Path(base[0]['old']).read_bytes());b=json.loads(Path(preview[0]['old']).read_bytes())
        if set(a)!=set(b) or any(a[k]!=b[k] for k in a if k!='assets'):
            raise ValueError('catalog metadata differs')
        aa={x['id']:x for x in a['assets']};bb={x['id']:x for x in b['assets']}
        if len(aa)!=len(a['assets']) or len(bb)!=len(b['assets']) or set(aa)!=set(bb):raise ValueError('catalog assets differ')
        for ident in aa:
            x,y=copy.deepcopy(aa[ident]),copy.deepcopy(bb[ident]);x.pop('preview',None);y.pop('preview',None)
            if x!=y:raise ValueError('catalog differs beyond preview')
        raw=preview[0]['raw'];pin=storage.sha(raw);target=Path(preview[0]['old']).parent/('openrpg-preview-'+pin+'.json')
        unified_origin={'path':base[0]['old'],'sha256':base[0]['old_sha256']}
        for record in catalogs.values():record.update(new=str(target),new_sha256=pin,raw=raw)
    packs={};changes=[];changed_ids=set();metadata_source_hits={}
    for pack,entry in sorted(json.loads(registry_raw)['packs'].items()):
        docs={}
        for key,name in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            path=storage.confined(vault,vault/entry['path']/name);raw=path.read_bytes()
            if storage.sha(raw)!=entry['files'][name]:raise ValueError('snapshot changed')
            docs[key]=json.loads(raw)
        for card in docs['details']['assets']:
            found=[];replace_catalog_paths(card,catalogs,found,vault,mapping,metadata_source_hits,
                                           ('source_images','source_fbx') if source_type=='mixed' else 'source_images' if source_type in ('images','images_preview','images_unified_preview','image_metadata_preview') else 'source_prefab' if source_type=='work_prefab' else 'source_fbx',unified_origin)
            if found:changed_ids.add(card['id']);changes.extend({'pack':pack,'catalog':x} for x in found)
        if any(x['pack']==pack for x in changes):packs[pack]=docs
    if not changes or {x['catalog'].casefold() for x in changes}!=set(catalogs):
        raise ValueError('catalog pointers not fully covered')
    if ((source_type in ('fbx','fbx_preview','direct_fbx','metadata_preview','work_fbx','work_prefab') and set(metadata_source_hits)!=set(mapping))
            or (source_type in ('images','images_preview','images_unified_preview','image_metadata_preview') and metadata_source_hits and set(metadata_source_hits)!=set(mapping))
            or (source_type=='mixed' and not {k for k,v in mapping.items() if Path(v['old']).suffix.casefold()=='.fbx'}.issubset(metadata_source_hits))
            or sum(hits.values())+sum(metadata_source_hits.values()) != sum(x['references'] for x in audit['archives'])):
        raise ValueError('active source reference counts not fully migrated: catalog_hits='+str(sum(hits.values()))+
                         ', metadata_hits='+str(sum(metadata_source_hits.values()))+
                         ', audited='+str(sum(x['references'] for x in audit['archives']))+
                         ', metadata_paths='+str(len(metadata_source_hits))+'/'+str(len(mapping)))
    if registry.read_bytes()!=registry_raw or support.read_bytes()!=support_raw or candidates_path.read_bytes()!=candidate_raw or audit_path.read_bytes()!=audit_raw:
        raise ValueError('inputs changed')
    if stage.exists():raise ValueError('stage already exists')
    stage.mkdir();catalog_records=[]
    for i,record in enumerate(catalogs.values()):
        record=dict(record);raw=record.pop('raw');record['stage_file']=f'catalog-{i:04}.json'
        (stage/record['stage_file']).write_bytes(raw);catalog_records.append(record)
    pack_records={}
    for pack,docs in packs.items():
        dest=stage/pack;dest.mkdir();files={}
        for key,name in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            raw=encoded(docs[key]);(dest/name).write_bytes(raw);files[name]=storage.sha(raw)
        files['revision']=storage.sha(encoded(docs));pack_records[pack]=files
    result={'schema':'openrpg.viking-image-relink-stage.v1' if source_type in ('images','images_preview','images_unified_preview','image_metadata_preview','witness_preview') else 'openrpg.viking-fbx-relink-stage.v1','state':'prepared_only',
            'catalog_target_kind':'preview' if unified_origin else 'prefab',
            'registry_sha256':storage.sha(registry_raw),'source_registry_sha256':storage.sha(support_raw),
            'candidates_sha256':storage.sha(candidate_raw),'audit_sha256':storage.sha(audit_raw),
            'paths':list(mapping.values()),'reference_counts':hits,'catalogs':catalog_records,
            'metadata_source_reference_counts':metadata_source_hits,
            'packs':pack_records,'changed':changes,'changed_ids':sorted(changed_ids),
            'limitations':'Not published; package manifests, external consumers and source retirement require separate qualification.'}
    if source_type in ('work_fbx','work_prefab'):result['work_fbx']=True
    (stage/'plan.json').write_bytes(encoded(result));return result


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','candidates','audit','stage'):p.add_argument('--'+name,type=Path,required=True)
    a=p.parse_args();root=Path('E:/OpenRPG_Forge/.build/asset-conversion').resolve(strict=True)
    if a.stage.resolve(strict=False).parent!=root:p.error('stage must be a direct work-root child')
    result=prepare(a.vault,a.candidates,a.audit,a.stage)
    print(json.dumps({'state':result['state'],'files':len(result['paths']),'catalogs':len(result['catalogs']),
                      'changed_pointers':len(result['changed']),'cards':len(result['changed_ids'])}))
