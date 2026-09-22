//! LP-W4-SCT-CONE required suite — the certified 4D tangent cone, the NLT
//! no-loop certificate, and the single-component (SCT) boundary-count gate.
//!
//! Wave IV. Theorem-spec addendum B, obligations 3-5 and the B3/SCT gate. The
//! devices under test live in `atlas/tangent_cone.rs`; the suite compiles the
//! `contract`, `chart_inclusion`, `margin`, `characteristic`, and `tangent_cone`
//! leaves directly with `#[path]` and re-exports them under an `atlas` module,
//! so the modules' `crate::atlas::...` paths resolve exactly as in the crate
//! (the LP-WAVE2-SIGMA-MIN / LP-ADM-2N2 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) the cone enclosure on a certified-regular fixture contains the analytic
//!     null direction, and a straddling minor refuses (SUBDIVIDE signal);
//! (b) NLT witnesses on loop-free fixtures and refuses on a constructed loop
//!     fixture; cones shrink under the inheritance meet;
//! (c) the k = 0 / k = 1 / k >= 2 counts on fixtures with known ground truth;
//! (d) premises-broken -> SUBDIVIDE (the backstop), budget -> BudgetExhausted;
//! (e) certified sets equal-or-grown on the L2/L3/RES-POLY battery fixtures,
//!     driven end to end through the landed boundary enumeration and rank
//!     margin.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/margin.rs"]
pub mod margin;

#[path = "../src/atlas/characteristic.rs"]
pub mod characteristic;

#[path = "../src/atlas/tangent_cone.rs"]
pub mod tangent_cone;

