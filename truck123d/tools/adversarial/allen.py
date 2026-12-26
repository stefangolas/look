"""Complete enumeration of two axis-aligned boxes, by Allen interval relation.

On one axis, interval B stands to interval A in one of Allen's 13
relations; seven hold an endpoint equality (meets, starts, finishes,
equals, ...), six are strict. Reflecting the axis maps each relation to its
mirror (starts <-> finishes, before <-> after, ...), leaving 8 classes, and
the box A is a cube, so permuting axes is a symmetry too: the canonical
configurations are the multisets of 3 classes, C(10, 3) = 120. Every one is
run under union, intersection and both differences, exactly and with each
coinciding endpoint moved by +-delta, and under the rigid transforms of
adv.py. Volumes are exact: inclusion-exclusion of the overlap box.

usage:
  python allen.py run EXTDIR OUTDIR [--deltas 1e-12,1e-9,1e-6,1e-4]
"""
import argparse
import itertools
import json
import os
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import adv  # noqa: E402

A = (0.0, 10.0)
EXACT_BAND_REL = 1.0e-9
EMPTY_REF_TOL = 1.0e-9
# Interval B for each class representative, with the endpoints of B that
# coincide with an endpoint of A (0: start, 1: end), for perturbation.
CLASSES = {
    "before": ((12.0, 16.0), ()),
    "meets": ((10.0, 14.0), (0,)),
    "overlaps": ((6.0, 14.0), ()),
    "starts": ((0.0, 14.0), (0,)),
    "during": ((-3.0, 13.0), ()),
    "started_by": ((0.0, 6.0), (0,)),
    "contains": ((3.0, 7.0), ()),
    "equals": ((0.0, 10.0), (0, 1)),
}
OPS = {
    "union": lambda va, vb, vi: va + vb - vi,
    "intersect": lambda va, vb, vi: vi,
    "a_minus_b": lambda va, vb, vi: va - vi,
    "b_minus_a": lambda va, vb, vi: vb - vi,
}


def overlap(a, b):
    return max(0.0, min(a[1], b[1]) - max(a[0], b[0]))


def _remaining_pieces(keep, cut):
    """Positive-length intervals of ``keep \\ cut``."""
    out = []
    if cut[1] <= keep[0] or cut[0] >= keep[1]:
        out.append(keep[1] - keep[0])
    else:
        if cut[0] > keep[0]:
            out.append(cut[0] - keep[0])
        if cut[1] < keep[1]:
            out.append(keep[1] - cut[1])
    return [w for w in out if w > 0.0]


def _boxes_extent(a_boxes, b_boxes):
    """Translation- and rotation-invariant centroid diameter (2 * r_max / sqrt(3))."""
    pts = [
        (x, y, z)
        for box in (a_boxes, b_boxes)
        for x in box[0]
        for y in box[1]
        for z in box[2]
    ]
    n = len(pts)
    cx = sum(p[0] for p in pts) / n
    cy = sum(p[1] for p in pts) / n
    cz = sum(p[2] for p in pts) / n
    r_max = max(
        ((p[0] - cx) ** 2 + (p[1] - cy) ** 2 + (p[2] - cz) ** 2) ** 0.5
        for p in pts
    )
    return max(2.0 * r_max / (3.0 ** 0.5), 1.0e-12)


def _min_slab_thickness(a_boxes, b_boxes, op, ref):
    """Smallest slab thickness of a non-empty Boolean result, or ``None``."""
    if ref is None or abs(ref) <= EMPTY_REF_TOL:
        return None
    if op == "intersect":
        return min(overlap(a_boxes[i], b_boxes[i]) for i in range(3))
    if op == "union":
        return min(
            min(hi - lo for lo, hi in a_boxes),
            min(hi - lo for lo, hi in b_boxes),
        )
    keep, cut = (a_boxes, b_boxes) if op == "a_minus_b" else (b_boxes, a_boxes)
    slabs = []
    for i in range(3):
        for width in _remaining_pieces(keep[i], cut[i]):
            dims = [width] + [keep[j][1] - keep[j][0] for j in range(3) if j != i]
            slabs.append(min(dims))
    return max(slabs) if slabs else None


def configs():
    return list(itertools.combinations_with_replacement(sorted(CLASSES), 3))


