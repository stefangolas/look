#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R2-R6: the n-ary Boolean realization core (`loop/assembly/realize.yaml`).
//!
//! RZ-12 pre-declares the seam types and the honest `NotBuilt` stubs; every
//! stage body names its map link, and [`realize_nary`] is the composed entry.
//! RZ-29 widens the seam: each R2-R6 type carries its contract geometry by
//! value, crossing the crate seam without borrowing a producer's interior:
//!
//! * [`LeafSolid`] (R1's output) carries the identity digest *and* the
//!   [`LeafBoundary`] R1 authored - the vertices, face loops and, when the
//!   recipe data determines it, the [`RationalNet`] control net R2's carrier
//!   evaluates. The polygon loop stays the cover's partition geometry; the net
//!   rides beside it as Carrier data (RZ-39).
//! * [`Contacts`] (R2's output) carries the broadphase-overlapping face pairs,
//!   each with its certified [`RegularChart`] trace set or its typed
//!   [`PairOutcome`] unresolved/refused exhaustiveness tier. The
//!   [`RegularChart`] certificate fields are exactly the adjudicated
//!   regular-chart object (`loop/results/THEORY-ADJUDICATION-1.md` P2.1, P4.1):
//!   transverse projection, Jacobian interval, existence-uniqueness witness,
//!   boundary incidences.
//! * [`Contacts`] also carries the adjudicated [`IntersectionCover`] (P4.1):
//!   the domain partition (regular leaves with their charts and clipped
//!   sub-geometry, excluded leaves with witnesses, face-incidence pairs) and
//!   the exhaustiveness tier. The cover is the completeness authority R3/R4
//!   consume — marching is an optimization, never the authority.
//! * [`FragmentGeometry`] (R3's output, attached to a `select::Fragment`) is
//!   the certified clipped region of one authored face: its sub-vertex loops
//!   with the face's parameterization and the 1-cell identity gluing is
//!   checked against (D7, never re-welded).
//! * [`Realized`] (R6's output) carries the assembled solid boundary and the
//!   face provenance rows, still producer-only.
//!
//! Every constructor is producer-only: the stage that owns the type is its only
//! minter (R1 for `LeafSolid`, R2 for `Contacts`, R6 for `Realized`). The value
//! constructors are `#[doc(hidden)]` because R1 and the R2/R6 stages do not
//! share a crate; the incidence audit inside [`LeafBoundary`] is the guard that
//! a caller cannot forge a closed, consistently oriented leaf from raw geometry
//! (see RZ-29's RESULT for the recorded cross-crate privacy finding).

use std::fmt;

use truck_epistemics::realize::{Backing, Cause, Evidence, LocalCause, RefusalKind};
use truck_epistemics::P2Grade;

use super::boolfn::BoolFn;
use super::contact::nary_contact as contact_nary_contact;
use super::nassemble::nary_assemble;
use super::nclassify::nary_classify;
use super::nsplit::nary_split;
use super::select::nary_select;
use super::trace1_partner::{loop_edge_count, well_formed_cell};
// INTEGRATION AMENDMENT (orchestrator, 2026-10-15, recorded in STATE): the
// R5 seam types are RZ-23's real definitions in the select module; the
// RZ-12 skeleton witnesses were duplicates and are deleted. Re-exported
// here so the stage files' use-super-nary type paths resolve unchanged.
pub use super::select::{Fragments, Selected, Signatures};

// RZ-40-shim: the three carrier impl files the RZ-40a/b/c packets own. They are
// declared here (not in `boolean/mod.rs`) so each impl packet's write set stays
// exactly its one file.
/// RZ-40a: the analytic carrier impl (lines, circles/arcs, conics).
#[path = "carrier_analytic.rs"]
pub mod carrier_analytic;
/// RZ-40b: the B-spline + rational carrier impl.
#[path = "carrier_bspline.rs"]
pub mod carrier_bspline;
/// RZ-40c: the spine-frame sweep carrier impl.
#[path = "carrier_sweep.rs"]
pub mod carrier_sweep;

/// The honest `NotBuilt` cause of an unbuilt stage (RZ-12 skeleton). The map
/// link that owns the input class rides `evidence.residual`; the backing is
/// `NotBuilt` - no claim about the object (E-R1/E-R3). The section 6.3
/// `NotBuilt{link}` kind lands with RZ-10b, so the local `RefusalKind::Budget`
/// slot carries a value here while the real class fact is `Backing::NotBuilt`.
pub(crate) fn not_built(link: &'static str) -> Cause {
    Cause::Local(Box::new(LocalCause {
        backing: Backing::NotBuilt,
        kind: RefusalKind::Budget,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(link.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }))
}

#[cfg(test)]
pub(crate) fn tetra_boundary_for_tests() -> LeafBoundary {
    LeafBoundary::from_parts(
        vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        vec![
            (vec![0, 2, 1], vec![CarrierClass::Line; 3]),
            (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
            (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
            (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
        ],
    )
    .unwrap_or_else(|| LeafBoundary {
        vertices: Vec::new(),
        faces: Vec::new(),
        enclosure_notes: Vec::new(),
        cache: BoundaryCache::default(),
    })
}

// ---------------------------------------------------------------------------
// R1's output: the built leaf, carrying its certified boundary geometry.
// ---------------------------------------------------------------------------

/// The carrier class of one authored boundary edge, as data R2/R3 can read
/// without naming R1's interior types. Identity is the edge object; this class
/// is only its carrier kind (kept as data; RZ-40 classifies the rational/conic
/// fallbacks later).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarrierClass {
    /// A straight segment (`Line`).
    Line,
    /// A circle/arc of a revolve (a meridian or a ring).
    Circle,
    /// A conic section carried by recorded rational data.
    Conic,
    /// An interpolating-spline profile edge (rational-fallback carrier data).
    Spline,
}

/// One authored rational tensor-product patch: the control net the carrier
/// evaluates, riding beside the polygon boundary as data (RZ-39).
///
/// The knot vectors may carry any number of clamped spans (RZ-45): the carrier
/// evaluates the net span-wise as Bernstein pieces over its knot vector.
/// `points` and `weights` are ordered `i + control_u * j` (the `u` index
/// varies fastest, `control_u = knots_u.len() - degree_u - 1`); `loop_uv`
/// records the parameter value of each loop vertex,
/// in loop order, so the control net and the partition polygon name the same
/// authored patch. The fields are private and [`RationalNet::from_parts`] is
/// the producer-only constructor: a net whose degrees, knots, control net and
/// parameterization mapping do not agree cannot be minted.
#[derive(Clone, Debug, PartialEq)]
pub struct RationalNet {
    degree_u: usize,
    degree_v: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    points: Vec<[f64; 3]>,
    weights: Vec<f64>,
    loop_uv: Vec<[f64; 2]>,
    /// A collapsed side (a cone apex): the loop position of a vertex whose
    /// whole parameter side maps to that one point, and the parameter at
    /// which the loop leaves it. The vertex is entered at its `loop_uv`
    /// and left at this parameter; the segment between the two is the
    /// collapsed side (a point in space, a side of the domain).
    pole: Option<(usize, [f64; 2])>,
}

/// First-order rational surface jet `(S(u, v), dS/du, dS/dv)`.
pub type RationalNetJet1 = ([f64; 3], [f64; 3], [f64; 3]);

impl RationalNet {
    /// The producer-only constructor (R1's authored patch). Returns `None`
    /// unless the net is a well-formed rational tensor-product B-spline patch:
    /// the control/weight lists match the knot counts, every knot vector is
    /// clamped and non-decreasing, all coordinates are finite, the weights are
    /// not identically zero, and every loop parameter is a finite point of
    /// `[0, 1]^2`.
    ///
    /// The knot vectors may carry any number of spans (RZ-45). A non-rational
    /// curve is the rational form with all-ones weights: the denominator is the
    /// constant one, so the homogeneous division degenerates exactly and no
    /// separate non-rational type is needed.
    #[doc(hidden)]
    pub fn from_parts(
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        points: Vec<[f64; 3]>,
        weights: Vec<f64>,
        loop_uv: Vec<[f64; 2]>,
    ) -> Option<Self> {
        let control_u = control_count(&knots_u, degree_u)?;
        let control_v = control_count(&knots_v, degree_v)?;
        let expected = control_u.checked_mul(control_v)?;
        if points.len() != expected
            || weights.len() != expected
            || !valid_knots(&knots_u, degree_u)
            || !valid_knots(&knots_v, degree_v)
        {
            return None;
        }
        if points
            .iter()
            .flat_map(|point| point.iter())
            .any(|coordinate| !coordinate.is_finite())
            || weights.iter().any(|weight| !weight.is_finite())
            || weights.iter().all(|weight| *weight == 0.0)
        {
            return None;
        }
        if loop_uv.is_empty()
            || loop_uv
                .iter()
                .flat_map(|uv| uv.iter())
                .any(|coordinate| !coordinate.is_finite() || !(0.0..=1.0).contains(coordinate))
        {
            return None;
        }
        Some(Self {
            degree_u,
            degree_v,
            knots_u,
            knots_v,
            points,
            weights,
            loop_uv,
            pole: None,
        })
    }

    /// [`Self::from_parts`] with one collapsed side: loop vertex `at` is
    /// entered at `loop_uv[at]` and left at `depart`. Refuses unless `at`
    /// names a loop vertex, `depart` is a finite point of `[0, 1]^2`
    /// distinct from `loop_uv[at]`, and the net maps both parameters (and
    /// the segment between them, checked at its midpoint) to one point.
    #[doc(hidden)]
    pub fn from_parts_with_pole(
        degrees: (usize, usize),
        knots: (Vec<f64>, Vec<f64>),
        points: Vec<[f64; 3]>,
        weights: Vec<f64>,
        loop_uv: Vec<[f64; 2]>,
        pole: (usize, [f64; 2]),
    ) -> Option<Self> {
        let (degree_u, degree_v) = degrees;
        let (knots_u, knots_v) = knots;
        let (at, depart) = pole;
        let mut net = Self::from_parts(
            degree_u, degree_v, knots_u, knots_v, points, weights, loop_uv,
        )?;
        let arrive = *net.loop_uv.get(at)?;
        if depart
            .iter()
            .any(|c| !c.is_finite() || !(0.0..=1.0).contains(c))
            || depart == arrive
        {
            return None;
        }
        let mid = [0.5 * (arrive[0] + depart[0]), 0.5 * (arrive[1] + depart[1])];
        let (a, b, m) = (
            net.eval_uv(arrive)?,
            net.eval_uv(depart)?,
            net.eval_uv(mid)?,
        );
        let scale = net
            .points
            .iter()
            .flat_map(|p| p.iter())
            .fold(1.0_f64, |acc, c| acc.max(c.abs()));
        let gap = |x: [f64; 3], y: [f64; 3]| {
            ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)).sqrt()
        };
        if gap(a, b) > 1.0e-12 * scale || gap(a, m) > 1.0e-12 * scale {
            return None;
        }
        net.pole = Some((at, depart));
        Some(net)
    }

    /// The same net with its loop traversed in reverse: `[v0, v_{n-1}, ...,
    /// v1]` when `keep_first`, else `[v_{n-1}, ..., v0]`. A pole vertex swaps
    /// its arrival and departure parameters.
    pub fn reversed_loop(&self, keep_first: bool) -> Option<Self> {
        let n = self.loop_uv.len();
        let position = |k: usize| {
            if keep_first && k == 0 {
                0
            } else if keep_first {
                n - k
            } else {
                n - 1 - k
            }
        };
        let mut loop_uv = vec![[0.0; 2]; n];
        for (k, uv) in self.loop_uv.iter().enumerate() {
            if let Some(slot) = loop_uv.get_mut(position(k)) {
                *slot = *uv;
            }
        }
        let mut net = Self::from_parts(
            self.degree_u,
            self.degree_v,
            self.knots_u.clone(),
            self.knots_v.clone(),
            self.points.clone(),
            self.weights.clone(),
            loop_uv,
        )?;
        if let Some((at, depart)) = self.pole {
            let at_new = position(at);
            if let Some(slot) = net.loop_uv.get_mut(at_new) {
                let arrive = *slot;
                *slot = depart;
                net.pole = Some((at_new, arrive));
            }
        }
        Some(net)
    }

    /// The parameter each loop side STARTS at: `loop_uv` with the pole's
    /// departure parameter at the pole's position. Side `k` runs from
    /// `side_start_uv(uv)[k]` to `uv[k + 1]`, where `uv` is the per-vertex
    /// (arrival) list. Equal to `uv` for a net without a pole.
    pub fn side_start_uv(&self, uv: &[[f64; 2]]) -> Vec<[f64; 2]> {
        let mut out = uv.to_vec();
        if let Some((at, depart)) = self.pole {
            if let Some(slot) = out.get_mut(at) {
                *slot = depart;
            }
        }
        out
    }

    /// The collapsed side, if any: `(loop position, departure parameter)`.
    pub const fn pole(&self) -> Option<(usize, [f64; 2])> {
        self.pole
    }

    /// The face's domain polygon: [`Self::loop_uv`] with the collapsed side
    /// expanded (the pole vertex contributes its arrival and its departure
    /// parameter). Identical to `loop_uv` for a net without a pole.
    pub fn trim_uv(&self) -> Vec<[f64; 2]> {
        let mut out = Vec::with_capacity(self.loop_uv.len() + 1);
        for (k, uv) in self.loop_uv.iter().enumerate() {
            out.push(*uv);
            if let Some((at, depart)) = self.pole {
                if at == k {
                    out.push(depart);
                }
            }
        }
        out
    }

    /// The loop position each [`Self::trim_uv`] entry belongs to.
    pub fn trim_uv_positions(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.loop_uv.len() + 1);
        for (k, _) in self.loop_uv.iter().enumerate() {
            out.push(k);
            if self.pole.is_some_and(|(at, _)| at == k) {
                out.push(k);
            }
        }
        out
    }

    /// Rational de Boor evaluation at `uv` (the net's own clamped knots).
    pub fn eval_uv(&self, uv: [f64; 2]) -> Option<[f64; 3]> {
        let cu = control_count(&self.knots_u, self.degree_u)?;
        let cv = control_count(&self.knots_v, self.degree_v)?;
        let bu = bspline_basis(&self.knots_u, self.degree_u, cu, uv[0]);
        let bv = bspline_basis(&self.knots_v, self.degree_v, cv, uv[1]);
        let (mut x, mut w) = ([0.0_f64; 3], 0.0_f64);
        for (j, bvj) in bv.iter().enumerate().take(cv) {
            for (i, bui) in bu.iter().enumerate().take(cu) {
                let (&wt, &p) = (self.weights.get(i + cu * j)?, self.points.get(i + cu * j)?);
                let b = bui * bvj * wt;
                x[0] += b * p[0];
                x[1] += b * p[1];
                x[2] += b * p[2];
                w += b;
            }
        }
        (w.abs() > 0.0 && w.is_finite()).then(|| [x[0] / w, x[1] / w, x[2] / w])
    }

    /// Evaluates `(S(u,v), dS/du, dS/dv)` at `uv` via exact rational quotient rule.
    pub fn eval_jet_uv(&self, uv: [f64; 2]) -> Option<RationalNetJet1> {
        let cu = control_count(&self.knots_u, self.degree_u)?;
        let cv = control_count(&self.knots_v, self.degree_v)?;
        let (bu, dbu) = bspline_basis_and_deriv(&self.knots_u, self.degree_u, cu, uv[0]);
        let (bv, dbv) = bspline_basis_and_deriv(&self.knots_v, self.degree_v, cv, uv[1]);
        let (mut x, mut xu, mut xv) = ([0.0_f64; 3], [0.0_f64; 3], [0.0_f64; 3]);
        let (mut w, mut wu, mut wv) = (0.0_f64, 0.0_f64, 0.0_f64);
        for (j, (&bvj, &dbvj)) in bv.iter().zip(dbv.iter()).enumerate().take(cv) {
            for (i, (&bui, &dbui)) in bu.iter().zip(dbu.iter()).enumerate().take(cu) {
                let (&wt, &p) = (self.weights.get(i + cu * j)?, self.points.get(i + cu * j)?);
                let b = bui * bvj * wt;
                let b_u = dbui * bvj * wt;
                let b_v = bui * dbvj * wt;
                x[0] += b * p[0];
                x[1] += b * p[1];
                x[2] += b * p[2];
                xu[0] += b_u * p[0];
                xu[1] += b_u * p[1];
                xu[2] += b_u * p[2];
                xv[0] += b_v * p[0];
                xv[1] += b_v * p[1];
                xv[2] += b_v * p[2];
                w += b;
                wu += b_u;
                wv += b_v;
            }
        }
        if !(w.abs() > 0.0 && w.is_finite()) {
            return None;
        }
        let inv = 1.0 / w;
        let pt = [x[0] * inv, x[1] * inv, x[2] * inv];
        let du = [
            (xu[0] - wu * pt[0]) * inv,
            (xu[1] - wu * pt[1]) * inv,
            (xu[2] - wu * pt[2]) * inv,
        ];
        let dv = [
            (xv[0] - wv * pt[0]) * inv,
            (xv[1] - wv * pt[1]) * inv,
            (xv[2] - wv * pt[2]) * inv,
        ];
        Some((pt, du, dv))
    }

    /// Evaluates the full 2nd-order surface jet
    /// `(S, dS/du, dS/dv, d²S/du², d²S/dudv, d²S/dv²)` at `uv` via exact
    /// Cox-de Boor second-derivative basis functions and the rational quotient rule.
    pub fn eval_jet2_uv(&self, uv: [f64; 2]) -> Option<RationalNetJet2> {
        let cu = control_count(&self.knots_u, self.degree_u)?;
        let cv = control_count(&self.knots_v, self.degree_v)?;
        let (bu, dbu, d2bu) = bspline_basis_derivs2(&self.knots_u, self.degree_u, cu, uv[0]);
        let (bv, dbv, d2bv) = bspline_basis_derivs2(&self.knots_v, self.degree_v, cv, uv[1]);
        let mut a = [0.0_f64; 3];
        let mut au = [0.0_f64; 3];
        let mut av = [0.0_f64; 3];
        let mut auu = [0.0_f64; 3];
        let mut auv = [0.0_f64; 3];
        let mut avv = [0.0_f64; 3];
        let (mut w, mut wu, mut wv, mut wuu, mut wuv, mut wvv) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for (j, ((&bj, &dbj), &d2bj)) in bv
            .iter()
            .zip(dbv.iter())
            .zip(d2bv.iter())
            .enumerate()
            .take(cv)
        {
            if bj == 0.0 && dbj == 0.0 && d2bj == 0.0 {
                continue;
            }
            for (i, ((&bi, &dbi), &d2bi)) in bu
                .iter()
                .zip(dbu.iter())
                .zip(d2bu.iter())
                .enumerate()
                .take(cu)
            {
                if bi == 0.0 && dbi == 0.0 && d2bi == 0.0 {
                    continue;
                }
                let (&wt, &p) = (self.weights.get(i + cu * j)?, self.points.get(i + cu * j)?);
                let b00 = bi * bj * wt;
                let b10 = dbi * bj * wt;
                let b01 = bi * dbj * wt;
                let b20 = d2bi * bj * wt;
                let b11 = dbi * dbj * wt;
                let b02 = bi * d2bj * wt;
                a[0] += b00 * p[0];
                a[1] += b00 * p[1];
                a[2] += b00 * p[2];
                au[0] += b10 * p[0];
                au[1] += b10 * p[1];
                au[2] += b10 * p[2];
                av[0] += b01 * p[0];
                av[1] += b01 * p[1];
                av[2] += b01 * p[2];
                auu[0] += b20 * p[0];
                auu[1] += b20 * p[1];
                auu[2] += b20 * p[2];
                auv[0] += b11 * p[0];
                auv[1] += b11 * p[1];
                auv[2] += b11 * p[2];
                avv[0] += b02 * p[0];
                avv[1] += b02 * p[1];
                avv[2] += b02 * p[2];
                w += b00;
                wu += b10;
                wv += b01;
                wuu += b20;
                wuv += b11;
                wvv += b02;
            }
        }
        if !(w.abs() > 0.0 && w.is_finite()) {
            return None;
        }
        let inv = 1.0 / w;
        let point = [a[0] * inv, a[1] * inv, a[2] * inv];
        let du = [
            (au[0] - wu * point[0]) * inv,
            (au[1] - wu * point[1]) * inv,
            (au[2] - wu * point[2]) * inv,
        ];
        let dv = [
            (av[0] - wv * point[0]) * inv,
            (av[1] - wv * point[1]) * inv,
            (av[2] - wv * point[2]) * inv,
        ];
        let duu = [
            (auu[0] - 2.0 * wu * du[0] - wuu * point[0]) * inv,
            (auu[1] - 2.0 * wu * du[1] - wuu * point[1]) * inv,
            (auu[2] - 2.0 * wu * du[2] - wuu * point[2]) * inv,
        ];
        let duv = [
            (auv[0] - wu * dv[0] - wv * du[0] - wuv * point[0]) * inv,
            (auv[1] - wu * dv[1] - wv * du[1] - wuv * point[1]) * inv,
            (auv[2] - wu * dv[2] - wv * du[2] - wuv * point[2]) * inv,
        ];
        let dvv = [
            (avv[0] - 2.0 * wv * dv[0] - wvv * point[0]) * inv,
            (avv[1] - 2.0 * wv * dv[1] - wvv * point[1]) * inv,
            (avv[2] - 2.0 * wv * dv[2] - wvv * point[2]) * inv,
        ];
        Some(RationalNetJet2 {
            point,
            du,
            dv,
            duu,
            duv,
            dvv,
        })
    }

    /// The patch degrees `(u, v)`.
    pub const fn degrees(&self) -> (usize, usize) {
        (self.degree_u, self.degree_v)
    }

    /// The `u` knot vector (one clamped Bezier span).
    pub fn knots_u(&self) -> &[f64] {
        &self.knots_u
    }

    /// The `v` knot vector (one clamped Bezier span).
    pub fn knots_v(&self) -> &[f64] {
        &self.knots_v
    }

    /// The control points, ordered `i + control_u * j`.
    pub fn points(&self) -> &[[f64; 3]] {
        &self.points
    }

    /// The rational weights, aligned with [`Self::points`].
    pub fn weights(&self) -> &[f64] {
        &self.weights
    }

    /// The patch parameter of each loop vertex, in loop order.
    pub fn loop_uv(&self) -> &[[f64; 2]] {
        &self.loop_uv
    }

    /// The same authored net with every control point mapped through `map`.
    /// `None` when the mapped net fails admission (a non-finite coordinate).
    pub fn map_points(&self, map: impl Fn([f64; 3]) -> [f64; 3]) -> Option<Self> {
        let mut net = Self::from_parts(
            self.degree_u,
            self.degree_v,
            self.knots_u.clone(),
            self.knots_v.clone(),
            self.points.iter().copied().map(map).collect(),
            self.weights.clone(),
            self.loop_uv.clone(),
        )?;
        // An affine map keeps a collapsed side collapsed.
        net.pole = self.pole;
        Some(net)
    }

    /// The outward-rounded axis-aligned hull of the control net. The
    /// Bernstein convex-hull property encloses the patch image in this hull
    /// only when every rational weight is strictly positive; each bound is
    /// widened by one representable step so the result is a certified
    /// enclosure, never an unrounded float min/max.
    fn control_net_enclosure(&self) -> Option<[[f64; 3]; 2]> {
        if self.points.is_empty()
            || self.weights.len() != self.points.len()
            || self.weights.iter().any(|&w| !w.is_finite() || w <= 0.0)
        {
            return None;
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for point in &self.points {
            for ((lo_axis, hi_axis), &coordinate) in
                lo.iter_mut().zip(hi.iter_mut()).zip(point.iter())
            {
                if !coordinate.is_finite() {
                    return None;
                }
                *lo_axis = (*lo_axis).min(coordinate);
                *hi_axis = (*hi_axis).max(coordinate);
            }
        }
        let lo = lo.map(f64::next_down);
        let hi = hi.map(f64::next_up);
        Some([lo, hi])
    }
}

/// The number of control points named by a knot vector of `degree`:
/// `knots.len() - degree - 1`. `None` when the vector is too short for the
/// degree.
/// The clamped B-spline basis values of degree `p` at `t` (Cox-de Boor),
/// `count` functions; `t = 1` takes the last span's right limit.
fn bspline_basis(knots: &[f64], p: usize, count: usize, t: f64) -> Vec<f64> {
    let (Some(&t_lo), Some(&t_hi)) = (knots.get(p), knots.get(count)) else {
        return vec![0.0; count];
    };
    let t = t.clamp(t_lo, t_hi);
    let mut span = p;
    while span + 1 < count && knots.get(span + 1).is_some_and(|&k| k <= t) {
        span += 1;
    }
    let mut n = vec![0.0; p + 1];
    if let Some(slot) = n.get_mut(0) {
        *slot = 1.0;
    }
    let mut left = vec![0.0; p + 1];
    let mut right = vec![0.0; p + 1];
    for j in 1..=p {
        let lj = span
            .checked_add(1)
            .and_then(|s| s.checked_sub(j))
            .and_then(|i| knots.get(i))
            .map_or(0.0, |&k| t - k);
        if let Some(slot) = left.get_mut(j) {
            *slot = lj;
        }
        let rj = knots.get(span + j).map_or(0.0, |&k| k - t);
        if let Some(slot) = right.get_mut(j) {
            *slot = rj;
        }
        let mut saved = 0.0;
        for r in 0..j {
            let r_val = right.get(r + 1).copied().unwrap_or(0.0);
            let l_val = left.get(j - r).copied().unwrap_or(0.0);
            let nr = n.get(r).copied().unwrap_or(0.0);
            let denom = r_val + l_val;
            let temp = if denom != 0.0 { nr / denom } else { 0.0 };
            if let Some(slot) = n.get_mut(r) {
                *slot = saved + r_val * temp;
            }
            saved = l_val * temp;
        }
        if let Some(slot) = n.get_mut(j) {
            *slot = saved;
        }
    }
    let mut out = vec![0.0; count];
    for (r, value) in n.into_iter().enumerate() {
        if let Some(slot) = out.get_mut(span.saturating_sub(p) + r) {
            *slot = value;
        }
    }
    out
}

/// Clamped B-spline basis values and first derivatives of degree `p` at `t`.
fn bspline_basis_and_deriv(knots: &[f64], p: usize, count: usize, t: f64) -> (Vec<f64>, Vec<f64>) {
    let val = bspline_basis(knots, p, count, t);
    let mut deriv = vec![0.0; count];
    if p == 0 {
        return (val, deriv);
    }
    let mut prev = vec![0.0; count + 1];
    let (Some(&t_lo), Some(&t_hi)) = (knots.get(p), knots.get(count)) else {
        return (val, deriv);
    };
    let tc = t.clamp(t_lo, t_hi);
    let mut span = p;
    while span + 1 < count && knots.get(span + 1).is_some_and(|&k| k <= tc) {
        span += 1;
    }
    let mut n_prev = vec![0.0; p];
    if let Some(slot) = n_prev.get_mut(0) {
        *slot = 1.0;
    }
    let mut left = vec![0.0; p];
    let mut right = vec![0.0; p];
    for j in 1..p {
        let lj = span
            .checked_add(1)
            .and_then(|s| s.checked_sub(j))
            .and_then(|i| knots.get(i))
            .map_or(0.0, |&k| tc - k);
        if let Some(slot) = left.get_mut(j) {
            *slot = lj;
        }
        let rj = knots.get(span + j).map_or(0.0, |&k| k - tc);
        if let Some(slot) = right.get_mut(j) {
            *slot = rj;
        }
        let mut saved = 0.0;
        for r in 0..j {
            let r_val = right.get(r + 1).copied().unwrap_or(0.0);
            let l_val = left.get(j - r).copied().unwrap_or(0.0);
            let nr = n_prev.get(r).copied().unwrap_or(0.0);
            let denom = r_val + l_val;
            let temp = if denom != 0.0 { nr / denom } else { 0.0 };
            if let Some(slot) = n_prev.get_mut(r) {
                *slot = saved + r_val * temp;
            }
            saved = l_val * temp;
        }
        if let Some(slot) = n_prev.get_mut(j) {
            *slot = saved;
        }
    }
    for (r, v) in n_prev.into_iter().enumerate() {
        let idx = span + 1 - p + r;
        if let Some(slot) = prev.get_mut(idx) {
            *slot = v;
        }
    }
    let pf = p as f64;
    for (i, slot) in deriv.iter_mut().enumerate() {
        let d1 = knots.get(i + p).copied().unwrap_or(0.0) - knots.get(i).copied().unwrap_or(0.0);
        let term1 = if d1.abs() > 0.0 {
            prev.get(i).copied().unwrap_or(0.0) / d1
        } else {
            0.0
        };
        let d2 =
            knots.get(i + p + 1).copied().unwrap_or(0.0) - knots.get(i + 1).copied().unwrap_or(0.0);
        let term2 = if d2.abs() > 0.0 {
            prev.get(i + 1).copied().unwrap_or(0.0) / d2
        } else {
            0.0
        };
        *slot = pf * (term1 - term2);
    }
    (val, deriv)
}

/// Second-order differential jet of a [`RationalNet`] at one parameter point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RationalNetJet2 {
    /// Surface point `S(u, v)`.
    pub point: [f64; 3],
    /// First partial derivative `∂S/∂u`.
    pub du: [f64; 3],
    /// First partial derivative `∂S/∂v`.
    pub dv: [f64; 3],
    /// Second partial derivative `∂²S/∂u²`.
    pub duu: [f64; 3],
    /// Mixed second partial derivative `∂²S/∂u∂v`.
    pub duv: [f64; 3],
    /// Second partial derivative `∂²S/∂v²`.
    pub dvv: [f64; 3],
}

