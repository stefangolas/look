"""T700-GE-701D display model. Internal dimensions are illustrative millimetres."""
from cadgen import build123d as bd

from lib.compressor import axial_row, impeller
from lib.diffuser import diffuser
from lib.intake import intake
from lib.params import BORE, NICKEL, STEEL, TITANIUM, group, turn


# Axial center, hub radius, blade tip radius. Flow is toward decreasing Z.
ROTOR_SEATS = (
    (106, 9.1, 27.8),
    (89, 9.3, 27.4),
    (72, 9.5, 27.0),
    (55, 10.0, 25.5),
    (38, 10.4, 24.0),
)


def compressor_module():
    parts = intake(z_offset=34, cutaway=False)
    carrier = [(29.2, 129), (29.2, 119)]
    for i, (z, hub, tip) in enumerate(ROTOR_SEATS):
        upstream = 118.7 if i == 0 else z + 5
        downstream = 27 if i == 4 else z - 4.6
        parts.append(
            axial_row(
                z,
                7.8 - i * 0.25,
                15 + 2 * i,
                False,
                f"Axial blisk {i+1}",
                TITANIUM,
                seat=(hub, tip),
                hub_ends=(upstream, downstream),
            )
        )
        carrier.extend([(tip + 0.5, z + 4.5), (tip + 0.5, z - 4.5)])
        if i + 1 < len(ROTOR_SEATS):
            next_z, next_hub, next_tip = ROTOR_SEATS[i + 1]
            mid = (z + next_z) / 2
            seat = ((hub + next_hub) / 2, (tip + next_tip) / 2)
            parts.append(
                axial_row(
                    mid,
                    5.7,
                    17 + 2 * i,
                    True,
                    f"Interstage stator {i+1}",
                    NICKEL,
                    seat=seat,
                    cutaway=False,
                )
            )
            carrier.extend([(seat[1] + 1.2, mid + 3.9), (seat[1] + 1.2, mid - 3.9)])

    carrier.append((24, 28))
    parts.extend(
        [
            impeller(),
            turn(
                [(1.6, -5), (BORE, -5), (BORE, 128), (1.6, 128)],
                "Compressor tie shaft",
                STEEL,
            ),
            turn(
                carrier + [(r + 1, z) for r, z in reversed(carrier)],
                "Compressor stator carrier",
                STEEL,
            ),
        ]
    )
    parts.extend(diffuser())
    # Place the complete assembly horizontally with the inlet toward +X.
    display = bd.Plane(origin=(0, 0, 0), x_dir=(0, -1, 1), z_dir=(1, 0, 0))
    return group(
        [part.moved(display.location) for part in parts],
        "T700-GE-701D illustrative cold section",
    )
