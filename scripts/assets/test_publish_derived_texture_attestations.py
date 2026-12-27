"""Synthetic-Vault tests for the derived-texture attestation publisher.

Every test builds a disposable Vault under a temporary directory. No reference
Vault, carrier, model or shared skill is touched. The sidecar fixture repeats
the known identity vectors already pinned by the Rust reader unit tests
(`PAIR0_ID`, `PAIR1_ID`, `MASK_ID`) so the Python mirror is checked against the
same bytes, not against itself.
"""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import tempfile
import unittest

import publish_derived_texture_attestations as publisher
import vault_storage as storage

SCRIPTS = Path(__file__).resolve().parent
REPO = SCRIPTS.parents[1]
IMPORTER_SCRIPTS = Path.home() / ".codex" / "skills" / "openrpg-import-assets" / "scripts"

PACK = "hivemind.modular-haunted-village"
GUID = "abc00000000003615645591284168090"
ASSET_ID = f"{PACK}.prefab-sm-mountain-c-{GUID}"
OTHER_GUID = "abc00000000000000000000000000009"
OTHER_ID = f"{PACK}.prefab-sm-rock-{OTHER_GUID}"
MODEL = "9372c470eeadd5ecd9c3c74c2b3cb633f8e2f2fad799250a0f70d652b6b825e4"
OTHER_MODEL = "5eeaa38a02bdb6a4b54f5f2a7c8e0d1f2536a7b8c9d0e1f2a3b4c5d6e7f8091a"

A_GUID = "abc00000000000000000000000000001"
B_GUID = "abc00000000000000000000000000002"
C_GUID = "abc00000000000000000000000000003"
D_GUID = "abc00000000000000000000000000004"

A_PNG = "cca498bc98892f2f2f4b8e372083f2ee893c67c4ec9ad029f194e862cb9bdce6"
A_META = "28b37adee06fb24a8c2c14366746853e07303d28a84003e64ba9514bc2c6b108"
A_CAP = "6d6eefc1add13fc70efe21b13140a4c834462a723000d86fe1e664c961cc9e24"
B_PNG = "10741b02b4c84694e19ec020b78499ad6576df05485f6004742a92d1c7733e89"
B_META = "ce2ec8e6ae6fe98dc9bf9b1d745a815c7bdd8437aa859c8785c43d3fb204ca28"
B_CAP = "7cbb619f544c359d91bd5311af21804f1551f3a705bd4404cd4cfc232b32feea"
PAIR0_STORAGE = "b77fa976bbe3861095fcaec7bc626591fb0e935b56a1defd7c34e3ba2316e804"
PAIR0_ID = "932a965248d4a6935cc370612a56d8bd009f5af9067ed1c1d0aab1ec0f9b2c9b"

C_PNG = "26b3adf020ccdfe4f210340c5a7b1b7cfc27fb46e8ab848b633926877b33fbf3"
C_META = "3a3f05ff1554859161b21e362d446673b6a05a410e5f6c33d87d1cc09ca3c6fa"
C_CAP = "96fb851937a5a0ae2f077d4641b15d64ad513f80305974e3879d3afec9ce6aca"
D_PNG = "0f63f64c947cdb71350b59704e704fc632c10aa9a9a2145f3a3b764dfed5f10f"
D_META = "2253868020fe988356a0b9e24e7b5bd1726a6c0610269facb3478d3253124994"
D_CAP = "18f88da7810f6780d9d268167a59f2d0f894e7608e803d28b970ed48064adc8b"
PAIR1_STORAGE = "1fbed36527ab9ca6085a1a40d77a85224aae41831dcd509b48a71a8f2a7d58f9"
PAIR1_ID = "760ac35d67cee31433b79b522ed9546546b09e3ee005668d5f303b05bb613c62"

