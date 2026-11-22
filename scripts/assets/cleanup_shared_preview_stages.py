"""Remove replaced E: staging payloads after their publication is verified."""
import json
import shutil
from pathlib import Path

import vault_storage as storage

WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
VAULT = Path(r'F:\OpenRPG_AssetVault')


def main():
    work, vault = WORK.resolve(strict=True), VAULT.resolve(strict=True)
    mr = (vault / 'metadata/asset-import-registry.v1.json').read_bytes()
    sr = (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes()
    model, source = json.loads(mr), json.loads(sr)
    r02, r03 = work / 'shared-source-preview-deltas-r02-20261115', work / 'shared-source-preview-deltas-r03-20261115'
    p02, p03 = json.loads((r02 / 'plan.json').read_bytes()), json.loads((r03 / 'plan.json').read_bytes())
    if source['sha256'] != p03['new_catalog_sha256']:
        raise ValueError('published source catalog changed')
    published = storage.confined(vault, vault / source['path']).read_bytes()
    if storage.sha(published) != source['sha256']:
        raise ValueError('published source catalog hash mismatch')
    for pack, pin in p03['packs'].items():
        entry = model['packs'][pack]
        raw = storage.confined(vault, vault / entry['path'] / 'details.v1.json').read_bytes()
        if storage.sha(raw) != pin['sha256'] or entry['files']['details.v1.json'] != pin['sha256']:
            raise ValueError('published model details changed')
    files = [(r02 / 'catalog.json', p02['new_catalog_sha256']), (r03 / 'catalog.json', p03['new_catalog_sha256']),
             (work / 'shared-preview-r03-native-source-harness/source-support.v1.json', p03['new_catalog_sha256'])]
    for stage, plan in ((r02, p02), (r03, p03)):
        files.extend((stage / pin['file'], pin['sha256']) for pin in plan['packs'].values())
    receipt = json.loads((work / 'prior-source-catalog-1be3d09d-retirement.json').read_bytes())
    archive = storage.confined(vault, vault / receipt['archive'])
    if receipt['state'] != 'removed_verified' or storage.sha(archive.read_bytes()) != receipt['archive_sha256']:
        raise ValueError('prior catalog recovery archive differs')
    files.append((work / 'prior-source-catalog-1be3d09d.zip', receipt['archive_sha256']))
    total = 0
    for path, expected in files:
        if (not path.is_relative_to(work) or path.is_symlink() or path.lstat().st_file_attributes & 0x400
                or storage.sha(path.read_bytes()) != expected):
            raise ValueError('staging file changed: ' + str(path))
        total += path.stat().st_size
    if ((vault / 'metadata/asset-import-registry.v1.json').read_bytes() != mr
            or (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != sr):
        raise ValueError('registry changed')
    before = shutil.disk_usage(work).free
    for path, _ in files:
        path.unlink()
    if any(path.exists() for path, _ in files):
        raise ValueError('staging file remains')
    print(json.dumps({'state': 'removed_verified', 'files': len(files), 'logical_bytes': total,
                      'free_delta_observed': shutil.disk_usage(work).free - before}))


if __name__ == '__main__':
    main()
