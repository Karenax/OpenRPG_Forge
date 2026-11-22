"""Resolve historical candidate model recipes and stream their Vault blocks."""
import contextlib
import hashlib
import json
from pathlib import Path
import zlib

import vault_storage as storage


def load_view_recipes(view_path, expected_view_sha256, wanted):
    """Load pinned, explicitly prepared candidate recipes without publishing them."""
    raw = Path(view_path).read_bytes()
    if not storage.valid_hex(expected_view_sha256, 64) or storage.sha(raw) != expected_view_sha256:
        raise ValueError('candidate recipe view SHA differs')
    view = json.loads(raw)
    if (view.get('schema') != 'openrpg.candidate-single-version-view.v1' or
            view.get('state') != 'prepared_only' or view.get('recipe_validation', {}).get('state') != 'passed'):
        raise ValueError('candidate recipe view not qualified')
    found = {}
    for entry in view['entries']:
        for alias in entry.get('historical_aliases', []):
            ident = alias.get('metadata', {}).get('id')
            if ident not in wanted:
                continue
            recipe = alias.get('legacy_recipe', {})
            pin = wanted[ident]
            descriptor = recipe.get('descriptor')
            if ident in found or alias['metadata'].get('model_sha256') != pin or recipe.get('logical_sha256') != pin:
                raise ValueError('candidate recipe identity differs')
            storage.validate_descriptor(descriptor, storage.MAX_MODEL)
            if (recipe.get('schema') != 'openrpg.legacy-vault-descriptor.v1' or
                    descriptor['sha256'] != pin or descriptor['bytes'] != recipe.get('logical_bytes')):
                raise ValueError('candidate descriptor differs')
            found[ident] = recipe
    if set(found) != set(wanted) or Path(view_path).read_bytes() != raw:
        raise ValueError('candidate recipes incomplete or view changed')
    return found


def load_published_view_recipes(vault, wanted, allow_missing=False):
    """Find a single published candidate view containing all requested identities."""
    vault = vault.resolve(strict=True)
    pointer = storage.confined(vault, vault/'metadata/candidate-variant-views.v1.json')
    raw = pointer.read_bytes()
    document = json.loads(raw)
    if document.get('schema') != 'openrpg.candidate-variant-views.v1' or not isinstance(document.get('views'), list):
        raise ValueError('invalid candidate view registry')
    candidates = []
    for item in document['views']:
        pin, relative = item.get('sha256'), item.get('path')
        if not storage.valid_hex(pin, 64) or relative != 'metadata/candidate-variant-views/'+pin+'.json':
            raise ValueError('invalid candidate view pointer')
        path = storage.confined(vault, vault/relative)
        data = path.read_bytes()
        if storage.sha(data) != pin:
            raise ValueError('published candidate view changed')
        view = json.loads(data)
        available = {a.get('metadata', {}).get('id') for e in view.get('entries', [])
                     for a in e.get('historical_aliases', [])}
        if set(wanted).issubset(available):
            candidates.append((path, pin))
    if not candidates and allow_missing:
        if pointer.read_bytes() != raw:
            raise ValueError('candidate view registry changed')
        return None
    if len(candidates) != 1:
        raise ValueError('published candidate view missing or ambiguous')
    path, pin = candidates[0]
    result = load_view_recipes(path, pin, wanted)
    if pointer.read_bytes() != raw:
        raise ValueError('candidate view registry changed')
    return result, storage.sha(raw), pin


def load_published_recipe_by_path(vault, relative):
    """Resolve a former Vault-relative candidate GLB to one pinned descriptor."""
    vault = vault.resolve(strict=True)
    rel = storage.confined(vault, vault/relative) if (vault/relative).exists() else vault/relative
    if not rel.is_relative_to(vault) or '..' in Path(relative).parts or not str(relative).lower().endswith('.glb'):
        raise ValueError('invalid historical candidate path')
    pointer = storage.confined(vault, vault/'metadata/candidate-variant-views.v1.json')
    raw = pointer.read_bytes()
    reg = json.loads(raw)
    if reg.get('schema') != 'openrpg.candidate-variant-views.v1' or not isinstance(reg.get('views'), list):
        raise ValueError('invalid candidate view registry')
    found = []
    for item in reg['views']:
        pin, path = item.get('sha256'), item.get('path')
        if not storage.valid_hex(pin, 64) or path != 'metadata/candidate-variant-views/'+pin+'.json':
            raise ValueError('invalid candidate view pointer')
        view_path = storage.confined(vault, vault/path)
        payload = view_path.read_bytes()
        if storage.sha(payload) != pin:
            raise ValueError('published candidate view changed')
        view = json.loads(payload)
        for entry in view.get('entries', []):
            for alias in entry.get('historical_aliases', []):
                if str(alias.get('model_path', '')).replace('\\', '/').casefold() == Path(relative).as_posix().casefold():
                    ident, sha = alias['metadata']['id'], alias['metadata']['model_sha256']
                    recipe = load_view_recipes(view_path, pin, {ident:sha})[ident]
                    found.append((recipe, sha))
    if len(found) != 1 or pointer.read_bytes() != raw:
        raise ValueError('candidate recipe path missing or ambiguous')
    return found[0][0], found[0][1], storage.sha(raw)


