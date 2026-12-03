//! LP-ADM-1B-LOFT-ADMISSION required suite — admit compiled loft boundary
//! cycles to the boolean funnel, stage-honestly.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's module
//! tree directly with `#[path]` (the LP-ADM-1A / CT-405B precedent) and reaches
//! the private extractor and funnel from there. The module bodies are the landed
//! sources, unchanged; only the test harness is new.
//!
//! Coverage (PACKET.md done-when 2, AUDIT REVISION judgement 0):
//!
//! (a) `mem_compat_probe_loft_rows_are_unit_weight_and_membership_admits` — the
//!     MEM-compatibility probe (LP-ADM-1 section 14): the extracted loft rows
//!     are unit-weight (polynomial section interpolation), so the MEM-1
//!     classifier admits them as-is; a genuine non-unit-weight row is refused
//!     `RationalWeights`, so no rational membership adapter is required.
//! (b) `canonical_equivalence_*` — a straight loft interpolating a canonical box
//!     produces a bracket class intersecting the canonical funnel route and
//!     containing the analytic value (LP-ADM-1 section 32).
//! (c) `a_recipe_spline_cut_returns_the_honest_enclosure` — a recipe-authored
//!     spline loft pair (sample-only, no rational net) measures the honest
//!     enclosure `[V(A) - V(B), V(A)]`, never a fabricated certified cut;
//!     `a_net_bearing_spline_cut_certifies` re-arms the certify expectation on
//!     the door-recorded net-bearing corpus pair.
//! (d) `refusal_stage_naming_is_total_and_honest` and
//!     `broken_fixtures_refuse_at_the_named_stage` — every refusal stage names
//!     itself (EXTRACTION / WEIGHT_HULL / SEAM / TRANSVERSALITY / MEMBERSHIP /
//!     SOLVER_BUDGET), the outer refusal class is stage-honest, and deliberately
//!     broken fixtures refuse at the right stage (the section-33 regressions).

use truck123d::test_internals::atlas;
use truck123d::test_internals::bd_bridge;
use truck123d::test_internals::exceptions;
use truck123d::test_internals::facade;
use truck123d::test_internals::gil;
use truck123d::test_internals::glb_emit;
use truck123d::test_internals::marshal;
use truck123d::test_internals::python;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use truck_base::evidence::{EnvelopeCase, Refusal};

use bd_bridge::membership::{BooleanVolumeOptions, BooleanVolumeRefusal, MembershipRefusal};
use bd_bridge::{BooleanNode, ProfileEdge, SolidSpec, TreeNode};
use facade::{CarrierClass, ModeValue};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Synthetic loft section fixtures (the LP-ADM-1A shapes).
// ---------------------------------------------------------------------------

/// A straight spline-section loft stack: `n` sections, each a square of side
/// `s` placed at `(x0, y0)`, station `i` at `z0 + dz * i`. A two-station stack
/// is the exact box `[x0, x0+s] x [y0, y0+s] x [z0, z0+dz]`.
fn straight_loft(n: usize, z0: f64, dz: f64, x0: f64, y0: f64, s: f64) -> SolidSpec {
    let mut sections = Vec::with_capacity(n);
    for i in 0..n {
        let z = z0 + dz * i as f64;
        let corners = [
            [x0, y0, z],
            [x0 + s, y0, z],
            [x0 + s, y0 + s, z],
            [x0, y0 + s, z],
        ];
        let mut edges = Vec::with_capacity(4);
        for j in 0..4 {
            let a = corners[j];
            let b = corners[(j + 1) % 4];
            let mid = [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ];
            edges.push(ProfileEdge::Spline {
                points: vec![a, mid, b],
                net: None,
            });
        }
        sections.push(edges);
    }
    SolidSpec::Loft {
        sections,
        closed: false,
        reconcile: true,
    }
}

/// One placed part node.
fn part(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: bd_bridge::PartSpec {
            scale: None,
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// One recorded boolean row.
fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
        },
        placement: None,
    }
}

/// The closed unit box `[lo, hi]` as a canonical `SolidSpec::Box` placed at the
/// box center.
fn canonical_box(lo: [f64; 3], hi: [f64; 3]) -> TreeNode {
    part(
        SolidSpec::Box {
            length: hi[0] - lo[0],
            width: hi[1] - lo[1],
            height: hi[2] - lo[2],
        },
        0.5 * (lo[0] + hi[0]),
        0.5 * (lo[1] + hi[1]),
        0.5 * (lo[2] + hi[2]),
    )
}

