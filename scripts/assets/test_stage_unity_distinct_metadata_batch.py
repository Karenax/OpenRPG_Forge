import json,tempfile,unittest
from pathlib import Path,PurePosixPath
from unittest.mock import patch
import stage_unity_distinct_metadata_batch as stage

class DistinctStageTests(unittest.TestCase):
    def test_previously_registered_absent_file_is_skipped(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve();work=root/'work';vault=root/'vault';batch=root/'batches'
            for path in (work,vault,batch):path.mkdir()
            old=work/'old'/'already.png';other=work/'kept'/'already.png'
            audit={'state':'audited','rows':[{'state':'different_meta','path':str(old),'retained':str(other),'bytes':1}]}
            (batch/'identical-assets-different-meta-audit-20261115.json').write_text(json.dumps(audit),encoding='utf8')
            overlay=type('Overlay',(),{'rows':{'old/already.png':(PurePosixPath('old/already.png'),)}})()
            with patch.object(stage,'ROOT',work),patch.object(stage,'WORK',batch),patch.object(stage,'VAULT',vault),patch.object(stage,'load',return_value=(None,None,[overlay])):
                self.assertEqual(stage.prepare(batch/'out.json','.png',100),{'state':'no_candidates'})

if __name__=='__main__':unittest.main()
