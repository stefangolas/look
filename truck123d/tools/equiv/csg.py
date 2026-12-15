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
    raw_scale = spec.get("scale") or [1.0, 1.0, 1.0]
    if len(raw_scale) != 3 or any(
        not math.isfinite(float(v)) or float(v) == 0.0 for v in raw_scale
    ):
        raise Opaque(f"singular or invalid placement scale {raw_scale}")
    scale = np.diag([float(v) for v in raw_scale])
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
    if kind == "polyhedron":
        return polyhedron_inside(solid, approx)
    raise Opaque(f"solid kind {kind}")


# --------------------------------------------------------------------------
# Polyhedron & rational quadric nets


def _bspline_basis_and_deriv(knots, degree, u):
    """1-D B-spline basis values and derivatives at scalar `u`."""
    k = np.asarray(knots, float)
    n_ctrl = len(k) - degree - 1
    if n_ctrl <= 0:
        raise ValueError("invalid B-spline knot vector")
    u_min, u_max = k[degree], k[n_ctrl]
    u = float(min(max(u, u_min), u_max))
    # Span index
    if u >= u_max:
        span = n_ctrl - 1
        while span > degree and k[span] == k[span + 1]:
            span -= 1
    else:
        span = int(np.searchsorted(k, u, side="right")) - 1
        span = max(degree, min(span, n_ctrl - 1))

    # Basis values N[0..degree] for active control points (span-degree .. span)
    ndu = np.zeros((degree + 1, degree + 1), float)
    ndu[0, 0] = 1.0
    left = np.zeros(degree + 1, float)
    right = np.zeros(degree + 1, float)
    for j in range(1, degree + 1):
        left[j] = u - k[span + 1 - j]
        right[j] = k[span + j] - u
        saved = 0.0
        for r in range(j):
            ndu[j, r] = right[r + 1] + left[j - r]
            temp = ndu[r, j - 1] / ndu[j, r] if ndu[j, r] != 0.0 else 0.0
            ndu[r, j] = saved + right[r + 1] * temp
            saved = left[j - r] * temp
        ndu[j, j] = saved

    vals = np.zeros(n_ctrl, float)
    dvals = np.zeros(n_ctrl, float)
    for r in range(degree + 1):
        vals[span - degree + r] = ndu[r, degree]
        if degree >= 1:
            d = 0.0
            if r > 0:
                dl = k[span + r] - k[span + r - degree]
                if dl != 0.0:
                    d += degree * ndu[r - 1, degree - 1] / dl
            if r < degree:
                dr = k[span + r + 1] - k[span + r + 1 - degree]
                if dr != 0.0:
                    d -= degree * ndu[r, degree - 1] / dr
            dvals[span - degree + r] = d
    return vals, dvals


def _eval_net_jet(net, u, v):
    """Evaluate `(S(u,v), dS/du, dS/dv)` on a `BsplineNetSpec` dict."""
    du = int(net["degree_u"])
    dv = int(net["degree_v"])
    ku = net["knots_u"]
    kv = net["knots_v"]
    pts = np.asarray(net["points"], float)
    wts = np.asarray(net.get("weights") or np.ones(len(pts)), float)
    cu = len(ku) - du - 1
    cv = len(kv) - dv - 1
    pts_grid = pts.reshape(cv, cu, 3)
    wts_grid = wts.reshape(cv, cu)

    bu, dbu = _bspline_basis_and_deriv(ku, du, u)
    bv, dbv = _bspline_basis_and_deriv(kv, dv, v)

    w_mat = bv[:, None] * bu[None, :] * wts_grid
    wu_mat = bv[:, None] * dbu[None, :] * wts_grid
    wv_mat = dbv[:, None] * bu[None, :] * wts_grid

    w = float(np.sum(w_mat))
    wu = float(np.sum(wu_mat))
    wv = float(np.sum(wv_mat))
    if abs(w) <= 0.0 or not math.isfinite(w):
        raise ValueError("degenerate rational net weight")

    x = np.einsum("ji,jik->k", w_mat, pts_grid)
    xu = np.einsum("ji,jik->k", wu_mat, pts_grid)
    xv = np.einsum("ji,jik->k", wv_mat, pts_grid)

    pt = x / w
    su = (xu - wu * pt) / w
    sv = (xv - wv * pt) / w
    return pt, su, sv


