import hashlib
import json
import os
import pathlib
import struct
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

import restore_raw_legacy_glb as tool
import variant_legacy_recipe as recipes


def glb(label):
    text = json.dumps({'asset': {'version': '2.0'}, 'name': label}).encode()
    text += b' ' * (-len(text) % 4)
    data = b'ABCD'
    return (struct.pack('<III', 0x46546c67, 2, 28 + len(text) + len(data))
            + struct.pack('<II', len(text), 0x4e4f534a) + text
            + struct.pack('<II', len(data), 0x004e4942) + data)


class RawLegacyRestoreTests(unittest.TestCase):
    @unittest.skipUnless(os.environ.get('OPENRPG_STORAGE_VERIFY_CLI'), 'Requires native storage reader')
    def test_native_reader_verifies_restored_model(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory).resolve()
            keep, old = root / 'keep.glb', root / 'old.glb'
            retained, retired = glb('URP'), glb('HDRP')
            keep.write_bytes(retained)
            pin = lambda b: hashlib.sha256(b).hexdigest()
            row = {'old': str(old), 'old_sha256': pin(retired), 'retained': str(keep),
                   'retained_sha256': pin(retained),
                   'recipe': recipes.build_recipe(retained, retired, pin(retained), pin(retired))}
            tool.restore(root, row, pathlib.Path(os.environ['OPENRPG_STORAGE_VERIFY_CLI']))
            self.assertEqual(old.read_bytes(), retired)

    def test_reconstructs_exact_model_and_preserves_existing(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory).resolve()
            keep, old = root / 'keep.glb', root / 'old.glb'
            retained, retired = glb('URP'), glb('HDRP')
            keep.write_bytes(retained)
            pin = lambda b: hashlib.sha256(b).hexdigest()
            row = {'old': str(old), 'old_sha256': pin(retired), 'retained': str(keep),
                   'retained_sha256': pin(retained),
                   'recipe': recipes.build_recipe(retained, retired, pin(retained), pin(retired))}
            result = SimpleNamespace(stdout=json.dumps({'sha256': pin(retired)}))
            with patch.object(tool.subprocess, 'run', return_value=result):
                tool.restore(root, row, root / 'reader.exe')
            self.assertEqual(old.read_bytes(), retired)
            with self.assertRaisesRegex(ValueError, 'existing model'):
                tool.restore(root, row, root / 'reader.exe')

    def test_refuses_changed_retained_model(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory).resolve()
            keep = root / 'keep.glb'
            retained, retired = glb('URP'), glb('HDRP')
            keep.write_bytes(glb('changed'))
            pin = lambda b: hashlib.sha256(b).hexdigest()
            row = {'old': str(root / 'old.glb'), 'old_sha256': pin(retired), 'retained': str(keep),
                   'retained_sha256': pin(retained),
                   'recipe': recipes.build_recipe(retained, retired, pin(retained), pin(retired))}
            with self.assertRaisesRegex(ValueError, 'SHA mismatch'):
                tool.restore(root, row, root / 'reader.exe')
            self.assertFalse((root / 'old.glb').exists())


if __name__ == '__main__':
    unittest.main()
