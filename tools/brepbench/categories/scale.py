"""Clean-room BRepBench builders for the ``scale`` category (15 cases)."""

from __future__ import annotations

import math

from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _refuse_scale(taxon: str, case_id: str, detail: str) -> BuilderFn:
    def _builder(_bd: Any, _p: Mapping[str, float]) -> Any:
        raise NotImplementedError(f"{taxon} (refused_by_design): {case_id} ({detail})")

    return _builder


def _build_balls_united_a_million_from_the_origin(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Sphere(5.0).moved(bd.Location((600000.0, -800000.0, 0.0)))
    b = bd.Sphere(4.0).moved(bd.Location((600002.0, -799997.0, 6.0)))
    return a + b


def _build_balls_united_tens_of_metres_across(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Sphere(50000.0)
    b = bd.Sphere(40000.0).moved(bd.Location((20000.0, 30000.0, 60000.0)))
    return a + b


def _build_cylinders_crossed_a_million_from_the_origin(bd: Any, _p: Mapping[str, float]) -> Any:
    center = (600000.0, -800000.0, 0.0)
    c1 = bd.Plane(origin=center, z_dir=(2.0, 3.0, 6.0)).location * bd.Cylinder(3.0, 20.0)
    c2 = bd.Plane(origin=center, z_dir=(3.0, -6.0, 2.0)).location * bd.Cylinder(3.0, 20.0)
    return c1 & c2


def _build_drilled_plate_grown_by_its_hole_ten_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(200.0, 200.0, 40.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    hole = bd.Cylinder(30.0, 50.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -5.0))
    )
    return bd.offset(plate - hole, 30.0, kind=bd.Kind.ARC)


def _build_micro_cylinder_rim_rounded_unequally(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.extrude(bd.Circle(0.05), 0.1)
    rim = cyl.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.Axis.Z)[-1:]
    face_types = {f.key: f.geom_type for f in cyl.faces()}
    face_ids = getattr(rim[0], "_data", {}).get("face_ids") if rim else None
    if face_ids and len(face_ids) == 2 and face_types.get(face_ids[0]) == "CYLINDER":
        r_a, r_b = 0.03, 0.01
    else:
        r_a, r_b = 0.01, 0.03
    return bd.fillet(rim, (r_a, r_b), elliptic=True)


def _build_micron_balls_united(bd: Any, _p: Mapping[str, float]) -> Any:
    a = bd.Sphere(0.005)
    b = bd.Sphere(0.004).moved(bd.Location((0.002, 0.003, 0.006)))
    return a + b


def _build_micron_cylinders_crossed(bd: Any, _p: Mapping[str, float]) -> Any:
    c1 = bd.Cylinder(0.003, 0.02, rotation=(0.0, 90.0, 0.0))
    c2 = bd.Cylinder(0.003, 0.02, rotation=(90.0, 0.0, 0.0))
    return c1 & c2


def _build_ball_screwed_round_a_tight_helix_ten_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    tool = {"kind": "sphere", "center": [15.0, 0.0, 0.0], "radius": 20.0}
    motion = {
        "kind": "helical",
        "origin": [0.0, 0.0, 0.0],
        "axis": [0.0, 0.0, 1.0],
        "lead": 30.0 / math.tau,
        "turn_rad": 2.0 * math.tau,
    }
    return bd.sweep_solid(tool, motion)


def _build_box_screwed_inside_a_rod_a_hundred_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = bd.Cylinder(500.0, 2000.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    tool = {
        "kind": "box",
        "center": [300.0, 0.0, 250.0],
        "half_extents": [50.0, 50.0, 50.0],
        "x_dir": [1.0, 0.0, 0.0],
        "y_dir": [0.0, 1.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
    }
    motion = {
        "kind": "helical",
        "origin": [0.0, 0.0, 0.0],
        "axis": [0.0, 0.0, 1.0],
        "lead": 400.0 / math.tau,
        "turn_rad": 2.0 * math.tau,
    }
    return rod - bd.sweep_solid(tool, motion)


def _build_cone_spun_about_a_line_through_it_ten_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    c30 = math.sqrt(3.0) * 0.5
    s30 = 0.5
    r_base = 70.0 * math.tan(math.radians(25.0))
    tool = {
        "kind": "cone",
        "origin": [-20.0 * c30, 0.0, -20.0 * s30],
        "axis": [c30, 0.0, s30],
        "r0": 0.0,
        "r1": r_base,
        "height": 70.0,
    }
    motion = {
        "kind": "rotation",
        "origin": [0.0, 0.0, 0.0],
        "axis": [0.0, 0.0, 1.0],
        "angle_rad": math.radians(150.0),
    }
    return bd.sweep_solid(tool, motion)


def _build_spline_bar_screwed_through_rod_ten_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    rod = bd.Cylinder(50.0, 200.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    pts7 = [
        [35.0, 0.0, 0.0],
        [45.0, 0.0, -15.0],
        [80.0, 0.0, -15.0],
        [120.0, 0.0, -10.0],
        [120.0, 0.0, 10.0],
        [80.0, 0.0, 15.0],
        [45.0, 0.0, 15.0],
    ]
    ctrl = pts7 + pts7[:3]
    knots = [float(k) for k in range(-3, 11)]
    spline_net = {
        "degree": 3,
        "control_points": ctrl,
        "weights": [1.0] * len(ctrl),
        "knots": knots,
    }
    tool = {
        "kind": "spline_prism",
        "spline": spline_net,
        "origin": [0.0, 0.0, -15.0],
        "x_dir": [0.0, -1.0, 0.0],
        "y_dir": [1.0, 0.0, 0.0],
        "z_dir": [0.0, 0.0, 1.0],
        "y_min": -80.0,
        "y_max": 80.0,
    }
    motion = {
        "kind": "helical",
        "origin": [0.0, 0.0, 0.0],
        "axis": [0.0, 0.0, 1.0],
        "lead": 60.0 / math.tau,
        "turn_rad": math.radians(1440.0),
    }
    return rod - bd.sweep_solid(tool, motion)


def _build_villarceau_half_torus_ten_thousand_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    torus = bd.Rotation(0.0, 0.0, 45.0) * bd.Torus(50000.0, 30000.0)
    plane = bd.Plane(origin=(0.0, 0.0, 0.0), x_dir=(0.0, 1.0, 0.0), z_dir=(-3.0, 0.0, 4.0))
    return bd.split(torus, bisect_by=plane, keep=bd.Keep.BOTTOM)


def _viviani_operands(bd: Any) -> tuple[Any, Any]:
    ball = bd.Rotation(90.0, 0.0, 180.0) * bd.Sphere(10000.0)
    cyl = (bd.Rotation(0.0, 0.0, 180.0) * bd.Cylinder(5000.0, 24000.0)).moved(
        bd.Location((5000.0, 0.0, 0.0))
    )
    return ball, cyl


def _build_viviani_common_a_thousand_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    ball, cyl = _viviani_operands(bd)
    return ball & cyl


def _build_viviani_cut_a_thousand_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    ball, cyl = _viviani_operands(bd)
    return ball - cyl


def _build_viviani_union_a_thousand_times_larger(bd: Any, _p: Mapping[str, float]) -> Any:
    ball, cyl = _viviani_operands(bd)
    return ball + cyl


BUILDERS: dict[str, BuilderFn] = {
    "scale/ball-screwed-round-a-tight-helix-ten-times-larger": _build_ball_screwed_round_a_tight_helix_ten_times_larger,
    "scale/balls-united-a-million-from-the-origin": _build_balls_united_a_million_from_the_origin,
    "scale/balls-united-tens-of-metres-across": _build_balls_united_tens_of_metres_across,
    "scale/box-screwed-inside-a-rod-a-hundred-times-larger": _build_box_screwed_inside_a_rod_a_hundred_times_larger,
    "scale/cone-spun-about-a-line-through-it-ten-times-larger": _build_cone_spun_about_a_line_through_it_ten_times_larger,
    "scale/cylinders-crossed-a-million-from-the-origin": _build_cylinders_crossed_a_million_from_the_origin,
    "scale/drilled-plate-grown-by-its-hole-ten-times-larger": _build_drilled_plate_grown_by_its_hole_ten_times_larger,
    "scale/micro-cylinder-rim-rounded-unequally": _build_micro_cylinder_rim_rounded_unequally,
    "scale/micron-balls-united": _build_micron_balls_united,
    "scale/micron-cylinders-crossed": _build_micron_cylinders_crossed,
    "scale/spline-bar-screwed-through-rod-ten-times-larger": _build_spline_bar_screwed_through_rod_ten_times_larger,
    "scale/villarceau-half-torus-ten-thousand-times-larger": _build_villarceau_half_torus_ten_thousand_times_larger,
    "scale/viviani-common-a-thousand-times-larger": _build_viviani_common_a_thousand_times_larger,
    "scale/viviani-cut-a-thousand-times-larger": _build_viviani_cut_a_thousand_times_larger,
    "scale/viviani-union-a-thousand-times-larger": _build_viviani_union_a_thousand_times_larger,
}
