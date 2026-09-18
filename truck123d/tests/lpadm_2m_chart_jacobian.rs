//! LP-ADM-2M-CHART-JACOBIAN required suite — subdivision-tightened Jacobian
//! enclosures and the graduated MIN_BOX floor.
//!
//! LP-ADM-2L landed the `R^4` chart machinery and recorded the honest stop:
//! the front end fires (`excluded=127,377`) but the chart certificate never
//! closes on production spline carriers (`charted=0` at `MIN_BOX=1e-2`). The
//! obstruction is the ENCLOSURE, not the search: a control-hull Jacobian
//! enclosure over a box of diameter `h` overestimates the true derivative range
//! so severely that `|I - R D_yG(B)^[]| >= 1` at `h = 1e-2`.
//!
//! LP-ADM-2M applies the LP-ADM-2K cure one level up: the chart Jacobian
//! `D_yG(B)^[]` is computed from SUBDIVIDED forms (canonical widest-axis
//! subdivision of the parameter boxes, the union of the landed derivative
//! enclosure at the leaves), so the contraction factor drops below one as the
//! box shrinks. The terminal floor becomes a per-depth graduated schedule so
//! the coverage subdivides deeper only where the tightened Krawczyk is close to
//! closing; a box that bottoms out refuses typed, counted in the census.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `tightened_jacobian_contains_the_point_derivative_and_is_strictly_tighter`
//!     — the tightened Jacobian contains the point derivative on sampled roots
//!     and is strictly tighter than the control-hull enclosure on subdivided
//!     boxes.
//! (b) `tightened_certificate_closes_where_the_control_hull_failed` — a
//!     synthetic transversal pair certifies a chart at a recorded box size
//!     where the pre-2M (depth-zero) certificate failed at the same box size.
//! (c) `chart_chain_marches_projects_and_stitches_through_the_landed_interface`
//!     — the full chain seed -> chart4 -> coverage4 -> march -> project ->
//!     stitched fragments.
//! (d) `graduated_floor_exhaustion_refuses_typed_with_counters` — a near-miss
//!     box graduates and refuses typed at the deepest floor, bounded work.
//! (e) `tightened_chart_and_graduated_coverage_are_deterministic` — identical
//!     input gives identical charts, census, and fragments.
//!
//! The atlas leaves are compiled with `#[path]` and re-exported under an
//! `atlas` module exactly as the LP-ADM-2B/2C/2H/2I/2J/2K/2L suites do.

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
    pub use crate::atlas_chart_exclusion as chart_exclusion;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_chart4 as chart4;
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

use atlas::chart_inclusion::Interval;
use atlas::chart4::{
    CHART_JACOBIAN_SUBDIVISION_DEPTH, ContactBox4, ContactJacobian4, ContactSystem4,
    certify_chart4, certify_chart4_with_depth,
};
use atlas::contract::{next_down, next_up};
use atlas::coverage4::{
    Coverage4Config, PairSystem4, project_candidate_pair4, projection_coverage4,
};
use atlas::pair_system::{PairBox, SurfacePatch};
use atlas::trace_march::{MarchConfig, SeamTable};

// ---------------------------------------------------------------------------
// Interval helpers for the Bernstein control-hull fixtures.
// ---------------------------------------------------------------------------

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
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

/// The interval-Bernstein (control-hull) enclosure of a quadratic
/// `c0 (1-t)^2 + 2 c1 t (1-t) + c2 t^2` over `t`. It contracts as `t` shrinks —
/// the property the subdivision tightening exploits.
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

/// The Bernstein control coefficients of `3 (v - 1/2)^2` (the derivative of
/// `(v - 1/2)^3`).
const QUAD_HALF3: [f64; 3] = [0.75, -0.75, 0.75];

/// The coefficient of `(v - 1/2)^3` in the witness patch (derivative coefficient
/// `5` in `v`). Both derivative coefficients are chosen so the landed
/// control-hull minor determinants straddle zero while the tightened ones are
/// strictly positive, and so the tightened dominant tangent axis is `u`.
const WITNESS_CUBE_V: f64 = 5.0 / 3.0;

/// The coefficient of `(u - 1/2)^3` in the witness patch (derivative coefficient
/// `8` in `u`).
const WITNESS_CUBE_U: f64 = 8.0 / 3.0;

// ---------------------------------------------------------------------------
// Fixtures. `G(u,v,s,t) = P(u,v) - Q(s,t)`.
// ---------------------------------------------------------------------------