/// Clamped B-spline basis values, first, and second derivatives of degree `p`
/// at `t` (Piegl & Tiller, Algorithm A2.3).
fn bspline_basis_derivs2(
    knots: &[f64],
    p: usize,
    count: usize,
    t: f64,
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut val = vec![0.0; count];
    let mut d1 = vec![0.0; count];
    let mut d2 = vec![0.0; count];
    let (Some(&t_lo), Some(&t_hi)) = (knots.get(p), knots.get(count)) else {
        return (val, d1, d2);
    };
    let tc = t.clamp(t_lo, t_hi);
    let mut span = p;
    while span + 1 < count && knots.get(span + 1).is_some_and(|&k| k <= tc) {
        span += 1;
    }
    let m = p + 1;
    let mut ndu = vec![vec![0.0_f64; m]; m];
    let ndu_get = |grid: &[Vec<f64>], r: usize, c: usize| -> f64 {
        grid.get(r)
            .and_then(|row| row.get(c))
            .copied()
            .unwrap_or(0.0)
    };
    let ndu_set = |grid: &mut [Vec<f64>], r: usize, c: usize, value: f64| {
        if let Some(slot) = grid.get_mut(r).and_then(|row| row.get_mut(c)) {
            *slot = value;
        }
    };
    ndu_set(&mut ndu, 0, 0, 1.0);
    let mut left = vec![0.0_f64; m];
    let mut right = vec![0.0_f64; m];
    for j in 1..=p {
        let lj = span
            .checked_add(1)
            .and_then(|s| s.checked_sub(j))
            .and_then(|i| knots.get(i))
            .map_or(0.0, |&k| tc - k);
        if let Some(slot) = left.get_mut(j) {
            *slot = lj;
        }
        let rj = knots.get(span + j).map_or(0.0, |&k| k - tc);
        if let Some(slot) = right.get_mut(j) {
            *slot = rj;
        }
        let mut saved = 0.0;
        for r in 0..j {
            let r_val = right.get(r + 1).copied().unwrap_or(0.0);
            let l_val = left.get(j - r).copied().unwrap_or(0.0);
            let denom = r_val + l_val;
            ndu_set(&mut ndu, j, r, denom);
            let temp = if denom != 0.0 {
                ndu_get(&ndu, r, j - 1) / denom
            } else {
                0.0
            };
            ndu_set(&mut ndu, r, j, saved + r_val * temp);
            saved = l_val * temp;
        }
        ndu_set(&mut ndu, j, j, saved);
    }
    let max_k = 2.min(p);
    let mut ders = [vec![0.0_f64; m], vec![0.0_f64; m], vec![0.0_f64; m]];
    for (j, slot) in ders[0].iter_mut().enumerate().take(p + 1) {
        *slot = ndu_get(&ndu, j, p);
    }
    let mut a_prev = vec![0.0_f64; m];
    let mut a_curr = vec![0.0_f64; m];
    for r in 0..=p {
        if let Some(slot) = a_prev.get_mut(0) {
            *slot = 1.0;
        }
        for k in 1..=max_k {
            let mut d = 0.0;
            let rk = r as isize - k as isize;
            let pk = (p - k) as isize;
            if r >= k {
                let denom = ndu_get(&ndu, (pk + 1) as usize, rk as usize);
                let val_a = if denom != 0.0 {
                    a_prev.first().copied().unwrap_or(0.0) / denom
                } else {
                    0.0
                };
                if let Some(slot) = a_curr.get_mut(0) {
                    *slot = val_a;
                }
                d = val_a * ndu_get(&ndu, rk as usize, pk as usize);
            }
            let j1 = if rk >= -1 { 1usize } else { (-rk) as usize };
            let j2 = if (r as isize - 1) <= pk { k - 1 } else { p - r };
            for j in j1..=j2 {
                let denom = ndu_get(&ndu, (pk + 1) as usize, (rk + j as isize) as usize);
                let val_a = if denom != 0.0 {
                    (a_prev.get(j).copied().unwrap_or(0.0)
                        - a_prev.get(j - 1).copied().unwrap_or(0.0))
                        / denom
                } else {
                    0.0
                };
                if let Some(slot) = a_curr.get_mut(j) {
                    *slot = val_a;
                }
                d += val_a * ndu_get(&ndu, (rk + j as isize) as usize, pk as usize);
            }
            if (r as isize) <= pk {
                let denom = ndu_get(&ndu, (pk + 1) as usize, r);
                let val_a = if denom != 0.0 {
                    -a_prev.get(k - 1).copied().unwrap_or(0.0) / denom
                } else {
                    0.0
                };
                if let Some(slot) = a_curr.get_mut(k) {
                    *slot = val_a;
                }
                d += val_a * ndu_get(&ndu, r, pk as usize);
            }
            if let Some(slot) = ders.get_mut(k).and_then(|row| row.get_mut(r)) {
                *slot = d;
            }
            std::mem::swap(&mut a_prev, &mut a_curr);
        }
    }
    let mut r_fac = p as f64;
    for k in 1..=max_k {
        if let Some(row) = ders.get_mut(k) {
            for slot in row.iter_mut().take(p + 1) {
                *slot *= r_fac;
            }
        }
        r_fac *= (p - k) as f64;
    }
    for (j, ((&v0, &v1), &v2)) in ders[0]
        .iter()
        .zip(ders[1].iter())
        .zip(ders[2].iter())
        .take(p + 1)
        .enumerate()
    {
        let idx = span - p + j;
        if let Some(slot) = val.get_mut(idx) {
            *slot = v0;
        }
        if let Some(slot) = d1.get_mut(idx) {
            *slot = v1;
        }
        if let Some(slot) = d2.get_mut(idx) {
            *slot = v2;
        }
    }
    (val, d1, d2)
}

fn control_count(knots: &[f64], degree: usize) -> Option<usize> {
    knots.len().checked_sub(degree + 1)
}

/// Whether `knots` is a well-formed clamped B-spline knot vector of `degree`:
/// finite, non-decreasing, at least `degree + 1` repeats at each end, and a
/// non-empty parameter range.
fn valid_knots(knots: &[f64], degree: usize) -> bool {
    if knots.len() < 2 * (degree + 1) || knots.iter().any(|knot| !knot.is_finite()) {
        return false;
    }
    if knots.iter().zip(knots.iter().skip(1)).any(|(&a, &b)| a > b) {
        return false;
    }
    let Some(&low) = knots.get(degree) else {
        return false;
    };
    let Some(high_idx) = knots.len().checked_sub(degree + 1) else {
        return false;
    };
    let Some(&high) = knots.get(high_idx) else {
        return false;
    };
    if !high.gt(&low) {
        return false;
    }
    knots
        .get(..=degree)
        .is_some_and(|head| head.iter().all(|knot| *knot == low))
        && knots
            .get(high_idx..)
            .is_some_and(|tail| tail.iter().all(|knot| *knot == high))
}

/// Stable identity of one authoritative smooth carrier within a [`LeafBoundary`].
///
/// Multiple topological faces (for example, single-span loft quads belonging to
/// one smooth `C¹+` loft strip in M1, or disconnected trimmed faces sharing a
/// carrier in M3) may carry the same `CarrierId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CarrierId(pub u32);

/// How a face's vertices project into its shared carrier's flat 2D coordinate
/// frame for Certified Seam Quotient merging and non-folding 2D CDT.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CarrierProjection {
    /// Affine map of face-local `[0, 1]^2` into `[lo[0], hi[0]] x [lo[1], hi[1]]`.
    SpanUv {
        /// Lower-left corner `(u_min, v_min)` in global carrier UV space.
        lo: [f64; 2],
        /// Upper-right corner `(u_max, v_max)` in global carrier UV space.
        hi: [f64; 2],
    },
    /// Exact orthogonal projection onto a shared planar frame `(origin, e1, e2)`.
    PlanarFrame {
        /// Reference point on the plane.
        origin: [f64; 3],
        /// First unit basis vector lying in the plane.
        e1: [f64; 3],
        /// Second unit basis vector lying in the plane, orthogonal to `e1`.
        e2: [f64; 3],
    },
}

/// Parameter-space UV loops for interior holes.
pub type HoleUvLoops = Vec<Vec<[f64; 2]>>;

/// Input descriptor for minting a (possibly multi-loop or carrier-tagged) face
/// inside [`LeafBoundary::from_face_inputs`].
#[derive(Clone, Debug)]
pub struct LeafFaceInput {
    /// Outer boundary loop (CCW in face orientation): vertex indices.
    pub loop_: Vec<usize>,
    /// Carrier class of each outer loop edge (aligned with `loop_`).
    pub carriers: Vec<CarrierClass>,
    /// Interior hole loops (CW relative to outer, pairwise disjoint, strictly inside outer).
    pub holes: Vec<Vec<usize>>,
    /// Carrier class of each hole edge (aligned with `holes`).
    pub hole_carriers: Vec<Vec<CarrierClass>>,
    /// Authored rational control net, when present.
    pub net: Option<RationalNet>,
    /// Explicit 2D carrier UV polygon for `loop_` (empty when absent).
    pub outer_uv: Vec<[f64; 2]>,
    /// Parameter-space UV loops for `holes`, aligned with `holes` (empty when absent).
    pub hole_uvs: HoleUvLoops,
    /// Shared smooth carrier identity within the leaf, when present.
    pub carrier_id: Option<CarrierId>,
    /// Projection mapping this face's vertices into its shared carrier's 2D frame.
    pub span_uv_domain: Option<CarrierProjection>,
}

/// One certified boundary face of a leaf: its outward-ordered outer vertex
/// loop, optional interior hole loops, the carrier class of each loop edge
/// (edge `i` runs from `loop_[i]` to `loop_[i + 1]`), the authored rational
/// control net when R1 could author one, and an optional shared [`CarrierId`].
/// Two faces that share an authored edge share its vertices; identity is by
/// vertex index (D7), never a coordinate tolerance.
#[derive(Clone, Debug, PartialEq)]
pub struct LeafFace {
    loop_: Vec<usize>,
    carriers: Vec<CarrierClass>,
    holes: Vec<Vec<usize>>,
    hole_carriers: Vec<Vec<CarrierClass>>,
    net: Option<RationalNet>,
    outer_uv: Vec<[f64; 2]>,
    hole_uvs: HoleUvLoops,
    carrier_id: Option<CarrierId>,
    span_uv_domain: Option<CarrierProjection>,
}

impl LeafFace {
    /// The certified outer face loop: vertex indices into the boundary's vertex list.
    ///
    /// Prefer [`Self::outer_loop`], [`Self::all_loops`], or [`Self::single_loop`]
    /// in new code so callers cannot silently ignore [`Self::holes`].
    pub fn loop_(&self) -> &[usize] {
        &self.loop_
    }

    /// Explicit accessor for the outer boundary loop (does not include [`Self::holes`]).
    pub fn outer_loop(&self) -> &[usize] {
        &self.loop_
    }

    /// Returns the single boundary loop only if the face has zero interior holes.
    /// Callers that require a simply-connected face should use this instead of
    /// [`Self::loop_`] so holes are never silently dropped.
    pub fn single_loop(&self) -> Option<&[usize]> {
        self.holes.is_empty().then_some(self.loop_.as_slice())
    }

    /// Whether this face carries one or more interior hole loops.
    pub fn has_holes(&self) -> bool {
        !self.holes.is_empty()
    }

    /// The carrier class of each outer loop edge, in loop order.
    pub fn carriers(&self) -> &[CarrierClass] {
        &self.carriers
    }

    /// Interior hole loops (each a vertex-index cycle oriented opposite to `loop_`).
    pub fn holes(&self) -> &[Vec<usize>] {
        &self.holes
    }

    /// Carrier classes of each interior hole loop, aligned with [`Self::holes`].
    pub fn hole_carriers(&self) -> &[Vec<CarrierClass>] {
        &self.hole_carriers
    }

    /// Explicit 2D carrier UV polygon for the outer loop, when present (empty otherwise).
    pub fn outer_uv(&self) -> &[[f64; 2]] {
        &self.outer_uv
    }

    /// Parameter-space UV loops for interior holes, aligned with [`Self::holes`]
    /// when present (empty otherwise).
    pub fn hole_uvs(&self) -> &[Vec<[f64; 2]>] {
        &self.hole_uvs
    }

    /// Shared smooth carrier identity within the owning leaf, when tagged.
    pub const fn carrier_id(&self) -> Option<CarrierId> {
        self.carrier_id
    }

    /// Projection mapping this face's vertices into its shared carrier's 2D frame, when tagged.
    pub const fn span_uv_domain(&self) -> Option<CarrierProjection> {
        self.span_uv_domain
    }

    /// Iterates the outer loop followed by every interior hole loop.
    pub fn all_loops(&self) -> impl Iterator<Item = &[usize]> {
        std::iter::once(self.loop_.as_slice()).chain(self.holes.iter().map(Vec::as_slice))
    }

    /// The authored rational control net, when the recipe's data determines it.
    /// A spline carrier whose source curve is recorded only as interpolation
    /// samples has no net here: the missing rational data is named at R2 rather
    /// than re-derived by sampling (D9).
    pub fn net(&self) -> Option<&RationalNet> {
        self.net.as_ref()
    }

    /// The number of outer loop half-edges.
    pub fn len(&self) -> usize {
        self.loop_.len()
    }

    /// Whether the face has no half-edges (never true for a minted boundary).
    pub fn is_empty(&self) -> bool {
        self.loop_.is_empty()
    }

    /// Whether every outer and hole loop edge is a straight line. The corner
    /// hull of such a face is its exact image.
    fn is_line_only(&self) -> bool {
        self.carriers
            .iter()
            .chain(self.hole_carriers.iter().flatten())
            .all(|carrier| *carrier == CarrierClass::Line)
    }
}

/// A tight oriented slab enclosing a face whose geometry is exact-enclosed
/// (planar polygon or positive-weight rational net). Every point of the face
/// lies in `[min_d, max_d]` along unit `normal`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FaceSlab {
    pub(crate) normal: [f64; 3],
    pub(crate) min_d: f64,
    pub(crate) max_d: f64,
    pub(crate) scale: f64,
}

type AnalyticOnceCell =
    std::sync::OnceLock<Result<carrier_analytic::LeafModel, carrier_analytic::AnalyticErr>>;
type AnalyticCacheCell = std::sync::Arc<AnalyticOnceCell>;
type SlabCacheCell = std::sync::Arc<std::sync::OnceLock<Vec<Option<FaceSlab>>>>;
type SpanIndexSlot = Option<std::sync::Arc<super::carrier_spline::SpanIndex>>;
type SpanIndexCacheCell = std::sync::Arc<std::sync::OnceLock<Vec<SpanIndexSlot>>>;

/// Purely derived, lazily populated caches on an immutable [`LeafBoundary`].
/// Transparent to equality so two boundaries with identical geometry compare equal.
#[derive(Clone, Default)]
struct BoundaryCache {
    has_spline: bool,
    has_uncarried_spline: bool,
    analytic: AnalyticCacheCell,
    slabs: SlabCacheCell,
    span_indices: SpanIndexCacheCell,
}

impl fmt::Debug for BoundaryCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BoundaryCache")
            .field("has_spline", &self.has_spline)
            .finish()
    }
}

impl PartialEq for BoundaryCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

/// The certified boundary geometry of one built leaf (R1's authored `K`,
/// carried across the crate seam by value). The vertices and authored face
/// loops are what R2's broadphase and R3's split consume; the digest on
/// [`LeafSolid`] remains the identity, and this is the geometry that identity
/// names.
///
/// Fields are private and the only constructor is [`LeafBoundary::from_parts`],
/// which runs the incidence audit: a caller cannot mint an open or
/// inconsistently oriented boundary.
#[derive(Clone, Debug, PartialEq)]
pub struct LeafBoundary {
    vertices: Vec<[f64; 3]>,
    faces: Vec<LeafFace>,
    /// The face-enclosure audit trail: one recorded note for every face whose
    /// box is only the defensive corner-vertex hull (neither a carried
    /// rational control net nor an exact all-Line loop), so an undecidable
    /// enclosure is never silent.
    enclosure_notes: Vec<String>,
    cache: BoundaryCache,
}

type SimpleFaceSpec = (Vec<usize>, Vec<CarrierClass>);
type NetFaceSpec = (Vec<usize>, Vec<CarrierClass>, Option<RationalNet>);
type GradedCellGeom = (Vec<[f64; 3]>, Vec<Vec<usize>>, Vec<u64>);

impl LeafBoundary {
    /// The producer-only constructor (R1 `build_leaf`, from its authored `K`).
    ///
    /// `faces` are `(vertex loop, carrier of each loop edge)` pairs. The
    /// incidence audit runs here: every loop has at least three distinct-index
    /// half-edges in range, the carrier list aligns with the loop, and every
    /// undirected edge is used exactly twice - once in each direction. Any
    /// failure returns `None`: a forged open or wrongly-oriented boundary
    /// cannot be minted.
    #[doc(hidden)]
    pub fn from_parts(vertices: Vec<[f64; 3]>, faces: Vec<SimpleFaceSpec>) -> Option<Self> {
        Self::from_parts_with_nets(
            vertices,
            faces
                .into_iter()
                .map(|(loop_, carriers)| (loop_, carriers, None))
                .collect(),
        )
    }

    /// The producer-only constructor that also carries the authored rational
    /// control net of a face (RZ-39). The net, when present, must name the same
    /// loop: its `loop_uv` list has one parameter pair per loop vertex. All
    /// other admission rules are those of [`LeafBoundary::from_parts`].
    #[doc(hidden)]
    pub fn from_parts_with_nets(vertices: Vec<[f64; 3]>, faces: Vec<NetFaceSpec>) -> Option<Self> {
        let inputs = faces
            .into_iter()
            .map(|(loop_, carriers, net)| LeafFaceInput {
                loop_,
                carriers,
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            })
            .collect();
        Self::from_face_inputs(vertices, inputs)
    }

    /// Producer-only constructor supporting multi-loop faces (`outer` + `holes`),
    /// optional hole parameter loops, and shared [`CarrierId`] tags (M1).
    ///
    /// Enforces the exact same incidence audit across ALL loops (outer and hole):
    /// every loop has at least three distinct-index half-edges in range, carriers
    /// align with loops, and every undirected edge is used exactly twice — once
    /// in each direction.
    #[doc(hidden)]
    pub fn from_face_inputs(vertices: Vec<[f64; 3]>, faces: Vec<LeafFaceInput>) -> Option<Self> {
        let mut boundary = LeafBoundary {
            vertices,
            faces: Vec::new(),
            enclosure_notes: Vec::new(),
            cache: BoundaryCache::default(),
        };
        let mut has_spline = false;
        let mut has_uncarried_spline = false;
        for input in faces {
            let LeafFaceInput {
                loop_,
                carriers,
                holes,
                hole_carriers,
                net,
                outer_uv,
                hole_uvs,
                carrier_id,
                span_uv_domain,
            } = input;
            if loop_.len() < 3 || carriers.len() != loop_.len() {
                return None;
            }
            if !outer_uv.is_empty() && outer_uv.len() != loop_.len() {
                return None;
            }
            if holes.len() != hole_carriers.len() {
                return None;
            }
            if !hole_uvs.is_empty() && hole_uvs.len() != holes.len() {
                return None;
            }
            if net
                .as_ref()
                .is_some_and(|net| net.loop_uv().len() != loop_.len())
            {
                return None;
            }
            for &vertex in &loop_ {
                if vertex >= boundary.vertices.len() {
                    return None;
                }
            }
            for (h_idx, (hole, h_carriers)) in holes.iter().zip(hole_carriers.iter()).enumerate() {
                if hole.len() < 3 || h_carriers.len() != hole.len() {
                    return None;
                }
                if !hole_uvs.is_empty()
                    && hole_uvs.get(h_idx).is_none_or(|uv| uv.len() != hole.len())
                {
                    return None;
                }
                for &vertex in hole {
                    if vertex >= boundary.vertices.len() {
                        return None;
                    }
                }
            }
            if carriers
                .iter()
                .chain(hole_carriers.iter().flatten())
                .any(|c| *c == CarrierClass::Spline)
            {
                has_spline = true;
                if net.is_none() {
                    has_uncarried_spline = true;
                }
            }
            boundary.faces.push(LeafFace {
                loop_,
                carriers,
                holes,
                hole_carriers,
                net,
                outer_uv,
                hole_uvs,
                carrier_id,
                span_uv_domain,
            });
        }
        if boundary.faces.is_empty() || !boundary.audit() {
            return None;
        }
        boundary.enclosure_notes = boundary.record_enclosure_notes();
        boundary.cache.has_spline = has_spline;
        boundary.cache.has_uncarried_spline = has_uncarried_spline;
        Some(boundary)
    }

    /// Whether any face of this boundary carries a [`CarrierClass::Spline`] edge.
    pub fn has_spline(&self) -> bool {
        self.cache.has_spline
    }

    /// Whether any spline-tagged face of this boundary lacks a rational control net.
    pub fn has_uncarried_spline(&self) -> bool {
        self.cache.has_uncarried_spline
    }

    pub(crate) fn analytic_cache(&self) -> &AnalyticOnceCell {
        &self.cache.analytic
    }

    /// Lazily computed oriented slab for each face (exact-enclosed faces only).
    pub(crate) fn face_slabs(&self) -> &[Option<FaceSlab>] {
        self.cache.slabs.get_or_init(|| {
            self.faces
                .iter()
                .map(|face| self.compute_face_slab(face))
                .collect()
        })
    }

