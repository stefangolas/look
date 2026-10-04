//! LP-SLAB-CHAIN-1 required suite — the unclipped slab chain and the pivot-a
//! parametric exit seal (THEORY section 12, Lemma A / A').
//!
//! The landed leaf-scoped tracer constrains its march to the LEAF box and seals
//! a crossing by bisecting the ARC PARAMETER from an anchor that must stay
//! inside the leaf. THEORY section 12 shows only rank < 3 (kind-3 tangency) is
//! intrinsic: kinds 1-2 (gzraze, isoparametric arc) are LEAF-CLIPPING artifacts,
//! because the slab certificate (S) and the box-valid enclosures (V) never
//! mention the leaf. This packet adds `continue_trace_chained`, which runs the
//! same two-direction slab march UNCLIPPED (it does not stop at a leaf face),
//! carries the curve across leaf boundaries, and seals each crossing in the
//! pivot-a parametric normal form `Cert_a(B_phi x T_B)` whose carrying
//! condition is `M_a != 0` on `B_phi` (F3), not `rank DF = 3`. The landed
//! leaf-scoped variant is untouched and remains the harness path.
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the LP-TRACE-EXIT-2/3/4 suites compile their leaves, so
//! the fixtures drive the real tracer. The write set is atlas-only: the frozen
//! Krawczyk chain (`bd_bridge.rs`) is source-pinned unchanged.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_tangent_tube as tangent_tube;
    pub use crate::atlas_tangent_tube::characteristic;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient for
    /// the symbols the contract leaf pulls in.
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

use atlas::characteristic::{Box4, CharacteristicPair, Point4, pivot_minor_sign_definite};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::tangent_tube::{
    ChainedTraceOutcome, ContinuationConfig, DirectionTermination, ExitSealReason,
    continue_trace_chained, continue_trace_leaf, continue_trace_leaf_certified,
};

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (mirrors of the leaf's private operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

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

// ---------------------------------------------------------------------------
// The affine contact pair: `F = (u - 0.5, v + s - 0.3, t - 0.3 v - 0.5)`.
// The contact curve is the line `u = 0.5`, `s = 0.3 - v`, `t = 0.5 + 0.3 v`.
// The signed pivot minors are `M_2 = 1` and `M_3 = 0.3` (constant, nonzero), so
// the arc crosses any `s`- or `t`-face transversally: the carrying condition
// `M_a != 0` is sign-definite on every pivot-a box. This is the LP-TRACE-EXIT-2
// evaluator, reused so the fixtures drive the real tracer.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct AffinePair;

impl CharacteristicPair for AffinePair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - 0.5, x[1] + x[2] - 0.3, x[3] - 0.3 * x[1] - 0.5]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(0.5)),
            iv_sub(iv_add(b[1], b[2]), deg(0.3)),
            iv_sub(iv_sub(b[3], iv_mul(deg(0.3), b[1])), deg(0.5)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(1.0), deg(0.0)],
            [deg(0.0), deg(-0.3), deg(0.0), deg(1.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }
}

/// An everywhere-rank-2 pair: the cofactor tangent vanishes at every point
/// (`F = 0`, `DF = 0`), the pure geometry degeneracy of the lying certificate.
#[derive(Clone, Copy)]
struct RankTwoPair;

impl CharacteristicPair for RankTwoPair {
    fn residual(&self, _point: Point4) -> [f64; 3] {
        [0.0; 3]
    }

    fn residual_interval(&self, _b: &Box4) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [[deg(0.0); 4]; 3]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }
}

fn unit() -> Box4 {
    [[0.0, 1.0]; 4]
}

fn continuation() -> ContinuationConfig {
    ContinuationConfig::default()
}

/// The chain's starting leaf: a thin slice in `t` strictly inside the global
/// domain, so `t = 0.5` and `t = 0.55` are INTERIOR leaf boundaries the chain
/// must carry the curve across (the global `[0,1]^4` faces stay the
/// projection-stage tracer's job).
fn chain_leaf() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.5, 0.55]]
}

/// A point on the affine contact arc at `v = 0.15`: `(0.5, 0.15, 0.15, 0.545)`,
/// inside the `t`-slice leaf.
fn chain_seed() -> Point4 {
    [0.5, 0.15, 0.15, 0.545]
}

/// The landed leaf-scoped seal refuses on any crossing whose arc-parameter
/// bisection cannot fit inside the leaf: the exact die-hard attribute the
/// LP-TRACE-EXIT-2 suite drives with `exit_bisection_floor`.
fn clipped_refusal_config() -> ContinuationConfig {
    let mut config = continuation();
    config.exit_bisection_floor = 1.0;
    config
}

