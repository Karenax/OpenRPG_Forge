import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import join_workbook_family_profiles as joiner


class ProfileJoinTests(unittest.TestCase):
    def test_exact_pins_missing_and_changed_profiles(self):
        rows = [dict(C='pack', E='Source seule au Vault', K='pack', J='one', Q=''),
                dict(C='pack', E='Variante à convertir', K='pack', J='missing', Q=''),
                dict(C='pack', E='Candidat privé', K='pack', J='one', Q='b' * 64),
                dict(C='pack', E='Source seule à convertir', K='', J='', Q='')]
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp)
            profile_path = vault / 'revision/profiles.v1.json'
            profile_path.parent.mkdir()
            data = json.dumps({'schema_version': 1, 'profiles': [{'external_id': 'one', 'family': 'props',
                'model_content_sha256': 'a' * 64, 'readiness': 'geometry-measured',
                'geometry': {'dimensions_meters': {'x': 1, 'y': 2, 'z': 3}}}]}).encode()
            profile_path.write_bytes(data)
            registry = {'packs': {'pack': {'path': 'revision', 'files': {'profiles.v1.json': joiner.digest(data)}}}}
            registry_path = vault / 'metadata/asset-import-registry.v1.json'
            registry_path.parent.mkdir()
            raw = json.dumps(registry).encode()
            registry_path.write_bytes(raw)
            with mock.patch.object(joiner.workbook, 'read_plan', side_effect=lambda *a, **k: [k['on_open'](r) for r in rows]):
                result = joiner.join('unused', 'a' * 64, vault, hashlib.sha256(raw).hexdigest())
                self.assertEqual(result['pointer_status'], {'historical-hash-differs': 1,
                    'no-pointer': 1, 'profile-matched': 1, 'profile-missing': 1})
                self.assertEqual(result['qualified_skips'], 0)
                self.assertTrue(all(g['physics'] == 'unknown' and g['decision'] == 'blocked' for g in result['groups']))
                profile_path.write_bytes(b'changed')
                with self.assertRaisesRegex(ValueError, 'profile SHA-256'):
                    joiner.join('unused', 'a' * 64, vault, hashlib.sha256(raw).hexdigest())


if __name__ == '__main__':
    unittest.main()
