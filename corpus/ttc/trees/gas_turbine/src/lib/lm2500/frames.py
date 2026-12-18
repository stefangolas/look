"""Inlet, the four structural frames, their sumps and bearings, and mounts.

Strut counts, sump contents and the 6 o'clock radial-drive strut are sourced
(LM2500.md); frame profiles are illustrative and fitted to the flow path.
"""
from math import cos, pi, radians, sin

from cadgen import build123d as bd

from .common import (ALUMINIUM, DARK, INCONEL, NICKEL, STEEL, bearing, cylinder,
                     metal, nozzle_segment, rect, ring, strut, turn)
from .compressor import rotor_geometry, stator_geometry
from .stations import (BELLMOUTH_LIP, CFF_AFT, CRF_AFT, CRF_FRONT, HPT,
                       PT_STAGES, TMF_AFT, TMF_FRONT, TRF_AFT, TRF_FRONT)

STEEL_17_4 = (0.52, 0.55, 0.58)
CAST = (0.40, 0.43, 0.46)

# Front frame flow path: outer and inner walls from the bellmouth throat to the IGV.
CFF_OUTER = [(430.0, 0.0), (418.0, 200.0), (395.0, 420.0), (372.0, 560.0)]
CFF_INNER = [(150.0, 0.0), (160.0, 200.0), (172.0, 420.0), (182.0, 560.0)]


def offset(points, t):
    return [(r + t, s) for r, s in points]


def inlet():
    """Bellmouth with rolled lip, bulletnose and water-wash manifold [N, Fig 2-21].
    Throat radius meets the front frame; lip radius and length are illustrative."""
    inner, outer = [], []
    for i in range(25):
        th = (pi / 2) * i / 24
        r, st = 430.0 + 310.0 * (1 - cos(th)), -14.0 - 600.0 * sin(th)
        nr, ns = 600.0 * cos(th), 310.0 * sin(th)
        n = (nr * nr + ns * ns) ** 0.5
        inner.append((r, st))
        outer.append((r + 6 * nr / n, st + 6 * ns / n))
    bell = turn(inner + outer[::-1], "Inlet bellmouth", ALUMINIUM)
    nose = []
    for i in range(21):
        t = i / 20
        nose.append((150.0 * (1 - (1 - t) ** 2) ** 0.5, -560.0 + 546.0 * t))
    hollow = [(r - 6, st) for r, st in reversed(nose) if r > 12]
    bullet = turn(nose + hollow + [(0.0, hollow[-1][1])], "Inlet bulletnose", ALUMINIUM)
    th = [2 * pi * k / 12 for k in range(12)]
    wash = turn([(690 + 9 * cos(a), -330 + 9 * sin(a)) for a in th], "Water-wash manifold", STEEL)
    return [bell, bullet, wash]


def front_frame():
    """Compressor front frame, 17-4PH: five struts, strut No. 3 at 6 o'clock
    housing the radial drive shaft; A sump with No. 3 bearing [N]."""
    from .casing import FRONT_RABBET, case_front_station
    s_a = case_front_station()
    parts = []
    path = CFF_OUTER[:-1] + [(369.0, s_a)]
    case = (path + [(FRONT_RABBET, s_a), (FRONT_RABBET, s_a - 14), (path[-2][0] + 22, s_a - 14)]
            + [(r + 22, st) for r, st in reversed(path[1:-1])]
            + [(452.0, 14.0), (470.0, 14.0), (470.0, 0.0)])
    shell = turn(case, "Compressor front frame outer casing", STEEL_17_4)
    # Pass-through for the radial drive shaft at strut No. 3.
    shell = shell.cut(cylinder(26, 200, (0, -360.0, -276.0), (0, -1, 0)))
    parts.append(metal(shell, "Compressor front frame outer casing", STEEL_17_4))
    hub = (CFF_INNER[:-1] + [(182.0, s_a), (150.0, s_a), (150.0, 395.0), (128.0, 330.0),
                             (128.0, 30.0), (144.0, 0.0)])
    parts.append(turn(hub, "Compressor front frame hub", STEEL_17_4))
    for k in range(5):
        angle = 270.0 + 72.0 * k
        # Strut No. 3 sits at 6 o'clock [N]; the others are numbered on round.
        number = (3, 4, 5, 1, 2)[k]
        thick = 0.22 if number == 3 else 0.12
        body = strut(140.0, 440.0, 300.0, 330.0, thick, f"CFF strut {number}", STEEL_17_4)
        if number == 3:
            body = body.cut(cylinder(24, 320, (130.0, 0, -276.0), (1, 0, 0)))
        parts.append(metal(body.rotate(bd.Axis.Z, angle), f"CFF strut {number}", STEEL_17_4))
    # A sump: No. 3 bearing on the front stub shaft.
    parts += bearing("No. 3 bearing", 99.0, 150.0, 420.0, 38.0, "ball", 22)
    parts += inlet_gearbox()
    return parts


