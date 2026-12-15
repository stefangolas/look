"""Adversarial feature cases: fillets, chamfers, shells, lofts, mirrors and
patterns, built through the door front end the way models are written.

Each recipe has a knob delta that drives the feature to a degenerate limit
(a fillet as wide as its face, a shell wall of zero thickness, a loft that
is a cylinder, mirrored copies that touch) and an exact volume where the
limit leaves one. Cases run under the same rigid transforms as adv.py and
are judged by the same checks.

usage:
  python features.py run EXTDIR OUTDIR [--recipes a,b] [--deltas ...]
  python features.py one EXTDIR RECIPE DELTA TRANSFORM   (debug one case)
"""
import argparse
import json
import math
import os
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent.parent
sys.path.insert(0, str(HERE))
import adv  # noqa: E402

DELTAS = adv.DELTAS
L, W, H = 20.0, 16.0, 10.0


def door_api(ext):
    sys.path[:0] = [ext, str(ROOT / "corpus" / "ttc")]
    import door
    door.ENGINE = "truck"
    door.install_truck_alias()
    from cadgen import build123d as bd
    return bd


def rounded_box(r, lx=L, ly=W, lz=H):
    a, b, c = lx - 2 * r, ly - 2 * r, lz - 2 * r
    return a * b * c + 2 * r * (a * b + b * c + c * a) + math.pi * r * r * (a + b + c) + 4 / 3 * math.pi * r ** 3


def rim_fillet_removed(r, radius):
    area = r * r * (1 - math.pi / 4)
    xbar = radius - r + (r / 6) / (1 - math.pi / 4)
    return 2 * math.pi * xbar * area


# recipe(bd, delta, variant) -> (part, exact volume or None)


def make_box(bd, length=L, width=W, height=H):
    """Box matching Solid.make_box corner placement [0..L] x [0..W] x [0..H]."""
    return bd.Box(length, width, height, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))


def fillet_vertical(bd, d, v):
    r = W / 2 - d if v == 0 else 2.0 + d
    box = make_box(bd)
    return bd.fillet(box.edges().filter_by(bd.Axis.Z), r), L * W * H - (4 - math.pi) * r * r * H


def fillet_all(bd, d, v):
    r = H / 2 - d if v == 0 else 1.0 + d
    box = make_box(bd)
    return bd.fillet(box.edges(), r), rounded_box(r)


def chamfer_vertical(bd, d, v):
    c = W / 2 - d if v == 0 else 2.0 + d
    box = make_box(bd)
    return bd.chamfer(box.edges().filter_by(bd.Axis.Z), c), L * W * H - 2 * c * c * H


def cyl_rim(bd, d, v):
    radius, height = 10.0, 20.0
    cyl = bd.Solid.make_cylinder(radius, height)
    top = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    full = math.pi * radius * radius * height
    if v == 0:
        r = radius - d
        return bd.fillet(top, r), full - rim_fillet_removed(r, radius)
    c = radius - d
    return bd.chamfer(top, c), full - 2 * math.pi * (radius - c / 3) * c * c / 2


def shell_box(bd, d, v):
    t = W / 2 - d if v == 0 else d
    if t <= 0:
        return None, None
    box = make_box(bd)
    part = bd.offset(box, -t, openings=box.faces().sort_by(bd.Axis.Z)[-1:])
    return part, L * W * H - (L - 2 * t) * (W - 2 * t) * (H - t)


def loft_frustum(bd, d, v):
    r1, r2, h = 10.0, 10.0 * (1 + d), 20.0
    faces = [bd.Plane.XY.offset(0.0) * bd.Circle(r1), bd.Plane.XY.offset(h) * bd.Circle(r2)]
    return bd.loft(faces, ruled=(v == 0)), math.pi * h * (r1 * r1 + r1 * r2 + r2 * r2) / 3


def filleted(bd):
    return bd.fillet(make_box(bd).edges().filter_by(bd.Axis.Z), 2.0)


ONE = L * W * H - (4 - math.pi) * 4.0 * H


def mirror_touch(bd, d, v):
    a = filleted(bd)
    b = bd.mirror(filleted(bd), about=bd.Plane.YZ.offset(L + d))
    return a.fuse(b), 2 * ONE


