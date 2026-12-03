//! Milestone M0: Real-Geometry Fixtures & Metamorphic Partition-Independence Harness.
//!
//! See `docs/MULTI_SPAN_SPLINE_CARRIERS_BUILD_SPEC.md` §11 (M0) and §13 (cases #1–#2).
//!
//! Tests exact Böhm knot insertion (`BSplineCurve::add_knot`) on real multi-span
//! loft fixtures from `hypercar/body`, `f1/monocoque`, and `f1/loft_cut_pair` under
//! three distinct knot partitions:
//!   1. `Original` — recorded OCC knot vector
//!   2. `Uniform2x` — inserts the midpoint of every distinct interior knot span
//!   3. `Skewed1To100` — inserts a knot at `0.01` of every distinct span (`1:99` aspect ratio)

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use truck_geometry::base::Vector4;
use truck_geometry::nurbs::{BSplineCurve, KnotVec};
use truck_geometry::prelude::ParametricCurve;
use truck_shapeops::boolean::nary::LeafBoundary;
use truck_shapeops::boolean::nassemble::triangulate_leaf_face;
use truck123d::bd_bridge::{BooleanNode, ProfileEdge, SolidSpec, SplineNet, TreeNode};
use truck123d::realize::{SolidSet, realize_tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartitionMode {
    Original,
    Uniform2x,
    Skewed1To100,
    /// Inserts the midpoint knot of every span `degree` times (multiplicity `p`)
    /// via exact Böhm knot insertion: geometry is unchanged and remains G¹ smooth,
    /// so knot multiplicity alone must NEVER create a physical crease (I-1 / §4.1).
    RedundantC0Multiplicity,
}

fn crate_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn corpus_f1_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join(name)
}

