"""Compare pixels of pinned active previews, including differently encoded PNGs."""
import argparse
import collections
import hashlib
import io
import json
from pathlib import Path

from PIL import Image
import vault_storage as storage


def pixel_hash(raw):
    with Image.open(io.BytesIO(raw)) as image:
        image.load()
        rgba = image.convert('RGBA')
        if rgba.width > 4096 or rgba.height > 4096:
            raise ValueError('image larger than 4096 pixels per dimension')
        return rgba.size, hashlib.sha256(rgba.tobytes()).hexdigest()


def inventory(vault, records_path):
    vault = vault.resolve(strict=True)
    raw = records_path.read_bytes()
    source = json.loads(raw)
    model_pin = vault / 'metadata/asset-import-registry.v1.json'
    source_pin = vault / 'metadata/asset-source-support-registry.v1.json'
    mr, sr = model_pin.read_bytes(), source_pin.read_bytes()
    if storage.sha(mr) != source['model_registry_sha256'] or storage.sha(sr) != source['source_registry_sha256']:
        raise ValueError('registries changed since preview inventory')
    paths = {}
    skipped = 0
    for item in source['records']:
        if any(word in (item['path'] + item['id']).casefold() for word in ('witch', 'military')):
            skipped += 1
            continue
        path = Path(item['path'])
        if not path.is_absolute() or not path.is_relative_to(vault):
            raise ValueError('preview outside Vault')
        key = str(path).casefold()
        old = paths.setdefault(key, {'path': str(path), 'sha256': item['sha256'], 'ids': []})
        if old['sha256'] != item['sha256']:
            raise ValueError('one path has conflicting preview pins')
        old['ids'].append({'id': item['id'], 'owner': item['owner'], 'kind': item['kind']})
    groups = collections.defaultdict(list)
    errors = []
    for number, item in enumerate(paths.values(), 1):
        try:
            path = storage.confined(vault, Path(item['path']))
            data = path.read_bytes()
            if storage.sha(data) != item['sha256']:
                raise ValueError('declared SHA mismatch')
            size, pixels = pixel_hash(data)
            groups[(size, pixels)].append(item)
        except (OSError, ValueError, Image.DecompressionBombError) as exc:
            errors.append({'path': item['path'], 'error': str(exc)})
        if number % 500 == 0 or number == len(paths):
            print(f'Preview pixels checked: {number}/{len(paths)}; errors: {len(errors)}', flush=True)
    if model_pin.read_bytes() != mr or source_pin.read_bytes() != sr or records_path.read_bytes() != raw:
        raise ValueError('inventory or registry changed during scan')
    matches = [{'size': size, 'pixel_sha256': pixel, 'paths': values}
               for (size, pixel), values in groups.items()
               if len(values) > 1 and len({x['sha256'] for x in values}) > 1]
    return {'state': 'inventory_only', 'model_registry_sha256': storage.sha(mr),
            'source_registry_sha256': storage.sha(sr), 'records_sha256': storage.sha(raw),
            'unique_paths': len(paths), 'skipped_witch_military_records': skipped,
            'errors': errors, 'groups': matches,
            'limitations': 'Equal decoded RGBA pixels do not establish equal PNG metadata, color profiles, '
                           'model materials, renderer output, or deletion safety.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--records', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    if a.output.exists():
        raise ValueError('output already exists')
    result = inventory(a.vault, a.records)
    with a.output.open('x', encoding='utf8') as out:
        json.dump(result, out, ensure_ascii=False, indent=2)
        out.write('\n')
    print(json.dumps({'groups': len(result['groups']), 'errors': len(result['errors'])}))


if __name__ == '__main__':
    main()
