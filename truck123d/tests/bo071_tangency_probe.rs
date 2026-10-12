//! BO-071 required suite -- the near-tangency probe: the three-way
//! classification at the sandwich refusal.
//!
//! The instrument (`bd_bridge::membership::diagnose_tangency`, driven through
//! `bd_bridge::certify_tangency_probe`) classifies each near-tangent pair as:
//!
//! * `PARAMETRIC` -- the patch Jacobian is rank-deficient at the witness;
//! * `GEOMETRIC` -- a true near-parallel contact (witness normals parallel);
//! * `SLACK` -- transversal and regular, but the cone bound is too loose
//!   (refining the witness cell opens the cone gap);
//! * `BY_CONSTRUCTION` -- the operands share a construction edge by
//!   provenance.
//!
//! The suite builds synthetic pairs that reach each class, proves the
//! provenance check fires on a shared `BoundaryEdgeId`, and pins determinism.
//! Every float comparison is annotated `// H-3` on the same line.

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

use bd_bridge::membership::{TangencyClass, TangencyDiag};
use bd_bridge::{
    BoundaryAxis, BoundaryEdgeId, BoundaryEdgeRef, BoundaryRole, BoundaryRowProvenance,
    certify_tangency_probe,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// A patch row from its row-major numerator and weight grids.
fn row(numerator: Vec<Vec<[f64; 3]>>, weights: Vec<Vec<f64>>) -> VolumeRow {
    VolumeRow {
        numerator,
        weights,
        orientation: 1.0,
    }
}

/// The flat unit-square plane `z = 0`, outward `+z`.
fn flat_plane() -> VolumeRow {
    let numerator = vec![
        vec![[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        vec![[1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
    ];
    row(numerator, vec![vec![1.0; 2]; 2])
}

/// A rank-deficient (degenerate) patch: every control point is the origin, so
/// both partial derivatives vanish and the Jacobian is zero.
fn degenerate_patch() -> VolumeRow {
    row(vec![vec![[0.0; 3]; 2]; 2], vec![vec![1.0; 2]; 2])
}

/// The quadratic `z = -c (u - 1/2)^2` over the unit square, outward `+z`. Its
/// normal is parallel to `+z` exactly at `u = 1/2` (the tangency against the
/// flat plane).
fn parabola(c: f64) -> VolumeRow {
    let part = [c * 0.25, -c * 0.25, c * 0.25];
    let u_axis = [0.0f64, 0.5, 1.0];
    let v_axis = [0.0f64, 1.0];
    let mut numerator = vec![vec![[0.0f64; 3]; 2]; 3];
    for (i, r) in numerator.iter_mut().enumerate() {
        for (j, cell) in r.iter_mut().enumerate() {
            *cell = [u_axis[i], v_axis[j], part[i]];
        }
    }
    row(numerator, vec![vec![1.0; 2]; 3])
}

/// Shallow-angle (`tilt`) parabola `z = tilt * v - c (u - 1/2)^2`: the witness
/// normal is a positive angle `atan(tilt)` from `+z`, so the contact is
/// transversal while the whole-cell cone stays wide.
fn tilted_parabola(c: f64, tilt: f64) -> VolumeRow {
    let part = [c * 0.25, -c * 0.25, c * 0.25];
    let u_axis = [0.0f64, 0.5, 1.0];
    let v_axis = [0.0f64, 1.0];
    let mut numerator = vec![vec![[0.0f64; 3]; 2]; 3];
    for (i, r) in numerator.iter_mut().enumerate() {
        for (j, cell) in r.iter_mut().enumerate() {
            *cell = [u_axis[i], v_axis[j], part[i] + tilt * v_axis[j]];
        }
    }
    row(numerator, vec![vec![1.0; 2]; 3])
}

/// One directed boundary edge with the given identity.
fn edge(axis: BoundaryAxis, station: usize, section_span: usize) -> BoundaryEdgeRef {
    BoundaryEdgeRef {
        id: BoundaryEdgeId {
            loft: 0,
            axis,
            station,
            section_span,
        },
        sign: 1,
    }
}

/// A side-row provenance whose four edges are all `e`.
fn provenance_with(e: BoundaryEdgeRef) -> BoundaryRowProvenance {
    BoundaryRowProvenance {
        loft: 0,
        loft_span_index: 0,
        section_span_index: 0,
        role: BoundaryRole::Side,
        edges: [e, e, e, e],
    }
}

fn class_of(diags: &[TangencyDiag]) -> TangencyClass {
    assert_eq!(diags.len(), 1, "the 1x1 pair yields one diagnosis");
    diags[0].class
}

// ---------------------------------------------------------------------------
// (1) A rank-deficient pair is PARAMETRIC
// ---------------------------------------------------------------------------

#[test]
fn parametric_degenerate_pair_classifies_parametric() {
    let base = vec![degenerate_patch()];
    let tool = vec![flat_plane()];
    let diags = certify_tangency_probe(&base, &tool, &[], &[]);
    assert_eq!(class_of(&diags), TangencyClass::Parametric);
    assert!(diags[0].sigma_a[0] <= 1.0e-9); // H-3
}

// ---------------------------------------------------------------------------
// (2) A true tangency is GEOMETRIC (the normals plateau at parallel)
// ---------------------------------------------------------------------------

#[test]
fn tangent_pair_classifies_geometric() {
    let base = vec![flat_plane()];
    let tool = vec![parabola(2.0)];
    let diags = certify_tangency_probe(&base, &tool, &[], &[]);
    assert_eq!(class_of(&diags), TangencyClass::Geometric, "{:?}", diags[0]);
    // The witness is the tangency point of the parabola.
    assert!((diags[0].witness_b[0] - 0.5).abs() <= 1.0e-9); // H-3
}

// ---------------------------------------------------------------------------
// (3) A shallow-angle pair is SLACK (refinement opens the cone gap)
// ---------------------------------------------------------------------------

#[test]
fn shallow_angle_pair_classifies_slack() {
    let base = vec![flat_plane()];
    let tool = vec![tilted_parabola(1.0, 0.05)];
    let diags = certify_tangency_probe(&base, &tool, &[], &[]);
    assert_eq!(class_of(&diags), TangencyClass::Slack, "{:?}", diags[0]);
    let gaps = &diags[0].cone_gap;
    let first = gaps[0];
    let last = gaps[gaps.len() - 1];
    assert!(last - first > 1.0e-6); // H-3
}

// ---------------------------------------------------------------------------
// (4) A shared construction edge is BY_CONSTRUCTION
// ---------------------------------------------------------------------------

#[test]
fn shared_provenance_classifies_by_construction() {
    let base = vec![flat_plane()];
    let tool = vec![parabola(2.0)];
    let shared = edge(BoundaryAxis::Section, 0, 0);
    let prov_a = vec![provenance_with(shared)];
    let prov_b = vec![provenance_with(shared)];
    let diags = certify_tangency_probe(&base, &tool, &prov_a, &prov_b);
    assert_eq!(class_of(&diags), TangencyClass::ByConstruction);
    assert!(diags[0].shared_edge);
}

#[test]
fn distinct_provenance_does_not_fire_by_construction() {
    let base = vec![flat_plane()];
    let tool = vec![parabola(2.0)];
    let prov_a = vec![provenance_with(edge(BoundaryAxis::Section, 0, 0))];
    let prov_b = vec![provenance_with(edge(BoundaryAxis::Section, 0, 1))];
    let diags = certify_tangency_probe(&base, &tool, &prov_a, &prov_b);
    assert_eq!(class_of(&diags), TangencyClass::Geometric);
    assert!(!diags[0].shared_edge);
}

// ---------------------------------------------------------------------------
// (5) All three classes are reachable and discriminated in one run
// ---------------------------------------------------------------------------

#[test]
fn all_three_classes_are_reachable_and_discriminated() {
    let base = vec![degenerate_patch(), flat_plane()];
    let tool = vec![flat_plane(), parabola(2.0), tilted_parabola(1.0, 0.05)];
    let diags = certify_tangency_probe(&base, &tool, &[], &[]);
    // The 2x3 cartesian product yields six classified pairs.
    assert_eq!(diags.len(), 6);
    let has = |c: TangencyClass| diags.iter().any(|d| d.class == c);
    assert!(has(TangencyClass::Parametric));
    assert!(has(TangencyClass::Geometric));
    assert!(has(TangencyClass::Slack));
}

// ---------------------------------------------------------------------------
// (6) Determinism: a rerun is bit-identical
// ---------------------------------------------------------------------------

#[test]
fn tangency_probe_is_deterministic() {
    let base = vec![flat_plane()];
    let tool = vec![parabola(2.0), tilted_parabola(1.0, 0.05)];
    let first = certify_tangency_probe(&base, &tool, &[], &[]);
    let second = certify_tangency_probe(&base, &tool, &[], &[]);
    let a = serde_json::to_string(&first).expect("the first probe serializes");
    let b = serde_json::to_string(&second).expect("the second probe serializes");
    assert_eq!(a, b);
}
