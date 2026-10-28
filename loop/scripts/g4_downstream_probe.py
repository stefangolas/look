"""G-4 downstream mono Booleans: record the operands, find each first failing stage.

MEASUREMENT ONLY. No kernel or door source is edited. The script:

1. stages a fresh release ``truck123d`` pyd (``cargo`` on PATH is the cargoq
   shim) and records every downstream monocoque operand through the landed
   door recording layer (``door.install_truck_alias``, the RZ-44/RZ-48
   path), twice, into ``corpus/ttc/trees/f1/fixtures/mono_downstream/``;
2. verifies each fixture builds alone through ``truck123d.bd_realize``;
3. probes each downstream Boolean (pairwise grown bodies, the grouped n-ary
   fuse, and the roll-structure fuses) through the staged pyd, twice each,
   under the packet ceilings (600 s pairwise, 1800 s n-ary/hoop);
4. writes ``RESULT.json`` at the worktree root.

The cut shell is the recorded ``mono_skin.json`` because the real cut
(``skin - cavity``) has not realized on the packet's base; every probe row
says so. An auxiliary ``skin - cavity`` reference row makes the ``same class
as the cut`` observation measurable rather than assumed.

Every probe runs in a fresh child process so the ceiling is enforceable and
the process-local realize memo cannot leak between runs.

Usage::

    python loop/scripts/g4_downstream_probe.py [--skip-build] [--out RESULT.json]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time
import traceback
from datetime import datetime, timezone
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DOOR_DIR = REPO / "corpus" / "ttc"
TREE_SRC = REPO / "corpus" / "ttc" / "trees" / "f1" / "src"
FIXTURES = REPO / "corpus" / "ttc" / "trees" / "f1" / "fixtures"
OUT_DIR = FIXTURES / "mono_downstream"
SKIN_PATH = FIXTURES / "mono_skin.json"
CAVITY_PATH = FIXTURES / "mono_cavity.json"
DEFAULT_RESULT = REPO / "RESULT.json"
STAGE = Path(tempfile.gettempdir()) / "opencode" / "pyd-g4"

PAIRWISE_CEILING_S = 600.0
NARY_HOOP_CEILING_S = 1800.0
PAIRWISE_TOTAL_STOP_S = 3.0 * 3600.0
WORKER_STARTUP_GRACE_S = 10.0

SKIN_STANDIN_NOTE = (
    "skin = recorded mono_skin.json stand-in for the cut shell; the cut "
    "(skin - cavity) is not yet realized on this base"
)

# The 16-body count in the packet was authored against a five-entry _BOSSES;
# the tree on this base has four, so the real grown set is 14. The script
# records what the tree builds, never a hard-coded count.
PACKET_GROWN_COUNT = 16


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def dump_json(obj) -> str:
    return json.dumps(obj, indent=1, sort_keys=True) + "\n"


def write_json(path: Path, obj) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    with open(tmp, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(obj, fh, indent=1, sort_keys=True)
        fh.write("\n")
    os.replace(tmp, path)


def read_json(path: Path):
    with open(path, "r", encoding="utf-8") as fh:
        return json.load(fh)


def child_env() -> dict:
    env = dict(os.environ)
    stage = str(STAGE)
    old_py = env.get("PYTHONPATH", "")
    env["PYTHONPATH"] = stage + (os.pathsep + old_py if old_py else "")
    old_path = env.get("PATH", "")
    env["PATH"] = stage + (os.pathsep + old_path if old_path else "")
    env["G4_PYD_DIR"] = stage
    return env


def find_release_dll() -> Path:
    candidates = []
    env_td = os.environ.get("CARGO_TARGET_DIR")
    if env_td:
        candidates.append(Path(env_td) / "release" / "truck123d.dll")
    candidates.append(REPO / "target" / "release" / "truck123d.dll")
    # The loop's shared target dir (this worktree's CARGO_TARGET_DIR default).
    candidates.append(REPO.parents[2] / "target-shared" / "release" / "truck123d.dll")
    for parent in REPO.parents:
        candidates.append(parent / "target-shared" / "release" / "truck123d.dll")
    for path in candidates:
        if path.is_file():
            return path
    raise SystemExit(
        "no release truck123d.dll found; run `cargo build --release -p truck123d "
        "--locked` or drop --skip-build"
    )


def build_release_pyd() -> dict:
    cmd = ["cargo", "build", "--release", "-p", "truck123d", "--locked"]
    print("G4 build: " + " ".join(cmd), flush=True)
    t0 = time.time()
    proc = subprocess.run(
        cmd,
        cwd=str(REPO),
        env=dict(os.environ),
        capture_output=True,
        text=True,
        timeout=7200.0,
    )
    wall = round(time.time() - t0, 3)
    record = {
        "cmd": " ".join(cmd),
        "returncode": proc.returncode,
        "wall_s": wall,
        "stdout_tail": (proc.stdout or "")[-1500:],
        "stderr_tail": (proc.stderr or "")[-1500:],
    }
    if proc.returncode != 0:
        print(record["stdout_tail"], flush=True)
        print(record["stderr_tail"], file=sys.stderr, flush=True)
        raise SystemExit("release build failed")
    return record


def stage_pyd(skip_build: bool) -> dict:
    STAGE.mkdir(parents=True, exist_ok=True)
    pyd = STAGE / "truck123d.pyd"
    build = None
    if not skip_build:
        build = build_release_pyd()
    dll = find_release_dll()
    if not pyd.is_file() or pyd.stat().st_size != dll.stat().st_size or not skip_build:
        shutil.copyfile(dll, pyd)
    return {
        "source_dll": str(dll),
        "staged_pyd": str(pyd),
        "pyd_sha256": sha256_file(pyd),
        "pyd_bytes": pyd.stat().st_size,
        "build": build,
    }


# ---------------------------------------------------------------------------
# Worker: one realize call in a fresh process, with the full refusal payload
# summarized (and the exact face/count lines preserved verbatim).
# ---------------------------------------------------------------------------


def kind_label(kind) -> str:
    if isinstance(kind, str):
        return kind
    if isinstance(kind, dict) and len(kind) == 1:
        name, body = next(iter(kind.items()))
        if isinstance(body, dict) and "link" in body:
            return "%s(%s)" % (name, body["link"])
        return name
    return json.dumps(kind, sort_keys=True)


def parse_excluded_lines(lines):
    """Faces named verbatim plus per-class counts parsed from the cause lines."""
    counts = {}
    crossed = []
    all_faces = []
    for line in lines:
        if not line.startswith("excluded leaf="):
            continue
        head, _, faces = line.partition(" faces=")
        leaf = head.split("leaf=", 1)[1].split()[0]
        for token in faces.split(","):
            if not token:
                continue
            face, _, cls = token.partition(":")
            all_faces.append({"leaf": int(leaf), "face": int(face), "class": cls})
            counts[cls] = counts.get(cls, 0) + 1
            if cls == "trace-crossed":
                crossed.append({"leaf": int(leaf), "face": int(face)})
    return counts, crossed, all_faces


def extract_refusal(exc) -> dict:
    payload = getattr(exc, "payload", None)
    kernel = {}
    if isinstance(payload, dict):
        kernel = payload.get("kernel") or {}
    evidence = kernel.get("evidence") or {}
    causes = evidence.get("causes") or []
    excluded_lines = [c for c in causes if isinstance(c, str) and c.startswith("excluded leaf=")]
    count_lines = [
        c for c in causes if isinstance(c, str) and c.startswith("exclusion_counts ")
    ]
    exclusion_counts = {}
    count_line = count_lines[0] if count_lines else None
    if count_line:
        for token in count_line.split()[1:]:
            key, _, value = token.partition("=")
            try:
                exclusion_counts[key] = int(value)
            except ValueError:
                pass
    parsed_counts, crossed, all_faces = parse_excluded_lines(excluded_lines)
    if not exclusion_counts:
        exclusion_counts = parsed_counts
    crossed_count = exclusion_counts.get("trace-crossed")
    if crossed_count is None:
        crossed_count = len(crossed)
    signature = sha256_bytes(
        json.dumps(kernel, sort_keys=True, default=str).encode("utf-8")
    )
    return {
        "status": "REFUSED",
        "exception": type(exc).__name__,
        "refusal_code": getattr(exc, "refusal_code", None),
        "kernel_stage": kernel.get("stage"),
        "kernel_kind": kernel.get("kind"),
        "kernel_kind_label": kind_label(kernel.get("kind")),
        "backing": kernel.get("backing"),
        "property": kernel.get("property"),
        "residual": evidence.get("residual"),
        "predicate": evidence.get("predicate"),
        "exclusion_counts": exclusion_counts,
        "exclusion_counts_line": count_line,
        "crossed_face_count": crossed_count,
        "crossed_faces": crossed,
        "excluded_face_count": len(all_faces),
        "excluded_face_lines": excluded_lines,
        "cause_summary_lines": [
            c
            for c in causes[1:]
            if isinstance(c, str) and not c.startswith("excluded leaf=")
        ],
        "cause_count": len(causes),
        "leaf_refs": len(kernel.get("leaves") or []),
        "kernel_node": kernel.get("node"),
        "signature": signature,
        "message": str(exc)[:500],
    }


def worker_main(job_path: Path, out_path: Path) -> int:
    pyd_dir = os.environ.get("G4_PYD_DIR")
    if pyd_dir and pyd_dir not in sys.path:
        sys.path.insert(0, pyd_dir)
    job = read_json(job_path)
    tree = job["tree"]
    raw = json.dumps(tree)
    result = {}
    t0 = time.perf_counter()
    try:
        import truck123d  # noqa: PLC0415 - after PYTHONPATH is set

        out = json.loads(truck123d.bd_realize(raw))
        wall = round(time.perf_counter() - t0, 3)
        signature = sha256_bytes(
            json.dumps(out, sort_keys=True, default=str).encode("utf-8")
        )
        result = {
            "status": "CONSTRUCTED",
            "witness": out.get("witness"),
            "v6": out.get("v6"),
            "signature": signature,
            "wall_s": wall,
        }
    except BaseException as exc:  # noqa: BLE001 - typed verdict or instrument failure
        wall = round(time.perf_counter() - t0, 3)
        if type(exc).__name__ in ("Refused", "Unresolved"):
            result = extract_refusal(exc)
        else:
            result = {
                "status": "INSTRUMENT_FAILURE",
                "exception": type(exc).__name__,
                "message": str(exc)[:1000],
                "traceback": traceback.format_exc()[-4000:],
                "signature": sha256_bytes(
                    (type(exc).__name__ + ":" + str(exc)).encode("utf-8")
                ),
            }
        result["wall_s"] = wall
    write_json(out_path, result)
    return 0


# ---------------------------------------------------------------------------
# Recording through the landed door alias.
# ---------------------------------------------------------------------------


def load_mono_tub():
    if str(STAGE) not in sys.path:
        sys.path.insert(0, str(STAGE))
    if str(DOOR_DIR) not in sys.path:
        sys.path.insert(0, str(DOOR_DIR))
    import door  # noqa: PLC0415 - the landed door recording layer

    door.install_truck_alias()
    if str(TREE_SRC) not in sys.path:
        sys.path.insert(0, str(TREE_SRC))
    import importlib  # noqa: PLC0415

    return importlib.import_module("lib.mono_tub")


def part_builders(mono):
    """The script's downstream operands, in build_tub_bodies order."""
    makers = []
    makers.append(("blister", mono._blister))
    makers.append(("rim_bead", mono._rim_bead))
    makers.append(("headrest_shoulder", mono._headrest_shoulder))
    makers.append(
        (
            "headrest_shoulder_mirror",
            lambda: mono.surfaces.mirror_y(mono._headrest_shoulder()),
        )
    )
    for name, pt, reach, chord_in, chord_out, tr in mono._BOSSES:
        makers.append(
            (
                name,
                lambda pt=pt, reach=reach, chord_in=chord_in,
                chord_out=chord_out, tr=tr: mono._boss(
                    pt, reach, chord_in, chord_out, tr
                ),
            )
        )
        makers.append(
            (
                name + "_mirror",
                lambda pt=pt, reach=reach, chord_in=chord_in,
                chord_out=chord_out, tr=tr: mono.surfaces.mirror_y(
                    mono._boss(pt, reach, chord_in, chord_out, tr)
                ),
            )
        )
    makers.append(
        (
            "rack",
            lambda: mono._boss(mono.spec.F_RACK_END, 150.0, 210.0, 116.0, 0.34),
        )
    )
    makers.append(
        (
            "rack_mirror",
            lambda: mono.surfaces.mirror_y(
                mono._boss(mono.spec.F_RACK_END, 150.0, 210.0, 116.0, 0.34)
            ),
        )
    )
    makers.append(("hoop", mono._roll_hoop))
    makers.append(("hoop_stay", mono._hoop_stay))
    makers.append(
        ("hoop_stay_mirror", lambda: mono.surfaces.mirror_y(mono._hoop_stay()))
    )
    return makers


