"""Audit active consumers of a staged cross-owner preview consolidation."""
import json
import argparse
from pathlib import Path

import vault_storage as storage
from audit_active_archive_references import catalog_references
from retire_relinked_source_copies import contains_reference
from unity_shared_overlay import assert_no_shared_payload_references


def strip_reconstruction(value):
    if isinstance(value, dict):
        return {k: strip_reconstruction(v) for k, v in value.items()
                if k not in ('original_preview_reconstruction', 'preview_reconstruction_history')}
    if isinstance(value, list):
        return [strip_reconstruction(v) for v in value]
    return value


def referenced_targets(doc, path, vault, targets):
    if not contains_reference(doc, path, vault, targets):
        return set()
    return {target for target in targets if contains_reference(doc, path, vault, {target})}


def audit(vault, stage, published=False):
    vault = vault.resolve(strict=True)
    plan_raw = (stage / 'plan.json').read_bytes()
    plan = json.loads(plan_raw)
    mr = (vault / 'metadata/asset-import-registry.v1.json').read_bytes()
    sr = (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes()
    if ((not published and (storage.sha(mr) != plan['model_registry_sha256'] or storage.sha(sr) != plan['source_registry_sha256']))
            or (published and json.loads(sr).get('sha256') != plan['new_catalog_sha256'])):
        raise ValueError('registry changed')
    source = (stage / 'catalog.json').read_bytes()
    if storage.sha(source) != plan['new_catalog_sha256']:
        raise ValueError('source stage changed')
    targets = {row['old'].casefold() for row in plan['rows']}
    if len(targets) != len(plan['rows']):
        raise ValueError('duplicate paths')
    blocked = referenced_targets(strip_reconstruction(json.loads(source)), stage / 'catalog.json', vault, targets)
    catalogs = {}
    for pack, entry in sorted(json.loads(mr)['packs'].items()):
        for name in ('details.v1.json', 'profiles.v1.json'):
            live_path = storage.confined(vault, vault / entry['path'] / name)
            live_raw = live_path.read_bytes()
            if storage.sha(live_raw) != entry['files'][name]:
                raise ValueError('active model metadata changed')
            path, raw = live_path, live_raw
            if name == 'details.v1.json' and pack in plan['packs']:
                pin = plan['packs'][pack]
                path, raw = stage / pin['file'], (stage / pin['file']).read_bytes()
                if storage.sha(raw) != pin['sha256']:
                    raise ValueError('staged model metadata changed')
                if published and live_raw != raw:
                    raise ValueError('published model details differ from stage')
            doc = json.loads(raw)
            blocked.update(referenced_targets(strip_reconstruction(doc), path, vault, targets))
            if name == 'details.v1.json':
                for ref in set(catalog_references(doc)):
                    catalog = storage.confined(vault, Path(ref))
                    if catalog in catalogs:
                        continue
                    data = catalog.read_bytes()
                    catalogs[catalog] = storage.sha(data)
                    blocked.update(referenced_targets(json.loads(data), catalog, vault, targets))
    assert_no_shared_payload_references(vault, targets - blocked)
    if any(storage.sha(p.read_bytes()) != sha for p, sha in catalogs.items()):
        raise ValueError('promotion catalog changed')
    if ((vault / 'metadata/asset-import-registry.v1.json').read_bytes() != mr
            or (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != sr):
        raise ValueError('registries changed during audit')
    return {'state': 'active_consumers_clear' if not blocked else 'blocked_paths_identified', 'plan_sha256': storage.sha(plan_raw),
            'model_registry_sha256': storage.sha(mr), 'source_registry_sha256': storage.sha(sr),
            'candidates': len(targets), 'blocked_paths': sorted(blocked), 'promotion_catalogs': len(catalogs),
            'limitations': 'Historical revisions, inactive consumers, external tools and processes excluded.'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--stage', type=Path, required=True)
    args = parser.parse_args()
    vault = Path(r'F:\OpenRPG_AssetVault')
    stage = args.stage
    result = audit(vault, stage)
    with (stage / 'consumer-audit.json').open('x', encoding='utf8') as out:
        json.dump(result, out, indent=2)
        out.write('\n')
    print(json.dumps(result))
