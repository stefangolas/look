//! LP-ADM-1A-BOUNDARY-EXTRACTOR required suite — the neutral certified loft
//! boundary extraction (inert refactor).
//!
//! The packet's suite lives in this integration target. `bd_bridge` is a
//! private module of the `truck123d` library and `lib.rs` is outside this
//! packet's `write_allow`, so the suite compiles the crate's module tree
//! directly with `#[path]` (the CT-405B / atlas-leaf precedent) and reaches the
//! private extractor from there. The module bodies are the landed sources,
//! unchanged; only the test harness is new.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `extractor_rows_match_landed_view_bit_for_bit` — the extractor's side
//!     rows equal the landed `spline_loft_volume_rows` view bit-for-bit on
//!     synthetic line and spline section stacks.
//! (b) `cap_rows_tile_and_reproduce_scalar_cap_flux` — the materialized cap
//!     rows are oriented cap patches (exact planar quad, or the planar fan)
//!     whose certified flux reproduces the single-solid scalar cap term.
//! (c) `internal_seam_edge_ids_match_with_opposite_orientation` — every
//!     internal side seam EdgeId appears exactly twice, with opposite induced
//!     orientation.
//! (d) `provenance_round_trips` — the side and cap provenance serialize and
//!     deserialize back exactly.
//!
//! Plus the obligation-3 checks: `single_solid_bracket_is_bit_identical_to_the_
//! binding_path` (the arm equals the removed Python-binding path bit-for-bit)
//! and `certification_path_does_not_call_the_python_binding` (the removal).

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

use truck_base::evidence::{EnvelopeCase, Refusal};

use bd_bridge::{BoundaryAxis, BoundaryRole, ProfileEdge};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Synthetic loft section fixtures.
// ---------------------------------------------------------------------------

/// The closed unit square at `z`, wound CCW about `+z`, as line edges.
fn line_square(z: f64) -> Vec<ProfileEdge> {
    let corners = [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]];
    (0..4)
        .map(|i| ProfileEdge::Line {
            a: corners[i],
            b: corners[(i + 1) % 4],
        })
        .collect()
}

/// The same square carried by four collinear quadratic spline edges (so the
/// analytic line arm refuses it and the smooth arm runs).
fn spline_square(z: f64) -> Vec<ProfileEdge> {
    let corners = [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]];
    (0..4)
        .map(|i| {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            let mid = [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ];
            ProfileEdge::Spline {
                points: vec![a, mid, b],
                net: None,
            }
        })
        .collect()
}

/// A genuinely curved section: four quadratic spline edges bulging outward
/// from the unit square (the landed `spline_lens` fixture).
fn spline_lens(z: f64) -> Vec<ProfileEdge> {
    let corners = [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]];
    let center = [0.5, 0.5, z];
    (0..4)
        .map(|i| {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]), z];
            let dx = mid[0] - center[0];
            let dy = mid[1] - center[1];
            let len = (dx * dx + dy * dy).sqrt();
            let outward = [mid[0] + 0.15 * dx / len, mid[1] + 0.15 * dy / len, z];
            ProfileEdge::Spline {
                points: vec![a, outward, b],
                net: None,
            }
        })
        .collect()
}

