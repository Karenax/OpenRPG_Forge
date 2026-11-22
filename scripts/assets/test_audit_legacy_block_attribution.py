import collections
import json
import tempfile
import unittest
from pathlib import Path
import vault_storage as storage
from audit_legacy_block_attribution import ACTIVE,HISTORICAL,OTHER,SNAPSHOT,add_descriptor,index_mask,summarize,attribute_candidate_views


class AttributionTests(unittest.TestCase):
    def test_published_candidate_recipes_count_as_historical(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve()
            home = vault/'metadata/candidate-variant-views'
            home.mkdir(parents=True)
            block={'pack':'a'*32,'offset':0,'stored_bytes':3,'bytes':3,'sha256':'b'*64,'codec':'raw'}
            descriptor={'schema':1,'vault_id':'c'*32,'bytes':3,'sha256':'d'*64,'segments':[block]}
            recipe={'schema':'openrpg.legacy-vault-descriptor.v1','logical_sha256':'d'*64,'logical_bytes':3,'descriptor':descriptor}
            view={'schema':'openrpg.candidate-single-version-view.v1','recipe_validation':{'state':'passed'},
                  'entries':[{'historical_aliases':[{'metadata':{'model_sha256':'d'*64},'legacy_recipe':recipe}]}]}
            raw=json.dumps(view).encode(); pin=storage.sha(raw)
            (home/(pin+'.json')).write_bytes(raw)
            pointer=vault/'metadata/candidate-variant-views.v1.json'
            pointer.write_text(json.dumps({'schema':'openrpg.candidate-variant-views.v1',
                'views':[{'sha256':pin,'path':'metadata/candidate-variant-views/'+pin+'.json'}]}), encoding='utf8')
            blocks={}; counts=collections.Counter()
            attribute_candidate_views(vault,blocks,counts)
            self.assertEqual(counts['candidate_historical_recipes'],1)
            self.assertEqual(summarize(blocks)[str(HISTORICAL)]['stored_bytes'],3)
            (home/(pin+'.json')).write_text('{}',encoding='utf8')
            with self.assertRaisesRegex(ValueError,'SHA changed'):
                attribute_candidate_views(vault,{},collections.Counter())

    def test_current_model_also_in_snapshot_remains_active(self):
        self.assertEqual(index_mask('model',{'model'},set(),{'model'}),ACTIVE|SNAPSHOT)
        self.assertEqual(index_mask('historical',set(),{'historical'},set()),0)
        self.assertEqual(index_mask('other',set(),set(),set()),OTHER)

    def test_shared_and_exclusive_blocks_are_counted_once(self):
        block={'pack':'a'*32,'offset':0,'stored_bytes':3,'bytes':3,'sha256':'b'*64,'codec':'raw'}
        doc={'schema':1,'vault_id':'c'*32,'bytes':3,'sha256':'d'*64,'segments':[block]}
        blocks={};add_descriptor(blocks,doc,ACTIVE);add_descriptor(blocks,doc,HISTORICAL)
        self.assertEqual(summarize(blocks)['3']['stored_bytes'],3)
        add_descriptor(blocks,doc,OTHER)
        self.assertEqual(summarize(blocks)['7']['blocks'],1)
        add_descriptor(blocks,doc,SNAPSHOT)
        self.assertEqual(summarize(blocks)['15']['stored_bytes'],3)

    def test_conflicting_offsets_are_rejected(self):
        block={'pack':'a'*32,'offset':0,'stored_bytes':3,'bytes':3,'sha256':'b'*64,'codec':'raw'}
        doc={'schema':1,'vault_id':'c'*32,'bytes':3,'sha256':'d'*64,'segments':[block]}
        blocks={};add_descriptor(blocks,doc,ACTIVE)
        altered={**doc,'segments':[{**block,'sha256':'e'*64}]}
        with self.assertRaisesRegex(ValueError,'conflicting'):add_descriptor(blocks,altered,HISTORICAL)


if __name__=='__main__':unittest.main()