mod atlas {
    pub use crate::{characteristic, chart_inclusion, contract, margin, tangent_cone};

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract`/`margin` refusal mappings.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
        }
    }
}

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, Point4, boundary_seeds, seed_pair,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::margin::{Iv, certify_characteristic_regularity};
use atlas::tangent_cone::{
    SctBudget, SctCensus, SctEvidence, SctRefusal, SctVerdict, TangentCone, certified_tangent_cone,
    decide_sct, no_loop_certificate,
};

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

fn jacobian3x4(rows: [[f64; 4]; 3]) -> [[Iv; 4]; 3] {
    rows.map(|row| row.map(deg))
}

fn unit_box() -> Box4 {
    [[0.0, 1.0]; 4]
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// The gate's exhaustive-enumeration config: no free-box extension, so the face
/// solves search exactly the domain and every face terminates certified (the
/// exhaustiveness premise the boundary count consumes).
fn gate_config() -> CharacteristicConfig {
    CharacteristicConfig {
        face_margin: 0.0,
        ..CharacteristicConfig::default()
    }
}

/// The `EPS`-shifted affine fixture: the constant Jacobian
/// `[[1,0,0,EPS],[0,1,0,EPS],[0,0,1,EPS]]` is regular and its cofactor tangent is
/// the constant `(EPS, EPS, EPS, -1)`, so the cone is a point box.
const EPS: f64 = 0.5;

fn epsilon_jacobian() -> [[Iv; 4]; 3] {
    jacobian3x4([
        [1.0, 0.0, 0.0, EPS],
        [0.0, 1.0, 0.0, EPS],
        [0.0, 0.0, 1.0, EPS],
    ])
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// The curve-bearing transversal fixture (the L2/L3/RES-POLY family): the zero
/// set is the interior graph `x_0 = x_1 = x_2 = 0.75 - 0.5 x_3` for
/// `x_3 in [0.2, 0.8]`, so it meets `dD` in exactly two transverse boundary
/// roots and certifies `k = 1` (trace-ready).
struct CurvePair;

impl CharacteristicPair for CurvePair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let shift = EPS * (x[3] - 0.5);
        [x[0] - 0.5 + shift, x[1] - 0.5 + shift, x[2] - 0.5 + shift]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let shift = iv_mul(deg(EPS), iv_sub(b[3], deg(0.5)));
        [
            iv_add(iv_sub(b[0], deg(0.5)), shift),
            iv_add(iv_sub(b[1], deg(0.5)), shift),
            iv_add(iv_sub(b[2], deg(0.5)), shift),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        epsilon_jacobian()
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(-EPS), deg(EPS), deg(0.0)]
    }
}

/// The certified no-curve fixture: the residual `x_i + 0.5 x_3 - 2` is strictly
/// negative over the unit box, so the boundary enumeration certifies an empty
/// root set; the Jacobian is the same regular, one-sided-cone system as
/// [`CurvePair`], so the gate certifies `k = 0` (absence).
struct AbsencePair;

impl CharacteristicPair for AbsencePair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [
            x[0] + EPS * x[3] - 2.0,
            x[1] + EPS * x[3] - 2.0,
            x[2] + EPS * x[3] - 2.0,
        ]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let shift = iv_mul(deg(EPS), b[3]);
        [
            iv_add(iv_sub(b[0], deg(2.0)), shift),
            iv_add(iv_sub(b[1], deg(2.0)), shift),
            iv_add(iv_sub(b[2], deg(2.0)), shift),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        epsilon_jacobian()
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(-EPS), deg(EPS), deg(0.0)]
    }
}

// ---------------------------------------------------------------------------
// (a) The cone enclosure and its refusal.
// ---------------------------------------------------------------------------

#[test]
fn cone_contains_the_analytic_null_direction() {
    let jacobian = epsilon_jacobian();
    assert!(
        certify_characteristic_regularity(&jacobian).is_transversal(),
        "the fixture must be certified regular (the H1 precondition)"
    );
    let cone = certified_tangent_cone(&jacobian).expect("the cone is strictly one-sided");

    // The analytic null direction of the `3 x 4` system is the cofactor tangent
    // `(EPS, EPS, EPS, -1)` (up to positive scaling).
    let analytic = [EPS, EPS, EPS, -1.0];
    assert!(
        cone.contains_direction(&analytic),
        "the enclosure must contain the analytic null direction: {cone:?}"
    );

    // The minors are exact point intervals for a point-interval Jacobian.
    assert_eq!(
        cone.generators(),
        &[deg(EPS), deg(EPS), deg(EPS), deg(-1.0)],
        "the cone is the outward-rounded box of the four signed minors"
    );
    assert!(cone.is_one_sided());
}

#[test]
fn cone_refuses_a_straddling_minor() {
    // The fourth column is zero, so the first signed minor is exactly zero: the
    // cone is not strictly one-sided and the routine returns the SUBDIVIDE
    // signal, never a verdict.
    let jacobian = jacobian3x4([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ]);
    assert!(
        certify_characteristic_regularity(&jacobian).is_transversal(),
        "the rank margin still certifies; only the cone is not one-sided"
    );
    assert_eq!(
        certified_tangent_cone(&jacobian),
        None,
        "a straddling minor is the SUBDIVIDE signal"
    );
}

// ---------------------------------------------------------------------------
// (b) NLT: witnesses, refusal, inheritance.
// ---------------------------------------------------------------------------

#[test]
fn nlt_witnesses_a_one_sided_cone() {
    let cone = certified_tangent_cone(&epsilon_jacobian()).expect("one-sided cone");
    let witness = no_loop_certificate(&cone).expect("a one-sided cone is witnessed");
    assert!(
        witness.margin > 0.0,
        "the certified margin must be strictly positive: {witness:?}"
    );
    // The sign vector of the cone is the canonical witness here.
    assert_eq!(witness.direction, [1.0, 1.0, 1.0, -1.0]);
    assert!(witness.margin <= EPS + EPS + EPS + 1.0);
}

#[test]
fn nlt_refuses_a_constructed_loop_cone() {
    // A cone containing both a direction and its negative (a full line): no
    // direction can be strictly positive on it.
    let loop_cone = TangentCone::from_generators([[-1.0, 1.0]; 4]);
    assert!(!loop_cone.is_one_sided());
    assert_eq!(
        no_loop_certificate(&loop_cone),
        None,
        "a cone containing a line admits no no-loop witness"
    );
}

#[test]
fn cones_shrink_under_the_inheritance_meet() {
    let parent = certified_tangent_cone(&epsilon_jacobian()).expect("parent cone");
    let child =
        TangentCone::from_generators([[0.25, 0.75], [0.25, 0.75], [0.25, 0.75], [-1.0, -0.5]]);
    let meet = parent.intersect(&child).expect("the meet is nonempty");
    assert_eq!(
        meet.generators(),
        &[[EPS, EPS], [EPS, EPS], [EPS, EPS], [-1.0, -1.0]],
        "the meet is the componentwise intersection"
    );
    // A disjoint child empties the meet.
    let disjoint = TangentCone::from_generators([[2.0, 3.0], [2.0, 3.0], [2.0, 3.0], [2.0, 3.0]]);
    assert_eq!(parent.intersect(&disjoint), None);
}

// ---------------------------------------------------------------------------
// (c) The k = 0 / k = 1 / k >= 2 counts.
// ---------------------------------------------------------------------------

fn evidence_with_roots(roots: usize) -> SctEvidence {
    SctEvidence::from_jacobian(&epsilon_jacobian(), false, true, true, roots)
}

#[test]
fn count_gate_finishes_k0_as_no_curve() {
    let evidence = evidence_with_roots(0);
    assert!(evidence.regularity);
    assert!(evidence.nlt.is_some());
    assert_eq!(
        decide_sct(&evidence, 0, SctBudget::default()),
        SctVerdict::NoCurve
    );
}

#[test]
fn count_gate_finishes_k1_as_trace_ready() {
    let evidence = evidence_with_roots(2);
    assert_eq!(
        decide_sct(&evidence, 0, SctBudget::default()),
        SctVerdict::TraceReady {
            components: 1,
            boundary_roots: 2,
        }
    );
}

#[test]
fn count_gate_subdivides_k_ge_2() {
    let evidence = evidence_with_roots(4);
    assert_eq!(
        decide_sct(&evidence, 0, SctBudget::default()),
        SctVerdict::Subdivide(SctRefusal::MultipleComponents { components: 2 })
    );
    assert_eq!(
        SctRefusal::MultipleComponents { components: 2 }.code(),
        "multiple_components"
    );
}

#[test]
fn count_gate_subdivides_an_odd_root_count() {
    let evidence = evidence_with_roots(3);
    assert_eq!(
        decide_sct(&evidence, 0, SctBudget::default()),
        SctVerdict::Subdivide(SctRefusal::OddBoundaryRootCount)
    );
}

// ---------------------------------------------------------------------------
// (d) Premises broken -> SUBDIVIDE (the backstop); budget -> BudgetExhausted.
// ---------------------------------------------------------------------------

#[test]
fn each_broken_premise_routes_to_subdivide() {
    let base = evidence_with_roots(2);
    let budget = SctBudget::default();

    let mut irregular = base;
    irregular.regularity = false;
    assert_eq!(
        decide_sct(&irregular, 0, budget),
        SctVerdict::Subdivide(SctRefusal::RegularityUncertified)
    );

    let mut no_nlt = base;
    no_nlt.nlt = None;
    assert_eq!(
        decide_sct(&no_nlt, 0, budget),
        SctVerdict::Subdivide(SctRefusal::NoLoopUncertified)
    );

    let mut not_exhaustive = base;
    not_exhaustive.boundary_exhaustive = false;
    assert_eq!(
        decide_sct(&not_exhaustive, 0, budget),
        SctVerdict::Subdivide(SctRefusal::BoundaryNotExhaustive)
    );

    let mut nontransverse = base;
    nontransverse.boundary_transverse = false;
    assert_eq!(
        decide_sct(&nontransverse, 0, budget),
        SctVerdict::Subdivide(SctRefusal::BoundaryNontransverse)
    );
}

#[test]
fn budget_exhaustion_is_distinct_from_the_verdicts() {
    let unresolved = evidence_with_roots(4);
    let budget = SctBudget { max_depth: 3 };
    assert_eq!(
        decide_sct(&unresolved, 3, budget),
        SctVerdict::BudgetExhausted
    );
    assert_eq!(
        decide_sct(&unresolved, 2, budget),
        SctVerdict::Subdivide(SctRefusal::MultipleComponents { components: 2 })
    );
    assert!(SctVerdict::BudgetExhausted.is_terminal());
    assert!(!SctVerdict::Subdivide(SctRefusal::OddBoundaryRootCount).is_terminal());
}

#[test]
fn a_certified_hull_separation_is_no_curve_on_its_own() {
    let mut separated = evidence_with_roots(4);
    separated.hull_separated = true;
    assert_eq!(
        decide_sct(&separated, 0, SctBudget::default()),
        SctVerdict::NoCurve
    );
}

#[test]
fn the_sct_census_counts_every_class_distinctly() {
    let mut census = SctCensus::default();
    census.record(SctVerdict::NoCurve);
    census.record(SctVerdict::TraceReady {
        components: 1,
        boundary_roots: 2,
    });
    census.record(SctVerdict::Subdivide(SctRefusal::OddBoundaryRootCount));
    census.record(SctVerdict::BudgetExhausted);
    assert_eq!(census.no_curve, 1);
    assert_eq!(census.trace_ready, 1);
    assert_eq!(census.subdivide, 1);
    assert_eq!(census.budget_exhausted, 1);
    assert_eq!(census.total(), 4);

    let mut merged = SctCensus::default();
    merged.merge(&census);
    merged.merge(&census);
    assert_eq!(merged.total(), 8);
    assert_eq!(merged.budget_exhausted, 2);
}

// ---------------------------------------------------------------------------
// (e) End-to-end: the gate consumes the landed boundary enumeration and rank
// margin, and the certified set is equal-or-grown on the battery fixtures.
// ---------------------------------------------------------------------------

/// The landed boundary facts of one fixture: `(exhaustive, transverse, roots)`.
fn boundary_facts<P: CharacteristicPair>(pair: &P, cell: &Box4) -> (bool, bool, usize) {
    let outcome = boundary_seeds(pair, cell, gate_config());
    let exhaustive = outcome.face_interval_capped == 0
        && outcome.face_nodes_dropped_at_floor == 0
        && outcome.nontransverse.is_none();
    let transverse = outcome.seeds.iter().all(|seed| {
        certify_characteristic_regularity(&pair.jacobian(&seed.domain)).is_transversal()
    });
    (exhaustive, transverse, outcome.seeds.len())
}

#[test]
fn curve_bearing_battery_fixture_is_trace_ready_and_equal_or_grown() {
    let pair = CurvePair;
    let cell = [[0.2, 0.8]; 4];
    let landed = seed_pair(&pair, &cell, config()).expect("the curve-bearing pair seeds");
    assert!(
        !landed.boundary.is_empty() || !landed.critical.is_empty(),
        "the landed path certifies geometry"
    );

    let (exhaustive, transverse, roots) = boundary_facts(&pair, &cell);
    assert!(exhaustive, "the boundary enumeration is exhaustive");
    assert!(transverse, "every boundary root is transverse");
    assert_eq!(roots, 2, "the interior arc meets dD in two roots");

    let evidence =
        SctEvidence::from_jacobian(&pair.jacobian(&cell), false, exhaustive, transverse, roots);
    let verdict = decide_sct(&evidence, 0, SctBudget::default());
    assert_eq!(
        verdict,
        SctVerdict::TraceReady {
            components: 1,
            boundary_roots: 2,
        },
        "the k = 1 box is the typed trace-ready terminal"
    );
    assert!(
        !landed.boundary.is_empty(),
        "certified set equal-or-grown: the landed boundary seed survives"
    );
}

#[test]
fn certified_absence_battery_fixture_is_no_curve_and_equal() {
    let pair = AbsencePair;
    let cell = unit_box();
    let landed = seed_pair(&pair, &cell, config()).expect("the zero-free pair completes");
    assert!(
        landed.boundary.is_empty() && landed.critical.is_empty(),
        "the landed path certifies no geometry: {landed:?}"
    );

    let (exhaustive, transverse, roots) = boundary_facts(&pair, &cell);
    assert!(
        exhaustive,
        "the zero-free boundary enumeration is exhaustive"
    );
    assert_eq!(roots, 0, "no boundary root survives");

    let evidence =
        SctEvidence::from_jacobian(&pair.jacobian(&cell), false, exhaustive, transverse, roots);
    assert_eq!(
        decide_sct(&evidence, 0, SctBudget::default()),
        SctVerdict::NoCurve,
        "the k = 0 box is a certified no-curve"
    );
}

#[test]
fn the_gate_never_claims_absence_over_certified_geometry() {
    // The absolute soundness bar: a NoCurve verdict must never contradict the
    // landed pipeline. The curve-bearing fixture certifies geometry, so the gate
    // must route it to SUBDIVIDE or TRACE-READY, never NO-CURVE.
    assert_gate_consistency("curve", &CurvePair, &[[0.2, 0.8]; 4]);
    assert_gate_consistency("absence", &AbsencePair, &unit_box());
}

fn assert_gate_consistency<P: CharacteristicPair>(name: &str, pair: &P, cell: &Box4) {
    let landed = seed_pair(pair, cell, config()).expect("the pair completes");
    let certifies_geometry = !landed.boundary.is_empty() || !landed.critical.is_empty();
    let (exhaustive, transverse, roots) = boundary_facts(pair, cell);
    let evidence =
        SctEvidence::from_jacobian(&pair.jacobian(cell), false, exhaustive, transverse, roots);
    let verdict = decide_sct(&evidence, 0, SctBudget::default());
    assert!(
        !(certifies_geometry && verdict == SctVerdict::NoCurve),
        "{name}: the gate claimed absence over certified geometry: {verdict:?}"
    );
}

#[test]
fn the_gate_is_deterministic() {
    let pair = CurvePair;
    let cell = [[0.2, 0.8]; 4];
    let (exhaustive, transverse, roots) = boundary_facts(&pair, &cell);
    let first =
        SctEvidence::from_jacobian(&pair.jacobian(&cell), false, exhaustive, transverse, roots);
    let second =
        SctEvidence::from_jacobian(&pair.jacobian(&cell), false, exhaustive, transverse, roots);
    assert_eq!(first, second);
    assert_eq!(
        decide_sct(&first, 0, SctBudget::default()),
        decide_sct(&second, 0, SctBudget::default())
    );
}

// ---------------------------------------------------------------------------
// Source pins: the anchors and the device surface.
// ---------------------------------------------------------------------------

#[test]
fn the_landed_devices_and_the_sct_surface_exist() {
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    assert!(characteristic.contains("fn certify_square4"));
    let homogeneous = include_str!("../src/atlas/homogeneous.rs");
    assert!(homogeneous.contains("fn sign_definite_hull"));
    let margin = include_str!("../src/atlas/margin.rs");
    assert!(margin.contains("fn certify_rank_margin"));

    let cone = include_str!("../src/atlas/tangent_cone.rs");
    for present in [
        "pub fn certified_tangent_cone(",
        "pub fn no_loop_certificate(",
        "pub fn decide_sct(",
        "pub struct SctCensus",
    ] {
        assert!(
            cone.contains(present),
            "the SCT surface `{present}` must exist"
        );
    }
}

/// LP-TOPO-1-WIRING: the B4 gate is wired IMMEDIATELY BEFORE the direction
/// dovetail in `seed_pair_inner`, production-only (`cfg(not(test))` — the
/// SIGMA-MIN harness-compat pattern; this suite compiles the leaf itself, so
/// the wiring is pinned in source and the production path is exercised by the
/// census rows, whose `sct_route_diag` lines are the acceptance record).
#[test]
fn the_sct_gate_is_wired_before_the_dovetail() {
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    for present in [
        // the production-only module declaration and gate block:
        "#[cfg(not(test))]",
        "#[path = \"tangent_cone.rs\"]",
        "LP-TOPO-1-WIRING: the SCT B4 gate",
        "tangent_cone::SctEvidence::from_jacobian(",
        "tangent_cone::decide_sct(",
        // the NoCurve terminal rides the landed certified-empty channel:
        "census.cone_k0 = 1;",
        "census.leaf_excluded_certified = 1;",
        // every non-terminal verdict is counted and falls through:
        "census.cone_k1 = 1;",
        "census.cone_subdivide = 1;",
        "census.cone_unresolved = 1;",
        // the dovetail fallback is counted, never silent:
        "census.dovetail_entered = 1;",
        // the jacobian is the atlas DerivativeBounds fact (built by
        // CERT-ATLAS, consumed here for the first time):
        "FactKind::DerivativeBounds",
        // the gate is wired AFTER the A3 absence block and BEFORE the
        // dovetail call:
        "let regularity = census.regularity_certified > 0;",
        "if absence_certificate_applies(&census, regularity) {",
    ] {
        assert!(
            characteristic.contains(present),
            "the SCT wiring marker `{present}` must exist in characteristic.rs"
        );
    }
    // ordering: the gate block precedes the interior_critical_seeds call.
    let gate_at = characteristic
        .find("LP-TOPO-1-WIRING: the SCT B4 gate")
        .expect("the gate block marker");
    let dovetail_at = characteristic
        .find("let outcome = interior_critical_seeds(pair, cell, config);")
        .expect("the dovetail call");
    assert!(
        gate_at < dovetail_at,
        "the SCT gate must be wired BEFORE the direction dovetail"
    );
}
