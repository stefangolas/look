"""Run ttc_probe.py over upstream parts, one subprocess each.

usage: python ttc_drive.py <pyd_dir> <timeout_s> <out_jsonl> <part.py>...
"""
import json
import os
import subprocess
import sys

here = os.path.dirname(os.path.abspath(__file__))
pyd_dir, timeout, out = sys.argv[1], float(sys.argv[2]), sys.argv[3]
door_dir = r"C:\Users\stefa\look\loop\slots\10\wt\corpus\ttc"
env = dict(os.environ)
env["PYTHONPATH"] = pyd_dir
with open(out, "w") as fh:
    for part in sys.argv[4:]:
        try:
            p = subprocess.run([sys.executable, os.path.join(here, "ttc_probe.py"), door_dir, part],
                               capture_output=True, text=True, timeout=timeout, env=env)
            lines = [l for l in p.stdout.splitlines() if l.startswith("{")]
            row = json.loads(lines[-1]) if lines else {
                "part": part, "ok": False, "error": "no output: " + p.stderr[-300:]}
        except subprocess.TimeoutExpired:
            row = {"part": part, "ok": False, "error": f"timeout {timeout}s"}
        fh.write(json.dumps(row) + "\n")
        fh.flush()
        tag = "OK " if row.get("ok") else "ERR"
        print(tag, row.get("part"), row.get("seconds", ""), row.get("volume", ""),
              row.get("error", "")[:160], row.get("site", ""), flush=True)
