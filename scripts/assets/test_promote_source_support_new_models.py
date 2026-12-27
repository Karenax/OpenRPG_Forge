"""Synthetic tests for source-support -> brand-new model card promotion."""
from __future__ import annotations

import copy
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import sys
import tempfile
import types
import unittest
from unittest import mock
import uuid

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import asset_import as model_import  # noqa: E402
import promote_source_support_new_models as promote_new  # noqa: E402
import source_support_import as support_import  # noqa: E402

WORK_ROOT = HERE.parents[1] / ".build" / "tmp"
PACK = "hivemind.modular-haunted-village"
LICENSE = "LicenseRef-Unity-Asset-Store-EULA"
BASE_ID = PACK + ".prefab-base-abc00000000000000000000000000001"
MOUNTAIN_C = PACK + ".prefab-sm-mountain-c-abc00000000003615645591284168090"
MOUNTAIN_C_LOD1 = MOUNTAIN_C + "-lod1"


def sha_bytes(raw):
    return hashlib.sha256(raw).hexdigest()


def canonical(value):
    return (json.dumps(value, indent=2, ensure_ascii=False, sort_keys=True) + "\n").encode("utf-8")


def write(path, raw):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(raw)
    return path


def glb(path, height=2.0):
    data = struct.pack("<9f", 0, 0, 0, 1, 0, 0, 0, height, 0)
    doc = {
        "asset": {"version": "2.0"},
        "buffers": [{"byteLength": len(data)}],
        "bufferViews": [{"buffer": 0, "byteLength": len(data)}],
        "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
        "nodes": [{"mesh": 0}],
        "scenes": [{"nodes": [0]}],
        "scene": 0,
    }
    text = json.dumps(doc).encode("utf-8")
    text += b" " * ((-len(text)) % 4)
    write(path, (
        struct.pack("<III", 0x46546C67, 2, 28 + len(text) + len(data))
        + struct.pack("<II", len(text), 0x4E4F534A)
        + text
        + struct.pack("<II", len(data), 0x004E4942)
        + data
    ))


def write_orpvlt1_model(vault, model_path, payload):
    """Replace a model with a valid ORPVLT1 logical envelope for the test Vault."""
    vault_id = "a" * 32
    pack_id = "b" * 32
    storage_root = vault / ".forge-storage"
    packs = storage_root / "packs"
    packs.mkdir(parents=True, exist_ok=True)
    write(storage_root / "root.v1.json", canonical({"schema": 1, "vault_id": vault_id}))
    write(packs / (pack_id + ".pack"), payload)
    descriptor = {
        "schema": 1,
        "vault_id": vault_id,
        "bytes": len(payload),
        "sha256": sha_bytes(payload),
        "segments": [{
            "pack": pack_id,
            "offset": 0,
            "stored_bytes": len(payload),
            "bytes": len(payload),
            "sha256": sha_bytes(payload),
            "codec": "raw",
        }],
    }
    write(model_path, b"ORPVLT1\n" + json.dumps(descriptor, separators=(",", ":")).encode("utf-8"))


