"""Stage the Medieval/Witch prefab pair differing only by root name."""
import copy
import json
from pathlib import Path

import vault_storage as storage
from stage_source_support_relinks import digest_file, norm

OLD = 'hivemind.witch-house.variant-7a87221d80c1a122.effect-source-prefab-b06bcf97bece9c64fa9cf91dfac6e1f4'
KEEP = 'hivemind.medieval-kingdom.effect-source-prefab-b06bcf97bece9c64fa9cf91dfac6e1f4'
VARIATION = {'kind': 'prefab_root_name_only'}


def prepare(vault, source_importer):
    vault = vault.resolve(strict=True)
    state = source_importer.load_state(vault)
    catalog = copy.deepcopy(state['catalog'])
    by_id = {c['id']: c for c in catalog['assets']}
    if len(by_id) != len(catalog['assets']) or OLD not in by_id or KEEP not in by_id:
        raise ValueError('expected effect cards not present')
    old, keep = by_id[OLD], by_id[KEEP]
    if (old.get('license') != keep.get('license') or old.get('source_guid') != keep.get('source_guid')
            or old.get('source_meta_sha256') != keep.get('source_meta_sha256')):
        raise ValueError('identity, metadata or license differs')
    for card in (old, keep):
        norm(card['source_file'])
        if digest_file(storage.confined(vault, vault/card['source_file'])) != card['source_sha256']:
            raise ValueError('source SHA differs')
    source_importer.validate_prefab_root_name_variant(old, keep, vault)
    inherited = old.pop('consolidated_sources', [])
    aliases = keep.setdefault('consolidated_sources', [])
    if not isinstance(aliases, list) or not isinstance(inherited, list):
        raise ValueError('invalid prior aliases')
    aliases.append({'retired_id':OLD, 'original_detail':copy.deepcopy(old), 'source_variation':VARIATION,
                    **({'preserve_distinct_preview':True} if old.get('preview_sha256') != keep.get('preview_sha256') else {})})
    for prior in inherited:
        prior = copy.deepcopy(prior)
        if prior.get('source_variation') is not None:
            raise ValueError('unexpected inherited variation')
        detail = prior.get('original_detail') or {}
        source_importer.validate_prefab_root_name_variant(detail, keep, vault)
        prior['source_variation'] = VARIATION
        if detail.get('preview_sha256') != keep.get('preview_sha256'):
            prior['preserve_distinct_preview'] = True
        aliases.append(prior)
    catalog['assets'] = [c for c in catalog['assets'] if c['id'] != OLD]
    source_importer.source_alias_ids(catalog, state['model_ids'])
    if (state['support_registry_path'].read_bytes() != state['support_registry_raw']
            or state['asset_registry_path'].read_bytes() != state['asset_registry_raw']):
        raise ValueError('registries changed')
    raw = (json.dumps(catalog, sort_keys=True, ensure_ascii=False, indent=2)+'\n').encode('utf8')
    plan = {'schema':'openrpg.prefab-name-effect-stage.v1', 'state':'prepared_only',
            'source_registry_sha256':storage.sha(state['support_registry_raw']),
            'asset_registry_sha256':storage.sha(state['asset_registry_raw']),
            'old_catalog_sha256':storage.sha(state['catalog_raw']), 'new_catalog_sha256':storage.sha(raw),
            'source_importer_sha256':storage.sha(Path(source_importer.__file__).read_bytes()),
            'pairs':[{'hdrp_id':OLD, 'urp_id':KEEP}], 'preserve_taxonomy':True,
            'inherited_aliases':len(inherited), 'limitations':'Stage only; no publication or physical removal.'}
    return raw, plan
