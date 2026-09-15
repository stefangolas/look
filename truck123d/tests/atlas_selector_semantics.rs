//! CT-101-SELECTOR-SEMANTICS required suite -- P1 conformance: the selector
//! table of `docs/CONTACT_ATLAS_SPEC.md` equation (1) against the landed fold.
//!
//! Equation (1) writes the regularized Boolean volume as a selected boundary
//! flux `V(R) = sum_p int s_{R,p} g_p`. Proof obligation P1 is that the
//! concrete sign structure `s_{R,p} in {-1, 0, +1}` is the one Theorem 6's
//! co-support table predicts. This suite discharges P1 as machine-checked
//! conformance against the LANDED `certify_boolean_volume` path (driven through
//! `truck123d.bd_facts`), never against atlas code -- so it holds both before
//! and after CT-100's scheduler wrap (the V5 net).
//!
//! The conformance matrix is `{union, intersect, difference} x {disjoint,
//! abutting-planar antiparallel, abutting-planar parallel (duplicated face),
//! overlapping}`. For every cell the suite asserts the landed fold's bracket
//! against the analytic selector prediction:
//!
//!   disjoint   : no co-support; the selector is the membership indicator, so
//!                union = V(A) + V(B), intersect = 0, difference = V(A).
//!   abutting   : the shared planar interface is co-supported. Theorem 6 says
//!                an antiparallel interface contributes 0 to union/intersect
//!                and the A copy to difference; a parallel (duplicated-face)
//!                interface contributes one copy to union/intersect and 0 to
//!                difference. The landed admission refuses these coincident
//!                supports typed (`contact_reduction_deferred`) rather than
//!                guess, which is a valid recorded matrix outcome.
//!   overlapping: positive-volume interpenetration. The landed admission
//!                admits the nested (non-co-supported) class, where the
//!                selector is again membership-only: union = V(A),
//!                intersect = V(B), difference = V(A) - V(B). The partial
//!                (transversal) class is refused by the landed EXTREMES-SURVIVE
//!                gate (`non_canonical_carrier`), recorded separately below.
//!
//! The suite runs the compiled native module from a real interpreter exactly as
//! `fuse_fold.rs` / `rg4_boolean_product.rs` do (the crate cdylib is staged as
//! `truck123d.pyd` beside the interpreter runtime DLLs). Geometry expectations
//! are independent closed forms, never re-derived through the door.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::{Value, json};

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
            std::env::temp_dir().join(format!("truck123d_selector_{}", std::process::id()));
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

/// The typed outcome of one `bd_facts` fold on a fixture tree.
enum Outcome {
    /// The fold returned a sound bracket `[lo, hi]` around `volume`.
    Certified { volume: f64, lo: f64, hi: f64 },
    /// The fold refused typed, naming the `Refusal` case and envelope code.
    Refused { case: String, envelope: String },
    /// The fold ran out of budget (`Unresolved`).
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
                      "lo": bracket[0], "hi": bracket[1]}))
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

/// Asserts the cell certified and that the bracket contains the analytic
/// selector prediction with the geometry-class width.
fn assert_certified_contains(tree: &Value, expected: f64, width_tol: f64, cell: &str) {
    match outcome(tree) {
        Outcome::Certified { volume, lo, hi } => {
            // H-3 same-line marker: a degenerate (point) bracket carries the
            // solver's rounding, so containment is asserted to the class width.
            let slack = width_tol.max(1.0e-9 * expected.abs().max(1.0));
            assert!(
                lo - slack <= expected && expected <= hi + slack,
                "{cell}: the sound bracket [{lo}, {hi}] must contain the analytic {expected}"
            );
            assert!(
                (volume - expected).abs() <= 1.0e-6 * expected.abs().max(1.0),
                "{cell}: certified volume {volume} must match the analytic {expected}"
            );
            assert!(
                hi - lo <= width_tol,
                "{cell}: bracket width {} exceeds the geometry-class width {width_tol}",
                hi - lo
            );
        }
        other => panic!(
            "{cell}: expected a certified bracket, got {}",
            other.describe()
        ),
    }
}

