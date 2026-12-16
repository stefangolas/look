"""Clean-room BRepBench builders for the ``thicken`` category (24 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _angle_bracket_sheet_faces(bd: Any, alpha_deg: float = 90.0) -> Any:
    """Triangular prism on (0,0)-(10,0)-(10*cos a, 10*sin a) extruded y in [0, 8];
    returns the floor (normal -Z) and wall (normal (-sin a, 0, cos a)) faces."""
    a = math.radians(alpha_deg)
    ca, sa = math.cos(a), math.sin(a)
    face = bd.Plane.XZ.offset(-8.0) * bd.Face(
        bd.Polygon((0.0, 0.0), (10.0, 0.0), (10.0 * ca, 10.0 * sa))
    )
    sol = bd.extrude(face, 8.0)
    return sol.faces().filter_by(
        lambda f: f.geom_type == "PLANE"
        and f.normal is not None
        and (
            f.normal[2] < -0.9
            or (-sa * f.normal[0] + ca * f.normal[2]) > 0.9
        )
    )


def _open_box_sheet_faces(bd: Any) -> Any:
    box = bd.Box(10.0, 10.0, 10.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    return box.faces().filter_by(lambda f: f.normal is not None and f.normal[2] < 0.9)


def _bent_flange_solid(bd: Any) -> Any:
    edges = [
        bd.Edge.make_line((-10.0, 0.0, 0.0), (0.0, 0.0, 0.0)),
        bd.Edge.make_arc((0.0, 2.0, 0.0), 2.0, (0.0, 0.0, 1.0), (1.0, 0.0, 0.0), -90.0, 0.0),
        bd.Edge.make_line((2.0, 2.0, 0.0), (2.0, 12.0, 0.0)),
        bd.Edge.make_line((2.0, 12.0, 0.0), (-10.0, 12.0, 0.0)),
        bd.Edge.make_line((-10.0, 12.0, 0.0), (-10.0, 0.0, 0.0)),
    ]
    prof = bd.Plane.XZ.offset(-8.0) * bd.Face(bd.Wire(edges))
    return bd.extrude(prof, 8.0)


def _bent_flange_skin(sol: Any) -> Any:
    return sol.faces().filter_by(
        lambda f: f.geom_type == "CYLINDER"
        or (
            f.geom_type == "PLANE"
            and f.normal is not None
            and (f.normal[2] < -0.9 or f.normal[0] > 0.9)
        )
    )


def _cup_solid_and_skin(bd: Any, c: float, r: float, h: float) -> tuple[Any, Any]:
    r_out = c + r
    edges = [
        bd.Edge.make_line((0.0, 0.0, 0.0), (c, 0.0, 0.0)),
        bd.Edge.make_arc((c, 0.0, r), r, (0.0, -1.0, 0.0), (1.0, 0.0, 0.0), -90.0, 0.0),
        bd.Edge.make_line((r_out, 0.0, r), (r_out, 0.0, h)),
        bd.Edge.make_line((r_out, 0.0, h), (0.0, 0.0, h)),
        bd.Edge.make_line((0.0, 0.0, h), (0.0, 0.0, 0.0)),
    ]
    sol = bd.revolve(bd.Face(bd.Wire(edges)), axis=bd.Axis.Z)
    skin = sol.faces().filter_by(
        lambda f: f.geom_type in ("TORUS", "CYLINDER")
        or (f.geom_type == "PLANE" and f.normal is not None and f.normal[2] < -0.9)
    )
    return sol, skin


def _build_angle_bracket_inward(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.thicken(_angle_bracket_sheet_faces(bd, 90.0), -1.0, kind=bd.Kind.INTERSECTION)


def _build_angle_bracket_rounded(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.thicken(_angle_bracket_sheet_faces(bd, 90.0), 1.0, kind=bd.Kind.ARC)


def _build_angle_bracket_sharp(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.thicken(_angle_bracket_sheet_faces(bd, 90.0), 1.0, kind=bd.Kind.INTERSECTION)


def _build_bent_flange(bd: Any, _p: Mapping[str, float]) -> Any:
    sol = _bent_flange_solid(bd)
    return bd.thicken(_bent_flange_skin(sol), 1.0)


def _build_bent_flange_past_its_bend(bd: Any, _p: Mapping[str, float]) -> Any:
    sol = _bent_flange_solid(bd)
    return bd.thicken(_bent_flange_skin(sol), -3.0)


def _build_cone_frustum(bd: Any, _p: Mapping[str, float]) -> Any:
    cone = bd.Cone(6.0, 3.0, 4.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return bd.thicken(cone.faces().filter_by(bd.GeomType.CONE), 1.0)


def _build_cup_past_its_bend(bd: Any, _p: Mapping[str, float]) -> Any:
    _sol, skin = _cup_solid_and_skin(bd, 4.0, 2.0, 10.0)
    return bd.thicken(skin, -3.0)


def _build_half_pipe_inward(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    half = bd.split(cyl, bisect_by=bd.Plane.XZ, keep=bd.Keep.BOTTOM)
    return bd.thicken(half.faces().filter_by(bd.GeomType.CYLINDER), -2.0)


def _build_half_pipe_outward(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    half = bd.split(cyl, bisect_by=bd.Plane.XZ, keep=bd.Keep.BOTTOM)
    return bd.thicken(half.faces().filter_by(bd.GeomType.CYLINDER), 1.0)


def _build_hemisphere_both_sides(bd: Any, _p: Mapping[str, float]) -> Any:
    hemi = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    return bd.thicken(hemi.faces().filter_by(bd.GeomType.SPHERE), 1.0, both=True)


def _build_hemisphere_to_its_center(bd: Any, _p: Mapping[str, float]) -> Any:
    hemi = bd.split(bd.Sphere(5.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    return bd.thicken(hemi.faces().filter_by(bd.GeomType.SPHERE), -5.0)


def _build_narrow_cup_thickened_twice_its_bend(bd: Any, _p: Mapping[str, float]) -> Any:
    _sol, skin = _cup_solid_and_skin(bd, 3.0, 2.0, 10.0)
    return bd.thicken(skin, -4.0)


def _build_open_box_inward(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.thicken(_open_box_sheet_faces(bd), -1.0, kind=bd.Kind.INTERSECTION)


def _build_open_box_outward_rounded(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.thicken(_open_box_sheet_faces(bd), 1.0, kind=bd.Kind.ARC)


def _build_open_box_outward_sharp(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.thicken(_open_box_sheet_faces(bd), 1.0, kind=bd.Kind.INTERSECTION)


def _build_pan_thickened_three_times_its_bend(bd: Any, _p: Mapping[str, float]) -> Any:
    _sol, skin = _cup_solid_and_skin(bd, 5.0, 1.0, 8.0)
    return bd.thicken(skin, -3.0)


def _build_parabolic_trough(bd: Any, _p: Mapping[str, float]) -> Any:
    c_y0 = bd.Bezier((-4.0, 0.0, 2.0), (0.0, 0.0, -2.0), (4.0, 0.0, 2.0))
    l_x4 = bd.Edge.make_line((4.0, 0.0, 2.0), (4.0, 10.0, 2.0))
    c_y10 = bd.Bezier((4.0, 10.0, 2.0), (0.0, 10.0, -2.0), (-4.0, 10.0, 2.0))
    l_xm4 = bd.Edge.make_line((-4.0, 10.0, 2.0), (-4.0, 0.0, 2.0))
    return bd.thicken(bd.fill([c_y0, l_x4, c_y10, l_xm4]), 1.0)


def _build_plate_with_holes(bd: Any, _p: Mapping[str, float]) -> Any:
    outer = bd.Rectangle(20.0, 20.0)
    h1 = bd.Pos(-5.0, 0.0, 0.0) * bd.Circle(3.0)
    h2 = bd.Pos(5.0, 0.0, 0.0) * bd.Circle(3.0)
    plate = bd.make_face(outer.wire, h1.wire, h2.wire)
    return bd.thicken(plate, 1.0, both=True)


def _build_rectangle(bd: Any, _p: Mapping[str, float]) -> Any:
    rect = bd.Pos(5.0, 4.0, 0.0) * bd.Rectangle(10.0, 8.0)
    return bd.thicken(rect, 2.0)


def _build_sphere_skin(bd: Any, _p: Mapping[str, float]) -> Any:
    sph = bd.Sphere(5.0)
    return bd.thicken(sph.faces().filter_by(bd.GeomType.SPHERE), 1.0)


def _build_spherical_cap(bd: Any, _p: Mapping[str, float]) -> Any:
    cap = bd.split(bd.Sphere(10.0), bisect_by=bd.Plane.XY.offset(6.0), keep=bd.Keep.TOP)
    return bd.thicken(cap.faces().filter_by(bd.GeomType.SPHERE), 2.0)


def _build_torus_inner_half(bd: Any, _p: Mapping[str, float]) -> Any:
    inner = bd.Torus(6.0, 2.0) & bd.Cylinder(6.0, 10.0)
    return bd.thicken(inner.faces().filter_by(bd.GeomType.TORUS), 1.0)


def _build_tube(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(5.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    return bd.thicken(cyl.faces().filter_by(bd.GeomType.CYLINDER), 1.0)


def _build_v_bracket_sharp(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.thicken(_angle_bracket_sheet_faces(bd, 60.0), 1.0, kind=bd.Kind.INTERSECTION)


BUILDERS: dict[str, BuilderFn] = {
    "thicken/angle-bracket-inward": _build_angle_bracket_inward,
    "thicken/angle-bracket-rounded": _build_angle_bracket_rounded,
    "thicken/angle-bracket-sharp": _build_angle_bracket_sharp,
    "thicken/bent-flange": _build_bent_flange,
    "thicken/bent-flange-past-its-bend": _build_bent_flange_past_its_bend,
    "thicken/cone-frustum": _build_cone_frustum,
    "thicken/cup-past-its-bend": _build_cup_past_its_bend,
    "thicken/half-pipe-inward": _build_half_pipe_inward,
    "thicken/half-pipe-outward": _build_half_pipe_outward,
    "thicken/hemisphere-both-sides": _build_hemisphere_both_sides,
    "thicken/hemisphere-to-its-center": _build_hemisphere_to_its_center,
    "thicken/narrow-cup-thickened-twice-its-bend": _build_narrow_cup_thickened_twice_its_bend,
    "thicken/open-box-inward": _build_open_box_inward,
    "thicken/open-box-outward-rounded": _build_open_box_outward_rounded,
    "thicken/open-box-outward-sharp": _build_open_box_outward_sharp,
    "thicken/pan-thickened-three-times-its-bend": _build_pan_thickened_three_times_its_bend,
    "thicken/parabolic-trough": _build_parabolic_trough,
    "thicken/plate-with-holes": _build_plate_with_holes,
    "thicken/rectangle": _build_rectangle,
    "thicken/sphere-skin": _build_sphere_skin,
    "thicken/spherical-cap": _build_spherical_cap,
    "thicken/torus-inner-half": _build_torus_inner_half,
    "thicken/tube": _build_tube,
    "thicken/v-bracket-sharp": _build_v_bracket_sharp,
}
