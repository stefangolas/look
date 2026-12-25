"""BRepBench case specifications partitioned by kernel capability stratum.

Every case builder accepts a build123d-compatible namespace ``bd`` (either
``corpus/ttc/door.py`` under ``ENGINE="truck"`` or real ``build123d`` in the
isolated Session-3 verifier) and a ``params`` mapping populated from
``BREP_BENCH_PARAMS`` so parameterized cases never rely on hardcoded public
numbers.

Clean-room invariant: this module never imports ``build123d`` or any external
CAD kernel internals.
"""

from __future__ import annotations

import ast
from dataclasses import dataclass, field
import json
import math
import operator
import os
from pathlib import Path
import random
from typing import Any, Callable, Mapping

CAPABILITY_IMPLEMENTED_STRATA: tuple[str, ...] = (
    "brepbench_primitives",
    "brepbench_boolean",
    "brepbench_features",
    "brepbench_parameterized",
    "brepbench_degenerate_exact",
    "two_distance_chamfer",
    "solid_grow_shrink_offset",
    "thicken_curved_face",
)

CAPABILITY_POLYHEDRAL_TOPOLOGY_STRATA: tuple[str, ...] = (
    "brepbench_primitives_polyhedral",
    "brepbench_boolean_polyhedral",
)

CAPABILITY_DEGENERATE_REFUSAL_STRATA: tuple[str, ...] = (
    "brepbench_degenerate_r6_refusal",
)

CAPABILITY_ANALYTIC_SURPASS_STRATA: tuple[str, ...] = (
    "brepbench_analytic_surpass",
    "face_delete",
    "taper_past_closure",
)

CAPABILITY_WAIVED_STRATA: tuple[str, ...] = ()

ALL_BREPBENCH_STRATA: tuple[str, ...] = (
    *CAPABILITY_IMPLEMENTED_STRATA,
    *CAPABILITY_POLYHEDRAL_TOPOLOGY_STRATA,
    *CAPABILITY_DEGENERATE_REFUSAL_STRATA,
    *CAPABILITY_ANALYTIC_SURPASS_STRATA,
    *CAPABILITY_WAIVED_STRATA,
)


@dataclass(frozen=True)
class ParamSpec:
    default: float
    min_val: float
    max_val: float
    min_expr: str | float | int | None = None
    max_expr: str | float | int | None = None
    closed: str = ""


@dataclass(frozen=True)
class BRepBenchCase:
    case_id: str
    stratum: str
    builder: Callable[[Any, Mapping[str, float]], Any]
    description: str
    param_specs: Mapping[str, ParamSpec] = field(default_factory=dict)
    param_order: tuple[str, ...] = ()
    expected_outcome: str = "ok"  # "ok" | "refused_r6" | "refused_by_design"
    topology_exact: bool = False
    is_solid_grow_shrink: bool = False


_ALLOWED_BINOPS: Mapping[type[ast.operator], Callable[[float, float], float]] = {
    ast.Add: operator.add,
    ast.Sub: operator.sub,
    ast.Mult: operator.mul,
    ast.Div: operator.truediv,
    ast.Pow: operator.pow,
}

_ALLOWED_UNARYOPS: Mapping[type[ast.unaryop], Callable[[float], float]] = {
    ast.UAdd: operator.pos,
    ast.USub: operator.neg,
}

_ALLOWED_FUNCS: Mapping[str, Callable[..., float]] = {
    "min": min,
    "max": max,
    "abs": abs,
    "sqrt": math.sqrt,
    "degrees": math.degrees,
    "radians": math.radians,
    "sin": math.sin,
    "cos": math.cos,
    "tan": math.tan,
    "asin": math.asin,
    "acos": math.acos,
    "atan2": math.atan2,
    "sind": lambda deg: math.sin(math.radians(deg)),
    "cosd": lambda deg: math.cos(math.radians(deg)),
    "tand": lambda deg: math.tan(math.radians(deg)),
}