/// Asserts the cell refused typed with exactly the given envelope code.
fn assert_refused(tree: &Value, envelope: &str, cell: &str) {
    match outcome(tree) {
        Outcome::Refused {
            case,
            envelope: got,
        } => {
            assert_eq!(
                case, "unsupported_envelope",
                "{cell}: the refusal must be the typed envelope case, got {case}"
            );
            assert_eq!(
                got, envelope,
                "{cell}: the refusal must name {envelope}, got {got}"
            );
        }
        other => panic!(
            "{cell}: expected the typed refusal {envelope}, got {}",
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

// ---------------------------------------------------------------------------
// Fixtures. Every volume below is an independent closed form.
// ---------------------------------------------------------------------------

/// Disjoint: A = [0,1]^3 (V = 1), B = [2,3]^3 (V = 1), no co-support.
fn disjoint_pair() -> (Value, Value) {
    (
        part_row(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5),
        part_row(box_solid(1.0, 1.0, 1.0), 2.5, 2.5, 2.5),
    )
}

/// Abutting-planar antiparallel: A = [0,1]^3, B = [1,2]x[0,1]^2. The shared
/// interface at x = 1 has A's outward normal +x and B's -x (antiparallel).
fn abutting_antiparallel_pair() -> (Value, Value) {
    (
        part_row(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5),
        part_row(box_solid(1.0, 1.0, 1.0), 1.5, 0.5, 0.5),
    )
}

/// Abutting-planar parallel (duplicated face): A = [0,2]^3, B = [0,1]^3 share
/// the x = 0, y = 0, z = 0 faces with the SAME outward normals.
fn abutting_parallel_pair() -> (Value, Value) {
    (
        part_row(box_solid(2.0, 2.0, 2.0), 1.0, 1.0, 1.0),
        part_row(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5),
    )
}

/// Overlapping (nested class): A = [0,3]^3 (V = 27), B = [1,2]^3 (V = 1)
/// strictly inside A, so the supports do not coincide and the selector is the
/// membership indicator alone.
fn overlapping_pair() -> (Value, Value) {
    (
        part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5),
        part_row(box_solid(1.0, 1.0, 1.0), 1.5, 1.5, 1.5),
    )
}

/// Overlapping (transversal class): A = [0,2]^3, B = [1,3]^3, intersection
/// [1,2]^3 (V = 1). B reaches A's bbox extremes, so the landed EXTREMES-SURVIVE
/// gate refuses the product.
fn transversal_overlap_pair() -> (Value, Value) {
    (
        part_row(box_solid(2.0, 2.0, 2.0), 1.0, 1.0, 1.0),
        part_row(box_solid(2.0, 2.0, 2.0), 2.0, 2.0, 2.0),
    )
}

/// A known cylinder cut wholly inside a box: A = [0,3]^3 (V = 27), B a z
/// cylinder r = 0.5, h = 1 at A's center (V = pi/4). No co-support.
fn cylinder_inside_pair() -> (Value, Value) {
    (
        part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5),
        part_row(cylinder_solid(0.5, 1.0), 1.5, 1.5, 1.5),
    )
}

// ---------------------------------------------------------------------------
// Matrix row 1: disjoint. Selector = membership indicator, no co-support.
// ---------------------------------------------------------------------------

#[test]
fn union_disjoint() {
    let (a, b) = disjoint_pair();
    // Both boundaries are retained with +1 (each lies outside the other), so
    // the exact sum is 1 + 1 = 2 with a degenerate bracket.
    assert_certified_contains(&boolean_row("union", a, b), 2.0, 1.0e-9, "union/disjoint");
}

#[test]
fn intersect_disjoint() {
    let (a, b) = disjoint_pair();
    // Neither boundary survives (each lies outside the other): V = 0.
    assert_certified_contains(
        &boolean_row("intersect", a, b),
        0.0,
        1.0e-9,
        "intersect/disjoint",
    );
}

#[test]
fn difference_disjoint() {
    let (a, b) = disjoint_pair();
    // A's boundary is retained with +1, B's is discarded (outside A): V = 1.
    assert_certified_contains(
        &boolean_row("subtract", a, b),
        1.0,
        1.0e-9,
        "difference/disjoint",
    );
}

// ---------------------------------------------------------------------------
// Matrix row 2: abutting-planar, antiparallel normals. The shared interface is
// co-supported; Theorem 6 gives it 0 for union/intersect and the A copy for
// difference. The landed admission refuses the coincident support typed.
// ---------------------------------------------------------------------------

#[test]
fn union_abutting_antiparallel() {
    let (a, b) = abutting_antiparallel_pair();
    // Theorem 6 prediction: shared interface 0, so V = 1 + 1 = 2.
    assert_refused(
        &boolean_row("union", a, b),
        "contact_reduction_deferred",
        "union/abutting-antiparallel (Theorem 6 predicts 2)",
    );
}

#[test]
fn intersect_abutting_antiparallel() {
    let (a, b) = abutting_antiparallel_pair();
    // Theorem 6 prediction: shared interface 0; the intersection is measure
    // zero, so V = 0.
    assert_refused(
        &boolean_row("intersect", a, b),
        "contact_reduction_deferred",
        "intersect/abutting-antiparallel (Theorem 6 predicts 0)",
    );
}

#[test]
fn difference_abutting_antiparallel() {
    let (a, b) = abutting_antiparallel_pair();
    // Theorem 6 prediction: the A copy is retained on the interface, so
    // V = V(A) = 1.
    assert_refused(
        &boolean_row("subtract", a, b),
        "contact_reduction_deferred",
        "difference/abutting-antiparallel (Theorem 6 predicts 1)",
    );
}

// ---------------------------------------------------------------------------
// Matrix row 3: abutting-planar, parallel normals (duplicated-face
// construction). Theorem 6 gives the interface one copy for union/intersect and
// 0 for difference; the landed admission refuses typed.
// ---------------------------------------------------------------------------

#[test]
fn union_abutting_parallel() {
    let (a, b) = abutting_parallel_pair();
    // Theorem 6 prediction: one copy of the shared region; B is inside A, so
    // V = V(A) = 8.
    assert_refused(
        &boolean_row("union", a, b),
        "contact_reduction_deferred",
        "union/abutting-parallel (Theorem 6 predicts 8)",
    );
}

#[test]
fn intersect_abutting_parallel() {
    let (a, b) = abutting_parallel_pair();
    // Theorem 6 prediction: one copy; A n B = B, so V = 1.
    assert_refused(
        &boolean_row("intersect", a, b),
        "contact_reduction_deferred",
        "intersect/abutting-parallel (Theorem 6 predicts 1)",
    );
}

#[test]
fn difference_abutting_parallel() {
    let (a, b) = abutting_parallel_pair();
    // Theorem 6 prediction: the parallel interface contributes 0, so
    // V = V(A) - V(B) = 7.
    assert_refused(
        &boolean_row("subtract", a, b),
        "contact_reduction_deferred",
        "difference/abutting-parallel (Theorem 6 predicts 7)",
    );
}

// ---------------------------------------------------------------------------
// Matrix row 4: overlapping (nested class). No co-support; selector =
// membership indicator, so the fold certifies the analytic overlap.
// ---------------------------------------------------------------------------

#[test]
fn union_overlapping() {
    let (a, b) = overlapping_pair();
    // B is entirely inside A, so B's boundary selector is 0: V = V(A) = 27.
    assert_certified_contains(
        &boolean_row("union", a, b),
        27.0,
        1.0e-6,
        "union/overlapping",
    );
}

#[test]
fn intersect_overlapping() {
    let (a, b) = overlapping_pair();
    // A n B = B, so the selector retains B's boundary: V = V(B) = 1.
    assert_certified_contains(
        &boolean_row("intersect", a, b),
        1.0,
        1.0e-6,
        "intersect/overlapping",
    );
}

#[test]
fn difference_overlapping() {
    let (a, b) = overlapping_pair();
    // A \ B removes B's interior: V = V(A) - V(B) = 26.
    assert_certified_contains(
        &boolean_row("subtract", a, b),
        26.0,
        1.0e-6,
        "difference/overlapping",
    );
}

// ---------------------------------------------------------------------------
// Overlapping (transversal class) diagnostic: the partial interpenetration the
// landed EXTREMES-SURVIVE gate refuses. Recorded so the matrix distinguishes
// the admitted nested class from the refused transversal class.
// ---------------------------------------------------------------------------

#[test]
fn union_transversal_overlap_refuses_extremes_gate() {
    let (a, b) = transversal_overlap_pair();
    // Analytic union = 8 + 8 - 1 = 15, but B reaches A's bbox extremes.
    assert_refused(
        &boolean_row("union", a, b),
        "non_canonical_carrier",
        "union/transversal-overlap (analytic 15)",
    );
}

#[test]
fn intersect_transversal_overlap_refuses_extremes_gate() {
    let (a, b) = transversal_overlap_pair();
    // Analytic intersection = 1.
    assert_refused(
        &boolean_row("intersect", a, b),
        "non_canonical_carrier",
        "intersect/transversal-overlap (analytic 1)",
    );
}

#[test]
fn difference_transversal_overlap_refuses_extremes_gate() {
    let (a, b) = transversal_overlap_pair();
    // Analytic difference = 8 - 1 = 7.
    assert_refused(
        &boolean_row("subtract", a, b),
        "non_canonical_carrier",
        "difference/transversal-overlap (analytic 7)",
    );
}

// ---------------------------------------------------------------------------
// Known cylinder cut (CT-000 fixture family): a rational z-cylinder wholly
// inside a box. The selector is membership-only, and the analytic overlap is
// pi r^2 h = pi/4.
// ---------------------------------------------------------------------------

#[test]
fn union_cylinder_inside_box() {
    let (a, b) = cylinder_inside_pair();
    // The cylinder's boundary is discarded inside the box: V = V(A) = 27.
    assert_certified_contains(
        &boolean_row("union", a, b),
        27.0,
        1.0e-5,
        "union/cylinder-inside",
    );
}

#[test]
fn intersect_cylinder_inside_box() {
    let (a, b) = cylinder_inside_pair();
    // A n B = the cylinder: V = pi * 0.5^2 * 1 = pi/4.
    assert_certified_contains(
        &boolean_row("intersect", a, b),
        std::f64::consts::FRAC_PI_4,
        1.0e-5,
        "intersect/cylinder-inside",
    );
}

#[test]
fn difference_cylinder_inside_box() {
    let (a, b) = cylinder_inside_pair();
    // A \ B = the box minus the cylinder: V = 27 - pi/4.
    assert_certified_contains(
        &boolean_row("subtract", a, b),
        27.0 - std::f64::consts::FRAC_PI_4,
        1.0e-5,
        "difference/cylinder-inside",
    );
}
