import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import vault_storage as storage
from candidate_shared_reader import CandidateSharedReader, MAX_RANGE


class CandidateSharedReaderTests(unittest.TestCase):
    def test_raw_model_alias_reconstructs_and_detects_corruption(self):
        from unity_shared_overlay import materialize, cleanup, expand_source_root
        with tempfile.TemporaryDirectory() as temp:
            base = Path(temp).resolve(); vault = base / 'vault'; work = base / 'work'
            (vault / 'project/candidate').mkdir(parents=True); (vault / 'retained').mkdir()
            (vault / '.forge-storage/packs').mkdir(parents=True); work.mkdir()
            payload = b'glTF' + b'original-model-bytes'
            vault_id, pack_id = 'a' * 32, 'b' * 32
            (vault / '.forge-storage/root.v1.json').write_text(json.dumps({'schema':1,'vault_id':vault_id}))
            pack = vault / '.forge-storage/packs' / (pack_id + '.pack'); pack.write_bytes(payload)
            descriptor = {'schema':1,'vault_id':vault_id,'bytes':len(payload),'sha256':storage.sha(payload),
                          'segments':[{'pack':pack_id,'offset':0,'stored_bytes':len(payload),
                                       'bytes':len(payload),'sha256':storage.sha(payload),'codec':'raw'}]}
            physical = storage.MAGIC + json.dumps(descriptor,separators=(',',':')).encode()
            target = vault / 'retained/model.glb'; target.write_bytes(physical)
            row = {'logical':'model.glb','vault_path':'project/candidate/model.glb',
                   'sha256':storage.sha(payload),'bytes':len(payload),
                   'logical_model_alias':{'vault_path':'retained/model.glb',
                       'descriptor_sha256':storage.sha(physical),'descriptor_bytes':len(physical)}}
            overlay = {'schema':'openrpg.unity-shared-overlay.v1','source_root':'project/candidate',
                       'directories':[],'files':[row],'shared_files':1,'logical_bytes':len(payload)}
            manifest = work / 'overlay.json'; manifest.write_text(json.dumps(overlay),encoding='utf8')
            reader = CandidateSharedReader(vault,manifest,storage.sha(manifest.read_bytes()))
            with reader.open('model.glb') as stream:
                self.assertEqual(stream.read(),payload)
            self.assertEqual(b''.join(reader.iter_logical_model('model.glb',storage.sha(payload))),payload)
            result = materialize(vault,manifest,work/'export',work)
            self.assertEqual((work/'export/model.glb').read_bytes(),payload)
            proof=work/'proof.json';proof.write_text(json.dumps(result),encoding='utf8')
            self.assertEqual(cleanup(manifest,proof,work/'export',work)['files'],1)
            expanded = expand_source_root(vault,manifest,'project')
            self.assertIn('logical_model_alias', expanded['files'][0])
            expanded_manifest=work/'expanded.json';expanded_manifest.write_text(json.dumps(expanded),encoding='utf8')
            expanded_result=materialize(vault,expanded_manifest,work/'expanded-export',work)
            self.assertEqual((work/'expanded-export/candidate/model.glb').read_bytes(),payload)
            expanded_proof=work/'expanded-proof.json';expanded_proof.write_text(json.dumps(expanded_result),encoding='utf8')
            self.assertEqual(cleanup(expanded_manifest,expanded_proof,work/'expanded-export',work)['files'],1)
            pack.write_bytes(b'x'*len(payload))
            with self.assertRaisesRegex(ValueError,'SHA'):
                with reader.open('model.glb') as stream: stream.read()
            pack.write_bytes(payload);target.write_bytes(physical+b' ')
            with self.assertRaisesRegex(ValueError,'descriptor changed'):
                list(reader.iter_logical_model('model.glb',storage.sha(payload)))

    def test_diagnostic_image_resolves_shared_file_and_rejects_bad_pins(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, payload = self.fixture(Path(temp).resolve())
            reader = CandidateSharedReader(vault, path, storage.sha(path.read_bytes()))
            image = {'file': 'dependencies/resources.bin', 'sha256': storage.sha(payload)}
            with reader.open_diagnostic_image(image) as stream:
                self.assertEqual(stream.read(), payload)
            with reader.open_diagnostic_image(dict(image, file=str(vault / 'shared/resources.bin'))) as stream:
                self.assertEqual(stream.read(), payload)
            with self.assertRaises(ValueError):
                with reader.open_diagnostic_image(dict(image, file=str(vault.parent / 'outside.bin'))):
                    pass
            with self.assertRaisesRegex(ValueError, 'pin differs'):
                with reader.open_diagnostic_image(dict(image, sha256='0' * 64)):
                    pass
            with self.assertRaises(ValueError):
                with reader.open_diagnostic_image(dict(image, file='../outside')):
                    pass

    def test_explicit_vault_previews_verify_hash_and_confine_paths(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, payload = self.fixture(Path(temp).resolve())
            overlay = json.loads(path.read_bytes())
            item = {'id':'demo', 'preview':'missing.png', 'preview_sha256':storage.sha(payload),
                    'preview_vault':'shared/resources.bin', 'candidate_card_preserved':
                    {'previews':[{'vault_path':'shared/resources.bin', 'sha256':storage.sha(payload)}]}}
            def make_reader():
                raw = json.dumps({'assets':[item]}).encode()
                (vault/'candidate/catalog.v1.json').write_bytes(raw)
                overlay['files'][0].update(bytes=len(raw),sha256=storage.sha(raw))
                path.write_text(json.dumps(overlay),encoding='utf8')
                return CandidateSharedReader(vault,path,storage.sha(path.read_bytes()))
            reader = make_reader()
            with reader.open_primary_preview('catalog.v1.json','demo') as f:
                self.assertEqual(f.read(),payload)
            with reader.open_preserved_preview('catalog.v1.json','demo',0) as f:
                self.assertEqual(f.read(),payload)
            item['candidate_card_preserved']['previews'][0]['vault_path'] = '../outside'
            reader = make_reader()
            with self.assertRaises(ValueError):
                with reader.open_preserved_preview('catalog.v1.json','demo',0): pass
            item['candidate_card_preserved']['previews'][0]['vault_path'] = 'shared/resources.bin'
            item['candidate_card_preserved']['previews'][0]['sha256'] = '0'*64
            reader = make_reader()
            with self.assertRaisesRegex(ValueError,'pin differs'):
                with reader.open_preserved_preview('catalog.v1.json','demo',0): pass

    def test_primary_preview_resolves_shared_payload_and_checks_catalog_pin(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, payload = self.fixture(Path(temp).resolve())
            overlay = json.loads(path.read_bytes())
            catalog = {'assets': [{'id': 'demo', 'preview': 'dependencies/resources.bin',
                                   'preview_sha256': storage.sha(payload)}]}
            raw = json.dumps(catalog).encode()
            (vault/'candidate/catalog.v1.json').write_bytes(raw)
            overlay['files'][0].update(bytes=len(raw), sha256=storage.sha(raw))
            path.write_text(json.dumps(overlay), encoding='utf8')
            reader = CandidateSharedReader(vault, path, storage.sha(path.read_bytes()))
            with reader.open_primary_preview('catalog.v1.json', 'demo') as stream:
                self.assertEqual(stream.read(), payload)
            with self.assertRaisesRegex(ValueError, 'identity'):
                with reader.open_primary_preview('catalog.v1.json', 'other'): pass
            catalog['assets'][0]['preview_sha256'] = '0' * 64
            raw = json.dumps(catalog).encode()
            (vault/'candidate/catalog.v1.json').write_bytes(raw)
            overlay['files'][0].update(bytes=len(raw), sha256=storage.sha(raw))
            path.write_text(json.dumps(overlay), encoding='utf8')
            reader = CandidateSharedReader(vault, path, storage.sha(path.read_bytes()))
            with self.assertRaisesRegex(ValueError, 'pin differs'):
                with reader.open_primary_preview('catalog.v1.json', 'demo'): pass

    def test_native_texture_catalog_checks_mips_and_bindings(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, payload = self.fixture(Path(temp).resolve())
            overlay=json.loads(path.read_bytes())
            catalog={'textures':[{'private_GUID':'a'*32,'file':'dependencies/resources.bin',
                'sha256':storage.sha(payload),'bytes':len(payload),'mips':[{'level':0,'offset':0,
                'bytes':len(payload),'sha256':storage.sha(payload)}]}],
                'bindings':[{'texture_guid':'a'*32}]}
            raw=json.dumps(catalog).encode()
            (vault/'candidate/catalog.v1.json').write_bytes(raw)
            overlay['files'][0].update(bytes=len(raw),sha256=storage.sha(raw))
            path.write_text(json.dumps(overlay),encoding='utf8')
            reader=CandidateSharedReader(vault,path,storage.sha(path.read_bytes()))
            self.assertEqual(reader.verify_viking_texture_catalog()['textures'],1)
            catalog['bindings'][0]['texture_guid']='b'*32
            raw=json.dumps(catalog).encode();(vault/'candidate/catalog.v1.json').write_bytes(raw)
            overlay['files'][0].update(bytes=len(raw),sha256=storage.sha(raw))
            path.write_text(json.dumps(overlay),encoding='utf8')
            reader=CandidateSharedReader(vault,path,storage.sha(path.read_bytes()))
            with self.assertRaisesRegex(ValueError,'binding missing'):
                reader.verify_viking_texture_catalog()

    def test_missing_catalog_model_uses_published_historical_recipe(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, _ = self.fixture(Path(temp).resolve())
            overlay = json.loads(path.read_bytes())
            model = b'historical-glb'
            pin = storage.sha(model)
            catalog = json.dumps({'files':[{'path':'models/old.glb','sha256':pin,'bytes':len(model)}]}).encode()
            (vault/'candidate/catalog.v1.json').write_bytes(catalog)
            overlay['files'][0].update(bytes=len(catalog),sha256=storage.sha(catalog))
            (vault/'candidate/cards').mkdir()
            card = json.dumps({'id':'demo.old','model':'models/old.glb','model_sha256':pin}).encode()
            (vault/'candidate/cards/old.json').write_bytes(card)
            overlay['files'].append({'logical':'cards/old.json','vault_path':'candidate/cards/old.json',
                                     'bytes':len(card),'sha256':storage.sha(card)})
            path.write_text(json.dumps(overlay),encoding='utf8')
            (vault/'metadata').mkdir()
            pointer = vault/'metadata/candidate-variant-views.v1.json'
            pointer.write_bytes(b'registry')
            reader = CandidateSharedReader(vault,path,storage.sha(path.read_bytes()))
            with patch('candidate_legacy_models.load_published_view_recipes',return_value=({'demo.old':{}},storage.sha(b'registry'),'0'*64)), \
                 patch('candidate_legacy_models.chunks',return_value=iter([model])):
                self.assertEqual(reader.verify_catalog_files()['files'],1)

    def test_material_manifest_checks_pins_and_shared_resources(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, payload = self.fixture(Path(temp).resolve())
            overlay = json.loads(path.read_bytes())
            source = b'original material'
            (vault / 'candidate/source.mat').write_bytes(source)
            material = json.dumps({'status': 'PRIVATE_SHARED_METAL_MATERIAL_CANDIDATE',
                'resources': [{'path': 'dependencies/resources.bin', 'bytes': len(payload), 'sha256': storage.sha(payload)}],
                'source_files': [{'path': 'source.mat', 'bytes': len(source), 'sha256': storage.sha(source)}]}).encode()
            (vault / 'candidate/MANIFEST.json').write_bytes(material)
            overlay['files'].extend([
                {'logical':'MANIFEST.json','vault_path':'candidate/MANIFEST.json','bytes':len(material),'sha256':storage.sha(material)},
                {'logical':'source.mat','vault_path':'candidate/source.mat','bytes':len(source),'sha256':storage.sha(source)}])
            path.write_text(json.dumps(overlay), encoding='utf8')
            reader = CandidateSharedReader(vault, path, storage.sha(path.read_bytes()))
            self.assertEqual(reader.verify_material_manifest()['files'], 2)
            (vault / 'candidate/source.mat').write_bytes(b'tampered')
            with self.assertRaisesRegex(ValueError, 'payload changed'):
                reader.verify_material_manifest()

    def test_preserved_preview_uses_shared_overlay_and_refuses_bad_selection(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, payload = self.fixture(Path(temp).resolve())
            doc = json.loads(path.read_bytes())
            catalog = json.dumps({'assets':[{'id':'demo', 'candidate_card_preserved':
                                  {'previews':['dependencies/resources.bin']}}]}).encode()
            (vault/'candidate/catalog.v1.json').write_bytes(catalog)
            doc['files'][0].update(bytes=len(catalog), sha256=storage.sha(catalog))
            path.write_text(json.dumps(doc), encoding='utf8')
            reader = CandidateSharedReader(vault, path, storage.sha(path.read_bytes()))
            with reader.open_preserved_preview('catalog.v1.json', 'demo', 0) as stream:
                self.assertEqual(stream.read(), payload)
            with self.assertRaisesRegex(ValueError, 'missing'):
                with reader.open_preserved_preview('catalog.v1.json', 'demo', 1): pass
            with self.assertRaisesRegex(ValueError, 'identity'):
                with reader.open_preserved_preview('catalog.v1.json', 'unknown', 0): pass

    def fixture(self, root):
        vault = root / 'vault'
        (vault / 'candidate').mkdir(parents=True)
        (vault / 'shared').mkdir()
        payload = b'prefix-resource-suffix'
        (vault / 'shared/resources.bin').write_bytes(payload)
        catalog = json.dumps({'files': [{'path': 'dependencies/resources.bin',
                                        'bytes': len(payload), 'sha256': storage.sha(payload)}]}).encode()
        (vault / 'candidate/catalog.v1.json').write_bytes(catalog)
        manifest = {'schema': 'openrpg.unity-shared-overlay.v1', 'source_root': 'candidate', 'files': [
            {'logical': 'catalog.v1.json', 'vault_path': 'candidate/catalog.v1.json',
             'bytes': len(catalog), 'sha256': storage.sha(catalog)},
            {'logical': 'dependencies/resources.bin', 'vault_path': 'shared/resources.bin',
             'bytes': len(payload), 'sha256': storage.sha(payload)}]}
        path = root / 'manifest.json'
        path.write_text(json.dumps(manifest), encoding='utf8')
        return vault, path, payload

    def test_catalog_and_range_use_shared_source_without_original(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, payload = self.fixture(Path(temp).resolve())
            reader = CandidateSharedReader(vault, path, storage.sha(path.read_bytes()))
            self.assertEqual(reader.verify_catalog_files()['files'], 1)
            self.assertEqual(reader.read_range('dependencies/resources.bin', 7, 8,
                                               storage.sha(b'resource')), b'resource')
            self.assertFalse((vault / 'candidate/dependencies/resources.bin').exists())

    def test_refuses_bad_range_hash_and_changed_shared_file(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, payload = self.fixture(Path(temp).resolve())
            reader = CandidateSharedReader(vault, path, storage.sha(path.read_bytes()))
            with self.assertRaisesRegex(ValueError, 'outside file'):
                reader.read_range('dependencies/resources.bin', len(payload), 1, storage.sha(b'x'))
            with self.assertRaisesRegex(ValueError, 'invalid candidate resource range'):
                reader.read_range('dependencies/resources.bin', 0, MAX_RANGE + 1, storage.sha(b'x'))
            with self.assertRaisesRegex(ValueError, 'range SHA'):
                reader.read_range('dependencies/resources.bin', 7, 8, storage.sha(b'wrong'))
            (vault / 'shared/resources.bin').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'payload changed'):
                reader.verify_catalog_files()

    def test_catalog_checks_logical_glb_not_storage_envelope(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, _ = self.fixture(Path(temp).resolve())
            manifest = json.loads(path.read_bytes())
            envelope = b'envelope'
            model = b'logical-glb'
            (vault / 'candidate/model.glb').write_bytes(envelope)
            catalog = json.dumps({'files': [{'path': 'model.glb', 'bytes': len(model),
                                            'sha256': storage.sha(model)}]}).encode()
            (vault / 'candidate/catalog.v1.json').write_bytes(catalog)
            manifest['files'][0].update(bytes=len(catalog), sha256=storage.sha(catalog))
            manifest['files'].append({'logical': 'model.glb', 'vault_path': 'candidate/model.glb',
                                      'bytes': len(envelope), 'sha256': storage.sha(envelope)})
            path.write_text(json.dumps(manifest), encoding='utf8')
            reader = CandidateSharedReader(vault, path, storage.sha(path.read_bytes()))
            with patch.object(storage, 'chunks', return_value=iter([model])):
                self.assertEqual(reader.verify_catalog_files()['files'], 1)

    def test_package_reader_requires_published_pinned_manifest(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, _ = self.fixture(Path(temp).resolve())
            with self.assertRaisesRegex(ValueError, 'not published'):
                CandidateSharedReader.from_package(vault, vault / 'candidate')
            (vault / 'metadata').mkdir()
            published = vault / 'metadata/overlay.json'
            published.write_bytes(path.read_bytes())
            entry = {'source_root': 'candidate', 'manifest': 'metadata/overlay.json',
                     'sha256': storage.sha(published.read_bytes())}
            (vault / 'metadata/unity-shared-overlay-registry.v1.json').write_text(
                json.dumps({'schema': 'openrpg.unity-shared-overlay-registry.v1', 'overlays': [entry]}),
                encoding='utf8')
            reader = CandidateSharedReader.from_package(vault, vault / 'candidate')
            self.assertEqual(reader.verify_catalog_files()['files'], 1)
            published.write_text('{}', encoding='utf8')
            with self.assertRaisesRegex(ValueError, 'manifest SHA'):
                CandidateSharedReader.from_package(vault, vault / 'candidate')

    def test_viking_catalog_checks_model_and_shared_source(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, path, payload = self.fixture(Path(temp).resolve())
            manifest = json.loads(path.read_bytes())
            model = b'logical-model'
            (vault / 'candidate/model.glb').write_bytes(model)
            catalog = json.dumps({'schema_version': 1, 'assets': [
                {'file': 'model.glb', 'sha256': storage.sha(model), 'bytes': len(model),
                 'source_files': [{'file': 'dependencies/resources.bin', 'sha256': storage.sha(payload)}]}]}).encode()
            (vault / 'candidate/catalog.v1.json').write_bytes(catalog)
            manifest['files'][0].update(bytes=len(catalog), sha256=storage.sha(catalog))
            manifest['files'].append({'logical': 'model.glb', 'vault_path': 'candidate/model.glb',
                                      'bytes': len(model), 'sha256': storage.sha(model)})
            path.write_text(json.dumps(manifest), encoding='utf8')
            reader = CandidateSharedReader(vault, path, storage.sha(path.read_bytes()))
            with patch.object(storage, 'chunks', return_value=iter([model])):
                result = reader.verify_viking_catalog()
            self.assertEqual((result['assets'], result['files']), (1, 2))


if __name__ == '__main__':
    unittest.main()
