"""Adversarial degeneracy cases for the boolean kernel.

Each family is a small CSG recipe with one knob, delta, that moves its
geometry through a special position: exact coincidence at 0, and just off
it at 1e-12 ... 1e-2. Every case runs under rigid transforms (a far
translation, an irrational rotation, both) and operand permutation, and is
judged by:

  reference   a closed-form volume where the family has one, otherwise the
              independent CSG membership oracle (Monte Carlo, 4 sigma);
  invariance  the volume must not change under a transform;
  refusal     a case that builds untransformed must build transformed.

usage:
  python adv.py run   EXTDIR OUTDIR [--families a,b] [--deltas ...] [--timeout S]
  python adv.py report OUTDIR
  python adv.py shrink EXTDIR OUTDIR CASE_ID

OUTDIR gets cases.jsonl, results.jsonl, verdicts.jsonl and a summary with
failures bucketed by family, check and refusal kind.
"""
import argparse
import itertools
import json
import math
import re
import os
import subprocess
import sys
import time
from collections import Counter, defaultdict
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "equiv"))
import csg  # noqa: E402

DELTAS = [0.0, 1e-12, 1e-9, 1e-6, 1e-4, 1e-2]

# --------------------------------------------------------------------------
# Tree builders


def frame(z_dir):
    z = np.asarray(z_dir, float)
    z /= np.linalg.norm(z)
    ref = np.array([0.0, 0.0, 1.0]) if abs(z[2]) < 0.9 else np.array([1.0, 0.0, 0.0])
    x = np.cross(ref, z)
    x /= np.linalg.norm(x)
    y = np.cross(z, x)
    return {"x_dir": x.tolist(), "y_dir": y.tolist(), "z_dir": z.tolist()}


def part(solid, at=(0.0, 0.0, 0.0), rotation=None, rz=0.0):
    spec = {"solid": solid, "x": float(at[0]), "y": float(at[1]), "z": float(at[2]), "rz": rz}
    if rotation:
        spec["rotation"] = rotation
    return {"part": spec}


def cylinder(radius, height, center, axis=(0, 0, 1)):
    return part({"kind": "cylinder", "radius": radius, "height": height, "axis": "z"},
                center, frame(axis))


def box(lx, ly, lz, center):
    return part({"kind": "box", "length": lx, "width": ly, "height": lz}, center)


def lathe(rz_pairs, arc_deg=360.0, at=(0.0, 0.0, 0.0), rz=0.0):
    pts = list(rz_pairs)
    edges = [{"kind": "line", "a": list(a), "b": list(b)}
             for a, b in zip(pts, pts[1:] + pts[:1])]
    return part({"kind": "lathe", "profile": edges, "arc_deg": arc_deg}, at, rz=rz)


def op(mode, *nodes):
    tree = nodes[0]
    for n in nodes[1:]:
        tree = {"boolean": {"mode": mode, "a": tree, "b": n}}
    return tree


# --------------------------------------------------------------------------
# Families: (delta, variant) -> (tree, reference volume or None)


def coaxial_union_volume(cyls, zlo, zhi):
    """Exact volume inside the slab zlo..zhi of a union of z-coaxial
    cylinders given as (radius, z0, z1)."""
    cuts = sorted({zlo, zhi, *[c for _, a, b in cyls for c in (a, b) if zlo < c < zhi]})
    vol = 0.0
    for a, b in zip(cuts, cuts[1:]):
        mid = 0.5 * (a + b)
        r = max([rad for rad, z0, z1 in cyls if z0 <= mid <= z1] or [0.0])
        vol += math.pi * r * r * (b - a)
    return vol


def fam_concurrent(delta, k):
    """k equal cylinders tilted out of one start point; start points spread
    by delta. At 0 every start cap passes through the centre."""
    parts = []
    for i in range(k):
        a = 2 * math.pi * i / k
        axis = np.array([math.cos(a), math.sin(a), 0.35])
        axis /= np.linalg.norm(axis)
        start = np.array([math.cos(a), math.sin(a), 0.0]) * delta
        parts.append(cylinder(1.8, 30.0, start + axis * 15.0, axis))
    return op("union", *parts), None


