import json
import tempfile
import unittest
from pathlib import Path

import vault_storage as storage
from stage_explicit_identical_source_cards import prepare


class ExplicitSourceCardTests(unittest.TestCase):
    def test_mountain_matches_path_and_lod_not_just_filename(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve();vault=root/'vault';(vault/'metadata').mkdir(parents=True);(vault/'source').mkdir()
            (vault/'source/prefab').write_bytes(b'prefab');(vault/'source/meta').write_bytes(b'meta')
            common={'source_file':'source/prefab','source_sha256':storage.sha(b'prefab'),
                    'source_meta_file':'source/meta','source_meta_sha256':storage.sha(b'meta')}
            left={**common,'id':'hivemind.mountain-ancient-mountain.tree-guid-a-lod1',
                  'pack_id':'hivemind.mountain-ancient-mountain',
                  'source_asset_path':'Assets/HIVEMIND/HDRP/TheMountain/Art/Tree.prefab'}
            right={**common,'id':'hivemind.mountain-ancient-mountain.variant-c6ace77e9bfd4c77.tree-guid-b-lod1',
                   'pack_id':'hivemind.mountain-ancient-mountain.variant-c6ace77e9bfd4c77',
                   'source_asset_path':'Assets/HIVEMIND/TheMountain/Art/Tree.prefab'}
            def write_catalog():
                catalog=json.dumps({'assets':[left,right]}).encode();(vault/'metadata/source.json').write_bytes(catalog)
                pointer=json.dumps({'path':'metadata/source.json','sha256':storage.sha(catalog)}).encode()
                (vault/'metadata/asset-source-support-registry.v1.json').write_bytes(pointer)
                (vault/'metadata/asset-import-registry.v1.json').write_bytes(b'{}')
                (root/'inventory.json').write_text(json.dumps({'source_registry_sha256':storage.sha(pointer),
                    'pairs':[{'hdrp_id':left['id'],'urp_id':right['id']}]}))
            write_catalog();raw,_=prepare(vault,root/'inventory.json')
            self.assertEqual(len(json.loads(raw)['assets']),1)
            right['source_asset_path']=right['source_asset_path'].replace('/Art/','/Other/')
            write_catalog()
            with self.assertRaisesRegex(ValueError,'identity or pack'):
                prepare(vault,root/'inventory.json')

    def test_preserves_details_and_rejects_other_lod(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve();vault=root/'vault';(vault/'metadata').mkdir(parents=True)
            (vault/'source').mkdir()
            (vault/'source/prefab').write_bytes(b'prefab');(vault/'source/meta').write_bytes(b'meta')
            base={'source_file':'source/prefab','source_sha256':storage.sha(b'prefab'),
                  'source_meta_file':'source/meta','source_meta_sha256':storage.sha(b'meta')}
            old={**base,'id':'hivemind.dungeon-builder.prefab-one-lod1','pack_id':'hivemind.dungeon-builder',
                 'preview_sha256':'1'*64,'name':'old'}
            kept={**base,'id':'hivemind.dungeon-builder.variant-0a3b8a177b40ffbb.prefab-one-lod1',
                  'pack_id':'hivemind.dungeon-builder.variant-0a3b8a177b40ffbb','preview_sha256':'2'*64}
            catalog=json.dumps({'assets':[old,kept]}).encode();(vault/'metadata/source.json').write_bytes(catalog)
            pointer=json.dumps({'path':'metadata/source.json','sha256':storage.sha(catalog)}).encode()
            (vault/'metadata/asset-source-support-registry.v1.json').write_bytes(pointer)
            (vault/'metadata/asset-import-registry.v1.json').write_bytes(b'{}')
            inventory=root/'inventory.json'
            pair={'hdrp_id':old['id'],'urp_id':kept['id']}
            inventory.write_text(json.dumps({'source_registry_sha256':storage.sha(pointer),'pairs':[pair]}))
            raw,plan=prepare(vault,inventory)
            alias=json.loads(raw)['assets'][0]['consolidated_sources'][0]
            self.assertEqual(alias['original_detail'],old)
            self.assertTrue(alias['preserve_distinct_preview'])
            self.assertEqual(plan['payloads_verified'],2)
            pair['hdrp_id']=pair['hdrp_id'].replace('lod1','lod2')
            inventory.write_text(json.dumps({'source_registry_sha256':storage.sha(pointer),'pairs':[pair]}))
            with self.assertRaisesRegex(ValueError,'missing card'):
                prepare(vault,inventory)


if __name__=='__main__':unittest.main()