def _quadric_features(u):
    """Design row [x^2, y^2, z^2, xy, xz, yz, x, y, z, 1] for (N, 3) array `u`."""
    x, y, z = u[:, 0], u[:, 1], u[:, 2]
    return np.column_stack([x * x, y * y, z * z, x * y, x * z, y * z, x, y, z, np.ones_like(x)])


def _quadric_grad(q, u):
    """Gradient of Q(x,y,z) = q . [x^2,y^2,z^2,xy,xz,yz,x,y,z,1] at (3,) point `u`."""
    x, y, z = float(u[0]), float(u[1]), float(u[2])
    return np.array([
        2.0 * q[0] * x + q[3] * y + q[4] * z + q[6],
        2.0 * q[1] * y + q[3] * x + q[5] * z + q[7],
        2.0 * q[2] * z + q[4] * x + q[5] * y + q[8],
    ], float)


def infer_quadric_profile(q):
    """Classify normalized 10-coeff quadric Q <= 0 into a canonical profile name."""
    a = np.array([
        [q[0], 0.5 * q[3], 0.5 * q[4]],
        [0.5 * q[3], q[1], 0.5 * q[5]],
        [0.5 * q[4], 0.5 * q[5], q[2]],
    ], float)
    b = np.array([q[6], q[7], q[8]], float)
    c = float(q[9])
    eigvals, eigvecs = np.linalg.eigh(a)
    scale_a = max(float(np.max(np.abs(eigvals))), 1e-12)
    tol = 1e-6 * scale_a
    pos = int(np.sum(eigvals > tol))
    neg = int(np.sum(eigvals < -tol))
    zero_idx = [i for i in range(3) if abs(eigvals[i]) <= tol]

    if len(zero_idx) == 1:
        b_null = abs(float(eigvecs[:, zero_idx[0]] @ b))
        if b_null > 1e-6 * max(float(np.linalg.norm(b)), scale_a):
            if pos == 2 or neg == 2:
                return "elliptic_paraboloid"
            if pos == 1 and neg == 1:
                return "hyperbolic_paraboloid"
    if len(zero_idx) == 0:
        # Center the non-degenerate quadric: A x_0 = -b / 2, c_0 = c + 0.5 * b . x_0
        x0 = np.linalg.solve(a, -0.5 * b)
        c0 = c + 0.5 * float(b @ x0)
        # Normalize signs so Q <= 0 gives c0 < 0 or > 0 cleanly.
        if (pos == 3 and c0 < 0.0) or (neg == 3 and c0 > 0.0):
            return "ellipsoid"
        if (pos == 2 and neg == 1) or (pos == 1 and neg == 2):
            # Standardize with 2 positive eigenvalues and 1 negative eigenvalue:
            sign = 1.0 if pos == 2 else -1.0
            c_std = sign * c0
            if c_std < 0.0:
                return "hyperboloid_1sheet"
            if c_std > 0.0:
                return "hyperboloid_2sheet"
    return "quadric"


