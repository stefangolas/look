use super::*;

#[test]
fn chunked_chord_ratio_equals_the_scan() -> Result<(), String> {
    let mut state = 0x51ed_270b_27a4_f1c3u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    for case in 0..200 {
        let m = 65 + (next() * 600.0) as usize;
        let scale = match case % 3 {
            0 => 1.0,
            1 => 300.0,
            _ => 1.0e-3, // H-3: synthetic test scale
        };
        let anchored: Vec<[f64; 2]> = (0..m)
            .map(|k| {
                let t = k as f64 / m as f64;
                let wobble = if case % 5 == 0 {
                    0.0
                } else {
                    (t * 9.0).sin() * 0.2
                };
                let zig = if case % 7 == 0 && k % 2 == 1 {
                    0.3
                } else {
                    0.0
                };
                if case % 11 == 0 && k % 3 == 0 && k > 0 {
                    // repeated point: a zero-length segment
                    [scale * (t - 1.0 / m as f64), scale * wobble]
                } else {
                    [scale * t, scale * (wobble + zig)]
                }
            })
            .collect();
        let candidate: Vec<[f64; 2]> = match case % 4 {
            0 => anchored.clone(), // exact duplicate: ties at zero
            1 => anchored
                .iter()
                .map(|p| {
                    [
                        p[0] + scale * 1.0e-4 * (next() - 0.5),
                        p[1] + scale * 1.0e-4 * (next() - 0.5),
                    ]
                })
                .collect(),
            2 => (0..40)
                .map(|_| [scale * next(), scale * (next() - 0.5)])
                .collect(),
            _ => anchored
                .iter()
                .rev()
                .map(|p| [p[0], p[1] + scale * 0.01])
                .collect(),
        };
        for bound in [INTERIOR_RETRACE_RATIO, f64::INFINITY, 0.0] {
            let expected = scan_chord_ratio_up_to(&candidate, &anchored, bound)
                .ok_or_else(|| String::from("a positive segment"))?
                .map(f64::to_bits);
            assert_eq!(
                chunked_chord_ratio_up_to(&candidate, &anchored, bound).map(f64::to_bits),
                expected,
                "case {case} bound {bound}"
            );
        }
    }
    Ok(())
}

#[test]
fn bounded_chord_ratio_decides_and_reports_as_the_full_ratio() -> Result<(), String> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let bound = INTERIOR_RETRACE_RATIO;
    for case in 0..3000 {
        let n = 1 + (next() * 12.0) as usize;
        let m = 1 + (next() * 12.0) as usize;
        let noise = match case % 4 {
            0 => 0.0,
            1 => 1.0e-4, // H-3: synthetic test noise
            2 => 1.0e-2, // H-3: synthetic test noise
            _ => 0.3,
        };
        let base: Vec<[f64; 2]> = (0..m)
            .map(|k| [k as f64 / m as f64, (k as f64 * 0.7).sin() * 0.1])
            .collect();
        let mut anchored = base.clone();
        if case % 9 == 0 {
            // degenerate: every segment zero length
            anchored = vec![[0.5, 0.5]; m.max(2)];
        }
        let mut candidate = Vec::with_capacity(n);
        for _ in 0..n {
            let k = (next() * m as f64) as usize % m;
            let &bk = base.get(k).ok_or_else(|| String::from("base[k]"))?;
            candidate.push([
                bk[0] + noise * (next() - 0.5),
                bk[1] + noise * (next() - 0.5),
            ]);
        }
        let full = chord_ratio(&candidate, &anchored);
        let bounded = chord_ratio_up_to(&candidate, &anchored, bound);
        match (full, bounded) {
            (None, None) => {}
            (Some(full), Some(Ok(ratio))) => {
                assert!(full <= bound);
                assert_eq!(full.to_bits(), ratio.to_bits());
            }
            (Some(full), Some(Err(()))) => assert!(full > bound),
            other => return Err(format!("case {case}: {other:?}")),
        }
    }
    Ok(())
}
use crate::boolean::float_march::MarchPoint;
use crate::boolean::nary::carrier_bspline::RationalPatch;
use crate::boolean::nary::{
    CarrierClass, CellSide, GraphCell, LeafBoundary, ParameterizedRootWitness, RegularChart,
    UniformKrawczykData, UniquenessWitness,
};
use crate::face_arrangement::assemble_float;
use crate::transversal::intersection_curve::intersection_curves;
use truck_geometry::prelude::{BoundedSurface, Point3};
use truck_meshalgo::prelude::StructuredMesh;

use super::super::float_trace::{EdgeFaceSeed, SeedId};

fn rational_net() -> Result<super::super::nary::RationalNet, String> {
    super::super::nary::RationalNet::from_parts(
        2,
        1,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
        vec![
            [0.0, 0.0, 0.0],
            [0.5, 0.0, 0.5],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.5, 1.0, 0.5],
            [1.0, 1.0, 0.0],
        ],
        vec![1.0; 6],
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    )
    .ok_or_else(|| String::from("the synthetic net is well formed"))
}

#[test]
fn conversion_evaluates_identically_on_a_grid() -> Result<(), String> {
    let net = rational_net()?;
    let surface = net_surface(&net).map_err(|err| format!("the net converts: {err}"))?;
    let patch = RationalPatch::new(
        net.points().to_vec(),
        net.weights().to_vec(),
        net.degrees().0,
        net.degrees().1,
    )
    .map_err(|err| format!("the rational patch admits: {err:?}"))?;
    for i in 0..=8 {
        for j in 0..=8 {
            let u = i as f64 / 8.0;
            let v = j as f64 / 8.0;
            let a = surface.subs(u, v);
            let b = patch
                .eval(u, v)
                .map_err(|err| format!("the patch evaluates: {err:?}"))?;
            let scale = 1.0 + a.x.abs() + a.y.abs() + a.z.abs();
            assert!((a.x - b[0]).abs() <= 1.0e-12 * scale);
            assert!((a.y - b[1]).abs() <= 1.0e-12 * scale);
            assert!((a.z - b[2]).abs() <= 1.0e-12 * scale);
        }
    }
    Ok(())
}

fn cube_boundary() -> Result<LeafBoundary, String> {
    let vertices = vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];
    let quads = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    LeafBoundary::from_parts(
        vertices,
        quads
            .iter()
            .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
            .collect(),
    )
    .ok_or_else(|| String::from("the cube is closed and oriented"))
}

#[test]
fn a_float_leaf_is_never_certified() -> Result<(), String> {
    let leaf = LeafSolid::from_boundary(0, cube_boundary()?);
    let arcs = vec![ArcDraft {
        run: 0,
        preimages: Vec::new(),
        vertices: vec![[0.5, 0.0], [0.5, 1.0]],
        tube_radius: POINT_TOL,
    }];
    let certificate = assemble_float([[0.0, 0.0], [1.0, 1.0]], arcs)
        .map_err(|err| format!("the float DCEL assembles: {err:?}"))?;
    let cells = lift_float_leaves(&certificate, &leaf, FaceRef::new(0, 0), &[], &[]);
    assert!(!cells.is_empty(), "the float arrangement lifts faces");
    let bounded = certificate
        .dcel
        .faces
        .iter()
        .filter(|face| face.bounded)
        .count();
    assert_eq!(
        bounded, 2,
        "one chord splits the face into two bounded halves"
    );
    assert!(
        cells
            .iter()
            .all(|cell| !matches!(cell.grade(), P2Grade::Certified)),
        "no float-derived leaf is ever certified"
    );
    Ok(())
}

fn unit_surface() -> NurbsSurface<Vector4> {
    let homogeneous = |point: Point3| Vector4::new(point.x, point.y, point.z, 1.0);
    let control = vec![
        vec![
            homogeneous(Point3::new(0.0, 0.0, 0.0)),
            homogeneous(Point3::new(0.0, 1.0, 0.0)),
        ],
        vec![
            homogeneous(Point3::new(1.0, 0.0, 0.0)),
            homogeneous(Point3::new(1.0, 1.0, 0.0)),
        ],
    ];
    NurbsSurface::new(BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        control,
    ))
}

/// The vertical plane `x = 0.5`, parameterized `(s, t) -> (0.5, s, t)`.
fn vertical_surface() -> NurbsSurface<Vector4> {
    let homogeneous = |point: Point3| Vector4::new(point.x, point.y, point.z, 1.0);
    let control = vec![
        vec![
            homogeneous(Point3::new(0.5, 0.0, 0.0)),
            homogeneous(Point3::new(0.5, 0.0, 1.0)),
        ],
        vec![
            homogeneous(Point3::new(0.5, 1.0, 0.0)),
            homogeneous(Point3::new(0.5, 1.0, 1.0)),
        ],
    ];
    NurbsSurface::new(BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        control,
    ))
}

/// A certified fallback arc with no identity lists survives deduplication.
#[test]
fn a_fallback_arc_with_no_ids_survives_dedup() {
    let arc = FaceArc {
        points: vec![[0.0, 0.0], [0.5, 0.0], [1.0, 0.0]], // H-3: unit square chord
        ids: Vec::new(),
        canonical: Vec::new(),
        partner: Some(0),
        origin: None,
        also: Vec::new(),
    };
    let deduped = dedup_face_arc(arc);
    assert_eq!(
        deduped.points.len(),
        3,
        "the fallback arc keeps its points when ids/canonical are absent"
    );
    assert!(deduped.ids.is_empty());
    assert!(deduped.canonical.is_empty());
}

/// A fallback arc end on an authored edge with no seed names that edge.
#[test]
fn a_fallback_end_without_a_seed_names_its_authored_edge() -> Result<(), String> {
    let leaf = LeafSolid::from_boundary(0, cube_boundary()?);
    let tau_in = Policy::default_construction().tau_in;
    let edge = fallback_end_edge_without_seed(
        &leaf,
        (0, 0),
        [0.5, 0.0],
        [0.5, 0.0, 0.0], // H-3: the uv end's model point
        1,
        &[],
        tau_in,
    );
    assert_eq!(
        edge,
        Some((0, 3)),
        "the boundary end names the authored edge it lies on"
    );

    let seed = EdgeFaceSeed {
        id: SeedId {
            edge_leaf: 0,
            edge_lo: 0,
            edge_hi: 3,
            other_leaf: 1,
            other_face: 0,
            root: 0,
        },
        tau: 0.0,               // H-3: measured fixture parameter
        model: [0.5, 0.0, 0.0], // H-3: the uv end's model point
        uv_incident: vec![((0, 0), [0.5, 0.0])],
        uv_other: [0.5, 0.5], // H-3: fixture partner parameter
        edge_side_gap: 0.0,   // H-3: measured fixture gap
        broadphase_miss: false,
        other_crossed: true,
    };
    assert_eq!(
        fallback_end_edge_without_seed(
            &leaf,
            (0, 0),
            [0.5, 0.0],
            [0.5, 0.0, 0.0], // H-3: the uv end's model point
            1,
            std::slice::from_ref(&seed),
            tau_in
        ),
        None,
        "a seed on the authored edge supplies the shared identity"
    );
    Ok(())
}

/// A chart-seeded march lies on both surfaces within `tau_in`.
#[test]
fn a_chart_seeded_arc_lies_on_both_surfaces() -> Result<(), String> {
    let left = unit_surface();
    let right = vertical_surface();
    let tau_in = Policy::default_construction().tau_in;
    let unit_trim = FaceTrim {
        polygon: vec![
            [0.0, 0.0], // H-3: unit parameter square
            [1.0, 0.0], // H-3: unit parameter square
            [1.0, 1.0], // H-3: unit parameter square
            [0.0, 1.0], // H-3: unit parameter square
        ],
        holes: Vec::new(),
    };
    let arc = march_certified_seed(
        &left,
        &right,
        [0.5, 0.5], // H-3: (0.5, 0.5, 0) on z=0
        [0.5, 0.0], // H-3: (0.5, 0.5, 0) on x=0.5
        Some(&unit_trim),
        Some(&unit_trim),
        tau_in,
    )
    .map_err(|err| format!("the seed lies on the transversal intersection: {err:?}"))?;
    assert!(arc.left.len() >= 2 && arc.right.len() >= 2);
    for (uv_left, uv_right) in arc.left.iter().zip(arc.right.iter()) {
        let a = left.subs(uv_left[0], uv_left[1]);
        let b = right.subs(uv_right[0], uv_right[1]);
        let gap = ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt();
        assert!(
            gap <= tau_in,
            "the marched point is off the intersection: {gap:e}"
        );
    }
    Ok(())
}

/// A non-converging seed is a typed residual, not a dropped arc.
#[test]
fn a_non_converging_seed_is_a_typed_residual() {
    let left = unit_surface();
    let right = vertical_surface();
    let tau_in = Policy::default_construction().tau_in;
    let residual = march_certified_seed(
        &left,
        &right,
        [0.0, 0.5], // H-3: (0, 0.5, 0), 0.5 from x=0.5
        [0.5, 0.0], // H-3: (0.5, 0.5, 0)
        None,
        None,
        tau_in,
    );
    assert!(
        residual.is_err(),
        "a seed farther than tau_in from the intersection is a residual"
    );
    let parallel = march_certified_seed(&left, &left, [0.5, 0.5], [0.5, 0.5], None, None, tau_in);
    assert!(
        parallel.is_err(),
        "coincident surfaces have no transverse tangent"
    );
}

/// Two charts of one chain that lie on separate arcs each seed a march; a
/// chart already covered by an emitted arc does not march again.
#[test]
fn a_two_chart_chain_emits_two_separate_arcs() -> Result<(), String> {
    let left = unit_surface();
    let right = vertical_surface();
    let tau_in = Policy::default_construction().tau_in;
    // A C-shaped trim keeps two y windows on the intersection x = 0.5.
    let trim = FaceTrim {
        polygon: vec![
            [0.4, 0.1],   // H-3: trim window corner
            [0.6, 0.1],   // H-3: trim window corner
            [0.6, 0.35],  // H-3: trim window corner
            [0.45, 0.35], // H-3: trim notch
            [0.45, 0.65], // H-3: trim notch
            [0.6, 0.65],  // H-3: trim window corner
            [0.6, 0.9],   // H-3: trim window corner
            [0.4, 0.9],   // H-3: trim window corner
        ],
        holes: Vec::new(),
    };
    let chain = certified_chain(vec![
        graph_cell(0, 0, [0.4, 0.6], [[0.2, 0.3], [0.2, 0.3], [0.0, 0.1]])?,
        graph_cell(1, 0, [0.4, 0.6], [[0.7, 0.8], [0.7, 0.8], [0.0, 0.1]])?,
    ])?;
    let mut residuals = Vec::new();
    let arcs = certified_arcs(
        &chain,
        &left,
        &right,
        Some(&trim),
        None,
        tau_in,
        &mut residuals,
    );
    assert_eq!(
        arcs.len(),
        2,
        "two charts on separate arcs emit two arcs: {residuals:?}"
    );
    assert!(residuals.is_empty(), "no arc was truncated: {residuals:?}");
    Ok(())
}

