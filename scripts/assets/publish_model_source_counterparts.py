"""Publish checked source-to-model consolidation with recoverable two-pointer swap.

No original assets, model payloads or source files are removed. The previous
catalog pointers are journaled before either pointer changes.
"""
import argparse
import copy
import json
import os
import sys
import uuid
from pathlib import Path

import stage_model_source_counterparts as stager
import vault_storage as storage
from prepare_variant_metadata_transition import encoded as model_encoded
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock


def checked_file(path, expected):
    raw = Path(path).read_bytes()
    if storage.sha(raw) != expected:
        raise ValueError('qualified file changed: ' + str(path))
    return raw


def commit_pointers(source_path, model_path, source_old, model_old,
                    source_new, model_new, journal_path, journal, atomic):
    """Switch source first; roll it back on a failed model-pointer swap."""
    atomic(journal_path, stager.encoded(journal))
    try:
        if source_path.read_bytes() != source_old or model_path.read_bytes() != model_old:
            raise ValueError('registry changed before swap')
        atomic(source_path, source_new)
        if source_path.read_bytes() != source_new or model_path.read_bytes() != model_old:
            raise ValueError('source swap readback or model pin failed')
        atomic(model_path, model_new)
        if source_path.read_bytes() != source_new or model_path.read_bytes() != model_new:
            raise ValueError('registry swap readback failed')
    except Exception:
        if source_path.read_bytes() == source_new and model_path.read_bytes() == model_old:
            atomic(source_path, source_old)
            if source_path.read_bytes() != source_old:
                raise ValueError('source rollback failed; inspect transaction')
            journal['state'] = 'aborted'
            atomic(journal_path, stager.encoded(journal))
        raise
    journal['state'] = 'committed'
    atomic(journal_path, stager.encoded(journal))


def recover(vault, journal_path, importer, source_importer):
    vault = vault.resolve(strict=True)
    journal_path = storage.confined(vault, journal_path)
    home = storage.confined(vault, vault / 'metadata/asset-consolidation-history')
    if journal_path.parent != home or journal_path.suffix != '.json':
        raise ValueError('invalid journal path')
    with importer.locked(vault), exclusive_storage_lock(vault):
        journal = json.loads(journal_path.read_bytes())
        if journal.get('schema') != 'openrpg.model-source-counterpart-transaction.v1':
            raise ValueError('wrong journal')
        source_path = vault / 'metadata/asset-source-support-registry.v1.json'
        model_path = vault / 'metadata/asset-import-registry.v1.json'
        source, model = source_path.read_bytes(), model_path.read_bytes()
        old_s, new_s = bytes.fromhex(journal['source_old_hex']), bytes.fromhex(journal['source_new_hex'])
        old_m, new_m = bytes.fromhex(journal['model_old_hex']), bytes.fromhex(journal['model_new_hex'])
        if source == new_s and model == new_m:
            journal['state'] = 'committed'
        elif source == old_s and model == old_m:
            journal['state'] = 'aborted'
        elif source == new_s and model == old_m:
            source_importer.atomic_write(source_path, old_s)
            journal['state'] = 'aborted'
        else:
            raise ValueError('registry state requires manual inspection')
        event_dir = storage.confined(vault, vault / 'metadata/asset-import-history')
        for event in journal.get('events', []):
            tx = event.get('next', {}).get('transaction', '')
            if not isinstance(tx, str) or len(tx) != 32 or any(c not in '0123456789abcdef' for c in tx):
                raise ValueError('invalid event identity')
            event_path = storage.confined(vault, event_dir / (tx + '.json'))
            recorded = json.loads(event_path.read_bytes())
            if any(recorded.get(k) != event.get(k) for k in ('schema_version', 'operation', 'pack_id', 'previous', 'next')):
                raise ValueError('event differs from transaction')
            recorded['state'] = journal['state']
            source_importer.atomic_write(event_path, stager.encoded(recorded))
        source_importer.atomic_write(journal_path, stager.encoded(journal))
        return journal['state']


