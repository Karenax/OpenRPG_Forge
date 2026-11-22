import json,tempfile,unittest
from pathlib import Path
from unittest.mock import patch
import cleanup_unity_reconstruction as cleanup

class CleanupTests(unittest.TestCase):
    def test_partial_reconstruction_allows_only_manifest_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp).resolve();target=root/'partial';target.mkdir();(target/'expected').write_bytes(b'x');(target/'extra').write_bytes(b'y')
            manifest=root/'manifest.json';manifest.write_text(json.dumps({'schema':'openrpg.unity-work-archive-paths.v1','rows':[{'old':'expected'},{'old':'not-yet-written'}]}),encoding='utf8')
            with patch.object(cleanup,'WORK',root):
                with self.assertRaisesRegex(ValueError,'contents differ'):cleanup.cleanup_partial(target,manifest)
                (target/'extra').unlink();self.assertEqual(cleanup.cleanup_partial(target,manifest)['files'],1)

    def test_refuses_unlisted_files_then_removes_only_verified_tree(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp).resolve();target=root/'reconstructed';target.mkdir();(target/'expected').write_bytes(b'x');(target/'extra').write_bytes(b'y')
            proof=root/'proof.json';proof.write_text(json.dumps({'state':'passed','files':1,'outputs':[{'output':str(target/'expected')}]}),encoding='utf8')
            with patch.object(cleanup,'WORK',root):
                with self.assertRaisesRegex(ValueError,'contents differ'):cleanup.cleanup(target,proof)
                self.assertTrue((target/'extra').exists());(target/'extra').unlink()
                self.assertEqual(cleanup.cleanup(target,proof)['files'],1);self.assertFalse(target.exists())

if __name__=='__main__':unittest.main()
