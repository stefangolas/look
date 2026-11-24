#![deny(clippy::unwrap_used)]

//! The identity table: the single authority for "same point" in one
//! evaluation (docs/IDENTITY_AUTHORITY_PROPOSITION.md, D3 and P1).
//!
//! Built ONCE per cover evaluation from the trace's seeds, and passed by
//! reference to every stage that names points: the traced cover
//! (`trace_face_arcs`), the certified fallback, and the diagnostic entry
//! points. No other code may decide that two seed references are one point.
//! The union rules live in `float_cover::seed_identities_with` and are
//! called only from [`IdentityTable::build`].
//!
//! ```text
//! @rep(entity=Seed, form=identity_table, role=authoritative)
//! ```

use std::collections::BTreeMap;

use truck_epistemics::P2Grade;

use super::coincidence::SAME_POINT;
use super::float_cover::{distinct_arc_ends, seed_identities_with, SeedConformity};
use super::float_trace::{SeedId, TraceOutcome};
use super::nary::LeafSolid;

/// One evaluation's partition of seed references into point classes.
#[derive(Debug, Clone, Default)]
pub(super) struct IdentityTable {
    /// @rep(entity=Seed, form=identity, role=authoritative)
    /// Class identifier of every seed (D3 `id`).
    pub(super) ids: BTreeMap<SeedId, u64>,
    /// @rep(entity=Seed, form=position, role=derived, from=Seed.identity)
    /// The class's one model position, for every member (D3 `pos`).
    pub(super) models: BTreeMap<SeedId, [f64; 3]>,
    /// The representative seed index of every seed's class.
    pub(super) rep_of: BTreeMap<SeedId, usize>,
    /// Members (seed indices) of each class, keyed by representative.
    pub(super) members: BTreeMap<usize, Vec<usize>>,
    /// @rep(entity=V, form=identity, role=authoritative)
    /// Authored-vertex classes (S9a): one id per vertex; coincident vertices
    /// of different leaves share one id.
    pub(super) vertex_ids: BTreeMap<(usize, usize), u64>,
    /// @rep(entity=V, form=position, role=derived, from=V.identity)
    /// The model position of each authored-vertex reference: its class's
    /// lowest `(leaf, vertex)` member when classes are unioned (so a shared
    /// class names one point on every face), else its own point.
    pub(super) vertex_points: BTreeMap<(usize, usize), [f64; 3]>,
    /// Grade of each reference's point identity: exact equality, or the
    /// largest displacement to the representative anywhere in its class.
    pub(super) vertex_grades: BTreeMap<(usize, usize), P2Grade>,
    /// One validated realization per seed identity and face: built once per
    /// evaluation, after the overlay's aliases resolve, and read by the trace
    /// and the overlay consumers alike (proposition D3/P1).
    pub(super) realizations: super::realization::Realizations,
    pub(super) overlay: Option<super::plane_consume::Plan>,
    /// Per face: the stretches of its authored boundary that another leaf's
    /// authored edge shares (a border-of-both arc), each with the station
    /// decisions of the four-face test. Read at cell rebuild: a boundary
    /// 1-cell on a crossing stretch is a trace 1-cell of the other leaf.
    pub(super) shared_edges: BTreeMap<(usize, u32), Vec<SharedEdgeStretch>>,
    /// @rep(entity=E, form=incidence, role=authoritative)
    /// The exact edge curves and face regions of the leaves (P1), built once
    /// per evaluation; every incidence question reads this instance.
    pub(super) incidence: std::sync::Arc<super::incidence::Incidence>,
    /// @rep(entity=E, form=split_list, role=authoritative)
    /// The frozen split list of every authored edge (P2, fact I6): every
    /// named point strictly inside it, one name per point. Built after the
    /// overlay's aliases, so it carries the final seed names.
    pub(super) edge_lists: super::incidence::EdgeLists,
}

