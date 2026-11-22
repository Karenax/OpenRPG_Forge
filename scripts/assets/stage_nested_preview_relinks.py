"""Stage catalog preview redirects for consolidated model variants.

The stage contains immutable catalog and metadata candidates only. It does
not publish or delete anything, and requires independent reader qualification.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path

from prepare_variant_metadata_transition import encoded
import vault_storage as storage


def derive_catalog(document, catalog, vault, rows):
    result = copy.deepcopy(document)
    assets = result.get('assets')
    if not isinstance(assets, list):
        raise ValueError('catalog has no assets')
    ids = set()
    for row in rows:
        old = vault/row['old']
        keep = vault/row['retained']
        parts = Path(row['old']).parts
        package = vault.joinpath(*parts[:3]) if len(parts) >= 5 else catalog.parent
        if not catalog.is_relative_to(package):
            raise ValueError('catalog outside preview package')
        matches = [item for item in assets if isinstance(item.get('preview'), str) and
                   any(str(base/Path(item['preview'])).casefold() == str(old).casefold()
                       for base in (catalog.parent, package, package.parent))]
        if not matches:
            raise ValueError('preview reference is missing')
        for item in matches:
            ident = item.get('id')
            if not isinstance(ident, str) or ident in ids or item.get('preview_sha256') != row['sha256'] or 'preview_vault' in item:
                raise ValueError('preview identity or pin differs')
            item['preview_vault'] = keep.relative_to(vault).as_posix()
            ids.add(ident)
    return result, sorted(ids)


def replace_nested_catalog(value, old, new, changed, new_origin_sha=None):
    if isinstance(value, dict):
        if isinstance(value.get('source_catalog'), str) and value['source_catalog'].casefold() == str(old).casefold():
            origin = value.get('source_catalog_archive_origin')
            if origin is None and new_origin_sha is not None:
                if not storage.valid_hex(new_origin_sha,64):raise ValueError('invalid archive origin SHA')
                origin={'path':str(old),'sha256':new_origin_sha}
                value['source_catalog_archive_origin']=origin
            if not isinstance(origin, dict) or set(origin) != {'path', 'sha256'}:
                raise ValueError('nested catalog lacks an archive origin')
            value['source_catalog'] = str(new)
            changed.append(value.get('id'))
        for child in value.values():
            if isinstance(child, (dict, list)):
                replace_nested_catalog(child, old, new, changed, new_origin_sha)
    elif isinstance(value, list):
        for child in value:
            replace_nested_catalog(child, old, new, changed, new_origin_sha)


def prepare(vault, audit_path, catalog_path, stage, allow_new_origin=False):
    vault = vault.resolve(strict=True)
    catalog_path = storage.confined(vault, catalog_path)
    audit_raw = audit_path.read_bytes()
    audit = json.loads(audit_raw)
    rows = [r for r in audit['rows'] if str(catalog_path).casefold() in {x.casefold() for x in r['references']}]
    if not rows:
        raise ValueError('catalog has no audited preview copies')
    old_keys = {r['old'].casefold() for r in rows}
    if len(old_keys) != len(rows) or any(r['retained'].casefold() in old_keys for r in rows):
        raise ValueError('duplicate or overlapping mappings')
    for row in rows:
        for rel in ('old', 'retained'):
            path = storage.confined(vault, vault/row[rel])
            with storage.locked_source(path, share_delete=False) as stream:
                if hashlib.file_digest(stream, 'sha256').hexdigest() != row['sha256']:
                    raise ValueError('preview SHA changed')
    catalog_raw = catalog_path.read_bytes()
    derived, ids = derive_catalog(json.loads(catalog_raw), catalog_path, vault, rows)
    derived_raw = encoded(derived)
    pin = storage.sha(derived_raw)
    target = catalog_path.parent/('openrpg-archive-'+pin+'.json')
    registry = storage.confined(vault, vault/'metadata/asset-import-registry.v1.json')
    support = storage.confined(vault, vault/'metadata/asset-source-support-registry.v1.json')
    before, support_before = registry.read_bytes(), support.read_bytes()
    packs, all_changed = {}, []
    for pack, entry in json.loads(before)['packs'].items():
        docs = {}
        for key, name in (('details', 'details.v1.json'), ('profiles', 'profiles.v1.json')):
            raw = storage.confined(vault, vault/entry['path']/name).read_bytes()
            if storage.sha(raw) != entry['files'][name]:
                raise ValueError('snapshot SHA changed')
            docs[key] = json.loads(raw)
        changed = []
        replace_nested_catalog(docs['details'], catalog_path, target, changed, storage.sha(catalog_raw) if allow_new_origin else None)
        if changed:
            if any(not isinstance(x, str) for x in changed):
                raise ValueError('catalog pointer has no identity')
            packs[pack] = docs
            all_changed.extend(changed)
    if set(ids) - set(all_changed):
        raise ValueError('one or more preview identities are not linked from active metadata')
    if registry.read_bytes() != before or support.read_bytes() != support_before or catalog_path.read_bytes() != catalog_raw or audit_path.read_bytes() != audit_raw:
        raise ValueError('stage inputs changed')
    if stage.exists():
        raise ValueError('stage exists')
    stage.mkdir()
    (stage/'catalog.json').write_bytes(derived_raw)
    pins = {}
    for pack, docs in packs.items():
        directory = stage/pack
        directory.mkdir()
        files = {}
        for key, name in (('details', 'details.v1.json'), ('profiles', 'profiles.v1.json')):
            raw = encoded(docs[key]); (directory/name).write_bytes(raw); files[name] = storage.sha(raw)
        files['revision'] = storage.sha(encoded({'profiles':docs['profiles'], 'details':docs['details']}))
        pins[pack] = files
    result = {'schema':'openrpg.nested-preview-stage.v1', 'state':'prepared_only',
              'registry_sha256':storage.sha(before), 'source_registry_sha256':storage.sha(support_before),
              'catalog':{'old':str(catalog_path), 'old_sha256':storage.sha(catalog_raw),
                         'new':str(target), 'new_sha256':pin},
              'catalogs':[{'old':str(catalog_path), 'old_sha256':storage.sha(catalog_raw),
                           'new':str(target), 'new_sha256':pin, 'stage_file':'catalog.json'}],
              'candidate_paths':rows, 'preview_ids':ids, 'changed_ids':sorted(set(all_changed)), 'packs':pins,
              'limitations':'Not published, native reader unqualified, no files removed.'}
    (stage/'plan.json').write_bytes(encoded(result))
    return result


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'audit', 'catalog', 'stage'):
        p.add_argument('--'+name, type=Path, required=True)
    p.add_argument('--allow-new-origin',action='store_true')
    a = p.parse_args()
    root = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if a.stage.resolve(strict=False).parent != root:
        p.error('stage must be a direct child of the asset work root')
    result = prepare(a.vault, a.audit, a.catalog, a.stage, a.allow_new_origin)
    print(json.dumps({'state':result['state'], 'previews':len(result['preview_ids']),
                      'changed_ids':len(result['changed_ids']), 'packs':len(result['packs'])}))
