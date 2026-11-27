"""Use the first Idle key as the default pose, preserving rig, meshes and clips."""

import json
from pathlib import Path
import struct
import sys


def idle_pose(source):
    magic, version, length, size, chunk = struct.unpack_from("<4sII I4s", source)
    if (magic, version, length, chunk) != (b"glTF", 2, len(source), b"JSON"):
        raise ValueError("Expected a self-contained glTF binary")
    gltf = json.loads(source[20:20 + size])
    binary_size, binary_kind = struct.unpack_from("<I4s", source, 20 + size)
    binary = source[28 + size:]
    if binary_kind != b"BIN\0" or len(binary) != binary_size:
        raise ValueError("Unexpected glTF binary chunk")

    idle = next(animation for animation in gltf["animations"] if animation["name"] == "Idle")
    for channel in idle["channels"]:
        target = channel["target"]
        size = {"rotation": 4, "translation": 3, "scale": 3}.get(target["path"])
        if size is None:
            raise ValueError(f"Unsupported Idle channel {target['path']}")
        sampler = idle["samplers"][channel["sampler"]]
        if sampler.get("interpolation", "LINEAR") not in ("LINEAR", "STEP"):
            raise ValueError("Idle pose needs a regular key")
        accessor = gltf["accessors"][sampler["output"]]
        view = gltf["bufferViews"][accessor["bufferView"]]
        if (view["buffer"], accessor["componentType"], accessor["type"]) != (0, 5126, f"VEC{size}"):
            raise ValueError("Idle pose needs a float vector in the local buffer")
        offset = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        gltf["nodes"][target["node"]][target["path"]] = struct.unpack_from(f"<{size}f", binary, offset)

    document = json.dumps(gltf, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    document += b" " * (-len(document) % 4)
    return (struct.pack("<4sII", b"glTF", 2, 28 + len(document) + len(binary))
            + struct.pack("<I4s", len(document), b"JSON") + document
            + struct.pack("<I4s", len(binary), b"BIN\0") + binary)


if __name__ == "__main__":
    payload, destination = map(Path, sys.argv[1:])
    destination.mkdir()
    for name, seat in (("keeper", "04"), ("lookout", "03")):
        with (destination / f"{name}.glb").open("xb") as output:
            output.write(idle_pose((payload / f"avatars/party-{seat}.glb").read_bytes()))
