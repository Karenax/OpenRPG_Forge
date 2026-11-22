"""Inventory large same-extension, same-content files with different names.

Read-only: hash equality is a lead, not permission to delete. Traversal does
not follow reparse points. One sequential traversal and one sequential read
pass keep F: HDD access predictable.
"""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import stat

import vault_storage as storage

MIN_SIZE = 256 * 1024
SAMPLE = 64 * 1024


def inventory(vault, root, min_size=MIN_SIZE, max_size=None, extensions=None):
    if min_size < 1 or (max_size is not None and max_size < min_size):
        raise ValueError('invalid size bounds')
    extensions = {x.casefold() for x in extensions} if extensions else None
    vault = vault.resolve(strict=True)
    root = storage.confined(vault, root.resolve(strict=True))
    groups = collections.defaultdict(list)
    directories = files = skipped_reparse = 0
    pending = [root]
    while pending:
        directory = pending.pop(); directories += 1
        with os.scandir(directory) as scan:
            for entry in scan:
                info = entry.stat(follow_symlinks=False)
                if bool(getattr(info, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT) or entry.is_symlink():
                    skipped_reparse += 1
                elif entry.is_dir(follow_symlinks=False):
                    pending.append(Path(entry.path))
                elif entry.is_file(follow_symlinks=False):
                    files += 1
                    suffix=Path(entry.name).suffix.casefold()
                    if info.st_size >= min_size and (max_size is None or info.st_size <= max_size) and (extensions is None or suffix in extensions):
                        groups[(info.st_size, suffix)].append(Path(entry.path))
                else:
                    raise ValueError('unsupported filesystem entry: ' + entry.path)
    candidates = [paths for paths in groups.values() if len({p.name.casefold() for p in paths}) > 1]
    samples = collections.defaultdict(list)
    sampled = 0
    for paths in candidates:
        for path in sorted(paths, key=lambda p: str(p).casefold()):
            with storage.locked_source(storage.confined(vault, path), share_delete=False) as stream:
                before = os.fstat(stream.fileno())
                front = stream.read(SAMPLE)
                stream.seek(max(0, before.st_size - SAMPLE))
                back = stream.read(SAMPLE)
                after = os.fstat(stream.fileno())
                if (before.st_size, before.st_mtime_ns) != (after.st_size, after.st_mtime_ns):
                    raise ValueError('file changed during sampling: ' + str(path))
            samples[(before.st_size, path.suffix.casefold(), hashlib.sha256(front + back).hexdigest())].append(path)
            sampled += 1
    hashes = collections.defaultdict(list)
    full_hashed = 0
    for (size, suffix, _), paths in samples.items():
        if len({p.name.casefold() for p in paths}) < 2:
            continue
        for path in paths:
            with storage.locked_source(storage.confined(vault, path), share_delete=False) as stream:
                before = os.fstat(stream.fileno())
                sha = hashlib.file_digest(stream, 'sha256').hexdigest()
                after = os.fstat(stream.fileno())
                if (before.st_size, before.st_mtime_ns) != (after.st_size, after.st_mtime_ns) or before.st_size != size:
                    raise ValueError('file changed during hashing: ' + str(path))
            hashes[(size, suffix, sha)].append(path.relative_to(vault).as_posix())
            full_hashed += 1
    matches = [{'bytes':size,'extension':ext,'sha256':sha,'paths':sorted(paths,key=str.casefold)}
               for (size,ext,sha),paths in hashes.items()
               if len({Path(p).name.casefold() for p in paths}) > 1]
    matches.sort(key=lambda g:g['bytes']*(len(g['paths'])-1),reverse=True)
    return {'state':'inventory_only','root':root.relative_to(vault).as_posix(),'min_size':min_size,'max_size':max_size,'extensions':sorted(extensions) if extensions else None,
            'directories':directories,'files':files,'reparse_points_skipped':skipped_reparse,
            'sampled_files':sampled,'fully_hashed_files':full_hashed,'groups':matches,
            'limitations':'Physical SHA only; no metadata, dependency, consumer, or removal qualification.'}


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault',type=Path,required=True)
    parser.add_argument('--root',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--min-size',type=int,default=MIN_SIZE)
    parser.add_argument('--max-size',type=int)
    parser.add_argument('--extension',action='append',dest='extensions')
    args=parser.parse_args()
    result=inventory(args.vault,args.root,args.min_size,args.max_size,args.extensions)
    with args.output.open('x',encoding='utf8',newline='\n') as out:
        json.dump(result,out,ensure_ascii=False,indent=2);out.write('\n')
    print(json.dumps({'files':result['files'],'sampled':result['sampled_files'],
                      'fully_hashed':result['fully_hashed_files'],'groups':len(result['groups']),
                      'extra_files':sum(len(x['paths'])-1 for x in result['groups']),
                      'logical_bytes':sum(x['bytes']*(len(x['paths'])-1) for x in result['groups'])}))
