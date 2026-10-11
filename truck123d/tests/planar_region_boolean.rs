//! FHC-B-PLANAR-REGION-BOOLEAN required suite -- non-nested planar profile
//! booleans through the certified funnel.
//!
//! A planar profile boolean whose contours are not strictly nested (a crossing
//! cut, or a tool ring outside the outer boundary) is recorded as the
//! corresponding BOOLEAN OF PRISMS: for a straight extrusion the prism over
//! `region(A op B)` is exactly `prism(A) op prism(B)` (extrusion commutes with
//! the planar boolean). The extruded-section prism carrier joins the
//! funnel-carrier set, so the pair routes through the fixed gate order and the
//! fine-grained verdict is decided at the geometry granularity. There is no 2D
//! clipping machinery anywhere.
//!
//! Tests:
//!
//! 1. `crossing_rings_planar_cut_certifies_the_independent_volume` -- a
//!    crossing cut records the prism BooleanOp and its certified bracket
//!    encloses the independently derived volume; the door-level crossing no
//!    longer refuses at `face_boolean`.
//! 2. `strictly_nested_annular_section_is_bit_identical` -- the strictly-nested
//!    two-contour section keeps the existing `_profile_boolean` path with
//!    bit-identical recorded facts (regression pin).
//! 3. `outside_ring_boolean_certifies` -- a tool prism outside the outer prism
//!    certifies the base volume exactly.
//! 4. `ambiguous_form_still_refuses_typed` -- a multi-contour chained cut the
//!    recording arm cannot express refuses typed with `E_NESTING_INVALID`.
//! 5. `mixed_mode_region_records_sequential_fold` -- a mixed-mode planar region
//!    composition records as a SEQUENTIAL chain of same-mode region booleans
//!    and the record-time kernel probe is reached (BO-066 / L-region-mode-fold).
//! 6. `same_mode_extend_records_a_single_fold` -- a same-mode extend keeps the
//!    landed left-associated binary record bit-for-bit.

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

/// One-time preparation of the native-module staging directory (python
/// subprocesses need `truck123d` importable from a real interpreter).
fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging =
            std::env::temp_dir().join(format!("truck123d_fhcb_prb_{}", std::process::id()));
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

/// The common preamble: import the real native module and the corpus door.
const PREAMBLE: &str = r#"
import json, math, os, sys, tempfile
sys.path.insert(0, sys.argv[1])
import truck123d
import door
door._T123D = truck123d
bd = door._build_truck_module()
"#;

/// Relative error helper.
fn rel_error(value: f64, expect: f64) -> f64 {
    (value - expect).abs() / expect.abs()
}

/// One recorded line edge.
fn line(a: [f64; 3], b: [f64; 3]) -> serde_json::Value {
    serde_json::json!({"kind": "line", "a": a, "b": b})
}

/// One closed planar line-loop ring in the `z = 0` profile plane.
fn ring(points: &[[f64; 2]]) -> Vec<serde_json::Value> {
    (0..points.len())
        .map(|i| {
            let a = points[i];
            let b = points[(i + 1) % points.len()];
            line([a[0], a[1], 0.0], [b[0], b[1], 0.0])
        })
        .collect()
}

/// One placed prism row spanning `[z0, z1]` over the planar profile `points`.
fn prism(points: &[[f64; 2]], z0: f64, z1: f64) -> serde_json::Value {
    serde_json::json!({
        "part": {
            "solid": {
                "kind": "prism",
                "profile": ring(points),
                "amount": z1 - z0,
                "both": false
            },
            "x": 0.0,
            "y": 0.0,
            "z": z0,
            "rz": 0.0
        }
    })
}

/// One recorded boolean row over two operand nodes.
fn boolean(mode: &str, a: serde_json::Value, b: serde_json::Value) -> String {
    serde_json::json!({"boolean": {"mode": mode, "a": a, "b": b}}).to_string()
}

