//! TST-1: the post-merge row census.
//!
//! The former slow tests that were red at every base are not regression
//! signals; they are row-progress signals. Their bodies moved here, one
//! function per former test, each marked `#[ignore = "row census: post-merge
//! job"]`. Run the census after a merge with:
//!
//! ```console
//! cargo test -p truck123d --test row_census -- --ignored --nocapture
//! ```
//!
//! Every function prints one line per row:
//!
//! ```text
//! ROW <id> <stage reached> <outcome>
//! ```
//!
//! A function is red at the end when the former test was red at its base, so
//! the census reproduces the old outcome while still printing a line for every
//! row it covered. The full input sets of the two shrunk suites also live here:
//! `census_data_row_attributes_full_set` and `census_realize_oracle_full_set`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

#[path = "../compat/mod.rs"]
#[allow(dead_code)]
mod compat;

use truck123d::csg::{Csg, eval, eval_tree, normalize_tree};
use truck123d::realize::{Backing, Realized, STAGES, realize_csg};
use truck123d::{BooleanNode, ModeValue, PartSpec, SolidSpec, TreeNode};

// ---------------------------------------------------------------------------
// Python / door plumbing.
// ---------------------------------------------------------------------------

/// The absolute path of the corpus `ttc` directory.
fn corpus_ttc_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
}

/// The `python` interpreter prefix (mirrors the sibling integration suites).
fn python_prefix() -> &'static Path {
    static PREFIX: OnceLock<PathBuf> = OnceLock::new();
    PREFIX.get_or_init(|| {
        if let Ok(home) = std::env::var("PYTHONHOME")
            && !home.is_empty()
        {
            return PathBuf::from(home);
        }
        let output = Command::new("python")
            .args(["-c", "import sys; print(sys.prefix)"])
            .output();
        if let Ok(output) = output
            && output.status.success()
        {
            let home = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !home.is_empty() {
                return PathBuf::from(home);
            }
        }
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default()
    })
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn copy_if_present(from: &Path, name: &str, to: &Path, as_name: &str) {
    let src = from.join(name);
    if src.is_file() {
        let _ = std::fs::copy(&src, to.join(as_name));
    }
}

fn copy_from_dir(from: &Path, name: &str, to: &Path) {
    copy_if_present(from, name, to, name);
}

/// One-time preparation of the native-module staging directory (python
/// subprocesses need `truck123d` importable from a real interpreter).
fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging =
            std::env::temp_dir().join(format!("truck123d_row_census_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).expect("staging dir");
        copy_if_present(deps, "truck123d.dll", &staging, "truck123d.pyd");
        let prefix = python_prefix();
        for dll in [
            "python3.dll",
            "python314.dll",
            "vcruntime140.dll",
            "vcruntime140_1.dll",
        ] {
            copy_from_dir(prefix, dll, &staging);
        }
        if let Some(libunwind) = find_on_path("libunwind.dll") {
            let _ = std::fs::copy(libunwind, staging.join("libunwind.dll"));
        }
        staging
    })
}

/// The staged python environment: PATH is prepended with the staging dir and
/// the python prefix so the pyd's runtime dependencies resolve.
fn python_command() -> Command {
    let staging = staged_native_dir();
    let prefix = python_prefix();
    let mut path_parts = vec![staging.to_path_buf(), prefix.to_path_buf()];
    if let Some(current) = std::env::var_os("PATH") {
        path_parts.extend(std::env::split_paths(&current));
    }
    let path = std::env::join_paths(path_parts).expect("join child PATH");
    let mut command = Command::new("python");
    command
        .env("PYTHONPATH", staging)
        .env("PATH", path)
        .current_dir(env!("CARGO_MANIFEST_DIR"));
    command
}

/// Runs a python `-c` script with the given positional arguments; returns its
/// stdout. Panics on a nonzero exit.
fn run_python(script: &str, args: &[&str]) -> String {
    let output = python_command()
        .arg("-c")
        .arg(script)
        .args(args)
        .output()
        .expect("spawn python");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(
        output.status.success(),
        "python failed (rc {}):\nstdout:{}\nstderr:{}",
        output.status,
        stdout,
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

/// Runs the corpus door with `--engine truck` over one tree/module/entry and
/// returns the record (ok true or a typed refusal).
fn run_truck_door(tree: &str, module: &str, entry: &str, args_json: &str) -> serde_json::Value {
    let stl = std::env::temp_dir().join(format!(
        "ttc_row_census_{}_{}.stl",
        std::process::id(),
        entry
    ));
    let _ = std::fs::remove_file(&stl);
    let output = python_command()
        .arg(corpus_ttc_dir().join("door.py"))
        .arg("--engine")
        .arg("truck")
        .arg(corpus_ttc_dir().join("trees").join(tree).join("src"))
        .arg(module)
        .arg(entry)
        .arg(args_json)
        .arg(&stl)
        .output()
        .expect("spawn truck door");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let _ = std::fs::remove_file(&stl);
    serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("door json for {module}.{entry}: {e}\n{stdout}"))
}

/// Runs the corpus door in its default (OCC baseline) regime, exactly as the
/// PB-011 lift helper did. Returns `Err` when the child process or its JSON
/// record fails, so the census can print the row instead of aborting on it.
fn try_default_door(
    corpus: &Path,
    row: &compat::manifest::ManifestRow,
    stl_path: &Path,
) -> Result<serde_json::Value, String> {
    let tree = corpus.join(&row.tree);
    let args_json = serde_json::to_string(&row.args).map_err(|e| e.to_string())?;
    let output = Command::new("python")
        .arg(corpus.join("door.py"))
        .arg(&tree)
        .arg(&row.module)
        .arg(&row.entry)
        .arg(&args_json)
        .arg(stl_path)
        .output()
        .map_err(|e| format!("cannot spawn the door: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "door exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("the door emitted no JSON record: {e}"))
}

fn scratch_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("row_census_{}_{}", std::process::id(), tag))
}