def inlet_gearbox():
    """Bevel set in the CFF hub driving the radial shaft down strut No. 3."""
    # The hollow drive gear shaft is splined inside the compressor front shaft.
    drive = turn([(60.0, 250.0), (95.0, 250.0), (95.0, 262.0), (118.0, 262.0), (96.0, 290.0),
                  (88.0, 290.0), (88.0, 345.0), (60.0, 345.0)],
                 "Inlet gearbox drive bevel gear", STEEL)
    pinion = turn([(0.0, 0.0), (30.0, 0.0), (42.0, 22.0), (0.0, 22.0)], "Inlet gearbox pinion", STEEL)
    frame = bd.Plane(origin=(0, -140.0, -276.0), x_dir=(1, 0, 0), z_dir=(0, 1, 0))
    pinion = metal(pinion.moved(frame.location), "Inlet gearbox pinion", STEEL)
    radial = cylinder(16, 600.0, (0, -140.0, -276.0), (0, -1, 0), "Radial drive shaft", STEEL)
    housing = cylinder(23, 30, (0, -124.0, -276.0), (0, -1, 0))
    housing = metal(housing.cut(cylinder(18, 40, (0, -119.0, -276.0), (0, -1, 0))),
                    "Inlet gearbox housing", ALUMINIUM)
    return [drive, pinion, radial, housing]


def rear_frame():
    """Compressor rear frame (IN718): diffuser, ten struts, B sump (4B, 4R) [N]."""
    from .casing import AFT_RABBET, case_aft_station
    g16 = stator_geometry(16)
    s0 = g16["s"] + g16["w"] / 2 + 1
    s_c = case_aft_station()
    parts = []
    # Diffuser walls from the OGV exit toward the combustor cowl.
    outer_wall = [(g16["rt"] + 2, s0), (350.0, 1820.0), (372.0, 1900.0), (392.0, 1990.0)]
    inner_wall = [(g16["rh"] - 2, s0), (300.0, 1820.0), (290.0, 1900.0), (272.0, 1990.0)]
    parts.append(turn(outer_wall + offset(outer_wall[::-1], 8), "CRF diffuser outer wall", INCONEL))
    parts.append(turn(offset(inner_wall, -8) + inner_wall[::-1], "CRF diffuser inner wall", INCONEL))
    case = [(350.0, s_c), (AFT_RABBET + 45, s_c), (AFT_RABBET + 45, s_c + 14),
            (380.0, s_c + 14), (520.0, 1840.0), (520.0, CRF_AFT - 14), (560.0, CRF_AFT - 14),
            (560.0, CRF_AFT), (506.0, CRF_AFT), (506.0, 1846.0), (362.0, s_c + 26), (350.0, s_c + 26)]
    from .combustor import case_ports
    shell = turn(case, "Compressor rear frame outer case", INCONEL)
    parts.append(metal(shell.cut(*case_ports()), "Compressor rear frame outer case", INCONEL))
    for k in range(10):
        body = strut(258.0, 510.0, 1880.0, 120.0, 0.18, f"CRF strut {k + 1}", INCONEL)
        parts.append(metal(body.rotate(bd.Axis.Z, 90.0 + 36.0 * k), f"CRF strut {k + 1}", INCONEL))
    hub = [(150.0, 1820.0), (264.0, 1880.0), (264.0, 1990.0), (256.0, 1990.0), (256.0, 1890.0),
           (150.0, 1840.0), (150.0, 1990.0), (138.0, 1990.0), (138.0, 1820.0)]
    parts.append(turn(hub, "CRF hub and B sump housing", INCONEL))
    parts += bearing("No. 4B bearing", 107.0, 138.0, 1870.0, 26.0, "ball", 24)
    parts += bearing("No. 4R bearing", 107.0, 138.0, 1935.0, 26.0, "roller", 28)
    return parts


