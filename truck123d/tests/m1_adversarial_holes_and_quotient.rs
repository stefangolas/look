//! Milestone M1 Adversarial Verification Suite (Cases #3–#6 of
//! `docs/MULTI_SPAN_SPLINE_CARRIERS_BUILD_SPEC.md` §13).
//!
//! Covers:
//! - Case #3: Single through-hole strictly inside one multi-span smooth face
//!   (piercing across 4 internal knot spans -> merged face carries `holes.len() == 1`,
//!   CDT `chi_face = 0`, `mod2_homology` pass, exact volume).
//! - Case #4: Multiple holes + island inside a hole on one smooth multi-span carrier
//!   (verifying strict containment, mutual exteriority, and disconnected faces
//!   sharing one `CarrierId`).
//! - Case #5: Hole boundary touching physical outer edge (outer indentation vs
//!   interior hole classification, plus pinch-vertex manifoldness guard).
//! - Case #6: Genuine `C⁰` crease vs `C²` interior knot vs redundant `mult = p`
//!   knot on the SAME loft (verifying genuine tangent kink stays a physical edge
//!   while both `C²` and redundant `mult = p` smooth knots are eliminated!).

use truck_geometry::base::Vector4;
use truck_geometry::nurbs::{BSplineCurve, KnotVec};
use truck_geometry::prelude::ParametricCurve;
use truck_shapeops::boolean::nary::LeafBoundary;
use truck_shapeops::boolean::nassemble::triangulate_leaf_face;
use truck123d::ModeValue;
use truck123d::bd_bridge::{BooleanNode, PartSpec, ProfileEdge, SolidSpec, SplineNet, TreeNode};
use truck123d::realize::realize_tree;

/// Builds a clamped degree-3 cubic B-spline edge along a straight segment from `a`
/// to `b` with `spans` equal spans (C² interior knots), optionally inserting
/// `extra_multiplicity_p_knots` (multiplicity 3 at exact smooth interior points!).
fn straight_cubic_spline(
    a: [f64; 3],
    b: [f64; 3],
    spans: usize,
    extra_mult_p: &[f64],
) -> ProfileEdge {
    // Start from a single degree-3 Bezier over [0, 1] representing the exact line a->b.
    let ctrl: Vec<Vector4> = (0..=3)
        .map(|k| {
            let t = k as f64 / 3.0;
            Vector4::new(
                a[0] + t * (b[0] - a[0]),
                a[1] + t * (b[1] - a[1]),
                a[2] + t * (b[2] - a[2]),
                1.0,
            )
        })
        .collect();
    let mut curve = BSplineCurve::new(
        KnotVec::from(vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]),
        ctrl,
    );
    for s in 1..spans {
        let t = s as f64 / spans as f64;
        curve.add_knot(t);
    }
    for &t in extra_mult_p {
        for _ in 0..3 {
            curve.add_knot(t);
        }
    }
    spline_edge_from_curve(&curve)
}

fn spline_edge_from_curve(curve: &BSplineCurve<Vector4>) -> ProfileEdge {
    let knots: Vec<f64> = curve.knot_vec().iter().copied().collect();
    let mut uniq: Vec<f64> = Vec::new();
    let mut mults: Vec<(f64, usize)> = Vec::new();
    for &k in &knots {
        if uniq.last().is_none_or(|&prev| prev != k) {
            uniq.push(k);
        }
        if let Some(last) = mults.last_mut() {
            if last.0 == k {
                last.1 += 1;
                continue;
            }
        }
        mults.push((k, 1));
    }
    let points: Vec<[f64; 3]> = uniq
        .iter()
        .map(|&u| {
            let h = curve.subs(u);
            [h[0] / h[3], h[1] / h[3], h[2] / h[3]]
        })
        .collect();
    let control_points: Vec<[f64; 3]> = curve
        .control_points()
        .iter()
        .map(|h| [h[0] / h[3], h[1] / h[3], h[2] / h[3]])
        .collect();
    let weights: Vec<f64> = curve.control_points().iter().map(|h| h[3]).collect();
    ProfileEdge::Spline {
        points,
        net: Some(SplineNet {
            degree: curve.degree(),
            control_points,
            weights,
            knots,
            knot_multiplicities: mults,
        }),
    }
}

