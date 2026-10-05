//! LP-DISJOINT-ROUTE-1 required suite — trace one certified-disjoint pair from
//! its certificate to `projection_refused`, and pin the decision.
//!
//! The packet's pre-made decision has two branches. This suite pins the SECOND:
//! the curve-free close's precondition is legitimately unmet on the monocoque
//! corpus, because the 84 `seed_certified_pairs` are NOT certified-disjoint.
//! They carry NON-EMPTY certified contact seed sets (`seed_leaf_certified > 0`),
//! so `route_certified_seed_pair` returns `Project`; the projection stage then
//! finds no trace from those seeds and increments `projection_refused` via
//! `TubeRefusal::NoTrace`. The `seed_certified_curve_free_pairs` counter is 0
//! because the live increment site is the `Err(NoContactCurve)` arm, and no
//! pair on the row reaches it.
//!
//! The trace, end to end (candidate 8 of TOPO-ATLAS-A5-ACCEPT, the same corpus
//! row as CENSUS-7-MONOCOQUE):
//!
//! * the would-be disjointness certificate: NONE. The hull gate did NOT certify
//!   (`hull_sep_diag candidate=8 depth=never ... gate=false`), and `net_gap`
//!   (`1.169708e1`) is the landed diagnostic, never a certificate.
//! * the seed close check: `pair_projection_census_body` calls
//!   `route_certified_seed_pair(seeds.boundary.is_empty(),
//!   seeds.critical.is_empty(), ...)`. For a certified leaf
//!   (`seed_leaf_certified > 0`) the union is non-empty, so the FIRST predicate
//!   (`boundary.is_empty() && critical.is_empty()`) is false and the route is
//!   `Project`.
//! * the stage routing after the seed stage: `seed_curve_free` stays false, so
//!   the projection stage is consulted and the seed set is routed into it.
//! * the projection refusal site: `project_pair_tubes_staged` returns
//!   `Err(TubeRefusal::NoTrace)` when `census.traces == 0`; the caller counts it
//!   at the `_ => census.projection_refused += 1` arm.
//!
//! Structural finding (why the certified-arm close is unreachable): in
//! `seed_pair_over_leaves_configured`, a leaf whose `SeedSet` has EMPTY
//! `boundary` and `critical` is diverted to `seed_leaf_excluded` and `continue`s
//! BEFORE `seed_leaf_certified += 1`; the pair returns `Ok` only when
//! `seed_leaf_certified > 0`. Therefore an `Ok` certified union is ALWAYS
//! non-empty, and the `CurveFree` branch inside the certified `Ok` arm
//! (`route_certified_seed_pair(...) == SeedPairRoute::CurveFree`) can never
//! fire. The only live curve-free increment is the `Err(NoContactCurve)` arm.
//! This is benign (the landing's `certified:curve_free` semantics are preserved
//! through the `NoContactCurve` arm), but it is the reason the packet's
//! "certified-disjoint pairs close curve-free" phrasing reads as never having
//! fired: the population it names does not exist on this row.
//!
//! Scope guard: this is a decision brief, not a change. No certificate is
//! widened, no disjointness proof weakened, the certification chain is frozen,
//! and the non-disjoint routing is byte-identical.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-SEED-CLOSE-1 / LP-DIAG-1 /
//! LP-ADM-2P precedent). The route decision, the certified-disjoint predicate
//! and the census merge are not `cfg(not(test))`-gated, so they are driven
//! directly here; the production wiring is pinned by source.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
}

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use bd_bridge::membership::{
    CURVE_FREE_VERDICT, PairProjectionCensus, SeedPairRoute, merge_pair_census,
    route_certified_seed_pair, seed_pair_is_certified_disjoint,
};

// ---------------------------------------------------------------------------
// (i) The certified-disjoint routing trace is observable: the predicate and the
// close check are fixture-reachable, and an empty certified pair closes.
// ---------------------------------------------------------------------------

#[test]
fn certified_disjoint_route_is_fixture_reachable() {
    // The mechanical predicate and the close check are reachable directly.
    assert!(seed_pair_is_certified_disjoint(1, 1, 0));
    assert_eq!(
        route_certified_seed_pair(true, true, 1, 1, 0),
        SeedPairRoute::CurveFree,
        "an empty certified seed set closes curve-free"
    );
    assert_eq!(CURVE_FREE_VERDICT, "certified:curve_free");

    // Both production increment sites of the curve-free counter exist: the
    // certified `Ok` arm and the all-certified-empty `NoContactCurve` `Err` arm.
    let source = include_str!("../src/bd_bridge.rs");
    let increments = source
        .lines()
        .filter(|line| line.contains("census.seed_certified_curve_free_pairs += 1;"))
        .count();
    assert!(
        increments >= 2,
        "the curve-free counter must have both landed increment sites, found {increments}"
    );
}

// ---------------------------------------------------------------------------
// (ii) The post-decision labeling matches the contract: the Project route keeps
// the landed projection refusal, the CurveFree route renders the token.
// ---------------------------------------------------------------------------

