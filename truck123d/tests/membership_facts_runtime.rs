//! MEM-2-FACTS-RUNTIME required suite — the structural-hash key and the
//! per-subtree / cross-call memoization of the facts path.
//!
//! The packet's judgement 1 is the invariant: caching changes WHERE a number
//! comes from, never HOW it is computed. This suite checks that directly
//! through the frozen `bd_facts` JSON boundary:
//!
//!   1. `memoized_records_bit_identical_to_cold` — a corpus of constructed
//!      trees is evaluated both through a fresh interpreter per tree (the
//!      memo-cold reference) and through a single warm interpreter (the caches
//!      populated in evaluation order); every stripped record must compare
//!      exactly equal.
//!   2. `warm_order_is_invisible` — populating the caches in a different order
//!      yields the same stripped records.
//!   3. `cache_bounds_hold` — the judgement-4 content-keyed caches stay within
//!      their 64-entry bound across many distinct solves.
//!   4. `content_key_equality_classes` — identical trees share a key (a repeat
//!      reports a memo hit); a one-ulp change to a tool coordinate changes the
//!      key (a repeat reports no hit).
//!
//! The suite runs the compiled native module from a real interpreter exactly
//! as `facts_cache.rs` does (the crate cdylib is staged as `truck123d.pyd`
//! beside the interpreter runtime DLLs).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use truck123d::{FacadeTable, run_facade};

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
        let staging = std::env::temp_dir().join(format!(
            "truck123d_membership_facts_runtime_{}",
            std::process::id()
        ));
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

// ---------------------------------------------------------------------------
// Fixture builders (the kernel-row vocabulary, independent of the door).
// ---------------------------------------------------------------------------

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

fn box_solid(length: f64, width: f64, height: f64) -> serde_json::Value {
    serde_json::json!({
        "kind": "box",
        "length": length,
        "width": width,
        "height": height,
    })
}

fn boolean_row(mode: &str, a: serde_json::Value, b: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "boolean": {
            "mode": mode,
            "a": a,
            "b": b,
        }
    })
}

/// One left-associated `fuse(base, *tools)` chain, exactly as the door records
/// a union run.
fn fuse_chain(base: serde_json::Value, tools: &[serde_json::Value]) -> serde_json::Value {
    tools
        .iter()
        .fold(base, |acc, tool| boolean_row("union", acc, tool.clone()))
}

/// Strips the wall-clock/diagnostic `timing` column from one facts record.
fn strip_timing(value: &serde_json::Value) -> serde_json::Value {
    let mut value = value.clone();
    if let Some(map) = value.as_object_mut() {
        map.remove("timing");
    }
    value
}

/// Strips the cross-call-reusable diagnostic columns (`timing`, `fold`,
/// `scheduler`, `hierarchy`) so two evaluations can be compared on the measured
/// geometry facts alone. These diagnostics are additive observability of the
/// caches themselves; a cross-call reuse legitimately changes them (the landed
/// `own_volume_memo` already does), never a measured fact.
fn strip_diagnostics(value: &serde_json::Value) -> serde_json::Value {
    let mut value = strip_timing(value);
    if let Some(map) = value.as_object_mut() {
        map.remove("fold");
        map.remove("scheduler");
        map.remove("hierarchy");
    }
    value
}

/// The corpus of constructed trees: a mix of parts, groups, admitted
/// depth-1 booleans and growing fuse chains that share subtrees, so the memo
/// is exercised both cold and warm. The depth-1 pairs are the RG-4 fixtures
/// (an inner cut and a disjoint fuse), the admitted canonical boolean rows.
fn corpus() -> Vec<serde_json::Value> {
    let unit = || box_solid(1.0, 1.0, 1.0);
    let a2 = part_row(box_solid(2.0, 2.0, 2.0), 1.0, 1.0, 1.0);
    let b_inside = part_row(unit(), 1.0, 1.0, 1.0);
    let b_far = part_row(unit(), 3.0, 1.0, 1.0);
    let a = part_row(unit(), 0.5, 0.5, 0.5);
    let b = part_row(unit(), 2.5, 0.5, 0.5);
    let c = part_row(unit(), 4.5, 0.5, 0.5);
    let d = part_row(unit(), 6.5, 0.5, 0.5);
    let chain3 = fuse_chain(a.clone(), &[b.clone(), c.clone()]);
    let chain4 = fuse_chain(a.clone(), &[b.clone(), c.clone(), d.clone()]);
    vec![
        a.clone(),
        serde_json::json!({
            "group": [a.clone(), part_row(box_solid(2.0, 2.0, 2.0), 5.0, 0.5, 0.5)]
        }),
        boolean_row("subtract", a2.clone(), b_inside),
        boolean_row("union", a2, b_far),
        chain3.clone(),
        chain4,
        serde_json::json!({
            "group": [chain3, part_row(unit(), 8.5, 0.5, 0.5)]
        }),
    ]
}