def fam_counterbore(delta, k):
    """Through hole plus counterbore in a plate: the hole's ends and the
    counterbore's top are flush with the plate faces, offset by delta."""
    plate = box(40.0, 40.0, 20.0, (0, 0, 10.0))
    hole_h = 20.0 + delta
    hole = cylinder(4.0, hole_h, (0, 0, 10.0))
    cb_depth = 6.0
    cb_center = 20.0 - cb_depth / 2 + (delta if k else 0.0)
    cb = cylinder(7.0, cb_depth, (0, 0, cb_center))
    cyls = [(4.0, 10.0 - hole_h / 2, 10.0 + hole_h / 2),
            (7.0, cb_center - cb_depth / 2, cb_center + cb_depth / 2)]
    ref = 40 * 40 * 20 - coaxial_union_volume(cyls, 0.0, 20.0)
    return op("subtract", plate, hole, cb), ref


def fam_sectors(delta, k):
    """n narrow annular sectors around one axis, gaps of delta between them;
    variant 1 also unions the ring the sectors stand on (their inner
    cylinder faces coincide with its outer face)."""
    n, theta, r0, r1, h = 12, 9.47, 200.0, 240.0, 30.0
    sect = []
    for i in range(n):
        gap = math.degrees(delta / r1)
        sect.append(lathe([(r0, 0.0), (r1, 0.0), (r1, h), (r0, h)], theta,
                          rz=i * (theta + gap)))
    vol = n * math.radians(theta) / 2 * (r1 * r1 - r0 * r0) * h
    parts = sect
    if k:
        ring = lathe([(150.0, 0.0), (r0, 0.0), (r0, h), (150.0, h)])
        parts = [ring] + sect
        vol += math.pi * (r0 * r0 - 150.0 ** 2) * h
    if delta == 0.0 and n * theta > 360.0:
        return op("union", *parts), None
    return op("union", *parts), vol


def fam_fins(delta, k):
    """A base plate and N fins standing on it: fin bottoms sit delta below
    the plate top (0 = coplanar contact); variant 1 also packs the fins
    side by side, gap delta, so neighbours share side faces at 0."""
    base = box(100.0, 40.0, 10.0, (0, 0, 5.0))
    n, t, hgt = 9, 1.0, 15.0
    pitch = (t + delta) if k else 10.0
    fins = []
    for i in range(n):
        x = -40.0 + i * pitch
        fins.append(box(t, 40.0, hgt, (x, 0.0, 10.0 - delta + hgt / 2)))
    sink = max(delta, 0.0)
    fin_vol = n * t * 40.0 * hgt - n * t * 40.0 * sink
    ref = 100 * 40 * 10 + fin_vol
    if k and delta < 0:
        return op("union", base, *fins), None
    return op("union", base, *fins), ref


def fam_tee(delta, k):
    """Pipe tee: main run along x, branch along z from the centre, branch
    radius r (1 + delta). At 0 the walls are tangent where the two
    intersection ellipses cross."""
    r, length = 10.0, 80.0
    main = cylinder(r, length, (0, 0, 0), (1, 0, 0))
    rb = r * (1 + delta)
    branch = cylinder(rb, 40.0, (0, 0, 20.0), (0, 0, 1))
    ref = None
    if delta == 0.0:
        # perpendicular equal cylinders meet in 16 r^3 / 3; the branch is
        # the upper half of its cylinder through the main one.
        ref = math.pi * r * r * length + math.pi * r * r * 40.0 - 8 * r ** 3 / 3
    tree = op("union", main, branch) if k == 0 else op("subtract", main, branch)
    if k:
        ref = None if delta else math.pi * r * r * length - 8 * r ** 3 / 3
    return tree, ref


def fam_flange(delta, k):
    """A ring whose outer wall steps up and down, with a box flange seated
    1 mm into it; the flange's end faces sit delta from the steps."""
    prof = [(80.0, 0.0), (100.0, 0.0), (100.0, 30.0), (102.0, 30.0), (102.0, 60.0),
            (100.0, 60.0), (100.0, 90.0), (80.0, 90.0)]
    ring = lathe(prof)
    lo, hi = (30.0 + delta, 60.0 - delta) if k else (0.0 + delta, 90.0 - delta)
    fl = box(40.0, 12.0, hi - lo, (100.0 - 1.0 + 20.0, 6.0, 0.5 * (lo + hi)))
    return op("union", ring, fl), None


