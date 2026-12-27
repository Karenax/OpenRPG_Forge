"""Private evidence stage for coexistence, deliberately inapplicable to Vault.

This records only bounded pins and serialized ShaderGraph texture GUIDs. It does
not resolve Unity graphs, establish complete closure, entitlement, or qualify an
asset. No canonical catalog, profiles, importer plan, or apply entry point exists.
"""
from __future__ import annotations
import hashlib
import json
from pathlib import Path
import re
import uuid
import coexistence_preflight as check
import consolidated_owner_model_migration_publisher as publisher
import prepare_consolidated_owner_model_migration as migration

SCHEMA = 'openrpg.private-coexistence-evidence-stage.v1'
REPO = Path(__file__).resolve().parents[2]
BUILD = (REPO / '.build').resolve(strict=True)
TMP = (BUILD / 'tmp').resolve(strict=True)
GUID_RE = re.compile(r'\\"guid\\":\\"([a-f0-9]{32})\\"')
MATERIAL_SLOTS = ('_BaseMap', '_NormalMap', '_ORMH')


def encoded(data):
    return (json.dumps(data, sort_keys=True, ensure_ascii=False, allow_nan=False) + '\n').encode('utf-8')


def sha(data):
    return hashlib.sha256(data).hexdigest()


def evidence(plan, work_root):
    graph = plan['graph']
    if graph.get('guid') != plan['coexistence']['source']['shader_guid']:
        raise ValueError('graph GUID differs from source material binding')
    path = check.work_file(work_root, graph['path'])
    data = path.read_bytes()
    if sha(data) != check.pin(graph['sha256'], 'graph'):
        raise ValueError('graph bytes differ')
    references = sorted(set(GUID_RE.findall(data.decode('utf-8-sig'))))
    if not references:
        raise ValueError('no bounded serialized graph texture GUIDs detected')
    deps = plan.get('graph_defaults')
    if not isinstance(deps, dict) or set(deps) != set(references):
        raise ValueError('all detected graph texture GUIDs require explicit classification')
    rows = []
    for guid in references:
        item = deps[guid]
        if not isinstance(item, dict):
            raise ValueError('invalid graph default evidence')
        if item.get('state') == 'missing':
            if not isinstance(item.get('reason'), str) or not item['reason'].strip() or set(item) != {'state', 'reason'}:
                raise ValueError('missing reference requires a reason only')
            rows.append({'guid': guid, 'state': 'missing', 'reason': item['reason']})
        elif item.get('state') == 'present':
            if set(item) != {'state', 'path', 'sha256'}:
                raise ValueError('present reference requires path and hash')
            raw = check.work_file(work_root, item['path']).read_bytes()
            if sha(raw) != check.pin(item['sha256'], 'graph default'):
                raise ValueError('graph default bytes differ')
            rows.append({'guid': guid, 'state': 'present', 'sha256': sha(raw)})
        else:
            raise ValueError('graph default state must be present or missing')
    return {'graph_guid': graph['guid'], 'graph_sha256': sha(data), 'serialized_texture_references': rows}


def lock_run(vault, fn):
    token = 'private-coexistence-' + uuid.uuid4().hex
    locks = publisher._acquire_locks(vault, token)
    try:
        return fn()
    finally:
        publisher._release_locks(locks, token)


