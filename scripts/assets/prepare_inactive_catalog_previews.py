"""Prepare lossless preview redirects for inactive entries in a live catalog.

This only creates a derived catalog on the work disk. It never publishes a
registry, changes a Vault file, or authorizes removing previews.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path

from audit_active_archive_references import catalog_references
from prepare_variant_metadata_transition import encoded
import vault_storage as storage


def derive_catalog(document, catalog_path, vault, pairs, active_ids):
    """Change only preview_vault on uniquely identified inactive entries."""
    updated = copy.deepcopy(document)
    assets = updated.get('assets')
    if not isinstance(assets, list):
        raise ValueError('catalog assets missing')
    by_id = {}
    for item in assets:
        ident = item.get('id')
        if not isinstance(ident, str) or ident in by_id:
            raise ValueError('invalid or duplicate catalog identity')
        by_id[ident] = item
    seen = set()
    for pair in pairs:
        old, keep = Path(pair['old']), Path(pair['retained'])
        if not old.is_absolute() or not keep.is_absolute() or not old.is_relative_to(vault) or not keep.is_relative_to(vault) or old == keep:
            raise ValueError('preview mapping outside Vault')
        matches = [item for item in assets if isinstance(item.get('preview'), str) and
                   str(catalog_path.parent/Path(item['preview'])).casefold() == str(old).casefold()]
        if len(matches) != 1:
            raise ValueError('preview reference not unique')
        item = matches[0]
        if item['id'] in active_ids or item['id'] in seen:
            raise ValueError('preview identity is active or repeated')
        if item.get('preview_sha256') != pair['sha256'] or 'preview_vault' in item:
            raise ValueError('preview pin or existing redirect differs')
        item['preview_vault'] = keep.relative_to(vault).as_posix()
        seen.add(item['id'])
    if not seen:
        raise ValueError('no preview redirects')
    return updated, sorted(seen)


def prepare(vault, audit_path, catalog_path, output):
    vault = vault.resolve(strict=True)
    catalog_path = storage.confined(vault, catalog_path)
    audit_raw = audit_path.read_bytes()
    audit = json.loads(audit_raw)
    registry = storage.confined(vault, vault/'metadata/asset-import-registry.v1.json')
    before = registry.read_bytes()
    reg = json.loads(before)
    active_ids = set()
    active_catalog_users = []
    def all_ids(value):
        if isinstance(value, dict):
            if isinstance(value.get('id'), str):
                yield value['id']
            for child in value.values():
                yield from all_ids(child)
        elif isinstance(value, list):
            for child in value:
                yield from all_ids(child)
    for pack, entry in reg['packs'].items():
        raw = storage.confined(vault, vault/entry['path']/'details.v1.json').read_bytes()
        if storage.sha(raw) != entry['files']['details.v1.json']:
            raise ValueError('active metadata SHA changed')
        for card in json.loads(raw)['assets']:
            active_ids.update(all_ids(card))
            if any(x.casefold() == str(catalog_path).casefold() for x in catalog_references(card)):
                active_catalog_users.append({'id':card['id'], 'pack':pack})
    if not active_catalog_users:
        raise ValueError('catalog is no longer active')
    pairs = []
    for row in audit['rows']:
        if str(catalog_path).casefold() not in {x.casefold() for x in row['references']}:
            continue
        old = storage.confined(vault, vault/row['old'])
        keep = storage.confined(vault, vault/row['retained'])
        for path in (old, keep):
            with storage.locked_source(path, share_delete=False) as stream:
                if hashlib.file_digest(stream, 'sha256').hexdigest() != row['sha256']:
                    raise ValueError('preview SHA changed')
        pairs.append({'old':str(old), 'retained':str(keep), 'sha256':row['sha256']})
    original = catalog_path.read_bytes()
    derived, ids = derive_catalog(json.loads(original), catalog_path, vault, pairs, active_ids)
    if registry.read_bytes() != before or catalog_path.read_bytes() != original or audit_path.read_bytes() != audit_raw:
        raise ValueError('inputs changed')
    if output.exists():
        raise ValueError('stage exists')
    output.mkdir()
    raw = encoded(derived)
    (output/'catalog.json').write_bytes(raw)
    result = {'state':'prepared_only', 'catalog':str(catalog_path),
              'catalog_sha256':storage.sha(original), 'derived_sha256':storage.sha(raw),
              'registry_sha256':storage.sha(before), 'inactive_ids':ids,
              'active_catalog_users':active_catalog_users, 'pairs':pairs,
              'limitations':'Not published, reader unqualified, no files removed.'}
    (output/'plan.json').write_bytes(encoded(result))
    return result


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'audit', 'catalog', 'output'):
        p.add_argument('--'+name, type=Path, required=True)
    a = p.parse_args()
    root = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if a.output.resolve(strict=False).parent != root:
        p.error('output must be a direct child of the asset work root')
    result = prepare(a.vault, a.audit, a.catalog, a.output)
    print(json.dumps({'state':result['state'], 'previews':len(result['pairs']),
                      'active_catalog_users':len(result['active_catalog_users'])}))