/// A half that stops at `StepFloor` is a typed residual and emits no arc.
#[test]
fn a_step_floor_stop_emits_no_arc_and_records_the_residual() -> Result<(), String> {
    let point = MarchPoint {
        uv0: [0.5, 0.25], // H-3: synthetic marched point
        uv1: [0.25, 0.0], // H-3: synthetic marched point
        residual: 0.0,    // H-3: exact synthetic point
    };
    let forward = MarchOutcome {
        points: vec![point],
        stop: MarchStop::StepFloor,
        eta: 0.0,    // H-3: exact synthetic point
        length: 0.1, // H-3: synthetic marched length
        steps: 1,
    };
    let backward = MarchOutcome {
        points: vec![point],
        stop: MarchStop::LeftDomain,
        eta: 0.0,    // H-3: exact synthetic point
        length: 0.0, // H-3: synthetic marched length
        steps: 0,
    };
    match combine_certified_halves(&forward, &backward) {
        Err(CertifiedMarchError::Truncated { stop, length }) => {
            assert_eq!(stop, "step_floor");
            assert!((length - 0.1).abs() <= f64::EPSILON);
        }
        Err(err) => {
            return Err(format!(
                "a StepFloor half must be a typed residual, not an arc: {err:?}"
            ));
        }
        Ok(_) => {
            return Err(String::from(
                "a StepFloor half must be a typed residual, not an arc",
            ));
        }
    }

    let left = unit_surface();
    let right = vertical_surface();
    let tau_in = Policy::default_construction().tau_in;
    let chain = certified_chain(vec![graph_cell(
        0,
        0,
        [0.4, 0.6],
        [[0.1, 0.2], [0.1, 0.2], [0.3, 0.4]],
    )?])?;
    let mut residuals = Vec::new();
    let arcs = certified_arcs(&chain, &left, &right, None, None, tau_in, &mut residuals);
    assert!(arcs.is_empty(), "a non-converging chain emits no arc");
    assert_eq!(
        residuals.len(),
        1,
        "the empty chain records one March residual: {residuals:?}"
    );
    let r0 = residuals
        .first()
        .ok_or_else(|| String::from("residuals[0]"))?;
    assert!(r0.contains("no marchable chart"));
    Ok(())
}

/// A failed chart whose centre no emitted arc covers is a March residual;
/// a failed chart that a later arc covers is only a witness count.
#[test]
fn a_failed_chart_far_from_every_emitted_arc_is_a_residual() -> Result<(), String> {
    let left = unit_surface();
    let right = vertical_surface();
    let tau_in = Policy::default_construction().tau_in;
    let trim = FaceTrim {
        polygon: vec![
            [0.4, 0.1],   // H-3: trim window corner
            [0.6, 0.1],   // H-3: trim window corner
            [0.6, 0.35],  // H-3: trim window corner
            [0.45, 0.35], // H-3: trim notch
            [0.45, 0.65], // H-3: trim notch
            [0.6, 0.65],  // H-3: trim window corner
            [0.6, 0.9],   // H-3: trim window corner
            [0.4, 0.9],   // H-3: trim window corner
        ],
        holes: Vec::new(),
    };
    let chain = certified_chain(vec![
        graph_cell(0, 0, [0.4, 0.6], [[0.2, 0.3], [0.2, 0.3], [0.0, 0.1]])?,
        // The second chart's partner seed is 0.5 off the intersection.
        graph_cell(1, 0, [0.4, 0.6], [[0.7, 0.8], [0.7, 0.8], [0.45, 0.55]])?,
    ])?;
    let mut residuals = Vec::new();
    let arcs = certified_arcs(
        &chain,
        &left,
        &right,
        Some(&trim),
        None,
        tau_in,
        &mut residuals,
    );
    assert_eq!(arcs.len(), 1, "the good chart emits one arc");
    assert_eq!(
        residuals.len(),
        1,
        "the failed chart far from the arc records one residual: {residuals:?}"
    );
    let r0 = residuals
        .first()
        .ok_or_else(|| String::from("residuals[0]"))?;
    assert!(
        r0.contains("chart 1"),
        "the residual carries the failed chart's detail: {residuals:?}"
    );
    Ok(())
}

/// Coverage is measured to the marched curve, not only to its vertices, so
/// a chart midway along a long segment emits no second arc.
#[test]
fn a_chart_midway_along_a_marched_segment_is_covered() -> Result<(), String> {
    let left = unit_surface();
    let right = vertical_surface();
    let tau_in = 1.0e-3; // H-3: below the marched point spacing
    let trim = FaceTrim {
        polygon: vec![
            [0.0, 0.0], // H-3: unit parameter square
            [1.0, 0.0], // H-3: unit parameter square
            [1.0, 1.0], // H-3: unit parameter square
            [0.0, 1.0], // H-3: unit parameter square
        ],
        holes: Vec::new(),
    };
    let chain = certified_chain(vec![
        graph_cell(0, 0, [0.4, 0.6], [[0.2, 0.3], [0.2, 0.3], [0.0, 0.001]])?,
        // Midway between two marched vertices (0.50 and 0.55), on the arc.
        graph_cell(
            1,
            0,
            [0.4, 0.6],
            [[0.525, 0.535], [0.525, 0.535], [0.0, 0.001]],
        )?,
    ])?;
    let mut residuals = Vec::new();
    let arcs = certified_arcs(
        &chain,
        &left,
        &right,
        Some(&trim),
        Some(&trim),
        tau_in,
        &mut residuals,
    );
    assert_eq!(
        arcs.len(),
        1,
        "the second chart is covered by the long segment: {residuals:?}"
    );
    assert!(
        residuals.is_empty(),
        "no residual is recorded: {residuals:?}"
    );
    Ok(())
}

#[test]
fn a_tolerance_joined_vertex_is_float_decided() -> Result<(), String> {
    let leaf = LeafSolid::from_boundary(0, cube_boundary()?);
    let arcs = vec![ArcDraft {
        run: 0,
        preimages: Vec::new(),
        vertices: vec![[0.5, 0.0], [0.5, 1.0]],
        tube_radius: POINT_TOL,
    }];
    let certificate = assemble_float([[0.0, 0.0], [1.0, 1.0]], arcs)
        .map_err(|err| format!("the float DCEL assembles: {err:?}"))?;
    // The certified override names the run certified, but the run carries a
    // tolerance join: every leaf touching it must be FloatDecided.
    let cells = lift_float_leaves(&certificate, &leaf, FaceRef::new(0, 0), &[0], &[0]);
    assert!(!cells.is_empty(), "the arrangement lifts the certified run");
    assert!(
        cells
            .iter()
            .all(|cell| !matches!(cell.grade(), P2Grade::Certified)),
        "a tolerance-joined certified run makes the leaf FloatDecided"
    );
    Ok(())
}

#[test]
fn a_bridge_to_a_joined_vertex_is_float_decided() -> Result<(), String> {
    let leaf = LeafSolid::from_boundary(0, cube_boundary()?);
    let arcs = vec![ArcDraft {
        run: 0,
        preimages: Vec::new(),
        vertices: vec![[0.5, 0.05], [0.5, 0.95]],
        tube_radius: 0.1,
    }];
    let certificate = assemble_float([[0.0, 0.0], [1.0, 1.0]], arcs)
        .map_err(|err| format!("the float DCEL assembles: {err:?}"))?;
    // The DCEL bridges both interior ends to the boundary. Those bridge
    // edges are not original face-boundary edges, so a leaf bounded by one
    // is never certified even though the run itself is certified.
    let cells = lift_float_leaves(&certificate, &leaf, FaceRef::new(0, 0), &[0], &[]);
    assert!(!cells.is_empty(), "the arrangement lifts the bridged run");
    assert!(
        cells
            .iter()
            .all(|cell| !matches!(cell.grade(), P2Grade::Certified)),
        "a bridged tolerance vertex makes the leaf FloatDecided"
    );
    Ok(())
}

#[test]
fn no_intersection_yields_no_curve() -> Result<(), String> {
    let left = quad_surface(
        &LeafSolid::from_boundary(0, cube_boundary()?),
        FaceRef::new(0, 1),
    )
    .map_err(|err| format!("the top face converts: {err}"))?;
    let vertices = vec![
        [0.0, 0.0, 3.0],
        [1.0, 0.0, 3.0],
        [1.0, 1.0, 3.0],
        [0.0, 1.0, 3.0],
        [0.0, 0.0, 4.0],
        [1.0, 0.0, 4.0],
        [1.0, 1.0, 4.0],
        [0.0, 1.0, 4.0],
    ];
    let face = [0, 3, 2, 1];
    let _ = (vertices, face);
    let right = {
        let homogeneous = |point: Point3| Vector4::new(point.x, point.y, point.z, 1.0);
        let control = vec![
            vec![
                homogeneous(Point3::new(0.0, 0.0, 3.0)),
                homogeneous(Point3::new(0.0, 1.0, 3.0)),
            ],
            vec![
                homogeneous(Point3::new(1.0, 0.0, 3.0)),
                homogeneous(Point3::new(1.0, 1.0, 3.0)),
            ],
        ];
        NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            control,
        ))
    };
    let left_range = left.range_tuple();
    let right_range = right.range_tuple();
    let left_mesh = StructuredMesh::from_surface(&left, left_range, 0.05).destruct();
    let right_mesh = StructuredMesh::from_surface(&right, right_range, 0.05).destruct();
    assert!(intersection_curves(left, &left_mesh, right, &right_mesh)
        .is_none_or(|curves| curves.is_empty()));
    Ok(())
}

#[test]
fn an_end_farther_than_tau_in_is_a_residual() -> Result<(), String> {
    let Err(residual) = clip_and_join(
        &[[0.5, 0.5], [0.5, 0.8]],
        Policy::default_construction().tau_in,
        (FaceRef::new(0, 0), FaceRef::new(1, 0)),
        &unit_surface(),
    ) else {
        return Err(String::from("an interior end is not joined"));
    };
    assert_eq!(residual.kind, FloatResidualKind::FarEnd);
    assert!(residual.distance.unwrap_or(0.0) > 0.1);
    Ok(())
}

#[test]
fn an_end_within_tau_in_is_joined_and_recorded() -> Result<(), String> {
    let joined = clip_and_join(
        &[[0.5, 0.0], [0.5, 0.98]],
        Policy::default_construction().tau_in,
        (FaceRef::new(0, 0), FaceRef::new(1, 0)),
        &unit_surface(),
    )
    .map_err(|err| format!("the curve clips: {err:?}"))?
    .ok_or_else(|| String::from("the curve survives"))?;
    assert!(joined.joined);
    assert!(joined.joined_distance > 0.0);
    assert_eq!(joined.polyline.last().copied(), Some([0.5, 1.0]));
    Ok(())
}

fn corner_seed(
    edge_leaf: usize,
    other_leaf: usize,
    other_face: u32,
    incident: (usize, u32),
    model: [f64; 3],
) -> EdgeFaceSeed {
    EdgeFaceSeed {
        id: SeedId {
            edge_leaf,
            edge_lo: 0,
            edge_hi: 1,
            other_leaf,
            other_face,
            root: 0,
        },
        tau: 0.5, // H-3: midpoint along the authored edge
        model,
        uv_incident: vec![(incident, [0.0, 0.0])], // H-3: exact chart corner of the incident face
        uv_other: [0.0, 0.0],                      // H-3: projection onto the other face
        edge_side_gap: 0.0,                        // H-3: synthetic seeds have no side gap
        broadphase_miss: false,
        other_crossed: true,
    }
}

#[test]
fn edge_seed_endpoint_lands_exactly_on_its_chart_side() {
    let mut stats = SeedConformity::default();
    let mut uv = [0.3, 4.0e-12]; // H-3: measured off-side endpoint on the bottom chart side
    let c_lo = [0.0, 0.0]; // H-3: authored chart corner
    let c_hi = [1.0, 0.0]; // H-3: authored chart corner
    snap_endpoint_to_side(&mut uv, c_lo, c_hi, &mut stats);
    assert_eq!(uv, [0.3, 0.0]); // H-3: bit-exact side, retained along-edge coordinate
    assert_eq!(stats.snapped, 1);
    assert_eq!(stats.non_axis, 0);
    assert_eq!(stats.snap_refused, 0);
    assert!(stats.duv_max > 0.0); // H-3: the off-side distance was recorded
}

#[test]
fn edge_seed_on_a_non_axis_side_is_counted_not_snapped() {
    let mut stats = SeedConformity::default();
    let mut uv = [0.3, 0.6]; // H-3: interior point of a diagonal chart side
    let c_lo = [0.0, 0.0]; // H-3: authored chart corner
    let c_hi = [1.0, 1.0]; // H-3: authored chart corner
    snap_endpoint_to_side(&mut uv, c_lo, c_hi, &mut stats);
    assert_eq!(uv, [0.3, 0.6]); // H-3: a non-axis side leaves the point unchanged
    assert_eq!(stats.non_axis, 1);
    assert_eq!(stats.snapped, 0);
    assert_eq!(stats.snap_refused, 0);
}

#[test]
fn edge_edge_corner_seeds_share_one_identity() {
    let a = corner_seed(0, 1, 5, (0, 7), [0.0, 0.0, 0.0]); // H-3: corner model
    let b = corner_seed(1, 0, 7, (1, 5), [1.0e-12, 0.0, 0.0]); // H-3: 1e-12 from the corner
    let mut stats = SeedConformity::default();
    let (ids, models, rep_of, _members) = seed_identities(
        &[a.clone(), b.clone()],
        Policy::default_construction().tau_in,
        &mut stats,
    );
    assert_eq!(ids.get(&a.id), ids.get(&b.id));
    assert_eq!(models.get(&a.id), Some(&a.model));
    assert_eq!(models.get(&b.id), Some(&a.model));
    assert_eq!(rep_of.get(&a.id), rep_of.get(&b.id));
    assert_eq!(stats.corners, 1);
    assert!((stats.corner_eta_max - 1.0e-12).abs() <= 1.0e-15); // H-3: recorded corner eta
}

