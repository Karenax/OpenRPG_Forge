from __future__ import annotations

import hashlib
import importlib.util
import io
import json
from contextlib import redirect_stdout
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch
import zlib

from PIL import Image, ImageCms

HERE = Path(__file__).resolve().parent
PROJECT_ROOT = next(p for p in Path(__file__).resolve().parents
                    if (p / '.build').is_dir() and (p / 'scripts').is_dir())
TEST_TMP = PROJECT_ROOT / '.build' / 'tmp' / 'synthetic-packer-khr-tests'
TEST_TMP.mkdir(parents=True, exist_ok=True)
ASSET_ID = 'synthetic_khr_probe'
GLTF_REL = Path(f'originals/polyhaven/{ASSET_ID}/gltf-1k/{ASSET_ID}_1k.gltf')
META_REL = Path(f'metadata/polyhaven/{ASSET_ID}.json')


PACKER_PATH = (HERE / 'pack_polyhaven_static_gltf.py').resolve(strict=True)
SPEC = importlib.util.spec_from_file_location('synthetic_pack_polyhaven', PACKER_PATH)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError(f'cannot import packer: {PACKER_PATH}')
PACKER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PACKER)
OBSERVATIONS: dict[str, object] = {}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def glb_json(raw: bytes) -> dict:
    magic, version, total = struct.unpack_from('<4sII', raw, 0)
    if (magic, version, total) != (b'glTF', 2, len(raw)):
        raise ValueError('invalid GLB header')
    size, kind = struct.unpack_from('<I4s', raw, 12)
    if kind != b'JSON':
        raise ValueError('missing GLB JSON chunk')
    doc = json.loads(raw[20:20 + size].decode('utf-8'))
    offset = 20 + size
    bin_size, bin_kind = struct.unpack_from('<I4s', raw, offset)
    if bin_kind != b'BIN\x00' or offset + 8 + bin_size != len(raw):
        raise ValueError('invalid GLB BIN chunk')
    return doc


def glb_image(raw: bytes, image_index: int = 0) -> bytes:
    doc = glb_json(raw)
    json_size = struct.unpack_from('<I', raw, 12)[0]
    binary_start = 20 + json_size + 8
    image = doc['images'][image_index]
    view = doc['bufferViews'][image['bufferView']]
    start = binary_start + view['byteOffset']
    return raw[start:start + view['byteLength']]


def png_chunk_types(data: bytes) -> list[bytes]:
    if not data.startswith(b'\x89PNG\r\n\x1a\n'):
        raise ValueError('invalid PNG signature')
    chunks = []
    offset = 8
    while offset < len(data):
        size = struct.unpack_from('>I', data, offset)[0]
        kind = data[offset + 4:offset + 8]
        end = offset + 12 + size
        if end > len(data):
            raise ValueError('truncated PNG chunk')
        body = data[offset + 8:offset + 8 + size]
        checksum = struct.unpack_from('>I', data, offset + 8 + size)[0]
        if (zlib.crc32(kind + body) & 0xFFFFFFFF) != checksum:
            raise ValueError('invalid PNG chunk checksum')
        chunks.append(kind)
        offset = end
        if kind == b'IEND':
            break
    if offset != len(data):
        raise ValueError('trailing PNG bytes')
    return chunks