_ALLOWED_CONSTANTS: Mapping[str, float] = {
    "pi": math.pi,
    "tau": math.tau,
    "e": math.e,
}


def _eval_ast_node(node: ast.AST, env: Mapping[str, float]) -> float:
    if isinstance(node, ast.Expression):
        return _eval_ast_node(node.body, env)
    if isinstance(node, ast.Constant) and isinstance(node.value, (int, float)) and not isinstance(node.value, bool):
        return float(node.value)
    if isinstance(node, ast.Name):
        if node.id in env:
            return float(env[node.id])
        if node.id in _ALLOWED_CONSTANTS:
            return _ALLOWED_CONSTANTS[node.id]
        raise ValueError(f"Unknown parameter/constant in param_spec expr: {node.id!r}")
    if isinstance(node, ast.UnaryOp):
        op_fn = _ALLOWED_UNARYOPS.get(type(node.op))
        if op_fn is None:
            raise ValueError(f"Unsupported unary op in param_spec expr: {type(node.op).__name__}")
        return float(op_fn(_eval_ast_node(node.operand, env)))
    if isinstance(node, ast.BinOp):
        op_fn = _ALLOWED_BINOPS.get(type(node.op))
        if op_fn is None:
            raise ValueError(f"Unsupported binary op in param_spec expr: {type(node.op).__name__}")
        return float(op_fn(_eval_ast_node(node.left, env), _eval_ast_node(node.right, env)))
    if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and not node.keywords:
        fn = _ALLOWED_FUNCS.get(node.func.id)
        if fn is None:
            raise ValueError(f"Unsupported function in param_spec expr: {node.func.id!r}")
        args = [_eval_ast_node(arg, env) for arg in node.args]
        return float(fn(*args))
    raise ValueError(f"Unsupported AST node in param_spec expr: {type(node).__name__}")


def eval_param_expr(expr: str | float | int, env: Mapping[str, float]) -> float:
    """Safely evaluate a numeric/AST ``param_specs`` bound expression."""
    if isinstance(expr, (int, float)) and not isinstance(expr, bool):
        return float(expr)
    tree = ast.parse(str(expr), mode="eval")
    val = _eval_ast_node(tree, env)
    if not math.isfinite(val):
        raise ValueError(f"Non-finite param_spec bound {expr!r} -> {val!r}")
    return val


def _seed_draw_bounds(spec: ParamSpec, env: Mapping[str, float]) -> tuple[float, float]:
    lo = eval_param_expr(spec.min_expr, env) if spec.min_expr is not None else float(spec.min_val)
    hi = eval_param_expr(spec.max_expr, env) if spec.max_expr is not None else float(spec.max_val)
    if hi < lo:
        raise ValueError(f"Inverted dependent param bounds: [{lo}, {hi}]")
    span = hi - lo
    if span > 0.0:
        margin = 1.0e-4 * span
        closed = spec.closed.lower()
        if closed not in ("low", "both") and "low" not in closed:
            lo += margin
        if closed not in ("high", "both") and "high" not in closed:
            hi -= margin
        if hi < lo:
            mid = 0.5 * (lo + hi)
            return mid, mid
    return lo, hi


