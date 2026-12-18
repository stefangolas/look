"""Sixteen-stage HP compressor: dovetailed rotor blades, the seven-element
rotor, variable and fixed stator rows, and the split stator casing."""
from math import cos, radians, sin, tau

from cadgen import build123d as bd

from .common import (BRONZE, NICKEL, STEEL, TITANIUM, INCONEL, axial_chord,
                     bolt_ring, box, cylinder, foil, group, metal, ring,
                     segment, span_sections, turn)
from .stations import (IGV_COUNT, IGV_IN, IGV_STATION, IN, OGV_COUNT, OGV_IN,
                       OGV_STATION, ROTOR_AXIAL_IN, ROTOR_COUNT, ROTOR_HUB,
                       ROTOR_S, ROTOR_TIP, STATOR_AXIAL, STATOR_COUNT,
                       STATOR_HUB, STATOR_S, STATOR_TIP, VARIABLE_ROWS)

A286 = (0.58, 0.60, 0.62)
TIP_CLEARANCE = 1.0
REAR_SHAFT_END = 1960.0
CASE_WALL = 9.0


def rotor_geometry(stage):
    """Chord, platform and dovetail sizes for one rotor stage (1-based)."""
    i = stage - 1
    s, rh, rt, count = ROTOR_S[i], ROTOR_HUB[i], ROTOR_TIP[i], ROTOR_COUNT[i]
    # Measured mid-span axial chord; stagger 32 deg at the root, 58 at the tip.
    stagger = (-32.0, -58.0)
    chord = ROTOR_AXIAL_IN[i] * IN / cos(radians(45.0))
    w = axial_chord(chord, stagger[0]) * 1.12
    tp = 0.07 * w
    return dict(stage=stage, s=s, rh=rh, rt=rt, chord=chord, stagger=stagger, w=w, tp=tp,
                neck=0.36 * w, flare=0.58 * w, hn=0.12 * w, hf=0.20 * w,
                count=count)


def bore_radius(g):
    """Disk bore: about 6.5 in on the aft stages (figure-derived); the stage 2
    web reaches about 3.9 in to carry the front stub shaft."""
    rim_in = g["rh"] - g["tp"] - (g["hn"] + g["hf"]) - 0.32 * g["w"]
    if g["stage"] == 2:
        return 3.9 * IN
    return min(6.5 * IN, rim_in - 0.9 * g["w"])


def dovetail_profile(g, clearance=0.0):
    """Circumferential dovetail section in (radius, station), front to back."""
    s, top, c = g["s"], g["rh"] - g["tp"], clearance
    a, b, hn, hf = g["neck"] / 2 + c, g["flare"] / 2 + c, g["hn"], g["hf"] + c
    return [(top, s - a), (top - hn, s - a), (top - hn - 0.55 * hf, s - b),
            (top - hn - hf, s - b), (top - hn - hf, s + b),
            (top - hn - 0.55 * hf, s + b), (top - hn, s + a), (top, s + a)]


def rotor_blade(stage):
    g = rotor_geometry(stage)
    s, rh, rt, chord, w = g["s"], g["rh"], g["rt"], g["chord"], g["w"]
    pitch = 360.0 / g["count"]
    name = f"HPC stage {stage} blade"
    color = TITANIUM if stage <= 14 else A286
    sections = span_sections(rh - g["tp"] / 2, rt - TIP_CLEARANCE, s,
                             (chord, chord * 1.06), g["stagger"], (-0.11, -0.045),
                             (0.085, 0.04))
    blade = foil(sections)
    root = segment([(rh - g["tp"], s - w / 2), (rh, s - w / 2), (rh, s + w / 2),
                    (rh - g["tp"], s + w / 2)], pitch * 0.996, name, color)
    dove = segment(dovetail_profile(g)[::-1] + [], pitch * 0.996, name, color)
    solid = blade.fuse(root, dove)
    if stage == 1:
        # Midspan platforms (snubbers) [N, Fig 2-24].
        rm = rh + 0.55 * (rt - rh)
        snub = segment([(rm - 3.5, s - 0.16 * w), (rm + 3.5, s - 0.16 * w),
                        (rm + 3.5, s + 0.10 * w), (rm - 3.5, s + 0.10 * w)],
                       pitch * 0.99, name, color)
        solid = solid.fuse(snub)
    return metal(solid.clean(), name, color), g


def blade_row(stage):
    proto, g = rotor_blade(stage)
    return ring(proto, g["count"], f"HPC stage {stage} rotor blades"), g


