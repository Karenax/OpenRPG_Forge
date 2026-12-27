"""Join open workbook tasks to pinned active Vault profiles, read-only.

No model payload is opened. Profile declarations do not qualify physics,
clearance, conversion or publication. All automatic skips remain blocked.
"""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
import math
from pathlib import Path
import re

import plan_workbook_family_resume as workbook
import vault_storage as storage


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def measured(profile):
    geometry = profile.get('geometry')
    dimensions = geometry.get('dimensions_meters') if isinstance(geometry, dict) else None
    return (profile.get('readiness') == 'geometry-measured' and isinstance(dimensions, dict)
            and all(type(dimensions.get(axis)) in (int, float) and math.isfinite(dimensions[axis])
                    and dimensions[axis] >= 0 for axis in ('x', 'y', 'z')))


def join(path, workbook_pin, vault, registry_pin):
    tasks = []
    workbook.read_plan(path, workbook_pin, on_open=lambda cells: tasks.append(cells))
    vault = Path(vault).absolute()
    registry_path = storage.confined(vault, vault / 'metadata/asset-import-registry.v1.json')
    raw = registry_path.read_bytes()
    if not storage.valid_hex(registry_pin, 64) or digest(raw) != registry_pin:
        raise ValueError('registry SHA-256 differs')
    registry = json.loads(raw)
    wanted = defaultdict(set)
    for row in tasks:
        if row.get('J') and row.get('K'):
            wanted[row['K']].add(row['J'])
    profiles, files = {}, []
    for pack, identities in sorted(wanted.items()):
        entry = registry['packs'].get(pack)
        if entry is None:
            continue
        file = storage.confined(vault, vault / entry['path'] / 'profiles.v1.json')
        expected = entry['files']['profiles.v1.json']
        data = file.read_bytes()
        if not storage.valid_hex(expected, 64) or digest(data) != expected:
            raise ValueError('profile SHA-256 differs: ' + pack)
        files.append((file, expected, len(data)))
        document = json.loads(data)
        if document.get('schema_version') != 1 or not isinstance(document.get('profiles'), list):
            raise ValueError('invalid profile document: ' + pack)
        seen = set()
        for profile in document['profiles']:
            identity = profile.get('external_id')
            if identity in seen:
                raise ValueError('duplicate profile identity: ' + pack)
            seen.add(identity)
            if identity in identities:
                profiles[(pack, identity)] = profile
    counts, groups = Counter(), Counter()
    for row in tasks:
        profile = profiles.get((row.get('K'), row.get('J')))
        historical_hash = row.get('Q', '').lower()
        if not row.get('J') or not row.get('K'):
            status = 'no-pointer'
        elif profile is None:
            status = 'profile-missing'
        elif (re.fullmatch(r'[0-9a-f]{64}', historical_hash)
              and historical_hash != profile.get('model_content_sha256')):
            status = 'historical-hash-differs'
        else:
            status = 'profile-matched'
        counts[status] += 1
        family, geometry, readiness = 'unknown', 'unknown', 'unknown'
        if status == 'profile-matched':
            value = profile.get('family')
            family = value if isinstance(value, str) and value else 'unknown'
            value = profile.get('readiness')
            readiness = value if isinstance(value, str) and value else 'unknown'
            if measured(profile):
                geometry = 'measured-in-profile'
        groups[(row['C'], row['E'], family, geometry, readiness, status)] += 1
    if registry_path.read_bytes() != raw:
        raise ValueError('registry changed during join')
    for file, expected, _ in files:
        if storage.sha(file.read_bytes()) != expected:
            raise ValueError('profile changed during join')
    return {'schema': 'openrpg.workbook-family-profile-join.v1', 'read_only': True,
            'workbook_sha256': workbook_pin, 'registry_sha256': registry_pin,
            'tasks': len(tasks), 'profile_files': len(files), 'profile_bytes': sum(x[2] for x in files),
            'pointer_status': dict(sorted(counts.items())), 'qualified_skips': 0,
            'groups': [{'pack': p, 'source_state': s, 'family': f, 'geometry': g,
                        'readiness': r, 'pointer_status': t, 'physics': 'unknown',
                        'decision': 'blocked', 'tasks': count}
                       for (p, s, f, g, r, t), count in sorted(groups.items())]}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--workbook', required=True, type=Path)
    parser.add_argument('--workbook-sha256', required=True)
    parser.add_argument('--vault', required=True, type=Path)
    parser.add_argument('--registry-sha256', required=True)
    args = parser.parse_args()
    print(json.dumps(join(args.workbook, args.workbook_sha256, args.vault, args.registry_sha256),
                     ensure_ascii=False, sort_keys=True))
