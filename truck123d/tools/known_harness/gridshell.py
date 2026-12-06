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


def mirror_rev(arc):
    """Reflect an arc in y -> -y and reverse it (keeps the loop's orientation)."""
    m = lambda p: [p[0], -p[1], p[2]]
    net = dict(arc["net"])
    net["control_points"] = [m(p) for p in reversed(net["control_points"])]
    net["weights"] = list(reversed(net["weights"]))
    return {"kind": "spline", "points": [m(p) for p in reversed(arc["points"])], "net": net}


def half_lr(x, cy, cz, r, left):
    """Vertical D-section. The left (-y) half is built from quarters 1, 2; the
    right half is the left half MIRRORED in y (as hypercar's door mirrors
    edges), so its points differ from the direct quarters by rounding."""
    arcs = [quarter(x, cy, cz, r, k) for k in (1, 2)]
    if not left:
        arcs = [mirror_rev(arcs[1]), mirror_rev(arcs[0])]
    a, c = arcs[-1]["points"][-1], arcs[0]["points"][0]
    return arcs + [{"kind": "line", "a": a, "b": c}]


def loft_lr(stations, left):
    return {"part": {"solid": {"kind": "loft", "closed": False,
                               "sections": [half_lr(*s, left) for s in stations]},
                     "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}}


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

# --- P0 expansion (docs/INCIDENCE_AUTHORITY_PLAN.md section 6) ----------------
# Exact values only (the bins read the exact surface volume).
def exact(v):
    return (v, v)


CYL = math.pi * R * R * L  # the outer loft, exactly
# edge on the cylinder: the box edge y=R, z=0 lies ON the band (the y=R face is
# tangent to it along that line)
H = 20.0
seg_yz = (H / 2 * math.sqrt(R * R - H * H) + R * R / 2 * math.asin(H / R))  # int_0^H sqrt(R^2-z^2)
edge_box = box(20.0, 60.0, 0.0, R, 0.0, H)
CASES["edge_on_cyl_int"] = (b("intersect", loft(outer), edge_box), exact(40.0 * seg_yz))
CASES["edge_on_cyl_sub"] = (b("subtract", loft(outer), edge_box), exact(CYL - 40.0 * seg_yz))
# near-coincident station planes: the inner tube's caps offset by d from the
# outer's (d > 0: through hole, d < 0: closed cavity)
for d in (1e-6, 1e-5, 1e-3, 1e-1):
    for sgn, tag in ((1, "thru"), (-1, "cav")):
        st = [(-sgn * d, 0.0, 0.0, 30.0), (L + sgn * d, 0.0, 0.0, 30.0)]
        inner_len = L if sgn > 0 else L - 2 * d
        CASES[f"cap_off_{tag}_{d:g}"] = (b("subtract", loft(outer), loft(st)),
                                         exact(CYL - math.pi * 900.0 * inner_len))
# partial overlap of two cylinders (lens), all three modes
DY = 40.0
lens = 2 * R * R * math.acos(DY / (2 * R)) - DY / 2 * math.sqrt(4 * R * R - DY * DY)
side = [(0.0, DY, 0.0, R), (L, DY, 0.0, R)]
CASES["lens_intersect"] = (b("intersect", loft(outer), loft(side)), exact(lens * L))
CASES["lens_union"] = (b("union", loft(outer), loft(side)), exact(2 * CYL - lens * L))
CASES["lens_subtract"] = (b("subtract", loft(outer), loft(side)), exact(CYL - lens * L))
# a planar cut leaving a rim arc of more than 180 degrees
HC = 20.0
cap_seg = R * R * math.acos(HC / R) - HC * math.sqrt(R * R - HC * HC)
cutter = box(-10.0, L + 10.0, -60.0, 60.0, HC, 60.0)
CASES["arc_gt180_sub"] = (b("subtract", loft(outer), cutter), exact(CYL - cap_seg * L))
CASES["arc_gt180_int"] = (b("intersect", loft(outer), cutter), exact(cap_seg * L))
# three leaves on one curve: the circle x=L is both caps' rim and lies on the
# third loft's band
mid = [(L / 2, 0.0, 0.0, R), (3 * L / 2, 0.0, 0.0, R)]
CASES["three_leaves"] = (b("union", b("union", loft(outer), loft(stack[2])), loft(mid)), exact(2 * CYL))
# mirrored spline halves: left half union its mirror (coincident diameter
# planes, opposite orientations)
CASES["mirror_union"] = (b("union", loft_lr(outer, True), loft_lr(outer, False)), exact(CYL))
CASES["mirror_sub_half"] = (b("subtract", loft(outer), loft_lr(outer, True)), exact(CYL / 2))

# windows: a box through the body shell's wall at +y and its mirror at -y
shell = b("subtract", loft(body_out), loft(body_in))
win_p = box(20.0, 60.0, 30.0, 70.0, -15.0, 15.0)
win_m = box(20.0, 60.0, -70.0, -30.0, -15.0, 15.0)

# --- bumpy rims (2026-11-22 session 2b): a symmetric section whose arcs next
# to the bottom dip bulge inward across the cap's fan diagonal (hypercar
# glazing x = -1240). Exact rational circular arcs; exact area by Green's
# theorem (Gauss-Legendre on each arc).
BARE = False


def arc_seg(x, p, q, sag):
    """Circular arc in plane x from p=(y,z) to q, bulging `sag` to the LEFT
    of p->q (exact rational quadratic, NQ interior samples)."""
    (py, pz), (qy, qz) = p, q
    cy, cz = 0.5 * (py + qy), 0.5 * (pz + qz)
    dy, dz = qy - py, qz - pz
    c = 0.5 * math.hypot(dy, dz)
    ny, nz = -dz / (2 * c), dy / (2 * c)  # unit left normal
    alpha = 2 * math.atan2(abs(sag), c)  # half the arc angle
    sign = 1.0 if sag >= 0 else -1.0
    d = c * math.tan(alpha)
    a3, b3 = [x, py, pz], [x, qy, qz]
    corner = [x, cy + sign * d * ny, cz + sign * d * nz]
    w = math.cos(alpha)
    pts = []
    for i in range(NQ + 1):
        u = i / NQ
        b0, b1, b2 = (1 - u) ** 2, 2 * u * (1 - u) * w, u * u
        den = b0 + b1 + b2
        pts.append([(b0 * a3[j] + b1 * corner[j] + b2 * b3[j]) / den for j in range(3)])
    pts[0], pts[-1] = a3, b3
    if BARE:
        pts = [a3, b3]  # one long curved ring segment (glazing-like caps)
    return {"kind": "spline", "points": pts,
            "net": {"degree": 2, "control_points": [a3, corner, b3], "weights": [1.0, w, 1.0],
                    "knots": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                    "knot_multiplicities": [[0.0, 3], [1.0, 3]]}}


def seg_area(seg):
    """Exact (1/2) int (y dz - z dy) of one rational quadratic arc."""
    cp, w = seg["net"]["control_points"], seg["net"]["weights"]
    nodes, weights = [], []
    # 20-point Gauss-Legendre on [0, 1]
    import numpy as np
    xg, wg = np.polynomial.legendre.leggauss(20)
    total = 0.0
    for xi, wi in zip(xg, wg):
        u = 0.5 * (xi + 1)
        bs = [(1 - u) ** 2, 2 * u * (1 - u), u * u]
        dbs = [-2 * (1 - u), 2 - 4 * u, 2 * u]
        W = sum(b * ww for b, ww in zip(bs, w)); dW = sum(b * ww for b, ww in zip(dbs, w))
        P = [sum(b * ww * c[k] for b, ww, c in zip(bs, w, cp)) for k in (1, 2)]
        dP = [sum(b * ww * c[k] for b, ww, c in zip(dbs, w, cp)) for k in (1, 2)]
        y, z = P[0] / W, P[1] / W
        dy = (dP[0] * W - P[0] * dW) / W ** 2
        dz = (dP[1] * W - P[1] * dW) / W ** 2
        total += 0.5 * wi * 0.5 * (y * dz - z * dy)
    return total


def bumpy(x, k, cz=30.0):
    """The bumpy section scaled by k about (0, cz), counter-clockwise in (y, z)."""
    s = lambda p: (k * p[0], cz + k * (p[1] - cz))
    P = [(0.0, 0.0), (25.0, 12.0), (45.0, 40.0), (0.0, 60.0), (-45.0, 40.0), (-25.0, 12.0)]
    # sagitta (left of travel = interior for CCW): the two arcs at the dip
    # bulge INTO the section, across the fan diagonal from the dip
    sags = [5.0, -4.0, -8.0, -8.0, -4.0, 5.0]
    return [arc_seg(x, s(P[i]), s(P[(i + 1) % 6]), k * sags[i]) for i in range(6)]


def bumpy_area(k):
    return sum(seg_area(sg) for sg in bumpy(0.0, k))


def loft_sections(sections):
    return {"part": {"solid": {"kind": "loft", "closed": False, "sections": sections},
                     "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}}


A_out, A_in = bumpy_area(1.0), bumpy_area(0.8)
for BARE, tag in ((False, ""), (True, "_bare")):
    bump_out = loft_sections([bumpy(0.0, 1.0), bumpy(L, 1.0)])
    bump_in = loft_sections([bumpy(0.0, 0.8), bumpy(L, 0.8)])
    CASES["bumpy_solid" + tag] = (bump_out, exact(A_out * L))
    CASES["bumpy_shell" + tag] = (b("subtract", bump_out, bump_in), exact((A_out - A_in) * L))
BARE = False
# triangulation invariance: the same shell with its rings started at each
# vertex (a different ear order, a different valid cap triangulation)
BARE = True
for rot in range(1, 6):
    ro = lambda sec: sec[rot:] + sec[:rot]
    o = loft_sections([ro(bumpy(0.0, 1.0)), ro(bumpy(L, 1.0))])
    i_ = loft_sections([ro(bumpy(0.0, 0.8)), ro(bumpy(L, 0.8))])
    CASES[f"bumpy_shell_rot{rot}"] = (b("subtract", o, i_), exact((A_out - A_in) * L))
BARE = False

# slab panels (hypercar body m9 minimal case 2026-11-22: (outer - inner) &
# box refuses R6 while outer & box and inner & box construct): a box whose
# vertical edges pierce BOTH skins of a shell
def seg(r, d):
    return r * r * math.acos(d / r) - d * math.sqrt(r * r - d * d)


ring_in = [(0.0, 0.0, 0.0, 40.0), (L, 0.0, 0.0, 40.0)]
ring_shell = b("subtract", loft(outer), loft(ring_in))
for d in (10.0, 0.0, 25.0):
    slab_box = box(20.0, 60.0, -100.0, -d, -100.0, 100.0)
    CASES[f"shell_slab_{d:g}"] = (b("intersect", ring_shell, slab_box), exact(40.0 * (seg(R, d) - seg(40.0, d))))
# the slab also cut by a plane through the shell along x (pierces both skins
# along z too): box y <= -10 and z <= 20
slab2 = box(20.0, 60.0, -100.0, -10.0, -100.0, 20.0)
CORNER = b("intersect", ring_shell, slab2)

# kinked underfloor cutter (hypercar body m0/m15, 2026-11-22): a prism whose
# XZ profile kinks exactly at the loft's station planes, extruded across y;
# each kink line crosses the station ring edge (edge-edge points).
def xz_prism(pts, half_width=200.0):
    """Prism of the XZ polygon `pts` [(x, z)], extruded both ways along y."""
    prof = [{"kind": "line", "a": [pts[i][0], 0.0, pts[i][1]], "b": [pts[(i + 1) % len(pts)][0], 0.0, pts[(i + 1) % len(pts)][1]]}
            for i in range(len(pts))]
    return {"part": {"solid": {"kind": "prism", "profile": prof, "amount": half_width, "both": True},
                     "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}}


def above_line_area(r, h):
    """Area of the disc of radius r (centre z=0) above z = h."""
    if h >= r:
        return 0.0
    if h <= -r:
        return math.pi * r * r
    return seg(r, h) if h >= 0 else math.pi * r * r - seg(r, -h)


def cut_volume(stations, heights):
    """Exact volume of the ruled circular loft above the piecewise-linear
    z = h(x) (kinks at the stations): Gauss-Legendre per span."""
    import numpy as np
    xg, wg = np.polynomial.legendre.leggauss(40)
    total = 0.0
    for (x0, _, _, r0), (x1, _, _, r1), h0, h1 in zip(stations, stations[1:], heights, heights[1:]):
        for xi, wi in zip(xg, wg):
            f = 0.5 * (xi + 1)
            total += 0.5 * (x1 - x0) * wi * above_line_area(r0 + f * (r1 - r0), h0 + f * (h1 - h0))
    return total


kink_h = [-10.0, 5.0, -20.0]  # at body_out's stations x = 0, 40, 100
kink_cutter = xz_prism([(-20.0, -10.0 - 15.0 / 40.0 * 20.0), (0.0, -10.0), (40.0, 5.0), (100.0, -20.0),
                        (120.0, -20.0 - 25.0 / 60.0 * 20.0), (120.0, -100.0), (-20.0, -100.0)])
CASES["kink_solid"] = (b("subtract", loft(body_out), kink_cutter), exact(cut_volume(body_out, kink_h)))
CASES["kink_shell"] = (b("subtract", b("subtract", loft(body_out), loft(body_in)), kink_cutter),
                       exact(cut_volume(body_out, kink_h) - cut_volume(body_in, kink_h)))

# the two classes separated: a kink at the INTERIOR station only (profile
# straight through both caps), and a kink lying in the end-cap plane only.
def piecewise(xs, hs):
    return lambda x: next(h0 + (x - x0) / (x1 - x0) * (h1 - h0)
                          for x0, x1, h0, h1 in zip(xs, xs[1:], hs, hs[1:]) if x0 <= x <= x1)


h_int = piecewise([-20.0, 40.0, 120.0], [-12.0, 5.0, -24.0])   # kink at x=40 only
h_cap = piecewise([-20.0, 0.0, 120.0], [-24.0, -10.0, -22.0])  # kink at x=0 (cap) only
for tag, hf, xs in (("int", h_int, [-20.0, 40.0, 120.0]), ("cap", h_cap, [-20.0, 0.0, 120.0])):
    cutter = xz_prism([(x, hf(x)) for x in xs] + [(120.0, -100.0), (-20.0, -100.0)])
    hs_out = [hf(st[0]) for st in body_out]
    # cut_volume needs h linear on each loft span: true when kinks lie at stations
    CASES[f"kink_{tag}_solid"] = (b("subtract", loft(body_out), cutter), exact(cut_volume(body_out, hs_out)))
    CASES[f"kink_{tag}_shell"] = (b("subtract", b("subtract", loft(body_out), loft(body_in)), cutter),
                                  exact(cut_volume(body_out, hs_out) - cut_volume(body_in, [hf(st[0]) for st in body_in])))

# the prism's END FACE in the cap plane (hypercar body m0: the underfloor
# profile starts at station 2300, so its vertical side is coplanar with
# both loft caps): three leaves' faces in one plane, the kink edge in it.
for tag, hf, xs in (("face", h_cap, [0.0, 40.0, 120.0]), ("face2", h_int, [0.0, 40.0, 120.0])):
    cutter = xz_prism([(x, hf(x)) for x in xs] + [(120.0, -100.0), (0.0, -100.0)])
    CASES[f"kink_cap{tag}_solid"] = (b("subtract", loft(body_out), cutter),
                                     exact(cut_volume(body_out, [hf(st[0]) for st in body_out])))
    CASES[f"kink_cap{tag}_shell"] = (b("subtract", b("subtract", loft(body_out), loft(body_in)), cutter),
                                     exact(cut_volume(body_out, [hf(st[0]) for st in body_out])
                                           - cut_volume(body_in, [hf(st[0]) for st in body_in])))

# flat side of S-arcs (F1 power_unit m012, 2026-11-22): a profile whose knots
# P0, P1, P2 are collinear on z = 0, joined by arcs of sag +s / -s, so each
# band bulges off the line's plane between knots and crosses it along the
# knot generators. Fins are boxes whose top face lies in that plane.
def flat_s(x, s=0.7):
    P = [(-20.0, 0.0), (0.0, 0.0), (20.0, 0.0), (20.0, 30.0), (-20.0, 30.0)]
    sags = [s, -s, 2.0, 3.0, 2.0]
    return [arc_seg(x, P[i], P[(i + 1) % 5], sags[i]) for i in range(5)]


A_flat = sum(seg_area(sg) for sg in flat_s(0.0))
SEG_flat = abs(seg_area(flat_s(0.0)[1]))  # P1 -> P2 bulge below z = 0 (chord term 0)
flat_loft = loft_sections([flat_s(0.0), flat_s(L)])
CASES["flat_s_solid"] = (flat_loft, exact(A_flat * L))
# fin across the middle and end knots (y in [-10, 30]), below the plane
CASES["flat_s_union"] = (b("union", flat_loft, box(10.0, 30.0, -10.0, 30.0, -10.0, 0.0)),
                         exact(A_flat * L + 20.0 * 40.0 * 10.0 - 20.0 * SEG_flat))
# fin covering all three knots
CASES["flat_s_union_full"] = (b("union", flat_loft, box(10.0, 30.0, -30.0, 30.0, -10.0, 0.0)),
                              exact(A_flat * L + 20.0 * 60.0 * 10.0 - 20.0 * SEG_flat))
# the bulge cut away by a box below the plane
CASES["flat_s_sub"] = (b("subtract", flat_loft, box(10.0, 30.0, -10.0, 30.0, -5.0, 0.0)),
                       exact(A_flat * L - 20.0 * SEG_flat))
# two fins (two leaves on one plane, m012 has ten)
CASES["flat_s_union2"] = (b("union", b("union", flat_loft, box(10.0, 30.0, -10.0, 30.0, -10.0, 0.0)),
                                box(50.0, 70.0, -10.0, 30.0, -10.0, 0.0)),
                          exact(A_flat * L + 2 * (20.0 * 40.0 * 10.0 - 20.0 * SEG_flat)))

# the flat_s family rotated 45 degrees about x (m012's plane is at 45 deg)
def rot_x(seg, ang):
    c, s_ = math.cos(ang), math.sin(ang)
    f = lambda p: [p[0], c * p[1] - s_ * p[2], s_ * p[1] + c * p[2]]
    out = dict(seg, points=[f(p) for p in seg["points"]])
    out["net"] = dict(seg["net"], control_points=[f(p) for p in seg["net"]["control_points"]])
    return out


def rbox(x0, x1, y0, y1, z0, z1, ang):
    """box() rotated by `ang` about the x axis (local frame, then rotated)."""
    c, s_ = math.cos(ang), math.sin(ang)
    pts = [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]]
    prof = [{"kind": "line", "a": pts[i], "b": pts[(i + 1) % 4]} for i in range(4)]
    return {"part": {"solid": {"kind": "prism", "profile": prof, "amount": z1 - z0, "both": False},
                     "x": 0.0, "y": -s_ * z0, "z": c * z0, "rz": 0.0,
                     "rotation": {"x_dir": [1.0, 0.0, 0.0], "y_dir": [0.0, c, s_], "z_dir": [0.0, -s_, c]}}}


for deg in (45,):
    a_ = math.radians(deg)
    rl = loft_sections([[rot_x(sg, a_) for sg in flat_s(0.0)], [rot_x(sg, a_) for sg in flat_s(L)]])
    CASES[f"flat_s{deg}_solid"] = (rl, exact(A_flat * L))
    CASES[f"flat_s{deg}_box"] = (rbox(10.0, 30.0, -10.0, 30.0, -10.0, 0.0, a_), exact(20.0 * 40.0 * 10.0))
    CASES[f"flat_s{deg}_union"] = (b("union", rl, rbox(10.0, 30.0, -10.0, 30.0, -10.0, 0.0, a_)),
                                   exact(A_flat * L + 20.0 * 40.0 * 10.0 - 20.0 * SEG_flat))
    CASES[f"flat_s{deg}_sub"] = (b("subtract", rl, rbox(10.0, 30.0, -10.0, 30.0, -5.0, 0.0, a_)),
                                 exact(A_flat * L - 20.0 * SEG_flat))

# fins on the INTERIOR side (m012: the fin's cap lies in the flat plane and
# the fin runs into the pipe): box y in [-10, 10], z in [0, 10]. Arc P0->P1
# (sag +s) bulges up through the box for y in [-10, 0]: that sliver of the
# box is outside the loft.
def flat_clip_area(s=0.7, c=10.0, y0=-10.0, y1=0.0):
    import numpy as np
    r = (c * c + s * s) / (2 * s)
    xg, wg = np.polynomial.legendre.leggauss(60)
    ys = 0.5 * (y1 - y0) * xg + 0.5 * (y1 + y0)
    h = np.sqrt(r * r - (ys + 10.0) ** 2) - (r - s)
    return float(0.5 * (y1 - y0) * (wg * h).sum())


CLIP_flat = flat_clip_area()
CASES["flat_s_in_union"] = (b("union", flat_loft, box(10.0, 30.0, -10.0, 10.0, 0.0, 10.0)),
                            exact(A_flat * L + 20.0 * CLIP_flat))
CASES["flat_s_in_sub"] = (b("subtract", flat_loft, box(10.0, 30.0, -10.0, 10.0, 0.0, 10.0)),
                          exact(A_flat * L - (20.0 * 20.0 * 10.0 - 20.0 * CLIP_flat)))
CASES["flat_s_in_int"] = (b("intersect", flat_loft, box(10.0, 30.0, -10.0, 10.0, 0.0, 10.0)),
                          exact(20.0 * 20.0 * 10.0 - 20.0 * CLIP_flat))
# the fin straddling the end station (m012's fin crosses the pipe's cap plane)
CASES["flat_s_in_end"] = (b("union", flat_loft, box(-10.0, 10.0, -10.0, 10.0, 0.0, 10.0)),
                          exact(A_flat * L + 10.0 * 20.0 * 10.0 + 10.0 * CLIP_flat))

# tangent line contact (m012 knot 10, 2026-11-22): the profile's bottom is a
# circle of radius RT whose apex touches z = 0 from below at y = 0, so the
# plane z = 0 is TANGENT to the band along a generator. Split at the apex
# (two arcs: the generator is an authored edge) or one arc (a face interior).
RT = 100.0
HT = RT - math.sqrt(RT * RT - 400.0)  # reset per radius below


def touch(x, split):
    def sag_of(p, q):
        c = 0.5 * math.hypot(q[0] - p[0], q[1] - p[1])
        return RT - math.sqrt(RT * RT - c * c)
    P0, P1, P2 = (-20.0, -HT), (0.0, 0.0), (20.0, -HT)
    bottom = ([arc_seg(x, P0, P1, sag_of(P0, P1)), arc_seg(x, P1, P2, sag_of(P1, P2))] if split
              else [arc_seg(x, P0, P2, sag_of(P0, P2))])
    return bottom + [arc_seg(x, P2, (20.0, 30.0), 2.0), arc_seg(x, (20.0, 30.0), (-20.0, 30.0), 3.0),
                     arc_seg(x, (-20.0, 30.0), P0, 2.0)]


def below_apex_area(y0, y1):
    import numpy as np
    xg, wg = np.polynomial.legendre.leggauss(60)
    ys = 0.5 * (y1 - y0) * xg + 0.5 * (y1 + y0)
    return float(0.5 * (y1 - y0) * (wg * (RT - np.sqrt(RT * RT - ys * ys))).sum())


for RT, rtag in ((100.0, ""), (2000.0, "_flat"), (20000.0, "_flat2")):
  HT = RT - math.sqrt(RT * RT - 400.0)
  for split, tag0 in ((True, "edge"), (False, "face")):
      tag = tag0 + rtag
      A_t = sum(seg_area(sg) for sg in touch(0.0, split))
      tl = loft_sections([touch(0.0, split), touch(L, split)])
      CASES[f"touch_{tag}_solid"] = (tl, exact(A_t * L))
      # box above the plane: inside the loft, its bottom face touching the band
      CASES[f"touch_{tag}_in_union"] = (b("union", tl, box(10.0, 30.0, -10.0, 10.0, 0.0, 10.0)), exact(A_t * L))
      CASES[f"touch_{tag}_in_sub"] = (b("subtract", tl, box(10.0, 30.0, -10.0, 10.0, 0.0, 10.0)),
                                      exact(A_t * L - 4000.0))
      # box below the plane: its top face touches the band from outside
      CASES[f"touch_{tag}_out_union"] = (b("union", tl, box(10.0, 30.0, -10.0, 10.0, -10.0, 0.0)),
                                         exact(A_t * L + 4000.0 - 20.0 * below_apex_area(-10.0, 10.0)))

# sliver at a knot (m012 root cause, 2026-11-22): the left arc touches z = 0
# at the edge P1 = (0, 0) from below; the right arc leaves P1 tilted up by
# theta, rises above z = 0 and recrosses it at y = w (m012: w = 0.0913 mm,
# depth 5e-5 mm). A box flush on z = 0 from inside gains the sliver.
def sliver_profile(x, w, R=100.0):
    th = math.asin(w / (2 * R))
    c_ = (R * math.sin(th), -R * math.cos(th))  # right circle centre
    z2 = c_[1] + math.sqrt(R * R - (20.0 - c_[0]) ** 2)
    P0, P1, P2 = (-20.0, -(R - math.sqrt(R * R - 400.0))), (0.0, 0.0), (20.0, z2)
    sag = lambda p, q: R - math.sqrt(R * R - 0.25 * ((q[0] - p[0]) ** 2 + (q[1] - p[1]) ** 2))
    return [arc_seg(x, P0, P1, sag(P0, P1)), arc_seg(x, P1, P2, sag(P1, P2)),
            arc_seg(x, P2, (20.0, 30.0), 2.0), arc_seg(x, (20.0, 30.0), (-20.0, 30.0), 3.0),
            arc_seg(x, (-20.0, 30.0), P0, 2.0)], c_


def sliver_area(w, R=100.0):
    import numpy as np
    _, c_ = sliver_profile(0.0, w, R)
    xg, wg = np.polynomial.legendre.leggauss(60)
    ys = 0.5 * w * (xg + 1)
    return float(0.5 * w * (wg * (c_[1] + np.sqrt(R * R - (ys - c_[0]) ** 2))).sum())


for w, wtag in ((0.0913, ""), (1.0, "_wide"), (5.0, "_wider")):
    secs = sliver_profile(0.0, w)[0]
    A_s = sum(seg_area(sg) for sg in secs)
    sl = loft_sections([secs, sliver_profile(L, w)[0]])
    CASES[f"sliver{wtag}_solid"] = (sl, exact(A_s * L))
    CASES[f"sliver{wtag}_in_union"] = (b("union", sl, box(10.0, 30.0, -10.0, 10.0, 0.0, 10.0)),
                                       exact(A_s * L + 20.0 * sliver_area(w)))

# controls (w = 5): the box spans only the edge crossing, or only the trace
_sec5 = sliver_profile(0.0, 5.0)[0]
_A5 = sum(seg_area(sg) for sg in _sec5)
_sl5 = loft_sections([_sec5, sliver_profile(L, 5.0)[0]])


def _sliver_part(y0, y1, w=5.0, R=100.0):
    import numpy as np
    _, c_ = sliver_profile(0.0, w, R)
    a, b_ = max(y0, 0.0), min(y1, w)
    if b_ <= a:
        return 0.0
    xg, wg = np.polynomial.legendre.leggauss(60)
    ys = 0.5 * (b_ - a) * xg + 0.5 * (a + b_)
    return float(0.5 * (b_ - a) * (wg * (c_[1] + np.sqrt(R * R - (ys - c_[0]) ** 2))).sum())


CASES["sliver5_edge_only"] = (b("union", _sl5, box(10.0, 30.0, -10.0, 2.0, 0.0, 10.0)),
                              exact(_A5 * L + 20.0 * _sliver_part(-10.0, 2.0)))
CASES["sliver5_trace_only"] = (b("union", _sl5, box(10.0, 30.0, 2.0, 10.0, 0.0, 10.0)),
                               exact(_A5 * L + 20.0 * _sliver_part(2.0, 10.0)))

# the m012 sliver at m012's coordinates (|p| ~ 2300: the identity band
# SAME_POINT * (1 + |p|) is ~2.3e-3 mm there, above the 5e-5 mm depth)
def shifted(tree, d):
    import copy
    t = copy.deepcopy(tree)
    def walk(n):
        if "boolean" in n:
            walk(n["boolean"]["a"]); walk(n["boolean"]["b"])
        else:
            part = n["part"]
            for k, dk in zip("xyz", d):
                part[k] = part.get(k, 0.0) + dk
    walk(t)
    return t


for w, wtag in ((0.0913, ""), (1.0, "_wide")):
    secs = sliver_profile(0.0, w)[0]
    A_s = sum(seg_area(sg) for sg in secs)
    sl = loft_sections([secs, sliver_profile(L, w)[0]])
    tree = b("union", sl, box(10.0, 30.0, -10.0, 10.0, 0.0, 10.0))
    CASES[f"sliver{wtag}_far"] = (shifted(tree, (-2300.0, 170.0, 311.0)), exact(A_s * L + 20.0 * sliver_area(w)))
    CASES[f"sliver{wtag}_far_solid"] = (shifted(sl, (-2300.0, 170.0, 311.0)), exact(A_s * L))

RELATIONS = {
    # name -> (tree_a, tree_b, kind): kind "equal" (|a-b| <= 1e-6 rel)
    "window_mirror": (b("intersect", shell, win_p), b("intersect", shell, win_m), "equal"),
    "window_additive": (b("intersect", shell, win_p),
                        ("diff", b("intersect", loft(body_out), win_p), b("intersect", loft(body_in), win_p)),
                        "equal"),
    "offset_mirror": (b("subtract", loft(outer), loft(inner_off)),
                      b("subtract", loft(outer), loft([(0.0, -15.0, 0.0, 30.0), (L, -15.0, 0.0, 30.0)])), "equal"),
    # a mirrored half against its direct twin, each cut by the same box
    "slab_additive": (CORNER, ("diff", b("intersect", loft(outer), slab2), b("intersect", loft(ring_in), slab2)), "equal"),
    "half_mirror": (b("intersect", loft_lr(outer, True), box(20.0, 60.0, -60.0, 0.0, -20.0, 20.0)),
                    b("intersect", loft_lr(outer, False), box(20.0, 60.0, 0.0, 60.0, -20.0, 20.0)), "equal"),
}

# hypercar body m0 reduction (2026-11-23): shell - cutter refuses R6 while
# each skin - cutter constructs. The cutter spans exactly the loft's x range
# with vertical faces IN both end-cap planes and kinks at the stations; the
# rings are few long curved spans (BARE bumpy), so chord sag is mm-scale.
# (O - I) - C has the volume of (O - C) - (I - C) since I is inside O.
for BARE, btag in ((True, "_bare"), (False, "")):
    _o = loft_sections([bumpy(0.0, 1.0), bumpy(L, 1.0)])
    _i = loft_sections([bumpy(0.0, 0.8), bumpy(L, 0.8)])
    # h1 = 12 passes exactly through the bumpy ring vertex (25, 12) at x = L
    # (cutter edge through the loft's longitudinal edge): kept as "_vtx".
    for h0, h1, ctag in ((20.0, 15.0, ""), (20.0, 20.0, "_flat"), (20.0, 12.0, "_vtx")):
        _c = xz_prism([(0.0, h0), (L, h1), (L, -100.0), (0.0, -100.0)])
        RELATIONS[f"capcut{ctag}{btag}"] = (b("subtract", b("subtract", _o, _i), _c),
                                            ("diff", b("subtract", _o, _c), b("subtract", _i, _c)), "equal")
BARE = False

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
