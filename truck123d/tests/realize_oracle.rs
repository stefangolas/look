//! V1 / T4 — the R0 oracle and the R0 round trip (`realize.yaml`).
//!
//! T4: at any point where each leaf's membership is certified,
//! `p ∈ ⟦T⟧ ⇔ eval(T, p)`. This suite samples two families of points against
//! analytic leaves:
//!
//! - a uniform grid over the tree's `Bound`, and
//! - points within δ of each leaf's boundary.
//!
//! A sample is **certified** when its distance to *every* leaf boundary exceeds
//! δ; on those samples the production [`eval`] is asserted equal to an
//! independently written analytic reference (`inside`) and to the
//! pre-normalization [`eval_tree`] (the R0 round trip). Samples within δ of a
//! boundary are **counted, never asserted** — the zero case prints, because a
//! run that certified nothing is evidence about the harness, not the code.
//!
//! RZ-33 drives every analytic tree through the production `realize_csg`
//! entry as well. R6 now assembles a boundary, but `Realized` exposes the
//! assembled boundary and its provenance, not a point-membership query, so the
//! independent side here stays the test-local analytic membership over the
//! same recorded tree. The realize path is asserted to be typed and
//! deterministic at this wave (R2's analytic carrier is still deferred to
//! RZ-40); the recorded reason is in RESULT.json.

use std::fs;
use std::path::PathBuf;

use truck123d::csg::{Csg, eval, eval_tree, normalize_tree};
use truck123d::realize::{Backing, Realized, STAGES, realize_csg};
use truck123d::{BooleanNode, ModeValue, PartSpec, SolidSpec, TreeNode};

/// The certification band: a sample within this distance of a leaf boundary is
/// not asserted.
const DELTA: f64 = 1.0e-6;

// ---------------------------------------------------------------------------
// Tree builders.
// ---------------------------------------------------------------------------

fn part(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
            label: None,
            color: None,
        },
        placement: None,
    }
}

fn sphere(radius: f64, x: f64, y: f64, z: f64) -> TreeNode {
    part(SolidSpec::Sphere { radius }, x, y, z)
}

fn boxed(length: f64, width: f64, height: f64, x: f64, y: f64, z: f64) -> TreeNode {
    part(
        SolidSpec::Box {
            length,
            width,
            height,
        },
        x,
        y,
        z,
    )
}

fn cylinder(radius: f64, height: f64, x: f64, y: f64, z: f64) -> TreeNode {
    part(
        SolidSpec::Cylinder {
            radius,
            height,
            axis: "z".to_string(),
        },
        x,
        y,
        z,
    )
}

// ---------------------------------------------------------------------------
// The independent analytic reference (never calls production `eval`).
// ---------------------------------------------------------------------------

/// Test-local analytic membership of a solid at a local point.
fn ref_solid(solid: &SolidSpec, q: [f64; 3]) -> bool {
    let [x, y, z] = q;
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => x.abs() <= length / 2.0 && y.abs() <= width / 2.0 && z.abs() <= height / 2.0,
        SolidSpec::Sphere { radius } => x * x + y * y + z * z <= radius * radius,
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => match axis.as_str() {
            "z" => x * x + y * y <= radius * radius && z.abs() <= height / 2.0,
            "x" => y * y + z * z <= radius * radius && x.abs() <= height / 2.0,
            "y" => x * x + z * z <= radius * radius && y.abs() <= height / 2.0,
            _ => false,
        },
        _ => false,
    }
}

/// Test-local membership over the recorded tree.
fn ref_inside(tree: &TreeNode, p: [f64; 3]) -> bool {
    match tree {
        TreeNode::Part { part } => {
            let q = [p[0] - part.x, p[1] - part.y, p[2] - part.z];
            ref_solid(&part.solid, q)
        }
        TreeNode::Boolean { boolean, .. } => {
            let a = ref_inside(&boolean.a, p);
            let b = ref_inside(&boolean.b, p);
            match boolean.mode {
                ModeValue::Add => a || b,
                ModeValue::Intersect => a && b,
                ModeValue::Subtract => a && !b,
            }
        }
        TreeNode::Group { group, .. } => group.iter().any(|child| ref_inside(child, p)),
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => false,
    }
}

// ---------------------------------------------------------------------------
// Bound and boundary clearance.
// ---------------------------------------------------------------------------

