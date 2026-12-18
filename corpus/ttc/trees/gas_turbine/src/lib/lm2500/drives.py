"""Accessory drive and power output.

The transfer gearbox hangs under the compressor front frame and takes the
radial shaft from strut No. 3. Its aft face carries the fuel pump, main fuel
control, pneumatic starter, lube and scavenge pump and the gas generator speed
pickup; the air/oil separator is on its front [N, Fig 2-35]. A high-speed
flexible coupling shaft takes power from the PT adapter [N, Fig 2-39].
Accessory envelopes and positions are illustrative.
"""
from cadgen import build123d as bd

from .common import ALUMINIUM, DARK, STEEL, box, cylinder, metal, rect, turn
from .stations import COUPLING_FLANGE

GEARBOX = (0.72, 0.74, 0.70)
S_FRONT, S_AFT = 90.0, 500.0
Y_TOP, Y_SPLIT, Y_BOTTOM = -700.0, -790.0, -880.0
HALF_WIDTH = 240.0


def transfer_gearbox():
    upper = box(-HALF_WIDTH, HALF_WIDTH, Y_SPLIT, Y_TOP, -S_AFT, -S_FRONT)
    lower = box(-HALF_WIDTH + 10, HALF_WIDTH - 10, Y_BOTTOM, Y_SPLIT, -S_AFT + 10, -S_FRONT - 10)
    flange = box(-HALF_WIDTH - 14, HALF_WIDTH + 14, Y_SPLIT - 8, Y_SPLIT + 8, -S_AFT - 14, -S_FRONT + 14)
    parts = [metal(upper.fuse(flange.cut(box(-HALF_WIDTH + 1, HALF_WIDTH - 1, Y_SPLIT - 9, Y_SPLIT,
                                              -S_AFT + 1, -S_FRONT - 1))).clean(),
                   "Transfer gearbox upper housing", GEARBOX),
             metal(lower, "Transfer gearbox lower housing", GEARBOX)]
    # Radial drive shaft housing from the frame to the gearbox input.
    tube = cylinder(34, -Y_TOP - 470.0, (0, -470.0, -276.0), (0, -1, 0))
    tube = tube.cut(cylinder(26, 260.0, (0, -460.0, -276.0), (0, -1, 0)))
    parts.append(metal(tube, "Radial drive shaft housing", ALUMINIUM))
    return parts


def _pad_unit(name, radius, length, x, y, color, aft=True, cap=None):
    s0 = S_AFT if aft else S_FRONT
    direction = (0, 0, -1) if aft else (0, 0, 1)
    z0 = -s0
    pad = cylinder(radius + 14, 12, (x, y, z0), direction)
    body = cylinder(radius, length, (x, y, z0 + (-12 if aft else 12)), direction)
    parts = [pad, body]
    if cap:
        zc = z0 + (-(12 + length) if aft else 12 + length)
        parts.append(cylinder(radius * cap, 40, (x, y, zc), direction))
    return metal(parts[0].fuse(*parts[1:]).clean(), name, color)


def accessories():
    parts = [
        _pad_unit("Pneumatic starter", 105.0, 260.0, -120.0, -800.0, DARK, cap=0.6),
        _pad_unit("Fuel pump", 70.0, 160.0, 80.0, -760.0, ALUMINIUM),
        _pad_unit("Lube and scavenge pump", 78.0, 230.0, 175.0, -830.0, ALUMINIUM),
        _pad_unit("Gas generator speed pickup", 16.0, 60.0, 10.0, -860.0, STEEL),
        _pad_unit("Air/oil separator", 90.0, 140.0, 60.0, -790.0, ALUMINIUM, aft=False),
    ]
    mfc = box(40.0, 200.0, -700.0, -600.0, -(S_AFT + 12 + 160), -(S_AFT + 12 + 10))
    parts.append(metal(mfc, "Main fuel control", ALUMINIUM))
    pad = cylinder(40, 12, (HALF_WIDTH, -840.0, -300.0), (1, 0, 0))
    parts.append(metal(pad, "Manual drive pad", STEEL))
    return parts


def coupling():
    """High-speed flexible coupling shaft with diaphragm packs at both ends."""
    s0, s1 = 4460.0, COUPLING_FLANGE
    tube = turn(rect(95.0, 110.0, s0 + 40, s1 - 40), "High-speed flexible coupling shaft", STEEL)
    packs = []
    for a in (s0, s1 - 40):
        for k in range(4):
            packs.append(turn(rect(105.0, 225.0, a + 8 + 6 * k, a + 10 + 6 * k), "diaphragm", STEEL))
        packs.append(turn(rect(95.0, 230.0, a, a + 8), "flange", STEEL))
        packs.append(turn(rect(95.0, 230.0, a + 32, a + 40), "flange", STEEL))
        packs.append(turn(rect(95.0, 110.0, a + 8, a + 32), "hub", STEEL))
    shaft = tube.fuse(*packs).clean()
    return [metal(shaft, "High-speed flexible coupling shaft", STEEL)]
