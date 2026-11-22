import hashlib
import json
import tempfile
import unittest
from pathlib import Path

import stage_unity_work_texture_batch as stage


class StageTests(unittest.TestCase):
    def test_prepares_pairs_and_refuses_changed_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            work, source = root / 'work', root / 'source'
            work.mkdir()
            (source / 'HDRP').mkdir(parents=True)
            (source / 'URP').mkdir()
            guid = 'a' * 32
            texture, meta = b'png bytes', ('guid: ' + guid + '\n').encode()
            for folder in ('HDRP', 'URP'):
                (source / folder / 'a.png').write_bytes(texture)
                (source / folder / 'a.png.meta').write_bytes(meta)
            row = {'suffix': '.png', 'normalized_path': 'assets/<pipeline>/a.png',
                   'hdrp': {'path': str(source / 'HDRP/a.png'), 'index': 'demo', 'guid': guid,
                            'bytes': len(texture), 'sha256': hashlib.sha256(texture).hexdigest()},
                   'urp': {'path': str(source / 'URP/a.png')},
                   'meta_bytes': len(meta), 'meta_sha256': hashlib.sha256(meta).hexdigest()}
            leads = work / 'leads.json'
            leads.write_text(json.dumps({'state': 'historical_index_leads', 'rows': [row]}))
            old_work, old_root, old_leads = stage.WORK, stage.ROOT, stage.LEADS
            try:
                stage.WORK, stage.ROOT, stage.LEADS = work, source, leads
                result = stage.stage(work / 'plan.json', 100)
                self.assertEqual((result['assets'], result['files']), (1, 2))
                exclusions = work / 'exclusions.json'
                exclusions.write_text(json.dumps({'state': 'classified', 'blocked_paths': [str(source / 'HDRP/a.png')]}))
                excluded = stage.stage(work / 'excluded.json', 100, '.png', exclusions)
                self.assertEqual(excluded['state'], 'no_candidates')
                self.assertFalse((work / 'excluded.json').exists())
                (source / 'URP/a.png').write_bytes(b'changed')
                with self.assertRaisesRegex(ValueError, 'changed'):
                    stage.stage(work / 'bad.json', 100)
                self.assertFalse((work / 'bad.json').exists())
            finally:
                stage.WORK, stage.ROOT, stage.LEADS = old_work, old_root, old_leads


if __name__ == '__main__':
    unittest.main()
