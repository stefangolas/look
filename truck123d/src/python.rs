//! The pyo3 surface of the bridge core: the `truck123d` Python module's
//! marshaling helpers and the opaque kernel-solid handle class.
//!
//! This module is the boundary layer — H-1 permits `?` here — but the
//! GIL-released closures it runs are pure (`crate::gil`), so nothing panics
//! across the FFI.

use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict};

use crate::gil::{self, ModulusSpec};
use crate::marshal::{ExceptionClass, Marshaled, RefusedPayload, UnresolvedPayload};
use crate::{
    RefusalDisproven, RefusalEmpty, RefusalInconclusive, RefusalNotBuilt, RefusalUnsupported,
    Refused, Unresolved,
};
use truck_base::evidence::{Modulus, ModulusShape, Refusal};

// CG-BINDING: the certified-funnel binding module (the pyo3 translation over
// the stabilized facade). `lib.rs` is outside this packet's write set, so the
// module is declared from its sibling source file here rather than from the
// crate root; the module body and its three exports live in `binding.rs`.
#[path = "binding.rs"]
pub mod binding;

#[path = "python_variable_fillet.rs"]
mod variable_fillet;

/// Solve the support contacts and characteristic circles of a C3 canal.
#[cfg(not(test))]
#[pyfunction]
pub fn bd_variable_fillet(py: Python<'_>, request_json: &str) -> PyResult<String> {
    gil::with_kernel_gil_released(py, || variable_fillet::solve(request_json))
        .map(|v| v.to_string())
        .map_err(PyValueError::new_err)
}

/// Opaque kernel-solid handle (PB-004 scope decision 2): no kernel type is
/// ever a `#[pyclass]`. This class owns the Rust-side value behind a closed
/// door; the concrete kernel `Solid` is injected by PB-006 (the assembly
/// packet) behind the same handle. This packet lands the shape and the
/// `kind` tag so sessions can carry named opaque results today.
#[pyclass(name = "TruckSolid", module = "truck123d")]
pub struct PyTruckSolid {
    kind: String,
}

#[pymethods]
impl PyTruckSolid {
    #[new]
    fn new(kind: &str) -> Self {
        Self {
            kind: kind.to_string(),
        }
    }

    /// The opaque handle's kind tag (e.g. the op that produced it).
    #[getter]
    fn kind(&self) -> &str {
        &self.kind
    }
}

/// Builds a `Refused` exception instance carrying the serde payload of a
/// `RefusedPayload` as `payload` plus flattened attributes. Used by PB-005 to
/// hand a marshaled kernel refusal to Python as a typed exception; nothing
/// degrades to a bare `Exception`.
#[pyfunction]
pub fn marshal_refused(py: Python<'_>, payload_json: &str) -> PyResult<Py<PyAny>> {
    let payload: RefusedPayload = serde_json::from_str(payload_json)
        .map_err(|e| PyValueError::new_err(format!("invalid Refused payload JSON: {e}")))?;
    let message = format!("kernel refusal: {}", payload.case);
    let value = serde_json::to_value(&payload)
        .map_err(|e| PyValueError::new_err(format!("Refused payload not serializable: {e}")))?;
    exception_with_extensions(py, py.get_type::<Refused>().into_any(), &message, value)
}

/// Builds an `Unresolved` exception instance carrying the serde payload of an
/// `UnresolvedPayload` (the κ ledger + the witness).
#[pyfunction]
pub fn marshal_unresolved(py: Python<'_>, payload_json: &str) -> PyResult<Py<PyAny>> {
    let payload: UnresolvedPayload = serde_json::from_str(payload_json)
        .map_err(|e| PyValueError::new_err(format!("invalid Unresolved payload JSON: {e}")))?;
    let message = format!("kernel unresolved: {}", payload.witness);
    let value = serde_json::to_value(&payload)
        .map_err(|e| PyValueError::new_err(format!("Unresolved payload not serializable: {e}")))?;
    exception_with_extensions(py, py.get_type::<Unresolved>().into_any(), &message, value)
}

/// E-R5 round-trip safety: builds a typed exception from an already-marshaled
/// payload value, lifting the additive `extensions` slot out of the frozen v1
/// `payload` literal and attaching it as its own `extensions` attribute. The
/// unknown keys a producer added therefore survive the `from_str -> to_value`
/// round-trip at every marshal site instead of being silently dropped, while
/// `payload` keeps the frozen v1 shape its consumers parse.
fn exception_with_extensions<'py>(
    py: Python<'py>,
    class: Bound<'py, PyAny>,
    message: &str,
    mut value: serde_json::Value,
) -> PyResult<Py<PyAny>> {
    let extensions = value
        .as_object_mut()
        .and_then(|map| map.remove("extensions"));
    let instance = exception_instance(py, class, message, &value)?;
    if let Some(extensions) = extensions {
        let dict = payload_to_dict(py, &extensions)?;
        instance.setattr("extensions", dict)?;
    }
    Ok(instance.unbind())
}