def case_geometry(rels, shifts, op):
    """Build tree, exact ref, invariant span, and smallest slab thickness."""
    bs = []
    for axis, rel in enumerate(rels):
        (lo, hi), _ = CLASSES[rel]
        lo += shifts[axis].get(0, 0.0)
        hi += shifts[axis].get(1, 0.0)
        bs.append((lo, hi))
    a_boxes = [A, A, A]
    size = [b[1] - b[0] for b in bs]
    center = [0.5 * (b[0] + b[1]) for b in bs]
    box_a = adv.box(10.0, 10.0, 10.0, (5.0, 5.0, 5.0))
    box_b = adv.box(*size, center)
    va, vb = 1000.0, size[0] * size[1] * size[2]
    vi = overlap(A, bs[0]) * overlap(A, bs[1]) * overlap(A, bs[2])
    if op == "b_minus_a":
        tree = adv.op("subtract", box_b, box_a)
    elif op == "a_minus_b":
        tree = adv.op("subtract", box_a, box_b)
    else:
        tree = adv.op(op, box_a, box_b)
    ref = OPS[op](va, vb, vi)
    span = _boxes_extent(a_boxes, bs)
    feature = _min_slab_thickness(a_boxes, bs, op, ref)
    return tree, ref, span, feature


def case_tree(rels, shifts, op):
    """rels: 3 class names; shifts: per axis, per coinciding endpoint, the
    offset applied to B's endpoint."""
    tree, ref, _, _ = case_geometry(rels, shifts, op)
    return tree, ref


def build_cases(deltas):
    cases = []
    for rels in configs():
        coinciding = [(axis, end) for axis, rel in enumerate(rels) for end in CLASSES[rel][1]]
        variants = [("exact", 0.0, [{}, {}, {}])]
        for d in deltas:
            for sign in (1.0, -1.0):
                if not coinciding:
                    continue
                shifts = [{}, {}, {}]
                for axis, end in coinciding:
                    shifts[axis][end] = sign * d
                variants.append((f"{'+' if sign > 0 else '-'}{d:g}", sign * d, shifts))
        for op in OPS:
            for vname, signed, shifts in variants:
                tree, ref, span, feature = case_geometry(rels, shifts, op)
                is_sub_band = (
                    vname != "exact"
                    and feature is not None
                    and 0.0 < feature < EXACT_BAND_REL * span
                )
                stratum = "sub_band" if is_sub_band else "resolved"
                transforms = ("id", "far", "rot", "far_rot") if vname == "exact" else ("id", "far_rot")
                for tname in transforms:
                    moved = adv.TRANSFORMS[tname](tree)
                    cid = f"{'.'.join(rels)}/{op}/{vname}/{tname}"
                    cases.append({"id": cid, "family": f"allen:{'.'.join(rels)}:{op}",
                                  "variant": op, "delta": signed, "transform": tname,
                                  "ref": ref, "span": span, "feature": feature,
                                  "tree": moved, "stratum": stratum, "delta_stratum": vname})
    return cases


def judge(cases, results):
    verdicts = adv.judge(cases, results, {})
    by_id = {c["id"]: c for c in cases}
    out = []
    for v in verdicts:
        c = by_id[v["id"]]
        v["stratum"] = c["stratum"]
        v["delta_stratum"] = c.get("delta_stratum", c["stratum"])
        v["op"] = c["variant"]
        # An empty result is a correct answer, whatever form it takes.
        if c["ref"] is not None and abs(c["ref"]) <= EMPTY_REF_TOL and v["fails"] and not v["ok"]:
            v["fails"] = [("empty_refused", v.get("refusal", ""))]
        out.append(v)
    return out


def summary(verdicts):
    from collections import Counter

    lines = []
    total = len(verdicts)
    real = [v for v in verdicts if any(f[0] != "empty_refused" for f in v["fails"])]
    empty = [v for v in verdicts if v["fails"] and v not in real]
    lines.append(f"{total} cases, {total - len(real) - len(empty)} pass, {len(real)} fail, "
                 f"{len(empty)} empty results refused (informational)")
    for stratum in ("resolved", "sub_band"):
        part = [v for v in verdicts if v["stratum"] == stratum]
        bad = [v for v in real if v["stratum"] == stratum]
        lines.append(f"stratum {stratum}: {len(part)} cases, {len(bad)} fail")
        by = Counter()
        ex = {}
        for v in bad:
            ds = v.get("delta_stratum", v["stratum"])
            for check, detail in v["fails"]:
                if check == "empty_refused":
                    continue
                kind = adv.refusal_kind(detail) if check in ("refused", "refusal_not_invariant") else ""
                key = (v["op"], ds if ds == "exact" else "perturbed", check, kind)
                by[key] += 1
                ex.setdefault(key, v["id"])
        for key, n in by.most_common(40):
            lines.append(f"  {n:5d}  {key[0]:10s} {key[1]:9s} {key[2]:22s} {key[3][:55]:55s} e.g. {ex[key]}")
    deltas = Counter()
    for v in real:
        deltas[(v["stratum"], v.get("delta_stratum", v["stratum"]))] += 1
    lines.append(
        "failures by delta stratum: "
        + ", ".join(f"{s}/{d}: {n}" for (s, d), n in sorted(deltas.items()))
    )
    return "\n".join(lines)


