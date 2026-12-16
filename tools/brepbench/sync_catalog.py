#!/usr/bin/env python3
"""Clean-room L1 catalog synchronizer for the 612 public bmander/brep-bench specs.

Reads ONLY public markdown specs (``cases/<category>/*.md``) from a local
checkout of ``bmander/brep-bench`` (default: ``/tmp/brep-bench-specs``), parses
the TOML frontmatter between ``+++`` delimiters and the prose summary, and emits
a deterministic sorted ``tools/brepbench/catalog_612.json`` manifest.

Clean-room L1 guard:
  Strictly refuses any path containing ``/kernels/``, ``kernels\\``, or any
  path component named ``kernels``. Never touches external kernel code.
"""

from __future__ import annotations

import argparse
import ast
import json
import math
from pathlib import Path
import sys
import tomllib
from typing import Any, Mapping, Sequence

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

DEFAULT_SPECS_ROOT = Path("/tmp/brep-bench-specs")
DEFAULT_OUTPUT_PATH = Path(__file__).resolve().with_name("catalog_612.json")

EXPECTED_CATEGORY_COUNTS: dict[str, int] = {
    "boolean": 38,
    "chamfer": 43,
    "cnc": 5,
    "draft": 15,
    "edit": 53,
    "feature": 4,
    "fill": 2,
    "fillet": 49,
    "geometry": 20,
    "integration": 8,
    "loft": 7,
    "nurbs": 13,
    "offset": 64,
    "parts": 10,
    "primitives": 8,
    "scale": 15,
    "shell": 51,
    "singular": 12,
    "spline": 7,
    "sweep": 15,
    "swept": 98,
    "tangent": 51,
    "thicken": 24,
}

VALID_CLASSIFICATIONS: tuple[str, ...] = (
    "runnable_ok",
    "wave5_unblocked",
    "held_out_param",
    "analytic_surpass",
    "refused_r6",
    "refused_by_design",
    "pending_authoring",
)

_FORMULA_FUNCS: dict[str, Any] = {
    "sqrt": math.sqrt,
    "cbrt": math.cbrt,
    "exp": math.exp,
    "log": math.log,
    "abs": abs,
    "min": min,
    "max": max,
    "hypot": math.hypot,
    "floor": math.floor,
    "ceil": math.ceil,
    "sin": math.sin,
    "cos": math.cos,
    "tan": math.tan,
    "asin": math.asin,
    "acos": math.acos,
    "atan": math.atan,
    "atan2": math.atan2,
    "radians": math.radians,
    "degrees": math.degrees,
    "sind": lambda a: math.sin(math.radians(a)),
    "cosd": lambda a: math.cos(math.radians(a)),
    "tand": lambda a: math.tan(math.radians(a)),
}
_FORMULA_CONSTS: dict[str, float] = {"pi": math.pi}
_ALLOWED_AST_NODES = (
    ast.Expression,
    ast.BinOp,
    ast.UnaryOp,
    ast.Call,
    ast.Name,
    ast.Load,
    ast.Constant,
    ast.Add,
    ast.Sub,
    ast.Mult,
    ast.Div,
    ast.Pow,
    ast.USub,
    ast.UAdd,
    ast.Mod,
    ast.FloorDiv,
)


class CleanRoomPathError(ValueError):
    """Raised when a path references or traverses a forbidden kernels/ tree."""


def guard_clean_room_path(path: Path | str) -> Path:
    """Strictly refuse any path containing ``/kernels/``, ``kernels\\``, or a ``kernels`` segment."""
    raw = str(path)
    if "/kernels/" in raw or "kernels\\" in raw or raw.endswith("/kernels") or raw.endswith("\\kernels"):
        raise CleanRoomPathError(f"Clean-room guard refused path containing kernels/: {raw!r}")
    p = Path(path)
    if "kernels" in p.parts:
        raise CleanRoomPathError(f"Clean-room guard refused path with 'kernels' component: {raw!r}")
    try:
        resolved = p.resolve()
    except OSError:
        resolved = p
    res_raw = str(resolved)
    if "/kernels/" in res_raw or "kernels\\" in res_raw or "kernels" in resolved.parts:
        raise CleanRoomPathError(f"Clean-room guard refused resolved path touching kernels/: {res_raw!r}")
    return p


