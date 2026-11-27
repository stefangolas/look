#![allow(dead_code)]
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
    let k = (0..3)
        .max_by(|a, b| d[*a].abs().total_cmp(&d[*b].abs()))
        .unwrap_or(0);
    if d[k] < 0.0 {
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
    if !(n2 > 0.0) {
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
    let shift = sub(points[(cv - 1) * cu], points[0]);
    let axis_unit = unit(shift)?;
    let wmax = weights.iter().fold(0.0f64, |m, w| m.max(w.abs()));
    for j in 1..cv {
        let row_shift = sub(points[j * cu], points[0]);
        if norm(cross(row_shift, axis_unit)) > band {
            return None;
        }
        for i in 0..cu {
            if norm(sub(sub(points[j * cu + i], points[i]), row_shift)) > band
                || (weights[j * cu + i] - weights[i]).abs() > 1.0e-12 * wmax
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
        let profile: Vec<(P, f64)> = (0..cu)
            .map(|i| {
                (
                    sub(points[i], scale(axis, dot(points[i], axis))),
                    weights[i],
                )
            })
            .collect();
        Some(Carrier::Translational { axis, profile })
    };
    let Some((centre, radius, normal)) = circle3(samples[0], samples[4], samples[8]) else {
        return translational();
    };
    if !(radius > band)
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
#[derive(Clone, Debug)]
pub(super) struct Group {
    pub(super) carrier: Carrier,
    pub(super) reference: P,
    pub(super) seam: f64,
    pub(super) faces: Vec<FaceKey>,
}

impl Group {
    /// The chart coordinates of a model point: (axial distance along the
    /// axis from the foot, arc length from the seam, in [0, 2 pi r)).
    pub(super) fn chart(&self, p: P) -> [f64; 2] {
        let Carrier::Cylinder { axis, foot, radius } = self.carrier.clone() else {
            return [f64::NAN; 2]; // groups are cylinders only
        };
        let d = sub(p, foot);
        let s = dot(d, axis);
        let radial = sub(d, scale(axis, s));
        let angle = angle_about(axis, self.reference, radial);
        let from_seam = (angle - self.seam).rem_euclid(std::f64::consts::TAU);
        [s, from_seam * radius]
    }

    /// The model point of chart coordinates (the inverse of [`Group::chart`]).
    pub(super) fn lift(&self, c: [f64; 2]) -> P {
        let Carrier::Cylinder { axis, foot, radius } = self.carrier.clone() else {
            return [f64::NAN; 3]; // groups are cylinders only
        };
        let angle = self.seam + c[1] / radius;
        let other = cross(axis, self.reference);
        let radial = add(
            scale(self.reference, radius * angle.cos()),
            scale(other, radius * angle.sin()),
        );
        add(add(foot, scale(axis, c[0])), radial)
    }
}

/// The angle of `v` about `axis`, from `reference` (both normal to `axis`).
fn angle_about(axis: P, reference: P, v: P) -> f64 {
    let other = cross(axis, reference);
    dot(v, other).atan2(dot(v, reference))
}

/// A face's region in its carrier's raw chart: axial interval and angular
/// interval (start, sweep >= 0, counter-clockwise about the axis).
#[derive(Clone, Copy, Debug)]
struct Span {
    axial: (f64, f64),
    start: f64,
    sweep: f64,
}

fn face_span(leaf: &LeafSolid, face: u32, carrier: &Carrier, reference: P) -> Option<Span> {
    let Carrier::Cylinder { axis, foot, .. } = carrier.clone() else {
        return None;
    };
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
            .map(|f| face_span(&leaves[f.0], f.1, &carrier, reference))
            .collect();
        // union faces of different leaves that overlap with positive area
        let mut parent: Vec<usize> = (0..faces.len()).collect();
        fn find(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        let mut overlapping = vec![false; faces.len()];
        for i in 0..faces.len() {
            for j in i + 1..faces.len() {
                if faces[i].0 == faces[j].0 {
                    continue;
                }
                let (Some(a), Some(b)) = (&spans[i], &spans[j]) else {
                    continue;
                };
                if spans_overlap(a, b, band, radius) {
                    let (ra, rb) = (find(&mut parent, i), find(&mut parent, j));
                    parent[ra.max(rb)] = ra.min(rb);
                    overlapping[i] = true;
                    overlapping[j] = true;
                }
            }
        }
        let mut components: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in (0..faces.len()).filter(|i| overlapping[*i]) {
            components.entry(find(&mut parent, i)).or_default().push(i);
        }
        if crate::boolean::diag::on("LOOK_CARRIER_TRACE") {
            for (i, f) in faces.iter().enumerate() {
                eprintln!(
                    "CARRIER r={radius:.6} face={f:?} span={:?} overlapping={}",
                    spans[i].map(|s| (s.axial, s.start.to_degrees(), s.sweep.to_degrees())),
                    overlapping[i]
                );
            }
        }
        for members in components.values() {
            // the seam: the middle of the widest angular gap no face covers
            let mut arcs: Vec<(f64, f64)> = members
                .iter()
                .filter_map(|i| spans[*i].map(|s| (s.start, s.sweep)))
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
                faces: members.iter().map(|i| faces[*i]).collect(),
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
    let bucket = |c: &Carrier| -> (i64, i64, i64, u8, usize) {
        let (axis, kind, n) = match c {
            Carrier::Cylinder { axis, .. } => (*axis, 0u8, 0usize),
            Carrier::Translational { axis, profile } => (*axis, 1u8, profile.len()),
        };
        let r = |x: f64| (x * 1.0e4).round() as i64;
        (r(axis[0]), r(axis[1]), r(axis[2]), kind, n)
    };
    let mut buckets: BTreeMap<(i64, i64, i64, u8, usize), Vec<(Carrier, Vec<FaceKey>)>> =
        BTreeMap::new();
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
            for b in &faces[i + 1..] {
                if a.0 != b.0 {
                    out.insert(if a < b { (*a, *b) } else { (*b, *a) });
                }
            }
        }
    }
    super::witness::event_by("carrier", "same_carrier_pairs", out.len() as u64); // @witness(carrier.same_carrier_pairs)
    out
}

/// The face pairs (sorted, different leaves) of every group.
pub(super) fn co_surface_pairs(groups: &[Group]) -> BTreeSet<(FaceKey, FaceKey)> {
    let mut out = BTreeSet::new();
    for group in groups {
        for (i, a) in group.faces.iter().enumerate() {
            for b in &group.faces[i + 1..] {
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
    fn the_circle_through_three_points_is_exact() {
        let (c, r, n) = circle3([1.0, 0.0, 5.0], [0.0, 1.0, 5.0], [-1.0, 0.0, 5.0]).unwrap();
        assert!(norm(sub(c, [0.0, 0.0, 5.0])) < 1e-15);
        assert!((r - 1.0).abs() < 1e-15);
        assert!(norm(cross(n, [0.0, 0.0, 1.0])) < 1e-15);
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
    }
}
