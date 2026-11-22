import unittest

from retire_shared_source_preview_deltas import check_recovery_references


class RecoveryReferenceTests(unittest.TestCase):
    def test_checks_each_source_and_model_reference(self):
        row = {'old': 'old.png', 'retained': 'new.png', 'retained_sha256': 'newsha', 'recipe': {'x': 1}}
        recovery = {'original_path': 'old.png', 'base_path': 'new.png', 'recipe': {'x': 1}}
        card = {'preview': 'new.png', 'preview_sha256': 'newsha'}
        catalog = {'assets': [dict(card, id='source', preview_reconstruction_history=[recovery])]}
        docs = {'pack': {'assets': [{'id': 'model', 'consolidated_sources': [
            {'original_detail': dict(card), 'original_preview_reconstruction': recovery}]}]}}
        plan = {'rows': [row], 'reference_counts': {'old.png': 2}}
        check_recovery_references(catalog, docs, plan)
        docs['pack']['assets'][0]['consolidated_sources'][0]['original_detail']['preview_sha256'] = 'wrong'
        with self.assertRaisesRegex(ValueError, 'metadata differs'):
            check_recovery_references(catalog, docs, plan)


if __name__ == '__main__':
    unittest.main()
