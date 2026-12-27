"""Canonical importer pipeline LOD binding on a disposable synthetic Vault."""
import copy
import json
import os
from pathlib import Path
import unittest
import zlib
from unittest import mock
import coexistence_preflight as check
import prepare_consolidated_owner_model_migration as migration
from test_prepare_consolidated_owner_model_migration import SyntheticWorkspace, write_orpvlt1_model

class PipelineLodImportTests(unittest.TestCase):
    def setUp(self):
        self.f=SyntheticWorkspace();self.addCleanup(self.f.close)
        old_pack=self.f.pack_id;new_pack='hivemind.modular-haunted-village.variant-47d3871747c9fcfb'
        self.f.pack_id=new_pack;self.f.owner_id=self.f.owner_id.replace(old_pack,new_pack)
        self.f.card['id']=self.f.owner_id;self.f.profile['external_id']=self.f.owner_id
        self.f.details['pack_id']=new_pack
        self.f.registry['packs'][new_pack]=self.f.registry['packs'].pop(old_pack)
        old_event=self.f.vault/'metadata/asset-import-history'/('0'*32+'.json')
        event=json.loads(old_event.read_text(encoding='utf-8'));event['pack_id']=new_pack
        old_event.write_bytes(migration.encoded(event))
        self.vault=self.f.vault.resolve()
        self.api=check.importer_module(Path.home()/'.codex/skills/openrpg-import-assets/scripts')
        self.owner0=self.f.card
        src=self.owner0['consolidated_sources'][0]['original_detail']
        self.owner0['consolidated_sources'][0]['preserve_distinct_preview']=True
        preserved=self.vault/'originals/synthetic';preserved.mkdir(parents=True,exist_ok=True)
        source_file=preserved/'source.prefab';source_meta=preserved/'source.prefab.meta';archive=preserved/'source.unitypackage'
        source_file.write_bytes(Path(self.f.dependency_rows[0]['files']['asset']['path']).read_bytes())
        source_meta.write_bytes(Path(self.f.dependency_rows[0]['files']['asset.meta']['path']).read_bytes())
        archive.write_bytes(b'synthetic archive')
        src.update({'pack_id':'hivemind.modular-haunted-village','availability':'source_support','license':'LicenseRef-test',
                    'source_file':source_file.relative_to(self.vault).as_posix(),
                    'source_meta_file':source_meta.relative_to(self.vault).as_posix(),
                    'source_meta_sha256':migration.sha256_file(source_meta),
                    'source_archive':archive.relative_to(self.vault).as_posix(),
                    'source_archive_sha256':migration.sha256_file(archive)})
        src['source_components'][0].update({'mesh_fileid':4300000,'lod':{'level':0,'screenRelativeHeight':0.2}})
        self.owner1=copy.deepcopy(self.owner0);self.owner1['id']=self.f.owner_id+'-lod1'
        self.owner1['consolidated_sources'][0]['retired_id']=self.f.retired_id+'-lod1'
        src1=self.owner1['consolidated_sources'][0]['original_detail'];src1['id']=self.f.retired_id+'-lod1'
        src1['source_components'][0].update({'mesh_fileid':4300002,'lod':{'level':1,'screenRelativeHeight':0.01}})
        old_catalog=self.vault/'models/old-catalog.json';old_catalog.write_bytes(migration.encoded({'id':self.f.pack_id,'assets':[{'id':card['id'],'model':'old.glb','sha256':card['model_sha256']} for card in (self.owner0,self.owner1)]}))
        self.owner0['source_catalog']=str(old_catalog);self.owner1['source_catalog']=str(old_catalog)
        self.f.details['assets'].append(self.owner1)
        p1=copy.deepcopy(self.f.profile);p1['external_id']=self.owner1['id'];self.f.profiles['profiles'].append(p1)
        self.f.details_path.write_bytes(migration.encoded(self.f.details));self.f.profiles_path.write_bytes(migration.encoded(self.f.profiles))
        entry=self.f.registry['packs'][self.f.pack_id]
        entry['files']['details.v1.json']=migration.sha256_file(self.f.details_path)
        entry['files']['profiles.v1.json']=migration.sha256_file(self.f.profiles_path)
        self.f._write_registry()
        self.inp=self.vault/'normalized/test';self.inp.mkdir(parents=True)
        self.main=self.inp/'lod0.glb';self.main.write_bytes(self.f.candidate_path.read_bytes())
        self.lod1=self.inp/'lod1.glb';self.lod1.write_bytes(self.f.old_model_path.read_bytes())
        self.new=self.f.pack_id+'.prefab-hdrp-new'
        material=src['source_materials'][0];component=src['source_components'][0]
        self.binding={'schema':'openrpg.pipeline-lod-binding.v1','pipeline':'HDRP',
            'source':{'prefab_guid':src['source_guid'],'prefab_sha256':src['source_sha256'],
              'fbx_guid':component['mesh_guid'],'fbx_sha256':component['mesh_sha256'],
              'material_guid':material['guid'],'material_sha256':material['sha256'],
              'shader_guid':material['shader_guid'],'archive_sha256':src['source_archive_sha256']},
            'lods':[{'level':0,'owner_id':self.owner0['id'],'retired_alias_id':self.f.retired_id,
                     'mesh_fileid':4300000,'path':'normalized/test/lod0.glb','sha256':migration.sha256_file(self.main),
                     'screen_relative_height':0.2,'placeable':True},
                    {'level':1,'owner_id':self.owner1['id'],'retired_alias_id':self.f.retired_id+'-lod1',
                     'mesh_fileid':4300002,'path':'normalized/test/lod1.glb','sha256':migration.sha256_file(self.lod1),
                     'screen_relative_height':0.01,'placeable':False}]}
        self.catalog=self.inp/'catalog.json';self.annotations=self.inp/'annotations.json'
        self.document={'id':self.f.pack_id,'license':'LicenseRef-test','assets':[{'id':self.new,'name':'Synthetic HDRP',
          'model':'lod0.glb','sha256':migration.sha256_file(self.main),'pipeline_lod_binding':self.binding}]}
        self.write_catalog()
        self.annotations.write_bytes(migration.encoded({'schema_version':1,'pack_id':self.f.pack_id,'assets':{}}))
        self.stage=self.vault/'metadata/staging/synthetic-lod-stage'
    def write_catalog(self):self.catalog.write_bytes(migration.encoded(self.document))
    def prepare(self):return self.api.prepare(self.vault,self.catalog,self.annotations,self.stage,merge_existing=True)
    def activate_fixture_snapshot(self):
        """Install only a synthetic fixture for read-only verify tests; not an apply proof."""
        plan=self.api.read(self.stage/'plan.json');reg=self.api.registry(self.vault)
        reg['packs'][self.f.pack_id]={'revision':plan['revision'],
            'path':self.stage.relative_to(self.vault).as_posix(),'files':plan['files']}
        self.api.atomic(self.vault/'metadata/asset-import-registry.v1.json',reg)

    def test_prepare_reopen_and_generic_apply_refused_with_foreign_writer(self):
        before=copy.deepcopy(self.f.details['assets']);registry_before=self.f.registry_path.read_bytes()
        result=self.prepare();_,plan=self.api.check_stage(self.vault,self.stage)
        details=self.api.read(self.stage/'details.v1.json');profiles=self.api.read(self.stage/'profiles.v1.json')
        card=next(x for x in details['assets'] if x['id']==self.new)
        self.assertEqual(card['pipeline_lod_binding'],self.binding)
        self.assertFalse(card['readiness']['runtime_qualified']);self.assertIn('lods',card['not_configured'])
        self.assertEqual({x['id']:x for x in details['assets'] if x['id']!=self.new},{x['id']:x for x in before})
        self.assertEqual(plan['inputs'][str(self.lod1)],migration.sha256_file(self.lod1))
        self.assertEqual(result['revision'],self.api.content_hash({'profiles':profiles,'details':details}))
        writer=self.vault/'.forge-storage/WRITER.lock';writer.parent.mkdir(exist_ok=True)
        writer.write_text('{"owner":"foreign","pid":123456}',encoding='utf8');held=writer.read_bytes()
        with self.assertRaisesRegex(ValueError,'requires a sealed coexistence publisher'):
            self.api.apply(self.vault,self.stage)
        self.assertEqual(writer.read_bytes(),held)
        self.assertEqual(self.f.registry_path.read_bytes(),registry_before)
        self.assertFalse((self.vault/'metadata/asset-import.lock').exists())

    def test_generic_apply_binding_refused_without_writer_too(self):
        self.prepare();registry_before=self.f.registry_path.read_bytes()
        with self.assertRaisesRegex(ValueError,'requires a sealed coexistence publisher'):
            self.api.apply(self.vault,self.stage)
        self.assertEqual(self.f.registry_path.read_bytes(),registry_before)

    def test_environment_token_cannot_bypass_closed_guard(self):
        self.prepare();registry_before=self.f.registry_path.read_bytes()
        with mock.patch.dict(os.environ, {'OPENRPG_ASSET_IMPORT_TRANSACTION':'synthetic-token'}):
            with self.assertRaisesRegex(ValueError,'requires a sealed coexistence publisher'):
                self.api.apply(self.vault,self.stage)
        self.assertEqual(self.f.registry_path.read_bytes(),registry_before)

    def test_same_token_with_wrong_pid_or_no_lease_cannot_reenter(self):
        self.prepare();registry_before=self.f.registry_path.read_bytes()
        lock=self.vault/'metadata/asset-import.lock'; token='synthetic-reentry'
        for pid in (os.getpid(),os.getpid()+100000):
            with self.subTest(pid=pid):
                lock.write_text(f'{pid}\n{token}',encoding='ascii');before=lock.read_bytes()
                try:
                    with mock.patch.dict(os.environ, {'OPENRPG_ASSET_IMPORT_TRANSACTION':token}):
                        with self.assertRaisesRegex(ValueError,'requires a live sealed migration lease'):
                            self.api.apply(self.vault,self.stage)
                    self.assertEqual(lock.read_bytes(),before)
                    self.assertEqual(self.f.registry_path.read_bytes(),registry_before)
                finally:
                    lock.unlink()

    def test_live_coexistence_locks_and_token_alone_cannot_authorize_apply(self):
        import pipeline_coexistence_seal as coexistence
        self.prepare();registry_before=self.f.registry_path.read_bytes();token='pc-'+'a'*32
        with coexistence.held_locks(self.vault,token) as lease:
            writer=self.vault/'.forge-storage/WRITER.lock'; importer=self.vault/'metadata/asset-import.lock'
            writer_before=writer.read_bytes();import_before=importer.read_bytes()
            environment={'OPENRPG_ASSET_IMPORT_TRANSACTION':token,
                         'OPENRPG_ASSET_IMPORT_MIGRATION_OWNER_PID':str(lease['pid']),
                         'OPENRPG_ASSET_IMPORT_MIGRATION_NONCE':lease['nonce']}
            with mock.patch.dict(os.environ,environment):
                with self.assertRaisesRegex(ValueError,'requires a live sealed migration lease'):
                    self.api.apply(self.vault,self.stage)
            self.assertEqual(writer.read_bytes(),writer_before)
            self.assertEqual(importer.read_bytes(),import_before)
            self.assertEqual(self.f.registry_path.read_bytes(),registry_before)
        self.assertFalse(writer.exists());self.assertFalse(importer.exists())

    def test_missing_lod_dependency_refused(self):
        self.lod1.unlink()
        with self.assertRaises((ValueError,FileNotFoundError)):self.prepare()
    def test_invalid_source_owner_alias_and_threshold_refused(self):
        cases=[('owner_id','unknown.owner'),('retired_alias_id',self.f.retired_id),('mesh_fileid',999),
               ('screen_relative_height',0.1),('placeable',True),('path','../outside.glb')]
        original=copy.deepcopy(self.binding)
        for field,value in cases:
            with self.subTest(field=field):
                self.document['assets'][0]['pipeline_lod_binding']=copy.deepcopy(original)
                self.document['assets'][0]['pipeline_lod_binding']['lods'][1][field]=value
                self.write_catalog()
                with self.assertRaises((ValueError,FileNotFoundError)):self.prepare()
        self.document['assets'][0]['pipeline_lod_binding']=original
    def test_changed_lod_after_preparation_refused(self):
        self.prepare();self.lod1.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError,'LOD model hash mismatch'):self.api.check_stage(self.vault,self.stage)
    def test_lod_input_removed_from_plan_refused(self):
        self.prepare();path=self.stage/'plan.json';plan=self.api.read(path);del plan['inputs'][str(self.lod1)]
        path.write_bytes(migration.encoded(plan))
        with self.assertRaisesRegex(ValueError,'LOD input is not pinned'):self.api.check_stage(self.vault,self.stage)
    def rewrite_stage(self, edit):
        details_path=self.stage/'details.v1.json'; profiles=self.api.read(self.stage/'profiles.v1.json')
        details=self.api.read(details_path);edit(details)
        details_path.write_bytes(migration.encoded(details))
        plan_path=self.stage/'plan.json';plan=self.api.read(plan_path)
        plan['files']['details.v1.json']=migration.sha256_file(details_path)
        plan['revision']=self.api.content_hash({'profiles':profiles,'details':details})
        plan_path.write_bytes(migration.encoded(plan))

    def test_compacted_lod_uses_logical_hash_and_refuses_corruption(self):
        raw=self.lod1.read_bytes();write_orpvlt1_model(self.vault,self.lod1,raw)
        with mock.patch.dict(os.environ, {'OPENRPG_ASSET_VAULT':str(self.vault), 'OPENRPG_FORGE_ROOT':'H:/OpenRPG'}):
            self.assertNotEqual(migration.sha256_file(self.lod1),self.binding['lods'][1]['sha256'])
            self.assertEqual(self.api.pipeline_lod_digest(self.vault,self.lod1),self.binding['lods'][1]['sha256'])
            self.prepare();self.api.check_stage(self.vault,self.stage)
            pack=next((self.vault/'.forge-storage/packs').glob('*.pack'));pack.write_bytes(b'corrupted')
            with self.assertRaises(ValueError):self.api.check_stage(self.vault,self.stage)

    def test_compacted_zlib_segment_hashes_logical_glb(self):
        logical=self.lod1.read_bytes();write_orpvlt1_model(self.vault,self.lod1,logical)
        descriptor=json.loads(self.lod1.read_bytes()[8:]);compressed=zlib.compress(logical)
        descriptor['segments'][0]['codec']='zlib';descriptor['segments'][0]['stored_bytes']=len(compressed)
        self.lod1.write_bytes(b'ORPVLT1\n'+json.dumps(descriptor).encode())
        next((self.vault/'.forge-storage/packs').glob('*.pack')).write_bytes(compressed)
        with mock.patch.dict(os.environ, {'OPENRPG_ASSET_VAULT':str(self.vault), 'OPENRPG_FORGE_ROOT':'H:/OpenRPG'}):
            self.assertEqual(self.api.pipeline_lod_digest(self.vault,self.lod1),self.binding['lods'][1]['sha256'])
            self.prepare();self.api.check_stage(self.vault,self.stage)

    def test_compacted_lod_logical_size_limit(self):
        write_orpvlt1_model(self.vault,self.lod1,self.lod1.read_bytes())
        raw=self.lod1.read_bytes();descriptor=json.loads(raw[8:]);descriptor['bytes']=512*1024*1024+1
        self.lod1.write_bytes(b'ORPVLT1\n'+json.dumps(descriptor).encode())
        with mock.patch.dict(os.environ, {'OPENRPG_ASSET_VAULT':str(self.vault), 'OPENRPG_FORGE_ROOT':'H:/OpenRPG'}):
            with self.assertRaisesRegex(ValueError,'Logical byte budget'):
                self.api.pipeline_lod_digest(self.vault,self.lod1)

    def test_pipeline_segments_and_alias_license_are_strict(self):
        owners,historical=self.api.promotion_consolidated_index(self.vault)
        for field,value in [('owner','Assets/noturp/SM_Tomb.prefab'),
                            ('alias','Assets/notHDRP/Art/prefab'),('license','LicenseRef-other')]:
            with self.subTest(field=field):
                modified=copy.deepcopy(owners)
                original=modified[self.owner0['id']]['consolidated_sources'][0]['original_detail']
                if field=='owner':modified[self.owner0['id']]['source_prefab']=value
                elif field=='alias':original['source_asset_path']=value
                else:original['license']=value
                with self.assertRaises(ValueError):
                    self.api.validate_pipeline_lod_binding(self.vault,self.binding,self.new,self.main,
                        migration.sha256_file(self.main),'LicenseRef-test',modified,historical)

    def test_null_binding_refused(self):
        self.document['assets'][0]['pipeline_lod_binding']=None;self.write_catalog()
        with self.assertRaisesRegex(ValueError,'binding cannot be null'):self.prepare()

    def test_dropping_binding_and_rehashing_stage_is_refused(self):
        self.prepare()
        def edit(details):next(x for x in details['assets'] if x['id']==self.new).pop('pipeline_lod_binding')
        self.rewrite_stage(edit)
        with self.assertRaisesRegex(ValueError,'differs from source catalogue'):self.api.check_stage(self.vault,self.stage)

    def test_qualification_claim_and_owner_mutation_are_refused(self):
        self.prepare()
        def bad_claim(details):next(x for x in details['assets'] if x['id']==self.new)['readiness']['runtime_qualified']=True
        self.rewrite_stage(bad_claim)
        with self.assertRaisesRegex(ValueError,'cannot claim runtime'):self.api.check_stage(self.vault,self.stage)

    def test_existing_binding_cannot_be_silently_removed(self):
        self.prepare();self.activate_fixture_snapshot()
        del self.document['assets'][0]['pipeline_lod_binding'];self.write_catalog()
        next_stage=self.vault/'metadata/staging/second'
        with self.assertRaisesRegex(ValueError,'requires a dedicated migration'):
            self.api.prepare(self.vault,self.catalog,self.annotations,next_stage,merge_existing=True)

    def test_owner_metadata_change_in_stage_is_refused(self):
        self.prepare()
        def edit(details):next(x for x in details['assets'] if x['id']==self.owner0['id'])['source_prefab']='Assets/URP/other.prefab'
        self.rewrite_stage(edit)
        with self.assertRaisesRegex(ValueError,'owner metadata changed'):
            self.api.check_stage(self.vault,self.stage)

    def test_preserved_source_archive_change_is_refused(self):
        self.prepare()
        (self.vault/'originals/synthetic/source.unitypackage').write_bytes(b'tampered archive')
        with self.assertRaisesRegex(ValueError,'preserved source changed'):
            self.api.check_stage(self.vault,self.stage)

    def test_source_catalogue_primary_model_change_is_refused(self):
        self.document['assets'][0]['model']='other.glb';self.write_catalog()
        (self.inp/'other.glb').write_bytes(self.main.read_bytes())
        with self.assertRaisesRegex(ValueError,'LOD0 must match primary model'):
            self.prepare()

    def test_missing_stage_file_pin_is_refused(self):
        self.prepare();path=self.stage/'plan.json';plan=self.api.read(path);del plan['files']['details.v1.json']
        path.write_bytes(migration.encoded(plan))
        with self.assertRaisesRegex(ValueError,'stage file pins incomplete'):self.api.check_stage(self.vault,self.stage)

    def test_verify_detects_missing_or_corrupted_lod_after_synthetic_apply(self):
        self.prepare();self.activate_fixture_snapshot()
        self.api.verify(self.vault,self.f.pack_id,'integrity')
        original=self.lod1.read_bytes();self.lod1.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError,'LOD model hash mismatch'):
            self.api.verify(self.vault,self.f.pack_id,'integrity')
        self.lod1.write_bytes(original);self.lod1.unlink()
        with self.assertRaisesRegex(ValueError,'file missing or duplicated'):
            self.api.verify(self.vault,self.f.pack_id,'integrity')

    def test_verify_detects_compacted_lod_segment_corruption(self):
        write_orpvlt1_model(self.vault,self.lod1,self.lod1.read_bytes())
        with mock.patch.dict(os.environ, {'OPENRPG_ASSET_VAULT':str(self.vault), 'OPENRPG_FORGE_ROOT':'H:/OpenRPG'}):
            self.prepare();self.activate_fixture_snapshot()
            self.api.verify(self.vault,self.f.pack_id,'integrity')
            pack=next((self.vault/'.forge-storage/packs').glob('*.pack'));pack.write_bytes(b'corrupted')
            with self.assertRaises(ValueError):self.api.verify(self.vault,self.f.pack_id,'integrity')

    def test_raw_lod_hash_is_bounded_without_generic_digest(self):
        expected=migration.sha256_file(self.lod1)
        with mock.patch.object(self.api,'digest',side_effect=AssertionError('unbounded digest used')):
            self.assertEqual(self.api.pipeline_lod_digest(self.vault,self.lod1),expected)

    def test_invalid_zlib_returns_structured_value_error(self):
        write_orpvlt1_model(self.vault,self.lod1,self.lod1.read_bytes())
        raw=self.lod1.read_bytes();descriptor=json.loads(raw[8:])
        descriptor['segments'][0]['codec']='zlib'
        self.lod1.write_bytes(b'ORPVLT1\n'+json.dumps(descriptor).encode())
        pack=next((self.vault/'.forge-storage/packs').glob('*.pack'))
        pack.write_bytes(b'!'*descriptor['segments'][0]['stored_bytes'])
        with mock.patch.dict(os.environ, {'OPENRPG_ASSET_VAULT':str(self.vault), 'OPENRPG_FORGE_ROOT':'H:/OpenRPG'}):
            with self.assertRaisesRegex(ValueError,'compressed segment invalid'):
                self.api.pipeline_lod_digest(self.vault,self.lod1)

    def test_existing_behavior_without_binding(self):
        del self.document['assets'][0]['pipeline_lod_binding'];self.write_catalog();self.prepare()
        self.api.check_stage(self.vault,self.stage)
        details=self.api.read(self.stage/'details.v1.json')
        self.assertNotIn('pipeline_lod_binding',next(x for x in details['assets'] if x['id']==self.new))

if __name__=='__main__':unittest.main()