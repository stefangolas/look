"""HPC stator casing: four sections (front and rear, each split horizontally),
variable-vane bosses and actuation, and the three welded bleed manifolds."""
from math import cos, radians, sin

from cadgen import build123d as bd

from .common import ALUMINIUM, BRONZE, DARK, STEEL, box, cylinder, metal, turn
from .compressor import CASE_WALL, TIP_CLEARANCE, rotor_geometry, stator_geometry
from .stations import IN, ROTOR_S, STATOR_S, VARIABLE_ROWS

CASE_COLOR = (0.50, 0.54, 0.58)
GROOVE = 15.0          # fixed vane base and hook depth into the casing
FIXED_WALL = 8.0
FLANGE_SEAT = 1.0      # split-line flange root depth into the case wall
FRONT_RABBET = 32.72 * IN / 2    # forward case forward rabbet [CR-159786 Table A-VII]
SPLIT_RABBET = 26.75 * IN / 2    # forward case aft rabbet
AFT_RABBET = 26.453 * IN / 2     # aft case aft rabbet
SPLIT_S = (STATOR_S[10] + ROTOR_S[11]) / 2   # front case holds IGV..S11 [N]


def _rows():
    rows = [("stator", stator_geometry(0))]
    for k in range(1, 17):
        rows.append(("rotor", rotor_geometry(k)))
        rows.append(("stator", stator_geometry(k)))
    return rows


def _intervals():
    """Axial bands of constant inner and outer radius, front to back. A rotor
    band and a neighbouring vane band that overlap meet at their midpoint."""
    bands = []
    for kind, g in _rows():
        s, w = g["s"], g["w"]
        if kind == "rotor":
            r = g["rt"] + TIP_CLEARANCE
            wall = CASE_WALL if s < STATOR_S[VARIABLE_ROWS - 2] else GROOVE + FIXED_WALL
            bands.append([s - w / 2 - 1.5, s + w / 2 + 1.5, r, r + wall])
        elif s <= STATOR_S[VARIABLE_ROWS - 2] + 1:
            bands.append([s - w / 2, s + w / 2, g["rt"], g["rt"] + CASE_WALL])
        else:
            r = g["rt"] + GROOVE
            bands.append([s - w / 2 - 0.5, s + w / 2 + 0.5, r, r + FIXED_WALL])
    for left, right in zip(bands, bands[1:]):
        if left[1] > right[0]:
            mid = (left[1] + right[0]) / 2
            left[1] = right[0] = mid
    return bands


def _inner_outer():
    """Casing inner and outer contours, front to back, in (radius, station)."""
    inner, outer = [], []
    for a, b, r_in, r_out in _intervals():
        inner += [(r_in, a), (r_in, b)]
        outer += [(r_out, a), (r_out, b)]
    return inner, outer


def _section(s0, s1, front_flange, aft_flange):
    """Closed casing section between stations s0 and s1 with end flanges."""
    inner, outer = _inner_outer()
    inner = [p for p in inner if s0 < p[1] < s1]
    outer = [p for p in outer if s0 + 14 < p[1] < s1 - 14]
    r_in0, r_in1 = inner[0][0], inner[-1][0]
    return ([(r_in0, s0)] + inner + [(r_in1, s1), (aft_flange, s1), (aft_flange, s1 - 14),
                                      (outer[-1][0], s1 - 14)]
            + outer[::-1] + [(outer[0][0], s0 + 14), (front_flange, s0 + 14),
                             (front_flange, s0)])


def outer_at(outer, s):
    for (r0, a), (r1, b) in zip(outer, outer[1:]):
        if a <= s <= b:
            return r0 + (r1 - r0) * (s - a) / max(b - a, 1e-9)
    return outer[0][0] if s < outer[0][1] else outer[-1][0]


def _half_flange(profile_outer, s0, s1, side, upper, label):
    """Axial split-line flange along the casing outside, one half, one side."""
    pts = [(r, s) for r, s in profile_outer if s0 + 14 <= s <= s1 - 14]
    # A window edge that falls on a wall step would start or end the rim
    # with a radial segment that the flange end then runs back along.
    while len(pts) > 2 and pts[-1][1] == pts[-2][1]:
        pts.pop()
    while len(pts) > 2 and pts[0][1] == pts[1][1]:
        pts.pop(0)
    # The flange is integral with the case wall: its root sits FLANGE_SEAT
    # inside the wall. A root on the outer surface would only touch the
    # curved wall along the split line, which is not one solid.
    rim = ([(side * (r - FLANGE_SEAT), -s) for r, s in pts]
           + [(side * (r + 34), -s) for r, s in reversed(pts)])
    face = bd.Face(bd.Wire.make_polygon([(x, 0, z) for x, z in rim], close=True))
    solid = bd.extrude(face, amount=12, dir=(0, 1 if upper else -1, 0))
    return metal(solid, label, CASE_COLOR)


