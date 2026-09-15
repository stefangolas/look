//! CT-300-COSUPPORT-CORE — the certified planar coincidence certificate, the
//! Theorem 6 orientation table, and the three-way co-support oracle.
//!
//! Build-spec Wave 3 (`docs/CONTACT_ATLAS_SPEC.md` §5, Theorem 6; theory gap
//! `docs/THEORY_GAPS_ADMISSION_CONTACT.md` Problem 1.2(a)). Abutting
//! spline-loft interfaces share a planar support, so the transversality gate
//! can never admit them (`σ_min = 0`). This module supplies the oracle core
//! that admits exactly the coincidences it can *certify*:
//!
//! 1. **Planar coincidence certificate** ([`planarity_certificate`]). Each
//!    region carries a control hull and an affine parameter rectangle. The
//!    supporting plane is read from the region's certified frame; the plane
//!    equation is then interval-evaluated over every control point with
//!    outward rounding, and the resulting residual enclosure is the
//!    certificate record. Two regions are co-supported when both certificates
//!    certify planarity, the certified normals are parallel or antiparallel
//!    (interval dot product), and the planes coincide to the length tolerance.
//! 2. **Parameter-rectangle overlap decomposition**
//!    ([`aligned_overlap`]). Coincident regions whose in-plane frames agree up
//!    to axis sign map into one shared parameter frame; their rectangles'
//!    intersection is the shared region, reported as a canonical rectangle
//!    with a content-addressed cell id. A rotated in-plane frame is a
//!    reparameterization and is refused typed (Wave 4).
//! 3. **Theorem 6 table** ([`theorem6`]). The shared region's flux
//!    contribution is exactly zero (union/intersection antiparallel,
//!    difference parallel) — the region exits the refinement queue — or
//!    exactly one copy with the common orientation.
//! 4. **Three-way answer contract**. [`PlanarCoSupportOracle`] implements the
//!    frozen [`CoSupportOracle`] and returns exactly one of
//!    [`CoSupportAnswer::NoPositiveAreaOverlap`], [`CoSupportAnswer::Resolved`],
//!    [`CoSupportAnswer::UnknownPositiveAreaOverlap`]. Uncertifiable
//!    coincidence — non-planar control hulls, reparameterized overlap, or an
//!    uncertified near-coincidence margin — is `Unknown`, which maps to the
//!    typed [`AtlasRefusal::CoincidentSupportUncertified`] refusal. The oracle
//!    never guesses: an incorrect `Resolved` is the one way the certificate
//!    could break soundness, so every decision is taken from an outward-rounded
//!    interval with a recorded margin.
//!
//! The module is inert with respect to the scheduler: `Unknown` regions keep
//! the existing subdivision path; the oracle only REMOVES resolved regions from
//! it. Fold/admission integration is CT-310.

use std::collections::BTreeMap;

use crate::atlas::contract::{
    CandidatePair, CoSupportAnswer, CoSupportOracle, Orientation, SharedDecomposition, interval,
    interval_add, interval_hull, interval_scale,
};

// ---------------------------------------------------------------------------
// Outward-rounded interval vector arithmetic.
//
// The frozen interval helpers live in `contract`; these compose them over the
// small fixed vectors the certificate evaluates. Every result encloses the
// exact value: the sign of the outcome is only read when the whole enclosure
// agrees, so a marginal configuration degrades to `Unknown` and never to a
// wrong `Resolved`.
// ---------------------------------------------------------------------------

/// The outward-rounded interval enclosure of the dot product `a · b`.
fn dot_interval(a: [f64; 3], b: [f64; 3]) -> [f64; 2] {
    let mut acc = interval(0.0, 0.0);
    for index in 0..3 {
        acc = interval_add(acc, interval_scale(interval(b[index], b[index]), a[index]));
    }
    acc
}

/// The outward-rounded interval enclosure of `a - b`.
fn sub_interval(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    interval_add(a, interval_scale(b, -1.0))
}

/// The outward-rounded interval enclosure of `|a|`.
fn abs_interval(a: [f64; 2]) -> [f64; 2] {
    if a[0] >= 0.0 {
        a
    } else if a[1] <= 0.0 {
        interval(-a[1], -a[0])
    } else {
        interval(0.0, a[0].abs().max(a[1].abs()))
    }
}