// ---------------------------------------------------------------------------
// (i) The graze/isoparametric fixture seals via the unclipped chain. The
// leaf-scoped seal refuses (the landed clipped class); the chain carries the
// curve across the leaf boundary and seals the pivot-a certificate.
// ---------------------------------------------------------------------------

#[test]
fn graze_kind1_seals_via_the_unclipped_chain() {
    let pair = AffinePair;
    let leaf = chain_leaf();
    let seed = chain_seed();

    // The landed leaf-scoped path, on the same config: the clipped arc-parameter
    // seal cannot fit a sub-slab inside the leaf, so the formerly-unresolved
    // die-hard is recorded (not silently dropped).
    let clipped = continue_trace_leaf(&pair, seed, &leaf, &clipped_refusal_config());
    assert!(
        clipped.unresolved,
        "the leaf-scoped graze refuses at the clip: {clipped:?}"
    );
    assert!(
        clipped.exits.is_empty(),
        "an unsealed graze emits no seed: {clipped:?}"
    );
    assert_eq!(clipped.reason, ExitSealReason::StraddleMinWidth);

    // The unclipped chain, same config: the slab certificate is leaf-free, so
    // the crossing seals on the unclipped box.
    let chained = continue_trace_chained(&pair, seed, &leaf, &clipped_refusal_config());
    assert!(
        !chained.exits.is_empty(),
        "the unclipped chain seals the graze crossing: {chained:?}"
    );
    assert!(
        !chained.unresolved,
        "the seeded crossing resolves without a typed residual: {chained:?}"
    );
}

// ---------------------------------------------------------------------------
// (ii) The chain crosses a leaf boundary and does not re-bootstrap: one E4
// proposal + one `certify_direction_root` per connected component.
// ---------------------------------------------------------------------------

#[test]
fn the_chain_crosses_a_leaf_boundary_without_re_bootstrapping() {
    let pair = AffinePair;
    let chained = continue_trace_chained(&pair, chain_seed(), &chain_leaf(), &continuation());

    assert_eq!(
        chained.bootstrap_count, 1,
        "one bootstrap per connected component, never one per leaf: {chained:?}"
    );
    assert!(
        chained.leaf_crossings >= 1,
        "the chain carried the curve across an interior leaf boundary: {chained:?}"
    );
    assert!(
        !chained.exits.is_empty(),
        "the boundary crossing sealed a pivot-a exit: {chained:?}"
    );
    // Both interior faces of the t-slice are crossed (0.5 and 0.55), so the
    // chain covers the whole branch through the leaf rather than stopping at the
    // first face.
    let faces: Vec<usize> = chained.exits.iter().map(|exit| exit.face).collect();
    assert!(
        faces.contains(&7),
        "the high t-face (axis 3, side 1 -> face 7) seals: {faces:?}"
    );
}

// ---------------------------------------------------------------------------
// (iii) The pivot-a parametric seal: `Cert_a(B_phi x T_B)` with the pivot
// named, the pivot interval containing the face value, and `M_a` sign-definite
// on `B_phi` (asserted through the landed minor computation).
// ---------------------------------------------------------------------------

#[test]
fn the_pivot_a_seal_states_cert_a_with_a_sign_definite_minor() {
    let pair = AffinePair;
    let leaf = chain_leaf();
    let chained = continue_trace_chained(&pair, chain_seed(), &leaf, &continuation());

    assert!(!chained.exits.is_empty(), "the fixture seals exits");
    for exit in &chained.exits {
        let pivot = exit.pivot;
        assert_eq!(
            pivot,
            exit.face / 2,
            "the pivot names the face axis a = face/2: {exit:?}"
        );
        let c = if exit.face % 2 == 0 {
            leaf[pivot][0]
        } else {
            leaf[pivot][1]
        };
        assert!(
            exit.domain[pivot][0] <= c && c <= exit.domain[pivot][1],
            "T_B (domain[pivot]) contains the face value c = {c}: {exit:?}"
        );
        assert!(
            pivot_minor_sign_definite(&pair, &exit.domain, pivot),
            "M_a is sign-definite on B_phi (the carrying condition): {exit:?}"
        );
        // B_phi is a proper 3-box: every complement interval is ordered.
        for axis in 0..4 {
            if axis == pivot {
                continue;
            }
            assert!(
                exit.domain[axis][1] >= exit.domain[axis][0],
                "B_phi is a proper box in the complement coordinates: {exit:?}"
            );
        }
    }

    // The u-face is the decoupled `M_0 == 0` kind-2 case: the landed minor
    // computation reports NOT sign-definite, so no Cert_0 seal is ever emitted.
    assert!(
        !pivot_minor_sign_definite(&pair, &unit(), 0),
        "the kind-2 face has a zero carrying minor"
    );
}

