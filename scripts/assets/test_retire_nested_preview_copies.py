import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch, MagicMock

from retire_nested_preview_copies import active_audit, normalized_preview_row, sanitize_preserved_delivery, verify_candidate_preview_overlay
import vault_storage as storage


class NestedPreviewAuditTests(unittest.TestCase):
    def test_scoped_overlay_requires_exact_pinned_mapping(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve()
            row = {'old':'candidates/hivemind/pack/images/a.png',
                   'retained':'originals/shared/a.png','sha256':storage.sha(b'image'),'bytes':5}
            retained = vault/row['retained']; retained.parent.mkdir(parents=True); retained.write_bytes(b'image')
            old = vault/row['old']; old.parent.mkdir(parents=True); old.write_bytes(b'image')
            resolver = MagicMock(); resolver.source_root = old.parent
            resolver.entries = {'a.png':(Path(row['retained']),row['sha256'],5)}
            resolver.resolve.return_value = retained
            with (patch('retire_nested_preview_copies.CandidateSharedReader.from_package',
                        side_effect=ValueError('complete candidate package overlay is not published')),
                  patch('retire_nested_preview_copies.configured_resolver',return_value=resolver)):
                verify_candidate_preview_overlay(vault,row)
                resolver.entries = {}
                with self.assertRaisesRegex(ValueError, 'scoped preview overlay differs'):
                    verify_candidate_preview_overlay(vault,row)

    def test_preserved_delivery_requires_exact_overlay(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve()
            catalog = vault/'normalized/hivemind/test-source-graph/catalog.json'
            old = 'normalized/hivemind/test-source-graph/images/05.png'
            kept = 'normalized/hivemind/test-source-graph/images/00.png'
            row = {'old':old,'retained':kept,'sha256':storage.sha(b'image'),'bytes':5}
            item = {'preview':'images/05.png','preview_vault':kept,
                    'delivery_metadata_preserved':{'preview':'images/05.png'},
                    'delivery_manifest_preserved':{'files':[{'path':'images/05.png','sha256':row['sha256'],'bytes':5}]}}
            reader = MagicMock()
            reader.reader.entries = {'images/05.png':(Path(kept),row['sha256'],5)}
            with patch('retire_nested_preview_copies.CandidateSharedReader.from_package',return_value=reader):
                sanitize_preserved_delivery(item,catalog,vault,[row])
            self.assertEqual(item['delivery_manifest_preserved']['files'],[])
            self.assertNotIn('preview',item['delivery_metadata_preserved'])
            bad = {'delivery_manifest_preserved':{'files':[{'path':'images/05.png','sha256':row['sha256'],'bytes':5}]}}
            reader.reader.entries = {}
            with patch('retire_nested_preview_copies.CandidateSharedReader.from_package',return_value=reader):
                with self.assertRaisesRegex(ValueError,'overlay differs'):
                    sanitize_preserved_delivery(bad,catalog,vault,[row])

    def test_normalized_preview_mode_is_confined_to_preview_paths(self):
        row={'old':'normalized/hivemind/a/previews/x.png','retained':'normalized/hivemind/b/previews/x.png'}
        self.assertTrue(normalized_preview_row(row))
        self.assertTrue(normalized_preview_row(dict(row,old='normalized/hivemind/a/variant/previews/x.png')))
        self.assertFalse(normalized_preview_row(dict(row,old='normalized/hivemind/a/models/x.png')))
        self.assertFalse(normalized_preview_row(dict(row,retained='normalized/hivemind/b/../secret.png')))
        self.assertFalse(normalized_preview_row(dict(row,old='candidates/hivemind/a/previews/x.png')))

    def test_shared_preview_is_accepted_but_other_references_are_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            vault = Path(temp).resolve(); (vault/'metadata/revisions').mkdir(parents=True); (vault/'candidate').mkdir()
            image = b'image'; (vault/'candidate/keep.png').write_bytes(image)
            catalog = vault/'candidate/catalog.json'
            document = {'assets':[{'id':'x','preview':'old.png','preview_vault':'candidate/keep.png',
                                    'preview_sha256':storage.sha(image)}]}
            catalog.write_text(json.dumps(document),encoding='utf8')
            details = json.dumps({'assets':[{'id':'main','consolidated_variants':[{'original_detail':
                                  {'id':'x','source_catalog':str(catalog)}}]}]}).encode()
            profiles = b'{"profiles":[]}'
            (vault/'metadata/revisions/details.v1.json').write_bytes(details)
            (vault/'metadata/revisions/profiles.v1.json').write_bytes(profiles)
            source = b'{"assets":[]}'; (vault/'metadata/source.json').write_bytes(source)
            registry = json.dumps({'packs':{'p':{'path':'metadata/revisions','files':
                       {'details.v1.json':storage.sha(details),'profiles.v1.json':storage.sha(profiles)}}}}).encode()
            support = json.dumps({'path':'metadata/source.json','sha256':storage.sha(source)}).encode()
            rows = [{'old':'candidate/old.png'}]
            self.assertEqual(active_audit(vault,registry,support,rows,[vault/'candidate/old-catalog.json']),(1,1))
            document['assets'][0]['other_dependency'] = 'old.png'
            catalog.write_text(json.dumps(document),encoding='utf8')
            with self.assertRaisesRegex(ValueError,'active catalog references'):
                active_audit(vault,registry,support,rows,[vault/'candidate/old-catalog.json'])


if __name__ == '__main__':
    unittest.main()
