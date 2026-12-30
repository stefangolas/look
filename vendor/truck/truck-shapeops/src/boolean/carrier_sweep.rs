#![deny(clippy::unwrap_used)]

//! RZ-40c: the spine-frame sweep carrier.
//!
//! The family this carrier serves is RZ-22b/c's swept/revolved/extruded
//! leaves. The RZ-29 seam carries a [`LeafSolid`]'s authored boundary (the
//! vertices, face loops and per-edge carrier tags), not a whole
//! `SpineFrameSweep` recipe, so the carrier reconstructs the spine/profile
//! chart of one authored face from that boundary:
//!
//! * the **spine** is the pair of opposite loop edges along which the profile
//!   is swept (the ring/station pair of a lathe band, the extrusion pair of a
//!   prism wall); a face with a `Circle` edge names it explicitly, and an
//!   all-line prism wall uses the opposite-edge pair;
//! * the **profile** is the other opposite-edge pair (the meridian of a lathe
//!   band, the section edge of a prism wall).
//!
//! The reconstructed chart is the bilinear spine-frame map
//! `X(u, v) = (1 - v) * profile0(u) + v * profile1(u)`, exact on the authored
//! discretisation and, on the planar prism walls, the authored face itself.
//! `enclose` returns the certified corner range of that map: a bilinear
//! coordinate function attains its extrema on a parameter box at the box
//! corners, so the returned box is a range, never a sampled box.
//!
//! `invert` certifies transverse traces. Two non-parallel planar charts meet
//! on a line: their parameter domains clip the line to an interval, which is
//! refuted when empty and certified with a non-singular Jacobian interval, a
//! strict contraction witness and the transverse projection. A curved (lathe)
//! pair uses the same local certificate around transverse roots found by a
//! fixed-parameter Newton solve; the root search is a seed generator, never a
//! completeness claim, so an empty search stays `Inconclusive`. Coplanar and
//! tangent pairs refuse typed as well. The walking-skeleton rule holds: a
//! genuine non-certification names its cause, it is never a guessed chart.
//!
//! Faces outside the family (a plain triangular cap with no spine, a face
//! index out of range) keep the typed `NotBuilt { link: "R2-contact" }`
//! refusal; the shim's blanket sweep refusal is gone.

use truck_epistemics::realize::{Backing, Cause, Evidence, LocalCause, RefusalKind};

use super::{
    not_built, Carrier, CarrierClass, CarrierFamily, CarrierJet, ClaimVerdict, FaceIncidencePair,
    FaceParam, FaceRef, IntersectionCover, LeafSolid, RegularChart, TraceFailure,
    UniquenessWitness, CARRIER_LINK,
};

/// Relative tolerance for the planar-patch test (`H-3`: dimensionless slack).
const PLANE_TOL: f64 = 1.0e-9;
/// Absolute slack for a line/plane parallel test on unit-scale geometry.
const LINE_TOL: f64 = 1.0e-12;
/// Below this magnitude a cross product is treated as degenerate.
const TINY: f64 = 1.0e-300;

type Vec3 = [f64; 3];

/// A bilinear spine-frame chart over one authored face.
///
/// The parameter order is `u` along the spine and `v` across the profile:
/// `p00`/`p10` are the first spine station's profile endpoints and
/// `p01`/`p11` the second station's. A triangular axis-contact face is the
/// degenerate chart with `p00 == p01` (its apex).
#[derive(Clone, Copy, Debug)]
struct Patch {
    p00: Vec3,
    p10: Vec3,
    p01: Vec3,
    p11: Vec3,
}

impl Patch {
    /// The chart point at `(u, v)`.
    fn point(&self, u: f64, v: f64) -> Vec3 {
        let w00 = (1.0 - u) * (1.0 - v);
        let w10 = u * (1.0 - v);
        let w01 = (1.0 - u) * v;
        let w11 = u * v;
        add(
            add(scale(self.p00, w00), scale(self.p10, w10)),
            add(scale(self.p01, w01), scale(self.p11, w11)),
        )
    }

    /// The first partial derivative at `(u, v)` (the spine direction).
    fn du(&self, _u: f64, v: f64) -> Vec3 {
        add(
            scale(sub(self.p10, self.p00), 1.0 - v),
            scale(sub(self.p11, self.p01), v),
        )
    }

    /// The second partial derivative at `(u, v)` (the profile direction).
    fn dv(&self, u: f64, _v: f64) -> Vec3 {
        add(
            scale(sub(self.p01, self.p00), 1.0 - u),
            scale(sub(self.p11, self.p10), u),
        )
    }

    /// The four chart corners, in parameter order `(0,0), (1,0), (0,1), (1,1)`.
    fn corners(&self) -> [Vec3; 4] {
        [self.p00, self.p10, self.p01, self.p11]
    }

    /// Whether every chart corner is finite.
    fn finite(&self) -> bool {
        self.corners()
            .iter()
            .all(|p| p.iter().all(|c| c.is_finite()))
    }

    /// The bilinear cross coefficient (`p11 - p10 - p01 + p00`). It is the
    /// quadratic remainder of the chart and bounds the Newton contraction.
    fn cross_coefficient(&self) -> Vec3 {
        sub(
            sub(sub(self.p11, self.p10), self.p01),
            scale(self.p00, -1.0),
        )
    }

    /// The face polygon in loop order (`p00 -> p10 -> p11 -> p01`), with
    /// repeated corners of a degenerate (triangular) chart removed.
    fn polygon(&self) -> Vec<Vec3> {
        let mut poly = vec![self.p00, self.p10, self.p11, self.p01];
        poly.dedup_by(|later, earlier| norm(sub(*later, *earlier)) <= TINY);
        if poly.len() >= 2 {
            if let (Some(&first), Some(&last)) = (poly.first(), poly.last()) {
                if norm(sub(first, last)) <= TINY {
                    poly.pop();
                }
            }
        }
        poly
    }

    /// The characteristic length of the chart (the longest corner edge).
    fn scale(&self) -> f64 {
        let mut longest: f64 = 0.0;
        for (i, a) in self.corners().iter().enumerate() {
            for b in self.corners().iter().skip(i + 1) {
                longest = longest.max(norm(sub(*a, *b)));
            }
        }
        longest
    }

    /// The plane of a planar chart. A non-planar (curved) chart returns
    /// `None`; the caller refuses it typed rather than flattening it.
    fn plane(&self) -> Option<Plane> {
        let e1 = sub(self.p10, self.p00);
        let e2 = sub(self.p11, self.p10);
        let mut normal = cross(e1, e2);
        if norm(normal) <= TINY {
            normal = cross(sub(self.p01, self.p00), sub(self.p11, self.p10));
        }
        let normal = unit(normal)?;
        let offset = dot(normal, self.p00);
        let tolerance = PLANE_TOL * self.scale().max(1.0);
        for corner in self.corners() {
            if (dot(normal, corner) - offset).abs() > tolerance {
                return None;
            }
        }
        Some(Plane { normal, offset })
    }