EXR = "90cdf2e6691fd37b23063311a3f9a45459f48a02baede39aeaf42d5d974d9948"
MASK_META = "05e2d05e13e21acb2d8a1e8fd8e1deacec4e7b45db03451828d41c5fbed39622"
MASK_DECODE = "7b2c744c4f550a5737b31cc7b4474d24dbf48a832272323c997739cccfbed0f7"
MASK_STORAGE = "251a225867781cd135fbcde9c50248c7e689b2b4d190456453967a5e33aa0ea5"
MASK_ID = "93e6451fb3c62ec410d5c6f5c074a7fd986ac9a4101b4df920abcee07c52db75"


def hash_text(value):
    return hashlib.sha256(value.encode()).hexdigest()


def module_pin(relative):
    return {"path": relative, "sha256": hashlib.sha256((REPO / relative).read_bytes()).hexdigest()}


def contract():
    return {
        "revision": "0123456789abcdef0123456789abcdef01234567",
        "material_schema_version": 8,
        "derived_texture_schema_version": 2,
        "derived_mask_schema_version": 1,
        "binding_schema_version": 2,
        "derived_texture": module_pin("crates/forge_assets/src/source_graph_bundle/derived_texture.rs"),
        "derived_mask": module_pin("crates/forge_assets/src/source_graph_bundle/derived_mask_texture.rs"),
        "derived_texture_bindings": module_pin("crates/forge_assets/src/source_graph_bundle/derived_texture_bindings.rs"),
        "source_graph_bundle": module_pin("crates/forge_assets/src/source_graph_bundle.rs"),
    }


def source_file(path, sha256):
    return {"sha256": sha256, "vault_path": path}


def pair_attestation(slot, record_index, guid_a, guid_b, png_a, meta_a, cap_a,
                     png_b, meta_b, cap_b, identity, storage_sha256, mip_hashes):
    return {
        "family": "normal_pair",
        "record_index": record_index,
        "slot": slot,
        "role": "normal_pair_test",
        "uv": "UV0",
        "record": {
            "type": "DerivedTexture::NormalPairRgba8",
            "schema_version": 2,
            "operation": "normal_pair_rgba8",
            "width": 4,
            "height": 4,
            "mip_count": 3,
            "identity": identity,
            "channel_map": {
                "r": {"source": "a", "channel": "a"},
                "g": {"source": "a", "channel": "g"},
                "b": {"source": "b", "channel": "a"},
                "a": {"source": "b", "channel": "g"},
            },
            "sampler": {"filter_mode": 1, "wrap": [0, 0, 0], "anisotropy": 1, "mip_bias": 0.0},
        },
        "anchor": {
            "identity": identity,
            "schema_version": 2,
            "source_a_png_sha256": png_a,
            "source_a_meta_sha256": meta_a,
            "source_a_capture_sha256": cap_a,
            "source_b_png_sha256": png_b,
            "source_b_meta_sha256": meta_b,
            "source_b_capture_sha256": cap_b,
            "storage_sha256": storage_sha256,
            "width": 4,
            "height": 4,
            "mip_count": 3,
        },
        "sources": [
            {
                "role": "a",
                "texture_guid": guid_a,
                "png": source_file("originals/test/a.png", png_a),
                "source_meta": source_file("originals/test/a.png.meta", meta_a),
                "capture": {"chain_sha256": cap_a},
            },
            {
                "role": "b",
                "texture_guid": guid_b,
                "png": source_file("originals/test/b.png", png_b),
                "source_meta": source_file("originals/test/b.png.meta", meta_b),
                "capture": {"chain_sha256": cap_b},
            },
        ],
        "storage": {
            "kind": "vault_concatenated_rgba8_mips",
            "bytes": 84,
            "sha256": storage_sha256,
            "mip_sha256": mip_hashes,
        },
    }


