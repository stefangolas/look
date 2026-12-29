//! Support census (proposition §10.5 step 1, design §11.10 step 0).
//!
//! One table of every support in the subdivision sense: an authored edge of a
//! leaf. A support has consumers (the faces of that leaf whose loop carries
//! it) and, when another leaf's curve runs along the same edge, cross-leaf
//! copies (an edge chord, an imprint chord, a traced arc). This census reports
//! the consumers' ordered split lists and where they disagree.
//!
//! It also separates the supports that are INTERIOR to a leaf's planar region
//! (both consumer faces lie in one plane: a fan diagonal of a cap) from the
//! outline supports. The per-plane overlay dissolves the interior ones, so a
//! cross-leaf arc along an interior support is a phantom support, counted
//! separately and never a subdivision failure.
//!
//! Diagnostic only: it decides nothing and writes no geometry.

use std::collections::{BTreeMap, BTreeSet};

use super::float_cover::{chart_edge_corners, FaceArc};
use super::nary::LeafSolid;

/// An authored edge: the owning leaf and its sorted vertex pair.
type Edge = (usize, usize, usize);
type EdgeConsumers = BTreeMap<(usize, u32), Vec<(f64, u64, [f64; 3])>>;
type ConsumerSplitList = ((usize, u32), Vec<(f64, u64)>, bool);

fn closed_pairs<T: Copy>(slice: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    slice
        .iter()
        .copied()
        .zip(slice.iter().copied().cycle().skip(1))
}

/// Counts for one evaluation.
#[derive(Debug, Default)]
pub(super) struct Report {
    /// Supports with at least two consumers.
    pub supports: usize,
    /// (support, consumer) pairs.
    pub consumers: usize,
    /// Consumers whose chart corners could not be derived.
    pub unmapped: usize,
    /// Supports whose consumers' split sets differ.
    pub split_differ: usize,
    /// Supports with equal split sets but different order along the edge.
    pub order_differ: usize,
    /// Supports not order-compared because one consumer records an identity
    /// twice along the edge (a K2 symptom, not a subdivision fact).
    pub order_repeat: usize,
    /// Supports interior to one leaf's planar region (both consumers coplanar).
    pub interior: usize,
    /// Cross-leaf arcs found along a support.
    pub cross_arcs: usize,
    /// Cross-leaf arcs missing splits the support carries within their span.
    pub cross_missing: usize,
    /// Cross-leaf arc ends inside a support that the support does not split
    /// there (an imprint/chord end named by nothing on the support).
    pub cross_unnamed_ends: usize,
    /// Cross-leaf arcs along an interior (region-dissolved) support.
    pub cross_on_interior: usize,
}

impl Report {
    /// One line for INVARIANTS output.
    pub(super) fn line(&self) -> String {
        format!(
            "supports={} consumers={} unmapped={} split_sets_differ={} order_differ={} \
             order_repeat={} interior_supports={} cross_arcs={} cross_missing={} \
             cross_unnamed_ends={} cross_on_interior={}",
            self.supports,
            self.consumers,
            self.unmapped,
            self.split_differ,
            self.order_differ,
            self.order_repeat,
            self.interior,
            self.cross_arcs,
            self.cross_missing,
            self.cross_unnamed_ends,
            self.cross_on_interior
        )
    }
}

