"""Check staged preview retirements against active model and overlay consumers."""
import copy
import json
from pathlib import Path

import vault_storage as storage
from audit_active_archive_references import catalog_references
from retire_relinked_source_copies import contains_reference
from unity_shared_overlay import assert_no_shared_payload_references


def strip_reconstruction(value):
    if isinstance(value, dict):
        return {k: strip_reconstruction(v) for k, v in value.items() if k != 'original_preview_reconstruction'}
    if isinstance(value, list):
        return [strip_reconstruction(v) for v in value]
    return value


def audit(vault, work, published=False):
    vault = vault.resolve(strict=True)
    plan_raw = (work / 'plan.json').read_bytes()
    plan = json.loads(plan_raw)
    staged_raw = (work / 'catalog.json').read_bytes()
    if storage.sha(staged_raw) != plan['new_catalog_sha256']:
        raise ValueError('staged catalog changed')
    mp = vault / 'metadata/asset-import-registry.v1.json'
    sp = vault / 'metadata/asset-source-support-registry.v1.json'
    mr, sr = mp.read_bytes(), sp.read_bytes()
    if (storage.sha(mr) != plan['model_registry_sha256']
            or (not published and storage.sha(sr) != plan['source_registry_sha256'])
            or (published and json.loads(sr).get('sha256') != plan['new_catalog_sha256'])):
        raise ValueError('registry changed')
    targets = {row['old'].casefold() for row in plan['rows']}
    if len(targets) != len(plan['rows']):
        raise ValueError('duplicate paths')
    if contains_reference(strip_reconstruction(json.loads(staged_raw)), work / 'catalog.json', vault, targets):
        raise ValueError('staged source catalog still uses a candidate')
    checked = {}
    for pack, entry in sorted(json.loads(mr)['packs'].items()):
        for name in ('details.v1.json', 'profiles.v1.json'):
            path = storage.confined(vault, vault / entry['path'] / name)
            raw = path.read_bytes()
            if storage.sha(raw) != entry['files'][name]:
                raise ValueError('model metadata changed')
            doc = json.loads(raw)
            if contains_reference(doc, path, vault, targets):
                raise ValueError('active model metadata references a candidate: ' + pack)
            if name == 'details.v1.json':
                for ref in set(catalog_references(doc)):
                    catalog = storage.confined(vault, Path(ref))
                    if catalog in checked:
                        continue
                    data = catalog.read_bytes()
                    checked[catalog] = storage.sha(data)
                    if contains_reference(json.loads(data), catalog, vault, targets):
                        raise ValueError('active promotion catalog references a candidate: ' + str(catalog))
    assert_no_shared_payload_references(vault, targets)
    if any(storage.sha(path.read_bytes()) != sha for path, sha in checked.items()):
        raise ValueError('promotion catalog changed')
    if mp.read_bytes() != mr or sp.read_bytes() != sr:
        raise ValueError('registry changed during audit')
    return {'state': 'active_consumers_clear', 'plan_sha256': storage.sha(plan_raw),
              'model_registry_sha256': storage.sha(mr), 'source_registry_sha256': storage.sha(sr),
              'candidates': len(targets), 'promotion_catalogs': len(checked),
              'limitations': 'Excludes historical revisions, inactive consumers, external tools and processes.'}


def main():
    vault = Path(r'F:\OpenRPG_AssetVault')
    work = Path(r'E:\OpenRPG_Forge\.build\asset-conversion\source-preview-png-deltas-stage-20261115')
    result = audit(vault, work)
    with (work / 'consumer-audit.json').open('x', encoding='utf8') as out:
        json.dump(result, out, indent=2)
        out.write('\n')
    print(json.dumps(result))


if __name__ == '__main__':
    main()
