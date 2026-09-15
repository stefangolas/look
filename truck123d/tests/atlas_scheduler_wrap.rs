//! CT-100-SCHEDULER-WRAP required suite -- the global residual scheduler over
//! the existing certified contact-cover refinement.
//!
//! The packet replaces the per-patch width budget of `certify_boolean_volume`'s
//! phase-3 refinement with the atlas GLOBAL scheduler: one residual per patch
//! seeds a single best-first queue (descending certified bracket width, ascending
//! canonical id) and the loop accepts only when the GLOBAL bracket meets
//! `W <= relative_tolerance * |V(A)|` (Theorems 25/27). Same soundness, better
//! scheduling, and the certificate gains the scheduler observability stats.
//!
//! This suite drives the compiled native module from a real interpreter exactly
//! as `atlas_selector_semantics.rs` / `fuse_fold.rs` do (the crate cdylib is
//! staged as `truck123d.pyd` beside the interpreter runtime DLLs) and asserts:
//!
//!   (a) on the CT-000 fixtures the wrapped funnel's brackets contain the
//!       analytic volumes;
//!   (b) the global-width gate holds on every accepted call;
//!   (c) the greedy order is observed on an instrumented run of the scheduler
//!       contract the wrap is built on (the atlas best-first queue);
//!   (d) the previously-green nested-box and fuse verdicts keep their values.
//!
//! The wrap's own instrumented greedy trace (the certificate's
//! `SchedulerStats.greedy_trace`, surfaced through `bd_facts`) is additionally
//! pinned by the in-crate unit test
//! `bd_bridge::tests::boolean_volume_scheduler_records_greedy_order`, which
//! drives the crossing-boxes fixture that the default EXTREMES-SURVIVE gate
//! refuses at the door.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::{Value, json};

use truck123d::atlas::contract::{Residual, TraceSpanResidual};
use truck123d::atlas::scheduler::{
    AbsoluteWidthGate, Candidate, Gate, ScheduleBudget, Scheduler, VolumeBracket,
};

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
        let staging =
            std::env::temp_dir().join(format!("truck123d_sched_wrap_{}", std::process::id()));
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

/// The typed outcome of one `bd_facts` call on a fixture tree.
enum Outcome {
    /// The funnel returned a sound bracket `[lo, hi]` around `volume`.
    Certified { volume: f64, lo: f64, hi: f64 },
    /// The funnel refused typed, naming the `Refusal` case and envelope code.
    Refused { case: String, envelope: String },
    /// The funnel ran out of budget (`Unresolved`).
    Unresolved { witness: String },
    /// A wrong exception class is the boundary failure, never a refusal.
    Unexpected { class: String },
}

impl Outcome {
    fn describe(&self) -> String {
        match self {
            Outcome::Certified { volume, lo, hi } => {
                format!("certified volume {volume} bracket [{lo}, {hi}]")
            }
            Outcome::Refused { case, envelope } => format!("refused {case}/{envelope}"),
            Outcome::Unresolved { witness } => format!("unresolved {witness}"),
            Outcome::Unexpected { class } => format!("unexpected {class}"),
        }
    }
}

