"""Illustrative annular diffuser for the 701D corpus model, in model millimetres."""
from math import tau

from .blades import Boundary, circle
from .params import NICKEL, STEEL, turn


# Paired (radius, axial station) points on the inner and outer passage walls.
# The first station surrounds the impeller rim; the last opens toward the combustor.
PASSAGE = (
    ((38.3, -0.4), (38.3, 7.6)),
    ((41.0, -0.4), (41.0, 7.6)),
    ((43.0, -1.0), (45.0, 7.1)),
    ((44.4, -2.4), (48.3, 5.4)),
    ((45.0, -4.6), (51.1, 2.6)),
    ((45.0, -8.0), (53.0, -1.0)),
    ((45.0, -12.0), (53.5, -7.0)),
    ((45.0, -17.0), (53.5, -17.0)),
)


def deswirl_vane(index, count):
    mesh = Boundary()
    rings = []
    for i, (inner, outer) in enumerate(PASSAGE[1:]):
        t = i / (len(PASSAGE) - 2)
        angle = tau * (index + 0.5) / count + 0.12 * (1 - t) ** 2
        half_width = 0.004 + 0.006 * (1 - (2 * t - 1) ** 2)
        ring = [
            circle(r, angle + side * half_width, z)
            for (r, z), side in ((inner, -1), (outer, -1), (outer, 1), (inner, 1))
        ]
        if rings:
            mesh.strip(rings[-1] + rings[-1][:1], ring + ring[:1])
        rings.append(ring)
    for a, b, c, d in (rings[0], rings[-1]):
        mesh.tri(a, b, c)
        mesh.tri(a, c, d)
    return mesh.finish(f"Deswirl vane {index + 1}", NICKEL)


def diffuser():
    parts = []
    for side, label in enumerate(("Diffuser inner wall", "Diffuser outer wall")):
        wall = [station[side] for station in PASSAGE]
        # Offset the back of each sheet away from the flow, turning with the passage.
        back = []
        for i, (r, z) in enumerate(wall):
            before = wall[max(0, i - 1)]
            after = wall[min(i + 1, len(wall) - 1)]
            dr, dz = after[0] - before[0], after[1] - before[1]
            offset = (1 if side else -1) / (dr * dr + dz * dz) ** 0.5
            back.append((r - offset * dz, z + offset * dr))
        parts.append(turn(wall + back[::-1], label, STEEL))
    count = 16
    return [*parts, *(deswirl_vane(i, count) for i in range(count))]