// ---------------------------------------------------------------------------
// Native evaluation helpers.
// ---------------------------------------------------------------------------

/// Evaluates `bd_facts` on a sequence of trees in ONE interpreter process (the
/// process-wide caches persist across the calls) and returns the records in
/// evaluation order. A repeated index re-queries the same node.
fn facts_sequence(trees: &[serde_json::Value], order: &[usize]) -> Vec<serde_json::Value> {
    let script = r#"
import json, sys
import truck123d
trees = json.loads(sys.argv[1])
order = json.loads(sys.argv[2])
out = []
for i in order:
    out.append(json.loads(truck123d.bd_facts(json.dumps(trees[i]))))
print(json.dumps(out))
"#;
    let trees_json = serde_json::to_string(trees).expect("trees json");
    let order_json = serde_json::to_string(order).expect("order json");
    let stdout = run_python(script, &[&trees_json, &order_json]);
    serde_json::from_str(stdout.trim()).expect("facts sequence json")
}

/// Evaluates `bd_facts` on ONE tree in a fresh interpreter process, so every
/// process-local cache is cold. This is the memo-cold reference.
fn facts_cold(tree: &serde_json::Value) -> serde_json::Value {
    let script = r#"
import json, sys
import truck123d
print(json.dumps(json.loads(truck123d.bd_facts(sys.argv[1]))))
"#;
    let tree_json = serde_json::to_string(tree).expect("tree json");
    let stdout = run_python(script, &[&tree_json]);
    serde_json::from_str(stdout.trim()).expect("cold facts json")
}

fn timing_u64(record: &serde_json::Value, key: &str) -> u64 {
    record["timing"][key]
        .as_u64()
        .unwrap_or_else(|| panic!("timing.{key} must be a u64: {record}"))
}

fn timing_bool(record: &serde_json::Value, key: &str) -> bool {
    record["timing"][key]
        .as_bool()
        .unwrap_or_else(|| panic!("timing.{key} must be a bool: {record}"))
}

// ---------------------------------------------------------------------------
// Test 1: memoization never changes a record.
// ---------------------------------------------------------------------------

#[test]
fn memoized_records_bit_identical_to_cold() {
    let trees = corpus();
    let count = trees.len();
    // Evaluate every tree once, then every tree again in the same process. The
    // second pass is served from the facts memo and must return the exact same
    // record (diagnostics included).
    let mut order: Vec<usize> = (0..count).collect();
    order.extend(0..count);
    let records = facts_sequence(&trees, &order);
    for index in 0..count {
        assert_eq!(
            strip_timing(&records[index]),
            strip_timing(&records[count + index]),
            "tree {index}: a repeated memoized evaluation must be bit-identical"
        );
    }

    // The measured geometry facts must not depend on cache state: compare each
    // warm record against a fresh-process cold reference on the facts alone.
    for (index, tree) in trees.iter().enumerate() {
        let cold = strip_diagnostics(&facts_cold(tree));
        let warm = strip_diagnostics(&records[index]);
        assert_eq!(
            cold, warm,
            "tree {index}: memoization must not change a measured fact"
        );
    }
}

// ---------------------------------------------------------------------------
// Test 2: the cache population order is invisible.
// ---------------------------------------------------------------------------

