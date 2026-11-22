import tempfile
import unittest
from pathlib import Path

import compact_prior_source_catalog as compact
import vault_storage as storage


class CatalogArchiveTests(unittest.TestCase):
    def test_round_trip_and_refuse_wrong_hash(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source, archive = root / 'source.json', root / 'out.zip'
            data = b'{"asset":"example"}' * 100
            source.write_bytes(data)
            sha = storage.sha(data)
            compact.create(source, archive, 'metadata/example.json', sha)
            self.assertEqual(compact.validate(archive, sha, 'metadata/example.json'), data)
            with self.assertRaises(ValueError):
                compact.validate(archive, 'a' * 64, 'metadata/example.json')

    def test_restore_never_overwrites_and_reconstructs_exact_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'metadata').mkdir()
            data = b'old catalog'
            source, archive = root / 'source', root / 'metadata/archive.zip'
            source.write_bytes(data)
            compact.create(source, archive, 'metadata/previous.json', storage.sha(data))
            self.assertEqual(compact.restore(root, archive, 'metadata/previous.json', storage.sha(data)), 'restorable')
            self.assertEqual(compact.restore(root, archive, 'metadata/previous.json', storage.sha(data), True), 'restored')
            self.assertEqual((root / 'metadata/previous.json').read_bytes(), data)
            (root / 'metadata/previous.json').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'different bytes'):
                compact.restore(root, archive, 'metadata/previous.json', storage.sha(data), True)


if __name__ == '__main__':
    unittest.main()
