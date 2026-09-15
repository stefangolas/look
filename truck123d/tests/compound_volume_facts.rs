//! FHC-G15-COMPOUND-VOLUME-FACTS required suite — the certified volume of a
//! group is the interval sum over ALL of its descendant parts.
//!
//! The R4 census found four Falcon-Heavy rows (`vehicle`, `cutaway`,
//! `engine_prototype`, `mvac`) whose `volume` measured `0.0` because the
//! `Facts` path aggregated a group over its immediate child *parts* only: a
//! group whose immediate children are groups summed nothing. This suite pins
//! the widened rule:
//!
//!   1. `flat_group_is_the_sum_of_its_part_volumes` — the pre-packet behavior
//!      for a group whose immediate children are parts is unchanged (the
//!      interval sum of the parts' analytic volumes).
//!   2. `nested_group_recursively_sums_its_descendant_parts` — a group of
//!      groups is the sum of every descendant part, not zero. This is the
//!      case that FAILS on the pre-packet tree.
//!   3. `three_level_nesting_recurses_fully` — the recursion is unbounded in
//!      depth.
//!   4. `mixed_group_sums_parts_and_nested_groups` — a group mixing an
//!      immediate part and a nested group sums both.
//!   5. `empty_group_contributes_a_degenerate_zero` — a group with no
//!      descendant parts contributes the degenerate interval `[0, 0]`; the
//!      empty sum is a legitimate zero, never a refusal.
//!
//! The suite also pins the nested `rows` instrumentation: one row per
//! immediate child, in script order, and a nested group row carries its own
//! recursive aggregate plus its own `rows` sub-list.
//!
//! The suite runs the compiled native module from a real interpreter exactly
//! as `facts_cache.rs` does (the crate cdylib is staged as `truck123d.pyd`
//! beside the interpreter runtime DLLs).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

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

/// One-time preparation of the native-module staging directory: the crate
/// cdylib is copied as `truck123d.pyd` beside the interpreter runtime DLLs.
fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging =
            std::env::temp_dir().join(format!("truck123d_compound_volume_{}", std::process::id()));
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

fn copy_if_present(from: &Path, name: &str, to: &Path, as_name: &str) {
    let src = from.join(name);
    if src.is_file() {
        let _ = std::fs::copy(&src, to.join(as_name));
    }
}

fn copy_from_dir(from: &Path, name: &str, to: &Path) {
    copy_if_present(from, name, to, name);
}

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

/// The native `bd_facts` of one construction tree JSON.
fn native_facts(tree_json: &str) -> serde_json::Value {
    let script = r#"
import json, sys
import truck123d
facts = json.loads(truck123d.bd_facts(sys.argv[1]))
print(json.dumps(facts))
"#;
    let stdout = run_python(script, &[tree_json]);
    serde_json::from_str(stdout.trim()).expect("native facts json")
}

// ---------------------------------------------------------------------------
// Fixture builders (the kernel-row vocabulary, independent of the door).
// ---------------------------------------------------------------------------

/// One placed part row around a solid, at `(x, y, z)`.
fn part_row(solid: serde_json::Value, x: f64, y: f64, z: f64) -> serde_json::Value {
    serde_json::json!({
        "part": {
            "solid": solid,
            "x": x,
            "y": y,
            "z": z,
            "rz": 0.0,
        }
    })
}

/// One canonical `extent^3` box row (analytic volume `extent^3`).
fn box_row(extent: f64, x: f64, y: f64, z: f64) -> serde_json::Value {
    part_row(
        serde_json::json!({
            "kind": "box",
            "length": extent,
            "width": extent,
            "height": extent,
        }),
        x,
        y,
        z,
    )
}

/// One compound/group row over the given children.
fn group(children: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({ "group": children })
}

/// Reads a scalar fact as `f64`.
fn fact_f64(facts: &serde_json::Value, key: &str) -> f64 {
    facts[key]
        .as_f64()
        .unwrap_or_else(|| panic!("fact `{key}` must be an f64: {facts}"))
}

/// Reads the two endpoints of the top-level `volume_bracket`.
fn bracket(facts: &serde_json::Value) -> [f64; 2] {
    let array = facts["volume_bracket"]
        .as_array()
        .unwrap_or_else(|| panic!("volume_bracket must be an array: {facts}"));
    assert_eq!(array.len(), 2, "a bracket has two endpoints: {facts}");
    [
        array[0].as_f64().expect("bracket lo"),
        array[1].as_f64().expect("bracket hi"),
    ]
}

