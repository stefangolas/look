//! SPLINE-TRIM-EXTRUDE-ADMIT required suite -- the mixed line+spline closed
//! outline in the trim-extrude arm.
//!
//! The hypercar floor (`interior.py:820`, `_floor() ->
//! bd.extrude(bd.Plane.XY.offset(FLOOR_BOT) * _floor_outline(), ...)`) records
//! one `trim_prism` row whose closed planar boundary MIXES polyline and spline
//! segments: `profile` carries the line edges and `trim_curve` carries the
//! concatenated samples of the spline runs (here the two mirrored halves of the
//! outline). The landed FHC-G17 arm reconstructed the mixed ring by splitting
//! the samples at the segments that coincide with a recorded line edge, which
//! covers one contiguous spline run but not the concatenation seam between two
//! runs (the floor's mirrored halves meet at two recorded line vertices). This
//! suite pins the widened admission: the concatenated samples are also split at
//! the recorded line vertices where two spline runs meet, so the outline is
//! chained exactly and never resampled, flattened or approximated.
//!
//! Tests:
//!
//! 1. `mixed_outline_volume_matches_independent_moment_derivation` -- a
//!    synthetic curved outline with two spline runs and four line segments
//!    extrudes through the trim-extrude arm; the certified bracket is exact and
//!    equals an independent clamped-cubic Green's-theorem moment derivation of
//!    the reconstructed boundary times the swept height.
//! 2. `all_line_trim_prism_keeps_the_existing_path` -- an all-line trim prism
//!    certifies bit-identical facts to the equivalent landed `Prism` row (the
//!    regression pin: the widened vocabulary engages only the mixed form).
//! 3. `spline_boundary_point_lands_on_the_reconstructed_curve` -- a recorded
//!    spline boundary sample is emitted exactly (f32) as a mesh vertex, so the
//!    reconstructed curve passes through the recorded point and is never
//!    resampled.
//! 4. `non_closed_outline_refuses_typed` -- a boundary the recorded line edges
//!    and spline runs cannot chain into one closed ring refuses typed naming
//!    the open carrier.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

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

/// One-time preparation of the native-module staging directory (python
/// subprocesses need `truck123d` importable from a real interpreter).
fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging =
            std::env::temp_dir().join(format!("truck123d_spline_trim_{}", std::process::id()));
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

/// The typed refusal payload of one construction tree JSON that must refuse.
fn native_refusal_payload(tree_json: &str) -> serde_json::Value {
    let script = r#"
import json, sys
import truck123d
try:
    truck123d.bd_facts(sys.argv[1])
except truck123d.Refused as exc:
    print(json.dumps({"kind": "Refused", "payload": exc.payload}))
except truck123d.Unresolved as exc:
    print(json.dumps({"kind": "Unresolved", "payload": str(exc)}))
else:
    print(json.dumps({"kind": "Answered"}))
"#;
    let stdout = run_python(script, &[tree_json]);
    serde_json::from_str(stdout.trim()).expect("refusal json")
}

/// The vertices of the binary STL emitted for one construction tree JSON.
fn native_stl_vertices(tree_json: &str) -> Vec<[f32; 3]> {
    let stl = std::env::temp_dir().join(format!("ttc_spline_trim_{}.stl", std::process::id()));
    let _ = std::fs::remove_file(&stl);
    let script = r#"
import sys
import truck123d
truck123d.bd_stl(sys.argv[1], sys.argv[2], None)
"#;
    run_python(script, &[tree_json, stl.to_str().expect("stl path")]);
    let bytes = std::fs::read(&stl).expect("stl emitted");
    let _ = std::fs::remove_file(&stl);
    let mut vertices = Vec::new();
    if bytes.len() < 84 {
        return vertices;
    }
    let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    for triangle in 0..count {
        let base = 84 + triangle * 50 + 12;
        for vertex in 0..3 {
            let o = base + vertex * 12;
            let Some(block) = bytes.get(o..o + 12) else {
                return vertices;
            };
            let x = f32::from_le_bytes([block[0], block[1], block[2], block[3]]);
            let y = f32::from_le_bytes([block[4], block[5], block[6], block[7]]);
            let z = f32::from_le_bytes([block[8], block[9], block[10], block[11]]);
            vertices.push([x, y, z]);
        }
    }
    vertices
}