/// One shared stretch on one face (see `IdentityTable::shared_edges`).
#[derive(Clone, Debug)]
pub(super) struct SharedEdgeStretch {
    /// The other leaf, whose side bit a crossing stretch flips.
    pub(super) other_leaf: usize,
    /// Model points along the shared curve (the arc's canonical points).
    pub(super) points: Vec<[f64; 3]>,
    /// Per point: Some(true) cross, Some(false) touch, None undecided.
    pub(super) cross: Vec<Option<bool>>,
}

/// The first identity of the authored-vertex class sub-namespace (inside the
/// shared range, above the fallback points and disjoint from the seed, arc
/// and triple ranges, so no pass mistakes a vertex class for one of those).
pub(super) const VERTEX_CLASS_BASE: u64 = 0x7480_0000_0000_0000;

/// The first identity of the overlay-crossing sub-namespace (same rules).
pub(super) const CROSSING_CLASS_BASE: u64 = 0x7500_0000_0000_0000;

impl IdentityTable {
    /// Builds the table for one trace. Every caller of the cover builds it
    /// once and passes the same table to every consumer.
    pub(super) fn build(
        trace: &TraceOutcome,
        leaves: &[LeafSolid],
        tau_in: f64,
        stats: &mut SeedConformity,
    ) -> Self {
        let clock = std::time::Instant::now();
        let timing = super::diag::on("LOOK_TABLE_TIMING");
        let lap = |what: &str| {
            if timing {
                eprintln!(
                    "TABLETIME {what} {:.1} ms",
                    clock.elapsed().as_secs_f64() * 1e3
                );
            }
        };
        let (ids, models, rep_of, members) = seed_identities_with(
            &trace.seeds,
            tau_in,
            stats,
            Some(leaves),
            &distinct_arc_ends(&trace.seeds, &trace.arcs),
        );
        lap("seeds");
        let (vertex_ids, vertex_points) = authored_vertex_classes(leaves);
        lap("vertex_classes");
        let vertex_grades = authored_vertex_grades(leaves, &vertex_ids, &vertex_points);
        let mut table = IdentityTable {
            ids,
            models,
            rep_of,
            members,
            vertex_ids,
            vertex_points,
            vertex_grades,
            realizations: super::realization::Realizations::default(),
            overlay: None,
            shared_edges: BTreeMap::new(),
            incidence: std::sync::Arc::new(super::incidence::Incidence::build(leaves)),
            edge_lists: super::incidence::EdgeLists::default(),
        };
        lap("incidence");
        if super::plane_consume::overlay_on() {
            table.overlay = Some(super::plane_consume::Plan::build(leaves, &mut table));
        }
        lap("overlay");
        // Built once, after any overlay aliases have renamed seed classes, so
        // every consumer reads the same post-alias placement and the residual
        // census is accounted once.
        let mut corner_cache = BTreeMap::new();
        // A private surface cache: the realization records must not add faces
        // to the caller's trace surface map (that map decides which pairs the
        // cover traces, so populating it would change construction).
        let mut validation_surfaces = BTreeMap::new();
        table.realizations = super::seed_uv::owned_uv_table(
            leaves,
            &trace.seeds,
            &table.ids,
            &table.models,
            &table.members,
            &mut validation_surfaces,
            &mut corner_cache,
            stats,
        );
        lap("realizations");
        table.edge_lists = super::incidence::EdgeLists::build(
            &table.incidence,
            leaves,
            &trace.seeds,
            &table.ids,
            &table.models,
            &table.vertex_ids,
            &table.vertex_points,
            &{
                let mut sampled = super::incidence::runs_along_edges(&table.incidence, &trace.arcs);
                // a coplanar face's sides are imprinted on its partner: the
                // partner hosts those edges (its chart may bow along them)
                for (a, b) in super::float_cover::coplanar_face_pairs(leaves) {
                    for (host, guest) in [(a, b), (b, a)] {
                        let Some(face) = leaves
                            .get(guest.0)
                            .and_then(|leaf| leaf.boundary().faces().get(guest.1 as usize))
                        else {
                            continue;
                        };
                        let ring = face.loop_();
                        for i in 0..ring.len() {
                            let key = super::incidence::EdgeKey::new(
                                guest.0,
                                ring[i],
                                ring[(i + 1) % ring.len()],
                            );
                            sampled.entry(key).or_default().insert(host);
                        }
                    }
                }
                sampled
            },
            table.overlay.as_ref().map(|plan| plan.support_nodes()),
        );
        // One name per point (P2, I3): a trace seed class at a shared authored
        // vertex is that vertex.
        lap("edge_lists");
        let renames = seed_vertex_renames(
            &table.ids,
            &table.models,
            &table.vertex_ids,
            &table.vertex_points,
        );
        super::witness::event_by("identity", "seed_at_vertex_renamed", renames.len() as u64); // @witness(identity.seed_at_vertex_renamed)
        table.edge_lists.add_renames(renames);
        table
    }

