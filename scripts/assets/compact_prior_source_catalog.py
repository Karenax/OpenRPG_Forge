"""Prepare an exact compressed recovery copy of one replaced source catalog."""
import argparse
import contextlib
import hashlib
import importlib.util
import json
import os
import shutil
import zipfile
from pathlib import Path

from exclusive_source_delete import ExclusiveSource
from publish_variant_transition import exclusive_storage_lock
from retire_relinked_source_copies import active_references
from unity_shared_overlay import assert_no_shared_payload_references
import vault_storage as storage

VAULT = Path(r'F:\OpenRPG_AssetVault')
RELATIVE = 'metadata/asset-source-support-revisions/ac39461e78f27b828df302d0df2ad63b8842f23cdb7bbe921fec9cde0eebb50b/source-support.v1.json'
EXPECTED = 'ac39461e78f27b828df302d0df2ad63b8842f23cdb7bbe921fec9cde0eebb50b'
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion\prior-source-catalog-ac39461e.zip')
IMPORTER = Path(r'E:\CodexData\skills\openrpg-import-assets\scripts\source_support_import.py')
ARCHIVE_RELATIVE = 'metadata/asset-source-support-transactions/compressed-source-catalog-ac39461e.zip'
RECEIPT = Path(r'E:\OpenRPG_Forge\.build\asset-conversion\prior-source-catalog-ac39461e-retirement.json')


def create(source, output, relative, expected):
    return create_bytes(source.read_bytes(), output, relative, expected)


def create_bytes(raw, output, relative, expected):
    if storage.sha(raw) != expected:
        raise ValueError('source catalog hash mismatch')
    manifest = {'schema': 'openrpg.compressed-source-catalog.v1', 'path': relative,
                'sha256': expected, 'bytes': len(raw)}
    manifest_bytes = (json.dumps(manifest, sort_keys=True, indent=2) + '\n').encode('utf8')
    with zipfile.ZipFile(output, 'x', compression=zipfile.ZIP_DEFLATED,
                         compresslevel=6, allowZip64=True) as archive:
        archive.writestr('manifest.json', manifest_bytes)
        archive.writestr('source-support.v1.json', raw)
    validate(output, expected, relative)
    return manifest


def validate(archive_path, expected, relative):
    with zipfile.ZipFile(archive_path, 'r') as archive:
        if set(archive.namelist()) != {'manifest.json', 'source-support.v1.json'} or archive.testzip() is not None:
            raise ValueError('archive entries or CRC invalid')
        manifest = json.loads(archive.read('manifest.json'))
        raw = archive.read('source-support.v1.json')
    if (manifest.get('schema') != 'openrpg.compressed-source-catalog.v1'
            or manifest.get('path') != relative or manifest.get('sha256') != expected
            or manifest.get('bytes') != len(raw) or hashlib.sha256(raw).hexdigest() != expected):
        raise ValueError('archive content differs')
    return raw


def restore(vault, archive_path, relative, expected, apply=False):
    vault = vault.resolve(strict=True)
    if Path(relative).is_absolute() or '..' in Path(relative).parts:
        raise ValueError('catalog path outside Vault')
    archive_path = storage.confined(vault, archive_path)
    raw = validate(archive_path, expected, relative)
    target = vault / relative
    parent = storage.confined(vault, target.parent)
    if target.exists():
        if storage.confined(vault, target).read_bytes() != raw:
            raise ValueError('catalog already exists with different bytes')
        return 'already_present'
    if not apply:
        return 'restorable'
    with (parent / target.name).open('xb') as out:
        out.write(raw)
        out.flush()
        os.fsync(out.fileno())
    if target.read_bytes() != raw:
        raise ValueError('restored catalog readback mismatch')
    return 'restored'


