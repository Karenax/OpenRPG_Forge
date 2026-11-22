"""Retire verified, reconstructible payload copies from the completed E: stage."""
import hashlib
import json
import os
import shutil
from pathlib import Path

ROOT = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
STAGE = ROOT / 'source-model-counterparts-bulk-stage-20261115'


def main():
    stage = STAGE.resolve(strict=True)
    if stage.parent != ROOT or STAGE.is_symlink() or (STAGE.lstat().st_file_attributes & 0x400):
        raise ValueError('stage outside the intended workspace')
    manifest = json.loads((stage / 'stage.json').read_bytes())
    files = [(stage / p['path'], p['sha256']) for p in manifest['model_packs'].values()]
    files.append((stage / 'source-support.json', manifest['source_catalog_sha256']))
    if len(files) != 20 or len({path for path, _ in files}) != len(files):
        raise ValueError('unexpected stage contents')
    total = 0
    for path, digest in files:
        if (path.parent != stage or path.is_symlink() or not path.is_file()
                or (path.lstat().st_file_attributes & 0x400)):
            raise ValueError('unexpected file: ' + str(path))
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError('file changed: ' + str(path))
        total += len(data)
    before = shutil.disk_usage(stage).free
    for path, _ in files:
        path.unlink()
    if any(path.exists() for path, _ in files):
        raise ValueError('stage payload remains')
    after = shutil.disk_usage(stage).free
    print(json.dumps({'removed_files': len(files), 'logical_bytes': total,
                      'observed_free_delta_bytes': after - before,
                      'retained': ['stage.json', 'reader-qualification.json']}))


if __name__ == '__main__':
    main()
