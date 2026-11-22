import json
import tempfile
import unittest
from pathlib import Path

import vault_storage as storage
from build_candidate_variant_view import build
from resolve_candidate_variant_view import export


class CandidateVariantViewTests(unittest.TestCase):
    def test_preserves_alias_and_rejects_changed_model(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            vault = root / 'vault'
            cards = []
            for name, ident in [('main', 'pack.asset'), ('variant', 'pack.variant-12345678.asset')]:
                pkg = vault / 'candidates' / 'hivemind' / name
                (pkg / 'cards').mkdir(parents=True)
                (pkg / 'models').mkdir()
                model = name.encode()
                (pkg / 'models/a.glb').write_bytes(model)
                card = {'id':ident, 'model':'models/a.glb', 'model_sha256':storage.sha(model), 'license':'test'}
                (pkg / 'cards/a.json').write_text(json.dumps(card), encoding='utf8')
                cards.append({'id':ident,'package':name,'model':'models/a.glb',
                              'card':f'candidates/hivemind/{name}/cards/a.json'})
            inv = root / 'inventory.json'
            inv.write_text(json.dumps({'state':'inventory_only','errors':[], 'groups':[{'cards':cards}]}), encoding='utf8')
            view = build(vault, inv)
            self.assertEqual(len(view['entries']), 1)
            self.assertEqual(view['entries'][0]['historical_aliases'][0]['metadata']['license'], 'test')
            view_path = root / 'view.json'
            view_path.write_text(json.dumps(view), encoding='utf8')
            output = root / 'chosen.glb'
            result = export(vault, view_path, cards[1]['id'], output, root)
            self.assertEqual(output.read_bytes(), b'main')
            self.assertFalse(result['historical_variant_bytes_preserved_by_export'])
            with self.assertRaisesRegex(ValueError, 'new direct'):
                export(vault, view_path, cards[0]['id'], output, root)
            self.assertEqual(output.read_bytes(), b'main')
            (vault / 'candidates/hivemind/variant/models/a.glb').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'SHA differs'):
                build(vault, inv)


if __name__ == '__main__':
    unittest.main()
