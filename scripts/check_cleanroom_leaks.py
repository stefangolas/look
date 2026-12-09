#!/usr/bin/env python3
"""Clean-room leak and license gate (T3.1 / G-CLEANROOM).

Scans `.rs`, `.py`, and `.toml` files across `truck123d/`, `vendor/truck/`,
`src/`, and `tools/` (excluding `tools/brepbench/oracle_verifier/`) for
quarantined upstream symbols/URLs, and verifies `Cargo.toml` / `Cargo.lock`
contain no GPL/LGPL/AGPL dependencies linked into `look` or `truck123d`.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import sys
import tomllib
from collections import deque
from pathlib import Path

SCAN_DIRS = ("truck123d", "vendor/truck", "src", "tools")
SCAN_EXTENSIONS = {".rs", ".py", ".toml"}
EXCLUDED_PREFIXES = ("tools/brepbench/oracle_verifier/",)

EXACT_PATTERNS = (
    "Indirect_Predicates",
    "indirectPredicates",
    "implicitPoint",
    "CGAL::",
    "BRepAlgoAPI",
    "TopoDS_",
    "gp_Pnt",
    "SolveSpace",
    "libslvs",
    "OCP.BRep",
    "cadquery",
    "opencascade.org/git",
    "cgal.org/source",
)

CASE_INSENSITIVE_PATTERNS = (
    "indirect_predicates",
    "solvespace",
    "libslvs",
    "cadquery",
    "opencascade.org/git",
    "cgal.org/source",
)

QUARANTINED_CRATE_RE = re.compile(
    r"(^|[-_/])(cgal|opencascade|occt|solvespace|libslvs|indirect[-_]?predicates|cadquery)($|[-_/.])",
    re.IGNORECASE,
)

COPYLEFT_TOKEN_RE = re.compile(r"\b(A?GPL|LGPL)(?:-[0-9A-Za-z.+-]+)?\b", re.IGNORECASE)


def is_excluded(rel_posix: str) -> bool:
    return any(
        rel_posix == prefix.rstrip("/") or rel_posix.startswith(prefix)
        for prefix in EXCLUDED_PREFIXES
    )


def license_is_copyleft_required(expr: str) -> bool:
    """Return True if an SPDX license expression has no non-copyleft OR branch."""
    if not expr or not COPYLEFT_TOKEN_RE.search(expr):
        return False
    # Split top-level/parenthesized disjunctive OR / `/` alternatives:
    # e.g. "MIT OR Apache-2.0 OR LGPL-2.1-or-later" has permissive branches,
    # whereas "GPL-3.0-only" or "MIT AND LGPL-2.1-only" requires copyleft.
    stripped = expr.strip()
    if stripped.startswith("(") and stripped.endswith(")"):
        stripped = stripped[1:-1]
    branches = re.split(r"\s+OR\s+|\s*/\s*", stripped)
    return all(bool(COPYLEFT_TOKEN_RE.search(branch)) for branch in branches if branch.strip())


def scan_file_for_leaks(path: Path, rel_posix: str) -> list[dict]:
    hits: list[dict] = []
    text = path.read_text(encoding="utf-8", errors="replace")
    exact_re = re.compile("|".join(re.escape(p) for p in EXACT_PATTERNS))
    ci_re = re.compile("|".join(re.escape(p) for p in CASE_INSENSITIVE_PATTERNS), re.IGNORECASE)
    for lineno, line in enumerate(text.splitlines(), start=1):
        match = exact_re.search(line) or ci_re.search(line)
        if match:
            hits.append(
                {
                    "file": rel_posix,
                    "line": lineno,
                    "pattern": match.group(0),
                    "snippet": line.strip()[:160],
                }
            )
    return hits


def iter_dep_tables(manifest: dict):
    for key in ("dependencies", "dev-dependencies", "build-dependencies"):
        table = manifest.get(key)
        if isinstance(table, dict):
            yield key, table
    workspace = manifest.get("workspace")
    if isinstance(workspace, dict) and isinstance(workspace.get("dependencies"), dict):
        yield "workspace.dependencies", workspace["dependencies"]
    target = manifest.get("target")
    if isinstance(target, dict):
        for cfg, cfg_table in target.items():
            if not isinstance(cfg_table, dict):
                continue
            for key in ("dependencies", "dev-dependencies", "build-dependencies"):
                table = cfg_table.get(key)
                if isinstance(table, dict):
                    yield f"target.{cfg}.{key}", table


def check_cargo_manifests(root: Path) -> tuple[int, list[dict]]:
    manifests: list[Path] = []
    root_manifest = root / "Cargo.toml"
    if root_manifest.is_file():
        manifests.append(root_manifest)
    for scan_dir in SCAN_DIRS:
        base = root / scan_dir
        if not base.exists():
            continue
        for p in sorted(base.rglob("Cargo.toml")):
            rel = p.relative_to(root).as_posix()
            if not is_excluded(rel) and p not in manifests:
                manifests.append(p)

    violations: list[dict] = []
    for manifest_path in manifests:
        rel = manifest_path.relative_to(root).as_posix()
        data = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        pkg = data.get("package") or {}
        lic = pkg.get("license")
        if isinstance(lic, str) and license_is_copyleft_required(lic):
            violations.append(
                {
                    "file": rel,
                    "package": pkg.get("name", "?"),
                    "reason": f"copyleft package license: {lic}",
                }
            )
        for table_name, table in iter_dep_tables(data):
            for dep_name, dep_spec in table.items():
                git_url = dep_spec.get("git", "") if isinstance(dep_spec, dict) else ""
                pkg_alias = dep_spec.get("package", "") if isinstance(dep_spec, dict) else ""
                for candidate in (dep_name, pkg_alias, git_url):
                    if candidate and QUARANTINED_CRATE_RE.search(str(candidate)):
                        violations.append(
                            {
                                "file": rel,
                                "dependency": dep_name,
                                "table": table_name,
                                "reason": f"quarantined dependency/source: {candidate}",
                            }
                        )
    return len(manifests), violations


def _cargo_registry_src_dirs() -> list[Path]:
    cargo_home = Path(os.environ.get("CARGO_HOME", str(Path.home() / ".cargo")))
    src_root = cargo_home / "registry" / "src"
    if not src_root.is_dir():
        return []
    return sorted(p for p in src_root.iterdir() if p.is_dir())


def _reachable_from_roots(packages: list[dict], roots: tuple[str, ...]) -> set[str]:
    by_name: dict[str, list[dict]] = {}
    for pkg in packages:
        by_name.setdefault(pkg.get("name", ""), []).append(pkg)
    visited: set[str] = set()
    queue: deque[str] = deque(r for r in roots if r in by_name)
    while queue:
        name = queue.popleft()
        if name in visited:
            continue
        visited.add(name)
        for pkg in by_name.get(name, []):
            for dep in pkg.get("dependencies", []):
                dep_name = dep.split()[0]
                if dep_name not in visited:
                    queue.append(dep_name)
    return visited


def check_cargo_lock(root: Path) -> tuple[int, int, list[dict]]:
    lock_path = root / "Cargo.lock"
    if not lock_path.is_file():
        return 0, 0, []
    data = tomllib.loads(lock_path.read_text(encoding="utf-8"))
    packages = data.get("package", [])
    reachable = _reachable_from_roots(packages, ("look", "truck123d"))
    reg_dirs = _cargo_registry_src_dirs()
    cached_checked = 0
    violations: list[dict] = []

    for pkg in packages:
        name = pkg.get("name", "")
        version = pkg.get("version", "")
        source = pkg.get("source", "")
        scope = "linked(look/truck123d)" if name in reachable else "workspace"
        for candidate in (name, source):
            if candidate and QUARANTINED_CRATE_RE.search(str(candidate)):
                violations.append(
                    {
                        "file": "Cargo.lock",
                        "package": f"{name} {version}",
                        "scope": scope,
                        "reason": f"quarantined crate/source: {candidate}",
                    }
                )
        for reg_dir in reg_dirs:
            crate_toml = reg_dir / f"{name}-{version}" / "Cargo.toml"
            if crate_toml.is_file():
                cached_checked += 1
                try:
                    crate_data = tomllib.loads(crate_toml.read_text(encoding="utf-8", errors="replace"))
                    lic = (crate_data.get("package") or {}).get("license", "")
                except tomllib.TOMLDecodeError:
                    lic = ""
                if isinstance(lic, str) and license_is_copyleft_required(lic):
                    violations.append(
                        {
                            "file": "Cargo.lock",
                            "package": f"{name} {version}",
                            "scope": scope,
                            "reason": f"copyleft crate license: {lic}",
                        }
                    )
                break
    return len(packages), cached_checked, violations


def run_check(root: Path) -> dict:
    files_scanned = 0
    leaks: list[dict] = []

    for scan_dir in SCAN_DIRS:
        base = root / scan_dir
        if not base.exists():
            continue
        for path in sorted(base.rglob("*")):
            if not path.is_file() or path.suffix not in SCAN_EXTENSIONS:
                continue
            rel = path.relative_to(root).as_posix()
            if is_excluded(rel):
                continue
            files_scanned += 1
            leaks.extend(scan_file_for_leaks(path, rel))

    for root_file in ("Cargo.toml", "Cargo.lock"):
        p = root / root_file
        if p.is_file():
            files_scanned += 1
            leaks.extend(scan_file_for_leaks(p, root_file))

    manifests_checked, manifest_violations = check_cargo_manifests(root)
    lock_packages, cached_licenses, lock_violations = check_cargo_lock(root)
    license_violations = manifest_violations + lock_violations

    return {
        "root": str(root),
        "files_scanned": files_scanned,
        "cargo_manifests_checked": manifests_checked,
        "cargo_lock_packages": lock_packages,
        "cached_crate_licenses_checked": cached_licenses,
        "leaks": leaks,
        "license_violations": license_violations,
        "ok": not leaks and not license_violations,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parents[1],
        help="Repository root (default: parent of scripts/)",
    )
    parser.add_argument("--json", action="store_true", help="Print JSON summary")
    args = parser.parse_args()
    report = run_check(args.root.resolve())
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(
            f"cleanroom-gate: scanned {report['files_scanned']} files, "
            f"{report['cargo_manifests_checked']} Cargo.toml, "
            f"{report['cargo_lock_packages']} Cargo.lock packages "
            f"({report['cached_crate_licenses_checked']} cached licenses): "
            f"{len(report['leaks'])} leaks, {len(report['license_violations'])} license violations"
        )
        for leak in report["leaks"]:
            print(
                f"  LEAK {leak['file']}:{leak['line']} [{leak['pattern']}] {leak['snippet']}",
                file=sys.stderr,
            )
        for viol in report["license_violations"]:
            print(f"  LICENSE {viol}", file=sys.stderr)
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
