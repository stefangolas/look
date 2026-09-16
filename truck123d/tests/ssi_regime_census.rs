//! LP-ADM-2A-SSI-REGIME-CENSUS required suite — the MEM-1 hull-exclusion gate
//! and the per-candidate-pair SSI verdict census.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-ADM-1A / LP-ADM-1B precedent)
//! and reaches the private hull machinery from there. The module bodies are the
//! landed sources, unchanged; only the test harness is new.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `slab_contaminated_pair_resolves_under_the_hull_gate` — a synthetic
//!     slab-contaminated pair (thin/sliver control hulls) that the coarse
//!     bbox-sufficiency gate refuses `ExtremeSlabContaminated` is decided
//!     DISJOINT by the MEM-1 refined hull gate.
//! (b) `coarse_decided_pair_is_bit_identical` — a pair the coarse bbox gate
//!     decides today takes the identical path with bit-identical facts (the
//!     regression pin).
//! (c) `hull_exclusion_is_not_widened` — the hull gate's exclusion soundness:
//!     the refined hull is contained in the landed coarse control hull (no
//!     post-hoc widening), and the refined disjointness that certifies the
//!     verdict is exactly the landed control-range separation.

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
    BooleanVolumeOptions, BooleanVolumeRefusal, SsiPairVerdict, SsiRegimeCensus,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Synthetic slab fixtures (the hull-gate regression pair).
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

/// Operand A: a 3x3 quadratic patch whose x channel is a single center control
/// outlier. The raw control hull reaches x = 1.0, but the exact de Casteljau
/// child hulls (and the surface) stay at x <= 0.25; y and z span the full unit
/// square. This is the "thin/sliver control hull" the raw bbox gate cannot
/// separate.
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

/// Operand B: a 3x3 patch whose raw control hull reaches x = 1.2 (so it
/// reaches A's raw extreme x = 1.0 and the coarse gate refuses), while its
/// refined child hulls stay in x <= 0.525 and its y/z channels are the nested
/// box [0.4, 0.6]. After the MEM-1 refinement the pair is certified disjoint.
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
// Canonical box fixtures (the regression pin, LP-ADM-1B's `quad_patch`).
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
// (a) The slab-contaminated pair resolves under the MEM-1 hull gate.
// ---------------------------------------------------------------------------

#[test]
fn slab_contaminated_pair_resolves_under_the_hull_gate() {
    let a = slab_patch_a();
    let b = slab_patch_b();

    // Pre-packet: the coarse bbox-sufficiency gate refuses, because B's raw
    // control hull reaches A's raw x extreme (1.0).
    let coarse = bd_bridge::membership::coarse_bbox_sufficiency(
        std::slice::from_ref(&a),
        std::slice::from_ref(&b),
    );
    assert_eq!(
        coarse,
        Err(BooleanVolumeRefusal::ExtremeSlabContaminated),
        "the coarse bbox gate must refuse the slab-contaminated pair"
    );

    // Post-packet: the MEM-1 refined hull gate decides on the tighter de
    // Casteljau child hulls, so the typed refusal does not fire.
    let gate = bd_bridge::membership::bbox_sufficiency_gate(
        std::slice::from_ref(&a),
        std::slice::from_ref(&b),
    )
    .expect("the refined hull gate decides the slab pair");
    assert!(
        !gate.coarse,
        "the refined hull gate (not the coarse gate) must have decided"
    );
    assert!(
        gate.margin > 0.0,
        "the refined gate must certify a positive separation margin, got {}",
        gate.margin
    );

    // The per-pair census decides the pair DISJOINT (the hull exclusion),
    // never the typed `ExtremeSlabContaminated` refusal.
    let census = bd_bridge::membership::ssi_pair_census(&a, &b);
    assert!(
        matches!(
            census.verdict,
            SsiPairVerdict::Disjoint | SsiPairVerdict::Transversal
        ),
        "the slab pair must decide DISJOINT or TRANSVERSAL, got {:?}",
        census.verdict
    );
    assert_eq!(census.verdict, SsiPairVerdict::Disjoint);
    assert_eq!(census.fragments, 0);
}

// ---------------------------------------------------------------------------
// (b) A pair the coarse bbox gate decides takes the identical path.
// ---------------------------------------------------------------------------

