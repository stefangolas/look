//! CT-310-INTEGRATE-COSUPPORT required suite -- the CT-300 co-support oracle
//! wired into boolean admission.
//!
//! Build-spec Wave 3 integration. Candidate patch pairs consult the CT-300
//! oracle BEFORE the transversality gate and refinement (pre-made judgement 1):
//!
//! * a pair certified `Resolved` with an antiparallel interface is an abutting
//!   contact -- Theorem 6 gives the shared interface exactly zero flux for
//!   union/intersection and the A copy for difference, so it exits the
//!   refinement queue and the operands' own volumes answer the fold
//!   analytically;
//! * an uncertifiable pair (`UnknownPositiveAreaOverlap`) refuses typed
//!   `CoincidentSupportUncertified` with the pair identity and the current
//!   sound bracket;
//! * `NoPositiveAreaOverlap` flows to the landed broad-phase/geometry path
//!   unchanged, so overlapping volumetric booleans take the identical path as
//!   CT-100/CT-220 (the V5 net).
//!
//! The suite runs the compiled native module from a real interpreter exactly as
//! `fuse_fold.rs` / `atlas_integrate_fold.rs` do. The per-dispatch co-support
//! stats (`cosupport_resolved`, `cosupport_refused`, `pairs_exited`) are read
//! from the `bd_facts` JSON's `fold` object; geometry expectations are
//! independent closed forms, never re-derived through the door.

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
            std::env::temp_dir().join(format!("truck123d_cosupport_{}", std::process::id()));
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

/// The native `bd_facts` typed refusal of one construction tree JSON:
/// `{refused, case, envelope, payload}`.
fn native_refusal(tree_json: &str) -> serde_json::Value {
    let script = r#"
import json, sys
import truck123d
try:
    truck123d.bd_facts(sys.argv[1])
except truck123d.Refused as exc:
    payload = getattr(exc, "payload", {}) or {}
    print(json.dumps({"refused": True, "payload": payload}))
except Exception as exc:  # noqa: BLE001 - a wrong class is the boundary failure
    print(json.dumps({"refused": False, "class": type(exc).__name__}))
else:
    print(json.dumps({"refused": False, "class": "green"}))
"#;
    let stdout = run_python(script, &[tree_json]);
    serde_json::from_str(stdout.trim()).expect("native refusal json")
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

/// A straight square-section loft spanning `z in [z0, z0 + (n - 1) * dz]` with
/// local footprint `[x0, x0 + size] x [y0, y0 + size]`.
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

/// The `fold` stats object of one native facts record.
fn fold_stats(facts: &serde_json::Value) -> &serde_json::Value {
    facts
        .get("fold")
        .unwrap_or_else(|| panic!("the fold dispatch must report stats: {facts}"))
}

fn stat_u64(facts: &serde_json::Value, name: &str) -> u64 {
    fold_stats(facts)
        .get(name)
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_else(|| panic!("the fold stats must carry {name}: {facts}"))
}

fn volume_of(facts: &serde_json::Value) -> f64 {
    facts["volume"].as_f64().expect("measured volume")
}

// ---------------------------------------------------------------------------
// Test 1: an abutting loft union certifies; the shared interface exits.
// ---------------------------------------------------------------------------

#[test]
fn abutting_loft_union_certifies_and_interface_exits() {
    // base: x in [0,2], y in [0,2], z in [0,2] (V = 8).
    // tool: x in [2,3], y in [0.5,1.5], z in [0,2] (V = 2) abuts base on x = 2.
    // far:  x in [10,11], y in [0,1], z in [0,2] (V = 2), certified disjoint.
    // The abutting interface is a shared planar face (antiparallel): Theorem 6
    // cancels it for the union, so V = 8 + 2 + 2 = 12.
    let base = part_row(straight_loft(3, 0.0, 1.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0);
    let tool = part_row(straight_loft(3, 0.0, 1.0, 2.0, 0.5, 1.0), 0.0, 0.0, 0.0);
    let far = part_row(straight_loft(3, 0.0, 1.0, 10.0, 0.0, 1.0), 0.0, 0.0, 0.0);
    let tree = fuse_chain(base, &[tool, far]).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 12.0).abs() < 1.0e-4,
        "the abutting union must sum to 12, got {volume}: {facts}"
    );
    assert!(
        stat_u64(&facts, "cosupport_resolved") >= 1,
        "the shared interface must resolve: {facts}"
    );
    assert!(
        stat_u64(&facts, "pairs_exited") >= 2,
        "both shared patches must exit the refinement queue: {facts}"
    );
    assert_eq!(stat_u64(&facts, "cosupport_refused"), 0, "{facts}");
}

