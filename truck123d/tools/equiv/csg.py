"""Point membership for a realize tree, computed without the kernel's
boolean pipeline.

A tree node maps to a vectorised predicate `inside(P) -> bool[N]` over world
points `P` (shape N x 3). Primitive leaves are tested analytically in their
local frame. A leaf kind with no closed-form test here (lofts, sweeps, trim
prisms, blend and shell rewrites, ...) is *opaque*: its membership comes from
the kernel's own realization of that subtree alone, through a triangle mesh.
Each opaque subtree is listed so a report can say how independent it was.

Conventions follow the tree vocabulary (`truck123d/src/bd_bridge.rs`):
box, cylinder and cone are centred on the local origin; a part is placed as
`translate . mirror . R . diag(scale)`; a boolean node's optional placement
applies the same map to its result.
"""
from __future__ import annotations

import math

import numpy as np

# Chord samples per full turn when a curved profile edge is flattened for the
# 2-D containment test. The sag at radius r is r * (1 - cos(pi / ARC_STEPS)),
# about 2.4e-6 r, far under any band a comparison uses.
ARC_STEPS = 2048


class Opaque(Exception):
    """A node this module cannot test in closed form."""


# --------------------------------------------------------------------------
# placement


def _mirror_matrix(axis):
    m = np.eye(3)
    if axis:
        m["xyz".index(axis), "xyz".index(axis)] = -1.0
    return m


def placement_matrix(spec):
    """(A, t) with world = A @ local + t, from a part spec or a boolean
    placement record."""
    scale = np.diag(spec.get("scale") or [1.0, 1.0, 1.0])
    rot = spec.get("rotation")
    if rot:
        r = np.column_stack([rot["x_dir"], rot["y_dir"], rot["z_dir"]]).astype(float)
    else:
        a = math.radians(spec.get("rz", 0.0) or 0.0)
        c, s = math.cos(a), math.sin(a)
        r = np.array([[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]])
    a = _mirror_matrix(spec.get("mirror")) @ r @ scale
    t = np.array([spec.get("x", 0.0), spec.get("y", 0.0), spec.get("z", 0.0)], float)
    return a, t


def to_local(points, a, t):
    return np.linalg.solve(a, (points - t).T).T


# --------------------------------------------------------------------------
# 2-D profiles


def _arc_points(center, radius, normal, x_dir, start, end):
    n = np.asarray(normal, float)
    n /= np.linalg.norm(n)
    x = np.asarray(x_dir, float)
    x /= np.linalg.norm(x)
    y = np.cross(n, x)
    sweep = end - start
    steps = max(8, int(math.ceil(abs(sweep) / 360.0 * ARC_STEPS)))
    ang = np.radians(np.linspace(start, end, steps + 1))
    return np.asarray(center, float) + radius * (np.outer(np.cos(ang), x) + np.outer(np.sin(ang), y))


def _in_plane_basis(normal):
    n = np.asarray(normal, float)
    n /= np.linalg.norm(n)
    helper = np.array([1.0, 0.0, 0.0]) if abs(n[0]) < 0.9 else np.array([0.0, 1.0, 0.0])
    x = np.cross(helper, n)
    x /= np.linalg.norm(x)
    return x, np.cross(n, x)


