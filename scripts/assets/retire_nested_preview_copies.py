"""Retire published nested-preview copies after active-reference checks."""
import argparse
import contextlib
import copy
import hashlib
import json
import os
from pathlib import Path
import shutil

from audit_active_archive_references import catalog_references
from candidate_shared_reader import CandidateSharedReader
from exclusive_source_delete import ExclusiveSource
from publish_model_preview_relinks import load_importer
from publish_variant_transition import exclusive_storage_lock
from retire_relinked_source_copies import contains_reference
from unity_shared_overlay import assert_no_shared_payload_references, configured_resolver
import vault_storage as storage


def sanitize_preserved_delivery(item, catalog, vault, rows):
    """Exclude preserved logical paths only when a complete overlay resolves them.

    This changes the in-memory audit copy only; provenance in the catalog is
    untouched. Unknown fields and mismatched pins remain visible to the audit.
    """
    manifest = item.get('delivery_manifest_preserved')
    if not isinstance(manifest, dict) or not isinstance(manifest.get('files'), list):
        return
    mappings = {}
    for row in rows:
        old = vault / row['old']
        parts = Path(row['old']).parts
        if len(parts) < 5:
            continue
        root = vault.joinpath(*parts[:3])
        if not catalog.is_relative_to(root):
            continue
        if old.parent != root / 'images':
            continue
        logical = old.relative_to(root).as_posix()
        matches = [entry for entry in manifest['files'] if isinstance(entry, dict)
                   and (entry.get('path') == logical or entry.get('relative') == logical)
                   and entry.get('sha256') == row['sha256']
                   and entry.get('bytes') == row['bytes']]
        if len(matches) != 1:
            continue
        reader = CandidateSharedReader.from_package(vault, root)
        if reader.reader.entries.get(logical.casefold()) != (Path(row['retained']), row['sha256'], row['bytes']):
            raise ValueError('preserved delivery overlay differs')
        with reader.open(logical):
            pass
        mappings[logical] = (matches[0], row['retained'])
    if not mappings:
        return
    manifest['files'] = [entry for entry in manifest['files'] if entry not in (value[0] for value in mappings.values())]
    metadata = item.get('delivery_metadata_preserved')
    if isinstance(metadata, dict) and metadata.get('preview') in mappings:
        if item.get('preview') != metadata['preview'] or item.get('preview_vault') != mappings[metadata['preview']][1]:
            raise ValueError('preserved preview lacks shared redirect')
        metadata.pop('preview')


def active_audit(vault, registry_raw, support_raw, rows, old_catalogs):
    targets = {r['old'].casefold() for r in rows}
    pointer = json.loads(support_raw)
    support_path = storage.confined(vault, vault/pointer['path'])
    raw = support_path.read_bytes()
    if storage.sha(raw) != pointer['sha256']:
        raise ValueError('source catalog changed')
    if contains_reference(json.loads(raw), support_path, vault, targets):
        raise ValueError('source catalog references an old preview')
    catalogs = {}; cards = 0; shared_hashes = {}
    for entry in json.loads(registry_raw)['packs'].values():
        for name in ('details.v1.json', 'profiles.v1.json'):
            path = storage.confined(vault, vault/entry['path']/name)
            raw = path.read_bytes()
            if storage.sha(raw) != entry['files'][name]:
                raise ValueError('active snapshot changed')
            document = json.loads(raw)
            if contains_reference(document, path, vault, targets):
                raise ValueError('active metadata references an old preview')
            if name != 'details.v1.json':
                continue
            cards += len(document['assets'])
            for reference in set(catalog_references(document)):
                cat = storage.confined(vault, Path(reference))
                if str(cat).casefold() in {str(x).casefold() for x in old_catalogs}:
                    raise ValueError('old catalog remains active')
                if cat not in catalogs:
                    original = cat.read_bytes()
                    doc = json.loads(original)
                    sanitized = copy.deepcopy(doc)
                    for item in sanitized.get('assets', []):
                        sanitize_preserved_delivery(item, cat, vault, rows)
                        shared = item.get('preview_vault')
                        if shared is None:
                            continue
                        if not isinstance(shared, str) or not storage.valid_hex(item.get('preview_sha256'), 64):
                            raise ValueError('invalid shared preview')
                        path = storage.confined(vault, vault/shared)
                        if path not in shared_hashes:
                            with storage.locked_source(path, share_delete=False) as stream:
                                shared_hashes[path]=hashlib.file_digest(stream, 'sha256').hexdigest()
                        if shared_hashes[path] != item['preview_sha256']:
                            raise ValueError('shared preview changed')
                        item.pop('preview', None)
                    if contains_reference(sanitized, cat, vault, targets):
                        raise ValueError('active catalog references an old preview')
                    catalogs[cat] = storage.sha(original)
    for cat, pin in catalogs.items():
        if storage.sha(cat.read_bytes()) != pin:
            raise ValueError('active catalog changed')
    if storage.sha(support_path.read_bytes()) != pointer['sha256']:
        raise ValueError('source catalog changed')
    return cards, len(catalogs)