# ---------------------------------------------------------------- rotor body
def _rim_comb(stages, seal_teeth=True):
    """Revolved section of a disk or spool carrying circumferential dovetail
    slots: rims, inter-stage drum with seal teeth, webs and bores."""
    geo = [rotor_geometry(k) for k in stages]
    outer, inner = [], []
    for j, g in enumerate(geo):
        s, w = g["s"], g["w"]
        top = g["rh"] - g["tp"]
        depth = g["hn"] + g["hf"]
        drum = top - depth - 0.10 * w
        if j == 0:
            outer.append((drum - 0.12 * w, s - w / 2))
        outer.append((top, s - w / 2))
        outer.extend(dovetail_profile(g, 0.25))
        outer.append((top, s + w / 2))
        outer.append((drum, s + w / 2))
        if j + 1 < len(geo):
            n = geo[j + 1]
            ntop = n["rh"] - n["tp"]
            ndrum = ntop - n["hn"] - n["hf"] - 0.10 * n["w"]
            s0, s1 = s + w / 2, n["s"] - n["w"] / 2
            if seal_teeth:
                # Knife edges under the stator inner shroud.
                half = min(3.0, 0.07 * (s1 - s0))
                height = min(7.0, 2.4 * half)
                for t in (0.3, 0.5, 0.7):
                    st = s0 + (s1 - s0) * t
                    r = drum + (ndrum - drum) * t
                    outer.extend([(r, st - half), (r + height, st - 0.2 * half),
                                  (r + height, st + 0.2 * half), (r, st + half)])
            outer.append((ndrum, s1))
        else:
            outer.append((drum - 0.12 * w, s + w / 2))
    for g in reversed(geo):
        s, w = g["s"], g["w"]
        top = g["rh"] - g["tp"]
        rim_in = top - (g["hn"] + g["hf"]) - 0.32 * w
        drum_in = top - (g["hn"] + g["hf"]) - 0.22 * w
        bore = bore_radius(g)
        tw = 0.22 * w
        wb = 0.75 * w
        inner.extend([(drum_in, s + w / 2), (rim_in, s + w / 2), (rim_in, s + tw / 2),
                      (bore + 0.18 * w, s + tw / 2), (bore + 0.18 * w, s + wb / 2),
                      (bore, s + wb / 2), (bore, s - wb / 2),
                      (bore + 0.18 * w, s - wb / 2), (bore + 0.18 * w, s - tw / 2),
                      (rim_in, s - tw / 2), (rim_in, s - w / 2), (drum_in, s - w / 2)])
    return outer + inner, geo


def rotor_element(stages, label, color, arms=()):
    profile, geo = _rim_comb(stages)
    body = turn(profile, label, color)
    extras = [turn(p, label, color) for p in arms]
    if extras:
        body = body.fuse(*extras)
    return metal(body.clean(), label, color), geo


def cone(p0, p1, t):
    """Quadrilateral conical shell of thickness t from p0 to p1 (r, s)."""
    (r0, s0), (r1, s1) = p0, p1
    dr, ds = r1 - r0, s1 - s0
    n = (dr * dr + ds * ds) ** 0.5
    # Offset toward smaller radius.
    nr, ns = -ds / n * t, dr / n * t
    if nr > 0:
        nr, ns = -nr, -ns
    return [p0, p1, (r1 + nr, s1 + ns), (r0 + nr, s0 + ns)]


def flange(r, s, h, w):
    return [(r - h, s - w / 2), (r + h, s - w / 2), (r + h, s + w / 2), (r - h, s + w / 2)]


