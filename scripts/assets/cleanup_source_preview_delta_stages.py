"""Remove stage copies after confirming their durable Vault counterparts."""
import json
import shutil
from pathlib import Path

import vault_storage as storage

WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
VAULT = Path(r'F:\OpenRPG_AssetVault')
STAGE = WORK / 'source-preview-png-deltas-stage-20261115'
HARNESS = WORK / 'source-preview-deltas-native-harness-20261115'


def main():
    work, vault = WORK.resolve(strict=True), VAULT.resolve(strict=True)
    registry_path = vault / 'metadata/asset-source-support-registry.v1.json'
    registry_raw = registry_path.read_bytes()
    pointer = json.loads(registry_raw)
    plan = json.loads((STAGE / 'plan.json').read_bytes())
    active = storage.confined(vault, vault / pointer['path'])
    if pointer['sha256'] != plan['new_catalog_sha256'] or storage.sha(active.read_bytes()) != pointer['sha256']:
        raise ValueError('active catalog differs')
    pairs = [(STAGE / 'catalog.json', pointer['sha256']),
             (HARNESS / 'source-support.v1.json', pointer['sha256'])]
    receipt = json.loads((WORK / 'prior-source-catalog-ac39461e-retirement.json').read_bytes())
    archive = storage.confined(vault, vault / receipt['archive'])
    if receipt['state'] != 'removed_verified' or storage.sha(archive.read_bytes()) != receipt['archive_sha256']:
        raise ValueError('functional recovery archive differs')
    pairs.append((WORK / 'prior-source-catalog-ac39461e.zip', receipt['archive_sha256']))
    total = 0
    for path, expected in pairs:
        if (not path.is_relative_to(work) or path.is_symlink() or path.lstat().st_file_attributes & 0x400
                or storage.sha(path.read_bytes()) != expected):
            raise ValueError('stage file changed: ' + str(path))
        total += path.stat().st_size
    if registry_path.read_bytes() != registry_raw:
        raise ValueError('registry changed during cleanup')
    before = shutil.disk_usage(work).free
    for path, _ in pairs:
        path.unlink()
    if any(path.exists() for path, _ in pairs):
        raise ValueError('stage files remain')
    print(json.dumps({'state': 'removed_verified', 'files': len(pairs), 'logical_bytes': total,
                      'free_delta_observed': shutil.disk_usage(work).free - before}))


if __name__ == '__main__':
    main()