    /// The maximum absolute value of derivative component `axis` over the
    /// whole parameter box. The derivatives are affine in one parameter, so
    /// the extrema sit at the four chart corners.
    fn derivative_bound(&self, axis: usize) -> f64 {
        let mut bound: f64 = 0.0;
        for &(u, v) in &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            bound = bound.max(self.du(u, v).get(axis).copied().unwrap_or(0.0).abs());
            bound = bound.max(self.dv(u, v).get(axis).copied().unwrap_or(0.0).abs());
        }
        bound
    }
}

/// An oriented plane `normal . x = offset` with a unit normal.
#[derive(Clone, Copy, Debug)]
struct Plane {
    normal: Vec3,
    offset: f64,
}

/// A parameterised line in world space with a unit direction.
#[derive(Clone, Copy, Debug)]
struct Line {
    origin: Vec3,
    direction: Vec3,
}

impl Line {
    fn at(&self, t: f64) -> Vec3 {
        add(self.origin, scale(self.direction, t))
    }
}

/// Reconstructs the spine-frame chart of one authored face.
fn patch_for(leaf: &LeafSolid, face: FaceRef) -> Result<Patch, Cause> {
    let boundary = leaf.boundary();
    let Some(record) = boundary.faces().get(face.face() as usize) else {
        return Err(not_built(CARRIER_LINK));
    };
    let vertices = boundary.vertices();
    let mut points: Vec<Vec3> = Vec::with_capacity(record.loop_().len());
    for &index in record.loop_() {
        let Some(point) = vertices.get(index).copied() else {
            return Err(not_built(CARRIER_LINK));
        };
        points.push(point);
    }
    if points.len() != record.carriers().len() {
        return Err(not_built(CARRIER_LINK));
    }
    patch_from_parts(&points, record.carriers())
}

/// Builds the chart from an authored loop and its carrier tags.
fn patch_from_parts(points: &[Vec3], carriers: &[CarrierClass]) -> Result<Patch, Cause> {
    match points.len() {
        4 => {
            let circle =
                (0..4).find(|&index| carriers.get(index).copied() == Some(CarrierClass::Circle));
            // A lathe band names its ring pair with Circle tags; an all-line
            // prism wall is planar, so either opposite-edge pairing spans the
            // same authored face. Both are real spine/profile charts.
            let spine = circle.unwrap_or(1);
            let corner = |index: usize| points.get(index).copied().unwrap_or([0.0; 3]);
            Ok(Patch {
                p00: corner(spine),
                p10: corner((spine + 1) % 4),
                p01: corner((spine + 3) % 4),
                p11: corner((spine + 2) % 4),
            })
        }
        3 => {
            let circle =
                (0..3).find(|&index| carriers.get(index).copied() == Some(CarrierClass::Circle));
            // A plain triangular cap has no spine to sweep along. A lathe
            // axis-contact triangle does: its Circle edge is the swept ring.
            let Some(spine) = circle else {
                return Err(not_built(CARRIER_LINK));
            };
            let corner = |index: usize| points.get(index).copied().unwrap_or([0.0; 3]);
            let apex = corner((spine + 2) % 3);
            Ok(Patch {
                p00: apex,
                p10: corner(spine),
                p01: apex,
                p11: corner((spine + 1) % 3),
            })
        }
        _ => Err(not_built(CARRIER_LINK)),
    }
}