/// The canonical kernel call-slot exposed to Python (PB-005 entries will
/// follow the same shape): parse two wire modulus specs, run the landed
/// evidence-composition kernel call with the GIL released, and marshal the
/// outcome. A refusal raises the typed `Refused`/`Unresolved` exception —
/// never a bare `Exception`.
#[pyfunction]
pub fn kernel_evidence_compose(py: Python<'_>, a_json: &str, b_json: &str) -> PyResult<String> {
    let a: ModulusSpec = serde_json::from_str(a_json)
        .map_err(|e| PyValueError::new_err(format!("invalid modulus spec a: {e}")))?;
    let b: ModulusSpec = serde_json::from_str(b_json)
        .map_err(|e| PyValueError::new_err(format!("invalid modulus spec b: {e}")))?;
    let outcome = gil::with_kernel_gil_released(py, move || gil::compose_kernel(a, b));
    match outcome {
        Ok(modulus) => {
            let value = modulus_to_value(&modulus);
            serde_json::to_string(&value)
                .map_err(|e| PyRuntimeError::new_err(format!("result serialization failed: {e}")))
        }
        Err(refusal) => Err(refusal_to_pyerr(py, &refusal)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefusalSubclass {
    NotBuilt,
    Inconclusive,
    Disproven,
    Unsupported,
    Empty,
    Unresolved,
}

impl RefusalSubclass {
    fn py_type<'py>(self, py: Python<'py>) -> Bound<'py, PyAny> {
        match self {
            Self::NotBuilt => py.get_type::<RefusalNotBuilt>().into_any(),
            Self::Inconclusive => py.get_type::<RefusalInconclusive>().into_any(),
            Self::Disproven => py.get_type::<RefusalDisproven>().into_any(),
            Self::Unsupported => py.get_type::<RefusalUnsupported>().into_any(),
            Self::Empty => py.get_type::<RefusalEmpty>().into_any(),
            Self::Unresolved => py.get_type::<Unresolved>().into_any(),
        }
    }
}

fn classify_evidence_refusal(refusal: &Refusal) -> RefusalSubclass {
    match refusal {
        Refusal::NumericallyUnresolved { .. } => RefusalSubclass::Unresolved,
        Refusal::Empty => RefusalSubclass::Empty,
        Refusal::UnsupportedEnvelope(_) => RefusalSubclass::Unsupported,
        Refusal::CompositionMarginExhausted(_) => RefusalSubclass::Inconclusive,
        Refusal::InputOutsideBackwardBudget(_)
        | Refusal::Contradictory(_)
        | Refusal::Collapsed(_, _)
        | Refusal::ForwardToleranceExceeded { .. } => RefusalSubclass::Disproven,
    }
}

fn classify_realize_refusal(refusal: &truck_epistemics::realize::Refusal) -> RefusalSubclass {
    use truck_epistemics::realize::{Backing, RefusalKind};
    let ev = refusal.evidence();
    let is_empty = ev.predicate.as_deref().is_some_and(|p| p.contains("empty"))
        || ev
            .causes
            .iter()
            .any(|c| c.contains("the result is the empty set"));
    if is_empty {
        return RefusalSubclass::Empty;
    }
    match refusal.kind() {
        RefusalKind::NonDyadicSharedRequest | RefusalKind::TranscendentalCarrier => {
            return RefusalSubclass::Unsupported;
        }
        RefusalKind::NotBuilt { .. } => return RefusalSubclass::NotBuilt,
        _ => {}
    }
    match refusal.backing() {
        Backing::NotBuilt => RefusalSubclass::NotBuilt,
        Backing::Inconclusive => RefusalSubclass::Inconclusive,
        Backing::Disproven => RefusalSubclass::Disproven,
    }
}

/// Converts a landed `Refusal` into the typed Python exception, payload and
/// all. The conversion itself cannot fail; every failure mode here falls back
/// to a runtime error carrying the marshaled message (H-1: no unwinding).
fn refusal_to_pyerr(py: Python<'_>, refusal: &Refusal) -> PyErr {
    let marshaled = Marshaled::from_refusal(refusal);
    let payload = serde_json::to_value(&marshaled.payload).unwrap_or(serde_json::Value::Null);
    let class = match marshaled.class {
        ExceptionClass::Refused | ExceptionClass::Unresolved => {
            classify_evidence_refusal(refusal).py_type(py)
        }
    };
    match exception_instance(py, class, &marshaled.message, &payload) {
        Ok(instance) => PyErr::from_value(instance),
        Err(e) => e,
    }
}

/// Creates an exception instance of `class`, sets `args` to `message`, and
/// attaches the serde payload: a `payload` attribute holding the full JSON
/// dict plus each top-level non-null field as a flattened attribute. The
/// dict is materialized through `json.loads` of the serde rendering — the
/// witness payload is always built from serde, never pickled internals.
fn exception_instance<'py>(
    py: Python<'py>,
    class: Bound<'py, PyAny>,
    message: &str,
    payload: &serde_json::Value,
) -> PyResult<Bound<'py, PyAny>> {
    let instance = class.call1((message,))?;
    let dict = payload_to_dict(py, payload)?;
    instance.setattr("payload", dict.clone().into_any())?;
    if let Some(map) = payload.as_object() {
        for (key, value) in map {
            if !value.is_null()
                && let Some(item) = dict.get_item(key.as_str())?
            {
                instance.setattr(key.as_str(), item)?;
            }
        }
    }
    Ok(instance)
}