FAMILIES = {
    "concurrent": (fam_concurrent, [3, 4, 6]),
    "counterbore": (fam_counterbore, [0, 1]),
    "sectors": (fam_sectors, [0, 1]),
    "fins": (fam_fins, [0, 1]),
    "tee": (fam_tee, [0, 1]),
    "flange": (fam_flange, [0, 1]),
}

# --------------------------------------------------------------------------
# Transforms


def rotation_matrix(axis, angle):
    a = np.asarray(axis, float)
    a /= np.linalg.norm(a)
    k = np.array([[0, -a[2], a[1]], [a[2], 0, -a[0]], [-a[1], a[0], 0]])
    return np.eye(3) + math.sin(angle) * k + (1 - math.cos(angle)) * k @ k


FAR = np.array([1234.5678, -2345.6789, 3456.7891])
ROT = rotation_matrix((1.0, 2.0, 3.0), 0.7371)


def moved(tree, rot, shift):
    def walk(n):
        if "part" in n:
            p = dict(n["part"])
            if p.get("mirror"):
                raise ValueError("moved does not support mirrored parts")
            rot_spec = p.get("rotation")
            if rot_spec:
                r = np.column_stack(
                    [rot_spec["x_dir"], rot_spec["y_dir"], rot_spec["z_dir"]]
                ).astype(float)
            else:
                ang = math.radians(p.get("rz", 0.0) or 0.0)
                c, s = math.cos(ang), math.sin(ang)
                r = np.array([[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]])
            t = np.array([p.get("x", 0.0), p.get("y", 0.0), p.get("z", 0.0)], float)
            # Keep local scale separate from the orthonormal rotation frame.
            r2, t2 = rot @ r, rot @ t + shift
            p.pop("rz", None)
            p["rotation"] = {"x_dir": r2[:, 0].tolist(), "y_dir": r2[:, 1].tolist(),
                             "z_dir": r2[:, 2].tolist()}
            p["x"], p["y"], p["z"] = (float(v) for v in t2)
            p["rz"] = 0.0
            return {"part": p}
        if "boolean" in n:
            b = dict(n["boolean"])
            b["a"], b["b"] = walk(b["a"]), walk(b["b"])
            return {"boolean": b}
        raise ValueError("unexpected node")
    return walk(tree)


def flattened(tree):
    """(mode, leaves) for a left-deep chain of one mode, else None."""
    leaves, node, mode = [], tree, None
    while "boolean" in node:
        b = node["boolean"]
        if mode is None:
            mode = b["mode"]
        elif b["mode"] != mode:
            return None
        leaves.append(b["b"])
        node = b["a"]
    leaves.append(node)
    return mode, leaves[::-1]


def permuted(tree):
    flat = flattened(tree)
    if not flat:
        return None
    mode, leaves = flat
    if mode == "union" and len(leaves) > 1:
        return op("union", *leaves[::-1])
    if mode == "subtract" and len(leaves) > 2:
        return op("subtract", leaves[0], *leaves[:0:-1])
    return None


TRANSFORMS = {
    "id": lambda t: t,
    "far": lambda t: moved(t, np.eye(3), FAR),
    "rot": lambda t: moved(t, ROT, np.zeros(3)),
    "far_rot": lambda t: moved(t, ROT, FAR),
    "perm": permuted,
}

# --------------------------------------------------------------------------
# Running


def build_cases(families, deltas):
    cases = []
    for name in families:
        fn, variants = FAMILIES[name]
        for k, delta in itertools.product(variants, deltas):
            tree, ref = fn(delta, k)
            for tname, tf in TRANSFORMS.items():
                moved_tree = tf(tree)
                if moved_tree is None:
                    continue
                cid = f"{name}/v{k}/d{delta:g}/{tname}"
                cases.append({"id": cid, "family": name, "variant": k, "delta": delta,
                              "transform": tname, "ref": ref, "tree": moved_tree})
    return cases