#[test]
fn same_edge_seeds_against_two_leaves_at_one_point_share_an_identity() {
    // corner_fl m015: leaf 1 edge 3-23 crosses coplanar faces 0:254 and
    // 19:22 at one point (3e-13 apart).
    let a = corner_seed(1, 0, 254, (1, 56), [-19.6, 731.4, 410.2]);
    let b = corner_seed(1, 19, 22, (1, 56), [-19.6 + 3.0e-13, 731.4, 410.2]);
    let (ids, ..) = seed_identities(
        &[a.clone(), b.clone()],
        Policy::default_construction().tau_in,
        &mut SeedConformity::default(),
    );
    assert_eq!(ids.get(&a.id), ids.get(&b.id));
}

#[test]
fn same_edge_seeds_against_two_leaves_apart_keep_two_identities() {
    // Within tau_in but not rounding: two crossings, not one point.
    let a = corner_seed(1, 0, 254, (1, 56), [-19.6, 731.4, 410.2]);
    let b = corner_seed(1, 19, 22, (1, 56), [-19.6 + 1.0e-3, 731.4, 410.2]);
    let (ids, ..) = seed_identities(
        &[a.clone(), b.clone()],
        Policy::default_construction().tau_in,
        &mut SeedConformity::default(),
    );
    assert_ne!(ids.get(&a.id), ids.get(&b.id));
}

#[test]
fn seeds_at_one_point_to_rounding_share_an_identity() {
    // Different leaves' edges, different faces. Coincident to rounding
    // (1e-12 apart at |x| ~ 30): one point. 4e-7 apart: within the band
    // but not exact (the exact band here is 3.1e-8), two points; the
    // legacy band rule merges them.
    let a = corner_seed(0, 1, 5, (0, 7), [10.0, 20.0, 30.0]);
    let pair = |dz: f64| {
        let mut b = corner_seed(2, 3, 9, (2, 4), [10.0, 20.0, 30.0 + dz]);
        b.id.edge_lo = 7;
        b.id.edge_hi = 8;
        let (ids, ..) = seed_identities(
            &[a.clone(), b.clone()],
            Policy::default_construction().tau_in,
            &mut SeedConformity::default(),
        );
        ids.get(&a.id) == ids.get(&b.id)
    };
    assert!(pair(1.0e-12), "coincident to rounding: one point");
    assert!(!pair(4.0e-7), "within the band but not exact: two points");
}

#[test]
fn seeds_of_one_vertex_on_one_face_are_left_to_the_corner_rule() {
    // One leaf, edges 0-1 and 1-2 through vertex 1, against one face,
    // at a non-corner chart point: not unioned by the rounding pass.
    let a = corner_seed(1, 0, 123, (1, 7), [10.0, 20.0, 30.0]);
    let mut b = corner_seed(1, 0, 123, (1, 8), [10.0, 20.0, 30.0]);
    b.id.edge_lo = 1;
    b.id.edge_hi = 2;
    let mut a = a;
    a.uv_incident = vec![((1, 7), [0.3, 0.4])];
    b.uv_incident = vec![((1, 8), [0.3, 0.4])];
    let (ids, ..) = seed_identities(
        &[a.clone(), b.clone()],
        Policy::default_construction().tau_in,
        &mut SeedConformity::default(),
    );
    assert_ne!(ids.get(&a.id), ids.get(&b.id));
}

#[test]
fn an_arc_point_rounded_just_past_the_square_lands_on_it() -> Result<(), String> {
    // corner_fl m009 arc 0 on face 2:6 ends at v = 1 + 1e-9.
    let mut out = BTreeMap::new();
    out.insert(
        (2usize, 6u32),
        vec![run_arc(
            vec![[0.39, 0.5], [0.3905, 1.0000000009999954], [-2.0e-7, 0.5]],
            vec![1, 2, 3],
            0,
        )],
    );
    clamp_arc_points_onto_square(&mut out);
    let points = &out
        .get(&(2, 6))
        .and_then(|arcs| arcs.first())
        .ok_or_else(|| String::from("out[&(2, 6)][0]"))?
        .points;
    assert_eq!(points.get(1).copied(), Some([0.3905, 1.0]));
    // A real overshoot (2e-7 > 1e-8) is not rounding and stays outside.
    assert_eq!(points.get(2).copied(), Some([-2.0e-7, 0.5]));
    Ok(())
}

fn run_arc(points: Vec<[f64; 2]>, ids: Vec<u64>, origin: usize) -> FaceArc {
    let canonical = points.iter().map(|p| [p[0], p[1], 0.0]).collect();
    FaceArc {
        points,
        ids,
        canonical,
        partner: Some(origin),
        origin: Some((origin, (origin, 0))),
        also: Vec::new(),
    }
}

#[test]
fn a_run_two_arcs_share_on_one_face_is_cut_from_the_later() -> Result<(), String> {
    // Arc 0 runs P..Q; arc 1 runs from R through P and Q on to S along
    // the same line with its own interior points (corner_fl m015 face
    // 1:56, arcs 633 and 835).
    let (p, q, r, s) = (1u64, 2u64, 3u64, 4u64);
    let first = run_arc(vec![[0.2, 0.2], [0.25, 0.2], [0.3, 0.2]], vec![p, 10, q], 0);
    let second = run_arc(
        vec![[0.1, 0.2], [0.2, 0.2], [0.27, 0.2], [0.3, 0.2], [0.4, 0.2]],
        vec![r, p, 20, q, s],
        1,
    );
    let mut out = BTreeMap::new();
    out.insert((1usize, 56u32), vec![first.clone(), second]);
    drop_coincident_runs(&mut out);
    let arcs = out
        .get(&(1, 56))
        .ok_or_else(|| String::from("out[&(1, 56)]"))?;
    assert_eq!(arcs.len(), 3);
    assert_eq!(arcs.first().map(|a| &a.ids), Some(&first.ids));
    assert_eq!(
        arcs.get(1).map(|a| a.ids.as_slice()),
        Some([r, p].as_slice())
    );
    assert_eq!(
        arcs.get(2).map(|a| a.ids.as_slice()),
        Some([q, s].as_slice())
    );
    Ok(())
}

fn test_box_leaf(leaf: usize, lo: [f64; 3], hi: [f64; 3]) -> Result<LeafSolid, String> {
    let corners = [
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ];
    let quads = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let boundary = LeafBoundary::from_parts(
        corners.to_vec(),
        quads
            .iter()
            .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
            .collect(),
    )
    .ok_or_else(|| String::from("the synthetic box is closed and oriented"))?;
    Ok(LeafSolid::from_boundary(leaf as u64, boundary))
}

#[test]
fn faces_of_two_leaves_on_one_plane_are_tagged_coplanar() -> Result<(), String> {
    // Box 1 sits on box 0's top: its bottom face (0) lies in box 0's top
    // plane (face 1), back to back. Box 2 floats 1e-3 above with its own
    // extents (no shared side planes): no tag.
    let leaves = vec![
        test_box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])?,
        test_box_leaf(1, [0.2, 0.2, 1.0], [0.8, 0.8, 2.0])?,
        test_box_leaf(2, [0.3, 0.3, 1.001], [0.7, 0.7, 2.5])?,
    ];
    let tags = coplanar_face_pairs(&leaves);
    assert!(tags.contains(&((0, 1), (1, 0))));
    assert!(!tags.iter().any(|(a, b)| a.0 == 2 || b.0 == 2));
    Ok(())
}

#[test]
fn an_arc_end_on_a_coplanar_partners_arc_joins_it_and_the_runs_merge() -> Result<(), String> {
    // corner_rl m015 face 1:66: arc 737 (against 0:255) ends at seed 0x0a
    // a chord sag off arc 1209 (against 25:23, coplanar with 0:255). The
    // end is inserted into 1209 at the uv where 737 ends, the two then
    // share both ends of their common run, and the run merges.
    let make = || {
        let mut short = run_arc(vec![[0.2, 0.2], [0.5, 0.2]], vec![1, 2], 0);
        short.origin = Some((0, (0, 5)));
        let mut long = run_arc(vec![[0.2, 0.2], [0.8, 0.200_000_8]], vec![1, 3], 1);
        long.origin = Some((1, (1, 7)));
        let mut out = BTreeMap::new();
        out.insert((2usize, 9u32), vec![short, long]);
        out
    };
    let mut coplanar = BTreeSet::new();
    coplanar.insert(((0usize, 5u32), (1usize, 7u32)));
    let mut tagged = make();
    insert_arc_t_junctions_with(&mut tagged, &coplanar);
    let long = tagged
        .get(&(2, 9))
        .and_then(|arcs| arcs.get(1))
        .ok_or_else(|| String::from("tagged[&(2, 9)][1]"))?;
    assert_eq!(long.ids, vec![1, 2, 3]);
    assert_eq!(
        long.points.get(1).copied(),
        Some([0.5, 0.2]),
        "the end's own uv, not the interpolated one"
    );
    drop_coincident_runs_with(&mut tagged, &coplanar);
    let arcs = tagged
        .get(&(2, 9))
        .ok_or_else(|| String::from("tagged[&(2, 9)]"))?;
    assert!(
        arcs.iter()
            .filter(|arc| arc.ids.contains(&1) && arc.ids.contains(&2))
            .count()
            == 1,
        "one curve from 1 to 2: {arcs:?}"
    );
    // Untagged (or 4e-7 uv off without the tag) nothing is inserted.
    let mut untagged = make();
    insert_arc_t_junctions_with(&mut untagged, &BTreeSet::new());
    let untagged_long = untagged
        .get(&(2, 9))
        .and_then(|arcs| arcs.get(1))
        .ok_or_else(|| String::from("untagged[&(2, 9)][1]"))?;
    assert_eq!(untagged_long.ids, vec![1, 3]);
    Ok(())
}

#[test]
fn a_coplanar_guest_edge_is_imprinted_on_the_host_from_its_seeds() -> Result<(), String> {
    // Leaf 1's bottom face lies in leaf 0's bottom plane z = 0; its edge
    // x = 0.5 crosses leaf 0's bottom from y = 0 to y = 1. With seeds at
    // both ends, the edge is imprinted exactly as one chord on leaf 0's
    // bottom; without them, nothing (all or nothing per footprint).
    let leaves = [
        test_box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])?,
        test_box_leaf(1, [0.5, 0.0, 0.0], [1.5, 1.0, 1.0])?,
    ];
    let host = (0usize, 0u32);
    let seed = |lo: usize, hi: usize, model: [f64; 3], uv: [f64; 2]| EdgeFaceSeed {
        id: SeedId {
            edge_leaf: 1,
            edge_lo: lo,
            edge_hi: hi,
            other_leaf: 0,
            other_face: 0,
            root: 0,
        },
        tau: 0.0,
        model,
        uv_incident: vec![],
        uv_other: uv,
        edge_side_gap: 0.0,
        broadphase_miss: false,
        other_crossed: true,
    };
    // Leaf 1's vertices 0 = (0.5, 0, 0) and 3 = (0.5, 1, 0).
    let seeds = vec![
        seed(0, 4, [0.5, 0.0, 0.0], [0.5, 0.0]),
        seed(3, 7, [0.5, 1.0, 0.0], [0.5, 1.0 - 1.0e-12]),
    ];
    let mut ids = BTreeMap::new();
    let mut models = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        ids.insert(seed.id, 0x4000_0000_0000_0100 + index as u64);
        models.insert(seed.id, seed.model);
    }
    let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
    let plan = coplanar_imprint(
        &leaves,
        Some(&mut out),
        &mut ImprintBow::default(),
        None,
        None,
        &BTreeSet::new(),
        &seeds,
        &ids,
        &models,
        None,
    );
    assert!(
        plan.contains(&(host, (1, 0))),
        "the footprint resolves: {plan:?}"
    );
    let chords = out
        .get(&host)
        .ok_or_else(|| String::from("a chord on the host"))?;
    assert_eq!(chords.len(), 1);
    let chord0 = chords.first().ok_or_else(|| String::from("chords[0]"))?;
    let mut ends = chord0.ids.clone();
    ends.sort_unstable();
    assert_eq!(ends, vec![0x4000_0000_0000_0100, 0x4000_0000_0000_0101]);
    assert_eq!(chord0.partner, Some(1));
    // The end 1e-12 inside the border is placed on it.
    assert!(chord0.points.iter().any(|uv| uv[1] == 1.0));
    // No seeds: no chord, and the footprint is not planned.
    let mut empty: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
    let plan = coplanar_imprint(
        &leaves,
        Some(&mut empty),
        &mut ImprintBow::default(),
        None,
        None,
        &BTreeSet::new(),
        &[],
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
    );
    assert!(plan.is_empty() && empty.is_empty());
    Ok(())
}

#[test]
fn runs_against_coplanar_partners_merge_at_chord_sag() -> Result<(), String> {
    // Two arcs on one face against tagged coplanar partner faces differ
    // by 1e-3 of the chord: one curve. Untagged, the same gap is two.
    let make = || {
        let mut first = run_arc(vec![[0.2, 0.2], [0.5, 0.2], [0.8, 0.2]], vec![1, 10, 2], 0);
        first.origin = Some((0, (0, 5)));
        let mut second = run_arc(
            vec![[0.2, 0.2], [0.5, 0.2006], [0.8, 0.2]],
            vec![1, 20, 2],
            1,
        );
        second.origin = Some((1, (1, 7)));
        let mut out = BTreeMap::new();
        out.insert((2usize, 9u32), vec![first, second]);
        out
    };
    let mut tagged = make();
    let mut coplanar = BTreeSet::new();
    coplanar.insert(((0usize, 5u32), (1usize, 7u32)));
    drop_coincident_runs_with(&mut tagged, &coplanar);
    assert_eq!(
        tagged.get(&(2, 9)).map(Vec::len),
        Some(1),
        "tagged arcs merge"
    );
    let mut untagged = make();
    drop_coincident_runs_with(&mut untagged, &BTreeSet::new());
    assert_eq!(
        untagged.get(&(2, 9)).map(Vec::len),
        Some(2),
        "untagged arcs remain distinct"
    );
    Ok(())
}

