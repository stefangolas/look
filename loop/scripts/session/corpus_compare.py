"""Paired 55-row LOOK release and single-threaded OCCT benchmark."""

import argparse
import csv
import hashlib
import importlib
import importlib.util
import json
import math
import os
import subprocess
import sys
import time
import types
from pathlib import Path

FIXTURES = Path("corpus/ttc/trees/f1/fixtures")
LOOK_THREADS = ("RAYON_NUM_THREADS", "LOOK_THREADS", "LOOK_MEMBER_THREADS",
                "LOOK_FUNNEL_THREADS", "RUST_TEST_THREADS")
OCCT_THREADS = ("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS",
                "TBB_NUM_THREADS", "OCCT_NUM_THREADS")


def write_json(path, record):
    path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")


def corpus_rows(worktree, trees):
    if trees is None:
        trees = next((p / "loop/scripts/session/all_n7"
                      for p in (worktree, *worktree.parents)
                      if (p / "loop/scripts/session/all_n7").is_dir()), None)
    if trees is None:
        raise ValueError("Captured Falcon Heavy and Hypercar trees are required. Use --trees.")
    rows = {
        p.name.removesuffix(".tree.json").replace("__", "/"): str(p.resolve())
        for family in ("falcon_heavy", "hypercar")
        for p in trees.glob(f"{family}__*.tree.json")
    }
    fixtures = worktree / FIXTURES
    rows.update({f"f1/{p.stem}": str(p) for p in (fixtures / "parts").glob("*.json")})
    rows.update({f"f1/{name}": str(fixtures / f"{name}.json")
                 for name in ("track_rod_left", "engine_cover_core", "engine_cover_sheets")})
    rows["f1/monocoque"] = {
        "mode": "subtract", "a": str(fixtures / "mono_skin.json"),
        "b": str(fixtures / "mono_cavity.json"),
    }
    paths = [path for path in rows.values() if isinstance(path, str)]
    paths.extend(rows["f1/monocoque"][key] for key in ("a", "b"))
    missing = [path for path in paths if not Path(path).is_file()]
    if len(rows) != 55 or missing:
        detail = f" Missing fixture: {missing[0]}" if missing else ""
        raise ValueError(f"Expected the captured 55-row corpus, found {len(rows)} rows.{detail}")
    return dict(sorted(rows.items()))


def occt_manifest(corpus):
    manifest = {r["id"]: r for r in json.loads(
        (corpus / "MANIFEST.json").read_text(encoding="utf-8"))["rows"]}
    manifest["f1/monocoque"] = dict(manifest["f1/monocoque"],
                                    module="lib.mono_tub", entry="build_tub_operands")
    for name, entry in (("core", "_cover_shell"), ("sheets", "recorded_sheets")):
        manifest[f"f1/engine_cover_{name}"] = dict(manifest["f1/engine_cover"], entry=entry)
    return manifest


def force_serial_occt():
    from OCP.BOPAlgo import BOPAlgo_Options
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Algo
    from OCP.OSD import OSD_ThreadPool

    originals = [(cls, cls.SetRunParallel) for cls in (BOPAlgo_Options, BRepAlgoAPI_Algo)]
    for cls, original in originals:
        cls.SetRunParallel = lambda self, requested, call=original: call(self, False)
    BOPAlgo_Options.SetParallelMode_s(False)
    OSD_ThreadPool.DefaultPool_s().SetNbDefaultThreadsToLaunch(1)


def load_occt_model(module):
    mod = importlib.import_module(module)
    if module == "lib.suspension_rear":
        # build123d 0.11 exposes Circle.edges as a method.
        path = Path(mod.__file__)
        source = path.read_text(encoding="utf-8")
        for line in (
            "edges += (bd.Pos(u, v) * bd.Circle(max(r - shrink, 2.0))).edges",
            "edges += (bd.Pos(x, -z) * bd.Circle(max(r - d, 3.0))).edges",
        ):
            source = source.replace(line + "\n", line + "()\n")
        exec(compile(source, str(path), "exec"), mod.__dict__)
    return mod