/// A typed local cause with evidence naming the failed predicate.
fn cause(backing: Backing, kind: RefusalKind, detail: &str) -> Cause {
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

/// A provable local failure (non-finite input, degenerate chart, ...).
fn disproven(kind: RefusalKind, detail: &str) -> Cause {
    cause(Backing::Disproven, kind, detail)
}

/// An honest non-certification that does not claim anything about the object.
fn inconclusive(kind: RefusalKind, detail: &str) -> Cause {
    cause(Backing::Inconclusive, kind, detail)
}

/// The `Refuted` trace failure for a pair with no transverse trace.
fn refuted(detail: &str) -> ClaimVerdict {
    ClaimVerdict::Refuted(TraceFailure::new(CARRIER_LINK, detail))
}

impl Carrier for SweepCarrier {
    fn eval(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<[f64; 3], Cause> {
        let patch = patch_for(leaf, face)?;
        if !patch.finite() {
            return Err(disproven(
                RefusalKind::NonFinite,
                "sweep patch carries a non-finite vertex",
            ));
        }
        let [u, v] = param;
        if !u.is_finite() || !v.is_finite() {
            return Err(disproven(
                RefusalKind::NonFinite,
                "sweep evaluation parameter is not finite",
            ));
        }
        Ok(patch.point(u, v))
    }

    fn jet(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<CarrierJet, Cause> {
        let patch = patch_for(leaf, face)?;
        if !patch.finite() {
            return Err(disproven(
                RefusalKind::NonFinite,
                "sweep patch carries a non-finite vertex",
            ));
        }
        let [u, v] = param;
        if !u.is_finite() || !v.is_finite() {
            return Err(disproven(
                RefusalKind::NonFinite,
                "sweep jet parameter is not finite",
            ));
        }
        Ok(CarrierJet::new(
            patch.point(u, v),
            patch.du(u, v),
            patch.dv(u, v),
        ))
    }

    fn enclose(
        &self,
        leaf: &LeafSolid,
        face: FaceRef,
        domain: [FaceParam; 2],
    ) -> Result<[[f64; 3]; 2], Cause> {
        let patch = patch_for(leaf, face)?;
        if !patch.finite() {
            return Err(disproven(
                RefusalKind::NonFinite,
                "sweep patch carries a non-finite vertex",
            ));
        }
        let [low, high] = domain;
        if !low.iter().all(|c| c.is_finite()) || !high.iter().all(|c| c.is_finite()) {
            return Err(disproven(
                RefusalKind::NonFinite,
                "sweep enclosure domain is not finite",
            ));
        }
        if low[0] > high[0] || low[1] > high[1] {
            return Err(disproven(
                RefusalKind::R5EnclosureFailed,
                "sweep enclosure domain is not an ordered box",
            ));
        }
        // A bilinear function attains each coordinate's extrema on a
        // rectangle at a corner: the spine interval sweeping the profile
        // enclosure is exactly these four certified corner images.
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for &(u, v) in &[
            (low[0], low[1]),
            (high[0], low[1]),
            (low[0], high[1]),
            (high[0], high[1]),
        ] {
            let point = patch.point(u, v);
            for axis in 0..3 {
                let Some(&coordinate) = point.get(axis) else {
                    continue;
                };
                if let Some(slot) = lo.get_mut(axis) {
                    *slot = slot.min(coordinate);
                }
                if let Some(slot) = hi.get_mut(axis) {
                    *slot = slot.max(coordinate);
                }
            }
        }
        if !lo.iter().all(|c| c.is_finite()) || !hi.iter().all(|c| c.is_finite()) {
            return Err(disproven(
                RefusalKind::R5EnclosureFailed,
                "sweep enclosure did not close on a finite box",
            ));
        }
        Ok([lo, hi])
    }

    fn invert(
        &self,
        leaves: &[LeafSolid],
        pair: FaceIncidencePair,
        _cover: &IntersectionCover,
    ) -> ClaimVerdict {
        let left = pair.left();
        let right = pair.right();
        let (Some(left_leaf), Some(right_leaf)) =
            (leaves.get(left.leaf()), leaves.get(right.leaf()))
        else {
            return ClaimVerdict::Uncertifiable(not_built(CARRIER_LINK));
        };
        let left_patch = match patch_for(left_leaf, left) {
            Ok(patch) => patch,
            Err(cause) => return ClaimVerdict::Uncertifiable(cause),
        };
        let right_patch = match patch_for(right_leaf, right) {
            Ok(patch) => patch,
            Err(cause) => return ClaimVerdict::Uncertifiable(cause),
        };
        if !left_patch.finite() || !right_patch.finite() {
            return ClaimVerdict::Uncertifiable(disproven(
                RefusalKind::NonFinite,
                "sweep pair carries a non-finite vertex",
            ));
        }
        let (left_plane, right_plane) = match (left_patch.plane(), right_patch.plane()) {
            (Some(left_plane), Some(right_plane)) => (left_plane, right_plane),
            _ => {
                // The exact line clip needs two planar charts. A curved pair
                // still admits a certified local chart when a genuine
                // transverse root is found; otherwise it refuses typed.
                let charts = curved_charts(&left_patch, &right_patch);
                if charts.is_empty() {
                    return ClaimVerdict::Uncertifiable(inconclusive(
                        RefusalKind::Conditioning,
                        "curved sweep patch pair yielded no certified transverse chart",
                    ));
                }
                return ClaimVerdict::Certified(charts);
            }
        };

        // Two planes either meet along one line or do not meet transversally.
        let cross_normal = cross(left_plane.normal, right_plane.normal);
        let normal_norm = norm(cross_normal);
        if normal_norm <= LINE_TOL {
            // Coincidence is orientation-free: an opposite plane normal
            // flips the sign of the offset with it.
            let aligned = dot(left_plane.normal, right_plane.normal) >= 0.0;
            let right_offset = if aligned {
                right_plane.offset
            } else {
                -right_plane.offset
            };
            let same_offset = (left_plane.offset - right_offset).abs()
                <= PLANE_TOL * (1.0 + left_plane.offset.abs().max(right_offset.abs()));
            if same_offset {
                return ClaimVerdict::Uncertifiable(inconclusive(
                    RefusalKind::TangentialCurve,
                    "coplanar sweep patches admit no transverse trace",
                ));
            }
            return refuted("parallel sweep patches are disjoint");
        }
        let direction = scale(cross_normal, 1.0 / normal_norm);
        let left_cross = cross(right_plane.normal, direction);
        let right_cross = cross(direction, left_plane.normal);
        let origin = scale(
            add(
                scale(left_cross, left_plane.offset),
                scale(right_cross, right_plane.offset),
            ),
            1.0 / (normal_norm * normal_norm),
        );
        let line = Line { origin, direction };

        let left_clip = match clip_line_to_patch(&left_patch, &left_plane, &line) {
            Ok(Some(interval)) => interval,
            Ok(None) => return refuted("the sweep patches' domains do not meet on their line"),
            Err(detail) => {
                return ClaimVerdict::Uncertifiable(inconclusive(RefusalKind::Conditioning, detail))
            }
        };
        let right_clip = match clip_line_to_patch(&right_patch, &right_plane, &line) {
            Ok(Some(interval)) => interval,
            Ok(None) => return refuted("the sweep patches' domains do not meet on their line"),
            Err(detail) => {
                return ClaimVerdict::Uncertifiable(inconclusive(RefusalKind::Conditioning, detail))
            }
        };
        let low = left_clip.0.max(right_clip.0);
        let high = left_clip.1.min(right_clip.1);
        let slack = LINE_TOL * (1.0 + low.abs().max(high.abs()));
        if high < low - slack {
            return refuted("the sweep patches' clipped trace intervals are disjoint");
        }
        if high - low <= slack {
            return ClaimVerdict::Uncertifiable(inconclusive(
                RefusalKind::TangentialCurve,
                "the sweep patches meet at a single point, not a trace",
            ));
        }

        match certified_chart(
            &left_patch,
            &left_plane,
            &right_patch,
            &right_plane,
            &line,
            low,
            high,
        ) {
            Some(chart) => ClaimVerdict::Certified(vec![chart]),
            None => ClaimVerdict::Uncertifiable(inconclusive(
                RefusalKind::Conditioning,
                "the sweep pair's transverse chart could not be certified",
            )),
        }
    }

    fn class(&self) -> CarrierFamily {
        CarrierFamily::Sweep
    }
}

/// Clips an infinite line against the convex parameter-domain polygon of one
/// planar chart, returning its world-parameter interval `[t0, t1]`.
///
/// `Ok(None)` is a provably empty intersection; `Err(detail)` is a chart whose
/// domain is not the convex polygon the clip needs (the caller refuses typed).
fn clip_line_to_patch(
    patch: &Patch,
    plane: &Plane,
    line: &Line,
) -> Result<Option<(f64, f64)>, &'static str> {
    let (e1, e2) = plane_basis(plane.normal);
    let polygon = patch.polygon();
    if polygon.len() < 3 {
        return Err("sweep patch domain is degenerate");
    }
    let mut poly: Vec<(f64, f64)> = Vec::with_capacity(polygon.len());
    for &point in &polygon {
        poly.push((dot(point, e1), dot(point, e2)));
    }
    let area = signed_area(&poly);
    if area.abs() <= TINY {
        return Err("sweep patch domain has no planar area");
    }
    if area < 0.0 {
        poly.reverse();
    }
    if !is_convex(&poly) {
        return Err("sweep patch domain is not convex");
    }

    let origin = (dot(line.origin, e1), dot(line.origin, e2));
    let direction = (dot(line.direction, e1), dot(line.direction, e2));
    let mut low = f64::NEG_INFINITY;
    let mut high = f64::INFINITY;
    let count = poly.len();
    for index in 0..count {
        let Some(&a) = poly.get(index) else {
            return Err("sweep patch domain is not addressable");
        };
        let Some(&b) = poly.get((index + 1) % count) else {
            return Err("sweep patch domain is not addressable");
        };
        let edge = (b.0 - a.0, b.1 - a.1);
        // Inside the CCW polygon is left of the directed edge:
        // cross(edge, q(t) - a) >= 0.
        let constant = edge.0 * (origin.1 - a.1) - edge.1 * (origin.0 - a.0);
        let slope = edge.0 * direction.1 - edge.1 * direction.0;
        if slope.abs() <= TINY {
            if constant < -LINE_TOL {
                return Ok(None);
            }
        } else if slope > 0.0 {
            low = low.max(-constant / slope);
        } else {
            high = high.min(-constant / slope);
        }
        if low > high {
            return Ok(None);
        }
    }
    if !low.is_finite() || !high.is_finite() {
        return Ok(None);
    }
    Ok(Some((low, high)))
}

/// Builds the local regular chart of a certified transverse planar trace.
///
/// The chart is the exact affine intersection of the two patches. Its
/// existence witness is a Banach contraction of the Newton self-map: the
/// bilinear remainder is bounded by the chart's cross coefficient, and the
/// parameter radius is chosen so the contraction is at most one half. The
/// Jacobian interval is the rigorous corner enclosure of the 3x3 minor
/// (multiaffine in the four chart parameters, so its extrema sit at corners).
fn certified_chart(
    left: &Patch,
    left_plane: &Plane,
    right: &Patch,
    right_plane: &Plane,
    line: &Line,
    low: f64,
    high: f64,
) -> Option<RegularChart> {
    let middle = 0.5 * (low + high);
    let center = line.at(middle);
    let left_param = parameters_of(left, left_plane, center)?;
    let right_param = parameters_of(right, right_plane, center)?;

    // Full 3x4 Jacobian columns of F(u,v,s,t) = X_left - X_right at the
    // trace's midpoint: A_u, A_v, -B_s, -B_t.
    let columns = [
        left.du(left_param.0, left_param.1),
        left.dv(left_param.0, left_param.1),
        scale(right.du(right_param.0, right_param.1), -1.0),
        scale(right.dv(right_param.0, right_param.1), -1.0),
    ];

    // Choose the free (trace) parameter and certify the 3x3 minor at the
    // midpoint; the minor must be non-singular.
    type BestMinor = (usize, [Vec3; 3], f64);
    let mut best: Option<BestMinor> = None;
    for free in 0..4 {
        let minor = minor_columns(&columns, free);
        let determinant = det3(minor[0], minor[1], minor[2]);
        if !determinant.is_finite() || determinant.abs() <= TINY {
            continue;
        }
        let better = match best {
            Some((_, _, magnitude)) => determinant.abs() > magnitude,
            None => true,
        };
        if better {
            best = Some((free, minor, determinant));
        }
    }
    let (free, minor, center_determinant) = best?;

    // The reported interval is the exact corner enclosure over the whole
    // parameter box. Each column is affine in one parameter, so the
    // determinant is multiaffine and its extrema are at the 16 corners.
    let mut interval_low = f64::INFINITY;
    let mut interval_high = f64::NEG_INFINITY;
    for &u in &[0.0, 1.0] {
        for &v in &[0.0, 1.0] {
            for &s in &[0.0, 1.0] {
                for &t in &[0.0, 1.0] {
                    let corner_columns = [
                        left.du(u, v),
                        left.dv(u, v),
                        scale(right.du(s, t), -1.0),
                        scale(right.dv(s, t), -1.0),
                    ];
                    let corner_minor = minor_columns(&corner_columns, free);
                    let determinant = det3(corner_minor[0], corner_minor[1], corner_minor[2]);
                    interval_low = interval_low.min(determinant);
                    interval_high = interval_high.max(determinant);
                }
            }
        }
    }
    let interval_nonsingular = interval_low.is_finite()
        && interval_high.is_finite()
        && ((interval_low > 0.0 && interval_high > 0.0)
            || (interval_low < 0.0 && interval_high < 0.0));
    if !interval_nonsingular {
        return None;
    }

    // The quadratic remainder is the bilinear cross term of the patch whose
    // two parameters are both solved (the free parameter is dropped).
    let quadratic = match free {
        0 | 1 => right.cross_coefficient(),
        2 | 3 => left.cross_coefficient(),
        _ => return None,
    };
    let inverse_norm = inverse_frobenius_norm(minor, center_determinant)?;
    let remainder = inverse_norm * norm(quadratic) * std::f64::consts::SQRT_2;
    let radius_param = if remainder > TINY {
        (0.5 / remainder).min(0.25)
    } else {
        0.25
    };
    let contraction = (remainder * radius_param).min(0.5);
    if !(0.0..1.0).contains(&contraction) || !radius_param.is_finite() {
        return None;
    }

    // Map the parameter ball to a world-coordinate box containing it.
    let scale_world = left.scale().max(right.scale()).max(1.0);
    let slack = PLANE_TOL * scale_world;
    let mut radius = [0.0f64; 3];
    for axis in 0..3 {
        let bound = left.derivative_bound(axis) + right.derivative_bound(axis);
        let value = bound * radius_param + slack;
        let slot = radius.get_mut(axis)?;
        *slot = value;
        if !value.is_finite() || value <= 0.0 {
            return None;
        }
    }

    let witness = UniquenessWitness::certified(center, radius, contraction)?;
    // The chart is a graph over the world axis the trace runs along.
    let mut projection = 0usize;
    for axis in 1..3 {
        if line.direction.get(axis).copied().unwrap_or(0.0).abs()
            > line.direction.get(projection).copied().unwrap_or(0.0).abs()
        {
            projection = axis;
        }
    }
    RegularChart::from_parts(
        projection as u8,
        (interval_low, interval_high),
        witness,
        Vec::new(),
    )
}

/// Finds certified local charts of a curved (non-planar) patch pair.
///
/// A curved pair has no plane-line clip. Instead the carrier fixes one chart
/// parameter at a few interior stations, solves the three remaining
/// parameters from `X_left = X_right` with Newton, and keeps only roots whose
/// local 3x3 minor is non-singular. Absence of a root is not a refutation: the
/// search is a seed generator, never the completeness authority, so an empty
/// result stays `Inconclusive`.
fn curved_charts(left: &Patch, right: &Patch) -> Vec<RegularChart> {
    let mut charts: Vec<RegularChart> = Vec::new();
    for free in 0..4 {
        for &value in &[0.25, 0.5, 0.75] {
            let Some(params) = solve_fixed(left, right, free, value) else {
                continue;
            };
            if let Some(chart) = chart_at_params(left, right, params, free) {
                charts.push(chart);
                if charts.len() >= 4 {
                    return charts;
                }
            }
        }
    }
    charts
}

/// Solves `X_left(u, v) = X_right(s, t)` for the three parameters that are not
/// `free`, with the free parameter held at `value`.
fn solve_fixed(left: &Patch, right: &Patch, free: usize, value: f64) -> Option<[f64; 4]> {
    let mut other = [0.5f64; 3];
    let world_scale = left.scale().max(right.scale()).max(1.0);
    for _ in 0..48 {
        let params = with_free(free, value, &other);
        let [u, v, s, t] = params;
        let residual = sub(left.point(u, v), right.point(s, t));
        let columns = [
            left.du(u, v),
            left.dv(u, v),
            scale(right.du(s, t), -1.0),
            scale(right.dv(s, t), -1.0),
        ];
        let minor = minor_columns(&columns, free);
        let determinant = det3(minor[0], minor[1], minor[2]);
        if !determinant.is_finite() || determinant.abs() <= TINY {
            return None;
        }
        let rhs = scale(residual, -1.0);
        let delta = [
            det3(rhs, minor[1], minor[2]) / determinant,
            det3(minor[0], rhs, minor[2]) / determinant,
            det3(minor[0], minor[1], rhs) / determinant,
        ];
        for (slot, step) in other.iter_mut().zip(delta.iter()) {
            *slot += *step;
        }
        if !other.iter().all(|c| c.is_finite()) {
            return None;
        }
        if norm(delta) <= 1.0e-13 || norm(residual) <= 1.0e-13 * world_scale {
            break;
        }
    }
    let params = with_free(free, value, &other);
    let [u, v, s, t] = params;
    let world_scale = left.scale().max(right.scale()).max(1.0);
    if norm(sub(left.point(u, v), right.point(s, t))) > 1.0e-9 * world_scale {
        return None;
    }
    const PARAM_SLACK: f64 = 1.0e-8; // H-3: dimensionless parameter slack
    if params
        .iter()
        .any(|coordinate| !(-PARAM_SLACK..=1.0 + PARAM_SLACK).contains(coordinate))
    {
        return None;
    }
    Some([
        params[0].clamp(0.0, 1.0),
        params[1].clamp(0.0, 1.0),
        params[2].clamp(0.0, 1.0),
        params[3].clamp(0.0, 1.0),
    ])
}

/// Builds a local regular chart around one solved transverse root.
fn chart_at_params(
    left: &Patch,
    right: &Patch,
    params: [f64; 4],
    free: usize,
) -> Option<RegularChart> {
    let [u, v, s, t] = params;
    let center = left.point(u, v);
    let columns = [
        left.du(u, v),
        left.dv(u, v),
        scale(right.du(s, t), -1.0),
        scale(right.dv(s, t), -1.0),
    ];
    let minor = minor_columns(&columns, free);
    let center_determinant = det3(minor[0], minor[1], minor[2]);
    if !center_determinant.is_finite() || center_determinant.abs() <= TINY {
        return None;
    }

    let quadratic = match free {
        0 | 1 => right.cross_coefficient(),
        2 | 3 => left.cross_coefficient(),
        _ => return None,
    };
    let inverse_norm = inverse_frobenius_norm(minor, center_determinant)?;
    let remainder = inverse_norm * norm(quadratic) * std::f64::consts::SQRT_2;
    let radius_param = if remainder > TINY {
        (0.5 / remainder).min(0.05)
    } else {
        0.05
    };
    let contraction = (remainder * radius_param).min(0.5);
    if !(0.0..1.0).contains(&contraction) || !radius_param.is_finite() {
        return None;
    }

    // The determinant is multiaffine on the local parameter box, so its
    // extrema are at the box corners (the free parameter stays fixed).
    let mut interval_low = f64::INFINITY;
    let mut interval_high = f64::NEG_INFINITY;
    for bits in 0..8usize {
        let mut corner = params;
        let mut slot = 0usize;
        for index in 0..4 {
            if index == free {
                continue;
            }
            let sign = if (bits >> slot) & 1 == 1 { 1.0 } else { -1.0 };
            let current = params.get(index).copied()?;
            if let Some(slot_value) = corner.get_mut(index) {
                *slot_value = (current + sign * radius_param).clamp(0.0, 1.0);
            }
            slot += 1;
        }
        let corner_columns = [
            left.du(corner[0], corner[1]),
            left.dv(corner[0], corner[1]),
            scale(right.du(corner[2], corner[3]), -1.0),
            scale(right.dv(corner[2], corner[3]), -1.0),
        ];
        let corner_minor = minor_columns(&corner_columns, free);
        let determinant = det3(corner_minor[0], corner_minor[1], corner_minor[2]);
        interval_low = interval_low.min(determinant);
        interval_high = interval_high.max(determinant);
    }
    let interval_nonsingular = interval_low.is_finite()
        && interval_high.is_finite()
        && ((interval_low > 0.0 && interval_high > 0.0)
            || (interval_low < 0.0 && interval_high < 0.0));
    if !interval_nonsingular {
        return None;
    }

    let scale_world = left.scale().max(right.scale()).max(1.0);
    let slack = PLANE_TOL * scale_world;
    let mut radius = [0.0f64; 3];
    for axis in 0..3 {
        let bound = left.derivative_bound(axis) + right.derivative_bound(axis);
        let value = bound * radius_param + slack;
        let slot = radius.get_mut(axis)?;
        *slot = value;
        if !value.is_finite() || value <= 0.0 {
            return None;
        }
    }

    let witness = UniquenessWitness::certified(center, radius, contraction)?;
    let left_normal = cross(left.du(u, v), left.dv(u, v));
    let right_normal = cross(right.du(s, t), right.dv(s, t));
    let trace = cross(left_normal, right_normal);
    let mut projection = 0usize;
    for axis in 1..3 {
        if trace.get(axis).copied().unwrap_or(0.0).abs()
            > trace.get(projection).copied().unwrap_or(0.0).abs()
        {
            projection = axis;
        }
    }
    RegularChart::from_parts(
        projection as u8,
        (interval_low, interval_high),
        witness,
        Vec::new(),
    )
}

/// Places the free parameter at `value` and the three solved parameters in
/// their stored order.
fn with_free(free: usize, value: f64, other: &[f64; 3]) -> [f64; 4] {
    let mut params = [value; 4];
    let mut slot = 0usize;
    for index in 0..4 {
        if index == free {
            continue;
        }
        if let Some(solved) = other.get(slot) {
            if let Some(slot_value) = params.get_mut(index) {
                *slot_value = *solved;
            }
        }
        slot += 1;
    }
    params
}

/// The 3x3 minor of the columns with one (the free parameter) removed.
fn minor_columns(columns: &[Vec3; 4], free: usize) -> [Vec3; 3] {
    let mut minor = [[0.0; 3]; 3];
    let mut slot = 0usize;
    for (index, column) in columns.iter().enumerate() {
        if index == free {
            continue;
        }
        if let Some(target) = minor.get_mut(slot) {
            *target = *column;
        }
        slot += 1;
    }
    minor
}

/// The Frobenius norm of the inverse of a non-singular 3x3 matrix given by
/// columns. Row `i` of the inverse is the cross product of the other two
/// columns divided by the determinant.
fn inverse_frobenius_norm(columns: [Vec3; 3], determinant: f64) -> Option<f64> {
    if determinant.abs() <= TINY {
        return None;
    }
    let first = cross(columns[1], columns[2]);
    let second = cross(columns[2], columns[0]);
    let third = cross(columns[0], columns[1]);
    let squared = dot(first, first) + dot(second, second) + dot(third, third);
    let norm = squared.sqrt() / determinant.abs();
    if norm.is_finite() {
        Some(norm)
    } else {
        None
    }
}

/// Inverts the planar bilinear chart at a point on the chart (Newton on the
/// two parameter coordinates).
fn parameters_of(patch: &Patch, plane: &Plane, point: Vec3) -> Option<(f64, f64)> {
    let (e1, e2) = plane_basis(plane.normal);
    let q00 = (dot(patch.p00, e1), dot(patch.p00, e2));
    let q10 = (dot(patch.p10, e1), dot(patch.p10, e2));
    let q01 = (dot(patch.p01, e1), dot(patch.p01, e2));
    let q11 = (dot(patch.p11, e1), dot(patch.p11, e2));
    let a = (q10.0 - q00.0, q10.1 - q00.1);
    let b = (q01.0 - q00.0, q01.1 - q00.1);
    let c = (q11.0 - q10.0 - q01.0 + q00.0, q11.1 - q10.1 - q01.1 + q00.1);
    let target = (dot(point, e1), dot(point, e2));
    let mut uv = (0.5f64, 0.5f64);
    for _ in 0..32 {
        let (u, v) = uv;
        let fx = q00.0 + u * a.0 + v * b.0 + u * v * c.0 - target.0;
        let fy = q00.1 + u * a.1 + v * b.1 + u * v * c.1 - target.1;
        let residual = (fx * fx + fy * fy).sqrt();
        if residual <= 1.0e-13 * (1.0 + target.0.abs().max(target.1.abs())) {
            break;
        }
        let ju = (a.0 + v * c.0, a.1 + v * c.1);
        let jv = (b.0 + u * c.0, b.1 + u * c.1);
        let determinant = ju.0 * jv.1 - ju.1 * jv.0;
        if determinant.abs() <= TINY {
            return None;
        }
        let du = (fx * jv.1 - fy * jv.0) / determinant;
        let dv = (ju.0 * fy - ju.1 * fx) / determinant;
        uv = (u - du, v - dv);
        if !uv.0.is_finite() || !uv.1.is_finite() {
            return None;
        }
    }
    let (u, v) = uv;
    if !(-1.0e-9..=1.0 + 1.0e-9).contains(&u) || !(-1.0e-9..=1.0 + 1.0e-9).contains(&v) {
        return None;
    }
    Some((u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)))
}

/// An orthonormal basis `(e1, e2)` of the plane normal to `normal`.
fn plane_basis(normal: Vec3) -> (Vec3, Vec3) {
    let seed = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = unit(cross(normal, seed)).unwrap_or([1.0, 0.0, 0.0]);
    let e2 = cross(normal, e1);
    (e1, e2)
}

/// The signed area of a closed 2-D polygon.
fn signed_area(poly: &[(f64, f64)]) -> f64 {
    let count = poly.len();
    let mut area = 0.0;
    for index in 0..count {
        let Some(&a) = poly.get(index) else {
            continue;
        };
        let Some(&b) = poly.get((index + 1) % count) else {
            continue;
        };
        area += a.0 * b.1 - b.0 * a.1;
    }
    area * 0.5
}

/// Whether a closed CCW polygon is convex.
fn is_convex(poly: &[(f64, f64)]) -> bool {
    let count = poly.len();
    if count < 3 {
        return false;
    }
    let mut sign: f64 = 0.0;
    for index in 0..count {
        let Some(&a) = poly.get(index) else {
            return false;
        };
        let Some(&b) = poly.get((index + 1) % count) else {
            return false;
        };
        let Some(&c) = poly.get((index + 2) % count) else {
            return false;
        };
        let turn = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
        if turn.abs() <= TINY {
            continue;
        }
        if sign == 0.0 {
            sign = turn;
        } else if sign * turn < 0.0 {
            return false;
        }
    }
    sign != 0.0
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: Vec3, factor: f64) -> Vec3 {
    [a[0] * factor, a[1] * factor, a[2] * factor]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: Vec3) -> Option<Vec3> {
    let length = norm(a);
    if length.is_finite() && length > TINY {
        Some(scale(a, 1.0 / length))
    } else {
        None
    }
}

fn det3(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    dot(a, cross(b, c))
}

/// The spine-frame sweep carrier (RZ-40c).
#[derive(Clone, Copy, Debug, Default)]
pub struct SweepCarrier;

#[cfg(test)]
mod tests {
    use super::*;

    use truck_epistemics::realize::CauseInfo;

    trait TestResult<T> {
        fn or_fail(self, msg: &str) -> Result<T, String>;
    }

    impl<T> TestResult<T> for Option<T> {
        fn or_fail(self, msg: &str) -> Result<T, String> {
            self.ok_or_else(|| msg.to_string())
        }
    }

    impl<T, E: std::fmt::Debug> TestResult<T> for Result<T, E> {
        fn or_fail(self, msg: &str) -> Result<T, String> {
            self.map_err(|err| format!("{msg}: {err:?}"))
        }
    }

    use crate::boolean::nary::{
        carrier_for_family, nary_contact, CarrierFamily, LeafBoundary, PairOutcome,
    };

    /// The eight vertices of an axis-aligned box, in the local order used by
    /// the six face loops below.
    fn box_vertices(origin: [f64; 3], size: [f64; 3]) -> Vec<[f64; 3]> {
        let [x, y, z] = origin;
        let [dx, dy, dz] = size;
        vec![
            [x, y, z],
            [x + dx, y, z],
            [x + dx, y + dy, z],
            [x, y + dy, z],
            [x, y, z + dz],
            [x + dx, y, z + dz],
            [x + dx, y + dy, z + dz],
            [x, y + dy, z + dz],
        ]
    }

    /// The authored six-face prism (RZ-22c's rectangle-prism fixture): the
    /// outward loops of the analytic leaf family, every loop edge a line.
    fn prism_boundary(origin: [f64; 3], size: [f64; 3]) -> Result<LeafBoundary, String> {
        let loops = vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ];
        let faces = loops
            .into_iter()
            .map(|loop_| {
                let carriers = vec![CarrierClass::Line; loop_.len()];
                (loop_, carriers)
            })
            .collect();
        LeafBoundary::from_parts(box_vertices(origin, size), faces)
            .or_fail("the prism fixture is a closed, oriented boundary")
    }

    fn prism_leaf(witness: u64, origin: [f64; 3], size: [f64; 3]) -> Result<LeafSolid, String> {
        Ok(LeafSolid::from_boundary(
            witness,
            prism_boundary(origin, size)?,
        ))
    }

    /// The shim's tetrahedron fixture: a plain triangular face with no spine.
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
        .or_fail("the tetrahedron fixture is closed and oriented")
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter()
            .zip(b.iter())
            .all(|(x, y)| (x - y).abs() <= 1.0e-12)
    }

    #[test]
    fn the_spine_frame_carrier_evaluates_the_authored_prism_patch() -> Result<(), String> {
        let carrier = SweepCarrier;
        let leaf = prism_leaf(7, [0.0, 0.0, 0.0], [1.0, 1.0, 2.0])?;
        let face = FaceRef::new(0, 0);

        // The four chart corners are exactly the authored face corners.
        let loop_ = leaf
            .boundary()
            .faces()
            .first()
            .or_fail("the prism has faces")?
            .loop_()
            .to_vec();
        let vertices = leaf.boundary().vertices();
        let authored: Vec<[f64; 3]> = loop_
            .iter()
            .map(|&index| vertices.get(index).copied().or_fail("valid vertex index"))
            .collect::<Result<Vec<_>, _>>()?;
        let corners = [
            carrier.eval(&leaf, face, [0.0, 0.0]).or_fail("corner")?,
            carrier.eval(&leaf, face, [1.0, 0.0]).or_fail("corner")?,
            carrier.eval(&leaf, face, [0.0, 1.0]).or_fail("corner")?,
            carrier.eval(&leaf, face, [1.0, 1.0]).or_fail("corner")?,
        ];
        for corner in &corners {
            assert!(
                authored.iter().any(|point| close(*point, *corner)),
                "every chart corner is an authored face corner: {corner:?}"
            );
        }
        for point in &authored {
            assert!(
                corners.iter().any(|corner| close(*point, *corner)),
                "every authored corner is a chart corner: {point:?}"
            );
        }

        // A bilinear chart's centre is the average of its corners.
        let centre = carrier.eval(&leaf, face, [0.5, 0.5]).or_fail("centre")?;
        let average = [
            corners.iter().map(|p| p[0]).sum::<f64>() / 4.0,
            corners.iter().map(|p| p[1]).sum::<f64>() / 4.0,
            corners.iter().map(|p| p[2]).sum::<f64>() / 4.0,
        ];
        assert!(
            close(centre, average),
            "the chart centre is the corner mean"
        );

        // The jet is the analytic first derivative (checked against a
        // central difference of the same carrier).
        let (u, v) = (0.3, 0.7);
        let step = 1.0e-6;
        let jet = carrier.jet(&leaf, face, [u, v]).or_fail("jet")?;
        assert!(close(
            jet.point(),
            carrier.eval(&leaf, face, [u, v]).or_fail("point")?
        ));
        let plus_u = carrier.eval(&leaf, face, [u + step, v]).or_fail("u+")?;
        let minus_u = carrier.eval(&leaf, face, [u - step, v]).or_fail("u-")?;
        let plus_v = carrier.eval(&leaf, face, [u, v + step]).or_fail("v+")?;
        let minus_v = carrier.eval(&leaf, face, [u, v - step]).or_fail("v-")?;
        for axis in 0..3 {
            let pu = plus_u.get(axis).copied().or_fail("plus_u axis")?;
            let mu = minus_u.get(axis).copied().or_fail("minus_u axis")?;
            let pv = plus_v.get(axis).copied().or_fail("plus_v axis")?;
            let mv = minus_v.get(axis).copied().or_fail("minus_v axis")?;
            let jdu = jet.du().get(axis).copied().or_fail("jet du axis")?;
            let jdv = jet.dv().get(axis).copied().or_fail("jet dv axis")?;
            let du = (pu - mu) / (2.0 * step);
            let dv = (pv - mv) / (2.0 * step);
            assert!((du - jdu).abs() <= 1.0e-6, "du axis {axis}"); // H-3: FD jet test tolerance
            assert!((dv - jdv).abs() <= 1.0e-6, "dv axis {axis}"); // H-3: FD jet test tolerance
        }

        // The certified enclosure is the authored face box (spine interval
        // sweeping the profile enclosure), not a sample.
        let [enc_lo, enc_hi] = carrier
            .enclose(&leaf, face, [[0.0, 0.0], [1.0, 1.0]])
            .or_fail("enclosure")?;
        let [box_lo, box_hi] = leaf.boundary().face_bbox(0).or_fail("face box")?;
        for ((a, b), (c, d)) in enc_lo
            .iter()
            .zip(box_lo.iter())
            .zip(enc_hi.iter().zip(box_hi.iter()))
        {
            assert!((a - b).abs() <= 1.0e-12); // H-3: unit-box test tolerance
            assert!((c - d).abs() <= 1.0e-12); // H-3: unit-box test tolerance
        }
        assert_eq!(carrier.class(), CarrierFamily::Sweep);
        Ok(())
    }

    #[test]
    fn a_plain_triangular_cap_keeps_the_typed_not_built_refusal() -> Result<(), String> {
        let carrier = SweepCarrier;
        let leaf = LeafSolid::from_boundary(1, tetra_boundary()?);
        let cause = carrier
            .eval(&leaf, FaceRef::new(0, 0), [0.0, 0.0])
            .expect_err("a face with no spine is outside the family");
        assert_eq!(cause.evidence().residual.as_deref(), Some(CARRIER_LINK));
        assert_eq!(cause.backing(), Backing::NotBuilt);

        let pair = FaceIncidencePair::new(FaceRef::new(0, 0), FaceRef::new(0, 1));
        let cover = IntersectionCover::default();
        match carrier.invert(std::slice::from_ref(&leaf), pair, &cover) {
            ClaimVerdict::Uncertifiable(cause) => {
                assert_eq!(cause.evidence().residual.as_deref(), Some(CARRIER_LINK));
                assert_eq!(cause.backing(), Backing::NotBuilt);
            }
            ClaimVerdict::Certified(other_c) => {
                return Err(format!(
                    "expected NotBuilt refusal, got Certified({other_c:?})"
                ));
            }
            ClaimVerdict::CertifiedChain(other_c) => {
                return Err(format!(
                    "expected NotBuilt refusal, got CertifiedChain({other_c:?})"
                ));
            }
            ClaimVerdict::Refuted(other_r) => {
                return Err(format!(
                    "expected NotBuilt refusal, got Refuted({other_r:?})"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn a_prism_leaf_pair_reaches_r2_with_a_real_trace_set() -> Result<(), String> {
        let a = prism_leaf(11, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])?;
        let b = prism_leaf(13, [0.5, 0.5, 0.5], [1.0, 1.0, 1.0])?;

        // The R2 dispatch resolves every carrier tag and returns a real
        // Contacts value: actual broadphase pairs plus their incidence cover.
        let contacts = nary_contact(&[a.clone(), b.clone()])
            .or_fail("the swept leaves reach the R2 dispatch")?;
        assert!(!contacts.is_empty(), "the overlapping prisms have pairs");
        assert_eq!(
            contacts.cover().face_incidence().len(),
            contacts.len(),
            "every pair is carried into the cover"
        );
        // RZ-40: R2 resolves every prism pair through the carrier dispatch, so
        // the overlapping walls carry certified traces (or typed refutations)
        // instead of the shim's blanket Unresolved outcome.
        assert!(contacts.pairs().iter().all(|pair| match pair.outcome() {
            PairOutcome::Certified(charts) => !charts.is_empty(),
            PairOutcome::Refused(_) => true,
            PairOutcome::Unresolved(_) => false,
        }));
        assert!(
            contacts
                .pairs()
                .iter()
                .any(|pair| pair.outcome().is_certified()),
            "the overlapping prisms certify at least one transverse pair"
        );

        // The sweep carrier is a real carrier for those faces, not the shim's
        // blanket refusal: eval/jet/enclose answer on both leaves.
        let carrier = carrier_for_family(CarrierFamily::Sweep);
        assert_eq!(carrier.class(), CarrierFamily::Sweep);
        for leaf in [&a, &b] {
            let value = carrier
                .eval(leaf, FaceRef::new(0, 1), [0.25, 0.75])
                .or_fail("the sweep carrier evaluates the prism wall")?;
            assert!(value.iter().all(|coordinate| coordinate.is_finite()));
            assert!(carrier.jet(leaf, FaceRef::new(0, 1), [0.25, 0.75]).is_ok());
            assert!(carrier
                .enclose(leaf, FaceRef::new(0, 1), [[0.0, 0.0], [1.0, 1.0]])
                .is_ok());
        }
        Ok(())
    }

    #[test]
    fn invert_certifies_a_transverse_prism_pair() -> Result<(), String> {
        let a = prism_leaf(21, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])?;
        let b = prism_leaf(22, [0.5, 0.5, 0.5], [1.0, 1.0, 1.0])?;
        let carrier = SweepCarrier;
        let cover = IntersectionCover::default();
        // A's top wall (face 1, z = 1) against B's left wall (face 5,
        // x = 0.5): a transverse line from (0.5, 0.5, 1) to (0.5, 1, 1).
        let pair = FaceIncidencePair::new(FaceRef::new(0, 1), FaceRef::new(1, 5));
        match carrier.invert(&[a, b], pair, &cover) {
            ClaimVerdict::Certified(charts) => {
                assert!(!charts.is_empty(), "the transverse pair has a chart");
                for chart in charts {
                    let (lo, hi) = chart.jacobian_interval();
                    assert!(
                        (lo > 0.0 && hi > 0.0) || (lo < 0.0 && hi < 0.0),
                        "the Jacobian interval strictly excludes zero"
                    );
                    assert!(chart.existence().contraction() < 1.0);
                    assert!(chart.projection() < 3);
                }
            }
            ClaimVerdict::CertifiedChain(other_c) => {
                return Err(format!(
                    "expected Certified prism charts, got CertifiedChain({other_c:?})"
                ));
            }
            ClaimVerdict::Refuted(other_r) => {
                return Err(format!(
                    "expected Certified prism charts, got Refuted({other_r:?})"
                ));
            }
            ClaimVerdict::Uncertifiable(other_u) => {
                return Err(format!(
                    "expected Certified prism charts, got Uncertifiable({other_u:?})"
                ));
            }
        }
        Ok(())
    }

    /// A twisted prism (the same closed incidence as the box, with the top
    /// ring rotated by 45 degrees): its side charts are genuinely curved.
    fn twisted_boundary(origin: [f64; 3]) -> Result<LeafBoundary, String> {
        let [x, y, z] = origin;
        let vertices = vec![
            [x + 1.0, y + 1.0, z],
            [x - 1.0, y + 1.0, z],
            [x - 1.0, y - 1.0, z],
            [x + 1.0, y - 1.0, z],
            [x + 1.0, y, z + 1.0],
            [x, y + 1.0, z + 1.0],
            [x - 1.0, y, z + 1.0],
            [x, y - 1.0, z + 1.0],
        ];
        let loops = vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ];
        let faces = loops
            .into_iter()
            .map(|loop_| {
                let carriers = vec![CarrierClass::Line; loop_.len()];
                (loop_, carriers)
            })
            .collect();
        LeafBoundary::from_parts(vertices, faces)
            .or_fail("the twisted prism fixture is a closed, oriented boundary")
    }

    #[test]
    fn invert_certifies_a_transverse_curved_pair() -> Result<(), String> {
        let a = LeafSolid::from_boundary(41, twisted_boundary([0.0, 0.0, 0.0])?);
        let b = LeafSolid::from_boundary(42, twisted_boundary([0.5, 0.5, 0.0])?);
        let carrier = SweepCarrier;
        let cover = IntersectionCover::default();
        let mut certified = false;
        for left_face in 0..6u32 {
            for right_face in 0..6u32 {
                let pair =
                    FaceIncidencePair::new(FaceRef::new(0, left_face), FaceRef::new(1, right_face));
                if let ClaimVerdict::Certified(charts) =
                    carrier.invert(&[a.clone(), b.clone()], pair, &cover)
                {
                    if !charts.is_empty() {
                        certified = true;
                        for chart in charts {
                            let (lo, hi) = chart.jacobian_interval();
                            assert!(
                                (lo > 0.0 && hi > 0.0) || (lo < 0.0 && hi < 0.0),
                                "the curved chart's Jacobian interval excludes zero"
                            );
                            assert!(chart.existence().contraction() < 1.0);
                        }
                    }
                }
            }
        }
        assert!(
            certified,
            "at least one twisted side pair must certify a transverse chart"
        );
        Ok(())
    }

    #[test]
    fn invert_refutes_disjoint_parallel_walls_and_refuses_coplanar_ones() -> Result<(), String> {
        let a = prism_leaf(31, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])?;
        let b = prism_leaf(32, [0.5, 0.5, 0.5], [1.0, 1.0, 1.0])?;
        let carrier = SweepCarrier;
        let cover = IntersectionCover::default();

        // A's top wall z = 1 and B's bottom wall z = 0.5 are parallel and
        // disjoint: a provable refutation.
        let disjoint = FaceIncidencePair::new(FaceRef::new(0, 1), FaceRef::new(1, 0));
        assert!(matches!(
            carrier.invert(&[a.clone(), b.clone()], disjoint, &cover),
            ClaimVerdict::Refuted(_)
        ));

        // A's right wall x = 1 and an adjacent leaf's left wall x = 1 are
        // coplanar: no transverse trace is certified (never a guess).
        let c = prism_leaf(33, [1.0, 0.0, 0.0], [1.0, 1.0, 1.0])?;
        let coplanar = FaceIncidencePair::new(FaceRef::new(0, 3), FaceRef::new(2, 5));
        assert!(matches!(
            carrier.invert(&[a, b, c], coplanar, &cover),
            ClaimVerdict::Uncertifiable(_)
        ));
        Ok(())
    }
}
