"""Annular combustor: cowl, dome with 30 swirl cups, film-cooled inner and
outer liners, 30 fuel nozzles with manifold, two igniters and ten mounting
pins [N, Fig 2-26, 2-27]. Dome height, burning length and nozzle spacing are
CF6-50 proxy values (stations.py); hole sizes and stations are illustrative."""
from math import cos, pi, radians, sin

from cadgen import build123d as bd

from .common import (BRONZE, NICKEL, STEEL, cylinder, metal, rect, ring, turn)
from .stations import (COMBUSTOR_EXIT, DOME_INNER, DOME_OUTER, DOME_STATION, HPT,
                       NOZZLES)

HASTELLOY = (0.66, 0.60, 0.52)
DOME_R = (DOME_INNER + DOME_OUTER) / 2
CUP_R = 24.0
STEM_S = 2010.0            # nozzle stems pass ahead of the cowl
CASE_IN, CASE_OUT = 506.0, 520.0
IGNITER_ANGLES = (210.0, 330.0)   # illustrative
PIN_S = 2070.0


def _ring_stations(r0, r1, s0, s1, rings):
    return [(r0 + (r1 - r0) * k / rings, s0 + (s1 - s0) * k / rings) for k in range(rings + 1)]


def liners():
    n1 = HPT["n1"]
    outer_pts = _ring_stations(DOME_OUTER, n1["tip"] - 2, DOME_STATION, COMBUSTOR_EXIT, 7)
    inner_pts = _ring_stations(DOME_INNER, n1["hub"] + 2, DOME_STATION, COMBUSTOR_EXIT, 7)
    outer = turn([(r, s) for r, s in outer_pts] + [(r + 3, s) for r, s in reversed(outer_pts)],
                 "Combustor outer liner", HASTELLOY)
    inner = turn([(r - 3, s) for r, s in inner_pts] + [(r, s) for r, s in reversed(inner_pts)],
                 "Combustor inner liner", HASTELLOY)
    # Film-cooling ring lips: a short overhang at each machined ring joint.
    lips_o, lips_i = [], []
    for (r, s) in outer_pts[1:-1]:
        lips_o.append(turn([(r - 2.5, s - 1), (r, s - 1), (r, s + 14), (r - 2.5, s + 12)],
                           "Combustor outer liner", HASTELLOY))
    for (r, s) in inner_pts[1:-1]:
        lips_i.append(turn([(r, s - 1), (r + 2.5, s - 1), (r + 2.5, s + 12), (r, s + 14)],
                           "Combustor inner liner", HASTELLOY))
    outer = outer.fuse(*lips_o)
    inner = inner.fuse(*lips_i)
    holes_o, holes_i = [], []
    for row, (s, dia) in enumerate(((DOME_STATION + 90, 22.0), (DOME_STATION + 200, 28.0))):
        for k in range(NOZZLES):
            a = 360.0 * (k + 0.5 * row) / NOZZLES
            ro = DOME_OUTER + (n1["tip"] - DOME_OUTER) * (s - DOME_STATION) / (COMBUSTOR_EXIT - DOME_STATION)
            ri = DOME_INNER + (n1["hub"] - DOME_INNER) * (s - DOME_STATION) / (COMBUSTOR_EXIT - DOME_STATION)
            holes_o.append(cylinder(dia / 2, 30, (ro - 12, 0, -s), (1, 0, 0)).rotate(bd.Axis.Z, a))
            holes_i.append(cylinder(dia / 2, 30, (ri + 12, 0, -s), (-1, 0, 0)).rotate(bd.Axis.Z, a))
    return [metal(outer.cut(*holes_o).clean(), "Combustor outer liner", HASTELLOY),
            metal(inner.cut(*holes_i).clean(), "Combustor inner liner", HASTELLOY)]


def dome_and_cowl():
    dome = turn(rect(DOME_INNER - 3, DOME_OUTER + 3, DOME_STATION - 4, DOME_STATION),
                "Combustor dome", HASTELLOY)
    ports = [cylinder(CUP_R + 1, 12, (DOME_R, 0, -(DOME_STATION - 8)), (0, 0, -1))
             .rotate(bd.Axis.Z, 360.0 * k / NOZZLES) for k in range(NOZZLES)]
    dome = metal(dome.cut(*ports), "Combustor dome", HASTELLOY)
    s0 = DOME_STATION - 100
    cowl = turn([(DOME_OUTER + 3, DOME_STATION - 4), (DOME_OUTER + 10, s0 + 30), (DOME_OUTER, s0),
                 (DOME_OUTER - 3, s0 + 2), (DOME_OUTER + 6, s0 + 30), (DOME_OUTER, DOME_STATION - 4)],
                "Combustor outer cowl", HASTELLOY)
    cowl_i = turn([(DOME_INNER - 3, DOME_STATION - 4), (DOME_INNER - 10, s0 + 30), (DOME_INNER, s0),
                   (DOME_INNER + 3, s0 + 2), (DOME_INNER - 6, s0 + 30), (DOME_INNER, DOME_STATION - 4)],
                  "Combustor inner cowl", HASTELLOY)
    # Forty box sections tie the cowl lips [N, Fig 2-27].
    rib = cylinder(3.0, DOME_OUTER - DOME_INNER - 14, (DOME_INNER + 7, 0, -(s0 + 24)), (1, 0, 0))
    ribs = ring(metal(rib, "Cowl box section", HASTELLOY), 40, "Combustor cowl box sections")
    return [dome, cowl, cowl_i, ribs]


