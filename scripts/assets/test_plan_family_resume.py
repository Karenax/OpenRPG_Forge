"""Synthetic integration tests for the read-only family resume planner."""
import copy
import json
from pathlib import Path
import unittest

import coexistence_preflight as check
import plan_family_resume as planner
import test_coexistence_preflight as fixture
import test_prepare_variant_metadata_transition as variant_fixture
import prepare_variant_metadata_transition as variant


class FamilyResumeTests(unittest.TestCase):
    def setUp(self):
        fixture.CoexistencePreflightTests.setUp(self)
        self.batch = {'schema': planner.BATCH_SCHEMA, 'candidates': []}
        for label in ('qualified', 'pending', 'missing'):
            plan = copy.deepcopy(self.plan)
            plan['proposed_id'] = 'test.pack.' + label
            for kind in ('prefab', 'fbx', 'material'):
                path = self.work / f'{label}-{kind}.bin'
                fixture.write(path, Path(plan['source'][kind + '_path']).read_bytes())
                plan['source'][kind + '_path'] = str(path)
            for lod in plan['lods']:
                path = self.work / f"{label}-{lod['level']}.glb"
                fixture.write(path, Path(lod['candidate_path']).read_bytes())
                lod['candidate_path'] = str(path)
            if label == 'missing':
                plan['source']['material_path'] = str(self.work / 'absent-material.bin')
            path = self.work / (label + '.json')
            plan_pin = fixture.write(path, fixture.encoded(plan))
            candidate = {'id': plan['proposed_id'], 'family': 'architecture',
                         'geometry': 'two-lods', 'physics': 'review-required',
                         'plan': {'path': str(path), 'sha256': plan_pin}}
            self.batch['candidates'].append(candidate)
            if label == 'qualified':
                preflight = check.run(plan, self.vault, self.work, self.api)
                receipt = {'schema': planner.RECEIPT_SCHEMA, 'state': 'qualified', 'scope': planner.SCOPE,
                           'plan_sha256': plan_pin, 'preflight_sha256': planner.canonical_hash(preflight),
                           'outputs': [{'path': x['candidate_path'], 'sha256': x['candidate_sha256']}
                                       for x in plan['lods']]}
                receipt_path = self.work / 'qualification.json'
                candidate['qualification'] = {'path': str(receipt_path),
                    'sha256': fixture.write(receipt_path, fixture.encoded(receipt))}

    def plan_results(self):
        return planner.plan_batch(self.batch, self.vault, self.work, self.api)

    def snapshot(self):
        return {str(p): p.read_bytes() for root in (self.vault, self.work)
                for p in root.rglob('*') if p.is_file()}

    def test_interruption_resume_and_neighbor_unchanged(self):
        before = self.snapshot()
        first = self.plan_results()
        states = {x['id']: x['state'] for x in first['candidates']}
        self.assertEqual(states, {'test.pack.qualified': 'skip_qualified',
                                  'test.pack.pending': 'resume', 'test.pack.missing': 'blocked'})
        missing = next(x for x in first['candidates'] if x['state'] == 'blocked')
        self.assertIn('absent-material', missing['reason'])
        self.batch['candidates'].reverse()
        second = self.plan_results()
        self.assertEqual(first['candidates'], second['candidates'])
        self.assertEqual(before, self.snapshot())

    def test_changed_candidate_never_inherits_qualification(self):
        initial = self.plan_results()
        (self.work / 'qualified-0.glb').write_bytes(b'changed')
        changed = self.plan_results()
        old = {x['id']: x for x in initial['candidates']}
        new = {x['id']: x for x in changed['candidates']}
        self.assertEqual(new['test.pack.qualified']['state'], 'blocked')
        self.assertIn('candidate changed', new['test.pack.qualified']['reason'])
        self.assertEqual(old['test.pack.pending'], new['test.pack.pending'])
        self.assertEqual(old['test.pack.missing'], new['test.pack.missing'])

    def test_receipt_is_not_itself_a_qualification(self):
        candidate = self.batch['candidates'][0]
        path = Path(candidate['qualification']['path'])
        receipt = json.loads(path.read_bytes())
        receipt['scope'] = 'runtime'
        candidate['qualification']['sha256'] = fixture.write(path, fixture.encoded(receipt))
        result = {x['id']: x for x in self.plan_results()['candidates']}
        self.assertEqual(result['test.pack.qualified']['state'], 'resume')
        receipt['scope'] = planner.SCOPE
        fixture.write(path, fixture.encoded(receipt))  # pin deliberately not updated
        result = {x['id']: x for x in self.plan_results()['candidates']}
        self.assertEqual(result['test.pack.qualified']['state'], 'resume')

    def test_changed_source_and_unbound_receipt_cannot_skip(self):
        candidate = self.batch['candidates'][0]
        receipt_path = Path(candidate['qualification']['path'])
        receipt = json.loads(receipt_path.read_bytes())
        receipt['preflight_sha256'] = '0' * 64
        candidate['qualification']['sha256'] = fixture.write(receipt_path, fixture.encoded(receipt))
        rows = {x['id']: x for x in self.plan_results()['candidates']}
        self.assertEqual(rows['test.pack.qualified']['state'], 'resume')
        (self.work / 'qualified-material.bin').write_bytes(b'changed source')
        rows = {x['id']: x for x in self.plan_results()['candidates']}
        self.assertEqual(rows['test.pack.qualified']['state'], 'blocked')
        self.assertEqual(rows['test.pack.pending']['state'], 'resume')

    def test_changed_plan_and_duplicate_identity_refused(self):
        candidate = self.batch['candidates'][0]
        Path(candidate['plan']['path']).write_bytes(b'{}')
        result = {x['id']: x for x in self.plan_results()['candidates']}
        self.assertEqual(result['test.pack.qualified']['state'], 'blocked')
        self.batch['candidates'].append(copy.deepcopy(candidate))
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            self.plan_results()

    def test_existing_variant_stage_requires_bound_qualification(self):
        packs, item = variant_fixture.fixture()
        registry = {'packs': {}}
        for name, docs in packs.items():
            path = self.vault / 'metadata/variant' / name
            files = {}
            for key, filename in (('details', 'details.v1.json'), ('profiles', 'profiles.v1.json')):
                files[filename] = fixture.write(path / filename, variant.encoded(docs[key]))
            registry['packs'][name] = {'path': str(path.relative_to(self.vault)), 'files': files}
        registry_pin = fixture.write(self.vault / 'metadata/asset-import-registry.v1.json', fixture.encoded(registry))
        plan = {'schema': 'openrpg.variant-consolidation-plan.v1', 'state': 'planning',
                'registry_sha256': registry_pin, 'candidates': [item]}
        proposed = variant.prepare_transition(packs, plan['candidates'])
        stage = self.work / 'variant-stage'
        manifest = {'schema': 'openrpg.variant-metadata-transition.v1', 'state': 'prepared_only',
                    'registry_sha256': registry_pin, 'includes_legacy_recipes': False,
                    'aliases_requiring_project_migration': proposed['aliases_requiring_project_migration'], 'packs': {}}
        outputs = []
        for name in proposed['changed_packs']:
            docs, info = proposed['packs'][name], {}
            for key, filename in (('details', 'details.v1.json'), ('profiles', 'profiles.v1.json')):
                path = stage / name / filename
                info[filename] = fixture.write(path, variant.encoded(docs[key]))
                outputs.append({'path': str(path), 'sha256': info[filename]})
            info['revision'] = fixture.sha(variant.encoded({'profiles': docs['profiles'], 'details': docs['details']}))
            manifest['packs'][name] = info
        manifest_path = stage / 'transition.json'
        manifest_pin = fixture.write(manifest_path, fixture.encoded(manifest))
        outputs.append({'path': str(manifest_path), 'sha256': manifest_pin})
        plan_path = self.work / 'variant-plan.json'
        plan_pin = fixture.write(plan_path, fixture.encoded(plan))
        candidate = {'id': item['retired_id'], 'family': 'architecture', 'geometry': 'variant',
                     'physics': 'review', 'route': 'variant-metadata',
                     'plan': {'path': str(plan_path), 'sha256': plan_pin},
                     'stage_manifest': {'path': str(manifest_path), 'sha256': manifest_pin}}
        preflight, _ = planner.variant_evidence(candidate, plan, self.vault, self.work)
        receipt = {'schema': planner.RECEIPT_SCHEMA, 'scope': planner.VARIANT_SCOPE, 'state': 'qualified',
                   'plan_sha256': plan_pin, 'preflight_sha256': planner.canonical_hash(preflight), 'outputs': outputs}
        receipt_path = self.work / 'variant-qualification.json'
        candidate['qualification'] = {'path': str(receipt_path), 'sha256': fixture.write(receipt_path, fixture.encoded(receipt))}
        batch = {'schema': planner.BATCH_SCHEMA, 'candidates': [candidate]}
        before = self.snapshot()
        self.assertEqual(planner.plan_batch(batch, self.vault, self.work, self.api)['candidates'][0]['state'], 'skip_qualified')
        self.assertEqual(before, self.snapshot())
        Path(outputs[0]['path']).write_bytes(b'changed')
        self.assertEqual(planner.plan_batch(batch, self.vault, self.work, self.api)['candidates'][0]['state'], 'blocked')


if __name__ == '__main__':
    unittest.main()