def resolve_params(
    case: BRepBenchCase,
    *,
    overrides: Mapping[str, Any] | None = None,
    env: Mapping[str, str] | None = None,
) -> dict[str, float]:
    """Resolve case parameters from defaults, ``BREP_BENCH_PARAMS``, ``BREP_BENCH_SEED``, and overrides.

    Supports both flat ``{"length": 30.0, ...}`` and case-keyed
    ``{"offset/blind-bored-block-grown": {"offset_amount": 2.0}}`` payloads
    in ``BREP_BENCH_PARAMS``. Never hardcodes public probe values as fixed
    branch conditions.
    """
    resolved: dict[str, float] = {k: float(spec.default) for k, spec in case.param_specs.items()}

    source_env = os.environ if env is None else env
    seed_raw = source_env.get("BREP_BENCH_SEED")
    if seed_raw is not None and seed_raw.strip() and case.param_specs:
        rng = random.Random(f"{case.case_id}:{seed_raw.strip()}")
        if case.param_order:
            draw_order = [k for k in case.param_order if k in case.param_specs]
            for k in sorted(case.param_specs):
                if k not in draw_order:
                    draw_order.append(k)
        else:
            draw_order = sorted(case.param_specs)
        for name in draw_order:
            spec = case.param_specs[name]
            lo, hi = _seed_draw_bounds(spec, resolved)
            resolved[name] = rng.uniform(lo, hi)

    raw_env = source_env.get("BREP_BENCH_PARAMS")
    if raw_env is not None and raw_env.strip():
        parsed = json.loads(raw_env)
        if not isinstance(parsed, Mapping):
            raise ValueError(f"BREP_BENCH_PARAMS must be a JSON object, got {type(parsed).__name__}")
        case_block = parsed.get(case.case_id)
        if isinstance(case_block, Mapping):
            for k, v in case_block.items():
                if k in resolved or not case.param_specs:
                    resolved[str(k)] = float(v)
        for k, v in parsed.items():
            if not isinstance(v, Mapping) and (k in resolved or not case.param_specs):
                resolved[str(k)] = float(v)

    if overrides:
        for k, v in overrides.items():
            resolved[str(k)] = float(v)
    return resolved


# ---------------------------------------------------------------------------
# Implemented Primitives
# ---------------------------------------------------------------------------


