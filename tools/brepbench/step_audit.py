#!/usr/bin/env python3
"""Spec 2 v3 §6 Gate 4: independent external STEP export verification & audit.

Explicitly separates three verification domains so self-round-trip blindspots
cannot masquerade as external CAD interoperability:

1. ``independent_part21``: pure-Python ISO 10303-21 Part-21 structural, grammar,
   reference-integrity, B-rep 2-manifold shell/loop closure, and spline/analytic
   invariant checks (does not import ``truck123d`` or ``truck-stepio``).
2. ``internal_self_roundtrip``: ``truck123d.bd_inspect_step`` (and/or
   ``look inspect``), explicitly labeled ``is_external=False`` so internal
   self-round-trip can never satisfy external reader verification on its own.
3. ``external_readers``: genuine third-party STEP readers (``--external-cmd``,
   ``--external-python`` black-box STEP import, ``cascadio``, ``gmsh``,
   ``steputils``, ``f3d``), labeled ``is_external=True``.
"""

from __future__ import annotations

import argparse
from collections import Counter
import importlib
import importlib.util
import json
import math
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
from typing import Any, Callable, Mapping, Sequence

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench import run as runner  # noqa: E402
from tools.brepbench.cases import (  # noqa: E402
    CATALOG_612,
    BRepBenchCase,
    cases_for_prefix,
    get_case,
    get_catalog_case,
    resolve_params,
)

SCHEMA_VERSION = "look.step.audit.v1"
SCALAR_REL_TOL = 1.0e-6
MESH_VOLUME_REL_TOL = 2.0e-2

_ENTITY_LINE_RE = re.compile(r"#(\d+)\s*=\s*")
_REF_RE = re.compile(r"#(\d+)")
_BAD_FLOAT_TOKEN_RE = re.compile(
    r"(?<![A-Za-z0-9_.'#])(?:"
    r"nan|inf|-inf|\+inf|"
    r"[+-]?\d+(?:[eE][+-]?\d+)"
    r")(?![A-Za-z0-9_'])",
    re.IGNORECASE,
)

_KNOWN_SCHEMAS = (
    ("AP242", "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF"),
    ("AP214", "AUTOMOTIVE_DESIGN"),
    ("AP203", "CONFIG_CONTROL_DESIGN"),
    ("AP203", "ISO-10303-203"),
)


def _rel_err(actual: float, expected: float) -> float:
    return abs(actual - expected) / max(abs(expected), 1.0e-12)


def _strip_part21_strings(text: str) -> str:
    """Replace single-quoted Part-21 string contents with spaces for token scanning."""
    out: list[str] = []
    i = 0
    n = len(text)
    in_str = False
    while i < n:
        ch = text[i]
        if ch == "'":
            if in_str and i + 1 < n and text[i + 1] == "'":
                out.append("  ")
                i += 2
                continue
            in_str = not in_str
            out.append("'")
        elif in_str:
            out.append(" ")
        else:
            out.append(ch)
        i += 1
    return "".join(out)


def _split_toplevel_args(arg_text: str) -> list[str]:
    """Split a Part-21 argument list on top-level commas outside quotes and parens."""
    args: list[str] = []
    cur: list[str] = []
    depth = 0
    in_str = False
    i = 0
    n = len(arg_text)
    while i < n:
        ch = arg_text[i]
        if ch == "'":
            cur.append(ch)
            if in_str and i + 1 < n and arg_text[i + 1] == "'":
                cur.append("'")
                i += 2
                continue
            in_str = not in_str
        elif not in_str:
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
            elif ch == "," and depth == 0:
                args.append("".join(cur).strip())
                cur = []
                i += 1
                continue
            cur.append(ch)
        else:
            cur.append(ch)
        i += 1
    tail = "".join(cur).strip()
    if tail or args:
        args.append(tail)
    return args


def _parse_part21_statements(data_body: str) -> tuple[dict[int, tuple[str, str]], list[int], list[str]]:
    """Parse ``#id = ...;`` statements in a DATA section without external parsers."""
    entities: dict[int, tuple[str, str]] = {}
    duplicates: list[int] = []
    malformed: list[str] = []

    i = 0
    n = len(data_body)
    while i < n:
        while i < n and data_body[i].isspace():
            i += 1
        if i >= n:
            break
        if data_body[i : i + 2] == "/*":
            end_c = data_body.find("*/", i + 2)
            if end_c < 0:
                malformed.append("unterminated Part-21 /* comment")
                break
            i = end_c + 2
            continue
        m = _ENTITY_LINE_RE.match(data_body, i)
        if m is None:
            snippet = data_body[i : i + 60].strip().splitlines()[0]
            malformed.append(f"unexpected DATA token near {snippet!r}")
            semi = data_body.find(";", i)
            if semi < 0:
                break
            i = semi + 1
            continue
        eid = int(m.group(1))
        j = m.end()
        in_str = False
        stmt_end = -1
        while j < n:
            ch = data_body[j]
            if ch == "'":
                if in_str and j + 1 < n and data_body[j + 1] == "'":
                    j += 2
                    continue
                in_str = not in_str
            elif not in_str and ch == ";":
                stmt_end = j
                break
            j += 1
        if stmt_end < 0:
            malformed.append(f"unterminated entity statement #{eid}")
            break
        rhs = data_body[m.end() : stmt_end].strip()
        if eid in entities:
            duplicates.append(eid)
        if rhs.startswith("(") and rhs.endswith(")"):
            entities[eid] = ("_COMPLEX_", rhs[1:-1].strip())
        else:
            lp = rhs.find("(")
            rp = rhs.rfind(")")
            if lp <= 0 or rp != len(rhs) - 1:
                malformed.append(f"malformed entity body on #{eid}: {rhs[:60]!r}")
                entities[eid] = ("_INVALID_", rhs)
            else:
                etype = rhs[:lp].strip().upper()
                entities[eid] = (etype, rhs[lp + 1 : rp].strip())
        i = stmt_end + 1
    return entities, duplicates, malformed


