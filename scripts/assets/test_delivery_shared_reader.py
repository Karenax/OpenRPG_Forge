import contextlib
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from delivery_shared_reader import DeliverySharedReader


class FakeResolver:
    def __init__(self, root):
        self.vault = root
        self.entries = {'models/item.glb': (Path('payload'), '0' * 64, 4)}

    @contextlib.contextmanager
    def open_verified(self, rel):
        if rel != 'models/item.glb':
            raise ValueError('wrong logical entry')
        yield None


class DeliveryReaderTests(unittest.TestCase):
    def test_military_delivery_receipt_requires_pass_and_resolves_texture(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve();(root/'candidate').mkdir();(root/'shared').mkdir()
            payload=b'texture';pin=hashlib.sha256(payload).hexdigest();(root/'shared/texture.png').write_bytes(payload)
            receipt={'schema':'openrpg.native-f-delivery-verification.v2','passed':True,
                     'file_records':[{'path':'textures/old.png','sha256':pin,'bytes':len(payload)}]}
            def build():
                data=json.dumps(receipt).encode();(root/'candidate/native-delivery-verification.v2.json').write_bytes(data)
                overlay={'schema':'openrpg.unity-shared-overlay.v1','source_root':'candidate','files':[
                    {'logical':'native-delivery-verification.v2.json','vault_path':'candidate/native-delivery-verification.v2.json','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)},
                    {'logical':'textures/old.png','vault_path':'shared/texture.png','sha256':pin,'bytes':len(payload)}]}
                path=root/'overlay.json';path.write_text(json.dumps(overlay),encoding='utf8')
                return DeliverySharedReader(root,path,hashlib.sha256(path.read_bytes()).hexdigest())
            self.assertEqual(build().verify_entry('textures/old.png')['sha256'],pin)
            receipt['passed']=False
            with self.assertRaisesRegex(ValueError,'unsupported delivery manifest'):build()

    def test_cyber_copy_manifest_resolves_shared_texture(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve();(root/'candidate').mkdir();(root/'shared').mkdir()
            payload=b'texture';pin=hashlib.sha256(payload).hexdigest();(root/'shared/texture.png').write_bytes(payload)
            data=json.dumps({'schema':'openrpg.cyber-hdrp-basic-portable378-copy-manifest.v2',
                'files':[{'path':'textures/old.png','sha256':pin,'bytes':len(payload)}]}).encode()
            (root/'candidate/copy-manifest.v1.json').write_bytes(data)
            overlay={'schema':'openrpg.unity-shared-overlay.v1','source_root':'candidate','files':[
                {'logical':'copy-manifest.v1.json','vault_path':'candidate/copy-manifest.v1.json','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)},
                {'logical':'textures/old.png','vault_path':'shared/texture.png','sha256':pin,'bytes':len(payload)}]}
            path=root/'overlay.json';path.write_text(json.dumps(overlay),encoding='utf8')
            reader=DeliverySharedReader(root,path,hashlib.sha256(path.read_bytes()).hexdigest())
            self.assertEqual(reader.verify_entry('textures/old.png')['sha256'],pin)
            (root/'shared/texture.png').write_bytes(b'changed')
            with self.assertRaises(ValueError):reader.verify_entry('textures/old.png')

    def test_arena_manifest_reads_shared_texture_and_rejects_changed_payload(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve(); (root/'candidate').mkdir(); (root/'shared').mkdir()
            payload = b'texture'; pin = hashlib.sha256(payload).hexdigest()
            (root/'shared/texture.png').write_bytes(payload)
            data = json.dumps({'schema':'openrpg.arena-trim02a-pbr-package.v1',
                               'payload':[{'path':'textures/normal.png','sha256':pin,'bytes':len(payload)}]}).encode()
            (root/'candidate/manifest.v1.json').write_bytes(data)
            overlay = {'schema':'openrpg.unity-shared-overlay.v1','source_root':'candidate','files':[
                {'logical':'manifest.v1.json','vault_path':'candidate/manifest.v1.json','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)},
                {'logical':'textures/normal.png','vault_path':'shared/texture.png','sha256':pin,'bytes':len(payload)}]}
            path=root/'overlay.json';path.write_text(json.dumps(overlay),encoding='utf8')
            reader=DeliverySharedReader(root,path,hashlib.sha256(path.read_bytes()).hexdigest())
            self.assertEqual(reader.verify_entry('textures/normal.png')['sha256'],pin)
            (root/'shared/texture.png').write_bytes(b'changed')
            with self.assertRaises(ValueError):reader.verify_entry('textures/normal.png')

    def test_unknown_arena_manifest_schema_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp).resolve();(root/'candidate').mkdir()
            data=json.dumps({'schema':'unknown','payload':[]}).encode();(root/'candidate/manifest.v1.json').write_bytes(data)
            overlay={'schema':'openrpg.unity-shared-overlay.v1','source_root':'candidate','files':[
                {'logical':'manifest.v1.json','vault_path':'candidate/manifest.v1.json','sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)}]}
            path=root/'overlay.json';path.write_text(json.dumps(overlay),encoding='utf8')
            with self.assertRaisesRegex(ValueError,'unsupported delivery manifest'):
                DeliverySharedReader(root,path,hashlib.sha256(path.read_bytes()).hexdigest())

    def test_export_is_checked_and_never_overwrites(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'payload').write_bytes(b'data')
            reader = DeliverySharedReader.__new__(DeliverySharedReader)
            reader.resolver = FakeResolver(root)
            pin = hashlib.sha256(b'data').hexdigest()
            reader.entries = {'models/item.glb': ('models/item.glb', pin, 4)}
            destination = root / 'output.glb'
            with patch('delivery_shared_reader.storage.chunks', return_value=iter([b'data'])):
                self.assertEqual(reader.export_entry('models/item.glb', destination)['sha256'], pin)
            self.assertEqual(destination.read_bytes(), b'data')
            with self.assertRaises(ValueError):
                reader.export_entry('models/item.glb', destination)
            self.assertEqual(destination.read_bytes(), b'data')

    def test_corrupt_export_is_removed(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'payload').write_bytes(b'bad!')
            reader = DeliverySharedReader.__new__(DeliverySharedReader)
            reader.resolver = FakeResolver(root)
            reader.entries = {'models/item.glb': ('models/item.glb', hashlib.sha256(b'data').hexdigest(), 4)}
            destination = root / 'output.glb'
            with patch('delivery_shared_reader.storage.chunks', return_value=iter([b'bad!'])):
                with self.assertRaises(ValueError):
                    reader.export_entry('models/item.glb', destination)
            self.assertFalse(destination.exists())

    def test_missing_logical_path_is_rejected(self):
        reader = DeliverySharedReader.__new__(DeliverySharedReader)
        reader.resolver = FakeResolver(Path('.'))
        reader.entries = {}
        with self.assertRaises(ValueError):
            reader.verify_entry('missing.glb')
