"""Synthetic-only coexistence staging experiment; never an asset import stage.

This module cannot publish. It is intentionally confined to a freshly-created
fixture tree under .build/tmp and requires the caller's fixture importer.
Dependency closure, Unity parity and canonical publication are not implemented.
"""
from __future__ import annotations
import hashlib
import json
from pathlib import Path
import re
import uuid
import coexistence_preflight as check
import consolidated_owner_model_migration_publisher as publisher

SCHEMA = 'openrpg.synthetic-coexistence-stage.v1'
TMP = (Path(__file__).resolve().parents[2] / '.build' / 'tmp').resolve(strict=True)


def encoded(data):
    return (json.dumps(data, sort_keys=True, ensure_ascii=False, allow_nan=False) + '\n').encode('utf-8')


def digest(data):
    return hashlib.sha256(data).hexdigest()


def fixture_paths(root):
    root = check.no_links(Path(root))
    if root == TMP or not root.is_relative_to(TMP) or not root.name.startswith('coexistence-fixture-'):
        raise ValueError('synthetic fixture root required under project .build/tmp')
    vault, work = check.no_links(root / 'vault'), check.no_links(root / 'work')
    if not (root / '.synthetic-only').is_file() or (root / '.synthetic-only').read_bytes() != b'SYNTHETIC ONLY\n':
        raise ValueError('synthetic fixture marker missing')
    return root, vault, work


def under_locks(vault, fn):
    token = 'synthetic-coexistence-' + uuid.uuid4().hex
    locks = publisher._acquire_locks(vault, token)
    try:
        return fn()
    finally:
        publisher._release_locks(locks, token)


def prepare(root, plan, importer):
    root, vault, work = fixture_paths(root)
    before = check.run(plan, vault, work, importer)
    def locked():
        current = check.run(plan, vault, work, importer)
        if current != before:
            raise ValueError('snapshot changed before lock')
        stage = root / ('stage-' + uuid.uuid4().hex)
        stage.mkdir(exist_ok=False)
        outputs = []
        for row in sorted(plan['lods'], key=lambda x: x['level']):
            data = check.work_file(work, row['candidate_path']).read_bytes()
            if digest(data) != row['candidate_sha256']:
                raise ValueError('candidate changed during copy')
            name = 'lod' + str(row['level']) + '.fixture'
            with (stage / name).open('xb') as f:
                f.write(data)
            outputs.append({'level': row['level'], 'name': name, 'sha256': digest(data)})
        if check.run(plan, vault, work, importer) != current:
            raise ValueError('snapshot changed while locked')
        manifest = {'schema': SCHEMA, 'applicable': False, 'qualified': False,
                    'dependency_closure_validated': False, 'plan_sha256': digest(encoded(plan)),
                    'preflight': current, 'outputs': outputs,
                    'limitations': ['Synthetic data only.', 'No Unity or Studio qualification.',
                                    'No complete dependency closure or canonical publication.']}
        with (stage / 'synthetic-manifest.json').open('xb') as f:
            f.write(encoded(manifest))
        return stage
    return under_locks(vault, locked)


def verify(root, stage, plan, importer):
    root, vault, work = fixture_paths(root)
    stage = check.no_links(Path(stage))
    if stage.parent != root or not re.fullmatch(r'stage-[a-f0-9]{32}', stage.name):
        raise ValueError('stage is not in this synthetic fixture')
    def locked():
        snapshot = check.run(plan, vault, work, importer)
        manifest_path = check.no_links(stage / 'synthetic-manifest.json')
        manifest = json.loads(manifest_path.read_text(encoding='utf-8'))
        if (manifest.get('schema') != SCHEMA or manifest.get('applicable') is not False
                or manifest.get('qualified') is not False or manifest.get('dependency_closure_validated') is not False
                or manifest.get('plan_sha256') != digest(encoded(plan)) or manifest.get('preflight') != snapshot
                or manifest.get('limitations') != ['Synthetic data only.', 'No Unity or Studio qualification.',
                                                   'No complete dependency closure or canonical publication.']):
            raise ValueError('synthetic stage manifest changed or is incompatible')
        expected = [{'level': row['level'], 'name': 'lod' + str(row['level']) + '.fixture',
                     'sha256': row['candidate_sha256']} for row in sorted(plan['lods'], key=lambda x: x['level'])]
        if manifest.get('outputs') != expected or {p.name for p in stage.iterdir()} != {'synthetic-manifest.json', *(x['name'] for x in expected)}:
            raise ValueError('synthetic stage output set differs')
        for row in expected:
            path = check.no_links(stage / row['name'])
            if digest(path.read_bytes()) != row['sha256']:
                raise ValueError('synthetic stage content changed')
        if check.run(plan, vault, work, importer) != snapshot:
            raise ValueError('snapshot changed while verifying')
        return manifest
    return under_locks(vault, locked)