def require_rollback_snapshots(vault, old_source, old_model, new_model):
    """Do not activate archived or absent snapshots during a rollback."""
    checked_previews = {}
    def check_previews(document):
        for owner in document.get('assets', []):
            cards = ([owner] if owner.get('availability') == 'source_support' else [])
            cards += [item['original_detail'] for item in owner.get('consolidated_sources', [])]
            for card in cards:
                preview, expected = card.get('preview'), card.get('preview_sha256')
                if preview is None and expected is None:
                    continue
                if not isinstance(preview, str) or not storage.valid_hex(expected, 64):
                    raise ValueError('Prior source preview declaration is invalid')
                target = vault / preview
                if not target.is_file():
                    raise ValueError('Prior source preview is absent; restore it before rollback')
                target = storage.confined(vault, target)
                if target not in checked_previews:
                    checked_previews[target] = storage.sha(target.read_bytes())
                if checked_previews[target] != expected:
                    raise ValueError('Prior source preview hash differs')
    prior_source = json.loads(old_source)
    path = vault / prior_source['path']
    if not path.is_file():
        raise ValueError('Prior source catalog is absent; restore its compressed revision before rollback')
    source_raw = storage.confined(vault, path).read_bytes()
    if storage.sha(source_raw) != prior_source['sha256']:
        raise ValueError('Prior source catalog hash differs')
    check_previews(json.loads(source_raw))
    prior, current = json.loads(old_model), json.loads(new_model)
    for pack, entry in prior['packs'].items():
        if current['packs'].get(pack) == entry:
            continue
        for name in ('details.v1.json', 'profiles.v1.json'):
            file = vault / entry['path'] / name
            if not file.is_file():
                raise ValueError('Prior model metadata is absent; restore its compressed revision before rollback')
            raw = storage.confined(vault, file).read_bytes()
            if storage.sha(raw) != entry['files'][name]:
                raise ValueError('Prior model metadata hash differs')
            if name == 'details.v1.json':
                check_previews(json.loads(raw))


def rollback(vault, journal_path, importer, source_importer):
    """Restore both prior pointers only if this transaction is still current."""
    vault = vault.resolve(strict=True)
    journal_path = storage.confined(vault, journal_path)
    home = storage.confined(vault, vault / 'metadata/asset-consolidation-history')
    if journal_path.parent != home or journal_path.suffix != '.json':
        raise ValueError('invalid journal path')
    with importer.locked(vault), exclusive_storage_lock(vault):
        journal = json.loads(journal_path.read_bytes())
        if (journal.get('schema') != 'openrpg.model-source-counterpart-transaction.v1'
                or journal.get('state') != 'committed'):
            raise ValueError('transaction is not committed')
        source_path = vault / 'metadata/asset-source-support-registry.v1.json'
        model_path = vault / 'metadata/asset-import-registry.v1.json'
        old_s, new_s = bytes.fromhex(journal['source_old_hex']), bytes.fromhex(journal['source_new_hex'])
        old_m, new_m = bytes.fromhex(journal['model_old_hex']), bytes.fromhex(journal['model_new_hex'])
        if source_path.read_bytes() != new_s or model_path.read_bytes() != new_m:
            raise ValueError('later registry changes prevent rollback')
        require_rollback_snapshots(vault, old_s, old_m, new_m)
        journal['state'] = 'rolling_back'
        source_importer.atomic_write(journal_path, stager.encoded(journal))
        source_importer.atomic_write(model_path, old_m)
        if model_path.read_bytes() != old_m or source_path.read_bytes() != new_s:
            raise ValueError('rollback interrupted; run recovery')
        source_importer.atomic_write(source_path, old_s)
        if source_path.read_bytes() != old_s:
            raise ValueError('source rollback failed; run recovery')
        event_dir = storage.confined(vault, vault / 'metadata/asset-import-history')
        for event in journal.get('events', []):
            tx = event.get('next', {}).get('transaction', '')
            if not isinstance(tx, str) or len(tx) != 32 or any(c not in '0123456789abcdef' for c in tx):
                raise ValueError('invalid event identity')
            event_path = storage.confined(vault, event_dir / (tx + '.json'))
            recorded = json.loads(event_path.read_bytes())
            if any(recorded.get(k) != event.get(k) for k in ('schema_version', 'operation', 'pack_id', 'previous', 'next')):
                raise ValueError('event differs from transaction')
            recorded['state'] = 'rolled_back'
            source_importer.atomic_write(event_path, stager.encoded(recorded))
        journal['state'] = 'rolled_back'
        source_importer.atomic_write(journal_path, stager.encoded(journal))
        return journal['state']