def mask_attestation():
    return {
        "family": "mask",
        "record_index": 0,
        "slot": 1,
        "role": "blend_mask",
        "uv": "UV0",
        "record": {
            "type": "DerivedMaskTexture::MaskBc6hRgba16Float",
            "schema_version": 1,
            "operation": "mask_bc6h_rgba16_float",
            "width": 4,
            "height": 4,
            "mip_count": 3,
            "identity": MASK_ID,
        },
        "anchor": {
            "identity": MASK_ID,
            "exr_sha256": EXR,
            "source_meta_sha256": MASK_META,
            "decode_receipt_sha256": MASK_DECODE,
            "storage_sha256": MASK_STORAGE,
            "width": 4,
            "height": 4,
            "mip_count": 3,
        },
        "sources": {
            "exr": source_file("originals/test/mask.exr", EXR),
            "source_meta": source_file("originals/test/mask.exr.meta", MASK_META),
        },
        "decode_receipt": {"sha256": MASK_DECODE},
        "storage": {
            "kind": "vault_concatenated_rgba16f_mips",
            "bytes": 168,
            "sha256": MASK_STORAGE,
            "mip_sha256": [hash_text("mask-mip-0"), hash_text("mask-mip-1"), hash_text("mask-mip-2")],
        },
    }


def sidecar_document(model=MODEL):
    return {
        "schema": "openrpg.vault.derived-texture-attestations.v1",
        "schema_version": 1,
        "status": "active",
        "asset": {
            "pack_id": PACK,
            "source_guid": GUID,
            "active_asset_card": {"state": "present", "vault_asset_id": ASSET_ID, "model_sha256": model},
        },
        "contract_pins": {
            "contract_revision": contract()["revision"],
            "material_schema_version": 8,
            "derived_texture_schema_version": 2,
            "derived_mask_schema_version": 1,
            "binding_schema_version": 2,
            "derived_texture_module": {**{k: v for k, v in contract()["derived_texture"].items()}, "tracking": "workspace_pinned"},
            "derived_mask_module": {**{k: v for k, v in contract()["derived_mask"].items()}, "tracking": "workspace_pinned"},
            "derived_texture_bindings_module": {**{k: v for k, v in contract()["derived_texture_bindings"].items()}, "tracking": "workspace_pinned"},
            "source_graph_bundle_module": {**{k: v for k, v in contract()["source_graph_bundle"].items()}, "tracking": "workspace_pinned"},
        },
        "bindings": {
            "schema_version": 2,
            "material_schema_version": 8,
            "entries": [
                {"slot": 5, "family": "normal_pair", "record_index": 0},
                {"slot": 8, "family": "normal_pair", "record_index": 1},
                {"slot": 1, "family": "mask", "record_index": 0},
            ],
        },
        "attestations": [
            pair_attestation(5, 0, A_GUID, B_GUID, A_PNG, A_META, A_CAP, B_PNG, B_META, B_CAP,
                             PAIR0_ID, PAIR0_STORAGE,
                             [hash_text("pair0-mip-0"), hash_text("pair0-mip-1"), hash_text("pair0-mip-2")]),
            pair_attestation(8, 1, C_GUID, D_GUID, C_PNG, C_META, C_CAP, D_PNG, D_META, D_CAP,
                             PAIR1_ID, PAIR1_STORAGE,
                             [hash_text("pair1-mip-0"), hash_text("pair1-mip-1"), hash_text("pair1-mip-2")]),
            mask_attestation(),
        ],
    }


