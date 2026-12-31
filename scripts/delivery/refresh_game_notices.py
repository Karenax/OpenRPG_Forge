"""Refresh private Windows kit graph receipts when an authenticated bundle still fits."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

import game_kit
import runtime_notices as notices
from complete_rebuild import shared_source_inputs, source_inputs_equal

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts/tidewater"))
from collect_rust_notices import dependencies, metadata, write_notices


def encode(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode()


def pinned(path, expected):
    data = notices.read_regular(path, notices.MAX_FILE, str(path))
    if notices.sha(data) != expected:
        raise ValueError(f"Unexpected digest for {path}")
    return json.loads(data)


def graph_scopes(index):
    requests = []
    packages = {}
    scopes = []
    for role, manifest, package, feature, minimal in (
        ("module-game", "Cargo.toml", "forge_runtime", "forge_runtime/module-game", True),
        ("launcher-standalone", "apps/forge_launcher/Cargo.toml",
         "forge_launcher_prototype", "standalone", False),
        ("studio-custom-protocol", "apps/forge_studio/Cargo.toml", "forge_studio", "tauri/custom-protocol", False),
        ("studio-web", "apps/forge_studio/Cargo.toml", "forge_studio", "web", True),
        ("studio-vulkan", "apps/forge_studio/Cargo.toml", "forge_studio", "vulkan", False),
        ("delivery-cli", "tools/forge_delivery/Cargo.toml", "forge_delivery", "", False),
    ):
        target = "wasm32-unknown-unknown" if feature == "web" else game_kit.TARGET
        command = ["cargo", "metadata", "--manifest-path", str(ROOT / manifest),
                   "--format-version", "1", "--locked", "--offline", "--filter-platform",
                   target]
        if feature:
            command.extend(["--features", feature])
        if minimal:
            command.append("--no-default-features")
        raw = subprocess.check_output(command, cwd=ROOT, env=dict(
            os.environ, CARGO_HOME=str(ROOT / ".build/cargo-home"), CARGO_NET_OFFLINE="true"))
        closure = dependencies(json.loads(raw), package)
        packages.update(closure)
        ids = sorted(closure)
        if role in ("module-game", "launcher-standalone"):
            matches = [r for r in index["requests"] if r["package"] == package
                       and r["target"] == target and r["features"] == [feature]
                       and r["no_default_features"] is minimal and r["include_root_dev"] is False]
            if len(matches) != 1 or sorted(matches[0]["package_ids"]) != ids:
                raise ValueError(f"New notice collection required for {role}")
        features = [feature] if feature else []
        if feature in ("web", "tauri/custom-protocol"):
            manifest = "Cargo.toml"
            features = ["forge_studio/web"] if minimal else []
        requests.append(dict(package=package, target=target, manifest=str(ROOT / manifest),
                             features=features, no_default_features=minimal, include_root_dev=False,
                             package_ids=ids))
        observation = dict(command=command, exit_code=0, metadata_sha256=notices.sha(raw),
                           package_count=len(ids), package_ids_sha256=notices.sha(json.dumps(ids).encode()))
        observation["observation_sha256"] = notices.sha(
            (json.dumps(observation, sort_keys=True, ensure_ascii=False) + "\n").encode())
        scopes.append(dict(name=role, target=target, graphs={"all_nondev": observation}))
    records = {r["package_id"]: r for r in index["packages"]}
    if len(records) != len(index["packages"]) or not records.keys() <= packages.keys():
        raise ValueError("Notice package inventory differs")
    for key in records:
        package = packages[key]
        for field in ("name", "version", "license", "authors", "repository", "source"):
            if package[field] != records[key][field]:
                raise ValueError(f"Changed {field} for {key}")
    return scopes, requests, packages


def extend_bundle(args, files, index, packages, requests):
    # Read additional third-party supplements only from the pinned former kit.
    kit = args.kit
    manifest = pinned(args.kit_manifest, args.kit_sha256)
    game_kit.verify_staged_notices(kit, manifest["files"])
    declared = {r["path"]: r for r in manifest["files"]}
    other = {}
    for name, row in declared.items():
        if name.startswith(notices.PREFIX):
            data = notices.read_regular(kit / game_kit.application_sources.relative(name),
                                        notices.MAX_FILE, name)
            if notices.sha(data) != row["sha256"]:
                raise ValueError(f"Unverified additional notice {name}")
            other[name] = data
    prefix = notices.PREFIX
    base, supplement, original, assets = notices.INDEX_NAMES
    bundle = args.evidence / "bundle"
    header = {**{k: index[k] for k in ("schema", "notice_storage", "scope")}, "requests": requests, "targets": sorted({r["target"] for r in requests}),
              "root_packages": sorted({r["package"] for r in requests})}
    current = write_notices(packages, bundle, header, deduplicate=True)
    extra = json.loads(other[prefix + supplement])
    primary = json.loads(files[prefix + supplement])
    forge = json.loads(files[prefix + original])
    approved = {r["package_id"] for r in forge["packages"]}
    candidates = {r["package_id"]: r for r in extra["packages"] + primary["packages"]}
    added = []
    missing = []
    for row in current["packages"]:
        key = row["package_id"]
        if row["notices"]:
            continue
        if key in candidates:
            entry = candidates[key]
            if (entry["name"], entry["version"], entry["declared_license"]) != (
                    row["name"], row["version"], row["license"]):
                raise ValueError(f"Additional license differs for {key}")
            added.append(entry)
        elif key in approved:
            missing.append(key)
        elif row["name"].startswith("forge_") and row["license"] == "MIT" and key.startswith("path+file:"):
            # Attach the declared repository licence. Do not extend historical owner approval.
            path = Path(packages[key]["manifest_path"])
            if path.relative_to(ROOT).parts[0] not in ("apps", "crates", "tools"):
                raise ValueError(f"Unexpected local package {key}")
            data = (ROOT / "LICENSE-MIT").read_bytes()
            digest = notices.sha(data)
            text = f"texts/{digest}.txt"
            row["notices"].append(text)
            row["notice_sources"].append(dict(source_relative_path="../../LICENSE-MIT", path=text,
                                               sha256=digest, bytes=len(data)))
        else:
            raise ValueError(f"Missing notice for {key}")
    current["packages_without_bundled_notice"] = len(missing) + len(added)
    base_data = encode(current)
    (bundle / base).write_bytes(base_data)
    base_pin = notices.sha(base_data)
    supplements = dict(schema=primary["schema"], base_index_sha256=base_pin,
                       verified_inputs=[notices.sha(source[prefix + supplement]) for source in (files, other)],
                       package_count=len(added), packages=added, packages_without_available_notice=missing,
                       applicability_review_required=True, distribution_qualified=False)
    derived = {supplement: encode(supplements),
               original: encode(dict(forge, base_index_sha256=base_pin,
                                     supplement_index_sha256=notices.sha(encode(supplements)))),
               assets: encode(dict(json.loads(files[prefix + assets]), base_index_sha256=base_pin))}
    for name, content in derived.items():
        (bundle / name).write_bytes(content)
    for entry in added + forge["packages"] + json.loads(derived[assets])["assets"]:
        for ref in entry["notices"]:
            name = ref["path"]
            data = files.get(prefix + name, other.get(prefix + name))
            if not data or name != f"texts/{notices.sha(data)}.txt" or ref["sha256"] != notices.sha(data):
                raise ValueError("Invalid supplemental notice")
            if not (bundle / name).exists():
                (bundle / name).write_bytes(data)
    paths = [p for p in bundle.rglob("*") if p.is_file()]
    return dict(base_index_sha256=base_pin, supplement_index_sha256=notices.sha(derived[supplement]),
                forge_index_sha256=notices.sha(derived[original]), asset_index_sha256=notices.sha(derived[assets]),
                bundle_files=len(paths), bundle_bytes=sum(p.stat().st_size for p in paths))


def audit_studio(args, source, prepared):
    """Independently replay Studio requests against the portable, staged index."""
    files = dict(prepared.portable_indices)
    base, supplement, forge = [json.loads(files[notices.PREFIX + name])
                               for name in notices.INDEX_NAMES[:3]]
    indexed = {r["package_id"] for r in base["packages"]}
    covered = {row["package_id"] for doc in (base, supplement, forge)
               for row in doc["packages"] if row["notices"]}
    if indexed != covered:
        raise ValueError("Incomplete notice coverage")

    def snapshot():
        names = set(notices.cargo_inputs(source)) | {".cargo/config.toml"}
        pins = {name: notices.sha((ROOT / name).read_bytes()) for name in names}
        if any(source["files"][name]["sha256"] != pin for name, pin in pins.items()):
            raise ValueError("Cargo input changed during audit")
        return dict(pins, index=notices.sha(files[notices.PREFIX + "INDEX.json"]),
                    collector=notices.sha((ROOT / "scripts/tidewater/collect_rust_notices.py").read_bytes()),
                    graph_receipt=notices.sha((args.evidence / "notice-graph.json").read_bytes()),
                    recalculation_receipt=notices.sha((args.evidence / "notice-candidate.json").read_bytes()))

    before = snapshot()
    results = []
    manifest = ROOT / "apps/forge_studio/Cargo.toml"
    for target, feature, request in ((game_kit.TARGET, "tauri/custom-protocol", []),
                                     ("wasm32-unknown-unknown", "web", ["forge_studio/web"]),
                                     (game_kit.TARGET, "vulkan", ["vulkan"])):
        resolved = dependencies(metadata(manifest, target=target, features=(feature,),
                                         no_default_features=feature == "web"), "forge_studio")
        ids = sorted(notices.staged_ids(resolved, indexed, ROOT))
        entry, = [r for r in base["requests"] if r["package"] == "forge_studio"
                  and r["features"] == request and r["target"] == target]
        recorded = sorted(entry["package_ids"])
        if recorded != ids or set(ids) - covered:
            raise ValueError(f"Staged notice scope differs for {feature}")
        results.append(dict(target=target, manifest=str(manifest), features=[feature],
                            index_request_features=request, no_default_features=feature == "web",
                            include_root_dev=False, ids_equal=True, resolved_only=[], index_only=[],
                            resolved_ids_missing_from_bundle=[], unresolved_identity_cases=[],
                            resolved_package_count=len(ids), index_package_count=len(recorded),
                            resolved_ids_sha256=notices.sha(json.dumps(ids).encode()),
                            index_ids_sha256=notices.sha(json.dumps(recorded).encode())))
    after = snapshot()
    replay = notices.prepare(args.evidence / "bundle", args.evidence / "notice-candidate.json",
                             args.evidence / "notice-graph.json", source, ROOT / "THIRD_PARTY_NOTICES.md")
    if after != before or replay.portable_indices != prepared.portable_indices:
        raise ValueError("Studio notice inputs changed")
    audit = dict(schema="forge.gate7.studio-notice-scope-audit.v1", inputs_sha256_before=before,
                 inputs_sha256_after=after, changed_inputs=[], index_sha256_matches_recalculation=True,
                 distribution_qualified=False, gate_closed=False, results=results[:2], vulkan=results[2])
    with (args.evidence / "audit-studio.json").open("xb") as stream:
        stream.write(encode(audit))


def refresh(args):
    os.environ["CARGO_HOME"] = str(ROOT / ".build/cargo-home")
    previous = pinned(args.previous_source, args.previous_source_sha256)
    receipt = args.previous / "notice-candidate.json"
    old = pinned(receipt, args.previous_sha256)
    bundle = args.previous / "bundle"
    prepared = notices.prepare(bundle, receipt, args.previous / "notice-graph.json",
                               previous, ROOT / "THIRD_PARTY_NOTICES.md")
    files = dict(prepared.files)
    source = json.loads((args.evidence / "source-inputs.json").read_bytes())
    index = json.loads(files[notices.PREFIX + "INDEX.json"])
    scopes, requests, packages = graph_scopes(index)
    updates = extend_bundle(args, files, index, packages, requests)
    # Keep owner-approved indices intact. Describe manifest drift separately.
    changes = {}
    forge = json.loads(files[notices.PREFIX + "FORGE-ORIGINAL-NOTICES.json"])
    for item in forge["packages"]:
        for text in item["notices"]:
            name = game_kit.application_sources.relative(text["source"])
            if notices.sha(notices.read_regular(ROOT / name, notices.MAX_FILE, name)) != text["sha256"]:
                raise ValueError(f"Changed original notice {name}")
        name = item["manifest"]
        current = source["files"][name]["sha256"]
        if item["manifest_sha256"] != current:
            changes[name] = dict(historical=item["manifest_sha256"], current=current)
    pins = notices.cargo_inputs(source)
    graph = encode(dict(schema="forge.gate7.current-delivery-five-unresolved-graph.v1",
                        failed=False, paths_changed_during_run=[],
                        manifests_and_locks_sha256=pins, scopes=scopes))
    if not source_inputs_equal(shared_source_inputs(ROOT), source):
        raise ValueError("Build inputs changed, refresh the build evidence")
    candidate = dict(old, **updates, graph_evidence_sha256=notices.sha(graph),
                     manifest_snapshot_sha256=notices.sha(json.dumps(pins, sort_keys=True).encode()),
                     previous_candidate_sha256=args.previous_sha256, manifest_changes=changes,
                     note="Private recheck only. Original ownership receipts preserved.")
    with (args.evidence / "notice-graph.json").open("xb") as stream:
        stream.write(graph)
    with (args.evidence / "notice-candidate.json").open("xb") as stream:
        stream.write(encode(candidate))
    bundle = args.evidence / "bundle"
    current = notices.prepare(bundle, args.evidence / "notice-candidate.json", args.evidence / "notice-graph.json",
                    source, ROOT / "THIRD_PARTY_NOTICES.md")
    audit_studio(args, source, current)
    print("Private candidate", notices.sha(encode(candidate)), "bundle", bundle)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("previous", "previous-source", "evidence", "kit", "kit-manifest"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--previous-source-sha256", required=True)
    parser.add_argument("--previous-sha256", required=True)
    parser.add_argument("--kit-sha256", required=True)
    refresh(parser.parse_args())
