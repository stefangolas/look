//! truck123d — the pyo3 core of the Truck123d Python Bridge (work packet
//! PB-004-PYO3-CORE, extended by PB-005-PYTHON-FACADE).
//!
//! Scope (see `docs/TRUCK123D_PY_BRIDGE_SPEC.md` §5 and
//! `docs/PY_BRIDGE_CONTRACT.md`): module init, the two-class `Refusal` →
//! exception mapping (`Refused` / `Unresolved`, never a bare `Exception`),
//! serde round-trip of the v1 showcase tables, the GIL policy, and the
//! build123d-shaped Python facade (PB-005). Zero geometric content: the one
//! exercised kernel call (the evidence algebra's `Modulus::compose`) is a
//! landed `truck-base` entry; nothing geometric is computed here. The facade
//! module is a pure table layer — the Python side edits a session table and
//! submits once through the single native entry `run_facade`. No kernel
//! type crosses the boundary except behind opaque handles (`PyTruckSolid`);
//! no `#[pyclass]` sits on a kernel type.
//!
//! GIL policy: every kernel call runs with the GIL released through the
//! single choke point `gil::with_kernel_gil_released` (`Python::detach`).
//! The module is importable as `import truck123d` once built with maturin
//! (see `README.md`).

#![doc = include_str!("../README.md")]
// Clippy 1.97 baseline hygiene (toolchain bump manufactured these on
// clippy-green landings; recorded in loop/STATE.md traps): the certified
// numerical code deliberately indexes by proven invariant
// (`indexing_slicing`), uses NaN-safe negated partial-ord comparisons, and
// carries certificate-shape variant/API choices. Documented and
// semantics-preserving; per-site fixes land with the packets that touch
// those sites.
#![allow(
    clippy::indexing_slicing,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::large_enum_variant,
    clippy::excessive_precision,
    clippy::type_complexity,
    clippy::collapsible_if,
    clippy::get_first,
    clippy::useless_conversion,
    clippy::field_reassign_with_default,
    clippy::needless_range_loop,
    clippy::unnecessary_lazy_evaluations
)]

mod assembly_emit;
pub mod atlas;
// TH-1: the integration suite reaches these private modules through the
// `test-internals` feature; a default build keeps them private.
#[cfg(not(feature = "test-internals"))]
mod bd_bridge;
#[cfg(feature = "test-internals")]
pub mod bd_bridge;
#[cfg(not(feature = "test-internals"))]
mod bo020_shim;
#[cfg(feature = "test-internals")]
pub mod bo020_shim;
// RZ-11: the CSG intermediate representation and the R0/T4 entry stubs (the
// CSG realization program's seam types; `loop/assembly/realize.yaml`).
pub mod csg;
// RZ-12: the CSG realization composed entry (`realize::realize_tree` /
// `realize::realize_csg`) and the R7/R8 observation seam (`observe`).
#[cfg(not(feature = "test-internals"))]
mod exceptions;
#[cfg(feature = "test-internals")]
pub mod exceptions;
#[cfg(not(feature = "test-internals"))]
mod facade;
#[cfg(feature = "test-internals")]
pub mod facade;
#[cfg(not(feature = "test-internals"))]
mod gil;
#[cfg(feature = "test-internals")]
pub mod gil;
#[cfg(not(feature = "test-internals"))]
mod glb_emit;
#[cfg(feature = "test-internals")]
pub mod glb_emit;
#[cfg(not(feature = "test-internals"))]
mod marshal;
#[cfg(feature = "test-internals")]
pub mod marshal;
mod observe;
pub mod realize;
// TH-1: `probe_tub` is only a harness entry; the feature compiles it at the
// crate root so `test_internals` can re-export it.
#[cfg(all(feature = "test-internals", not(test)))]
#[path = "probe_tub.rs"]
pub mod probe_tub;
#[cfg(all(feature = "test-internals", not(test)))]
pub(crate) use atlas::{flux_poly, flux_rational};
// RZ-01: the membership funnel now lives in `oracle/` (declared by `#[path]`
// inside `bd_bridge` so the `#[path] mod bd_bridge;` test harnesses resolve it).
// Re-exported here so the oracle is nameable at the crate root.
pub use bd_bridge::oracle;
#[cfg(not(feature = "test-internals"))]
mod python;
#[cfg(feature = "test-internals")]
pub mod python;
mod spline_ssi;
#[cfg(not(feature = "test-internals"))]
mod stitch;
#[cfg(feature = "test-internals")]
pub mod stitch;
mod tables;

