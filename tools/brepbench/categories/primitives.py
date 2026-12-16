"""Clean-room BRepBench builders for the ``primitives`` category (8 cases)."""

from __future__ import annotations

from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _build_box(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Box(10.0, 20.0, 30.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))


def _build_cone_frustum(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Cone(
        5.0,
        2.0,
        6.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    )


def _build_cylinder(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Cylinder(
        5.0,
        10.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    )


def _build_extruded_l(bd: Any, _p: Mapping[str, float]) -> Any:
    prof = bd.Face(
        bd.Polygon(
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 5.0),
            (5.0, 5.0),
            (5.0, 15.0),
            (0.0, 15.0),
        )
    )
    return bd.extrude(prof, 8.0)


def _washer_section(bd: Any) -> Any:
    return bd.Plane.XZ * bd.Pos(8.0, 2.0, 0.0) * bd.Rectangle(4.0, 4.0)


def _build_revolved_sector(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.revolve(_washer_section(bd), axis=bd.Axis.Z, revolution_arc=90.0)


def _build_revolved_washer(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.revolve(_washer_section(bd), axis=bd.Axis.Z, revolution_arc=360.0)


def _build_sphere(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Sphere(5.0)


def _build_torus(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.Torus(10.0, 2.0)


BUILDERS: dict[str, BuilderFn] = {
    "primitives/box": _build_box,
    "primitives/cone-frustum": _build_cone_frustum,
    "primitives/cylinder": _build_cylinder,
    "primitives/extruded-l": _build_extruded_l,
    "primitives/revolved-sector": _build_revolved_sector,
    "primitives/revolved-washer": _build_revolved_washer,
    "primitives/sphere": _build_sphere,
    "primitives/torus": _build_torus,
}
