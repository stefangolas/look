//! BC-SHIM-1A: the spline × spline SSI seam — the PARALLEL spline carrier path.
//!
//! BC-SHIM-1 landed the spline × analytic seam (`SplineSsiEntry`, CL-001) beside
//! the canonical analytic funnel. The spline × spline pair (two non-canonical
//! clamped homogeneous `BSplineSurface<Vector4>` patches) cannot ride that seam
//! — its carrier is analytic on one side — and extending the canonical
//! `CanonicalCarrier` enum to admit spline faces would ripple across the 254
//! matcher sites in 12+ files. The decision frozen here is a SELF-CONTAINED
//! seam in `truck-evidence`, beside the landed spline × analytic seam (same
//! crate, same registry pattern, zero ripple); its carrier moved to
//! `truck-geometry` at BC-SHIM-1B (the dependency cycle BC-020 caught):
//!
//! - [`SplineFaceCarrier`] — a spline face (from `truck_geometry::spline_carrier`):
//!   the corpus loft's own clamped homogeneous `BSplineSurface<Vector4>` plus
//!   its periodicity and tolerance;
//! - [`SplineSplineSsiEntry`] — the dependency-inverted entry trait whose impl
//!   lives OUTSIDE this crate (the door crate `truck-certified` owns the tracer
//!   and `truck123d` implements it at BC-030); `truck-shapeops` consumes only
//!   the trait, never a concrete engine;
//! - a set-once registry ([`set_spline_spline_ssi_entry`],
//!   [`take_spline_spline_ssi_entry`], [`spline_spline_ssi_entry`]) mirroring the
//!   landed spline × analytic registry, so registration is runtime-explicit and
//!   deterministic (never a cargo feature, never a `#[ctor]`).
//!
//! An empty registry slot is a typed [`SplinePairOutcome::Unresolved`], never a
//! panic: with no engine registered the dispatcher answers the typed unresolved
//! verdict, exactly as the spline × analytic baseline answers
//! `Refusal::NumericallyUnresolved`.
//!
//! Admission of spline faces into the shapeops pipeline proper is deferred to
//! BC-050/BC-060 (the stages that gain spline arms); until then every shapeops
//! stage that cannot handle a spline face refuses typed, and that typed refusal
//! chain is the capability probe's expected instrument.
//!
//! House rules H-1..H-8 apply.

#![deny(clippy::unwrap_used)]

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use truck_base::evidence::{Budget, Refusal};
use truck_geometry::spline_carrier::SplineFaceCarrier;

/// A per-node certified parameter box: the enclosure the tracer certifies about
/// one intersection node, on both faces.
///
/// The tracer carries these; a float backend may not (the box is therefore
/// optional per node on [`SplinePairNode`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplineCertifiedBox {
    /// The certified `(u, v)` box on face `a`, as `((u0, u1), (v0, v1))`.
    pub a: ((f64, f64), (f64, f64)),
    /// The certified `(u, v)` box on face `b`, as `((u0, u1), (v0, v1))`.
    pub b: ((f64, f64), (f64, f64)),
}

/// One node of a spline × spline intersection polyline.
///
/// The node pairs a parameter-space point `(u, v)` on each face; the optional
/// certified box is the tracer's enclosure about that node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplinePairNode {
    /// The `(u, v)` parameter point on face `a`.
    pub a: (f64, f64),
    /// The `(u, v)` parameter point on face `b`.
    pub b: (f64, f64),
    /// The certified parameter box about this node, when the backend certifies
    /// one (the tracer does; a float backend may carry `None`).
    pub certified_box: Option<SplineCertifiedBox>,
}

/// The terminal classification input at one end of a component: the endpoint
/// node coordinates the downstream edge test consumes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplinePairTerminal {
    /// The terminal `(u, v)` parameter point on face `a`.
    pub a: (f64, f64),
    /// The terminal `(u, v)` parameter point on face `b`.
    pub b: (f64, f64),
}

/// One component of the spline × spline intersection curve set: a
/// parameter-space polyline on BOTH faces.
///
/// Each node pairs a `(u, v)` point on face `a` with a `(u, v)` point on face
/// `b`, with an optional certified box per node. `closed` marks a loop; the
/// `terminals` carry the endpoint coordinates the edge test consumes to
/// classify how the component ends (empty for a closed component).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplinePairComponent {
    /// The polyline nodes, in traversal order.
    pub nodes: Vec<SplinePairNode>,
    /// Whether the polyline is a closed loop.
    pub closed: bool,
    /// The terminal classification inputs (the endpoint coordinates the edge
    /// test consumes); empty for a closed component.
    pub terminals: Vec<SplinePairTerminal>,
}

