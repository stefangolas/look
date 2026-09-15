//! FHC-G17-TRIM-PRISM-EXTRUDE-ADMISSION required suite -- the unary
//! trimmed-prism extrude admission.
//!
//! The R4 census refused two rows at a UNARY construction (not a boolean
//! pair): `f1/engine_cover`'s `_sill_cutter` and `hypercar/aero`'s `_xz_band`
//! record a `trim_prism` row whose boundary is a closed planar loop made of
//! line edges (the recorded `profile`) plus one or more spline runs (the
//! concatenated `trim_curve` samples) and refuse
//! `E_UNSUPPORTED_ENVELOPE / non_canonical_carrier` at `extrude` /
//! `trim_prism`. This packet admits that shape: the kernel reconstructs the
//! closed boundary ring, certifies the exact prism over it (area x height,
//! the exact local AABB, the deterministic swept mesh) and classifies it as a
//! swept carrier so a composition path consumes the same certified extraction
//! as every other swept carrier.
//!
//! Tests:
//!
//! 1. `trimmed_notch_profile_volume_is_the_rectilinear_difference` -- a
//!    rectangular profile minus a rectangular notch, whose free edge is a
//!    recorded spline run, extrudes a known height: the certified bracket is
//!    exact and equals the rectilinear area difference times the height, and
//!    the deterministic mesh is non-empty.
//! 2. `negative_amount_mirrors_the_sweep` -- the `hypercar/aero` negative
//!    `bd.extrude(face, amount=-h)` form certifies the same exact volume as
//!    its positive mirror (the sweep direction, not the envelope).
//! 3. `uncertifiable_trim_record_refuses_typed` -- a line base with a
//!    disconnected interior trim loop and no pullback net refuses typed
//!    naming the constructive missing piece (`construct_refused`), never a
//!    silent fallback or a bare envelope.
//! 4. `corpus_unary_trim_prism_rows_clear_the_extrude_admission` -- the two
//!    R4 rows no longer refuse at `extrude` / `trim_prism` through the door.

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

/// The absolute path of the corpus door script.
fn door_path() -> PathBuf {
    corpus_ttc_dir().join("door.py")
}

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
            std::env::temp_dir().join(format!("truck123d_fhc_g17_{}", std::process::id()));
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

/// The native `bd_stl` of one construction tree JSON; returns the emitted
/// triangle count.
fn native_stl_triangles(tree_json: &str) -> u64 {
    let stl = std::env::temp_dir().join(format!("ttc_fhc_g17_{}.stl", std::process::id()));
    let _ = std::fs::remove_file(&stl);
    let script = r#"
import sys
import truck123d
truck123d.bd_stl(sys.argv[1], sys.argv[2], None)
"#;
    run_python(script, &[tree_json, stl.to_str().expect("stl path")]);
    let bytes = std::fs::read(&stl).expect("stl emitted");
    let _ = std::fs::remove_file(&stl);
    if bytes.len() < 84 {
        return 0;
    }
    u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as u64
}

/// Runs the corpus door with `--engine truck` over one tree/module/entry.
fn run_truck_door(tree: &str, module: &str, entry: &str, args_json: &str) -> serde_json::Value {
    let stl = std::env::temp_dir().join(format!(
        "ttc_fhc_g17_door_{}_{}.stl",
        std::process::id(),
        entry
    ));
    let _ = std::fs::remove_file(&stl);
    let output = python_command()
        .arg(door_path())
        .arg("--engine")
        .arg("truck")
        .arg(corpus_ttc_dir().join("trees").join(tree).join("src"))
        .arg(module)
        .arg(entry)
        .arg(args_json)
        .arg(&stl)
        .output()
        .expect("spawn truck door");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let record: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("door json for {entry}: {e}\n{stdout}"));
    let _ = std::fs::remove_file(&stl);
    record
}

/// One recorded line edge.
fn line(a: [f64; 3], b: [f64; 3]) -> serde_json::Value {
    serde_json::json!({"kind": "line", "a": a, "b": b})
}

