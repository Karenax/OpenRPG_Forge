"""Prepare a single added model thumbnail without rewriting published snapshots.

The caller first prepares a normal importer stage for the immutable derived
catalog. This tool supports one-asset packs only, verifies the stage, preserves
the active metadata byte-for-byte in meaning except for the catalog pointer and
origin, and writes a *new* stage for the canonical publisher. Nothing is
published or removed by this command.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import re
import sys

SKILL_SCRIPTS=Path.home()/'.codex/skills/openrpg-import-assets/scripts'
sys.path.insert(0,str(SKILL_SCRIPTS))
import asset_import as api


def prepare(vault, stage, original, derived, asset_id, output, expected_original_sha256):
    vault=Path(vault).resolve(strict=True)
    stage,plan=api.check_stage(vault,Path(stage))
    original=api.read_under(vault,original)
    derived=api.read_under(vault,derived)
    output=api.under(vault,output)
    if output.exists():raise ValueError('Output stage already exists')
    before=api.file_hash(api.index_path(vault))
    if before!=plan['expected_registry_sha256']:raise ValueError('Registry changed')
    original_raw=original.read_bytes();derived_raw=derived.read_bytes()
    original_sha=hashlib.sha256(original_raw).hexdigest()
    derived_sha=hashlib.sha256(derived_raw).hexdigest()
    if (not isinstance(expected_original_sha256,str)
            or not re.fullmatch(r'[0-9a-f]{64}',expected_original_sha256)
            or original_sha!=expected_original_sha256):
        raise ValueError('Original catalog does not match independent expected SHA')
    if original.parent!=derived.parent or derived.name!='openrpg-preview-'+derived_sha+'.json':
        raise ValueError('Derived catalog path or SHA invalid')
    old=json.loads(original_raw);new=json.loads(derived_raw)
    if old.get('id')!=plan['pack_id'] or new.get('id')!=plan['pack_id']:
        raise ValueError('Catalog pack mismatch')
    old_assets=old.get('assets');new_assets=new.get('assets')
    if not isinstance(old_assets,list) or not isinstance(new_assets,list) or len(old_assets)!=len(new_assets):
        raise ValueError('Catalog asset set changed')
    old_by_id={a['id']:a for a in old_assets};new_by_id={a['id']:a for a in new_assets}
    if len(old_by_id)!=len(old_assets) or len(new_by_id)!=len(new_assets) or set(old_by_id)!=set(new_by_id):
        raise ValueError('Catalog identities changed')
    if [a['id'] for a in old_assets]!=[a['id'] for a in new_assets]:
        raise ValueError('Catalog asset order changed')
    if asset_id not in old_by_id:raise ValueError('Asset absent from catalog')
    for ident in old_by_id:
        a=old_by_id[ident];b=new_by_id[ident]
        if ident!=asset_id:
            if a!=b:raise ValueError('Unrelated catalog asset changed')
            continue
        if any(key in a for key in ('preview','preview_sha256','preview_vault')):
            raise ValueError('Asset already has a preview')
        if set(b)!=set(a)|{'preview','preview_sha256'} or {k:v for k,v in b.items() if k not in ('preview','preview_sha256')}!=a:
            raise ValueError('Unexpected catalog asset change')
    if {k:v for k,v in old.items() if k!='assets'}!={k:v for k,v in new.items() if k!='assets'}:
        raise ValueError('Catalog metadata changed')
    item=new_by_id[asset_id];pin=item['preview_sha256']
    if not isinstance(pin,str) or not re.fullmatch(r'[0-9a-f]{64}',pin):raise ValueError('Invalid preview pin')
    preview=api.contained(derived.parent,item['preview'])
    preview=api.read_under(vault,preview)
    api.verify_physical_png(preview,pin)
    entry,profiles,details=api.load_pack(vault,plan['pack_id'])
    staged=api.read(stage/'details.v1.json')
    if len(details['assets'])!=1 or len(staged['assets'])!=1:
        raise ValueError('Added-preview transition supports single-asset packs only')
    if staged['pack_id']!=details['pack_id'] or {a['id'] for a in staged['assets']}!={a['id'] for a in details['assets']}:
        raise ValueError('Stage identities differ from active snapshot')
    matches=[card for card in details['assets'] if card['id']==asset_id]
    if len(matches)!=1:raise ValueError('Active asset missing or duplicated')
    card=matches[0]
    if (api.read_under(vault,card['source_catalog'])!=original
            or card.get('source_catalog_preview_origin') is not None
            or card.get('source_catalog_added_preview_guard') is not None):
        raise ValueError('Active catalog requires explicit migration')
    staged_card=next(x for x in staged['assets'] if x['id']==asset_id)
    if (card['model_sha256']!=item['sha256'] or staged_card['model_sha256']!=item['sha256']
            or api.read_under(vault,staged_card['source_catalog'])!=derived
            or api.read_under(vault,staged_card['model_path'])!=api.read_under(vault,card['model_path'])
            or api.contained(derived.parent,item['model'])!=api.read_under(vault,card['model_path'])):
        raise ValueError('Model or prepared catalog differs')
    if api.file_hash(api.index_path(vault))!=before:raise ValueError('Registry changed during preparation')
    result=copy.deepcopy(details)
    target=next(x for x in result['assets'] if x['id']==asset_id)
    target['source_catalog']=str(derived)
    target['source_catalog_preview_origin']={'path':str(original),'sha256':original_sha}
    target['source_catalog_added_preview_guard']='openrpg.added-preview.v1'
    new_plan=copy.deepcopy(plan)
    new_plan['inputs'][str(original)]=original_sha
    new_plan['inputs'][str(derived)]=derived_sha
    new_plan['inputs'][str(preview)]=pin
    new_plan['physical_png_inputs']={str(preview):pin}
    for name,pin_value in entry['files'].items():
        new_plan['inputs'][str(api.read_under(vault,vault/entry['path']/name))]=pin_value
    new_plan['revision']=api.content_hash({'profiles':profiles,'details':result})
    new_plan['missing_by_asset']={d['id']:d['missing'] for d in result['assets'] if d['missing']}
    output.mkdir(parents=True,exist_ok=False)
    api.atomic(output/'profiles.v1.json',profiles)
    api.atomic(output/'details.v1.json',result)
    new_plan['files']={name:api.digest(output/name) for name in ('profiles.v1.json','details.v1.json')}
    api.atomic(output/'plan.json',new_plan)
    api.check_stage(vault,output)
    return {'stage':str(output),'pack_id':plan['pack_id'],'asset_id':asset_id,
            'revision':new_plan['revision'],'preview_sha256':pin,'old_catalog_sha256':original_sha,
            'derived_catalog_sha256':derived_sha,'publication':'not applied'}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','original','derived','asset-id','output','expected-original-sha256'):
        parser.add_argument('--'+name,required=True)
    args=parser.parse_args()
    result=prepare(args.vault,args.stage,args.original,args.derived,args.asset_id,args.output,args.expected_original_sha256)
    print(json.dumps(result,ensure_ascii=False))


if __name__=='__main__':main()
