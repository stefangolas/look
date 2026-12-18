"""Two-stage HP turbine and six-stage power turbine.

Sourced: HPT stage 1 and 2 tip radii (CF6-6D proxy), 88 and 90 blades, nozzle
segments of two vanes (32 and 33), shroud segments (24 and 11), PT nozzle
segments of six vanes, tip-shrouded PT blades, PT disks with integral
spacers bolted into a spool. Hubs, chords and disk sections are illustrative.
"""
from cadgen import build123d as bd

from .common import (INCONEL, NICKEL, STEEL, bolt_ring, disk_posts, metal,
                     nozzle_segment, rect, ring, turbine_blade, turn)
from .stations import HPT, PT_STAGES, TMF_AFT, TMF_FRONT, TRF_FRONT

RENE = (0.60, 0.55, 0.48)
COATED = (0.70, 0.66, 0.58)
PT_CASE = (0.47, 0.50, 0.53)


def _disk_body(label, s, top, w, bore_r, color, web=0.45, bore_w=1.6):
    """Turbine disk section below its rim posts: rim, web and bore."""
    rim_in = top - 0.6 * w
    return turn([(rim_in, s - w / 2), (top, s - w / 2), (top, s + w / 2), (rim_in, s + w / 2),
                 (rim_in, s + web * w / 2), (bore_r + 0.35 * w, s + web * w / 2),
                 (bore_r + 0.35 * w, s + bore_w * w / 2), (bore_r, s + bore_w * w / 2),
                 (bore_r, s - bore_w * w / 2), (bore_r + 0.35 * w, s - bore_w * w / 2),
                 (bore_r + 0.35 * w, s - web * w / 2), (rim_in, s - web * w / 2)], label, color)


def hp_turbine():
    parts = []
    n1, r1, n2, r2 = HPT["n1"], HPT["r1"], HPT["n2"], HPT["r2"]
    for key, stage, n in (("n1", 1, n1), ("n2", 2, n2)):
        seg = nozzle_segment(f"HPT stage {stage} nozzle segment", n["s"], n["hub"], n["tip"],
                             n["axial"], n["per"], n["segments"], 35.0, -0.175, 0.20, COATED)
        parts.append(ring(seg, n["segments"], f"HPT stage {stage} nozzle ({n['segments']} x 2 vanes)"))
    disks = []
    for stage, r in ((1, r1), (2, r2)):
        blade, meta = turbine_blade(f"HPT stage {stage} blade", r["s"], r["hub"], r["tip"],
                                    r["axial"], r["count"], (-12.0, -28.0), (0.30, 0.20),
                                    (0.22, 0.14), RENE)
        parts.append(ring(blade, r["count"], f"HPT stage {stage} blades ({r['count']})"))
        parts.append(disk_posts(f"HPT stage {stage} disk posts", r["s"], meta, r["count"], INCONEL))
        top = meta["root_bottom"] - 3
        disks.append((r, top, meta["w"]))
        parts.append(_disk_body(f"HPT stage {stage} disk", r["s"], top, meta["w"], 120.0, INCONEL))
    # Conical spacer between the disks carrying the interstage seal teeth, and
    # the thermal shield under the stage 2 nozzle.
    (ra, ta, wa), (rb, tb, wb) = disks
    sa, sb = ra["s"] + 0.45 * wa / 2, rb["s"] - 0.45 * wb / 2
    rs = ta - 0.6 * wa - 20
    spacer = turn([(rs, sa), (rs + 12, sa), (rs + 40, (sa + sb) / 2), (rs + 12, sb), (rs, sb),
                   (rs + 28, (sa + sb) / 2)], "HPT conical spacer", INCONEL)
    teeth = [turn([(rs + 40, st - 3), (rs + 50, st - 0.5), (rs + 50, st + 0.5), (rs + 40, st + 3)],
                  "HPT conical spacer", INCONEL) for st in ((sa + sb) / 2 - 12, (sa + sb) / 2 + 12)]
    parts.append(metal(spacer.fuse(*teeth), "HPT conical spacer", INCONEL))
    shield = turn(rect(n2["hub"] - 24, n2["hub"] - 18, n2["s"] - 30, n2["s"] + 30),
                  "HPT thermal shield", NICKEL)
    parts.append(shield)
    # Conical forward shaft from the compressor rear shaft flange, with the
    # compressor discharge pressure seal teeth.
    fwd = [(95.0, 1955.0), (135.0, 1955.0), (135.0, 1967.0), (112.0, 1967.0), (112.0, 2000.0),
           (250.0, 2420.0), (250.0, ra["s"] - 0.45 * wa / 2), (238.0, ra["s"] - 0.45 * wa / 2),
           (238.0, 2430.0), (100.0, 2012.0), (100.0, 1967.0), (95.0, 1967.0)]
    shaft = turn(fwd, "HPT forward shaft", INCONEL)
    cdp = [turn([(250.0, st - 3), (262.0, st - 0.6), (262.0, st + 0.6), (250.0, st + 3)],
                "HPT forward shaft", INCONEL) for st in (2440.0, 2460.0, 2480.0, 2500.0)]
    parts.append(metal(shaft.fuse(*cdp), "HPT forward shaft", INCONEL))
    parts.append(bolt_ring(24, 122.0, 1955.0, 1967.0, 4.0, 7.0, "HPT forward shaft bolts"))
    rear = [(rb["s"] + 0.45 * wb / 2, 200.0), (rb["s"] + 0.45 * wb / 2 + 40, 128.0),
            (TMF_FRONT + 150, 128.0), (TMF_FRONT + 150, 116.0), (rb["s"] + 0.45 * wb / 2 + 34, 116.0),
            (rb["s"] + 0.45 * wb / 2, 188.0)]
    parts.append(turn([(r, s) for s, r in rear], "HPT rear shaft", INCONEL))
    parts += hpt_case()
    return parts


