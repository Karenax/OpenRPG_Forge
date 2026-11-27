import json
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

import stage_model_source_counterparts as stage
import inventory_model_source_counterparts as inventory
import vault_storage as storage


class CounterpartStageTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.metadata = self.root / 'metadata'
        (self.metadata / 'model').mkdir(parents=True)
        self.owner = {'id': 'demo.prefab-floor-123', 'license': 'CC0'}
        self.source = {'id': 'demo.variant-deadbeef.prefab-floor-123',
                       'pack_id': 'demo.variant-deadbeef', 'availability': 'source_support',
                       'license': 'CC0', 'reason': 'shader requires conversion'}
        details = {'assets': [self.owner]}
        details_raw = json.dumps(details).encode()
        (self.metadata / 'model' / 'details.v1.json').write_bytes(details_raw)
        model = {'packs': {'demo': {'path': 'metadata/model',
                                    'files': {'details.v1.json': storage.sha(details_raw)}}}}
        self.model_raw = json.dumps(model).encode()
        (self.metadata / 'asset-import-registry.v1.json').write_bytes(self.model_raw)
        source_raw = json.dumps({'assets': [self.source]}).encode()
        (self.metadata / 'sources.json').write_bytes(source_raw)
        pointer = {'path': 'metadata/sources.json', 'sha256': storage.sha(source_raw)}
        self.source_raw = json.dumps(pointer).encode()
        (self.metadata / 'asset-source-support-registry.v1.json').write_bytes(self.source_raw)
        self.mapping = {'model_registry_sha256': storage.sha(self.model_raw),
                        'source_registry_sha256': storage.sha(self.source_raw),
                        'rows': [{'source_id': self.source['id'], 'model_ids': [self.owner['id']]}]}

    def tearDown(self):
        self.tmp.cleanup()

    def test_preserves_complete_original_and_removes_only_selected_card(self):
        docs, catalog = stage.prepare(self.root, self.mapping, {self.source['id']})
        self.assertEqual(catalog['assets'], [])
        alias = docs['demo']['assets'][0]['consolidated_sources'][0]
        self.assertEqual(alias['original_detail'], self.source)
        self.assertEqual(alias['source_variation'], {'kind': 'converted_counterpart'})
        self.assertEqual((self.metadata / 'asset-import-registry.v1.json').read_bytes(), self.model_raw)

    def test_refuses_unrelated_identity_and_registry_changes(self):
        self.mapping['rows'][0]['source_id'] = 'demo.variant-deadbeef.other'
        with self.assertRaises(ValueError):
            stage.prepare(self.root, self.mapping, {'demo.variant-deadbeef.other'})
        self.mapping['model_registry_sha256'] = '0' * 64
        with self.assertRaises(ValueError):
            stage.prepare(self.root, self.mapping, {'demo.variant-deadbeef.other'})

    def test_refuses_an_alias_that_would_reuse_the_model_identity(self):
        self.source['id'] = self.owner['id']
        self.source['pack_id'] = 'demo'
        self.mapping['rows'][0]['source_id'] = self.owner['id']
        source_raw = json.dumps({'assets': [self.source]}).encode()
        (self.metadata / 'sources.json').write_bytes(source_raw)
        pointer = {'path': 'metadata/sources.json', 'sha256': storage.sha(source_raw)}
        self.mapping['source_registry_sha256'] = storage.sha(
            json.dumps(pointer).encode())
        (self.metadata / 'asset-source-support-registry.v1.json').write_bytes(
            json.dumps(pointer).encode())
        with self.assertRaisesRegex(ValueError, 'source provenance promotion'):
            stage.prepare(self.root, self.mapping, {self.source['id']})

    def test_variant_marker_is_bounded(self):
        self.assertEqual(stage.counterpart_identity('demo.variant-1234.prefab-x-lod1'), 'demo.prefab-x-lod1')
        self.assertNotEqual(stage.counterpart_identity('demo.variant-nope.prefab-x'), 'demo.prefab-x')
        self.assertNotEqual(stage.counterpart_identity('demo.prefab-x-lod1'), 'demo.prefab-x')

    def test_studio_json_limit_is_enforced(self):
        self.assertEqual(stage.checked_encoded({'x': 1}), stage.encoded({'x': 1}))
        with self.assertRaisesRegex(ValueError, 'JSON limit'):
            stage.checked_encoded({'x': 'a' * (64 * 1024 * 1024)})

    def test_pipeline_counterpart_verifies_bytes_and_prefab_behavior(self):
        import_root = self.root / 'imports'
        hdrp = 'Assets/Demo/HDRP(Default)/A'
        urp = 'Assets/Demo/URP/A'
        hp = import_root / 'base/source' / (hdrp + '.prefab')
        hf = import_root / 'base/source' / (hdrp + '.fbx')
        uf = import_root / 'variant/source' / (urp + '.fbx')
        sp = self.root / 'normalized/source' / (urp + '.prefab')
        sm = Path(str(sp) + '.meta')
        for path in (hp, hf, uf, sp, sm): path.parent.mkdir(parents=True, exist_ok=True)
        left = '--- !u!1 &10\nGameObject:\n  m_RenderingLayerMask: 257\n  child: {fileID: 20}\n--- !u!4 &20\nTransform:\n'
        right = '--- !u!1 &30\nGameObject:\n  m_RenderingLayerMask: 1\n  child: {fileID: 40}\n--- !u!4 &40\nTransform:\n'
        hp.write_bytes(left.encode()); sp.write_bytes(right.encode())
        hf.write_bytes(b'mesh'); uf.write_bytes(b'mesh'); sm.write_bytes(b'metadata')
        model = self.root / 'model.glb'; model.write_bytes(b'model')
        pin = storage.sha(b'mesh')
        owner = {'id':'demo.prefab-a-guid', 'source_prefab':hdrp+'.prefab', 'source_fbx':hdrp+'.fbx',
                 'model_path':str(model), 'model_sha256':storage.sha(b'model')}
        source = {'pack_id':'demo.variant-deadbeef', 'source_file':sp.relative_to(self.root).as_posix(),
                  'source_meta_file':sm.relative_to(self.root).as_posix(), 'source_sha256':storage.sha(right.encode()),
                  'source_meta_sha256':storage.sha(b'metadata'),
                  'source_components':[{'mesh_source':urp+'.fbx', 'mesh_source_sha256':pin}]}
        row = {'pipeline_proof':{'fbx_sha256':pin, 'hdrp_fbx':str(hf), 'urp_fbx':str(uf),
                                  'hdrp_prefab':str(hp), 'hdrp_prefab_sha256':storage.sha(left.encode())}}
        with patch.object(stage, 'IMPORT_EVIDENCE_ROOT', import_root), patch.object(storage, 'chunks', return_value=[b'model']):
            self.assertTrue(stage.pipeline_counterpart(self.root, source, owner, row))
            uf.write_bytes(b'other')
            with self.assertRaisesRegex(ValueError, 'FBX bytes differ'):
                stage.pipeline_counterpart(self.root, source, owner, row)
            uf.write_bytes(b'mesh')
            source['source_components'][0]['mesh_source'] = 'Assets/Demo/URP/B.fbx'
            self.assertFalse(stage.pipeline_counterpart(self.root, source, owner, row))

    def test_distinct_fbx_proof_rejects_changed_geometry(self):
        h = self.root/'hdrp.fbx'; u = self.root/'urp.fbx'; h.write_bytes(b'h'); u.write_bytes(b'u')
        base = {'vertices':3, 'polygons':1, 'triangles':1, 'vertices_sha256':'a',
                'topology_sha256':'b', 'uv_sha256':['c']}
        first = dict(base, name='LOD0'); second = dict(base, name='mesh')
        geometry = {'files':[{'path':str(h),'sha256':storage.sha(b'h')},
                             {'path':str(u),'sha256':storage.sha(b'u')}], 'meshes':[[first],[second]]}
        unity_base = {'triangleIndexCount':3, 'meshBoundsCenter':[0,0,0], 'meshBoundsSize':[1,1,1],
                      'prefabLocalScale':[1,1,1]}
        documents = [('geometry', geometry), ('hdrp', dict(unity_base, prefabGuid='123', meshName='LOD0')),
                     ('urp', dict(unity_base, prefabGuid='456', meshName='mesh'))]
        proof = {'hdrp_fbx_sha256':storage.sha(b'h'), 'fbx_sha256':storage.sha(b'u')}
        for name, doc in documents:
            path = self.root/(name+'.json'); raw = json.dumps(doc).encode(); path.write_bytes(raw)
            key = 'geometry_proof' if name=='geometry' else 'unity_'+name
            proof[key] = str(path); proof[key+'_sha256'] = storage.sha(raw)
        with patch.object(stage, 'WORK_ROOT', self.root):
            stage.verify_different_fbx_geometry(proof, h, u, {'id':'demo.prefab-123'}, {'id':'demo.prefab-456'})
            geometry['meshes'][1][0]['topology_sha256'] = 'different'
            raw=json.dumps(geometry).encode(); (self.root/'geometry.json').write_bytes(raw)
            proof['geometry_proof_sha256']=storage.sha(raw)
            with self.assertRaisesRegex(ValueError, 'geometry differs'):
                stage.verify_different_fbx_geometry(proof, h, u, {'id':'demo.prefab-123'}, {'id':'demo.prefab-456'})

    def test_inventory_matches_only_full_identity_and_keeps_license_state(self):
        doc = inventory.inventory(self.root)
        self.assertEqual(len(doc['rows']), 1)
        self.assertEqual(doc['rows'][0]['model_ids'], [self.owner['id']])
        self.assertTrue(doc['rows'][0]['same_license'])
        self.assertFalse(doc['rows'][0]['has_source_aliases'])

    def test_inventory_refuses_changed_pack(self):
        (self.metadata / 'model' / 'details.v1.json').write_bytes(b'{}')
        with self.assertRaisesRegex(ValueError, 'hash mismatch'):
            inventory.inventory(self.root)


if __name__ == '__main__':
    unittest.main()