/// Asserts the top-level volume and its degenerate bracket both equal the
/// analytic sum. The H-3 same-line marker records that this is a test-side
/// float comparison against an exact analytic constant.
fn assert_volume(facts: &serde_json::Value, expected: f64) {
    let volume = fact_f64(facts, "volume");
    assert!(
        (volume - expected).abs() <= 1.0e-12 * expected.abs().max(1.0), // H-3 same-line opt-out: exact analytic integer volume
        "volume {volume} must equal the recursive analytic sum {expected}: {facts}"
    );
    let [lo, hi] = bracket(facts);
    assert!(
        (lo - expected).abs() <= 1.0e-12 * expected.abs().max(1.0) // H-3 same-line opt-out: exact analytic integer volume
            && (hi - expected).abs() <= 1.0e-12 * expected.abs().max(1.0), // H-3 same-line opt-out: exact analytic integer volume
        "bracket [{lo}, {hi}] must be the degenerate [{expected}, {expected}]: {facts}"
    );
}

/// The `rows` array of a group facts record.
fn rows(facts: &serde_json::Value) -> &Vec<serde_json::Value> {
    facts["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("a group carries rows: {facts}"))
}

/// The `rows` sub-list of one row record, or `None` for a part row.
fn sub_rows(row: &serde_json::Value) -> Option<&Vec<serde_json::Value>> {
    row.get("rows").and_then(serde_json::Value::as_array)
}

// ---------------------------------------------------------------------------
// Test 1: a flat group of parts sums exactly the parts' analytic volumes.
// ---------------------------------------------------------------------------

#[test]
fn flat_group_is_the_sum_of_its_part_volumes() {
    let tree = group(vec![
        box_row(1.0, 0.0, 0.0, 0.0),
        box_row(2.0, 4.0, 0.0, 0.0),
    ])
    .to_string();

    let facts = native_facts(&tree);
    assert_eq!(facts["solid_count"], serde_json::json!(2));
    // 1^3 + 2^3 = 9.
    assert_volume(&facts, 9.0);

    // The pre-packet flat-group breakdown is unchanged: one row per immediate
    // part, each carrying its own volume, with no nested sub-list.
    let rows = rows(&facts);
    assert_eq!(rows.len(), 2);
    assert!(
        (rows[0]["volume"].as_f64().expect("row volume") - 1.0).abs() <= 1.0e-12, // H-3 same-line opt-out: exact analytic integer volume
        "first part row must be its own volume 1"
    );
    assert!(
        (rows[1]["volume"].as_f64().expect("row volume") - 8.0).abs() <= 1.0e-12, // H-3 same-line opt-out: exact analytic integer volume
        "second part row must be its own volume 8"
    );
    for row in rows {
        assert!(
            sub_rows(row).is_none(),
            "a part row carries no nested rows sub-list: {row}"
        );
    }
}

// ---------------------------------------------------------------------------
// Test 2: a group of groups recursively sums every descendant part.
// ---------------------------------------------------------------------------

#[test]
fn nested_group_recursively_sums_its_descendant_parts() {
    let inner_a = group(vec![
        box_row(1.0, 0.0, 0.0, 0.0),
        box_row(2.0, 4.0, 0.0, 0.0),
    ]);
    let inner_b = group(vec![box_row(3.0, 8.0, 0.0, 0.0)]);
    let tree = group(vec![inner_a, inner_b]).to_string();

    let facts = native_facts(&tree);
    assert_eq!(facts["solid_count"], serde_json::json!(3));
    // 1^3 + 2^3 + 3^3 = 36. Pre-packet this measured 0.0: both immediate
    // children are groups, so the immediate-parts-only aggregate summed
    // nothing.
    assert_volume(&facts, 36.0);

    // The nested structure is exposed: one row per immediate child, each a
    // group row carrying its own recursive aggregate and its own sub-list.
    let rows = rows(&facts);
    assert_eq!(rows.len(), 2, "one row per immediate child");
    assert!(
        (rows[0]["volume"].as_f64().expect("inner_a volume") - 9.0).abs() <= 1.0e-12, // H-3 same-line opt-out: exact analytic integer volume
        "inner_a must aggregate its two parts to 9"
    );
    assert!(
        (rows[1]["volume"].as_f64().expect("inner_b volume") - 27.0).abs() <= 1.0e-12, // H-3 same-line opt-out: exact analytic integer volume
        "inner_b must aggregate its single part to 27"
    );
    let inner_a_rows = sub_rows(&rows[0]).expect("a nested group row carries its own rows");
    let inner_b_rows = sub_rows(&rows[1]).expect("a nested group row carries its own rows");
    assert_eq!(inner_a_rows.len(), 2);
    assert_eq!(inner_b_rows.len(), 1);
    assert_eq!(inner_a_rows[0]["solid_count"], serde_json::json!(1));
    assert_eq!(inner_b_rows[0]["solid_count"], serde_json::json!(1));
}

// ---------------------------------------------------------------------------
// Test 3: the recursion is unbounded in depth.
// ---------------------------------------------------------------------------

#[test]
fn three_level_nesting_recurses_fully() {
    // group[ group[ group[1, 2], 3 ], 4 ] = 1 + 8 + 27 + 64 = 100.
    let level3 = group(vec![
        box_row(1.0, 0.0, 0.0, 0.0),
        box_row(2.0, 4.0, 0.0, 0.0),
    ]);
    let level2 = group(vec![level3, box_row(3.0, 8.0, 0.0, 0.0)]);
    let tree = group(vec![level2, box_row(4.0, 12.0, 0.0, 0.0)]).to_string();

    let facts = native_facts(&tree);
    assert_eq!(facts["solid_count"], serde_json::json!(4));
    assert_volume(&facts, 100.0);

    // The outermost breakdown is still one row per immediate child; the deep
    // structure is carried by the nested sub-lists.
    let rows = rows(&facts);
    assert_eq!(rows.len(), 2);
    assert!(
        (rows[0]["volume"].as_f64().expect("nested volume") - 36.0).abs() <= 1.0e-12, // H-3 same-line opt-out: exact analytic integer volume
        "the three-level group must aggregate to 36"
    );
    let level2_rows = sub_rows(&rows[0]).expect("level2 rows");
    assert_eq!(level2_rows.len(), 2);
    let level3_rows = sub_rows(&level2_rows[0]).expect("level3 rows");
    assert_eq!(level3_rows.len(), 2);
}

// ---------------------------------------------------------------------------
// Test 4: a group mixing an immediate part and a nested group sums both.
// ---------------------------------------------------------------------------

#[test]
fn mixed_group_sums_parts_and_nested_groups() {
    let inner = group(vec![
        box_row(2.0, 4.0, 0.0, 0.0),
        box_row(3.0, 8.0, 0.0, 0.0),
    ]);
    let tree = group(vec![box_row(1.0, 0.0, 0.0, 0.0), inner]).to_string();

    let facts = native_facts(&tree);
    assert_eq!(facts["solid_count"], serde_json::json!(3));
    // 1^3 + 2^3 + 3^3 = 36.
    assert_volume(&facts, 36.0);

    let rows = rows(&facts);
    assert_eq!(rows.len(), 2);
    assert!(
        (rows[0]["volume"].as_f64().expect("part volume") - 1.0).abs() <= 1.0e-12, // H-3 same-line opt-out: exact analytic integer volume
        "the immediate part contributes 1"
    );
    assert!(
        (rows[1]["volume"].as_f64().expect("nested volume") - 35.0).abs() <= 1.0e-12, // H-3 same-line opt-out: exact analytic integer volume
        "the nested group contributes 35"
    );
    assert!(
        sub_rows(&rows[0]).is_none(),
        "the immediate part row has no nested sub-list"
    );
    assert_eq!(
        sub_rows(&rows[1]).expect("nested rows").len(),
        2,
        "the nested group row exposes its own children"
    );
}

// ---------------------------------------------------------------------------
// Test 5: an empty group contributes the degenerate zero, never a refusal.
// ---------------------------------------------------------------------------

#[test]
fn empty_group_contributes_a_degenerate_zero() {
    let tree = group(vec![box_row(1.0, 0.0, 0.0, 0.0), group(Vec::new())]).to_string();

    let facts = native_facts(&tree);
    assert_eq!(facts["solid_count"], serde_json::json!(1));
    // The empty sum is [0, 0]; the top-level aggregate is exactly the part.
    assert_volume(&facts, 1.0);

    let rows = rows(&facts);
    assert_eq!(rows.len(), 2);
    let empty = &rows[1];
    assert_eq!(empty["solid_count"], serde_json::json!(0));
    assert!(
        empty["volume"].as_f64().expect("empty volume").abs() <= 1.0e-12, // H-3 same-line opt-out: exact analytic zero
        "an empty group's volume must be the legitimate zero"
    );
    assert_eq!(
        sub_rows(empty).expect("the empty group still exposes its (empty) rows"),
        &Vec::<serde_json::Value>::new(),
        "an empty group has an empty sub-list"
    );
}
