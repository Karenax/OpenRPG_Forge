"""Read an additional-LOD preview through its pinned Vault overlay.

Direct filesystem callers must adopt this reader, or materialize the original
paths, before an image can be removed. This module never modifies the Vault.
"""
import contextlib
import hashlib
import json
from pathlib import Path

import vault_storage as storage
from unity_shared_overlay import UnitySourceResolver, configured_resolver


@contextlib.contextmanager
def open_preview(vault, catalog_path, index, expected_catalog_sha256, resolver=None):
    vault = Path(vault).resolve(strict=True)
    catalog_path = storage.confined(vault, Path(catalog_path))
    if type(index) is not int or index < 0 or not storage.valid_hex(expected_catalog_sha256, 64):
        raise ValueError('invalid catalog request')
    raw = catalog_path.read_bytes()
    if storage.sha(raw) != expected_catalog_sha256:
        raise ValueError('catalog SHA differs')
    entries = json.loads(raw).get('previews')
    if not isinstance(entries, list) or index >= len(entries):
        raise ValueError('preview index missing')
    item = entries[index]
    if not isinstance(item, dict) or not storage.valid_hex(item.get('sha256'), 64):
        raise ValueError('invalid preview pin')
    relative = UnitySourceResolver._relative(item.get('file'))
    if len(relative.parts) != 2 or relative.parts[0].casefold() != 'images':
        raise ValueError('preview path outside images')
    image_root = storage.confined(vault, catalog_path.parent / 'images')
    if resolver is None:
        resolver = configured_resolver(vault, image_root)
    if resolver is None or resolver.source_root != image_root or resolver.vault != vault:
        raise ValueError('preview overlay unavailable')
    with resolver.open_verified(relative.parts[1]) as stream:
        if hashlib.file_digest(stream, 'sha256').hexdigest() != item['sha256']:
            raise ValueError('preview content differs')
        stream.seek(0)
        yield stream
    if storage.sha(catalog_path.read_bytes()) != expected_catalog_sha256:
        raise ValueError('catalog changed during read')


@contextlib.contextmanager
def open_revision_preview(vault, catalog_path, model_index, preview_index, expected_catalog_sha256, resolver=None):
    """Read a model's forge preview via its package's previews overlay."""
    vault = Path(vault).resolve(strict=True)
    catalog_path = storage.confined(vault, Path(catalog_path))
    if (type(model_index) is not int or model_index < 0 or type(preview_index) is not int or
            preview_index < 0 or not storage.valid_hex(expected_catalog_sha256, 64)):
        raise ValueError('invalid revision preview request')
    raw = catalog_path.read_bytes()
    if storage.sha(raw) != expected_catalog_sha256:
        raise ValueError('catalog SHA differs')
    models = json.loads(raw).get('models')
    if not isinstance(models, list) or model_index >= len(models):
        raise ValueError('model index missing')
    previews = models[model_index].get('forge_previews')
    if not isinstance(previews, list) or preview_index >= len(previews):
        raise ValueError('preview index missing')
    item = previews[preview_index]
    if not isinstance(item, dict) or not storage.valid_hex(item.get('sha256'), 64):
        raise ValueError('invalid preview pin')
    value = item.get('file')
    if not isinstance(value, str) or '\\' in value or ':' in value:
        raise ValueError('invalid preview path')
    relative = Path(value)
    if len(relative.parts) == 2 and relative.parts[0].casefold() == 'previews':
        image_root = storage.confined(vault, catalog_path.parent / 'previews')
    elif (catalog_path.parent.name.casefold() == 'viking-raw37-prefab-assemblies-v2' and
          len(relative.parts) == 4 and relative.parts[:3] == ('..', 'viking-raw37-prefab-assemblies-v1', 'previews')):
        image_root = storage.confined(vault, catalog_path.parent.parent / 'viking-raw37-prefab-assemblies-v1' / 'previews')
    else:
        raise ValueError('preview path outside supported packages')
    if resolver is None or resolver.source_root != image_root:
        resolver = configured_resolver(vault, image_root)
    if resolver is None or resolver.source_root != image_root or resolver.vault != vault:
        raise ValueError('preview overlay unavailable')
    with resolver.open_verified(relative.parts[-1]) as stream:
        if hashlib.file_digest(stream, 'sha256').hexdigest() != item['sha256']:
            raise ValueError('preview content differs')
        stream.seek(0)
        yield stream
    if storage.sha(catalog_path.read_bytes()) != expected_catalog_sha256:
        raise ValueError('catalog changed during read')
