"""Curved degenerate-contact known-answer grid (2026-11-22 gap audit).

Lofts of exact circular sections (four rational degree-2 quarter arcs,
weights [1, sqrt(2)/2, 1], N samples per quarter) in planes x = const, so
every face net is exact; the configurations are the ones hypercar body and
glazing combine: nested shells sharing every station plane, thin shells,
offset inner skins, three caps on one rim, coaxial stacks, and box cutters
through a shell wall with a mirrored twin (glazing's windows).

The measured volume is the faceted polygon volume of the output, so each
expected value is an interval: every circle contributes between its
inscribed sampled polygon and its exact disc (frustum between stations).
Bins: ok (inside the interval, 1e-7 relative slack), wrong, refused,
crashed. Relation cases compare two kernel volumes (mirror symmetry,
additivity) to 1e-6 relative.

usage: python gridshell.py EXE [--only NAME] [--jobs J] [--curved]
"""
import concurrent.futures as cf, json, math, os, subprocess, sys
from pathlib import Path

S = Path(__file__).resolve().parent
OUT = S / "gridshell"
OUT.mkdir(exist_ok=True)
NQ = 8  # samples per quarter arc (ring vertices per quarter)


def quarter(x, cy, cz, r, k):
    """Quarter arc k (0..3) of the circle in plane x, centre (cy, cz)."""
    t0, t1 = k * math.pi / 2, (k + 1) * math.pi / 2
    ends = [[x, cy + r, cz], [x, cy, cz + r], [x, cy - r, cz], [x, cy, cz - r]]
    a, b = ends[k], ends[(k + 1) % 4]  # exact, so the ring closes bit-exactly
    # the corner of the quarter's control polygon: tangent intersection
    corner = [x, cy + r * math.sqrt(2) * math.cos((t0 + t1) / 2), cz + r * math.sqrt(2) * math.sin((t0 + t1) / 2)]
    w = math.sqrt(2) / 2
    # samples at equal rational parameter steps (exact points on the circle)
    pts = []
    for i in range(NQ + 1):
        u = i / NQ
        b0, b1, b2 = (1 - u) ** 2, 2 * u * (1 - u) * w, u * u
        den = b0 + b1 + b2
        pts.append([(b0 * a[j] + b1 * corner[j] + b2 * b[j]) / den for j in range(3)])
    pts[0], pts[-1] = a, b
    return {"kind": "spline", "points": pts,
            "net": {"degree": 2, "control_points": [a, corner, b], "weights": [1.0, w, 1.0],
                    "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                    "knot_multiplicities": [[0.0, 3], [1.0, 3]]}}


def circle(x, cy, cz, r):
    return [quarter(x, cy, cz, r, k) for k in range(4)]


def half(x, cy, cz, r, upper):
    """D-section: two quarter arcs and the closing diameter chord."""
    ks = (0, 1) if upper else (2, 3)
    arcs = [quarter(x, cy, cz, r, k) for k in ks]
    a, b = arcs[-1]["points"][-1], arcs[0]["points"][0]
    return arcs + [{"kind": "line", "a": a, "b": b}]


def loft(stations):
    """stations: [(x, cy, cz, r)] -> loft part."""
    return {"part": {"solid": {"kind": "loft", "closed": False,
                               "sections": [circle(*s) for s in stations]},
                     "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}}


def loft_half(stations, upper):
    return {"part": {"solid": {"kind": "loft", "closed": False,
                               "sections": [half(*s, upper) for s in stations]},
                     "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}}


def box(x0, x1, y0, y1, z0, z1):
    pts = [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]]
    prof = [{"kind": "line", "a": pts[i], "b": pts[(i + 1) % 4]} for i in range(4)]
    return {"part": {"solid": {"kind": "prism", "profile": prof, "amount": z1 - z0, "both": False},
                     "x": 0.0, "y": 0.0, "z": z0, "rz": 0.0,
                     "rotation": {"x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, 1.0, 0.0], "z_dir": [0.0, 0.0, 1.0]}}}


def b(mode, a, c):
    return {"boolean": {"mode": mode, "a": a, "b": c}}


# --- interval volumes -------------------------------------------------------
NSEG = 4 * NQ


def disc(r):
    """(polygon, exact) area of a sampled circle."""
    return (NSEG / 2 * r * r * math.sin(2 * math.pi / NSEG), math.pi * r * r)


def frustum(r0, r1, length):
    """(low, high) volume of a loft between two coaxial-scaled circles."""
    out = []
    for k in (0, 1):
        a0, a1 = disc(r0)[k], disc(r1)[k]
        out.append(length / 3 * (a0 + a1 + math.sqrt(a0 * a1)))
    return tuple(out)


def lofted(stations):
    lo = hi = 0.0
    for (x0, _, _, r0), (x1, _, _, r1) in zip(stations, stations[1:]):
        l, h = frustum(r0, r1, x1 - x0)
        lo, hi = lo + l, hi + h
    return lo, hi


def minus(a, c):
    # (polygon, exact) pairs subtract component-wise: [1] stays the exact value
    return (a[0] - c[0], a[1] - c[1])


def plus(a, c):
    return (a[0] + c[0], a[1] + c[1])


# --- cases --------------------------------------------------------------------
R, L = 50.0, 100.0
outer = [(0.0, 0.0, 0.0, R), (L, 0.0, 0.0, R)]
inner = [(0.0, 0.0, 0.0, 30.0), (L, 0.0, 0.0, 30.0)]
inner_off = [(0.0, 15.0, 0.0, 30.0), (L, 15.0, 0.0, 30.0)]
thin_in = [(0.0, 0.0, 0.0, 48.0), (L, 0.0, 0.0, 48.0)]
# a body-like multi-station shell: radius varies, the inner skin 2 mm in,
# both lofts share all three station planes
body_out = [(0.0, 0.0, 0.0, 40.0), (40.0, 0.0, 0.0, 55.0), (100.0, 0.0, 0.0, 45.0)]
body_in = [(0.0, 0.0, 0.0, 38.0), (40.0, 0.0, 0.0, 53.0), (100.0, 0.0, 0.0, 43.0)]

CASES = {}  # name -> (tree, (lo, hi))
CASES["nest_subtract"] = (b("subtract", loft(outer), loft(inner)), minus(lofted(outer), lofted(inner)))
CASES["nest_intersect"] = (b("intersect", loft(outer), loft(inner)), lofted(inner))
CASES["nest_union"] = (b("union", loft(outer), loft(inner)), lofted(outer))
CASES["offset_subtract"] = (b("subtract", loft(outer), loft(inner_off)), minus(lofted(outer), lofted(inner_off)))
CASES["thin_subtract"] = (b("subtract", loft(outer), loft(thin_in)), minus(lofted(outer), lofted(thin_in)))
CASES["body_shell"] = (b("subtract", loft(body_out), loft(body_in)), minus(lofted(body_out), lofted(body_in)))
stack = [[(-L, 0, 0, R), (0, 0, 0, R)], [(0, 0, 0, R), (L, 0, 0, R)], [(L, 0, 0, R), (2 * L, 0, 0, R)]]
CASES["coaxial_stack"] = (b("union", b("union", loft(stack[0]), loft(stack[1])), loft(stack[2])),
                          lofted([(-L, 0, 0, R), (2 * L, 0, 0, R)]))
CASES["coaxial_pair"] = (b("union", loft(stack[1]), loft(stack[2])), lofted([(0, 0, 0, R), (2 * L, 0, 0, R)]))
CASES["coaxial_pair_sub"] = (b("subtract", loft(stack[1]), loft(stack[2])), lofted(stack[1]))
halves = [(L, 0.0, 0.0, R), (2 * L, 0.0, 0.0, R)]
CASES["three_caps"] = (b("union", b("union", loft(outer), loft_half(halves, True)), loft_half(halves, False)),
                       lofted([(0, 0, 0, R), (2 * L, 0, 0, R)]))
CASES["caps_subtract"] = (b("subtract", loft([(0, 0, 0, R), (2 * L, 0, 0, R)]), loft_half(halves, True)),
                          minus(lofted([(0, 0, 0, R), (2 * L, 0, 0, R)]),
                                (lofted(halves)[0] / 2, lofted(halves)[1] / 2)))
# windows: a box through the body shell's wall at +y and its mirror at -y
shell = b("subtract", loft(body_out), loft(body_in))
win_p = box(20.0, 60.0, 30.0, 70.0, -15.0, 15.0)
win_m = box(20.0, 60.0, -70.0, -30.0, -15.0, 15.0)
RELATIONS = {
    # name -> (tree_a, tree_b, kind): kind "equal" (|a-b| <= 1e-6 rel)
    "window_mirror": (b("intersect", shell, win_p), b("intersect", shell, win_m), "equal"),
    "window_additive": (b("intersect", shell, win_p),
                        ("diff", b("intersect", loft(body_out), win_p), b("intersect", loft(body_in), win_p)),
                        "equal"),
    "offset_mirror": (b("subtract", loft(outer), loft(inner_off)),
                      b("subtract", loft(outer), loft([(0.0, -15.0, 0.0, 30.0), (L, -15.0, 0.0, 30.0)])), "equal"),
}

# --- runner ---------------------------------------------------------------------
args = sys.argv[1:]
exe = args[0]
only = args[args.index("--only") + 1] if "--only" in args else None
jobs = int(args[args.index("--jobs") + 1]) if "--jobs" in args else 4
extra = ["LOOK_SURVEY=1", "LOOK_SURFACE_VOLUME=1"] + (["LOOK_OVERLAY_CURVED=1"] if "--curved" in args else [])


def run(name, tree):
    path = OUT / f"gs_{name}.tree.json"
    path.write_text(json.dumps({"label": name, "group": [tree]}))
    subprocess.run([sys.executable, str(S / "mem.py"), exe, str(path)] + extra,
                   capture_output=True, timeout=1800)
    rec = S / "work" / f"gs_{name}.{Path(exe).stem}.json"
    if not rec.exists():
        return "crashed", None, ""
    r = json.loads(rec.read_text())
    ref = r.get("refusal") or {}
    res = r.get("result") or {}
    return r.get("outcome"), res.get("surface_volume", res.get("faceted_volume")), f"{ref.get('stage', '')} {ref.get('kind', '')}"


work = {}
for name, (tree, _) in CASES.items():
    if not only or only in name:
        work[name] = tree
for name, (ta, tb, _) in RELATIONS.items():
    if only and only not in name:
        continue
    work[name + "__a"] = ta
    if isinstance(tb, tuple) and tb[0] == "diff":
        work[name + "__b1"], work[name + "__b2"] = tb[1], tb[2]
    else:
        work[name + "__b"] = tb
with cf.ThreadPoolExecutor(jobs) as pool:
    results = dict(zip(work, pool.map(lambda kv: run(*kv), work.items())))

counts = {}
for name, (_, (lo, hi)) in CASES.items():
    if name not in results:
        continue
    outcome, v, why = results[name]
    if outcome != "constructed" or v is None:
        bin_ = "refused" if outcome == "refused" else "crashed"
    else:
        # surface_volume is exact on these nets: the exact (upper) value, 1e-7
        bin_ = "ok" if abs(v - hi) <= 1e-7 * hi else "wrong"
    counts[bin_] = counts.get(bin_, 0) + 1
    rel = "" if v is None else f"rel={(v - hi) / hi:+.2e}"
    print(f"{bin_:8s} {name:18s} got={v} exact={hi:.6f} {rel} {why if bin_ != 'ok' else ''}")
for name, (_, tb, kind) in RELATIONS.items():
    if name + "__a" not in results:
        continue
    oa, va, wa = results[name + "__a"]
    if isinstance(tb, tuple) and tb[0] == "diff":
        o1, v1, w1 = results[name + "__b1"]
        o2, v2, w2 = results[name + "__b2"]
        ob = "constructed" if o1 == o2 == "constructed" else (o1 if o1 != "constructed" else o2)
        vb = None if v1 is None or v2 is None else v1 - v2
        wb = w1 + w2
    else:
        ob, vb, wb = results[name + "__b"]
    if oa != "constructed" or ob != "constructed":
        bin_ = "refused"
    else:
        bin_ = "ok" if abs(va - vb) <= 1e-7 * max(abs(va), abs(vb)) else "wrong"
    counts[bin_] = counts.get(bin_, 0) + 1
    print(f"{bin_:8s} {name:18s} a={va} b={vb} {wa} {wb if bin_ != 'ok' else ''}")
print("GRIDSHELL", counts)