/// The native `bd_facts` outcome of one construction tree JSON.
fn outcome(tree: &Value) -> Outcome {
    let script = r#"
import json, sys
import truck123d
try:
    facts = json.loads(truck123d.bd_facts(sys.argv[1]))
except truck123d.Refused as exc:
    payload = getattr(exc, "payload", {}) or {}
    print(json.dumps({"kind": "refused", "case": payload.get("case"),
                      "envelope": payload.get("envelope")}))
except truck123d.Unresolved as exc:
    payload = getattr(exc, "payload", {}) or {}
    print(json.dumps({"kind": "unresolved", "payload": payload}))
except Exception as exc:  # noqa: BLE001 - a wrong class is the boundary failure
    print(json.dumps({"kind": "unexpected", "class": type(exc).__name__}))
else:
    bracket = facts.get("volume_bracket") or [facts.get("volume"), facts.get("volume")]
    print(json.dumps({"kind": "certified", "volume": facts.get("volume"),
                      "lo": bracket[0], "hi": bracket[1],
                      "scheduler": facts.get("scheduler")}))
"#;
    let stdout = run_python(script, &[&tree.to_string()]);
    let value: Value = serde_json::from_str(stdout.trim()).expect("outcome json");
    match value["kind"].as_str() {
        Some("certified") => Outcome::Certified {
            volume: value["volume"].as_f64().expect("volume"),
            lo: value["lo"].as_f64().expect("bracket lo"),
            hi: value["hi"].as_f64().expect("bracket hi"),
        },
        Some("refused") => Outcome::Refused {
            case: value["case"].as_str().unwrap_or("").to_string(),
            envelope: value["envelope"].as_str().unwrap_or("").to_string(),
        },
        Some("unresolved") => Outcome::Unresolved {
            witness: value["payload"].to_string(),
        },
        other => Outcome::Unexpected {
            class: other.unwrap_or("missing kind").to_string(),
        },
    }
}

/// The default relative band of `BooleanVolumeOptions` (`bd_facts` uses it).
const RELATIVE_TOLERANCE: f64 = 1.0e-4;

/// Asserts the cell certified and that the bracket contains the analytic
/// prediction within the default relative band.
fn assert_certified_contains(tree: &Value, expected: f64, volume_a: f64, cell: &str) {
    match outcome(tree) {
        Outcome::Certified { volume, lo, hi } => {
            let slack = 1.0e-9 * expected.abs().max(1.0);
            assert!(
                lo - slack <= expected && expected <= hi + slack,
                "{cell}: the sound bracket [{lo}, {hi}] must contain the analytic {expected}"
            );
            assert!(
                (volume - expected).abs() <= 1.0e-6 * expected.abs().max(1.0),
                "{cell}: certified volume {volume} must match the analytic {expected}"
            );
            // (b) The global-width gate: every accepted call closes within
            // `relative_tolerance * |V(A)|`.
            let gate = RELATIVE_TOLERANCE * volume_a.abs();
            assert!(
                hi - lo <= gate + 1.0e-9,
                "{cell}: the accepted bracket width {} exceeds the global gate {gate}",
                hi - lo
            );
        }
        other => panic!(
            "{cell}: expected a certified bracket, got {}",
            other.describe()
        ),
    }
}

/// One canonical box solid of the given extents.
fn box_solid(length: f64, width: f64, height: f64) -> Value {
    json!({"kind": "box", "length": length, "width": width, "height": height})
}

/// One canonical z-axis cylinder.
fn cylinder_solid(radius: f64, height: f64) -> Value {
    json!({"kind": "cylinder", "radius": radius, "height": height, "axis": "z"})
}

/// One placed part row around a solid at `(x, y, z)`.
fn part_row(solid: Value, x: f64, y: f64, z: f64) -> Value {
    json!({"part": {"solid": solid, "x": x, "y": y, "z": z, "rz": 0.0}})
}

/// One recorded boolean row over two operand nodes.
fn boolean_row(mode: &str, a: Value, b: Value) -> Value {
    json!({"boolean": {"mode": mode, "a": a, "b": b}})
}

/// A straight spline edge (three collinear defining samples) from `a` to `b`.
fn spline_edge(a: [f64; 3], b: [f64; 3]) -> Value {
    let mid = [
        0.5 * (a[0] + b[0]),
        0.5 * (a[1] + b[1]),
        0.5 * (a[2] + b[2]),
    ];
    json!({"kind": "spline", "points": [a, mid, b]})
}

/// A closed square section loop at station `z` (four straight spline edges).
fn spline_square_loop(z: f64, size: f64) -> Vec<Value> {
    let corners = [
        [0.0, 0.0, z],
        [size, 0.0, z],
        [size, size, z],
        [0.0, size, z],
    ];
    (0..4)
        .map(|i| spline_edge(corners[i], corners[(i + 1) % 4]))
        .collect()
}

