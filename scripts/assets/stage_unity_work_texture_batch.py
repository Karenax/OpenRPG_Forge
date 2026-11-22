"""Prepare the next bounded set of exact historical Unity texture copies."""
import argparse
import hashlib
import json
from pathlib import Path

import vault_storage as storage

WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
ROOT = Path(r'F:\OpenRPG_ImportWork\hivemind-run')
LEADS = WORK / 'pipeline-index-asset-guid-meta-exact-leads-20261115.json'


def stage(output, limit, extension='.png', exclusions=None):
    work, root = WORK.resolve(strict=True), ROOT.resolve(strict=True)
    output = Path(output)
    if output.parent.resolve(strict=True) != work or output.exists() or not 1 <= limit <= 200 or extension not in ('.png', '.fbx', '.exr', '.tga', '.hdr', '.prefab', '.mat', '.asset', '.terrainlayer', '.shadersubgraph', '.shadergraph', '.controller', '.anim', '.cs', '.lighting', '.vfx'):
        raise ValueError('invalid batch output or size')
    raw = LEADS.read_bytes()
    inventory = json.loads(raw)
    if inventory.get('state') != 'historical_index_leads':
        raise ValueError('invalid historical inventory')
    blocked = set()
    if exclusions is not None:
        exclusion_path = Path(exclusions).resolve(strict=True)
        if exclusion_path.parent != work:
            raise ValueError('exclusion audit must be in the work directory')
        audit = json.loads(exclusion_path.read_bytes())
        if audit.get('state') != 'classified' or not isinstance(audit.get('blocked_paths'), list):
            raise ValueError('invalid active-reference exclusions')
        blocked = {str(value).replace('\\', '/').casefold() for value in audit['blocked_paths']}
    choices = sorted((row for row in inventory['rows'] if row['suffix'] == extension),
                     key=lambda row: -row['hdrp']['bytes'])
    rows, assets, skipped = [], [], []
    for item in choices:
        if len(assets) == limit:
            break
        old, kept = Path(item['hdrp']['path']), Path(item['urp']['path'])
        normalized_old = str(old).replace('\\', '/').casefold()
        if normalized_old in blocked or normalized_old + '.meta' in blocked:
            skipped.append({'path': item['normalized_path'], 'reason': 'active_reference'})
            continue
        states = [Path(str(p) + suffix).is_file() for p in (old, kept) for suffix in ('', '.meta')]
        if not all(states):
            skipped.append({'path': item['normalized_path'], 'old': states[:2], 'retained': states[2:]})
            continue
        old, kept = storage.confined(root, old), storage.confined(root, kept)
        guid = item['hdrp']['guid']
        files = []
        for suffix, sha, size in (('', item['hdrp']['sha256'], item['hdrp']['bytes']),
                                  ('.meta', item['meta_sha256'], item['meta_bytes'])):
            left = storage.confined(root, Path(str(old) + suffix))
            right = storage.confined(root, Path(str(kept) + suffix))
            for path in (left, right):
                with storage.locked_source(path, share_delete=False) as stream:
                    if path.stat().st_size != size or hashlib.file_digest(stream, 'sha256').hexdigest() != sha:
                        raise ValueError('texture or metadata changed: ' + str(path))
            if suffix == '.meta' and ('guid: ' + guid).encode() not in left.read_bytes():
                raise ValueError('metadata GUID differs')
            files.append({'old': left.relative_to(root).as_posix(), 'retained': right.relative_to(root).as_posix(),
                          'sha256': sha, 'bytes': size})
        rows.extend(files)
        assets.append({'guid': guid, 'old': str(old), 'retained': str(kept), 'family': item['hdrp']['index']})
        if len(assets) % 25 == 0:
            print(f'Prepared {len(assets)}/{limit} {extension} pairs', flush=True)
    if LEADS.read_bytes() != raw:
        raise ValueError('inventory changed during preparation')
    if not assets:
        return {'state': 'no_candidates', 'skipped': len(skipped)}
    document = {'schema': 'openrpg.unity-work-shared-paths.v1', 'work_root': str(root),
                'files': rows, 'assets': assets, 'extension': extension, 'state': 'prepared_only', 'skipped_missing': skipped,
                'limits': 'Asset bytes and metadata verified; active references and consumers not yet qualified.'}
    encoded = (json.dumps(document, indent=2) + '\n').encode('utf8')
    with output.open('xb') as stream:
        stream.write(encoded)
        stream.flush()
    return {'state': 'prepared_only', 'assets': len(assets), 'files': len(rows),
            'bytes': sum(row['bytes'] for row in rows), 'sha256': storage.sha(encoded),
            'skipped': len(skipped)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--limit', type=int, default=100)
    parser.add_argument('--extension', choices=('.png', '.fbx', '.exr', '.tga', '.hdr', '.prefab', '.mat', '.asset', '.terrainlayer', '.shadersubgraph', '.shadergraph', '.controller', '.anim', '.cs', '.lighting', '.vfx'), default='.png')
    parser.add_argument('--exclusions', type=Path)
    args = parser.parse_args()
    print(json.dumps(stage(args.output, args.limit, args.extension, args.exclusions)), flush=True)
