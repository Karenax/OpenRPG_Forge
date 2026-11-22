import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import run_unity_work_texture_batches as batches


class BatchRunnerTests(unittest.TestCase):
    def test_runs_sequentially_and_retains_summary(self):
        with tempfile.TemporaryDirectory() as tmp:
            with patch.object(batches, 'WORK', Path(tmp)), \
                 patch.object(batches.prepare, 'stage', return_value={'state': 'prepared_only', 'sha256': 'a' * 64}) as stage, \
                 patch.object(batches.retire, 'run', return_value={'state': 'removed_verified', 'assets': 2,
                     'logical_bytes': 8, 'free_delta_observed': 10}) as retire:
                result = batches.run('pilot', 2, 2)
                self.assertEqual((result['batches'], result['assets'], result['logical_bytes']), (2, 4, 16))
                self.assertEqual(stage.call_count, 2)
                self.assertEqual(retire.call_count, 2)
                self.assertEqual(len((Path(tmp) / 'pilot-summary.jsonl').read_text().splitlines()), 2)
                with self.assertRaisesRegex(ValueError, 'summary already exists'):
                    batches.run('pilot', 1, 2)

    def test_refuses_invalid_prefix(self):
        with self.assertRaises(ValueError):
            batches.run('../escape', 1, 1)


if __name__ == '__main__':
    unittest.main()
