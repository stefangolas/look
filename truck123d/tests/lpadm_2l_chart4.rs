//! LP-ADM-2L-R4-CHARTS required suite — the certified chart machinery
//! generalized to the pair contact system `G : R^4 -> R^3`.
//!
//! The R2 owner amendment makes chart certification the DISCOVERY primitive:
//! the trichotomy `exclude | certified chart | subdivide/refuse` classifies
//! boxes directly on `G : R^4 -> R^3` with no separate seed discovery. This
//! suite exercises the five obligations of the packet's done-when 2:
//!
//! (a) the trichotomy end to end and the landed 2H/2I interface;
//! (b) the 3x3 minor-selection rule and the recorded axis handoff;
//! (c) overlapping-chart consistency on a shared face;
//! (d) continuation-first coverage (rediscovery is the fallback);
//! (e) the LP-ADM-2K tightened front-end exclusion never reaches the chart test;
//! (f) interval residual/Jacobian containment, bounded termination, typed
//!     refusal, and determinism.
//!
//! The atlas Wave-4 leaves are compiled with `#[path]` and re-exported under an
//! `atlas` module exactly as the LP-ADM-2B/2C/2H/2I/2J/2K suites do.

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/margin.rs"]
pub mod atlas_margin;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/chart_exclusion.rs"]
pub mod atlas_chart_exclusion;

#[path = "../src/atlas/chart4.rs"]
pub mod atlas_chart4;

#[path = "../src/atlas/cover.rs"]
pub mod atlas_cover;

#[path = "../src/atlas/coverage.rs"]
pub mod atlas_coverage;

#[path = "../src/atlas/coverage4.rs"]
pub mod atlas_coverage4;

#[path = "../src/atlas/arrangement.rs"]
pub mod atlas_arrangement;

#[path = "../src/atlas/trace_march.rs"]
pub mod atlas_trace_march;

#[path = "../src/atlas/pair_system.rs"]
pub mod atlas_pair_system;

mod atlas {
    pub use crate::atlas_arrangement as arrangement;
    pub use crate::atlas_chart4 as chart4;
    pub use crate::atlas_chart_exclusion as chart_exclusion;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_cover as cover;
    pub use crate::atlas_coverage as coverage;
    pub use crate::atlas_coverage4 as coverage4;
    pub use crate::atlas_margin as margin;
    pub use crate::atlas_pair_system as pair_system;
    pub use crate::atlas_trace_march as trace_march;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the arrangement, contract, and margin leaves pull in.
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
}

use atlas::chart4::{
    ContactBox4, ContactJacobian4, ContactSystem4, certify_chart4, charts_agree_on_face,
    consistent_on_face, exclude4, select_marching,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::coverage4::{
    Coverage4Config, PairSystem4, project_candidate_pair4, projection_coverage4,
};
use atlas::pair_system::{PairBox, SEED_PRUNE_SUBDIVISION_DEPTH, SurfacePatch};
use atlas::trace_march::{MarchConfig, SeamTable};

// ---------------------------------------------------------------------------
// Interval helpers for the test's Bernstein control-hull fixture.
// ---------------------------------------------------------------------------

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

fn iv_scale(a: Interval, s: f64) -> Interval {
    let products = [a[0] * s, a[1] * s];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// The interval-Bernstein enclosure of a quadratic over `t` (the landed single
/// control-hull evaluation, LP-ADM-2K).
fn quadratic_control_hull(t: Interval, c: [f64; 3]) -> Interval {
    let s = [1.0 - t[1], 1.0 - t[0]];
    let b0 = iv_mul(s, s);
    let b1 = iv_scale(iv_mul(t, s), 2.0);
    let b2 = iv_mul(t, t);
    iv_add(
        iv_add(iv_scale(b0, c[0]), iv_scale(b1, c[1])),
        iv_scale(b2, c[2]),
    )
}

// ---------------------------------------------------------------------------
// The synthetic transversal pair. `G(u,v,s,t) = P(u,v) - Q(s,t)`.
//
// `P(u,v) = (u, v, u+v-1)` and `Q(s,t) = (s, t, 0)`: the contact curve is the
// line `s = u`, `t = v`, `u + v = 1`, a transversal `R^4 -> R^3` one-manifold.
// ---------------------------------------------------------------------------

struct PlaneLin;

impl SurfacePatch for PlaneLin {
    fn point(&self, u: f64, v: f64) -> [f64; 3] {
        [u, v, u + v - 1.0]
    }
    fn range(&self, u: Interval, v: Interval) -> [Interval; 3] {
        [u, v, [u[0] + v[0] - 1.0, u[1] + v[1] - 1.0]]
    }
    fn derivative_u(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[1.0, 1.0], [0.0, 0.0], [1.0, 1.0]]
    }
    fn derivative_v(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [1.0, 1.0]]
    }
}