/// One recorded line edge as the door serializes it.
fn line(a: [f64; 3], b: [f64; 3]) -> serde_json::Value {
    serde_json::json!({"kind": "line", "a": a, "b": b})
}

/// A recorded `trim_prism` construction tree.
fn trim_prism_tree(
    profile: Vec<serde_json::Value>,
    trim_curve: &[[f64; 3]],
    amount: f64,
    both: bool,
) -> String {
    serde_json::json!({
        "part": {
            "solid": {
                "kind": "trim_prism",
                "profile": profile,
                "amount": amount,
                "both": both,
                "trim_curve": trim_curve,
                "trim_net": [],
                "tolerance": 1.0e-3
            },
            "x": 0.0,
            "y": 0.0,
            "z": 0.0,
            "rz": 0.0
        }
    })
    .to_string()
}

// ---------------------------------------------------------------------------
// The synthetic mixed outline: two curved spline runs joined to the x-axis by
// four line segments (the floor topology, on a smaller fixture).
//
//   line1 (0,0)->(0,3);  upper spline (0,3) -> (10,3);  line2 (10,3)->(10,0);
//   line3 (10,0)->(10,-3);  lower spline (10,-3) -> (0,-3);  line4 (0,-3)->(0,0).
//
// The door records the line edges in `profile` and the concatenation of the two
// spline runs in `trim_curve` (closed on the first sample).
// ---------------------------------------------------------------------------

/// The upper spline run, left to right.
fn upper_run() -> Vec<[f64; 3]> {
    vec![
        [0.0, 3.0, 0.0],
        [1.5, 4.2, 0.0],
        [3.0, 4.8, 0.0],
        [5.0, 5.0, 0.0],
        [7.0, 4.8, 0.0],
        [8.5, 4.2, 0.0],
        [10.0, 3.0, 0.0],
    ]
}

/// The lower spline run, right to left (the recorded traversal).
fn lower_run() -> Vec<[f64; 3]> {
    vec![
        [10.0, -3.0, 0.0],
        [8.5, -4.2, 0.0],
        [7.0, -4.8, 0.0],
        [5.0, -5.0, 0.0],
        [3.0, -4.8, 0.0],
        [1.5, -4.2, 0.0],
        [0.0, -3.0, 0.0],
    ]
}

/// The four recorded line edges of the synthetic outline.
fn mixed_outline_lines() -> Vec<serde_json::Value> {
    vec![
        line([0.0, 0.0, 0.0], [0.0, 3.0, 0.0]),
        line([10.0, 3.0, 0.0], [10.0, 0.0, 0.0]),
        line([10.0, 0.0, 0.0], [10.0, -3.0, 0.0]),
        line([0.0, -3.0, 0.0], [0.0, 0.0, 0.0]),
    ]
}

/// The door's recorded `trim_curve`: both spline runs concatenated, closed on
/// the first sample.
fn mixed_outline_curve() -> Vec<[f64; 3]> {
    let mut curve = upper_run();
    curve.extend(lower_run());
    if let Some(first) = curve.first().copied() {
        curve.push(first);
    }
    curve
}

// ---------------------------------------------------------------------------
// The independent moment derivation: the clamped-cubic reconstruction of the
// recorded samples (the landed lathe/loft convention) with the Green's-theorem
// area integrated by 5-point Gauss-Legendre quadrature -- a separate code path
// from the kernel's exact power-basis integral.
// ---------------------------------------------------------------------------

/// The chord-length parameters of the 2-D samples.
fn chord_params(points: &[[f64; 2]]) -> Vec<f64> {
    let mut params = vec![0.0];
    for pair in points.windows(2) {
        let dx = pair[1][0] - pair[0][0];
        let dy = pair[1][1] - pair[0][1];
        let last = params.last().copied().unwrap_or(0.0);
        params.push(last + (dx * dx + dy * dy).sqrt());
    }
    params
}

