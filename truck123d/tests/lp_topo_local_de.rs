//! TOPO-LOCAL-DE required suite — root-certificate inheritance, seeded
//! contraction and the coverage-aware ledger.
//!
//! This is the combined D+E booking. Both segments serialize through the
//! `characteristic.rs` lane, so they share one worker run, one merge and one
//! check round; the segments are independently stop-conditioned.
//!
//! Segment 1 (REUSE-1, theory §2): the `certify_square4` C1–C5 line audit, the
//! `RootCertificate` C4+domain change, comparisons-only `inherit` (Theorem 2.3),
//! `resolve_straddle` (Definition 2.5), the root-identity rule, unclamped seeded
//! contraction (A3, `δ = 0.1` then `1.0`) and the bounded FACE-MEMO audit.
//!
//! Segment 2 (LEDGER-2, theory §5 A4 / Proposition 5.2): the coverage-aware
//! three-state component machine `Complete / Tentative / Violation` with the
//! `U(c)` counter, and the candidate-0 acceptance check.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the characteristic leaf directly with `#[path]` under an `atlas`
//! alias (the LP-TOPO-LOCAL-C / LP-TOPO-3-LEDGER precedent) and source-pins the
//! production wiring.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `c1_c5_audit_table_with_line_evidence`;
//! (b) `inheritance_three_cases_on_manufactured_boxes`;
//! (c) `resolve_straddle_decides_within_k_max_or_parent_owns`;
//! (d) `root_identity_rule_requires_domain_containment`;
//! (e) `seeded_contraction_certifies_an_interface_root_child_clamping_loses`;
//! (f) `refused_incident_region_is_tentative_while_unresolved`;
//! (g) `incident_over_quota_is_violation_regardless`;
//! (h) `complete_requires_all_three_conditions`;
//! (i) `candidate_0_reclassification_acceptance_check`;
//! (j) `ledger_is_verdict_neutral_on_landed_fixtures`.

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
    BoundaryOutcome, BoundarySeed, Box4, CharacteristicConfig, CharacteristicPair, ComponentLedger,
    ComponentState, LedgerRefusal, Ownership, Point4, RootCertificate, RootInheritance,
    contract_square4, contract_square4_seeded, inherit, resolve_straddle, same_root, seed_pair,
    seed_pair_over_leaves, seed_pair_over_leaves_with_ledger, shifted_split,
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

fn jacobian3x4(rows: [[f64; 4]; 3]) -> [[Interval; 4]; 3] {
    rows.map(|row| row.map(deg))
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn unit_box() -> Box4 {
    [[0.0, 1.0]; 4]
}

/// A uniform 4-box `[lo, hi]^4`.
fn box4(lo: f64, hi: f64) -> Box4 {
    [[lo, hi]; 4]
}

fn mid4(box_: &Box4) -> Point4 {
    let mut point = [0.0_f64; 4];
    for axis in 0..4 {
        point[axis] = 0.5 * box_[axis][0] + 0.5 * box_[axis][1];
    }
    point
}

/// The closed-box intersection (the child clamp the A3 test must NOT apply).
fn clamp(box_: &Box4, child: &Box4) -> Box4 {
    let mut out = [deg(0.0); 4];
    for axis in 0..4 {
        out[axis] = [
            box_[axis][0].max(child[axis][0]),
            box_[axis][1].min(child[axis][1]),
        ];
    }
    out
}

/// The 1-based source line of the first line containing `needle`.
fn line_of(source: &str, needle: &str) -> usize {
    source
        .lines()
        .position(|line| line.contains(needle))
        .map(|index| index + 1)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// `F(u,v,s,t) = P(u,v) - Q(s,t)` with `P(u,v) = (u, v, u^2 + (v-1/2)^2 - 1/4)`
/// and `Q(s,t) = (s, t, 0)`. The point `(1/2; 4)` is a regular root of the
/// square system `S_{e1} = (F, psi_{e1})`, so the seeded contraction has a
/// genuine interface root to certify.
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
        [
            [next_down(-two_u[1]), next_up(-two_u[0])],
            [next_down(-two_r[1]), next_up(-two_r[0])],
            deg(1.0),
        ]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }
}