struct PlaneZero;

impl SurfacePatch for PlaneZero {
    fn point(&self, s: f64, t: f64) -> [f64; 3] {
        [s, t, 0.0]
    }
    fn range(&self, s: Interval, t: Interval) -> [Interval; 3] {
        [s, t, [0.0, 0.0]]
    }
    fn derivative_u(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]]
    }
}

/// The continuation fixture: `G(u,v,s,t) = (v - 1/2 - u/100, s - 1/2,
/// t - 1/2)`. The contact curve is `v = 1/2 + u/100`, `s = t = 1/2`, a shallow
/// transversal line along the marching coordinate `u`; adjacent `u` boxes chart
/// once their marching interval is narrow enough, so neighbour admission is
/// observable directly.
struct MarchSystem;

impl ContactSystem4 for MarchSystem {
    fn residual(&self, point: [f64; 4]) -> [f64; 3] {
        [
            point[1] - 0.5 - 0.01 * point[0],
            point[2] - 0.5,
            point[3] - 0.5,
        ]
    }
    fn residual_interval(&self, domain: &ContactBox4) -> [Interval; 3] {
        [
            iv_sub(iv_sub(domain[1], [0.5, 0.5]), iv_scale(domain[0], 0.01)),
            iv_sub(domain[2], [0.5, 0.5]),
            iv_sub(domain[3], [0.5, 0.5]),
        ]
    }
    fn jacobian(&self, _domain: &ContactBox4) -> ContactJacobian4 {
        [
            [[-0.01, -0.01], [1.0, 1.0], [0.0, 0.0], [0.0, 0.0]],
            [[0.0, 0.0], [0.0, 0.0], [1.0, 1.0], [0.0, 0.0]],
            [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0], [1.0, 1.0]],
        ]
    }
}

/// `P(u, v) = (u, v, 0)`: the flat source patch of the LP-ADM-2K witness.
struct PlaneU0;

impl SurfacePatch for PlaneU0 {
    fn point(&self, u: f64, v: f64) -> [f64; 3] {
        [u, v, 0.0]
    }
    fn range(&self, u: Interval, v: Interval) -> [Interval; 3] {
        [u, v, [0.0, 0.0]]
    }
    fn derivative_u(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]]
    }
}

/// `Q(s, t) = (s, t, 2 (t - 1/2)^2 + 2/5)`: the LP-ADM-2K Bernstein witness
/// whose single control-hull `z` range straddles zero on the unit box while the
/// subdivision-tightened range is strictly positive.
struct ParabolaControl;

impl SurfacePatch for ParabolaControl {
    fn point(&self, s: f64, t: f64) -> [f64; 3] {
        [s, t, 2.0 * (t - 0.5) * (t - 0.5) + 0.4]
    }
    fn range(&self, s: Interval, t: Interval) -> [Interval; 3] {
        [s, t, quadratic_control_hull(t, [0.9, -0.1, 0.9])]
    }
    fn derivative_u(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _s: Interval, t: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [4.0 * t[0] - 2.0, 4.0 * t[1] - 2.0]]
    }
}

// ---------------------------------------------------------------------------
// The handoff witness: a constant interval Jacobian whose dominant minor
// (axis 0) has the dependent determinant `a - a^2` over `a in [1/5, 1/2]`
// (true `det > 0` on the open interval, but the interval determinant straddles
// zero), while the next candidate minor (axis 1) is certified with margin 1/10.
// ---------------------------------------------------------------------------

struct HandoffSystem;

