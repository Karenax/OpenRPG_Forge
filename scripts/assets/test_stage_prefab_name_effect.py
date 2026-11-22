import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from stage_prefab_name_effect import OLD, KEEP, prepare


class PrefabNameStageTests(unittest.TestCase):
    def test_preserves_original_sources_and_historical_alias(self):
        with tempfile.TemporaryDirectory() as tmp:
            vault=Path(tmp).resolve();(vault/'metadata').mkdir();(vault/'source').mkdir()
            a=b'GameObject:\n  m_Name: Fire\n';b=b'GameObject:\n  m_Name: Smoke\n'
            (vault/'source/a.prefab').write_bytes(a);(vault/'source/b.prefab').write_bytes(b)
            common={'availability':'source_support','license':'same','source_guid':'a'*32,
                    'source_meta_sha256':'b'*64}
            keep={**common,'id':KEEP,'source_file':'source/a.prefab','source_asset_path':'Assets/Fire.prefab',
                  'source_sha256':hashlib.sha256(a).hexdigest()}
            old={**common,'id':OLD,'source_file':'source/b.prefab','source_asset_path':'Assets/Smoke.prefab',
                 'source_sha256':hashlib.sha256(b).hexdigest()}
            prior={**old,'id':'hivemind.witch-house.historical'}
            old['consolidated_sources']=[{'retired_id':prior['id'],'original_detail':prior}]
            catalog={'assets':[keep,old]};raw=json.dumps(catalog).encode()
            sp=vault/'metadata/source';mp=vault/'metadata/model';sp.write_bytes(b'source');mp.write_bytes(b'model')
            state={'catalog':catalog,'catalog_raw':raw,'model_ids':set(),'support_registry_path':sp,
                   'support_registry_raw':b'source','asset_registry_path':mp,'asset_registry_raw':b'model'}
            def verify(left,right,root):
                assert (root/left['source_file']).is_file() and (root/right['source_file']).is_file()
            adapter=SimpleNamespace(__file__=__file__,load_state=lambda _:state,
                    validate_prefab_root_name_variant=verify,source_alias_ids=lambda *_:set())
            result,plan=prepare(vault,adapter);assets=json.loads(result)['assets'];self.assertEqual(len(assets),1)
            aliases={x['retired_id']:x for x in assets[0]['consolidated_sources']}
            self.assertEqual(set(aliases),{OLD,prior['id']});self.assertEqual(plan['inherited_aliases'],1)
            self.assertEqual(aliases[prior['id']]['original_detail'],prior)
            self.assertEqual(aliases[OLD]['original_detail']['source_sha256'],old['source_sha256'])
            self.assertTrue(all(x['source_variation']=={'kind':'prefab_root_name_only'} for x in aliases.values()))
            (vault/'source/b.prefab').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError,'source SHA'):
                prepare(vault,adapter)


if __name__=='__main__':
    unittest.main()