    /// K5 (proposition §9 R2): the largest class diameter (max pairwise
    /// distance between members' own model points), and the number of
    /// classes wider than `tau`.
    pub(super) fn diameter_census(&self, trace: &TraceOutcome, tau: f64) -> (f64, usize) {
        let mut worst = 0.0f64;
        let mut over = 0usize;
        for members in self.members.values() {
            let mut diameter = 0.0f64;
            for (i, &a) in members.iter().enumerate() {
                for &b in &members[i + 1..] {
                    let (Some(pa), Some(pb)) = (trace.seeds.get(a), trace.seeds.get(b)) else {
                        continue;
                    };
                    let d = ((pa.model[0] - pb.model[0]).powi(2)
                        + (pa.model[1] - pb.model[1]).powi(2)
                        + (pa.model[2] - pb.model[2]).powi(2))
                    .sqrt();
                    diameter = diameter.max(d);
                }
            }
            worst = worst.max(diameter);
            if diameter > tau {
                over += 1;
            }
        }
        (worst, over)
    }
}

/// @rep(entity=V, form=identity, role=authoritative)
/// The authored-vertex classes of one evaluation (S9a): every vertex of every
/// leaf is a reference; coincident vertices of DIFFERENT leaves are one class
/// within the rounding band. A vertex alone in its class keeps a leaf-local id
/// `(leaf << 32) | vertex`; a shared class takes [`VERTEX_CLASS_BASE`] plus its
/// ordinal in (leaf, vertex) order. The table gives one answer per vertex, so
/// no later pass decides authored-vertex coincidence by distance.
/// The test view: the S9a union always on (production reads
/// [`authored_vertex_classes`], which honours `LOOK_VERTEX_CLASSES`).
#[cfg(test)]
pub(super) fn authored_vertex_identities(leaves: &[LeafSolid]) -> BTreeMap<(usize, usize), u64> {
    authored_vertex_classes_with(leaves, true).0
}

/// The classes of [`authored_vertex_identities`] plus each class's one model
/// position (its lowest `(leaf, vertex)` member). A shared class is Snapped
/// within the rounding band, so every consumer must name the class's position
/// rather than the member's own coordinate; otherwise two fragments of one
/// class carry two coordinates and R6 refuses them.
/// The authored-vertex classes of `leaves`, computed once per leaf set:
/// contact (twice), cover_term and the table each asked for them, and each
/// time paid the promotion (incidence, curve grid, face index), 4x per run.
/// Memoised by the leaves' content keys (thread-local), one answer for every
/// reader.
pub(super) fn authored_vertex_classes(
    leaves: &[LeafSolid],
) -> (
    BTreeMap<(usize, usize), u64>,
    BTreeMap<(usize, usize), [f64; 3]>,
) {
    type Classes = (
        BTreeMap<(usize, usize), u64>,
        BTreeMap<(usize, usize), [f64; 3]>,
    );
    thread_local! {
        static MEMO: std::cell::RefCell<Option<(u64, std::rc::Rc<Classes>)>> = const { std::cell::RefCell::new(None) };
    }
    let key = super::membership::leaf_set_key(leaves);
    if let Some(hit) = MEMO.with(|m| {
        m.borrow()
            .as_ref()
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| v.clone())
    }) {
        return (*hit).clone();
    }
    let computed = std::rc::Rc::new(compute_authored_vertex_classes(leaves));
    MEMO.with(|m| *m.borrow_mut() = Some((key, computed.clone())));
    (*computed).clone()
}

