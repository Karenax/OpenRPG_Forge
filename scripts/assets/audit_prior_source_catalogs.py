"""Classify historic source catalogs by active metadata and overlay references."""
import json
import os
from pathlib import Path

import vault_storage as storage
from audit_active_archive_references import catalog_references


def referenced(document, document_path, vault, targets):
    """Resolve absolute, Vault-relative and contextual relative file strings."""
    qualified = {(vault.as_posix() + '/' + target).casefold(): target for target in targets}
    found = set()
    def visit(value, context):
        if isinstance(value, dict):
            catalog = value.get('source_catalog')
            path = Path(catalog) if isinstance(catalog, str) else None
            if path is not None and path.is_absolute() and path.is_relative_to(vault):
                context = path
            for child in value.values():
                visit(child, context)
        elif isinstance(value, list):
            for child in value:
                visit(child, context)
        elif isinstance(value, str):
            text = value.replace('\\', '/').casefold().removeprefix('//?/')
            if text in targets:
                found.add(text)
            if text in qualified:
                found.add(qualified[text])
            if not text.endswith('.json'):
                return
            path = Path(text)
            if path.is_absolute():
                return
            bases = [vault]
            bases.extend(parent for parent in context.parents if parent != vault and parent.is_relative_to(vault))
            for base in bases:
                candidate = os.path.normpath(str(base / path)).replace('\\', '/').casefold()
                if candidate in qualified:
                    found.add(qualified[candidate])
    visit(document, document_path)
    return found


def audit(vault, inventory):
    vault = vault.resolve(strict=True)
    source_path = vault / 'metadata/asset-source-support-registry.v1.json'
    model_path = vault / 'metadata/asset-import-registry.v1.json'
    sr, mr = source_path.read_bytes(), model_path.read_bytes()
    if storage.sha(sr) != inventory['source_registry_sha256'] or storage.sha(mr) != inventory['model_registry_sha256']:
        raise ValueError('registry changed since inventory')
    targets = {r['path'].casefold() for r in inventory['rows']}
    pointer = json.loads(sr)
    source_catalog_path = storage.confined(vault, vault / pointer['path'])
    raw = source_catalog_path.read_bytes()
    if storage.sha(raw) != pointer['sha256']:
        raise ValueError('source catalog changed')
    blocked = referenced(json.loads(raw), source_catalog_path, vault, targets)
    catalogs = {}
    for pack, entry in sorted(json.loads(mr)['packs'].items()):
        for name in ('details.v1.json', 'profiles.v1.json'):
            path = storage.confined(vault, vault / entry['path'] / name)
            raw = path.read_bytes()
            if storage.sha(raw) != entry['files'][name]:
                raise ValueError('model metadata changed')
            doc = json.loads(raw)
            blocked.update(referenced(doc, path, vault, targets))
            if name == 'details.v1.json':
                for ref in set(catalog_references(doc)):
                    catalog = storage.confined(vault, Path(ref))
                    if catalog in catalogs:
                        continue
                    data = catalog.read_bytes()
                    catalogs[catalog] = storage.sha(data)
                    blocked.update(referenced(json.loads(data), catalog, vault, targets))
    overlay = storage.confined(vault, vault / 'metadata/unity-shared-overlay-registry.v1.json')
    overlay_raw = overlay.read_bytes()
    for entry in json.loads(overlay_raw)['overlays']:
        manifest = storage.confined(vault, vault / entry['manifest'])
        data = manifest.read_bytes()
        if storage.sha(data) != entry['sha256']:
            raise ValueError('overlay changed')
        for item in json.loads(data)['files']:
            path = item['vault_path'].casefold()
            if path in targets:
                blocked.add(path)
    if (overlay.read_bytes() != overlay_raw or source_path.read_bytes() != sr or model_path.read_bytes() != mr
            or any(storage.sha(path.read_bytes()) != pin for path, pin in catalogs.items())):
        raise ValueError('active input changed during audit')
    return {'state': 'audited', 'source_registry_sha256': storage.sha(sr),
            'model_registry_sha256': storage.sha(mr), 'overlay_registry_sha256': storage.sha(overlay_raw),
            'blocked_paths': sorted(blocked), 'eligible_paths': sorted(targets - blocked),
            'promotion_catalogs': len(catalogs),
            'limitations': 'Active metadata and registered overlays only; historical transaction references '
                           'require restoration before rollback and external consumers are not covered.'}


if __name__ == '__main__':
    vault = (Path(__file__).resolve().parents[2] / 'OpenRPG_AssetVault')
    work = (Path(__file__).resolve().parents[2] / '.build/asset-conversion')
    inventory = json.loads((work / 'prior-source-catalogs-inventory-20261115.json').read_bytes())
    result = audit(vault, inventory)
    output = work / 'prior-source-catalogs-active-audit-20261115.json'
    with output.open('x', encoding='utf8') as out:
        json.dump(result, out, indent=2)
        out.write('\n')
    print(json.dumps({'eligible': len(result['eligible_paths']), 'active_references': len(result['blocked_paths']),
                      'promotion_catalogs': result['promotion_catalogs']}))