def _eval_formula(expr: int | float | str, env: Mapping[str, float]) -> float:
    """Safely evaluate a numeric or symbolic param bound formula."""
    if isinstance(expr, (int, float)):
        return float(expr)
    tree = ast.parse(str(expr), mode="eval")
    for node in ast.walk(tree):
        if not isinstance(node, _ALLOWED_AST_NODES):
            raise ValueError(f"Disallowed AST node {type(node).__name__} in formula {expr!r}")
        if isinstance(node, ast.Call):
            if not isinstance(node.func, ast.Name) or node.func.id not in _FORMULA_FUNCS:
                raise ValueError(f"Disallowed call in formula {expr!r}")
        if isinstance(node, ast.Constant) and not isinstance(node.value, (int, float)):
            raise ValueError(f"Disallowed constant in formula {expr!r}")
    scope: dict[str, Any] = {**_FORMULA_FUNCS, **_FORMULA_CONSTS, **env}
    return float(eval(compile(tree, "<param-bound>", "eval"), {"__builtins__": {}}, scope))


def _parse_markdown_spec(md_path: Path) -> tuple[dict[str, Any], str]:
    """Parse ``+++`` TOML frontmatter and Markdown prose body from a case spec."""
    guard_clean_room_path(md_path)
    text = md_path.read_text(encoding="utf-8")
    lines = text.splitlines()
    if not lines or lines[0].strip() != "+++":
        raise ValueError(f"{md_path}: missing opening +++ TOML frontmatter delimiter")
    end_idx: int | None = None
    for idx in range(1, len(lines)):
        if lines[idx].strip() == "+++":
            end_idx = idx
            break
    if end_idx is None:
        raise ValueError(f"{md_path}: missing closing +++ TOML frontmatter delimiter")
    fm_text = "\n".join(lines[1:end_idx])
    body_text = "\n".join(lines[end_idx + 1 :]).strip()
    meta = tomllib.loads(fm_text)
    return meta, body_text


def _extract_prose_summary(body: str, max_chars: int = 320) -> str:
    """Extract a clean single-line summary from the first Markdown paragraph."""
    paragraphs = [p.strip() for p in body.split("\n\n") if p.strip()]
    first = " ".join(paragraphs[0].split()) if paragraphs else ""
    if len(first) <= max_chars:
        return first
    cut = first[: max_chars - 3].rsplit(" ", 1)[0].rstrip(",;:")
    return f"{cut}..."


def _extract_param_schema(
    raw_params: Mapping[str, Any] | None,
) -> tuple[list[str], dict[str, dict[str, Any]]]:
    """Extract ordered parameter schema preserving both dynamic range formulas and default-evaluated bounds."""
    if not raw_params:
        return [], {}
    order: list[str] = []
    specs: dict[str, dict[str, Any]] = {}
    env: dict[str, float] = {}
    for idx, (name, raw_spec) in enumerate(raw_params.items()):
        order.append(name)
        default_val = float(raw_spec["value"])
        low_expr, high_expr = raw_spec["range"]
        min_at_default = _eval_formula(low_expr, env)
        max_at_default = _eval_formula(high_expr, env)
        env[name] = default_val
        specs[name] = {
            "order": idx,
            "default": default_val,
            "range": [low_expr, high_expr],
            "min_expr": low_expr,
            "max_expr": high_expr,
            "min_at_default": min_at_default,
            "max_at_default": max_at_default,
            "closed": str(raw_spec.get("closed", "")),
            "draw": raw_spec.get("draw"),
            "keep": raw_spec.get("keep"),
        }
    return order, specs


def _extract_measure_ref(raw_measure: Mapping[str, Any] | None) -> dict[str, Any] | None:
    if not raw_measure:
        return None
    out: dict[str, Any] = {"value": float(raw_measure["value"])}
    if "exact" in raw_measure:
        out["exact"] = str(raw_measure["exact"])
    if "formula" in raw_measure:
        out["formula"] = str(raw_measure["formula"])
    return out


