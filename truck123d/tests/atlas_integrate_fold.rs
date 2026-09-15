//! CT-220-INTEGRATE-FOLD required suite -- the CT-202 interaction graph and
//! the CT-203-scope own-volume memo wired into the MONO-9 multi-solid fold.
//!
//! Build-spec Wave 2 integration. The compound fold dispatches through the
//! certified interaction graph: union decomposes into per-component sub-folds
//! that are summed (a certified-disjoint singleton short-circuits with no
//! Boolean work), intersection of more than one certified-disjoint component
//! returns the empty certificate (zero with a zero-width bracket), and a
//! difference drops the subtractors certified disjoint from its base. A
//! single-component graph (the today-normal case) routes to the exact landed
//! fold path, so the graph is invisible when every operand interacts. The
//! closed-operand own-volume phase is paid once per immutable construction
//! through the memo.
//!
//! The suite runs the compiled native module from a real interpreter exactly
//! as `fuse_fold.rs` / `rg4_boolean_product.rs` do. The per-dispatch stats
//! (`components`, `graph_edges`, `memo_hits`, `memo_refines`) are read from the
//! `bd_facts` JSON's `fold` object; geometry expectations are independent
//! closed forms, never re-derived through the door.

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

fn copy_if_present(from: &Path, name: &str, to: &Path, as_name: &str) {
    let src = from.join(name);
    if src.is_file() {
        let _ = std::fs::copy(&src, to.join(as_name));
    }
}

/// One-time preparation of the native-module staging directory (python
/// subprocesses need `truck123d` importable from a real interpreter).
fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging = std::env::temp_dir().join(format!("truck123d_fold_{}", std::process::id()));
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
            copy_if_present(prefix, dll, &staging, dll);
        }
        if let Some(libunwind) = find_on_path("libunwind.dll") {
            let _ = std::fs::copy(libunwind, staging.join("libunwind.dll"));
        }
        staging
    })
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

/// One placed part row around a solid at `(x, y, z)`.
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

/// One canonical unit box solid.
fn box_solid(length: f64, width: f64, height: f64) -> serde_json::Value {
    serde_json::json!({
        "kind": "box",
        "length": length,
        "width": width,
        "height": height,
    })
}

/// One unit box at `(x, 0.5, 0.5)` whose world span is `[x - 0.5, x + 0.5]` on
/// the first axis. Used only for strictly separated boxes: its `y`/`z` faces
/// sit on the coordinate planes, so a co-located pair would share boundary
/// patches (a tangential contact the fold refuses).
fn unit_box_at(x: f64) -> serde_json::Value {
    part_row(box_solid(1.0, 1.0, 1.0), x, 0.5, 0.5)
}

/// One `size`-cube at `(x, y, z)`.
fn box_at(size: f64, x: f64, y: f64, z: f64) -> serde_json::Value {
    part_row(box_solid(size, size, size), x, y, z)
}

/// One recorded boolean row over two operand nodes.
fn boolean_row(mode: &str, a: serde_json::Value, b: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "boolean": {
            "mode": mode,
            "a": a,
            "b": b,
        }
    })
}

/// One `fuse(base, *tools)` chain as the door records it: a left-associated
/// run of union rows over the recorded operand order.
fn fuse_chain(base: serde_json::Value, tools: &[serde_json::Value]) -> serde_json::Value {
    tools
        .iter()
        .fold(base, |acc, tool| boolean_row("union", acc, tool.clone()))
}

/// One `cut(base, *tools)` chain (left-associated subtract).
fn cut_chain(base: serde_json::Value, tools: &[serde_json::Value]) -> serde_json::Value {
    tools
        .iter()
        .fold(base, |acc, tool| boolean_row("subtract", acc, tool.clone()))
}

/// One `intersect(base, *tools)` chain (left-associated intersect).
fn intersect_chain(base: serde_json::Value, tools: &[serde_json::Value]) -> serde_json::Value {
    tools.iter().fold(base, |acc, tool| {
        boolean_row("intersect", acc, tool.clone())
    })
}

/// The `fold` stats object of one native facts record.
fn fold_stats(facts: &serde_json::Value) -> &serde_json::Value {
    facts
        .get("fold")
        .unwrap_or_else(|| panic!("the fold dispatch must report stats: {facts}"))
}

fn stat_u64(facts: &serde_json::Value, name: &str) -> u64 {
    fold_stats(facts)
        .get(name)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_else(|| panic!("the fold stats must carry {name}: {facts}"))
}

fn volume_of(facts: &serde_json::Value) -> f64 {
    facts["volume"].as_f64().expect("measured volume")
}

// ---------------------------------------------------------------------------
// Test 1: a two-cluster union decomposes, and the per-component sub-folds sum.
// ---------------------------------------------------------------------------

#[test]
fn two_cluster_union_decomposes_and_sums() {
    // Cluster A: a 2-cube with a 1-cube strictly inside it (union 8). Cluster
    // B: the same pair, ten units away (union 8). The two clusters are
    // certified disjoint, so the graph is two components and the fold is the
    // sum of two independent sub-folds: 16, never 17.
    let a0 = box_at(2.0, 1.0, 1.0, 1.0);
    let a1 = box_at(1.0, 1.0, 1.0, 1.0);
    let b0 = box_at(2.0, 11.0, 1.0, 1.0);
    let b1 = box_at(1.0, 11.0, 1.0, 1.0);
    let tree = fuse_chain(a0, &[a1, b0, b1]).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 16.0).abs() < 1.0e-3,
        "the two-cluster union must sum to 16, got {volume}: {facts}"
    );
    assert_eq!(stat_u64(&facts, "components"), 2, "{facts}");
    assert_eq!(stat_u64(&facts, "graph_edges"), 2, "{facts}");
    assert_eq!(
        stat_u64(&facts, "boolean_dispatches"),
        2,
        "each overlapping pair is one sub-fold: {facts}"
    );
}

