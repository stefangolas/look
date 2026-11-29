"""Step 2 Phase 1a: OCC reference grid for edge fillets meeting at corners.

Fillets a regular n-gon prism (interior angle theta = 60/90/120/150 deg)
with build123d/OCCT and compares the removed volume with the closed forms
the composite cutters are built from:

  rim section (90 deg dihedral):  A = r^2 (1 - pi/4),  I = r^3 (5/6 - pi/4)
                                   (I = first moment about either face)
  vertical section (dihedral th):  a = r^2 (cot(th/2) - (pi - th)/2)
  mitred end:                      - cot(th/2) I
  free end at a vertex of angle th: - cot(th) I      (adds material if obtuse)
  rolling-ball corner cell:        r^3 (cot(th/2) - (pi - th)/3)

Outcome bins (predefined): MATCH (|rel| <= 1e-6), DIFF (larger),
OCC_FAIL (OCC raised or returned an invalid solid), REFUSE (configuration
outside the construction, e.g. top + vertical at th != 90).

Usage: python benchmarks/step2_occ_grid.py [out.csv]
"""

import csv
import math
import sys

import build123d as bd

SIDE = 10.0
HEIGHT = 8.0
ANGLES = {3: 60.0, 4: 90.0, 6: 120.0, 12: 150.0}
FRACTIONS = (0.05, 0.2, 0.45)


def cot(x):
    return 1.0 / math.tan(x)


def prism(n):
    big_r = SIDE / (2.0 * math.sin(math.pi / n))
    pts = [(big_r * math.cos(2 * math.pi * k / n), big_r * math.sin(2 * math.pi * k / n)) for k in range(n)]
    return pts, bd.extrude(bd.make_face(bd.Polygon(*pts)), HEIGHT)


def near(p, q):
    return (bd.Vector(*p) - bd.Vector(*q)).length < 1e-6


def edges_at(part, pts, layout):
    v0 = (pts[0][0], pts[0][1], HEIGHT)
    top = [e for e in part.edges() if abs(e.center().Z - HEIGHT) < 1e-6]
    if layout == "ring":
        return top
    at_v0 = [e for e in top if near(e.start_point(), v0) or near(e.end_point(), v0)]
    vertical = [e for e in part.edges()
                if abs(e.start_point().Z - e.end_point().Z) > 1e-6
                and (near(e.start_point(), v0) or near(e.end_point(), v0))]
    if layout == "single":
        return at_v0[:1]
    if layout == "pair":
        return at_v0
    if layout == "rimvert":
        return at_v0[:1] + vertical
    if layout == "corner":
        return at_v0 + vertical
    raise ValueError(layout)


def closed_form(n, theta, r, layout):
    A = r * r * (1 - math.pi / 4)
    I = r ** 3 * (5.0 / 6.0 - math.pi / 4)
    a_v = r * r * (cot(theta / 2) - (math.pi - theta) / 2)
    m = r * cot(theta / 2)
    free = -cot(theta) * I
    miter = -cot(theta / 2) * I
    corner = r ** 3 * (cot(theta / 2) - (math.pi - theta) / 3)
    if layout == "ring":
        return n * (A * SIDE + 2 * miter)
    if layout == "single":
        return A * SIDE + 2 * free
    if layout == "pair":
        return 2 * (A * SIDE + free + miter)
    if layout == "rimvert":
        if abs(theta - math.pi / 2) > 1e-12:
            return None
        return (A * SIDE + free + miter) + (a_v * HEIGHT + miter)
    if layout == "corner":
        return 2 * (A * (SIDE - m) + free) + a_v * (HEIGHT - r) + corner
    raise ValueError(layout)


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else None
    rows = []
    for n, deg in ANGLES.items():
        theta = math.radians(deg)
        pts, part = prism(n)
        base = part.volume
        r_max = min(0.5 * SIDE * math.tan(theta / 2), 0.5 * HEIGHT, 0.5 * SIDE)
        for f in FRACTIONS:
            r = f * r_max
            for layout in ("single", "pair", "rimvert", "corner", "ring"):
                expect = closed_form(n, theta, r, layout)
                if expect is None:
                    rows.append((deg, f, r, layout, "", "", "", "REFUSE"))
                    continue
                try:
                    edges = edges_at(part, pts, layout)
                    filleted = bd.fillet(edges, r)
                    valid = filleted.is_valid if isinstance(filleted.is_valid, bool) else filleted.is_valid()
                    got = base - filleted.volume
                except Exception as exc:  # noqa: BLE001
                    rows.append((deg, f, r, layout, expect, "", type(exc).__name__, "OCC_FAIL"))
                    continue
                if not valid:
                    rows.append((deg, f, r, layout, expect, got, "invalid", "OCC_FAIL"))
                    continue
                rel = (got - expect) / expect
                rows.append((deg, f, r, layout, expect, got, rel, "MATCH" if abs(rel) <= 1e-6 else "DIFF"))
    header = ("theta_deg", "fraction", "r", "layout", "closed_form", "occ_removed", "rel", "bin")
    for row in rows:
        print(",".join(str(x) for x in row))
    if out:
        with open(out, "w", newline="") as fh:
            w = csv.writer(fh)
            w.writerow(header)
            w.writerows(rows)
    bins = {}
    for row in rows:
        bins[row[-1]] = bins.get(row[-1], 0) + 1
    print(bins)


if __name__ == "__main__":
    main()
