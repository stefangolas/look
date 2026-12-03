"""Rolled inlet lip, spinner and the two-ended inlet guide-vane row."""
from math import cos, pi, sin
from .params import ALUMINIUM, BORE, NICKEL, STEEL, Z_IGV, gas_path, turn
from .compressor import axial_row


def intake():
    tip = gas_path(Z_IGV)[1]
    # A meridional quarter ellipse accelerates the inlet into the IGV seat.
    lip = [
        (tip + 4 * (1 - cos(i * pi / 32)), 95 + 10 * sin(i * pi / 32))
        for i in range(17)
    ]
    outside = [(r + 1.1, z) for r, z in reversed(lip)]
    bell = turn(lip + outside, "Rolled bellmouth", ALUMINIUM)
    spinner = turn(
        [
            (BORE, 94),
            (9, 94),
            (8.6, 96),
            (7.5, 99),
            (5.8, 102),
            (3.5, 104),
            (0.6, 105.3),
            (0.6, 104),
            (BORE, 99),
        ],
        "Inlet spinner",
        STEEL,
    )
    return [
        bell,
        spinner,
        axial_row(Z_IGV, 8.4, 14, True, "Inlet guide vane ring", NICKEL),
    ]