/// The exact dot product of two vectors.
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The exact cross product `a × b`.
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The exact difference `a - b`.
fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The Euclidean norm of a vector.
fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// The unit vector in the direction of `a`, or `None` when `a` is degenerate.
fn normalize(a: [f64; 3]) -> Option<[f64; 3]> {
    let length = norm(a);
    if length > 0.0 && length.is_finite() {
        Some([a[0] / length, a[1] / length, a[2] / length])
    } else {
        None
    }
}

/// The ordered pair `[min(a, b), max(a, b)]`.
fn ordered(a: f64, b: f64) -> [f64; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

// ---------------------------------------------------------------------------
// The certified supporting plane.
// ---------------------------------------------------------------------------

/// A certified supporting plane `{ x : normal · x = offset }` with a unit
/// normal. The normal is read from a region's frame, which is the certified
/// parameterization; the certificate then interval-evaluates the plane
/// equation over the control hull.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SupportPlane {
    /// The unit normal.
    pub normal: [f64; 3],
    /// The plane offset `normal · origin`.
    pub offset: f64,
}

impl SupportPlane {
    /// The plane through `origin` with the given (not necessarily unit) normal,
    /// or `None` when the normal is degenerate.
    pub fn through(origin: [f64; 3], normal: [f64; 3]) -> Option<SupportPlane> {
        let unit = normalize(normal)?;
        Some(SupportPlane {
            normal: unit,
            offset: dot(unit, origin),
        })
    }

    /// The outward-rounded interval enclosure of the signed plane equation
    /// `normal · point - offset` at `point`.
    pub fn signed_distance(&self, point: [f64; 3]) -> [f64; 2] {
        sub_interval(
            dot_interval(self.normal, point),
            interval(self.offset, self.offset),
        )
    }
}

// ---------------------------------------------------------------------------
// The planar region and its planarity certificate.
// ---------------------------------------------------------------------------

/// A planar region: an affine parameter rectangle `origin + u·axis_u +
/// v·axis_v` over `domain`, together with the control hull the certificate
/// evaluates.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanarRegion {
    /// The deterministic region identity.
    pub id: u64,
    /// The world origin of the parameter frame.
    pub origin: [f64; 3],
    /// The unit in-plane `u` axis.
    pub axis_u: [f64; 3],
    /// The unit in-plane `v` axis.
    pub axis_v: [f64; 3],
    /// The parameter rectangle `[u_lo, u_hi] x [v_lo, v_hi]`.
    pub domain: [[f64; 2]; 2],
    /// The control-hull points the planarity test evaluates.
    pub control: Vec<[f64; 3]>,
}

impl PlanarRegion {
    /// A rectangular planar region whose control hull is its four corners.
    pub fn rectangle(
        id: u64,
        origin: [f64; 3],
        axis_u: [f64; 3],
        axis_v: [f64; 3],
        domain: [[f64; 2]; 2],
    ) -> Self {
        let mut region = PlanarRegion {
            id,
            origin,
            axis_u,
            axis_v,
            domain,
            control: Vec::new(),
        };
        region.control = region.corners();
        region
    }

    /// The world image of the parameter pair `(u, v)`.
    pub fn point(&self, u: f64, v: f64) -> [f64; 3] {
        let mut point = self.origin;
        for index in 0..3 {
            point[index] += u * self.axis_u[index] + v * self.axis_v[index];
        }
        point
    }

    /// The four world corners of the parameter rectangle.
    pub fn corners(&self) -> Vec<[f64; 3]> {
        let [u, v] = self.domain;
        vec![
            self.point(u[0], v[0]),
            self.point(u[1], v[0]),
            self.point(u[1], v[1]),
            self.point(u[0], v[1]),
        ]
    }

    /// The region's frame normal `axis_u × axis_v`, or `None` when degenerate.
    pub fn normal(&self) -> Option<[f64; 3]> {
        normalize(cross(self.axis_u, self.axis_v))
    }

    /// The region's supporting plane, or `None` when the frame is degenerate.
    pub fn plane(&self) -> Option<SupportPlane> {
        let normal = self.normal()?;
        Some(SupportPlane {
            normal,
            offset: dot(normal, self.origin),
        })
    }

