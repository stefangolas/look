//! LP-ADM-2G-GATE-LEMMA required suite — the extremal-witness survival
//! theorem replaces the EXTREMES-SURVIVE bbox gate.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-ADM-1A / LP-ADM-1B / LP-ADM-2A
//! precedent) and reaches the private gate machinery from there. The module
//! bodies are the landed sources, unchanged; only the test harness is new.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `stage_zero_pair_is_bit_identical` — the 2A synthetic slab pair still
//!     takes stage 0/0b with bit-identical facts (the regression pin).
//! (b) `contaminated_face_with_surviving_witness_is_tight` — a pair the gate
//!     refuses today, whose true arg-extreme locus has a surviving witness
//!     outside `B`, gets SURVIVED-TIGHT on the contaminated face and its facts
//!     bbox matches an independent derivation.
//! (c) `consumed_arg_extreme_is_not_certified` — a pair whose arg-extreme locus
//!     is inside `B` does not get a survival certificate (soundness negative).
//! (d) `positive_dimensional_extreme_resolves_through_subdivision` — a whole
//!     face at the extreme resolves through the stage-3 decomposition.
//! (e) `exhausted_candidates_refuse_typed` — an exhausted candidate set refuses
//!     `ExtremeSlabContaminated` with the vocabulary unchanged.
//! (f) `gate_is_deterministic` — identical results across repeated runs.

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

use bd_bridge::membership::{BboxFaceLevel, BboxGateOutcome, BooleanVolumeRefusal};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Synthetic patch fixtures.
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

/// Operand A of the 2A regression pair: a 3x3 quadratic patch whose x channel
/// is a single center control outlier. The raw control hull reaches x = 1.0,
/// but the exact de Casteljau child hulls (and the surface) stay at x <= 0.25.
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

/// Operand B of the 2A regression pair: raw control hull x = 1.2, refined child
/// hulls x <= 0.525, y/z nested in [0.4, 0.6]. The refined hull gate decides.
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

/// A flat 3x3 patch at x = 1 spanning y, z in [0, 1]: its whole surface is a
/// positive-dimensional arg-extreme locus for the +x direction.
fn flat_square_x1() -> VolumeRow {
    let mut numerator = Vec::with_capacity(3);
    for i in 0..3 {
        let mut row = Vec::with_capacity(3);
        for j in 0..3 {
            row.push([1.0, i as f64 / 2.0, j as f64 / 2.0]);
        }
        numerator.push(row);
    }
    patch_row(numerator)
}

/// A 3x3 patch with a single center x control outlier at 2.0 (surface max 0.5
/// at the center): the control hull overshoots the attained maximum, so the
/// witness path must subdivide it (stage 3) or exhaust (stage 4).
fn overshoot_patch() -> VolumeRow {
    let mut numerator = Vec::with_capacity(3);
    for i in 0..3 {
        let mut row = Vec::with_capacity(3);
        for j in 0..3 {
            let x = if i == 1 && j == 1 { 2.0 } else { 0.0 };
            row.push([x, i as f64 / 2.0, j as f64 / 2.0]);
        }
        numerator.push(row);
    }
    patch_row(numerator)
}

// ---------------------------------------------------------------------------
// (a) The stage-0/0b regression pin.
// ---------------------------------------------------------------------------

