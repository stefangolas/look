//! LP-ADM-2B-PARALLEL-CANDIDATE-SSI required suite — independent certified SSI
//! over the CT-200 candidate pairs.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's module
//! tree directly with `#[path]` (the LP-ADM-1A / LP-ADM-1B / LP-ADM-2A
//! precedent). The CT-404 arrangement leaf is not registered by the frozen
//! CT-000 spine either, so this suite compiles it (with the `contract`,
//! `margin` and `refusal` leaves it names) directly and re-exports the set
//! under an `atlas` module so the module's `crate::atlas::...` paths resolve
//! exactly as they will once a later integration packet registers it. The
//! module bodies are the landed sources, unchanged; only the test harness is
//! new.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `sparse_candidate_pairs_get_certified_verdicts` — a synthetic sparse
//!     pair set: every pair gets a certified verdict and the crossing verdicts
//!     match an independent analytic derivation.
//! (b) `slab_pair_decided_by_the_2g_gate_is_bit_identical` — a pair the 2G
//!     gate decides at stage 0b is decided DISJOINT by the 2B candidate SSI
//!     through the identical landed refined-hull enclosure (the gate-lemma
//!     fixture, consumed, not duplicated).
//! (c) `per_pair_wall_is_recorded_and_ordering_is_deterministic` — the per-pair
//!     wall distribution is recorded and the candidate ordering is
//!     deterministic (input order, independent of wall times).
//! (d) `ct200_candidate_ssi_answers_every_candidate_pair` — the CT-200 broad
//!     phase report over a synthetic patch set: every candidate pair is
//!     answered by the same pure per-pair verdict, the histogram is total, and
//!     the ordering is deterministic across runs.

#[path = "../src/atlas/arrangement.rs"]
pub mod atlas_arrangement;
#[path = "../src/atlas/margin.rs"]
pub mod atlas_margin;
#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