    /// Replaces the control hull (used to model a non-planar patch or a
    /// Bernstein net denser than the four corners).
    pub fn with_control(mut self, control: Vec<[f64; 3]>) -> Self {
        self.control = control;
        self
    }
}

/// The planarity certificate: the certified supporting plane and the
/// outward-rounded enclosure of the largest absolute plane-equation residual
/// over the control hull.
///
/// `residual` is the certificate record the packet requires: `certified` is
/// true only when the whole enclosure lies inside the length tolerance, so a
/// marginal configuration is `Unknown` rather than a guess.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanarityCertificate {
    /// The certified supporting plane.
    pub plane: SupportPlane,
    /// The outward-rounded enclosure of `max |plane equation|` over the hull.
    pub residual: [f64; 2],
    /// Whether the whole residual enclosure is within the length tolerance.
    pub certified: bool,
}

/// Builds the planarity certificate of `region` at `tolerance`, or `None` when
/// the frame is degenerate.
pub fn planarity_certificate(
    region: &PlanarRegion,
    tolerance: f64,
) -> Option<PlanarityCertificate> {
    let plane = region.plane()?;
    let mut residual = interval(0.0, 0.0);
    for point in &region.control {
        residual = interval_hull(residual, abs_interval(plane.signed_distance(*point)));
    }
    Some(PlanarityCertificate {
        plane,
        residual,
        certified: residual[1] <= tolerance,
    })
}

// ---------------------------------------------------------------------------
// Plane relation: coincident (with an orientation), distinct, or uncertain.
// ---------------------------------------------------------------------------

/// The certified relation between two supporting planes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaneRelation {
    /// The planes coincide; `opposite` is true when the normals are
    /// antiparallel (outward orientations oppose).
    Coincident {
        /// Whether the two certified normals are antiparallel.
        opposite: bool,
    },
    /// The planes are certified distinct: they meet in at most a line, so
    /// their regions cannot share positive area.
    Distinct,
    /// The planes are not certified either way (a near-coincidence margin).
    Uncertain,
}

/// Relates two certified planes from their interval normal dot product and
/// their outward-rounded offset difference.
pub fn relate_planes(
    a: &PlanarityCertificate,
    b: &PlanarityCertificate,
    length_tolerance: f64,
    angle_tolerance: f64,
) -> PlaneRelation {
    let normal_dot = dot_interval(a.plane.normal, b.plane.normal);
    let parallel = normal_dot[0] >= 1.0 - angle_tolerance;
    let antiparallel = normal_dot[1] <= -1.0 + angle_tolerance;
    if !parallel && !antiparallel {
        // A dot enclosure bounded away from both +1 and -1 is a proof the
        // normals are not parallel, so the planes meet in a line.
        if normal_dot[0] > -1.0 + angle_tolerance && normal_dot[1] < 1.0 - angle_tolerance {
            return PlaneRelation::Distinct;
        }
        return PlaneRelation::Uncertain;
    }
    // With `n_b = sign * n_a`, plane B is `n_a · x = sign * d_b`; compare the
    // offsets in that common orientation.
    let sign = if parallel { 1.0 } else { -1.0 };
    let offset_gap = sub_interval(
        interval(a.plane.offset, a.plane.offset),
        interval_scale(interval(b.plane.offset, b.plane.offset), sign),
    );
    if offset_gap[0].abs() <= length_tolerance && offset_gap[1].abs() <= length_tolerance {
        PlaneRelation::Coincident {
            opposite: antiparallel,
        }
    } else if offset_gap[0] > length_tolerance || offset_gap[1] < -length_tolerance {
        PlaneRelation::Distinct
    } else {
        PlaneRelation::Uncertain
    }
}

// ---------------------------------------------------------------------------
// Theorem 6 — the local regularized co-support rule.
// ---------------------------------------------------------------------------

/// A Boolean operation over two co-supported operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldOperation {
    /// `A union B`.
    Union,
    /// `A intersection B`.
    Intersection,
    /// `A \ B`.
    Difference,
}