def pattern_touch(bd, d, v):
    a = filleted(bd)
    shift = (L + d, 0, 0) if v == 0 else (L + d, W + d, 0)
    b = filleted(bd).moved(bd.Location(shift))
    return a.fuse(b), 2 * ONE


def fillet_after_cut(bd, d, v):
    box = make_box(bd)
    hole = bd.Solid.make_cylinder(3.0, H + 2 * d).moved(bd.Location((L / 2, W / 2, -d)))
    cut = box.cut(hole)
    r = 2.0 if v == 0 else W / 2 - 3.0 - d
    part = bd.fillet(cut.edges().filter_by(bd.Axis.Z), r)
    removed_hole = math.pi * 9.0 * H
    return part, L * W * H - (4 - math.pi) * r * r * H - removed_hole


RECIPES = {
    "fillet_vertical": (fillet_vertical, [0, 1]),
    "fillet_all": (fillet_all, [0, 1]),
    "chamfer_vertical": (chamfer_vertical, [0, 1]),
    "cyl_rim": (cyl_rim, [0, 1]),
    "shell_box": (shell_box, [0, 1]),
    "loft_frustum": (loft_frustum, [0, 1]),
    "mirror_touch": (mirror_touch, [0]),
    "pattern_touch": (pattern_touch, [0, 1]),
    "fillet_after_cut": (fillet_after_cut, [0, 1]),
}

FAR = tuple(float(x) for x in adv.FAR)


def transformed(bd, part, name):
    if name in ("rot", "far_rot"):
        part = part.rotate(bd.Axis((0, 0, 0), (1, 2, 3)), math.degrees(0.7371))
    if name in ("far", "far_rot"):
        part = part.moved(bd.Location(FAR))
    return part


TRANSFORMS = ["id", "far", "rot", "far_rot"]


def _is_typed_refusal(exc):
    if getattr(exc, "typed", False):
        return True
    try:
        import truck123d
        if isinstance(exc, (truck123d.Refused, truck123d.Unresolved)):
            return True
    except ImportError:
        pass
    return False


def worker(ext, cases_path, out_path, skip):
    """Same protocol as worker.py, with recipes in place of trees."""
    bd = door_api(ext)
    done = {r["id"] for r in adv.read_jsonl(out_path)}
    with open(cases_path, encoding="utf-8") as cases, open(out_path, "a", encoding="utf-8") as out:
        for line in cases:
            case = json.loads(line)
            if case["id"] in done or case["id"] in skip:
                continue
            out.write(json.dumps({"id": case["id"], "started": True}) + "\n")
            out.flush()
            diag = os.environ.get("LOOK_DIAG")
            d0 = os.path.getsize(diag) if diag and os.path.exists(diag) else 0
            t0 = time.time()
            try:
                fn = RECIPES[case["recipe"]][0]
                part, _ = fn(bd, case["delta"], case["variant"])
                part = transformed(bd, part, case["transform"])
                record = {"id": case["id"], "ok": True, "volume": part.volume}
            except Exception as exc:
                msg = f"{type(exc).__name__}: {exc}"[:600]
                if _is_typed_refusal(exc):
                    record = {"id": case["id"], "ok": False, "refusal": msg}
                else:
                    record = {"id": case["id"], "ok": False, "error": msg, "refusal": msg}
            record["seconds"] = round(time.time() - t0, 3)
            if diag:
                record["diag"] = [d0, os.path.getsize(diag) if os.path.exists(diag) else d0]
            out.write(json.dumps(record) + "\n")
            out.flush()


def build_cases(recipes, deltas):
    import types
    bd_stub = None  # references need no kernel; compute them with a dry recipe call
    cases = []
    for name in recipes:
        fn, variants = RECIPES[name]
        for v in variants:
            for d in deltas:
                ref = reference(name, d, v)
                if ref is False:
                    continue
                for t in TRANSFORMS:
                    cases.append({"id": f"{name}/v{v}/d{d:g}/{t}", "family": name, "recipe": name,
                                  "variant": v, "delta": d, "transform": t, "ref": ref})
    return cases


