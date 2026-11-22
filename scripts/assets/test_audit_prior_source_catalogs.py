import tempfile
import unittest
from pathlib import Path

from audit_prior_source_catalogs import referenced
from retire_relinked_source_copies import contains_reference


class CatalogReferenceTests(unittest.TestCase):
    def test_matches_existing_reference_guard_for_multiple_forms(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            target = 'metadata/asset-source-support-revisions/' + 'a' * 64 + '/source-support.v1.json'
            targets = {target}
            context = root / 'metadata' / 'catalog.json'
            for value in (target, str(root / target), 'asset-source-support-revisions/' + 'a' * 64 + '/source-support.v1.json'):
                doc = {'nested': [value]}
                self.assertEqual(bool(referenced(doc, context, root, targets)),
                                 contains_reference(doc, context, root, targets))
                self.assertTrue(referenced(doc, context, root, targets))
            self.assertFalse(referenced({'path': 'other.json'}, context, root, targets))


if __name__ == '__main__':
    unittest.main()