/// `P(u,v) = (u, v, u+v-1 + (v-1/2)^3 + (8/3)(u-1/2)^3)`: the source patch of
/// the tightened-Jacobian witness. Both `P_u` and `P_v` are quadratic in one
/// parameter, so their landed interval-Bernstein (control-hull) enclosures over
/// the chart box straddle zero although the true derivative ranges are strictly
/// positive. The contact curve `s = u`, `t = v`, `u+v-1 + ... = 0` is a
/// transversal line through the chart box.
struct WitnessPatch;

impl SurfacePatch for WitnessPatch {
    fn point(&self, u: f64, v: f64) -> [f64; 3] {
        let dz = WITNESS_CUBE_V * (v - 0.5).powi(3) + WITNESS_CUBE_U * (u - 0.5).powi(3);
        [u, v, u + v - 1.0 + dz]
    }

    fn range(&self, u: Interval, v: Interval) -> [Interval; 3] {
        // `P_z = f(u) + g(v)` with `f` and `g` strictly increasing (their
        // derivatives are `1 + 3 C (t-1/2)^2 > 0`), so the coordinate range is
        // exact at the box corners — the tight center term the certificate
        // needs. The derivative enclosure stays the loose control hull, which
        // is what the Jacobian tightening contracts.
        let f = |t: f64| (t - 0.5) + WITNESS_CUBE_U * (t - 0.5).powi(3);
        let g = |t: f64| (t - 0.5) + WITNESS_CUBE_V * (t - 0.5).powi(3);
        [u, v, [f(u[0]) + g(v[0]), f(u[1]) + g(v[1])]]
    }

    fn derivative_u(&self, u: Interval, _v: Interval) -> [Interval; 3] {
        let dz = iv_add(
            [1.0, 1.0],
            iv_scale(quadratic_control_hull(u, QUAD_HALF3), WITNESS_CUBE_U),
        );
        [[1.0, 1.0], [0.0, 0.0], dz]
    }

    fn derivative_v(&self, _u: Interval, v: Interval) -> [Interval; 3] {
        let dz = iv_add(
            [1.0, 1.0],
            iv_scale(quadratic_control_hull(v, QUAD_HALF3), WITNESS_CUBE_V),
        );
        [[0.0, 0.0], [1.0, 1.0], dz]
    }
}

/// `P(u,v) = (u, v, u+v-1)`: the linear source patch of the end-to-end chain
/// (a constant Jacobian, so the chain test is independent of the tightening).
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

/// `Q(s,t) = (s, t, 0)`: the flat other patch of the witness and chain pairs.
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

/// The chart box of the tightened witness: marching `u in [0.4, 0.6]`, graph
/// `v, s, t in [0.35, 0.65]`. At this box size the pre-2M control-hull
/// certificate fails (every 3x3 minor determinant straddles zero) while the
/// tightened certificate closes.
fn witness_chart_box() -> ContactBox4 {
    [[0.4, 0.6], [0.35, 0.65], [0.35, 0.65], [0.35, 0.65]]
}

/// A near-miss system: a constant small residual whose Krawczyk image always
/// equals the graph box, so no chart ever closes, but the contraction ratio
/// stays at one — the graduated gate's "close to closing" case. The Jacobian is
/// the constant identity on the graph axes.
struct NearMissSystem;

impl ContactSystem4 for NearMissSystem {
    fn residual(&self, _point: [f64; 4]) -> [f64; 3] {
        [0.0, 0.0, 0.0]
    }
    fn residual_interval(&self, _domain: &ContactBox4) -> [Interval; 3] {
        [[-1.0e-3, 1.0e-3], [-1.0e-3, 1.0e-3], [-1.0e-3, 1.0e-3]]
    }
    fn jacobian(&self, _domain: &ContactBox4) -> ContactJacobian4 {
        [
            [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0], [0.0, 0.0]],
            [[0.0, 0.0], [0.0, 0.0], [1.0, 1.0], [0.0, 0.0]],
            [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0], [1.0, 1.0]],
        ]
    }
}

/// The tight near-miss root: the graph box is exactly the Krawczyk image, so
/// the strict containment fails at every depth and the graduated schedule
/// exhausts.
fn near_miss_root() -> ContactBox4 {
    [[0.4, 0.6], [0.499, 0.501], [0.499, 0.501], [0.499, 0.501]]
}

// ---------------------------------------------------------------------------
// (a) The tightened Jacobian: containment and strict tightening.
// ---------------------------------------------------------------------------

