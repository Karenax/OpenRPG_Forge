"""Read-only family resume planner for coexistence preflight candidates.

Qualification receipts are supplied and pinned by the caller. A preflight alone
never qualifies a candidate. This command never creates stages or publishes.

Batch candidates contain id, family, geometry, physics, a pinned plan reference
and optionally a pinned qualification reference. References contain absolute
work-root paths and raw SHA-256 values. A qualification receipt identifies the
model-recreation scope, the raw plan hash, the canonical preflight hash and
the exact candidate output paths and hashes. The caller must independently
trust the receipt and its pin. This tool cannot issue qualifications.
"""
import argparse
import hashlib
import json
from pathlib import Path
import sys

sys.dont_write_bytecode = True
import coexistence_preflight as check

BATCH_SCHEMA = 'openrpg.family-resume-batch.v1'
RECEIPT_SCHEMA = 'openrpg.family-model-qualification.v1'
SCOPE = 'model-recreation'
VARIANT_SCOPE = 'variant-metadata'


def canonical_hash(value):
    raw = json.dumps(value, sort_keys=True, ensure_ascii=False, allow_nan=False,
                     separators=(',', ':')).encode('utf-8')
    return hashlib.sha256(raw).hexdigest()


def pinned_document(root, reference):
    if not isinstance(reference, dict) or set(reference) != {'path', 'sha256'}:
        raise ValueError('document reference requires path and SHA-256')
    path = check.work_file(root, reference['path'])
    expected = check.pin(reference['sha256'], 'document')
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != expected:
        raise ValueError('document SHA-256 changed')
    return json.loads(raw.decode('utf-8-sig'))


def variant_evidence(candidate, plan, vault, work_root):
    """Reopen an existing metadata stage using its canonical verifier."""
    import prepare_variant_metadata_transition as variant

    if (plan.get('schema') != 'openrpg.variant-consolidation-plan.v1'
            or plan.get('state') != 'planning'
            or candidate['id'] not in {x['retired_id'] for x in plan['candidates']}):
        raise ValueError('variant plan does not contain the candidate')
    manifest_ref = candidate.get('stage_manifest')
    manifest = pinned_document(work_root, manifest_ref)
    if (manifest.get('schema') != 'openrpg.variant-metadata-transition.v1'
            or manifest.get('state') != 'prepared_only'):
        raise ValueError('invalid variant stage manifest')
    manifest_path = check.work_file(work_root, manifest_ref['path'])
    if manifest_path.name != 'transition.json':
        raise ValueError('invalid variant stage manifest name')
    stage = manifest_path.parent
    vault, work_root = check.no_links(vault), check.no_links(work_root)
    if work_root == vault or work_root.is_relative_to(vault):
        raise ValueError('work root must be outside the Vault')
    outputs = [(str(manifest_path), manifest_ref['sha256'])]
    for pack, files in sorted(manifest['packs'].items()):
        check.ident(pack, 'stage pack')
        for name in ('details.v1.json', 'profiles.v1.json'):
            path = check.work_file(work_root, stage / pack / name)
            digest = check.pin(files[name], name)
            if check.bytes_hash(path) != digest:
                raise ValueError('variant stage file SHA changed: ' + pack)
            outputs.append((str(path), digest))
    recipes_ref = candidate.get('recipes')
    recipes = None
    if recipes_ref is not None:
        document = pinned_document(work_root, recipes_ref)
        if document.get('state') != 'prepared_only' or document.get('registry_sha256') != plan['registry_sha256']:
            raise ValueError('variant recipes do not match registry')
        recipes = document['recipes']
    packs = variant.load_packs(vault, plan)
    result = variant.verify_stage(stage, packs, plan, recipes=recipes, vault=vault)
    if result.get('status') != 'passed' or result.get('published') is not False:
        raise ValueError('variant verifier did not pass prepared stage')
    for path, digest in outputs:
        if check.bytes_hash(check.work_file(work_root, path)) != digest:
            raise ValueError('variant stage changed during verification')
    return {'status': 'READ_ONLY_VARIANT_STAGE_VERIFIED', 'schema': manifest['schema'],
            'manifest_sha256': manifest_ref['sha256'], 'verification': result}, sorted(outputs)


