"""Install tested model-history gzip readers with transactional rollback."""
import copy
import json
import sys
from pathlib import Path

import vault_storage as storage
from install_model_source_counterpart_readers import replace_bytes
from publish_variant_transition import exclusive_storage_lock

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion\model-history-gzip-importer-candidate')
SCRIPTS = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts')
STUDIO = Path(r'E:\OpenRPG_Forge\.build\frontend\studio-native\forge-studio.exe')
CANDIDATE_STUDIO = Path(r'E:\OpenRPG_Forge\.build\cargo-target\debug\forge-studio.exe')
NATIVE_TEST = Path(r'E:\OpenRPG_Forge\.build\cargo-target\debug\deps\forge_studio_frontend-15f55da317f74b11.exe')
HISTORY_LOG = Path(r'F:\OpenRPG_Forge\Preuves-et-analyses\actives\asset-source-model-consolidation\historical-gzip-suite-20261115.log')
IMPORTER_OLD = '692c80e09bc8961adf92240fa5d194ec4170d10e6d031ff6cb125d616d67a8cb'
IMPORTER_NEW = '8d17d0efcaff88f0644fb6ccc5a4c2fc2fa0b0fa03747e549c0327356b24637e'
STUDIO_NEW = '8f1c3f4cc1565b34fc3023a3004abd2c1413115c5ba897dc8deee4c129f1d822'
TEST_NEW = '398d608dc20ee2226157e7d2598f6861998abadc6033801fdfa8a52851faa149'


def main():
    vault = VAULT.resolve(strict=True)
    candidate = (WORK / 'asset_import.py').read_bytes()
    binary = CANDIDATE_STUDIO.read_bytes()
    history = HISTORY_LOG.read_text(encoding='utf8')
    native = (WORK / 'native-guards.log').read_text(encoding='utf8')
    imports = (WORK / 'asset-import-tests.log').read_text(encoding='utf8')
    guards = (WORK / 'guard-tests.log').read_text(encoding='utf8')
    live = (WORK / 'live-native-tests.log').read_text(encoding='utf8')
    if (storage.sha(candidate) != IMPORTER_NEW or storage.sha(binary) != STUDIO_NEW
            or storage.sha(NATIVE_TEST.read_bytes()) != TEST_NEW
            or 'compressed_historical_metadata_keeps_saved_models_and_rejects_corruption ... ok' not in history
            or '5 passed; 0 failed' not in history
            or 'Ran 29 tests' not in imports or 'OK' not in imports
            or 'Ran 2 tests' not in guards or 'OK' not in guards
            or 'Verified 8 converted-source aliases and 8 source previews' not in live
            or '1 passed; 0 failed' not in live
            or any(name + ' ... ok' not in native for name in (
                'compacted_vault_model_keeps_library_pins_and_exports_real_glb',
                'source_graph_private_export_reads_compacted_model_and_refuses_tampered_program',
                'converted_counterpart_keeps_source_details_and_search_identity'))):
        raise ValueError('candidate or test evidence differs')
    backup = WORK / 'reader-install-backup'
    if backup.exists() or (WORK / 'reader-install.json').exists():
        raise ValueError('installation already prepared')
    receipt_path = vault / '.forge-storage/deployed-readers.v1.json'
    sys.path.insert(0, str(SCRIPTS))
    import asset_import
    import source_support_import
    with asset_import.locked(vault), exclusive_storage_lock(vault):
        old_receipt = receipt_path.read_bytes()
        receipt = json.loads(old_receipt)
        storage.verify_deployed_readers(receipt, vault, Path(receipt['reader_cli']))
        if Path(receipt['studio']).resolve(strict=True) != STUDIO.resolve(strict=True):
            raise ValueError('deployed Studio differs')
        old_studio, old_importer = STUDIO.read_bytes(), (SCRIPTS / 'asset_import.py').read_bytes()
        if storage.sha(old_importer) != IMPORTER_OLD:
            raise ValueError('installed importer changed')
        backup.mkdir()
        for name, raw in (('forge-studio.exe', old_studio), ('asset_import.py', old_importer), ('storage-receipt.json', old_receipt)):
            (backup / name).write_bytes(raw)
            if (backup / name).read_bytes() != raw:
                raise ValueError('backup readback failed')
        record = {'state': 'prepared', 'previous_studio_sha256': storage.sha(old_studio),
                  'previous_importer_sha256': storage.sha(old_importer), 'studio_sha256': STUDIO_NEW,
                  'importer_sha256': IMPORTER_NEW, 'native_test_sha256': TEST_NEW,
                  'prior_receipt_sha256': storage.sha(old_receipt)}
        (WORK / 'reader-install.json').write_text(json.dumps(record, indent=2) + '\n', encoding='utf8')
        new_receipt = copy.deepcopy(receipt)
        new_receipt['studio_sha256'] = STUDIO_NEW
        new_receipt['qualification_tests'] += [str(HISTORY_LOG), str(WORK / 'native-guards.log'),
                                                str(WORK / 'live-native-tests.log')]
        new_receipt['scope'] = 'Storage, source aliases and gzip historical metadata reader tests; no runtime or visual equivalence implied.'
        try:
            replace_bytes(STUDIO, binary)
            replace_bytes(SCRIPTS / 'asset_import.py', candidate)
            source_support_import.atomic_write(receipt_path, source_support_import.canonical_json(new_receipt))
            storage.verify_deployed_readers(new_receipt, vault, Path(new_receipt['reader_cli']))
            if storage.sha((SCRIPTS / 'asset_import.py').read_bytes()) != IMPORTER_NEW:
                raise ValueError('importer readback differs')
        except Exception:
            replace_bytes(STUDIO, old_studio)
            replace_bytes(SCRIPTS / 'asset_import.py', old_importer)
            source_support_import.atomic_write(receipt_path, old_receipt)
            storage.verify_deployed_readers(receipt, vault, Path(receipt['reader_cli']))
            raise
        record['state'] = 'installed'
        record['new_receipt_sha256'] = storage.sha(receipt_path.read_bytes())
        (WORK / 'reader-install.json').write_text(json.dumps(record, indent=2) + '\n', encoding='utf8')
    print(json.dumps({'state': 'installed', 'studio_sha256': STUDIO_NEW, 'importer_sha256': IMPORTER_NEW}))


if __name__ == '__main__':
    main()