/// Half-extents of an analytic leaf, or `None` when the recipe has no simple
/// axis-aligned extent (the Loft/Lathe/Prism families).
fn leaf_half(solid: &SolidSpec) -> Option<[f64; 3]> {
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => Some([length / 2.0, width / 2.0, height / 2.0]),
        SolidSpec::Sphere { radius } => Some([*radius; 3]),
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => match axis.as_str() {
            "z" => Some([*radius, *radius, height / 2.0]),
            "x" => Some([height / 2.0, *radius, *radius]),
            "y" => Some([*radius, height / 2.0, *radius]),
            _ => None,
        },
        _ => None,
    }
}

/// Accumulates the world bounding box of the tree.
fn bound(tree: &TreeNode) -> [[f64; 3]; 2] {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    collect_bound(tree, &mut min, &mut max);
    if min[0].is_finite() {
        [min, max]
    } else {
        [[0.0; 3], [0.0; 3]]
    }
}

fn collect_bound(tree: &TreeNode, min: &mut [f64; 3], max: &mut [f64; 3]) {
    match tree {
        TreeNode::Part { part } => {
            if let Some(half) = leaf_half(&part.solid) {
                let center = [part.x, part.y, part.z];
                for (axis, low, high) in [
                    (0usize, center[0] - half[0], center[0] + half[0]),
                    (1, center[1] - half[1], center[1] + half[1]),
                    (2, center[2] - half[2], center[2] + half[2]),
                ] {
                    min[axis] = min[axis].min(low);
                    max[axis] = max[axis].max(high);
                }
            }
        }
        TreeNode::Boolean { boolean, .. } => {
            collect_bound(&boolean.a, min, max);
            collect_bound(&boolean.b, min, max);
        }
        TreeNode::Group { group, .. } => {
            for child in group {
                collect_bound(child, min, max);
            }
        }
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => {}
    }
}

/// The minimum distance from `p` to any leaf boundary (a lower bound is enough
/// to certify a sample; `0.0` marks an unknown leaf as uncertified).
fn tree_clearance(tree: &TreeNode, p: [f64; 3]) -> f64 {
    match tree {
        TreeNode::Part { part } => {
            let q = [p[0] - part.x, p[1] - part.y, p[2] - part.z];
            leaf_clearance(&part.solid, q)
        }
        TreeNode::Boolean { boolean, .. } => {
            tree_clearance(&boolean.a, p).min(tree_clearance(&boolean.b, p))
        }
        TreeNode::Group { group, .. } => group
            .iter()
            .map(|child| tree_clearance(child, p))
            .fold(f64::INFINITY, f64::min),
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => 0.0,
    }
}

fn leaf_clearance(solid: &SolidSpec, q: [f64; 3]) -> f64 {
    let [x, y, z] = q;
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => {
            let half = [length / 2.0, width / 2.0, height / 2.0];
            let d = [x.abs() - half[0], y.abs() - half[1], z.abs() - half[2]];
            let outside =
                (d[0].max(0.0).powi(2) + d[1].max(0.0).powi(2) + d[2].max(0.0).powi(2)).sqrt();
            let inside = d[0].max(d[1]).max(d[2]).min(0.0);
            (outside + inside).abs()
        }
        SolidSpec::Sphere { radius } => ((x * x + y * y + z * z).sqrt() - radius).abs(),
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => {
            let (radial, axial) = match axis.as_str() {
                "z" => ((x * x + y * y).sqrt(), z),
                "x" => ((y * y + z * z).sqrt(), x),
                "y" => ((x * x + z * z).sqrt(), y),
                _ => return 0.0,
            };
            let d_side = radial - radius;
            let d_cap = axial.abs() - height / 2.0;
            let outside = (d_side.max(0.0).powi(2) + d_cap.max(0.0).powi(2)).sqrt();
            let inside = d_side.max(d_cap).min(0.0);
            (outside + inside).abs()
        }
        _ => 0.0,
    }
}

// ---------------------------------------------------------------------------
// Sampling.
// ---------------------------------------------------------------------------

fn grid_points(bound: [[f64; 3]; 2]) -> Vec<[f64; 3]> {
    const N: usize = 6;
    let mut points = Vec::new();
    for i in 0..=N {
        for j in 0..=N {
            for k in 0..=N {
                let t = |index: usize| index as f64 / N as f64;
                points.push([
                    bound[0][0] + (bound[1][0] - bound[0][0]) * t(i),
                    bound[0][1] + (bound[1][1] - bound[0][1]) * t(j),
                    bound[0][2] + (bound[1][2] - bound[0][2]) * t(k),
                ]);
            }
        }
    }
    points
}