#[test]
fn stage_zero_pair_is_bit_identical() {
    let a = slab_patch_a();
    let b = slab_patch_b();

    // The coarse gate refuses; stage 0b (the MEM-1 refined hull gate) decides
    // on the tighter de Casteljau child hulls, exactly as in 2A.
    let coarse = bd_bridge::membership::coarse_bbox_sufficiency(
        std::slice::from_ref(&a),
        std::slice::from_ref(&b),
    );
    assert_eq!(
        coarse,
        Err(BooleanVolumeRefusal::ExtremeSlabContaminated),
        "the coarse bbox gate must still refuse the slab pair"
    );
    let gate = bd_bridge::membership::bbox_sufficiency_gate(
        std::slice::from_ref(&a),
        std::slice::from_ref(&b),
    )
    .expect("the refined hull gate decides the slab pair");
    assert!(!gate.coarse, "stage 0b (not the coarse gate) must decide");

    // The outcome is bit-identical to the landed refined-hull enclosure: no
    // witness-path value enters a stage-0/0b decision.
    let (ra_lo, ra_hi) = bd_bridge::membership::refined_control_hull(std::slice::from_ref(&a), 8)
        .expect("the refined hull builds");
    assert_eq!(gate.bbox_lo, ra_lo);
    assert_eq!(gate.bbox_hi, ra_hi);
    assert_eq!(gate.levels, [BboxFaceLevel::Enclosure; 6]);
    assert!(gate.margin > 0.0); // H-3
}

#[test]
fn coarse_decided_pair_is_bit_identical() {
    // A = [0,2]^3, B = [0.5,1.5]^3: B is strictly nested, so the coarse gate
    // decides and neither stage 0b nor the witness path fires.
    let a = box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let b = box_rows([0.5, 0.5, 0.5], [1.5, 1.5, 1.5]);
    let coarse = bd_bridge::membership::coarse_bbox_sufficiency(&a, &b)
        .expect("the coarse bbox gate decides the nested box pair");
    assert!(coarse.coarse);
    let gate = bd_bridge::membership::bbox_sufficiency_gate(&a, &b)
        .expect("the full gate decides the nested box pair");
    assert!(gate.coarse);
    assert_eq!(gate.margin.to_bits(), coarse.margin.to_bits());
    assert_eq!(gate.bbox_lo, coarse.bbox_lo);
    assert_eq!(gate.bbox_hi, coarse.bbox_hi);
    assert_eq!(gate.levels, [BboxFaceLevel::Enclosure; 6]);
}

// ---------------------------------------------------------------------------
// (b) A refusing pair with a surviving arg-extreme witness becomes tight.
// ---------------------------------------------------------------------------

#[test]
fn contaminated_face_with_surviving_witness_is_tight() {
    // A = [0,2]^3, B = [0.5,1.5]^2 x [0.5,3]: B pokes through A's top face, so
    // both hull gates refuse, but the whole top face is A's +z arg-extreme locus
    // and its corners (e.g. [0,0,2]) survive outside B.
    let a = box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let b = box_rows([0.5, 0.5, 0.5], [1.5, 1.5, 3.0]);
    assert_eq!(
        bd_bridge::membership::coarse_bbox_sufficiency(&a, &b),
        Err(BooleanVolumeRefusal::ExtremeSlabContaminated)
    );
    let gate = bd_bridge::membership::bbox_sufficiency_gate(&a, &b)
        .expect("the top-face witness survives the extreme gate");
    assert_eq!(
        gate.levels,
        [
            BboxFaceLevel::Enclosure,
            BboxFaceLevel::Enclosure,
            BboxFaceLevel::Enclosure,
            BboxFaceLevel::Enclosure,
            BboxFaceLevel::Tight,
            BboxFaceLevel::Enclosure,
        ],
        "only the contaminated +z face is tight"
    );
    // Independent derivation: bbox(A \ B) = bbox(A) = [0,2]^3, because the
    // surviving top-face corners preserve the +z extreme and the other five
    // faces are separated (exact hull faces). The tight +z value is the
    // enclosure-safe rounding of the attained 2.0.
    for axis in 0..3 {
        assert!((gate.bbox_lo[axis] - 0.0).abs() < 1.0e-9); // H-3
        assert!((gate.bbox_hi[axis] - 2.0).abs() < 1.0e-9); // H-3
    }
    assert!(gate.bbox_hi[2] >= 2.0); // H-3
}

// ---------------------------------------------------------------------------
// (c) The soundness negative: a consumed arg-extreme is never falsely tight.
// ---------------------------------------------------------------------------

