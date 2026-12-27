"""Bounded tests for the non-publishing coexistence preflight."""
import copy
import hashlib
import json
import tempfile
import unittest
from pathlib import Path

import coexistence_preflight as check


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def write(path, raw):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(raw)
    return sha(raw)


def encoded(value):
    return json.dumps(value, sort_keys=True).encode()


class FakeImporter:
    def __init__(self, owners, historical):
        self.owners = owners
        self.historical = historical

    @staticmethod
    def read(path, **_kwargs):
        return json.loads(Path(path).read_text(encoding="utf-8"))

    def registry(self, root):
        return self.read(root / "metadata/asset-import-registry.v1.json")

    def promotion_consolidated_index(self, _root):
        return self.owners, self.historical

    @staticmethod
    def source_support_identity_set(document):
        return {item["id"] for item in document["assets"]}


class CoexistencePreflightTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="coexistence-preflight-")
        self.addCleanup(self.temp.cleanup)
        root = Path(self.temp.name).absolute()
        self.vault, self.work = root / "vault", root / "work"
        self.vault.mkdir()
        self.work.mkdir()
        g = lambda c: c * 32
        source = {"pipeline": "HDRP", "prefab_guid": g("a"), "fbx_guid": g("b"),
                  "material_guid": g("c"), "shader_guid": g("d"), "license": "LicenseRef-Test"}
        for label in ("prefab", "fbx", "material"):
            path = self.work / (label + ".bin")
            source[label + "_path"] = str(path)
            source[label + "_sha256"] = write(path, label.encode())
        source["archive_sha256"] = write(self.vault / "originals/archive.bin", b"archive")
        write(self.vault / "originals/prefab.bin", b"prefab")
        self.owners, self.historical, lods = {}, {}, []
        for level in (0, 1):
            owner_id, retired = f"test.pack.urp-lod{level}", f"test.pack.old-hdrp-lod{level}"
            old_path = self.vault / f"models/old-{level}.glb"
            old_hash = write(old_path, f"old-{level}".encode())
            candidate = self.work / f"candidate-{level}.glb"
            new_hash = write(candidate, f"new-{level}".encode())
            comp = {"mesh_guid": source["fbx_guid"], "mesh_sha256": source["fbx_sha256"],
                    "mesh_fileid": 4300000 + level * 2, "mesh_name": f"mesh_LOD{level}",
                    "lod": {"level": level}}
            detail = {"id": retired, "source_guid": source["prefab_guid"],
                      "source_sha256": source["prefab_sha256"], "source_file": "originals/prefab.bin",
                      "source_archive": "originals/archive.bin", "source_archive_sha256": source["archive_sha256"],
                      "source_asset_path": "Assets/Pack/HDRP (Default)/prefab", "license": source["license"],
                      "source_components": [comp], "source_materials": [{"guid": source["material_guid"],
                      "sha256": source["material_sha256"], "shader_guid": source["shader_guid"]}]}
            self.owners[owner_id] = {"id": owner_id, "model_path": str(old_path), "model_sha256": old_hash,
                "license": source["license"], "source_prefab": "Assets/Pack/URP/prefab",
                "consolidated_sources": [{"retired_id": retired, "original_detail": detail,
                                          "source_variation": {"kind": "converted_counterpart"}}]}
            self.historical[retired] = owner_id
            lods.append({"level": level, "owner_id": owner_id, "retired_alias_id": retired,
                         "owner_model_path": str(old_path), "owner_model_sha256": old_hash,
                         "candidate_path": str(candidate), "candidate_sha256": new_hash,
                         "mesh_fileid": comp["mesh_fileid"], "mesh_name": comp["mesh_name"]})
        snapshot = self.vault / "metadata/revisions/test"
        details_hash = write(snapshot / "details.v1.json", encoded({"assets": list(self.owners.values())}))
        profiles_hash = write(snapshot / "profiles.v1.json", encoded({"profiles": []}))
        registry = {"packs": {"test.pack": {"revision": "revision-1", "path": "metadata/revisions/test",
                    "files": {"details.v1.json": details_hash, "profiles.v1.json": profiles_hash}}}}
        registry_hash = write(self.vault / "metadata/asset-import-registry.v1.json", encoded(registry))
        support = {"assets": [{"id": "test.pack.other"}]}
        support_hash = write(self.vault / "metadata/support/catalog.json", encoded(support))
        pointer = {"path": "metadata/support/catalog.json", "sha256": support_hash}
        pointer_hash = write(self.vault / "metadata/asset-source-support-registry.v1.json", encoded(pointer))
        self.api = FakeImporter(self.owners, self.historical)
        self.plan = {"schema": check.SCHEMA, "pack_id": "test.pack", "proposed_id": "test.pack.hdrp-new",
                     "owner_pack_id": "test.pack", "owner_pack_revision": "revision-1",
                     "registry_sha256": registry_hash, "source_support_registry_sha256": pointer_hash,
                     "source": source, "lods": lods}

    def test_read_only_success_keeps_unqualified_and_all_vault_bytes(self):
        before = {p.relative_to(self.vault): p.read_bytes() for p in self.vault.rglob("*") if p.is_file()}
        result = check.run(self.plan, self.vault, self.work, self.api)
        after = {p.relative_to(self.vault): p.read_bytes() for p in self.vault.rglob("*") if p.is_file()}
        self.assertEqual(before, after)
        self.assertEqual(result["status"], "READ_ONLY_PREFLIGHT_ONLY_NOT_PUBLISHED")
        self.assertFalse(result["qualified"])
        self.assertFalse(result["studio_qualified"])
        self.assertFalse(result["runtime_qualified"])
        self.assertEqual([x["level"] for x in result["lods"]], [0, 1])

    def test_candidate_changed_is_refused(self):
        Path(self.plan["lods"][0]["candidate_path"]).write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "candidate changed"):
            check.run(self.plan, self.vault, self.work, self.api)

    def test_registry_changed_is_refused(self):
        (self.vault / "metadata/asset-import-registry.v1.json").write_bytes(b"{}")
        with self.assertRaisesRegex(ValueError, "registry snapshot changed"):
            check.run(self.plan, self.vault, self.work, self.api)

    def test_duplicate_active_or_retired_or_support_id_is_refused(self):
        for active, historical, support in (({"test.pack.hdrp-new"}, {}, set()),
                                            (set(), {"test.pack.hdrp-new": "test.pack.owner"}, set()),
                                            (set(), {}, {"test.pack.hdrp-new"})):
            with self.subTest(active=active, historical=historical, support=support):
                with self.assertRaisesRegex(ValueError, "collides"):
                    check.validate_binding(self.plan, self.owners, historical, active, support)

    def test_wrong_owner_alias_is_refused(self):
        bad = dict(self.historical)
        bad[self.plan["lods"][0]["retired_alias_id"]] = self.plan["lods"][1]["owner_id"]
        with self.assertRaisesRegex(ValueError, "alias does not resolve"):
            check.validate_binding(self.plan, self.owners, bad, set(), set())

    def test_wrong_material_or_guid_is_refused(self):
        for key in ("prefab_guid", "material_sha256"):
            bad = copy.deepcopy(self.plan)
            bad["source"][key] = ("f" * 32) if key.endswith("guid") else ("f" * 64)
            with self.subTest(key=key), self.assertRaises(ValueError):
                check.validate_binding(bad, self.owners, self.historical, set(), set())

    def test_missing_or_duplicate_lod_is_refused(self):
        for lods in (self.plan["lods"][:1], [self.plan["lods"][0], self.plan["lods"][0]]):
            bad = copy.deepcopy(self.plan)
            bad["lods"] = lods
            with self.subTest(lods=lods), self.assertRaises(ValueError):
                check.validate_binding(bad, self.owners, self.historical, set(), set())

    def test_owner_and_retired_ids_cannot_overlap(self):
        bad = copy.deepcopy(self.plan)
        bad["lods"][0]["owner_id"] = bad["lods"][1]["retired_alias_id"]
        with self.assertRaisesRegex(ValueError, "identities overlap"):
            check.validate_binding(bad, self.owners, self.historical, set(), set())

    def test_malformed_alias_is_refused(self):
        owners = copy.deepcopy(self.owners)
        owners[self.plan["lods"][0]["owner_id"]]["consolidated_sources"] = [None]
        with self.assertRaisesRegex(ValueError, "malformed historical alias"):
            check.validate_binding(self.plan, owners, self.historical, set(), set())

    def test_modified_profiles_are_refused(self):
        (self.vault / "metadata/revisions/test/profiles.v1.json").write_bytes(b"{}")
        with self.assertRaisesRegex(ValueError, "owner snapshot pin changed"):
            check.run(self.plan, self.vault, self.work, self.api)

    def test_vault_paths_cannot_escape(self):
        with self.assertRaises(ValueError):
            check.vault_file(self.vault, str(self.work / "prefab.bin"))

    def test_owner_payload_and_source_change_are_refused(self):
        Path(self.plan["lods"][0]["owner_model_path"]).write_bytes(b"wrong")
        with self.assertRaisesRegex(ValueError, "owner logical model differs"):
            check.run(self.plan, self.vault, self.work, self.api)

    def test_changed_source_and_preserved_archive_are_refused(self):
        path = Path(self.plan["source"]["material_path"])
        path.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "source material changed"):
            check.run(self.plan, self.vault, self.work, self.api)
        path.write_bytes(b"material")
        (self.vault / "originals/archive.bin").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "preserved source differs"):
            check.run(self.plan, self.vault, self.work, self.api)

    def test_unrelated_owner_pack_is_refused(self):
        bad = copy.deepcopy(self.plan)
        bad["owner_pack_id"] = "test.pack.missing"
        with self.assertRaisesRegex(ValueError, "owner pack revision changed"):
            check.run(bad, self.vault, self.work, self.api)

    def test_work_root_cannot_be_vault(self):
        with self.assertRaisesRegex(ValueError, "work root must be outside"):
            check.run(self.plan, self.vault, self.vault, self.api)

    def test_outside_candidate_is_refused(self):
        with self.assertRaisesRegex(ValueError, "outside work root"):
            check.work_file(self.work, str(self.vault / "originals/prefab.bin"))


if __name__ == "__main__":
    unittest.main()
