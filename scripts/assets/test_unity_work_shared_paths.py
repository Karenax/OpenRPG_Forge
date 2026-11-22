import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from unity_work_shared_paths import WorkSourceOverlay


class WorkOverlayTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name).resolve()
        (self.root / 'old').mkdir()
        (self.root / 'kept').mkdir()
        (self.root / 'kept' / 'asset.prefab').write_bytes(b'unity prefab')
        self.manifest = self.root / 'mapping.json'
        self.doc = {'schema': 'openrpg.unity-work-shared-paths.v1', 'work_root': str(self.root),
                    'files': [{'old': 'old/asset.prefab', 'retained': 'kept/asset.prefab',
                               'sha256': hashlib.sha256(b'unity prefab').hexdigest(), 'bytes': 12}]}
        self.write_manifest()

    def tearDown(self):
        self.tmp.cleanup()

    def write_manifest(self):
        data = json.dumps(self.doc).encode()
        self.manifest.write_bytes(data)
        self.pin = hashlib.sha256(data).hexdigest()

    def test_restore_exact_and_never_overwrite(self):
        overlay = WorkSourceOverlay(self.root, self.manifest, self.pin)
        self.assertEqual(overlay.verify('old/asset.prefab'), self.root / 'kept/asset.prefab')
        path = overlay.restore('old/asset.prefab')
        self.assertEqual(path.read_bytes(), b'unity prefab')
        path.write_bytes(b'user edit')
        with self.assertRaises(FileExistsError):
            overlay.restore('old/asset.prefab')
        self.assertEqual(path.read_bytes(), b'user edit')

    def test_reject_tampered_source_and_manifest(self):
        overlay = WorkSourceOverlay(self.root, self.manifest, self.pin)
        (self.root / 'kept' / 'asset.prefab').write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'retained file changed'):
            overlay.restore('old/asset.prefab')
        self.assertFalse((self.root / 'old' / 'asset.prefab').exists())
        self.manifest.write_bytes(b'{}')
        with self.assertRaisesRegex(ValueError, 'manifest changed'):
            overlay.verify('old/asset.prefab')

    def test_restore_all_is_idempotent_and_refuses_changed_file(self):
        overlay = WorkSourceOverlay(self.root, self.manifest, self.pin)
        self.assertEqual(len(overlay.restore_all()), 1)
        self.assertEqual(overlay.restore_all(), [])
        (self.root / 'old' / 'asset.prefab').write_bytes(b'user edit')
        with self.assertRaisesRegex(ValueError, 'existing work file differs'):
            overlay.restore_all()

    def test_reject_escaping_and_overlapping_mappings(self):
        self.doc['files'][0]['retained'] = '../outside'
        self.write_manifest()
        with self.assertRaises(ValueError):
            WorkSourceOverlay(self.root, self.manifest, self.pin)
        self.doc['files'][0]['retained'] = 'kept/asset.prefab'
        self.doc['files'].append(dict(self.doc['files'][0], old='kept/asset.prefab', retained='old/asset.prefab'))
        self.write_manifest()
        with self.assertRaisesRegex(ValueError, 'retained path'):
            WorkSourceOverlay(self.root, self.manifest, self.pin)


if __name__ == '__main__':
    unittest.main()
