//! LP-NETSHAPE-1 required suite -- the patch net-shape measurement probe.
//!
//! The packet adds one `LOOK_TRACE`-gated `net_shape_diag` line at patch record
//! time, deduped by the patch's canonical content digest. It is a pure
//! side-channel: with the trace off no counter moves and no line is emitted, so
//! the production path is byte-identical. No lever lands here; the deliverable
//! is the distribution and the decision it forces.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-FLUX-MEMO-1 /
//! LP-PAR-ENV-1 precedent). Env mutation is process-global, so every
//! env-touching assertion serializes on one process-wide mutex.
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `multi_span_net_renders_correct_shape` -- the diag line renders the
//!   correct `rows/cols/deg/spans/rational` for a source surface reported as
//!   multi-span; degrees are read off the net shape.
//! * (ii) `dedup_by_digest_records_once` -- a repeated digest is emitted once,
//!   first sight wins.
//! * (iii) `unarmed_record_path_is_byte_identical` -- the certified boolean
//!   result is bit-identical with the trace armed vs unarmed, and the unarmed
//!   run records nothing.
//! * (iv) `census_is_deterministic` -- the snapshot and every rendered line are
//!   identical across two identical runs (stable digest-keyed order).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux_rational.rs"]
pub mod flux_rational;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
    pub use crate::{flux_poly, flux_rational};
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
    BooleanVolumeCertificate, BooleanVolumeOptions, ParamCell, Patch, certify_boolean_volume,
    density_interval, patch_from_nets,
};
use bd_bridge::{
    NetShapeRecord, format_net_shape_diag, net_shape_census, net_shape_digest, record_net_shape,
    reset_net_shape_census,
};
use python::binding::VolumeRow;
use std::sync::Mutex;

/// Process-global env mutation serializes on this lock.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn with_trace<R>(f: impl FnOnce() -> R) -> R {
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let out = f();
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    out
}

// ---------------------------------------------------------------------------
// Fixtures (the LP-FLUX-MEMO-1 crossing-box pair).
// ---------------------------------------------------------------------------

/// One planar quad as a bicubic tensor-Bernstein patch, weights one.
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
    VolumeRow {
        numerator,
        weights: vec![vec![1.0f64; 4]; 4],
        orientation: 1.0,
    }
}

/// A closed oriented box `[lo, hi]` as six outward-oriented bicubic patches.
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

fn crossing_boxes() -> (Vec<VolumeRow>, Vec<VolumeRow>) {
    (
        box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]),
        box_rows([0.5, 0.5, 0.5], [1.5, 1.5, 3.0]),
    )
}

fn crossing_options() -> BooleanVolumeOptions {
    let mut options = BooleanVolumeOptions::default();
    options.relative_tolerance = 0.5;
    options.max_depth = 8;
    options.enforce_bbox_certificate = false;
    options
}

fn certificate_bits(c: &BooleanVolumeCertificate) -> [u64; 5] {
    [
        c.bracket_lo.to_bits(),
        c.bracket_hi.to_bits(),
        c.value.to_bits(),
        c.width.to_bits(),
        c.scheduler.refinements,
    ]
}

/// A bilinear unit-weight patch `P(u, v) = (u, v, u v)`.
fn unit_patch() -> Patch {
    let data = vec![
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
    ];
    patch_from_nets(2, 2, data, vec![1.0; 4], 1.0).expect("an admitted bilinear patch")
}

// ---------------------------------------------------------------------------
// (i) the diag line renders the correct shape, including the source span
// counts of a surface reported as multi-span.
// ---------------------------------------------------------------------------

#[test]
fn multi_span_net_renders_correct_shape() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    with_trace(|| {
        reset_net_shape_census();
        // A 4x6 control net whose source surface carries 5 u-knots and 3
        // v-knots: the recorded degrees are read off the net shape, the span
        // counts are the caller's source-structure report.
        record_net_shape(42, 4, 6, 5, 3, false);
        let census = net_shape_census();
        let record = census.patches.get(&42).expect("the digest is recorded");
        assert_eq!(
            (record.rows, record.cols, record.deg_u, record.deg_v),
            (4, 6, 3, 5)
        );
        assert_eq!((record.spans_u, record.spans_v), (5, 3));
        assert!(!record.rational);
        assert_eq!(record.control_points, 24);
        let line = format_net_shape_diag(42, record);
        for token in [
            "net_shape_diag id=42",
            "rows=4",
            "cols=6",
            "deg_u=3",
            "deg_v=5",
            "spans_u=5",
            "spans_v=3",
            "rational=0",
        ] {
            assert!(line.contains(token), "missing `{token}` in `{line}`");
        }
    });
}

