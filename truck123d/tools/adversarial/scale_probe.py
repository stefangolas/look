"""Scale-invariance probe across 1e-3, 1.0, and 1e3 + rigid transforms.

Tests boxes, cylinders, cones, spheres, tori, shells, fillets, and chamfers
at scale factors 1e-3, 1.0, and 1e3 with closed-form volume (and area, where
analytic) references across:
  id          untransformed around local origin
  rot         irrational Rodrigues rotation around origin
  far_scaled  rotation + translation by scale * FAR (pure scaled rigid body)
  far_world   rotation + fixed FAR translation ~ 4300 (tiny parts far from origin)

usage:
  python scale_probe.py selftest
  python scale_probe.py cases [--families ...] [--scales ...]
  python scale_probe.py run   EXTDIR OUTDIR [--families ...] [--scales ...] [--timeout S]
  python scale_probe.py judge OUTDIR [--families ...] [--scales ...]
"""
from __future__ import annotations

import argparse
import json
import math
import os
import subprocess
import sys
import time
from collections import Counter, defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent.parent
sys.path.insert(0, str(HERE))
import adv  # noqa: E402

SCALES = [1e-3, 1.0, 1e3]
TRANSFORMS = ["id", "rot", "far_scaled", "far_world"]
FAR = tuple(float(x) for x in adv.FAR)
EXTENT_AT_UNIT = 25.0


def door_api(ext):
    sys.path[:0] = [ext, str(ROOT / "corpus" / "ttc")]
    import door
    door.ENGINE = "truck"
    door.install_truck_alias()
    from cadgen import build123d as bd
    return bd


def _make_box_min(bd, lx, ly, lz):
    return bd.Box(lx, ly, lz, align=(bd.Align.MIN, bd.Align.MIN, bd.Align.MIN))


def _make_box_centered(bd, lx, ly, lz, center=(0.0, 0.0, 0.0)):
    b = bd.Box(lx, ly, lz)
    if center != (0.0, 0.0, 0.0):
        b = b.moved(bd.Location(center))
    return b


def _rim_fillet_removed(r, radius):
    area = r * r * (1.0 - math.pi / 4.0)
    xbar = radius - r + (r / 6.0) / (1.0 - math.pi / 4.0)
    return 2.0 * math.pi * xbar * area


def rec_box_cut(bd, s):
    outer = _make_box_centered(bd, 20.0 * s, 16.0 * s, 10.0 * s)
    inner = _make_box_centered(bd, 8.0 * s, 6.0 * s, 12.0 * s, (2.0 * s, 1.0 * s, 0.0))
    part = outer.cut(inner)
    vol = (20.0 * 16.0 * 10.0 - 8.0 * 6.0 * 10.0) * (s ** 3)
    area = (2.0 * (20.0 * 16.0 - 8.0 * 6.0) + 2.0 * (20.0 + 16.0) * 10.0 + 2.0 * (8.0 + 6.0) * 10.0) * (s ** 2)
    return part, vol, area, 4.0 * s


def rec_box_thin(bd, s):
    outer = _make_box_centered(bd, 20.0 * s, 16.0 * s, 10.0 * s, (0.0, 0.0, 5.0 * s))
    pocket = _make_box_centered(bd, 12.0 * s, 10.0 * s, 10.0 * s, (0.0, 0.0, 5.001 * s))
    part = outer.cut(pocket)
    t_floor = 1e-3 * s
    vol = (20.0 * 16.0 * 10.0 - 12.0 * 10.0 * (10.0 - 1e-3)) * (s ** 3)
    area = (2.0 * 20.0 * 16.0 + 2.0 * (20.0 + 16.0) * 10.0 + 2.0 * (12.0 + 10.0) * (10.0 - 1e-3)) * (s ** 2)
    return part, vol, area, t_floor