def _build_box_centered(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Box(10.0, 20.0, 30.0)


def _build_unit_cube_min(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Box(1.0, 1.0, 1.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))


def _build_cylinder_z(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Cylinder(5.0, 12.0)


def _build_cone_frustum(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Cone(6.0, 2.0, 10.0)


def _build_sphere(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Sphere(5.0)


def _build_torus(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Torus(10.0, 3.0)


# ---------------------------------------------------------------------------
# Implemented Booleans
# ---------------------------------------------------------------------------


def _build_box_union_overlap(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(10.0, 10.0, 10.0)
    b = bd.Box(6.0, 6.0, 6.0).moved(bd.Location((5.0, 5.0, 5.0)))
    return a + b


def _build_box_cut_through_hole(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Box(10.0, 10.0, 10.0) - bd.Box(4.0, 4.0, 14.0)


def _build_box_corner_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Box(10.0, 10.0, 10.0) - bd.Box(6.0, 6.0, 6.0).moved(bd.Location((5.0, 5.0, 5.0)))


def _build_disjoint_boxes_union(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Box(4.0, 4.0, 4.0).moved(bd.Location((-10.0, 0.0, 0.0)))
    b = bd.Box(4.0, 4.0, 4.0).moved(bd.Location((10.0, 0.0, 0.0)))
    return a + b


def _build_hollow_cylinder_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Cylinder(6.0, 10.0) - bd.Cylinder(3.0, 14.0)


def _build_box_cylinder_intersect(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Box(10.0, 10.0, 10.0) & bd.Cylinder(4.0, 14.0)


def _build_multi_tool_intersect(bd: Any, _p: Mapping[str, float]) -> Any:
    base = bd.Box(10.0, 10.0, 10.0)
    t1 = bd.Box(8.0, 8.0, 8.0).moved(bd.Location((2.0, 0.0, 0.0)))
    t2 = bd.Cylinder(4.0, 14.0)
    return base.intersect(t1, t2)


# ---------------------------------------------------------------------------
# Implemented Features (Fillet, Chamfer, Shell, Loft)
# ---------------------------------------------------------------------------


def _build_fillet_box_vertical(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.fillet(box.edges().filter_by(bd.Axis.Z), 2.0)


def _build_fillet_box_all(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.fillet(box.edges(), 1.5)


def _build_chamfer_box_vertical(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.chamfer(box.edges().filter_by(bd.Axis.Z), 2.0)


def _build_chamfer_cylinder_rim(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(10.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    top = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    return bd.chamfer(top, 1.5)


def _build_shell_box_top_open(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top = box.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(box, -1.5, openings=top)


def _build_loft_circle_frustum(bd: Any, _p: Mapping[str, float]) -> Any:
    faces = [
        bd.Plane.XY.offset(0.0) * bd.Circle(10.0),
        bd.Plane.XY.offset(20.0) * bd.Circle(6.0),
    ]
    return bd.loft(faces, ruled=True)


# ---------------------------------------------------------------------------
# Implemented Parameterized Probes (BREP_BENCH_PARAMS)
# ---------------------------------------------------------------------------


def _build_bored_block_param(bd: Any, p: Mapping[str, float]) -> Any:
    length = float(p["length"])
    width = float(p["width"])
    height = float(p["height"])
    bore_r = float(p["bore_radius"])
    bore_depth = float(p["bore_depth"])
    block = bd.Box(length, width, height, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    bore = bd.Cylinder(
        bore_r,
        bore_depth + 2.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.5 * length, 0.5 * width, height - bore_depth)))
    return block - bore


def _build_fillet_box_edge_param(bd: Any, p: Mapping[str, float]) -> Any:
    length = float(p["length"])
    width = float(p["width"])
    height = float(p["height"])
    radius = float(p["radius"])
    box = bd.Box(length, width, height, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.fillet(box.edges().filter_by(bd.Axis.Z), radius)


def _build_shell_box_open_param(bd: Any, p: Mapping[str, float]) -> Any:
    length = float(p["length"])
    width = float(p["width"])
    height = float(p["height"])
    thickness = float(p["thickness"])
    box = bd.Box(length, width, height, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top = box.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(box, -thickness, openings=top)


# ---------------------------------------------------------------------------
# Hard-45 Degenerate-Limit & R6 Cases
# ---------------------------------------------------------------------------


def _build_degen_tangent_plane_cut(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(1.0, 4.0).moved(bd.Location((3.0, 3.0, 2.0)))
    shift = 3.0 + 11.0 * math.sqrt(0.5)
    box = bd.Box(20.0, 20.0, 20.0).rotate(bd.Axis.Z, 45.0).moved(bd.Location((shift, shift, 2.0)))
    return cyl - box


def _build_degen_fillet_near_limit(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.fillet(box.edges().filter_by(bd.Axis.Z), 8.0 - 1.0e-3)


def _build_degen_chamfer_near_limit(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.chamfer(box.edges().filter_by(bd.Axis.Z), 8.0 - 1.0e-3)


def _build_degen_loft_to_cylinder(bd: Any, _p: Mapping[str, float]) -> Any:
    faces = [
        bd.Plane.XY.offset(0.0) * bd.Circle(10.0),
        bd.Plane.XY.offset(20.0) * bd.Circle(10.0 * (1.0 + 1.0e-6)),
    ]
    return bd.loft(faces, ruled=True)


def _build_degen_fillet_half_width_exact(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.fillet(box.edges().filter_by(bd.Axis.Z), 8.0)


def _build_degen_fillet_over_limit_r6(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.fillet(box.edges().filter_by(bd.Axis.Z), 8.5)


def _build_degen_shell_zero_wall_r6(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    top = box.faces().sort_by(bd.Axis.Z)[-1:]
    return bd.offset(box, -8.0, openings=top)


def _build_degen_empty_self_cut_r6(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(10.0, 10.0, 10.0)
    return box - box


# ---------------------------------------------------------------------------
# Wave 5 Missing Operations & Parameterized Probes
# ---------------------------------------------------------------------------


def _build_face_delete_boss(bd: Any, _p: Mapping[str, float]) -> Any:
    base = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    boss = bd.Cylinder(4.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((10.0, 10.0, 10.0))
    )
    part = base + boss
    delete_fn = getattr(bd, "delete_faces", None) or getattr(part, "remove_faces", None)
    if not callable(delete_fn):
        raise NotImplementedError("face_delete is unimplemented (refused_by_design)")
    boss_faces = part.faces().filter_by_position(bd.Axis.Z, 10.0, 20.0, inclusive=(False, True))
    return delete_fn(part, boss_faces) if delete_fn is getattr(bd, "delete_faces", None) else delete_fn(boss_faces)


def _build_face_delete_open_cap_r6(bd: Any, _p: Mapping[str, float]) -> Any:
    base = bd.Box(20.0, 20.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    boss = bd.Cylinder(4.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((10.0, 10.0, 10.0))
    )
    part = base + boss
    delete_fn = getattr(bd, "delete_faces", None) or getattr(part, "remove_faces", None)
    if not callable(delete_fn):
        raise NotImplementedError("face_delete is unimplemented (refused_by_design)")
    top_boss_face = part.faces().sort_by(bd.Axis.Z)[-1]
    return delete_fn(part, [top_boss_face]) if delete_fn is getattr(bd, "delete_faces", None) else delete_fn([top_boss_face])


def _build_blind_bored_block_grown(bd: Any, p: Mapping[str, float]) -> Any:
    """BRepBench ``offset/blind-bored-block-grown`` reading ``BREP_BENCH_PARAMS``."""
    length = float(p["length"])
    width = float(p["width"])
    height = float(p["height"])
    bore_r = float(p["bore_radius"])
    bore_depth = float(p["bore_depth"])
    offset_amount = float(p["offset_amount"])
    block = bd.Box(length, width, height, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    bore = bd.Cylinder(
        bore_r,
        bore_depth + 2.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.5 * length, 0.5 * width, height - bore_depth)))
    bored = block - bore
    return bd.offset(bored, offset_amount, kind=bd.Kind.INTERSECTION)


def _build_sector_rim_distance_angle(bd: Any, p: Mapping[str, float]) -> Any:
    """BRepBench ``chamfer/sector-rim-distance-angle`` reading ``BREP_BENCH_PARAMS``."""
    r_out = float(p["outer_radius"])
    r_in = float(p["inner_radius"])
    height = float(p["height"])
    sweep_deg = float(p["sweep_deg"])
    dist = float(p["distance"])
    angle_deg = float(p["angle_deg"])
    # Build annular sector by revolving a shifted rectangle around Z on Plane.XZ.
    width = r_out - r_in
    prof = bd.Plane.XZ * bd.Pos(r_in + 0.5 * width, 0.5 * height, 0.0) * bd.Rectangle(width, height)
    sector = bd.revolve(prof, axis=bd.Axis.Z, revolution_arc=sweep_deg)
    top_edges = (
        sector.edges()
        .filter_by(bd.GeomType.CIRCLE)
        .sort_by(bd.Axis.Z)[-2:]
        .sort_by(bd.SortBy.RADIUS)[-1:]
    )
    return bd.chamfer(top_edges, dist, angle=angle_deg)


def _build_two_distance_chamfer(bd: Any, _p: Mapping[str, float]) -> Any:
    box = bd.Box(20.0, 16.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return bd.chamfer(box.edges().filter_by(bd.Axis.Z), 2.0, length2=4.0)


def _build_taper_past_closure(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.extrude(bd.Circle(5.0), 20.0, taper=30.0)


def _build_taper_frustum(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.extrude(bd.Circle(5.0), 4.0, taper=30.0)


def _build_thicken_curved_face(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0)
    curved = [f for f in cyl.faces() if str(getattr(f, "geom_type", "")).upper() != "PLANE"]
    target = curved[0] if curved else cyl.faces()[0]
    return bd.thicken(target, 1.0)


# ---------------------------------------------------------------------------
# Registry
# ---------------------------------------------------------------------------


BREPBENCH_CASES: tuple[BRepBenchCase, ...] = (
    # Implemented primitives
    BRepBenchCase("primitives/box-centered", "brepbench_primitives", _build_box_centered, "Centered 10x20x30 box", topology_exact=True),
    BRepBenchCase("primitives/unit-cube-min", "brepbench_primitives", _build_unit_cube_min, "Min-aligned 1x1x1 cube", topology_exact=True),
    BRepBenchCase("primitives/cylinder-z", "brepbench_primitives", _build_cylinder_z, "Centered Z cylinder r=5 h=12"),
    BRepBenchCase("primitives/cone-frustum", "brepbench_primitives", _build_cone_frustum, "Cone frustum r1=6 r2=2 h=10"),
    BRepBenchCase("primitives/sphere", "brepbench_primitives", _build_sphere, "Sphere r=5"),
    BRepBenchCase("primitives/torus", "brepbench_primitives", _build_torus, "Torus R=10 r=3"),
    # Implemented booleans
    BRepBenchCase("boolean/box-union-overlap", "brepbench_boolean", _build_box_union_overlap, "Overlapping two-box union"),
    BRepBenchCase("boolean/box-cut-through-hole", "brepbench_boolean", _build_box_cut_through_hole, "Box with rectangular through hole"),
    BRepBenchCase("boolean/box-corner-cut", "brepbench_boolean", _build_box_corner_cut, "Box with corner notch cut"),
    BRepBenchCase("boolean/disjoint-boxes-union", "brepbench_boolean", _build_disjoint_boxes_union, "Two disjoint boxes union", topology_exact=True),
    BRepBenchCase("boolean/hollow-cylinder-cut", "brepbench_boolean", _build_hollow_cylinder_cut, "Hollow cylindrical tube cut"),
    BRepBenchCase("boolean/box-cylinder-intersect", "brepbench_boolean", _build_box_cylinder_intersect, "Box intersected with Z cylinder"),
    BRepBenchCase("boolean/multi-tool-intersect", "brepbench_boolean", _build_multi_tool_intersect, "Multi-tool grouped intersect"),
    # Implemented features
    BRepBenchCase("fillet/box-vertical-edges", "brepbench_features", _build_fillet_box_vertical, "Fillet 4 vertical edges of box"),
    BRepBenchCase("fillet/box-all-edges", "brepbench_features", _build_fillet_box_all, "Fillet all 12 edges of box"),
    BRepBenchCase("chamfer/box-vertical-edges", "brepbench_features", _build_chamfer_box_vertical, "Chamfer 4 vertical edges of box"),
    BRepBenchCase("chamfer/cylinder-top-rim", "brepbench_features", _build_chamfer_cylinder_rim, "Chamfer top rim of cylinder"),
    BRepBenchCase("shell/box-top-open", "brepbench_features", _build_shell_box_top_open, "Inward shell of box with open top"),
    BRepBenchCase("loft/circle-frustum-ruled", "brepbench_features", _build_loft_circle_frustum, "Ruled loft between two circles"),
    BRepBenchCase("draft/taper-frustum", "brepbench_features", _build_taper_frustum, "Pre-closure tapered circle frustum h=4 taper=30deg"),
    # Implemented parameterized probes
    BRepBenchCase(
        "boolean/bored-block-param",
        "brepbench_parameterized",
        _build_bored_block_param,
        "Parameterized blind-bored block driven by BREP_BENCH_PARAMS",
        param_specs={
            "length": ParamSpec(24.0, 12.0, 80.0),
            "width": ParamSpec(18.0, 12.0, 80.0),
            "height": ParamSpec(12.0, 8.0, 50.0),
            "bore_radius": ParamSpec(4.0, 1.0, 4.5),
            "bore_depth": ParamSpec(6.0, 1.5, 6.5),
        },
    ),
    BRepBenchCase(
        "fillet/box-edge-param",
        "brepbench_parameterized",
        _build_fillet_box_edge_param,
        "Parameterized vertical-edge box fillet driven by BREP_BENCH_PARAMS",
        param_specs={
            "length": ParamSpec(20.0, 10.0, 80.0),
            "width": ParamSpec(16.0, 10.0, 80.0),
            "height": ParamSpec(10.0, 4.0, 50.0),
            "radius": ParamSpec(2.0, 0.25, 3.5),
        },
    ),
    BRepBenchCase(
        "shell/box-open-param",
        "brepbench_parameterized",
        _build_shell_box_open_param,
        "Parameterized top-open shell driven by BREP_BENCH_PARAMS",
        param_specs={
            "length": ParamSpec(20.0, 10.0, 80.0),
            "width": ParamSpec(16.0, 10.0, 80.0),
            "height": ParamSpec(10.0, 6.0, 50.0),
            "thickness": ParamSpec(1.5, 0.25, 2.0),
        },
    ),
    # Hard-45 degenerate-limit exact cases
    BRepBenchCase("degenerate/tangent-plane-cut", "brepbench_degenerate_exact", _build_degen_tangent_plane_cut, "Cylinder cut by tangent rotated box plane"),
    BRepBenchCase("degenerate/fillet-near-limit", "brepbench_degenerate_exact", _build_degen_fillet_near_limit, "Fillet radius at W/2 - 1e-3"),
    BRepBenchCase("degenerate/chamfer-near-limit", "brepbench_degenerate_exact", _build_degen_chamfer_near_limit, "Chamfer distance at W/2 - 1e-3"),
    BRepBenchCase("degenerate/loft-to-cylinder-limit", "brepbench_degenerate_exact", _build_degen_loft_to_cylinder, "Ruled circle loft at delta=1e-6 cylinder limit"),
    BRepBenchCase("degenerate/fillet-half-width-exact", "brepbench_analytic_surpass", _build_degen_fillet_half_width_exact, "Fillet radius equal to W/2 collapsing side to exact stadium (OCP refuses, look constructs exact)", expected_outcome="analytic_only"),
    # Hard-45 degenerate-limit R6 typed refusal cases
    BRepBenchCase("degenerate/fillet-over-limit-r6", "brepbench_degenerate_r6_refusal", _build_degen_fillet_over_limit_r6, "Fillet radius exceeding W/2 consuming face", expected_outcome="refused_r6"),
    BRepBenchCase("degenerate/shell-zero-wall-r6", "brepbench_degenerate_r6_refusal", _build_degen_shell_zero_wall_r6, "Shell thickness equal to W/2 emptying solid", expected_outcome="refused_r6"),
    BRepBenchCase("degenerate/empty-self-cut-r6", "brepbench_degenerate_r6_refusal", _build_degen_empty_self_cut_r6, "Regularized self-difference A - A empty refusal", expected_outcome="refused_r6"),
    BRepBenchCase("edit/face-delete-open-cap-r6", "brepbench_degenerate_r6_refusal", _build_face_delete_open_cap_r6, "Delete only top cap of cylindrical boss leaving unbounded wall (RefusalNotBuilt)", expected_outcome="refused_r6"),
    # Wave 5 operations (#7126-#7129) + Wave 4 asymmetric chamfer
    BRepBenchCase("edit/face-delete-boss", "face_delete", _build_face_delete_boss, "Delete all boss faces (cap + wall) healing box top to V=4000 A=1600", expected_outcome="analytic_only"),
    BRepBenchCase(
        "offset/blind-bored-block-grown",
        "solid_grow_shrink_offset",
        _build_blind_bored_block_grown,
        "Outward intersection solid offset of blind-bored block (BREP_BENCH_PARAMS)",
        param_specs={
            "length": ParamSpec(24.0, 12.0, 80.0),
            "width": ParamSpec(18.0, 12.0, 80.0),
            "height": ParamSpec(12.0, 8.0, 50.0),
            "bore_radius": ParamSpec(4.0, 1.0, 4.5),
            "bore_depth": ParamSpec(6.0, 1.5, 6.5),
            "offset_amount": ParamSpec(1.5, 0.25, 4.0),
        },
        expected_outcome="ok",
    ),
    BRepBenchCase(
        "chamfer/sector-rim-distance-angle",
        "two_distance_chamfer",
        _build_sector_rim_distance_angle,
        "Distance-angle chamfer on annular sector rim (BREP_BENCH_PARAMS)",
        param_specs={
            "outer_radius": ParamSpec(12.0, 8.0, 50.0),
            "inner_radius": ParamSpec(6.0, 2.0, 7.0),
            "height": ParamSpec(8.0, 4.0, 30.0),
            "sweep_deg": ParamSpec(90.0, 20.0, 270.0),
            "distance": ParamSpec(1.5, 0.2, 3.0),
            "angle_deg": ParamSpec(30.0, 10.0, 75.0),
        },
        expected_outcome="ok",
    ),
    BRepBenchCase("chamfer/box-two-distance", "two_distance_chamfer", _build_two_distance_chamfer, "Two-distance asymmetric chamfer on box", expected_outcome="ok"),
    BRepBenchCase("draft/taper-past-closure", "taper_past_closure", _build_taper_past_closure, "Tapered extrude past apex closure (TruncateAtClosure)", expected_outcome="analytic_only"),
    BRepBenchCase("offset/thicken-curved-face", "thicken_curved_face", _build_thicken_curved_face, "Thicken cylindrical curved face", expected_outcome="ok"),
)

CASES_BY_ID: dict[str, BRepBenchCase] = {c.case_id: c for c in BREPBENCH_CASES}


def cases_for_stratum(stratum: str) -> list[BRepBenchCase]:
    return [c for c in BREPBENCH_CASES if c.stratum == stratum]


def cases_for_prefix(prefix: str) -> list[BRepBenchCase]:
    return [c for c in BREPBENCH_CASES if c.case_id.startswith(prefix)]


# ---------------------------------------------------------------------------
# 612-Case Catalog & Lazy Category Shard Dispatch
# ---------------------------------------------------------------------------

CATALOG_612_PATH: Path = Path(__file__).resolve().with_name("catalog_612.json")


def load_catalog_612(path: Path | None = None) -> dict[str, Any]:
    """Load the clean-room 612-case metadata catalog via ``categories``."""
    from tools.brepbench.categories import load_catalog

    return load_catalog(path or CATALOG_612_PATH)


def _init_catalog_612() -> tuple[dict[str, Any], dict[str, dict[str, Any]], tuple[str, ...]]:
    if not CATALOG_612_PATH.is_file():
        return {}, {}, ()
    meta = load_catalog_612(CATALOG_612_PATH)
    by_id = {row["case_id"]: row for row in meta.get("cases", ())}
    cats = tuple(meta.get("categories", ()))
    return meta, by_id, cats


CATALOG_612_META, CATALOG_612, CATALOG_612_CATEGORIES = _init_catalog_612()


def get_catalog_case(case_id: str) -> BRepBenchCase:
    """Resolve a 612-case entry lazily through ``tools.brepbench.categories.<category>``."""
    from tools.brepbench.categories import resolve_catalog_case

    return resolve_catalog_case(case_id, path=CATALOG_612_PATH)


def get_case(case_id: str, *, prefer_legacy: bool = True) -> BRepBenchCase:
    """Resolve a case from the 38-case legacy registry or lazily from ``CATALOG_612``."""
    if prefer_legacy and case_id in CASES_BY_ID:
        return CASES_BY_ID[case_id]
    if case_id in CATALOG_612:
        return get_catalog_case(case_id)
    if case_id in CASES_BY_ID:
        return CASES_BY_ID[case_id]
    raise KeyError(f"Unknown BRepBench case_id: {case_id!r}")


def iter_catalog_cases(
    *,
    category: str | None = None,
    classification: str | None = None,
) -> list[dict[str, Any]]:
    """Return ``CATALOG_612`` metadata entries filtered by category and/or classification."""
    from tools.brepbench.categories import iter_catalog_entries

    return iter_catalog_entries(category=category, classification=classification, path=CATALOG_612_PATH)