def _parse_complex_records(body: str) -> list[tuple[str, str]]:
    """Parse ``TYPE_A(...) TYPE_B(...)`` inside a complex Part-21 instance."""
    records: list[tuple[str, str]] = []
    i = 0
    n = len(body)
    while i < n:
        while i < n and body[i].isspace():
            i += 1
        if i >= n:
            break
        lp = body.find("(", i)
        if lp < 0:
            break
        name = body[i:lp].strip().upper()
        depth = 1
        j = lp + 1
        in_str = False
        while j < n and depth > 0:
            ch = body[j]
            if ch == "'":
                if in_str and j + 1 < n and body[j + 1] == "'":
                    j += 2
                    continue
                in_str = not in_str
            elif not in_str:
                if ch == "(":
                    depth += 1
                elif ch == ")":
                    depth -= 1
            j += 1
        if depth != 0:
            break
        records.append((name, body[lp + 1 : j - 1].strip()))
        i = j
    return records


def _parse_float_list(text: str) -> list[float] | None:
    stripped = text.strip()
    if not (stripped.startswith("(") and stripped.endswith(")")):
        return None
    inner = stripped[1:-1].strip()
    if not inner:
        return []
    out: list[float] = []
    for tok in _split_toplevel_args(inner):
        try:
            val = float(tok)
        except ValueError:
            return None
        if not math.isfinite(val):
            return None
        out.append(val)
    return out


def _parse_int_list(text: str) -> list[int] | None:
    stripped = text.strip()
    if not (stripped.startswith("(") and stripped.endswith(")")):
        return None
    inner = stripped[1:-1].strip()
    if not inner:
        return []
    out: list[int] = []
    for tok in _split_toplevel_args(inner):
        try:
            out.append(int(tok))
        except ValueError:
            return None
    return out


def _parse_nested_float_list(text: str) -> list[list[float]] | None:
    stripped = text.strip()
    if not (stripped.startswith("(") and stripped.endswith(")")):
        return None
    rows = _split_toplevel_args(stripped[1:-1].strip())
    out: list[list[float]] = []
    for row in rows:
        parsed = _parse_float_list(row)
        if parsed is None:
            return None
        out.append(parsed)
    return out


def _parse_ref_list(text: str) -> list[int]:
    return [int(m) for m in _REF_RE.findall(text)]


def _parse_single_ref(text: str) -> int | None:
    refs = _parse_ref_list(text)
    return refs[0] if len(refs) == 1 else None


def _parse_int_scalar(text: str) -> int | None:
    try:
        return int(text.strip())
    except ValueError:
        return None


def _parse_step_bool(text: str) -> bool | None:
    t = text.strip().upper()
    if t == ".T.":
        return True
    if t == ".F.":
        return False
    return None


def _validate_knot_vector(
    eid: int,
    label: str,
    degree: int,
    ctrl_count: int,
    mults: list[int],
    knots: list[float],
    errors: list[str],
) -> None:
    if degree < 1:
        errors.append(f"#{eid} {label}: invalid degree {degree}")
        return
    if ctrl_count < degree + 1:
        errors.append(f"#{eid} {label}: ctrl_count={ctrl_count} < degree+1={degree + 1}")
        return
    if len(knots) != len(mults) or not knots:
        errors.append(
            f"#{eid} {label}: knot/multiplicity length mismatch ({len(knots)} vs {len(mults)})"
        )
        return
    if any(m < 1 for m in mults):
        errors.append(f"#{eid} {label}: non-positive knot multiplicity in {mults}")
        return
    for i in range(1, len(knots)):
        if knots[i] <= knots[i - 1]:
            errors.append(
                f"#{eid} {label}: non-strictly-increasing knots at index {i}: {knots[i - 1]!r} >= {knots[i]!r}"
            )
            return
    total_knots = sum(mults)
    if total_knots != ctrl_count + degree + 1:
        errors.append(
            f"#{eid} {label}: expanded knot count {total_knots} != ctrl_count + degree + 1 ({ctrl_count + degree + 1})"
        )
        return
    expanded: list[float] = []
    for k, m in zip(knots, mults):
        expanded.extend([k] * m)
    if expanded[ctrl_count] <= expanded[degree]:
        errors.append(
            f"#{eid} {label}: degenerate active domain [{expanded[degree]!r}, {expanded[ctrl_count]!r}]"
        )