def rec_cyl_cut(bd, s):
    outer = _make_box_centered(bd, 20.0 * s, 16.0 * s, 10.0 * s)
    bore = bd.Solid.make_cylinder(4.0 * s, 12.0 * s).moved(bd.Location((2.0 * s, -1.0 * s, -6.0 * s)))
    part = outer.cut(bore)
    vol = (20.0 * 16.0 * 10.0 - math.pi * 16.0 * 10.0) * (s ** 3)
    area = (2.0 * (20.0 * 16.0 - math.pi * 16.0) + 2.0 * (20.0 + 16.0) * 10.0 + 2.0 * math.pi * 4.0 * 10.0) * (s ** 2)
    return part, vol, area, 4.0 * s


def rec_cyl_steinmetz(bd, s):
    r = 4.0 * s
    h = 20.0 * s
    c1 = bd.Cylinder(r, h)
    c2 = bd.Cylinder(r, h).rotate(bd.Axis((0.0, 0.0, 0.0), (0.0, 1.0, 0.0)), 90.0)
    part = c1 & c2
    vol = (16.0 / 3.0) * (r ** 3)
    area = 16.0 * (r ** 2)
    return part, vol, area, r


def rec_cone_cut(bd, s):
    r1, r2, h = 6.0 * s, 3.0 * s, 10.0 * s
    rb = 2.0 * s
    cone = bd.Cone(r1, r2, h)
    bore = bd.Cylinder(rb, 12.0 * s)
    part = cone.cut(bore)
    vol = (math.pi * h / 3.0) * (r1 * r1 + r1 * r2 + r2 * r2) - math.pi * rb * rb * h
    slant = math.hypot(h, r1 - r2)
    area = (
        math.pi * (r1 + r2) * slant
        + math.pi * (r1 * r1 - rb * rb)
        + math.pi * (r2 * r2 - rb * rb)
        + 2.0 * math.pi * rb * h
    )
    return part, vol, area, 1.0 * s


def rec_sphere_cut(bd, s):
    R, r = 6.0 * s, 3.0 * s
    sph = bd.Sphere(R)
    bore = bd.Cylinder(r, 16.0 * s)
    part = sph.cut(bore)
    half_h = math.sqrt(R * R - r * r)
    h_ring = 2.0 * half_h
    vol = (4.0 / 3.0) * math.pi * (half_h ** 3)
    area = 2.0 * math.pi * (R + r) * h_ring
    return part, vol, area, 3.0 * s


def rec_torus_cut(bd, s):
    R, r = 8.0 * s, 3.0 * s
    tor = bd.Torus(R, r)
    slab = _make_box_centered(bd, 30.0 * s, 30.0 * s, 6.0 * s, (0.0, 0.0, 3.0 * s))
    part = tor & slab
    vol = math.pi * math.pi * R * r * r
    area = 2.0 * math.pi * math.pi * R * r + math.pi * ((R + r) ** 2 - (R - r) ** 2)
    return part, vol, area, r


def rec_shell_box(bd, s):
    t = 1.0 * s
    box = _make_box_min(bd, 20.0 * s, 16.0 * s, 10.0 * s)
    part = bd.offset(box, -t, openings=box.faces().sort_by(bd.Axis.Z)[-1:])
    vol = (20.0 * 16.0 * 10.0 - 18.0 * 14.0 * 9.0) * (s ** 3)
    return part, vol, None, t


def rec_shell_thin(bd, s):
    t = 1e-3 * s
    box = _make_box_min(bd, 20.0 * s, 16.0 * s, 10.0 * s)
    part = bd.offset(box, -t, openings=box.faces().sort_by(bd.Axis.Z)[-1:])
    vol = (20.0 * 16.0 * 10.0 - (20.0 - 2e-3) * (16.0 - 2e-3) * (10.0 - 1e-3)) * (s ** 3)
    return part, vol, None, t


def rec_fillet_box(bd, s):
    r = 2.0 * s
    box = _make_box_min(bd, 20.0 * s, 16.0 * s, 10.0 * s)
    part = bd.fillet(box.edges().filter_by(bd.Axis.Z), r)
    vol = (20.0 * 16.0 - (4.0 - math.pi) * 4.0) * 10.0 * (s ** 3)
    return part, vol, None, r


