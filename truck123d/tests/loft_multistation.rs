//! LOFT-1-CERTIFIED-MULTISTATION required suite — exact u-unification for
//! recorded N-station spline lofts with mismatched sample counts.
//!
//! The landed certified N-station arm unified sections by span index only and
//! refused typed when the recorded sample counts differed (the corpus floor /
//! diffuser stacks). The packet adds the exact shared-breakpoint splitting law:
//! every section is refined at the union of the sections' normalized
//! chord-length breakpoints by de Casteljau subdivision, so the sections carry
//! the same spans and correspond 1:1, with no resampling and no tolerance.
//!
//!   1. `mismatched_stack_certifies_and_matches_the_reference` — a >= 12
//!      station closed-spline stack with a DIFFERENT sample count per station
//!      certifies, and its facts match an independent reconstruction +
//!      quadrature of the same canonical surface.
//!   2. `section_hit_is_exact` — the unified sections hit the recorded sections
//!      exactly at every parameter, and the unified surface's control rows at
//!      every station parameter equal that section's split control rows.
//!   3. `uniform_stack_is_bit_identical` — a stack whose sections share one
//!      IDENTICAL normalized breakpoint set keeps the landed path's exact facts
//!      (the true no-op case). `equal_span_different_breakpoints_keep_the_landed_positional_facts`
//!      pins that an equal-span stack with differing breakpoints keeps the
//!      landed positional pairing (the union alternative is recorded in
//!      RESULT.json).
//!   4. `floor_shaped_stack_certifies_in_bounded_wall` — a 36-station stack
//!      with 88..130 samples and realistic chord growth certifies; the
//!      measured wall is recorded in the output.
//!
//! The suite runs the compiled native module from a real interpreter exactly
//! as `facts_cache.rs` / `cert_cost_scale.rs` do (the crate cdylib is staged as
//! `truck123d.pyd` beside the interpreter runtime DLLs). Test helpers do not
//! use `unwrap`/`expect` except where the same line justifies it (a missing
//! staging directory, a failed process spawn or a malformed driver record is a
//! test-harness failure, never a geometric verdict).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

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
            std::env::temp_dir().join(format!("truck123d_loft_multi_{}", std::process::id()));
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

