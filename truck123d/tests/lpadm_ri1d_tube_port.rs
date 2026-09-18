//! LP-ADM-RI1D-TUBE-CONTRACT-PORT required suite — RI1 stage 4: the A2
//! resolved trace-tube contract consumed from the landed 2N3 tangent-tube
//! fragments, the contact-tube error `E_∂` and the certified floor (spec §6,
//! Lemma 6.1, §9.3), the `FluxIntegrationPort` fifth stage port, and the
//! bd_bridge routing of the resolved-face flux call site.
//!
//! The `contract`, `homogeneous`, `flux_poly`, `flux`, `chart_inclusion`,
//! `tangent_tube` (which carries `characteristic`), `margin` and `arrangement`
//! leaves are compiled here directly with `#[path]` and re-exported under an
//! `atlas` module, so the modules' `crate::atlas::...` paths resolve exactly as
//! they do in the crate (the RI1-A/RI1-B/RI1-C/2N3 precedent). `atlas/mod.rs`
//! is outside the packet write set, so no module-registration edit is made.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `at10_contact_tube_floor_refuses_without_refinement` — a certified
//!     positive-radius tube set with `eta <= 2 E_∂` refuses
//!     `BoundaryTubeFloorExceedsBudget` with `Φ_best = Φ₀` and no refinement
//!     work (`refinements == 0`).
//! (b) `a2_topology_certificate_present_vs_missing` — the same face refuses
//!     `BoundaryTubeTopologyMissing` when the 2C stitch topology certificate
//!     is withheld.
//! (c) `e_partial_matches_hand_computed_sum` — `E_∂` composed from real 2N3
//!     `TubeFragment` fixtures matches the hand-computed `Σ A_ij G_ij`.
//! (d) `flux_port_round_trips_and_surfaces_typed_codes` — the routed call site
//!     returns the RI1 result unchanged through `integrate_face`, and the
//!     refusal path surfaces the typed code through `PortRefusal::from_code`.
//! (e) `at8_determinism_through_the_port` — bit-identical endpoints through
//!     the port.

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/homogeneous.rs"]
pub mod atlas_homogeneous;

#[path = "../src/atlas/flux_poly.rs"]
pub mod atlas_flux_poly;

#[path = "../src/atlas/flux.rs"]
pub mod atlas_flux;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/margin.rs"]
pub mod atlas_margin;

#[path = "../src/atlas/arrangement.rs"]
pub mod atlas_arrangement;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract and flux_poly leaves pull in.
    pub mod refusal {
        #[allow(clippy::enum_variant_names)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
            UnsupportedPatchRepresentation,
            SeparationCertificateUnavailable,
            TraceTopologyBudgetExceeded,
            TraceChartUncertified,
            TraceAdjacencyUncertified,
            TraceRegularityInsufficient,
            ArrangementUncertified,
            ResolvedFluxUncertified,
            RefinementBudgetExceeded,
            DepthLimitExceeded,
        }
    }
    pub use crate::atlas_arrangement as arrangement;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_flux as flux;
    pub use crate::atlas_flux_poly as flux_poly;
    pub use crate::atlas_homogeneous as homogeneous;
    pub use crate::atlas_margin as margin;
    pub use crate::atlas_tangent_tube as tangent_tube;
}

use atlas::arrangement::{
    ArrEdge, Enclosure as StitchEnclosure, FragmentEndpoint, IntersectionGraph, PairFragment,
    StitchFragment, stitch,
};
use atlas::flux::{
    ComponentProvenance, FaceRegion, Stage1, Stage1Config, Stage2Config, Stage3Config, Stage4,
    Stage4Config, Stage4Refusal, TubeImageBox, TubeSet, TubeTopologyCertificate,
    contact_tube_error, ri1_stage4_poly,
};
use atlas::flux_poly::Rat;
use atlas::homogeneous::{ScalarNet, VectorNet};
use atlas::tangent_tube::{ProjectionPlane, TubeFragment as TangentTubeFragment};

use truck_certified::megaport::{
    CertifiedFlux, Enclosure, FluxIntegrationPort, PortRefusal, ResolvedFluxUncertified,
};

