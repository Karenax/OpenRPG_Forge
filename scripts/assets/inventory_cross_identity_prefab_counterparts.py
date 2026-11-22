"""Find remaining source/model counterparts by pack, Unity path and LOD.

Different GUIDs and source prefab contents are candidates only; this does not
establish identical appearance or authorize any deletion.
"""
import argparse
import collections
import json
import re
from pathlib import Path

import vault_storage as storage

VARIANT = re.compile(r'\.variant-[0-9a-f]+(?=\.|$)', re.I)
PIPELINE = re.compile(r'(?i)(?<=/)(?:hdrp\s*(?:\(default\))?|urp\s*(?:\(default\))?)(?=/)')
LOD = re.compile(r'-lod([0-9]+)$', re.I)


def key(pack, path, ident):
    if not all(isinstance(x, str) and x for x in (pack, path, ident)):
        return None
    path = path.replace('\\', '/')
    if len(PIPELINE.findall(path)) != 1:
        return None
    lod = LOD.search(ident)
    return (VARIANT.sub('', pack).casefold(), PIPELINE.sub('<pipeline>', path).casefold(),
            int(lod.group(1)) if lod else 0)


def inventory(vault):
    vault = vault.resolve(strict=True)
    model_ptr = vault / 'metadata/asset-import-registry.v1.json'
    source_ptr = vault / 'metadata/asset-source-support-registry.v1.json'
    mr, sr = model_ptr.read_bytes(), source_ptr.read_bytes()
    reg, pointer = json.loads(mr), json.loads(sr)
    source_raw = storage.confined(vault, vault / pointer['path']).read_bytes()
    if storage.sha(source_raw) != pointer['sha256']:
        raise ValueError('source catalog mismatch')
    model_index = collections.defaultdict(list)
    for pack, entry in reg['packs'].items():
        raw = storage.confined(vault, vault / entry['path'] / 'details.v1.json').read_bytes()
        if storage.sha(raw) != entry['files']['details.v1.json']:
            raise ValueError('model details mismatch')
        for card in json.loads(raw)['assets']:
            k = key(pack, card.get('source_prefab'), card.get('id'))
            if k:
                model_index[k].append({'id': card['id'], 'license': card.get('license'),
                                       'path': card.get('source_prefab')})
    rows = []
    for card in json.loads(source_raw)['assets']:
        path = card.get('source_prefab_asset_path') or card.get('source_asset_path')
        k = key(card.get('pack_id'), path, card.get('id'))
        if not k:
            continue
        hits = model_index.get(k, [])
        if hits:
            rows.append({'source_id': card['id'], 'source_path': path,
                         'source_sha256': card.get('source_prefab_sha256') or card.get('source_sha256'),
                         'source_license': card.get('license'), 'models': hits,
                         'source_has_aliases': bool(card.get('consolidated_sources'))})
    if model_ptr.read_bytes() != mr or source_ptr.read_bytes() != sr:
        raise ValueError('registries changed')
    return {'state': 'inventory_only', 'model_registry_sha256': storage.sha(mr),
            'source_registry_sha256': storage.sha(sr), 'rows': rows,
            'limitations': 'Path matching is a candidate only: GUIDs, prefab fields, materials, '
                           'textures and rendered behavior may differ. Source aliases are not traversed.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    doc = inventory(a.vault)
    with a.output.open('x', encoding='utf8') as out:
        json.dump(doc, out, ensure_ascii=False, indent=2)
        out.write('\n')
    print(json.dumps({'candidates': len(doc['rows']),
                      'unambiguous': sum(len(r['models']) == 1 for r in doc['rows'])}))


if __name__ == '__main__':
    main()