    fn compute_face_slab(&self, face: &LeafFace) -> Option<FaceSlab> {
        let exact_enclosed = match face.net.as_ref() {
            Some(net) => {
                !net.points().is_empty()
                    && net.weights().len() == net.points().len()
                    && net.weights().iter().all(|&w| w > 0.0 && w.is_finite())
            }
            None => face.is_line_only(),
        };
        if !exact_enclosed {
            return None;
        }
        let loop_ = &face.loop_;
        let n = loop_.len();
        if n < 3 {
            return None;
        }
        let mut normal = [0.0f64; 3];
        for (&vi_a, &vi_b) in loop_.iter().zip(loop_.iter().cycle().skip(1)) {
            let a = *self.vertices.get(vi_a)?;
            let b = *self.vertices.get(vi_b)?;
            normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
            normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
            normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        if !(len > 1.0e-15 && len.is_finite()) {
            return None;
        }
        let normal = [normal[0] / len, normal[1] / len, normal[2] / len];
        let mut min_d = f64::INFINITY;
        let mut max_d = f64::NEG_INFINITY;
        let mut scale = 0.0f64;
        let mut push_pt = |p: [f64; 3]| {
            let d = p[0] * normal[0] + p[1] * normal[1] + p[2] * normal[2];
            min_d = min_d.min(d);
            max_d = max_d.max(d);
            scale = scale.max(p[0].abs()).max(p[1].abs()).max(p[2].abs());
        };
        for lp in face.all_loops() {
            for &vi in lp {
                push_pt(*self.vertices.get(vi)?);
            }
        }
        if let Some(net) = face.net.as_ref() {
            for &p in net.points() {
                push_pt(p);
            }
        }
        if !(min_d.is_finite() && max_d.is_finite()) {
            return None;
        }
        Some(FaceSlab {
            normal,
            min_d,
            max_d,
            scale,
        })
    }

    /// Conservative separating-slab test: returns `true` only when the convex
    /// hulls of `face_a` (on `self`) and `face_b` (on `other`) are strictly
    /// separated along either face's slab normal by more than safety slack.
    pub(crate) fn faces_slab_disjoint(
        &self,
        face_a: usize,
        other: &LeafBoundary,
        face_b: usize,
    ) -> bool {
        let Some(slab_a) = self.face_slabs().get(face_a).copied().flatten() else {
            return false;
        };
        let Some(slab_b) = other.face_slabs().get(face_b).copied().flatten() else {
            return false;
        };
        let separated = |slab: FaceSlab, target: &LeafBoundary, target_face_idx: usize| -> bool {
            let Some(tf) = target.faces.get(target_face_idx) else {
                return false;
            };
            let n = slab.normal;
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for lp in tf.all_loops() {
                for &vi in lp {
                    let Some(&p) = target.vertices.get(vi) else {
                        return false;
                    };
                    let d = p[0] * n[0] + p[1] * n[1] + p[2] * n[2];
                    lo = lo.min(d);
                    hi = hi.max(d);
                }
            }
            if let Some(net) = tf.net.as_ref() {
                for &p in net.points() {
                    let d = p[0] * n[0] + p[1] * n[1] + p[2] * n[2];
                    lo = lo.min(d);
                    hi = hi.max(d);
                }
            }
            let tol = 1.0e-6 * (1.0 + slab.scale.max(slab_b.scale).max(slab_a.scale));
            hi < slab.min_d - tol || lo > slab.max_d + tol
        };
        separated(slab_a, other, face_b) || separated(slab_b, self, face_a)
    }

    /// Lazily built [`SpanIndex`] for each multi-span rational-net face.
    /// Single-span faces store `None` so analytic and legacy single-span leaves
    /// pay zero construction cost.
    pub(crate) fn face_span_indices(&self) -> &[SpanIndexSlot] {
        self.cache.span_indices.get_or_init(|| {
            self.faces
                .iter()
                .enumerate()
                .map(|(idx, face)| {
                    let net = face.net.as_ref()?;
                    let (du, dv) = net.degrees();
                    let is_multispan =
                        net.knots_u().len() > 2 * (du + 1) || net.knots_v().len() > 2 * (dv + 1);
                    if !is_multispan {
                        return None;
                    }
                    let cid = face.carrier_id.unwrap_or(CarrierId(idx as u32));
                    super::carrier_spline::SpanIndex::from_net(cid, net).map(std::sync::Arc::new)
                })
                .collect()
        })
    }

    /// Hierarchical Span-BVH + [`FaceSlab`] culling for multi-span rational-net
    /// face pairs (M2 §9.2). Returns `true` only when both faces carry a
    /// positive-weight multi-span [`SpanIndex`] and coupled BVH traversal proves
    /// zero active span pairs survive.
    pub(crate) fn faces_span_bvh_disjoint(
        &self,
        face_a: usize,
        other: &LeafBoundary,
        face_b: usize,
    ) -> bool {
        if !self.cache.has_spline || !other.cache.has_spline {
            return false;
        }
        let Some(idx_a) = self
            .face_span_indices()
            .get(face_a)
            .and_then(|o| o.as_ref())
        else {
            return false;
        };
        let Some(idx_b) = other
            .face_span_indices()
            .get(face_b)
            .and_then(|o| o.as_ref())
        else {
            return false;
        };
        idx_a.coupled_disjoint(idx_b)
    }

    /// The boundary vertices (part-local frame; the placement is folded in by
    /// R1 before the boundary is minted).
    pub fn vertices(&self) -> &[[f64; 3]] {
        &self.vertices
    }

    /// The authored boundary faces.
    pub fn faces(&self) -> &[LeafFace] {
        &self.faces
    }

    /// The authored rational control net of one face, when R1 carried it.
    /// `None` for an out-of-range face or a face whose recipe data determines
    /// no net.
    pub fn face_net(&self, index: usize) -> Option<&RationalNet> {
        self.faces.get(index)?.net()
    }

    /// The recorded face-enclosure audit trail. A face with neither a carried
    /// rational control net nor an exact all-Line loop contributes one
    /// `undecidable-enclosure` note here: its box is the defensive corner hull
    /// and is not certified to enclose the carrier image.
    pub fn enclosure_notes(&self) -> &[String] {
        &self.enclosure_notes
    }

    /// The inclusive axis-aligned bounding box of one face, for R2's
    /// broadphase. `None` for an out-of-range face index.
    ///
    /// A face carrying a [`RationalNet`] returns the union of the exact corner
    /// hull and the outward-rounded control-net hull (the Bernstein
    /// convex-hull property encloses the authored patch), so the box only
    /// grows relative to the corner-only screen. An all-Line face keeps the
    /// exact corner hull. Any other face falls back to the corner hull and
    /// records an `undecidable-enclosure` note in [`Self::enclosure_notes`].
    pub fn face_bbox(&self, index: usize) -> Option<[[f64; 3]; 2]> {
        let face = self.faces.get(index)?;
        let [mut lo, mut hi] = self.corner_hull(face)?;
        if let Some(net) = face.net.as_ref() {
            if let Some([net_lo, net_hi]) = net.control_net_enclosure() {
                for ((lo_axis, hi_axis), (&net_lo_axis, &net_hi_axis)) in lo
                    .iter_mut()
                    .zip(hi.iter_mut())
                    .zip(net_lo.iter().zip(net_hi.iter()))
                {
                    *lo_axis = (*lo_axis).min(net_lo_axis);
                    *hi_axis = (*hi_axis).max(net_hi_axis);
                }
            }
        }
        Some([lo, hi])
    }

    /// The exact min/max hull of the face's authored loop vertices (outer and holes).
    fn corner_hull(&self, face: &LeafFace) -> Option<[[f64; 3]; 2]> {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for lp in face.all_loops() {
            for &vertex in lp {
                let point = self.vertices.get(vertex)?;
                for ((lo_axis, hi_axis), &coordinate) in
                    lo.iter_mut().zip(hi.iter_mut()).zip(point.iter())
                {
                    *lo_axis = (*lo_axis).min(coordinate);
                    *hi_axis = (*hi_axis).max(coordinate);
                }
            }
        }
        Some([lo, hi])
    }

    /// The defensive enclosure records: every face whose box is only the
    /// corner-vertex hull because it carries neither a rational net nor an
    /// exact all-Line loop.
    fn record_enclosure_notes(&self) -> Vec<String> {
        self.faces
            .iter()
            .enumerate()
            .filter(|(_, face)| face.net.is_none() && !face.is_line_only())
            .map(|(index, _)| {
                format!(
                    "face {index}: undecidable-enclosure: no rational control net and a non-line carrier; the corner-vertex hull is not certified to enclose the carrier image"
                )
            })
            .collect()
    }

    /// The boundary-closure / orientation incidence audit: every undirected
    /// edge is used exactly twice and exactly once in each direction.
    fn audit(&self) -> bool {
        type EdgeUseMap = rustc_hash::FxHashMap<(usize, usize), (u32, u32)>;
        let mut uses: EdgeUseMap = rustc_hash::FxHashMap::with_capacity_and_hasher(
            self.faces.len() * 2,
            Default::default(),
        );
        for face in &self.faces {
            for lp in face.all_loops() {
                for (&a, &b) in lp.iter().zip(lp.iter().cycle().skip(1)) {
                    if a == b {
                        return false;
                    }
                    let (key, forward) = if a <= b {
                        ((a, b), true)
                    } else {
                        ((b, a), false)
                    };
                    let entry = uses.entry(key).or_insert((0, 0));
                    entry.0 += 1;
                    if forward {
                        entry.1 += 1;
                    }
                }
            }
        }
        uses.values()
            .all(|&(count, forward)| count == 2 && forward == 1)
    }
}

/// A built leaf solid (R1 output, `build_leaf`). The `witness` is the content
/// digest of the authored `K` - the identity that pins the produced object -
/// and `boundary` is the certified geometry R2-R6 consume. Fields are private
/// and the constructor is producer-only.
#[derive(Clone, Debug, PartialEq)]
pub struct LeafSolid {
    witness: u64,
    boundary: LeafBoundary,
}

impl LeafSolid {
    /// The producer-only constructor (R1 `build_leaf`): the identity digest
    /// together with the certified boundary. The boundary is minted only by
    /// [`LeafBoundary::from_parts`], so this value cannot carry un-audited
    /// geometry.
    #[doc(hidden)]
    pub fn from_boundary(witness: u64, boundary: LeafBoundary) -> Self {
        Self { witness, boundary }
    }

    /// The identity digest of the built leaf (read-only; never a constructor).
    pub const fn witness(&self) -> u64 {
        self.witness
    }

    /// The certified boundary geometry (read-only; never a constructor).
    pub fn boundary(&self) -> &LeafBoundary {
        &self.boundary
    }
}

// ---------------------------------------------------------------------------
// R2's output: the certified contacts, carrying the regular-chart certificates.
// ---------------------------------------------------------------------------

/// The existence-uniqueness witness of one regular chart (adjudication P2.1):
/// the certified centre, the box half-widths, and the strict contraction
/// constant `q < 1` of the Banach self-map `G_t(y) = y - A^-1 F(t, y)`. A
/// contraction strictly below one certifies a unique zero for every parameter
/// value in the chart's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UniquenessWitness {
    center: [f64; 3],
    radius: [f64; 3],
    contraction: f64,
}

impl UniquenessWitness {
    /// The producer-only constructor (R2). Returns `None` unless the centre
    /// and radius are finite, the radius is positive, and the contraction is a
    /// finite constant in `[0, 1)` - a non-contracting self-map certifies no
    /// uniqueness.
    #[doc(hidden)]
    pub fn certified(center: [f64; 3], radius: [f64; 3], contraction: f64) -> Option<Self> {
        let finite = center.iter().all(|c| c.is_finite())
            && radius.iter().all(|c| c.is_finite() && *c > 0.0)
            && contraction.is_finite()
            && (0.0..1.0).contains(&contraction);
        if finite {
            Some(Self {
                center,
                radius,
                contraction,
            })
        } else {
            None
        }
    }

    /// The certified centre of the unique zero.
    pub const fn center(&self) -> [f64; 3] {
        self.center
    }

    /// The certified box half-widths (positive, finite).
    pub const fn radius(&self) -> [f64; 3] {
        self.radius
    }

    /// The strict contraction constant `q < 1`.
    pub const fn contraction(&self) -> f64 {
        self.contraction
    }
}

/// One certified boundary incidence of a regular chart (adjudication P4.1): the
/// chart's entry/exit face on its cell boundary, named by the face axis and the
/// side sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundaryIncidence {
    face: u8,
    side: i8,
}

impl BoundaryIncidence {
    /// The producer-only constructor (R2). `axis` is the boundary face axis
    /// (`0..3`); `side` is `-1` for the lower face and `+1` for the upper one.
    #[doc(hidden)]
    pub fn at(axis: u8, side: i8) -> Option<Self> {
        if axis < 3 && (side == -1 || side == 1) {
            Some(Self { face: axis, side })
        } else {
            None
        }
    }

    /// The boundary face axis (`0..3`).
    pub const fn axis(&self) -> u8 {
        self.face
    }

    /// The side sign (`-1` lower, `+1` upper).
    pub const fn side(&self) -> i8 {
        self.side
    }
}

/// The identity of one face-domain boundary edge of one authored face (TT-1B,
/// theory §10): the owning leaf and face, the face parameter axis (`0` or `1`)
/// and the side sign (`-1` lower, `+1` upper). The edge's boundary coordinate
/// is `0.0` on the lower side and `1.0` on the upper side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BoundaryEdge {
    leaf: usize,
    face: u32,
    axis: u8,
    side: i8,
}

impl BoundaryEdge {
    /// The producer-only constructor (the census' restricted-root refinement).
    /// Returns `None` unless the axis names a face parameter (`0` or `1`) and
    /// the side is one of the two boundary signs.
    #[doc(hidden)]
    pub fn new(leaf: usize, face: u32, axis: u8, side: i8) -> Option<Self> {
        if axis < 2 && (side == -1 || side == 1) {
            Some(Self {
                leaf,
                face,
                axis,
                side,
            })
        } else {
            None
        }
    }

    /// The owning leaf index.
    pub const fn leaf(&self) -> usize {
        self.leaf
    }

    /// The owning face id within the leaf.
    pub const fn face(&self) -> u32 {
        self.face
    }

    /// The face parameter axis (`0` or `1`).
    pub const fn axis(&self) -> u8 {
        self.axis
    }

    /// The side sign (`-1` lower, `+1` upper).
    pub const fn side(&self) -> i8 {
        self.side
    }

    /// The fixed boundary coordinate of the edge (`0.0` lower, `1.0` upper).
    pub const fn boundary_value(&self) -> f64 {
        if self.side < 0 {
            0.0
        } else {
            1.0
        }
    }
}

/// The typed reason a boundary-adjacent chain end could not be refined to a
/// restricted-root certificate (TT-1B §10). A fallback records one of these;
/// it never guesses an edge or a root.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RestrictionFailure {
    /// The chain end carries no accepted parameter enclosure to restrict.
    MissingParameterEnclosure,
    /// The end's footprint is not a finite ordered parameter box.
    DegenerateFootprint,
    /// The owning face has no exact carrier patch to restrict.
    MissingCarrierPatch,
    /// The edge restriction is a constant (or otherwise non-isolable) system.
    DegenerateRestriction,
    /// The landed 1D isolator found no root inside the endpoint footprint.
    NoIsolatedRoot,
    /// More than one isolated root falls inside the endpoint footprint.
    MultipleRoots,
    /// The isolated root or its chain coordinates are not finite.
    NonFiniteRoot,
    /// The certificate constructor rejected the assembled coordinates.
    CertificateRejected,
}

impl RestrictionFailure {
    /// The stable label recorded in the census fallback reason histogram.
    pub const fn label(self) -> &'static str {
        match self {
            Self::MissingParameterEnclosure => "missing-parameter-enclosure",
            Self::DegenerateFootprint => "degenerate-footprint",
            Self::MissingCarrierPatch => "missing-carrier-patch",
            Self::DegenerateRestriction => "degenerate-restriction",
            Self::NoIsolatedRoot => "no-isolated-root",
            Self::MultipleRoots => "multiple-roots",
            Self::NonFiniteRoot => "non-finite-root",
            Self::CertificateRejected => "certificate-rejected",
        }
    }
}

/// One restricted-root certificate of a boundary-adjacent chain end (TT-1B,
/// theory §10 / the RZ-62 PS-1 refinement): the exact edge identity, the
/// isolated root's interval in the edge parameter, the same root in the chain's
/// four-parameter coordinates, and the endpoint footprint projection the root
/// was restricted against.
#[derive(Clone, Debug, PartialEq)]
pub struct RestrictedRootCertificate {
    edge: BoundaryEdge,
    edge_parameter: [f64; 2],
    footprint_projection: [f64; 2],
    chain_parameters: [[f64; 2]; 4],
}

impl RestrictedRootCertificate {
    /// The producer-only constructor. Returns `None` unless every interval is
    /// finite and ordered, every chain coordinate lies in `[0, 1]`, the edge's
    /// fixed coordinate lies inside the chain's edge-axis interval, and the
    /// isolated root interval contains the footprint projection's centre (a
    /// root that does not meet the chart's own footprint projection is
    /// rejected as corrupted, never recorded).
    #[doc(hidden)]
    pub fn from_parts(
        edge: BoundaryEdge,
        edge_parameter: [f64; 2],
        footprint_projection: [f64; 2],
        chain_parameters: [[f64; 2]; 4],
    ) -> Option<Self> {
        if !valid_unit_interval(edge_parameter)
            || !valid_unit_interval(footprint_projection)
            || !chain_parameters.iter().copied().all(valid_unit_interval)
        {
            return None;
        }
        let fixed = edge.boundary_value();
        let edge_axis = edge.axis() as usize;
        let edge_interval = chain_parameters.get(edge_axis)?;
        if !(edge_interval[0]..=edge_interval[1]).contains(&fixed) {
            return None;
        }
        let centre = 0.5 * footprint_projection[0] + 0.5 * footprint_projection[1];
        if !(edge_parameter[0]..=edge_parameter[1]).contains(&centre) {
            return None;
        }
        if edge_parameter[1] < footprint_projection[0]
            || footprint_projection[1] < edge_parameter[0]
        {
            return None;
        }
        Some(Self {
            edge,
            edge_parameter,
            footprint_projection,
            chain_parameters,
        })
    }

    /// The certified edge identity.
    pub const fn edge(&self) -> BoundaryEdge {
        self.edge
    }

    /// The isolated root's interval in the edge parameter.
    pub const fn edge_parameter(&self) -> [f64; 2] {
        self.edge_parameter
    }

    /// The isolated root's interval in the edge parameter.
    pub const fn root_interval(&self) -> [f64; 2] {
        self.edge_parameter
    }

    /// The endpoint footprint's projection along the edge parameter, which the
    /// root interval was tested against.
    pub const fn footprint_projection(&self) -> [f64; 2] {
        self.footprint_projection
    }

    /// The root's coordinates in the chain's four parameters `(u, v, s, t)`.
    pub const fn chain_parameters(&self) -> &[[f64; 2]; 4] {
        &self.chain_parameters
    }

    /// The side sign of the edge (`-1` lower, `+1` upper).
    pub const fn side(&self) -> i8 {
        self.edge.side()
    }
}

/// Whether an interval is finite, ordered and inside the unit parameter square.
fn valid_unit_interval(interval: [f64; 2]) -> bool {
    interval[0].is_finite()
        && interval[1].is_finite()
        && interval[0] <= interval[1]
        && interval[0] >= 0.0
        && interval[1] <= 1.0
}

/// Whether a world box is a finite ordered axis-aligned enclosure.
fn valid_world_box(box_: [[f64; 3]; 2]) -> bool {
    box_[0]
        .iter()
        .zip(box_[1].iter())
        .all(|(&lo, &hi)| lo.is_finite() && hi.is_finite() && lo <= hi)
}

/// Two one-sided image enclosures of one physical trace segment (TT-1B,
/// theory §13): the census recomputes both charts' world enclosures over the
/// shared accepted parameter box and records their measured intersection. The
/// constructor refuses boxes that do not overlap, so a recorded agreement is
/// evidence, never an assertion.
#[derive(Clone, Debug, PartialEq)]
pub struct PairingRecord {
    left: [[f64; 3]; 2],
    right: [[f64; 3]; 2],
    shared: [[f64; 3]; 2],
}

impl PairingRecord {
    /// The producer-only constructor. Returns `None` unless both boxes are
    /// finite ordered world enclosures and they overlap on every axis.
    #[doc(hidden)]
    pub fn from_parts(left: [[f64; 3]; 2], right: [[f64; 3]; 2]) -> Option<Self> {
        if !valid_world_box(left) || !valid_world_box(right) {
            return None;
        }
        let mut shared = [[0.0; 3]; 2];
        let [s0, s1] = &mut shared;
        let [l_lo_arr, l_hi_arr] = left;
        let [r_lo_arr, r_hi_arr] = right;
        for ((s_lo, s_hi), ((&l_lo, &r_lo), (&l_hi, &r_hi))) in
            s0.iter_mut().zip(s1.iter_mut()).zip(
                l_lo_arr
                    .iter()
                    .zip(r_lo_arr.iter())
                    .zip(l_hi_arr.iter().zip(r_hi_arr.iter())),
            )
        {
            let lo = l_lo.max(r_lo);
            let hi = l_hi.min(r_hi);
            if lo > hi {
                return None;
            }
            *s_lo = lo;
            *s_hi = hi;
        }
        Some(Self {
            left,
            right,
            shared,
        })
    }

    /// The left face's image enclosure.
    pub const fn left_enclosure(&self) -> [[f64; 3]; 2] {
        self.left
    }

    /// The right face's image enclosure.
    pub const fn right_enclosure(&self) -> [[f64; 3]; 2] {
        self.right
    }

    /// The measured shared (intersection) world enclosure.
    pub const fn shared_enclosure(&self) -> [[f64; 3]; 2] {
        self.shared
    }
}

/// The adjudicated regular-chart certificate of one contact trace
/// (`loop/results/THEORY-ADJUDICATION-1.md` P2.1/P2.2/P4.1): the quantitative
/// implicit-function chart the R2 checker verifies from the certificate fields
/// alone. The four fields the checker needs are exposed through the accessors:
/// the transverse projection, the Jacobian interval, the existence-uniqueness
/// witness, and the boundary incidences.
#[derive(Clone, Debug, PartialEq)]
pub struct RegularChart {
    projection: u8,
    jacobian_interval: (f64, f64),
    existence: UniquenessWitness,
    boundary_incidences: Vec<BoundaryIncidence>,
}

impl RegularChart {
    /// The producer-only constructor (R2). Returns `None` unless the transverse
    /// projection is a valid coordinate axis (`0..3`), the interval enclosure of
    /// the Jacobian minor's determinant is finite and strictly excludes zero
    /// (non-singular transverse projection), and the existence-uniqueness
    /// witness is itself well formed.
    #[doc(hidden)]
    pub fn from_parts(
        projection: u8,
        jacobian_interval: (f64, f64),
        existence: UniquenessWitness,
        boundary_incidences: Vec<BoundaryIncidence>,
    ) -> Option<Self> {
        let (lo, hi) = jacobian_interval;
        let nonsingular =
            lo.is_finite() && hi.is_finite() && ((lo > 0.0 && hi > 0.0) || (lo < 0.0 && hi < 0.0));
        if projection < 3 && nonsingular {
            Some(Self {
                projection,
                jacobian_interval,
                existence,
                boundary_incidences,
            })
        } else {
            None
        }
    }

    /// The transverse projection: the coordinate axis the chart graphs over
    /// (the column dropped from the Jacobian minor).
    pub const fn projection(&self) -> u8 {
        self.projection
    }

    /// The interval enclosure of the transverse Jacobian minor's determinant.
    /// A non-singular interval (strictly excluding zero) certifies
    /// transversality.
    pub const fn jacobian_interval(&self) -> (f64, f64) {
        self.jacobian_interval
    }

    /// The existence-uniqueness witness.
    pub const fn existence(&self) -> &UniquenessWitness {
        &self.existence
    }

    /// The certified boundary incidences.
    pub fn boundary_incidences(&self) -> &[BoundaryIncidence] {
        &self.boundary_incidences
    }
}

/// The guard width that turns one accepted parameter box into its adjacency
/// guard box. Two consecutive accepted boxes are adjacent when their guard
/// boxes overlap in all four parameters: the overlap is the shared zero
/// section the theory's Compose contract asks both neighbours to cover.
const TRACE_ADJACENCY_GUARD: f64 = 1.0e-5;

/// Whether a four-parameter enclosure is a finite ordered box.
fn enclosure_valid(enclosure: [[f64; 2]; 4]) -> bool {
    enclosure.iter().all(|interval| {
        interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1]
    })
}

/// The lexicographic order key of one accepted enclosure (its four interval
/// midpoints). Pure f64 total order: no pointer, no hash, deterministic (G11).
fn enclosure_order_key(enclosure: [[f64; 2]; 4]) -> [f64; 4] {
    [
        0.5 * (enclosure[0][0] + enclosure[0][1]),
        0.5 * (enclosure[1][0] + enclosure[1][1]),
        0.5 * (enclosure[2][0] + enclosure[2][1]),
        0.5 * (enclosure[3][0] + enclosure[3][1]),
    ]
}

/// Whether two accepted boxes' guard boxes overlap in all four parameters.
fn guard_boxes_overlap(left: [[f64; 2]; 4], right: [[f64; 2]; 4]) -> bool {
    left.iter().zip(right.iter()).all(|(&l, &r)| {
        l[0] - TRACE_ADJACENCY_GUARD <= r[1] + TRACE_ADJACENCY_GUARD
            && r[0] - TRACE_ADJACENCY_GUARD <= l[1] + TRACE_ADJACENCY_GUARD
    })
}

/// The leaf kind A2 requires of every partition cell. A leaf carries exactly
/// one kind: an exclusion cell, an exact graph cell, or a typed unresolved cell
/// (a [`SampleChain`] that did not upgrade).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LeafKind {
    /// The cell is excluded by a nonvanishing witness.
    Exclude,
    /// The cell is an exact [`GraphCell`].
    Graph,
    /// The cell is typed but unresolved (A1's [`SampleChain`]).
    TypedU,
}

impl LeafKind {
    /// The stable label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Exclude => "exclude",
            Self::Graph => "graph",
            Self::TypedU => "typed-u",
        }
    }
}

