//! WAVE-3-EXTRACTION-ARM required suite — the swept-cell extraction arm of the
//! drop-in executor binding (`truck123d/tests/wave3_extraction_arm.rs`, the
//! crate test file booked by the packet).
//!
//! The WAVE-3-DISCRIMINATOR verdict (H1) found the eight pre-census rows
//! refusing because the cell table admits their funnel-carrier pairs while the
//! extraction stage had no arm for two measured sweep classes: the Revolved
//! (spline-profile `Lathe`) carrier and the rounded-section spline loft (the
//! corpus `RectangleRounded` four-line + four-arc section). The arm lands in
//! `bd_bridge.rs`; this suite drives it through the compiled native module and
//! asserts:
//!
//! 1. `rounded_section_loft_reaches_the_funnel` — a `fuse` of two rounded
//!    lofts extracts and reaches the instrumented funnel stages: the outcome
//!    is either a certified bracket or the typed downstream refusal that names
//!    the next blocker (never the extraction refusal).
//! 2. `spline_lathe_cylinder_reaches_the_funnel` — the corner rows'
//!    `lathe * cylinder` cut extracts (both operands) and reaches the funnel.
//! 3. `unsupported_swept_class_refuses_typed` — a class the arm cannot build
//!    (a closed rounded loft) still refuses typed with the exact
//!    `non_canonical_carrier` extraction refusal.
//! 4. `extraction_is_deterministic_across_runs` — the rounded fixture's
//!    outcome (facts or typed refusal payload) is identical across two runs.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The absolute path of the corpus `ttc` directory.
fn corpus_ttc_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
}

/// One-time preparation of the native-module staging directory (python
/// subprocesses need `truck123d` importable from a real interpreter). Mirrors
/// the sibling integration suites: the crate cdylib is copied as
/// `truck123d.pyd` beside the interpreter runtime DLLs.
fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging =
            std::env::temp_dir().join(format!("truck123d_wave3_extract_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).expect("staging dir");
        copy_if_present(deps, "truck123d.dll", &staging, "truck123d.pyd");
        let python_prefix = python_prefix();
        for dll in [
            "python3.dll",
            "python314.dll",
            "vcruntime140.dll",
            "vcruntime140_1.dll",
        ] {
            copy_from_dir(python_prefix, dll, &staging);
        }
        if let Some(libunwind) = find_on_path("libunwind.dll") {
            let _ = std::fs::copy(libunwind, staging.join("libunwind.dll"));
        }
        staging
    })
}

/// The `python` interpreter prefix (mirrors the embedded suites' bootstrap).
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

/// Searches PATH for `name`, returning the first match's path.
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