/// Renders a `serde_json::Value` as a Python `dict` via `json.loads`.
fn payload_to_dict<'py>(
    py: Python<'py>,
    payload: &serde_json::Value,
) -> PyResult<Bound<'py, PyDict>> {
    let json_str = serde_json::to_string(payload)
        .map_err(|e| PyRuntimeError::new_err(format!("payload serialization failed: {e}")))?;
    let json_mod = py.import("json")?;
    let loads = json_mod.getattr("loads")?;
    let obj = loads.call1((json_str,))?;
    obj.cast_into::<PyDict>()
        .map_err(|e| PyRuntimeError::new_err(format!("payload is not a dict: {e}")))
}

/// Renders a composed `Modulus` (the landed result) as JSON for the Python
/// caller. Reporting only: the values are read off the kernel result, never
/// recomputed here. Non-finite numbers (a global/unbounded domain) become
/// `null`, since JSON cannot carry them.
fn modulus_to_value(modulus: &Modulus) -> serde_json::Value {
    let shape = match modulus.shape {
        ModulusShape::Lipschitz(k) => {
            serde_json::json!({ "kind": "lipschitz", "k": finite_or_null(k) })
        }
        ModulusShape::Holder { k, exponent } => serde_json::json!({
            "kind": "holder",
            "k": finite_or_null(k),
            "exponent": finite_or_null(exponent),
        }),
        ModulusShape::Pole { k } => serde_json::json!({ "kind": "pole", "k": finite_or_null(k) }),
        ModulusShape::Unbounded => serde_json::json!({ "kind": "unbounded" }),
    };
    serde_json::json!({
        "ok": true,
        "domain": finite_or_null(modulus.domain),
        "shape": shape,
    })
}

fn finite_or_null(value: f64) -> serde_json::Value {
    if value.is_finite() {
        serde_json::Value::from(value)
    } else {
        serde_json::Value::Null
    }
}

#[cfg(not(test))] #[rustfmt::skip]
fn v6_value(report: Option<crate::realize::V6Report>) -> serde_json::Value {
    match report {
        Some(r) => serde_json::json!({"funnel": r.funnel, "facts_volume": r.facts_volume, "intersects": r.intersects, "skipped": r.skipped}),
        None => serde_json::json!({"funnel": null, "facts_volume": null, "intersects": null, "skipped": "V6 is opt-in: set LOOK_V6_CHECK=1"}),
    }
}

/// Stack for parsing and realizing one construction tree: recorded part
/// trees nest booleans hundreds deep, past the caller's stack.
#[cfg(not(test))]
const TREE_STACK_BYTES: usize = 512 << 20;

/// Runs `f` on a thread with [`TREE_STACK_BYTES`] of stack.
#[cfg(not(test))]
fn on_tree_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(TREE_STACK_BYTES)
            .spawn_scoped(scope, f)
            .map(|handle| handle.join())
            .unwrap_or_else(|e| panic!("tree thread spawn failed: {e}"))
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}

/// Parses a construction tree of any nesting depth.
#[cfg(not(test))]
fn parse_tree(tree_json: &str) -> PyResult<crate::bd_bridge::TreeNode> {
    use serde::Deserialize;
    on_tree_stack(|| {
        let mut de = serde_json::Deserializer::from_str(tree_json);
        de.disable_recursion_limit();
        let tree = crate::bd_bridge::TreeNode::deserialize(&mut de)?;
        de.end()?;
        Ok(tree)
    })
    .map_err(|e: serde_json::Error| {
        PyValueError::new_err(format!("invalid construction tree: {e}"))
    })
}

/// R9-marshal: the realize door entry. Runs `crate::realize::realize_tree` on
/// a construction-tree JSON and returns the realized result as JSON. A typed
/// refusal crosses as a `Refused` exception carrying the E-R5 two-namespace
/// payload; `kernel.stage` names the first unpassed stage.
///
/// `cfg(not(test))`: the `#[path]` harnesses include this file without
/// `realize`, so this entry compiles only in the real build.
#[cfg(not(test))]
#[pyfunction]
pub fn bd_realize(py: Python<'_>, tree_json: &str) -> PyResult<String> {
    let tree = parse_tree(tree_json)?;
    let (outcome, v6) = gil::with_kernel_gil_released(py, move || {
        on_tree_stack(move || {
            let outcome = crate::realize::realize_tree(&tree);
            let v6 = if crate::realize::v6_enabled() && outcome.is_ok() {
                crate::realize::last_v6_report()
                    .or_else(|| crate::realize::v6_volume_check(&tree).ok())
            } else {
                None
            };
            (outcome, v6_value(v6))
        })
    });
    match outcome {
        Ok(realized) => Ok(serde_json::json!({
            "ok": true,
            "kind": "realized",
            "witness": realized.witness(),
            "v6": v6,
        })
        .to_string()),
        Err(refusal) => Err(realize_refusal_to_pyerr(py, &refusal)),
    }
}