def normalized_preview_row(row):
    old=Path(row['old']);keep=Path(row['retained'])
    return (not old.is_absolute() and not keep.is_absolute() and '..' not in old.parts and '..' not in keep.parts
            and old.parts[:2]==('normalized','hivemind') and keep.parts[:2]==('normalized','hivemind')
            and len(old.parts)>=5 and 'previews' in old.parts[3:-1] and old.suffix.casefold()=='.png' and keep.suffix.casefold()=='.png')


def verify_candidate_preview_overlay(vault, row):
    """Verify a complete package overlay or an exact scoped image overlay."""
    parts = Path(row['old']).parts
    package = Path(*parts[:3]); logical = Path(*parts[3:]).as_posix()
    try:
        reader = CandidateSharedReader.from_package(vault, vault/package)
    except ValueError as error:
        if str(error) != 'complete candidate package overlay is not published':
            raise
        old = vault/row['old']
        resolver = configured_resolver(vault, old.parent)
        if resolver is None or resolver.source_root != old.parent:
            raise ValueError('scoped preview overlay is not published')
        entry = resolver.entries.get(old.name.casefold())
        if entry != (Path(row['retained']), row['sha256'], row['bytes']):
            raise ValueError('scoped preview overlay differs')
        if resolver.resolve(old.name) != storage.confined(vault, vault/row['retained']):
            raise ValueError('scoped preview resolution differs')
        return
    if reader.reader.entries.get(logical.casefold()) != (Path(row['retained']), row['sha256'], row['bytes']):
        raise ValueError('candidate overlay is not reconnected')
    with reader.open(logical):
        pass