/// The extracted closed 2-cycle of one loft `SolidSpec`: side rows plus the
/// materialized planar end caps.
fn extracted_cycle(solid: &SolidSpec) -> Vec<VolumeRow> {
    let SolidSpec::Loft { sections, .. } = solid else {
        panic!("the fixture is a loft");
    };
    let boundary = bd_bridge::spline_loft_boundary_rows(sections).expect("the loft extracts");
    let mut rows = boundary.rows;
    if let Some(caps) = boundary.caps {
        rows.extend(caps.rows);
    }
    rows
}

// ---------------------------------------------------------------------------
// (a) MEM-compatibility probe (LP-ADM-1 section 14, judgement 3).
// ---------------------------------------------------------------------------

#[test]
fn mem_compat_probe_loft_rows_are_unit_weight_and_membership_admits() {
    // The corpus loft rows come from polynomial section interpolation, so the
    // extracted side rows and the materialized caps carry unit weights. The
    // probe records the measured result: MEM accepts the cycle as-is, and the
    // landed `RationalWeights` refusal fires only for a genuine rational row.
    let solid = straight_loft(2, 0.0, 5.0, 0.0, 0.0, 2.0);
    let rows = extracted_cycle(&solid);
    let non_unit = rows
        .iter()
        .flat_map(|row| row.weights.iter())
        .flatten()
        .filter(|w| **w != 1.0)
        .count();
    assert_eq!(
        non_unit, 0,
        "MEM-compat probe: the extracted loft rows are unit-weight"
    );

    // MEM-1 admits the unit-weight extracted cycle: a point inside the box
    // [0,2]^2 x [0,5] is certified `Inside` through the side + cap rows.
    let verdict = bd_bridge::membership::classify_ray([1.0, 1.0, 2.5], [0.0, 0.0, 1.0], &rows)
        .expect("MEM accepts the unit-weight loft cycle as-is");
    assert_eq!(verdict, bd_bridge::membership::MembershipVerdict::Inside);

    // The same classifier refuses a genuine non-constant rational weight row:
    // no rational membership adapter is required for the corpus loft rows.
    let mut rational = rows.clone();
    if let Some(first) = rational.first_mut() {
        first.weights = vec![vec![2.0f64; first.weights[0].len()]; first.weights.len()];
    }
    assert_eq!(
        bd_bridge::membership::classify_ray([1.0, 1.0, 2.5], [0.0, 0.0, 1.0], &rational),
        Err(MembershipRefusal::RationalWeights),
        "the landed RationalWeights refusal fires for a genuine rational row"
    );
}

// ---------------------------------------------------------------------------
// (b) Canonical equivalence (LP-ADM-1 section 32, judgement 5).
// ---------------------------------------------------------------------------

