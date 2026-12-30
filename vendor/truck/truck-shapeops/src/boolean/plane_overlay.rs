//! The plane support table (proposition §11, stage 1: straight spans).
//!
//! One table per plane group: the leaf regions in that plane (same-leaf
//! coplanar edges dissolved), the region boundary sides with their exact
//! subdivision breaks, the cross-leaf events, and the region membership
//! predicate. The consumers of §11.6 (border splits, imprint, covered, trace
//! endpoints, classification) read this table; this file builds it and, for
//! now, only a shadow diagnostic consumes it.
//!
//! Stage 1 covers straight boundary spans: a side whose admitted geometry is
//! a chord. A side with a net is tested geometrically on the net restriction
//! (carrier class is not straightness: a degree-1 loft cap carries Spline and
//! is straight); a curved side refuses the group with a typed witness until
//! the rational-span stage lands. This is deliberate: a wrong overlay is worse
//! than a named refusal (design §11.8).

use std::collections::{BTreeMap, BTreeSet};

use super::identity_table::{CROSSING_CLASS_BASE, VERTEX_CLASS_BASE};
use super::nary::{LeafSolid, RationalNet};
use super::support_audit::face_plane;

/// One plane group's frame and contents.
#[derive(Debug)]
pub(super) struct Group {
    pub(super) origin: [f64; 3],
    pub(super) e1: [f64; 3],
    pub(super) e2: [f64; 3],
    pub(super) regions: Vec<Region>,
    #[cfg(test)]
    pub(super) events: Vec<Event>,
    /// One identity per distinct point after the S9a vertex union (the local
    /// stand-in for the identity table; the table lands next).
    pub(super) classes: Vec<Class>,
    /// Coincident sides of different leaves checked, and how many disagreed.
    #[cfg(test)]
    pub(super) coincident_pairs: usize,
    #[cfg(test)]
    pub(super) coincident_disagree: usize,
    /// The plane group is refused (curved span, unmapped chart): the table is
    /// incomplete and no consumer may read it.
    pub(super) refused: Option<Refusal>,
}

impl Group {
    /// The group frame's coordinates of a model point (the affine projection
    /// every side, break and region predicate is written in).
    pub(super) fn project(&self, point: [f64; 3]) -> [f64; 2] {
        let d = [
            point[0] - self.origin[0],
            point[1] - self.origin[1],
            point[2] - self.origin[2],
        ];
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        [dot(d, self.e1), dot(d, self.e2)]
    }
}

/// Why one group could not be tabulated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    CurvedSide {
        leaf: usize,
        face: u32,
        lo: usize,
        hi: usize,
    },
    UnmappedSide {
        leaf: usize,
        face: u32,
        lo: usize,
        hi: usize,
    },
}

/// One leaf's planar region: the union of its coplanar faces in the plane.
#[derive(Debug)]
pub(super) struct Region {
    pub(super) leaf: usize,
    pub(super) faces: Vec<(usize, u32)>,
    pub(super) sides: Vec<Side>,
}

