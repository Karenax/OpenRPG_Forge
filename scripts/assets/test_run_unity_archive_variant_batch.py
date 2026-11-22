import json,tempfile,unittest
from pathlib import Path
from unittest.mock import patch
import run_unity_archive_variant_batch as runner

class ArchiveRunnerTests(unittest.TestCase):
    def test_resume_refuses_another_pack_before_reconstruction(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp).resolve();(root/'run-archive.json').write_text(json.dumps({'schema':'openrpg.unity-work-archive-paths.v1','rows':[{'old':'other/source/a','bytes':1}]}),encoding='utf8');(root/'run-retained.json').write_text('{}')
            with patch.object(runner,'WORK',root),patch.object(runner,'ROOT',root),patch.object(runner,'VAULT',root),patch.object(runner.reconstruction,'reconstruct') as reconstruct:
                with self.assertRaisesRegex(ValueError,'resume scope differs'):runner.run('pack','run',True)
                reconstruct.assert_not_called()

    def test_no_publication_or_deletion_when_reconstruction_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp).resolve()
            with patch.object(runner,'WORK',root),patch.object(runner,'ROOT',root),patch.object(runner,'VAULT',root),\
                 patch.object(runner.stage,'stage',return_value={'state':'prepared_only','files':1}),\
                 patch.object(runner.reconstruction,'reconstruct',side_effect=ValueError('archive mismatch')),\
                 patch.object(runner.publish,'publish') as publish,patch.object(runner.retire,'run') as retire:
                with self.assertRaisesRegex(ValueError,'archive mismatch'):runner.run('pack','run-test')
                publish.assert_not_called();retire.assert_not_called()

if __name__=='__main__':unittest.main()