/// A two-station straight spline-section loft (the `Swept` carrier class).
fn spline_loft_solid(size: f64, height: f64) -> Value {
    json!({
        "kind": "loft",
        "closed": false,
        "sections": [
            spline_square_loop(0.0, size),
            spline_square_loop(height, size),
        ],
    })
}

// ---------------------------------------------------------------------------
// (a) CT-000 fixtures: the wrapped funnel's brackets contain the analytic
// volumes.
// ---------------------------------------------------------------------------

#[test]
fn nested_boxes_subtract_bracket_contains_26() {
    // A = [0,3]^3 (V = 27), B = [1,2]^3 (V = 1) nested: A \ B = 26.
    let tree = boolean_row(
        "subtract",
        part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5),
        part_row(box_solid(1.0, 1.0, 1.0), 1.5, 1.5, 1.5),
    );
    assert_certified_contains(&tree, 26.0, 27.0, "nested-boxes/subtract");
}

#[test]
fn nested_cylinder_subtract_bracket_contains_analytic() {
    // A = [0,3]^3 (V = 27); B a z-cylinder r = 0.5, h = 1 at A's center
    // (V = pi/4) nested: A \ B = 27 - pi/4.
    let tree = boolean_row(
        "subtract",
        part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5),
        part_row(cylinder_solid(0.5, 1.0), 1.5, 1.5, 1.5),
    );
    assert_certified_contains(
        &tree,
        27.0 - std::f64::consts::FRAC_PI_4,
        27.0,
        "cylinder-inside/subtract",
    );
}

#[test]
fn nested_spline_loft_subtract_bracket_contains_analytic() {
    // A = a 2x2x5 straight spline loft (V = 20); B a 1x1x2 loft strictly
    // inside it (V = 2): A \ B = 18.
    let base = spline_loft_solid(2.0, 5.0);
    let tool = json!({
        "kind": "loft",
        "closed": false,
        "sections": [
            [
                spline_edge([0.5, 0.5, 1.0], [1.5, 0.5, 1.0]),
                spline_edge([1.5, 0.5, 1.0], [1.5, 1.5, 1.0]),
                spline_edge([1.5, 1.5, 1.0], [0.5, 1.5, 1.0]),
                spline_edge([0.5, 1.5, 1.0], [0.5, 0.5, 1.0]),
            ],
            [
                spline_edge([0.5, 0.5, 3.0], [1.5, 0.5, 3.0]),
                spline_edge([1.5, 0.5, 3.0], [1.5, 1.5, 3.0]),
                spline_edge([1.5, 1.5, 3.0], [0.5, 1.5, 3.0]),
                spline_edge([0.5, 1.5, 3.0], [0.5, 0.5, 3.0]),
            ],
        ],
    });
    let tree = boolean_row(
        "subtract",
        part_row(base, 0.0, 0.0, 0.0),
        part_row(tool, 0.0, 0.0, 0.0),
    );
    assert_certified_contains(&tree, 18.0, 20.0, "nested-lofts/subtract");
}

#[test]
fn disjoint_boxes_subtract_answers_the_base() {
    // A = [0,1]^3 (V = 1), B = [2,3]^3 disjoint: A \ B = V(A) = 1.
    let tree = boolean_row(
        "subtract",
        part_row(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5),
        part_row(box_solid(1.0, 1.0, 1.0), 2.5, 2.5, 2.5),
    );
    assert_certified_contains(&tree, 1.0, 1.0, "disjoint/subtract");
}

// ---------------------------------------------------------------------------
// (c) The greedy order is observed on an instrumented run of the best-first
// scheduler contract the wrap is built on: descending certified width, with an
// ascending canonical-id tie-break.
// ---------------------------------------------------------------------------

fn candidate(width: f64, id: u64) -> Candidate {
    Candidate::new(
        Residual::TraceSpan(TraceSpanResidual::new(0.0, width, id, 0)),
        VolumeBracket::new(0.0, 0.0),
    )
}

