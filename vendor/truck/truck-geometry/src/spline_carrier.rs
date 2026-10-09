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
use std::ops::Bound;
use truck_base::cgmath64::{Point3, Vector4};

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

    /// The active parameter rectangle `((u0, u1), (v0, v1))` of the carrier's
    /// surface. The splitter's spline arm (`truck-shapeops`) reads this to
    /// build the parametric arrangement of a traced trim curve; the carrier
    /// itself stays the exact homogeneous form.
    pub fn parameter_box(&self) -> ((f64, f64), (f64, f64)) {
        let (ur, vr) = self.surface.parameter_range();
        (bound_pair(ur), bound_pair(vr))
    }

    /// Whether every homogeneous control-point weight is equal, so the carrier
    /// is non-rational and dehomogenizes exactly.
    ///
    /// A rational carrier (varying weights) has no exact
    /// `BSplineSurface<Point3>` image of its control net; [`Self::to_point_surface`]
    /// is then the projection of the net, not the rational surface, and callers
    /// that need exactness refuse first.
    pub fn is_non_rational(&self) -> bool {
        let mut weights = self
            .surface
            .control_points()
            .iter()
            .flatten()
            .map(|cp| cp.w);
        match weights.next() {
            // H-3: exact weight equality is the non-rationality test, dimensionless
            Some(first) => weights.all(|w| w == first),
            None => true,
        }
    }

    /// The world-space (dehomogenized) surface: each homogeneous control point
    /// is divided by its weight.
    ///
    /// Exact iff [`Self::is_non_rational`]; for a rational carrier this is the
    /// projection of the control net (a representable approximate carrier, not
    /// the exact rational surface).
    pub fn to_point_surface(&self) -> BSplineSurface<Point3> {
        let (uknot, vknot) = self.surface.knot_vecs();
        let net = self
            .surface
            .control_points()
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cp| {
                        // H-3: dimensionless weight guard; zero falls back to 1
                        let w = if cp.w == 0.0 { 1.0 } else { cp.w };
                        Point3::new(cp.x / w, cp.y / w, cp.z / w)
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        BSplineSurface::new((uknot.clone(), vknot.clone()), net)
    }
}

/// The finite `(lo, hi)` pair of a [`ParameterRange`](truck_geotrait::ParametricSurface::ParameterRange).
fn bound_pair(range: (Bound<f64>, Bound<f64>)) -> (f64, f64) {
    let lo = match range.0 {
        Bound::Included(x) | Bound::Excluded(x) => x,
        Bound::Unbounded => f64::NEG_INFINITY,
    };
    let hi = match range.1 {
        Bound::Included(x) | Bound::Excluded(x) => x,
        Bound::Unbounded => f64::INFINITY,
    };
    (lo, hi)
}