def rec_fillet_rim(bd, s):
    r, radius, height = 2.0 * s, 10.0 * s, 20.0 * s
    cyl = bd.Solid.make_cylinder(radius, height)
    top = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    part = bd.fillet(top, r)
    vol = math.pi * radius * radius * height - _rim_fillet_removed(r, radius)
    return part, vol, None, r


def rec_chamfer_box(bd, s):
    c = 2.0 * s
    box = _make_box_min(bd, 20.0 * s, 16.0 * s, 10.0 * s)
    part = bd.chamfer(box.edges().filter_by(bd.Axis.Z), c)
    vol = (20.0 * 16.0 - 2.0 * 4.0) * 10.0 * (s ** 3)
    return part, vol, None, c


def rec_chamfer_rim(bd, s):
    c, radius, height = 2.0 * s, 10.0 * s, 20.0 * s
    cyl = bd.Solid.make_cylinder(radius, height)
    top = cyl.edges().sort_by(bd.Axis.Z)[-1:]
    part = bd.chamfer(top, c)
    vol = math.pi * radius * radius * height - 2.0 * math.pi * (radius - c / 3.0) * c * c / 2.0
    return part, vol, None, c


RECIPES = {
    "box_cut": rec_box_cut,
    "box_thin": rec_box_thin,
    "cyl_cut": rec_cyl_cut,
    "cyl_steinmetz": rec_cyl_steinmetz,
    "cone_cut": rec_cone_cut,
    "sphere_cut": rec_sphere_cut,
    "torus_cut": rec_torus_cut,
    "shell_box": rec_shell_box,
    "shell_thin": rec_shell_thin,
    "fillet_box": rec_fillet_box,
    "fillet_rim": rec_fillet_rim,
    "chamfer_box": rec_chamfer_box,
    "chamfer_rim": rec_chamfer_rim,
}


def transformed(bd, part, name, s):
    if name in ("rot", "far_scaled", "far_world"):
        part = part.rotate(bd.Axis((0.0, 0.0, 0.0), (1.0, 2.0, 3.0)), math.degrees(0.7371))
    if name == "far_scaled":
        shift = tuple(v * s for v in FAR)
        part = part.moved(bd.Location(shift))
    elif name == "far_world":
        part = part.moved(bd.Location(FAR))
    return part


def band_at(tname, s):
    extent = EXTENT_AT_UNIT * s
    if tname == "far_scaled":
        far_mag = max(abs(v) for v in FAR) * s
    elif tname == "far_world":
        far_mag = max(abs(v) for v in FAR)
    else:
        far_mag = 0.0
    coord = max(far_mag + extent, extent)
    return max(1e-9 * coord, 128.0 * sys.float_info.epsilon * coord)


def build_cases(families, scales):
    class Fake:
        def __getattr__(self, _):
            return self

        def __call__(self, *a, **k):
            return self

        def __getitem__(self, _):
            return self

        def __and__(self, _):
            return self

    cases = []
    for name in families:
        fn = RECIPES[name]
        for s in scales:
            _, ref, ref_area, feature = fn(Fake(), s)
            for tname in TRANSFORMS:
                stratum = "sub_band" if feature < band_at(tname, s) else "resolved"
                cases.append({
                    "id": f"{name}/s{s:g}/{tname}",
                    "family": name,
                    "scale": s,
                    "transform": tname,
                    "stratum": stratum,
                    "ref": ref,
                    "ref_area": ref_area,
                    "feature": feature,
                })
    return cases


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
                fn = RECIPES[case["family"]]
                part, _, _, _ = fn(bd, case["scale"])
                part = transformed(bd, part, case["transform"], case["scale"])
                facts = part._facts()
                record = {
                    "id": case["id"],
                    "ok": True,
                    "volume": facts.get("volume"),
                    "area": facts.get("area"),
                    "faces": facts.get("faces"),
                    "edges": facts.get("edges"),
                    "shells": facts.get("shells"),
                    "open_edges": facts.get("open_edges"),
                    "nonmanifold_edges": facts.get("nonmanifold_edges"),
                    "exact_available": facts.get("exact_available"),
                    "valid": facts.get("valid"),
                }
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
        proc = subprocess.Popen(
            [sys.executable, __file__, "_worker", ext, str(cases_path), str(res_path), *skip],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            cwd=str(ROOT),
            env=env,
        )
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