def synthetic_vault(testcase, *, extensions=True, images=1):
    temporary = tempfile.TemporaryDirectory(prefix='fixture-', dir=TEST_TMP)
    testcase.addCleanup(temporary.cleanup)
    vault = Path(temporary.name) / 'vault'
    gltf_path = vault / GLTF_REL
    texture_dir = gltf_path.parent / 'textures'
    metadata_path = vault / META_REL
    buffer_rel = GLTF_REL.parent / 'scene.bin'
    buffer_path = vault / buffer_rel
    texture_dir.mkdir(parents=True)
    metadata_path.parent.mkdir(parents=True)
    buffer_path.write_bytes(b'\0' * 4)
    image_docs, source_paths = [], [GLTF_REL.as_posix(), buffer_rel.as_posix()]
    for index in range(images):
        name = f'image_{index}.jpg'
        Image.new('RGB', (2, 2), (40 + index * 10, 90, 150)).save(texture_dir / name, format='JPEG')
        image_docs.append({'uri': f'textures/{name}', 'mimeType': 'image/jpeg'})
        source_paths.append((GLTF_REL.parent / 'textures' / name).as_posix())
    material = {'name': 'synthetic_material'}
    doc = {
        'asset': {'version': '2.0'},
        'buffers': [{'uri': 'scene.bin', 'byteLength': 4}],
        'bufferViews': [], 'images': image_docs, 'materials': [material],
    }
    if extensions:
        material['extensions'] = {
            'KHR_materials_specular': {'specularFactor': 0.8, 'specularColorFactor': [0.2, 0.4, 0.7]},
            'KHR_materials_ior': {'ior': 1.45},
        }
        doc['extensionsUsed'] = ['KHR_materials_specular', 'KHR_materials_ior']
        doc['extensionsRequired'] = ['KHR_materials_specular', 'KHR_materials_ior']
    gltf_path.write_text(json.dumps(doc, separators=(',', ':')), encoding='utf-8')
    entries, total = [], 0
    for relative in source_paths:
        data = (vault / Path(relative)).read_bytes()
        entries.append({'path': relative, 'size': len(data), 'sha256': sha256(data)})
        total += len(data)
    metadata = {'source_asset_id': ASSET_ID, 'source': 'polyhaven', 'license': 'CC0-1.0',
                'license_verified': True, 'files': entries, 'total_bytes': total,
                'synthetic_fixture': True}
    raw = json.dumps(metadata, separators=(',', ':')).encode('utf-8')
    metadata_path.write_bytes(raw)
    return vault, doc, sha256(raw)


def update_manifest(vault, doc):
    (vault / GLTF_REL).write_text(json.dumps(doc, separators=(',', ':')), encoding='utf-8')
    path = vault / META_REL
    metadata = json.loads(path.read_text(encoding='utf-8'))
    total = 0
    for entry in metadata['files']:
        data = (vault / Path(entry['path'])).read_bytes()
        entry.update(size=len(data), sha256=sha256(data))
        total += len(data)
    metadata['total_bytes'] = total
    raw = json.dumps(metadata, separators=(',', ':')).encode('utf-8')
    path.write_bytes(raw)
    return sha256(raw)


def convert(vault, pin):
    return PACKER.convert(vault, ASSET_ID, pin)[0]