def ring_points(edges, approx):
    """A closed 3-D ring as a point list (last point not repeated). Spline
    edges use their interpolation samples as a polyline and mark the leaf
    approximate in `approx`."""
    pts = []
    for e in edges:
        kind = e.get("kind") or next(iter(e))
        body = e if "kind" in e else e[kind]
        kind = kind.lower()
        if kind == "line":
            seg = np.array([body["a"], body["b"]], float)
        elif kind == "spline":
            seg = np.asarray(body["points"], float)
            approx.append("spline profile edge sampled as a polyline")
        elif kind == "arc":
            seg = _arc_points(body["center"], body["radius"], body["normal"], body["x_dir"],
                              body["start_angle"], body["end_angle"])
        elif kind == "circle":
            x, _ = _in_plane_basis(body["normal"])
            seg = _arc_points(body["center"], body["radius"], body["normal"], x, 0.0, 360.0)
        elif kind == "ellipse":
            n = np.asarray(body["normal"], float)
            n /= np.linalg.norm(n)
            x = np.asarray(body["x_dir"], float)
            x /= np.linalg.norm(x)
            y = np.cross(n, x)
            ang = np.linspace(0.0, 2 * math.pi, ARC_STEPS + 1)
            seg = (np.asarray(body["center"], float) + body["x_radius"] * np.outer(np.cos(ang), x)
                   + body["y_radius"] * np.outer(np.sin(ang), y))
        else:
            raise Opaque(f"profile edge kind {kind}")
        if pts and np.allclose(pts[-1], seg[0]):
            seg = seg[1:]
        pts.extend(seg)
    if len(pts) > 1 and np.allclose(pts[0], pts[-1]):
        pts.pop()
    return np.asarray(pts, float)


def newell(pts):
    nxt = np.roll(pts, -1, axis=0)
    return np.array([
        np.sum((pts[:, 1] - nxt[:, 1]) * (pts[:, 2] + nxt[:, 2])),
        np.sum((pts[:, 2] - nxt[:, 2]) * (pts[:, 0] + nxt[:, 0])),
        np.sum((pts[:, 0] - nxt[:, 0]) * (pts[:, 1] + nxt[:, 1])),
    ])


def in_polygon(q, poly):
    """Even-odd containment of 2-D points `q` (N x 2) in a closed polygon."""
    x, y = q[:, 0][:, None], q[:, 1][:, None]
    x0, y0 = poly[:, 0][None, :], poly[:, 1][None, :]
    nxt = np.roll(poly, -1, axis=0)
    x1, y1 = nxt[:, 0][None, :], nxt[:, 1][None, :]
    straddle = (y0 > y) != (y1 > y)
    with np.errstate(divide="ignore", invalid="ignore"):
        xc = x0 + (y - y0) * (x1 - x0) / (y1 - y0)
    return np.count_nonzero(straddle & (x < xc), axis=1) % 2 == 1


def _chunked(fn, points, chunk=4096):
    out = np.zeros(len(points), bool)
    for i in range(0, len(points), chunk):
        out[i:i + chunk] = fn(points[i:i + chunk])
    return out


def prism_inside(spec, approx):
    outer = ring_points(spec["profile"], approx)
    holes = [ring_points(h, approx) for h in spec.get("holes", [])]
    n = newell(outer)
    n /= np.linalg.norm(n)
    origin = outer[0]
    x, y = _in_plane_basis(n)
    basis = np.column_stack([x, y])
    poly = (outer - origin) @ basis
    hole_polys = [(h - origin) @ basis for h in holes]
    amount = float(spec["amount"])
    lo, hi = (-abs(amount), abs(amount)) if spec.get("both") else (min(0.0, amount), max(0.0, amount))

    def inside(p):
        d = p - origin
        h = d @ n
        q = d @ basis
        res = (h >= lo) & (h <= hi) & in_polygon(q, poly)
        for hp in hole_polys:
            res &= ~in_polygon(q, hp)
        return res

    return lambda p: _chunked(inside, p)


def lathe_ring(edges, approx):
    pts = []
    for e in edges:
        kind = e.get("kind") or next(iter(e))
        body = e if "kind" in e else e[kind]
        kind = kind.lower()
        if kind == "line":
            seg = np.array([body["a"], body["b"]], float)
        elif kind == "spline":
            seg = np.asarray(body["points"], float)
            approx.append("spline lathe edge sampled as a polyline")
        else:
            raise Opaque(f"lathe edge kind {kind}")
        if pts and np.allclose(pts[-1], seg[0]):
            seg = seg[1:]
        pts.extend(seg)
    if len(pts) > 1 and np.allclose(pts[0], pts[-1]):
        pts.pop()
    return np.asarray(pts, float)


