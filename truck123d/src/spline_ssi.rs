//! BC-030: the spline x spline SSI backend implementation.
//!
//! BC-SHIM-1A froze the seam in `truck-evidence`
//! ([`SplineSplineSsiEntry`], the set-once registry and the curve vocabulary);
//! BC-SHIM-1B moved the [`SplineFaceCarrier`] to `truck-geometry`. This module
//! is the seam's implementation in `truck123d`: the tracer backend delegates to
//! the landed atlas pair trace (the machinery behind the 159-pair reach) through
//! the BC-030 carrier-addressed pair-trace entry
//! (`bd_bridge::membership::trace_patch_pair`), which wraps the landed
//! `PatchCharPair` adapter verbatim.
//!
//! The ssi4 comparison arm is DESCOPED (T9 gate): `RestrictedChart` admits only
//! plane / sphere / cylinder / circular-sweep carriers, so it can never consume
//! a general spline carrier. `LOOK_SSI_BACKEND=ssi4` therefore registers no
//! engine and the empty registry slot answers the typed unresolved baseline; the
//! default (`tracer`) registers the tracer. The re-open condition is a certified
//! chart-exit / overlap-equivalence vocabulary that reaches general splines.
//!
//! House rule H-1 applies (nothing here panics or unwraps).

#![deny(clippy::unwrap_used)]

use truck_evidence::{Budget, SplineFaceCarrier, SplinePairOutcome, SplineSplineSsiEntry};
use truck_evidence::{SplineSplineSetError, set_spline_spline_ssi_entry};

use crate::bd_bridge::membership::{Patch, patch_from_nets, trace_patch_pair};

/// The tracer-backed spline x spline SSI entry: the default BC-030 backend.
///
/// It converts each carrier's homogeneous control net to the landed [`Patch`]
/// through [`patch_from_nets`] (the numerator / weight split the tracer speaks)
/// and delegates to the carrier-addressed pair-trace entry. No
/// residual / Jacobian / Hessian is re-derived here.
pub struct TracerSplineSsiBackend;

impl SplineSplineSsiEntry for TracerSplineSsiBackend {
    fn intersect_pair(
        &self,
        a: &SplineFaceCarrier,
        b: &SplineFaceCarrier,
        _budget: &mut Budget,
    ) -> SplinePairOutcome {
        match (carrier_patch(a), carrier_patch(b)) {
            (Some(pa), Some(pb)) => trace_patch_pair(&pa, &pb),
            _ => SplinePairOutcome::Unresolved {
                witness: "spline face carrier refused patch admission".to_string(),
                location: "truck123d::spline_ssi::TracerSplineSsiBackend".to_string(),
            },
        }
    }
}

/// Converts a spline face carrier's clamped homogeneous control net to the
/// landed [`Patch`] carrier: the numerator channel is the control point's
/// `(x, y, z)` and the weight channel its homogeneous `w`. The corpus carrier's
/// parameterization is the clamped `[0, 1]` form the tracer speaks, so the
/// domain is implicit. A malformed net (a wrong-size channel, a non-finite
/// point or a non-positive weight) is refused as `None` by [`patch_from_nets`].
pub(crate) fn carrier_patch(carrier: &SplineFaceCarrier) -> Option<Patch> {
    let control_points = carrier.surface.control_points();
    let rows = control_points.len();
    let cols = control_points.first().map_or(0, Vec::len);
    let mut data = Vec::with_capacity(rows.saturating_mul(cols));
    let mut weights = Vec::with_capacity(rows.saturating_mul(cols));
    for row in control_points {
        for cp in row {
            data.push([cp.x, cp.y, cp.z]);
            weights.push(cp.w);
        }
    }
    patch_from_nets(rows, cols, data, weights, 1.0)
}

/// The binding-init hook: registers the tracer backend by default.
///
/// `LOOK_SSI_BACKEND=tracer` (or unset) registers [`TracerSplineSsiBackend`];
/// `LOOK_SSI_BACKEND=ssi4` registers nothing, because the ssi4 comparison arm is
/// descoped (T9 gate) and the frozen `RestrictedChart` cannot consume a general
/// spline carrier — the empty registry slot answers the typed unresolved
/// baseline, never a panic. Registration is set-once (the seam's determinism
/// contract); a second call while the slot is occupied refuses with
/// [`SplineSplineSetError`].
pub fn register_default_spline_ssi_backend() -> Result<(), SplineSplineSetError> {
    match std::env::var("LOOK_SSI_BACKEND").as_deref() {
        Ok("ssi4") => Ok(()),
        _ => set_spline_spline_ssi_entry(TracerSplineSsiBackend),
    }
}
