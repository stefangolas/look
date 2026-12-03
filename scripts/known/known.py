"""Known-answer set: every case has an answer that does not come from the
kernel under test, and each is binned the same way so a run is one table.

usage: python known.py EXE OUT_JSON [BASELINE_JSON]

Sources:
- the analytic grids (grid.py, gridcaps.py, gridcaps3.py, gridcurved.py),
  parsed from their `exp=... got=...` lines;
- relation cases (cases.json beside this file): a tree whose volume must
  equal another tree's ("equals"), or satisfy inclusion-exclusion
  (`"ie": true`: vol(A|B) + vol(A&B) == vol(A) + vol(B)).

Bins (predefined): exact (rel <= 1e-9), close (<= 1e-6), wrong (> 1e-6),
faceted (curved-face grids only, <= 1e-3: below what the vertex-polygon
volume can verify; see FACETED_GRIDS), refused, crashed (no record),
unparsed. With a baseline, every case whose
bin changed is listed; a case leaving `exact` or `close` is a regression.
"""
import json, os, re, subprocess, sys, tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SESSION = HERE.parent
WT = Path(r"C:\Users\stefa\look\loop\slots\10\wt")
GRIDS = ["grid.py", "gridcaps.py", "gridcaps3.py", "gridcurved.py"]


def norm(key):
    """The case key without its refusal stage text (a refused case prints
    `stage: R3, ...` where a constructed one prints nothing)."""
    return key.split(" stage")[0].strip()


def bin_of(rel, outcome):
    if rel is None:
        if outcome in ("refused", "timed_out"):
            return "refused"
        return "crashed" if outcome in (None, "crashed", "None") else "unparsed"
    if rel <= 1e-9:
        return "exact"
    return "close" if rel <= 1e-6 else "wrong"


def number(text):
    try:
        return float(text)
    except (TypeError, ValueError):
        return None


# Grids whose reference is itself a faceted kernel build of curved faces:
# measure() approximates a curved face by the polygon through its loop
# vertices, and a flush boolean adds split vertices on the curved sides
# (gridcurved shift: 146 vs 128 side vertices, +3.0 mm^2, +3.3e-4 volume)
# with no geometric change. Such a case cannot be verified to 1e-6: within
# FACETED_TOL it bins as `faceted` (not verified, not wrong).
FACETED_GRIDS = {"gridcurved.py"}
FACETED_TOL = 1e-3


def run_grid(exe, script):
    proc = subprocess.run([sys.executable, str(SESSION / script), exe],
                          capture_output=True, text=True, cwd=SESSION, timeout=7200)
    cases = {}
    for line in proc.stdout.splitlines():
        if "exp=" not in line or "got=" not in line:
            continue
        head = " ".join(line.split("exp=")[0].split())
        exp = number(re.search(r"exp=(\S+)", line).group(1))
        got = number(re.search(r"got=(\S+)", line).group(1))
        words = head.split()
        outcome = next((w for w in words if w in ("constructed", "refused", "timed_out", "crashed")), None)
        rel = abs(got - exp) / abs(exp) if (got is not None and exp) else None
        bin_ = bin_of(rel, outcome)
        if script in FACETED_GRIDS and bin_ == "wrong" and rel is not None and rel <= FACETED_TOL:
            bin_ = "faceted"
        cases[norm(f"{script}:{head.replace(' ' + outcome, '') if outcome else head}")] = {
            "bin": bin_, "exp": exp, "got": got, "rel": rel}
    return cases


def build(exe, tree, out_dir):
    private = Path(tempfile.mkdtemp(prefix="k-", dir=out_dir))
    (private / "tree.json").write_text(json.dumps(tree), encoding="utf-8")
    spec = private / "spec.json"
    spec.write_text(json.dumps({"row": "known", "tree": str(private / "tree.json")}), encoding="utf-8")
    out = private / "o.json"
    env = dict(os.environ, SWEEP_ROW_SPEC=str(spec), SWEEP_OUT=str(out), TEMP=str(private), TMP=str(private))
    try:
        subprocess.run([exe, "--ignored", "--exact", "sweep_one_row", "--nocapture"],
                       cwd=WT / "truck123d", env=env, capture_output=True, timeout=1800)
    except subprocess.TimeoutExpired:
        return "timed_out", None
    if not out.is_file():
        return "crashed", None
    record = json.loads(out.read_text(encoding="utf-8"))
    return record.get("outcome"), (record.get("result") or {}).get(__import__("os").environ.get("KNOWN_VOLUME_FIELD", "faceted_volume"))


def run_relations(exe, out_dir):
    cases = {}
    for case in json.loads((HERE / "cases.json").read_text(encoding="utf-8")):
        tree = json.loads((HERE / case["tree"]).read_text(encoding="utf-8"))
        outcome, got = build(exe, tree, out_dir)
        exp = case.get("expected")
        if "equals" in case:
            ref = tree
            for step in case["equals"]:
                ref = ref["boolean"][step]
            _, exp = build(exe, ref, out_dir)
        elif case.get("ie"):
            a, b = tree["boolean"]["a"], tree["boolean"]["b"]
            (_, va), (_, vb) = build(exe, a, out_dir), build(exe, b, out_dir)
            _, vi = build(exe, {"boolean": {"mode": "intersect", "a": a, "b": b}}, out_dir)
            if None not in (va, vb, vi):
                exp = va + vb - vi
        rel = abs(got - exp) / abs(exp) if (got is not None and exp) else None
        cases[f"relation:{case['name']}"] = {"bin": bin_of(rel, outcome), "exp": exp, "got": got, "rel": rel}
    return cases


def main():
    exe, out_json = str(Path(sys.argv[1]).resolve()), Path(sys.argv[2]).resolve()
    work = out_json.parent / (out_json.stem + "_work")
    work.mkdir(parents=True, exist_ok=True)
    cases = run_relations(exe, work)
    for script in GRIDS:
        cases.update(run_grid(exe, script))
    out_json.write_text(json.dumps(cases, indent=1, sort_keys=True), encoding="utf-8")
    counts = {}
    for case in cases.values():
        counts[case["bin"]] = counts.get(case["bin"], 0) + 1
    print(f"known: {len(cases)} cases {dict(sorted(counts.items()))}")
    for name, case in sorted(cases.items()):
        if case["bin"] in ("wrong", "crashed", "unparsed"):
            print(f"  {case['bin']:8s} {name} exp={case['exp']} got={case['got']} rel={case['rel']}")
    if len(sys.argv) > 3:
        base = {norm(k): v for k, v in json.loads(Path(sys.argv[3]).read_text(encoding="utf-8")).items()}
        cases = {norm(k): v for k, v in cases.items()}
        good = ("exact", "close")
        for name in sorted(set(base) | set(cases)):
            before = base.get(name, {}).get("bin", "absent")
            after = cases.get(name, {}).get("bin", "absent")
            if before != after:
                mark = "REGRESSION" if before in good and after not in good else (
                    "GAIN" if after in good and before not in good else "moved")
                print(f"  {mark:10s} {name}: {before} -> {after}")


if __name__ == "__main__":
    main()
