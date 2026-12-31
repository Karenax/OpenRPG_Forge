"""Check the replacement plan against the Rust declarations, without building.

This is a structural inventory. Only a running Studio can prove reachability.
"""
import argparse
import csv
import hashlib
import json
import os
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
STUDIO = ROOT / "apps/forge_studio/src"
PROJECT = ROOT / "crates/forge_project/src"


def read(path):
    return path.read_text(encoding="utf-8-sig")


def body(path, marker, end="\n}"):
    text = read(path)
    if text.count(marker) != 1:
        raise ValueError(f"{path}: expected exactly one {marker}")
    return text.split(marker)[1].split(end, 1)[0]


def check(label, actual, expected):
    current, planned = Counter(actual), Counter(expected)
    if current and current == planned and max(current.values()) == 1:
        print(f"{label}: {len(current)}")
        return True
    print(f"{label}: added {current-planned}, missing {planned-current}, "
          f"duplicates {[k for k, n in current.items() if n > 1]}")
    return False


def legacy_inventory():
    """Track declared components, call sites and names, independent of line drift."""
    path = ROOT / "docs/planning/INVENTAIRE_STUDIO_N25.csv"
    with path.open(encoding="utf-8-sig", newline="") as stream:
        rows = list(csv.DictReader(stream, delimiter=";"))
    sources = {}
    missing = []
    mounts = Counter()
    definitions = set()
    for row in rows:
        rel = row["Source"].replace("Preuves-et-analyses/gate10/", "apps/forge_studio/vulkan/")
        path = ROOT / rel
        if not path.resolve().is_relative_to(ROOT):
            raise ValueError(f"Outside repository: {rel}")
        if rel not in sources:
            sources[rel] = read(path)
        source = sources[rel]
        name = row["Libellé ou expression"]
        kind = row["Type"]
        if kind == "Montage":
            mounts[rel, name.split(" · ")[0]] += 1
        elif kind == "Composant":
            definitions.add((rel, name))
            if not re.search(r"\bfn\s+" + re.escape(name) + r"\b", source):
                missing.append(row["ID"])
        elif kind in ("Tauri", "Variante", "Clavier") and name not in source:
            missing.append(row["ID"])
    for (rel, name), count in mounts.items():
        seen = len(re.findall(r"<\s*" + re.escape(name) + r"\b", sources[rel]))
        if seen < count:
            missing.append(f"{rel}: {name} ({seen}/{count})")
    # Compare complete enum sets, including additions from concurrent work.
    variants = {}
    controls = Counter()
    tags = {"button", "option", "input", "select", "summary", "fieldset", "textarea",
            "a", "dialog", "form"}
    for row in rows:
        rel = row["Source"].replace("Preuves-et-analyses/gate10/", "apps/forge_studio/vulkan/")
        if row["Type"] == "Variante":
            variants.setdefault((rel, row["Contexte"]), set()).add(row["Libellé ou expression"])
        if row["Type"] in tags:
            controls[rel, row["Type"]] += 1
    for (rel, name), expected in variants.items():
        match = re.search(r"\benum\s+" + re.escape(name) + r"\s*\{(.*?)^\}", sources[rel],
                          re.M | re.S)
        found = set(re.findall(r"^    (\w+)\s*[(,{]", match[1], re.M)) if match else set()
        if found != expected:
            missing.append(f"{rel}: {name} added {found-expected} missing {expected-found}")
    # N26 moved the task picker, N29 moved the independent map list.
    moves = {
        "apps/forge_studio/src/authoring_controls.rs":
            ("creation_compass.rs", "authoring-task-picker"),
        "apps/forge_studio/src/workspace_controls/adoption.rs":
            ("authoring_catalog.rs", "AuthoringRequest::ListZones"),
    }
    for (rel, tag), count in controls.items():
        actual = len(re.findall("<" + tag + r"\b", sources[rel]))
        if actual < count and rel in moves:
            target, marker = moves[rel]
            destination = read(STUDIO / target)
            if marker in destination:
                print(f"{rel} -> {target}: {tag} ({count-actual})")
                if target == "creation_compass.rs":
                    picker = destination.split('class="authoring-task-picker"', 1)[1].split("</label>", 1)[0]
                    if tag == "option" and "TOOLS.into_iter().map" in picker:
                        entries = destination.split("const TOOLS:", 1)[1].split("\n];", 1)[0]
                        targets = set(re.findall(r'target: "([^"]+)"', entries))
                        required = {".authoring-gameplay-editor", ".creator-dialogue-graph",
                                    ".creator-quest-flow", ".creator-script-editor", ".assistant-controls"}
                        if required <= targets:
                            actual += 1 + len(targets)
                    elif tag == "select" and "<select " in picker:
                        actual += 1
                else:
                    actual += len(re.findall("<" + tag + r"\b", destination))
        if actual < count:
            missing.append(f"{rel}: {tag} ({actual}/{count})")
    print(f"{len(variants)} enums, {sum(controls.values())} control tags")
    current = set()
    for path in STUDIO.rglob("*.rs"):
        for name in re.findall(r"#\[component\](?:\s*#\[[^\]]+\])*\s*(?:pub(?:\([^)]*\))?\s+)?fn\s+(\w+)", read(path)):
            current.add((path.relative_to(ROOT).as_posix(), name))
    print(f"N25: {len(rows)} rows, {len(sources)} sources, {len(definitions)} components, "
          f"{sum(mounts.values())} mounts, {len(missing)} discrepancies")
    if current - definitions:
        print("Additional components:", sorted(name for _, name in current - definitions))
    for label in missing:
        print(label)
    return not missing


