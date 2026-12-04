"""Records reference geometry facts for the canonical corpus rows by running
the process-per-script door over each row (OCC baseline regime) and writing
corpus/ttc/reference/<id>.json. Run by the harness author on the recording
machine; the crate test re-derives the facts by running the same door and
compares within the recorded tolerances. Not part of the cargo suite.

Composite rows (the Falcon Heavy assemblies whose entry returns a compound of
nested compound groups and parts) are measured through the door's composite
oracle path: the OCC volume is evaluated over the tree as the sum of the
per-leaf OCC volumes, so a nested compound no longer records the absent-oracle
zero. The generator is the same for every row; the composite path lives in the
door (``door.py:_occ_measure``).

Usage::

    python record_references.py                      # record every row
    python record_references.py --rows a/b,c/d       # record named rows only
    python record_references.py --rows a/b,c/d --dry-run   # print old -> new, write nothing
    python record_references.py --self-test          # harness checks (composite + dry-run)
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.abspath(__file__))
DOOR = os.path.join(ROOT, "door.py")
TREES = os.path.join(ROOT, "trees")

ROWS = [
    ("gas_turbine/t700_701d", "t700_701d", "assembly_701d", "compressor_module", []),
    # The six rows staged 2026-09-10 (annex EXCLUDED_SIX_DEMAND_MAP s6.1,
    # owner decision 1). Recorded as DIAGNOSTICS under the oracle policy
    # change (commit 4e6694d) - a reference mismatch never gates a verdict.
    ("f1/front_wing", "front_wing", "lib.front_wing", "build_front_wing", []),
    ("f1/cockpit", "cockpit", "lib.cockpit", "build_cockpit", []),
    ("f1/nose", "nose", "lib.nose", "build_nose", []),
    ("f1/sidepod_left", "sidepod_left", "lib.sidepods", "build_sidepod", ["left"]),
    ("f1/sidepod_right", "sidepod_right", "lib.sidepods", "build_sidepod", ["right"]),
    ("f1/halo", "halo", "lib.mono_halo", "build_halo_bodies", []),
    ("falcon_heavy/nozzle_assembly", "nozzle_assembly", "lib.merlin_common", "make_nozzle_assembly", []),
    ("falcon_heavy/chamber_assembly", "chamber_assembly", "lib.merlin_common", "make_chamber_assembly", []),
    ("falcon_heavy/thrust_structure", "thrust_structure", "lib.merlin_common", "make_thrust_structure", []),
    ("falcon_heavy/turbopump_assembly", "turbopump_assembly", "lib.merlin_common", "make_turbopump_assembly", []),
    ("falcon_heavy/gas_generator_assembly", "gas_generator_assembly", "lib.merlin_common", "make_gas_generator_assembly", []),
    ("falcon_heavy/turbine_exhaust_assembly", "turbine_exhaust_assembly", "lib.merlin_common", "make_turbine_exhaust_assembly", []),
    ("falcon_heavy/feed_assembly", "feed_assembly", "lib.merlin_common", "make_feed_assembly", []),
    ("falcon_heavy/harness_assembly", "harness_assembly", "lib.merlin_common", "make_harness_assembly", []),
    ("falcon_heavy/engine_prototype", "engine_prototype", "lib.falcon_common", "engine_prototype", []),
    ("falcon_heavy/mvac", "mvac", "lib.falcon_common", "make_mvac", []),
    ("falcon_heavy/second_stage", "second_stage", "lib.falcon_common", "make_second_stage", []),
    ("falcon_heavy/fairing", "fairing", "lib.falcon_common", "make_fairing", []),
    ("falcon_heavy/vehicle", "vehicle", "lib.falcon_common", "build_vehicle", []),
]


def run_door(tree, module, entry, args):
    """Run one entry through the OCC door; return the door's full record."""
    with tempfile.TemporaryDirectory() as tmp:
        stl = os.path.join(tmp, module + ".stl")
        proc = subprocess.run(
            [sys.executable, DOOR, tree, module, entry, json.dumps(args), stl],
            capture_output=True, text=True, check=True)
        return json.loads(proc.stdout)


def reference_from(record, row_id):
    """The ``ttc_reference.v1`` document for one successful door record."""
    facts = record["facts"]
    ref = {
        "schema": "ttc_reference.v1",
        "row_id": row_id,
        "door_version": record["door_version"],
        "facts": {
            "solid_count": facts["solid_count"],
            "volume": facts["volume"],
            "bbox": facts["bbox"],
        },
        "tolerances": {
            "solid_count": "exact",
            "volume_rel": 1.0e-4,
            "volume_abs": 1.0e-6,
            "bbox_abs": 1.0e-3,
        },
    }
    if facts.get("volume_partial"):
        ref["facts"]["volume_partial"] = facts["volume_partial"]
    return ref


