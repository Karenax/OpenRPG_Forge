import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from restore_unregistered_profile_copy import restore


class RestoreProfileTests(unittest.TestCase):
    def test_restore_and_reject_changed_payload(self):
        with tempfile.TemporaryDirectory() as tmp:
            vault = Path(tmp).resolve()
            (vault / '.forge-storage').mkdir()
            prefix = 'metadata/asset-import-revisions/example.pack/'
            old = prefix + 'a'*64 + '/profiles.v1.json'
            kept = prefix + 'b'*64 + '/profiles.v1.json'
            (vault / old).parent.mkdir(parents=True)
            (vault / kept).parent.mkdir(parents=True)
            payload = b'{"profiles": []}\n'
            (vault / kept).write_bytes(payload)
            receipt = vault/'metadata'/'receipt.json'
            receipt.write_text(json.dumps({'rows':[{'old':old,'retained':kept,
                'sha256':hashlib.sha256(payload).hexdigest(),'bytes':len(payload)}]}),encoding='utf8')
            self.assertEqual(restore(vault,receipt,old)['state'], 'restorable')
            (vault/kept).write_bytes(b'changed')
            with self.assertRaises(ValueError):
                restore(vault,receipt,old)
            (vault/kept).write_bytes(payload)
            self.assertEqual(restore(vault,receipt,old,True)['state'], 'restored')
            self.assertEqual((vault/old).read_bytes(),payload)
            self.assertEqual(restore(vault,receipt,old)['state'], 'already_present')


if __name__ == '__main__':
    unittest.main()
