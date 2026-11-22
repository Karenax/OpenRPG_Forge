import contextlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import vault_storage as storage
from retire_published_stage_duplicates import run


class Handle:
    def __init__(self,path):self.path=path
    def __enter__(self):return self
    def __exit__(self,*_):pass
    def sha256(self):return storage.sha(self.path.read_bytes())


class Importer:
    def shared_import_lock(self,_):return contextlib.nullcontext()


class PublishedStageTests(unittest.TestCase):
    @patch('retire_published_stage_duplicates.exclusive_storage_lock',return_value=contextlib.nullcontext())
    @patch('retire_published_stage_duplicates.assert_no_shared_payload_references')
    @patch('retire_published_stage_duplicates.active_references',return_value=(b'{}',b'{}'))
    @patch('retire_published_stage_duplicates.ExclusiveSource',side_effect=Handle)
    def test_viking_pair_reconstructible_and_stale_plan(self,*_):
        with tempfile.TemporaryDirectory() as t:
            root=Path(t).resolve();v=root/'vault';old=v/'metadata/staging/viking-colour-correction-20261108/derived/stage'
            kept=v/'metadata/asset-import-revisions/hivemind.modular-viking-village/revision'
            old.mkdir(parents=True);kept.mkdir(parents=True)
            (v/'metadata/asset-import-registry.v1.json').write_bytes(b'{}')
            (v/'metadata/asset-source-support-registry.v1.json').write_bytes(b'{}')
            rows=[];pins={}
            for name in ('details.v1.json','profiles.v1.json'):
                data=name.encode();(old/name).write_bytes(data);(kept/name).write_bytes(data);pin=storage.sha(data);pins[name]=pin
                rows.append({'old':(old/name).relative_to(v).as_posix(),'retained':(kept/name).relative_to(v).as_posix(),'sha256':pin,'bytes':len(data)})
            (old/'plan.json').write_text(json.dumps({'expected_registry_sha256':'stale','files':pins}))
            inventory=root/'inventory.json';inventory.write_text(json.dumps({'state':'candidate_only','rows':rows}))
            with patch('retire_published_stage_duplicates.storage.locked_source',side_effect=lambda p,**_:p.open('rb')):
                self.assertEqual(run(v,inventory,root/'journal',Importer(),False)['files'],2)
                (kept/'profiles.v1.json').write_bytes(b'changed')
                with self.assertRaisesRegex(ValueError,'payload changed'):
                    run(v,inventory,root/'journal',Importer(),False)


if __name__=='__main__':unittest.main()