def windows_kit(expected_sha256):
    """Probe only the shared development kit explicitly pinned by the operator."""
    from tidewater import collect_rust_notices

    sys.path.insert(0, str(ROOT / "scripts/delivery"))
    import game_kit

    manifest = ROOT / ".build/frontend/studio/forge-game-export-v1.json"
    kit = ROOT / ".build/cargo-target/debug/game-export-kit"
    raw = game_kit.physical_file(manifest).read_bytes()
    if hashlib.sha256(raw).hexdigest() != expected_sha256.lower():
        raise ValueError("Unexpected shared kit manifest")
    data = json.loads(raw)
    if data["platform"] != "windows-x64" or data["launcher"] != game_kit.LAUNCHER:
        raise ValueError("Unexpected launcher or platform")
    entries = {item["path"]: item for item in data["files"]}
    if len(entries) != len(data["files"]):
        raise ValueError("Duplicate kit entry")
    index_path = "licenses/rust-runtime-candidate/INDEX.json"
    actual = game_kit.inventory(kit)
    if {item["path"]: item for item in actual} != entries:
        raise ValueError("Shared kit inventory differs from the embedded manifest")
    game_kit.verify_staged_notices(kit, actual)
    game_kit.require_windows_x64_executable(kit / "bin/forge-module.exe")

    ok = True
    try:
        game_kit.verify_launcher(kit / game_kit.LAUNCHER)
        print("Standalone launcher: embedded frontend verified")
    except (ValueError, subprocess.SubprocessError) as error:
        print(f"Standalone launcher: {error}")
        ok = False

    requests = json.loads((kit / index_path).read_bytes())["requests"]
    os.environ["CARGO_HOME"] = str(ROOT / ".build/cargo-home")
    for package, manifest, features, no_defaults in (
        ("forge_runtime", "Cargo.toml", ("forge_runtime/module-game",), True),
        ("forge_launcher_prototype", "apps/forge_launcher/Cargo.toml", ("standalone",), False),
    ):
        metadata = collect_rust_notices.metadata(
            ROOT / manifest, target=game_kit.TARGET, features=features,
            no_default_features=no_defaults,
        )
        closure = collect_rust_notices.dependencies(metadata, package)
        matches = [r for r in requests if r["package"] == package
                   and r["target"] == game_kit.TARGET and r["features"] == list(features)
                   and r["no_default_features"] is no_defaults and not r["include_root_dev"]]
        if len(matches) != 1:
            raise ValueError(f"Missing or ambiguous notice scope for {package}")
        recorded = set(matches[0]["package_ids"])
        current = set(game_kit.runtime_notices.staged_ids(closure, recorded, ROOT))
        print(f"{package}: {len(current)} current, {len(recorded)} recorded, "
              f"{len(current-recorded)} missing, {len(recorded-current)} obsolete")
        ok &= current == recorded
    return ok


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--windows-kit-sha256",
                        help="Check shared notices and run the pinned Windows launcher's embedded UI probe")
    args = parser.parse_args()
    plan = read(ROOT / "docs/planning/REMPLACEMENT_STUDIO.md")
    contracts = plan.split("## Contrôles techniques de couverture")[1].split("Pour N28,")[0]
    table = {}
    for line in contracts.splitlines():
        if line.startswith("| ") and chr(96) in line:
            header, _, entries = line.strip("|").split("|")
            group = header.strip().lstrip("[").split("]")[0].removeprefix("Commandes ")
            table.setdefault(group, []).extend(re.findall(r"\x60(\w+)\x60", entries))
    handlers = body(STUDIO / "main.rs", "tauri::generate_handler![", "])")
    actual = [v.strip().split("::")[-1] for v in handlers.split(",") if v.strip()]
    ok = check("Tauri", actual, table["Tauri"])
    for name, path in (("StudioCommand", STUDIO / "lib.rs"),
                       ("AuthoringRequest", PROJECT / "authoring.rs")):
        variants = body(path, f"pub enum {name} {{")
        ok &= check(name, re.findall(r"^    (\w+)\s*[(,{]", variants, re.M), table[name])
    fields = body(PROJECT / "zone_authoring.rs", "pub struct ZoneCorrections {")
    ok &= check("ZoneCorrections", re.findall(r"^    pub (\w+):", fields, re.M),
                table["ZoneCorrections"])
    inventory = plan.split("### Matrice des 34 écrans")[1].split('<a id="contrats">')[0]
    expected = re.findall(r"^\| (\d\d) \| ([^|]+?) \|", inventory, re.M)
    compass = STUDIO / "creation_compass.rs"
    screens = body(compass, "const SCREENS: [&str; 34] = [", "];")
    labels = re.findall(r'^\s*"([^"]+)",', screens, re.M)
    ok &= check("Screens", [(f"{i:02}", label) for i, label in enumerate(labels, 1)], expected)
    editor = read(STUDIO / "authoring_gameplay/editor/creator_controls/interface.rs")
    if len(labels) != 34 or "names=SCREENS" not in editor or "InterfaceScreen" not in editor:
        print("Check shared interface selection and layout board")
        ok = False
    ok &= legacy_inventory()
    if args.windows_kit_sha256:
        try:
            ok &= windows_kit(args.windows_kit_sha256)
        except (ValueError, OSError, KeyError, subprocess.SubprocessError) as error:
            print(f"Windows kit: {error}")
            ok = False
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