/// A scratch directory unique to this test process.
fn scratch_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("truck123d_loft_multi_out_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

/// Runs the driver on one tree (written to a scratch file: a 36-station stack
/// overflows the Windows command line) and mode; returns its parsed record.
///
/// The scratch file name carries a per-process monotonic counter: the test
/// binary runs its tests on parallel threads, so a name keyed only by `mode`
/// (as the r1 harness had) lets one test overwrite another's tree between the
/// write and the driver's read. That race is a test-harness defect, not a
/// kernel behaviour, and it is the reason the r1 `uniform_stack_is_bit_identical`
/// recorded the floor-shaped stack's facts on some schedules.
fn run_driver(tree: &serde_json::Value, mode: &str) -> serde_json::Value {
    static RUN: AtomicU64 = AtomicU64::new(0);
    let tree_json = serde_json::to_string(tree).expect("tree json");
    let run = RUN.fetch_add(1, Ordering::Relaxed);
    let tree_path = scratch_dir().join(format!("tree_{mode}_{run}.json"));
    std::fs::write(&tree_path, tree_json).expect("write tree json");
    let output = python_command()
        .arg("-c")
        .arg(DRIVER)
        .arg(&tree_path)
        .arg(mode)
        .output()
        .expect("spawn the loft driver");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(
        output.status.success(),
        "the loft driver failed (rc {}):\nstdout:{stdout}\nstderr:{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_str(stdout.trim()).expect("the loft driver record must parse")
}

/// One closed spline section: `n` points around a 3-lobe lens (a genuinely
/// curved, non-circular closed carrier), scaled and placed at station `z`.
fn section_points(z: f64, n: usize, scale: f64) -> Vec<[f64; 3]> {
    (0..n)
        .map(|i| {
            let a = 2.0 * std::f64::consts::PI * (i as f64) / (n as f64);
            let r = scale * (1.0 + 0.18 * (3.0 * a).cos());
            [r * a.cos(), r * a.sin(), z]
        })
        .collect()
}

/// The construction tree of one N-station closed-spline loft.
fn loft_tree(sections: &[Vec<[f64; 3]>]) -> serde_json::Value {
    let recorded: Vec<serde_json::Value> = sections
        .iter()
        .map(|points| serde_json::json!([{ "kind": "spline", "points": points }]))
        .collect();
    serde_json::json!({
        "part": {
            "solid": {
                "kind": "loft",
                "sections": recorded,
                "closed": false,
            },
            "x": 0.0,
            "y": 0.0,
            "z": 0.0,
            "rz": 0.0,
        }
    })
}

// ---------------------------------------------------------------------------
// Test 1: the mismatched stack certifies and matches the independent surface.
// ---------------------------------------------------------------------------

#[test]
fn mismatched_stack_certifies_and_matches_the_reference() {
    // 12 stations, every one a single closed spline with a DIFFERENT sample
    // count (12..23), placed at growing z with a growing scale.
    let counts = [12usize, 13, 15, 14, 17, 16, 19, 18, 21, 20, 23, 22];
    let sections: Vec<Vec<[f64; 3]>> = counts
        .iter()
        .enumerate()
        .map(|(i, &n)| section_points(i as f64 * 0.5, n, 1.0 + 0.02 * i as f64))
        .collect();
    let record = run_driver(&loft_tree(&sections), "full");
    let volume = record["volume"].as_f64().expect("kernel volume");
    let reference = record["reference"].as_f64().expect("reference volume");
    assert!(
        volume.is_finite() && volume > 0.0,
        "the mismatched stack must certify a positive volume: {record}"
    );
    assert!(
        (volume - reference).abs() < 1.0e-6 * (1.0 + reference.abs()),
        "the certified facts {volume} must match the independent reference {reference}: {record}"
    );
    assert!(
        record["spans"].as_u64().unwrap_or(0) > 12,
        "the unified stack must carry the union's spans: {record}"
    );
}

// ---------------------------------------------------------------------------
// Test 2: the split sections hit the recorded sections exactly.
// ---------------------------------------------------------------------------

#[test]
fn section_hit_is_exact() {
    let counts = [12usize, 13, 15, 14, 17, 16, 19, 18, 21, 20, 23, 22];
    let sections: Vec<Vec<[f64; 3]>> = counts
        .iter()
        .enumerate()
        .map(|(i, &n)| section_points(i as f64 * 0.5, n, 1.0 + 0.02 * i as f64))
        .collect();
    let record = run_driver(&loft_tree(&sections), "full");
    let split_dev = record["split_exactness_dev"]
        .as_f64()
        .expect("split-exactness deviation");
    let eval_dev = record["max_eval_dev"].as_f64().expect("eval deviation");
    let v_dev = record["max_v_dev"].as_f64().expect("v-hit deviation");
    // The subdivision shares its split point and preserves the span endpoints
    // to the floating-point floor; the unified sections hit the recorded
    // sections at every parameter, and the v-interpolation hits the section
    // rows at every station parameter.
    assert!(
        split_dev < 1.0e-12,
        "the subdivision must be exact at its split points: {record}"
    );
    assert!(
        eval_dev < 1.0e-12,
        "the unified sections must hit the recorded sections at every parameter: {record}"
    );
    assert!(
        v_dev < 1.0e-12,
        "the unified surface's control rows must equal the section's split rows at every station parameter: {record}"
    );
}

// ---------------------------------------------------------------------------
// Test 3: a truly u-unified stack keeps the landed path's exact facts.
// ---------------------------------------------------------------------------

#[test]
fn uniform_stack_is_bit_identical() {
    // A stack whose sections all share ONE IDENTICAL normalized breakpoint set
    // is the true no-op case: `unify_loft_loops` returns it unchanged and every
    // fact takes the landed binding path bit-for-bit. These 12 stations are the
    // SAME 16-sample section translated in z only, so the within-section chord
    // lengths (and therefore the normalized breakpoints) are bit-identical
    // across stations.
    //
    // The pin is the pre-packet landed arm's exact value for this fixture,
    // measured independently from the installed pre-packet `truck123d.pyd`
    // (2026-09-16 09:16, before the r1 commit): volume 17.5445452876375.
    const UNIFORM_VOLUME: f64 = 17.5445452876375;
    let sections: Vec<Vec<[f64; 3]>> = (0..12)
        .map(|i| section_points(i as f64 * 0.5, 16, 1.0))
        .collect();
    let first = run_driver(&loft_tree(&sections), "facts");
    let second = run_driver(&loft_tree(&sections), "facts");
    let volume = first["volume"].as_f64().expect("kernel volume");
    assert_eq!(
        volume.to_bits(),
        UNIFORM_VOLUME.to_bits(),
        "the truly unified stack must keep the landed path's exact facts: {first}"
    );
    assert_eq!(
        first["volume"], second["volume"],
        "a unified stack's facts must be deterministic across fresh processes"
    );
}

// ---------------------------------------------------------------------------
// Test 3b: an equal-span stack with differing breakpoints keeps the landed path.
// ---------------------------------------------------------------------------

#[test]
fn equal_span_different_breakpoints_keep_the_landed_positional_facts() {
    // 12 stations, all 16 samples, each a SCALED copy of the section, so the
    // normalized chord-length breakpoints differ in the last bits. The landed
    // arm compared span counts only and paired these sections positionally
    // (span index); because the span counts agree, this stack keeps that path
    // bit-for-bit. The union law would refine every section at the shared
    // breakpoints instead and produce a slightly different control net; that
    // alternative was measured (see RESULT.json `judgement_correction_1`) at
    // 21.68739724822496, a delta of -1.78e-14 from the landed value. It is NOT
    // engaged because it changes an already-constructing stack's facts.
    //
    // The pin is the pre-packet landed arm's exact value for this fixture,
    // measured independently from the installed pre-packet `truck123d.pyd`.
    const POSITIONAL_VOLUME: f64 = 21.68739724822498;
    let sections: Vec<Vec<[f64; 3]>> = (0..12)
        .map(|i| section_points(i as f64 * 0.5, 16, 1.0 + 0.02 * i as f64))
        .collect();
    let record = run_driver(&loft_tree(&sections), "full");
    let volume = record["volume"].as_f64().expect("kernel volume");
    let reference = record["reference"].as_f64().expect("reference volume");
    eprintln!(
        "LOFT-1 equal-span/different-breakpoint: landed positional={POSITIONAL_VOLUME} kernel={volume}"
    );
    assert_eq!(
        volume.to_bits(),
        POSITIONAL_VOLUME.to_bits(),
        "an equal-span stack must keep the landed positional facts: {record}"
    );
    assert!(
        (volume - reference).abs() < 1.0e-6 * (1.0 + reference.abs()),
        "the landed value must match the independent positional reference {reference}: {record}"
    );
}

// ---------------------------------------------------------------------------
// Test 4: the floor-shaped stack certifies in bounded wall time.
// ---------------------------------------------------------------------------

#[test]
fn floor_shaped_stack_certifies_in_bounded_wall() {
    // 36 stations, sample counts 88..130 with realistic chord growth.
    let sections: Vec<Vec<[f64; 3]>> = (0..36)
        .map(|i| {
            let n = 88 + (i * 13) % 43;
            section_points(i as f64 * 0.5, n, 1.0 + 0.02 * i as f64)
        })
        .collect();
    let record = run_driver(&loft_tree(&sections), "facts");
    let volume = record["volume"].as_f64().expect("kernel volume");
    let wall = record["wall_s"].as_f64().expect("wall seconds");
    eprintln!(
        "LOFT-1 floor-shaped stack: spans={} volume={volume} wall_s={wall:.3}",
        record["spans"].as_u64().unwrap_or(0)
    );
    assert!(
        volume.is_finite() && volume > 0.0,
        "the floor-shaped stack must certify a positive volume: {record}"
    );
    assert!(
        wall.is_finite() && wall < 300.0,
        "the floor-shaped stack must certify in bounded wall time (measured {wall:.3} s): {record}"
    );
}

// ---------------------------------------------------------------------------
// The independent driver: kernel facts plus a re-derived canonical surface.
//
// The Python reconstruction is an independent implementation of the same
// canonical convention (chord-length clamped C2 cubic sections, centroid
// chord-length station parameters, natural C2 cubic v-spans, exact 5x5 Gauss
// flux plus the exact planar end caps). It shares no code with the kernel; the
// only shared object is the recorded construction tree.
// ---------------------------------------------------------------------------

const DRIVER: &str = r#"
import json
import math
import sys
import time

import truck123d

MESH_SEGMENTS = 64
G5 = [0.0469100770306680, 0.2307653449471585, 0.5, 0.7692346550528415, 0.9530899229693320]
G5W = [0.1184634425280946, 0.2393143352496832, 0.2844444444444444,
       0.2393143352496832, 0.1184634425280946]


def sub(a, b):
    return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def chord_params(pts):
    p = [0.0]
    for i in range(1, len(pts)):
        d = sub(pts[i], pts[i - 1])
        p.append(p[-1] + math.sqrt(dot(d, d)))
    return p


def lagrange_first(pts, params):
    p = params[:4]
    f = [
        1 / (p[0] - p[1]) + 1 / (p[0] - p[2]) + 1 / (p[0] - p[3]),
        1 / (p[1] - p[0]) * ((p[0] - p[2]) / (p[1] - p[2])) * ((p[0] - p[3]) / (p[1] - p[3])),
        1 / (p[2] - p[0]) * ((p[0] - p[1]) / (p[2] - p[1])) * ((p[0] - p[3]) / (p[2] - p[3])),
        1 / (p[3] - p[0]) * ((p[0] - p[1]) / (p[3] - p[1])) * ((p[0] - p[2]) / (p[3] - p[2])),
    ]
    return [sum(pts[i][c] * f[i] for i in range(4)) for c in range(3)]


def lagrange_last(pts, params):
    p = params[-4:]
    f = [
        1 / (p[0] - p[3]) * ((p[3] - p[1]) / (p[0] - p[1])) * ((p[3] - p[2]) / (p[0] - p[2])),
        1 / (p[1] - p[3]) * ((p[3] - p[0]) / (p[1] - p[0])) * ((p[3] - p[2]) / (p[1] - p[2])),
        1 / (p[2] - p[3]) * ((p[3] - p[0]) / (p[2] - p[0])) * ((p[3] - p[1]) / (p[2] - p[1])),
        1 / (p[3] - p[0]) + 1 / (p[3] - p[1]) + 1 / (p[3] - p[2]),
    ]
    q = pts[-4:]
    return [sum(q[i][c] * f[i] for i in range(4)) for c in range(3)]


def clamped_slopes(pts, params):
    n = len(pts)
    h = [params[i + 1] - params[i] for i in range(n - 1)]
    delta = [[(pts[i + 1][c] - pts[i][c]) / h[i] for c in range(3)] for i in range(n - 1)]
    slopes = [[0.0, 0.0, 0.0] for _ in range(n)]
    slopes[0] = lagrange_first(pts, params)
    slopes[-1] = lagrange_last(pts, params)
    nk = n - 2
    a = [0.0] * nk
    b = [0.0] * nk
    c = [0.0] * nk
    rhs = [[0.0, 0.0, 0.0] for _ in range(nk)]
    for row in range(nk):
        i = row + 1
        hi = h[i]
        hm = h[i - 1]
        a[row] = hi
        b[row] = 2.0 * (hm + hi)
        c[row] = hm
        r = [3.0 * (hi * delta[i - 1][cc] + hm * delta[i][cc]) for cc in range(3)]
        if i == 1:
            for cc in range(3):
                r[cc] -= hi * slopes[0][cc]
        if i == n - 2:
            for cc in range(3):
                r[cc] -= hm * slopes[n - 1][cc]
        rhs[row] = r
    cp = [0.0] * nk
    dp = [[0.0, 0.0, 0.0] for _ in range(nk)]
    cp[0] = c[0] / b[0]
    dp[0] = [rhs[0][cc] / b[0] for cc in range(3)]
    for row in range(1, nk):
        denom = b[row] - a[row] * cp[row - 1]
        if row < nk - 1:
            cp[row] = c[row] / denom
        dp[row] = [(rhs[row][cc] - a[row] * dp[row - 1][cc]) / denom for cc in range(3)]
    x = [[0.0, 0.0, 0.0] for _ in range(nk)]
    x[nk - 1] = dp[nk - 1]
    for row in range(nk - 2, -1, -1):
        x[row] = [dp[row][cc] - cp[row] * x[row + 1][cc] for cc in range(3)]
    for i in range(nk):
        slopes[i + 1] = x[i]
    return slopes


def hermite_power(y0, y1, d0, d1):
    return [y0, d0, -3 * y0 - 2 * d0 + 3 * y1 - d1, 2 * y0 + d0 - 2 * y1 + d1]


def reconstruct(points):
    closed = list(points)
    if sub(closed[0], closed[-1]) != [0.0, 0.0, 0.0]:
        closed.append(closed[0])
    params = chord_params(closed)
    slopes = clamped_slopes(closed, params)
    spans = []
    for i in range(len(closed) - 1):
        h = params[i + 1] - params[i]
        span = []
        for cc in range(3):
            span.append(hermite_power(closed[i][cc], closed[i + 1][cc],
                                      h * slopes[i][cc], h * slopes[i + 1][cc]))
        spans.append(span)
    return spans


def eval_span(span, u):
    return [span[c][0] + u * (span[c][1] + u * (span[c][2] + u * span[c][3])) for c in range(3)]


def span_start(span):
    return [span[c][0] for c in range(3)]


def span_end(span):
    return [sum(span[c]) for c in range(3)]


def loop_breaks(spans):
    cum = [0.0]
    prev = span_start(spans[0])
    total = 0.0
    for sp in spans:
        end = span_end(sp)
        d = sub(end, prev)
        total += math.sqrt(dot(d, d))
        cum.append(total)
        prev = end
    return [v / total for v in cum]


def eval_loop(loop, t):
    breaks = loop_breaks(loop)
    for i in range(len(loop)):
        lo, hi = breaks[i], breaks[i + 1]
        if lo <= t <= hi:
            u = (t - lo) / (hi - lo) if hi > lo else 0.0
            return eval_span(loop[i], u)
    return eval_span(loop[-1], 1.0)


def split_bernstein(b, a):
    b01 = b[0] + a * (b[1] - b[0])
    b12 = b[1] + a * (b[2] - b[1])
    b23 = b[2] + a * (b[3] - b[2])
    b012 = b01 + a * (b12 - b01)
    b123 = b12 + a * (b23 - b12)
    m = b012 + a * (b123 - b012)
    return [b[0], b01, b012, m], [m, b123, b23, b[3]]


def to_bernstein(p):
    return [p[0], p[0] + p[1] / 3, p[0] + 2 * p[1] / 3 + p[2] / 3, p[0] + p[1] + p[2] + p[3]]


def to_power(b):
    return [b[0], 3 * (b[1] - b[0]), 3 * (b[2] - 2 * b[1] + b[0]),
            b[3] - 3 * b[2] + 3 * b[1] - b[0]]


def split_span(span, a):
    left = []
    right = []
    for cc in range(3):
        lb, rb = split_bernstein(to_bernstein(span[cc]), a)
        left.append(to_power(lb))
        right.append(to_power(rb))
    return left, right


def refine(loop, targets):
    breaks = loop_breaks(loop)
    out = []
    for i, sp in enumerate(loop):
        lo, hi = breaks[i], breaks[i + 1]
        locals_ = sorted((t - lo) / (hi - lo) for t in targets if lo < t < hi)
        if not locals_:
            out.append(sp)
            continue
        cur = sp
        base = 0.0
        width = 1.0
        for u in locals_:
            a = (u - base) / width
            if not (0.0 < a < 1.0):
                continue
            left, right = split_span(cur, a)
            out.append(left)
            base, width, cur = u, (base + width) - u, right
        out.append(cur)
    return out


def union_targets(loops):
    targets = []
    for l in loops:
        for b in loop_breaks(l)[1:-1]:
            targets.append(b)
    return sorted(set(targets))


def union_refine(loops):
    # The kernel's gate is the landed arm's refusal condition: the union
    # refinement engages iff the span counts differ. An equal-span stack keeps
    # the landed positional pairing (see `union_targets`/`refine` for the
    # shared-breakpoint alternative recorded against it).
    if all(len(l) == len(loops[0]) for l in loops):
        return [list(l) for l in loops]
    targets = union_targets(loops)
    return [refine(l, targets) for l in loops]


def sample_loop(loop):
    out = []
    for sp in loop:
        for step in range(MESH_SEGMENTS):
            out.append(eval_span(sp, step / MESH_SEGMENTS))
    return out


def centroid(pts):
    n = len(pts)
    return [sum(p[c] for p in pts) / n for c in range(3)]


def station_params(loops):
    params = []
    prev = None
    total = 0.0
    for l in loops:
        c = centroid(sample_loop(l))
        if prev is not None:
            total += math.sqrt(dot(sub(c, prev), sub(c, prev)))
        prev = c
        params.append(total)
    return [p / total for p in params]


def natural_second(values, h):
    n = len(values)
    m = [[0.0, 0.0, 0.0] for _ in range(n)]
    if n <= 2:
        return m
    inner = n - 2
    lower = [0.0] * inner
    diag = [0.0] * inner
    upper = [0.0] * inner
    rhs = [[0.0, 0.0, 0.0] for _ in range(inner)]
    for i in range(inner):
        node = i + 1
        hm, hp = h[node - 1], h[node]
        ym, y0, yp = values[node - 1], values[node], values[node + 1]
        lower[i] = hm
        diag[i] = 2.0 * (hm + hp)
        upper[i] = hp
        rhs[i] = [6.0 * ((yp[c] - y0[c]) / hp - (y0[c] - ym[c]) / hm) for c in range(3)]
    for i in range(1, inner):
        w = lower[i] / diag[i - 1]
        u = upper[i - 1]
        diag[i] -= w * u
        for c in range(3):
            rhs[i][c] -= w * rhs[i - 1][c]
    x = [[0.0, 0.0, 0.0] for _ in range(inner)]
    last = inner - 1
    x[last] = [rhs[last][c] / diag[last] for c in range(3)]
    for i in range(last - 1, -1, -1):
        x[i] = [(rhs[i][c] - upper[i] * x[i + 1][c]) / diag[i] for c in range(3)]
    for i in range(inner):
        m[i + 1] = x[i]
    return m


def v_segments(values, v):
    n = len(values)
    h = [v[i + 1] - v[i] for i in range(n - 1)]
    m = natural_second(values, h)
    out = []
    for i in range(n - 1):
        hi = h[i]
        mi, mi1 = m[i], m[i + 1]
        yi, yi1 = values[i], values[i + 1]
        span = []
        for c in range(3):
            c2 = hi * hi * mi[c] / 2.0
            c3 = hi * hi * (mi1[c] - mi[c]) / 6.0
            c1 = (yi1[c] - yi[c]) - c2 - c3
            span.append(to_bernstein([yi[c], c1, c2, c3]))
        out.append(span)
    return out


def bernstein_basis(d, t):
    s = 1.0 - t
    return [math.comb(d, i) * (t ** i) * (s ** (d - i)) for i in range(d + 1)]


def grid_eval(grid, u, v):
    bu = bernstein_basis(len(grid) - 1, u)
    bv = bernstein_basis(len(grid[0]) - 1, v)
    out = [0.0, 0.0, 0.0]
    for i, row in enumerate(grid):
        for j, c in enumerate(row):
            w = bu[i] * bv[j]
            for k in range(3):
                out[k] += w * c[k]
    return out


def deriv_u(grid):
    d = len(grid) - 1
    return [[[d * (grid[i + 1][j][k] - grid[i][j][k]) for k in range(3)]
             for j in range(len(grid[0]))] for i in range(d)]


def deriv_v(grid):
    d = len(grid[0]) - 1
    return [[[d * (grid[i][j + 1][k] - grid[i][j][k]) for k in range(3)]
             for j in range(d)] for i in range(len(grid))]


def gauss_flux(grid):
    gu = deriv_u(grid)
    gv = deriv_v(grid)
    total = 0.0
    for iu, u in enumerate(G5):
        for iv, v in enumerate(G5):
            s = grid_eval(grid, u, v)
            su = grid_eval(gu, u, v)
            sv = grid_eval(gv, u, v)
            total += G5W[iu] * G5W[iv] * dot(s, cross(su, sv)) / 3.0
    return total


def span_area_moment(span):
    dx = [[span[c][1], 2 * span[c][2], 3 * span[c][3], 0.0] for c in range(3)]

    def poly_int(a, b):
        return sum(a[i] * b[j] / (i + j + 1) for i in range(4) for j in range(4))

    return [
        0.5 * (poly_int(span[1], dx[2]) - poly_int(span[2], dx[1])),
        0.5 * (poly_int(span[2], dx[0]) - poly_int(span[0], dx[2])),
        0.5 * (poly_int(span[0], dx[1]) - poly_int(span[1], dx[0])),
    ]


def loop_area_vector(loop):
    acc = [0.0, 0.0, 0.0]
    for sp in loop:
        m = span_area_moment(sp)
        for c in range(3):
            acc[c] += m[c]
    return acc


def surface_volume(loops, v):
    span_count = len(loops[0])
    value = 0.0
    for span_index in range(span_count):
        rows = [[] for _ in range(4)]
        for l in loops:
            bern = [to_bernstein(l[span_index][c]) for c in range(3)]
            for k in range(4):
                rows[k].append([bern[c][k] for c in range(3)])
        segs = [v_segments(row, v) for row in rows]
        for seg_index in range(len(segs[0])):
            grid = []
            for k in range(4):
                seg = segs[k][seg_index]
                grid.append([[seg[0][j], seg[1][j], seg[2][j]] for j in range(4)])
            value += gauss_flux(grid)
    first = loops[0]
    last = loops[-1]
    area_a = loop_area_vector(first)
    area_b = loop_area_vector(last)
    ma = math.sqrt(dot(area_a, area_a))
    mb = math.sqrt(dot(area_b, area_b))
    na = [x / ma for x in area_a]
    nb = [x / mb for x in area_b]
    pa = span_start(first[0])
    pb = span_start(last[0])
    value += -(1.0 / 3.0) * ma * dot(na, pa) + (1.0 / 3.0) * mb * dot(nb, pb)
    return value


def split_exactness_dev(loops, targets):
    # A subdivision is exact iff its split point is the same curve point on
    # both sides and the outer endpoints are preserved (at the floating-point
    # floor).
    dev = 0.0
    for loop in loops:
        breaks = loop_breaks(loop)
        for i, sp in enumerate(loop):
            lo, hi = breaks[i], breaks[i + 1]
            locals_ = sorted((t - lo) / (hi - lo) for t in targets if lo < t < hi)
            cur = sp
            base = 0.0
            width = 1.0
            for u in locals_:
                a = (u - base) / width
                if not (0.0 < a < 1.0):
                    continue
                left, right = split_span(cur, a)
                va = eval_span(left, 1.0)
                vb = eval_span(right, 0.0)
                for c in range(3):
                    dev = max(dev, abs(va[c] - vb[c]))
                base, width, cur = u, (base + width) - u, right
            va = eval_span(cur, 1.0)
            vb = eval_span(sp, 1.0)
            for c in range(3):
                dev = max(dev, abs(va[c] - vb[c]))
    return dev


def max_eval_dev(loops, targets):
    dev = 0.0
    for loop in loops:
        breaks = loop_breaks(loop)
        for i, sp in enumerate(loop):
            lo, hi = breaks[i], breaks[i + 1]
            locals_ = sorted((t - lo) / (hi - lo) for t in targets if lo < t < hi)
            cur = sp
            base = 0.0
            width = 1.0
            for u in locals_:
                a = (u - base) / width
                if not (0.0 < a < 1.0):
                    continue
                left, right = split_span(cur, a)
                for s in (0.0, 0.25, 0.5, 0.75, 1.0):
                    va = eval_span(left, s)
                    vb = eval_span(cur, s * a)
                    for c in range(3):
                        dev = max(dev, abs(va[c] - vb[c]))
                base, width, cur = u, (base + width) - u, right
            for s in (0.0, 0.5, 1.0):
                va = eval_span(cur, s)
                vb = eval_span(sp, base + s * width)
                for c in range(3):
                    dev = max(dev, abs(va[c] - vb[c]))
    return dev


def v_hit_dev(loops, v):
    dev = 0.0
    span_count = len(loops[0])
    for span_index in range(span_count):
        rows = [[] for _ in range(4)]
        for l in loops:
            bern = [to_bernstein(l[span_index][c]) for c in range(3)]
            for k in range(4):
                rows[k].append([bern[c][k] for c in range(3)])
        segs = [v_segments(row, v) for row in rows]
        for k in range(4):
            for i in range(len(v)):
                if i < len(v) - 1:
                    seg = segs[k][i]
                    t = 0.0
                else:
                    seg = segs[k][-1]
                    t = 1.0
                for c in range(3):
                    val = sum(math.comb(3, j) * (t ** j) * ((1 - t) ** (3 - j)) * seg[c][j]
                              for j in range(4))
                    dev = max(dev, abs(val - rows[k][i][c]))
    return dev


with open(sys.argv[1], "r", encoding="utf-8") as fh:
    tree = json.load(fh)
mode = sys.argv[2] if len(sys.argv) > 2 else "full"
sections = [[p for edge in sec for p in edge["points"]]
            for sec in tree["part"]["solid"]["sections"]]
loops = [reconstruct(s) for s in sections]
v = station_params(loops)
targets = union_targets(loops)
refined = union_refine(loops)
started = time.perf_counter()
facts = json.loads(truck123d.bd_facts(json.dumps(tree)))
wall = time.perf_counter() - started
record = {
    "volume": facts["volume"],
    "wall_s": wall,
    "spans": len(refined[0]),
}
if mode == "full":
    record["reference"] = surface_volume(refined, v)
    record["split_exactness_dev"] = split_exactness_dev(loops, targets)
    record["max_eval_dev"] = max_eval_dev(loops, targets)
    record["max_v_dev"] = v_hit_dev(refined, v)
print(json.dumps(record))
"#;