def build_occt(mod, entry, args):
    if entry == "recorded_sheets":
        stations, cavity_stations = mod._STATIONS, mod._CAV_STATIONS
        if (len(stations), len(cavity_stations)) != (26, 28):
            raise ValueError("Engine-cover sheets source stations differ from the recorded fixture")
        surfaces = mod.surfaces
        outlines = [mod._sec_pts(x) for x in stations]
        outer = mod._bounded(
            surfaces.body_loft([surfaces.section_face(x, o) for x, o in zip(stations, outlines)]),
            outlines, stations, 26.0, "engine cover skin")
        cavity = surfaces.body_loft([
            surfaces.section_face(x, mod._sec_pts(x, inset=mod._wall(x))) for x in cavity_stations])
        return surfaces.cut(outer, cavity)
    model = getattr(mod, entry)(*args)
    if entry == "build_tub_operands":
        skin, cavity = model
        return skin - cavity
    return model


def model_shapes(value):
    if hasattr(value, "wrapped") and hasattr(value, "bounding_box"):
        yield value
    elif isinstance(value, (list, tuple, dict)):
        for child in value.values() if isinstance(value, dict) else value:
            yield from model_shapes(child)


def occt_worker(spec_path, result_path):
    import build123d
    from OCP.BRep import BRep_Tool
    from OCP.BRepMesh import BRepMesh_IncrementalMesh
    from OCP.TopAbs import TopAbs_FACE
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopLoc import TopLoc_Location
    from OCP.TopoDS import TopoDS

    force_serial_occt()
    bridge = types.ModuleType("cadgen")
    bridge.build123d = build123d
    bridge.compound_from_instances = lambda label, instances: build123d.Compound(
        children=[item[0].moved(item[1]) if hasattr(item[0], "moved") else item[1] * item[0]
                  for item in instances], label=label)
    sys.modules["cadgen"] = bridge
    spec = json.loads(spec_path.read_text(encoding="utf-8"))
    sys.path.insert(0, spec["tree_dir"])
    imported = time.perf_counter()
    mod = load_occt_model(spec["module"])
    started = time.perf_counter()
    model = build_occt(mod, spec["entry"], spec["args"])
    built = time.perf_counter()
    print(f"OCCT build {built - started:.3f} s", flush=True)

    shapes = list(model_shapes(model))
    if not shapes:
        raise ValueError("The OCCT builder returned no shapes")
    compound = shapes[0] if len(shapes) == 1 else build123d.Compound(children=shapes)
    bbox = compound.bounding_box()
    diagonal = math.dist(tuple(bbox.min), tuple(bbox.max))
    tolerance = max(diagonal * 2e-4, 0.01)
    mesh_started = time.perf_counter()
    mesh = BRepMesh_IncrementalMesh(compound.wrapped, tolerance, False, 0.5, False)
    meshed = time.perf_counter()
    print(f"OCCT mesh {meshed - mesh_started:.3f} s", flush=True)

    triangles = faces = unmeshed = 0
    explorer = TopExp_Explorer(compound.wrapped, TopAbs_FACE)
    while explorer.More():
        faces += 1
        face = TopoDS.Face_s(explorer.Current())
        triangulation = BRep_Tool.Triangulation_s(face, TopLoc_Location())
        if triangulation is None:
            unmeshed += 1
        else:
            triangles += triangulation.NbTriangles()
        explorer.Next()
    write_json(result_path, {
        "outcome": "ok" if faces and triangles and mesh.IsDone() and not unmeshed else "mesh_incomplete",
        "import_s": started - imported, "build_s": built - started,
        "prepare_mesh_s": mesh_started - built, "tess_s": meshed - mesh_started,
        "faces": faces, "triangles": triangles, "unmeshed_faces": unmeshed,
        "volume": sum(s.volume for s in compound.solids()), "deflection": tolerance,
    })


