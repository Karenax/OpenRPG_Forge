"""Bundle a pinned static Poly Haven glTF as a PNG-backed autonomous GLB.

This bounded adapter reads only locally retained CC0 source files. It does not
fetch data, alter the Vault, create scenes, or claim Studio/runtime qualification.
It requires Pillow 13.0.0; the reviewed environment used CPython 3.13.17 and
zlib 1.3.2. The caller must pin the existing source manifest by SHA-256.
"""

import argparse
import hashlib
import io
import json
import math
from pathlib import Path
import re
import struct
import sys
import zlib

import PIL
from PIL import Image


MAX_SOURCE_BYTES = 256 * 1024 * 1024
MAX_IMAGE_PIXELS = 16_777_216
# 16M aggregate pixels cap one decoded RGBA plane at 64 MiB; source/output
# bytes remain separately bounded by MAX_SOURCE_BYTES.
MAX_TOTAL_IMAGE_PIXELS = 16_777_216
MAX_METADATA_BYTES = 4 * 1024 * 1024
COLOR_METADATA_CHUNKS = {b"iCCP", b"gAMA", b"sRGB", b"cHRM", b"cICP", b"mDCv", b"cLLi", b"sBIT", b"eXIf"}


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def finite_number(value):
    if not isinstance(value, (int, float)) or isinstance(value, bool):
        return False
    try:
        return math.isfinite(value)
    except (OverflowError, TypeError):
        return False


def validate_material_extensions(doc):
    allowed = {"KHR_materials_specular", "KHR_materials_ior"}
    used = doc.get("extensionsUsed", [])
    required = doc.get("extensionsRequired", [])
    require(isinstance(used, list) and all(isinstance(item, str) and item for item in used),
            "extensionsUsed must be an array of names")
    require(isinstance(required, list) and all(isinstance(item, str) and item for item in required),
            "extensionsRequired must be an array of names")
    require(len(used) == len(set(used)) and len(required) == len(set(required)),
            "duplicate extension declaration")
    require(set(required).issubset(used), "required extension is absent from extensionsUsed")
    unknown = (set(used) | set(required)) - allowed
    require(not unknown, "unsupported glTF extension: " + ", ".join(sorted(unknown)))

    materials = doc.get("materials", [])
    require(isinstance(materials, list) and all(isinstance(item, dict) for item in materials),
            "materials must be an array of objects")
    material_ids = {id(material) for material in materials}
    observed = set()

    def validate_extension(name, value):
        require(isinstance(value, dict), name + " must be an object")
        if name == "KHR_materials_ior":
            require(set(value).issubset({"ior"}), "KHR_materials_ior has unsupported properties")
            if "ior" in value:
                ior = value["ior"]
                require(finite_number(ior) and 1.0 <= float(ior) <= 3.0,
                        "KHR_materials_ior value must be finite and in [1, 3]")
        elif name == "KHR_materials_specular":
            for key in ("specularTexture", "specularColorTexture"):
                require(key not in value,
                        "KHR_materials_specular textures are unsupported until Forge rendering is qualified")
            require(set(value).issubset({"specularFactor", "specularColorFactor"}),
                    "KHR_materials_specular has unsupported properties")
            if "specularFactor" in value:
                factor = value["specularFactor"]
                require(finite_number(factor) and 0.0 <= float(factor) <= 1.0,
                        "specularFactor must be finite and in [0, 1]")
            if "specularColorFactor" in value:
                color = value["specularColorFactor"]
                require(isinstance(color, list) and len(color) == 3
                        and all(finite_number(channel) and 0.0 <= float(channel) <= 1.0
                                for channel in color),
                        "specularColorFactor must contain three finite values in [0, 1]")

    def walk(value):
        if isinstance(value, dict):
            if "extensions" in value:
                require(id(value) in material_ids,
                        "extensions are supported only on material objects")
                ext = value["extensions"]
                require(isinstance(ext, dict), "material extensions must be an object")
                unsupported = set(ext) - allowed
                require(not unsupported,
                        "unsupported material extension: " + ", ".join(sorted(unsupported)))
                for name, extension_value in ext.items():
                    observed.add(name)
                    validate_extension(name, extension_value)
            for child in value.values():
                walk(child)
        elif isinstance(value, list):
            for child in value:
                walk(child)

    walk(doc)
    require(observed == set(used),
            "extensionsUsed must exactly match supported material extension objects")


def contained_file(root, relative):
    require(isinstance(relative, str) and relative and "\\" not in relative, "invalid manifest path")
    path = (root / relative).resolve(strict=True)
    require(path.is_relative_to(root) and path.is_file(), "source outside the Vault or not a file")
    return path


def read_bounded(path, maximum):
    with path.open("rb") as handle:
        data = handle.read(maximum + 1)
    require(len(data) <= maximum, "file exceeds its bounded read limit")
    return data