def run_cases(ext, cases, out_dir, timeout):
    out_dir.mkdir(parents=True, exist_ok=True)
    cases_path, res_path = out_dir / "cases.jsonl", out_dir / "results.jsonl"
    with open(cases_path, "w", encoding="utf-8") as f:
        for c in cases:
            f.write(json.dumps({"id": c["id"], "tree": c["tree"]}) + "\n")
    skip = []
    while True:
        env = dict(os.environ)
        if os.environ.get("ADV_SIGNATURES", "1") != "0":
            env["LOOK_DIAG"] = str(out_dir / "diag.jsonl")
        proc = subprocess.Popen([sys.executable, str(HERE / "worker.py"), ext, str(cases_path),
                                 str(res_path), *skip], stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL, env=env)
        last, mark = time.time(), -1
        while proc.poll() is None:
            time.sleep(0.5)
            size = res_path.stat().st_size if res_path.exists() else 0
            if size != mark:
                mark, last = size, time.time()
            elif time.time() - last > timeout:
                proc.kill()
                break
        records = read_jsonl(res_path)
        finished = {r["id"] for r in records if "ok" in r}
        hung = [r["id"] for r in records if r.get("started") and r["id"] not in finished]
        new = [h for h in hung if h not in skip]
        if proc.returncode == 0 and not new:
            break
        if not new:
            break
        with open(res_path, "a", encoding="utf-8") as f:
            for h in new:
                f.write(json.dumps({"id": h, "ok": False, "refusal": "crash or timeout",
                                    "seconds": None}) + "\n")
        skip += new
    return {r["id"]: r for r in read_jsonl(res_path) if "ok" in r}


def read_jsonl(path):
    if not Path(path).exists():
        return []
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def oracle_volume(tree, samples=400_000, seed=7):
    o = csg.Oracle(tree)
    lo, hi = csg.node_bounds(tree, None)
    lo, hi = np.array(lo, float), np.array(hi, float)
    pad = 1e-6 * (1 + np.abs(hi - lo))
    lo, hi = lo - pad, hi + pad
    rng = np.random.default_rng(seed)
    hit, n = 0, 0
    while n < samples:
        p = lo + (hi - lo) * rng.random((100_000, 3))
        hit += int(o.inside(p).sum())
        n += len(p)
    v = float(np.prod(hi - lo))
    return hit / n * v, v * math.sqrt(max(hit * (1 - hit / n), 1.0)) / n


FAILURE_RULES = ("refusal", "refused", "unpaired_before_repair", "not_built")


def signatures(out_dir, results):
    """Each failed case's root-cause signature: the earliest stage that
    recorded a refusal or repair, and the rules it recorded, from the slice
    of the decision log the case wrote."""
    path = Path(out_dir) / "diag.jsonl"
    if not path.exists():
        return {}
    out = {}
    log = open(path, "rb")
    for cid, r in results.items():
        span = r.get("diag")
        if r.get("ok") or not span:
            continue
        # Read only this case's slice: the whole log can be gigabytes.
        log.seek(span[0])
        recs = []
        for line in log.read(span[1] - span[0]).splitlines():
            try:
                recs.append(json.loads(line))
            except ValueError:
                continue
        hits = [x for x in recs if x.get("outcome") in FAILURE_RULES or x.get("rule") in FAILURE_RULES]
        if not hits:
            out[cid] = "no-record"
            continue
        # The pattern most of the failing records share: rule, the kinds of
        # the ids involved (seed, local, vertex, arc, triple) and the use
        # count (2 on a duplicated edge, 1 or 3 on an unpaired one).
        from collections import Counter
        patterns = Counter()
        for x in hits:
            kinds = "+".join(sorted({(n.split() or ["?"])[0] for n in x.get("names") or []}))
            m = re.search(r"uses (\d+)", x.get("text") or "")
            uses = f" uses{m.group(1)}" if m else ""
            patterns[f"{x.get('stage')}.{x.get('rule')} {kinds}{uses}"] += 1
        out[cid] = patterns.most_common(1)[0][0]
    return out


