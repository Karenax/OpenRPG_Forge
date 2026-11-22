"""Prepare glTF-only URI relinks for exact Quaternius outfit textures."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import urllib.parse
import zipfile

import vault_storage as storage

PACK = Path('normalized/quaternius/modular-character-outfits-fantasy-standard')
ARCHIVE = Path('originals/quaternius/modular-character-outfits-fantasy-standard/Modular Character Outfits - Fantasy[Standard].zip')
ARCHIVE_SHA = 'c3468b18871cc8c8f05ab14df7712baf22cb9f389cbd870babf130e595187f70'


def digest(path):
    with storage.locked_source(path, share_delete=False) as f:
        before = os.fstat(f.fileno()); sha = hashlib.file_digest(f, 'sha256').hexdigest(); after = os.fstat(f.fileno())
    if (before.st_size, before.st_mtime_ns) != (after.st_size, after.st_mtime_ns):
        raise ValueError('file changed while hashing')
    return sha, before.st_size


def prepare(vault, inventory, stage):
    vault = vault.resolve(strict=True)
    work = Path('E:/OpenRPG_Forge/.build/asset-conversion').resolve(strict=True)
    if stage.resolve(strict=False).parent != work or stage.exists():
        raise ValueError('stage must be a new direct child of work')
    invraw = inventory.read_bytes(); inv = json.loads(invraw)
    archive = storage.confined(vault, vault / ARCHIVE)
    if digest(archive)[0] != ARCHIVE_SHA:
        raise ValueError('archive SHA differs')
    root = storage.confined(vault, vault / PACK)
    pointers = [vault / 'metadata/asset-import-registry.v1.json', vault / 'metadata/asset-source-support-registry.v1.json']
    pins = [p.read_bytes() for p in pointers]
    mappings = {}; models = []
    for group in inv['groups']:
        paths = [x['path'] for x in group['files']]
        if not paths or not all(p.startswith(PACK.as_posix() + '/') for p in paths):
            continue
        originals = [p for p in paths if '/Textures/' in p and '/Base Chars/' not in p]
        copies = [p for p in paths if '/Exports/glTF (Godot-Unreal)/' in p]
        if len(originals) != 1 or len(copies) != 2:
            raise ValueError('unexpected texture grouping')
        keep = storage.confined(vault, vault / originals[0])
        if digest(keep) != (group['sha256'], group['bytes']):
            raise ValueError('retained texture changed')
        for name in copies:
            old = storage.confined(vault, vault / name)
            if digest(old) != (group['sha256'], group['bytes']):
                raise ValueError('duplicate texture changed')
            mappings[str(old).casefold()] = {'old':str(old), 'retained':str(keep),
                                             'sha256':group['sha256'], 'bytes':group['bytes']}
    if len(mappings) != 24:
        raise ValueError('unexpected copy count')
    with zipfile.ZipFile(archive) as source:
        names = {n.casefold():n for n in source.namelist()}
        for path in sorted(root.rglob('*.gltf')):
            path = storage.confined(vault, path); raw = path.read_bytes(); doc = json.loads(raw.decode('utf-8-sig')); changes = []
            relative = path.relative_to(root).as_posix().casefold()
            if relative not in names or source.read(names[relative]) != raw:
                raise ValueError('model differs from pinned archive: ' + str(path))
            for i, image in enumerate(doc.get('images', [])):
                uri = image.get('uri')
                if not isinstance(uri, str) or uri.startswith('data:'):
                    continue
                old = (path.parent / urllib.parse.unquote(uri)).resolve(strict=True)
                match = mappings.get(str(old).casefold())
                if match:
                    relative = Path(os.path.relpath(match['retained'], path.parent)).as_posix()
                    newuri = urllib.parse.quote(relative, safe='/.-_')
                    if (path.parent / urllib.parse.unquote(newuri)).resolve(strict=True) != Path(match['retained']):
                        raise ValueError('new image path differs')
                    image['uri'] = newuri
                    changes.append({'index':i, 'old':uri, 'new':newuri, 'sha256':match['sha256']})
            if changes:
                new = (json.dumps(doc, ensure_ascii=False, indent=2) + '\n').encode('utf8')
                models.append((path, raw, new, changes))
    if len(models) != 24 or sum(len(m[3]) for m in models) != 90:
        raise ValueError('unexpected glTF or URI coverage')
    if any(p.read_bytes() != b for p,b in zip(pointers,pins)) or inventory.read_bytes() != invraw:
        raise ValueError('registry or inventory changed')
    stage.mkdir(); records = []
    for i,(path, raw, new, changes) in enumerate(models):
        if path.read_bytes() != raw:
            raise ValueError('model changed')
        name = 'gltf-%03d.json' % i; (stage/name).write_bytes(new)
        records.append({'path':str(path), 'stage_file':name, 'old_sha256':storage.sha(raw),
                        'new_sha256':storage.sha(new), 'changes':changes})
    result = {'state':'prepared_only', 'archive_sha256':ARCHIVE_SHA, 'inventory_sha256':storage.sha(invraw),
              'model_registry_sha256':storage.sha(pins[0]), 'source_registry_sha256':storage.sha(pins[1]),
              'mappings':list(mappings.values()), 'documents':records,
              'limitations':'Prepared only; FBX, external tools, publication and removal not qualified.'}
    (stage/'plan.json').write_text(json.dumps(result, ensure_ascii=False, indent=2)+'\n', encoding='utf8')
    return result


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault','inventory','stage'):
        p.add_argument('--'+name, required=True, type=Path)
    a = p.parse_args(); result = prepare(a.vault, a.inventory, a.stage)
    print(json.dumps({'state':result['state'], 'textures':len(result['mappings']),
                      'models':len(result['documents']), 'uri_changes':sum(len(x['changes']) for x in result['documents'])}))