fn refusal_outcome(record: &serde_json::Value) -> String {
    let error = &record["error"];
    let code = error["refusal_code"]
        .as_str()
        .or_else(|| error["kind"].as_str())
        .unwrap_or("unknown");
    let verb = error["verb"].as_str().unwrap_or("unknown");
    let carrier = error["carrier"].as_str().unwrap_or("unknown");
    format!("refused:{code}@{verb}/{carrier}")
}

// ---------------------------------------------------------------------------
// Former trim_prism_extrude_admission::corpus_unary_trim_prism_rows_clear_the_extrude_admission
// ---------------------------------------------------------------------------

#[test]
#[ignore = "row census: post-merge job"]
fn census_trim_prism_unary_rows() {
    let mut red = Vec::new();
    for (tree, module, entry) in [
        ("f1", "lib.engine_cover", "build_engine_cover"),
        ("hypercar", "lib.aero", "build"),
    ] {
        let id = format!("{tree}/{entry}");
        let record = run_truck_door(tree, module, entry, "[]");
        if record["ok"] == serde_json::json!(true) {
            println!("ROW {id} door ok");
            continue;
        }
        let error = &record["error"];
        let verb = error["verb"].as_str().unwrap_or("unknown");
        let carrier = error["carrier"].as_str().unwrap_or("unknown");
        let cleared = !(verb == "extrude" && carrier == "trim_prism");
        let stage = if verb == "extrude" { "extrude" } else { "door" };
        println!("ROW {id} {stage} {}", refusal_outcome(&record));
        if !cleared {
            red.push(id);
        }
    }
    assert!(
        red.is_empty(),
        "rows still refuse at the unary trim-prism extrude admission: {red:?}"
    );
}

// ---------------------------------------------------------------------------
// Former trim_extrude_envelope::rear_wing_and_steering_rack_rows_certify
// ---------------------------------------------------------------------------

#[test]
#[ignore = "row census: post-merge job"]
fn census_trim_extrude_rows() {
    let mut red = Vec::new();
    for (module, entry) in [
        ("lib.rear_wing", "build_rear_wing"),
        ("lib.suspension", "build_steering_rack"),
    ] {
        let record = run_truck_door("f1", module, entry, "[]");
        if record["ok"] == serde_json::json!(true) {
            println!("ROW {entry} door ok");
        } else {
            println!("ROW {entry} door {}", refusal_outcome(&record));
            red.push(entry.to_string());
        }
    }
    assert!(
        red.is_empty(),
        "rows are not green end to end under the door: {red:?}"
    );
}

// ---------------------------------------------------------------------------
// Former ttc_harness::corpus_runner_executes_canonical_subset
// ---------------------------------------------------------------------------