#[test]
fn greedy_order_is_observed_on_an_instrumented_run() {
    // A gate that never accepts on its own, so the run refines; the trace of
    // popped widths is the greedy refinement order.
    let mut scheduler = Scheduler::new(AbsoluteWidthGate { tau: -1.0 }, ScheduleBudget::new(64));
    scheduler.push(candidate(2.0, 5));
    scheduler.push(candidate(2.0, 3));
    scheduler.push(candidate(1.0, 9));
    scheduler.push(candidate(3.0, 7));

    // Instrumented run: pop every candidate and record `(width, id)`.
    let mut order: Vec<(f64, u64)> = Vec::new();
    while let Some(item) = scheduler.pop() {
        order.push((item.width(), item.canonical_id()));
    }
    assert_eq!(
        order,
        vec![(3.0, 7), (2.0, 3), (2.0, 5), (1.0, 9)],
        "the greedy order must be max-width-first with an ascending-id tie-break"
    );
    // The recorded widths are non-increasing: each step pops the global max.
    for pair in order.windows(2) {
        assert!(
            pair[0].0 >= pair[1].0,
            "greedy popped widths must not increase: {order:?}"
        );
    }
    // A gate that accepts the zero-width candidate terminates immediately.
    let gate = AbsoluteWidthGate { tau: 0.0 };
    assert!(gate.accepts(&candidate(0.0, 1)));
    assert!(!gate.accepts(&candidate(0.5, 1)));
}

// ---------------------------------------------------------------------------
// (d) The previously-green nested-box and fuse verdicts keep their values.
// ---------------------------------------------------------------------------

#[test]
fn previously_green_nested_and_fuse_verdicts_hold() {
    // Nested boxes (the MONO-6 boolean path): A \ B = 26.
    let nested = boolean_row(
        "subtract",
        part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5),
        part_row(box_solid(1.0, 1.0, 1.0), 1.5, 1.5, 1.5),
    );
    match outcome(&nested) {
        Outcome::Certified { volume, .. } => {
            assert!(
                (volume - 26.0).abs() < 1.0e-4,
                "the nested-box verdict must stay 26, got {volume}"
            );
        }
        other => panic!("nested boxes must stay certified, got {}", other.describe()),
    }

    // A three-tool union of boxes (the MONO-9 fold path): A = [0,1]^3,
    // B1 = [2,3]x[0,1]^2, B2 = [4,5]x[0,1]^2, B3 inside B2. Union = 3.
    let fuse = boolean_row(
        "union",
        boolean_row(
            "union",
            boolean_row(
                "union",
                part_row(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5),
                part_row(box_solid(1.0, 1.0, 1.0), 2.5, 0.5, 0.5),
            ),
            part_row(box_solid(1.0, 1.0, 1.0), 4.5, 0.5, 0.5),
        ),
        part_row(box_solid(0.5, 0.5, 0.5), 4.5, 0.5, 0.5),
    );
    match outcome(&fuse) {
        Outcome::Certified { volume, .. } => {
            assert!(
                (volume - 3.0).abs() < 1.0e-4,
                "the three-tool union verdict must stay 3, got {volume}"
            );
        }
        other => panic!("the fuse must stay certified, got {}", other.describe()),
    }

    // A chained subtract (the fold path): A = [0,3]^3, three nested tools:
    // 27 - 1 - 0.125 - 0.125 = 25.75.
    let cut = boolean_row(
        "subtract",
        boolean_row(
            "subtract",
            boolean_row(
                "subtract",
                part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5),
                part_row(box_solid(1.0, 1.0, 1.0), 1.0, 1.0, 1.0),
            ),
            part_row(box_solid(0.5, 0.5, 0.5), 2.25, 2.25, 2.25),
        ),
        part_row(box_solid(0.5, 0.5, 0.5), 2.25, 1.0, 1.0),
    );
    match outcome(&cut) {
        Outcome::Certified { volume, .. } => {
            assert!(
                (volume - 25.75).abs() < 1.0e-4,
                "the chained-subtract verdict must stay 25.75, got {volume}"
            );
        }
        other => panic!("the cut must stay certified, got {}", other.describe()),
    }
}
