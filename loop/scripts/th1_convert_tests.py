#!/usr/bin/env python3
"""TH-1 stage C: convert `#[path = "../src/..."] mod X;` test includes to the
single `truck123d::test_internals::X` library door.

The script preserves each file's own `#![allow(...)]`, imports, fixtures and
test bodies. It only rewrites the path-declaration pairs, keeping the local
module name (an alias when the local name differs from the library name) and
the declaration's visibility.

Usage:
    python loop/scripts/th1_convert_tests.py [--limit N] [--dry-run] [--list]

With no --limit, every convertible file is processed. With --limit N, the first
N files (sorted) that still carry a source include are processed, so repeated
invocations walk the tree in batches.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

TESTS = Path("truck123d/tests")
PATH_RE = re.compile(r'^\s*#\[path\s*=\s*"(\.\./src/[^"]+)"\]\s*$')
MOD_RE = re.compile(r"^\s*(pub\s+)?mod\s+(\w+)\s*;\s*$")

# Files that cannot convert without a test-logic change. They keep their
# `#[path]` include (H3 false: they consume cfg(test)-only seams).
SKIP = {
    name: "uses bd_bridge::with_trace_capture, a #[cfg(test)]-only seam"
    for name in (
        "bo061_probe_policy.rs",
        "lp_budget_read1.rs",
        "lp_depth_lift1.rs",
        "lp_flux_install_audit1.rs",
        "lp_sched_timers1.rs",
        "lp_tubeshell_read1.rs",
    )
}
SKIP["lp_w4_radius_select.rs"] = (
    "uses characteristic::interior_critical_seeds_unselected, a #[cfg(test)]-only hook"
)
SKIP["lp_trace_exit2.rs"] = (
    "uses tangent_tube::continue_trace_leaf_legacy, a #[cfg(test)]-only hook"
)
SKIP["lp_trace_exit3.rs"] = (
    "uses tangent_tube::continue_trace_leaf_legacy, a #[cfg(test)]-only hook"
)
SKIP["lp_trace_exit4.rs"] = (
    "uses tangent_tube::continue_trace_leaf_from_proposal, a #[cfg(test)]-only hook"
)
SKIP["lp_arm_knob1.rs"] = (
    "relied on its own module-tree copy (cfg(test) behaviour); own copy restores the pre-change verdict"
)
SKIP["bo080_ec.rs"] = (
    "relied on its own module-tree copy (cfg(test) behaviour); own copy restores the pre-change verdict"
)
SKIP["lp_topo3_ledger.rs"] = (
    "relied on its own module-tree copy (cfg(test) behaviour); own copy restores the pre-change verdict"
)
SKIP["lp_seed_leaf_accounting.rs"] = (
    "relied on its own module-tree copy (cfg(test) behaviour); own copy restores the pre-change verdict"
)
SKIP["lp_seed_domain_wiring.rs"] = (
    "relied on its own module-tree copy (cfg(test) behaviour); own copy restores the pre-change verdict"
)
SKIP["lp_w3_face_memo.rs"] = (
    "relied on its own module-tree copy (cfg(test) behaviour); own copy restores the pre-change verdict"
)
SKIP["lpadm_2p_seed_diagnosis.rs"] = (
    "relied on its own module-tree copy (cfg(test) behaviour); own copy restores the pre-change verdict"
)
SKIP["lp_wave2_e5_transplant.rs"] = (
    "relied on its own module-tree copy (cfg(test) behaviour); own copy restores the pre-change verdict"
)
SKIP["lp_e4net_deg1.rs"] = (
    "uses bd_bridge::capture_end_of_run_summaries, a #[cfg(test)]-only seam"
)
SKIP["lp_e4net_read1.rs"] = (
    "uses bd_bridge::capture_end_of_run_summaries, a #[cfg(test)]-only seam"
)
SKIP["lp_mirror_hyg1.rs"] = (
    "uses bd_bridge::capture_end_of_run_summaries, a #[cfg(test)]-only seam"
)
SKIP["lp_flux_arm1.rs"] = (
    "uses membership::arm_decide_probe, a #[cfg(test)]-only flux-arm hook"
)
SKIP["lp_flux_arm2.rs"] = (
    "uses membership::arm_*_probe, #[cfg(test)]-only flux-arm hooks"
)
SKIP["lp_cert_fixture1.rs"] = (
    "uses characteristic::cert_fixture_artifacts and tangent_tube::point_cofactor_minors, "
    "both #[cfg(test)]-only fixture seams"
)


def normalize_refusal(text: str) -> tuple[str, bool]:
    """Replace the local CT-000 refusal stand-in with the library vocabulary."""
    marker = "pub enum AtlasRefusal"
    changed = False
    while True:
        enum_at = text.find(marker)
        if enum_at < 0:
            return text, changed
        mod_matches = list(re.finditer(r"pub mod refusal\s*\{", text[:enum_at]))
        if not mod_matches:
            return text, changed
        mod_match = mod_matches[-1]
        open_at = text.index("{", mod_match.start())
        depth = 0
        close_at = None
        for index in range(open_at, len(text)):
            char = text[index]
            if char == "{":
                depth += 1
            elif char == "}":
                depth -= 1
                if depth == 0:
                    close_at = index + 1
                    break
        if close_at is None:
            return text, changed
        line_start = text.rfind("\n", 0, mod_match.start()) + 1
        indent = text[line_start : mod_match.start()]
        text = (
            text[:line_start]
            + indent
            + "pub use truck123d::test_internals::refusal;"
            + text[close_at:]
        )
        changed = True


def canonical_name(rel: str) -> str:
    parts = rel.split("/")
    last = parts[-1]
    if last == "mod.rs":
        return parts[-2]
    return last[:-3] if last.endswith(".rs") else last


def find_blocks(lines: list[str]) -> list[tuple[int, int, str, str, bool, str]]:
    """Return (path_line, mod_line, rel, local, is_pub, canonical)."""
    blocks = []
    for i, line in enumerate(lines):
        match = PATH_RE.match(line)
        if not match or i + 1 >= len(lines):
            continue
        mod = MOD_RE.match(lines[i + 1])
        if not mod:
            continue
        rel = match.group(1)[len("../") :]
        blocks.append(
            (i, i + 1, rel, mod.group(2), bool(mod.group(1)), canonical_name(rel))
        )
    return blocks


def newline_of(line: str) -> str:
    return "\r\n" if line.endswith("\r\n") else "\n"


def convert(path: Path, dry_run: bool) -> tuple[str, str]:
    if path.name in SKIP:
        return "skipped", SKIP[path.name]
    with path.open("r", encoding="utf-8", newline="") as handle:
        text = handle.read()
    lines = text.splitlines(keepends=True)
    blocks = find_blocks(lines)
    if not blocks:
        return "skipped", "no #[path = \"../src/...\"] module declaration"

    replacements = {}
    seen = set()
    details = []
    for path_line, mod_line, _rel, local, is_pub, canonical in blocks:
        if local in seen:
            return "skipped", f"local module name {local!r} is declared twice"
        seen.add(local)
        vis = "pub use" if is_pub else "use"
        if local == canonical:
            use = f"{vis} truck123d::test_internals::{canonical};"
        else:
            use = f"{vis} truck123d::test_internals::{canonical} as {local};"
        replacements[path_line] = use
        replacements[mod_line] = None
        details.append(f"{canonical}->{local}" if canonical != local else canonical)

    out = []
    for index, line in enumerate(lines):
        if index in replacements:
            replacement = replacements[index]
            if replacement is not None:
                out.append(replacement + newline_of(line))
        else:
            out.append(line)
    new_text = "".join(out)
    new_text, normalized = normalize_refusal(new_text)
    if normalized:
        details.append("refusal stand-in -> library refusal")
    if not dry_run:
        with path.open("w", encoding="utf-8", newline="") as handle:
            handle.write(new_text)
    return "converted", ", ".join(details)


def normalize_all(dry_run: bool) -> int:
    changed = 0
    for path in sorted(TESTS.glob("*.rs")):
        with path.open("r", encoding="utf-8", newline="") as handle:
            text = handle.read()
        new_text, normalized = normalize_refusal(text)
        if normalized:
            changed += 1
            print(f"normalized {path.name}: refusal stand-in -> library refusal")
            if not dry_run:
                with path.open("w", encoding="utf-8", newline="") as handle:
                    handle.write(new_text)
    print(f"\n{changed} files normalized")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--limit", type=int, default=None)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--normalize-all", action="store_true")
    args = parser.parse_args()

    if args.normalize_all:
        return normalize_all(args.dry_run)

    files = sorted(TESTS.glob("*.rs"))
    pending = [
        path
        for path in files
        if path.name not in SKIP
        and find_blocks(path.read_text(encoding="utf-8", newline="").splitlines(keepends=True))
    ]
    if args.list:
        for path in pending:
            print(path.name)
        print(f"{len(pending)} files still carry source includes", file=sys.stderr)
        return 0

    selected = pending if args.limit is None else pending[: args.limit]
    converted = 0
    skipped = 0
    for path in selected:
        status, detail = convert(path, args.dry_run)
        if status == "converted":
            converted += 1
        else:
            skipped += 1
        print(f"{status:9} {path.name}: {detail}")
    # Recompute the true remainder from the tree (dry runs do not change it).
    left = sum(
        1
        for path in files
        if path.name not in SKIP
        and find_blocks(path.read_text(encoding="utf-8", newline="").splitlines(keepends=True))
    )
    print(
        f"\n{converted} converted, {skipped} skipped; {left} files still carry source includes"
        + (f"; skipped by design: {', '.join(sorted(SKIP))}" if SKIP else "")
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