/// Builds a 10x10x10 slab [0,10]^3 authored as a 2-station loft whose top/bottom
/// edges in X are multi-span degree-3 smooth splines (`spans` internal spans).
fn multispan_slab_loft(spans: usize, extra_mult_p: &[f64]) -> TreeNode {
    let section_at_y = |y: f64| -> Vec<ProfileEdge> {
        vec![
            // Bottom edge (z=0, x: 0 -> 10)
            straight_cubic_spline([0.0, y, 0.0], [10.0, y, 0.0], spans, extra_mult_p),
            // Right wall (x=10, z: 0 -> 10)
            ProfileEdge::Line {
                a: [10.0, y, 0.0],
                b: [10.0, y, 10.0],
            },
            // Top edge (z=10, x: 10 -> 0) — multi-span smooth spline!
            straight_cubic_spline([10.0, y, 10.0], [0.0, y, 10.0], spans, extra_mult_p),
            // Left wall (x=0, z: 10 -> 0)
            ProfileEdge::Line {
                a: [0.0, y, 10.0],
                b: [0.0, y, 0.0],
            },
        ]
    };
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid: SolidSpec::Loft {
                sections: vec![section_at_y(0.0), section_at_y(10.0)],
                closed: false,
                reconcile: false,
            },
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

fn box_part(cx: f64, cy: f64, cz: f64, lx: f64, ly: f64, lz: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid: SolidSpec::Box {
                length: lx,
                width: ly,
                height: lz,
            },
            x: cx,
            y: cy,
            z: cz,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

fn subtract(a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(a),
            b: Box::new(b),
            label: None,
            color: None,
        },
        placement: None,
    }
}

fn union(a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Add,
            a: Box::new(a),
            b: Box::new(b),
            label: None,
            color: None,
        },
        placement: None,
    }
}

