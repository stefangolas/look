"""Clean-room BRepBench builders for the ``parts`` category (10 cases)."""

from __future__ import annotations

import math
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _build_flange(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Cylinder(32.0, 6.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    hub = bd.Cylinder(15.0, 10.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, 6.0))
    )
    sol = plate + hub
    sol = sol - bd.Cylinder(
        8.0,
        20.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.0, 0.0, -2.0)))
    for k in range(6):
        ang = math.radians(60.0 * k)
        hole = bd.Cylinder(
            3.0,
            10.0,
            align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
        ).moved(bd.Location((24.0 * math.cos(ang), 24.0 * math.sin(ang), -2.0)))
        sol = sol - hole
    return sol


def _build_knurled_cap_threaded_inside(bd: Any, _p: Mapping[str, float]) -> Any:
    r_out = 14.75
    r_in = 13.85
    shell_prof = bd.Face(
        bd.Wire.make_polygon(
            [
                (0.0, 0.0, 10.4),
                (r_in, 0.0, 10.4),
                (r_in, 0.0, 0.0),
                (r_out, 0.0, 0.0),
                (r_out, 0.0, 11.6),
                (0.0, 0.0, 11.6),
                (0.0, 0.0, 10.4),
            ],
            close=False,
        )
    )
    sol = bd.revolve(shell_prof, axis=bd.Axis.Z)

    pitch_ang = math.radians(4.0)
    r_tooth = 15.05
    for n in range(90):
        a0 = (n + 0.5) * pitch_ang
        a1 = (n + 0.625) * pitch_ang
        a2 = (n + 0.875) * pitch_ang
        a3 = (n + 1.0) * pitch_ang
        tooth_face = bd.Face(
            bd.Polygon(
                (r_out * math.cos(a0), r_out * math.sin(a0)),
                (r_tooth * math.cos(a1), r_tooth * math.sin(a1)),
                (r_tooth * math.cos(a2), r_tooth * math.sin(a2)),
                (r_out * math.cos(a3), r_out * math.sin(a3)),
            )
        )
        tooth = bd.extrude(tooth_face, 9.2).moved(bd.Location((0.0, 0.0, 1.0)))
        sol = sol + tooth

    pitch = 2.7
    r_crest = 12.8
    r_root = 14.1
    w_crest = 0.675
    w_root = 0.675 + (r_root - r_crest) * 2.0 / math.sqrt(3.0)
    z0 = -0.7
    ridge_prof = bd.Face(
        bd.Wire.make_polygon(
            [
                (r_crest, 0.0, z0 - 0.5 * w_crest),
                (r_root, 0.0, z0 - 0.5 * w_root),
                (r_root, 0.0, z0 + 0.5 * w_root),
                (r_crest, 0.0, z0 + 0.5 * w_crest),
                (r_crest, 0.0, z0 - 0.5 * w_crest),
            ],
            close=False,
        )
    )
    helix = bd.Helix(pitch=pitch, height=11.5, radius=r_crest, center=(0.0, 0.0, z0))
    ridge = bd.sweep(ridge_prof, helix, is_frenet=True)
    trim = bd.Cylinder(
        14.5,
        6.8,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.0, 0.0, 2.0)))
    return sol + (ridge & trim)


def _build_pin_lug(bd: Any, _p: Mapping[str, float]) -> Any:
    plate = bd.Box(80.0, 10.0, 40.0, align=(bd.Align.MIN, bd.Align.CENTER, bd.Align.MIN))
    hole = bd.Cylinder(8.0, 14.0, rotation=(90.0, 0.0, 0.0)).moved(bd.Location((60.0, 0.0, 20.0)))
    return plate - hole


def _build_pocketed_tray(bd: Any, _p: Mapping[str, float]) -> Any:
    block = bd.Box(72.0, 16.0, 48.0, align=(bd.Align.CENTER, bd.Align.MIN, bd.Align.CENTER))
    pocket = bd.Box(66.0, 14.0, 42.0, align=(bd.Align.CENTER, bd.Align.MIN, bd.Align.CENTER)).moved(
        bd.Location((0.0, -1.0, 0.0))
    )
    sol = block - pocket
    for sx, sz in ((26.0, 14.0), (-26.0, 14.0), (-26.0, -14.0), (26.0, -14.0)):
        boss = bd.Cylinder(5.0, 9.0, rotation=(90.0, 0.0, 0.0)).moved(bd.Location((sx, 9.5, sz)))
        bore = bd.Cylinder(2.0, 8.5, rotation=(90.0, 0.0, 0.0)).moved(bd.Location((sx, 8.75, sz)))
        sol = (sol + boss) - bore
    return sol


