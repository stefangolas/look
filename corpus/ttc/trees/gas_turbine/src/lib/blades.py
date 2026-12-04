"""Closed bladed-row boundaries carrying exact multi-span B-spline blade faces
and C3 variable-radius root/tip fillets."""
from collections import defaultdict
from math import atan2, cos, dist, hypot, pi, sin, sqrt, tau
import numpy as np
from cadgen import build123d as bd
from .params import BORE, metal

AXES = dict(axis=[0, 0, 1], u_axis=[1, 0, 0], v_axis=[0, 1, 0])
START, END = 0.01, 0.99

FIT_TOL = 0.002


def _bspline_basis(knots, deg, t):
    """Evaluate all B-spline basis functions of degree `deg` at `t`."""
    n = len(knots) - deg - 1
    if t <= knots[deg]:
        out = np.zeros(n)
        out[0] = 1.0
        return out
    if t >= knots[n]:
        out = np.zeros(n)
        out[-1] = 1.0
        return out
    N = np.zeros(len(knots) - 1)
    for i in range(len(knots) - 1):
        if knots[i] <= t < knots[i + 1]:
            N[i] = 1.0
    for p in range(1, deg + 1):
        next_N = np.zeros(len(knots) - 1 - p)
        for i in range(len(next_N)):
            d1 = knots[i + p] - knots[i]
            d2 = knots[i + p + 1] - knots[i + 1]
            v = 0.0
            if d1 > 0.0:
                v += ((t - knots[i]) / d1) * N[i]
            if d2 > 0.0:
                v += ((knots[i + p + 1] - t) / d2) * N[i + 1]
            next_N[i] = v
        N = next_N
    return N[:n]


def _clamped_knots(breaks, deg=3):
    return [0.0] * deg + list(breaks) + [1.0] * deg


def _greville(knots, deg=3):
    n = len(knots) - deg - 1
    return [sum(knots[i + 1 : i + deg + 1]) / deg for i in range(n)]


def eval_bspline(spec, u, v):
    """Evaluate a multi-span cubic B-spline spec dict at `(u, v) in [0, 1]^2`."""
    bu = _bspline_basis(spec["knots_u"], spec["degree_u"], float(u))
    bv = _bspline_basis(spec["knots_v"], spec["degree_v"], float(v))
    grid = np.asarray(spec["grid"], dtype=float)
    pt = np.tensordot(bv, np.tensordot(bu, grid, axes=([0], [1])), axes=([0], [0]))
    return (float(pt[0]), float(pt[1]), float(pt[2]))


def fit_bspline(point, fit_tol=FIT_TOL, u_range=(START, END)):
    """Adaptively fit a clamped bicubic B-spline to `point(u, v)` until the
    sampled deviation over `[u_range[0], u_range[1]] x [0, 1]` meets `fit_tol`.

    Returns a `dict(kind="bspline", ...)` carrying `fit_error` and `grade`.
    """
    deg = 3
    # Cluster initial chordwise knots near u = 0 to capture sqrt(u) leading edges.
    u_breaks = [0.0, 0.015, 0.045, 0.11, 0.22, 0.38, 0.58, 0.78, 1.0]
    v_breaks = [0.0, 0.25, 0.5, 0.75, 1.0]

    u_lo, u_hi = u_range
    probe_u = [u_lo + (u_hi - u_lo) * i / 36 for i in range(37)]
    probe_v = [j / 14 for j in range(15)]
    probe_exact = np.array(
        [[point(u, v) for u in probe_u] for v in probe_v], dtype=float
    )

    spec = None
    max_err = float("inf")
    for _ in range(6):
        ku = _clamped_knots(u_breaks, deg)
        kv = _clamped_knots(v_breaks, deg)
        xu = _greville(ku, deg)
        xv = _greville(kv, deg)
        mu = np.array([_bspline_basis(ku, deg, t) for t in xu], dtype=float)
        mv = np.array([_bspline_basis(kv, deg, t) for t in xv], dtype=float)
        samples = np.array(
            [[point(u, v) for u in xu] for v in xv], dtype=float
        )
        # Solve tensor-product interpolation: M_v * C * M_u^T = samples.
        nu, nv = len(xu), len(xv)
        tmp = np.zeros((nv, nu, 3), dtype=float)
        for j in range(nv):
            tmp[j] = np.linalg.solve(mu, samples[j])
        ctrl = np.zeros((nv, nu, 3), dtype=float)
        for i in range(nu):
            ctrl[:, i, :] = np.linalg.solve(mv, tmp[:, i, :])

        bu_probe = np.array([_bspline_basis(ku, deg, u) for u in probe_u], dtype=float)
        bv_probe = np.array([_bspline_basis(kv, deg, v) for v in probe_v], dtype=float)
        fitted = np.einsum("ai,bj,jik->bak", bu_probe, bv_probe, ctrl)
        errs = np.linalg.norm(fitted - probe_exact, axis=2)
        worst_idx = np.unravel_index(int(np.argmax(errs)), errs.shape)
        max_err = float(errs[worst_idx])

        spec = dict(
            kind="bspline",
            degree_u=deg,
            degree_v=deg,
            knots_u=ku,
            knots_v=kv,
            grid=ctrl.tolist(),
            fit_error=max_err,
            grade="sampled_bound",
        )
        if max_err <= fit_tol:
            break
        # Bisect the worst knot span in u and (if needed) v.
        wu = probe_u[worst_idx[1]]
        wv = probe_v[worst_idx[0]]
        for idx in range(len(u_breaks) - 1):
            if u_breaks[idx] <= wu <= u_breaks[idx + 1]:
                mid = 0.5 * (u_breaks[idx] + u_breaks[idx + 1])
                if mid - u_breaks[idx] > 1e-4:
                    u_breaks.insert(idx + 1, mid)
                break
        if len(v_breaks) < 12:
            for idx in range(len(v_breaks) - 1):
                if v_breaks[idx] <= wv <= v_breaks[idx + 1]:
                    mid = 0.5 * (v_breaks[idx] + v_breaks[idx + 1])
                    if mid - v_breaks[idx] > 1e-3:
                        v_breaks.insert(idx + 1, mid)
                    break
    return spec