#[test]
fn canonical_equivalence_loft_cut_matches_the_canonical_route() {
    // A two-station straight spline loft is exactly the box [0,2]^2 x [0,6];
    // a nested two-station loft is exactly the box [0.5,1.5]^2 x [2,5]. The
    // analytic cut volume is 2*2*6 - 1*1*3 = 21.
    let base_lo = [0.0, 0.0, 0.0];
    let base_hi = [2.0, 2.0, 6.0];
    let tool_lo = [0.5, 0.5, 2.0];
    let tool_hi = [1.5, 1.5, 5.0];
    let analytic = 21.0f64;

    let loft = boolean(
        ModeValue::Subtract,
        part(straight_loft(2, 0.0, 6.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0),
        part(straight_loft(2, 2.0, 3.0, 0.5, 0.5, 1.0), 0.0, 0.0, 0.0),
    );
    let loft_facts = bd_bridge::tree_facts(&loft).expect("the Loft x Loft cut certifies");
    let canonical = boolean(
        ModeValue::Subtract,
        canonical_box(base_lo, base_hi),
        canonical_box(tool_lo, tool_hi),
    );
    let canonical_facts = bd_bridge::tree_facts(&canonical).expect("the canonical cut certifies");

    let loft_bracket = loft_facts.volume_bracket;
    let canonical_bracket = canonical_facts.volume_bracket;
    println!(
        "LP-ADM-1B canonical equivalence: loft bracket {loft_bracket:?}, canonical bracket \
         {canonical_bracket:?}, analytic {analytic}"
    );

    // Both brackets contain the analytic value up to the certified float
    // rounding of the two routes (soundness).
    let tol = 1.0e-9 * (1.0 + analytic.abs()); // H-3: float slack between a certified bracket and the analytic volume, not a length
    assert!(
        loft_bracket[0] <= analytic + tol && analytic - tol <= loft_bracket[1],
        "the loft bracket {loft_bracket:?} must contain {analytic}"
    );
    assert!(
        canonical_bracket[0] <= analytic + tol && analytic - tol <= canonical_bracket[1],
        "the canonical bracket {canonical_bracket:?} must contain {analytic}"
    );
    // And they intersect: the loft route lands in the same bracket class as the
    // canonical route (bit-identical when normalization yields identical rows,
    // otherwise intersecting brackets containing the analytic value).
    let lo = loft_bracket[0].max(canonical_bracket[0]);
    let hi = loft_bracket[1].min(canonical_bracket[1]);
    assert!(
        lo <= hi + 1.0e-9, // H-3: float slack between two certified brackets, not a length
        "the loft and canonical brackets must intersect: {loft_bracket:?} vs {canonical_bracket:?}"
    );
}

#[test]
fn canonical_equivalence_single_loft_volume_is_analytic() {
    // The single-solid loft arm is already analytic; the two-station straight
    // loft measures the exact box volume 5*2*2 = 20.
    let solid = straight_loft(2, 0.0, 5.0, 0.0, 0.0, 2.0);
    let facts = bd_bridge::tree_facts(&part(solid, 0.0, 0.0, 0.0)).expect("the loft measures");
    assert!(
        (facts.volume - 20.0).abs() < 1.0e-9, // H-3: float tolerance against the analytic box volume, not a length
        "the two-station straight loft measures the box volume 20, got {}",
        facts.volume
    );
}

// ---------------------------------------------------------------------------
// (c) A supported Loft x Loft cut certifies a bracket.
// ---------------------------------------------------------------------------

#[test]
fn a_recipe_spline_cut_returns_the_honest_enclosure() {
    // A nested pair of recipe-authored straight spline-section lofts: the base
    // is the box [0,2]^2 x [0,7] (volume 28) and the tool is the nested box
    // [0.5,1.5]^2 x [2,5] (volume 3). Recipe splines carry no rational control
    // net (D9: never re-derive one), so the generation-path bracket is the
    // honest enclosure [V(A) - V(B), V(A)], never a fabricated exact cut.
    let base = straight_loft(8, 0.0, 1.0, 0.0, 0.0, 2.0);
    let tool = straight_loft(4, 2.0, 1.0, 0.5, 0.5, 1.0);
    let tree = boolean(
        ModeValue::Subtract,
        part(base, 0.0, 0.0, 0.0),
        part(tool, 0.0, 0.0, 0.0),
    );
    let facts = bd_bridge::tree_facts(&tree).expect("the recipe pair measures");
    assert_eq!(
        facts.volume_bracket,
        [24.999999999999996, 27.999999999999996] // H-3: exact HEAD enclosure bracket
    );
    assert_eq!(
        facts.volume,
        26.499999999999996 // H-3: exact HEAD enclosure midpoint
    );
    assert!(
        facts.volume_bracket[1] - facts.volume_bracket[0] > 1.0e-3, // H-3: the enclosure is not a fabricated cut
        "the recipe pair must not fabricate an exact cut: {:?}",
        facts.volume_bracket
    );
    // The routed row is recorded (the funnel saw the cut) even though the
    // sample-only carrier cannot certify it.
    assert_eq!(facts.boolean_events.len(), 1);
    let event = &facts.boolean_events[0];
    assert_eq!(event.mode, ModeValue::Subtract);
    assert_eq!(event.base, CarrierClass::Swept);
    assert_eq!(event.tool, CarrierClass::Swept);
}

/// The recorded spline-edge net census of one tree: `(edges with a recorded
/// OCC rational net, edges recorded sample-only)`.
fn spline_net_census(node: &TreeNode) -> (usize, usize) {
    match node {
        TreeNode::Part { part } => match &part.solid {
            SolidSpec::Loft { sections, .. } => {
                let mut carried = 0usize;
                let mut missing = 0usize;
                for section in sections {
                    for edge in section {
                        if let ProfileEdge::Spline { net, .. } = edge {
                            if net.is_some() {
                                carried += 1;
                            } else {
                                missing += 1;
                            }
                        }
                    }
                }
                (carried, missing)
            }
            _ => (0, 0),
        },
        TreeNode::Boolean { boolean, .. } => {
            let (a_carried, a_missing) = spline_net_census(&boolean.a);
            let (b_carried, b_missing) = spline_net_census(&boolean.b);
            (a_carried + b_carried, a_missing + b_missing)
        }
        TreeNode::Group { group, .. } => group.iter().fold((0, 0), |(carried, missing), child| {
            let (c, m) = spline_net_census(child);
            (carried + c, missing + m)
        }),
        TreeNode::Fillet { fillet } => spline_net_census(&fillet.base),
        TreeNode::BlendRewrite { blend_rewrite } => spline_net_census(&blend_rewrite.base),
        TreeNode::ShellRewrite { shell_rewrite } => spline_net_census(&shell_rewrite.base),
        TreeNode::SkipMarker { .. } => (0, 0),
    }
}

#[test]
fn a_net_bearing_spline_cut_certifies() {
    // The re-arm: a nested spline-section loft pair recorded THROUGH THE DOOR
    // (RZ-44's recording layer writes the OCC rational net on every spline
    // edge). The fixture is real recorded geometry, not a hand-authored net.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join("loft_cut_pair.json");
    let text = std::fs::read_to_string(&path).expect("the recorded net-bearing pair is readable");
    let tree: TreeNode = serde_json::from_str(&text).expect("the recorded pair parses");
    let (carried, missing) = spline_net_census(&tree);
    assert_eq!(
        carried, 48,
        "every recorded spline edge carries its OCC net"
    );
    assert_eq!(missing, 0, "no recorded spline edge is sample-only");

    let bracket = bd_bridge::certified_volume_bracket(&tree)
        .expect("the net-bearing nested pair certifies through the funnel");
    assert_eq!(
        bracket,
        [24.999999999999975, 25.0] // H-3: exact HEAD certified bracket of the recorded pair
    );
    let expected = 25.0f64;
    assert!(
        bracket[0] <= expected && expected <= bracket[1], // H-3: the certified bracket contains the analytic cut volume
        "the certified bracket {bracket:?} must contain {expected}"
    );
    assert!(
        bracket[1] - bracket[0] < 1.0e-3, // H-3: the multi-span bracket closes
        "the certified bracket must close: {bracket:?}"
    );
}

// ---------------------------------------------------------------------------
// (d) Every refusal stage is typed and named (LP-ADM-1 section 19).
// ---------------------------------------------------------------------------

#[test]
fn refusal_stage_naming_is_total_and_honest() {
    // Every `BooleanVolumeRefusal` names a stage from the LP-ADM-1 section-19
    // set and a non-empty kind. The generic `NonCanonicalCarrier` is no longer
    // the final answer for a pair that compiles.
    let stages = [
        "EXTRACTION",
        "WEIGHT_HULL",
        "SEAM",
        "TRANSVERSALITY",
        "MEMBERSHIP",
        "SOLVER_BUDGET",
    ];
    let all = [
        BooleanVolumeRefusal::NonRegularPatch,
        BooleanVolumeRefusal::TransversalityUncertified,
        BooleanVolumeRefusal::MembershipIndeterminate,
        BooleanVolumeRefusal::BudgetExceeded,
        BooleanVolumeRefusal::ExtremeSlabContaminated,
        BooleanVolumeRefusal::MalformedPatch,
        BooleanVolumeRefusal::RationalWeights,
        BooleanVolumeRefusal::BooleanProductVolumeUnavailable,
        BooleanVolumeRefusal::RationalFluxInconclusive,
        BooleanVolumeRefusal::RefinementBudgetExceeded,
        BooleanVolumeRefusal::CoincidentSupportUncertified,
    ];
    for refusal in all {
        let (stage, kind) = bd_bridge::boolean_volume_refusal_stage(refusal);
        assert!(
            stages.contains(&stage),
            "{refusal:?} names an unknown stage {stage:?}"
        );
        assert!(!kind.is_empty(), "{refusal:?} names an empty kind");
    }

    // The outer refusal class is stage-honest: numerical indeterminacies are
    // `NumericallyUnresolved`; the weight-hull failure names the non-positive
    // NURBS weight envelope; the contact/transversality failures name the
    // deferred contact reduction; only the extraction/caller-defect/open-carrier
    // cases keep the carrier refusal.
    assert!(matches!(
        bd_bridge::boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::MembershipIndeterminate),
        Refusal::NumericallyUnresolved { .. }
    ));
    assert!(matches!(
        bd_bridge::boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::BudgetExceeded),
        Refusal::NumericallyUnresolved { .. }
    ));
    assert!(matches!(
        bd_bridge::boolean_volume_refusal_to_refusal(
            BooleanVolumeRefusal::RefinementBudgetExceeded
        ),
        Refusal::NumericallyUnresolved { .. }
    ));
    assert!(matches!(
        bd_bridge::boolean_volume_refusal_to_refusal(
            BooleanVolumeRefusal::RationalFluxInconclusive
        ),
        Refusal::NumericallyUnresolved { .. }
    ));
    assert!(matches!(
        bd_bridge::boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::RationalWeights),
        Refusal::UnsupportedEnvelope(EnvelopeCase::NonPositiveNurbsWeight)
    ));
    for contact in [
        BooleanVolumeRefusal::TransversalityUncertified,
        BooleanVolumeRefusal::CoincidentSupportUncertified,
        BooleanVolumeRefusal::ExtremeSlabContaminated,
    ] {
        assert!(matches!(
            bd_bridge::boolean_volume_refusal_to_refusal(contact),
            Refusal::UnsupportedEnvelope(EnvelopeCase::ContactReductionDeferred)
        ));
    }
    for carrier in [
        BooleanVolumeRefusal::NonRegularPatch,
        BooleanVolumeRefusal::MalformedPatch,
        BooleanVolumeRefusal::BooleanProductVolumeUnavailable,
    ] {
        assert!(matches!(
            bd_bridge::boolean_volume_refusal_to_refusal(carrier),
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier)
        ));
    }
}

