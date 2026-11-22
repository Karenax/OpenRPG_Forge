"""Bind an already deployed, tested reader to a prepared counterpart stage."""
import hashlib
import json
from pathlib import Path

ROOT = Path(r'E:\OpenRPG_Forge')
WORK = ROOT / '.build/asset-conversion'
SCRIPTS = ROOT / 'OpenRPG_Forge-Rust/scripts/assets'
STAGE = WORK / 'source-model-counterparts-bulk-stage-20261115'
PILOT = WORK / 'olympus-floor-source-counterparts-stage-20261115/reader-qualification.json'
STUDIO = ROOT / '.build/frontend/studio-native/forge-studio.exe'
IMPORTERS = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts')
TEST_BINARY = ROOT / '.build/cargo-target/debug/deps/forge_studio_frontend-50ad7e74bc875323.exe'
NATIVE_LOG = WORK / 'bulk-counterpart-native-test-20261115.log'
IMPORTER_LOG = WORK / 'model-source-counterpart-importer-candidate/guard-tests.log'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    old = json.loads(PILOT.read_bytes())
    stage = json.loads((STAGE / 'stage.json').read_bytes())
    if stage['state'] != 'prepared_only' or stage['source_count'] != 2375:
        raise ValueError('unexpected stage')
    for key, path in [('studio_sha256', STUDIO),
                      ('model_importer_sha256', IMPORTERS / 'asset_import.py'),
                      ('source_importer_sha256', IMPORTERS / 'source_support_import.py')]:
        if sha(path) != old[key]:
            raise ValueError(f'deployed reader changed: {key}')
    native = NATIVE_LOG.read_text(encoding='utf8')
    guard = IMPORTER_LOG.read_text(encoding='utf8')
    if ('converted_counterpart_keeps_source_details_and_search_identity ... ok' not in native
            or '1 passed; 0 failed' not in native
            or 'Ran 2 tests' not in guard or 'OK' not in guard
            or sha(IMPORTER_LOG) != old['importer_log_sha256']):
        raise ValueError('test evidence missing or changed')
    proof = {'state': 'ready', 'stage_sha256': sha(STAGE / 'stage.json'),
             'studio_sha256': sha(STUDIO),
             'model_importer_sha256': sha(IMPORTERS / 'asset_import.py'),
             'source_importer_sha256': sha(IMPORTERS / 'source_support_import.py'),
             'publisher_sha256': sha(SCRIPTS / 'publish_model_source_counterparts.py'),
             'stager_sha256': sha(SCRIPTS / 'stage_model_source_counterparts.py'),
             'native_test': 'passed', 'importer_tests': 'passed',
             'native_log': str(NATIVE_LOG), 'native_log_sha256': sha(NATIVE_LOG),
             'importer_log': str(IMPORTER_LOG), 'importer_log_sha256': sha(IMPORTER_LOG),
             'native_test_binary': str(TEST_BINARY), 'native_test_binary_sha256': sha(TEST_BINARY)}
    target = STAGE / 'reader-qualification.json'
    with target.open('x', encoding='utf8') as output:
        json.dump(proof, output, indent=2)
        output.write('\n')
    print('Reader qualification prepared; publisher revalidates stage and deployed receipt.')


if __name__ == '__main__':
    main()