// ---------------------------------------------------------------------------
// Fixtures (spec §18.1).
// ---------------------------------------------------------------------------

/// Fixture F1: `a = 1`, `P = (u, v, 1/(1+u))`, `W = 1 + u`, bidegree (2, 1).
fn fixture_f1() -> (VectorNet, ScalarNet) {
    let degree = (2usize, 1usize);
    let numerator = VectorNet::try_new(
        degree,
        vec![
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.5, 0.0, 1.0],
            [0.5, 1.5, 1.0],
            [2.0, 0.0, 1.0],
            [2.0, 2.0, 1.0],
        ],
    )
    .expect("F1 numerator net");
    let weights =
        ScalarNet::try_new(degree, vec![1.0, 1.0, 1.5, 1.5, 2.0, 2.0]).expect("F1 weight net");
    (numerator, weights)
}

/// Runs RI1 stage 1 on F1 at depth ceiling 8 with upstream positivity.
fn stage1_f1() -> Stage1 {
    let (numerator, weights) = fixture_f1();
    let config = Stage1Config {
        depth_ceiling: 8,
        upstream_weight_positive: true,
    };
    atlas::flux::ri1_stage1(&numerator, &weights, &config).expect("RI1 stage 1")
}

fn stage4_config(eta: f64) -> Stage4Config {
    Stage4Config {
        eta,
        stage2: Stage2Config {
            eta,
            order_ceiling: 64,
        },
        stage3: Stage3Config {
            eta,
            order_ceiling: 64,
            isolation_depth: 4,
            precision_ceiling: 24,
        },
    }
}

/// A real 2N3 projected `TubeFragment` over `vertices` with tube radius
/// `radius` (the landed primitive-E fragment type, in the `(u, v)` plane).
fn tangent_tube_fragment(vertices: Vec<[f64; 2]>, radius: f64) -> TangentTubeFragment {
    TangentTubeFragment {
        plane: ProjectionPlane::Uv,
        vertices,
        radius,
        non_injective: false,
        closed: false,
        slabs: 1,
    }
}

/// The flux contract's image box of one landed 2N3 fragment.
fn image_box(fragment: &TangentTubeFragment) -> TubeImageBox {
    TubeImageBox::from_polyline(&fragment.vertices, fragment.radius)
        .expect("the 2N3 fragment carries a finite image box")
}

/// The full-square 2N3 fragment: its image box clamps to `[0,1]²`, so its
/// `Ê = (E ⊕ [-ρ,ρ]²) ∩ [0,1]²` is the whole unit square.
fn full_square_fragment(radius: f64) -> TangentTubeFragment {
    tangent_tube_fragment(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], radius)
}

// ---------------------------------------------------------------------------
// The 2C stitch provenance (the A2 topology certificate substrate).
// ---------------------------------------------------------------------------

fn stitch_enclosure(point: [f64; 2], half: f64) -> StitchEnclosure {
    [
        [point[0] - half, point[0] + half],
        [point[1] - half, point[1] + half],
    ]
}

/// Consumes one 2N3 fragment as a 2C [`StitchFragment`] with distinct seam
/// provenance per fragment (so the stitcher never fabricates a join).
fn stitch_record(fragment: &TangentTubeFragment, id: u64) -> StitchFragment {
    let edges: Vec<ArrEdge> = (0..fragment.vertices.len().saturating_sub(1))
        .map(|segment| ArrEdge {
            from: segment,
            to: segment + 1,
            trace: id,
            segment,
        })
        .collect();
    let pair = PairFragment {
        crossings: Vec::new(),
        edges,
        vertices: fragment.vertices.clone(),
        fingerprint: 0,
    };
    let half = fragment.radius.max(1.0e-12);
    let start = fragment.vertices.first().copied().unwrap_or([0.0, 0.0]);
    let end = fragment.vertices.last().copied().unwrap_or([0.0, 0.0]);
    StitchFragment {
        fragment: pair,
        start: FragmentEndpoint::on_seam(stitch_enclosure(start, half), id),
        end: FragmentEndpoint::on_seam(stitch_enclosure(end, half), id),
    }
}