#[test]
fn warm_order_is_invisible() {
    let trees = corpus();
    let count = trees.len();
    let forward_order: Vec<usize> = (0..count).collect();
    let mut shuffled_order = forward_order.clone();
    shuffled_order.reverse();

    let forward: Vec<serde_json::Value> = facts_sequence(&trees, &forward_order)
        .iter()
        .map(strip_timing)
        .collect();
    let shuffled: Vec<serde_json::Value> = facts_sequence(&trees, &shuffled_order)
        .iter()
        .map(strip_timing)
        .collect();
    // `facts_sequence` returns records in evaluation order; map both back to
    // node order before comparing.
    let mut forward_node = vec![serde_json::Value::Null; count];
    for (slot, record) in forward.into_iter().enumerate() {
        forward_node[forward_order[slot]] = record;
    }
    let mut shuffled_node = vec![serde_json::Value::Null; count];
    for (slot, record) in shuffled.into_iter().enumerate() {
        shuffled_node[shuffled_order[slot]] = record;
    }
    assert_eq!(
        forward_node, shuffled_node,
        "the cache population order must never reach an output"
    );
}

// ---------------------------------------------------------------------------
// Test 3: the judgement-4 caches stay within their 64-entry bound.
// ---------------------------------------------------------------------------

#[test]
fn cache_bounds_hold() {
    // 80 distinct boolean rows: each is a distinct tool patch set, so the
    // hierarchy/flux caches see more than their 64-entry bound and must clear.
    let mut trees = Vec::with_capacity(80);
    for step in 0..80 {
        let tool = part_row(
            box_solid(1.0, 1.0, 1.0),
            3.0 + (step as f64) * 1.5,
            1.0,
            1.0,
        );
        trees.push(boolean_row(
            "union",
            part_row(box_solid(2.0, 2.0, 2.0), 1.0, 1.0, 1.0),
            tool,
        ));
    }
    let order: Vec<usize> = (0..trees.len()).collect();
    let records = facts_sequence(&trees, &order);
    let mut flux_seen = 0u64;
    for record in &records {
        let hier_entries = timing_u64(record, "hier_cache_entries");
        let flux_entries = timing_u64(record, "flux_cache_entries");
        assert!(
            hier_entries <= 64,
            "hierarchy cache exceeded its bound: {hier_entries}: {record}"
        );
        assert!(
            flux_entries <= 64,
            "flux cache exceeded its bound: {flux_entries}: {record}"
        );
        flux_seen = flux_seen.max(flux_entries);
    }
    assert!(
        flux_seen > 0,
        "the flux cache must be populated by a boolean solve"
    );
}

// ---------------------------------------------------------------------------
// Test 4: content-key equality classes.
// ---------------------------------------------------------------------------

#[test]
fn content_key_equality_classes() {
    let unit = || box_solid(1.0, 1.0, 1.0);
    let base = || part_row(box_solid(2.0, 2.0, 2.0), 1.0, 1.0, 1.0);
    let tree_a = boolean_row("union", base(), part_row(unit(), 3.0, 1.0, 1.0));
    // A one-ulp change to the tool's x coordinate: same shape, distinct key.
    let tool_x = 3.0f64;
    let changed_x = f64::from_bits(tool_x.to_bits() + 1);
    let tree_b = boolean_row("union", base(), part_row(unit(), changed_x, 1.0, 1.0));

    let records = facts_sequence(&[tree_a.clone(), tree_b, tree_a], &[0, 1, 2]);
    assert!(
        !timing_bool(&records[0], "cache_hit"),
        "the first evaluation must populate the memo: {}",
        records[0]
    );
    assert!(
        !timing_bool(&records[1], "cache_hit"),
        "a one-ulp change must change the content key: {}",
        records[1]
    );
    assert!(
        timing_bool(&records[2], "cache_hit"),
        "an identical tree must share the content key: {}",
        records[2]
    );
}

// ---------------------------------------------------------------------------
// MEM-3-FUNNEL-ORDERING: admission before the work budget, and the
// non-convergence early exit.
//
//   5. `unadmitted_carrier_pair_refuses_before_any_work` -- a boolean pair the
//      carrier-class consult refuses (a torus in a swept pair) answers its typed
//      refusal with the box-evaluation work counter at zero: the admission
//      consult runs before any extraction or subdivision work (judgement 1).
//   6. `nonconverging_wide_enclosure_refuses_typed_in_bounded_work` -- a
//      rational patch whose interval quotient `A / W` overflows is the
//      dependency-blowup signature: the de Casteljau enclosure never narrows,
//      so the early exit abandons the branch and the call refuses
//      `nonconvergence` instead of burning the global budget (judgement 2).
//   7. `cockpit_shaped_fixtures_construct_bit_identically` -- a rich
//      constructing fixture (a fuse chain, a canonical boolean and primitive
//      parts) still constructs and stays bit-identical across memoization
//      (judgement 4: no verdict changes for constructing rows).
// ---------------------------------------------------------------------------

