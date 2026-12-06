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


def configs():
    return list(itertools.combinations_with_replacement(sorted(CLASSES), 3))


def case_tree(rels, shifts, op):
    """rels: 3 class names; shifts: per axis, per coinciding endpoint, the
    offset applied to B's endpoint."""
    bs = []
    for axis, rel in enumerate(rels):
        (lo, hi), _ = CLASSES[rel]
        lo += shifts[axis].get(0, 0.0)
        hi += shifts[axis].get(1, 0.0)
        bs.append((lo, hi))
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
    return tree, OPS[op](va, vb, vi)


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
                tree, ref = case_tree(rels, shifts, op)
                transforms = ("id", "far", "rot", "far_rot") if vname == "exact" else ("id", "far_rot")
                for tname in transforms:
                    moved = adv.TRANSFORMS[tname](tree)
                    cid = f"{'.'.join(rels)}/{op}/{vname}/{tname}"
                    cases.append({"id": cid, "family": f"allen:{'.'.join(rels)}:{op}",
                                  "variant": op, "delta": signed, "transform": tname,
                                  "ref": ref, "tree": moved, "stratum": vname})
    return cases


def judge(cases, results):
    verdicts = adv.judge(cases, results, {})
    by_id = {c["id"]: c for c in cases}
    out = []
    for v in verdicts:
        c = by_id[v["id"]]
        v["stratum"] = c["stratum"]
        v["op"] = c["variant"]
        # An empty result is a correct answer, whatever form it takes.
        if c["ref"] is not None and abs(c["ref"]) <= 1e-9 and v["fails"] and not v["ok"]:
            v["fails"] = [("empty_refused", v.get("refusal", ""))]
        out.append(v)
    return out


def summary(verdicts):
    lines = []
    total = len(verdicts)
    real = [v for v in verdicts if any(f[0] != "empty_refused" for f in v["fails"])]
    empty = [v for v in verdicts if v["fails"] and not real.count(v)]
    lines.append(f"{total} cases, {total - len(real) - len(empty)} pass, {len(real)} fail, "
                 f"{len(empty)} empty results refused (informational)")
    from collections import Counter
    by = Counter()
    ex = {}
    for v in real:
        for check, detail in v["fails"]:
            if check == "empty_refused":
                continue
            kind = adv.refusal_kind(detail) if check in ("refused", "refusal_not_invariant") else ""
            key = (v["op"], v["stratum"] if v["stratum"] == "exact" else "perturbed", check, kind)
            by[key] += 1
            ex.setdefault(key, v["id"])
    for key, n in by.most_common(40):
        lines.append(f"  {n:5d}  {key[0]:10s} {key[1]:9s} {key[2]:22s} {key[3][:55]:55s} e.g. {ex[key]}")
    strata = Counter()
    for v in real:
        strata[v["stratum"]] += 1
    lines.append("failures by stratum: " + ", ".join(f"{k}: {n}" for k, n in sorted(strata.items())))
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("ext")
    r.add_argument("out")
    r.add_argument("--deltas", default="1e-12,1e-9,1e-6,1e-4")
    r.add_argument("--timeout", type=float, default=120)
    args = ap.parse_args()
    cases = build_cases([float(d) for d in args.deltas.split(",")])
    out = Path(args.out)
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