/// The stored data of one uniform parameterized Krawczyk witness. The producer
/// (the B-spline carrier) computes every field with the landed interval
/// substrate; the checker recomputes the acceptance conditions from these
/// fields alone (TT-3).
#[derive(Clone, Debug, PartialEq)]
pub struct UniformKrawczykData {
    /// The continuation parameter index in `0..4` (the axis held fixed by the
    /// landed per-sample system).
    pub axis: u8,
    /// The continuation interval `[tau_lo, tau_hi]` over which the certificate
    /// holds uniformly. It is non-degenerate: a fixed-parameter sample is not a
    /// uniform witness.
    pub interval: [f64; 2],
    /// The three variable-parameter boxes, in the order of the parameters other
    /// than `axis`.
    pub variables: [[f64; 2]; 3],
    /// The Krawczyk centre in the three variable parameters.
    pub center: [f64; 3],
    /// The approximate inverse of the variable Jacobian at the centre.
    pub inverse: [[f64; 3]; 3],
    /// The interval variable Jacobian over `variables x interval`.
    pub jacobian: [[[f64; 2]; 3]; 3],
    /// The interval residual at the centre over the continuation interval.
    pub residual: [[f64; 2]; 3],
    /// The interval Krawczyk defect `I - inverse * jacobian`.
    pub defect: [[[f64; 2]; 3]; 3],
    /// The interval Krawczyk image over `variables x interval`.
    pub image: [[f64; 2]; 3],
    /// The stored contraction norm of `defect`.
    pub contraction: f64,
    /// The interval determinant of the variable Jacobian (the transversality
    /// minor).
    pub determinant: (f64, f64),
}

/// The uniform parameterized-root witness of one [`GraphCell`]: existence,
/// uniqueness and containment for every value of the continuation parameter
/// `tau` in [`Self::continuation_interval`].
///
/// A chart that cannot be upgraded to this witness stays a [`SampleChain`]; it
/// is typed, never guessed (A1).
#[derive(Clone, Debug, PartialEq)]
pub struct ParameterizedRootWitness {
    axis: u8,
    interval: [f64; 2],
    variables: [[f64; 2]; 3],
    center: [f64; 3],
    inverse: [[f64; 3]; 3],
    jacobian: [[[f64; 2]; 3]; 3],
    residual: [[f64; 2]; 3],
    defect: [[[f64; 2]; 3]; 3],
    image: [[f64; 2]; 3],
    contraction: f64,
    determinant: (f64, f64),
}

impl ParameterizedRootWitness {
    /// The producer-only constructor. Returns `None` unless the continuation
    /// interval is non-degenerate and every stored interval is finite, ordered
    /// and contained in the unit parameter domain, the contraction is strictly
    /// below one, the determinant strictly excludes zero and the image lies
    /// strictly inside the variable box.
    #[doc(hidden)]
    pub fn certified(data: UniformKrawczykData) -> Option<Self> {
        if data.axis >= 4
            || !unit_interval(data.interval)
            || data.interval[0] >= data.interval[1]
            || !data.variables.iter().copied().all(unit_interval)
            || !data
                .center
                .iter()
                .zip(data.variables.iter())
                .all(|(&value, box_)| value.is_finite() && (box_[0]..=box_[1]).contains(&value))
            || !data.inverse.iter().flatten().copied().all(f64::is_finite)
            || !data.jacobian.iter().flatten().copied().all(interval_finite)
            || !data.residual.iter().copied().all(interval_finite)
            || !data.defect.iter().flatten().copied().all(interval_finite)
            || !data.image.iter().copied().all(interval_finite)
            || !data.contraction.is_finite()
            || data.contraction < 0.0
            || data.contraction >= 1.0
            || !strictly_one_signed(data.determinant)
            || !data
                .image
                .iter()
                .zip(data.variables.iter())
                .all(|(image, variable)| image[0] > variable[0] && image[1] < variable[1])
        {
            return None;
        }
        Some(Self {
            axis: data.axis,
            interval: data.interval,
            variables: data.variables,
            center: data.center,
            inverse: data.inverse,
            jacobian: data.jacobian,
            residual: data.residual,
            defect: data.defect,
            image: data.image,
            contraction: data.contraction,
            determinant: data.determinant,
        })
    }

    /// The continuation-axis identity (`0..4`), the datum TT-2 did not store.
    pub const fn continuation_axis(&self) -> u8 {
        self.axis
    }

    /// The continuation interval over which the witness holds uniformly.
    pub const fn continuation_interval(&self) -> [f64; 2] {
        self.interval
    }

    /// The three variable-parameter boxes.
    pub const fn variables(&self) -> [[f64; 2]; 3] {
        self.variables
    }

    /// The Krawczyk centre.
    pub const fn center(&self) -> [f64; 3] {
        self.center
    }

    /// The approximate inverse of the variable Jacobian at the centre.
    pub const fn inverse(&self) -> [[f64; 3]; 3] {
        self.inverse
    }

    /// The interval variable Jacobian over `variables x interval`.
    pub const fn jacobian(&self) -> &[[[f64; 2]; 3]; 3] {
        &self.jacobian
    }

    /// The interval residual at the centre over the continuation interval.
    pub const fn residual(&self) -> &[[f64; 2]; 3] {
        &self.residual
    }

    /// The interval Krawczyk defect `I - inverse * jacobian`.
    pub const fn defect(&self) -> &[[[f64; 2]; 3]; 3] {
        &self.defect
    }

    /// The interval Krawczyk image over `variables x interval`.
    pub const fn image(&self) -> &[[f64; 2]; 3] {
        &self.image
    }

    /// The stored contraction norm.
    pub const fn contraction(&self) -> f64 {
        self.contraction
    }

    /// The interval transversality minor's determinant.
    pub const fn determinant(&self) -> (f64, f64) {
        self.determinant
    }
}

/// One sample-chain cell: a landed RZ-62 chart whose fixed-parameter Krawczyk
/// acceptance did not upgrade to a [`GraphCell`]. It carries adjacency and a
/// sampled root, never a completeness claim (A1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SampleChain {
    chart_index: usize,
}

impl SampleChain {
    /// The producer-only constructor.
    #[doc(hidden)]
    pub const fn new(chart_index: usize) -> Self {
        Self { chart_index }
    }

    /// The chart this sample chain carries.
    pub const fn chart_index(&self) -> usize {
        self.chart_index
    }
}

/// One exact graph cell: a chart upgraded by a [`ParameterizedRootWitness`].
/// Its witness stores the continuation axis and interval, so the fixed
/// parameter of the landed system is no longer lost (TT-2's recorded
/// limitation).
#[derive(Clone, Debug, PartialEq)]
pub struct GraphCell {
    chart_index: usize,
    witness: Box<ParameterizedRootWitness>,
}

impl GraphCell {
    /// The producer-only constructor.
    #[doc(hidden)]
    pub fn from_parts(chart_index: usize, witness: ParameterizedRootWitness) -> Self {
        Self {
            chart_index,
            witness: Box::new(witness),
        }
    }

    /// The chart this graph cell carries.
    pub const fn chart_index(&self) -> usize {
        self.chart_index
    }

    /// The uniform parameterized-root witness.
    pub fn witness(&self) -> &ParameterizedRootWitness {
        &self.witness
    }

    /// The continuation-axis identity.
    pub fn continuation_axis(&self) -> u8 {
        self.witness.continuation_axis()
    }

    /// The continuation interval.
    pub fn continuation_interval(&self) -> [f64; 2] {
        self.witness.continuation_interval()
    }

    /// The four-parameter chart box `(u, v, s, t)`: the three variable boxes
    /// scattered around the continuation axis, whose interval is the stored
    /// continuation interval.
    pub fn chart_box(&self) -> [[f64; 2]; 4] {
        let mut box_ = [[0.0, 0.0]; 4];
        let axis = self.witness.axis;
        let mut slot = 0;
        for (index, entry) in box_.iter_mut().enumerate() {
            if index == axis as usize {
                *entry = self.witness.interval;
            } else if let Some(variable) = self.witness.variables.get(slot) {
                *entry = *variable;
                slot += 1;
            }
        }
        box_
    }
}

/// One trace-chain cell: either an exact graph cell or a typed sample chain.
#[derive(Clone, Debug, PartialEq)]
pub enum ChainCell {
    /// The chart did not upgrade: sampled root + adjacency only (A1).
    Sample(SampleChain),
    /// The chart upgraded to a uniform graph certificate.
    Graph(GraphCell),
}

impl ChainCell {
    /// The cell's partition kind.
    pub const fn leaf_kind(&self) -> LeafKind {
        match self {
            Self::Sample(_) => LeafKind::TypedU,
            Self::Graph(_) => LeafKind::Graph,
        }
    }

    /// The graph cell, when this cell upgraded.
    pub const fn graph(&self) -> Option<&GraphCell> {
        match self {
            Self::Sample(_) => None,
            Self::Graph(cell) => Some(cell),
        }
    }

    /// The sample chain, when this cell stayed sampled.
    pub const fn sample(&self) -> Option<&SampleChain> {
        match self {
            Self::Graph(_) => None,
            Self::Sample(cell) => Some(cell),
        }
    }

    /// The chart index this cell carries.
    pub const fn chart_index(&self) -> usize {
        match self {
            Self::Sample(cell) => cell.chart_index(),
            Self::Graph(cell) => cell.chart_index(),
        }
    }
}

fn interval_finite(interval: [f64; 2]) -> bool {
    interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1]
}

fn unit_interval(interval: [f64; 2]) -> bool {
    interval_finite(interval) && interval[0] >= 0.0 && interval[1] <= 1.0
}

fn strictly_one_signed(interval: (f64, f64)) -> bool {
    let (lo, hi) = interval;
    lo.is_finite() && hi.is_finite() && ((lo > 0.0 && hi > 0.0) || (lo < 0.0 && hi < 0.0))
}

/// One accepted parameter box of a certified trace chain (RZ-62, build spec
/// TT-1). The enclosure is the four-parameter box `(u, v, s, t)` that passed
/// the Krawczyk acceptance inside `certify_intersection`; it is retained, not
/// re-derived. The witness is the same existence-uniqueness certificate the
/// landed chart carries.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceLink {
    chart_index: usize,
    enclosure: Option<[[f64; 2]; 4]>,
    witness: UniquenessWitness,
    predecessor: Option<usize>,
    successor: Option<usize>,
}

impl TraceLink {
    /// The index of this link's chart in [`CertifiedTraceChain::charts`].
    pub const fn chart_index(&self) -> usize {
        self.chart_index
    }

    /// The accepted four-parameter enclosure `(u, v, s, t)`, when the carrier
    /// retained one. A chart landed before the chain was carried has no
    /// parameter enclosure.
    pub const fn enclosure(&self) -> Option<&[[f64; 2]; 4]> {
        self.enclosure.as_ref()
    }

    /// The existence-uniqueness witness of the accepted box.
    pub const fn witness(&self) -> &UniquenessWitness {
        &self.witness
    }

    /// The adjacent link below this one in the chain, when its guard boxes
    /// overlap.
    pub const fn predecessor(&self) -> Option<usize> {
        self.predecessor
    }

    /// The adjacent link above this one in the chain, when its guard boxes
    /// overlap.
    pub const fn successor(&self) -> Option<usize> {
        self.successor
    }
}

/// The certified parameter-trace chain of one face pair (RZ-62): the accepted
/// subdivision/verification boxes retained instead of discarded, in the
/// discovery order of [`certify_intersection`](super::carrier_bspline), with
/// their adjacency read from overlapping guard boxes.
///
/// The chain is additive data on the certified outcome: the charts and the
/// acceptance itself are unchanged, and an outcome minted before the chain was
/// carried (every analytic/sweep carrier) simply has links with no parameter
/// enclosure.
#[derive(Clone, Debug, PartialEq)]
pub struct CertifiedTraceChain {
    charts: Vec<RegularChart>,
    links: Vec<TraceLink>,
    cells: Vec<ChainCell>,
}

impl CertifiedTraceChain {
    /// Builds the chain from the accepted charts and their parameter boxes.
    /// The boxes are paired with charts by index; a chart without a valid box
    /// keeps a link with no enclosure. Adjacency is computed from guard-box
    /// overlap over the lexicographic box order (deterministic, G11).
    #[doc(hidden)]
    pub fn from_accepted(charts: Vec<RegularChart>, enclosures: Vec<[[f64; 2]; 4]>) -> Self {
        let mut links: Vec<TraceLink> = charts
            .iter()
            .enumerate()
            .map(|(chart_index, chart)| {
                let enclosure = enclosures
                    .get(chart_index)
                    .copied()
                    .filter(|box_| enclosure_valid(*box_));
                TraceLink {
                    chart_index,
                    enclosure,
                    witness: *chart.existence(),
                    predecessor: None,
                    successor: None,
                }
            })
            .collect();

        let mut order: Vec<usize> = links
            .iter()
            .enumerate()
            .filter_map(|(index, link)| link.enclosure.map(|_| index))
            .collect();
        order.sort_by(|left, right| {
            let a = links.get(*left).and_then(TraceLink::enclosure);
            let b = links.get(*right).and_then(TraceLink::enclosure);
            match (a, b) {
                (Some(a), Some(b)) => {
                    let a = enclosure_order_key(*a);
                    let b = enclosure_order_key(*b);
                    a.iter()
                        .zip(b.iter()) // @allow(R2-semantic-default): Equal is the correct lexicographic total-order result for equal keys; no identity or grade is minted
                        .map(|(xa, xb)| xa.total_cmp(xb))
                        .find(|ordering| *ordering != std::cmp::Ordering::Equal)
                        .unwrap_or(std::cmp::Ordering::Equal)
                }
                (None, _) | (_, None) => std::cmp::Ordering::Equal,
            }
        });
        for (&left, &right) in order.iter().zip(order.iter().skip(1)) {
            let left_box = links.get(left).and_then(TraceLink::enclosure);
            let right_box = links.get(right).and_then(TraceLink::enclosure);
            if let (Some(left_box), Some(right_box)) = (left_box, right_box) {
                if guard_boxes_overlap(*left_box, *right_box) {
                    if let Some(link) = links.get_mut(left) {
                        link.successor = Some(right);
                    }
                    if let Some(link) = links.get_mut(right) {
                        link.predecessor = Some(left);
                    }
                }
            }
        }
        let cells = links
            .iter()
            .map(|link| ChainCell::Sample(SampleChain::new(link.chart_index)))
            .collect();
        Self {
            charts,
            links,
            cells,
        }
    }

    /// Builds a chain whose accepted charts may carry uniform graph cells.
    /// Every chart without a supplied graph cell stays a typed
    /// [`SampleChain`]; graph cells whose chart index is outside the chain are
    /// ignored, and the first graph cell for a chart wins (deterministic).
    #[doc(hidden)]
    pub fn from_accepted_upgraded(
        charts: Vec<RegularChart>,
        enclosures: Vec<[[f64; 2]; 4]>,
        graphs: Vec<GraphCell>,
    ) -> Self {
        let mut chain = Self::from_accepted(charts, enclosures);
        let cells = chain
            .cells
            .iter()
            .map(|cell| {
                let chart_index = cell.chart_index();
                match graphs
                    .iter()
                    .find(|graph| graph.chart_index() == chart_index)
                {
                    Some(graph) => ChainCell::Graph(graph.clone()),
                    None => ChainCell::Sample(SampleChain::new(chart_index)),
                }
            })
            .collect();
        chain.cells = cells;
        chain
    }

    /// Builds a chain from charts alone (the legacy analytic/sweep outcome, or
    /// a carrier that does not retain parameter boxes).
    #[doc(hidden)]
    pub fn from_charts(charts: Vec<RegularChart>) -> Self {
        Self::from_accepted(charts, Vec::new())
    }

    /// The landed charts, in carrier discovery order.
    pub fn charts(&self) -> &[RegularChart] {
        &self.charts
    }

    /// The retained links, in carrier discovery order.
    pub fn links(&self) -> &[TraceLink] {
        &self.links
    }

    /// The per-chart cells: exact [`GraphCell`]s or typed [`SampleChain`]s.
    pub fn cells(&self) -> &[ChainCell] {
        &self.cells
    }

    /// The exact graph cells, in chart order.
    pub fn graph_cells(&self) -> Vec<&GraphCell> {
        self.cells.iter().filter_map(ChainCell::graph).collect()
    }

    /// The residual sample chains, in chart order.
    pub fn sample_chains(&self) -> Vec<&SampleChain> {
        self.cells.iter().filter_map(ChainCell::sample).collect()
    }

    /// The number of charts upgraded to exact graph cells.
    pub fn graph_cell_count(&self) -> usize {
        self.cells
            .iter()
            .filter(|cell| cell.graph().is_some())
            .count()
    }

    /// The number of charts that stayed typed sample chains.
    pub fn sample_chain_count(&self) -> usize {
        self.cells
            .iter()
            .filter(|cell| cell.sample().is_some())
            .count()
    }

    /// Whether the chain carries no chart.
    pub fn is_empty(&self) -> bool {
        self.charts.is_empty()
    }

    /// The number of landed charts (= links).
    pub fn len(&self) -> usize {
        self.charts.len()
    }

    /// Iterate the landed charts.
    pub fn iter(&self) -> std::slice::Iter<'_, RegularChart> {
        self.charts.iter()
    }

    /// The maximal chains as index runs over [`Self::links`]: start at every
    /// link with no predecessor and follow successors (deterministic).
    pub fn maximal_chains(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.links.len()];
        let mut chains = Vec::new();
        for (start, link) in self.links.iter().enumerate() {
            if link.predecessor.is_some() || seen.get(start).copied().unwrap_or(true)
            // @allow(R2-semantic-default): start is bounded by 0..links.len(); true is the unreachable out-of-range case and records "already seen", not a value
            {
                continue;
            }
            let mut chain = Vec::new();
            let mut cursor = Some(start);
            while let Some(index) = cursor {
                if seen.get(index).copied().unwrap_or(true) {
                    // @allow(R2-semantic-default): index comes from a bounded link cursor; true is the unreachable out-of-range case that ends the walk
                    break;
                }
                if let Some(slot) = seen.get_mut(index) {
                    *slot = true;
                }
                chain.push(index);
                cursor = self.links.get(index).and_then(TraceLink::successor);
            }
            chains.push(chain);
        }
        // A cycle can only come from a malformed merge; keep every unvisited
        // link visible as its own singleton rather than dropping it.
        for (index, _) in self.links.iter().enumerate() {
            if !seen.get(index).copied().unwrap_or(true) {
                // @allow(R2-semantic-default): index is bounded by 0..links.len(); true is the unreachable out-of-range case, not a claim about a link
                if let Some(slot) = seen.get_mut(index) {
                    *slot = true;
                }
                chains.push(vec![index]);
            }
        }
        chains
    }
}

impl<'a> IntoIterator for &'a CertifiedTraceChain {
    type Item = &'a RegularChart;
    type IntoIter = std::slice::Iter<'a, RegularChart>;

    fn into_iter(self) -> Self::IntoIter {
        self.charts.iter()
    }
}

/// The typed non-certified outcome of one face pair (the RZ-26 exhaustiveness
/// tier): the pair was located but not certified within budget, or it was
/// provably refuted. It names the stage and the residual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceFailure {
    stage: String,
    detail: String,
}

impl TraceFailure {
    /// The producer-only constructor (R2).
    #[doc(hidden)]
    pub fn new(stage: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            stage: stage.into(),
            detail: detail.into(),
        }
    }

    /// The owning stage link id.
    pub fn stage(&self) -> &str {
        &self.stage
    }

    /// The residual detail.
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

/// The exhaustive outcome of one broadphase-overlapping face pair: its
/// certified trace set, or its typed unresolved/refused outcome. There is no
/// fourth case - a pair is either certified or honestly non-certified.
#[derive(Clone, Debug, PartialEq)]
pub enum PairOutcome {
    /// A certified trace set: one or more regular charts, carried together
    /// with the accepted parameter-trace chain that produced them.
    Certified(CertifiedTraceChain),
    /// Numerically unresolved: located, not certified within budget.
    Unresolved(TraceFailure),
    /// Provably no transverse trace.
    Refused(TraceFailure),
}

impl PairOutcome {
    /// Whether this pair carries at least one certified chart.
    pub fn is_certified(&self) -> bool {
        match self {
            PairOutcome::Certified(charts) => !charts.is_empty(),
            PairOutcome::Unresolved(_) => false,
            PairOutcome::Refused(_) => false,
        }
    }

    /// The certified charts, empty for a non-certified outcome.
    pub fn charts(&self) -> &[RegularChart] {
        match self {
            PairOutcome::Certified(chain) => chain.charts(),
            PairOutcome::Unresolved(_) => &[],
            PairOutcome::Refused(_) => &[],
        }
    }

    /// The certified parameter-trace chain, when this pair is certified.
    pub fn chain(&self) -> Option<&CertifiedTraceChain> {
        match self {
            PairOutcome::Certified(chain) => Some(chain),
            PairOutcome::Unresolved(_) => None,
            PairOutcome::Refused(_) => None,
        }
    }

    /// The non-certified failure, when this pair is not certified.
    pub fn failure(&self) -> Option<&TraceFailure> {
        match self {
            PairOutcome::Certified(_) => None,
            PairOutcome::Unresolved(failure) => Some(failure),
            PairOutcome::Refused(failure) => Some(failure),
        }
    }
}

/// A reference to one authored face of one leaf: the leaf's index in the
/// contact stage's input order and the face's index in that leaf's boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceRef {
    leaf: usize,
    face: u32,
}

impl FaceRef {
    /// The producer-only constructor (R2).
    #[doc(hidden)]
    pub const fn new(leaf: usize, face: u32) -> Self {
        Self { leaf, face }
    }

    /// The leaf index.
    pub const fn leaf(&self) -> usize {
        self.leaf
    }

    /// The face index within the leaf's boundary.
    pub const fn face(&self) -> u32 {
        self.face
    }
}

/// One broadphase-overlapping face pair and its outcome (R2's output contract):
/// the two face references plus the certified trace set or the typed
/// unresolved/refused outcome.
#[derive(Clone, Debug, PartialEq)]
pub struct FacePairContact {
    left: FaceRef,
    right: FaceRef,
    outcome: PairOutcome,
}

impl FacePairContact {
    /// The producer-only constructor (R2).
    #[doc(hidden)]
    pub const fn new(left: FaceRef, right: FaceRef, outcome: PairOutcome) -> Self {
        Self {
            left,
            right,
            outcome,
        }
    }

    /// The first face of the pair.
    pub const fn left(&self) -> FaceRef {
        self.left
    }

    /// The second face of the pair.
    pub const fn right(&self) -> FaceRef {
        self.right
    }

    /// The pair's exhaustive outcome.
    pub const fn outcome(&self) -> &PairOutcome {
        &self.outcome
    }
}

// ---------------------------------------------------------------------------
// R3's output geometry: the certified clipped region of one authored face.
// ---------------------------------------------------------------------------

/// The certified clipped geometry of one fragment (R3's output): the owning
/// face's provenance, the face's parameterization, the exact sub-vertex
/// loop(s) R3 produced, and the 1-cell vertex identity gluing is checked
/// against (D7: identity by index, never a coordinate tolerance). Fields are
/// private; the only constructor is the audited
/// [`FragmentGeometry::from_parts_with_sources_and_partners`], and it is
/// crate-visible (producer-only pin).
#[derive(Clone, Debug, PartialEq)]
pub struct FragmentGeometry {
    provenance: FaceRef,
    param: u8,
    vertices: Vec<[f64; 3]>,
    loops: Vec<Vec<usize>>,
    ids: Vec<u64>,
    /// The source of each flattened loop 1-cell, aligned with [`Self::edges`].
    sources: Vec<CellSegmentSource>,
    /// The producing pair's other leaf per 1-cell (TRACE-1); aligned with `sources`.
    partners: Vec<Option<usize>>,
    /// The R2 producer's interior seed point, when the cell carries one.
    seed: Option<[f64; 3]>,
    /// Further leaves each 1-cell also crosses (aligned with `sources`;
    /// empty means none).
    also: Vec<LeafSet>,
    /// Source-face parameter coordinates aligned with `vertices`, when carried
    /// by R3 for leaf-grade assembly.
    uvs: Vec<[f64; 2]>,
}

impl FragmentGeometry {
    #[cfg(test)]
    pub(crate) fn from_parts(
        provenance: FaceRef,
        param: u8,
        vertices: Vec<[f64; 3]>,
        loops: Vec<Vec<usize>>,
        ids: Vec<u64>,
    ) -> Option<Self> {
        let sources = vec![CellSegmentSource::FaceBoundary; loop_edge_count(&loops)];
        let partners = vec![None; sources.len()];
        Self::from_parts_with_sources_and_partners(
            provenance, param, vertices, loops, ids, sources, partners,
        )
    }

    /// The producer-only constructor (R3 `nary_split`) that also carries the
    /// producing pair's other leaf for each 1-cell (TRACE-1). `partners` is
    /// aligned with `sources`; a `None` is a bridge or relabel with no
    /// producing pair. Returns `None` unless the same audit as
    /// [`Self::from_parts_with_sources_and_partners`] holds and the lists align.
    pub(crate) fn from_parts_with_sources_and_partners(
        provenance: FaceRef,
        param: u8,
        vertices: Vec<[f64; 3]>,
        loops: Vec<Vec<usize>>,
        ids: Vec<u64>,
        sources: Vec<CellSegmentSource>,
        partners: Vec<Option<usize>>,
    ) -> Option<Self> {
        if param < 3
            && well_formed_cell(&vertices, &loops, &ids)
            && sources.len() == loop_edge_count(&loops)
            && partners.len() == sources.len()
        {
            Some(Self {
                provenance,
                param,
                vertices,
                loops,
                ids,
                sources,
                partners,
                seed: None,
                also: Vec::new(),
                uvs: Vec::new(),
            })
        } else {
            None
        }
    }

    /// The R2 producer's interior seed point, when the cell carries one.
    pub const fn seed(&self) -> Option<[f64; 3]> {
        self.seed
    }

    /// Attach the R2 producer's interior seed point (R3 `nary_split`).
    pub(crate) fn with_seed(mut self, seed: Option<[f64; 3]>) -> Self {
        self.seed = seed;
        self
    }

    /// The owning face's provenance `(leaf, face)`.
    pub const fn provenance(&self) -> FaceRef {
        self.provenance
    }

    /// The owning face's parameterization axis (`0..3`).
    pub const fn param(&self) -> u8 {
        self.param
    }

