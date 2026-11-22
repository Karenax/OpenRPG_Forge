"""Stage qualified source cards backed by the same source and LOD identity."""
import copy
import json
import re
from pathlib import Path

import vault_storage as storage
from stage_source_support_relinks import digest_file, norm


def prepare(vault, inventory_path):
    vault = vault.resolve(strict=True)
    inventory_raw = inventory_path.read_bytes()
    inventory = json.loads(inventory_raw)
    sp = storage.confined(vault, vault/'metadata/asset-source-support-registry.v1.json')
    mp = storage.confined(vault, vault/'metadata/asset-import-registry.v1.json')
    sb, mb = sp.read_bytes(), mp.read_bytes()
    if storage.sha(sb) != inventory['source_registry_sha256']:
        raise ValueError('inventory registry changed')
    pointer = json.loads(sb)
    original = storage.confined(vault, vault/pointer['path']).read_bytes()
    if storage.sha(original) != pointer['sha256']:
        raise ValueError('source catalog hash changed')
    current = json.loads(original)
    by_id = {item['id']: item for item in current['assets']}
    pairs = inventory['pairs']
    if not pairs or len(by_id) != len(current['assets']):
        raise ValueError('invalid catalog or empty pairs')
    seen, payloads = set(), {}
    staged = copy.deepcopy(current)
    staged_ids = {item['id']: item for item in staged['assets']}
    for pair in pairs:
        old, kept = pair['hdrp_id'], pair['urp_id']
        if old in seen or kept in seen or old not in by_id or kept not in by_id:
            raise ValueError('duplicate or missing card')
        seen.update((old, kept))
        left, right = by_id[old], by_id[kept]
        dungeon = (left.get('pack_id') == 'hivemind.dungeon-builder'
                   and right.get('pack_id') == 'hivemind.dungeon-builder.variant-0a3b8a177b40ffbb'
                   and old.split('.')[-1] == kept.split('.')[-1])
        def lod(ident):
            match = re.search(r'-lod(\d+)$', ident, re.I)
            return int(match.group(1)) if match else 0
        def mountain_path(card):
            path = card.get('source_asset_path')
            if not isinstance(path, str):
                return None
            return re.sub(r'(?i)(?<=/)(?:hdrp)/', '', path.replace('\\', '/')).casefold()
        mountain = (left.get('pack_id') == 'hivemind.mountain-ancient-mountain'
                    and right.get('pack_id') == 'hivemind.mountain-ancient-mountain.variant-c6ace77e9bfd4c77'
                    and mountain_path(left) is not None and mountain_path(left) == mountain_path(right)
                    and lod(old) == lod(kept))
        if (not (dungeon or mountain)
                or left.get('consolidated_sources') or right.get('consolidated_sources')):
            raise ValueError('identity or pack differs')
        for path_key, hash_key in (('source_file','source_sha256'),('source_meta_file','source_meta_sha256')):
            path, pin = left.get(path_key), left.get(hash_key)
            if not isinstance(path, str) or path != right.get(path_key) or pin != right.get(hash_key) or not storage.valid_hex(pin, 64):
                raise ValueError('source path or pin differs')
            norm(path)
            if path not in payloads:
                payloads[path] = digest_file(storage.confined(vault, vault/path))
            if payloads[path] != pin:
                raise ValueError('source bytes differ')
        alias = {'retired_id':old, 'original_detail':copy.deepcopy(left)}
        if left.get('preview_sha256') != right.get('preview_sha256'):
            alias['preserve_distinct_preview'] = True
        staged_ids[kept]['consolidated_sources'] = [alias]
    staged['assets'] = [item for item in staged['assets'] if item['id'] not in {p['hdrp_id'] for p in pairs}]
    if sp.read_bytes() != sb or mp.read_bytes() != mb or inventory_path.read_bytes() != inventory_raw:
        raise ValueError('stage inputs changed')
    raw = (json.dumps(staged, sort_keys=True, ensure_ascii=False, indent=2)+'\n').encode('utf8')
    plan = {'schema':'openrpg.explicit-identical-source-card-stage.v1','state':'prepared_only',
            'source_registry_sha256':storage.sha(sb),'asset_registry_sha256':storage.sha(mb),
            'old_catalog_sha256':storage.sha(original),'new_catalog_sha256':storage.sha(raw),
            'inventory_sha256':storage.sha(inventory_raw),'pairs':pairs,'payloads_verified':len(payloads),
            'limitations':'No files removed; distinct previews and original details preserved.'}
    return raw, plan


if __name__ == '__main__':
    import argparse
    parser=argparse.ArgumentParser(description=__doc__)
    for key in ('vault','inventory','stage'):parser.add_argument('--'+key,type=Path,required=True)
    args=parser.parse_args()
    work=Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if args.stage.resolve(strict=False).parent!=work or args.stage.exists():parser.error('invalid stage')
    raw,plan=prepare(args.vault,args.inventory)
    args.stage.mkdir()
    (args.stage/'source-support.v1.json').write_bytes(raw)
    (args.stage/'plan.json').write_text(json.dumps(plan,indent=2)+'\n',encoding='utf8')
    print(json.dumps({'pairs':len(plan['pairs']),'payloads_verified':plan['payloads_verified']}))
