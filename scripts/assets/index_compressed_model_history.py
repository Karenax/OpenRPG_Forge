"""Write a durable Vault index for verified compressed model history files."""
import json
import sys
from pathlib import Path

import vault_storage as storage
from publish_variant_transition import exclusive_storage_lock

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
SCRIPTS = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts')


def main():
    vault = VAULT.resolve(strict=True)
    audit = json.loads((WORK / 'compressible-model-history-audit-20261115.json').read_bytes())
    journal = WORK / 'compressible-model-history-retirement-20261115.jsonl'
    raw_journal = journal.read_bytes()
    events = [json.loads(line) for line in raw_journal.splitlines()]
    final = [x for x in events if x['state'] in ('removed_verified', 'no_allocation_gain')]
    if (len(final) != len(audit['eligible_paths'])
            or {x['path'].casefold() for x in final} != set(audit['eligible_paths'])):
        raise ValueError('journal does not cover eligible inventory')
    sys.path.insert(0, str(SCRIPTS))
    import asset_import
    import source_support_import
    with asset_import.locked(vault), exclusive_storage_lock(vault):
        model = (vault / 'metadata/asset-import-registry.v1.json').read_bytes()
        source = (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes()
        if storage.sha(model) != audit['model_registry_sha256'] or storage.sha(source) != audit['source_registry_sha256']:
            raise ValueError('registry changed')
        for row in final:
            original = vault / row['path']
            if row['state'] == 'removed_verified':
                if original.exists():
                    raise ValueError('compressed original unexpectedly exists')
                gzip_path = storage.confined(vault, vault / (row['path'] + '.gz'))
                if gzip_path.stat().st_size != row['gzip_bytes']:
                    raise ValueError('compressed sidecar size changed')
            elif not original.is_file():
                raise ValueError('uncompressed no-gain file is absent')
        index = {'schema': 'openrpg.compressed-model-history-index.v1',
                 'model_registry_sha256': storage.sha(model), 'source_registry_sha256': storage.sha(source),
                 'journal_sha256': storage.sha(raw_journal),
                 'restore_tool': 'OpenRPG_Forge-Rust/scripts/assets/restore_compressed_model_history.py',
                 'files': final}
        target = vault / 'metadata/compressed-model-history-index-20261115.json'
        if target.exists():
            raise ValueError('index already exists')
        data = source_support_import.canonical_json(index)
        source_support_import.atomic_write(target, data)
        if target.read_bytes() != data:
            raise ValueError('index readback failed')
    print(json.dumps({'state': 'indexed', 'files': len(final), 'path': str(target), 'sha256': storage.sha(data)}))


if __name__ == '__main__':
    main()
