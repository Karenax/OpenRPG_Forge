"""Prepare a full delivery overlay for exact duplicate files; never delete."""
import argparse
import json
from pathlib import Path

import vault_storage as storage
from unity_shared_overlay import inventory_tree, file_pin


def prepare(vault, root_rel, candidates):
    vault = vault.resolve(strict=True)
    root = storage.confined(vault, vault / root_rel)
    candidate_raw = candidates.read_bytes()
    source_ptr = storage.confined(vault, vault / 'metadata/asset-source-support-registry.v1.json')
    registry_raw = source_ptr.read_bytes()
    files, directories = inventory_tree(root)
    aliases = {}
    for row in json.loads(candidate_raw)['rows']:
        old = storage.confined(vault, vault / row['old'])
        keep = storage.confined(vault, vault / row['retained'])
        if not old.is_relative_to(root) or not keep.is_relative_to(root) or old == keep:
            raise ValueError('duplicate mapping must stay inside the delivery')
        logical = old.relative_to(root).as_posix().casefold()
        if logical in aliases or logical not in files or not storage.valid_hex(row['sha256'], 64):
            raise ValueError('invalid duplicate mapping')
        if file_pin(old) != (row['sha256'], row['bytes']) or file_pin(keep) != (row['sha256'], row['bytes']):
            raise ValueError('duplicate bytes differ')
        aliases[logical] = row
    if not aliases or any((vault / x['retained']).relative_to(root).as_posix().casefold() in aliases for x in aliases.values()):
        raise ValueError('empty or overlapping duplicate mapping')
    result = []
    for key, (rel, path) in sorted(files.items()):
        pin, size = file_pin(storage.confined(vault, path))
        row = aliases.get(key)
        if row is not None and (pin, size) != (row['sha256'], row['bytes']):
            raise ValueError('original changed during inventory')
        result.append({'logical': rel, 'vault_path': row['retained'] if row else path.relative_to(vault).as_posix(),
                       'sha256': pin, 'bytes': size})
    if source_ptr.read_bytes() != registry_raw or candidates.read_bytes() != candidate_raw:
        raise ValueError('inputs changed')
    return {'schema':'openrpg.unity-shared-overlay.v1','state':'prepared_only',
            'source_root':root.relative_to(vault).as_posix(),'source_registry_sha256':storage.sha(registry_raw),
            'comparison_sha256':storage.sha(candidate_raw),'directories':directories,'files':result,
            'shared_files':len(aliases),'logical_bytes':sum(x['bytes'] for x in result),
            'limitations':'Prepared only; direct delivery readers are not adapted and no deletion is authorized.'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--vault', type=Path, required=True)
    parser.add_argument('--root', required=True)
    parser.add_argument('--candidates', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    result = prepare(args.vault,args.root,args.candidates)
    with args.output.open('x',encoding='utf8',newline='\n') as out:
        json.dump(result,out,ensure_ascii=False,indent=2);out.write('\n')
    print(json.dumps({'files':len(result['files']),'shared_files':result['shared_files'],'bytes':result['logical_bytes']}))