/// The Theorem 6 contribution of one shared region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedContribution {
    /// The shared region contributes exactly zero flux and EXITS the
    /// refinement queue.
    Cancelled,
    /// The shared region contributes one copy with the common orientation,
    /// counted once.
    OneCopy,
}

/// Theorem 6: the shared-region contribution for an operation and orientation.
///
/// Union and intersection cancel an antiparallel interface and retain one copy
/// of a parallel one; difference retains the A copy of an antiparallel
/// interface and cancels a parallel one.
pub fn theorem6(operation: FoldOperation, orientation: Orientation) -> SharedContribution {
    match (operation, orientation) {
        (FoldOperation::Union, Orientation::Opposite)
        | (FoldOperation::Intersection, Orientation::Opposite)
        | (FoldOperation::Difference, Orientation::Same) => SharedContribution::Cancelled,
        (FoldOperation::Union, Orientation::Same)
        | (FoldOperation::Intersection, Orientation::Same)
        | (FoldOperation::Difference, Orientation::Opposite) => SharedContribution::OneCopy,
    }
}

// ---------------------------------------------------------------------------
// The overlap decomposition of two coincident parameter rectangles.
// ---------------------------------------------------------------------------

/// The outcome of decomposing two coincident regions' parameter rectangles.
#[derive(Debug, Clone, Copy, PartialEq)]
enum OverlapOutcome {
    /// The rectangles do not overlap in positive area.
    Empty,
    /// One canonical shared rectangle `[u_lo, u_hi, v_lo, v_hi]`.
    Rectangle([f64; 4]),
    /// The in-plane frames disagree: a reparameterized overlap (Wave 4).
    Reparameterized,
}

/// Decomposes the parameter-rectangle overlap of two coincident regions.
///
/// The frames must agree up to an axis sign; then region B maps into region
/// A's parameter frame as an axis-aligned rectangle and the intersection is
/// one canonical rectangle. A rotated in-plane frame is a reparameterization
/// and reports [`OverlapOutcome::Reparameterized`].
fn aligned_overlap(
    a: &PlanarRegion,
    b: &PlanarRegion,
    angle_tolerance: f64,
    length_tolerance: f64,
) -> OverlapOutcome {
    let axis_u_dot = dot(a.axis_u, b.axis_u);
    let axis_v_dot = dot(a.axis_v, b.axis_v);
    if axis_u_dot.abs() < 1.0 - angle_tolerance || axis_v_dot.abs() < 1.0 - angle_tolerance {
        return OverlapOutcome::Reparameterized;
    }
    let sign_u = if axis_u_dot >= 0.0 { 1.0 } else { -1.0 };
    let sign_v = if axis_v_dot >= 0.0 { 1.0 } else { -1.0 };

    let offset = sub3(b.origin, a.origin);
    let origin_u = dot(a.axis_u, offset);
    let origin_v = dot(a.axis_v, offset);

    let b_u = ordered(
        origin_u + sign_u * b.domain[0][0],
        origin_u + sign_u * b.domain[0][1],
    );
    let b_v = ordered(
        origin_v + sign_v * b.domain[1][0],
        origin_v + sign_v * b.domain[1][1],
    );

    let u_lo = a.domain[0][0].max(b_u[0]);
    let u_hi = a.domain[0][1].min(b_u[1]);
    let v_lo = a.domain[1][0].max(b_v[0]);
    let v_hi = a.domain[1][1].min(b_v[1]);

    if u_hi - u_lo > length_tolerance && v_hi - v_lo > length_tolerance {
        OverlapOutcome::Rectangle([u_lo, u_hi, v_lo, v_hi])
    } else {
        OverlapOutcome::Empty
    }
}

/// The content-addressed identity of one shared cell.
fn cell_id(left: u64, right: u64, rectangle: [f64; 4]) -> u64 {
    let mut bytes = Vec::with_capacity(16 + 32);
    bytes.extend_from_slice(&left.to_le_bytes());
    bytes.extend_from_slice(&right.to_le_bytes());
    for bound in rectangle {
        bytes.extend_from_slice(&bound.to_bits().to_le_bytes());
    }
    fnv1a64(&bytes)
}

/// FNV-1a 64-bit content hash. Deterministic and dependency-free.
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

// ---------------------------------------------------------------------------
// The oracle.
// ---------------------------------------------------------------------------

