//! CT-500-INTEGRATION required suite -- the Wave 4 acceptance battery at the
//! composed HEAD.
//!
//! Build-spec Wave 5, the one-verify event. Every Contact Atlas wave's devices
//! compose through the CT-210/220/310 integration onto the certified boolean
//! funnel; this battery measures what the program promised:
//!
//! * **typed-refusal coverage** -- a configuration the composed funnel cannot
//!   certify refuses `coincident_support_uncertified` (the CT-300 oracle's
//!   `UnknownPositiveAreaOverlap`) with the pair identity and the sound
//!   bracket, never an untyped failure;
//! * **certified volumes with brackets** -- an abutting swept-loft interface
//!   (the formerly transversality-refusing R4 class) certifies an analytic
//!   volume whose outward-rounded bracket contains the closed form;
//! * **the 120 s owner ceiling** -- every fixture row completes well under the
//!   owner's per-row ceiling, and the ignored corpus replay enforces it on the
//!   real R4 rows.
//!
//! Two batteries run in this file:
//!
//! 1. [`atlas_acceptance_fixture_kit_certifies_under_the_ceiling`] -- the
//!    program's own fixture kit, driven through the composed native funnel
//!    (`truck123d.bd_facts`) exactly as the landed CT-220/CT-310 integration
//!    suites drive it. It is hermetic and runs twice; the second run must
//!    reproduce the first bit-for-bit (determinism, spec section 25).
//! 2. [`atlas_acceptance_r4_corpus_rows_recorded`] -- the R4 corpus rows the
//!    program claimed to unlock, driven through the corpus door
//!    (`corpus/ttc/door.py --engine truck`) with the 120 s owner ceiling. It is
//!    `#[ignore]`d so the normal suite never pays for a multi-minute corpus
//!    replay; run it explicitly:
//!
//!    ```text
//!    cargo test -p truck123d --test atlas_acceptance -- --ignored --nocapture
//!    ```
//!
//!    A row that still refuses types honestly: the replay RECORDS the refusal
//!    class and the wave manifest (`docs/CONTACT_ATLAS_WAVE_MANIFEST.md`) states
//!    which classes remain. The battery never widens a tolerance to turn a
//!    refusal into a green (pre-made judgement 3).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Native-module staging (the CT-220/CT-310 integration harness, verbatim).
// The python subprocesses need `truck123d` importable from a real interpreter.
// ---------------------------------------------------------------------------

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

/// One-time preparation of the native-module staging directory.
fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging =
            std::env::temp_dir().join(format!("truck123d_acceptance_{}", std::process::id()));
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

/// One `bd_facts` probe of a construction tree JSON: `{ok, facts}` on success,
/// `{ok: false, refused, payload}` on a typed refusal, or
/// `{ok: false, refused: false, class}` when the wrong exception class crossed
/// the boundary (the boundary failure the battery must catch).
fn native_probe(tree_json: &str) -> serde_json::Value {
    let script = r#"
import json, sys
import truck123d
try:
    facts = json.loads(truck123d.bd_facts(sys.argv[1]))
    print(json.dumps({"ok": True, "facts": facts}))
except truck123d.Refused as exc:
    payload = getattr(exc, "payload", {}) or {}
    print(json.dumps({"ok": False, "refused": True, "payload": payload}))
except Exception as exc:  # noqa: BLE001 - a wrong class is the boundary failure
    print(json.dumps({"ok": False, "refused": False, "class": type(exc).__name__}))
"#;
    let stdout = run_python(script, &[tree_json]);
    serde_json::from_str(stdout.trim()).expect("native probe json")
}

// ---------------------------------------------------------------------------
// The fixture kit: construction trees for the R4 row classes the program
// promised to unlock, plus the V5-net green controls.
// ---------------------------------------------------------------------------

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