/// Derives the A2 component provenance from the landed 2C stitched graph.
fn provenance_of(graph: &IntersectionGraph) -> Vec<ComponentProvenance> {
    let mut joined = vec![false; graph.fragments.len() * 2];
    for join in &graph.joins {
        if join.a < joined.len() {
            joined[join.a] = true;
        }
        if join.b < joined.len() {
            joined[join.b] = true;
        }
    }
    graph
        .components
        .iter()
        .map(|component| {
            let mut free_endpoints = 0usize;
            let mut provenanced = 0usize;
            for &index in &component.fragments {
                let record = &graph.fragments[index];
                for (port, endpoint) in [(2 * index, &record.start), (2 * index + 1, &record.end)] {
                    if joined[port] {
                        continue;
                    }
                    free_endpoints += 1;
                    if endpoint.seam.is_some() || endpoint.parametric.is_some() {
                        provenanced += 1;
                    }
                }
            }
            ComponentProvenance {
                closed: component.closed,
                free_endpoints,
                provenanced_free_endpoints: provenanced,
            }
        })
        .collect()
}

/// The A2 certificate of a fragment set, derived from the landed 2C stitch.
fn certify_a2(fragments: &[TangentTubeFragment]) -> TubeTopologyCertificate {
    let records: Vec<StitchFragment> = fragments
        .iter()
        .enumerate()
        .map(|(index, fragment)| stitch_record(fragment, index as u64))
        .collect();
    let graph = stitch(&records).expect("the landed 2C stitch accepts the fragments");
    let provenance = provenance_of(&graph);
    TubeTopologyCertificate::certify(graph.fragments.len(), fragments.len(), &provenance)
        .expect("the stitched provenance certifies A2")
}

// ---------------------------------------------------------------------------
// The hand-computed `Σ A_ij G_ij`.
// ---------------------------------------------------------------------------

fn rat(value: f64) -> Rat {
    atlas::flux::rat_from_f64(value).expect("a finite dyadic rational")
}

/// The exact `Ê` corners of one image box (spec (6.1)).
fn expanded_box(box_: &TubeImageBox) -> ([Rat; 2], [Rat; 2]) {
    let clamp = |lo: f64, hi: f64| {
        let lower = (lo - box_.radius).max(0.0);
        let upper = (hi + box_.radius).min(1.0);
        [rat(lower), rat(upper)]
    };
    (clamp(box_.u[0], box_.u[1]), clamp(box_.v[0], box_.v[1]))
}

/// The hand-computed `Σ A_ij G_ij` (spec (6.1)-(6.3)) over the same boxes.
fn hand_computed_e_partial(stage: &Stage1, boxes: &[TubeImageBox]) -> f64 {
    let mut total = 0.0f64;
    for box_ in boxes {
        let (u, v) = expanded_box(box_);
        let du = u[1].sub(&u[0]).expect("ordered u corners");
        let dv = v[1].sub(&v[0]).expect("ordered v corners");
        let area = du.mul(&dv).expect("area");
        let n_hull = stage
            .numerator
            .restrict(u.clone(), v.clone())
            .and_then(|restricted| restricted.hull())
            .expect("numerator hull");
        let w_min = stage
            .weights
            .restrict(u, v)
            .and_then(|restricted| restricted.hull())
            .expect("weight hull")
            .0;
        let n_abs = if n_hull
            .0
            .abs()
            .sub(&n_hull.1.abs())
            .expect("abs compare")
            .is_positive()
        {
            n_hull.0.abs()
        } else {
            n_hull.1.abs()
        };
        let w_cube = w_min
            .mul(&w_min)
            .and_then(|square| square.mul(&w_min))
            .expect("weight cube");
        let g_ij = n_abs.div(&w_cube).expect("flux bound");
        total += area.to_f64_up() * g_ij.to_f64_up();
    }
    total
}

// ---------------------------------------------------------------------------
// (a) AT-10: the contact-tube floor, no refinement work.
// ---------------------------------------------------------------------------