const HANDOFF_A: Interval = [0.2, 0.5];

impl ContactSystem4 for HandoffSystem {
    fn residual(&self, _point: [f64; 4]) -> [f64; 3] {
        [0.0, 0.0, 0.0]
    }
    fn residual_interval(&self, _domain: &ContactBox4) -> [Interval; 3] {
        [[-1.0e-6, 1.0e-6], [-1.0e-6, 1.0e-6], [-1.0e-6, 1.0e-6]]
    }
    fn jacobian(&self, _domain: &ContactBox4) -> ContactJacobian4 {
        [
            [[0.1, 0.1], HANDOFF_A, HANDOFF_A, [0.0, 0.0]],
            [[0.0, 0.0], HANDOFF_A, [1.0, 1.0], [0.0, 0.0]],
            [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0], [1.0, 1.0]],
        ]
    }
}

fn unit4() -> ContactBox4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// A pair box from a 4-box.
fn pair_box4(box4: ContactBox4) -> PairBox {
    PairBox::new([box4[0], box4[1]], [box4[2], box4[3]])
}

/// The chart box of the linear fixture: the graph box strictly contains the
/// graph range over the marching interval.
fn chart_box() -> ContactBox4 {
    [
        [0.4, 0.6],
        [0.35, 0.65],
        [0.35, 0.65],
        [0.35, 0.65],
    ]
}

// ---------------------------------------------------------------------------
// (a) The trichotomy end to end, and the landed 2H/2I interface.
// ---------------------------------------------------------------------------

#[test]
fn trichotomy_classifies_exclude_chart_and_refuse_on_r4() {
    let system = PairSystem4 {
        p: &PlaneLin,
        q: &PlaneZero,
    };

    // Exclude: an off-curve box whose residual excludes zero.
    let excluded = [
        [0.0, 0.1],
        [0.0, 0.1],
        [0.8, 0.9],
        [0.8, 0.9],
    ];
    assert!(
        exclude4(&system, &excluded),
        "the off-curve box must be certified excluded"
    );

    // Chart: the graph box strictly contains the graph range.
    let certificate = certify_chart4(&system, [0.5, 0.5, 0.5, 0.5], chart_box())
        .expect("the transversal box must certify a 4-D chart");
    assert_eq!(certificate.marching, 0, "the dominant tangent axis is u");
    assert!(
        certificate.minor_margin > 0.0,
        "the selected 3x3 minor is certified nonsingular"
    );
    assert!(
        certificate.handoff.is_none(),
        "the dominant minor carried the certificate"
    );

    // Refuse: the tight box where the graph box equals the graph range, so the
    // strict Krawczyk containment fails; at the MIN_BOX floor it is the typed
    // `ProjectionIncomplete`.
    let tight = [
        [0.4, 0.6],
        [0.4, 0.6],
        [0.4, 0.6],
        [0.4, 0.6],
    ];
    assert!(
        certify_chart4(&system, [0.5, 0.5, 0.5, 0.5], tight).is_err(),
        "the tight box cannot certify a chart"
    );
    let coverage = projection_coverage4(
        &system,
        [0.5, 0.5, 0.5, 0.5],
        tight,
        Coverage4Config::new(1.0),
    );
    assert_eq!(coverage.counts().refused, 1, "the tight box is the refusal");
    assert_eq!(coverage.counts().chart, 0);
}

#[test]
fn charted_pair_marches_projects_and_stitches_through_the_landed_interface() {
    let leaf = pair_box4(chart_box());
    let config = MarchConfig::new(0.5, 2);
    let projection = project_candidate_pair4(
        &PlaneLin,
        &PlaneZero,
        0,
        &[leaf],
        config,
        &SeamTable::new(),
    )
    .expect("the charted pair projects through the landed interface");

    assert!(projection.chart_census.charted > 0, "the coverage must chart");
    assert!(projection.census.traces >= 1, "one marched contact trace");
    assert!(
        !projection.pair.fragments.is_empty(),
        "the boundary crossing yields a landed stitcher fragment"
    );
    assert!(projection.census.components >= 1, "a stitched component");
}

// ---------------------------------------------------------------------------
// (b) The 3x3 minor-selection rule and the recorded axis handoff.
// ---------------------------------------------------------------------------

