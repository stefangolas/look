#!/usr/bin/env python3
"""Fetch the pinned upstream earthtojake/text-to-cad corpus into .cache/ttc/.

Keeps the main look repository lean while making all upstream TTC assemblies
(hypercar, falcon_heavy, motorbike, f14d, qdd_actuator, lyra, juno, w16,
moonwatch, etc.) reproducible on demand.
"""

from __future__ import annotations

import argparse
import pathlib
import subprocess
import sys

REPO_URL = "https://github.com/earthtojake/text-to-cad.git"
PINNED_SHA = "bc9d27d8b271c797c9d3d3ede56ddbca1eb0cd24"


def run(cmd: list[str], cwd: pathlib.Path | None = None) -> None:
    print("+", " ".join(cmd), flush=True)
    subprocess.run(cmd, cwd=cwd, check=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--dest",
        type=pathlib.Path,
        default=pathlib.Path(__file__).resolve().parents[1] / ".cache" / "ttc",
        help="Destination directory (default: <repo>/.cache/ttc)",
    )
    parser.add_argument("--sha", default=PINNED_SHA, help="Commit SHA to checkout")
    args = parser.parse_args()

    dest: pathlib.Path = args.dest
    if (dest / ".git").exists():
        head = subprocess.check_output(
            ["git", "-C", str(dest), "rev-parse", "HEAD"], text=True
        ).strip()
        if head == args.sha:
            print(f"Already at pinned SHA {args.sha} in {dest}")
            return 0
        run(["git", "-C", str(dest), "fetch", "--depth", "1", "origin", args.sha])
        run(["git", "-C", str(dest), "checkout", "--detach", args.sha])
    else:
        dest.mkdir(parents=True, exist_ok=True)
        run(["git", "init", str(dest)])
        run(["git", "-C", str(dest), "remote", "add", "origin", REPO_URL])
        run(["git", "-C", str(dest), "fetch", "--depth", "1", "origin", args.sha])
        run(["git", "-C", str(dest), "checkout", "--detach", args.sha])

    print(f"Ready: {dest} @ {args.sha}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