// ---------------------------------------------------------------------------
// Test 2: the R4 transversality-refusing abutting swept pair now certifies.
// ---------------------------------------------------------------------------

#[test]
fn r4_abutting_swept_pair_certifies() {
    // A cut of two abutting straight lofts: base x in [0,2], tool x in [2,3]
    // with a smaller cross-section (V = 2). The shared x = 2 interface is
    // antiparallel; difference retains the A copy, so V(base \ tool) = V(base).
    // Today this pair refuses `TransversalityUncertified`; the co-support
    // admission certifies it.
    let base = part_row(straight_loft(3, 0.0, 1.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0);
    let tool = part_row(straight_loft(3, 0.0, 1.0, 2.0, 0.5, 1.0), 0.0, 0.0, 0.0);
    let base_volume = volume_of(&native_facts(&base.to_string()));
    let tree = cut_chain(base, &[tool]).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - base_volume).abs() < 1.0e-4,
        "the abutting cut must keep the base volume {base_volume}, got {volume}: {facts}"
    );
    assert!(
        stat_u64(&facts, "cosupport_resolved") >= 1,
        "the abutting swept pair must resolve: {facts}"
    );
}

// ---------------------------------------------------------------------------
// Test 3: the V5 net -- an overlapping volumetric union takes the landed path.
// ---------------------------------------------------------------------------

#[test]
fn overlapping_union_takes_the_v5_path() {
    // Three nested boxes (no co-support): A = [0,3]^3, B = [0,2]^3, C = [0,1]^3,
    // all concentric. The union is the largest box, V = 27, and the co-support
    // oracle must contribute nothing (the identical CT-220 path).
    let a = part_row(box_solid(3.0, 3.0, 3.0), 1.5, 1.5, 1.5);
    let b = part_row(box_solid(2.0, 2.0, 2.0), 1.5, 1.5, 1.5);
    let c = part_row(box_solid(1.0, 1.0, 1.0), 1.5, 1.5, 1.5);
    let tree = fuse_chain(a, &[b, c]).to_string();
    let facts = native_facts(&tree);

    let volume = volume_of(&facts);
    assert!(
        (volume - 27.0).abs() < 1.0e-3,
        "the nested union is the largest box, got {volume}: {facts}"
    );
    assert_eq!(
        stat_u64(&facts, "cosupport_resolved"),
        0,
        "an overlapping boolean has no co-support: {facts}"
    );
    assert_eq!(stat_u64(&facts, "cosupport_refused"), 0, "{facts}");
}

// ---------------------------------------------------------------------------
// Test 4: a genuinely uncertifiable pair refuses typed with pair identity.
// ---------------------------------------------------------------------------

#[test]
fn uncertifiable_pair_refuses_typed_with_pair_identity() {
    // A base box [0,2]^3 with a smaller tool box abutting its top face at z = 2,
    // rotated 90 degrees about z. The shared z = 2 interface is coplanar and
    // overlapping, but the tool's in-plane frame is reparameterized: the CT-300
    // oracle cannot certify the overlap either way, so the pair must refuse
    // typed `CoincidentSupportUncertified` with the pair identity and the
    // current sound bracket, never silently defer into refinement.
    let base = part_row(box_solid(2.0, 2.0, 2.0), 1.0, 1.0, 1.0);
    let tool = part_row_rz(box_solid(1.0, 1.0, 1.0), 1.5, 0.5, 2.5, 90.0);
    let far = part_row(box_solid(1.0, 1.0, 1.0), 10.0, 0.5, 0.5);
    let tree = fuse_chain(base, &[tool, far]).to_string();
    let record = native_refusal(&tree);

    assert_eq!(
        record["refused"],
        serde_json::json!(true),
        "an uncertifiable pair must refuse typed, got {record}"
    );
    let payload = &record["payload"];
    assert_eq!(
        payload["envelope"],
        serde_json::json!("contact_reduction_deferred"),
        "the refusal must be the localized contact case, got {record}"
    );
    let stage = payload["stage"]
        .as_str()
        .unwrap_or_else(|| panic!("the refusal payload must carry the pair detail, got {record}"));
    assert!(
        stage.starts_with("coincident_support_uncertified"),
        "the refusal must name the CT-300 code, got {record}"
    );
    for key in [
        "left_operand=",
        "left_patch=",
        "right_operand=",
        "right_patch=",
        "bracket=",
    ] {
        assert!(
            stage.contains(key),
            "the refusal payload must carry the pair identity ({key}), got {record}"
        );
    }
}
