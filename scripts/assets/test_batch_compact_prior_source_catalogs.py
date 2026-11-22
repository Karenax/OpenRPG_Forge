import json
import tempfile
import unittest
from pathlib import Path

from batch_compact_prior_source_catalogs import read_completed


class BatchResumeTests(unittest.TestCase):
    def test_only_verified_removals_are_treated_as_completed(self):
        with tempfile.TemporaryDirectory() as tmp:
            journal = Path(tmp) / 'journal.jsonl'
            journal.write_text('\n'.join(json.dumps(x) for x in [
                {'state': 'archive_verified', 'sha256': 'a'},
                {'state': 'archive_verified', 'sha256': 'b'},
                {'state': 'removed_verified', 'sha256': 'a'}]) + '\n', encoding='utf8')
            self.assertEqual(set(read_completed(journal)), {'a'})


if __name__ == '__main__':
    unittest.main()