def publish(vault, stage, mapping_path, ids_path, proof_path, studio, importer, source_importer):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    stage_raw, mapping_raw, ids_raw, proof_raw = [(stage / 'stage.json').read_bytes(),
        mapping_path.read_bytes(), ids_path.read_bytes(), proof_path.read_bytes()]
    manifest, mapping, ids, proof = map(json.loads, (stage_raw, mapping_raw, ids_raw, proof_raw))
    selected = set(ids)
    if (manifest.get('state') != 'prepared_only' or len(selected) != len(ids)
            or manifest.get('mapping_sha256') != storage.sha(mapping_raw)
            or manifest.get('ids_sha256') != storage.sha(ids_raw)
            or manifest.get('source_count') != len(ids)
            or proof.get('state') != 'ready'
            or proof.get('stage_sha256') != storage.sha(stage_raw)
            or proof.get('studio_sha256') != storage.sha(studio.read_bytes())
            or proof.get('model_importer_sha256') != storage.sha(Path(importer.__file__).read_bytes())
            or proof.get('source_importer_sha256') != storage.sha(Path(source_importer.__file__).read_bytes())
            or proof.get('publisher_sha256') != storage.sha(Path(__file__).read_bytes())
            or proof.get('stager_sha256') != storage.sha(Path(stager.__file__).read_bytes())):
        raise ValueError('missing or stale qualification')
    if proof.get('native_test') != 'passed' or proof.get('importer_tests') != 'passed':
        raise ValueError('compatibility tests missing')
    native_log = checked_file(Path(proof['native_log']), proof['native_log_sha256']).decode('utf8')
    importer_log = checked_file(Path(proof['importer_log']), proof['importer_log_sha256']).decode('utf8')
    checked_file(Path(proof['native_test_binary']), proof['native_test_binary_sha256'])
    if ('converted_counterpart_keeps_source_details_and_search_identity ... ok' not in native_log
            or '1 passed; 0 failed' not in native_log
            or 'Ran 2 tests' not in importer_log or 'OK' not in importer_log):
        raise ValueError('qualified test logs incomplete')
    if any(row.get('pipeline_proof') for row in mapping.get('rows', []) if row.get('source_id') in selected):
        pipeline_log = checked_file(Path(proof['pipeline_test_log']), proof['pipeline_test_log_sha256']).decode('utf8')
        if ('pipeline_counterpart_remains_searchable_by_previous_id ... ok' not in pipeline_log
                or 'pipeline_counterpart_requires_matching_paths_pack_and_mesh_pin ... ok' not in pipeline_log
                or '2 passed; 0 failed' not in pipeline_log):
            raise ValueError('pipeline counterpart tests missing')
    reader_receipt = json.loads((vault / '.forge-storage/deployed-readers.v1.json').read_bytes())
    storage.verify_deployed_readers(reader_receipt, vault, Path(reader_receipt['reader_cli']))
    if Path(reader_receipt['studio']).resolve(strict=True) != studio.resolve(strict=True):
        raise ValueError('Studio differs from deployed storage reader')
    with importer.locked(vault), exclusive_storage_lock(vault):
        state = source_importer.load_state(vault)
        docs, catalog = stager.prepare(vault, mapping, selected)
        if set(docs) != set(manifest['model_packs']):
            raise ValueError('stage pack set changed')
        for pack, data in docs.items():
            pin = manifest['model_packs'][pack]
            if pin.get('path') != pack + '.details.json':
                raise ValueError('invalid model stage path')
            raw = checked_file(stage / pin['path'], pin['sha256'])
            if raw != stager.encoded(data):
                raise ValueError('model stage differs from regeneration')
        catalog_raw = checked_file(stage / 'source-support.json', manifest['source_catalog_sha256'])
        if catalog_raw != stager.encoded(catalog):
            raise ValueError('source stage differs from regeneration')
        current = {item['id']: item for item in state['catalog']['assets']}
        cache = {}
        for index, ident in enumerate(sorted(selected), 1):
            source_importer.validate_entry(current[ident], vault, state['packs'], state['model_ids'], cache)
            if index % 100 == 0 or index == len(selected):
                print(f'Validated source entries: {index}/{len(selected)}', flush=True)
        if any(c['id'] in (state['model_ids'] | selected) for c in catalog['assets']):
            raise ValueError('source identities conflict with model identities')
        source_importer.validate_catalog(catalog, vault, state['packs'], state['model_ids'] | selected, set())

        registry = copy.deepcopy(state['asset_registry'])
        events = []
        for pack, details in docs.items():
            old = state['asset_registry']['packs'][pack]
            profile_raw = checked_file(storage.confined(vault, vault / old['path'] / 'profiles.v1.json'),
                                       old['files']['profiles.v1.json'])
            profiles = json.loads(profile_raw)
            details_raw = stager.encoded(details)
            revision = storage.sha(model_encoded({'profiles': profiles, 'details': details}))
            target = ensure_vault_directory(vault, ('metadata', 'asset-import-revisions', pack, revision))
            for name, data in (('details.v1.json', details_raw), ('profiles.v1.json', profile_raw)):
                path = target / name
                if path.exists():
                    if path.read_bytes() != data:
                        raise ValueError('immutable revision conflict')
                else:
                    with path.open('xb') as stream:
                        stream.write(data)
                        stream.flush()
                        os.fsync(stream.fileno())
            entry = {'revision': revision, 'path': target.relative_to(vault).as_posix(),
                     'files': {'details.v1.json': storage.sha(details_raw), 'profiles.v1.json': storage.sha(profile_raw)},
                     'transaction': uuid.uuid4().hex}
            entry['history'] = importer.retained_history(vault, old, entry)
            registry['packs'][pack] = entry
            events.append({'schema_version': 1, 'operation': 'apply', 'pack_id': pack,
                           'previous': old, 'next': entry, 'state': 'prepared'})
        source_sha = storage.sha(catalog_raw)
        target = ensure_vault_directory(vault, ('metadata', 'asset-source-support-revisions', source_sha))
        catalog_path = target / 'source-support.v1.json'
        if catalog_path.exists():
            if catalog_path.read_bytes() != catalog_raw:
                raise ValueError('source revision conflict')
        else:
            with catalog_path.open('xb') as stream:
                stream.write(catalog_raw)
                stream.flush()
                os.fsync(stream.fileno())
        source_new = stager.encoded({'schema_version': 1, 'path': catalog_path.relative_to(vault).as_posix(),
                                     'sha256': source_sha, 'revision': source_sha})
        model_new = stager.encoded(registry)
        model_old, source_old = state['asset_registry_raw'], state['support_registry_raw']
        if (storage.sha(model_old) != manifest['model_registry_sha256']
                or storage.sha(source_old) != manifest['source_registry_sha256']):
            raise ValueError('stage registry pin differs')
        tx = uuid.uuid4().hex
        journal_dir = ensure_vault_directory(vault, ('metadata', 'asset-consolidation-history'))
        event_dir = ensure_vault_directory(vault, ('metadata', 'asset-import-history'))
        journal_path = journal_dir / (tx + '.json')
        journal = {'schema': 'openrpg.model-source-counterpart-transaction.v1', 'state': 'prepared',
                   'transaction': tx, 'source_old_hex': source_old.hex(), 'source_new_hex': source_new.hex(),
                   'model_old_hex': model_old.hex(), 'model_new_hex': model_new.hex(),
                   'stage_sha256': storage.sha(stage_raw), 'sources': len(selected), 'events': events}
        for event in events:
            source_importer.atomic_write(event_dir / (event['next']['transaction'] + '.json'), stager.encoded(event))
        commit_pointers(state['support_registry_path'], state['asset_registry_path'], source_old, model_old,
                        source_new, model_new, journal_path, journal, source_importer.atomic_write)
        for event in events:
            event['state'] = 'committed'
            source_importer.atomic_write(event_dir / (event['next']['transaction'] + '.json'), stager.encoded(event))
        return {'state': 'committed', 'transaction': tx, 'source_cards': len(selected),
                'packs': len(docs), 'physical_files_removed': 0}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'importer-scripts'):
        p.add_argument('--' + name, type=Path, required=True)
    for name in ('stage', 'mapping', 'ids', 'proof', 'studio', 'recover', 'rollback'):
        p.add_argument('--' + name, type=Path)
    a = p.parse_args()
    sys.path.insert(0, str(a.importer_scripts.resolve(strict=True)))
    import asset_import
    import source_support_import
    if a.recover:
        if any((a.stage, a.mapping, a.ids, a.proof, a.studio, a.rollback)):
            p.error('--recover cannot be combined with publication arguments')
        print(json.dumps({'state': recover(a.vault, a.recover, asset_import, source_support_import)}))
        return
    if a.rollback:
        if any((a.stage, a.mapping, a.ids, a.proof, a.studio)):
            p.error('--rollback cannot be combined with publication arguments')
        print(json.dumps({'state': rollback(a.vault, a.rollback, asset_import, source_support_import)}))
        return
    if not all((a.stage, a.mapping, a.ids, a.proof, a.studio)):
        p.error('publication requires --stage, --mapping, --ids, --proof and --studio')
    print(json.dumps(publish(a.vault, a.stage, a.mapping, a.ids, a.proof, a.studio,
                             asset_import, source_support_import), ensure_ascii=False))


if __name__ == '__main__':
    main()