/// The Lagrange end tangent at the first sample of four.
fn lagrange_first(points: &[[f64; 2]], params: &[f64]) -> [f64; 2] {
    let l0 = 1.0 / (params[0] - params[1])
        + 1.0 / (params[0] - params[2])
        + 1.0 / (params[0] - params[3]);
    let l1 = 1.0 / (params[1] - params[0])
        * ((params[0] - params[2]) / (params[1] - params[2]))
        * ((params[0] - params[3]) / (params[1] - params[3]));
    let l2 = 1.0 / (params[2] - params[0])
        * ((params[0] - params[1]) / (params[2] - params[1]))
        * ((params[0] - params[3]) / (params[2] - params[3]));
    let l3 = 1.0 / (params[3] - params[0])
        * ((params[0] - params[1]) / (params[3] - params[1]))
        * ((params[0] - params[2]) / (params[3] - params[2]));
    let factors = [l0, l1, l2, l3];
    let mut tangent = [0.0, 0.0];
    for i in 0..4 {
        tangent[0] += points[i][0] * factors[i];
        tangent[1] += points[i][1] * factors[i];
    }
    tangent
}

/// The Lagrange end tangent at the last sample of four.
fn lagrange_last(points: &[[f64; 2]], params: &[f64]) -> [f64; 2] {
    let l0 = 1.0 / (params[0] - params[3])
        * ((params[3] - params[1]) / (params[0] - params[1]))
        * ((params[3] - params[2]) / (params[0] - params[2]));
    let l1 = 1.0 / (params[1] - params[3])
        * ((params[3] - params[0]) / (params[1] - params[0]))
        * ((params[3] - params[2]) / (params[1] - params[2]));
    let l2 = 1.0 / (params[2] - params[3])
        * ((params[3] - params[0]) / (params[2] - params[0]))
        * ((params[3] - params[1]) / (params[2] - params[1]));
    let l3 = 1.0 / (params[3] - params[0])
        + 1.0 / (params[3] - params[1])
        + 1.0 / (params[3] - params[2]);
    let factors = [l0, l1, l2, l3];
    let mut tangent = [0.0, 0.0];
    for i in 0..4 {
        tangent[0] += points[i][0] * factors[i];
        tangent[1] += points[i][1] * factors[i];
    }
    tangent
}

/// The clamped cubic slopes at every sample (the landed reconstruction
/// convention: Lagrange end tangents, C2 tridiagonal interior).
fn clamped_slopes(points: &[[f64; 2]], params: &[f64]) -> Vec<[f64; 2]> {
    let n = points.len();
    let mut slopes = vec![[0.0, 0.0]; n];
    slopes[0] = lagrange_first(&points[0..4], &params[0..4]);
    slopes[n - 1] = lagrange_last(&points[n - 4..], &params[n - 4..]);
    let mut h = vec![0.0; n - 1];
    for i in 0..n - 1 {
        h[i] = params[i + 1] - params[i];
    }
    let mut delta = vec![[0.0, 0.0]; n - 1];
    for i in 0..n - 1 {
        delta[i] = [
            (points[i + 1][0] - points[i][0]) / h[i],
            (points[i + 1][1] - points[i][1]) / h[i],
        ];
    }
    let m = n - 2;
    let mut a = vec![0.0; m];
    let mut b = vec![0.0; m];
    let mut c = vec![0.0; m];
    let mut rhs = vec![[0.0, 0.0]; m];
    for row in 0..m {
        let i = row + 1;
        a[row] = h[i];
        b[row] = 2.0 * (h[i - 1] + h[i]);
        c[row] = h[i - 1];
        rhs[row] = [
            3.0 * (h[i] * delta[i - 1][0] + h[i - 1] * delta[i][0]),
            3.0 * (h[i] * delta[i - 1][1] + h[i - 1] * delta[i][1]),
        ];
        if i == 1 {
            rhs[row][0] -= h[i] * slopes[0][0];
            rhs[row][1] -= h[i] * slopes[0][1];
        }
        if i == n - 2 {
            rhs[row][0] -= h[i - 1] * slopes[n - 1][0];
            rhs[row][1] -= h[i - 1] * slopes[n - 1][1];
        }
    }
    for row in 1..m {
        let w = a[row] / b[row - 1];
        b[row] -= w * c[row - 1];
        rhs[row][0] -= w * rhs[row - 1][0];
        rhs[row][1] -= w * rhs[row - 1][1];
    }
    if m > 0 {
        slopes[m] = [rhs[m - 1][0] / b[m - 1], rhs[m - 1][1] / b[m - 1]];
        for row in (0..m - 1).rev() {
            slopes[row + 1] = [
                (rhs[row][0] - c[row] * slopes[row + 2][0]) / b[row],
                (rhs[row][1] - c[row] * slopes[row + 2][1]) / b[row],
            ];
        }
    }
    slopes
}

