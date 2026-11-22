"""Retire a bounded, SHA-pinned batch of historical Unity texture copies.

Registry publication precedes deletion so an interruption leaves a durable
recovery mapping. Unity and other direct-path consumers must restore the tree
before use; active catalogs, processes and retained shared sources are checked.
"""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

sys.path.insert(0, r'E:\CodexData\skills\openrpg-import-assets\scripts')
import asset_import
import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from publish_variant_transition import exclusive_storage_lock
from retire_relinked_source_copies import active_references
from unity_work_shared_paths import WorkSourceOverlay
from unity_work_shared_registry import REGISTRY, assert_not_retained, load

ROOT = Path(r'F:\OpenRPG_ImportWork\hivemind-run')
VAULT = Path(r'F:\OpenRPG_AssetVault')
WORK = Path(r'E:\OpenRPG_Forge\.build\asset-conversion')
PROOF = WORK / 'unity-work-texture-restore-probe-result-20261115.json'
FBX_PROOF = WORK / 'unity-work-fbx-restore-probe-result-20261115.json'


def check_processes():
    cmd = ("Get-CimInstance Win32_Process | Where-Object { $_.Name -match "
           "'python|Unity|blender|7z|tar' } | Select-Object ProcessId,Name,CommandLine | ConvertTo-Json -Compress")
    result = subprocess.run(['powershell', '-NoProfile', '-Command', cmd], capture_output=True,
                            text=True, encoding='utf8', errors='replace', check=True, timeout=30)
    items = json.loads(result.stdout) if result.stdout.strip() else []
    if isinstance(items, dict):
        items = [items]
    for item in items:
        if item.get('ProcessId') == os.getpid():
            continue
        command = (item.get('CommandLine') or '').replace('\\', '/').casefold()
        if 'hivemind-run/' in command or (item.get('Name') or '').casefold() == 'unity.exe':
            raise ValueError('historical source or Unity process active')


def validate_scope(overlay, document):
    assets = document.get('assets')
    extension = document.get('extension', '.png')
    preserve_meta = document.get('preserve_metadata') is True
    if extension not in ('.png', '.fbx', '.exr', '.tga', '.hdr', '.prefab', '.mat', '.asset', '.terrainlayer', '.shadersubgraph', '.shadergraph', '.controller', '.anim', '.cs', '.lighting', '.vfx'):
        raise ValueError('invalid asset extension')
    if not isinstance(assets, list) or not 1 <= len(assets) <= 200 or len(overlay.rows) != len(assets) * (1 if preserve_meta else 2):
        raise ValueError('invalid batch size')
    seen = set()
    protected = {}
    for asset in assets:
        if not isinstance(asset, dict) or not re.fullmatch(r'[0-9a-f]{32}', asset.get('guid', '')):
            raise ValueError('invalid Unity GUID')
        old, kept = Path(asset['old']), Path(asset['retained'])
        if not old.is_absolute() or not kept.is_absolute() or not old.is_relative_to(overlay.root) or not kept.is_relative_to(overlay.root):
            raise ValueError('asset outside work tree')
        old_rel, kept_rel = old.relative_to(overlay.root).as_posix(), kept.relative_to(overlay.root).as_posix()
        if not old_rel.casefold().endswith(extension) or not kept_rel.casefold().endswith(extension):
            raise ValueError('asset extension differs')
        if '/hdrp' not in old_rel.casefold() or '/urp/' not in kept_rel.casefold():
            raise ValueError('invalid pipeline scope')
        for suffix in (('',) if preserve_meta else ('', '.meta')):
            row = overlay.rows.get((old_rel + suffix).casefold())
            if row is None or row[1].as_posix().casefold() != (kept_rel + suffix).casefold():
                raise ValueError('asset and metadata mapping differ')
            seen.add((old_rel + suffix).casefold())
        if preserve_meta:
            if not re.fullmatch(r'[0-9a-f]{32}',asset.get('retained_guid','')):
                raise ValueError('invalid retained Unity GUID')
            for rel,pin in ((old_rel+'.meta',asset.get('old_meta_sha256')),(kept_rel+'.meta',asset.get('retained_meta_sha256'))):
                if not storage.valid_hex(pin,64) or rel.casefold() in protected:
                    raise ValueError('invalid protected metadata pin')
                protected[rel.casefold()] = pin
    if seen != set(overlay.rows):
        raise ValueError('unaccounted work overlay mappings')
    if preserve_meta and protected != {key:entry[1] for key,entry in overlay.protected_metadata.items()}:
        raise ValueError('protected metadata scope differs')
    if not preserve_meta and overlay.protected_metadata:
        raise ValueError('unexpected protected metadata')


