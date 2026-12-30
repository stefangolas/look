// groups()/Group::chart/lift: the co-surface chart overlay, kept for curved-on-curved imprint; the default path uses same_carrier_pairs.
//! P5 (incidence authority plan, section 5): the exact carrier of each face,
//! read from the authored net R1 produced, and the co-surface groups it
//! implies. Two faces of different leaves on one carrier are coincident by
//! construction (Certified to rounding): their pair is never traced (every
//! point of it is a root), and their overlap is decided once, in the shared
//! chart, exactly as `coplanar_face_pairs` decides it for planes.
//!
//! Carriers recognised here:
//! - a right circular cylinder: a band whose two net rows are translates
//!   (same weights) along the normal of the circle the first row lies on.
//!
//! A planar band (a straight profile) is the plane overlay's, never this
//! module's. Every other band has no carrier here and keeps the trace.

use super::nary::LeafSolid;
use std::collections::{BTreeMap, BTreeSet};
use truck_geometry::prelude::*;

type P = [f64; 3];
/// (leaf, face).
pub(super) type FaceKey = (usize, u32);

/// Relative tolerance of carrier equality: the recipe census separation the
/// coplanar tag uses (equal to 1 ulp or apart by more than 1e-3).
const SAME: f64 = 1.0e-9;

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: P, s: f64) -> P {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: P) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: P) -> Option<P> {
    let n = norm(a);
    (n > 0.0 && n.is_finite()).then(|| scale(a, 1.0 / n))
}

/// The exact carrier of one face.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Carrier {
    /// A right circular cylinder: unit axis direction (sign canonical: its
    /// largest-magnitude component positive), the axis point nearest the
    /// origin, the radius.
    Cylinder { axis: P, foot: P, radius: f64 },
    /// A general translational band: the extrusion along unit `axis` (sign
    /// canonical) of a profile, stored projected onto the plane through the
    /// origin normal to the axis (control points with weights, in order).
    /// Two bands are one surface when the axes and projected profiles are
    /// equal (identical sections; a sub-span of the profile is not matched).
    Translational { axis: P, profile: Vec<(P, f64)> },
}

impl Carrier {
    /// Whether two carriers are one surface (to the recipe's rounding).
    pub(super) fn same(&self, other: &Carrier, extent: f64) -> bool {
        match (self, other) {
            (
                Carrier::Cylinder { axis, foot, radius },
                Carrier::Cylinder {
                    axis: axis2,
                    foot: foot2,
                    radius: radius2,
                },
            ) => {
                norm(cross(*axis, *axis2)) <= SAME
                    && norm(sub(*foot, *foot2)) <= SAME * extent
                    && (radius - radius2).abs() <= SAME * extent
            }
            (
                Carrier::Translational { axis, profile },
                Carrier::Translational {
                    axis: axis2,
                    profile: profile2,
                },
            ) => {
                let matches = |a: &mut dyn Iterator<Item = &(P, f64)>| {
                    profile.len() == profile2.len()
                        && a.zip(profile2.iter()).all(|((p, w), (q, w2))| {
                            norm(sub(*p, *q)) <= SAME * extent
                                && (w - w2).abs() <= 1.0e-12 * w.abs().max(1.0)
                        })
                };
                norm(cross(*axis, *axis2)) <= SAME
                    && (matches(&mut profile.iter()) || matches(&mut profile.iter().rev()))
            }
            _ => false,
        }
    }
}

/// The canonical sign of an axis direction.
fn canonical_axis(d: P) -> P {
    if d.into_iter()
        .max_by(|a, b| a.abs().total_cmp(&b.abs()))
        .is_some_and(|v| v < 0.0)
    {
        scale(d, -1.0)
    } else {
        d
    }
}

/// The circle through three points: (centre, radius, unit normal).
fn circle3(a: P, b: P, c: P) -> Option<(P, f64, P)> {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let n = cross(ab, ac);
    let n2 = dot(n, n);
    if n2.is_nan() || n2 <= 0.0 {
        return None;
    }
    // circumcentre: a + ((|ac|^2 (n x ab)) + (|ab|^2 (ac x n))) / (2 |n|^2)
    let term = add(
        scale(cross(n, ab), dot(ac, ac)),
        scale(cross(ac, n), dot(ab, ab)),
    );
    let centre = add(a, scale(term, 1.0 / (2.0 * n2)));
    Some((centre, norm(sub(a, centre)), unit(n)?))
}