    /// The clipped sub-vertices, in the leaf's part-local frame.
    pub fn vertices(&self) -> &[[f64; 3]] {
        &self.vertices
    }

    /// The sub-vertex loops (index sequences into [`Self::vertices`]).
    pub fn loops(&self) -> &[Vec<usize>] {
        &self.loops
    }

    /// The 1-cell vertex identity, aligned with [`Self::vertices`].
    pub fn ids(&self) -> &[u64] {
        &self.ids
    }

    /// The source of each flattened loop 1-cell, aligned with [`Self::edges`].
    pub fn edge_sources(&self) -> &[CellSegmentSource] {
        &self.sources
    }

    /// The producing pair's other leaf per 1-cell, aligned with `edge_sources`.
    pub fn edge_partners(&self) -> &[Option<usize>] {
        &self.partners
    }

    /// Further leaves each 1-cell also crosses, aligned with `edge_sources`
    /// (empty when none).
    pub fn edge_also(&self) -> &[LeafSet] {
        &self.also
    }

    /// Attach the per-1-cell further-crossed leaves (R3 `nary_split`).
    pub(crate) fn with_edge_also(mut self, also: Vec<LeafSet>) -> Self {
        if also.len() == self.sources.len() && also.iter().any(|set| !set.is_empty()) {
            self.also = also;
        }
        self
    }

    /// Source-face parameter coordinates aligned with [`Self::vertices`], when
    /// carried by R3 for leaf-grade assembly.
    pub fn uvs(&self) -> &[[f64; 2]] {
        &self.uvs
    }

    /// Attach source-face parameter coordinates aligned with [`Self::vertices`].
    pub(crate) fn with_uvs(mut self, uvs: Vec<[f64; 2]>) -> Self {
        if uvs.len() == self.vertices.len() {
            self.uvs = uvs;
        }
        self
    }

    /// Zero-allocation iterator over the directed 1-cell half-edges `(from, to)`
    /// in loop order (identical sequence to [`Self::edges`]).
    pub(crate) fn iter_edges(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        let ids = &self.ids;
        self.loops.iter().flat_map(move |loop_| {
            let n = loop_.len();
            (0..n).filter_map(move |k| {
                let (&ia, &ib) = (loop_.get(k)?, loop_.get((k + 1) % n)?);
                let (&ida, &idb) = (ids.get(ia)?, ids.get(ib)?);
                Some((ida, idb))
            })
        })
    }

    /// The 1-cell adjacency: one directed half-edge `(from, to)` per boundary
    /// edge, in loop order. Each undirected 1-cell must be used exactly twice,
    /// once in each direction, across neighbouring fragments of one leaf.
    pub fn edges(&self) -> Vec<(u64, u64)> {
        self.iter_edges().collect()
    }
}

// ---------------------------------------------------------------------------
// R2's completeness record: the adjudicated intersection cover (P4.1).
// ---------------------------------------------------------------------------

/// The exhaustiveness tier that travels with the intersection cover: whether
/// the domain partition is a completeness certificate (P4.1) or honestly
/// incomplete. The default is the conservative
/// [`ExhaustivenessTier::Incomplete`]: a cover is never assumed complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExhaustivenessTier {
    /// Every domain cell was certified regular or excluded with a witness: the
    /// cover is a completeness certificate for the pair set.
    Complete,
    /// Analytic certification is deferred or failed: the cover is honest but is
    /// not a completeness certificate.
    #[default]
    Incomplete,
}

/// The side of an authored face a certified regular leaf lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellSide {
    /// The inward (minus) side named by the outward-ordered authored loop.
    Minus,
    /// The outward (plus) side.
    Plus,
}

/// Where one boundary segment of a certified regular leaf comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellSegmentSource {
    /// A certified contact trace segment.
    Trace,
    /// An authored face-boundary segment.
    FaceBoundary,
    /// A cut inside one face that splits a cell with a hole into two simple
    /// cells. Same side on both sides (no bit flips), no producing pair.
    Cut,
}

/// One directed boundary segment of a certified regular leaf. The endpoints
/// are the cell's vertex identities (`RegularLeaf::ids`), never coordinates:
/// adjacency is decided by exact identity, so no tolerance matching enters the
/// cell incidence certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellSegment {
    from: u64,
    to: u64,
    source: CellSegmentSource,
    /// The other leaf of the producing pair (TRACE-1); `None` is a bridge/relabel.
    partner: Option<usize>,
    /// Further leaves this 1-cell also crosses: coincident copies of the
    /// curve against those leaves were merged.
    also: LeafSet,
}

impl CellSegment {
    /// The producer-only constructor (R2). Carries no partner; use
    /// [`Self::with_partner`] when the producing pair is known.
    #[doc(hidden)]
    pub const fn new(from: u64, to: u64, source: CellSegmentSource) -> Self {
        Self::with_partner(from, to, source, None)
    }
    /// The producer-only constructor (R2) that names the other leaf.
    #[doc(hidden)]
    pub const fn with_partner(
        from: u64,
        to: u64,
        source: CellSegmentSource,
        partner: Option<usize>,
    ) -> Self {
        Self {
            from,
            to,
            source,
            partner,
            also: LeafSet::new(),
        }
    }

    /// The segment's start identity.
    pub const fn from(&self) -> u64 {
        self.from
    }

    /// The segment's end identity.
    pub const fn to(&self) -> u64 {
        self.to
    }

    /// Where the segment comes from (trace or authored face boundary).
    pub const fn source(&self) -> CellSegmentSource {
        self.source
    }

    /// The other leaf of the producing pair, when the producer knows it.
    pub const fn partner(&self) -> Option<usize> {
        self.partner
    }

    /// Further leaves this 1-cell also crosses.
    pub fn also(&self) -> &LeafSet {
        &self.also
    }

    /// The same segment, also crossing the leaves in `also`.
    #[doc(hidden)]
    pub fn with_also(mut self, also: LeafSet) -> Self {
        self.also = also;
        self
    }
}

/// A set of leaf indices of any size, one bit per leaf. Empty sets do not
/// allocate, which is the common case: most 1-cells cross one partner only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LeafSet(Vec<u64>);

impl LeafSet {
    /// The empty set.
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// Adds `leaf`.
    pub fn insert(&mut self, leaf: usize) {
        let (word, bit) = (leaf / 64, leaf % 64);
        if self.0.len() <= word {
            self.0.resize(word + 1, 0);
        }
        if let Some(slot) = self.0.get_mut(word) {
            *slot |= 1u64 << bit;
        }
    }

    /// Whether `leaf` is in the set.
    pub fn contains(&self, leaf: usize) -> bool {
        self.0
            .get(leaf / 64)
            .is_some_and(|word| word & (1u64 << (leaf % 64)) != 0)
    }

    /// Whether the set has no leaf.
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|word| *word == 0)
    }

    /// Adds every leaf of `other`.
    pub fn union_with(&mut self, other: &LeafSet) {
        if self.0.len() < other.0.len() {
            self.0.resize(other.0.len(), 0);
        }
        for (mine, theirs) in self.0.iter_mut().zip(&other.0) {
            *mine |= theirs;
        }
    }

    /// The leaves in increasing order.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().enumerate().flat_map(|(index, word)| {
            (0..64)
                .filter(move |bit| word & (1u64 << bit) != 0)
                .map(move |bit| index * 64 + bit)
        })
    }
}

impl FromIterator<usize> for LeafSet {
    fn from_iter<I: IntoIterator<Item = usize>>(iter: I) -> Self {
        let mut set = Self::new();
        for leaf in iter {
            set.insert(leaf);
        }
        set
    }
}

/// One regular leaf of the intersection cover (P2.1/P4.1): a certified domain
/// cell — a sub-region of one authored face — carrying the exact sub-vertex
/// geometry R3 materializes, the side it lies on, its closed boundary segment
/// list, and the adjudicated regular-chart certificate.
#[derive(Clone, Debug, PartialEq)]
pub struct RegularLeaf {
    leaf: usize,
    face: u32,
    param: u8,
    vertices: Vec<[f64; 3]>,
    loops: Vec<Vec<usize>>,
    ids: Vec<u64>,
    chart: RegularChart,
    side: CellSide,
    segments: Vec<CellSegment>,
    grade: P2Grade,
    measure: f64,
    /// An interior seed point of this cell, when the producer knows one (the
    /// float cover carries the DCEL face seed). `None` lets R4 choose its own.
    seed: Option<[f64; 3]>,
    /// Source-face parameter coordinates aligned with `vertices`, when carried
    /// by the face arrangement lift.
    uvs: Vec<[f64; 2]>,
}

impl RegularLeaf {
    /// The producer-only constructor (R2) for a whole-face cell: the boundary
    /// segments are exactly the authored loop edges, and the cell names the
    /// inward (minus) side. Returns `None` unless the cell geometry passes the
    /// shared audit and the parameterization axis is valid.
    #[doc(hidden)]
    pub fn certified(
        leaf: usize,
        face: u32,
        param: u8,
        vertices: Vec<[f64; 3]>,
        loops: Vec<Vec<usize>>,
        ids: Vec<u64>,
        chart: RegularChart,
    ) -> Option<Self> {
        let segments = face_boundary_segments(&loops, &ids);
        Self::certified_with_cell(
            (leaf, face, param),
            (vertices, loops, ids),
            (chart, CellSide::Minus, segments),
        )
    }

    /// The producer-only cell constructor (R2). Returns `None` unless the cell
    /// geometry passes the shared audit, the parameterization axis is valid,
    /// and the boundary segment list is exactly incident: every segment is an
    /// authored/trace edge of the recorded loops and every segment endpoint
    /// coincides with the next segment's start by identity (never tolerance).
    #[doc(hidden)]
    pub fn certified_with_cell(
        key: (usize, u32, u8),
        geom: GradedCellGeom,
        meta: (RegularChart, CellSide, Vec<CellSegment>),
    ) -> Option<Self> {
        Self::with_grade(key, geom, meta, P2Grade::Certified, 0.0)
    }

    /// The producer-only graded cell constructor (G-1): a structurally audited
    /// cell carrying a non-certified [`P2Grade`] and its recorded measure. The
    /// certified constructors above stay the only way to mint a `Certified`
    /// leaf; this one refuses a `Certified` grade (it never upgrades a cell)
    /// and a non-finite or negative measure.
    #[doc(hidden)]
    pub fn graded_with_cell(
        key: (usize, u32, u8),
        geom: GradedCellGeom,
        meta: (RegularChart, CellSide, Vec<CellSegment>),
        grade: P2Grade,
        measure: f64,
    ) -> Option<Self> {
        if matches!(grade, P2Grade::Certified) || !measure.is_finite() || measure < 0.0 {
            return None;
        }
        Self::with_grade(key, geom, meta, grade, measure)
    }

    fn with_grade(
        (leaf, face, param): (usize, u32, u8),
        (vertices, loops, ids): GradedCellGeom,
        (chart, side, segments): (RegularChart, CellSide, Vec<CellSegment>),
        grade: P2Grade,
        measure: f64,
    ) -> Option<Self> {
        if param < 3
            && well_formed_cell(&vertices, &loops, &ids)
            && cell_boundary_incident(&loops, &ids, &segments)
        {
            Some(Self {
                leaf,
                face,
                param,
                vertices,
                loops,
                ids,
                chart,
                side,
                segments,
                grade,
                measure,
                seed: None,
                uvs: Vec::new(),
            })
        } else {
            None
        }
    }

    /// The producer-known interior seed point of this cell, when carried.
    pub const fn seed(&self) -> Option<[f64; 3]> {
        self.seed
    }

    /// Attach the producer-known interior seed point (the float cover's DCEL
    /// face seed, evaluated on the authored face).
    pub fn with_seed(mut self, seed: Option<[f64; 3]>) -> Self {
        self.seed = seed;
        self
    }

    /// Source-face parameter coordinates aligned with [`Self::vertices`], when
    /// carried by the face arrangement lift.
    pub fn uvs(&self) -> &[[f64; 2]] {
        &self.uvs
    }

    /// Attach source-face parameter coordinates aligned with [`Self::vertices`].
    pub fn with_uvs(mut self, uvs: Vec<[f64; 2]>) -> Self {
        if uvs.len() == self.vertices.len() {
            self.uvs = uvs;
        }
        self
    }

    /// The owning leaf index.
    pub const fn leaf(&self) -> usize {
        self.leaf
    }

    /// The owning face id within the leaf.
    pub const fn face(&self) -> u32 {
        self.face
    }

    /// The owning face's parameterization axis (`0..3`).
    pub const fn param(&self) -> u8 {
        self.param
    }

    /// The certified sub-vertices.
    pub fn vertices(&self) -> &[[f64; 3]] {
        &self.vertices
    }

    /// The certified sub-vertex loops.
    pub fn loops(&self) -> &[Vec<usize>] {
        &self.loops
    }

    /// The 1-cell vertex identity aligned with the sub-vertices.
    pub fn ids(&self) -> &[u64] {
        &self.ids
    }

    /// The regular-chart certificate.
    pub fn chart(&self) -> &RegularChart {
        &self.chart
    }

    /// The side of the authored face this cell lies on.
    pub const fn side(&self) -> CellSide {
        self.side
    }

    /// The closed boundary segment list of the cell.
    pub fn segments(&self) -> &[CellSegment] {
        &self.segments
    }

    /// Whether the cell's boundary segment list is exactly incident: it names
    /// the recorded loop edges in order and every segment endpoint coincides
    /// with the next segment's start by identity.
    pub fn boundary_is_incident(&self) -> bool {
        cell_boundary_incident(&self.loops, &self.ids, &self.segments)
    }

    /// The decision grade this cell carries (G-1): `Certified` for every leaf
    /// the R2/R3 producers minted before graded realization, `FloatDecided` for
    /// the excised band the A3.3 producer assigned to an adjacent accepted face.
    pub fn grade(&self) -> &P2Grade {
        &self.grade
    }

    /// The recorded measure of a graded cell (zero for a certified cell).
    pub fn measure(&self) -> f64 {
        self.measure
    }

    #[cfg(test)]
    pub(crate) fn set_segments_for_tests(&mut self, segments: Vec<CellSegment>) {
        self.segments = segments;
    }
}

/// The authored face-boundary segments of a cell, in loop order.
fn face_boundary_segments(loops: &[Vec<usize>], ids: &[u64]) -> Vec<CellSegment> {
    let mut segments = Vec::new();
    for loop_ in loops {
        for (&ia, &ib) in loop_.iter().zip(loop_.iter().cycle().skip(1)) {
            let (Some(&ida), Some(&idb)) = (ids.get(ia), ids.get(ib)) else {
                continue;
            };
            segments.push(CellSegment::new(ida, idb, CellSegmentSource::FaceBoundary));
        }
    }
    segments
}

/// The exact boundary-incidence audit: the segment list names the recorded
/// loop edges in order and closes by endpoint identity.
fn cell_boundary_incident(loops: &[Vec<usize>], ids: &[u64], segments: &[CellSegment]) -> bool {
    if segments.is_empty() {
        return false;
    }
    let expected = face_boundary_segments(loops, ids);
    if expected.len() != segments.len() {
        return false;
    }
    if !expected
        .iter()
        .zip(segments.iter())
        .all(|(edge, segment)| edge.from == segment.from && edge.to == segment.to)
    {
        return false;
    }
    let n = segments.len();
    (0..n).all(|index| {
        let Some(segment) = segments.get(index) else {
            return false;
        };
        let Some(next) = segments.get((index + 1) % n) else {
            return false;
        };
        segment.to == next.from
    })
}

/// One excluded leaf of the intersection cover: a domain cell R2 could not
/// certify as regular, carrying the typed witness of why. A cell the A3.3
/// producer resolved as an excised band carries a `FloatDecided` grade (the
/// graded resolution R3 consumes); an unresolved cell carries none.
#[derive(Clone, Debug, PartialEq)]
pub struct ExcludedLeaf {
    leaf: usize,
    face: u32,
    witness: TraceFailure,
    grade: Option<P2Grade>,
}

impl ExcludedLeaf {
    /// The producer-only constructor (R2): an unresolved exclusion with no
    /// grade.
    #[doc(hidden)]
    pub const fn new(leaf: usize, face: u32, witness: TraceFailure) -> Self {
        Self {
            leaf,
            face,
            witness,
            grade: None,
        }
    }

    /// The producer-only graded constructor (G-1 band producer): an excluded
    /// cell that was resolved by assignment to an adjacent accepted DCEL face,
    /// graded `FloatDecided`. A `Certified` grade is refused here: an exclusion
    /// is never upgraded to a certificate.
    #[doc(hidden)]
    pub fn graded(leaf: usize, face: u32, witness: TraceFailure, grade: P2Grade) -> Option<Self> {
        if matches!(grade, P2Grade::Certified) {
            return None;
        }
        Some(Self {
            leaf,
            face,
            witness,
            grade: Some(grade),
        })
    }

    /// The excluded leaf index.
    pub const fn leaf(&self) -> usize {
        self.leaf
    }

    /// The excluded face id.
    pub const fn face(&self) -> u32 {
        self.face
    }

    /// The witness of exclusion.
    pub fn witness(&self) -> &TraceFailure {
        &self.witness
    }

    /// The graded resolution of this exclusion, when the band producer
    /// resolved it. `None` means R3 must refuse (the cell has no grade).
    pub fn grade(&self) -> Option<&P2Grade> {
        self.grade.as_ref()
    }
}

/// COVER-1: the record of one whole-face decision. An excluded cell whose face
/// is proven non-contacting against every other leaf (no certified or
/// unresolved pair) with no usable trace arc and a unanimous three-axis point
/// answer is decided whole. The grade is always `FloatDecided`; identity stays
/// the authored face's, and the sample/votes are the recorded oracle.
#[derive(Clone, Debug, PartialEq)]
pub struct WholeFaceDecision {
    leaf: usize,
    face: u32,
    cause: String,
    sample: [f64; 3],
    votes: [Option<bool>; 3],
    answer: bool,
    grade: P2Grade,
}

impl WholeFaceDecision {
    /// The producer-only constructor (COVER-1): a unanimous sample decision on
    /// a proven non-contacting authored face. Refuses a non-unanimous vote, a
    /// non-finite sample, or any grade other than `FloatDecided`.
    #[doc(hidden)]
    pub(crate) fn decided(
        leaf: usize,
        face: u32,
        cause: String,
        sample: [f64; 3],
        votes: [Option<bool>; 3],
    ) -> Option<Self> {
        if !sample.iter().all(|coordinate| coordinate.is_finite()) {
            return None;
        }
        let mut values = Vec::with_capacity(3);
        for vote in votes {
            values.push(vote?);
        }
        let answer = *values.first()?;
        if values.iter().any(|value| *value != answer) {
            return None;
        }
        Some(Self {
            leaf,
            face,
            cause,
            sample,
            votes,
            answer,
            grade: P2Grade::FloatDecided,
        })
    }

    /// The owning leaf index.
    pub const fn leaf(&self) -> usize {
        self.leaf
    }

    /// The owning face id within the leaf.
    pub const fn face(&self) -> u32 {
        self.face
    }

    /// The stable cause label of the exclusion the decision resolved.
    pub fn cause(&self) -> &str {
        &self.cause
    }

    /// The interior sample the point oracle was evaluated at.
    pub const fn sample(&self) -> [f64; 3] {
        self.sample
    }

    /// The three axis votes of the point oracle.
    pub const fn votes(&self) -> [Option<bool>; 3] {
        self.votes
    }

    /// The unanimous answer (inside `true`, outside `false`).
    pub const fn answer(&self) -> bool {
        self.answer
    }

    /// The decision grade (always `FloatDecided`; never certified).
    pub fn grade(&self) -> &P2Grade {
        &self.grade
    }
}

/// One singular leaf of the intersection cover: a domain cell whose carrier
/// interior regularity cannot be certified (the chart hypotheses fail on the
/// real geometry). It is typed and named so the cover can classify it without
/// ever calling it regular.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SingularLeaf {
    leaf: usize,
    face: u32,
    witness: TraceFailure,
}

impl SingularLeaf {
    /// The producer-only constructor (R2): the cell and its typed witness.
    #[doc(hidden)]
    pub const fn named(leaf: usize, face: u32, witness: TraceFailure) -> Self {
        Self {
            leaf,
            face,
            witness,
        }
    }

    /// The singular leaf index.
    pub const fn leaf(&self) -> usize {
        self.leaf
    }

    /// The singular face id.
    pub const fn face(&self) -> u32 {
        self.face
    }

    /// The typed witness naming why the cell is singular.
    pub fn witness(&self) -> &TraceFailure {
        &self.witness
    }
}

/// One face-incidence pair of the cover: two authored faces the broadphase
/// admits as potentially incident.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceIncidencePair {
    left: FaceRef,
    right: FaceRef,
}

impl FaceIncidencePair {
    /// The producer-only constructor (R2).
    #[doc(hidden)]
    pub const fn new(left: FaceRef, right: FaceRef) -> Self {
        Self { left, right }
    }

    /// The first face of the pair.
    pub const fn left(&self) -> FaceRef {
        self.left
    }

    /// The second face of the pair.
    pub const fn right(&self) -> FaceRef {
        self.right
    }
}

/// The adjudicated intersection cover (P4.1): the domain partition R2 emits
/// alongside [`Contacts`] and R3/R4 consume. The cover is the completeness
/// authority — marching is an optimization, never the authority — so it names
/// every regular leaf (with its chart, side, boundary segment list and clipped
/// sub-geometry), every excluded leaf (with the witness), every singular leaf
/// (typed and named), and every face-incidence pair, under the exhaustiveness
/// tier. Fields are private; the constructor is producer-only.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct IntersectionCover {
    regular: Vec<RegularLeaf>,
    excluded: Vec<ExcludedLeaf>,
    singular: Vec<SingularLeaf>,
    face_incidence: Vec<FaceIncidencePair>,
    tier: ExhaustivenessTier,
    /// COVER-1: the excluded cells the split stage decided whole. The cover
    /// stays `Incomplete`; these records name the resolution.
    whole_face: Vec<WholeFaceDecision>,
}

impl IntersectionCover {
    /// The producer-only constructor (R2 `nary_contact`): a cover with no
    /// singular leaves.
    #[doc(hidden)]
    pub fn from_parts(
        regular: Vec<RegularLeaf>,
        excluded: Vec<ExcludedLeaf>,
        face_incidence: Vec<FaceIncidencePair>,
        tier: ExhaustivenessTier,
    ) -> Self {
        Self::from_parts_with_singular(regular, excluded, Vec::new(), face_incidence, tier)
    }

    /// The producer-only constructor (R2 `nary_contact`) that carries the
    /// typed and named singular leaves too.
    #[doc(hidden)]
    pub fn from_parts_with_singular(
        regular: Vec<RegularLeaf>,
        excluded: Vec<ExcludedLeaf>,
        singular: Vec<SingularLeaf>,
        face_incidence: Vec<FaceIncidencePair>,
        tier: ExhaustivenessTier,
    ) -> Self {
        Self {
            regular,
            excluded,
            singular,
            face_incidence,
            tier,
            whole_face: Vec::new(),
        }
    }

    /// COVER-1's producer-only attachment of the split's whole-face decisions.
    /// The cover keeps its honest `Incomplete` tier.
    #[doc(hidden)]
    pub(crate) fn with_whole_face_decisions(mut self, decisions: Vec<WholeFaceDecision>) -> Self {
        self.whole_face = decisions;
        self
    }

    /// The whole-face decisions the split stage minted from this cover.
    pub fn whole_face_decisions(&self) -> &[WholeFaceDecision] {
        &self.whole_face
    }

    /// The certified regular leaves.
    pub fn regular(&self) -> &[RegularLeaf] {
        &self.regular
    }

    /// The excluded leaves.
    pub fn excluded(&self) -> &[ExcludedLeaf] {
        &self.excluded
    }

    /// The singular leaves (typed and named).
    pub fn singular(&self) -> &[SingularLeaf] {
        &self.singular
    }

    /// The face-incidence pairs.
    pub fn face_incidence(&self) -> &[FaceIncidencePair] {
        &self.face_incidence
    }

    /// The exhaustiveness tier.
    pub const fn tier(&self) -> ExhaustivenessTier {
        self.tier
    }

    /// Whether the cover carries no cells and no incidence pairs.
    pub fn is_empty(&self) -> bool {
        self.regular.is_empty()
            && self.excluded.is_empty()
            && self.singular.is_empty()
            && self.face_incidence.is_empty()
    }

    /// The grade census over the cover's regular leaves (G-1): how many are
    /// `Certified`, how many `Snapped`, how many `FloatDecided`, and the total
    /// recorded measure of the uncertified cells. A float-decided cell is never
    /// folded into the certified count.
    pub fn grade_census(&self) -> GradeCensus {
        let mut census = GradeCensus::default();
        for cell in &self.regular {
            match cell.grade() {
                P2Grade::Certified => census.certified += 1,
                P2Grade::Snapped { .. } => census.snapped += 1,
                P2Grade::FloatDecided => {
                    census.float_decided += 1;
                    census.uncertified_measure += cell.measure();
                }
            }
        }
        census
    }
}

/// The grade census of an [`IntersectionCover`] (G-1): counts per [`P2Grade`]
/// plus the recorded measure of the uncertified (non-`Certified`) regular
/// leaves. Its `Display` is the deterministic L2 observable.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GradeCensus {
    certified: usize,
    snapped: usize,
    float_decided: usize,
    uncertified_measure: f64,
}

impl GradeCensus {
    /// The number of `Certified` regular leaves.
    pub const fn certified(&self) -> usize {
        self.certified
    }

    /// The number of `Snapped` regular leaves.
    pub const fn snapped(&self) -> usize {
        self.snapped
    }

    /// The number of `FloatDecided` regular leaves.
    pub const fn float_decided(&self) -> usize {
        self.float_decided
    }

    /// The total recorded measure of the uncertified regular leaves.
    pub const fn uncertified_measure(&self) -> f64 {
        self.uncertified_measure
    }

    /// The deterministic one-line census.
    pub fn summary_line(&self) -> String {
        format!(
            "certified={} snapped={} float_decided={} uncertified_measure={:.17e}",
            self.certified, self.snapped, self.float_decided, self.uncertified_measure
        )
    }
}

