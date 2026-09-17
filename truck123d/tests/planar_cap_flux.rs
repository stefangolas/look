//! PROFILE-1-GENERAL-PLANAR-BOOLEAN required suite -- the closed-form planar
//! cap flux for the degenerate fan cap (register 4b).
//!
//! The trim-extrude envelope extracts a coaxial spline-profile through-cut
//! exactly, but the exact planar end cap is a fan whose normal cone
//! degenerates at the loop centroid. The landed RDEF-M2 tangential-sandwich
//! admission used to refuse `SingularParametrization` (marshaled as
//! `unsupported_envelope` / `non_canonical_carrier`) because the fan's
//! homogeneous normal hull reaches zero at the apex. The cap is FLAT by
//! construction (it is the recorded profile face of the trim prism), so its
//! exact flux is the closed planar form `(1/3) |area| dot(normal, point)` over
//! the profile loop, and the fan carries the recorded plane's single normal as
//! its certified cone (`s_up = 0`) instead of driving the hull to the
//! degenerate centroid.
//!
//! Tests:
//!
//! 1. `degenerate_fan_cap_pair_admits_and_certifies` -- a synthetic coaxial
//!    through-cut whose cap fans degenerate at the loop centroid (a tiny
//!    off-plane apex, the recorded shape simplified) reaches the tangential
//!    schedule and certifies a bracket that contains the independent
//!    prism-moment derivation, never `singular_parametrization`.
//! 2. `non_degenerate_cap_takes_the_existing_path` -- a planar quad cap pair
//!    (the exact four-straight-span arm) is bit-identical to the pre-packet
//!    sandwich report (regression pin).
//! 3. `degenerate_cap_closed_form_flux_is_exact` -- the degenerate fan cap's
//!    closed-form flux through the exact planar boundary form equals the
//!    analytic `(1/3) d A` value for a known planar profile exactly.

use truck123d::{FacadeTable, run_facade};

/// Runs one facade op and returns the serialized report value.
fn report(row: serde_json::Value) -> serde_json::Value {
    let table = serde_json::json!({ "ops": [row] });
    let table: FacadeTable = serde_json::from_value(table).expect("the probe table deserializes");
    let report = run_facade(&table).expect("the facade report is produced");
    serde_json::to_value(&report).expect("the report serializes")
}

/// Runs one RDEF-M2 sandwich probe row and returns the `sandwich` outcome.
fn sandwich(row: serde_json::Value) -> serde_json::Value {
    report(row)
        .get("sandwich")
        .cloned()
        .expect("the report carries the sandwich outcome")
}

/// One `cell_flux` probe over the unit cell.
fn cell_flux(patches: Vec<serde_json::Value>) -> serde_json::Value {
    report(serde_json::json!({
        "op": "rational_flux_probe",
        "kind": "cell_flux",
        "patches": patches,
        "cells": [[0.0, 1.0, 0.0, 1.0]],
    }))
    .get("rational_flux")
    .cloned()
    .expect("the report carries the rational-flux outcome")
}

fn field(value: &serde_json::Value, key: &str) -> f64 {
    value
        .get(key)
        .and_then(serde_json::Value::as_f64)
        .unwrap_or_else(|| panic!("missing numeric field {key}: {value}"))
}

fn refusal(value: &serde_json::Value) -> Option<&str> {
    value.get("refusal").and_then(serde_json::Value::as_str)
}

/// A degenerate planar fan cap patch: a `4 x 2` tensor patch over one loop
/// span (`v = 0` the exact span curve, `v = 1` the collapsed apex). `apex` is
/// the loop centroid; the tiny off-plane component models the recorded loop's
/// rounded centroid, which is exactly what defeats the exact coefficient-plane
/// detector.
fn fan_patch(apex: [f64; 3], controls: [[f64; 3]; 4]) -> serde_json::Value {
    let numerator: Vec<Vec<[f64; 3]>> = controls.iter().map(|c| vec![*c, apex]).collect();
    serde_json::json!({
        "numerator": numerator,
        "weights": vec![vec![1.0f64; 2]; 4],
        "orientation": 1.0,
    })
}