def _analyze_polyhedron_quadric(solid):
    """Extract quadric equation and planar cap half-spaces from a curved
    `SolidSpec::Polyhedron` independently of `truck123d`."""
    verts = np.asarray(solid["vertices"], float)
    faces = solid["faces"]
    nets = solid.get("nets") or []
    face_nets = solid.get("face_nets") or []
    binding_by_face = {int(b["face"]): b for b in face_nets}

    v_min = verts.min(axis=0)
    v_max = verts.max(axis=0)
    if nets:
        net_pts = np.concatenate([np.asarray(n["points"], float) for n in nets], axis=0)
        v_min = np.minimum(v_min, net_pts.min(axis=0))
        v_max = np.maximum(v_max, net_pts.max(axis=0))
    c_box = 0.5 * (v_min + v_max)
    s_box = max(float(np.max(v_max - v_min)), 1e-12)

    planar_caps = []
    curved_samples = []
    curved_mids = []  # (point, outward_normal)

    for fi, face in enumerate(faces):
        fpts = verts[face]
        n_vec = newell(fpts)
        n_len = float(np.linalg.norm(n_vec))
        bind = binding_by_face.get(fi)
        if bind is None:
            if n_len <= 0.0:
                continue
            n_unit = n_vec / n_len
            planar_caps.append((n_unit, float(n_unit @ fpts[0])))
            continue
        n_unit = n_vec / n_len if n_len > 0.0 else np.array([0.0, 0.0, 1.0])

        net = nets[int(bind["net"])]
        loop_uv = np.asarray(bind["loop_uv"], float)
        uv_min = loop_uv.min(axis=0)
        uv_max = loop_uv.max(axis=0)
        us = np.linspace(uv_min[0], uv_max[0], 7)[1:-1]
        vs = np.linspace(uv_min[1], uv_max[1], 7)[1:-1]
        grid_uv = np.array([[u, v] for u in us for v in vs], float)
        if len(loop_uv) >= 3:
            mask = in_polygon(grid_uv, loop_uv)
            if np.any(mask):
                grid_uv = grid_uv[mask]

        pts_uv = []
        for uv in grid_uv:
            p, _, _ = _eval_net_jet(net, uv[0], uv[1])
            pts_uv.append(p)
        pts_uv = np.asarray(pts_uv, float)

        # Check whether the face + its net samples are planar (e.g. O-grid disk cap)
        all_pts = np.vstack([fpts, pts_uv])
        dev = float(np.max(np.abs((all_pts - fpts[0]) @ n_unit)))
        if dev <= 1e-7 * s_box:
            planar_caps.append((n_unit, float(n_unit @ fpts[0])))
            continue

        # Curved quadric face: collect samples and oriented mid-point normal
        curved_samples.append(pts_uv)
        uv_mid = loop_uv.mean(axis=0)
        p_mid, su, sv = _eval_net_jet(net, uv_mid[0], uv_mid[1])
        n_surf = np.cross(su, sv)
        n_surf_len = float(np.linalg.norm(n_surf))
        if n_surf_len > 0.0:
            n_surf /= n_surf_len
            if float(n_surf @ n_unit) < 0.0:
                n_surf = -n_surf
            curved_mids.append((p_mid, n_surf))

    if not curved_samples:
        return None, planar_caps, c_box, s_box, "planar"

    p_surf = np.vstack(curved_samples)
    u_surf = (p_surf - c_box) / s_box
    design = _quadric_features(u_surf)
    _, svals, vt = np.linalg.svd(design, full_matrices=False)
    q = vt[-1].copy()
    max_res = float(np.max(np.abs(design @ q))) / max(float(np.linalg.norm(q)), 1e-12)
    if max_res > 1e-7 or svals[-1] > 1e-6 * svals[0]:
        raise Opaque(f"polyhedron curved surface is not a quadric (res={max_res:.2e})")

    # Fix sign of Q so Q <= 0 is the interior using outward normals at patch midpoints.
    sign_score = 0.0
    for p_mid, n_surf in curved_mids:
        g = _quadric_grad(q, (p_mid - c_box) / s_box)
        sign_score += float(g @ n_surf)
    if sign_score < 0.0:
        q = -q
    for p_mid, n_surf in curved_mids:
        g = _quadric_grad(q, (p_mid - c_box) / s_box)
        if float(g @ n_surf) <= 0.0:
            raise Opaque("polyhedron quadric face normals disagree on orientation")

    # Keep only planar caps that act as supporting half-spaces for the solid
    test_pts = np.vstack([verts, p_surf])
    cap_normals = []
    cap_offsets = []
    for n_unit, d_off in planar_caps:
        if float(np.max(test_pts @ n_unit - d_off)) > 1e-6 * s_box:
            raise Opaque("polyhedron has non-supporting planar faces alongside curved quadrics")
        # Deduplicate nearly identical half-spaces
        if not any(
            np.linalg.norm(n_unit - nc) < 1e-9 and abs(d_off - dc) < 1e-9 * s_box
            for nc, dc in zip(cap_normals, cap_offsets)
        ):
            cap_normals.append(n_unit)
            cap_offsets.append(d_off)

    profile = infer_quadric_profile(q)
    caps = (np.asarray(cap_normals, float), np.asarray(cap_offsets, float)) if cap_normals else None
    return q, caps, c_box, s_box, profile