impl Region {
    /// Even-odd containment in the region's boundary (straight spans): true
    /// inside the leaf's planar surface, false in a hole or outside. The
    /// region's own boundary points are on the edge of the predicate; a
    /// caller tests interior samples or sub-span midpoints, never a crossing.
    #[cfg(test)]
    pub(super) fn contains(&self, point: [f64; 2]) -> bool {
        let mut inside = false;
        for side in &self.sides {
            let (a, b) = (side.a, side.b);
            if (a[1] > point[1]) != (b[1] > point[1]) {
                let x = a[0] + (point[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if point[0] < x {
                    inside = !inside;
                }
            }
        }
        inside
    }
}

/// One boundary side of a leaf region: an authored edge of the leaf, walked
/// by one face. `edge` is the support key; both faces of the edge produce
/// their own side with the same geometry and the same break list.
#[derive(Debug)]
pub(super) struct Side {
    pub(super) face: (usize, u32),
    pub(super) edge: (usize, usize, usize),
    /// The loop direction of the side: the vertex at t = 0.
    pub(super) from: usize,
    pub(super) a: [f64; 2],
    pub(super) b: [f64; 2],
    pub(super) breaks: Vec<Break>,
    /// The resolved class id of each break, in order.
    pub(super) classes: Vec<u64>,
    /// The names of the side's two ends (t = 0, t = 1): the authored
    /// vertices, or a curve sample for a piece of a curved side.
    pub(super) ends: [Name; 2],
}

/// One ordered point on a side: a support endpoint or an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Name {
    /// An authored vertex (the entity's identity until the table unifies it).
    Vertex { leaf: usize, vertex: usize },
    /// A crossing, keyed by the unordered support pair and its canonical
    /// position (the same key on both sides).
    Crossing {
        first: (usize, usize, usize),
        second: (usize, usize, usize),
        at: [u64; 2],
    },
    /// The k-th interior sample of a curved support (LOOK_OVERLAY_CURVED),
    /// counted along the edge from its lower vertex index.
    Sample { edge: (usize, usize, usize), k: u32 },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Break {
    /// The parameter along the side from `a` to `b`.
    pub(super) t: f64,
    pub(super) name: Name,
}

/// One identity class of the group: the distinct points of every side and
/// event, after the S9a vertex union.
#[derive(Clone, Debug)]
pub(super) struct Class {
    pub(super) id: u64,
    pub(super) point: [f64; 2],
    pub(super) members: Vec<Name>,
}

/// A cross-leaf event in the plane.
#[cfg(test)]
#[derive(Clone, Debug)]
pub(super) struct Event {
    pub(super) point: [f64; 2],
    pub(super) kind: EventKind,
}

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EventKind {
    Crossing {
        first: (usize, usize, usize),
        second: (usize, usize, usize),
    },
    /// An endpoint on the other side (a T-junction), named by its vertex.
    Touch,
    /// A collinear stretch shared by two sides of different leaves.
    Overlap {
        first: (usize, usize, usize),
        second: (usize, usize, usize),
    },
}

#[derive(Default)]
struct EventLog {
    #[cfg(test)]
    events: Vec<Event>,
}

impl EventLog {
    #[cfg(test)]
    fn push_crossing(
        &mut self,
        point: [f64; 2],
        first: (usize, usize, usize),
        second: (usize, usize, usize),
    ) {
        self.events.push(Event {
            point,
            kind: EventKind::Crossing { first, second },
        });
    }

    #[cfg(not(test))]
    fn push_crossing(
        &mut self,
        _point: [f64; 2],
        _first: (usize, usize, usize),
        _second: (usize, usize, usize),
    ) {
    }

    #[cfg(test)]
    fn push_touch(&mut self, point: [f64; 2]) {
        self.events.push(Event {
            point,
            kind: EventKind::Touch,
        });
    }

    #[cfg(not(test))]
    fn push_touch(&mut self, _point: [f64; 2]) {}

    #[cfg(test)]
    fn push_overlap(
        &mut self,
        point: [f64; 2],
        first: (usize, usize, usize),
        second: (usize, usize, usize),
    ) {
        self.events.push(Event {
            point,
            kind: EventKind::Overlap { first, second },
        });
    }

    #[cfg(not(test))]
    fn push_overlap(
        &mut self,
        _point: [f64; 2],
        _first: (usize, usize, usize),
        _second: (usize, usize, usize),
    ) {
    }
}

/// Counts for one evaluation.
#[derive(Debug, Default)]
pub(super) struct Stats {
    pub(super) groups: usize,
    pub(super) refused_groups: usize,
    pub(super) regions: usize,
    pub(super) sides: usize,
    pub(super) interior_edges: usize,
    pub(super) crossings: usize,
    pub(super) touches: usize,
    pub(super) overlaps: usize,
    pub(super) name_conflicts: usize,
    pub(super) classes: usize,
    pub(super) coincident_pairs: usize,
    pub(super) coincident_disagree: usize,
    /// LOOK_OVERLAY_CURVED: curved sides sampled, and their interior samples.
    pub(super) curved_sides: usize,
    pub(super) samples: usize,
}

impl Stats {
    pub(super) fn line(&self) -> String {
        format!(
            "groups={} refused={} regions={} sides={} interior_edges={} crossings={} \
             touches={} overlaps={} name_conflicts={} classes={} coincident_pairs={} \
             coincident_disagree={} curved_sides={} samples={}",
            self.groups,
            self.refused_groups,
            self.regions,
            self.sides,
            self.interior_edges,
            self.crossings,
            self.touches,
            self.overlaps,
            self.name_conflicts,
            self.classes,
            self.coincident_pairs,
            self.coincident_disagree,
            self.curved_sides,
            self.samples
        )
    }
}

#[derive(Debug)]
pub(super) struct Overlay {
    pub(super) groups: Vec<Group>,
    pub(super) stats: Stats,
}

/// Builds the plane support table of one evaluation.
#[cfg(test)]
pub(super) fn build(leaves: &[LeafSolid]) -> Overlay {
    build_with(leaves, None)
}

type FaceKey = (usize, u32);
type PlaneGroup = ([f64; 3], Vec<FaceKey>);
type PlaneRecord = (FaceKey, [f64; 3], f64);
type PlaneBucket = ([f64; 3], f64, Vec<FaceKey>);
type BreakInserts = BTreeMap<(usize, usize), Vec<Break>>;
type EndpointNames = BTreeMap<(usize, usize, usize), Name>;

/// Groups planar faces by coplanar plane and interaction components.
fn collect_plane_groups(leaves: &[LeafSolid]) -> Vec<PlaneGroup> {
    let geom_extent = super::incidence::leaves_extent(leaves);
    let arith_extent = super::incidence::ArithmeticBound::of_leaves(leaves).as_f64() / 1.0e-9; // H-3: dimensionless face_plane ratio
    let plane_extent = geom_extent.max(arith_extent);
    // Face -> plane, bucketed; a bucket is split by the exact-ish coplanarity
    // test against its representative (one decision type, one tolerance).
    let mut planes: Vec<PlaneRecord> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face_index in 0..leaf.boundary().faces().len() {
            let key = (leaf_index, face_index as u32);
            if let Some((normal, offset)) = face_plane(leaves, key, plane_extent) {
                planes.push((key, normal, offset));
            }
        }
    }
    // Quantize normals at 1e-5 (parallel >= 1 - 1e-12 implies |dn| <= 1.42e-6 < 1e-5)
    // and offsets at max(exact_tol, 1e-12), probing +/-1 neighbor buckets so // H-3: comment note
    // coplanar planes straddling a rounding boundary always land in one group.
    let max_offset = planes
        .iter()
        .map(|(_, _, off)| off.abs())
        .fold(0.0f64, f64::max);
    let max_exact_tol = super::incidence::ExactBand::from_span(geom_extent)
        .with_arithmetic(super::incidence::ArithmeticBound::of_magnitude(max_offset));
    let offset_step = max_exact_tol.max(1.0e-12); // H-3: non-zero quantization step floor
    let mut group_planes: Vec<PlaneBucket> = Vec::new();
    let mut bucket_groups: BTreeMap<[i64; 4], Vec<usize>> = BTreeMap::new();
    for (key, normal, offset) in planes {
        let cell = [
            (normal[0] * 1.0e5).round() as i64,
            (normal[1] * 1.0e5).round() as i64,
            (normal[2] * 1.0e5).round() as i64,
            (offset / offset_step).round() as i64,
        ];
        let mut matched: Option<usize> = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for doff in -1..=1 {
                        let probe = [cell[0] + dx, cell[1] + dy, cell[2] + dz, cell[3] + doff];
                        let Some(candidates) = bucket_groups.get(&probe) else {
                            continue;
                        };
                        for &gi in candidates {
                            let Some((other_normal, other_offset, _)) = group_planes.get(gi) else {
                                continue;
                            };
                            let parallel = normal[0] * other_normal[0]
                                + normal[1] * other_normal[1]
                                + normal[2] * other_normal[2];
                            let offset_tol = super::incidence::ExactBand::from_span(geom_extent)
                                .with_arithmetic(super::incidence::ArithmeticBound::of_magnitude(
                                    offset.abs().max(other_offset.abs()),
                                ));
                            if parallel >= 1.0 - 1.0e-12 // H-3: dimensionless normal dot threshold
                                && (offset - *other_offset).abs() <= offset_tol
                            {
                                matched = Some(gi);
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
        if let Some(slot) = matched.and_then(|gi| group_planes.get_mut(gi)) {
            slot.2.push(key);
        } else {
            let gi = group_planes.len();
            group_planes.push((normal, offset, vec![key]));
            bucket_groups.entry(cell).or_default().push(gi);
        }
    }
    let mut groups: Vec<PlaneGroup> = Vec::new();
    for (normal, _, faces) in group_planes {
        if faces.is_empty() {
            continue;
        }
        if !super::interact::masked() {
            groups.push((normal, faces));
            continue;
        }
        // In a shared pass, coplanar faces of leaves that do not interact
        // (directly or through a leaf both meet) are separate groups:
        // nothing relates them, and overlaying them would split and name
        // each by the other.
        let leaves_here: Vec<usize> = {
            let mut v: Vec<usize> = faces.iter().map(|(leaf, _)| *leaf).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let mut parent: Vec<usize> = (0..leaves_here.len()).collect();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while let Some(&p) = parent.get(i) {
                if p == i {
                    break;
                }
                let gp = parent.get(p).copied().unwrap_or(p);
                if let Some(slot) = parent.get_mut(i) {
                    *slot = gp;
                }
                i = gp;
            }
            i
        }
        for a in 0..leaves_here.len() {
            for b in a + 1..leaves_here.len() {
                let (Some(&la), Some(&lb)) = (leaves_here.get(a), leaves_here.get(b)) else {
                    continue;
                };
                if super::interact::leaves_interact(la, lb) {
                    let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                    let (lo_r, hi_r) = (ra.min(rb), ra.max(rb));
                    if let Some(slot) = parent.get_mut(hi_r) {
                        *slot = lo_r;
                    }
                }
            }
        }
        let mut split: BTreeMap<usize, Vec<(usize, u32)>> = BTreeMap::new();
        for face in faces {
            let position = leaves_here.binary_search(&face.0).unwrap_or(0); // @allow(R2-semantic-default): every face's leaf is in leaves_here by construction
            let component = root(&mut parent, position);
            split.entry(component).or_default().push(face);
        }
        for part in split.into_values() {
            groups.push((normal, part));
        }
    }
    groups
}

/// Returns the face lists of every non-refused plane group spanning at least
/// two distinct leaves, without running frame construction, event resolution,
/// or name unification (used by vertex promotion).
pub(super) fn multi_leaf_group_faces(leaves: &[LeafSolid]) -> Vec<Vec<(usize, u32)>> {
    let groups = collect_plane_groups(leaves);
    let curved = curved_on();
    let mut out = Vec::new();
    for (_normal, faces) in groups {
        let Some(&(first_leaf, _)) = faces.first() else {
            continue;
        };
        if faces.iter().all(|&(l, _)| l == first_leaf) {
            continue;
        }
        let mut edge_counts: std::collections::HashMap<(usize, usize, usize), usize> =
            std::collections::HashMap::with_capacity(faces.len() * 4);
        for &(leaf_index, face_index) in &faces {
            let Some(face) = leaves
                .get(leaf_index)
                .and_then(|l| l.boundary().faces().get(face_index as usize))
            else {
                continue;
            };
            let loop_ = face.loop_();
            let count = loop_.len();
            for i in 0..count {
                let (Some(&a), Some(&b)) = (loop_.get(i), loop_.get((i + 1) % count)) else {
                    continue;
                };
                *edge_counts
                    .entry((leaf_index, a.min(b), a.max(b)))
                    .or_default() += 1;
            }
        }
        let mut refused = false;
        let mut boundary_leaves: BTreeSet<usize> = BTreeSet::new();
        'faces: for &(leaf_index, face_index) in &faces {
            let Some(leaf) = leaves.get(leaf_index) else {
                continue;
            };
            let Some(face) = leaf.boundary().faces().get(face_index as usize) else {
                continue;
            };
            let vertices = leaf.boundary().vertices();
            let loop_ = face.loop_();
            let count = loop_.len();
            for i in 0..count {
                let (Some(&a), Some(&b)) = (loop_.get(i), loop_.get((i + 1) % count)) else {
                    continue;
                };
                let (lo, hi) = (a.min(b), a.max(b));
                if edge_counts.get(&(leaf_index, lo, hi)).copied().unwrap_or(0) == 2 {
                    continue;
                }
                if vertices.get(a).is_none() || vertices.get(b).is_none() {
                    continue;
                }
                boundary_leaves.insert(leaf_index);
                match side_is_straight(leaves, (leaf_index, face_index), face, lo, hi) {
                    Some(true) => {}
                    Some(false) if curved => {
                        if side_samples(leaves, (leaf_index, face_index), face, lo, hi).is_none() {
                            refused = true;
                            break 'faces;
                        }
                    }
                    Some(false) | None => {
                        refused = true;
                        break 'faces;
                    }
                }
            }
        }
        if !refused && boundary_leaves.len() >= 2 {
            out.push(faces);
        }
    }
    out
}

/// Builds the table with the identity table's authored-vertex classes when
/// given (the authority), else with the local S9a stand-in.
pub(super) fn build_with(
    leaves: &[LeafSolid],
    vertex_ids: Option<&BTreeMap<(usize, usize), u64>>,
) -> Overlay {
    super::incidence::with_leaves_extent(leaves, || {
        let mut stats = Stats::default();
        let groups = collect_plane_groups(leaves);
        stats.groups = groups.len();
        let mut out = Vec::with_capacity(groups.len());
        for (normal, faces) in groups {
            let group = build_group(leaves, normal, &faces, &mut stats, vertex_ids);
            out.push(group);
        }
        Overlay { groups: out, stats }
    })
}

/// One plane group: frame, regions, events, subdivisions.
fn build_group(
    leaves: &[LeafSolid],
    normal: [f64; 3],
    faces: &[(usize, u32)],
    stats: &mut Stats,
    vertex_ids: Option<&BTreeMap<(usize, usize), u64>>,
) -> Group {
    let (origin, e1, e2) = frame(leaves, normal, faces);
    let frame_of = |point: [f64; 3]| -> [f64; 2] {
        let d = [
            point[0] - origin[0],
            point[1] - origin[1],
            point[2] - origin[2],
        ];
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        [dot(d, e1), dot(d, e2)]
    };
    // Edge -> faces of the group carrying it (per leaf: an authored edge
    // belongs to one leaf; the leaf index is part of the key).
    let mut edge_faces: BTreeMap<(usize, usize, usize), Vec<FaceKey>> = BTreeMap::new();
    for &(leaf_index, face_index) in faces {
        let Some(leaf) = leaves.get(leaf_index) else {
            continue;
        };
        let Some(face) = leaf.boundary().faces().get(face_index as usize) else {
            continue;
        };
        let loop_ = face.loop_();
        let count = loop_.len();
        for index in 0..count {
            let (Some(&a), Some(&b)) = (loop_.get(index), loop_.get((index + 1) % count)) else {
                continue;
            };
            let (lo, hi) = (a.min(b), a.max(b));
            edge_faces
                .entry((leaf_index, lo, hi))
                .or_default()
                .push((leaf_index, face_index));
        }
    }
    // Union the faces of one leaf across their shared (interior) edges.
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    let index_of: BTreeMap<(usize, u32), usize> = faces
        .iter()
        .enumerate()
        .map(|(index, face)| (*face, index))
        .collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while let Some(&p) = parent.get(i) {
            if p == i {
                break;
            }
            let gp = parent.get(p).copied().unwrap_or(p);
            if let Some(slot) = parent.get_mut(i) {
                *slot = gp;
            }
            i = gp;
        }
        i
    }
    for consumers in edge_faces.values() {
        let &[c0, c1] = consumers.as_slice() else {
            continue;
        };
        if c0.0 != c1.0 {
            continue;
        }
        let (Some(&a), Some(&b)) = (index_of.get(&c0), index_of.get(&c1)) else {
            continue;
        };
        let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
        if ra != rb {
            if let Some(slot) = parent.get_mut(ra) {
                *slot = rb;
            }
            stats.interior_edges += 1;
        }
    }
    let mut components: BTreeMap<usize, Vec<FaceKey>> = BTreeMap::new();
    for (index, &face) in faces.iter().enumerate() {
        let owner = root(&mut parent, index);
        components.entry(owner).or_default().push(face);
    }
    let mut refused: Option<Refusal> = None;
    let mut regions = Vec::with_capacity(components.len());
    for component in components.values() {
        let Some(&(leaf, _)) = component.first() else {
            continue;
        };
        let mut sides = Vec::new();
        for &(leaf_index, face_index) in component {
            let key = (leaf_index, face_index);
            let Some(leaf) = leaves.get(leaf_index) else {
                continue;
            };
            let Some(face) = leaf.boundary().faces().get(face_index as usize) else {
                continue;
            };
            let vertices = leaf.boundary().vertices();
            let loop_ = face.loop_();
            let count = loop_.len();
            for index in 0..count {
                let (Some(&a), Some(&b)) = (loop_.get(index), loop_.get((index + 1) % count))
                else {
                    continue;
                };
                let (lo, hi) = (a.min(b), a.max(b));
                let consumers = edge_faces.get(&(leaf_index, lo, hi));
                let boundary = consumers.map_or(0, Vec::len) != 2;
                if !boundary {
                    continue;
                }
                let (Some(&pa), Some(&pb)) = (vertices.get(a), vertices.get(b)) else {
                    continue;
                };
                let vertex_end = |vertex: usize| Name::Vertex {
                    leaf: leaf_index,
                    vertex,
                };
                let straight = side_is_straight(leaves, key, face, lo, hi);
                // LOOK_OVERLAY_CURVED: a curved side becomes straight pieces
                // between named samples of its exact net restriction.
                let pieces = match straight {
                    Some(false) if curved_on() => side_samples(leaves, key, face, lo, hi),
                    _ => None,
                };
                if let Some(points) = pieces {
                    let n = points.len() - 1;
                    let name = |i: usize| -> Name {
                        if i == 0 {
                            vertex_end(a)
                        } else if i == n {
                            vertex_end(b)
                        } else {
                            let k = if a == lo { i } else { n - i };
                            Name::Sample {
                                edge: (leaf_index, lo, hi),
                                k: k as u32,
                            }
                        }
                    };
                    stats.curved_sides += 1;
                    stats.samples += n.saturating_sub(1);
                    for i in 0..n {
                        let (Some(&pt_a), Some(&pt_b)) = (points.get(i), points.get(i + 1)) else {
                            continue;
                        };
                        sides.push(Side {
                            face: key,
                            edge: (leaf_index, lo, hi),
                            from: a,
                            a: frame_of(pt_a),
                            b: frame_of(pt_b),
                            breaks: Vec::new(),
                            classes: Vec::new(),
                            ends: [name(i), name(i + 1)],
                        });
                    }
                    continue;
                }
                match straight {
                    Some(true) => {}
                    Some(false) => {
                        refused.get_or_insert(Refusal::CurvedSide {
                            leaf: leaf_index,
                            face: face_index,
                            lo,
                            hi,
                        });
                    }
                    None => {
                        refused.get_or_insert(Refusal::UnmappedSide {
                            leaf: leaf_index,
                            face: face_index,
                            lo,
                            hi,
                        });
                    }
                }
                sides.push(Side {
                    face: key,
                    edge: (leaf_index, lo, hi),
                    from: a,
                    a: frame_of(pa),
                    b: frame_of(pb),
                    breaks: Vec::new(),
                    classes: Vec::new(),
                    ends: [vertex_end(a), vertex_end(b)],
                });
            }
        }
        if sides.is_empty() {
            continue;
        }
        regions.push(Region {
            leaf,
            faces: component.clone(),
            sides,
        });
    }
    stats.regions += regions.len();
    stats.sides += regions
        .iter()
        .map(|region| region.sides.len())
        .sum::<usize>();
    // The group's "same point" is the translation-invariant identity band
    // over the group's span (or model extent), floored by the arithmetic bound
    // at `origin`, never scaling with world-origin distance.
    let band = {
        let radius = regions
            .iter()
            .flat_map(|region| region.sides.iter())
            .flat_map(|side| [side.a, side.b])
            .fold(0.0f64, |m, p| m.max(p[0].hypot(p[1])));
        let span = super::incidence::current_model_extent()
            .unwrap_or(radius)
            .max(radius);
        let probe = [origin, [origin[0] + radius, origin[1], origin[2]]];
        let max_abs = probe
            .iter()
            .flat_map(|p| p.iter())
            .filter(|x| x.is_finite())
            .fold(0.0f64, |m, x| m.max(x.abs()));
        super::incidence::ExactBand::from_span(span)
            .with_arithmetic(super::incidence::ArithmeticBound::of_magnitude(max_abs))
    };
    let mut events = EventLog::default();
    if refused.is_none() {
        resolve_events(&mut regions, &mut events, stats, band);
    } else {
        stats.refused_groups += 1;
    }
    let (classes, coincident_pairs, coincident_disagree) = if refused.is_none() {
        resolve_names(&mut regions, stats, vertex_ids, band)
    } else {
        (Vec::new(), 0, 0)
    };
    #[cfg(not(test))]
    let _ = (coincident_pairs, coincident_disagree);
    Group {
        origin,
        e1,
        e2,
        regions,
        #[cfg(test)]
        events: events.events,
        classes,
        #[cfg(test)]
        coincident_pairs,
        #[cfg(test)]
        coincident_disagree,
        refused,
    }
}

/// The frame of one group: origin at the first vertex, e1 along the longest
/// distinct-vertex direction, e2 = n x e1.
fn frame(
    leaves: &[LeafSolid],
    normal: [f64; 3],
    faces: &[(usize, u32)],
) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut seen: std::collections::HashSet<[u64; 3]> = std::collections::HashSet::new();
    for &(leaf_index, face_index) in faces {
        let Some(leaf) = leaves.get(leaf_index) else {
            continue;
        };
        let vertices = leaf.boundary().vertices();
        if let Some(face) = leaf.boundary().faces().get(face_index as usize) {
            for &index in face.loop_() {
                if let Some(&point) = vertices.get(index) {
                    if seen.insert([point[0].to_bits(), point[1].to_bits(), point[2].to_bits()]) {
                        points.push(point);
                    }
                }
            }
        }
    }
    let origin = points.first().copied().unwrap_or([0.0; 3]);
    let mut best = ([1.0, 0.0, 0.0], 0.0f64);
    if points.len() <= 64 {
        for (i, a) in points.iter().enumerate() {
            for b in points.iter().skip(i + 1) {
                let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                if len2 > best.1 {
                    best = (d, len2);
                }
            }
        }
    } else {
        // Project into an arbitrary orthonormal basis in the plane and compute
        // the 2D convex hull: the diameter of a planar point set is attained by
        // a pair of hull vertices, preserving the exact longest pair in O(N log N).
        let seed = if normal[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u_raw = [
            normal[1] * seed[2] - normal[2] * seed[1],
            normal[2] * seed[0] - normal[0] * seed[2],
            normal[0] * seed[1] - normal[1] * seed[0],
        ];
        let u_len = (u_raw[0] * u_raw[0] + u_raw[1] * u_raw[1] + u_raw[2] * u_raw[2]).sqrt();
        let u_axis = [u_raw[0] / u_len, u_raw[1] / u_len, u_raw[2] / u_len];
        let v_axis = [
            normal[1] * u_axis[2] - normal[2] * u_axis[1],
            normal[2] * u_axis[0] - normal[0] * u_axis[2],
            normal[0] * u_axis[1] - normal[1] * u_axis[0],
        ];
        let mut pts2d: Vec<(f64, f64, usize)> = points
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let rel = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
                (
                    rel[0] * u_axis[0] + rel[1] * u_axis[1] + rel[2] * u_axis[2],
                    rel[0] * v_axis[0] + rel[1] * v_axis[1] + rel[2] * v_axis[2],
                    i,
                )
            })
            .collect();
        pts2d.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let cross2 = |o: (f64, f64, usize), a: (f64, f64, usize), b: (f64, f64, usize)| {
            (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
        };
        let mut lower: Vec<(f64, f64, usize)> = Vec::new();
        for &pt in &pts2d {
            while let [.., a, b] = lower.as_slice() {
                if cross2(*a, *b, pt) < 0.0 {
                    lower.pop();
                } else {
                    break;
                }
            }
            lower.push(pt);
        }
        let mut upper: Vec<(f64, f64, usize)> = Vec::new();
        for &pt in pts2d.iter().rev() {
            while let [.., a, b] = upper.as_slice() {
                if cross2(*a, *b, pt) < 0.0 {
                    upper.pop();
                } else {
                    break;
                }
            }
            upper.push(pt);
        }
        lower.pop();
        upper.pop();
        let mut hull: Vec<usize> = lower.into_iter().chain(upper).map(|t| t.2).collect();
        hull.sort_unstable();
        hull.dedup();
        for (hi_idx, &i) in hull.iter().enumerate() {
            let Some(&a) = points.get(i) else {
                continue;
            };
            for &j in hull.iter().skip(hi_idx + 1) {
                let Some(&b) = points.get(j) else {
                    continue;
                };
                let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                if len2 > best.1 {
                    best = (d, len2);
                }
            }
        }
    }
    let best_len = best.1.sqrt();
    let e1 = if best_len > 0.0 {
        [
            best.0[0] / best_len,
            best.0[1] / best_len,
            best.0[2] / best_len,
        ]
    } else {
        [1.0, 0.0, 0.0]
    };
    let e2 = [
        normal[1] * e1[2] - normal[2] * e1[1],
        normal[2] * e1[0] - normal[0] * e1[2],
        normal[0] * e1[1] - normal[1] * e1[0],
    ];
    let length = (e2[0] * e2[0] + e2[1] * e2[1] + e2[2] * e2[2]).sqrt();
    let e2 = if length > 0.0 {
        [e2[0] / length, e2[1] / length, e2[2] / length]
    } else {
        [0.0, 1.0, 0.0]
    };
    (origin, e1, e2)
}

/// Whether one loop side is the admitted straight chord. `None` when the
/// face has a net the restriction cannot be read from; `Some(false)` when the
/// net restriction deviates from the chord (a curved span, stage 2).
pub(super) fn side_is_straight(
    leaves: &[LeafSolid],
    key: (usize, u32),
    face: &super::nary::LeafFace,
    lo: usize,
    hi: usize,
) -> Option<bool> {
    let Some(net) = face.net() else {
        return Some(true);
    };
    let loop_ = face.loop_();
    let count = loop_.len();
    let uvs = net.loop_uv();
    if uvs.len() != count {
        return None;
    }
    let index = (0..count).find(|&i| {
        let (Some(&a), Some(&b)) = (loop_.get(i), loop_.get((i + 1) % count)) else {
            return false;
        };
        (a == lo && b == hi) || (a == hi && b == lo)
    })?;
    // Follow the loop direction: the uv parameter runs from loop_[index] to
    // loop_[index + 1], which may be (hi, lo). Ordering the chord by the
    // sorted pair compared t against 1 - t on every hi->lo side and refused
    // straight spans as curved (the gridcaps fan caps).
    let (ka, kb) = (*loop_.get(index)?, *loop_.get((index + 1) % count)?);
    let uv0 = *uvs.get(index)?;
    let uv1 = *uvs.get((index + 1) % count)?;
    let vertices = leaves
        .get(key.0)
        .and_then(|leaf| leaf.boundary().vertices().get(ka));
    let other = leaves
        .get(key.0)
        .and_then(|leaf| leaf.boundary().vertices().get(kb));
    let (Some(&pa), Some(&pb)) = (vertices, other) else {
        return None;
    };
    let chord = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
    for t in [0.25f64, 0.5, 0.75] {
        let uv = [
            uv0[0] + t * (uv1[0] - uv0[0]),
            uv0[1] + t * (uv1[1] - uv0[1]),
        ];
        let Some(point) = eval_net(net, uv[0], uv[1]) else {
            return None;
        };
        let expect = [
            pa[0] + t * chord[0],
            pa[1] + t * chord[1],
            pa[2] + t * chord[2],
        ];
        let gap = ((point[0] - expect[0]).powi(2)
            + (point[1] - expect[1]).powi(2)
            + (point[2] - expect[2]).powi(2))
        .sqrt();
        if gap > super::incidence::same_point(&[pa, pb]) {
            if crate::boolean::diag::on("LOOK_OVERLAY_TRACE") {
                eprintln!(
                    "OVERLAYSPAN curved face={key:?} side=({lo},{hi}) degrees={:?} \
                     knots=({:?},{:?}) uv0={uv0:?} uv1={uv1:?} t={t} gap={gap:.6e} \
                     point={point:?} expect={expect:?}",
                    net.degrees(),
                    net.knots_u(),
                    net.knots_v()
                );
            }
            return Some(false);
        }
    }
    Some(true)
}

/// The curved-span switch (stage 2, opt-in): `LOOK_OVERLAY_CURVED=1`.
pub(super) fn curved_on() -> bool {
    std::env::var("LOOK_OVERLAY_CURVED").as_deref() == Ok("1")
}

/// Samples `f` on [0, 1] uniformly, doubling the count until every chord's
/// midpoint deviation is at most `tol`; `None` when `f` fails or the count
/// would exceed `max_segments` (a refusal, never a coarser polyline).
pub(super) fn adaptive_samples(
    f: &dyn Fn(f64) -> Option<[f64; 3]>,
    tol: f64,
    max_segments: usize,
) -> Option<Vec<[f64; 3]>> {
    let off = |p: [f64; 3], a: [f64; 3], b: [f64; 3]| {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let dd = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        let t = if dd > 0.0 {
            (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / dd)
                .clamp(0.0, 1.0)
        } else {
            0.0
        };
        ((p[0] - a[0] - t * d[0]).powi(2)
            + (p[1] - a[1] - t * d[1]).powi(2)
            + (p[2] - a[2] - t * d[2]).powi(2))
        .sqrt()
    };
    let mut n = 1usize;
    while n <= max_segments {
        let points: Vec<[f64; 3]> = (0..=n)
            .map(|k| f(k as f64 / n as f64))
            .collect::<Option<_>>()?;
        let mut fine = true;
        for k in 0..n {
            let mid = f((k as f64 + 0.5) / n as f64)?;
            let (Some(&pk), Some(&pk1)) = (points.get(k), points.get(k + 1)) else {
                return None;
            };
            if off(mid, pk, pk1) > tol {
                fine = false;
                break;
            }
        }
        if fine {
            return Some(points);
        }
        n *= 2;
    }
    None
}

/// The exact net restriction of one loop side, sampled (see
/// `adaptive_samples`), ordered along the loop from `loop_[i]` to
/// `loop_[i + 1]`; the end points are the authored vertices exactly.
fn side_samples(
    leaves: &[LeafSolid],
    key: (usize, u32),
    face: &super::nary::LeafFace,
    lo: usize,
    hi: usize,
) -> Option<Vec<[f64; 3]>> {
    let net = face.net()?;
    let loop_ = face.loop_();
    let count = loop_.len();
    let uvs = net.loop_uv();
    if uvs.len() != count {
        return None;
    }
    let index = (0..count).find(|&i| {
        let (Some(&a), Some(&b)) = (loop_.get(i), loop_.get((i + 1) % count)) else {
            return false;
        };
        (a == lo && b == hi) || (a == hi && b == lo)
    })?;
    let (ka, kb) = (*loop_.get(index)?, *loop_.get((index + 1) % count)?);
    let (uv0, uv1) = (*uvs.get(index)?, *uvs.get((index + 1) % count)?);
    let vertices = leaves.get(key.0)?.boundary().vertices();
    let (pa, pb) = (*vertices.get(ka)?, *vertices.get(kb)?);
    let f = |t: f64| {
        eval_net(
            net,
            uv0[0] + t * (uv1[0] - uv0[0]),
            uv0[1] + t * (uv1[1] - uv0[1]),
        )
    };
    let curve_tol = super::incidence::coplanar_curve_tol(&[pa, pb]);
    let mut points = adaptive_samples(&f, curve_tol, 512)?;
    if let Some(first) = points.first_mut() {
        *first = pa;
    }
    if let Some(last) = points.last_mut() {
        *last = pb;
    }
    Some(points)
}

/// Invariant E1 (LOOK_IDENTITY_INVARIANTS): one authored edge, one curve.
/// For every edge whose two incident faces both carry a net, the two net
/// restrictions to the edge's side are evaluated at interior parameters and
/// compared (§11.3: cap and band derive from the same segment net, so they
/// must agree; a leaf defect is never averaged away). Returns (edges checked,
/// edges whose restrictions differ by more than SAME_POINT, worst gap, the
/// first few offenders as (leaf, lo, hi, gap)).
type EdgeCurveOffender = (usize, usize, usize, f64);
type EdgeCurveAgreement = (usize, usize, f64, Vec<EdgeCurveOffender>);

pub(super) fn edge_curve_agreement(leaves: &[LeafSolid]) -> EdgeCurveAgreement {
    super::incidence::with_leaves_extent(leaves, || edge_curve_agreement_inner(leaves))
}

fn edge_curve_agreement_inner(leaves: &[LeafSolid]) -> EdgeCurveAgreement {
    let mut checked = 0usize;
    let mut differ = 0usize;
    let mut worst = 0.0f64;
    let mut examples = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        let vertices = boundary.vertices();
        // edge -> [(face, side index)]
        type EdgeSideMap = BTreeMap<(usize, usize), Vec<(usize, usize)>>;
        let mut edges: EdgeSideMap = BTreeMap::new();
        for (face_index, face) in boundary.faces().iter().enumerate() {
            let loop_ = face.loop_();
            for i in 0..loop_.len() {
                let (Some(&a), Some(&b)) = (loop_.get(i), loop_.get((i + 1) % loop_.len())) else {
                    continue;
                };
                edges
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push((face_index, i));
            }
        }
        // The restriction of one face side at parameter `t` from `lo` to `hi`.
        let at = |face_index: usize, side: usize, lo: usize, t: f64| -> Option<[f64; 3]> {
            let face = boundary.faces().get(face_index)?;
            let net = face.net()?;
            let loop_ = face.loop_();
            let uvs = net.loop_uv();
            if uvs.len() != loop_.len() {
                return None;
            }
            let (mut uv0, mut uv1) = (*uvs.get(side)?, *uvs.get((side + 1) % uvs.len())?);
            if *loop_.get(side)? != lo {
                std::mem::swap(&mut uv0, &mut uv1);
            }
            eval_net(
                net,
                uv0[0] + t * (uv1[0] - uv0[0]),
                uv0[1] + t * (uv1[1] - uv0[1]),
            )
        };
        for (&(lo, hi), users) in &edges {
            let &[(fa, sa), (fb, sb)] = users.as_slice() else {
                continue;
            };
            let (Some(pa), Some(pb)) = (vertices.get(lo), vertices.get(hi)) else {
                continue;
            };
            let mut gap = 0.0f64;
            let mut both = true;
            for t in [0.125, 0.25, 0.5, 0.75, 0.875] {
                match (at(fa, sa, lo, t), at(fb, sb, lo, t)) {
                    (Some(x), Some(y)) => {
                        let d =
                            ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2))
                                .sqrt();
                        gap = gap.max(d);
                    }
                    _ => both = false,
                }
            }
            if !both {
                continue;
            }
            checked += 1;
            if gap > super::incidence::same_point(&[*pa, *pb]) {
                differ += 1;
                worst = worst.max(gap);
                if examples.len() < 6 {
                    examples.push((leaf_index, lo, hi, gap));
                }
            }
        }
    }
    (checked, differ, worst, examples)
}