def swirl_cup():
    """Swirl cup: ferrule around the nozzle tip, slotted primary swirler,
    venturi, sleeve through the dome port and a splash flare."""
    sleeve = turn([(CUP_R - 3, -18), (CUP_R, -18), (CUP_R, 4), (CUP_R + 6, 8),
                   (CUP_R + 5, 9), (CUP_R - 3, 4)], "Swirl cup", NICKEL)
    ferrule = turn(rect(13.0, 16.0, -18, -6), "Swirl cup", NICKEL)
    venturi = turn([(15.0, -6), (16.5, -6), (CUP_R - 2.5, 3), (CUP_R - 4, 3)], "Swirl cup", NICKEL)
    swirler = turn(rect(16.0, CUP_R - 3, -18, -12), "Swirl cup", NICKEL)
    # Axial swirler: twelve passages through the swirler ring's depth, on its
    # mid radius, tilted 45 degrees from axial toward the tangent so the air
    # leaves swirling. Each is long enough to break through both faces.
    # Stations map to z = -s, so the ring (stations -18..-12) spans z 12..18.
    r_mid, z_mid, tilt = (16.0 + CUP_R - 3) / 2, 15.0, radians(45.0)
    slots = []
    for k in range(12):
        a = radians(30 * k)
        tangent = (-sin(a), cos(a), 0.0)
        axis = (sin(tilt) * tangent[0], sin(tilt) * tangent[1], cos(tilt))
        length = 16.0
        centre = (r_mid * cos(a), r_mid * sin(a), z_mid)
        start = tuple(c - axis[i] * length / 2 for i, c in enumerate(centre))
        slots.append(cylinder(1.8, length, start, axis))
    cup = sleeve.fuse(ferrule, venturi, swirler.cut(*slots)).clean()
    cup = cup.moved(bd.Location((DOME_R, 0, -(DOME_STATION - 4))))
    return ring(metal(cup, "Swirl cup", NICKEL), NOZZLES, "Combustor swirl cups (30)")


def fuel_nozzle():
    """Duplex fuel nozzle: case flange and fitting, radial stem, elbow and an
    axial tip seated in the swirl cup."""
    flange = cylinder(30, 12, (CASE_OUT, 0, -STEM_S), (1, 0, 0))
    fitting = cylinder(12, 36, (CASE_OUT + 12, 0, -STEM_S), (1, 0, 0))
    stem = cylinder(11, CASE_OUT - DOME_R + 4, (CASE_OUT + 2, 0, -STEM_S), (-1, 0, 0))
    elbow = bd.Solid.make_sphere(13).moved(bd.Location((DOME_R, 0, -STEM_S)))
    tip_len = DOME_STATION - 22 - STEM_S
    barrel = cylinder(12, tip_len, (DOME_R, 0, -STEM_S), (0, 0, -1))
    tip = turn([(0, DOME_STATION - 22), (12, DOME_STATION - 22), (8, DOME_STATION - 10),
                (0, DOME_STATION - 10)], "Fuel nozzle", BRONZE).moved(bd.Location((DOME_R, 0, 0)))
    pigtail = cylinder(5, 50, (CASE_OUT + 46, 0, -STEM_S), (1, 0, 0))
    body = flange.fuse(fitting, stem, elbow, barrel, tip, pigtail).clean()
    return ring(metal(body, "Fuel nozzle", BRONZE), NOZZLES, "Fuel nozzles (30 duplex)")


def fuel_manifold():
    th = [2 * pi * k / 12 for k in range(12)]
    return turn([(CASE_OUT + 100 + 10 * cos(a), STEM_S + 10 * sin(a)) for a in th],
                "Fuel manifold", STEEL)


def igniters():
    parts = []
    s = DOME_STATION + 70
    r_liner = DOME_OUTER + (HPT["n1"]["tip"] - DOME_OUTER) * 70 / (COMBUSTOR_EXIT - DOME_STATION)
    for k, a in enumerate(IGNITER_ANGLES):
        body = cylinder(9, CASE_OUT + 80 - r_liner, (r_liner + 3.5, 0, -s), (1, 0, 0))
        boss = cylinder(20, 50, (CASE_OUT + 30, 0, -s), (1, 0, 0))
        part = body.fuse(boss).rotate(bd.Axis.Z, a)
        parts.append(metal(part, f"Spark igniter {k + 1}", STEEL))
    return parts


def mounting_pins():
    pin = cylinder(10, CASE_IN - DOME_OUTER, (DOME_OUTER + 4, 0, -PIN_S), (1, 0, 0))
    head = cylinder(18, 10, (CASE_OUT, 0, -PIN_S), (1, 0, 0))
    return ring(metal(pin.fuse(head), "Combustor mounting pin", STEEL), 10,
                "Combustor mounting pins (10)", phase=18.0)


def case_ports():
    """Holes in the CRF case for nozzles, igniters and mounting pins."""
    tools = [cylinder(12.5, 40, (CASE_IN - 10, 0, -STEM_S), (1, 0, 0)).rotate(bd.Axis.Z, 360.0 * k / NOZZLES)
             for k in range(NOZZLES)]
    s = DOME_STATION + 70
    tools += [cylinder(9.5, 60, (CASE_IN - 20, 0, -s), (1, 0, 0)).rotate(bd.Axis.Z, a)
              for a in IGNITER_ANGLES]
    tools += [cylinder(10.5, 40, (CASE_IN - 10, 0, -PIN_S), (1, 0, 0)).rotate(bd.Axis.Z, 18.0 + 36.0 * k)
              for k in range(10)]
    return tools


def combustor():
    return (liners() + dome_and_cowl() + [swirl_cup(), fuel_nozzle(), fuel_manifold()]
            + igniters() + [mounting_pins()])
