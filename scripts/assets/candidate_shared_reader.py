"""Read candidate package files and bounded resource ranges through an overlay.

This reader does not publish overlays or modify candidate packages. Existing
consumers must explicitly adopt it before physical source paths can be removed.
"""
import argparse
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import tempfile

import vault_storage as storage
import candidate_legacy_models
from unity_shared_overlay import UnitySourceResolver, configured_resolver

# Material catalog includes individual image payloads larger than 16 MiB.
MAX_RANGE = 64 * 1024 * 1024


class CandidateSharedReader:
    def __init__(self, vault, manifest, expected_sha256):
        self.reader = UnitySourceResolver(vault, manifest, expected_sha256)

    @classmethod
    def from_package(cls, vault, package):
        """Use a published, SHA-pinned overlay covering the entire package."""
        vault = Path(vault).resolve(strict=True)
        package = Path(package).resolve(strict=True)
        resolver = configured_resolver(vault, package)
        if resolver is None or resolver.source_root != package:
            raise ValueError('complete candidate package overlay is not published')
        result = cls.__new__(cls)
        result.reader = resolver
        return result

    @contextlib.contextmanager
    def open(self, relative):
        key = UnitySourceResolver._relative(relative).as_posix().casefold()
        actual = self.reader.entries.get(key)
        if (actual is not None and key in self.reader.model_aliases and
                not (self.reader.vault / actual[0]).exists()):
            # The old file was a raw GLB. Recreate an ordinary seekable GLB
            # for byte-oriented consumers; the temporary closes on all exits.
            work = os.environ.get('OPENRPG_IMPORT_WORK') or None
            with tempfile.SpooledTemporaryFile(max_size=8 * 1024 * 1024, dir=work) as stream:
                for block in self._iter_alias_model(key, actual[1]):
                    stream.write(block)
                stream.seek(0)
                yield stream
            return
        if actual is not None and key.endswith('.glb') and not (self.reader.vault/actual[0]).exists():
            recipe, _, registry_sha = candidate_legacy_models.load_published_recipe_by_path(
                self.reader.vault, actual[0])
            raw = candidate_legacy_models.descriptor_envelope(self.reader.vault, recipe, actual[1], actual[2])
            with io.BytesIO(raw) as stream:
                yield stream
            if storage.sha((self.reader.vault/'metadata/candidate-variant-views.v1.json').read_bytes()) != registry_sha:
                raise ValueError('candidate recipe registry changed during read')
            return
        with self.reader.open_verified(relative) as stream:
            yield stream

    def _iter_alias_model(self, key, expected_sha256):
        actual = self.reader.entries.get(key)
        alias = self.reader.model_aliases.get(key)
        if actual is None or alias is None or actual[1] != expected_sha256:
            raise ValueError('logical model alias identity differs')
        if self.reader.manifest_path.read_bytes() != self.reader.manifest_raw:
            raise ValueError('overlay manifest changed')
        relative, physical_sha, physical_bytes = alias
        path = storage.confined(self.reader.vault, self.reader.vault / relative)
        with storage.locked_source(path, share_delete=False) as stream:
            if os.fstat(stream.fileno()).st_size != physical_bytes or hashlib.file_digest(stream, 'sha256').hexdigest() != physical_sha:
                raise ValueError('logical model alias descriptor changed')
            descriptor = storage.read_descriptor(self.reader.vault, path)
            if descriptor is None or descriptor['sha256'] != expected_sha256 or descriptor['bytes'] != actual[2]:
                raise ValueError('logical model alias descriptor differs')
            digest = hashlib.sha256()
            size = 0
            for block in storage.chunks(self.reader.vault, path):
                size += len(block)
                if size > actual[2]:
                    raise ValueError('logical model alias exceeds expected size')
                digest.update(block)
                yield block
            if size != actual[2] or digest.hexdigest() != expected_sha256:
                raise ValueError('logical model alias content differs')
            if self.reader.manifest_path.read_bytes() != self.reader.manifest_raw:
                raise ValueError('overlay manifest changed during read')

    def read_range(self, relative, offset, length, expected_sha256):
        if (type(offset) is not int or type(length) is not int or offset < 0 or
                length < 0 or length > MAX_RANGE or not storage.valid_hex(expected_sha256, 64)):
            raise ValueError('invalid candidate resource range')
        with self.open(relative) as stream:
            stream.seek(0, 2)
            if offset + length > stream.tell():
                raise ValueError('candidate resource range outside file')
            stream.seek(offset)
            payload = stream.read(length)
        if len(payload) != length or hashlib.sha256(payload).hexdigest() != expected_sha256:
            raise ValueError('candidate resource range SHA differs')
        return payload

    @contextlib.contextmanager
    def open_diagnostic_image(self, image):
        """Resolve a catalog diagnostic image through the package overlay."""
        if not isinstance(image, dict):
            raise ValueError('invalid diagnostic image')
        value = image.get('file')
        if not isinstance(value, str):
            raise ValueError('invalid diagnostic image path')
        pin = image.get('sha256')
        if not storage.valid_hex(pin, 64):
            raise ValueError('diagnostic image pin differs')
        if Path(value).is_absolute():
            path = storage.confined(self.reader.vault, Path(value))
            with storage.locked_source(path, share_delete=False) as stream:
                if hashlib.file_digest(stream, 'sha256').hexdigest() != pin:
                    raise ValueError('diagnostic image content differs')
                stream.seek(0)
                yield stream
            return
        logical = UnitySourceResolver._relative(value).as_posix()
        actual = self.reader.entries.get(logical.casefold())
        if actual is None or actual[1] != pin:
            raise ValueError('diagnostic image pin differs')
        with self.open(logical) as stream:
            if hashlib.file_digest(stream, 'sha256').hexdigest() != pin:
                raise ValueError('diagnostic image content differs')
            stream.seek(0)
            yield stream

    def iter_logical_model(self, relative, expected_sha256):
        """Stream a pinned GLB, including a published historical candidate recipe."""
        logical = UnitySourceResolver._relative(relative).as_posix()
        if Path(logical).suffix.casefold() != '.glb' or not storage.valid_hex(expected_sha256, 64):
            raise ValueError('invalid candidate model request')
        actual = self.reader.entries.get(logical.casefold())
        if (actual is not None and logical.casefold() in self.reader.model_aliases and
                not (self.reader.vault / actual[0]).exists()):
            yield from self._iter_alias_model(logical.casefold(), expected_sha256)
            return
        if actual is not None and (self.reader.vault/actual[0]).exists():
            with self.open(logical):
                digest = hashlib.sha256()
                for block in storage.chunks(self.reader.vault, self.reader.vault/actual[0]):
                    digest.update(block)
                    yield block
                if digest.hexdigest() != expected_sha256:
                    raise ValueError('candidate logical model SHA differs')
            return
        if actual is not None:
            recipe, pin, registry_sha = candidate_legacy_models.load_published_recipe_by_path(self.reader.vault, actual[0])
            if pin != expected_sha256:
                raise ValueError('historical candidate SHA differs')
            candidate_legacy_models.descriptor_envelope(self.reader.vault, recipe, actual[1], actual[2])
            yield from candidate_legacy_models.chunks(self.reader.vault, recipe, expected_sha256)
            pointer = self.reader.vault/'metadata/candidate-variant-views.v1.json'
            if storage.sha(pointer.read_bytes()) != registry_sha:
                raise ValueError('candidate recipe registry changed during read')
            return
        matches = []
        for key in self.reader.entries:
            if not key.startswith('cards/') or not key.endswith('.json'):
                continue
            with self.open(key) as stream:
                card = json.load(stream)
            if isinstance(card.get('model'), str) and card['model'].replace('\\', '/').casefold() == logical.casefold():
                if card.get('model_sha256') != expected_sha256 or not isinstance(card.get('id'), str):
                    raise ValueError('historical candidate card differs')
                matches.append(card['id'])
        if len(matches) != 1:
            raise ValueError('historical candidate card missing or ambiguous')
        recipes, registry_sha, _ = candidate_legacy_models.load_published_view_recipes(
            self.reader.vault, {matches[0]: expected_sha256})
        yield from candidate_legacy_models.chunks(self.reader.vault, recipes[matches[0]], expected_sha256)
        pointer = self.reader.vault/'metadata/candidate-variant-views.v1.json'
        if storage.sha(pointer.read_bytes()) != registry_sha:
            raise ValueError('candidate recipe registry changed during read')

    @contextlib.contextmanager
    def open_primary_preview(self, catalog_relative, asset_id):
        """Read a catalog's primary preview through the pinned package overlay."""
        if not isinstance(asset_id, str) or not asset_id:
            raise ValueError('invalid preview identity')
        with self.open(catalog_relative) as stream:
            catalog = json.load(stream)
        assets = catalog.get('assets')
        if not isinstance(assets, list):
            raise ValueError('candidate catalog assets missing')
        matches = [item for item in assets if item.get('id') == asset_id]
        if len(matches) != 1:
            raise ValueError('candidate identity missing or ambiguous')
        item = matches[0]
        logical = UnitySourceResolver._relative(item.get('preview')).as_posix()
        pin = item.get('preview_sha256')
        shared = item.get('preview_vault')
        if shared is not None:
            path = storage.confined(self.reader.vault, self.reader.vault / UnitySourceResolver._relative(shared))
            if not storage.valid_hex(pin, 64):
                raise ValueError('candidate preview pin differs')
            with storage.locked_source(path, share_delete=False) as stream:
                if hashlib.file_digest(stream, 'sha256').hexdigest() != pin:
                    raise ValueError('candidate preview pin differs')
                stream.seek(0)
                yield stream
            return
        actual = self.reader.entries.get(logical.casefold())
        if not storage.valid_hex(pin, 64) or actual is None or actual[1] != pin:
            raise ValueError('candidate preview pin differs')
        with self.open(logical) as stream:
            yield stream

    @contextlib.contextmanager
    def open_preserved_preview(self, catalog_relative, asset_id, index):
        """Read a candidate-card preview via the package's pinned overlay."""
        if not isinstance(asset_id, str) or not asset_id or type(index) is not int or index < 0:
            raise ValueError('invalid preserved preview selection')
        with self.open(catalog_relative) as stream:
            catalog = json.load(stream)
        assets = catalog.get('assets')
        if not isinstance(assets, list):
            raise ValueError('candidate catalog assets missing')
        matches = [item for item in assets if item.get('id') == asset_id]
        if len(matches) != 1:
            raise ValueError('candidate identity missing or ambiguous')
        card = matches[0].get('candidate_card_preserved')
        previews = card.get('previews') if isinstance(card, dict) else None
        if not isinstance(previews, list) or index >= len(previews):
            raise ValueError('preserved preview missing')
        value = previews[index]
        if isinstance(value, dict):
            if set(value) != {'vault_path', 'sha256'} or not storage.valid_hex(value['sha256'], 64):
                raise ValueError('invalid shared preserved preview')
            path = storage.confined(self.reader.vault, self.reader.vault / UnitySourceResolver._relative(value['vault_path']))
            with storage.locked_source(path, share_delete=False) as stream:
                if hashlib.file_digest(stream, 'sha256').hexdigest() != value['sha256']:
                    raise ValueError('preserved preview pin differs')
                stream.seek(0)
                yield stream
            return
        logical = UnitySourceResolver._relative(value).as_posix()
        with self.open(logical) as stream:
            yield stream

    def verify_material_manifest(self, relative='MANIFEST.json'):
        """Verify a private material candidate's declared source and resources."""
        with self.open(relative) as stream:
            manifest = json.load(stream)
        if manifest.get('status') != 'PRIVATE_SHARED_METAL_MATERIAL_CANDIDATE':
            raise ValueError('unsupported material manifest')
        seen = set()
        for field in ('resources', 'source_files'):
            entries = manifest.get(field)
            if not isinstance(entries, list) or not entries:
                raise ValueError('material manifest entries missing')
            for entry in entries:
                path = UnitySourceResolver._relative(entry.get('path')).as_posix()
                key = path.casefold()
                pin, size = entry.get('sha256'), entry.get('bytes')
                if key in seen or not storage.valid_hex(pin, 64) or type(size) is not int or size < 0:
                    raise ValueError('invalid material file declaration')
                seen.add(key)
                actual = self.reader.entries.get(key)
                if actual is None or (actual[1], actual[2]) != (pin, size):
                    raise ValueError('material file declaration differs from overlay')
                with self.open(path) as stream:
                    if hashlib.file_digest(stream, 'sha256').hexdigest() != pin:
                        raise ValueError('material file SHA differs')
        return {'state': 'verified', 'files': len(seen)}

    def verify_viking_texture_catalog(self, relative='catalog.v1.json'):
        """Verify native texture payloads, mip pins and GUID bindings."""
        with self.open(relative) as stream:
            catalog = json.load(stream)
        textures, bindings = catalog.get('textures'), catalog.get('bindings')
        if not isinstance(textures, list) or not textures or not isinstance(bindings, list):
            raise ValueError('invalid native texture catalog')
        guids, seen = set(), set()
        for item in textures:
            guid, pin, size = item.get('private_GUID'), item.get('sha256'), item.get('bytes')
            path = UnitySourceResolver._relative(item.get('file')).as_posix()
            if (not storage.valid_hex(guid,32) or guid in guids or path.casefold() in seen or
                    not storage.valid_hex(pin,64) or type(size) is not int or size <= 0):
                raise ValueError('invalid native texture entry')
            guids.add(guid); seen.add(path.casefold())
            actual = self.reader.entries.get(path.casefold())
            if actual is None or actual[1:] != (pin,size):
                raise ValueError('native texture differs from overlay')
            mips = item.get('mips')
            if not isinstance(mips,list) or not mips:
                raise ValueError('native texture mips missing')
            with self.open(path) as stream:
                offset = 0
                for level, mip in enumerate(mips):
                    length = mip.get('bytes')
                    if (mip.get('level') != level or mip.get('offset') != offset or type(length) is not int or
                            length <= 0 or not storage.valid_hex(mip.get('sha256'),64) or offset+length > size):
                        raise ValueError('invalid native mip')
                    h = hashlib.sha256(); remaining = length
                    while remaining:
                        block = stream.read(min(remaining,4*1024*1024))
                        if not block:
                            raise ValueError('native mip truncated')
                        h.update(block); remaining -= len(block)
                    if h.hexdigest() != mip['sha256']:
                        raise ValueError('native mip SHA differs')
                    offset += length
                if offset != size or stream.read(1):
                    raise ValueError('native texture mip length differs')
        if any(not isinstance(x,dict) or x.get('texture_guid') not in guids for x in bindings):
            raise ValueError('native texture binding missing')
        return {'state':'native_texture_catalog_verified','textures':len(textures),'bindings':len(bindings)}

    def verify_catalog_files(self, relative='catalog.v1.json'):
        with self.open(relative) as stream:
            catalog = json.load(stream)
        files = catalog.get('files')
        if not isinstance(files, list):
            raise ValueError('candidate catalog has no file list')
        seen = set()
        for entry in files:
            path = UnitySourceResolver._relative(entry.get('path')).as_posix()
            key = path.casefold()
            pin, size = entry.get('sha256'), entry.get('bytes')
            if key in seen or not storage.valid_hex(pin, 64) or type(size) is not int or size < 0:
                raise ValueError('invalid candidate catalog file')
            seen.add(key)
            actual = self.reader.entries.get(key)
            if actual is None and Path(path).suffix.casefold() != '.glb':
                raise ValueError('candidate catalog file differs from overlay: ' + path)
            if Path(path).suffix.casefold() == '.glb':
                # The catalog pins logical GLB bytes, while the overlay pins
                # the physical Vault envelope. Verify both under the read lock.
                digest = hashlib.sha256()
                total = 0
                for block in self.iter_logical_model(path, pin):
                    digest.update(block)
                    total += len(block)
                if (digest.hexdigest(), total) != (pin, size):
                    raise ValueError('candidate logical model differs: ' + path)
            else:
                if actual[1:] != (pin, size):
                    raise ValueError('candidate catalog file differs from overlay: ' + path)
                with self.open(path):
                    pass
        return {'state': 'candidate_catalog_files_verified', 'files': len(seen)}

    def verify_viking_catalog(self, relative='catalog.v1.json'):
        """Verify Viking asset and source-file references through the overlay."""
        with self.open(relative) as stream:
            catalog = json.load(stream)
        if catalog.get('schema_version') != 1 or not isinstance(catalog.get('assets'), list):
            raise ValueError('invalid Viking candidate catalog')
        references = {}
        for asset in catalog['assets']:
            sources = asset.get('source_files')
            if not isinstance(sources, list):
                raise ValueError('Viking source list missing')
            for entry in [asset, *sources]:
                path = UnitySourceResolver._relative(entry.get('file')).as_posix()
                pin = entry.get('sha256')
                if not storage.valid_hex(pin, 64):
                    raise ValueError('invalid Viking file SHA')
                key = path.casefold()
                if key in references and references[key][1] != pin:
                    raise ValueError('conflicting Viking file SHA')
                references[key] = (path, pin, entry.get('bytes'))
        for key, (path, pin, size) in references.items():
            actual = self.reader.entries.get(key)
            if actual is None:
                raise ValueError('Viking catalog file absent from overlay: ' + path)
            if Path(path).suffix.casefold() == '.glb':
                digest = hashlib.sha256()
                total = 0
                with self.open(path):
                    for block in storage.chunks(self.reader.vault, self.reader.vault / actual[0]):
                        digest.update(block)
                        total += len(block)
                if digest.hexdigest() != pin or (size is not None and total != size):
                    raise ValueError('Viking logical model differs: ' + path)
            else:
                if actual[1] != pin or (size is not None and actual[2] != size):
                    raise ValueError('Viking source differs from overlay: ' + path)
                with self.open(path):
                    pass
        return {'state': 'viking_catalog_files_verified', 'files': len(references),
                'assets': len(catalog['assets'])}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    selection = parser.add_mutually_exclusive_group(required=True)
    selection.add_argument('--manifest', type=Path)
    selection.add_argument('--package', type=Path)
    parser.add_argument('--manifest-sha256')
    parser.add_argument('--catalog', default='catalog.v1.json')
    parser.add_argument('--kind', choices=('files', 'viking'), default='files')
    args = parser.parse_args()
    if args.package is not None:
        if args.manifest_sha256 is not None:
            parser.error('--manifest-sha256 is only valid with --manifest')
        package = args.package if args.package.is_absolute() else args.vault / args.package
        reader = CandidateSharedReader.from_package(args.vault, package)
    else:
        if args.manifest_sha256 is None:
            parser.error('--manifest requires --manifest-sha256')
        reader = CandidateSharedReader(args.vault, args.manifest, args.manifest_sha256)
    result = (reader.verify_viking_catalog(args.catalog) if args.kind == 'viking'
              else reader.verify_catalog_files(args.catalog))
    print(json.dumps(result))