/// Runs `bd_facts` on one tree in a fresh interpreter and returns the typed
/// refusal record (`refused`, `case`, `envelope`, `stage`) when it refuses.
fn facts_refusal(tree: &serde_json::Value) -> serde_json::Value {
    let script = r#"
import json, sys
import truck123d
try:
    truck123d.bd_facts(sys.argv[1])
    print(json.dumps({"refused": False}))
except truck123d.Refused as e:
    payload = getattr(e, "payload", {}) or {}
    print(json.dumps({
        "refused": True,
        "case": getattr(e, "case", None),
        "envelope": getattr(e, "envelope", None),
        "stage": payload.get("stage"),
    }))
except Exception as e:
    print(json.dumps({"refused": "other", "error": type(e).__name__ + ": " + str(e)}))
"#;
    let tree_json = serde_json::to_string(tree).expect("tree json");
    let stdout = run_python(script, &[&tree_json]);
    serde_json::from_str(stdout.trim()).expect("refusal json")
}

/// A torus solid row (the carrier the class-level funnel refuses inside a
/// swept pair).
fn torus_solid(major: f64, minor: f64) -> serde_json::Value {
    serde_json::json!({"kind": "torus", "major": major, "minor": minor})
}

/// One square `z = z0` section as four line edges (a valid closed loft
/// section; the class-level refusal never inspects it).
fn square_section(z0: f64) -> serde_json::Value {
    serde_json::json!([
        {"kind": "line", "a": [0.0, 0.0, z0], "b": [1.0, 0.0, z0]},
        {"kind": "line", "a": [1.0, 0.0, z0], "b": [1.0, 1.0, z0]},
        {"kind": "line", "a": [1.0, 1.0, z0], "b": [0.0, 1.0, z0]},
        {"kind": "line", "a": [0.0, 1.0, z0], "b": [0.0, 0.0, z0]},
    ])
}

/// A two-station ruled loft solid (a `Swept`-class carrier).
fn loft_solid() -> serde_json::Value {
    serde_json::json!({
        "kind": "loft",
        "sections": [square_section(0.0), square_section(2.0)],
        "closed": false,
    })
}

/// A rich constructing fixture: a three-part fuse chain, a disjoint canonical
/// subtract, and primitive parts, grouped (the cockpit shape: many parts with
/// nested boolean composition).
fn cockpit_shaped() -> serde_json::Value {
    let unit = || box_solid(1.0, 1.0, 1.0);
    let chain = fuse_chain(
        part_row(unit(), 0.5, 0.5, 0.5),
        &[
            part_row(unit(), 2.5, 0.5, 0.5),
            part_row(unit(), 4.5, 0.5, 0.5),
        ],
    );
    serde_json::json!({
        "group": [
            chain,
            part_row(box_solid(2.0, 2.0, 2.0), 7.0, 0.5, 0.5),
            boolean_row(
                "subtract",
                part_row(box_solid(2.0, 2.0, 2.0), 10.0, 0.5, 0.5),
                part_row(unit(), 10.0, 0.5, 0.5),
            ),
        ]
    })
}

// ---------------------------------------------------------------------------
// Test 5: an unadmitted carrier pair refuses before any box evaluation.
// ---------------------------------------------------------------------------

