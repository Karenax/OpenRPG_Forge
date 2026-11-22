import tempfile
import unittest
from pathlib import Path

from retire_exact_unity_overlays import selected_rows, assert_prepared_overlays_do_not_reference_retired


class SelectedRowsTests(unittest.TestCase):
    def test_cross_reference_in_a_replaced_overlay_blocks_retirement(self):
        targets = {'candidates/one/sources/old.shadergraph'}
        owners = [{'files': [{'logical': 'own', 'vault_path': 'safe/retained.shadergraph'}]},
                  {'files': [{'logical': 'other', 'vault_path': 'Candidates/One/Sources/old.shadergraph'}]}]
        with self.assertRaisesRegex(ValueError, 'prepared overlay still references'):
            assert_prepared_overlays_do_not_reference_retired(owners, targets)
        owners[1]['files'][0]['vault_path'] = 'safe/retained.shadergraph'
        assert_prepared_overlays_do_not_reference_retired(owners, targets)

    def test_previously_retired_logical_path_is_valid_but_traversal_is_not(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve()
            (vault / 'package').mkdir()
            (vault / 'kept').write_bytes(b'x')
            doc = {'schema':'openrpg.unity-shared-overlay.v1', 'source_root':'package', 'shared_files':1,
                   'files':[{'logical':'missing.bin', 'vault_path':'kept', 'sha256':'a'*64, 'bytes':1}]}
            rows = selected_rows(vault, doc)
            self.assertEqual(rows[0]['old'], 'package/missing.bin')
            self.assertEqual(rows[0]['retained'], 'kept')
            doc['files'][0]['logical'] = '../outside'
            with self.assertRaises(ValueError):
                selected_rows(vault, doc)


if __name__ == '__main__':
    unittest.main()