def png_chunk_types(data):
    require(data.startswith(b"\x89PNG\r\n\x1a\n"), "invalid encoded PNG signature")
    chunks = []
    offset = 8
    found_iend = False
    while offset < len(data):
        require(offset + 12 <= len(data), "truncated encoded PNG chunk")
        size = struct.unpack_from(">I", data, offset)[0]
        kind = data[offset + 4:offset + 8]
        end = offset + 12 + size
        require(end <= len(data), "encoded PNG chunk exceeds image bytes")
        body = data[offset + 8:offset + 8 + size]
        checksum = struct.unpack_from(">I", data, offset + 8 + size)[0]
        require((zlib.crc32(kind + body) & 0xFFFFFFFF) == checksum,
                "encoded PNG chunk checksum differs")
        chunks.append(kind)
        offset = end
        if kind == b"IEND":
            found_iend = True
            require(offset == len(data), "trailing bytes after encoded PNG IEND")
            break
    require(found_iend, "encoded PNG is missing IEND")
    return chunks


def convert(vault, asset_id, expected_metadata_sha256, source_icc_profiles=None):
    root = Path(vault).resolve(strict=True)
    require(root.is_dir(), "Vault is not a directory")
    require(re.fullmatch(r"[A-Za-z0-9_]+", asset_id) is not None, "invalid Poly Haven asset ID")
    require(re.fullmatch(r"[0-9a-f]{64}", expected_metadata_sha256) is not None, "invalid manifest SHA-256")
    require(PIL.__version__ == "13.0.0", "Pillow 13.0.0 is required")
    meta_path = f"metadata/polyhaven/{asset_id}.json"
    metadata_bytes = read_bounded(contained_file(root, meta_path), MAX_METADATA_BYTES)
    require(sha256(metadata_bytes) == expected_metadata_sha256, "source manifest SHA-256 differs")
    metadata = json.loads(metadata_bytes)
    require(metadata.get("source_asset_id") == asset_id and metadata.get("source") == "polyhaven",
            "unexpected source ID or provider")
    require(metadata.get("license") == "CC0-1.0" and metadata.get("license_verified") is True,
            "source license is not verified CC0")
    entries = metadata.get("files")
    require(isinstance(entries, list) and 3 <= len(entries) <= 32, "source dependency count outside limit")
    sources = {}
    total = 0
    for entry in entries:
        relative = entry["path"]
        require(relative not in sources, "duplicate source path")
        path = contained_file(root, relative)
        size = entry["size"]
        require(isinstance(size, int) and 0 <= size <= MAX_SOURCE_BYTES and path.stat().st_size == size,
                "source size differs or exceeds limit")
        total += size
        require(total <= MAX_SOURCE_BYTES, "total source size exceeds limit")
        data = read_bounded(path, size)
        require(len(data) == size and sha256(data) == entry["sha256"],
                "source size or SHA-256 differs: " + relative)
        sources[relative] = data
    gltfs = [relative for relative in sources if relative.endswith(".gltf")]
    require(len(gltfs) == 1, "expected exactly one source glTF")
    gltf = gltfs[0]
    doc = json.loads(sources[gltf])
    require(doc.get("asset", {}).get("version") == "2.0" and len(doc.get("buffers", [])) == 1,
            "expected one glTF 2.0 buffer")
    require(not doc.get("animations") and not doc.get("skins"),
            "unsupported deformation")
    validate_material_extensions(doc)
    require(all(not primitive.get("targets") and primitive.get("mode", 4) == 4
                for mesh in doc.get("meshes", []) for primitive in mesh.get("primitives", [])),
            "only static triangle primitives are supported")
    base = contained_file(root, gltf).parent
    used = {gltf}

    def declared(uri):
        require(isinstance(uri, str) and uri and not any(x in uri for x in (":", "?", "#", "\\")),
                "invalid resource URI")
        path = (base / uri).resolve(strict=True)
        require(path.is_relative_to(base) and path.is_file(), "resource outside source directory")
        relative = path.relative_to(root).as_posix()
        require(relative in sources, "resource is not declared in the manifest")
        used.add(relative)
        return sources[relative]

    original_buffer = declared(doc["buffers"][0]["uri"])
    require(len(original_buffer) == doc["buffers"][0]["byteLength"], "buffer length differs")
    payload = bytearray(original_buffer)
    images = []
    icc_profile_sources = []
    require(1 <= len(doc.get("images", [])) <= 16, "image count outside limit")
    total_image_pixels = 0
    for image in doc["images"]:
        require(image.get("mimeType") == "image/jpeg", "expected source JPEG")
        source_uri = image.pop("uri")
        jpeg = declared(source_uri)
        with Image.open(io.BytesIO(jpeg)) as decoded:
            image_pixels = decoded.width * decoded.height
            require(decoded.mode in ("RGB", "L") and image_pixels <= MAX_IMAGE_PIXELS,
                    "image mode or dimensions unsupported")
            total_image_pixels += image_pixels
            require(total_image_pixels <= MAX_TOTAL_IMAGE_PIXELS,
                    "aggregate image pixel budget exceeds limit")
            require(decoded.getexif().get(274) is None, "source image orientation unsupported")
            icc_profile = decoded.info.get("icc_profile")
            icc_profile_present = icc_profile is not None
            icc_profile_sources.append({
                "uri": source_uri,
                "present": icc_profile_present,
                "sha256": sha256(icc_profile) if icc_profile_present else None,
                "size_bytes": len(icc_profile) if icc_profile_present else 0,
                "icc_transform": "none",
                "embedded_in_output": False,
            })
            decoded.load()
            if decoded.mode == "L":
                original_pixels = decoded.tobytes()
                decoded = decoded.convert("RGB")
                require(all(decoded.getchannel(channel).tobytes() == original_pixels for channel in "RGB"),
                        "grayscale expansion changed sample values")
            pixels = decoded.tobytes()
            # glTF clients ignore embedded color profiles; the material role
            # specifies the effective transfer function. Do not color-convert.
            decoded.info.clear()
            target = io.BytesIO()
            decoded.save(target, format="PNG")
            png = target.getvalue()
        chunks = png_chunk_types(png)
        retained_color_chunks = set(chunks) & COLOR_METADATA_CHUNKS
        require(not retained_color_chunks,
                "encoded PNG retains color/profile metadata chunks: "
                + ", ".join(sorted(kind.decode("ascii") for kind in retained_color_chunks)))
        with Image.open(io.BytesIO(png)) as check:
            check.load()
            require(check.mode == "RGB" and check.tobytes() == pixels, "PNG pixels differ")
            require(not any(key in check.info for key in
                            ("icc_profile", "gamma", "srgb", "chromaticity")),
                    "encoded PNG retains decoded color/profile metadata")
        image["mimeType"] = "image/png"
        while len(payload) % 4:
            payload.append(0)
        require(len(payload) + len(png) <= MAX_SOURCE_BYTES, "output buffer exceeds limit")
        image["bufferView"] = len(doc["bufferViews"])
        doc["bufferViews"].append({"buffer": 0, "byteOffset": len(payload), "byteLength": len(png)})
        payload.extend(png)
        images.append((image["bufferView"], png))
    require(used == set(sources), "manifest has unused or unexpected dependencies")
    doc["buffers"] = [{"byteLength": len(payload)}]
    encoded = json.dumps(doc, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    encoded += b" " * (-len(encoded) % 4)
    chunk = bytes(payload) + b"\x00" * (-len(payload) % 4)
    require(12 + 8 + len(encoded) + 8 + len(chunk) <= MAX_SOURCE_BYTES, "GLB exceeds inspection limit")
    result = (struct.pack("<4sII", b"glTF", 2, 12 + 8 + len(encoded) + 8 + len(chunk))
              + struct.pack("<I4s", len(encoded), b"JSON") + encoded
              + struct.pack("<I4s", len(chunk), b"BIN\x00") + chunk)
    magic, version, total_bytes = struct.unpack_from("<4sII", result, 0)
    require((magic, version, total_bytes) == (b"glTF", 2, len(result)), "invalid GLB header")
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
    if source_icc_profiles is not None:
        source_icc_profiles.extend(icc_profile_sources)
    return result, metadata


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--vault", required=True, type=Path)
    parser.add_argument("--asset-id", required=True)
    parser.add_argument("--metadata-sha256", required=True)
    parser.add_argument("--output", required=True, type=Path, help="New GLB path outside the source Vault")
    args = parser.parse_args()
    root = args.vault.resolve(strict=True)
    output_parent = args.output.parent.resolve(strict=True)
    require(not output_parent.is_relative_to(root), "output must be outside the source Vault")
    require(args.output.suffix.lower() == ".glb", "output must have a GLB extension")
    source_icc_profiles = []
    result, metadata = convert(root, args.asset_id, args.metadata_sha256,
                              source_icc_profiles=source_icc_profiles)
    output = output_parent / args.output.name
    with output.open("xb") as handle:
        handle.write(result)
    print(json.dumps({"asset_id": args.asset_id, "output": str(output), "sha256": sha256(result),
                      "bytes": len(result), "source_metadata_sha256": args.metadata_sha256,
                      "source_files": len(metadata["files"]), "source_bytes": metadata["total_bytes"],
                      "source_icc_profiles": source_icc_profiles,
                      "python": sys.version.split()[0], "pillow": PIL.__version__,
                      "zlib": zlib.ZLIB_RUNTIME_VERSION, "license": "CC0-1.0"}))


if __name__ == "__main__":
    main()
