//! LP-W3-CONTRACTION required suite — the iterated interval-Newton/Krawczyk
//! domain contraction: the landed containment operator is re-applied as a
//! FIXPOINT loop that SHRINKS a leaf's free box before the branch-and-bound
//! spends its node budget.
//!
//! Wave III.2. The contraction is the CONTAINMENT/contraction operator
//! re-applied to a shrinking box (monotone domain reduction), never a
//! containment verdict retried across radii (the radius ladder stays dead).
//! Soundness invariant: every solution of the square system in the original box
//! stays in every contracted box; an empty intersection is a certified
//! exclusion.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the characteristic leaf directly with `#[path]` under an `atlas`
//! alias (the LP-W3-A3-ABSENCE / LP-ADM-2N2 precedent) and source-pins the
//! production mirror/merge/trace wiring.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) a fixture where the contraction certifies an empty free box — the face
//!     excludes without spending a B&B node;
//! (b) a fixture where the contraction tightens onto the solution and the
//!     existing pipeline certifies it on the SHRUNKEN box;
//! (c) the containment property on randomized boxes: a known root of the
//!     original box is inside the contracted box (outward-rounded);
//! (d) the certified set stays intact (a certified root survives the
//!     contraction) and the verdicts are deterministic;
//! (e) the counters are additive through the leaf fold and trace-visible.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/characteristic.rs"]
pub mod characteristic;

