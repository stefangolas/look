"""Concept cutaway, millimetres. Positive Z looks into the inlet."""
from bisect import bisect_right
from math import cos, sin, tau
from cadgen import build123d as bd

Z_INTAKE, Z_IGV = 105.0, 90.0
Z_AXIAL = (72.0, 55.0, 38.0)
Z_IMPELLER, Z_DIFFUSER = 28.0, -4.5
Z_COMBUSTOR, Z_NGV, Z_POWER, Z_EXHAUST = -38.0, -69.0, -90.0, -116.0
BORE = 4.0
# Straight axial blade seats have constant radius over each blade chord.
STATIONS = [
    (28, 10, 23.5),
    (34, 10.4, 24),
    (42, 10.4, 24),
    (51, 10, 25.5),
    (59, 10, 25.5),
    (68, 9.5, 27),
    (76, 9.5, 27),
    (86, 9, 28),
    (94, 9, 28),
    (105, 6, 32),
]
FLANGE_PLANES = (95.0, 30.0, -5.0, -66.0, -106.0)
BOLT_CIRCLES = ((95.0, 32.0, 12), (-5.0, 43.0, 16), (-66.0, 37.0, 12))
TITANIUM = (0.62, 0.67, 0.72)
STEEL = (0.43, 0.49, 0.55)
ALUMINIUM = (0.77, 0.80, 0.81)
NICKEL = (0.64, 0.57, 0.44)
BRONZE = (0.65, 0.44, 0.25)


def gas_path(z):
    k = max(0, min(len(STATIONS) - 2, bisect_right([p[0] for p in STATIONS], z) - 1))
    a, b = STATIONS[k : k + 2]
    t = max(0.0, min(1.0, (z - a[0]) / (b[0] - a[0])))
    return tuple(a[i] + t * (b[i] - a[i]) for i in (1, 2))


def metal(shape, label, color):
    shape.label = label
    shape.color = bd.Color(*color)
    return shape


def turn(profile, label, color, angle=360):
    wire = bd.Wire.make_polygon([(r, 0, z) for r, z in profile])
    return metal(
        bd.revolve(bd.Face(wire), axis=bd.Axis.Z, revolution_arc=angle), label, color
    )


def group(children, label):
    return bd.Compound(children=children, label=label)


def bolt_circle(radius, count, z):
    return [
        (radius * cos(tau * i / count), radius * sin(tau * i / count), z)
        for i in range(count)
    ]
