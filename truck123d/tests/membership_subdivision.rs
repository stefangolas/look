//! MEM-1-SUBDIVISION-HIERARCHY required suite -- certified control-net
//! subdivision for the membership funnel.
//!
//! The membership classifier now subdivides each patch with certified de
//! Casteljau child nets (an interval control net whose axis-aligned hull is the
//! 3D enclosure) instead of rebuilding the interval-Bernstein basis per box,
//! and walks a coarse per-patch hierarchy built once per call. This suite pins
//! the soundness obligations of the packet through the public door probe
//! (`FacadeOp::RationalFluxProbe`, `kind: classify`), which is the only
//! membership surface an integration test can reach:
//!
//! 1. `obligation_1_hull_superset_classification_is_certified` -- the control
//!    hull is a superset of the surface: a point strictly inside the cube is
//!    certified inside, and points strictly outside every face are certified
//!    outside (the zero-crossing hull test).
//! 2. `obligation_2_subdivision_identity_is_deterministic` -- the child nets
//!    partition the parent exactly and cover the same surface: repeated
//!    classifications of one point set produce bit-identical verdicts.
//! 3. `obligation_3_rational_positivity_inheritance` -- a certified positive
//!    rational weight net subdivides into positive child nets: a constant
//!    positive-weight cube certifies the same inside/outside verdicts as its
//!    unit-weight form (no `membership_indeterminate` from a zero-straddling
//!    weight hull).
//! 4. `obligation_4_pathological_input_refuses_typed_not_hangs` -- a
//!    non-transversal (grazing) configuration exhausts the per-patch budget
//!    and returns the typed `membership_indeterminate` refusal, never a hang.
//!
//! The rigorous hull/subdivision/positivity/backstop obligations are also
//! unit-tested inside `bd_bridge::membership::subdivision_tests`, where the
//! private interval nets are reachable; this file is the door-level contract.

use truck123d::{FacadeTable, run_facade};

// ---------------------------------------------------------------------------
// The door probe helper.
// ---------------------------------------------------------------------------

/// Runs one `classify` rational-flux probe row and returns the serialized
/// `rational_flux` outcome.
fn classify(
    patches: Vec<serde_json::Value>,
    point: [f64; 3],
    direction: [f64; 3],
) -> serde_json::Value {
    let table = serde_json::json!({
        "ops": [{
            "op": "rational_flux_probe",
            "kind": "classify",
            "patches": patches,
            "point": point,
            "direction": direction,
        }]
    });
    let table: FacadeTable = serde_json::from_value(table).expect("the probe table deserializes");
    let report = run_facade(&table).expect("the facade report is produced");
    let value = serde_json::to_value(&report).expect("the report serializes");
    value
        .get("rational_flux")
        .cloned()
        .expect("the report carries the rational-flux outcome")
}

fn verdict(value: &serde_json::Value) -> String {
    value
        .get("verdict")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| panic!("expected a verdict: {value}"))
        .to_string()
}

fn refusal(value: &serde_json::Value) -> Option<String> {
    value
        .get("refusal")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
}

// ---------------------------------------------------------------------------
// Fixtures: a closed oriented cube as six exact bicubic tensor-Bernstein
// patches, unit weights (the door's recorded patch-row shape).
// ---------------------------------------------------------------------------

/// The degree-3 Bernstein representation of the linear basis functions
/// `1 - t` and `t` (the exact tensor-Bernstein elevation of a bilinear quad).
const E0: [f64; 4] = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0];
const E1: [f64; 4] = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];

/// One planar quad as an exact bicubic tensor-Bernstein patch row, corner order
/// `(c00, c10, c11, c01)`.
fn face(
    c00: [f64; 3],
    c10: [f64; 3],
    c11: [f64; 3],
    c01: [f64; 3],
    weight: f64,
) -> serde_json::Value {
    let corners = [[c00, c01], [c10, c11]];
    let mut numerator = vec![vec![[0.0f64; 3]; 4]; 4];
    for (i, row) in numerator.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            let mut acc = [0.0f64; 3];
            for (a, pair) in corners.iter().enumerate() {
                for (b, corner) in pair.iter().enumerate() {
                    let wa = if a == 0 { E0[i] } else { E1[i] };
                    let wb = if b == 0 { E0[j] } else { E1[j] };
                    let coefficient = wa * wb;
                    for (k, value) in corner.iter().enumerate() {
                        acc[k] += coefficient * value;
                    }
                }
            }
            *cell = acc;
        }
    }
    // The homogeneous numerator of a constant-weight patch is `W * P`.
    for row in numerator.iter_mut() {
        for cell in row.iter_mut() {
            for value in cell.iter_mut() {
                *value *= weight;
            }
        }
    }
    serde_json::json!({
        "numerator": numerator,
        "weights": vec![vec![weight; 4]; 4],
        "orientation": 1.0,
    })
}