def material_evidence(plan, work_root):
    """Bind three material-assigned textures to pinned extraction records.

    This verifies the receipt and extraction files as given; it is not an
    independent archive extraction or a Unity/shader equivalence assertion.
    """
    binding = plan['material_textures']
    receipt_path = check.work_file(work_root, binding['extraction_receipt_path'])
    receipt_bytes = receipt_path.read_bytes()
    if sha(receipt_bytes) != check.pin(binding['extraction_receipt_sha256'], 'extraction receipt'):
        raise ValueError('extraction receipt differs')
    receipt = json.loads(receipt_bytes)
    source = plan['coexistence']['source']
    if (receipt.get('schema') != migration.SOURCE_EXTRACTION_SCHEMA
            or receipt.get('archive', {}).get('sha256') != source['archive_sha256']
            or receipt.get('archive', {}).get('expected_sha256') != source['archive_sha256']):
        raise ValueError('extraction receipt archive identity differs')
    material = check.work_file(work_root, source['material_path'])
    raw = material.read_bytes()
    if sha(raw) != source['material_sha256']:
        raise ValueError('material bytes differ')
    slots = binding.get('slots')
    if not isinstance(slots, dict) or set(slots) != set(MATERIAL_SLOTS):
        raise ValueError('three exact material slots required')

    def verified(guid, role):
        row = migration._source_extraction_row(receipt, guid)
        for key in ('asset', 'asset.meta', 'pathname'):
            check.work_file(work_root, row['files'][key]['path'])
        return migration._verify_extracted_dependency(work_root, receipt, guid, None, role)

    material_row = verified(source['material_guid'], 'HDRP material')
    if material_row['files']['asset']['sha256'] != source['material_sha256']:
        raise ValueError('extracted material differs from pinned source')
    text = raw.decode('utf-8-sig')
    shaders = re.findall(r'(?m)^\s*m_Shader:\s*\{[^}]*guid:\s*([0-9a-f]{32})', text)
    if shaders != [source['shader_guid']]:
        raise ValueError('material shader GUID differs')
    results = []
    for slot in MATERIAL_SLOTS:
        pattern = rf'(?m)^\s*-\s*{re.escape(slot)}:\s*\r?\n\s*m_Texture:\s*\{{[^}}]*guid:\s*([0-9a-f]{{32}})'
        matches = re.findall(pattern, text)
        item = slots[slot]
        if len(matches) != 1 or not isinstance(item, dict) or set(item) != {'guid', 'sha256'}:
            raise ValueError('material slot binding invalid: ' + slot)
        guid = check.guid(item['guid'], slot)
        if matches[0] != guid:
            raise ValueError('material slot GUID differs: ' + slot)
        row = verified(guid, slot)
        if row['files']['asset']['sha256'] != check.pin(item['sha256'], slot):
            raise ValueError('material texture differs: ' + slot)
        results.append({'slot': slot, 'guid': guid, 'sha256': item['sha256'],
                        'meta_sha256': row['files']['asset.meta']['sha256'],
                        'package_path': row['package_path']})
    return {'receipt_sha256': sha(receipt_bytes), 'material_guid': source['material_guid'],
            'material_sha256': sha(raw), 'textures': results,
            'scope': 'Receipt and extracted files checked; no independent archive or Unity equivalence assertion.'}


def snapshot(plan, vault, work_root, importer):
    result = {'coexistence': check.run(plan['coexistence'], vault, work_root, importer),
              'graph_evidence': evidence(plan, work_root)}
    if 'material_textures' in plan:
        result['material_evidence'] = material_evidence(plan, work_root)
    return result


def stage_root(vault):
    root = check.no_links(TMP)
    project_tmp = check.no_links(BUILD / 'tmp')
    if root != project_tmp and not root.is_relative_to(project_tmp):
        raise ValueError('stage root must be inside project .build/tmp')
    if root.is_relative_to(vault) or vault.is_relative_to(root):
        raise ValueError('stage root and vault must not overlap')
    return root


def prepare(plan, vault, importer, *, work_root=BUILD):
    if 'material_textures' not in plan:
        raise ValueError('material texture evidence is required for new stages')
    vault = check.no_links(Path(vault))
    work_root = check.no_links(Path(work_root))
    if work_root != BUILD and not work_root.is_relative_to(BUILD):
        raise ValueError('work root must be inside .build')
    if vault.is_relative_to(work_root) or work_root.is_relative_to(vault):
        raise ValueError('vault and work root must not overlap')
    stage_root(vault)  # Reject bad output paths before taking a Vault lock.
    # Freeze input against mutation by the caller while locks are held.
    plan = json.loads(encoded(plan))
    initial = snapshot(plan, vault, work_root, importer)
    def locked():
        observed = snapshot(plan, vault, work_root, importer)
        if observed != initial:
            raise ValueError('pins changed before lock')
        safe_tmp = stage_root(vault)
        stage = safe_tmp / ('coexistence-private-evidence-' + uuid.uuid4().hex)
        stage.mkdir(exist_ok=False)
        check.no_links(stage)
        try:
            return write_stage(stage, plan, vault, work_root, importer, observed)
        except Exception as error:
            raise RuntimeError('private stage incomplete; retained for inspection: ' + str(stage)) from error
    return lock_run(vault, locked)


