"""Reproduce the reviewed Poly Haven Food Kiwi 01 PNG-in-GLB conversion.

No network access or source mutation. The source manifest and every dependency
are checked before use. The PNG pixels, original geometry buffer, and generated
GLB are verified before creating the requested output. Requires Pillow 13.0.0;
the reviewed build used CPython 3.13.17 and zlib 1.3.2.
"""

import argparse
import hashlib
import io
import json
from pathlib import Path
import struct
import sys
import zlib

import PIL
from PIL import Image


MANIFEST_SHA256 = "19a5ca3e299450b1c610ab5500939ee37875bb1970ff646c240c9a735548e41c"
EXPECTED_GLB_SHA256 = "2af6eefecfad88f8f3703a03a49c72574a9279ec76da53aea03a7f0a5e3aeb4f"
METADATA = "metadata/polyhaven/food_kiwi_01.json"
GLTF = "originals/polyhaven/food_kiwi_01/gltf-1k/food_kiwi_01_1k.gltf"


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def contained_file(root, relative):
    require(isinstance(relative, str) and relative and "\\" not in relative, "invalid manifest path")
    path = (root / relative).resolve(strict=True)
    require(path.is_relative_to(root) and path.is_file(), "source outside the Vault or not a file")
    return path


def convert(vault):
    root = Path(vault).resolve(strict=True)
    require(root.is_dir(), "Vault is not a directory")
    require(PIL.__version__ == "13.0.0", "Pillow 13.0.0 is required")
    metadata_bytes = contained_file(root, METADATA).read_bytes()
    require(sha256(metadata_bytes) == MANIFEST_SHA256, "source manifest SHA-256 differs")
    metadata = json.loads(metadata_bytes)
    require(metadata.get("source_asset_id") == "food_kiwi_01", "unexpected source ID")
    require(metadata.get("license") == "CC0-1.0" and metadata.get("license_verified") is True,
            "source license is not verified CC0")
    entries = metadata.get("files")
    require(isinstance(entries, list) and len(entries) == 5, "expected five source files")
    sources = {}
    for entry in entries:
        relative = entry["path"]
        require(relative not in sources, "duplicate source path")
        data = contained_file(root, relative).read_bytes()
        require(len(data) == entry["size"] and sha256(data) == entry["sha256"],
                "source size or SHA-256 differs: " + relative)
        sources[relative] = data
    require(GLTF in sources, "source glTF missing")
    doc = json.loads(sources[GLTF])
    require(doc.get("asset", {}).get("version") == "2.0" and len(doc.get("buffers", [])) == 1,
            "expected one glTF 2.0 buffer")
    require(not doc.get("extensionsRequired") and not doc.get("animations") and not doc.get("skins"),
            "unsupported extensions or deformation")
    base = contained_file(root, GLTF).parent

    def declared(uri):
        require(isinstance(uri, str) and uri and not any(x in uri for x in (":", "?", "#", "\\")),
                "invalid resource URI")
        path = (base / uri).resolve(strict=True)
        require(path.is_relative_to(base) and path.is_file(), "resource outside source directory")
        relative = path.relative_to(root).as_posix()
        require(relative in sources, "resource is not declared in the manifest")
        return sources[relative]

    original_buffer = declared(doc["buffers"][0]["uri"])
    require(len(original_buffer) == doc["buffers"][0]["byteLength"], "buffer length differs")
    payload = bytearray(original_buffer)
    images = []
    require(len(doc.get("images", [])) == 3, "expected three images")
    for image in doc["images"]:
        require(image.get("mimeType") == "image/jpeg", "expected source JPEG")
        jpeg = declared(image.pop("uri"))
        with Image.open(io.BytesIO(jpeg)) as decoded:
            decoded.load()
            require(decoded.mode == "RGB" and decoded.getexif().get(274) is None,
                    "unexpected source image mode or orientation")
            pixels = decoded.tobytes()
            target = io.BytesIO()
            decoded.save(target, format="PNG")
            png = target.getvalue()
        with Image.open(io.BytesIO(png)) as check:
            check.load()
            require(check.mode == "RGB" and check.tobytes() == pixels, "PNG pixels differ")
        image["mimeType"] = "image/png"
        while len(payload) % 4:
            payload.append(0)
        image["bufferView"] = len(doc["bufferViews"])
        doc["bufferViews"].append({"buffer": 0, "byteOffset": len(payload), "byteLength": len(png)})
        payload.extend(png)
        images.append((image["bufferView"], png))
    doc["buffers"] = [{"byteLength": len(payload)}]
    encoded = json.dumps(doc, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    encoded += b" " * (-len(encoded) % 4)
    chunk = bytes(payload) + b"\x00" * (-len(payload) % 4)
    result = (struct.pack("<4sII", b"glTF", 2, 12 + 8 + len(encoded) + 8 + len(chunk))
              + struct.pack("<I4s", len(encoded), b"JSON") + encoded
              + struct.pack("<I4s", len(chunk), b"BIN\x00") + chunk)
    require(sha256(result) == EXPECTED_GLB_SHA256, "result differs from reviewed GLB")
    magic, version, total = struct.unpack_from("<4sII", result, 0)
    require((magic, version, total) == (b"glTF", 2, len(result)), "invalid GLB header")
    json_len, json_type = struct.unpack_from("<I4s", result, 12)
    require(json_type == b"JSON", "invalid GLB JSON chunk")
    parsed = json.loads(result[20:20 + json_len])
    offset = 20 + json_len
    bin_len, bin_type = struct.unpack_from("<I4s", result, offset)
    require(bin_type == b"BIN\x00" and offset + 8 + bin_len == len(result), "invalid GLB BIN chunk")
    binary = result[offset + 8:]
    require(parsed == doc and binary[:len(original_buffer)] == original_buffer, "geometry changed")
    for index, png in images:
        view = parsed["bufferViews"][index]
        require(binary[view["byteOffset"]:view["byteOffset"] + view["byteLength"]] == png,
                "embedded image changed")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--vault", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path,
                        help="New GLB path outside the source Vault")
    args = parser.parse_args()
    root = args.vault.resolve(strict=True)
    output_parent = args.output.parent.resolve(strict=True)
    require(not output_parent.is_relative_to(root), "output must be outside the source Vault")
    result = convert(root)
    output = output_parent / args.output.name
    with output.open("xb") as handle:
        handle.write(result)
    print(json.dumps({"output": str(output), "sha256": sha256(result), "bytes": len(result),
                      "python": sys.version.split()[0], "pillow": PIL.__version__,
                      "zlib": zlib.ZLIB_RUNTIME_VERSION, "license": "CC0-1.0"}))


if __name__ == "__main__":
    main()
