//! TOPO-ATLAS-A2 required suite -- region witnessing in parameter space
//! (contact-atlas wave A2, theory Parts VII-IX).
//!
//! Membership is a region property, not a cell property (Theorem 11): a clear
//! cell is disjoint from the opposing boundary, so membership is constant on
//! every connected component of the certified clear union and a single witness
//! per component fixes the whole region (Cor 11.1). The fixtures pin the four
//! required properties:
//!
//! 1. `component_partition_invariance_under_merge_order` -- the edge-adjacency
//!    partition depends only on the cell set, never on the input order.
//! 2. `one_witness_per_region_equals_per_cell` -- the region aggregate uses one
//!    oracle call per component and equals the per-cell verdict sum on an
//!    oracle that is constant on each component.
//! 3. `fallback_path_is_per_cell_and_typed` -- an Indeterminate representative
//!    delegates every member to the landed per-cell ladder, and an exhausted
//!    ladder propagates the typed refusal unchanged.
//! 4. `propagated_labels_match_direct_transversal_pair` -- the XOR label
//!    propagation agrees with the synthetic transversal pair and a tangency
//!    certifies nothing.
//! 5. `region_counters_are_deterministic` -- the census is bit-identical across
//!    three runs.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TOPO-ATLAS-A1 /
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
    BooleanVolumeRefusal, MembershipVerdict, ParamCell, RegionSide, clear_region_components,
    format_region_witness_diag, propagate_region_labels, region_witness_census,
    reset_region_witness_census, transversal_side_relation, witness_clear_region_flux,
};

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

fn cell(u_lo: f64, u_hi: f64, v_lo: f64, v_hi: f64) -> ParamCell {
    ParamCell {
        u_lo,
        u_hi,
        v_lo,
        v_hi,
    }
}

/// 3 components: {a0,a1} share a positive-length edge; {b0} and {d0} are
/// isolated (a0/b0 share the corner (0.5,0.5) only, which is not adjacency).
fn four_cells() -> Vec<ParamCell> {
    vec![
        cell(0.0, 0.5, 0.0, 0.5),
        cell(0.5, 1.0, 0.0, 0.5),
        cell(0.75, 1.0, 0.75, 1.0),
        cell(0.0, 0.25, 0.75, 1.0),
    ]
}

fn address(c: &ParamCell) -> (u64, u64, u64, u64) {
    (
        c.u_lo.to_bits(),
        c.v_lo.to_bits(),
        c.u_hi.to_bits(),
        c.v_hi.to_bits(),
    )
}

/// The canonical partition signature: the component cell addresses, in the
/// canonical order the partition already guarantees.
fn partition_signature(cells: &[ParamCell]) -> Vec<Vec<(u64, u64, u64, u64)>> {
    clear_region_components(cells)
        .into_iter()
        .map(|component| component.into_iter().map(|i| address(&cells[i])).collect())
        .collect()
}

// ---------------------------------------------------------------------------
// (1) The partition is invariant to the input (merge) order.
// ---------------------------------------------------------------------------

#[test]
fn component_partition_invariance_under_merge_order() {
    let base = four_cells();
    let reference = partition_signature(&base);
    assert_eq!(reference.len(), 3, "the fixture must have three components");
    assert_eq!(reference[0].len(), 2, "the first component is the pair");

    // Every permutation of the same cell set yields the same partition.
    let permutations = [
        vec![3usize, 2, 1, 0],
        vec![1, 0, 3, 2],
        vec![2, 0, 1, 3],
        vec![0, 2, 3, 1],
    ];
    for order in permutations {
        let permuted: Vec<ParamCell> = order.iter().map(|&i| base[i]).collect();
        assert_eq!(
            partition_signature(&permuted),
            reference,
            "the partition must not depend on the input order"
        );
    }
}