/// The typed outcome vocabulary of one spline × spline SSI dispatch.
///
/// Mirrors the landed spline × analytic dispatch's shape: a certified set of
/// intersection components, the typed unresolved witness/location, or a landed
/// [`Refusal`] passed through unchanged — never a panic.
#[derive(Clone, Debug)]
pub enum SplinePairOutcome {
    /// The certified full intersection curve set: one or more components.
    Curves(Vec<SplinePairComponent>),
    /// The pair could not be resolved within budget; the strings name the
    /// witness and where it occurred (an empty registry slot also answers
    /// this, never a panic).
    Unresolved {
        /// The witness that kept the pair from a certified answer.
        witness: String,
        /// Where the unresolved verdict was produced.
        location: String,
    },
    /// A landed typed refusal, passed through unchanged.
    Refused(Refusal),
}

/// The dependency-inverted entry of the spline × spline SSI dispatch.
///
/// The tracer (admission + seeding + marching + certification) is a
/// `truck-certified` / door-crate construction this crate cannot name, so the
/// seam is a runtime-registered trait whose impl lives OUTSIDE `truck-evidence`
/// (the door crate `truck-certified` owns the tracer; `truck123d` implements it
/// at BC-030). `truck-shapeops` consumes only this trait. The impl answers the
/// full intersection curve set ([`SplinePairOutcome::Curves`]), the typed
/// unresolved witness ([`SplinePairOutcome::Unresolved`]), or a landed refusal
/// ([`SplinePairOutcome::Refused`]); a pair the impl cannot express answers
/// `Refused`/`Unresolved`, never a panic.
pub trait SplineSplineSsiEntry: Send + Sync {
    /// Intersects two spline faces and returns the full typed outcome.
    fn intersect_pair(
        &self,
        a: &SplineFaceCarrier,
        b: &SplineFaceCarrier,
        budget: &mut Budget,
    ) -> SplinePairOutcome;
}

/// The registry slot refused a registration (an entry was already set, or the
/// lock was poisoned). Registration is set-once (determinism).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplineSplineSetError;

/// The process-wide set-once registry slot of the spline × spline SSI entry.
///
/// Registration is runtime-explicit (never a cargo feature, never a
/// `#[ctor]`); the slot is empty until the door crate registers at its init.
/// With an empty slot the dispatcher answers the typed
/// [`SplinePairOutcome::Unresolved`], never a panic.
static SPLINE_SPLINE_SSI: Mutex<Option<Box<dyn SplineSplineSsiEntry>>> = Mutex::new(None);

/// Sets the spline × spline SSI entry, once.
///
/// A second registration while the slot is occupied refuses
/// ([`SplineSplineSetError`]); the caller is expected to
/// [`take_spline_spline_ssi_entry`] (or [`spline_spline_ssi_entry`]) a stale
/// entry before re-registering (determinism: set-once semantics).
pub fn set_spline_spline_ssi_entry(
    entry: impl SplineSplineSsiEntry + 'static,
) -> Result<(), SplineSplineSetError> {
    match SPLINE_SPLINE_SSI.lock() {
        Ok(mut guard) => {
            if guard.is_some() {
                return Err(SplineSplineSetError);
            }
            *guard = Some(Box::new(entry));
            Ok(())
        }
        Err(_) => Err(SplineSplineSetError),
    }
}

/// Empties the registry slot, returning whether an entry was present.
pub fn take_spline_spline_ssi_entry() -> bool {
    match SPLINE_SPLINE_SSI.lock() {
        Ok(mut guard) => guard.take().is_some(),
        Err(_) => false,
    }
}

/// Checks the registered entry out of the slot, if any.
///
/// An empty slot reads `None`. This is the registry's accessor: `Some` carries
/// the registered spline × spline SSI entry and empties the slot (set-once),
/// `None` means the slot was already empty (or the lock was poisoned). To
/// dispatch without checking the entry out, use
/// [`dispatch_spline_spline_ssi`].
pub fn spline_spline_ssi_entry() -> Option<Box<dyn SplineSplineSsiEntry>> {
    match SPLINE_SPLINE_SSI.lock() {
        Ok(mut guard) => guard.take(),
        Err(_) => None,
    }
}

/// Dispatches one spline × spline carrier pair through the registered entry.
///
/// A registered entry answers the typed outcome verbatim. An empty slot (or a
/// poisoned lock) answers the typed [`SplinePairOutcome::Unresolved`] — the
/// engine-absent baseline — never a panic.
pub fn dispatch_spline_spline_ssi(
    a: &SplineFaceCarrier,
    b: &SplineFaceCarrier,
    budget: &mut Budget,
) -> SplinePairOutcome {
    match SPLINE_SPLINE_SSI.lock() {
        Ok(guard) => match guard.as_deref() {
            Some(entry) => entry.intersect_pair(a, b, budget),
            None => SplinePairOutcome::Unresolved {
                witness: "no spline × spline SSI entry registered".to_string(),
                location: "contact::spline_pair::dispatch_spline_spline_ssi".to_string(),
            },
        },
        Err(_) => SplinePairOutcome::Unresolved {
            witness: "spline × spline SSI registry lock poisoned".to_string(),
            location: "contact::spline_pair::dispatch_spline_spline_ssi".to_string(),
        },
    }
}