#[test]
fn labeling_matches_the_contract() {
    // Non-disjoint (non-empty certified seed set): Project.
    assert_eq!(
        route_certified_seed_pair(false, false, 1, 0, 0),
        SeedPairRoute::Project
    );

    // The curve-free ledger token is the landed constant, rendered on the
    // certified / NoContactCurve arms.
    let source = include_str!("../src/bd_bridge.rs");
    assert!(source.contains("CURVE_FREE_VERDICT"));
    assert!(source.contains("refused:projection"));
}

// ---------------------------------------------------------------------------
// (iii) A non-disjoint pair's routing is UNCHANGED: the monocoque 84 route to
// projection, and the projection refusal site still counts them.
// ---------------------------------------------------------------------------

#[test]
fn non_disjoint_routing_is_unchanged() {
    // Candidate 8 of the monocoque row: seed_leaf_boxes=1, certified=1,
    // excluded_certified=0, refused=0. The certified leaf makes the union
    // non-empty, so the predicate fails and the route is Project.
    assert!(
        !seed_pair_is_certified_disjoint(1, 0, 0),
        "candidate 8's leaf census is not certified-disjoint"
    );
    assert_eq!(
        route_certified_seed_pair(false, false, 1, 0, 0),
        SeedPairRoute::Project,
        "a non-empty certified seed set keeps the landed projection route"
    );

    // The projection stage is still consulted on the landed arm and still
    // counts a non-Seed refusal into `projection_refused`.
    let source = include_str!("../src/bd_bridge.rs");
    let gate = source
        .find("let projection = if seed_curve_free {")
        .expect("the curve-free projection gate must exist");
    assert!(
        source[gate..].contains("project_pair_tubes_staged"),
        "the landed arm keeps the projection route"
    );
    let refusal_arm = source
        .find("census.projection_refused += 1;")
        .expect("the projection_refused increment arm must exist");
    assert!(refusal_arm > gate);

    // The projection refusal itself is `NoTrace` when no trace was produced;
    // the certified seed set is not a disjointness certificate.
    let no_trace = source
        .find("if census.traces == 0 {")
        .expect("the NoTrace refusal must exist");
    assert!(source[no_trace..].contains("TubeRefusal::NoTrace"));
}

// ---------------------------------------------------------------------------
// (iv) The certified-arm close is structurally unreachable, which is the exact
// reason the packet's "certified-disjoint" population never closes on the row.
// ---------------------------------------------------------------------------

#[test]
fn certified_arm_close_branch_is_structurally_unreachable() {
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    // A leaf with an empty seed set is diverted to `seed_leaf_excluded` and
    // `continue`s before the certified counter is touched.
    let empty_leaf = characteristic
        .find("if set.boundary.is_empty() && set.critical.is_empty() {")
        .expect("the empty-leaf diversion must exist");
    let certified_bump = characteristic[empty_leaf..]
        .find("census.seed_leaf_certified += 1;")
        .expect("the certified bump must follow the empty-leaf diversion")
        + empty_leaf;
    assert!(
        characteristic[empty_leaf..certified_bump].contains("continue;"),
        "the empty leaf must be diverted before the certified bump"
    );
    // The pair certifies (returns Ok) only when at least one leaf certified.
    let ok_gate = characteristic
        .find("if census.seed_leaf_certified > 0 {")
        .expect("the Ok certification gate must exist");
    assert!(
        characteristic[ok_gate..].contains("return Ok((union, census));"),
        "the certified Ok arm returns the union"
    );
    assert!(
        characteristic[ok_gate..].contains("boundary,"),
        "the certified union carries the non-empty boundary/critical sets"
    );
}

// ---------------------------------------------------------------------------
// (v) Determinism: the route is a pure function of the leaf census.
// ---------------------------------------------------------------------------

#[test]
fn route_is_deterministic() {
    for _ in 0..2 {
        for boxes in 0..6usize {
            for excluded in 0..=boxes {
                for refused in 0..=boxes {
                    for boundary_empty in [true, false] {
                        for critical_empty in [true, false] {
                            let first = route_certified_seed_pair(
                                boundary_empty,
                                critical_empty,
                                boxes,
                                excluded,
                                refused,
                            );
                            let second = route_certified_seed_pair(
                                boundary_empty,
                                critical_empty,
                                boxes,
                                excluded,
                                refused,
                            );
                            assert_eq!(first, second, "the route is a pure function of the census");
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// (vi) The decision's counters render on the door dump and merge additively.
// ---------------------------------------------------------------------------

#[test]
fn decision_counters_render_and_merge() {
    let source = include_str!("../src/bd_bridge.rs");
    let line = source
        .lines()
        .find(|line| line.contains("trace_projection candidate_pairs="))
        .expect("the trace_projection format string must be present");
    for field in [
        "projection_refused={}",
        "seed_certified_pairs={}",
        "seed_certified_curve_free_pairs={}",
        "seed_no_curve_pairs={}",
    ] {
        assert!(
            line.contains(field),
            "trace_projection must carry `{field}`"
        );
    }

    let mut acc = PairProjectionCensus::default();
    merge_pair_census(
        &mut acc,
        PairProjectionCensus {
            projection_refused: 84,
            seed_certified_pairs: 84,
            seed_certified_curve_free_pairs: 0,
            ..PairProjectionCensus::default()
        },
    );
    assert_eq!(acc.projection_refused, 84);
    assert_eq!(acc.seed_certified_pairs, 84);
    assert_eq!(acc.seed_certified_curve_free_pairs, 0);
}