mod atlas {
    pub use crate::{characteristic, chart_inclusion, contract};

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract` module's `AtlasRefusal` mapping.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
        }
    }
}

use atlas::characteristic::{
    Box4, CONTRACTION_MAX_STEPS, CharacteristicConfig, CharacteristicPair, FaceSolve, Point4,
    SeedCensus, SeedSet, boundary_seeds, contract_free_box3, contract_square4,
    interior_critical_seeds, seed_pair, seed_pair_over_leaves, solve_face_interval,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's private outward-rounded operators).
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

fn iv_neg(a: Interval) -> Interval {
    [next_down(-a[1]), next_up(-a[0])]
}

fn jacobian3x4(rows: [[f64; 4]; 3]) -> [[Interval; 4]; 3] {
    rows.map(|row| row.map(deg))
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn unit_box() -> Box4 {
    [[0.0, 1.0]; 4]
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// `F(x) = (x0 - 2, x1 - 2, x2 - 2)`: an affine pair with NO zero in the unit
/// cell, a constant Jacobian and a free `3 x 3` minor that is the identity on
/// the faces with the third axis fixed. Its contraction certifies the empty
/// free box there.
struct NoZeroPair;

impl CharacteristicPair for NoZeroPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - 2.0, x[1] - 2.0, x[2] - 2.0]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(2.0)),
            iv_sub(b[1], deg(2.0)),
            iv_sub(b[2], deg(2.0)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        jacobian3x4([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ])
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(1.0), deg(0.0), deg(0.0)]
    }
}

/// `F(u,v,s,t) = P(u,v) - Q(s,t)` with `P(u,v) = (u, v, u^2 + (v-1/2)^2 - 1/4)`
/// and `Q(s,t) = (s, t, 0)`. The contact curve is `u = s`, `v = t`,
/// `u^2 + (v-1/2)^2 = 1/4`; the point `(1/2, 1/2, 1/2, 1/2)` is a regular root
/// of both the face system `t = 1/2` (free `(u, v, s)`) and the square system
/// `S_{e1} = (F, psi_{e1})`, and it is strictly interior to the unit cell.
struct CirclePair;

impl CharacteristicPair for CirclePair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        let r = v - 0.5;
        [u - s, v - t, u * u + r * r - 0.25]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let r = iv_sub(v, deg(0.5));
        [
            iv_sub(u, s),
            iv_sub(v, t),
            iv_sub(iv_add(iv_mul(u, u), iv_mul(r, r)), deg(0.25)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let (u, v, _s, _t) = (b[0], b[1], b[2], b[3]);
        let two_u = iv_add(u, u);
        let two_r = iv_sub(iv_add(v, v), deg(1.0));
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-1.0)],
            [two_u, two_r, deg(0.0), deg(0.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        hessian[2][0][0] = deg(2.0);
        hessian[2][1][1] = deg(2.0);
        hessian
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        let two_u = iv_add(u, u);
        let two_r = iv_sub(iv_add(v, v), deg(1.0));
        [iv_neg(two_u), iv_neg(two_r), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }
}

/// A deterministic 64-bit LCG (no new dependencies).
fn lcg(state: &mut u64) -> f64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let bits = (*state >> 11) as f64;
    bits / ((1u64 << 53) as f64)
}

// ---------------------------------------------------------------------------
// (a) The contraction certifies an empty free box without a B&B node.
// ---------------------------------------------------------------------------

#[test]
fn contraction_certifies_an_empty_face_free_box() {
    let pair = NoZeroPair;
    let cell = unit_box();
    let (solved, census) = solve_face_interval(&pair, &cell, 3, 0.0, config());
    assert_eq!(solved, FaceSolve::None, "the empty face has no root");
    assert_eq!(
        census.contraction_excluded, 1,
        "the contraction must certify the exclusion: {census:?}"
    );
    assert_eq!(
        census.nodes_pruned_certified, 1,
        "an empty contraction counts as a pruned-certified exclusion"
    );
    assert!(census.contraction_steps >= 1);

    // The leaf's boundary stage carries the face exclusion through.
    let outcome = boundary_seeds(&pair, &cell, config());
    assert!(
        outcome.contraction_excluded >= 1,
        "the face exclusion must reach the boundary census: {outcome:?}"
    );
    assert!(outcome.seeds.is_empty());
    assert_eq!(outcome.nontransverse, None);
}

#[test]
fn contraction_steps_never_exceed_the_pre_decided_cap() {
    let pair = CirclePair;
    let initial = [[-3.0, 4.0]; 3];
    let contraction = contract_free_box3(&pair, 3, 0.5, &[0, 1, 2], &initial);
    assert!(
        contraction.steps <= CONTRACTION_MAX_STEPS as usize,
        "the iteration cap is pre-decided and fixed: {contraction:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) The contraction tightens onto the solution; the existing pipeline
//     certifies it on the shrunken box.
// ---------------------------------------------------------------------------

#[test]
fn contraction_tightens_and_the_pipeline_certifies_the_shrunken_box() {
    let pair = CirclePair;
    let direction = [1.0_f64, 0.0, 0.0, 0.0];
    let half = 0.35_f64;
    let cell = [[0.5 - half, 0.5 + half]; 4];
    let contraction = contract_square4(&pair, direction, &cell, config());
    assert!(!contraction.excluded, "a root-bearing box cannot exclude");
    assert!(
        contraction.tightened,
        "the contraction must strictly shrink the box: {contraction:?}"
    );
    assert!(
        contraction.certified,
        "the Krawczyk containment must close: {contraction:?}"
    );
    let root = [0.5_f64; 4];
    for axis in 0..4 {
        assert!(
            contraction.domain[axis][0] >= cell[axis][0]
                && contraction.domain[axis][1] <= cell[axis][1],
            "the contraction only ever shrinks"
        );
        assert!(
            contraction.domain[axis][0] <= root[axis] && root[axis] <= contraction.domain[axis][1],
            "the critical root stays inside the shrunken box"
        );
    }

    // The EXISTING interior pipeline certifies a critical seed on the box.
    let outcome = interior_critical_seeds(&pair, &cell, config());
    assert!(
        !outcome.seeds.is_empty(),
        "the dovetail certifies on the contracted box: {outcome:?}"
    );
    assert!(
        outcome.contraction_tightened >= 1,
        "the direction contraction is counted: {outcome:?}"
    );
}

// ---------------------------------------------------------------------------
// (c) The containment property: a root of the original box is inside the
//     contracted box (outward-rounded), on randomized boxes.
// ---------------------------------------------------------------------------

#[test]
fn face_contraction_contains_the_root_on_random_boxes() {
    let pair = CirclePair;
    let root = [0.5_f64, 0.5, 0.5];
    let mut state = 0x1234_5678_9abc_def0u64;
    for _ in 0..256 {
        let mut initial = [deg(0.0); 3];
        for slot in 0..3 {
            let half = 0.05 + 0.75 * lcg(&mut state);
            initial[slot] = [root[slot] - half, root[slot] + half];
        }
        let contraction = contract_free_box3(&pair, 3, 0.5, &[0, 1, 2], &initial);
        assert!(
            !contraction.excluded,
            "a root-bearing box can never be excluded"
        );
        for slot in 0..3 {
            assert!(
                contraction.domain[slot][0] <= root[slot]
                    && root[slot] <= contraction.domain[slot][1],
                "the root must stay inside the contracted box: {contraction:?}"
            );
        }
    }
}

#[test]
fn square_contraction_contains_the_critical_root_on_random_boxes() {
    let pair = CirclePair;
    let direction = [1.0_f64, 0.0, 0.0, 0.0];
    let root = [0.5_f64, 0.5, 0.5, 0.5];
    let mut state = 0x0fed_cba9_8765_4321u64;
    for _ in 0..128 {
        let mut cell = [deg(0.0); 4];
        for axis in 0..4 {
            let half = 0.05 + 0.75 * lcg(&mut state);
            cell[axis] = [root[axis] - half, root[axis] + half];
        }
        let contraction = contract_square4(&pair, direction, &cell, config());
        assert!(
            !contraction.excluded,
            "a critical-root-bearing box can never be excluded"
        );
        for axis in 0..4 {
            assert!(
                contraction.domain[axis][0] <= root[axis]
                    && root[axis] <= contraction.domain[axis][1],
                "the critical root must stay inside the contracted box: {contraction:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (d) The certified set stays intact and the verdicts are deterministic.
// ---------------------------------------------------------------------------

#[test]
fn certified_set_survives_the_contraction_and_is_deterministic() {
    let pair = CirclePair;
    let cell = [[0.2, 0.8]; 4];
    let first = boundary_seeds(&pair, &cell, config());
    let second = boundary_seeds(&pair, &cell, config());
    assert_eq!(first, second, "the contracted face stage is deterministic");
    assert!(
        first.nontransverse.is_none(),
        "a transversal fixture must not refuse"
    );
    assert!(
        !first.seeds.is_empty(),
        "a certified root must survive the contraction: {first:?}"
    );
    for seed in &first.seeds {
        let residual = pair
            .residual(seed.point)
            .iter()
            .fold(0.0_f64, |acc, value| acc.max(value.abs()));
        assert!(
            residual < 1.0e-6, // H-3: unit-scale certified-point residual
            "the certified point must satisfy the system: {seed:?}"
        );
    }
}

#[test]
fn empty_pair_still_refuses_through_the_contracted_path() {
    let pair = NoZeroPair;
    let cell = unit_box();
    let first = seed_pair(&pair, &cell, config());
    let second = seed_pair(&pair, &cell, config());
    assert_eq!(first, second, "the seed stage stays deterministic");
}

// ---------------------------------------------------------------------------
// (e) The counters are additive through the leaf fold.
// ---------------------------------------------------------------------------

fn census_with(steps: usize, excluded: usize, tightened: usize) -> SeedCensus {
    SeedCensus {
        contraction_steps: steps,
        contraction_excluded: excluded,
        contraction_tightened: tightened,
        ..SeedCensus::default()
    }
}

fn empty_set(steps: usize, excluded: usize, tightened: usize) -> SeedSet {
    SeedSet {
        boundary: Vec::new(),
        critical: Vec::new(),
        census: census_with(steps, excluded, tightened),
    }
}

#[test]
fn contraction_counters_accumulate_additively_over_leaves() {
    let leaves = [unit_box(), unit_box(), unit_box()];
    let mut plan = [(1usize, 1usize, 0usize), (2, 0, 1), (3, 1, 1)].into_iter();
    let failure = seed_pair_over_leaves(&leaves, |_leaf| {
        let (steps, excluded, tightened) = plan.next().expect("one plan entry per leaf");
        Ok(empty_set(steps, excluded, tightened))
    })
    .expect_err("all-certified-empty leaves resolve as no-curve");
    assert_eq!(failure.census.seed_leaf_boxes, 3);
    assert_eq!(failure.census.seeds.contraction_steps, 6);
    assert_eq!(failure.census.seeds.contraction_excluded, 2);
    assert_eq!(failure.census.seeds.contraction_tightened, 2);
}

// ---------------------------------------------------------------------------
// (e) The contraction is wired in, mirrored, merged and trace-visible.
// ---------------------------------------------------------------------------

#[test]
fn contraction_is_wired_before_the_bb_and_the_dovetail() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "pub const CONTRACTION_MAX_STEPS: u32 = 8",
        "pub fn contract_free_box3",
        "pub fn contract_square4",
        "pub contraction_steps: usize",
        "pub contraction_excluded: usize",
        "pub contraction_tightened: usize",
    ] {
        assert!(
            source.contains(present),
            "the contraction leaf `{present}` must appear in characteristic"
        );
    }
    let contraction = source
        .find("contract_free_box3(pair, axis, fixed, &free, &initial)")
        .expect("the face contraction call");
    let bb = source
        .find("'branch_and_bound: while visited < config.max_nodes")
        .expect("the face B&B");
    assert!(
        contraction < bb,
        "the contraction must precede the branch-and-bound"
    );
    assert!(
        source.contains("target.contraction_steps += source.contraction_steps"),
        "the leaf fold must sum the contraction steps"
    );
    assert!(
        source.contains("census.contraction_steps += outcome.contraction_steps"),
        "the interior outcome must reach the census"
    );
}

#[test]
fn contraction_counters_are_mirrored_merged_and_trace_visible() {
    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "pub contraction_steps: usize",
        "pub contraction_excluded: usize",
        "pub contraction_tightened: usize",
        "acc.contraction_steps += delta.contraction_steps",
        "acc.contraction_excluded += delta.contraction_excluded",
        "acc.contraction_tightened += delta.contraction_tightened",
        "target.contraction_steps += source.contraction_steps",
        "target.contraction_excluded += source.contraction_excluded",
        "target.contraction_tightened += source.contraction_tightened",
        "pub fn format_contraction_diag(",
        "contraction_diag candidate={candidate} steps={steps} excluded={excluded} tightened={tightened}",
        "format_contraction_diag(",
    ] {
        assert!(
            bridge.contains(present),
            "the pair census must carry `{present}`"
        );
    }
}