class SyntheticKhrFactorTests(unittest.TestCase):
    def test_grayscale_jpeg_expands_to_identical_rgb_channels(self):
        vault, doc, _ = synthetic_vault(self, extensions=False)
        jpeg_path = vault / GLTF_REL.parent / 'textures/image_0.jpg'
        image = Image.new('L', (2, 2))
        image.putdata([0, 64, 128, 255])
        image.save(jpeg_path, format='JPEG', quality=100, subsampling=0)
        with Image.open(jpeg_path) as source:
            expected = source.convert('RGB').tobytes()
        profiles = []
        pin = update_manifest(vault, doc)
        output = PACKER.convert(vault, ASSET_ID, pin, source_icc_profiles=profiles)[0]
        repeated_profiles = []
        repeated_output = PACKER.convert(vault, ASSET_ID, pin,
                                         source_icc_profiles=repeated_profiles)[0]
        result = glb_json(output)
        png = glb_image(output)
        with Image.open(io.BytesIO(png)) as image:
            self.assertEqual(image.mode, 'RGB')
            self.assertEqual(image.tobytes(), expected)
            self.assertNotIn('icc_profile', image.info)
        self.assertEqual(profiles, [{'uri': 'textures/image_0.jpg', 'present': False,
                                    'sha256': None, 'size_bytes': 0,
                                    'icc_transform': 'none', 'embedded_in_output': False}])
        color_chunks = {b'iCCP', b'gAMA', b'sRGB', b'cHRM', b'cICP', b'mDCv', b'cLLi', b'sBIT', b'eXIf'}
        self.assertFalse(set(png_chunk_types(png)) & color_chunks)
        self.assertEqual(repeated_profiles, profiles)
        self.assertEqual(repeated_output, output)

    def test_cmyk_jpeg_is_rejected(self):
        vault, doc, _ = synthetic_vault(self, extensions=False)
        Image.new('CMYK', (2, 2), (20, 40, 60, 80)).save(
            vault / GLTF_REL.parent / 'textures/image_0.jpg', format='JPEG')
        with self.assertRaisesRegex(ValueError, 'image mode or dimensions unsupported'):
            convert(vault, update_manifest(vault, doc))

    def test_rgb_jpeg_with_srgb_icc_preserves_samples_and_reports_profile(self):
        vault, doc, _ = synthetic_vault(self, extensions=False)
        profile = ImageCms.ImageCmsProfile(ImageCms.createProfile('sRGB')).tobytes()
        jpeg_path = vault / GLTF_REL.parent / 'textures/image_0.jpg'
        Image.new('RGB', (2, 2), (25, 115, 208)).save(
            jpeg_path, format='JPEG', quality=97, icc_profile=profile)
        with Image.open(jpeg_path) as source:
            source.load()
            expected = source.tobytes()
        profiles = []
        pin = update_manifest(vault, doc)
        output = PACKER.convert(vault, ASSET_ID, pin, source_icc_profiles=profiles)[0]
        repeated_profiles = []
        repeated_output = PACKER.convert(vault, ASSET_ID, pin,
                                         source_icc_profiles=repeated_profiles)[0]
        png = glb_image(output)
        with Image.open(io.BytesIO(png)) as derived:
            derived.load()
            self.assertEqual(derived.mode, 'RGB')
            self.assertEqual(derived.tobytes(), expected)
            self.assertNotIn('icc_profile', derived.info)
            self.assertFalse(any(key in derived.info for key in ('gamma', 'srgb', 'chromaticity')))
        color_chunks = {b'iCCP', b'gAMA', b'sRGB', b'cHRM', b'cICP', b'mDCv', b'cLLi', b'sBIT', b'eXIf'}
        self.assertFalse(set(png_chunk_types(png)) & color_chunks)
        self.assertEqual(profiles, [{'uri': 'textures/image_0.jpg', 'present': True,
                                    'sha256': sha256(profile), 'size_bytes': len(profile),
                                    'icc_transform': 'none', 'embedded_in_output': False}])
        self.assertEqual(repeated_profiles, profiles)
        self.assertEqual(repeated_output, output)

    def test_malformed_icc_is_ignored_and_hashed_without_pixel_changes(self):
        vault, doc, _ = synthetic_vault(self, extensions=False)
        profile = b'synthetic-profile-not-a-color-transform'
        jpeg_path = vault / GLTF_REL.parent / 'textures/image_0.jpg'
        Image.new('RGB', (2, 2), (160, 35, 75)).save(
            jpeg_path, format='JPEG', quality=100, icc_profile=profile)
        with Image.open(jpeg_path) as source:
            source.load()
            expected = source.tobytes()
        profiles = []
        output = PACKER.convert(vault, ASSET_ID, update_manifest(vault, doc),
                                source_icc_profiles=profiles)[0]
        png = glb_image(output)
        with Image.open(io.BytesIO(png)) as derived:
            derived.load()
            self.assertEqual(derived.tobytes(), expected)
            self.assertNotIn('icc_profile', derived.info)
        self.assertFalse(set(png_chunk_types(png)) & {b'iCCP', b'gAMA', b'sRGB', b'cHRM', b'cICP'})
        self.assertEqual(profiles[0], {'uri': 'textures/image_0.jpg', 'present': True,
                                      'sha256': sha256(profile), 'size_bytes': len(profile),
                                      'icc_transform': 'none', 'embedded_in_output': False})

    def test_cli_reports_profile_uri_sha256_and_size(self):
        vault, doc, _ = synthetic_vault(self, extensions=False)
        profile = ImageCms.ImageCmsProfile(ImageCms.createProfile('sRGB')).tobytes()
        Image.new('RGB', (2, 2), (34, 86, 125)).save(
            vault / GLTF_REL.parent / 'textures/image_0.jpg', format='JPEG', icc_profile=profile)
        pin = update_manifest(vault, doc)
        output_path = vault.parent / 'proposal.glb'
        stdout = io.StringIO()
        argv = ['pack_polyhaven_static_gltf.py', '--vault', str(vault), '--asset-id', ASSET_ID,
                '--metadata-sha256', pin, '--output', str(output_path)]
        with patch.object(sys, 'argv', argv), redirect_stdout(stdout):
            PACKER.main()
        result = json.loads(stdout.getvalue())
        self.assertEqual(result['source_icc_profiles'], [{'uri': 'textures/image_0.jpg', 'present': True,
                                                           'sha256': sha256(profile), 'size_bytes': len(profile),
                                                           'icc_transform': 'none', 'embedded_in_output': False}])
        self.assertEqual(result['sha256'], sha256(output_path.read_bytes()))

    def test_jpeg_with_exif_orientation_remains_rejected_even_with_icc(self):
        vault, doc, _ = synthetic_vault(self, extensions=False)
        profile = b'synthetic-profile'
        exif = Image.Exif()
        exif[274] = 3
        Image.new('L', (2, 2), 128).save(
            vault / GLTF_REL.parent / 'textures/image_0.jpg', format='JPEG', exif=exif,
            icc_profile=profile)
        with self.assertRaisesRegex(ValueError, 'source image orientation unsupported'):
            convert(vault, update_manifest(vault, doc))

    def test_repeated_grayscale_conversion_is_byte_identical(self):
        vault, doc, _ = synthetic_vault(self, extensions=False)
        Image.new('L', (2, 2), 128).save(
            vault / GLTF_REL.parent / 'textures/image_0.jpg', format='JPEG')
        pin = update_manifest(vault, doc)
        self.assertEqual(convert(vault, pin), convert(vault, pin))

    def test_factor_values_survive_json_reparse(self):
        vault, doc, pin = synthetic_vault(self)
        output = glb_json(convert(vault, pin))
        self.assertEqual(output['materials'][0]['extensions'], doc['materials'][0]['extensions'])
        self.assertEqual(output['extensionsUsed'], doc['extensionsUsed'])
        self.assertEqual(output['extensionsRequired'], doc['extensionsRequired'])
        OBSERVATIONS['factor_json_preservation'] = True

    def test_document_without_extensions_still_converts(self):
        vault, _, pin = synthetic_vault(self, extensions=False)
        output = glb_json(convert(vault, pin))
        self.assertNotIn('extensionsUsed', output)
        self.assertNotIn('extensionsRequired', output)
        OBSERVATIONS['plain_document_reopened'] = True

    def test_unknown_extension_is_rejected(self):
        vault, doc, _ = synthetic_vault(self)
        doc['extensionsUsed'].append('EXT_synthetic_unknown')
        with self.assertRaisesRegex(ValueError, 'unsupported glTF extension'):
            convert(vault, update_manifest(vault, doc))

    def test_unknown_material_extension_is_rejected_with_or_without_declaration(self):
        for declared in (False, True):
            with self.subTest(declared=declared):
                vault, doc, _ = synthetic_vault(self)
                doc['materials'][0]['extensions']['EXT_synthetic_unknown'] = {}
                if declared:
                    doc['extensionsUsed'].append('EXT_synthetic_unknown')
                pin = update_manifest(vault, doc)
                with self.assertRaisesRegex(ValueError, 'unsupported'):
                    convert(vault, pin)

    def test_specular_texture_fields_are_explicitly_rejected(self):
        for field in ('specularTexture', 'specularColorTexture'):
            with self.subTest(field=field):
                vault, doc, _ = synthetic_vault(self)
                doc['materials'][0]['extensions']['KHR_materials_specular'][field] = {'index': 0}
                with self.assertRaisesRegex(ValueError, 'textures are unsupported until Forge rendering is qualified'):
                    convert(vault, update_manifest(vault, doc))

    def test_aggregate_pixel_budget_rejects_over_budget(self):
        vault, _, pin = synthetic_vault(self, images=2)
        with patch.object(PACKER, 'MAX_TOTAL_IMAGE_PIXELS', 7):
            with self.assertRaisesRegex(ValueError, 'aggregate image pixel budget exceeds limit'):
                convert(vault, pin)
        OBSERVATIONS['aggregate_budget_refusal'] = {'pixels': 8, 'limit': 7}

    def test_aggregate_pixel_budget_accepts_exact_boundary(self):
        vault, _, pin = synthetic_vault(self, images=2)
        with patch.object(PACKER, 'MAX_TOTAL_IMAGE_PIXELS', 8):
            glb_json(convert(vault, pin))
        OBSERVATIONS['aggregate_budget_boundary'] = {'pixels': 8, 'limit': 8, 'accepted': True}


if __name__ == '__main__':
    result = unittest.TextTestRunner(verbosity=2).run(
        unittest.defaultTestLoader.loadTestsFromTestCase(SyntheticKhrFactorTests))
    report = {'test_file': str(Path(__file__).resolve()), 'packer_under_test': str(PACKER_PATH),
              'synthetic_only': True, 'vault_or_proprietary_asset_dependency': False,
              'tests_run': result.testsRun, 'failures': len(result.failures), 'errors': len(result.errors),
              'observations': OBSERVATIONS}
    (TEST_TMP / 'synthetic-khr-test-results.json').write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    print('RESULTS=' + json.dumps(report, ensure_ascii=False, sort_keys=True))
    raise SystemExit(0 if result.wasSuccessful() else 1)