def qualified_receipt(receipt, plan_ref, preflight, outputs_expected, scope, work_root):
    if (not isinstance(receipt, dict) or receipt.get('schema') != RECEIPT_SCHEMA
            or receipt.get('state') != 'qualified' or receipt.get('scope') != scope):
        raise ValueError('receipt does not qualify this route')
    if (receipt.get('plan_sha256') != plan_ref['sha256']
            or receipt.get('preflight_sha256') != canonical_hash(preflight)):
        raise ValueError('qualification does not match current plan and preflight')
    outputs = receipt.get('outputs')
    if not isinstance(outputs, list) or not outputs or any(not isinstance(x, dict) for x in outputs):
        raise ValueError('qualification outputs missing')
    observed = sorted((x.get('path'), x.get('sha256')) for x in outputs)
    if observed != outputs_expected:
        raise ValueError('qualification outputs differ from candidate revisions')
    for path, digest in observed:
        if check.bytes_hash(check.work_file(work_root, path)) != check.pin(digest, 'output'):
            raise ValueError('qualified output changed')


def plan_batch(batch, vault, work_root, importer):
    if not isinstance(batch, dict) or batch.get('schema') != BATCH_SCHEMA:
        raise ValueError('unsupported family batch')
    candidates = batch.get('candidates')
    if not isinstance(candidates, list) or not candidates:
        raise ValueError('nonempty candidates required')
    seen = set()
    for candidate in candidates:
        if not isinstance(candidate, dict):
            raise ValueError('invalid candidate')
        identity = check.ident(candidate.get('id'), 'candidate')
        if identity in seen:
            raise ValueError('duplicate candidate identity')
        seen.add(identity)
        for field in ('family', 'geometry', 'physics'):
            if not isinstance(candidate.get(field), str) or not candidate[field].strip():
                raise ValueError('candidate requires ' + field)
    rows = []
    for candidate in sorted(candidates, key=lambda x: (x['family'], x['geometry'], x['physics'], x['id'])):
        row = {key: candidate[key] for key in ('id', 'family', 'geometry', 'physics')}
        try:
            plan_ref = candidate.get('plan')
            plan = pinned_document(work_root, plan_ref)
            route = candidate.get('route', 'coexistence')
            def evidence():
                if route == 'variant-metadata':
                    result, outputs = variant_evidence(candidate, plan, vault, work_root)
                    return result, outputs, VARIANT_SCOPE
                if route != 'coexistence':
                    raise ValueError('unsupported family route')
                if plan.get('proposed_id') != candidate['id']:
                    raise ValueError('candidate identity differs from preflight plan')
                result = check.run(plan, vault, work_root, importer)
                if (result.get('status') != 'READ_ONLY_PREFLIGHT_ONLY_NOT_PUBLISHED'
                        or result.get('schema') != check.SCHEMA):
                    raise ValueError('unexpected preflight result')
                outputs = sorted((x['candidate_path'], x['candidate_sha256']) for x in plan['lods'])
                return result, outputs, SCOPE
            preflight, outputs, scope = evidence()
            row['preflight_sha256'] = canonical_hash(preflight)
            receipt_ref = candidate.get('qualification')
            if receipt_ref is None:
                row.update(state='resume', step='qualify', reason='qualification receipt missing')
            else:
                try:
                    receipt = pinned_document(work_root, receipt_ref)
                    qualified_receipt(receipt, plan_ref, preflight, outputs, scope, work_root)
                    row.update(state='skip_qualified', step='none')
                except (OSError, ValueError, KeyError, TypeError) as error:
                    row.update(state='resume', step='qualify', reason=str(error))
            # Recheck the plan and receipt pins after the preflight and output reads.
            pinned_document(work_root, plan_ref)
            if row['state'] == 'skip_qualified':
                pinned_document(work_root, receipt_ref)
                if evidence() != (preflight, outputs, scope):
                    raise ValueError('preflight changed during qualification check')
        except (OSError, ValueError, KeyError, TypeError, AttributeError, IndexError) as error:
            row.update(state='blocked', step='preflight', reason=str(error))
        rows.append(row)
    return {'schema': 'openrpg.family-resume-plan.v1', 'read_only': True,
            'batch_sha256': canonical_hash(batch), 'candidates': rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--batch', type=Path, required=True)
    parser.add_argument('--batch-sha256', required=True)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--work-root', type=Path, required=True)
    parser.add_argument('--importer-scripts', type=Path, required=True)
    args = parser.parse_args()
    try:
        batch_path = check.no_links(args.batch)
        batch = pinned_document(batch_path.parent, {'path': str(batch_path), 'sha256': args.batch_sha256})
        result = plan_batch(batch, args.vault, args.work_root, check.importer_module(args.importer_scripts))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, IndexError) as error:
        print(json.dumps({'status': 'REFUSED', 'reason': str(error)}, ensure_ascii=False))
        return 2
    print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