#[test]
fn crossing_rings_planar_cut_certifies_the_independent_volume() {
    // The recorded lighting/suspension_front shape, simplified: the tool prism
    // crosses the outer boundary. The base is the `6 x 6 x 3` square prism
    // (volume 108); the tool is the `[4,8] x [4,8] x [1,2]` square prism whose
    // overlap with the base is `[4,6] x [4,6] x [1,2]` (volume 4). The
    // independent derivation is `108 - 4 = 104`.
    let base = prism(&[[0.0, 0.0], [6.0, 0.0], [6.0, 6.0], [0.0, 6.0]], 0.0, 3.0);
    let tool = prism(&[[4.0, 4.0], [8.0, 4.0], [8.0, 8.0], [4.0, 8.0]], 1.0, 2.0);
    let tree = boolean("subtract", base, tool);
    let facts = native_facts(&tree);
    let bracket = facts["volume_bracket"].as_array().expect("bracket");
    let lo = bracket[0].as_f64().expect("lo");
    let hi = bracket[1].as_f64().expect("hi");
    let expected = 104.0;
    assert!(
        lo <= expected && expected <= hi,
        "the crossing cut bracket [{lo}, {hi}] must enclose the independent volume {expected}: {facts}"
    );
    assert!(
        hi - lo < 2.0,
        "the certified bracket must be tight enough to be a fact: {facts}"
    );

    // The door records the crossing as the prism BooleanOp and the refusal, if
    // any, is never the old class-consult `face_boolean` nesting refusal.
    let script = String::from(PREAMBLE)
        + r#"
try:
    region = bd.Circle(5.0) - (bd.Pos(4.0, 0.0, 0.0) * bd.Circle(3.0))
    node = bd.extrude(region, 3.0)._node()
    print(json.dumps({"recorded": "boolean" in node, "refused": False}))
except truck123d.Refused as exc:
    print(json.dumps({
        "recorded": False,
        "refused": True,
        "code": exc.refusal_code,
        "carrier": getattr(exc, "carrier", None),
    }))
"#;
    let record = run_python(&script, &[corpus_ttc_dir().to_str().expect("ttc path")]);
    let record: serde_json::Value =
        serde_json::from_str(record.trim()).expect("door crossing json");
    if record["refused"] == serde_json::json!(true) {
        assert_ne!(
            record["code"], "E_NESTING_INVALID",
            "the crossing cut must clear the old nesting refusal: {record}"
        );
        assert_ne!(
            record["carrier"], "face_boolean",
            "the crossing cut must clear the old face-boolean refusal: {record}"
        );
    }
}

#[test]
fn strictly_nested_annular_section_is_bit_identical() {
    // The strictly-nested two-contour section keeps the existing
    // `_profile_boolean` path: the recorded multi-contour section (one hole)
    // with the exact annular-prism facts.
    let script = String::from(PREAMBLE)
        + r#"
r_out, r_in, height = 5.0, 2.0, 3.0
annulus = bd.Circle(r_out) - bd.Circle(r_in)
part = bd.extrude(annulus, amount=height)
node = part._node()
facts = json.loads(truck123d.bd_facts(json.dumps(node)))
expect = math.pi * (r_out * r_out - r_in * r_in) * height
print(json.dumps({
    "facts": facts,
    "expect": expect,
    "holes": len(node["part"]["solid"].get("holes", [])),
    "kind": node["part"]["solid"].get("kind"),
}))
"#;
    let record = run_python(&script, &[corpus_ttc_dir().to_str().expect("ttc path")]);
    let record: serde_json::Value = serde_json::from_str(record.trim()).expect("annulus json");
    assert_eq!(
        record["kind"], "section_prism",
        "the nested cut records the landed multi-contour section"
    );
    assert_eq!(
        record["holes"], 1,
        "the annular sketch records one hole ring"
    );
    let facts = &record["facts"];
    let volume = facts["volume"].as_f64().expect("volume");
    let expect = record["expect"].as_f64().expect("expect");
    assert!(
        rel_error(volume, expect) < 1e-12, // H-3 same-line opt-out: exact analytic annular volume
        "annular prism volume {volume} must equal pi (R^2 - r^2) h = {expect}"
    );
    let bracket = facts["volume_bracket"].as_array().expect("bracket");
    assert_eq!(bracket[0].as_f64(), Some(volume));
    assert_eq!(bracket[1].as_f64(), Some(volume));
    assert_eq!(
        facts["bbox"],
        serde_json::json!([[-5.0, -5.0, 0.0], [5.0, 5.0, 3.0]])
    );
}

