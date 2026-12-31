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

use truck_base::cgmath64::Point3;
use truck_epistemics::P2Grade;
use truck_geometry::prelude::{ParametricSurface, SearchNearestParameter};

use super::coincidence::SAME_POINT;
use super::float_cover::{distinct_arc_ends, seed_identities_with, SeedConformity};
use super::float_trace::{SeedId, TraceOutcome};
use super::nary::LeafSolid;

pub(super) type VertexClassMaps = (
    BTreeMap<(usize, usize), u64>,
    BTreeMap<(usize, usize), [f64; 3]>,
);
type MemoVertexClasses = ((u64, u64), std::rc::Rc<VertexClassMaps>);
type VertexSeedInverseMaps = (
    BTreeMap<u64, Vec<(usize, usize)>>,
    BTreeMap<u64, Vec<SeedId>>,
);
type FacePlaceMap = BTreeMap<((usize, u32), u64), [f64; 2]>;
type OriginFaceCopyMap = BTreeMap<usize, Vec<((usize, u32), Vec<u64>)>>;
type FaceEdgePairSet = BTreeMap<(usize, u32), std::collections::BTreeSet<(u64, u64)>>;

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
    /// Order-two surface contact samples keyed by their two face references.
    pub(super) tangent_samples: BTreeMap<
        (super::float_trace::FaceKey, super::float_trace::FaceKey),
        super::float_trace::TangentSample,
    >,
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
        let previous = std::cell::Cell::new(clock);
        let lap = |what: &str| {
            if timing {
                eprintln!(
                    "TABLETIME {what} {:.1} ms",
                    clock.elapsed().as_secs_f64() * 1e3
                );
            }
            // the decision log takes each phase's own duration
            let what = what.to_string();
            super::dlog::timed("time", "table", previous.get())
                .text(|| what)
                .emit();
            previous.set(std::time::Instant::now());
        };
        let (ids, models, rep_of, members) = seed_identities_with(
            &trace.seeds,
            tau_in,
            stats,
            Some(leaves),
            &distinct_arc_ends(&trace.seeds, &trace.arcs),
        );
        lap("seeds");
        super::provenance::clear();
        if super::provenance::on() {
            // each class: its seeds (edge, other face) and their spread
            let mut by_id: BTreeMap<u64, Vec<&super::float_trace::EdgeFaceSeed>> = BTreeMap::new();
            for seed in &trace.seeds {
                if let Some(id) = ids.get(&seed.id) {
                    by_id.entry(*id).or_default().push(seed);
                }
            }
            for (id, list) in &by_id {
                let spread = list
                    .iter()
                    .flat_map(|a| {
                        list.iter().map(move |b| {
                            ((a.model[0] - b.model[0]).powi(2)
                                + (a.model[1] - b.model[1]).powi(2)
                                + (a.model[2] - b.model[2]).powi(2))
                            .sqrt()
                        })
                    })
                    .fold(0.0f64, f64::max);
                let edges: Vec<String> = list
                    .iter()
                    .map(|s| {
                        format!(
                            "{}:{}-{}x{}:{}",
                            s.id.edge_leaf,
                            s.id.edge_lo,
                            s.id.edge_hi,
                            s.id.other_leaf,
                            s.id.other_face
                        )
                    })
                    .collect();
                super::provenance::note(*id, || {
                    format!(
                        "seed class of {} [{}] spread {spread:.3e}",
                        list.len(),
                        edges.join(",")
                    )
                });
            }
        }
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
            tangent_samples: trace.tangent_samples.clone(),
            incidence: super::incidence::Incidence::cached(leaves),
            edge_lists: super::incidence::EdgeLists::default(),
        };
        for (faces, sample) in &table.tangent_samples {
            super::witness::event("incidence", "ruled_tangent_sample"); // @witness(incidence.ruled_tangent_sample)
            eprintln!("INCIDENCE tangent {faces:?} {sample:?}");
        }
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
        let uv_tables = super::seed_uv::SeedUvTables {
            seeds: &trace.seeds,
            seed_ids: &table.ids,
            models: &table.models,
        };
        table.realizations = super::seed_uv::owned_uv_table(
            leaves,
            &uv_tables,
            &table.members,
            &mut validation_surfaces,
            &mut corner_cache,
            stats,
        );
        lap("realizations");
        // One decision "this seed is that vertex", read by the edge lists
        // (a seed near an edge end is dropped only when it IS that end) and
        // by the renames below.
        let seed_own_models: BTreeMap<SeedId, [f64; 3]> = trace
            .seeds
            .iter()
            .map(|seed| (seed.id, seed.model))
            .collect();
        let vertex_renames = seed_vertex_renames_with_own_models(
            leaves,
            &table.ids,
            &table.models,
            Some(&seed_own_models),
            &table.vertex_ids,
            &table.vertex_points,
            Some(&table.incidence),
        );
        let at_vertex: BTreeMap<u64, u64> = vertex_renames
            .iter()
            .map(|(class, (vertex, _))| (*class, *vertex))
            .collect();
        let (mut sampled, hints) = super::incidence::runs_and_hints(&table.incidence, &trace.arcs);
        // a coplanar face's sides are imprinted on its partner: the
        // partner hosts those edges (its chart may bow along them).
        // Skip pairs where both faces are ROI-pruned (neither participates
        // in any kept face's arrangement).
        let roi_mask = super::roi::current();
        for (a, b) in super::float_cover::coplanar_face_pairs(leaves) {
            if roi_mask
                .as_ref()
                .is_some_and(|m| m.pruned(a.0, a.1) && m.pruned(b.0, b.1))
            {
                continue;
            }
            for (host, guest) in [(a, b), (b, a)] {
                let Some(face) = leaves
                    .get(guest.0)
                    .and_then(|leaf| leaf.boundary().faces().get(guest.1 as usize))
                else {
                    continue;
                };
                let ring = face.loop_();
                if let (Some(&first), Some(&last)) = (ring.first(), ring.last()) {
                    for pair in ring.windows(2) {
                        if let &[a, b] = pair {
                            let key = super::incidence::EdgeKey::new(guest.0, a, b);
                            sampled.entry(key).or_default().insert(host);
                        }
                    }
                    let key = super::incidence::EdgeKey::new(guest.0, last, first);
                    sampled.entry(key).or_default().insert(host);
                }
            }
        }
        lap("edge_list_runs");
        lap("edge_list_hints");
        table.edge_lists = super::incidence::EdgeLists::build(
            &table.incidence,
            leaves,
            &super::incidence::EdgeListsBuildInput {
                seeds: &trace.seeds,
                seed_ids: &table.ids,
                seed_models: &table.models,
                vertex_ids: &table.vertex_ids,
                vertex_points: &table.vertex_points,
                sampled: &sampled,
                overlay_nodes: table.overlay.as_ref().map(|plan| plan.support_nodes()),
                hints: Some(&hints),
                at_vertex: Some(&at_vertex),
            },
        );
        // One name per point (P2, I3): a trace seed class at a shared authored
        // vertex is that vertex.
        lap("edge_lists");
        let renames = vertex_renames;
        super::witness::event_by("identity", "seed_at_vertex_renamed", renames.len() as u64); // @witness(identity.seed_at_vertex_renamed)
        let mut id_origins: BTreeMap<u64, [f64; 3]> = BTreeMap::new();
        for (seed, &id) in &table.ids {
            if let Some(&pt) = table.models.get(seed) {
                id_origins.entry(id).or_insert(pt);
            }
        }
        table
            .edge_lists
            .add_renames_with_origins(renames, &id_origins);
        // Every rename is known: a refused chain's loser regains its point, and
        // every accepted rename propagates into the edge lists themselves so
        // face-border splits and trace arcs carry the exact same canonical name.
        let restored = table.edge_lists.restore_refused();
        super::witness::event_by("identity", "refused_rename_restored", restored as u64); // @witness(identity.refused_rename_restored)
        let synced = table.edge_lists.sync_lists_with_renames(&table.vertex_ids);
        super::witness::event_by("identity", "edge_list_renames_synced", synced as u64); // @witness(identity.edge_list_renames_synced)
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
            let mut rest = members.iter();
            while let Some(&a) = rest.next() {
                for &b in rest.clone() {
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
/// The class ids alone (tests).
#[cfg(test)]
pub(super) fn authored_vertex_identities(leaves: &[LeafSolid]) -> BTreeMap<(usize, usize), u64> {
    authored_vertex_classes_with(leaves).0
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
pub(super) fn authored_vertex_classes(leaves: &[LeafSolid]) -> VertexClassMaps {
    thread_local! {
        static MEMO: std::cell::RefCell<Option<MemoVertexClasses>> = const { std::cell::RefCell::new(None) };
    }
    let key = (
        super::membership::leaf_set_key(leaves),
        super::roi::current_id(),
    );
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

fn compute_authored_vertex_classes(leaves: &[LeafSolid]) -> VertexClassMaps {
    // R6 validates each edge-connected shell, so point identity can be
    // shared without conflating shells.
    let (mut ids, points) = authored_vertex_classes_with(leaves);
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
/// [`seed_vertex_renames_with_own_models`] with `seed_own_models = None` (tests).
#[cfg(test)]
fn seed_vertex_renames(
    leaves: &[LeafSolid],
    ids: &BTreeMap<SeedId, u64>,
    models: &BTreeMap<SeedId, [f64; 3]>,
    vertex_ids: &BTreeMap<(usize, usize), u64>,
    vertex_points: &BTreeMap<(usize, usize), [f64; 3]>,
    incidence: Option<&super::incidence::Incidence>,
) -> Vec<(u64, (u64, [f64; 3]))> {
    seed_vertex_renames_with_own_models(
        leaves,
        ids,
        models,
        None,
        vertex_ids,
        vertex_points,
        incidence,
    )
}

fn seed_vertex_renames_with_own_models(
    leaves: &[LeafSolid],
    ids: &BTreeMap<SeedId, u64>,
    models: &BTreeMap<SeedId, [f64; 3]>,
    seed_own_models: Option<&BTreeMap<SeedId, [f64; 3]>>,
    vertex_ids: &BTreeMap<(usize, usize), u64>,
    vertex_points: &BTreeMap<(usize, usize), [f64; 3]>,
    incidence: Option<&super::incidence::Incidence>,
) -> Vec<(u64, (u64, [f64; 3]))> {
    let mut shared_points: Vec<(u64, [f64; 3])> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (key, &id) in vertex_ids {
        if !super::nassemble::is_shared_identity(id) || !seen.insert(id) {
            continue;
        }
        if let Some(&point) = vertex_points.get(key) {
            shared_points.push((id, point));
        }
    }
    if shared_points.is_empty() {
        return Vec::new();
    }
    // The references of each vertex class, and the seeds of each seed class:
    // a seed class is a vertex when one of its seeds has a construction
    // reason to be it (the vertex ends the seed's own edge, or is a corner of
    // the face the seed was solved against), within the band; otherwise only
    // on exact coincidence. Built lazily so passes without near-vertex seeds
    // avoid allocating the full vertex/seed inverse maps.
    let inverse_maps: std::cell::OnceCell<VertexSeedInverseMaps> = std::cell::OnceCell::new();
    let get_maps = || {
        inverse_maps.get_or_init(|| {
            let mut keys_of: BTreeMap<u64, Vec<(usize, usize)>> = BTreeMap::new();
            for (key, id) in vertex_ids {
                if super::nassemble::is_shared_identity(*id) {
                    keys_of.entry(*id).or_default().push(*key);
                }
            }
            let mut seeds_of: BTreeMap<u64, Vec<SeedId>> = BTreeMap::new();
            for (seed, id) in ids {
                seeds_of.entry(*id).or_default().push(*seed);
            }
            (keys_of, seeds_of)
        })
    };
    let corner_of = |leaf: usize, face: u32, vertex: usize| {
        leaves
            .get(leaf)
            .and_then(|solid| solid.boundary().faces().get(face as usize))
            .is_some_and(|f| f.loop_().contains(&vertex))
    };
    // A construction reason names the entity the vertex must lie on for the
    // root to be it: a root of edge E against face F, with the vertex ending
    // E, is that vertex exactly when the vertex lies on F; with the vertex a
    // corner of F, when it lies on E. Near is not on: a face passing a few
    // micrometres from the vertex crosses each edge there at its own point.
    // The certified predicate decides; undecided keeps the reason alone
    // (build-first: never turn an unresolved incidence check into a missed weld),
    // while flagging `reason_certified = false` for residual tracking.
    let lies_on = |decision: Option<super::enclosure::Decision>| match decision {
        Some(super::enclosure::Decision::On { .. }) => (true, true),
        Some(super::enclosure::Decision::Off { .. }) => {
            super::witness::event("identity", "seed_vertex_reason_off"); // @witness(identity.seed_vertex_reason_off)
            (false, true)
        }
        None | Some(super::enclosure::Decision::Unresolved { .. }) => {
            super::witness::event("identity", "seed_vertex_reason_unresolved"); // @witness(identity.seed_vertex_reason_unresolved)
            (true, false)
        }
    };
    let vertex_on_other_face = |incidence: &super::incidence::Incidence,
                                s: &SeedId,
                                at: [f64; 3],
                                exact: f64|
     -> (bool, bool) {
        let Some(region) = incidence.region((s.other_leaf, s.other_face)) else {
            return lies_on(None);
        };
        let planar_proj = (region.plane().is_some()).then(|| region.project(at, None));
        let Some((decision, in_trim)) = region.certified_on_surface(at, exact) else {
            return lies_on(None);
        };
        match decision {
            super::enclosure::Decision::Off { .. } => lies_on(Some(decision)),
            super::enclosure::Decision::On { .. } => {
                if let Some(proj) = planar_proj.as_ref() {
                    if in_trim && proj.in_trim && proj.gap <= 2.0 * exact {
                        (true, true)
                    } else if !proj.in_trim || proj.gap > 2.0 * exact {
                        super::witness::event("identity", "seed_vertex_reason_off"); // @witness(identity.seed_vertex_reason_off)
                        (false, true)
                    } else {
                        lies_on(None)
                    }
                } else if in_trim {
                    (true, true)
                } else {
                    lies_on(None)
                }
            }
            super::enclosure::Decision::Unresolved { lower, upper } => {
                if lower > exact {
                    super::witness::event("identity", "seed_vertex_reason_off"); // @witness(identity.seed_vertex_reason_off)
                    return (false, true);
                }
                let mut proj_gap = region.project(at, None).gap;
                if proj_gap > 2.0 * exact {
                    if let Some(&seed_pt) = models.get(s) {
                        let seed_uv = region.project(seed_pt, None).uv;
                        proj_gap = proj_gap.min(region.project(at, Some(seed_uv)).gap);
                    }
                    let surf = region.surface();
                    let target = Point3::new(at[0], at[1], at[2]);
                    if let Some((u, v)) = surf.search_nearest_parameter(target, None, 50) {
                        let p = surf.subs(u, v);
                        let d =
                            ((p.x - at[0]).powi(2) + (p.y - at[1]).powi(2) + (p.z - at[2]).powi(2))
                                .sqrt();
                        proj_gap = proj_gap.min(d);
                    }
                }
                if proj_gap.min(upper) > 2.0 * exact {
                    super::witness::event("identity", "seed_vertex_reason_off"); // @witness(identity.seed_vertex_reason_off)
                    (false, true)
                } else if in_trim {
                    lies_on(Some(decision))
                } else {
                    lies_on(None)
                }
            }
        }
    };
    let vertex_on_seed_edge = |incidence: &super::incidence::Incidence,
                               own: super::incidence::EdgeKey,
                               at: [f64; 3],
                               exact: f64|
     -> (bool, bool) {
        match incidence.edge(own) {
            None => lies_on(None),
            Some(curve) => match curve.certified_on(at, exact) {
                super::enclosure::Decision::Unresolved { lower, upper } => {
                    let proj = curve.project(at);
                    if lower > exact || proj.gap.min(upper) > 2.0 * exact + curve.agreement() {
                        super::witness::event("identity", "seed_vertex_reason_off"); // @witness(identity.seed_vertex_reason_off)
                        (false, true)
                    } else {
                        lies_on(Some(super::enclosure::Decision::Unresolved {
                            lower,
                            upper,
                        }))
                    }
                }
                other => lies_on(Some(other)),
            },
        }
    };
    // Reject false surface-near snaps on curved grazing intersections: if the seed
    // is a converged interior root on `(edge, other_face)` strictly bracketed away
    // from `at` by opposite-sign normal offsets along `edge`, `at` is a distinct point.
    let grazing_edge_root_separated = |incidence: &super::incidence::Incidence,
                                       s: &SeedId,
                                       at: [f64; 3],
                                       edge_end_t: Option<f64>|
     -> bool {
        let Some(&seed_pt) = models.get(s) else {
            return false;
        };
        let own = super::incidence::EdgeKey::new(s.edge_leaf, s.edge_lo, s.edge_hi);
        let (Some(curve), Some(region)) = (
            incidence.edge(own),
            incidence.region((s.other_leaf, s.other_face)),
        ) else {
            return false;
        };
        let t_seed = curve.project(seed_pt).t;
        let t_at = edge_end_t.unwrap_or_else(|| curve.project(at).t);
        let dt = t_seed - t_at;
        if dt.abs() == 0.0 {
            return false;
        }
        let t_opp = (t_seed + dt).clamp(0.0, 1.0);
        let opp_dir = (t_opp - t_seed) * dt;
        if opp_dir.is_nan() || opp_dir <= 0.0 {
            return false;
        }
        let surf = region.surface();
        // Project onto the smooth surface extension (without `region.project`'s
        // trim-domain clip) so grazing crossings just past a face boundary stay
        // unclipped when bracketing opposite-sign offsets along `curve`.
        let surf_uv = |p: [f64; 3], hint: Option<[f64; 2]>| -> [f64; 2] {
            let target = Point3::new(p[0], p[1], p[2]);
            surf.search_nearest_parameter(target, hint.map(|h| (h[0], h[1])), 50)
                .map_or_else(|| region.project(p, hint).uv, |(u, v)| [u, v])
        };
        let p_seed = curve.eval(t_seed);
        let f_uv = surf_uv(p_seed, None);
        let (_, du, dv) = surf.eval_ders1(f_uv[0], f_uv[1]);
        let n_vec = du.cross(dv);
        let n_len = (n_vec.x * n_vec.x + n_vec.y * n_vec.y + n_vec.z * n_vec.z).sqrt();
        if !n_len.is_finite() || n_len <= 0.0 {
            return false;
        }
        let n_hat = [n_vec.x / n_len, n_vec.y / n_len, n_vec.z / n_len];
        let signed_offset = |p: [f64; 3]| -> f64 {
            let uv = surf_uv(p, Some(f_uv));
            let q = surf.subs(uv[0], uv[1]);
            (p[0] - q.x) * n_hat[0] + (p[1] - q.y) * n_hat[1] + (p[2] - q.z) * n_hat[2]
        };
        let h_seed = signed_offset(p_seed);
        let h_at = signed_offset(curve.eval(t_at));
        let mut h_opp = signed_offset(curve.eval(t_opp));
        let h_prod = h_at * h_opp;
        if h_prod.is_nan() || h_prod >= 0.0 {
            return false;
        }
        let coord_mag = [at[0], at[1], at[2], seed_pt[0], seed_pt[1], seed_pt[2]]
            .into_iter()
            .fold(1.0_f64, |m, v| m.max(v.abs()));
        const ULP_MARGIN: f64 = 16.0; // H-3: dimensionless f64 coordinate-rounding margin
        const RESIDUAL_RATIO: f64 = 0.25; // H-3: dimensionless interior-root dominance ratio
        const WIDE_BRACKET_THRESHOLD: f64 = 8.0; // H-3: dimensionless near-floor bracket threshold
        let floor = ULP_MARGIN * f64::EPSILON * coord_mag;
        // When `t_at` lies at an authored edge end or `|h_opp|` sits near the
        // ULP floor (e.g. `v = 0.0 / 1.0` cylinder cap-wall corners), widen
        // `t_opp` away from `t_seed` while preserving sign separation.
        if (edge_end_t.is_some() || h_opp.abs() <= WIDE_BRACKET_THRESHOLD * floor)
            && h_at.abs().min(h_opp.abs()) <= WIDE_BRACKET_THRESHOLD * floor
        {
            for mult in [4.0_f64, 16.0_f64] {
                let t_wide = (t_seed + mult * dt).clamp(0.0, 1.0);
                let step_dir = (t_wide - t_seed) * dt;
                if step_dir.is_nan() || step_dir <= 0.0 {
                    continue;
                }
                let h_wide = signed_offset(curve.eval(t_wide));
                if h_at * h_wide < 0.0 && h_wide.abs() > h_opp.abs() {
                    h_opp = h_wide;
                }
            }
        }
        let bracket_min = h_at.abs().min(h_opp.abs());
        let residual_limit = if bracket_min > 2.0 * floor {
            (RESIDUAL_RATIO * bracket_min).max(floor)
        } else {
            RESIDUAL_RATIO * bracket_min
        };
        bracket_min > floor && h_seed.abs() < residual_limit
    };
    let member_on_at =
        |incidence: &super::incidence::Incidence, m: &SeedId, at: [f64; 3], exact: f64| -> bool {
            let own_m = super::incidence::EdgeKey::new(m.edge_leaf, m.edge_lo, m.edge_hi);
            let Some(curve) = incidence.edge(own_m) else {
                return false;
            };
            let edge_ok = if curve.is_straight() {
                curve.project(at).gap <= curve.exact().max(curve.agreement())
            } else {
                match curve.certified_on(at, exact) {
                    super::enclosure::Decision::On { .. } => true,
                    super::enclosure::Decision::Off { .. } => false,
                    super::enclosure::Decision::Unresolved { lower, upper } => {
                        let proj = curve.project(at);
                        lower <= exact && proj.gap.min(upper) <= 2.0 * exact + curve.agreement()
                    }
                }
            };
            if !edge_ok {
                return false;
            }
            let Some(region) = incidence.region((m.other_leaf, m.other_face)) else {
                return false;
            };
            let seed_hint = seed_own_models
                .and_then(|map| map.get(m))
                .or_else(|| models.get(m))
                .map(|&seed_pt| region.project(seed_pt, None).uv);
            let proj = region.project(at, None);
            let mut best_gap = proj.gap;
            let mut best_uv = proj.uv;
            let mut in_trim = proj.in_trim;
            if best_gap > 2.0 * exact {
                if let Some(hint_uv) = seed_hint {
                    let hinted = region.project(at, Some(hint_uv));
                    if hinted.gap < best_gap {
                        best_gap = hinted.gap;
                        best_uv = hinted.uv;
                        in_trim = hinted.in_trim;
                    }
                }
                if best_gap > 2.0 * exact {
                    let surf = region.surface();
                    let target = Point3::new(at[0], at[1], at[2]);
                    if let Some((u, v)) = surf.search_nearest_parameter(target, None, 50) {
                        let p = surf.subs(u, v);
                        let d = point_gap([p.x, p.y, p.z], at);
                        if d < best_gap {
                            best_gap = d;
                            best_uv = [u, v];
                            in_trim = region.uv_in_trim(best_uv);
                        }
                    }
                }
            }
            if region.plane().is_none() {
                let Some((decision, cert_in_trim)) = region.certified_on_surface(at, exact) else {
                    return false;
                };
                match decision {
                    super::enclosure::Decision::Off { .. } => return false,
                    super::enclosure::Decision::On { .. } => {
                        in_trim = in_trim || cert_in_trim;
                    }
                    super::enclosure::Decision::Unresolved { lower, upper } => {
                        if lower > exact || best_gap.min(upper) > 2.0 * exact {
                            return false;
                        }
                        in_trim = in_trim || cert_in_trim;
                    }
                }
            } else if best_gap > 2.0 * exact {
                return false;
            }
            if !in_trim {
                let corners = region.corners_uv();
                let n = corners.len();
                if n < 3 {
                    return false;
                }
                let mut best_d2 = f64::INFINITY;
                let mut bdry_uv = best_uv;
                let mut consider_seg = |a: [f64; 2], b: [f64; 2]| {
                    let ab = [b[0] - a[0], b[1] - a[1]];
                    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
                    let t = if len2 > 0.0 {
                        (((best_uv[0] - a[0]) * ab[0] + (best_uv[1] - a[1]) * ab[1]) / len2)
                            .clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let cand = [a[0] + t * ab[0], a[1] + t * ab[1]];
                    let d2 = (best_uv[0] - cand[0]).powi(2) + (best_uv[1] - cand[1]).powi(2);
                    if d2 < best_d2 {
                        best_d2 = d2;
                        bdry_uv = cand;
                    }
                };
                for pair in corners.windows(2) {
                    if let &[a, b] = pair {
                        consider_seg(a, b);
                    }
                }
                if let (Some(&last), Some(&first)) = (corners.last(), corners.first()) {
                    consider_seg(last, first);
                }
                let b_pt = region.surface().subs(bdry_uv[0], bdry_uv[1]);
                if point_gap([b_pt.x, b_pt.y, b_pt.z], at) > 2.0 * exact {
                    return false;
                }
            }
            true
        };
    let reason = |class: u64,
                  vertex: u64,
                  at: [f64; 3],
                  class_point: [f64; 3],
                  exact: f64|
     -> (bool, bool) {
        let (keys_of, seeds_of) = get_maps();
        let (Some(keys), Some(seeds)) = (keys_of.get(&vertex), seeds_of.get(&class)) else {
            return (false, true);
        };
        let mut matched_unresolved = false;
        let mut all_members_verified: Option<bool> = None;
        for s in seeds {
            // A wide seed class merging distinct geometric features must not
            // borrow a vertex construction reason from a distant member seed
            // whose own root lies > exact from the class representative, unless
            // every member of the class meets at `at` (tangential far_rot spread).
            if let Some(&own_pt) = seed_own_models.and_then(|map| map.get(s)) {
                let exact_self = super::incidence::exact_at(&[own_pt, class_point]);
                if point_gap(own_pt, class_point) > exact_self {
                    let all_ok = *all_members_verified.get_or_insert_with(|| {
                        incidence.is_some_and(|inc| {
                            seeds.iter().all(|m| member_on_at(inc, m, at, exact))
                        })
                    });
                    if !all_ok {
                        continue;
                    }
                }
            }
            let own = super::incidence::EdgeKey::new(s.edge_leaf, s.edge_lo, s.edge_hi);
            for &(leaf, v) in keys {
                if leaf == s.edge_leaf && (v == s.edge_lo || v == s.edge_hi) {
                    let Some(incidence) = incidence else {
                        return (true, false);
                    };
                    let (matched, certified) = vertex_on_other_face(incidence, s, at, exact);
                    if matched {
                        let end_t = if v == s.edge_lo { Some(0.0) } else { Some(1.0) };
                        if grazing_edge_root_separated(incidence, s, at, end_t) {
                            super::witness::event("identity", "seed_vertex_reason_off"); // @witness(identity.seed_vertex_reason_off)
                            continue;
                        }
                        if certified {
                            return (true, true);
                        }
                        matched_unresolved = true;
                    }
                } else if leaf == s.other_leaf && corner_of(leaf, s.other_face, v) {
                    let Some(incidence) = incidence else {
                        return (true, false);
                    };
                    let (matched, certified) = vertex_on_seed_edge(incidence, own, at, exact);
                    if matched {
                        if grazing_edge_root_separated(incidence, s, at, None) {
                            super::witness::event("identity", "seed_vertex_reason_off"); // @witness(identity.seed_vertex_reason_off)
                            continue;
                        }
                        if certified {
                            return (true, true);
                        }
                        matched_unresolved = true;
                    }
                }
            }
        }
        (matched_unresolved, !matched_unresolved)
    };
    let cell = super::incidence::same_point_cell(
        shared_points.iter().map(|(_, p)| p).chain(models.values()),
    );
    let cell_of = |p: [f64; 3]| p.map(|x| (x / cell).floor() as i64);
    let mut grid: BTreeMap<[i64; 3], Vec<(u64, [f64; 3])>> = BTreeMap::new();
    for (id, point) in shared_points {
        grid.entry(cell_of(point)).or_default().push((id, point));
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
        let band = super::incidence::band_at(point);
        let home = cell_of(point);
        let reach = (band / cell).ceil().max(1.0) as i64;
        let mut near: Vec<(u64, [f64; 3])> = Vec::new();
        for dx in -reach..=reach {
            for dy in -reach..=reach {
                for dz in -reach..=reach {
                    for &(vertex, q) in grid
                        .get(&[home[0] + dx, home[1] + dy, home[2] + dz])
                        .into_iter()
                        .flatten()
                    {
                        let gap = point_gap(point, q);
                        // A seed IS a shared vertex when its root lies at it (a root at its
                        // edge's end, or a foreign vertex on its edge); evaluation shows that as
                        // coincidence to rounding: ExactBand (1e-9 of scale, ArithmeticBound floor). // H-3: comment note
                        // Within the identity band but outside ExactBand it is a second point.
                        let exact = super::incidence::exact_at(&[point, q]);
                        let pair_band = super::incidence::band_between(point, q);
                        let (by_reason, reason_certified) = if gap <= pair_band && gap > exact {
                            reason(id, vertex, q, point, exact)
                        } else {
                            (false, true)
                        };
                        let is_vertex = gap <= exact || by_reason;
                        let certified = gap <= exact || (by_reason && reason_certified);
                        if gap <= 4.0 * pair_band && gap > exact {
                            super::dlog::record("identity", "seed_vertex")
                                .outcome(if is_vertex { "is_vertex" } else { "kept_apart" })
                                .id(id)
                                .id(vertex)
                                .gap(gap, "band", pair_band)
                                .point(q)
                                .text(|| {
                                    format!(
                                        "construction reason certified: {certified} (unresolved: {})",
                                        by_reason && !reason_certified
                                    )
                                })
                                .emit();
                        }
                        if is_vertex && !near.iter().any(|n| n.0 == vertex) {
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

/// [`authored_vertex_classes`] without the memo and the promotions.
pub(super) fn authored_vertex_classes_with(leaves: &[LeafSolid]) -> VertexClassMaps {
    let mut vertices: Vec<(usize, usize, [f64; 3])> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for (vertex, point) in leaf.boundary().vertices().iter().enumerate() {
            vertices.push((leaf_index, vertex, *point));
        }
    }
    let mut parent: Vec<usize> = (0..vertices.len()).collect();
    let mut members: Vec<Vec<usize>> = (0..vertices.len()).map(|i| vec![i]).collect();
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
    // Cells of the band: every exactly coincident pair is in adjacent cells.
    let cell = super::incidence::same_point_cell(vertices.iter().map(|v| &v.2));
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
                        let Some(&(other_leaf, _, q)) = vertices.get(other) else {
                            continue;
                        };
                        if other <= index
                            || other_leaf == *leaf
                            || !super::interact::leaves_interact(*leaf, other_leaf)
                        {
                            continue;
                        }
                        let gap = ((point[0] - q[0]).powi(2)
                            + (point[1] - q[1]).powi(2)
                            + (point[2] - q[2]).powi(2))
                        .sqrt();
                        // One vertex only on exact coincidence (1e-9 of
                        // scale): vertices that share a construction (a
                        // common station plane, a mirror) coincide to
                        // rounding.
                        if gap <= super::incidence::exact_at(&[*point, q]) {
                            let (mut left, mut right) =
                                (root(&mut parent, index), root(&mut parent, other));
                            if left != right {
                                // Pairwise proximity is not transitive. An
                                // accepted class must retain every authored
                                // leaf's distinct vertices and its full
                                // diameter must fit the rounding band.
                                let (Some(left_members), Some(right_members)) =
                                    (members.get(left), members.get(right))
                                else {
                                    continue;
                                };
                                let compatible = left_members.iter().all(|&a| {
                                    let Some(&(a_leaf, _, a_pt)) = vertices.get(a) else {
                                        return false;
                                    };
                                    right_members.iter().all(|&b| {
                                        let Some(&(b_leaf, _, b_pt)) = vertices.get(b) else {
                                            return false;
                                        };
                                        a_leaf != b_leaf
                                            && point_gap(a_pt, b_pt)
                                                <= super::incidence::exact_at(&[a_pt, b_pt])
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
                                if let Some(slot) = parent.get_mut(right) {
                                    *slot = left;
                                }
                                let moved = members
                                    .get_mut(right)
                                    .map(std::mem::take)
                                    .unwrap_or_default();
                                if let Some(slot) = members.get_mut(left) {
                                    slot.extend(moved);
                                }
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
    ordered.sort_by_key(|members| members.first().copied().unwrap_or(usize::MAX));
    let mut ids = BTreeMap::new();
    let mut points: BTreeMap<(usize, usize), [f64; 3]> = BTreeMap::new();
    let mut shared_ordinal = 0u64;
    for members in ordered {
        let Some(&first_idx) = members.first() else {
            continue;
        };
        let Some(&(first_leaf, first_vertex, position)) = vertices.get(first_idx) else {
            continue;
        };
        let leaves: std::collections::BTreeSet<usize> = members
            .iter()
            .filter_map(|&index| vertices.get(index).map(|v| v.0))
            .collect();
        let id = if leaves.len() > 1 {
            let id = VERTEX_CLASS_BASE | shared_ordinal;
            shared_ordinal += 1;
            id
        } else {
            ((first_leaf as u64) << 32) | first_vertex as u64
        };
        for &index in &members {
            let Some(&(leaf, vertex, _)) = vertices.get(index) else {
                continue;
            };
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
            let Some(&representative) = points.get(&key) else {
                continue;
            };
            // hypot preserves tiny nonzero displacements: squaring first
            // could underflow to zero and incorrectly report exact equality.
            let gap = (point[0] - representative[0])
                .hypot(point[1] - representative[1])
                .hypot(point[2] - representative[2]);
            if let Some(&id) = ids.get(&key) {
                let maximum = max_gap.entry(id).or_default();
                *maximum = maximum.max(gap);
            }
        }
    }
    for &eta in max_gap.values().filter(|&&eta| eta > 0.0) {
        super::witness::margin("identity.authored_vertex_snap", eta, SAME_POINT);
        // @margin(identity.authored_vertex_snap)
    }
    ids.iter()
        .filter_map(|(&key, id)| {
            let &eta = max_gap.get(id)?;
            let grade = if eta == 0.0 {
                P2Grade::Certified
            } else {
                P2Grade::Snapped { eta }
            };
            Some((key, grade))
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
    let mut places: FacePlaceMap = BTreeMap::new();
    let mut two_places: std::collections::BTreeSet<((usize, u32), u64)> =
        std::collections::BTreeSet::new();
    let mut copies: OriginFaceCopyMap = BTreeMap::new();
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
                if let Some(slot) = counts.minted.get_mut(kind) {
                    *slot += 1;
                }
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
        let mut per_face: FaceEdgePairSet = BTreeMap::new();
        for (face, ids) in list {
            let set = per_face.entry(*face).or_default();
            for pair in ids.windows(2) {
                if let &[a, b] = pair {
                    set.insert((a.min(b), a.max(b)));
                }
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

    fn box_leaf(leaf: u64, lo: [f64; 3], hi: [f64; 3]) -> Result<LeafSolid, &'static str> {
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

    /// Two boxes sharing one corner: that corner is one class in the shared
    /// namespace; every other vertex keeps its leaf-local id.
    #[test]
    fn coincident_corners_of_two_leaves_share_one_class() -> Result<(), &'static str> {
        let leaves = vec![
            box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])?,
            box_leaf(1, [1.0, 1.0, 1.0], [2.0, 2.0, 2.0])?,
        ];
        let ids = authored_vertex_identities(&leaves);
        let a = *ids.get(&(0, 6)).ok_or("missing (0, 6)")?; // (1, 1, 1)
        let b = *ids.get(&(1, 0)).ok_or("missing (1, 0)")?; // (1, 1, 1)
        assert_eq!(a, b);
        assert!(
            a >= VERTEX_CLASS_BASE,
            "the shared corner takes a shared id"
        );
        let c = *ids.get(&(0, 0)).ok_or("missing (0, 0)")?; // (0, 0, 0)
        let d = *ids.get(&(1, 7)).ok_or("missing (1, 7)")?; // (1, 2, 2)
        assert!(c < VERTEX_CLASS_BASE);
        assert!(d < VERTEX_CLASS_BASE);
        assert_ne!(c, d);
        assert_ne!(c, a);
        Ok(())
    }

    #[test]
    fn vertex_classes_bound_the_whole_snap_not_only_neighbour_gaps() -> Result<(), &'static str> {
        // Each neighbouring pair is within the rounding band; the ends of
        // the three-leaf chain are not. Transitive union must not move the
        // last vertex 1.5 * SAME_POINT to the first one's representative at
        // the origin, where the band is SAME_POINT. The band
        // is scale-relative, SAME_POINT * (1 + |x|): at |x| = 1 it is twice
        // that, and the whole 1.5 * SAME_POINT chain is one point there, so a
        // vertex's movement is bounded by the band AT that vertex.
        let band = SAME_POINT;
        let leaves = (0..3)
            .map(|i| {
                let x = i as f64 * 0.75 * band;
                box_leaf(i, [x, 0.0, 0.0], [1.0 + x, 1.0, 1.0])
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (ids, points) = authored_vertex_classes_with(&leaves);
        for (leaf, solid) in leaves.iter().enumerate() {
            for (vertex, p) in solid.boundary().vertices().iter().enumerate() {
                let q = *points.get(&(leaf, vertex)).ok_or("missing point")?;
                let gap =
                    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
                let local = SAME_POINT
                    * (1.0 + p.iter().chain(q.iter()).fold(0.0f64, |m, x| m.max(x.abs())));
                let vid = *ids.get(&(leaf, vertex)).ok_or("missing id")?;
                assert!(gap <= local, "class {vid:x} moves {gap}");
            }
        }
        let id0 = *ids.get(&(0, 0)).ok_or("missing (0, 0)")?;
        let id1 = *ids.get(&(1, 0)).ok_or("missing (1, 0)")?;
        let id2 = *ids.get(&(2, 0)).ok_or("missing (2, 0)")?;
        assert_ne!(id0, id2);
        let grades = authored_vertex_grades(&leaves, &ids, &points);
        // Vertices of different leaves are one vertex only when they coincide
        // exactly (1e-9 of scale). 0.75 * SAME_POINT apart is within the band
        // but not exact: two vertices, each Certified as itself.
        assert_ne!(id0, id1);
        assert_eq!(
            *grades.get(&(0, 0)).ok_or("missing grade (0, 0)")?,
            P2Grade::Certified
        );
        assert_eq!(
            *grades.get(&(1, 0)).ok_or("missing grade (1, 0)")?,
            P2Grade::Certified
        );
        assert_eq!(
            *grades.get(&(2, 0)).ok_or("missing grade (2, 0)")?,
            P2Grade::Certified
        );
        assert_eq!(
            (ids, points),
            authored_vertex_classes_with(&leaves),
            "class partition and representative are deterministic"
        );
        Ok(())
    }

    #[test]
    fn cross_leaf_vertex_classes_never_collapse_an_authored_edge() -> Result<(), &'static str> {
        // The other leaf's corner is close to BOTH ends of a short edge.
        // Pairwise cross-leaf checks alone would collapse the first leaf.
        let leaves = vec![
            box_leaf(0, [0.0; 3], [0.75 * SAME_POINT, 1.0, 1.0])?,
            box_leaf(1, [0.375 * SAME_POINT, 0.0, 0.0], [1.0; 3])?,
        ];
        let ids = authored_vertex_identities(&leaves);
        for (leaf, solid) in leaves.iter().enumerate() {
            let unique: std::collections::BTreeSet<_> = (0..solid.boundary().vertices().len())
                .map(|vertex| ids.get(&(leaf, vertex)).copied().ok_or("missing vertex id"))
                .collect::<Result<_, _>>()?;
            assert_eq!(unique.len(), solid.boundary().vertices().len());
        }
        Ok(())
    }

    #[test]
    fn a_nonzero_vertex_snap_is_never_graded_as_exact() -> Result<(), &'static str> {
        const TINY_SNAP: f64 = 1.0e-200; // H-3: test fixture subnormal vertex snap
        let leaves = vec![
            box_leaf(0, [0.0; 3], [1.0; 3])?,
            box_leaf(1, [TINY_SNAP, 0.0, 0.0], [1.0; 3])?,
        ];
        let (ids, points) = authored_vertex_classes_with(&leaves);
        let grades = authored_vertex_grades(&leaves, &ids, &points);
        let g00 = grades.get(&(0, 0)).ok_or("missing grade (0, 0)")?;
        let g10 = grades.get(&(1, 0)).ok_or("missing grade (1, 0)")?;
        assert_eq!(*g00, P2Grade::Snapped { eta: TINY_SNAP });
        assert_eq!(g10, g00);
        Ok(())
    }

    #[test]
    fn a_seed_within_the_band_of_a_far_out_vertex_takes_its_name() -> Result<(), &'static str> {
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
        let renames = seed_vertex_renames(&[], &ids, &models, &vertex_ids, &vertex_points, None);
        // 3.45e-3 away is a second point, not the vertex
        assert!(renames.is_empty());
        // a seed at the vertex to rounding IS the vertex
        let at = [vertex[0] + 1.0e-12, vertex[1], vertex[2]];
        let models = BTreeMap::from([(seed, at)]);
        let renames = seed_vertex_renames(&[], &ids, &models, &vertex_ids, &vertex_points, None);
        assert_eq!(renames.len(), 1);
        let first_rename = renames.first().ok_or("missing exact vertex rename")?;
        assert_eq!(first_rename.1 .0, 0x7600_0001_0000_00a6);
        // within the band with a construction reason (the vertex ends the
        // seed's own edge): the seed IS the vertex
        let own = SeedId {
            edge_leaf: 1,
            edge_lo: 0,
            edge_hi: 7,
            other_leaf: 0,
            other_face: 0,
            root: 0,
        };
        let ids = BTreeMap::from([(own, 0x4000_0000_0000_008d_u64)]);
        let models = BTreeMap::from([(own, model)]);
        let renames = seed_vertex_renames(&[], &ids, &models, &vertex_ids, &vertex_points, None);
        assert_eq!(
            renames.len(),
            1,
            "a root at its own edge's end is that vertex"
        );
        Ok(())
    }

    #[test]
    fn grazing_coaxial_equals_boundary_seed_with_slack_stays_distinct() -> Result<(), &'static str>
    {
        use super::super::float_trace::SeedId;
        use super::super::nary::{CarrierClass, LeafBoundary, LeafFaceInput, RationalNet};

        let quarter_cyl_leaf = |leaf_id: u64, cx: f64| -> Result<LeafSolid, &'static str> {
            let r = 5.0_f64;
            let z0 = -8.0_f64;
            let z1 = 8.0_f64;
            let verts = vec![
                [cx + r, 0.0, z0],
                [cx, r, z0],
                [cx - r, 0.0, z0],
                [cx, -r, z0],
                [cx + r, 0.0, z1],
                [cx, r, z1],
                [cx - r, 0.0, z1],
                [cx, -r, z1],
            ];
            let mid_xy = [[r, r], [-r, r], [-r, -r], [r, -r]];
            let w_mid = std::f64::consts::FRAC_1_SQRT_2;
            let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let kv = vec![0.0, 0.0, 1.0, 1.0];
            let mut faces = Vec::with_capacity(6);
            for (k, &[mid_x, mid_y]) in mid_xy.iter().enumerate() {
                let a = k;
                let b = (k + 1) % 4;
                let c = b + 4;
                let d = a + 4;
                let mx = cx + mid_x;
                let my = mid_y;
                let net = RationalNet::from_parts(
                    2,
                    1,
                    ku.clone(),
                    kv.clone(),
                    vec![
                        *verts.get(a).ok_or("missing vertex a")?,
                        [mx, my, z0],
                        *verts.get(b).ok_or("missing vertex b")?,
                        *verts.get(d).ok_or("missing vertex d")?,
                        [mx, my, z1],
                        *verts.get(c).ok_or("missing vertex c")?,
                    ],
                    vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
                    vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                )
                .ok_or("quarter cylinder rational net failed")?;
                faces.push(LeafFaceInput {
                    loop_: vec![a, b, c, d],
                    carriers: vec![
                        CarrierClass::Circle,
                        CarrierClass::Line,
                        CarrierClass::Circle,
                        CarrierClass::Line,
                    ],
                    holes: Vec::new(),
                    hole_carriers: Vec::new(),
                    net: Some(net),
                    outer_uv: Vec::new(),
                    hole_uvs: Vec::new(),
                    carrier_id: None,
                    span_uv_domain: None,
                });
            }
            faces.push(LeafFaceInput {
                loop_: vec![0, 3, 2, 1],
                carriers: vec![CarrierClass::Circle; 4],
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
            faces.push(LeafFaceInput {
                loop_: vec![4, 5, 6, 7],
                carriers: vec![CarrierClass::Circle; 4],
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
            let boundary =
                LeafBoundary::from_face_inputs(verts, faces).ok_or("cyl boundary failed")?;
            Ok(LeafSolid::from_boundary(leaf_id, boundary))
        };

        let shift = 1.0e-6_f64; // H-3: test fixture radial shift matching coaxial_equal
        let leaves = vec![quarter_cyl_leaf(0, 0.0)?, quarter_cyl_leaf(1, shift)?];
        let incidence = super::super::incidence::Incidence::build(&leaves);

        let sx = 5.035e-7_f64; // H-3: solver seed slack near half-micrometre grazing intersection
        let sy = (25.0_f64 - sx * sx).sqrt();
        let seed_pt = [sx, sy, -8.0];
        let eps_x = 3.06e-16_f64; // H-3: float cos(pi/2) x-offset at 90-degree cylinder station
        let v0_id = 0x7600_0000_0000_0010_u64;
        let v1_id = 0x7600_0001_0000_0010_u64;
        let vertex_ids = BTreeMap::from([((0usize, 1usize), v0_id), ((1usize, 1usize), v1_id)]);
        let vertex_points = BTreeMap::from([
            ((0usize, 1usize), [eps_x, 5.0, -8.0]),
            ((1usize, 1usize), [shift + eps_x, 5.0, -8.0]),
        ]);
        for seed in [
            SeedId {
                edge_leaf: 0,
                edge_lo: 0,
                edge_hi: 1,
                other_leaf: 1,
                other_face: 0,
                root: 0,
            },
            SeedId {
                edge_leaf: 0,
                edge_lo: 0,
                edge_hi: 1,
                other_leaf: 1,
                other_face: 1,
                root: 0,
            },
            SeedId {
                edge_leaf: 1,
                edge_lo: 1,
                edge_hi: 2,
                other_leaf: 0,
                other_face: 0,
                root: 0,
            },
        ] {
            let ids = BTreeMap::from([(seed, 0x4000_0000_0000_0028_u64)]);
            let models = BTreeMap::from([(seed, seed_pt)]);
            let renames = seed_vertex_renames(
                &leaves,
                &ids,
                &models,
                &vertex_ids,
                &vertex_points,
                Some(&incidence),
            );
            assert!(
                renames.is_empty(),
                "grazing equals-boundary seed {seed:?} at {seed_pt:?} must stay distinct: {renames:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn spread_seed_class_with_distant_corner_member_does_not_steal_distinct_root(
    ) -> Result<(), &'static str> {
        use super::super::float_trace::SeedId;
        use super::super::nary::{CarrierClass, LeafBoundary, LeafFaceInput, RationalNet};

        let quarter_cyl_leaf = |leaf_id: u64,
                                cx: f64,
                                cy: f64,
                                r: f64,
                                z0: f64,
                                z1: f64|
         -> Result<LeafSolid, &'static str> {
            let verts = vec![
                [cx + r, cy, z0],
                [cx, cy + r, z0],
                [cx - r, cy, z0],
                [cx, cy - r, z0],
                [cx + r, cy, z1],
                [cx, cy + r, z1],
                [cx - r, cy, z1],
                [cx, cy - r, z1],
            ];
            let mid_xy = [[r, r], [-r, r], [-r, -r], [r, -r]];
            let w_mid = std::f64::consts::FRAC_1_SQRT_2;
            let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let kv = vec![0.0, 0.0, 1.0, 1.0];
            let mut faces = Vec::with_capacity(6);
            for (k, &[mid_x, mid_y]) in mid_xy.iter().enumerate() {
                let a = k;
                let b = (k + 1) % 4;
                let c = b + 4;
                let d = a + 4;
                let mx = cx + mid_x;
                let my = cy + mid_y;
                let net = RationalNet::from_parts(
                    2,
                    1,
                    ku.clone(),
                    kv.clone(),
                    vec![
                        *verts.get(a).ok_or("missing vertex a")?,
                        [mx, my, z0],
                        *verts.get(b).ok_or("missing vertex b")?,
                        *verts.get(d).ok_or("missing vertex d")?,
                        [mx, my, z1],
                        *verts.get(c).ok_or("missing vertex c")?,
                    ],
                    vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
                    vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                )
                .ok_or("quarter cylinder rational net failed")?;
                faces.push(LeafFaceInput {
                    loop_: vec![a, b, c, d],
                    carriers: vec![
                        CarrierClass::Circle,
                        CarrierClass::Line,
                        CarrierClass::Circle,
                        CarrierClass::Line,
                    ],
                    holes: Vec::new(),
                    hole_carriers: Vec::new(),
                    net: Some(net),
                    outer_uv: Vec::new(),
                    hole_uvs: Vec::new(),
                    carrier_id: None,
                    span_uv_domain: None,
                });
            }
            faces.push(LeafFaceInput {
                loop_: vec![0, 3, 2, 1],
                carriers: vec![CarrierClass::Circle; 4],
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
            faces.push(LeafFaceInput {
                loop_: vec![4, 5, 6, 7],
                carriers: vec![CarrierClass::Circle; 4],
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
            let boundary =
                LeafBoundary::from_face_inputs(verts, faces).ok_or("cyl boundary failed")?;
            Ok(LeafSolid::from_boundary(leaf_id, boundary))
        };

        // 1. Coaxial equals: seed 0x28 merges rim-wall crossing at x=5.035e-7 with // H-3
        //    vertical edge 0:1-5 x cap 1:4 at [0, 5, -8]; class rep must stay apart.
        let shift = 1.0e-6_f64; // H-3: test fixture radial shift matching coaxial_equal
        let coax_leaves = vec![
            quarter_cyl_leaf(0, 0.0, 0.0, 5.0, -8.0, 8.0)?,
            quarter_cyl_leaf(1, shift, 0.0, 5.0, -8.0, 8.0)?,
        ];
        let coax_inc = super::super::incidence::Incidence::build(&coax_leaves);
        let sx = 5.035e-7_f64; // H-3: half-micrometre grazing intersection coordinate
        let sy = (25.0_f64 - sx * sx).sqrt();
        let coax_rep = [sx, sy, -8.0];
        let coax_v_pt = [0.0, 5.0, -8.0];
        let coax_v_id = 0x7600_0000_0000_0010_u64;
        let coax_s_rim = SeedId {
            edge_leaf: 0,
            edge_lo: 0,
            edge_hi: 1,
            other_leaf: 1,
            other_face: 0,
            root: 0,
        };
        let coax_s_vert = SeedId {
            edge_leaf: 0,
            edge_lo: 1,
            edge_hi: 5,
            other_leaf: 1,
            other_face: 4,
            root: 0,
        };
        let coax_class = 0x4000_0000_0000_0028_u64;
        let coax_ids = BTreeMap::from([(coax_s_rim, coax_class), (coax_s_vert, coax_class)]);
        let coax_models = BTreeMap::from([(coax_s_rim, coax_rep), (coax_s_vert, coax_rep)]);
        let coax_own = BTreeMap::from([(coax_s_rim, coax_rep), (coax_s_vert, coax_v_pt)]);
        let coax_v_ids = BTreeMap::from([((0usize, 1usize), coax_v_id)]);
        let coax_v_pts = BTreeMap::from([((0usize, 1usize), coax_v_pt)]);
        let coax_renames = seed_vertex_renames_with_own_models(
            &coax_leaves,
            &coax_ids,
            &coax_models,
            Some(&coax_own),
            &coax_v_ids,
            &coax_v_pts,
            Some(&coax_inc),
        );
        assert!(
            coax_renames.is_empty(),
            "spread class must not hijack coaxial grazing root onto L0 vertex: {coax_renames:?}"
        );

        // 2. Corner-tangent equals: box [-5,5]^3 + cylinder corner one micrometre inside
        //    merges rim-wall crossing on x=5 with cylinder meridian-cap seed at V_cyl.
        let box_corners2 = vec![
            [-5.0, -5.0, -5.0],
            [5.0, -5.0, -5.0],
            [5.0, 5.0, -5.0],
            [-5.0, 5.0, -5.0],
            [-5.0, -5.0, 5.0],
            [5.0, -5.0, 5.0],
            [5.0, 5.0, 5.0],
            [-5.0, 5.0, 5.0],
        ];
        let box_quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let box_boundary2 = LeafBoundary::from_parts(
            box_corners2,
            box_quads
                .iter()
                .map(|q| (q.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .ok_or("box2 failed")?;
        let r = 3.0_f64;
        let delta = 1.0e-6_f64; // H-3: test fixture radial offset matching corner_tangent
        let c = 5.0 + (r - delta) * std::f64::consts::FRAC_1_SQRT_2;
        let off = delta * std::f64::consts::FRAC_1_SQRT_2;
        let ct_v_pt = [5.0 - off, 5.0 - off, -5.0];
        let ct_rep = [5.0, 5.0 - 2.0 * off, -5.0];
        let ct_v_id = 0x7600_0001_0000_0003_u64;
        let mer_x = c - r * std::f64::consts::FRAC_1_SQRT_2;
        let cyl_225_verts = vec![
            [c, c - r, -5.0],
            [c + r, c, -5.0],
            [c, c + r, -5.0],
            [mer_x, mer_x, -5.0],
            [c, c - r, 5.0],
            [c + r, c, 5.0],
            [c, c + r, 5.0],
            [mer_x, mer_x, 5.0],
        ];
        let cyl_225_faces = vec![
            (vec![0, 3, 2, 1], vec![CarrierClass::Circle; 4]),
            (vec![4, 5, 6, 7], vec![CarrierClass::Circle; 4]),
            (
                vec![2, 3, 7, 6],
                vec![
                    CarrierClass::Circle,
                    CarrierClass::Line,
                    CarrierClass::Circle,
                    CarrierClass::Line,
                ],
            ),
            (
                vec![3, 0, 4, 7],
                vec![
                    CarrierClass::Circle,
                    CarrierClass::Line,
                    CarrierClass::Circle,
                    CarrierClass::Line,
                ],
            ),
            (
                vec![0, 1, 5, 4],
                vec![
                    CarrierClass::Circle,
                    CarrierClass::Line,
                    CarrierClass::Circle,
                    CarrierClass::Line,
                ],
            ),
            (
                vec![1, 2, 6, 5],
                vec![
                    CarrierClass::Circle,
                    CarrierClass::Line,
                    CarrierClass::Circle,
                    CarrierClass::Line,
                ],
            ),
        ];
        let cyl_225_boundary =
            LeafBoundary::from_parts(cyl_225_verts, cyl_225_faces).ok_or("cyl225 failed")?;
        let ct2_leaves = vec![
            LeafSolid::from_boundary(0, box_boundary2),
            LeafSolid::from_boundary(1, cyl_225_boundary),
        ];
        let ct2_inc = super::super::incidence::Incidence::build(&ct2_leaves);
        let ct_s_rim = SeedId {
            edge_leaf: 1,
            edge_lo: 0,
            edge_hi: 3,
            other_leaf: 0,
            other_face: 3,
            root: 0,
        };
        let ct_s_mer = SeedId {
            edge_leaf: 1,
            edge_lo: 3,
            edge_hi: 7,
            other_leaf: 0,
            other_face: 0,
            root: 0,
        };
        let ct_class = 0x4000_0000_0000_0002_u64;
        let ct_ids = BTreeMap::from([(ct_s_rim, ct_class), (ct_s_mer, ct_class)]);
        let ct_models = BTreeMap::from([(ct_s_rim, ct_rep), (ct_s_mer, ct_rep)]);
        let ct_own = BTreeMap::from([(ct_s_rim, ct_rep), (ct_s_mer, ct_v_pt)]);
        let ct_v_ids = BTreeMap::from([((1usize, 3usize), ct_v_id)]);
        let ct_v_pts = BTreeMap::from([((1usize, 3usize), ct_v_pt)]);
        let ct_renames = seed_vertex_renames_with_own_models(
            &ct2_leaves,
            &ct_ids,
            &ct_models,
            Some(&ct_own),
            &ct_v_ids,
            &ct_v_pts,
            Some(&ct2_inc),
        );
        assert!(
            ct_renames.is_empty(),
            "spread class must not collapse corner-tangent box-x root onto V_cyl: {ct_renames:?}"
        );
        let _ = ct_v_pt;
        Ok(())
    }

    #[test]
    fn tangential_far_rot_seed_class_at_common_vertex_keeps_vertex_rename(
    ) -> Result<(), &'static str> {
        use super::super::float_trace::SeedId;
        use super::super::nary::{CarrierClass, LeafBoundary, LeafFaceInput, RationalNet};

        let inv = 1.0 / 14.0_f64.sqrt();
        let (kx, ky, kz) = (1.0 * inv, 2.0 * inv, 3.0 * inv);
        let (s, c) = 0.7371_f64.sin_cos();
        let omc = 1.0 - c;
        let rot = [
            [
                c + kx * kx * omc,
                kx * ky * omc - kz * s,
                kx * kz * omc + ky * s,
            ],
            [
                ky * kx * omc + kz * s,
                c + ky * ky * omc,
                ky * kz * omc - kx * s,
            ],
            [
                kz * kx * omc - ky * s,
                kz * ky * omc + kx * s,
                c + kz * kz * omc,
            ],
        ];
        let far_shift = [1234.5678_f64, -2345.6789_f64, 3456.7891_f64];
        let xform = |p: [f64; 3]| -> [f64; 3] {
            [
                rot[0][0] * p[0] + rot[0][1] * p[1] + rot[0][2] * p[2] + far_shift[0],
                rot[1][0] * p[0] + rot[1][1] * p[1] + rot[1][2] * p[2] + far_shift[1],
                rot[2][0] * p[0] + rot[2][1] * p[1] + rot[2][2] * p[2] + far_shift[2],
            ]
        };

        let build_cyl = |leaf_id: u64,
                         r: f64,
                         s0: f64,
                         s1: f64,
                         y_axis: bool|
         -> Result<LeafSolid, &'static str> {
            let local = |x: f64, y: f64, s_coord: f64| -> [f64; 3] {
                if y_axis {
                    xform([x, s_coord, -y])
                } else {
                    xform([x, y, s_coord])
                }
            };
            let verts = vec![
                local(r, 0.0, s0),
                local(0.0, r, s0),
                local(-r, 0.0, s0),
                local(0.0, -r, s0),
                local(r, 0.0, s1),
                local(0.0, r, s1),
                local(-r, 0.0, s1),
                local(0.0, -r, s1),
            ];
            let mid_xy = [[r, r], [-r, r], [-r, -r], [r, -r]];
            let w_mid = std::f64::consts::FRAC_1_SQRT_2;
            let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let kv = vec![0.0, 0.0, 1.0, 1.0];
            let mut faces = Vec::with_capacity(6);
            for (k, &[mx, my]) in mid_xy.iter().enumerate() {
                let a = k;
                let b = (k + 1) % 4;
                let c_idx = b + 4;
                let d = a + 4;
                let net = RationalNet::from_parts(
                    2,
                    1,
                    ku.clone(),
                    kv.clone(),
                    vec![
                        *verts.get(a).ok_or("missing vertex a")?,
                        local(mx, my, s0),
                        *verts.get(b).ok_or("missing vertex b")?,
                        *verts.get(d).ok_or("missing vertex d")?,
                        local(mx, my, s1),
                        *verts.get(c_idx).ok_or("missing vertex c")?,
                    ],
                    vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
                    vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                )
                .ok_or("quarter cylinder rational net failed")?;
                faces.push(LeafFaceInput {
                    loop_: vec![a, b, c_idx, d],
                    carriers: vec![
                        CarrierClass::Circle,
                        CarrierClass::Line,
                        CarrierClass::Circle,
                        CarrierClass::Line,
                    ],
                    holes: Vec::new(),
                    hole_carriers: Vec::new(),
                    net: Some(net),
                    outer_uv: Vec::new(),
                    hole_uvs: Vec::new(),
                    carrier_id: None,
                    span_uv_domain: None,
                });
            }
            faces.push(LeafFaceInput {
                loop_: vec![0, 3, 2, 1],
                carriers: vec![CarrierClass::Circle; 4],
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
            faces.push(LeafFaceInput {
                loop_: vec![4, 5, 6, 7],
                carriers: vec![CarrierClass::Circle; 4],
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
            let boundary =
                LeafBoundary::from_face_inputs(verts, faces).ok_or("cyl boundary failed")?;
            Ok(LeafSolid::from_boundary(leaf_id, boundary))
        };

        let leaves = vec![
            build_cyl(0, 5.0, -10.0, 10.0, false)?,
            build_cyl(1, 5.0, 0.0, 12.0, true)?,
        ];
        let incidence = super::super::incidence::Incidence::build(&leaves);
        let v_pt = xform([5.0, 0.0, 0.0]);
        let dz = 1.298e-6_f64; // H-3: test fixture far_rot tangential grazing drift matching ang90.tee_equal
        let rep = xform([5.0, 0.0, dz]);
        let v_id = 0x7600_0001_0000_0000_u64;
        let s_grazing = SeedId {
            edge_leaf: 0,
            edge_lo: 0,
            edge_hi: 4,
            other_leaf: 1,
            other_face: 0,
            root: 0,
        };
        let s_exact = SeedId {
            edge_leaf: 0,
            edge_lo: 0,
            edge_hi: 4,
            other_leaf: 1,
            other_face: 4,
            root: 0,
        };
        let seed_class = 0x4000_0000_0000_0006_u64;
        let ids = BTreeMap::from([(s_grazing, seed_class), (s_exact, seed_class)]);
        let models = BTreeMap::from([(s_grazing, rep), (s_exact, rep)]);
        let own = BTreeMap::from([(s_grazing, rep), (s_exact, v_pt)]);
        let v_ids = BTreeMap::from([((1usize, 0usize), v_id)]);
        let v_pts = BTreeMap::from([((1usize, 0usize), v_pt)]);
        let renames = seed_vertex_renames_with_own_models(
            &leaves,
            &ids,
            &models,
            Some(&own),
            &v_ids,
            &v_pts,
            Some(&incidence),
        );
        assert_eq!(renames.len(), 1);
        let rename = renames.first().ok_or("missing rename")?;
        assert_eq!(rename.0, seed_class);
        assert_eq!(rename.1 .0, v_id);
        Ok(())
    }
}
