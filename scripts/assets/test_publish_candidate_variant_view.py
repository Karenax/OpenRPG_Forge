import contextlib
import json
import tempfile
import unittest
from pathlib import Path

import vault_storage as storage
from publish_candidate_variant_view import publish
from variant_legacy_recipe import build_descriptor_recipe


class Importer:
    @staticmethod
    @contextlib.contextmanager
    def shared_import_lock(_vault):
        yield

    @staticmethod
    def canonical_json(value):
        return json.dumps(value, sort_keys=True).encode()

    @staticmethod
    def atomic_write(path, data):
        path.write_bytes(data)


class PublishCandidateViewTests(unittest.TestCase):
    def test_publishes_pinned_view_and_refuses_tampered_card(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            vault = root / 'vault'
            package = vault / 'candidates/hivemind/example'
            package.mkdir(parents=True)
            (vault / 'metadata').mkdir()
            items = []
            for name in ('main', 'old'):
                model = package / (name + '.glb')
                model.write_bytes(name.encode())
                writer = storage.Packer(vault)
                try:
                    prepared = writer.prepare(model)
                    writer.close_pack()
                    writer.publish(prepared)
                finally:
                    writer.close()
                card = {'id':'demo.'+name,'model_sha256':storage.sha(name.encode())}
                card_path = package / (name + '.json')
                card_path.write_text(json.dumps(card), encoding='utf8')
                item = {'metadata':card,'model_path':model.relative_to(vault).as_posix(),
                        'card_path':card_path.relative_to(vault).as_posix(),
                        'card_sha256':storage.sha(card_path.read_bytes())}
                if name == 'old':
                    item['legacy_recipe'] = build_descriptor_recipe(vault, model, card['model_sha256'])
                items.append(item)
            view = {'schema':'openrpg.candidate-single-version-view.v1','state':'prepared_only',
                    'recipe_validation':{'state':'passed'},'entries':[{'selected':items[0],'historical_aliases':[items[1]]}]}
            path = root / 'view.json'
            path.write_text(json.dumps(view), encoding='utf8')
            self.assertEqual(publish(vault, path, Importer)['state'], 'dry_run_passed')
            self.assertFalse((vault / 'metadata/candidate-variant-views.v1.json').exists())
            self.assertEqual(publish(vault, path, Importer, True)['state'], 'published_no_deletion')
            self.assertTrue((vault / 'metadata/candidate-variant-views.v1.json').is_file())
            (package / 'old.json').write_text('{}', encoding='utf8')
            with self.assertRaisesRegex(ValueError, 'card changed'):
                publish(vault, path, Importer)


if __name__ == '__main__':
    unittest.main()