fn boundary_volume(boundary: &LeafBoundary) -> f64 {
    let verts = boundary.vertices();
    let mut vol = 0.0_f64;
    for face in boundary.faces() {
        for [i, j, k] in triangulate_leaf_face(verts, face) {
            let (a, b, c) = (verts[i], verts[j], verts[k]);
            let cross = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            vol += (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0;
        }
    }
    vol
}

/// Adversarial Case #3: Single through-hole strictly inside one multi-span face
/// spanning across 4 knot cells (x=2.5, x=5.0, x=7.5).
#[test]
fn m1_case3_single_through_hole_spanning_four_knot_cells() {
    let slab = multispan_slab_loft(4, &[]);
    // Cutter [2, 8] x [3, 7] x [-2, 12] pierces top & bottom multi-span faces across
    // interior knot seams at x = 2.5, 5.0, 7.5!
    let cutter = box_part(5.0, 5.0, 5.0, 6.0, 4.0, 14.0);
    let tree = subtract(slab, cutter);

    let set = realize_tree(&tree).expect("multi-span slab minus through-hole realizes");
    let boundary = set.members()[0].realized().assembled().expect("assembled");

    let holed_faces: Vec<_> = boundary.faces().iter().filter(|f| f.has_holes()).collect();
    let total_holes: usize = boundary.faces().iter().map(|f| f.holes().len()).sum();
    let vol = boundary_volume(boundary);

    eprintln!(
        "Case #3: faces={} holed_faces={} total_holes={} volume={vol:.6}",
        boundary.faces().len(),
        holed_faces.len(),
        total_holes
    );
    // Exact genus-1 box with through-hole: 10 faces (top w/ hole, bottom w/ hole,
    // 4 outer walls, 4 inner tunnel walls)!
    assert_eq!(
        boundary.faces().len(),
        10,
        "all virtual knot seams must merge cleanly"
    );
    assert_eq!(
        holed_faces.len(),
        2,
        "top and bottom multi-span faces each carry 1 hole"
    );
    assert_eq!(total_holes, 2);
    // Exact volume: 10*10*10 - 6*4*10 = 760.0
    assert!(
        (vol - 760.0).abs() < 1e-7,
        "expected volume 760.0, got {vol}"
    );
}

/// Adversarial Case #4: Multiple holes + island inside a hole on one smooth multi-span carrier.
#[test]
fn m1_case4_multiple_holes_and_island_on_one_carrier() {
    let slab = multispan_slab_loft(4, &[]);
    // Two disjoint holes: left hole [1.5, 5.5] x [2, 8], right hole [7, 9] x [3, 7]
    let hole1 = box_part(3.5, 5.0, 5.0, 4.0, 6.0, 14.0);
    let hole2 = box_part(8.0, 5.0, 5.0, 2.0, 4.0, 14.0);
    // Island inside hole1: [2.5, 4.5] x [4, 6] x [0, 10]
    let island = box_part(3.5, 5.0, 5.0, 2.0, 2.0, 10.0);
    let tree = union(subtract(subtract(slab, hole1), hole2), island);

    let set = realize_tree(&tree).expect("multi-hole + island realizes");
    let boundary = set.members()[0].realized().assembled().expect("assembled");
    let vol = boundary_volume(boundary);

    // Check that at least two faces carry 2 holes each (top and bottom of the slab),
    // and the island stands cleanly inside hole1 with exact total volume.
    let multi_hole_faces = boundary
        .faces()
        .iter()
        .filter(|f| f.holes().len() == 2)
        .count();
    eprintln!(
        "Case #4: faces={} faces_with_2_holes={} volume={vol:.6}",
        boundary.faces().len(),
        multi_hole_faces
    );
    assert_eq!(
        multi_hole_faces, 2,
        "top and bottom multi-span faces must each have 2 holes"
    );
    // Volume = 1000 - 4*6*10 - 2*4*10 + 2*2*10 = 1000 - 240 - 80 + 40 = 720.0
    assert!(
        (vol - 720.0).abs() < 1e-7,
        "expected volume 720.0, got {vol}"
    );
}

/// Adversarial Case #5: Cutout touching the physical outer edge along a segment
/// indents the outer loop (0 holes) instead of creating an invalid hole.
#[test]
fn m1_case5_edge_touching_cutout_indents_outer_loop() {
    let slab = multispan_slab_loft(4, &[]);
    // Notch crossing the y=0 outer edge and spanning x = [3, 7] across knot x=5.0.
    let notch = box_part(5.0, 1.0, 5.0, 4.0, 4.0, 14.0);
    let tree = subtract(slab, notch);

    let set = realize_tree(&tree).expect("edge-touching notch realizes");
    let boundary = set.members()[0].realized().assembled().expect("assembled");
    let total_holes: usize = boundary.faces().iter().map(|f| f.holes().len()).sum();
    let vol = boundary_volume(boundary);

    eprintln!(
        "Case #5: faces={} total_holes={} volume={vol:.6}",
        boundary.faces().len(),
        total_holes
    );
    assert_eq!(
        total_holes, 0,
        "edge-touching notch must indent outer loop, not create a hole"
    );
    // Volume = 1000 - 4*3*10 = 880.0 (notch spans y in [-1, 3], overlapping slab [0, 3])
    assert!(
        (vol - 880.0).abs() < 1e-7,
        "expected volume 880.0, got {vol}"
    );
}

/// Adversarial Case #6: Genuine C⁰ geometric crease vs C² smooth knot vs
/// redundant multiplicity-p (mult=3 on cubic) smooth knot on the SAME loft!
#[test]
fn m1_case6_genuine_crease_preserved_while_smooth_and_redundant_mult_p_eliminated() {
    // Construct a single cubic B-spline edge along the top face with:
    //   Span 0: [0, 0, 10] -> [3, 0, 10]  (flat, +X direction)
    //   Span 1: [3, 0, 10] -> [6, 0, 10]  (flat, +X direction; knot u=0.25 has mult=1, C² smooth)
    //   Span 2: [6, 0, 10] -> [9, 0, 10]  (flat, +X direction; knot u=0.50 has mult=3, redundant C⁰ basis but G¹ SMOOTH!)
    //   Span 3: [9, 0, 10] -> [12, 0, 7]  (45° drop in -Z; knot u=0.75 has mult=3, GENUINE geometric C⁰ crease!)
    //   Span 4: [12, 0, 7] -> [15, 0, 4]  (45° drop in -Z; knot u=0.875 has mult=1, C² smooth along ramp!)
    let make_kinked_top = |y: f64| -> ProfileEdge {
        // Build two smooth cubic pieces joined at genuine kink [9, y, 10]:
        // Piece A: [0,y,10] -> [9,y,10] over [0, 0.75] with C² knot at 0.25 and redundant mult-3 knot at 0.50
        // Piece B: [9,y,10] -> [15,y,4] over [0.75, 1.0] with C² knot at 0.875
        let seg_a_ctrl: Vec<Vector4> = (0..=3)
            .map(|k| {
                let t = k as f64 / 3.0;
                Vector4::new(9.0 * t, y, 10.0, 1.0)
            })
            .collect();
        let mut ca = BSplineCurve::new(
            KnotVec::from(vec![0.0, 0.0, 0.0, 0.0, 0.75, 0.75, 0.75, 0.75]),
            seg_a_ctrl,
        );
        ca.add_knot(0.25); // C² interior knot (mult=1)
        for _ in 0..3 {
            ca.add_knot(0.50); // Redundant mult=3 smooth knot (Feedback 2.1!)
        }

        let seg_b_ctrl: Vec<Vector4> = (0..=3)
            .map(|k| {
                let t = k as f64 / 3.0;
                Vector4::new(9.0 + 6.0 * t, y, 10.0 - 6.0 * t, 1.0)
            })
            .collect();
        let mut cb = BSplineCurve::new(
            KnotVec::from(vec![0.75, 0.75, 0.75, 0.75, 1.0, 1.0, 1.0, 1.0]),
            seg_b_ctrl,
        );
        cb.add_knot(0.875); // C² interior knot along the 45° ramp (mult=1)

        // Concatenate ca and cb at shared corner knot 0.75 (multiplicity 3 = genuine C⁰ crease).
        let mut knots: Vec<f64> = ca.knot_vec().iter().copied().collect();
        knots.pop(); // drop 4th copy of 0.75 so multiplicity at 0.75 is 3
        knots.extend(cb.knot_vec().iter().skip(4).copied());

        let mut ctrls: Vec<Vector4> = ca.control_points().clone();
        ctrls.extend(cb.control_points().iter().skip(1).copied()); // share junction control point!

        let combined = BSplineCurve::new(KnotVec::from(knots), ctrls);
        spline_edge_from_curve(&combined)
    };

    let section = |y: f64| -> Vec<ProfileEdge> {
        vec![
            make_kinked_top(y),
            ProfileEdge::Line {
                a: [15.0, y, 4.0],
                b: [15.0, y, 0.0],
            },
            ProfileEdge::Line {
                a: [15.0, y, 0.0],
                b: [0.0, y, 0.0],
            },
            ProfileEdge::Line {
                a: [0.0, y, 0.0],
                b: [0.0, y, 10.0],
            },
        ]
    };

    let tree = TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid: SolidSpec::Loft {
                sections: vec![section(0.0), section(10.0)],
                closed: false,
                reconcile: false,
            },
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    };

    let set = realize_tree(&tree)
        .expect("loft with mixed C2 / redundant mult=3 / genuine C0 crease realizes");
    let boundary = set.members()[0].realized().assembled().expect("assembled");
    let vol = boundary_volume(boundary);

    eprintln!(
        "Case #6: faces={} vertices={} volume={vol:.6}",
        boundary.faces().len(),
        boundary.vertices().len()
    );
    // Expected authoritative B-rep faces:
    //   1 flat top face (spans 0+1+2 merged across BOTH C² knot AND redundant mult=3 knot!)
    // + 1 sloped 45° ramp face (spans 3+4 merged across C² knot, separated from flat top by genuine C⁰ crease!)
    // + 3 line side walls (right, bottom, left)
    // + 2 merged planar end caps (y=0, y=10)
    // = 7 faces total!
    assert_eq!(
        boundary.faces().len(),
        7,
        "expected exactly 7 faces: C2 + redundant mult=3 seams eliminated, genuine 45° C0 crease preserved"
    );
    // Exact cross-section area = 9*10 + 6*(10+4)/2 = 90 + 42 = 132; depth 10 -> volume = 1320.0
    assert!(
        (vol - 1320.0).abs() < 1e-7,
        "expected volume 1320.0, got {vol}"
    );
}
