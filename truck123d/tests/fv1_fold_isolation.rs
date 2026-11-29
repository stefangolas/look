//! FV-1 required suite -- sub-fold isolation (I-ISO) of the multi-component
//! union fold, and grade honesty for the grouped fuse.
//!
//! The measured defect: a union whose interaction graph has TWO non-singleton
//! components sometimes returns the sum of one cluster's operands (9) instead
//! of the cluster's union volume (8), with a certified-width bracket. The
//! error is per-process random, survives `RAYON_NUM_THREADS=1`, and depends on
//! the clusters' placement, so it is an address-order read of leftover state,
//! not a thread race.
//!
//! Every float comparison carries `// H-3` on the same line. Geometry literals
//! are named constants so each literal sits on exactly one annotated line.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use truck_epistemics::{Outcome, PropertyId, PropertyStatus};
use truck123d::test_internals::bd_bridge;
use truck123d::test_internals::bd_bridge::membership;
use truck123d::test_internals::facade::ModeValue;
use truck123d::test_internals::python::binding::VolumeRow;
use truck123d::{
    BooleanNode, PartSpec, ResultGeometry, SolidSpec, TreeNode, record_realized_result,
};

// ---------------------------------------------------------------------------
// The staged native module (the `atlas_integrate_fold.rs` pattern, copied).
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

/// One-time preparation of the native-module staging directory (python
/// subprocesses need `truck123d` importable from a real interpreter).
fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging = std::env::temp_dir().join(format!("truck123d_fv1_{}", std::process::id()));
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

/// The native `bd_facts` of one construction tree JSON in a FRESH python
/// process (every process-wide memo starts empty, exactly as the orchestrator
/// measured).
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

// ---------------------------------------------------------------------------
// Fixtures (the orchestrator's measured cases).
// ---------------------------------------------------------------------------

const A0_SIZE: f64 = 2.0; // H-3 the outer cube edge
const A1_SIZE: f64 = 1.0; // H-3 the inner cube edge
const A_CENTER: f64 = 1.0; // H-3 the A cluster center
const B_X: f64 = 11.0; // H-3 the B cluster x translation
const B_Y: f64 = 11.0; // H-3 the B cluster y translation
const B_FAR: f64 = 101.0; // H-3 the far B cluster x translation
const N_RUNS: usize = 20;

/// One placed part row around a solid at `(x, y, z)`.
fn part_row(solid: serde_json::Value, x: f64, y: f64, z: f64) -> serde_json::Value {
    serde_json::json!({
        "part": {
            "solid": solid,
            "x": x,
            "y": y,
            "z": z,
            "rz": 0.0, // H-3 no in-plane rotation
        }
    })
}

/// One canonical cube solid.
fn box_solid(size: f64) -> serde_json::Value {
    serde_json::json!({
        "kind": "box",
        "length": size,
        "width": size,
        "height": size,
    })
}

/// One `size`-cube at `(x, y, z)`.
fn box_at(size: f64, x: f64, y: f64, z: f64) -> serde_json::Value {
    part_row(box_solid(size), x, y, z)
}

/// One recorded union row over two operand nodes.
fn union_row(a: serde_json::Value, b: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "boolean": {
            "mode": "union",
            "a": a,
            "b": b,
        }
    })
}

/// One left-associated `fuse(base, *tools)` chain.
fn fuse_chain(base: serde_json::Value, tools: &[serde_json::Value]) -> serde_json::Value {
    tools
        .iter()
        .fold(base, |acc, tool| union_row(acc, tool.clone()))
}

fn a_cluster() -> (serde_json::Value, serde_json::Value) {
    (
        box_at(A0_SIZE, A_CENTER, A_CENTER, A_CENTER),
        box_at(A1_SIZE, A_CENTER, A_CENTER, A_CENTER),
    )
}