def _audit_shell_manifold(
    shell_id: int,
    entities: Mapping[int, tuple[str, str]],
    errors: list[str],
) -> dict[str, int]:
    """Audit closedness and 2-manifold edge pairing of a STEP CLOSED_SHELL."""
    stype, sbody = entities[shell_id]
    sargs = _split_toplevel_args(sbody)
    face_ids = _parse_ref_list(sargs[1]) if len(sargs) >= 2 else []
    if not face_ids:
        errors.append(f"#{shell_id} {stype}: contains 0 faces")
        return {"faces": 0, "open_edges": 0, "nonmanifold_edges": 0}

    edge_uses: Counter[tuple[int, int]] = Counter()
    undirected_edge_count: Counter[int] = Counter()

    for fid in face_ids:
        f_entry = entities.get(fid)
        if f_entry is None:
            errors.append(f"#{shell_id}: missing face #{fid}")
            continue
        ftype, fbody = f_entry
        if ftype == "ORIENTED_FACE":
            fargs = _split_toplevel_args(fbody)
            target = _parse_single_ref(fargs[1]) if len(fargs) >= 2 else None
            if target is None or target not in entities:
                errors.append(f"#{fid} ORIENTED_FACE: unresolved face_element")
                continue
            ftype, fbody = entities[target]
        if ftype not in ("FACE_SURFACE", "ADVANCED_FACE"):
            errors.append(f"#{fid}: unexpected face entity {ftype}")
            continue
        fargs = _split_toplevel_args(fbody)
        if len(fargs) < 4:
            errors.append(f"#{fid} {ftype}: expected >= 4 arguments")
            continue
        bound_ids = _parse_ref_list(fargs[1])
        if not bound_ids:
            errors.append(f"#{fid} {ftype}: has 0 bounds")
            continue
        for bid in bound_ids:
            b_entry = entities.get(bid)
            if b_entry is None:
                errors.append(f"#{fid}: missing bound #{bid}")
                continue
            btype, bbody = b_entry
            if btype not in ("FACE_BOUND", "FACE_OUTER_BOUND"):
                errors.append(f"#{bid}: unexpected bound type {btype}")
                continue
            bargs = _split_toplevel_args(bbody)
            if len(bargs) < 3:
                errors.append(f"#{bid} {btype}: expected 3 arguments")
                continue
            loop_id = _parse_single_ref(bargs[1])
            bound_ori = _parse_step_bool(bargs[2])
            if loop_id is None or loop_id not in entities or bound_ori is None:
                errors.append(f"#{bid} {btype}: invalid loop ref or orientation")
                continue
            ltype, lbody = entities[loop_id]
            if ltype == "VERTEX_LOOP":
                continue
            if ltype != "EDGE_LOOP":
                errors.append(f"#{loop_id}: unexpected loop type {ltype}")
                continue
            largs = _split_toplevel_args(lbody)
            oedge_ids = _parse_ref_list(largs[1]) if len(largs) >= 2 else []
            if not oedge_ids:
                errors.append(f"#{loop_id} EDGE_LOOP: empty edge list")
                continue
            loop_verts: list[tuple[int, int]] = []
            for oe_id in oedge_ids:
                oe_entry = entities.get(oe_id)
                if oe_entry is None or oe_entry[0] != "ORIENTED_EDGE":
                    errors.append(f"#{loop_id}: invalid ORIENTED_EDGE #{oe_id}")
                    break
                oe_args = _split_toplevel_args(oe_entry[1])
                if len(oe_args) < 5:
                    errors.append(f"#{oe_id} ORIENTED_EDGE: expected 5 arguments")
                    break
                ec_id = _parse_single_ref(oe_args[3])
                oe_ori = _parse_step_bool(oe_args[4])
                if ec_id is None or ec_id not in entities or oe_ori is None:
                    errors.append(f"#{oe_id} ORIENTED_EDGE: invalid edge_curve or orientation")
                    break
                ec_type, ec_body = entities[ec_id]
                if ec_type != "EDGE_CURVE":
                    errors.append(f"#{ec_id}: expected EDGE_CURVE, got {ec_type}")
                    break
                ec_args = _split_toplevel_args(ec_body)
                if len(ec_args) < 5:
                    errors.append(f"#{ec_id} EDGE_CURVE: expected 5 arguments")
                    break
                vs = _parse_single_ref(ec_args[1])
                ve = _parse_single_ref(ec_args[2])
                if vs is None or ve is None:
                    errors.append(f"#{ec_id} EDGE_CURVE: missing start/end vertex")
                    break
                if vs == ve:
                    errors.append(f"#{ec_id} EDGE_CURVE: zero-endpoint self-loop vertex #{vs}")
                    break
                eff_fwd = oe_ori if bound_ori else (not oe_ori)
                u, v = (vs, ve) if eff_fwd else (ve, vs)
                loop_verts.append((u, v))
                edge_uses[(u, v)] += 1
                undirected_edge_count[ec_id] += 1
            if len(loop_verts) == len(oedge_ids):
                for k, (ua, va) in enumerate(loop_verts):
                    ub, _ = loop_verts[(k + 1) % len(loop_verts)]
                    if va != ub:
                        errors.append(
                            f"#{loop_id} EDGE_LOOP: disconnected vertex chain (#{va} != #{ub}) at slot {k}"
                        )
                        break

    open_edges = 0
    nonmanifold_edges = 0
    for (u, v), cnt in edge_uses.items():
        rev = edge_uses.get((v, u), 0)
        if cnt > 1:
            nonmanifold_edges += 1
            errors.append(f"#{shell_id}: duplicate directed edge (#{u} -> #{v}) count={cnt}")
        if rev == 0:
            open_edges += 1
            errors.append(f"#{shell_id}: open boundary edge (#{u} -> #{v}) missing twin")
    for ec_id, cnt in undirected_edge_count.items():
        if cnt != 2:
            if cnt < 2:
                open_edges += 1
            else:
                nonmanifold_edges += 1
            errors.append(f"#{shell_id}: EDGE_CURVE #{ec_id} used {cnt} times (expected 2)")
    return {
        "faces": len(face_ids),
        "open_edges": open_edges,
        "nonmanifold_edges": nonmanifold_edges,
    }