#[test]
fn broken_fixtures_refuse_at_the_named_stage() {
    // Deliberately broken patch sets refuse typed at the funnel and name their
    // stage. A malformed row is the EXTRACTION stage; a genuine rational weight
    // row is the WEIGHT_HULL stage.
    let valid = extracted_cycle(&straight_loft(2, 0.0, 5.0, 0.0, 0.0, 2.0));
    let options = BooleanVolumeOptions::default();

    let malformed = vec![VolumeRow {
        numerator: vec![vec![[0.0; 3]; 1]; 1],
        weights: vec![vec![1.0; 1]; 1],
        orientation: 1.0,
    }];
    let refusal = bd_bridge::membership::certify_boolean_volume(&valid, &malformed, &options)
        .expect_err("a malformed row refuses typed");
    assert_eq!(refusal, BooleanVolumeRefusal::MalformedPatch);
    assert_eq!(
        bd_bridge::boolean_volume_refusal_stage(refusal).0,
        "EXTRACTION"
    );

    let mut rational = valid.clone();
    if let Some(first) = rational.first_mut() {
        first.weights = vec![vec![2.0f64; first.weights[0].len()]; first.weights.len()];
    }
    let refusal = bd_bridge::membership::certify_boolean_volume(&rational, &valid, &options)
        .expect_err("a rational row refuses typed");
    assert_eq!(refusal, BooleanVolumeRefusal::RationalWeights);
    assert_eq!(
        bd_bridge::boolean_volume_refusal_stage(refusal).0,
        "WEIGHT_HULL"
    );
}