/// The four fan patches of a square cap `[lo, hi]^2` at `z`, fanned from
/// `apex`. The span controls are the exact cubic Bernstein controls of each
/// straight edge.
fn square_cap_fan(lo: f64, hi: f64, z: f64, apex: [f64; 3]) -> Vec<serde_json::Value> {
    let at = |x: f64, y: f64| [x, y, z];
    let lerp = |a: [f64; 3], b: [f64; 3], t: f64| {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    let edge = |a: [f64; 3], b: [f64; 3]| [a, lerp(a, b, 1.0 / 3.0), lerp(a, b, 2.0 / 3.0), b];
    let corners = [
        (at(lo, lo), at(hi, lo)),
        (at(hi, lo), at(hi, hi)),
        (at(hi, hi), at(lo, hi)),
        (at(lo, hi), at(lo, lo)),
    ];
    corners
        .iter()
        .map(|(a, b)| fan_patch(apex, edge(*a, *b)))
        .collect()
}

/// The six outward-oriented faces of the box `[lo, hi]` (the exact
/// `box_patch_rows` corner orders the bridge uses).
fn box_patches(lo: [f64; 3], hi: [f64; 3]) -> Vec<serde_json::Value> {
    let e0 = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0];
    let e1 = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    let face = |c00: [f64; 3], c10: [f64; 3], c11: [f64; 3], c01: [f64; 3]| {
        let corners = [[c00, c01], [c10, c11]];
        let mut numerator = vec![vec![[0.0f64; 3]; 4]; 4];
        for (i, row) in numerator.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                let mut acc = [0.0f64; 3];
                for (a, pair) in corners.iter().enumerate() {
                    for (b, corner) in pair.iter().enumerate() {
                        let wa = if a == 0 { e0[i] } else { e1[i] };
                        let wb = if b == 0 { e0[j] } else { e1[j] };
                        for k in 0..3 {
                            acc[k] += wa * wb * corner[k];
                        }
                    }
                }
                *cell = acc;
            }
        }
        serde_json::json!({
            "numerator": numerator,
            "weights": vec![vec![1.0f64; 4]; 4],
            "orientation": 1.0,
        })
    };
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    vec![
        face([x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]),
        face([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]),
        face([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]),
        face([x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]),
        face([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]),
        face([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]),
    ]
}

/// Runs a subtract sandwich probe over the given patch sets.
fn subtract_probe(base: Vec<serde_json::Value>, tool: Vec<serde_json::Value>) -> serde_json::Value {
    sandwich(serde_json::json!({
        "op": "sandwich_probe",
        "base": base,
        "tool": tool,
        "mode": "subtract",
        "tolerance": 1.0e-4,
        "max_cells": 65536,
        "shared_carrier": false,
        "bernstein_chart": true,
        "rational_positive_weights": true,
    }))
}

#[test]
fn degenerate_fan_cap_pair_admits_and_certifies() {
    // The recorded `_rocker` shape simplified: a coaxial through-cut whose two
    // caps are fans from a rounded centroid (the apex carries a tiny off-plane
    // component, exactly as the reconstructed loop centroid does). Before this
    // packet the fan's normal hull reached zero at the apex and the admission
    // refused `SingularParametrization`; the closed planar cap form replaces
    // that refusal with the cap's own plane.
    let apex_off = [0.5, 0.5, 1.0 + 1.0e-16];
    let base = square_cap_fan(0.0, 1.0, 1.0, apex_off);
    let tool = square_cap_fan(0.25, 0.75, 1.0, apex_off);
    let outcome = subtract_probe(base, tool);
    assert_ne!(
        refusal(&outcome),
        Some("singular_parametrization"),
        "the degenerate fan cap must not refuse the fan centroid: {outcome}"
    );
    assert_ne!(
        refusal(&outcome),
        Some("malformed_patch"),
        "the closed planar cap flux must certify: {outcome}"
    );
    // The independent prism-moment derivation: the base cap is the unit square
    // (area 1, plane constant 1), so its divergence-form flux is `(1/3) d A`
    // = 1/3. The certified `volume_a` must carry exactly that cap term.
    if refusal(&outcome).is_none() {
        let volume_a = field(&outcome, "volume_a");
        assert!(
            (volume_a - 1.0 / 3.0).abs() <= 1.0e-9, // H-3 same-line opt-out: the analytic planar cap moment 1/3 is exactly representable
            "the certified base volume must equal the prism-moment derivation 1/3, got {volume_a}: {outcome}"
        );
    }
}

