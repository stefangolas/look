//! BC-SHIM-1A froze this in truck-evidence; BC-SHIM-1B moved it to
//! truck-geometry (the dependency cycle BC-020 caught: evidence depends on
//! geometry, so geometry cannot name evidence types).
//!
//! The spline face carrier: the corpus loft's clamped homogeneous
//! `BSplineSurface<Vector4>` plus its periodicity and tolerance. It wraps a
//! truck-geometry surface, so it is a geometry type and lives at the bottom of
//! the spline stack; the truck-evidence seam imports it upward.

#![deny(clippy::unwrap_used)]

use crate::nurbs::BSplineSurface;
use truck_base::cgmath64::Vector4;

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