#[test]
fn tightened_jacobian_contains_the_point_derivative_and_is_strictly_tighter() {
    let system = PairSystem4 {
        p: &WitnessPatch,
        q: &PlaneZero,
    };
    let domain = witness_chart_box();

    let control_hull = system.jacobian(&domain);
    let tightened = system.jacobian_tightened(&domain, CHART_JACOBIAN_SUBDIVISION_DEPTH);

    // Containment of the point derivative on sampled roots of the contact curve
    // `s = u`, `t = v`, `u + v - 1 + (v-1/2)^3 + (8/3)(u-1/2)^3 = 0`.
    for u in [0.42_f64, 0.5, 0.58] {
        // Solve the z equation for v by a deterministic point Newton polish.
        let mut v = 0.5_f64;
        for _ in 0..64 {
            let f = (u - 0.5) + (v - 0.5) + (v - 0.5).powi(3) + WITNESS_CUBE_U * (u - 0.5).powi(3);
            let df = 1.0 + 3.0 * (v - 0.5).powi(2);
            v -= f / df;
        }
        let point = [u, v, u, v];
        let point_jacobian = system.jacobian(&[
            [point[0], point[0]],
            [point[1], point[1]],
            [point[2], point[2]],
            [point[3], point[3]],
        ]);
        for row in 0..3 {
            for col in 0..4 {
                assert!(
                    tightened[row][col][0] <= point_jacobian[row][col][0]
                        && point_jacobian[row][col][1] <= tightened[row][col][1],
                    "the tightened Jacobian [{row}][{col}] must contain the point derivative"
                );
            }
        }
    }

    // The tightened enclosure is inside the landed control hull.
    for row in 0..3 {
        for col in 0..4 {
            assert!(
                tightened[row][col][0] >= control_hull[row][col][0]
                    && tightened[row][col][1] <= control_hull[row][col][1],
                "the tightened Jacobian [{row}][{col}] must be enclosed by the control hull"
            );
        }
    }

    // Strictly tighter in the curved `z` channel: `P_u.z` and `P_v.z` both
    // contract under subdivision.
    for col in [0usize, 1] {
        let hull_width = control_hull[2][col][1] - control_hull[2][col][0];
        let tight_width = tightened[2][col][1] - tightened[2][col][0];
        assert!(
            tight_width < hull_width,
            "the tightened z-derivative width {tight_width} must be below the control-hull width {hull_width}"
        );
    }

    // At depth zero the tightening is a no-op (the landed enclosure).
    assert_eq!(system.jacobian_tightened(&domain, 0), control_hull);
    assert_eq!(CHART_JACOBIAN_SUBDIVISION_DEPTH, 4);
}

// ---------------------------------------------------------------------------
// (b) The tightened certificate closes where the pre-2M one failed.
// ---------------------------------------------------------------------------

#[test]
fn tightened_certificate_closes_where_the_control_hull_failed() {
    let system = PairSystem4 {
        p: &WitnessPatch,
        q: &PlaneZero,
    };
    let domain = witness_chart_box();
    let seed = [0.5, 0.5, 0.5, 0.5];

    // The pre-2M certificate (depth zero, the landed control-hull enclosure)
    // fails at this box size: every candidate minor determinant straddles zero.
    assert!(
        certify_chart4_with_depth(&system, seed, domain, 0).is_err(),
        "the pre-2M control-hull certificate must fail at the recorded box size"
    );

    // The tightened certificate closes at the same box size.
    let certificate = certify_chart4(&system, seed, domain)
        .expect("the tightened certificate must close at the recorded box size");
    assert_eq!(certificate.marching, 0, "the dominant tangent axis is u");
    assert!(
        certificate.minor_margin > 0.0,
        "the selected tightened minor is certified nonsingular"
    );
    assert!(
        certificate.handoff.is_none(),
        "the dominant minor carried the tightened certificate"
    );
    assert!(
        certificate.containment_ratio() < 1.0,
        "the Krawczyk image is strictly inside the graph box"
    );
    assert_eq!(CHART_JACOBIAN_SUBDIVISION_DEPTH, 4);
}

// ---------------------------------------------------------------------------
// (c) The full chain through the landed 2H/2I interface.
// ---------------------------------------------------------------------------

