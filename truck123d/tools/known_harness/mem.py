"""Run one member (or a row tree) with trace env vars; the log keeps stdout+stderr.

usage: python mem.py EXE NAME [VAR=VALUE ...]
NAME: part__mNNN (tree from memall_prb), or a path to a tree json.
Prints the outcome, stage, predicate and the log path.
"""
import json, os, subprocess, sys, tempfile
from pathlib import Path
import cmp3
S = Path(__file__).resolve().parent


def _find_worktree() -> Path:
    override = os.environ.get("LOOK_WORKTREE")
    root = Path(override).resolve() if override else Path(__file__).resolve().parents[3]
    if not (root / "Cargo.toml").is_file():
        raise FileNotFoundError(
            f"repo root {root} has no Cargo.toml (set LOOK_WORKTREE to override)"
        )
    return root


WT = _find_worktree()
VOLUME_FIELD = os.environ.get("KNOWN_VOLUME_FIELD", "exact_volume")
exe, name, pairs = sys.argv[1], sys.argv[2], sys.argv[3:]
tree = Path(name) if name.endswith(".json") else S / "memall_prb" / f"{name}.tree.json"
tag = Path(name).stem.replace(".tree", "")
work = S / "work"; work.mkdir(exist_ok=True)
private = Path(tempfile.mkdtemp(prefix="mem-", dir=work))
out = private / "out.json"; spec = private / "spec.json"
spec.write_text(json.dumps({"row": tag, "tree": str(tree.resolve())}))
env = dict(
    os.environ,
    SWEEP_ROW_SPEC=str(spec),
    SWEEP_OUT=str(out),
    TEMP=str(private),
    TMP=str(private),
    TMPDIR=str(private),
)
env.update(p.split("=", 1) for p in pairs)
diag_log = None
if env.get("LOOK_DIAG") == "1":  # shorthand: the decision log beside the run's log
    diag_log = S / "work" / f"{tag}.{Path(exe).stem}.diag.jsonl"
    diag_log.unlink(missing_ok=True)
    env["LOOK_DIAG"] = str(diag_log)
limit = float(os.environ["MEM_TIMEOUT"]) if os.environ.get("MEM_TIMEOUT") else None  # seconds; unset = no limit
log = work / f"{tag}.{Path(exe).stem}.log"
exe_path = Path(exe)
if not exe_path.is_absolute():
    exe_path = (S / exe_path) if (S / exe_path).exists() else exe_path.resolve()
cmd = [str(exe_path.resolve()), "--ignored", "--exact", "sweep_one_row", "--nocapture"]
if os.environ.get("MEM_STREAM"):  # opt-in: output straight to the log, so a killed run keeps its partial log
    with open(log, "w", encoding="utf-8") as sink:
        try:
            subprocess.run(cmd, cwd=WT / "truck123d", env=env, stdout=sink, stderr=subprocess.STDOUT, timeout=limit)
        except subprocess.TimeoutExpired:
            sink.write(f" MEM_TIMEOUT {limit} s")
            if not out.exists():
                out.write_text(json.dumps({"outcome": "timed_out", "wall_seconds": limit}))
else:
    try:
        p = subprocess.run(cmd, cwd=WT / "truck123d", env=env, capture_output=True, text=True, encoding="utf-8",
                           errors="replace", timeout=limit)
    except subprocess.TimeoutExpired as e:  # the child is killed by subprocess.run
        def text(b): return b.decode("utf-8", "replace") if isinstance(b, bytes) else (b or "")
        p = subprocess.CompletedProcess(e.cmd, -1, text(e.stdout), text(e.stderr) + f" MEM_TIMEOUT {limit} s")
        if not out.exists():
            out.write_text(json.dumps({"outcome": "timed_out", "wall_seconds": limit}))
    log.write_text(p.stdout + p.stderr, encoding="utf-8")
r = json.loads(out.read_text()) if out.exists() else {"outcome": "crashed"}
(work / f"{tag}.{Path(exe).stem}.json").write_text(json.dumps(r, indent=1), encoding="utf-8")
res = r.get("result") or {}
print(
    r.get("outcome"),
    *cmp3.key(r),
    res.get(VOLUME_FIELD),
    f"faceted={res.get('faceted_volume')}",
    log,
)
if diag_log:
    print("decision log:", diag_log, "(python diag.py summary|refusal|id|bins LOG)")
