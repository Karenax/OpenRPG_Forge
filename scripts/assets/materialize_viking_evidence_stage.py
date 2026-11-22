"""Materialize a verified Viking evidence-relink stage without activation."""
import argparse
import json
import os
from pathlib import Path

import vault_storage as storage
from publish_model_preview_relinks import load_importer
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock


def run(vault,stage,importer,apply):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    raw=(stage/'plan.json').read_bytes();plan=json.loads(raw);proof=json.loads((stage/'evidence-stage-proof.json').read_bytes())
    if (plan.get('schema')!='openrpg.nested-preview-batch-stage.v1' or plan.get('state')!='prepared_only' or
        len(plan['candidate_paths'])!=19 or len(plan['catalogs'])!=1 or len(plan['packs'])!=1 or
        proof.get('state')!='passed' or proof.get('catalog_references')!=19 or proof.get('metadata_pointers')!=19 or
        proof.get('registry_sha256')!=plan['registry_sha256'] or proof.get('catalog_sha256')!=plan['catalogs'][0]['new_sha256']):
        raise ValueError('invalid stage proof')
    with importer.locked(vault),exclusive_storage_lock(vault):
        registry=vault/'metadata/asset-import-registry.v1.json';support=vault/'metadata/asset-source-support-registry.v1.json'
        if storage.sha(registry.read_bytes())!=plan['registry_sha256'] or storage.sha(support.read_bytes())!=plan['source_registry_sha256']:
            raise ValueError('registry changed')
        actions=[]
        for rec in plan['catalogs']:
            old=storage.confined(vault,Path(rec['old']));target=Path(rec['new']);body=(stage/rec['stage_file']).read_bytes()
            if target.parent!=old.parent or target.name!='openrpg-archive-'+rec['new_sha256']+'.json' or storage.sha(old.read_bytes())!=rec['old_sha256'] or storage.sha(body)!=rec['new_sha256']:
                raise ValueError('catalog changed')
            actions.append((target,body,rec['new_sha256']))
        for pack,pins in plan['packs'].items():
            importer.safe_id(pack)
            if not storage.valid_hex(pins['revision'],64):raise ValueError('invalid revision')
            for name in ('details.v1.json','profiles.v1.json'):
                body=(stage/pack/name).read_bytes()
                if storage.sha(body)!=pins[name]:raise ValueError('snapshot changed')
                actions.append((vault/'metadata/asset-import-revisions'/pack/pins['revision']/name,body,pins[name]))
        for target,body,pin in actions:
            if target.exists():
                if storage.sha(storage.confined(vault,target).read_bytes())!=pin:raise ValueError('target conflict')
            elif apply:
                parent=(ensure_vault_directory(vault,list(target.parent.relative_to(vault).parts)) if target.is_relative_to(vault/'metadata/asset-import-revisions') else storage.confined(vault,target.parent))
                with (parent/target.name).open('xb') as f:f.write(body);f.flush();os.fsync(f.fileno())
                if storage.sha(storage.confined(vault,target).read_bytes())!=pin:raise ValueError('materialized bytes differ')
        if (stage/'plan.json').read_bytes()!=raw or storage.sha(registry.read_bytes())!=plan['registry_sha256']:raise ValueError('inputs changed')
        return {'state':'materialized_not_published' if apply else 'dry_run_passed','files':len(actions),'plan_sha256':storage.sha(raw)}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True);p.add_argument('--stage',type=Path,required=True);p.add_argument('--importer-sha256',required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--dry-run',action='store_true');mode.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(run(a.vault,a.stage,load_importer(a.importer_sha256),a.apply)))
