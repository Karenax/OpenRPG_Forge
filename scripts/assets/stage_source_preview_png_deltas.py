"""Prepare reversible sharing for equivalent previews of one source asset.

Only unambiguous source-owner/alias pairs are staged. No Vault files are
modified and no previews are retired. Each former PNG remains reconstructible
byte-for-byte from the kept PNG and its ancillary chunk delta.
"""
import argparse
import copy
import json
from pathlib import Path

import png_exact_metadata_delta as delta
import vault_storage as storage


def prepare(vault, classification):
    vault = vault.resolve(strict=True)
    source_ptr = vault / 'metadata/asset-source-support-registry.v1.json'
    model_ptr = vault / 'metadata/asset-import-registry.v1.json'
    sr, mr = source_ptr.read_bytes(), model_ptr.read_bytes()
    if storage.sha(sr) != classification['source_registry_sha256'] or storage.sha(mr) != classification['model_registry_sha256']:
        raise ValueError('classification is stale')
    pointer = json.loads(sr)
    catalog_raw = storage.confined(vault, vault / pointer['path']).read_bytes()
    if storage.sha(catalog_raw) != pointer['sha256']:
        raise ValueError('source catalog mismatch')
    catalog = copy.deepcopy(json.loads(catalog_raw))
    owners = {c['id']: c for c in catalog['assets']}
    if len(owners) != len(catalog['assets']):
        raise ValueError('duplicate source owner')
    plans, skipped = [], []
    for group in classification['groups']:
        if (not group['same_color_metadata'] or len(group['paths']) != 2
                or len(group['common_owners']) != 1
                or any(i['kind'] != 'source' for p in group['paths'] for i in p['ids'])):
            continue
        owner_id = group['common_owners'][0]
        owner = owners.get(owner_id)
        if owner is None or not isinstance(owner.get('preview'), str):
            continue
        keep_path = storage.confined(vault, vault / owner['preview'])
        keep_rows = [p for p in group['paths'] if Path(p['path']).resolve(strict=True) == keep_path]
        if len(keep_rows) != 1:
            continue
        kept = keep_rows[0]
        old = next(p for p in group['paths'] if p is not kept)
        ids = {i['id'] for i in old['ids']}
        if (not ids or any(i['owner'] != owner_id for i in old['ids'])
                or owner_id in ids):
            continue
        aliases = {a['retired_id']: a for a in owner.get('consolidated_sources', [])}
        if not ids <= aliases.keys():
            raise ValueError('preview alias missing')
        old_path = storage.confined(vault, Path(old['path']))
        old_rel, keep_rel = old_path.relative_to(vault).as_posix(), keep_path.relative_to(vault).as_posix()
        old_raw, keep_raw = old_path.read_bytes(), keep_path.read_bytes()
        if (storage.sha(old_raw) != old['sha256'] or storage.sha(keep_raw) != kept['sha256']
                or owner['preview_sha256'] != kept['sha256']):
            raise ValueError('preview SHA changed')
        try:
            recipe = delta.make(keep_raw, old_raw)
        except ValueError as exc:
            skipped.append({'path': old_rel, 'reason': str(exc)})
            continue
        for ident in ids:
            alias = aliases[ident]
            card = alias['original_detail']
            if (card.get('preview', '').casefold() != old_rel.casefold()
                    or card.get('preview_sha256') != old['sha256']
                    or 'original_preview_reconstruction' in alias):
                raise ValueError('alias preview changed')
            alias['original_preview_reconstruction'] = {'original_path': old_rel, 'base_path': keep_rel,
                                                         'recipe': recipe}
            card['preview'], card['preview_sha256'] = keep_rel, kept['sha256']
        plans.append({'owner': owner_id, 'aliases': sorted(ids), 'old': old_rel, 'retained': keep_rel,
                      'old_sha256': old['sha256'], 'retained_sha256': kept['sha256'],
                      'old_bytes': len(old_raw), 'recipe': recipe})
    if source_ptr.read_bytes() != sr or model_ptr.read_bytes() != mr:
        raise ValueError('registries changed')
    return catalog, {'state': 'prepared_only', 'source_registry_sha256': storage.sha(sr),
                     'model_registry_sha256': storage.sha(mr), 'old_catalog_sha256': pointer['sha256'],
                     'rows': plans, 'skipped': skipped,
                     'limitations': 'No publication or deletion. Active and historical consumers, '
                                    'recovery, and Studio reader must be qualified first.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--classification', type=Path, required=True)
    p.add_argument('--stage', type=Path, required=True)
    a = p.parse_args()
    root = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if a.stage.exists() or a.stage.resolve(strict=False).parent != root:
        raise ValueError('stage must be new under the conversion workspace')
    classification = json.loads(a.classification.read_bytes())
    catalog, plan = prepare(a.vault, classification)
    a.stage.mkdir()
    catalog_raw = (json.dumps(catalog, ensure_ascii=False, sort_keys=True, indent=2) + '\n').encode('utf8')
    if len(catalog_raw) > 64 * 1024 * 1024:
        raise ValueError('catalog exceeds reader limit')
    plan['new_catalog_sha256'] = storage.sha(catalog_raw)
    (a.stage / 'catalog.json').write_bytes(catalog_raw)
    (a.stage / 'plan.json').write_text(json.dumps(plan, ensure_ascii=False, indent=2) + '\n', encoding='utf8')
    print(json.dumps({'prepared': len(plan['rows']), 'skipped': len(plan['skipped']),
                      'logical_bytes': sum(x['old_bytes'] for x in plan['rows'])}))


if __name__ == '__main__':
    main()
