import tempfile
import unittest
from pathlib import Path

from png_exact_metadata_delta import make
from restore_source_preview_png_deltas import restore_one
from test_stage_source_preview_png_deltas import png
import vault_storage as storage


class RestorePreviewTests(unittest.TestCase):
    def test_exact_restore_and_refusal_to_overwrite(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'previews').mkdir()
            base, old = png('new'), png('old')
            (root / 'previews/base.png').write_bytes(base)
            row = {'old': 'previews/old.png', 'retained': 'previews/base.png',
                   'old_sha256': storage.sha(old), 'recipe': make(base, old)}
            self.assertEqual(restore_one(root, row, dry_run=True), 'restorable')
            self.assertEqual(restore_one(root, row), 'restored')
            self.assertEqual((root / 'previews/old.png').read_bytes(), old)
            (root / 'previews/old.png').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'existing image differs'):
                restore_one(root, row)


if __name__ == '__main__':
    unittest.main()