def compressor_rotor():
    """Seven rotor elements and three bolted joints [N, Fig 2-24]."""
    g = {k: rotor_geometry(k) for k in range(1, 17)}

    parts = []
    # Joint radii sit part-way down each joint web.
    j2_s, j2_r = g[2]["s"], bore_radius(g[2]) + 0.55 * (g[2]["rh"] - bore_radius(g[2]))
    j10_s, j10_r = g[10]["s"], 0.62 * g[10]["rh"]
    j13_s, j13_r = g[13]["s"], 0.62 * g[13]["rh"]
    fw = 12.0

    # Stage 1 disk: rear arm down to the stage 2 joint.
    s1 = g[1]
    arm1 = cone((s1["rh"] * 0.62, s1["s"] + 0.11 * s1["w"]), (j2_r + 6, j2_s - 0.11 * g[2]["w"] - fw), 10)
    d1, _ = rotor_element([1], "HPC stage 1 disk", TITANIUM,
                          [arm1, flange(j2_r, j2_s - 0.11 * g[2]["w"] - fw / 2, 14, fw)])
    parts.append(d1)

    # Stage 2 disk with integral front stub shaft to the No. 3 bearing.
    stub_r = bore_radius(g[2]) - 10
    stub = cone((bore_radius(g[2]) + 2, g[2]["s"] - 0.37 * g[2]["w"]), (stub_r + 10, s1["s"] - 60), 10)
    shaft = [(stub_r, 330), (stub_r + 10, 330), (stub_r + 10, s1["s"] - 55), (stub_r, s1["s"] - 55)]
    d2, _ = rotor_element([2], "HPC stage 2 disk and front shaft", TITANIUM, [stub, shaft])
    parts.append(d2)

    # Stage 3-9 spool: front arm to the stage 2 joint, rear arm to stage 10.
    s3, s9 = g[3], g[9]
    arm_f = cone((s3["rh"] * 0.66, s3["s"] - 0.11 * s3["w"]), (j2_r + 6, j2_s + 0.11 * g[2]["w"] + fw), 10)
    arm_r = cone((s9["rh"] * 0.70, s9["s"] + 0.11 * s9["w"]), (j10_r + 6, j10_s - 0.11 * g[10]["w"] - fw), 10)
    sp, _ = rotor_element(list(range(3, 10)), "HPC stage 3-9 spool", TITANIUM,
                          [arm_f, flange(j2_r, j2_s + 0.11 * g[2]["w"] + fw / 2, 14, fw),
                           arm_r, flange(j10_r, j10_s - 0.11 * g[10]["w"] - fw / 2, 14, fw)])
    parts.append(sp)

    d10, _ = rotor_element([10], "HPC stage 10 disk", TITANIUM)
    parts.append(d10)

    # Stage 11-13 spool with integral rear shaft (IN718 [FI]).
    s11, s13 = g[11], g[13]
    arm_f = cone((s11["rh"] * 0.70, s11["s"] - 0.11 * s11["w"]), (j10_r + 6, j10_s + 0.11 * g[10]["w"] + fw), 10)
    # The rear shaft passes under the cantilevered 14-16 spool bores.
    rear_r = 95.0
    bend = s13["s"] + 150
    rear = cone((bore_radius(s13) + 2, s13["s"] + 0.37 * s13["w"]), (rear_r + 12, bend), 12)
    rshaft = [(rear_r, bend - 5), (rear_r + 12, bend - 5), (rear_r + 12, REAR_SHAFT_END),
              (rear_r, REAR_SHAFT_END)]
    sp2, _ = rotor_element([11, 12, 13], "HPC stage 11-13 spool and rear shaft", INCONEL,
                           [arm_f, flange(j10_r, j10_s + 0.11 * g[10]["w"] + fw / 2, 14, fw),
                            rear, rshaft])
    parts.append(sp2)

    # Stage 14-16 spool, cantilevered from the stage 13 joint.
    s14 = g[14]
    arm_f = cone((s14["rh"] * 0.72, s14["s"] - 0.11 * s14["w"]), (j13_r + 6, j13_s + 0.11 * g[13]["w"] + fw), 10)
    sp3, _ = rotor_element([14, 15, 16], "HPC stage 14-16 spool", TITANIUM,
                           [arm_f, flange(j13_r, j13_s + 0.11 * g[13]["w"] + fw / 2, 14, fw)])
    parts.append(sp3)

    for (s, r, w2), label, n in (
        ((j2_s, j2_r, 0.11 * g[2]["w"] + fw), "HPC stage 2 joint bolts", 36),
        ((j10_s, j10_r, 0.11 * g[10]["w"] + fw), "HPC stage 10 joint bolts", 36),
        ((j13_s, j13_r, 0.11 * g[13]["w"] + fw), "HPC stage 13 joint bolts", 30),
    ):
        parts.append(bolt_ring(n, r, s - w2, s + w2, 4.0, 7.0, label))
    return parts


# ---------------------------------------------------------------- stators
def stator_geometry(row):
    """row 0 is the IGV; rows 1..15 are S1..S15; row 16 is the OGV."""
    if row == 0:
        s, rh, rt = IGV_STATION, IGV_IN[1] * IN, IGV_IN[2] * IN
        count, axial = IGV_COUNT, 2.0 * IN
    elif row <= 15:
        s, rh, rt = STATOR_S[row - 1], STATOR_HUB[row - 1], STATOR_TIP[row - 1]
        count, axial = STATOR_COUNT[row - 1], STATOR_AXIAL[row - 1]
    else:
        s, rh, rt = OGV_STATION, OGV_IN[1] * IN, OGV_IN[2] * IN
        count, axial = OGV_COUNT, 0.6 * IN
    if row == 0:
        stagger, camber = (4.0, 8.0), (-0.02, -0.01)
        chord = axial
    else:
        chord = axial / cos(radians(35.0))
        stagger, camber = (22.0, 26.0), (0.10, 0.07)
    return dict(s=s, rh=rh, rt=rt, count=count, chord=chord, stagger=stagger,
                camber=camber, w=axial_chord(chord, abs(stagger[0])) * 1.1)


