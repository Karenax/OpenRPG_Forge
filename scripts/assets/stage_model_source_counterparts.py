"""Prepare source-card consolidation into converted owners; never publish.

The complete original source card remains embedded for provenance and old-ID
lookup. Identity matching alone does not assert equal Unity shader behavior.
"""
import argparse
import copy
import hashlib
import json
import re
from pathlib import Path

import vault_storage as storage
from compare_unity_local_ids import local_id_mapping

IMPORT_EVIDENCE_ROOT = Path('F:/OpenRPG_ImportWork/hivemind-run')
WORK_ROOT = Path('E:/OpenRPG_Forge/.build/asset-conversion')


def counterpart_identity(value):
    return re.sub(r"\.variant-[0-9a-fA-F]+\.", ".", value, count=1)


def pipeline_key(path):
    if not isinstance(path, str):
        return None
    path = path.replace('\\', '/').casefold()
    start = 0 if path.startswith('assets/') else path.find('/assets/') + 1
    if start <= 0 and not path.startswith('assets/'):
        return None
    parts = path[start:].split('/')
    if any(p in ('', '.', '..') for p in parts):
        return None
    pipelines = [i for i, p in enumerate(parts) if p in ('urp', 'hdrp', 'hdrp(default)', 'hdrp (default)')]
    if len(pipelines) != 1:
        return None
    parts[pipelines[0]] = '<pipeline>'
    return '/'.join(parts)


def verify_different_fbx_geometry(proof, hdrp_fbx, urp_fbx, owner, original):
    """Validate pinned Blender and Unity observations, retaining both sources.

    This establishes a counterpart, not identical normals or rendered materials.
    """
    work = WORK_ROOT.resolve(strict=True)
    def pinned_json(name, sha_name):
        path = Path(proof[name]).resolve(strict=True)
        if not path.is_relative_to(work):
            raise ValueError('geometry proof outside work root')
        raw = path.read_bytes()
        if storage.sha(raw) != proof[sha_name]:
            raise ValueError('geometry proof changed')
        return json.loads(raw)
    geometry = pinned_json('geometry_proof', 'geometry_proof_sha256')
    u1 = pinned_json('unity_hdrp', 'unity_hdrp_sha256')
    u2 = pinned_json('unity_urp', 'unity_urp_sha256')
    files = geometry.get('files', [])
    meshes = geometry.get('meshes', [])
    if len(files) != 2 or len(meshes) != 2 or len(meshes[1]) != 1:
        raise ValueError('invalid geometry proof')
    if (Path(files[0]['path']).resolve(strict=True) != hdrp_fbx
            or Path(files[1]['path']).resolve(strict=True) != urp_fbx
            or files[0]['sha256'] != proof['hdrp_fbx_sha256']
            or files[1]['sha256'] != proof['fbx_sha256']):
        raise ValueError('geometry proof refers to other FBX files')
    lod0 = [m for m in meshes[0] if m['name'] == u1['meshName']]
    if len(lod0) != 1:
        raise ValueError('Unity mesh absent from HDRP FBX proof')
    a, b = lod0[0], meshes[1][0]
    for key in ('vertices', 'polygons', 'triangles', 'vertices_sha256', 'topology_sha256', 'uv_sha256'):
        if a[key] != b[key]: raise ValueError('imported geometry differs: ' + key)
    if (u1['prefabGuid'] != owner['id'].rsplit('-', 1)[-1]
            or u2['prefabGuid'] != original['id'].rsplit('-', 1)[-1]
            or u1['meshName'] != a['name'] or u2['meshName'] != b['name']
            or u1['triangleIndexCount'] != u2['triangleIndexCount']
            or u1['meshBoundsCenter'] != u2['meshBoundsCenter']
            or u1['meshBoundsSize'] != u2['meshBoundsSize']
            or u1['prefabLocalScale'] != u2['prefabLocalScale']):
        raise ValueError('Unity prefab observations differ')