#[test]
fn corner_only_contact_is_not_adjacency() {
    // a0 and b0 touch at the single corner (0.5, 0.5): a measure-zero contact
    // is not an edge adjacency, so they stay in separate components.
    let a = cell(0.0, 0.5, 0.0, 0.5);
    let b = cell(0.5, 1.0, 0.5, 1.0);
    let components = clear_region_components(&[a, b]);
    assert_eq!(components.len(), 2);
}

// ---------------------------------------------------------------------------
// (2) One witness per region equals the per-cell verdict sum.
// ---------------------------------------------------------------------------

#[test]
fn one_witness_per_region_equals_per_cell() {
    reset_region_witness_census();
    let cells = four_cells();
    // The oracle is constant on every connected component (v <= 0.5 is the
    // "inside" band): {a0,a1} is inside, {b0} and {d0} are outside.
    let mut oracle = |point: [f64; 2]| -> MembershipVerdict {
        if point[1] <= 0.5 {
            MembershipVerdict::Inside
        } else {
            MembershipVerdict::Outside
        }
    };
    let mut cell_flux =
        |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((1.0, 1.0)) };
    let mut fallback =
        |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((0.0, 0.0)) };
    let (lo, hi) = witness_clear_region_flux(&cells, &mut oracle, &mut cell_flux, &mut fallback)
        .expect("region");

    // Three components -> three witnesses, all with determined verdicts.
    let census = region_witness_census();
    assert_eq!(census.witness_calls_total, 3);
    assert_eq!(census.regions, 3);
    assert_eq!(census.per_cell_fallback_calls, 0);
    assert_eq!(census.propagated_labels, 0);

    // The inside component {a0,a1} contributes two cells; {d0} is outside.
    assert_eq!((lo, hi), (2.0, 2.0));

    // The per-cell verdict sum on the same oracle (constancy makes the two
    // agree): a0 and a1 are inside for the representative's band, {b0}/{d0}
    // are outside.
    let mut per_cell = 0.0f64;
    for c in &cells {
        let u = 0.5 * (c.u_lo + c.u_hi);
        let v = 0.5 * (c.v_lo + c.v_hi);
        if oracle([u, v]) == MembershipVerdict::Inside {
            per_cell += 1.0;
        }
    }
    assert_eq!(
        per_cell, 2.0,
        "a1 is constant with its region representative"
    );
    assert_eq!((lo, hi), (per_cell, per_cell));
}

// ---------------------------------------------------------------------------
// (3) The Indeterminate fallback is per-cell and the typed refusal survives.
// ---------------------------------------------------------------------------

#[test]
fn fallback_path_is_per_cell_and_typed() {
    reset_region_witness_census();
    // One component of two cells.
    let cells = vec![cell(0.0, 0.5, 0.0, 0.5), cell(0.5, 1.0, 0.0, 0.5)];
    let mut oracle = |_point: [f64; 2]| -> MembershipVerdict { MembershipVerdict::Indeterminate };
    let mut cell_flux =
        |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((1.0, 1.0)) };
    let mut callback_count = 0usize;
    {
        let mut fallback = |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> {
            callback_count += 1;
            Ok((0.5, 0.5))
        };
        let (lo, hi) =
            witness_clear_region_flux(&cells, &mut oracle, &mut cell_flux, &mut fallback)
                .expect("the lands unchanged");
        assert_eq!((lo, hi), (1.0, 1.0));
    }
    assert_eq!(callback_count, 2, "the whole component falls back per cell");
    let census = region_witness_census();
    assert_eq!(census.witness_calls_total, 1, "one representative witness");
    assert_eq!(census.regions, 1);
    assert_eq!(census.per_cell_fallback_calls, 2);

    // An exhausted ladder propagates the landed typed refusal unchanged.
    reset_region_witness_census();
    let mut fallback = |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> {
        Err(BooleanVolumeRefusal::MembershipIndeterminate)
    };
    let outcome = witness_clear_region_flux(&cells, &mut oracle, &mut cell_flux, &mut fallback);
    assert_eq!(
        outcome.unwrap_err(),
        BooleanVolumeRefusal::MembershipIndeterminate
    );
    assert_eq!(region_witness_census().per_cell_fallback_calls, 1);
}