def variable_vane(row):
    g = stator_geometry(row)
    s, rh, rt, chord = g["s"], g["rh"], g["rt"], g["chord"]
    label = "Inlet guide vane" if row == 0 else f"HPC stage {row} variable vane"
    color = TITANIUM if row <= 2 else (0.58, 0.60, 0.62)
    vane = foil(span_sections(rh - 0.5, rt + 0.5, s, (chord, chord), g["stagger"],
                              g["camber"], (0.07, 0.06), n=3))
    button = cylinder(0.33 * chord, CASE_WALL, (rt, 0, -s), (1, 0, 0))
    spindle = cylinder(0.12 * chord + 2, CASE_WALL + 34, (rt, 0, -s), (1, 0, 0))
    inner = cylinder(0.10 * chord + 1.5, 9, (rh + 0.5, 0, -s), (-1, 0, 0))
    solid = vane.fuse(button, spindle, inner).clean()
    return metal(solid, label, color), g


def vane_lever(g, row):
    """Lever from the spindle top to the actuation ring pin, one static pose."""
    s, rt, chord = g["s"], g["rt"], g["chord"]
    r = rt + CASE_WALL + 22
    arm = 0.22 * chord + 20
    t = 5.0
    lever = box(r, r + t, -9, 9, -s - 9, -s + 9).fuse(
        box(r, r + t, -6, 6, -s - arm, -s))
    pin = cylinder(3.0, 14, (r - 9, 0, -s - arm + 5), (1, 0, 0))
    label = "IGV lever" if row == 0 else f"HPC stage {row} vane lever"
    return metal(lever.fuse(pin).clean(), label, STEEL), r - 9, s + arm - 5


def fixed_vane(row):
    g = stator_geometry(row)
    s, rh, rt, chord, w = g["s"], g["rh"], g["rt"], g["chord"], g["w"]
    pitch = 360.0 / g["count"]
    label = "HPC outlet guide vane" if row == 16 else f"HPC stage {row} vane"
    vane = foil(span_sections(rh - 3, rt + 3, s, (chord, chord), g["stagger"],
                              g["camber"], (0.075, 0.06), n=3))
    base = segment([(rt, s - w / 2), (rt + 9, s - w / 2), (rt + 9, s + w / 2),
                    (rt, s + w / 2)], pitch * 0.997, label, (0.58, 0.60, 0.62))
    hook = segment([(rt + 9, s - w / 2 + 3), (rt + 15, s - w / 2 + 3),
                    (rt + 15, s + w / 2 - 3), (rt + 9, s + w / 2 - 3)],
                   pitch * 0.997, label, (0.58, 0.60, 0.62))
    shroud = segment([(rh - 9, s - w / 2), (rh, s - w / 2), (rh, s + w / 2),
                      (rh - 9, s + w / 2)], pitch * 0.997, label, (0.58, 0.60, 0.62))
    solid = vane.fuse(base, hook, shroud).clean()
    return metal(solid, label, (0.58, 0.60, 0.62)), g


def stators():
    parts = []
    levers = []
    for row in range(VARIABLE_ROWS):
        proto, g = variable_vane(row)
        name = "Inlet guide vanes" if row == 0 else f"HPC stage {row} variable vanes"
        # Half-pitch phase keeps every spindle clear of the split-line flanges.
        phase = 180.0 / g["count"]
        parts.append(ring(proto, g["count"], name, phase=phase))
        # Inner shroud segments carry the inner trunnion bushings, one per vane.
        prefix = "IGV" if row == 0 else f"HPC stage {row}"
        pitch = 360.0 / g["count"]
        seg = segment([(g["rh"] - 14, g["s"] - g["w"] / 2), (g["rh"] - 0.5, g["s"] - g["w"] / 2),
                       (g["rh"] - 0.5, g["s"] + g["w"] / 2), (g["rh"] - 14, g["s"] + g["w"] / 2)],
                      pitch * 0.995, prefix + " inner shroud", STEEL)
        bush = cylinder(0.10 * g["chord"] + 1.6, 16, (g["rh"] + 1, 0, -g["s"]), (-1, 0, 0))
        seg = metal(seg.cut(bush), prefix + " inner shroud", STEEL)
        parts.append(ring(seg, g["count"], prefix + " inner shroud segments", phase=phase))
        lever, ring_r, ring_s = vane_lever(g, row)
        levers.append(ring(lever, g["count"], lever.label + "s", phase=phase))
        parts.append(turn([(ring_r - 10, ring_s - 9), (ring_r + 6, ring_s - 9),
                           (ring_r + 6, ring_s + 9), (ring_r - 10, ring_s + 9)],
                          ("IGV" if row == 0 else f"HPC stage {row}") + " actuation ring", BRONZE))
    for row in range(VARIABLE_ROWS, 17):
        proto, g = fixed_vane(row)
        name = "HPC outlet guide vanes" if row == 16 else f"HPC stage {row} vanes"
        parts.append(ring(proto, g["count"], name))
    return parts + levers


__all__ = ["compressor_rotor", "blade_row", "stators", "rotor_geometry", "stator_geometry"]