/// Runs the arm probe script in a real python process against the staged native
/// module and returns the parsed JSON summary.
fn run_arm_probe() -> serde_json::Value {
    let output = python_command()
        .arg("-c")
        .arg(ARM_PROBE)
        .arg(corpus_ttc_dir())
        .output()
        .expect("spawn extraction-arm python");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(
        output.status.success(),
        "extraction-arm probe failed (rc {}):\nstdout:{}\nstderr:{}",
        output.status,
        stdout,
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_str(stdout.trim()).expect("extraction-arm probe json")
}

/// The Python probe: builds the synthetic fixtures for the measured sweep
/// classes, runs each through `bd_facts`, and reports the outcome (facts or the
/// typed refusal payload) plus a determinism pair.
const ARM_PROBE: &str = r#"
import json, sys
import truck123d

sys.path.insert(0, sys.argv[1])


def rrect_section(z, a, b, r):
    def pt(x, y):
        return [x, y, z]

    def arc(cx, cy, s, e):
        return {"kind": "arc", "center": [cx, cy, z], "radius": r,
                "normal": [0.0, 0.0, 1.0], "x_dir": [1.0, 0.0, 0.0],
                "start_angle": s, "end_angle": e}

    def line(p, q):
        return {"kind": "line", "a": pt(*p), "b": pt(*q)}

    return [
        line((-a + r, -b), (a - r, -b)),
        arc(a - r, -b + r, -90.0, 0.0),
        line((a, -b + r), (a, b - r)),
        arc(a - r, b - r, 0.0, 90.0),
        line((a - r, b), (-a + r, b)),
        arc(-a + r, b - r, 90.0, 180.0),
        line((-a, b - r), (-a, -b + r)),
        arc(-a + r, -b + r, 180.0, 270.0),
    ]


def part(solid, x=0.0):
    return {"part": {"solid": solid, "x": x, "y": 0.0, "z": 0.0, "rz": 0.0}}


def loft(sections, closed=False):
    return {"kind": "loft", "closed": closed, "sections": sections}


sec0 = rrect_section(0.0, 30.0, 20.0, 5.0)
sec1 = rrect_section(40.0, 30.0, 20.0, 5.0)
rounded = {"boolean": {"mode": "union",
                       "a": part(loft([sec0, sec1]), x=0.0),
                       "b": part(loft([sec0, sec1]), x=200.0)}}

lathe = {"kind": "lathe", "arc_deg": 360.0, "profile": [
    {"kind": "spline", "points": [[20.0, 0.0], [38.0, 18.0], [62.0, 18.0], [80.0, 0.0]]},
    {"kind": "line", "a": [80.0, 0.0], "b": [90.0, 0.0]},
    {"kind": "spline", "points": [[90.0, 0.0], [72.0, 18.0], [48.0, 18.0], [30.0, 0.0]]},
    {"kind": "line", "a": [30.0, 0.0], "b": [20.0, 0.0]},
]}
cyl = {"kind": "cylinder", "radius": 10.0, "height": 100.0, "axis": "z"}
lathe_tree = {"boolean": {"mode": "subtract", "a": part(lathe), "b": part(cyl)}}

# The negative control: a closed rounded loft is a funnel carrier the arm
# cannot build, so it must keep the typed extraction refusal.
unsupported = {"boolean": {"mode": "union",
                           "a": part(loft([sec0, sec1], closed=True)),
                           "b": part(cyl)}}


def outcome(tree):
    try:
        facts = json.loads(truck123d.bd_facts(json.dumps(tree)))
        return {"status": "ok", "facts": facts}
    except truck123d.Refused as exc:
        return {"status": "refused", "payload": getattr(exc, "payload", None)}
    except truck123d.Unresolved as exc:
        return {"status": "unresolved", "payload": getattr(exc, "payload", None)}


def strip(outcome_value):
    if outcome_value.get("status") == "ok":
        facts = dict(outcome_value["facts"])
        facts.pop("timing", None)
        return json.dumps({"status": "ok", "facts": facts}, sort_keys=True)
    return json.dumps(outcome_value, sort_keys=True)


summary = {
    "rounded": outcome(rounded),
    "lathe": outcome(lathe_tree),
    "unsupported": outcome(unsupported),
    "det_1": strip(outcome(rounded)),
    "det_2": strip(outcome(rounded)),
}
print(json.dumps(summary))
"#;

/// The measured-class outcome must have passed extraction: either it answered,
/// or it refused at a downstream funnel stage (`stage` present). The extraction
/// refusal (`non_canonical_carrier`, no `stage`) is the failure this suite
/// exists to catch.
fn assert_reached_funnel(label: &str, outcome: &serde_json::Value) {
    match outcome["status"].as_str() {
        Some("ok") => {}
        Some("refused") | Some("unresolved") => {
            let payload = &outcome["payload"];
            let envelope = payload["envelope"].as_str().unwrap_or("");
            let stage = payload["stage"].as_str();
            assert!(
                stage.is_some() || envelope != "non_canonical_carrier",
                "{label} must reach the funnel, not the extraction refusal: {outcome}"
            );
        }
        other => panic!("{label}: unexpected outcome status {other:?}: {outcome}"),
    }
}

#[test]
fn rounded_section_loft_reaches_the_funnel() {
    let summary = run_arm_probe();
    assert_reached_funnel("rounded-section loft", &summary["rounded"]);
}

#[test]
fn spline_lathe_cylinder_reaches_the_funnel() {
    let summary = run_arm_probe();
    assert_reached_funnel("spline-profile lathe * cylinder", &summary["lathe"]);
}

#[test]
fn unsupported_swept_class_refuses_typed() {
    let summary = run_arm_probe();
    let outcome = &summary["unsupported"];
    assert_eq!(
        outcome["status"].as_str(),
        Some("refused"),
        "a closed rounded loft must refuse typed: {outcome}"
    );
    assert_eq!(
        outcome["payload"]["envelope"].as_str(),
        Some("non_canonical_carrier"),
        "the unsupported class keeps the typed extraction refusal: {outcome}"
    );
}

#[test]
fn extraction_is_deterministic_across_runs() {
    let summary = run_arm_probe();
    assert_eq!(
        summary["det_1"], summary["det_2"],
        "the extraction outcome must be deterministic across runs"
    );
}