/// The plane of a planar face: canonical-oriented normal and offset.
/// `None` for a non-planar face or a degenerate loop.
pub(super) fn face_plane(
    leaves: &[LeafSolid],
    face: (usize, u32),
    extent: f64,
) -> Option<([f64; 3], f64)> {
    let leaf = leaves.get(face.0)?;
    let vertices = leaf.boundary().vertices();
    let authored = leaf.boundary().faces().get(face.1 as usize)?;
    let points: Vec<[f64; 3]> = authored
        .loop_()
        .iter()
        .filter_map(|&index| vertices.get(index).copied())
        .collect();
    if points.len() < 3 {
        return None;
    }
    let mut normal = [0.0f64; 3];
    for (a, b) in closed_pairs(&points) {
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if length.is_nan() || length <= 0.0 {
        return None;
    }
    let mut normal = [normal[0] / length, normal[1] / length, normal[2] / length];
    let flip = normal
        .iter()
        .find(|axis| axis.abs() > 1.0e-9)
        .is_some_and(|axis| *axis < 0.0);
    if flip {
        normal = [-normal[0], -normal[1], -normal[2]];
    }
    let p0 = points.first()?;
    let offset = normal[0] * p0[0] + normal[1] * p0[1] + normal[2] * p0[2];
    if !points.iter().all(|point| {
        (normal[0] * point[0] + normal[1] * point[1] + normal[2] * point[2] - offset).abs()
            <= 1.0e-9 * extent
    }) {
        return None;
    }
    if !net_on_plane(leaves, face, normal, offset) {
        return None;
    }
    Some((normal, offset))
}

/// Whether a face's own net (if it has one) lies in the plane `n . p = d`
/// (`n` unit), every control point within `1e-9` of the coordinate scale.
/// A face is planar only when its SURFACE is: four coplanar corners do not
/// make a ruled band over a curve flat (a translated loft station gives a
/// cylinder with exactly coplanar corners). By the convex-hull property,
/// coplanar controls imply a planar surface. A face without a net is its
/// polygon (true).
pub(super) fn net_on_plane(leaves: &[LeafSolid], face: (usize, u32), n: [f64; 3], d: f64) -> bool {
    let Some(net) = leaves
        .get(face.0)
        .and_then(|leaf| leaf.boundary().faces().get(face.1 as usize))
        .and_then(|authored| authored.net())
    else {
        return true;
    };
    let ok = net.points().iter().all(|p| {
        let scale = 1.0 + p[0].abs().max(p[1].abs()).max(p[2].abs()).max(d.abs());
        (n[0] * p[0] + n[1] * p[1] + n[2] * p[2] - d).abs() <= 1.0e-9 * scale
    });
    if !ok && crate::boolean::diag::on("LOOK_NET_PLANE_TRACE") {
        let worst = net
            .points()
            .iter()
            .map(|p| (n[0] * p[0] + n[1] * p[1] + n[2] * p[2] - d).abs())
            .fold(0.0, f64::max);
        eprintln!(
            "NETPLANE off face={face:?} worst={worst:.3e} d={d:.6} n={n:?} controls={}",
            net.points().len()
        );
    }
    ok
}

/// Whether two faces of one leaf lie in one plane: the pair is interior to the
/// leaf's planar region (a fan diagonal), not a region boundary.
fn faces_coplanar(leaves: &[LeafSolid], a: (usize, u32), b: (usize, u32), extent: f64) -> bool {
    let (Some((normal, offset)), Some((other, other_offset))) =
        (face_plane(leaves, a, extent), face_plane(leaves, b, extent))
    else {
        return false;
    };
    let parallel = normal[0] * other[0] + normal[1] * other[1] + normal[2] * other[2];
    parallel >= 1.0 - 1.0e-12 && (offset - other_offset).abs() <= 1.0e-9 * extent
}

/// Whether a support is interior to one leaf's planar region: exactly two
/// consumers, both faces of the same leaf, and coplanar.
fn interior(leaves: &[LeafSolid], edge: Edge, consumers: &EdgeConsumers, extent: f64) -> bool {
    if consumers.len() != 2 {
        return false;
    }
    let mut keys = consumers.keys();
    let (Some(a), Some(b)) = (keys.next(), keys.next()) else {
        return false;
    };
    if a.0 != edge.0 || b.0 != edge.0 {
        return false;
    }
    faces_coplanar(leaves, *a, *b, extent)
}

/// The extent of every leaf vertex (the planarity test's scale).
pub(super) fn model_extent(leaves: &[LeafSolid]) -> f64 {
    let mut extent = 1.0f64;
    for leaf in leaves {
        for vertex in leaf.boundary().vertices() {
            extent = extent
                .max(vertex[0].abs())
                .max(vertex[1].abs())
                .max(vertex[2].abs());
        }
    }
    extent
}

/// Runs the census over the final face arcs of one evaluation.
pub(super) fn census(
    leaves: &[LeafSolid],
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> Report {
    let mut report = Report::default();
    let extent = model_extent(leaves);
    let mut cache: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
    type NativeEdgeConsumers = BTreeMap<Edge, EdgeConsumers>;
    // support -> consumer face -> [(parameter from lo toward hi, id, model)]
    let mut native: NativeEdgeConsumers = BTreeMap::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
            let key = (leaf_index, face_index as u32);
            let loop_ = face.loop_();
            for (a, b) in closed_pairs(loop_) {
                let (lo, hi) = (a.min(b), a.max(b));
                let consumers = native.entry((leaf_index, lo, hi)).or_default();
                let Some((c0, c1)) = chart_edge_corners(leaves, key, lo, hi, &mut cache) else {
                    consumers.entry(key).or_default();
                    report.unmapped += 1;
                    continue;
                };
                let list = consumers.entry(key).or_default();
                let Some(arcs) = out.get(&key) else {
                    continue;
                };
                let direction = [c1[0] - c0[0], c1[1] - c0[1]];
                let length2 = direction[0] * direction[0] + direction[1] * direction[1];
                if length2.is_nan() || length2 <= 0.0 {
                    continue;
                }
                // The loop walks the side either lo -> hi or hi -> lo; the
                // parameter is measured from lo so consumers compare alike.
                let forward = a == lo;
                for arc in arcs {
                    for ((id, uv), model) in arc
                        .ids
                        .iter()
                        .zip(arc.points.iter())
                        .zip(arc.canonical.iter())
                    {
                        let t = ((uv[0] - c0[0]) * direction[0] + (uv[1] - c0[1]) * direction[1])
                            / length2;
                        if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
                            continue;
                        }
                        let foot = [c0[0] + t * direction[0], c0[1] + t * direction[1]];
                        if (foot[0] - uv[0]).abs() <= 1.0e-9 && (foot[1] - uv[1]).abs() <= 1.0e-9 {
                            let parameter = if forward { t } else { 1.0 - t };
                            list.push((parameter, *id, *model));
                        }
                    }
                }
            }
        }
    }

    // Same-leaf consumers: the split sets and their order along the edge.
    for (edge, consumers) in &native {
        if consumers.len() < 2 {
            continue;
        }
        report.supports += 1;
        report.consumers += consumers.len();
        let is_interior = interior(leaves, *edge, consumers, extent);
        if is_interior {
            report.interior += 1;
        }
        // The list is of distinct identities along the edge: an identity
        // recorded at two places on one support is a K2 symptom, counted
        // separately and kept out of the order comparison (its position is not
        // a subdivision fact); an identity recorded twice at one place is one
        // point.
        let lists: Vec<ConsumerSplitList> = consumers
            .iter()
            .map(|(face, points)| {
                let mut list: Vec<(f64, u64)> = points.iter().map(|(t, id, _)| (*t, *id)).collect();
                list.sort_by(|left, right| left.0.total_cmp(&right.0).then(left.1.cmp(&right.1)));
                list.dedup_by(|left, right| {
                    left.1 == right.1 && (left.0 - right.0).abs() <= 1.0e-9
                });
                let mut seen: BTreeSet<u64> = BTreeSet::new();
                let mut repeat = false;
                list.retain(|(_, id)| {
                    if seen.insert(*id) {
                        true
                    } else {
                        repeat = true;
                        false
                    }
                });
                (*face, list, repeat)
            })
            .collect();
        let sets: Vec<BTreeSet<u64>> = lists
            .iter()
            .map(|(_, list, _)| list.iter().map(|(_, id)| *id).collect())
            .collect();
        let differs = sets
            .first()
            .is_some_and(|first| sets.iter().skip(1).any(|set| set != first));
        if differs {
            report.split_differ += 1;
            if examples {
                let only = |x: &BTreeSet<u64>, y: &BTreeSet<u64>| {
                    x.difference(y)
                        .map(|id| format!("{id:#x}"))
                        .collect::<Vec<_>>()
                };
                let names: Vec<String> = lists
                    .iter()
                    .map(|(face, _, _)| format!("{face:?}"))
                    .collect();
                if let (Some(first_name), Some(first_set)) = (names.first(), sets.first()) {
                    let detail: Vec<String> = names
                        .iter()
                        .zip(sets.iter())
                        .skip(1)
                        .map(|(name, set)| {
                            format!(
                                "{first_name}-only={:?} {name}-only={:?}",
                                only(first_set, set),
                                only(set, first_set)
                            )
                        })
                        .collect();
                    eprintln!("SUPPORTDIFF edge={edge:?} interior={is_interior} {detail:?}");
                }
            }
        } else if lists.iter().any(|(_, _, repeat)| *repeat) {
            report.order_repeat += 1;
        } else if let Some((first_face, first_list, _)) = lists.first() {
            let sequence: Vec<u64> = first_list.iter().map(|(_, id)| *id).collect();
            for (face, list, _) in lists.iter().skip(1) {
                let other: Vec<u64> = list.iter().map(|(_, id)| *id).collect();
                if other != sequence {
                    report.order_differ += 1;
                    if examples {
                        eprintln!(
                            "SUPPORTORDER edge={edge:?} interior={is_interior} {first_face:?}={sequence:x?} {face:?}={other:x?}",
                        );
                    }
                    break;
                }
            }
        }
    }

    // Cross-leaf copies running along a support: the splits it carries within
    // the copy's span must be on the copy.
    let mut points: BTreeMap<Edge, BTreeMap<u64, [f64; 3]>> = BTreeMap::new();
    for (edge, consumers) in &native {
        let entry = points.entry(*edge).or_default();
        for list in consumers.values() {
            for (_, id, model) in list {
                entry.entry(*id).or_insert(*model);
            }
        }
    }
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let dist = |a: [f64; 3], b: [f64; 3]| dot(sub(a, b), sub(a, b)).sqrt();
    for (host, arcs) in out {
        for arc in arcs {
            let Some(partner) = arc.partner else {
                continue;
            };
            if partner == host.0 || arc.canonical.len() < 2 || arc.ids.len() != arc.canonical.len()
            {
                continue;
            }
            let last = arc.canonical.len() - 1;
            let (Some(&p0), Some(&p1)) = (arc.canonical.first(), arc.canonical.last()) else {
                continue;
            };
            let Some(leaf) = leaves.get(partner) else {
                continue;
            };
            let vertices = leaf.boundary().vertices();
            let mut along: Option<Edge> = None;
            'faces: for face in leaf.boundary().faces() {
                let loop_ = face.loop_();
                for (a, b) in closed_pairs(loop_) {
                    let (Some(&va), Some(&vb)) = (vertices.get(a), vertices.get(b)) else {
                        continue;
                    };
                    let e = sub(vb, va);
                    let e2 = dot(e, e);
                    if e2.is_nan() || e2 <= 0.0 {
                        continue;
                    }
                    let on = |x: &[f64; 3]| {
                        let t = dot(sub(*x, va), e) / e2;
                        (-1.0e-9..=1.0 + 1.0e-9).contains(&t)
                            && dist(*x, [va[0] + t * e[0], va[1] + t * e[1], va[2] + t * e[2]])
                                <= 1.0e-6
                    };
                    if arc.canonical.iter().all(on) {
                        along = Some((partner, a.min(b), a.max(b)));
                        break 'faces;
                    }
                }
            }
            let Some(edge) = along else {
                continue;
            };
            report.cross_arcs += 1;
            let is_interior = native
                .get(&edge)
                .is_some_and(|consumers| interior(leaves, edge, consumers, extent));
            if is_interior {
                report.cross_on_interior += 1;
            }
            let chord = sub(p1, p0);
            let chord2 = dot(chord, chord);
            if chord2.is_nan() || chord2 <= 0.0 {
                continue;
            }
            let expected: BTreeSet<u64> = points
                .get(&edge)
                .into_iter()
                .flatten()
                .filter_map(|(id, model)| {
                    let s = dot(sub(*model, p0), chord) / chord2;
                    (s > 1.0e-9 && s < 1.0 - 1.0e-9).then_some(*id)
                })
                .collect();
            let carried: BTreeSet<u64> = arc
                .ids
                .get(1..last)
                .into_iter()
                .flatten()
                .copied()
                .collect();
            let missing: Vec<u64> = expected.difference(&carried).copied().collect();
            if !missing.is_empty() {
                report.cross_missing += 1;
                if examples {
                    eprintln!(
                        "SUPPORTCROSS edge={edge:?} host={host:?} origin={:?} interior={is_interior} missing={:?}",
                        arc.origin,
                        missing.iter().map(|id| format!("{id:#x}")).collect::<Vec<_>>()
                    );
                }
            }
            // An end of the copy inside the support's extent must be a point
            // the support itself carries; otherwise the copy names a point the
            // support does not (the imprint-end-without-seed class).
            let (Some(&va), Some(&vb)) = (vertices.get(edge.1), vertices.get(edge.2)) else {
                continue;
            };
            let e = sub(vb, va);
            let e2 = dot(e, e);
            if e2.is_nan() || e2 <= 0.0 {
                continue;
            }
            let native_ids: BTreeSet<u64> = points
                .get(&edge)
                .into_iter()
                .flatten()
                .map(|(id, _)| *id)
                .collect();
            let mut unnamed = 0usize;
            for end in [0usize, last] {
                let (Some(&id), Some(&canon)) = (arc.ids.get(end), arc.canonical.get(end)) else {
                    continue;
                };
                let s = dot(sub(canon, va), e) / e2;
                if s > 1.0e-9
                    && s < 1.0 - 1.0e-9
                    && id != edge.1 as u64
                    && id != edge.2 as u64
                    && !native_ids.contains(&id)
                {
                    unnamed += 1;
                    if examples {
                        eprintln!(
                            "SUPPORTEND edge={edge:?} host={host:?} origin={:?} end={end} id={id:#x} s={s:e}",
                            arc.origin
                        );
                    }
                }
            }
            report.cross_unnamed_ends += unnamed;
        }
    }
    report
}