#[test]
fn unadmitted_carrier_pair_refuses_before_any_work() {
    // A torus base combined with a swept (loft) tool: the carrier-class consult
    // refuses the pair (`ContactReductionDeferred`) before extraction. The
    // refusal detail carries the consult name and the box-evaluation counter.
    let tree = boolean_row(
        "subtract",
        part_row(torus_solid(1.0, 0.3), 0.0, 0.0, 0.0),
        part_row(loft_solid(), 0.0, 0.0, 0.0),
    );
    let refusal = facts_refusal(&tree);
    assert_eq!(
        refusal["refused"],
        serde_json::json!(true),
        "the unadmitted pair must refuse: {refusal}"
    );
    assert_eq!(
        refusal["case"],
        serde_json::json!("unsupported_envelope"),
        "the typed refusal case: {refusal}"
    );
    assert_eq!(
        refusal["envelope"],
        serde_json::json!("contact_reduction_deferred"),
        "the typed envelope case: {refusal}"
    );
    let stage = refusal["stage"].as_str().unwrap_or_default();
    assert!(
        stage.contains("admission_consult"),
        "the refusal must name the admission consult: {refusal}"
    );
    assert!(
        stage.contains("work=0"),
        "the admission consult must run before any box evaluation: {refusal}"
    );
}

// ---------------------------------------------------------------------------
// Test 6: a non-converging wide enclosure refuses typed in bounded work.
// ---------------------------------------------------------------------------

/// One `classify` rational-flux probe row, mirroring `membership_subdivision`.
fn classify(
    patches: Vec<serde_json::Value>,
    point: [f64; 3],
    direction: [f64; 3],
) -> serde_json::Value {
    let table = serde_json::json!({
        "ops": [{
            "op": "rational_flux_probe",
            "kind": "classify",
            "patches": patches,
            "point": point,
            "direction": direction,
        }]
    });
    let table: FacadeTable = serde_json::from_value(table).expect("the probe table deserializes");
    let report = run_facade(&table).expect("the facade report is produced");
    let value = serde_json::to_value(&report).expect("the report serializes");
    value
        .get("rational_flux")
        .cloned()
        .expect("the report carries the rational-flux outcome")
}

/// A rational patch with a wide (universal) enclosure. The pointwise rational
/// controls are finite (`A_ij / W_ij` <= ~1e300), but the interval quotient
/// `max A / min W = 1e300 / 1e-100` overflows to infinity, so the de Casteljau
/// enclosure is the universal interval `(-inf, +inf)` and never narrows -- the
/// dependency-blowup signature the early exit abandons. The control net spans
/// all three axes so the sample point is strictly interior and no retry
/// direction degenerates the ray cap to zero.
fn wide_enclosure_patch() -> serde_json::Value {
    serde_json::json!({
        "numerator": [
            [[1.0e300, 1.0e300, 1.0e300], [1.0e100, 1.0e100, 1.0e100]],
            [[1.0, 1.0, 1.0], [1.0, 1.0, 1.0]],
        ],
        "weights": [
            [1.0, 1.0e-100],
            [1.0, 1.0],
        ],
        "orientation": 1.0,
    })
}

#[test]
fn nonconverging_wide_enclosure_refuses_typed_in_bounded_work() {
    let started = std::time::Instant::now();
    let outcome = classify(
        vec![wide_enclosure_patch()],
        [1.0e150, 1.0e150, 1.0e150],
        [0.3, 0.7, 0.2],
    );
    let elapsed = started.elapsed();
    assert_eq!(
        outcome["verdict"].as_str(),
        Some("indeterminate"),
        "the wide enclosure must not guess a verdict: {outcome}"
    );
    assert_eq!(
        outcome["refusal"].as_str(),
        Some("nonconvergence"),
        "the refusal must name the non-convergence early exit: {outcome}"
    );
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "the early exit must bound the work, took {elapsed:?}"
    );
}

// ---------------------------------------------------------------------------
// Test 7: constructing rows keep their verdicts and bit-identical facts.
// ---------------------------------------------------------------------------

#[test]
fn cockpit_shaped_fixtures_construct_bit_identically() {
    let tree = cockpit_shaped();
    let cold = strip_diagnostics(&facts_cold(&tree));
    let records = facts_sequence(std::slice::from_ref(&tree), &[0, 0]);
    assert!(
        records[0]["solid_count"].as_u64().unwrap_or(0) > 0,
        "the cockpit-shaped fixture must construct: {}",
        records[0]
    );
    assert_eq!(
        strip_diagnostics(&records[0]),
        cold,
        "a constructed fixture must be memo-independent"
    );
    assert_eq!(
        strip_timing(&records[0]),
        strip_timing(&records[1]),
        "a repeated evaluation must be bit-identical"
    );
}