def mid_frame():
    """Turbine mid frame: one-piece casting, eight struts across the transition
    duct, C sump (No. 5 and No. 6 bearings), and the PT stage 1 nozzle of 14
    six-vane segments [N, Fig 2-34, 2-35]."""
    r2 = HPT["r2"]
    n1 = PT_STAGES[0]["nozzle"]
    s0, s1 = TMF_FRONT, TMF_AFT
    outer_path = [(r2["tip"] + 2, s0), (470.0, s0 + 60), (560.0, s0 + 170), (n1["tip"] + 8, n1["s"] - 40)]
    inner_path = [(r2["hub"] - 2, s0), (365.0, s0 + 60), (420.0, s0 + 170), (n1["hub"] - 8, n1["s"] - 40)]
    parts = [
        turn(outer_path + offset(outer_path[::-1], 6), "TMF outer flow path liner", NICKEL),
        turn(offset(inner_path, -6) + inner_path[::-1], "TMF inner flow path liner", NICKEL),
    ]
    case = [(470.0, s0 - 20), (500.0, s0 - 20), (500.0, s0), (488.0, s0), (680.0, s1 - 20),
            (690.0, s1 - 20), (720.0, s1 - 20), (720.0, s1), (668.0, s1), (476.0, s0 + 10), (470.0, s0 + 10)]
    parts.append(turn(case, "Turbine mid frame case", CAST))
    for k in range(8):
        body = strut(200.0, 585.0, s0 + 150, 150.0, 0.22, f"TMF strut {k + 1}", CAST)
        parts.append(metal(body.rotate(bd.Axis.Z, 22.5 + 45.0 * k), f"TMF strut {k + 1}", CAST))
    hub = [(160.0, s0 + 40), (220.0, s0 + 40), (220.0, s1 - 40), (160.0, s1 - 40)]
    parts.append(turn(hub, "TMF hub and C sump housing", CAST))
    parts += bearing("No. 5 bearing", 128.0, 160.0, s0 + 80, 28.0, "roller", 26)
    parts += bearing("No. 6 bearing", 128.0, 160.0, s1 - 80, 28.0, "roller", 26)
    seg = nozzle_segment("PT stage 1 nozzle segment", n1["s"], n1["hub"], n1["tip"], n1["axial"],
                         6, 14, 32.0, -0.16, 0.12, NICKEL)
    parts.append(ring(seg, 14, "PT stage 1 nozzle (14 x 6 vanes)"))
    return parts


def turbine_rear_frame():
    """Power turbine rear frame: eight equally spaced radial struts, one-piece
    cast-steel hub, D sump with 7B and 7R [N, Fig 2-39]."""
    last = PT_STAGES[-1]["rotor"]
    s0, s1 = TRF_FRONT, TRF_AFT
    outer_path = [(last["tip"] + 4, s0), (840.0, s1)]
    inner_path = [(last["hub"] - 4, s0), (440.0, s1)]
    parts = [
        turn(outer_path + offset(outer_path[::-1], 10), "TRF outer flow path", CAST),
        turn(offset(inner_path, -10) + inner_path[::-1], "TRF inner flow path", CAST),
    ]
    case = [(last["tip"] + 14, s0), (last["tip"] + 60, s0), (last["tip"] + 60, s0 + 16),
            (last["tip"] + 30, s0 + 16), (870.0, s1 - 16), (900.0, s1 - 16), (900.0, s1),
            (850.0, s1)]
    parts.append(turn(case, "TRF outer case", CAST))
    for k in range(8):
        body = strut(300.0, 845.0, (s0 + s1) / 2, 260.0, 0.16, f"TRF strut {k + 1}", CAST)
        parts.append(metal(body.rotate(bd.Axis.Z, 45.0 * k), f"TRF strut {k + 1}", CAST))
    hub = [(170.0, s0 + 30), (300.0, s0 + 30), (300.0, s1 - 10), (170.0, s1 - 10)]
    parts.append(turn(hub, "TRF hub and D sump housing", CAST))
    parts += bearing("No. 7B bearing", 130.0, 170.0, s0 + 110, 32.0, "ball", 22)
    parts += bearing("No. 7R bearing", 130.0, 170.0, s1 - 90, 32.0, "roller", 28)
    return parts


def mounts():
    """Front mount trunnions on the CFF and rear mount pads on the TRF.
    Positions and shapes are illustrative."""
    parts = []
    for side, name in ((1, "right"), (-1, "left")):
        parts.append(cylinder(45, 120, (side * 468.0, 0, -300.0), (side, 0, 0),
                              f"Front mount trunnion {name}", STEEL))
        pad = cylinder(60, 70, (side * 895.0, 0, -(TRF_AFT - 120)), (side, 0, 0),
                       f"Rear mount pad {name}", STEEL)
        parts.append(pad)
    return parts