#[test]
fn consumed_arg_extreme_is_not_certified() {
    // B = [-1,3]^3 contains A = [0,2]^3 entirely: every A arg-extreme locus is
    // inside B, so no survival certificate exists. Per judgement 2 the consumed
    // faces fall back to their hull-face enclosures -- never a false tight face.
    let a = box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let b = box_rows([-1.0, -1.0, -1.0], [3.0, 3.0, 3.0]);
    let gate = bd_bridge::membership::bbox_sufficiency_gate(&a, &b)
        .expect("a consumed face falls back to its hull enclosure");
    assert!(
        gate.levels
            .iter()
            .all(|level| *level == BboxFaceLevel::Enclosure),
        "a consumed arg-extreme must never be certified tight: {:?}",
        gate.levels
    );
}

// ---------------------------------------------------------------------------
// (d) A positive-dimensional extremal locus resolves through stage 3.
// ---------------------------------------------------------------------------

#[test]
fn positive_dimensional_extreme_resolves_through_subdivision() {
    // A is a flat square at x = 1 (a whole face at the +x extreme) plus an
    // overshooting patch whose control hull reaches x = 2 but whose surface
    // stays at x <= 0.5. B contaminates the +x extreme but leaves the flat
    // face's corners outside, so stage 3 refines the overshooting candidate
    // away and the flat face certifies tight.
    let a = vec![flat_square_x1(), overshoot_patch()];
    let b = box_rows([0.9, 0.4, 0.4], [2.5, 0.6, 0.6]);
    assert_eq!(
        bd_bridge::membership::coarse_bbox_sufficiency(&a, &b),
        Err(BooleanVolumeRefusal::ExtremeSlabContaminated)
    );
    let gate = bd_bridge::membership::bbox_sufficiency_gate(&a, &b)
        .expect("the flat face survives after stage-3 refinement");
    assert_eq!(gate.levels[0], BboxFaceLevel::Tight);
    assert_eq!(gate.levels[1], BboxFaceLevel::Enclosure);
    assert!((gate.bbox_hi[0] - 1.0).abs() < 1.0e-9); // H-3
}

// ---------------------------------------------------------------------------
// (e) An exhausted candidate set refuses with the vocabulary unchanged.
// ---------------------------------------------------------------------------

#[test]
fn exhausted_candidates_refuse_typed() {
    // B is a slab sitting on A's +z face, so A's whole top-face arg-extreme
    // locus lies on B's boundary. Every evaluated witness classifies
    // indeterminate (never a certified `Outside`), so the classification cap
    // exhausts without a survival certificate: the face refuses
    // `ExtremeSlabContaminated` with the vocabulary unchanged (stage 4).
    let a = box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let b = box_rows([-1.0, -1.0, 2.0], [3.0, 3.0, 3.0]);
    assert_eq!(
        bd_bridge::membership::bbox_sufficiency_gate(&a, &b),
        Err(BooleanVolumeRefusal::ExtremeSlabContaminated)
    );
}

// ---------------------------------------------------------------------------
// (f) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn gate_is_deterministic() {
    let a = box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let b = box_rows([0.5, 0.5, 0.5], [1.5, 1.5, 3.0]);
    let first: Result<BboxGateOutcome, BooleanVolumeRefusal> =
        bd_bridge::membership::bbox_sufficiency_gate(&a, &b);
    let second: Result<BboxGateOutcome, BooleanVolumeRefusal> =
        bd_bridge::membership::bbox_sufficiency_gate(&a, &b);
    assert_eq!(first, second);

    let a2 = vec![flat_square_x1(), overshoot_patch()];
    let b2 = box_rows([0.9, 0.4, 0.4], [2.5, 0.6, 0.6]);
    assert_eq!(
        bd_bridge::membership::bbox_sufficiency_gate(&a2, &b2),
        bd_bridge::membership::bbox_sufficiency_gate(&a2, &b2)
    );

    let a3 = vec![slab_patch_a()];
    let b3 = vec![slab_patch_b()];
    assert_eq!(
        bd_bridge::membership::bbox_sufficiency_gate(&a3, &b3),
        bd_bridge::membership::bbox_sufficiency_gate(&a3, &b3)
    );
}
