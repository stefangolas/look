//! LP-SEED-CLOSE-1 required suite — a certified-disjoint pair closes as
//! `certified:curve_free`; it does not route into projection to refuse
//! `NoTrace`.
//!
//! The mechanical certified-disjoint predicate is
//! `seed_leaf_excluded_certified >= seed_leaf_boxes - seed_leaf_refused` with
//! `seed_leaf_refused == 0` (the landed `NoContactCurve` accounting, expressed
//! as the packet's predicate). When the certified arm's seed set is EMPTY and
//! that predicate holds, the pair is closed curve-free: the projection stage is
//! skipped, it contributes no fragments and no traces, `seed_no_curve_pairs`
//! and `seed_certified_curve_free_pairs` increment, and the ledger verdict is
//! the new `certified:curve_free` token. A non-empty seed set, or an
//! empty-but-uncertified set, keeps the landed projection route.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-DIAG-1 / LP-ADM-2P / LP-E5
//! precedent). The route decision and the certified-disjoint predicate are not
//! `cfg(not(test))`-gated, so they are driven directly here; the production
//! wiring of the route onto the `cfg(not(test))` per-pair body is pinned by
//! source.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! * (i) `certified_disjoint_empty_pair_closes_curve_free` — the empty
//!   certified seed set closes `certified:curve_free` and the projection stage
//!   is never consulted (source-pinned on the `if seed_curve_free` gate);
//! * (ii) `uncertified_leaves_keep_the_landed_route` — a pair with contact
//!   whose leaves are not all certifiably excluded keeps the landed route
//!   (equal-or-grown iron rule);
//! * (iii) `nonempty_seeds_route_to_projection` — a non-empty seed set routes
//!   to projection exactly as landed;
//! * (iv) `ledger_renders_the_curve_free_verdict_and_counter` — the ledger
//!   renders the new verdict token and the counter merges additively;
//! * (v) `route_is_deterministic` — repeated runs are identical;
//! * (vi) `seed_no_curve_pairs_renders_on_the_door_dump` — `seed_no_curve_pairs`
//!   (and the new counter) render on the `trace_projection` line.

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
// (i) A certified-disjoint pair (all leaves exclusion-certified, empty seed
// set) closes `certified:curve_free` and never consults projection.
// ---------------------------------------------------------------------------

#[test]
fn certified_disjoint_empty_pair_closes_curve_free() {
    // Every consumed leaf is certified-excluded (3 of 3) and none refused:
    // the emptiness is CERTIFIED, so the mechanical predicate holds.
    assert!(seed_pair_is_certified_disjoint(3, 3, 0));
    assert_eq!(
        route_certified_seed_pair(true, true, 3, 3, 0),
        SeedPairRoute::CurveFree,
        "an empty certified seed set closes curve-free"
    );
    assert_eq!(CURVE_FREE_VERDICT, "certified:curve_free");

    // The projection stage is NEVER consulted for the curve-free route: the
    // `if seed_curve_free` arm is empty of the projection call, and the landed
    // arm still carries it.
    let source = include_str!("../src/bd_bridge.rs");
    let start = source
        .find("let projection = if seed_curve_free {")
        .expect("the curve-free projection gate must exist");
    let split = source[start..]
        .find("} else {")
        .expect("the landed projection arm must follow the gate")
        + start;
    let curve_free_arm = &source[start..split];
    assert!(
        !curve_free_arm.contains("project_pair_tubes_staged"),
        "the curve-free arm must not consult the projection stage"
    );
    assert!(
        source[split..].contains("project_pair_tubes_staged"),
        "the landed arm keeps the projection route"
    );
}

// ---------------------------------------------------------------------------
// (ii) A pair with contact whose leaves are NOT all certifiably excluded keeps
// the landed route (the equal-or-grown iron rule).
// ---------------------------------------------------------------------------

#[test]
fn uncertified_leaves_keep_the_landed_route() {
    // An empty set that is NOT certified (a leaf carried a seed or was not
    // exclusion-certified) must not close.
    assert!(!seed_pair_is_certified_disjoint(3, 1, 0));
    assert_eq!(
        route_certified_seed_pair(true, true, 3, 1, 0),
        SeedPairRoute::Project
    );

    // A refusing leaf fails the predicate even with every other leaf excluded.
    assert!(!seed_pair_is_certified_disjoint(3, 3, 1));
    assert_eq!(
        route_certified_seed_pair(true, true, 3, 3, 1),
        SeedPairRoute::Project
    );

    // The predicate is exactly the packet formula with `refused == 0`.
    assert!(
        !seed_pair_is_certified_disjoint(5, 4, 0),
        "4 >= 5 is false: an uncertified leaf keeps the pair on the landed route"
    );
    assert!(seed_pair_is_certified_disjoint(5, 5, 0));
}

// ---------------------------------------------------------------------------
// (iii) A pair with a non-empty seed set routes to projection exactly as
// landed.
// ---------------------------------------------------------------------------

#[test]
fn nonempty_seeds_route_to_projection() {
    // Either seed vector non-empty is enough to keep the landed route, even
    // when every leaf is exclusion-certified.
    assert_eq!(
        route_certified_seed_pair(false, false, 5, 5, 0),
        SeedPairRoute::Project
    );
    assert_eq!(
        route_certified_seed_pair(false, true, 1, 1, 0),
        SeedPairRoute::Project
    );
    assert_eq!(
        route_certified_seed_pair(true, false, 1, 1, 0),
        SeedPairRoute::Project
    );
}

// ---------------------------------------------------------------------------
// (iv) The ledger renders the new verdict token and the counter merges.
// ---------------------------------------------------------------------------

#[test]
fn ledger_renders_the_curve_free_verdict_and_counter() {
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("CURVE_FREE_VERDICT"),
        "the certified arm must label the pair_ledger line with the curve-free verdict"
    );
    assert!(
        source.contains("emit_pair_ledger"),
        "the pair_ledger line is the verdict carrier"
    );

    // The counter is delta-additive through the pair-census merge.
    let mut acc = PairProjectionCensus::default();
    let delta = PairProjectionCensus {
        seed_certified_curve_free_pairs: 4,
        seed_no_curve_pairs: 4,
        ..PairProjectionCensus::default()
    };
    merge_pair_census(&mut acc, delta);
    assert_eq!(acc.seed_certified_curve_free_pairs, 4);
    assert_eq!(acc.seed_no_curve_pairs, 4);
}

// ---------------------------------------------------------------------------
// (v) Determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn route_is_deterministic() {
    for _ in 0..2 {
        for boxes in 0..6usize {
            for excluded in 0..=boxes {
                for refused in 0..=boxes {
                    let first = route_certified_seed_pair(true, true, boxes, excluded, refused);
                    let second = route_certified_seed_pair(true, true, boxes, excluded, refused);
                    assert_eq!(first, second, "the route is a pure function of the census");
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// (vi) `seed_no_curve_pairs` renders on the door dump.
// ---------------------------------------------------------------------------

#[test]
fn seed_no_curve_pairs_renders_on_the_door_dump() {
    let source = include_str!("../src/bd_bridge.rs");
    let line = source
        .lines()
        .find(|line| line.contains("trace_projection candidate_pairs="))
        .expect("the trace_projection format string must be present");
    for field in [
        "seed_no_curve_pairs={}",
        "seed_certified_curve_free_pairs={}",
        "seed_certified_pairs={}",
        "seed_leaf_excluded_certified={}",
        "seed_leaf_refused={}",
    ] {
        assert!(
            line.contains(field),
            "trace_projection must carry `{field}`"
        );
    }
}