def _classify_case(
    case_id: str,
    category: str,
    meta: Mapping[str, Any],
    existing_case: Any | None,
) -> tuple[str, str]:
    """Classify a public case into one of the 7 canonical operational buckets."""
    tags = set(meta.get("tags") or ())
    settled = bool(meta.get("settled", True))

    if existing_case is not None:
        outcome = getattr(existing_case, "expected_outcome", "ok")
        stratum = getattr(existing_case, "stratum", "")
        if outcome == "refused_r6":
            return "refused_r6", "in_repo_expected_refused_r6"
        if outcome == "analytic_only" or stratum == "brepbench_analytic_surpass":
            return "analytic_surpass", "in_repo_analytic_surpass"

    if "params" in meta and meta["params"]:
        return "held_out_param", "parameterized_brep_bench_params"

    if category in ("fill", "cnc", "swept"):
        return "refused_by_design", f"unsupported_freeform_or_surface_{category}"
    if category == "edit" and bool(tags & {"move-face", "offset-face"}) and "delete-face" not in tags:
        return "refused_by_design", "unsupported_direct_edit"
    if category == "fillet" and bool(tags & {"variable-radius", "g2", "flush", "pipe", "asymmetric"}):
        return "refused_by_design", "unsupported_variable_blend"
    if category == "chamfer" and "variable-distance" in tags:
        return "refused_by_design", "unsupported_variable_blend"
    if category == "shell" and "curved-opening" in tags:
        return "refused_by_design", "unsupported_curved_opening_shell"
    if category == "sweep" and bool(tags & {"variable-section", "twisted", "space-path"}):
        return "refused_by_design", "unsupported_freeform_sweep"
    if category == "loft" and bool(tags & {"guides", "twisted", "pythagorean-hodograph"}):
        return "refused_by_design", "unsupported_nurbs_skinning"
    if category == "spline" and bool(tags & {"space-path", "near-cusp", "offset"}):
        return "refused_by_design", "unsupported_freeform_sweep"
    if category == "scale" and bool(tags & {"solid-sweep", "free-form", "asymmetric"}):
        return "refused_by_design", "unsupported_scaled_freeform_or_blend"

    if category in ("integration", "geometry") or not settled:
        return "pending_authoring", "unsettled_or_reference_pending"

    if category in ("edit", "offset", "draft", "thicken", "tangent", "singular"):
        return "wave5_unblocked", f"wave5_{category}"
    if category == "nurbs":
        if tags & {"boolean", "tangent-crossing", "tangent-line"}:
            return "wave5_unblocked", "wave5_nurbs_ssi"
        return "refused_by_design", "unsupported_nurbs_skinning"
    if category == "chamfer" and bool(tags & {"asymmetric", "distance-angle"}):
        return "wave5_unblocked", "wave5_asymmetric_chamfer"
    if bool(
        tags
        & {
            "degenerate",
            "near-degenerate",
            "vanishing-face",
            "knife-edge",
            "sliver",
            "ssi",
            "pole",
            "apex",
            "tangent",
            "coincident",
            "pinch",
            "pinched-face",
            "closing",
        }
    ):
        return "wave5_unblocked", "wave5_ssi_or_degenerate_limit"

    if category in (
        "primitives",
        "boolean",
        "feature",
        "parts",
        "fillet",
        "chamfer",
        "shell",
        "loft",
        "sweep",
        "scale",
        "spline",
    ):
        return "runnable_ok", "core_kernel_capability"

    return "pending_authoring", "unclassified"


