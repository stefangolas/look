#!/usr/bin/env python3
"""SWEEP-1: take every recorded row as far as it goes, and group the results.

One fresh process per row (truck123d/tests/sweep_row.rs) with a watchdog. A later
tier retries only rows that timed out in an earlier one, so slow rows can't hold up
the rest:

    python loop/scripts/sweep_rows.py --tag t0 --timeout 120 --jobs 2
    python loop/scripts/sweep_rows.py --tag t0 --timeout 1200 --jobs 2   # timed-out rows only

Results: loop/geomap/sweep/<tag>/rows/<row>.json, then summary.json and SUMMARY.md.
Build first with:
    cargo test --profile quick -p truck123d --test sweep_row --no-run
and pass the printed executable as --exe. Each row has its own TEMP, removed after it.
"""
import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import tempfile
import time
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ROWS = ROOT / "loop" / "geomap" / "rows.json"
F = "corpus/ttc/trees/f1/fixtures"
CUT = {"mode": "subtract", "a": f"{F}/mono_skin.json", "b": f"{F}/mono_cavity.json"}
# The order build_tub_bodies fuses them: blister, rim, headrest pair, pickup and rack
# fairings, and then the hoop group, which that code builds as a separate body. The
# ladder fuses it on as well, so the row's last rung is every body at once.
LADDER = [
    "blister", "rim_bead", "headrest_shoulder", "headrest_shoulder_mirror",
    "wb_upper_fwd", "wb_upper_fwd_mirror", "wb_upper_aft", "wb_upper_aft_mirror",
    "wb_lower_fwd", "wb_lower_fwd_mirror", "wb_lower_aft", "wb_lower_aft_mirror",
    "rack", "rack_mirror", "hoop", "hoop_stay", "hoop_stay_mirror",
]


def row_name(row: str) -> str:
    return row.replace("/", "__")


def ladder_rows() -> list[dict]:
    """f1/ladder/NN_body: the cut with the first NN bodies fused on, left-deep."""
    rows = [{"row": "f1/ladder/00_cut", "tree": CUT}]
    tree: dict = CUT
    for number, body in enumerate(LADDER, start=1):
        tree = {"mode": "union", "a": tree, "b": f"{F}/mono_downstream/{body}.json"}
        rows.append({"row": f"f1/ladder/{number:02d}_{body}", "tree": tree})
    return rows


def all_rows(include_ladder: bool) -> list[dict]:
    document = json.loads(ROWS.read_text(encoding="utf-8"))
    rows = [{"row": row["row"], "tree": row["tree"]} for row in document["rows"] if row.get("tree")]
    return rows + (ladder_rows() if include_ladder else [])


def run_row(row: dict, exe: str, out_dir: Path, timeout: float) -> dict:
    out = out_dir / f"{row_name(row['row'])}.json"
    private = Path(tempfile.mkdtemp(prefix="sweep-", dir=out_dir.parent))
    spec = private / "spec.json"
    spec.write_text(json.dumps(row), encoding="utf-8")
    env = dict(os.environ)
    env.update(
        SWEEP_ROW_SPEC=str(spec), SWEEP_OUT=str(out),
        TEMP=str(private), TMP=str(private), TMPDIR=str(private),
        RUST_BACKTRACE="0",
    )
    env.pop("LOOK_V6_CHECK", None)
    started = time.time()
    record = None
    try:
        proc = subprocess.run(
            [exe, "--ignored", "--exact", "sweep_one_row", "--nocapture"],
            cwd=ROOT / "truck123d", env=env, capture_output=True, text=True,
            encoding="utf-8", errors="replace", timeout=timeout,
        )
        if out.is_file():
            record = json.loads(out.read_text(encoding="utf-8"))
        else:
            lines = (proc.stderr or proc.stdout or "").strip().splitlines()
            panic = next((line for line in lines if "panicked" in line or "Error" in line), "")
            record = {"outcome": "crashed", "exit": proc.returncode, "detail": panic[:400]}
    except subprocess.TimeoutExpired as stopped:
        text = stopped.stderr or b""
        text = text.decode("utf-8", "replace") if isinstance(text, bytes) else text
        phases = [line for line in text.splitlines() if "G-" in line or "phase" in line]
        record = {"outcome": "timed_out", "timeout_s": timeout, "last_line": (phases or [""])[-1][:300]}
    finally:
        shutil.rmtree(private, ignore_errors=True)
    record.update(row=row["row"], process_wall_s=round(time.time() - started, 1))
    out.write_text(json.dumps(record, indent=1) + "\n", encoding="utf-8")
    print(f"{row['row']}: {record['outcome']} {record['process_wall_s']} s", flush=True)
    return record