def signature_summary(verdicts, sigs):
    from collections import Counter, defaultdict
    by = Counter()
    fams = defaultdict(set)
    ex = {}
    for v in verdicts:
        if not v["fails"] or v["id"] not in sigs:
            continue
        sig = sigs[v["id"]]
        by[sig] += 1
        fams[sig].add(v["family"].split(":")[0])
        ex.setdefault(sig, v["id"])
    lines = ["by root-cause signature (all families):"]
    for sig, n in by.most_common(25):
        lines.append(f"  {n:5d}  {sig[:90]:90s} families={','.join(sorted(fams[sig]))[:60]} e.g. {ex[sig]}")
    return "\n".join(lines)


def refusal_kind(text):
    head = text.split("<-")[0]
    return head.replace("kernel refusal:", "").strip()[:90]


def _char_volume(case):
    """Characteristic model volume for scaling zero-reference checks."""
    if case is None:
        return 1.0
    if case.get("char_vol") is not None:
        val = float(case["char_vol"])
        if math.isfinite(val) and val > 0.0:
            return val
    tree = case.get("tree")
    if tree is not None:
        try:
            lo, hi = csg.node_bounds(tree, None)
            ext = np.maximum(np.asarray(hi, float) - np.asarray(lo, float), 0.0)
            vol = float(np.prod(ext))
            if math.isfinite(vol) and vol > 0.0:
                return vol
        except Exception:
            pass
    return 1.0


def judge(cases, results, mc_cache):
    by_group = defaultdict(dict)
    for c in cases:
        by_group[(c["family"], c["variant"], c["delta"])][c["transform"]] = c
    verdicts = []
    for key, group in by_group.items():
        base = group.get("id")
        base_r = results.get(base["id"]) if base else None
        ref_case = base or next(iter(group.values()))
        ref, ref_kind = ref_case["ref"], "closed_form"
        char_vol = _char_volume(ref_case)
        if ref is None and base_r and base_r.get("ok"):
            if key not in mc_cache:
                mc_cache[key] = oracle_volume(base["tree"])
            ref, ref_kind = mc_cache[key]
            ref_kind = ("oracle", ref_kind)
        for tname, c in group.items():
            r = results.get(c["id"], {"ok": False, "refusal": "no result"})
            v = {"id": c["id"], "family": c["family"], "transform": tname, "delta": c["delta"],
                 "ok": r.get("ok"), "seconds": r.get("seconds")}
            fails = []
            if not r.get("ok"):
                kind = refusal_kind(r.get("refusal", ""))
                v["refusal"] = kind
                if tname != "id" and base_r and base_r.get("ok"):
                    fails.append(("refusal_not_invariant", kind))
                elif tname == "id":
                    fails.append(("refused", kind))
            else:
                vol = r["volume"]
                v["volume"] = vol
                if ref_kind == "closed_form" and ref is not None:
                    if ref == 0.0:
                        abs_err = abs(vol)
                        v["ref_abs"] = abs_err
                        if abs_err > 1e-6 * char_vol:
                            fails.append(("wrong_volume", f"abs {abs_err:.1e}"))
                    else:
                        rel = abs(vol - ref) / abs(ref)
                        v["ref_rel"] = rel
                        if rel > 1e-6:
                            fails.append(("wrong_volume", f"rel {rel:.1e}"))
                elif isinstance(ref_kind, tuple):
                    sigma = ref_kind[1]
                    z = (vol - ref) / max(sigma, 1e-12)
                    v["oracle_z"] = z
                    tol_ref = abs(ref) if ref != 0.0 else char_vol
                    if abs(z) > 4 and abs(vol - ref) > 1e-6 * tol_ref:
                        fails.append(("oracle_mismatch", f"z {z:+.1f}"))
                if tname != "id" and base_r and base_r.get("ok"):
                    bvol = base_r["volume"]
                    denom = max(abs(bvol), 1e-9 * char_vol)
                    rel = abs(vol - bvol) / denom
                    v["invariance_rel"] = rel
                    if rel > 1e-7:
                        fails.append(("not_invariant", f"rel {rel:.1e}"))
            v["fails"] = fails
            verdicts.append(v)
    return verdicts