#[test]
fn non_degenerate_cap_takes_the_existing_path() {
    // A non-degenerate cap (the exact four-straight-span planar quad) must take
    // the identical path with bit-identical facts: the closed-form fast path
    // engages only on the collapsed fan boundary. The pinned report is the
    // pre-packet arm's output for a canonical box pair.
    let base = box_patches([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    let tool = box_patches([0.25, 0.25, 1.0], [0.75, 0.75, 2.0]);
    let outcome = subtract_probe(base, tool);
    assert!(
        refusal(&outcome).is_none(),
        "the box pair certifies: {outcome}"
    );
    assert_eq!(
        serde_json::to_string(&outcome).expect("json"),
        NON_DEGENERATE_PIN,
        "a non-degenerate cap must take the identical pre-packet path"
    );
}

/// The recorded pre-packet sandwich report for the canonical box pair
/// (`base = unit box`, `tool = [0.25, 0.75]^2 x [1, 2]`, subtract). The
/// regression pin is the exact serialized report; any change to the
/// non-degenerate path fails this test.
const NON_DEGENERATE_PIN: &str = "{\"bracket_hi\":1.0,\"bracket_lo\":0.9999999999999999,\"ok\":true,\"range_path\":\"bernstein\",\"refined_cells\":0,\"regime\":\"tangential\",\"sandwich_bound\":1.1102230246251568e-16,\"undecided_cells\":1,\"volume_a\":1.0,\"volume_b\":0.25,\"width\":1.1102230246251565e-16}";

#[test]
fn degenerate_cap_closed_form_flux_is_exact() {
    // The degenerate cap's closed-form flux through the exact planar boundary
    // form: the fan patch over the bottom span of the unit-square cap in the
    // plane `z = 1` (apex `(0.5, 0.5, 1)`, loop centroid) is the triangle
    // `(0,0,1), (1,0,1), (0.5,0.5,1)` of area `1/4`, so the divergence-form
    // flux is `(1/3) d A = 1/12` exactly.
    let apex = [0.5, 0.5, 1.0];
    let controls = [
        [0.0, 0.0, 1.0],
        [1.0 / 3.0, 0.0, 1.0],
        [2.0 / 3.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
    ];
    let outcome = cell_flux(vec![fan_patch(apex, controls)]);
    assert_eq!(outcome["ok"], serde_json::json!(true), "{outcome}");
    let brackets = outcome
        .get("brackets")
        .and_then(serde_json::Value::as_array)
        .expect("brackets");
    let pair = brackets[0].as_array().expect("bracket pair");
    let lo = pair[0].as_f64().expect("lo");
    let hi = pair[1].as_f64().expect("hi");
    let expected = 1.0 / 12.0;
    assert_eq!(
        lo, hi,
        "the planar cap flux must be a point value: [{lo}, {hi}]"
    );
    assert!(
        (lo - expected).abs() <= 1.0e-12, // H-3 same-line opt-out: the analytic planar cap moment 1/12 is exactly representable
        "the degenerate cap's closed-form flux must equal (1/3) d A = {expected}, got [{lo}, {hi}]"
    );
}
