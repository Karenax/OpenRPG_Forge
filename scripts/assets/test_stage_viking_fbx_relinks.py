import unittest
from pathlib import Path
from stage_viking_fbx_relinks import replace_source_paths,replace_catalog_paths


class VikingRelinkTests(unittest.TestCase):
    def test_work_prefab_relink_checks_guid_and_sha(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old='F:/OpenRPG_ImportWork/hivemind-run/old/item.prefab';new='F:/OpenRPG_ImportWork/hivemind-run/new/item.prefab'
        row={'old':old,'retained':new,'sha256':'a'*64,'guid':'b'*32,'work_fbx':True}
        record={'source_prefab':{'path':old,'guid':'b'*32,'sha256':'a'*64},'id':'kept'};hits={}
        replace_source_paths(record,doc,vault,{old.casefold():row},hits)
        self.assertEqual(record['source_prefab'],{'path':new,'guid':'b'*32,'sha256':'a'*64});self.assertEqual(hits,{old.casefold():1})
        record['source_prefab'].update(path=old,guid='c'*32)
        with self.assertRaisesRegex(ValueError,'source metadata or SHA differs'):
            replace_source_paths(record,doc,vault,{old.casefold():row},{})

    def test_work_fbx_relink_requires_matching_guid_and_sha(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old='F:/OpenRPG_ImportWork/hivemind-run/old/model.fbx'
        retained='F:/OpenRPG_ImportWork/hivemind-run/new/model.fbx'
        key=old.casefold();row={'old':old,'retained':retained,'sha256':'a'*64,'guid':'b'*32,'work_fbx':True}
        record={'path':old,'sha256':'a'*64,'guid':'b'*32,'mesh_name':'kept'}
        hits={};replace_source_paths({'source_fbx':[record]},doc,vault,{key:row},hits)
        self.assertEqual(record['path'],retained);self.assertEqual(record['mesh_name'],'kept');self.assertEqual(hits,{key:1})
        for field in ('guid','sha256'):
            bad={'path':old,'sha256':'a'*64,'guid':'b'*32};bad[field]='c'*len(bad[field])
            with self.assertRaisesRegex(ValueError,'source metadata or SHA differs'):
                replace_source_paths(bad,doc,vault,{key:row},{})

    def test_embedded_pixel_evidence_relink_is_exact(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old=str(vault/'normalized/pack/evidence/pixels.json').replace('\\','/').casefold()
        retained=str(vault/'normalized/other/pixels.json');mapping={old:{'old':old,'retained':retained}}
        record={'embedded_pixel_evidence':'evidence/pixels.json','id':'unchanged'};hits={}
        replace_source_paths(record,doc,vault,mapping,hits)
        self.assertEqual(record,{'embedded_pixel_evidence':retained,'id':'unchanged'});self.assertEqual(hits,{old:1})

    def test_source_witness_relink_requires_sha_and_preserves_pin(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old=str(vault/'normalized/pack/provenance/source.json').replace('\\','/').casefold()
        retained=str(vault/'normalized/other/source.json');mapping={old:{'old':old,'retained':retained,'sha256':'a'*64}}
        record={'source_manifest':'provenance/source.json','source_manifest_sha256':'a'*64,'other':'kept'};hits={}
        replace_source_paths(record,doc,vault,mapping,hits)
        self.assertEqual(record,{'source_manifest':retained,'source_manifest_sha256':'a'*64,'other':'kept'});self.assertEqual(hits,{old:1})
        record['source_manifest']='provenance/source.json';record['source_manifest_sha256']='bad'
        with self.assertRaisesRegex(ValueError,'witness SHA differs'):replace_source_paths(record,doc,vault,mapping,{})

    def test_direct_fbx_relink_preserves_other_fields(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old=str(vault/'normalized/pack/sources/model.fbx')
        key=old.replace('\\','/').casefold()
        retained=str(vault/'normalized/other/model.fbx')
        record={'source_fbx':old,'source_prefab':'original.prefab','id':'asset-1'}
        hits={};replace_source_paths(record,doc,vault,{key:{'retained':retained}},hits)
        self.assertEqual(record,{'source_fbx':retained,'source_prefab':'original.prefab','id':'asset-1'})
        self.assertEqual(hits,{key:1})

    def test_metadata_relink_preserves_guid_and_model_path(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old=str(vault/'normalized/pack/sources/meta.fbx').replace('\\','/').casefold()
        mapping={old:{'old':old,'retained':str(vault/'normalized/other/meta.fbx'),'sha256':'a'*64,'bytes':20}}
        record={'path':'sources/model.fbx','sha256':'c'*64,'meta_path':'sources/meta.fbx','meta_guid':'b'*32,'meta_sha256':'a'*64}
        hits={};replace_source_paths(record,doc,vault,mapping,hits)
        self.assertEqual(record['meta_path'],mapping[old]['retained']);self.assertEqual(record['path'],'sources/model.fbx');self.assertEqual(record['meta_guid'],'b'*32);self.assertEqual(hits,{old:1})
        record['meta_path']='sources/meta.fbx';record['meta_sha256']='wrong'
        with self.assertRaisesRegex(ValueError,'metadata GUID or SHA'):replace_source_paths(record,doc,vault,mapping,{})

    def test_image_metadata_relink_preserves_texture_guid(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old=str(vault/'normalized/pack/sources/meta.png').replace('\\','/').casefold()
        mapping={old:{'old':old,'retained':str(vault/'normalized/other/meta.png'),'sha256':'a'*64,'bytes':20}}
        record={'path':'sources/image.png','sha256':'c'*64,'meta_path':'sources/meta.png','guid':'b'*32,'meta_sha256':'a'*64}
        replace_source_paths(record,doc,vault,mapping,{})
        self.assertEqual(record['meta_path'],mapping[old]['retained']);self.assertEqual(record['path'],'sources/image.png');self.assertEqual(record['guid'],'b'*32)

    def test_json_witness_and_audit_report_retarget_without_changing_pins(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old=str(vault/'normalized/pack/evidence/witness.json').replace('\\','/').casefold()
        row={'old':old,'retained':str(vault/'normalized/other/witness.json'),'sha256':'a'*64,'bytes':20}
        record={'path':'evidence/witness.json','sha256':'a'*64,'bytes':20}
        document={'witness':record,'audit_report':'evidence/witness.json'};hits={}
        replace_source_paths(document,doc,vault,{old:row},hits)
        self.assertEqual(record,{'path':row['retained'],'sha256':'a'*64,'bytes':20})
        self.assertEqual(document['audit_report'],row['retained'])
        self.assertEqual(hits,{old:2})

    def test_unified_preview_keeps_origin_and_redirects_both_catalogs(self):
        base='F:\\vault\\catalog.json';preview='F:\\vault\\openrpg-preview-old.json'
        target='F:\\vault\\openrpg-preview-new.json';origin={'path':base,'sha256':'a'*64}
        catalogs={p.casefold():{'old':p,'new':target,'old_sha256':'a'*64} for p in (base,preview)}
        cards=[{'source_catalog':base},{'source_catalog':preview,'source_catalog_preview_origin':origin}]
        changed=[];replace_catalog_paths(cards,catalogs,changed,unified_origin=origin)
        for card in cards:
            self.assertEqual(card['source_catalog'],target)
            self.assertEqual(card['source_catalog_preview_origin'],origin)
            self.assertNotIn('source_catalog_prefab_origin',card)
        self.assertEqual(changed,[base,preview])
        with self.assertRaisesRegex(ValueError,'preview origin differs'):
            replace_catalog_paths({'source_catalog':preview,'source_catalog_preview_origin':{'path':'other','sha256':'b'*64}},catalogs,[],unified_origin=origin)

    def test_preview_origin_requires_compatible_redirect_chain(self):
        old='F:\\vault\\openrpg-preview-test.json';new='F:\\vault\\openrpg-prefab-test.json'
        catalogs={old.casefold():{'old':old,'new':new,'old_sha256':'a'*64}}
        doc={'source_catalog':old,'source_catalog_preview_origin':{'path':'F:\\vault\\catalog.json','sha256':'b'*64}}
        with self.assertRaisesRegex(ValueError,'preview catalog redirect requires compatible chain'):
            replace_catalog_paths(doc,catalogs,[])
        self.assertEqual(doc['source_catalog'],old)

    def test_preserved_source_mapping_keeps_original_key(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old=str(vault/'normalized/pack/sources/image.png').replace('\\','/').casefold()
        mapping={old:{'retained':str(vault/'normalized/other/image.png'),'sha256':'a'*64}}
        obj={'preserved_source_files':{'original/unity/image.png':'sources/image.png'}}
        hits={};replace_source_paths(obj,doc,vault,mapping,hits)
        self.assertEqual(obj['preserved_source_files']['original/unity/image.png'],mapping[old]['retained'])
        self.assertEqual(hits,{old:1})

    def test_image_record_without_kind_keeps_guid_and_meta(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/pack/catalog.json'
        old=str(vault/'normalized/pack/sources/a.png').replace('\\','/').casefold()
        mapping={old:{'old':old,'retained':str(vault/'normalized/other/a.png'),'sha256':'a'*64,'bytes':10}}
        record={'path':'sources/a.png','sha256':'a'*64,'bytes':10,'guid':'b'*32,
                'meta_path':'sources/a.png.meta','meta_sha256':'c'*64}
        replace_source_paths(record,doc,vault,mapping,{})
        self.assertEqual(record['path'],mapping[old]['retained'])
        self.assertEqual(record['guid'],'b'*32)
        self.assertEqual(record['meta_sha256'],'c'*64)
        record['path']='sources/a.png';record['guid']='bad'
        with self.assertRaisesRegex(ValueError,'SHA differs'):
            replace_source_paths(record,doc,vault,mapping,{})

    def test_relinks_only_matching_pinned_asset_and_retains_metadata(self):
        vault=Path('F:/OpenRPG_AssetVault');doc=vault/'normalized/hivemind/pack/catalog.json'
        old=str(vault/'normalized/hivemind/pack/sources/a.fbx').replace('\\','/').casefold()
        mapping={old:{'retained':str(vault/'normalized/hivemind/other/a.fbx'),'sha256':'a'*64}}
        obj={'source_fbx':[{'path':'sources/a.fbx','sha256':'a'*64,'source_kind':'asset','fileID':42}]}
        hits={};replace_source_paths(obj,doc,vault,mapping,hits)
        self.assertEqual(obj['source_fbx'][0]['path'],mapping[old]['retained'])
        self.assertEqual(obj['source_fbx'][0]['fileID'],42)
        self.assertEqual(hits,{old:1})
        with self.assertRaisesRegex(ValueError,'SHA differs'):
            replace_source_paths({'path':'sources/a.fbx','sha256':'wrong','source_kind':'asset'},doc,vault,mapping,{})

    def test_nested_catalog_redirect_preserves_prior_record(self):
        old='F:\\vault\\catalog.json';new='F:\\vault\\openrpg-prefab-test.json'
        catalogs={old.casefold():{'old':old,'new':new,'old_sha256':'a'*64}}
        doc={'consolidated_variants':[{'original_detail':{'source_catalog':old}}]};changed=[]
        replace_catalog_paths(doc,catalogs,changed)
        record=doc['consolidated_variants'][0]['original_detail']
        self.assertEqual(record['source_catalog'],new)
        self.assertEqual(record['source_catalog_prefab_origin'],{'path':old,'sha256':'a'*64})
        self.assertEqual(changed,[old])

    def test_nested_source_fbx_follows_its_catalog_root(self):
        vault=Path('F:/OpenRPG_AssetVault');old=str(vault/'normalized/pack/catalog.json')
        candidate=str(vault/'normalized/pack/sources/a.fbx').replace('\\','/').casefold()
        mapping={candidate:{'retained':str(vault/'normalized/other/a.fbx'),'sha256':'a'*64}}
        catalogs={old.casefold():{'old':old,'new':str(vault/'normalized/pack/new.json'),'old_sha256':'b'*64}}
        doc={'original_detail':{'source_catalog':old,'source_fbx':[{'path':'sources/a.fbx',
             'sha256':'a'*64,'source_kind':'asset'}]}}
        changed=[];hits={};replace_catalog_paths(doc,catalogs,changed,vault,mapping,hits)
        self.assertEqual(doc['original_detail']['source_fbx'][0]['path'],mapping[candidate]['retained'])
        self.assertEqual(hits,{candidate:1})


if __name__=='__main__':unittest.main()