/// Step 3 P0d: exact carrier-aware facts (volume, area, bbox, face/edge counts)
/// computed directly from `realize_tree` (one cached authoritative realization).
#[cfg(not(test))]
#[pyfunction]
pub fn bd_realize_facts(py: Python<'_>, tree_json: &str) -> PyResult<String> {
    let tree = parse_tree(tree_json)?;
    let key = tree_json.to_string();
    let outcome = gil::with_kernel_gil_released(py, move || {
        on_tree_stack(move || crate::realize::query::realize_facts_cached(&key, &tree))
    });
    match outcome {
        Ok(facts) => serde_json::to_string(&serde_json::json!({
            "ok": true,
            "volume": facts.volume,
            "area": facts.area,
            "bbox": facts.bbox,
            "faces": facts.faces,
            "logical_faces": facts.logical_faces,
            "edges": facts.edges,
            "valid": facts.valid,
            "revision": facts.revision,
            "member_count": facts.member_count,
            "shells": facts.shells,
            "components": facts.components,
            "euler_characteristic": facts.euler_characteristic,
            "normalized_euler_characteristic": facts.normalized_euler_characteristic,
            "open_edges": facts.open_edges,
            "nonmanifold_edges": facts.nonmanifold_edges,
            "pinch_vertices": facts.pinch_vertices,
            "irregular_vertex_links": facts.irregular_vertex_links,
            "exact_available": facts.exact_available,
        }))
        .map_err(|e| PyRuntimeError::new_err(format!("facts serialization failed: {e}"))),
        Err(refusal) => Err(realize_refusal_to_pyerr(py, &refusal)),
    }
}

/// Step 3 P1: read-only logical edge selection query over the authoritative
/// `ResultTable` (artificial smooth seams and chord stations excluded).
#[cfg(not(test))]
#[pyfunction]
pub fn bd_realize_edges(py: Python<'_>, tree_json: &str) -> PyResult<String> {
    let tree = parse_tree(tree_json)?;
    let key = tree_json.to_string();
    let outcome = gil::with_kernel_gil_released(py, move || {
        on_tree_stack(move || {
            crate::realize::query::realize_tree_cached(&key, &tree)
                .map(|set| (set.witness(), crate::realize::solid_set_edges(&set)))
        })
    });
    match outcome {
        Ok((revision, edges)) => serde_json::to_string(&serde_json::json!({
            "ok": true,
            "revision": revision,
            "edges": edges,
        }))
        .map_err(|e| PyRuntimeError::new_err(format!("edges serialization failed: {e}"))),
        Err(refusal) => Err(realize_refusal_to_pyerr(py, &refusal)),
    }
}

/// Step 3 P1: read-only logical face selection query over the authoritative
/// `ResultTable`.
#[cfg(not(test))]
#[pyfunction]
pub fn bd_realize_faces(py: Python<'_>, tree_json: &str) -> PyResult<String> {
    let tree = parse_tree(tree_json)?;
    let key = tree_json.to_string();
    let outcome = gil::with_kernel_gil_released(py, move || {
        on_tree_stack(move || {
            crate::realize::query::realize_tree_cached(&key, &tree)
                .map(|set| (set.witness(), crate::realize::solid_set_faces(&set)))
        })
    });
    match outcome {
        Ok((revision, faces)) => serde_json::to_string(&serde_json::json!({
            "ok": true,
            "revision": revision,
            "faces": faces,
        }))
        .map_err(|e| PyRuntimeError::new_err(format!("faces serialization failed: {e}"))),
        Err(refusal) => Err(realize_refusal_to_pyerr(py, &refusal)),
    }
}

