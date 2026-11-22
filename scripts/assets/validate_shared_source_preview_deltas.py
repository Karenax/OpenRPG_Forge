"""Regenerate and validate a prepared cross-owner preview migration."""
import importlib.util
import argparse
import json
from pathlib import Path

import stage_shared_source_preview_deltas as stager
import vault_storage as storage


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--stage', type=Path, required=True)
    args = parser.parse_args()
    vault = Path(r'F:\OpenRPG_AssetVault').resolve(strict=True)
    work = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
    stage = args.stage
    importer_path = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts\source_support_import.py')
    plan_raw = (stage / 'plan.json').read_bytes()
    plan = json.loads(plan_raw)
    catalog_raw = (stage / 'catalog.json').read_bytes()
    if storage.sha(catalog_raw) != plan['new_catalog_sha256']:
        raise ValueError('stage catalog changed')
    classification = json.loads((work / 'active-preview-pixel-color-classification-20261115.json').read_bytes())
    inventory = json.loads((work / 'active-preview-records-after-r01-20261115.json').read_bytes())
    catalog, docs, fresh = stager.prepare(vault, classification, inventory, plan.get('excluded_paths', []))
    for field in ('rows', 'reference_counts', 'changed_owners', 'skipped', 'model_registry_sha256',
                  'source_registry_sha256', 'old_catalog_sha256', 'excluded_paths'):
        if fresh[field] != plan[field]:
            raise ValueError('stage regeneration mismatch: ' + field)
    if stager.encode(catalog) != catalog_raw or set(docs) != set(plan['packs']):
        raise ValueError('stage contents differ')
    for pack, details in docs.items():
        entry = plan['packs'][pack]
        raw = (stage / entry['file']).read_bytes()
        if storage.sha(raw) != entry['sha256'] or stager.encode(details) != raw:
            raise ValueError('stage model details differ: ' + pack)
    spec = importlib.util.spec_from_file_location('source_support_import', importer_path)
    importer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(importer)
    state = importer.load_state(vault)
    if (storage.sha(state['support_registry_raw']) != plan['source_registry_sha256']
            or storage.sha(state['asset_registry_raw']) != plan['model_registry_sha256']):
        raise ValueError('registries changed')
    source_ids = {c['id'] for c in catalog['assets']}
    source_owners = set(plan['changed_owners']) & source_ids
    print(f'Validating {len(source_owners)} source owners and changed model aliases', flush=True)
    result = importer.validate_catalog(catalog, vault, state['packs'], state['model_ids'], source_owners)
    old_paths = {r['old'].casefold() for r in plan['rows']}
    aliases, caches = 0, {}
    for details in docs.values():
        for card in details['assets']:
            for alias in card.get('consolidated_sources', []):
                recovery = alias.get('original_preview_reconstruction', {})
                if recovery.get('original_path', '').casefold() not in old_paths:
                    continue
                original = alias['original_detail']
                importer.validate_entry(original, vault, state['packs'], state['model_ids'] - {original['id']}, caches)
                aliases += 1
    if ((vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != state['support_registry_raw']
            or (vault / 'metadata/asset-import-registry.v1.json').read_bytes() != state['asset_registry_raw']):
        raise ValueError('registries changed during validation')
    proof = {'state': 'stage_validated_only', 'plan_sha256': storage.sha(plan_raw),
             'catalog_sha256': storage.sha(catalog_raw), 'importer_sha256': storage.sha(importer_path.read_bytes()),
             'source_owners': len(source_owners), 'model_aliases': aliases,
             'original_pngs_reconstructed': len(plan['rows']), 'source_validation': result,
             'limitations': 'No native staged reader test, publication, deletion or consumer audit.'}
    with (stage / 'validation.json').open('x', encoding='utf8') as out:
        json.dump(proof, out, indent=2)
        out.write('\n')
    print(json.dumps(proof))


if __name__ == '__main__':
    main()
