import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from collision_catalog_reader import read_collision


class CollisionCatalogReaderTests(unittest.TestCase):
    def test_missing_collision_can_use_verified_shared_entry(self):
        with tempfile.TemporaryDirectory() as work:
            vault = Path(work).resolve()
            directory = vault / 'collisions'
            directory.mkdir()
            data = b'glTF\x02\x00\x00\x00test'
            catalog = vault / 'catalog.json'
            raw = json.dumps({'assets': [{'id': 'a', 'collision': 'collisions/a.glb',
                     'collision_sha256': hashlib.sha256(data).hexdigest()}]}).encode()
            catalog.write_bytes(raw)
            class Resolver:
                def open_verified(self, name):
                    self.name = name
                    return io.BytesIO(data)
            resolver = Resolver()
            with patch('collision_catalog_reader.configured_resolver', return_value=resolver):
                self.assertEqual(read_collision(vault, catalog, 'a', hashlib.sha256(raw).hexdigest()), data)
                self.assertEqual(resolver.name, 'a.glb')
            with patch('collision_catalog_reader.configured_resolver', return_value=None):
                with self.assertRaises(FileNotFoundError):
                    read_collision(vault, catalog, 'a', hashlib.sha256(raw).hexdigest())

    def test_sibling_collision_and_invalid_references(self):
        with tempfile.TemporaryDirectory() as work:
            vault=Path(work).resolve(); catalog_dir=vault/'variant'; collision_dir=vault/'base'
            catalog_dir.mkdir();collision_dir.mkdir();data=b'glTF\x02\x00\x00\x00test'
            (collision_dir/'a.glb').write_bytes(data)
            catalog=catalog_dir/'catalog.json'
            item={'id':'a','collision':'../base/a.glb','collision_sha256':hashlib.sha256(data).hexdigest()}
            def write():
                raw=json.dumps({'assets':[item]}).encode();catalog.write_bytes(raw);return hashlib.sha256(raw).hexdigest()
            pin=write();self.assertEqual(read_collision(vault,catalog,'a',pin),data)
            with self.assertRaises(ValueError):read_collision(vault,catalog,'a','0'*64)
            item['collision']='../../outside.glb';pin=write()
            with self.assertRaises(ValueError):read_collision(vault,catalog,'a',pin)
            item['collision']='../base/a.glb';item['collision_sha256']='0'*64;pin=write()
            with self.assertRaises(ValueError):read_collision(vault,catalog,'a',pin)


if __name__=='__main__':unittest.main()