def run(vault, stage, proof_path, binary, importer, importer_sha, journal, remove, normalized_catalog_previews=False):
    vault, stage = vault.resolve(strict=True), stage.resolve(strict=True)
    plan_raw = (stage/'plan.json').read_bytes(); plan = json.loads(plan_raw)
    proof_raw = proof_path.read_bytes(); proof = json.loads(proof_raw)
    if (plan.get('schema') not in ('openrpg.nested-preview-stage.v1', 'openrpg.nested-preview-batch-stage.v1') or proof.get('state') != 'passed' or
            proof.get('published') is not True or proof.get('stage_plan_sha256') != storage.sha(plan_raw) or
            proof.get('old_paths_locked') != len(plan['candidate_paths']) or
            proof.get('aliases') != len(plan['preview_ids']) or
            proof.get('native_test_sha256') != storage.sha(binary.read_bytes()) or
            proof.get('importer_sha256') != importer_sha or storage.sha(Path(importer.__file__).read_bytes()) != importer_sha):
        raise ValueError('published reader or importer proof differs')
    rows = plan['candidate_paths']; old = {r['old'].casefold() for r in rows}
    if not rows or len(old) != len(rows) or any(r['retained'].casefold() in old for r in rows):
        raise ValueError('invalid preview mappings')
    if normalized_catalog_previews and any(not normalized_preview_row(row) for row in rows):
        raise ValueError('normalized preview mapping outside permitted scope')
    if journal.exists():
        raise ValueError('journal already exists')
    with importer.locked(vault), exclusive_storage_lock(vault), contextlib.ExitStack() as stack:
        registry = storage.confined(vault, vault/'metadata/asset-import-registry.v1.json')
        support = storage.confined(vault, vault/'metadata/asset-source-support-registry.v1.json')
        rb, sb = registry.read_bytes(), support.read_bytes()
        if storage.sha(rb) != proof['registry_sha256'] or storage.sha(sb) != proof['source_registry_sha256']:
            raise ValueError('active registry changed')
        for pack, pins in plan['packs'].items():
            if json.loads(rb)['packs'][pack]['revision'] != pins['revision']:
                raise ValueError('nested transition not active')
        cards, catalogs = active_audit(vault, rb, sb, rows, [Path(x['old']) for x in plan['catalogs']])
        assert_no_shared_payload_references(vault, (r['old'] for r in rows))
        handles = []
        for row in rows:
            old_path = storage.confined(vault, vault/row['old'])
            keep_path = storage.confined(vault, vault/row['retained'])
            if storage.windows_readonly(old_path.stat()):
                raise ValueError('read-only preview requires inspection')
            original = stack.enter_context(ExclusiveSource(old_path))
            retained = stack.enter_context(storage.locked_source(keep_path, share_delete=False))
            if original.sha256() != row['sha256'] or hashlib.file_digest(retained, 'sha256').hexdigest() != row['sha256']:
                raise ValueError('preview content changed')
            if not normalized_catalog_previews:
                verify_candidate_preview_overlay(vault, row)
            handles.append(original)
        if registry.read_bytes()!=rb or support.read_bytes()!=sb or (stage/'plan.json').read_bytes()!=plan_raw or proof_path.read_bytes()!=proof_raw:
            raise ValueError('inputs changed before retirement')
        if not remove:
            return {'state':'dry_run_passed', 'paths':len(rows), 'active_models':cards, 'active_catalogs':catalogs, 'removed':0}
        home = storage.confined(vault, vault/'metadata/asset-source-support-transactions')
        recovery = {'schema':'openrpg.model-preview-recovery.v1', 'source_plan_sha256':storage.sha(plan_raw),
                    'paths':[{'old':r['old'], 'retained':r['retained'], 'sha256':r['sha256']} for r in rows]}
        recovery_raw = (json.dumps(recovery, ensure_ascii=False, sort_keys=True, indent=2)+'\n').encode('utf8')
        recovery_path = home/('model-preview-recovery-'+storage.sha(recovery_raw)+'.json')
        if recovery_path.exists():
            if recovery_path.read_bytes()!=recovery_raw: raise ValueError('recovery differs')
        else:
            with recovery_path.open('xb') as f: f.write(recovery_raw); f.flush(); os.fsync(f.fileno())
        before = shutil.disk_usage(vault).free
        with journal.open('x', encoding='utf8') as log:
            for row, handle in zip(rows, handles):
                log.write(json.dumps({'state':'verified', 'old':row['old']})+'\n'); log.flush(); os.fsync(log.fileno())
                handle.mark_delete()
                log.write(json.dumps({'state':'marked_delete', 'old':row['old']})+'\n'); log.flush(); os.fsync(log.fileno())
    if any((vault/r['old']).exists() for r in rows):
        raise ValueError('preview remains after retirement')
    return {'state':'removed_pending_verification', 'removed':len(rows), 'recovery':str(recovery_path),
            'free_delta_observed':shutil.disk_usage(vault).free-before}


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','proof','binary','journal','output'):
        p.add_argument('--'+name, type=Path, required=True)
    p.add_argument('--importer-sha256', required=True); p.add_argument('--remove', action='store_true')
    p.add_argument('--normalized-catalog-previews',action='store_true')
    a = p.parse_args()
    if a.output.exists(): p.error('output exists')
    result = run(a.vault, a.stage, a.proof, a.binary, load_importer(a.importer_sha256), a.importer_sha256, a.journal, a.remove, a.normalized_catalog_previews)
    with a.output.open('x', encoding='utf8') as f: json.dump(result,f,indent=2); f.write('\n')
    print(json.dumps(result))