#[test]
fn a_merged_coincident_run_keeps_the_dropped_arcs_leaf() -> Result<(), String> {
    // suspension_rear m000: on face 0:8 the walls of twin cutters 3 and 6
    // cross along one curve; the leaf-6 copy is merged into the leaf-3
    // arc, which must also cross leaf 6.
    let (p, q, r, s_) = (1u64, 2u64, 3u64, 4u64);
    let first = run_arc(vec![[0.2, 0.2], [0.25, 0.2], [0.3, 0.2]], vec![p, 10, q], 3);
    let second = run_arc(
        vec![[0.1, 0.2], [0.2, 0.2], [0.27, 0.2], [0.3, 0.2], [0.4, 0.2]],
        vec![r, p, 20, q, s_],
        6,
    );
    let mut out = BTreeMap::new();
    out.insert((0usize, 8u32), vec![first, second]);
    drop_coincident_runs(&mut out);
    let kept = out
        .get(&(0, 8))
        .and_then(|arcs| arcs.first())
        .ok_or_else(|| String::from("out[&(0, 8)][0]"))?;
    assert!(kept.also.contains(&((1, 10), 6)));
    assert!(kept.also.contains(&((2, 10), 6)));
    Ok(())
}

#[test]
fn a_dropped_duplicate_arc_against_another_leaf_is_a_partner_too() -> Result<(), String> {
    let first = run_arc(vec![[0.2, 0.2], [0.3, 0.2]], vec![1, 2], 3);
    let second = run_arc(vec![[0.3, 0.2], [0.2, 0.2]], vec![2, 1], 6);
    let mut out = BTreeMap::new();
    out.insert((0usize, 8u32), vec![first, second]);
    drop_duplicate_arcs(&mut out);
    let arcs = out
        .get(&(0, 8))
        .ok_or_else(|| String::from("out[&(0, 8)]"))?;
    assert_eq!(arcs.len(), 1);
    assert_eq!(arcs.first().map(|a| &a.also), Some(&vec![((1, 2), 6)]));
    Ok(())
}

#[test]
fn a_dropped_duplicate_arc_keeps_the_leaves_it_also_crosses() -> Result<(), String> {
    // The dropped copy crosses leaf 6 (its partner) and, on its first 1-cell,
    // leaf 9 (merged into it earlier). The kept copy must cross both there.
    let first = run_arc(vec![[0.2, 0.2], [0.25, 0.2], [0.3, 0.2]], vec![1, 5, 2], 3);
    let mut second = run_arc(vec![[0.3, 0.2], [0.25, 0.2], [0.2, 0.2]], vec![2, 5, 1], 6);
    second.also.push(((1, 5), 9));
    let mut out = BTreeMap::new();
    out.insert((0usize, 8u32), vec![first, second]);
    drop_duplicate_arcs(&mut out);
    let arcs = out
        .get(&(0, 8))
        .ok_or_else(|| String::from("out[&(0, 8)]"))?;
    assert_eq!(arcs.len(), 1);
    let kept = arcs.first().ok_or_else(|| String::from("arcs[0]"))?;
    assert!(kept.also.contains(&((1, 5), 6)));
    assert!(kept.also.contains(&((2, 5), 6)));
    assert!(kept.also.contains(&((1, 5), 9)), "{:?}", kept.also);
    assert!(!kept
        .also
        .iter()
        .any(|&(pair, leaf)| leaf == 9 && pair == (2, 5)));
    Ok(())
}

#[test]
fn a_thin_lens_between_two_points_is_two_cuts() {
    // corner_rl m011: two curves between the same seeds, 0.015 over 1.4
    // (ratio 5e-3), bound a sliver; both stay.
    let first = run_arc(vec![[0.2, 0.2], [0.5, 0.2], [0.8, 0.2]], vec![1, 10, 2], 0);
    let second = run_arc(
        vec![[0.2, 0.2], [0.5, 0.203], [0.8, 0.2]],
        vec![1, 20, 2],
        1,
    );
    let mut out = BTreeMap::new();
    out.insert((1usize, 56u32), vec![first, second]);
    drop_coincident_runs(&mut out);
    assert_eq!(out.get(&(1, 56)).map(Vec::len), Some(2));
}

fn u1_duplicate_identities(
    certificate: &crate::face_arrangement::FaceArrangementCertificate,
) -> usize {
    let mut by_id: BTreeMap<u64, BTreeSet<usize>> = BTreeMap::new();
    for arc in &certificate.arcs {
        if arc.ids.len() != arc.vertices.len() {
            continue;
        }
        for (&identity, &uv) in arc.ids.iter().zip(arc.vertices.iter()) {
            let mut nearest: Option<(usize, f64)> = None;
            for (index, vertex) in certificate.dcel.vertices.iter().enumerate() {
                let dx = vertex[0] - uv[0];
                let dy = vertex[1] - uv[1];
                let distance = dx * dx + dy * dy;
                if distance <= POINT_TOL * POINT_TOL
                    && nearest.is_none_or(|(_, best)| distance < best)
                {
                    nearest = Some((index, distance));
                }
            }
            if let Some((index, _)) = nearest {
                by_id.entry(identity).or_default().insert(index);
            }
        }
    }
    by_id.values().filter(|vertices| vertices.len() > 1).count()
}

#[test]
fn u1_the_trace_owns_a_partner_seed_across_two_arcs() -> Result<(), String> {
    // 2026-11-24: seeds a and b are placed consistently: face 0 is the
    // quad [0, 3, 2, 1] (uv (0,0), (1,0), (1,1), (0,1)), so uv (0.5, 0)
    // is the model point (0, 0.5, 0) on edge 0-3 and uv (0.5, 1) is
    // (1, 0.5, 0) on edge 1-2. They named edges 2-3 / 4-5 and model points
    // on the y = 0 / y = 1 lines, three different places each; the edge
    // table now places a seed by its model point and exposed it. The
    // assertion (one vertex for s across its two copies) is unchanged.
    use crate::boolean::float_trace::{TraceArc, TraceOutcome};
    let leaves = vec![
        LeafSolid::from_boundary(0, cube_boundary()?),
        LeafSolid::from_boundary(1, cube_boundary()?),
    ];
    let a = EdgeFaceSeed {
        id: SeedId {
            edge_leaf: 0,
            edge_lo: 0,
            edge_hi: 3,
            other_leaf: 1,
            other_face: 0,
            root: 0,
        },
        tau: 0.0,                                // H-3: fixture edge parameter
        model: [0.0, 0.5, 0.0],                  // H-3: fixture model point
        uv_incident: vec![((0, 0), [0.5, 0.0])], // H-3: fixture incident uv
        uv_other: [0.5, 0.0],                    // H-3: fixture partner uv
        edge_side_gap: 0.0,                      // H-3: fixture gap
        broadphase_miss: false,
        other_crossed: true,
    };
    let b = EdgeFaceSeed {
        id: SeedId {
            edge_leaf: 0,
            edge_lo: 1,
            edge_hi: 2,
            other_leaf: 1,
            other_face: 0,
            root: 0,
        },
        tau: 1.0,                                // H-3: fixture edge parameter
        model: [1.0, 0.5, 0.0],                  // H-3: fixture model point
        uv_incident: vec![((0, 0), [0.5, 1.0])], // H-3: fixture incident uv
        uv_other: [0.5, 1.0],                    // H-3: fixture partner uv
        edge_side_gap: 0.0,                      // H-3: fixture gap
        broadphase_miss: false,
        other_crossed: true,
    };
    let s = EdgeFaceSeed {
        id: SeedId {
            edge_leaf: 1,
            edge_lo: 0,
            edge_hi: 1,
            other_leaf: 0,
            other_face: 0,
            root: 0,
        },
        tau: 0.5,                                // H-3: fixture edge parameter
        model: [0.5, 0.5, 0.0],                  // H-3: fixture model point
        uv_incident: vec![((1, 0), [0.5, 0.5])], // H-3: fixture incident uv
        uv_other: [0.5, 0.5],                    // H-3: the stored partner-face image
        edge_side_gap: 0.0,                      // H-3: fixture gap
        broadphase_miss: false,
        other_crossed: true,
    };
    let base_left = [0.5 + 1.1e-12, 0.5]; // H-3: marcher-corrected start
    let stored = [0.5, 0.5]; // H-3: stored partner-face image
    let trace = TraceOutcome {
        seeds: vec![a.clone(), b.clone(), s.clone()],
        arcs: vec![
            TraceArc {
                pair: ((0, 0), (1, 0)),
                left_points: vec![[0.5, 0.0], stored], // H-3: fixture boundary and seed
                right_points: vec![[0.5, 0.0], stored], // H-3: fixture boundary and seed
                start: Some(a.id),
                end: Some(s.id),
                closed: false,
                unmatched: false,
                stop: "seed",
                eta: 0.0, // H-3: fixture residual
            },
            TraceArc {
                pair: ((0, 0), (1, 0)),
                left_points: vec![base_left, [0.5, 1.0]], // H-3: corrected start and boundary
                right_points: vec![base_left, [0.5, 1.0]], // H-3: corrected start and boundary
                start: Some(s.id),
                end: Some(b.id),
                closed: false,
                unmatched: false,
                stop: "seed",
                eta: 0.0, // H-3: fixture residual
            },
        ],
        ..Default::default()
    };
    let mut surfaces = BTreeMap::new();
    let mut stats = SeedConformity::default();
    let mut identity_table =
        super::super::identity_table::IdentityTable::build(&trace, &leaves, 1.0e-6, &mut stats);
    let mut face_arcs = trace_face_arcs(
        &leaves,
        &mut surfaces,
        &trace,
        1.0e-6,
        &mut stats,
        &mut EdgeTraceCells::new(),
        &mut identity_table,
    ); // H-3: no corner union
    let arcs = face_arcs
        .remove(&(0, 0))
        .ok_or_else(|| String::from("the face carries both arcs"))?;
    let drafts: Vec<ArcDraft> = arcs
        .iter()
        .enumerate()
        .map(|(run, arc)| ArcDraft {
            run,
            preimages: Vec::new(),
            vertices: arc.points.clone(),
            tube_radius: POINT_TOL,
        })
        .collect();
    let ids: Vec<Vec<u64>> = arcs.iter().map(|arc| arc.ids.clone()).collect();
    let fixed = assemble_float_owned([[0.0, 0.0], [1.0, 1.0]], drafts, ids) // H-3: unit-square domain
        .map_err(|err| format!("the fixed DCEL assembles: {err:?}"))?;
    assert_eq!(
        u1_duplicate_identities(&fixed),
        0,
        "one vertex per identity"
    );
    assert_eq!(
        fixed.dcel.faces.iter().filter(|face| face.bounded).count(),
        2,
        "the owned value joins the chain and splits the face"
    );

    let base = assemble_float_owned(
        [[0.0, 0.0], [1.0, 1.0]], // H-3: unit-square domain
        vec![
            ArcDraft {
                run: 0,
                preimages: Vec::new(),
                vertices: vec![[0.5, 0.0], stored], // H-3: base stored end
                tube_radius: POINT_TOL,
            },
            ArcDraft {
                run: 1,
                preimages: Vec::new(),
                vertices: vec![base_left, [0.5, 1.0]], // H-3: base corrected start
                tube_radius: POINT_TOL,
            },
        ],
        vec![vec![0xaaa, 0xfeed], vec![0xfeed, 0xbbb]],
    )
    .map_err(|err| format!("the base DCEL assembles: {err:?}"))?;
    assert_eq!(
        u1_duplicate_identities(&base),
        1,
        "base splits the identity"
    );
    assert_eq!(
        base.dcel.faces.iter().filter(|face| face.bounded).count(),
        1,
        "base leaves the slit unsplit"
    );
    Ok(())
}

#[test]
fn groups_sharing_a_face_merge_only_within_the_realization_bound() {
    // Proposition Â§9 R1: a snapped class must be realizable at one place
    // on every face it appears on. Seed a (leaf 0 edge) crosses face 1:7,
    // and seed b lies on an edge of face 1:7: both groups touch 1:7, so
    // their model points there must be within PARTNER_REALIZATION_BOUND
    // (corner_fl m009's wrong merges were 15-94 um apart; drivetrain
    // m001's required one 1.3 um).
    let seed = |edge_leaf: usize, other: (usize, u32), incident: (usize, u32), model: [f64; 3]| {
        EdgeFaceSeed {
            id: SeedId {
                edge_leaf,
                edge_lo: 1,
                edge_hi: 2,
                other_leaf: other.0,
                other_face: other.1,
                root: 0,
            },
            tau: 0.5,
            model,
            uv_incident: vec![(incident, [0.5, 0.0])],
            uv_other: [0.25, 0.25],
            edge_side_gap: 0.0,
            broadphase_miss: false,
            other_crossed: true,
        }
    };
    let a = seed(0, (1, 7), (0, 3), [0.0, 0.0, 0.0]);
    let near = seed(1, (0, 3), (1, 7), [1.0e-3, 0.0, 0.0]);
    let far = seed(1, (0, 3), (1, 7), [1.5e-2, 0.0, 0.0]);
    let mut parent = vec![0usize, 1];
    assert!(
        seed_groups_agree(&mut parent, &[a.clone(), near], 0, 1),
        "1 um: one place"
    );
    let mut parent = vec![0usize, 1];
    assert!(
        !seed_groups_agree(&mut parent, &[a, far], 0, 1),
        "15 um: two places"
    );
}

#[test]
fn a_planar_corner_merges_only_to_rounding() -> Result<(), String> {
    // Two seeds of straight edges against exactly planar facets are
    // line-plane intersections: one point only if equal. Box faces are
    // exactly planar, so the corner merges at rounding (1e-12) and not
    // at 5e-7 (within the band, not exact) or 1e-3.
    let leaves = [
        test_box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])?,
        test_box_leaf(1, [1.0, 0.0, 0.0], [2.0, 1.0, 1.0])?,
    ];
    let seed =
        |edge_leaf: usize, lo: usize, hi: usize, other_leaf: usize, model: [f64; 3]| EdgeFaceSeed {
            id: SeedId {
                edge_leaf,
                edge_lo: lo,
                edge_hi: hi,
                other_leaf,
                other_face: 2,
                root: 0,
            },
            tau: 0.5,
            model,
            uv_incident: vec![((edge_leaf, 2), [1.0, 0.5]), ((edge_leaf, 3), [0.0, 0.5])],
            uv_other: [0.5, 0.5],
            edge_side_gap: 0.0,
            broadphase_miss: false,
            other_crossed: true,
        };
    let tau_in = Policy::default_construction().tau_in;
    let a = seed(0, 1, 5, 1, [1.0, 0.0, 0.5]);
    let merged = |other: &EdgeFaceSeed| {
        let (ids, ..) = seed_identities_with(
            &[a.clone(), other.clone()],
            tau_in,
            &mut SeedConformity::default(),
            Some(&leaves),
            &[],
        );
        ids.get(&a.id) == ids.get(&other.id)
    };
    let rounding = seed(1, 0, 4, 0, [1.0, 0.0, 0.5 + 1.0e-12]);
    assert!(merged(&rounding), "coincident to rounding: one point");
    let near = seed(1, 0, 4, 0, [1.0, 0.0, 0.5 + 5.0e-7]);
    assert!(!merged(&near), "within the band but not exact: two points");
    let far = seed(1, 0, 4, 0, [1.0, 0.0, 0.5 + 1.0e-3]);
    let (ids, ..) = seed_identities_with(
        &[a.clone(), far.clone()],
        tau_in,
        &mut SeedConformity::default(),
        Some(&leaves),
        &[],
    );
    assert_ne!(
        ids.get(&a.id),
        ids.get(&far.id),
        "1e-3 mm apart on planar facets: two points"
    );
    let (ids, ..) = seed_identities(
        &[a.clone(), far.clone()],
        tau_in,
        &mut SeedConformity::default(),
    );
    // The union diameter rule (an identity is one point: a class wider
    // than the band is refused) keeps these apart: 1e-3 is 500x the band
    // at |x| ~ 1.
    assert_ne!(
        ids.get(&a.id),
        ids.get(&far.id),
        "beyond the band: two points on every path"
    );
    Ok(())
}

