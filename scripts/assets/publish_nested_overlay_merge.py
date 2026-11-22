"""Atomically replace nested source overlays with one equivalent parent overlay."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import uuid

import vault_storage as storage
from publish_source_support_relinks import importer_module
from publish_variant_transition import ensure_vault_directory, exclusive_storage_lock
from unity_shared_overlay import UnitySourceResolver, configured_resolver, inventory_tree


def run(vault, stage, plan_file, importer, apply, viking=False):
    vault = vault.resolve(strict=True)
    stage_raw, plan_raw = stage.read_bytes(), plan_file.read_bytes()
    doc, plan = json.loads(stage_raw), json.loads(plan_raw)
    root = doc['source_root']
    expected_root = ('candidates/hivemind/viking-hdrp-supplement44-assemblies-v1' if viking else
        'quarantine/hivemind-cyberpunk-city-urp-3f4d9d82fe1271c7-exact132-color-branch-blocked-v1/source/Assets/HIVEMIND/CyberpunkCity/URP/Art/Meshes')
    if (plan.get('state') != 'prepared_only' or doc.get('schema') != 'openrpg.unity-shared-overlay.v1' or root != expected_root):
        raise ValueError('invalid merge plan')
    selected = {r['old'].casefold():r for r in plan['rows']}
    expected_count = 43 if viking else 4
    if len(selected) != expected_count or any(not r['old'].startswith(root+'/') or not r['retained'].startswith('originals/unity-purchased/') for r in selected.values()):
        raise ValueError('invalid selected payloads')
    if viking and any(not r['old'].startswith(root+'/sources/') or not r['old'].endswith('.prefab') or
                      not r['retained'].startswith('originals/unity-purchased/hivemind/source-support-remaining-v1/files/') or
                      not r['retained'].endswith('.prefab') for r in selected.values()):
        raise ValueError('invalid Viking prefab mapping')
    if viking:
        proof = json.loads((stage.parent/'merged-export-proof.json').read_bytes())
        if (proof.get('state') != 'candidate_materialized' or proof.get('manifest_sha256') != storage.sha(stage_raw)
                or proof.get('old_paths_locked') != 43):
            raise ValueError('Viking merged export proof missing')
    registry = storage.confined(vault, vault/'metadata/unity-shared-overlay-registry.v1.json')
    with importer.shared_import_lock(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        before = registry.read_bytes()
        if storage.sha(before) != plan['registry_sha256']:
            raise ValueError('registry changed')
        registry_doc = json.loads(before)
        children = [x for x in registry_doc['overlays'] if x['source_root'].casefold().startswith((root+'/').casefold())]
        if children != plan['child_overlays'] or len(children) != (1 if viking else 6):
            raise ValueError('child overlays changed')
        expected = {}
        files, dirs = inventory_tree(storage.confined(vault,vault/root))
        for _,(relative,path) in files.items():
            f = stack.enter_context(storage.locked_source(storage.confined(vault,path),share_delete=False))
            expected[relative.casefold()] = {'sha256':hashlib.file_digest(f,'sha256').hexdigest(),
                'bytes':os.fstat(f.fileno()).st_size,'vault_path':path.relative_to(vault).as_posix()}
        for child in children:
            raw = storage.confined(vault,vault/child['manifest']).read_bytes()
            if storage.sha(raw) != child['sha256']:
                raise ValueError('child manifest changed')
            child_doc = json.loads(raw)
            prefix = PurePosixPath(child['source_root']).relative_to(root)
            dirs.extend((prefix/PurePosixPath(x)).as_posix() for x in child_doc['directories'])
            for x in child_doc['files']:
                rel = (prefix/PurePosixPath(x['logical'])).as_posix().casefold()
                prev = expected.get(rel)
                if prev and (prev['sha256'],prev['bytes']) != (x['sha256'],x['bytes']):
                    raise ValueError('existing logical content differs')
                expected[rel] = {'sha256':x['sha256'],'bytes':x['bytes'],'vault_path':x['vault_path']}
        rows = {x['logical'].casefold():x for x in doc['files']}
        if len(rows) != len(doc['files']) or set(rows) != set(expected):
            raise ValueError('logical coverage differs')
        if {x.casefold() for x in doc['directories']} != {x.casefold() for x in dirs}:
            raise ValueError('directory coverage differs')
        for key,item in rows.items():
            previous = expected[key]
            selected_row = selected.get((root+'/'+item['logical']).casefold())
            retained = selected_row['retained'] if selected_row else previous['vault_path']
            if (item['sha256'],item['bytes'],item['vault_path']) != (previous['sha256'],previous['bytes'],retained):
                raise ValueError('unexpected remapping')
            f = stack.enter_context(storage.locked_source(storage.confined(vault,vault/item['vault_path']),share_delete=False))
            if os.fstat(f.fileno()).st_size != item['bytes'] or hashlib.file_digest(f,'sha256').hexdigest() != item['sha256']:
                raise ValueError('payload changed')
        resolver = UnitySourceResolver(vault,stage,storage.sha(stage_raw))
        if len(resolver.entries) != len(rows) or registry.read_bytes() != before or stage.read_bytes() != stage_raw or plan_file.read_bytes() != plan_raw:
            raise ValueError('inputs changed')
        result = {'state':'dry_run_passed','child_overlays':len(children),'files':len(rows),'new_mappings':len(selected),'files_removed':0}
        if not apply:
            return result
        overlay_dir=ensure_vault_directory(vault,['metadata','unity-shared-overlays'])
        pin=storage.sha(stage_raw); dest=overlay_dir/(pin+'.json')
        if dest.exists() and dest.read_bytes()!=stage_raw:raise ValueError('manifest collision')
        if not dest.exists():
            with dest.open('xb') as f:f.write(stage_raw);f.flush();os.fsync(f.fileno())
        remaining=[x for x in registry_doc['overlays'] if x not in children]
        remaining.append({'source_root':root,'manifest':dest.relative_to(vault).as_posix(),'sha256':pin})
        after=importer.canonical_json(dict(registry_doc,overlays=remaining))
        txid=uuid.uuid4().hex; txdir=ensure_vault_directory(vault,['metadata','unity-shared-overlay-transactions'])
        importer.atomic_write(txdir/(txid+'.json'),importer.canonical_json({'state':'prepared','prior_registry':registry_doc,
            'prior_sha256':storage.sha(before),'new_registry_sha256':storage.sha(after),'files_removed':0}))
        if registry.read_bytes()!=before:raise ValueError('registry changed before publication')
        importer.atomic_write(registry,after)
        if registry.read_bytes()!=after:raise ValueError('registry readback failed')
        for child in children:
            reader=configured_resolver(vault,vault/child['source_root'])
            if reader is None or storage.sha(reader.manifest_raw)!=pin:raise ValueError('child lookup failed')
        return dict(result,state='published',transaction=txid,manifest_sha256=pin)


if __name__ == '__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault',type=Path,required=True)
    p.add_argument('--stage',type=Path,required=True)
    p.add_argument('--plan',type=Path,required=True)
    p.add_argument('--importer-sha256',required=True)
    p.add_argument('--viking',action='store_true')
    m=p.add_mutually_exclusive_group(required=True);m.add_argument('--dry-run',action='store_true');m.add_argument('--apply',action='store_true')
    a=p.parse_args();print(json.dumps(run(a.vault,a.stage,a.plan,importer_module(a.importer_sha256),a.apply,a.viking)))