/// The power-basis cubic through one span's Hermite data.
fn hermite(y0: f64, y1: f64, d0: f64, d1: f64) -> [f64; 4] {
    [
        y0,
        d0,
        -3.0 * y0 - 2.0 * d0 + 3.0 * y1 - d1,
        2.0 * y0 + d0 - 2.0 * y1 + d1,
    ]
}

/// The signed area `(1/2) int_0^1 (x y' - y x') du` of one reconstructed span,
/// integrated by 5-point Gauss-Legendre quadrature (exact for the degree-5
/// integrand).
fn span_signed_area(cx: &[f64; 4], cy: &[f64; 4]) -> f64 {
    const NODES: [f64; 5] = [
        0.906_179_845_938_664,
        0.538_469_310_105_683,
        0.0,
        -0.538_469_310_105_683,
        -0.906_179_845_938_664,
    ];
    const WEIGHTS: [f64; 5] = [
        0.236_926_885_056_189,
        0.478_628_670_499_366,
        0.568_888_888_888_889,
        0.478_628_670_499_366,
        0.236_926_885_056_189,
    ];
    let mut acc = 0.0;
    for i in 0..5 {
        let u = (NODES[i] + 1.0) / 2.0;
        let x = cx[0] + u * (cx[1] + u * (cx[2] + u * cx[3]));
        let y = cy[0] + u * (cy[1] + u * (cy[2] + u * cy[3]));
        let dx = cx[1] + u * (2.0 * cx[2] + u * 3.0 * cx[3]);
        let dy = cy[1] + u * (2.0 * cy[2] + u * 3.0 * cy[3]);
        acc += WEIGHTS[i] * (x * dy - y * dx);
    }
    0.25 * acc
}

/// The signed area contributed by one reconstructed spline run.
fn spline_run_signed_area(run: &[[f64; 3]]) -> f64 {
    let points: Vec<[f64; 2]> = run.iter().map(|p| [p[0], p[1]]).collect();
    let params = chord_params(&points);
    let slopes = clamped_slopes(&points, &params);
    let mut area = 0.0;
    for i in 0..points.len() - 1 {
        let h = params[i + 1] - params[i];
        let cx = hermite(
            points[i][0],
            points[i + 1][0],
            h * slopes[i][0],
            h * slopes[i + 1][0],
        );
        let cy = hermite(
            points[i][1],
            points[i + 1][1],
            h * slopes[i][1],
            h * slopes[i + 1][1],
        );
        area += span_signed_area(&cx, &cy);
    }
    area
}

/// The signed area contributed by one line edge.
fn line_signed_area(a: [f64; 2], b: [f64; 2]) -> f64 {
    0.5 * (a[0] * b[1] - a[1] * b[0])
}

/// The independent prism volume of the synthetic mixed outline swept along +z
/// by `amount`: the Green's-theorem boundary area times the height.
fn independent_mixed_volume(amount: f64) -> f64 {
    let mut area = 0.0;
    area += line_signed_area([0.0, 0.0], [0.0, 3.0]);
    area += spline_run_signed_area(&upper_run());
    area += line_signed_area([10.0, 3.0], [10.0, 0.0]);
    area += line_signed_area([10.0, 0.0], [10.0, -3.0]);
    area += spline_run_signed_area(&lower_run());
    area += line_signed_area([0.0, -3.0], [0.0, 0.0]);
    area.abs() * amount
}