#[test]
#[ignore = "row census: post-merge job"]
fn census_ttc_canonical_subset() {
    use compat::manifest;
    use compat::runner;

    let corpus = compat::corpus_dir();
    let manifest = manifest::load_manifest(&corpus).expect("the corpus manifest must be valid");
    let canonical = manifest::canonical_rows(&manifest);
    let out_dir = scratch_dir("ttc_canonical");
    let outcomes = runner::run_canonical_rows(&corpus, &manifest, &out_dir);

    let mut red = Vec::new();
    if outcomes.len() != canonical.len() {
        println!(
            "ROW canonical-set runner length-mismatch:{}-of-{}",
            outcomes.len(),
            canonical.len()
        );
        red.push("length-mismatch".to_string());
    }
    for (row, outcome) in canonical.iter().zip(outcomes.iter()) {
        if !outcome.ok {
            println!(
                "ROW {} runner failed:{}",
                row.id,
                sanitize(outcome.error.as_deref().unwrap_or("no error"))
            );
            red.push(row.id.clone());
            continue;
        }
        match runner::compare_against_reference(&corpus, row, outcome) {
            Ok(_) => println!("ROW {} runner ok", row.id),
            Err(error) => {
                println!(
                    "ROW {} reference mismatch:{}",
                    row.id,
                    sanitize(&error.to_string())
                );
                red.push(row.id.clone());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&out_dir);
    assert!(
        red.is_empty(),
        "canonical rows failed end to end or against their recorded reference: {red:?}"
    );
}

// ---------------------------------------------------------------------------
// Former pb_parity::monocoque_row_lifts_green
// ---------------------------------------------------------------------------

#[test]
#[ignore = "row census: post-merge job"]
fn census_pb_parity_monocoque() {
    use compat::manifest;
    use compat::skips;

    let corpus = corpus_ttc_dir();
    let manifest = manifest::load_manifest(&corpus).expect("the corpus manifest must load");
    let skips = skips::load_skips(&corpus, &manifest).expect("the skips file must validate");

    let in_lifted_set = skips
        .rows
        .iter()
        .any(|skip| skip.id == "f1/monocoque" && skip.note.contains("PB-011 LIFT EVIDENCE"));
    if !in_lifted_set {
        println!("ROW f1/monocoque skips not-in-lifted-set");
        panic!("the monocoque row must be in the PB-011 lifted set");
    }

    let row = manifest
        .rows
        .iter()
        .find(|row| row.id == "f1/monocoque")
        .unwrap_or_else(|| panic!("the monocoque row must be enrolled on the manifest"));
    let out_dir = scratch_dir("monocoque_lift");
    std::fs::create_dir_all(&out_dir).expect("create the census scratch dir");
    let stl_path = out_dir.join("f1__monocoque.stl");
    let record = match try_default_door(&corpus, row, &stl_path) {
        Ok(record) => record,
        Err(error) => {
            println!("ROW f1/monocoque door failed:{}", sanitize(&error));
            let _ = std::fs::remove_dir_all(&out_dir);
            panic!("the monocoque door run failed: {error}");
        }
    };
    if record["ok"] != serde_json::json!(true) {
        println!("ROW f1/monocoque door {}", refusal_outcome(&record));
        let _ = std::fs::remove_dir_all(&out_dir);
        panic!("the monocoque door run is not green: {record}");
    }
    match check_record_against_reference(&corpus, row, &record) {
        Ok(()) => println!("ROW f1/monocoque reference ok"),
        Err(error) => {
            println!("ROW f1/monocoque reference mismatch:{}", sanitize(&error));
            let _ = std::fs::remove_dir_all(&out_dir);
            panic!("the monocoque facts differ from the recorded reference: {error}");
        }
    }
    let _ = std::fs::remove_dir_all(&out_dir);
}

/// Reads a staged row's recorded reference and compares a green door record's
/// facts within the recorded tolerances. Returns `Err` instead of panicking so
/// the census can print the row first.
fn check_record_against_reference(
    corpus: &Path,
    row: &compat::manifest::ManifestRow,
    record: &serde_json::Value,
) -> Result<(), String> {
    let name = row.id.rsplit('/').next().unwrap_or(&row.id);
    let path = corpus.join("reference").join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("no recorded reference {}: {e}", path.display()))?;
    let reference: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("invalid reference: {e}"))?;
    let expected = reference
        .get("facts")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "reference carries no facts".to_string())?;
    let tolerances = reference
        .get("tolerances")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "reference carries no tolerances".to_string())?;
    let facts = record
        .get("facts")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "the door record carries no facts".to_string())?;

    let got_solids = facts
        .get("solid_count")
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| "door solid_count is missing".to_string())?;
    let want_solids = expected
        .get("solid_count")
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| "reference solid_count is missing".to_string())?;
    if got_solids != want_solids {
        return Err(format!(
            "solid_count {got_solids} != recorded {want_solids}"
        ));
    }

    let got_volume = facts
        .get("volume")
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| "door volume is missing".to_string())?;
    let want_volume = expected
        .get("volume")
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| "reference volume is missing".to_string())?;
    let volume_rel = tolerances
        .get("volume_rel")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let volume_abs = tolerances
        .get("volume_abs")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let volume_ok = if want_volume == 0.0 {
        (got_volume - want_volume).abs() <= volume_abs
    } else {
        ((got_volume - want_volume) / want_volume).abs() <= volume_rel
    };
    if !volume_ok {
        return Err(format!(
            "volume {got_volume} != recorded {want_volume} within tolerance"
        ));
    }

    let bbox_abs = tolerances
        .get("bbox_abs")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let got_bbox = facts
        .get("bbox")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "door bbox is missing".to_string())?;
    let want_bbox = expected
        .get("bbox")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "reference bbox is missing".to_string())?;
    for corner in 0..2 {
        for axis in 0..3 {
            let got = got_bbox
                .get(corner)
                .and_then(serde_json::Value::as_array)
                .and_then(|row| row.get(axis))
                .and_then(serde_json::Value::as_f64)
                .ok_or_else(|| "door bbox coordinate is missing".to_string())?;
            let want = want_bbox
                .get(corner)
                .and_then(serde_json::Value::as_array)
                .and_then(|row| row.get(axis))
                .and_then(serde_json::Value::as_f64)
                .ok_or_else(|| "reference bbox coordinate is missing".to_string())?;
            if (got - want).abs() > bbox_abs {
                return Err(format!(
                    "bbox corner {corner} axis {axis} = {got} != recorded {want} within tolerance"
                ));
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Former planar_region_boolean::mixed_mode_region_records_sequential_fold
// ---------------------------------------------------------------------------

#[test]
#[ignore = "row census: post-merge job"]
fn census_planar_region_mixed_mode() {
    const PREAMBLE: &str = r#"
import json, math, os, sys, tempfile
sys.path.insert(0, sys.argv[1])
import truck123d
import door
door._T123D = truck123d
bd = door._build_truck_module()
"#;
    let script = String::from(PREAMBLE)
        + r#"
region = (bd.Circle(5.0) - (bd.Pos(4.0, 0.0, 0.0) * bd.Circle(3.0))) + (bd.Pos(-3.0, 0.0, 0.0) * bd.Circle(3.0))
node = region._with_amount(3.0, False)._node()
outer = node["boolean"]
inner = outer["a"]["boolean"]
out = {
    "recorded": True,
    "outer_mode": outer["mode"],
    "inner_mode": inner["mode"],
    "outer_a_is_boolean": "boolean" in outer["a"],
    "leaf_kinds": [
        inner["a"]["part"]["solid"]["kind"],
        inner["b"]["part"]["solid"]["kind"],
        outer["b"]["part"]["solid"]["kind"],
    ],
}
try:
    step = bd.Circle(5.0) - (bd.Pos(4.0, 0.0, 0.0) * bd.Circle(3.0))
    step_part = bd.extrude(step, 3.0)
    step_facts = json.loads(truck123d.bd_facts(json.dumps(step_part._node())))
    out["step_accepted"] = True
    out["step_bracket"] = step_facts["volume_bracket"]
except truck123d.Refused as exc:
    out["step_accepted"] = False
    out["step_code"] = exc.refusal_code
try:
    part = bd.extrude(region, 3.0)
    facts = json.loads(truck123d.bd_facts(json.dumps(part._node())))
    out["accepted"] = True
    out["bracket"] = facts["volume_bracket"]
except truck123d.Refused as exc:
    out["accepted"] = False
    out["code"] = exc.refusal_code
    out["carrier"] = getattr(exc, "carrier", None)
    out["verb"] = getattr(exc, "verb", None)
print(json.dumps(out))
"#;
    let stdout = run_python(&script, &[corpus_ttc_dir().to_str().expect("ttc path")]);
    let record: serde_json::Value =
        serde_json::from_str(stdout.trim()).expect("mixed-mode census json");

    let recorded = record["recorded"] == serde_json::json!(true);
    let record_shape = recorded
        && record["outer_mode"] == "union"
        && record["inner_mode"] == "subtract"
        && record["outer_a_is_boolean"] == serde_json::json!(true)
        && record["leaf_kinds"]
            == serde_json::json!(["section_prism", "section_prism", "section_prism"])
        && record["step_accepted"] == serde_json::json!(true);
    let verdict = if record["accepted"] == serde_json::json!(true) {
        record["bracket"].as_array().is_some_and(|bracket| {
            match (bracket.first(), bracket.get(1)) {
                (Some(lo), Some(hi)) => match (lo.as_f64(), hi.as_f64()) {
                    (Some(lo), Some(hi)) => lo <= hi,
                    _ => false,
                },
                _ => false,
            }
        })
    } else {
        record["code"] == "E_UNSUPPORTED_ENVELOPE"
            && record["carrier"] == "region_boolean"
            && record["verb"] == "extrude"
    };
    let ok = record_shape && verdict;
    let stage = if !recorded {
        "door"
    } else if !record_shape {
        "record"
    } else {
        "kernel"
    };
    let outcome = if ok {
        "ok".to_string()
    } else {
        format!("failed:recorded={recorded},record_shape={record_shape},verdict={verdict}")
    };
    println!("ROW mixed_mode_region {stage} {outcome}");
    assert!(ok, "the mixed-mode region census is red: {record}");
}

// ---------------------------------------------------------------------------
// Former refusal_metadata::census_row_refusals_marshal_with_their_codes
// ---------------------------------------------------------------------------

#[test]
#[ignore = "row census: post-merge job"]
fn census_refusal_metadata_rows() {
    let airbox = run_truck_door("f1", "lib.engine_cover", "build_airbox", "[]");
    let airbox_ok = airbox["schema"] == "ttc_door_run.v2"
        && airbox["ok"] == serde_json::json!(false)
        && airbox["error"]["kind"] == "Refused"
        && airbox["error"]["refusal_code"] == "E_UNSUPPORTED_ENVELOPE"
        && airbox["error"]["typed"] == serde_json::json!(true)
        && airbox["error"]["payload"]
            == serde_json::json!({
                "case": "unsupported_envelope",
                "envelope": "non_canonical_carrier",
            });
    println!(
        "ROW airbox door {}",
        refusal_row_outcome(&airbox, airbox_ok)
    );

    let brakes = run_truck_door("hypercar", "lib.brakes", "build", "[]");
    let brakes_ok = brakes["schema"] == "ttc_door_run.v2"
        && brakes["error"]["kind"] == "Refused"
        && brakes["error"]["refusal_code"] == "E_UNSUPPORTED_ENVELOPE"
        && brakes["error"]["verb"] == "cut"
        && brakes["error"]["carrier"] == "face_boolean"
        && brakes["error"]["phase"] == "admission";
    println!(
        "ROW brakes door {}",
        refusal_row_outcome(&brakes, brakes_ok)
    );

    let corner = run_truck_door("f1", "lib.wheels", "build_corner", "[\"fl\"]");
    let corner_ok = corner["schema"] == "ttc_door_run.v2"
        && corner["error"]["kind"] == "Refused"
        && corner["error"]["refusal_code"] == "E_UNSUPPORTED_ENVELOPE"
        && corner["error"]["typed"] == serde_json::json!(true);
    println!(
        "ROW corner_fl door {}",
        refusal_row_outcome(&corner, corner_ok)
    );

    let red: Vec<&str> = [
        ("airbox", airbox_ok),
        ("brakes", brakes_ok),
        ("corner_fl", corner_ok),
    ]
    .into_iter()
    .filter_map(|(id, ok)| (!ok).then_some(id))
    .collect();
    assert!(
        red.is_empty(),
        "census-row refusals did not marshal with their codes: {red:?}"
    );
}

fn refusal_row_outcome(record: &serde_json::Value, ok: bool) -> String {
    if ok {
        "ok".to_string()
    } else {
        format!(
            "failed:kind={},code={}",
            record["error"]["kind"].as_str().unwrap_or("unknown"),
            record["error"]["refusal_code"]
                .as_str()
                .unwrap_or("unknown")
        )
    }
}

// ---------------------------------------------------------------------------
// Full-set census: data_row_attributes::claimed_rows_progress_past_the_data_row_attributes
// ---------------------------------------------------------------------------

#[test]
#[ignore = "row census: post-merge job"]
fn census_data_row_attributes_full_set() {
    let mut red = Vec::new();

    let details = run_truck_door("hypercar", "lib.details", "build", "[]");
    let details_ok =
        details["ok"] == serde_json::json!(false) && details["error"]["kind"] == "Refused";
    println!(
        "ROW hypercar/details door {}",
        data_row_outcome(&details, details_ok)
    );
    if !details_ok {
        red.push("hypercar/details");
    }

    let front = run_truck_door("hypercar", "lib.suspension_front", "build", "[]");
    let front_ok = front["ok"] == serde_json::json!(false)
        && front["error"]["message"] != "'Plane' object has no attribute 'origin'";
    println!(
        "ROW hypercar/suspension_front door {}",
        data_row_outcome(&front, front_ok)
    );
    if !front_ok {
        red.push("hypercar/suspension_front");
    }

    let rear = run_truck_door("hypercar", "lib.suspension_rear", "build", "[]");
    let rear_ok = rear["ok"] == serde_json::json!(false)
        && rear["error"]["message"] != "'Edge' object has no attribute 'edge'";
    println!(
        "ROW hypercar/suspension_rear door {}",
        data_row_outcome(&rear, rear_ok)
    );
    if !rear_ok {
        red.push("hypercar/suspension_rear");
    }

    let lighting = run_truck_door("hypercar", "lib.lighting", "build", "[]");
    let lighting_ok = lighting["ok"] == serde_json::json!(false)
        && lighting["error"]["message"] != "'Face' object has no attribute 'faces'";
    println!(
        "ROW hypercar/lighting door {}",
        data_row_outcome(&lighting, lighting_ok)
    );
    if !lighting_ok {
        red.push("hypercar/lighting");
    }

    assert!(
        red.is_empty(),
        "claimed rows did not progress past the data-row attributes: {red:?}"
    );
}

#[test]
#[ignore = "row census: post-merge job"]
fn census_surface_residue_owning_rows_full_set() {
    // The full owning-row set of
    // `surface_residue::hypercar_owning_rows_progress_past_the_residue_to_typed_verdicts`
    // (the default suite keeps a representative subset).
    let mut red = Vec::new();
    for module in [
        "lib.wheels",
        "lib.chassis",
        "lib.suspension_front",
        "lib.brakes",
    ] {
        let record = run_truck_door("hypercar", module, "build", "[]");
        let message = record["error"]["message"].as_str().unwrap_or("");
        let ok = record["ok"] == serde_json::json!(false)
            && record["error"]["kind"] == "Refused"
            && record["error"]["typed"] == serde_json::json!(true)
            && !message.contains("Pos expects a position")
            && !message.contains("has no attribute")
            && !message.contains("takes no arguments");
        println!(
            "ROW hypercar/{} door {}",
            module.trim_start_matches("lib."),
            data_row_outcome(&record, ok)
        );
        if !ok {
            red.push(module);
        }
    }
    assert!(
        red.is_empty(),
        "owning rows did not progress past the surface residue: {red:?}"
    );
}

fn data_row_outcome(record: &serde_json::Value, ok: bool) -> String {
    if ok {
        "ok".to_string()
    } else {
        format!(
            "failed:kind={},message={}",
            record["error"]["kind"].as_str().unwrap_or("unknown"),
            sanitize(record["error"]["message"].as_str().unwrap_or("unknown"))
        )
    }
}

// ---------------------------------------------------------------------------
// Full-set census: realize_oracle::oracle_certifies_the_analytic_trees_and_counts_the_rest
// ---------------------------------------------------------------------------

/// The certification band: a sample within this distance of a leaf boundary is
/// not asserted.
const DELTA: f64 = 1.0e-6; // H-3

fn part(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
        },
        placement: None,
    }
}

fn sphere(radius: f64, x: f64, y: f64, z: f64) -> TreeNode {
    part(SolidSpec::Sphere { radius }, x, y, z)
}

fn boxed(length: f64, width: f64, height: f64, x: f64, y: f64, z: f64) -> TreeNode {
    part(
        SolidSpec::Box {
            length,
            width,
            height,
        },
        x,
        y,
        z,
    )
}

fn cylinder(radius: f64, height: f64, x: f64, y: f64, z: f64) -> TreeNode {
    part(
        SolidSpec::Cylinder {
            radius,
            height,
            axis: "z".to_string(),
        },
        x,
        y,
        z,
    )
}

fn ref_solid(solid: &SolidSpec, q: [f64; 3]) -> bool {
    let [x, y, z] = q;
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => x.abs() <= length / 2.0 && y.abs() <= width / 2.0 && z.abs() <= height / 2.0,
        SolidSpec::Sphere { radius } => x * x + y * y + z * z <= radius * radius,
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => match axis.as_str() {
            "z" => x * x + y * y <= radius * radius && z.abs() <= height / 2.0,
            "x" => y * y + z * z <= radius * radius && x.abs() <= height / 2.0,
            "y" => x * x + z * z <= radius * radius && y.abs() <= height / 2.0,
            _ => false,
        },
        _ => false,
    }
}