/// `F(u,v,s,t) = (u - s, v - t, u + v + s + t - 2)`: the line
/// `(u, 1 - u, u, 1 - u)` crosses all eight faces transversally. Used for the
/// verdict-neutrality and FACE-MEMO fixtures.
struct CrossPair;

impl CharacteristicPair for CrossPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        [u - s, v - t, u + v + s + t - 2.0]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [
            iv_sub(u, s),
            iv_sub(v, t),
            iv_sub(iv_add(iv_add(u, v), iv_add(s, t)), deg(2.0)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        jacobian3x4([
            [1.0, 0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0, -1.0],
            [1.0, 1.0, 1.0, 1.0],
        ])
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(-1.0), deg(-1.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(1.0), deg(1.0), deg(1.0)]
    }
}

/// A root seed on `face` of `cell` with the degenerate certified domain (the
/// Krawczyk enclosure collapsed to the certified point).
fn root_seed(face: usize, cell: &Box4, point: Point4) -> BoundarySeed {
    let axis = face / 2;
    let side = face % 2;
    let fixed = cell[axis][side];
    let mut domain = [deg(0.0); 4];
    for a in 0..4 {
        domain[a] = deg(if a == axis { fixed } else { point[a] });
    }
    BoundarySeed {
        face,
        point,
        domain,
        edge_corner: false,
    }
}

// ---------------------------------------------------------------------------
// (a) C1-C5 audit table with line evidence (theory §2.4).
// ---------------------------------------------------------------------------

#[test]
fn c1_c5_audit_table_with_line_evidence() {
    let source = include_str!("../src/atlas/characteristic.rs");
    // C1: D encloses DS over ALL of X -- certify_square4 evaluates the interval
    // Jacobian `square_jacobian(...)` on the whole domain (a derivative, not a
    // slope, enclosure; Remark 2.2 is load-bearing for uniqueness).
    let c1_jacobian = line_of(
        source,
        "let jacobian = square_jacobian(pair, direction, domain, route, config);",
    );
    // C2: strict interior on BOTH endpoints of every coordinate.
    let c2_lower = line_of(source, "image[axis][0] > domain[axis][0]");
    let c2_upper = line_of(source, "image[axis][1] < domain[axis][1]");
    // C3: S(m) outward interval with m a float point inside X.
    let c3_residual = line_of(
        source,
        "let center_f = pair.residual_interval(&point_box(&midpoint));",
    );
    let c3_psi = line_of(
        source,
        "let center_psi = psi_interval(pair, direction, &point_box(&midpoint), route, config);",
    );
    // C4: the certificate stores R = K(X) ∩ X and the certified domain X.
    let c4_struct = line_of(source, "pub struct RootCertificate");
    let c4_intersect = line_of(
        source,
        "let enclosure = intersect_box(&image, domain).unwrap_or(image);",
    );
    let c4_domain = line_of(source, "domain: *domain,");
    // C5: X non-degenerate -- the derived certification radius has a floor.
    let c5_floor = line_of(source, "const DERIVED_RADIUS_FLOOR: f64 = 1.0e-9;");

    for (name, line) in [
        ("C1 derivative enclosure over all of X", c1_jacobian),
        ("C2 strict interior lower", c2_lower),
        ("C2 strict interior upper", c2_upper),
        (
            "C3 outward residual interval at the float midpoint",
            c3_residual,
        ),
        ("C3 outward psi interval at the float midpoint", c3_psi),
        ("C4 RootCertificate", c4_struct),
        ("C4 R = K(X) ∩ X (outward)", c4_intersect),
        ("C4 domain X stored", c4_domain),
        ("C5 DERIVED_RADIUS_FLOOR", c5_floor),
    ] {
        assert!(line > 0, "audit cell `{name}` must have line evidence");
    }

    // C1 load-bearing: the certificate stores the derivative domain X, which is
    // exactly what uniqueness inheritance needs (Remark 2.2).
    assert!(source.contains("pub domain: Box4"));
    // C5 holds via the non-degenerate derived box (`derived_radius` never
    // returns zero), so the Krawczyk uniqueness hypothesis (rad X > 0) holds.
    assert!(source.contains("correction.abs().max(DERIVED_RADIUS_FLOOR)"));
}

// ---------------------------------------------------------------------------
// (b) Inheritance: the three cases and the union case (Theorem 2.3).
// ---------------------------------------------------------------------------

