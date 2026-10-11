//! BO-110 required suite -- membership fast path, wave 1.
//!
//! The packet restructures the contact cover into a subdivision tree: a node
//! whose cell's control-range separation certifies clear prunes its whole
//! subtree (no child evaluation, no child witness, no child bracket), reusing
//! the same `is_clear` certificate class the flat traversal used at every node.
//! The packet's hard constraints bound what this fixture may assert:
//!
//! 1. `tree_prunes_and_keeps_the_cover_bit_identical` -- the pruned tree
//!    executes pruning (the `cover_tree_diag` counters move) AND the kept cover
//!    is bit-identical to the landed candidate-frontier partition (the output
//!    identity reference; the tree is a work schedule, never a predicate).
//! 2. `volume_bracket_is_byte_identical_to_the_reference` -- the per-cell
//!    certified contact bracket, computed from the tree cover, is byte-identical
//!    (`f64::to_bits`) to the bracket computed from the reference cover. No
//!    float compare is silent (`// H-3`).
//! 3. `tree_counters_are_deterministic` -- the cover, the prune counters and the
//!    prune-depth histogram agree bit-for-bit across three runs.
//! 4. `diag_renders_pruning_parallelism_and_histograms` -- `cover_tree_diag`
//!    renders the prune counters, the prism-depth histogram and the cover
//!    effective parallelism, and `cover_phase0_diag` renders the M3
//!    per-direction-attempt and projected-survivor histograms.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TOPO-ATLAS-A1 /
//! TOPO-PAR-1 precedent). Every float comparison is annotated `// H-3` on the
//! same line.

#![deny(clippy::unwrap_used)]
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
    ParamCell, classify_point, contact_cover, cover_batch_parallel, cover_bracket_bits,
    cover_partition_frontier, cover_tree_census, format_cover_tree_diag, format_phase0_diag,
    phase0_census, reset_phase0_census, reset_work_budget,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures: a synthetic mono-class spline-pair analogue with genuine contact.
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

/// A bilinear sheet `z = -1 + 2 v` that crosses the `z == 0` plane along the
/// `v = 1/2` line, so `plane_row(0.0)` has a real (sub-cell) contact region and
/// every cell away from it is certifiably clear.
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