def lathe_inside(spec, approx):
    outer = lathe_ring(spec["profile"], approx)
    holes = [lathe_ring(h, approx) for h in spec.get("holes", [])]
    arc = float(spec["arc_deg"])
    start = float(spec.get("start_deg", 0.0) or 0.0)

    def inside(p):
        r = np.hypot(p[:, 0], p[:, 1])
        q = np.column_stack([r, p[:, 2]])
        res = in_polygon(q, outer)
        for h in holes:
            res &= ~in_polygon(q, h)
        if arc < 360.0:
            ang = (np.degrees(np.arctan2(p[:, 1], p[:, 0])) - start) % 360.0
            res &= ang <= arc
        return res

    return lambda p: _chunked(inside, p)


# --------------------------------------------------------------------------
# solids


def solid_inside(solid, approx):
    kind = solid["kind"]
    if kind == "box":
        h = np.array([solid["length"], solid["width"], solid["height"]]) / 2
        return lambda p: np.all(np.abs(p) <= h, axis=1)
    if kind == "cylinder":
        r, hh = solid["radius"], solid["height"] / 2
        ax = "xyz".index(solid.get("axis", "z") or "z")
        others = [i for i in range(3) if i != ax]
        return lambda p: (np.abs(p[:, ax]) <= hh) & (p[:, others[0]] ** 2 + p[:, others[1]] ** 2 <= r * r)
    if kind == "cone":
        rb, rt, hh = solid["bottom_radius"], solid["top_radius"], solid["height"] / 2

        def cone(p):
            s = (p[:, 2] + hh) / (2 * hh)
            rad = rb + (rt - rb) * s
            return (np.abs(p[:, 2]) <= hh) & (p[:, 0] ** 2 + p[:, 1] ** 2 <= rad * rad)

        return cone
    if kind == "sphere":
        r = solid["radius"]
        return lambda p: np.sum(p * p, axis=1) <= r * r
    if kind == "torus":
        big, small = solid["major"], solid["minor"]
        return lambda p: (np.hypot(p[:, 0], p[:, 1]) - big) ** 2 + p[:, 2] ** 2 <= small * small
    if kind in ("prism", "section_prism"):
        return prism_inside(solid, approx)
    if kind in ("lathe", "section_lathe"):
        return lathe_inside(solid, approx)
    raise Opaque(f"solid kind {kind}")


class Oracle:
    """Membership of a whole tree. `opaque_fn(node) -> inside(P)` supplies
    the subtrees this module cannot test (normally a kernel mesh of that
    subtree alone)."""

    def __init__(self, tree, opaque_fn=None):
        self.opaque = []   # (path, reason) for each subtree taken from the kernel
        self.approx = []   # approximation notes for analytic leaves
        self.leaves = 0
        self._opaque_fn = opaque_fn
        self.inside = self._compile(tree, "root")

    def _compile(self, node, path):
        if "part" in node:
            part = node["part"]
            self.leaves += 1
            try:
                local = solid_inside(part["solid"], self.approx)
            except Opaque as exc:
                return self._take_opaque(node, path, str(exc))
            a, t = placement_matrix(part)
            return lambda p, f=local, a=a, t=t: f(to_local(p, a, t))
        if "boolean" in node:
            b = node["boolean"]
            fa = self._compile(b["a"], path + ".a")
            fb = self._compile(b["b"], path + ".b")
            mode = b["mode"]
            if mode == "union":
                f = lambda p: fa(p) | fb(p)
            elif mode == "subtract":
                f = lambda p: fa(p) & ~fb(p)
            elif mode == "intersect":
                f = lambda p: fa(p) & fb(p)
            else:
                return self._take_opaque(node, path, f"boolean mode {mode}")
            if node.get("placement"):
                a, t = placement_matrix(node["placement"])
                return lambda p, f=f, a=a, t=t: f(to_local(p, a, t))
            return f
        if "group" in node:
            fs = [self._compile(c, f"{path}.g{i}") for i, c in enumerate(node["group"])]

            def group(p):
                out = np.zeros(len(p), bool)
                for f in fs:
                    out |= f(p)
                return out

            return group
        kind = next(iter(node))
        self.leaves += 1
        return self._take_opaque(node, path, f"node kind {kind}")

    def _take_opaque(self, node, path, reason):
        if self._opaque_fn is None:
            raise Opaque(f"{path}: {reason}")
        self.opaque.append((path, reason))
        return self._opaque_fn(node)


