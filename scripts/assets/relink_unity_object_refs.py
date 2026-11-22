"""Rewrite one GUID and local object IDs in Unity text; unknown IDs fail closed.

Caller supplies a verified bijective source-to-target ID map. This module does
not remove files, establish source equivalence, or edit Unity projects in place.
"""
import re

REFERENCE = re.compile(r'(\{fileID:\s*)(-?\d+)(,\s*guid:\s*)([a-fA-F0-9]{32})(\s*,\s*type:\s*\d+\s*\})')
GUID = re.compile(r'\b[0-9a-fA-F]{32}\b')


def relink(text, old_guid, new_guid, mapping):
    if not GUID.fullmatch(old_guid) or not GUID.fullmatch(new_guid) or old_guid.lower() == new_guid.lower():
        raise ValueError('invalid GUID pair')
    if (not isinstance(mapping, dict) or not mapping or
            any(not isinstance(a, str) or not re.fullmatch(r'-?\d+', a) or
                not isinstance(b, str) or not re.fullmatch(r'-?\d+', b) for a, b in mapping.items()) or
            len(set(mapping.values())) != len(mapping)):
        raise ValueError('invalid object ID mapping')
    if '100100000' in mapping and mapping['100100000'] != '100100000':
        raise ValueError('Unity prefab root ID must be preserved')
    ids = dict(mapping, **{'100100000': '100100000'})
    if len(set(ids.values())) != len(ids):
        raise ValueError('prefab root collides with a mapped object')
    counts = {}
    def replace(match):
        prefix, object_id, middle, guid, suffix = match.groups()
        if guid.casefold() != old_guid.casefold():
            return match.group(0)
        if object_id not in ids:
            raise ValueError('unmapped external Unity object ID: ' + object_id)
        counts[object_id] = counts.get(object_id, 0) + 1
        return prefix + ids[object_id] + middle + new_guid + suffix
    result = REFERENCE.sub(replace, text)
    # Reject GUID occurrences in unrecognized serializations rather than
    # silently leaving a partially migrated document.
    if re.search(r'(?i)\b' + re.escape(old_guid) + r'\b', result):
        raise ValueError('source GUID remains in unsupported context')
    if not counts:
        raise ValueError('no matching references')
    return result, counts