def bezier_grid(point):
    def controls(q):
        return [
            q[0],
            [(-5 * a + 18 * b - 9 * c + 2 * d) / 6 for a, b, c, d in zip(*q)],
            [(2 * a - 9 * b + 18 * c - 5 * d) / 6 for a, b, c, d in zip(*q)],
            q[3],
        ]

    nodes = (0, 1 / 3, 2 / 3, 1)
    rows = [controls([point(u, v) for u in nodes]) for v in nodes]
    return list(zip(*(controls(col) for col in zip(*rows))))


def evaluate(grid, u, v):
    if isinstance(grid, dict) and grid.get("kind") == "bspline":
        return eval_bspline(grid, u, v)

    def basis(t):
        return ((1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t**3)

    weights = [a * b for b in basis(v) for a in basis(u)]
    return tuple(
        sum(w * p[k] for w, p in zip(weights, (p for row in grid for p in row)))
        for k in range(3)
    )


def circle(r, theta, z):
    return (r * cos(theta), r * sin(theta), z)


def rotate(p, theta):
    x, y, z = p
    return (x * cos(theta) - y * sin(theta), x * sin(theta) + y * cos(theta), z)


def rotate_bspline_net(spec, theta):
    pts = [
        list(rotate(tuple(p), theta))
        for row in spec["grid"]
        for p in row
    ]
    return dict(
        degree_u=spec["degree_u"],
        degree_v=spec["degree_v"],
        knots_u=spec["knots_u"],
        knots_v=spec["knots_v"],
        points=pts,
        fit_error=spec.get("fit_error"),
    )


def taper(a, b, belly):
    # Cubic smoothstep plus a quartic belly; both end derivatives vanish.
    from numpy.polynomial import Polynomial

    t = Polynomial([-START / (END - START), 1 / (END - START)])
    return (
        a + (b - a) * t * t * (3 - 2 * t) + 16 * belly * t * t * (1 - t) * (1 - t)
    ).coef.tolist()


FILLET_STEPS = 8
SPAN_STEPS = 8
PASSAGE_STEPS = 10


def arc(s, n=FILLET_STEPS):
    def point(t):
        a = t * s["angle"]
        return tuple(
            c + s["circle_radius"] * (cos(a) * x + sin(a) * y)
            for c, x, y in zip(s["circle_center"], s["e0"], s["e1"])
        )

    return [
        tuple(s["contacts"][0]),
        *(point(i / n) for i in range(1, n)),
        tuple(s["contacts"][1]),
    ]


class Boundary:
    """Share IDs at authored seams, carry retained curved B-spline nets on
    blade faces, and require two uses of every boundary edge."""

    def __init__(self):
        self.vertices = []
        self.faces = []
        self.ids = {}
        self.nets = []
        self.face_nets = {}

    def vertex(self, p):
        if p not in self.ids:
            self.ids[p] = len(self.vertices)
            self.vertices.append(p)
        return self.ids[p]

    def add_net(self, net_spec):
        idx = len(self.nets)
        self.nets.append(net_spec)
        return idx

    def curved_face(self, points, net_id, loop_uv):
        fi = len(self.faces)
        self.faces.append([self.vertex(p) for p in points])
        self.face_nets[fi] = dict(face=fi, net=net_id, loop_uv=[list(uv) for uv in loop_uv])

    def tri(self, a, b, c):
        self.faces.append([self.vertex(p) for p in (a, b, c)])

    def strip(self, left, right):
        for a, b, c, d in zip(left, left[1:], right, right[1:]):
            self.tri(a, b, d)
            self.tri(a, d, c)

    def finish(self, label, color):
        uses = defaultdict(list)
        for i, f in enumerate(self.faces):
            for a, b in zip(f, f[1:] + f[:1]):
                uses[min(a, b), max(a, b)].append((i, a < b))
        neighbors = defaultdict(list)
        for edge, pair in uses.items():
            if len(pair) != 2:
                raise ValueError(f"{label}: {len(pair)} faces at edge {edge}")
            (a, u), (b, v) = pair
            neighbors[a].append((b, u == v))
            neighbors[b].append((a, u == v))
        flip = {0: False}
        todo = [0]
        while todo:
            a = todo.pop()
            for b, change in neighbors[a]:
                wanted = flip[a] ^ change
                if b in flip:
                    if flip[b] != wanted:
                        raise ValueError("nonorientable blade boundary")
                else:
                    flip[b] = wanted
                    todo.append(b)
        if len(flip) != len(self.faces):
            raise ValueError("disconnected blade boundary")
        for i, f in enumerate(self.faces):
            if flip[i]:
                f.reverse()
                if i in self.face_nets:
                    self.face_nets[i]["loop_uv"].reverse()
        volume = 0.0
        for f in self.faces:
            a = self.vertices[f[0]]
            for b_id, c_id in zip(f[1:], f[2:]):
                b, c = self.vertices[b_id], self.vertices[c_id]
                volume += sum(
                    a[k]
                    * (b[(k + 1) % 3] * c[(k + 2) % 3] - b[(k + 2) % 3] * c[(k + 1) % 3])
                    for k in range(3)
                )
        if volume < 0:
            for i, f in enumerate(self.faces):
                f.reverse()
                if i in self.face_nets:
                    self.face_nets[i]["loop_uv"].reverse()
        if self.nets:
            face_net_list = [self.face_nets[i] for i in sorted(self.face_nets)]
            solid = bd.brep_solid(self.vertices, self.faces, self.nets, face_net_list)
        else:
            solid = bd.faceted_solid(self.vertices, self.faces)
        return metal(solid, label, color)


def cylinder(r, outer=True):
    return dict(
        kind="cylinder", origin=[0, 0, 0], radius=r, outward_radial=outer, **AXES
    )


def solve_blade(point, hub, shroud, seed, law, stations, corner):
    sides = []
    root_requests = []
    feet = []
    for side in (-1, 1):
        bspline = fit_bspline(lambda u, v: point(side, u, v), fit_tol=FIT_TOL)
        support_bspline = dict(
            kind="bspline",
            degree_u=bspline["degree_u"],
            degree_v=bspline["degree_v"],
            knots_u=bspline["knots_u"],
            knots_v=bspline["knots_v"],
            grid=bspline["grid"],
        )

        def request(support, tip):
            return dict(
                left=support,
                right=support_bspline,
                signs=[1, -side],
                fixed_idx=2,
                stations=stations,
                seed=seed(side, tip),
                radius=law,
            )

        req = request(hub, False)
        bottom = bd.variable_fillet(**req)["sections"]
        top = (
            bd.variable_fillet(**request(shroud, True))["sections"] if shroud else None
        )
        rows = []
        bot_uv = []
        top_uv = []
        for i, s in enumerate(bottom):
            u, v = s["state"][2:4]
            vmax = top[i]["state"][3] if top else 1.0
            bot_uv.append((u, v))
            top_uv.append((u, vmax))
            surface = [
                eval_bspline(bspline, u, v + (vmax - v) * j / SPAN_STEPS)
                for j in range(1, SPAN_STEPS)
            ]
            end = list(reversed(arc(top[i]))) if top else [eval_bspline(bspline, u, vmax)]
            rows.append(arc(s) + surface + end)
        sides.append(
            dict(
                rows=rows,
                bspline=bspline,
                bot_uv=bot_uv,
                top_uv=top_uv,
                has_shroud=bool(shroud),
            )
        )
        root_requests.append(req)
        feet.append(bottom[-1])
    corners = []
    if corner:
        # Both terminal rolling balls touch the same plane of the radial outlet lip.
        a, b = (f["center"] for f in feet)
        dx, dy = b[0] - a[0], b[1] - a[1]
        n = (dy / hypot(dx, dy), -dx / hypot(dx, dy), 0.0)
        if n[0] * a[0] + n[1] * a[1] < 0:
            n = tuple(-x for x in n)
        u = (-n[1], n[0], 0.0)
        r = feet[0]["state"][4]
        origin = tuple(x + r * y for x, y in zip(a, n))
        support = dict(
            kind="plane", origin=origin, normal=n, u_axis=u, v_axis=[0, 0, 1]
        )
        for req, s in zip(root_requests, feet):
            d = [x - y for x, y in zip(s["center"], origin)]
            descriptor = dict(
                support=support,
                sign=-1,
                uv=[sum(x * y for x, y in zip(d, u)), d[2]],
                at_end=True,
            )
            patch = bd.variable_fillet(**req, corner=descriptor)["corner"]
            if dist(patch["center"], s["center"]) > 1e-8:
                raise ValueError("exducer lip failed to meet the terminal rolling ball")
            corners.append(patch)
    return sides, corners


def bladed_row(
    label,
    color,
    count,
    sides,
    corners,
    shroud_radius=None,
    backplate=None,
    hub_ends=None,
    cutaway=True,
):
    mesh = Boundary()
    side_rows = [s["rows"] for s in sides]
    stations = len(side_rows[0])
    blades = [
        [[[rotate(p, k * tau / count) for p in row] for row in rows] for rows in side_rows]
        for k in range(count)
    ]
    rim_ends = [[], []]

    def platform(grid, underside, cut_edges=()):
        outer = [
            [circle(shroud_radius, atan2(y, x), z) for x, y, z in row] for row in grid
        ]
        for i in range(len(grid) - 1):
            mesh.strip(outer[i], outer[i + 1])
            if underside:
                mesh.strip(grid[i], grid[i + 1])
        for i in (0, -1):
            mesh.strip(grid[i], outer[i])
        for j in cut_edges:
            mesh.strip([r[j] for r in grid], [r[j] for r in outer])

    for k, (left, right) in enumerate(blades):
        angle = k * tau / count
        for side_idx, side in enumerate((left, right)):
            meta = sides[side_idx]
            bot_uv = meta["bot_uv"]
            top_uv = meta["top_uv"]
            # Emit bottom fillet canal strip: indices 0..=FILLET_STEPS.
            for a, b in zip(side, side[1:]):
                mesh.strip(a[: FILLET_STEPS + 1], b[: FILLET_STEPS + 1])
            # Emit top shroud fillet canal strip if present.
            if meta["has_shroud"]:
                top_start = FILLET_STEPS + SPAN_STEPS
                for a, b in zip(side, side[1:]):
                    mesh.strip(a[top_start:], b[top_start:])
            # Emit the trimmed blade side as ONE exact multi-span B-spline face!
            # Its boundary loop shares exact vertices with the bottom/top fillet
            # spring lines and the leading/trailing edge caps; the kernel's
            # adaptive tessellator refines shared edges and curved interior to tol.
            top_idx = FILLET_STEPS + SPAN_STEPS
            loop_pts = []
            loop_uv = []
            # 1. Bottom spring line: station 0 .. stations - 1
            for i in range(stations):
                loop_pts.append(side[i][FILLET_STEPS])
                loop_uv.append(bot_uv[i])
            # 2. Trailing edge (station -1): interior span points j = 1 .. SPAN_STEPS - 1
            u_te, vb_te = bot_uv[-1]
            vt_te = top_uv[-1][1]
            for j in range(1, SPAN_STEPS):
                loop_pts.append(side[-1][FILLET_STEPS + j])
                loop_uv.append((u_te, vb_te + (vt_te - vb_te) * j / SPAN_STEPS))
            # 3. Top spring line / tip: station stations - 1 down to 0
            for i in range(stations - 1, -1, -1):
                loop_pts.append(side[i][top_idx])
                loop_uv.append(top_uv[i])
            # 4. Leading edge (station 0): interior span points j = SPAN_STEPS - 1 down to 1
            u_le, vb_le = bot_uv[0]
            vt_le = top_uv[0][1]
            for j in range(SPAN_STEPS - 1, 0, -1):
                loop_pts.append(side[0][FILLET_STEPS + j])
                loop_uv.append((u_le, vb_le + (vt_le - vb_le) * j / SPAN_STEPS))

            net_id = mesh.add_net(rotate_bspline_net(meta["bspline"], angle))
            mesh.curved_face(loop_pts, net_id, loop_uv)

        if shroud_radius is None:
            mesh.strip([r[-1] for r in left], [r[-1] for r in right])
        else:
            platform([[a[-1], b[-1]] for a, b in zip(left, right)], False)
        for end, i in enumerate((0, -1)):
            a, b = left[i], right[i]
            if end and corners:
                caps = []
                for row, c in zip((a, b), corners):
                    pole = rotate(c["contacts"][2], angle)
                    # Spherical triangle from the shared canal arc to the third contact.
                    center = rotate(c["center"], angle)
                    middle = []
                    for p in row[: FILLET_STEPS + 1]:
                        v = [(x + y) / 2 - z for x, y, z in zip(p, pole, center)]
                        length = sqrt(sum(x * x for x in v))
                        middle.append(
                            tuple(
                                z + c["radius"] * x / length for z, x in zip(center, v)
                            )
                        )
                    mesh.strip(row[: FILLET_STEPS + 1], middle)
                    for p, q in zip(middle, middle[1:]):
                        mesh.tri(p, q, pole)
                    caps.append(
                        [row[0], middle[0], pole, middle[-1], *row[FILLET_STEPS:]]
                    )
                mesh.strip(*caps)
            else:
                mesh.strip(a, b)
        for tip in [False, True] if shroud_radius else [False]:
            h = -1 if tip else 0
            passage = []
            for i in range(stations):
                a = right[i][h]
                b = blades[(k + 1) % count][0][i][h]
                t = atan2(a[1], a[0])
                dt = (atan2(b[1], b[0]) - t) % tau
                if dt > tau / count * 1.5:
                    raise ValueError("blade roots cross in the passage")
                ra, rb = hypot(*a[:2]), hypot(*b[:2])
                passage.append(
                    [
                        a,
                        *[
                            circle(
                                ra + (rb - ra) * j / PASSAGE_STEPS,
                                t + dt * j / PASSAGE_STEPS,
                                a[2] + (b[2] - a[2]) * j / PASSAGE_STEPS,
                            )
                            for j in range(1, PASSAGE_STEPS)
                        ],
                        b,
                    ]
                )
            if tip:
                if cutaway and sin((k + 0.5) * tau / count) < 0:
                    # Cut the outer shroud between vanes on the open half.
                    # Leave both spring lines and their platforms intact.
                    platform([row[:2] for row in passage], True, (-1,))
                    platform([row[-2:] for row in passage], True, (0,))
                else:
                    platform(passage, True)
                continue
            for a, b in zip(passage, passage[1:]):
                mesh.strip(a, b)
            for end, i in enumerate((0, -1)):
                rim_ends[end].extend([left[i][h], *passage[i][:-1]])

    def close_hub(ends):
        rings = []
        for end, ring in enumerate(ends):
            radius = min(hypot(*p[:2]) for p in ring) - 1.3 if shroud_radius else BORE
            z = sum(p[2] for p in ring) / len(ring) + (1 if end == 0 else -1) * 0.8
            if hub_ends:
                z = hub_ends[end]
            if backplate is not None and end == 1:
                z = backplate
            collar = [circle(hypot(*p[:2]), atan2(p[1], p[0]), z) for p in ring]
            bore = [circle(radius, atan2(p[1], p[0]), z) for p in ring]
            for a, b in ((ring, collar), (collar, bore)):
                mesh.strip(a + a[:1], b + b[:1])
            rings.append(bore)
        previous = rings[0]
        for step in range(1, 9):
            t = step / 8
            following = []
            for a, b in zip(*rings):
                phi = atan2(a[1], a[0])
                delta = (atan2(b[1], b[0]) - phi + pi) % tau - pi
                following.append(
                    circle(
                        (1 - t) * hypot(*a[:2]) + t * hypot(*b[:2]),
                        phi + t * delta,
                        (1 - t) * a[2] + t * b[2],
                    )
                )
            if step == 8:
                following = rings[1]
            mesh.strip(previous + previous[:1], following + following[:1])
            previous = following

    close_hub(rim_ends)
    return mesh.finish(label, color)