def hpt_case():
    n1, r1, n2, r2 = HPT["n1"], HPT["r1"], HPT["n2"], HPT["r2"]
    s0, s1 = 2440.0, TMF_FRONT - 20
    w1, w2 = r1["axial"] * 1.12, r2["axial"] * 1.12
    case = [(435.0, s0), (560.0, s0), (560.0, s0 + 14), (482.0, s0 + 14), (482.0, s1 - 14),
            (500.0, s1 - 14), (500.0, s1), (455.0, s1), (455.0, r2["s"] - w2 / 2 - 2),
            (448.0, r2["s"] - w2 / 2 - 2), (448.0, r1["s"] + w1 / 2 + 2), (440.0, r1["s"] + w1 / 2 + 2),
            (440.0, r1["s"] - w1 / 2 - 2), (435.0, r1["s"] - w1 / 2 - 2)]
    parts = [turn(case, "HPT case", INCONEL)]
    for stage, r, w, count, outer in ((1, r1, w1, 24, 440.0), (2, r2, w2, 11, 455.0)):
        pitch = 360.0 / count
        seg = turn(rect(r["tip"] + 1.2, outer, r["s"] - w / 2, r["s"] + w / 2),
                   f"HPT stage {stage} shroud", NICKEL, pitch * 0.996, -pitch * 0.498)
        parts.append(ring(seg, count, f"HPT stage {stage} shroud segments ({count})"))
    return parts


def power_turbine():
    parts = []
    disks = []
    for st in PT_STAGES:
        k, n, r = st["stage"], st["nozzle"], st["rotor"]
        color = COATED if k <= 3 else RENE
        if k > 1:  # the stage 1 nozzle belongs to the turbine mid frame
            seg = nozzle_segment(f"PT stage {k} nozzle segment", n["s"], n["hub"], n["tip"],
                                 n["axial"], n["per"], n["segments"], 32.0, -0.16, 0.11, NICKEL)
            parts.append(ring(seg, n["segments"], f"PT stage {k} nozzle ({n['segments']} x 6 vanes)"))
            # Seal support under the nozzle inner band, its honeycomb land just
            # clear of the spacer seal teeth of the disk ahead.
            prev = PT_STAGES[k - 2]["rotor"]
            w_prev = prev["axial"] * 1.12
            teeth_top = prev["hub"] - 48.0 - 0.6 * w_prev - 18.0 + 20.0
            parts.append(turn(rect(teeth_top + 1.0, n["hub"] - 9.5, n["s"] - n["axial"] * 0.45,
                                   n["s"] + n["axial"] * 0.45), f"PT stage {k} interstage seal", STEEL))
        blade, meta = turbine_blade(f"PT stage {k} blade", r["s"], r["hub"], r["tip"], r["axial"],
                                    r["count"], (-14.0, -34.0), (0.26, 0.14), (0.14, 0.07), color,
                                    shroud=6.0, root_depth=40.0)
        parts.append(ring(blade, r["count"], f"PT stage {k} blades ({r['count']}, tip shrouded)"))
        parts.append(disk_posts(f"PT stage {k} disk posts", r["s"], meta, r["count"], INCONEL))
        top = meta["root_bottom"] - 3
        disks.append((r, top, meta["w"]))
        parts.append(turn(rect(r["tip"] + 7, r["tip"] + 14, r["s"] - meta["w"] / 2 - 2,
                               r["s"] + meta["w"] / 2 + 2), f"PT stage {k} honeycomb shroud", STEEL))
    # Disks with integral spacers bolted into one spool [N, Fig 2-38].
    for i, (r, top, w) in enumerate(disks):
        body = _disk_body(f"PT stage {i + 1} disk", r["s"], top, w, 200.0, INCONEL)
        rs = top - 0.6 * w - 18
        extras = []
        if i + 1 < len(disks):
            joint = (r["s"] + disks[i + 1][0]["s"]) / 2
            extras.append(turn([(rs, r["s"] + 0.45 * w / 2), (rs + 10, r["s"] + 0.45 * w / 2),
                                (rs + 10, joint), (rs - 20, joint), (rs - 20, joint - 10), (rs, joint - 10)],
                               "spacer", INCONEL))
            for t in (0.35, 0.6):
                st = r["s"] + w / 2 + (joint - r["s"] - w / 2) * t
                extras.append(turn([(rs + 10, st - 3), (rs + 20, st - 0.5), (rs + 20, st + 0.5),
                                    (rs + 10, st + 3)], "seal", INCONEL))
        if i > 0:
            joint = (disks[i - 1][0]["s"] + r["s"]) / 2
            extras.append(turn([(rs, joint), (rs + 10, joint), (rs + 10, r["s"] - 0.45 * w / 2),
                                (rs, r["s"] - 0.45 * w / 2), (rs, joint + 10), (rs - 20, joint + 10),
                                (rs - 20, joint)], "spacer", INCONEL))
            parts.append(bolt_ring(30, rs - 10, joint - 10, joint + 10, 4.5, 8.0,
                                   f"PT spool bolts stage {i}-{i + 1}"))
        if extras:
            body = body.fuse(*extras).clean()
        parts.append(metal(body, f"PT stage {i + 1} disk and spacer", INCONEL))
    first, last = disks[0][0], disks[-1][0]
    front = [(TMF_AFT - 115, 116.0), (TMF_AFT - 115, 128.0), (first["s"] - 30, 128.0),
             (first["s"] - 10, 200.0), (first["s"] - 4, 200.0), (first["s"] - 4, 188.0),
             (first["s"] - 34, 116.0)]
    parts.append(turn([(r, s) for s, r in front], "PT front shaft", STEEL))
    rear = [(last["s"] + 4, 200.0), (last["s"] + 30, 130.0), (4440.0, 130.0), (4440.0, 230.0),
            (4460.0, 230.0), (4460.0, 118.0), (last["s"] + 34, 118.0), (last["s"] + 4, 188.0)]
    parts.append(turn([(r, s) for s, r in rear], "PT rear shaft and coupling adapter", STEEL))
    parts += pt_case()
    return parts