/// The carrier of one face from its authored net, when it is one this module
/// recognises (see the module doc). `extent` is the model extent (mm).
pub(super) fn face_carrier(leaf: &LeafSolid, face: u32, extent: f64) -> Option<Carrier> {
    let authored = leaf.boundary().faces().get(face as usize)?;
    let net = authored.net()?;
    let (_, degree_v) = net.degrees();
    let points = net.points();
    let weights = net.weights();
    let cv = net.knots_v().len().checked_sub(degree_v + 1)?;
    if degree_v != 1 || cv < 2 || points.len() % cv != 0 || weights.len() != points.len() {
        return None;
    }
    let cu = points.len() / cv;
    if cu < 3 {
        return None; // a straight profile: the plane overlay's
    }
    let band = SAME * extent;
    // every v-row is a collinear translate of row 0, weight for weight
    let mut pt_rows = points.chunks_exact(cu);
    let row0 = pt_rows.next()?;
    let last_row = points.chunks_exact(cu).next_back()?;
    let shift = sub(*last_row.first()?, *row0.first()?);
    let axis_unit = unit(shift)?;
    let wmax = weights.iter().fold(0.0f64, |m, w| m.max(w.abs()));
    let mut wt_rows = weights.chunks_exact(cu);
    let w_row0 = wt_rows.next()?;
    const WEIGHT_REL_TOL: f64 = 1.0e-12; // H-3: dimensionless rational weight tolerance
    for (row_pts, row_wts) in pt_rows.zip(wt_rows) {
        let row_shift = sub(*row_pts.first()?, *row0.first()?);
        if norm(cross(row_shift, axis_unit)) > band {
            return None;
        }
        for ((&p_ij, &p_0i), (&w_ij, &w_0i)) in
            row_pts.iter().zip(row0).zip(row_wts.iter().zip(w_row0))
        {
            if norm(sub(sub(p_ij, p_0i), row_shift)) > band
                || (w_ij - w_0i).abs() > WEIGHT_REL_TOL * wmax
            {
                return None;
            }
        }
    }
    let axis = canonical_axis(axis_unit);
    // the first row lies on one circle whose plane is normal to the shift
    let surface = super::float_cover::net_surface(net).ok()?;
    let (u0, u1) = (*net.knots_u().first()?, *net.knots_u().last()?);
    let (v0, _) = (*net.knots_v().first()?, *net.knots_v().last()?);
    let samples: Vec<P> = (0..=8)
        .map(|k| {
            let p = surface.subs(u0 + (u1 - u0) * k as f64 / 8.0, v0);
            [p.x, p.y, p.z]
        })
        .collect();
    let translational = || {
        let profile: Vec<(P, f64)> = row0
            .iter()
            .zip(w_row0)
            .map(|(&p, &w)| (sub(p, scale(axis, dot(p, axis))), w))
            .collect();
        Some(Carrier::Translational { axis, profile })
    };
    let (Some(&s0), Some(&s4), Some(&s8)) = (samples.first(), samples.get(4), samples.get(8))
    else {
        return translational();
    };
    let Some((centre, radius, normal)) = circle3(s0, s4, s8) else {
        return translational();
    };
    if radius.is_nan()
        || radius <= band
        || norm(cross(normal, axis)) > SAME
        || samples.iter().any(|q| {
            (norm(sub(*q, centre)) - radius).abs() > band || dot(sub(*q, centre), axis).abs() > band
        })
    {
        return translational();
    }
    let foot = sub(centre, scale(axis, dot(centre, axis)));
    Some(Carrier::Cylinder { axis, foot, radius })
}

/// One co-surface group: faces of at least two leaves on one carrier whose
/// chart regions overlap with positive area (connected through such
/// overlaps). `seam` is an angle (radians, about `axis` from `reference`)
/// inside no face of the group: the chart is cut there, so the group is a
/// plain plane region in (axial, arc length) coordinates.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(super) struct Group {
    pub(super) carrier: Carrier,
    pub(super) reference: P,
    pub(super) seam: f64,
    pub(super) faces: Vec<FaceKey>,
}

#[cfg(test)]
impl Group {
    /// The chart coordinates of a model point: (axial distance along the
    /// axis from the foot, arc length from the seam, in [0, 2 pi r)).
    pub(super) fn chart(&self, p: P) -> [f64; 2] {
        let Carrier::Cylinder { axis, foot, radius } = &self.carrier else {
            return [f64::NAN; 2]; // groups are cylinders only
        };
        let d = sub(p, *foot);
        let s = dot(d, *axis);
        let radial = sub(d, scale(*axis, s));
        let angle = angle_about(*axis, self.reference, radial);
        let from_seam = (angle - self.seam).rem_euclid(std::f64::consts::TAU);
        [s, from_seam * *radius]
    }

