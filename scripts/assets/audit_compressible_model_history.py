"""Identify model history files additionally referenced by active consumers."""
import json
from pathlib import Path

import vault_storage as storage
from audit_active_archive_references import catalog_references
from audit_prior_source_catalogs import referenced


def audit(vault, inventory):
    vault = vault.resolve(strict=True)
    mp = vault / 'metadata/asset-import-registry.v1.json'
    sp = vault / 'metadata/asset-source-support-registry.v1.json'
    mr, sr = mp.read_bytes(), sp.read_bytes()
    if storage.sha(mr) != inventory['registry_sha256']:
        raise ValueError('model registry changed')
    targets = {r['path'].casefold() for r in inventory['rows']}
    if len(targets) != len(inventory['rows']):
        raise ValueError('duplicate historical path')
    pointer = json.loads(sr)
    source_path = storage.confined(vault, vault / pointer['path'])
    source = source_path.read_bytes()
    if storage.sha(source) != pointer['sha256']:
        raise ValueError('source catalog changed')
    blocked = referenced(json.loads(source), source_path, vault, targets)
    catalogs = {}
    for pack, entry in sorted(json.loads(mr)['packs'].items()):
        for name in ('details.v1.json', 'profiles.v1.json'):
            path = storage.confined(vault, vault / entry['path'] / name)
            raw = path.read_bytes()
            if storage.sha(raw) != entry['files'][name]:
                raise ValueError('active model metadata changed')
            doc = json.loads(raw)
            blocked.update(referenced(doc, path, vault, targets))
            if name == 'details.v1.json':
                for ref in set(catalog_references(doc)):
                    cat = storage.confined(vault, Path(ref))
                    if cat in catalogs:
                        continue
                    data = cat.read_bytes()
                    catalogs[cat] = storage.sha(data)
                    blocked.update(referenced(json.loads(data), cat, vault, targets))
    overlay = storage.confined(vault, vault / 'metadata/unity-shared-overlay-registry.v1.json')
    overlay_raw = overlay.read_bytes()
    for entry in json.loads(overlay_raw)['overlays']:
        path = storage.confined(vault, vault / entry['manifest'])
        raw = path.read_bytes()
        if storage.sha(raw) != entry['sha256']:
            raise ValueError('overlay changed')
        blocked.update(item['vault_path'].casefold() for item in json.loads(raw)['files']
                       if item['vault_path'].casefold() in targets)
    if (mp.read_bytes() != mr or sp.read_bytes() != sr or overlay.read_bytes() != overlay_raw
            or any(storage.sha(path.read_bytes()) != sha for path, sha in catalogs.items())):
        raise ValueError('active references changed')
    return {'state': 'audited', 'model_registry_sha256': storage.sha(mr), 'source_registry_sha256': storage.sha(sr),
            'overlay_registry_sha256': storage.sha(overlay_raw), 'blocked_paths': sorted(blocked),
            'eligible_paths': sorted(targets - blocked), 'promotion_catalogs': len(catalogs),
            'limitations': 'Historic readers require deployed gzip support; other direct consumers require restoration.'}


if __name__ == '__main__':
    vault = (Path(__file__).resolve().parents[2] / 'OpenRPG_AssetVault')
    work = (Path(__file__).resolve().parents[2] / '.build/asset-conversion')
    data = json.loads((work / 'compressible-model-history-20261115.json').read_bytes())
    result = audit(vault, data)
    with (work / 'compressible-model-history-audit-20261115.json').open('x', encoding='utf8') as out:
        json.dump(result, out, indent=2)
        out.write('\n')
    print(json.dumps({'eligible': len(result['eligible_paths']), 'active_references': len(result['blocked_paths']),
                      'promotion_catalogs': result['promotion_catalogs']}))