def run(manifest_path, pin, journal, apply):
    if os.name == 'nt':
        import ctypes
        runtime = ctypes.CDLL('ucrtbase')
        if runtime._getmaxstdio() < 2048 and runtime._setmaxstdio(2048) < 2048:
            raise ValueError('unable to increase the open file limit')
    root, vault = ROOT.resolve(strict=True), VAULT.resolve(strict=True)
    manifest_path = Path(manifest_path).resolve(strict=True)
    if manifest_path.parent != WORK.resolve(strict=True):
        raise ValueError('manifest must be in the work directory')
    overlay = WorkSourceOverlay(root, manifest_path, pin)
    document = json.loads(overlay.raw)
    validate_scope(overlay, document)
    proof_path = FBX_PROOF if document.get('extension', '.png') == '.fbx' else PROOF
    proof = json.loads(proof_path.read_bytes())
    if proof.get('state') != 'passed_temporary_project_removed' or proof.get('assets') != 2 or proof.get('failures') != 0:
        raise ValueError('Unity texture restoration proof missing')
    journal = Path(journal)
    if journal.parent.resolve(strict=True) != WORK.resolve(strict=True) or journal.exists():
        raise ValueError('invalid or existing journal')
    check_processes()
    candidates = [root.joinpath(*row[0].parts) for row in overlay.rows.values()]
    normalized = {str(p).replace('\\', '/').casefold() for p in candidates}
    with asset_import.locked(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        registry_path, registry_raw, _ = load(vault, root)
        assert_not_retained(vault, root, candidates)
        provenance = {}
        for asset in document['assets']:
            if 'provenance_copy' not in asset:
                continue
            old=Path(asset['old']);key=str(old).replace('\\','/').casefold()
            logical=old.relative_to(root).as_posix().casefold();row=overlay.rows[logical]
            copy=storage.confined(vault,Path(asset['provenance_copy']))
            stream=stack.enter_context(storage.locked_source(copy,share_delete=False))
            if hashlib.file_digest(stream,'sha256').hexdigest()!=row[2]:raise ValueError('provenance copy differs')
            provenance[key]={'path':str(copy).replace('\\','/').casefold(),'sha256':row[2]}
        source_raw, model_raw = active_references(vault, normalized, provenance)
        check_processes()
        handles, retained = [], {}
        for old, kept, pin_file, size in overlay.rows.values():
            old_path = storage.confined(root, root.joinpath(*old.parts))
            kept_path = storage.confined(root, root.joinpath(*kept.parts))
            handle = stack.enter_context(ExclusiveSource(old_path))
            handles.append((old, handle))
            if kept_path not in retained:
                stream = stack.enter_context(storage.locked_source(kept_path, share_delete=False))
                retained[kept_path] = (os.fstat(stream.fileno()).st_size, hashlib.file_digest(stream, 'sha256').hexdigest())
            if old_path.stat().st_size != size or handle.sha256() != pin_file or retained[kept_path] != (size, pin_file):
                raise ValueError('texture or metadata changed: ' + str(old))
            if len(handles) % 50 == 0:
                print(f'Verified {len(handles)}/{len(overlay.rows)} files', flush=True)
        for asset in document['assets']:
            if document.get('preserve_metadata') is True:
                for side,pin_key,guid_key in (('old','old_meta_sha256','guid'),('retained','retained_meta_sha256','retained_guid')):
                    meta_path=storage.confined(root,Path(asset[side]+'.meta'))
                    stream=stack.enter_context(storage.locked_source(meta_path,share_delete=False))
                    meta=stream.read(1024*1024+1)
                    if len(meta)>1024*1024 or hashlib.sha256(meta).hexdigest()!=asset[pin_key] or not re.search(rb'(?m)^guid: '+asset[guid_key].encode()+rb'\s*$',meta):
                        raise ValueError('protected Unity metadata changed')
            else:
                old_rel = Path(asset['old']).relative_to(root).as_posix().casefold() + '.meta'
                handle = next(h for old, h in handles if old.as_posix().casefold() == old_rel)
                handle.stream.seek(0)
                meta = handle.stream.read(1024 * 1024 + 1)
                if len(meta) > 1024 * 1024 or not re.search(rb'(?m)^guid: ' + asset['guid'].encode() + rb'\s*$', meta):
                    raise ValueError('Unity metadata GUID differs')
        if (manifest_path.read_bytes() != overlay.raw or registry_path.read_bytes() != registry_raw
                or (vault / 'metadata/asset-import-registry.v1.json').read_bytes() != model_raw
                or (vault / 'metadata/asset-source-support-registry.v1.json').read_bytes() != source_raw):
            raise ValueError('input changed before retirement')
        result = {'state': 'verified_only', 'assets': len(document['assets']), 'files': len(handles),
                  'logical_bytes': sum(r[3] for r in overlay.rows.values()), 'manifest_sha256': pin}
        if not apply:
            return result
        rel = 'metadata/asset-source-support-transactions/unity-work-shared-' + pin + '.json'
        receipt = vault / rel
        if receipt.exists():
            if receipt.read_bytes() != overlay.raw:
                raise ValueError('recovery manifest conflict')
        else:
            with receipt.open('xb') as stream:
                stream.write(overlay.raw)
                stream.flush()
                os.fsync(stream.fileno())
        registry = json.loads(registry_raw)
        if any(e['manifest'].casefold() == rel.casefold() for e in registry['manifests']):
            raise ValueError('manifest already registered')
        registry['manifests'].append({'manifest': rel, 'sha256': pin})
        # A published mapping can safely refer to files not yet removed.
        asset_import.atomic(registry_path, registry)
        _, _, updated = load(vault, root)
        if not any(o.manifest == receipt for o in updated):
            raise ValueError('new recovery manifest not registered')
        before = shutil.disk_usage(root).free
        with journal.open('x', encoding='utf8') as output:
            for old, handle in handles:
                output.write(json.dumps({'state': 'verified', 'old': old.as_posix()}) + '\n')
                output.flush()
                os.fsync(output.fileno())
                handle.mark_delete()
                output.write(json.dumps({'state': 'marked_delete', 'old': old.as_posix()}) + '\n')
                output.flush()
                os.fsync(output.fileno())
    for old, _, _, _ in overlay.rows.values():
        if root.joinpath(*old.parts).exists():
            raise ValueError('retired source still exists')
        overlay.verify(old.as_posix())
    return dict(result, state='removed_verified', manifest=str(receipt),
                free_delta_observed=shutil.disk_usage(root).free - before)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest', type=Path, required=True)
    parser.add_argument('--manifest-sha256', required=True)
    parser.add_argument('--journal', type=Path, required=True)
    parser.add_argument('--apply', action='store_true')
    args = parser.parse_args()
    print(json.dumps(run(args.manifest, args.manifest_sha256, args.journal, args.apply)))