def _spindle_holes(upper):
    holes = []
    for row in range(VARIABLE_ROWS):
        g = stator_geometry(row)
        radius = 0.12 * g["chord"] + 2.6
        for k in range(g["count"]):
            angle = 360.0 * (k + 0.5) / g["count"]
            y = sin(radians(angle))
            if (y > 1e-9) != upper and abs(y) > 1e-9:
                continue
            hole = cylinder(radius, CASE_WALL + 30, (g["rt"] - 5, 0, -g["s"]), (1, 0, 0))
            holes.append(hole.rotate(bd.Axis.Z, angle))
    return holes


def _bosses():
    """One spindle boss per variable vane, drilled for the spindle bushing."""
    parts = []
    for row in range(VARIABLE_ROWS):
        g = stator_geometry(row)
        boss = cylinder(0.12 * g["chord"] + 7, 10, (g["rt"] + CASE_WALL, 0, -g["s"]), (1, 0, 0))
        hole = cylinder(0.12 * g["chord"] + 2.6, 14, (g["rt"] + CASE_WALL - 2, 0, -g["s"]), (1, 0, 0))
        prefix = "IGV" if row == 0 else f"HPC stage {row}"
        boss = metal(boss.cut(hole), prefix + " spindle boss", CASE_COLOR)
        from .common import ring
        parts.append(ring(boss, g["count"], prefix + " spindle bosses",
                          phase=180.0 / g["count"]))
    return parts


def case_front_station():
    return stator_geometry(0)["s"] - stator_geometry(0)["w"] / 2 - 30


def case_aft_station():
    return stator_geometry(16)["s"] + stator_geometry(16)["w"] / 2 + 20


def casing():
    s_front = case_front_station()
    s_aft = case_aft_station()
    parts = []
    inner, outer = _inner_outer()
    for name, s0, s1, f0, f1 in (
        ("HPC front stator case", s_front, SPLIT_S, FRONT_RABBET, SPLIT_RABBET + 40),
        ("HPC rear stator case", SPLIT_S, s_aft, SPLIT_RABBET + 40, AFT_RABBET + 45),
    ):
        profile = _section(s0, s1, f0, f1)
        for upper, half in ((True, "upper"), (False, "lower")):
            label = f"{name} {half} half"
            shell = turn(profile, label, CASE_COLOR, 180, 0 if upper else 180)
            flanges = [_half_flange(outer, s0, s1, side, upper, label) for side in (1, -1)]
            shell = shell.fuse(*flanges)
            if s0 < SPLIT_S:
                shell = shell.cut(*_spindle_holes(upper))
            parts.append(metal(shell.clean(), label, CASE_COLOR))
    parts += _bosses()
    parts += split_line_bolts(outer, s_front, s_aft)
    parts += bleed_manifolds()
    parts += vsv_actuation()
    return parts


def split_line_bolts(outer, s0, s1):
    out = []
    for side, name in ((1, "right"), (-1, "left")):
        bolts = []
        s = s0 + 40
        while s < s1 - 30:
            r = outer_at(outer, s) + 18
            shank = cylinder(4.5, 40, (side * r, -20, -s), (0, 1, 0))
            heads = [cylinder(8, 6, (side * r, 12, -s), (0, 1, 0)),
                     cylinder(8, 6, (side * r, -18, -s), (0, 1, 0))]
            bolts.append(shank.fuse(*heads))
            s += 70
        comp = bd.Compound(children=bolts, label=f"HPC case split-line bolts {name}")
        comp.color = bd.Color(*STEEL)
        out.append(comp)
    return out


