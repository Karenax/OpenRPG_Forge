"""Publish the prepared Viking source-evidence relinks without deletion."""
import argparse
import contextlib
import copy
import hashlib
import json
from pathlib import Path
import uuid

import vault_storage as storage
from publish_model_preview_relinks import load_importer
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock


def run(vault,stage,importer,apply):
    vault,stage=vault.resolve(strict=True),stage.resolve(strict=True)
    raw=(stage/'plan.json').read_bytes();plan=json.loads(raw);pin=storage.sha(raw)
    proof=json.loads((stage/'evidence-stage-proof.json').read_bytes());reader=json.loads((stage/'importer-evidence-proof.json').read_bytes())
    if (plan.get('schema')!='openrpg.nested-preview-batch-stage.v1' or plan.get('state')!='prepared_only' or
        len(plan['catalogs'])!=1 or len(plan['packs'])!=1 or len(plan['candidate_paths'])!=19 or len(plan['changed_ids'])!=19 or
        proof.get('state')!='passed' or proof.get('catalog_references')!=19 or proof.get('metadata_pointers')!=19 or
        proof.get('registry_sha256')!=plan['registry_sha256'] or proof.get('catalog_sha256')!=plan['catalogs'][0]['new_sha256'] or
        reader.get('state')!='passed' or reader.get('plan_sha256')!=pin or reader.get('catalog_redirects')!=1 or
        reader.get('locked_images')!=19 or reader.get('evidence_images')!=19 or reader.get('importer_sha256')!=storage.sha(Path(importer.__file__).read_bytes())):
        raise ValueError('proof coverage differs')
    receipt=stage/'publication.json'
    if apply and receipt.exists():raise ValueError('publication receipt exists')
    with importer.locked(vault),exclusive_storage_lock(vault),contextlib.ExitStack() as stack:
        registry=storage.confined(vault,vault/'metadata/asset-import-registry.v1.json');support=storage.confined(vault,vault/'metadata/asset-source-support-registry.v1.json')
        before,support_before=registry.read_bytes(),support.read_bytes()
        if storage.sha(before)!=plan['registry_sha256'] or storage.sha(support_before)!=plan['source_registry_sha256']:raise ValueError('registry changed')
        for row in plan['candidate_paths']:
            for name in ('old','retained'):
                p=storage.confined(vault,vault/row[name]);f=stack.enter_context(storage.locked_source(p,share_delete=False))
                if hashlib.file_digest(f,'sha256').hexdigest()!=row['sha256']:raise ValueError('image changed')
        for rec in plan['catalogs']:
            old=storage.confined(vault,Path(rec['old']));target=storage.confined(vault,Path(rec['new']))
            if target.parent!=old.parent or target.name!='openrpg-archive-'+rec['new_sha256']+'.json' or storage.sha(old.read_bytes())!=rec['old_sha256'] or storage.sha(target.read_bytes())!=rec['new_sha256']:
                raise ValueError('catalog changed')
        current=json.loads(before);updated=copy.deepcopy(current);events=[]
        for pack,pins in plan['packs'].items():
            importer.safe_id(pack);target=storage.confined(vault,vault/'metadata/asset-import-revisions'/pack/pins['revision'])
            for name in ('details.v1.json','profiles.v1.json'):
                body=storage.confined(vault,target/name).read_bytes()
                if storage.sha(body)!=pins[name] or storage.sha((stage/pack/name).read_bytes())!=pins[name]:raise ValueError('snapshot changed')
            prev=current['packs'][pack];tx=uuid.uuid4().hex
            entry={'revision':pins['revision'],'path':target.relative_to(vault).as_posix(),'files':{n:pins[n] for n in ('details.v1.json','profiles.v1.json')},'transaction':tx}
            entry['history']=importer.retained_history(vault,prev,entry);updated['packs'][pack]=entry
            events.append({'schema_version':1,'operation':'apply','pack_id':pack,'previous':prev,'next':entry,'state':'prepared'})
        if registry.read_bytes()!=before or support.read_bytes()!=support_before or (stage/'plan.json').read_bytes()!=raw:raise ValueError('inputs changed')
        result={'state':'dry_run_passed','catalogs':1,'packs':len(events),'files_removed':0}
        if not apply:return result
        group=uuid.uuid4().hex;groupdir=ensure_vault_directory(vault,['metadata','asset-consolidation-history']);eventdir=ensure_vault_directory(vault,['metadata','asset-import-history'])
        groupfile=groupdir/(group+'.json');transaction={'schema':'openrpg.asset-consolidation-transaction.v1','state':'prepared',
            'previous_registry_sha256':plan['registry_sha256'],'events':events,'purpose':'viking-evidence-image-relinks','plan_sha256':pin}
        importer.atomic(groupfile,transaction)
        for event in events:importer.atomic(eventdir/(event['next']['transaction']+'.json'),event)
        if registry.read_bytes()!=before or support.read_bytes()!=support_before:raise ValueError('registries changed')
        importer.atomic(registry,updated)
        if json.loads(registry.read_bytes())!=updated:raise ValueError('registry readback failed')
        transaction['state']='committed';importer.atomic(groupfile,transaction)
        for event in events:event['state']='committed';importer.atomic(eventdir/(event['next']['transaction']+'.json'),event)
        result.update(state='published',group=group,plan_sha256=pin)
        with receipt.open('x',encoding='utf8') as f:json.dump(result,f,indent=2)
        return result


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--vault',type=Path,required=True);p.add_argument('--stage',type=Path,required=True);p.add_argument('--importer-sha256',required=True)
    m=p.add_mutually_exclusive_group(required=True);m.add_argument('--dry-run',action='store_true');m.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(run(a.vault,a.stage,load_importer(a.importer_sha256),a.apply)))
