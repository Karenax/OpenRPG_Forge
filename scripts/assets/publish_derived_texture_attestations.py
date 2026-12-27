"""Publish one pinned derived-texture attestation sidecar into the Vault.

The operation is deliberately narrow: one pack, one asset card, one sidecar.
It creates one new immutable revision whose card pins the sidecar path and
SHA-256, then swaps the single pack pointer under the canonical importer lock.
No other card, pack, model or registry entry is rewritten, and nothing is
deleted.

The early refusals mirror the read-only Rust admission contract in
`crates/forge_assets/src/source_graph_bundle/derived_texture_attestations.rs`:
schema, asset binding, contract pins, bindings, geometry, mip counts, samplers,
channel maps, confined provenance paths and recomputed identities are checked
before any byte is written. This Python mirror is a pre-write second witness,
not a product verdict: the Rust reader stays the admission authority.

Revision rule. The canonical importer names a revision
`sha256(encoded({"profiles": profiles, "details": details}))`. A sidecar pin
must live *inside* the pinned pack revision, so its path contains that
revision, which would make the canonical hash self-referential. This route
therefore uses a disjoint, deterministic domain:
`sha256(encoded({"schema": REVISION_SCHEMA, "pack_id", "asset_id",
"profiles_sha256", "base_details_sha256", "sidecar_sha256"}))`, where the base
details are the exact card set before the pointer is added. The registry then
pins the exact final `details.v1.json` bytes, so the chain
registry -> details pin -> pointer -> sidecar pin stays complete. The two file
pins remain exactly `profiles.v1.json` and `details.v1.json`, as
`retained_history` and the canonical readers require.

A generic importer re-preparation rebuilds details without this pointer. After
such a re-import the sidecar route must be replayed; this script never claims
that a later generic publication preserves an attestation.

This route does not re-hash the card model: the card pin is the logical model
identity the published reader compares, while a compacted Vault payload is not
the logical GLB. `asset_import.verify` keeps that model check. The sidecar
validation checks declarations and recomputed identities, never the storage
bytes they name, so `verify_trusted_identity` remains required before any
render, sampler or GPU claim.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import stat
import struct
import sys
import uuid

import vault_storage as storage

PLAN_SCHEMA = "openrpg.vault.derived-texture-attestation-publication-plan.v1"
EVENT_SCHEMA = "openrpg.vault.derived-texture-attestation-event.v1"
REVISION_SCHEMA = "openrpg.vault.derived-texture-attestation-revision.v1"
POINTER_SCHEMA_VERSION = 1
SIDECAR_SCHEMA = "openrpg.vault.derived-texture-attestations.v1"
SIDECAR_SCHEMA_VERSION = 1
SIDECAR_NAME = "derived-texture-attestations.v1.json"
REVISIONS_ROOT = "metadata/asset-import-revisions"
HISTORY_DIR = Path("metadata/asset-import-attestation-history")

MAX_PLAN_BYTES = 4 * 1024 * 1024
MAX_REGISTRY_BYTES = 64 * 1024 * 1024
MAX_DETAILS_BYTES = 64 * 1024 * 1024
MAX_PROFILES_BYTES = 64 * 1024 * 1024
MAX_SIDECAR_BYTES = 1024 * 1024
MAX_MODULE_BYTES = 32 * 1024 * 1024
MAX_CARDS = 100_000
MAX_ATTESTATIONS = 64
MAX_SLOT = 1_023
MAX_IDENTIFIER = 512
MAX_LABEL = 128
MAX_UV = 32
MAX_VAULT_PATH = 4_096
MAX_CONTRACT_REVISION = 128
MAX_TEXTURE_DIMENSION = 16_384
MAX_TEXTURE_MIPS = 32
MAX_PAIR_STORAGE_BYTES = 512 * 1024 * 1024
MAX_MASK_STORAGE_BYTES = 3 * 1024 * 1024 * 1024

MATERIAL_SCHEMA = 8
MASK_SCHEMA = 1
BINDING_SCHEMAS = (1, 2)
NORMAL_PAIR_SCHEMAS = (1, 2)
PUBLISHED_STATUS = "active"
WORKSPACE_PINNED = "workspace_pinned"
NORMAL_PAIR_TYPE = "DerivedTexture::NormalPairRgba8"
NORMAL_PAIR_OPERATION = "normal_pair_rgba8"
NORMAL_PAIR_STORAGE_KIND = "vault_concatenated_rgba8_mips"
MASK_TYPE = "DerivedMaskTexture::MaskBc6hRgba16Float"
MASK_OPERATION = "mask_bc6h_rgba16_float"
MASK_STORAGE_KIND = "vault_concatenated_rgba16f_mips"
NORMAL_PAIR_DOMAIN = b"openrpg.derived-texture.identity.v1\0"
MASK_DOMAIN = b"openrpg.attested-mask-texture.identity.v1\0"

# Schema 1 and schema 2 admit exactly one byte layout each.
CHANNEL_MAPS = {
    1: {
        "r": {"source": "a", "channel": "g"},
        "g": {"source": "b", "channel": "r"},
        "b": {"source": "a", "channel": "a"},
        "a": {"source": "b", "channel": "g"},
    },
    2: {
        "r": {"source": "a", "channel": "a"},
        "g": {"source": "a", "channel": "g"},
        "b": {"source": "b", "channel": "a"},
        "a": {"source": "b", "channel": "g"},
    },
}
SOURCE_ROLE_INDEX = {"a": 0, "b": 1}
CHANNEL_INDEX = {"r": 0, "g": 1, "b": 2, "a": 3}
PINNED_FILTER_MODE = 1
PINNED_WRAP = [0, 0, 0]
PINNED_ANISOTROPY = 1

PLAN_KEYS = {
    "schema",
    "vault",
    "pack_id",
    "asset_id",
    "base_revision",
    "expected_registry_sha256",
    "expected_profiles_sha256",
    "expected_details_sha256",
    "sidecar_path",
    "sidecar_sha256",
    "contract",
}
CONTRACT_KEYS = {
    "revision",
    "material_schema_version",
    "derived_texture_schema_version",
    "derived_mask_schema_version",
    "binding_schema_version",
    "derived_texture",
    "derived_mask",
    "derived_texture_bindings",
    "source_graph_bundle",
}
MODULE_KEYS = {"path", "sha256"}
SIDECAR_KEYS = {"schema", "schema_version", "status", "asset", "contract_pins", "bindings", "attestations"}
ASSET_KEYS = {"pack_id", "source_guid", "active_asset_card"}
ACTIVE_CARD_KEYS = {"state", "vault_asset_id", "model_sha256"}
CONTRACT_PIN_KEYS = {
    "contract_revision",
    "material_schema_version",
    "derived_texture_schema_version",
    "derived_mask_schema_version",
    "binding_schema_version",
    "derived_texture_module",
    "derived_mask_module",
    "derived_texture_bindings_module",
    "source_graph_bundle_module",
}
MODULE_PIN_NAMES = {
    "derived_texture": "derived_texture_module",
    "derived_mask": "derived_mask_module",
    "derived_texture_bindings": "derived_texture_bindings_module",
    "source_graph_bundle": "source_graph_bundle_module",
}
WIRE_MODULE_KEYS = {"path", "sha256", "tracking"}
WIRE_BINDING_KEYS = {"schema_version", "material_schema_version", "entries"}
BINDING_ENTRY_KEYS = {"slot", "family", "record_index"}
ATTESTATION_REQUIRED = {"family", "record_index", "slot", "role", "uv", "record", "anchor", "sources", "storage"}
ATTESTATION_OPTIONAL = {"decode_receipt"}
RECORD_REQUIRED = {"type", "schema_version", "operation", "width", "height", "mip_count", "identity"}
RECORD_OPTIONAL = {"channel_map", "sampler"}
STORAGE_KEYS = {"kind", "bytes", "sha256", "mip_sha256"}
SOURCE_FILE_KEYS = {"sha256", "vault_path"}
CAPTURE_KEYS = {"chain_sha256"}
PAIR_SOURCE_KEYS = {"role", "texture_guid", "png", "source_meta", "capture"}
MASK_SOURCE_KEYS = {"exr", "source_meta"}
DECODE_RECEIPT_KEYS = {"sha256"}
PAIR_ANCHOR_KEYS = {
    "identity",
    "schema_version",
    "source_a_png_sha256",
    "source_a_meta_sha256",
    "source_a_capture_sha256",
    "source_b_png_sha256",
    "source_b_meta_sha256",
    "source_b_capture_sha256",
    "storage_sha256",
    "width",
    "height",
    "mip_count",
}
MASK_ANCHOR_KEYS = {
    "identity",
    "exr_sha256",
    "source_meta_sha256",
    "decode_receipt_sha256",
    "storage_sha256",
    "width",
    "height",
    "mip_count",
}
SAMPLER_KEYS = {"filter_mode", "wrap", "anisotropy", "mip_bias"}


def _fail(message):
    raise ValueError(message)


def _object(value, required, optional, label):
    if not isinstance(value, dict):
        _fail(f"{label} is not an object")
    unknown = set(value) - set(required) - set(optional)
    if unknown:
        _fail(f"{label} has an unknown field: {sorted(unknown)[0]}")
    missing = set(required) - set(value)
    if missing:
        _fail(f"{label} is missing a field: {sorted(missing)[0]}")
    return value


def _present(value):
    return value is not None


def _is_control(character):
    code = ord(character)
    return code < 0x20 or 0x7F <= code <= 0x9F


def _byte_len(value):
    return len(value.encode("utf-8"))


def _string(value, label, *, limit, allow_empty=False):
    if not isinstance(value, str) or _byte_len(value) > limit or (not allow_empty and not value):
        _fail(f"{label} is not an admitted string")
    if any(_is_control(character) for character in value):
        _fail(f"{label} contains a control character")
    return value


def _u64(value, label):
    if isinstance(value, bool) or not isinstance(value, int) or not 0 <= value <= 0xFFFFFFFFFFFFFFFF:
        _fail(f"{label} is not an unsigned 64-bit integer")
    return value


def _u32(value, label):
    if isinstance(value, bool) or not isinstance(value, int) or not 0 <= value <= 0xFFFFFFFF:
        _fail(f"{label} is not an unsigned 32-bit integer")
    return value


def _hash(value, label, *, lowercase=False):
    if not isinstance(value, str) or len(value) != 64:
        _fail(f"{label} is not a SHA-256 pin")
    lowered = value.lower()
    if any(character not in "0123456789abcdef" for character in lowered):
        _fail(f"{label} is not a SHA-256 pin")
    if lowercase and value != lowered:
        _fail(f"{label} is not a lowercase SHA-256 pin")
    return lowered


def _guid(value, label):
    if not isinstance(value, str) or len(value) != 32 or any(character not in "0123456789abcdef" for character in value):
        _fail(f"{label} is not a lowercase Unity GUID")
    return value


def _safe_identifier(value, label):
    _string(value, label, limit=MAX_IDENTIFIER)
    if value in (".", "..") or "/" in value or "\\" in value:
        _fail(f"{label} contains a refused separator")
    return value


def _vault_relative(value, label):
    _string(value, label, limit=MAX_VAULT_PATH)
    if value.startswith("/") or "\\" in value or ":" in value or "\0" in value:
        _fail(f"{label} is not a confined Vault-relative path")
    for segment in value.split("/"):
        if segment in ("", ".", "..") or any(_is_control(character) for character in segment):
            _fail(f"{label} is not a confined Vault-relative path")
    return value


def _read_regular(path, limit, label):
    path = Path(path)
    try:
        info = os.lstat(path)
    except OSError as error:
        _fail(f"{label} is missing: {error}")
    if stat.S_ISLNK(info.st_mode) or getattr(info, "st_file_attributes", 0) & 0x400:
        _fail(f"{label} is a link or reparse point")
    if not stat.S_ISREG(info.st_mode):
        _fail(f"{label} is not a regular file")
    if info.st_size > limit:
        _fail(f"{label} exceeds its admitted bound")
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    if len(data) > limit:
        _fail(f"{label} exceeds its admitted bound")
    return data


def _load_importer(scripts):
    scripts = Path(scripts)
    path = scripts / "asset_import.py"
    _read_regular(path, MAX_MODULE_BYTES, "canonical importer")
    if str(scripts) not in sys.path:
        sys.path.insert(0, str(scripts))
    spec = importlib.util.spec_from_file_location("openrpg_derived_attestation_importer", path)
    if spec is None or spec.loader is None:
        _fail("canonical importer cannot be loaded")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    for name in ("atomic", "content_hash", "encoded", "index_path", "locked", "retained_history"):
        if not callable(getattr(module, name, None)):
            _fail(f"canonical importer lacks {name}")
    return module


def _load_plan(path):
    raw = _read_regular(path, MAX_PLAN_BYTES, "publication plan")
    try:
        return storage.decode_json(raw)
    except ValueError as error:
        _fail(f"publication plan is not valid JSON: {error}")


def _validate_contract(contract, repo_root):
    _object(contract, CONTRACT_KEYS, (), "contract")
    _string(contract["revision"], "contract revision", limit=MAX_CONTRACT_REVISION)
    if not contract["revision"].strip():
        _fail("contract revision is not an admitted string")
    if contract["material_schema_version"] != MATERIAL_SCHEMA:
        _fail("contract material schema is not admitted")
    if contract["derived_texture_schema_version"] not in NORMAL_PAIR_SCHEMAS:
        _fail("contract derived-texture schema is not admitted")
    if contract["derived_mask_schema_version"] != MASK_SCHEMA:
        _fail("contract derived-mask schema is not admitted")
    if contract["binding_schema_version"] not in BINDING_SCHEMAS:
        _fail("contract binding schema is not admitted")
    for key in ("derived_texture", "derived_mask", "derived_texture_bindings", "source_graph_bundle"):
        pin = _object(contract[key], MODULE_KEYS, (), f"contract module {key}")
        relative = _vault_relative(pin["path"], f"contract module {key} path")
        expected = _hash(pin["sha256"], f"contract module {key} hash", lowercase=True)
        candidate = repo_root / relative
        try:
            resolved = candidate.resolve(strict=True)
        except OSError as error:
            _fail(f"contract module {key} is missing: {error}")
        if not resolved.is_relative_to(repo_root.resolve()):
            _fail(f"contract module {key} leaves the repository root")
        actual = hashlib.sha256(_read_regular(candidate, MAX_MODULE_BYTES, f"contract module {key}")).hexdigest()
        if actual != expected:
            _fail(f"contract module {key} hash differs from the pinned workspace file: {relative}")
    return contract


def _validate_plan(plan, vault, repo_root):
    _object(plan, PLAN_KEYS, (), "publication plan")
    if plan["schema"] != PLAN_SCHEMA:
        _fail("publication plan schema is not admitted")
    if not isinstance(plan["vault"], str):
        _fail("publication plan Vault is not a path")
    declared_vault = Path(plan["vault"])
    if not declared_vault.is_absolute() or declared_vault.resolve() != vault.resolve():
        _fail("publication plan Vault differs from the configured Vault")
    _safe_identifier(plan["pack_id"], "pack identifier")
    _safe_identifier(plan["asset_id"], "asset identifier")
    _hash(plan["base_revision"], "base revision", lowercase=True)
    _hash(plan["expected_registry_sha256"], "registry pin", lowercase=True)
    _hash(plan["expected_profiles_sha256"], "profiles pin", lowercase=True)
    _hash(plan["expected_details_sha256"], "details pin", lowercase=True)
    _hash(plan["sidecar_sha256"], "sidecar pin", lowercase=True)
    _string(plan["sidecar_path"], "sidecar path", limit=MAX_VAULT_PATH)
    if not Path(plan["sidecar_path"]).is_absolute():
        _fail("sidecar path must be absolute")
    _validate_contract(plan["contract"], repo_root)
    return plan


def _read_registry(raw, plan):
    if raw is None or storage.sha(raw) != plan["expected_registry_sha256"]:
        _fail("Registry changed; prepare a new plan")
    try:
        registry = storage.decode_json(raw)
    except ValueError as error:
        _fail(f"registry is not valid JSON: {error}")
    if not isinstance(registry, dict) or registry.get("schema_version") != 1 or not isinstance(registry.get("packs"), dict):
        _fail("registry is not the admitted shape")
    return registry


def _active_entry(registry, plan):
    entry = registry["packs"].get(plan["pack_id"])
    if entry is None:
        _fail("Pack is not indexed in the pinned registry")
    if not isinstance(entry, dict):
        _fail("Active pack entry is not the admitted shape")
    files = entry.get("files")
    if not isinstance(files, dict) or set(files) != {"details.v1.json", "profiles.v1.json"}:
        _fail("Active pack entry is not the admitted shape")
    for name, pin in files.items():
        _hash(pin, f"active pack {name} pin", lowercase=True)
    revision = _hash(entry.get("revision"), "active pack revision", lowercase=True)
    if entry.get("path") != f"{REVISIONS_ROOT}/{plan['pack_id']}/{revision}":
        _fail("Active pack entry is not the admitted shape")
    if revision != plan["base_revision"]:
        _fail("Active pack revision differs from the plan base revision")
    return entry


def _read_snapshot(vault, entry):
    snapshot = storage.confined(vault, vault / entry["path"])
    limits = {"details.v1.json": MAX_DETAILS_BYTES, "profiles.v1.json": MAX_PROFILES_BYTES}
    raw = {}
    for name in ("details.v1.json", "profiles.v1.json"):
        path = storage.confined(vault, snapshot / name)
        raw[name] = _read_regular(path, limits[name], f"published {name}")
        if storage.sha(raw[name]) != entry["files"][name]:
            _fail(f"Published {name} pin differs")
    return snapshot, raw


def _find_card(details, plan):
    if details.get("pack_id") != plan["pack_id"] or not isinstance(details.get("assets"), list):
        _fail("Published details are not the admitted shape")
    if len(details["assets"]) > MAX_CARDS:
        _fail("Published details exceed the admitted card bound")
    matches = [index for index, card in enumerate(details["assets"])
               if isinstance(card, dict) and card.get("id") == plan["asset_id"]]
    if not matches:
        _fail("Asset card is absent from the pinned pack")
    if len(matches) > 1:
        _fail("Asset card is duplicated in the pinned pack")
    index = matches[0]
    card = details["assets"][index]
    model_sha256 = _hash(card.get("model_sha256"), "asset card model pin")
    prefix, separator, suffix = plan["asset_id"].rpartition("-")
    if not separator or not prefix or len(suffix) != 32 or any(character not in "0123456789abcdef" for character in suffix):
        _fail("Asset card identifier does not bind a source GUID")
    prefab = card.get("source_prefab")
    if isinstance(prefab, dict) and isinstance(prefab.get("guid"), str) and prefab["guid"].lower() != suffix:
        _fail("Asset card does not bind its source GUID")
    return index, card, suffix, model_sha256


def _chain_bytes(width, height, mip_count, bytes_per_texel):
    if width < 2 or height < 2 or width > MAX_TEXTURE_DIMENSION or height > MAX_TEXTURE_DIMENSION:
        _fail("attestation geometry is not an admitted power-of-two chain")
    if width & (width - 1) or height & (height - 1):
        _fail("attestation geometry is not an admitted power-of-two chain")
    expected_levels = max(width, height).bit_length()
    if mip_count == 0 or mip_count > MAX_TEXTURE_MIPS or mip_count != expected_levels:
        _fail("attestation mip count differs from its declared geometry")
    total = 0
    for level in range(mip_count):
        total += max(width >> level, 1) * max(height >> level, 1) * bytes_per_texel
    return total


def _normal_pair_identity(record, sources, guids, storage_sha256):
    buffer = bytearray(NORMAL_PAIR_DOMAIN)
    buffer += NORMAL_PAIR_OPERATION.encode()
    buffer += b"\0"
    buffer += struct.pack(">I", record["schema_version"])
    for guid, source in zip(guids, sources):
        buffer += bytes.fromhex(guid)
        buffer += bytes.fromhex(source["png"]["sha256"])
        buffer += bytes.fromhex(source["source_meta"]["sha256"])
        buffer += bytes.fromhex(source["capture"]["chain_sha256"])
    channel_map = record["channel_map"]
    for key in ("r", "g", "b", "a"):
        lane = channel_map[key]
        buffer.append(SOURCE_ROLE_INDEX[lane["source"]])
        buffer.append(CHANNEL_INDEX[lane["channel"]])
    buffer += struct.pack(">III", record["width"], record["height"], record["mip_count"])
    sampler = record["sampler"]
    buffer.append(sampler["filter_mode"])
    buffer += bytes(sampler["wrap"])
    buffer.append(sampler["anisotropy"])
    buffer += struct.pack(">d", float(sampler["mip_bias"]))
    buffer += bytes.fromhex(storage_sha256)
    return hashlib.sha256(buffer).hexdigest()


def _mask_identity(record, exr_sha256, meta_sha256, receipt_sha256, storage_sha256):
    buffer = bytearray(MASK_DOMAIN)
    buffer += MASK_OPERATION.encode()
    buffer += b"\0"
    buffer += struct.pack(">I", record["schema_version"])
    buffer += bytes.fromhex(exr_sha256)
    buffer += bytes.fromhex(meta_sha256)
    buffer += bytes.fromhex(receipt_sha256)
    buffer += struct.pack(">III", record["width"], record["height"], record["mip_count"])
    buffer += struct.pack(">Q", 8)
    buffer += bytes.fromhex(storage_sha256)
    return hashlib.sha256(buffer).hexdigest()


def _validate_source_file(value, label):
    _object(value, SOURCE_FILE_KEYS, (), label)
    value["sha256"] = _hash(value["sha256"], f"{label} hash")
    path = _vault_relative(value["vault_path"], f"{label} path")
    if not path.startswith("originals/"):
        _fail(f"{label} is not a confined provenance path")
    return value


def _validate_record(record, family, contract):
    _object(record, RECORD_REQUIRED, RECORD_OPTIONAL, "attestation record")
    expected_schema = contract["derived_texture_schema_version"] if family == "normal_pair" else contract["derived_mask_schema_version"]
    if _u32(record["schema_version"], "record schema version") != expected_schema:
        _fail("attestation family, type or operation is inconsistent")
    _u32(record["width"], "record width")
    _u32(record["height"], "record height")
    _u32(record["mip_count"], "record mip count")
    record["identity"] = _hash(record["identity"], "record identity")
    return record


def _validate_sampler(sampler):
    if not isinstance(sampler, dict) or set(sampler) != SAMPLER_KEYS:
        _fail("attestation sampler is not the pinned declaration")
    wrap = sampler["wrap"]
    if (not isinstance(wrap, list) or len(wrap) != 3
            or any(isinstance(value, bool) or not isinstance(value, int) for value in wrap)
            or wrap != PINNED_WRAP):
        _fail("attestation sampler is not the pinned declaration")
    bias = sampler["mip_bias"]
    if isinstance(bias, bool) or not isinstance(bias, (int, float)):
        _fail("attestation sampler is not the pinned declaration")
    try:
        bits = struct.pack(">d", float(bias))
    except (OverflowError, TypeError):
        _fail("attestation sampler is not the pinned declaration")
    if (_u32(sampler["filter_mode"], "sampler filter") != PINNED_FILTER_MODE
            or _u32(sampler["anisotropy"], "sampler anisotropy") != PINNED_ANISOTROPY
            or bits != b"\0" * 8):
        _fail("attestation sampler is not the pinned declaration")


def _validate_pair(attestation, record, anchor):
    if (record["type"] != NORMAL_PAIR_TYPE or record["operation"] != NORMAL_PAIR_OPERATION
            or _present(attestation.get("decode_receipt"))):
        _fail("attestation family, type or operation is inconsistent")
    if attestation["storage"]["kind"] != NORMAL_PAIR_STORAGE_KIND:
        _fail("attestation storage kind is not admitted")
    if record["width"] != record["height"]:
        _fail("attestation geometry is not an admitted power-of-two chain")
    if record.get("channel_map") != CHANNEL_MAPS[record["schema_version"]]:
        _fail("attestation channel map is not the admitted layout")
    _validate_sampler(record.get("sampler"))
    sources = attestation["sources"]
    if not isinstance(sources, list) or len(sources) != 2:
        _fail("attestation sources are not the admitted pair")
    parsed = []
    for position, source in enumerate(sources):
        _object(source, PAIR_SOURCE_KEYS, (), f"pair source {position}")
        if source["role"] != ("a" if position == 0 else "b"):
            _fail("attestation sources are not the admitted pair")
        _guid(source["texture_guid"], f"pair source {position} GUID")
        _validate_source_file(source["png"], f"pair source {position} PNG")
        _validate_source_file(source["source_meta"], f"pair source {position} meta")
        _object(source["capture"], CAPTURE_KEYS, (), f"pair source {position} capture")
        source["capture"]["chain_sha256"] = _hash(source["capture"]["chain_sha256"], f"pair source {position} capture hash")
        parsed.append(source)
    if parsed[0]["texture_guid"] == parsed[1]["texture_guid"] or parsed[0]["png"]["sha256"] == parsed[1]["png"]["sha256"]:
        _fail("attestation sources are not the admitted pair")
    if (_u32(anchor["schema_version"], "anchor schema version") != record["schema_version"]
            or anchor["source_a_png_sha256"] != parsed[0]["png"]["sha256"]
            or anchor["source_a_meta_sha256"] != parsed[0]["source_meta"]["sha256"]
            or anchor["source_a_capture_sha256"] != parsed[0]["capture"]["chain_sha256"]
            or anchor["source_b_png_sha256"] != parsed[1]["png"]["sha256"]
            or anchor["source_b_meta_sha256"] != parsed[1]["source_meta"]["sha256"]
            or anchor["source_b_capture_sha256"] != parsed[1]["capture"]["chain_sha256"]):
        _fail("anchor field value differs from its attestation")
    identity = _normal_pair_identity(record, parsed, [parsed[0]["texture_guid"], parsed[1]["texture_guid"]],
                                     attestation["storage"]["sha256"])
    if identity != record["identity"] or identity != anchor["identity"]:
        _fail("anchor identity differs from its recomputation")
    return identity


def _validate_mask(attestation, record, anchor):
    if (record["type"] != MASK_TYPE or record["operation"] != MASK_OPERATION
            or _present(record.get("channel_map")) or _present(record.get("sampler"))
            or record["schema_version"] != MASK_SCHEMA):
        _fail("attestation family, type or operation is inconsistent")
    if attestation["storage"]["kind"] != MASK_STORAGE_KIND:
        _fail("attestation storage kind is not admitted")
    sources = attestation["sources"]
    _object(sources, MASK_SOURCE_KEYS, (), "mask sources")
    _validate_source_file(sources["exr"], "mask EXR source")
    _validate_source_file(sources["source_meta"], "mask meta source")
    receipt = attestation.get("decode_receipt")
    if not isinstance(receipt, dict):
        _fail("attestation field set is inconsistent with its family")
    _object(receipt, DECODE_RECEIPT_KEYS, (), "decode receipt")
    receipt["sha256"] = _hash(receipt["sha256"], "decode receipt hash")
    if (anchor["exr_sha256"] != sources["exr"]["sha256"]
            or anchor["source_meta_sha256"] != sources["source_meta"]["sha256"]
            or anchor["decode_receipt_sha256"] != receipt["sha256"]):
        _fail("anchor field value differs from its attestation")
    identity = _mask_identity(record, sources["exr"]["sha256"], sources["source_meta"]["sha256"],
                              receipt["sha256"], attestation["storage"]["sha256"])
    if identity != record["identity"] or identity != anchor["identity"]:
        _fail("anchor identity differs from its recomputation")
    return identity


def _normalise_anchor(anchor, keys):
    _object(anchor, keys, (), "attestation anchor")
    for key in keys:
        if key.endswith("_sha256") or key == "identity":
            anchor[key] = _hash(anchor[key], f"anchor {key}")


def _validate_attestation(attestation, contract):
    _object(attestation, ATTESTATION_REQUIRED, ATTESTATION_OPTIONAL, "attestation")
    family = attestation["family"]
    if family not in ("normal_pair", "mask"):
        _fail("attestation family, type or operation is inconsistent")
    if not isinstance(attestation["role"], str) or not attestation["role"] or _byte_len(attestation["role"]) > MAX_LABEL:
        _fail("attestation field set is inconsistent with its family")
    if not isinstance(attestation["uv"], str) or not attestation["uv"] or _byte_len(attestation["uv"]) > MAX_UV:
        _fail("attestation field set is inconsistent with its family")
    slot = _u32(attestation["slot"], "attestation slot")
    if slot > MAX_SLOT:
        _fail("attestation slot is outside the admitted slots")
    record_index = _u32(attestation["record_index"], "attestation record index")
    record = _validate_record(attestation["record"], family, contract)
    anchor = attestation["anchor"]
    _normalise_anchor(anchor, PAIR_ANCHOR_KEYS if family == "normal_pair" else MASK_ANCHOR_KEYS)
    for key in ("width", "height", "mip_count"):
        if _u32(anchor[key], f"anchor {key}") != record[key]:
            _fail("anchor field value differs from its attestation")
    storage_block = _object(attestation["storage"], STORAGE_KEYS, (), "attestation storage")
    _u64(storage_block["bytes"], "storage bytes")
    storage_block["sha256"] = _hash(storage_block["sha256"], "storage hash")
    if not isinstance(storage_block["mip_sha256"], list):
        _fail("attestation storage mip list is not admitted")
    storage_block["mip_sha256"] = [_hash(pin, "storage mip hash") for pin in storage_block["mip_sha256"]]
    if storage_block["sha256"] != anchor["storage_sha256"]:
        _fail("anchor field value differs from its attestation")
    bytes_per_texel = 4 if family == "normal_pair" else 8
    expected = _chain_bytes(record["width"], record["height"], record["mip_count"], bytes_per_texel)
    if storage_block["bytes"] != expected:
        _fail("storage byte count differs from its declared chain")
    if storage_block["bytes"] > (MAX_PAIR_STORAGE_BYTES if family == "normal_pair" else MAX_MASK_STORAGE_BYTES):
        _fail("attestation storage exceeds its admitted bound")
    if len(storage_block["mip_sha256"]) != record["mip_count"]:
        _fail("attestation mip count differs from its declared geometry")
    identity = _validate_pair(attestation, record, anchor) if family == "normal_pair" else _validate_mask(attestation, record, anchor)
    return {"slot": slot, "family": family, "record_index": record_index, "identity": identity}


def validate_sidecar(raw, plan, source_guid, model_sha256):
    """Refuse any sidecar the published reader could not admit."""
    try:
        sidecar = storage.decode_json(raw)
    except ValueError as error:
        _fail(f"sidecar is not valid JSON: {error}")
    if not isinstance(sidecar, dict):
        _fail("sidecar is not the admitted published shape")
    if (sidecar.get("private_only") is True or sidecar.get("no_vault_write") is True
            or (isinstance(sidecar.get("status"), str) and sidecar["status"].startswith("private"))):
        _fail("Sidecar is private and cannot be published")
    _object(sidecar, SIDECAR_KEYS, (), "sidecar")
    contract = plan["contract"]
    if (sidecar["schema"] != SIDECAR_SCHEMA or sidecar["schema_version"] != SIDECAR_SCHEMA_VERSION
            or sidecar["status"] != PUBLISHED_STATUS):
        _fail("Sidecar schema or status is not admitted")
    asset = _object(sidecar["asset"], ASSET_KEYS, (), "sidecar asset")
    active_card = _object(asset["active_asset_card"], ACTIVE_CARD_KEYS, (), "sidecar active asset card")
    if (asset["pack_id"] != plan["pack_id"] or asset["source_guid"] != source_guid
            or active_card["state"] != "present" or active_card["vault_asset_id"] != plan["asset_id"]
            or _hash(active_card["model_sha256"], "sidecar model pin") != model_sha256):
        _fail("Sidecar is bound to another pack, card or source GUID")
    pins = _object(sidecar["contract_pins"], CONTRACT_PIN_KEYS, (), "sidecar contract pins")
    if pins["contract_revision"] != contract["revision"]:
        _fail("Sidecar contract revision differs from the host expectation")
    for key in ("material_schema_version", "derived_texture_schema_version",
                "derived_mask_schema_version", "binding_schema_version"):
        if _u32(pins[key], f"sidecar contract {key}") != contract[key]:
            _fail(f"Sidecar contract {key} differs from the host expectation")
    for key in ("derived_texture", "derived_mask", "derived_texture_bindings", "source_graph_bundle"):
        wire = _object(pins[MODULE_PIN_NAMES[key]], WIRE_MODULE_KEYS, (), f"sidecar module {key}")
        expected = contract[key]
        if wire["tracking"] != WORKSPACE_PINNED:
            _fail("Sidecar contract module is not pinned to the workspace snapshot")
        if wire["path"] != expected["path"]:
            _fail("Sidecar contract module path differs from the host expectation")
        if _hash(wire["sha256"], "sidecar module hash") != expected["sha256"]:
            _fail("Sidecar contract module hash differs from the host expectation")
    bindings = _object(sidecar["bindings"], WIRE_BINDING_KEYS, (), "sidecar bindings")
    if (_u32(bindings["schema_version"], "binding schema") != contract["binding_schema_version"]
            or _u32(bindings["material_schema_version"], "binding material schema") != contract["material_schema_version"]):
        _fail("Sidecar contract schema version differs from the host expectation")
    attestations = sidecar["attestations"]
    if not isinstance(attestations, list) or not attestations or len(attestations) > MAX_ATTESTATIONS:
        _fail("sidecar attestations exceed the admitted bound")
    if not isinstance(bindings["entries"], list) or not bindings["entries"]:
        _fail("the binding declaration is refused")
    pair_records = sum(1 for item in attestations if isinstance(item, dict) and item.get("family") == "normal_pair")
    mask_records = len(attestations) - pair_records
    slots, records = set(), set()
    for position, wire in enumerate(bindings["entries"]):
        _object(wire, BINDING_ENTRY_KEYS, (), f"binding entry {position}")
        slot = _u32(wire["slot"], "binding slot")
        family = wire["family"]
        record_index = _u32(wire["record_index"], "binding record index")
        if family not in ("normal_pair", "mask"):
            _fail("the binding declaration is refused")
        if slot > MAX_SLOT:
            _fail("the binding declaration is refused")
        if slot in slots:
            _fail("two bindings declare the same authored slot")
        slots.add(slot)
        if record_index >= (pair_records if family == "normal_pair" else mask_records):
            _fail("the binding declaration is refused")
        if (family, record_index) in records:
            _fail("two attestations declare the same record")
        records.add((family, record_index))
    if len(records) != pair_records + mask_records:
        _fail("a transported derived record has no binding")
    if len(bindings["entries"]) != len(attestations):
        _fail("the binding declaration and the attestations do not match")
    entries = []
    seen_slots, seen_records, seen_identities = set(), set(), set()
    for attestation in attestations:
        entry = _validate_attestation(attestation, contract)
        if entry["slot"] in seen_slots:
            _fail("two attestations declare the same authored slot")
        seen_slots.add(entry["slot"])
        if (entry["family"], entry["record_index"]) in seen_records:
            _fail("two attestations declare the same record")
        seen_records.add((entry["family"], entry["record_index"]))
        if entry["identity"] in seen_identities:
            _fail("two attestations declare the same identity")
        seen_identities.add(entry["identity"])
        entries.append(entry)
    for wire in bindings["entries"]:
        if not any(entry["slot"] == wire["slot"] and entry["family"] == wire["family"]
                   and entry["record_index"] == wire["record_index"] for entry in entries):
            _fail("the binding declaration and the attestations do not match")
    return sidecar, entries


def _attested_revision(importer, plan, base_details, profiles_raw, sidecar_sha256):
    payload = {
        "schema": REVISION_SCHEMA,
        "pack_id": plan["pack_id"],
        "asset_id": plan["asset_id"],
        "profiles_sha256": storage.sha(profiles_raw),
        "base_details_sha256": storage.sha(importer.encoded(base_details)),
        "sidecar_sha256": sidecar_sha256,
    }
    return hashlib.sha256(importer.encoded(payload)).hexdigest()


def _snapshot_files(profiles_raw, details_raw, sidecar_raw):
    return {
        "profiles.v1.json": profiles_raw,
        "details.v1.json": details_raw,
        SIDECAR_NAME: sidecar_raw,
    }


def _verify_snapshot(vault, target, files):
    limits = {
        "profiles.v1.json": MAX_PROFILES_BYTES,
        "details.v1.json": MAX_DETAILS_BYTES,
        SIDECAR_NAME: MAX_SIDECAR_BYTES,
    }
    listing = sorted(path.name for path in target.iterdir())
    if listing != sorted(files):
        _fail("Attested revision already exists with different bytes")
    for name, expected in files.items():
        path = storage.confined(vault, target / name)
        if _read_regular(path, limits[name], f"attested revision {name}") != expected:
            _fail("Attested revision already exists with different bytes")


def _write_file(path, data):
    temp = path.with_name(path.name + "." + uuid.uuid4().hex[:8] + ".tmp")
    try:
        with temp.open("xb") as stream:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temp, path)
    finally:
        if temp.exists():
            temp.unlink()


def _install_snapshot(vault, plan, revision, files):
    revisions_root = storage.confined(vault, vault / REVISIONS_ROOT)
    pack_dir = storage.confined(vault, revisions_root / plan["pack_id"])
    target = pack_dir / revision
    if target.exists():
        _verify_snapshot(vault, storage.confined(vault, target), files)
        return target
    temporary = pack_dir / (".p-" + uuid.uuid4().hex[:20])
    try:
        os.mkdir(temporary)
        storage.confined(vault, temporary)
        for name in ("profiles.v1.json", "details.v1.json", SIDECAR_NAME):
            _write_file(temporary / name, files[name])
        _verify_snapshot(vault, temporary, files)
        os.replace(temporary, target)
    finally:
        if temporary.exists():
            shutil.rmtree(temporary)
    _verify_snapshot(vault, storage.confined(vault, target), files)
    return target


def publish(vault, plan_path, *, importer_scripts, repo_root=None):
    """Publish or replay exactly one sidecar; every refusal happens before a write."""
    vault = Path(vault).absolute()
    try:
        storage.confined(vault, vault)
    except OSError as error:
        _fail(f"Vault root is unavailable: {error}")
    repo_root = Path(repo_root or Path(__file__).resolve().parents[2]).absolute()
    plan = _validate_plan(_load_plan(plan_path), vault, repo_root)
    sidecar_raw = _read_regular(plan["sidecar_path"], MAX_SIDECAR_BYTES, "sidecar source")
    if storage.sha(sidecar_raw) != plan["sidecar_sha256"]:
        _fail("Sidecar bytes differ from the plan pin")
    importer = _load_importer(importer_scripts)
    with importer.locked(vault):
        return _publish_locked(vault, plan, sidecar_raw, importer)


def _publish_locked(vault, plan, sidecar_raw, importer):
    registry_path = importer.index_path(vault)
    registry_raw = None
    if registry_path.exists():
        storage.confined(vault, registry_path)
        registry_raw = _read_regular(registry_path, MAX_REGISTRY_BYTES, "registry")
    registry = _read_registry(registry_raw, plan)
    current_entry = _active_entry(registry, plan)
    _, raw = _read_snapshot(vault, current_entry)
    profiles_raw, details_raw = raw["profiles.v1.json"], raw["details.v1.json"]
    if storage.sha(profiles_raw) != plan["expected_profiles_sha256"] or storage.sha(details_raw) != plan["expected_details_sha256"]:
        _fail("Active snapshot differs from the plan pins")
    try:
        profiles = storage.decode_json(profiles_raw)
        details = storage.decode_json(details_raw)
    except ValueError as error:
        _fail(f"Active snapshot is not valid JSON: {error}")
    if importer.encoded(profiles) != profiles_raw or importer.encoded(details) != details_raw:
        _fail("Active snapshot is not encoded canonically")
    card_index, card, source_guid, model_sha256 = _find_card(details, plan)
    _, entries = validate_sidecar(sidecar_raw, plan, source_guid, model_sha256)
    pointer = card.get("derived_texture_attestations")
    if pointer is None:
        if importer.content_hash({"profiles": profiles, "details": details}) != current_entry["revision"]:
            _fail("Active pack revision is not canonical")
        base_details = details
    else:
        base_details = copy.deepcopy(details)
        del base_details["assets"][card_index]["derived_texture_attestations"]
        expected_revision = _attested_revision(importer, plan, base_details, profiles_raw, plan["sidecar_sha256"])
        if current_entry["revision"] != expected_revision:
            _fail("Asset card already carries another attestation pin")
    revision = _attested_revision(importer, plan, base_details, profiles_raw, plan["sidecar_sha256"])
    pointer_value = {
        "schema_version": POINTER_SCHEMA_VERSION,
        "path": f"{REVISIONS_ROOT}/{plan['pack_id']}/{revision}/{SIDECAR_NAME}",
        "sha256": plan["sidecar_sha256"],
    }
    final_details = copy.deepcopy(base_details)
    final_details["assets"][card_index]["derived_texture_attestations"] = pointer_value
    changed = [index for index, other in enumerate(final_details["assets"]) if other != details["assets"][index]]
    if changed not in ([], [card_index]):
        _fail("Publication would rewrite another asset card")
    final_details_raw = importer.encoded(final_details)
    if pointer is not None and final_details_raw != details_raw:
        _fail("Asset card already carries another attestation pin")
    files = _snapshot_files(profiles_raw, final_details_raw, sidecar_raw)
    relative = f"{REVISIONS_ROOT}/{plan['pack_id']}/{revision}"
    if pointer is not None:
        target = _install_snapshot(vault, plan, revision, files)
        return _result("unchanged", plan, revision, relative, len(entries))
    transaction = uuid.uuid4().hex
    entry = {
        "revision": revision,
        "path": relative,
        "files": {
            "details.v1.json": storage.sha(final_details_raw),
            "profiles.v1.json": storage.sha(profiles_raw),
        },
        "transaction": transaction,
    }
    entry["history"] = importer.retained_history(vault, current_entry, entry)
    target = _install_snapshot(vault, plan, revision, files)
    journal_path = vault / HISTORY_DIR / (transaction + ".json")
    journal_dir = vault / HISTORY_DIR
    if journal_dir.exists():
        storage.confined(vault, journal_dir)
    event = {
        "schema": EVENT_SCHEMA,
        "operation": "publish_derived_texture_attestations",
        "state": "prepared",
        "pack_id": plan["pack_id"],
        "asset_id": plan["asset_id"],
        "previous": copy.deepcopy(current_entry),
        "next": copy.deepcopy(entry),
        "sidecar_sha256": plan["sidecar_sha256"],
        "registry_sha256_before": plan["expected_registry_sha256"],
        "transaction": transaction,
    }
    importer.atomic(journal_path, event)
    storage.confined(vault, vault / HISTORY_DIR)
    next_registry = copy.deepcopy(registry)
    next_registry["packs"][plan["pack_id"]] = entry
    importer.atomic(registry_path, next_registry)
    try:
        active_raw = _read_regular(registry_path, MAX_REGISTRY_BYTES, "registry")
    except ValueError as error:
        _fail(f"Published registry cannot be re-read: {error}")
    active = storage.decode_json(active_raw)
    if active.get("packs", {}).get(plan["pack_id"]) != entry:
        _fail("Registry swap did not activate the exact next pointer")
    registry_sha256 = storage.sha(active_raw)
    event["state"] = "committed"
    event["registry_sha256_after"] = registry_sha256
    try:
        importer.atomic(journal_path, event)
    except OSError as error:
        _fail(f"Publication is active but its journal finalization failed: {error}")
    return _result("published", plan, revision, relative, len(entries), registry_sha256, transaction)


def _result(status, plan, revision, relative, anchor_count, registry_sha256=None, transaction=None):
    result = {
        "status": status,
        "pack_id": plan["pack_id"],
        "asset_id": plan["asset_id"],
        "revision": revision,
        "path": relative,
        "sidecar": {"path": f"{relative}/{SIDECAR_NAME}", "sha256": plan["sidecar_sha256"]},
        "anchors": anchor_count,
        "scope": "metadata_only",
        "qualification": "not_qualified",
        "semantic_index": "not_updated",
    }
    if registry_sha256 is not None:
        result["registry_sha256"] = registry_sha256
    if transaction is not None:
        result["transaction"] = transaction
    return result


def main():
    repository = Path(__file__).resolve().parents[2]
    parser = argparse.ArgumentParser(description=__doc__)
    vault_default = os.environ.get("OPENRPG_ASSET_VAULT")
    parser.add_argument("--vault", type=Path, default=vault_default, required=not vault_default)
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--importer-scripts", type=Path,
                        default=Path(os.environ.get("OPENRPG_IMPORTER_SCRIPTS",
                                                    str(Path.home() / ".codex/skills/openrpg-import-assets/scripts"))))
    parser.add_argument("--forge-root", type=Path, default=repository)
    args = parser.parse_args()
    result = publish(args.vault, args.plan, importer_scripts=args.importer_scripts, repo_root=args.forge_root)
    print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    main()