/// One section of the synthetic N-station stack (four bulging spline spans).
fn nstation_lens(z: f64, scale: f64) -> Vec<ProfileEdge> {
    let corners: [[f64; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let center: [f64; 2] = [0.5, 0.5];
    (0..4)
        .map(|i| {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            let dx = mid[0] - center[0];
            let dy = mid[1] - center[1];
            let len = (dx * dx + dy * dy).sqrt();
            let outward = [mid[0] + 0.15 * dx / len, mid[1] + 0.15 * dy / len];
            let point = |q: [f64; 2]| [scale * (q[0] - 0.5), scale * (q[1] - 0.5), z];
            ProfileEdge::Spline {
                points: vec![point(a), point(outward), point(b)],
                net: None,
            }
        })
        .collect()
}

/// The synthetic N-station stack.
fn nstation_sections(n: usize) -> Vec<Vec<ProfileEdge>> {
    (0..n)
        .map(|i| {
            let scale = 1.0 + 0.06 * i as f64;
            let z = 2.0 * i as f64 + 0.05 * (i * i) as f64;
            nstation_lens(z, scale)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Helpers.
// ---------------------------------------------------------------------------

/// The exact bit pattern of one row's numerator, weights and orientation.
fn row_bits(row: &VolumeRow) -> Vec<u64> {
    let mut bits = Vec::new();
    for grid in &row.numerator {
        for point in grid {
            for coordinate in point {
                bits.push(coordinate.to_bits());
            }
        }
    }
    for grid in &row.weights {
        for weight in grid {
            bits.push(weight.to_bits());
        }
    }
    bits.push(row.orientation.to_bits());
    bits
}

fn rows_bit_equal(a: &[VolumeRow], b: &[VolumeRow]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| row_bits(x) == row_bits(y))
}

/// The removed Python-binding path: the landed `binding::volume_facts` per row,
/// summed with the scalar cap term (the pre-change `certified_spline_loft_volume`).
fn binding_path_bracket(sections: &[Vec<ProfileEdge>]) -> (f64, f64, f64) {
    let boundary = bd_bridge::spline_loft_boundary_rows(sections).expect("extract");
    let mut value = 0.0f64;
    let mut lo = 0.0f64;
    let mut hi = 0.0f64;
    for row in &boundary.rows {
        let json = python::binding::volume_facts(row).expect("volume facts");
        let outcome: serde_json::Value = serde_json::from_str(&json).expect("volume json");
        value += outcome["value"].as_f64().expect("value");
        lo += outcome["bracket"]["lo"].as_f64().expect("lo");
        hi += outcome["bracket"]["hi"].as_f64().expect("hi");
    }
    let cap = bd_bridge::spline_loft_scalar_cap(&boundary.loops).expect("scalar cap");
    value += cap;
    lo += cap;
    hi += cap;
    if value < 0.0 {
        (value.abs(), -hi, -lo)
    } else {
        (value, lo, hi)
    }
}

// ---------------------------------------------------------------------------
// (a) The extractor's side rows equal the landed view bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn extractor_rows_match_landed_view_bit_for_bit() {
    let cases = [
        ("line-line", vec![line_square(0.0), line_square(5.0)]),
        ("spline-line", vec![spline_square(0.0), line_square(5.0)]),
        (
            "spline-spline",
            vec![spline_square(0.0), spline_square(5.0)],
        ),
        ("lens-lens", vec![spline_lens(0.0), spline_lens(5.0)]),
    ];
    for (name, sections) in cases {
        let boundary = bd_bridge::spline_loft_boundary_rows(&sections).expect("extract");
        let (rows, loops) = bd_bridge::spline_loft_volume_rows(&sections).expect("landed view");
        assert!(
            rows_bit_equal(&boundary.rows, &rows),
            "{name}: the extractor rows must equal the landed view bit-for-bit"
        );
        assert_eq!(
            boundary.provenance.len(),
            boundary.rows.len(),
            "{name}: one provenance row per side row"
        );
        assert_eq!(
            loops.len(),
            boundary.loops.len(),
            "{name}: the recorded loops are carried through"
        );
        assert!(loops.len() >= 2, "{name}: a loft has at least two sections");
    }
}

// ---------------------------------------------------------------------------
// (b) Cap rows tile the cap region and reproduce the scalar cap flux.
// ---------------------------------------------------------------------------

#[test]
fn cap_rows_tile_and_reproduce_scalar_cap_flux() {
    // `spline_square` caps are exact planar quads (one row per cap);
    // `spline_lens` caps are the planar fan (one row per section span, two
    // caps).
    let cases = [
        ("quad", vec![spline_square(0.0), spline_square(5.0)], 2usize),
        ("fan", vec![spline_lens(0.0), spline_lens(5.0)], 8usize),
    ];
    for (name, sections, expected_rows) in cases {
        let (value, _, _) =
            bd_bridge::certified_spline_loft_volume(&sections).expect("single-solid arm");
        let boundary = bd_bridge::spline_loft_boundary_rows(&sections).expect("extract");
        let caps = boundary.caps.as_ref().expect("an exact planar cap exists");
        assert_eq!(caps.rows.len(), expected_rows, "{name}: cap row count");
        assert_eq!(
            caps.provenance.len(),
            caps.rows.len(),
            "{name}: one provenance row per cap row"
        );
        assert!(
            caps.provenance.iter().all(|p| p.role == BoundaryRole::Cap),
            "{name}: every cap row carries the cap role"
        );

        let mut side_value = 0.0f64;
        for row in &boundary.rows {
            side_value += bd_bridge::certify_boundary_row(row).expect("side row").0;
        }
        let scalar_cap = value - side_value;

        let mut cap_lo = 0.0f64;
        let mut cap_hi = 0.0f64;
        for row in &caps.rows {
            let (_, lo, hi) = bd_bridge::certify_boundary_row(row).expect("cap row");
            cap_lo += lo;
            cap_hi += hi;
        }
        let tolerance = 1.0e-9 * (1.0 + scalar_cap.abs()); // H-3
        assert!(
            cap_lo - tolerance <= scalar_cap && scalar_cap <= cap_hi + tolerance, // H-3
            "{name}: the scalar cap {scalar_cap} must lie in the cap-row bracket [{cap_lo}, {cap_hi}]"
        );

        // The fan's radial seams are interior boundaries: each radial EdgeId
        // appears exactly twice across the cap rows with opposite orientation.
        let mut radial: Vec<(bd_bridge::BoundaryEdgeId, Vec<i8>)> = Vec::new();
        for provenance in &caps.provenance {
            for edge in &provenance.edges {
                if edge.id.axis == BoundaryAxis::Section {
                    if let Some(entry) = radial.iter_mut().find(|(id, _)| *id == edge.id) {
                        entry.1.push(edge.sign);
                    } else {
                        radial.push((edge.id, vec![edge.sign]));
                    }
                }
            }
        }
        for (id, signs) in &radial {
            assert_eq!(
                signs.len(),
                2,
                "{name}: radial {id:?} must be shared by exactly two cap rows"
            );
            assert_eq!(
                signs[0] + signs[1],
                0,
                "{name}: radial {id:?} signs {signs:?} must be opposite"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (c) Internal seam EdgeIds match their partner with opposite orientation.
// ---------------------------------------------------------------------------

#[test]
fn internal_seam_edge_ids_match_with_opposite_orientation() {
    // (span count, station segment count) per fixture.
    let cases = [
        (
            "line-2station",
            vec![line_square(0.0), line_square(5.0)],
            4usize,
            1usize,
        ),
        (
            "lens-2station",
            vec![spline_lens(0.0), spline_lens(5.0)],
            4,
            1,
        ),
        ("lens-10station", nstation_sections(10), 4, 9),
    ];
    for (name, sections, span_count, segment_count) in cases {
        let boundary = bd_bridge::spline_loft_boundary_rows(&sections).expect("extract");
        let mut groups: Vec<(bd_bridge::BoundaryEdgeId, Vec<i8>)> = Vec::new();
        for provenance in &boundary.provenance {
            for edge in &provenance.edges {
                if let Some(entry) = groups.iter_mut().find(|(id, _)| *id == edge.id) {
                    entry.1.push(edge.sign);
                } else {
                    groups.push((edge.id, vec![edge.sign]));
                }
            }
        }
        let mut doubled = 0usize;
        for (id, signs) in &groups {
            assert!(
                signs.len() <= 2,
                "{name}: edge {id:?} appears {} times (a native seam has two sides)",
                signs.len()
            );
            if signs.len() == 2 {
                assert_eq!(
                    signs[0] + signs[1],
                    0,
                    "{name}: edge {id:?} signs {signs:?} must be opposite"
                );
                doubled += 1;
            }
        }
        let expected_doubled = span_count * (2 * segment_count - 1);
        assert_eq!(
            doubled, expected_doubled,
            "{name}: the number of doubled internal seams"
        );
    }
}

// ---------------------------------------------------------------------------
// (d) Provenance round-trips.
// ---------------------------------------------------------------------------

#[test]
fn provenance_round_trips() {
    let sections = vec![spline_lens(0.0), spline_lens(5.0)];
    let boundary = bd_bridge::spline_loft_boundary_rows(&sections).expect("extract");
    let side_json = serde_json::to_string(&boundary.provenance).expect("serialize side");
    let side_back: Vec<bd_bridge::BoundaryRowProvenance> =
        serde_json::from_str(&side_json).expect("deserialize side");
    assert_eq!(side_back, boundary.provenance, "side provenance round-trip");

    let caps = boundary.caps.as_ref().expect("caps");
    let cap_json = serde_json::to_string(&caps.provenance).expect("serialize cap");
    let cap_back: Vec<bd_bridge::BoundaryRowProvenance> =
        serde_json::from_str(&cap_json).expect("deserialize cap");
    assert_eq!(cap_back, caps.provenance, "cap provenance round-trip");
}

// ---------------------------------------------------------------------------
// Obligation 3: bit-identical bracket, and the closed case still refuses.
// ---------------------------------------------------------------------------

#[test]
fn single_solid_bracket_is_bit_identical_to_the_binding_path() {
    let cases = [
        ("line-line", vec![line_square(0.0), line_square(5.0)]),
        ("spline-line", vec![spline_square(0.0), line_square(5.0)]),
        (
            "spline-spline",
            vec![spline_square(0.0), spline_square(5.0)],
        ),
        ("lens-lens", vec![spline_lens(0.0), spline_lens(5.0)]),
    ];
    for (name, sections) in cases {
        let (value, lo, hi) =
            bd_bridge::certified_spline_loft_volume(&sections).expect("new internal path");
        let (ref_value, ref_lo, ref_hi) = binding_path_bracket(&sections);
        assert_eq!(value.to_bits(), ref_value.to_bits(), "{name}: value");
        assert_eq!(lo.to_bits(), ref_lo.to_bits(), "{name}: bracket lo");
        assert_eq!(hi.to_bits(), ref_hi.to_bits(), "{name}: bracket hi");
    }
}

#[test]
fn closed_spline_loft_is_admitted_by_the_exact_ruled_arm() {
    // LP-LOFT-SPLINE-STATIONS-1: a closed spline-station chain now has an exact
    // polynomial-Bezier ruled carrier (the same arm the open stack uses, with
    // the caps suppressed), so the single-solid volume arm admits it rather
    // than falling back to the smooth certificate that cannot close it.
    let sections = vec![spline_square(0.0), spline_square(5.0)];
    let closed = bd_bridge::SolidSpec::Loft {
        sections: sections.clone(),
        closed: true,
        reconcile: true,
    };
    let value = bd_bridge::solid_volume(&closed).expect("the closed spline loft is admitted");
    let expected =
        bd_bridge::loft_carrier_volume(&sections, true).expect("the exact ruled carrier");
    assert_eq!(
        value.to_bits(),
        expected.to_bits(),
        "the executor and the exact ruled arm agree bit-for-bit"
    );
}

#[test]
fn certification_path_does_not_call_the_python_binding() {
    let source = include_str!("../src/bd_bridge.rs");
    let start = source
        .find("fn certified_spline_loft_volume")
        .expect("the arm exists");
    let end = source[start..]
        .find("fn member_sections")
        .expect("the arm's successor exists")
        + start;
    let body = &source[start..end];
    assert!(
        !body.contains("volume_facts"),
        "the single-solid arm must not call the Python binding"
    );
}
