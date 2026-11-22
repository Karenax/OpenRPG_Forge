import gzip
import json
import tempfile
import unittest
from pathlib import Path

from compact_model_history_batch import completed, gzip_verified_paths, read_gzip, saved_allocation
import vault_storage as storage


class HistoryBatchTests(unittest.TestCase):
    def test_only_real_cluster_savings_are_selected(self):
        self.assertEqual(saved_allocation(100, 50, 128), 0)
        self.assertEqual(saved_allocation(200, 50, 128), 128)

    def test_gzip_hash_and_resume_states(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            path = root / 'x.gz'
            raw = b'old metadata'
            path.write_bytes(gzip.compress(raw, mtime=0))
            self.assertEqual(read_gzip(path, storage.sha(raw)), raw)
            with self.assertRaisesRegex(ValueError, 'hash or size'):
                read_gzip(path, 'a' * 64)
            journal = root / 'journal'
            journal.write_text('\n'.join(json.dumps(x) for x in [
                {'state': 'gzip_verified', 'path': 'a'},
                {'state': 'gzip_verified', 'path': 'b'},
                {'state': 'removed_verified', 'path': 'a'}]) + '\n')
            self.assertEqual(set(completed(journal)), {'a'})
            self.assertEqual(gzip_verified_paths(journal), {'a', 'b'})


if __name__ == '__main__':
    unittest.main()
