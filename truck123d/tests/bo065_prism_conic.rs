//! BO-065 required suite -- prism conic extraction (`L-prism-conic`).
//!
//! hypercar/interior's prisms are `RectangleRounded` extrusions (4-line + 4-arc
//! rings). The `spline_prism_sections` arm requires `spline_loop_spans`, whose
//! conic guard refuses the mixed line+conic ring (`NonCanonicalCarrier`), so the
//! prism arms never reached the Loft arm's WAVE-3 rational fallback. BO-065
//! re-routes them: on that refusal the Prism arm (and, through it, the
//! SectionPrism arm) re-dispatches through [`rational_loft_rows`] with the
//! ring's recorded geometry, incrementing `prism_conic_fallbacks`.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the BC-040 / BC-076
//! precedent) and drives the landed extraction and funnel entries. Fixtures are
//! built here; every float comparison carries `// H-3` on the same line.
//!
//! Coverage (PACKET.md task 2):
//!
//! 1. `rectangle_rounded_prism_extracts_via_the_rational_fallback` -- the conic
//!    fallback fires, extracts the rational 2-cycle (8 sides + 16 cap fans) and
//!    the funnel certifies a `prism \ prism` pair whose analytic base volume is
//!    enclosed in the certified bracket (L1-L5).
//! 2. `plain_polygon_prism_takes_the_exact_path` -- a polygon prism never falls
//!    back and its rows are bit-identical to the equivalent two-station loft
//!    (the exact-path bit-compat pin).
//! 3. `section_prism_hole_orientation_is_negated` -- a SectionPrism with a conic
//!    hole resolves the fallback for every ring and preserves the negated hole
//!    orientation.
//! 4. `prism_conic_extraction_is_deterministic` -- the fallback's row net is
//!    bit-identical across runs.

#![deny(clippy::unwrap_used)]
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

use bd_bridge::{BooleanNode, PartSpec, ProfileEdge, SolidSpec, TreeNode};
use facade::ModeValue;
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

fn line3(a: [f64; 3], b: [f64; 3]) -> ProfileEdge {
    ProfileEdge::Line { a, b }
}

fn arc_edge(z: f64, cx: f64, cy: f64, r: f64, s: f64, e: f64) -> ProfileEdge {
    ProfileEdge::Arc {
        center: [cx, cy, z],
        radius: r,
        normal: [0.0, 0.0, 1.0],
        x_dir: [1.0, 0.0, 0.0],
        start_angle: s,
        end_angle: e,
    }
}

/// A CCW rounded rectangle (4 lines + 4 quarter arcs) at `z`: the corpus
/// `RectangleRounded` section. `w`/`hh` are the half-extents, `r` the corner
/// radius.
fn rounded_section(z: f64, w: f64, hh: f64, r: f64) -> Vec<ProfileEdge> {
    let cx = w - r;
    let cy = hh - r;
    vec![
        arc_edge(z, cx, -cy, r, 270.0, 360.0),
        line3([w, -cy, z], [w, cy, z]),
        arc_edge(z, cx, cy, r, 0.0, 90.0),
        line3([cx, hh, z], [-cx, hh, z]),
        arc_edge(z, -cx, cy, r, 90.0, 180.0),
        line3([-w, cy, z], [-w, -cy, z]),
        arc_edge(z, -cx, -cy, r, 180.0, 270.0),
        line3([-cx, -hh, z], [cx, -hh, z]),
    ]
}

/// A CCW square section of half-extent `half` at `z`.
fn square(z: f64, half: f64) -> Vec<ProfileEdge> {
    let p = [
        [-half, -half, z],
        [half, -half, z],
        [half, half, z],
        [-half, half, z],
    ];
    (0..4).map(|i| line3(p[i], p[(i + 1) % 4])).collect()
}

