"""Behavioral tests for adding, reimporting and rolling back one thumbnail."""
import copy
import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0,str(Path.home()/'.codex/skills/openrpg-import-assets/scripts'))
import asset_import as api
from test_asset_import import glb
import stage_added_model_preview as transition


ROOT=Path(r'D:\temp\OpenRPG-conversion')
PNG=b'\x89PNG\r\n\x1a\nsynthetic-fixture'


class AddedPreviewTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory(dir=ROOT)
        self.v=Path(self.tmp.name).resolve()
        self.model=self.v/'model.glb';glb(self.model)
        self.old=self.v/'catalog.json'
        self.annotations=self.v/'annotations.json'
        self.doc={'id':'test.pack','license':'LicenseRef-Test','assets':[
            {'id':'test.object','name':'Object','model':'model.glb','sha256':api.digest(self.model)}]}
        api.atomic(self.old,self.doc)
        api.atomic(self.annotations,{'schema_version':1,'pack_id':'test.pack','assets':{'test.object':{
            'names':{'fr':'Objet test','en':'Test object'},
            'descriptions':{'fr':'Un objet de test pour la scène.','en':'A synthetic object used for testing.'},
            'taxonomy':{'family':'props','type':'object','subtype':'object'},'tags':['object']}}})
        api.atomic(self.v/'validation.khronos.json',{'reports':[{'asset_id':'test.object',
            'sha256':api.digest(self.model),'report':{'issues':{'numErrors':0}}}]})
        api.prepare(self.v,self.old,self.annotations,self.v/'initial')
        api.apply(self.v,self.v/'initial')
        self.before=api.load_pack(self.v,'test.pack')
        self.png=self.v/'preview.png';self.png.write_bytes(PNG)
        doc=copy.deepcopy(self.doc);doc['assets'][0].update(preview='preview.png',preview_sha256=api.digest(self.png))
        self.derived=self.write_derived(doc)

    def tearDown(self):self.tmp.cleanup()

    def write_derived(self,doc):
        raw=api.encoded(doc);path=self.v/('openrpg-preview-'+hashlib.sha256(raw).hexdigest()+'.json')
        path.write_bytes(raw);return path

    def add_preview(self):
        api.prepare(self.v,self.derived,self.annotations,self.v/'candidate')
        transition.prepare(self.v,self.v/'candidate',self.old,self.derived,'test.object',self.v/'guarded',api.digest(self.old))
        return api.apply(self.v,self.v/'guarded')

    def current(self):return api.load_pack(self.v,'test.pack')

    def test_reimports_and_rollback_preserve_the_guarded_revision(self):
        result=self.add_preview();entry,profiles,details=self.current();card=details['assets'][0]
        old_card=self.before[2]['assets'][0]
        self.assertEqual({k:v for k,v in card.items() if k not in ('source_catalog','source_catalog_preview_origin','source_catalog_added_preview_guard')},
                         {k:v for k,v in old_card.items() if k!='source_catalog'})
        self.assertEqual(profiles,self.before[1])
        self.assertEqual(card['source_catalog_added_preview_guard'],'openrpg.added-preview.v1')
        for i,path in enumerate((self.old,self.old,self.derived)):
            stage=self.v/f'reimport{i}';api.prepare(self.v,path,self.annotations,stage)
            self.assertEqual(api.apply(self.v,stage)['status'],'unchanged')
            self.assertEqual(self.current()[2]['assets'][0]['source_catalog_preview_origin'],card['source_catalog_preview_origin'])
        self.assertEqual(api.verify(self.v,'test.pack')['full_import'],False)
        api.rollback(self.v,'test.pack',result['revision'])
        self.assertNotIn('source_catalog_added_preview_guard',self.current()[2]['assets'][0])
        old_revision=self.current()[0]['revision']
        api.rollback(self.v,'test.pack',old_revision)
        self.assertEqual(self.current()[0]['revision'],result['revision'])
        api.prepare(self.v,self.old,self.annotations,self.v/'after-rollback')
        self.assertEqual(api.apply(self.v,self.v/'after-rollback')['status'],'unchanged')

    def test_preview_changed_after_stage_is_refused_before_publish(self):
        api.prepare(self.v,self.derived,self.annotations,self.v/'candidate')
        transition.prepare(self.v,self.v/'candidate',self.old,self.derived,'test.object',self.v/'guarded',api.digest(self.old))
        self.png.write_bytes(PNG+b'changed')
        with self.assertRaisesRegex(ValueError,'Physical PNG'):
            api.apply(self.v,self.v/'guarded')
        self.assertEqual(self.current()[0]['revision'],self.before[0]['revision'])

    def test_initial_transition_refuses_untrusted_original_pin(self):
        api.prepare(self.v,self.derived,self.annotations,self.v/'candidate')
        with self.assertRaisesRegex(ValueError,'independent expected SHA'):
            transition.prepare(self.v,self.v/'candidate',self.old,self.derived,'test.object',self.v/'guarded','0'*64)
        self.assertFalse((self.v/'guarded').exists())

    def test_initial_transition_refuses_compacted_preview(self):
        self.png.write_bytes(b'ORPVLT1\nnot-a-physical-png')
        api.prepare(self.v,self.derived,self.annotations,self.v/'candidate')
        with self.assertRaisesRegex(ValueError,'Physical PNG'):
            transition.prepare(self.v,self.v/'candidate',self.old,self.derived,'test.object',self.v/'guarded',api.digest(self.old))

    def test_initial_transition_refuses_oversized_png(self):
        self.png.write_bytes(PNG+b'x'*(512*1024))
        doc=api.read(self.derived);doc['assets'][0]['preview_sha256']=api.digest(self.png)
        derived=self.write_derived(doc);api.prepare(self.v,derived,self.annotations,self.v/'candidate')
        with self.assertRaisesRegex(ValueError,'Physical PNG'):
            transition.prepare(self.v,self.v/'candidate',self.old,derived,'test.object',self.v/'guarded',api.digest(self.old))

    def test_physical_png_checked_even_when_logical_hash_matches(self):
        api.prepare(self.v,self.derived,self.annotations,self.v/'candidate')
        transition.prepare(self.v,self.v/'candidate',self.old,self.derived,'test.object',self.v/'guarded',api.digest(self.old))
        pin=api.digest(self.png);self.png.write_bytes(b'ORPVLT1\nsynthetic-envelope')
        original_hash=api.file_hash
        def logical_hash(path):
            return pin if Path(path)==self.png else original_hash(path)
        with patch.object(api,'file_hash',side_effect=logical_hash):
            with self.assertRaisesRegex(ValueError,'Physical PNG'):
                api.apply(self.v,self.v/'guarded')

    def test_removed_physical_png_list_is_rejected(self):
        api.prepare(self.v,self.derived,self.annotations,self.v/'candidate')
        transition.prepare(self.v,self.v/'candidate',self.old,self.derived,'test.object',self.v/'guarded',api.digest(self.old))
        plan_path=self.v/'guarded/plan.json';plan=api.read(plan_path);del plan['physical_png_inputs'];api.atomic(plan_path,plan)
        with self.assertRaisesRegex(ValueError,'physical PNG inputs missing'):
            api.apply(self.v,self.v/'guarded')

    def test_removed_list_and_logically_matching_envelope_are_rejected(self):
        api.prepare(self.v,self.derived,self.annotations,self.v/'candidate')
        transition.prepare(self.v,self.v/'candidate',self.old,self.derived,'test.object',self.v/'guarded',api.digest(self.old))
        plan_path=self.v/'guarded/plan.json';plan=api.read(plan_path);del plan['physical_png_inputs'];api.atomic(plan_path,plan)
        pin=api.digest(self.png);self.png.write_bytes(b'ORPVLT1\nsynthetic-envelope')
        original_hash=api.file_hash
        def logical_hash(path):return pin if Path(path)==self.png else original_hash(path)
        with patch.object(api,'file_hash',side_effect=logical_hash):
            with self.assertRaisesRegex(ValueError,'Physical PNG'):
                api.apply(self.v,self.v/'guarded')

    def test_reimport_rejects_compacted_preview_even_if_logical_pin_matches(self):
        self.add_preview();self.png.write_bytes(b'ORPVLT1\nsynthetic-envelope')
        with self.assertRaisesRegex(ValueError,'Physical PNG'):
            api.prepare(self.v,self.old,self.annotations,self.v/'changed')

    def test_changed_or_missing_preview_refuses_reimport(self):
        self.add_preview()
        self.png.write_bytes(PNG+b'changed')
        with self.assertRaisesRegex(ValueError,'Physical PNG'):
            api.prepare(self.v,self.old,self.annotations,self.v/'changed')
        self.png.unlink()
        with self.assertRaisesRegex(ValueError,'Physical PNG'):
            api.prepare(self.v,self.old,self.annotations,self.v/'missing')

    def test_changed_original_catalog_refuses_reimport(self):
        self.add_preview();self.old.write_bytes(self.old.read_bytes()+b' ')
        with self.assertRaisesRegex(ValueError,'Original preview catalog changed|lineage changed'):
            api.prepare(self.v,self.old,self.annotations,self.v/'changed')

    def test_changed_derived_catalog_refuses_reimport(self):
        self.add_preview();self.derived.write_bytes(self.derived.read_bytes()+b' ')
        with self.assertRaisesRegex(ValueError,'Derived preview catalog changed|lineage changed'):
            api.prepare(self.v,self.old,self.annotations,self.v/'changed')

    def test_changed_model_refuses_reimport(self):
        self.add_preview();glb(self.model,lambda doc:doc['nodes'][0].update(translation=[1,0,0]))
        with self.assertRaisesRegex(ValueError,'Model hash mismatch'):
            api.prepare(self.v,self.old,self.annotations,self.v/'changed')

    def test_new_identity_cannot_silently_discard_guarded_asset(self):
        self.add_preview();doc=copy.deepcopy(self.doc);doc['assets'][0]['id']='test.other'
        altered=self.v/'other.json';api.atomic(altered,doc)
        ann=api.read(self.annotations);ann['assets']['test.other']=ann['assets'].pop('test.object')
        other_ann=self.v/'other-annotations.json';api.atomic(other_ann,ann)
        with self.assertRaisesRegex(ValueError,'discard added-preview'):
            api.prepare(self.v,altered,other_ann,self.v/'changed')

    def test_merge_retains_guarded_preview_inputs_without_remeasuring_model(self):
        self.add_preview()
        other=self.v/'other.glb';glb(other,lambda doc:doc['nodes'][0].update(translation=[1,0,0]))
        doc={'id':'test.pack','license':'LicenseRef-Test','validation':'other-validation.json','assets':[
            {'id':'test.other','name':'Other','model':'other.glb','sha256':api.digest(other)}]}
        other_catalog=self.v/'other.json';api.atomic(other_catalog,doc)
        ann=api.read(self.annotations);ann['assets']['test.other']=ann['assets'].pop('test.object')
        other_ann=self.v/'other-annotations.json';api.atomic(other_ann,ann)
        api.atomic(self.v/'other-validation.json',{'reports':[{'asset_id':'test.other','sha256':api.digest(other),
            'report':{'issues':{'numErrors':0}}}]})
        result=api.prepare(self.v,other_catalog,other_ann,self.v/'merged',merge_existing=True)
        self.assertEqual(result['profiles'],2)
        plan=api.read(self.v/'merged/plan.json')
        self.assertEqual(plan['physical_png_inputs'],{str(self.png):api.digest(self.png)})
        self.assertEqual(plan['merge']['retained_models_rehashed'],False)
        api.apply(self.v,self.v/'merged')
        cards={c['id']:c for c in self.current()[2]['assets']}
        self.assertEqual(cards['test.object']['source_catalog_added_preview_guard'],'openrpg.added-preview.v1')
        self.assertIn('test.other',cards)
        api.prepare(self.v,self.old,self.annotations,self.v/'candidate-after-merge')
        with self.assertRaisesRegex(ValueError,'single-asset packs only'):
            transition.prepare(self.v,self.v/'candidate-after-merge',self.old,self.derived,
                               'test.object',self.v/'multi-refused',api.digest(self.old))

    def test_apply_refuses_unguarded_stage_from_older_producer(self):
        self.add_preview();api.prepare(self.v,self.old,self.annotations,self.v/'old-producer')
        stage=self.v/'old-producer';details=api.read(stage/'details.v1.json');card=details['assets'][0]
        card.pop('source_catalog_added_preview_guard');card.pop('source_catalog_preview_origin');card['source_catalog']=str(self.old)
        api.atomic(stage/'details.v1.json',details);profiles=api.read(stage/'profiles.v1.json')
        plan=api.read(stage/'plan.json');plan.pop('physical_png_inputs');plan['files']['details.v1.json']=api.digest(stage/'details.v1.json')
        plan['revision']=api.content_hash({'profiles':profiles,'details':details});api.atomic(stage/'plan.json',plan)
        with self.assertRaisesRegex(ValueError,'discard added-preview lineage'):
            api.apply(self.v,stage)

    def test_initial_transition_refuses_unrelated_catalog_change(self):
        doc=api.read(self.derived);doc['license']='LicenseRef-Changed';derived=self.write_derived(doc)
        api.prepare(self.v,derived,self.annotations,self.v/'candidate')
        with self.assertRaisesRegex(ValueError,'Catalog metadata changed'):
            transition.prepare(self.v,self.v/'candidate',self.old,derived,'test.object',self.v/'guarded',api.digest(self.old))
        self.assertFalse((self.v/'guarded').exists())

    def test_initial_transition_refuses_preview_path_escape(self):
        doc=api.read(self.derived);doc['assets'][0]['preview']='../outside.png';derived=self.write_derived(doc)
        api.prepare(self.v,derived,self.annotations,self.v/'candidate')
        with self.assertRaisesRegex(ValueError,'Unsafe relative path'):
            transition.prepare(self.v,self.v/'candidate',self.old,derived,'test.object',self.v/'guarded',api.digest(self.old))

    def test_legacy_unguarded_lineage_is_not_interpreted(self):
        entry,_,details=self.current();path=self.v/entry['path']/'details.v1.json'
        details['assets'][0]['source_catalog_preview_origin']={'path':str(self.old),'sha256':api.digest(self.old)}
        details['assets'][0]['source_catalog']=str(self.old)
        api.atomic(path,details);registry=api.registry(self.v)
        registry['packs']['test.pack']['files']['details.v1.json']=api.digest(path);api.atomic(api.index_path(self.v),registry)
        self.assertEqual(api.active_added_preview_lineage(self.v,'test.pack',api.file_hash(api.index_path(self.v))),{})

    def test_unguarded_pack_can_prepare_despite_existing_profile_corruption(self):
        entry,_,_=self.current();(self.v/entry['path']/'profiles.v1.json').write_text('{}',encoding='utf-8')
        self.assertEqual(api.active_added_preview_lineage(self.v,'test.pack',api.file_hash(api.index_path(self.v))),{})
        result=api.prepare(self.v,self.old,self.annotations,self.v/'legacy-prepare')
        self.assertEqual(result['profiles'],1)


if __name__=='__main__':unittest.main(verbosity=2)
