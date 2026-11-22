import copy
import unittest
from pathlib import Path

from stage_model_prefab_relinks import replace_prefabs, replace_catalog_pointers


class PrefabRelinkTests(unittest.TestCase):
    def test_scoped_legacy_absolute_prefab_path_relinks_without_changing_other_metadata(self):
        old='normalized/hivemind/native-american-village-urp-varnished3-v1/sources/assets/hivemind/nativeamericanvillage/urp/art/prefabs/sm_plate_02.prefab'
        keep='originals/unity-purchased/hivemind/source-support-remaining-v1/files/ab/a.prefab'
        absolute=Path('F:/OpenRPG_AssetVault')/keep
        item={'source_prefab':str(Path('F:/OpenRPG_AssetVault')/old),'license':'private'}
        mapping={old:{'retained':keep,'absolute':absolute,'sha256':'a'*64}};hits={}
        replace_prefabs(item,mapping,hits)
        self.assertEqual(item['source_prefab'],str(absolute));self.assertEqual(item['license'],'private')
        self.assertEqual(hits,{old:1})
        item['source_prefab']=str(Path('F:/OpenRPG_AssetVault')/old)
        mapping[old]['retained']='other/a.prefab'
        with self.assertRaisesRegex(ValueError,'unsupported unpinned'):
            replace_prefabs(item,mapping,{})

    def test_relinks_only_sha_pinned_schematic_status_preview(self):
        old='normalized/hivemind/status/old.png';new='normalized/hivemind/status/new.png'
        mapping={old:{'retained':new,'absolute':Path('F:/OpenRPG_AssetVault')/new,'sha256':'abc'}}
        provenance={'preview':old,'preview_sha256':'abc',
                    'preview_evidence':{'kind':'schematic_source_status_not_asset_render'}}
        document={'source_support_provenance':provenance};hits={}
        replace_prefabs(document,mapping,hits,Path('F:/OpenRPG_AssetVault/catalog.json'),Path('F:/OpenRPG_AssetVault'))
        self.assertEqual(provenance['preview'],new)
        self.assertEqual(hits,{old:1})
        provenance['preview']=old;provenance['preview_sha256']='wrong'
        with self.assertRaisesRegex(ValueError,'SHA mismatch'):
            replace_prefabs(document,mapping,{})
        provenance['preview_evidence']['kind']='actual_render'
        replace_prefabs(document,mapping,{})
        self.assertEqual(provenance['preview'],old)

    def test_relinks_prefab_and_meta_preserving_other_fields(self):
        mapping = {
            'old/a.prefab': {'retained':'new/a.prefab', 'absolute':Path('F:/OpenRPG_AssetVault/new/a.prefab'), 'sha256':'abc'},
            'old/a.prefab.meta': {'retained':'new/a.prefab.meta', 'absolute':Path('F:/OpenRPG_AssetVault/new/a.prefab.meta'), 'sha256':'def'},
        }
        document = {'source_prefab':{'path':r'F:\OpenRPG_AssetVault\old\a.prefab', 'guid':'123', 'sha256':'abc'},
                    'source_prefab_meta_file':'old/a.prefab.meta', 'source_prefab_meta_sha256':'def',
                    'source_prefab_asset_path':'old/a.prefab', 'names':{'fr':'maison'}}
        hits = {}
        replace_prefabs(document, mapping, hits)
        self.assertEqual(document['source_prefab']['path'], str(mapping['old/a.prefab']['absolute']))
        self.assertEqual(document['source_prefab_meta_file'], 'new/a.prefab.meta')
        self.assertEqual(document['source_prefab_asset_path'], 'old/a.prefab')
        self.assertEqual(document['names'], {'fr':'maison'})
        self.assertEqual(len(hits), 2)

    def test_declared_hash_mismatch_rejected(self):
        row = {'retained':'new/a.prefab', 'absolute':Path('new/a.prefab'), 'sha256':'abc'}
        document = {'source_prefab_file':'old/a.prefab', 'source_prefab_sha256':'wrong'}
        before = copy.deepcopy(document)
        with self.assertRaisesRegex(ValueError, 'SHA mismatch'):
            replace_prefabs(document, {'old/a.prefab':row}, {})
        self.assertEqual(document, before)

    def test_catalog_relative_texture_relink_uses_catalog_directory_and_pin(self):
        vault = Path('F:/OpenRPG_AssetVault')
        catalog = vault / 'normalized/hivemind/source/catalog.json'
        old = 'normalized/hivemind/source/images/rope.png'
        retained = vault / 'normalized/hivemind/other/rope.png'
        row = {'retained': retained.relative_to(vault).as_posix(), 'absolute': retained, 'sha256': 'abc'}
        document = {'source_images': [{'path': 'images/rope.png', 'guid': '123', 'sha256': 'abc', 'channel': 'normal'}]}
        hits = {}
        replace_prefabs(document, {old: row}, hits, catalog, vault)
        self.assertEqual(document['source_images'][0]['path'], str(retained))
        self.assertEqual(document['source_images'][0]['channel'], 'normal')
        self.assertEqual(hits, {old: 1})
        document['source_images'][0].update(path='images/rope.png', sha256='wrong')
        with self.assertRaisesRegex(ValueError, 'SHA mismatch'):
            replace_prefabs(document, {old: row}, {}, catalog, vault)

    def test_nested_catalog_redirect_preserves_original_provenance(self):
        origin = {'path': 'original.json', 'sha256': 'a' * 64}
        item = {'consolidated_variants': [{'original_detail': {
            'source_catalog': 'old.json', 'source_catalog_prefab_origin': copy.deepcopy(origin)}}]}
        replace_catalog_pointers(item, {'old.json': {'old': 'old.json', 'old_sha256': 'b' * 64, 'new': 'new.json'}})
        detail = item['consolidated_variants'][0]['original_detail']
        self.assertEqual(detail['source_catalog'], 'new.json')
        self.assertEqual(detail['source_catalog_prefab_origin'], origin)


if __name__ == '__main__':
    unittest.main()