#[test]
fn coarse_decided_pair_is_bit_identical() {
    // A = [0,2]^3, B = [0.5,1.5]^3: B is strictly nested, so the coarse bbox
    // gate decides and the MEM-1 hull gate never fires.
    let a = box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let b = box_rows([0.5, 0.5, 0.5], [1.5, 1.5, 1.5]);

    let coarse = bd_bridge::membership::coarse_bbox_sufficiency(&a, &b)
        .expect("the coarse bbox gate decides the nested box pair");
    assert!(coarse.coarse);

    let gate = bd_bridge::membership::bbox_sufficiency_gate(&a, &b)
        .expect("the full gate decides the nested box pair");
    assert!(
        gate.coarse,
        "the refined hull gate must not fire for a coarse-decided pair"
    );
    assert_eq!(gate.margin.to_bits(), coarse.margin.to_bits());
    assert_eq!(gate.bbox_lo, coarse.bbox_lo);
    assert_eq!(gate.bbox_hi, coarse.bbox_hi);

    let options = BooleanVolumeOptions::default();
    let certificate = bd_bridge::membership::certify_boolean_volume(&a, &b, &options)
        .expect("the nested boxes certify");
    assert_eq!(
        certificate.bbox_margin.map(f64::to_bits),
        Some(coarse.margin.to_bits()),
        "the certificate's bbox margin must be bit-identical to the coarse gate's"
    );
    assert_eq!(certificate.bbox_lo, coarse.bbox_lo);
    assert_eq!(certificate.bbox_hi, coarse.bbox_hi);
    assert!(
        certificate.bracket_lo <= 7.0 && 7.0 <= certificate.bracket_hi,
        "the nested cut bracket {:?} must contain 7",
        (certificate.bracket_lo, certificate.bracket_hi)
    );
}

// ---------------------------------------------------------------------------
// (c) The hull gate's exclusion is not widened.
// ---------------------------------------------------------------------------

#[test]
fn hull_exclusion_is_not_widened() {
    let a = slab_patch_a();
    let b = slab_patch_b();

    // The refined hull is CONTAINED in the landed coarse control hull: the
    // MEM-1 de Casteljau refinement tightens the enclosure and never widens it.
    let (alo, ahi) = bd_bridge::membership::control_hull(std::slice::from_ref(&a))
        .expect("the raw control hull parses");
    let (ra_lo, ra_hi) = bd_bridge::membership::refined_control_hull(std::slice::from_ref(&a), 4)
        .expect("the refined hull builds");
    let (rb_lo, _rb_hi) = bd_bridge::membership::refined_control_hull(std::slice::from_ref(&b), 4)
        .expect("the refined hull builds");
    for axis in 0..3 {
        assert!(
            ra_lo[axis] >= alo[axis] && ra_hi[axis] <= ahi[axis],
            "axis {axis}: the refined hull [{}, {}] must be inside the coarse hull [{}, {}]",
            ra_lo[axis],
            ra_hi[axis],
            alo[axis],
            ahi[axis]
        );
    }

    // The refined hulls are certified disjoint on the x axis: this is exactly
    // the landed control-range separation that certifies the DISJOINT verdict,
    // with no post-hoc widening.
    assert!(
        ra_hi[0] < rb_lo[0],
        "the refined hulls must separate on x: A max {} < B min {}",
        ra_hi[0],
        rb_lo[0]
    );

    let census = bd_bridge::membership::ssi_pair_census(&a, &b);
    assert_eq!(census.verdict, SsiPairVerdict::Disjoint);
    assert_eq!(census.fragments, 0);
}

// ---------------------------------------------------------------------------
// The whole-row census over the CT-200 BVH candidate pairs.
// ---------------------------------------------------------------------------

#[test]
fn ssi_regime_census_reports_the_histogram() {
    let a = vec![slab_patch_a()];
    let b = vec![slab_patch_b()];
    let census: SsiRegimeCensus =
        bd_bridge::membership::ssi_regime_census(&a, &b).expect("the census compiles the pair");
    assert_eq!(census.patches_a, 1);
    assert_eq!(census.patches_b, 1);
    assert_eq!(census.naive_pairs, 1);
    assert_eq!(census.candidate_pairs, 1);
    assert_eq!(census.disjoint_pairs, 1);
    assert_eq!(census.transversal_pairs, 0);
    assert_eq!(census.refused_pairs, 0);
    assert_eq!(census.intersecting_pairs, 0);
    assert_eq!(census.fragments, 0);
    assert_eq!(census.per_pair_micros.len(), 1);
}