def write_stage(stage, plan, vault, work_root, importer, observed):
    models = []
    for row in sorted(plan['coexistence']['lods'], key=lambda x: x['level']):
        data = check.work_file(work_root, row['candidate_path']).read_bytes()
        if sha(data) != row['candidate_sha256']:
            raise ValueError('candidate changed while staging')
        name = 'lod' + str(row['level']) + '.glb.private'
        check.no_links(stage)
        with (stage / name).open('xb') as f:
            f.write(data)
        models.append({'level': row['level'], 'name': name, 'sha256': sha(data)})
    if snapshot(plan, vault, work_root, importer) != observed:
        raise ValueError('pins changed while locked')
    manifest = {'schema': SCHEMA, 'applicable': False, 'qualified': False,
                'complete_source_closure_verified': False, 'graph_branches_qualified': False,
                'provenance_chain_verified': False, 'plan_sha256': sha(encoded(plan)),
                'observed': observed, 'models': models,
                'limits': ['Partial evidence only; not an import or publication plan.',
                           'ShaderGraph reference scan is bounded, not full graph resolution.',
                           'Missing and present are declarations, not archive or licence verdicts.',
                           'No Unity, Studio, runtime, semantic index or source-closure qualification.']}
    check.no_links(stage)
    with (stage / 'private-evidence.json').open('xb') as f:
        f.write(encoded(manifest))
    if json.loads((stage / 'private-evidence.json').read_text(encoding='utf-8')) != manifest:
        raise ValueError('stage manifest did not round-trip')
    for model in models:
        if sha(check.no_links(stage / model['name']).read_bytes()) != model['sha256']:
            raise ValueError('staged model differs on readback')
    return stage, manifest

def verify(plan, vault, importer, stage, *, work_root=BUILD):
    vault, work_root = check.no_links(Path(vault)), check.no_links(Path(work_root))
    if work_root != BUILD and not work_root.is_relative_to(BUILD):
        raise ValueError('work root must be inside .build')
    if vault.is_relative_to(work_root) or work_root.is_relative_to(vault):
        raise ValueError('vault and work root must not overlap')
    root = stage_root(vault)
    stage = check.no_links(Path(stage))
    if stage.parent != root or not re.fullmatch(r'coexistence-private-evidence-[0-9a-f]{32}', stage.name):
        raise ValueError('stage is outside private evidence root')
    plan = json.loads(encoded(plan))
    def locked():
        observed = snapshot(plan, vault, work_root, importer)
        models = [{'level': row['level'], 'name': 'lod' + str(row['level']) + '.glb.private',
                   'sha256': row['candidate_sha256']}
                  for row in sorted(plan['coexistence']['lods'], key=lambda x: x['level'])]
        expected = {'schema': SCHEMA, 'applicable': False, 'qualified': False,
                    'complete_source_closure_verified': False, 'graph_branches_qualified': False,
                    'provenance_chain_verified': False, 'plan_sha256': sha(encoded(plan)),
                    'observed': observed, 'models': models,
                    'limits': ['Partial evidence only; not an import or publication plan.',
                               'ShaderGraph reference scan is bounded, not full graph resolution.',
                               'Missing and present are declarations, not archive or licence verdicts.',
                               'No Unity, Studio, runtime, semantic index or source-closure qualification.']}
        allowed = {'private-evidence.json', *(m['name'] for m in models)}
        if {p.name for p in stage.iterdir()} != allowed:
            raise ValueError('stage file set changed')
        manifest = json.loads(check.no_links(stage / 'private-evidence.json').read_text(encoding='utf-8'))
        if manifest != expected:
            raise ValueError('stage manifest or pinned snapshot changed')
        for model in models:
            if sha(check.no_links(stage / model['name']).read_bytes()) != model['sha256']:
                raise ValueError('staged model changed')
        if snapshot(plan, vault, work_root, importer) != observed:
            raise ValueError('pins changed during verification')
        return manifest
    return lock_run(vault, locked)
