"""Prepare and reconstruct a bounded batch of single-consumer aliases.

No Vault writes or deletions. Existing shared overlay references, payload
hashes and complete candidate exports are checked before creating a batch proof.
"""
import argparse
import collections
import contextlib
import hashlib
import json
from pathlib import Path
import subprocess
import sys

import vault_storage as storage
from exclusive_source_delete import ExclusiveSource
from materialize_candidate_overlay import export, cleanup_export
from unity_shared_overlay import file_pin


def prepare(vault, work, leads_path, names, tag, importer):
    vault, work = vault.resolve(strict=True), work.resolve(strict=True)
    if not names or len(names) > 6 or len(set(names)) != len(names) or not tag.isalnum():
        raise ValueError('invalid batch')
    pointer = vault/'metadata/unity-shared-overlay-registry.v1.json'
    registry_raw = pointer.read_bytes(); registry = json.loads(registry_raw)
    uses = collections.Counter(); docs = {}; records = {}
    for record in registry['overlays']:
        raw = storage.confined(vault,vault/record['manifest']).read_bytes()
        if storage.sha(raw) != record['sha256']:raise ValueError('overlay registry changed')
        doc = json.loads(raw); docs[record['source_root']] = doc; records[record['source_root']] = record
        for item in doc['files']:uses[item['vault_path'].casefold()] += 1
    leads_raw = leads_path.read_bytes(); leads = json.loads(leads_raw)['rows']
    results = []
    for name in names:
        if not name or '/' in name or '\\' in name or ':' in name:raise ValueError('invalid package name')
        package='candidates/hivemind/'+name; doc=docs[package]
        rows=[r for r in leads if r['old'].startswith(package+'/dependencies/') and r['retained'].startswith('candidates/hivemind/')
              and uses[r['old'].casefold()]==1 and (vault/r['old']).is_file()]
        if not rows:raise ValueError('no eligible sources in '+package)
        for row in rows:
            old=storage.confined(vault,vault/row['old']);keep=storage.confined(vault,vault/row['retained'])
            if file_pin(old)!=(row['sha256'],row['bytes']) or file_pin(keep)!=(row['sha256'],row['bytes']):
                raise ValueError('duplicate bytes differ')
            logical=row['old'][len(package)+1:]
            item=next(x for x in doc['files'] if x['logical'].casefold()==logical.casefold())
            if (item['vault_path'].casefold()!=row['old'].casefold() or
                    (item['sha256'],item['bytes'])!=(row['sha256'],row['bytes'])):raise ValueError('overlay differs')
            item['vault_path']=row['retained']
        doc['shared_files']+=len(rows)
        stem='crossname-'+tag+'-'+name
        manifest=work/(stem+'-overlay.json'); destination=work/(stem+'-export'); receipt=work/(stem+'-export-proof.json'); stage=work/(stem+'-import-stage')
        with manifest.open('x',encoding='utf8',newline='\n') as f:json.dump(doc,f,ensure_ascii=False,indent=2);f.write('\n')
        with contextlib.ExitStack() as stack:
            for row in rows:
                handle=stack.enter_context(ExclusiveSource(vault/row['old']))
                if handle.sha256()!=row['sha256']:raise ValueError('source changed')
            result=export(vault,manifest,destination,work);result['old_paths_locked']=len(rows)
            with receipt.open('x',encoding='utf8',newline='\n') as f:json.dump(result,f,indent=2);f.write('\n')
            mode='index' if name.startswith('military-') else 'promote'
            validation='validation.index.v1.json' if mode=='index' else 'validation.khronos.json'
            cmd=[sys.executable,'-X','utf8','-B',str(importer),'--vault',str(work),'prepare',
                 '--catalog',str(destination/('catalog.'+mode+'.v1.json')),
                 '--annotations',str(destination/('annotations.'+mode+'.v1.json')),
                 '--validation-report',str(destination/validation),'--output',str(stage)]
            proc=subprocess.run(cmd,capture_output=True,text=True,encoding='utf8')
            if proc.returncode:raise ValueError('import preparation failed: '+name+' '+proc.stderr[-1000:])
            prepared=json.loads(proc.stdout)
            cleanup=cleanup_export(manifest,receipt,destination,work)
            if {p.name for p in stage.iterdir()}!={'details.v1.json','profiles.v1.json','plan.json'}:
                raise ValueError('unexpected stage contents')
            for path in stage.iterdir():path.unlink()
            stage.rmdir()
        results.append({'package':package,'manifest':str(manifest),'rows':rows,'old_manifest':records[package],
                        'models':len(result['models']),'profiles':prepared['profiles'],
                        'full_import':prepared['full_import'],'export_cleaned':cleanup['files']})
        print(json.dumps({'prepared':name,'files':len(rows),'models':len(result['models'])}),flush=True)
    if pointer.read_bytes()!=registry_raw or leads_path.read_bytes()!=leads_raw:raise ValueError('inputs changed')
    return {'state':'prepared_and_reconstructed','packages':results,'overlay_registry_sha256':storage.sha(registry_raw),
            'leads_sha256':storage.sha(leads_raw),'limitations':'No publication, removal or visual qualification.'}


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--vault',type=Path,required=True);p.add_argument('--work',type=Path,required=True)
    p.add_argument('--leads',type=Path,required=True);p.add_argument('--importer',type=Path,required=True)
    p.add_argument('--importer-sha256',required=True);p.add_argument('--tag',required=True)
    p.add_argument('--package',action='append',required=True);p.add_argument('--output',type=Path,required=True)
    a=p.parse_args()
    if hashlib.sha256(a.importer.read_bytes()).hexdigest()!=a.importer_sha256:raise ValueError('importer changed')
    result=prepare(a.vault,a.work,a.leads,a.package,a.tag,a.importer)
    with a.output.open('x',encoding='utf8',newline='\n') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps({'packages':len(result['packages']),'files':sum(len(x['rows']) for x in result['packages'])}))