/// The four measured cases: the test's `four_x`, `rev`, `four_y`, `four_far`.
fn measured_cases() -> Vec<(&'static str, serde_json::Value)> {
    let (a0, a1) = a_cluster();
    let bx = (
        box_at(A0_SIZE, B_X, A_CENTER, A_CENTER),
        box_at(A1_SIZE, B_X, A_CENTER, A_CENTER),
    );
    let by = (
        box_at(A0_SIZE, A_CENTER, B_Y, A_CENTER),
        box_at(A1_SIZE, A_CENTER, B_Y, A_CENTER),
    );
    let bf = (
        box_at(A0_SIZE, B_FAR, A_CENTER, A_CENTER),
        box_at(A1_SIZE, B_FAR, A_CENTER, A_CENTER),
    );
    vec![
        (
            "four_x",
            fuse_chain(a0.clone(), &[a1.clone(), bx.0.clone(), bx.1.clone()]),
        ),
        ("rev", rev_case()),
        ("four_y", fuse_chain(a0.clone(), &[a1.clone(), by.0, by.1])),
        ("four_far", fuse_chain(a0, &[a1, bf.0, bf.1])),
    ]
}

/// The `rev` case as measured: B0, B1, A0, A1.
fn rev_case() -> serde_json::Value {
    fuse_chain(
        box_at(A0_SIZE, B_X, A_CENTER, A_CENTER),
        &[
            box_at(A1_SIZE, B_X, A_CENTER, A_CENTER),
            box_at(A0_SIZE, A_CENTER, A_CENTER, A_CENTER),
            box_at(A1_SIZE, A_CENTER, A_CENTER, A_CENTER),
        ],
    )
}

/// The volume histogram of `runs` fresh processes, bucketed to six decimals.
fn volume_histogram(tree_json: &str, runs: usize) -> BTreeMap<String, usize> {
    let mut histogram = BTreeMap::new();
    for _ in 0..runs {
        let facts = native_facts(tree_json);
        let volume = facts["volume"].as_f64().expect("measured volume");
        let bucket = format!("{volume:.6}");
        *histogram.entry(bucket).or_insert(0) += 1;
    }
    histogram
}

/// The exact bracket of one fresh process, as the two f64 bit patterns.
fn bracket_bits(tree_json: &str) -> (u64, u64) {
    let facts = native_facts(tree_json);
    let bracket = facts["volume_bracket"]
        .as_array()
        .expect("the fold reports a bracket");
    let lo = bracket[0].as_f64().expect("bracket lo");
    let hi = bracket[1].as_f64().expect("bracket hi");
    (lo.to_bits(), hi.to_bits())
}

// ---------------------------------------------------------------------------
// L1 (1): every fresh process answers 16 for all four measured cases.
// ---------------------------------------------------------------------------