def _build_shelf_bracket(bd: Any, _p: Mapping[str, float]) -> Any:
    edges = [
        bd.Edge.make_line((0.0, 0.0, 0.0), (20.0, 0.0, 0.0)),
        bd.Edge.make_line((20.0, 0.0, 0.0), (20.0, 92.0, 0.0)),
        bd.Edge.make_arc((28.0, 92.0, 0.0), 8.0, (0.0, 0.0, -1.0), (1.0, 0.0, 0.0), 180.0, 270.0),
        bd.Edge.make_line((28.0, 100.0, 0.0), (100.0, 100.0, 0.0)),
        bd.Edge.make_line((100.0, 100.0, 0.0), (100.0, 120.0, 0.0)),
        bd.Edge.make_line((100.0, 120.0, 0.0), (0.0, 120.0, 0.0)),
        bd.Edge.make_line((0.0, 120.0, 0.0), (0.0, 0.0, 0.0)),
    ]
    prof = bd.Plane.XZ.offset(-5.0) * bd.Face(bd.Wire(edges))
    return bd.extrude(prof, 10.0)


def _build_star_handle(bd: Any, _p: Mapping[str, float]) -> Any:
    a = 33.1
    c = 15.9
    r_tip = 4.0
    r_fil = 3.0
    h = 12.0
    t_draft = math.tan(math.radians(2.0))

    c_fil = (c / math.sqrt(2.0), c / math.sqrt(2.0))
    dx, dz = c_fil[0] - a, c_fil[1]
    dist = math.hypot(dx, dz)
    phi = math.atan2(dz, dx)
    alpha = math.acos((r_tip + r_fil) / dist)
    ang_u = phi - alpha
    ux, uz = math.cos(ang_u), math.sin(ang_u)

    def _rot90(p: tuple[float, float], k: int) -> tuple[float, float]:
        x, z = p
        for _ in range(k % 4):
            x, z = -z, x
        return (x, z)

    def _section_pts(height: float) -> list[tuple[float, float]]:
        rt = r_tip - height * t_draft
        rf = r_fil + height * t_draft
        pts: list[tuple[float, float]] = []
        for k in range(4):
            # Lower tangent point on arm k, tip center, upper tangent point, fillet center
            t_low = (a + rt * ux, -rt * uz)
            c_t = (a, 0.0)
            t_up = (a + rt * ux, rt * uz)
            f_in = (c_fil[0] - rf * ux, c_fil[1] - rf * uz)
            f_c = c_fil
            f_out = (c_fil[1] - rf * uz, c_fil[0] - rf * ux)
            for p in (t_low, c_t, t_up, f_in, f_c, f_out):
                pts.append(_rot90(p, k))
        return pts

    f0 = bd.Plane.XZ * bd.Face(bd.Polygon(*_section_pts(0.0)))
    f1 = bd.Plane.XZ.offset(-h) * bd.Face(bd.Polygon(*_section_pts(h)))
    sol = bd.loft([f0, f1], ruled=True)

    cone_frame = bd.Plane(origin=(0.0, 0.0, 0.0), x_dir=(1.0, 0.0, 0.0), z_dir=(0.0, 1.0, 0.0))
    for k in range(4):
        tx, tz = _rot90((a, 0.0), k)
        tip_cone = cone_frame.location * bd.Cone(
            r_tip,
            r_tip - h * t_draft,
            h,
            align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
        )
        sol = sol + tip_cone.moved(bd.Location((tx, 0.0, tz)))

    for k in range(4):
        fx, fz = _rot90(c_fil, k)
        fil_cone = cone_frame.location * bd.Cone(
            r_fil - 1.0 * t_draft,
            r_fil + (h + 1.0) * t_draft,
            h + 2.0,
            align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
        )
        sol = sol - fil_cone.moved(bd.Location((fx, -1.0, fz)))
    return sol


def _build_threaded_nut_countersunk(bd: Any, _p: Mapping[str, float]) -> Any:
    h = 5.2
    hex_body = bd.extrude(bd.RegularPolygon(10.0 / math.sqrt(3.0), 6), h)
    bore = bd.Cylinder(3.0, h + 2.0, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN)).moved(
        bd.Location((0.0, 0.0, -1.0))
    )
    nut = hex_body - bore

    pitch = 1.0
    r_maj = 3.0
    r1 = r_maj - 5.0 * math.sqrt(3.0) * pitch / 16.0
    r_root = 3.25
    w_crest = 0.25
    w_root = 0.25 + (r_root - r1) * 2.0 / math.sqrt(3.0)
    z0 = -1.0
    ridge_prof = bd.Face(
        bd.Wire.make_polygon(
            [
                (r1, 0.0, z0 - 0.5 * w_crest),
                (r_root, 0.0, z0 - 0.5 * w_root),
                (r_root, 0.0, z0 + 0.5 * w_root),
                (r1, 0.0, z0 + 0.5 * w_crest),
                (r1, 0.0, z0 - 0.5 * w_crest),
            ],
            close=False,
        )
    )
    helix = bd.Helix(pitch=pitch, height=h + 2.0, radius=r1, center=(0.0, 0.0, z0))
    ridge = bd.sweep(ridge_prof, helix, is_frenet=True)
    trim = bd.Cylinder(3.5, h, align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN))
    sol = nut + (ridge & trim)

    r_cs = 3.24
    cs_depth = r_cs / math.sqrt(3.0)
    bot_cone = bd.Cone(
        r_cs + math.sqrt(3.0),
        0.0,
        cs_depth + 1.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.0, 0.0, -1.0)))
    top_cone = bd.Cone(
        0.0,
        r_cs + math.sqrt(3.0),
        cs_depth + 1.0,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.0, 0.0, h - cs_depth)))
    return (sol - bot_cone) - top_cone