impl fmt::Display for GradeCensus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "certified={} snapped={} float_decided={} uncertified_measure={:.17e}",
            self.certified, self.snapped, self.float_decided, self.uncertified_measure
        )
    }
}

/// The R2 contact output: every broadphase-overlapping face pair, each with its
/// certified trace set or its typed unresolved/refused outcome, together with
/// the adjudicated [`IntersectionCover`] (the completeness authority R3/R4
/// consume). `LeafSolid`'s geometry supplies the face boxes the broadphase
/// pairs come from; the digest identity is no longer the only content. Fields
/// are private and the constructor is producer-only.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Contacts {
    pairs: Vec<FacePairContact>,
    cover: IntersectionCover,
}

impl Contacts {
    /// The producer-only constructor (R2 `nary_contact`): the face pairs and
    /// the adjudicated intersection cover.
    #[doc(hidden)]
    pub fn from_parts(pairs: Vec<FacePairContact>, cover: IntersectionCover) -> Self {
        Self { pairs, cover }
    }

    /// The producer-only constructor for a pair-only `Contacts` with an empty
    /// (incomplete) cover; kept for the RZ-29 seam fixtures.
    #[doc(hidden)]
    pub fn from_pairs(pairs: Vec<FacePairContact>) -> Self {
        Self {
            pairs,
            cover: IntersectionCover::default(),
        }
    }

    /// The adjudicated intersection cover (the R2->R3 completeness record).
    pub fn cover(&self) -> &IntersectionCover {
        &self.cover
    }

    /// The number of certified face pairs.
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    /// Whether there are no face pairs.
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// The pair at `index`, if it exists.
    pub fn get(&self, index: usize) -> Option<&FacePairContact> {
        self.pairs.get(index)
    }

    /// All pairs, in broadphase order.
    pub fn pairs(&self) -> &[FacePairContact] {
        &self.pairs
    }

    /// Every exact graph cell over all certified pairs, in pair/chart order.
    pub fn graph_cells(&self) -> Vec<&GraphCell> {
        self.pairs
            .iter()
            .filter_map(|pair| pair.outcome().chain())
            .flat_map(CertifiedTraceChain::graph_cells)
            .collect()
    }

    /// The number of landed charts upgraded to exact graph cells (the TT-3
    /// SampleChain -> GraphCell observable).
    pub fn graph_cell_count(&self) -> usize {
        self.pairs
            .iter()
            .filter_map(|pair| pair.outcome().chain())
            .map(CertifiedTraceChain::graph_cell_count)
            .sum()
    }

    /// The number of landed charts that stayed typed sample chains.
    pub fn sample_chain_count(&self) -> usize {
        self.pairs
            .iter()
            .filter_map(|pair| pair.outcome().chain())
            .map(CertifiedTraceChain::sample_chain_count)
            .sum()
    }

    /// Iterate the pairs in order.
    pub fn iter(&self) -> impl Iterator<Item = &FacePairContact> + '_ {
        self.pairs.iter()
    }
}

// ---------------------------------------------------------------------------
// R2's carrier contract: the generic surface-kind dispatch (RZ-40-shim).
// ---------------------------------------------------------------------------

/// The two parameter coordinates of one authored face carrier.
pub type FaceParam = [f64; 2];

/// The carrier family R2 dispatches residual work to (the `class` operation).
/// The RZ-29 tag classes map onto these families; the family names the impl
/// module that owns the carrier body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarrierFamily {
    /// Lines, circles/arcs and conics (`carrier_analytic.rs`).
    Analytic,
    /// Rational / interpolating spline profiles (`carrier_bspline.rs`).
    BSpline,
    /// Spine-frame sweep carriers (`carrier_sweep.rs`).
    Sweep,
}

impl CarrierClass {
    /// The carrier family that owns this RZ-29 tag. The tag is only the
    /// residual-family key; the carrier geometry lives in the impl.
    pub const fn carrier_family(self) -> CarrierFamily {
        match self {
            CarrierClass::Line | CarrierClass::Circle | CarrierClass::Conic => {
                CarrierFamily::Analytic
            }
            CarrierClass::Spline => CarrierFamily::BSpline,
        }
    }
}

/// The first-order jet of a carrier at one face parameter: the point and its
/// two first partial derivatives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarrierJet {
    point: [f64; 3],
    du: [f64; 3],
    dv: [f64; 3],
}

impl CarrierJet {
    /// The producer-only constructor (a carrier impl).
    #[doc(hidden)]
    pub const fn new(point: [f64; 3], du: [f64; 3], dv: [f64; 3]) -> Self {
        Self { point, du, dv }
    }

    /// The evaluated point.
    pub const fn point(&self) -> [f64; 3] {
        self.point
    }

    /// The partial derivative along the first parameter.
    pub const fn du(&self) -> [f64; 3] {
        self.du
    }

    /// The partial derivative along the second parameter.
    pub const fn dv(&self) -> [f64; 3] {
        self.dv
    }
}

/// The verdict of one carrier inversion. A carrier either certifies the claim,
/// proves it false, or refuses as uncertifiable: it never guesses.
#[derive(Debug)]
pub enum ClaimVerdict {
    /// The inversion certified one or more regular charts.
    Certified(Vec<RegularChart>),
    /// The inversion certified one or more regular charts together with the
    /// accepted parameter-trace chain (RZ-62: the carrier retained its boxes).
    CertifiedChain(CertifiedTraceChain),
    /// The inversion provably found no transverse contact.
    Refuted(TraceFailure),
    /// The carrier cannot certify this input class; the cause names the link.
    Uncertifiable(Cause),
}

/// The frozen carrier contract (RZ-40-shim): the five operations every surface
/// carrier family implements over the RZ-29 seam. `eval`/`jet`/`enclose` read
/// the authored [`LeafSolid`] boundary; `invert` adjudicates one face pair of
/// the [`IntersectionCover`] domain; `class` names the residual family R2
/// dispatches. A skeleton refuses with `NotBuilt { link: "R2-contact" }`.
pub trait Carrier {
    /// Evaluate the carrier on one authored face at `param`.
    fn eval(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<[f64; 3], Cause>;

    /// The first-order jet of the carrier at `param`.
    fn jet(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<CarrierJet, Cause>;

    /// A certified range enclosure of the carrier image over the parameter
    /// box `domain` (uncertifiable refuses, never a sampled box).
    fn enclose(
        &self,
        leaf: &LeafSolid,
        face: FaceRef,
        domain: [FaceParam; 2],
    ) -> Result<[[f64; 3]; 2], Cause>;

    /// Invert the carrier over one face pair inside the current cover domain.
    fn invert(
        &self,
        leaves: &[LeafSolid],
        pair: FaceIncidencePair,
        cover: &IntersectionCover,
    ) -> ClaimVerdict;

    /// The carrier family this impl serves (R2's residual-family dispatch).
    fn class(&self) -> CarrierFamily;
}

/// The link id every carrier refusal names.
pub const CARRIER_LINK: &str = "R2-contact";

static ANALYTIC_CARRIER: carrier_analytic::AnalyticCarrier = carrier_analytic::AnalyticCarrier;
static BSPLINE_CARRIER: carrier_bspline::BSplineCarrier = carrier_bspline::BSplineCarrier;
static SWEEP_CARRIER: carrier_sweep::SweepCarrier = carrier_sweep::SweepCarrier;

/// The residual-detail cause of a face-local patch that cannot be authored.
fn face_local_cause(kind: RefusalKind, backing: Backing, detail: &str) -> Cause {
    Cause::Local(Box::new(LocalCause {
        backing,
        kind,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(CARRIER_LINK.to_string()),
            predicate: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }))
}

/// The face-local exact patch of one authored face (RZ-49): the authored
/// rational net when the seam carries one, otherwise the exact bilinear corner
/// net of a straight-edge quad.
///
/// This is the face-local capability the B-spline family contributes to a
/// mixed leaf: it reads only the requested face's own representation, never
/// another face's carrier tags. It mirrors `carrier_bspline::seam_patch`'s
/// data rule while the dispatch seam, not the carrier's own class gate, decides
/// which faces belong to this family.
pub(crate) fn face_local_patch(
    leaf: &LeafSolid,
    face: FaceRef,
) -> Result<carrier_bspline::RationalPatch, Cause> {
    let boundary = leaf.boundary();
    let authored = boundary.faces().get(face.face() as usize).ok_or_else(|| {
        face_local_cause(
            RefusalKind::ChartExhausted,
            Backing::Disproven,
            "the face index is outside the leaf boundary",
        )
    })?;
    if let Some(net) = authored.net() {
        let (degree_u, degree_v) = net.degrees();
        return carrier_bspline::RationalPatch::new(
            net.points().to_vec(),
            net.weights().to_vec(),
            degree_u,
            degree_v,
        );
    }
    let loop_ = authored.loop_();
    if loop_.len() != 4 {
        return Err(face_local_cause(
            RefusalKind::NotBuilt {
                link: CARRIER_LINK.to_string(),
            },
            Backing::NotBuilt,
            "the seam carries no control net for a non-quad face",
        ));
    }
    let mut corners = Vec::with_capacity(4);
    for index in loop_ {
        let point = boundary.vertices().get(*index).copied().ok_or_else(|| {
            face_local_cause(
                RefusalKind::LeafComplexInvalid,
                Backing::Disproven,
                "the face loop names a vertex outside the boundary",
            )
        })?;
        corners.push(point);
    }
    let [c0, c1, c2, c3] = corners.as_slice() else {
        return Err(face_local_cause(
            RefusalKind::LeafComplexInvalid,
            Backing::Disproven,
            "the face loop must contain four vertices",
        ));
    };
    let points = vec![*c0, *c1, *c3, *c2];
    carrier_bspline::RationalPatch::new(points, vec![1.0; 4], 1, 1)
}

/// Unified face-parameter evaluator for both single-span [`carrier_bspline::RationalPatch`]
/// faces and Layer-1 multi-span [`super::carrier_spline::SpanIndex`] carriers (M3a/M3b).
pub(crate) enum FacePatchEval {
    /// Legacy single-span `[0, 1]^2` rational Bézier patch (bit-identical path).
    Single(carrier_bspline::RationalPatch),
    /// Multi-span clamped rational B-spline carrier backed by the leaf's cached `SpanIndex`.
    MultiSpan(std::sync::Arc<super::carrier_spline::SpanIndex>),
}

impl FacePatchEval {
    /// Evaluates the face surface at global parameter `(u, v)`.
    pub(crate) fn eval(&self, u: f64, v: f64) -> Result<[f64; 3], Cause> {
        match self {
            Self::Single(patch) => patch.eval(u, v),
            Self::MultiSpan(index) => {
                if !u.is_finite() || !v.is_finite() {
                    return Err(face_local_cause(
                        RefusalKind::ChartExhausted,
                        Backing::Disproven,
                        "non-finite parameter for multi-span face evaluation",
                    ));
                }
                let p = index.eval_subs(u, v);
                if p.x.is_finite() && p.y.is_finite() && p.z.is_finite() {
                    Ok([p.x, p.y, p.z])
                } else {
                    Err(face_local_cause(
                        RefusalKind::ChartExhausted,
                        Backing::Inconclusive,
                        "multi-span face evaluation produced non-finite coordinates",
                    ))
                }
            }
        }
    }

    /// Evaluates `(point, du, dv)` at global parameter `(u, v)`.
    pub(crate) fn jet(&self, u: f64, v: f64) -> Result<RationalNetJet1, Cause> {
        match self {
            Self::Single(patch) => patch.jet(u, v),
            Self::MultiSpan(index) => {
                if !u.is_finite() || !v.is_finite() {
                    return Err(face_local_cause(
                        RefusalKind::ChartExhausted,
                        Backing::Disproven,
                        "non-finite parameter for multi-span face jet",
                    ));
                }
                let (p, du, dv) = index.eval_ders1(u, v);
                let out = ([p.x, p.y, p.z], [du.x, du.y, du.z], [dv.x, dv.y, dv.z]);
                if out
                    .0
                    .iter()
                    .chain(out.1.iter())
                    .chain(out.2.iter())
                    .all(|x| x.is_finite())
                {
                    Ok(out)
                } else {
                    Err(face_local_cause(
                        RefusalKind::ChartExhausted,
                        Backing::Inconclusive,
                        "multi-span face jet produced non-finite derivatives",
                    ))
                }
            }
        }
    }

    /// Certified outward-rounded 3D AABB enclosure over `[u0, u1] x [v0, v1]`.
    pub(crate) fn enclose(
        &self,
        u0: f64,
        u1: f64,
        v0: f64,
        v1: f64,
    ) -> Result<[[f64; 3]; 2], Cause> {
        match self {
            Self::Single(patch) => patch.enclose(u0, u1, v0, v1),
            Self::MultiSpan(index) => {
                let (lo, hi) = index.enclose_subbox((u0, u1), (v0, v1)).ok_or_else(|| {
                    face_local_cause(
                        RefusalKind::ChartExhausted,
                        Backing::Inconclusive,
                        "multi-span face subbox enclosure unavailable",
                    )
                })?;
                Ok([lo, hi])
            }
        }
    }
}

/// Returns a [`FacePatchEval`] for `face` on `leaf`: delegates multi-span nets
/// to the leaf boundary's cached [`super::carrier_spline::SpanIndex`] and keeps
/// single-span faces on [`face_local_patch`].
pub(crate) fn face_patch_eval(leaf: &LeafSolid, face: FaceRef) -> Result<FacePatchEval, Cause> {
    if let Some(Some(index)) = leaf
        .boundary()
        .face_span_indices()
        .get(face.face() as usize)
    {
        return Ok(FacePatchEval::MultiSpan(std::sync::Arc::clone(index)));
    }
    face_local_patch(leaf, face).map(FacePatchEval::Single)
}

/// Whether one leaf face carries the given authored carrier class.
fn face_has_class(leaf: &LeafSolid, face: FaceRef, class: CarrierClass) -> bool {
    leaf.boundary()
        .faces()
        .get(face.face() as usize)
        .is_some_and(|record| record.carriers().contains(&class))
}

/// Whether one pair endpoint's leaf face carries the given carrier class.
fn pair_face_has_class(leaves: &[LeafSolid], face: FaceRef, class: CarrierClass) -> bool {
    leaves
        .get(face.leaf())
        .is_some_and(|leaf| face_has_class(leaf, face, class))
}

/// RZ-49's mixed-leaf B-spline dispatch: face-local cover operations on a
/// straight-edge face use the B-spline family's exact face-local patch method,
/// while a genuinely spline-tagged face keeps the landed B-spline carrier.
///
/// Pair inversion stays on the pre-RZ-49 family selection: the analytic
/// carrier's whole-leaf pair model is mathematically defined over the whole
/// leaf, so a pair with no spline-tagged endpoint still inverts analytically,
/// and a pair with a spline endpoint still inverts through the B-spline
/// carrier (which names the non-spline endpoint, exactly as before).
#[derive(Clone, Copy, Debug, Default)]
struct MixedLeafBSplineCarrier;

impl Carrier for MixedLeafBSplineCarrier {
    fn eval(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<[f64; 3], Cause> {
        if let Some(Some(index)) = leaf
            .boundary()
            .face_span_indices()
            .get(face.face() as usize)
        {
            return FacePatchEval::MultiSpan(std::sync::Arc::clone(index)).eval(param[0], param[1]);
        }
        if face_has_class(leaf, face, CarrierClass::Spline) {
            return BSPLINE_CARRIER.eval(leaf, face, param);
        }
        face_local_patch(leaf, face)?.eval(param[0], param[1])
    }

    fn jet(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<CarrierJet, Cause> {
        if let Some(Some(index)) = leaf
            .boundary()
            .face_span_indices()
            .get(face.face() as usize)
        {
            let (point, du, dv) =
                FacePatchEval::MultiSpan(std::sync::Arc::clone(index)).jet(param[0], param[1])?;
            return Ok(CarrierJet::new(point, du, dv));
        }
        if face_has_class(leaf, face, CarrierClass::Spline) {
            return BSPLINE_CARRIER.jet(leaf, face, param);
        }
        let (point, du, dv) = face_local_patch(leaf, face)?.jet(param[0], param[1])?;
        Ok(CarrierJet::new(point, du, dv))
    }

    fn enclose(
        &self,
        leaf: &LeafSolid,
        face: FaceRef,
        domain: [FaceParam; 2],
    ) -> Result<[[f64; 3]; 2], Cause> {
        if let Some(Some(index)) = leaf
            .boundary()
            .face_span_indices()
            .get(face.face() as usize)
        {
            return FacePatchEval::MultiSpan(std::sync::Arc::clone(index)).enclose(
                domain[0][0],
                domain[1][0],
                domain[0][1],
                domain[1][1],
            );
        }
        if face_has_class(leaf, face, CarrierClass::Spline) {
            return BSPLINE_CARRIER.enclose(leaf, face, domain);
        }
        face_local_patch(leaf, face)?.enclose(
            domain[0][0],
            domain[1][0],
            domain[0][1],
            domain[1][1],
        )
    }

    fn invert(
        &self,
        leaves: &[LeafSolid],
        pair: FaceIncidencePair,
        cover: &IntersectionCover,
    ) -> ClaimVerdict {
        let touches_spline = pair_face_has_class(leaves, pair.left(), CarrierClass::Spline)
            || pair_face_has_class(leaves, pair.right(), CarrierClass::Spline);
        if touches_spline {
            BSPLINE_CARRIER.invert(leaves, pair, cover)
        } else {
            ANALYTIC_CARRIER.invert(leaves, pair, cover)
        }
    }

    fn class(&self) -> CarrierFamily {
        CarrierFamily::BSpline
    }
}

static MIXED_LEAF_BSPLINE_CARRIER: MixedLeafBSplineCarrier = MixedLeafBSplineCarrier;

/// The carrier for one residual family (R3-R6 dispatch later reuses this).
pub fn carrier_for_family(family: CarrierFamily) -> &'static dyn Carrier {
    match family {
        CarrierFamily::Analytic => &ANALYTIC_CARRIER,
        CarrierFamily::BSpline => &MIXED_LEAF_BSPLINE_CARRIER,
        CarrierFamily::Sweep => &SWEEP_CARRIER,
    }
}

/// The generic R2 dispatch: the RZ-29 [`CarrierClass`] tag selects the carrier.
/// `None` is the honest "no usable impl" slot; every current tag names a
/// skeleton carrier, whose own operations refuse until its impl packet lands.
pub fn carrier_for(class: CarrierClass) -> Option<&'static dyn Carrier> {
    Some(carrier_for_family(class.carrier_family()))
}

/// The carrier that owns one authored face, selected only from the face's
/// recorded carrier tags (the same rank as R2's residual-family selection).
///
/// This is the stage-generic seam R4's seed evaluation consumes. It lives here,
/// beside the frozen carrier registry, so the R4 body itself never names a
/// surface kind: it asks the face's carrier for `eval` and the carrier decides.
pub(crate) fn eval_fragment_face(
    leaf: &LeafSolid,
    face: FaceRef,
    param: FaceParam,
) -> Result<[f64; 3], Cause> {
    let Some(record) = leaf.boundary().faces().get(face.face() as usize) else {
        return Err(not_built("R4-classify"));
    };
    let family = if record.carriers().contains(&CarrierClass::Spline) {
        CarrierFamily::BSpline
    } else {
        CarrierFamily::Analytic
    };
    carrier_for_family(family).eval(leaf, face, param)
}

/// The carrier tags R6 writes on the assembled result boundary.
///
/// The R6 seam `(Fragments, Selected)` carries clipped sub-loops, not the
/// authored face's carrier tags; the assembled boundary therefore records the
/// straight-line tag for every result half-edge. No surface kind is inspected
/// or invented from geometry (the de-branch invariant).
pub(crate) fn assembled_carriers(len: usize) -> Vec<CarrierClass> {
    vec![CarrierClass::Line; len]
}

/// The stable tag R6 hashes for one carrier class (the witness vocabulary).
pub(crate) fn carrier_tag(carrier: CarrierClass) -> u8 {
    match carrier {
        CarrierClass::Line => 0,
        CarrierClass::Circle => 1,
        CarrierClass::Conic => 2,
        CarrierClass::Spline => 3,
    }
}

/// The trait-dispatched R2 entry: resolve every authored carrier tag, refusing
/// `NotBuilt { link: "R2-contact" }` when a tag has no usable carrier, then run
/// the RZ-30 broadphase. The cover and tier the backend emits are unchanged.
pub fn nary_contact(leaves: &[LeafSolid]) -> Result<Contacts, Cause> {
    for leaf in leaves {
        for face in leaf.boundary().faces() {
            for &class in face.carriers() {
                let _carrier = carrier_for(class).ok_or_else(|| not_built(CARRIER_LINK))?;
            }
        }
    }
    contact_nary_contact(leaves)
}

/// The G-2 cover upgrade exposed for the per-stage composed entry.
pub fn upgrade_contacts(leaves: &[LeafSolid], contacts: &Contacts) -> Contacts {
    super::contact::upgrade_contacts(leaves, contacts)
}

// ---------------------------------------------------------------------------
// R6's output: the assembled solid, carrying its boundary and face provenance.
// ---------------------------------------------------------------------------

/// One face provenance row (R6's output contract): the assembled result face
/// and the authored leaf face it descends from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceProvenance {
    result_face: u32,
    source_leaf: usize,
    source_face: u32,
}

impl FaceProvenance {
    /// The producer-only constructor (R6).
    #[doc(hidden)]
    pub const fn new(result_face: u32, source_leaf: usize, source_face: u32) -> Self {
        Self {
            result_face,
            source_leaf,
            source_face,
        }
    }

    /// The assembled result face id.
    pub const fn result_face(&self) -> u32 {
        self.result_face
    }

    /// The source leaf index.
    pub const fn source_leaf(&self) -> usize {
        self.source_leaf
    }

    /// The source face id within the source leaf.
    pub const fn source_face(&self) -> u32 {
        self.source_face
    }
}

type ResultTableCell = std::sync::Arc<std::sync::OnceLock<super::result_table::ResultTable>>;

#[derive(Clone, Debug)]
enum ResultTableSlot {
    Ready(std::sync::Arc<super::result_table::ResultTable>),
    Lazy {
        hints: std::sync::Arc<Vec<super::result_table::SourceFaceHint>>,
        cell: ResultTableCell,
    },
}

/// The R6 assembly output: a closed, manifold, oriented result solid. Carries
/// the assembled boundary geometry and the face provenance rows, in addition to
/// Cumulative worst epistemic grade and maximum construction perturbation
/// propagated monotonically across R3 → R4 → R5 → R6 (A7).
#[derive(Clone, Debug, PartialEq)]
pub struct ConstructionGrade {
    worst: P2Grade,
    max_eta: f64,
}

impl Default for ConstructionGrade {
    fn default() -> Self {
        Self::CERTIFIED
    }
}

impl ConstructionGrade {
    /// Clean certified construction with zero perturbation.
    pub const CERTIFIED: Self = Self {
        worst: P2Grade::Certified,
        max_eta: 0.0,
    };

    /// Worst epistemic grade encountered along the pipeline.
    pub const fn worst(&self) -> &P2Grade {
        &self.worst
    }

    /// Largest recorded geometric perturbation `eta` (e.g. R6 vertex merge or
    /// T-junction split gap), in model units.
    pub const fn max_eta(&self) -> f64 {
        self.max_eta
    }

    /// Monotonically joins a stage decision grade and perturbation into `self`:
    /// `Certified < Snapped < FloatDecided`, and `max_eta` never decreases.
    pub fn join(&mut self, grade: &P2Grade, eta: f64) {
        if eta.is_finite() && eta > self.max_eta {
            self.max_eta = eta;
        }
        let next_eta = match grade {
            P2Grade::Snapped { eta: e } if e.is_finite() => {
                if *e > self.max_eta {
                    self.max_eta = *e;
                }
                self.max_eta
            }
            P2Grade::Certified | P2Grade::FloatDecided | P2Grade::Snapped { .. } => self.max_eta,
        };
        let rank = |g: &P2Grade| match g {
            P2Grade::Certified => 0u8,
            P2Grade::Snapped { .. } => 1u8,
            P2Grade::FloatDecided => 2u8,
        };
        let r_self = rank(&self.worst);
        let r_other = rank(grade);
        if r_other > r_self {
            self.worst = match grade {
                P2Grade::Certified => P2Grade::Certified,
                P2Grade::Snapped { .. } => P2Grade::Snapped { eta: next_eta },
                P2Grade::FloatDecided => P2Grade::FloatDecided,
            };
        } else if r_self == 1 && r_other == 1 {
            self.worst = P2Grade::Snapped { eta: next_eta };
        }
    }

    /// Monotonically merges another [`ConstructionGrade`] into `self`.
    pub fn join_grade(&mut self, other: &Self) {
        self.join(&other.worst, other.max_eta);
    }
}

/// the identity digest. Fields are private; the constructors are producer-only.
#[derive(Clone, Debug)]
pub struct Realized {
    witness: u64,
    assembled: Option<LeafBoundary>,
    provenance: Vec<FaceProvenance>,
    /// The read-only R3-R6 survey attached on the composed production path
    /// (G-3). `None` for the identity-only seam and direct stage tests.
    survey: Option<super::nassemble::RealizeSurvey>,
    /// Step 3 P0c: persistent result-level identity table with exact carriers,
    /// logical faces/edges, revision stamp, and transactional replacement.
    /// Materialized lazily on first `.result_table()` access for R6 assemblies
    /// so intermediate Boolean nodes and non-table consumers pay zero cost.
    result_table: Option<ResultTableSlot>,
    /// Cumulative worst epistemic grade and construction perturbation (A7).
    grade: ConstructionGrade,
}

impl PartialEq for Realized {
    fn eq(&self, other: &Self) -> bool {
        if self.witness != other.witness
            || self.assembled != other.assembled
            || self.provenance != other.provenance
            || self.survey != other.survey
        {
            return false;
        }
        match (&self.result_table, &other.result_table) {
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
            (
                Some(ResultTableSlot::Lazy { hints: ha, .. }),
                Some(ResultTableSlot::Lazy { hints: hb, .. }),
            ) if ha == hb => true,
            (Some(_), Some(_)) => self.result_table() == other.result_table(),
        }
    }
}

impl Realized {
    /// The producer-only constructor (R6 `nary_assemble`): the identity digest
    /// with the assembled boundary and the face provenance. `#[doc(hidden)]`
    /// because R6 shares no module with R2's checker.
    #[doc(hidden)]
    pub fn from_assembly(
        witness: u64,
        assembled: LeafBoundary,
        provenance: Vec<FaceProvenance>,
    ) -> Self {
        Self {
            witness,
            assembled: Some(assembled),
            provenance,
            survey: None,
            result_table: None,
            grade: ConstructionGrade::CERTIFIED,
        }
    }

