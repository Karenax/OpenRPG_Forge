import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from unity_work_shared_registry import assert_not_retained, load


class WorkRegistryTests(unittest.TestCase):
    def test_missing_historical_manifest_keeps_retirement_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            vault, work = root / 'vault', root / 'work'
            (vault / 'metadata').mkdir(parents=True)
            work.mkdir()
            registry = {
                'schema': 'openrpg.unity-work-shared-paths-registry.v1',
                'manifests': [],
                'retirement_protection_incomplete': True,
            }
            path = vault / 'metadata/unity-work-shared-paths-registry.v1.json'
            path.write_text(json.dumps(registry), encoding='utf8')
            self.assertEqual(load(vault, work)[2], [])
            with self.assertRaisesRegex(ValueError, 'protection manifests are missing'):
                assert_not_retained(vault, work, [work / 'asset.png'])

    def test_distinct_original_metadata_is_protected_and_checked_on_restore(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp).resolve();vault=root/'vault';work=root/'work'
            (vault/'metadata').mkdir(parents=True);(work/'old').mkdir(parents=True);(work/'kept').mkdir()
            (work/'kept/a.png').write_bytes(b'same asset');(work/'old/a.png.meta').write_bytes(b'original metadata')
            (work/'kept/a.png.meta').write_bytes(b'other metadata')
            digest=lambda b:hashlib.sha256(b).hexdigest()
            manifest={'schema':'openrpg.unity-work-shared-paths.v1','work_root':str(work),
                      'files':[{'old':'old/a.png','retained':'kept/a.png','sha256':digest(b'same asset'),'bytes':10}],
                      'protected_metadata':[{'path':'old/a.png.meta','sha256':digest(b'original metadata')},
                                            {'path':'kept/a.png.meta','sha256':digest(b'other metadata')}]}
            path=vault/'metadata/manifest.json';path.write_text(json.dumps(manifest),encoding='utf8')
            registry={'schema':'openrpg.unity-work-shared-paths-registry.v1','manifests':[{'manifest':'metadata/manifest.json','sha256':digest(path.read_bytes())}]}
            (vault/'metadata/unity-work-shared-paths-registry.v1.json').write_text(json.dumps(registry),encoding='utf8')
            overlay=load(vault,work)[2][0]
            for metadata in (work/'old/a.png.meta',work/'kept/a.png.meta'):
                with self.assertRaisesRegex(ValueError,'retained'):assert_not_retained(vault,work,[metadata])
            (work/'old/a.png.meta').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError,'metadata changed'):overlay.restore_all()
            self.assertFalse((work/'old/a.png').exists())
            (work/'old/a.png.meta').write_bytes(b'original metadata');overlay.restore_all()
            self.assertEqual((work/'old/a.png').read_bytes(),b'same asset')

    def test_pinned_registry_protects_retained_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            vault, work = root / 'vault', root / 'work'
            (vault / 'metadata').mkdir(parents=True)
            (work / 'old').mkdir(parents=True)
            (work / 'kept').mkdir()
            kept = work / 'kept' / 'asset.png'
            kept.write_bytes(b'asset')
            manifest = {'schema': 'openrpg.unity-work-shared-paths.v1', 'work_root': str(work),
                        'files': [{'old': 'old/asset.png', 'retained': 'kept/asset.png',
                                   'sha256': hashlib.sha256(b'asset').hexdigest(), 'bytes': 5}]}
            m = vault / 'metadata' / 'manifest.json'
            m.write_text(json.dumps(manifest), encoding='utf8')
            registry = {'schema': 'openrpg.unity-work-shared-paths-registry.v1',
                        'manifests': [{'manifest': 'metadata/manifest.json',
                                       'sha256': hashlib.sha256(m.read_bytes()).hexdigest()}]}
            path = vault / 'metadata' / 'unity-work-shared-paths-registry.v1.json'
            path.write_text(json.dumps(registry), encoding='utf8')
            self.assertEqual(len(load(vault, work)[2]), 1)
            assert_not_retained(vault, work, [work / 'old' / 'asset.png'])
            with self.assertRaisesRegex(ValueError, 'retained'):
                assert_not_retained(vault, work, [kept])
            m.write_text('{}', encoding='utf8')
            with self.assertRaisesRegex(ValueError, 'manifest SHA differs'):
                load(vault, work)


if __name__ == '__main__':
    unittest.main()