/// Points straddling each leaf boundary by δ/2 (so they land inside the
/// uncertified band and are counted, never asserted).
fn boundary_points(tree: &TreeNode) -> Vec<[f64; 3]> {
    let mut points = Vec::new();
    collect_boundary(tree, &mut points);
    points
}

fn collect_boundary(tree: &TreeNode, out: &mut Vec<[f64; 3]>) {
    match tree {
        TreeNode::Part { part } => {
            let center = [part.x, part.y, part.z];
            let mut push = |offset: [f64; 3]| {
                out.push([
                    center[0] + offset[0],
                    center[1] + offset[1],
                    center[2] + offset[2],
                ]);
            };
            let eps = DELTA / 2.0;
            match &part.solid {
                SolidSpec::Box {
                    length,
                    width,
                    height,
                } => {
                    let half = [length / 2.0, width / 2.0, height / 2.0];
                    for axis in [0usize, 1, 2] {
                        for sign in [-1.0, 1.0] {
                            let mut inner = [0.0; 3];
                            let mut outer = [0.0; 3];
                            inner[axis] = sign * (half[axis] - eps);
                            outer[axis] = sign * (half[axis] + eps);
                            push(inner);
                            push(outer);
                        }
                    }
                }
                SolidSpec::Sphere { radius } => {
                    for axis in [0usize, 1, 2] {
                        for sign in [-1.0, 1.0] {
                            let mut inner = [0.0; 3];
                            let mut outer = [0.0; 3];
                            inner[axis] = sign * (radius - eps);
                            outer[axis] = sign * (radius + eps);
                            push(inner);
                            push(outer);
                        }
                    }
                }
                SolidSpec::Cylinder {
                    radius,
                    height,
                    axis,
                } => {
                    let radial_axis = match axis.as_str() {
                        "z" => 0,
                        "x" => 1,
                        _ => 2,
                    };
                    let axial_axis = match axis.as_str() {
                        "z" => 2,
                        "x" => 0,
                        _ => 1,
                    };
                    for sign in [-1.0, 1.0] {
                        let mut inner = [0.0; 3];
                        let mut outer = [0.0; 3];
                        inner[radial_axis] = sign * (radius - eps);
                        outer[radial_axis] = sign * (radius + eps);
                        push(inner);
                        push(outer);
                        let mut cap_in = [0.0; 3];
                        let mut cap_out = [0.0; 3];
                        cap_in[axial_axis] = sign * (height / 2.0 - eps);
                        cap_out[axial_axis] = sign * (height / 2.0 + eps);
                        push(cap_in);
                        push(cap_out);
                    }
                }
                _ => {}
            }
        }
        TreeNode::Boolean { boolean, .. } => {
            collect_boundary(&boolean.a, out);
            collect_boundary(&boolean.b, out);
        }
        TreeNode::Group { group, .. } => {
            for child in group {
                collect_boundary(child, out);
            }
        }
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => {}
    }
}

// ---------------------------------------------------------------------------
// The oracle.
// ---------------------------------------------------------------------------

/// Drives one normalized analytic tree through the production realize entry.
/// At this wave R2's analytic carrier is deferred, so the entry refuses typed
/// at R2/R3; that answer must be typed and deterministic. A constructed result
/// (once RZ-40 lands) must carry its assembled boundary.
fn realize_path(csg: &Csg) -> Option<Realized> {
    let first = realize_csg(csg);
    let second = realize_csg(csg);
    assert_eq!(
        first, second,
        "the realize entry must answer deterministically (its memo is content-addressed)"
    );
    match first {
        Ok(realized) => {
            assert!(
                realized.assembled().is_some(),
                "a constructed analytic row must carry its assembled boundary"
            );
            Some(realized)
        }
        Err(refusal) => {
            assert!(
                matches!(refusal.backing(), Backing::NotBuilt | Backing::Inconclusive),
                "an analytic row refuses typed, never with an unbacked failure: {refusal:?}"
            );
            assert!(
                STAGES.iter().any(|stage| *stage == refusal.stage()),
                "the refusal names a stage of the realize map: {refusal:?}"
            );
            None
        }
    }
}

