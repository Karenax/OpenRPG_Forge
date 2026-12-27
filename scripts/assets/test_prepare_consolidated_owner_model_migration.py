"""Synthetic-only tests for prepared consolidated-owner model revisions."""
from __future__ import annotations

import copy
import json
import shutil
import struct
import tempfile
import sys
import unittest
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import prepare_consolidated_owner_model_migration as migration


OWNER = "hivemind.modular-haunted-village.variant-test.prefab-sm-tomb-03-test"
RETIRED = "hivemind.modular-haunted-village.prefab-sm-tomb-03-test"
OLD_SHA = "1" * 64
NEW_SHA = "2" * 64


def synthetic_snapshot():
    original_detail = {
        "id": RETIRED,
        "source_guid": "test",
        "source_sha256": "a" * 64,
        "source_components": [{"mesh_name": "SM_Tomb_03_LOD0", "mesh_sha256": "b" * 64}],
    }
    aliases = [{"retired_id": RETIRED, "original_detail": original_detail,
                "source_variation": {"kind": "converted_counterpart"}}]
    card = {
        "id": OWNER,
        "model_path": "old.glb",
        "model_sha256": OLD_SHA,
        "anchors": [],
        "missing": ["source_graph_studio_runtime_qualification"],
        "readiness": {
            "converted": True,
            "geometry_measured": True,
            "gltf_validated": True,
            "metadata_ready": False,
            "studio_visible": False,
            "placement_qualified": False,
            "runtime_qualified": False,
            "full_import": False,
        },
        "consolidated_sources": aliases,
        "consolidated_variants": [],
        "source_fbx": "Assets/source.fbx",
        "source_prefab": "Assets/source.prefab",
        "source_catalog": "catalog.json",
        "license": "LicenseRef-test",
        "private_only": True,
        "measurement": {},
    }
    profile = {
        "external_id": OWNER,
        "model_content_sha256": OLD_SHA,
        "dependency_closure_sha256": OLD_SHA,
        "geometry": {"bounds": {}, "dimensions_meters": {}, "source_origin_meters": {},
                     "meters_per_unit": 1, "up_axis": "y", "forward_axis": "-z",
                     "pivot_class": "source-origin-preserved"},
        "technical": {},
        "evidence": [{"field": "geometry", "detail": OLD_SHA}],
    }
    return {
        "vault": Path("V:/synthetic-vault"),
        "details": {"pack_id": "test-pack", "assets": [card], "duplicate_groups": []},
        "profiles": {"profiles": [profile]},
    }


def synthetic_plan():
    return {
        "pack_id": "test-pack",
        "updates": [{
            "owner_id": OWNER,
            "retired_alias_id": RETIRED,
            "lod": 0,
            "expected_old_model_path": "old.glb",
            "expected_old_model_sha256": OLD_SHA,
            "candidate_model_sha256": NEW_SHA,
        }],
    }


def synthetic_measurement():
    return {
        "sha256": NEW_SHA,
        "bounds": [[-1.0, 0.0, -0.5], [1.0, 2.0, 0.5]],
        "dimensions": [2.0, 2.0, 1.0],
        "origin": [0.0, 0.0, 0.0],
        "unit": "meter",
        "up_axis": "y",
        "forward_convention": "-z",
        "mesh_instances": 1,
        "vertices": 12,
        "triangles": 8,
        "materials": ["M_Tombs_03"],
        "images": [],
        "source_graph": None,
    }


def write_orpvlt1_model(vault: Path, model_path: Path, payload: bytes) -> None:
    vault_id = "a" * 32
    pack_id = "b" * 32
    storage_root = vault / ".forge-storage"
    packs = storage_root / "packs"
    packs.mkdir(parents=True, exist_ok=True)
    (storage_root / "root.v1.json").write_bytes(migration.encoded({"schema": 1, "vault_id": vault_id}))
    (packs / (pack_id + ".pack")).write_bytes(payload)
    model_path.parent.mkdir(parents=True, exist_ok=True)
    descriptor = {
        "schema": 1,
        "vault_id": vault_id,
        "bytes": len(payload),
        "sha256": migration.sha256_bytes(payload),
        "segments": [{
            "pack": pack_id,
            "offset": 0,
            "stored_bytes": len(payload),
            "bytes": len(payload),
            "sha256": migration.sha256_bytes(payload),
            "codec": "raw",
        }],
    }
    model_path.write_bytes(migration.VAULT_MAGIC + json.dumps(descriptor, separators=(",", ":")).encode("utf-8"))


def png_fixture(color: tuple[int, int, int, int]) -> bytes:
    def chunk(name: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data) & 0xFFFFFFFF)
    scanline = b"\0" + bytes(color) * 4
    raw = scanline * 4
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 4, 4, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


