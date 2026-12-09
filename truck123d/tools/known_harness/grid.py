"""Synthetic incidence grid: two z-prisms (boxes rotated about z) in each
incidence configuration of the case table, at a ladder of distances, with
the exact analytic result.

usage: python grid.py EXE [OUT_TSV]
Writes grid/<case>.tree.json, runs each with mem.py, and prints a table:
case, d (mm), mode, outcome, stage, expected volume, got, relative error.

Box convention (probed 2026-11-17): centred at (x, y, z); length along x,
width along y, height along z; rz rotates about z in degrees.

Analytic volume: overlap = area(polyA n polyB) * z-overlap (both are
z-prisms), so union = VA + VB - overlap, subtract = VA - overlap.
"""
import json
import math
import os
import subprocess
import sys
from pathlib import Path

S = Path(__file__).resolve().parent
GRID = S / "grid"
GRID.mkdir(exist_ok=True)
VOLUME_FIELD = os.environ.get("KNOWN_VOLUME_FIELD", "exact_volume")


def box(l, w, h, x, y, z, rz=0.0):
    return {"part": {"solid": {"kind": "box", "length": l, "width": w, "height": h},
                     "x": x, "y": y, "z": z, "rz": rz}}


def rect(l, w, x, y, rz):
    c, s = math.cos(math.radians(rz)), math.sin(math.radians(rz))
    pts = [(-l / 2, -w / 2), (l / 2, -w / 2), (l / 2, w / 2), (-l / 2, w / 2)]
    return [(x + c * px - s * py, y + s * px + c * py) for px, py in pts]


def clip(subject, clipper):
    """Sutherland-Hodgman, convex clipper (counter-clockwise)."""
    def inside(p, a, b):
        return (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0

    def cut(p, q, a, b):
        x1, y1, x2, y2 = p[0], p[1], q[0], q[1]
        x3, y3, x4, y4 = a[0], a[1], b[0], b[1]
        den = (x1 - x2) * (y3 - y4) - (y1 - y2) * (x3 - x4)
        t = ((x1 - x3) * (y3 - y4) - (y1 - y3) * (x3 - x4)) / den
        return (x1 + t * (x2 - x1), y1 + t * (y2 - y1))

    out = subject
    for i in range(len(clipper)):
        a, b = clipper[i], clipper[(i + 1) % len(clipper)]
        inp, out = out, []
        if not inp:
            break
        s = inp[-1]
        for e in inp:
            if inside(e, a, b):
                if not inside(s, a, b):
                    out.append(cut(s, e, a, b))
                out.append(e)
            elif inside(s, a, b):
                out.append(cut(s, e, a, b))
            s = e
    return out


def area(poly):
    return abs(sum(poly[i][0] * poly[(i + 1) % len(poly)][1] - poly[(i + 1) % len(poly)][0] * poly[i][1]
                   for i in range(len(poly)))) / 2 if len(poly) >= 3 else 0.0


def expected(a, b, mode):
    (la, wa, ha, xa, ya, za, ra), (lb, wb, hb, xb, yb, zb, rb) = a, b
    va, vb = la * wa * ha, lb * wb * hb
    zo = max(0.0, min(za + ha / 2, zb + hb / 2) - max(za - ha / 2, zb - hb / 2))
    inter = area(clip(rect(la, wa, xa, ya, ra), rect(lb, wb, xb, yb, rb))) * zo
    return {"union": va + vb - inter, "subtract": va - inter, "intersect": inter}[mode]


A = (10.0, 10.0, 10.0, 0.0, 0.0, 0.0, 0.0)


def cases(d):
    """(name, B) per incidence type, B at distance d from the special position."""
    h = 10.0
    r45 = 10.0 / math.sqrt(2.0)  # half-diagonal of a 10 x 10 square
    return [
        # V~V: corner to corner (3D)
        ("vv", (10.0, 10.0, 10.0, 10.0 + d, 10.0 + d, 10.0 + d, 0.0)),
        # F~F flush, partial overlap in the plane (top of A on bottom of B)
        ("ff_flush", (10.0, 10.0, 10.0, 5.0, 5.0, 10.0 + d, 0.0)),
        # F~F flush, rotated footprint (in-plane crossings are non-axis)
        ("ff_flush_rot", (10.0, 10.0, 10.0, 3.0, 2.0, 10.0 + d, 30.0)),
        # F~F side flush (x faces coincide), partial overlap
        ("ff_side", (10.0, 10.0, 10.0, 10.0 + d, 5.0, 3.0, 0.0)),
        # E~F: B rotated 45 deg, its vertical corner edge on A's x = 5 face
        ("ef", (10.0, 10.0, 10.0, 5.0 + r45 + d, 1.0, 2.0, 45.0)),
        # E~E collinear: B's vertical edge on A's vertical edge (corner to corner in xy)
        ("ee_collinear", (10.0, 10.0, h, 10.0 + d, 10.0 + d, 3.0, 0.0)),
        # V~E in xy: B rotated 45, its corner edge touching A's vertical edge
        ("ve", (10.0, 10.0, 10.0, 5.0 + r45 + d, 5.0, 2.0, 45.0)),
        # generic control: transversal overlap, no degeneracy
        ("generic", (10.0, 10.0, 10.0, 4.0 + d, 3.0, 2.5, 20.0)),
    ]


DISTANCES = [-1e-1, -1e-3, -1e-5, -1e-7, 0.0, 1e-7, 1e-5, 1e-3, 1e-1]
MODES = ["union", "subtract"]


def main():
    exe = sys.argv[1]
    out = sys.argv[2] if len(sys.argv) > 2 else None
    rows = []
    for d in DISTANCES:
        for name, b in cases(d):
            for mode in MODES:
                tree = {"boolean": {"mode": mode, "a": box(A[0], A[1], A[2], A[3], A[4], A[5], A[6]),
                                    "b": box(b[0], b[1], b[2], b[3], b[4], b[5], b[6])}}
                tag = f"{name}_{mode}_{d:+.0e}".replace("+", "p").replace("-", "m").replace(".", "_")
                path = GRID / f"{tag}.tree.json"
                path.write_text(json.dumps(tree))
                exp = expected(A, b, mode)
                p = subprocess.run([sys.executable, str(S / "mem.py"), exe, str(path)],
                                   capture_output=True, text=True, timeout=600)
                r = json.loads((S / "work" / f"{tag}.{Path(exe).stem}.json").read_text())
                res = r.get("result") or {}
                got = res.get(VOLUME_FIELD)
                faceted = res.get("faceted_volume")
                refusal = str(r.get("refusal") or "")
                stage = refusal[refusal.find("stage"):][:14] if refusal else ""
                rel = abs(got - exp) / max(exp, 1e-12) if got is not None else None
                rows.append((name, d, mode, r.get("outcome"), stage, exp, got, rel, faceted))
                outcome_s = str(r.get("outcome") or "unknown")
                got_s = str(got) if got is None else f"{got:.9g}"
                rel_s = str(rel) if rel is None else f"{rel:.1e}"
                fac_s = str(faceted) if faceted is None else f"{faceted:.9g}"
                print(
                    f"{name:13s} {d:+.0e} {mode:9s} {outcome_s:11s} {stage:14s} "
                    f"exp={exp:.9g} got={got_s} rel={rel_s} faceted={fac_s}",
                    flush=True,
                )
    if out:
        with open(out, "w") as f:
            for row in rows:
                f.write("\t".join(str(x) for x in row) + "\n")


if __name__ == "__main__":
    main()