#[test]
fn corner_rule_rejects_seeds_whose_faces_are_not_incident() {
    // S9a as amended 2026-11-15: the corner rule (an incidence reason)
    // does not fire for faces that are not incident, so no corner is
    // recorded; seeds 1e-12 apart are still one point to rounding.
    let a = corner_seed(0, 1, 5, (0, 7), [0.0, 0.0, 0.0]); // H-3: corner model
    let b = corner_seed(1, 0, 7, (1, 6), [1.0e-12, 0.0, 0.0]); // H-3: face 6 is not incident
    let mut stats = SeedConformity::default();
    let (ids, _models, _rep_of, _members) = seed_identities(
        &[a.clone(), b.clone()],
        Policy::default_construction().tau_in,
        &mut stats,
    );
    assert_eq!(ids.get(&a.id), ids.get(&b.id));
    assert_eq!(stats.corners, 0);
    assert_eq!(stats.corner_eta_max, 0.0); // H-3: no corner was recorded
}

#[test]
fn seeds_without_incidence_beyond_rounding_stay_apart() {
    // S9a: no identity by proximity beyond rounding. 1e-3 apart, faces
    // not incident: two points, though within tau_in.
    let a = corner_seed(0, 1, 5, (0, 7), [0.0, 0.0, 0.0]);
    let b = corner_seed(1, 0, 7, (1, 6), [1.0e-3, 0.0, 0.0]);
    let (ids, ..) = seed_identities(
        &[a.clone(), b.clone()],
        Policy::default_construction().tau_in,
        &mut SeedConformity::default(),
    );
    assert_ne!(ids.get(&a.id), ids.get(&b.id));
}

fn witness_count(
    snapshot: &crate::boolean::witness::WitnessSnapshot,
    site: &'static str,
    what: &'static str,
) -> u64 {
    snapshot.events.get(&(site, what)).copied().unwrap_or(0)
}

fn triangle_chart() -> Result<RegularChart, String> {
    let witness = UniquenessWitness::certified(
        [0.5, 0.5, 0.5], // H-3: fixture centre
        [0.1, 0.1, 0.1], // H-3: fixture radius
        0.5,             // H-3: fixture contraction
    )
    .ok_or_else(|| String::from("the fixture witness is well formed"))?;
    RegularChart::from_parts(
        0,
        (1.0, 2.0), // H-3: non-singular Jacobian interval
        witness,
        Vec::new(),
    )
    .ok_or_else(|| String::from("the fixture chart is well formed"))
}

fn graph_witness(
    axis: u8,
    interval: [f64; 2],
    variables: [[f64; 2]; 3],
) -> Result<ParameterizedRootWitness, String> {
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let jacobian = [
        [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]],
        [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]],
        [[0.0, 0.0], [0.0, 0.0], [1.0, 1.0]],
    ];
    let center = [
        0.5 * (variables[0][0] + variables[0][1]),
        0.5 * (variables[1][0] + variables[1][1]),
        0.5 * (variables[2][0] + variables[2][1]),
    ];
    ParameterizedRootWitness::certified(UniformKrawczykData {
        axis,
        interval,
        variables,
        center,
        inverse: identity,
        jacobian,
        residual: [[0.0, 0.0]; 3],
        defect: [[[0.0, 0.0]; 3]; 3],
        image: [
            [center[0], center[0]],
            [center[1], center[1]],
            [center[2], center[2]],
        ],
        contraction: 0.0,
        determinant: (1.0, 1.0),
    })
    .ok_or_else(|| String::from("the fixture uniform witness is well formed"))
}

fn graph_cell(
    index: usize,
    axis: u8,
    interval: [f64; 2],
    variables: [[f64; 2]; 3],
) -> Result<GraphCell, String> {
    Ok(GraphCell::from_parts(
        index,
        graph_witness(axis, interval, variables)?,
    ))
}

fn certified_chain(cells: Vec<GraphCell>) -> Result<CertifiedTraceChain, String> {
    let count = cells
        .iter()
        .map(|cell| cell.chart_index() + 1)
        .max()
        .unwrap_or(0);
    let mut charts = Vec::with_capacity(count);
    for _index in 0..count {
        let existence = UniquenessWitness::certified([0.5; 3], [0.5; 3], 0.0)
            .ok_or_else(|| String::from("the uniqueness witness admits"))?;
        charts.push(
            RegularChart::from_parts(0, (1.0, 2.0), existence, Vec::new())
                .ok_or_else(|| String::from("the chart admits"))?,
        );
    }
    let enclosures = vec![[[0.0, 1.0]; 4]; count];
    Ok(CertifiedTraceChain::from_accepted_upgraded(
        charts, enclosures, cells,
    ))
}

fn triangle_cell(ids: [u64; 3], grade: P2Grade) -> Result<RegularLeaf, String> {
    let vertices = vec![
        [0.0, 0.0, 0.0], // H-3: triangle fixture
        [1.0, 0.0, 0.0], // H-3: triangle fixture
        [0.0, 1.0, 0.0], // H-3: triangle fixture
    ];
    let loops = vec![vec![0, 1, 2]];
    let [id0, id1, id2] = ids;
    let ids = ids.to_vec();
    let segments = vec![
        CellSegment::new(id0, id1, CellSegmentSource::FaceBoundary),
        CellSegment::new(id1, id2, CellSegmentSource::FaceBoundary),
        CellSegment::new(id2, id0, CellSegmentSource::FaceBoundary),
    ];
    let chart = triangle_chart()?;
    if matches!(&grade, P2Grade::Certified) {
        RegularLeaf::certified_with_cell(
            (0, 0, 0),
            (vertices, loops, ids),
            (chart, CellSide::Minus, segments),
        )
        .ok_or_else(|| String::from("the synthetic triangle is well formed"))
    } else {
        RegularLeaf::graded_with_cell(
            (0, 0, 0),
            (vertices, loops, ids),
            (chart, CellSide::Minus, segments),
            grade,
            1.0,
        )
        .ok_or_else(|| String::from("the synthetic triangle is well formed"))
    }
}

#[test]
fn wit1_cover_witnesses_fire_and_stay_controlled() -> Result<(), String> {
    let _guard = crate::boolean::witness::test_lock();
    let before = crate::boolean::witness::snapshot();

    // canonical_vertices: two arcs give one DCEL vertex two identities.
    let leaf = LeafSolid::from_boundary(0, cube_boundary()?);
    let certificate = assemble_float(
        [[0.0, 0.0], [1.0, 1.0]], // H-3: unit-square domain
        vec![
            ArcDraft {
                run: 0,
                preimages: Vec::new(),
                vertices: vec![[0.5, 0.0], [0.5, 0.5]], // H-3: shared start
                tube_radius: POINT_TOL,
            },
            ArcDraft {
                run: 1,
                preimages: Vec::new(),
                vertices: vec![[0.5, 0.0], [0.5, 0.7]], // H-3: shared start
                tube_radius: POINT_TOL,
            },
        ],
    )
    .map_err(|err| format!("the two arcs assemble: {err:?}"))?;
    let arc_records = vec![
        Some((
            vec![10, 20],
            vec![[0.5, 0.0, 0.0], [0.5, 0.5, 0.0]], // H-3: arc image
        )),
        Some((
            vec![11, 21],
            vec![[0.5, 0.0, 0.0], [0.5, 0.7, 0.0]], // H-3: arc image
        )),
    ];
    let _ = canonical_vertices(
        &leaf,
        FaceRef::new(0, 0),
        &certificate,
        &arc_records,
        &BTreeMap::new(),
    );

    // cell_vertex_key: an empty coordinate map loses every seed vertex.
    let cell = triangle_cell([10, 20, 30], P2Grade::FloatDecided)?;
    assert!(cell_vertex_key(&cell, &BTreeMap::new()).is_none());

    // remap_float_cell: a certified cell fires the certified arm.
    let certified = triangle_cell([10, 20, 30], P2Grade::Certified)?;
    let _ = remap_float_cell(
        &certified,
        (
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
        ),
        (None, &[], false),
        (0, 0),
        &mut SeedConformity::default(),
        (None, &BTreeMap::new()),
        None,
    );

    // remap_float_cell: collapsing two loop vertices fires the slit drop
    // and the raw-cell fallback.
    let slit = triangle_cell([10, 20, 30], P2Grade::FloatDecided)?;
    let mut authored: BTreeMap<[u64; 3], (u64, [f64; 3])> = BTreeMap::new();
    authored.insert(bits3([0.0, 0.0, 0.0]), (1, [0.0, 0.0, 0.0])); // H-3: collapse head
    authored.insert(bits3([1.0, 0.0, 0.0]), (2, [1.0, 0.0, 0.0])); // H-3: middle identity
    authored.insert(bits3([0.0, 1.0, 0.0]), (1, [0.0, 0.0, 0.0])); // H-3: collapse tail onto head
    let _ = remap_float_cell(
        &slit,
        (
            &authored,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
        ),
        (None, &[], false),
        (0, 0),
        &mut SeedConformity::default(),
        (None, &BTreeMap::new()),
        None,
    );

    // certified_fallback: an empty chain still records the fallback call.
    let chain = CertifiedTraceChain::from_accepted(Vec::new(), Vec::new());
    let mut next_run = 0usize;
    let mut raw_arcs = BTreeMap::new();
    let mut record = FloatPairRecord {
        pair: (FaceRef::new(0, 0), FaceRef::new(0, 1)),
        certified: true,
        certified_override: false,
        curves: 0,
        arcs_kept: 0,
        ends_joined: 0,
        max_joined_distance: 0.0, // H-3: no joins in the fixture
        residual_ends: 0,
        failure: None,
    };
    let mut report = FloatCoverReport::default();
    let mut cover_residuals: BTreeMap<(usize, u32), Vec<FloatResidual>> = BTreeMap::new();
    append_certified_fallback(
        &chain,
        ([(0, 0), (0, 1)], [false, false], &BTreeSet::new()),
        (&mut next_run, &mut raw_arcs, &mut cover_residuals),
        (
            &[],
            &BTreeMap::new(),
            &[],
            Policy::default_construction().tau_in,
        ),
        (
            FaceRef::new(0, 0),
            FaceRef::new(0, 1),
            &mut record,
            &mut report,
            &mut FallbackIds::default(),
        ),
    );

    let after = crate::boolean::witness::snapshot();
    for what in [
        "vertex_second_identity",
        "cell_key_miss",
        "rebuild_certified",
        "slit_dropped",
        "rebuild_fallback",
        "certified_fallback",
    ] {
        assert!(
            witness_count(&after, "cover", what) > witness_count(&before, "cover", what),
            "the planted input fires cover.{what}: {after:?}"
        );
    }

    // Control: a clean cell with a complete coordinate map loses no seed and
    // does not fire the miss witness.
    let misses = witness_count(&after, "cover", "cell_key_miss");
    let clean = triangle_cell([10, 20, 30], P2Grade::FloatDecided)?;
    let mut complete = BTreeMap::new();
    for (index, coordinate) in clean.vertices().iter().enumerate() {
        complete.insert(bits3(*coordinate), index);
    }
    assert!(cell_vertex_key(&clean, &complete).is_some());
    let control = crate::boolean::witness::snapshot();
    assert_eq!(
        witness_count(&control, "cover", "cell_key_miss"),
        misses,
        "the control fires no cell key miss"
    );
    Ok(())
}

/// A DCEL vertex with no canonical record fires the no-record witness and,
/// when it lies on the authored boundary, the separate on-edge count. The
/// chosen identity and coordinate are unchanged by the witness.
#[test]
fn a_canonical_fallback_on_the_boundary_is_named_not_silent() {
    let _guard = crate::boolean::witness::test_lock();
    crate::boolean::witness::reset();
    let coordinate = [0.25, 0.5, 0.75]; // H-3: unit-square fixture coordinate
    let mut bits_to_vertex = BTreeMap::new();
    bits_to_vertex.insert(bits3(coordinate), 3usize);
    let authored = BTreeMap::new();
    let canonical = BTreeMap::new();
    let (identity, point) = canonical_cell_identity(
        coordinate,
        0,
        &authored,
        &bits_to_vertex,
        &canonical,
        1,
        2,
        true,
    );
    assert_eq!(point, coordinate, "the witness changes no coordinate");
    assert_eq!(
        identity,
        local_vertex_identity(1, 2, 3),
        "the witness changes no id"
    );
    let snapshot = crate::boolean::witness::snapshot();
    assert_eq!(
        witness_count(&snapshot, "cover", "identity_fallback_no_record"),
        1
    );
    assert_eq!(
        witness_count(&snapshot, "cover", "local_on_authored_edge"),
        1
    );
    crate::boolean::witness::reset();
}

