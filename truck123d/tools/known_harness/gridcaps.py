"""Grid cell A: fan-capped N-gon prisms along x (degree-1 lofts), flush or
overlapping at a shared section plane, with exact analytic volumes.

usage: python gridcaps.py EXE [OUT_TSV]
Prism P(x0, x1, cy, cz, r, n, phase): regular n-gon of circumradius r in the
plane x = const, centred (cy, cz), extruded x0..x1. Volumes: polygon area x
length; the overlap is the clipped (convex) polygon area x the x-overlap.
"""
import json, math, os, subprocess, sys
from pathlib import Path
from grid import clip, area

S = Path(__file__).resolve().parent
GRID = S / "grid"; GRID.mkdir(exist_ok=True)
VOLUME_FIELD = os.environ.get("KNOWN_VOLUME_FIELD", "exact_volume")


def poly(cy, cz, r, n, phase):
    return [(cy + r * math.cos(2 * math.pi * k / n + phase), cz + r * math.sin(2 * math.pi * k / n + phase)) for k in range(n)]


def section(x, pts):
    ring = [[x, p[0], p[1]] for p in pts] + [[x, pts[0][0], pts[0][1]]]
    m = len(ring) - 1
    knots = [0.0, 0.0] + [float(k) for k in range(1, m)] + [float(m), float(m)]
    mult = [[0.0, 2]] + [[float(k), 1] for k in range(1, m)] + [[float(m), 2]]
    net = {"degree": 1, "control_points": ring, "weights": [1.0] * len(ring), "knots": knots, "knot_multiplicities": mult}
    return [{"kind": "spline", "points": ring, "net": net}]


def prism(x0, x1, cy, cz, r, n, phase):
    pts = poly(cy, cz, r, n, phase)
    return {"part": {"solid": {"kind": "loft", "closed": False, "sections": [section(x0, pts), section(x1, pts)]},
                     "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}}, pts


def main():
    exe = sys.argv[1]
    out = sys.argv[2] if len(sys.argv) > 2 else None
    rows = []
    cases = [
        # name, B's (cy, cz, r, n, phase): A is n=8 r=5 at the origin, x 0..10
        ("same_ngon", (0.0, 0.0, 5.0, 8, 0.0)),
        ("shifted", (2.0, 1.0, 4.0, 8, 0.0)),
        ("rotated", (1.0, -0.5, 4.5, 8, 0.3)),
        ("hexagon", (1.5, 1.5, 4.0, 6, 0.1)),
        ("contained", (0.5, 0.5, 2.0, 7, 0.2)),
    ]
    for d in [-1e-1, -1e-3, 0.0, 1e-3, 1e-1]:
        for name, (cy, cz, r, n, ph) in cases:
            for mode in ("union", "subtract"):
                a, pa = prism(0.0, 10.0, 0.0, 0.0, 5.0, 8, 0.0)
                b, pb = prism(10.0 + d, 20.0 + d, cy, cz, r, n, ph)
                va, vb = area(pa) * 10.0, area(pb) * 10.0
                ccw = lambda p: p if sum(p[i][0] * p[(i + 1) % len(p)][1] - p[(i + 1) % len(p)][0] * p[i][1] for i in range(len(p))) > 0 else p[::-1]
                inter = area(clip(ccw(pa), ccw(pb))) * max(0.0, -d)
                exp = va + vb - inter if mode == "union" else va - inter
                tag = f"cap_{name}_{mode}_{d:+.0e}".replace("+", "p").replace("-", "m").replace(".", "_")
                path = GRID / f"{tag}.tree.json"
                path.write_text(json.dumps({"boolean": {"mode": mode, "a": a, "b": b}}))
                subprocess.run([sys.executable, str(S / "mem.py"), exe, str(path)], capture_output=True, timeout=900)
                r_ = json.loads((S / "work" / f"{tag}.{Path(exe).stem}.json").read_text())
                res = r_.get("result") or {}
                got = res.get(VOLUME_FIELD)
                faceted = res.get("faceted_volume")
                ref = str(r_.get("refusal") or "")
                stage = ref[ref.find("stage"):][:14] if ref else ""
                rel = abs(got - exp) / exp if got is not None else None
                rows.append((name, d, mode, r_.get("outcome"), stage, exp, got, rel, faceted))
                outcome_s = str(r_.get("outcome") or "unknown")
                print(
                    f"{name:10s} {d:+.0e} {mode:9s} {outcome_s:11s} {stage:14s} "
                    f"exp={exp:.9g} got={got} rel={rel} faceted={faceted}",
                    flush=True,
                )
    if out:
        with open(out, "w") as f:
            for row in rows:
                f.write("\t".join(str(x) for x in row) + "\n")


if __name__ == "__main__":
    main()
