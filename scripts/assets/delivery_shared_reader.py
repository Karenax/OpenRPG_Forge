"""Verify a delivery entry via an explicit pinned full-package overlay.

Consumers must explicitly adopt this reader; it does not redirect filesystem
opens by itself and it does not publish manifests or authorize deletion.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path

import vault_storage as storage
from unity_shared_overlay import UnitySourceResolver, configured_resolver

ARENA_MANIFEST_SCHEMAS = {
    'openrpg.arena-metals-trim02a-dual-package.v1',
    'openrpg.arena-stairs-ab-pbr-package.v1',
    'openrpg.arena-trim01-trim02a-dual-package.v1',
    'openrpg.arena-trim02a-pbr-package.v1',
    'openrpg.arena-trim02a-repeat-slot-dual-package.v1',
    'openrpg.arena-hermeas-pbr-package.v1',
    'openrpg.arena-metals-pbr-package.v1',
    'openrpg.arena-metals-fabric-tarf-red-dual-package.v1',
    'openrpg.arena-trim01-trim02-dual-package.v1',
    'openrpg.arena-trim02-pbr-package.v1',
    'openrpg.arena-weapons-pbr-package.v1',
    'openrpg.arena-wood-paintings-dual-package.v1',
    'openrpg.arena-european-beech-static-package.v1',
    'openrpg.arena-sand-pbr-package.v1',
    'openrpg.arena-trim02-a-tint-pbr-package.v1',
    'openrpg.arena-bigflag-red-dual-package.v1',
    'openrpg.arena-bigflag-blue-dual-package.v1',
    'openrpg.arena-flagpole-pbr-package.v1',
    'openrpg.arena-pillar-a-pbr-package.v1',
    'openrpg.arena-rock-pbr-package.v1',
    'openrpg.arena-shield-pbr-package.v1',
    'openrpg.arena-statue-o-pbr-package.v1',
    'openrpg.arena-thinflag-red-pbr-package.v1',
    'openrpg.arena-trim01-pbr-package.v1',
    'openrpg.arena-wood-pbr-package.v1',
    'openrpg.gothic-book01-pilot-package.v1',
}


class DeliverySharedReader:
    def __init__(self, vault, manifest_path, manifest_sha):
        self.resolver = UnitySourceResolver(vault, manifest_path, manifest_sha)
        self._load_manifest()

    @classmethod
    def from_package(cls, vault, package):
        vault = Path(vault).resolve(strict=True)
        package = Path(package).resolve(strict=True)
        resolver = configured_resolver(vault, package)
        if resolver is None or resolver.source_root != package:
            raise ValueError('complete delivery overlay is not published')
        result = cls.__new__(cls)
        result.resolver = resolver
        result._load_manifest()
        return result

    def _load_manifest(self):
        keys = self.resolver.entries
        names = [x for x in ('delivery-manifest.v1.json', 'manifest.v1.json', 'copy-manifest.v1.json', 'native-delivery-verification.v2.json', 'delivery-verification.v1.json', 'ssd-delivery-verification.v1.json') if x in keys]
        if len(names) != 1:
            raise ValueError('delivery manifest missing or ambiguous')
        with self.resolver.open_verified(names[0]) as f:
            manifest = json.load(f)
        schema = manifest.get('schema')
        if names[0] == 'delivery-manifest.v1.json' and schema == 'openrpg.source-authored-frame-preserving-delivery-manifest.v1':
            items = manifest.get('files', [])
            fields = ('relative', 'source_sha256', 'size_bytes')
        elif names[0] == 'delivery-manifest.v1.json' and schema == 'openrpg.dungeon-variant47-delivery-manifest.v1':
            items = manifest.get('payload', [])
            fields = ('path', 'sha256', 'bytes')
        elif names[0] == 'manifest.v1.json' and schema in ARENA_MANIFEST_SCHEMAS:
            items = manifest.get('payload', [])
            fields = ('path', 'sha256', 'bytes')
        elif names[0] == 'copy-manifest.v1.json' and schema in ('openrpg.cyber-hdrp-basic-portable378-copy-manifest.v2', 'openrpg.cyber-hdrp-basic-exact11-copy-manifest.v1'):
            items = manifest.get('files', [])
            fields = ('path', 'sha256', 'bytes')
        elif names[0] == 'native-delivery-verification.v2.json' and schema == 'openrpg.native-f-delivery-verification.v2' and manifest.get('passed') is True:
            items = manifest.get('file_records', [])
            fields = ('path', 'sha256', 'bytes')
        elif names[0] == 'delivery-verification.v1.json' and schema == 'openrpg.hdrp17-material-correction-delivery.v1' and manifest.get('passed') is True:
            items = manifest.get('files', [])
            fields = ('path', 'sha256', 'bytes')
        elif names[0] == 'ssd-delivery-verification.v1.json' and schema is None and manifest.get('passed') is True:
            items = manifest.get('files', [])
            fields = ('path', 'sha256', 'bytes')
        else:
            raise ValueError('unsupported delivery manifest')
        if not isinstance(items, list):
            raise ValueError('invalid delivery entries')
        self.entries = {}
        for row in items:
            if not isinstance(row, dict):
                raise ValueError('invalid delivery entry')
            rel = UnitySourceResolver._relative(row.get(fields[0])).as_posix()
            key = rel.casefold()
            pin, size = row.get(fields[1]), row.get(fields[2])
            if key in self.entries or not storage.valid_hex(pin, 64) or type(size) is not int or size < 0:
                raise ValueError('invalid delivery entry')
            self.entries[key] = (rel, pin, size)
        if not self.entries:
            raise ValueError('empty delivery manifest')

    def _read_entry(self, relative, destination=None):
        key = UnitySourceResolver._relative(relative).as_posix().casefold()
        if key not in self.entries or key not in self.resolver.entries:
            raise ValueError('delivery entry is not present in overlay')
        rel, expected, size = self.entries[key]
        physical = self.resolver.entries[key][0]
        digest = hashlib.sha256()
        total = 0
        if destination is not None and destination.exists():
            raise ValueError('destination already exists')
        created = False
        try:
            # Keep the physical envelope locked while resolving logical chunks.
            with self.resolver.open_verified(rel):
                path = storage.confined(self.resolver.vault, self.resolver.vault / physical)
                output = destination.open('xb') if destination is not None else None
                created = output is not None
                try:
                    for block in storage.chunks(self.resolver.vault, path, limit=max(size, 1)):
                        total += len(block)
                        digest.update(block)
                        if output is not None:
                            output.write(block)
                    if output is not None:
                        output.flush()
                        os.fsync(output.fileno())
                finally:
                    if output is not None:
                        output.close()
            if (digest.hexdigest(), total) != (expected, size):
                raise ValueError('logical delivery entry differs')
        except Exception:
            if created:
                destination.unlink()
            raise
        return {'relative':rel, 'sha256':expected, 'bytes':size}

    def verify_entry(self, relative):
        return self._read_entry(relative)

    def export_entry(self, relative, destination):
        """Export one verified ordinary file without overwriting existing data."""
        destination = Path(destination)
        if not destination.is_absolute() or not destination.parent.is_dir():
            raise ValueError('destination must be an absolute path with an existing parent')
        return self._read_entry(relative, destination)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--package', type=Path, required=True)
    parser.add_argument('--entry', required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(DeliverySharedReader.from_package(args.vault,args.package).export_entry(args.entry,args.output)))
