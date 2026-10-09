//! BC-SHIM-1A: the spline × spline SSI seam — the PARALLEL spline carrier path.
//!
//! BC-SHIM-1 landed the spline × analytic seam (`SplineSsiEntry`, CL-001) beside
//! the canonical analytic funnel. The spline × spline pair (two non-canonical
//! clamped homogeneous `BSplineSurface<Vector4>` patches) cannot ride that seam
//! — its carrier is analytic on one side — and extending the canonical
//! `CanonicalCarrier` enum to admit spline faces would ripple across the 254
//! matcher sites in 12+ files. The decision frozen here is a SELF-CONTAINED
//! carrier + seam pair in `truck-evidence`, beside the landed spline × analytic
//! seam (same crate, same registry pattern, zero ripple):
//!
//! - [`SplineFaceCarrier`] — a spline face: the corpus loft's own clamped
//!   homogeneous `BSplineSurface<Vector4>` plus its periodicity and tolerance;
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
use truck_base::cgmath64::Vector4;
use truck_base::evidence::{Budget, Refusal};
use truck_geometry::nurbs::BSplineSurface;

/// The periodicity of a spline face along its two parameter directions.
///
/// A face is `Open` (neither direction wraps), `ClosedU` / `ClosedV` (one
/// direction wraps), or `ClosedUV` (both wrap). The flag is carried by the
/// carrier so an admission stage downstream can decide whether a seam edge
/// exists and which direction it runs along.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Periodicity {
    /// Neither parameter direction wraps.
    Open,
    /// The `u` parameter direction wraps.
    ClosedU,
    /// The `v` parameter direction wraps.
    ClosedV,
    /// Both parameter directions wrap.
    ClosedUV,
}

/// Why a [`SplineFaceCarrier`] was refused at construction.
///
/// The constructor names the defect precisely, so a caller can report which
/// control point or which tolerance failed admission without re-deriving it.
#[derive(Clone, Debug, PartialEq)]
pub enum SplineFaceCarrierDefect {
    /// A control point was non-finite. `index` is the row-major index of the
    /// offending point in the flattened control net.
    NonFiniteControlPoint {
        /// The row-major index of the non-finite control point.
        index: usize,
    },
    /// The tolerance was non-positive or non-finite; the carrier was refused.
    NonPositiveTolerance {
        /// The offending tolerance value, verbatim.
        tolerance: f64,
    },
}

/// A spline face: the corpus loft's clamped homogeneous
/// `BSplineSurface<Vector4>`, beside its periodicity and tolerance.
///
/// This is the spline sibling of a canonical `BoundedStratum::Face`: the
/// surface form is exactly the one `extract_patches` and the landed spline ×
/// analytic seam already speak (a clamped homogeneous B-spline surface), so no
/// representation change is introduced at the boolean boundary.
#[derive(Clone, Debug)]
pub struct SplineFaceCarrier {
    /// The spline surface carrier (the corpus loft's clamped homogeneous form).
    pub surface: BSplineSurface<Vector4>,
    /// The periodicity of the face along its parameter directions.
    pub periodicity: Periodicity,
    /// The face tolerance (strictly positive and finite).
    pub tolerance: f64,
}

impl SplineFaceCarrier {
    /// The refusing constructor.
    ///
    /// Refuses a non-finite control point or a non-positive (or non-finite)
    /// tolerance, naming the defect. Every control point of the flattened net
    /// is checked, so a partially bad net cannot slip through.
    pub fn try_new(
        surface: BSplineSurface<Vector4>,
        periodicity: Periodicity,
        tolerance: f64,
    ) -> Result<Self, SplineFaceCarrierDefect> {
        if !tolerance.is_finite() || tolerance <= 0.0 {
            return Err(SplineFaceCarrierDefect::NonPositiveTolerance { tolerance });
        }
        for (index, cp) in surface.control_points().iter().flatten().enumerate() {
            if !cp.x.is_finite() || !cp.y.is_finite() || !cp.z.is_finite() || !cp.w.is_finite() {
                return Err(SplineFaceCarrierDefect::NonFiniteControlPoint { index });
            }
        }
        Ok(Self {
            surface,
            periodicity,
            tolerance,
        })
    }
}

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