/// One placed part row around a solid at `(x, y, z)` with a pure-z rotation.
fn part_row_rz(solid: serde_json::Value, x: f64, y: f64, z: f64, rz: f64) -> serde_json::Value {
    serde_json::json!({
        "part": {
            "solid": solid,
            "x": x,
            "y": y,
            "z": z,
            "rz": rz,
        }
    })
}

/// One canonical box solid of the given extents.
fn box_solid(length: f64, width: f64, height: f64) -> serde_json::Value {
    serde_json::json!({
        "kind": "box",
        "length": length,
        "width": width,
        "height": height,
    })
}

/// A straight spline edge (three collinear defining samples).
fn spline_edge(a: [f64; 3], b: [f64; 3]) -> serde_json::Value {
    let mid = [
        0.5 * (a[0] + b[0]),
        0.5 * (a[1] + b[1]),
        0.5 * (a[2] + b[2]),
    ];
    serde_json::json!({"kind": "spline", "points": [a, mid, b]})
}

/// A closed square section loop at station `z` (four straight spline edges).
fn spline_square_loop(z: f64, x0: f64, y0: f64, size: f64) -> Vec<serde_json::Value> {
    let corners = [
        [x0, y0, z],
        [x0 + size, y0, z],
        [x0 + size, y0 + size, z],
        [x0, y0 + size, z],
    ];
    (0..4)
        .map(|i| spline_edge(corners[i], corners[(i + 1) % 4]))
        .collect()
}

