"""Write a durable Vault index for the verified historical-catalog archives."""
import importlib.util
import json
from pathlib import Path

import vault_storage as storage

VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
IMPORTER = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts\source_support_import.py')


def main():
    vault = VAULT.resolve(strict=True)
    journal = WORK / 'prior-source-catalogs-compaction-20261115.jsonl'
    entries = [json.loads(line) for line in journal.read_text(encoding='utf8').splitlines()]
    rows = [row for row in entries if row.get('state') == 'removed_verified']
    audit = json.loads((WORK / 'prior-source-catalogs-active-audit-20261115.json').read_bytes())
    if (len(rows) != len(audit['eligible_paths']) or len({r['sha256'] for r in rows}) != len(rows)
            or {r['original'].casefold() for r in rows} != set(audit['eligible_paths'])):
        raise ValueError('completed journal differs from eligible inventory')
    source = (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes()
    model = (vault / 'metadata/asset-import-registry.v1.json').read_bytes()
    if storage.sha(source) != audit['source_registry_sha256'] or storage.sha(model) != audit['model_registry_sha256']:
        raise ValueError('active registries changed')
    for row in rows:
        if (vault / row['original']).exists():
            raise ValueError('retired catalog unexpectedly exists')
        archive = storage.confined(vault, vault / row['archive'])
        if archive.stat().st_size != row['archive_bytes']:
            raise ValueError('archive size differs')
    index = {'schema': 'openrpg.compressed-source-catalog-index.v1',
             'source_registry_sha256': storage.sha(source), 'model_registry_sha256': storage.sha(model),
             'original_journal_sha256': storage.sha(journal.read_bytes()),
             'restore_tool': 'OpenRPG_Forge-Rust/scripts/assets/compact_prior_source_catalog.py',
             'restore_argument': '--catalog-sha <sha256> --restore', 'catalogs': rows}
    spec = importlib.util.spec_from_file_location('source_support_import', IMPORTER)
    importer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(importer)
    target = vault / 'metadata/asset-source-support-transactions/compressed-source-catalog-index-20261115.json'
    if target.exists():
        raise ValueError('index already exists')
    data = importer.canonical_json(index)
    importer.atomic_write(target, data)
    if target.read_bytes() != data:
        raise ValueError('index readback differs')
    print(json.dumps({'state': 'indexed', 'catalogs': len(rows),
                      'path': str(target), 'sha256': storage.sha(data)}))


if __name__ == '__main__':
    main()
