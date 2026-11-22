"""Verify retired nested previews and published alias and importer access."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

from candidate_shared_reader import CandidateSharedReader
from retire_nested_preview_copies import normalized_preview_row
from publish_model_preview_relinks import load_importer
import vault_storage as storage


def verify(vault, stage, binary, importer, proof_path, normalized_catalog_previews=False):
    vault, stage, binary = (x.resolve(strict=True) for x in (vault, stage, binary))
    raw = (stage/'plan.json').read_bytes(); plan = json.loads(raw)
    proof = json.loads(proof_path.read_bytes())
    registry = vault/'metadata/asset-import-registry.v1.json'; registry_raw = registry.read_bytes()
    if (proof.get('state') != 'passed' or proof.get('published') is not True or
            proof.get('stage_plan_sha256') != storage.sha(raw) or proof.get('registry_sha256') != storage.sha(registry_raw) or
            proof.get('native_test_sha256') != storage.sha(binary.read_bytes())):
        raise ValueError('published proof differs')
    readers = {}
    for row in plan['candidate_paths']:
        if (vault/row['old']).exists(): raise ValueError('old path remains')
        if normalized_catalog_previews:
            if not normalized_preview_row(row):raise ValueError('normalized preview mapping outside permitted scope')
            with storage.locked_source(storage.confined(vault,vault/row['retained']),share_delete=False) as stream:
                if hashlib.file_digest(stream,'sha256').hexdigest()!=row['sha256']:raise ValueError('shared SHA differs')
            continue
        parts = row['old'].split('/'); package = '/'.join(parts[:3])
        if package not in readers: readers[package] = CandidateSharedReader.from_package(vault, vault/package)
        with readers[package].open('/'.join(parts[3:])) as stream:
            if hashlib.file_digest(stream, 'sha256').hexdigest() != row['sha256']:
                raise ValueError('shared SHA differs')
    targets = {x['new'].casefold() for x in plan['catalogs']}; redirects = {}; found = []
    def walk(value):
        if isinstance(value, dict):
            if value.get('id') in plan['changed_ids'] and str(value.get('source_catalog','')).casefold() in targets:
                original = value['source_catalog_archive_origin']['path']; target = value['source_catalog']
                if original.casefold() in redirects and redirects[original.casefold()][1].casefold() != target.casefold():
                    raise ValueError('ambiguous importer redirect')
                redirects[original.casefold()] = (original, target); found.append(value['id'])
            for child in value.values(): walk(child)
        elif isinstance(value, list):
            for child in value: walk(child)
    for pack in plan['packs']: walk(json.loads((stage/pack/'details.v1.json').read_bytes()))
    if set(found) != set(plan['changed_ids']) or len(found) != len(plan['changed_ids']):
        raise ValueError('nested alias coverage differs')
    for original, target in redirects.values():
        actual = importer.redirected_archive_catalog(vault, Path(original), storage.sha(registry_raw))
        if str(actual).casefold() != target.casefold(): raise ValueError('importer redirect differs')
    env = os.environ.copy(); env.update(OPENRPG_ASSET_VAULT=str(vault),
        OPENRPG_MODEL_PREVIEW_STAGE=str(stage), OPENRPG_NESTED_PREVIEW_PUBLISHED='1')
    run = subprocess.run([str(binary),'--ignored','--exact',
        'asset_library_native::tests::staged_nested_preview_redirects_preserve_aliases','--nocapture'],
        env=env,capture_output=True,text=True,encoding='utf8',errors='replace')
    output = run.stdout+run.stderr
    if run.returncode or '1 passed' not in output or f"Verified {len(plan['preview_ids'])} staged nested preview aliases" not in output:
        raise ValueError('native alias test failed: '+output[-4000:])
    if registry.read_bytes() != registry_raw or (stage/'plan.json').read_bytes()!=raw:
        raise ValueError('inputs changed')
    return {'state':'passed','removed_paths_absent':len(plan['candidate_paths']),
            'shared_files_verified':len(plan['candidate_paths']),'aliases_verified':len(plan['preview_ids']),
            'importer_redirects_verified':len(redirects),'registry_sha256':storage.sha(registry_raw)}


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('vault','stage','binary','proof','output'): p.add_argument('--'+name,type=Path,required=True)
    p.add_argument('--importer-sha256',required=True);p.add_argument('--normalized-catalog-previews',action='store_true'); a = p.parse_args()
    result = verify(a.vault,a.stage,a.binary,load_importer(a.importer_sha256),a.proof,a.normalized_catalog_previews)
    with a.output.open('x',encoding='utf8') as f: json.dump(result,f,indent=2); f.write('\n')
    print(json.dumps(result))