def pipeline_counterpart(vault, original, owner, row):
    """Recheck explicit physical evidence before a different-GUID regrouping."""
    proof = row.get('pipeline_proof')
    if not isinstance(proof, dict):
        return False
    owner_pack = owner['id'].split('.prefab-', 1)[0].split('.variant-', 1)[0]
    if original.get('pack_id', '').split('.variant-', 1)[0] != owner_pack:
        return False
    prefab = owner.get('source_prefab'); fbx = owner.get('source_fbx')
    components = original.get('source_components')
    if (not pipeline_key(prefab) or pipeline_key(prefab) != pipeline_key(original.get('source_file'))
            or not isinstance(components, list) or len(components) != 1
            or not pipeline_key(fbx) or pipeline_key(fbx) != pipeline_key(components[0].get('mesh_source'))):
        return False
    pin = components[0].get('mesh_source_sha256')
    if not storage.valid_hex(pin, 64) or proof.get('fbx_sha256') != pin:
        return False
    root = IMPORT_EVIDENCE_ROOT.resolve(strict=True)
    def checked_import_path(field, unity_path):
        path = Path(proof[field]).resolve(strict=True)
        if not path.is_relative_to(root) or not path.as_posix().casefold().endswith('/source/' + unity_path.replace('\\', '/').casefold()):
            raise ValueError('import evidence path differs')
        return path
    def digest(path):
        with path.open('rb') as stream:
            return hashlib.file_digest(stream, 'sha256').hexdigest()
    hdrp_fbx = checked_import_path('hdrp_fbx', fbx)
    urp_fbx = checked_import_path('urp_fbx', components[0]['mesh_source'])
    hdrp_pin = proof.get('hdrp_fbx_sha256', pin)
    if not storage.valid_hex(hdrp_pin, 64) or digest(hdrp_fbx) != hdrp_pin or digest(urp_fbx) != pin:
        raise ValueError('FBX bytes differ')
    different_fbx = hdrp_pin != pin
    if different_fbx:
        verify_different_fbx_geometry(proof, hdrp_fbx, urp_fbx, owner, original)
    source = storage.confined(vault, vault / original['source_file'])
    meta = storage.confined(vault, vault / original['source_meta_file'])
    if digest(source) != original['source_sha256'] or digest(meta) != original['source_meta_sha256']:
        raise ValueError('source prefab or metadata changed')
    hdrp_prefab = checked_import_path('hdrp_prefab', prefab)
    if digest(hdrp_prefab) != proof.get('hdrp_prefab_sha256'):
        raise ValueError('HDRP prefab changed')
    a, b = hdrp_prefab.read_text(encoding='utf8'), source.read_text(encoding='utf8')
    if a.count('  m_RenderingLayerMask: 257') != 1 or b.count('  m_RenderingLayerMask: 1') != 1:
        raise ValueError('render layer proof changed')
    a = a.replace('  m_RenderingLayerMask: 257', '  m_RenderingLayerMask: 1')
    if different_fbx:
        mesh_line = re.compile(r'(?m)^(\s*m_Mesh: \{fileID: )(-?\d+)(, guid: [0-9a-f]{32}, type: 3\})$')
        old, new = list(mesh_line.finditer(a)), list(mesh_line.finditer(b))
        if len(old) != 1 or len(new) != 1 or old[0].group(3) != new[0].group(3):
            raise ValueError('Unity mesh reference differs unexpectedly')
        a = a[:old[0].start(2)] + new[0].group(2) + a[old[0].end(2):]
    if local_id_mapping(a, b) is None:
        raise ValueError('prefabs differ beyond local IDs and render layer')
    model = storage.confined(vault, Path(owner['model_path']))
    h = hashlib.sha256()
    for chunk in storage.chunks(vault, model): h.update(chunk)
    if h.hexdigest() != owner['model_sha256']:
        raise ValueError('model changed')
    return True