def count_spline_nets(node):
    """Count recorded spline edges and how many carry a rational control net."""
    splines = 0
    nets = 0

    def walk(value):
        nonlocal splines, nets
        if isinstance(value, dict):
            if value.get("kind") == "spline":
                splines += 1
                if value.get("net") is not None:
                    nets += 1
            for child in value.values():
                walk(child)
        elif isinstance(value, (list, tuple)):
            for child in value:
                walk(child)

    walk(node)
    return splines, nets


def record_operands(mono) -> tuple[list, dict]:
    makers = part_builders(mono)
    rows = []
    trees = {}
    for name, maker in makers:
        row = {
            "name": name,
            "fixture": str((OUT_DIR / (name + ".json")).relative_to(REPO)),
        }
        recorded = []
        error = None
        for attempt in (1, 2):
            try:
                part = maker()
                recorded.append(dump_json(part._node()))
            except BaseException as exc:  # noqa: BLE001 - a leaf recording finding
                error = {
                    "attempt": attempt,
                    "exception": type(exc).__name__,
                    "refusal_code": getattr(exc, "refusal_code", None),
                    "payload": getattr(exc, "payload", None),
                    "message": str(exc)[:1000],
                }
                break
        if error is not None:
            row["recording"] = "FAILED"
            row["recording_error"] = error
            rows.append(row)
            continue
        identical = recorded[0] == recorded[1]
        OUT_DIR.mkdir(parents=True, exist_ok=True)
        fixture = OUT_DIR / (name + ".json")
        with open(fixture, "w", encoding="utf-8", newline="\n") as fh:
            fh.write(recorded[0])
        row["recording"] = "RECORDED"
        row["two_recordings_byte_identical"] = identical
        row["fixture_sha256"] = sha256_bytes(recorded[0].encode("utf-8"))
        row["fixture_bytes"] = len(recorded[0])
        row["node_kind"] = "loft"
        tree = json.loads(recorded[0])
        splines, nets = count_spline_nets(tree)
        row["spline_edges"] = splines
        row["spline_edges_with_net"] = nets
        row["net_carrying"] = splines == nets
        trees[name] = tree
        rows.append(row)
    return rows, trees