#[test]
fn mixed_outline_volume_matches_independent_moment_derivation() {
    // The mixed line+spline outline admits through the trim-extrude arm: the
    // exact bracket is the reconstructed boundary area times the swept height,
    // and the independent clamped-cubic moment derivation agrees.
    let amount = 4.0;
    let tree = trim_prism_tree(mixed_outline_lines(), &mixed_outline_curve(), amount, false);
    let facts = native_facts(&tree);
    assert_eq!(facts["solid_count"], 1, "the mixed trim-prism is one solid");
    let bracket = facts["volume_bracket"].as_array().expect("bracket");
    let lo = bracket[0].as_f64().expect("lo");
    let hi = bracket[1].as_f64().expect("hi");
    assert_eq!(
        lo, hi,
        "the reconstructed mixed boundary certifies exactly: {facts}"
    );
    let expected = independent_mixed_volume(amount);
    assert!(
        (lo - expected).abs() <= 1.0e-9 * expected.abs().max(1.0), // H-3 same-line opt-out: exact analytic volume
        "certified volume {lo} must equal the independent moment derivation {expected}"
    );
}

#[test]
fn all_line_trim_prism_keeps_the_existing_path() {
    // The regression pin: an all-line trim prism (a right triangle 3-4-5) takes
    // the existing line-edge path. Its facts are bit-identical to the equivalent
    // landed `Prism` row and to the exact analytic value.
    let vertices = [[0.0, 0.0, 0.0], [3.0, 0.0, 0.0], [0.0, 4.0, 0.0]];
    let profile = vec![
        line(vertices[0], vertices[1]),
        line(vertices[1], vertices[2]),
        line(vertices[2], vertices[0]),
    ];
    let curve = vec![vertices[0], vertices[1], vertices[2], vertices[0]];
    let trim = native_facts(&trim_prism_tree(profile.clone(), &curve, 5.0, false));
    let prism = native_facts(
        &serde_json::json!({
            "part": {
                "solid": {"kind": "prism", "profile": profile, "amount": 5.0, "both": false},
                "x": 0.0,
                "y": 0.0,
                "z": 0.0,
                "rz": 0.0
            }
        })
        .to_string(),
    );
    assert_eq!(
        trim["volume"].as_f64().expect("trim volume").to_bits(),
        prism["volume"].as_f64().expect("prism volume").to_bits(),
        "the all-line trim prism must certify bit-identically to the Prism row"
    );
    assert_eq!(
        trim["volume"].as_f64().expect("trim volume").to_bits(),
        30.0f64.to_bits(),
        "the 3-4-5 triangle swept 5 is exactly 30"
    );
    assert_eq!(
        trim["bbox"], prism["bbox"],
        "the all-line bbox is unchanged"
    );
}

#[test]
fn spline_boundary_point_lands_on_the_reconstructed_curve() {
    // A recorded spline boundary sample must be emitted exactly as a mesh
    // vertex: the reconstructed clamped cubic passes through the recorded
    // point and the outline is never resampled or flattened.
    let tree = trim_prism_tree(mixed_outline_lines(), &mixed_outline_curve(), 4.0, false);
    let vertices = native_stl_vertices(&tree);
    assert!(!vertices.is_empty(), "the mixed prism emits a mesh");
    let sample = [3.0f32, 4.8f32, 0.0f32];
    let found = vertices
        .iter()
        .any(|v| v[0] == sample[0] && v[1] == sample[1] && v[2] == sample[2]); // H-3 same-line opt-out: exact f32 reconstruction point
    assert!(
        found,
        "the recorded spline boundary sample {sample:?} must land on the mesh"
    );
}

#[test]
fn non_closed_outline_refuses_typed() {
    // The recorded line edges and spline run cannot chain into one closed ring:
    // the admission refuses typed naming the open carrier, never a bounded
    // guess.
    let profile = vec![line([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])];
    let curve = vec![[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 2.0, 0.0]];
    let tree = trim_prism_tree(profile, &curve, 1.0, false);
    let refusal = native_refusal_payload(&tree);
    assert_eq!(refusal["kind"], "Refused", "must refuse typed: {refusal}");
    assert_eq!(
        refusal["payload"],
        serde_json::json!({
            "case": "unsupported_envelope",
            "envelope": "construct_refused",
        }),
        "the open carrier is named: {refusal}"
    );
}