#[test]
fn chart_chain_marches_projects_and_stitches_through_the_landed_interface() {
    let chart = witness_chart_box();
    let leaf = PairBox::new([chart[0], chart[1]], [chart[2], chart[3]]);
    let config = MarchConfig::new(0.5, 2);
    let projection =
        project_candidate_pair4(&PlaneLin, &PlaneZero, 0, &[leaf], config, &SeamTable::new())
            .expect("the tightened charted pair projects through the landed interface");

    assert!(
        projection.chart_census.charted > 0,
        "the graduated coverage must chart"
    );
    assert!(projection.census.traces >= 1, "one marched contact trace");
    assert!(
        !projection.pair.fragments.is_empty(),
        "the boundary crossing yields a landed stitcher fragment"
    );
    assert!(projection.census.components >= 1, "a stitched component");
    assert_eq!(
        projection.chart_census.graduated_refusals, 0,
        "the witness charts without a graduated refusal"
    );
}

// ---------------------------------------------------------------------------
// (d) Graduated-floor exhaustion refuses typed with counters.
// ---------------------------------------------------------------------------

#[test]
fn graduated_floor_exhaustion_refuses_typed_with_counters() {
    let system = NearMissSystem;
    let config = Coverage4Config {
        min_width: 0.5,
        max_nodes: 4096,
        max_depth: 3,
        floor_ratio: 0.5,
    };
    let coverage = projection_coverage4(&system, [0.5, 0.5, 0.5, 0.5], near_miss_root(), config);

    // Bounded work: the graduated tree has at most 2^(max_depth+1) nodes.
    assert!(
        coverage.leaves.len() <= 1 << (config.max_depth + 1),
        "the graduated tree is bounded"
    );
    assert_eq!(
        coverage.counts().chart,
        0,
        "no chart closes on the near miss"
    );
    assert!(
        coverage.counts().refused > 0,
        "the exhausted floor refuses typed"
    );
    assert!(
        coverage.max_depth == config.max_depth,
        "the schedule is exhausted at the deepest floor"
    );
    assert!(coverage.graduated > 0, "the near miss graduated");
    assert!(
        coverage.graduated_refusals > 0,
        "the graduated boxes bottom out and are counted"
    );

    let refusal = coverage.refusal().expect("the coverage refuses typed");
    assert_eq!(refusal.code(), "projection_incomplete");

    // The base single-floor configuration refuses immediately with no
    // graduation (the landed behaviour is unchanged).
    let landed = projection_coverage4(
        &system,
        [0.5, 0.5, 0.5, 0.5],
        near_miss_root(),
        Coverage4Config::new(0.5),
    );
    assert_eq!(landed.graduated, 0);
    assert_eq!(landed.max_depth, 0);
    assert_eq!(landed.counts().refused, 1);
}

// ---------------------------------------------------------------------------
// (e) Determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn tightened_chart_and_graduated_coverage_are_deterministic() {
    let system = PairSystem4 {
        p: &WitnessPatch,
        q: &PlaneZero,
    };
    let domain = witness_chart_box();
    let seed = [0.5, 0.5, 0.5, 0.5];

    let first = certify_chart4(&system, seed, domain).expect("deterministic chart");
    let second = certify_chart4(&system, seed, domain).expect("deterministic chart");
    assert_eq!(first, second);

    let coverage_config = Coverage4Config::graduated(0.5);
    let first_coverage = projection_coverage4(&system, seed, witness_chart_box(), coverage_config);
    let second_coverage = projection_coverage4(&system, seed, witness_chart_box(), coverage_config);
    assert_eq!(first_coverage.leaves, second_coverage.leaves);
    assert_eq!(first_coverage.max_depth, second_coverage.max_depth);
    assert_eq!(first_coverage.graduated, second_coverage.graduated);

    let leaf = PairBox::new([domain[0], domain[1]], [domain[2], domain[3]]);
    let config = MarchConfig::new(0.5, 2);
    let first_projection =
        project_candidate_pair4(&PlaneLin, &PlaneZero, 7, &[leaf], config, &SeamTable::new())
            .expect("deterministic projection");
    let second_projection =
        project_candidate_pair4(&PlaneLin, &PlaneZero, 7, &[leaf], config, &SeamTable::new())
            .expect("deterministic projection");
    assert_eq!(first_projection.seed, second_projection.seed);
    assert_eq!(
        first_projection.chart_census,
        second_projection.chart_census
    );
    assert_eq!(first_projection.census, second_projection.census);
    assert_eq!(
        first_projection.pair.fragments,
        second_projection.pair.fragments
    );
}