def prepare(vault, mapping, selected):
    vault = vault.resolve(strict=True)
    model_pointer = vault / 'metadata/asset-import-registry.v1.json'
    source_pointer = vault / 'metadata/asset-source-support-registry.v1.json'
    model_raw, source_raw = model_pointer.read_bytes(), source_pointer.read_bytes()
    if (storage.sha(model_raw) != mapping['model_registry_sha256']
            or storage.sha(source_raw) != mapping['source_registry_sha256']):
        raise ValueError('registries changed; regenerate mapping')
    registry, pointer = json.loads(model_raw), json.loads(source_raw)
    catalog_raw = storage.confined(vault, vault / pointer['path']).read_bytes()
    if storage.sha(catalog_raw) != pointer['sha256']:
        raise ValueError('source catalog hash changed')
    catalog = json.loads(catalog_raw)
    source_cards = {card['id']: card for card in catalog['assets']}
    if len(source_cards) != len(catalog['assets']):
        raise ValueError('duplicate source identity')
    candidates = {row['source_id']: row for row in mapping['rows']}
    if len(candidates) != len(mapping['rows']) or not selected or not selected <= candidates.keys():
        raise ValueError('invalid source selection')
    target_ids = set()
    for ident in selected:
        row = candidates[ident]
        if len(row['model_ids']) != 1 or ident not in source_cards:
            raise ValueError('ambiguous or missing counterpart')
        target_ids.add(row['model_ids'][0])
    docs, owners = {}, {}
    for pack, entry in registry['packs'].items():
        if not re.fullmatch(r'[a-z0-9][a-z0-9._-]{0,199}', pack) or '..' in pack:
            raise ValueError('invalid pack identity')
        path = storage.confined(vault, vault / entry['path'] / 'details.v1.json')
        raw = path.read_bytes()
        if storage.sha(raw) != entry['files']['details.v1.json']:
            raise ValueError('model metadata hash changed')
        details = json.loads(raw)
        found = [card for card in details['assets'] if card['id'] in target_ids]
        if found:
            docs[pack] = details
            for card in found:
                if card['id'] in owners:
                    raise ValueError('model identity duplicated')
                owners[card['id']] = card
    if set(owners) != target_ids:
        raise ValueError('model owner missing')
    for ident in sorted(selected):
        original = source_cards[ident]
        owner = owners[candidates[ident]['model_ids'][0]]
        if ident == owner['id']:
            # A source card that still owns the model identity cannot become a
            # `consolidated_sources` alias: the Studio snapshot rejects an alias
            # reusing an active identity. Use promote_source_duplicates.py, which
            # preserves the card as source_support_provenance and removes it.
            raise ValueError('Exact same identity requires source provenance promotion: ' + ident)
        owner_ids = [owner['id']] + [alias['retired_id'] for alias in owner.get('consolidated_variants', [])]
        same_identity = any(counterpart_identity(i) == counterpart_identity(ident) for i in owner_ids)
        pipeline = not same_identity and pipeline_counterpart(vault, original, owner, candidates[ident])
        if (not (same_identity or pipeline)
                or original.get('availability') != 'source_support'
                or original.get('license') != owner.get('license')
                or original.get('consolidated_sources')):
            raise ValueError('counterpart identity, license or source aliases differ')
        aliases = owner.setdefault('consolidated_sources', [])
        if not isinstance(aliases, list) or any(a.get('retired_id') == ident for a in aliases):
            raise ValueError('source identity already attached')
        variation = ({'kind': 'converted_pipeline_counterpart', 'fbx_sha256': candidates[ident]['pipeline_proof']['fbx_sha256']}
                     if pipeline else {'kind': 'converted_counterpart'})
        aliases.append({'retired_id': ident, 'original_detail': copy.deepcopy(original),
                        'source_variation': variation,
                        'preserve_distinct_preview': True})
    staged_catalog = copy.deepcopy(catalog)
    staged_catalog['assets'] = [c for c in staged_catalog['assets'] if c['id'] not in selected]
    if model_pointer.read_bytes() != model_raw or source_pointer.read_bytes() != source_raw:
        raise ValueError('registries changed during preparation')
    return docs, staged_catalog


def encoded(value):
    return (json.dumps(value, ensure_ascii=False, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf8')


def checked_encoded(value):
    data = encoded(value)
    if len(data) > 64 * 1024 * 1024:
        raise ValueError('catalog exceeds Studio per-file JSON limit')
    return data


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault', type=Path, required=True)
    p.add_argument('--mapping', type=Path, required=True)
    p.add_argument('--ids', type=Path, required=True, help='JSON array of explicitly selected source IDs')
    p.add_argument('--output', type=Path, required=True)
    args = p.parse_args()
    allowed = Path(r'E:\OpenRPG_Forge\.build\asset-conversion').resolve(strict=True)
    if not args.output.parent.resolve(strict=True).is_relative_to(allowed) or args.output.exists():
        raise ValueError('stage must be new and inside the conversion workspace')
    ids_raw, mapping_raw = args.ids.read_bytes(), args.mapping.read_bytes()
    ids = json.loads(ids_raw)
    if not isinstance(ids, list) or not all(isinstance(x, str) for x in ids) or len(set(ids)) != len(ids):
        raise ValueError('source IDs must be a unique string array')
    mapping = json.loads(mapping_raw)
    docs, catalog = prepare(args.vault, mapping, set(ids))
    args.output.mkdir()
    files = {}
    for pack, details in docs.items():
        path = args.output / (pack + '.details.json')
        data = checked_encoded(details)
        path.write_bytes(data)
        files[pack] = {'path': path.name, 'sha256': storage.sha(data)}
    catalog_bytes = checked_encoded(catalog)
    (args.output / 'source-support.json').write_bytes(catalog_bytes)
    manifest = {'state': 'prepared_only', 'model_registry_sha256': mapping['model_registry_sha256'],
                'source_registry_sha256': mapping['source_registry_sha256'],
                'mapping_sha256': storage.sha(mapping_raw), 'ids_sha256': storage.sha(ids_raw),
                'source_count': len(ids), 'model_packs': files,
                'source_catalog_sha256': storage.sha(catalog_bytes)}
    (args.output / 'stage.json').write_bytes(encoded(manifest))
    print(json.dumps({'state': manifest['state'], 'sources': len(ids), 'packs': len(docs)}))


if __name__ == '__main__':
    main()
