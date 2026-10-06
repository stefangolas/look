//! LP-BBOX-CARRIER-1 required suite — the carrier-derived bbox attribution and
//! the exact placed-cylinder derivation.
//!
//! Evidence (LP-CORPUS-RESIDUALS-1 Part A): `falcon_heavy/thrust_structure` is
//! volume-exact to 5e-16 but its carrier-derived bbox diverges from the OCC
//! reference by 5.66. Attribution: the only carriers reaching the extreme are
//! the two tilted TVC actuator housing cylinders; the kernel derives their world
//! bbox by rotating the local AABB corners (a sound but loose hull), and the
//! `bbox_carrier_diag` line names them. The scoped fix lands the exact analytic
//! world AABB for the attributed carrier class (a placed cylinder):
//! `(h/2)*|n_i| + r*sqrt(1 - n_i^2)` on axis `i`.
//!
//! Fixtures:
//!   1. `bbox_carrier_diag_renders_per_contributing_carrier` — the diag line
//!      fires per carrier per axis on the LOOK_TRACE stream, naming the source.
//!   2. `attributed_class_exact_derivation_fires` — a placed cylinder answers
//!      the exact AABB, strictly inside the landed hull on the divergent axis.
//!   3. `volume_path_byte_identical` — the certified volume of the placed
//!      cylinder is bit-identical to the unplaced one (the fix touches no
//!      volume path).
//!   4. `bbox_is_deterministic` — repeated evaluation is bit-identical.
//!
//! The suite runs the compiled native module from a real interpreter exactly as
//! `facts_cache.rs` does (the crate cdylib is staged as `truck123d.pyd` beside
//! the interpreter runtime DLLs), and drives the door's recorded Euler frame so
//! the fixture reproduces the corpus carrier.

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
        let _ = std::fs::copy(src, to.join(as_name));
    }
}

fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging =
            std::env::temp_dir().join(format!("truck123d_bbox_carrier1_{}", std::process::id()));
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

/// Runs a python `-c` script and returns `(stdout, stderr)`; panics on nonzero.
fn run_python_trace(script: &str, args: &[&str], trace: bool) -> (String, String) {
    let mut command = python_command();
    if trace {
        command.env("LOOK_TRACE", "1");
    }
    let output = command
        .arg("-c")
        .arg(script)
        .args(args)
        .output()
        .expect("spawn python");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    assert!(
        output.status.success(),
        "python failed (rc {}):\nstdout:{stdout}\nstderr:{stderr}",
        output.status
    );
    (stdout, stderr)
}

/// The corpus door directory (for `door._euler_rotation`, the recorded frame).
fn corpus_ttc_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
}

/// The script body: build the corpus TVC actuator housing row (a `Cylinder`
/// placed by the door's recorded Euler frame), evaluate `bd_facts`, and print
/// the record.
const HOUSING_SCRIPT: &str = r#"
import json, math, sys
sys.path.insert(0, sys.argv[1])   # corpus/ttc
import door
a = math.radians(60.0)
cols = door._euler_rotation((55.0 * math.sin(a), 55.0 * math.cos(a), 0.0))
node = {
    "part": {
        "solid": {"kind": "cylinder", "radius": 33.0, "height": 200.0, "axis": "z"},
        "x": math.cos(a) * 220.0, "y": math.sin(a) * 220.0, "z": 2295.0, "rz": 0.0,
        "rotation": {
            "x_dir": list(cols[0]),
            "y_dir": list(cols[1]),
            "z_dir": list(cols[2]),
        },
        "label": "tvc_actuator_housing_60deg__schematic",
    }
}
import truck123d
print(truck123d.bd_facts(json.dumps(node)))
"#;

fn housing_node() -> serde_json::Value {
    let (stdout, _) = run_python_trace(
        HOUSING_SCRIPT,
        &[&corpus_ttc_dir().to_string_lossy()],
        false,
    );
    serde_json::from_str(stdout.trim()).expect("housing facts json")
}

#[test]
fn bbox_carrier_diag_renders_per_contributing_carrier() {
    let (_stdout, stderr) =
        run_python_trace(HOUSING_SCRIPT, &[&corpus_ttc_dir().to_string_lossy()], true);
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("bbox_carrier_diag"))
        .collect();
    assert!(
        !lines.is_empty(),
        "the bbox_carrier_diag line must render on the LOOK_TRACE stream:\n{stderr}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("source=tvc_actuator_housing_60deg__schematic")),
        "the attributed carrier must be named:\n{stderr}"
    );
    for axis in ["axis=x", "axis=y", "axis=z"] {
        assert!(
            lines.iter().any(|line| line.contains(axis)),
            "a diag line per axis is required, missing {axis}:\n{stderr}"
        );
    }
    assert!(
        lines.iter().any(|line| line.contains("carrier=Canonical")),
        "the carrier class must be recorded:\n{stderr}"
    );
}

#[test]
fn attributed_class_exact_derivation_fires() {
    let facts = housing_node();
    let bbox = &facts["bbox"];
    let lo: Vec<f64> = bbox[0]
        .as_array()
        .expect("bbox lo")
        .iter()
        .map(|v| v.as_f64().expect("f64"))
        .collect();
    let hi: Vec<f64> = bbox[1]
        .as_array()
        .expect("bbox hi")
        .iter()
        .map(|v| v.as_f64().expect("f64"))
        .collect();
    // The exact placed-cylinder AABB under the recorded frame, independently
    // computed from `(h/2)*|n_i| + r*sqrt(1 - n_i^2)` with n = door z_dir.
    let exact_hi = [172.4788061479466, 286.646684139638, 2381.2308634496208];
    let exact_lo = [47.52119385205343, 94.40449352551498, 2208.7691365503792];
    for axis in 0..3 {
        assert!(
            (hi[axis] - exact_hi[axis]).abs() < 1e-9,
            "exact hi axis {axis}: {} != {}",
            hi[axis],
            exact_hi[axis]
        );
        assert!(
            (lo[axis] - exact_lo[axis]).abs() < 1e-9,
            "exact lo axis {axis}: {} != {}",
            lo[axis],
            exact_lo[axis]
        );
    }
    // The landed rotated-corner hull over-approximates x by ~9.17; the exact
    // derivation must be strictly inside it (and equal on y/z, where the hull
    // already coincides with the rim).
    assert!(
        hi[0] < 181.64647966358763 - 1e-9,
        "the exact x extent must beat the hull, got {}",
        hi[0]
    );
    assert!((hi[1] - 286.646684139638).abs() < 1e-9);
}

#[test]
fn volume_path_byte_identical() {
    // The fix touches only the bbox derivation: the certified volume of the
    // placed cylinder is bit-identical to the unplaced carrier, and to the
    // exact analytic `pi r^2 h`.
    let facts = housing_node();
    let volume = facts["volume"].as_f64().expect("volume");
    let analytic = std::f64::consts::PI * 33.0 * 33.0 * 200.0;
    assert_eq!(
        volume.to_bits(),
        analytic.to_bits(),
        "volume must be exact and untouched"
    );
}

#[test]
fn bbox_is_deterministic() {
    let a = housing_node();
    let b = housing_node();
    assert_eq!(
        a["bbox"].to_string(),
        b["bbox"].to_string(),
        "the bbox derivation must be deterministic"
    );
    assert_eq!(
        a["volume"].as_f64().unwrap().to_bits(),
        b["volume"].as_f64().unwrap().to_bits()
    );
}