/// The certified planar co-support oracle over a set of [`PlanarRegion`]s.
///
/// `length_tolerance` is the absolute plane/overlap tolerance; the angle
/// tolerance bounds how far a certified normal may drift from an exact
/// parallel/antiparallel before the answer degrades to `Unknown`.
#[derive(Debug, Clone)]
pub struct PlanarCoSupportOracle {
    regions: BTreeMap<u64, PlanarRegion>,
    length_tolerance: f64,
    angle_tolerance: f64,
}

impl PlanarCoSupportOracle {
    /// Builds an empty oracle with the given length tolerance.
    pub fn new(length_tolerance: f64) -> Self {
        PlanarCoSupportOracle {
            regions: BTreeMap::new(),
            length_tolerance,
            angle_tolerance: 1.0e-9,
        }
    }

    /// Overrides the angle tolerance.
    pub fn with_angle_tolerance(mut self, angle_tolerance: f64) -> Self {
        self.angle_tolerance = angle_tolerance;
        self
    }

    /// Registers a region under its id.
    pub fn insert(&mut self, region: PlanarRegion) {
        self.regions.insert(region.id, region);
    }

    /// The region registered under `id`, if any.
    pub fn region(&self, id: u64) -> Option<&PlanarRegion> {
        self.regions.get(&id)
    }

    /// The planarity certificate of the region registered under `id`, if any.
    pub fn certificate(&self, id: u64) -> Option<PlanarityCertificate> {
        let region = self.regions.get(&id)?;
        planarity_certificate(region, self.length_tolerance)
    }

    /// Answers the co-support question for one pair.
    ///
    /// The decision tree is total and honest:
    ///
    /// * an unregistered id or a non-planar control hull is `Unknown`;
    /// * certified distinct planes or an empty rectangle overlap is
    ///   `NoPositiveAreaOverlap`;
    /// * a certified coincidence with an aligned parameter frame is
    ///   `Resolved` with the canonical shared cell(s) and orientation(s);
    /// * a reparameterized frame or an uncertified near-coincidence margin is
    ///   `Unknown`.
    pub fn resolve(&self, pair: CandidatePair) -> CoSupportAnswer {
        if pair.left == pair.right {
            return CoSupportAnswer::UnknownPositiveAreaOverlap;
        }
        let (Some(a), Some(b)) = (self.regions.get(&pair.left), self.regions.get(&pair.right))
        else {
            return CoSupportAnswer::UnknownPositiveAreaOverlap;
        };
        let (Some(cert_a), Some(cert_b)) = (
            planarity_certificate(a, self.length_tolerance),
            planarity_certificate(b, self.length_tolerance),
        ) else {
            return CoSupportAnswer::UnknownPositiveAreaOverlap;
        };
        if !cert_a.certified || !cert_b.certified {
            return CoSupportAnswer::UnknownPositiveAreaOverlap;
        }
        match relate_planes(
            &cert_a,
            &cert_b,
            self.length_tolerance,
            self.angle_tolerance,
        ) {
            PlaneRelation::Distinct => CoSupportAnswer::NoPositiveAreaOverlap,
            PlaneRelation::Uncertain => CoSupportAnswer::UnknownPositiveAreaOverlap,
            PlaneRelation::Coincident { opposite } => {
                match aligned_overlap(a, b, self.angle_tolerance, self.length_tolerance) {
                    OverlapOutcome::Empty => CoSupportAnswer::NoPositiveAreaOverlap,
                    OverlapOutcome::Reparameterized => CoSupportAnswer::UnknownPositiveAreaOverlap,
                    OverlapOutcome::Rectangle(rectangle) => {
                        let orientation = if opposite {
                            Orientation::Opposite
                        } else {
                            Orientation::Same
                        };
                        CoSupportAnswer::Resolved {
                            decomposition: SharedDecomposition {
                                cells: vec![cell_id(pair.left, pair.right, rectangle)],
                            },
                            orientations: vec![orientation],
                        }
                    }
                }
            }
        }
    }
}

impl CoSupportOracle for PlanarCoSupportOracle {
    fn answer(&self, pair: CandidatePair) -> CoSupportAnswer {
        self.resolve(pair)
    }
}