/// Runs the oracle on one tree; returns `(certified, uncertified)`. With
/// `realize`, the tree also goes through `realize_path` and its typed-refusal
/// checks.
fn run_oracle(tree: &TreeNode, realize: bool) -> (usize, usize) {
    let csg = normalize_tree(tree).expect("an analytic tree normalizes");
    if realize {
        let _ = realize_path(&csg);
    }
    let mut samples = grid_points(bound(tree));
    samples.extend(boundary_points(tree));

    let mut certified = 0usize;
    let mut uncertified = 0usize;
    for p in samples {
        if tree_clearance(tree, p) > DELTA {
            certified += 1;
            let production = eval(&csg, p).expect("a certified sample evaluates");
            let reference = ref_inside(tree, p);
            assert_eq!(
                production, reference,
                "oracle mismatch at certified sample {p:?}"
            );
            let pre = eval_tree(tree, p).expect("the pre-normalization evaluator agrees");
            assert_eq!(production, pre, "R0 round-trip mismatch at {p:?}");
        } else {
            uncertified += 1;
        }
    }
    (certified, uncertified)
}

/// The analytic trees, each with whether the default suite also realizes it.
///
/// TST-1 (2026-11-03, measured in the quick profile): the oracle's point
/// checks cost microseconds per tree, so every tree keeps them. The cost is
/// `realize_path` on the two sphere-sphere booleans (union 236 s, intersection
/// 288 s); those two realizations run only in the post-merge row census
/// (`row_census::census_realize_oracle_full_set`). Every other tree is
/// realized here as before.
fn analytic_trees() -> Vec<(TreeNode, bool)> {
    vec![
        (sphere(1.0, 0.0, 0.0, 0.0), true),
        (boxed(2.0, 2.0, 2.0, 0.0, 0.0, 0.0), true),
        (cylinder(1.0, 3.0, 0.0, 0.0, 0.0), true),
        (
            boolean(
                ModeValue::Add,
                sphere(1.0, -0.5, 0.0, 0.0),
                sphere(1.0, 0.5, 0.0, 0.0),
            ),
            false,
        ),
        (
            boolean(
                ModeValue::Subtract,
                sphere(1.5, 0.0, 0.0, 0.0),
                boxed(1.0, 1.0, 1.0, 0.0, 0.0, 0.0),
            ),
            true,
        ),
        (
            boolean(
                ModeValue::Intersect,
                sphere(1.2, 0.0, 0.0, 0.0),
                sphere(1.2, 0.8, 0.0, 0.0),
            ),
            false,
        ),
        (
            boolean(
                ModeValue::Add,
                cylinder(0.6, 2.4, 0.0, 0.0, 0.0),
                boxed(0.8, 0.8, 0.8, 0.0, 0.0, 1.4),
            ),
            true,
        ),
    ]
}

#[test]
fn oracle_certifies_the_analytic_trees_and_counts_the_rest() {
    let mut certified = 0usize;
    let mut uncertified = 0usize;
    for (tree, realize) in analytic_trees() {
        let (c, u) = run_oracle(&tree, realize);
        certified += c;
        uncertified += u;
    }
    println!("realize_oracle: certified={certified} uncertified={uncertified}");
    assert!(
        certified > 0,
        "the oracle certified no sample: the fixtures or the bound are degenerate"
    );
    assert!(
        uncertified > 0,
        "the boundary band was never sampled: the delta fixture is inert"
    );
}

// ---------------------------------------------------------------------------
// Section 5 — the real mono tree through normalize + the round trip.
// ---------------------------------------------------------------------------

fn load_fixture(name: &str) -> TreeNode {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    let text = fs::read_to_string(&path).expect("fixture is readable");
    serde_json::from_str(&text).expect("a recorded construction tree parses")
}

#[test]
fn mono_fixture_normalizes_and_the_round_trip_agrees() {
    // The RZ-00 mono leaf fixtures are single open-section Loft parts. R0
    // normalizes them structurally (a leaf); the leaf *membership* is R1's
    // (RZ-22d), so both evaluators refuse the same `NotBuilt` and the round trip
    // is `Err == Err` — a real equality, recorded rather than assumed.
    let samples = [
        [0.0, 0.0, 0.0],
        [1.0, 2.0, 3.0],
        [700.0, 50.0, 120.0],
        [-500.0, 0.0, 670.0],
    ];
    let mut structural = 0usize;
    for name in ["mono_skin.json", "mono_cavity.json"] {
        let tree = load_fixture(name);
        let csg = normalize_tree(&tree).expect("the mono tree normalizes");
        assert!(
            matches!(csg, Csg::Leaf { .. }),
            "{name} is a single part and must normalize to one Leaf"
        );
        structural += 1;
        let mut agreed = 0usize;
        for p in samples {
            assert_eq!(
                eval(&csg, p),
                eval_tree(&tree, p),
                "{name}: round trip at {p:?}"
            );
            agreed += 1;
        }
        println!("{name}: normalized Leaf; round-trip samples={agreed}");
    }
    assert_eq!(structural, 2);
}
