"""Verify nested aliases and canonical archive redirects with old images locked."""
import argparse
import contextlib
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
from unittest.mock import patch

from exclusive_source_delete import ExclusiveSource
from publish_model_preview_relinks import load_importer
from verify_nested_preview_stage import verify as verify_stage
import vault_storage as storage


def verify(vault, stage, binary, studio, importer, published=False):
    vault, stage, binary, studio = (p.resolve(strict=True) for p in (vault, stage, binary, studio))
    if not published:
        verify_stage(vault, stage)
    raw = (stage/'plan.json').read_bytes(); plan = json.loads(raw)
    registry = vault/'metadata/asset-import-registry.v1.json'
    support = vault/'metadata/asset-source-support-registry.v1.json'
    before, support_before = registry.read_bytes(), support.read_bytes()
    current = json.loads(before)
    if storage.sha(support_before) != plan['source_registry_sha256']:
        raise ValueError('source registry changed')
    staged = copy.deepcopy(current)
    for pack, pins in plan['packs'].items():
        entry = staged['packs'][pack]
        if published and entry['revision'] != pins['revision']:
            raise ValueError('nested transition not active')
        if not published:
            entry.update(path='metadata/asset-import-revisions/'+pack+'/'+pins['revision'],
                         revision=pins['revision'], files={n:pins[n] for n in ('details.v1.json','profiles.v1.json')})
    origins = []
    targets = {x['new'].casefold() for x in plan['catalogs']}
    def collect(value):
        if isinstance(value, dict):
            if value.get('id') in plan['changed_ids'] and str(value.get('source_catalog','')).casefold() in targets:
                origins.append((value['source_catalog_archive_origin']['path'], value['source_catalog']))
            for child in value.values(): collect(child)
        elif isinstance(value, list):
            for child in value: collect(child)
    for pack in plan['packs']:
        collect(json.loads((stage/pack/'details.v1.json').read_bytes()))
    if len(origins) != len(plan['changed_ids']):
        raise ValueError('unexpected archive origins')
    redirects = {}
    for original, target in origins:
        key = original.casefold()
        if key in redirects and redirects[key][1].casefold() != target.casefold():
            raise ValueError('ambiguous archive redirect')
        redirects[key] = (original, target)
    binary_sha, studio_sha = storage.sha(binary.read_bytes()), storage.sha(studio.read_bytes())
    env = os.environ.copy(); env['OPENRPG_ASSET_VAULT'] = str(vault); env['OPENRPG_MODEL_PREVIEW_STAGE'] = str(stage)
    if published: env['OPENRPG_NESTED_PREVIEW_PUBLISHED'] = '1'
    else: env.pop('OPENRPG_NESTED_PREVIEW_PUBLISHED', None)
    with contextlib.ExitStack() as stack:
        for row in plan['candidate_paths']:
            stack.enter_context(ExclusiveSource(storage.confined(vault, vault/row['old'])))
        with patch.object(importer, 'registry', return_value=staged):
            for original, target in redirects.values():
                redirected = importer.redirected_archive_catalog(vault, Path(original), storage.sha(before))
                if str(redirected).casefold() != target.casefold():
                    raise ValueError('canonical importer redirect differs')
        run = subprocess.run([str(binary), '--ignored', '--exact',
                              'asset_library_native::tests::staged_nested_preview_redirects_preserve_aliases', '--nocapture'],
                             env=env, capture_output=True, text=True, encoding='utf8', errors='replace')
        output = run.stdout + run.stderr
        if run.returncode or '1 passed' not in output or f"Verified {len(plan['preview_ids'])} staged nested preview aliases" not in output:
            raise ValueError('native alias check failed: '+output[-4000:])
    if (registry.read_bytes()!=before or support.read_bytes()!=support_before or (stage/'plan.json').read_bytes()!=raw or
            storage.sha(binary.read_bytes())!=binary_sha or storage.sha(studio.read_bytes())!=studio_sha):
        raise ValueError('verification inputs changed')
    return {'state':'passed', 'published':published, 'old_paths_locked':len(plan['candidate_paths']),
            'aliases':len(plan['preview_ids']), 'stage_plan_sha256':storage.sha(raw),
            'registry_sha256':storage.sha(before), 'source_registry_sha256':storage.sha(support_before),
            'native_test_sha256':binary_sha, 'studio_binary_sha256':studio_sha,
            'importer_sha256':storage.sha(Path(importer.__file__).read_bytes()), 'output':output}


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','binary','studio','output'):
        p.add_argument('--'+name, type=Path, required=True)
    p.add_argument('--importer-sha256', required=True)
    p.add_argument('--published', action='store_true')
    a = p.parse_args()
    result = verify(a.vault, a.stage, a.binary, a.studio, load_importer(a.importer_sha256), a.published)
    with a.output.open('x', encoding='utf8') as f:
        json.dump(result, f, indent=2); f.write('\n')
    print(json.dumps({k:v for k,v in result.items() if k!='output'}))