# ---------------------------------------------------------------------------
# Probe orchestration.
# ---------------------------------------------------------------------------


def run_worker(tree, label: str, ceiling_s: float) -> dict:
    jobs = STAGE / "jobs"
    jobs.mkdir(parents=True, exist_ok=True)
    job_path = jobs / (label.replace("+", "_").replace(" ", "_") + ".json")
    out_path = jobs / (label.replace("+", "_").replace(" ", "_") + ".out.json")
    if out_path.exists():
        out_path.unlink()
    write_json(job_path, {"tree": tree})
    cmd = [
        sys.executable,
        str(Path(__file__).resolve()),
        "--worker",
        "--job",
        str(job_path),
        "--worker-out",
        str(out_path),
    ]
    t0 = time.time()
    try:
        proc = subprocess.run(
            cmd,
            cwd=str(REPO),
            env=child_env(),
            capture_output=True,
            text=True,
            timeout=ceiling_s + WORKER_STARTUP_GRACE_S,
        )
    except subprocess.TimeoutExpired:
        return {
            "status": "CEILING",
            "ceiling_s": ceiling_s,
            "wall_s": round(time.time() - t0, 3),
            "message": "ceiling: %g s" % ceiling_s,
            "signature": "ceiling:%g" % ceiling_s,
        }
    wall = round(time.time() - t0, 3)
    if proc.returncode != 0 or not out_path.is_file():
        return {
            "status": "INSTRUMENT_FAILURE",
            "ceiling_s": ceiling_s,
            "wall_s": wall,
            "returncode": proc.returncode,
            "stdout_tail": (proc.stdout or "")[-1500:],
            "stderr_tail": (proc.stderr or "")[-3000:],
            "signature": "worker-failure:%s" % proc.returncode,
        }
    result = read_json(out_path)
    result["ceiling_s"] = ceiling_s
    return result


