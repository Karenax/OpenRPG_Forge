import contextlib
import json
import tempfile
import unittest
from pathlib import Path

import publish_assets
import vault_storage as storage


class ConsolidatedGuardTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.vault = Path(self.temp.name).resolve()
        (self.vault/'metadata').mkdir()
        (self.vault/'pack').mkdir()
        self.stage = self.vault/'stage'
        self.stage.mkdir()
        self.alias = {'retired_id':'old', 'retired_model_sha256':'a'*64}
        self.current = {'pack_id':'pack', 'assets':[{'id':'keep', 'consolidated_variants':[self.alias]}]}
        detail = json.dumps(self.current).encode()
        (self.vault/'pack/details.v1.json').write_bytes(detail)
        registry = json.dumps({'packs':{'pack':{'path':'pack','files':{'details.v1.json':storage.sha(detail)}}}}).encode()
        (self.vault/'metadata/asset-import-registry.v1.json').write_bytes(registry)
        self.registry_sha = storage.sha(registry)

    def stage_doc(self, assets):
        detail = json.dumps({'pack_id':'pack','assets':assets}).encode()
        (self.stage/'details.v1.json').write_bytes(detail)
        (self.stage/'plan.json').write_text(json.dumps({'pack_id':'pack','expected_registry_sha256':self.registry_sha,
                                                        'files':{'details.v1.json':storage.sha(detail)}}))

    def test_preserving_alias_succeeds(self):
        self.stage_doc(self.current['assets'] + [{'id':'fresh'}])
        self.assertEqual(publish_assets.check_consolidated_identities(self.vault,self.stage)['historical_ids'],1)

    def test_reintroducing_retired_id_is_rejected(self):
        self.stage_doc(self.current['assets'] + [{'id':'old'}])
        with self.assertRaisesRegex(ValueError,'recreate or duplicate'):
            publish_assets.check_consolidated_identities(self.vault,self.stage)

    def test_dropping_or_changing_alias_is_rejected(self):
        for assets in ([{'id':'keep'}], [], [{'id':'keep','consolidated_variants':[{'retired_id':'old'}]}]):
            self.stage_doc(assets)
            with self.assertRaisesRegex(ValueError,'discard consolidated'):
                publish_assets.check_consolidated_identities(self.vault,self.stage)

    def test_stale_registry_is_rejected(self):
        self.stage_doc(self.current['assets'])
        (self.vault/'metadata/asset-import-registry.v1.json').write_text('{}')
        with self.assertRaisesRegex(ValueError,'Registry changed'):
            publish_assets.check_consolidated_identities(self.vault,self.stage)

    def test_incomplete_registry_never_counts_as_an_applied_stage(self):
        self.stage_doc(self.current['assets'])
        registry = self.vault / 'metadata/asset-import-registry.v1.json'
        for invalid in ([], {'packs': None}, {'packs': {'pack': []}},
                        {'packs': {'pack': {'files': {}}}}):
            with self.subTest(invalid=invalid):
                before = json.dumps(invalid).encode()
                registry.write_bytes(before)
                with self.assertRaisesRegex(ValueError, 'Registry changed'):
                    publish_assets.check_consolidated_identities(self.vault, self.stage)
                self.assertEqual(registry.read_bytes(), before)

    def test_pinned_registry_still_requires_readable_active_entries(self):
        registry = self.vault / 'metadata/asset-import-registry.v1.json'
        before = json.dumps({'packs': {'other': {'path': 'pack'}}}).encode()
        registry.write_bytes(before)
        self.registry_sha = storage.sha(before)
        self.stage_doc(self.current['assets'])
        with self.assertRaisesRegex(ValueError, 'Invalid active registry entry for other'):
            publish_assets.check_consolidated_identities(self.vault, self.stage)
        self.assertEqual(registry.read_bytes(), before)


    def studio_stage(self, ids):
        path = self.vault / 'catalog.json'
        path.write_text(json.dumps({'id':'pack','license':'LicenseRef-Test','assets':[{'id':i} for i in ids]}))
        self.stage_doc([{'id':i, 'source_catalog':str(path), 'license':'LicenseRef-Test',
                         'private_only':True, 'readiness':{'geometry_measured':True,
                         'placement_qualified':False, 'runtime_qualified':False, 'full_import':False}}
                        for i in ids])
        profiles = json.dumps({'profiles':[{'external_id':i} for i in ids]}).encode()
        (self.stage/'profiles.v1.json').write_bytes(profiles)
        plan = json.loads((self.stage/'plan.json').read_bytes())
        plan['files']['profiles.v1.json'] = storage.sha(profiles)
        (self.stage/'plan.json').write_text(json.dumps(plan))
        return path

    def inspect_stage(self):
        with contextlib.ExitStack() as locks:
            publish_assets.check_studio_stage(self.vault, self.stage, locks)

    def rewrite_cards(self, change):
        cards = self.stage / 'details.v1.json'
        doc = json.loads(cards.read_bytes())
        change(doc['assets'])
        cards.write_text(json.dumps(doc))
        plan = json.loads((self.stage/'plan.json').read_bytes())
        plan['files'][cards.name] = storage.sha(cards.read_bytes())
        (self.stage/'plan.json').write_text(json.dumps(plan))

    def test_rights_and_geometry_cannot_be_granted_by_repinning_metadata(self):
        for key, value, reason in [('license',None,'licence'), ('license','CC0-1.0','licence'),
                                   ('private_only',False,'distribution'), ('readiness',{},'geometry')]:
            with self.subTest(key=key):
                self.studio_stage(['pack.sword'])
                self.rewrite_cards(lambda rows: rows[0].update({key:value}))
                with self.assertRaisesRegex(ValueError, reason):
                    self.inspect_stage()
        registry = self.vault / 'metadata/asset-import-registry.v1.json'
        self.assertEqual(storage.sha(registry.read_bytes()), self.registry_sha)

    def test_metadata_import_cannot_attest_placement_or_runtime(self):
        for claim in ('placement_qualified', 'runtime_qualified', 'full_import'):
            with self.subTest(claim=claim):
                self.studio_stage(['pack.sword'])
                self.rewrite_cards(lambda rows: rows[0]['readiness'].update({claim:True}))
                with self.assertRaisesRegex(ValueError, 'cannot attest ' + claim):
                    self.inspect_stage()

    def test_preexisting_attested_entry_does_not_authorize_its_neighbour(self):
        self.studio_stage(['pack.sword','pack.second'])
        self.rewrite_cards(lambda rows: rows[0]['readiness'].update(placement_qualified=True))
        plan = json.loads((self.stage/'plan.json').read_bytes())
        plan['merge'] = {'measured_asset_ids':['pack.second']}
        (self.stage/'plan.json').write_text(json.dumps(plan))
        self.inspect_stage()
        self.rewrite_cards(lambda rows: rows[1]['readiness'].update(placement_qualified=True))
        with self.assertRaisesRegex(ValueError, 'cannot attest placement_qualified'):
            self.inspect_stage()

    def test_namespace_rejected_before_activation(self):
        self.studio_stage(['other.sword'])
        with self.assertRaisesRegex(ValueError, 'Invalid or duplicate Studio identity'):
            self.inspect_stage()

    def test_missing_retained_catalogue_row_blocks_activation(self):
        path = self.studio_stage(['pack.sword', 'pack.second'])
        self.inspect_stage()
        path.write_text(json.dumps({'id':'pack','assets':[{'id':'pack.second'}]}))
        with self.assertRaisesRegex(ValueError, 'missing from Studio source catalogue: pack.sword'):
            self.inspect_stage()
        registry = self.vault / 'metadata/asset-import-registry.v1.json'
        self.assertEqual(storage.sha(registry.read_bytes()), self.registry_sha)

    def test_incomplete_profiles_cannot_be_activated_even_when_repinned(self):
        self.studio_stage(['pack.sword'])
        path = self.stage / 'profiles.v1.json'
        path.write_text('{"profiles":[]}')
        with self.assertRaisesRegex(ValueError, 'Publication stage SHA differs'):
            self.inspect_stage()
        plan = json.loads((self.stage/'plan.json').read_bytes())
        plan['files']['profiles.v1.json'] = storage.sha(path.read_bytes())
        (self.stage/'plan.json').write_text(json.dumps(plan))
        with self.assertRaisesRegex(ValueError, 'Studio profile set differs'):
            self.inspect_stage()


if __name__ == '__main__':
    unittest.main()
