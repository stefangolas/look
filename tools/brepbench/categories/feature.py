"""Clean-room BRepBench builders for the ``feature`` category (4 cases)."""

from __future__ import annotations

from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _build_hole_through_upper_arm(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Plane.XZ.offset(-10.0) * bd.Face(
        bd.Polygon(
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 6.0),
            (6.0, 6.0),
            (6.0, 24.0),
            (40.0, 24.0),
            (40.0, 30.0),
            (0.0, 30.0),
        )
    )
    bracket = bd.extrude(prof, 20.0)
    hole = bd.Cylinder(
        4.0,
        8.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((28.0, 0.0, 23.0)))
    return bracket - hole


def _build_pad_down_to_cylinder(bd: Any, _p: Mapping[str, float]) -> Any:
    cyl = bd.Cylinder(10.0, 40.0, rotation=(0.0, 90.0, 0.0))
    pad = bd.Box(
        6.0,
        6.0,
        15.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    )
    return cyl + pad


def _build_post_up_to_dome(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Cylinder(
        20.0,
        2.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.0, 0.0, -2.0)))
    shell = bd.split(bd.Sphere(20.0) - bd.Sphere(18.0), bisect_by=bd.Plane.XY, keep=bd.Keep.TOP)
    post = bd.Cylinder(
        3.0,
        19.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    )
    return plate + shell + post


def _build_rib_revolved_to_a_stop(bd: Any, _p: Mapping[str, float]) -> Any:
    hub = bd.Cylinder(
        10.0,
        10.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    )
    stop_prof = bd.Plane.XZ * bd.Pos(15.0, 5.0, 0.0) * bd.Rectangle(20.0, 10.0)
    stop = bd.revolve(stop_prof, axis=bd.Axis.Z, revolution_arc=15.0, start_angle=120.0)
    rib_prof = bd.Plane.XZ * bd.Pos(12.5, 2.0, 0.0) * bd.Rectangle(15.0, 4.0)
    rib = bd.revolve(rib_prof, axis=bd.Axis.Z, revolution_arc=120.0)
    return hub + stop + rib


BUILDERS: dict[str, BuilderFn] = {
    "feature/hole-through-the-upper-arm": _build_hole_through_upper_arm,
    "feature/pad-down-to-cylinder": _build_pad_down_to_cylinder,
    "feature/post-up-to-dome": _build_post_up_to_dome,
    "feature/rib-revolved-to-a-stop": _build_rib_revolved_to_a_stop,
}
