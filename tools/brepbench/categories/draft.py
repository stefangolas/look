"""Clean-room BRepBench builders for the ``draft`` category (15 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _xz_extrude_y(bd: Any, pts_xz: list[tuple[float, float]], y0: float, y1: float) -> Any:
    """Extrude an XZ-plane polygon along +Y from ``y0`` to ``y1``."""
    face = bd.Plane.XZ.offset(-float(y0)) * bd.Face(bd.Polygon(pts_xz))
    return bd.extrude(face, -(float(y1) - float(y0)))


def _yz_extrude_x(bd: Any, pts_yz: list[tuple[float, float]], x0: float, x1: float) -> Any:
    """Extrude a YZ-plane polygon along +X from ``x0`` to ``x1``."""
    face = bd.Plane.YZ.offset(float(x0)) * bd.Face(bd.Polygon(pts_yz))
    return bd.extrude(face, float(x1) - float(x0))


def _build_boss_on_plate(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(40.0, 40.0, 5.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    boss = bd.draft(bd.Plane.XY.offset(5.0) * bd.Circle(8.0), 12.0, angle=4.0)
    return plate + boss


def _build_box_about_its_middle(bd: Any, _p: Mapping[str, float]) -> Any:
    t = math.tan(math.radians(5.0))
    prof = bd.Pos(10.0, 6.0, 0.0) * bd.Rectangle(20.0 + 10.0 * t, 12.0 + 10.0 * t)
    return bd.draft(prof, 10.0, angle=5.0)


def _build_box_cross_drilled(bd: Any, _p: Mapping[str, float]) -> Any:
    s = 20.0 * math.tan(math.radians(8.0))
    pts = [(0.0, 0.0), (30.0, 0.0), (30.0 - s, 20.0), (s, 20.0)]
    body = _xz_extrude_y(bd, pts, 0.0, 20.0)
    hole = bd.Cylinder(4.0, 40.0, rotation=(0.0, 90.0, 0.0)).moved(bd.Location((15.0, 10.0, 10.0)))
    return body - hole


def _build_box_four_sides(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.draft(bd.Pos(10.0, 6.0, 0.0) * bd.Rectangle(20.0, 12.0), 10.0, angle=5.0)


def _build_box_one_side(bd: Any, _p: Mapping[str, float]) -> Any:
    s = 10.0 * math.tan(math.radians(10.0))
    pts = [(0.0, 0.0), (20.0, 0.0), (20.0 - s, 10.0), (0.0, 10.0)]
    return _xz_extrude_y(bd, pts, 0.0, 12.0)


def _build_box_outward(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.draft(bd.Pos(10.0, 6.0, 0.0) * bd.Rectangle(20.0, 12.0), 10.0, angle=-5.0)


def _build_box_top_drafted_away(bd: Any, _p: Mapping[str, float]) -> Any:
    return bd.draft(bd.Pos(15.0, 5.0, 0.0) * bd.Rectangle(30.0, 10.0), 10.0, angle=30.0)


def _build_cylinder_parted_both_ways(bd: Any, _p: Mapping[str, float]) -> Any:
    upper = bd.draft(bd.Plane.XY.offset(10.0) * bd.Circle(10.0), 10.0, angle=3.0)
    down_plane = bd.Plane(origin=(0.0, 0.0, 10.0), x_dir=(1.0, 0.0, 0.0), z_dir=(0.0, 0.0, -1.0))
    lower = bd.draft(down_plane * bd.Circle(10.0), 10.0, angle=3.0)
    return upper + lower


def _build_hole_tapered(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(30.0, 30.0, 20.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    t = math.tan(math.radians(3.0))
    hole = bd.draft(bd.Plane.XY.offset(-1.0) * bd.Circle(6.0 - t), 22.0, angle=-3.0)
    return block - hole


def _build_l_block_sides(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (30.0, 0.0), (30.0, 10.0), (10.0, 10.0), (10.0, 25.0), (0.0, 25.0)]
    return bd.draft(bd.Face(bd.Polygon(pts)), 12.0, angle=6.0)


def _build_l_block_sides_closed(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [(0.0, 0.0), (20.0, 0.0), (20.0, 5.0), (5.0, 5.0), (5.0, 15.0), (0.0, 15.0)]
    return bd.draft(bd.Face(bd.Polygon(pts)), 8.0, angle=30.0)


def _build_pocket_walls(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(40.0, 30.0, 15.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    pocket = bd.draft(bd.Pos(20.0, 15.0, 5.0) * bd.Rectangle(24.0, 14.0), 12.0, angle=-5.0)
    return block - pocket


def _build_rounded_box_sides(bd: Any, _p: Mapping[str, float]) -> Any:
    s = 10.0 * math.tan(math.radians(5.0))
    r_bot = 4.0
    r_top = 4.0 - s
    slab_x = _yz_extrude_x(bd, [(0.0, 0.0), (20.0, 0.0), (20.0 - s, 10.0), (s, 10.0)], 4.0, 26.0)
    slab_y = _xz_extrude_y(bd, [(0.0, 0.0), (30.0, 0.0), (30.0 - s, 10.0), (s, 10.0)], 4.0, 16.0)
    out = slab_x + slab_y
    for cx, cy in ((4.0, 4.0), (26.0, 4.0), (26.0, 16.0), (4.0, 16.0)):
        cone = bd.Cone(r_bot, r_top, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
            bd.Location((cx, cy, 0.0))
        )
        out = out + cone
    return out


def _build_rounded_pocket_walls(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(40.0, 30.0, 15.0, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))
    h = 12.0
    s = h * math.tan(math.radians(5.0))
    r_bot = 4.0
    r_top = 4.0 + s
    slab_x = _yz_extrude_x(
        bd, [(8.0, 5.0), (22.0, 5.0), (22.0 + s, 5.0 + h), (8.0 - s, 5.0 + h)], 12.0, 28.0
    )
    slab_y = _xz_extrude_y(
        bd, [(8.0, 5.0), (32.0, 5.0), (32.0 + s, 5.0 + h), (8.0 - s, 5.0 + h)], 12.0, 18.0
    )
    pocket = slab_x + slab_y
    for cx, cy in ((12.0, 12.0), (28.0, 12.0), (28.0, 18.0), (12.0, 18.0)):
        cone = bd.Cone(r_bot, r_top, h, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
            bd.Location((cx, cy, 5.0))
        )
        pocket = pocket + cone
    return block - pocket


def _build_t_block_sides_closed(bd: Any, _p: Mapping[str, float]) -> Any:
    pts = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 4.0),
        (13.0, 4.0),
        (13.0, 16.0),
        (7.0, 16.0),
        (7.0, 4.0),
        (0.0, 4.0),
    ]
    return bd.draft(bd.Face(bd.Polygon(pts)), 8.0, angle=45.0)


BUILDERS: dict[str, BuilderFn] = {
    "draft/boss-on-plate": _build_boss_on_plate,
    "draft/box-about-its-middle": _build_box_about_its_middle,
    "draft/box-cross-drilled": _build_box_cross_drilled,
    "draft/box-four-sides": _build_box_four_sides,
    "draft/box-one-side": _build_box_one_side,
    "draft/box-outward": _build_box_outward,
    "draft/box-top-drafted-away": _build_box_top_drafted_away,
    "draft/cylinder-parted-both-ways": _build_cylinder_parted_both_ways,
    "draft/hole-tapered": _build_hole_tapered,
    "draft/l-block-sides": _build_l_block_sides,
    "draft/l-block-sides-drafted-until-its-arms-close": _build_l_block_sides_closed,
    "draft/pocket-walls": _build_pocket_walls,
    "draft/rounded-box-sides": _build_rounded_box_sides,
    "draft/rounded-pocket-walls": _build_rounded_pocket_walls,
    "draft/t-block-sides-drafted-until-its-bar-and-stem-close": _build_t_block_sides_closed,
}