def run_engine(command, directory, env, cwd, timeout):
    result = directory / "result.json"
    start = time.perf_counter()
    with (directory / "run.log").open("wb") as log:
        try:
            process = subprocess.run(command, cwd=cwd, env=env, stdout=log,
                                     stderr=subprocess.STDOUT, timeout=timeout)
            if process.returncode == 0 and result.exists():
                record = json.loads(result.read_text(encoding="utf-8"))
            else:
                record = {"outcome": "error", "exit": process.returncode}
        except subprocess.TimeoutExpired:
            record = {"outcome": "timed_out", "timeout_s": timeout}
    record["process_wall_s"] = time.perf_counter() - start
    write_json(result, record)
    return record


def metrics(row, look, occt):
    result = look.get("result") or {}
    stages = look.get("stages") or []
    data = {"row": row, "look_outcome": look.get("outcome"), "occt_outcome": occt.get("outcome")}
    for name, record, build, tess in (
        ("look", look, look.get("wall_seconds"), result.get("tessellation_seconds")),
        ("occt", occt, occt.get("build_s"), occt.get("tess_s")),
    ):
        data[f"{name}_build_s"] = build
        data[f"{name}_tess_s"] = tess
        data[f"{name}_total_s"] = build + tess if build is not None and tess is not None else None
        data[f"{name}_process_s"] = record.get("process_wall_s")
    for phase in ("build", "tess", "total"):
        left, right = data[f"look_{phase}_s"], data[f"occt_{phase}_s"]
        data[f"occt_over_look_{phase}"] = (right / left if left and right is not None
                                          and look.get("outcome") == "constructed"
                                          and occt.get("outcome") == "ok" else None)
    data.update(look_parse_s=look.get("parse_seconds"), occt_import_s=occt.get("import_s"),
                occt_prepare_mesh_s=occt.get("prepare_mesh_s"), occt_deflection=occt.get("deflection"),
                look_faces=result.get("faces"), occt_faces=occt.get("faces"),
                look_triangles=result.get("triangles"), occt_triangles=occt.get("triangles"),
                look_faceted_volume=result.get("faceted_volume"), occt_volume=occt.get("volume"),
                look_invalid_edges=result.get("invalid_boundary_edges"),
                occt_unmeshed_faces=occt.get("unmeshed_faces"))
    for stage in range(9):
        times = [t["wall_ms"] for t in stages if t["stage"].startswith(f"R{stage}-")]
        data[f"look_R{stage}_s"] = sum(times) / 1000 if times else None
    return data


