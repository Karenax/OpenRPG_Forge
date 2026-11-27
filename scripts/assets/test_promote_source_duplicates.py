"""Tests for same-identity source-card promotion into converted models."""
import hashlib
import json
import os
import tempfile
import unittest
from pathlib import Path

import promote_source_duplicates as promote

PACK = "demo"
IDENT = "demo.prefab-barrel-1"
OTHER = "demo.prefab-crate-1"


def sha_bytes(raw):
    return hashlib.sha256(raw).hexdigest()


def write(path, raw):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(raw)
    return path


def canonical(value):
    return (json.dumps(value, indent=2, ensure_ascii=False, sort_keys=True) + "\n").encode()


class PromotionTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.vault = Path(self.tmp.name)
        self.source_card = self._card(IDENT, "barrel")
        self.other_card = self._card(OTHER, "crate")
        self.model_sha = sha_bytes(b"glTF-model")
        model_path = write(self.vault / "models/barrel.glb", b"glTF-model")
        details = {
            "schema": "openrpg.asset-import-details",
            "schema_version": 1,
            "pack_id": PACK,
            "assets": [
                {"id": IDENT, "license": "CC0", "model_path": str(model_path),
                 "model_sha256": self.model_sha, "source_sha256": self.source_card["source_sha256"],
                 "missing": []},
            ],
            "duplicate_groups": [],
        }
        profiles = {"schema_version": 1, "profiles": [
            {"external_id": IDENT, "model_content_sha256": self.model_sha}
        ]}
        write(self.vault / "metadata/rev/details.v1.json", canonical(details))
        write(self.vault / "metadata/rev/profiles.v1.json", canonical(profiles))
        self._write_registry()
        catalog = {"schema": "openrpg.asset-source-support", "schema_version": 1,
                   "private_only": True, "generated_by": "test",
                   "assets": sorted([self.source_card, self.other_card], key=lambda c: c["id"])}
        raw = canonical(catalog)
        write(self.vault / "metadata/support/one/source-support.v1.json", raw)
        write(self.vault / "metadata/asset-source-support-registry.v1.json",
              canonical({"path": "metadata/support/one/source-support.v1.json",
                         "revision": sha_bytes(raw), "schema_version": 1, "sha256": sha_bytes(raw)}))
        self.source_path = self.vault / "metadata/support/one/source-support.v1.json"
        self.ids = self.vault / "ids.json"
        self.ids.write_text(json.dumps([IDENT]), encoding="utf-8")
        self.journal = self.vault / "metadata/promotion.json"

    def tearDown(self):
        os.environ.pop("OPENRPG_PROMOTION_JOURNAL", None)
        self.tmp.cleanup()

    def _card(self, ident, name):
        source = write(self.vault / f"src/{name}.prefab", f"prefab-{name}".encode())
        meta = write(self.vault / f"src/{name}.prefab.meta", f"meta-{name}".encode())
        preview = write(self.vault / f"src/{name}.png", f"png-{name}".encode())
        archive = write(self.vault / "src/archive.bin", b"archive-bytes")
        return {
            "id": ident, "pack_id": PACK, "availability": "source_support",
            "private_only": True, "license": "CC0",
            "source_file": source.relative_to(self.vault).as_posix(),
            "source_sha256": sha_bytes(source.read_bytes()),
            "source_meta_file": meta.relative_to(self.vault).as_posix(),
            "source_meta_sha256": sha_bytes(meta.read_bytes()),
            "preview": preview.relative_to(self.vault).as_posix(),
            "preview_sha256": sha_bytes(preview.read_bytes()),
            "source_archive": archive.relative_to(self.vault).as_posix(),
            "source_archive_bytes": archive.stat().st_size,
            "source_archive_sha256": sha_bytes(archive.read_bytes()),
            "readiness": {"source_preserved": True, "metadata_ready": True,
                          "converted": False, "studio_visible": True},
            "tags": ["source-support", "not-placeable"],
        }

    def _write_registry(self):
        details = self.vault / "metadata/rev/details.v1.json"
        profiles = self.vault / "metadata/rev/profiles.v1.json"
        write(self.vault / "metadata/asset-import-registry.v1.json", canonical({
            "schema_version": 1,
            "packs": {PACK: {"path": "metadata/rev", "revision": "f" * 64,
                             "files": {"details.v1.json": sha_bytes(details.read_bytes()),
                                       "profiles.v1.json": sha_bytes(profiles.read_bytes())}}},
        }))

    def test_promotes_identity_and_preserves_provenance(self):
        record = promote.begin(self.vault, PACK, [IDENT], self.journal)
        self.assertEqual(record["state"], "source_cards_removed_model_not_yet_published")
        stage = self.vault / "metadata/stage"
        plan = promote.build_stage(self.vault, PACK, [IDENT], stage, self.journal, record)
        os.environ["OPENRPG_PROMOTION_JOURNAL"] = str(self.journal)
        result = promote.model_import.apply(self.vault, stage)
        self.assertEqual(result["status"], "applied")
        finished = promote.finalize(self.vault, PACK, self.journal)
        self.assertEqual(finished["state"], "committed")
        self.assertEqual(finished["model_revision"], plan["revision"])
        registry = json.loads((self.vault / "metadata/asset-import-registry.v1.json").read_text(encoding="utf-8"))
        entry = registry["packs"][PACK]
        self.assertEqual(entry["revision"], plan["revision"])
        published = json.loads((self.vault / entry["path"] / "details.v1.json").read_text(encoding="utf-8"))
        card = published["assets"][0]
        self.assertEqual(card["source_support_provenance"], self.source_card)
        pointer = json.loads((self.vault / "metadata/asset-source-support-registry.v1.json").read_text(encoding="utf-8"))
        catalog = json.loads((self.vault / pointer["path"]).read_text(encoding="utf-8"))
        self.assertEqual([c["id"] for c in catalog["assets"]], [OTHER])

    def test_refuses_a_licence_mismatch_and_another_identity(self):
        self.source_card["license"] = "Proprietary"
        raw = canonical({"schema": "openrpg.asset-source-support", "schema_version": 1,
                         "private_only": True, "generated_by": "test",
                         "assets": sorted([self.source_card, self.other_card], key=lambda c: c["id"])})
        self.source_path.write_bytes(raw)
        write(self.vault / "metadata/asset-source-support-registry.v1.json",
              canonical({"path": "metadata/support/one/source-support.v1.json",
                         "revision": sha_bytes(raw), "schema_version": 1, "sha256": sha_bytes(raw)}))
        with self.assertRaisesRegex(ValueError, "Licence"):
            promote.begin(self.vault, PACK, [IDENT], self.journal)
        self.source_card["license"] = "CC0"
        with self.assertRaisesRegex(ValueError, "absent"):
            promote.begin(self.vault, PACK, ["demo.prefab-missing"], self.journal)

    def test_recover_restores_the_previous_pointer_before_publication(self):
        record = promote.begin(self.vault, PACK, [IDENT], self.journal)
        promote.build_stage(self.vault, PACK, [IDENT], self.vault / "metadata/stage", self.journal, record)
        recovered = promote.recover(self.vault, PACK, self.journal)
        self.assertEqual(recovered["state"], "source_cards_restored")
        pointer = json.loads((self.vault / "metadata/asset-source-support-registry.v1.json").read_text(encoding="utf-8"))
        catalog = json.loads((self.vault / pointer["path"]).read_text(encoding="utf-8"))
        self.assertEqual({c["id"] for c in catalog["assets"]}, {IDENT, OTHER})


if __name__ == "__main__":
    unittest.main()