/// A coordinate with no DCEL vertex at all is the second fallback arm; it
/// is named, but is not counted as a LOCAL id on an authored edge unless it
/// really lies there.
#[test]
fn a_canonical_fallback_with_no_dcel_vertex_is_named() {
    let _guard = crate::boolean::witness::test_lock();
    crate::boolean::witness::reset();
    let coordinate = [0.25, 0.5, 0.75]; // H-3: unit-square fixture coordinate
    let bits_to_vertex = BTreeMap::new();
    let authored = BTreeMap::new();
    let canonical = BTreeMap::new();
    let (identity, _) = canonical_cell_identity(
        coordinate,
        0,
        &authored,
        &bits_to_vertex,
        &canonical,
        1,
        2,
        false,
    );
    assert!(identity >= LOCAL_ID_BASE && identity < SHARED_ID_BASE);
    let snapshot = crate::boolean::witness::snapshot();
    assert_eq!(
        witness_count(&snapshot, "cover", "identity_fallback_no_vertex"),
        1
    );
    assert_eq!(
        witness_count(&snapshot, "cover", "local_on_authored_edge"),
        0
    );
    crate::boolean::witness::reset();
}

/// A `find_dcel_vertex` miss returns `None` and records its margin instead
/// of dropping the arc vertex silently.
#[test]
fn a_find_dcel_vertex_miss_records_a_margin() -> Result<(), String> {
    let _guard = crate::boolean::witness::test_lock();
    crate::boolean::witness::reset();
    let vertices = vec![[0.0, 0.0], [1.0, 1.0]]; // H-3: unit-square fixture
    let miss = find_dcel_vertex(&vertices, [0.5, 0.5]); // H-3: midpoint
    assert!(miss.is_none(), "the midpoint is farther than POINT_TOL");
    let snapshot = crate::boolean::witness::snapshot();
    let record = snapshot
        .margins
        .get("cover.find_dcel_vertex")
        .ok_or_else(|| String::from("the miss records its tolerance margin"))?;
    assert_eq!(record.decisions, 2, "both candidates are measured");
    crate::boolean::witness::reset();
    Ok(())
}

/// Arc 143 and arc 144 of ladder/02 (leaf 3 face 314 against leaf 0 face
/// 1526), face-314 polylines as traced. The partner-face polylines are not
/// recorded, so the face-314 points stand in for both sides.
fn ladder02_face314_arcs() -> Vec<super::super::float_trace::TraceArc> {
    let seed = |root| SeedId {
        edge_leaf: 3,
        edge_lo: 314,
        edge_hi: 315,
        other_leaf: 0,
        other_face: 1526,
        root,
    };
    let anchored: Vec<[f64; 2]> = vec![
        [9.823151165e-2, 0.0],
        [1.033315435e-1, 4.068768748e-4],
        [1.112838450e-1, 9.611148286e-4],
        [1.239061490e-1, 1.641929302e-3],
        [1.442898182e-1, 2.232919165e-3],
        [1.765164879e-1, 1.911213601e-3],
        [2.098248581e-1, 0.0],
    ];
    let retrace: Vec<[f64; 2]> = vec![
        [1.788148702e-1, 1.830406280e-3],
        [1.727000861e-1, 2.028507987e-3],
        [1.633808476e-1, 2.225990216e-3],
        [1.492705207e-1, 2.282980366e-3],
        [1.285624606e-1, 1.831970865e-3],
        [1.003664632e-1, 1.752340680e-4],
        [9.823151165e-2, 0.0],
    ];
    let arc = |points: Vec<[f64; 2]>, start, end| super::super::float_trace::TraceArc {
        pair: ((0, 1526), (3, 314)),
        left_points: points.clone(),
        right_points: points,
        start,
        end,
        closed: false,
        unmatched: false,
        stop: "partner_domain",
        eta: 0.0,
    };
    vec![
        arc(anchored, Some(seed(0)), Some(seed(1))),
        arc(retrace, None, Some(seed(0))),
    ]
}

#[test]
fn an_interior_march_of_a_traced_open_curve_is_dropped() -> Result<(), String> {
    let arcs = ladder02_face314_arcs();
    let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
    let arc0 = arcs.first().ok_or_else(|| String::from("arcs[0]"))?;
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    let ratio = interior_retrace(1, arc1, &arcs, &anchors)
        .ok_or_else(|| String::from("the interior re-trace of arc 143 is dropped"))?;
    assert!(
        ratio < 1.0e-2,
        "chord sag ratio {ratio} is the measured ~9e-3"
    );
    assert!(
        interior_retrace(0, arc0, &arcs, &anchors).is_none(),
        "the boundary-seeded arc is never dropped"
    );
    Ok(())
}

#[test]
fn an_interior_curve_off_the_anchored_arc_is_kept() -> Result<(), String> {
    let mut arcs = ladder02_face314_arcs();
    // Same seeds, but the curve bulges 0.02 into the face: a distinct
    // branch through the shared seed, not a re-trace.
    let interior = arcs
        .get_mut(1)
        .ok_or_else(|| String::from("arcs.get_mut(1)"))?;
    for point in interior
        .left_points
        .iter_mut()
        .chain(interior.right_points.iter_mut())
    {
        if point[1] > 0.0 {
            point[1] += 2.0e-2;
        }
    }
    let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    assert!(interior_retrace(1, arc1, &arcs, &anchors).is_none());
    Ok(())
}

#[test]
fn an_interior_curve_ending_at_an_unused_seed_is_kept() -> Result<(), String> {
    let mut arcs = ladder02_face314_arcs();
    let arc1_mut = arcs
        .get_mut(1)
        .ok_or_else(|| String::from("arcs.get_mut(1)"))?;
    arc1_mut.end = Some(SeedId {
        edge_leaf: 3,
        edge_lo: 314,
        edge_hi: 315,
        other_leaf: 0,
        other_face: 1526,
        root: 7,
    });
    let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    assert!(interior_retrace(1, arc1, &arcs, &anchors).is_none());
    Ok(())
}

/// Three faces A, B, C of three operands meeting at one point. Each pair
/// meets along one trace arc; each face sees the point as the crossing of
/// its two arcs, offset per face as chord sag would offset it.
fn three_face_arcs() -> BTreeMap<(usize, u32), Vec<FaceArc>> {
    let (a, b, c) = ((0usize, 0u32), (1usize, 0u32), (2usize, 0u32));
    let arc = |ordinal: usize, other: (usize, u32), points: Vec<[f64; 2]>| {
        let ids = (0..points.len())
            .map(|index| shared_arc_identity(ordinal as u64, index as u64))
            .collect();
        let canonical = points
            .iter()
            .map(|p| [p[0], p[1], ordinal as f64])
            .collect();
        FaceArc {
            points,
            ids,
            canonical,
            partner: Some(other.0),
            origin: Some((ordinal, other)),
            also: Vec::new(),
        }
    };
    let horizontal = |y: f64| vec![[0.0, y], [0.3, y], [0.6, y], [1.0, y]];
    let vertical = |x: f64| vec![[x, 0.0], [x, 0.3], [x, 0.7], [x, 1.0]];
    let mut out = BTreeMap::new();
    // k1 = Aâˆ©B (ordinal 1), k2 = Aâˆ©C (2), k3 = Bâˆ©C (3).
    out.insert(
        a,
        vec![arc(1, b, horizontal(0.5)), arc(2, c, vertical(0.45))],
    );
    out.insert(
        b,
        vec![arc(1, a, horizontal(0.5)), arc(3, c, vertical(0.47))],
    );
    out.insert(
        c,
        vec![arc(2, a, horizontal(0.5)), arc(3, b, vertical(0.55))],
    );
    out
}

#[test]
fn a_triple_point_gets_one_shared_id_on_all_six_arc_copies() -> Result<(), String> {
    let mut out = three_face_arcs();
    weld_triple_points(&mut out);
    let mut triple_ids = BTreeSet::new();
    let mut sequences: BTreeMap<usize, Vec<Vec<u64>>> = BTreeMap::new();
    for arcs in out.values() {
        for arc in arcs {
            let inserted: Vec<u64> = arc
                .ids
                .iter()
                .copied()
                .filter(|id| *id >= TRIPLE_POINT_BASE && *id < 0x7000_0000_0000_0000)
                .collect();
            assert_eq!(inserted.len(), 1, "each arc copy carries the point once");
            triple_ids.extend(inserted);
            assert_eq!(arc.ids.len(), arc.points.len());
            assert_eq!(arc.canonical.len(), arc.points.len());
            let ordinal = arc.origin.ok_or_else(|| String::from("traced"))?.0;
            sequences.entry(ordinal).or_default().push(arc.ids.clone());
        }
    }
    assert_eq!(triple_ids.len(), 1, "one point, one identity");
    let first_triple_id = *triple_ids
        .iter()
        .next()
        .ok_or_else(|| String::from("one id"))?;
    assert!(crate::boolean::nassemble::is_shared_identity(
        first_triple_id
    ));
    for (ordinal, copies) in sequences {
        assert_eq!(copies.len(), 2);
        assert_eq!(
            copies.first(),
            copies.get(1),
            "both copies of arc {ordinal} agree"
        );
    }
    Ok(())
}

#[test]
fn a_two_point_chord_crossed_twice_gets_both_triple_points_in_order() -> Result<(), String> {
    // An exact planar chord has one segment. Two other arcs cross it there,
    // at two different triple points (faces A, B with C and with D). Both
    // must be inserted, in order along the chord, on both copies. Before,
    // the second edit in one segment was skipped as a conflict, leaving a
    // slit (suspension_rear m025: 22 conflicts).
    let (a, b, c, d) = (
        (0usize, 0u32),
        (1usize, 0u32),
        (2usize, 0u32),
        (3usize, 0u32),
    );
    let arc = |ordinal: usize, other: (usize, u32), points: Vec<[f64; 2]>| {
        let ids = (0..points.len())
            .map(|index| shared_arc_identity(ordinal as u64, index as u64))
            .collect();
        let canonical = points
            .iter()
            .map(|p| [p[0], p[1], ordinal as f64])
            .collect();
        FaceArc {
            points,
            ids,
            canonical,
            partner: Some(other.0),
            origin: Some((ordinal, other)),
            also: Vec::new(),
        }
    };
    let chord = || vec![[0.0, 0.5], [1.0, 0.5]];
    let horizontal = || vec![[0.0, 0.5], [0.3, 0.5], [0.6, 0.5], [1.0, 0.5]];
    let vertical = |x: f64| vec![[x, 0.0], [x, 0.3], [x, 0.7], [x, 1.0]];
    let mut out = BTreeMap::new();
    // 1 = Aâˆ©B (the chord), 2 = Aâˆ©C, 3 = Bâˆ©C, 4 = Aâˆ©D, 5 = Bâˆ©D.
    out.insert(
        a,
        vec![
            arc(1, b, chord()),
            arc(2, c, vertical(0.3)),
            arc(4, d, vertical(0.7)),
        ],
    );
    out.insert(
        b,
        vec![
            arc(1, a, chord()),
            arc(3, c, vertical(0.3)),
            arc(5, d, vertical(0.7)),
        ],
    );
    out.insert(c, vec![arc(2, a, horizontal()), arc(3, b, vertical(0.5))]);
    out.insert(d, vec![arc(4, a, horizontal()), arc(5, b, vertical(0.5))]);
    weld_triple_points(&mut out);
    let chord_copies: Vec<&FaceArc> = out
        .values()
        .flatten()
        .filter(|arc| arc.origin.is_some_and(|origin| origin.0 == 1))
        .collect();
    assert_eq!(chord_copies.len(), 2);
    for copy in &chord_copies {
        assert_eq!(
            copy.points.len(),
            4,
            "both crossings inserted: {:?}",
            copy.points
        );
        assert_eq!(copy.ids.len(), 4);
        assert_eq!(copy.canonical.len(), 4);
        let p1 = copy
            .points
            .get(1)
            .copied()
            .ok_or_else(|| String::from("copy.points[1]"))?;
        let p2 = copy
            .points
            .get(2)
            .copied()
            .ok_or_else(|| String::from("copy.points[2]"))?;
        assert!(p1[0] < p2[0], "in order along the chord");
        assert!(
            (p1[0] - 0.3).abs() < 1.0e-12 && (p2[0] - 0.7).abs() < 1.0e-12 // H-3: dimensionless UV check
        );
        let id1 = copy
            .ids
            .get(1)
            .copied()
            .ok_or_else(|| String::from("copy.ids[1]"))?;
        let id2 = copy
            .ids
            .get(2)
            .copied()
            .ok_or_else(|| String::from("copy.ids[2]"))?;
        assert!(id1 >= TRIPLE_POINT_BASE && id2 >= TRIPLE_POINT_BASE);
        assert_ne!(id1, id2);
    }
    assert_eq!(
        chord_copies.first().map(|c| &c.ids),
        chord_copies.get(1).map(|c| &c.ids),
        "both copies agree"
    );
    Ok(())
}

#[test]
fn two_faces_crossing_at_different_triples_are_not_welded() -> Result<(), String> {
    let mut out = three_face_arcs();
    // Face C's arcs now meet faces of a fourth operand: no shared triple.
    for arc in out.get_mut(&(2, 0)).ok_or_else(|| String::from("face C"))? {
        arc.origin = arc.origin.map(|(ordinal, _)| (ordinal + 10, (3, 0)));
    }
    weld_triple_points(&mut out);
    for arcs in out.values() {
        for arc in arcs {
            assert!(
                arc.ids.iter().all(|id| *id < TRIPLE_POINT_BASE),
                "no point is welded without a matching copy on another face"
            );
        }
    }
    Ok(())
}