    /// The model point of chart coordinates (the inverse of [`Group::chart`]).
    pub(super) fn lift(&self, c: [f64; 2]) -> P {
        let Carrier::Cylinder { axis, foot, radius } = &self.carrier else {
            return [f64::NAN; 3]; // groups are cylinders only
        };
        let angle = self.seam + c[1] / *radius;
        let other = cross(*axis, self.reference);
        let radial = add(
            scale(self.reference, *radius * angle.cos()),
            scale(other, *radius * angle.sin()),
        );
        add(add(*foot, scale(*axis, c[0])), radial)
    }
}

/// The angle of `v` about `axis`, from `reference` (both normal to `axis`).
#[cfg(test)]
fn angle_about(axis: P, reference: P, v: P) -> f64 {
    let other = cross(axis, reference);
    dot(v, other).atan2(dot(v, reference))
}

/// A face's region in its carrier's raw chart: axial interval and angular
/// interval (start, sweep >= 0, counter-clockwise about the axis).
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct Span {
    axial: (f64, f64),
    start: f64,
    sweep: f64,
}

#[cfg(test)]
fn face_span(leaf: &LeafSolid, face: u32, carrier: &Carrier, reference: P) -> Option<Span> {
    let Carrier::Cylinder { axis, foot, .. } = carrier else {
        return None;
    };
    let (axis, foot) = (*axis, *foot);
    let net = leaf.boundary().faces().get(face as usize)?.net()?;
    let surface = super::float_cover::net_surface(net).ok()?;
    let (u0, u1) = (*net.knots_u().first()?, *net.knots_u().last()?);
    let (v0, v1) = (*net.knots_v().first()?, *net.knots_v().last()?);
    let at = |u: f64, v: f64| {
        let p = surface.subs(u, v);
        [p.x, p.y, p.z]
    };
    let s_a = dot(sub(at(u0, v0), foot), axis);
    let s_b = dot(sub(at(u0, v1), foot), axis);
    let angle = |p: P| {
        let d = sub(p, foot);
        angle_about(axis, reference, sub(d, scale(axis, dot(d, axis))))
    };
    // the swept angle, unwrapped along the row (eight steps, each < pi)
    let mut start = angle(at(u0, v0));
    let mut total = 0.0;
    let mut previous = start;
    for k in 1..=8 {
        let next = angle(at(u0 + (u1 - u0) * k as f64 / 8.0, v0));
        let mut step = next - previous;
        if step > std::f64::consts::PI {
            step -= std::f64::consts::TAU;
        } else if step < -std::f64::consts::PI {
            step += std::f64::consts::TAU;
        }
        total += step;
        previous = next;
    }
    if total < 0.0 {
        start += total;
        total = -total;
    }
    Some(Span {
        axial: (s_a.min(s_b), s_a.max(s_b)),
        start: start.rem_euclid(std::f64::consts::TAU),
        sweep: total,
    })
}

/// Whether two spans overlap with positive area (beyond `band` mm axially
/// and `band / radius` in angle).
#[cfg(test)]
fn spans_overlap(a: &Span, b: &Span, band: f64, radius: f64) -> bool {
    let axial = a.axial.1.min(b.axial.1) - a.axial.0.max(b.axial.0);
    if axial <= band {
        return false;
    }
    let tol = band / radius;
    let tau = std::f64::consts::TAU;
    // b's start relative to a's start, in [0, 2 pi)
    let rel = (b.start - a.start).rem_euclid(tau);
    let overlap_ab = (a.sweep - rel).min(b.sweep);
    let rel_back = (a.start - b.start).rem_euclid(tau);
    let overlap_ba = (b.sweep - rel_back).min(a.sweep);
    overlap_ab > tol || overlap_ba > tol
}

