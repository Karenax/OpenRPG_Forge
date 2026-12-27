"""Read-only preflight for a proposed URP/HDRP coexistence relationship.

This is not a publication plan, approval, migration, or product qualification.
It never changes the Vault or creates an applicable stage. Existing retired IDs
remain retired; a proposed new ID does not acquire any right to publication.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import stat
import sys

import vault_storage

SCHEMA = "openrpg.pipeline-coexistence-preflight.v1"
HEX = re.compile(r"[0-9a-f]{64}\Z")
GUID = re.compile(r"[0-9a-f]{32}\Z")
ID = re.compile(r"[a-z0-9][a-z0-9._-]{0,199}\Z")


def fail(message):
    raise ValueError(message)


def pin(value, label):
    if not isinstance(value, str) or not HEX.fullmatch(value):
        fail(f"invalid {label} SHA-256")
    return value


def ident(value, label):
    if not isinstance(value, str) or not ID.fullmatch(value) or ".." in value:
        fail(f"invalid {label} ID")
    return value


def guid(value, label):
    if not isinstance(value, str) or not GUID.fullmatch(value):
        fail(f"invalid {label} GUID")
    return value


def bytes_hash(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def no_links(path):
    """Reject symlinks and Windows reparse points, including ancestors."""
    path = Path(path).absolute()
    for part in reversed((*path.parents, path)):
        info = os.lstat(part)
        if stat.S_ISLNK(info.st_mode) or getattr(info, "st_file_attributes", 0) & 0x400:
            fail("link or reparse point refused: " + str(part))
    return path


def work_file(root, value):
    root = no_links(root)
    path = Path(value)
    if not path.is_absolute() or ".." in path.parts or not path.is_relative_to(root):
        fail("candidate path outside work root")
    path = no_links(path)
    if not path.is_file():
        fail("candidate is not a file")
    return path


def vault_file(root, value):
    path = Path(value)
    if not path.is_absolute():
        path = root / path
    # The storage reader rejects links and bounds every component to the Vault.
    return vault_storage.confined(root, path)


def validate_binding(plan, owners, historical, active_ids, support_ids):
    """Validate identities and source metadata without touching a filesystem."""
    if not isinstance(plan, dict) or plan.get("schema") != SCHEMA:
        fail("unsupported coexistence plan")
    pack = ident(plan.get("pack_id"), "pack")
    proposed = ident(plan.get("proposed_id"), "proposed")
    if not proposed.startswith(pack + "."):
        fail("proposed ID does not belong to pack")
    if proposed in active_ids or proposed in historical or proposed in support_ids:
        fail("proposed ID collides with existing or retired identity")
    source = plan.get("source")
    if not isinstance(source, dict) or source.get("pipeline") != "HDRP":
        fail("explicit HDRP source required")
    for key in ("prefab_guid", "fbx_guid", "material_guid", "shader_guid"):
        guid(source.get(key), key)
    for key in ("prefab_sha256", "fbx_sha256", "material_sha256", "archive_sha256"):
        pin(source.get(key), key)
    if not isinstance(source.get("license"), str) or not source["license"].strip():
        fail("source licence reference required")
    lods = plan.get("lods")
    if not isinstance(lods, list) or len(lods) != 2 or any(not isinstance(x, dict) for x in lods):
        fail("exactly two LOD entries required")
    if any(type(x.get("level")) is not int for x in lods) or {x["level"] for x in lods} != {0, 1}:
        fail("LOD levels must be unique 0 and 1")
    if len({x.get("owner_id") for x in lods}) != 2 or len({x.get("retired_alias_id") for x in lods}) != 2:
        fail("distinct owners and retired aliases required")
    if {x.get("owner_id") for x in lods} & {x.get("retired_alias_id") for x in lods}:
        fail("owner and retired identities overlap")
    if len({x.get("candidate_sha256") for x in lods}) != 2:
        fail("candidate LOD hashes must be distinct")
    for lod in lods:
        owner_id = ident(lod.get("owner_id"), "owner")
        retired = ident(lod.get("retired_alias_id"), "retired alias")
        pin(lod.get("owner_model_sha256"), "owner model")
        pin(lod.get("candidate_sha256"), "candidate")
        if proposed in (owner_id, retired) or historical.get(retired) != owner_id:
            fail("historical alias does not resolve to expected owner")
        owner = owners.get(owner_id)
        if not isinstance(owner, dict) or owner.get("model_sha256") != lod["owner_model_sha256"]:
            fail("owner model pin changed")
        if owner.get("model_path") != lod.get("owner_model_path"):
            fail("owner model path changed")
        if owner.get("license") != source["license"]:
            fail("licence differs from owner")
        if "/urp/" not in str(owner.get("source_prefab", "")).replace("\\", "/").lower():
            fail("owner source is not explicitly URP")
        source_aliases = owner.get("consolidated_sources", [])
        variant_aliases = owner.get("consolidated_variants", [])
        if not isinstance(source_aliases, list) or not isinstance(variant_aliases, list):
            fail("malformed historical alias list")
        aliases = source_aliases + variant_aliases
        if any(not isinstance(item, dict) for item in aliases):
            fail("malformed historical alias")
        found = [x for x in aliases if x.get("retired_id") == retired]
        if len(found) != 1 or found[0].get("source_variation") != {"kind": "converted_counterpart"}:
            fail("unique supported historical source alias required")
        old = found[0].get("original_detail")
        if not isinstance(old, dict):
            fail("malformed original source detail")
        if old.get("id") != retired or old.get("source_guid") != source["prefab_guid"] or old.get("source_sha256") != source["prefab_sha256"]:
            fail("historical prefab identity differs")
        if old.get("source_archive_sha256") != source["archive_sha256"]:
            fail("historical source archive differs")
        if old.get("license") != source["license"]:
            fail("historical source licence differs")
        if "/hdrp (default)/" not in str(old.get("source_asset_path", "")).replace("\\", "/").lower():
            fail("alias source is not explicitly HDRP")
        components = old.get("source_components")
        if not isinstance(components, list) or len(components) != 1 or not isinstance(components[0], dict):
            fail("expected exactly one source mesh component")
        component = components[0]
        if not isinstance(component.get("lod"), dict):
            fail("malformed source LOD")
        if (component.get("mesh_guid") != source["fbx_guid"] or component.get("mesh_sha256") != source["fbx_sha256"]
                or component.get("mesh_fileid") != lod.get("mesh_fileid") or component.get("mesh_name") != lod.get("mesh_name")
                or component.get("lod", {}).get("level") != lod["level"]):
            fail("source mesh or LOD differs from alias")
        mats = old.get("source_materials")
        if not isinstance(mats, list) or len(mats) != 1 or not isinstance(mats[0], dict):
            fail("expected exactly one source material")
        material = mats[0]
        if (material.get("guid") != source["material_guid"] or material.get("sha256") != source["material_sha256"]
                or material.get("shader_guid") != source["shader_guid"]):
            fail("source material or shader differs from alias")
    return True


def importer_module(path):
    scripts = no_links(path)
    source = no_links(scripts / "asset_import.py")
    sys.path.insert(0, str(scripts))
    spec = importlib.util.spec_from_file_location("coexistence_canonical_importer", source)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def run(plan, vault, work_root, importer):
    """Re-read existing canonical snapshots and physical/logical model pins."""
    if not isinstance(plan, dict):
        fail("coexistence plan must be an object")
    vault, work_root = no_links(vault), no_links(work_root)
    if work_root == vault or work_root.is_relative_to(vault):
        fail("work root must be outside the Vault")
    registry_path = no_links(vault / "metadata/asset-import-registry.v1.json")
    support_path = no_links(vault / "metadata/asset-source-support-registry.v1.json")
    registry_pin = pin(plan.get("registry_sha256"), "registry")
    support_pin = pin(plan.get("source_support_registry_sha256"), "source support registry")
    if bytes_hash(registry_path) != registry_pin or bytes_hash(support_path) != support_pin:
        fail("registry snapshot changed")
    registry = importer.registry(vault)
    owners, historical = importer.promotion_consolidated_index(vault)
    active_ids = set()
    owner_pack_id = ident(plan.get("owner_pack_id"), "owner pack")
    owner_pack_ids = set()
    checked_snapshots = []
    for pack_id, entry in registry["packs"].items():
        details_path = vault_file(vault, vault / entry["path"] / "details.v1.json")
        if bytes_hash(details_path) != entry["files"]["details.v1.json"]:
            fail("active details changed")
        checked_snapshots.append((details_path, entry["files"]["details.v1.json"]))
        doc = importer.read(details_path, max_bytes=256 * 1024 * 1024)
        for item in doc["assets"]:
            if item["id"] in active_ids:
                fail("duplicate active identity")
            active_ids.add(item["id"])
            if pack_id == owner_pack_id:
                owner_pack_ids.add(item["id"])
    pack = registry["packs"].get(owner_pack_id)
    if not pack or pack.get("revision") != plan.get("owner_pack_revision"):
        fail("owner pack revision changed")
    # Verify both profile and details pins for the owner snapshot.
    for name in ("details.v1.json", "profiles.v1.json"):
        if bytes_hash(vault_file(vault, vault / pack["path"] / name)) != pack["files"][name]:
            fail("owner snapshot pin changed")
    pointer = importer.read(support_path)
    support_catalog = vault_file(vault, vault / pointer["path"])
    if bytes_hash(support_catalog) != pointer["sha256"]:
        fail("source support snapshot changed")
    support_doc = importer.read(support_catalog, max_bytes=256 * 1024 * 1024)
    support_ids = importer.source_support_identity_set(support_doc)
    validate_binding(plan, owners, historical, active_ids, support_ids)
    if any(row["owner_id"] not in owner_pack_ids for row in plan["lods"]):
        fail("owner does not belong to pinned pack")
    checked = []
    for row in sorted(plan["lods"], key=lambda item: item["level"]):
        old_path = Path(row["owner_model_path"])
        old_digest = vault_storage.digest(vault, old_path)
        if old_digest != row["owner_model_sha256"]:
            fail("owner logical model differs")
        candidate = work_file(work_root, row["candidate_path"])
        if bytes_hash(candidate) != row["candidate_sha256"]:
            fail("candidate changed")
        checked.append((row, candidate, old_path))
    source_files = []
    for label in ("prefab", "fbx", "material"):
        path = work_file(work_root, plan["source"][label + "_path"])
        if bytes_hash(path) != plan["source"][label + "_sha256"]:
            fail("source " + label + " changed")
        source_files.append((label, path))
    # Both aliases must still point at an intact original prefab and archive.
    preserved = set()
    for row in plan["lods"]:
        owner = owners[row["owner_id"]]
        aliases = owner.get("consolidated_sources", []) + owner.get("consolidated_variants", [])
        found = [x for x in aliases if x.get("retired_id") == row["retired_alias_id"]]
        if len(found) != 1 or not isinstance(found[0].get("original_detail"), dict):
            fail("historical alias changed during preflight")
        old = found[0]["original_detail"]
        for field, expected in (("source_file", plan["source"]["prefab_sha256"]),
                                ("source_archive", plan["source"]["archive_sha256"])):
            path = vault_file(vault, old[field])
            preserved.add((path, expected))
    for path, expected in preserved:
        if vault_storage.digest(vault, path) != expected:
            fail("preserved source differs")
    for row, candidate, old_path in checked:
        if bytes_hash(candidate) != row["candidate_sha256"] or vault_storage.digest(vault, old_path) != row["owner_model_sha256"]:
            fail("model changed during preflight")
    for label, path in source_files:
        if bytes_hash(path) != plan["source"][label + "_sha256"]:
            fail("source changed during preflight")
    for path, expected in preserved:
        if vault_storage.digest(vault, path) != expected:
            fail("preserved source changed during preflight")
    if bytes_hash(registry_path) != registry_pin or bytes_hash(support_path) != support_pin or bytes_hash(support_catalog) != pointer["sha256"]:
        fail("registry changed during preflight")
    for name in ("details.v1.json", "profiles.v1.json"):
        if bytes_hash(vault_file(vault, vault / pack["path"] / name)) != pack["files"][name]:
            fail("owner snapshot changed during preflight")
    for path, expected in checked_snapshots:
        if bytes_hash(vault_file(vault, path)) != expected:
            fail("active details changed during preflight")
    return {"status": "READ_ONLY_PREFLIGHT_ONLY_NOT_PUBLISHED", "schema": SCHEMA,
            "proposed_id": plan["proposed_id"], "registry_sha256": registry_pin,
            "source_support_registry_sha256": support_pin, "owner_pack_revision": pack["revision"],
            "lods": [{"level": row["level"], "owner_id": row["owner_id"],
                      "retired_alias_id": row["retired_alias_id"], "owner_model_sha256": row["owner_model_sha256"],
                      "candidate_sha256": row["candidate_sha256"]} for row, _, _ in checked],
            "qualified": False, "studio_qualified": False, "runtime_qualified": False,
            "limitations": ["No publication, migration, selectable LOD, licence entitlement, shader or Unity equivalence is proven.",
                            "Texture dependency closure and semantic-index update require a separate guarded implementation."]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plan", required=True, type=Path)
    parser.add_argument("--vault", required=True, type=Path)
    parser.add_argument("--work-root", required=True, type=Path)
    parser.add_argument("--importer-scripts", required=True, type=Path)
    args = parser.parse_args()
    try:
        plan_path = no_links(args.plan)
        plan_hash = bytes_hash(plan_path)
        plan = json.loads(plan_path.read_text(encoding="utf-8-sig"))
        result = run(plan, args.vault, args.work_root, importer_module(args.importer_scripts))
        if bytes_hash(plan_path) != plan_hash:
            fail("plan changed during preflight")
        result["plan_sha256"] = plan_hash
        print(json.dumps(result, ensure_ascii=False))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, IndexError) as error:
        print(json.dumps({"status": "REFUSED", "reason": str(error)}, ensure_ascii=False))
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