/// The R4 unary shape: a `10 x 6` rectangle minus a `2 x 1` rectangular notch,
/// whose free left edge `(0, 6) -> (0, 0)` is recorded as one spline run with
/// the interior sample `(0, 3)`. The boundary is the recorded line edges plus
/// that spline run; the area is the rectilinear difference `60 - 2 = 58`.
fn notched_trim_prism_row(amount: f64, both: bool) -> String {
    let profile = vec![
        line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
        line([10.0, 0.0, 0.0], [10.0, 6.0, 0.0]),
        line([10.0, 6.0, 0.0], [6.0, 6.0, 0.0]),
        line([6.0, 6.0, 0.0], [6.0, 5.0, 0.0]),
        line([6.0, 5.0, 0.0], [4.0, 5.0, 0.0]),
        line([4.0, 5.0, 0.0], [4.0, 6.0, 0.0]),
        line([4.0, 6.0, 0.0], [0.0, 6.0, 0.0]),
    ];
    let trim_curve = vec![[0.0, 6.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 0.0]];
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

#[test]
fn trimmed_notch_profile_volume_is_the_rectilinear_difference() {
    // The rectilinear area difference (60 - 2) times the swept height (2).
    let expected = 58.0 * 2.0;
    let tree = notched_trim_prism_row(2.0, false);
    let facts = native_facts(&tree);
    assert_eq!(facts["solid_count"], 1, "the mixed trim-prism is one solid");
    let bracket = facts["volume_bracket"].as_array().expect("bracket");
    let lo = bracket[0].as_f64().expect("lo");
    let hi = bracket[1].as_f64().expect("hi");
    assert_eq!(
        lo, hi,
        "the reconstructed boundary certifies exactly: {facts}"
    );
    assert!(
        (lo - expected).abs() <= 1.0e-9 * expected.abs().max(1.0), // H-3 same-line opt-out: exact analytic integer volume
        "certified volume {lo} must equal the rectilinear difference {expected}"
    );
    assert!(
        native_stl_triangles(&tree) > 0,
        "the admitted prism must emit a non-empty STL"
    );
}

#[test]
fn negative_amount_mirrors_the_sweep() {
    // The corpus `hypercar/aero` `bd.extrude(face, amount=-h)` form: the sweep
    // direction is not an envelope question. The exact volume is the same as
    // its positive mirror.
    let positive = native_facts(&notched_trim_prism_row(2.0, false));
    let negative = native_facts(&notched_trim_prism_row(-2.0, false));
    let pos = positive["volume"].as_f64().expect("positive volume");
    let neg = negative["volume"].as_f64().expect("negative volume");
    assert!(
        (pos - neg).abs() <= 1.0e-9 * pos.abs().max(1.0), // H-3 same-line opt-out: exact analytic integer volume
        "the mirrored sweep certifies the same volume ({pos} vs {neg})"
    );
}

#[test]
fn uncertifiable_trim_record_refuses_typed() {
    // A line base with a disconnected interior trim loop and no pullback net
    // cannot be chained into the base boundary. The admission refuses typed
    // naming the constructive missing piece (`construct_refused`), never a
    // silent fallback and never a bare `non_canonical_carrier`.
    let tree = serde_json::json!({
        "part": {
            "solid": {
                "kind": "trim_prism",
                "profile": [
                    line([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
                    line([1.0, 0.0, 0.0], [1.0, 1.0, 0.0]),
                    line([1.0, 1.0, 0.0], [0.0, 1.0, 0.0]),
                    line([0.0, 1.0, 0.0], [0.0, 0.0, 0.0])
                ],
                "amount": 1.0,
                "both": false,
                "trim_curve": [
                    [0.25, 0.25, 0.0],
                    [0.75, 0.25, 0.0],
                    [0.75, 0.75, 0.0],
                    [0.25, 0.75, 0.0],
                    [0.25, 0.25, 0.0]
                ],
                "trim_net": [],
                "tolerance": 1.0e-3
            },
            "x": 0.0,
            "y": 0.0,
            "z": 0.0,
            "rz": 0.0
        }
    })
    .to_string();
    let refusal = native_refusal_payload(&tree);
    assert_eq!(refusal["kind"], "Refused", "must refuse typed: {refusal}");
    assert_eq!(
        refusal["payload"],
        serde_json::json!({
            "case": "unsupported_envelope",
            "envelope": "construct_refused",
        }),
        "the missing boundary piece is named: {refusal}"
    );
}

#[test]
fn corpus_unary_trim_prism_rows_clear_the_extrude_admission() {
    // The two R4 rows refused a UNARY construction at `extrude` / `trim_prism`.
    // After admission they either construct end to end or progress to their
    // next honest carrier (a boolean pair), never back to the extrude refusal.
    for (tree, module, entry) in [
        ("f1", "lib.engine_cover", "build_engine_cover"),
        ("hypercar", "lib.aero", "build"),
    ] {
        let record = run_truck_door(tree, module, entry, "[]");
        if record["ok"] == serde_json::json!(true) {
            continue;
        }
        let error = &record["error"];
        assert!(
            !(error["verb"] == "extrude" && error["carrier"] == "trim_prism"),
            "{entry} must clear the unary trim-prism extrude admission: {record}"
        );
    }
}