#[test]
fn at10_contact_tube_floor_refuses_without_refinement() {
    let stage = stage1_f1();
    let fragment = full_square_fragment(0.25);
    let tubes = TubeSet::new(vec![image_box(&fragment)]);
    let e_partial = contact_tube_error(&stage.numerator, &stage.weights, &tubes)
        .expect("the certified positive-radius tube set charges E_partial");
    assert!(
        e_partial >= 2.0,
        "the full-square tube must charge at least the hand bound: {e_partial}"
    );

    // `eta <= 2 E_∂` is the AT-10 floor.
    let eta = e_partial;
    let certificate = certify_a2(std::slice::from_ref(&fragment));
    let result = ri1_stage4_poly(
        &stage,
        &FaceRegion::UnitSquare,
        &tubes,
        Some(&certificate),
        &stage4_config(eta),
    );
    assert_eq!(
        result.refusal,
        Some(Stage4Refusal::BoundaryTubeFloorExceedsBudget),
        "eta <= 2 E_partial must refuse at the tube floor"
    );
    assert_eq!(
        result.enclosure, stage.coarse,
        "the floor refusal retains Phi_best = Phi_0"
    );
    assert_eq!(result.refinements, 0, "no refinement work is performed");
    assert!(result.stage2.is_none() && result.stage3.is_none());
}

// ---------------------------------------------------------------------------
// (b) A2 present vs missing.
// ---------------------------------------------------------------------------

#[test]
fn a2_topology_certificate_present_vs_missing() {
    let stage = stage1_f1();
    let empty = TubeSet::default();
    let eta = 1.0e-3;

    let missing = ri1_stage4_poly(
        &stage,
        &FaceRegion::UnitSquare,
        &empty,
        None,
        &stage4_config(eta),
    );
    assert_eq!(
        missing.refusal,
        Some(Stage4Refusal::BoundaryTubeTopologyMissing),
        "a positional enclosure alone must NOT establish A2"
    );
    assert_eq!(missing.enclosure, stage.coarse);
    assert_eq!(missing.refinements, 0);

    // The landed 2C stitch provenance certifies A2; the same face then refines.
    let fragments = vec![full_square_fragment(0.0)];
    let certificate = certify_a2(&fragments);
    assert_eq!(certificate.fragments(), 1);
    assert_eq!(certificate.components(), 1);
    let present = ri1_stage4_poly(
        &stage,
        &FaceRegion::UnitSquare,
        &empty,
        Some(&certificate),
        &stage4_config(eta),
    );
    assert!(
        present.refusal.is_none() && present.certified,
        "the certified A2 face refines to the budget: {present:?}"
    );
    assert_eq!(present.refinements, 1);
}

// ---------------------------------------------------------------------------
// (c) E_∂ from real 2N3 fragments matches Σ A_ij G_ij.
// ---------------------------------------------------------------------------

#[test]
fn e_partial_matches_hand_computed_sum() {
    let stage = stage1_f1();

    // The full-square 2N3 fragment: Ê = [0,1]², A = 1, and for F1 the exact
    // hull bound is |H(n)| = 2 (n = (1+u)(1+2u)/3 rises from 1/3 to 2) over
    // w_lo = 1, so G = 2 and the hand value is exactly 2.
    let fragment = full_square_fragment(0.25);
    let box_ = image_box(&fragment);
    let tubes = TubeSet::new(vec![box_.clone()]);
    let computed =
        contact_tube_error(&stage.numerator, &stage.weights, &tubes).expect("E_partial computes");
    assert!(
        (computed - 2.0).abs() < 1.0e-12,
        "E_partial must match the hand value 2: {computed}"
    );

    // The independent per-box Σ A_ij G_ij agrees.
    let hand = hand_computed_e_partial(&stage, &tubes.boxes);
    assert!(
        (hand - computed).abs() < 1.0e-12,
        "the hand sum {hand} must match the composed E_partial {computed}"
    );

    // Overlaps are NOT removed: two identical full-square fragments double the
    // (sound) charge.
    let doubled = TubeSet::new(vec![box_.clone(), box_]);
    let doubled_e = contact_tube_error(&stage.numerator, &stage.weights, &doubled)
        .expect("the doubled set computes");
    assert!(
        (doubled_e - 2.0 * computed).abs() < 1.0e-9,
        "overlapping tubes double count (soundness, spec §6): {doubled_e}"
    );
}