fn compute_authored_vertex_classes(
    leaves: &[LeafSolid],
) -> (
    BTreeMap<(usize, usize), u64>,
    BTreeMap<(usize, usize), [f64; 3]>,
) {
    // R6 validates each edge-connected shell, so point identity can be
    // shared without conflating shells. Keep an explicit diagnostic OFF
    // switch for comparisons with the pre-table path.
    let union = std::env::var("LOOK_VERTEX_CLASSES").as_deref() != Ok("0");
    let (mut ids, points) = authored_vertex_classes_with(leaves, union);
    if super::plane_consume::overlay_on() {
        // An imprint carries a plane group's authored vertices onto other
        // leaves' faces, where I-ID admits only this leaf's own ids and the
        // shared namespace. Promote every group vertex here, in the one class
        // map every consumer builds (R2 cells, cover_term, the cover table),
        // so the carrying and the host's own border name one identity.
        super::plane_consume::promote_group_vertices(leaves, &mut ids);
    }
    // P2: a vertex on another leaf's boundary (inside its edge, or on its
    // face) is named on that leaf's faces, so its class is shared - promoted
    // here, in the one class map every consumer builds.
    let clock = std::time::Instant::now();
    let promoted = super::incidence::vertices_on_other_leaves(leaves);
    if super::diag::on("LOOK_TABLE_TIMING") {
        eprintln!(
            "TABLETIME promote_vertices {:.1} ms",
            clock.elapsed().as_secs_f64() * 1e3
        );
    }
    for key in promoted {
        if let Some(id) = ids.get_mut(&key) {
            if !super::nassemble::is_shared_identity(*id) {
                *id |= 0x7600_0000_0000_0000;
                super::witness::event("identity", "foreign_edge_vertex_promoted");
                // @witness(identity.foreign_edge_vertex_promoted)
            }
        }
    }
    (ids, points)
}

/// The seed classes lying at a shared authored vertex class (within
/// [`SAME_POINT`] per unit of `1 + |coordinate|`), each renamed to that
/// vertex's id and position. A seed within the band of two different vertex
/// classes is ambiguous and keeps its name.
fn seed_vertex_renames(
    ids: &BTreeMap<SeedId, u64>,
    models: &BTreeMap<SeedId, [f64; 3]>,
    vertex_ids: &BTreeMap<(usize, usize), u64>,
    vertex_points: &BTreeMap<(usize, usize), [f64; 3]>,
) -> Vec<(u64, (u64, [f64; 3]))> {
    const CELL: f64 = 1.0e-3;
    let cell_of = |p: [f64; 3]| p.map(|x| (x / CELL).floor() as i64);
    let mut grid: BTreeMap<[i64; 3], Vec<(u64, [f64; 3])>> = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for (key, &id) in vertex_ids {
        if !super::nassemble::is_shared_identity(id) || !seen.insert(id) {
            continue;
        }
        if let Some(&point) = vertex_points.get(key) {
            grid.entry(cell_of(point)).or_default().push((id, point));
        }
    }
    let mut renames = Vec::new();
    let mut done = std::collections::BTreeSet::new();
    for (seed, &id) in ids {
        if !done.insert(id) {
            continue;
        }
        let Some(&point) = models.get(seed) else {
            continue;
        };
        let band = SAME_POINT * (1.0 + point.iter().fold(0.0f64, |m, x| m.max(x.abs())));
        let home = cell_of(point);
        // the search must reach the whole band: at |x| ~ 3600 the band is
        // 3.6e-3, three cells (corner m002: seed 0x8d 3.45e-3 from vertex
        // 0xa6 was never renamed with a one-cell reach)
        let reach = (band / CELL).ceil() as i64;
        let mut near: Vec<(u64, [f64; 3])> = Vec::new();
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                for dz in -reach..=reach {
                    for &(vertex, q) in grid
                        .get(&[home[0] + dx, home[1] + dy, home[2] + dz])
                        .into_iter()
                        .flatten()
                    {
                        if point_gap(point, q) <= band && !near.iter().any(|n| n.0 == vertex) {
                            near.push((vertex, q));
                        }
                    }
                }
            }
        }
        match near.as_slice() {
            [(vertex, q)] if *vertex != id => renames.push((id, (*vertex, *q))),
            [] | [_] => {}
            _ => super::witness::event("identity", "seed_at_two_vertices"), // @witness(identity.seed_at_two_vertices)
        }
    }
    renames
}

