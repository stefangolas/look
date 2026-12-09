"""Shared LM2500 primitives in full-scale millimetres.

Profiles are authored as (radius, station) pairs. Station s runs downstream
from the compressor front frame forward flange; the engine axis is Z and flow
runs toward -Z, so z = -s.
"""
from math import cos, pi, radians, sin, sqrt, tau

from cadgen import build123d as bd

TITANIUM = (0.62, 0.67, 0.72)
STEEL = (0.43, 0.49, 0.55)
ALUMINIUM = (0.77, 0.80, 0.81)
NICKEL = (0.64, 0.57, 0.44)
INCONEL = (0.55, 0.52, 0.47)
CERAMIC = (0.83, 0.79, 0.70)
BRONZE = (0.65, 0.44, 0.25)
DARK = (0.22, 0.24, 0.27)


def metal(shape, label, color):
    shape.label = label
    shape.color = bd.Color(*color)
    return shape


def group(children, label):
    return bd.Compound(children=children, label=label)


def turn(profile, label, color, angle=360.0, start=0.0):
    """Revolve a closed (radius, station) polygon about the engine axis."""
    wire = bd.Wire.make_polygon([(r, 0, -s) for r, s in profile], close=True)
    solid = bd.revolve(bd.Face(wire), axis=bd.Axis.Z, revolution_arc=angle)
    if start:
        solid = solid.rotate(bd.Axis.Z, start)
    return metal(solid, label, color)


def segment(profile, pitch_deg, label, color):
    """A revolved sector one pitch wide, centred on the +X axis."""
    return turn(profile, label, color, pitch_deg, -pitch_deg / 2)


def rect(r0, r1, s0, s1):
    return [(r0, s0), (r1, s0), (r1, s1), (r0, s1)]


def airfoil(r, s, chord, stagger_deg, camber, tmax, n=14):
    """Planar section at radius r: NACA-65-type thickness on a circular-arc
    camber line. The chord centre sits at station s on the +X axis; positive
    stagger turns the leading edge toward -Y. The section lies in the plane
    x = r, with y tangential and z axial.

    The mean-line flow angle from the -Z axis toward +Y is
    stagger + atan(4 camber) at the leading edge and stagger - atan(4 camber)
    at the trailing edge. The rotors turn about +Z (clockwise viewed from aft
    looking forward), so blade speed at +X is +Y."""
    upper, lower = [], []
    for i in range(n + 1):
        x = (1 - cos(pi * i / n)) / 2
        t = tmax * chord * (1.4845 * sqrt(x) - 0.63 * x - 1.758 * x * x
                            + 1.4215 * x ** 3 - 0.5075 * x ** 4)
        yc = camber * chord * 4 * x * (1 - x)
        dy = camber * 4 * (1 - 2 * x)
        k = 1 / sqrt(1 + dy * dy)
        upper.append((x * chord - t * dy * k, yc + t * k))
        lower.append((x * chord + t * dy * k, yc - t * k))
    a = radians(stagger_deg)
    ca, sa = cos(a), sin(a)
    pts = []
    for x, y in upper[::-1] + lower[1:-1]:
        x -= chord / 2
        axial = x * ca - y * sa
        tangential = x * sa + y * ca
        pts.append((r, tangential, -(s + axial)))
    return bd.Wire([bd.Edge.make_spline(pts, periodic=True)])


def foil(sections):
    """Loft (r, s, chord, stagger, camber, tmax) sections root to tip."""
    from door import ENGINE

    wires = [airfoil(*sec) for sec in sections]
    if ENGINE == "truck":
        return bd.Solid.make_loft(wires)

    from OCP.BRepOffsetAPI import BRepOffsetAPI_ThruSections
    from OCP.TopoDS import TopoDS

    # Every section starts at the same airfoil landmark.
    loft = BRepOffsetAPI_ThruSections(True, False)
    loft.CheckCompatibility(False)
    for wire in wires:
        loft.AddWire(wire.wrapped)
    loft.Build()
    return bd.Solid(TopoDS.Solid_s(loft.Shape()))


def span_sections(r0, r1, s, chord, stagger, camber, tmax, n=4):
    """Linear spanwise laws. chord, stagger, camber and tmax are (root, tip)."""
    out = []
    for i in range(n):
        t = i / (n - 1)
        lerp = lambda pair: pair[0] + (pair[1] - pair[0]) * t
        out.append((r0 + (r1 - r0) * t, s, lerp(chord), lerp(stagger),
                    lerp(camber), lerp(tmax)))
    return out


def axial_chord(chord, stagger_deg):
    return chord * cos(radians(stagger_deg))


