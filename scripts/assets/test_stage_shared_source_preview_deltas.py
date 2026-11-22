import unittest

from stage_shared_source_preview_deltas import recovery_bases, retarget_documents


class SharedPreviewTests(unittest.TestCase):
    def test_updates_all_source_owners_and_model_aliases_with_recovery(self):
        card = lambda ident: {'id': ident, 'preview': 'old.png', 'preview_sha256': 'oldsha'}
        catalog = {'assets': [dict(card('a'), consolidated_sources=[{
            'retired_id': 'old-a', 'original_detail': card('old-a')}])]}
        docs = {'demo': {'assets': [{'id': 'm', 'consolidated_sources': [
            {'retired_id': 'old-m', 'original_detail': card('old-m')}]}]}}
        mapping = {'old.png': {'old': 'old.png', 'retained': 'new.png', 'old_sha256': 'oldsha',
                               'retained_sha256': 'newsha', 'recipe': {'payload': 'x'}}}
        changed, packs, counts, _ = retarget_documents(catalog, docs, mapping)
        self.assertEqual(counts['old.png'], 3)
        self.assertEqual(changed['assets'][0]['preview'], 'new.png')
        alias = packs['demo']['assets'][0]['consolidated_sources'][0]
        self.assertEqual(alias['original_detail']['preview_sha256'], 'newsha')
        self.assertEqual(alias['original_preview_reconstruction']['original_path'], 'old.png')
        self.assertEqual(catalog['assets'][0]['preview'], 'old.png')
        self.assertIn('new.png', set(recovery_bases(changed)))

    def test_refuses_wrong_original_pin(self):
        catalog = {'assets': [{'id': 'a', 'preview': 'old.png', 'preview_sha256': 'bad'}]}
        mapping = {'old.png': {'old': 'old.png', 'old_sha256': 'expected'}}
        with self.assertRaisesRegex(ValueError, 'pin differs'):
            retarget_documents(catalog, {}, mapping)


if __name__ == '__main__':
    unittest.main()