def build_catalog(
    specs_root: Path = DEFAULT_SPECS_ROOT,
    *,
    existing_cases_by_id: Mapping[str, Any] | None = None,
) -> dict[str, Any]:
    """Scan ``specs_root/cases/<category>/*.md`` and return deterministic catalog dict."""
    root = guard_clean_room_path(specs_root)
    cases_dir = guard_clean_room_path(root / "cases")
    if not cases_dir.is_dir():
        raise FileNotFoundError(f"Public cases directory not found: {cases_dir}")

    if existing_cases_by_id is None:
        from tools.brepbench.cases import CASES_BY_ID

        existing_cases_by_id = CASES_BY_ID

    entries: list[dict[str, Any]] = []
    category_counts: dict[str, int] = {}
    classification_counts: dict[str, int] = {k: 0 for k in VALID_CLASSIFICATIONS}
    seen_ids: set[str] = set()

    for cat_dir in sorted(p for p in cases_dir.iterdir() if p.is_dir()):
        guard_clean_room_path(cat_dir)
        category = cat_dir.name
        md_files = sorted(cat_dir.glob("*.md"))
        category_counts[category] = len(md_files)
        for md_path in md_files:
            slug = md_path.stem
            case_id = f"{category}/{slug}"
            if case_id in seen_ids:
                raise ValueError(f"Duplicate case_id encountered: {case_id}")
            seen_ids.add(case_id)

            meta, body = _parse_markdown_spec(md_path)
            existing = existing_cases_by_id.get(case_id)
            classification, cls_reason = _classify_case(case_id, category, meta, existing)
            if classification not in VALID_CLASSIFICATIONS:
                raise ValueError(f"Invalid classification {classification!r} for {case_id}")
            classification_counts[classification] = classification_counts.get(classification, 0) + 1

            param_order, param_specs = _extract_param_schema(meta.get("params"))
            settled = bool(meta.get("settled", True))
            tags = [str(t) for t in (meta.get("tags") or ())]

            entries.append(
                {
                    "case_id": case_id,
                    "category": category,
                    "slug": slug,
                    "title": str(meta.get("title", slug)),
                    "builder_module": f"tools.brepbench.categories.{category}",
                    "classification": classification,
                    "classification_reason": cls_reason,
                    "stratum": getattr(existing, "stratum", None) if existing is not None else None,
                    "category_stratum": f"brepbench_cat_{category}",
                    "settled": settled,
                    "parameterized": bool(param_order),
                    "param_order": param_order,
                    "param_specs": param_specs,
                    "tags": tags,
                    "volume_ref": _extract_measure_ref(meta.get("volume")),
                    "area_ref": _extract_measure_ref(meta.get("area")),
                    "tolerance": float(meta["tolerance"]) if "tolerance" in meta else None,
                    "reference": meta.get("reference"),
                    "requires": meta.get("requires"),
                    "origin": meta.get("origin"),
                    "has_let": bool(meta.get("let")),
                    "has_boundaries": bool(meta.get("boundaries")),
                    "prose_summary": _extract_prose_summary(body),
                }
            )

    entries.sort(key=lambda row: row["case_id"])
    return {
        "schema_version": "brepbench_catalog_612.v1",
        "source": "public_specs_only",
        "total_cases": len(entries),
        "categories": sorted(category_counts),
        "category_counts": {k: category_counts[k] for k in sorted(category_counts)},
        "classification_counts": {k: classification_counts[k] for k in sorted(classification_counts)},
        "cases": entries,
    }


def write_catalog(catalog: Mapping[str, Any], output_path: Path = DEFAULT_OUTPUT_PATH) -> Path:
    guard_clean_room_path(output_path)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    payload = json.dumps(catalog, indent=2, sort_keys=True, ensure_ascii=False) + "\n"
    output_path.write_text(payload, encoding="utf-8")
    return output_path


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--brepbench-root",
        type=Path,
        default=DEFAULT_SPECS_ROOT,
        help=f"Path to clean-room public brep-bench specs checkout (default: {DEFAULT_SPECS_ROOT})",
    )
    ap.add_argument(
        "--output",
        type=Path,
        default=DEFAULT_OUTPUT_PATH,
        help=f"Output JSON catalog path (default: {DEFAULT_OUTPUT_PATH})",
    )
    ap.add_argument(
        "--check",
        action="store_true",
        help="Verify generated catalog matches existing output file and expected 612 counts without rewriting",
    )
    args = ap.parse_args(list(argv) if argv is not None else None)

    catalog = build_catalog(args.brepbench_root)
    if catalog["category_counts"] != EXPECTED_CATEGORY_COUNTS:
        raise SystemExit(
            f"Category counts mismatch: got {catalog['category_counts']}, expected {EXPECTED_CATEGORY_COUNTS}"
        )
    if catalog["total_cases"] != 612:
        raise SystemExit(f"Expected 612 cases, got {catalog['total_cases']}")

    rendered = json.dumps(catalog, indent=2, sort_keys=True, ensure_ascii=False) + "\n"
    if args.check:
        guard_clean_room_path(args.output)
        existing_text = args.output.read_text(encoding="utf-8")
        if existing_text != rendered:
            raise SystemExit(f"{args.output} is out of date; re-run sync_catalog.py")
        print(f"catalog ok: {catalog['total_cases']} cases across {len(catalog['categories'])} categories")
        return 0

    out = write_catalog(catalog, args.output)
    print(
        f"wrote {out}: {catalog['total_cases']} cases across {len(catalog['categories'])} categories "
        f"({catalog['classification_counts']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