#[test]
fn two_cluster_union_is_16_in_every_process() {
    let mut failures = Vec::new();
    for (name, tree) in measured_cases() {
        let histogram = volume_histogram(&tree.to_string(), N_RUNS);
        eprintln!("FV-1 L0 case={name} histogram={histogram:?}");
        let correct = histogram.len() == 1 && histogram.contains_key("16.000000");
        if !correct {
            failures.push(format!("{name}: {histogram:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "every fresh process must fold each two-cluster union to 16; failures: {failures:?}"
    );
    // The `rev` order is the same operand set recorded in the other order.
    let histogram = volume_histogram(&rev_case().to_string(), N_RUNS);
    eprintln!("FV-1 L0 case=rev_explicit histogram={histogram:?}");
    assert!(
        histogram.len() == 1 && histogram.contains_key("16.000000"),
        "the reversed operand order must also answer 16: {histogram:?}"
    );
}

// ---------------------------------------------------------------------------
// L1 (2): each component's sub-fold equals that cluster folded alone.
// ---------------------------------------------------------------------------

/// The exact bicubic tensor-Bernstein elevation of a bilinear quad, copied
/// from `bd_bridge::boolean_quad_patch` (unit weights).
fn box_face(
    c00: [f64; 3],
    c10: [f64; 3],
    c11: [f64; 3],
    c01: [f64; 3],
    orientation: f64,
) -> VolumeRow {
    let e0 = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0]; // H-3 exact cubic elevation rows
    let e1 = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0]; // H-3 exact cubic elevation rows
    let corners = [[c00, c01], [c10, c11]];
    let mut numerator = vec![vec![[0.0_f64; 3]; 4]; 4]; // H-3 zero-init numerator
    for (i, row) in numerator.iter_mut().enumerate() {
        let wu0 = e0.get(i).copied().unwrap_or(0.0); // H-3 missing elevation weight
        let wu1 = e1.get(i).copied().unwrap_or(0.0); // H-3 missing elevation weight
        for (j, slot) in row.iter_mut().enumerate() {
            let wv0 = e0.get(j).copied().unwrap_or(0.0); // H-3 missing elevation weight
            let wv1 = e1.get(j).copied().unwrap_or(0.0); // H-3 missing elevation weight
            let mut acc = [0.0_f64; 3]; // H-3 zero-init accumulator
            for (a, pair) in corners.iter().enumerate() {
                let wu = if a == 0 { wu0 } else { wu1 };
                for (b, corner) in pair.iter().enumerate() {
                    let wv = if b == 0 { wv0 } else { wv1 };
                    let coeff = wu * wv;
                    for (acc_slot, value) in acc.iter_mut().zip(corner.iter()) {
                        *acc_slot += coeff * value;
                    }
                }
            }
            *slot = acc;
        }
    }
    VolumeRow {
        numerator,
        weights: vec![vec![1.0_f64; 4]; 4], // H-3 unit weights
        orientation,
    }
}

/// The six outward-oriented face rows of one unrotated `size`-cube at
/// `(x, y, z)`, exactly as `placed_box_patches` builds them.
fn box_rows(size: f64, x: f64, y: f64, z: f64) -> Vec<VolumeRow> {
    let half = 0.5 * size; // H-3 half extent
    let (x0, x1) = (x - half, x + half); // H-3 world x span
    let (y0, y1) = (y - half, y + half); // H-3 world y span
    let (z0, z1) = (z - half, z + half); // H-3 world z span
    let c = |x: f64, y: f64, z: f64| [x, y, z];
    let orientation = 1.0; // H-3 outward orientation sign
    vec![
        box_face(
            c(x0, y0, z0),
            c(x0, y1, z0),
            c(x1, y1, z0),
            c(x1, y0, z0),
            orientation,
        ),
        box_face(
            c(x0, y0, z1),
            c(x1, y0, z1),
            c(x1, y1, z1),
            c(x0, y1, z1),
            orientation,
        ),
        box_face(
            c(x0, y0, z0),
            c(x1, y0, z0),
            c(x1, y0, z1),
            c(x0, y0, z1),
            orientation,
        ),
        box_face(
            c(x0, y1, z0),
            c(x0, y1, z1),
            c(x1, y1, z1),
            c(x1, y1, z0),
            orientation,
        ),
        box_face(
            c(x0, y0, z0),
            c(x0, y0, z1),
            c(x0, y1, z1),
            c(x0, y1, z0),
            orientation,
        ),
        box_face(
            c(x1, y0, z0),
            c(x1, y1, z0),
            c(x1, y1, z1),
            c(x1, y0, z1),
            orientation,
        ),
    ]
}

fn fold_options() -> membership::BooleanVolumeOptions {
    membership::BooleanVolumeOptions::default()
}

/// The certified bracket of one cluster folded alone (in-process).
fn cluster_bracket(
    base: &[VolumeRow],
    tools: &[Vec<VolumeRow>],
    options: &membership::BooleanVolumeOptions,
) -> (u64, u64) {
    let certificate = membership::certify_fold_volume(base, tools, ModeValue::Add, options)
        .expect("cluster fold");
    (
        certificate.bracket_lo.to_bits(),
        certificate.bracket_hi.to_bits(),
    )
}

#[test]
fn each_sub_fold_matches_its_cluster_alone() {
    let a0 = box_rows(A0_SIZE, A_CENTER, A_CENTER, A_CENTER);
    let a1 = box_rows(A1_SIZE, A_CENTER, A_CENTER, A_CENTER);
    let b0 = box_rows(A0_SIZE, B_X, A_CENTER, A_CENTER);
    let b1 = box_rows(A1_SIZE, B_X, A_CENTER, A_CENTER);
    let options = fold_options();

    // A repeated full fold must equal the exact sum of the two cluster-alone
    // brackets, bit for bit (I-ISO: the certificate is a function of the
    // component's operand rows alone).
    for round in 0..32 {
        let (a_lo, a_hi) = cluster_bracket(&a0, std::slice::from_ref(&a1), &options);
        let (b_lo, b_hi) = cluster_bracket(&b0, std::slice::from_ref(&b1), &options);
        let sum_lo = f64::from_bits(a_lo) + f64::from_bits(b_lo); // H-3 interval sum
        let sum_hi = f64::from_bits(a_hi) + f64::from_bits(b_hi); // H-3 interval sum
        let full = membership::certify_fold_volume(
            &a0,
            &[a1.clone(), b0.clone(), b1.clone()],
            ModeValue::Add,
            &options,
        )
        .expect("full fold");
        assert_eq!(
            full.bracket_lo.to_bits(),
            sum_lo.to_bits(),
            "round {round}: the full lower bracket must equal the sum of the cluster-alone lower brackets"
        );
        assert_eq!(
            full.bracket_hi.to_bits(),
            sum_hi.to_bits(),
            "round {round}: the full upper bracket must equal the sum of the cluster-alone upper brackets"
        );
    }

    // The per-component bracket is stable across fresh processes, bit for bit.
    let a_alone = fuse_chain(
        box_at(A0_SIZE, A_CENTER, A_CENTER, A_CENTER),
        &[box_at(A1_SIZE, A_CENTER, A_CENTER, A_CENTER)],
    );
    let b_alone = fuse_chain(
        box_at(A0_SIZE, B_X, A_CENTER, A_CENTER),
        &[box_at(A1_SIZE, B_X, A_CENTER, A_CENTER)],
    );
    for (name, tree) in [("cluster_a", a_alone), ("cluster_b", b_alone)] {
        let expected = bracket_bits(&tree.to_string());
        for run in 0..N_RUNS {
            let observed = bracket_bits(&tree.to_string());
            assert_eq!(
                observed, expected,
                "{name} run {run}: the cluster-alone bracket must be bit-identical across processes"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// L1 (3): a coarse grouped-fuse bracket is never graded Certified.
// ---------------------------------------------------------------------------

const UNIT: f64 = 1.0; // H-3 a unit box edge
const HALF: f64 = 0.5; // H-3 a unit box center offset
const SPHERE_RADIUS: f64 = 0.25; // H-3 the unextractable tool radius

fn placed(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid,
            x,
            y,
            z,
            rz: 0.0, // H-3 no in-plane rotation
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

fn unit_box_at(x: f64, y: f64, z: f64) -> TreeNode {
    placed(
        SolidSpec::Box {
            length: UNIT,
            width: UNIT,
            height: UNIT,
        },
        x,
        y,
        z,
    )
}

fn sphere_at(x: f64, y: f64, z: f64) -> TreeNode {
    placed(
        SolidSpec::Sphere {
            radius: SPHERE_RADIUS,
        },
        x,
        y,
        z,
    )
}

/// One left-associated same-mode Add fold tree over `base` plus `tools`.
fn add_fold(base: TreeNode, tools: &[TreeNode]) -> TreeNode {
    let mut acc = base;
    for tool in tools {
        acc = TreeNode::Boolean {
            boolean: BooleanNode {
                mode: ModeValue::Add,
                a: Box::new(acc),
                b: Box::new(tool.clone()),
            },
            placement: None,
        };
    }
    acc
}

/// The delivered ledger of the wired tree walk.
fn delivered_ledger(node: &TreeNode) -> truck_epistemics::PropertyLedger {
    let policy = bd_bridge::default_construction_policy();
    let (outcome, _coverage) =
        bd_bridge::tree_boolean_with_coverage(node, &policy).expect("the routed walk delivers");
    match outcome {
        Outcome::Delivered(delivered) => delivered.ledger,
        Outcome::Certified(_) => panic!("the grouped fuse is delivered with a ledger"),
    }
}

fn p2_status(ledger: &truck_epistemics::PropertyLedger) -> PropertyStatus {
    ledger.properties[PropertyId::P2.index()].status
}

#[test]
fn a_coarse_grouped_fuse_bracket_is_not_graded_certified() {
    // A grouped fuse that CERTIFIES keeps the Certified label.
    let base = unit_box_at(HALF, HALF, HALF);
    let tools = [
        unit_box_at(HALF + 2.0 * UNIT, HALF, HALF), // H-3 a separated box center
        unit_box_at(HALF + 4.0 * UNIT, HALF, HALF), // H-3 a third separated box center
    ];
    let certified_tree = add_fold(base.clone(), &tools);
    let certified_ledger = delivered_ledger(&certified_tree);
    assert_eq!(
        p2_status(&certified_ledger),
        PropertyStatus::Certified,
        "a certified grouped fold stays Certified"
    );

    // A grouped fuse whose fold REFUSES and whose bracket is `None` must not
    // claim Certified.
    let sphere = sphere_at(0.0, HALF, HALF); // H-3 sphere placement
    let none_tree = add_fold(
        unit_box_at(HALF, HALF, HALF),
        &[unit_box_at(HALF, HALF, HALF), sphere],
    );
    let none_ledger = delivered_ledger(&none_tree);
    assert_eq!(
        p2_status(&none_ledger),
        PropertyStatus::Reported,
        "a refused fold with no measured bracket must be Reported, never Certified"
    );
    assert_eq!(
        none_ledger.properties[PropertyId::P4.index()].magnitude,
        None,
        "no bracket means no measured volume fact"
    );

    // A grouped fuse whose fold REFUSES and whose bracket is the coarse
    // `[max, sum]` bound over a realized base must not claim Certified either.
    let realized_base = unit_box_at(HALF, HALF, HALF);
    let geometry =
        ResultGeometry::try_new(cube_solid(), cube_triangles()).expect("a non-empty result admits");
    record_realized_result(&realized_base, geometry);
    let coarse_tree = add_fold(
        realized_base,
        &[
            unit_box_at(HALF, HALF, HALF),
            sphere_at(3.0, HALF, HALF), // H-3 far sphere placement
        ],
    );
    let coarse_ledger = delivered_ledger(&coarse_tree);
    assert_eq!(
        p2_status(&coarse_ledger),
        PropertyStatus::Reported,
        "the coarse [max, sum] grouped-fuse bound must be Reported, never Certified"
    );
    assert!(
        coarse_ledger.properties[PropertyId::P4.index()]
            .magnitude
            .is_some(),
        "the coarse grouped-fuse bracket supplies a reported volume fact"
    );
}

// ---------------------------------------------------------------------------
// The realized-result fixture solid (copied from `bo060_consumers.rs`).
// ---------------------------------------------------------------------------

use truck_base::cgmath64::Point3;
use truck_geometry::canonical::{Curve, Surface};
use truck_geometry::specifieds::{Line, Plane};
use truck_topology::{Edge, Face, Shell, Solid, Vertex, Wire};

fn cube_faces() -> Vec<Face<Point3, Curve, Surface>> {
    let p = [
        Point3::new(0.0, 0.0, 0.0), // H-3 cube corner
        Point3::new(1.0, 0.0, 0.0), // H-3 cube corner
        Point3::new(1.0, 1.0, 0.0), // H-3 cube corner
        Point3::new(0.0, 1.0, 0.0), // H-3 cube corner
        Point3::new(0.0, 0.0, 1.0), // H-3 cube corner
        Point3::new(1.0, 0.0, 1.0), // H-3 cube corner
        Point3::new(1.0, 1.0, 1.0), // H-3 cube corner
        Point3::new(0.0, 1.0, 1.0), // H-3 cube corner
    ];
    let v: Vec<Vertex<Point3>> = p.iter().map(|q| Vertex::new(*q)).collect();
    let edge = |a: usize, b: usize| Edge::new(&v[a], &v[b], Curve::Line(Line(p[a], p[b])));
    let e = [
        edge(0, 1),
        edge(1, 2),
        edge(2, 3),
        edge(3, 0),
        edge(0, 4),
        edge(1, 5),
        edge(2, 6),
        edge(3, 7),
        edge(4, 5),
        edge(5, 6),
        edge(6, 7),
        edge(7, 4),
    ];
    let plane = |a: usize, b: usize, c: usize| Surface::Plane(Plane::new(p[a], p[b], p[c]));
    let face = |w: Vec<Edge<Point3, Curve>>, s: Surface| {
        Face::try_new(vec![Wire::from(w)], s).expect("a planar quad face admits")
    };
    vec![
        face(
            vec![e[0].clone(), e[1].clone(), e[2].clone(), e[3].clone()],
            plane(0, 1, 2),
        ),
        face(
            vec![e[4].clone(), e[8].clone(), e[5].inverse(), e[0].inverse()],
            plane(0, 4, 5),
        ),
        face(
            vec![e[5].clone(), e[9].clone(), e[6].inverse(), e[1].inverse()],
            plane(1, 5, 6),
        ),
        face(
            vec![e[6].clone(), e[10].clone(), e[7].inverse(), e[2].inverse()],
            plane(2, 6, 7),
        ),
        face(
            vec![e[7].clone(), e[11].clone(), e[4].inverse(), e[3].inverse()],
            plane(3, 7, 4),
        ),
        face(
            vec![
                e[11].inverse(),
                e[10].inverse(),
                e[9].inverse(),
                e[8].inverse(),
            ],
            plane(4, 7, 5),
        ),
    ]
}

fn cube_solid() -> Solid<Point3, Curve, Surface> {
    let shell: Shell<Point3, Curve, Surface> = cube_faces().into();
    Solid::try_new(vec![shell]).expect("the hand-built cube is a valid solid")
}

fn cube_triangles() -> Vec<[f64; 9]> {
    let q = [
        [0.0, 0.0, 0.0], // H-3 cube corner
        [1.0, 0.0, 0.0], // H-3 cube corner
        [1.0, 1.0, 0.0], // H-3 cube corner
        [0.0, 1.0, 0.0], // H-3 cube corner
        [0.0, 0.0, 1.0], // H-3 cube corner
        [1.0, 0.0, 1.0], // H-3 cube corner
        [1.0, 1.0, 1.0], // H-3 cube corner
        [0.0, 1.0, 1.0], // H-3 cube corner
    ];
    let quad = |a: usize, b: usize, c: usize, d: usize| {
        let tri = |x: usize, y: usize, z: usize| -> [f64; 9] {
            [q[x], q[y], q[z]].concat().try_into().expect("9 coords")
        };
        [tri(a, b, c), tri(a, c, d)]
    };
    let mut out: Vec<[f64; 9]> = Vec::new();
    let faces = [
        (0, 1, 2, 3),
        (0, 4, 5, 1),
        (1, 5, 6, 2),
        (2, 6, 7, 3),
        (3, 7, 4, 0),
        (4, 7, 6, 5),
    ];
    for (a, b, c, d) in faces {
        out.extend(quad(a, b, c, d));
    }
    out
}