#[test]
fn outside_ring_boolean_certifies() {
    // A tool prism entirely outside the outer prism: the cut certifies the
    // base volume exactly (the tool contributes no overlap).
    let base = prism(&[[0.0, 0.0], [6.0, 0.0], [6.0, 6.0], [0.0, 6.0]], 0.0, 3.0);
    let tool = prism(
        &[[8.0, 8.0], [10.0, 8.0], [10.0, 10.0], [8.0, 10.0]],
        1.0,
        2.0,
    );
    let tree = boolean("subtract", base, tool);
    let facts = native_facts(&tree);
    let volume = facts["volume"].as_f64().expect("volume");
    assert!(
        (volume - 108.0).abs() < 1.0e-9, // H-3 same-line opt-out: exact analytic prism volume
        "the outside-ring cut must answer the base volume 108: {facts}"
    );
    let bracket = facts["volume_bracket"].as_array().expect("bracket");
    let lo = bracket[0].as_f64().expect("lo");
    let hi = bracket[1].as_f64().expect("hi");
    assert!(
        lo <= 108.0 && 108.0 <= hi, // H-3 same-line opt-out: exact analytic base volume
        "the outside-ring bracket [{lo}, {hi}] must enclose 108: {facts}"
    );
    assert!(
        hi - lo < 1.0e-6, // H-3 same-line opt-out: exact analytic base volume
        "the outside-ring cut certifies the base volume: {facts}"
    );
}

#[test]
fn ambiguous_form_still_refuses_typed() {
    // A chained cut over an already multi-contour sketch cannot be expressed
    // by the recording arm: it refuses typed with `E_NESTING_INVALID`. The
    // nesting/ambiguity pin is unchanged by BO-066.
    let script = String::from(PREAMBLE)
        + r#"
try:
    bd.Circle(5.0) - bd.Circle(2.0) - bd.Circle(1.0)
    print(json.dumps({"refused": False}))
except truck123d.Refused as exc:
    print(json.dumps({
        "refused": True,
        "code": exc.refusal_code,
        "carrier": getattr(exc, "carrier", None),
    }))
"#;
    let record = run_python(&script, &[corpus_ttc_dir().to_str().expect("ttc path")]);
    let record: serde_json::Value = serde_json::from_str(record.trim()).expect("ambiguous json");
    assert_eq!(
        record["refused"], true,
        "the ambiguous form must refuse typed"
    );
    assert_eq!(
        record["code"], "E_NESTING_INVALID",
        "the ambiguous form must name E_NESTING_INVALID: {record}"
    );
}

