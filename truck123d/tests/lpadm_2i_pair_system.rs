//! LP-ADM-2I-PAIR-CONTACT-SYSTEM required suite — the certified `R^4` pair
//! contact system and its reduction to the landed chart machinery.
//!
//! The atlas Wave-4 leaves (`margin`, `chart_inclusion`, `chart_exclusion`,
//! `cover`, `coverage`, `arrangement`), the LP-ADM-2H `trace_march` leaf, and
//! the new `pair_system` leaf are compiled here directly with `#[path]` and
//! re-exported under an `atlas` module, so the modules' `crate::atlas::...`
//! paths resolve exactly as they do in the crate once `atlas/mod.rs` declares
//! them (the CT-404 / LP-ADM-1A / 2B / 2C / 2H precedent). The real
//! `refusal.rs` re-exports a `bd_bridge` type this suite does not compile, so
//! the frozen vocabulary is stood in minimally.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `transversal_pair_reduces_certifies_covers_marches_and_stitches` — a
//!     synthetic transversal patch pair reduces through the scalar elimination,
//!     certifies a seed, covers, marches, and stitches end to end through the
//!     LANDED 2H interface.
//! (b) `reduced_residual_and_jacobian_contain_the_point_evaluations` — the
//!     reduced system's interval evaluations contain the point evaluations on
//!     sampled roots.
//! (c) `elimination_partial_containing_zero_is_skipped_or_refused` — the
//!     canonical first admissible component is chosen; an all-zero partial
//!     refuses typed.
//! (d) `pair_without_a_certified_seed_refuses_seed_unavailable` — no
//!     approximate seed is ever consumed.
//! (e) `pair_projection_is_deterministic_across_repeated_runs` — identical
//!     input gives identical projection, fragments, census, and fingerprint.

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/margin.rs"]
pub mod atlas_margin;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/chart_exclusion.rs"]
pub mod atlas_chart_exclusion;

#[path = "../src/atlas/cover.rs"]
pub mod atlas_cover;

#[path = "../src/atlas/coverage.rs"]
pub mod atlas_coverage;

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
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_cover as cover;
    pub use crate::atlas_coverage as coverage;
    pub use crate::atlas_margin as margin;
    pub use crate::atlas_pair_system as pair_system;
    pub use crate::atlas_trace_march as trace_march;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the arrangement, contract, and margin leaves pull in.
    /// The names mirror the frozen spec section 26 slugs.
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

use atlas::chart_inclusion::{ContactBox, Interval};
use atlas::pair_system::{
    PairBox, PairRefusal, SurfacePatch, certify_seed, project_candidate_pair, reduce_pair,
};
use atlas::trace_march::{MarchConfig, SeamTable};

// ---------------------------------------------------------------------------
// Fixtures. `G(u,v,s,t) = P(u,v) - Q(s,t)`.
// ---------------------------------------------------------------------------

/// `P(u, v) = (0.01 u, v, 0)`: a shallow source rectangle (the small `u`
/// dependence keeps the reduced graph coordinate strictly interior, so the
/// chart Krawczyk certificate holds at the root).
struct PlaneZ;

impl SurfacePatch for PlaneZ {
    fn point(&self, u: f64, v: f64) -> [f64; 3] {
        [0.01 * u, v, 0.0]
    }
    fn range(&self, u: Interval, v: Interval) -> [Interval; 3] {
        [[0.01 * u[0], 0.01 * u[1]], v, [0.0, 0.0]]
    }
    fn derivative_u(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[0.01, 0.01], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]]
    }
}

/// `Q(s, t) = (0.5 - s, 0.3, t - 0.5)`: the contact curve is `s = 0.5 - 0.01 u`,
/// `v = 0.3`, `t = 0.5` — a transversal line whose source-plane projection is
/// the full-width segment `v = 0.3`, `u in [0, 1]`.
struct PlaneYT;

impl SurfacePatch for PlaneYT {
    fn point(&self, s: f64, t: f64) -> [f64; 3] {
        [0.5 - s, 0.3, t - 0.5]
    }
    fn range(&self, s: Interval, t: Interval) -> [Interval; 3] {
        [
            [0.5 - s[1], 0.5 - s[0]],
            [0.3, 0.3],
            [t[0] - 0.5, t[1] - 0.5],
        ]
    }
    fn derivative_u(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[-1.0, -1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [0.0, 0.0], [1.0, 1.0]]
    }
}

