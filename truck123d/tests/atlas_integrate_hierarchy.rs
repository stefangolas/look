//! CT-210-INTEGRATE-HIERARCHY required suite -- the CT-200 certified BVH and
//! the CT-201 whole-node retirement wired into the boolean dispatch.
//!
//! Build-spec Wave 2 integration. `certify_boolean_volume` indexes each
//! operand's patches by control-hull box, retires the tool subtrees certified
//! entirely outside the base before any per-patch work, and lets only the
//! non-retired patches enter the broad phase and the residual refinement. The
//! certificate records the fast-path stats (`retired_subtrees`,
//! `retired_patches`, `bvh_pairs_visited`), surfaced through `bd_facts`.
//!
//! The suite drives the compiled native module from a real interpreter exactly
//! as `atlas_integrate_fold.rs` / `fuse_fold.rs` do. Geometry expectations are
//! independent closed forms, never re-derived through the door:
//!
//!   (a) a separated tool retires (retired counts > 0) and the bracket is the
//!       base volume (the unretired CT-100 answer);
//!   (b) a fully-contacting tool retires nothing and the bracket is the
//!       analytic difference volume (CT-100 parity);
//!   (c) the CT-000 nested-box fixture kit keeps its analytic verdict.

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
        let staging =
            std::env::temp_dir().join(format!("truck123d_hierarchy_{}", std::process::id()));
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

/// One canonical box solid of the given extents.
fn box_solid(length: f64, width: f64, height: f64) -> serde_json::Value {
    serde_json::json!({
        "kind": "box",
        "length": length,
        "width": width,
        "height": height,
    })
}

/// One placed axis-aligned box whose world span is `[center - half, center +
/// half]` per axis.
fn box_at(extent: f64, x: f64, y: f64, z: f64) -> serde_json::Value {
    part_row(box_solid(extent, extent, extent), x, y, z)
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

/// The `hierarchy` stats object of one native facts record. The dispatch always
/// runs its index, so the object must be present for a boolean top node.
fn hierarchy_stats(facts: &serde_json::Value) -> &serde_json::Value {
    facts
        .get("hierarchy")
        .unwrap_or_else(|| panic!("the boolean dispatch must report hierarchy stats: {facts}"))
}

fn stat_u64(facts: &serde_json::Value, name: &str) -> u64 {
    hierarchy_stats(facts)
        .get(name)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_else(|| panic!("the hierarchy stats must carry {name}: {facts}"))
}

fn volume_of(facts: &serde_json::Value) -> f64 {
    facts["volume"].as_f64().expect("measured volume")
}

fn bracket_contains(facts: &serde_json::Value, value: f64) -> bool {
    let bracket = facts["volume_bracket"]
        .as_array()
        .expect("the record carries a volume bracket");
    let lo = bracket[0].as_f64().expect("bracket lo");
    let hi = bracket[1].as_f64().expect("bracket hi");
    lo <= value && value <= hi
}

// ---------------------------------------------------------------------------
// Test 1: a separated tool retires, and the bracket is the base volume.
// ---------------------------------------------------------------------------

#[test]
fn separated_tool_retires_and_keeps_the_base_bracket() {
    // A = [0,2]^3 (V = 8); B = [10,11]^3, strictly separated. The tool is
    // certified entirely outside the base, so its subtrees retire before any
    // per-patch work and A \ B is exactly V(A) = 8.
    let a = part_row(box_solid(2.0, 2.0, 2.0), 1.0, 1.0, 1.0);
    // B's y/z spans stay strictly inside A's [0,2] extremes, so the
    // EXTREMES-SURVIVE bbox gate passes and the tool is genuinely disjoint.
    let b = box_at(1.0, 10.5, 1.0, 1.0);
    let tree = boolean_row("subtract", a, b).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 8.0).abs() < 1.0e-6,
        "the separated tool leaves V(A) = 8, got {volume}: {facts}"
    );
    assert!(bracket_contains(&facts, 8.0), "{facts}");
    assert!(
        stat_u64(&facts, "retired_subtrees") > 0,
        "the separated tool subtree must retire: {facts}"
    );
    assert!(
        stat_u64(&facts, "retired_patches") > 0,
        "the separated tool patches must retire: {facts}"
    );
}

// ---------------------------------------------------------------------------
// Test 2: a fully-contacting tool retires nothing (CT-100 parity).
// ---------------------------------------------------------------------------

#[test]
fn fully_contacting_tool_retires_nothing() {
    // A = [0,2]^3 (V = 8); B = [0.5,1.5]^3 fully inside A (V = 1). The tool is
    // never certified EntireOutside (it lies inside the base), and the
    // conservative CT-201 rule never certifies EntireInside from a box test, so
    // nothing retires and the bracket is the analytic A \ B = 7.
    let a = part_row(box_solid(2.0, 2.0, 2.0), 1.0, 1.0, 1.0);
    let b = box_at(1.0, 1.0, 1.0, 1.0);
    let tree = boolean_row("subtract", a, b).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 7.0).abs() < 1.0e-6,
        "the nested difference is 8 - 1 = 7, got {volume}: {facts}"
    );
    assert!(bracket_contains(&facts, 7.0), "{facts}");
    assert_eq!(
        stat_u64(&facts, "retired_subtrees"),
        0,
        "a fully-contacting tool retires nothing: {facts}"
    );
    assert_eq!(
        stat_u64(&facts, "retired_patches"),
        0,
        "a fully-contacting tool retires nothing: {facts}"
    );
    assert!(
        stat_u64(&facts, "bvh_pairs_visited") > 0,
        "the broad-phase index must still be visited: {facts}"
    );
}

// ---------------------------------------------------------------------------
// Test 3: the CT-000 nested-box fixture kit keeps its analytic verdict.
// ---------------------------------------------------------------------------

#[test]
fn ct000_nested_fixture_matches_the_analytic_volume() {
    // The CT-000 fixture kit's nested-box composition: A = [0,3]^3 (V = 27),
    // B = [0.5,2.5]^3 (V = 8). A \ B is 19. The fast path is inert (the tool
    // is inside the base), so this is the landed CT-100 bracket.
    let a = part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5);
    let b = part_row(box_solid(2.0, 2.0, 2.0), 1.5, 1.5, 1.5);
    let tree = boolean_row("subtract", a, b).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 19.0).abs() < 1.0e-6,
        "the CT-000 nested fixture is 27 - 8 = 19, got {volume}: {facts}"
    );
    assert!(bracket_contains(&facts, 19.0), "{facts}");
    assert_eq!(stat_u64(&facts, "retired_patches"), 0, "{facts}");
}
