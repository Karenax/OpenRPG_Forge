"""Publish a validated, reversible source-preview catalog; do not delete PNGs."""
import importlib.util
import json
import os
import uuid
from pathlib import Path

import png_exact_metadata_delta as delta
import vault_storage as storage
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
STAGE = WORK / 'source-preview-png-deltas-stage-20261115'
IMPORTER = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts\source_support_import.py')
STUDIO = Path(r'E:\OpenRPG_Forge\.build\frontend\studio-native\forge-studio.exe')
NATIVE_LOG = WORK / 'source-preview-deltas-native-stage-20261115.log'
NATIVE_BINARY = Path(r'E:\OpenRPG_Forge\.build\cargo-target\debug\deps\forge_studio_frontend-50ad7e74bc875323.exe')


def checked_inputs(vault):
    plan_raw = (STAGE / 'plan.json').read_bytes()
    catalog_raw = (STAGE / 'catalog.json').read_bytes()
    plan = json.loads(plan_raw)
    validation = json.loads((STAGE / 'validation.json').read_bytes())
    audit = json.loads((STAGE / 'consumer-audit.json').read_bytes())
    native = NATIVE_LOG.read_text(encoding='utf8')
    pilot = json.loads((WORK / 'olympus-floor-source-counterparts-stage-20261115/reader-qualification.json').read_bytes())
    if (plan['state'] != 'prepared_only' or len(plan['rows']) != 327
            or storage.sha(catalog_raw) != plan['new_catalog_sha256']
            or validation['state'] != 'stage_validated_only'
            or validation['plan_sha256'] != storage.sha(plan_raw)
            or validation['catalog_sha256'] != storage.sha(catalog_raw)
            or validation['importer_sha256'] != storage.sha(IMPORTER.read_bytes())
            or validation['owners'] != 327 or validation['original_pngs_reconstructed'] != 327
            or audit['state'] != 'active_consumers_clear' or audit['plan_sha256'] != storage.sha(plan_raw)
            or audit['candidates'] != 327
            or storage.sha(STUDIO.read_bytes()) != pilot['studio_sha256']
            or 'Verified 12 staged source aliases' not in native
            or 'staged_source_aliases_preserve_search_and_details ... ok' not in native
            or '1 passed; 0 failed' not in native):
        raise ValueError('stage or reader qualification differs')
    receipt = json.loads((vault / '.forge-storage/deployed-readers.v1.json').read_bytes())
    storage.verify_deployed_readers(receipt, vault, Path(receipt['reader_cli']))
    if Path(receipt['studio']).resolve(strict=True) != STUDIO.resolve(strict=True):
        raise ValueError('deployed Studio differs')
    return plan, plan_raw, catalog_raw


def main():
    vault = VAULT.resolve(strict=True)
    plan, plan_raw, catalog_raw = checked_inputs(vault)
    spec = importlib.util.spec_from_file_location('source_support_import', IMPORTER)
    importer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(importer)
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault):
        state = importer.load_state(vault)
        if (storage.sha(state['support_registry_raw']) != plan['source_registry_sha256']
                or storage.sha(state['asset_registry_raw']) != plan['model_registry_sha256']
                or storage.sha(state['catalog_raw']) != plan['old_catalog_sha256']):
            raise ValueError('registry changed since staging')
        for row in plan['rows']:
            old = storage.confined(vault, vault / row['old']).read_bytes()
            kept = storage.confined(vault, vault / row['retained']).read_bytes()
            if (storage.sha(old) != row['old_sha256'] or storage.sha(kept) != row['retained_sha256']
                    or delta.restore(kept, row['recipe']) != old):
                raise ValueError('preview or exact reconstruction changed')
        if ((STAGE / 'plan.json').read_bytes() != plan_raw or (STAGE / 'catalog.json').read_bytes() != catalog_raw
                or state['support_registry_path'].read_bytes() != state['support_registry_raw']
                or state['asset_registry_path'].read_bytes() != state['asset_registry_raw']):
            raise ValueError('inputs changed before publication')
        revision = storage.sha(catalog_raw)
        directory = ensure_vault_directory(vault, ['metadata', 'asset-source-support-revisions', revision])
        target = directory / 'source-support.v1.json'
        if target.exists():
            if target.read_bytes() != catalog_raw:
                raise ValueError('immutable catalog conflict')
        else:
            with target.open('xb') as stream:
                stream.write(catalog_raw)
                stream.flush()
                os.fsync(stream.fileno())
        pointer = {'schema_version': 1, 'path': target.relative_to(vault).as_posix(),
                   'revision': revision, 'sha256': revision}
        pointer_raw = importer.canonical_json(pointer)
        tx = uuid.uuid4().hex
        history = ensure_vault_directory(vault, ['metadata', 'asset-source-support-transactions'])
        journal = history / (tx + '.json')
        receipt = {'schema': 'openrpg.source-preview-png-delta-transaction.v1', 'state': 'prepared',
                   'transaction': tx, 'prior_pointer': state['support_registry'], 'new_pointer': pointer,
                   'prior_registry_sha256': plan['source_registry_sha256'], 'new_registry_sha256': storage.sha(pointer_raw),
                   'model_registry_sha256': plan['model_registry_sha256'], 'plan_sha256': storage.sha(plan_raw),
                   'native_test_binary_sha256': storage.sha(NATIVE_BINARY.read_bytes()),
                   'native_log_sha256': storage.sha(NATIVE_LOG.read_bytes()), 'preview_count': len(plan['rows']),
                   'physical_files_removed': 0}
        importer.atomic_write(journal, importer.canonical_json(receipt))
        importer.atomic_write(state['support_registry_path'], pointer_raw)
        if state['support_registry_path'].read_bytes() != pointer_raw:
            raise ValueError('pointer readback failed; inspect prepared transaction')
        receipt['state'] = 'committed'
        importer.atomic_write(journal, importer.canonical_json(receipt))
    print(json.dumps({'state': receipt['state'], 'transaction': tx,
                      'preview_count': len(plan['rows']), 'physical_files_removed': 0}))


if __name__ == '__main__':
    main()