// TH-1: the one integration-test door. Only the `test-internals` feature opens
// it, so a default build exposes exactly the same public API as before.
#[cfg(all(feature = "test-internals", not(test)))]
#[doc(hidden)]
pub mod test_internals {
    pub use crate::atlas;
    pub use crate::atlas::{
        arrangement, bvh, characteristic, chart_exclusion, chart_inclusion, chart4, continuation,
        contract, cosupport, cover, coverage, coverage4, curve_flux, events, flux, flux_poly,
        flux_rational, graph, homogeneous, hull_gate, laws, margin, pair_system, refusal, retire,
        scheduler, tangency, tangent, tangent_cone, tangent_tube, trace_approx, trace_deriv,
        trace_march, trace_tube,
    };
    pub use crate::bd_bridge;
    pub use crate::bo020_shim;
    pub use crate::csg;
    pub use crate::exceptions;
    pub use crate::facade;
    pub use crate::gil;
    pub use crate::glb_emit;
    pub use crate::marshal;
    pub use crate::probe_tub;
    pub use crate::python;
    pub use crate::stitch;

    pub mod leaf {
        pub use crate::realize::leaf::{LeafSolid, seam_analytic_box_leaf};

        pub fn build_leaf(
            recipe: &crate::csg::Recipe,
            place: &crate::csg::Placement,
        ) -> Result<LeafSolid, truck_epistemics::realize::Cause> {
            crate::realize::leaf::build_leaf(recipe, place)
        }
    }
}

#[cfg(test)]
mod test_bridge;

pub use assembly_emit::{
    AssemblyContactIntent, AssemblyNode, AssemblyPart, AssemblyReport, EvidenceRowKind,
    SolidHandle, assembly_occurrence_labels, emit_step_assembly, read_step_assembly,
};
pub use exceptions::{Refused, TruckError, Unresolved};
pub use facade::{AxisValue, FacadeOp, FacadeReport, FacadeTable, ModeValue, run_facade};
pub use gil::ModulusSpec;
pub use glb_emit::{GlbMesh, GlbNodePayload, SrgbColor, emit_glb};
pub use marshal::{
    ExceptionClass, Ledger, Marshaled, MarshaledPayload, RefusedPayload, UnresolvedPayload,
    envelope_case_name, ledger_from_budget, prop_name, truth_name, witness_name,
};
pub use python::PyTruckSolid;
pub use tables::{AmphoraTable, TeapotTable, WaterslideTable};

// BO-020: the contract shim's frozen seam types (the wave base). A declared
// island producer with no production caller yet by design; the connecting
// links are BO-030 (`StitchedSolid`), BO-050 (adjacency semantics) and BO-060
// (`ResultGeometry` / `ResultFacts`).
pub use bo020_shim::{
    BoundaryEdgeId, CanonicalSolid, ResultFacts, ResultGeometry, StitchProvenance, StitchedSolid,
};

// BO-030: the operand stitcher (`L-stitch`): the extracted `SolidSpec` patch
// rows + provenance become a closed truck-topology `StitchedSolid`, and the
// first `boolean_op` call on the stitched pair (`L-boolean-op-call`). The
// `SolidSpec`/`ProfileEdge` vocabulary is re-exported so the `bo030_stitch`
// suite can build real mono-class carriers.
pub use bd_bridge::ProfileEdge;
pub use stitch::{StitchRefusal, TAU_COL, boolean_op_stitched, stitch_solid_spec};

// BO-060: the consumer-wiring seam. The D2 emit leg and the D3 probe consult a
// realized boolean result; these entries expose the realization record and the
// plain-facts projection to the integration suite (and to the wired pipeline
// that records a result at the integration sweep). The seam depends on the
// BO-020 shim, which is not part of every `#[path]` module-tree harness, so it
// is compiled only for the crate's own (non-test) build.
pub use bd_bridge::{
    BlendHandleRow, BlendRewriteNode, BooleanNode, Facts, PartSpec, SolidSpec, TreeNode,
    tree_facts, tree_mesh_triangles,
};
#[cfg(not(test))]
pub use bd_bridge::{realized_result_of, record_realized_result, result_facts};

// BO-070 L-emit-realization: the production emit leg realizes a boolean row by
// stitching both operands, running the shapeops boolean and tessellating the
// result. This counter is the link's observable; it is exported so the
// integration suite can assert it increments on the real tree. Additive
// re-export only (BO-060's lib.rs deviation precedent).
#[cfg(not(test))]
pub use bd_bridge::{boolean_realizations, reset_boolean_realizations};

// BC-030: the spline x spline SSI seam surface. The frozen trait / vocabulary
// live in `truck-evidence` (the sanctioned 2026-10-09 manifest edge); the
// backend implementation lives in `spline_ssi`. The carrier-addressed
// pair-trace entry and the curve-terminal predicate are re-exported so the
// `bc030_spline_ssi` integration suite can reach the private `bd_bridge`
// module's landed machinery without a `#[path]` module-tree copy.
pub use bd_bridge::membership::{Patch, patch_from_nets};
#[cfg(not(test))]
pub use bd_bridge::membership::{edge_terminal_by_certified_box, trace_patch_pair};
pub use spline_ssi::{TracerSplineSsiBackend, register_default_spline_ssi_backend};

