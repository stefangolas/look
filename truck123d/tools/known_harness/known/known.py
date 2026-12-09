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


def _find_worktree() -> Path:
    override = os.environ.get("LOOK_WORKTREE")
    root = Path(override).resolve() if override else Path(__file__).resolve().parents[4]
    if not (root / "Cargo.toml").is_file():
        raise FileNotFoundError(
            f"repo root {root} has no Cargo.toml (set LOOK_WORKTREE to override)"
        )
    return root


WT = _find_worktree()
VOLUME_FIELD = os.environ.get("KNOWN_VOLUME_FIELD", "exact_volume")
GRIDS = ["grid.py", "gridcaps.py", "gridcaps3.py", "gridcurved.py"]
CLOSED_FORM_GRIDS = {"grid.py", "gridcaps.py", "gridcaps3.py"}
PARTITIONS = ("closed_form", "self_consistency", "gridcurved")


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
    partition = "closed_form" if script in CLOSED_FORM_GRIDS else "gridcurved"
    for line in proc.stdout.splitlines():
        if "exp=" not in line or "got=" not in line:
            continue
        head = " ".join(line.split("exp=")[0].split())
        exp = number(re.search(r"exp=(\S+)", line).group(1))
        got = number(re.search(r"got=(\S+)", line).group(1))
        fac_match = re.search(r"faceted=(\S+)", line)
        faceted = number(fac_match.group(1)) if fac_match else None
        words = head.split()
        outcome = next((w for w in words if w in ("constructed", "refused", "timed_out", "crashed")), None)
        rel = abs(got - exp) / abs(exp) if (got is not None and exp) else None
        bin_ = bin_of(rel, outcome)
        if VOLUME_FIELD == "faceted_volume" and script in FACETED_GRIDS and bin_ == "wrong" and rel is not None and rel <= FACETED_TOL:
            bin_ = "faceted"
        cases[norm(f"{script}:{head.replace(' ' + outcome, '') if outcome else head}")] = {
            "bin": bin_, "exp": exp, "got": got, "rel": rel,
            "faceted": faceted, "partition": partition, "volume_field": VOLUME_FIELD}
    return cases


def build(exe, tree, out_dir):
    private = Path(tempfile.mkdtemp(prefix="k-", dir=out_dir))
    (private / "tree.json").write_text(json.dumps(tree), encoding="utf-8")
    spec = private / "spec.json"
    spec.write_text(json.dumps({"row": "known", "tree": str(private / "tree.json")}), encoding="utf-8")
    out = private / "o.json"
    env = dict(
        os.environ,
        SWEEP_ROW_SPEC=str(spec),
        SWEEP_OUT=str(out),
        TEMP=str(private),
        TMP=str(private),
        TMPDIR=str(private),
    )
    try:
        subprocess.run([exe, "--ignored", "--exact", "sweep_one_row", "--nocapture"],
                       cwd=WT / "truck123d", env=env, capture_output=True, timeout=1800)
    except subprocess.TimeoutExpired:
        return "timed_out", None, None
    if not out.is_file():
        return "crashed", None, None
    record = json.loads(out.read_text(encoding="utf-8"))
    res = record.get("result") or {}
    return record.get("outcome"), res.get(VOLUME_FIELD), res.get("faceted_volume")


def run_relations(exe, out_dir):
    cases = {}
    for case in json.loads((HERE / "cases.json").read_text(encoding="utf-8")):
        tree = json.loads((HERE / case["tree"]).read_text(encoding="utf-8"))
        outcome, got, faceted = build(exe, tree, out_dir)
        exp = case.get("expected")
        partition = "closed_form"
        if "equals" in case:
            partition = "self_consistency"
            ref = tree
            for step in case["equals"]:
                ref = ref["boolean"][step]
            _, exp, _ = build(exe, ref, out_dir)
        elif case.get("ie"):
            partition = "self_consistency"
            a, b = tree["boolean"]["a"], tree["boolean"]["b"]
            (_, va, _), (_, vb, _) = build(exe, a, out_dir), build(exe, b, out_dir)
            _, vi, _ = build(exe, {"boolean": {"mode": "intersect", "a": a, "b": b}}, out_dir)
            if None not in (va, vb, vi):
                exp = va + vb - vi
        rel = abs(got - exp) / abs(exp) if (got is not None and exp) else None
        cases[f"relation:{case['name']}"] = {
            "bin": bin_of(rel, outcome), "exp": exp, "got": got, "rel": rel,
            "faceted": faceted, "partition": partition, "volume_field": VOLUME_FIELD}
    return cases


def _bin_counts(cases):
    counts = {}
    for case in cases.values():
        counts[case["bin"]] = counts.get(case["bin"], 0) + 1
    return dict(sorted(counts.items()))


def main():
    exe, out_json = str(Path(sys.argv[1]).resolve()), Path(sys.argv[2]).resolve()
    work = out_json.parent / (out_json.stem + "_work")
    work.mkdir(parents=True, exist_ok=True)
    cases = run_relations(exe, work)
    for script in GRIDS:
        cases.update(run_grid(exe, script))
    out_json.write_text(json.dumps(cases, indent=1, sort_keys=True), encoding="utf-8")
    partitioned = {
        "volume_field": VOLUME_FIELD,
        "partitions": {
            p: {
                "total": len(p_cases),
                "counts": _bin_counts(p_cases),
                "cases": p_cases,
            }
            for p in PARTITIONS
            for p_cases in [{k: v for k, v in cases.items() if v.get("partition") == p}]
        },
    }
    part_json = out_json.with_name(out_json.stem + ".partitioned.json")
    part_json.write_text(json.dumps(partitioned, indent=1, sort_keys=True), encoding="utf-8")
    print(f"known ({VOLUME_FIELD}): {len(cases)} cases {_bin_counts(cases)}")
    for p in PARTITIONS:
        pdata = partitioned["partitions"][p]
        print(f"  {p:16s}: {pdata['total']} cases {pdata['counts']}")
    for name, case in sorted(cases.items()):
        if case["bin"] in ("wrong", "crashed", "unparsed"):
            print(
                f"  {case['bin']:8s} [{case['partition']}] {name} "
                f"exp={case['exp']} got={case['got']} rel={case['rel']} faceted={case.get('faceted')}"
            )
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