class SyntheticWorkspace:
    """Minimal isolated Vault and receipt closure for prepare/verify tests."""

    def __init__(self):
        self._temporary = tempfile.TemporaryDirectory()
        self.root = Path(self._temporary.name) / "repo"
        self.repo_build = self.root / ".build"
        self.work_root = self.repo_build / "asset-conversion"
        self.evidence_root = self.repo_build / "tmp" / "tomb03-fixture"
        self.vault = self.root / "OpenRPG_AssetVault"
        for path in (self.work_root, self.evidence_root, self.vault / "metadata", self.vault / "packs" / "variant",
                     self.vault / "models", self.vault / "originals" / "synthetic" / "evidence"):
            path.mkdir(parents=True, exist_ok=True)
        storage_script = self.root / "scripts/assets/vault_storage.py"
        storage_script.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(Path(__file__).with_name("vault_storage.py"), storage_script)
        shutil.copyfile(Path.home() / ".codex/skills/openrpg-import-assets/scripts/glb_inspect.py",
                        storage_script.with_name("glb_inspect.py"))
        for name in ("prepare_consolidated_owner_model_migration.py",
                     "consolidated_owner_model_migration_publisher.py"):
            shutil.copyfile(Path(__file__).with_name(name), storage_script.with_name(name))
        self.pack_id = "hivemind.modular-haunted-village.variant-synthetic"
        self.prefab_guid = "a" * 32
        self.fbx_guid = "b" * 32
        self.material_guid = "c" * 32
        self.shader_guid = "d" * 32
        self.base_guid = "e" * 32
        self.ormh_guid = "f" * 32
        self.normal_guid = "1" * 32
        self.retired_id = f"hivemind.modular-haunted-village.prefab-sm-tomb-03-{self.prefab_guid}"
        self.owner_id = f"{self.pack_id}.prefab-sm-tomb-03-{self.prefab_guid}"
        self.base_revision = "b" * 64
        self.source_archive_sha256 = "9" * 64
        self.pack_manifest_rel = "originals/synthetic/manifest.v1.json"
        self.source_closure_rel = "originals/synthetic/evidence/dependency-closure.v1.json"
        self.images, texture_source_hashes = self._make_images()
        self.old_model_path = self.vault / "models/old.glb"
        self.old_model_path.write_bytes(self._make_glb(()))
        self.old_model_sha256 = migration.sha256_file(self.old_model_path)
        self.candidate_path = self.evidence_root / "candidate.glb"
        self.candidate_path.write_bytes(self._make_glb(self.images))
        self.candidate_sha256 = migration.sha256_file(self.candidate_path)
        self.source_frame_candidate = self.evidence_root / "source-frame.glb"
        self.source_frame_candidate.write_bytes(b"synthetic source frame")
        self.source_frame_candidate_sha256 = migration.sha256_file(self.source_frame_candidate)
        self.measured = self._official_inspect(self.candidate_path)
        self.dependency_rows = self._make_source_dependencies(texture_source_hashes)
        self.source_extraction_path = self.evidence_root / "source-extraction.v1.json"
        self.inventory_path = self.evidence_root / "inventory.json"
        self.inventory_path.write_text("synthetic pinned source inventory\n", encoding="utf-8")
        self.source_extraction = {
            "schema": migration.SOURCE_EXTRACTION_SCHEMA,
            "archive": {"path": "synthetic-source.unitypackage", "sha256": self.source_archive_sha256,
                        "expected_sha256": self.source_archive_sha256, "bytes": 1234},
            "inventory_report": {"path": str(self.inventory_path),
                                 "sha256": migration.sha256_file(self.inventory_path)},
            "sources": self.dependency_rows,
        }
        self.source_extraction_path.write_bytes(migration.encoded(self.source_extraction))
        self.source_binding_path = self.evidence_root / "source-binding.json"
        self.source_binding = self._make_source_binding(texture_source_hashes)
        self.source_binding_path.write_bytes(migration.encoded(self.source_binding))
        self.package_manifest_path, self.source_closure_path = self._make_package_manifest()
        self.original_detail = self._make_original_detail()
        self.card = self._make_card()
        self.profile = self._make_profile()
        self._write_active_snapshot()
        self.plan = self._make_plan()
        self.registry_path = self.vault / "metadata/asset-import-registry.v1.json"
        self.registry_before = self.registry_path.read_bytes()

    def _write_asset_triplet(self, guid, package_path, roles, asset_bytes):
        target = self.work_root / "synthetic-source" / guid
        target.mkdir(parents=True, exist_ok=True)
        asset = target / "asset"
        meta = target / "asset.meta"
        pathname = target / "pathname"
        asset.write_bytes(asset_bytes)
        meta.write_text(f"fileFormatVersion: 2\nguid: {guid}\n", encoding="utf-8")
        pathname.write_bytes(package_path.encode("utf-8") + b"\n00")
        files = {}
        for name, path in (("asset", asset), ("asset.meta", meta), ("pathname", pathname)):
            files[name] = {"path": str(path), "bytes": path.stat().st_size, "sha256": migration.sha256_file(path)}
        row = {"guid": guid, "path": package_path, "package_path": package_path,
               "roles": [roles], "asset_sha256": files["asset"]["sha256"], "files": files}
        if roles.startswith("_"):
            row["meta_sha256"] = files["asset.meta"]["sha256"]
        return row

    def _make_images(self):
        self.texture_pngs = {
            "base": png_fixture((180, 90, 45, 255)),
            "ormh": png_fixture((0, 128, 255, 255)),
            "normal": png_fixture((128, 128, 255, 255)),
            "normal_transcoded": png_fixture((129, 128, 255, 255)),
        }
        source_hashes = {key: migration.sha256_bytes(self.texture_pngs[key])
                         for key in ("base", "ormh", "normal")}
        self.transcoded_normal_sha256 = migration.sha256_bytes(self.texture_pngs["normal_transcoded"])
        images = []
        for name, data in (("normal-transcoded", self.texture_pngs["normal_transcoded"]),
                           ("ormh", self.texture_pngs["ormh"]), ("base", self.texture_pngs["base"])):
            images.append({"name": name, "mime_type": "image/png", "bytes": len(data),
                           "dimensions_px": [4, 4], "sha256": migration.sha256_bytes(data)})
        return images, source_hashes

    def _make_glb(self, images):
        binary = bytearray()
        views = []

        def append_view(data: bytes, target=None):
            while len(binary) % 4:
                binary.append(0)
            offset = len(binary)
            binary.extend(data)
            view = {"buffer": 0, "byteOffset": offset, "byteLength": len(data)}
            if target is not None:
                view["target"] = target
            views.append(view)
            return len(views) - 1

        positions = [(-1, 0, -0.5), (1, 0, -0.5), (1, 2, -0.5), (-1, 2, -0.5),
                     (-1, 0, 0.5), (1, 0, 0.5), (1, 2, 0.5), (-1, 2, 0.5),
                     (0, 0, -0.5), (0, 2, -0.5), (0, 0, 0.5), (0, 2, 0.5)]
        position_bytes = b"".join(struct.pack("<fff", *point) for point in positions)
        index_values = [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7,
                        0, 4, 5, 0, 5, 1, 3, 2, 6, 3, 6, 7]
        index_bytes = b"".join(struct.pack("<H", value) for value in index_values)
        position_view = append_view(position_bytes, 34962)
        index_view = append_view(index_bytes, 34963)
        image_bytes = {"normal-transcoded": self.texture_pngs["normal_transcoded"],
                       "ormh": self.texture_pngs["ormh"], "base": self.texture_pngs["base"]}
        image_views = [append_view(image_bytes[row["name"]]) for row in images]
        document = {
            "asset": {"version": "2.0", "generator": "OpenRPG synthetic migration fixture"},
            "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]}],
            "materials": [{"name": "M_Tombs_03", "pbrMetallicRoughness": {}}],
            "buffers": [{"byteLength": len(binary)}], "bufferViews": views,
            "accessors": [
                {"bufferView": position_view, "componentType": 5126, "count": len(positions), "type": "VEC3",
                 "min": [-1, 0, -0.5], "max": [1, 2, 0.5]},
                {"bufferView": index_view, "componentType": 5123, "count": len(index_values), "type": "SCALAR",
                 "min": [0], "max": [11]},
            ],
            "images": [{"name": row["name"], "mimeType": row["mime_type"], "bufferView": view}
                       for row, view in zip(images, image_views, strict=True)],
        }
        json_chunk = json.dumps(document, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
        json_chunk += b" " * ((-len(json_chunk)) % 4)
        binary.extend(b"\0" * ((-len(binary)) % 4))
        document["buffers"][0]["byteLength"] = len(binary)
        # The buffer length was embedded before the final GLB padding; rewrite
        # the JSON chunk once the final binary length is known.
        json_chunk = json.dumps(document, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
        json_chunk += b" " * ((-len(json_chunk)) % 4)
        total = 12 + 8 + len(json_chunk) + 8 + len(binary)
        return (struct.pack("<4sII", b"glTF", 2, total)
                + struct.pack("<I4s", len(json_chunk), b"JSON") + json_chunk
                + struct.pack("<I4s", len(binary), b"BIN\0") + bytes(binary))

    def _official_inspect(self, path):
        import importlib.util
        import os
        script = self.root / "scripts/assets/glb_inspect.py"
        spec = importlib.util.spec_from_file_location("synthetic_glb_inspect", script)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        keys = ("OPENRPG_FORGE_ROOT", "OPENRPG_ASSET_VAULT")
        prior = {key: os.environ.get(key) for key in keys}
        os.environ["OPENRPG_FORGE_ROOT"] = str(self.root)
        os.environ["OPENRPG_ASSET_VAULT"] = str(self.vault)
        try:
            return module.inspect(path)
        finally:
            for key, value in prior.items():
                if value is None:
                    os.environ.pop(key, None)
                else:
                    os.environ[key] = value

    def _make_source_dependencies(self, source_hashes):
        paths = {
            "prefab": "Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Prefabs/SM_Tomb_03.prefab",
            "fbx": "Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Meshes/Props/SM_Tomb_03.fbx",
            "material": "Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Materials/M_Tombs_03.mat",
            "base": "Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Textures/T_Tombs_03_BC.png",
            "ormh": "Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Textures/T_Tombs_03_ORM.png",
            "normal": "Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Textures/T_Tombs_03_N.png",
            "shader": "Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Shaders/S_BasicTextured.shadergraph",
        }
        material_text = """%%YAML 1.1
Material:
  m_Shader: {fileID: 1, guid: %s, type: 3}
  m_SavedProperties:
    m_TexEnvs:
    - _BaseMap:
        m_Texture: {fileID: 2800000, guid: %s, type: 3}
    - _ORMH:
        m_Texture: {fileID: 2800000, guid: %s, type: 3}
    - _NormalMap:
        m_Texture: {fileID: 2800000, guid: %s, type: 3}
""" % (self.shader_guid, self.base_guid, self.ormh_guid, self.normal_guid)
        data = {
            self.prefab_guid: (paths["prefab"], "HDRP prefab", b"synthetic prefab"),
            self.fbx_guid: (paths["fbx"], "HDRP FBX", b"synthetic fbx"),
            self.material_guid: (paths["material"], "HDRP material", material_text.encode()),
            self.base_guid: (paths["base"], "_BaseMap", self.texture_pngs["base"]),
            self.ormh_guid: (paths["ormh"], "_ORMH", self.texture_pngs["ormh"]),
            self.normal_guid: (paths["normal"], "_NormalMap", self.texture_pngs["normal"]),
            self.shader_guid: (paths["shader"], "S_BasicTextured graph", b"synthetic shadergraph"),
        }
        self.source_paths = paths
        rows = []
        for guid, (path, role, content) in data.items():
            rows.append(self._write_asset_triplet(guid, path, role, content))
        next(row for row in rows if row["guid"] == self.shader_guid)["path"] = None
        return rows

    def _make_source_binding(self, source_hashes):
        return {
            "schema": "openrpg.tomb03-pbr-source-binding.v1",
            "source_materials": {"hdrp": {
                "path": self.dependency_rows[2]["files"]["asset"]["path"], "sha256": self.dependency_rows[2]["files"]["asset"]["sha256"],
                "meta_guid": self.material_guid, "shader_guid": self.shader_guid,
                "properties": {"_BaseMap": {"guid": self.base_guid}, "_ORMH": {"guid": self.ormh_guid},
                               "_NormalMap": {"guid": self.normal_guid}},
            }},
        }

    def _make_package_manifest(self):
        originals = self.vault / "originals/synthetic"
        closure_path = originals / "evidence/dependency-closure.v1.json"
        closure_paths = []
        manifest_files = []
        for row in self.dependency_rows:
            closure_paths.extend((row["package_path"], row["package_path"] + ".meta"))
            for key, suffix in (("asset", ""), ("asset.meta", ".meta")):
                file = row["files"][key]
                manifest_files.append({"path": row["package_path"] + suffix,
                                       "bytes": file["bytes"], "sha256": file["sha256"],
                                       "role": "acquired-source-dependency"})
        closure = {"schema": "openrpg.haunted-village-acquired-dependency-closure.v1",
                   "archive_sha256": self.source_archive_sha256, "source_files": closure_paths}
        closure_path.write_bytes(migration.encoded(closure))
        manifest_files.append({"path": "evidence/dependency-closure.v1.json", "bytes": closure_path.stat().st_size,
                               "sha256": migration.sha256_file(closure_path), "role": "composed-evidence"})
        manifest = {"archive_sha256": self.source_archive_sha256, "files": manifest_files,
                    "private_only": True, "schema": 1}
        manifest_path = originals / "manifest.v1.json"
        manifest_path.write_bytes(migration.encoded(manifest))
        return manifest_path, closure_path

    def _make_original_detail(self):
        return {
            "id": self.retired_id, "source_guid": self.prefab_guid,
            "source_sha256": self.dependency_rows[0]["files"]["asset"]["sha256"],
            "source_asset_path": self.source_paths["prefab"],
            "source_archive_sha256": self.source_archive_sha256,
            "source_components": [{"mesh_guid": self.fbx_guid, "mesh_sha256": self.dependency_rows[1]["files"]["asset"]["sha256"],
                                   "mesh_name": "SM_Tomb_03_LOD0", "mesh_source": self.source_paths["fbx"]}],
            "source_materials": [{"guid": self.material_guid,
                                  "sha256": self.dependency_rows[2]["files"]["asset"]["sha256"],
                                  "shader_guid": self.shader_guid}],
            "evidence": {"package_manifest": "originals/synthetic/manifest.v1.json",
                         "package_manifest_sha256": migration.sha256_file(self.package_manifest_path),
                         "dependency_closure": "originals/synthetic/evidence/dependency-closure.v1.json"},
        }

    def _make_card(self):
        return {
            "id": self.owner_id,
            "descriptions": {
                "fr": "Pierre tombale statique avec deux vues Forge examinées et géométrie source conservée. Réserves : Studio et runtime non qualifiés.",
                "en": "Static tombstone with two reviewed Forge views and preserved source geometry. Reservations: Studio and runtime remain unqualified.",
            },
            "model_path": str(self.old_model_path), "model_sha256": self.old_model_sha256,
            "anchors": [], "missing": ["source_graph_studio_runtime_qualification"],
            "readiness": {"converted": True, "geometry_measured": True, "gltf_validated": True,
                          "metadata_ready": False, "studio_visible": False, "placement_qualified": False,
                          "runtime_qualified": False, "full_import": False},
            "consolidated_sources": [{"retired_id": self.retired_id, "original_detail": self.original_detail,
                                      "source_variation": {"kind": "converted_counterpart"}}],
            "consolidated_variants": [], "source_fbx": "Assets/URP/SM_Tomb_03.fbx",
            "source_prefab": "Assets/URP/SM_Tomb_03.prefab", "source_catalog": "catalog.json",
            "license": "LicenseRef-test", "private_only": True, "measurement": {},
        }

    def _make_profile(self):
        return {
            "external_id": self.owner_id,
            "descriptions": {
                "fr": "Pierre tombale statique avec deux vues Forge examinées et géométrie source conservée. Réserves : Studio et runtime non qualifiés.",
                "en": "Static tombstone with two reviewed Forge views and preserved source geometry. Reservations: Studio and runtime remain unqualified.",
            },
            "model_content_sha256": self.old_model_sha256,
            "dependency_closure_sha256": self.old_model_sha256,
            "geometry": {"bounds": {}, "dimensions_meters": {}, "source_origin_meters": {},
                         "meters_per_unit": 1, "up_axis": "y", "forward_axis": "-z",
                         "pivot_class": "source-origin-preserved"},
            "technical": {}, "evidence": [{"field": "geometry", "detail": self.old_model_sha256}],
        }

    def _write_active_snapshot(self):
        self.details_path = self.vault / "packs/variant/details.v1.json"
        self.profiles_path = self.vault / "packs/variant/profiles.v1.json"
        self.details = {"pack_id": self.pack_id, "assets": [self.card], "duplicate_groups": []}
        self.profiles = {"profiles": [self.profile]}
        self.details_path.write_bytes(migration.encoded(self.details))
        self.profiles_path.write_bytes(migration.encoded(self.profiles))
        self.registry_path = self.vault / "metadata/asset-import-registry.v1.json"
        transaction = "0" * 32
        entry = {"revision": self.base_revision, "path": "packs/variant",
                 "files": {"details.v1.json": migration.sha256_file(self.details_path),
                           "profiles.v1.json": migration.sha256_file(self.profiles_path)},
                 "transaction": transaction, "history": []}
        self.registry = {"schema_version": 1, "packs": {self.pack_id: entry}}
        history = self.vault / "metadata/asset-import-history"
        history.mkdir(parents=True, exist_ok=True)
        (history / (transaction + ".json")).write_bytes(migration.encoded({
            "schema_version": 1, "operation": "apply", "pack_id": self.pack_id,
            "previous": None, "next": entry, "state": "committed"}))
        self._write_registry()

    def _write_registry(self):
        self.registry_path.write_bytes(migration.encoded(self.registry))

    def store_old_model_as_orpvlt1(self):
        payload = self.old_model_path.read_bytes()
        assert migration.sha256_bytes(payload) == self.old_model_sha256
        write_orpvlt1_model(self.vault, self.old_model_path, payload)

    def configure_lod1(self):
        frame = migration.read_json(self.frame_path)
        frame_asset = frame["assets"][0]
        lod1_candidate = self.evidence_root / "source-frame-lod1.glb"
        lod1_candidate.write_bytes(b"synthetic LOD1 source frame")
        lod1_sha = migration.sha256_file(lod1_candidate)
        frame_asset["lods"].append({"lod": 1, "candidate": str(lod1_candidate),
                                    "candidate_sha256": lod1_sha,
                                    "source_mesh_name": "SM_Tomb_03_LOD1"})
        self.frame_path.write_bytes(migration.encoded(frame))
        self.original_detail["source_components"][0]["mesh_name"] = "SM_Tomb_03_LOD1"
        self.card["consolidated_sources"][0]["original_detail"] = self.original_detail
        receipt = migration.read_json(self.conversion_receipt_path)
        asset = receipt["asset"]
        asset["variant"] = "HDRP LOD1"
        asset["source_frame_candidate"] = str(lod1_candidate)
        asset["source_frame_candidate_sha256"] = lod1_sha
        asset["source_material"] = {"guid": self.material_guid,
                                    "sha256": self.original_detail["source_materials"][0]["sha256"]}
        receipt.pop("source_graph_evidence", None)
        receipt["output_candidate"].pop("normal_png_sha256", None)
        base_sha = self.dependency_rows[3]["files"]["asset"]["sha256"]
        ormh_sha = self.dependency_rows[4]["files"]["asset"]["sha256"]
        normal_sha = self.dependency_rows[5]["files"]["asset"]["sha256"]
        receipt["dependency_equivalence"] = {
            "verified": True,
            "normal": {"texture_guid": self.normal_guid, "source_png_sha256": normal_sha},
            "base_map_source_png_sha256": base_sha,
            "ormh_source_png_sha256": ormh_sha,
            "material_bindings": {"normal_image_index": 0, "ormh_image_index": 1,
                                  "base_map_image_index": 2},
        }
        receipt["normal_transcode"] = {
            "same_transcoded_normal_image_as_lod0": True,
            "output_png_sha256": self.transcoded_normal_sha256,
        }
        receipt["asset"]["source_frame_receipt_sha256"] = migration.sha256_file(self.frame_path)
        self.conversion_receipt_path.write_bytes(migration.encoded(receipt))
        self.plan["updates"][0]["lod"] = 1
        self.plan["updates"][0]["source_frame_receipt"]["sha256"] = migration.sha256_file(self.frame_path)
        self.plan["updates"][0]["conversion_receipt"]["sha256"] = migration.sha256_file(self.conversion_receipt_path)
        self.refresh_active_pins()

    def _make_plan(self):
        receipt_path = self.evidence_root / "conversion-receipt.json"
        frame_path = self.evidence_root / "source-frame.json"
        khronos_path = self.evidence_root / "khronos.json"
        inspection_path = self.evidence_root / "inspection.json"
        ref = lambda path: {"path": str(path), "sha256": migration.sha256_file(path)}
        self.khronos_path = khronos_path
        self.inspection_path = inspection_path
        self.conversion_receipt_path = receipt_path
        self.frame_path = frame_path
        self.khronos_path.write_bytes(migration.encoded({"issues": {"numErrors": 0, "numWarnings": 0}}))
        inspection = {"sha256": self.candidate_sha256, "bounds": self.measured["bounds"],
                      "dimensions": self.measured["dimensions"], "origin": self.measured["origin"],
                      "mesh_instances": 1, "vertices": 12, "triangles": 8,
                      "materials": ["M_Tombs_03"], "images": self.images,
                      "unit": "meter", "up_axis": "y", "forward_convention": "-z"}
        self.inspection_path.write_bytes(migration.encoded(inspection))
        frame = {"schema": "openrpg.haunted-village-hdrp-tombs-source-frame-mapping.v1",
                 "assets": [{"task_id": self.retired_id,
                             "source_prefab_and_fbx_review": {"prefab_guid": self.prefab_guid,
                                 "prefab_sha256": self.original_detail["source_sha256"],
                                 "fbx_guid": self.fbx_guid,
                                 "fbx_sha256": self.original_detail["source_components"][0]["mesh_sha256"]},
                             "lods": [{"lod": 0, "candidate": str(self.source_frame_candidate),
                                       "candidate_sha256": self.source_frame_candidate_sha256,
                                       "source_mesh_name": "SM_Tomb_03_LOD0"}]}]}
        frame_path.write_bytes(migration.encoded(frame))
        source_binding_ref = ref(self.source_binding_path)
        extraction_ref = ref(self.source_extraction_path)
        receipt = {
            "asset": {"name": "SM_Tomb_03", "variant": "HDRP LOD0",
                      "source_frame_task_id": self.retired_id,
                      "source_frame_candidate": str(self.source_frame_candidate),
                      "source_frame_candidate_sha256": self.source_frame_candidate_sha256,
                      "source_frame_receipt": str(frame_path), "source_frame_receipt_sha256": ref(frame_path)["sha256"]},
            "source_normal_import": {"texture_guid": self.normal_guid,
                                     "source_png_sha256": self.dependency_rows[5]["files"]["asset"]["sha256"]},
            "source_graph_evidence": {"material_guid": self.material_guid,
                                      "hdrp_material_sha256": self.original_detail["source_materials"][0]["sha256"],
                                      "shader_guid": self.shader_guid},
            "source_binding_report": source_binding_ref,
            "output_candidate": {"path": str(self.candidate_path), "sha256": self.candidate_sha256,
                                 "normal_png_sha256": self.transcoded_normal_sha256},
            "material_mapping": {
                "normal_before": {"image_index": 0,
                                  "source_png_sha256": self.dependency_rows[5]["files"]["asset"]["sha256"]},
                "normal_after": {"image_index": 0, "png_sha256": self.transcoded_normal_sha256},
                "metallic_roughness": {"image_index": 1,
                                        "source_png_sha256": self.dependency_rows[4]["files"]["asset"]["sha256"]},
                "occlusion": {"image_index": 1},
                "base_color": {"image_index": 2,
                               "source_png_sha256": self.dependency_rows[3]["files"]["asset"]["sha256"]},
            },
            "validation": {
                "khronos": {"errors": 0, "warnings": 0, "report": str(khronos_path),
                            "report_sha256": ref(khronos_path)["sha256"]},
                "official_glb_inspect": {"report": str(inspection_path),
                    "report_sha256": ref(inspection_path)["sha256"], "sha256": self.candidate_sha256,
                    "dimensions_m": self.measured["dimensions"], "mesh_instances": 1,
                    "vertices": 12, "triangles": 8, "materials": ["M_Tombs_03"], "images": self.images},
            },
        }
        receipt_path.write_bytes(migration.encoded(receipt))
        ref(self.source_extraction_path)
        return {
            "schema": migration.PLAN_SCHEMA, "pack_id": self.pack_id,
            "base_revision": self.base_revision,
            "registry_sha256": migration.sha256_file(self.registry_path),
            "details_sha256": migration.sha256_file(self.details_path),
            "profiles_sha256": migration.sha256_file(self.profiles_path),
            "updates": [{
                "owner_id": self.owner_id, "retired_alias_id": self.retired_id,
                "source_frame_task_id": self.retired_id, "lod": 0,
                "expected_old_model_path": str(self.old_model_path),
                "expected_old_model_sha256": self.old_model_sha256,
                "candidate_model_path": str(self.candidate_path), "candidate_model_sha256": self.candidate_sha256,
                "conversion_receipt": ref(receipt_path), "source_frame_receipt": ref(frame_path),
                "khronos_report": ref(khronos_path), "inspection_report": ref(inspection_path),
                "source_binding_report": source_binding_ref, "source_extraction_receipt": extraction_ref,
            }],
        }

    def inspector(self, path):
        path = Path(path)
        with path.open("rb") as stream:
            header = stream.read(8)
        if header == migration.VAULT_MAGIC:
            storage = migration._official_vault_storage(self.root)
            digest = storage.digest(self.vault, path)
        else:
            digest = migration.sha256_file(path)
        if digest not in (self.candidate_sha256, self.old_model_sha256):
            raise ValueError("synthetic inspector received an unpinned file")
        return self._official_inspect(path)

    def refresh_active_pins(self):
        self.details_path.write_bytes(migration.encoded(self.details))
        self.profiles_path.write_bytes(migration.encoded(self.profiles))
        entry = self.registry["packs"][self.pack_id]
        entry["files"]["details.v1.json"] = migration.sha256_file(self.details_path)
        entry["files"]["profiles.v1.json"] = migration.sha256_file(self.profiles_path)
        self._write_registry()
        self.plan["registry_sha256"] = migration.sha256_file(self.registry_path)
        self.plan["details_sha256"] = migration.sha256_file(self.details_path)
        self.plan["profiles_sha256"] = migration.sha256_file(self.profiles_path)

    def close(self):
        self._temporary.cleanup()


class PreparedOwnerMigrationTests(unittest.TestCase):
    def workspace(self):
        fixture = SyntheticWorkspace()
        self.addCleanup(fixture.close)
        return fixture

    def prepare(self, fixture, name="prepared-stage", inspector=None):
        return migration.prepare_stage(
            fixture.vault, fixture.plan, fixture.work_root, name,
            inspector=inspector or fixture.inspector, repo_root=fixture.root,
        )

    def attach_offline_blender_review(self, fixture):
        base_plan_path = fixture.evidence_root / "input-plan-base.v2.json"
        base_plan_path.write_bytes(migration.encoded(fixture.plan))
        base_plan_sha = migration.sha256_file(base_plan_path)
        reviewed_stage, reviewed = self.prepare(fixture, name="reviewed-r2-stage")
        stage_manifest = migration.read_json(reviewed_stage / "migration.json")
        manifest_sha = migration.sha256_file(reviewed_stage / "migration.json")
        details_sha = migration.sha256_file(reviewed_stage / "details.v1.json")
        profiles_sha = migration.sha256_file(reviewed_stage / "profiles.v1.json")
        prepared_receipt_path = fixture.evidence_root / "reviewed-r2-prepared-receipt.v2.json"
        prepared_receipt_path.write_bytes(migration.encoded({
            "schema": "openrpg.consolidated-owner-model-migration-local-proof.v2",
            "status": "passed_prepared_only",
            "stage": {
                "path": str(reviewed_stage), "manifest_sha256": manifest_sha,
                "details_sha256": details_sha, "profiles_sha256": profiles_sha,
                "new_revision": reviewed["new_revision"],
            },
        }))
        update = fixture.plan["updates"][0]
        render_path = fixture.evidence_root / f"offline-blender-lod{update['lod']}.png"
        render_path.write_bytes(fixture.texture_pngs["base"])
        render_sha = migration.sha256_file(render_path)
        review = {
            "schema": migration.OFFLINE_GLB_REVIEW_SCHEMA,
            "status": migration.OFFLINE_GLB_REVIEW_STATUS,
            "reviewer": "synthetic-independent-reviewer",
            "scope": "Independent read-only offline GLB inspection. No Vault mutation and no Studio/runtime qualification.",
            "stage": {
                "path": str(reviewed_stage),
                "prepared_receipt": str(prepared_receipt_path),
                "prepared_receipt_sha256": migration.sha256_file(prepared_receipt_path),
                "prepared_status": "passed_prepared_only",
                "manifest_sha256": manifest_sha, "details_sha256": details_sha,
                "profiles_sha256": profiles_sha, "input_plan_sha256": base_plan_sha,
                "base_revision": fixture.plan["base_revision"],
                "candidate_revision": reviewed["new_revision"],
                "publication_attempted": False, "vault_modified": False,
                "semantic_index": "not_updated; a full active-catalog hybrid coverage result is required for any later published revision",
            },
            "models": [{
                "lod": update["lod"], "file": f"models/{update['candidate_model_sha256']}.glb",
                "sha256": update["candidate_model_sha256"],
                "source_frame_sha256": fixture.source_frame_candidate_sha256,
                "independent_blender_render": {
                    "path": str(render_path), "sha256": render_sha, "blender": "5.2.1 LTS",
                    "observations": "Synthetic isolated render fixture; used only to test pinned notes.",
                },
            }],
            "metadata_and_scope": {
                "description_alignment": "The direct captures attached to this review are Blender renders; no Forge Studio view was observed.",
                "readiness": {
                    "studio_visible": False, "converted": True, "geometry_measured": True,
                    "gltf_validated": True, "full_import": False, "metadata_ready": False,
                    "placement_qualified": False, "runtime_qualified": False,
                },
                "claims_not_established": [
                    "Studio visibility", "placement and anchors", "runtime behavior",
                    "full import/product qualification",
                ],
            },
        }
        review_path = fixture.evidence_root / "offline-glb-review.v1.json"
        review_path.write_bytes(migration.encoded(review))
        fixture.plan["offline_glb_review"] = {
            "receipt": {"path": str(review_path), "sha256": migration.sha256_file(review_path)},
            "reviewed_input_plan": {"path": str(base_plan_path), "sha256": base_plan_sha},
        }
        return reviewed_stage, review_path

    def test_replaces_model_pins_and_preserves_identity_and_qualification(self):
        snapshot = synthetic_snapshot()
        card_before = copy.deepcopy(snapshot["details"]["assets"][0])
        plan = synthetic_plan()
        details, profiles, operations, revision = migration._update_documents(
            snapshot, plan, [(plan["updates"][0], synthetic_measurement(), {"test": "pinned"})]
        )

        card = details["assets"][0]
        profile = profiles["profiles"][0]
        self.assertEqual(card["id"], OWNER)
        self.assertEqual(card["model_sha256"], NEW_SHA)
        self.assertEqual(profile["model_content_sha256"], NEW_SHA)
        self.assertEqual(profile["dependency_closure_sha256"], NEW_SHA)
        for field in ("consolidated_sources", "consolidated_variants", "source_fbx", "source_prefab",
                      "source_catalog", "license", "private_only"):
            self.assertEqual(card.get(field), card_before.get(field))
        self.assertEqual(card["missing"], card_before["missing"])
        for field in migration.NOT_STUDIO_QUALIFIED:
            self.assertIs(card["readiness"][field], False)
        self.assertIs(card["readiness"]["metadata_ready"], False)
        self.assertEqual(card["measurement"], synthetic_measurement())
        self.assertEqual(details["assets"][0]["bounds_center_meters"], [0.0, 1.0, 0.0])
        self.assertEqual(revision, migration.sha256_bytes(migration.encoded({"profiles": profiles, "details": details})))
        self.assertEqual(operations[0]["alias_sha256"]["consolidated_sources"], migration.canonical_sha256(card_before["consolidated_sources"]))

    def test_rejects_migration_that_would_overwrite_existing_qualification(self):
        snapshot = synthetic_snapshot()
        snapshot["details"]["assets"][0]["readiness"]["runtime_qualified"] = True
        plan = synthetic_plan()
        with self.assertRaisesRegex(ValueError, "already qualified field"):
            migration._update_documents(snapshot, plan, [(plan["updates"][0], synthetic_measurement(), {})])

    def test_rejects_stale_active_owner_pin(self):
        snapshot = synthetic_snapshot()
        plan = synthetic_plan()
        plan["updates"][0]["expected_old_model_sha256"] = "3" * 64
        with self.assertRaisesRegex(ValueError, "owner model pin changed"):
            migration._update_documents(snapshot, plan, [(plan["updates"][0], synthetic_measurement(), {})])

    def test_rejects_duplicate_owner_operation(self):
        snapshot = synthetic_snapshot()
        plan = synthetic_plan()
        update = plan["updates"][0]
        with self.assertRaisesRegex(ValueError, "duplicate owner model migration"):
            migration._update_documents(snapshot, plan, [
                (update, synthetic_measurement(), {}), (update, synthetic_measurement(), {})
            ])

    def test_prepare_and_verify_are_atomic_and_do_not_mutate_registry(self):
        fixture = self.workspace()
        registry_before = fixture.registry_path.read_bytes()
        stage, result = self.prepare(fixture)
        self.assertEqual(result["status"], "passed_prepared_only")
        self.assertEqual(stage.name, "prepared-stage")
        self.assertEqual(migration.read_json(stage / "migration.json")["schema"], migration.SCHEMA)
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)
        self.assertFalse(any(path.name.startswith(".prepared-stage.tmp-") for path in fixture.work_root.iterdir()))
        self.assertEqual(migration.verify_stage(fixture.vault, fixture.plan, stage,
                         inspector=fixture.inspector, repo_root=fixture.root)["status"], "passed_prepared_only")

    def test_offline_blender_review_rewrites_claim_and_preserves_qualification(self):
        fixture = self.workspace()
        registry_before = fixture.registry_path.read_bytes()
        reviewed_stage, review_path = self.attach_offline_blender_review(fixture)
        reviewed_stage_hashes = {
            name: migration.sha256_file(reviewed_stage / name)
            for name in ("migration.json", "details.v1.json", "profiles.v1.json")
        }
        stage, result = self.prepare(fixture, name="offline-review-r3-stage")
        self.assertEqual(result["status"], "passed_prepared_only")
        details = migration.read_json(stage / "details.v1.json")["assets"][0]
        profile = migration.read_json(stage / "profiles.v1.json")["profiles"][0]
        for document in (details, profile):
            self.assertIn("offline Blender 5.2.1", document["descriptions"]["en"])
            self.assertIn("hors ligne Blender 5.2.1", document["descriptions"]["fr"])
            self.assertIn("No Forge Studio view was observed", document["descriptions"]["en"])
            self.assertIn("Aucune vue Forge Studio n'a été observée", document["descriptions"]["fr"])
            self.assertNotIn("two reviewed Forge views", document["descriptions"]["en"])
            self.assertNotIn("deux vues Forge examinées", document["descriptions"]["fr"])
        for field in ("studio_visible", "metadata_ready", "placement_qualified", "runtime_qualified", "full_import"):
            self.assertIs(details["readiness"][field], False)
        manifest = migration.read_json(stage / "migration.json")
        note = manifest["owner_model_migrations"][0]["evidence"]["offline_blender_visual_review"]
        self.assertEqual(note["receipt"]["path"], str(review_path))
        self.assertEqual(note["receipt"]["sha256"], migration.sha256_file(review_path))
        self.assertEqual(note["render"]["sha256"], migration.read_json(review_path)["models"][0]["independent_blender_render"]["sha256"])
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)
        self.assertEqual({name: migration.sha256_file(reviewed_stage / name) for name in reviewed_stage_hashes}, reviewed_stage_hashes)
        self.assertEqual(migration.verify_stage(fixture.vault, fixture.plan, stage,
                         inspector=fixture.inspector, repo_root=fixture.root)["status"], "passed_prepared_only")

    def test_offline_blender_review_rejects_mismatched_model_and_qualification_claim(self):
        for defect, message in (("model", "does not bind the exact LOD candidate"),
                                ("qualification", "must keep studio_visible false")):
            with self.subTest(defect=defect):
                fixture = self.workspace()
                _, review_path = self.attach_offline_blender_review(fixture)
                review = migration.read_json(review_path)
                if defect == "model":
                    review["models"][0]["sha256"] = "0" * 64
                else:
                    review["metadata_and_scope"]["readiness"]["studio_visible"] = True
                review_path.write_bytes(migration.encoded(review))
                fixture.plan["offline_glb_review"]["receipt"]["sha256"] = migration.sha256_file(review_path)
                registry_before = fixture.registry_path.read_bytes()
                with self.assertRaisesRegex(ValueError, message):
                    self.prepare(fixture, name="invalid-offline-review-stage")
                self.assertFalse((fixture.work_root / "invalid-offline-review-stage").exists())
                self.assertEqual(fixture.registry_path.read_bytes(), registry_before)
                fixture.close()

    def test_verify_rejects_offline_blender_review_receipt_change(self):
        fixture = self.workspace()
        _, review_path = self.attach_offline_blender_review(fixture)
        stage, _ = self.prepare(fixture, name="offline-review-stage")
        review = migration.read_json(review_path)
        review["models"][0]["independent_blender_render"]["observations"] = "Changed after preparation."
        review_path.write_bytes(migration.encoded(review))
        registry_before = fixture.registry_path.read_bytes()
        with self.assertRaisesRegex(ValueError, "offline GLB review receipt hash differs"):
            migration.verify_stage(fixture.vault, fixture.plan, stage,
                                   inspector=fixture.inspector, repo_root=fixture.root)
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

    def test_prepare_failure_cleans_temporary_stage(self):
        fixture = self.workspace()
        registry_before = fixture.registry_path.read_bytes()
        calls = 0

        def fail_during_reopen(path):
            nonlocal calls
            calls += 1
            if calls == 4:
                raise RuntimeError("synthetic stage reopen failure")
            return fixture.inspector(path)

        with self.assertRaisesRegex(RuntimeError, "stage reopen failure"):
            self.prepare(fixture, inspector=fail_during_reopen)
        self.assertFalse((fixture.work_root / "prepared-stage").exists())
        self.assertFalse(any(path.name.startswith(".prepared-stage.tmp-") for path in fixture.work_root.iterdir()))
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

    def test_prepare_failure_after_atomic_promotion_removes_new_stage(self):
        fixture = self.workspace()
        registry_before = fixture.registry_path.read_bytes()
        calls = 0

        def fail_after_promotion_reopen(path):
            nonlocal calls
            calls += 1
            if calls == 6:
                self.assertTrue((fixture.work_root / "prepared-stage").is_dir())
                raise RuntimeError("synthetic post-promotion reopen failure")
            return fixture.inspector(path)

        with self.assertRaisesRegex(RuntimeError, "post-promotion reopen failure"):
            self.prepare(fixture, inspector=fail_after_promotion_reopen)
        self.assertFalse((fixture.work_root / "prepared-stage").exists())
        self.assertFalse(any(path.name.startswith(".prepared-stage.tmp-") for path in fixture.work_root.iterdir()))
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

    def test_prepare_verify_supports_lod1_dependency_equivalence(self):
        fixture = self.workspace()
        fixture.configure_lod1()
        registry_before = fixture.registry_path.read_bytes()
        stage, result = self.prepare(fixture, name="lod1-stage")
        self.assertEqual(result["status"], "passed_prepared_only")
        self.assertEqual(result["owner_model_migrations"], 1)
        verified = migration.verify_stage(fixture.vault, fixture.plan, stage,
                                          inspector=fixture.inspector, repo_root=fixture.root)
        self.assertEqual(verified["status"], "passed_prepared_only")
        migration_record = migration.read_json(stage / "migration.json")["owner_model_migrations"][0]
        self.assertEqual(migration_record["lod"], 1)
        self.assertEqual(migration_record["evidence"]["source_texture_closure"]["texture_image_sha256_by_index"], {
            "0": fixture.transcoded_normal_sha256,
            "1": fixture.dependency_rows[4]["files"]["asset"]["sha256"],
            "2": fixture.dependency_rows[3]["files"]["asset"]["sha256"],
        })
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

    def test_prepare_verify_reads_previous_orpvlt1_model_logical_digest(self):
        fixture = self.workspace()
        fixture.store_old_model_as_orpvlt1()
        registry_before = fixture.registry_path.read_bytes()
        stage, result = self.prepare(fixture, name="orpvlt1-stage")
        self.assertEqual(result["status"], "passed_prepared_only")
        readback = migration.read_json(stage / "migration.json")["owner_model_migrations"][0]["evidence"]["previous_model_readback"]
        self.assertEqual(readback["storage_format"], "ORPVLT1")
        self.assertEqual(readback["logical_sha256"], fixture.old_model_sha256)
        self.assertEqual(readback["official_inspector_sha256"], fixture.old_model_sha256)
        self.assertNotEqual(readback["physical_sha256"], fixture.old_model_sha256)
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

    def test_existing_normalized_orpvlt1_candidate_is_checked_by_logical_hash(self):
        with tempfile.TemporaryDirectory() as temporary:
            vault = Path(temporary) / "vault"
            vault.mkdir()
            payload = b"synthetic existing normalized GLB bytes"
            candidate_sha = migration.sha256_bytes(payload)
            target = vault / "normalized/models" / (candidate_sha + ".glb")
            write_orpvlt1_model(vault, target, payload)
            snapshot = synthetic_snapshot()
            snapshot["vault"] = vault
            plan = synthetic_plan()
            plan["updates"][0]["candidate_model_sha256"] = candidate_sha
            measured = synthetic_measurement()
            measured["sha256"] = candidate_sha
            details, _, _, _ = migration._update_documents(
                snapshot, plan, [(plan["updates"][0], measured, {})], repo_root=Path(__file__).resolve().parents[2]
            )
            self.assertEqual(details["assets"][0]["model_path"], str(target))

            write_orpvlt1_model(vault, target, b"different logical model bytes")
            with self.assertRaisesRegex(ValueError, "content-addressed target path already contains different bytes"):
                migration._update_documents(
                    snapshot, plan, [(plan["updates"][0], measured, {})], repo_root=Path(__file__).resolve().parents[2]
                )

    def test_prepare_does_not_overwrite_existing_stage(self):
        fixture = self.workspace()
        existing = fixture.work_root / "prepared-stage"
        existing.mkdir()
        sentinel = existing / "owner-data.txt"
        sentinel.write_text("keep", encoding="utf-8")
        registry_before = fixture.registry_path.read_bytes()
        with self.assertRaises(FileExistsError):
            self.prepare(fixture)
        self.assertEqual(sentinel.read_text(encoding="utf-8"), "keep")
        self.assertFalse(any(path.name.startswith(".prepared-stage.tmp-") for path in fixture.work_root.iterdir()))
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

    def test_prepare_rejects_candidate_with_missing_or_false_images(self):
        for defect in ("missing", "false"):
            with self.subTest(defect=defect):
                fixture = self.workspace()
                registry_before = fixture.registry_path.read_bytes()

                def defective_inspector(path):
                    result = fixture.inspector(path)
                    if result["sha256"] == fixture.candidate_sha256:
                        if defect == "missing":
                            result["images"].pop()
                        else:
                            result["images"][1]["sha256"] = "0" * 64
                    return result

                with self.assertRaisesRegex(ValueError, "image|texture"):
                    self.prepare(fixture, name="bad-image-stage", inspector=defective_inspector)
                self.assertFalse((fixture.work_root / "bad-image-stage").exists())
                self.assertFalse(any(path.name.startswith(".bad-image-stage.tmp-") for path in fixture.work_root.iterdir()))
                self.assertEqual(fixture.registry_path.read_bytes(), registry_before)
                fixture.close()

    def test_prepare_rejects_stale_owner_pin_and_alias_mismatch(self):
        fixture = self.workspace()
        registry_before = fixture.registry_path.read_bytes()
        fixture.plan["updates"][0]["expected_old_model_sha256"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "previous active model logical pin changed"):
            self.prepare(fixture, name="bad-pin-stage")
        self.assertFalse((fixture.work_root / "bad-pin-stage").exists())
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

        fixture.plan["updates"][0]["expected_old_model_sha256"] = fixture.old_model_sha256
        fixture.card["consolidated_sources"][0]["original_detail"]["source_components"][0]["mesh_name"] = "wrong-mesh"
        fixture.refresh_active_pins()
        registry_after_repin = fixture.registry_path.read_bytes()
        with self.assertRaisesRegex(ValueError, "source-frame prefab/FBX/LOD does not match preserved alias"):
            self.prepare(fixture, name="bad-alias-stage")
        self.assertFalse((fixture.work_root / "bad-alias-stage").exists())
        self.assertEqual(fixture.registry_path.read_bytes(), registry_after_repin)

    def test_prepare_rejects_source_frame_candidate_physical_hash_mismatch(self):
        fixture = self.workspace()
        registry_before = fixture.registry_path.read_bytes()
        fixture.source_frame_candidate.write_bytes(b"tampered source-frame candidate")
        with self.assertRaisesRegex(ValueError, "source-frame candidate physical hash"):
            self.prepare(fixture, name="bad-source-frame-stage")
        self.assertFalse((fixture.work_root / "bad-source-frame-stage").exists())
        self.assertFalse(any(path.name.startswith(".bad-source-frame-stage.tmp-") for path in fixture.work_root.iterdir()))
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

    def test_verify_rejects_incomplete_or_alias_tampered_stage_without_vault_write(self):
        fixture = self.workspace()
        stage, _ = self.prepare(fixture)
        registry_before = fixture.registry_path.read_bytes()
        model = stage / "models" / (fixture.candidate_sha256 + ".glb")
        model.unlink()
        with self.assertRaisesRegex(ValueError, "model set is incomplete"):
            migration.verify_stage(fixture.vault, fixture.plan, stage,
                                   inspector=fixture.inspector, repo_root=fixture.root)
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

        model.write_bytes(fixture.candidate_path.read_bytes())
        details_path = stage / "details.v1.json"
        staged_details = migration.read_json(details_path)
        staged_details["assets"][0]["consolidated_sources"][0]["retired_id"] = "forged-alias"
        details_path.write_bytes(migration.encoded(staged_details))
        with self.assertRaisesRegex(ValueError, "staged details differ"):
            migration.verify_stage(fixture.vault, fixture.plan, stage,
                                   inspector=fixture.inspector, repo_root=fixture.root)
        self.assertEqual(fixture.registry_path.read_bytes(), registry_before)

    def test_load_snapshot_rejects_duplicate_profile_ids(self):
        fixture = self.workspace()
        fixture.profiles["profiles"].append(copy.deepcopy(fixture.profile))
        fixture.profiles_path.write_bytes(migration.encoded(fixture.profiles))
        fixture.registry["packs"][fixture.pack_id]["files"]["profiles.v1.json"] = migration.sha256_file(fixture.profiles_path)
        fixture._write_registry()
        fixture.plan["registry_sha256"] = migration.sha256_file(fixture.registry_path)
        fixture.plan["profiles_sha256"] = migration.sha256_file(fixture.profiles_path)
        with self.assertRaisesRegex(ValueError, "identities are inconsistent"):
            migration._load_snapshot(fixture.vault, fixture.pack_id, fixture.plan)

    def test_official_image_table_requires_all_expected_hashes(self):
        fixture = self.workspace()
        expected = {0: fixture.transcoded_normal_sha256,
                    1: fixture.dependency_rows[4]["files"]["asset"]["sha256"],
                    2: fixture.dependency_rows[3]["files"]["asset"]["sha256"]}
        good = copy.deepcopy(fixture.images)
        migration._validate_image_tables(good, good, good, expected)
        missing = copy.deepcopy(good)
        missing.pop()
        with self.assertRaisesRegex(ValueError, "image list is incomplete"):
            migration._validate_image_tables(missing, good, good, expected)
        false_hash = copy.deepcopy(good)
        false_hash[1]["sha256"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "image hash differs"):
            migration._validate_image_tables(false_hash, good, good, expected)


if __name__ == "__main__":
    unittest.main()