def ring(proto, count, label, phase=0.0, color=None):
    """Instance a part around the axis; the copies share one shape."""
    pitch = 360.0 / count
    angles = [phase + i * pitch for i in range(count)]
    parts = [proto.rotate(bd.Axis.Z, a) for a in angles]
    out = bd.Compound(children=parts, label=label)
    out.color = bd.Color(*(color or tuple(proto.color)[:3]))
    # Exporters mesh the prototype once and place each copy by rotation.
    out.instance = (proto, angles)
    return out


def cylinder(radius, length, origin, axis, label=None, color=None):
    ax = bd.Vector(*axis).normalized()
    ref = bd.Vector(0, 0, 1) if abs(ax.Z) < 0.9 else bd.Vector(1, 0, 0)
    xdir = ref.cross(ax).normalized()
    solid = bd.Solid.make_cylinder(radius, length, bd.Plane(origin=origin, x_dir=xdir, z_dir=ax))
    return metal(solid, label, color) if label else solid


def box(x0, x1, y0, y1, z0, z1, label=None, color=None):
    solid = bd.Solid.make_box(x1 - x0, y1 - y0, z1 - z0).moved(bd.Location((x0, y0, z0)))
    return metal(solid, label, color) if label else solid


def polar(r, deg, s):
    a = radians(deg)
    return (r * cos(a), r * sin(a), -s)


def bolt_ring(count, radius, s0, s1, shank, head, label, color=STEEL, phase=0.0):
    """Hex-head bolts through a flange pair between stations s0 and s1."""
    bolt = turn([(0, s0 - head * 0.7), (head, s0 - head * 0.7), (head, s0),
                 (shank, s0), (shank, s1 + head * 0.6), (0, s1 + head * 0.6)],
                label, color)
    nut = turn([(shank, s1), (head, s1), (head, s1 + head * 0.6),
                (shank, s1 + head * 0.6)], label, color)
    proto = metal(bolt.fuse(nut), label, color)
    out = [proto.moved(bd.Location((radius, 0, 0))).rotate(bd.Axis.Z, phase + i * 360 / count)
           for i in range(count)]
    comp = bd.Compound(children=out, label=label)
    comp.color = bd.Color(*color)
    return comp


def strut(r0, r1, s, chord, tmax, label, color, angle=0.0):
    """Symmetric frame strut fairing from radius r0 to r1 at station s."""
    body = foil([(r0, s, chord, 0.0, 0.0, tmax), (r1, s, chord, 0.0, 0.0, tmax)])
    body = body.rotate(bd.Axis.Z, angle) if angle else body
    return metal(body, label, color)


def bearing(label, r_in, r_out, s, width, kind, count, color=STEEL):
    """Rolling bearing: inner race, outer race, cage and rolling elements.
    kind is "ball" or "roller"."""
    gap = r_out - r_in
    race = 0.28 * gap
    pitch_r = (r_in + r_out) / 2
    inner = turn(rect(r_in, r_in + race, s - width / 2, s + width / 2), f"{label} inner race", color)
    outer = turn(rect(r_out - race, r_out, s - width / 2, s + width / 2), f"{label} outer race", color)
    roll = (gap - 2 * race) * 0.98
    if kind == "ball":
        inner = turn(rect(r_in, r_in + race, s - width / 2, s + width / 2), f"{label} inner race", color)
        groove = bd.Solid.make_torus(pitch_r, roll / 2 * 1.02, bd.Plane(origin=(0, 0, -s)))
        inner = metal(inner.cut(groove), f"{label} inner race", color)
        outer = metal(outer.cut(groove), f"{label} outer race", color)
        element = bd.Solid.make_sphere(roll / 2 * 0.99).moved(bd.Location((pitch_r, 0, -s)))
    else:
        length = min(width * 0.7, roll * 1.2)
        element = cylinder(roll / 2 * 0.99, length, (pitch_r, 0, -s + length / 2), (0, 0, -1))
    element = metal(element, f"{label} rolling element", (0.70, 0.72, 0.75))
    cage_r = pitch_r + roll * 0.3
    cage = turn(rect(cage_r - 1.2, cage_r + 1.2, s - width * 0.45, s + width * 0.45),
                f"{label} cage", BRONZE)
    return [inner, outer, ring(element, count, f"{label} rolling elements"), cage]


