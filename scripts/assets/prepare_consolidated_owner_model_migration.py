"""Prepare a no-write stage for replacing models under consolidated owner IDs.

The stage is deliberately separate from Vault publication. It updates only the
owner model pins and derived measurements, preserving owner IDs, source cards,
consolidated aliases, licenses, and unqualified Studio/runtime state.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import sys
import uuid


SCHEMA = "openrpg.consolidated-owner-model-migration-stage.v2"
PLAN_SCHEMA = "openrpg.consolidated-owner-model-migration-input.v2"
SOURCE_EXTRACTION_SCHEMA = "openrpg.haunted-village-hdrp-tombs-source-extraction.v1"
VAULT_MAGIC = b"ORPVLT1\n"
ALIAS_FIELDS = ("consolidated_sources", "consolidated_variants")
SOURCE_FIELDS = ("source_fbx", "source_prefab", "source_catalog", "license", "private_only")
NOT_STUDIO_QUALIFIED = ("studio_visible", "placement_qualified", "runtime_qualified", "full_import")
OFFLINE_GLB_REVIEW_SCHEMA = "openrpg.tomb03-offline-glb-review.v1"
OFFLINE_GLB_REVIEW_STATUS = "offline_glb_integrity_visual_review_complete_scoped_only"


def sha256_bytes(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def sha256_file(path: Path) -> str:
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def encoded(value) -> bytes:
    return (json.dumps(value, ensure_ascii=False, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf-8")


def _write_durable(path: Path, raw: bytes) -> None:
    with Path(path).open("xb") as stream:
        stream.write(raw)
        stream.flush()
        os.fsync(stream.fileno())


def canonical_sha256(value) -> str:
    raw = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"), allow_nan=False).encode("utf-8")
    return sha256_bytes(raw)


def read_json(path: Path):
    raw = Path(path).read_bytes()
    return json.loads(raw.decode("utf-8-sig"), parse_constant=lambda value: (_ for _ in ()).throw(ValueError("nonfinite JSON")))


def confined(root: Path, path: Path, *, strict: bool = True) -> Path:
    root = Path(root).resolve(strict=True)
    result = Path(path).resolve(strict=strict)
    if not result.is_relative_to(root):
        raise ValueError("path escapes its permitted root: " + str(path))
    return result


def _offline_review_file(repo_root: Path, raw_path: str) -> Path:
    if not isinstance(raw_path, str) or not raw_path or not Path(raw_path).is_absolute():
        raise ValueError("offline GLB review evidence path must be absolute")
    for root in (repo_root / ".build", repo_root / "Preuves-et-analyses" / "rapports"):
        if not root.is_dir():
            continue
        try:
            return confined(root, Path(raw_path), strict=True)
        except ValueError:
            continue
    raise ValueError("offline GLB review evidence escapes approved local evidence roots")


def _validate_offline_glb_review(repo_root: Path, plan: dict, validated: list[dict]) -> dict | None:
    review_ref = plan.get("offline_glb_review")
    if review_ref is None:
        return None
    if not isinstance(review_ref, dict) or set(review_ref) != {"receipt", "reviewed_input_plan"}:
        raise ValueError("offline GLB review reference shape is invalid")
    receipt_ref, base_plan_ref = review_ref["receipt"], review_ref["reviewed_input_plan"]
    for ref, label in ((receipt_ref, "receipt"), (base_plan_ref, "reviewed input plan")):
        if (not isinstance(ref, dict) or set(ref) != {"path", "sha256"}
                or not isinstance(ref.get("path"), str) or not ref["path"]
                or not isinstance(ref.get("sha256"), str)
                or not re.fullmatch(r"[0-9a-f]{64}", ref["sha256"])):
            raise ValueError("offline GLB review " + label + " pin is invalid")

    base_plan_path = confined(repo_root / ".build", Path(base_plan_ref["path"]), strict=True)
    if sha256_file(base_plan_path) != base_plan_ref["sha256"]:
        raise ValueError("reviewed input plan changed")
    base_plan = read_json(base_plan_path)
    current_plan = copy.deepcopy(plan)
    current_plan.pop("offline_glb_review", None)
    if current_plan != base_plan:
        raise ValueError("offline review must be added to an otherwise unchanged input plan")

    receipt_path = _offline_review_file(repo_root, receipt_ref["path"])
    if sha256_file(receipt_path) != receipt_ref["sha256"]:
        raise ValueError("offline GLB review receipt hash differs")
    review = read_json(receipt_path)
    if not isinstance(review, dict):
        raise ValueError("offline GLB review receipt is not a JSON object")
    if (review.get("schema") != OFFLINE_GLB_REVIEW_SCHEMA
            or review.get("status") != OFFLINE_GLB_REVIEW_STATUS):
        raise ValueError("offline GLB review schema or status is unsupported")
    scope = review.get("scope")
    if (not isinstance(scope, str) or "read-only" not in scope
            or "no Studio/runtime qualification" not in scope):
        raise ValueError("offline GLB review scope is not limited to read-only evidence")

    stage_info = review.get("stage")
    if (not isinstance(stage_info, dict) or stage_info.get("publication_attempted") is not False
            or stage_info.get("vault_modified") is not False
            or stage_info.get("prepared_status") != "passed_prepared_only"):
        raise ValueError("offline GLB review does not bind an unpublished prepared stage")
    if stage_info.get("input_plan_sha256") != base_plan_ref["sha256"]:
        raise ValueError("offline GLB review input plan differs from the pinned base plan")
    if stage_info.get("base_revision") != base_plan.get("base_revision"):
        raise ValueError("offline GLB review base revision differs from the input plan")
    asset_root = repo_root / ".build" / "asset-conversion"
    reviewed_stage_path = confined(asset_root, Path(stage_info.get("path", "")), strict=True)
    stage_files = {
        "manifest_sha256": reviewed_stage_path / "migration.json",
        "details_sha256": reviewed_stage_path / "details.v1.json",
        "profiles_sha256": reviewed_stage_path / "profiles.v1.json",
    }
    for key, path in stage_files.items():
        if stage_info.get(key) != sha256_file(path):
            raise ValueError("offline GLB review stage pin changed: " + key)
    if stage_info.get("semantic_index") != "not_updated; a full active-catalog hybrid coverage result is required for any later published revision":
        raise ValueError("offline GLB review makes an invalid semantic-index claim")

    prepared_ref = {
        "path": stage_info.get("prepared_receipt"),
        "sha256": stage_info.get("prepared_receipt_sha256"),
    }
    if (not isinstance(prepared_ref["path"], str) or not prepared_ref["path"]
            or not isinstance(prepared_ref["sha256"], str)
            or not re.fullmatch(r"[0-9a-f]{64}", prepared_ref["sha256"])):
        raise ValueError("offline GLB review prepared-stage receipt pin is invalid")
    prepared_path = confined(repo_root / ".build", Path(prepared_ref["path"]), strict=True)
    if sha256_file(prepared_path) != prepared_ref["sha256"]:
        raise ValueError("offline GLB review prepared-stage receipt changed")
    prepared = read_json(prepared_path)
    if (prepared.get("schema") != "openrpg.consolidated-owner-model-migration-local-proof.v2"
            or prepared.get("status") != "passed_prepared_only"):
        raise ValueError("offline GLB review prepared-stage receipt is not a successful local preparation")
    prepared_stage = prepared.get("stage", {})
    if (Path(prepared_stage.get("path", "")).resolve(strict=True) != reviewed_stage_path
            or prepared_stage.get("manifest_sha256") != stage_info["manifest_sha256"]
            or prepared_stage.get("details_sha256") != stage_info["details_sha256"]
            or prepared_stage.get("profiles_sha256") != stage_info["profiles_sha256"]
            or prepared_stage.get("new_revision") != stage_info.get("candidate_revision")):
        raise ValueError("offline GLB review prepared-stage receipt does not match the reviewed stage")

    readiness = review.get("metadata_and_scope", {}).get("readiness", {})
    for field in ("studio_visible", "metadata_ready", "placement_qualified", "runtime_qualified", "full_import"):
        if readiness.get(field) is not False:
            raise ValueError("offline GLB review must keep " + field + " false")
    for field in ("converted", "geometry_measured", "gltf_validated"):
        if readiness.get(field) is not True:
            raise ValueError("offline GLB review omits verified " + field)
    claims = review.get("metadata_and_scope", {}).get("claims_not_established", [])
    for claim in ("Studio visibility", "placement and anchors", "runtime behavior", "full import/product qualification"):
        if claim not in claims:
            raise ValueError("offline GLB review omits unqualified claim: " + claim)
    alignment = review.get("metadata_and_scope", {}).get("description_alignment", "")
    if "Blender renders" not in alignment or "no Forge Studio view was observed" not in alignment:
        raise ValueError("offline GLB review does not distinguish Blender renders from Forge Studio")

    expected_updates = {}
    for update, _, proofs in validated:
        lod = update.get("lod")
        if isinstance(lod, bool) or not isinstance(lod, int) or lod in expected_updates:
            raise ValueError("offline GLB review requires unique integer LODs")
        expected_updates[lod] = (update, proofs)
    models = review.get("models")
    if not isinstance(models, list) or len(models) != len(expected_updates):
        raise ValueError("offline GLB review model set differs from the migration")
    by_lod = {}
    for model in models:
        lod = model.get("lod") if isinstance(model, dict) else None
        if isinstance(lod, bool) or not isinstance(lod, int) or lod not in expected_updates or lod in by_lod:
            raise ValueError("offline GLB review LOD set is invalid")
        update, proofs = expected_updates[lod]
        if (model.get("sha256") != update.get("candidate_model_sha256")
                or model.get("source_frame_sha256") != proofs.get("source_frame_candidate_sha256")):
            raise ValueError("offline GLB review does not bind the exact LOD candidate and source frame")
        stage_model_path = confined(reviewed_stage_path, reviewed_stage_path / "models" / (model["sha256"] + ".glb"), strict=True)
        if sha256_file(stage_model_path) != model["sha256"]:
            raise ValueError("offline GLB review staged model bytes differ")
        render = model.get("independent_blender_render")
        if (not isinstance(render, dict) or render.get("blender") != "5.2.1 LTS"
                or not isinstance(render.get("observations"), str) or not render["observations"].strip()):
            raise ValueError("offline GLB review lacks an independent Blender 5.2.1 render note")
        render_path = _offline_review_file(repo_root, render.get("path"))
        render_sha = render.get("sha256")
        if (not isinstance(render_sha, str) or not re.fullmatch(r"[0-9a-f]{64}", render_sha)
                or sha256_file(render_path) != render_sha
                or not render_path.read_bytes().startswith(b"\x89PNG\r\n\x1a\n")):
            raise ValueError("offline GLB review render PNG is missing or changed")
        by_lod[lod] = render
    if set(by_lod) != set(expected_updates):
        raise ValueError("offline GLB review omits a migration LOD")
    return {
        "receipt": {"path": str(receipt_path), "sha256": receipt_ref["sha256"]},
        "status": review["status"],
        "scope": scope,
        "reviewer": review.get("reviewer"),
        "models_by_lod": by_lod,
    }


def _safe_owner(value: str) -> str:
    if not isinstance(value, str) or not re.fullmatch(r"[a-z0-9][a-z0-9._:-]{0,199}", value) or ".." in value:
        raise ValueError("invalid owner ID")
    return value


def _load_snapshot(vault: Path, pack_id: str, pins: dict, *, entry_override: dict | None = None):
    vault = Path(vault).resolve(strict=True)
    registry_path = confined(vault, vault / "metadata/asset-import-registry.v1.json")
    registry_bytes = registry_path.read_bytes()
    registry_sha = sha256_bytes(registry_bytes)
    registry = json.loads(registry_bytes)
    if entry_override is None and registry_sha != pins["registry_sha256"]:
        raise ValueError("active registry pin changed")
    entry = entry_override if entry_override is not None else registry.get("packs", {}).get(pack_id)
    if not isinstance(entry, dict) or entry.get("revision") != pins["base_revision"]:
        raise ValueError("active pack revision changed")
    pack_root = confined(vault, vault / entry["path"])
    docs = {}
    for name in ("details.v1.json", "profiles.v1.json"):
        raw = confined(vault, pack_root / name).read_bytes()
        if sha256_bytes(raw) != entry.get("files", {}).get(name) or sha256_bytes(raw) != pins[name.replace(".v1.json", "_sha256")]:
            raise ValueError("active pack snapshot pin changed: " + name)
        docs[name] = json.loads(raw)
    details, profiles = docs["details.v1.json"], docs["profiles.v1.json"]
    if details.get("pack_id") != pack_id:
        raise ValueError("active details pack identity changed")
    detail_rows, profile_rows = details.get("assets"), profiles.get("profiles")
    if not isinstance(detail_rows, list) or not isinstance(profile_rows, list):
        raise ValueError("active detail/profile rows are invalid")
    details_by_id = {card.get("id"): card for card in detail_rows if isinstance(card, dict)}
    profiles_by_id = {profile.get("external_id"): profile for profile in profile_rows if isinstance(profile, dict)}
    if (len(details_by_id) != len(detail_rows) or len(profiles_by_id) != len(profile_rows)
            or set(details_by_id) != set(profiles_by_id)):
        raise ValueError("active owner/profile identities are inconsistent")
    return {
        "vault": vault,
        "registry": registry,
        # A publisher recovery may pass the canonical importer's immutable
        # ``previous`` entry after the pointer has already moved. Its journal
        # pins the original registry bytes; the current registry itself is
        # still read and decoded above, while the pack metadata is re-opened
        # from this explicit retained snapshot.
        "registry_sha256": pins["registry_sha256"] if entry_override is not None else registry_sha,
        "entry": entry,
        "details": details,
        "profiles": profiles,
        "details_by_id": details_by_id,
        "profiles_by_id": profiles_by_id,
        "details_sha256": pins["details_sha256"],
        "profiles_sha256": pins["profiles_sha256"],
    }


def _inspector(importer_scripts: Path | None):
    if importer_scripts is not None:
        sys.path.insert(0, str(Path(importer_scripts).resolve(strict=True)))
    elif os.environ.get("OPENRPG_IMPORTER_SCRIPTS"):
        sys.path.insert(0, str(Path(os.environ["OPENRPG_IMPORTER_SCRIPTS"]).resolve(strict=True)))
    else:
        default = Path.home() / ".codex/skills/openrpg-import-assets/scripts"
        if default.is_dir():
            sys.path.insert(0, str(default.resolve(strict=True)))
    from glb_inspect import inspect  # imported only after tool path resolution
    return inspect


def _official_vault_storage(repo_root: Path):
    reader_path = Path(repo_root) / "scripts/assets/vault_storage.py"
    spec = importlib.util.spec_from_file_location("openrpg_consolidated_migration_vault_storage", reader_path)
    if spec is None or spec.loader is None:
        raise ValueError("official Vault storage reader is unavailable")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _vault_model_identity(vault: Path, path: Path, repo_root: Path) -> dict:
    path = confined(vault, path)
    physical_sha = sha256_file(path)
    with path.open("rb") as stream:
        physical_header = stream.read(8)
    if physical_header == VAULT_MAGIC:
        storage = _official_vault_storage(repo_root)
        descriptor = storage.read_descriptor(Path(vault).resolve(strict=True), path)
        if not isinstance(descriptor, dict):
            raise ValueError("ORPVLT1 model has no valid descriptor")
        logical_sha = storage.digest(Path(vault).resolve(strict=True), path)
        logical_bytes = descriptor["bytes"]
        storage_format = "ORPVLT1"
        if logical_sha != descriptor["sha256"]:
            raise ValueError("ORPVLT1 model logical hash differs from descriptor")
    else:
        logical_sha = physical_sha
        logical_bytes = path.stat().st_size
        storage_format = "raw"
    return {
        "path": str(path),
        "storage_format": storage_format,
        "physical_header_hex": physical_header.hex(),
        "physical_bytes": path.stat().st_size,
        "physical_sha256": physical_sha,
        "logical_bytes": logical_bytes,
        "logical_sha256": logical_sha,
    }


def _validate_previous_model(vault: Path, card: dict, update: dict, repo_root: Path, inspector) -> dict:
    if card.get("model_path") != update.get("expected_old_model_path"):
        raise ValueError("previous active model path changed: " + update["owner_id"])
    identity = _vault_model_identity(vault, Path(card["model_path"]), repo_root)
    path = Path(identity["path"])
    logical_sha = identity["logical_sha256"]
    expected_sha = update["expected_old_model_sha256"]
    if logical_sha != expected_sha or card.get("model_sha256") != expected_sha:
        raise ValueError("previous active model logical pin changed: " + update["owner_id"])
    measured = inspector(path)
    if measured.get("sha256") != expected_sha:
        raise ValueError("official inspector could not reopen the pinned previous model: " + update["owner_id"])
    return {
        **identity,
        "official_inspector_sha256": measured["sha256"],
        "source_graph_present": measured.get("source_graph") is not None,
    }


def _receipt_refs(update: dict) -> dict[str, dict]:
    keys = ("conversion_receipt", "source_frame_receipt", "khronos_report", "inspection_report",
            "source_binding_report", "source_extraction_receipt")
    refs = {key: update[key] for key in keys}
    for label, ref in refs.items():
        if not isinstance(ref, dict) or set(ref) != {"path", "sha256"}:
            raise ValueError("invalid " + label + " reference")
        if (not isinstance(ref["path"], str) or not ref["path"]
                or not isinstance(ref["sha256"], str) or not re.fullmatch(r"[0-9a-f]{64}", ref["sha256"])):
            raise ValueError("invalid " + label + " SHA-256")
    return refs


def _find_source_alias(card: dict, retired_alias_id: str) -> dict:
    aliases = card.get("consolidated_sources", [])
    if not isinstance(aliases, list):
        raise ValueError("owner consolidated_sources is invalid")
    matches = [alias for alias in aliases if alias.get("retired_id") == retired_alias_id]
    if len(matches) != 1:
        raise ValueError("exact retired source alias is not uniquely owned")
    alias = matches[0]
    if alias.get("source_variation") != {"kind": "converted_counterpart"}:
        raise ValueError("source alias is not the expected converted counterpart")
    original = alias.get("original_detail")
    if not isinstance(original, dict) or original.get("id") != retired_alias_id:
        raise ValueError("source alias original detail identity mismatch")
    return original


def _source_frame_asset(frame: dict, retired_alias_id: str) -> dict:
    matches = [asset for asset in frame.get("assets", []) if asset.get("task_id") == retired_alias_id]
    if len(matches) != 1:
        raise ValueError("source-frame receipt does not contain the exact prefab ID")
    return matches[0]


def _source_extraction_row(extraction: dict, guid: str) -> dict:
    matches = [row for row in extraction.get("sources", []) if row.get("guid") == guid]
    if len(matches) != 1:
        raise ValueError("source extraction does not uniquely contain dependency GUID " + guid)
    return matches[0]


def _verify_extracted_dependency(work_root: Path, extraction: dict, guid: str, expected_path: str | None,
                                 expected_role: str) -> dict:
    row = _source_extraction_row(extraction, guid)
    if expected_path is not None and row.get("path") != expected_path:
        raise ValueError("extracted dependency path differs from source provenance: " + guid)
    if expected_role not in row.get("roles", []):
        raise ValueError("extracted dependency role differs from source binding: " + guid)
    files = row.get("files")
    if not isinstance(files, dict) or not {"asset", "asset.meta", "pathname"}.issubset(files):
        raise ValueError("extracted dependency closure is incomplete: " + guid)
    verified = {}
    for key in ("asset", "asset.meta", "pathname"):
        ref = files[key]
        if not isinstance(ref, dict) or set(ref) != {"path", "bytes", "sha256"}:
            raise ValueError("invalid extracted dependency file record: " + guid + "/" + key)
        path = confined(work_root, Path(ref["path"]))
        if sha256_file(path) != ref["sha256"] or path.stat().st_size != ref["bytes"]:
            raise ValueError("extracted dependency file changed: " + guid + "/" + key)
        if key == "asset.meta":
            meta = path.read_text(encoding="utf-8-sig")
            meta_guid = re.search(r"(?m)^guid:\s*([0-9a-f]{32})\s*$", meta)
            if not meta_guid or meta_guid.group(1) != guid:
                raise ValueError("extracted dependency .meta GUID mismatch: " + guid)
            if row.get("meta_sha256") is not None and row["meta_sha256"] != ref["sha256"]:
                raise ValueError("extracted dependency meta pin mismatch: " + guid)
        elif key == "pathname":
            pathname = path.read_bytes()
            expected_pathname = str(row.get("package_path", "")).replace("\\", "/").encode("utf-8")
            if pathname not in (expected_pathname, expected_pathname + b"\n",
                                expected_pathname + b"\x00", expected_pathname + b"\n00"):
                raise ValueError("extracted dependency package path mismatch: " + guid)
        elif row.get("asset_sha256") is not None and row.get("asset_sha256") != ref["sha256"]:
            raise ValueError("extracted dependency asset pin mismatch: " + guid)
        verified[key] = {"path": str(path), "bytes": ref["bytes"], "sha256": ref["sha256"]}
    return {"guid": guid, "path": row.get("path"), "package_path": row.get("package_path"),
            "roles": row.get("roles"), "files": verified}


def _expected_image_hashes(receipt: dict, update: dict, source_binding: dict,
                           source_rows: dict[str, dict]) -> dict[int, str]:
    lod = update["lod"]
    asset = receipt.get("asset", {})
    source_material = source_binding.get("source_materials", {}).get("hdrp", {})
    source_properties = source_material.get("properties", {})
    texture_guids = {}
    for role, slot in (("base_color", "_BaseMap"), ("ormh", "_ORMH"), ("normal", "_NormalMap")):
        binding = source_properties.get(slot)
        if not isinstance(binding, dict) or not re.fullmatch(r"[0-9a-f]{32}", str(binding.get("guid", ""))):
            raise ValueError("source binding report omits texture GUID for " + slot)
        texture_guids[role] = binding["guid"]
    source_png_hashes = {role: source_rows[guid]["files"]["asset"]["sha256"]
                         for role, guid in texture_guids.items()}
    if lod == 0:
        mapping = receipt.get("material_mapping", {})
        source_normal = receipt.get("source_normal_import", {})
        if source_normal.get("texture_guid") != texture_guids["normal"]:
            raise ValueError("native normal capture belongs to another source texture")
        if source_normal.get("source_png_sha256") != source_png_hashes["normal"]:
            raise ValueError("native normal capture differs from extracted source texture")
        if mapping.get("normal_before", {}).get("source_png_sha256") != source_png_hashes["normal"]:
            raise ValueError("pre-transcode normal binding differs from extracted source texture")
        bindings = {
            mapping.get("base_color", {}).get("image_index"): mapping.get("base_color", {}).get("source_png_sha256"),
            mapping.get("metallic_roughness", {}).get("image_index"): mapping.get("metallic_roughness", {}).get("source_png_sha256"),
            mapping.get("normal_after", {}).get("image_index"): mapping.get("normal_after", {}).get("png_sha256"),
        }
        if mapping.get("occlusion", {}).get("image_index") != mapping.get("metallic_roughness", {}).get("image_index"):
            raise ValueError("occlusion and ORMH source bindings diverge")
        if mapping.get("base_color", {}).get("source_png_sha256") != source_png_hashes["base_color"]:
            raise ValueError("BaseMap image differs from extracted source texture")
        if mapping.get("metallic_roughness", {}).get("source_png_sha256") != source_png_hashes["ormh"]:
            raise ValueError("ORMH image differs from extracted source texture")
        if mapping.get("normal_after", {}).get("png_sha256") != receipt.get("output_candidate", {}).get("normal_png_sha256"):
            raise ValueError("transcoded normal image pin differs from candidate receipt")
    else:
        equivalence = receipt.get("dependency_equivalence", {})
        normal = equivalence.get("normal", {})
        normal_transcode = receipt.get("normal_transcode", {})
        material_bindings = equivalence.get("material_bindings", {})
        if equivalence.get("verified") is not True or normal_transcode.get("same_transcoded_normal_image_as_lod0") is not True:
            raise ValueError("LOD1 texture dependency equivalence is not verified")
        if normal.get("texture_guid") != texture_guids["normal"] or normal.get("source_png_sha256") != source_png_hashes["normal"]:
            raise ValueError("LOD1 source normal differs from extracted texture closure")
        if equivalence.get("base_map_source_png_sha256") != source_png_hashes["base_color"]:
            raise ValueError("LOD1 BaseMap differs from extracted source texture")
        if equivalence.get("ormh_source_png_sha256") != source_png_hashes["ormh"]:
            raise ValueError("LOD1 ORMH differs from extracted source texture")
        bindings = {
            material_bindings.get("base_map_image_index"): equivalence.get("base_map_source_png_sha256"),
            material_bindings.get("ormh_image_index"): equivalence.get("ormh_source_png_sha256"),
            material_bindings.get("normal_image_index"): normal_transcode.get("output_png_sha256"),
        }
        candidate_normal_sha = receipt.get("output_candidate", {}).get("normal_png_sha256")
        if (candidate_normal_sha is not None
                and normal_transcode.get("output_png_sha256") != candidate_normal_sha):
            raise ValueError("LOD1 transcoded normal image pin differs from candidate receipt")
    if set(bindings) != {0, 1, 2} or set(bindings.values()) != {
            source_png_hashes["base_color"], source_png_hashes["ormh"],
            (receipt.get("material_mapping", {}).get("normal_after", {}).get("png_sha256")
             if lod == 0 else receipt.get("normal_transcode", {}).get("output_png_sha256"))}:
        raise ValueError("candidate image bindings are incomplete or ambiguous")
    return {index: digest for index, digest in bindings.items()}


def _validate_image_tables(measured_images, receipt_images, report_images,
                           expected_hashes: dict[int, str]) -> None:
    tables = (("official inspection", measured_images), ("conversion receipt", receipt_images),
              ("official inspection report", report_images))
    for label, images in tables:
        if not isinstance(images, list) or len(images) != len(expected_hashes):
            raise ValueError(label + " image list is incomplete")
    if set(expected_hashes) != set(range(len(expected_hashes))) or len(expected_hashes) != 3:
        raise ValueError("source texture closure must bind exactly three indexed images")
    for index, expected_sha in sorted(expected_hashes.items()):
        entries = []
        for label, images in tables:
            image = images[index]
            if not isinstance(image, dict) or image.get("sha256") != expected_sha:
                raise ValueError(label + " image hash differs from source texture closure at index " + str(index))
            dims = image.get("dimensions_px")
            if (not isinstance(dims, list) or len(dims) != 2
                    or any(type(value) is not int or value <= 0 for value in dims)):
                raise ValueError(label + " image dimensions are invalid at index " + str(index))
            entries.append(image)
        for key in ("name", "dimensions_px", "bytes", "mime_type"):
            values = [entry[key] for entry in entries if key in entry]
            if values and any(value != values[0] for value in values[1:]):
                raise ValueError("image table " + key + " differs across receipts at index " + str(index))


def _validate_source_texture_closure(vault: Path, work_root: Path, update: dict, original: dict, component: dict,
                                     receipt: dict, source_binding: dict, extraction: dict,
                                     measured: dict, inspection: dict, inspection_report: dict) -> dict:
    if extraction.get("schema") != SOURCE_EXTRACTION_SCHEMA:
        raise ValueError("source extraction receipt schema mismatch")
    archive = extraction.get("archive", {})
    if (not re.fullmatch(r"[0-9a-f]{64}", str(archive.get("sha256", "")))
            or archive.get("sha256") != archive.get("expected_sha256")):
        raise ValueError("source extraction archive provenance is unverified")
    inventory = extraction.get("inventory_report", {})
    inventory_path = confined(work_root, Path(inventory.get("path", "")))
    if sha256_file(inventory_path) != inventory.get("sha256"):
        raise ValueError("source extraction inventory report changed")
    if source_binding.get("schema") != "openrpg.tomb03-pbr-source-binding.v1":
        raise ValueError("source texture binding report schema mismatch")
    receipt_binding = receipt.get("source_binding_report")
    if receipt_binding is not None:
        if (Path(receipt_binding.get("path", "")).resolve(strict=True)
                != Path(update["source_binding_report"]["path"]).resolve(strict=True)
                or receipt_binding.get("sha256") != update["source_binding_report"]["sha256"]):
            raise ValueError("conversion receipt points to another source binding report")
    elif update["lod"] == 0:
        raise ValueError("LOD0 conversion receipt lacks its source binding report")
    hdrp = source_binding.get("source_materials", {}).get("hdrp", {})
    original_materials = original.get("source_materials", [])
    if len(original_materials) != 1:
        raise ValueError("preserved source alias does not identify one material")
    material = original_materials[0]
    if (hdrp.get("meta_guid") != material.get("guid")
            or hdrp.get("sha256") != material.get("sha256")
            or hdrp.get("shader_guid") != material.get("shader_guid")):
        raise ValueError("source binding material differs from preserved HDRP material")
    binding_material_path = confined(work_root, Path(hdrp.get("path", "")))
    if sha256_file(binding_material_path) != hdrp.get("sha256"):
        raise ValueError("source binding material file differs from its pinned hash")
    extracted_material = _source_extraction_row(extraction, material["guid"])
    if extracted_material.get("files", {}).get("asset", {}).get("sha256") != hdrp.get("sha256"):
        raise ValueError("source binding material differs from extracted source material")
    props = hdrp.get("properties", {})
    slot_guids = {}
    for slot in ("_BaseMap", "_ORMH", "_NormalMap"):
        binding = props.get(slot)
        guid = binding.get("guid") if isinstance(binding, dict) else None
        if not isinstance(guid, str) or not re.fullmatch(r"[0-9a-f]{32}", guid):
            raise ValueError("source material omits exact texture GUID for " + slot)
        slot_guids[slot] = guid
    if "candidate_graph" in source_binding:
        graph = source_binding["candidate_graph"]
        if (not isinstance(graph, dict)
                or graph.get("original_material_guid") != material.get("guid")
                or graph.get("texture_source_guids_by_slot") != [slot_guids["_BaseMap"], slot_guids["_ORMH"], slot_guids["_NormalMap"]]):
            raise ValueError("source graph material-to-texture GUID mapping differs")
    expected_sources = [
        (original.get("source_guid"), original.get("source_asset_path"), "HDRP prefab", original.get("source_sha256")),
        (component.get("mesh_guid"), component.get("mesh_source"), "HDRP FBX", component.get("mesh_sha256")),
        (material.get("guid"), None, "HDRP material", material.get("sha256")),
        (slot_guids["_BaseMap"], None, "_BaseMap", None),
        (slot_guids["_ORMH"], None, "_ORMH", None),
        (slot_guids["_NormalMap"], None, "_NormalMap", None),
        (material.get("shader_guid"), None, "S_BasicTextured graph", None),
    ]
    source_rows = {}
    for guid, path, role, expected_sha in expected_sources:
        if not guid:
            raise ValueError("source dependency GUID is absent for role " + role)
        row = _source_extraction_row(extraction, guid)
        if expected_sha is not None and row.get("files", {}).get("asset", {}).get("sha256") != expected_sha:
            raise ValueError("source extraction hash differs from provenance for " + role)
        verified = _verify_extracted_dependency(work_root, extraction, guid, path, role)
        source_rows[guid] = verified
    original_evidence = original.get("evidence", {})
    manifest_rel = original_evidence.get("package_manifest")
    closure_rel = original_evidence.get("dependency_closure")
    if not isinstance(manifest_rel, str) or not isinstance(closure_rel, str):
        raise ValueError("preserved source package manifest/closure pins are missing")
    manifest_path = confined(vault, Path(vault) / manifest_rel)
    manifest_sha = original_evidence.get("package_manifest_sha256")
    if sha256_file(manifest_path) != manifest_sha:
        raise ValueError("preserved source package manifest changed")
    package_manifest = read_json(manifest_path)
    archive_sha = original.get("source_archive_sha256")
    if (package_manifest.get("archive_sha256") != archive_sha
            or extraction.get("archive", {}).get("sha256") != archive_sha):
        raise ValueError("source extraction does not match preserved source archive")
    closure_path = confined(vault, Path(vault) / closure_rel)
    closure_package_path = str(Path(closure_rel).relative_to(Path(manifest_rel).parent)).replace("\\", "/")
    package_files = package_manifest.get("files", [])
    closure_records = [row for row in package_files if isinstance(row, dict) and row.get("path") == closure_package_path]
    if len(closure_records) != 1 or closure_records[0].get("sha256") != sha256_file(closure_path):
        raise ValueError("preserved source dependency closure is not pinned by its package manifest")
    source_closure = read_json(closure_path)
    if (source_closure.get("schema") != "openrpg.haunted-village-acquired-dependency-closure.v1"
            or source_closure.get("archive_sha256") != archive_sha):
        raise ValueError("preserved source dependency closure archive identity mismatch")
    closure_paths = set(source_closure.get("source_files", []))
    manifest_by_path = {row.get("path"): row for row in package_files if isinstance(row, dict)}
    for guid, _, _, _ in expected_sources:
        row = _source_extraction_row(extraction, guid)
        relative = row.get("package_path")
        if not isinstance(relative, str) or relative not in closure_paths or relative + ".meta" not in closure_paths:
            raise ValueError("Tomb03 source dependency is absent from preserved source closure: " + guid)
        for suffix, key in (("", "asset"), (".meta", "asset.meta")):
            package_row = manifest_by_path.get(relative + suffix)
            extracted_file = row["files"][key]
            if (not isinstance(package_row, dict) or package_row.get("sha256") != extracted_file.get("sha256")
                    or package_row.get("bytes") != extracted_file.get("bytes")):
                raise ValueError("extracted dependency differs from preserved package manifest: " + guid)
    material_path = Path(source_rows[material["guid"]]["files"]["asset"]["path"])
    material_text = material_path.read_text(encoding="utf-8-sig")
    shader_match = re.search(r"m_Shader:\s*\{[^}]*guid:\s*([0-9a-f]{32})", material_text)
    if not shader_match or shader_match.group(1) != material["shader_guid"]:
        raise ValueError("extracted HDRP material does not reference its pinned shader GUID")
    for slot, guid in slot_guids.items():
        pattern = rf"(?ms)^\s*-\s*{re.escape(slot)}:\s*\n\s*m_Texture:\s*\{{[^}}]*guid:\s*([0-9a-f]{{32}})"
        match = re.search(pattern, material_text)
        if not match or match.group(1) != guid:
            raise ValueError("extracted HDRP material texture GUID differs for " + slot)
    expected_hashes = _expected_image_hashes(receipt, update, source_binding, source_rows)
    _validate_image_tables(measured.get("images"), inspection.get("images"), inspection_report.get("images"), expected_hashes)
    return {
        "source_binding_sha256": update["source_binding_report"]["sha256"],
        "source_extraction_receipt_sha256": update["source_extraction_receipt"]["sha256"],
        "texture_image_sha256_by_index": {str(index): digest for index, digest in sorted(expected_hashes.items())},
        "dependencies": [source_rows[guid] for guid, _, _, _ in expected_sources],
    }


def _validate_receipt_and_source(vault: Path, card: dict, update: dict, work_root: Path, inspector):
    owner_id = _safe_owner(update["owner_id"])
    retired_id = _safe_owner(update["retired_alias_id"])
    lod = update.get("lod")
    if lod not in (0, 1):
        raise ValueError("unsupported Tomb03 LOD")
    candidate = confined(work_root, Path(update["candidate_model_path"]))
    if sha256_file(candidate) != update["candidate_model_sha256"]:
        raise ValueError("candidate model hash changed")
    refs = _receipt_refs(update)
    for ref in refs.values():
        path = confined(work_root, Path(ref["path"]))
        if sha256_file(path) != ref["sha256"]:
            raise ValueError("pinned conversion evidence changed: " + str(path))
    receipt = read_json(Path(refs["conversion_receipt"]["path"]))
    frame = read_json(Path(refs["source_frame_receipt"]["path"]))
    khronos_report = read_json(Path(refs["khronos_report"]["path"]))
    inspection_report = read_json(Path(refs["inspection_report"]["path"]))
    source_binding = read_json(Path(refs["source_binding_report"]["path"]))
    source_extraction = read_json(Path(refs["source_extraction_receipt"]["path"]))
    if not isinstance(frame, dict) or frame.get("schema") != "openrpg.haunted-village-hdrp-tombs-source-frame-mapping.v1":
        raise ValueError("source-frame receipt schema mismatch")
    asset = receipt.get("asset", {})
    expected_variant = f"HDRP LOD{lod}"
    if asset.get("name") != "SM_Tomb_03" or asset.get("variant") != expected_variant:
        raise ValueError("conversion receipt names another asset/LOD")
    frame_task_id = asset.get("source_frame_task_id") or asset.get("task_id")
    expected_frame_task_id = _safe_owner(update["source_frame_task_id"])
    if frame_task_id != expected_frame_task_id:
        raise ValueError("conversion receipt points to another source-frame prefab")
    output = receipt.get("output_candidate", {})
    if output.get("sha256") != update["candidate_model_sha256"]:
        raise ValueError("conversion receipt does not bind candidate hash")
    receipt_candidate = Path(output.get("path", "")).resolve(strict=True)
    if receipt_candidate != candidate:
        raise ValueError("conversion receipt points to another candidate path")
    validation = receipt.get("validation", {})
    khronos = validation.get("khronos") or validation.get("khronos_gltf_validator")
    inspection = validation.get("official_glb_inspect")
    if not isinstance(khronos, dict) or khronos.get("errors") != 0 or khronos.get("warnings") != 0:
        raise ValueError("candidate lacks a clean Khronos validation receipt")
    issues = khronos_report.get("issues", {})
    if issues.get("numErrors") != 0 or issues.get("numWarnings") != 0:
        raise ValueError("pinned Khronos report contains errors or warnings")
    if Path(khronos.get("report", "")).resolve(strict=True) != Path(refs["khronos_report"]["path"]).resolve(strict=True):
        raise ValueError("conversion receipt points to another Khronos report")
    if khronos.get("report_sha256") != refs["khronos_report"]["sha256"]:
        raise ValueError("Khronos report hash differs from conversion receipt")
    if not isinstance(inspection, dict):
        raise ValueError("candidate lacks official GLB inspection")
    report_path = inspection.get("report")
    report_hash = inspection.get("report_sha256")
    if Path(report_path or "").resolve(strict=True) != Path(refs["inspection_report"]["path"]).resolve(strict=True):
        raise ValueError("conversion receipt points to another inspection report")
    if report_hash != refs["inspection_report"]["sha256"]:
        raise ValueError("inspection report hash differs from conversion receipt")
    inspected_sha = inspection.get("sha256") or inspection.get("candidate_sha256")
    if inspected_sha != update["candidate_model_sha256"]:
        raise ValueError("official inspection does not bind candidate")
    report_sha = inspection_report.get("sha256") or inspection_report.get("candidate_sha256")
    if report_sha != update["candidate_model_sha256"]:
        raise ValueError("pinned official inspection report binds another candidate")
    receipt_frame_path = asset.get("source_frame_receipt") or asset.get("source_frame_mapping_receipt")
    receipt_frame_sha = asset.get("source_frame_receipt_sha256") or asset.get("source_frame_mapping_receipt_sha256")
    if (Path(receipt_frame_path or "").resolve(strict=True) != Path(refs["source_frame_receipt"]["path"]).resolve(strict=True)
            or receipt_frame_sha != refs["source_frame_receipt"]["sha256"]):
        raise ValueError("conversion receipt points to another source-frame mapping")
    original = _find_source_alias(card, retired_id)
    if original.get("source_guid") != expected_frame_task_id.rsplit("-", 1)[-1]:
        raise ValueError("source-frame task ID does not match preserved prefab GUID")
    frame_lod = _source_frame_asset(frame, expected_frame_task_id)
    source_lods = [row for row in frame_lod.get("lods", []) if row.get("lod") == lod]
    if len(source_lods) != 1:
        raise ValueError("source-frame mapping does not contain exact LOD")
    mapped = source_lods[0]
    frame_candidate_sha = asset.get("source_frame_candidate_sha256")
    if not frame_candidate_sha or frame_candidate_sha != mapped.get("candidate_sha256"):
        # LOD1 stores the source frame hash at the top level; LOD0 stores it in
        # the same field despite its different receipt version.
        raise ValueError("source-frame candidate hash differs from pinned mapping")
    mapped_candidate_path = confined(work_root, Path(mapped.get("candidate", "")))
    if sha256_file(mapped_candidate_path) != mapped.get("candidate_sha256"):
        raise ValueError("source-frame candidate physical hash differs from pinned mapping")
    expected_frame_candidate = asset.get("source_frame_candidate")
    if expected_frame_candidate:
        expected_candidate_path = confined(work_root, Path(expected_frame_candidate))
        if expected_candidate_path != mapped_candidate_path:
            raise ValueError("source-frame candidate path differs from mapping")
    review = frame_lod.get("source_prefab_and_fbx_review", {})
    source_component = original.get("source_components", [])
    if len(source_component) != 1:
        raise ValueError("consolidated alias does not identify one exact source mesh")
    component = source_component[0]
    if (review.get("prefab_guid") != original.get("source_guid")
            or review.get("prefab_sha256") != original.get("source_sha256")
            or review.get("fbx_sha256") != component.get("mesh_sha256")
            or mapped.get("source_mesh_name") != component.get("mesh_name")):
        raise ValueError("source-frame prefab/FBX/LOD does not match preserved alias")
    for receipt_field, alias_field in (("source_prefab_guid", "source_guid"),
                                       ("source_prefab_sha256", "source_sha256"),
                                       ("source_fbx_guid", None),
                                       ("source_fbx_sha256", None),
                                       ("source_mesh_name", None)):
        if receipt_field in asset:
            expected = original.get(alias_field) if alias_field else component.get({
                "source_fbx_guid": "mesh_guid",
                "source_fbx_sha256": "mesh_sha256",
                "source_mesh_name": "mesh_name",
            }[receipt_field])
            if asset[receipt_field] != expected:
                raise ValueError("conversion receipt source identity differs from preserved alias: " + receipt_field)
    source_materials = original.get("source_materials", [])
    material = asset.get("source_material") or receipt.get("material_mapping", {}).get("source_parameters")
    if lod == 1:
        if (len(source_materials) != 1 or not isinstance(material, dict)
                or material.get("guid") != source_materials[0].get("guid")
                or material.get("sha256") != source_materials[0].get("sha256")):
            raise ValueError("LOD1 material does not match preserved source alias")
    else:
        evidence = receipt.get("source_graph_evidence", {})
        if (len(source_materials) != 1
                or evidence.get("material_guid") != source_materials[0].get("guid")
                or evidence.get("hdrp_material_sha256") != source_materials[0].get("sha256")
                or evidence.get("shader_guid") != source_materials[0].get("shader_guid")):
            raise ValueError("LOD0 material does not match preserved source alias")
    measured = inspector(candidate)
    if measured.get("sha256") != update["candidate_model_sha256"]:
        raise ValueError("official inspector returned another candidate hash")
    if measured.get("source_graph") is not None:
        raise ValueError("candidate still requires source-graph Studio/runtime pin")
    if measured.get("unit") != "meter" or measured.get("up_axis") != "y" or measured.get("forward_convention") != "-z":
        raise ValueError("candidate coordinate frame differs from the accepted Forge frame")
    if not measured.get("materials") or measured.get("mesh_instances", 0) <= 0:
        raise ValueError("candidate model has no measured render mesh/material")
    if measured["dimensions"] != inspection.get("dimensions_m"):
        raise ValueError("official inspector dimensions disagree with conversion receipt")
    for key in ("mesh_instances", "vertices", "triangles", "materials"):
        if measured.get(key) != inspection.get(key):
            raise ValueError("official inspector metric differs from conversion receipt: " + key)
    if inspection_report.get("dimensions") != measured.get("dimensions"):
        raise ValueError("pinned inspection report dimensions differ from fresh inspection")
    for key in ("mesh_instances", "vertices", "triangles", "materials", "images"):
        if key in inspection_report and inspection_report.get(key) != measured.get(key):
            raise ValueError("pinned inspection report metric differs from fresh inspection: " + key)
    texture_closure = _validate_source_texture_closure(
        Path(vault), work_root, update, original, component, receipt, source_binding,
        source_extraction, measured, inspection, inspection_report
    )
    return measured, {
        **{key: {"path": ref["path"], "sha256": ref["sha256"]} for key, ref in refs.items()},
        "source_frame_candidate_sha256": frame_candidate_sha,
        "source_texture_closure": texture_closure,
    }


def _rewrite_offline_blender_description(descriptions: dict, lod: int, owner_id: str) -> dict:
    if not isinstance(descriptions, dict):
        raise ValueError("owner descriptions are missing for offline visual review: " + owner_id)
    replacements = {
        "fr": (
            "avec deux vues Forge examinées et géométrie source conservée.",
            f"avec géométrie source conservée ; son GLB LOD{lod} a reçu un rendu hors ligne Blender 5.2.1, examiné visuellement. Aucune vue Forge Studio n'a été observée.",
        ),
        "en": (
            "with two reviewed Forge views and preserved source geometry.",
            f"with preserved source geometry; its LOD{lod} GLB received an isolated offline Blender 5.2.1 render review. No Forge Studio view was observed.",
        ),
    }
    updated = copy.deepcopy(descriptions)
    for locale, (old, new) in replacements.items():
        value = updated.get(locale)
        if not isinstance(value, str) or value.count(old) != 1:
            raise ValueError("owner description does not contain the reviewed Forge-view claim exactly once: " + owner_id)
        updated[locale] = value.replace(old, new, 1)
    return updated


def _update_documents(snapshot: dict, plan: dict, validated: list[dict], repo_root: Path | None = None):
    repo_root = Path(repo_root or Path(__file__).resolve().parents[2]).resolve(strict=True)
    offline_review = _validate_offline_glb_review(repo_root, plan, validated)
    details = copy.deepcopy(snapshot["details"])
    profiles = copy.deepcopy(snapshot["profiles"])
    detail_by_id = {card["id"]: card for card in details["assets"]}
    profile_by_id = {profile["external_id"]: profile for profile in profiles["profiles"]}
    changed = set()
    operations = []
    for update, measured, source_proofs in validated:
        owner_id = update["owner_id"]
        if owner_id in changed:
            raise ValueError("duplicate owner model migration")
        changed.add(owner_id)
        card, profile = detail_by_id[owner_id], profile_by_id[owner_id]
        if card.get("model_path") != update["expected_old_model_path"] or card.get("model_sha256") != update["expected_old_model_sha256"]:
            raise ValueError("owner model pin changed: " + owner_id)
        if profile.get("model_content_sha256") != update["expected_old_model_sha256"]:
            raise ValueError("owner profile model pin changed: " + owner_id)
        if card.get("anchors"):
            raise ValueError("model revision with existing anchors requires an explicit anchor migration")
        allowed_missing = {"source_graph_studio_runtime_qualification"}
        if set(card.get("missing", [])) - allowed_missing:
            raise ValueError("owner has unrelated missing metadata; explicit migration required")
        aliases_before = {key: copy.deepcopy(card.get(key, [])) for key in ALIAS_FIELDS}
        aliases_hash = {key: canonical_sha256(value) for key, value in aliases_before.items()}
        source_before = {key: copy.deepcopy(card.get(key)) for key in SOURCE_FIELDS}
        source_hash = canonical_sha256(source_before)
        target_rel = f"normalized/models/{update['candidate_model_sha256']}.glb"
        target_path = str(snapshot["vault"] / Path(target_rel))
        if Path(target_path).exists():
            existing = _vault_model_identity(snapshot["vault"], Path(target_path), repo_root)
            if existing["logical_sha256"] != update["candidate_model_sha256"]:
                raise ValueError("content-addressed target path already contains different bytes")
        bounds = measured["bounds"]
        lo, hi = bounds
        midpoint = [(a + b) / 2 for a, b in zip(lo, hi, strict=True)]
        base = [midpoint[0], lo[1], midpoint[2]]
        card["model_path"] = target_path
        card["model_sha256"] = update["candidate_model_sha256"]
        card["measurement"] = copy.deepcopy(measured)
        card["bounds_center_meters"] = midpoint
        card["base_center_meters"] = base
        readiness = card.get("readiness", {})
        if not isinstance(readiness, dict):
            raise ValueError("owner readiness is invalid")
        for field in NOT_STUDIO_QUALIFIED:
            if readiness.get(field) is not False:
                raise ValueError("migration would overwrite an already qualified field: " + field)
        readiness["converted"] = True
        readiness["geometry_measured"] = True
        readiness["gltf_validated"] = True
        # A normal GLB candidate does not qualify Studio/runtime behavior. Keep
        # metadata readiness and its explicit missing qualification unchanged.
        geometry = profile.get("geometry")
        if not isinstance(geometry, dict):
            raise ValueError("owner profile geometry is invalid")
        geometry["bounds"] = {
            "minimum": dict(zip(("x", "y", "z"), lo, strict=True)),
            "maximum": dict(zip(("x", "y", "z"), hi, strict=True)),
        }
        geometry["dimensions_meters"] = dict(zip(("x", "y", "z"), measured["dimensions"], strict=True))
        geometry["source_origin_meters"] = dict(zip(("x", "y", "z"), measured["origin"], strict=True))
        geometry["meters_per_unit"] = 1
        geometry["up_axis"] = measured["up_axis"]
        geometry["forward_axis"] = measured["forward_convention"]
        profile["model_content_sha256"] = update["candidate_model_sha256"]
        profile["dependency_closure_sha256"] = update["candidate_model_sha256"]
        technical = profile.get("technical")
        if not isinstance(technical, dict):
            raise ValueError("owner profile technical data is invalid")
        technical["mesh_count"] = measured["mesh_instances"]
        technical["vertex_count"] = measured["vertices"]
        technical["triangle_count"] = measured["triangles"]
        technical["material_count"] = len(measured["materials"])
        technical["texture_count"] = len(measured["images"])
        technical["materials"] = copy.deepcopy(measured["materials"])
        for evidence in profile.get("evidence", []):
            if evidence.get("field") == "geometry":
                evidence["detail"] = update["candidate_model_sha256"]
        if offline_review is not None:
            if card.get("descriptions") != profile.get("descriptions"):
                raise ValueError("owner details/profile descriptions differ before offline visual review")
            reviewed_render = offline_review["models_by_lod"][update["lod"]]
            card["descriptions"] = _rewrite_offline_blender_description(card["descriptions"], update["lod"], owner_id)
            profile["descriptions"] = _rewrite_offline_blender_description(profile["descriptions"], update["lod"], owner_id)
            if not isinstance(source_proofs, dict):
                raise ValueError("offline visual review source notes are invalid")
            source_proofs["offline_blender_visual_review"] = {
                "receipt": copy.deepcopy(offline_review["receipt"]),
                "reviewer": offline_review["reviewer"],
                "status": offline_review["status"],
                "scope": "offline isolated GLB render only; no Forge Studio view or product qualification",
                "lod": update["lod"],
                "candidate_model_sha256": update["candidate_model_sha256"],
                "render": {
                    "path": reviewed_render["path"],
                    "sha256": reviewed_render["sha256"],
                    "blender": reviewed_render["blender"],
                    "observations": reviewed_render["observations"],
                },
                "qualification": {
                    "studio_visible": readiness["studio_visible"],
                    "metadata_ready": readiness["metadata_ready"],
                    "placement_qualified": readiness["placement_qualified"],
                    "runtime_qualified": readiness["runtime_qualified"],
                    "full_import": readiness["full_import"],
                },
            }
        if canonical_sha256({key: card.get(key, []) for key in ALIAS_FIELDS}) != canonical_sha256(aliases_before):
            raise ValueError("consolidated aliases changed during migration")
        if canonical_sha256({key: card.get(key) for key in SOURCE_FIELDS}) != source_hash:
            raise ValueError("source provenance changed during migration")
        operations.append({
            "owner_id": owner_id,
            "retired_alias_id": update["retired_alias_id"],
            "lod": update["lod"],
            "previous_model": {"path": update["expected_old_model_path"], "sha256": update["expected_old_model_sha256"]},
            "new_model": {"path": target_path, "sha256": update["candidate_model_sha256"]},
            "alias_sha256": aliases_hash,
            "source_metadata_sha256": source_hash,
            "measurement_sha256": canonical_sha256(measured),
            "evidence": copy.deepcopy(source_proofs),
        })
    details["duplicate_groups"] = [
        sorted(ids) for digest, ids in sorted(_model_hash_groups(details["assets"]).items()) if len(ids) > 1
    ]
    revision = sha256_bytes(encoded({"profiles": profiles, "details": details}))
    return details, profiles, operations, revision


def _model_hash_groups(assets: list[dict]) -> dict[str, list[str]]:
    groups = {}
    for card in assets:
        digest = card.get("model_sha256")
        if isinstance(digest, str):
            groups.setdefault(digest, []).append(card["id"])
    return groups


def prepare_stage(vault: Path, input_plan: dict, work_root: Path, stage_name: str,
                  *, importer_scripts: Path | None = None, inspector=None,
                  repo_root: Path | None = None) -> tuple[Path, dict]:
    if input_plan.get("schema") != PLAN_SCHEMA:
        raise ValueError("unsupported owner model migration plan")
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,95}", stage_name):
        raise ValueError("invalid stage name")
    repo = Path(repo_root or Path(__file__).resolve().parents[2]).resolve(strict=True)
    work_root = confined(repo / ".build", Path(work_root), strict=True)
    asset_conversion_root = (repo / ".build/asset-conversion").resolve(strict=True)
    if not work_root.is_relative_to(asset_conversion_root):
        raise ValueError("migration stage must stay under .build/asset-conversion")
    updates = input_plan.get("updates")
    if not isinstance(updates, list) or not updates or len({row.get("owner_id") for row in updates}) != len(updates):
        raise ValueError("migration must contain unique owner IDs")
    snapshot = _load_snapshot(Path(vault), input_plan["pack_id"], input_plan)
    if inspector is None:
        inspector = _inspector(importer_scripts)
    validated = []
    for update in updates:
        owner_id = _safe_owner(update["owner_id"])
        if owner_id not in snapshot["details_by_id"]:
            raise ValueError("owner is not in the active pack: " + owner_id)
        candidate_path = confined(repo / ".build", Path(update["candidate_model_path"]))
        card = snapshot["details_by_id"][owner_id]
        measured, proofs = _validate_receipt_and_source(Path(vault), card, update, repo / ".build", inspector)
        if measured.get("sha256") != update["candidate_model_sha256"] or measured.get("source_graph") is not None:
            raise ValueError("candidate inspection failed the normal-GLB migration profile")
        proofs["previous_model_readback"] = _validate_previous_model(Path(vault), card, update, repo, inspector)
        validated.append((update, measured, proofs))
    details, profiles, operations, revision = _update_documents(snapshot, input_plan, validated, repo_root=repo)
    stage = work_root / stage_name
    if stage.exists() or stage.is_symlink():
        raise FileExistsError("refusing to overwrite an existing migration stage: " + str(stage))
    temporary_stage = work_root / ("." + stage_name + ".tmp-" + uuid.uuid4().hex)
    temporary_stage.mkdir(exist_ok=False)
    promoted = False
    prepared_manifest_sha = None
    try:
        models_dir = temporary_stage / "models"
        models_dir.mkdir()
        for update, _, _ in validated:
            dest = models_dir / (update["candidate_model_sha256"] + ".glb")
            with Path(update["candidate_model_path"]).open("rb") as source, dest.open("xb") as target:
                while True:
                    block = source.read(1024 * 1024)
                    if not block:
                        break
                    target.write(block)
                target.flush()
                os.fsync(target.fileno())
            if sha256_file(dest) != update["candidate_model_sha256"]:
                raise ValueError("staged model bytes differ")
        _write_durable(temporary_stage / "details.v1.json", encoded(details))
        _write_durable(temporary_stage / "profiles.v1.json", encoded(profiles))
        pack_info = {
            "revision": revision,
            "details.v1.json": sha256_file(temporary_stage / "details.v1.json"),
            "profiles.v1.json": sha256_file(temporary_stage / "profiles.v1.json"),
        }
        manifest = {
            "schema": SCHEMA,
            "state": "prepared_only",
            "pack_id": input_plan["pack_id"],
            "base_revision": input_plan["base_revision"],
            "base_registry_sha256": snapshot["registry_sha256"],
            "base_details_sha256": snapshot["details_sha256"],
            "base_profiles_sha256": snapshot["profiles_sha256"],
            "pack": pack_info,
            "owner_model_migrations": operations,
            "semantic_index": "not_updated; full active-catalog refresh required after any future publication",
            "published": False,
            "models_removed": 0,
            "limitations": [
                "This is a prepared local stage; no Vault registry, model, workbook, or semantic index was written.",
                "Owner IDs, consolidated aliases, source metadata, licence, and Studio/runtime qualification flags are preserved.",
                "The prior immutable pack revision and previous model path remain active until a separately qualified publication.",
                "A future publication requires owner coordination, migration qualification, recovery coverage, and a full active-catalog semantic index refresh.",
            ],
        }
        _write_durable(temporary_stage / "migration.json", encoded(manifest))
        prepared_manifest_sha = sha256_file(temporary_stage / "migration.json")
        verify_stage(Path(vault), input_plan, temporary_stage, inspector=inspector, repo_root=repo)
        os.rename(temporary_stage, stage)
        promoted = True
        verified = verify_stage(Path(vault), input_plan, stage, inspector=inspector, repo_root=repo)
        return stage, verified
    except BaseException:
        try:
            if temporary_stage.exists():
                shutil.rmtree(confined(asset_conversion_root, temporary_stage))
            if promoted and stage.exists() and prepared_manifest_sha is not None:
                if sha256_file(stage / "migration.json") == prepared_manifest_sha:
                    shutil.rmtree(confined(asset_conversion_root, stage))
        except OSError as cleanup_error:
            raise RuntimeError("failed to remove an unverified migration stage artifact") from cleanup_error
        raise


def verify_stage(vault: Path, input_plan: dict, stage: Path, *, inspector=None,
                 repo_root: Path | None = None, base_entry_override: dict | None = None) -> dict:
    if input_plan.get("schema") != PLAN_SCHEMA:
        raise ValueError("unsupported owner model migration plan")
    stage = Path(stage).resolve(strict=True)
    repo = Path(repo_root or Path(__file__).resolve().parents[2]).resolve(strict=True)
    asset_conversion_root = (repo / ".build/asset-conversion").resolve(strict=True)
    confined(asset_conversion_root, stage)
    manifest = read_json(stage / "migration.json")
    if manifest.get("schema") != SCHEMA or manifest.get("state") != "prepared_only":
        raise ValueError("invalid migration stage state")
    if manifest.get("published") is not False or manifest.get("models_removed") != 0:
        raise ValueError("stage contains a publication or retirement claim")
    snapshot = _load_snapshot(Path(vault), input_plan["pack_id"], input_plan,
                              entry_override=base_entry_override)
    if (manifest.get("base_revision") != input_plan["base_revision"]
            or manifest.get("base_registry_sha256") != snapshot["registry_sha256"]
            or manifest.get("base_details_sha256") != snapshot["details_sha256"]
            or manifest.get("base_profiles_sha256") != snapshot["profiles_sha256"]):
        raise ValueError("active base changed since preparation")
    if inspector is None:
        inspector = _inspector(None)
    models_dir = stage / "models"
    expected_model_files = {update["candidate_model_sha256"] + ".glb" for update in input_plan["updates"]}
    actual_model_files = {path.name for path in models_dir.iterdir() if path.is_file()}
    if not models_dir.is_dir() or actual_model_files != expected_model_files:
        raise ValueError("migration stage model set is incomplete or contains unplanned files")
    validated = []
    for update in input_plan["updates"]:
        card = snapshot["details_by_id"].get(update["owner_id"])
        if card is None:
            raise ValueError("owner missing from active snapshot")
        candidate = confined(stage / "models", stage / "models" / (update["candidate_model_sha256"] + ".glb"))
        if sha256_file(candidate) != update["candidate_model_sha256"]:
            raise ValueError("staged candidate model changed")
        # Recheck source receipts against the immutable stage copy and active alias.
        measured, proofs = _validate_receipt_and_source(Path(vault), card, update, repo / ".build", inspector)
        staged_measurement = inspector(candidate)
        if staged_measurement.get("sha256") != update["candidate_model_sha256"]:
            raise ValueError("reopened stage model hash differs")
        if staged_measurement != measured:
            raise ValueError("reopened stage model measurements differ from candidate")
        proofs["previous_model_readback"] = _validate_previous_model(Path(vault), card, update, repo, inspector)
        validated.append((update, staged_measurement, proofs))
    details, profiles, operations, revision = _update_documents(snapshot, input_plan, validated, repo_root=repo)
    if (stage / "details.v1.json").read_bytes() != encoded(details):
        raise ValueError("staged details differ from recomputed migration")
    if (stage / "profiles.v1.json").read_bytes() != encoded(profiles):
        raise ValueError("staged profiles differ from recomputed migration")
    expected_pack = {
        "revision": revision,
        "details.v1.json": sha256_file(stage / "details.v1.json"),
        "profiles.v1.json": sha256_file(stage / "profiles.v1.json"),
    }
    if manifest.get("pack") != expected_pack or manifest.get("owner_model_migrations") != operations:
        raise ValueError("migration manifest does not match recomputed transition")
    return {
        "status": "passed_prepared_only",
        "stage": str(stage),
        "pack_id": input_plan["pack_id"],
        "base_revision": input_plan["base_revision"],
        "new_revision": revision,
        "owner_model_migrations": len(operations),
        "preserved_owner_ids": [item["owner_id"] for item in operations],
        "published": False,
        "semantic_index_updated": False,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--vault", type=Path, default=Path(os.environ.get("OPENRPG_ASSET_VAULT", "H:/OpenRPG/OpenRPG_AssetVault")))
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--work-root", type=Path, default=Path(__file__).resolve().parents[2] / ".build/asset-conversion")
    parser.add_argument("--stage-name", required=True)
    parser.add_argument("--importer-scripts", type=Path)
    args = parser.parse_args()
    plan = read_json(args.plan)
    stage, result = prepare_stage(args.vault, plan, args.work_root, args.stage_name, importer_scripts=args.importer_scripts)
    print(json.dumps({"stage": str(stage), **result}, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