# --------------------------------------------------------------------------
# bounds


def solid_local_bbox(solid, approx):
    kind = solid["kind"]
    if kind == "box":
        h = np.array([solid["length"], solid["width"], solid["height"]]) / 2
        return -h, h
    if kind == "cylinder":
        r, hh = solid["radius"], solid["height"] / 2
        ax = "xyz".index(solid.get("axis", "z") or "z")
        h = np.array([r, r, r], float)
        h[ax] = hh
        return -h, h
    if kind == "cone":
        r = max(solid["bottom_radius"], solid["top_radius"])
        h = np.array([r, r, solid["height"] / 2])
        return -h, h
    if kind == "sphere":
        r = solid["radius"]
        return -np.full(3, r), np.full(3, r)
    if kind == "torus":
        r = solid["major"] + solid["minor"]
        h = np.array([r, r, solid["minor"]])
        return -h, h
    if kind in ("prism", "section_prism"):
        outer = ring_points(solid["profile"], approx)
        n = newell(outer)
        n /= np.linalg.norm(n)
        amount = float(solid["amount"])
        lo, hi = (-abs(amount), abs(amount)) if solid.get("both") else (min(0.0, amount), max(0.0, amount))
        pts = np.concatenate([outer + lo * n, outer + hi * n])
        return pts.min(axis=0), pts.max(axis=0)
    if kind in ("lathe", "section_lathe"):
        ring = lathe_ring(solid["profile"], approx)
        r = float(np.max(np.abs(ring[:, 0])))
        return np.array([-r, -r, ring[:, 1].min()]), np.array([r, r, ring[:, 1].max()])
    raise Opaque(f"solid kind {kind}")


def _box_corners(lo, hi):
    return np.array([[x, y, z] for x in (lo[0], hi[0]) for y in (lo[1], hi[1]) for z in (lo[2], hi[2])])


def node_bounds(node, opaque_bounds=None):
    """A box containing every leaf of `node` (a superset of the solid)."""
    if "part" in node:
        part = node["part"]
        try:
            lo, hi = solid_local_bbox(part["solid"], [])
        except Opaque:
            if opaque_bounds is None:
                raise
            return opaque_bounds(node)
        a, t = placement_matrix(part)
        pts = _box_corners(lo, hi) @ a.T + t
        return pts.min(axis=0), pts.max(axis=0)
    if "boolean" in node:
        la, ha = node_bounds(node["boolean"]["a"], opaque_bounds)
        lb, hb = node_bounds(node["boolean"]["b"], opaque_bounds)
        lo, hi = np.minimum(la, lb), np.maximum(ha, hb)
        if node.get("placement"):
            a, t = placement_matrix(node["placement"])
            pts = _box_corners(lo, hi) @ a.T + t
            lo, hi = pts.min(axis=0), pts.max(axis=0)
        return lo, hi
    if "group" in node:
        boxes = [node_bounds(c, opaque_bounds) for c in node["group"]]
        return np.min([b[0] for b in boxes], axis=0), np.max([b[1] for b in boxes], axis=0)
    if opaque_bounds is None:
        raise Opaque(f"node kind {next(iter(node))}")
    return opaque_bounds(node)