/// The co-surface groups of one evaluation, and the face pairs (of
/// different leaves) they make coincident. A group whose faces close the
/// whole circle has no seam and is refused (left to the trace).
#[cfg(test)]
pub(super) fn groups(leaves: &[LeafSolid]) -> Vec<Group> {
    let extent = super::support_audit::model_extent(leaves);
    let band = super::incidence::SAME_POINT * extent;
    let mut found: Vec<(FaceKey, Carrier)> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face in 0..leaf.boundary().faces().len() as u32 {
            if let Some(carrier) = face_carrier(leaf, face, extent) {
                found.push(((leaf_index, face), carrier));
            }
        }
    }
    // carriers: classes of equal cylinders
    let mut classes: Vec<(Carrier, Vec<FaceKey>)> = Vec::new();
    for (key, carrier) in found {
        match classes.iter_mut().find(|(c, _)| c.same(&carrier, extent)) {
            Some((_, faces)) => faces.push(key),
            None => classes.push((carrier, vec![key])),
        }
    }
    let mut out = Vec::new();
    for (carrier, faces) in classes {
        let leaves_in: BTreeSet<usize> = faces.iter().map(|f| f.0).collect();
        if leaves_in.len() < 2 {
            continue;
        }
        let Carrier::Cylinder { axis, radius, .. } = carrier.clone() else {
            continue; // the chart overlay is cylinder-only
        };
        // a fixed reference direction normal to the axis
        let seed = if axis[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let Some(reference) = unit(sub(seed, scale(axis, dot(seed, axis)))) else {
            continue;
        };
        let spans: Vec<Option<Span>> = faces
            .iter()
            .map(|f| {
                leaves
                    .get(f.0)
                    .and_then(|leaf| face_span(leaf, f.1, &carrier, reference))
            })
            .collect();
        // union faces of different leaves that overlap with positive area
        let mut parent: Vec<usize> = (0..faces.len()).collect();
        fn find(parent: &mut [usize], mut i: usize) -> usize {
            while let Some(&p) = parent.get(i).filter(|&&p| p != i) {
                let gp = parent.get(p).copied().unwrap_or(p);
                if let Some(slot) = parent.get_mut(i) {
                    *slot = gp;
                }
                i = gp;
            }
            i
        }
        let mut overlapping = vec![false; faces.len()];
        for (i, fi) in faces.iter().enumerate() {
            for (j, fj) in faces.iter().enumerate().skip(i + 1) {
                if fi.0 == fj.0 {
                    continue;
                }
                let (Some(a), Some(b)) = (
                    spans.get(i).and_then(Option::as_ref),
                    spans.get(j).and_then(Option::as_ref),
                ) else {
                    continue;
                };
                if spans_overlap(a, b, band, radius) {
                    let (ra, rb) = (find(&mut parent, i), find(&mut parent, j));
                    if let Some(slot) = parent.get_mut(ra.max(rb)) {
                        *slot = ra.min(rb);
                    }
                    if let Some(slot) = overlapping.get_mut(i) {
                        *slot = true;
                    }
                    if let Some(slot) = overlapping.get_mut(j) {
                        *slot = true;
                    }
                }
            }
        }
        let mut components: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, &is_ov) in overlapping.iter().enumerate() {
            if is_ov {
                components.entry(find(&mut parent, i)).or_default().push(i);
            }
        }
        if crate::boolean::diag::on("LOOK_CARRIER_TRACE") {
            for (i, f) in faces.iter().enumerate() {
                eprintln!(
                    "CARRIER r={radius:.6} face={f:?} span={:?} overlapping={}",
                    spans.get(i).copied().flatten().map(|s| (
                        s.axial,
                        s.start.to_degrees(),
                        s.sweep.to_degrees()
                    )),
                    overlapping.get(i).copied().unwrap_or(false)
                );
            }
        }
        for members in components.values() {
            // the seam: the middle of the widest angular gap no face covers
            let mut arcs: Vec<(f64, f64)> = members
                .iter()
                .filter_map(|&i| spans.get(i).copied().flatten().map(|s| (s.start, s.sweep)))
                .collect();
            arcs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let tau = std::f64::consts::TAU;
            let mut seam = None;
            let mut widest = 0.0;
            for (k, &(start, sweep)) in arcs.iter().enumerate() {
                let end = start + sweep;
                // the next arc start after `end` (cyclically), over all arcs
                let next = arcs
                    .iter()
                    .map(|(s, _)| {
                        let mut s = *s;
                        while s < end {
                            s += tau;
                        }
                        s
                    })
                    .fold(f64::INFINITY, f64::min);
                // a covering arc that starts before `end` and reaches past it
                // closes the gap
                let covered = arcs.iter().enumerate().any(|(m, &(s, w))| {
                    m != k && {
                        let rel = (end - s).rem_euclid(tau);
                        rel < w
                    }
                });
                let gap = next - end;
                if !covered && gap > widest && sweep < tau {
                    widest = gap;
                    seam = Some((end + gap / 2.0).rem_euclid(tau));
                }
            }
            let Some(seam) = seam.filter(|_| widest > band / radius) else {
                super::witness::event("carrier", "group_closes_the_circle"); // @witness(carrier.group_closes_the_circle)
                continue;
            };
            super::witness::event("carrier", "co_surface_group"); // @witness(carrier.co_surface_group)
            out.push(Group {
                carrier: carrier.clone(),
                reference,
                seam,
                faces: members
                    .iter()
                    .filter_map(|&i| faces.get(i).copied())
                    .collect(),
            });
        }
    }
    out
}

