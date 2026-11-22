"""Install tested source-counterpart readers under the Vault writer locks.

The prior executable, importers and storage receipt are backed up for rollback.
No catalog pointers, model files or original sources are changed.
"""
import argparse
import json
import os
import sys
import uuid
from pathlib import Path

import vault_storage as storage
import stage_model_source_counterparts as stager
import publish_model_source_counterparts as publisher
from publish_variant_transition import exclusive_storage_lock

OLD_MODEL_IMPORTER = '5ef23b46ab9bff47cb76b457a39b8f26149901cb839a6920690ad13ffe218748'
OLD_SOURCE_IMPORTER = '1024bae958c520409abbd2defff5cf59e009233c104bf507bfe51941d986f6c1'


def replace_bytes(path, data):
    temp = path.with_name(path.name + '.partial-' + uuid.uuid4().hex)
    try:
        with temp.open('xb') as stream:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        if temp.read_bytes() != data:
            raise ValueError('installation readback mismatch')
        os.replace(temp, path)
    finally:
        if temp.exists():
            temp.unlink()


def install(vault, stage, candidate_studio, studio, candidate_dir, installed_dir,
            native_log, storage_log, importer_log, asset_tests, source_tests, publisher_tests, test_binary,
            expected_studio_sha, expected_test_sha, expected_model_sha, expected_source_sha, importer):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    allowed = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if not stage.is_relative_to(allowed):
        raise ValueError('stage outside conversion workspace')
    manifest_raw = (stage / 'stage.json').read_bytes()
    manifest = json.loads(manifest_raw)
    native = native_log.read_text(encoding='utf8')
    storage_tests = storage_log.read_text(encoding='utf8')
    guards = importer_log.read_text(encoding='utf8')
    if (manifest.get('state') != 'prepared_only'
            or 'converted_counterpart_keeps_source_details_and_search_identity ... ok' not in native
            or '1 passed; 0 failed' not in native
            or 'compacted_vault_model_keeps_library_pins_and_exports_real_glb ... ok' not in storage_tests
            or 'source_graph_private_export_reads_compacted_model_and_refuses_tampered_program ... ok' not in storage_tests
            or 'Ran 2 tests' not in guards or 'OK' not in guards
            or 'Ran 27 tests' not in asset_tests.read_text(encoding='utf8')
            or 'Ran 2 tests' not in source_tests.read_text(encoding='utf8')
            or 'Ran 12 tests' not in publisher_tests.read_text(encoding='utf8')
            or 'OK' not in publisher_tests.read_text(encoding='utf8')):
        raise ValueError('reader qualification tests missing')
    if 'OK' not in asset_tests.read_text(encoding='utf8') or 'OK' not in source_tests.read_text(encoding='utf8'):
        raise ValueError('importer test failure')
    candidates = {'studio': candidate_studio.read_bytes(),
                  'asset_import.py': (candidate_dir / 'asset_import.py').read_bytes(),
                  'source_support_import.py': (candidate_dir / 'source_support_import.py').read_bytes()}
    if (storage.sha(candidates['studio']) != expected_studio_sha
            or storage.sha(test_binary.read_bytes()) != expected_test_sha
            or storage.sha(candidates['asset_import.py']) != expected_model_sha
            or storage.sha(candidates['source_support_import.py']) != expected_source_sha):
        raise ValueError('candidate differs from tested reader or importer')
    targets = {'studio': studio, 'asset_import.py': installed_dir / 'asset_import.py',
               'source_support_import.py': installed_dir / 'source_support_import.py'}
    receipt_path = vault / '.forge-storage/deployed-readers.v1.json'
    backup = stage / 'reader-install-backup'
    if backup.exists() or (stage / 'reader-install.json').exists():
        raise ValueError('installation already prepared')
    proof = {'state': 'ready', 'stage_sha256': storage.sha(manifest_raw),
             'studio_sha256': storage.sha(candidates['studio']),
             'model_importer_sha256': storage.sha(candidates['asset_import.py']),
             'source_importer_sha256': storage.sha(candidates['source_support_import.py']),
             'publisher_sha256': storage.sha(Path(publisher.__file__).read_bytes()),
             'stager_sha256': storage.sha(Path(stager.__file__).read_bytes()),
             'installer_sha256': storage.sha(Path(__file__).read_bytes()),
             'native_test': 'passed', 'importer_tests': 'passed',
             'native_log': str(native_log), 'native_log_sha256': storage.sha(native_log.read_bytes()),
             'importer_log': str(importer_log), 'importer_log_sha256': storage.sha(importer_log.read_bytes()),
             'native_test_binary': str(test_binary), 'native_test_binary_sha256': storage.sha(test_binary.read_bytes())}
    proof_path = stage / 'reader-qualification.json'
    if proof_path.exists():
        raise ValueError('qualification proof already exists')
    with importer.locked(vault), exclusive_storage_lock(vault):
        old_receipt = receipt_path.read_bytes()
        receipt = json.loads(old_receipt)
        storage.verify_deployed_readers(receipt, vault, Path(receipt['reader_cli']))
        if Path(receipt['studio']).resolve(strict=True) != studio.resolve(strict=True):
            raise ValueError('installed Studio does not match receipt')
        previous = {key: path.read_bytes() for key, path in targets.items()}
        if (storage.sha(previous['asset_import.py']) != OLD_MODEL_IMPORTER
                or storage.sha(previous['source_support_import.py']) != OLD_SOURCE_IMPORTER):
            raise ValueError('installed importer changed since preparation')
        if (storage.sha((vault / 'metadata/asset-import-registry.v1.json').read_bytes()) != manifest['model_registry_sha256']
                or storage.sha((vault / 'metadata/asset-source-support-registry.v1.json').read_bytes()) != manifest['source_registry_sha256']):
            raise ValueError('catalog changed since staging')
        backup.mkdir()
        for key, data in previous.items():
            (backup / ('studio.exe' if key == 'studio' else key)).write_bytes(data)
        (backup / 'deployed-readers.json').write_bytes(old_receipt)
        journal = {'state': 'prepared', 'old': {k: storage.sha(b) for k, b in previous.items()},
                   'new': {k: storage.sha(b) for k, b in candidates.items()},
                   'old_receipt_sha256': storage.sha(old_receipt)}
        install_path = stage / 'reader-install.json'
        replace_bytes(install_path, json.dumps(journal, indent=2).encode())
        try:
            for key in ('asset_import.py', 'source_support_import.py', 'studio'):
                if targets[key].read_bytes() != previous[key]:
                    raise ValueError('installed reader changed during swap')
                replace_bytes(targets[key], candidates[key])
            if receipt_path.read_bytes() != old_receipt:
                raise ValueError('reader receipt changed during swap')
            updated = dict(receipt)
            updated['studio_sha256'] = storage.sha(candidates['studio'])
            updated['qualification_tests'] = list(receipt.get('qualification_tests', [])) + [str(native_log), str(storage_log)]
            updated['scope'] = 'Storage and source-counterpart reader tests; no runtime or visual equivalence implied.'
            pilot_path = stage / 'storage-reader-qualification.json'
            pilot = {'state': 'passed', 'studio_sha256': updated['studio_sha256'],
                     'native_test_binary_sha256': expected_test_sha,
                     'storage_test_log_sha256': storage.sha(storage_log.read_bytes()),
                     'reader_cli_sha256': updated['reader_cli_sha256'],
                     'python_import_reader_sha256': updated['python_import_reader_sha256'],
                     'storage_writer_sha256': updated['storage_writer_sha256'],
                     'temporary_files_removed': True,
                     'limitations': 'Native isolated storage fixture tests; no interactive rendering or runtime qualification.'}
            with pilot_path.open('xb') as f:
                f.write((json.dumps(pilot, indent=2) + '\n').encode())
            updated['qualification_pilot'] = str(pilot_path)
            storage.atomic_json(receipt_path, updated)
            storage.verify_deployed_readers(updated, vault, Path(updated['reader_cli']))
            with proof_path.open('xb') as f:
                f.write((json.dumps(proof, indent=2) + '\n').encode())
                f.flush()
                os.fsync(f.fileno())
            journal['state'] = 'committed'
            replace_bytes(install_path, json.dumps(journal, indent=2).encode())
        except Exception:
            for key, data in previous.items():
                replace_bytes(targets[key], data)
            replace_bytes(receipt_path, old_receipt)
            if proof_path.exists():
                proof_path.unlink()
            journal['state'] = 'rolled_back'
            replace_bytes(install_path, json.dumps(journal, indent=2).encode())
            raise
    return {'state': 'committed', 'studio_sha256': proof['studio_sha256'], 'proof': str(proof_path)}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'stage', 'candidate-studio', 'studio', 'candidate-dir', 'installed-dir',
                 'native-log', 'storage-log', 'importer-log', 'asset-tests', 'source-tests', 'publisher-tests', 'test-binary'):
        p.add_argument('--' + name, type=Path, required=True)
    for name in ('expected-studio-sha', 'expected-test-sha', 'expected-model-sha', 'expected-source-sha'):
        p.add_argument('--' + name, required=True)
    a = p.parse_args()
    sys.path.insert(0, str(a.installed_dir.resolve(strict=True)))
    import asset_import
    print(json.dumps(install(a.vault, a.stage, a.candidate_studio, a.studio, a.candidate_dir,
                             a.installed_dir, a.native_log, a.storage_log, a.importer_log,
                             a.asset_tests, a.source_tests, a.publisher_tests, a.test_binary,
                             a.expected_studio_sha, a.expected_test_sha, a.expected_model_sha,
                             a.expected_source_sha, asset_import)))


if __name__ == '__main__':
    main()