// ---------------------------------------------------------------------------
// (ii) dedup by digest: one emission per distinct patch, first sight wins.
// ---------------------------------------------------------------------------

#[test]
fn dedup_by_digest_records_once() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    with_trace(|| {
        reset_net_shape_census();
        record_net_shape(7, 4, 4, 1, 1, false);
        // The same digest with a different later shape is not re-recorded.
        record_net_shape(7, 8, 8, 1, 1, false);
        record_net_shape(9, 4, 4, 1, 1, true);
        let census = net_shape_census();
        assert_eq!(
            census.patches.len(),
            2,
            "one record per distinct digest: {census:?}"
        );
        assert_eq!(
            census.patches.get(&7).expect("first digest").rows,
            4,
            "the first sight of a digest wins"
        );
        assert!(
            census.patches.get(&9).expect("second digest").rational,
            "the rational patch is flagged"
        );
        assert_eq!(census.rational_patches(), 1);
        assert_eq!(census.total_control_points(), 16 + 16);
    });
}

// ---------------------------------------------------------------------------
// The digest separates distinct nets and is stable for the identical net.
// ---------------------------------------------------------------------------

#[test]
fn digest_separates_distinct_nets() {
    let a = vec![[0.0, 0.0, 0.0]; 4];
    let mut b = a.clone();
    b[3] = [1.0, 2.0, 3.0];
    let weights = [1.0; 4];
    assert_eq!(
        net_shape_digest(2, 2, &a, &weights),
        net_shape_digest(2, 2, &a, &weights),
        "the digest is stable for the identical net"
    );
    assert_ne!(
        net_shape_digest(2, 2, &a, &weights),
        net_shape_digest(2, 2, &b, &weights),
        "a changed control point changes the digest"
    );
}

// ---------------------------------------------------------------------------
// (iii) unarmed: no counter moves and the certified result is byte-identical.
// ---------------------------------------------------------------------------

#[test]
fn unarmed_record_path_is_byte_identical() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    let (a, b) = crossing_boxes();
    let options = crossing_options();

    // Unarmed: the run records nothing.
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    reset_net_shape_census();
    let disarmed = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    assert!(
        net_shape_census().patches.is_empty(),
        "the unarmed record path touches no counter"
    );

    // Armed: the same certified result, and the diag actually fired.
    reset_net_shape_census();
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let armed = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let census = net_shape_census();
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }

    assert_eq!(
        certificate_bits(&armed),
        certificate_bits(&disarmed),
        "the instrument must not change a single certificate field"
    );
    assert!(
        !census.patches.is_empty(),
        "the armed run must record the admitted patches"
    );
    // The crossing fixture admits bicubic unit-weight patches only.
    assert!(
        census
            .patches
            .values()
            .all(|r| (r.rows, r.cols) == (4, 4) && !r.rational),
        "the fixture's patches are 4x4 unit-weight: {census:?}"
    );
}

/// The instrument leaves a direct restricted read bit-identical.
#[test]
fn unarmed_direct_read_is_byte_identical() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    let patch = unit_patch();
    let cell = ParamCell {
        u_lo: 0.0,
        u_hi: 0.5,
        v_lo: 0.0,
        v_hi: 1.0,
    };

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    let off = density_interval(&patch, &cell);
    assert!(net_shape_census().patches.is_empty());

    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let on = density_interval(&patch, &cell);
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    assert_eq!(
        (off.lo.to_bits(), off.hi.to_bits()),
        (on.lo.to_bits(), on.hi.to_bits()),
        "the armed read is bit-identical to the unarmed read"
    );
}

// ---------------------------------------------------------------------------
// (iv) determinism: identical sequences render identical snapshots/lines.
// ---------------------------------------------------------------------------

#[test]
fn census_is_deterministic() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    with_trace(|| {
        let render = || {
            net_shape_census()
                .patches
                .iter()
                .map(|(id, record)| format_net_shape_diag(*id, record))
                .collect::<Vec<_>>()
        };
        reset_net_shape_census();
        record_net_shape(1, 4, 4, 1, 1, false);
        record_net_shape(2, 6, 3, 1, 1, true);
        let first = render();
        let first_snapshot = net_shape_census();

        reset_net_shape_census();
        record_net_shape(2, 6, 3, 1, 1, true);
        record_net_shape(1, 4, 4, 1, 1, false);
        let second = render();

        assert_eq!(first, second, "the rendering is keyed order-stable");
        assert_eq!(
            first_snapshot,
            net_shape_census(),
            "the snapshot is deterministic"
        );
        assert_eq!(net_shape_census().total_control_points(), 16 + 18);
    });
}
