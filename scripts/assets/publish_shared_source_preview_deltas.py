"""Publish staged source and model preview metadata using a recoverable swap."""
import copy
import json
import os
import sys
import uuid
from pathlib import Path

import audit_shared_source_preview_deltas as consumers
import png_exact_metadata_delta as delta
import stage_shared_source_preview_deltas as stager
import vault_storage as storage
from prepare_variant_metadata_transition import encoded as model_encoded
from publish_model_source_counterparts import commit_pointers
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
STAGE = WORK / 'shared-source-preview-deltas-r03-20261115'
SCRIPTS = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts')
NATIVE_LOG = WORK / 'shared-preview-r03-staged-native-20261115.log'
NATIVE_BINARY = Path(r'E:\OpenRPG_Forge\.build\cargo-target\debug\deps\forge_studio_frontend-50ad7e74bc875323.exe')
STUDIO = Path(r'E:\OpenRPG_Forge\.build\frontend\studio-native\forge-studio.exe')


def main():
    vault = VAULT.resolve(strict=True)
    plan_raw = (STAGE / 'plan.json').read_bytes()
    plan = json.loads(plan_raw)
    source_raw = (STAGE / 'catalog.json').read_bytes()
    validation = json.loads((STAGE / 'validation.json').read_bytes())
    audit = json.loads((STAGE / 'consumer-audit.json').read_bytes())
    native = NATIVE_LOG.read_text(encoding='utf8')
    importer_path = SCRIPTS / 'source_support_import.py'
    if (plan['state'] != 'prepared_only' or len(plan['rows']) != 238 or len(plan['packs']) != 1
            or storage.sha(source_raw) != plan['new_catalog_sha256']
            or validation['state'] != 'stage_validated_only' or validation['plan_sha256'] != storage.sha(plan_raw)
            or validation['catalog_sha256'] != storage.sha(source_raw)
            or validation['importer_sha256'] != storage.sha(importer_path.read_bytes())
            or validation['original_pngs_reconstructed'] != 238
            or audit['state'] != 'active_consumers_clear' or audit['plan_sha256'] != storage.sha(plan_raw)
            or audit['candidates'] != 238 or audit['blocked_paths']
            or 'Verified 8 staged source and 8 model-alias thumbnails' not in native
            or 'staged_shared_preview_deltas_keep_source_and_model_aliases ... ok' not in native
            or '1 passed; 0 failed' not in native):
        raise ValueError('stage qualification missing or changed')
    readers = json.loads((vault / '.forge-storage/deployed-readers.v1.json').read_bytes())
    storage.verify_deployed_readers(readers, vault, Path(readers['reader_cli']))
    if Path(readers['studio']).resolve(strict=True) != STUDIO.resolve(strict=True):
        raise ValueError('deployed Studio differs')
    sys.path.insert(0, str(SCRIPTS))
    import asset_import
    import source_support_import
    with asset_import.locked(vault), exclusive_storage_lock(vault):
        state = source_support_import.load_state(vault)
        if (storage.sha(state['support_registry_raw']) != plan['source_registry_sha256']
                or storage.sha(state['asset_registry_raw']) != plan['model_registry_sha256']
                or storage.sha(state['catalog_raw']) != plan['old_catalog_sha256']):
            raise ValueError('registries changed since preparation')
        checked = consumers.audit(vault, STAGE)
        if checked['state'] != 'active_consumers_clear':
            raise ValueError('active consumers changed')
        classification = json.loads((WORK / 'active-preview-pixel-color-classification-20261115.json').read_bytes())
        inventory = json.loads((WORK / 'active-preview-records-after-r01-20261115.json').read_bytes())
        catalog, docs, fresh = stager.prepare(vault, classification, inventory, plan['excluded_paths'])
        if (stager.encode(catalog) != source_raw or fresh['rows'] != plan['rows']
                or fresh['reference_counts'] != plan['reference_counts'] or set(docs) != set(plan['packs'])):
            raise ValueError('stage regeneration differs')
        for pack, details in docs.items():
            pin = plan['packs'][pack]
            if storage.sha((STAGE / pin['file']).read_bytes()) != pin['sha256'] or stager.encode(details) != (STAGE / pin['file']).read_bytes():
                raise ValueError('staged model metadata differs')
        for row in plan['rows']:
            old = storage.confined(vault, vault / row['old']).read_bytes()
            kept = storage.confined(vault, vault / row['retained']).read_bytes()
            if (storage.sha(old) != row['old_sha256'] or storage.sha(kept) != row['retained_sha256']
                    or delta.restore(kept, row['recipe']) != old):
                raise ValueError('preview or recovery differs')
        if ((STAGE / 'plan.json').read_bytes() != plan_raw
                or state['support_registry_path'].read_bytes() != state['support_registry_raw']
                or state['asset_registry_path'].read_bytes() != state['asset_registry_raw']):
            raise ValueError('inputs changed before swap')
        registry = copy.deepcopy(state['asset_registry'])
        events = []
        for pack, details in docs.items():
            old = state['asset_registry']['packs'][pack]
            profiles_raw = storage.confined(vault, vault / old['path'] / 'profiles.v1.json').read_bytes()
            if storage.sha(profiles_raw) != old['files']['profiles.v1.json']:
                raise ValueError('profile hash changed')
            profiles = json.loads(profiles_raw)
            details_raw = stager.encode(details)
            revision = storage.sha(model_encoded({'profiles': profiles, 'details': details}))
            target = ensure_vault_directory(vault, ['metadata', 'asset-import-revisions', pack, revision])
            for name, raw in (('details.v1.json', details_raw), ('profiles.v1.json', profiles_raw)):
                path = target / name
                if path.exists():
                    if path.read_bytes() != raw:
                        raise ValueError('immutable model revision conflict')
                else:
                    with path.open('xb') as out:
                        out.write(raw)
                        out.flush()
                        os.fsync(out.fileno())
            entry = {'revision': revision, 'path': target.relative_to(vault).as_posix(),
                     'files': {'details.v1.json': storage.sha(details_raw), 'profiles.v1.json': storage.sha(profiles_raw)},
                     'transaction': uuid.uuid4().hex}
            entry['history'] = asset_import.retained_history(vault, old, entry)
            registry['packs'][pack] = entry
            events.append({'schema_version': 1, 'operation': 'apply', 'pack_id': pack,
                           'previous': old, 'next': entry, 'state': 'prepared'})
        source_sha = storage.sha(source_raw)
        target = ensure_vault_directory(vault, ['metadata', 'asset-source-support-revisions', source_sha])
        source_file = target / 'source-support.v1.json'
        if source_file.exists():
            if source_file.read_bytes() != source_raw:
                raise ValueError('immutable source revision conflict')
        else:
            with source_file.open('xb') as out:
                out.write(source_raw)
                out.flush()
                os.fsync(out.fileno())
        source_new = stager.encode({'schema_version': 1, 'path': source_file.relative_to(vault).as_posix(),
                                    'revision': source_sha, 'sha256': source_sha})
        model_new = stager.encode(registry)
        tx = uuid.uuid4().hex
        journal = ensure_vault_directory(vault, ['metadata', 'asset-consolidation-history']) / (tx + '.json')
        history = ensure_vault_directory(vault, ['metadata', 'asset-import-history'])
        record = {'schema': 'openrpg.model-source-counterpart-transaction.v1', 'state': 'prepared',
                  'transaction': tx, 'source_old_hex': state['support_registry_raw'].hex(), 'source_new_hex': source_new.hex(),
                  'model_old_hex': state['asset_registry_raw'].hex(), 'model_new_hex': model_new.hex(),
                  'stage_sha256': storage.sha(plan_raw), 'sources': len(plan['rows']), 'events': events,
                  'native_log_sha256': storage.sha(NATIVE_LOG.read_bytes()),
                  'native_test_binary_sha256': storage.sha(NATIVE_BINARY.read_bytes())}
        for event in events:
            source_support_import.atomic_write(history / (event['next']['transaction'] + '.json'), stager.encode(event))
        commit_pointers(state['support_registry_path'], state['asset_registry_path'],
                        state['support_registry_raw'], state['asset_registry_raw'], source_new, model_new,
                        journal, record, source_support_import.atomic_write)
        for event in events:
            event['state'] = 'committed'
            source_support_import.atomic_write(history / (event['next']['transaction'] + '.json'), stager.encode(event))
    print(json.dumps({'state': 'committed', 'transaction': tx, 'previews': len(plan['rows']),
                      'packs': len(docs), 'physical_files_removed': 0}))


if __name__ == '__main__':
    main()