/// Every face pair (sorted, different leaves) on one carrier, whether the
/// faces overlap, touch or lie apart: two pieces of one surface have no
/// transversal curve, so such a pair is never traced (caps_subtract: the
/// half-loft's band face k touches the full loft's face k+1 along a line; as
/// a traced pair it laid garbage arcs on both borders). Which of them are
/// actually coincident at a point is membership's trim check, not this list.
pub(super) fn same_carrier_pairs(leaves: &[LeafSolid]) -> BTreeSet<(FaceKey, FaceKey)> {
    super::witness::event("ran", "same_carrier_pairs"); // @witness(ran.same_carrier_pairs)
    let extent = super::support_audit::model_extent(leaves);
    // a coarse bucket key (rounded axis, kind, profile length) keeps the class
    // search near linear; equality inside a bucket is Carrier::same, exact to
    // the recipe's rounding (a carrier on a rounding boundary of the key can
    // land in two buckets and is then not matched: never a false match)
    type CarrierBucketKey = (i64, i64, i64, u8, usize);
    let bucket = |c: &Carrier| -> CarrierBucketKey {
        let (axis, kind, n) = match c {
            Carrier::Cylinder { axis, .. } => (*axis, 0u8, 0usize),
            Carrier::Translational { axis, profile } => (*axis, 1u8, profile.len()),
        };
        let r = |x: f64| (x * 1.0e4).round() as i64;
        (r(axis[0]), r(axis[1]), r(axis[2]), kind, n)
    };
    type CarrierBucketMap = BTreeMap<CarrierBucketKey, Vec<(Carrier, Vec<FaceKey>)>>;
    let mut buckets: CarrierBucketMap = BTreeMap::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face in 0..leaf.boundary().faces().len() as u32 {
            let Some(carrier) = face_carrier(leaf, face, extent) else {
                continue;
            };
            let classes = buckets.entry(bucket(&carrier)).or_default();
            match classes.iter_mut().find(|(c, _)| c.same(&carrier, extent)) {
                Some((_, faces)) => faces.push((leaf_index, face)),
                None => classes.push((carrier, vec![(leaf_index, face)])),
            }
        }
    }
    let classes: Vec<(Carrier, Vec<FaceKey>)> = buckets.into_values().flatten().collect();
    let mut out = BTreeSet::new();
    for (_, faces) in &classes {
        for (i, a) in faces.iter().enumerate() {
            for b in faces.iter().skip(i + 1) {
                if a.0 != b.0 {
                    out.insert(if a < b { (*a, *b) } else { (*b, *a) });
                }
            }
        }
    }
    super::witness::event_by("carrier", "same_carrier_pairs", out.len() as u64); // @witness(carrier.same_carrier_pairs)
    out
}

/// Closest points on two lines `(p0, d0)` and `(p1, d1)` with unit directions.
fn closest_points_on_lines(p0: P, d0: P, p1: P, d1: P) -> Option<(P, P)> {
    let r = sub(p0, p1);
    let b = dot(d0, d1);
    let denom = 1.0 - b * b;
    if denom <= 1.0e-12 {
        return None;
    }
    let d = dot(d0, r);
    let e = dot(d1, r);
    let s = (b * e - d) / denom;
    let t = (e - b * d) / denom;
    Some((add(p0, scale(d0, s)), add(p1, scale(d1, t))))
}