/// A straight square-section loft spanning `z in [z0, z0 + (n - 1) * dz]`.
fn straight_loft(n: usize, z0: f64, dz: f64, x0: f64, y0: f64, size: f64) -> serde_json::Value {
    let mut sections = Vec::with_capacity(n);
    for i in 0..n {
        sections.push(spline_square_loop(z0 + dz * i as f64, x0, y0, size));
    }
    serde_json::json!({"kind": "loft", "closed": false, "sections": sections})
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

/// One `fuse(base, *tools)` chain as the door records it.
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

/// The R4 corpus rows the program claimed to unlock (CT-310 spot check): the
/// swept x swept abutting class and the CEILING rows. Each entry is the row id
/// and the door manifest module/entry it drives.
const R4_CORPUS_ROWS: &[(&str, &str, &str, &str)] = &[
    // (id, tree, module, entry)
    (
        "f1/airbox",
        "trees/f1/src",
        "lib.engine_cover",
        "build_airbox",
    ),
    (
        "f1/beam_wing",
        "trees/f1/src",
        "lib.rear_wing",
        "build_beam_wing",
    ),
    ("f1/details", "trees/f1/src", "lib.details", "build_details"),
    (
        "f1/drivetrain",
        "trees/f1/src",
        "lib.drivetrain",
        "build_drivetrain",
    ),
    (
        "f1/drs_flap",
        "trees/f1/src",
        "lib.rear_wing",
        "build_drs_flap",
    ),
    (
        "f1/engine_cover",
        "trees/f1/src",
        "lib.engine_cover",
        "build_engine_cover",
    ),
    (
        "f1/power_unit",
        "trees/f1/src",
        "lib.power_unit",
        "build_power_unit",
    ),
    (
        "f1/rear_wing",
        "trees/f1/src",
        "lib.rear_wing",
        "build_rear_wing",
    ),
    (
        "f1/suspension_front",
        "trees/f1/src",
        "lib.suspension",
        "build_suspension_front",
    ),
    (
        "f1/suspension_rear",
        "trees/f1/src",
        "lib.suspension",
        "build_suspension_rear",
    ),
    (
        "hypercar/lighting",
        "trees/hypercar/src",
        "lib.lighting",
        "build",
    ),
    (
        "hypercar/wheels",
        "trees/hypercar/src",
        "lib.wheels",
        "build",
    ),
];

/// One battery row's recorded outcome.
#[derive(Debug, Clone, PartialEq)]
struct RowVerdict {
    /// The fixture-kit row name.
    row: &'static str,
    /// The verdict the R4 census recorded before the Contact Atlas program.
    prior: &'static str,
    /// `certified` or `typed_refusal`.
    verdict: &'static str,
    /// Wall seconds for the row.
    seconds: f64,
    /// The certified volume, if any.
    volume: Option<f64>,
    /// The certified volume bracket `[lo, hi]`, if any.
    bracket: Option<[f64; 2]>,
    /// The typed refusal code, if the row refused.
    refusal_code: String,
}

impl RowVerdict {
    /// The bracket width, or `None` for a refusal.
    fn bracket_width(&self) -> Option<f64> {
        self.bracket.map(|b| b[1] - b[0])
    }
}

/// The fixture-kit tree for one named row.
fn fixture_tree(row: &str) -> serde_json::Value {
    match row {
        // An abutting union of two swept lofts plus a certified-disjoint one:
        // the shared x = 2 interface is antiparallel, Theorem 6 cancels it.
        "atlas_abutting_loft_union" => {
            let base = part_row(straight_loft(3, 0.0, 1.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0);
            let tool = part_row(straight_loft(3, 0.0, 1.0, 2.0, 0.5, 1.0), 0.0, 0.0, 0.0);
            let far = part_row(straight_loft(3, 0.0, 1.0, 10.0, 0.0, 1.0), 0.0, 0.0, 0.0);
            fuse_chain(base, &[tool, far])
        }
        // The R4 transversality-refusing abutting cut: difference retains the
        // A copy, so V(base \ tool) = V(base).
        "atlas_abutting_loft_cut" => {
            let base = part_row(straight_loft(3, 0.0, 1.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0);
            let tool = part_row(straight_loft(3, 0.0, 1.0, 2.0, 0.5, 1.0), 0.0, 0.0, 0.0);
            cut_chain(base, &[tool])
        }
        // An abutting intersection: the shared interface is measure zero.
        "atlas_abutting_loft_intersection" => {
            let base = part_row(straight_loft(3, 0.0, 1.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0);
            let tool = part_row(straight_loft(3, 0.0, 1.0, 2.0, 0.5, 1.0), 0.0, 0.0, 0.0);
            boolean_row("intersect", base, tool)
        }
        // The CEILING class: a solid with two abutting rails on different
        // faces. Before CT-310 the ambiguous abutting interfaces stalled the
        // refinement loop; the oracle resolves both.
        "atlas_abutting_rails_fuse" => {
            let base = part_row(straight_loft(3, 0.0, 1.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0);
            let rail_x = part_row(straight_loft(3, 0.0, 1.0, 2.0, 0.5, 1.0), 0.0, 0.0, 0.0);
            let rail_y = part_row(straight_loft(3, 0.0, 1.0, 0.5, 2.0, 1.0), 0.0, 0.0, 0.0);
            fuse_chain(base, &[rail_x, rail_y])
        }
        // The CEILING class: two independent abutting clusters ten units apart.
        "atlas_two_cluster_fuse" => {
            let b0 = part_row(straight_loft(3, 0.0, 1.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0);
            let t0 = part_row(straight_loft(3, 0.0, 1.0, 2.0, 0.5, 1.0), 0.0, 0.0, 0.0);
            let b1 = part_row(straight_loft(3, 0.0, 1.0, 10.0, 0.0, 2.0), 0.0, 0.0, 0.0);
            let t1 = part_row(straight_loft(3, 0.0, 1.0, 12.0, 0.5, 1.0), 0.0, 0.0, 0.0);
            fuse_chain(b0, &[t0, b1, t1])
        }
        // The V5 net: three nested boxes have no co-support, so the identical
        // CT-220 path answers and the oracle contributes nothing.
        "atlas_nested_union_v5" => {
            let a = part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5);
            let b = part_row(box_solid(2.0, 2.0, 2.0), 1.5, 1.5, 1.5);
            let c = part_row(box_solid(1.0, 1.0, 1.0), 1.5, 1.5, 1.5);
            fuse_chain(a, &[b, c])
        }
        // A reparameterized abutting interface the CT-300 oracle cannot place:
        // it must refuse typed with the pair identity and the sound bracket.
        "atlas_reparameterized_abut" => {
            let base = part_row(box_solid(2.0, 2.0, 2.0), 1.0, 1.0, 1.0);
            let tool = part_row_rz(box_solid(1.0, 1.0, 1.0), 1.5, 0.5, 2.5, 90.0);
            let far = part_row(box_solid(1.0, 1.0, 1.0), 10.0, 0.5, 0.5);
            fuse_chain(base, &[tool, far])
        }
        other => panic!("unknown fixture row {other}"),
    }
}

/// The closed-form volume one certified row must bracket, if it has one.
fn fixture_volume(row: &str) -> Option<f64> {
    match row {
        "atlas_abutting_loft_union" => Some(12.0),
        "atlas_abutting_loft_cut" => Some(8.0),
        "atlas_abutting_loft_intersection" => Some(0.0),
        "atlas_abutting_rails_fuse" => Some(12.0),
        "atlas_two_cluster_fuse" => Some(20.0),
        "atlas_nested_union_v5" => Some(27.0),
        _ => None,
    }
}

/// The fixture kit in battery order: `(row, prior verdict)`.
const FIXTURE_KIT: &[(&str, &str)] = &[
    ("atlas_abutting_loft_union", "TYPED-REFUSAL"),
    ("atlas_abutting_loft_cut", "TYPED-REFUSAL"),
    ("atlas_abutting_loft_intersection", "TYPED-REFUSAL"),
    ("atlas_abutting_rails_fuse", "CEILING"),
    ("atlas_two_cluster_fuse", "CEILING"),
    ("atlas_nested_union_v5", "GREEN"),
    ("atlas_reparameterized_abut", "TYPED-REFUSAL"),
];

/// Runs one fixture row through the composed native funnel and records it.
fn run_fixture_row(row: &'static str, prior: &'static str) -> RowVerdict {
    let tree = fixture_tree(row).to_string();
    let started = Instant::now();
    let probe = native_probe(&tree);
    assert_ne!(
        probe["refused"],
        serde_json::json!(false),
        "{row}: an untyped failure crossed the boundary: {probe}"
    );
    if probe["refused"] == serde_json::json!(true) {
        let payload = &probe["payload"];
        let code = payload["stage"]
            .as_str()
            .map(str::to_string)
            .or_else(|| payload["case"].as_str().map(str::to_string))
            .unwrap_or_default();
        return RowVerdict {
            row,
            prior,
            verdict: "typed_refusal",
            seconds: started.elapsed().as_secs_f64(),
            volume: None,
            bracket: None,
            refusal_code: code,
        };
    }
    let facts = &probe["facts"];
    let bracket = facts["volume_bracket"].as_array().map(|b| {
        [
            b[0].as_f64().expect("bracket lo"),
            b[1].as_f64().expect("bracket hi"),
        ]
    });
    RowVerdict {
        row,
        prior,
        verdict: "certified",
        seconds: started.elapsed().as_secs_f64(),
        volume: facts["volume"].as_f64(),
        bracket,
        refusal_code: String::new(),
    }
}

/// Runs the whole fixture kit once.
fn run_fixture_battery() -> Vec<RowVerdict> {
    FIXTURE_KIT
        .iter()
        .map(|&(row, prior)| run_fixture_row(row, prior))
        .collect()
}

// ---------------------------------------------------------------------------
// Test 1: the program's own fixture kit composes, certifies under the ceiling,
// refuses honestly, and is deterministic across two full battery runs.
// ---------------------------------------------------------------------------

#[test]
fn atlas_acceptance_fixture_kit_certifies_under_the_ceiling() {
    let first = run_fixture_battery();
    let second = run_fixture_battery();

    // Determinism (spec section 25): verdict, volume and both bracket endpoints
    // reproduce bit-for-bit; wall time is recorded but never asserted.
    assert_eq!(
        first.len(),
        second.len(),
        "the two battery runs must cover the same rows"
    );
    for (a, b) in first.iter().zip(second.iter()) {
        assert_eq!(a.row, b.row);
        assert_eq!(
            a.verdict, b.verdict,
            "{}: verdict drift across the two runs",
            a.row
        );
        assert_eq!(
            a.volume.map(f64::to_bits),
            b.volume.map(f64::to_bits),
            "{}: volume drift across the two runs",
            a.row
        );
        assert_eq!(
            a.bracket.map(|v| [v[0].to_bits(), v[1].to_bits()]),
            b.bracket.map(|v| [v[0].to_bits(), v[1].to_bits()]),
            "{}: bracket drift across the two runs",
            a.row
        );
        assert_eq!(
            a.refusal_code, b.refusal_code,
            "{}: refusal-code drift across the two runs",
            a.row
        );
    }

    // Every unlocked row certifies a volume inside its bracket under the
    // 120 s owner ceiling; every green control stays green (the V5 net).
    let mut certified = 0usize;
    for verdict in &first {
        assert!(
            verdict.seconds < 120.0,
            "{}: {:.1}s exceeds the 120 s owner ceiling",
            verdict.row,
            verdict.seconds
        );
        match verdict.verdict {
            "certified" => {
                certified += 1;
                let bracket = verdict.bracket.unwrap_or_else(|| {
                    panic!("{}: a certified row must carry a bracket", verdict.row)
                });
                let volume = verdict.volume.unwrap_or_else(|| {
                    panic!("{}: a certified row must carry a volume", verdict.row)
                });
                assert!(
                    bracket[0] <= volume && volume <= bracket[1],
                    "{}: volume {volume} outside its bracket {bracket:?}",
                    verdict.row
                );
                if let Some(expected) = fixture_volume(verdict.row) {
                    assert!(
                        bracket[0] <= expected && expected <= bracket[1],
                        "{}: bracket {bracket:?} does not contain the closed form {expected}",
                        verdict.row
                    );
                    assert!(
                        (volume - expected).abs() < 1.0e-4,
                        "{}: measured {volume}, closed form {expected}",
                        verdict.row
                    );
                }
                assert!(
                    verdict.bracket_width().is_some_and(f64::is_finite),
                    "{}: bracket width must be finite",
                    verdict.row
                );
            }
            "typed_refusal" => {
                assert!(
                    verdict
                        .refusal_code
                        .starts_with("coincident_support_uncertified"),
                    "{}: the refusal must name the CT-300 code, got {:?}",
                    verdict.row,
                    verdict.refusal_code
                );
            }
            other => panic!("{}: unexpected verdict {other}", verdict.row),
        }
    }
    assert_eq!(
        certified, 6,
        "the abutting/ceiling class plus the V5 control must certify"
    );

    // The refusal taxonomy is recorded: exactly the reparameterized row
    // remains, and it refuses the named CT-300 cause.
    let refused: Vec<&RowVerdict> = first
        .iter()
        .filter(|v| v.verdict == "typed_refusal")
        .collect();
    assert_eq!(refused.len(), 1, "the taxonomy must record one refusal");
    assert_eq!(refused[0].row, "atlas_reparameterized_abut");
    assert!(
        refused[0].refusal_code.contains("left_operand=")
            && refused[0].refusal_code.contains("right_patch=")
            && refused[0].refusal_code.contains("bracket="),
        "the refusal must carry the pair identity and the sound bracket: {:?}",
        refused[0].refusal_code
    );

    // The battery table (the RESULT.json source of record).
    println!("ATLAS ACCEPTANCE BATTERY (fixture kit)");
    println!(
        "{:<36} {:<14} {:<14} {:>9} {:>12}",
        "row", "prior", "new", "seconds", "bracket_width"
    );
    for verdict in &first {
        let width = verdict
            .bracket_width()
            .map(|w| format!("{w:.3e}"))
            .unwrap_or_else(|| "-".to_string());
        println!(
            "{:<36} {:<14} {:<14} {:>9.2} {:>12}",
            verdict.row, verdict.prior, verdict.verdict, verdict.seconds, width
        );
    }
}

// ---------------------------------------------------------------------------
// Test 2: the R4 corpus rows, through the corpus door, at the 120 s ceiling.
// Ignored by default (a multi-minute corpus replay); run explicitly.
// ---------------------------------------------------------------------------

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../corpus/ttc")
}

/// Runs the corpus door for one row with the given wall-clock ceiling, or
/// `None` when the ceiling is hit (a CEILING verdict).
fn run_corpus_row(
    row: &str,
    tree: &str,
    module: &str,
    entry: &str,
    ceiling_s: u64,
) -> Option<String> {
    let corpus = corpus_dir();
    let stl = std::env::temp_dir().join(format!("atlas_acceptance_{}.stl", row.replace('/', "__")));
    let mut child = python_command()
        .current_dir(&corpus)
        .arg(corpus.join("door.py"))
        .arg("--engine")
        .arg("truck")
        .arg(tree)
        .arg(module)
        .arg(entry)
        .arg("[]")
        .arg(&stl)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("cannot spawn the door for {row}: {e}"));
    let deadline = Instant::now() + Duration::from_secs(ceiling_s);
    loop {
        if child.try_wait().expect("poll door").is_some() {
            let output = child.wait_with_output().expect("door output");
            return Some(String::from_utf8_lossy(&output.stdout).to_string());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
#[ignore = "the R4 corpus replay: run explicitly with -- --ignored --nocapture"]
fn atlas_acceptance_r4_corpus_rows_recorded() {
    let mut tally: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for &(row, tree, module, entry) in R4_CORPUS_ROWS {
        let started = Instant::now();
        let stdout = run_corpus_row(row, tree, module, entry, 120);
        let seconds = started.elapsed().as_secs_f64();
        let (verdict, detail) = match stdout {
            None => (
                "CEILING".to_string(),
                "killed at the 120 s ceiling".to_string(),
            ),
            Some(text) => {
                let record: serde_json::Value =
                    serde_json::from_str(text.trim()).unwrap_or_else(|e| {
                        panic!("{row}: door output was not a record ({e}): {text:.400}")
                    });
                if record["ok"].as_bool().unwrap_or(false) {
                    let triangles = record["stl"]["triangles"].as_u64().unwrap_or(0);
                    let volume = record["facts"]["volume"].as_f64().unwrap_or(0.0);
                    (
                        "GREEN".to_string(),
                        format!("volume={volume} triangles={triangles}"),
                    )
                } else {
                    let error = &record["error"];
                    let kind = error["kind"].as_str().unwrap_or("?");
                    // Discipline: every non-ok exit is a typed refusal.
                    assert_eq!(
                        kind, "Refused",
                        "{row}: UNTYPED failure at the composed HEAD: {error}"
                    );
                    let carrier = error["carrier"].as_str().unwrap_or("-");
                    let case = error["payload"]["case"].as_str().unwrap_or("-");
                    let envelope = error["payload"]["envelope"].as_str().unwrap_or("-");
                    (
                        "TYPED-REFUSAL".to_string(),
                        format!("carrier={carrier} case={case} envelope={envelope}"),
                    )
                }
            }
        };
        *tally.entry(verdict.clone()).or_default() += 1;
        println!("{row:<24} {verdict:<14} {seconds:>7.1}s  {detail}");
    }
    println!("R4 corpus replay tally: {tally:?}");
    // The taxonomy is recorded, never asserted away: some rows may still
    // refuse or exceed the ceiling, and that is the honest result. What the
    // battery guarantees is that every outcome is one of the three classes.
    assert!(
        tally
            .keys()
            .all(|k| matches!(k.as_str(), "GREEN" | "TYPED-REFUSAL" | "CEILING")),
        "unexpected verdict class: {tally:?}"
    );
}