/// Evaluates a clamped rational tensor-product net at `(u, v)`.
///
/// Single-span `[0, 1]^2` nets keep the direct de Casteljau path; multi-span
/// or general-domain clamped nets delegate via [`super::carrier_spline::SpanIndex`].
pub(crate) fn eval_net(net: &RationalNet, u: f64, v: f64) -> Option<[f64; 3]> {
    let (du, dv) = net.degrees();
    let unit = |degree: usize, knots: &[f64]| {
        knots.len() == 2 * (degree + 1)
            && knots
                .get(..=degree)
                .is_some_and(|prefix| prefix.iter().all(|knot| *knot == 0.0))
            && knots
                .get(degree + 1..)
                .is_some_and(|suffix| suffix.iter().all(|knot| *knot == 1.0))
    };
    if !unit(du, net.knots_u()) || !unit(dv, net.knots_v()) {
        if !u.is_finite() || !v.is_finite() {
            return None;
        }
        let index = super::carrier_spline::SpanIndex::from_net(super::nary::CarrierId(0), net)?;
        let p = index.eval_subs(u, v);
        let point = [p.x, p.y, p.z];
        return point.iter().all(|value| value.is_finite()).then_some(point);
    }
    let points = net.points();
    let weights = net.weights();
    let cu = du + 1;
    let cv = dv + 1;
    if points.len() != cu * cv || weights.len() != points.len() {
        return None;
    }
    let homogeneous: Vec<[f64; 4]> = points
        .iter()
        .zip(weights.iter())
        .map(|(point, weight)| {
            [
                point[0] * weight,
                point[1] * weight,
                point[2] * weight,
                *weight,
            ]
        })
        .collect();
    // de Casteljau in u per v-row, then in v.
    let mut rows: Vec<[f64; 4]> = Vec::with_capacity(cv);
    for j in 0..cv {
        let mut row: Vec<[f64; 4]> = homogeneous.get(cu * j..cu * (j + 1))?.to_vec();
        for level in (0..du).rev() {
            for k in 0..=level {
                let (Some(&rk), Some(&rk1)) = (row.get(k), row.get(k + 1)) else {
                    return None;
                };
                if let Some(slot) = row.get_mut(k) {
                    *slot = [
                        (1.0 - u) * rk[0] + u * rk1[0],
                        (1.0 - u) * rk[1] + u * rk1[1],
                        (1.0 - u) * rk[2] + u * rk1[2],
                        (1.0 - u) * rk[3] + u * rk1[3],
                    ];
                }
            }
        }
        rows.push(*row.first()?);
    }
    let mut column = rows;
    for level in (0..dv).rev() {
        for k in 0..=level {
            let (Some(&ck), Some(&ck1)) = (column.get(k), column.get(k + 1)) else {
                return None;
            };
            if let Some(slot) = column.get_mut(k) {
                *slot = [
                    (1.0 - v) * ck[0] + v * ck1[0],
                    (1.0 - v) * ck[1] + v * ck1[1],
                    (1.0 - v) * ck[2] + v * ck1[2],
                    (1.0 - v) * ck[3] + v * ck1[3],
                ];
            }
        }
    }
    let result = *column.first()?;
    if result[3].is_nan() || result[3].abs() <= 0.0 {
        return None;
    }
    let point = [
        result[0] / result[3],
        result[1] / result[3],
        result[2] / result[3],
    ];
    point.iter().all(|value| value.is_finite()).then_some(point)
}