/// Recognizes an exact spherical rational patch `(center, radius)`.
fn face_sphere(leaf: &LeafSolid, face: u32, extent: f64) -> Option<(P, f64)> {
    let lf = leaf.boundary().faces().get(face as usize)?;
    let net = lf.net()?;
    let (du, dv) = net.degrees();
    if du < 2 || dv < 2 {
        return None;
    }
    let tol = 1.0e-5 * extent.max(1.0);
    let dom = super::fast_surface::UvDomain::from_slices(net.knots_u(), net.knots_v());
    let (p0, du0, dv0) = net.eval_jet_uv(dom.eval_normalized(0.25, 0.25))?;
    let (p1, du1, dv1) = net.eval_jet_uv(dom.eval_normalized(0.75, 0.75))?;
    let n0 = unit(cross(du0, dv0))?;
    let n1 = unit(cross(du1, dv1))?;
    if dot(n0, n1).abs() > 1.0 - 1.0e-4 {
        return None;
    }
    let (c0, c1) = closest_points_on_lines(p0, n0, p1, n1)?;
    if norm(sub(c0, c1)) > tol * 5.0 {
        return None;
    }
    let center = scale(add(c0, c1), 0.5);
    let radius = norm(sub(p0, center));
    if !(radius > 1.0e-9 && radius.is_finite()) {
        return None;
    }
    for iu in 0..=4 {
        let su = iu as f64 / 4.0;
        for iv in 0..=4 {
            let sv = iv as f64 / 4.0;
            let p = net.eval_uv(dom.eval_normalized(su, sv))?;
            if (norm(sub(p, center)) - radius).abs() > tol {
                return None;
            }
        }
    }
    Some((center, radius))
}

/// Face pairs (sorted, different leaves) where an exact sphere of radius `R`
/// is strictly inscribed inside a coaxial cylinder of equal radius `R` whose
/// axial extent strictly brackets the sphere's equatorial plane on both sides.
///
/// For any point `P` on the sphere, `r_cyl(P)^2 = R^2 - ((P - C) · a)^2 <= R^2`
/// with equality only on the 1-D equatorial tangent circle. Because the
/// cylinder extends past both sides of that plane, the contact is a pure
/// one-sided tangency with zero transversal crossing (unlike a capsule cap
/// where the cylinder terminates at the sphere center).
pub(super) fn inscribed_sphere_cylinder_pairs(
    leaves: &[LeafSolid],
) -> BTreeSet<(FaceKey, FaceKey)> {
    let extent = super::support_audit::model_extent(leaves);
    let tol = 1.0e-5 * extent.max(1.0);
    type CylFaceExtent = (FaceKey, P, P, f64, f64, f64);
    let mut spheres: Vec<(FaceKey, P, f64)> = Vec::new();
    let mut cylinders: Vec<CylFaceExtent> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let verts = leaf.boundary().vertices();
        for (fi, lf) in leaf.boundary().faces().iter().enumerate() {
            let face = fi as u32;
            if let Some(Carrier::Cylinder { axis, foot, radius }) = face_carrier(leaf, face, extent)
            {
                let mut s_min = f64::INFINITY;
                let mut s_max = f64::NEG_INFINITY;
                for &vid in lf.loop_() {
                    if let Some(&v) = verts.get(vid) {
                        let s = dot(sub(v, foot), axis);
                        s_min = s_min.min(s);
                        s_max = s_max.max(s);
                    }
                }
                if s_min.is_finite() && s_max.is_finite() {
                    cylinders.push(((leaf_index, face), axis, foot, radius, s_min, s_max));
                }
            } else if let Some((center, radius)) = face_sphere(leaf, face, extent) {
                spheres.push(((leaf_index, face), center, radius));
            }
        }
    }
    let mut out = BTreeSet::new();
    if spheres.is_empty() || cylinders.is_empty() {
        return out;
    }
    for &(sk, center, rs) in &spheres {
        let margin = 1.0e-2 * rs;
        for &(ck, axis, foot, rc, s_min, s_max) in &cylinders {
            if sk.0 == ck.0 {
                continue;
            }
            if (rs - rc).abs() > tol {
                continue;
            }
            let d = sub(center, foot);
            let t0 = dot(d, axis);
            let off_axis = norm(sub(d, scale(axis, t0)));
            if off_axis > tol {
                continue;
            }
            if s_min < t0 - margin && s_max > t0 + margin {
                out.insert(if sk < ck { (sk, ck) } else { (ck, sk) });
            }
        }
    }
    if !out.is_empty() {
        super::witness::event_by(
            "carrier",
            "inscribed_sphere_cylinder_pairs",
            out.len() as u64,
        );
        // @witness(carrier.inscribed_sphere_cylinder_pairs)
    }
    out
}