def bleed_manifolds():
    """Stage 8, 9 and 13 bleed manifolds welded to the casing [N, Fig 2-25]."""
    parts = []
    for stage, purpose in ((8, "sump pressurization"), (9, "power turbine cooling"),
                           (13, "HPT stage 2 nozzle cooling")):
        g = stator_geometry(stage)
        r0 = g["rt"] + GROOVE + FIXED_WALL
        s, w = g["s"], max(g["w"], 40)
        duct = turn([(r0, s - w / 2 - 6), (r0 + 50, s - w / 2 - 6),
                     (r0 + 50, s + w / 2 + 6), (r0, s + w / 2 + 6),
                     (r0, s + w / 2), (r0 + 40, s + w / 2), (r0 + 40, s - w / 2),
                     (r0, s - w / 2)], f"Stage {stage} bleed manifold", STEEL)
        # The outlet starts inside the 10 mm top wall so no faces coincide.
        outlet = cylinder(22, 90, (0, r0 + 44, -s), (0, 1, 0))
        bore = cylinder(17, 110, (0, r0 + 30, -s), (0, 1, 0))
        flange = cylinder(34, 8, (0, r0 + 126, -s), (0, 1, 0))
        turn_to = {8: 30, 9: 150, 13: 60}[stage]
        manifold = duct.fuse(outlet.fuse(flange).rotate(bd.Axis.Z, turn_to))
        manifold = manifold.cut(bore.rotate(bd.Axis.Z, turn_to))
        parts.append(metal(manifold.clean(), f"Stage {stage} bleed manifold", STEEL))
    return parts


def vsv_actuation():
    """Two master levers pivoting near stage 10, one per side, each driven by a
    fuel-hydraulic actuator, with a link to every actuation ring [N, Fig 2-25].
    Static pose; lever geometry and link positions are illustrative."""
    from .compressor import vane_lever
    rings = []
    for row in range(VARIABLE_ROWS):
        g = stator_geometry(row)
        _, ring_r, ring_s = vane_lever(g, row)
        rings.append((ring_r + 6, ring_s))
    pivot_s = ROTOR_S[9]
    pivot_r = rotor_geometry(10)["rt"] + 90
    front_r = rings[0][0] + 40
    parts = []
    # The levers sit 20 degrees above the right split flange and below the left.
    for side, name in ((1, "right"), (-1, "left")):
        def lever_r(s):
            t = (s - rings[0][1]) / (pivot_s - rings[0][1])
            return front_r + (pivot_r - front_r) * t
        pts = [(rings[0][1] - 20, lever_r(rings[0][1] - 20)), (pivot_s + 15, lever_r(pivot_s + 15))]
        (s0, r0), (s1, r1) = pts
        bar = bd.Wire.make_polygon([(side * r0, -8, -s0), (side * r1, -8, -s1),
                                    (side * (r1 + 22), -8, -s1), (side * (r0 + 22), -8, -s0)], close=True)
        lever = bd.extrude(bd.Face(bar), amount=16, dir=(0, 1, 0))
        parts.append(metal(lever, f"VSV master lever {name}", STEEL))
        bracket = box(-12, 12, -20, 20, -pivot_s - 15, -pivot_s + 15)
        bracket = bracket.moved(bd.Location((side * (pivot_r - 40), 0, 0)))
        bracket = bracket.fuse(cylinder(10, 44, (side * pivot_r, -22, -pivot_s), (0, 1, 0)))
        parts.append(metal(bracket, f"VSV master lever pivot {name}", STEEL))
        links = []
        for rr, ss in rings:
            lr = lever_r(ss)
            links.append(cylinder(4.5, lr - rr + 4, (side * (rr - 2), 0, -ss), (side, 0, 0)))
            links.append(cylinder(8, 12, (side * (lr + 2), -6, -ss), (0, 1, 0)))
        comp = bd.Compound(children=links, label=f"VSV ring links {name}")
        comp.color = bd.Color(*BRONZE)
        parts.append(comp)
        # Actuator body along the casing, rod to the lever ahead of the pivot.
        a_s = ROTOR_S[5]
        a_r = lever_r(a_s) + 70
        body = cylinder(32, 260, (side * a_r, 0, -(a_s + 40)), (0, 0, -1))
        cap = cylinder(38, 18, (side * a_r, 0, -(a_s + 40)), (0, 0, -1))
        clevis = cylinder(14, 30, (side * a_r, -15, -(a_s + 300)), (0, 1, 0))
        parts.append(metal(body.fuse(cap, clevis), f"VSV actuator {name}", ALUMINIUM))
        rod_end = (side * (lever_r(a_s - 30) + 22), 0, -(a_s - 30))
        rod = cylinder(9, a_r - lever_r(a_s - 30) - 22 + 1, rod_end, (side, 0, 0))
        stem = cylinder(9, 72, (side * a_r, 0, -(a_s - 30)), (0, 0, -1))
        parts.append(metal(rod.fuse(stem, cylinder(12, 20, (side * a_r, -10, -(a_s - 30)), (0, 1, 0))),
                           f"VSV actuator rod {name}", DARK))
    out = []
    for part in parts:
        moved = part.rotate(bd.Axis.Z, 20)
        moved.label, moved.color = part.label, part.color
        out.append(moved)
    return out