def audit_part21_step(step_path: Path | str) -> dict[str, Any]:
    """Run independent pure-Python ISO 10303-21 Part-21 structural, graph, and spline audit."""
    path = Path(step_path)
    errors: list[str] = []
    if not path.is_file():
        return {
            "reader": "independent_part21",
            "reader_kind": "independent_part21",
            "is_external": False,
            "ok": False,
            "errors": [f"STEP file not found: {path}"],
        }
    text = path.read_text(encoding="utf-8", errors="replace")
    stripped = text.strip()
    if not (stripped.startswith("ISO-10303-21;") and stripped.endswith("END-ISO-10303-21;")):
        errors.append("missing ISO-10303-21; .. END-ISO-10303-21; framing")

    header_idx = stripped.find("HEADER;")
    data_idx = stripped.find("DATA;")
    endsec_last = stripped.rfind("ENDSEC;")
    if header_idx < 0 or data_idx < 0 or endsec_last < 0 or not (header_idx < data_idx < endsec_last):
        errors.append("missing ordered HEADER; / DATA; / ENDSEC; sections")
        return {
            "reader": "independent_part21",
            "reader_kind": "independent_part21",
            "is_external": False,
            "ok": False,
            "errors": errors,
        }

    header_body = stripped[header_idx + len("HEADER;") : data_idx]
    schema_tag = "unknown"
    for label, token in _KNOWN_SCHEMAS:
        if token in header_body.upper():
            schema_tag = label
            break

    data_body = stripped[data_idx + len("DATA;") : endsec_last]
    token_scan = _strip_part21_strings(data_body)
    bad_floats = _BAD_FLOAT_TOKEN_RE.findall(token_scan)
    if bad_floats:
        errors.append(
            f"invalid Part-21 REAL literal(s) (missing decimal point or non-finite): {bad_floats[:5]}"
        )

    entities, duplicates, malformed = _parse_part21_statements(data_body)
    if duplicates:
        errors.append(f"duplicate entity IDs: {duplicates[:10]}")
    errors.extend(malformed[:10])

    # Verify every #ref in DATA points to a defined entity ID.
    dangling: list[tuple[int, int]] = []
    for eid, (_etype, ebody) in entities.items():
        clean_body = _strip_part21_strings(ebody)
        for ref_str in _REF_RE.findall(clean_body):
            ref_id = int(ref_str)
            if ref_id not in entities:
                dangling.append((eid, ref_id))
                if len(dangling) >= 10:
                    break
        if len(dangling) >= 10:
            break
    if dangling:
        errors.append(f"dangling entity reference(s): {dangling}")

    # Validate geometry/spline entities and closed shells.
    counts: Counter[str] = Counter()
    closed_shell_ids: list[int] = []
    for eid, (etype, ebody) in entities.items():
        if etype == "_COMPLEX_":
            recs = _parse_complex_records(ebody)
            rec_map = {name: args for name, args in recs}
            for rname, _ in recs:
                counts[rname] += 1
            if "B_SPLINE_CURVE" in rec_map and "B_SPLINE_CURVE_WITH_KNOTS" in rec_map:
                bsp_args = _split_toplevel_args(rec_map["B_SPLINE_CURVE"])
                k_args = _split_toplevel_args(rec_map["B_SPLINE_CURVE_WITH_KNOTS"])
                if len(bsp_args) >= 2 and len(k_args) >= 2:
                    deg = _parse_int_scalar(bsp_args[0])
                    ctrl_refs = _parse_ref_list(bsp_args[1])
                    mults = _parse_int_list(k_args[0])
                    knots = _parse_float_list(k_args[1])
                    if deg is None or mults is None or knots is None:
                        errors.append(f"#{eid} rational B-spline curve: invalid degree/knots/multiplicities")
                    else:
                        _validate_knot_vector(eid, "RATIONAL_B_SPLINE_CURVE", deg, len(ctrl_refs), mults, knots, errors)
                if "RATIONAL_B_SPLINE_CURVE" in rec_map:
                    w_args = _split_toplevel_args(rec_map["RATIONAL_B_SPLINE_CURVE"])
                    weights = _parse_float_list(w_args[0]) if w_args else None
                    if weights is None or not weights or any(w <= 0.0 for w in weights):
                        errors.append(f"#{eid} RATIONAL_B_SPLINE_CURVE: non-positive or invalid weights")
            if "B_SPLINE_SURFACE" in rec_map and "B_SPLINE_SURFACE_WITH_KNOTS" in rec_map:
                bsp_args = _split_toplevel_args(rec_map["B_SPLINE_SURFACE"])
                k_args = _split_toplevel_args(rec_map["B_SPLINE_SURFACE_WITH_KNOTS"])
                if len(bsp_args) >= 3 and len(k_args) >= 4:
                    u_deg = _parse_int_scalar(bsp_args[0])
                    v_deg = _parse_int_scalar(bsp_args[1])
                    ctrl_rows = _split_toplevel_args(bsp_args[2].strip()[1:-1]) if bsp_args[2].strip().startswith("(") else []
                    cu = len(ctrl_rows)
                    cv = len(_parse_ref_list(ctrl_rows[0])) if ctrl_rows else 0
                    u_mults = _parse_int_list(k_args[0])
                    v_mults = _parse_int_list(k_args[1])
                    u_knots = _parse_float_list(k_args[2])
                    v_knots = _parse_float_list(k_args[3])
                    if None in (u_deg, v_deg, u_mults, v_mults, u_knots, v_knots):
                        errors.append(f"#{eid} rational B-spline surface: invalid degree/knots/multiplicities")
                    else:
                        _validate_knot_vector(eid, "RATIONAL_B_SPLINE_SURFACE(u)", u_deg, cu, u_mults, u_knots, errors)
                        _validate_knot_vector(eid, "RATIONAL_B_SPLINE_SURFACE(v)", v_deg, cv, v_mults, v_knots, errors)
                if "RATIONAL_B_SPLINE_SURFACE" in rec_map:
                    w_args = _split_toplevel_args(rec_map["RATIONAL_B_SPLINE_SURFACE"])
                    w_grid = _parse_nested_float_list(w_args[0]) if w_args else None
                    if w_grid is None or not w_grid or any(not row or any(w <= 0.0 for w in row) for row in w_grid):
                        errors.append(f"#{eid} RATIONAL_B_SPLINE_SURFACE: non-positive or invalid weights")
            continue

        counts[etype] += 1
        if etype == "CLOSED_SHELL":
            closed_shell_ids.append(eid)
        elif etype == "DIRECTION":
            args = _split_toplevel_args(ebody)
            ratios = _parse_float_list(args[1]) if len(args) >= 2 else None
            if ratios is None or len(ratios) not in (2, 3) or sum(v * v for v in ratios) <= 0.0:
                errors.append(f"#{eid} DIRECTION: degenerate or invalid ratios")
        elif etype in ("CIRCLE", "CYLINDRICAL_SURFACE", "SPHERICAL_SURFACE"):
            args = _split_toplevel_args(ebody)
            try:
                r = float(args[2])
                if not (math.isfinite(r) and r > 0.0):
                    errors.append(f"#{eid} {etype}: non-positive radius {r!r}")
            except (IndexError, ValueError):
                errors.append(f"#{eid} {etype}: invalid radius")
        elif etype == "CONICAL_SURFACE":
            args = _split_toplevel_args(ebody)
            try:
                r = float(args[2])
                ang = float(args[3])
                if not (math.isfinite(r) and r >= 0.0 and math.isfinite(ang) and 0.0 < ang < math.pi * 0.5):
                    errors.append(f"#{eid} CONICAL_SURFACE: invalid radius={r!r} or semi_angle={ang!r}")
            except (IndexError, ValueError):
                errors.append(f"#{eid} CONICAL_SURFACE: invalid parameters")
        elif etype == "TOROIDAL_SURFACE":
            args = _split_toplevel_args(ebody)
            try:
                maj, minor = float(args[2]), float(args[3])
                if not (math.isfinite(maj) and maj > 0.0 and math.isfinite(minor) and minor > 0.0):
                    errors.append(f"#{eid} TOROIDAL_SURFACE: invalid radii ({maj!r}, {minor!r})")
            except (IndexError, ValueError):
                errors.append(f"#{eid} TOROIDAL_SURFACE: invalid radii")
        elif etype == "B_SPLINE_CURVE_WITH_KNOTS":
            args = _split_toplevel_args(ebody)
            if len(args) >= 8:
                deg = _parse_int_scalar(args[1])
                ctrl_refs = _parse_ref_list(args[2])
                mults = _parse_int_list(args[6])
                knots = _parse_float_list(args[7])
                if deg is None or mults is None or knots is None:
                    errors.append(f"#{eid} B_SPLINE_CURVE_WITH_KNOTS: invalid degree/knots/multiplicities")
                else:
                    _validate_knot_vector(eid, "B_SPLINE_CURVE_WITH_KNOTS", deg, len(ctrl_refs), mults, knots, errors)
        elif etype == "B_SPLINE_SURFACE_WITH_KNOTS":
            args = _split_toplevel_args(ebody)
            if len(args) >= 12:
                u_deg = _parse_int_scalar(args[1])
                v_deg = _parse_int_scalar(args[2])
                ctrl_rows = _split_toplevel_args(args[3].strip()[1:-1]) if args[3].strip().startswith("(") else []
                cu = len(ctrl_rows)
                cv = len(_parse_ref_list(ctrl_rows[0])) if ctrl_rows else 0
                u_mults = _parse_int_list(args[8])
                v_mults = _parse_int_list(args[9])
                u_knots = _parse_float_list(args[10])
                v_knots = _parse_float_list(args[11])
                if None in (u_deg, v_deg, u_mults, v_mults, u_knots, v_knots):
                    errors.append(f"#{eid} B_SPLINE_SURFACE_WITH_KNOTS: invalid degree/knots/multiplicities")
                else:
                    _validate_knot_vector(eid, "B_SPLINE_SURFACE_WITH_KNOTS(u)", u_deg, cu, u_mults, u_knots, errors)
                    _validate_knot_vector(eid, "B_SPLINE_SURFACE_WITH_KNOTS(v)", v_deg, cv, v_mults, v_knots, errors)

    has_solid = (counts["MANIFOLD_SOLID_BREP"] + counts["BREP_WITH_VOIDS"] + len(closed_shell_ids)) > 0
    if not has_solid:
        errors.append("no MANIFOLD_SOLID_BREP, BREP_WITH_VOIDS, or CLOSED_SHELL found")

    shell_stats = {"faces": 0, "open_edges": 0, "nonmanifold_edges": 0}
    for sid in closed_shell_ids:
        st = _audit_shell_manifold(sid, entities, errors)
        for k in shell_stats:
            shell_stats[k] += st[k]

    return {
        "reader": "independent_part21",
        "reader_kind": "independent_part21",
        "is_external": False,
        "ok": len(errors) == 0,
        "schema": schema_tag,
        "entity_count": len(entities),
        "closed_shells": len(closed_shell_ids),
        "solids": counts["MANIFOLD_SOLID_BREP"] + counts["BREP_WITH_VOIDS"],
        "shell_faces": shell_stats["faces"],
        "open_edges": shell_stats["open_edges"],
        "nonmanifold_edges": shell_stats["nonmanifold_edges"],
        "errors": errors,
    }


