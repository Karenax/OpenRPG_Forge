"""Inspect native Studio frames for an existing zone. No game save is opened."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import time

CASES = [(i, band) for i in range(1, 35) if i != 15
         for band in range(7 if i == 14 else 1)]
SIZES = {1080: 1920, 1440: 2560, 2160: 3840}
TEST = "module_game::qualification_scope_tests::interface_frame"


def frame(executable, document, screen, band, width, height, cooperative=False):
    test = ("module_game::cooperative::client::commerce::cooperative_frame"
            if cooperative else TEST)
    payload = json.dumps([document, screen, band, [width, height]]).encode()
    result = subprocess.run(
        [str(executable.resolve()), "--exact", test, "--ignored", "--nocapture"],
        input=payload, capture_output=True, timeout=180, check=False,
    )
    marker = b"FORGE-PREVIEW-1\n"
    if result.returncode or marker not in result.stdout:
        raise ValueError(result.stderr.decode(errors="replace")[-1400:] or "Frame missing")
    offset = result.stdout.index(marker) + len(marker)
    end = result.stdout.index(b"\n", offset)
    adapter, nodes = json.loads(result.stdout[offset:end])
    if adapter != "AMD Radeon RX 7800 XT":
        raise ValueError(f"Unexpected adapter: {adapter}")
    length = width * height * 4
    rgba = result.stdout[end + 1:end + 1 + length]
    if len(rgba) != length or b"1 passed" not in result.stdout[end + 1 + length:]:
        raise ValueError("Incomplete frame or unsuccessful test")
    if not any(rgba[3::4]) or all(
            rgba[c::4].count(rgba[c]) == width * height for c in range(4)):
        raise ValueError("Transparent or uniform frame")
    if cooperative:
        alpha = rgba[3::4]
        columns = [x for x in range(width) if any(alpha[x::width])]
        theme = (document.get("creator") or {}).get("interface") or {}
        design = theme.get("screens", {}).get(str(screen), {})
        expected = round(760 * design.get("width_percent", 100) / 100)
        measured = columns[-1] - columns[0] + 1
        if abs(measured - expected) > 1 or any(alpha[:width]) or any(alpha[-width:]):
            raise ValueError(f"Clipped panel or wrong width: {measured}, expected {expected}")
    elif not nodes:
        raise ValueError(f"No editable elements on screen {screen}, band {band}")
    return rgba, nodes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("zone", type=Path)
    parser.add_argument("--height", type=int, choices=SIZES, nargs="+", default=list(SIZES))
    parser.add_argument("--screen", type=int, choices=sorted({i for i, _ in CASES}), nargs="+")
    parser.add_argument("--cooperative", action="store_true",
                        help="Render the network client panels for 30 and 31 without a connection")
    args = parser.parse_args()
    if args.cooperative and args.screen and set(args.screen) - {30, 31}:
        parser.error("--cooperative supports only screens 30 and 31")
    adapter = Path(__file__).with_name("Get-ForgeTestAdapter.ps1")
    profile = json.loads(subprocess.check_output(
        ["pwsh", "-NoProfile", "-File", str(adapter), "-Backend", "Vulkan"]))
    os.environ.update(profile["nativeEnvironment"])
    document = json.loads(args.zone.read_bytes())["head"]["corrections"]["gameplay"]
    failures = []
    for height in args.height:
        width = SIZES[height]
        for screen, band in CASES:
            if args.cooperative and screen not in (30, 31):
                continue
            if args.screen and screen not in args.screen:
                continue
            while b"forge-module.exe" in subprocess.check_output(
                    ["tasklist", "/FI", "IMAGENAME eq forge-module.exe", "/NH"]).lower():
                time.sleep(5)
            start = time.monotonic()
            _, nodes = frame(args.executable, document, screen, band, width, height,
                             args.cooperative)
            outside = [key for key, x, y, w, h in nodes
                       if x+w/2 <= 0 or y+h/2 <= 0 or x-w/2 >= width or y-h/2 >= height]
            print(height, screen, band, len(nodes), len(outside),
                  round(time.monotonic()-start, 2), outside[:3], flush=True)
            if outside:
                failures.append((height, screen, band, outside))
    if failures:
        raise SystemExit(f"Elements entirely outside the viewport: {failures}")


if __name__ == "__main__":
    main()