/// ladder/07 arcs 213 and 214 on L0f1108 x L8f37, as traced. Arc 214 runs
/// seed (8, 38-87) -> seed (8, 37-86); arc 213 leaves seed (8, 37-86) back
/// along it, misses the far seed by chord sag and overshoots leaf 8 face 37
/// to u = 1.0096 unmatched.
fn ladder07_retrace_arcs() -> Vec<super::super::float_trace::TraceArc> {
    let seed = |edge_lo, edge_hi| SeedId {
        edge_leaf: 8,
        edge_lo,
        edge_hi,
        other_leaf: 0,
        other_face: 1108,
        root: 0,
    };
    let arc = |left: Vec<[f64; 2]>, right: Vec<[f64; 2]>, start, end, unmatched| {
        super::super::float_trace::TraceArc {
            pair: ((0, 1108), (8, 37)),
            left_points: left,
            right_points: right,
            start,
            end,
            closed: false,
            unmatched,
            stop: if unmatched {
                "left_domain"
            } else {
                "partner_domain"
            },
            eta: 0.0,
        }
    };
    vec![
        arc(
            vec![
                [0.8167911030567532, 0.0008238129579272151],
                [0.8169158356800581, 0.0015791866663640245],
                [0.8171043668488784, 0.0027121553909975477],
                [0.8173903766830154, 0.00441140128308208],
                [0.8178265889812745, 0.0069598020857480165],
                [0.8184969942396482, 0.010781344182445998],
                [0.8195384338080792, 0.016511255031366804],
                [0.8209745280219397, 0.024052366390447725],
                [0.8224828064947979, 0.03158834132048046],
                [0.8240618476895175, 0.03911911926524394],
                [0.8257102295822506, 0.04664464885877257],
                [0.8274265301983585, 0.054164887727552645],
                [0.8292093281095735, 0.06167980229026917],
                [0.8310572028927884, 0.06918936755569954],
                [0.8329687355512868, 0.07669356691933471],
                [0.8349425088987604, 0.08419239195928821],
                [0.8355207021621994, 0.08634513624474352],
            ],
            vec![
                [1.0, 0.9239076362841177],
                [0.9912120409613019, 0.9239291267493567],
                [0.9780296782077601, 0.9239612829499202],
                [0.9582551876917957, 0.9240093389057842],
                [0.9285913492017989, 0.9240810233288063],
                [0.8840909475474048, 0.9241876570428725],
                [0.8173301766113269, 0.9243456188090818],
                [0.729396892783768, 0.924550046156829],
                [0.6414443811901646, 0.924750467669673],
                [0.5534735251677518, 0.9249469638177193],
                [0.4654850840516067, 0.9251396156742471],
                [0.37747969495607886, 0.9253285048453779],
                [0.28945787461037337, 0.9255137134025977],
                [0.20142002124095662, 0.9256953238181727],
                [0.11336641649194762, 0.9258734189034495],
                [0.025297227376803646, 0.9260480817500831],
                [0.0, 0.9260976239640183],
            ],
            Some(seed(38, 87)),
            Some(seed(37, 86)),
            false,
        ),
        arc(
            vec![
                [0.8355207021615385, 0.08634513624471554],
                [0.8353188216835264, 0.08559565192745175],
                [0.8350171369123742, 0.08447132465671506],
                [0.834567175065755, 0.08278460689310782],
                [0.8338980360875025, 0.08025401961713688],
                [0.8329074936804042, 0.07645698926876397],
                [0.8314516668818813, 0.07075885661240389],
                [0.8295903647219323, 0.06325041242778942],
                [0.8277938426033922, 0.055736614792619044],
                [0.8260635206844142, 0.048217486927653805],
                [0.824400820219506, 0.04069306060130032],
                [0.8228071631086057, 0.0331633763320251],
                [0.8212839714079921, 0.02562848358904617],
                [0.8198326668025199, 0.018088440990705577],
                [0.8184546700387207, 0.010543316499831978],
                [0.8171514003183563, 0.002993187615435762],
                [0.8166559511060024, 2.8800718981334154e-16],
            ],
            vec![
                [-1.8922497113608257e-12, 0.9260976239649412],
                [0.008808041353712881, 0.926080405762062],
                [0.022019812568922874, 0.9260545159318185],
                [0.04183681560859113, 0.9260155399448656],
                [0.07156085057199328, 0.9259567562873993],
                [0.11614359883537559, 0.9258678551746828],
                [0.18301028287669857, 0.9257328494292024],
                [0.2710514464584537, 0.9255519808932742],
                [0.3590766454238999, 0.9253675315049414],
                [0.44708550608326425, 0.9251794187160519],
                [0.5350775366427996, 0.9249875603660855],
                [0.6230521253137508, 0.9247918747461507],
                [0.7110085384663486, 0.9245922806658502],
                [0.7989459188362855, 0.9243886975230191],
                [0.8868632837931165, 0.9241810453762646],
                [0.974759523678768, 0.9239692450202939],
                [1.0095832681938692, 0.9238841518647971],
            ],
            Some(seed(37, 86)),
            None,
            true,
        ),
    ]
}

#[test]
fn an_unmatched_march_back_along_a_traced_arc_is_dropped() -> Result<(), String> {
    let arcs = ladder07_retrace_arcs();
    let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
    let arc0 = arcs.first().ok_or_else(|| String::from("arcs[0]"))?;
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    let ratio = unmatched_retrace(1, arc1, &arcs, &anchors)
        .ok_or_else(|| String::from("arc 213 retraces arc 214"))?;
    assert!(ratio < 1.0e-2, "measured chord ratio {ratio} (~1e-3)");
    assert!(unmatched_retrace(0, arc0, &arcs, &anchors).is_none());
    // The existing absolute-bound rule misses it (the reason for this one).
    assert!(super::super::sliver_cell::retrace_drop(arc1, &arcs, &anchors).is_none());
    Ok(())
}

#[test]
fn an_unmatched_arc_off_the_traced_curve_is_kept() -> Result<(), String> {
    let mut arcs = ladder07_retrace_arcs();
    let shifted = arcs
        .get_mut(1)
        .ok_or_else(|| String::from("arcs.get_mut(1)"))?;
    for point in shifted.left_points.iter_mut().skip(1) {
        point[0] -= 2.0e-2;
    }
    let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    assert!(unmatched_retrace(1, arc1, &arcs, &anchors).is_none());
    Ok(())
}

/// The track_rod shape: one curve on face (0,5) x (1,18) between seed A
/// (leaf 1 edge 18-44) and seed B (leaf 1 edge 19-45), marched from each
/// end; each march passes the other seed and overshoots unmatched.
fn track_rod_like() -> (Vec<super::super::float_trace::TraceArc>, Vec<EdgeFaceSeed>) {
    let seed_id = |edge_lo, edge_hi| SeedId {
        edge_leaf: 1,
        edge_lo,
        edge_hi,
        other_leaf: 0,
        other_face: 5,
        root: 0,
    };
    let (a, b) = (seed_id(18, 44), seed_id(19, 45));
    let seed = |id: SeedId, left: [f64; 2], right: [f64; 2]| EdgeFaceSeed {
        id,
        tau: 0.0,
        model: [left[0], left[1], 0.0],
        uv_incident: vec![((1, 18), right)],
        uv_other: left,
        edge_side_gap: 0.0,
        broadphase_miss: false,
        other_crossed: true,
    };
    let line = |from: f64, to: f64, n: usize| -> Vec<[f64; 2]> {
        (0..n)
            .map(|i| {
                let x = from + (to - from) * i as f64 / (n - 1) as f64;
                [x, 0.44 - 0.14 * x]
            })
            .collect()
    };
    let arc = |left: Vec<[f64; 2]>, start| super::super::float_trace::TraceArc {
        pair: ((0, 5), (1, 18)),
        right_points: left.iter().map(|p| [p[0], 0.6 + 0.01 * p[0]]).collect(),
        left_points: left,
        start: Some(start),
        end: None,
        closed: false,
        unmatched: true,
        stop: "left_domain",
        eta: 0.0,
    };
    let on_line = |x: f64| [x, 0.44 - 0.14 * x];
    let right_of = |p: [f64; 2]| [p[0], 0.6 + 0.01 * p[0]];
    let seeds = vec![
        seed(a, on_line(0.035), right_of(on_line(0.035))),
        seed(b, on_line(0.9415), right_of(on_line(0.9415))),
    ];
    // Arc 4: A -> past B to u=1.0; arc 5: B -> past A to u=0.
    let arcs = vec![arc(line(0.035, 1.0, 9), a), arc(line(0.9415, 0.0, 9), b)];
    (arcs, seeds)
}

#[test]
fn a_one_step_march_is_truncated_by_identity_not_by_segment_position() -> Result<(), String> {
    // corner_fl m003 arc 369: a single march step from seed A overshoots a
    // triangle's diagonal and passes seed B at 64% of its only segment.
    // The old rule skipped the first segment (and arcs under 3 points) as
    // "the start or a coincident twin of it"; with the identity table that
    // is decided by identity, so B truncates the step, and a twin of A
    // (same class) does not.
    let (mut arcs, seeds) = track_rod_like();
    let a = seeds.first().ok_or_else(|| String::from("seeds[0]"))?.id;
    let b = seeds.get(1).ok_or_else(|| String::from("seeds[1]"))?.id;
    let step = |p: [f64; 2]| [p[0], 0.6 + 0.01 * p[0]];
    let left = vec![[0.035, 0.44 - 0.14 * 0.035], [1.0, 0.44 - 0.14 * 1.0]];
    let arc0 = arcs
        .first_mut()
        .ok_or_else(|| String::from("arcs.first_mut()"))?;
    arc0.right_points = left.iter().map(|p| step(*p)).collect();
    arc0.left_points = left;
    arcs.truncate(1);
    let old = truncate_unmatched_at_seeds(&arcs, &seeds, None);
    assert!(
        old.first().is_some_and(|arc| arc.unmatched),
        "the segment rule cannot see a one-step overshoot"
    );
    let mut ids = BTreeMap::new();
    ids.insert(a, 1u64);
    ids.insert(b, 2u64);
    let new = truncate_unmatched_at_seeds(&arcs, &seeds, Some(&ids));
    let new0 = new.first().ok_or_else(|| String::from("new[0]"))?;
    assert_eq!(new0.end, Some(b), "truncated at the seed it passes");
    assert!(!new0.unmatched);
    assert_eq!(new0.left_points.len(), 2);
    // B in A's class (a twin of the start): not a truncation point.
    ids.insert(b, 1u64);
    let twin = truncate_unmatched_at_seeds(&arcs, &seeds, Some(&ids));
    assert!(
        twin.first().is_some_and(|arc| arc.unmatched),
        "a twin of the start is not where the arc ends"
    );
    Ok(())
}

#[test]
fn an_unmatched_march_is_truncated_at_the_seed_it_passes() -> Result<(), String> {
    let (arcs, seeds) = track_rod_like();
    let out = truncate_unmatched_at_seeds(&arcs, &seeds, None);
    let seed0 = seeds.first().ok_or_else(|| String::from("seeds[0]"))?;
    let seed1 = seeds.get(1).ok_or_else(|| String::from("seeds[1]"))?;
    let (a, b) = (seed0.id, seed1.id);
    let out0 = out.first().ok_or_else(|| String::from("out[0]"))?;
    let out1 = out.get(1).ok_or_else(|| String::from("out[1]"))?;
    assert_eq!(out0.end, Some(b), "arc A ends at seed B");
    assert_eq!(out1.end, Some(a), "arc B ends at seed A");
    for arc in &out {
        assert!(!arc.unmatched);
        assert_eq!(arc.left_points.len(), arc.right_points.len());
    }
    assert_eq!(out0.left_points.last().copied(), Some(seed1.uv_other));
    assert!(
        out0.left_points.iter().all(|p| p[0] <= 0.9415 + 1.0e-12), // H-3: dimensionless UV overshoot bound
        "overshoot removed"
    );
    Ok(())
}

/// steering_rack m005, leaf 0 face 56 x leaf 2 face 6 (dumped with
/// LOOK_ARC_DUMP=167,168): arc 167 runs seed to seed; arc 168 starts on
/// it with no seed and overshoots face 6 to v=1.013.
fn steering_rack_arcs() -> Vec<super::super::float_trace::TraceArc> {
    use super::super::float_trace::{SeedId, TraceArc};
    let seed = |edge_leaf, edge_lo, edge_hi, other_leaf, other_face| SeedId {
        edge_leaf,
        edge_lo,
        edge_hi,
        other_leaf,
        other_face,
        root: 0,
    };
    let seeded = TraceArc {
        pair: ((0, 56), (2, 6)),
        left_points: vec![
            [0.5370851330336752, 0.0],
            [0.5403669403258765, 0.0195875278305032],
            [0.5452896619176731, 0.048968764420504185],
            [0.5526737682879203, 0.09304049513952793],
            [0.5637499818439327, 0.15914781162892144],
            [0.5803644238150485, 0.25830815655544376],
            [0.6052863609133183, 0.40704725440518436],
            [0.6299903381368152, 0.5544818976255197],
        ],
        right_points: vec![
            [0.16870164957295472, 0.9205123205228344],
            [0.1687186047625953, 0.9233202266778372],
            [0.16874404426803757, 0.9275320864007547],
            [0.16878221865819829, 0.9338498770889425],
            [0.16883951431642694, 0.9433265656059895],
            [0.1689255345601275, 0.9575416039763438],
            [0.1690547379355042, 0.9788641741339116],
            [0.169183015008235, 1.0],
        ],
        start: Some(seed(0, 40, 47, 2, 6)),
        end: Some(seed(2, 32, 33, 0, 56)),
        closed: false,
        unmatched: false,
        stop: "partner_domain",
        eta: 0.0,
    };
    let unseeded = TraceArc {
        pair: ((0, 56), (2, 6)),
        left_points: vec![
            [0.5833333333333334, 0.27602739400719034],
            [0.5866152208556594, 0.2956145064288106],
            [0.5915380628397445, 0.32499511965072225],
            [0.5989223499043976, 0.3690659147441058],
            [0.6099988347405779, 0.43517182650437264],
            [0.6266136841696657, 0.5343300614276875],
            [0.6451894995918159, 0.6451894995910042],
        ],
        right_points: vec![
            [0.1689409155352553, 0.9600817407937241],
            [0.16895792135078566, 0.9628896506392208],
            [0.1689834368271775, 0.9671015158992469],
            [0.16902172524582448, 0.9734193148961815],
            [0.16907919210800582, 0.9828960158832768],
            [0.1691654695218042, 0.997111072974352],
            [0.16926203866208678, 1.0130037200480475],
        ],
        start: None,
        end: None,
        closed: false,
        unmatched: true,
        stop: "left_domain",
        eta: 0.0,
    };
    vec![seeded, unseeded]
}

#[test]
fn an_unseeded_march_along_a_seeded_arc_is_a_retrace() -> Result<(), String> {
    let arcs = steering_rack_arcs();
    let arc0 = arcs.first().ok_or_else(|| String::from("arcs[0]"))?;
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    let ratio =
        unseeded_retrace(1, arc1, &arcs).ok_or_else(|| String::from("arc 168 repeats arc 167"))?;
    assert!(ratio <= INTERIOR_RETRACE_RATIO);
    assert_eq!(
        unseeded_retrace(0, arc0, &arcs),
        None,
        "a seeded arc is never one"
    );
    Ok(())
}

#[test]
fn an_unseeded_march_off_the_seeded_arc_is_kept() -> Result<(), String> {
    let mut arcs = steering_rack_arcs();
    let arc1_mut = arcs
        .get_mut(1)
        .ok_or_else(|| String::from("arcs.get_mut(1)"))?;
    for point in &mut arc1_mut.right_points {
        point[1] -= 5.0e-2;
    }
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    assert_eq!(unseeded_retrace(1, arc1, &arcs), None);
    Ok(())
}