def summary(verdicts):
    lines = []
    total = len(verdicts)
    failed = [v for v in verdicts if v["fails"]]
    lines.append(f"{total} cases, {total - len(failed)} pass, {len(failed)} fail")
    buckets = Counter()
    examples = {}
    for v in failed:
        for check, detail in v["fails"]:
            kind = detail if check in ("refused", "refusal_not_invariant") else ""
            key = (v["family"], check, kind)
            buckets[key] += 1
            examples.setdefault(key, v["id"])
    for (fam, check, kind), n in sorted(buckets.items(), key=lambda kv: -kv[1]):
        lines.append(f"  {n:4d}  {fam:12s} {check:22s} {kind[:60]:60s} e.g. {examples[(fam, check, kind)]}")
    slow = sorted((v for v in verdicts if v.get("seconds")), key=lambda v: -v["seconds"])[:5]
    lines.append("slowest: " + ", ".join(f"{v['id']} {v['seconds']}s" for v in slow))
    return "\n".join(lines)


# --------------------------------------------------------------------------
# Shrinking: drop leaves while the same failure holds


def shrink(ext, out_dir, case_id, timeout):
    cases = {c["id"]: c for c in read_jsonl(out_dir / "cases.jsonl")}
    verdicts = {v["id"]: v for v in read_jsonl(out_dir / "verdicts.jsonl")}
    tree, want = cases[case_id]["tree"], verdicts[case_id]["fails"][0][0]
    flat = flattened(tree)
    if not flat or want not in ("refused", "refusal_not_invariant"):
        print("shrinking handles refusals of single-mode chains only")
        return
    mode, leaves = flat
    work = out_dir / "shrink"
    keep = list(range(len(leaves)))
    changed = True
    while changed:
        changed = False
        for i in list(keep):
            if mode == "subtract" and i == keep[0]:
                continue
            trial = [j for j in keep if j != i]
            if len(trial) < 2:
                continue
            t = op(mode, *[leaves[j] for j in trial])
            res = run_cases(ext, [{"id": f"try{len(trial)}_{i}", "tree": t}], work / f"t{i}_{len(trial)}", timeout)
            r = next(iter(res.values()))
            if not r["ok"]:
                keep, changed = trial, True
                print(f"dropped leaf {i}: {len(keep)} left, still refuses ({refusal_kind(r['refusal'])})")
                break
    final = op(mode, *[leaves[j] for j in keep])
    path = out_dir / f"shrunk_{case_id.replace('/', '_')}.tree.json"
    path.write_text(json.dumps(final), encoding="utf-8")
    print("minimal tree:", path, "leaves", len(keep))


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("ext")
    r.add_argument("out")
    r.add_argument("--families", default=",".join(FAMILIES))
    r.add_argument("--deltas", default=",".join(str(d) for d in DELTAS))
    r.add_argument("--timeout", type=float, default=120)
    rep = sub.add_parser("report")
    rep.add_argument("out")
    s = sub.add_parser("shrink")
    s.add_argument("ext")
    s.add_argument("out")
    s.add_argument("case")
    s.add_argument("--timeout", type=float, default=120)
    args = ap.parse_args()
    out = Path(args.out)
    if args.cmd == "run":
        cases = build_cases(args.families.split(","), [float(d) for d in args.deltas.split(",")])
        (out).mkdir(parents=True, exist_ok=True)
        (out / "meta.json").write_text(json.dumps([{k: c[k] for k in c if k != "tree"} for c in cases]))
        results = run_cases(os.path.abspath(args.ext), cases, out, args.timeout)
        verdicts = judge(cases, results, {})
        with open(out / "verdicts.jsonl", "w", encoding="utf-8") as f:
            for v in verdicts:
                f.write(json.dumps(v) + "\n")
        text = summary(verdicts) + "\n" + signature_summary(verdicts, signatures(out, results))
        (out / "summary.txt").write_text(text, encoding="utf-8")
        print(text)
    elif args.cmd == "report":
        print(summary(read_jsonl(out / "verdicts.jsonl")))
    else:
        shrink(os.path.abspath(args.ext), out, args.case, args.timeout)


if __name__ == "__main__":
    main()