def nozzle_segment(label, s, hub, tip, axial, vanes, segments, stagger, camber,
                   tmax, color, band=8.0, hook=8.0):
    """One nozzle segment: `vanes` airfoils brazed between inner and outer band
    segments with outer hooks. The vane pitch is 360 / (vanes x segments)."""
    pitch = 360.0 / (vanes * segments)
    span = pitch * vanes
    chord = axial / cos(radians(abs(stagger)))
    w = axial * 1.15
    blades = []
    for k in range(vanes):
        vane = foil([(hub - band / 2, s, chord, stagger, camber, tmax),
                     ((hub + tip) / 2, s, chord, stagger, camber * 0.9, tmax * 0.95),
                     (tip + band / 2, s, chord, stagger, camber * 0.8, tmax * 0.9)])
        blades.append(vane.rotate(bd.Axis.Z, (k - (vanes - 1) / 2) * pitch))
    inner = turn(rect(hub - band, hub, s - w / 2, s + w / 2), label, color,
                 span * 0.998, -span * 0.499)
    outer = turn(rect(tip, tip + band, s - w / 2, s + w / 2), label, color,
                 span * 0.998, -span * 0.499)
    hooks = turn([(tip + band, s - w / 2), (tip + band + hook, s - w / 2),
                  (tip + band + hook, s - w / 2 + 6), (tip + band, s - w / 2 + 6)],
                 label, color, span * 0.998, -span * 0.499)
    solid = inner.fuse(outer, hooks, *blades).clean()
    return metal(solid, label, color)


def fir_tree(width, depth, lobes=2):
    """Axial fir-tree root outline in (tangential, radial-below-shank) units."""
    pts = []
    for k in range(lobes):
        y0 = -depth * k / lobes
        y1 = -depth * (k + 0.5) / lobes
        wk = width * (1 - 0.18 * k)
        pts += [(wk * 0.36, y0), (wk * 0.5, (y0 + y1) / 2), (wk * 0.36, y1)]
    yb = -depth
    tail = [(width * 0.26, yb), (-width * 0.26, yb)]
    left = [(-x, y) for x, y in reversed(pts)]
    return pts + tail + left


def turbine_blade(label, s, hub, tip, axial, count, stagger, camber, tmax, color,
                  shroud=None, root_depth=None):
    """Turbine blade with platform, shank and an axial fir-tree root. With
    `shroud`, an interlocking tip shroud one pitch wide carries two seal teeth."""
    pitch = 360.0 / count
    chord = axial / cos(radians(abs(stagger[0])))
    w = axial * 1.12
    top = tip if shroud is None else tip - shroud
    airfoil = foil(span_sections(hub - 2, top + (1 if shroud else 0), s, (chord, chord * 0.92),
                                 stagger, camber, tmax))
    platform = turn(rect(hub - 5, hub, s - w / 2, s + w / 2), label, color,
                    pitch * 0.996, -pitch * 0.498)
    neck_w = 0.45 * tau * hub / count
    depth = root_depth or 0.42 * (tip - hub)
    shank = box(hub - 5 - 0.45 * depth, hub - 4, -neck_w / 2, neck_w / 2, -s - axial / 2, -s + axial / 2)
    tree = fir_tree(neck_w * 1.5, 0.55 * depth)
    r_tree = hub - 5 - 0.45 * depth
    face = bd.Face(bd.Wire.make_polygon([(r_tree + y, x, -s + axial / 2) for x, y in tree], close=True))
    root = bd.extrude(face, amount=axial, dir=(0, 0, -1))
    parts = [platform, shank, root]
    if shroud is not None:
        parts.append(turn(rect(top, tip, s - w / 2, s + w / 2), label, color,
                          pitch * 0.996, -pitch * 0.498))
        for f in (-0.22, 0.22):
            parts.append(turn([(tip, s + f * w - 2.5), (tip + 6, s + f * w - 0.6),
                               (tip + 6, s + f * w + 0.6), (tip, s + f * w + 2.5)], label, color,
                              pitch * 0.996, -pitch * 0.498))
    solid = airfoil.fuse(*parts).clean()
    meta = dict(pitch=pitch, neck_w=neck_w, r_tree=r_tree, tree=tree, axial=axial, w=w,
                root_bottom=r_tree - 0.55 * depth)
    return metal(solid, label, color), meta


def disk_posts(label, s, meta, count, color):
    """Disk rim posts between fir-tree slots, one pitch wide, instanced."""
    pitch = 360.0 / count
    r0 = meta["root_bottom"] - 3
    r1 = meta["r_tree"] + 0.45 * (meta["r_tree"] - meta["root_bottom"]) / 0.55 * 0.55 + 1
    post = turn(rect(r0, r1, s - meta["w"] / 2, s + meta["w"] / 2), label, color, pitch, 0)
    slot_pts = [(meta["r_tree"] + y, x * 1.03) for x, y in meta["tree"]]
    slots = []
    for a in (0.0, pitch):
        face = bd.Face(bd.Wire.make_polygon(
            [(r, t, -s + meta["w"]) for r, t in slot_pts + [(r1 + 5, slot_pts[-1][1]), (r1 + 5, slot_pts[0][1])]],
            close=True))
        tool = bd.extrude(face, amount=2 * meta["w"], dir=(0, 0, -1)).rotate(bd.Axis.Z, a)
        slots.append(tool)
    post = metal(post.cut(*slots), label, color)
    return ring(post, count, label)