#[test]
fn minor_selection_certifies_nonsingular_and_records_axis_handoff() {
    let (axis, margin, handoff) =
        select_marching(&HandoffSystem, &unit4()).expect("a certified minor exists");
    assert_eq!(axis, 1, "the handoff selects the certified candidate minor");
    assert!(margin > 0.0, "the selected minor has a positive margin");
    let handoff = handoff.expect("the handoff is recorded, never silent");
    assert_eq!(handoff.from, 0, "the dominant tangent axis was u");
    assert_eq!(handoff.to, 1, "the handoff moved to v");
    assert!(handoff.margin > 0.0);

    // The good fixture certifies nonsingularity without a handoff.
    let system = PairSystem4 {
        p: &PlaneLin,
        q: &PlaneZero,
    };
    let certificate =
        certify_chart4(&system, [0.5, 0.5, 0.5, 0.5], chart_box()).expect("chart");
    assert!(certificate.handoff.is_none());
    assert!(certificate.minor_margin > 0.0);
}

// ---------------------------------------------------------------------------
// (c) Overlapping-chart consistency on the shared face.
// ---------------------------------------------------------------------------

#[test]
fn adjacent_charts_agree_on_the_shared_face() {
    let system = PairSystem4 {
        p: &PlaneLin,
        q: &PlaneZero,
    };
    let left = [
        [0.4, 0.5],
        [0.35, 0.65],
        [0.35, 0.65],
        [0.35, 0.65],
    ];
    let right = [
        [0.5, 0.6],
        [0.35, 0.65],
        [0.35, 0.65],
        [0.35, 0.65],
    ];
    let a = certify_chart4(&system, [0.45, 0.5, 0.5, 0.5], left).expect("left chart");
    let b = certify_chart4(&system, [0.55, 0.5, 0.5, 0.5], right).expect("right chart");

    let agreement = charts_agree_on_face(&a, &b).expect("the boxes share the u = 1/2 face");
    assert_eq!(agreement.axis, 0);
    assert_eq!(agreement.coordinate, 0.5);
    assert!(
        agreement.overlaps.iter().all(|&overlap| overlap),
        "the certified graph intervals agree on every other axis"
    );
    assert!(consistent_on_face(&a, &b));
}

// ---------------------------------------------------------------------------
// (d) Continuation-first coverage: neighbour admission dominates rediscovery.
// ---------------------------------------------------------------------------

#[test]
fn coverage_is_continuation_first_with_rediscovery_as_the_fallback() {
    let system = MarchSystem;
    // The root's wide `u` interval makes the Krawczyk center term too wide; the
    // engine splits `u` (the longest axis) and adjacent narrow `u` boxes chart.
    let root = [
        [-20.0, 20.0],
        [0.4, 0.6],
        [0.4, 0.6],
        [0.4, 0.6],
    ];
    let coverage = projection_coverage4(&system, [0.0, 0.5, 0.5, 0.5], root, Coverage4Config::new(0.6));
    assert!(
        coverage.continuation_admissions >= 1,
        "at least one chart is admitted by neighbour continuation"
    );
    assert!(
        coverage.rediscoveries <= 2,
        "rediscovery is the fallback, not the default (got {})",
        coverage.rediscoveries
    );
    assert!(
        coverage.continuation_admissions >= coverage.rediscoveries,
        "continuation must dominate rediscovery"
    );
    assert!(coverage.counts().chart >= 2, "the segment is covered by charts");
}

// ---------------------------------------------------------------------------
// (e) The LP-ADM-2K tightened front end never reaches the 4-D chart test.
// ---------------------------------------------------------------------------