def judge(cases, results):
    by_family_scale = defaultdict(dict)
    by_family = defaultdict(dict)
    for c in cases:
        by_family_scale[(c["family"], c["scale"])][c["transform"]] = c
        by_family[c["family"]][(c["scale"], c["transform"])] = c

    verdicts = []
    for c in cases:
        r = results.get(c["id"], {"ok": False, "refusal": "no result"})
        v = {
            "id": c["id"],
            "family": c["family"],
            "scale": c["scale"],
            "transform": c["transform"],
            "stratum": c["stratum"],
            "ok": r.get("ok"),
            "seconds": r.get("seconds"),
        }
        fails = []
        if not r.get("ok"):
            if r.get("error"):
                fails.append(("error", r["error"][:90]))
            else:
                kind = adv.refusal_kind(r.get("refusal", ""))
                v["refusal"] = kind
                base_c = by_family_scale[(c["family"], c["scale"])].get("id")
                base_r = results.get(base_c["id"]) if base_c else None
                if c["transform"] != "id" and base_r and base_r.get("ok"):
                    fails.append(("refusal_not_invariant", kind))
                else:
                    fails.append(("refused", kind))
        else:
            vol = r["volume"]
            v["volume"] = vol
            ref = c["ref"]
            rel = abs(vol - ref) / abs(ref)
            v["ref_rel"] = rel
            if rel > 1e-6:
                fails.append(("wrong_volume", f"rel {rel:.1e}"))
            if c["ref_area"] is not None and r.get("area") is not None:
                arel = abs(r["area"] - c["ref_area"]) / abs(c["ref_area"])
                v["area_rel"] = arel
                if arel > 1e-6:
                    fails.append(("wrong_area", f"rel {arel:.1e}"))
            if r.get("open_edges", 0) != 0 or r.get("nonmanifold_edges", 0) != 0:
                fails.append(("nonmanifold", f"open={r.get('open_edges')} nm={r.get('nonmanifold_edges')}"))
            if r.get("exact_available") is False or r.get("valid") is False:
                fails.append(("invalid_facts", f"exact={r.get('exact_available')} valid={r.get('valid')}"))
            base_c = by_family_scale[(c["family"], c["scale"])].get("id")
            base_r = results.get(base_c["id"]) if base_c else None
            if c["transform"] != "id" and base_r and base_r.get("ok"):
                irel = abs(vol - base_r["volume"]) / max(abs(base_r["volume"]), 1e-30)
                v["invariance_rel"] = irel
                if irel > 1e-7:
                    fails.append(("not_invariant", f"rel {irel:.1e}"))
                if (r.get("faces"), r.get("edges")) != (base_r.get("faces"), base_r.get("edges")):
                    fails.append(("topology_not_invariant", f"{base_r.get('faces')}/{base_r.get('edges')} -> {r.get('faces')}/{r.get('edges')}"))
            unit_c = by_family[c["family"]].get((1.0, c["transform"]))
            unit_r = results.get(unit_c["id"]) if unit_c else None
            if c["scale"] != 1.0 and unit_r and unit_r.get("ok"):
                scaled_unit = unit_r["volume"] * (c["scale"] ** 3)
                srel = abs(vol - scaled_unit) / abs(scaled_unit)
                v["scale_rel"] = srel
                if srel > 1e-6:
                    fails.append(("scale_not_invariant", f"rel {srel:.1e}"))
        v["fails"] = fails
        verdicts.append(v)
    return verdicts