/// A quarter-square coplanar plane `z == 0` over `[0, 0.25]^2`: a real contact
/// region with `plane_row(0.0)`, and its complement cells (in `x` or `y`) are
/// certifiably clear, so the cover tree actually prunes. This is the synthetic
/// mono-class analogue the packet names (the real loft-pair fixture is the
/// orchestrator's adjudication run).
fn contact_patch_row() -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, 0.0], [0.0, 0.25, 0.0]],
            vec![[0.25, 0.0, 0.0], [0.25, 0.25, 0.0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

/// The fixture's opposing set: one real partial contact patch plus a far patch
/// whose separation prunes the clear subtrees.
fn opposing_set() -> Vec<VolumeRow> {
    vec![contact_patch_row(), plane_row(10.0)]
}

/// The per-cell certified contact bracket of a cover, as raw bit patterns (so
/// the comparison is bit-exact, never epsilon). `// H-3` dimensionless.
fn bracket_bits(p: &VolumeRow, cover: &[ParamCell]) -> Vec<(u64, u64)> {
    cover_bracket_bits(p, cover).expect("the fixture parses")
}

// ---------------------------------------------------------------------------
// (1) Pruning executes and the cover stays bit-identical to the reference.
// ---------------------------------------------------------------------------

#[test]
fn tree_prunes_and_keeps_the_cover_bit_identical() {
    let p = plane_row(0.0);
    let others = opposing_set();

    reset_work_budget();
    reset_phase0_census();
    let tree = contact_cover(&p, &others, 3).expect("the tree cover admits");
    let census = cover_tree_census();
    assert!(
        census.subtrees_pruned > 0,
        "the tree must prune certified-clear subtrees, got {}",
        census.subtrees_pruned
    );

    // The landed reference partition (the candidate frontier) is the output
    // identity reference: the tree is a work schedule, never a predicate.
    reset_work_budget();
    reset_phase0_census();
    let reference = cover_partition_frontier(&p, &others, 3)
        .expect("the reference cover admits")
        .0;
    assert_eq!(
        tree, reference,
        "the pruned tree cover must equal the landed reference partition"
    );
}

// ---------------------------------------------------------------------------
// (2) The certified per-cell bracket is byte-identical to the reference.
// ---------------------------------------------------------------------------

#[test]
fn volume_bracket_is_byte_identical_to_the_reference() {
    let p = plane_row(0.0);
    let others = opposing_set();

    reset_work_budget();
    reset_phase0_census();
    let tree = contact_cover(&p, &others, 3).expect("the tree cover admits");
    let tree_brackets = bracket_bits(&p, &tree);

    reset_work_budget();
    reset_phase0_census();
    let reference = cover_partition_frontier(&p, &others, 3)
        .expect("the reference cover admits")
        .0;
    let reference_brackets = bracket_bits(&p, &reference);

    // Byte identity: the restructure must not move a bracket endpoint.
    assert_eq!(tree_brackets, reference_brackets);

    // The fixture really contacts: the tree cover is non-empty and its first
    // bracket is an ordered interval. `// H-3` dimensionless endpoints.
    assert!(!tree.is_empty(), "the fixture has a real contact region");
    if let Some(&(lo, hi)) = tree_brackets.first() {
        assert!(f64::from_bits(lo) <= f64::from_bits(hi)); // H-3 lo <= hi
    }
}

// ---------------------------------------------------------------------------
// (3) Determinism: three runs agree bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn tree_counters_are_deterministic() {
    let run = || -> (Vec<ParamCell>, u64, [u64; 16]) {
        let p = plane_row(0.0);
        let others = opposing_set();
        reset_work_budget();
        reset_phase0_census();
        let cover = contact_cover(&p, &others, 3).expect("the tree cover admits");
        let census = cover_tree_census();
        (cover, census.subtrees_pruned, census.prune_depth_hist)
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
    assert!(first.1 > 0);
}

// ---------------------------------------------------------------------------
// (4) The diagnostics render: pruning, parallelism and both histograms.
// ---------------------------------------------------------------------------

#[test]
fn diag_renders_pruning_parallelism_and_histograms() {
    let others = opposing_set();
    let patches = vec![plane_row(0.0), sloped_row()];

    reset_work_budget();
    reset_phase0_census();
    let _ = cover_batch_parallel(&patches, &others, 3).expect("the parallel cover batch admits");
    let tree_diag = format_cover_tree_diag(&cover_tree_census());
    assert!(tree_diag.starts_with("cover_tree_diag "));
    for key in [
        "subtrees_pruned=",
        "pruned_before_first_eval=",
        "prune_depth_hist=[",
        "cover_jobs=",
        "cover_job_wall_sum_us=",
        "cover_batch_wall_us=",
        "cover_threads_used=",
        "cover_effective_parallelism=",
    ] {
        assert!(
            tree_diag.contains(key),
            "the cover_tree_diag line must render `{key}`: {tree_diag}"
        );
    }

    // M3: the per-direction-attempt and projected-survivor histograms ride the
    // landed `cover_phase0_diag` line.
    let _ = classify_point([0.5, 0.5, 0.0], [0.37, 0.61, 0.70], &patches, 7);
    let phase0_diag = format_phase0_diag(&phase0_census());
    assert!(phase0_diag.contains("classify_attempt_hist_0_calls="));
    assert!(phase0_diag.contains("classify_attempt_hist_8_calls="));
    assert!(phase0_diag.contains("projected_survivor_hist_0_calls="));
    assert!(phase0_diag.contains("projected_survivor_hist_gt8_calls="));
}

// ---------------------------------------------------------------------------
// (5) The fixture measurement, printed for the packet's cost-model table. The
//     values are the synthetic mono-class analogue; the real loft-pair
//     re-census is the orchestrator's adjudication run.
// ---------------------------------------------------------------------------

#[test]
fn fixture_measurement_prints_the_cost_counters() {
    let p = plane_row(0.0);
    let others = opposing_set();

    reset_work_budget();
    reset_phase0_census();
    let cover = contact_cover(&p, &others, 3).expect("the tree cover admits");
    let phase0 = phase0_census();
    let tree = cover_tree_census();
    eprintln!(
        "BO110 fixture: cover_cells={} cover_leaves={} ranges_separate_calls={} is_clear_calls={} subtrees_pruned={} pruned_before_first_eval={} prune_depth_hist={:?}",
        phase0.cover_cells,
        phase0.cover_leaves,
        phase0.ranges_separate_calls,
        phase0.is_clear_calls,
        tree.subtrees_pruned,
        tree.pruned_before_first_eval,
        tree.prune_depth_hist,
    );
    assert!(!cover.is_empty());
}