fn load_tree(path: &Path) -> TreeNode {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

fn expanded_knots(net: &SplineNet) -> Vec<f64> {
    if !net.knots.is_empty() {
        return net.knots.clone();
    }
    let mut out = Vec::new();
    for &(k, mult) in &net.knot_multiplicities {
        for _ in 0..mult {
            out.push(k);
        }
    }
    out
}

fn build_homogeneous_curve(net: &SplineNet) -> BSplineCurve<Vector4> {
    let knots = expanded_knots(net);
    let ctrl: Vec<Vector4> = net
        .control_points
        .iter()
        .zip(net.weights.iter())
        .map(|(p, &w)| Vector4::new(p[0] * w, p[1] * w, p[2] * w, w))
        .collect();
    BSplineCurve::new(KnotVec::from(knots), ctrl)
}

fn eval_euclid(curve: &BSplineCurve<Vector4>, t: f64) -> [f64; 3] {
    let h = curve.subs(t);
    let w = h[3];
    assert!(w.is_finite() && w > 0.0, "positive finite rational weight");
    [h[0] / w, h[1] / w, h[2] / w]
}

fn unique_knots(knots: &[f64]) -> Vec<f64> {
    let mut out = Vec::new();
    for &k in knots {
        if out.last().is_none_or(|&prev: &f64| (k - prev).abs() > 0.0) {
            out.push(k);
        }
    }
    out
}

fn knot_multiplicities(knots: &[f64]) -> Vec<(f64, usize)> {
    let mut out: Vec<(f64, usize)> = Vec::new();
    for &k in knots {
        if let Some(last) = out.last_mut() {
            if last.0 == k {
                last.1 += 1;
                continue;
            }
        }
        out.push((k, 1));
    }
    out
}

/// Applies exact Böhm knot insertion (`BSplineCurve::add_knot`) to a recorded
/// `ProfileEdge::Spline`, preserving the exact rational curve geometry while
/// subdividing every distinct knot span according to `mode`.
fn refine_spline_edge(
    points: &[[f64; 3]],
    net: &SplineNet,
    mode: PartitionMode,
) -> (Vec<[f64; 3]>, SplineNet, f64) {
    if mode == PartitionMode::Original {
        return (points.to_vec(), net.clone(), 0.0);
    }

    let orig_curve = build_homogeneous_curve(net);
    let orig_knots = expanded_knots(net);
    let uniq = unique_knots(&orig_knots);
    assert!(uniq.len() >= 2, "clamped spline must have >= 1 span");

    // Pick interior knot insertions strictly inside each span.
    let (frac, repeats) = match mode {
        PartitionMode::Original => unreachable!(),
        PartitionMode::Uniform2x => (0.5, 1usize),
        PartitionMode::Skewed1To100 => (0.01, 1usize),
        PartitionMode::RedundantC0Multiplicity => (0.5, orig_curve.degree()),
    };
    let mut extra: Vec<f64> = Vec::with_capacity(uniq.len() - 1);
    for w in uniq.windows(2) {
        let t = w[0] + frac * (w[1] - w[0]);
        assert!(
            t > w[0] && t < w[1],
            "inserted knot must stay strictly interior"
        );
        extra.push(t);
    }

    let mut refined = orig_curve.clone();
    for &t in &extra {
        for _ in 0..repeats {
            refined.add_knot(t);
        }
    }

    // Verify exact algebraic geometry preservation at 101 parameter samples.
    let (t0, t1) = (uniq[0], *uniq.last().unwrap());
    let mut max_err = 0.0_f64;
    let mut scale = 1.0_f64;
    for i in 0..=100 {
        let t = t0 + (t1 - t0) * (i as f64 / 100.0);
        let p0 = eval_euclid(&orig_curve, t);
        let p1 = eval_euclid(&refined, t);
        let d =
            ((p0[0] - p1[0]).powi(2) + (p0[1] - p1[1]).powi(2) + (p0[2] - p1[2]).powi(2)).sqrt();
        max_err = max_err.max(d);
        scale = scale.max(p0[0].abs()).max(p0[1].abs()).max(p0[2].abs());
    }
    let rel_err = max_err / scale;
    assert!(
        rel_err <= 1.0e-11,
        "Böhm knot insertion drifted by {rel_err:e} (abs {max_err:e}, scale {scale:e})"
    );

    // Rebuild sample points aligned with the new unique knots: preserve exact
    // original sample points at original knots and insert exact C(t) at new knots.
    let new_knots_vec: Vec<f64> = refined.knot_vec().iter().copied().collect();
    let new_uniq = unique_knots(&new_knots_vec);
    let new_points: Vec<[f64; 3]> = if points.len() == uniq.len() {
        let mut pts = Vec::with_capacity(new_uniq.len());
        let mut orig_idx = 0usize;
        for &u in &new_uniq {
            if orig_idx < uniq.len() && (u - uniq[orig_idx]).abs() == 0.0 {
                pts.push(points[orig_idx]);
                orig_idx += 1;
            } else {
                pts.push(eval_euclid(&orig_curve, u));
            }
        }
        assert_eq!(
            orig_idx,
            uniq.len(),
            "every original knot must remain present"
        );
        pts
    } else {
        new_uniq
            .iter()
            .map(|&u| eval_euclid(&orig_curve, u))
            .collect()
    };

    let mut control_points = Vec::with_capacity(refined.control_points().len());
    let mut weights = Vec::with_capacity(refined.control_points().len());
    for h in refined.control_points() {
        let w = h[3];
        assert!(w.is_finite() && w > 0.0);
        control_points.push([h[0] / w, h[1] / w, h[2] / w]);
        weights.push(w);
    }

    let new_net = SplineNet {
        degree: refined.degree(),
        control_points,
        weights,
        knot_multiplicities: knot_multiplicities(&new_knots_vec),
        knots: new_knots_vec,
    };

    (new_points, new_net, rel_err)
}

/// Recursively refines every recorded spline loft edge in a construction tree.
fn refine_tree_lofts(tree: &TreeNode, mode: PartitionMode) -> (TreeNode, f64) {
    match tree {
        TreeNode::Part { part } => {
            let mut max_rel_err = 0.0_f64;
            let new_solid = match &part.solid {
                SolidSpec::Loft {
                    sections,
                    closed,
                    reconcile,
                } => {
                    let new_sections: Vec<Vec<ProfileEdge>> = sections
                        .iter()
                        .map(|sec| {
                            sec.iter()
                                .map(|edge| match edge {
                                    ProfileEdge::Spline {
                                        points,
                                        net: Some(net),
                                    } => {
                                        let (p, n, err) = refine_spline_edge(points, net, mode);
                                        max_rel_err = max_rel_err.max(err);
                                        ProfileEdge::Spline {
                                            points: p,
                                            net: Some(n),
                                        }
                                    }
                                    other => other.clone(),
                                })
                                .collect()
                        })
                        .collect();
                    SolidSpec::Loft {
                        sections: new_sections,
                        closed: *closed,
                        reconcile: *reconcile,
                    }
                }
                other => other.clone(),
            };
            let mut new_part = part.clone();
            new_part.solid = new_solid;
            (TreeNode::Part { part: new_part }, max_rel_err)
        }
        TreeNode::Boolean { boolean, placement } => {
            let (a, ea) = refine_tree_lofts(&boolean.a, mode);
            let (b, eb) = refine_tree_lofts(&boolean.b, mode);
            (
                TreeNode::Boolean {
                    boolean: BooleanNode {
                        mode: boolean.mode,
                        a: Box::new(a),
                        b: Box::new(b),
                        label: None,
                        color: None,
                    },
                    placement: placement.clone(),
                },
                ea.max(eb),
            )
        }
        TreeNode::Group {
            group,
            label,
            color,
        } => {
            let mut max_err = 0.0_f64;
            let mut out = Vec::with_capacity(group.len());
            for child in group {
                let (c, e) = refine_tree_lofts(child, mode);
                max_err = max_err.max(e);
                out.push(c);
            }
            (
                TreeNode::Group {
                    group: out,
                    label: label.clone(),
                    color: color.clone(),
                },
                max_err,
            )
        }
        TreeNode::Fillet { .. }
        | TreeNode::BlendRewrite { .. }
        | TreeNode::ShellRewrite { .. }
        | TreeNode::SkipMarker { .. } => (tree.clone(), 0.0),
    }
}

#[derive(Clone, Copy, Debug)]
struct SolidMetrics {
    faces: usize,
    holes: usize,
    edges: usize,
    vertices: usize,
    volume: f64,
}

fn measure_boundary(boundary: &LeafBoundary) -> SolidMetrics {
    let verts = boundary.vertices();
    let mut edge_set: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut volume = 0.0_f64;
    let mut holes = 0usize;
    for face in boundary.faces() {
        holes += face.holes().len();
        for lp in face.all_loops() {
            let n = lp.len();
            for i in 0..n {
                let (a, b) = (lp[i], lp[(i + 1) % n]);
                edge_set.insert((a.min(b), a.max(b)));
            }
        }
        for [i, j, k] in triangulate_leaf_face(verts, face) {
            let (a, b, c) = (verts[i], verts[j], verts[k]);
            let cross = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            volume += (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0;
        }
    }
    SolidMetrics {
        faces: boundary.faces().len(),
        holes,
        edges: edge_set.len(),
        vertices: verts.len(),
        volume,
    }
}

fn measure_set(set: &SolidSet) -> SolidMetrics {
    let mut total = SolidMetrics {
        faces: 0,
        holes: 0,
        edges: 0,
        vertices: 0,
        volume: 0.0,
    };
    for member in set.members() {
        let boundary = member
            .realized()
            .assembled()
            .expect("constructed member carries assembled boundary");
        let m = measure_boundary(boundary);
        total.faces += m.faces;
        total.holes += m.holes;
        total.edges += m.edges;
        total.vertices += m.vertices;
        total.volume += m.volume;
    }
    total
}

#[test]
fn m0_bohm_knot_insertion_preserves_curve_geometry_exactly() {
    let fixtures = [
        (
            "hypercar_body_skin_slice",
            crate_fixture("hypercar_body_skin_slice.tree.json"),
        ),
        (
            "f1_mono_canopy_slice",
            crate_fixture("f1_mono_canopy_slice.tree.json"),
        ),
        ("f1_loft_cut_pair", corpus_f1_fixture("loft_cut_pair.json")),
    ];
    for (name, path) in fixtures {
        let tree = load_tree(&path);
        for mode in [
            PartitionMode::Uniform2x,
            PartitionMode::Skewed1To100,
            PartitionMode::RedundantC0Multiplicity,
        ] {
            let (_refined, rel_err) = refine_tree_lofts(&tree, mode);
            assert!(
                rel_err <= 1.0e-11,
                "{name} ({mode:?}): Böhm knot insertion relative error {rel_err:e} > 1e-11"
            );
        }
    }
}

fn assert_partition_independence(name: &str, path: &PathBuf) {
    let tree = load_tree(path);
    let mut results = Vec::new();
    for mode in [
        PartitionMode::Original,
        PartitionMode::Uniform2x,
        PartitionMode::Skewed1To100,
        PartitionMode::RedundantC0Multiplicity,
    ] {
        let (refined, rel_err) = refine_tree_lofts(&tree, mode);
        assert!(rel_err <= 1.0e-11);
        let set = realize_tree(&refined).unwrap_or_else(|e| {
            panic!("{name} ({mode:?}) failed to realize: {e:?}");
        });
        let metrics = measure_set(&set);
        eprintln!(
            "M1 {name} {mode:?}: faces={} holes={} edges={} vertices={} volume={:.6}",
            metrics.faces, metrics.holes, metrics.edges, metrics.vertices, metrics.volume
        );
        assert!(
            metrics.volume > 0.0,
            "{name} ({mode:?}) must have positive volume"
        );
        results.push((mode, metrics));
    }

    let orig = results[0].1;
    for (mode, m) in &results[1..] {
        let vol_rel = (m.volume - orig.volume).abs() / orig.volume.abs().max(1.0);
        assert!(
            vol_rel < 2.0e-2,
            "{name} ({mode:?}): volume diverged too far from original ({} vs {}, rel={vol_rel:e})",
            m.volume,
            orig.volume
        );
        // I-1 Partition Independence (M1): output face & hole counts must be
        // IDENTICAL across Original, Uniform2x, Skewed1To100, AND
        // RedundantC0Multiplicity (multiplicity-p redundant knots)!
        assert_eq!(
            m.faces, orig.faces,
            "{name} ({mode:?}): face count broke I-1 partition independence ({} vs {})",
            m.faces, orig.faces
        );
        assert_eq!(
            m.holes, orig.holes,
            "{name} ({mode:?}): hole count broke I-1 partition independence ({} vs {})",
            m.holes, orig.holes
        );
    }
}

#[test]
fn m1_metamorphic_hypercar_body_skin_slice() {
    assert_partition_independence(
        "hypercar_body_skin_slice",
        &crate_fixture("hypercar_body_skin_slice.tree.json"),
    );
}

#[test]
fn m1_metamorphic_f1_mono_canopy_slice() {
    assert_partition_independence(
        "f1_mono_canopy_slice",
        &crate_fixture("f1_mono_canopy_slice.tree.json"),
    );
}

#[test]
fn m1_metamorphic_f1_loft_cut_pair() {
    assert_partition_independence("f1_loft_cut_pair", &corpus_f1_fixture("loft_cut_pair.json"));
}