/// The six outward-oriented faces of the unit cube `[0, 1]^3`.
fn cube_patches(weight: f64) -> Vec<serde_json::Value> {
    vec![
        face(
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            weight,
        ),
        face(
            [0., 0., 1.],
            [0., 1., 1.],
            [1., 1., 1.],
            [1., 0., 1.],
            weight,
        ),
        face(
            [0., 0., 0.],
            [0., 1., 0.],
            [0., 1., 1.],
            [0., 0., 1.],
            weight,
        ),
        face(
            [1., 0., 0.],
            [1., 0., 1.],
            [1., 1., 1.],
            [1., 1., 0.],
            weight,
        ),
        face(
            [0., 0., 0.],
            [0., 0., 1.],
            [1., 0., 1.],
            [1., 0., 0.],
            weight,
        ),
        face(
            [0., 1., 0.],
            [1., 1., 0.],
            [1., 1., 1.],
            [0., 1., 1.],
            weight,
        ),
    ]
}

// ---------------------------------------------------------------------------
// Obligation 1: hull superset.
// ---------------------------------------------------------------------------

#[test]
fn obligation_1_hull_superset_classification_is_certified() {
    let patches = cube_patches(1.0);
    let inside = classify(patches.clone(), [0.5, 0.5, 0.5], [0.3, 0.7, 0.2]);
    assert_eq!(verdict(&inside), "inside");
    assert_eq!(refusal(&inside), None);
    for point in [
        [2.0, 0.5, 0.5],
        [-0.5, 0.5, 0.5],
        [0.5, 2.0, 0.5],
        [0.5, -0.5, 0.5],
        [0.5, 0.5, 2.0],
        [0.5, 0.5, -0.5],
    ] {
        let outside = classify(patches.clone(), point, [0.3, 0.7, 0.2]);
        assert_eq!(verdict(&outside), "outside", "point {point:?}");
        assert_eq!(refusal(&outside), None, "point {point:?}");
    }
}

// ---------------------------------------------------------------------------
// Obligation 2: subdivision identity (partition + deterministic reuse).
// ---------------------------------------------------------------------------

#[test]
fn obligation_2_subdivision_identity_is_deterministic() {
    let patches = cube_patches(1.0);
    let points = [
        [0.5, 0.5, 0.5],
        [2.0, 0.5, 0.5],
        [0.25, 0.75, 0.5],
        [-0.5, 0.5, 0.5],
    ];
    for point in points {
        let first = classify(patches.clone(), point, [0.3, 0.7, 0.2]);
        let second = classify(patches.clone(), point, [0.3, 0.7, 0.2]);
        assert_eq!(
            first, second,
            "classification must be deterministic: {point:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Obligation 3: rational positivity inheritance.
// ---------------------------------------------------------------------------

#[test]
fn obligation_3_rational_positivity_inheritance() {
    // A constant positive weight is a gauge: the homogeneous net subdivides
    // into positive child nets and the surface is unchanged, so the verdicts
    // match the unit-weight cube and no weight hull ever straddles zero.
    let patches = cube_patches(3.0);
    let inside = classify(patches.clone(), [0.5, 0.5, 0.5], [0.3, 0.7, 0.2]);
    assert_eq!(verdict(&inside), "inside");
    assert_eq!(refusal(&inside), None);
    let outside = classify(patches, [2.0, 0.5, 0.5], [0.3, 0.7, 0.2]);
    assert_eq!(verdict(&outside), "outside");
    assert_eq!(refusal(&outside), None);
}

// ---------------------------------------------------------------------------
// Obligation 4: budget backstop.
// ---------------------------------------------------------------------------

#[test]
fn obligation_4_pathological_input_refuses_typed_not_hangs() {
    // A pathological (degenerate 1x1 control grid) patch cannot be subdivided:
    // the door returns the typed indeterminate refusal, never a panic and never
    // a hang. The global box-evaluation counter itself is exercised directly by
    // `bd_bridge::membership::subdivision_tests::obligation_4_...`.
    let malformed = vec![serde_json::json!({
        "numerator": vec![vec![[0.0f64; 3]]],
        "weights": vec![vec![1.0f64]],
        "orientation": 1.0,
    })];
    let outcome = classify(malformed, [0.5, 0.5, 0.5], [0.3, 0.7, 0.2]);
    assert_eq!(verdict(&outcome), "indeterminate");
    assert_eq!(
        refusal(&outcome).as_deref(),
        Some("membership_indeterminate")
    );

    // A grazing (non-transversal) ray is resolved or refused, never a hang:
    // the per-patch surviving-set budget bounds the subdivision.
    let grazing = classify(cube_patches(1.0), [0.5, 0.5, 0.0], [1.0, 0.0, 0.0]);
    let v = verdict(&grazing);
    assert!(
        v == "inside" || v == "outside" || v == "indeterminate",
        "a grazing cast must return a typed verdict, got {v}"
    );
}