def selftest():
    cases = build_cases([1e-12, 1e-9, 1e-6, 1e-4])
    assert len(cases) == 8320, f"expected 8320 cases, got {len(cases)}"
    sub = [c for c in cases if c["stratum"] == "sub_band"]
    res = [c for c in cases if c["stratum"] == "resolved"]
    assert len(sub) == 102, f"expected 102 sub_band cases (51 x id/far_rot), got {len(sub)}"
    assert all(abs(abs(c["delta"]) - 1.0e-9) < 1e-20 for c in sub)
    assert all(c["ref"] is not None and abs(c["ref"]) > EMPTY_REF_TOL for c in sub)
    assert sum(1 for c in sub if c["delta"] > 0 and c["transform"] == "id") == 15
    assert sum(1 for c in sub if c["delta"] < 0 and c["transform"] == "id") == 36
    assert all(
        c["delta"] == 0.0
        or abs(c["ref"]) <= EMPTY_REF_TOL
        or (c["feature"] >= 9.9e-7 and c["feature"] >= EXACT_BAND_REL * c["span"])
        for c in res
    ), "resolved non-empty perturbed case has sub-band feature"

    # Synthetic judge/summary check: sub_band refusals stay failed and split out.
    sample = [c for c in sub if c["transform"] == "id"][:2] + [
        c for c in res if c["delta_stratum"] == "+1e-06" and c["transform"] == "id"
    ][:2]
    fake_results = {
        sample[0]["id"]: {"ok": False, "refusal": "R6-assemble refused: NotBuilt"},
        sample[1]["id"]: {"ok": False, "refusal": "R6-assemble refused: NotBuilt"},
        sample[2]["id"]: {"ok": True, "volume": sample[2]["ref"], "area": 1.0},
        sample[3]["id"]: {"ok": True, "volume": sample[3]["ref"], "area": 1.0},
    }
    verdicts = judge(sample, fake_results)
    assert sum(1 for v in verdicts if v["fails"]) == 2
    assert sum(1 for v in verdicts if v["fails"] and v["stratum"] == "sub_band") == 2
    text = summary(verdicts)
    assert "4 cases, 2 pass, 2 fail" in text, text
    assert "stratum resolved: 2 cases, 0 fail" in text, text
    assert "stratum sub_band: 2 cases, 2 fail" in text, text
    print(f"allen.py selftest PASSED ({len(cases)} cases: {len(res)} resolved, {len(sub)} sub_band)")


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("selftest")
    c = sub.add_parser("cases")
    c.add_argument("--deltas", default="1e-12,1e-9,1e-6,1e-4")
    r = sub.add_parser("run")
    r.add_argument("ext")
    r.add_argument("out")
    r.add_argument("--deltas", default="1e-12,1e-9,1e-6,1e-4")
    r.add_argument("--timeout", type=float, default=120)
    j = sub.add_parser("judge")
    j.add_argument("out")
    j.add_argument("--deltas", default="1e-12,1e-9,1e-6,1e-4")
    args = ap.parse_args()

    if args.cmd == "selftest":
        selftest()
        return

    deltas = [float(d) for d in args.deltas.split(",")]
    cases = build_cases(deltas)
    if args.cmd == "cases":
        from collections import Counter

        print(json.dumps({
            "total": len(cases),
            "by_stratum": dict(Counter(c["stratum"] for c in cases)),
            "by_delta_stratum": dict(
                sorted(Counter(f"{c['stratum']}/{c['delta_stratum']}" for c in cases).items())
            ),
        }, indent=2, default=str))
        return

    out = Path(args.out)
    if args.cmd == "judge":
        results = {r["id"]: r for r in adv.read_jsonl(out / "results.jsonl") if "ok" in r}
    else:
        results = adv.run_cases(os.path.abspath(args.ext), cases, out, args.timeout)
    verdicts = judge(cases, results)
    with open(out / "verdicts.jsonl", "w", encoding="utf-8") as f:
        for v in verdicts:
            f.write(json.dumps(v) + "\n")
    text = summary(verdicts) + "\n" + adv.signature_summary(verdicts, adv.signatures(out, results))
    (out / "summary.txt").write_text(text, encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
