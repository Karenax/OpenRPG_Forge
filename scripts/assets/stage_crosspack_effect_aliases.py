"""Prepare shared-source effect cards while preserving all existing aliases.

This tool only creates a reviewable stage. It does not publish or delete files.
"""
import collections
import copy
import hashlib
import json
from pathlib import Path, PurePosixPath

import vault_storage as storage
from stage_source_support_relinks import digest_file, norm


def prepare(vault, leads_path, provenance_path):
    vault = vault.resolve(strict=True)
    lead_bytes, provenance_bytes = leads_path.read_bytes(), provenance_path.read_bytes()
    leads, provenance = json.loads(lead_bytes), json.loads(provenance_bytes)
    sp = storage.confined(vault, vault/'metadata/asset-source-support-registry.v1.json')
    mp = storage.confined(vault, vault/'metadata/asset-import-registry.v1.json')
    sb, mb = sp.read_bytes(), mp.read_bytes()
    registry_sha = storage.sha(sb)
    if leads['registry_sha256'] != registry_sha or provenance['registry_sha256'] != registry_sha:
        raise ValueError('source registry changed')
    pointer = json.loads(sb)
    original = storage.confined(vault, vault/pointer['path']).read_bytes()
    if storage.sha(original) != pointer['sha256']:
        raise ValueError('source catalog SHA differs')
    catalog = json.loads(original)
    cards = {c['id']: c for c in catalog['assets']}
    if len(cards) != len(catalog['assets']):
        raise ValueError('duplicate card IDs')
    proofs = {p['id']: p for p in provenance['cards']}
    if len(proofs) != len(provenance['cards']):
        raise ValueError('duplicate provenance records')
    modified = copy.deepcopy(catalog)
    staged = {c['id']: c for c in modified['assets']}
    selected, pairs, payloads = set(), [], {}
    allowed_names = {'ps_dust.prefab', 'ps_smokeparticle.prefab', 'ps_fireparticle.prefab',
                     'ps_candleflame.prefab', 'ps_leaves.prefab'}
    for group in leads['groups']:
        partitions = collections.defaultdict(list)
        for row in group['cards']:
            card = cards[row['id']]
            proof = proofs.get(card['id'])
            def matches_index(kind, pin):
                path = str(card.get('source_asset_path', '')).replace('\\', '/').casefold()
                return any(isinstance(item, dict) and item.get('sha256') == card.get(pin)
                           and str(item.get('source_path', '')).replace('\\', '/').casefold() == path
                           for item in proof.get(kind, []))
            if (not proof or proof.get('guid') != card.get('source_guid')
                    or proof.get('archive_sha256') != card.get('source_archive_sha256')
                    or not matches_index('asset_matches', 'source_sha256')
                    or not matches_index('meta_matches', 'source_meta_sha256')
                    or (card.get('source_direct_archive_is_nested') is True
                        and proof.get('checked_nested_archive_sha256') != card.get('source_direct_archive_sha256'))):
                raise ValueError('missing indexed source provenance')
            name = PurePosixPath(str(card.get('source_asset_path', '')).replace('\\', '/')).name.casefold()
            if name not in allowed_names or not card.get('id', '').startswith('hivemind.'):
                raise ValueError('effect outside explicit scope')
            fields = ('source_file', 'source_sha256', 'source_meta_file', 'source_meta_sha256',
                      'source_guid', 'license')
            key = tuple(card.get(field) for field in fields)
            if card.get('source_sha256') != group['sha256'] or None in key:
                raise ValueError('effect identity differs')
            partitions[key].append(card['id'])
        for key, ids in partitions.items():
            if len(ids) < 2:
                continue
            ids.sort()
            owner = ids[0]
            for path, pin in ((key[0], key[1]), (key[2], key[3])):
                norm(path)
                if not storage.valid_hex(pin, 64):
                    raise ValueError('invalid payload hash')
                if path not in payloads:
                    payloads[path] = digest_file(storage.confined(vault, vault/path))
                if payloads[path] != pin:
                    raise ValueError('payload SHA differs')
            aliases = staged[owner].setdefault('consolidated_sources', [])
            if not isinstance(aliases, list):
                raise ValueError('invalid existing aliases')
            for old in ids[1:]:
                if old in selected or owner in selected:
                    raise ValueError('overlapping groups')
                prior = staged[old]
                previous_aliases = prior.pop('consolidated_sources', [])
                if not isinstance(previous_aliases, list):
                    raise ValueError('invalid inherited aliases')
                alias = {'retired_id': old, 'original_detail': copy.deepcopy(prior)}
                if prior.get('preview_sha256') != staged[owner].get('preview_sha256'):
                    alias['preserve_distinct_preview'] = True
                aliases.append(alias)
                for inherited in previous_aliases:
                    inherited = copy.deepcopy(inherited)
                    if inherited['original_detail'].get('preview_sha256') != staged[owner].get('preview_sha256'):
                        inherited['preserve_distinct_preview'] = True
                    aliases.append(inherited)
                pairs.append({'hdrp_id': old, 'urp_id': owner})
                selected.add(old)
    if not pairs:
        raise ValueError('no qualifying shared-source effects')
    modified['assets'] = [c for c in modified['assets'] if c['id'] not in selected]
    if sp.read_bytes() != sb or mp.read_bytes() != mb or leads_path.read_bytes() != lead_bytes or provenance_path.read_bytes() != provenance_bytes:
        raise ValueError('stage inputs changed')
    raw = (json.dumps(modified, sort_keys=True, ensure_ascii=False, indent=2)+'\n').encode('utf8')
    plan = {'schema': 'openrpg.crosspack-effect-alias-stage.v1', 'state': 'prepared_only',
            'source_registry_sha256': storage.sha(sb), 'asset_registry_sha256': storage.sha(mb),
            'old_catalog_sha256': storage.sha(original), 'new_catalog_sha256': storage.sha(raw),
            'leads_sha256': storage.sha(lead_bytes), 'provenance_sha256': storage.sha(provenance_bytes),
            'pairs': pairs, 'payloads_verified': len(payloads), 'preserve_taxonomy': True,
            'limitations': 'Source cards only; archives and shared physical assets are preserved.'}
    return raw, plan


if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ('vault', 'leads', 'provenance', 'stage'):
        parser.add_argument('--'+key, type=Path, required=True)
    args = parser.parse_args()
    work = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if args.stage.resolve(strict=False).parent != work or args.stage.exists():
        parser.error('stage must be a new direct child of conversion work')
    raw, plan = prepare(args.vault, args.leads, args.provenance)
    args.stage.mkdir()
    (args.stage/'source-support.v1.json').write_bytes(raw)
    (args.stage/'plan.json').write_text(json.dumps(plan, indent=2)+'\n', encoding='utf8')
    print(json.dumps({'pairs': len(plan['pairs']), 'payloads_verified': plan['payloads_verified']}))