def pt_case():
    """Power turbine stator case: upper and lower halves [N, Fig 2-38]."""
    bands = []
    for st in PT_STAGES:
        n, r = st["nozzle"], st["rotor"]
        w = r["axial"] * 1.12
        if st["stage"] > 1:
            bands.append((n["s"] - n["axial"] * 0.575, n["s"] + n["axial"] * 0.575, n["tip"] + 16))
        bands.append((r["s"] - w / 2 - 2, r["s"] + w / 2 + 2, r["tip"] + 14))
    bands = [list(b) for b in bands]
    for left, right in zip(bands, bands[1:]):
        if left[1] > right[0]:
            left[1] = right[0] = (left[1] + right[0]) / 2
    inner = []
    for a, b, rad in bands:
        inner += [(rad, a), (rad, b)]
    s0, s1 = TMF_AFT, TRF_FRONT
    first, last = inner[0][0], inner[-1][0]
    # The outer wall is the bore dilated by the wall thickness: at each
    # station, WALL plus the largest bore radius within WALL fore or aft.
    # Copying each bore step at its own station would cross the wall where
    # the bore steps by more than the wall is thick (a 22 mm step under a
    # 14 mm wall pinches the case to nothing).
    WALL = 14.0
    lo, hi = bands[0][0], bands[-1][1]
    cuts = sorted({min(max(x, lo), hi) for a, b, _ in bands
                   for x in (a - WALL, a, a + WALL, b - WALL, b, b + WALL)})
    pieces = []
    for u, v in zip(cuts, cuts[1:]):
        if v - u <= 1e-9:
            continue
        mid = 0.5 * (u + v)
        rad = WALL + max(r for a, b, r in bands if a < mid + WALL and b > mid - WALL)
        if pieces and abs(pieces[-1][2] - rad) <= 1e-9:
            pieces[-1][1] = v
        else:
            pieces.append([u, v, rad])
    outer = []
    for u, v, rad in pieces:
        outer += [(rad, u), (rad, v)]
    profile = ([(first, s0)] + inner + [(last, s1), (last + 60, s1), (last + 60, s1 - 16),
                                        (outer[-1][0], s1 - 16)]
               + outer[::-1] + [(outer[0][0], s0 + 14), (720.0, s0 + 14), (720.0, s0)])
    parts = []
    for upper, half in ((True, "upper"), (False, "lower")):
        shell = turn(profile, f"PT stator case {half} half", PT_CASE, 180, 0 if upper else 180)
        flanges = []
        for side in (1, -1):
            # The flange root sits 1 mm inside the wall: on the outer surface it
            # would only touch the curved wall along the split line.
            rim = ([(side * (r - 1.0), -s) for r, s in outer]
                   + [(side * (r + 30), -s) for r, s in reversed(outer)])
            face = bd.Face(bd.Wire.make_polygon([(x, 0, z) for x, z in rim], close=True))
            flanges.append(bd.extrude(face, amount=14, dir=(0, 1 if upper else -1, 0)))
        parts.append(metal(shell.fuse(*flanges).clean(), f"PT stator case {half} half", PT_CASE))
    return parts
