"""Start Forge with the current user's Kiara profile, including MCP stdio."""

import argparse
import os
from pathlib import Path
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kiara", type=Path, help="Local Kiara checkout")
    parser.add_argument("studio", type=Path, help="Local Forge Studio executable")
    parser.add_argument("studio_args", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    environment = os.environ.copy()
    if not environment.get("FORGE_ASSET_EMBEDDINGS_TOKEN"):
        root = args.kiara.resolve(strict=True)
        sys.path[:0] = [str(root / name) for name in ("client-qwen", "shared", "lanceur")]
        try:
            from client import read_relay_profile

            environment["FORGE_ASSET_EMBEDDINGS_TOKEN"] = read_relay_profile()["token"]
        except (ImportError, OSError, ValueError, KeyError) as error:
            # Keep stdio reserved for MCP and leave the normal lexical path usable.
            print(f"Accès Kiara indisponible ({type(error).__name__}).", file=sys.stderr)
    executable = args.studio.resolve(strict=True)
    return subprocess.call(
        [str(executable), *args.studio_args], cwd=executable.parent, env=environment
    )


if __name__ == "__main__":
    raise SystemExit(main())