def _check_scalar_parity(
    verdict: dict[str, Any],
    *,
    expected_volume: float | None,
    expected_area: float | None,
) -> None:
    if not verdict.get("ok"):
        return
    if expected_volume is not None and "volume" in verdict and verdict["volume"] is not None:
        v = float(verdict["volume"])
        rel_v = _rel_err(v, expected_volume)
        verdict["vol_rel_err"] = rel_v
        if not math.isfinite(v) or rel_v > SCALAR_REL_TOL:
            verdict["ok"] = False
            verdict["detail"] = f"volume {v} differs from expected {expected_volume} (rel={rel_v:.3e})"
            return
    if expected_area is not None and "area" in verdict and verdict["area"] is not None:
        a = float(verdict["area"])
        rel_a = _rel_err(a, expected_area)
        verdict["area_rel_err"] = rel_a
        if not math.isfinite(a) or rel_a > SCALAR_REL_TOL:
            verdict["ok"] = False
            verdict["detail"] = f"area {a} differs from expected {expected_area} (rel={rel_a:.3e})"
            return
    if expected_volume is not None and "mesh_volume" in verdict and verdict["mesh_volume"] is not None:
        mv = float(verdict["mesh_volume"])
        rel_mv = _rel_err(mv, expected_volume)
        verdict["mesh_vol_rel_err"] = rel_mv
        if not math.isfinite(mv) or rel_mv > MESH_VOLUME_REL_TOL:
            verdict["ok"] = False
            verdict["detail"] = f"mesh_volume {mv} differs from expected {expected_volume} (rel={rel_mv:.3e})"


def run_internal_self_roundtrip(
    step_path: Path,
    *,
    mod: Any | None = None,
    look_bin: Path | str | None = None,
    expected_volume: float | None = None,
    expected_area: float | None = None,
) -> list[dict[str, Any]]:
    """Run internal ``bd_inspect_step`` / ``look inspect`` self-round-trip checks.

    Marked ``reader_kind="internal_self_roundtrip"`` and ``is_external=False``.
    """
    verdicts: list[dict[str, Any]] = []
    if mod is not None and callable(getattr(mod, "bd_inspect_step", None)):
        try:
            raw = mod.bd_inspect_step(str(step_path))
            rep = json.loads(raw) if isinstance(raw, str) else dict(raw)
            ok = rep.get("ok") is True and int(rep.get("solids", 0)) > 0 and int(rep.get("faces", 0)) > 0
            detail = "" if ok else str(rep.get("reason") or f"solids={rep.get('solids')} faces={rep.get('faces')}")
            v = {
                "reader": "bd_inspect_step",
                "reader_kind": "internal_self_roundtrip",
                "is_external": False,
                "ok": bool(ok),
                "solids": rep.get("solids"),
                "faces": rep.get("faces"),
                "volume": rep.get("volume"),
                "area": rep.get("area"),
                "mesh_volume": rep.get("mesh_volume"),
                "grade": rep.get("grade"),
                "detail": detail,
            }
            _check_scalar_parity(v, expected_volume=expected_volume, expected_area=expected_area)
            verdicts.append(v)
        except Exception as exc:  # noqa: BLE001
            verdicts.append(
                {
                    "reader": "bd_inspect_step",
                    "reader_kind": "internal_self_roundtrip",
                    "is_external": False,
                    "ok": False,
                    "detail": f"bd_inspect_step raised {type(exc).__name__}: {exc}",
                }
            )

    found_look = runner._find_look_bin(look_bin)
    if found_look is not None:
        proc = subprocess.run(
            [str(found_look), "inspect", str(step_path), "--json"],
            capture_output=True,
            text=True,
            check=False,
            timeout=60,
        )
        ok = False
        detail = ""
        tris = 0
        if proc.returncode == 0:
            try:
                insp = json.loads(proc.stdout)
                tris = int(insp.get("statistics", {}).get("triangles", 0))
                ok = insp.get("status") == "ok" and tris > 0
                if not ok:
                    detail = f"look inspect status={insp.get('status')!r} triangles={tris}"
            except json.JSONDecodeError as exc:
                detail = f"look inspect invalid JSON: {exc}"
        else:
            detail = (proc.stderr or proc.stdout or f"exit={proc.returncode}").strip()
        verdicts.append(
            {
                "reader": "look_inspect",
                "reader_kind": "internal_self_roundtrip",
                "is_external": False,
                "ok": ok,
                "triangles": tris,
                "detail": detail,
            }
        )
    return verdicts


