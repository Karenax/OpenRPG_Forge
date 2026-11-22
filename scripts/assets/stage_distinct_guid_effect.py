"""Stage the identical Medieval/Witch fire source with both Unity GUIDs intact."""
import copy
import json
from pathlib import Path

import vault_storage as storage
from stage_source_support_relinks import digest_file, norm

OLD = 'hivemind.witch-house.variant-7a87221d80c1a122.effect-source-prefab-f029f8a7068af354a89918469f532e36'
KEEP = 'hivemind.medieval-kingdom.effect-source-prefab-b06bcf97bece9c64fa9cf91dfac6e1f4'
VARIATION = {'kind': 'shared_source_distinct_guid'}


def prepare(vault, source_importer):
    vault = vault.resolve(strict=True)
    state = source_importer.load_state(vault)
    catalog = copy.deepcopy(state['catalog'])
    by_id = {c['id']: c for c in catalog['assets']}
    if len(by_id) != len(catalog['assets']) or OLD not in by_id or KEEP not in by_id:
        raise ValueError('expected effect cards not present')
    old, keep = by_id[OLD], by_id[KEEP]
    if old.get('license') != keep.get('license') or old.get('source_sha256') != keep.get('source_sha256'):
        raise ValueError('source or license differs')
    if old.get('source_file') != keep.get('source_file'):
        raise ValueError('sources must already share a physical file')
    norm(old['source_file'])
    if digest_file(storage.confined(vault, vault/old['source_file'])) != old['source_sha256']:
        raise ValueError('shared source SHA differs')
    source_importer.validate_distinct_guid_variant(old, keep, vault)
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
        source_importer.validate_distinct_guid_variant(detail, keep, vault)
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
    plan = {'schema':'openrpg.distinct-guid-effect-stage.v1', 'state':'prepared_only',
            'source_registry_sha256':storage.sha(state['support_registry_raw']),
            'asset_registry_sha256':storage.sha(state['asset_registry_raw']),
            'old_catalog_sha256':storage.sha(state['catalog_raw']), 'new_catalog_sha256':storage.sha(raw),
            'source_importer_sha256':storage.sha(Path(source_importer.__file__).read_bytes()),
            'pairs':[{'hdrp_id':OLD, 'urp_id':KEEP}], 'preserve_taxonomy':True,
            'inherited_aliases':len(inherited), 'limitations':'Stage only; no publication or physical removal.'}
    return raw, plan