/// `Q(s, t) = (s, t, 1)`: parallel planes with no intersection. The canonical
/// first `t`-partial excluding zero is component 1, but the reduced system has
/// no root, so no seed can be certified.
struct PlaneParallel;

impl SurfacePatch for PlaneParallel {
    fn point(&self, s: f64, t: f64) -> [f64; 3] {
        [s, t, 1.0]
    }
    fn range(&self, s: Interval, t: Interval) -> [Interval; 3] {
        [s, t, [1.0, 1.0]]
    }
    fn derivative_u(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]]
    }
}

/// `Q(s, t) = (s, 0, 0)`: independent of `t`, so every `dG_e/dt` contains
/// zero and the elimination refuses.
struct PlaneNoT;

impl SurfacePatch for PlaneNoT {
    fn point(&self, s: f64, _t: f64) -> [f64; 3] {
        [s, 0.0, 0.0]
    }
    fn range(&self, s: Interval, _t: Interval) -> [Interval; 3] {
        [s, [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_u(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]]
    }
}

/// A marching configuration at a tight MIN_BOX floor.
fn config() -> MarchConfig {
    MarchConfig::new(1.0e-3, 2)
}

/// The canonical candidate leaf box around the certified root of the
/// [`PlaneZ`] / [`PlaneYT`] pair: `u` near zero, `v` around `0.3`, `s` around
/// `0.5`, `t` around `0.5`.
fn contact_candidate() -> PairBox {
    PairBox::new([[0.0, 0.1], [0.2, 0.4]], [[0.45, 0.55], [0.4, 0.6]])
}

// ---------------------------------------------------------------------------
// (a) A transversal pair reduces, certifies, covers, marches, and stitches.
// ---------------------------------------------------------------------------

#[test]
fn transversal_pair_reduces_certifies_covers_marches_and_stitches() {
    let seams = SeamTable::new();
    let candidates = [contact_candidate()];
    let projection = project_candidate_pair(
        &PlaneZ,
        &PlaneYT,
        PairBox::unit(),
        &candidates,
        config(),
        &seams,
    )
    .expect("the transversal pair reduces and projects");

    // The canonical first admissible elimination is component 2 (only
    // `dG_2/dt` excludes zero).
    assert_eq!(projection.elimination, 2);

    // The landed coverage charted the curve with no refusal leaf.
    assert!(projection.census.charted > 0, "the cover must chart");
    assert_eq!(projection.census.refused, 0, "no refusal leaf");
    assert_eq!(projection.census.junction, 0, "no junction on a line");
    assert_eq!(projection.census.traces, 1, "one connected contact trace");

    // The landed SSI produced a real geometric fragment and the stitcher a
    // component, exactly as 2H consumes the landed `ContactSystem`.
    assert!(
        !projection.pair.fragments.is_empty(),
        "a boundary crossing must yield a stitcher fragment"
    );
    assert!(
        projection.census.components >= 1,
        "at least one stitched component"
    );
    assert_eq!(projection.census.components, 1);
}

// ---------------------------------------------------------------------------
// (b) Interval evaluations contain the point evaluations on sampled roots.
// ---------------------------------------------------------------------------

#[test]
fn reduced_residual_and_jacobian_contain_the_point_evaluations() {
    let reduced = reduce_pair(&PlaneZ, &PlaneYT, PairBox::unit()).expect("the pair reduces");
    assert_eq!(reduced.elimination(), 2);
    assert_eq!(reduced.reduced_axes(), [0, 1]);

    // The reduced system's zero set: v = 0.3, s = 0.5 - 0.01 u, t = 0.5.
    for u in [0.2_f64, 0.5, 0.8] {
        let point = [u, 0.3, 0.5 - 0.01 * u];
        let residual = atlas::chart_inclusion::ContactSystem::residual(&reduced, point);
        assert!(
            residual[0].abs() < 1.0e-12 && residual[1].abs() < 1.0e-12,
            "the sampled root must be a root: {residual:?}"
        );

        let s = 0.5 - 0.01 * u;
        let domain: ContactBox = [[u - 0.05, u + 0.05], [0.25, 0.35], [s - 0.05, s + 0.05]];
        let residual_interval =
            atlas::chart_inclusion::ContactSystem::residual_interval(&reduced, &domain);
        for (axis, value) in residual.iter().enumerate() {
            assert!(
                residual_interval[axis][0] <= *value && *value <= residual_interval[axis][1],
                "the interval residual must contain the point residual"
            );
        }

        // The analytic point Jacobian of F = (0.01 u + s - 0.5, v - 0.3) is
        // [[0.01, 0, 1], [0, 1, 0]].
        let point_jacobian = [[0.01, 0.0, 1.0], [0.0, 1.0, 0.0]];
        let jacobian = atlas::chart_inclusion::ContactSystem::jacobian(&reduced, &domain);
        for row in 0..2 {
            for col in 0..3 {
                let value = point_jacobian[row][col];
                assert!(
                    jacobian[row][col][0] <= value && value <= jacobian[row][col][1],
                    "the interval Jacobian must contain the point Jacobian at ({row}, {col})"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// (c) The canonical elimination order and the all-refused propagation.
// ---------------------------------------------------------------------------

#[test]
fn elimination_partial_containing_zero_is_skipped_or_refused() {
    // Components 0 and 1 have a zero `t`-partial; the canonical next admissible
    // component 2 is selected.
    let reduced = reduce_pair(&PlaneZ, &PlaneYT, PairBox::unit()).expect("the pair reduces");
    assert_eq!(reduced.elimination(), 2);

    // Every component's `t`-partial contains zero: the derivation does not
    // apply and the reduction refuses typed.
    assert_eq!(
        reduce_pair(&PlaneZ, &PlaneNoT, PairBox::unit()).err(),
        Some(PairRefusal::NoElimination)
    );
    assert_eq!(PairRefusal::NoElimination.code(), "no_elimination");
}

// ---------------------------------------------------------------------------
// (d) A pair with no certifiable seed refuses typed.
// ---------------------------------------------------------------------------

#[test]
fn pair_without_a_certified_seed_refuses_seed_unavailable() {
    // The parallel planes reduce (component 1 is admissible) but the reduced
    // system `(u - s, -1)` has no root, so no Krawczyk certificate exists.
    let reduced = reduce_pair(&PlaneZ, &PlaneParallel, PairBox::unit()).expect("the pair reduces");
    assert_eq!(reduced.elimination(), 1);
    let candidate = PairBox::new([[0.0, 0.1], [0.2, 0.4]], [[0.0, 0.1], [0.2, 0.4]]);
    let seed_box: ContactBox = [candidate.p[0], candidate.p[1], candidate.q[0]];
    assert!(
        certify_seed(&reduced, seed_box).is_none(),
        "no root exists, so no seed may be certified"
    );

    let refusal = project_candidate_pair(
        &PlaneZ,
        &PlaneParallel,
        PairBox::unit(),
        &[candidate],
        config(),
        &SeamTable::new(),
    )
    .expect_err("a pair with no certified seed must refuse");
    assert_eq!(refusal, PairRefusal::SeedUnavailable);
    assert_eq!(refusal.code(), "seed_unavailable");
}

// ---------------------------------------------------------------------------
// (e) Determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn pair_projection_is_deterministic_across_repeated_runs() {
    let candidates = [contact_candidate()];
    let first = project_candidate_pair(
        &PlaneZ,
        &PlaneYT,
        PairBox::unit(),
        &candidates,
        config(),
        &SeamTable::new(),
    )
    .expect("the pair projects");
    let second = project_candidate_pair(
        &PlaneZ,
        &PlaneYT,
        PairBox::unit(),
        &candidates,
        config(),
        &SeamTable::new(),
    )
    .expect("the pair projects");

    assert_eq!(first.seed, second.seed);
    assert_eq!(first.elimination, second.elimination);
    assert_eq!(first.pair.fragments, second.pair.fragments);
    assert_eq!(first.pair.traces, second.pair.traces);
    assert_eq!(first.census.charted, second.census.charted);
    assert_eq!(first.census.excluded, second.census.excluded);
    assert_eq!(first.census.junction, second.census.junction);
    assert_eq!(first.census.refused, second.census.refused);
    assert_eq!(first.census.traces, second.census.traces);
    assert_eq!(first.census.fragments, second.census.fragments);
    assert_eq!(first.census.components, second.census.components);
    assert_eq!(first.census.closed_loops, second.census.closed_loops);
    assert_eq!(first.census.fingerprint, second.census.fingerprint);
}
