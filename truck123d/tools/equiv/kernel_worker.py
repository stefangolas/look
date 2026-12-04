"""Realize one tree in a fresh process; write its facts and a GLB mesh.

usage: python kernel_worker.py EXTDIR TREE.json OUT_DIR [DEFLECTION]

Writes OUT_DIR/result.json: {"ok": true, "volume", "faces", "valid",
"seconds", "glb"} or {"ok": false, "refusal": "...", "seconds"}.
"""
import json
import sys
import time
from pathlib import Path

ext, tree_path, out = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
deflection = float(sys.argv[4]) if len(sys.argv) > 4 else 0.02
sys.path.insert(0, ext)
import truck123d as t  # noqa: E402

out.mkdir(parents=True, exist_ok=True)
text = tree_path.read_text(encoding="utf-8")
t0 = time.time()
try:
    facts = json.loads(t.bd_realize_facts(text))
    glb = out / "result.glb"
    t.bd_realize_glb(text, str(glb), deflection)
    record = {"ok": True, "volume": facts.get("volume"), "faces": facts.get("faces"),
              "valid": facts.get("valid"), "glb": str(glb)}
except Exception as exc:  # a typed refusal crosses as an exception
    record = {"ok": False, "refusal": f"{type(exc).__name__}: {exc}"[:2000]}
record["seconds"] = round(time.time() - t0, 3)
(out / "result.json").write_text(json.dumps(record), encoding="utf-8")