def main():
    parser = argparse.ArgumentParser(
        prog="corpus_compare.exe", description="Compare the captured 55 rows, one thread per engine.")
    parser.add_argument("--worktree", type=Path, help="Repository worktree containing corpus/ttc")
    parser.add_argument("--trees", type=Path, help="Directory containing captured all_n7 tree files")
    parser.add_argument("--out", type=Path, help="New output directory")
    parser.add_argument("--match", default="", help="Run only rows containing this text")
    parser.add_argument("--engine", choices=("both", "look", "occt"), default="both")
    parser.add_argument("--look-timeout", type=int, default=600, help="LOOK watchdog in seconds per row")
    parser.add_argument("--occt-timeout", type=int, default=1200, help="OCCT watchdog in seconds per row")
    parser.add_argument("--list", action="store_true", help="List selected rows without running them")
    parser.add_argument("--look-exe", type=Path, required=True, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.look_timeout <= 0 or args.occt_timeout <= 0:
        parser.error("watchdogs must be positive")
    if not args.worktree:
        parser.error("--worktree is required")
    worktree = args.worktree.resolve()
    rows = {k: v for k, v in corpus_rows(worktree, args.trees).items() if args.match in k}
    if not rows:
        parser.error("--match selected no rows")
    if args.list:
        print("\n".join(rows))
        return 0

    corpus = worktree / "corpus/ttc"
    engines = ("look", "occt") if args.engine == "both" else (args.engine,)
    sweep = args.look_exe.resolve()
    if not sweep.is_file():
        parser.error(f"LOOK release sweep binary is missing: {sweep}")
    if "occt" in engines and any(importlib.util.find_spec(p) is None for p in ("build123d", "OCP")):
        parser.error("the selected Python must have build123d and OCP installed")
    manifest = occt_manifest(corpus) if "occt" in engines else {}
    if "occt" in engines and (missing := rows.keys() - manifest.keys()):
        parser.error(f"OCCT entries are missing for: {', '.join(sorted(missing))}")
    default_out = worktree / "target/corpus-comparison" / time.strftime("%Y%m%d-%H%M%S")
    output = (args.out or default_out).resolve()
    if output.exists() and any(output.iterdir()):
        parser.error(f"output directory is not empty: {output}")
    output.mkdir(parents=True, exist_ok=True)
    cache = output / "cache"
    cache.mkdir()
    write_json(output / "run.json", {
        "rows": list(rows), "engines": engines, "threads_per_engine": 1,
        "look_release_sha256": hashlib.sha256(sweep.read_bytes()).hexdigest(),
        "occt_angular_tolerance": 0.5, "occt_deflection": "max(diagonal * 2e-4, 0.01)",
        "look_mesh": "indexed boundary tessellation", "python": sys.executable,
    })
    print(f"Results: {output}", flush=True)
    look_env = {k: v for k, v in os.environ.items() if not k.startswith("LOOK_")}
    look_env.update(dict.fromkeys(LOOK_THREADS, "1"))
    occt_env = dict(os.environ, XDG_CACHE_HOME=str(cache))
    occt_env.update(dict.fromkeys(OCCT_THREADS, "1"))
    runner = Path(__file__).resolve()
    failed = False
    with (output / "comparison.csv").open("w", newline="", encoding="utf-8") as csv_file:
        writer = None
        for index, (row, tree) in enumerate(rows.items(), 1):
            records = {}
            for engine in engines:
                print(f"[{index}/{len(rows)}] {row} {engine} running", flush=True)
                directory = output / row.replace("/", "__") / engine
                directory.mkdir(parents=True)
                spec, result = directory / "spec.json", directory / "result.json"
                if engine == "look":
                    write_json(spec, {"row": row, "tree": tree})
                    env = dict(look_env, SWEEP_ROW_SPEC=str(spec), SWEEP_OUT=str(result),
                               TEMP=str(directory), TMP=str(directory))
                    command = [sweep, "--ignored", "--exact", "sweep_one_row", "--nocapture"]
                    record = run_engine(command, directory, env, worktree / "truck123d", args.look_timeout)
                else:
                    model = manifest[row]
                    write_json(spec, dict(model, tree_dir=str(corpus / model["tree"])))
                    command = [sys.executable, runner, "_occt_worker", spec, result]
                    record = run_engine(command, directory, occt_env, worktree, args.occt_timeout)
                records[engine] = record
                failed |= record["outcome"] not in ("constructed", "ok")
                print(f"  {record['outcome']} in {record['process_wall_s']:.3f} s process wall", flush=True)
            comparison = metrics(row, records.get("look", {}), records.get("occt", {}))
            if writer is None:
                writer = csv.DictWriter(csv_file, fieldnames=list(comparison))
                writer.writeheader()
            writer.writerow(comparison)
            csv_file.flush()
    print(f"Comparison: {output / 'comparison.csv'}", flush=True)
    return int(failed)


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "_occt_worker":
        occt_worker(Path(sys.argv[2]), Path(sys.argv[3]))
    else:
        try:
            sys.exit(main())
        except (OSError, ValueError, KeyError) as error:
            sys.exit(f"corpus_compare: {error}")