def reference(name, d, v):
    """The exact volume of a recipe without building it (False: no case)."""
    class Fake:
        """Stands in for the door API: every call returns itself."""
        def __getattr__(self, _):
            return self

        def __call__(self, *a, **k):
            return self

        def __getitem__(self, _):
            return self

        def __mul__(self, _):
            return self

        __rmul__ = __mul__
    part, ref = RECIPES[name][0](Fake(), d, v)
    if part is None:
        return False
    return ref


def run(ext, cases, out_dir, timeout):
    out_dir.mkdir(parents=True, exist_ok=True)
    cases_path, res_path = out_dir / "cases.jsonl", out_dir / "results.jsonl"
    with open(cases_path, "w", encoding="utf-8") as f:
        for c in cases:
            f.write(json.dumps(c) + "\n")
    skip = []
    while True:
        env = dict(os.environ)
        if os.environ.get("ADV_SIGNATURES", "1") != "0":
            env["LOOK_DIAG"] = str(out_dir / "diag.jsonl")
        proc = subprocess.Popen([sys.executable, __file__, "_worker", ext, str(cases_path), str(res_path), *skip],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, cwd=str(ROOT), env=env)
        last, mark = time.time(), -1
        while proc.poll() is None:
            time.sleep(0.5)
            size = res_path.stat().st_size if res_path.exists() else 0
            if size != mark:
                mark, last = size, time.time()
            elif time.time() - last > timeout:
                proc.kill()
                break
        records = adv.read_jsonl(res_path)
        finished = {r["id"] for r in records if "ok" in r}
        new = [r["id"] for r in records if r.get("started") and r["id"] not in finished and r["id"] not in skip]
        if not new:
            break
        with open(res_path, "a", encoding="utf-8") as f:
            for h in new:
                f.write(json.dumps({"id": h, "ok": False, "refusal": "crash or timeout", "seconds": None}) + "\n")
        skip += new
    return {r["id"]: r for r in adv.read_jsonl(res_path) if "ok" in r}


_HARNESS_ERROR_PREFIXES = (
    "AttributeError:",
    "TypeError:",
    "NameError:",
    "KeyError:",
    "IndexError:",
    "ValueError:",
    "ImportError:",
    "SyntaxError:",
    "ZeroDivisionError:",
    "NotImplementedError:",
)


def _is_harness_error(record):
    if record.get("error"):
        return True
    refusal = record.get("refusal") or ""
    return refusal.startswith(_HARNESS_ERROR_PREFIXES)


def judge_features(cases, results):
    """Judge feature results while never masking raw Python exceptions as passes."""
    verdicts = adv.judge(cases, results, {})
    for v in verdicts:
        r = results.get(v["id"], {"ok": False, "error": "no result"})
        if not r.get("ok") and _is_harness_error(r):
            msg = (r.get("error") or r.get("refusal") or "unknown error")[:90]
            v["error"] = msg
            v["fails"] = [
                (c, d) for c, d in v["fails"] if c not in ("refused", "refusal_not_invariant")
            ]
            v["fails"].append(("error", msg))
    return verdicts


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "_worker":
        worker(sys.argv[2], sys.argv[3], sys.argv[4], set(sys.argv[5:]))
        return
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("ext")
    r.add_argument("out")
    r.add_argument("--recipes", default=",".join(RECIPES))
    r.add_argument("--deltas", default=",".join(str(d) for d in DELTAS))
    r.add_argument("--timeout", type=float, default=120)
    args = ap.parse_args()
    cases = build_cases(args.recipes.split(","), [float(d) for d in args.deltas.split(",")])
    out = Path(args.out)
    results = run(os.path.abspath(args.ext), cases, out, args.timeout)
    verdicts = judge_features(cases, results)
    with open(out / "verdicts.jsonl", "w", encoding="utf-8") as f:
        for v in verdicts:
            f.write(json.dumps(v) + "\n")
    text = adv.summary(verdicts) + "\n" + adv.signature_summary(verdicts, adv.signatures(out, results))
    error_count = sum(1 for v in verdicts if any(c == "error" for c, _ in v["fails"]))
    if error_count:
        text += f"\nERROR: {error_count} cases hit raw harness/recipe exceptions\n"
    (out / "summary.txt").write_text(text, encoding="utf-8")
    print(text)
    if error_count:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
