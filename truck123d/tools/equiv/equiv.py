"""Equivalence harness: does the kernel realize each tree, and every
equivalent rewrite of it, to the solid the tree denotes?

usage:
  python equiv.py --ext EXTDIR [--variants N] [--steps K] [--seed S]
                  [--samples N] [--timeout SEC] [--out REPORT.json] TREE.json ...

For each input tree T:
  1. realize T; compare its mesh with the oracle's membership of T;
  2. generate N rewrites T' (each K identities deep); realize each and
     compare it with the oracle's membership of T (the same solid).

The comparison samples points uniformly in a box containing T and counts
points where the kernel mesh and the oracle disagree. A disagreeing point
within BAND of the kernel mesh is attributed to tessellation and listed
separately; any other disagreement is a wrong solid. Zero far
disagreements bounds the symmetric-difference volume by about
3 * box_volume / samples (95%).

Verdicts per run:
  agree     constructed, no far disagreement
  WRONG     constructed, far disagreement (a bug, always)
  refused   refused, and the original refused too (not counted against)
  REGRESSED refused while the original constructed (an equivalence failure)
  crashed   no result record (timeout or process death)
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import csg  # noqa: E402
import mesh  # noqa: E402
import rewrite  # noqa: E402


class Kernel:
    def __init__(self, ext, work, timeout, deflection):
        self.ext, self.work, self.timeout, self.deflection = ext, Path(work), timeout, deflection
        self.cache = {}

    def realize(self, tree):
        text = json.dumps(tree, sort_keys=True)
        key = hashlib.sha1(text.encode()).hexdigest()[:16]
        if key in self.cache:
            return self.cache[key]
        out = self.work / key
        out.mkdir(parents=True, exist_ok=True)
        done = out / "result.json"
        if done.is_file():
            record = json.loads(done.read_text())
            record["dir"] = str(out)
            self.cache[key] = record
            return record
        (out / "tree.json").write_text(text, encoding="utf-8")
        try:
            subprocess.run([sys.executable, str(HERE / "kernel_worker.py"), self.ext,
                            str(out / "tree.json"), str(out), str(self.deflection)],
                           capture_output=True, timeout=self.timeout)
        except subprocess.TimeoutExpired:
            pass
        res = out / "result.json"
        record = json.loads(res.read_text()) if res.is_file() else {"ok": None, "crashed": True}
        record["dir"] = str(out)
        self.cache[key] = record
        return record

    def mesh_of(self, tree):
        record = self.realize(tree)
        if not record.get("ok"):
            raise RuntimeError(f"opaque subtree did not realize: {record.get('refusal') or 'crashed'}")
        return mesh.MeshSet(mesh.load_glb(record["glb"]))


class Context:
    """What the rewrites and the oracle need from the kernel: bounds and
    membership of subtrees the oracle cannot test in closed form."""

    def __init__(self, kernel):
        self.kernel = kernel
        self._meshes = {}

    def _mesh(self, node):
        key = json.dumps(node, sort_keys=True)
        if key not in self._meshes:
            self._meshes[key] = self.kernel.mesh_of(node)
        return self._meshes[key]

    def opaque_inside(self, node):
        m = self._mesh(node)
        return m.contains

    def opaque_bounds(self, node):
        return self._mesh(node).bbox()

    def bounds(self, node):
        lo, hi = csg.node_bounds(node, self.opaque_bounds)
        return list(map(float, lo)), list(map(float, hi))


def compare(record, oracle, points, box_volume, band):
    """Disagreement between a realized result and the oracle at `points`.

    Two checks. The mesh check counts sampled points where the result's
    mesh and the oracle disagree farther than `band` from the mesh; the
    mesh is faceted (curved faces are polygons), so `band` must exceed its
    sag. The volume check compares the kernel's exact volume with the
    oracle's sampled volume, within four standard errors; it is skipped
    when the oracle took any subtree from a kernel mesh (that volume is
    faceted)."""
    if not record.get("ok"):
        return None
    result = mesh.MeshSet(mesh.load_glb(record["glb"]))
    k = result.contains(points)
    o = oracle.inside(points)
    diff = np.nonzero(k != o)[0]
    near = 0
    far_idx = diff
    if len(diff):
        dist = result.distance(points[diff], band)
        near = int(np.count_nonzero(dist < band))
        far_idx = diff[dist >= band]
    n = len(points)
    inside = int(np.count_nonzero(o))
    frac = inside / n
    sigma = box_volume * (frac * (1.0 - frac) / n) ** 0.5
    oracle_volume = box_volume * frac
    volume = record.get("volume")
    volume_z = None
    if volume is not None and not oracle.opaque and sigma > 0:
        volume_z = abs(volume - oracle_volume) / sigma
    return {
        "volume_z": volume_z,
        "disagree": int(len(diff)),
        "near": near,
        "far": int(len(far_idx)),
        "far_kernel_has": int(np.count_nonzero(k[far_idx])),
        "far_oracle_has": int(np.count_nonzero(o[far_idx])),
        "dV_far": box_volume * len(far_idx) / n,
        "dV_bound95": box_volume * max(len(far_idx), 3) / n,
        "oracle_volume": oracle_volume,
        "oracle_volume_sigma": sigma,
        "far_examples": points[far_idx[:5]].round(4).tolist(),
    }


def verdict(record, cmp, original_ok):
    if record.get("ok") is None:
        return "crashed"
    if not record["ok"]:
        return "REGRESSED" if original_ok else "refused"
    bad_volume = cmp["volume_z"] is not None and cmp["volume_z"] > 4.0
    return "agree" if cmp["far"] == 0 and not bad_volume else "WRONG"


def run_tree(path, args, kernel):
    tree = json.loads(Path(path).read_text(encoding="utf-8"))
    ctx = Context(kernel)
    report = {"tree": str(path), "runs": []}
    try:
        oracle = csg.Oracle(tree, ctx.opaque_inside)
        lo, hi = ctx.bounds(tree)
    except Exception as exc:
        report["error"] = f"oracle: {exc}"
        return report
    lo, hi = np.array(lo), np.array(hi)
    pad = 0.02 * (hi - lo) + 1e-3
    lo, hi = lo - pad, hi + pad
    rng = np.random.default_rng(args.seed)
    points = lo + (hi - lo) * rng.random((args.samples, 3))
    box_volume = float(np.prod(hi - lo))
    # A curved face is emitted as a polygon of about 32 sides per turn: sag
    # up to r * (1 - cos(pi / 32)) ~ 0.005 r, and r is at most the extent.
    band = args.band if args.band else 0.005 * float(np.max(hi - lo))
    report.update({"leaves": oracle.leaves, "opaque": oracle.opaque, "approx": sorted(set(oracle.approx)),
                   "band": band, "samples": args.samples})

    base = kernel.realize(tree)
    base_cmp = compare(base, oracle, points, box_volume, band)
    original_ok = bool(base.get("ok"))
    report["runs"].append({"rewrite": "(original)", "verdict": verdict(base, base_cmp, False) if base.get("ok") is not None else "crashed",
                           "seconds": base.get("seconds"), "volume": base.get("volume"),
                           "refusal": base.get("refusal"), "cmp": base_cmp})
    print(f"{Path(path).name}: leaves={oracle.leaves} opaque={len(oracle.opaque)} "
          f"original {report['runs'][0]['verdict']} vol={base.get('volume')} "
          f"far={base_cmp['far'] if base_cmp else '-'} "
          f"z={base_cmp['volume_z'] if base_cmp else '-'}", flush=True)

    for desc, variant in rewrite.variants(tree, ctx, args.variants, args.seed, steps=args.steps):
        rec = kernel.realize(variant)
        cmp = compare(rec, oracle, points, box_volume, band)
        v = verdict(rec, cmp, original_ok)
        report["runs"].append({"rewrite": desc, "verdict": v, "seconds": rec.get("seconds"),
                               "volume": rec.get("volume"), "refusal": rec.get("refusal"),
                               "cmp": cmp, "dir": rec.get("dir")})
        print(f"  {v:9s} {desc}  vol={rec.get('volume')} far={cmp['far'] if cmp else '-'} "
              f"z={round(cmp['volume_z'], 2) if cmp and cmp['volume_z'] is not None else '-'}"
              + (f"  [{(rec.get('refusal') or '')[:120]}]" if rec.get("ok") is False else ""), flush=True)
    return report


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("trees", nargs="+")
    ap.add_argument("--ext", required=True)
    ap.add_argument("--variants", type=int, default=12)
    ap.add_argument("--steps", type=int, default=1)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--samples", type=int, default=200_000)
    ap.add_argument("--timeout", type=float, default=900)
    ap.add_argument("--deflection", type=float, default=0.02)
    ap.add_argument("--band", type=float, default=0.0)
    ap.add_argument("--work", default=None)
    ap.add_argument("--out", default=None)
    args = ap.parse_args()
    work = args.work or tempfile.mkdtemp(prefix="equiv-")
    kernel = Kernel(os.path.abspath(args.ext), work, args.timeout, args.deflection)
    t0 = time.time()
    reports = [run_tree(p, args, kernel) for p in args.trees]
    counts = {}
    for r in reports:
        for run in r["runs"]:
            counts[run["verdict"]] = counts.get(run["verdict"], 0) + 1
    print(f"equiv: {len(reports)} trees {dict(sorted(counts.items()))} in {time.time() - t0:.0f}s, work {work}")
    if args.out:
        Path(args.out).write_text(json.dumps(reports, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()