def summary(verdicts):
    lines = []
    bad_all = [v for v in verdicts if v["fails"]]
    lines.append(f"{len(verdicts)} cases, {len(verdicts) - len(bad_all)} pass, {len(bad_all)} fail")
    for stratum in ("resolved", "sub_band"):
        part = [v for v in verdicts if v["stratum"] == stratum]
        bad = [v for v in part if v["fails"]]
        lines.append(f"stratum {stratum}: {len(part)} cases, {len(bad)} fail")
        by, ex = Counter(), {}
        for v in bad:
            for check, detail in v["fails"]:
                key = (v["family"], f"s{v['scale']:g}", check, detail[:40])
                by[key] += 1
                ex.setdefault(key, v["id"])
        for key, n in by.most_common(40):
            lines.append(f"  {n:3d}  {key[0]:14s} {key[1]:6s} {key[2]:22s} {key[3]:40s} e.g. {ex[key]}")
    by_s = Counter((v["scale"], bool(v["fails"])) for v in verdicts)
    lines.append("by scale (cases / fail): " + ", ".join(
        f"s{s:g} {by_s[(s, False)] + by_s[(s, True)]}/{by_s[(s, True)]}" for s in sorted({v["scale"] for v in verdicts})
    ))
    return "\n".join(lines)


def selftest():
    cases = build_cases(list(RECIPES), SCALES)
    by_fam = defaultdict(dict)
    for c in cases:
        by_fam[c["family"]][(c["scale"], c["transform"])] = c
    for fam, m in by_fam.items():
        for t in TRANSFORMS:
            r1 = m[(1.0, t)]["ref"]
            for s in SCALES:
                rs = m[(s, t)]["ref"]
                rel = abs(rs / (s ** 3) - r1) / abs(r1)
                assert rel < 1e-12, f"{fam} s={s} {t}: ref scale drift {rel}"
                a1 = m[(1.0, t)]["ref_area"]
                if a1 is not None:
                    as_ = m[(s, t)]["ref_area"]
                    arel = abs(as_ / (s ** 2) - a1) / abs(a1)
                    assert arel < 1e-12, f"{fam} s={s} {t}: ref_area scale drift {arel}"
    print(f"selftest ok: {len(cases)} cases across {len(RECIPES)} families x {len(SCALES)} scales x {len(TRANSFORMS)} transforms")


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "_worker":
        worker(sys.argv[2], sys.argv[3], sys.argv[4], set(sys.argv[5:]))
        return
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("selftest")
    for name in ("cases", "run", "judge"):
        p = sub.add_parser(name)
        if name == "run":
            p.add_argument("ext")
        if name in ("run", "judge"):
            p.add_argument("out")
        p.add_argument("--families", default=",".join(RECIPES))
        p.add_argument("--scales", default=",".join(f"{s:g}" for s in SCALES))
        if name == "run":
            p.add_argument("--timeout", type=float, default=60)
    args = ap.parse_args()
    if args.cmd == "selftest":
        selftest()
        return
    families = [x for x in args.families.split(",") if x]
    scales = [float(x) for x in args.scales.split(",") if x]
    cases = build_cases(families, scales)
    if args.cmd == "cases":
        print(json.dumps({"total": len(cases), "strata": dict(Counter(c["stratum"] for c in cases))}))
        return
    out = Path(args.out)
    if args.cmd == "judge":
        results = {r["id"]: r for r in adv.read_jsonl(out / "results.jsonl") if "ok" in r}
    else:
        results = run(os.path.abspath(args.ext), cases, out, args.timeout)
    verdicts = judge(cases, results)
    out.mkdir(parents=True, exist_ok=True)
    with open(out / "verdicts.jsonl", "w", encoding="utf-8") as f:
        for v in verdicts:
            f.write(json.dumps(v) + "\n")
    text = summary(verdicts)
    (out / "summary.txt").write_text(text + "\n", encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