fn ref_inside(tree: &TreeNode, p: [f64; 3]) -> bool {
    match tree {
        TreeNode::Part { part } => {
            let q = [p[0] - part.x, p[1] - part.y, p[2] - part.z];
            ref_solid(&part.solid, q)
        }
        TreeNode::Boolean { boolean, .. } => {
            let a = ref_inside(&boolean.a, p);
            let b = ref_inside(&boolean.b, p);
            match boolean.mode {
                ModeValue::Add => a || b,
                ModeValue::Intersect => a && b,
                ModeValue::Subtract => a && !b,
            }
        }
        TreeNode::Group { group, .. } => group.iter().any(|child| ref_inside(child, p)),
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => false,
    }
}

fn leaf_half(solid: &SolidSpec) -> Option<[f64; 3]> {
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => Some([length / 2.0, width / 2.0, height / 2.0]),
        SolidSpec::Sphere { radius } => Some([*radius; 3]),
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => match axis.as_str() {
            "z" => Some([*radius, *radius, height / 2.0]),
            "x" => Some([height / 2.0, *radius, *radius]),
            "y" => Some([*radius, height / 2.0, *radius]),
            _ => None,
        },
        _ => None,
    }
}

fn bound(tree: &TreeNode) -> [[f64; 3]; 2] {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    collect_bound(tree, &mut min, &mut max);
    if min[0].is_finite() {
        [min, max]
    } else {
        [[0.0; 3], [0.0; 3]]
    }
}

