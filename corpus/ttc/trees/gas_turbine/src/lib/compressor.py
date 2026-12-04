"""Three axial rotor rows, two interstage stators and a radial-discharge impeller."""
from math import atan2, cos, pi, sin
from .params import BORE, STEEL, TITANIUM, NICKEL, Z_AXIAL, Z_DIFFUSER, gas_path, turn
from .blades import AXES, START, END, bladed_row, circle, cylinder, solve_blade, taper


def axial_row(z, chord, count, stator, label, color, *, seat=None, hub_ends=None, cutaway=True):
    rh, rt = gas_path(z) if seat is None else seat
    height = rt - rh
    vtip = (height + 2) / (height + 4)
    theta_sign = -1 if stator else 1

    def point(side, u, v):
        radius = rh - 2 + (height + 4) * v
        # Cambered sections rotate from root stagger to tip stagger.
        span = (radius - rh) / height
        local_chord = chord * (1.12 - 0.36 * span)
        lean = height * (0.12 * span + 0.23 * span * span)
        camber = theta_sign * (
            lean
            + local_chord * ((0.36 + 0.9 * span) * (u - 0.42) + 0.31 * 4 * u * (1 - u))
        )
        thickness = (0.055 + local_chord * 0.39 * u**0.5 * (1 - u) ** 2) * (
            1 - 0.25 * span
        )
        sweep = height * 0.16 * span**2
        return circle(
            radius,
            (camber + side * thickness) / radius,
            z + local_chord * (0.5 - u) - sweep,
        )

    stations = [START + (END - START) * i / 18 for i in range(19)]
    r = 0.58 if stator else 0.74
    law = taper(r, 0.38, 0.28)

    def seed(side, tip):
        radius = rt if tip else rh
        v = (radius - rh + 2 + (-r if tip else r)) / (height + 4)
        p = point(side, START, v)
        return [atan2(p[1], p[0]) + side * r / radius, p[2], START, v, r]

    # The tip lies at the casing clearance for a rotor; stator surfaces extend
    # through both cylindrical seats for the C3 trim solves.
    def surface(side, u, v):
        return point(side, u, v if stator else v * vtip)

    def initial(side, tip):
        s = seed(side, tip)
        if not stator:
            s[3] /= vtip
        return s

    sides, corners = solve_blade(
        surface,
        cylinder(rh),
        cylinder(rt, False) if stator else None,
        initial,
        law,
        stations,
        False,
    )
    ends = {72.0: (84.7, 67.4), 55.0: (60.0, 50.7), 38.0: (43.0, 27.0)}
    return bladed_row(
        label,
        color,
        count,
        sides,
        corners,
        rt + 1.2 if stator else None,
        cutaway=cutaway,
        hub_ends=None if stator else hub_ends or ends.get(z),
    )


def impeller():
    hub = dict(
        kind="torus",
        center=[0, 0, 28],
        major_radius=38,
        minor_radius=28,
        outward_radial=False,
        **AXES,
    )

    def point(side, u, v):
        phi = pi + 0.06 + (pi / 2 - 0.08) * u
        height = 13.5 * (1 - u) + 7.2 * u + 1.2 * u * (1 - u)
        span = -3 + (height + 3) * v
        rho = 38 + (28 - span) * cos(phi)
        theta = (
            -0.72 * u * u
            - 0.18 * u
            - 0.34 * (1 - u) ** 2 * v
            + side * (0.72 - 0.24 * u - 0.18 * v) / max(rho, 6)
        )
        return circle(rho, theta, 28 + (28 - span) * sin(phi))

    def seed(side, tip):
        u = START
        phi = pi + 0.06 + (pi / 2 - 0.08) * u
        rho = 38 + 28 * cos(phi)
        return [
            -0.72 * u * u - 0.18 * u + side * (0.72 + 1.2) / rho,
            phi,
            u,
            4.2 / 16.5,
            1.2,
        ]

    stations = [START + (END - START) * i / 32 for i in range(33)]
    sides, corners = solve_blade(
        point, hub, None, seed, taper(1.2, 0.72, 0.40), stations, True
    )
    return bladed_row(
        "Backswept centrifugal impeller",
        TITANIUM,
        12,
        sides,
        corners,
        backplate=Z_DIFFUSER,
    )


def compressor():
    rows = []
    for i, z in enumerate(Z_AXIAL):
        rows.append(
            axial_row(
                z, 7.8 - i * 0.45, 15 + 2 * i, False, f"Axial blisk {i+1}", TITANIUM
            )
        )
        if i < 2:
            rows.append(
                axial_row(
                    (z + Z_AXIAL[i + 1]) / 2,
                    5.7,
                    17 + 2 * i,
                    True,
                    f"Interstage stator {i+1}",
                    NICKEL,
                )
            )
    rows.append(impeller())
    rows.append(
        turn(
            [(1.6, -5), (BORE, -5), (BORE, 94), (1.6, 94)],
            "Compressor tie shaft",
            STEEL,
        )
    )
    # The open half of the split barrel exposes the rotating rows. Seats
    # meet the outside of each fixed vane ring; rotor tips have clearance.
    seats = [
        (29.2, 95),
        (29.2, 85),
        (27.5, 77),
        (27.5, 67.1),
        (27.45, 66.9),
        (27.45, 60),
        (26.0, 59),
        (26.0, 51),
        (25.95, 50),
        (25.95, 43),
        (24.5, 42),
        (24.5, 32),
        (24.0, 28),
    ]
    rows.append(
        turn(
            seats + [(r + 1.0, z) for r, z in reversed(seats)],
            "Split compressor stator carrier",
            STEEL,
            180,
        )
    )
    return rows
