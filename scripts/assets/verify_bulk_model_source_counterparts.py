"""Verify all published source identities and metadata against the prepared stage."""
import hashlib
import json
from pathlib import Path

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
STAGE = WORK / 'source-model-counterparts-bulk-stage-20261115'
MAPPING = WORK / 'source-model-identity-overlap-after-pilot-20261115.json'
IDS = WORK / 'source-model-counterparts-bulk-ids-20261115.json'
TX = 'bef4fe12b3f1433a88bf4cbbd65f3a8e'


def read_json(path):
    return json.loads(path.read_bytes())


def main():
    manifest = read_json(STAGE / 'stage.json')
    journal = read_json(VAULT / 'metadata/asset-consolidation-history' / (TX + '.json'))
    model_path = VAULT / 'metadata/asset-import-registry.v1.json'
    source_path = VAULT / 'metadata/asset-source-support-registry.v1.json'
    if (journal['state'] != 'committed' or model_path.read_bytes().hex() != journal['model_new_hex']
            or source_path.read_bytes().hex() != journal['source_new_hex']):
        raise ValueError('transaction not current and committed')
    model = read_json(model_path)
    source = read_json(source_path)
    catalog_raw = (VAULT / source['path']).read_bytes()
    if hashlib.sha256(catalog_raw).hexdigest() != source['sha256']:
        raise ValueError('source catalog hash mismatch')
    ids = set(read_json(IDS))
    if ids & {item['id'] for item in json.loads(catalog_raw)['assets']}:
        raise ValueError('source remains standalone')
    rows = {row['source_id']: row for row in read_json(MAPPING)['rows']}
    matched = set()
    for pack, pin in manifest['model_packs'].items():
        entry = model['packs'][pack]
        raw = (VAULT / entry['path'] / 'details.v1.json').read_bytes()
        if hashlib.sha256(raw).hexdigest() != pin['sha256']:
            raise ValueError('published pack differs from stage: ' + pack)
        for owner in json.loads(raw)['assets']:
            for alias in owner.get('consolidated_sources', []):
                ident = alias.get('retired_id')
                if ident not in ids:
                    continue
                original = alias.get('original_detail', {})
                if (ident in matched or rows[ident]['model_ids'] != [owner['id']]
                        or original.get('id') != ident or original.get('availability') != 'source_support'
                        or original.get('source_sha256') != rows[ident]['source_sha256']
                        or original.get('license') != owner.get('license')
                        or alias.get('source_variation', {}).get('kind') != 'converted_counterpart'):
                    raise ValueError('invalid source alias: ' + ident)
                matched.add(ident)
    if ids != matched:
        raise ValueError(f'only {len(matched)} of {len(ids)} aliases found')
    print(f'PASS: {len(matched)} original source cards retained on their owners; '
          f'{len(manifest["model_packs"])} published packs match their stage; transaction {TX}.')


if __name__ == '__main__':
    main()
