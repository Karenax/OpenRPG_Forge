import unittest

from verify_nested_preview_stage import compare


class NestedPreviewDiffTests(unittest.TestCase):
    def test_reports_only_actual_changes(self):
        before = {'assets':[{'id':'a', 'preview':'a.png'}]}
        after = {'assets':[{'id':'a', 'preview':'a.png', 'preview_vault':'shared/a.png'}]}
        self.assertEqual(compare(before, after), [(('assets', 0, 'preview_vault'), None, 'shared/a.png')])

    def test_refuses_removed_keys_and_changed_length(self):
        with self.assertRaisesRegex(ValueError, 'removed'):
            compare({'id':'a'}, {})
        with self.assertRaisesRegex(ValueError, 'length'):
            compare([1], [])


if __name__ == '__main__':
    unittest.main()
