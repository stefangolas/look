//! TOPO-ATLAS-A1 required suite -- the persistent candidate frontier
//! (contact-atlas wave A1, theory Parts II-III).
//!
//! The packet's frontier is a work schedule, not a predicate change: each cover
//! cell `U` carries `C(U)`, the opposing restrictions not yet certified
//! separated, and a separation at `U` is permanent for every descendant
//! (Cor 3.1). These fixtures pin the three required properties:
//!
//! 1. `frontier_partition_equals_full_scan` -- the frontier cover partition is
//!    bit-identical to the landed full-scan partition on a synthetic pair set
//!    (output identity; the hard constraint).
//! 2. `inherited_exclusion_is_never_reevaluated` -- a restriction certified
//!    separated at the root is consulted exactly once and omitted from every
//!    descendant (zero re-evaluation), so the frontier charges strictly less
//!    work than the full scan.
//! 3. `frontier_counters_are_deterministic` -- the partition, the per-opposing
//!    evaluation counts, the inherited-exclusion count and the stage census
//!    are bit-identical across three runs.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TOPO-ADM-WIRE /
//! LP-TOPO-INTEGRATION-COST precedent).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/mod.rs"]
mod atlas;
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
    Phase0Census, cover_partition_frontier, cover_partition_full, phase0_census,
    reset_phase0_census, reset_work_budget,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// One unit-weight bilinear plane `z == z0` as a `VolumeRow`.
fn plane_row(z0: f64) -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, z0], [0.0, 1.0, z0]],
            vec![[1.0, 0.0, z0], [1.0, 1.0, z0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

/// A bilinear sheet `z = -1 + 2 v` that crosses the `z == 0` plane, so its
/// image genuinely contacts a sub-cell of the unit square (a non-trivial
/// frontier partition rather than a whole-cell clear/contact verdict).
fn sloped_row() -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, -1.0], [0.0, 1.0, 1.0]],
            vec![[1.0, 0.0, -1.0], [1.0, 1.0, 1.0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

// ---------------------------------------------------------------------------
// (1) Output identity: the frontier partition equals the full-scan partition.
// ---------------------------------------------------------------------------

#[test]
fn frontier_partition_equals_full_scan() {
    let p = plane_row(0.0);
    let others = vec![
        plane_row(0.0),   // coincident: whole-cell contact.
        sloped_row(),     // crossing: sub-cell contact.
        plane_row(10.0),  // far: root-level separation.
        plane_row(-10.0), // far: root-level separation.
    ];
    reset_work_budget();
    reset_phase0_census();
    let full = cover_partition_full(&p, &others, 3).expect("full-scan cover");

    reset_work_budget();
    reset_phase0_census();
    let (frontier, _counts, _inherited) =
        cover_partition_frontier(&p, &others, 3).expect("frontier cover");

    // H-3: the two partitions are the same value at every cell. This is the
    // hard constraint; the frontier is a work schedule, never a predicate.
    assert_eq!(full, frontier);
}

// ---------------------------------------------------------------------------
// (2) Cor 3.1: an inherited exclusion is never re-evaluated.
// ---------------------------------------------------------------------------

#[test]
fn inherited_exclusion_is_never_reevaluated() {
    let p = plane_row(0.0);
    // A far restriction first, then a coincident one, so the full scan's
    // early-exit order still tests the far patch at every cell.
    let others = vec![plane_row(100.0), plane_row(0.0)];

    reset_work_budget();
    reset_phase0_census();
    let (frontier, counts, inherited) =
        cover_partition_frontier(&p, &others, 2).expect("frontier cover");
    assert!(!frontier.is_empty());
    // The far restriction is separated at the unit root and inherited away:
    // exactly one consultation, and at least one omitted descendant candidate.
    assert_eq!(
        counts[0], 1,
        "the root-separated restriction must never be re-evaluated"
    );
    assert!(
        inherited >= 1,
        "the root exclusion must be inherited to the children"
    );

    // The full scan has no inheritance: it re-consults the far restriction at
    // every cover cell it descends through.
    reset_work_budget();
    reset_phase0_census();
    let full = cover_partition_full(&p, &others, 2).expect("full-scan cover");
    let full_calls = phase0_census().ranges_separate_calls;
    assert_eq!(full, frontier);
    assert!(full_calls > counts.iter().sum::<u64>());
}

// ---------------------------------------------------------------------------
// (3) Determinism: three runs agree bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn frontier_counters_are_deterministic() {
    let run = || -> (Vec<bd_bridge::membership::ParamCell>, Vec<u64>, u64, Phase0Census) {
        reset_work_budget();
        reset_phase0_census();
        let p = plane_row(0.0);
        let others = vec![sloped_row(), plane_row(0.0), plane_row(10.0)];
        let (cover, counts, inherited) =
            cover_partition_frontier(&p, &others, 3).expect("frontier cover");
        (cover, counts, inherited, phase0_census())
    };
    let first = run();
    let second = run();
    let third = run();
    assert_eq!(first.0, second.0);
    assert_eq!(second.0, third.0);
    assert_eq!(first.1, second.1);
    assert_eq!(second.1, third.1);
    assert_eq!(first.2, second.2);
    assert_eq!(second.2, third.2);
    // The exact counters are deterministic; only the `_ns` timers move.
    let counters = |c: &Phase0Census| {
        (
            c.cover_cells,
            c.cover_leaves,
            c.ranges_separate_calls,
            c.frontier_nodes_visited_calls,
            c.frontier_inherited_exclusions_calls,
        )
    };
    assert_eq!(counters(&first.3), counters(&second.3));
    assert_eq!(counters(&second.3), counters(&third.3));
    assert!(first.3.frontier_nodes_visited_calls >= 1);
}
