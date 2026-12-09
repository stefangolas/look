"""Cell A with THREE coplanar caps: A (x 0..10) and two overlapping prisms B, C
(x 10+d..20+d) whose caps share the plane x = 10 with A's.
usage: python gridcaps3.py EXE"""
import json, os, subprocess, sys
from pathlib import Path
from grid import clip, area
from gridcaps import prism
S = Path(__file__).resolve().parent
VOLUME_FIELD = os.environ.get("KNOWN_VOLUME_FIELD", "exact_volume")
ccw = lambda p: p if sum(p[i][0]*p[(i+1)%len(p)][1]-p[(i+1)%len(p)][0]*p[i][1] for i in range(len(p))) > 0 else p[::-1]
exe = sys.argv[1]
for name, b, c in [("pair", (2.0, 1.0, 4.0, 8, 0.0), (-1.5, -1.0, 3.5, 6, 0.2)),
                   ("fan", (1.0, 2.0, 3.0, 5, 0.1), (1.5, -1.5, 3.0, 7, 0.4))]:
    for mode in ("union", "subtract"):
        a, pa = prism(0.0, 10.0, 0.0, 0.0, 5.0, 8, 0.0)
        bb, pb = prism(10.0, 20.0, *b)
        cc, pc = prism(10.0, 20.0, *c)
        bc = area(clip(ccw(pb), ccw(pc))) * 10.0
        exp = area(pa)*10 + area(pb)*10 + area(pc)*10 - bc if mode == "union" else area(pa)*10
        t = {"boolean": {"mode": mode, "a": a, "b": {"boolean": {"mode": "union", "a": bb, "b": cc}}}}
        tag = f"cap3_{name}_{mode}"
        (S / "grid" / f"{tag}.tree.json").write_text(json.dumps(t))
        subprocess.run([sys.executable, str(S / "mem.py"), exe, str(S / "grid" / f"{tag}.tree.json")], capture_output=True, timeout=900)
        r = json.loads((S / "work" / f"{tag}.{Path(exe).stem}.json").read_text())
        res = r.get("result") or {}
        got = res.get(VOLUME_FIELD)
        faceted = res.get("faceted_volume")
        st = str(r.get("refusal") or "")
        rel = abs(got - exp) / exp if (got is not None and exp) else None
        outcome_s = str(r.get("outcome") or "unknown")
        print(f"{name:5s} {mode:9s} {outcome_s:11s} {st[st.find('stage'):][:10]:10s} exp={exp:.10g} got={got} rel={rel} faceted={faceted}")