def _run_external_cmd_reader(
    cmd_template: str,
    step_path: Path,
    *,
    expected_volume: float | None,
    expected_area: float | None,
) -> dict[str, Any]:
    if "{step}" in cmd_template:
        argv = shlex.split(cmd_template.replace("{step}", str(step_path)))
    else:
        argv = [*shlex.split(cmd_template), str(step_path)]
    proc = subprocess.run(argv, capture_output=True, text=True, check=False, timeout=120)
    verdict: dict[str, Any] = {
        "reader": "external_cmd",
        "reader_kind": "external_reader",
        "is_external": True,
        "command": argv[0] if argv else cmd_template,
        "ok": proc.returncode == 0,
        "detail": "",
    }
    lines = [ln.strip() for ln in (proc.stdout or "").splitlines() if ln.strip()]
    if lines:
        try:
            payload = json.loads(lines[-1])
            if isinstance(payload, dict):
                if "ok" in payload:
                    verdict["ok"] = bool(payload["ok"]) and proc.returncode == 0
                elif "status" in payload:
                    verdict["ok"] = payload["status"] == "ok" and proc.returncode == 0
                for key in ("volume", "area", "solids", "faces", "mesh_volume", "mesh_closed"):
                    if key in payload:
                        verdict[key] = payload[key]
                if not verdict["ok"]:
                    verdict["detail"] = str(payload.get("reason") or payload.get("detail") or "")
        except json.JSONDecodeError:
            pass
    if not verdict["ok"] and not verdict["detail"]:
        verdict["detail"] = (proc.stderr or proc.stdout or f"exit={proc.returncode}").strip()[-400:]
    _check_scalar_parity(verdict, expected_volume=expected_volume, expected_area=expected_area)
    return verdict


def _run_external_python_reader(
    python_exe: str,
    step_path: Path,
    *,
    expected_volume: float | None,
    expected_area: float | None,
) -> dict[str, Any]:
    probe = (
        "import json, sys\n"
        "from build123d import import_step\n"
        "s = import_step(sys.argv[1])\n"
        "solids = len(s.solids()) if hasattr(s, 'solids') else 1\n"
        "faces = len(s.faces()) if hasattr(s, 'faces') else 0\n"
        "valid = bool(s.is_valid()) if callable(getattr(s, 'is_valid', None)) else bool(getattr(s, 'is_valid', True))\n"
        "print(json.dumps({'ok': bool(valid and solids > 0 and faces > 0), 'solids': solids, 'faces': faces, 'volume': float(s.volume), 'area': float(s.area)}))\n"
    )
    proc = subprocess.run(
        [python_exe, "-c", probe, str(step_path)],
        capture_output=True,
        text=True,
        check=False,
        timeout=120,
    )
    verdict: dict[str, Any] = {
        "reader": "external_python_import_step",
        "reader_kind": "external_reader",
        "is_external": True,
        "python": python_exe,
        "ok": False,
        "detail": "",
    }
    if proc.returncode != 0:
        verdict["detail"] = (proc.stderr or proc.stdout or f"exit={proc.returncode}").strip()[-400:]
        return verdict
    lines = [ln.strip() for ln in (proc.stdout or "").splitlines() if ln.strip()]
    if not lines:
        verdict["detail"] = "external python reader produced no output"
        return verdict
    try:
        payload = json.loads(lines[-1])
    except json.JSONDecodeError as exc:
        verdict["detail"] = f"external python reader emitted invalid JSON: {exc}"
        return verdict
    verdict.update(
        {
            "ok": bool(payload.get("ok")),
            "solids": payload.get("solids"),
            "faces": payload.get("faces"),
            "volume": payload.get("volume"),
            "area": payload.get("area"),
            "detail": str(payload.get("reason") or ""),
        }
    )
    _check_scalar_parity(verdict, expected_volume=expected_volume, expected_area=expected_area)
    return verdict


def _run_steputils_reader(step_path: Path) -> dict[str, Any]:
    try:
        steputils_p21 = importlib.import_module("steputils.p21")
        step_file = steputils_p21.readfile(str(step_path))
        data_len = sum(len(sec.instances) for sec in getattr(step_file, "data", ()))
        ok = data_len > 0
        return {
            "reader": "steputils",
            "reader_kind": "external_reader",
            "is_external": True,
            "ok": ok,
            "entities": data_len,
            "detail": "" if ok else "steputils parsed 0 entities",
        }
    except Exception as exc:  # noqa: BLE001
        return {
            "reader": "steputils",
            "reader_kind": "external_reader",
            "is_external": True,
            "ok": False,
            "detail": f"steputils failed: {exc}",
        }


def _run_cascadio_reader(
    step_path: Path,
    *,
    expected_volume: float | None,
) -> dict[str, Any]:
    try:
        cascadio = importlib.import_module("cascadio")
        with tempfile.TemporaryDirectory(prefix="step_audit_cascadio_") as td:
            glb_path = Path(td) / "out.glb"
            if callable(getattr(cascadio, "load", None)):
                glb_bytes = cascadio.load(str(step_path))
                glb_path.write_bytes(glb_bytes)
            elif callable(getattr(cascadio, "step_to_glb", None)):
                cascadio.step_to_glb(str(step_path), str(glb_path))
            else:
                return {
                    "reader": "cascadio",
                    "reader_kind": "external_reader",
                    "is_external": True,
                    "ok": False,
                    "detail": "cascadio exposes neither load nor step_to_glb",
                }
            tris, glb_closed = runner._read_glb_mesh(glb_path)
            stl_info = runner._write_binary_stl(Path(td) / "out.stl", tris, glb_closed=glb_closed)
            ok = bool(tris) and bool(stl_info["mesh_closed"])
            verdict: dict[str, Any] = {
                "reader": "cascadio",
                "reader_kind": "external_reader",
                "is_external": True,
                "ok": ok,
                "triangles": len(tris),
                "mesh_closed": stl_info["mesh_closed"],
                "mesh_volume": stl_info["mesh_volume"],
                "detail": "" if ok else "cascadio produced empty or open mesh",
            }
            _check_scalar_parity(verdict, expected_volume=expected_volume, expected_area=None)
            return verdict
    except Exception as exc:  # noqa: BLE001
        return {
            "reader": "cascadio",
            "reader_kind": "external_reader",
            "is_external": True,
            "ok": False,
            "detail": f"cascadio failed: {exc}",
        }