// ---------------------------------------------------------------------------
// (4) Labelled propagation on a synthetic transversal pair (Cor 13.1).
// ---------------------------------------------------------------------------

#[test]
fn propagated_labels_match_direct_transversal_pair() {
    reset_region_witness_census();
    // p is the z == 0 plane, q is the y == 0 plane: a transversal contact.
    let relation = transversal_side_relation([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]);
    assert_eq!(relation, Some(RegionSide::Opposite));
    // Parallel normals are a tangency: no certified side relation.
    assert_eq!(
        transversal_side_relation([0.0, 0.0, 1.0], [0.0, 0.0, -2.0]),
        None
    );

    // Regions 0 -arc- 1 -arc- 2: an even chain returns to the seed label.
    let edges = [
        (0usize, 1usize, RegionSide::Opposite),
        (1usize, 2usize, RegionSide::Opposite),
    ];
    let labels = propagate_region_labels(3, &edges, &[(0, MembershipVerdict::Inside)]);
    assert_eq!(
        labels,
        vec![
            Some(MembershipVerdict::Inside),
            Some(MembershipVerdict::Outside),
            Some(MembershipVerdict::Inside)
        ]
    );
    assert_eq!(region_witness_census().propagated_labels, 2);

    // Flipping the seed flips the whole propagated chain (XOR).
    reset_region_witness_census();
    let labels = propagate_region_labels(3, &edges, &[(0, MembershipVerdict::Outside)]);
    assert_eq!(
        labels,
        vec![
            Some(MembershipVerdict::Outside),
            Some(MembershipVerdict::Inside),
            Some(MembershipVerdict::Outside)
        ]
    );
    // An unreached region carries no label.
    let labels = propagate_region_labels(4, &edges, &[(0, MembershipVerdict::Inside)]);
    assert_eq!(labels[3], None);
}

// ---------------------------------------------------------------------------
// (5) The counters are deterministic across three runs.
// ---------------------------------------------------------------------------

#[test]
fn region_counters_are_deterministic() {
    let run = || {
        reset_region_witness_census();
        let cells = four_cells();
        let mut oracle = |point: [f64; 2]| -> MembershipVerdict {
            if point[1] <= 0.5 {
                MembershipVerdict::Inside
            } else {
                MembershipVerdict::Outside
            }
        };
        let mut cell_flux =
            |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((1.0, 1.0)) };
        let mut fallback =
            |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((0.0, 0.0)) };
        let bracket = witness_clear_region_flux(&cells, &mut oracle, &mut cell_flux, &mut fallback)
            .expect("region");
        let components = clear_region_components(&cells);
        let edges = [
            (0usize, 1usize, RegionSide::Opposite),
            (1usize, 2usize, RegionSide::Opposite),
        ];
        let labels = propagate_region_labels(3, &edges, &[(0, MembershipVerdict::Inside)]);
        (bracket, components, labels, region_witness_census())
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
    assert_eq!(first.3, second.3);
    assert_eq!(second.3, third.3);
    assert_eq!(first.3.witness_calls_total, 3);
    assert_eq!(first.3.propagated_labels, 2);
}

// ---------------------------------------------------------------------------
// (6) The diag line carries every packet counter.
// ---------------------------------------------------------------------------

#[test]
fn region_witness_diag_has_the_required_keys() {
    reset_region_witness_census();
    let diag = format_region_witness_diag(&region_witness_census());
    assert!(diag.starts_with("region_witness_diag "));
    for key in [
        "witness_calls_total=0",
        "regions=0",
        "propagated_labels=0",
        "per_cell_fallback_calls=0",
    ] {
        assert!(diag.contains(key), "missing key {key} in {diag:?}");
    }
}