// ---------------------------------------------------------------------------
// (d) The port round-trip.
// ---------------------------------------------------------------------------

/// The RI1 face the test port integrates: the stage-1 conditioning, the
/// polynomial region and the (optional) A2 topology certificate.
struct Ri1Face {
    stage: Stage1,
    region: FaceRegion,
    certificate: Option<TubeTopologyCertificate>,
}

/// The port's weight certificate: the stage-4 controls.
struct Ri1Weights {
    config: Stage4Config,
}

/// Maps the RI1 stage-4 refusal onto the evidence-level vocabulary.
fn port_reason(refusal: &Stage4Refusal) -> PortRefusal {
    match refusal.code() {
        "weight_not_positive" => PortRefusal::WeightNotPositive,
        "boundary_tube_topology_missing" => PortRefusal::BoundaryTubeTopologyMissing,
        "boundary_tube_floor_exceeds_budget" => PortRefusal::BoundaryTubeFloorExceedsBudget,
        "rational_arc_denominator_uncertified" => PortRefusal::RationalArcDenominatorUncertified,
        "derivative_jet_uncertified" => PortRefusal::DerivativeJetUncertified,
        "series_order_exceeded" => PortRefusal::SeriesOrderExceeded,
        "subdivision_depth_exceeded" => PortRefusal::SubdivisionDepthExceeded,
        "precision_limit_exceeded" => PortRefusal::PrecisionLimitExceeded,
        _ => PortRefusal::WorkBudgetExceeded,
    }
}

/// The test-only RI1 port implementation (the bd_bridge route's shape).
struct Ri1FluxPort;

impl FluxIntegrationPort for Ri1FluxPort {
    type Face = Ri1Face;
    type Weights = Ri1Weights;
    type Tubes = TubeSet;

    fn integrate_face(
        &self,
        face: &Ri1Face,
        weights: &Ri1Weights,
        tubes: &TubeSet,
        _eta: Enclosure,
    ) -> Result<CertifiedFlux, ResolvedFluxUncertified> {
        let stage4 = ri1_stage4_poly(
            &face.stage,
            &face.region,
            tubes,
            face.certificate.as_ref(),
            &weights.config,
        );
        let enclosure = Enclosure::new(stage4.enclosure[0], stage4.enclosure[1])
            .unwrap_or_else(Enclosure::zero);
        match stage4.refusal {
            None => Ok(CertifiedFlux::new(enclosure)),
            Some(refusal) => Err(ResolvedFluxUncertified::new(
                enclosure,
                port_reason(&refusal),
            )),
        }
    }
}

/// The direct (un-routed) RI1 result, as the port would project it.
fn direct_result(face: &Ri1Face, weights: &Ri1Weights, tubes: &TubeSet) -> Stage4 {
    ri1_stage4_poly(
        &face.stage,
        &face.region,
        tubes,
        face.certificate.as_ref(),
        &weights.config,
    )
}