use pyo3::prelude::*;
use pyo3::types::PyModule;
use pyo3::wrap_pyfunction;

/// The `truck123d` Python module: registers the typed exception hierarchy,
/// the opaque handle class, the marshaling helpers, the kernel call-slot, and
/// the facade submit entry (PB-005).
///
/// `pub` so the embedded-interpreter integration suite (`tests/pb_facade.rs`)
/// can register the module under its name in `sys.modules`.
#[pymodule]
pub fn truck123d(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyTruckSolid>()?;
    m.add("TruckError", m.py().get_type::<TruckError>())?;
    m.add("Refused", m.py().get_type::<Refused>())?;
    m.add("Unresolved", m.py().get_type::<Unresolved>())?;
    m.add_function(wrap_pyfunction!(python::marshal_refused, m)?)?;
    m.add_function(wrap_pyfunction!(python::marshal_unresolved, m)?)?;
    m.add_function(wrap_pyfunction!(python::kernel_evidence_compose, m)?)?;
    m.add_function(wrap_pyfunction!(facade::facade_submit, m)?)?;
    // The drop-in executor binding (TTC-EXECUTOR-BINDING): the two geometry
    // entries the corpus-door kernel-engine regime drives. Both consume the
    // same construction-row vocabulary the facade classifier pre-flights and
    // attach deterministic facts/triangles; refusals map to the typed
    // exceptions, never a panic.
    m.add_function(wrap_pyfunction!(bd_bridge::bd_facts, m)?)?;
    m.add_function(wrap_pyfunction!(bd_bridge::bd_stl, m)?)?;
    m.add_function(wrap_pyfunction!(bd_bridge::bd_glb, m)?)?;
    // RZ-12: the realize door entry (R9-marshal). Reached only under the
    // door's `LOOK_REALIZE=1` routing; a typed refusal crosses as `Refused`.
    #[cfg(not(test))]
    m.add_function(wrap_pyfunction!(python::bd_realize, m)?)?;
    #[cfg(not(test))]
    m.add_function(wrap_pyfunction!(python::bd_realize_facts, m)?)?;
    #[cfg(not(test))]
    m.add_function(wrap_pyfunction!(python::bd_realize_edges, m)?)?;
    #[cfg(not(test))]
    m.add_function(wrap_pyfunction!(python::bd_realize_faces, m)?)?;
    #[cfg(not(test))]
    m.add_function(wrap_pyfunction!(python::bd_realize_glb, m)?)?;
    // LP-ARM-BLOSSOM-1 Part A: the flux-arm census knob. `door.py` calls
    // `set_flux_arm_enabled(True)` after import when `LOOK_FLUX_ARM` is set,
    // and *may* read `flux_arm_census()` for the run's producer counters.
    m.add_function(wrap_pyfunction!(bd_bridge::py_set_flux_arm_enabled, m)?)?;
    m.add_function(wrap_pyfunction!(bd_bridge::py_flux_arm_census, m)?)?;
    // BC-030: the binding-init hook registers the default spline x spline SSI
    // backend (the tracer; `LOOK_SSI_BACKEND=ssi4` registers the descoped arm's
    // empty slot). Registration is set-once, so a re-import is a harmless
    // refusal rather than a panic.
    let _ = spline_ssi::register_default_spline_ssi_backend();
    Ok(())
}

/// G3 (RZ-11): the CSG seam types can be named and compared from outside the
/// `csg` module, but never constructed there — their constructors are
/// `pub(in crate::csg)`. This module sits outside that scope, so reaching
/// `NodeId::from_digest` or `Placement::new` here would not compile; the test
/// exercises only the serde round-trip (the sanctioned comparison path).
#[cfg(test)]
mod csg_seam_privacy {
    #![deny(clippy::unwrap_used)]

    use crate::csg::{NodeId, Placement};

    #[test]
    fn node_id_is_nameable_and_serde_comparable_without_a_constructor() {
        let text = "[5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5,5]";
        let a: NodeId = serde_json::from_str(text).expect("a node id deserializes");
        let b: NodeId = serde_json::from_str(text).expect("a node id deserializes");
        assert_eq!(a, b);
    }

    #[test]
    fn placement_is_nameable_and_serde_comparable_without_a_constructor() {
        let value = serde_json::json!({
            "m": {
                "rows": [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ],
            },
            "det_sign": 1,
        });
        let placement: Placement = serde_json::from_value(value).expect("a placement deserializes");
        assert_eq!(placement.det_sign(), 1);
    }
}