def group_key(record: dict) -> str:
    """Refusals that differ only in face numbers belong together."""
    if record["outcome"] != "refused":
        return record["outcome"]
    refusal = record["refusal"]
    predicate = re.search(r'predicate: Some\("(.*?)"\)', refusal["detail"])
    cause = re.search(r'causes: \[(.*?)\]', refusal["detail"])
    text = " ".join(
        part for part in (
            refusal["kind"], predicate.group(1) if predicate else "",
            cause.group(1)[:70] if cause else "",
        ) if part
    )
    return f"refused {refusal['stage']}: " + re.sub(r"[-+]?\d[\d.e+-]*", "N", text)[:110]


def summarize(tag_dir: Path, machine_note: str) -> None:
    records = [
        json.loads(path.read_text(encoding="utf-8"))
        for path in sorted((tag_dir / "rows").glob("*.json"))
    ]
    groups = defaultdict(list)
    for record in records:
        groups[group_key(record)].append(record["row"])
    ordered = sorted(groups.items(), key=lambda item: -len(item[1]))
    constructed = sum(record["outcome"] == "constructed" for record in records)
    summary = {
        "rows": len(records), "constructed": constructed,
        "machine_note": machine_note, "groups": dict(ordered),
    }
    (tag_dir / "summary.json").write_text(json.dumps(summary, indent=1) + "\n", encoding="utf-8")
    volume_field = os.environ.get("KNOWN_VOLUME_FIELD", "exact_volume")
    lines = [
        f"# Sweep {tag_dir.name}", "",
        f"{constructed} of {len(records)} rows construct. Grade: FloatDecided at best. "
        "Quick build, so wall times are not performance numbers.", "",
        f"Machine: {machine_note}", "", "| rows | result |", "|---|---|",
    ]
    lines += [f"| {len(rows)} | {key} |" for key, rows in ordered]
    lines += ["", f"| row | outcome | wall s | faces | pieces | {volume_field} | faceted_volume |", "|---|---|---|---|---|---|---|"]
    for record in records:
        result = record.get("result") or {}
        wall = record.get("wall_seconds", record.get("process_wall_s"))
        wall_s = f"{wall:.1f}" if wall is not None else ""
        lines.append(
            f"| {record['row']} | {record['outcome']} | {wall_s} | "
            f"{result.get('faces', '')} | {result.get('components', '')} | "
            f"{result.get(volume_field, '')} | {result.get('faceted_volume', '')} |"
        )
    # A result whose piece count differs from the expectation is flagged:
    # the R6 gate accepts several closed pieces, so an extra one (a stray
    # bubble, an unmerged body) is only visible here. Rows not listed are
    # expected to be one piece.
    expected_pieces = {"f1/loft_cut_pair": 2}
    flagged = [
        f"| {record['row']} | {(record.get('result') or {}).get('components')} | "
        f"{expected_pieces.get(record['row'], 1)} |"
        for record in records
        if record["outcome"] == "constructed"
        and (record.get("result") or {}).get("components") is not None
        and (record.get("result") or {}).get("components") != expected_pieces.get(record["row"], 1)
    ]
    if flagged:
        lines += ["", "**Unexpected piece counts**", "", "| row | pieces | expected |", "|---|---|---|"] + flagged
    (tag_dir / "SUMMARY.md").write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--tag", required=True)
    parser.add_argument("--exe", required=True)
    parser.add_argument("--timeout", type=float, default=120.0)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--only", default="", help="comma-separated row names or substrings")
    parser.add_argument("--no-ladder", action="store_true")
    args = parser.parse_args()
    tag_dir = ROOT / "loop" / "geomap" / "sweep" / args.tag
    out_dir = tag_dir / "rows"
    out_dir.mkdir(parents=True, exist_ok=True)
    rows = all_rows(not args.no_ladder)
    if args.only:
        wanted = [word.strip() for word in args.only.split(",") if word.strip()]
        rows = [row for row in rows if any(word in row["row"] for word in wanted)]
    pending = []
    for row in rows:
        done = out_dir / f"{row_name(row['row'])}.json"
        if done.is_file():
            previous = json.loads(done.read_text(encoding="utf-8"))
            if previous.get("outcome") != "timed_out" or previous.get("timeout_s", 0) >= args.timeout:
                continue
        pending.append(row)
    print(f"{len(pending)} of {len(rows)} rows to run at {args.timeout} s", flush=True)
    busy = subprocess.run(
        ["python", str(ROOT / "loop" / "scripts" / "busy_check.py")],
        capture_output=True, text=True,
    ).stdout.strip()
    with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        list(pool.map(lambda row: run_row(row, args.exe, out_dir, args.timeout), pending))
    summarize(tag_dir, f"busy_check at start: {busy}; jobs {args.jobs}")
    print((tag_dir / "SUMMARY.md").read_text(encoding="utf-8")[:1500])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
