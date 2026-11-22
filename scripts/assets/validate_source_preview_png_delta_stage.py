"""Independently regenerate and validate a staged source-preview migration."""
import importlib.util
import json
from pathlib import Path

import stage_source_preview_png_deltas as stage_tool
import vault_storage as storage


def main():
    work = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
    stage = work / 'source-preview-png-deltas-stage-20261115'
    classification_path = work / 'active-preview-pixel-color-classification-20261115.json'
    vault = Path(r'F:\OpenRPG_AssetVault').resolve(strict=True)
    importer_path = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts\source_support_import.py')
    spec = importlib.util.spec_from_file_location('source_support_import', importer_path)
    importer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(importer)
    plan_raw = (stage / 'plan.json').read_bytes()
    plan = json.loads(plan_raw)
    catalog_raw = (stage / 'catalog.json').read_bytes()
    if storage.sha(catalog_raw) != plan['new_catalog_sha256']:
        raise ValueError('stage catalog SHA mismatch')
    catalog, fresh = stage_tool.prepare(vault, json.loads(classification_path.read_bytes()))
    if fresh['rows'] != plan['rows'] or fresh['skipped'] != plan['skipped'] or catalog != json.loads(catalog_raw):
        raise ValueError('independent regeneration differs')
    state = importer.load_state(vault)
    if (storage.sha(state['support_registry_raw']) != plan['source_registry_sha256']
            or storage.sha(state['asset_registry_raw']) != plan['model_registry_sha256']):
        raise ValueError('registries changed')
    owners = {row['owner'] for row in plan['rows']}
    print(f'Validating source and previews for {len(owners)} owners', flush=True)
    result = importer.validate_catalog(catalog, vault, state['packs'], state['model_ids'], owners)
    if ((vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != state['support_registry_raw']
            or (vault / 'metadata/asset-import-registry.v1.json').read_bytes() != state['asset_registry_raw']):
        raise ValueError('registry changed during validation')
    proof = {'state': 'stage_validated_only', 'plan_sha256': storage.sha(plan_raw),
             'catalog_sha256': storage.sha(catalog_raw), 'importer_sha256': storage.sha(importer_path.read_bytes()),
             'owners': len(owners), 'original_pngs_reconstructed': len(plan['rows']),
             'validation': result,
             'limitations': 'No Studio live test, publication, deletion or external consumer qualification.'}
    with (stage / 'validation.json').open('x', encoding='utf8') as out:
        json.dump(proof, out, indent=2)
        out.write('\n')
    print(json.dumps(proof))


if __name__ == '__main__':
    main()