def _run_f3d_reader(f3d_exe: str, step_path: Path) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(prefix="step_audit_f3d_") as td:
        out_png = Path(td) / "f3d.png"
        proc = subprocess.run(
            [
                f3d_exe,
                str(step_path),
                "--no-config",
                "--force-reader=STEP",
                "--output",
                str(out_png),
                "--resolution",
                "128,128",
            ],
            capture_output=True,
            text=True,
            check=False,
            timeout=60,
        )
        ok = proc.returncode == 0 and out_png.is_file() and out_png.stat().st_size > 0
        return {
            "reader": "f3d",
            "reader_kind": "external_reader",
            "is_external": True,
            "ok": ok,
            "detail": "" if ok else (proc.stderr or proc.stdout or f"exit={proc.returncode}").strip()[-300:],
        }


def run_external_readers(
    step_path: Path,
    *,
    expected_volume: float | None = None,
    expected_area: float | None = None,
    external_cmd: str | None = None,
    external_python: str | None = None,
    extra_readers: Sequence[Callable[[Path], dict[str, Any]]] = (),
) -> list[dict[str, Any]]:
    """Invoke all configured/installed external third-party STEP readers."""
    verdicts: list[dict[str, Any]] = []
    cmd = external_cmd or os.environ.get("LOOK_EXTERNAL_STEP_READER", "").strip()
    if cmd:
        verdicts.append(
            _run_external_cmd_reader(
                cmd,
                step_path,
                expected_volume=expected_volume,
                expected_area=expected_area,
            )
        )
    ext_py = external_python or os.environ.get("STEP_AUDIT_EXTERNAL_PYTHON", "").strip()
    if ext_py:
        verdicts.append(
            _run_external_python_reader(
                ext_py,
                step_path,
                expected_volume=expected_volume,
                expected_area=expected_area,
            )
        )
    if importlib.util.find_spec("steputils") is not None:
        verdicts.append(_run_steputils_reader(step_path))
    if importlib.util.find_spec("cascadio") is not None:
        verdicts.append(_run_cascadio_reader(step_path, expected_volume=expected_volume))
    f3d_bin = shutil.which("f3d") or shutil.which("f3d-console")
    if f3d_bin is not None:
        verdicts.append(_run_f3d_reader(f3d_bin, step_path))
    for custom_fn in extra_readers:
        raw = dict(custom_fn(step_path))
        raw.setdefault("reader_kind", "external_reader")
        raw["is_external"] = True
        _check_scalar_parity(raw, expected_volume=expected_volume, expected_area=expected_area)
        verdicts.append(raw)
    return verdicts


def classify_gate4_outcome(
    *,
    part21_audit: Mapping[str, Any],
    internal_verdicts: Sequence[Mapping[str, Any]],
    external_verdicts: Sequence[Mapping[str, Any]],
    allow_no_external: bool = False,
) -> dict[str, Any]:
    """Compute explicit Gate 4 verdict separating internal round-trip from external readers."""
    part21_ok = bool(part21_audit.get("ok"))
    internal_ok: bool | None = (
        all(bool(v.get("ok")) for v in internal_verdicts) if internal_verdicts else None
    )
    external_ok: bool | None = (
        all(bool(v.get("ok")) for v in external_verdicts) if external_verdicts else None
    )

    discrepancy: str | None = None
    if internal_ok is True and external_ok is False:
        discrepancy = "internal_pass_external_fail"
    elif internal_ok is False and external_ok is True:
        discrepancy = "internal_fail_external_pass"

    if not part21_ok:
        gate4_status = "fail_part21"
        gate4_passed = False
    elif external_ok is False:
        gate4_status = "fail_external"
        gate4_passed = False
    elif external_ok is True:
        gate4_status = "pass_external"
        gate4_passed = True
    elif allow_no_external:
        gate4_status = "part21_only_unverified"
        gate4_passed = True
    else:
        gate4_status = "unverified_no_external_reader"
        gate4_passed = False

    return {
        "schema": SCHEMA_VERSION,
        "gate4_status": gate4_status,
        "gate4_passed": gate4_passed,
        "external_verified": external_ok is True,
        "part21_ok": part21_ok,
        "internal_self_roundtrip_ok": internal_ok,
        "external_ok": external_ok,
        "discrepancy": discrepancy,
    }


def audit_step_file(
    step_path: Path | str,
    *,
    expected_volume: float | None = None,
    expected_area: float | None = None,
    mod: Any | None = None,
    look_bin: Path | str | None = None,
    external_cmd: str | None = None,
    external_python: str | None = None,
    extra_readers: Sequence[Callable[[Path], dict[str, Any]]] = (),
    allow_no_external: bool = False,
) -> dict[str, Any]:
    """Audit a single STEP file across Part-21, internal round-trip, and external readers."""
    path = Path(step_path)
    part21_audit = audit_part21_step(path)
    internal_verdicts = run_internal_self_roundtrip(
        path,
        mod=mod,
        look_bin=look_bin,
        expected_volume=expected_volume,
        expected_area=expected_area,
    )
    external_verdicts = run_external_readers(
        path,
        expected_volume=expected_volume,
        expected_area=expected_area,
        external_cmd=external_cmd,
        external_python=external_python,
        extra_readers=extra_readers,
    )
    summary = classify_gate4_outcome(
        part21_audit=part21_audit,
        internal_verdicts=internal_verdicts,
        external_verdicts=external_verdicts,
        allow_no_external=allow_no_external,
    )
    summary.update(
        {
            "step_path": str(path),
            "expected_volume": expected_volume,
            "expected_area": expected_area,
            "independent_part21": part21_audit,
            "internal_self_roundtrip": list(internal_verdicts),
            "external_readers": list(external_verdicts),
        }
    )
    return summary


