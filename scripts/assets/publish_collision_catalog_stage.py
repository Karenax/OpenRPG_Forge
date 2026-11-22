"""Publish a verified collision or preview catalog redirect without retiring files."""
import argparse
import copy
import json
from pathlib import Path
import uuid

import vault_storage as storage
from publish_model_preview_relinks import load_importer
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from verify_collision_catalog_stage import verify
from verify_primary_preview_path_stage import verify as verify_preview_paths


def publish(vault, stage, importer, apply):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    plan_raw = (stage / 'plan.json').read_bytes()
    meta_raw = (stage / 'model-metadata-plan.json').read_bytes()
    proof_raw = (stage / 'candidate-reader-proof.json').read_bytes()
    plan, metadata, proof = map(json.loads, (plan_raw, meta_raw, proof_raw))
    log = (stage / 'native-reader.log').read_text(encoding='utf-8-sig')
    preview_paths = plan.get('kind') == 'primary-preview-paths'
    count = 2 if preview_paths else len(plan['changed_collisions'])
    models = len(plan['changes']) if preview_paths else len(plan['changed_collisions'])
    proof_count = proof.get('previews') if preview_paths else proof.get('collision_paths')
    nested_aliases = not preview_paths and proof.get('native_aliases') == models
    native_line = (f'Verified {models} staged nested preview aliases' if nested_aliases else
                   f'Verified {models} staged catalog redirects and {models} thumbnails; registry unchanged')
    if (proof.get('state') != 'candidate_reader_passed' or proof_count != count
            or proof.get('old_paths_locked') != count
            or native_line not in log
            or 'test result: ok. 1 passed; 0 failed' not in log):
        raise ValueError('reader qualification missing')
    with importer.locked(vault), exclusive_storage_lock(vault):
        summary = verify_preview_paths(vault, stage) if preview_paths else verify(vault, stage)
        registry = storage.confined(vault, vault / 'metadata/asset-import-registry.v1.json')
        support = storage.confined(vault, vault / 'metadata/asset-source-support-registry.v1.json')
        before, support_before = registry.read_bytes(), support.read_bytes()
        current = json.loads(before)
        updated = copy.deepcopy(current)
        events = []
        for pack, pins in metadata['packs'].items():
            importer.safe_id(pack)
            target = storage.confined(vault, vault / 'metadata/asset-import-revisions' / pack / pins['revision'])
            files = {}
            for name in ('details.v1.json', 'profiles.v1.json'):
                data = storage.confined(vault, target / name).read_bytes()
                if storage.sha(data) != pins[name] or data != (stage / pack / name).read_bytes():
                    raise ValueError('materialized snapshot differs')
                files[name] = pins[name]
            previous = current['packs'][pack]
            entry = {'revision': pins['revision'], 'path': target.relative_to(vault).as_posix(),
                     'files': files, 'transaction': uuid.uuid4().hex}
            entry['history'] = importer.retained_history(vault, previous, entry)
            updated['packs'][pack] = entry
            events.append({'schema_version': 1, 'operation': 'apply', 'pack_id': pack,
                           'previous': previous, 'next': entry, 'state': 'prepared'})
        if not events or registry.read_bytes() != before or support.read_bytes() != support_before:
            raise ValueError('registry changed or empty publication')
        if ((stage / 'plan.json').read_bytes() != plan_raw or (stage / 'model-metadata-plan.json').read_bytes() != meta_raw
                or (stage / 'candidate-reader-proof.json').read_bytes() != proof_raw):
            raise ValueError('stage changed')
        result = {**summary, 'state': 'dry_run_passed', 'packs': len(events), 'files_removed': 0}
        if not apply:
            return result
        group_id = uuid.uuid4().hex
        group_dir = ensure_vault_directory(vault, ['metadata', 'asset-consolidation-history'])
        event_dir = ensure_vault_directory(vault, ['metadata', 'asset-import-history'])
        group_path = group_dir / (group_id + '.json')
        group = {'schema': 'openrpg.asset-consolidation-transaction.v1', 'state': 'prepared',
                 'previous_registry_sha256': storage.sha(before), 'events': events,
                 'purpose': 'primary-preview-path-relinks' if preview_paths else 'collision-catalog-relinks',
                 'reader_proof_sha256': storage.sha(proof_raw)}
        importer.atomic(group_path, group)
        for event in events:
            importer.atomic(event_dir / (event['next']['transaction'] + '.json'), event)
        if registry.read_bytes() != before or support.read_bytes() != support_before:
            raise ValueError('registry changed before swap')
        importer.atomic(registry, updated)
        group['state'] = 'committed'
        importer.atomic(group_path, group)
        for event in events:
            event['state'] = 'committed'
            importer.atomic(event_dir / (event['next']['transaction'] + '.json'), event)
        return {'state': 'committed', 'transaction': group_id, 'packs': len(events),
                'previews' if preview_paths else 'collisions': count, 'files_removed': 0}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--stage', type=Path, required=True)
    parser.add_argument('--importer-sha256', required=True)
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    print(json.dumps(publish(args.vault, args.stage, load_importer(args.importer_sha256), args.apply)))