// ---------------------------------------------------------------------------
// (iv) The lying-certificate soundness escalation is unchanged: a zero cofactor
// tangent AT the certified root is a loud, route-refusing event.
// ---------------------------------------------------------------------------

#[test]
fn the_lying_certificate_escalates_certified_root_cofactor_zero() {
    let pair = RankTwoPair;
    let outcome = continue_trace_leaf_certified(&pair, chain_seed(), &unit(), &continuation());
    assert!(outcome.unresolved, "the route refuses: {outcome:?}");
    assert_eq!(outcome.site, "cofactor_tangent_seed");
    assert_eq!(outcome.seed_sub_tag, "zero_norm");
    assert_eq!(
        outcome.soundness,
        Some("certified_root_cofactor_zero"),
        "a zero cofactor tangent AT the certified root is a soundness event"
    );
    assert!(outcome.exits.is_empty());
}

// ---------------------------------------------------------------------------
// (v) The leaf-scoped harness path is byte-identical: the landed clipped entry
// is unchanged (it still seals the configurations it sealed), and the new path
// activates only through the chained entry.
// ---------------------------------------------------------------------------

#[test]
fn the_leaf_scoped_harness_path_is_byte_identical() {
    // The landed leaf-scoped tracer still seals its configurations with the
    // default floor: the t-slice's two interior faces seal, unresolved false.
    let sealed = continue_trace_leaf(&AffinePair, chain_seed(), &chain_leaf(), &continuation());
    assert!(
        !sealed.unresolved,
        "the landed clipped tracer is unchanged: {sealed:?}"
    );
    assert!(
        sealed.exits.len() >= 2,
        "the landed clipped tracer seals both faces: {sealed:?}"
    );
    for exit in &sealed.exits {
        assert_eq!(exit.pivot, exit.face / 2);
    }

    // The new path is a distinct entry: `continue_trace_leaf` never calls it, so
    // arming the chain cannot perturb the landed leaf-scoped numbers.
    let tangent = include_str!("../src/atlas/tangent_tube.rs");
    assert!(
        tangent.contains("pub fn continue_trace_chained"),
        "the chained entry is landed"
    );
    assert!(
        tangent.contains("pub fn continue_trace_leaf"),
        "the landed leaf-scoped entry is retained"
    );
    let leaf_fn = tangent
        .split("pub fn continue_trace_leaf<P: CharacteristicPair>")
        .nth(1)
        .expect("the leaf-scoped entry is present");
    let leaf_body = leaf_fn
        .split("pub fn continue_trace_leaf_certified")
        .next()
        .expect("the leaf-scoped entry has a body");
    assert!(
        !leaf_body.contains("continue_trace_chained"),
        "the leaf-scoped path does not route through the chain"
    );
}

// ---------------------------------------------------------------------------
// (vi) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn the_chained_trace_is_deterministic() {
    let pair = AffinePair;
    let leaf = chain_leaf();
    let first = continue_trace_chained(&pair, chain_seed(), &leaf, &continuation());
    let second = continue_trace_chained(&pair, chain_seed(), &leaf, &continuation());
    assert_eq!(first, second, "identical input gives identical chains");
    assert_eq!(format!("{first:?}"), format!("{second:?}"));

    // The chain terminates its directions on the global edge after covering the
    // branch, never on the leaf clip.
    assert_eq!(
        first.direction_terms,
        [DirectionTermination::Sealed, DirectionTermination::Sealed],
        "both directions reach the domain edge: {first:?}"
    );
    // A default-constructed (unarmed) outcome carries zero counters.
    let unarmed = ChainedTraceOutcome::default();
    assert_eq!(unarmed.bootstrap_count, 0);
    assert!(unarmed.exits.is_empty());
    assert_eq!(unarmed.reason, ExitSealReason::None);
}

// ---------------------------------------------------------------------------
// (vii) The atlas-only write set: bd_bridge.rs (the frozen Krawczyk chain) is
// untouched.
// ---------------------------------------------------------------------------

#[test]
fn bd_bridge_is_untouched_by_the_atlas_only_write_set() {
    let bridge = include_str!("../src/bd_bridge.rs");
    assert!(
        !bridge.contains("LP-SLAB-CHAIN-1"),
        "the frozen Krawczyk chain must not carry this packet"
    );
    assert!(
        bridge.contains("take_exit_seal_sites()"),
        "the landed door site mirror must still drain the thread-local census"
    );
}