/// Cross-leaf events and the one subdivision per support.
fn resolve_events(regions: &mut [Region], events: &mut EventLog, stats: &mut Stats, band: f64) {
    // (region index, side index) -> breaks to insert
    let mut inserts: BreakInserts = BTreeMap::new();
    // (region, side, end) -> shared endpoint name override
    let mut endpoint_names: EndpointNames = BTreeMap::new();
    // Precompute per-side and per-region 2D AABBs (padded by band) plus
    // X-sorted side indices with prefix max X1 for large region pairs.
    let mut side_boxes: Vec<Vec<[f64; 4]>> = Vec::with_capacity(regions.len());
    let mut region_boxes: Vec<[f64; 4]> = Vec::with_capacity(regions.len());
    type SideInterval = (f64, f64, f64, usize);
    let mut sorted_sides: Vec<Vec<SideInterval>> = Vec::with_capacity(regions.len());
    for region in regions.iter() {
        let mut sboxes = Vec::with_capacity(region.sides.len());
        let mut rx0 = f64::INFINITY;
        let mut ry0 = f64::INFINITY;
        let mut rx1 = f64::NEG_INFINITY;
        let mut ry1 = f64::NEG_INFINITY;
        let mut ssorted = Vec::with_capacity(region.sides.len());
        for (si, s) in region.sides.iter().enumerate() {
            let bx0 = s.a[0].min(s.b[0]) - band;
            let by0 = s.a[1].min(s.b[1]) - band;
            let bx1 = s.a[0].max(s.b[0]) + band;
            let by1 = s.a[1].max(s.b[1]) + band;
            rx0 = rx0.min(bx0);
            ry0 = ry0.min(by0);
            rx1 = rx1.max(bx1);
            ry1 = ry1.max(by1);
            sboxes.push([bx0, by0, bx1, by1]);
            ssorted.push((bx0, bx1, bx1, si));
        }
        ssorted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.3.cmp(&b.3)));
        let mut run_max = f64::NEG_INFINITY;
        for entry in &mut ssorted {
            run_max = run_max.max(entry.1);
            entry.2 = run_max;
        }
        side_boxes.push(sboxes);
        region_boxes.push([rx0, ry0, rx1, ry1]);
        sorted_sides.push(ssorted);
    }
    let mut hits: Vec<usize> = Vec::new();
    for a_region in 0..regions.len() {
        let Some(&rb_a) = region_boxes.get(a_region) else {
            continue;
        };
        for b_region in a_region + 1..regions.len() {
            let (Some(reg_a), Some(reg_b), Some(&rb_b)) = (
                regions.get(a_region),
                regions.get(b_region),
                region_boxes.get(b_region),
            ) else {
                continue;
            };
            if reg_a.leaf == reg_b.leaf {
                continue;
            }
            if rb_a[0] > rb_b[2] || rb_b[0] > rb_a[2] || rb_a[1] > rb_b[3] || rb_b[1] > rb_a[3] {
                continue;
            }
            let a_len = reg_a.sides.len();
            let b_len = reg_b.sides.len();
            let Some(a_sboxes) = side_boxes.get(a_region) else {
                continue;
            };
            let Some(b_sboxes) = side_boxes.get(b_region) else {
                continue;
            };
            if a_len * b_len <= 256 {
                for a_side in 0..a_len {
                    let Some(&sb_a) = a_sboxes.get(a_side) else {
                        continue;
                    };
                    if sb_a[0] > rb_b[2]
                        || rb_b[0] > sb_a[2]
                        || sb_a[1] > rb_b[3]
                        || rb_b[1] > sb_a[3]
                    {
                        continue;
                    }
                    for b_side in 0..b_len {
                        let Some(&sb_b) = b_sboxes.get(b_side) else {
                            continue;
                        };
                        if sb_a[0] > sb_b[2]
                            || sb_b[0] > sb_a[2]
                            || sb_a[1] > sb_b[3]
                            || sb_b[1] > sb_a[3]
                        {
                            continue;
                        }
                        classify_pair(
                            [a_region, a_side],
                            [b_region, b_side],
                            &mut OverlayClassifyCtx {
                                regions,
                                events,
                                inserts: &mut inserts,
                                endpoint_names: &mut endpoint_names,
                                stats,
                                band,
                            },
                        );
                    }
                }
            } else {
                let Some(b_sorted) = sorted_sides.get(b_region) else {
                    continue;
                };
                for a_side in 0..a_len {
                    let Some(&sb_a) = a_sboxes.get(a_side) else {
                        continue;
                    };
                    if sb_a[0] > rb_b[2]
                        || rb_b[0] > sb_a[2]
                        || sb_a[1] > rb_b[3]
                        || rb_b[1] > sb_a[3]
                    {
                        continue;
                    }
                    let hi = b_sorted.partition_point(|e| e.0 <= sb_a[2]);
                    hits.clear();
                    for j in (0..hi).rev() {
                        let Some(&(bx0, bx1, pmax, b_side)) = b_sorted.get(j) else {
                            break;
                        };
                        if pmax < sb_a[0] {
                            break;
                        }
                        if bx1 < sb_a[0] || bx0 > sb_a[2] {
                            continue;
                        }
                        let Some(&sb_b) = b_sboxes.get(b_side) else {
                            continue;
                        };
                        if sb_a[1] <= sb_b[3] && sb_b[1] <= sb_a[3] {
                            hits.push(b_side);
                        }
                    }
                    hits.sort_unstable();
                    for &b_side in &hits {
                        classify_pair(
                            [a_region, a_side],
                            [b_region, b_side],
                            &mut OverlayClassifyCtx {
                                regions,
                                events,
                                inserts: &mut inserts,
                                endpoint_names: &mut endpoint_names,
                                stats,
                                band,
                            },
                        );
                    }
                }
            }
        }
    }
    // Apply: endpoint names first (they can be overridden by a shared
    // endpoint), then the inserted breaks, sorted along the side.
    for (region_index, region) in regions.iter_mut().enumerate() {
        for (side_index, side) in region.sides.iter_mut().enumerate() {
            let key = (region_index, side_index);
            let mut list: Vec<Break> = vec![
                Break {
                    t: 0.0,
                    name: endpoint_names
                        .get(&(key.0, key.1, 0))
                        .copied()
                        .unwrap_or(side.ends[0]),
                },
                Break {
                    t: 1.0,
                    name: endpoint_names
                        .get(&(key.0, key.1, 1))
                        .copied()
                        .unwrap_or(side.ends[1]),
                },
            ];
            if let Some(extra) = inserts.get(&key) {
                list.extend(extra.iter().copied());
            }
            list.sort_by(|left, right| left.t.total_cmp(&right.t).then(left.name.cmp(&right.name)));
            let mut deduped: Vec<Break> = Vec::with_capacity(list.len());
            for item in list {
                if let Some(last) = deduped.last_mut() {
                    if (last.t - item.t).abs() <= 1.0e-12 {
                        if last.name != item.name {
                            stats.name_conflicts += 1;
                            super::witness::event("check", "overlay_name_two_places");
                            // @witness(check.overlay_name_two_places)
                        }
                        last.name = last.name.min(item.name);
                        continue;
                    }
                }
                deduped.push(item);
            }
            side.breaks = deduped;
        }
    }
}