#[test]
fn mixed_mode_region_records_sequential_fold() {
    // BO-066 / L-region-mode-fold: a mixed-mode planar region composition (a
    // cut then an add) records as a SEQUENTIAL chain of same-mode region
    // booleans -- left-associative, matching build123d's cut/add order -- and
    // the composition no longer refuses at the door; the record-time kernel
    // probe is reached.
    let script = String::from(PREAMBLE)
        + r#"
region = (bd.Circle(5.0) - (bd.Pos(4.0, 0.0, 0.0) * bd.Circle(3.0))) + (bd.Pos(-3.0, 0.0, 0.0) * bd.Circle(3.0))
node = region._with_amount(3.0, False)._node()
outer = node["boolean"]
inner = outer["a"]["boolean"]
out = {
    "recorded": True,
    "outer_mode": outer["mode"],
    "inner_mode": inner["mode"],
    "outer_a_is_boolean": "boolean" in outer["a"],
    "leaf_kinds": [
        inner["a"]["part"]["solid"]["kind"],
        inner["b"]["part"]["solid"]["kind"],
        outer["b"]["part"]["solid"]["kind"],
    ],
}
# The single-mode STEP (a crossing cut) is kernel-certifiable on its own: the
# record-time probe accepts it.
try:
    step = bd.Circle(5.0) - (bd.Pos(4.0, 0.0, 0.0) * bd.Circle(3.0))
    step_part = bd.extrude(step, 3.0)
    step_facts = json.loads(truck123d.bd_facts(json.dumps(step_part._node())))
    out["step_accepted"] = True
    out["step_bracket"] = step_facts["volume_bracket"]
except truck123d.Refused as exc:
    out["step_accepted"] = False
    out["step_code"] = exc.refusal_code
# The full sequential chain reaches the kernel probe; its verdict is recorded.
try:
    part = bd.extrude(region, 3.0)
    facts = json.loads(truck123d.bd_facts(json.dumps(part._node())))
    out["accepted"] = True
    out["bracket"] = facts["volume_bracket"]
except truck123d.Refused as exc:
    out["accepted"] = False
    out["code"] = exc.refusal_code
    out["carrier"] = getattr(exc, "carrier", None)
    out["verb"] = getattr(exc, "verb", None)
print(json.dumps(out))
"#;
    let record = run_python(&script, &[corpus_ttc_dir().to_str().expect("ttc path")]);
    let record: serde_json::Value = serde_json::from_str(record.trim()).expect("mixed-mode json");
    assert_eq!(
        record["recorded"], true,
        "the door records the mixed-mode composition instead of refusing it: {record}"
    );
    assert_eq!(
        record["outer_mode"], "union",
        "the last recorded step is the add fold: {record}"
    );
    assert_eq!(
        record["inner_mode"], "subtract",
        "the first recorded step is the cut fold: {record}"
    );
    assert_eq!(
        record["outer_a_is_boolean"], true,
        "the add fold is seeded with the prior cut fold's result: {record}"
    );
    assert_eq!(
        record["leaf_kinds"],
        serde_json::json!(["section_prism", "section_prism", "section_prism"]),
        "each sequential step is a same-mode region boolean over section prisms: {record}"
    );
    assert_eq!(
        record["step_accepted"], true,
        "each same-mode step is kernel-certifiable on its own: {record}"
    );
    if record["accepted"] == serde_json::json!(true) {
        let bracket = record["bracket"].as_array().expect("bracket");
        let lo = bracket[0].as_f64().expect("lo");
        let hi = bracket[1].as_f64().expect("hi");
        assert!(lo <= hi, "the certified chain bracket is ordered: {record}");
    } else {
        // Pre-registered BO-066 outcome: the chain draws the kernel's typed
        // condition. The door fix is proven because this is the KERNEL row
        // (verb `extrude`), never the removed door mixed-mode admission
        // refusal (verb `boolean`).
        assert_eq!(
            record["code"], "E_UNSUPPORTED_ENVELOPE",
            "the chain's kernel verdict is recorded: {record}"
        );
        assert_eq!(
            record["carrier"], "region_boolean",
            "the chain refuses on the region carrier: {record}"
        );
        assert_eq!(
            record["verb"], "extrude",
            "the refusal is the record-time kernel probe, not the door: {record}"
        );
    }
}

#[test]
fn same_mode_extend_records_a_single_fold() {
    // A same-mode extend keeps the landed left-associated binary record
    // bit-for-bit: `[c0, c1, c2] op` records ONE chain of `c0 op c1 op c2`,
    // all the same mode, with no mode-transition fold wrapper.
    let script = String::from(PREAMBLE)
        + r#"
region = (bd.Circle(3.0) + (bd.Pos(1.0, 0.0, 0.0) * bd.Circle(2.0))) + (bd.Pos(-2.0, 0.0, 0.0) * bd.Circle(1.5))
node = region._with_amount(2.0, False)._node()
outer = node["boolean"]
inner = outer["a"]["boolean"]
print(json.dumps({
    "outer_mode": outer["mode"],
    "inner_mode": inner["mode"],
    "outer_b_kind": outer["b"]["part"]["solid"]["kind"],
    "inner_a_kind": inner["a"]["part"]["solid"]["kind"],
    "inner_b_kind": inner["b"]["part"]["solid"]["kind"],
    "loop": region._folded if hasattr(region, "_folded") else None,
}))
"#;
    let record = run_python(&script, &[corpus_ttc_dir().to_str().expect("ttc path")]);
    let record: serde_json::Value = serde_json::from_str(record.trim()).expect("same-mode json");
    assert_eq!(
        record["outer_mode"], "union",
        "the same-mode fold records a single mode: {record}"
    );
    assert_eq!(
        record["inner_mode"], "union",
        "every step of the same-mode fold carries the fold mode: {record}"
    );
    assert_eq!(
        record["outer_b_kind"], "section_prism",
        "the outer tool is a section prism: {record}"
    );
    assert_eq!(
        record["inner_a_kind"], "section_prism",
        "the inner base is a section prism: {record}"
    );
    assert_eq!(
        record["inner_b_kind"], "section_prism",
        "the inner tool is a section prism: {record}"
    );
    assert_eq!(
        record["loop"],
        serde_json::json!([]),
        "a same-mode extend introduces no mode-transition fold: {record}"
    );
}
