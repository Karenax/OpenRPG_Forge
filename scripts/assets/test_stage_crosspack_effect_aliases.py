import json
import tempfile
import unittest
from pathlib import Path

import vault_storage as storage
from stage_crosspack_effect_aliases import prepare


class CrosspackEffectTests(unittest.TestCase):
    def test_preserves_inherited_aliases_and_distinct_preview(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve(); vault = root/'vault'; (vault/'metadata').mkdir(parents=True)
            (vault/'source').mkdir(); (vault/'source/effect.prefab').write_bytes(b'effect')
            (vault/'source/effect.meta').write_bytes(b'meta')
            base = {'availability':'source_support', 'source_file':'source/effect.prefab',
                    'source_sha256':storage.sha(b'effect'), 'source_meta_file':'source/effect.meta',
                    'source_meta_sha256':storage.sha(b'meta'), 'source_guid':'1'*32,
                    'source_archive_sha256':'2'*64,
                    'source_asset_path':'Assets/Hivemind/URP/PS_Leaves.prefab', 'license':'same'}
            old = dict(base, id='hivemind.z.old', preview_sha256='a'*64)
            historical = dict(base, id='hivemind.z.historical', preview_sha256='a'*64)
            old['consolidated_sources'] = [{'retired_id':historical['id'], 'original_detail':historical}]
            keep = dict(base, id='hivemind.a.keep', preview_sha256='b'*64)
            catalog = json.dumps({'assets':[old,keep]}).encode(); (vault/'metadata/catalog.json').write_bytes(catalog)
            pointer = json.dumps({'path':'metadata/catalog.json','sha256':storage.sha(catalog)}).encode()
            (vault/'metadata/asset-source-support-registry.v1.json').write_bytes(pointer)
            (vault/'metadata/asset-import-registry.v1.json').write_bytes(b'{}')
            leads = {'registry_sha256':storage.sha(pointer), 'groups':[{'sha256':base['source_sha256'],
                     'cards':[{'id':old['id']},{'id':keep['id']}]}]}
            proofs = {'registry_sha256':storage.sha(pointer), 'cards':[{'id':c['id'], 'guid':c['source_guid'],
                      'archive_sha256':c['source_archive_sha256'],
                      'asset_matches':[{'source_path':c['source_asset_path'],'sha256':c['source_sha256']}],
                      'meta_matches':[{'source_path':c['source_asset_path'],'sha256':c['source_meta_sha256']}]}
                      for c in (old,keep)]}
            lead_path=root/'leads.json';proof_path=root/'proof.json'
            lead_path.write_text(json.dumps(leads));proof_path.write_text(json.dumps(proofs))
            raw, plan = prepare(vault, lead_path, proof_path)
            assets=json.loads(raw)['assets'];self.assertEqual(len(assets),1)
            aliases={a['retired_id']:a for a in assets[0]['consolidated_sources']}
            self.assertEqual(set(aliases),{old['id'],historical['id']})
            self.assertNotIn('consolidated_sources',aliases[old['id']]['original_detail'])
            self.assertEqual(aliases[historical['id']]['original_detail'],historical)
            self.assertTrue(all(a['preserve_distinct_preview'] for a in aliases.values()))
            self.assertEqual(len(plan['pairs']),1)
            proofs['cards'][0]['meta_matches']=[];proof_path.write_text(json.dumps(proofs))
            with self.assertRaisesRegex(ValueError,'provenance'):
                prepare(vault, lead_path, proof_path)
            proofs['cards'][0]['meta_matches']=[{'source_path':old['source_asset_path'],'sha256':'f'*64}]
            proof_path.write_text(json.dumps(proofs))
            with self.assertRaisesRegex(ValueError,'provenance'):
                prepare(vault, lead_path, proof_path)


if __name__ == '__main__':
    unittest.main()