fn collect_bound(tree: &TreeNode, min: &mut [f64; 3], max: &mut [f64; 3]) {
    match tree {
        TreeNode::Part { part } => {
            if let Some(half) = leaf_half(&part.solid) {
                let center = [part.x, part.y, part.z];
                for (axis, low, high) in [
                    (0usize, center[0] - half[0], center[0] + half[0]),
                    (1, center[1] - half[1], center[1] + half[1]),
                    (2, center[2] - half[2], center[2] + half[2]),
                ] {
                    min[axis] = min[axis].min(low);
                    max[axis] = max[axis].max(high);
                }
            }
        }
        TreeNode::Boolean { boolean, .. } => {
            collect_bound(&boolean.a, min, max);
            collect_bound(&boolean.b, min, max);
        }
        TreeNode::Group { group, .. } => {
            for child in group {
                collect_bound(child, min, max);
            }
        }
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => {}
    }
}

fn tree_clearance(tree: &TreeNode, p: [f64; 3]) -> f64 {
    match tree {
        TreeNode::Part { part } => {
            let q = [p[0] - part.x, p[1] - part.y, p[2] - part.z];
            leaf_clearance(&part.solid, q)
        }
        TreeNode::Boolean { boolean, .. } => {
            tree_clearance(&boolean.a, p).min(tree_clearance(&boolean.b, p))
        }
        TreeNode::Group { group, .. } => group
            .iter()
            .map(|child| tree_clearance(child, p))
            .fold(f64::INFINITY, f64::min),
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => 0.0,
    }
}

