"""Build the original Tidewater quest lantern as a small self-contained glTF."""

import json
import math
import struct
import sys
from pathlib import Path


def lantern():
    data = bytearray()
    views, accessors, primitives = [], [], []

    def add_mesh(parts, material):
        positions, normals = [], []
        for bottom, top, low, high in parts:
            rings = [
                [(radius * math.cos(i * math.pi / 4), y,
                  radius * math.sin(i * math.pi / 4)) for i in range(8)]
                for radius, y in ((bottom, low), (top, high))
            ]
            a, b = rings
            for i in range(8):
                j = (i + 1) % 8
                for triangle in ((a[i], b[i], b[j]), (a[i], b[j], a[j]),
                                 ((0, low, 0), a[i], a[j]),
                                 ((0, high, 0), b[j], b[i])):
                    p, q, r = triangle
                    u = [q[k] - p[k] for k in range(3)]
                    v = [r[k] - p[k] for k in range(3)]
                    n = [u[(k + 1) % 3] * v[(k + 2) % 3]
                         - u[(k + 2) % 3] * v[(k + 1) % 3] for k in range(3)]
                    length = math.sqrt(sum(c * c for c in n))
                    positions.extend(triangle)
                    normals.extend([tuple(c / length for c in n)] * 3)
        attributes = {}
        for name, vectors in (("POSITION", positions), ("NORMAL", normals)):
            payload = b"".join(struct.pack("<3f", *vector) for vector in vectors)
            view = len(views)
            views.append(dict(buffer=0, byteOffset=len(data), byteLength=len(payload), target=34962))
            data.extend(payload)
            accessor = dict(bufferView=view, componentType=5126, count=len(vectors), type="VEC3")
            if name == "POSITION":
                accessor.update(min=list(map(min, zip(*vectors))), max=list(map(max, zip(*vectors))))
            attributes[name] = len(accessors)
            accessors.append(accessor)
        primitives.append(dict(attributes=attributes, material=material))

    add_mesh([(.24, .22, -.32, -.22), (.22, .12, .22, .31), (.10, .10, .31, .35)], 0)
    add_mesh([(.18, .18, -.22, .22)], 1)
    gltf = {
        "asset": {"version": "2.0", "generator": "OpenRPG Forge harbour lantern"},
        "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
        "meshes": [{"name": "Lanterne du port", "primitives": primitives}],
        "materials": [
            {"name": "Bronze", "pbrMetallicRoughness": {
                "baseColorFactor": [.42, .24, .07, 1], "metallicFactor": .55, "roughnessFactor": .4}},
            {"name": "Verre ambré", "emissiveFactor": [.95, .37, .04], "pbrMetallicRoughness": {
                "baseColorFactor": [1, .53, .08, 1], "metallicFactor": 0, "roughnessFactor": .35}},
        ],
        "buffers": [{"byteLength": len(data)}], "bufferViews": views, "accessors": accessors,
    }
    content = json.dumps(gltf, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    content += b" " * (-len(content) % 4)
    return (struct.pack("<4sII", b"glTF", 2, 28 + len(content) + len(data))
            + struct.pack("<I4s", len(content), b"JSON") + content
            + struct.pack("<I4s", len(data), b"BIN\0") + data)


if __name__ == "__main__":
    with Path(sys.argv[1]).open("xb") as output:
        output.write(lantern())