    /// Constructs a [`Realized`] directly from a published [`super::result_table::ResultTable`]
    /// revision (used by Step 3 analytic boundary rewrites).
    #[doc(hidden)]
    pub fn from_result_table(table: super::result_table::ResultTable) -> Self {
        let witness = table.revision();
        let assembled = table.boundary().clone();
        let provenance = table
            .faces()
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                f.provenance
                    .map(|p| FaceProvenance::new(i as u32, p.source_leaf(), p.source_face()))
            })
            .collect();
        Self {
            witness,
            assembled: Some(assembled),
            provenance,
            survey: None,
            result_table: Some(ResultTableSlot::Ready(std::sync::Arc::new(table))),
            grade: ConstructionGrade::CERTIFIED,
        }
    }

    /// The identity-only constructor, kept for the R7/R8 observe seam and the
    /// RZ-12 skeleton: the geometry is resolved through the intern table keyed
    /// by this witness. Producer-only.
    #[doc(hidden)]
    pub const fn from_witness(witness: u64) -> Self {
        Self {
            witness,
            assembled: None,
            provenance: Vec::new(),
            survey: None,
            result_table: None,
            grade: ConstructionGrade::CERTIFIED,
        }
    }

    /// Monotonically joins a stage [`ConstructionGrade`] into this realized solid.
    #[doc(hidden)]
    pub fn with_construction_grade(mut self, grade: &ConstructionGrade) -> Self {
        self.grade.join_grade(grade);
        self
    }

    /// Cumulative worst epistemic grade and perturbation of this realized solid.
    pub fn construction_grade(&self) -> &ConstructionGrade {
        &self.grade
    }

    /// Attach the R3-R6 survey computed by the composed production entry.
    #[doc(hidden)]
    pub fn with_survey(mut self, survey: super::nassemble::RealizeSurvey) -> Self {
        self.survey = Some(survey);
        self
    }

    /// Attach the persistent result-level identity table (Step 3 P0c).
    #[doc(hidden)]
    pub fn with_result_table(mut self, table: super::result_table::ResultTable) -> Self {
        self.result_table = Some(ResultTableSlot::Ready(std::sync::Arc::new(table)));
        self
    }

    /// Attach deferred R6 source hints so [`Self::result_table`] builds the
    /// persistent identity table on demand rather than eagerly in R6.
    #[doc(hidden)]
    pub fn with_lazy_result_table(
        mut self,
        hints: Vec<super::result_table::SourceFaceHint>,
    ) -> Self {
        self.result_table = Some(ResultTableSlot::Lazy {
            hints: std::sync::Arc::new(hints),
            cell: std::sync::Arc::new(std::sync::OnceLock::new()),
        });
        self
    }

    /// The deferred per-face source hints the result table is built from,
    /// when the table was attached lazily and not yet replaced.
    pub fn source_hints(&self) -> Option<&[super::result_table::SourceFaceHint]> {
        match self.result_table.as_ref()? {
            ResultTableSlot::Lazy { hints, .. } => Some(hints.as_slice()),
            ResultTableSlot::Ready(_) => None,
        }
    }

    /// The persistent result-level identity table, when attached (materialized
    /// on first access when attached lazily by R6).
    pub fn result_table(&self) -> Option<&super::result_table::ResultTable> {
        match self.result_table.as_ref()? {
            ResultTableSlot::Ready(table) => Some(table.as_ref()),
            ResultTableSlot::Lazy { hints, cell } => {
                let boundary = self.assembled.as_ref()?;
                Some(cell.get_or_init(|| {
                    super::result_table::ResultTable::from_assembly_with_hints(
                        boundary,
                        &self.provenance,
                        hints,
                    )
                }))
            }
        }
    }

    /// The R3-R6 survey, when the composed production entry attached one.
    pub fn survey(&self) -> Option<&super::nassemble::RealizeSurvey> {
        self.survey.as_ref()
    }

    /// The opaque witness of the realized solid (read-only; never a
    /// constructor).
    pub const fn witness(&self) -> u64 {
        self.witness
    }

    /// The assembled boundary, when R6 carried it; `None` for an identity-only
    /// `Realized` whose geometry lives in the intern table.
    pub fn assembled(&self) -> Option<&LeafBoundary> {
        self.assembled.as_ref()
    }

    /// The assembled face provenance rows, in result-face order.
    pub fn provenance(&self) -> &[FaceProvenance] {
        &self.provenance
    }
}

/// Region-of-interest census (measurement only; `LOOK_ROI_CENSUS`): the
/// leaves the result must lie inside (`BoolFn::implied_vars`), the box they
/// share, and for every face of every other leaf whether its certified box
/// (`face_bbox`: corner hull and control-net enclosure) misses that box, so
/// no fragment of it can be in the result. Prints one summary line and one
/// `ROIKEPT` line per face that survives, keyed by leaf witness and face.
pub fn roi_census(f: &BoolFn, leaves: &[LeafSolid]) {
    let implied = f.implied_vars();
    let leaf_box = |leaf: &LeafSolid| -> Option<[[f64; 3]; 2]> {
        let boundary = leaf.boundary();
        let mut out: Option<[[f64; 3]; 2]> = None;
        for (index, _) in boundary.faces().iter().enumerate() {
            let [lo, hi] = boundary.face_bbox(index)?;
            out = Some(match out {
                None => [lo, hi],
                Some([a, b]) => [
                    [a[0].min(lo[0]), a[1].min(lo[1]), a[2].min(lo[2])],
                    [b[0].max(hi[0]), b[1].max(hi[1]), b[2].max(hi[2])],
                ],
            });
        }
        out
    };
    let mut region: Option<[[f64; 3]; 2]> = None;
    for &index in &implied {
        let Some(bounds) = leaves.get(index).and_then(leaf_box) else {
            continue;
        };
        region = Some(match region {
            None => bounds,
            Some([a, b]) => [
                [
                    a[0].max(bounds[0][0]),
                    a[1].max(bounds[0][1]),
                    a[2].max(bounds[0][2]),
                ],
                [
                    b[0].min(bounds[1][0]),
                    b[1].min(bounds[1][1]),
                    b[2].min(bounds[1][2]),
                ],
            ],
        });
    }
    let mut total = 0usize;
    let mut prunable = 0usize;
    let mut kept_lines: Vec<String> = Vec::new();
    let mut per_leaf: Vec<(usize, usize, usize)> = Vec::new();
    for (index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        let mut pruned_here = 0usize;
        for (face, _) in boundary.faces().iter().enumerate() {
            total += 1;
            // Every leaf, the implied ones included: the result lies inside
            // the region, so a face outside it bounds none of it.
            let outside = match (region, boundary.face_bbox(face)) {
                (Some([rlo, rhi]), Some([lo, hi])) => {
                    let scale = 1.0
                        + rlo
                            .iter()
                            .chain(rhi.iter())
                            .chain(lo.iter())
                            .chain(hi.iter())
                            .fold(0.0_f64, |acc, v| acc.max(v.abs()));
                    let pad = 1.0e-9 * scale;
                    lo.iter()
                        .zip(hi.iter())
                        .zip(rlo.iter().zip(rhi.iter()))
                        .any(|((&l, &h), (&rl, &rh))| h + pad < rl || rh + pad < l)
                }
                (None, _) | (_, None) => false,
            };
            if outside {
                prunable += 1;
                pruned_here += 1;
            } else {
                kept_lines.push(format!("ROIKEPT {:016x}:{face}", leaf.witness()));
            }
        }
        per_leaf.push((index, boundary.faces().len(), pruned_here));
    }
    eprintln!(
        "ROICENSUS leaves={} implied={implied:?} region={region:?} faces={total} prunable={prunable} kept={} per_leaf(index,faces,pruned)={per_leaf:?}",
        leaves.len(),
        total - prunable
    );
    for line in kept_lines {
        eprintln!("{line}");
    }
}

/// The composed R2-R6 entry (`loop/assembly/realize.yaml`: the caller of every
/// Boolean stage). It chains contact, split, classify, select and assemble in
/// order; the first unbuilt stage returns its honest `NotBuilt` cause, which
/// the composing entry turns into the one typed `Refusal` (E-R4).
pub fn realize_nary(f: &BoolFn, leaves: &[LeafSolid]) -> Result<Realized, Cause> {
    let contacts = nary_contact(leaves)?;
    realize_nary_from_contacts(f, leaves, &contacts)
}

