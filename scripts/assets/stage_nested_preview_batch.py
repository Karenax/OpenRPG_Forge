"""Stage multiple nested catalog redirects against one active registry."""
import argparse
import hashlib
import json
from pathlib import Path

from prepare_variant_metadata_transition import encoded
from stage_nested_preview_relinks import derive_catalog, replace_nested_catalog
import vault_storage as storage


def prepare(vault, audit_path, catalogs, stage):
    vault = vault.resolve(strict=True)
    audit_raw = audit_path.read_bytes(); audit = json.loads(audit_raw)
    registry = storage.confined(vault, vault/'metadata/asset-import-registry.v1.json')
    support = storage.confined(vault, vault/'metadata/asset-source-support-registry.v1.json')
    before, support_before = registry.read_bytes(), support.read_bytes()
    records, rows, ids, seen = [], [], set(), set()
    for index, path in enumerate(catalogs):
        path = storage.confined(vault, path)
        selected = [r for r in audit['rows'] if str(path).casefold() in {x.casefold() for x in r['references']}]
        if not selected:
            raise ValueError('catalog has no audited previews')
        for row in selected:
            if row['old'].casefold() in seen:
                raise ValueError('preview appears in multiple catalogs')
            seen.add(row['old'].casefold())
            for key in ('old','retained'):
                file = storage.confined(vault, vault/row[key])
                with storage.locked_source(file, share_delete=False) as stream:
                    if hashlib.file_digest(stream, 'sha256').hexdigest() != row['sha256']:
                        raise ValueError('preview SHA changed')
        original = path.read_bytes()
        derived, selected_ids = derive_catalog(json.loads(original), path, vault, selected)
        if ids.intersection(selected_ids):
            raise ValueError('identity appears in multiple catalogs')
        ids.update(selected_ids); rows.extend(selected)
        raw = encoded(derived); pin = storage.sha(raw)
        records.append({'old':str(path), 'old_sha256':storage.sha(original),
                        'new':str(path.parent/('openrpg-archive-'+pin+'.json')),
                        'new_sha256':pin, 'stage_file':'catalog-%03d.json' % index, '_raw':raw})
    if not records or any(r['retained'].casefold() in seen for r in rows):
        raise ValueError('empty or overlapping preview mappings')
    packs, changed_ids = {}, []
    for pack, entry in json.loads(before)['packs'].items():
        docs = {}
        for key,name in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            raw = storage.confined(vault, vault/entry['path']/name).read_bytes()
            if storage.sha(raw) != entry['files'][name]: raise ValueError('snapshot SHA changed')
            docs[key] = json.loads(raw)
        changed = []
        for record in records:
            replace_nested_catalog(docs['details'], Path(record['old']), Path(record['new']), changed)
        if changed:
            if any(not isinstance(x, str) for x in changed): raise ValueError('pointer has no identity')
            packs[pack] = docs; changed_ids.extend(changed)
    if ids - set(changed_ids) or len(set(changed_ids)) != len(changed_ids):
        raise ValueError('nested identity coverage differs')
    if registry.read_bytes()!=before or support.read_bytes()!=support_before or audit_path.read_bytes()!=audit_raw:
        raise ValueError('inputs changed')
    for record in records:
        if storage.sha(Path(record['old']).read_bytes()) != record['old_sha256']:
            raise ValueError('catalog changed')
    if stage.exists(): raise ValueError('stage exists')
    stage.mkdir()
    for record in records:
        (stage/record['stage_file']).write_bytes(record.pop('_raw'))
    pins = {}
    for pack, docs in packs.items():
        out = stage/pack; out.mkdir(); files = {}
        for key,name in (('details','details.v1.json'),('profiles','profiles.v1.json')):
            raw = encoded(docs[key]); (out/name).write_bytes(raw); files[name] = storage.sha(raw)
        files['revision'] = storage.sha(encoded({'profiles':docs['profiles'],'details':docs['details']})); pins[pack] = files
    result = {'schema':'openrpg.nested-preview-batch-stage.v1','state':'prepared_only',
              'registry_sha256':storage.sha(before),'source_registry_sha256':storage.sha(support_before),
              'catalogs':records,'candidate_paths':rows,'preview_ids':sorted(ids),
              'changed_ids':sorted(changed_ids),'packs':pins,
              'limitations':'Not published, native reader unqualified, no files removed.'}
    (stage/'plan.json').write_bytes(encoded(result))
    return result


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault','audit','stage'): p.add_argument('--'+name, type=Path, required=True)
    p.add_argument('--catalog', type=Path, action='append', required=True)
    a = p.parse_args(); root = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if a.stage.resolve(strict=False).parent != root: p.error('stage must be a direct child of the asset work root')
    result = prepare(a.vault, a.audit, a.catalog, a.stage)
    print(json.dumps({'state':result['state'],'catalogs':len(result['catalogs']),
                      'previews':len(result['preview_ids']),'changed_ids':len(result['changed_ids'])}))