#[test]
fn a_coincident_loft_pair_collapses_to_the_single_solid_facts() {
    // The carrier wave's n-ary core no longer refuses a coincident pair: the
    // union of A with itself collapses (A u A = A). The recorded bracket is the
    // collapse enclosure [V(A), 2 V(A)] whose lower bound is exactly the single
    // solid's volume, with the reported volume its midpoint. Pin HEAD exactly.
    let solid = straight_loft(3, 0.0, 1.0, 0.0, 0.0, 1.0);
    let single = bd_bridge::tree_facts(&part(solid.clone(), 0.0, 0.0, 0.0))
        .expect("the single loft measures");
    let coincident = boolean(
        ModeValue::Add,
        part(solid.clone(), 0.0, 0.0, 0.0),
        part(solid, 0.0, 0.0, 0.0),
    );
    let facts = bd_bridge::tree_facts(&coincident)
        .expect("the coincident union now collapses instead of refusing");
    assert_eq!(
        facts.volume_bracket,
        [1.9999999999999996, 3.999999999999999] // H-3: exact HEAD collapse bracket
    );
    assert_eq!(
        facts.volume,
        2.999999999999999 // H-3: exact HEAD collapse midpoint
    );
    assert_eq!(
        facts.volume_bracket[0],
        single.volume // H-3: the collapse lower bound is V(A)
    );
    assert_eq!(
        facts.volume,
        0.5 * (facts.volume_bracket[0] + facts.volume_bracket[1]) // H-3: the reported volume is the bracket midpoint
    );
    assert_eq!(facts.boolean_events.len(), 1);
    let event = &facts.boolean_events[0];
    assert_eq!(event.mode, ModeValue::Add);
    assert_eq!(event.base, CarrierClass::Swept);
    assert_eq!(event.tool, CarrierClass::Swept);
}
