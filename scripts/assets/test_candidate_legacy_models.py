import json
import tempfile
import unittest
import zlib
from pathlib import Path

import vault_storage as storage
from candidate_legacy_models import chunks, load_recipes, load_view_recipes, load_published_view_recipes, load_published_recipe_by_path, descriptor_envelope


class CandidateLegacyTests(unittest.TestCase):
    def fixture(self, root):
        vault = root / 'vault'
        vault.mkdir()
        payload = b'legacy-model-bytes' * 100
        old = vault / 'old.glb'
        old.write_bytes(payload)
        writer = storage.Packer(vault)
        try:
            item = writer.prepare(old)
            writer.close_pack()
            writer.publish(item)
        finally:
            writer.close()
        descriptor = storage.read_descriptor(vault, old)
        pin = storage.sha(payload)
        old.unlink()
        recipe = {'schema': 'openrpg.legacy-vault-descriptor.v1', 'logical_sha256': pin,
                  'logical_bytes': len(payload), 'descriptor': descriptor}
        alias = {'retired_id': 'old-id', 'retired_model_sha256': pin,
                 'original_detail': {'id': 'old-id', 'model_sha256': pin},
                 'original_profile': {'external_id': 'old-id'}, 'legacy_recipe': recipe}
        path = vault / 'metadata/packs/test'
        path.mkdir(parents=True)
        detail = json.dumps({'assets': [{'id': 'new-id', 'consolidated_variants': [alias]}]}).encode()
        (path / 'details.v1.json').write_bytes(detail)
        (vault / 'metadata/asset-import-registry.v1.json').write_text(json.dumps(
            {'packs': {'test': {'path': 'metadata/packs/test', 'files': {'details.v1.json': storage.sha(detail)}}}}))
        return vault, pin, payload, recipe

    def test_recovers_pinned_historical_model_without_old_file(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, pin, payload, _ = self.fixture(Path(temp).resolve())
            recipes, registry_sha = load_recipes(vault, {'old-id': pin})
            self.assertEqual(b''.join(chunks(vault, recipes['old-id'], pin)), payload)
            self.assertTrue(storage.valid_hex(registry_sha, 64))
            self.assertFalse((vault / 'old.glb').exists())

    def test_prepared_view_requires_pinned_matching_identity(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            vault, pin, payload, recipe = self.fixture(root)
            view = {'schema':'openrpg.candidate-single-version-view.v1', 'state':'prepared_only',
                    'recipe_validation':{'state':'passed'}, 'entries':[{'historical_aliases':[
                        {'metadata':{'id':'old-id','model_sha256':pin}, 'model_path':'old.glb', 'legacy_recipe':recipe}]}]}
            path = root / 'view.json'
            path.write_text(json.dumps(view), encoding='utf8')
            view_sha = storage.sha(path.read_bytes())
            found = load_view_recipes(path, view_sha, {'old-id':pin})
            self.assertEqual(b''.join(chunks(vault, found['old-id'], pin)), payload)
            with self.assertRaisesRegex(ValueError, 'SHA differs'):
                load_view_recipes(path, '0' * 64, {'old-id':pin})
            with self.assertRaisesRegex(ValueError, 'identity differs'):
                load_view_recipes(path, view_sha, {'old-id':'0' * 64})

            home = vault/'metadata/candidate-variant-views'
            home.mkdir()
            (home/(view_sha+'.json')).write_bytes(path.read_bytes())
            pointer = vault/'metadata/candidate-variant-views.v1.json'
            pointer.write_text(json.dumps({'schema':'openrpg.candidate-variant-views.v1',
                'views':[{'sha256':view_sha,'path':'metadata/candidate-variant-views/'+view_sha+'.json'}]}),encoding='utf8')
            published, registry_sha, published_sha = load_published_view_recipes(vault, {'old-id':pin})
            self.assertEqual(b''.join(chunks(vault,published['old-id'],pin)), payload)
            self.assertEqual(registry_sha, storage.sha(pointer.read_bytes()))
            self.assertEqual(published_sha, view_sha)
            by_path, logical_sha, _ = load_published_recipe_by_path(vault, Path('old.glb'))
            physical = storage.MAGIC + json.dumps(recipe['descriptor'],separators=(',',':')).encode()
            self.assertEqual(logical_sha, pin)
            self.assertEqual(descriptor_envelope(vault,by_path,storage.sha(physical),len(physical)),physical)
            with self.assertRaisesRegex(ValueError, 'physical pin differs'):
                descriptor_envelope(vault,by_path,'0'*64,len(physical))
            with self.assertRaisesRegex(ValueError, 'missing or ambiguous'):
                load_published_view_recipes(vault, {'other-id':pin})
            self.assertIsNone(load_published_view_recipes(vault, {'other-id':pin}, allow_missing=True))
            (home/(view_sha+'.json')).write_text('{}',encoding='utf8')
            with self.assertRaisesRegex(ValueError, 'view changed'):
                load_published_view_recipes(vault, {'old-id':pin})

    def test_refuses_wrong_identity_and_corrupted_pack(self):
        with tempfile.TemporaryDirectory() as temp:
            vault, pin, _, recipe = self.fixture(Path(temp).resolve())
            with self.assertRaisesRegex(ValueError, 'identity or recipe'):
                load_recipes(vault, {'old-id': '0' * 64})
            pack = vault / '.forge-storage/packs' / (recipe['descriptor']['segments'][0]['pack'] + '.pack')
            data = bytearray(pack.read_bytes())
            data[recipe['descriptor']['segments'][0]['offset']] ^= 1
            pack.write_bytes(data)
            with self.assertRaises((ValueError, zlib.error)):
                b''.join(chunks(vault, recipe, pin))


if __name__ == '__main__':
    unittest.main()