// ---------------------------------------------------------------------------
// Test 2: an all-disjoint union short-circuits with zero Boolean dispatches.
// ---------------------------------------------------------------------------

#[test]
fn all_disjoint_union_short_circuits() {
    // Three strictly separated unit boxes: every component is a singleton, so
    // the union is the exact sum of the own-volume phase and no Boolean work
    // is dispatched.
    let tree = fuse_chain(unit_box_at(0.5), &[unit_box_at(2.5), unit_box_at(4.5)]).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 3.0).abs() < 1.0e-9,
        "the disjoint union is the exact own-volume sum, got {volume}: {facts}"
    );
    assert_eq!(stat_u64(&facts, "components"), 3, "{facts}");
    assert_eq!(stat_u64(&facts, "graph_edges"), 0, "{facts}");
    assert_eq!(stat_u64(&facts, "boolean_dispatches"), 0, "{facts}");
}

// ---------------------------------------------------------------------------
// Test 3: an intersection of certified-disjoint clusters is empty.
// ---------------------------------------------------------------------------

#[test]
fn disjoint_intersection_returns_the_empty_certificate() {
    // Two overlapping pairs, ten units apart. Their unions are disjoint, so
    // the intersection of all four operands is certified empty: zero with a
    // zero-width bracket, and no Boolean work.
    let tree = intersect_chain(
        unit_box_at(0.5),
        &[unit_box_at(1.0), unit_box_at(10.5), unit_box_at(11.0)],
    )
    .to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert_eq!(
        volume, 0.0,
        "the certified-empty intersection is zero: {facts}"
    );
    let bracket = facts["volume_bracket"]
        .as_array()
        .expect("the fold reports a bracket");
    assert_eq!(bracket[0].as_f64(), Some(0.0), "{facts}");
    assert_eq!(bracket[1].as_f64(), Some(0.0), "{facts}");
    assert_eq!(stat_u64(&facts, "components"), 2, "{facts}");
    assert_eq!(stat_u64(&facts, "boolean_dispatches"), 0, "{facts}");
}

// ---------------------------------------------------------------------------
// Test 4: a difference drops the subtractors certified disjoint from its base.
// ---------------------------------------------------------------------------

#[test]
fn difference_drops_disjoint_subtractors() {
    // A = [0,3]^3 (V = 27); B = [1,2]^3 strictly inside A (V = 1); C = [10,11]^3
    // far from A. C is certified disjoint from the base and dropped, so the
    // result is 27 - 1 = 26 with two graph components.
    let a = part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5);
    let b = box_at(1.0, 1.5, 1.5, 1.5);
    let c = unit_box_at(10.5);
    let tree = cut_chain(a, &[b, c]).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 26.0).abs() < 1.0e-3,
        "the disjoint subtractor must be dropped: 27 - 1 = 26, got {volume}: {facts}"
    );
    assert_eq!(stat_u64(&facts, "components"), 2, "{facts}");
}

// ---------------------------------------------------------------------------
// Test 5: the own-volume memo is reused across repeated constructions.
// ---------------------------------------------------------------------------

#[test]
fn memo_reuses_own_volume_on_repeated_construction() {
    // Two disjoint three-operand folds share the constructions A and B. Every
    // own-volume lookup of A and B after the first is a memo hit, and the
    // repeated group evaluation (aggregate plus per-row breakdown) multiplies
    // the opportunities.
    let a = unit_box_at(0.5);
    let b = unit_box_at(2.5);
    let c = unit_box_at(4.5);
    let d = unit_box_at(6.5);
    let tree = serde_json::json!({
        "group": [
            fuse_chain(a.clone(), &[b.clone(), c]),
            fuse_chain(a, &[b, d]),
        ]
    })
    .to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 6.0).abs() < 1.0e-9,
        "the repeated group is two disjoint unions, got {volume}: {facts}"
    );
    assert!(
        stat_u64(&facts, "memo_hits") >= 1,
        "the own-volume memo must be reused on the repeated construction: {facts}"
    );
    assert!(
        stat_u64(&facts, "memo_refines") <= stat_u64(&facts, "memo_hits"),
        "refines never exceed hits: {facts}"
    );
}

// ---------------------------------------------------------------------------
// Test 6: a single-component fold keeps the landed path (V5 parity).
// ---------------------------------------------------------------------------

#[test]
fn single_component_fold_matches_the_landed_path() {
    // Three concentric nested boxes: every pair interacts, so the graph is one
    // component and the fold routes to the exact landed path. The union is the
    // largest box, V = 27.
    let a = part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5);
    let b = part_row(box_solid(2.0, 2.0, 2.0), 1.5, 1.5, 1.5);
    let c = part_row(box_solid(1.0, 1.0, 1.0), 1.5, 1.5, 1.5);
    let tree = fuse_chain(a, &[b, c]).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 27.0).abs() < 1.0e-3,
        "the nested union is the largest box, got {volume}: {facts}"
    );
    assert_eq!(stat_u64(&facts, "components"), 1, "{facts}");
    assert_eq!(stat_u64(&facts, "boolean_dispatches"), 1, "{facts}");
}