def record_specs(specs, out_dir, dry_run=False):
    """Record each ``(row_id, file_base, tree, module, entry, args)`` spec."""
    os.makedirs(out_dir, exist_ok=True)
    for row_id, file_base, tree, module, entry, args in specs:
        record = run_door(tree, module, entry, args)
        if not record["ok"]:
            print(f"FAILED {row_id}: {record['error']}")
            return 1
        ref = reference_from(record, row_id)
        path = os.path.join(out_dir, file_base + ".json")
        old_vol = None
        if os.path.isfile(path):
            with open(path, encoding="utf-8") as fh:
                old_vol = json.load(fh).get("facts", {}).get("volume")
        print(f"{row_id}: old={old_vol!r} new={ref['facts']['volume']!r} "
              f"solids={ref['facts']['solid_count']}", flush=True)
        if dry_run:
            continue
        with open(path, "w", encoding="utf-8") as fh:
            json.dump(ref, fh, indent=2)
        print("recorded", row_id, "solids", ref["facts"]["solid_count"], flush=True)
    return 0


def default_specs():
    out = []
    for row_id, file_base, module, entry, args in ROWS:
        family = row_id.split("/", 1)[0]
        tree = os.path.join(TREES, family, "src")
        out.append((row_id, file_base, tree, module, entry, args))
    return out


def _write_probe_tree(tree):
    """A synthetic composite row: a compound of a compound of two boxes, plus
    one more box. Per-leaf composition: 24 + 5 + 8 = 37."""
    os.makedirs(os.path.join(tree, "lib"), exist_ok=True)
    with open(os.path.join(tree, "lib", "__init__.py"), "w", encoding="utf-8"):
        pass
    with open(os.path.join(tree, "probe_mod.py"), "w", encoding="utf-8") as fh:
        fh.write(
            "from cadgen import build123d as bd\n\n"
            "def build_probe():\n"
            "    a = bd.Box(2.0, 3.0, 4.0)\n"
            "    b = bd.Box(1.0, 1.0, 5.0)\n"
            "    inner = bd.Compound(obj=[a, b], children=[a, b], label='inner')\n"
            "    c = bd.Box(2.0, 2.0, 2.0)\n"
            "    return bd.Compound(obj=[inner, c], children=[inner, c], label='probe')\n"
        )


def self_test():
    """The harness checks the generator owns (Done-when 1).

    (a) The generator invoked on a CONSTRUCTED composite row reproduces the
    known per-leaf composition (nested compound -> solid_count 3, volume 37).
    (b) The dry-run mode writes nothing while the normal path writes.
    """
    expected_volume = 2.0 * 3.0 * 4.0 + 1.0 * 1.0 * 5.0 + 2.0 * 2.0 * 2.0
    with tempfile.TemporaryDirectory() as tree:
        _write_probe_tree(tree)
        record = run_door(tree, "probe_mod", "build_probe", [])
        assert record["ok"], record.get("error")
        facts = record["facts"]
        assert facts["solid_count"] == 3, facts
        assert abs(float(facts["volume"]) - expected_volume) <= 1.0e-6, facts
        print(
            "self-test (a) OK: constructed composite row -> "
            f"solid_count=3 volume={facts['volume']!r} (expected {expected_volume})",
            flush=True,
        )
        # (b) dry-run vs write into a scratch reference dir.
        with tempfile.TemporaryDirectory() as out_dir:
            spec = [("probe/probe", "oracle_selftest_probe", tree, "probe_mod",
                     "build_probe", [])]
            record_specs(spec, out_dir, dry_run=True)
            written = os.path.join(out_dir, "oracle_selftest_probe.json")
            assert not os.path.isfile(written), "dry-run wrote a reference"
            record_specs(spec, out_dir, dry_run=False)
            assert os.path.isfile(written), "write path produced no reference"
            with open(written, encoding="utf-8") as fh:
                wrote = json.load(fh)
            assert wrote["facts"]["solid_count"] == 3, wrote
            assert abs(float(wrote["facts"]["volume"]) - expected_volume) <= 1.0e-6, wrote
        print("self-test (b) OK: dry-run writes nothing; write path records the row",
              flush=True)
    return 0


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    if "--self-test" in argv:
        return self_test()
    dry_run = "--dry-run" in argv
    selected = None
    if "--rows" in argv:
        index = argv.index("--rows")
        if index + 1 >= len(argv):
            raise SystemExit("--rows needs a comma-separated row list")
        selected = {value for value in argv[index + 1].split(",") if value}
    specs = [s for s in default_specs() if selected is None or s[0] in selected]
    return record_specs(specs, os.path.join(ROOT, "reference"), dry_run=dry_run)


if __name__ == "__main__":
    sys.exit(main())
