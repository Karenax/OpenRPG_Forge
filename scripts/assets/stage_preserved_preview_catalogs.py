"""Stage explicit shared preview references for three candidate catalogs.

This prepares data only. Publication and removal require qualified consumers.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path

import vault_storage as storage
from prepare_variant_metadata_transition import encoded


def replace_nested_catalog(value, record, changed):
    if isinstance(value, dict):
        if str(value.get('source_catalog', '')).casefold() == record['old'].casefold():
            origin = value.get('source_catalog_archive_origin')
            if origin is None:
                value['source_catalog_archive_origin'] = {'path':record['old'], 'sha256':record['old_sha256']}
            elif not isinstance(origin, dict) or set(origin) != {'path', 'sha256'}:
                raise ValueError('invalid archive origin')
            value['source_catalog'] = record['new']
            changed.append(value.get('id'))
        for child in list(value.values()):
            if isinstance(child, (dict, list)):
                replace_nested_catalog(child, record, changed)
    elif isinstance(value, list):
        for child in value:
            replace_nested_catalog(child, record, changed)


def prepare(vault, input_path, stage):
    vault = vault.resolve(strict=True)
    input_raw = input_path.read_bytes()
    source = json.loads(input_raw)
    registry_path = storage.confined(vault, vault/'metadata/asset-import-registry.v1.json')
    support_path = storage.confined(vault, vault/'metadata/asset-source-support-registry.v1.json')
    registry_raw, support_raw = registry_path.read_bytes(), support_path.read_bytes()
    if source.get('state') != 'prepared_only' or len(source.get('packages', [])) != 3:
        raise ValueError('unexpected preview source plan')
    records, all_rows = [], []
    for index, package in enumerate(source['packages']):
        root = storage.confined(vault, vault/package['package'])
        catalog = storage.confined(vault, root/'catalog.promote.v1.json')
        original = catalog.read_bytes()
        derived = copy.deepcopy(json.loads(original))
        rows = package['rows']
        seen = set()
        for row in rows:
            old = storage.confined(vault, vault/row['old'])
            retained = storage.confined(vault, vault/row['retained'])
            if not old.is_relative_to(root) or old == retained or not storage.valid_hex(row['sha256'], 64):
                raise ValueError('invalid preview mapping')
            for path in (old, retained):
                with storage.locked_source(path, share_delete=False) as stream:
                    if hashlib.file_digest(stream, 'sha256').hexdigest() != row['sha256']:
                        raise ValueError('preview payload changed')
            logical = old.relative_to(root).as_posix()
            preserved_count = 0
            for item in derived['assets']:
                previews = item.get('candidate_card_preserved', {}).get('previews', [])
                for i, value in enumerate(previews):
                    if isinstance(value, str) and value.casefold() == logical.casefold():
                        previews[i] = {'vault_path':row['retained'], 'sha256':row['sha256']}
                        preserved_count += 1
                if str(item.get('preview', '')).casefold() == logical.casefold():
                    if item.get('preview_sha256') != row['sha256'] or 'preview_vault' in item:
                        raise ValueError('primary preview differs')
                    item['preview_vault'] = row['retained']
            if preserved_count != 1 or row['old'].casefold() in seen:
                raise ValueError('preserved preview coverage differs')
            seen.add(row['old'].casefold())
        raw = encoded(derived); pin = storage.sha(raw)
        records.append({'old':str(catalog), 'old_sha256':storage.sha(original),
                        'new':str(catalog.parent/('openrpg-archive-'+pin+'.json')),
                        'new_sha256':pin, 'stage_file':f'catalog-{index:03}.json', '_raw':raw})
        all_rows.extend(rows)
    packs, changed = {}, []
    for pack, entry in json.loads(registry_raw)['packs'].items():
        docs = {}
        for key, filename in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            raw = storage.confined(vault, vault/entry['path']/filename).read_bytes()
            if storage.sha(raw) != entry['files'][filename]:
                raise ValueError('snapshot changed')
            docs[key] = json.loads(raw)
        ids = []
        for record in records:
            replace_nested_catalog(docs['details'], record, ids)
        if ids:
            if any(not isinstance(x, str) for x in ids) or set(changed).intersection(ids):
                raise ValueError('ambiguous catalog identity')
            packs[pack] = docs; changed.extend(ids)
    if len(changed) != 6 or len(all_rows) != 8:
        raise ValueError('unexpected identity or preview coverage')
    if registry_path.read_bytes() != registry_raw or support_path.read_bytes() != support_raw or input_path.read_bytes() != input_raw:
        raise ValueError('inputs changed')
    stage.mkdir()
    for record in records:
        (stage/record['stage_file']).write_bytes(record.pop('_raw'))
    pins = {}
    for pack, docs in packs.items():
        out = stage/pack; out.mkdir(); files = {}
        for key, name in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            raw = encoded(docs[key]); (out/name).write_bytes(raw); files[name] = storage.sha(raw)
        files['revision'] = storage.sha(encoded({'profiles':docs['profiles'],'details':docs['details']}))
        pins[pack] = files
    plan = {'schema':'openrpg.preserved-preview-stage.v1', 'state':'prepared_only',
            'registry_sha256':storage.sha(registry_raw), 'source_registry_sha256':storage.sha(support_raw),
            'catalogs':records, 'candidate_paths':all_rows, 'changed_ids':sorted(changed), 'packs':pins}
    (stage/'plan.json').write_bytes(encoded(plan))
    return {'state':'prepared_only', 'catalogs':len(records), 'previews':len(all_rows), 'pointers':len(changed)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ('vault','input','stage'):
        parser.add_argument('--'+arg, type=Path, required=True)
    args = parser.parse_args()
    work = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if args.stage.resolve(strict=False).parent != work or args.stage.exists():
        parser.error('stage must be a new direct child of the work root')
    print(json.dumps(prepare(args.vault, args.input, args.stage)))