fn part(solid: SolidSpec, x: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            solid,
            x,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// The extracted patch rows of one solid carrier.
fn rows_of(solid: &SolidSpec) -> Vec<VolumeRow> {
    bd_bridge::extract_local_patches(solid)
        .expect("the carrier extracts")
        .rows
}

/// The exact bit pattern of a row net (numerator, weights, orientation), so
/// determinism / bit-compat checks are integer comparisons.
fn row_bits(rows: &[VolumeRow]) -> Vec<u64> {
    let mut out = Vec::new();
    for row in rows {
        for grid in &row.numerator {
            for p in grid {
                out.push(p[0].to_bits());
                out.push(p[1].to_bits());
                out.push(p[2].to_bits());
            }
        }
        for grid in &row.weights {
            for w in grid {
                out.push(w.to_bits());
            }
        }
        out.push(row.orientation.to_bits());
    }
    out
}

// ---------------------------------------------------------------------------
// (1) The RectangleRounded prism extracts through the fallback and the funnel
// certifies its volume.
// ---------------------------------------------------------------------------

#[test]
fn rectangle_rounded_prism_extracts_via_the_rational_fallback() {
    bd_bridge::reset_prism_conic_fallbacks();
    let (w, hh, r, amount) = (2.0, 1.5, 0.5, 4.0);

    let prism = SolidSpec::Prism {
        profile: rounded_section(0.0, w, hh, r),
        amount,
        both: false,
    };

    // L1/L2/L3: the exact-span arm refuses the conic ring; the prism arm routes
    // the rational fallback and the counter fires.
    let patches = rows_of(&prism);
    assert!(
        bd_bridge::prism_conic_fallbacks() >= 1,
        "the prism conic fallback must fire"
    );
    // Eight side patches plus two 8-segment end-cap fans.
    assert_eq!(
        patches.len(),
        24,
        "the rational prism 2-cycle is 8 sides + 16 cap fans"
    );

    // L4/L5: the funnel certifies a `prism \ prism` pair (the certificate's
    // documented `A \ B` bracket) and the exact analytic base volume lies
    // inside the certified bracket; both operands' own certified volumes match
    // the analytic prism volume. The two prisms are disjoint, so `A \ B = A`.
    let analytic = bd_bridge::solid_volume(&prism).expect("the prism measures analytically");
    let a = part(
        SolidSpec::Prism {
            profile: rounded_section(0.0, w, hh, r),
            amount,
            both: false,
        },
        0.0,
    );
    let b = part(
        SolidSpec::Prism {
            profile: rounded_section(0.0, w, hh, r),
            amount,
            both: false,
        },
        100.0,
    );
    let boolean = BooleanNode {
        mode: ModeValue::Subtract,
        a: Box::new(a),
        b: Box::new(b),
    };
    let certificate =
        bd_bridge::admit_swept_pair(&boolean).expect("the funnel certifies the prism pair");
    assert!(
        certificate.bracket_lo <= analytic && analytic <= certificate.bracket_hi, // H-3
        "the analytic base {analytic} must lie in the certified bracket [{}, {}]",
        certificate.bracket_lo,
        certificate.bracket_hi
    );
    let tol = 1.0e-6 * analytic.abs(); // H-3
    assert!(
        (certificate.volume_a - analytic).abs() <= tol, // H-3
        "the certified operand A volume {} must match the analytic prism volume {analytic}",
        certificate.volume_a
    );
    assert!(
        (certificate.volume_b - analytic).abs() <= tol, // H-3
        "the certified operand B volume {} must match the analytic prism volume {analytic}",
        certificate.volume_b
    );
}

// ---------------------------------------------------------------------------
// (2) A plain polygon prism still takes the exact path (bit-compat pin).
// ---------------------------------------------------------------------------

#[test]
fn plain_polygon_prism_takes_the_exact_path() {
    bd_bridge::reset_prism_conic_fallbacks();
    let amount = 3.0;

    let prism = SolidSpec::Prism {
        profile: square(0.0, 1.0),
        amount,
        both: false,
    };
    let prism_rows = rows_of(&prism);

    // A polygon prism never falls back: the exact span arm owns the ring.
    assert_eq!(
        bd_bridge::prism_conic_fallbacks(),
        0,
        "a plain polygon prism must stay on the exact path"
    );

    // Bit-compat pin: the exact arm is literally the two-station loft between
    // the ring and its normal offset.
    let loft = SolidSpec::Loft {
        sections: vec![square(0.0, 1.0), square(amount, 1.0)],
        closed: false,
        reconcile: true,
    };
    let loft_rows = rows_of(&loft);
    assert_eq!(
        row_bits(&prism_rows),
        row_bits(&loft_rows),
        "the polygon prism rows must be bit-identical to its two-station loft"
    );
}

// ---------------------------------------------------------------------------
// (3) A SectionPrism with a conic hole resolves the fallback and preserves the
// negated hole orientation.
// ---------------------------------------------------------------------------

#[test]
fn section_prism_hole_orientation_is_negated() {
    let (w, hh, r, amount) = (2.0, 1.5, 0.5, 4.0);
    let outer = rounded_section(0.0, w, hh, r);
    let hole = rounded_section(0.0, w * 0.5, hh * 0.5, r * 0.5);

    let section = SolidSpec::SectionPrism {
        profile: outer,
        holes: vec![hole.clone()],
        amount,
        both: false,
    };
    let hole_prism = SolidSpec::Prism {
        profile: hole,
        amount,
        both: false,
    };

    let section_rows = rows_of(&section);
    let hole_rows = rows_of(&hole_prism);
    assert!(
        section_rows.len() > hole_rows.len(),
        "the section carries the outer rows plus the hole rows"
    );

    let outer_n = section_rows.len() - hole_rows.len();
    for (k, hr) in hole_rows.iter().enumerate() {
        let sr = &section_rows[outer_n + k];
        assert_eq!(
            sr.numerator, hr.numerator,
            "the hole numerator is preserved"
        ); // H-3
        assert_eq!(sr.weights, hr.weights, "the hole weights are preserved"); // H-3
        assert_eq!(
            sr.orientation.to_bits(),
            (-hr.orientation).to_bits(),
            "the hole orientation must be negated"
        );
    }
}

// ---------------------------------------------------------------------------
// (4) Determinism of the conic fallback.
// ---------------------------------------------------------------------------

#[test]
fn prism_conic_extraction_is_deterministic() {
    let solid = SolidSpec::Prism {
        profile: rounded_section(0.0, 2.0, 1.5, 0.5),
        amount: 4.0,
        both: false,
    };
    let first = rows_of(&solid);
    let second = rows_of(&solid);
    assert_eq!(
        row_bits(&first),
        row_bits(&second),
        "the conic fallback must be deterministic across runs"
    );
}
