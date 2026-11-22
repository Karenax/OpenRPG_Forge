"""Independently verify a nested preview stage without publishing it."""
import argparse
import hashlib
import json
from pathlib import Path

from prepare_variant_metadata_transition import encoded
import vault_storage as storage


def compare(before, after, path=()):
    """Return leaf changes, refusing missing keys or reordered arrays."""
    if isinstance(before, dict) and isinstance(after, dict):
        if set(before) - set(after):
            raise ValueError('metadata keys removed')
        changes = []
        for key in after:
            if key not in before:
                changes.append((path+(key,), None, after[key]))
            else:
                changes.extend(compare(before[key], after[key], path+(key,)))
        return changes
    if isinstance(before, list) and isinstance(after, list):
        if len(before) != len(after):
            raise ValueError('metadata list length changed')
        changes = []
        for index, (left, right) in enumerate(zip(before, after)):
            changes.extend(compare(left, right, path+(index,)))
        return changes
    return [] if before == after else [(path, before, after)]


def verify(vault, stage):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    plan_raw = (stage/'plan.json').read_bytes(); plan = json.loads(plan_raw)
    if plan.get('schema') not in ('openrpg.nested-preview-stage.v1', 'openrpg.nested-preview-batch-stage.v1') or plan.get('state') != 'prepared_only':
        raise ValueError('invalid stage')
    registry_path = storage.confined(vault, vault/'metadata/asset-import-registry.v1.json')
    support_path = storage.confined(vault, vault/'metadata/asset-source-support-registry.v1.json')
    registry_raw, support_raw = registry_path.read_bytes(), support_path.read_bytes()
    if storage.sha(registry_raw) != plan['registry_sha256'] or storage.sha(support_raw) != plan['source_registry_sha256']:
        raise ValueError('registry changed')
    if plan['schema'] == 'openrpg.nested-preview-stage.v1' and plan.get('catalogs') != [dict(plan['catalog'], stage_file='catalog.json')]:
        raise ValueError('catalog manifest differs')
    expected = {r['old'].casefold():r for r in plan['candidate_paths']}
    if len(expected) != len(plan['candidate_paths']): raise ValueError('duplicate candidate paths')
    ids, found, catalog_map = set(), set(), {}
    for catalog in plan['catalogs']:
        old = storage.confined(vault, Path(catalog['old']))
        old_raw, new_raw = old.read_bytes(), (stage/catalog['stage_file']).read_bytes()
        if storage.sha(old_raw) != catalog['old_sha256'] or storage.sha(new_raw) != catalog['new_sha256']:
            raise ValueError('catalog SHA changed')
        target = Path(catalog['new'])
        if target.parent != old.parent or target.name != 'openrpg-archive-'+catalog['new_sha256']+'.json':
            raise ValueError('invalid derived catalog path')
        if str(old).casefold() in catalog_map: raise ValueError('duplicate catalog')
        catalog_map[str(old).casefold()] = target
        source, derived = json.loads(old_raw), json.loads(new_raw)
        for path, old_value, new_value in compare(source, derived):
            if len(path) != 3 or path[0] != 'assets' or not isinstance(path[1], int) or path[2] != 'preview_vault' or old_value is not None:
                raise ValueError('unexpected catalog change')
            item = source['assets'][path[1]]
            previews = {str(old.parent/Path(item['preview'])).replace('\\','/').casefold()}
            if old.is_relative_to(vault):
                parts = old.relative_to(vault).parts
                if len(parts) >= 4:
                    package = vault.joinpath(*parts[:3])
                    previews.add(str(package/Path(item['preview'])).replace('\\','/').casefold())
                    previews.add(str(package.parent/Path(item['preview'])).replace('\\','/').casefold())
            row = next((r for key,r in expected.items() if str(vault/Path(key)).replace('\\','/').casefold() in previews), None)
            if row is None or item['id'] in ids or new_value.casefold() != row['retained'].casefold() or item.get('preview_sha256') != row['sha256']:
                raise ValueError('catalog preview mapping differs')
            found.add(row['old'].casefold()); ids.add(item['id'])
            for rel in ('old', 'retained'):
                with storage.locked_source(storage.confined(vault, vault/row[rel]), share_delete=False) as stream:
                    if hashlib.file_digest(stream, 'sha256').hexdigest() != row['sha256']:
                        raise ValueError('preview SHA changed')
    if ids != set(plan['preview_ids']) or found != set(expected):
        raise ValueError('preview ID coverage differs')
    registry = json.loads(registry_raw); changed = []; origin_hashes = {}
    def origin_hash(path):
        path=storage.confined(vault,Path(path))
        if path not in origin_hashes:origin_hashes[path]=storage.sha(path.read_bytes())
        return origin_hashes[path]
    for pack, pins in plan['packs'].items():
        docs = {}
        for key, name in (('details', 'details.v1.json'), ('profiles', 'profiles.v1.json')):
            original = storage.confined(vault, vault/registry['packs'][pack]['path']/name).read_bytes()
            staged = (stage/pack/name).read_bytes()
            if storage.sha(original) != registry['packs'][pack]['files'][name] or storage.sha(staged) != pins[name]:
                raise ValueError('snapshot SHA changed')
            before, after = json.loads(original), json.loads(staged)
            for path, previous, current in compare(before, after):
                if path and path[-1]=='source_catalog_archive_origin' and previous is None:
                    prior_node=before
                    after_node=after
                    for component in path[:-1]:
                        prior_node=prior_node[component];after_node=after_node[component]
                    old_catalog=prior_node.get('source_catalog') if isinstance(prior_node,dict) else None
                    target=catalog_map.get(str(old_catalog).casefold())
                    if target is None or after_node.get('source_catalog')!=str(target):raise ValueError('new archive origin lacks matching redirect')
                    if current!={'path':old_catalog,'sha256':origin_hash(old_catalog)}:raise ValueError('new archive origin differs')
                    continue
                target = catalog_map.get(str(previous).casefold())
                if not path or path[-1] != 'source_catalog' or target is None or current != str(target):
                    raise ValueError('unexpected metadata change')
                node = after
                for component in path[:-1]: node = node[component]
                if not isinstance(node, dict) or not isinstance(node.get('id'), str):
                    raise ValueError('changed pointer has no identity')
                origin = node.get('source_catalog_archive_origin')
                if not isinstance(origin, dict) or set(origin) != {'path', 'sha256'}:
                    raise ValueError('archive origin missing')
                original_catalog = storage.confined(vault, Path(origin['path']))
                if original_catalog.parent != target.parent or origin_hash(original_catalog) != origin['sha256']:
                    raise ValueError('archive origin differs')
                changed.append(node['id'])
            docs[key] = after
        if storage.sha(encoded({'profiles':docs['profiles'], 'details':docs['details']})) != pins['revision']:
            raise ValueError('snapshot revision differs')
    if set(changed) != set(plan['changed_ids']) or len(changed) != len(set(changed)):
        raise ValueError('metadata pointer coverage differs')
    if any(storage.sha(path.read_bytes())!=pin for path,pin in origin_hashes.items()):raise ValueError('archive origin changed during verification')
    if registry_path.read_bytes() != registry_raw or support_path.read_bytes() != support_raw or (stage/'plan.json').read_bytes() != plan_raw:
        raise ValueError('inputs changed')
    return {'state':'stage_verified', 'previews':len(ids), 'changed_ids':len(changed),
            'packs':len(plan['packs']), 'plan_sha256':storage.sha(plan_raw)}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('vault', 'stage', 'output'):
        parser.add_argument('--'+name, type=Path, required=True)
    args = parser.parse_args()
    result = verify(args.vault, args.stage)
    with args.output.open('x', encoding='utf8') as f:
        json.dump(result, f, indent=2); f.write('\n')
    print(json.dumps(result))
