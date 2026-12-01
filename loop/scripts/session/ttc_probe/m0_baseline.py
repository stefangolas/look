"""M0 baseline: per-row counters from the last G-WIT line, plus wall time.

usage: python m0_baseline.py <pyd_dir> <out_json> <part.py>...
Each row runs alone in its own process (idle machine assumed).
"""
import json
import os
import re
import subprocess
import sys
import time

here = os.path.dirname(os.path.abspath(__file__))
pyd_dir, out = sys.argv[1], sys.argv[2]
door_dir = r"C:\Users\stefa\look\loop\slots\10\wt\corpus\ttc"
env = dict(os.environ, PYTHONPATH=pyd_dir)
KEYS = (
    "m0.general_ssi_marches",
    "m0.span_node_pairs_visited",
    "m0.span_pairs_active",
    "m2.span_fp_extracted",
    "m2.span_iv_extracted",
)
rows = []
for part in sys.argv[3:]:
    t0 = time.time()
    try:
        p = subprocess.run([sys.executable, os.path.join(here, "ttc_probe.py"), door_dir, part],
                           capture_output=True, text=True, timeout=600, env=env)
        stdout, stderr = p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        stdout, stderr = "", ""
    wall = round(time.time() - t0, 2)
    lines = [l for l in stdout.splitlines() if l.startswith("{")]
    row = json.loads(lines[-1]) if lines else {"part": part, "ok": False, "error": "timeout/none"}
    gwit = [l for l in stderr.splitlines() if l.startswith("G-WIT")]
    counts = {}
    if gwit:
        for k in KEYS:
            m = re.search(re.escape(k) + r"=(\d+)", gwit[-1])
            counts[k] = int(m.group(1)) if m else 0
    row.update(wall=wall, realizations=len(gwit), counters=counts)
    rows.append(row)
    name = row["part"].replace(chr(92), "/").split("/models/")[-1]
    print("OK " if row.get("ok") else "ERR", name, wall, counts, flush=True)
json.dump(rows, open(out, "w"), indent=1)
