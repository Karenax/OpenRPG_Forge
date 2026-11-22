import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from stage_distinct_guid_effect import OLD, KEEP, prepare


class DistinctGuidStageTests(unittest.TestCase):
    def test_preserves_both_metadata_and_flattens_inherited_alias(self):
        with tempfile.TemporaryDirectory() as tmp:
            v = Path(tmp).resolve(); (v/'metadata').mkdir(); (v/'source').mkdir()
            shared = b'effect'; (v/'source/effect.prefab').write_bytes(shared)
            a, b = 'a'*32, 'b'*32
            ma = f'fileFormatVersion: 2\nguid: {a}\nPrefabImporter:\n'.encode()
            mb = f'fileFormatVersion: 2\nguid: {b}\nPrefabImporter:\n'.encode()
            (v/'source/a.meta').write_bytes(ma); (v/'source/b.meta').write_bytes(mb)
            common = {'availability':'source_support','license':'same','source_file':'source/effect.prefab',
                      'source_sha256':hashlib.sha256(shared).hexdigest()}
            keep = {**common,'id':KEEP,'source_guid':a,'source_meta_file':'source/a.meta',
                    'source_meta_sha256':hashlib.sha256(ma).hexdigest()}
            old = {**common,'id':OLD,'source_guid':b,'source_meta_file':'source/b.meta',
                   'source_meta_sha256':hashlib.sha256(mb).hexdigest()}
            prior = {**old,'id':'hivemind.witch-house.historical'}
            old['consolidated_sources']=[{'retired_id':prior['id'],'original_detail':prior}]
            catalog={'assets':[keep,old]}; catalog_raw=json.dumps(catalog).encode()
            source_ptr=v/'metadata/source-registry.json';model_ptr=v/'metadata/model-registry.json'
            source_ptr.write_bytes(b'source');model_ptr.write_bytes(b'model')
            state={'catalog':catalog,'catalog_raw':catalog_raw,'model_ids':set(),
                   'support_registry_path':source_ptr,'support_registry_raw':b'source',
                   'asset_registry_path':model_ptr,'asset_registry_raw':b'model'}
            def verify_metadata(left,right,vault):
                for item in (left,right):
                    if hashlib.sha256((vault/item['source_meta_file']).read_bytes()).hexdigest() != item['source_meta_sha256']:
                        raise ValueError('metadata SHA')
            adapter=SimpleNamespace(__file__=__file__,load_state=lambda _:state,
                    validate_distinct_guid_variant=verify_metadata,source_alias_ids=lambda *_:set())
            raw,plan=prepare(v,adapter);assets=json.loads(raw)['assets']
            self.assertEqual(len(assets),1);self.assertEqual(plan['inherited_aliases'],1)
            aliases={x['retired_id']:x for x in assets[0]['consolidated_sources']}
            self.assertEqual(set(aliases),{OLD,prior['id']})
            self.assertEqual(aliases[prior['id']]['original_detail'],prior)
            self.assertEqual(aliases[OLD]['original_detail']['source_guid'],b)
            self.assertTrue(all(a['source_variation']=={'kind':'shared_source_distinct_guid'} for a in aliases.values()))
            (v/'source/b.meta').write_bytes(mb.replace(b'PrefabImporter',b'OtherImporter'))
            with self.assertRaisesRegex(ValueError,'metadata SHA'):
                prepare(v,adapter)


if __name__=='__main__':
    unittest.main()