def _build_threaded_shank_run_out_and_pointed(bd: Any, _p: Mapping[str, float]) -> Any:
    pitch = 1.0
    r_maj = 3.0
    r1 = r_maj - 5.0 * math.sqrt(3.0) * pitch / 16.0
    shank_prof = bd.Face(
        bd.Wire.make_polygon(
            [
                (0.0, 0.0, 0.0),
                (r_maj, 0.0, 0.0),
                (r_maj, 0.0, 0.5),
                (r1, 0.0, 3.0),
                (r1, 0.0, 15.8),
                (r1 - 0.2, 0.0, 16.0),
                (0.0, 0.0, 16.0),
                (0.0, 0.0, 0.0),
            ],
            close=False,
        )
    )
    shank = bd.revolve(shank_prof, axis=bd.Axis.Z)

    r_in = 2.35
    w_in = 0.125 + (r_maj - r_in) * 2.0 / math.sqrt(3.0)
    w_out = 0.125
    z0 = -0.5
    ridge_prof = bd.Face(
        bd.Wire.make_polygon(
            [
                (r_in, 0.0, z0 - 0.5 * w_in),
                (r_maj, 0.0, z0 - 0.5 * w_out),
                (r_maj, 0.0, z0 + 0.5 * w_out),
                (r_in, 0.0, z0 + 0.5 * w_in),
                (r_in, 0.0, z0 - 0.5 * w_in),
            ],
            close=False,
        )
    )
    helix = bd.Helix(pitch=pitch, height=17.5, radius=r_in, center=(0.0, 0.0, z0))
    ridge = bd.sweep(ridge_prof, helix, is_frenet=True)
    point_cone = bd.Cone(
        (r1 - 0.2) + 15.5,
        r1 - 0.2,
        15.5,
        align=(bd.Align.CENTER, bd.Align.CENTER, bd.Align.MIN),
    ).moved(bd.Location((0.0, 0.0, 0.5)))
    return shank + (ridge & point_cone)


def _build_turned_shaft(bd: Any, _p: Mapping[str, float]) -> Any:
    edges = [
        bd.Edge.make_line((0.0, 0.0, 0.0), (20.0, 0.0, 0.0)),
        bd.Edge.make_line((20.0, 0.0, 0.0), (20.0, 0.0, 60.0)),
        bd.Edge.make_line((20.0, 0.0, 60.0), (16.0, 0.0, 60.0)),
        bd.Edge.make_arc((16.0, 0.0, 64.0), 4.0, (0.0, 1.0, 0.0), (1.0, 0.0, 0.0), 90.0, 180.0),
        bd.Edge.make_line((12.0, 0.0, 64.0), (12.0, 0.0, 160.0)),
        bd.Edge.make_line((12.0, 0.0, 160.0), (0.0, 0.0, 160.0)),
        bd.Edge.make_line((0.0, 0.0, 160.0), (0.0, 0.0, 0.0)),
    ]
    return bd.revolve(bd.Face(bd.Wire(edges)), axis=bd.Axis.Z)


def _build_v_belt_pulley(bd: Any, _p: Mapping[str, float]) -> Any:
    hub = bd.Cylinder(12.0, 28.0)
    rim = bd.Cylinder(28.0, 18.0)
    bore = bd.Cylinder(6.0, 32.0)
    groove_prof = bd.Face(
        bd.Wire.make_polygon(
            [(22.0, 0.0, 0.0), (29.0, 0.0, -5.0), (29.0, 0.0, 5.0), (22.0, 0.0, 0.0)],
            close=False,
        )
    )
    groove = bd.revolve(groove_prof, axis=bd.Axis.Z)
    return ((hub + rim) - bore) - groove


BUILDERS: dict[str, BuilderFn] = {
    "parts/flange": _build_flange,
    "parts/knurled-cap-threaded-inside": _build_knurled_cap_threaded_inside,
    "parts/pin-lug": _build_pin_lug,
    "parts/pocketed-tray": _build_pocketed_tray,
    "parts/shelf-bracket": _build_shelf_bracket,
    "parts/star-handle": _build_star_handle,
    "parts/threaded-nut-countersunk": _build_threaded_nut_countersunk,
    "parts/threaded-shank-run-out-and-pointed": _build_threaded_shank_run_out_and_pointed,
    "parts/turned-shaft": _build_turned_shaft,
    "parts/v-belt-pulley": _build_v_belt_pulley,
}