#[test]
fn flux_port_round_trips_and_surfaces_typed_codes() {
    let stage = stage1_f1();
    let eta = 1.0e-3;
    let empty = TubeSet::default();
    let fragments = vec![full_square_fragment(0.0)];
    let certificate = certify_a2(&fragments);

    let face = Ri1Face {
        stage: stage.clone(),
        region: FaceRegion::UnitSquare,
        certificate: Some(certificate),
    };
    let weights = Ri1Weights {
        config: stage4_config(eta),
    };
    let port = Ri1FluxPort;

    let direct = direct_result(&face, &weights, &empty);
    let routed = port
        .integrate_face(
            &face,
            &weights,
            &empty,
            Enclosure::new(0.0, eta).expect("eta"),
        )
        .expect("the certified face integrates through the port");
    let direct_enclosure =
        Enclosure::new(direct.enclosure[0], direct.enclosure[1]).expect("finite enclosure");
    assert_eq!(
        routed.enclosure(),
        direct_enclosure,
        "the port-routed result must be the RI1 result unchanged"
    );

    // The refusal path surfaces the typed code through PortRefusal::from_code.
    let floor_tubes = TubeSet::new(vec![image_box(&full_square_fragment(0.25))]);
    let e_partial = contact_tube_error(&stage.numerator, &stage.weights, &floor_tubes)
        .expect("E_partial computes");
    let floor_face = Ri1Face {
        stage,
        region: FaceRegion::UnitSquare,
        certificate: Some(certificate),
    };
    let floor_weights = Ri1Weights {
        config: stage4_config(e_partial),
    };
    let refusal = port
        .integrate_face(
            &floor_face,
            &floor_weights,
            &floor_tubes,
            Enclosure::new(0.0, e_partial).expect("eta"),
        )
        .expect_err("eta <= 2 E_partial refuses through the port");
    assert_eq!(
        refusal.reason(),
        PortRefusal::BoundaryTubeFloorExceedsBudget
    );
    assert_eq!(
        PortRefusal::from_code(refusal.reason().code()),
        Some(PortRefusal::BoundaryTubeFloorExceedsBudget),
        "the typed code round-trips through the existing PortRefusal table"
    );
    assert_eq!(
        refusal.enclosure(),
        Enclosure::new(floor_face.stage.coarse[0], floor_face.stage.coarse[1])
            .expect("finite coarse"),
        "the port surfaces Phi_best = Phi_0"
    );

    // The A2 refusal also crosses the port typed.
    let missing = Ri1FluxPort
        .integrate_face(
            &Ri1Face {
                stage: floor_face.stage.clone(),
                region: FaceRegion::UnitSquare,
                certificate: None,
            },
            &floor_weights,
            &empty,
            Enclosure::new(0.0, eta).expect("eta"),
        )
        .expect_err("a withheld A2 certificate refuses through the port");
    assert_eq!(missing.reason(), PortRefusal::BoundaryTubeTopologyMissing);
    assert_eq!(
        PortRefusal::from_code("boundary_tube_topology_missing"),
        Some(PortRefusal::BoundaryTubeTopologyMissing)
    );
}

// ---------------------------------------------------------------------------
// (e) AT-8 determinism through the port.
// ---------------------------------------------------------------------------

#[test]
fn at8_determinism_through_the_port() {
    let stage = stage1_f1();
    let eta = 1.0e-3;
    let empty = TubeSet::default();
    let certificate = certify_a2(&[full_square_fragment(0.0)]);
    let face = Ri1Face {
        stage,
        region: FaceRegion::UnitSquare,
        certificate: Some(certificate),
    };
    let weights = Ri1Weights {
        config: stage4_config(eta),
    };
    let port = Ri1FluxPort;

    let first = port
        .integrate_face(
            &face,
            &weights,
            &empty,
            Enclosure::new(0.0, eta).expect("eta"),
        )
        .expect("first run");
    let second = port
        .integrate_face(
            &face,
            &weights,
            &empty,
            Enclosure::new(0.0, eta).expect("eta"),
        )
        .expect("second run");
    assert_eq!(first.enclosure(), second.enclosure());
    assert_eq!(
        first.enclosure().lo().to_bits(),
        second.enclosure().lo().to_bits()
    );
    assert_eq!(
        first.enclosure().hi().to_bits(),
        second.enclosure().hi().to_bits()
    );
}

// ---------------------------------------------------------------------------
// (f) The bd_bridge routing is present and names the RI1 stage.
// ---------------------------------------------------------------------------

#[test]
fn bd_bridge_routes_the_resolved_face_flux_through_the_port() {
    let source = include_str!("../src/bd_bridge.rs");
    for present in [
        "FluxIntegrationPort",
        "integrate_face",
        "green_trim_flux_routed",
        "ResolvedFaceFluxPort",
        "resolved_face_flux_refusal_stage",
    ] {
        assert!(
            source.contains(present),
            "the bd_bridge route must name `{present}`"
        );
    }
    assert!(
        source.contains("\"RI1\""),
        "the funnel's refusal staging must name the RI1 stage"
    );
}
