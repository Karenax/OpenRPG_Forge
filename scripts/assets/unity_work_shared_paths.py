"""Resolve and restore SHA-pinned duplicate paths in a historical Unity work tree.

The retained files remain ordinary files. Unity projects must be restored or
materialized before tools that require direct physical paths open them.
This reader never removes a file and does not itself authorize retirement.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath

import vault_storage as storage


def relative(value):
    if not isinstance(value, str) or not value or '\\' in value or ':' in value:
        raise ValueError('invalid work-tree relative path')
    path = PurePosixPath(value)
    if path.is_absolute() or any(p in ('.', '..') for p in path.parts):
        raise ValueError('path outside work tree')
    return path


class WorkSourceOverlay:
    def __init__(self, root, manifest, expected_sha256):
        self.root = Path(root).resolve(strict=True)
        self.manifest = Path(manifest).resolve(strict=True)
        self.raw = self.manifest.read_bytes()
        if not storage.valid_hex(expected_sha256, 64) or storage.sha(self.raw) != expected_sha256:
            raise ValueError('manifest SHA differs')
        document = json.loads(self.raw)
        if document.get('schema') != 'openrpg.unity-work-shared-paths.v1':
            raise ValueError('invalid work overlay schema')
        if Path(document.get('work_root', '')).resolve(strict=True) != self.root:
            raise ValueError('work root differs')
        self.rows = {}
        for row in document.get('files', []):
            old, kept = relative(row.get('old')), relative(row.get('retained'))
            key = old.as_posix().casefold()
            if (key in self.rows or old == kept or not storage.valid_hex(row.get('sha256'), 64)
                    or type(row.get('bytes')) is not int or row['bytes'] < 0):
                raise ValueError('invalid or duplicate mapping')
            self.rows[key] = (old, kept, row['sha256'], row['bytes'])
        if not self.rows:
            raise ValueError('empty work overlay')
        if set(self.rows) & {r[1].as_posix().casefold() for r in self.rows.values()}:
            raise ValueError('retained path is also retired')
        self.protected_metadata = {}
        for item in document.get('protected_metadata', []):
            path = relative(item.get('path'))
            pin = item.get('sha256')
            if not path.as_posix().casefold().endswith('.meta') or not storage.valid_hex(pin, 64):
                raise ValueError('invalid protected Unity metadata')
            key = path.as_posix().casefold()
            if key in self.protected_metadata or key in self.rows:
                raise ValueError('duplicate or retired Unity metadata')
            self.protected_metadata[key] = (path, pin)

    def _entry(self, logical):
        if self.manifest.read_bytes() != self.raw:
            raise ValueError('manifest changed')
        key = relative(logical).as_posix().casefold()
        if key not in self.rows:
            raise ValueError('path not covered')
        return self.rows[key]

    def _destination(self, old):
        path = self.root.joinpath(*old.parts)
        storage.confined(self.root, path.parent)
        return path

    def open_retained(self, logical):
        _, kept, pin, size = self._entry(logical)
        path = storage.confined(self.root, self.root.joinpath(*kept.parts))
        return path, pin, size

    def verify(self, logical):
        old, _, _, _ = self._entry(logical)
        self._verify_original_metadata(old)
        path, pin, size = self.open_retained(logical)
        with storage.locked_source(path, share_delete=False) as stream:
            if os.fstat(stream.fileno()).st_size != size or hashlib.file_digest(stream, 'sha256').hexdigest() != pin:
                raise ValueError('retained file changed')
        return path

    def _verify_original_metadata(self, old):
        metadata = self.protected_metadata.get((old.as_posix() + '.meta').casefold())
        if metadata is not None:
            meta_path = storage.confined(self.root, self.root.joinpath(*metadata[0].parts))
            with storage.locked_source(meta_path, share_delete=False) as stream:
                if hashlib.file_digest(stream, 'sha256').hexdigest() != metadata[1]:
                    raise ValueError('protected Unity metadata changed')

    def restore(self, logical):
        old, _, _, _ = self._entry(logical)
        self._verify_original_metadata(old)
        path = self._destination(old)
        source, pin, size = self.open_retained(logical)
        with storage.locked_source(source, share_delete=False) as stream:
            if os.fstat(stream.fileno()).st_size != size or hashlib.file_digest(stream, 'sha256').hexdigest() != pin:
                raise ValueError('retained file changed')
            stream.seek(0)
            # Exclusive creation refuses even an existing symlink and cannot
            # overwrite an independently modified Unity asset.
            created = False
            try:
                with path.open('xb') as output:
                    created = True
                    digest = hashlib.sha256()
                    while chunk := stream.read(1024 * 1024):
                        output.write(chunk)
                        digest.update(chunk)
                    output.flush()
                    os.fsync(output.fileno())
                if digest.hexdigest() != pin or path.stat().st_size != size:
                    raise ValueError('restored file differs')
                if self.manifest.read_bytes() != self.raw:
                    raise ValueError('manifest changed during restore')
            except BaseException:
                if created:
                    path.unlink(missing_ok=True)
                raise
        return path

    def restore_all(self):
        """Restore missing paths, refusing any pre-existing conflicting asset."""
        pending = []
        for old, _, pin, size in self.rows.values():
            logical = old.as_posix()
            self.verify(logical)
            target = self._destination(old)
            if target.exists():
                existing = storage.confined(self.root, target)
                with storage.locked_source(existing, share_delete=False) as stream:
                    if os.fstat(stream.fileno()).st_size != size or hashlib.file_digest(stream, 'sha256').hexdigest() != pin:
                        raise ValueError('existing work file differs: ' + logical)
            else:
                pending.append(logical)
        return [self.restore(logical) for logical in pending]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('verify', 'restore', 'restore-all'))
    parser.add_argument('--work-root', type=Path, required=True)
    parser.add_argument('--manifest', type=Path, required=True)
    parser.add_argument('--manifest-sha256', required=True)
    parser.add_argument('--path', help='Logical path relative to work root')
    args = parser.parse_args()
    overlay = WorkSourceOverlay(args.work_root, args.manifest, args.manifest_sha256)
    if args.action == 'restore-all':
        if args.path:
            parser.error('--path is not used with restore-all')
        result = overlay.restore_all()
        print(json.dumps({'state': 'restored', 'files': len(result)}))
    else:
        if not args.path:
            parser.error('--path is required')
        result = getattr(overlay, args.action)(args.path)
        print(json.dumps({'state': args.action + 'd', 'path': str(result)}))


if __name__ == '__main__':
    main()