class PromotionTests(unittest.TestCase):
    def setUp(self):
        WORK_ROOT.mkdir(parents=True, exist_ok=True)
        self.root = Path(tempfile.mkdtemp(prefix="source-support-new-models-", dir=str(WORK_ROOT)))
        root = self.root.resolve()
        def retain_unlinked(path, missing_ok=False):
            path = Path(path)
            if not path.resolve().is_relative_to(root):
                raise RuntimeError(f"Refus de retrait hors du test : {path}")
            if not path.exists():
                if missing_ok:
                    return
                raise FileNotFoundError(path)
            retained = root / "retained-locks"
            retained.mkdir(exist_ok=True)
            path.rename(retained / uuid.uuid4().hex)
        self.unlink_patch = mock.patch.object(Path, "unlink", retain_unlinked)
        self.unlink_patch.start()
        self.addCleanup(self.unlink_patch.stop)
        self.vault = self.root / "vault"
        (self.vault / "metadata").mkdir(parents=True)
        self._bootstrap_pack()
        self._bootstrap_support()

    def tearDown(self):
        os.environ.pop("OPENRPG_PROMOTION_JOURNAL", None)

    def test_refuses_alias_for_different_source_or_identity(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c", nested=True)
        changed = copy.deepcopy(card)
        changed["consolidated_sources"][0]["original_detail"]["source_sha256"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "cannot be safely preserved"):
            promote_new.preserved_source_aliases(changed)
        changed = copy.deepcopy(card)
        changed["consolidated_sources"][0]["retired_id"] += "-different"
        with self.assertRaisesRegex(ValueError, "cannot be safely preserved"):
            promote_new.preserved_source_aliases(changed)

    def test_refuses_missing_or_changed_nested_preview(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c", nested=True)
        original = card["consolidated_sources"][0]["original_detail"]
        preview = write(self.vault / "originals/nested-preview.png", b"original preview")
        original["preview"] = preview.relative_to(self.vault).as_posix()
        original["preview_sha256"] = sha_bytes(b"original preview")
        preview.write_bytes(b"changed preview")
        with self.assertRaisesRegex(ValueError, "nested preview"):
            promote_new.validate_source_card(self.vault, PACK, card, set(), {})

    def test_generic_reimport_cannot_discard_source_provenance(self):
        self._commit_single()
        state = promote_new.promote.current_pack(self.vault, PACK)
        details = copy.deepcopy(state["details"])
        registry = model_import.registry(self.vault)
        model_import.check_consolidated_cards(self.vault, PACK, details, registry)
        card = next(row for row in details["assets"] if row["id"] == MOUNTAIN_C)
        card.pop("source_support_provenance")
        with self.assertRaisesRegex(ValueError, "discard source-support provenance"):
            model_import.check_consolidated_cards(self.vault, PACK, details, registry)

    # ------------------------------------------------------------------ setup
    def _bootstrap_pack(self):
        base = self.vault / "fixtures/base.glb"
        glb(base)
        catalog = {
            "id": PACK,
            "license": LICENSE,
            "private_only": True,
            "assets": [
                {"id": BASE_ID, "name": "Synthetic base", "model": "base.glb",
                 "sha256": sha_bytes(base.read_bytes())},
            ],
        }
        annotations = {
            "schema_version": 1,
            "pack_id": PACK,
            "assets": {
                BASE_ID: {
                    "names": {"fr": "Base synthétique", "en": "Synthetic base"},
                    "descriptions": {
                        "fr": "Modèle synthétique minimal utilisé comme base du pack de test.",
                        "en": "Minimal synthetic model used as the base of the test pack.",
                    },
                    "taxonomy": {"family": "props", "type": "test", "subtype": "fixture"},
                    "tags": ["synthetic"],
                }
            },
        }
        validation = {
            "reports": [
                {"asset_id": BASE_ID, "sha256": sha_bytes(base.read_bytes()),
                 "report": {"issues": {"numErrors": 0}}}
            ]
        }
        work = self.vault / "fixtures"
        write(work / "catalog.json", canonical(catalog))
        write(work / "annotations.json", canonical(annotations))
        write(work / "validation.khronos.json", canonical(validation))
        stage = self.vault / "metadata/asset-import-staging/bootstrap"
        model_import.prepare(
            self.vault, work / "catalog.json", work / "annotations.json", stage,
            validation_report=work / "validation.khronos.json",
        )
        result = model_import.apply(self.vault, stage)
        self.assertEqual(result["status"], "applied")

    def _bootstrap_support(self):
        catalog = {
            "assets": [],
            "generated_by": "openrpg-import-assets/source-support-catalog-v1",
            "private_only": True,
            "schema": "openrpg.asset-source-support",
            "schema_version": 1,
        }
        raw = support_import.canonical_json(catalog)
        revision = sha_bytes(raw)
        target = self.vault / support_import.REVISIONS_REL / revision / "source-support.v1.json"
        write(target, raw)
        pointer = {
            "path": target.relative_to(self.vault).as_posix(),
            "revision": revision,
            "schema_version": 1,
            "sha256": revision,
        }
        write(self.vault / support_import.REGISTRY_REL, support_import.canonical_json(pointer))

    def _install_cards(self, cards):
        state = support_import.load_state(self.vault)
        merged = sorted([*state["catalog"]["assets"], *cards], key=lambda card: card["id"])
        catalog = {
            "assets": merged,
            "generated_by": "openrpg-import-assets/source-support-catalog-v1",
            "private_only": True,
            "schema": "openrpg.asset-source-support",
            "schema_version": 1,
        }
        validation = support_import.validate_catalog(
            catalog, self.vault.resolve(), state["packs"], state["model_ids"],
            {card["id"] for card in cards},
        )
        raw = support_import.canonical_json(catalog)
        revision = sha_bytes(raw)
        stage = self.root / "source-support-stages" / uuid.uuid4().hex
        stage.mkdir(parents=True)
        write(stage / "source-support.v1.json", raw)
        candidates = self.root / "candidates.json"
        write(candidates, canonical({"assets": cards}))
        candidates_raw = candidates.read_bytes()
        plan = {
            "schema": "openrpg.source-support-stage.v1",
            "expected_asset_registry_sha256": sha_bytes(state["asset_registry_raw"]),
            "expected_support_registry_sha256": sha_bytes(state["support_registry_raw"]),
            "expected_active_catalog_sha256": sha_bytes(state["catalog_raw"]),
            "candidate_source": str(candidates),
            "candidate_source_sha256": sha_bytes(candidates_raw),
            "candidate_ids": sorted(card["id"] for card in cards),
            "counts": {
                "existing": len(state["catalog"]["assets"]),
                "candidates": len(cards),
                "union": len(merged),
            },
            "catalog_sha256": revision,
            "validation": validation,
        }
        write(stage / "plan.json", support_import.canonical_json(plan))
        with support_import.shared_import_lock(self.vault):
            args = types.SimpleNamespace(stage=str(stage))
            support_import._cmd_apply_locked(args, self.vault)

    def _card(self, ident, name, *, nested=False, lod=0):
        folder = self.vault / "originals" / name
        prefab = write(folder / "item.prefab",
                       ("%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Name: " + name + "\n").encode())
        guid = hashlib.sha256(ident.encode()).hexdigest()[:32]
        meta = write(folder / "item.prefab.meta",
                     ("fileFormatVersion: 2\nguid: " + guid + "\nPrefabImporter:\n").encode())
        preview = write(folder / "preview.png", b"\x89PNG\r\n\x1a\n" + b"test-preview" + name.encode())
        archive = write(folder / "pack.unitypackage", (b"synthetic unitypackage " + name.encode()) * 16)
        fbx = write(folder / "item.fbx", (b"synthetic fbx " + name.encode()) * 8)
        card = {
            "id": ident,
            "pack_id": PACK,
            "availability": "source_support",
            "private_only": True,
            "license": LICENSE,
            "names": {"fr": name + " — source", "en": name + " — source"},
            "descriptions": {
                "fr": "Prefab Unity synthétique conservé comme source de test, non plaçable.",
                "en": "Synthetic Unity prefab preserved as a test source, not placeable.",
            },
            "taxonomy": {"family": "source-support", "type": "unity-prefab", "subtype": "test"},
            "tags": ["source-support", "source-preserved", "not-placeable", "unity-prefab"],
            "readiness": {
                "source_preserved": True, "metadata_ready": True, "converted": False,
                "studio_visible": True, "geometry_measured": False, "gltf_validated": False,
                "placement_qualified": False, "runtime_qualified": False, "full_import": False,
            },
            "source_asset_path": "Assets/Test/Prefabs/" + name + ".prefab",
            "source_file": prefab.relative_to(self.vault).as_posix(),
            "source_sha256": sha_bytes(prefab.read_bytes()),
            "source_meta_file": meta.relative_to(self.vault).as_posix(),
            "source_meta_sha256": sha_bytes(meta.read_bytes()),
            "source_guid": guid,
            "source_lod_level": lod,
            "source_components": [{
                "mesh_source": "Assets/Test/Meshes/" + name + ".fbx",
                "mesh_sha256": sha_bytes(fbx.read_bytes()),
            }],
            "preview": preview.relative_to(self.vault).as_posix(),
            "preview_sha256": sha_bytes(preview.read_bytes()),
            "source_archive": archive.relative_to(self.vault).as_posix(),
            "source_archive_bytes": archive.stat().st_size,
            "source_archive_sha256": sha_bytes(archive.read_bytes()),
        }
        if nested:
            retired = PACK + ".variant-" + "a" * 16 + "." + ident[len(PACK) + 1:]
            original = copy.deepcopy(card)
            original["id"] = retired
            original["pack_id"] = PACK + ".variant-" + "a" * 16
            original["names"] = {"fr": name + " — ancienne source", "en": name + " — old source"}
            original.pop("consolidated_sources", None)
            card["consolidated_sources"] = [{
                "retired_id": retired,
                "original_detail": original,
                "preserve_distinct_preview": True,
            }]
        return card

    def _model_inputs(self, ids, cards):
        base = self.vault / "metadata/new-model-inputs"
        models = base / "models"
        models.mkdir(parents=True, exist_ok=True)
        assets = []
        annotations = {"schema_version": 1, "pack_id": PACK, "assets": {}}
        reports = []
        for index, ident in enumerate(ids):
            card = cards[ident]
            name = ident.rsplit(".", 1)[-1]
            model = models / (name + ".glb")
            glb(model, 2.0 + index)
            model_sha = sha_bytes(model.read_bytes())
            assets.append({
                "id": ident,
                "name": name,
                "model": "models/" + model.name,
                "sha256": model_sha,
                "lod_level": card["source_lod_level"],
                "source_guid": card["source_guid"],
                "source_prefab": {
                    "path": card["source_asset_path"],
                    "sha256": card["source_sha256"],
                },
                "source_fbx": [{
                    "path": card["source_components"][0]["mesh_source"],
                    "sha256": card["source_components"][0]["mesh_sha256"],
                }],
            })
            annotations["assets"][ident] = {
                "names": {"fr": name + " converti", "en": name + " converted"},
                "descriptions": {
                    "fr": "Modèle synthétique converti utilisé par le test de promotion transactionnelle.",
                    "en": "Synthetic converted model used by the transactional promotion test.",
                },
                "taxonomy": {"family": "props", "type": "test", "subtype": "fixture"},
                "tags": ["synthetic"],
            }
            reports.append({
                "asset_id": ident,
                "sha256": model_sha,
                "report": {"issues": {"numErrors": 0}},
            })
        catalog = {
            "id": PACK,
            "license": LICENSE,
            "private_only": True,
            "validation": "validation.khronos.json",
            "assets": assets,
        }
        write(base / "catalog.json", canonical(catalog))
        write(base / "annotations.json", canonical(annotations))
        write(base / "validation.khronos.json", canonical({"reports": reports}))
        return (
            base / "catalog.json",
            base / "annotations.json",
            base / "validation.khronos.json",
        )

    def _paths(self, suffix=""):
        return (
            self.vault / ("metadata/asset-import-staging/prepared" + suffix),
            self.vault / ("metadata/asset-import-staging/final" + suffix),
            self.vault / ("metadata/promotions/promotion" + suffix + ".json"),
        )

    def _begin_single(self, *, nested=False):
        card = self._card(MOUNTAIN_C, "sm-mountain-c", nested=nested)
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        prepared, final, journal = self._paths()
        promote_new.begin(
            self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
        )
        return card, (catalog, annotations, validation), (prepared, final, journal)

    def _commit_single(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        prepared, final, journal = self._paths()
        promote_new.begin(
            self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
        )
        plan = promote_new.prepare_stage(
            self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
        )
        promote_new.publish_stage(self.vault, journal)
        finished = promote_new.finalize(self.vault, PACK, journal)
        self.assertEqual(finished["state"], "committed")
        return card, journal, plan

    def _source_ids(self):
        state = support_import.load_state(self.vault)
        return {card["id"] for card in state["catalog"]["assets"]}

    def _model_ids(self):
        state = support_import.load_state(self.vault)
        return set(state["model_ids"])

    def _journal(self, journal):
        return json.loads(Path(journal).read_text(encoding="utf-8-sig"))

    def _write_journal(self, journal, record):
        model_import.atomic(Path(journal), record)

    def _publish_concurrent_model_revision(self, record, ident=MOUNTAIN_C):
        """Publish a different model revision carrying a plausible provenance.

        It deliberately mimics what a concurrent publisher could produce so the
        old finalize route would wrongly adopt it.
        """
        source = record["source_identities"][ident]["card"]
        evidence = record["model_inputs"][ident]
        pack = promote_new.promote.current_pack(self.vault, PACK)
        details = copy.deepcopy(pack["details"])
        details["assets"].append({
            "id": ident,
            "names": source["names"],
            "taxonomy": source["taxonomy"],
            "tags": [],
            "descriptions": source["descriptions"],
            "model_path": evidence["model_path"],
            "model_sha256": evidence["model_logical_sha256"],
            "license": LICENSE,
            "private_only": True,
            "source_sha256": source["source_sha256"],
            "source_support_provenance": copy.deepcopy(source),
        })
        profiles = copy.deepcopy(pack["profiles"])
        profiles["profiles"].append({
            "external_id": ident,
            "model_content_sha256": evidence["model_logical_sha256"],
        })
        details_raw = model_import.encoded(details)
        profiles_raw = model_import.encoded(profiles)
        revision = model_import.content_hash({"profiles": profiles, "details": details})
        stage = self.vault / "metadata/concurrent-model-publication"
        stage.mkdir(parents=True)
        write(stage / "details.v1.json", details_raw)
        write(stage / "profiles.v1.json", profiles_raw)
        plan = {
            "schema_version": 1,
            "pack_id": PACK,
            "revision": revision,
            "vault": str(self.vault),
            "expected_registry_sha256": sha_bytes(model_import.index_path(self.vault).read_bytes()),
            "inputs": {
                str(stage / "details.v1.json"): sha_bytes(details_raw),
                str(stage / "profiles.v1.json"): sha_bytes(profiles_raw),
            },
            "files": {
                "details.v1.json": sha_bytes(details_raw),
                "profiles.v1.json": sha_bytes(profiles_raw),
            },
            "count": len(details["assets"]),
        }
        write(stage / "plan.json", model_import.encoded(plan))
        result = model_import.apply(self.vault, stage)
        self.assertEqual(result["status"], "applied")
        return revision

    def _publish_foreign_source_catalog(self, cards):
        """Publish a valid foreign source revision through the shared lock."""
        state = support_import.load_state(self.vault)
        merged = sorted([*state["catalog"]["assets"], *cards], key=lambda card: card["id"])
        catalog = {
            "assets": merged,
            "generated_by": "openrpg-import-assets/source-support-catalog-v1",
            "private_only": True,
            "schema": "openrpg.asset-source-support",
            "schema_version": 1,
        }
        raw = support_import.canonical_json(catalog)
        revision = sha_bytes(raw)
        target = self.vault / support_import.REVISIONS_REL / revision / "source-support.v1.json"
        write(target, raw)
        pointer = {
            "path": target.relative_to(self.vault).as_posix(),
            "revision": revision,
            "schema_version": 1,
            "sha256": revision,
        }
        write(self.vault / support_import.REGISTRY_REL, support_import.canonical_json(pointer))
        return revision

    def _publish_concurrent_model(self, ident, name, height, *, card=None):
        """Run a real same-pack model import through the canonical importer."""
        base = self.vault / ("metadata/concurrent-model-inputs/" + uuid.uuid4().hex)
        models = base / "models"
        models.mkdir(parents=True)
        model = models / (name + ".glb")
        glb(model, height)
        model_sha = sha_bytes(model.read_bytes())
        asset = {
            "id": ident,
            "name": name,
            "model": "models/" + model.name,
            "sha256": model_sha,
        }
        if card is not None:
            asset.update({
                "lod_level": card["source_lod_level"],
                "source_guid": card["source_guid"],
                "source_prefab": {
                    "path": card["source_asset_path"],
                    "sha256": card["source_sha256"],
                },
                "source_fbx": [{
                    "path": card["source_components"][0]["mesh_source"],
                    "sha256": card["source_components"][0]["mesh_sha256"],
                }],
            })
        catalog = {
            "id": PACK,
            "license": LICENSE,
            "private_only": True,
            "validation": "validation.khronos.json",
            "assets": [asset],
        }
        annotations = {
            "schema_version": 1,
            "pack_id": PACK,
            "assets": {
                ident: {
                    "names": {"fr": name + " concurrent", "en": name + " concurrent"},
                    "descriptions": {
                        "fr": "Modèle concurrent synthétique importé pendant la promotion.",
                        "en": "Synthetic concurrent model imported during the promotion.",
                    },
                    "taxonomy": {"family": "props", "type": "test", "subtype": "fixture"},
                    "tags": ["synthetic"],
                }
            },
        }
        validation = {
            "reports": [{
                "asset_id": ident,
                "sha256": model_sha,
                "report": {"issues": {"numErrors": 0}},
            }]
        }
        write(base / "catalog.json", canonical(catalog))
        write(base / "annotations.json", canonical(annotations))
        write(base / "validation.khronos.json", canonical(validation))
        stage = self.vault / ("metadata/asset-import-staging/concurrent-" + uuid.uuid4().hex)
        prepared = model_import.prepare(
            self.vault, base / "catalog.json", base / "annotations.json", stage,
            merge_existing=True, validation_report=base / "validation.khronos.json",
        )
        applied = model_import.apply(self.vault, stage)
        self.assertEqual(applied["status"], "applied")
        return prepared["revision"]

    # ------------------------------------------------------------------ tests
    def test_promotes_two_source_only_identities_into_new_model_cards(self):
        cards = {
            MOUNTAIN_C: self._card(MOUNTAIN_C, "sm-mountain-c", nested=True, lod=0),
            MOUNTAIN_C_LOD1: self._card(MOUNTAIN_C_LOD1, "sm-mountain-c-lod1", lod=1),
        }
        self._install_cards(list(cards.values()))
        catalog, annotations, validation = self._model_inputs(list(cards), cards)
        prepared, final, journal = self._paths()

        summary = promote_new.plan_summary(
            self.vault, PACK, list(cards), catalog, annotations, validation
        )
        self.assertEqual(summary["status"], "PLAN_ONLY_NOT_APPLIED")
        self.assertFalse(journal.exists())
        self.assertEqual(self._source_ids(), {MOUNTAIN_C, MOUNTAIN_C_LOD1})

        record = promote_new.begin(
            self.vault, PACK, list(cards), catalog, annotations, validation, journal
        )
        self.assertEqual(record["state"], "source_cards_removed_model_not_yet_published")
        self.assertNotIn(MOUNTAIN_C, self._source_ids())
        self.assertNotIn(MOUNTAIN_C_LOD1, self._source_ids())
        self.assertIn(MOUNTAIN_C, record["nested_source_aliases"])

        plan = promote_new.prepare_stage(
            self.vault, PACK, list(cards), journal, prepared, final, record
        )
        self.assertGreater(plan["revision"], "")
        details = json.loads((final / "details.v1.json").read_text(encoding="utf-8"))
        by_id = {card["id"]: card for card in details["assets"]}
        for ident in cards:
            self.assertEqual(by_id[ident]["source_support_provenance"], cards[ident])
            self.assertEqual(by_id[ident]["source_sha256"], cards[ident]["source_sha256"])
            if cards[ident].get("consolidated_sources"):
                expected = cards[ident]["consolidated_sources"][0]
                actual = by_id[ident]["consolidated_sources"][0]
                self.assertEqual(actual["retired_id"], expected["retired_id"])
                self.assertEqual(actual["original_detail"], expected["original_detail"])
                self.assertEqual(actual["source_variation"], {"kind": "converted_counterpart"})

        publication = promote_new.publish_stage(self.vault, journal)
        self.assertIn(publication.get("publication", {}).get("status", ""), ("applied", "unchanged"))
        finished = promote_new.finalize(self.vault, PACK, journal)
        self.assertEqual(finished["state"], "committed")
        self.assertEqual(finished["model_revision"], plan["revision"])
        self.assertNotIn(MOUNTAIN_C, self._source_ids())
        self.assertNotIn(MOUNTAIN_C_LOD1, self._source_ids())
        self.assertIn(MOUNTAIN_C, self._model_ids())
        self.assertIn(MOUNTAIN_C_LOD1, self._model_ids())
        registry = json.loads((self.vault / "metadata/asset-import-registry.v1.json").read_text(encoding="utf-8"))
        entry = registry["packs"][PACK]
        published = json.loads((self.vault / entry["path"] / "details.v1.json").read_text(encoding="utf-8"))
        published_by_id = {card["id"]: card for card in published["assets"]}
        for ident in cards:
            self.assertEqual(published_by_id[ident]["source_support_provenance"], cards[ident])
        self.assertEqual(model_import.verify(self.vault, PACK, "metadata")["status"], "passed")
        verified = promote_new.verify_journal(self.vault, journal)
        self.assertEqual(verified["status"], "verified")
        self.assertEqual(verified["state"], "committed")

    def test_recovery_before_publication_restores_source_cards(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c", nested=True)
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        prepared, final, journal = self._paths()
        promote_new.begin(
            self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
        )
        promote_new.prepare_stage(
            self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
        )
        recovered = promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(recovered["state"], "source_cards_restored")
        self.assertIn(MOUNTAIN_C, self._source_ids())
        self.assertNotIn(MOUNTAIN_C, self._model_ids())
        self.assertEqual(promote_new.verify_journal(self.vault, journal)["source_pointer"], "previous")

    def test_recovery_after_publication_finalizes(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        prepared, final, journal = self._paths()
        promote_new.begin(
            self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
        )
        promote_new.prepare_stage(
            self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
        )
        promote_new.publish_stage(self.vault, journal)
        recovered = promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(recovered["state"], "committed")
        self.assertIn(MOUNTAIN_C, self._model_ids())
        self.assertNotIn(MOUNTAIN_C, self._source_ids())

    def test_refuses_model_hash_mismatch_before_removing_sources(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        payload = json.loads(catalog.read_text(encoding="utf-8"))
        payload["assets"][0]["sha256"] = "0" * 64
        write(catalog, canonical(payload))
        prepared, final, journal = self._paths()
        with self.assertRaisesRegex(ValueError, "model hash"):
            promote_new.begin(
                self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
            )
        self.assertFalse(journal.exists())
        self.assertIn(MOUNTAIN_C, self._source_ids())

    def test_refuses_source_prefab_mismatch(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        payload = json.loads(catalog.read_text(encoding="utf-8"))
        payload["assets"][0]["source_prefab"]["sha256"] = "f" * 64
        write(catalog, canonical(payload))
        prepared, final, journal = self._paths()
        with self.assertRaisesRegex(ValueError, "source_prefab"):
            promote_new.begin(
                self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
            )
        self.assertFalse(journal.exists())
        self.assertIn(MOUNTAIN_C, self._source_ids())

    def test_shared_lock_refuses_a_foreign_writer(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        prepared, final, journal = self._paths()
        lock = self.vault / "metadata/asset-import.lock"
        write(lock, str(os.getpid() + 100000).encode("ascii"))
        try:
            with self.assertRaisesRegex(ValueError, "Import lock exists"):
                promote_new.begin(
                    self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
                )
        finally:
            lock.unlink()
        self.assertFalse(journal.exists())
        self.assertIn(MOUNTAIN_C, self._source_ids())

    def test_refuses_to_overwrite_an_existing_stage_and_recovers(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        prepared, final, journal = self._paths()
        promote_new.begin(
            self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
        )
        final.mkdir(parents=True)
        with self.assertRaisesRegex(ValueError, "already exists"):
            promote_new.prepare_stage(
                self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
            )
        recovered = promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(recovered["state"], "source_cards_restored")
        self.assertIn(MOUNTAIN_C, self._source_ids())

    def test_recover_refuses_a_different_concurrent_source_identity(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        prepared, final, journal = self._paths()
        promote_new.begin(
            self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
        )
        fake = self._card(MOUNTAIN_C, "sm-mountain-c")
        fake["source_sha256"] = "0" * 64
        self._publish_foreign_source_catalog([fake])
        with self.assertRaisesRegex(ValueError, "different selected identity"):
            promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(
            self._journal(journal)["state"],
            "source_cards_removed_model_not_yet_published",
        )

    def test_finalize_and_recover_refuse_a_concurrent_model_publication(self):
        _card, inputs, (prepared, final, journal) = self._begin_single()
        promoted = promote_new.prepare_stage(
            self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
        )
        record = self._journal(journal)
        concurrent = self._publish_concurrent_model_revision(record)
        self.assertNotEqual(concurrent, promoted["revision"])
        before = self._journal(journal)
        with self.assertRaisesRegex(
                ValueError, "not this promotion's final stage|concurrent publication"):
            promote_new.finalize(self.vault, PACK, journal)
        self.assertEqual(self._journal(journal)["state"], before["state"])
        with self.assertRaisesRegex(
                ValueError, "not this promotion's final stage|concurrent publication"):
            promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(self._journal(journal)["state"], before["state"])
        registry = json.loads(
            (self.vault / "metadata/asset-import-registry.v1.json").read_text(encoding="utf-8")
        )
        self.assertEqual(registry["packs"][PACK]["revision"], concurrent)
        with self.assertRaisesRegex(ValueError, "neither the pinned base"):
            promote_new.verify_journal(self.vault, journal)

    def test_recover_restores_sources_over_a_concurrent_source_revision(self):
        _card, inputs, (prepared, final, journal) = self._begin_single()
        promote_new.prepare_stage(
            self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
        )
        concurrent = self._card(PACK + ".prefab-concurrent-source", "concurrent-source")
        self._publish_foreign_source_catalog([concurrent])
        recovered = promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(recovered["state"], "source_cards_restored")
        self.assertIn(MOUNTAIN_C, self._source_ids())
        self.assertIn(concurrent["id"], self._source_ids())
        self.assertNotIn(MOUNTAIN_C, self._model_ids())
        verified = promote_new.verify_journal(self.vault, journal)
        self.assertEqual(verified["source_pointer"], "restored")
        self.assertEqual(verified["state"], "source_cards_restored")
        record = self._journal(journal)
        self.assertEqual(
            base64.b64decode(record["restored_pointer_b64"]),
            (self.vault / support_import.REGISTRY_REL).read_bytes(),
        )

    def test_recover_restores_sources_after_a_concurrent_same_pack_model_import(self):
        _card, inputs, (prepared, final, journal) = self._begin_single()
        concurrent_id = PACK + ".prefab-concurrent-model"
        concurrent = self._publish_concurrent_model(concurrent_id, "concurrent-model", 3.0)
        with self.assertRaisesRegex(ValueError, "Model registry changed since the promotion began"):
            promote_new.prepare_stage(
                self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
            )
        self.assertFalse(prepared.exists())
        self.assertFalse(final.exists())
        recovered = promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(recovered["state"], "source_cards_restored")
        self.assertEqual(recovered["concurrent_model_revision"], concurrent)
        self.assertIn(MOUNTAIN_C, self._source_ids())
        self.assertIn(concurrent_id, self._model_ids())
        self.assertFalse((self.vault / promote_new.SEQUENCE_LOCK_REL).exists())
        verified = promote_new.verify_journal(self.vault, journal)
        self.assertEqual(verified["state"], "source_cards_restored")
        self.assertEqual(verified["source_pointer"], "previous")
        self.assertEqual(verified["model_revision"], concurrent)
        self.assertEqual(verified["concurrent_model_revision"], concurrent)

    def test_recover_composes_sources_after_concurrent_model_and_source_imports(self):
        _card, inputs, (prepared, final, journal) = self._begin_single()
        concurrent_model = self._publish_concurrent_model(
            PACK + ".prefab-concurrent-model", "concurrent-model", 3.0
        )
        concurrent_source = self._card(PACK + ".prefab-concurrent-source", "concurrent-source")
        self._publish_foreign_source_catalog([concurrent_source])
        recovered = promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(recovered["state"], "source_cards_restored")
        self.assertEqual(recovered["concurrent_model_revision"], concurrent_model)
        self.assertIn(MOUNTAIN_C, self._source_ids())
        self.assertIn(concurrent_source["id"], self._source_ids())
        verified = promote_new.verify_journal(self.vault, journal)
        self.assertEqual(verified["source_pointer"], "restored")
        self.assertEqual(verified["concurrent_model_revision"], concurrent_model)

    def test_recover_refuses_a_concurrent_import_that_consumed_the_selected_identity(self):
        card, inputs, (prepared, final, journal) = self._begin_single()
        concurrent = self._publish_concurrent_model(
            MOUNTAIN_C, "sm-mountain-c", 9.0, card=card
        )
        with self.assertRaisesRegex(
                ValueError, "concurrent model import published an identity"):
            promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(
            self._journal(journal)["state"],
            "source_cards_removed_model_not_yet_published",
        )
        self.assertNotIn(MOUNTAIN_C, self._source_ids())
        self.assertIn(MOUNTAIN_C, self._model_ids())
        self.assertTrue((self.vault / promote_new.SEQUENCE_LOCK_REL).exists())
        registry = json.loads(
            (self.vault / "metadata/asset-import-registry.v1.json").read_text(encoding="utf-8")
        )
        self.assertEqual(registry["packs"][PACK]["revision"], concurrent)

    def test_recover_is_idempotent_after_a_concurrent_model_rollback(self):
        _card, inputs, (prepared, final, journal) = self._begin_single()
        concurrent = self._publish_concurrent_model(
            PACK + ".prefab-concurrent-model", "concurrent-model", 3.0
        )
        first = promote_new.recover(self.vault, PACK, journal)
        second = promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(first["transaction"], second["transaction"])
        self.assertEqual(second["state"], "source_cards_restored")
        self.assertEqual(second["concurrent_model_revision"], concurrent)
        self.assertIn(MOUNTAIN_C, self._source_ids())
        self.assertFalse((self.vault / promote_new.SEQUENCE_LOCK_REL).exists())

    def test_sequence_lock_refuses_a_second_promotion_sequence(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        prepared, final, journal = self._paths()
        promote_new.begin(
            self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal
        )
        second = self.vault / "metadata/promotions/second.json"
        with self.assertRaisesRegex(ValueError, "Another source-support promotion sequence"):
            promote_new.begin(
                self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, second
            )
        self.assertFalse(second.exists())
        self.assertNotIn(MOUNTAIN_C, self._source_ids())
        promote_new.recover(self.vault, PACK, journal)
        self.assertIn(MOUNTAIN_C, self._source_ids())

    def test_prepare_adopts_a_dead_sequence_owner(self):
        _card, inputs, (prepared, final, journal) = self._begin_single()
        record = self._journal(journal)
        lock = self.vault / promote_new.SEQUENCE_LOCK_REL
        write(lock, canonical({
            "schema": promote_new.SEQUENCE_LOCK_SCHEMA,
            "transaction": record["transaction"],
            "pack_id": PACK,
            "pid": 999999,
            "phase": "begin",
            "created_utc": record["created_utc"],
        }))
        plan = promote_new.prepare_stage(
            self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
        )
        self.assertGreater(plan["revision"], "")
        self.assertTrue(lock.exists())
        self.assertEqual(self._journal(journal)["transaction"], record["transaction"])
        promote_new.recover(self.vault, PACK, journal)

    def test_begin_refuses_an_abandoned_lock_with_an_unfinished_sequence(self):
        _card, inputs, (prepared, final, journal) = self._begin_single()
        record = self._journal(journal)
        lock = self.vault / promote_new.SEQUENCE_LOCK_REL
        foreign = canonical({
            "schema": promote_new.SEQUENCE_LOCK_SCHEMA,
            "transaction": record["transaction"],
            "pack_id": PACK,
            "pid": 999999,
            "phase": "prepare",
            "created_utc": record["created_utc"],
        })
        write(lock, foreign)
        catalog, annotations, validation = inputs
        second = self.vault / "metadata/promotions/second.json"
        with self.assertRaisesRegex(ValueError, "different source-support sequence left a lock"):
            promote_new.begin(
                self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, second
            )
        self.assertFalse(second.exists())
        self.assertEqual(lock.read_bytes(), foreign)
        self.assertEqual(self._journal(journal), record)
        recovered = promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(recovered["state"], "source_cards_restored")
        self.assertIn(MOUNTAIN_C, self._source_ids())

    def test_begin_refuses_an_abandoned_lock_with_a_committed_sequence(self):
        _card, journal, _plan = self._commit_single()
        committed = self._journal(journal)
        lock = self.vault / promote_new.SEQUENCE_LOCK_REL
        write(lock, canonical({
            "schema": promote_new.SEQUENCE_LOCK_SCHEMA,
            "transaction": committed["transaction"],
            "pack_id": PACK,
            "pid": 999999,
            "phase": "recover",
            "created_utc": committed["created_utc"],
        }))
        lod1 = self._card(MOUNTAIN_C_LOD1, "sm-mountain-c-lod1", lod=1)
        self._install_cards([lod1])
        catalog, annotations, validation = self._model_inputs(
            [MOUNTAIN_C_LOD1], {MOUNTAIN_C_LOD1: lod1}
        )
        prepared, final, second = self._paths("-after-committed")
        with self.assertRaisesRegex(ValueError, "different source-support sequence left a lock"):
            promote_new.begin(self.vault, PACK, [MOUNTAIN_C_LOD1], catalog, annotations, validation, second)
        self.assertEqual(json.loads(lock.read_text(encoding="utf-8"))["transaction"], committed["transaction"])
        self.assertFalse(second.exists())

    def test_begin_refuses_an_abandoned_lock_without_a_journal(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        lock = self.vault / promote_new.SEQUENCE_LOCK_REL
        abandoned = uuid.uuid4().hex
        write(lock, canonical({
            "schema": promote_new.SEQUENCE_LOCK_SCHEMA,
            "transaction": abandoned,
            "pack_id": PACK,
            "pid": 999999,
            "phase": "begin",
            "created_utc": "2026-01-01T00:00:00+00:00",
        }))
        prepared, final, journal = self._paths()
        with self.assertRaisesRegex(ValueError, "different source-support sequence left a lock"):
            promote_new.begin(self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation, journal)
        self.assertEqual(json.loads(lock.read_text(encoding="utf-8"))["transaction"], abandoned)
        self.assertFalse(journal.exists())
        self.assertIn(MOUNTAIN_C, self._source_ids())

    def test_prepare_refuses_changed_catalog_before_mutation(self):
        _card, (catalog, annotations, validation), (prepared, final, journal) = self._begin_single()
        write(catalog, catalog.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "catalog changed since it was journaled"):
            promote_new.prepare_stage(
                self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
            )
        self.assertFalse(prepared.exists())
        self.assertFalse(final.exists())
        self.assertEqual(
            self._journal(journal)["state"],
            "source_cards_removed_model_not_yet_published",
        )

    def test_plan_rejects_absolute_model_reference_before_publication(self):
        card = self._card(MOUNTAIN_C, "sm-mountain-c")
        self._install_cards([card])
        catalog, annotations, validation = self._model_inputs([MOUNTAIN_C], {MOUNTAIN_C: card})
        data = json.loads(catalog.read_bytes())
        data["assets"][0]["model"] = str((catalog.parent / data["assets"][0]["model"]).resolve())
        write(catalog, canonical(data))
        with self.assertRaisesRegex(ValueError, "Studio requires a relative model path"):
            promote_new.plan_summary(self.vault, PACK, [MOUNTAIN_C], catalog, annotations, validation)

    def test_restoration_refuses_identity_claimed_by_another_pack_alias(self):
        _card, _inputs, (_prepared, _final, journal) = self._begin_single(nested=True)
        record = self._journal(journal)
        alias = record["nested_source_aliases"][MOUNTAIN_C][0]
        details = canonical({"pack_id": "other.pack", "assets": [{
            "id": "other.pack.model", "consolidated_sources": [{"retired_id": alias}]
        }]})
        path = "metadata/test-other-pack"
        write(self.vault / path / "details.v1.json", details)
        registry = {"packs": {"other.pack": {"path": path, "files": {
            "details.v1.json": sha_bytes(details)
        }}}}
        with self.assertRaisesRegex(ValueError, "conflicts with restored source"):
            promote_new._assert_restorable_global_identities(self.vault, record, registry)

    def test_prepare_refuses_changed_annotations_before_mutation(self):
        _card, (catalog, annotations, validation), (prepared, final, journal) = self._begin_single()
        write(annotations, annotations.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "annotations changed since it was journaled"):
            promote_new.prepare_stage(
                self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
            )
        self.assertFalse(prepared.exists())
        self.assertFalse(final.exists())

    def test_prepare_refuses_changed_validation_before_mutation(self):
        _card, (catalog, annotations, validation), (prepared, final, journal) = self._begin_single()
        write(validation, validation.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "validation changed since it was journaled"):
            promote_new.prepare_stage(
                self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
            )
        self.assertFalse(prepared.exists())
        self.assertFalse(final.exists())

    def test_prepare_refuses_changed_source_identity_before_mutation(self):
        _card, inputs, (prepared, final, journal) = self._begin_single()
        record = self._journal(journal)
        record["source_identities"][MOUNTAIN_C]["card"]["license"] = "LicenseRef-Other"
        self._write_journal(journal, record)
        with self.assertRaisesRegex(ValueError, "differs from the journal"):
            promote_new.prepare_stage(
                self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
            )
        self.assertFalse(prepared.exists())
        self.assertFalse(final.exists())

    def test_prepare_refuses_changed_model_file_before_mutation(self):
        _card, inputs, (prepared, final, journal) = self._begin_single()
        record = self._journal(journal)
        model_path = Path(record["model_inputs"][MOUNTAIN_C]["model_path"])
        write(model_path, model_path.read_bytes() + b"changed")
        with self.assertRaisesRegex(ValueError, "New model changed since it was journaled"):
            promote_new.prepare_stage(
                self.vault, PACK, [MOUNTAIN_C], journal, prepared, final
            )
        self.assertFalse(prepared.exists())
        self.assertFalse(final.exists())

    def test_prepare_refuses_reimport_that_drops_source_provenance(self):
        _first, first_journal, _plan = self._commit_single()
        lod1 = self._card(MOUNTAIN_C_LOD1, "sm-mountain-c-lod1", lod=1)
        self._install_cards([lod1])
        catalog, annotations, validation = self._model_inputs(
            [MOUNTAIN_C_LOD1], {MOUNTAIN_C_LOD1: lod1}
        )
        prepared, final, journal = self._paths("-second")
        promote_new.begin(
            self.vault, PACK, [MOUNTAIN_C_LOD1], catalog, annotations, validation, journal
        )
        original = promote_new.model_import.prepare

        def prepare_and_drop(*args, **kwargs):
            result = original(*args, **kwargs)
            stage = Path(result["stage"])
            details = json.loads((stage / "details.v1.json").read_text(encoding="utf-8"))
            for card in details["assets"]:
                if card["id"] == MOUNTAIN_C:
                    card.pop("source_support_provenance", None)
            details_raw = model_import.encoded(details)
            write(stage / "details.v1.json", details_raw)
            profiles = json.loads((stage / "profiles.v1.json").read_text(encoding="utf-8"))
            plan = json.loads((stage / "plan.json").read_text(encoding="utf-8"))
            plan["files"]["details.v1.json"] = sha_bytes(details_raw)
            plan["revision"] = model_import.content_hash(
                {"profiles": profiles, "details": details}
            )
            write(stage / "plan.json", model_import.encoded(plan))
            return result

        with mock.patch.object(
            promote_new.model_import, "prepare", side_effect=prepare_and_drop
        ):
            with self.assertRaisesRegex(ValueError, "would discard source-support provenance"):
                promote_new.prepare_stage(
                    self.vault, PACK, [MOUNTAIN_C_LOD1], journal, prepared, final
                )
        self.assertFalse(final.exists())
        recovered = promote_new.recover(self.vault, PACK, journal)
        self.assertEqual(recovered["state"], "source_cards_restored")
        self.assertIn(MOUNTAIN_C_LOD1, self._source_ids())
        registry = json.loads(
            (self.vault / "metadata/asset-import-registry.v1.json").read_text(encoding="utf-8")
        )
        published = json.loads(
            (self.vault / registry["packs"][PACK]["path"] / "details.v1.json").read_text(
                encoding="utf-8"
            )
        )
        by_id = {card["id"]: card for card in published["assets"]}
        self.assertIsNotNone(by_id[MOUNTAIN_C].get("source_support_provenance"))

    def test_verify_uses_logical_orpvlt1_hash_after_publication(self):
        _card, journal, _plan = self._commit_single()
        record = self._journal(journal)
        logical = record["evidence"][MOUNTAIN_C]["model_logical_sha256"]
        model_path = Path(record["model_inputs"][MOUNTAIN_C]["model_path"])
        write_orpvlt1_model(self.vault, model_path, model_path.read_bytes())
        self.assertNotEqual(promote_new.promote.sha_file(model_path), logical)
        with mock.patch.dict(os.environ, {
                "OPENRPG_ASSET_VAULT": str(self.vault),
                "OPENRPG_FORGE_ROOT": str(HERE.parents[1]),
        }):
            self.assertEqual(model_import.file_hash(model_path), logical)
            verified = promote_new.verify_journal(self.vault, journal)
            self.assertEqual(verified["status"], "verified")
            self.assertEqual(verified["state"], "committed")
            self.assertEqual(promote_new.finalize(self.vault, PACK, journal)["state"], "committed")
            self.assertEqual(promote_new.recover(self.vault, PACK, journal)["state"], "committed")


if __name__ == "__main__":
    unittest.main()