fn certificate(enclosure: Box4, domain: Box4) -> RootCertificate {
    RootCertificate {
        root: mid4(&enclosure),
        enclosure,
        domain,
    }
}

#[test]
fn inheritance_three_cases_on_manufactured_boxes() {
    // R = [0.4, 0.6]^4, valid on the unit domain X.
    let cert = certificate(box4(0.4, 0.6), unit_box());

    // Case 1: R ⊆ Y.
    assert_eq!(inherit(&cert, &box4(0.3, 0.7)), RootInheritance::Unique);
    // Case 2: R ∩ Y = ∅.
    assert_eq!(inherit(&cert, &box4(0.0, 0.2)), RootInheritance::Absent);
    // Case 3: the straddle.
    assert_eq!(
        inherit(&cert, &box4(0.5, 0.8)),
        RootInheritance::ParentOwned
    );

    // The comparisons are outward-safe on the closed boundary: an enclosure
    // touching a child face is NOT unique (strict containment).
    assert_eq!(
        inherit(&cert, &box4(0.6, 0.9)),
        RootInheritance::ParentOwned
    );
    assert_eq!(
        inherit(&cert, &box4(0.2, 0.4)),
        RootInheritance::ParentOwned
    );
}

#[test]
fn inheritance_union_case_covers_exactly_one_root() {
    // Three children covering X = [0, 1]^4; only the middle child meets R, so
    // Theorem 2.3(4) puts exactly one root in the union and none elsewhere.
    let cert = certificate(box4(0.4, 0.6), unit_box());
    let children = [box4(0.0, 0.3), box4(0.3, 0.7), box4(0.7, 1.0)];
    let dispositions: Vec<RootInheritance> =
        children.iter().map(|child| inherit(&cert, child)).collect();
    assert_eq!(dispositions[0], RootInheritance::Absent);
    assert_eq!(dispositions[1], RootInheritance::Unique);
    assert_eq!(dispositions[2], RootInheritance::Absent);

    let meeting = children
        .iter()
        .enumerate()
        .filter(|(_, child)| inherit(&cert, child) != RootInheritance::Absent)
        .count();
    assert_eq!(meeting, 1, "exactly one child meets R");
}

// ---------------------------------------------------------------------------
// (c) resolve_straddle decides within k_max or parent-owns (Definition 2.5).
// ---------------------------------------------------------------------------