#[test]
fn tightened_front_end_excludes_before_the_chart_test() {
    let system = PairSystem4 {
        p: &PlaneU0,
        q: &ParabolaControl,
    };
    let witness = unit4();

    // The raw interval residual straddles zero (the landed control hull), so
    // the untightened chart test would have to run.
    let raw = system.residual_interval(&witness);
    assert!(
        raw.iter().any(|component| component[0] <= 0.0 && component[1] >= 0.0),
        "the raw residual straddles zero on the witness box"
    );
    // The subdivision-tightened front-end exclusion fires.
    assert!(
        system.exclude(&witness),
        "the LP-ADM-2K tightened exclusion fires on the witness box"
    );

    // The coverage over the witness box is an exclusion: no chart test result.
    let coverage = projection_coverage4(
        &system,
        [0.5, 0.5, 0.5, 0.5],
        witness,
        Coverage4Config::new(1.0),
    );
    assert_eq!(coverage.counts().excluded, 1);
    assert_eq!(coverage.counts().chart, 0);

    // The depth is the landed 2K tightening depth.
    assert_eq!(SEED_PRUNE_SUBDIVISION_DEPTH, 2);
}

// ---------------------------------------------------------------------------
// (f) Interval containment, bounded termination, typed refusal, determinism.
// ---------------------------------------------------------------------------

#[test]
fn interval_residual_and_jacobian_contain_the_point_evaluations() {
    let system = PairSystem4 {
        p: &PlaneLin,
        q: &PlaneZero,
    };
    for u in [0.35_f64, 0.5, 0.65] {
        let v = 1.0 - u;
        let point = [u, v, u, v];
        let sample_box: ContactBox4 = [
            [u - 1.0e-6, u + 1.0e-6],
            [v - 1.0e-6, v + 1.0e-6],
            [u - 1.0e-6, u + 1.0e-6],
            [v - 1.0e-6, v + 1.0e-6],
        ];
        let exact = system.residual(point);
        let residual = system.residual_interval(&sample_box);
        for component in 0..3 {
            assert!(
                residual[component][0] <= exact[component]
                    && exact[component] <= residual[component][1],
                "the interval residual must contain the point residual"
            );
        }
        // The interval Jacobian contains the point Jacobian on the sampled root.
        let jacobian = system.jacobian(&sample_box);
        let point_jacobian = system.jacobian(&[
            [u, u],
            [v, v],
            [u, u],
            [v, v],
        ]);
        for row in 0..3 {
            for col in 0..4 {
                assert!(
                    jacobian[row][col][0] <= point_jacobian[row][col][0]
                        && point_jacobian[row][col][1] <= jacobian[row][col][1],
                    "the interval Jacobian must contain the point Jacobian"
                );
            }
        }
    }
}

#[test]
fn projection_is_bounded_typed_and_deterministic() {
    let system = PairSystem4 {
        p: &PlaneLin,
        q: &PlaneZero,
    };
    // A tiny node budget bounds the work; the coverage is still total here.
    let bounded = projection_coverage4(
        &system,
        [0.5, 0.5, 0.5, 0.5],
        unit4(),
        Coverage4Config::with_budget(0.5, 4),
    );
    assert!(
        bounded.leaves.len() <= 4,
        "the node budget bounds the terminal count"
    );

    // The witness pair refuses typed `ProjectionIncomplete` only when the front
    // end cannot exclude; here it excludes, so use a genuinely chart-failing
    // box at the floor to observe the typed refusal.
    let tight = [
        [0.4, 0.6],
        [0.4, 0.6],
        [0.4, 0.6],
        [0.4, 0.6],
    ];
    let refused = projection_coverage4(
        &system,
        [0.5, 0.5, 0.5, 0.5],
        tight,
        Coverage4Config::new(1.0),
    );
    let refusal = refused.refusal().expect("the tight box refuses typed");
    assert_eq!(refusal.code(), "projection_incomplete");

    // Determinism: identical input gives identical coverage and projection.
    let leaf = pair_box4(chart_box());
    let config = MarchConfig::new(0.5, 2);
    let first = project_candidate_pair4(
        &PlaneLin,
        &PlaneZero,
        7,
        &[leaf],
        config,
        &SeamTable::new(),
    )
    .expect("deterministic projection");
    let second = project_candidate_pair4(
        &PlaneLin,
        &PlaneZero,
        7,
        &[leaf],
        config,
        &SeamTable::new(),
    )
    .expect("deterministic projection");
    assert_eq!(first.seed, second.seed);
    assert_eq!(first.chart_census, second.chart_census);
    assert_eq!(first.census, second.census);
    assert_eq!(first.pair.fragments, second.pair.fragments);
}