def encoded(value):
    return (json.dumps(value, ensure_ascii=False, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf-8")


class PublisherTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.importer = publisher._load_importer(IMPORTER_SCRIPTS)

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.work = Path(self.temporary.name).resolve()
        self.vault = self.work / "vault"
        (self.vault / "metadata").mkdir(parents=True)
        self.sidecar_path = self.work / "sidecar.json"
        self.sidecar_path.write_bytes(json.dumps(sidecar_document(), sort_keys=True).encode())
        self.entry = self.write_pack()

    def card(self):
        return {
            "id": ASSET_ID,
            "names": {"fr": "Montagne"},
            "descriptions": {"fr": "Synthèse"},
            "taxonomy": {"family": "architecture", "subtype": "unknown"},
            "tags": ["mountain"],
            "readiness": {"metadata_ready": True},
            "missing": [],
            "model_path": "normalized/test/model.glb",
            "model_sha256": MODEL,
            "source_prefab": {"guid": GUID, "path": "Assets/test/SM_Mountain_C.prefab"},
        }

    def other_card(self):
        return {
            "id": OTHER_ID,
            "names": {"fr": "Rocher"},
            "descriptions": {"fr": "Témoin"},
            "taxonomy": {"family": "props", "subtype": "unknown"},
            "tags": ["rock"],
            "readiness": {"metadata_ready": True},
            "missing": [],
            "model_path": "normalized/test/rock.glb",
            "model_sha256": OTHER_MODEL,
            "source_prefab": {"guid": OTHER_GUID, "path": "Assets/test/SM_Rock.prefab"},
        }

    def details(self, cards=None, mutate=None):
        cards = cards if cards is not None else [self.card(), self.other_card()]
        document = {
            "schema": "openrpg.asset-import-details",
            "schema_version": 1,
            "pack_id": PACK,
            "assets": cards,
            "duplicate_groups": [],
            "capabilities": {"vault_adapter": "available", "studio_adapter": "unavailable", "runtime_adapter": "unavailable"},
        }
        if mutate is not None:
            mutate(document)
        return document

    def write_pack(self, details=None):
        details = details if details is not None else self.details()
        profiles = {"schema_version": 1, "profiles": [{"external_id": card["id"]} for card in details["assets"]]}
        revision = self.importer.content_hash({"profiles": profiles, "details": details})
        snapshot = self.vault / "metadata" / "asset-import-revisions" / PACK / revision
        snapshot.mkdir(parents=True, exist_ok=True)
        profiles_raw, details_raw = encoded(profiles), encoded(details)
        (snapshot / "profiles.v1.json").write_bytes(profiles_raw)
        (snapshot / "details.v1.json").write_bytes(details_raw)
        entry = {
            "revision": revision,
            "path": f"metadata/asset-import-revisions/{PACK}/{revision}",
            "files": {"details.v1.json": storage.sha(details_raw), "profiles.v1.json": storage.sha(profiles_raw)},
            "transaction": "0" * 32,
            "history": [],
        }
        self.registry_path().write_bytes(encoded({"schema_version": 1, "packs": {PACK: entry}}))
        return entry

    def registry_path(self):
        return self.vault / "metadata" / "asset-import-registry.v1.json"

    def registry_bytes(self):
        return self.registry_path().read_bytes()

    def registry(self):
        return storage.decode_json(self.registry_bytes())

    def revision_dirs(self):
        root = self.vault / "metadata" / "asset-import-revisions" / PACK
        return sorted(path.name for path in root.iterdir()) if root.exists() else []

    def plan(self, **overrides):
        entry = self.registry()["packs"][PACK]
        value = {
            "schema": publisher.PLAN_SCHEMA,
            "vault": str(self.vault),
            "pack_id": PACK,
            "asset_id": ASSET_ID,
            "base_revision": entry["revision"],
            "expected_registry_sha256": storage.sha(self.registry_bytes()),
            "expected_profiles_sha256": entry["files"]["profiles.v1.json"],
            "expected_details_sha256": entry["files"]["details.v1.json"],
            "sidecar_path": str(self.sidecar_path),
            "sidecar_sha256": storage.sha(self.sidecar_path.read_bytes()),
            "contract": contract(),
        }
        value.update(overrides)
        return value

    def publish(self, plan=None, **overrides):
        plan = dict(plan) if plan is not None else self.plan(**overrides)
        path = self.work / "plan.json"
        path.write_bytes(encoded(plan))
        return publisher.publish(self.vault, path, importer_scripts=IMPORTER_SCRIPTS, repo_root=REPO)

    def assert_refused(self, fragment, plan=None, **overrides):
        before_registry = self.registry_bytes()
        before_dirs = self.revision_dirs()
        with self.assertRaisesRegex(ValueError, fragment):
            self.publish(plan, **overrides)
        self.assertEqual(self.registry_bytes(), before_registry)
        self.assertEqual(self.revision_dirs(), before_dirs)

    def rewrite_sidecar(self, document):
        self.sidecar_path.write_bytes(json.dumps(document, sort_keys=True).encode())
        return storage.sha(self.sidecar_path.read_bytes())

    # ------------------------------------------------------------------ success

    def test_publishes_one_pinned_sidecar_and_preserves_every_other_card(self):
        base_details = (self.vault / self.entry["path"] / "details.v1.json").read_bytes()
        result = self.publish()
        self.assertEqual(result["status"], "published")
        self.assertEqual(result["anchors"], 3)
        self.assertEqual(result["qualification"], "not_qualified")
        registry = self.registry()
        entry = registry["packs"][PACK]
        self.assertEqual(entry["revision"], result["revision"])
        self.assertNotEqual(entry["revision"], self.entry["revision"])
        self.assertEqual(entry["path"], f"metadata/asset-import-revisions/{PACK}/{entry['revision']}")
        self.assertEqual(set(entry["files"]), {"details.v1.json", "profiles.v1.json"})
        self.assertEqual(entry["history"][0]["revision"], self.entry["revision"])
        details = storage.decode_json((self.vault / entry["path"] / "details.v1.json").read_bytes())
        card = next(row for row in details["assets"] if row["id"] == ASSET_ID)
        other = next(row for row in details["assets"] if row["id"] == OTHER_ID)
        self.assertEqual(card["derived_texture_attestations"], {
            "schema_version": 1,
            "path": f"{entry['path']}/{publisher.SIDECAR_NAME}",
            "sha256": result["sidecar"]["sha256"],
        })
        self.assertEqual(other["id"], OTHER_ID)
        self.assertNotIn("derived_texture_attestations", other)
        sidecar = (self.vault / entry["path"] / publisher.SIDECAR_NAME).read_bytes()
        self.assertEqual(sidecar, self.sidecar_path.read_bytes())
        self.assertEqual((self.vault / self.entry["path"] / "details.v1.json").read_bytes(), base_details)
        self.assertEqual(sorted(self.revision_dirs()), sorted([self.entry["revision"], entry["revision"]]))
        self.assertFalse((self.vault / "metadata" / "asset-import.lock").exists())
        self.assertEqual([name for name in self.revision_dirs() if name.startswith(".")], [])
        journals = list((self.vault / "metadata" / "asset-import-attestation-history").glob("*.json"))
        self.assertEqual(len(journals), 1)
        journal = storage.decode_json(journals[0].read_bytes())
        self.assertEqual(journal["state"], "committed")
        self.assertEqual(journal["sidecar_sha256"], result["sidecar"]["sha256"])
        self.assertEqual(journal["previous"]["revision"], self.entry["revision"])
        self.assertEqual(journal["next"]["revision"], entry["revision"])

    def test_other_pack_entries_are_not_rewritten(self):
        registry = self.registry()
        other = {
            "revision": "1" * 64,
            "path": f"metadata/asset-import-revisions/other.pack/{'1' * 64}",
            "files": {"details.v1.json": "2" * 64, "profiles.v1.json": "3" * 64},
            "transaction": "4" * 32,
            "history": [],
        }
        registry["packs"]["other.pack"] = other
        self.registry_path().write_bytes(encoded(registry))
        self.publish()
        self.assertEqual(self.registry()["packs"]["other.pack"], other)

    def test_replay_against_the_published_state_is_unchanged(self):
        first = self.publish()
        registry_before = self.registry_bytes()
        entry = self.registry()["packs"][PACK]
        result = self.publish(plan={
            "schema": publisher.PLAN_SCHEMA,
            "vault": str(self.vault),
            "pack_id": PACK,
            "asset_id": ASSET_ID,
            "base_revision": entry["revision"],
            "expected_registry_sha256": storage.sha(registry_before),
            "expected_profiles_sha256": entry["files"]["profiles.v1.json"],
            "expected_details_sha256": entry["files"]["details.v1.json"],
            "sidecar_path": str(self.sidecar_path),
            "sidecar_sha256": storage.sha(self.sidecar_path.read_bytes()),
            "contract": contract(),
        })
        self.assertEqual(result["status"], "unchanged")
        self.assertEqual(result["revision"], first["revision"])
        self.assertEqual(self.registry_bytes(), registry_before)
        self.assertEqual(len(self.revision_dirs()), 2)

    def test_exact_installed_revision_is_reused_after_a_simulated_crash(self):
        self.publish()
        published = self.registry()["packs"][PACK]
        self.registry_path().write_bytes(encoded({"schema_version": 1, "packs": {PACK: self.entry}}))
        result = self.publish()
        self.assertEqual(result["status"], "published")
        self.assertEqual(result["revision"], published["revision"])
        self.assertEqual(len(self.revision_dirs()), 2)

    # ------------------------------------------------------------------ refusals

    def test_altered_sidecar_bytes_are_refused_before_any_write(self):
        plan = self.plan()
        self.sidecar_path.write_bytes(self.sidecar_path.read_bytes() + b" ")
        self.assert_refused("Sidecar bytes differ from the plan pin", plan)

    def test_identity_is_recomputed_and_a_consistent_forgery_is_refused(self):
        document = sidecar_document()
        forged = "aa" * 32
        document["attestations"][0]["record"]["identity"] = forged
        document["attestations"][0]["anchor"]["identity"] = forged
        pin = self.rewrite_sidecar(document)
        self.assert_refused("anchor identity differs from its recomputation", sidecar_sha256=pin)

    def test_private_sidecar_is_refused(self):
        document = sidecar_document()
        document["private_only"] = True
        pin = self.rewrite_sidecar(document)
        self.assert_refused("Sidecar is private", sidecar_sha256=pin)

    def test_sidecar_bound_to_another_guid_is_refused(self):
        document = sidecar_document()
        document["asset"]["source_guid"] = OTHER_GUID
        pin = self.rewrite_sidecar(document)
        self.assert_refused("bound to another pack, card or source GUID", sidecar_sha256=pin)

    def test_sampler_drift_is_refused(self):
        document = sidecar_document()
        document["attestations"][0]["record"]["sampler"]["anisotropy"] = 2
        pin = self.rewrite_sidecar(document)
        self.assert_refused("sampler is not the pinned declaration", sidecar_sha256=pin)

    def test_boolean_sampler_wrap_is_refused(self):
        document = sidecar_document()
        document["attestations"][0]["record"]["sampler"]["wrap"] = [False, 0, 0]
        pin = self.rewrite_sidecar(document)
        self.assert_refused("sampler is not the pinned declaration", sidecar_sha256=pin)

    def test_channel_map_drift_is_refused(self):
        document = sidecar_document()
        document["attestations"][0]["record"]["channel_map"]["r"] = {"source": "a", "channel": "g"}
        pin = self.rewrite_sidecar(document)
        self.assert_refused("channel map is not the admitted layout", sidecar_sha256=pin)

    def test_source_path_escape_is_refused(self):
        document = sidecar_document()
        document["attestations"][0]["sources"][0]["png"]["vault_path"] = "originals/../secret.png"
        pin = self.rewrite_sidecar(document)
        self.assert_refused("confined Vault-relative path", sidecar_sha256=pin)

    def test_invalid_history_is_refused_before_installing_a_revision(self):
        registry = self.registry()
        registry["packs"][PACK]["history"] = [{"revision": "not-a-hash", "path": "x", "files": {}}]
        self.registry_path().write_bytes(encoded(registry))
        self.assert_refused("Invalid historical revision")

    def test_unknown_sidecar_field_is_refused(self):
        document = sidecar_document()
        document["fallback"] = True
        pin = self.rewrite_sidecar(document)
        self.assert_refused("unknown field: fallback", sidecar_sha256=pin)

    def test_multibyte_label_is_refused_by_byte_length(self):
        document = sidecar_document()
        document["attestations"][0]["role"] = "é" * 65
        pin = self.rewrite_sidecar(document)
        self.assert_refused("field set is inconsistent with its family", sidecar_sha256=pin)

    def test_duplicate_binding_slot_is_refused(self):
        document = sidecar_document()
        document["bindings"]["entries"][1]["slot"] = 5
        pin = self.rewrite_sidecar(document)
        self.assert_refused("two bindings declare the same authored slot", sidecar_sha256=pin)

    def test_contract_module_drift_is_refused(self):
        changed = contract()
        changed["derived_texture"]["sha256"] = "0" * 64
        self.assert_refused("contract module derived_texture hash differs", contract=changed)

    def test_registry_changed_since_plan_is_refused(self):
        plan = self.plan()
        registry = self.registry()
        registry["packs"]["another.pack"] = {"revision": "0" * 64, "path": "elsewhere", "files": {}}
        self.registry_path().write_bytes(encoded(registry))
        self.assert_refused("Registry changed; prepare a new plan", plan)
        self.assertEqual(len(self.revision_dirs()), 1)

    def test_asset_card_absent_or_duplicated_is_refused(self):
        details = self.details()
        details["assets"][0]["id"] = f"{PACK}.prefab-sm-mountain-c-{OTHER_GUID}"
        self.write_pack(details)
        self.assert_refused("Asset card is absent")
        details = self.details(cards=[self.card(), self.card()])
        self.write_pack(details)
        self.assert_refused("Asset card is duplicated")

    def test_identifier_without_a_guid_suffix_is_refused(self):
        card = self.card()
        card["id"] = f"{PACK}.prefab-sm-mountain-c-nothex"
        details = self.details(cards=[card, self.other_card()])
        self.write_pack(details)
        self.assert_refused("does not bind a source GUID", asset_id=card["id"])

    def test_second_sidecar_for_the_same_card_is_refused(self):
        self.publish()
        entry = self.registry()["packs"][PACK]
        document = sidecar_document()
        for attestation in document["attestations"]:
            attestation["role"] = attestation["role"] + "_other"
        pin = self.rewrite_sidecar(document)
        before = self.registry_bytes()
        plan = {
            "schema": publisher.PLAN_SCHEMA,
            "vault": str(self.vault),
            "pack_id": PACK,
            "asset_id": ASSET_ID,
            "base_revision": entry["revision"],
            "expected_registry_sha256": storage.sha(before),
            "expected_profiles_sha256": entry["files"]["profiles.v1.json"],
            "expected_details_sha256": entry["files"]["details.v1.json"],
            "sidecar_path": str(self.sidecar_path),
            "sidecar_sha256": pin,
            "contract": contract(),
        }
        with self.assertRaisesRegex(ValueError, "already carries another attestation pin"):
            self.publish(plan)
        self.assertEqual(self.registry_bytes(), before)

    def test_conflicting_existing_revision_is_refused(self):
        self.publish()
        published = self.registry()["packs"][PACK]
        self.registry_path().write_bytes(encoded({"schema_version": 1, "packs": {PACK: self.entry}}))
        target = self.vault / published["path"] / publisher.SIDECAR_NAME
        target.write_bytes(b"tampered")
        self.assert_refused("already exists with different bytes")
        self.assertEqual(len(self.revision_dirs()), 2)

    def test_foreign_publication_lock_is_refused(self):
        (self.vault / "metadata" / "asset-import.lock").write_text(f"{os.getpid() + 1}\n", encoding="ascii")
        self.assert_refused("Import lock exists; inspect owner before retrying")

    def test_plan_for_another_vault_is_refused(self):
        self.assert_refused("publication plan Vault differs", vault=str(self.work / "other"))


if __name__ == "__main__":
    unittest.main()