#[test]
fn resolve_straddle_decides_within_k_max_or_parent_owns() {
    // A cover with one containing child and one absent child is decided by the
    // comparisons alone (0 refinements, well within k_max = 2).
    let cert = certificate(box4(0.4, 0.6), unit_box());
    let decided = [box4(0.0, 0.3), box4(0.3, 0.7)];
    match resolve_straddle(&cert, &decided, 2) {
        Ownership::Unique { owner, absent } => {
            assert_eq!(owner, 1);
            assert_eq!(absent, vec![0]);
        }
        other => panic!("a single containing child owns the root: {other:?}"),
    }

    // A root on the shared face `u = 1/2`: both children straddle, so the root
    // is parent-owned and attached to the children meeting R, after at most
    // k_max steps. The verdict is deterministic and unchanged at k_max = 0.
    let shared = [
        [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]],
        [[0.5, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]],
    ];
    for k_max in [0usize, 1, 2] {
        match resolve_straddle(&cert, &shared, k_max) {
            Ownership::ParentOwned { attached, absent } => {
                assert_eq!(
                    attached,
                    vec![0, 1],
                    "both children meet R at k_max={k_max}"
                );
                assert!(absent.is_empty());
            }
            other => panic!("a shared-face root is parent-owned (k_max={k_max}): {other:?}"),
        }
    }

    // Two children both containing R (R degenerate on the shared face) can only
    // be parent-owned (Theorem 2.3 case 1 cannot hold for two children).
    let bothe = [box4(0.3, 0.7), box4(0.4, 0.6)];
    match resolve_straddle(&cert, &bothe, 2) {
        Ownership::ParentOwned { attached, .. } => assert_eq!(attached, vec![0, 1]),
        other => panic!("a doubly-contained root is parent-owned: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// (d) The root-identity rule.
// ---------------------------------------------------------------------------

#[test]
fn root_identity_rule_requires_domain_containment() {
    // c1's enclosure lies in c2's certified domain -> the same root by the rule.
    let c1 = certificate(box4(0.40, 0.50), box4(0.0, 0.6));
    let c2 = certificate(box4(0.50, 0.60), box4(0.4, 1.0));
    assert!(same_root(&c1, &c2));
    assert!(same_root(&c2, &c1), "the rule is symmetric");

    // Neither enclosure lies in the other's domain -> not the same root.
    let c3 = certificate(box4(0.10, 0.20), box4(0.0, 0.3));
    let c4 = certificate(box4(0.80, 0.90), box4(0.7, 1.0));
    assert!(!same_root(&c3, &c4));
    assert!(!same_root(&c4, &c3));
}

// ---------------------------------------------------------------------------
// (e) Seeded contraction certifies an interface root child-clamping loses.
// ---------------------------------------------------------------------------

#[test]
fn seeded_contraction_certifies_an_interface_root_child_clamping_loses() {
    let pair = CirclePair;
    let direction = [1.0_f64, 0.0, 0.0, 0.0];
    let cell = [[0.2, 0.8]; 4];
    // The landed contraction certifies the critical root on this box.
    let contracted = contract_square4(&pair, direction, &cell, config());
    assert!(
        contracted.certified,
        "the root box certifies: {contracted:?}"
    );

    // The certificate's enclosure is the certified contraction box; the root
    // (u = 1/2) lies on the interface of the half-cell child.
    let cert = RootCertificate {
        root: mid4(&contracted.domain),
        enclosure: contracted.domain,
        domain: cell,
    };

    // Child-clamping the inflated enclosure collapses the interface axis to its
    // boundary and no containment can close (the strict-interior test fails).
    let child: Box4 = [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let inflated = atlas::characteristic::inflate_enclosure(&cert, 0.1);
    let clamped = clamp(&inflated, &child);
    let clamped_outcome = contract_square4(&pair, direction, &clamped, config());
    assert!(
        !clamped_outcome.certified,
        "the child-clamped box cannot certify an interface root: {clamped_outcome:?}"
    );

    // The unclamped A3 seeded contraction certifies the same root.
    let seeded = contract_square4_seeded(&pair, direction, &cert, config());
    assert!(
        seeded.certified,
        "the unclamped seeded contraction certifies the interface root: {seeded:?}"
    );
    for axis in 0..4 {
        assert!(
            seeded.domain[axis][0] <= 0.5 && 0.5 <= seeded.domain[axis][1],
            "the seeded contraction contains the interface root: {seeded:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// FACE-MEMO audit (bounded): the canonical split is bitwise-stable.
// ---------------------------------------------------------------------------

#[test]
fn face_memo_shared_face_audit() {
    // The subdivision recursion splits with `shifted_split`, which hands both
    // siblings the SAME `cut` value, so the shared face coordinate is bitwise
    // identical. The hypothesis that sibling boxes compute their shared face by
    // different float expressions is refuted on this path: no key
    // canonicalization or expression alignment is required.
    let (low, high, shifted) = shifted_split(&unit_box(), &[]);
    assert!(!shifted, "the unit box splits at its midpoint");
    let axis = 0usize; // the canonical widest axis of the unit box
    assert_eq!(
        low[axis][1].to_bits(),
        high[axis][0].to_bits(),
        "siblings share the bitwise split coordinate"
    );
    for other in 1..4 {
        assert_eq!(low[other], high[other], "the free axes are bitwise equal");
    }

    // The memo therefore hits on the sibling shared face: the landed device has
    // no expression-divergence bug on the subdivision path.
    let pair = CrossPair;
    let (_, census) = seed_pair_over_leaves(&[low, high], |leaf| seed_pair(&pair, leaf, config()))
        .expect("the sibling pair certifies");
    assert!(
        census.seeds.face_memo_hits > 0,
        "the sibling shared face must be replayed: {census:?}"
    );
    assert_eq!(
        census.seeds.face_memo_hits + census.seeds.face_memo_misses,
        census.seeds.faces_solved,
        "every face is a hit or a miss"
    );
}

// ---------------------------------------------------------------------------
// (f) A refused incident region keeps the class Tentative while U(c) > 0.
// ---------------------------------------------------------------------------

#[test]
fn refused_incident_region_is_tentative_while_unresolved() {
    // The `u = 1/2` face of the low half-cell carries one interior root, so its
    // quota is the interior multiplicity 2 while only one incident leaf is
    // known: parity is incomplete.
    let cell: Box4 = [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let mut ledger = ComponentLedger::new();
    let seed = root_seed(1, &cell, [0.5, 0.5, 0.5, 0.5]);

    // With a terminal (fully certified) incident set the parity failure is a
    // genuine violation.
    let vertex = ledger.add_root(&seed, &cell);
    assert_eq!(
        ledger.state_of(vertex),
        ComponentState::Violation,
        "U(c) = 0 and I(c) < Q(c) is a genuine violation"
    );

    // A refused (non-terminal) incident region increments U(c): the class is
    // Tentative, not a violation.
    ledger.mark_unresolved(&[vertex]);
    assert_eq!(ledger.unresolved_incidents(vertex), 1);
    assert_eq!(ledger.state_of(vertex), ComponentState::Tentative);
    assert_eq!(ledger.finish(), Ok(()), "a Tentative class never refuses");

    // The same routing through a leaf boundary outcome (`b >= 4` is the
    // non-terminal leaf shape), exactly as `seed_pair_over_leaves_configured`
    // reaches it.
    let mut ledger = ComponentLedger::new();
    let outcome = BoundaryOutcome {
        seeds: vec![seed.clone()],
        faces_solved: 8,
        boundary_roots_certified: 4,
        ..BoundaryOutcome::default()
    };
    ledger.observe_leaf(&cell, &outcome);
    let vertex = ledger.add_root(&seed, &cell);
    assert_eq!(ledger.unresolved_incidents(vertex), 1);
    assert_eq!(ledger.state_of(vertex), ComponentState::Tentative);
}

// ---------------------------------------------------------------------------
// (g) I(c) > Q(c) is a Violation regardless of U(c).
// ---------------------------------------------------------------------------

#[test]
fn incident_over_quota_is_violation_regardless() {
    // An outer-boundary root has quota 1; two incident leaves over-count it.
    let cell = unit_box();
    let seed = root_seed(0, &cell, [0.0, 0.5, 0.5, 0.5]);
    let mut ledger = ComponentLedger::new();
    let vertex = ledger.add_root(&seed, &cell);
    let _ = ledger.add_root(&seed, &cell);
    assert_eq!(ledger.unresolved_incidents(vertex), 0);
    assert_eq!(ledger.state_of(vertex), ComponentState::Violation);

    // Even with a non-terminal incident region, I(c) > Q(c) stays a Violation.
    ledger.mark_unresolved(&[vertex]);
    assert!(ledger.unresolved_incidents(vertex) > 0);
    assert_eq!(ledger.state_of(vertex), ComponentState::Violation);
    assert!(matches!(
        ledger.finish(),
        Err(LedgerRefusal::ParityViolation { .. })
    ));
}

// ---------------------------------------------------------------------------
// (h) Complete requires all three conditions.
// ---------------------------------------------------------------------------

#[test]
fn complete_requires_all_three_conditions() {
    let low: Box4 = [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let high: Box4 = [[0.5, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let mut ledger = ComponentLedger::new();
    let a = ledger.add_root(&root_seed(1, &low, [0.5, 0.5, 0.5, 0.5]), &low);
    let b = ledger.add_root(&root_seed(0, &high, [0.5, 0.5, 0.5, 0.5]), &high);
    assert_eq!(a, b, "the shared root is one vertex");

    // I(c) = Q(c) = 2 and U(c) = 0: Complete.
    assert_eq!(ledger.state_of(a), ComponentState::Complete);
    assert_eq!(ledger.finish(), Ok(()));

    // Failing the U(c) = 0 premise alone drops it to Tentative.
    ledger.mark_unresolved(&[a]);
    assert_eq!(ledger.state_of(a), ComponentState::Tentative);
}

// ---------------------------------------------------------------------------
// (i) The candidate-0 acceptance check.
// ---------------------------------------------------------------------------

#[test]
fn candidate_0_reclassification_acceptance_check() {
    // The candidate-0-class datum: one certified interior face root
    // (I(c) = 1, Q(c) = 2) whose parity violation was observed while an
    // incident region was still non-terminal. Under LEDGER-2 it reclassifies to
    // Tentative iff U(c) > 0 AT THE MOMENT IT FIRED.
    let cell: Box4 = [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let seed = root_seed(1, &cell, [0.5, 0.5, 0.5, 0.5]);
    let mut ledger = ComponentLedger::new();
    let vertex = ledger.add_root(&seed, &cell);

    // The non-terminal region is present when the parity check fires.
    ledger.mark_unresolved(&[vertex]);
    assert!(ledger.unresolved_incidents(vertex) > 0);
    assert_eq!(
        ledger.state_of(vertex),
        ComponentState::Tentative,
        "candidate 0 reclassifies to Tentative: U(c) > 0 at the firing"
    );
    assert_eq!(
        ledger.finish(),
        Ok(()),
        "a Tentative candidate-0 class raises no violation"
    );

    // The converse (the stop condition): U(c) = 0 would make it genuine.
    let mut genuine = ComponentLedger::new();
    let vertex = genuine.add_root(&seed, &cell);
    assert_eq!(genuine.state_of(vertex), ComponentState::Violation);
    assert!(genuine.finish().is_err(), "U(c) = 0 would be genuine");
}

// ---------------------------------------------------------------------------
// (j) Verdict neutrality: the ledger never changes a SeedSet.
// ---------------------------------------------------------------------------

#[test]
fn ledger_is_verdict_neutral_on_landed_fixtures() {
    let pair = CrossPair;
    let low: Box4 = [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let high: Box4 = [[0.5, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let leaves = [low, high];

    let on =
        seed_pair_over_leaves_with_ledger(&leaves, |leaf| seed_pair(&pair, leaf, config()), true)
            .expect("the ledger-on pair certifies");
    let off =
        seed_pair_over_leaves_with_ledger(&leaves, |leaf| seed_pair(&pair, leaf, config()), false)
            .expect("the ledger-off pair certifies");

    assert_eq!(
        on.0.boundary, off.0.boundary,
        "the ledger must not change a boundary SeedSet"
    );
    assert_eq!(
        on.0.critical, off.0.critical,
        "the ledger must not change a critical SeedSet"
    );

    // A manufactured Tentative class (a refused incident region) is likewise
    // verdict-neutral: it never changes the certified set, only the state.
    let mut ledger = ComponentLedger::new();
    let vertex = ledger.add_root(&root_seed(1, &low, [0.5, 0.5, 0.5, 0.5]), &low);
    ledger.mark_unresolved(&[vertex]);
    assert_eq!(ledger.state_of(vertex), ComponentState::Tentative);
    assert_eq!(ledger.finish(), Ok(()));
}

// ---------------------------------------------------------------------------
// Source pins for the D+E devices.
// ---------------------------------------------------------------------------

#[test]
fn de_devices_are_source_pinned() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        // Segment 1.
        "pub struct RootCertificate",
        "pub enclosure: Box4",
        "pub domain: Box4",
        "pub enum RootInheritance",
        "pub enum Ownership",
        "pub fn inherit(certificate: &RootCertificate, child: &Box4)",
        "pub fn resolve_straddle(",
        "pub fn same_root(",
        "pub fn inflate_enclosure(",
        "pub fn contract_square4_seeded<P: CharacteristicPair>(",
        "fn critical_seed_from_certificate(",
        // Segment 2.
        "pub enum ComponentState",
        "Complete,",
        "Tentative,",
        "Violation,",
        "unresolved: Vec<usize>",
        "pub fn state_of(&mut self, id: usize)",
        "pub fn unresolved_incidents(&mut self, id: usize)",
        "self.unresolved[root] += 1;",
        "self.unresolved[ra] += self.unresolved[rb];",
    ] {
        assert!(
            source.contains(present),
            "the TOPO-LOCAL-DE device `{present}` must exist in characteristic.rs"
        );
    }

    // The consumer ledger stays verdict-neutral: the summary only reads the
    // finish verdict.
    let ledger = include_str!("../src/atlas/characteristic.rs");
    assert!(
        ledger.contains(
            "let (ledger_classes, ledger_parity_violations) = component_ledger_summary();"
        )
    );
}
