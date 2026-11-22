import unittest
from stage_nested_archive_catalog_relinks import replace_archive_paths, replace_catalog_paths


class NestedArchiveTests(unittest.TestCase):
    def test_archive_relink_preserves_metadata_and_rejects_wrong_sha(self):
        doc={'assets':[{'source_archive':'old/a.zip','source_archive_sha256':'pin','source_archive_bytes':7,'license':'private'}]}
        mapping={'old/a.zip':{'sha256':'pin','bytes':7,'new_absolute':'F:/Vault/new/a.zip','new_relative':'new/a.zip'}}
        hits={};replace_archive_paths(doc,mapping,hits)
        self.assertEqual(doc['assets'][0]['source_archive'],'new/a.zip');self.assertEqual(doc['assets'][0]['license'],'private')
        self.assertEqual(hits,{'pin':1})
        doc['assets'][0]['source_archive']='old/a.zip';doc['assets'][0]['source_archive_sha256']='wrong'
        with self.assertRaisesRegex(ValueError,'SHA'):replace_archive_paths(doc,mapping,{})

    def test_relinks_nested_catalog_without_changing_variant_identity(self):
        doc={'assets':[{'id':'main','consolidated_variants':[{'retired_id':'old','original_detail':{'source_catalog':'F:/old.json','license':'private'}}]}]}
        changed=[];replace_catalog_paths(doc,{'f:/old.json':{'new':'F:/new.json','old':'F:/old.json','old_sha256':'pin'}},changed)
        variant=doc['assets'][0]['consolidated_variants'][0]
        self.assertEqual(variant['original_detail']['source_catalog'],'F:/new.json');self.assertEqual(variant['retired_id'],'old')
        self.assertEqual(variant['original_detail']['license'],'private');self.assertEqual(changed,['F:/old.json'])
        self.assertEqual(variant['original_detail']['source_catalog_archive_origin'],{'path':'F:/old.json','sha256':'pin'})

    def test_work_archive_provenance_requires_matching_sha_and_scope(self):
        mapping={'f:/work/a.unitypackage':{'sha256':'pin','bytes':7,'new_absolute':'F:/Vault/a.unitypackage',
                                           'new_relative':'a.unitypackage','work_archive':True}}
        for field in ('archive_path_nested_source_f','archive_path_original_e'):
            doc={'source_provenance':{field:'F:/work/a.unitypackage','archive_sha256':'pin','license':'private'}}
            hits={};replace_archive_paths(doc,mapping,hits)
            self.assertEqual(doc['source_provenance'][field],'F:/Vault/a.unitypackage')
            self.assertEqual(doc['source_provenance']['license'],'private')
            doc['source_provenance'][field]='F:/work/a.unitypackage';doc['source_provenance']['archive_sha256']='wrong'
            with self.assertRaisesRegex(ValueError,'SHA'):replace_archive_paths(doc,mapping,{})
        doc={'archive_path_original_e':'F:/work/a.unitypackage','archive_sha256':'pin'}
        mapping['f:/work/a.unitypackage'].pop('work_archive')
        replace_archive_paths(doc,mapping,{})
        self.assertEqual(doc['archive_path_original_e'],'F:/work/a.unitypackage')

    def test_variant_pin_is_distinct_from_parent_archive_pin(self):
        mapping={'f:/work/a':{'sha256':'variant','bytes':7,'new_absolute':'F:/Vault/a','new_relative':'a','work_archive':True}}
        for field in ('variant_subpackage_path','variant_subpackage_path_f','archive_path_historical_unresolved'):
            doc={field:'F:/work/a','variant_subpackage_sha256':'variant','archive_sha256':'parent'}
            replace_archive_paths(doc,mapping,{})
            self.assertEqual(doc[field],'F:/Vault/a')
            doc[field]='F:/work/a';doc['variant_subpackage_sha256']='wrong'
            with self.assertRaisesRegex(ValueError,'SHA'):replace_archive_paths(doc,mapping,{})

    def test_preserves_existing_archive_origin(self):
        doc={'source_catalog':'F:/old.json','source_catalog_archive_origin':{'path':'F:/original.json','sha256':'original'}}
        replace_catalog_paths(doc,{'f:/old.json':{'new':'F:/new.json','old':'F:/old.json','old_sha256':'pin'}},[])
        self.assertEqual(doc['source_catalog_archive_origin'],{'path':'F:/original.json','sha256':'original'})


if __name__=='__main__':unittest.main()