fn leaf_clearance(solid: &SolidSpec, q: [f64; 3]) -> f64 {
    let [x, y, z] = q;
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => {
            let half = [length / 2.0, width / 2.0, height / 2.0];
            let d = [x.abs() - half[0], y.abs() - half[1], z.abs() - half[2]];
            let outside =
                (d[0].max(0.0).powi(2) + d[1].max(0.0).powi(2) + d[2].max(0.0).powi(2)).sqrt();
            let inside = d[0].max(d[1]).max(d[2]).min(0.0);
            (outside + inside).abs()
        }
        SolidSpec::Sphere { radius } => ((x * x + y * y + z * z).sqrt() - radius).abs(),
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => {
            let (radial, axial) = match axis.as_str() {
                "z" => ((x * x + y * y).sqrt(), z),
                "x" => ((y * y + z * z).sqrt(), x),
                "y" => ((x * x + z * z).sqrt(), y),
                _ => return 0.0,
            };
            let d_side = radial - radius;
            let d_cap = axial.abs() - height / 2.0;
            let outside = (d_side.max(0.0).powi(2) + d_cap.max(0.0).powi(2)).sqrt();
            let inside = d_side.max(d_cap).min(0.0);
            (outside + inside).abs()
        }
        _ => 0.0,
    }
}

