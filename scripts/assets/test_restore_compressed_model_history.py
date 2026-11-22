import gzip
import tempfile
import unittest
from pathlib import Path

from restore_compressed_model_history import recover
import vault_storage as storage


class HistoryRestoreTests(unittest.TestCase):
    def test_restores_exact_files_and_rejects_corruption_before_writing(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            folder = root / 'metadata/rev'
            folder.mkdir(parents=True)
            files = {'details.v1.json': b'{"a":1}', 'profiles.v1.json': b'{"b":2}'}
            entry = {'path': 'metadata/rev', 'files': {name: storage.sha(raw) for name, raw in files.items()}}
            for name, raw in files.items():
                (folder / (name + '.gz')).write_bytes(gzip.compress(raw, mtime=0))
            self.assertEqual(recover(root, entry), ['restorable', 'restorable'])
            (folder / 'profiles.v1.json.gz').write_bytes(gzip.compress(b'wrong', mtime=0))
            with self.assertRaisesRegex(ValueError, 'hash or size'):
                recover(root, entry, True)
            self.assertFalse((folder / 'details.v1.json').exists())
            (folder / 'profiles.v1.json.gz').write_bytes(gzip.compress(files['profiles.v1.json'], mtime=0))
            self.assertEqual(recover(root, entry, True), ['restored', 'restored'])
            self.assertEqual((folder / 'details.v1.json').read_bytes(), files['details.v1.json'])


if __name__ == '__main__':
    unittest.main()