def _planar_polyhedron_inside(verts, faces):
    """Closed planar polyhedron containment via half-spaces if convex, else ray parity."""
    normals = []
    offsets = []
    for face in faces:
        fpts = verts[face]
        n = newell(fpts)
        nl = float(np.linalg.norm(n))
        if nl <= 0.0:
            continue
        nu = n / nl
        normals.append(nu)
        offsets.append(float(nu @ fpts[0]))
    scale = max(float(np.max(verts.max(axis=0) - verts.min(axis=0))), 1e-12)
    n_arr = np.asarray(normals, float)
    d_arr = np.asarray(offsets, float)
    if len(n_arr) and float(np.max(verts @ n_arr.T - d_arr)) <= 1e-7 * scale:
        return lambda p: np.all(p @ n_arr.T <= d_arr, axis=1)

    # General fan triangulation + +X ray parity (chunked)
    tris = []
    for face in faces:
        for k in range(1, len(face) - 1):
            tris.append([face[0], face[k], face[k + 1]])
    tri_pts = verts[np.asarray(tris, int)]  # (T, 3, 3)
    v0, v1, v2 = tri_pts[:, 0], tri_pts[:, 1], tri_pts[:, 2]
    e1, e2 = v1 - v0, v2 - v0

    def inside_chunk(p):
        # Moller-Trumbore ray along +X = (1, 0, 0)
        # h = d x e2 = (0, -e2_z, e2_y)
        h = np.column_stack([np.zeros(len(e2)), -e2[:, 2], e2[:, 1]])
        a = np.sum(e1 * h, axis=1)
        valid = np.abs(a) > 1e-15
        inv_a = np.where(valid, 1.0 / np.where(valid, a, 1.0), 0.0)
        counts = np.zeros(len(p), int)
        for i, pt in enumerate(p):
            s = pt - v0
            u = inv_a * np.sum(s * h, axis=1)
            q = np.cross(s, e1)
            v = inv_a * q[:, 0]
            t = inv_a * np.sum(e2 * q, axis=1)
            hit = valid & (u >= 0.0) & (v >= 0.0) & (u + v <= 1.0) & (t > 0.0)
            counts[i] = int(np.count_nonzero(hit))
        return counts % 2 == 1

    return lambda p: _chunked(inside_chunk, p)


def polyhedron_inside(solid, _approx):
    """Independent containment predicate for `SolidSpec::Polyhedron`, including
    exact quadric profiles (`elliptic_paraboloid`, `hyperbolic_paraboloid`,
    `hyperboloid_1sheet`, `hyperboloid_2sheet`) inferred from `face_nets`."""
    q, caps, c_box, s_box, _profile = _analyze_polyhedron_quadric(solid)
    if q is None:
        verts = np.asarray(solid["vertices"], float)
        return _planar_polyhedron_inside(verts, solid["faces"])

    def inside(p):
        u = (p - c_box) / s_box
        res = _quadric_features(u) @ q <= 0.0
        if caps is not None:
            n_arr, d_arr = caps
            res &= np.all(p @ n_arr.T <= d_arr, axis=1)
        return res

    return lambda p: _chunked(inside, p)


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
    if kind == "polyhedron":
        pts = np.asarray(solid["vertices"], float)
        nets = solid.get("nets") or []
        if nets:
            net_pts = np.concatenate([np.asarray(n["points"], float) for n in nets], axis=0)
            pts = np.vstack([pts, net_pts])
        return pts.min(axis=0), pts.max(axis=0)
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