fn grid_points(bound: [[f64; 3]; 2]) -> Vec<[f64; 3]> {
    const N: usize = 6;
    let mut points = Vec::new();
    for i in 0..=N {
        for j in 0..=N {
            for k in 0..=N {
                let t = |index: usize| index as f64 / N as f64;
                points.push([
                    bound[0][0] + (bound[1][0] - bound[0][0]) * t(i),
                    bound[0][1] + (bound[1][1] - bound[0][1]) * t(j),
                    bound[0][2] + (bound[1][2] - bound[0][2]) * t(k),
                ]);
            }
        }
    }
    points
}

fn boundary_points(tree: &TreeNode) -> Vec<[f64; 3]> {
    let mut points = Vec::new();
    collect_boundary(tree, &mut points);
    points
}

fn collect_boundary(tree: &TreeNode, out: &mut Vec<[f64; 3]>) {
    match tree {
        TreeNode::Part { part } => {
            let center = [part.x, part.y, part.z];
            let mut push = |offset: [f64; 3]| {
                out.push([
                    center[0] + offset[0],
                    center[1] + offset[1],
                    center[2] + offset[2],
                ]);
            };
            let eps = DELTA / 2.0;
            match &part.solid {
                SolidSpec::Box {
                    length,
                    width,
                    height,
                } => {
                    let half = [length / 2.0, width / 2.0, height / 2.0];
                    for axis in [0usize, 1, 2] {
                        for sign in [-1.0, 1.0] {
                            let mut inner = [0.0; 3];
                            let mut outer = [0.0; 3];
                            inner[axis] = sign * (half[axis] - eps);
                            outer[axis] = sign * (half[axis] + eps);
                            push(inner);
                            push(outer);
                        }
                    }
                }
                SolidSpec::Sphere { radius } => {
                    for axis in [0usize, 1, 2] {
                        for sign in [-1.0, 1.0] {
                            let mut inner = [0.0; 3];
                            let mut outer = [0.0; 3];
                            inner[axis] = sign * (radius - eps);
                            outer[axis] = sign * (radius + eps);
                            push(inner);
                            push(outer);
                        }
                    }
                }
                SolidSpec::Cylinder {
                    radius,
                    height,
                    axis,
                } => {
                    let radial_axis = match axis.as_str() {
                        "z" => 0,
                        "x" => 1,
                        _ => 2,
                    };
                    let axial_axis = match axis.as_str() {
                        "z" => 2,
                        "x" => 0,
                        _ => 1,
                    };
                    for sign in [-1.0, 1.0] {
                        let mut inner = [0.0; 3];
                        let mut outer = [0.0; 3];
                        inner[radial_axis] = sign * (radius - eps);
                        outer[radial_axis] = sign * (radius + eps);
                        push(inner);
                        push(outer);
                        let mut cap_in = [0.0; 3];
                        let mut cap_out = [0.0; 3];
                        cap_in[axial_axis] = sign * (height / 2.0 - eps);
                        cap_out[axial_axis] = sign * (height / 2.0 + eps);
                        push(cap_in);
                        push(cap_out);
                    }
                }
                _ => {}
            }
        }
        TreeNode::Boolean { boolean, .. } => {
            collect_boundary(&boolean.a, out);
            collect_boundary(&boolean.b, out);
        }
        TreeNode::Group { group, .. } => {
            for child in group {
                collect_boundary(child, out);
            }
        }
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => {}
    }
}

