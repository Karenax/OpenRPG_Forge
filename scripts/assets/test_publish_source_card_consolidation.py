import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import vault_storage as storage
import publish_source_card_consolidation as publisher
from publish_source_support_relinks import IMPORTER, importer_module


class PublishAliasTests(unittest.TestCase):
    def test_delta_validation_checks_new_and_moved_aliases_only(self):
        calls=[]
        def ids(catalog, _):
            return {a['retired_id'] for c in catalog['assets'] for a in c.get('consolidated_sources',[])}
        def validate(card, vault, packs, model_ids, caches):
            calls.append(('entry',card['id']))
            if card.get('corrupt'):
                raise ValueError('corrupt source')
            caches[card['id']]=True
        def variation(old, owner, vault):
            calls.append(('variation',old['id'],owner['id']))
        importer=SimpleNamespace(MAX_ASSETS=100,source_alias_ids=ids,validate_entry=validate,
                                 validate_prefab_root_name_variant=variation)
        existing={'retired_id':'existing','original_detail':{'id':'existing'}}
        moved={'retired_id':'historical','original_detail':{'id':'historical'}}
        old={'id':'old','consolidated_sources':[moved]}
        keep={'id':'keep','consolidated_sources':[existing]}
        other={'id':'other','name':'preserved'}
        prior={'schema_version':1,'assets':[keep,old,other]}
        changed_moved={**moved,'source_variation':{'kind':'prefab_root_name_only'}}
        new_alias={'retired_id':'old','original_detail':{'id':'old'},
                   'source_variation':{'kind':'prefab_root_name_only'}}
        future={'schema_version':1,'assets':[{'id':'keep','consolidated_sources':[existing,new_alias,changed_moved]},other]}
        pairs=[{'hdrp_id':'old','urp_id':'keep'}]
        result=publisher.validate_changed_source_entries(importer,prior,future,Path('.'),set(),pairs)
        self.assertEqual(result['aliases_validated'],2)
        self.assertEqual(set(calls),{('entry','keep'),('entry','old'),('entry','historical'),
                                    ('variation','old','keep'),('variation','historical','keep')})
        broken=json.loads(json.dumps(future));broken['assets'][1]['name']='changed'
        with self.assertRaisesRegex(ValueError,'unrelated source card'):
            publisher.validate_changed_source_entries(importer,prior,broken,Path('.'),set(),pairs)
        broken=json.loads(json.dumps(future));broken['assets'][0]['consolidated_sources'].pop()
        with self.assertRaisesRegex(ValueError,'alias set'):
            publisher.validate_changed_source_entries(importer,prior,broken,Path('.'),set(),pairs)
        broken=json.loads(json.dumps(future));broken['assets'][0]['consolidated_sources'][1]['original_detail']['corrupt']=True
        with self.assertRaisesRegex(ValueError,'retired source detail'):
            publisher.validate_changed_source_entries(importer,prior,broken,Path('.'),set(),pairs)

    def test_inherited_guid_marker_requires_explicit_mode(self):
        importer=SimpleNamespace(source_alias_ids=lambda catalog, _: {
            x['retired_id'] for c in catalog['assets'] for x in c.get('consolidated_sources',[])})
        prior={'assets':[{'consolidated_sources':[{'retired_id':'old','original_detail':{'id':'old'}}]}]}
        future={'assets':[{'consolidated_sources':[
            {'retired_id':'old','original_detail':{'id':'old'},'source_variation':{'kind':'shared_source_distinct_guid'}},
            {'retired_id':'new','original_detail':{'id':'new'}}]}]}
        pairs=[{'hdrp_id':'new'}]
        with self.assertRaisesRegex(ValueError,'existing source alias changed'):
            publisher.verify_alias_transition(importer,prior,future,set(),pairs)
        self.assertEqual(publisher.verify_alias_transition(importer,prior,future,set(),pairs,allow_guid_reparent=True),1)
        future['assets'][0]['consolidated_sources'][0]['original_detail']['id']='tampered'
        with self.assertRaisesRegex(ValueError,'existing source alias changed'):
            publisher.verify_alias_transition(importer,prior,future,set(),pairs,allow_guid_reparent=True)

    def test_inherited_prefab_name_marker_requires_explicit_mode(self):
        importer=SimpleNamespace(source_alias_ids=lambda catalog, _: {
            x['retired_id'] for c in catalog['assets'] for x in c.get('consolidated_sources',[])})
        prior={'assets':[{'consolidated_sources':[{'retired_id':'old','original_detail':{'id':'old'}}]}]}
        future={'assets':[{'consolidated_sources':[
            {'retired_id':'old','original_detail':{'id':'old'},'source_variation':{'kind':'prefab_root_name_only'}},
            {'retired_id':'new','original_detail':{'id':'new'}}]}]}
        pairs=[{'hdrp_id':'new'}]
        with self.assertRaisesRegex(ValueError,'existing source alias changed'):
            publisher.verify_alias_transition(importer,prior,future,set(),pairs)
        self.assertEqual(publisher.verify_alias_transition(importer,prior,future,set(),pairs,allow_name_reparent=True),1)
        future['assets'][0]['consolidated_sources'][0]['original_detail']['id']='tampered'
        with self.assertRaisesRegex(ValueError,'existing source alias changed'):
            publisher.verify_alias_transition(importer,prior,future,set(),pairs,allow_name_reparent=True)

    def test_reparented_preview_flag_requires_explicit_mode(self):
        importer=importer_module(storage.sha(IMPORTER.read_bytes()))
        old={'id':'p.old','availability':'source_support','source_sha256':'a','source_meta_sha256':'b'}
        new={'id':'p.new','availability':'source_support','source_sha256':'a','source_meta_sha256':'b'}
        prior={'assets':[{'id':'p.keep','source_sha256':'a','source_meta_sha256':'b',
                          'consolidated_sources':[{'retired_id':'p.old','original_detail':old}]}]}
        future={'assets':[{'id':'p.keep','source_sha256':'a','source_meta_sha256':'b',
                           'consolidated_sources':[{'retired_id':'p.old','original_detail':old,'preserve_distinct_preview':True},
                                                   {'retired_id':'p.new','original_detail':new}]}]}
        with self.assertRaisesRegex(ValueError,'existing source alias changed'):
            publisher.verify_alias_transition(importer,prior,future,set(),[{'hdrp_id':'p.new'}])
        self.assertEqual(publisher.verify_alias_transition(importer,prior,future,set(),[{'hdrp_id':'p.new'}],True),1)

    def test_prior_aliases_are_preserved_while_new_aliases_are_added(self):
        importer=importer_module(storage.sha(IMPORTER.read_bytes()))
        def card(keep,old):
            source={'id':old,'availability':'source_support','source_sha256':'a','source_meta_sha256':'b'}
            return {'id':keep,'source_sha256':'a','source_meta_sha256':'b',
                    'consolidated_sources':[{'retired_id':old,'original_detail':source}]}
        prior={'assets':[card('p.keep1','p.old1')]}
        future={'assets':[card('p.keep1','p.old1'),card('p.keep2','p.old2')]}
        self.assertEqual(publisher.verify_alias_transition(importer,prior,future,set(),[{'hdrp_id':'p.old2'}]),1)
        future['assets'][0]['consolidated_sources'][0]['original_detail']['name']='changed'
        with self.assertRaisesRegex(ValueError,'existing source alias changed'):
            publisher.verify_alias_transition(importer,prior,future,set(),[{'hdrp_id':'p.old2'}])

    def test_publication_requires_exact_reader_and_preserves_prior_revision(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            vault, stage = root/'vault', root/'stage'
            (vault/'metadata').mkdir(parents=True)
            stage.mkdir()
            old_catalog = {'schema_version':1, 'assets':[]}
            old_raw = json.dumps(old_catalog).encode()
            (vault/'metadata/catalog.json').write_bytes(old_raw)
            pointer = {'schema_version':1, 'path':'metadata/catalog.json',
                       'revision':storage.sha(old_raw), 'sha256':storage.sha(old_raw)}
            pointer_raw = json.dumps(pointer).encode()
            (vault/'metadata/asset-source-support-registry.v1.json').write_bytes(pointer_raw)
            models_raw = json.dumps({'packs':{}}).encode()
            (vault/'metadata/asset-import-registry.v1.json').write_bytes(models_raw)
            old = {'id':'p.old','availability':'source_support','source_sha256':'a','source_meta_sha256':'b'}
            kept = {'id':'p.keep','availability':'source_support','source_sha256':'a','source_meta_sha256':'b',
                    'consolidated_sources':[{'retired_id':'p.old','original_detail':old}]}
            staged = json.dumps({'schema_version':1,'assets':[kept]}).encode()
            (stage/'source-support.v1.json').write_bytes(staged)
            plan = {'source_registry_sha256':storage.sha(pointer_raw),'asset_registry_sha256':storage.sha(models_raw),
                    'new_catalog_sha256':storage.sha(staged),'pairs':[{'hdrp_id':'p.old'}]}
            (stage/'plan.json').write_text(json.dumps(plan), encoding='utf8')
            studio, test = root/'studio.exe', root/'test.exe'
            studio.write_bytes(b'studio')
            test.write_bytes(b'test')
            proof = {'state':'passed','stage_plan_sha256':storage.sha((stage/'plan.json').read_bytes()),
                     'stage_catalog_sha256':storage.sha(staged),'pairs':1,'studio_binary_sha256':storage.sha(b'studio'),
                     'native_test_sha256':storage.sha(b'test')}
            proof_path = root/'proof.json'
            proof_path.write_text(json.dumps(proof), encoding='utf8')
            source_sha = storage.sha(IMPORTER.read_bytes())
            model_sha = storage.sha(publisher.MODEL_IMPORTER.read_bytes())
            importer = importer_module(source_sha)
            with patch.object(publisher, 'prepare', return_value=(staged,plan)):
                studio.write_bytes(b'wrong')
                with self.assertRaisesRegex(ValueError, 'install qualified'):
                    publisher.publish(vault,stage,proof_path,studio,test,importer,source_sha,model_sha)
                self.assertEqual((vault/'metadata/asset-source-support-registry.v1.json').read_bytes(),pointer_raw)
                studio.write_bytes(b'studio')
                result = publisher.publish(vault,stage,proof_path,studio,test,importer,source_sha,model_sha)
            self.assertEqual(result['state'], 'committed')
            self.assertEqual(result['prior_pointer'], pointer)
            self.assertEqual((vault/'metadata/catalog.json').read_bytes(), old_raw)


if __name__ == '__main__':
    unittest.main()
