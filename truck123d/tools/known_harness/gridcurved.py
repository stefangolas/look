"""Grid cell A with curved cap edges: two lofts from a real F1 spline section
(power_unit m002 leaf 0, section 0), scaled/shifted, meeting at x = 10 + d.
Reference volume: the same pair built far apart (V(A) + V(B)); for d = 0
union must equal it and subtract must equal V(A).
usage: python gridcurved.py EXE [OUT_TSV]
"""
import copy, json, os, subprocess, sys
from pathlib import Path
S = Path(__file__).resolve().parent
VOLUME_FIELD = os.environ.get("KNOWN_VOLUME_FIELD", "exact_volume")
tree = json.load(open(S / "memall_prb" / "power_unit__m002.tree.json"))
def first(n):
    if isinstance(n, dict):
        s = n.get("solid")
        if isinstance(s, dict) and s.get("kind") == "loft":
            return s
        for v in n.values():
            r = first(v)
            if r: return r
    elif isinstance(n, list):
        for v in n:
            r = first(v)
            if r: return r
SEC = first(tree)["sections"][0][0]

def moved(x, scale, dy, dz):
    c = copy.deepcopy(SEC)
    f = lambda p: [x, p[1] * scale + dy, (p[2] - 285.0) * scale + dz]
    c["points"] = [f(p) for p in c["points"]]
    c["net"]["control_points"] = [f(p) for p in c["net"]["control_points"]]
    return [c]

def loft(x0, x1, scale, dy, dz):
    return {"part": {"solid": {"kind": "loft", "closed": False, "sections": [moved(x0, scale, dy, dz), moved(x1, scale, dy, dz)]},
                     "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}}

def run(exe, name, t):
    path = S / "grid" / f"{name}.tree.json"; path.write_text(json.dumps(t))
    subprocess.run([sys.executable, str(S / "mem.py"), exe, str(path)], capture_output=True, timeout=1200)
    r = json.loads((S / "work" / f"{name}.{Path(exe).stem}.json").read_text())
    res = r.get("result") or {}
    return r.get("outcome"), res.get(VOLUME_FIELD), res.get("faceted_volume")

exe = sys.argv[1]
rows = []
for bname, (scale, dy, dz) in [("same", (1.0, 0.0, 0.0)), ("shift", (0.8, 30.0, 10.0)), ("small", (0.5, 20.0, -15.0))]:
    ref = run(exe, f"cv_{bname}_ref", {"boolean": {"mode": "union", "a": loft(0, 10, 1.0, 0, 0), "b": loft(1000, 1010, scale, dy, dz)}})
    va = run(exe, f"cv_{bname}_A", {"boolean": {"mode": "subtract", "a": loft(0, 10, 1.0, 0, 0), "b": loft(1000, 1010, scale, dy, dz)}})
    for mode in ("union", "subtract"):
        o, v, fac = run(exe, f"cv_{bname}_{mode}", {"boolean": {"mode": mode, "a": loft(0, 10, 1.0, 0, 0), "b": loft(10, 20, scale, dy, dz)}})
        exp = ref[1] if mode == "union" else va[1]
        rel = abs(v - exp) / exp if (v is not None and exp) else None
        outcome_s = str(o or "unknown")
        print(f"{bname:6s} {mode:9s} {outcome_s:11s} exp={exp} got={v} rel={rel} faceted={fac}", flush=True)