def descriptor_envelope(vault, recipe, expected_physical_sha256, expected_physical_bytes):
    """Rebuild the original physical envelope and check its exact pinned bytes."""
    descriptor = recipe.get('descriptor')
    storage.validate_descriptor(descriptor, storage.MAX_MODEL)
    if recipe.get('schema') != 'openrpg.legacy-vault-descriptor.v1' or descriptor['sha256'] != recipe.get('logical_sha256'):
        raise ValueError('invalid historical candidate descriptor')
    marker = json.loads(storage.confined(vault, vault/'.forge-storage/root.v1.json').read_bytes())
    if marker != {'schema':1, 'vault_id':descriptor['vault_id']}:
        raise ValueError('candidate descriptor Vault differs')
    raw = storage.MAGIC + json.dumps(descriptor, separators=(',', ':')).encode('utf8')
    if len(raw) != expected_physical_bytes or storage.sha(raw) != expected_physical_sha256:
        raise ValueError('candidate descriptor physical pin differs')
    return raw


def load_recipes(vault, wanted):
    """Return verified embedded-descriptor recipes for retired IDs and SHAs."""
    vault = vault.resolve(strict=True)
    registry = storage.confined(vault, vault / 'metadata/asset-import-registry.v1.json')
    before = registry.read_bytes()
    pointer = json.loads(before)
    found = {}
    for entry in pointer['packs'].values():
        path = storage.confined(vault, vault / entry['path'] / 'details.v1.json')
        raw = path.read_bytes()
        if storage.sha(raw) != entry['files']['details.v1.json']:
            raise ValueError('active model metadata changed')
        for owner in json.loads(raw)['assets']:
            for alias in owner.get('consolidated_variants', []):
                ident = alias.get('retired_id')
                if ident not in wanted:
                    continue
                pin = wanted[ident]
                recipe = alias.get('legacy_recipe', {})
                detail, profile = alias.get('original_detail', {}), alias.get('original_profile', {})
                if (ident in found or alias.get('retired_model_sha256') != pin or
                        detail.get('id') != ident or detail.get('model_sha256') != pin or
                        profile.get('external_id') != ident or
                        recipe.get('schema') != 'openrpg.legacy-vault-descriptor.v1' or
                        recipe.get('logical_sha256') != pin):
                    raise ValueError('historical candidate identity or recipe differs')
                descriptor = recipe.get('descriptor')
                storage.validate_descriptor(descriptor, storage.MAX_MODEL)
                if descriptor['sha256'] != pin or descriptor['bytes'] != recipe.get('logical_bytes'):
                    raise ValueError('historical candidate descriptor differs')
                found[ident] = recipe
    if registry.read_bytes() != before or set(found) != set(wanted):
        raise ValueError('historical candidates not fully resolved or registry changed')
    return found, storage.sha(before)


def chunks(vault, recipe, expected_sha256):
    """Verify and stream an embedded descriptor using the immutable Vault packs."""
    vault = vault.resolve(strict=True)
    if (recipe.get('schema') != 'openrpg.legacy-vault-descriptor.v1' or
            recipe.get('logical_sha256') != expected_sha256):
        raise ValueError('invalid historical candidate recipe')
    descriptor = recipe.get('descriptor')
    storage.validate_descriptor(descriptor, storage.MAX_MODEL)
    if descriptor['sha256'] != expected_sha256 or descriptor['bytes'] != recipe.get('logical_bytes'):
        raise ValueError('historical candidate descriptor mismatch')
    marker = json.loads(storage.confined(vault, vault / '.forge-storage/root.v1.json').read_bytes())
    if marker != {'schema': 1, 'vault_id': descriptor['vault_id']}:
        raise ValueError('historical candidate Vault identity differs')
    whole = hashlib.sha256()
    total = 0
    with contextlib.ExitStack() as stack:
        handles = {}
        for item in descriptor['segments']:
            key = item['pack']
            if key not in handles:
                if len(handles) >= 16:
                    for stream in handles.values():
                        stream.close()
                    handles.clear()
                path = storage.confined(vault, vault / '.forge-storage/packs' / (key + '.pack'))
                handles[key] = stack.enter_context(storage.locked_source(path, share_delete=False))
            stream = handles[key]
            stream.seek(item['offset'])
            stored = stream.read(item['stored_bytes'])
            if len(stored) != item['stored_bytes']:
                raise ValueError('historical candidate segment truncated')
            if item['codec'] == 'zlib':
                decoder = zlib.decompressobj()
                block = decoder.decompress(stored, item['bytes'] + 1)
                if not decoder.eof or decoder.unused_data or decoder.unconsumed_tail:
                    raise ValueError('invalid historical candidate compression')
            else:
                block = stored
            if len(block) != item['bytes'] or storage.sha(block) != item['sha256']:
                raise ValueError('historical candidate block SHA differs')
            whole.update(block)
            total += len(block)
            yield block
    if total != descriptor['bytes'] or whole.hexdigest() != expected_sha256:
        raise ValueError('historical candidate logical SHA differs')
