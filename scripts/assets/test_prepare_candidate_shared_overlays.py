import json
import tempfile
import unittest
from pathlib import Path

import vault_storage as storage
from prepare_candidate_shared_overlays import prepare
from unity_shared_overlay import UnitySourceResolver


class CandidateSharedOverlayPreparationTests(unittest.TestCase):
    def test_viking_prefabs_require_scoped_package_and_original(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve();vault,plan_path,plan=self.fixture(root)
            old='candidates/hivemind/viking-hdrp-remaining22-fragments-v1/sources/a.prefab'
            keep='originals/unity-purchased/hivemind/source-support-remaining-v1/files/aa/a.prefab'
            for rel in (old,keep):
                path=vault/rel;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(b'identical')
            plan['rows']=[dict(old=old,retained=keep,sha256=storage.sha(b'identical'),bytes=9)]
            plan_path.write_text(json.dumps(plan),encoding='utf8')
            result=prepare(vault,plan_path,root/'prefabs',viking_source_prefabs=True)
            record=result['packages'][0];resolver=UnitySourceResolver(vault,root/'prefabs'/record['manifest'],record['sha256'])
            self.assertEqual(resolver.resolve('sources/a.prefab'),vault/keep)
            plan['rows'][0]['retained']=keep.replace('source-support-remaining-v1','other')
            plan_path.write_text(json.dumps(plan),encoding='utf8')
            with self.assertRaisesRegex(ValueError,'invalid candidate alias'):
                prepare(vault,plan_path,root/'bad',viking_source_prefabs=True)

    def test_native_source_assets_limits_packages_and_checks_fbx_bytes(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve();vault,plan_path,plan=self.fixture(root)
            old='normalized/hivemind/native-american-source-local34-v1/sources/files/aa/model.fbx'
            keep='normalized/hivemind/native-american-village-urp-weapons4-v1/sources/Assets/model.fbx'
            for rel in (old,keep):
                path=vault/rel;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(b'identical')
            plan['rows']=[dict(old=old,retained=keep,sha256=storage.sha(b'identical'),bytes=9)]
            plan_path.write_text(json.dumps(plan),encoding='utf8')
            result=prepare(vault,plan_path,root/'native',native_source_assets=True)
            record=result['packages'][0];resolver=UnitySourceResolver(vault,root/'native'/record['manifest'],record['sha256'])
            self.assertEqual(resolver.resolve('sources/files/aa/model.fbx'),vault/keep)
            plan['rows'][0]['retained']=keep.replace('native-american-village-urp-weapons4-v1','other')
            plan_path.write_text(json.dumps(plan),encoding='utf8')
            with self.assertRaisesRegex(ValueError,'invalid candidate alias'):
                prepare(vault,plan_path,root/'bad-native',native_source_assets=True)

    def test_viking_source_image_mode_limits_roots_and_preserves_metadata(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            vault, plan_path, plan = self.fixture(root)
            old = 'normalized/hivemind/viking-camera21-source-local-v1/sources/files/aa/image.png'
            keep = 'normalized/hivemind/modular-viking-village-native-first64-v3/sources/files/aa/image.png'
            for rel in (old, keep):
                path = vault / rel
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b'identical')
            (vault / (old + '.meta')).write_bytes(b'guid: original')
            plan['rows'] = [dict(old=old, retained=keep, sha256=storage.sha(b'identical'), bytes=9)]
            plan_path.write_text(json.dumps(plan), encoding='utf8')
            result = prepare(vault, plan_path, root/'prepared', viking_source_images=True)
            record = result['packages'][0]
            resolver = UnitySourceResolver(vault, root/'prepared'/record['manifest'], record['sha256'])
            self.assertEqual(resolver.resolve('sources/files/aa/image.png'), vault/keep)
            with resolver.open_verified('sources/files/aa/image.png.meta') as meta:
                self.assertEqual(meta.read(), b'guid: original')
            plan['rows'][0]['retained'] = old.replace('viking-camera21-source-local-v1', 'another-package')
            plan_path.write_text(json.dumps(plan), encoding='utf8')
            with self.assertRaisesRegex(ValueError, 'invalid candidate alias'):
                prepare(vault, plan_path, root/'invalid', viking_source_images=True)

    def test_nested_normalized_textures_share_without_touching_sources(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve();vault,plan_path,plan=self.fixture(root)
            base=vault/'normalized/hivemind/temple'
            for sub in ('conversion-v2/textures/a','conversion-v3/textures/b'):
                (base/sub).mkdir(parents=True);(base/sub/'same.png').write_bytes(b'identical')
            old='normalized/hivemind/temple/conversion-v3/textures/b/same.png'
            keep='normalized/hivemind/temple/conversion-v2/textures/a/same.png'
            plan['rows']=[{'old':old,'retained':keep,'sha256':storage.sha(b'identical'),'bytes':9}]
            plan_path.write_text(json.dumps(plan),encoding='utf8')
            result=prepare(vault,plan_path,root/'prepared',normalized_textures=True)
            record=result['packages'][0];resolver=UnitySourceResolver(vault,root/'prepared'/record['manifest'],record['sha256'])
            self.assertEqual(resolver.resolve('conversion-v3/textures/b/same.png'),vault/keep)
            self.assertEqual((vault/old).read_bytes(),b'identical')

    def fixture(self, root):
        vault = root / 'vault'
        (vault / 'metadata').mkdir(parents=True)
        (vault / 'metadata/asset-source-support-registry.v1.json').write_bytes(b'{}')
        (vault / 'metadata/asset-import-registry.v1.json').write_bytes(b'{}')
        for package in ('first', 'second'):
            (vault / f'candidates/hivemind/{package}/dependencies').mkdir(parents=True)
            (vault / f'candidates/hivemind/{package}/dependencies/a.mips').write_bytes(b'identical')
        old = 'candidates/hivemind/first/dependencies/a.mips'
        keep = 'candidates/hivemind/second/dependencies/a.mips'
        plan = {'schema': 'openrpg.candidate-dependency-sharing-plan.v1', 'state': 'prepared_only',
                'rows': [{'old': old, 'retained': keep, 'sha256': storage.sha(b'identical'), 'bytes': 9}]}
        path = root / 'plan.json'
        path.write_text(json.dumps(plan), encoding='utf8')
        return vault, path, plan

    def test_complete_package_resolves_shared_file_without_mutation(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            vault, plan_path, plan = self.fixture(root)
            out = root / 'prepared'
            result = prepare(vault, plan_path, out)
            self.assertTrue(result['full_plan'])
            record = result['packages'][0]
            resolver = UnitySourceResolver(vault, out / record['manifest'], record['sha256'])
            self.assertEqual(resolver.resolve('dependencies/a.mips'), vault / plan['rows'][0]['retained'])
            self.assertEqual((vault / plan['rows'][0]['old']).read_bytes(), b'identical')

    def test_refuses_changed_source_and_alias_cycles(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            vault, plan_path, plan = self.fixture(root)
            (vault / plan['rows'][0]['retained']).write_bytes(b'different')
            with self.assertRaisesRegex(ValueError, 'retained file changed'):
                prepare(vault, plan_path, root / 'bad')
            plan['rows'].append({'old': plan['rows'][0]['retained'], 'retained': plan['rows'][0]['old'],
                                 'sha256': storage.sha(b'identical'), 'bytes': 9})
            plan_path.write_text(json.dumps(plan), encoding='utf8')
            with self.assertRaisesRegex(ValueError, 'cyclic'):
                prepare(vault, plan_path, root / 'cyclic')


if __name__ == '__main__':
    unittest.main()