/// drivetrain m000 arcs 10309 (out from seed 49:74-82 and back) and
/// 10310 (from seed 50:0-5 to 49:74-82), pair 49:135 x 50:33.
fn folded_arcs() -> Vec<super::super::float_trace::TraceArc> {
    use super::super::float_trace::{SeedId, TraceArc};
    let seed = |edge_leaf, edge_lo, edge_hi, other_leaf, other_face| SeedId {
        edge_leaf,
        edge_lo,
        edge_hi,
        other_leaf,
        other_face,
        root: 0,
    };
    let shared = seed(49, 74, 82, 50, 33);
    let folded = TraceArc {
        pair: ((49, 135), (50, 33)),
        left_points: vec![
            [0.18588235295256764, 0.18588235294318875],
            [0.6943813994501604, 0.28244623136908303],
            [0.18588235294142164, 0.18588235294142164],
        ],
        right_points: vec![
            [0.050776854988404695, 0.01974581425181477],
            [0.051406991687423416, 0.003507637597715708],
            [0.05077685498840955, 0.01974581425181013],
        ],
        start: Some(shared),
        end: Some(shared),
        closed: false,
        unmatched: false,
        stop: "left_domain",
        eta: 0.0,
    };
    let through = TraceArc {
        pair: ((49, 135), (50, 33)),
        left_points: vec![
            [0.7923245451688042, 0.3010734526930373],
            [0.30492871726526344, 0.20846742091541548],
            [0.18588235294142164, 0.18588235294142164],
        ],
        right_points: vec![
            [0.051543108643424936, 2.214030441185931e-14],
            [0.05091297194440837, 0.016238176654123557],
            [0.05077685498840955, 0.01974581425181013],
        ],
        start: Some(seed(50, 0, 5, 49, 135)),
        end: Some(shared),
        closed: false,
        unmatched: false,
        stop: "left_domain",
        eta: 0.0,
    };
    vec![folded, through]
}

#[test]
fn a_march_folding_back_to_its_seed_is_a_retrace() -> Result<(), String> {
    let arcs = folded_arcs();
    let arc0 = arcs.first().ok_or_else(|| String::from("arcs[0]"))?;
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    assert!(folded_retrace(0, arc0, &arcs));
    assert!(!folded_retrace(1, arc1, &arcs));
    Ok(())
}

#[test]
fn a_fold_alone_at_its_seed_or_a_point_contact_is_kept() -> Result<(), String> {
    let arcs = folded_arcs();
    let arc0 = arcs.first().ok_or_else(|| String::from("arcs[0]"))?;
    assert!(!folded_retrace(0, arc0, std::slice::from_ref(arc0)));
    let mut point = arcs.clone();
    let point0_mut = point
        .first_mut()
        .ok_or_else(|| String::from("point.first_mut()"))?;
    point0_mut.left_points.truncate(2);
    point0_mut.right_points.truncate(2);
    let point0 = point.first().ok_or_else(|| String::from("point[0]"))?;
    assert!(!folded_retrace(0, point0, &point));
    Ok(())
}

/// A seeded arc on two faces, and an interior-start march ending at its
/// end seed whose left polyline is shifted off it by `left` and right by
/// `right` (in v, against segments 0.1 long).
fn interior_retrace_pair(left: f64, right: f64) -> Vec<super::super::float_trace::TraceArc> {
    use super::super::float_trace::{SeedId, TraceArc};
    let seed = |edge_lo| SeedId {
        edge_leaf: 0,
        edge_lo,
        edge_hi: edge_lo + 1,
        other_leaf: 1,
        other_face: 2,
        root: 0,
    };
    let line = |from: usize, shift: f64| -> Vec<[f64; 2]> {
        (from..=10).map(|i| [0.1 * i as f64, 0.5 + shift]).collect()
    };
    let arc = |left_points, right_points, start, end| TraceArc {
        pair: ((0, 1), (1, 2)),
        left_points,
        right_points,
        start,
        end,
        closed: false,
        unmatched: false,
        stop: "left_domain",
        eta: 0.0,
    };
    vec![
        arc(line(0, 0.0), line(0, 0.0), Some(seed(1)), Some(seed(3))),
        arc(line(4, left), line(4, right), None, Some(seed(3))),
    ]
}

#[test]
fn an_interior_retrace_on_one_face_is_one_curve() -> Result<(), String> {
    let arcs = interior_retrace_pair(2.0e-2, 0.0);
    let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    assert!(
        interior_retrace(1, arc1, &arcs, &anchors).is_some(),
        "coincident on the right face: the same curve, dropped"
    );
    let arcs = interior_retrace_pair(2.0e-2, 2.0e-2);
    let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    assert_eq!(
        interior_retrace(1, arc1, &arcs, &anchors),
        None,
        "off on both faces: a different curve, kept"
    );
    Ok(())
}

#[test]
fn a_rounding_sized_march_from_a_seed_is_a_point_contact() -> Result<(), String> {
    use super::super::float_trace::{SeedId, TraceArc};
    // corner_fl m007 arc 4429 (LOOK_ARC_DUMP): one 1e-9 step from the
    // seed, then off the partner face at that seed's corner.
    let start = SeedId {
        edge_leaf: 0,
        edge_lo: 4,
        edge_hi: 5,
        other_leaf: 2,
        other_face: 32,
        root: 0,
    };
    let stub = TraceArc {
        pair: ((0, 159), (2, 32)),
        left_points: vec![
            [1.0, 0.3151515151515116],
            [0.9999999989999999, 0.3151515150692993],
        ],
        right_points: vec![[1.1710687125407416e-13, 5.551115123125783e-17], [0.0, 0.0]],
        start: Some(start),
        end: None,
        closed: false,
        unmatched: true,
        stop: "partner_domain",
        eta: 0.0,
    };
    let mut long = stub.clone();
    let long_pt1 = long
        .left_points
        .get_mut(1)
        .ok_or_else(|| String::from("long.left_points[1]"))?;
    long_pt1[0] -= 1.0e-3; // H-3: synthetic non-stub step offset
    let mut arcs = vec![stub, long];
    collapse_stub_marches(&mut arcs);
    let arc0 = arcs.first().ok_or_else(|| String::from("arcs[0]"))?;
    let arc1 = arcs.get(1).ok_or_else(|| String::from("arcs[1]"))?;
    assert_eq!(arc0.end, Some(start));
    assert!(!arc0.unmatched);
    assert_eq!(arc0.left_points.first(), arc0.left_points.get(1));
    assert_eq!(arc1.end, None, "a real step is a march, not a point");
    Ok(())
}

#[test]
fn a_seed_off_the_march_does_not_truncate_it() -> Result<(), String> {
    let (arcs, mut seeds) = track_rod_like();
    let seed1 = seeds
        .get_mut(1)
        .ok_or_else(|| String::from("seeds.get_mut(1)"))?;
    seed1.uv_other[1] += 5.0e-2;
    let out = truncate_unmatched_at_seeds(&arcs, &seeds, None);
    let out0 = out.first().ok_or_else(|| String::from("out[0]"))?;
    assert!(
        out0.unmatched && out0.end.is_none(),
        "arc A keeps its unmatched end"
    );
    Ok(())
}

#[test]
fn drop_duplicate_arcs_keeps_same_id_border_splits_at_distinct_uvs() -> Result<(), String> {
    let id = shared_seed_identity(3);
    let model = [8596.795, 1571.965, 489.691];
    let mut out = BTreeMap::new();
    out.insert(
        (1, 849),
        vec![
            FaceArc::border_split([0.9908, 0.9908], id, model),
            FaceArc::border_split([0.9908, 0.9908], id, model),
            FaceArc::border_split([1.0, 0.9816], id, model),
        ],
    );
    drop_duplicate_arcs(&mut out);
    let kept = out
        .get(&(1, 849))
        .ok_or_else(|| String::from("out[&(1, 849)]"))?;
    assert_eq!(
        kept.len(),
        2,
        "duplicate at same uv drops while second edge split stays: {kept:?}"
    );
    assert_eq!(
        kept.first().and_then(|a| a.points.first()).copied(),
        Some([0.9908, 0.9908])
    );
    assert_eq!(
        kept.get(1).and_then(|a| a.points.first()).copied(),
        Some([1.0, 0.9816])
    );
    Ok(())
}

#[test]
fn a_chain_of_coincident_arc_points_welds_to_one_name() -> Result<(), String> {
    // A ~ C and C ~ B within `exact_at`, A and B farther apart: all three
    // are one point and take the least id, while `0.9e-6` apart stays separate.
    let base = crate::boolean::nassemble::SHARED_ARC_BASE;
    let (a, b, c) = (base + 1, base + 2, base + 3);
    let arc = |y: f64, x: f64, ids: [u64; 3], origin: usize| {
        run_arc(vec![[0.0, y], [x, 0.0], [10.0, y]], ids.to_vec(), origin)
    };
    let step = 0.85 * super::incidence::exact_at(&[[5.0, 0.0, 0.0]]);
    let mut exact_out = BTreeMap::new();
    exact_out.insert(
        (0usize, 1u32),
        vec![
            arc(1.0, 5.0, [1, a, 2], 0),
            arc(2.0, 5.0 + step, [3, c, 4], 1),
            arc(3.0, 5.0 + 2.0 * step, [5, b, 6], 2),
        ],
    );
    weld_coincident_arc_points(&mut exact_out);
    let exact_middles: Vec<u64> = exact_out
        .get(&(0, 1))
        .ok_or_else(|| String::from("exact_out[&(0, 1)]"))?
        .iter()
        .filter_map(|arc| arc.ids.get(1).copied())
        .collect();
    assert_eq!(exact_middles, vec![a, a, a]);

    let mut separate_out = BTreeMap::new();
    separate_out.insert(
        (0usize, 1u32),
        vec![
            arc(1.0, 5.0, [1, a, 2], 0),
            arc(2.0, 5.0 + 0.9e-6, [3, c, 4], 1), // H-3: distinct 0.9 um curves must stay separate
            arc(3.0, 5.0 + 1.8e-6, [5, b, 6], 2), // H-3: distinct 1.8 um curves must stay separate
        ],
    );
    weld_coincident_arc_points(&mut separate_out);
    let separate_middles: Vec<u64> = separate_out
        .get(&(0, 1))
        .ok_or_else(|| String::from("separate_out[&(0, 1)]"))?
        .iter()
        .filter_map(|arc| arc.ids.get(1).copied())
        .collect();
    assert_eq!(separate_middles, vec![a, c, b]);
    Ok(())
}

#[test]
fn an_arc_end_past_the_weld_gap_from_a_vertex_splits_a_long_segment() -> Result<(), String> {
    // The end lies 5e-6 along a 100-long segment: farther from the vertex
    // than the weld gap, so it is a T-junction, not the vertex.
    let hit = run_arc(
        vec![[0.0, 0.0], [50.0, 0.0], [100.0, 0.0]],
        vec![1, 2, 3],
        0,
    );
    let other = run_arc(vec![[5.0e-6, 0.0], [5.0e-6, 10.0]], vec![4, 5], 1);
    let mut out = BTreeMap::new();
    out.insert((0usize, 1u32), vec![hit, other]);
    insert_arc_t_junctions(&mut out);
    let hit = out
        .get(&(0, 1))
        .ok_or_else(|| String::from("out[&(0, 1)]"))?
        .iter()
        .find(|arc| arc.ids.contains(&1))
        .ok_or_else(|| String::from("the hit arc"))?;
    assert_eq!(hit.ids, vec![1, 4, 2, 3], "{:?}", hit.ids);
    Ok(())
}

#[test]
fn same_pair_interior_crossing_welds_to_one_shared_identity() -> Result<(), String> {
    // Two arcs of the SAME face pair (0:1, 1:3) crossing in the interior of
    // both faces (e.g. a rotated-seam Steinmetz figure-8 crossing) must get
    // one shared TRIPLE_POINT_BASE identity inserted on both arcs and both
    // faces so R6 does not see independent local vertices.
    let make = |origin: usize,
                partner: (usize, u32),
                pts: Vec<[f64; 2]>,
                canon: Vec<[f64; 3]>,
                ids: Vec<u64>| {
        FaceArc {
            points: pts,
            canonical: canon,
            ids,
            partner: Some(partner.0),
            origin: Some((origin, partner)),
            also: Vec::new(),
        }
    };
    let f0 = (0usize, 1u32);
    let f1 = (1usize, 3u32);
    let c_a = vec![[-5.0, -1.0, -1.0], [-5.0, 1.0, 1.0]];
    let c_b = vec![[-5.0, -1.0, 1.0], [-5.0, 1.0, -1.0]];
    let mut out = BTreeMap::new();
    out.insert(
        f0,
        vec![
            make(
                0,
                f1,
                vec![[0.2, 0.2], [0.8, 0.8]],
                c_a.clone(),
                vec![10, 11],
            ),
            make(
                1,
                f1,
                vec![[0.2, 0.8], [0.8, 0.2]],
                c_b.clone(),
                vec![20, 21],
            ),
        ],
    );
    out.insert(
        f1,
        vec![
            make(0, f0, vec![[0.2, 0.2], [0.8, 0.8]], c_a, vec![10, 11]),
            make(1, f0, vec![[0.2, 0.8], [0.8, 0.2]], c_b, vec![20, 21]),
        ],
    );
    weld_triple_points(&mut out);
    let f0_arcs = out.get(&f0).ok_or_else(|| String::from("out[&f0]"))?;
    let f1_arcs = out.get(&f1).ok_or_else(|| String::from("out[&f1]"))?;
    let m0: Vec<u64> = f0_arcs
        .iter()
        .filter_map(|a| a.ids.get(1).copied())
        .collect();
    let m1: Vec<u64> = f1_arcs
        .iter()
        .filter_map(|a| a.ids.get(1).copied())
        .collect();
    assert_eq!(f0_arcs.first().map(|a| a.ids.len()), Some(3));
    assert_eq!(f0_arcs.get(1).map(|a| a.ids.len()), Some(3));
    assert_eq!(f1_arcs.first().map(|a| a.ids.len()), Some(3));
    assert_eq!(f1_arcs.get(1).map(|a| a.ids.len()), Some(3));
    let m0_0 = m0.first().copied().ok_or_else(|| String::from("m0[0]"))?;
    assert_eq!(Some(&m0_0), m0.get(1));
    assert_eq!(m0, m1);
    assert!(m0_0 >= TRIPLE_POINT_BASE);
    Ok(())
}
