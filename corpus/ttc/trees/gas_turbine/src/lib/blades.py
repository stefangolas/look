"""Closed bladed-row boundaries sampled from C3 contacts and trimmed bicubic sides."""
from collections import defaultdict
from math import atan2, cos, dist, hypot, pi, sin, sqrt, tau
from cadgen import build123d as bd
from .params import BORE, metal

AXES = dict(axis=[0, 0, 1], u_axis=[1, 0, 0], v_axis=[0, 1, 0])
START, END = 0.01, 0.99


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
    """Share IDs at authored seams and require two uses of every boundary edge."""

    def __init__(self):
        self.vertices = []
        self.faces = []
        self.ids = {}

    def vertex(self, p):
        if p not in self.ids:
            self.ids[p] = len(self.vertices)
            self.vertices.append(p)
        return self.ids[p]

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
        volume = 0.0
        for f in self.faces:
            a, b, c = (self.vertices[i] for i in f)
            volume += sum(
                a[k]
                * (b[(k + 1) % 3] * c[(k + 2) % 3] - b[(k + 2) % 3] * c[(k + 1) % 3])
                for k in range(3)
            )
        if volume < 0:
            for f in self.faces:
                f.reverse()
        return metal(bd.faceted_solid(self.vertices, self.faces), label, color)


def cylinder(r, outer=True):
    return dict(
        kind="cylinder", origin=[0, 0, 0], radius=r, outward_radial=outer, **AXES
    )


def solve_blade(point, hub, shroud, seed, law, stations, corner):
    sides = []
    root_requests = []
    feet = []
    for side in (-1, 1):
        grid = bezier_grid(lambda u, v: point(side, u, v))

        def request(support, tip):
            return dict(
                left=support,
                right=dict(kind="bicubic", grid=grid),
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
        for i, s in enumerate(bottom):
            u, v = s["state"][2:4]
            vmax = top[i]["state"][3] if top else 1.0
            surface = [
                evaluate(grid, u, v + (vmax - v) * j / SPAN_STEPS)
                for j in range(1, SPAN_STEPS)
            ]
            end = list(reversed(arc(top[i]))) if top else [evaluate(grid, u, vmax)]
            rows.append(arc(s) + surface + end)
        sides.append(rows)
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
):
    mesh = Boundary()
    stations = len(sides[0])
    blades = [
        [[[rotate(p, k * tau / count) for p in row] for row in side] for side in sides]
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
        for side in (left, right):
            for a, b in zip(side, side[1:]):
                mesh.strip(a, b)
        if shroud_radius is None:
            mesh.strip([r[-1] for r in left], [r[-1] for r in right])
        else:
            platform([[a[-1], b[-1]] for a, b in zip(left, right)], False)
        for end, i in enumerate((0, -1)):
            a, b = left[i], right[i]
            if end and corners:
                caps = []
                for row, c in zip((a, b), corners):
                    pole = rotate(c["contacts"][2], k * tau / count)
                    # Spherical triangle from the shared canal arc to the third contact.
                    center = rotate(c["center"], k * tau / count)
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
                if sin((k + 0.5) * tau / count) < 0:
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
