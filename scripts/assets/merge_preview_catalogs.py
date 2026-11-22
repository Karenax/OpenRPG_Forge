"""Merge compatible preview redirects without discarding either catalog's data.

This helper operates on in-memory documents. Callers must independently verify
the referenced Vault files and SHA-256 values before publishing a result.
"""
import copy
from pathlib import PurePosixPath


def _redirect(value):
    if not isinstance(value, str) or not value or '\\' in value or ':' in value:
        raise ValueError('invalid Vault preview path')
    path = PurePosixPath(value)
    if path.is_absolute() or any(part in ('.', '..') for part in path.parts):
        raise ValueError('Vault preview escapes root')
    return value


def merge_preview_catalogs(first, second):
    """Combine non-conflicting preview_vault fields; reject all other changes."""
    if not isinstance(first, dict) or not isinstance(second, dict):
        raise ValueError('catalogs must be objects')
    if {k: v for k, v in first.items() if k != 'assets'} != {k: v for k, v in second.items() if k != 'assets'}:
        raise ValueError('catalog metadata differs')
    left, right = first.get('assets'), second.get('assets')
    if not isinstance(left, list) or not isinstance(right, list):
        raise ValueError('catalog assets must be lists')
    def index(items):
        result = {}
        for item in items:
            if not isinstance(item, dict) or not isinstance(item.get('id'), str) or item['id'] in result:
                raise ValueError('invalid or duplicate asset identity')
            result[item['id']] = item
        return result
    a, b = index(left), index(right)
    if set(a) != set(b):
        raise ValueError('catalog asset identities differ')
    result = copy.deepcopy(first)
    for item in result['assets']:
        other = b[item['id']]
        if {k: v for k, v in item.items() if k != 'preview_vault'} != {k: v for k, v in other.items() if k != 'preview_vault'}:
            raise ValueError('asset differs beyond preview redirect: '+item['id'])
        values = [_redirect(x['preview_vault']) for x in (item, other) if 'preview_vault' in x]
        if len(set(values)) > 1:
            raise ValueError('conflicting preview redirects: '+item['id'])
        if values:
            item['preview_vault'] = values[0]
    return result


def apply_preview_mappings(document, catalog_path, vault, mappings):
    """Apply exact old-path mappings while retaining all other catalog fields.

    The caller must validate both payloads and hashes and keep them stable.
    """
    from pathlib import Path
    catalog_path, vault = Path(catalog_path), Path(vault)
    if not catalog_path.is_absolute() or not catalog_path.is_relative_to(vault):
        raise ValueError('catalog outside Vault')
    lookup = {}
    for row in mappings:
        old, retained = Path(row['old']), Path(row['retained'])
        if (not old.is_absolute() or not retained.is_absolute() or old == retained or
                not old.is_relative_to(vault) or not retained.is_relative_to(vault)):
            raise ValueError('preview mapping outside Vault')
        key = str(old).casefold()
        if key in lookup:
            raise ValueError('duplicate preview mapping')
        lookup[key] = row
    result = copy.deepcopy(document); found = set()
    for item in result['assets']:
        preview = item.get('preview')
        if not isinstance(preview, str):
            continue
        raw = Path(preview)
        if raw.is_absolute() or '..' in raw.parts:
            raise ValueError('invalid catalog preview path')
        key = str(catalog_path.parent/raw).casefold()
        if key not in lookup:
            continue
        row = lookup[key]
        if key in found or item.get('preview_sha256') != row['sha256'] or 'preview_vault' in item:
            raise ValueError('preview mapping conflicts with catalog')
        item['preview_vault'] = Path(row['retained']).relative_to(vault).as_posix()
        found.add(key)
    if found != set(lookup):
        raise ValueError('preview mapping coverage differs')
    return result