/// Returns `(sphere_leaf, cyl_leaf)` index pairs where `sphere_leaf` is a
/// complete exact sphere `B(C, r_s)` strictly contained inside `cyl_leaf`, a
/// complete solid right circular cylinder `K(foot, axis, r_c, [s_min, s_max])`
/// with `C` on the axis, `r_s <= r_c`, and `s_min <= t0 - r_s` / `s_max >= t0 + r_s`.
///
/// Used by `roi::prune_leaves` together with `BoolFn::is_absorbed_by` to
/// eliminate mathematically redundant inscribed spheres before R2–R6.
pub(crate) fn contained_sphere_in_cylinder_leaves(leaves: &[LeafSolid]) -> Vec<(usize, usize)> {
    let extent = super::support_audit::model_extent(leaves);
    let tol = 1.0e-5 * extent.max(1.0);
    type CylLeafExtent = (usize, P, P, f64, f64, f64);
    let mut sphere_leaves: Vec<(usize, P, f64)> = Vec::new();
    let mut cyl_leaves: Vec<CylLeafExtent> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let faces = leaf.boundary().faces();
        if faces.is_empty() {
            continue;
        }
        // Complete sphere check: first face is a sphere, and every remaining
        // face shares the same center & radius.
        if faces.len() >= 6 {
            if let Some((c0, r0)) = face_sphere(leaf, 0, extent) {
                let all_same_sphere = (1..faces.len() as u32).all(|fi| {
                    face_sphere(leaf, fi, extent).is_some_and(|(c, r)| {
                        norm(sub(c, c0)) <= tol * 5.0 && (r - r0).abs() <= tol * 5.0
                    })
                });
                if all_same_sphere {
                    sphere_leaves.push((leaf_index, c0, r0));
                    continue;
                }
            }
        }
        // Complete solid cylinder check: find first cylindrical face, then
        // verify every vertex lies at radial distance `rc` and axial coordinate
        // `s_min` or `s_max` (ruling out hollow tubes, notches, or half-cylinders),
        // and that the circular rim encloses the axis in all 4 cardinal directions.
        let mut first_cyl: Option<(P, P, f64)> = None;
        for fi in 0..faces.len() as u32 {
            if let Some(Carrier::Cylinder { axis, foot, radius }) = face_carrier(leaf, fi, extent) {
                first_cyl = Some((axis, foot, radius));
                break;
            }
        }
        let Some((axis, foot, rc)) = first_cyl else {
            continue;
        };
        let verts = leaf.boundary().vertices();
        if verts.is_empty() {
            continue;
        }
        let mut s_min = f64::INFINITY;
        let mut s_max = f64::NEG_INFINITY;
        let mut all_on_rim = true;
        for &v in verts {
            let d = sub(v, foot);
            let s = dot(d, axis);
            let r = norm(sub(d, scale(axis, s)));
            // Every vertex of a solid cylinder (including O-grid cap interior
            // corners) lies within radius `rc`; hollow tubes and notched
            // cylinders are ruled out below because every non-cap face must
            // share the same cylindrical carrier `(axis, foot, rc)`.
            if r > rc + tol * 5.0 {
                all_on_rim = false;
                break;
            }
            s_min = s_min.min(s);
            s_max = s_max.max(s);
        }
        let span_s = s_max - s_min;
        if !all_on_rim || span_s.is_nan() || span_s <= tol * 10.0 {
            continue;
        }
        let all_on_caps = verts.iter().all(|&v| {
            let s = dot(sub(v, foot), axis);
            (s - s_min).abs() <= tol * 5.0 || (s - s_max).abs() <= tol * 5.0
        });
        if !all_on_caps {
            continue;
        }
        // Verify full 360-degree solid cylinder coverage around the axis.
        let seed = if axis[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let Some(e1) = unit(cross(axis, seed)) else {
            continue;
        };
        let e2 = cross(axis, e1);
        let (mut min1, mut max1) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut min2, mut max2) = (f64::INFINITY, f64::NEG_INFINITY);
        for &v in verts {
            let d = sub(v, foot);
            let rad = sub(d, scale(axis, dot(d, axis)));
            let c1 = dot(rad, e1);
            let c2 = dot(rad, e2);
            min1 = min1.min(c1);
            max1 = max1.max(c1);
            min2 = min2.min(c2);
            max2 = max2.max(c2);
        }
        if min1 <= -0.9 * rc && max1 >= 0.9 * rc && min2 <= -0.9 * rc && max2 >= 0.9 * rc {
            // Confirm every face of this leaf is either a planar cap at
            // `s_min` / `s_max` or a cylindrical patch of the same cylinder.
            let consistent = (0..faces.len() as u32).zip(faces).all(|(fi, lf)| {
                let on_min_cap = lf.loop_().iter().all(|&vid| {
                    verts
                        .get(vid)
                        .is_some_and(|&v| (dot(sub(v, foot), axis) - s_min).abs() <= tol * 5.0)
                });
                let on_max_cap = lf.loop_().iter().all(|&vid| {
                    verts
                        .get(vid)
                        .is_some_and(|&v| (dot(sub(v, foot), axis) - s_max).abs() <= tol * 5.0)
                });
                if on_min_cap || on_max_cap {
                    true
                } else {
                    matches!(
                        face_carrier(leaf, fi, extent),
                        Some(Carrier::Cylinder { axis: a2, foot: f2, radius: r2 })
                        if norm(cross(axis, a2)) <= SAME
                            && norm(sub(foot, f2)) <= tol * 5.0
                            && (rc - r2).abs() <= tol * 5.0
                    )
                }
            });
            if consistent {
                cyl_leaves.push((leaf_index, axis, foot, rc, s_min, s_max));
            }
        }
    }
    let mut out = Vec::new();
    if sphere_leaves.is_empty() || cyl_leaves.is_empty() {
        return out;
    }
    for &(si, center, rs) in &sphere_leaves {
        let cap_margin = 1.0e-3 * rs;
        for &(ci, axis, foot, rc, s_min, s_max) in &cyl_leaves {
            if si == ci || rs > rc + tol {
                continue;
            }
            let d = sub(center, foot);
            let t0 = dot(d, axis);
            let off_axis = norm(sub(d, scale(axis, t0)));
            if off_axis > tol {
                continue;
            }
            if s_min <= t0 - rs - cap_margin && s_max >= t0 + rs + cap_margin {
                out.push((si, ci));
                break;
            }
        }
    }
    out
}

