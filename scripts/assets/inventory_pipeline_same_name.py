"""Find physically identical HDRP/URP files with the same name and size.

Inventory only: matches do not establish compatible rights or consumers.
"""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import stat
import vault_storage as storage


def pipeline(path):
    # The nearest explicit directory wins: an URP subtree may live inside a
    # package whose name contains HDRP. A directory naming both is ambiguous.
    for part in reversed(path.parts[:-1]):
        part = part.casefold()
        hdrp, urp = 'hdrp' in part, 'urp' in part
        if hdrp != urp:
            return 'hdrp' if hdrp else 'urp'
        if hdrp:
            return None
    return None


def inventory(vault, root, min_size=262144, all_sides=False, extensions=None, max_size=None):
    vault = vault.resolve(strict=True)
    root = storage.confined(vault, root.resolve(strict=True))
    pending = [root]; buckets = collections.defaultdict(list); files = skipped = 0
    while pending:
        folder = pending.pop()
        with os.scandir(folder) as entries:
            for e in entries:
                info = e.stat(follow_symlinks=False)
                if e.is_symlink() or getattr(info, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                    skipped += 1
                elif e.is_dir(follow_symlinks=False):
                    pending.append(Path(e.path))
                elif e.is_file(follow_symlinks=False):
                    files += 1
                    path = Path(e.path); side = pipeline(path.relative_to(root))
                    if (side or all_sides) and info.st_size >= min_size and (max_size is None or info.st_size <= max_size) and (extensions is None or path.suffix.casefold() in extensions):
                        buckets[(e.name.casefold(), info.st_size)].append((path, side))
    sampled = collections.defaultdict(list); sample_count = full_count = 0
    for (name, size), rows in buckets.items():
        if (len(rows) < 2 if all_sides else {side for _, side in rows} != {'hdrp', 'urp'}):
            continue
        for path, side in sorted(rows, key=lambda x: str(x[0]).casefold()):
            with storage.locked_source(storage.confined(vault, path), share_delete=False) as f:
                before = os.fstat(f.fileno()); first = f.read(65536); f.seek(max(0, size-65536)); last = f.read(65536)
                after = os.fstat(f.fileno())
                if (before.st_size, before.st_mtime_ns) != (after.st_size, after.st_mtime_ns) or before.st_size != size:
                    raise ValueError('file changed while sampling')
            sampled[(name, size, hashlib.sha256(first+last).hexdigest())].append((path, side)); sample_count += 1
    exact = collections.defaultdict(list)
    for (name, size, sample), rows in sampled.items():
        if (len(rows) < 2 if all_sides else {side for _, side in rows} != {'hdrp', 'urp'}):
            continue
        for path, side in rows:
            with storage.locked_source(storage.confined(vault, path), share_delete=False) as f:
                before = os.fstat(f.fileno()); sha = hashlib.file_digest(f, 'sha256').hexdigest(); after = os.fstat(f.fileno())
                if (before.st_size, before.st_mtime_ns) != (after.st_size, after.st_mtime_ns) or before.st_size != size:
                    raise ValueError('file changed while hashing')
            exact[(name, size, sha)].append({'path':path.relative_to(vault).as_posix(), 'side':side}); full_count += 1
    groups = [{'name':name, 'bytes':size, 'sha256':sha, 'files':rows} for (name,size,sha),rows in exact.items()
              if (len(rows) >= 2 if all_sides else {row['side'] for row in rows} == {'hdrp','urp'})]
    groups.sort(key=lambda x:x['bytes']*(len(x['files'])-1), reverse=True)
    return {'state':'inventory_only', 'root':root.relative_to(vault).as_posix(), 'files':files, 'min_size':min_size, 'max_size':max_size, 'all_sides':all_sides, 'extensions':sorted(extensions) if extensions is not None else None,
            'skipped_reparse':skipped, 'sampled':sample_count, 'fully_hashed':full_count, 'groups':groups,
            'limitations':('Same filename and physical SHA only; no rights or dependency qualification.' if all_sides
                           else 'Path-name pipeline heuristic and physical SHA only; no rights or dependency qualification.')}


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'root', 'output'):
        p.add_argument('--'+name, required=True, type=Path)
    p.add_argument('--min-size', type=int, default=262144)
    p.add_argument('--max-size', type=int, help='include files up to this size in bytes')
    p.add_argument('--all-sides', action='store_true', help='compare equal names irrespective of pipeline')
    p.add_argument('--extension', action='append', help='limit to this extension, e.g. .fbx; repeat as needed')
    a = p.parse_args()
    if a.min_size < 1 or (a.max_size is not None and a.max_size < a.min_size):
        p.error('invalid size range')
    extensions={x.casefold() for x in a.extension} if a.extension else None
    if extensions and any(not x.startswith('.') or '/' in x or '\\' in x for x in extensions):
        p.error('extensions must start with a dot and contain no path separators')
    result = inventory(a.vault, a.root, a.min_size, a.all_sides, extensions, a.max_size)
    with a.output.open('x', encoding='utf8') as f:
        json.dump(result, f, ensure_ascii=False, indent=2); f.write('\n')
    print(json.dumps({k:result[k] for k in ('files','skipped_reparse','sampled','fully_hashed')} |
                     {'groups':len(result['groups']), 'extra_files':sum(len(x['files'])-1 for x in result['groups'])}))