/// [`authored_vertex_classes`] with the union decision explicit (tests).
pub(super) fn authored_vertex_classes_with(
    leaves: &[LeafSolid],
    union: bool,
) -> (
    BTreeMap<(usize, usize), u64>,
    BTreeMap<(usize, usize), [f64; 3]>,
) {
    let mut vertices: Vec<(usize, usize, [f64; 3])> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for (vertex, point) in leaf.boundary().vertices().iter().enumerate() {
            vertices.push((leaf_index, vertex, *point));
        }
    }
    if !union {
        let ids = vertices
            .iter()
            .map(|(leaf, vertex, _)| ((*leaf, *vertex), *vertex as u64))
            .collect();
        let points = vertices
            .iter()
            .map(|(leaf, vertex, point)| ((*leaf, *vertex), *point))
            .collect();
        return (ids, points);
    }
    let mut parent: Vec<usize> = (0..vertices.len()).collect();
    let mut members: Vec<Vec<usize>> = (0..vertices.len()).map(|i| vec![i]).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let cell = SAME_POINT.max(1.0e-9);
    let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
    for (index, (_, _, point)) in vertices.iter().enumerate() {
        let key = [
            (point[0] / cell).floor() as i64,
            (point[1] / cell).floor() as i64,
            (point[2] / cell).floor() as i64,
        ];
        grid.entry(key).or_default().push(index);
    }
    for (index, (leaf, _, point)) in vertices.iter().enumerate() {
        let key = [
            (point[0] / cell).floor() as i64,
            (point[1] / cell).floor() as i64,
            (point[2] / cell).floor() as i64,
        ];
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = grid.get(&[key[0] + dx, key[1] + dy, key[2] + dz]) else {
                        continue;
                    };
                    for &other in list {
                        if other <= index || vertices[other].0 == *leaf {
                            continue;
                        }
                        let q = vertices[other].2;
                        let gap = ((point[0] - q[0]).powi(2)
                            + (point[1] - q[1]).powi(2)
                            + (point[2] - q[2]).powi(2))
                        .sqrt();
                        if gap <= SAME_POINT {
                            let (mut left, mut right) =
                                (root(&mut parent, index), root(&mut parent, other));
                            if left != right {
                                // Pairwise proximity is not transitive. An
                                // accepted class must retain every authored
                                // leaf's distinct vertices and its full
                                // diameter must fit the rounding band.
                                let compatible = members[left].iter().all(|&a| {
                                    members[right].iter().all(|&b| {
                                        vertices[a].0 != vertices[b].0
                                            && point_gap(vertices[a].2, vertices[b].2) <= SAME_POINT
                                    })
                                });
                                if !compatible {
                                    super::witness::event("identity", "vertex_class_union_refused"); // @witness(identity.vertex_class_union_refused)
                                    continue;
                                }
                                // Keep the lowest reference as representative,
                                // independent of the union tree's history.
                                if right < left {
                                    std::mem::swap(&mut left, &mut right);
                                }
                                parent[right] = left;
                                let moved = std::mem::take(&mut members[right]);
                                members[left].extend(moved);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut classes: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for index in 0..vertices.len() {
        let owner = root(&mut parent, index);
        classes.entry(owner).or_default().push(index);
    }
    // Members are pushed in index order; sort classes by their first member
    // for a deterministic shared-id ordinal.
    let mut ordered: Vec<Vec<usize>> = classes.into_values().collect();
    ordered.sort_by_key(|members| members[0]);
    let mut ids = BTreeMap::new();
    let mut points: BTreeMap<(usize, usize), [f64; 3]> = BTreeMap::new();
    let mut shared_ordinal = 0u64;
    for members in ordered {
        let leaves: std::collections::BTreeSet<usize> =
            members.iter().map(|&index| vertices[index].0).collect();
        let id = if leaves.len() > 1 {
            let id = VERTEX_CLASS_BASE | shared_ordinal;
            shared_ordinal += 1;
            id
        } else {
            let (leaf, vertex, _) = vertices[members[0]];
            ((leaf as u64) << 32) | vertex as u64
        };
        let position = vertices[members[0]].2;
        for &index in &members {
            let (leaf, vertex, _) = vertices[index];
            ids.insert((leaf, vertex), id);
            points.insert((leaf, vertex), position);
        }
    }
    (ids, points)
}

fn point_gap(p: [f64; 3], q: [f64; 3]) -> f64 {
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

fn authored_vertex_grades(
    leaves: &[LeafSolid],
    ids: &BTreeMap<(usize, usize), u64>,
    points: &BTreeMap<(usize, usize), [f64; 3]>,
) -> BTreeMap<(usize, usize), P2Grade> {
    let mut max_gap: BTreeMap<u64, f64> = BTreeMap::new();
    for (leaf, solid) in leaves.iter().enumerate() {
        for (vertex, &point) in solid.boundary().vertices().iter().enumerate() {
            let key = (leaf, vertex);
            let representative = points[&key];
            // hypot preserves tiny nonzero displacements: squaring first
            // could underflow to zero and incorrectly report exact equality.
            let gap = (point[0] - representative[0])
                .hypot(point[1] - representative[1])
                .hypot(point[2] - representative[2]);
            let maximum = max_gap.entry(ids[&key]).or_default();
            *maximum = maximum.max(gap);
        }
    }
    for &eta in max_gap.values().filter(|&&eta| eta > 0.0) {
        super::witness::margin("identity.authored_vertex_snap", eta, SAME_POINT);
        // @margin(identity.authored_vertex_snap)
    }
    ids.iter()
        .map(|(&key, id)| {
            let eta = max_gap[id];
            let grade = if eta == 0.0 {
                P2Grade::Certified
            } else {
                P2Grade::Snapped { eta }
            };
            (key, grade)
        })
        .collect()
}

/// One arc on one face, as the invariant checker sees it.
pub(super) struct ArcView<'a> {
    pub(super) face: (usize, u32),
    /// The producing trace arc (both face copies share it), if traced.
    pub(super) origin: Option<usize>,
    pub(super) ids: &'a [u64],
    pub(super) points: &'a [[f64; 2]],
}

/// Runtime invariants K1-K3 over the cover's arcs after one pass
/// (proposition §6, §9 R8). Decides nothing; returns the counts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct InvariantCounts {
    /// K1: seed-range ids that are not a class of the table.
    pub(super) foreign_seed_ids: usize,
    /// K1 (informational): ids minted outside the table, by kind; P1 will
    /// absorb these (arc-interior, triple, local, fallback, other).
    pub(super) minted: [usize; 5],
    /// K2: (face, id) pairs placed at more than one uv.
    pub(super) two_places: usize,
    /// K3: traced arcs whose face copies carry different id sequences.
    pub(super) copy_mismatch: usize,
}

pub(super) fn check_invariants<'a>(
    table: &IdentityTable,
    arcs: impl Iterator<Item = ArcView<'a>>,
    examples: bool,
) -> InvariantCounts {
    use super::nassemble::{LOCAL_ID_BASE, SHARED_ARC_BASE, SHARED_ID_BASE};
    let classes: std::collections::BTreeSet<u64> = table.ids.values().copied().collect();
    let mut counts = InvariantCounts::default();
    let mut places: BTreeMap<((usize, u32), u64), [f64; 2]> = BTreeMap::new();
    let mut two_places: std::collections::BTreeSet<((usize, u32), u64)> =
        std::collections::BTreeSet::new();
    let mut copies: BTreeMap<usize, Vec<((usize, u32), Vec<u64>)>> = BTreeMap::new();
    let mut seen_minted: std::collections::BTreeSet<u64> = std::collections::BTreeSet::new();
    for arc in arcs {
        for (id, uv) in arc.ids.iter().zip(arc.points.iter()) {
            let id = *id;
            if (SHARED_ID_BASE..SHARED_ARC_BASE).contains(&id) {
                if !classes.contains(&id) {
                    counts.foreign_seed_ids += 1;
                }
            } else if seen_minted.insert(id) {
                let kind = match id >> 60 {
                    0x5 => 0,
                    0x6 => 1,
                    0x2 if id >= LOCAL_ID_BASE => 2,
                    0x7 => 3,
                    _ => 4,
                };
                counts.minted[kind] += 1;
            }
            match places.get(&(arc.face, id)) {
                None => {
                    places.insert((arc.face, id), *uv);
                }
                Some(existing) => {
                    if ((existing[0] - uv[0]).abs() > 1.0e-12
                        || (existing[1] - uv[1]).abs() > 1.0e-12)
                        && two_places.insert((arc.face, id))
                        && examples
                    {
                        eprintln!(
                            "INVARIANT_K2 face={:?} id={id:#x} at={existing:?} and={uv:?} origin={:?}",
                            arc.face, arc.origin
                        );
                    }
                }
            }
        }
        if let Some(origin) = arc.origin {
            copies
                .entry(origin)
                .or_default()
                .push((arc.face, arc.ids.to_vec()));
        }
    }
    counts.two_places = two_places.len();
    // K3: copies of one traced arc live on its two faces. Pieces of one arc
    // on the SAME face (an edge chord cut at corners) are not copies; per
    // face the pieces are joined as a set of consecutive id pairs, and the
    // two faces' sets must agree.
    for (origin, list) in &copies {
        let mut per_face: BTreeMap<(usize, u32), std::collections::BTreeSet<(u64, u64)>> =
            BTreeMap::new();
        for (face, ids) in list {
            let set = per_face.entry(*face).or_default();
            for pair in ids.windows(2) {
                set.insert((pair[0].min(pair[1]), pair[0].max(pair[1])));
            }
        }
        if per_face.len() < 2 {
            continue;
        }
        let mut sets = per_face.values();
        let Some(first) = sets.next() else {
            continue;
        };
        if sets.any(|set| set != first) {
            counts.copy_mismatch += 1;
            if examples {
                eprintln!(
                    "INVARIANT_K3 origin={origin} faces={:?}",
                    per_face
                        .iter()
                        .map(|(face, set)| (
                            *face,
                            set.iter()
                                .map(|(a, b)| format!("{a:#x}-{b:#x}"))
                                .collect::<Vec<_>>()
                        ))
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::nary::{CarrierClass, LeafBoundary, LeafSolid};

    fn box_leaf(leaf: u64, lo: [f64; 3], hi: [f64; 3]) -> LeafSolid {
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
        .expect("the test box is closed and oriented");
        LeafSolid::from_boundary(leaf, boundary)
    }

    /// Two boxes sharing one corner: that corner is one class in the shared
    /// namespace; every other vertex keeps its leaf-local id.
    #[test]
    fn coincident_corners_of_two_leaves_share_one_class() {
        let leaves = vec![
            box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
            box_leaf(1, [1.0, 1.0, 1.0], [2.0, 2.0, 2.0]),
        ];
        let ids = authored_vertex_identities(&leaves);
        let a = ids[&(0, 6)]; // (1, 1, 1)
        let b = ids[&(1, 0)]; // (1, 1, 1)
        assert_eq!(a, b);
        assert!(
            a >= VERTEX_CLASS_BASE,
            "the shared corner takes a shared id"
        );
        let c = ids[&(0, 0)]; // (0, 0, 0)
        let d = ids[&(1, 7)]; // (1, 2, 2)
        assert!(c < VERTEX_CLASS_BASE);
        assert!(d < VERTEX_CLASS_BASE);
        assert_ne!(c, d);
        assert_ne!(c, a);
    }

    #[test]
    fn vertex_classes_bound_the_whole_snap_not_only_neighbour_gaps() {
        // Each neighbouring pair is within the rounding band; the ends of
        // the three-leaf chain are not. Transitive union must not move the
        // last vertex 1.5 * SAME_POINT to the first one's representative.
        let leaves: Vec<_> = (0..3)
            .map(|i| {
                let x = i as f64 * 0.75 * SAME_POINT;
                box_leaf(i, [x, 0.0, 0.0], [1.0 + x, 1.0, 1.0])
            })
            .collect();
        let (ids, points) = authored_vertex_classes_with(&leaves, true);
        for (leaf, solid) in leaves.iter().enumerate() {
            for (vertex, p) in solid.boundary().vertices().iter().enumerate() {
                let q = points[&(leaf, vertex)];
                let gap =
                    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
                assert!(
                    gap <= SAME_POINT,
                    "class {:x} moves {gap}",
                    ids[&(leaf, vertex)]
                );
            }
        }
        assert_ne!(ids[&(0, 0)], ids[&(2, 0)]);
        let grades = authored_vertex_grades(&leaves, &ids, &points);
        assert_eq!(ids[&(0, 0)], ids[&(1, 0)]);
        assert_eq!(
            grades[&(0, 0)],
            P2Grade::Snapped {
                eta: 0.75 * SAME_POINT
            }
        );
        assert_eq!(grades[&(0, 0)], grades[&(1, 0)]);
        assert_eq!(grades[&(2, 0)], P2Grade::Certified);
        assert_eq!(
            (ids, points),
            authored_vertex_classes_with(&leaves, true),
            "class partition and representative are deterministic"
        );
    }

    #[test]
    fn cross_leaf_vertex_classes_never_collapse_an_authored_edge() {
        // The other leaf's corner is close to BOTH ends of a short edge.
        // Pairwise cross-leaf checks alone would collapse the first leaf.
        let leaves = vec![
            box_leaf(0, [0.0; 3], [0.75 * SAME_POINT, 1.0, 1.0]),
            box_leaf(1, [0.375 * SAME_POINT, 0.0, 0.0], [1.0; 3]),
        ];
        let ids = authored_vertex_identities(&leaves);
        for (leaf, solid) in leaves.iter().enumerate() {
            let unique: std::collections::BTreeSet<_> = (0..solid.boundary().vertices().len())
                .map(|vertex| ids[&(leaf, vertex)])
                .collect();
            assert_eq!(unique.len(), solid.boundary().vertices().len());
        }
    }

    #[test]
    fn a_nonzero_vertex_snap_is_never_graded_as_exact() {
        let leaves = vec![
            box_leaf(0, [0.0; 3], [1.0; 3]),
            box_leaf(1, [1.0e-200, 0.0, 0.0], [1.0; 3]),
        ];
        let (ids, points) = authored_vertex_classes_with(&leaves, true);
        let grades = authored_vertex_grades(&leaves, &ids, &points);
        assert_eq!(grades[&(0, 0)], P2Grade::Snapped { eta: 1.0e-200 });
        assert_eq!(grades[&(1, 0)], grades[&(0, 0)]);
    }

    #[test]
    fn a_seed_within_the_band_of_a_far_out_vertex_takes_its_name() {
        use super::super::float_trace::SeedId;
        let seed = SeedId {
            edge_leaf: 1,
            edge_lo: 0,
            edge_hi: 1,
            other_leaf: 0,
            other_face: 0,
            root: 0,
        };
        let vertex = [-3648.2252375135477, 860.9, 392.2230735151369];
        let model = [-3648.223050792909, 860.9, 392.2257380419447]; // 3.45e-3 away, band 3.65e-3
        let ids = BTreeMap::from([(seed, 0x4000_0000_0000_008d_u64)]);
        let models = BTreeMap::from([(seed, model)]);
        let vertex_ids = BTreeMap::from([((1usize, 7usize), 0x7600_0001_0000_00a6_u64)]);
        let vertex_points = BTreeMap::from([((1usize, 7usize), vertex)]);
        let renames = seed_vertex_renames(&ids, &models, &vertex_ids, &vertex_points);
        assert_eq!(renames.len(), 1);
        assert_eq!(renames[0].0, 0x4000_0000_0000_008d);
        assert_eq!(renames[0].1 .0, 0x7600_0001_0000_00a6);
    }
}