def retire(vault, apply):
    vault = vault.resolve(strict=True)
    if RECEIPT.exists():
        raise ValueError('retirement receipt already exists')
    prepared = WORK.read_bytes()
    if validate(WORK, EXPECTED, RELATIVE) != storage.confined(vault, vault / RELATIVE).read_bytes():
        raise ValueError('prepared archive differs from original')
    spec = importlib.util.spec_from_file_location('source_support_import', IMPORTER)
    importer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(importer)
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        source, models = active_references(vault, {RELATIVE.casefold()})
        assert_no_shared_payload_references(vault, [RELATIVE])
        if json.loads(source).get('path', '').casefold() == RELATIVE.casefold():
            raise ValueError('catalog is active')
        old = storage.confined(vault, vault / RELATIVE)
        handle = stack.enter_context(ExclusiveSource(old))
        if handle.sha256() != EXPECTED or WORK.read_bytes() != prepared:
            raise ValueError('original or prepared archive changed')
        if ((vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != source
                or (vault / 'metadata/asset-import-registry.v1.json').read_bytes() != models):
            raise ValueError('active registry changed')
        if not apply:
            return {'state': 'dry_run_passed', 'original_bytes': old.stat().st_size,
                    'archive_bytes': len(prepared)}
        archive = vault / ARCHIVE_RELATIVE
        if archive.exists():
            raise ValueError('recovery archive already exists')
        before = shutil.disk_usage(vault).free
        with archive.open('xb') as out:
            out.write(prepared)
            out.flush()
            os.fsync(out.fileno())
        if archive.read_bytes() != prepared or storage.sha(validate(archive, EXPECTED, RELATIVE)) != handle.sha256():
            raise ValueError('recovery archive verification failed')
        receipt = {'state': 'prepared', 'original': RELATIVE, 'sha256': EXPECTED,
                   'archive': ARCHIVE_RELATIVE, 'archive_sha256': storage.sha(prepared),
                   'original_bytes': old.stat().st_size, 'archive_bytes': len(prepared)}
        with RECEIPT.open('x', encoding='utf8') as out:
            json.dump(receipt, out, indent=2)
            out.write('\n')
            out.flush()
            os.fsync(out.fileno())
        handle.mark_delete()
    if (vault / RELATIVE).exists():
        raise ValueError('old catalog remains')
    if restore(vault, vault / ARCHIVE_RELATIVE, RELATIVE, EXPECTED) != 'restorable':
        raise ValueError('catalog recovery is unavailable')
    receipt.update(state='removed_verified', free_delta_observed=shutil.disk_usage(vault).free - before)
    temp = RECEIPT.with_suffix('.partial')
    with temp.open('x', encoding='utf8') as out:
        json.dump(receipt, out, indent=2)
        out.write('\n')
        out.flush()
        os.fsync(out.fileno())
    os.replace(temp, RECEIPT)
    return receipt


def main():
    global RELATIVE, EXPECTED, WORK, ARCHIVE_RELATIVE, RECEIPT
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--catalog-sha', default=EXPECTED)
    mode = p.add_mutually_exclusive_group(required=True)
    mode.add_argument('--prepare', action='store_true')
    mode.add_argument('--dry-run', action='store_true')
    mode.add_argument('--retire', action='store_true')
    mode.add_argument('--check-restore', action='store_true')
    mode.add_argument('--restore', action='store_true')
    a = p.parse_args()
    if not storage.valid_hex(a.catalog_sha, 64):
        raise ValueError('catalog SHA must contain 64 hexadecimal characters')
    EXPECTED = a.catalog_sha.lower()
    RELATIVE = f'metadata/asset-source-support-revisions/{EXPECTED}/source-support.v1.json'
    WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion') / f'prior-source-catalog-{EXPECTED[:8]}.zip'
    ARCHIVE_RELATIVE = f'metadata/asset-source-support-transactions/compressed-source-catalog-{EXPECTED[:8]}.zip'
    RECEIPT = WORK.with_name(f'prior-source-catalog-{EXPECTED[:8]}-retirement.json')
    vault = VAULT.resolve(strict=True)
    if a.dry_run or a.retire:
        print(json.dumps(retire(vault, a.retire)))
        return
    if a.check_restore or a.restore:
        if a.restore:
            spec = importlib.util.spec_from_file_location('source_support_import', IMPORTER)
            importer = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(importer)
            with importer.shared_import_lock(vault), exclusive_storage_lock(vault):
                state = restore(vault, vault / ARCHIVE_RELATIVE, RELATIVE, EXPECTED, True)
        else:
            state = restore(vault, vault / ARCHIVE_RELATIVE, RELATIVE, EXPECTED)
        print(json.dumps({'state': state}))
        return
    pointer = json.loads((vault / 'metadata/asset-source-support-registry.v1.json').read_bytes())
    if pointer.get('path', '').casefold() == RELATIVE.casefold():
        raise ValueError('catalog is still active')
    manifest = create(storage.confined(vault, vault / RELATIVE), WORK, RELATIVE, EXPECTED)
    print(json.dumps({'state': 'prepared_only', 'original_bytes': manifest['bytes'],
                      'archive_bytes': WORK.stat().st_size, 'original_removed': False}))


if __name__ == '__main__':
    main()