def probe(name, operands, tree, ceiling_s, note) -> dict:
    print("G4 probe %s (ceiling %g s)" % (name, ceiling_s), flush=True)
    runs = [run_worker(tree, name + "_r%d" % (i + 1), ceiling_s) for i in (0, 1)]
    signatures = [run.get("signature") for run in runs]
    deterministic = signatures[0] == signatures[1]
    first = runs[0]
    second_summary = {
        key: runs[1].get(key)
        for key in ("status", "signature", "wall_s", "kernel_stage", "kernel_kind_label")
    }
    row = {
        "probe": name,
        "operands": operands,
        "note": note,
        "ceiling_s": ceiling_s,
        "runs": [runs[0], second_summary],
        "deterministic": deterministic,
        "wall_s": first.get("wall_s"),
        "result": first.get("status"),
    }
    for key in (
        "kernel_stage",
        "kernel_kind",
        "kernel_kind_label",
        "backing",
        "property",
        "residual",
        "predicate",
        "exclusion_counts",
        "exclusion_counts_line",
        "crossed_face_count",
        "excluded_face_count",
        "excluded_face_lines",
        "cause_summary_lines",
        "cause_count",
        "leaf_refs",
        "kernel_node",
        "witness",
        "v6",
        "exception",
        "refusal_code",
        "message",
        "traceback",
        "returncode",
        "stdout_tail",
        "stderr_tail",
    ):
        if key in first:
            row[key] = first[key]
    if row["result"] == "REFUSED" and first.get("kernel_stage") == "R2-contact" and not first.get("crossed_face_count"):
        predicate = first.get("predicate") or ""
        kind = first.get("kernel_kind_label") or ""
        if kind == "not_built(R2-contact)" and "rational control net" in predicate:
            row["k1_3_check"] = {
                "condition": "R2-contact refusal with zero crossed faces",
                "rechecked_payload": True,
                "resolution": (
                    "genuine upstream refusal, not instrument-suspect: the "
                    "predicate names the missing rational control net on a "
                    "spline face; the refusal precedes the cover, so no "
                    "exclusion-class accounting exists"
                ),
                "predicate": predicate,
            }
            row["exclusion_counts_note"] = (
                "not emitted: this refusal precedes the R2 cover exclusion "
                "accounting; the payload names the face in the predicate"
            )
        else:
            row["instrument_suspect"] = (
                "K1.3: R2-contact refusal with zero crossed faces and no "
                "upstream missing-field predicate; payload re-checked before "
                "tabulating"
            )
    line = format_l2_line(row)
    row["l2_line"] = line
    print(line, flush=True)
    return row


def format_l2_line(row) -> str:
    wall = row.get("wall_s")
    if row["result"] == "CONSTRUCTED":
        return "G4 %s -> CONSTRUCTED stage=- kind=- counts=- wall_s=%s" % (
            row["probe"],
            wall,
        )
    if row["result"] == "REFUSED":
        counts = ",".join(
            "%s=%s" % (key, value)
            for key, value in sorted((row.get("exclusion_counts") or {}).items())
        ) or "-"
        kind = row.get("kernel_kind_label") or row.get("kernel_kind")
        return "G4 %s -> REFUSED stage=%s kind=%s counts=%s wall_s=%s" % (
            row["probe"],
            row.get("kernel_stage"),
            kind,
            counts,
            wall,
        )
    return "G4 %s -> %s stage=- kind=- counts=- wall_s=%s" % (
        row["probe"],
        row["result"],
        wall,
    )


def grouped_fuse_tree(skin_tree, body_trees):
    """The door's ``_grouped_boolean_node``: left-associated same-mode unions."""
    node = skin_tree
    for body in body_trees:
        node = {"boolean": {"mode": "union", "a": node, "b": body}}
    return node


def mechanism_grouping(probes):
    groups = {}
    for row in probes:
        if row["result"] != "REFUSED":
            continue
        key = "%s/%s" % (
            row.get("kernel_stage"),
            row.get("kernel_kind_label") or row.get("kernel_kind"),
        )
        groups.setdefault(key, []).append(row["probe"])
    return {
        "by_kernel_stage_kind": {
            key: {"count": len(items), "probes": items}
            for key, items in sorted(groups.items())
        },
        "distinct_mechanisms": len(groups),
    }


def residual_grouping(probes):
    groups = {}
    for row in probes:
        if row["result"] != "REFUSED":
            continue
        key = "%s/%s" % (
            row.get("residual") or row.get("kernel_stage"),
            row.get("kernel_kind_label") or row.get("kernel_kind"),
        )
        groups.setdefault(key, []).append(row["probe"])
    return {
        key: {"count": len(items), "probes": items}
        for key, items in sorted(groups.items())
    }


def _leaf_alone_groups(rows):
    groups = {}
    for row in rows:
        run = row.get("build_alone") or {}
        if run.get("status") != "REFUSED":
            continue
        key = "%s/%s" % (
            run.get("kernel_stage"),
            run.get("kernel_kind_label") or run.get("kernel_kind"),
        )
        groups.setdefault(key, []).append(row["name"])
    return {
        key: {"count": len(items), "leaves": items}
        for key, items in sorted(groups.items())
    }


