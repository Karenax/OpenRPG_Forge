"""Measure equal-pixel candidates and compare PNG image metadata."""
import argparse
import collections
import hashlib
import io
import json
from pathlib import Path

from PIL import Image
import vault_storage as storage


def metadata(raw):
    with Image.open(io.BytesIO(raw)) as image:
        image.load()
        # repr is sufficient to test equality within this process; keep only hashes.
        fields = {'format': image.format, 'mode': image.mode, 'info': image.info,
                  'palette': image.getpalette()}
        color = {key: image.info.get(key) for key in ('icc_profile', 'srgb', 'gamma', 'chromaticity', 'transparency')}
        color['orientation'] = image.getexif().get(274)
        return (hashlib.sha256(repr(fields).encode('utf8')).hexdigest(),
                hashlib.sha256(repr(color).encode('utf8')).hexdigest())


def classify(vault, path):
    vault = vault.resolve(strict=True)
    doc = json.loads(path.read_bytes())
    model = (vault / 'metadata/asset-import-registry.v1.json').read_bytes()
    source = (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes()
    if storage.sha(model) != doc['model_registry_sha256'] or storage.sha(source) != doc['source_registry_sha256']:
        raise ValueError('registries changed')
    result = []
    for number, group in enumerate(doc['groups'], 1):
        rows = []
        for item in group['paths']:
            image = storage.confined(vault, Path(item['path']))
            raw = image.read_bytes()
            if storage.sha(raw) != item['sha256']:
                raise ValueError('image changed: ' + str(image))
            full, color = metadata(raw)
            rows.append(dict(item, bytes=len(raw), metadata_sha256=full, color_metadata_sha256=color))
        common_owners = set.intersection(*[{x['owner'] for x in item['ids']} for item in rows])
        sizes = sorted(row['bytes'] for row in rows)
        result.append({'pixel_sha256': group['pixel_sha256'], 'size': group['size'], 'paths': rows,
                       'same_metadata': len({r['metadata_sha256'] for r in rows}) == 1,
                       'same_color_metadata': len({r['color_metadata_sha256'] for r in rows}) == 1,
                       'common_owners': sorted(common_owners),
                       'theoretical_bytes': sum(sizes[1:])})
        if number % 100 == 0 or number == len(doc['groups']):
            print(f'Preview groups classified: {number}/{len(doc["groups"])}', flush=True)
    if ((vault / 'metadata/asset-import-registry.v1.json').read_bytes() != model
            or (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != source):
        raise ValueError('registry changed during classification')
    return {'state': 'inventory_only', 'model_registry_sha256': storage.sha(model),
            'source_registry_sha256': storage.sha(source), 'groups': result,
            'limitations': 'Equal RGBA and compared image metadata do not preserve encoded bytes or '
                           'historical hash pins; estimated bytes do not include storage allocation or migration costs.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--input', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    doc = classify(a.vault, a.input)
    with a.output.open('x', encoding='utf8') as f:
        json.dump(doc, f, ensure_ascii=False, indent=2)
        f.write('\n')
    same = [g for g in doc['groups'] if g['same_color_metadata']]
    print(json.dumps({'groups': len(doc['groups']), 'same_color_metadata': len(same),
                      'same_owner': sum(bool(g['common_owners']) for g in same),
                      'theoretical_bytes': sum(g['theoretical_bytes'] for g in same)}))


if __name__ == '__main__':
    main()