struct OverlayClassifyCtx<'a> {
    regions: &'a [Region],
    events: &'a mut EventLog,
    inserts: &'a mut BreakInserts,
    endpoint_names: &'a mut EndpointNames,
    stats: &'a mut Stats,
    band: f64,
}

fn classify_pair(a_ref: [usize; 2], b_ref: [usize; 2], ctx: &mut OverlayClassifyCtx<'_>) {
    let [a_region, a_side] = a_ref;
    let [b_region, b_side] = b_ref;
    let OverlayClassifyCtx {
        regions,
        events,
        inserts,
        endpoint_names,
        stats,
        band,
    } = ctx;
    let band = *band;
    let regions = *regions;
    let (Some(a), Some(b)) = (
        regions.get(a_region).and_then(|r| r.sides.get(a_side)),
        regions.get(b_region).and_then(|r| r.sides.get(b_side)),
    ) else {
        return;
    };
    let r = [a.b[0] - a.a[0], a.b[1] - a.a[1]];
    let s = [b.b[0] - b.a[0], b.b[1] - b.a[1]];
    let r2 = r[0] * r[0] + r[1] * r[1];
    let s2 = s[0] * s[0] + s[1] * s[1];
    if !(r2 > 0.0) || !(s2 > 0.0) {
        return;
    }
    let cross = |u: [f64; 2], v: [f64; 2]| u[0] * v[1] - u[1] * v[0];
    let denom = cross(r, s);
    let w = [b.a[0] - a.a[0], b.a[1] - a.a[1]];
    let scale = r2.sqrt() * s2.sqrt();
    if denom.abs() > 1.0e-12 * scale {
        let t = cross(w, s) / denom;
        let u = cross(w, r) / denom;
        let at_end = |value: f64| value.abs() <= 1.0e-9 || (value - 1.0).abs() <= 1.0e-9;
        if !(-1.0e-9..=1.0 + 1.0e-9).contains(&t) || !(-1.0e-9..=1.0 + 1.0e-9).contains(&u) {
            return;
        }
        let t = t.clamp(0.0, 1.0);
        let u = u.clamp(0.0, 1.0);
        let pa = [a.a[0] + t * r[0], a.a[1] + t * r[1]];
        let pb = [b.a[0] + u * s[0], b.a[1] + u * s[1]];
        // One canonical point: the mean (both sides read the same bits).
        let point = [(pa[0] + pb[0]) * 0.5, (pa[1] + pb[1]) * 0.5];
        let (ta, tb) = (at_end(t), at_end(u));
        if !ta && !tb {
            let name = Name::Crossing {
                first: a.edge.min(b.edge),
                second: a.edge.max(b.edge),
                at: [point[0].to_bits(), point[1].to_bits()],
            };
            inserts
                .entry((a_region, a_side))
                .or_default()
                .push(Break { t, name });
            inserts
                .entry((b_region, b_side))
                .or_default()
                .push(Break { t: u, name });
            events.push_crossing(point, a.edge.min(b.edge), a.edge.max(b.edge));
            stats.crossings += 1;
        } else if ta && tb {
            // Shared endpoint: one identity for both sides (stage 1: the
            // lower vertex; the table unifies cross-leaf vertices later).
            let a_name = if t <= 0.5 { a.ends[0] } else { a.ends[1] };
            let b_name = if u <= 0.5 { b.ends[0] } else { b.ends[1] };
            let name = a_name.min(b_name);
            let a_end = usize::from(t > 0.5);
            let b_end = usize::from(u > 0.5);
            endpoint_names.insert((a_region, a_side, a_end), name);
            endpoint_names.insert((b_region, b_side, b_end), name);
            events.push_touch(point);
            stats.touches += 1;
        } else if ta {
            let name = if t <= 0.5 { a.ends[0] } else { a.ends[1] };
            inserts
                .entry((b_region, b_side))
                .or_default()
                .push(Break { t: u, name });
            events.push_touch(point);
            stats.touches += 1;
        } else {
            let name = if u <= 0.5 { b.ends[0] } else { b.ends[1] };
            inserts
                .entry((a_region, a_side))
                .or_default()
                .push(Break { t, name });
            events.push_touch(point);
            stats.touches += 1;
        }
        return;
    }
    // Parallel: a collinear stretch is an overlap (and its ends are splits).
    // The distance from B's start to A's line is cross(w, r) / |r|.
    if cross(w, r).abs() > band * r2.sqrt() + 1.0e-12 {
        return;
    }
    let project_a =
        |point: [f64; 2]| -> f64 { ((point[0] - a.a[0]) * r[0] + (point[1] - a.a[1]) * r[1]) / r2 };
    let project_b =
        |point: [f64; 2]| -> f64 { ((point[0] - b.a[0]) * s[0] + (point[1] - b.a[1]) * s[1]) / s2 };
    let b0 = project_a(b.a);
    let b1 = project_a(b.b);
    let u0 = project_b(a.a);
    let u1 = project_b(a.b);
    let (lo, hi) = (b0.min(b1).max(0.0), b0.max(b1).min(1.0));
    let overlap = hi - lo;
    if overlap < -1.0e-9 {
        return;
    }
    // Endpoints shared within rounding take one identity on both sides.
    let a_end = |which: usize| if which == 0 { a.ends[0] } else { a.ends[1] };
    let b_end = |which: usize| if which == 0 { b.ends[0] } else { b.ends[1] };
    let mut share = |a_end_index: usize, b_end_index: usize| {
        let name = a_end(a_end_index).min(b_end(b_end_index));
        for (region, side, end) in [
            (a_region, a_side, a_end_index),
            (b_region, b_side, b_end_index),
        ] {
            let entry = endpoint_names.entry((region, side, end)).or_insert(name);
            *entry = (*entry).min(name);
        }
    };
    if b0.abs() <= 1.0e-9 && u0.abs() <= 1.0e-9 {
        share(0, 0);
    }
    if b1.abs() <= 1.0e-9 && (u0 - 1.0).abs() <= 1.0e-9 {
        share(0, 1);
    }
    if (b0 - 1.0).abs() <= 1.0e-9 && u1.abs() <= 1.0e-9 {
        share(1, 0);
    }
    if (b1 - 1.0).abs() <= 1.0e-9 && (u1 - 1.0).abs() <= 1.0e-9 {
        share(1, 1);
    }
    if overlap <= 1.0e-9 {
        // Collinear ends meeting at a point: already an endpoint of both.
        events.push_touch([a.a[0] + lo * r[0], a.a[1] + lo * r[1]]);
        stats.touches += 1;
        return;
    }
    // The other side's endpoints that lie strictly inside this side split it.
    for (t, which) in [(b0, 0usize), (b1, 1usize)] {
        if t > 1.0e-9 && t < 1.0 - 1.0e-9 {
            inserts.entry((a_region, a_side)).or_default().push(Break {
                t,
                name: b_end(which),
            });
        }
    }
    for (t, which) in [(u0, 0usize), (u1, 1usize)] {
        if t > 1.0e-9 && t < 1.0 - 1.0e-9 {
            inserts.entry((b_region, b_side)).or_default().push(Break {
                t,
                name: a_end(which),
            });
        }
    }
    let first = a.edge.min(b.edge);
    let second = a.edge.max(b.edge);
    let middle = 0.5 * (lo + hi);
    events.push_overlap(
        [a.a[0] + middle * r[0], a.a[1] + middle * r[1]],
        first,
        second,
    );
    stats.overlaps += 1;
}

