import copy
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock
import coexistence_private_evidence_stage as module
import test_coexistence_preflight as fixture


class PrivateEvidenceTests(unittest.TestCase):
    def setUp(self):
        real_temp = tempfile.TemporaryDirectory
        def temp(*args, **kwargs):
            kwargs.update(prefix='private-coexistence-test-', dir=str(module.TMP))
            return real_temp(*args, **kwargs)
        with mock.patch.object(fixture.tempfile, 'TemporaryDirectory', side_effect=temp):
            fixture.CoexistencePreflightTests.setUp(self)
        (self.vault / '.forge-storage').mkdir()
        self.out = self.vault.parent / 'output'
        self.out.mkdir()
        patcher = mock.patch.object(module, 'TMP', self.out)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.g1, self.g2 = 'e'*32, 'f'*32
        graph = self.work / 'graph'
        graph_hash = fixture.write(graph, ('{"a":"\\"guid\\":\\"'+self.g1+'\\"", "b":"\\"guid\\":\\"'+self.g2+'\\""}').encode())
        self.full = {'coexistence': self.plan,
                     'graph': {'guid': self.plan['source']['shader_guid'], 'path': str(graph), 'sha256': graph_hash},
                     'graph_defaults': {self.g1: {'state': 'missing', 'reason': 'not found in package'},
                                        self.g2: {'state': 'missing', 'reason': 'not found in package'}}}
        textures = {'_BaseMap': '1'*32, '_NormalMap': '2'*32, '_ORMH': '3'*32}
        material = self.work / 'material.bin'
        text = '  m_Shader: {guid: '+self.plan['source']['shader_guid']+'}\n' + ''.join('    - '+slot+':\n        m_Texture: {fileID: 2800000, guid: '+guid+', type: 3}\n'
                       for slot, guid in textures.items())
        material_hash = fixture.write(material, text.encode())
        self.plan['source']['material_sha256'] = material_hash
        for owner in self.owners.values():
            owner['consolidated_sources'][0]['original_detail']['source_materials'][0]['sha256'] = material_hash
        rows = []
        def add_row(guid, role, asset):
            directory = self.work / ('extracted-' + guid)
            asset_copy = directory / 'asset'
            fixture.write(asset_copy, asset.read_bytes())
            meta = directory / 'asset.meta'
            fixture.write(meta, ('guid: '+guid+'\n').encode())
            pathname = directory / 'pathname'
            package_path = 'Assets/Test/'+guid
            fixture.write(pathname, package_path.encode())
            files = {}
            for key, path in (('asset',asset_copy), ('asset.meta',meta), ('pathname',pathname)):
                files[key] = {'path':str(path), 'bytes':path.stat().st_size, 'sha256':fixture.sha(path.read_bytes())}
            rows.append({'guid':guid, 'path':package_path, 'package_path':package_path,
                         'roles':[role], 'files':files})
            return files['asset']['sha256']
        add_row(self.plan['source']['material_guid'], 'HDRP material', material)
        bindings = {}
        for slot,guid in textures.items():
            asset=self.work / ('texture-'+guid)
            fixture.write(asset, ('bytes-'+slot).encode())
            bindings[slot]={'guid':guid, 'sha256':add_row(guid,slot,asset)}
        receipt={'schema':module.migration.SOURCE_EXTRACTION_SCHEMA,
                 'archive':{'sha256':self.plan['source']['archive_sha256'],
                            'expected_sha256':self.plan['source']['archive_sha256']}, 'sources':rows}
        receipt_path=self.work / 'extraction.json'
        receipt_hash=fixture.write(receipt_path,fixture.encoded(receipt))
        self.full['material_textures']={'extraction_receipt_path':str(receipt_path),
                                        'extraction_receipt_sha256':receipt_hash, 'slots':bindings}

    def test_partial_stage_records_missing_and_cannot_apply(self):
        path, result = module.prepare(self.full, self.vault, self.api, work_root=self.work)
        self.assertTrue((path / 'private-evidence.json').is_file())
        self.assertFalse(result['applicable'])
        self.assertFalse(result['complete_source_closure_verified'])
        self.assertFalse(result['graph_branches_qualified'])
        self.assertFalse(result['provenance_chain_verified'])
        self.assertEqual(len(result['observed']['graph_evidence']['serialized_texture_references']), 2)
        self.assertFalse((self.vault / 'metadata/asset-import.lock').exists())

    def test_reopen_and_tamper_are_checked_under_locks(self):
        path, manifest = module.prepare(self.full, self.vault, self.api, work_root=self.work)
        self.assertEqual(module.verify(self.full, self.vault, self.api, path, work_root=self.work), manifest)
        (path / 'lod0.glb.private').write_bytes(b'tamper')
        with self.assertRaisesRegex(ValueError, 'staged model changed'):
            module.verify(self.full, self.vault, self.api, path, work_root=self.work)
        self.assertFalse((self.vault / 'metadata/asset-import.lock').exists())

    def test_foreign_writer_blocks_private_stage(self):
        locks = module.publisher._acquire_locks(self.vault, 'private-other')
        try:
            with self.assertRaisesRegex(ValueError, 'foreign writer lock'):
                module.prepare(self.full, self.vault, self.api, work_root=self.work)
        finally:
            module.publisher._release_locks(locks, 'private-other')
        self.assertEqual(list(self.out.iterdir()), [])

    def test_vault_or_external_stage_root_is_refused_before_lock(self):
        with mock.patch.object(module, 'TMP', self.vault):
            with self.assertRaisesRegex(ValueError, 'stage root and vault must not overlap'):
                module.prepare(self.full, self.vault, self.api, work_root=self.work)
        with mock.patch.object(module, 'TMP', module.REPO):
            with self.assertRaisesRegex(ValueError, 'stage root must be inside'):
                module.prepare(self.full, self.vault, self.api, work_root=self.work)
        self.assertFalse((self.vault / 'metadata/asset-import.lock').exists())

    def test_interrupted_stage_is_preserved_incomplete_and_rejected(self):
        real = module.snapshot
        calls = 0
        def fail_after_copy(*args):
            nonlocal calls
            calls += 1
            if calls == 3:
                raise ValueError('simulated snapshot failure after model copy')
            return real(*args)
        with mock.patch.object(module, 'snapshot', side_effect=fail_after_copy):
            with self.assertRaisesRegex(RuntimeError, 'private stage incomplete; retained'):
                module.prepare(self.full, self.vault, self.api, work_root=self.work)
        stages = list(self.out.iterdir())
        self.assertEqual(len(stages), 1)
        self.assertFalse((stages[0] / 'private-evidence.json').exists())
        self.assertFalse((self.vault / 'metadata/asset-import.lock').exists())
        with self.assertRaisesRegex(ValueError, 'stage file set changed'):
            module.verify(self.full, self.vault, self.api, stages[0], work_root=self.work)

    def test_material_receipt_binds_three_real_slots(self):
        result = module.material_evidence(self.full, self.work)
        self.assertEqual([x['slot'] for x in result['textures']], ['_BaseMap', '_NormalMap', '_ORMH'])
        self.assertEqual(result['material_sha256'], self.plan['source']['material_sha256'])

    def test_material_slot_guid_mismatch_is_refused(self):
        self.full['material_textures']['slots']['_BaseMap']['guid'] = '9'*32
        with self.assertRaisesRegex(ValueError, 'material slot GUID differs'):
            module.material_evidence(self.full, self.work)

    def test_material_receipt_tampering_is_refused(self):
        Path(self.full['material_textures']['extraction_receipt_path']).write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'extraction receipt differs'):
            module.material_evidence(self.full, self.work)

    def test_extracted_texture_or_metadata_tampering_is_refused(self):
        guid = self.full['material_textures']['slots']['_ORMH']['guid']
        texture = self.work / ('extracted-' + guid) / 'asset'
        texture.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'extracted dependency file changed'):
            module.material_evidence(self.full, self.work)

    def test_meta_guid_forgery_is_refused_even_when_receipt_repinned(self):
        binding = self.full['material_textures']
        path = Path(binding['extraction_receipt_path'])
        receipt = json.loads(path.read_text(encoding='utf-8'))
        guid = binding['slots']['_BaseMap']['guid']
        row = next(x for x in receipt['sources'] if x['guid'] == guid)
        meta = Path(row['files']['asset.meta']['path'])
        fixture.write(meta, ('guid: '+'9'*32+'\n').encode())
        row['files']['asset.meta']['sha256'] = fixture.sha(meta.read_bytes())
        row['files']['asset.meta']['bytes'] = meta.stat().st_size
        binding['extraction_receipt_sha256'] = fixture.write(path, fixture.encoded(receipt))
        with self.assertRaisesRegex(ValueError, 'meta GUID mismatch'):
            module.material_evidence(self.full, self.work)

    def test_mismatched_archive_receipt_is_refused_even_when_repinned(self):
        binding = self.full['material_textures']
        path = Path(binding['extraction_receipt_path'])
        receipt = json.loads(path.read_text(encoding='utf-8'))
        receipt['archive']['sha256'] = '0'*64
        binding['extraction_receipt_sha256'] = fixture.write(path, fixture.encoded(receipt))
        with self.assertRaisesRegex(ValueError, 'archive identity differs'):
            module.material_evidence(self.full, self.work)

    def test_missing_material_binding_refuses_new_stage(self):
        self.full.pop('material_textures')
        with self.assertRaisesRegex(ValueError, 'material texture evidence is required'):
            module.prepare(self.full, self.vault, self.api, work_root=self.work)

    def test_missing_reference_classification_refused(self):
        self.full['graph_defaults'].pop(self.g1)
        with self.assertRaisesRegex(ValueError, 'require explicit classification'):
            module.prepare(self.full, self.vault, self.api, work_root=self.work)
        self.assertEqual(list(self.out.iterdir()), [])

    def test_present_reference_hash_is_verified(self):
        source=self.work / 'texture'
        digest=fixture.write(source,b'fake fixture texture')
        self.full['graph_defaults'][self.g1]={'state':'present','path':str(source),'sha256':digest}
        source.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'graph default bytes differ'):
            module.prepare(self.full, self.vault, self.api, work_root=self.work)

    def test_source_change_after_lock_refused(self):
        real=module.publisher._acquire_locks
        def mutate(vault, token):
            locks=real(vault,token)
            Path(self.plan['lods'][0]['candidate_path']).write_bytes(b'changed')
            return locks
        with mock.patch.object(module.publisher,'_acquire_locks',side_effect=mutate):
            with self.assertRaisesRegex(ValueError,'candidate changed'):
                module.prepare(self.full,self.vault,self.api,work_root=self.work)
        self.assertFalse((self.vault / 'metadata/asset-import.lock').exists())
        self.assertEqual(list(self.out.iterdir()),[])

    def test_identity_collision_and_graph_tamper_refused(self):
        altered=copy.deepcopy(self.full)
        altered['coexistence']['proposed_id']=self.plan['lods'][0]['retired_alias_id']
        with self.assertRaises(ValueError):
            module.prepare(altered,self.vault,self.api,work_root=self.work)
        Path(self.full['graph']['path']).write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError,'graph bytes differ'):
            module.prepare(self.full,self.vault,self.api,work_root=self.work)

if __name__ == '__main__':
    unittest.main()