fn realize_path(csg: &Csg) -> Option<Realized> {
    let first = realize_csg(csg);
    let second = realize_csg(csg);
    assert_eq!(
        first, second,
        "the realize entry must answer deterministically (its memo is content-addressed)"
    );
    match first {
        Ok(realized) => {
            assert!(
                realized.assembled().is_some(),
                "a constructed analytic row must carry its assembled boundary"
            );
            Some(realized)
        }
        Err(refusal) => {
            assert!(
                matches!(refusal.backing(), Backing::NotBuilt | Backing::Inconclusive),
                "an analytic row refuses typed, never with an unbacked failure: {refusal:?}"
            );
            assert!(
                STAGES.iter().any(|stage| *stage == refusal.stage()),
                "the refusal names a stage of the realize map: {refusal:?}"
            );
            None
        }
    }
}

fn run_oracle(tree: &TreeNode) -> (usize, usize) {
    let csg = normalize_tree(tree).expect("an analytic tree normalizes");
    let _ = realize_path(&csg);
    let mut samples = grid_points(bound(tree));
    samples.extend(boundary_points(tree));

    let mut certified = 0usize;
    let mut uncertified = 0usize;
    for p in samples {
        if tree_clearance(tree, p) > DELTA {
            certified += 1;
            let production = eval(&csg, p).expect("a certified sample evaluates");
            let reference = ref_inside(tree, p);
            assert_eq!(
                production, reference,
                "oracle mismatch at certified sample {p:?}"
            );
            let pre = eval_tree(tree, p).expect("the pre-normalization evaluator agrees");
            assert_eq!(production, pre, "R0 round-trip mismatch at {p:?}");
        } else {
            uncertified += 1;
        }
    }
    (certified, uncertified)
}

fn analytic_trees_full() -> Vec<(&'static str, TreeNode)> {
    vec![
        ("leaf_sphere", sphere(1.0, 0.0, 0.0, 0.0)),
        ("leaf_box", boxed(2.0, 2.0, 2.0, 0.0, 0.0, 0.0)),
        ("leaf_cylinder", cylinder(1.0, 3.0, 0.0, 0.0, 0.0)),
        (
            "add_spheres",
            boolean(
                ModeValue::Add,
                sphere(1.0, -0.5, 0.0, 0.0),
                sphere(1.0, 0.5, 0.0, 0.0),
            ),
        ),
        (
            "subtract_box",
            boolean(
                ModeValue::Subtract,
                sphere(1.5, 0.0, 0.0, 0.0),
                boxed(1.0, 1.0, 1.0, 0.0, 0.0, 0.0),
            ),
        ),
        (
            "intersect_spheres",
            boolean(
                ModeValue::Intersect,
                sphere(1.2, 0.0, 0.0, 0.0),
                sphere(1.2, 0.8, 0.0, 0.0),
            ),
        ),
        (
            "add_cylinder_box",
            boolean(
                ModeValue::Add,
                cylinder(0.6, 2.4, 0.0, 0.0, 0.0),
                boxed(0.8, 0.8, 0.8, 0.0, 0.0, 1.4),
            ),
        ),
    ]
}

#[test]
#[ignore = "row census: post-merge job"]
fn census_realize_oracle_full_set() {
    let mut certified = 0usize;
    let mut uncertified = 0usize;
    for (label, tree) in analytic_trees_full() {
        let (c, u) = run_oracle(&tree);
        println!("ROW {label} oracle certified={c}_uncertified={u}");
        certified += c;
        uncertified += u;
    }
    assert!(
        certified > 0,
        "the oracle certified no sample: the fixtures or the bound are degenerate"
    );
    assert!(
        uncertified > 0,
        "the boundary band was never sampled: the delta fixture is inert"
    );
}

// ---------------------------------------------------------------------------
// Helpers.
// ---------------------------------------------------------------------------

/// Collapses whitespace so a printed outcome stays a single whitespace-free
/// token in the `ROW <id> <stage> <outcome>` line.
fn sanitize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join("_")
}
