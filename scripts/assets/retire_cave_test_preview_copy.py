"""Retire one stale test-preview copy after checking its exact retained image."""
import contextlib
import hashlib
import json
import os
import shutil
from pathlib import Path

import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_source_support_relinks import importer_module
from publish_variant_transition import exclusive_storage_lock
from retire_relinked_source_copies import active_references
from unity_shared_overlay import assert_no_shared_payload_references

OLD = 'cache/skill-tests/cave-wall-authored-frame-prepare-v2/candidate-pack/previews/wall-a-flat-lod1-authored-side-preview.png'
KEEP = ('normalized/hivemind/modular-cave-urp-source-face-authored-frame-repair-v1/previews/'
        'hivemind.modular-cave.variant-8318712bf58dfcd5.prefab-sm-wall-a-flat-abc00000000012066928654541153161-lod1.png')
SHA = '051439ebce7d9840454f501c97e1760ce5f4b3d5e6b54c50bf40c127696403c9'
IMPORTER_SHA = '8575b323c3213729e3c24f909ec1c19a42389b6d3bcae073e991b2421422d9cd'
VAULT = Path(r'F:\OpenRPG_AssetVault')
JOURNAL = Path(r'E:\OpenRPG_Forge\.build\asset-conversion\cave-test-preview-retirement-20261115.json')


def main():
    vault = VAULT.resolve(strict=True)
    if str(vault).casefold() != str(VAULT).casefold() or JOURNAL.exists():
        raise ValueError('unexpected vault or existing receipt')
    importer = importer_module(IMPORTER_SHA)
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        source, model = active_references(vault, {OLD.casefold()})
        assert_no_shared_payload_references(vault, [OLD])
        old = storage.confined(vault, vault / OLD)
        keep = storage.confined(vault, vault / KEEP)
        a = stack.enter_context(ExclusiveSource(old))
        b = stack.enter_context(storage.locked_source(keep, share_delete=False))
        if a.sha256() != SHA or hashlib.file_digest(b, 'sha256').hexdigest() != SHA:
            raise ValueError('preview content differs')
        if ((vault / 'metadata/asset-import-registry.v1.json').read_bytes() != model
                or (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != source):
            raise ValueError('registry changed')
        before = shutil.disk_usage(vault).free
        receipt = {'state': 'prepared', 'old': OLD, 'retained': KEEP, 'sha256': SHA,
                   'logical_bytes': old.stat().st_size, 'source_registry_sha256': storage.sha(source),
                   'model_registry_sha256': storage.sha(model)}
        with JOURNAL.open('x', encoding='utf8') as f:
            json.dump(receipt, f, indent=2)
            f.write('\n')
            f.flush()
            os.fsync(f.fileno())
        a.mark_delete()
    if (vault / OLD).exists():
        raise ValueError('old preview still present')
    with storage.confined(vault, vault / KEEP).open('rb') as f:
        if hashlib.file_digest(f, 'sha256').hexdigest() != SHA:
            raise ValueError('retained preview changed')
    receipt.update(state='removed_verified', free_delta_observed=shutil.disk_usage(vault).free - before)
    temp = JOURNAL.with_suffix('.partial')
    with temp.open('x', encoding='utf8') as f:
        json.dump(receipt, f, indent=2)
        f.write('\n')
        f.flush()
        os.fsync(f.fileno())
    os.replace(temp, JOURNAL)
    print(json.dumps(receipt))


if __name__ == '__main__':
    main()