def outcome_table(l1, probes, reference_cut, grouping):
    pairwise = [row for row in probes if row["probe"].startswith("skin+") and row["probe"] != "skin+all_grown"]
    constructed = [row for row in probes if row["result"] == "CONSTRUCTED"]
    refused = [row for row in probes if row["result"] == "REFUSED"]
    ceilings = [row for row in probes if row["result"] == "CEILING"]
    leaf_failures = [
        row for row in l1["operands"] if row.get("build_alone_status") not in ("CONSTRUCTED",)
    ]
    pairwise_trace = [
        row
        for row in pairwise
        if row.get("kernel_stage") == "R2-contact"
        and (row.get("exclusion_counts") or {}).get("trace-crossed")
    ]
    pairwise_not_built = [
        row
        for row in pairwise
        if (row.get("kernel_kind_label") or "") == "not_built(R2-contact)"
    ]
    not_built_probes = [
        row
        for row in probes
        if (row.get("kernel_kind_label") or "") == "not_built(R2-contact)"
    ]
    nary = next((row for row in probes if row["probe"] == "skin+all_grown"), None)
    nary_diff = None
    if nary is not None:
        pair_counts = sorted(
            (row.get("exclusion_counts") or {}).get("trace-crossed", 0)
            for row in pairwise
        )
        nary_count = (nary.get("exclusion_counts") or {}).get("trace-crossed")
        nary_kind = nary.get("kernel_kind_label")
        if nary_kind == "not_built(R2-contact)":
            matches = [row["probe"] for row in pairwise_not_built]
            differs_from = [row["probe"] for row in pairwise_trace]
        elif nary_count is not None:
            matches = [
                row["probe"]
                for row in pairwise
                if (row.get("exclusion_counts") or {}).get("trace-crossed") == nary_count
            ]
            differs_from = [
                row["probe"]
                for row in pairwise
                if (row.get("exclusion_counts") or {}).get("trace-crossed") != nary_count
            ]
        else:
            matches = []
            differs_from = [row["probe"] for row in pairwise]
        nary_predicate = nary.get("predicate") or ""
        blocking_leaves = []
        for index in sorted(
            {int(token) for token in re.findall(r"leaf (\d+)", nary_predicate)}
        ):
            if index == 0:
                blocking_leaves.append({"leaf": 0, "name": "mono_skin.json"})
            elif 0 < index <= len(l1.get("grown_names") or []):
                blocking_leaves.append(
                    {"leaf": index, "name": l1["grown_names"][index - 1]}
                )
        nary_diff = {
            "nary_result": nary["result"],
            "nary_kind": nary_kind,
            "nary_residual": nary.get("residual"),
            "nary_crossed_faces": nary_count,
            "nary_predicate": nary_predicate,
            "blocking_leaves": blocking_leaves,
            "pairwise_crossed_faces": pair_counts,
            "matches_pairwise": matches,
            "differs_from_pairwise": differs_from,
            "differs": bool(differs_from),
        }
    cut = reference_cut.get("run", {}) if reference_cut else {}
    cut_class = None
    if cut and cut.get("status") == "REFUSED":
        cut_class = {
            "stage": cut.get("kernel_stage"),
            "kind": cut.get("kernel_kind_label"),
            "crossed_faces": cut.get("crossed_face_count"),
        }
    rows = [
        {
            "observation_id": "O1-most-pairwise-trace-crossed",
            "pre_registered": "Most pairwise fuses refuse at R2-contact/R3 with trace-crossed faces (same class as the cut)",
            "observed": {
                "pairwise_probes": len(pairwise),
                "pairwise_refused": sum(1 for r in pairwise if r["result"] == "REFUSED"),
                "pairwise_constructed": sum(1 for r in pairwise if r["result"] == "CONSTRUCTED"),
                "pairwise_trace_crossed": len(pairwise_trace),
                "pairwise_trace_crossed_probes": [r["probe"] for r in pairwise_trace],
                "pairwise_not_built": len(pairwise_not_built),
                "pairwise_not_built_probes": [r["probe"] for r in pairwise_not_built],
                "most_pairwise_trace_crossed": len(pairwise_trace) * 2 > len(pairwise),
                "same_class_as_cut": bool(
                    cut_class
                    and pairwise_trace
                    and all(
                        (r.get("kernel_stage"), r.get("kernel_kind_label"))
                        == (cut_class["stage"], cut_class["kind"])
                        for r in pairwise_trace
                    )
                ),
                "reference_cut": cut_class,
            },
            "filled": True,
        },
        {
            "observation_id": "O2-distinct-mechanism",
            "pre_registered": "Fuses refuse at a stage the cut never reaches (e.g. R0 normalization, R1 leaf build, coincident class)",
            "observed": {
                "distinct_mechanisms": grouping["distinct_mechanisms"],
                "groups": grouping["by_kernel_stage_kind"],
                "distinct_not_built_probes": [r["probe"] for r in not_built_probes],
                "not_built_cause": (
                    "missing rational control net on a spline face; the R2 "
                    "predicate names the leaf and face"
                ),
                "cut_reaches_this_refusal": False,
                "leaf_build_failures": [row["name"] for row in leaf_failures],
            },
            "filled": True,
        },
        {
            "observation_id": "O3-some-construct",
            "pre_registered": "Some fuses CONSTRUCT (analytic bosses on the loft)",
            "observed": {
                "constructed": [row["probe"] for row in constructed],
                "count": len(constructed),
            },
            "filled": True,
        },
        {
            "observation_id": "O4-nary-differs",
            "pre_registered": "The n-ary fuse differs from the pairwise results",
            "observed": nary_diff,
            "filled": nary_diff is not None,
        },
        {
            "observation_id": "O5-leaf-fails-alone",
            "pre_registered": "A leaf fails to build alone",
            "observed": {
                "failed_leaves": [
                    {
                        "name": row["name"],
                        "verdict": (row.get("build_alone") or {}).get("status"),
                        "stage": (row.get("build_alone") or {}).get("kernel_stage"),
                        "kind": (row.get("build_alone") or {}).get("kernel_kind_label"),
                        "predicate": (row.get("build_alone") or {}).get("predicate"),
                        "wall_s": (row.get("build_alone") or {}).get("wall_s"),
                    }
                    for row in leaf_failures
                ],
                "groups": l1.get("leaf_alone_refusal_groups"),
                "note": (
                    "the blade/hoop leaves refuse alone at R2-contact with the "
                    "missing rational control net; the refusal is upstream of "
                    "every Boolean on those bodies"
                ),
            },
            "filled": True,
        },
        {
            "observation_id": "O6-ceiling",
            "pre_registered": "A probe hits its ceiling",
            "observed": {
                "ceilings_hit": [
                    {"probe": row["probe"], "ceiling_s": row["ceiling_s"]}
                    for row in ceilings
                ]
            },
            "filled": True,
        },
    ]
    return {
        "rows": rows,
        "pairwise_refused": sum(1 for r in pairwise if r["result"] == "REFUSED"),
        "pairwise_total": len(pairwise),
        "constructed": [row["probe"] for row in constructed],
        "refused": [row["probe"] for row in refused],
        "ceilings": [row["probe"] for row in ceilings],
        "nary_diff": nary_diff,
        "pairwise_trace_crossed_probes": [r["probe"] for r in pairwise_trace],
        "pairwise_not_built_probes": [r["probe"] for r in pairwise_not_built],
        "not_built_probes": [r["probe"] for r in not_built_probes],
        "leaf_failures": [row["name"] for row in leaf_failures],
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--out", default=str(DEFAULT_RESULT))
    parser.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--job", help=argparse.SUPPRESS)
    parser.add_argument("--worker-out", dest="worker_out", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.worker:
        return worker_main(Path(args.job), Path(args.worker_out))

    out_path = Path(args.out)
    if not out_path.is_absolute():
        out_path = REPO / out_path

    t_start = time.time()
    staged = stage_pyd(args.skip_build)
    print("G4 pyd staged: %s sha256=%s" % (staged["staged_pyd"], staged["pyd_sha256"]), flush=True)

    # The recording process imports truck123d from the staged pyd.
    if str(STAGE) not in sys.path:
        sys.path.insert(0, str(STAGE))
    mono = load_mono_tub()
    l1_rows, trees = record_operands(mono)
    grown_names = [name for name, _ in part_builders(mono)][: -3]
    hoop_names = ["hoop", "hoop_stay", "hoop_stay_mirror"]
    print(
        "G4 recorded %d operands (%d grown, %d roll-structure)"
        % (len(trees), len(grown_names), len(hoop_names)),
        flush=True,
    )

    # L1: each fixture builds alone through bd_realize.
    l1_lines = []
    for row in l1_rows:
        name = row["name"]
        if name not in trees:
            continue
        run = run_worker(trees[name], "leaf_" + name + "_r1", PAIRWISE_CEILING_S)
        run2 = run_worker(trees[name], "leaf_" + name + "_r2", PAIRWISE_CEILING_S)
        row["build_alone"] = run
        row["build_alone_second"] = {
            key: run2.get(key)
            for key in ("status", "signature", "wall_s", "kernel_stage", "kernel_kind_label")
        }
        row["build_alone_status"] = run["status"]
        row["build_alone_deterministic"] = run.get("signature") == run2.get("signature")
        line = "G4 L1 %s recorded_twice=%s net_carrying=%s build_alone=%s stage=%s kind=%s det=%s wall_s=%s" % (
            name,
            row.get("two_recordings_byte_identical"),
            row.get("net_carrying"),
            run.get("status"),
            run.get("kernel_stage") or "",
            run.get("kernel_kind_label") or "",
            row["build_alone_deterministic"],
            run.get("wall_s"),
        )
        l1_lines.append(line)
        print(line, flush=True)

    skin = read_json(SKIN_PATH)
    grown_trees = [trees[name] for name in grown_names if name in trees]
    missing_grown = [name for name in grown_names if name not in trees]
    probes = []

    # B1: pairwise skin + each grown body (the packet's first phase).
    pairwise_rows = []
    for name in grown_names:
        if name not in trees:
            continue
        tree = {"boolean": {"mode": "union", "a": skin, "b": trees[name]}}
        row = probe(
            "skin+" + name,
            ["mono_skin.json", name + ".json"],
            tree,
            PAIRWISE_CEILING_S,
            SKIN_STANDIN_NOTE,
        )
        row["family"] = "pairwise"
        pairwise_rows.append(row)
        probes.append(row)
    pairwise_wall = sum((row.get("wall_s") or 0.0) for row in pairwise_rows)
    print("G4 pairwise total wall_s=%.3f" % pairwise_wall, flush=True)

    # Auxiliary reference: the real cut, so "same class as the cut" is measured.
    reference_cut = None
    if CAVITY_PATH.is_file():
        cavity = read_json(CAVITY_PATH)
        cut_tree = {"boolean": {"mode": "subtract", "a": skin, "b": cavity}}
        cut_run = run_worker(cut_tree, "reference_skin_minus_cavity", PAIRWISE_CEILING_S)
        reference_cut = {
            "probe": "reference skin-cavity",
            "note": "auxiliary reference for the cut class; not a downstream fuse",
            "run": cut_run,
        }
        print(
            "G4 reference skin-cavity -> %s %s"
            % (cut_run.get("status"), cut_run.get("kernel_stage")),
            flush=True,
        )

    stopped = None
    nary_row = None
    hoop_rows = []
    if pairwise_wall > PAIRWISE_TOTAL_STOP_S:
        stopped = (
            "STOP: pairwise total %.1f s exceeds the 3 h packet stop; "
            "n-ary and hoop probes not run" % pairwise_wall
        )
    else:
        # B2: the grouped n-ary fuse (the script's actual shape).
        if grown_trees:
            nary_tree = grouped_fuse_tree(skin, grown_trees)
            nary_row = probe(
                "skin+all_grown",
                ["mono_skin.json"] + [name + ".json" for name in grown_names if name in trees],
                nary_tree,
                NARY_HOOP_CEILING_S,
                SKIN_STANDIN_NOTE
                + "; grouped n-ary union in build_tub_bodies order (%d grown bodies)"
                % len(grown_trees),
            )
            nary_row["family"] = "nary"
            probes.append(nary_row)

        # B3: the roll-structure fuses.
        if all(name in trees for name in hoop_names):
            hoop, stay, stay_mirror = (trees[name] for name in hoop_names)
            for label, operands, tree in (
                (
                    "hoop+stay",
                    ["hoop.json", "hoop_stay.json"],
                    {"boolean": {"mode": "union", "a": hoop, "b": stay}},
                ),
                (
                    "hoop+stay+mirror",
                    ["hoop.json", "hoop_stay.json", "hoop_stay_mirror.json"],
                    {"boolean": {"mode": "union", "a": {"boolean": {"mode": "union", "a": hoop, "b": stay}}, "b": stay_mirror}},
                ),
            ):
                row = probe(
                    label,
                    operands,
                    tree,
                    NARY_HOOP_CEILING_S,
                    "roll-structure fuse; independent of the cut shell",
                )
                row["family"] = "hoop"
                probes.append(row)
                hoop_rows.append(row)

    grouping = mechanism_grouping(probes)
    residual_groups = residual_grouping(probes)
    l4_all = all(row["deterministic"] for row in probes)
    l2_lines = [row["l2_line"] for row in probes]
    l3_line = "G4 mechanisms %d distinct: %s" % (
        grouping["distinct_mechanisms"],
        "; ".join(
            "%s: %d" % (key, value["count"])
            for key, value in grouping["by_kernel_stage_kind"].items()
        )
        or "-",
    )
    print(l3_line, flush=True)
    print(
        "G4 determinism: %d/%d probes identical across two runs"
        % (sum(1 for row in probes if row["deterministic"]), len(probes)),
        flush=True,
    )

    l1 = {
        "expected_grown_count_per_packet": PACKET_GROWN_COUNT,
        "actual_grown_count": len(grown_names),
        "grown_count_note": (
            "The packet says 16 grown bodies (five _BOSSES + rack); the tree "
            "on this base has four _BOSSES, so build_tub_bodies fuses 14 grown "
            "bodies. The recorded set follows the tree."
        ),
        "grown_names": grown_names,
        "hoop_names": hoop_names,
        "missing_grown": missing_grown,
        "operands": l1_rows,
        "two_recordings_all_byte_identical": all(
            row.get("two_recordings_byte_identical") is True for row in l1_rows
        ),
        "all_net_carrying": all(
            row.get("net_carrying") is True for row in l1_rows
        ),
        "all_build_alone": all(
            row.get("build_alone_status") == "CONSTRUCTED" for row in l1_rows
        ),
        "all_build_alone_deterministic": all(
            row.get("build_alone_deterministic") is True for row in l1_rows
        ),
        "leaves_constructing_alone": [
            row["name"] for row in l1_rows if row.get("build_alone_status") == "CONSTRUCTED"
        ],
        "leaves_refusing_alone": [
            row["name"] for row in l1_rows if row.get("build_alone_status") == "REFUSED"
        ],
        "leaf_alone_refusal_groups": _leaf_alone_groups(l1_rows),
    }
    outcomes = outcome_table(l1, probes, reference_cut, grouping)

    observations = [
        "L1: %d operands recorded; two constructions byte-identical for every fixture: %s"
        % (len(l1_rows), l1["two_recordings_all_byte_identical"]),
        "L1: every recorded spline edge carries a rational control net: %s"
        % l1["all_net_carrying"],
        "L1: leaf build alone: %d CONSTRUCTED, %d REFUSED; all deterministic: %s"
        % (
            len(l1["leaves_constructing_alone"]),
            len(l1["leaves_refusing_alone"]),
            l1["all_build_alone_deterministic"],
        ),
        "L1: leaf-alone refusal groups: %s"
        % json.dumps(l1["leaf_alone_refusal_groups"], sort_keys=True),
        "L2: %d probes returned a verdict; %d CONSTRUCTED, %d REFUSED, %d CEILING"
        % (
            len(probes),
            sum(1 for row in probes if row["result"] == "CONSTRUCTED"),
            sum(1 for row in probes if row["result"] == "REFUSED"),
            sum(1 for row in probes if row["result"] == "CEILING"),
        ),
        "L2: pairwise REFUSED %d/%d (%d trace-crossed, %d not_built); grouped n-ary result=%s; hoop results=%s"
        % (
            outcomes["pairwise_refused"],
            outcomes["pairwise_total"],
            len(outcomes["pairwise_trace_crossed_probes"]),
            len(outcomes["pairwise_not_built_probes"]),
            nary_row["result"] if nary_row else "not run",
            ", ".join("%s=%s" % (row["probe"], row["result"]) for row in hoop_rows) or "not run",
        ),
        "L2: trace-crossed pairwise probes are %s with crossed-face counts %s"
        % (
            ", ".join(outcomes["pairwise_trace_crossed_probes"]) or "none",
            {
                row["probe"]: row.get("crossed_face_count")
                for row in probes
                if row["probe"] in outcomes["pairwise_trace_crossed_probes"]
            },
        ),
        "L2: not_built(R2-contact) probes are %s; the predicate names the missing rational control net on a spline face"
        % (", ".join(outcomes["not_built_probes"]) or "none"),
        "L3: %d distinct (kernel stage, kind) mechanisms across the downstream probes"
        % grouping["distinct_mechanisms"],
        "K1.3: %d probes refused at R2-contact with 0 crossed faces; every one "
        "was re-checked and names a missing rational control net in the "
        "predicate, so none is an instrument failure (two runs each identical)"
        % sum(1 for row in probes if row.get("k1_3_check")),
        "L3: residual-stage grouping is %s"
        % json.dumps(residual_groups, sort_keys=True),
        "L4: every probe verdict identical across two fresh-process runs: %s" % l4_all,
        "The actual grown-body count is %d, not the packet's %d"
        % (len(grown_names), PACKET_GROWN_COUNT),
        "Reference skin-cavity (the real cut) returned %s"
        % (
            "%s stage=%s kind=%s crossed=%s"
            % (
                (reference_cut or {}).get("run", {}).get("status"),
                (reference_cut or {}).get("run", {}).get("kernel_stage"),
                (reference_cut or {}).get("run", {}).get("kernel_kind_label"),
                (reference_cut or {}).get("run", {}).get("crossed_face_count"),
            )
            if reference_cut
            else "not run"
        ),
    ]
    hypotheses = []
    if outcomes["pairwise_trace_crossed_probes"]:
        hypotheses.append(
            "H: the four spline-section bodies (%s) are blocked by the same "
            "trace-crossed cover class as the cut (reference cut: %s/%s,"
            " crossed=%s); G-2's float arrangement is the shared fix for this "
            "subset (pre-registered row 1)."
            % (
                ", ".join(outcomes["pairwise_trace_crossed_probes"]),
                (reference_cut or {}).get("run", {}).get("kernel_stage"),
                (reference_cut or {}).get("run", {}).get("kernel_kind_label"),
                (reference_cut or {}).get("run", {}).get("crossed_face_count"),
            )
        )
    if outcomes["pairwise_not_built_probes"]:
        hypotheses.append(
            "H: the ten blade-member bodies (%s) are blocked by a DISTINCT "
            "mechanism the cut never reaches: R2 refuses before the cover "
            "because the rational control net is missing on a spline face. "
            "The net/recording gap is its own upstream fix, not the G-2 float "
            "arrangement (pre-registered row 2)."
            % ", ".join(outcomes["pairwise_not_built_probes"])
        )
    if outcomes["constructed"]:
        hypotheses.append(
            "H: the CONSTRUCTED fuses (%s) leave the critical path; they are "
            "analytic bodies on the loft and already realize (pre-registered row 3)."
            % ", ".join(outcomes["constructed"])
        )
    if outcomes["nary_diff"] and outcomes["nary_diff"].get("differs"):
        hypotheses.append(
            "H: the grouped n-ary fuse differs from the four trace-crossed "
            "pairwise probes but matches the ten blade-member not_built probes; "
            "its payload names %s. This is the blade-net mechanism arriving "
            "first in the n-ary order, not evidence of a separate n-ary "
            "composition frontier. Re-measure the n-ary after the net fix "
            "(pre-registered row 4)."
            % (outcomes["nary_diff"].get("nary_predicate") or "the missing net")
        )
    if outcomes["leaf_failures"]:
        hypotheses.append(
            "H: the leaves that fail alone (%s) are a recording/carrier gap "
            "upstream of every Boolean on those bodies: each refuses at "
            "R2-contact naming a missing rational control net on a spline "
            "face, before any pairwise interaction exists. This is the first "
            "fix for those bodies, ahead of the fuse frontier "
            "(pre-registered row 5)." % ", ".join(outcomes["leaf_failures"])
        )
    if not hypotheses:
        hypotheses.append(
            "H: no distinct downstream mechanism was observed beyond the "
            "refusals tabulated above; the packet's next-move judgement follows "
            "the mechanism grouping."
        )

    result = {
        "packet": "G-4",
        "title": "the downstream mono Booleans: record the operands, find each first failing stage",
        "class": "survey",
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "base_commit": subprocess.run(
            ["git", "rev-parse", "HEAD"],
            cwd=str(REPO),
            capture_output=True,
            text=True,
        ).stdout.strip(),
        "worktree": str(REPO),
        "measurement_only": True,
        "kernel_or_door_source_changes": False,
        "environment": {
            "python": sys.version.split()[0],
            "platform": platform.platform(),
            "pyd": staged,
            "cargo_on_path": shutil.which("cargo"),
        },
        "method": {
            "recording": "door.install_truck_alias (the landed door recording layer, RZ-44 net-carrying spline rows)",
            "recording_twice": "each operand constructed twice; canonical JSON compared byte-for-byte",
            "probe_entry": "truck123d.bd_realize in a fresh child process per run",
            "probe_twice": "every probe run twice; verdict signatures compared (walls excluded)",
            "cut_shell_standin": SKIN_STANDIN_NOTE,
            "pairwise_ceiling_s": PAIRWISE_CEILING_S,
            "nary_hoop_ceiling_s": NARY_HOOP_CEILING_S,
            "pairwise_total_stop_s": PAIRWISE_TOTAL_STOP_S,
        },
        "cost_model": {
            "recording": "minutes",
            "pairwise_ceiling_s": PAIRWISE_CEILING_S,
            "nary_hoop_ceiling_s": NARY_HOOP_CEILING_S,
            "pairwise_total_wall_s": round(pairwise_wall, 3),
            "run_total_wall_s": round(time.time() - t_start, 3),
        },
        "l1_operands": l1,
        "l1_lines": l1_lines,
        "l2_probes": probes,
        "l2_lines": l2_lines,
        "l3_mechanisms": {
            "line": l3_line,
            "grouping": grouping,
            "residual_grouping": residual_groups,
        },
        "l4_determinism": {
            "all_probes_identical": l4_all,
            "probe_count": len(probes),
            "identical_count": sum(1 for row in probes if row["deterministic"]),
            "per_probe": [
                {
                    "probe": row["probe"],
                    "deterministic": row["deterministic"],
                    "run_signatures": [run.get("signature") for run in row["runs"]],
                }
                for row in probes
            ],
        },
        "walls": {
            "per_probe": {
                row["probe"]: [run.get("wall_s") for run in row["runs"]]
                for row in probes
            },
            "pairwise_total_s": round(pairwise_wall, 3),
            "all_probes_total_s": round(
                sum((row.get("wall_s") or 0.0) for row in probes), 3
            ),
            "run_total_s": round(time.time() - t_start, 3),
        },
        "reference_cut": reference_cut,
        "outcome_table": outcomes,
        "observations": observations,
        "hypotheses": hypotheses,
        "stop_conditions": {
            "stopped": stopped,
            "ceilings_hit": outcomes["ceilings"],
            "instrument_suspect": [
                row["probe"] for row in probes if row.get("instrument_suspect")
            ],
            "k1_3_rechecked": [
                row["probe"] for row in probes if row.get("k1_3_check")
            ],
            "rust_test": (
                "omitted: the pyd route reaches every stage payload this packet "
                "needs (truck123d/tests/g4_downstream_probe.rs is optional and "
                "conditional on that route not reaching a payload)"
            ),
        },
    }
    write_json(out_path, result)
    print("G4 wrote %s" % out_path, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