/// Resolve every break name to one identity class id. With the identity
/// table's authored-vertex classes (`vertex_ids`) the table decides the
/// vertex classes; without it the local S9a union stands in. A crossing is
/// its own class in [`CROSSING_CLASS_BASE`]. Then check the
/// outline-agreement invariant: two sides of different leaves lying on one
/// segment must carry the same class sequence.
fn resolve_names(
    regions: &mut [Region],
    stats: &mut Stats,
    vertex_ids: Option<&BTreeMap<(usize, usize), u64>>,
    band: f64,
) -> (Vec<Class>, usize, usize) {
    // Distinct names with one point each (the point on the side at the
    // break's parameter; a name recorded at two far points is a defect).
    let mut points: BTreeMap<Name, [f64; 2]> = BTreeMap::new();
    for region in regions.iter() {
        for side in &region.sides {
            for item in &side.breaks {
                let point = [
                    side.a[0] + item.t * (side.b[0] - side.a[0]),
                    side.a[1] + item.t * (side.b[1] - side.a[1]),
                ];
                match points.get(&item.name) {
                    None => {
                        points.insert(item.name, point);
                    }
                    Some(first) => {
                        let gap =
                            ((first[0] - point[0]).powi(2) + (first[1] - point[1]).powi(2)).sqrt();
                        if gap > band {
                            stats.name_conflicts += 1;
                            super::witness::event("check", "overlay_name_two_places");
                            // @witness(check.overlay_name_two_places)
                        }
                    }
                }
            }
        }
    }
    let names: Vec<Name> = points.keys().copied().collect();
    let mut by_id: BTreeMap<u64, Vec<Name>> = BTreeMap::new();
    if let Some(table) = vertex_ids {
        for name in &names {
            let id = match name {
                Name::Vertex { leaf, vertex } => table
                    .get(&(*leaf, *vertex))
                    .copied()
                    .unwrap_or(((*leaf as u64) << 32) | *vertex as u64),
                Name::Crossing { .. } | Name::Sample { .. } => crossing_id(*name),
            };
            if super::provenance::on() {
                let (named, at) = (*name, points.get(name).copied());
                super::provenance::note(id, || {
                    format!("plane overlay: named {named:?} at plane point {at:?}")
                });
            }
            by_id.entry(id).or_default().push(*name);
        }
    } else {
        // The local stand-in for the table's S9a union.
        let mut parent: Vec<usize> = (0..names.len()).collect();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while let Some(&p) = parent.get(i) {
                if p == i {
                    break;
                }
                let gp = parent.get(p).copied().unwrap_or(p);
                if let Some(slot) = parent.get_mut(i) {
                    *slot = gp;
                }
                i = gp;
            }
            i
        }
        let vertices: Vec<usize> = names
            .iter()
            .enumerate()
            .filter_map(|(index, name)| matches!(name, Name::Vertex { .. }).then_some(index))
            .collect();
        let cell = band.max(1.0e-12); // H-3: non-zero hash cell floor
        let mut grid: BTreeMap<[i64; 2], Vec<usize>> = BTreeMap::new();
        for &index in &vertices {
            let Some(&point) = names.get(index).and_then(|name| points.get(name)) else {
                continue;
            };
            let key = [
                (point[0] / cell).floor() as i64,
                (point[1] / cell).floor() as i64,
            ];
            grid.entry(key).or_default().push(index);
        }
        for &index in &vertices {
            let Some(&name) = names.get(index) else {
                continue;
            };
            let Name::Vertex { leaf, .. } = name else {
                continue;
            };
            let Some(&point) = points.get(&name) else {
                continue;
            };
            let key = [
                (point[0] / cell).floor() as i64,
                (point[1] / cell).floor() as i64,
            ];
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let Some(list) = grid.get(&[key[0] + dx, key[1] + dy]) else {
                        continue;
                    };
                    for &other in list {
                        if other <= index {
                            continue;
                        }
                        let Some(&other_name) = names.get(other) else {
                            continue;
                        };
                        let Name::Vertex {
                            leaf: other_leaf, ..
                        } = other_name
                        else {
                            continue;
                        };
                        if other_leaf == leaf {
                            continue;
                        }
                        let Some(&q) = points.get(&other_name) else {
                            continue;
                        };
                        let gap = ((point[0] - q[0]).powi(2) + (point[1] - q[1]).powi(2)).sqrt();
                        if gap <= band {
                            let (left, right) =
                                (root(&mut parent, index), root(&mut parent, other));
                            if left != right {
                                if let Some(slot) = parent.get_mut(left) {
                                    *slot = right;
                                }
                            }
                        }
                    }
                }
            }
        }
        type ComponentMembers = (usize, Vec<Name>);
        let mut roots: BTreeMap<usize, ComponentMembers> = BTreeMap::new();
        for (index, name) in names.iter().enumerate() {
            let owner = root(&mut parent, index);
            let entry = roots.entry(owner).or_insert((index, Vec::new()));
            entry.1.push(*name);
        }
        let mut ordered: Vec<ComponentMembers> = roots.into_values().collect();
        ordered.sort_by_key(|(first, _)| *first);
        let mut shared_ordinal = 0u64;
        for (_, members) in ordered {
            let Some(&first_member) = members.first() else {
                continue;
            };
            let all_vertices = members
                .iter()
                .all(|name| matches!(name, Name::Vertex { .. }));
            let leaves: BTreeSet<usize> = members
                .iter()
                .filter_map(|name| match name {
                    Name::Vertex { leaf, .. } => Some(*leaf),
                    Name::Crossing { .. } | Name::Sample { .. } => None,
                })
                .collect();
            let id = if !all_vertices {
                let crossing = members
                    .iter()
                    .find(|name| matches!(name, Name::Crossing { .. } | Name::Sample { .. }))
                    .copied()
                    .unwrap_or(first_member);
                crossing_id(crossing)
            } else if leaves.len() <= 1 {
                let Name::Vertex { leaf, vertex } = first_member else {
                    continue;
                };
                ((leaf as u64) << 32) | vertex as u64
            } else {
                let id = VERTEX_CLASS_BASE | shared_ordinal;
                shared_ordinal += 1;
                id
            };
            for name in members {
                by_id.entry(id).or_default().push(name);
            }
        }
    }
    // One Class per id.
    let mut class_of_name: BTreeMap<Name, u64> = BTreeMap::new();
    let mut classes: Vec<Class> = Vec::new();
    for (id, members) in &by_id {
        let Some(&point) = members.first().and_then(|first| points.get(first)) else {
            continue;
        };
        for name in members {
            class_of_name.insert(*name, *id);
        }
        classes.push(Class {
            id: *id,
            point,
            members: members.clone(),
        });
    }
    for region in regions.iter_mut() {
        for side in region.sides.iter_mut() {
            side.classes = side
                .breaks
                .iter()
                .filter_map(|item| class_of_name.get(&item.name).copied())
                .collect();
        }
    }
    stats.classes += classes.len();
    // Outline agreement: coincident sides of different leaves carry the same
    // class sequence along the segment (either traversal). Indexed by midpoint
    // cell so large multi-hole plane groups avoid O(S^2) all-pairs checks.
    let same =
        |p: [f64; 2], q: [f64; 2]| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt() <= band;
    let mid_cell = (band * 2.0).max(1.0e-5);
    let cell_of = |a: [f64; 2], b: [f64; 2]| -> [i64; 2] {
        let mx = 0.5 * (a[0] + b[0]);
        let my = 0.5 * (a[1] + b[1]);
        [
            (mx / mid_cell).floor() as i64,
            (my / mid_cell).floor() as i64,
        ]
    };
    let mut side_grid: rustc_hash::FxHashMap<[i64; 2], Vec<(usize, usize)>> =
        rustc_hash::FxHashMap::default();
    for (r_idx, region) in regions.iter().enumerate() {
        for (s_idx, side) in region.sides.iter().enumerate() {
            side_grid
                .entry(cell_of(side.a, side.b))
                .or_default()
                .push((r_idx, s_idx));
        }
    }
    let mut pairs = 0usize;
    let mut disagree = 0usize;
    for (a_region, region) in regions.iter().enumerate() {
        for a in &region.sides {
            let [cx, cy] = cell_of(a.a, a.b);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let Some(bucket) = side_grid.get(&[cx + dx, cy + dy]) else {
                        continue;
                    };
                    for &(b_region, b_side) in bucket {
                        let Some(b_reg) = regions.get(b_region) else {
                            continue;
                        };
                        if b_region <= a_region || b_reg.leaf == region.leaf {
                            continue;
                        }
                        let Some(b) = b_reg.sides.get(b_side) else {
                            continue;
                        };
                        let forward = same(a.a, b.a) && same(a.b, b.b);
                        let reversed = same(a.a, b.b) && same(a.b, b.a);
                        if !forward && !reversed {
                            continue;
                        }
                        pairs += 1;
                        let agree = if forward {
                            a.classes == b.classes
                        } else {
                            let mut reverse = b.classes.clone();
                            reverse.reverse();
                            a.classes == reverse
                        };
                        if !agree {
                            disagree += 1;
                            if disagree <= 6 {
                                eprintln!(
                                    "OVERLAYCOINCIDENT a={:?} classes={:?} b={:?} classes={:?} reversed={reversed}",
                                    a.edge, a.classes, b.edge, b.classes
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    stats.coincident_pairs += pairs;
    stats.coincident_disagree += disagree;
    (classes, pairs, disagree)
}

/// The deterministic shared id of one overlay crossing.
pub(super) fn crossing_id(name: Name) -> u64 {
    let (first, second, at) = match name {
        Name::Crossing { first, second, at } => (first, second, at),
        // A sample: its own edge twice and the ordinal, tagged so it never
        // equals a crossing key.
        Name::Sample { edge, k } => (edge, edge, [u64::from(k), 0x5a4d_504c_4500_0000]),
        Name::Vertex { .. } => return 0,
    };
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for value in [
        first.0 as u64,
        first.1 as u64,
        first.2 as u64,
        second.0 as u64,
        second.1 as u64,
        second.2 as u64,
        at[0],
        at[1],
    ] {
        for byte in value.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    CROSSING_CLASS_BASE | (hash & 0x00ff_ffff_ffff_ffff)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::nary::{CarrierClass, LeafBoundary, LeafSolid};

    /// An axis-aligned box leaf from two corners.
    fn box_leaf(leaf: u64, lo: [f64; 3], hi: [f64; 3]) -> Result<LeafSolid, String> {
        let corners = [
            [lo[0], lo[1], lo[2]],
            [hi[0], lo[1], lo[2]],
            [hi[0], hi[1], lo[2]],
            [lo[0], hi[1], lo[2]],
            [lo[0], lo[1], hi[2]],
            [hi[0], lo[1], hi[2]],
            [hi[0], hi[1], hi[2]],
            [lo[0], hi[1], hi[2]],
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let boundary = LeafBoundary::from_parts(
            corners.to_vec(),
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .ok_or("the test box is closed and oriented")?;
        Ok(LeafSolid::from_boundary(leaf, boundary))
    }

    /// A straight segment needs no interior sample.
    #[test]
    fn adaptive_samples_keep_a_line_whole() -> Result<(), String> {
        let f = |t: f64| Some([t * 10.0, 2.0 * t, 0.0]);
        let curve_tol = crate::boolean::incidence::coplanar_curve_tol(&[]);
        let points = adaptive_samples(&f, curve_tol, 512).ok_or("a line samples")?;
        assert_eq!(points.len(), 2);
        Ok(())
    }

    /// A circular arc is sampled until every chord's sagitta is within the
    /// tolerance, and no finer than one doubling past it.
    #[test]
    fn adaptive_samples_bound_a_circular_sagitta() -> Result<(), String> {
        let radius = 50.0f64;
        let sweep = 1.0f64; // radians
        let f = |t: f64| {
            let angle = sweep * t;
            Some([radius * angle.cos(), radius * angle.sin(), 0.0])
        };
        let curve_tol = crate::boolean::incidence::coplanar_curve_tol(&[]);
        let points = adaptive_samples(&f, curve_tol, 512).ok_or("an arc samples")?;
        let n = points.len() - 1;
        let sagitta = |segments: usize| radius * (1.0 - (sweep / (2.0 * segments as f64)).cos());
        assert!(sagitta(n) <= curve_tol, "n={n} sagitta={}", sagitta(n));
        assert!(sagitta(n / 2) > curve_tol, "n={n} is finer than needed");
        assert!(n.is_power_of_two());
        Ok(())
    }

    /// Past the segment cap the sampler refuses rather than coarsen.
    #[test]
    fn adaptive_samples_refuse_past_the_cap() {
        let f = |t: f64| Some([t, (40.0 * t).sin(), 0.0]);
        assert!(adaptive_samples(&f, 1.0e-12, 8).is_none());
    }

    /// Two partial-overlap squares in one plane: two crossings, one per pair.
    #[test]
    fn two_partial_squares_cross_twice() -> Result<(), String> {
        let leaves = [
            box_leaf(0, [0.0, 0.0, 0.0], [2.0, 2.0, 1.0])?,
            box_leaf(1, [1.0, 1.0, 1.0], [3.0, 3.0, 2.0])?,
        ];
        let overlay = build(&leaves);
        let group = overlay
            .groups
            .iter()
            .find(|group| group.regions.len() == 2 && group.refused.is_none())
            .ok_or("one two-leaf plane group")?;
        assert_eq!(
            group.events.len(),
            2,
            "two boundary crossings: {:?}",
            group.events
        );
        assert_eq!(
            group
                .events
                .iter()
                .filter(|event| matches!(event.kind, EventKind::Crossing { .. }))
                .count(),
            2
        );
        let regions = &group.regions;
        assert_eq!(regions.len(), 2);
        // Each region's touched sides carry the other's endpoint or a crossing.
        assert!(regions
            .iter()
            .any(|region| region.sides.iter().any(|side| side.breaks.len() > 2)));
        Ok(())
    }

    /// An identical square: no crossings, the overlap is a stretch on every
    /// side; the two regions agree on their four corner identities.
    #[test]
    fn identical_squares_share_corners() -> Result<(), String> {
        let leaves = [
            box_leaf(0, [0.0, 0.0, 0.0], [2.0, 2.0, 1.0])?,
            box_leaf(1, [0.0, 0.0, 1.0], [2.0, 2.0, 2.0])?,
        ];
        let overlay = build(&leaves);
        let group = overlay
            .groups
            .iter()
            .find(|group| group.regions.len() == 2 && group.refused.is_none())
            .ok_or("one two-leaf plane group")?;
        assert_eq!(
            group
                .events
                .iter()
                .filter(|event| matches!(event.kind, EventKind::Touch))
                .count(),
            8,
            "four shared corners, two perpendicular pairs each"
        );
        assert_eq!(
            group
                .events
                .iter()
                .filter(|event| matches!(event.kind, EventKind::Overlap { .. }))
                .count(),
            4,
            "one overlap per side"
        );
        for region in &group.regions {
            for side in &region.sides {
                assert_eq!(side.breaks.len(), 2, "no interior split: {side:?}");
                assert_eq!(side.classes.len(), side.breaks.len());
            }
        }
        assert_eq!(
            group.coincident_pairs, 4,
            "one coincident side pair per side"
        );
        assert_eq!(
            group.coincident_disagree, 0,
            "the two outlines carry one class sequence"
        );
        // With the identity table's authored-vertex classes the same outline
        // holds, and every coincident corner is one shared class.
        let vertex_ids = crate::boolean::identity_table::authored_vertex_identities(&leaves);
        let with_table = build_with(&leaves, Some(&vertex_ids));
        let group = with_table
            .groups
            .iter()
            .find(|group| group.regions.len() == 2 && group.refused.is_none())
            .ok_or("one two-leaf plane group with the table")?;
        assert_eq!(group.coincident_pairs, 4);
        assert_eq!(group.coincident_disagree, 0);
        // The corner references the table put in one cross-leaf class carry
        // its shared id (the endpoint override may leave only one reference
        // in this group, so the class is found by its id, not its size).
        assert!(
            group
                .classes
                .iter()
                .any(|class| class.id >= VERTEX_CLASS_BASE),
            "the table's shared id is used"
        );
        Ok(())
    }

    /// A nested square has no events and containment reads true.
    #[test]
    fn a_nested_square_is_inside_and_event_free() -> Result<(), String> {
        let leaves = [
            box_leaf(0, [0.0, 0.0, 0.0], [4.0, 4.0, 1.0])?,
            box_leaf(1, [1.0, 1.0, 1.0], [2.0, 2.0, 2.0])?,
        ];
        let overlay = build(&leaves);
        let group = overlay
            .groups
            .iter()
            .find(|group| group.regions.len() == 2 && group.refused.is_none())
            .ok_or("one two-leaf plane group")?;
        assert!(group.events.is_empty(), "{:?}", group.events);
        let outer = group
            .regions
            .iter()
            .find(|region| region.faces.iter().any(|face| face.0 == 0))
            .ok_or("the outer region")?;
        let inner = group
            .regions
            .iter()
            .find(|region| region.faces.iter().any(|face| face.0 == 1))
            .ok_or("the inner region")?;
        assert!(outer.contains(group.project([1.5, 1.5, 1.0])));
        assert!(inner.contains(group.project([1.5, 1.5, 1.0])));
        assert!(!inner.contains(group.project([0.5, 0.5, 1.0])));
        assert!(!outer.contains(group.project([5.0, 5.0, 1.0])));
        Ok(())
    }

    /// A T-junction: the neighbour's vertex splits this side at exactly one
    /// point.
    #[test]
    fn a_t_junction_splits_the_hit_side() -> Result<(), String> {
        let leaves = [
            box_leaf(0, [0.0, 0.0, 0.0], [2.0, 2.0, 1.0])?,
            box_leaf(1, [1.0, 2.0, 1.0], [3.0, 3.0, 2.0])?,
        ];
        let overlay = build(&leaves);
        let group = overlay
            .groups
            .iter()
            .find(|group| group.regions.len() == 2 && group.refused.is_none())
            .ok_or("one two-leaf plane group")?;
        let hit = group
            .regions
            .iter()
            .flat_map(|region| region.sides.iter())
            .filter(|side| side.breaks.len() > 2)
            .count();
        assert!(hit >= 1, "one side carries the T-junction: {:?}", group);
        Ok(())
    }

    #[test]
    fn coplanar_faces_straddling_quantization_boundary_group_together() -> Result<(), String> {
        let leaves = [
            box_leaf(0, [0.0, 0.0, 0.0], [2.0, 2.0, 0.00049999999])?,
            box_leaf(1, [0.5, 0.5, 0.00050000001], [1.5, 1.5, 1.0])?,
        ];
        let overlay = build(&leaves);
        let grouped = overlay
            .groups
            .iter()
            .any(|g| g.regions.len() == 2 && g.refused.is_none());
        assert!(
            grouped,
            "coplanar faces 2e-11 apart across z=0.0005 must land in one plane group"
        );
        Ok(())
    }

    #[test]
    fn t15_plane_overlay_separates_1e6_gap_at_far_translation() -> Result<(), String> {
        let far = [1234.5678, -2345.6789, 3456.7891];
        let a = box_leaf(0, far, [far[0] + 10.0, far[1] + 10.0, far[2] + 10.0])?;
        let b_sep = box_leaf(
            1,
            [far[0] + 2.0, far[1] + 2.0, far[2] + 10.0 + 1.0e-6], // H-3: test gap
            [far[0] + 8.0, far[1] + 8.0, far[2] + 14.0],
        )?;
        let overlay_sep = build(&[a.clone(), b_sep]);
        assert!(
            !overlay_sep.groups.iter().any(|g| g.regions.len() >= 2),
            "1e-6 offset at FAR must NOT merge into one coplanar plane group" // H-3: test assert
        );
        let b_exact = box_leaf(
            1,
            [far[0] + 2.0, far[1] + 2.0, far[2] + 10.0],
            [far[0] + 8.0, far[1] + 8.0, far[2] + 14.0],
        )?;
        let overlay_exact = build(&[a, b_exact]);
        assert!(
            overlay_exact
                .groups
                .iter()
                .any(|g| g.regions.len() >= 2 && g.refused.is_none()),
            "exact coplanar faces at FAR must still group together"
        );
        Ok(())
    }
}