/// The planar offset of a face: its loops (outer first, then holes) as
/// line/arc/circle profile edges in the plane `(origin, normal, x_dir)`,
/// moved `distance` (positive grows) with a `round`, `miter` or `bevel`
/// join. Returns the result faces as profile edges and the selector's worst
/// residual (`FloatDecided`). A refusal crosses as a `ValueError` naming it.
#[cfg(not(test))]
#[pyfunction]
pub fn bd_offset2d(py: Python<'_>, request_json: &str) -> PyResult<String> {
    use crate::bd_bridge::ProfileEdge;
    use crate::realize::leaf::offset2d::{Join, Seg, offset_region};
    use std::f64::consts::TAU;

    #[derive(serde::Deserialize)]
    struct Request {
        origin: [f64; 3],
        normal: [f64; 3],
        x_dir: [f64; 3],
        loops: Vec<Vec<ProfileEdge>>,
        distance: f64,
        join: String,
    }
    let request: Request = serde_json::from_str(request_json)
        .map_err(|e| PyValueError::new_err(format!("invalid offset request: {e}")))?;
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let unit = |a: [f64; 3]| {
        let l = dot(a, a).sqrt();
        [a[0] / l, a[1] / l, a[2] / l]
    };
    let n = unit(request.normal);
    let ex = unit(sub(request.x_dir, {
        let k = dot(request.x_dir, n);
        [n[0] * k, n[1] * k, n[2] * k]
    }));
    let ey = [
        n[1] * ex[2] - n[2] * ex[1],
        n[2] * ex[0] - n[0] * ex[2],
        n[0] * ex[1] - n[1] * ex[0],
    ];
    let o = request.origin;
    let to2 = |p: [f64; 3]| {
        let q = sub(p, o);
        [dot(q, ex), dot(q, ey)]
    };
    let dir2 = |v: [f64; 3]| [dot(v, ex), dot(v, ey)];
    let to3 = |p: [f64; 2]| {
        [
            o[0] + p[0] * ex[0] + p[1] * ey[0],
            o[1] + p[0] * ex[1] + p[1] * ey[1],
            o[2] + p[0] * ex[2] + p[1] * ey[2],
        ]
    };
    let side = |normal: [f64; 3]| if dot(normal, n) >= 0.0 { 1.0 } else { -1.0 };
    let mut loops = Vec::with_capacity(request.loops.len());
    for ring in &request.loops {
        let mut segs = Vec::with_capacity(ring.len());
        for edge in ring {
            segs.push(match edge {
                ProfileEdge::Line { a, b } => Seg::Line {
                    a: to2(*a),
                    b: to2(*b),
                },
                ProfileEdge::Circle {
                    center,
                    radius,
                    normal,
                } => Seg::Arc {
                    c: to2(*center),
                    r: *radius,
                    a0: 0.0,
                    sweep: TAU * side(*normal),
                },
                ProfileEdge::Arc {
                    center,
                    radius,
                    normal,
                    x_dir,
                    start_angle,
                    end_angle,
                } => {
                    let s = side(*normal);
                    let u = dir2(*x_dir);
                    let phi = u[1].atan2(u[0]);
                    Seg::Arc {
                        c: to2(*center),
                        r: *radius,
                        a0: phi + s * start_angle.to_radians(),
                        sweep: s * (end_angle - start_angle).to_radians(),
                    }
                }
                ProfileEdge::Spline { net: Some(net), .. } => {
                    use crate::realize::leaf::offset2d::{Spline2, offset_spline_to_biarcs};
                    let knots: Vec<f64> = if !net.knots.is_empty() {
                        net.knots.clone()
                    } else {
                        let mut k = Vec::new();
                        for &(val, mult) in &net.knot_multiplicities {
                            for _ in 0..mult {
                                k.push(val);
                            }
                        }
                        k
                    };
                    let ctrl: Vec<[f64; 3]> = net
                        .control_points
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let w = net.weights.get(i).copied().unwrap_or(1.0);
                            let q = to2(*p);
                            [q[0] * w, q[1] * w, w]
                        })
                        .collect();
                    let Some(spline2) = Spline2::new(net.degree, knots, ctrl) else {
                        return Err(PyValueError::new_err(
                            "offset refused: invalid spline control net",
                        ));
                    };
                    let fit = offset_spline_to_biarcs(&spline2, 0.0, &[], 1.0e-4, 8);
                    if fit.segments.is_empty() {
                        return Err(PyValueError::new_err(
                            "offset refused: spline biarc fit produced no segments",
                        ));
                    }
                    segs.extend(fit.segments);
                    continue;
                }
                _ => {
                    return Err(PyValueError::new_err(
                        "offset refused: only line, arc, circle, and rational spline profile edges",
                    ));
                }
            });
        }
        loops.push(segs);
    }
    let join = match request.join.as_str() {
        "round" => Join::Round,
        "miter" => Join::Miter,
        "bevel" => Join::Bevel,
        other => {
            return Err(PyValueError::new_err(format!(
                "offset refused: unknown join {other:?}"
            )));
        }
    };
    let distance = request.distance;
    let outcome = gil::with_kernel_gil_released(py, move || offset_region(&loops, distance, join));
    let result = outcome.map_err(|r| PyValueError::new_err(format!("offset refused: {r}")))?;
    let edge3 = |seg: &Seg| -> ProfileEdge {
        match *seg {
            Seg::Line { a, b } => ProfileEdge::Line {
                a: to3(a),
                b: to3(b),
            },
            Seg::Arc { c, r, a0, sweep } => {
                let normal = if sweep > 0.0 {
                    n
                } else {
                    [-n[0], -n[1], -n[2]]
                };
                if sweep.abs() >= TAU - 1.0e-12 {
                    ProfileEdge::Circle {
                        center: to3(c),
                        radius: r,
                        normal,
                    }
                } else {
                    let start = [a0.cos(), a0.sin()];
                    ProfileEdge::Arc {
                        center: to3(c),
                        radius: r,
                        normal,
                        x_dir: [
                            start[0] * ex[0] + start[1] * ey[0],
                            start[0] * ex[1] + start[1] * ey[1],
                            start[0] * ex[2] + start[1] * ey[2],
                        ],
                        start_angle: 0.0,
                        end_angle: sweep.abs().to_degrees(),
                    }
                }
            }
        }
    };
    let faces: Vec<serde_json::Value> = result
        .faces
        .iter()
        .map(|face| {
            serde_json::json!({
                "outer": face.outer.iter().map(edge3).collect::<Vec<_>>(),
                "holes": face
                    .holes
                    .iter()
                    .map(|h| h.iter().map(edge3).collect::<Vec<_>>())
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    serde_json::to_string(&serde_json::json!({
        "ok": true,
        "faces": faces,
        "max_residual": result.max_residual,
        "grade": "float_decided",
    }))
    .map_err(|e| PyRuntimeError::new_err(format!("offset serialization failed: {e}")))
}

/// M4 L2: Double-Reflection Rotation-Minimizing Frames (RMF, Theorem 3.2) over
/// ordered spine stations `(points, tangents)` with explicit holonomy policy.
#[cfg(not(test))]
#[pyfunction]
pub fn bd_compute_rmf(py: Python<'_>, request_json: &str) -> PyResult<String> {
    use crate::realize::leaf::guided_loft::{HolonomyPolicy, compute_rmf};

    #[derive(serde::Deserialize)]
    struct RmfRequest {
        points: Vec<[f64; 3]>,
        tangents: Vec<[f64; 3]>,
        #[serde(default)]
        initial_u: Option<[f64; 3]>,
        #[serde(default)]
        policy: Option<String>,
        #[serde(default)]
        holonomy_tol: Option<f64>,
    }

    let req: RmfRequest = serde_json::from_str(request_json)
        .map_err(|e| PyValueError::new_err(format!("invalid RMF request: {e}")))?;
    let policy = match req.policy.as_deref() {
        None | Some("open") => HolonomyPolicy::Open,
        Some("distribute_twist") => HolonomyPolicy::DistributeLinearTwist,
        Some("refuse_nonzero") => HolonomyPolicy::RefuseNonZeroHolonomy {
            tol: req.holonomy_tol.unwrap_or(1.0e-6),
        },
        Some(other) => {
            return Err(PyValueError::new_err(format!(
                "unknown RMF holonomy policy: {other:?}"
            )));
        }
    };
    let outcome = gil::with_kernel_gil_released(py, move || {
        compute_rmf(&req.points, &req.tangents, req.initial_u, policy)
    });
    match outcome {
        Ok(res) => {
            let frames: Vec<serde_json::Value> = res
                .frames
                .iter()
                .map(|f| {
                    serde_json::json!({
                        "origin": f.origin,
                        "x_dir": f.u_axis,
                        "y_dir": f.v_axis,
                        "z_dir": f.tangent,
                    })
                })
                .collect();
            serde_json::to_string(&serde_json::json!({
                "ok": true,
                "frames": frames,
                "max_ortho_error": res.max_ortho_error,
                "holonomy_angle": res.holonomy_angle,
            }))
            .map_err(|e| PyRuntimeError::new_err(format!("RMF serialization failed: {e}")))
        }
        Err(err) => Err(PyValueError::new_err(format!("RMF refused: {err:?}"))),
    }
}

/// Step 3 P0d: direct GLB emission from the realized boundary, with optional
/// adaptive curved-face deflection and end-to-end `surface_tol` error budget.
#[cfg(not(test))]
#[pyfunction(signature=(tree_json, path, deflection=Some(0.02), surface_tol=None), text_signature="(tree_json, path, deflection=0.02, surface_tol=None)")]
pub fn bd_realize_glb(
    py: Python<'_>,
    tree_json: &str,
    path: &str,
    deflection: Option<f64>,
    surface_tol: Option<f64>,
) -> PyResult<String> {
    if deflection.is_some_and(|d| !d.is_finite() || d <= 0.) {
        return Err(PyValueError::new_err(
            "GLB deflection must be finite and positive",
        ));
    }
    if surface_tol.is_some_and(|t| !t.is_finite() || t <= 0.) {
        return Err(PyValueError::new_err(
            "surface_tol must be finite and positive",
        ));
    }
    let tree = parse_tree(tree_json)?;
    let owned_path = path.to_string();
    let key = match surface_tol {
        Some(tol) => format!("{tree_json}#tol={tol:.12e}"),
        None => tree_json.to_string(),
    };
    let outcome = gil::with_kernel_gil_released(py, move || {
        on_tree_stack(move || {
            let run = || {
                let set = crate::realize::query::realize_tree_cached(&key, &tree)?;
                Ok::<_, truck_epistemics::realize::Refusal>(
                    crate::realize::query::write_render_glb_with_report(
                        &set,
                        &owned_path,
                        deflection.map(|d| (&tree, d)),
                        surface_tol,
                    ),
                )
            };
            if let Some(tol) = surface_tol {
                let policy = truck_epistemics::Policy::with_budget(tol)
                    .unwrap_or_else(|_| truck_epistemics::Policy::default_construction());
                truck_epistemics::with_construction_policy(policy, run)
            } else {
                run()
            }
        })
    });
    match outcome {
        Ok(Ok((parts, triangles, accuracy))) => serde_json::to_string(&serde_json::json!({
            "ok": true,
            "parts": parts,
            "triangles": triangles,
            "accuracy": accuracy,
        }))
        .map_err(|e| PyRuntimeError::new_err(format!("glb serialization failed: {e}"))),
        Ok(Err(msg)) => Err(PyRuntimeError::new_err(msg)),
        Err(refusal) => Err(realize_refusal_to_pyerr(py, &refusal)),
    }
}

/// Exports a realized construction tree to an exact AP214/AP242 STEP B-rep file
/// directly from its `ResultTable` carriers (no lossy tessellation).
#[cfg(not(test))]
#[pyfunction(signature=(tree_json, step_path, schema=Some("ap214")), text_signature="(tree_json, step_path, schema='ap214')")]
pub fn bd_realize_step(
    py: Python<'_>,
    tree_json: &str,
    step_path: &str,
    schema: Option<&str>,
) -> PyResult<String> {
    let schema = crate::step_export::parse_step_schema(schema).map_err(PyValueError::new_err)?;
    let tree = parse_tree(tree_json)?;
    let key = tree_json.to_string();
    let owned_path = step_path.to_string();
    let outcome = gil::with_kernel_gil_released(py, move || {
        on_tree_stack(move || {
            let set = crate::realize::query::realize_tree_cached(&key, &tree)?;
            crate::step_export::write_solid_set_step(&set, &owned_path, schema)
        })
    });
    match outcome {
        Ok(Ok(report)) => serde_json::to_string(&serde_json::json!({
            "ok": true,
            "schema": report.schema,
            "solids": report.solids,
            "shells": report.shells,
            "faces": report.faces,
            "edges": report.edges,
            "vertices": report.vertices,
            "volume": report.volume,
            "area": report.area,
            "bytes": report.bytes,
        }))
        .map_err(|e| PyRuntimeError::new_err(format!("step report serialization failed: {e}"))),
        Ok(Err(msg)) => Err(PyRuntimeError::new_err(msg)),
        Err(refusal) => Err(realize_refusal_to_pyerr(py, &refusal)),
    }
}

/// Evaluates adaptive curved-surface tessellation and returns an end-to-end
/// surface-accuracy report (`fit`, `construction`, `tessellation`, `grade`)
/// without writing a GLB file.
#[cfg(not(test))]
#[pyfunction(signature=(tree_json, surface_tol=0.01), text_signature="(tree_json, surface_tol=0.01)")]
pub fn bd_realize_accuracy(py: Python<'_>, tree_json: &str, surface_tol: f64) -> PyResult<String> {
    if !(surface_tol.is_finite() && surface_tol > 0.0) {
        return Err(PyValueError::new_err(
            "surface_tol must be finite and positive",
        ));
    }
    let tree = parse_tree(tree_json)?;
    let key = format!("{tree_json}#tol={surface_tol:.12e}");
    let outcome = gil::with_kernel_gil_released(py, move || {
        on_tree_stack(move || {
            let policy = truck_epistemics::Policy::with_budget(surface_tol)
                .unwrap_or_else(|_| truck_epistemics::Policy::default_construction());
            truck_epistemics::with_construction_policy(policy, || {
                let set = crate::realize::query::realize_tree_cached(&key, &tree)?;
                Ok::<_, truck_epistemics::realize::Refusal>(
                    crate::realize::query::solid_set_accuracy(
                        &set,
                        Some(&tree),
                        surface_tol,
                        Some(surface_tol),
                    ),
                )
            })
        })
    });
    match outcome {
        Ok(Ok(report)) => serde_json::to_string(&report)
            .map_err(|e| PyRuntimeError::new_err(format!("accuracy serialization failed: {e}"))),
        Ok(Err(msg)) => Err(PyRuntimeError::new_err(msg)),
        Err(refusal) => Err(realize_refusal_to_pyerr(py, &refusal)),
    }
}

/// Maps the realize `Refusal` to the typed `Refused` subclass, payload and
/// all. The payload is the E-R5 two-namespace shape; Python writes only
/// `client`, never `kernel.*`.
#[cfg(not(test))]
fn realize_refusal_to_pyerr(py: Python<'_>, refusal: &truck_epistemics::realize::Refusal) -> PyErr {
    let kernel = serde_json::to_value(refusal).unwrap_or(serde_json::Value::Null);
    let payload = serde_json::json!({
        "kernel": kernel,
        "client": serde_json::Value::Object(serde_json::Map::new()),
        "extensions": serde_json::Value::Object(serde_json::Map::new()),
    });
    let message = format!("kernel refusal: {refusal}");
    let class = classify_realize_refusal(refusal).py_type(py);
    match exception_instance(py, class, &message, &payload) {
        Ok(instance) => PyErr::from_value(instance),
        Err(e) => e,
    }
}

/// The R9 postcondition (E-R5, G13): the payload is the two-namespace shape
/// `{kernel, client, extensions}` — the kernel evidence is present and the
/// client and extension namespaces exist, so Python may write only `client.*`
/// and unknown keys have a slot to survive in.
// @check check_marshal_roundtrip
#[allow(dead_code)] // registered by the G2 tag; the RZ-21 checker pins it
pub fn check_marshal_roundtrip(python_payload: &serde_json::Value) -> bool {
    python_payload.get("kernel").is_some()
        && python_payload.get("client").is_some_and(|v| v.is_object())
        && python_payload
            .get("extensions")
            .is_some_and(|v| v.is_object())
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Command;

    /// C6-FIX-TYPED-DOOR, the client-side complement of `refusal_to_pyerr`: a
    /// row guard's `ClientGuardError` must cross the door boundary marshaled
    /// with `kind=ClientGuard`, `typed=true` and its structured `guard` /
    /// `payload` fields preserved. The class and the boundary mapping are
    /// harness-side (`corpus/ttc/door.py`); importing the module is pure
    /// stdlib (the truck alias installs later), so no staged extension module
    /// is needed to pin the shape independently of a full census run.
    #[test]
    fn client_guard_marshals_typed_at_the_door() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let door_dir = manifest.join("..").join("corpus").join("ttc");
        let script = r#"
import json, sys
sys.path.insert(0, sys.argv[1])
import door

exc = door.ClientGuardError(
    "a survival-cell body is buried inside the tub",
    guard="_fuse_proud",
    verb="fuse",
    payload={
        "fuse": "survival_cell",
        "before_faces": 6,
        "fused_faces": 6,
        "tool_count": 14,
        "expected_min_faces": 20,
    },
)
err = door._error_record(exc, module="lib.monocoque", entry="build_monocoque")
print(json.dumps(err))
"#;
        let output = Command::new("python")
            .arg("-c")
            .arg(script)
            .arg(door_dir)
            .output()
            .expect("spawn python");
        assert!(
            output.status.success(),
            "python failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let err: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("door error record json");
        assert_eq!(err["kind"], serde_json::json!("ClientGuard"));
        assert_eq!(err["typed"], serde_json::json!(true));
        assert_eq!(err["guard"], serde_json::json!("_fuse_proud"));
        assert_eq!(err["verb"], serde_json::json!("fuse"));
        assert_eq!(err["phase"], serde_json::json!("client_guard"));
        assert_eq!(err["payload"]["tool_count"], serde_json::json!(14));
        assert_eq!(err["payload"]["expected_min_faces"], serde_json::json!(20));
    }

    #[test]
    fn refusal_classification_maps_evidence_and_realize_backings_to_subclasses() {
        use super::{RefusalSubclass, classify_evidence_refusal, classify_realize_refusal};
        use truck_base::evidence::{
            Budget, ContradictionWitness, EnvelopeCase, MarginWitness, Prop, Refusal,
            RepairWitness, Truth, UnresolvedWitness,
        };
        use truck_epistemics::realize::{
            Backing, Cause, Evidence, NodeId, RefusalKind, Stage, stage_run,
        };

        assert_eq!(
            classify_evidence_refusal(&Refusal::Empty),
            RefusalSubclass::Empty
        );
        assert_eq!(
            classify_evidence_refusal(&Refusal::UnsupportedEnvelope(
                EnvelopeCase::NonCanonicalCarrier
            )),
            RefusalSubclass::Unsupported
        );
        assert_eq!(
            classify_evidence_refusal(&Refusal::CompositionMarginExhausted(MarginWitness {
                stage: "R3"
            })),
            RefusalSubclass::Inconclusive
        );
        assert_eq!(
            classify_evidence_refusal(&Refusal::InputOutsideBackwardBudget(RepairWitness {
                stage: "R2"
            })),
            RefusalSubclass::Disproven
        );
        assert_eq!(
            classify_evidence_refusal(&Refusal::Contradictory(ContradictionWitness {
                prop: Prop::AnalyticCarrier,
                left: Truth::True,
                right: Truth::False,
            })),
            RefusalSubclass::Disproven
        );
        assert_eq!(
            classify_evidence_refusal(&Refusal::NumericallyUnresolved {
                spent: Budget::new(1, 1, 1),
                witness: UnresolvedWitness::RootNotIsolated,
            }),
            RefusalSubclass::Unresolved
        );

        let node = NodeId::new([0u8; 32]);
        let run_cause = |cause: Cause| -> truck_epistemics::realize::Refusal {
            stage_run(
                Stage::R6,
                &node,
                &(),
                |_| Err::<(), Cause>(cause),
                |_, _| truck_epistemics::realize::ClaimVerdict::Proven(()),
            )
            .expect_err("must refuse")
        };

        let not_built = run_cause(Cause::Local {
            backing: Backing::NotBuilt,
            kind: RefusalKind::NotBuilt {
                link: "R0-normalize".to_string(),
            },
            leaves: Vec::new(),
            evidence: Evidence::default(),
            partial: None,
        });
        assert_eq!(
            classify_realize_refusal(&not_built),
            RefusalSubclass::NotBuilt
        );

        let empty = run_cause(Cause::Local {
            backing: Backing::NotBuilt,
            kind: RefusalKind::NotBuilt {
                link: "R6-assemble".to_string(),
            },
            leaves: Vec::new(),
            evidence: Evidence {
                predicate: Some("the kept set is empty: the result is the empty set".to_string()),
                ..Evidence::default()
            },
            partial: None,
        });
        assert_eq!(classify_realize_refusal(&empty), RefusalSubclass::Empty);

        let inconclusive = run_cause(Cause::Local {
            backing: Backing::Inconclusive,
            kind: RefusalKind::AssemblyNonManifold,
            leaves: Vec::new(),
            evidence: Evidence::default(),
            partial: None,
        });
        assert_eq!(
            classify_realize_refusal(&inconclusive),
            RefusalSubclass::Inconclusive
        );

        let disproven = run_cause(Cause::Local {
            backing: Backing::Disproven,
            kind: RefusalKind::LeafComplexInvalid,
            leaves: Vec::new(),
            evidence: Evidence::default(),
            partial: None,
        });
        assert_eq!(
            classify_realize_refusal(&disproven),
            RefusalSubclass::Disproven
        );

        let unsupported = run_cause(Cause::Local {
            backing: Backing::Disproven,
            kind: RefusalKind::TranscendentalCarrier,
            leaves: Vec::new(),
            evidence: Evidence::default(),
            partial: None,
        });
        assert_eq!(
            classify_realize_refusal(&unsupported),
            RefusalSubclass::Unsupported
        );
    }
}