def audit_brepbench_cases(
    *,
    case_ids: Sequence[str] | None = None,
    prefix: str | None = None,
    catalog: bool = False,
    ext_path: Path | str | None = None,
    schema: str = "ap214",
    look_bin: Path | str | None = None,
    external_cmd: str | None = None,
    external_python: str | None = None,
    extra_readers: Sequence[Callable[[Path], dict[str, Any]]] = (),
    allow_no_external: bool = False,
    door_ctx: tuple[Any, Any, Any] | None = None,
) -> dict[str, Any]:
    """Export BRepBench cases to STEP and audit them through Gate 4."""
    mod, door, bd = door_ctx if door_ctx is not None else runner._install_door(ext_path)
    selected: list[BRepBenchCase]
    if case_ids:
        selected = [get_case(cid, prefer_legacy=not catalog) for cid in case_ids]
    elif catalog:
        cids = sorted(CATALOG_612)
        if prefix:
            cids = [c for c in cids if c.startswith(prefix)]
        selected = [get_catalog_case(cid) for cid in cids]
    elif prefix:
        selected = cases_for_prefix(prefix)
        if not selected:
            selected = [get_catalog_case(cid) for cid in sorted(CATALOG_612) if cid.startswith(prefix)]
    else:
        selected = list(cases_for_prefix(""))

    rows: list[dict[str, Any]] = []
    with tempfile.TemporaryDirectory(prefix="brepbench_step_audit_") as td:
        td_path = Path(td)
        for idx, case in enumerate(selected):
            params = resolve_params(case)
            step_path = td_path / f"{idx:04d}_{case.case_id.replace('/', '_')}.step"
            try:
                solid = case.builder(bd, params)
                tree_json = json.dumps(door._kernel_node(solid._node()))
                facts = json.loads(mod.bd_realize_facts(tree_json))
                if not facts.get("exact_available", False):
                    rows.append(
                        {
                            "case": case.case_id,
                            "export_status": "refused",
                            "refusal_class": "RefusalFacetedFallback",
                            "gate4_status": "skipped_export_refused",
                            "gate4_passed": False,
                            "external_verified": False,
                        }
                    )
                    continue
                exp_vol = float(facts["volume"])
                exp_area = float(facts["area"])
                step_rep = json.loads(mod.bd_realize_step(tree_json, str(step_path), schema=schema))
                if step_rep.get("ok") is not True:
                    rows.append(
                        {
                            "case": case.case_id,
                            "export_status": "refused",
                            "refusal_class": "RefusalStepInvalid",
                            "reason": step_rep.get("reason", ""),
                            "gate4_status": "fail_export",
                            "gate4_passed": False,
                            "external_verified": False,
                        }
                    )
                    continue
                row = audit_step_file(
                    step_path,
                    expected_volume=exp_vol,
                    expected_area=exp_area,
                    mod=mod,
                    look_bin=look_bin,
                    external_cmd=external_cmd,
                    external_python=external_python,
                    extra_readers=extra_readers,
                    allow_no_external=allow_no_external,
                )
                row["case"] = case.case_id
                row["export_status"] = "ok"
                row["export_report"] = step_rep
                rows.append(row)
            except Exception as exc:  # noqa: BLE001
                status, cls_name = runner._classify_exception(mod, exc)
                rows.append(
                    {
                        "case": case.case_id,
                        "export_status": status,
                        "refusal_class": cls_name,
                        "reason": str(exc),
                        "gate4_status": f"skipped_export_{status}",
                        "gate4_passed": True if status == "refused" else False,
                        "external_verified": False,
                    }
                )

    exported = [r for r in rows if r.get("export_status") == "ok"]
    summary = {
        "schema": SCHEMA_VERSION,
        "total": len(rows),
        "exported": len(exported),
        "gate4_passed_count": sum(1 for r in exported if r.get("gate4_passed")),
        "external_verified_count": sum(1 for r in exported if r.get("external_verified")),
        "internal_self_roundtrip_passed_count": sum(
            1 for r in exported if r.get("internal_self_roundtrip_ok") is True
        ),
        "discrepancies": [
            {"case": r["case"], "discrepancy": r["discrepancy"]}
            for r in exported
            if r.get("discrepancy") is not None
        ],
        "gate4_passed": all(r.get("gate4_passed") for r in exported) and len(exported) > 0,
        "results": rows,
    }
    return summary


def build_arg_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        description="Spec 2 v3 §6 Gate 4 independent external STEP export verification"
    )
    sub = ap.add_subparsers(dest="cmd", required=True)

    def _add_reader_flags(p: argparse.ArgumentParser) -> None:
        p.add_argument("--external-cmd", default=None, help="External STEP reader CLI (use {step} or append path)")
        p.add_argument("--external-python", default=None, help="External Python executable exposing build123d.import_step")
        p.add_argument("--look-bin", type=Path, default=None, help="Optional look binary for internal self-round-trip comparison")
        p.add_argument(
            "--allow-no-external",
            action="store_true",
            help="Allow Part-21 structural audit to pass when no external reader is installed (still marks external_verified=False)",
        )
        p.add_argument("--out", type=Path, default=None, help="Optional output JSON report path")

    p_file = sub.add_parser("file", help="Audit an existing STEP file")
    p_file.add_argument("step_path", type=Path)
    p_file.add_argument("--expected-volume", type=float, default=None)
    p_file.add_argument("--expected-area", type=float, default=None)
    p_file.add_argument("--ext", type=Path, default=None, help="Optional truck123d .so for internal bd_inspect_step comparison")
    _add_reader_flags(p_file)

    p_cases = sub.add_parser("cases", help="Export and audit BRepBench cases")
    p_cases.add_argument("--ext", type=Path, default=None)
    p_cases.add_argument("--case", action="append", dest="cases", default=None)
    p_cases.add_argument("--prefix", default=None)
    p_cases.add_argument("--catalog", action="store_true")
    p_cases.add_argument("--schema", choices=("ap214", "ap242"), default="ap214")
    _add_reader_flags(p_cases)
    return ap


def main(argv: Sequence[str] | None = None) -> int:
    ap = build_arg_parser()
    args = ap.parse_args(argv)
    if args.cmd == "file":
        mod = runner._load_truck123d(args.ext) if args.ext is not None else None
        out = audit_step_file(
            args.step_path,
            expected_volume=args.expected_volume,
            expected_area=args.expected_area,
            mod=mod,
            look_bin=args.look_bin,
            external_cmd=args.external_cmd,
            external_python=args.external_python,
            allow_no_external=args.allow_no_external,
        )
    else:
        out = audit_brepbench_cases(
            case_ids=args.cases,
            prefix=args.prefix,
            catalog=args.catalog,
            ext_path=args.ext,
            schema=args.schema,
            look_bin=args.look_bin,
            external_cmd=args.external_cmd,
            external_python=args.external_python,
            allow_no_external=args.allow_no_external,
        )
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(out, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps(out, sort_keys=True, separators=(",", ":")))
    return 0 if out.get("gate4_passed") else 1


if __name__ == "__main__":
    raise SystemExit(main())