/// The composed R2-R6 entry over an already-adjudicated [`Contacts`] seam
/// (TT-6.1 D): the merged multi-pair cover flows through the landed split,
/// classify, select and assemble stages. `realize_nary` is exactly this chain
/// over the landed R2 contacts; the explicit seam lets a caller feed a
/// checker-accepted merged cover without changing R2.
pub fn realize_nary_from_contacts(
    f: &BoolFn,
    leaves: &[LeafSolid],
    contacts: &Contacts,
) -> Result<Realized, Cause> {
    let upgraded = super::contact::upgrade_contacts(leaves, contacts);
    let fragments = nary_split(leaves, &upgraded)?;
    let mut certified = 0usize;
    let mut float_decided = 0usize;
    for fragment in fragments.fragments() {
        if matches!(fragment.grade(), P2Grade::Certified) {
            certified += 1;
        } else {
            float_decided += 1;
        }
    }
    eprintln!(
        "G-2 R3: fragments={} certified={} float_decided={}",
        fragments.len(),
        certified,
        float_decided
    );
    let signatures = nary_classify(&fragments, leaves)?;
    let selected = nary_select(f, &fragments, &signatures);
    super::nassemble::dump_fragments(&fragments, &selected);
    super::nassemble::dump_signatures(&signatures);
    let realized = nary_assemble(&fragments, &selected)?
        .with_construction_grade(signatures.construction_grade());
    // Read-only diagnostics with no production reader: built on request.
    if !crate::boolean::diag::on("LOOK_SURVEY") {
        return Ok(realized);
    }
    let survey_started = std::time::Instant::now();
    let survey =
        super::nassemble::realize_survey(&fragments, leaves, &signatures, &selected, &realized);
    super::witness::stage_time("R6.survey", survey_started, "");
    Ok(realized.with_survey(survey))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_leaf_set_holds_any_leaf_index() {
        let mut set = super::LeafSet::new();
        assert!(set.is_empty());
        for leaf in [3, 127, 128, 266] {
            set.insert(leaf);
        }
        assert!(set.contains(266) && set.contains(128) && !set.contains(129));
        let mut other: super::LeafSet = [5, 1000].into_iter().collect();
        other.union_with(&set);
        assert_eq!(
            other.iter().collect::<Vec<_>>(),
            vec![3, 5, 127, 128, 266, 1000]
        );
    }

    use super::{
        BoundaryIncidence, CarrierClass, CertifiedTraceChain, Contacts, FacePairContact,
        FaceProvenance, FaceRef, LeafBoundary, LeafSolid, PairOutcome, RationalNet, Realized,
        RegularChart, TraceFailure, UniquenessWitness,
    };

    fn valid_boundary() -> Result<LeafBoundary, String> {
        // A unit tetrahedron: closed, consistently oriented, all edges shared.
        LeafBoundary::from_parts(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            vec![
                (vec![0, 2, 1], vec![CarrierClass::Line; 3]),
                (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
                (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
                (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
            ],
        )
        .ok_or_else(|| "the tetrahedron is closed and oriented".to_string())
    }

    #[test]
    fn leaf_boundary_accepts_closed_and_rejects_open() -> Result<(), String> {
        assert_eq!(valid_boundary()?.faces().len(), 4);
        // A single triangle is open: every edge is used once, not twice.
        assert!(LeafBoundary::from_parts(
            vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            vec![(vec![0, 1, 2], vec![CarrierClass::Line; 3])],
        )
        .is_none());
        Ok(())
    }

    #[test]
    fn leaf_solid_carries_its_boundary_by_value() -> Result<(), String> {
        let solid = LeafSolid::from_boundary(7, valid_boundary()?);
        assert_eq!(solid.witness(), 7);
        assert_eq!(solid.boundary().faces().len(), 4);
        assert_eq!(solid.boundary().vertices().len(), 4);
        // The broadphase accessor answers for a real face.
        let [lo, hi] = solid
            .boundary()
            .face_bbox(0)
            .ok_or_else(|| "face 0 has a box".to_string())?;
        assert!(lo.iter().zip(hi.iter()).all(|(a, b)| a <= b));
        Ok(())
    }

    #[test]
    fn a_non_line_face_without_a_net_records_an_undecidable_enclosure_note() -> Result<(), String> {
        let plain = valid_boundary()?;
        let faces = plain
            .faces()
            .iter()
            .enumerate()
            .map(|(index, face)| {
                let mut carriers = face.carriers().to_vec();
                if index == 0 {
                    if let Some(c0) = carriers.first_mut() {
                        *c0 = CarrierClass::Circle;
                    }
                }
                (face.loop_().to_vec(), carriers)
            })
            .collect();
        let boundary = LeafBoundary::from_parts(plain.vertices().to_vec(), faces)
            .ok_or_else(|| "the tetrahedron still admits a circle-tagged face".to_string())?;
        let notes = boundary.enclosure_notes();
        assert_eq!(notes.len(), 1, "one defensive face is recorded: {notes:?}");
        let note0 = notes
            .first()
            .ok_or_else(|| "one defensive face is recorded".to_string())?;
        assert!(
            note0.contains("face 0")
                && note0.contains("undecidable-enclosure")
                && note0.contains("not certified to enclose"),
            "the defensive fallback is never silent: {notes:?}"
        );
        // The defensive box is still the corner hull (the fix does not guess).
        let [lo, hi] = boundary
            .face_bbox(0)
            .ok_or_else(|| "face 0 has a box".to_string())?;
        assert_eq!(lo, [0.0, 0.0, 0.0]);
        assert_eq!(hi, [1.0, 1.0, 0.0]);
        Ok(())
    }

    #[test]
    fn authored_net_audits_degrees_knots_and_loop_mapping() -> Result<(), String> {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        let loop_uv = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let net = RationalNet::from_parts(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            points.clone(),
            vec![1.0; 4],
            loop_uv.clone(),
        )
        .ok_or_else(|| "a unit-weight bilinear net admits".to_string())?;
        assert_eq!(net.degrees(), (1, 1));
        // RZ-45: a multi-span curve/row admits. Degree (1, 0) with three
        // control points over two spans; all-ones weights are the exact
        // non-rational form.
        let multi = RationalNet::from_parts(
            1,
            0,
            vec![0.0, 0.0, 0.5, 1.0, 1.0],
            vec![0.0, 1.0],
            vec![[0.0, 0.0, 0.0], [0.5, 1.0, 0.0], [1.0, 0.0, 0.0]],
            vec![1.0; 3],
            vec![[0.0, 0.0]],
        )
        .ok_or_else(|| "a multi-span unit-weight net admits".to_string())?;
        assert_eq!(multi.degrees(), (1, 0));
        assert_eq!(multi.knots_u(), &[0.0, 0.0, 0.5, 1.0, 1.0]);
        // A non-clamped knot vector is refused (with a matching control count).
        assert!(RationalNet::from_parts(
            1,
            0,
            vec![0.0, 0.0, 1.0, 2.0],
            vec![0.0, 1.0],
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            vec![1.0; 2],
            vec![[0.0, 0.0]],
        )
        .is_none());
        // A non-clamped or wrong-length knot vector is refused.
        assert!(RationalNet::from_parts(
            1,
            1,
            vec![0.0, 0.5, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            points.clone(),
            vec![1.0; 4],
            loop_uv.clone(),
        )
        .is_none());
        assert!(RationalNet::from_parts(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            points.clone(),
            vec![0.0; 4],
            loop_uv.clone(),
        )
        .is_none());
        // The face loop and the parameterization mapping must align.
        let boundary = LeafBoundary::from_parts_with_nets(
            vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            vec![(
                vec![0, 1, 2],
                vec![CarrierClass::Line; 3],
                Some(net.clone()),
            )],
        );
        assert!(
            boundary.is_none(),
            "a 4-corner mapping cannot name a 3-loop"
        );
        Ok(())
    }

    #[test]
    fn regular_chart_requires_a_nonsingular_transverse_projection() -> Result<(), String> {
        let witness = UniquenessWitness::certified([0.0; 3], [1.0; 3], 0.5)
            .ok_or_else(|| "a valid witness".to_string())?;
        // A Jacobian interval straddling zero is singular: refused.
        assert!(RegularChart::from_parts(2, (-1.0, 1.0), witness, Vec::new()).is_none());
        // A strictly positive interval with a valid projection is accepted.
        let chart = RegularChart::from_parts(2, (0.5, 1.5), witness, Vec::new());
        assert!(chart.is_some());
        // An out-of-range projection axis is refused.
        assert!(RegularChart::from_parts(3, (0.5, 1.5), witness, Vec::new()).is_none());
        Ok(())
    }

    #[test]
    fn contacts_carry_the_exhaustive_per_pair_tier() -> Result<(), String> {
        let witness = UniquenessWitness::certified([0.0; 3], [1.0; 3], 0.25)
            .ok_or_else(|| "witness".to_string())?;
        let chart = RegularChart::from_parts(
            0,
            (0.5, 2.0),
            witness,
            vec![BoundaryIncidence::at(1, -1).ok_or_else(|| "incidence".to_string())?],
        )
        .ok_or_else(|| "chart".to_string())?;
        let pairs = vec![
            FacePairContact::new(
                FaceRef::new(0, 0),
                FaceRef::new(1, 3),
                PairOutcome::Certified(CertifiedTraceChain::from_charts(vec![chart])),
            ),
            FacePairContact::new(
                FaceRef::new(0, 1),
                FaceRef::new(1, 2),
                PairOutcome::Unresolved(TraceFailure::new("R2-contact", "budget")),
            ),
        ];
        let contacts = Contacts::from_pairs(pairs);
        assert_eq!(contacts.len(), 2);
        assert!(contacts
            .get(0)
            .ok_or_else(|| "pair 0".to_string())?
            .outcome()
            .is_certified());
        assert!(!contacts
            .get(1)
            .ok_or_else(|| "pair 1".to_string())?
            .outcome()
            .is_certified());
        assert_eq!(
            contacts
                .get(1)
                .ok_or_else(|| "pair 1".to_string())?
                .outcome()
                .failure()
                .map(|f| f.stage()),
            Some("R2-contact")
        );
        Ok(())
    }

    #[test]
    fn realized_carries_the_assembly_and_provenance() -> Result<(), String> {
        let provenance = vec![FaceProvenance::new(0, 0, 0), FaceProvenance::new(1, 1, 3)];
        let realized = Realized::from_assembly(11, valid_boundary()?, provenance);
        assert_eq!(realized.witness(), 11);
        assert!(realized.assembled().is_some());
        assert_eq!(realized.provenance().len(), 2);
        // The identity-only constructor stays valid for the observe seam.
        assert!(Realized::from_witness(3).assembled().is_none());
        Ok(())
    }
}

// RZ-30 amendment 2: the seam-widening obligations as in-crate tests (the
// geometry constructors are crate-visible, so the seam is exercised where the
// producers live).
#[cfg(test)]
mod seam_tests {
    use truck_epistemics::realize::{AuthoredFaceId, Backing, CauseInfo, NodeId, RefusalKind};

    use crate::boolean::boolfn::{BoolFn, Expr, Signature};
    use crate::boolean::checks::{
        check_contacts, check_fragments, check_realized, check_signatures, check_split,
        FragmentError, RealizedError,
    };
    use crate::boolean::contact::nary_contact;
    use crate::boolean::nary::{
        CarrierClass, Contacts, ExcludedLeaf, ExhaustivenessTier, FaceRef, FragmentGeometry,
        IntersectionCover, LeafBoundary, LeafSolid, Realized, RegularChart, RegularLeaf,
        SingularLeaf, TraceFailure, UniquenessWitness,
    };
    use crate::boolean::nassemble::nary_assemble;
    use crate::boolean::nclassify::nary_classify;
    use crate::boolean::nsplit::nary_split;
    use crate::boolean::select::{nary_select, Fragment, FragmentSignature, Fragments, Signatures};
    use crate::boolean::FragmentDecision;

    fn tetra_boundary() -> Result<LeafBoundary, String> {
        LeafBoundary::from_parts(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            vec![
                (vec![0, 2, 1], vec![CarrierClass::Line; 3]),
                (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
                (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
                (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
            ],
        )
        .ok_or_else(|| "the tetrahedron is closed and oriented".to_string())
    }

    fn box_boundary() -> Result<LeafBoundary, String> {
        LeafBoundary::from_parts(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            vec![
                (vec![0, 3, 2, 1], vec![CarrierClass::Line; 4]),
                (vec![4, 5, 6, 7], vec![CarrierClass::Line; 4]),
                (vec![0, 1, 5, 4], vec![CarrierClass::Line; 4]),
                (vec![1, 2, 6, 5], vec![CarrierClass::Line; 4]),
                (vec![2, 3, 7, 6], vec![CarrierClass::Line; 4]),
                (vec![3, 0, 4, 7], vec![CarrierClass::Line; 4]),
            ],
        )
        .ok_or_else(|| "the box boundary is closed and oriented".to_string())
    }

    fn chart() -> Result<RegularChart, String> {
        let witness = UniquenessWitness::certified([0.0; 3], [1.0; 3], 0.25)
            .ok_or_else(|| "witness".to_string())?;
        RegularChart::from_parts(0, (0.5, 2.0), witness, Vec::new())
            .ok_or_else(|| "chart".to_string())
    }

    /// A complete cover of the tetrahedron: one whole-face regular leaf per face,
    /// each carrying the face's authored loop and vertex identity.
    fn tetra_cover(boundary: &LeafBoundary) -> Result<IntersectionCover, String> {
        let mut regular = Vec::new();
        for (face_index, face) in boundary.faces().iter().enumerate() {
            let mut vertices = Vec::new();
            let mut ids = Vec::new();
            for &vertex in face.loop_() {
                vertices.push(
                    boundary
                        .vertices()
                        .get(vertex)
                        .copied()
                        .ok_or_else(|| "vertex in bounds".to_string())?,
                );
                ids.push(vertex as u64);
            }
            let loops = vec![(0..vertices.len()).collect::<Vec<usize>>()];
            regular.push(
                RegularLeaf::certified(0, face_index as u32, 0, vertices, loops, ids, chart()?)
                    .ok_or_else(|| "an audited whole-face cell".to_string())?,
            );
        }
        Ok(IntersectionCover::from_parts(
            regular,
            Vec::new(),
            Vec::new(),
            ExhaustivenessTier::Complete,
        ))
    }

    fn certified_fragment(
        leaf: usize,
        coords: &[[f64; 3]],
        loop_: &[usize],
        ids: &[u64],
    ) -> Result<Fragment, String> {
        let geometry = FragmentGeometry::from_parts(
            FaceRef::new(leaf, 0),
            0,
            coords.to_vec(),
            vec![loop_.to_vec()],
            ids.to_vec(),
        )
        .ok_or_else(|| "an audited cell geometry".to_string())?;
        Ok(Fragment::certified(Signature::from_bits(&[true]), geometry))
    }

    #[test]
    fn r3_materializes_a_complete_cover_and_the_fragments_glue() -> Result<(), String> {
        let boundary = tetra_boundary()?;
        let leaves = [LeafSolid::from_boundary(7, boundary.clone())];
        let cover = tetra_cover(&boundary)?;
        let contacts = Contacts::from_parts(Vec::new(), cover.clone());

        let fragments = nary_split(&leaves, &contacts).map_err(|err| format!("{err:?}"))?;
        assert_eq!(fragments.len(), 4, "one fragment per authored face");
        // The cover round-trips R2->R3 with its witnesses intact.
        assert_eq!(fragments.cover(), Some(&cover));
        // The four faces of the audited tetrahedron glue.
        assert_eq!(check_fragments(&fragments), Ok(()));
        assert_eq!(check_split(&fragments), Ok(()));
        Ok(())
    }

    #[test]
    fn r3_refuses_an_incomplete_cover() -> Result<(), String> {
        let leaves = [LeafSolid::from_boundary(1, tetra_boundary()?)];
        // The default cover is honestly incomplete.
        let contacts = Contacts::from_parts(Vec::new(), IntersectionCover::default());
        assert!(nary_split(&leaves, &contacts).is_err());
        Ok(())
    }

    /// RZ-47: the incomplete-cover refusal carries the excluded-cell witness
    /// list, the per-class counts and the tier; its emitter-fixed tags stay put.
    #[test]
    fn r3_incomplete_cover_names_the_excluded_cells_and_their_classes() -> Result<(), String> {
        let leaves = vec![
            LeafSolid::from_boundary(9, tetra_boundary()?),
            LeafSolid::from_boundary(10, tetra_boundary()?),
        ];
        let excluded = vec![
            ExcludedLeaf::new(
                0,
                0,
                TraceFailure::new(
                    "R2-contact",
                    "cover leaf 0 face 0: a certified trace crosses the cell; the clipped cell's certified trace/boundary segment incidence is not carried",
                ),
            ),
            ExcludedLeaf::new(
                0,
                1,
                TraceFailure::new(
                    "R2-contact",
                    "cover leaf 0 face 1: the carrier cannot evaluate the cell: budget",
                ),
            ),
            ExcludedLeaf::new(
                0,
                2,
                TraceFailure::new(
                    "R2-contact",
                    "cover leaf 0 face 2: the leaf's authored geometry coincides with another input leaf; the per-pair trace attribution is ambiguous",
                ),
            ),
            ExcludedLeaf::new(
                0,
                3,
                TraceFailure::new(
                    "R2-contact",
                    "cover leaf 0 face 3: the leaf is in a disconnected cover component; the input domain partition is not one certified closed cover",
                ),
            ),
        ];
        let singular = vec![SingularLeaf::named(
            1,
            0,
            TraceFailure::new(
                "R2-contact",
                "cover leaf 1 face 0: the cell interior has no non-singular transverse projection",
            ),
        )];
        let cover = IntersectionCover::from_parts_with_singular(
            Vec::new(),
            excluded,
            singular,
            Vec::new(),
            ExhaustivenessTier::Incomplete,
        );
        let contacts = Contacts::from_parts(Vec::new(), cover);
        let Err(cause) = nary_split(&leaves, &contacts) else {
            return Err("an incomplete cover refuses".to_string());
        };

        assert_eq!(cause.backing(), Backing::Inconclusive);
        assert_eq!(cause.kind(), RefusalKind::ClassificationParity);
        let evidence = cause.evidence();
        assert_eq!(evidence.residual.as_deref(), Some("R3-split"));
        assert_eq!(evidence.predicate.as_deref(), Some("cover_complete"));
        let rendered = evidence.causes.join("\n");
        assert!(rendered.contains(
            "excluded leaf=0 faces=0:trace-crossed,1:carrier-refused,2:coincident,3:disconnected"
        ));
        assert!(rendered.contains("excluded leaf=1 faces=0:singular"));
        assert!(rendered.contains(
            "exclusion_counts trace-crossed=1 singular=1 coincident=1 disconnected=1 carrier-refused=1"
        ));
        assert!(rendered.contains("cover_tier=incomplete"));

        let mut node = [0u8; 32];
        let prefix = node
            .get_mut(..8)
            .ok_or_else(|| "node id prefix".to_string())?;
        prefix.copy_from_slice(&9u64.to_le_bytes());
        let carried = cause.leaves();
        assert_eq!(carried.len(), 5);
        assert!(carried.contains(&(NodeId::new(node), Some(AuthoredFaceId(0)))));
        assert!(carried
            .iter()
            .any(|(_, face)| *face == Some(AuthoredFaceId(3))));
        Ok(())
    }

    #[test]
    fn check_fragments_enforces_the_gluing_invariant() -> Result<(), String> {
        let coords = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        // Two triangles on the shared identity 0/1/2, oppositely oriented:
        // a closed two-face complex that glues.
        let good = Fragments::new(vec![
            certified_fragment(0, &coords, &[0, 1, 2], &[0, 1, 2])?,
            certified_fragment(0, &coords, &[0, 2, 1], &[0, 1, 2])?,
        ]);
        assert_eq!(check_fragments(&good), Ok(()));

        // The same two triangles with matching orientation: the shared 1-cells
        // are used twice in the same direction, so the split is not a gluing.
        let broken = Fragments::new(vec![
            certified_fragment(0, &coords, &[0, 1, 2], &[0, 1, 2])?,
            certified_fragment(0, &coords, &[0, 1, 2], &[0, 1, 2])?,
        ]);
        assert!(matches!(
            check_fragments(&broken),
            Err(FragmentError::NonGluingEdge { .. })
        ));

        // A signatures-only fragment carries no geometry: refused.
        let missing = Fragments::new(vec![Fragment::new(Signature::from_bits(&[true]))]);
        assert_eq!(
            check_fragments(&missing),
            Err(FragmentError::MissingGeometry { fragment: 0 })
        );
        Ok(())
    }

    #[test]
    fn r5_consumer_reads_the_widened_fragments_through_the_signature_view() -> Result<(), String> {
        let geometry = FragmentGeometry::from_parts(
            FaceRef::new(0, 0),
            0,
            vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            vec![vec![0, 1, 2]],
            vec![0, 1, 2],
        )
        .ok_or_else(|| "cell".to_string())?;
        let fragments = Fragments::new(vec![Fragment::certified(
            Signature::from_bits(&[true]),
            geometry,
        )]);
        let signatures = Signatures::new(vec![FragmentSignature::new(
            Signature::from_bits(&[true]),
            Signature::from_bits(&[false]),
        )]);
        let f = BoolFn::new(Expr::Or(vec![Expr::Var(0)]));
        let selected = nary_select(&f, &fragments, &signatures);
        assert_eq!(
            selected.get(0),
            Some(FragmentDecision::Keep { flip: false })
        );
        Ok(())
    }

    #[test]
    fn fragment_and_cell_geometry_fields_are_private_and_producer_only() {
        let select_src = include_str!("select.rs");
        // The negative probes are built with `concat!` so this test's own
        // source text does not satisfy the substring it forbids.
        assert!(
            !select_src.contains(concat!("pub ", "incident")),
            "incident is private"
        );
        assert!(
            !select_src.contains(concat!("pub ", "geometry")),
            "geometry is private"
        );
        assert!(
            select_src.contains("geometry: Option<FragmentGeometry>"),
            "the geometry field is declared"
        );
        assert!(
            select_src.contains("pub(crate) fn certified"),
            "the producer-only fragment constructor is crate-visible"
        );

        let nary_src = include_str!("nary.rs");
        assert!(
            !nary_src.contains(concat!("pub ", "vertices")),
            "vertices is private"
        );
        assert!(
            !nary_src.contains(concat!("pub ", "loops")),
            "loops is private"
        );
        assert!(!nary_src.contains(concat!("pub ", "ids")), "ids is private");
        assert!(
            nary_src.contains("pub(crate) fn from_parts_with_sources_and_partners"),
            "the audited cell constructor is crate-visible"
        );
        assert!(
            nary_src.contains("    vertices: Vec<[f64; 3]>,"),
            "the fragment sub-vertex list is declared private"
        );
    }

    #[test]
    fn cover_excludes_with_witnesses_and_reports_the_tier() -> Result<(), String> {
        let cover = IntersectionCover::from_parts(
            Vec::new(),
            vec![ExcludedLeaf::new(
                2,
                5,
                TraceFailure::new("R2-contact", "spline carrier deferred"),
            )],
            Vec::new(),
            ExhaustivenessTier::Incomplete,
        );
        assert_eq!(cover.tier(), ExhaustivenessTier::Incomplete);
        let excluded = cover
            .excluded()
            .first()
            .ok_or_else(|| "one excluded leaf".to_string())?;
        assert_eq!(excluded.leaf(), 2);
        assert_eq!(excluded.face(), 5);
        assert_eq!(excluded.witness().stage(), "R2-contact");
        assert!(!cover.is_empty());
        Ok(())
    }

    /// G-1 negative control 2: a float-decided leaf is never counted as
    /// certified, and R3's fragment carries the graded (not certified) grade.
    #[test]
    fn grade_census_keeps_float_decided_out_of_the_certified_count() -> Result<(), String> {
        let boundary = tetra_boundary()?;
        let cover_source = tetra_cover(&boundary)?;
        let certified = cover_source
            .regular()
            .first()
            .cloned()
            .ok_or_else(|| "regular leaf 0".to_string())?;
        let graded_source = cover_source
            .regular()
            .get(1)
            .cloned()
            .ok_or_else(|| "regular leaf 1".to_string())?;
        let graded = RegularLeaf::graded_with_cell(
            (
                graded_source.leaf(),
                graded_source.face(),
                graded_source.param(),
            ),
            (
                graded_source.vertices().to_vec(),
                graded_source.loops().to_vec(),
                graded_source.ids().to_vec(),
            ),
            (
                graded_source.chart().clone(),
                graded_source.side(),
                graded_source.segments().to_vec(),
            ),
            truck_epistemics::P2Grade::FloatDecided,
            1.5,
        )
        .ok_or_else(|| "the graded band leaf is structurally audited".to_string())?;
        let cover = IntersectionCover::from_parts(
            vec![certified, graded],
            Vec::new(),
            Vec::new(),
            ExhaustivenessTier::Incomplete,
        );
        let census = cover.grade_census();
        assert_eq!(census.certified(), 1);
        assert_eq!(census.float_decided(), 1);
        assert_eq!(census.snapped(), 0);
        let line = census.summary_line();
        assert!(line.contains("certified=1"), "{line}");
        assert!(line.contains("snapped=0"), "{line}");
        assert!(line.contains("float_decided=1"), "{line}");

        let leaves = [LeafSolid::from_boundary(7, boundary)];
        let contacts = Contacts::from_parts(Vec::new(), cover);
        let fragments = nary_split(&leaves, &contacts).map_err(|err| format!("{err:?}"))?;
        assert_eq!(fragments.len(), 2);
        assert!(matches!(
            fragments.get(0).map(Fragment::grade),
            Some(truck_epistemics::P2Grade::Certified)
        ));
        assert!(!matches!(
            fragments.get(1).map(Fragment::grade),
            Some(truck_epistemics::P2Grade::Certified)
        ));
        Ok(())
    }

    /// R2 emits an honest incomplete cover over the analytic tetrahedron and the
    /// R2 checker accepts it (every pair is a typed `Unresolved`).
    #[test]
    fn r2_emits_an_honest_incomplete_cover_for_analytic_leaves() -> Result<(), String> {
        let leaves = [LeafSolid::from_boundary(3, tetra_boundary()?)];
        let contacts = nary_contact(&leaves).map_err(|err| format!("{err:?}"))?;
        assert_eq!(contacts.cover().tier(), ExhaustivenessTier::Incomplete);
        assert_eq!(contacts.cover().excluded().len(), 4);
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));
        Ok(())
    }

    /// R4 classifies the complete tetra cover, R5 keeps every face, and R6
    /// assembles the closed result; both stage checkers accept their outputs.
    #[test]
    fn r4_and_r6_construct_the_closed_tetra_through_their_checkers() -> Result<(), String> {
        let boundary = tetra_boundary()?;
        let leaves = [LeafSolid::from_boundary(7, boundary.clone())];
        let cover = tetra_cover(&boundary)?;
        let contacts = Contacts::from_parts(Vec::new(), cover);
        let fragments = nary_split(&leaves, &contacts).map_err(|err| format!("{err:?}"))?;

        let signatures = nary_classify(&fragments, &leaves).map_err(|err| format!("{err:?}"))?;
        assert_eq!(signatures.len(), 4);
        assert_eq!(check_signatures(&fragments, &signatures), Ok(()));
        // The single leaf's faces are inside on the minus side, outside on plus.
        for signature in signatures.iter() {
            assert!(signature.minus().bit(0));
            assert!(!signature.plus().bit(0));
        }

        let f = BoolFn::new(Expr::Var(0));
        let selected = nary_select(&f, &fragments, &signatures);
        assert_eq!(selected.kept().count(), 4);
        let realized = nary_assemble(&fragments, &selected).map_err(|err| format!("{err:?}"))?;
        assert!(realized.assembled().is_some());
        assert_eq!(check_realized(&realized), Ok(()));
        Ok(())
    }

    /// RZ-43's composed analytic row: R2 certifies the trace-free box cover
    /// `Complete`, R3 splits its certified cells, and R4/R5/R6 take the row to
    /// the constructed solid through their checkers.
    #[test]
    fn analytic_box_row_runs_from_a_complete_cover_to_the_constructed_solid() -> Result<(), String>
    {
        let boundary = box_boundary()?;
        let leaves = [LeafSolid::from_boundary(41, boundary)];
        let contacts = nary_contact(&leaves).map_err(|err| format!("{err:?}"))?;
        assert_eq!(contacts.cover().tier(), ExhaustivenessTier::Complete);
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));

        let fragments = nary_split(&leaves, &contacts).map_err(|err| format!("{err:?}"))?;
        assert_eq!(fragments.len(), 6);
        assert_eq!(fragments.cover(), Some(contacts.cover()));
        assert_eq!(check_fragments(&fragments), Ok(()));

        let signatures = nary_classify(&fragments, &leaves).map_err(|err| format!("{err:?}"))?;
        assert_eq!(check_signatures(&fragments, &signatures), Ok(()));
        let f = BoolFn::new(Expr::Var(0));
        let selected = nary_select(&f, &fragments, &signatures);
        let realized = nary_assemble(&fragments, &selected).map_err(|err| format!("{err:?}"))?;
        assert_eq!(check_realized(&realized), Ok(()));
        assert_eq!(
            realized.witness(),
            0xa052_07be_412b_c275,
            "the analytic box row is the bit-identical anchor"
        );
        Ok(())
    }

    /// R4 refuses typed when a fragment carries no geometry to seed.
    #[test]
    fn r4_refuses_a_fragment_without_geometry_as_seed_uncertified() -> Result<(), String> {
        let fragments = Fragments::new(vec![Fragment::new(Signature::from_bits(&[true]))]);
        let Err(cause) = nary_classify(
            &fragments,
            &[LeafSolid::from_boundary(1, tetra_boundary()?)],
        ) else {
            return Err("no geometry, no seed".to_string());
        };
        assert_eq!(cause.kind(), RefusalKind::SeedUncertified);
        Ok(())
    }

    /// R4 refuses typed when the fragment's incident indicator disagrees with
    /// the provenance R3 recorded.
    #[test]
    fn r4_refuses_a_mismatched_incident_indicator_as_parity() -> Result<(), String> {
        let geometry = FragmentGeometry::from_parts(
            FaceRef::new(0, 0),
            0,
            vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            vec![vec![0, 1, 2]],
            vec![0, 1, 2],
        )
        .ok_or_else(|| "an audited cell".to_string())?;
        // Provenance says leaf 0, but the incident indicator says "no leaf".
        let fragments = Fragments::new(vec![Fragment::certified(
            Signature::from_bits(&[false]),
            geometry,
        )]);
        let Err(cause) = nary_classify(
            &fragments,
            &[LeafSolid::from_boundary(1, tetra_boundary()?)],
        ) else {
            return Err("the incident indicator disagrees".to_string());
        };
        assert_eq!(cause.kind(), RefusalKind::ClassificationParity);
        Ok(())
    }

    /// The independent R4 checker rejects a tampered composition signature.
    #[test]
    fn check_signatures_rejects_a_tampered_composition() -> Result<(), String> {
        let boundary = tetra_boundary()?;
        let leaves = [LeafSolid::from_boundary(7, boundary.clone())];
        let cover = tetra_cover(&boundary)?;
        let contacts = Contacts::from_parts(Vec::new(), cover);
        let fragments = nary_split(&leaves, &contacts).map_err(|err| format!("{err:?}"))?;
        let signatures = nary_classify(&fragments, &leaves).map_err(|err| format!("{err:?}"))?;
        let tampered: Vec<FragmentSignature> = signatures
            .iter()
            .enumerate()
            .map(|(index, signature)| {
                if index == 0 {
                    FragmentSignature::new(signature.minus().clone(), Signature::from_bits(&[true]))
                } else {
                    signature.clone()
                }
            })
            .collect();
        assert!(check_signatures(&fragments, &Signatures::new(tampered)).is_err());
        Ok(())
    }

    /// The independent R6 checker rejects an identity-only `Realized`.
    #[test]
    fn check_realized_rejects_a_missing_assembly() {
        assert_eq!(
            check_realized(&Realized::from_witness(3)),
            Err(RealizedError::MissingAssembly)
        );
    }
}

// RZ-40-shim: the carrier contract-freeze obligations. The signatures are the
// frozen contract; the skeletons refuse; R2's level-1 behaviour is unchanged.
#[cfg(test)]
mod carrier_tests {
    use truck_epistemics::realize::{Backing, Cause, CauseInfo};

    use crate::boolean::contact::nary_contact as contact_broadphase;

    use super::carrier_analytic::AnalyticCarrier;
    use super::carrier_bspline::BSplineCarrier;
    use super::carrier_sweep::SweepCarrier;
    use super::{
        carrier_for, nary_contact, Carrier, CarrierClass, CarrierFamily, CarrierJet, ClaimVerdict,
        FaceIncidencePair, FaceParam, FaceRef, IntersectionCover, LeafBoundary, LeafSolid,
        RationalNet,
    };

    fn tetra_boundary() -> Result<LeafBoundary, String> {
        LeafBoundary::from_parts(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            vec![
                (vec![0, 2, 1], vec![CarrierClass::Line; 3]),
                (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
                (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
                (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
            ],
        )
        .ok_or_else(|| "the tetrahedron is closed and oriented".to_string())
    }

    fn spline_tetra_boundary() -> Result<LeafBoundary, String> {
        LeafBoundary::from_parts(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            vec![
                (vec![0, 2, 1], vec![CarrierClass::Spline; 3]),
                (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
                (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
                (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
            ],
        )
        .ok_or_else(|| "the tetrahedron is closed and oriented".to_string())
    }

    /// Compile-time pinning: every carrier realizes exactly the five operations
    /// over the RZ-29 seam types.
    fn pin_operations<C: Carrier>() {
        type CarrierEvalFn<C> = fn(&C, &LeafSolid, FaceRef, FaceParam) -> Result<[f64; 3], Cause>;
        type CarrierEncloseFn<C> =
            fn(&C, &LeafSolid, FaceRef, [FaceParam; 2]) -> Result<[[f64; 3]; 2], Cause>;
        let _: CarrierEvalFn<C> = C::eval;
        let _: fn(&C, &LeafSolid, FaceRef, FaceParam) -> Result<CarrierJet, Cause> = C::jet;
        let _: CarrierEncloseFn<C> = C::enclose;
        let _: fn(&C, &[LeafSolid], FaceIncidencePair, &IntersectionCover) -> ClaimVerdict =
            C::invert;
        let _: fn(&C) -> CarrierFamily = C::class;
    }

    #[test]
    fn carrier_operations_are_pinned_to_the_rz29_seam() {
        pin_operations::<AnalyticCarrier>();
        pin_operations::<BSplineCarrier>();
        pin_operations::<SweepCarrier>();

        assert_eq!(AnalyticCarrier.class(), CarrierFamily::Analytic);
        assert_eq!(BSplineCarrier.class(), CarrierFamily::BSpline);
        assert_eq!(SweepCarrier.class(), CarrierFamily::Sweep);

        // The RZ-29 tags map onto the frozen carrier families.
        for class in [
            CarrierClass::Line,
            CarrierClass::Circle,
            CarrierClass::Conic,
        ] {
            assert_eq!(class.carrier_family(), CarrierFamily::Analytic);
            assert_eq!(
                carrier_for(class).map(|carrier| carrier.class()),
                Some(CarrierFamily::Analytic)
            );
        }
        assert_eq!(
            CarrierClass::Spline.carrier_family(),
            CarrierFamily::BSpline
        );
        assert_eq!(
            carrier_for(CarrierClass::Spline).map(|carrier| carrier.class()),
            Some(CarrierFamily::BSpline)
        );
    }

    #[test]
    fn not_built_carrier_refusal_carries_the_link_id() -> Result<(), String> {
        let leaves = [LeafSolid::from_boundary(1, tetra_boundary()?)];
        let leaf0 = leaves.first().ok_or_else(|| "leaf 0 exists".to_string())?;
        let pair = FaceIncidencePair::new(FaceRef::new(0, 0), FaceRef::new(0, 1));
        let cover = IntersectionCover::default();
        let carriers: [&dyn Carrier; 3] = [&AnalyticCarrier, &BSplineCarrier, &SweepCarrier];

        for carrier in carriers {
            if let ClaimVerdict::Uncertifiable(cause) = carrier.invert(&leaves, pair, &cover) {
                assert_eq!(
                    cause.evidence().residual.as_deref(),
                    Some(super::CARRIER_LINK)
                );
                assert_eq!(cause.backing(), Backing::NotBuilt);
            } else {
                return Err("a skeleton carrier must refuse inversion, never guess".to_string());
            }

            let Err(cause) = carrier.eval(leaf0, FaceRef::new(0, 0), [0.0, 0.0]) else {
                return Err("a skeleton carrier must refuse evaluation".to_string());
            };
            assert_eq!(
                cause.evidence().residual.as_deref(),
                Some(super::CARRIER_LINK)
            );
            assert_eq!(cause.backing(), Backing::NotBuilt);
        }
        Ok(())
    }

    fn tetra_with_face0_net(net: RationalNet) -> Result<LeafBoundary, String> {
        let plain = tetra_boundary()?;
        let faces = plain
            .faces()
            .iter()
            .enumerate()
            .map(|(index, face)| {
                let mut carriers = face.carriers().to_vec();
                if index == 0 {
                    if let Some(c0) = carriers.first_mut() {
                        *c0 = CarrierClass::Spline;
                    }
                    (face.loop_().to_vec(), carriers, Some(net.clone()))
                } else {
                    (face.loop_().to_vec(), carriers, None)
                }
            })
            .collect();
        LeafBoundary::from_parts_with_nets(plain.vertices().to_vec(), faces)
            .ok_or_else(|| "the audited tetra boundary admits a carried net".to_string())
    }

    fn tetra_net() -> Result<RationalNet, String> {
        RationalNet::from_parts(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
            ],
            vec![1.0; 4],
            vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        )
        .ok_or_else(|| "a unit-weight bilinear net admits".to_string())
    }

    #[test]
    fn a_non_finite_control_point_refuses_typed_at_admission() -> Result<(), String> {
        let mut net = tetra_net()?;
        let p0 = net
            .points
            .first_mut()
            .ok_or_else(|| "point 0 exists".to_string())?;
        p0[0] = f64::NAN;
        let malformed = LeafSolid::from_boundary(901, tetra_with_face0_net(net)?);
        let healthy = LeafSolid::from_boundary(902, tetra_with_face0_net(tetra_net()?)?);
        let leaves = [malformed, healthy];
        let leaf0 = leaves.first().ok_or_else(|| "leaf 0 exists".to_string())?;
        let face = FaceRef::new(0, 0);
        let Err(cause) = BSplineCarrier.eval(leaf0, face, [0.5, 0.5]) else {
            return Err("a non-finite control point refuses admission".to_string());
        };
        // EXPECTED: the typed admission refusal `NonFinite`, never a NaN
        // flowing downstream.
        assert_eq!(
            cause.kind(),
            truck_epistemics::realize::RefusalKind::NonFinite
        );
        let predicate = cause.evidence().predicate.unwrap_or_default();
        assert!(predicate.contains("non-finite"), "{predicate}");

        let contacts = nary_contact(&leaves).map_err(|err| format!("{err:?}"))?;
        let outcome = contacts
            .pairs()
            .iter()
            .find(|pair| pair.left() == face && pair.right() == FaceRef::new(1, 0))
            .ok_or_else(|| "the malformed pair is in the broadphase".to_string())?
            .outcome();
        assert!(
            !outcome.is_certified(),
            "the non-finite net is not certified"
        );
        let failure = outcome
            .failure()
            .ok_or_else(|| "the pair carries a typed witness".to_string())?;
        assert!(failure.detail().contains("non-finite"), "{failure:?}");
        Ok(())
    }

    #[test]
    fn r2_dispatch_refuses_an_unimplemented_kind_as_before() -> Result<(), String> {
        // Analytic leaves dispatch to the analytic carrier and the RZ-30
        // broadphase/cover result is bit-for-bit unchanged.
        let analytic = [LeafSolid::from_boundary(3, tetra_boundary()?)];
        let dispatched = nary_contact(&analytic).map_err(|err| format!("{err:?}"))?;
        let direct = contact_broadphase(&analytic).map_err(|err| format!("{err:?}"))?;
        assert_eq!(dispatched, direct);

        // A spline-tagged face still refuses exactly as the RZ-30 seam banked.
        let spline = [LeafSolid::from_boundary(9, spline_tetra_boundary()?)];
        let Err(cause) = nary_contact(&spline) else {
            return Err("a spline-tagged face still refuses".to_string());
        };
        assert_eq!(
            cause.evidence().residual.as_deref(),
            Some(super::CARRIER_LINK)
        );
        assert_eq!(cause.backing(), Backing::NotBuilt);
        Ok(())
    }

    #[test]
    fn control_net_enclosure_rejects_non_positive_weights() -> Result<(), String> {
        let mut net = tetra_net()?;
        assert!(net.control_net_enclosure().is_some());
        let w1 = net
            .weights
            .get_mut(1)
            .ok_or_else(|| "weight 1 exists".to_string())?;
        *w1 = 0.0;
        assert!(
            net.control_net_enclosure().is_none(),
            "zero weight invalidates the convex-hull enclosure"
        );
        let w1 = net
            .weights
            .get_mut(1)
            .ok_or_else(|| "weight 1 exists".to_string())?;
        *w1 = -0.5;
        assert!(
            net.control_net_enclosure().is_none(),
            "negative weight invalidates the convex-hull enclosure"
        );
        Ok(())
    }

    #[test]
    fn construction_grade_joins_monotonically() {
        use super::{ConstructionGrade, P2Grade};
        let mut g = ConstructionGrade::CERTIFIED;
        assert_eq!(*g.worst(), P2Grade::Certified);
        assert_eq!(g.max_eta().to_bits(), 0.0_f64.to_bits());

        g.join(&P2Grade::Snapped { eta: 2.5e-5 }, 2.5e-5);
        assert_eq!(*g.worst(), P2Grade::Snapped { eta: 2.5e-5 });
        assert_eq!(g.max_eta().to_bits(), 2.5e-5_f64.to_bits());

        // Joining Certified never upgrades or lowers max_eta.
        g.join(&P2Grade::Certified, 0.0);
        assert_eq!(*g.worst(), P2Grade::Snapped { eta: 2.5e-5 });
        assert_eq!(g.max_eta().to_bits(), 2.5e-5_f64.to_bits());

        g.join(&P2Grade::FloatDecided, 1.0e-5);
        assert_eq!(*g.worst(), P2Grade::FloatDecided);
        assert_eq!(g.max_eta().to_bits(), 2.5e-5_f64.to_bits());

        // Table refusal must report Inconclusive, never Disproven.
        let cause = super::super::result_table::table_refusal("missing face");
        assert_eq!(cause.backing(), Backing::Inconclusive);
    }
}