/// The face pairs (sorted, different leaves) of every group.
#[cfg(test)]
pub(super) fn co_surface_pairs(groups: &[Group]) -> BTreeSet<(FaceKey, FaceKey)> {
    let mut out = BTreeSet::new();
    for group in groups {
        for (i, a) in group.faces.iter().enumerate() {
            for b in group.faces.iter().skip(i + 1) {
                if a.0 != b.0 {
                    out.insert(if a < b { (*a, *b) } else { (*b, *a) });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_circle_through_three_points_is_exact() -> std::result::Result<(), String> {
        let (c, r, n) = circle3([1.0, 0.0, 5.0], [0.0, 1.0, 5.0], [-1.0, 0.0, 5.0])
            .ok_or_else(|| "circle through 3 points".to_string())?;
        assert!(norm(sub(c, [0.0, 0.0, 5.0])) < 1e-15);
        assert!((r - 1.0).abs() < 1e-15);
        assert!(norm(cross(n, [0.0, 0.0, 1.0])) < 1e-15);
        Ok(())
    }

    #[test]
    fn a_chart_point_lifts_back_to_itself() {
        let group = Group {
            carrier: Carrier::Cylinder {
                axis: [1.0, 0.0, 0.0],
                foot: [0.0, 2.0, 3.0],
                radius: 10.0,
            },
            reference: [0.0, 1.0, 0.0],
            seam: 4.0,
            faces: Vec::new(),
        };
        for p in [
            [5.0, 12.0, 3.0],
            [-7.0, 2.0, -7.0],
            [0.5, 2.0 - 10.0 * 0.6, 3.0 + 10.0 * 0.8],
        ] {
            let back = group.lift(group.chart(p));
            assert!(norm(sub(back, p)) < 1e-12, "{p:?} -> {back:?}");
        }
    }

    #[test]
    fn overlap_needs_area_not_a_shared_line() {
        let a = Span {
            axial: (0.0, 10.0),
            start: 0.0,
            sweep: 1.0,
        };
        let touching = Span {
            axial: (0.0, 10.0),
            start: 1.0,
            sweep: 1.0,
        };
        let crossing_zero = Span {
            axial: (5.0, 20.0),
            start: 6.0,
            sweep: 0.5,
        };
        let end_to_end = Span {
            axial: (10.0, 20.0),
            start: 0.0,
            sweep: 1.0,
        };
        assert!(!spans_overlap(&a, &touching, 1e-6, 1.0));
        assert!(spans_overlap(&a, &crossing_zero, 1e-6, 1.0));
        assert!(!spans_overlap(&a, &end_to_end, 1e-6, 1.0));
        assert!(co_surface_pairs(&groups(&[])).is_empty());
    }
}
