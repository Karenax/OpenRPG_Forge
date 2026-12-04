"""Read the pinned registry for deduplicated historical Unity work trees."""
import argparse
import json
from pathlib import Path

import vault_storage as storage
from unity_work_shared_paths import WorkSourceOverlay, relative

REGISTRY = 'metadata/unity-work-shared-paths-registry.v1.json'


def load(vault, work_root):
    vault = Path(vault).resolve(strict=True)
    work_root = Path(work_root).resolve(strict=True)
    path = storage.confined(vault, vault / REGISTRY)
    raw = path.read_bytes()
    document = json.loads(raw)
    if document.get('schema') != 'openrpg.unity-work-shared-paths-registry.v1':
        raise ValueError('invalid work overlay registry')
    entries = document.get('manifests')
    if not isinstance(entries, list):
        raise ValueError('invalid work overlay manifest list')
    overlays, seen, old_paths = [], set(), set()
    for entry in entries:
        if not isinstance(entry, dict) or set(entry) != {'manifest', 'sha256'}:
            raise ValueError('invalid work overlay registry entry')
        manifest = relative(entry['manifest'])
        key = manifest.as_posix().casefold()
        if key in seen:
            raise ValueError('duplicate work overlay manifest')
        seen.add(key)
        overlay = WorkSourceOverlay(work_root, storage.confined(vault, vault.joinpath(*manifest.parts)), entry['sha256'])
        if old_paths.intersection(overlay.rows):
            raise ValueError('overlapping work overlay mappings')
        old_paths.update(overlay.rows)
        overlays.append(overlay)
    retained = ({r[1].as_posix().casefold() for overlay in overlays for r in overlay.rows.values()}
                | {key for overlay in overlays for key in overlay.protected_metadata})
    if old_paths & retained:
        raise ValueError('retained work source is selected for retirement')
    if path.read_bytes() != raw:
        raise ValueError('work overlay registry changed')
    return path, raw, overlays


def assert_not_retained(vault, work_root, candidates):
    path, raw, overlays = load(vault, work_root)
    if json.loads(raw).get('retirement_protection_incomplete'):
        raise ValueError('Historical Unity protection manifests are missing; retirement cannot be verified')
    root = Path(work_root).resolve(strict=True)
    retained = ({str(root.joinpath(*r[1].parts)).casefold() for o in overlays for r in o.rows.values()}
                | {str(root.joinpath(*item[0].parts)).casefold() for o in overlays for item in o.protected_metadata.values()})
    from unity_work_archive_registry import load as load_archive
    _, _, archive_manifests = load_archive(vault, root)
    for _, _, document in archive_manifests:
        for row in document['rows']:
            source = root.joinpath(*relative(row['old']).parts)
            retained.add(str(source).casefold())
            retained.add(str(Path(str(source)+'.meta')).casefold())
    from unity_work_retained_registry import load as load_retained
    _, _, retained_manifests = load_retained(vault, root)
    for _, _, document in retained_manifests:
        for row in document['files']:
            retained.add(str(root.joinpath(*relative(row['path']).parts)).casefold())
    if retained & {str(Path(p)).casefold() for p in candidates}:
        raise ValueError('work file is retained by a shared Unity mapping')
    if path.read_bytes() != raw:
        raise ValueError('work overlay registry changed')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('restore-all',))
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--work-root', type=Path, required=True)
    parser.add_argument(
        '--archive-scratch', type=Path,
        default=Path(__file__).resolve().parents[2] / '.build' / 'asset-conversion',
    )
    args = parser.parse_args()
    path, raw, overlays = load(args.vault, args.work_root)
    restored = 0
    for overlay in overlays:
        if path.read_bytes() != raw:
            raise ValueError('work overlay registry changed')
        restored += len(overlay.restore_all())
    from unity_work_archive_registry import load as load_archive, restore_all as restore_archives
    _, _, archive_manifests = load_archive(args.vault, args.work_root)
    archived_restored = restore_archives(args.vault, args.work_root, args.archive_scratch)['files'] if archive_manifests else 0
    if path.read_bytes() != raw:
        raise ValueError('work overlay registry changed')
    state = 'restored' if overlays or archive_manifests else 'no_registered_recipes'
    print(json.dumps({'state': state, 'manifests': len(overlays), 'files': restored, 'archive_files': archived_restored}))


if __name__ == '__main__':
    main()