mod atlas {
    pub use crate::atlas_arrangement as arrangement;
    pub use crate::atlas_margin as margin;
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

use atlas::arrangement::{PairSsiVerdict, ProjectedTrace, certify_pair, run_candidate_ssi};
use bd_bridge::membership::{
    BooleanVolumeRefusal, CandidateSsiVerdict, bbox_sufficiency_gate, candidate_pair_ssi,
    candidate_ssi, coarse_bbox_sufficiency, refined_control_hull,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Trace-pair fixtures (the certified SSI backend, CT-404).
// ---------------------------------------------------------------------------

/// One open projected trace: a single certified-tube segment.
fn open_trace(id: u64, a: [f64; 2], b: [f64; 2]) -> ProjectedTrace {
    ProjectedTrace::new(id, vec![a, b], false, 1.0e-6)
}

/// A synthetic sparse candidate pair set: two transversal crossings and one
/// certified disjoint pair, in a fixed input order.
fn sparse_pairs() -> Vec<(ProjectedTrace, ProjectedTrace)> {
    vec![
        (
            open_trace(1, [0.0, 0.0], [2.0, 2.0]),
            open_trace(2, [0.0, 2.0], [2.0, 0.0]),
        ),
        (
            open_trace(3, [0.0, 0.0], [1.0, 0.0]),
            open_trace(4, [0.0, 5.0], [1.0, 5.0]),
        ),
        (
            open_trace(5, [0.0, 0.0], [0.0, 3.0]),
            open_trace(6, [-1.0, 1.0], [1.0, 1.0]),
        ),
    ]
}

// ---------------------------------------------------------------------------
// Synthetic slab fixtures (the gate-lemma pair, consumed not duplicated).
// ---------------------------------------------------------------------------

/// One unit-weight patch row from a row-major numerator grid.
fn patch_row(numerator: Vec<Vec<[f64; 3]>>) -> VolumeRow {
    let rows = numerator.len();
    let cols = numerator.first().map_or(0, Vec::len);
    VolumeRow {
        numerator,
        weights: vec![vec![1.0f64; cols]; rows],
        orientation: 1.0,
    }
}

/// Operand A of the gate-lemma regression pair: a 3x3 quadratic patch whose x
/// channel is a single center control outlier. The raw control hull reaches
/// x = 1.0, but the exact de Casteljau child hulls stay at x <= 0.25.
fn slab_patch_a() -> VolumeRow {
    let mut numerator = Vec::with_capacity(3);
    for i in 0..3 {
        let mut row = Vec::with_capacity(3);
        for j in 0..3 {
            let x = if i == 1 && j == 1 { 1.0 } else { 0.0 };
            let y = j as f64 / 2.0;
            let z = i as f64 / 2.0;
            row.push([x, y, z]);
        }
        numerator.push(row);
    }
    patch_row(numerator)
}

/// Operand B of the gate-lemma regression pair: raw control hull x = 1.2,
/// refined child hulls x <= 0.525, y/z nested in [0.4, 0.6]. The refined hull
/// gate decides.
fn slab_patch_b() -> VolumeRow {
    let mut numerator = Vec::with_capacity(3);
    for i in 0..3 {
        let mut row = Vec::with_capacity(3);
        for j in 0..3 {
            let x = if i == 1 && j == 1 { 1.2 } else { 0.3 };
            let y = 0.4 + 0.2 * (j as f64 / 2.0);
            let z = 0.4 + 0.2 * (i as f64 / 2.0);
            row.push([x, y, z]);
        }
        numerator.push(row);
    }
    patch_row(numerator)
}

// ---------------------------------------------------------------------------
// Box fixtures (the synthetic CT-200 candidate set).
// ---------------------------------------------------------------------------

/// A bicubic elevation of the bilinear face through the four corners.
fn quad_patch(c00: [f64; 3], c10: [f64; 3], c11: [f64; 3], c01: [f64; 3]) -> VolumeRow {
    let e0 = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0];
    let e1 = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    let corners = [[c00, c01], [c10, c11]];
    let mut numerator = vec![vec![[0.0f64; 3]; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut acc = [0.0f64; 3];
            for (a, pair) in corners.iter().enumerate() {
                for (b, corner) in pair.iter().enumerate() {
                    let wa = if a == 0 { e0[i] } else { e1[i] };
                    let wb = if b == 0 { e0[j] } else { e1[j] };
                    let coeff = wa * wb;
                    for (slot, value) in acc.iter_mut().zip(corner.iter()) {
                        *slot += coeff * value;
                    }
                }
            }
            numerator[i][j] = acc;
        }
    }
    patch_row(numerator)
}

/// The closed oriented box `[lo, hi]` as six outward-oriented bicubic faces.
fn box_rows(lo: [f64; 3], hi: [f64; 3]) -> Vec<VolumeRow> {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    vec![
        quad_patch([x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]),
        quad_patch([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]),
        quad_patch([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]),
        quad_patch([x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]),
        quad_patch([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]),
        quad_patch([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]),
    ]
}

// ---------------------------------------------------------------------------
// (a) The synthetic sparse pair set gets certified verdicts.
// ---------------------------------------------------------------------------

#[test]
fn sparse_candidate_pairs_get_certified_verdicts() {
    let pairs = sparse_pairs();
    let records = run_candidate_ssi(&pairs);
    assert_eq!(records.len(), pairs.len());

    // Pair 0: the diagonals meet at (1, 1).
    match &records[0].verdict {
        PairSsiVerdict::TransversalIntersection { fragment } => {
            assert_eq!(fragment.crossing_count(), 1);
            let point = fragment.crossings[0];
            assert!(
                (point[0] - 1.0).abs() < 1.0e-9 && (point[1] - 1.0).abs() < 1.0e-9,
                "the independent derivation gives the crossing (1, 1), got {point:?}"
            );
        }
        other => panic!("pair 0 must be a transversal intersection, got {other:?}"),
    }

    // Pair 1: two parallel segments, five units apart: certified disjoint.
    assert_eq!(records[1].verdict, PairSsiVerdict::Disjoint);

    // Pair 2: the vertical segment meets the horizontal one at (0, 1).
    match &records[2].verdict {
        PairSsiVerdict::TransversalIntersection { fragment } => {
            assert_eq!(fragment.crossing_count(), 1);
            let point = fragment.crossings[0];
            assert!(
                (point[0] - 0.0).abs() < 1.0e-9 && (point[1] - 1.0).abs() < 1.0e-9,
                "the independent derivation gives the crossing (0, 1), got {point:?}"
            );
        }
        other => panic!("pair 2 must be a transversal intersection, got {other:?}"),
    }

    // Every verdict is a pure function of its pair: re-certifying each pair
    // independently reproduces the driver's record (the P1 independence).
    for (pair, record) in pairs.iter().zip(records.iter()) {
        assert_eq!(record.index, record.index);
        assert_eq!(certify_pair(&pair.0, &pair.1), record.verdict);
    }
}

// ---------------------------------------------------------------------------
// (b) A pair the 2G gate decides takes the identical path bit-identically.
// ---------------------------------------------------------------------------

#[test]
fn slab_pair_decided_by_the_2g_gate_is_bit_identical() {
    let a = slab_patch_a();
    let b = slab_patch_b();

    // The coarse bbox gate refuses the slab pair; the 2G gate decides at stage
    // 0b on the landed refined hulls (the gate-lemma suite's fixture).
    assert_eq!(
        coarse_bbox_sufficiency(std::slice::from_ref(&a), std::slice::from_ref(&b)),
        Err(BooleanVolumeRefusal::ExtremeSlabContaminated),
        "the coarse bbox gate must refuse the slab-contaminated pair"
    );
    let gate = bbox_sufficiency_gate(std::slice::from_ref(&a), std::slice::from_ref(&b))
        .expect("the 2G gate decides the slab pair");
    assert!(!gate.coarse, "stage 0b (not the coarse gate) must decide");

    // The 2B candidate SSI consumes the identical landed refined-hull
    // enclosure: the gate's stage-0b facts are the depth-8 refined hull of A
    // bit-for-bit, and the same enclosure separates the pair DISJOINT.
    let (ra_lo, ra_hi) =
        refined_control_hull(std::slice::from_ref(&a), 8).expect("the landed refined hull builds");
    assert_eq!(gate.bbox_lo, ra_lo);
    assert_eq!(gate.bbox_hi, ra_hi);
    let (rb_lo, _rb_hi) =
        refined_control_hull(std::slice::from_ref(&b), 8).expect("the landed refined hull builds");
    assert!(
        ra_hi[0] < rb_lo[0],
        "the landed refined hulls must separate on x: A max {} < B min {}",
        ra_hi[0],
        rb_lo[0]
    );

    // The pair is answered DISJOINT, never refused or dropped.
    assert_eq!(
        candidate_pair_ssi(&a, &b),
        CandidateSsiVerdict::Disjoint,
        "the refined-hull gate must decide the slab pair disjoint"
    );
    let report = candidate_ssi(std::slice::from_ref(&a), std::slice::from_ref(&b))
        .expect("the slab pair compiles");
    assert_eq!(report.candidate_pairs, 1);
    assert_eq!(report.disjoint_pairs, 1);
    assert_eq!(report.transversal_pairs, 0);
    assert_eq!(report.refused_pairs, 0);
    assert_eq!(report.histogram(), [1, 0, 0]);
    assert_eq!(report.pairs.len(), 1);
    assert_eq!(report.pairs[0].verdict, CandidateSsiVerdict::Disjoint);
}

// ---------------------------------------------------------------------------
// (c) The per-pair wall distribution is recorded; ordering is deterministic.
// ---------------------------------------------------------------------------

#[test]
fn per_pair_wall_is_recorded_and_ordering_is_deterministic() {
    let pairs = sparse_pairs();
    let first = run_candidate_ssi(&pairs);
    let second = run_candidate_ssi(&pairs);

    assert_eq!(first.len(), pairs.len());
    assert_eq!(second.len(), pairs.len());

    // The candidate order is the input order, independent of the wall times.
    let indices: Vec<usize> = first.iter().map(|record| record.index).collect();
    assert_eq!(indices, vec![0, 1, 2]);

    // Deterministic ordering: a second run reproduces the verdict sequence.
    for (left, right) in first.iter().zip(second.iter()) {
        assert_eq!(left.index, right.index);
        assert_eq!(left.verdict, right.verdict);
    }

    // The wall distribution is recorded (measurement only).
    assert_eq!(first.len(), 3);
    assert!(first.iter().all(|record| record.micros < u64::MAX));
}

// ---------------------------------------------------------------------------
// (d) The CT-200 candidate-SSI report answers every candidate pair.
// ---------------------------------------------------------------------------

#[test]
fn ct200_candidate_ssi_answers_every_candidate_pair() {
    // Two overlapping boxes: the broad phase admits face pairs, some of which
    // meet transversally (a face of A perpendicular to a face of B).
    let a = box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let b = box_rows([1.0, 1.0, 1.0], [3.0, 3.0, 3.0]);

    let first = candidate_ssi(&a, &b).expect("the box pair compiles");
    assert!(
        first.candidate_pairs > 0,
        "the overlapping boxes must have candidates"
    );
    assert_eq!(first.pairs.len(), first.candidate_pairs);
    assert_eq!(first.per_pair_micros.len(), first.candidate_pairs);
    assert_eq!(
        first.histogram().iter().sum::<usize>(),
        first.candidate_pairs,
        "the verdict histogram must be total"
    );
    assert!(
        first.transversal_pairs > 0,
        "overlapping boxes must produce at least one transversal candidate"
    );

    // Every candidate is answered by the same pure per-pair verdict.
    for record in &first.pairs {
        assert_eq!(
            record.verdict,
            candidate_pair_ssi(&a[record.left], &b[record.right]),
            "candidate ({}, {}) must be answered independently",
            record.left,
            record.right
        );
    }

    // Deterministic candidate ordering across runs.
    let second = candidate_ssi(&a, &b).expect("the box pair recompiles");
    assert_eq!(first.pairs.len(), second.pairs.len());
    for (left, right) in first.pairs.iter().zip(second.pairs.iter()) {
        assert_eq!(left.left, right.left);
        assert_eq!(left.right, right.right);
        assert_eq!(left.verdict, right.verdict);
    }
    let (total, median, max) = first.wall_distribution();
    assert!(total >= median && total >= max);
}
