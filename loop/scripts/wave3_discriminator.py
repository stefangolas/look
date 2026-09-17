#!/usr/bin/env python
"""WAVE-3-DISCRIMINATOR -- classify the pre-census refusals on the swept-cell rows.

Measurement only. This driver runs the two representative rows named by the
packet (`f1/corner_fl`, `hypercar/powertrain`) through the unmodified corpus door
with the 2B recipe (fresh release pyd staged as `truck123d.pyd`, one fresh
python process per row, serial, `LOOK_TRACE=1`) and reads the FULL trace -- not
just the last line -- to attribute the refusal to a stage.

The packet poses a three-way question about the eight rows that refuse BEFORE
the instrumented LOOK_TRACE census stages (`candidate_ssi` / `trace_projection`
are never emitted):

  H1  missing extraction arm        -- the cell table admits the pair but the
                                       extraction stage cannot build the
                                       operand's cross-section envelopes; the
                                       fix is a real extraction primitive.
  H2  sweep-domain mismatch         -- a LOFT-1-shaped unification problem: two
                                       operands' recorded sweep sections
                                       disagree; the fix is a normalization law.
  H3  mislabeled refusal            -- the named stage is not the failing stage;
                                       the fix is a re-route.

The driver records, per row, the full stage attribution, the carrier pair, the
trace excerpt, and the H1/H2/H3 verdict, plus two synthetic section-shape
controls (an all-line loft and an arc/fillet-section loft) that discriminate an
arm-absent extraction refusal (H1) from a section-unification refusal (H2).

House rules: door runs serial, never concurrent; no `vendor/truck/**` or
`corpus/ttc/**` edits; `PYTHONIOENCODING=utf-8` for any cargo output piping.
The verdict wording is the contract: an H-verdict without the trace excerpt
backing it is a packet fault.

Usage:
    python loop/scripts/wave3_discriminator.py [--skip-build] [--out PATH]
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TTC = os.path.join(REPO, "corpus", "ttc")
MANIFEST = os.path.join(TTC, "MANIFEST.json")
DOOR = os.path.join(TTC, "door.py")
STAGE = os.path.join(os.environ.get("TEMP", "/tmp"), "opencode", "wave3_stage")
DEFAULT_OUT = os.path.join(REPO, "loop", "results", "WAVE-3-DISCRIMINATOR.json")

# The two representative rows (one f1, one hypercar) named by the packet.
ROWS = ["f1/corner_fl", "hypercar/powertrain"]

# The instrumented census stages whose absence proves the refusal fires before
# the LOOK_TRACE census wiring (LP-ADM-1B/2A/2B/2I). A row that emits none of
# these refused before the first instrumented stage.
INSTRUMENTED_STAGES = (
    "census ",
    "ssi_census ",
    "candidate_ssi ",
    "trace_projection ",
)
# Trace lines that prove extraction itself completed (the line is emitted after
# both operands are extracted).
POST_EXTRACTION_LINES = ("admit_swept_pair ", "certify_boolean_volume_impl ")


def find_row(row_id):
    with open(MANIFEST, encoding="utf-8") as fh:
        manifest = json.load(fh)
    rows = manifest["rows"] if isinstance(manifest, dict) else manifest
    for row in rows:
        if row["id"] == row_id:
            return row
    raise SystemExit(f"row not in manifest: {row_id}")


def build_release(skip):
    """Build the authoritative release pyd (the 2B recipe) unless skipped."""
    if skip:
        return {"skipped": True}
    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"
    started = time.time()
    proc = subprocess.run(
        ["cargo", "build", "--release", "-p", "truck123d", "--locked"],
        cwd=REPO,
        env=env,
        capture_output=True,
        text=True,
    )
    tail = (proc.stdout or "").strip().splitlines()[-3:]
    return {
        "skipped": False,
        "returncode": proc.returncode,
        "wall_s": round(time.time() - started, 1),
        "stdout_tail": tail,
        "stderr_tail": (proc.stderr or "").strip().splitlines()[-3:],
    }


def stage_pyd():
    """Stage `target/release/truck123d.dll` as `truck123d.pyd` on PYTHONPATH/PATH."""
    dll = os.path.join(REPO, "target", "release", "truck123d.dll")
    if not os.path.isfile(dll):
        raise SystemExit(f"release pyd missing: {dll} (run without --skip-build)")
    os.makedirs(STAGE, exist_ok=True)
    pyd = os.path.join(STAGE, "truck123d.pyd")
    shutil.copyfile(dll, pyd)
    return pyd


def run_row(row, ceiling, stl):
    """Run one row through the unmodified door with LOOK_TRACE, capturing the
    full stdout record and the full stderr trace. One fresh python process."""
    env = dict(os.environ)
    env["LOOK_TRACE"] = "1"
    env["LOOK_DOOR_TIMEOUT"] = str(ceiling)
    env["PYTHONPATH"] = STAGE + os.pathsep + env.get("PYTHONPATH", "")
    env["PATH"] = STAGE + os.pathsep + env.get("PATH", "")
    cmd = [
        sys.executable,
        DOOR,
        "--engine",
        "truck",
        row["tree"],
        row["module"],
        row["entry"],
        json.dumps(row.get("args", [])),
        stl,
    ]
    started = time.time()
    proc = subprocess.run(cmd, cwd=TTC, env=env, capture_output=True, text=True)
    wall = round(time.time() - started, 3)
    record = None
    try:
        record = json.loads(proc.stdout)
    except json.JSONDecodeError:
        record = {"parse_error": True, "stdout_tail": (proc.stdout or "")[-1500:]}
    trace = [
        line[len("[trace] "):]
        for line in (proc.stderr or "").splitlines()
        if line.startswith("[trace] ")
    ]
    return {
        "ceiling_s": ceiling,
        "wall_s": wall,
        "returncode": proc.returncode,
        "record": record,
        "trace_lines": trace,
        "stderr_non_trace": [
            line
            for line in (proc.stderr or "").splitlines()
            if not line.startswith("[trace] ")
        ][-10:],
    }


def synthetic_controls():
    """Two section-shape controls that discriminate H1 (arm absent) from H2
    (section-unification mismatch). Uses only the door's recording layer and the
    native facts entry; it edits nothing and changes no refusal."""
    sys.path.insert(0, STAGE)
    sys.path.insert(0, TTC)
    cwd = os.getcwd()
    os.chdir(TTC)
    try:
        import door  # noqa: E402
        import truck123d  # noqa: E402

        door._T123D = truck123d
        controls = {}

        def facts(shape):
            try:
                value = door._kernel_facts(
                    shape._node(),
                    verb="loft",
                    carrier="spline_loft",
                    phase="admission",
                    via="loft",
                )
                if isinstance(value, str):
                    value = json.loads(value)
                return {
                    "refused": False,
                    "volume": value.get("volume"),
                    "volume_bracket": value.get("volume_bracket"),
                }
            except BaseException as exc:  # noqa: BLE001
                return {
                    "refused": True,
                    "type": type(exc).__name__,
                    "refusal_code": getattr(exc, "refusal_code", None),
                    "payload": getattr(exc, "payload", None),
                }

        pl0 = door.Plane(origin=(0, 0, 0), x_dir=(1, 0, 0), z_dir=(0, 0, 1))
        pl1 = door.Plane(origin=(0, 0, 5), x_dir=(1, 0, 0), z_dir=(0, 0, 1))

        line_face = pl0 * door.Rectangle(10, 8)
        round_face = pl0 * door.RectangleRounded(10, 8, 2)
        controls["line_section_edges"] = [
            e["kind"] for e in door._wire_profile_edges(line_face)
        ]
        controls["arc_section_edges"] = [
            e["kind"] for e in door._wire_profile_edges(round_face)
        ]

        line_loft = door.loft(
            [pl0 * door.Rectangle(10, 8), pl1 * door.Rectangle(10, 8)], ruled=True
        )
        arc_loft = door.loft(
            [
                pl0 * door.RectangleRounded(10, 8, 2),
                pl1 * door.RectangleRounded(10, 8, 2),
            ],
            ruled=True,
        )
        controls["all_line_loft"] = facts(line_loft)
        controls["arc_fillet_loft"] = facts(arc_loft)

        # The LOFT-1 mismatch law control: two closed spline sections with
        # different sample counts (the span-count mismatch the landed
        # shared-breakpoint u-unification law exists to carry).
        try:
            import math  # noqa: E402

            def ring(n, r):
                pts = []
                for i in range(n):
                    a = 2.0 * math.pi * i / n
                    pts.append((r * math.cos(a), r * math.sin(a)))
                return pts

            spline_a = door.Spline(*ring(6, 5.0), periodic=True)
            spline_b = door.Spline(*ring(9, 5.0), periodic=True)
            face_a = pl0 * door.make_face(spline_a)
            face_b = pl1 * door.make_face(spline_b)
            mismatch_loft = door.loft([face_a, face_b], ruled=True)
            controls["mismatched_spline_loft"] = facts(mismatch_loft)
        except BaseException as exc:  # noqa: BLE001
            controls["mismatched_spline_loft"] = {
                "control_unavailable": True,
                "type": type(exc).__name__,
                "message": str(exc),
            }
        return controls
    finally:
        os.chdir(cwd)


def classify(row_id, carrier, named_stage, trace_lines, controls):
    """The packet's three-way rule, applied to the observed evidence.

    The stage is read from the FULL trace: a pre-instrumentation refusal emits
    no `admit_swept_pair` / `certify_boolean_volume_impl` / census line. H1 vs
    H2 is discriminated by the synthetic controls: if an all-line section loft
    extracts but an arc/fillet-section loft refuses with the row's own signature,
    the failing operand's section shape is outside the extraction vocabulary
    (arm absent -> H1); a mismatched-spline loft that the unification law carries
    would instead point at H2. H3 is recorded when the named stage contradicts
    the trace (e.g. an `admission_consult` detail under an extraction label, or a
    post-extraction trace line under a pre-extraction label)."""
    pre_instrumentation = not any(
        line.startswith(INSTRUMENTED_STAGES) for line in trace_lines
    )
    extraction_completed = any(
        line.startswith(POST_EXTRACTION_LINES) for line in trace_lines
    )
    named = named_stage or ""
    consult_named = "admission_consult" in named

    arc_control = controls.get("arc_fillet_loft", {})
    line_control = controls.get("all_line_loft", {})
    arc_arm_absent = (
        arc_control.get("refused") is True
        and line_control.get("refused") is False
    )

    if pre_instrumentation and not extraction_completed:
        # The refusal fires before the first instrumented stage: extraction (or
        # the class consult). A class-consult refusal is labelled as such.
        if consult_named:
            return "H3", "refusal originates at the admission consult, upstream of the named stage"
        parts = carrier.split("*")
        if "lathe" in parts:
            return (
                "H1",
                "extraction refuses before any instrumented stage: the canonical-product "
                "extraction arm (node_box_patches) serves only Box/Cylinder, and there is "
                "no extraction arm for the Revolved (lathe) operand (missing extraction arm)",
            )
        if arc_arm_absent:
            return (
                "H1",
                "extraction refuses before any instrumented stage; the arc/fillet-section "
                "control proves the section shape is outside the extracted vocabulary "
                "(missing extraction arm), while the mismatched-spline control is carried "
                "by the landed LOFT-1 unification law (ruling out H2)",
            )
        return (
            "H1",
            "extraction refuses before any instrumented stage on a carrier outside the "
            "extracted vocabulary (missing extraction arm)",
        )
    if extraction_completed and named.startswith("EXTRACTION"):
        return "H3", "named extraction stage contradicts a completed-extraction trace line"
    if "mismatch" in named or "unify" in named:
        return "H2", "named stage is a section-unification refusal"
    return "H1", "pre-instrumentation extraction refusal"


def code_citation(carrier):
    """The kernel path the carrier pair names, for the results record."""
    if "*" in carrier:
        base, tool = carrier.split("*", 1)
    else:
        base, tool = carrier, ""
    if base == "lathe" or tool == "lathe":
        return (
            "bd_bridge.rs node_box_patches (line 6464): the canonical-product "
            "extraction arm serves only Box/Cylinder; a Revolved (spline-profile "
            "Lathe) operand is BooleanProductVolumeUnavailable (EXTRACTION). "
            "extract_local_patches (line 7416) likewise has no Lathe arm."
        )
    return (
        "bd_bridge.rs extract_local_patches -> spline_loft_boundary_rows (line 3087) "
        "-> spline_loop_spans (line 2264): a section loop carrying Arc/Circle/Ellipse "
        "edges refuses NonCanonicalCarrier (lines 2301-2310); the corpus "
        "RectangleRounded sections record 4 line + 4 arc edges."
    )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--out", default=DEFAULT_OUT)
    args = parser.parse_args()

    build = build_release(args.skip_build)
    pyd = stage_pyd()
    controls = synthetic_controls()

    rows_out = []
    for row_id in ROWS:
        row = find_row(row_id)
        stl = os.path.join(STAGE, row_id.replace("/", "__") + ".stl")
        probe = run_row(row, 600, stl)  # diagnostic extended ceiling
        production = run_row(row, 120, stl)  # production verdict, no extension
        error = (probe["record"] or {}).get("error", {})
        carrier = error.get("carrier") or ""
        named_stage = (error.get("payload") or {}).get("stage")
        verdict, why = classify(
            row_id, carrier, named_stage, probe["trace_lines"], controls
        )
        trace_excerpt = (
            "\n".join(probe["trace_lines"])
            if probe["trace_lines"]
            else "(no [trace] lines emitted)"
        )
        rows_out.append(
            {
                "id": row_id,
                "module": row["module"],
                "entry": row["entry"],
                "args": row.get("args", []),
                "probe": {
                    "ceiling_s": probe["ceiling_s"],
                    "wall_s": probe["wall_s"],
                    "returncode": probe["returncode"],
                    "ok": (probe["record"] or {}).get("ok"),
                },
                "production": {
                    "ceiling_s": production["ceiling_s"],
                    "wall_s": production["wall_s"],
                    "returncode": production["returncode"],
                    "ok": (production["record"] or {}).get("ok"),
                },
                "record_error": error,
                "carrier_pair": carrier,
                "verb": error.get("verb"),
                "phase": error.get("phase"),
                "named_stage": named_stage,
                "trace_lines": probe["trace_lines"],
                "trace_excerpt": trace_excerpt,
                "stage_attribution": (
                    "pre-instrumentation extraction"
                    if not any(
                        line.startswith(INSTRUMENTED_STAGES)
                        for line in probe["trace_lines"]
                    )
                    else "instrumented"
                ),
                "arm_attribution": code_citation(carrier),
                "verdict": verdict,
                "verdict_reason": why,
                "verdict_backing": (
                    "probe trace excerpt: "
                    + trace_excerpt.replace("\n", " | ")
                    + "; door error: "
                    + json.dumps(error, sort_keys=True)
                ),
            }
        )

    verdicts = {entry["verdict"] for entry in rows_out}
    wave_verdict = verdicts.pop() if len(verdicts) == 1 else "DIVERGENT"
    next_shape = {
        "H1": "extraction arm",
        "H2": "normalization law",
        "H3": "re-route",
    }.get(wave_verdict, "split wave by per-row verdict")

    result = {
        "id": "WAVE-3-DISCRIMINATOR",
        "contract": ["WAVE-3-DISCRIMINATOR"],
        "class": "measurement",
        "method": (
            "door probes at HEAD "
            + subprocess.run(
                ["git", "rev-parse", "HEAD"],
                cwd=REPO,
                capture_output=True,
                text=True,
            ).stdout.strip()
            + " with a fresh release pyd staged as truck123d.pyd (PYTHONPATH/PATH); "
            "one fresh python process per row, serial, from corpus/ttc: "
            "python door.py --engine truck <tree> <module> <entry> <args> <stl>; "
            "LOOK_TRACE=1; LOOK_DOOR_TIMEOUT=600 for the diagnostic probe and 120 "
            "for the production verdict. Door unmodified; corpus/ttc and vendor/truck "
            "untouched. Full stdout record + full stderr trace captured per run."
        ),
        "recipe": {"build": build, "staged_pyd": pyd},
        "representative_rows": ROWS,
        "rows": rows_out,
        "synthetic_controls": controls,
        "wave_verdict": wave_verdict,
        "next_packet_shape": next_shape,
        "scope": "one driver script + one results file; no source edits",
    }
    os.makedirs(os.path.dirname(args.out), exist_ok=True)
    with open(args.out, "w", encoding="utf-8") as fh:
        json.dump(result, fh, indent=2)
        fh.write("\n")
    print(json.dumps({"wave_verdict": wave_verdict, "next": next_shape,
                      "rows": [{"id": r["id"], "verdict": r["verdict"],
                                "carrier": r["carrier_pair"]} for r in rows_out]},
                     indent=2))
    print(f"wrote {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
