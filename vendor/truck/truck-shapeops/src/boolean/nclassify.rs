#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R4-classify: the graph classification of the arrangement 2-cells
//! (`realize.yaml`, T3).
//!
//! Every leaf's fragments form a graph whose edges are the undirected 1-cells
//! shared by exactly two of that leaf's fragments. An authored 1-cell keeps
//! the side signature; an intersection-arc 1-cell flips exactly the partner
//! leaf's bit. Each connected component is seeded once from a certified
//! enclosure test (a fragment whose own face enclosure is disjoint from the
//! other leaf's enclosure lies outside it), and the labels propagate along the
//! graph. A component with no such fragment takes the graded three-axis point seed (FloatDecided) and only refuses when that cannot agree.
//!
//! The classification obeys T3's invariants, checked during propagation:
//!
//! * `σ⁺ = σ⁻ △ I(F)` for every fragment (the composition signature), and
//! * adjacent fragments of one leaf classify identically, so every cycle in
//!   the adjacency graph has zero net flip per bit (cycle parity zero).
//!
//! RZ-40 de-branching: the classifier consumes only the carrier-agnostic
//! `Fragments`/`LeafSolid` seam values. The carrier is consulted only through
//! [`super::nary::eval_fragment_face`], and the body never matches on a surface
//! kind: a spline trace and an analytic trace take the same classification
//! path.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};

use truck_base::cgmath64::Point3;
use truck_geometry::prelude::{ParametricSurface, SearchNearestParameter};

use super::boolfn::Signature;
use super::nary::{
    eval_fragment_face, CellSegmentSource, FragmentGeometry, Fragments, LeafBoundary, LeafSolid,
};
use super::seed_float::{self, boundary_extent};
use super::select::{FragmentSignature, Signatures};
use super::trace1_partner::{
    merge_partners, partnerless_trace_refusal, push_bidirectional, trace_flip,
};

/// One point in the part-local frame.
type Point = [f64; 3];

/// The dimensionless ray direction (the same fixed non-axis direction R1 uses
/// so axis-aligned authored solids do not produce grazing hits).
const RAY_DIRECTION: Point = [1.0, 0.000_976_562_5, 0.000_244_140_625];

/// Dimensionless barycentric/plane slack for "the seed is on the boundary".
const BOUNDARY_SLACK: f64 = 1.0e-9;

/// Dimensionless ray/edge determinant floor.
const RAY_DETERMINANT_FLOOR: f64 = 1.0e-12;

/// The relative boundary-proximity band (H-3: dimensionless times the leaf's
/// own extent, never an absolute length interned in a tolerance table).
const BOUNDARY_BAND: f64 = 1.0e-9;

/// One side signature per arrangement 2-cell (T3).
///
/// Seeds every fragment from single-leaf membership over its recorded sub-loop,
/// proves the composition signature and the adjacency cycle parity, and returns
/// the `Signatures` view R5 consumes unchanged.
// @theorem T3
pub fn nary_classify(fragments: &Fragments, leaves: &[LeafSolid]) -> Result<Signatures, Cause> {
    // The authored-cell on-surface test against the exact face surfaces is
    // costly (~10x on large members); it runs only when the facet test's
    // classification refuses (a curved host face is its corner quad to the
    // facets, so an edge lying on it was missed: hypercar glazing/body).
    let first = nary_classify_with(fragments, leaves, false);
    if first.is_err() && std::env::var_os("LOOK_NO_EXACT_ON_SURFACE").is_none() {
        crate::boolean::witness::event("r4", "exact_on_surface_retry"); // @witness(r4.exact_on_surface_retry)
        return nary_classify_with(fragments, leaves, true);
    }
    first
}

fn nary_classify_with(
    fragments: &Fragments,
    leaves: &[LeafSolid],
    exact_on_surface: bool,
) -> Result<Signatures, Cause> {
    let leaf_count = leaves.len();
    let mut owners: Vec<usize> = Vec::with_capacity(fragments.len());
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            return Err(seed_uncertified(
                index,
                "the fragment carries no R3 geometry to seed",
            ));
        };
        let owner = geometry.provenance().leaf();
        if leaves.get(owner).is_none() {
            return Err(seed_uncertified(
                index,
                "the fragment provenance names a leaf outside the input",
            ));
        }
        let incident = incident_signature(leaf_count, owner);
        if !same_signature(fragment.incident(), &incident) {
            return Err(parity(
                index,
                index,
                "the fragment's incident indicator disagrees with its provenance",
            ));
        }
        owners.push(owner);
    }

    let (adjacency, authored_edges, trace_edges, unpaired_cells) = fragment_graph(fragments);
    // A trace cell without a single partner but with a partner SET (the
    // `also` mask: coincident copies against further leaves merged into it)
    // is not partnerless: crossing it flips every leaf of the set (T3 below
    // reads `also_flips`). Hypercar body: the end-station rim curve lies on
    // leaves 0 and 1 (coplanar caps) and is traced on leaf 14 against both.
    let also_cells: BTreeSet<(u64, u64)> =
        if std::env::var_os("LOOK_NO_PARTNER_SET_CHECK").is_some() {
            BTreeSet::new()
        } else {
            fragments
                .fragments()
                .iter()
                .filter_map(|fragment| fragment.geometry())
                .flat_map(|geometry| {
                    geometry
                        .edges()
                        .into_iter()
                        .zip(
                            geometry
                                .edge_also()
                                .iter()
                                .copied()
                                .chain(std::iter::repeat(0)),
                        )
                        .filter(|(_, mask)| *mask != 0)
                        .map(|((a, b), _)| (a.min(b), a.max(b)))
                        .collect::<Vec<_>>()
                })
                .collect()
        };
    // Two sides of one trace cell naming different partners (two coincident
    // traces against leaves that share a surface there, merged into one
    // cell): crossing it crosses both, a partner set (audit 2026-11-22 #5;
    // hypercar glazing 2:354, partners 3 and 4). `merge_partners` keeps
    // `None` for the single partner; the set is carried as `also`.
    let disagreeing: BTreeMap<(usize, u64, u64), u128> =
        if std::env::var_os("LOOK_NO_PARTNER_DISAGREE_SET").is_some() {
            BTreeMap::new()
        } else {
            let mut seen: BTreeMap<(usize, u64, u64), BTreeSet<usize>> = BTreeMap::new();
            for fragment in fragments.fragments() {
                let Some(geometry) = fragment.geometry() else {
                    continue;
                };
                let owner = geometry.provenance().leaf();
                for ((a, b), partner) in geometry
                    .edges()
                    .into_iter()
                    .zip(geometry.edge_partners().iter().copied())
                {
                    if let Some(partner) = partner {
                        seen.entry((owner, a.min(b), a.max(b)))
                            .or_default()
                            .insert(partner);
                    }
                }
            }
            seen.into_iter()
                .filter(|(_, partners)| partners.len() > 1)
                .map(|(key, partners)| {
                    let mask = partners
                        .iter()
                        .filter(|p| **p < 128)
                        .fold(0u128, |m, p| m | (1u128 << p));
                    (key, mask)
                })
                .collect()
        };
    let also_cells: BTreeSet<(u64, u64)> = also_cells
        .into_iter()
        .chain(disagreeing.keys().map(|&(_, a, b)| (a, b)))
        .collect();
    let checked: Vec<Vec<GraphEdge>> = adjacency
        .iter()
        .map(|edges| {
            edges
                .iter()
                .copied()
                .filter(|&(_, kind, cell, partner)| {
                    !(kind == EdgeKind::Trace
                        && partner.is_none()
                        && also_cells.contains(&(cell.0.min(cell.1), cell.0.max(cell.1))))
                })
                .collect()
        })
        .collect();
    if leaf_count > 2 {
        if let Some((fragment, detail)) = partnerless_trace_refusal(&checked) {
            // LOOK_PARTNERLESS_TRACE (diagnostic): the fragment, its face and
            // every boundary 1-cell with its source and partner.
            if super::diag::on("LOOK_PARTNERLESS_TRACE") {
                let wanted = detail
                    .split("first_cell=(")
                    .nth(1)
                    .and_then(|tail| tail.split(')').next())
                    .map(|pair| {
                        pair.split(", ")
                            .filter_map(|x| x.trim().parse::<u64>().ok())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if wanted.len() == 2 {
                    for (index, frag) in fragments.fragments().iter().enumerate() {
                        let Some(geometry) = frag.geometry() else {
                            continue;
                        };
                        for (k, (a, b)) in geometry.edges().iter().enumerate() {
                            let (lo, hi) = ((*a).min(*b), (*a).max(*b));
                            if lo == wanted[0].min(wanted[1]) && hi == wanted[0].max(wanted[1]) {
                                eprintln!(
                                    "PARTNERCELL fragment={index} face={}:{} source={:?} partner={:?} loop_edges={}",
                                    geometry.provenance().leaf(),
                                    geometry.provenance().face(),
                                    geometry.edge_sources().get(k),
                                    geometry.edge_partners().get(k),
                                    geometry.edges().len()
                                );
                            }
                        }
                    }
                }
                if let Some(geometry) = fragments
                    .fragments()
                    .get(fragment)
                    .and_then(|f| f.geometry())
                {
                    let edges = geometry.edges();
                    eprintln!(
                        "PARTNERLESS fragment={fragment} face={}:{} edges={}",
                        geometry.provenance().leaf(),
                        geometry.provenance().face(),
                        edges.len()
                    );
                    for (index, (a, b)) in edges.iter().enumerate() {
                        eprintln!(
                            "PARTNERLESS   {a:#x}->{b:#x} source={:?} partner={:?}",
                            geometry.edge_sources().get(index),
                            geometry.edge_partners().get(index)
                        );
                    }
                }
            }
            return Err(seed_uncertified(fragment, &detail));
        }
    }

    let enclosures: Vec<Option<[[f64; 3]; 2]>> = leaves.iter().map(leaf_enclosure).collect();
    let facets: Vec<FacetIndex> = leaves.iter().map(FacetIndex::of).collect();
    let mut labels: Vec<Vec<Option<bool>>> = Vec::with_capacity(fragments.len());
    for owner in &owners {
        let mut bits = vec![None; leaf_count];
        if let Some(bit) = bits.get_mut(*owner) {
            *bit = Some(true);
        }
        labels.push(bits);
    }

    let components = fragment_components(&owners, &adjacency, leaf_count);
    let mut seeds: Vec<(usize, usize, bool, bool)> = Vec::new();
    for (component_no, component) in components.iter().enumerate() {
        let Some(&first) = component.first() else {
            continue;
        };
        let owner = owners[first];
        for other in 0..leaf_count {
            if other == owner {
                continue;
            }
            let Some(enclosure) = enclosures[other] else {
                return Err(seed_uncertified(
                    first,
                    &format!("leaf {other} has no face enclosure"),
                ));
            };
            let mut chosen = None;
            for &fragment in component {
                let Some(geometry) = fragments.fragments()[fragment].geometry() else {
                    // @allow(R2-silent-loss): a geometry-less fragment cannot be a disjoint candidate; choose_seed refuses typed when none is found
                    continue;
                };
                let face = geometry.provenance().face() as usize;
                let Some(own) = leaves[owner].boundary().face_bbox(face) else {
                    // @allow(R2-silent-loss): a missing own-face bbox cannot prove disjointness; the candidate is skipped and the seed refuses typed
                    continue;
                };
                if disjoint_enclosures(own, enclosure) {
                    chosen = Some(fragment);
                    break;
                }
            }
            let Some((fragment, inside, certified)) = seed_float::choose_seed(
                chosen,
                component,
                fragments,
                leaves.get(other),
                owner,
                component_no,
                leaves.get(owner),
                other,
            ) else {
                return Err(seed_uncertified(
                    first,
                    &format!(
                        "no seed of leaf {owner} component {component_no} classifies against leaf {other}"
                    ),
                ));
            };
            if let Some(bit) = labels[fragment].get_mut(other) {
                if bit.is_some_and(|existing| existing != inside) {
                    return Err(parity(
                        fragment,
                        fragment,
                        "a seed contradicts another seed",
                    ));
                }
                *bit = Some(inside);
            }
            seeds.push((fragment, other, inside, certified));
        }
    }

    // LOOK_T3_ALL: record every T3 conflict instead of stopping at the
    // first (diagnostic; the result still refuses below).
    let collect_all = std::env::var_os("LOOK_T3_ALL").is_some();
    let mut conflicts: Vec<String> = Vec::new();
    let mut queue: VecDeque<usize> = seeds.iter().map(|&(fragment, _, _, _)| fragment).collect();
    let mut propagation_conflict: Option<(usize, usize, String)> = None;
    // Leaves whose propagation contradicted itself; only their fragments are
    // reclassified by the direct fallback, every other leaf keeps its
    // propagated bits.
    let mut conflict_leaves: BTreeSet<usize> = BTreeSet::new();
    // The (owner leaf, other-leaf bit) pairs that contradicted themselves:
    // only those bits are reclassified; a leaf's other bits keep their
    // propagated values (rays near thin features of an unrelated leaf are
    // less reliable than propagation).
    let mut conflict_bits: BTreeSet<(usize, usize)> = BTreeSet::new();
    // An authored 1-cell lying in another leaf's boundary surface is a
    // crossing of that leaf no trace records (e.g. a cap rim on a coaxial
    // cylinder wall): that leaf's bit is not carried across it.
    let on_surface = authored_cells_on_other_leaves(
        fragments,
        &owners,
        &adjacency,
        leaves,
        &facets,
        exact_on_surface,
    );
    // Further leaves a trace 1-cell also crosses: coincident copies of the
    // curve against those leaves were merged into it (R3
    // drop_coincident_runs / drop_duplicate_arcs), so crossing it crosses
    // every one of them (partner set).
    let mut also_flips: BTreeMap<(usize, u64, u64), u128> = BTreeMap::new();
    for (fragment, owner) in owners.iter().enumerate() {
        let Some(geometry) = fragments.fragments()[fragment].geometry() else {
            continue;
        };
        let also = geometry.edge_also();
        if also.is_empty() {
            continue;
        }
        for ((from, to), mask) in geometry.edges().into_iter().zip(also.iter().copied()) {
            if mask != 0 {
                *also_flips
                    .entry((*owner, from.min(to), from.max(to)))
                    .or_default() |= mask;
            }
        }
    }
    for (&key, &mask) in &disagreeing {
        *also_flips.entry(key).or_default() |= mask;
    }
    if !also_flips.is_empty() {
        crate::boolean::witness::event_by("r4", "partner_set_cells", also_flips.len() as u64);
        // @witness(r4.partner_set_cells)
    }
    let blocked = |owner: usize, kind: EdgeKind, cell: (u64, u64), bit: usize| {
        kind == EdgeKind::Authored
            && on_surface
                .get(&(owner, cell.0.min(cell.1), cell.0.max(cell.1)))
                .is_some_and(|leaves_on| leaves_on.contains(&bit))
    };
    // A fragment lying flat on a face of another leaf is on that leaf's
    // boundary: that leaf's bit differs between its two sides and is set
    // exactly from the normals when the signatures are built (below). It is
    // neither carried into nor out of such a fragment by propagation, which
    // would otherwise compare a boundary bit across the footprint's edge
    // (drivetrain m012 with the coplanar imprint: T3 conflict).
    let coincident_free = std::env::var_os("LOOK_NO_COINCIDENT_FREE").is_none();
    let coincident_of: Vec<BTreeSet<usize>> = if coincident_free {
        owners
            .iter()
            .enumerate()
            .map(|(fragment, owner)| {
                coincident_leaves(fragments, fragment, *owner, leaves, &facets)
                    .into_iter()
                    .map(|(other, _)| other)
                    .collect()
            })
            .collect()
    } else {
        vec![BTreeSet::new(); owners.len()]
    };
    if coincident_free {
        let count = coincident_of.iter().filter(|set| !set.is_empty()).count();
        crate::boolean::witness::event_by("r4", "coincident_bit_free", count as u64);
        // @witness(r4.coincident_bit_free)
    }
    let mut direct_seeded = 0usize;
    loop {
        while let Some(fragment) = queue.pop_front() {
            let source = labels[fragment].clone();
            let owner = owners[fragment];
            for &(neighbor, kind, cell, partner) in adjacency.get(fragment).into_iter().flatten() {
                let flip = trace_flip(kind, partner, owner, leaf_count);
                let extra = if kind == EdgeKind::Trace {
                    also_flips
                        .get(&(owner, cell.0.min(cell.1), cell.0.max(cell.1)))
                        .copied()
                        .unwrap_or(0)
                } else {
                    0
                };
                let incoming: Vec<Option<bool>> = source
                    .iter()
                    .enumerate()
                    .map(|(bit, value)| {
                        if blocked(owner, kind, cell, bit)
                            || coincident_of[fragment].contains(&bit)
                            || coincident_of[neighbor].contains(&bit)
                        {
                            return None;
                        }
                        let also_here = bit < 128 && bit != owner && extra & (1u128 << bit) != 0;
                        value.map(|inside| {
                            if flip == Some(bit) || also_here {
                                !inside
                            } else {
                                inside
                            }
                        })
                    })
                    .collect();
                let mut changed = false;
                for (bit, value) in incoming.into_iter().enumerate() {
                    let Some(value) = value else {
                        continue;
                    };
                    match labels[neighbor][bit] {
                        Some(existing) if existing != value && collect_all => {
                            let face_of = |index: usize| {
                                fragments.fragments()[index].geometry().map(|geometry| {
                                    (geometry.provenance().leaf(), geometry.provenance().face())
                                })
                            };
                            conflicts.push(format!(
                                "{:?}|{:?} bit={bit} {} ({:#x}, {:#x})",
                                face_of(fragment),
                                face_of(neighbor),
                                kind.label(),
                                cell.0,
                                cell.1
                            ));
                        }
                        Some(existing) if existing != value => {
                            if propagation_conflict.is_none() {
                                propagation_conflict = Some((
                                    fragment,
                                    neighbor,
                                    format!(
                                        "T3 cycle conflict across {} 1-cell ({}, {})",
                                        kind.label(),
                                        cell.0,
                                        cell.1
                                    ),
                                ));
                            }
                            conflict_leaves.insert(owners[fragment]);
                            conflict_leaves.insert(owners[neighbor]);
                            conflict_bits.insert((owners[fragment], bit));
                            conflict_bits.insert((owners[neighbor], bit));
                            continue;
                        }
                        None => {
                            labels[neighbor][bit] = Some(value);
                            changed = true;
                        }
                        Some(_) => {}
                    }
                }
                if changed {
                    queue.push_back(neighbor);
                }
            }
        }
        // A region cut off only by blocked cells has no bit for that leaf yet:
        // one of its fragments is classified by its own interior sample
        // (FloatDecided) and propagation resumes from it.
        let mut reseeded = false;
        if !on_surface.is_empty() || coincident_free {
            'find: for fragment in 0..labels.len() {
                for bit in 0..leaf_count {
                    if labels[fragment][bit].is_some() || coincident_of[fragment].contains(&bit) {
                        continue;
                    }
                    let Some(sample) = fragments.fragments()[fragment]
                        .geometry()
                        .and_then(seed_float::fragment_sample_point)
                    else {
                        continue;
                    };
                    let (answer, _) = seed_float::point_in_solid(sample, &leaves[bit]);
                    if let Some(inside) = answer {
                        labels[fragment][bit] = Some(inside);
                        queue.push_back(fragment);
                        direct_seeded += 1;
                        reseeded = true;
                        break 'find;
                    }
                }
            }
        }
        if !reseeded {
            break;
        }
    }
    if direct_seeded > 0 {
        crate::boolean::witness::event_by("r4", "surface_cell_reseeded", direct_seeded as u64);
        // @witness(r4.surface_cell_reseeded)
    }
    if collect_all && !conflicts.is_empty() {
        let mut by_face: BTreeMap<String, usize> = BTreeMap::new();
        for line in &conflicts {
            *by_face
                .entry(line.split(" bit=").next().unwrap_or("").to_string())
                .or_default() += 1;
        }
        eprintln!(
            "T3ALL conflicts={} face_pairs={}",
            conflicts.len(),
            by_face.len()
        );
        for (pair, count) in &by_face {
            eprintln!("T3ALL {pair} x{count}");
        }
        for line in &conflicts {
            eprintln!("T3LINE {line}");
        }
        return Err(parity(0, 0, "T3 cycle conflicts (LOOK_T3_ALL)"));
    }

    // Direct fallback: when propagation contradicts itself (a crossing the
    // trace 1-cells do not represent consistently, e.g. an authored edge of
    // one leaf lying in a face of the other), every fragment is classified
    // on its own by its interior sample against each other leaf (the same
    // three-ray test R4 seeds with), FloatDecided. A sample the rays cannot
    // decide (inside the boundary band) keeps its propagated bit; with none,
    // the conflict refuses as before.
    if let Some((first, second, detail)) = propagation_conflict {
        crate::boolean::witness::event("r4", "direct_fallback"); // @witness(r4.direct_fallback)
        let mut undecided = 0usize;
        // The conflicting leaves are reclassified from scratch: their
        // propagated bits are unreliable.
        for (fragment, owner) in owners.iter().enumerate() {
            for (other, bit) in labels[fragment].iter_mut().enumerate() {
                if other != *owner && conflict_bits.contains(&(*owner, other)) {
                    *bit = None;
                }
            }
        }
        for (fragment, owner) in owners.iter().enumerate() {
            if !conflict_leaves.contains(owner) {
                continue;
            }
            let geometry = fragments.fragments()[fragment].geometry();
            // The direct fallback asks each fragment on its own: its sample
            // must be its most interior point, not a vertex average that a
            // densely split edge drags into the other leaf's clearance band
            // (gridshell kink_cap_shell: a prism face outside the shell was
            // voted "inside" from across its kink edge). The fragment's
            // inradius then gates thin/near as before.
            // LOOK_NO_FALLBACK_INTERIOR=1 = old.
            let interior = std::env::var_os("LOOK_NO_FALLBACK_INTERIOR").is_none();
            let Some(sample) = geometry.and_then(|geometry| {
                interior
                    .then(|| seed_float::most_interior_sample(geometry))
                    .flatten()
                    .or_else(|| seed_float::fragment_sample_point(geometry))
            }) else {
                undecided += 1;
                continue;
            };
            // A fragment thinner than the construction tolerance is narrower
            // than the polygon meshes' chord sag the rays test against: its
            // ray answer is not trusted, its neighbours' vote decides below.
            let thin = geometry
                .and_then(|geometry| seed_float::fragment_inradius(geometry, sample))
                .is_some_and(|inradius| {
                    inradius < truck_epistemics::Policy::default_construction().tau_in
                });
            if thin {
                crate::boolean::witness::event("r4", "direct_fallback_thin_voted"); // @witness(r4.direct_fallback_thin_voted)
                for (other, _) in leaves.iter().enumerate() {
                    if other != *owner
                        && conflict_bits.contains(&(*owner, other))
                        && labels[fragment][other].is_none()
                    {
                        undecided += 1;
                    }
                }
                continue;
            }
            for (other, leaf) in leaves.iter().enumerate() {
                if other == *owner || !conflict_bits.contains(&(*owner, other)) {
                    continue;
                }
                // The rays test the other leaf's polygon mesh (corner-to-
                // corner facets), which can sit a millimetre or more off its
                // curved surface: a sample that close to the other leaf is
                // decided by the neighbour vote, not by its rays.
                let clearance = 10.0 * truck_epistemics::Policy::default_construction().tau_in;
                if super::geomap::fan_distance_within(sample, leaf, clearance).is_some() {
                    crate::boolean::witness::event("r4", "direct_fallback_near_voted"); // @witness(r4.direct_fallback_near_voted)
                    if labels[fragment][other].is_none() {
                        undecided += 1;
                    }
                    continue;
                }
                let (answer, rays) = seed_float::point_in_solid(sample, leaf);
                if super::diag::on("LOOK_R4_FACE") {
                    let face = fragments.fragments()[fragment].geometry().map(|geometry| {
                        (geometry.provenance().leaf(), geometry.provenance().face())
                    });
                    if face.is_some_and(|(leaf_no, face_no)| {
                        super::diag::face("LOOK_R4_FACE", leaf_no, face_no)
                    }) {
                        eprintln!(
                            "R4FACE fragment={fragment} face={face:?} vs leaf {other}: sample={sample:?} rays={rays:?} answer={answer:?} propagated={:?}",
                            labels[fragment][other]
                        );
                    }
                }
                match answer {
                    Some(inside) => labels[fragment][other] = Some(inside),
                    None => {
                        if labels[fragment][other].is_none() {
                            undecided += 1;
                        }
                    }
                }
            }
        }
        // Fill the bits the rays could not decide (samples inside the
        // boundary band, typically thin cells along the crossing) from
        // decided neighbours, without ever overwriting a decided bit.
        // Fill the bits the rays could not decide (samples inside the
        // boundary band, typically thin cells along the crossing) by a vote
        // of their decided neighbours, each contributing the value its
        // adjacency implies (flipped across a trace 1-cell of that leaf); the
        // majority is taken, rounds repeat until nothing changes. A vote is
        // order-free, unlike first-come propagation. Counted from the labels:
        // a fragment with no sample point (a 3-edge sliver) is skipped by the
        // rays without being counted (hypercar body 1:713 fragment 3258).
        undecided = undecided.max(labels.iter().flatten().filter(|bit| bit.is_none()).count());
        if undecided > 0 {
            loop {
                let mut assigned: Vec<(usize, usize, bool)> = Vec::new();
                for fragment in 0..labels.len() {
                    for bit in 0..leaf_count {
                        if labels[fragment][bit].is_some() {
                            continue;
                        }
                        let (mut yes, mut no) = (0usize, 0usize);
                        for &(neighbor, kind, cell, partner) in
                            adjacency.get(fragment).into_iter().flatten()
                        {
                            if blocked(owners[neighbor], kind, cell, bit) {
                                continue;
                            }
                            let Some(value) = labels[neighbor][bit] else {
                                continue;
                            };
                            let flip = trace_flip(kind, partner, owners[neighbor], leaf_count);
                            let implied = if flip == Some(bit) { !value } else { value };
                            if implied {
                                yes += 1;
                            } else {
                                no += 1;
                            }
                        }
                        if yes != no {
                            assigned.push((fragment, bit, yes > no));
                        }
                    }
                }
                if assigned.is_empty() {
                    break;
                }
                for (fragment, bit, value) in assigned {
                    labels[fragment][bit] = Some(value);
                }
            }
            undecided = labels.iter().flatten().filter(|bit| bit.is_none()).count();
        }
        if undecided > 0 {
            // A bit the rays and the vote cannot decide on a fragment lying
            // flat on that leaf is decided per side by the coincident rule
            // below; it is not a conflict.
            undecided = fill_coincident_bits(&mut labels, fragments, &owners, leaves, &facets);
        }
        // A fragment with no sample point (a 3-edge sliver) cannot be tested
        // for coincidence itself: it lies flat on leaf `b` when every neighbour
        // does, and takes the same per-side placeholder (hypercar body 1:713
        // fragment 3258 between leaf-0-coplanar fragments).
        // `LOOK_NO_SLIVER_COINCIDENT=1` = off.
        if undecided > 0 && std::env::var_os("LOOK_NO_SLIVER_COINCIDENT").is_none() {
            for fragment in 0..labels.len() {
                let sampled = fragments.fragments()[fragment]
                    .geometry()
                    .and_then(seed_float::fragment_sample_point)
                    .is_some();
                if sampled {
                    continue;
                }
                let neighbours: Vec<usize> = adjacency
                    .get(fragment)
                    .into_iter()
                    .flatten()
                    .map(|&(neighbor, _, _, _)| neighbor)
                    .collect();
                if neighbours.is_empty() {
                    continue;
                }
                for bit in 0..leaf_count {
                    if labels[fragment][bit].is_none()
                        && neighbours.iter().all(|n| coincident_of[*n].contains(&bit))
                    {
                        labels[fragment][bit] = Some(false);
                        crate::boolean::witness::event("r4", "sliver_coincident_inherited");
                        // @witness(r4.sliver_coincident_inherited)
                    }
                }
            }
            undecided = labels.iter().flatten().filter(|bit| bit.is_none()).count();
        }
        if undecided > 0 {
            if super::diag::on("LOOK_UNDECIDED_BITS") {
                for (fragment, row) in labels.iter().enumerate() {
                    for (bit, value) in row.iter().enumerate() {
                        if value.is_some() {
                            continue;
                        }
                        let geometry = fragments.fragments()[fragment].geometry();
                        let face = geometry.map(|g| (g.provenance().leaf(), g.provenance().face()));
                        let sample = geometry.and_then(seed_float::fragment_sample_point);
                        let near = sample.and_then(|p| {
                            super::geomap::fan_distance_within(p, &leaves[bit], 1.0e3)
                        });
                        let neighbours: Vec<String> = adjacency
                            .get(fragment)
                            .into_iter()
                            .flatten()
                            .map(|&(n, kind, cell, partner)| {
                                format!(
                                    "{n}:{kind:?}:{partner:?}:{:?}:blocked={}:flip={:?}:own={}",
                                    labels[n].get(bit).copied().flatten(),
                                    blocked(owners[n], kind, cell, bit),
                                    trace_flip(kind, partner, owners[n], leaf_count),
                                    owners[n]
                                )
                            })
                            .collect();
                        eprintln!(
                            "UNDECIDED fragment={fragment} face={face:?} bit={bit} sample={sample:?} dist={near:?} loop_edges={} neighbours={neighbours:?}",
                            geometry.map_or(0, |g| g.edges().len())
                        );
                    }
                }
            }
            return Err(parity(
                first,
                second,
                &format!("{detail}; direct fallback left {undecided} bits undecided"),
            ));
        }
        eprintln!(
            "G-3A R4 direct_fallback: {detail}; fragments of leaves {conflict_leaves:?} classified by their own samples"
        );
    }
    let mut cross_checks = 0usize;
    for &(fragment, other, expected, _) in &seeds {
        if coincident_of[fragment].contains(&other) {
            continue;
        }
        cross_checks += 1;
        if labels
            .get(fragment)
            .and_then(|bits| bits.get(other))
            .copied()
            .flatten()
            != Some(expected)
        {
            return Err(parity(
                fragment,
                fragment,
                "propagated bit disagrees with a seed",
            ));
        }
    }

    if labels.iter().flatten().any(|bit| bit.is_none()) {
        fill_coincident_bits(&mut labels, fragments, &owners, leaves, &facets);
    }
    let mut sides: Vec<FragmentSignature> = Vec::with_capacity(fragments.len());
    for (fragment, owner) in owners.iter().enumerate() {
        let mut bits: Vec<bool> = Vec::with_capacity(leaf_count);
        for (bit_index, bit) in labels[fragment].iter().enumerate() {
            let Some(value) = *bit else {
                if crate::boolean::diag::on("LOOK_UNDETERMINED_TRACE") {
                    let geometry = fragments.fragments()[fragment].geometry();
                    let sample = geometry.and_then(seed_float::fragment_sample_point);
                    eprintln!(
                        "UNDETERMINED fragment={fragment} owner={owner} bit={bit_index} face={:?} sample={sample:?} coincident={:?}",
                        geometry.map(|g| (g.provenance().leaf(), g.provenance().face())),
                        coincident_leaves(fragments, fragment, *owner, leaves, &facets)
                    );
                }
                return Err(seed_uncertified(
                    fragment,
                    "T3 propagation left a side bit undetermined",
                ));
            };
            bits.push(value);
        }
        let incident = incident_signature(leaf_count, *owner);
        // A fragment lying flat on a face of another leaf is on that leaf's
        // boundary, so the other leaf's bit differs between its two sides:
        // with the two outward normals the same way, the other leaf is
        // inside below the face and outside above it; opposed, the reverse.
        // A region two leaves share is one face of the result, so only the
        // copy on the lowest-indexed leaf carries it; every other copy gets
        // equal sides and is never selected.
        let coincident = coincident_leaves(fragments, fragment, *owner, leaves, &facets);
        if super::diag::on("LOOK_R4_SIDES") {
            if let Some(geometry) = fragments.fragments()[fragment].geometry() {
                let face = geometry.provenance().face();
                if super::diag::face("LOOK_R4_SIDES", *owner, face) {
                    let sample = seed_float::fragment_sample_point(geometry);
                    let near: Vec<(usize, f64)> = sample
                        .map(|sample| {
                            leaves
                                .iter()
                                .enumerate()
                                .filter(|(other, _)| other != owner)
                                .filter_map(|(other, leaf)| {
                                    super::geomap::fan_distance_within(sample, leaf, 1.0e-2)
                                        .map(|gap| (other, gap))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    eprintln!(
                        "R4SIDES fragment={fragment} face={owner}:{face} sample={sample:?} near={near:?} bits={bits:?} coincident={coincident:?} edges={:?}",
                        adjacency.get(fragment).map(|edges| edges
                            .iter()
                            .map(|(n, k, c, p)| format!(
                                "{n}:{}:{:#x}-{:#x}:{p:?}:also={:#x}",
                                k.label(),
                                c.0,
                                c.1,
                                also_flips.get(&(*owner, c.0.min(c.1), c.0.max(c.1))).copied().unwrap_or(0)
                            ))
                            .collect::<Vec<_>>())
                    );
                }
            }
        }
        if coincident.is_empty() {
            let minus = Signature::from_bits(&bits);
            let plus = xor_signature(&minus, &incident);
            sides.push(FragmentSignature::new(minus, plus));
            continue;
        }
        crate::boolean::witness::event("r4", "coincident_face_sided"); // @witness(r4.coincident_face_sided)
        let mut plus_bits = bits.clone();
        if let Some(bit) = plus_bits.get_mut(*owner) {
            *bit = !*bit;
        }
        for &(other, same) in &coincident {
            if let (Some(below), Some(above)) = (bits.get_mut(other), plus_bits.get_mut(other)) {
                *below = same;
                *above = !same;
            }
        }
        if coincident.iter().any(|&(other, _)| other < *owner) {
            crate::boolean::witness::event("r4", "coincident_copy_dropped"); // @witness(r4.coincident_copy_dropped)
            plus_bits = bits.clone();
        }
        sides.push(FragmentSignature::new(
            Signature::from_bits(&bits),
            Signature::from_bits(&plus_bits),
        ));
    }

    eprintln!(
        "G-3A R4: leaves={leaf_count} components={} seeds_certified={} seeds_float={} authored_edges={authored_edges} trace_edges={trace_edges} unpaired_cells={unpaired_cells} conflicts=0 cross_checks={cross_checks}",
        components.len(),
        seeds.iter().filter(|seed| seed.3).count(),
        seeds.iter().filter(|seed| !seed.3).count()
    );
    Ok(Signatures::new(sides))
}

/// The authored 1-cells (keyed `(owner, low id, high id)`, as the fragment
/// graph keys them) whose two ends and midpoint lie on the boundary surface
/// of another leaf, with those leaves. Only cells that are graph edges are
/// tested.
fn authored_cells_on_other_leaves(
    fragments: &Fragments,
    owners: &[usize],
    adjacency: &[Vec<GraphEdge>],
    leaves: &[LeafSolid],
    facets: &[FacetIndex],
    exact_on_surface: bool,
) -> BTreeMap<(usize, u64, u64), Vec<usize>> {
    let mut wanted: BTreeSet<(usize, u64, u64)> = BTreeSet::new();
    for (fragment, edges) in adjacency.iter().enumerate() {
        for &(_, kind, cell, _) in edges {
            if kind == EdgeKind::Authored {
                wanted.insert((owners[fragment], cell.0.min(cell.1), cell.0.max(cell.1)));
            }
        }
    }
    let mut found: BTreeMap<(usize, u64, u64), Vec<usize>> = BTreeMap::new();
    let mut tested: BTreeSet<(usize, u64, u64)> = BTreeSet::new();
    let exact = exact_on_surface;
    let mut surfaces = SurfaceCache::default();
    for (fragment, owner) in owners.iter().enumerate() {
        let Some(geometry) = fragments.fragments()[fragment].geometry() else {
            continue;
        };
        let (vertices, ids) = (geometry.vertices(), geometry.ids());
        for loop_ in geometry.loops() {
            let count = loop_.len();
            for step in 0..count {
                let (Some(&ia), Some(&ib)) = (loop_.get(step), loop_.get((step + 1) % count))
                else {
                    continue;
                };
                let (Some(&ida), Some(&idb), Some(&a), Some(&b)) =
                    (ids.get(ia), ids.get(ib), vertices.get(ia), vertices.get(ib))
                else {
                    continue;
                };
                let key = (*owner, ida.min(idb), ida.max(idb));
                if !wanted.contains(&key) || !tested.insert(key) {
                    continue;
                }
                let mid = [
                    (a[0] + b[0]) / 2.0,
                    (a[1] + b[1]) / 2.0,
                    (a[2] + b[2]) / 2.0,
                ];
                for (other, leaf) in leaves.iter().enumerate() {
                    if other == *owner {
                        continue;
                    }
                    let index = &facets[other];
                    let boundary = leaf.boundary();
                    let near_facets = [a, b, mid].iter().all(|point| {
                        index.any_near(boundary, *point, |face_index, p, q, r| {
                            // A facet of a curved-net face is its chord,
                            // not its surface (the exact test below
                            // decides those). `LOOK_NO_COINCIDENT_NET=1`.
                            std::env::var_os("LOOK_NO_COINCIDENT_NET").is_some()
                                || unit(cross(sub(q, p), sub(r, p))).is_some_and(|n| {
                                    super::support_audit::net_on_plane(
                                        leaves,
                                        (other, face_index as u32),
                                        n,
                                        dot(n, p),
                                    )
                                })
                        })
                    });
                    // The facets are the authored polygon loops: a curved
                    // face (a loft band) is its corner quad there, millimetres
                    // off the true surface, so a cell lying exactly on a
                    // curved face of `other` was missed and its bit was not
                    // blocked (hypercar glazing/body: R4 T3 cycle conflict
                    // across that authored 1-cell). The exact face surfaces
                    // decide when the facets do not.
                    // `LOOK_NO_EXACT_ON_SURFACE=1` = facets only.
                    let on = near_facets
                        || (exact
                            && [a, b, mid].iter().all(|point| {
                                on_leaf_surface(other, leaf, *point, index.band, &mut surfaces)
                            }));
                    if on {
                        if !near_facets {
                            crate::boolean::witness::event("r4", "authored_cell_on_exact_surface");
                            // @witness(r4.authored_cell_on_exact_surface)
                        }
                        found.entry(key).or_default().push(other);
                    }
                }
            }
        }
    }
    found
}

/// Exact face surfaces of other leaves, by (leaf, face) (`None`: no surface),
/// each leaf's padded face boxes and enclosure (built once), and the answer
/// per (leaf, point) (cells share their end points).
#[derive(Default)]
struct SurfaceCache {
    surfaces: BTreeMap<
        (usize, u32),
        Option<truck_geometry::prelude::NurbsSurface<truck_base::cgmath64::Vector4>>,
    >,
    boxes: BTreeMap<usize, (Vec<[[f64; 3]; 2]>, [[f64; 3]; 2])>,
    answers: BTreeMap<(usize, [u64; 3]), bool>,
}

/// Whether `point` lies on an exact face surface of `leaf` within `band`:
/// candidate faces are those whose corner box, widened by a quarter of its
/// size (a curved face bulges past its corners), contains the point; the
/// nearest parameter must lie in the face's unit square.
fn on_leaf_surface(
    leaf_index: usize,
    leaf: &LeafSolid,
    point: Point,
    band: f64,
    cache: &mut SurfaceCache,
) -> bool {
    use truck_geometry::prelude::{ParametricSurface, SearchNearestParameter};
    let key = (leaf_index, point.map(f64::to_bits));
    if let Some(answer) = cache.answers.get(&key) {
        return *answer;
    }
    let (boxes, enclosure) = cache.boxes.entry(leaf_index).or_insert_with(|| {
        let boundary = leaf.boundary();
        let vertices = boundary.vertices();
        let mut all = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        let boxes = boundary
            .faces()
            .iter()
            .map(|face| {
                let mut lo = [f64::INFINITY; 3];
                let mut hi = [f64::NEG_INFINITY; 3];
                for &v in face.loop_() {
                    let Some(p) = vertices.get(v) else { continue };
                    for axis in 0..3 {
                        lo[axis] = lo[axis].min(p[axis]);
                        hi[axis] = hi[axis].max(p[axis]);
                    }
                }
                // A curved face bulges past its corners: pad by a quarter of
                // its size.
                let size = (0..3).map(|axis| hi[axis] - lo[axis]).fold(0.0, f64::max);
                let pad = 0.25 * size + band;
                for axis in 0..3 {
                    lo[axis] -= pad;
                    hi[axis] += pad;
                    all[0][axis] = all[0][axis].min(lo[axis]);
                    all[1][axis] = all[1][axis].max(hi[axis]);
                }
                [lo, hi]
            })
            .collect();
        (boxes, all)
    });
    let inside = |b: &[[f64; 3]; 2]| {
        (0..3).all(|axis| point[axis] >= b[0][axis] && point[axis] <= b[1][axis])
    };
    let mut answer = false;
    if inside(enclosure) {
        let candidates: Vec<usize> = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| inside(b))
            .map(|(i, _)| i)
            .collect();
        for face_index in candidates {
            let face_key = (leaf_index, face_index as u32);
            let surface = cache.surfaces.entry(face_key).or_insert_with(|| {
                super::float_cover::face_surface(
                    leaf,
                    super::nary::FaceRef::new(face_key.0, face_key.1),
                )
                .ok()
                .map(|converted| converted.surface)
            });
            let Some(surface) = surface.as_ref() else {
                continue;
            };
            let target = Point3::new(point[0], point[1], point[2]);
            let Some((u, v)) = surface.search_nearest_parameter(target, None, 30) else {
                continue;
            };
            if !(-1.0e-9..=1.0 + 1.0e-9).contains(&u) || !(-1.0e-9..=1.0 + 1.0e-9).contains(&v) {
                continue;
            }
            let q = surface.subs(u, v);
            let d =
                ((q.x - point[0]).powi(2) + (q.y - point[1]).powi(2) + (q.z - point[2]).powi(2))
                    .sqrt();
            if d <= band {
                answer = true;
                break;
            }
        }
    }
    cache.answers.insert(key, answer);
    answer
}

/// Fills each undecided bit of a fragment that lies flat on that leaf with a
/// placeholder: the coincident rule sets both of its sides from the normals
/// when the signatures are built. Returns the bits still undecided.
fn fill_coincident_bits(
    labels: &mut [Vec<Option<bool>>],
    fragments: &Fragments,
    owners: &[usize],
    leaves: &[LeafSolid],
    facets: &[FacetIndex],
) -> usize {
    let mut filled = 0u64;
    for fragment in 0..labels.len() {
        if labels[fragment].iter().all(|bit| bit.is_some()) {
            continue;
        }
        let coincident = coincident_leaves(fragments, fragment, owners[fragment], leaves, facets);
        for (other, _) in coincident {
            if let Some(bit) = labels[fragment].get_mut(other) {
                if bit.is_none() {
                    *bit = Some(false);
                    filled += 1;
                }
            }
        }
    }
    if filled > 0 {
        crate::boolean::witness::event_by("r4", "coincident_bit_deferred", filled);
        // @witness(r4.coincident_bit_deferred)
    }
    labels.iter().flatten().filter(|bit| bit.is_none()).count()
}

/// One leaf's facet boxes and surface band, built once per classification so
/// a point query visits only the facets whose box holds the point.
struct FacetIndex {
    band: f64,
    boxes: Vec<[[f64; 3]; 2]>,
    /// A uniform grid over the union of the facet boxes: each cell lists, in
    /// ascending face order, the facets whose box overlaps it.
    lo: [f64; 3],
    cell: [f64; 3],
    cells: usize,
    grid: Vec<Vec<u32>>,
}

impl FacetIndex {
    fn of(leaf: &LeafSolid) -> Self {
        let boundary = leaf.boundary();
        let band = (COINCIDENT_BAND * boundary_extent(boundary)).max(COINCIDENT_FLOOR);
        let vertices = boundary.vertices();
        let boxes: Vec<[[f64; 3]; 2]> = boundary
            .faces()
            .iter()
            .map(|face| {
                let mut lo = [f64::INFINITY; 3];
                let mut hi = [f64::NEG_INFINITY; 3];
                for point in face.loop_().iter().filter_map(|&v| vertices.get(v)) {
                    for axis in 0..3 {
                        lo[axis] = lo[axis].min(point[axis] - band);
                        hi[axis] = hi[axis].max(point[axis] + band);
                    }
                }
                [lo, hi]
            })
            .collect();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for box_ in boxes.iter().filter(|b| b[0][0].is_finite()) {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(box_[0][axis]);
                hi[axis] = hi[axis].max(box_[1][axis]);
            }
        }
        let cells = ((boxes.len() as f64).cbrt().ceil() as usize).clamp(1, 32);
        let mut cell = [1.0; 3];
        for axis in 0..3 {
            let span = hi[axis] - lo[axis];
            cell[axis] = if span.is_finite() && span > 0.0 {
                span / cells as f64
            } else {
                1.0
            };
        }
        let mut index = Self {
            band,
            boxes,
            lo,
            cell,
            cells,
            grid: vec![Vec::new(); cells * cells * cells],
        };
        if !lo[0].is_finite() {
            return index;
        }
        for (face, box_) in index.boxes.iter().enumerate() {
            if !box_[0][0].is_finite() {
                continue;
            }
            let from = index.cell_of(box_[0]);
            let to = index.cell_of(box_[1]);
            for x in from[0]..=to[0] {
                for y in from[1]..=to[1] {
                    for z in from[2]..=to[2] {
                        index.grid[(x * cells + y) * cells + z].push(face as u32);
                    }
                }
            }
        }
        index
    }

    /// The grid cell holding `point`, clamped into the grid.
    fn cell_of(&self, point: [f64; 3]) -> [usize; 3] {
        let mut out = [0usize; 3];
        for axis in 0..3 {
            let at = ((point[axis] - self.lo[axis]) / self.cell[axis]).floor();
            out[axis] = if at.is_finite() && at > 0.0 {
                (at as usize).min(self.cells - 1)
            } else {
                0
            };
        }
        out
    }

    /// Visits every fan triangle within the band of `point` (facets whose
    /// box misses the point are skipped), in ascending face order; stops when
    /// `visit` returns true. Returns whether any visit returned true.
    fn any_near(
        &self,
        boundary: &LeafBoundary,
        point: Point,
        mut visit: impl FnMut(usize, Point, Point, Point) -> bool,
    ) -> bool {
        if self.grid.is_empty() || !self.lo[0].is_finite() {
            return false;
        }
        let vertices = boundary.vertices();
        let faces = boundary.faces();
        let [x, y, z] = self.cell_of(point);
        for &face_index in &self.grid[(x * self.cells + y) * self.cells + z] {
            let face_index = face_index as usize;
            let (Some(face), Some(box_)) = (faces.get(face_index), self.boxes.get(face_index))
            else {
                continue;
            };
            if (0..3).any(|axis| point[axis] < box_[0][axis] || point[axis] > box_[1][axis]) {
                continue;
            }
            let loop_ = face.loop_();
            let Some(&first) = loop_.first().and_then(|&v| vertices.get(v)) else {
                continue;
            };
            for pair in loop_.windows(2).skip(1) {
                let (Some(&second), Some(&third)) = (vertices.get(pair[0]), vertices.get(pair[1]))
                else {
                    continue;
                };
                if point_near_triangle(point, first, second, third, self.band)
                    && visit(face_index, first, second, third)
                {
                    return true;
                }
            }
        }
        false
    }
}

/// The relative band within which two parallel facets are one surface.
const COINCIDENT_BAND: f64 = 1.0e-9;
/// The absolute floor of that band (mm): independently placed parts carry
/// rounding of a few ulps of their placement.
const COINCIDENT_FLOOR: f64 = 1.0e-6;
/// The largest sine between two facet normals still called parallel.
const COINCIDENT_SINE: f64 = 1.0e-6;

/// The other leaves a fragment lies flat on, with whether their outward
/// normals point the same way (`true`) or opposite (`false`).
///
/// The fragment's interior sample must lie on a facet of the other leaf
/// (within the band) whose normal is parallel to the fragment's own authored
/// face normal. A curved own face has no single normal and is never
/// coincident here. FloatDecided: the sample stands for the whole fragment.
fn coincident_leaves(
    fragments: &Fragments,
    fragment: usize,
    owner: usize,
    leaves: &[LeafSolid],
    facets: &[FacetIndex],
) -> Vec<(usize, bool)> {
    if std::env::var_os("LOOK_SAMPLED_COINCIDENT").is_none() {
        // Exactly coplanar faces are decided exactly; nearly coplanar ones
        // (within the sampling band, a G7 near-coincidence the exact rule
        // does not decide) keep the sampled rule (steering_rack m001 and
        // suspension_rear m000/m002/m003 need it).
        if let Some((found, decided)) = exact_coincident_leaves(fragments, fragment, owner, leaves)
        {
            if !found.is_empty() {
                return found;
            }
            // A leaf with an exactly coplanar face was decided exactly: the
            // sample is outside every such face, so the fragment is not on
            // that leaf (synthetic grid ff_flush d = 0: the L-shaped part of
            // a flush face was matched by the sampled band and lost its own
            // bit's flip). The sampled rule decides only the other leaves.
            if std::env::var_os("LOOK_EXACT_COINCIDENT_SOFT").is_none() {
                let mut sampled =
                    sampled_coincident_leaves(fragments, fragment, owner, leaves, facets);
                let before = sampled.len();
                sampled.retain(|(other, _)| !decided.contains(other));
                crate::boolean::witness::event_by(
                    "r4",
                    "coincident_exact_negative",
                    (before - sampled.len()) as u64,
                ); // @witness(r4.coincident_exact_negative)
                return sampled;
            }
        }
    }
    sampled_coincident_leaves(fragments, fragment, owner, leaves, facets)
}

/// Exact coincident cells (theory step 5; proposition §9 R6): a fragment of
/// an exactly planar authored face lies on another leaf's face when that face
/// is exactly coplanar with it (every vertex on the own plane, exact
/// orient3d) and the fragment's interior sample is strictly inside that
/// face's polygon (exact orient2d point-in-polygon in the shared plane). The
/// normals' sense gives `same`. `None` when the own face is not exactly
/// planar or has no sample (the sampled rule then decides).
fn exact_coincident_leaves(
    fragments: &Fragments,
    fragment: usize,
    owner: usize,
    leaves: &[LeafSolid],
) -> Option<(Vec<(usize, bool)>, BTreeSet<usize>)> {
    use truck_base::cgmath64::Point2;
    use truck_base::pred::{orient2d, CertifiedPred, Orientation};
    use truck_certified::formal::exact::CertifiedSign;
    use truck_certified::formal::implicit::{ImplicitPoint, Plane};
    let geometry = fragments.fragments().get(fragment)?.geometry()?;
    let own_boundary = leaves.get(owner)?.boundary();
    let own_face = own_boundary
        .faces()
        .get(geometry.provenance().face() as usize)?;
    let own_points = face_points(own_boundary, own_face.loop_())?;
    if own_points.len() < 3 {
        return None;
    }
    let own_normal = unit(newell(&own_points))?;
    // The plane through the own polygon's largest triangle from its first vertex.
    let a = own_points[0];
    let mut best = (1usize, 2usize, 0.0f64);
    for i in 1..own_points.len() {
        for j in i + 1..own_points.len() {
            let area = norm(cross(sub(own_points[i], a), sub(own_points[j], a)));
            if area > best.2 {
                best = (i, j, area);
            }
        }
    }
    if !(best.2 > 0.0) {
        return None;
    }
    let plane = Plane::through(a, own_points[best.0], own_points[best.1]);
    let on_plane = |p: Point| plane.side(&ImplicitPoint::Explicit(p)) == CertifiedSign::Zero;
    if !own_points.iter().all(|&p| on_plane(p))
        || !super::support_audit::net_on_plane(
            leaves,
            (owner, geometry.provenance().face()),
            own_normal,
            dot(own_normal, a),
        )
    {
        return None;
    }
    let sample = seed_float::fragment_sample_point(geometry)?;
    // Project to 2D by dropping the dominant normal axis.
    let axis = (0..3)
        .max_by(|&x, &y| own_normal[x].abs().total_cmp(&own_normal[y].abs()))
        .unwrap_or(0);
    let (u, v) = match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    let flat = |p: Point| Point2::new(p[u], p[v]);
    let target = flat(sample);
    // Strictly inside (crossing number with exact orient2d); on an edge -> no.
    let inside = |polygon: &[Point]| -> bool {
        let mut inside = false;
        let n = polygon.len();
        for k in 0..n {
            let (pa, pb) = (flat(polygon[k]), flat(polygon[(k + 1) % n]));
            if (pa.y > target.y) == (pb.y > target.y) {
                continue;
            }
            let sign = match orient2d(pa, pb, target) {
                CertifiedPred::Proven(Orientation::CounterClockwise) => 1,
                CertifiedPred::Proven(Orientation::Clockwise) => -1,
                _ => return false,
            };
            if (pb.y > pa.y && sign > 0) || (pb.y < pa.y && sign < 0) {
                inside = !inside;
            }
        }
        inside
    };
    let extent = own_points
        .iter()
        .flat_map(|p| p.iter())
        .fold(1.0f64, |m, x| m.max(x.abs()));
    let slack = 1.0e-9 * extent;
    let mut found = Vec::new();
    let mut decided = BTreeSet::new();
    for (other, leaf) in leaves.iter().enumerate() {
        if other == owner {
            continue;
        }
        let boundary = leaf.boundary();
        for (face_index, face) in boundary.faces().iter().enumerate() {
            let Some(points) = face_points(boundary, face.loop_()) else {
                continue;
            };
            if points.len() < 3 {
                continue;
            }
            // Quick rejects: bounding box, then a parallel normal.
            let in_box = (0..3).all(|k| {
                let lo = points.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
                let hi = points
                    .iter()
                    .map(|p| p[k])
                    .fold(f64::NEG_INFINITY, f64::max);
                sample[k] >= lo - slack && sample[k] <= hi + slack
            });
            if !in_box {
                continue;
            }
            let Some(normal) = unit(newell(&points)) else {
                continue;
            };
            if norm(cross(normal, own_normal)) > COINCIDENT_SINE {
                continue;
            }
            if !points.iter().all(|&p| on_plane(p))
                || !super::support_audit::net_on_plane(
                    leaves,
                    (other, face_index as u32),
                    normal,
                    dot(normal, points[0]),
                )
            {
                continue;
            }
            decided.insert(other);
            // A face with a curved side is its net, not its corner polygon:
            // between the chord and a concave rim the polygon test says
            // inside where the face is not (hypercar body: annulus fragment
            // 0:704 called coincident with leaf 1's cap; audit 2026-11-22 #2).
            let inside_face =
                match curved_net_inside(leaves, (other, face_index as u32), sample, slack) {
                    Some(answer) => answer,
                    None => inside(&points),
                };
            if super::diag::on("LOOK_COINCIDENT_TRACE") {
                eprintln!(
                    "COINCIDENTFACE owner={owner} fragment={fragment} other={other}:{face_index} sample={sample:?} curved={:?} polygon={} inside={inside_face}",
                    curved_net_inside(leaves, (other, face_index as u32), sample, slack),
                    inside(&points)
                );
            }
            if inside_face {
                found.push((other, dot(normal, own_normal) > 0.0));
                break;
            }
        }
    }
    crate::boolean::witness::event_if("r4", "coincident_exact", !found.is_empty()); // @witness(r4.coincident_exact)
    Some((found, decided))
}

/// Whether `sample` lies on the face `(leaf, face)` read from its net, when
/// the face has a net with a curved side (`None` otherwise: the corner
/// polygon is exact). The nearest chart parameter must fall inside the net's
/// uv loop, and the surface point within `slack` (+ 1e-9 of scale).
/// `LOOK_POLYGON_COINCIDENT=1` = corner polygon always.
fn curved_net_inside(
    leaves: &[LeafSolid],
    key: (usize, u32),
    sample: Point,
    slack: f64,
) -> Option<bool> {
    if std::env::var_os("LOOK_POLYGON_COINCIDENT").is_some() {
        return None;
    }
    let leaf = leaves.get(key.0)?;
    let face = leaf.boundary().faces().get(key.1 as usize)?;
    let net = face.net()?;
    let loop_ = face.loop_();
    let curved = (0..loop_.len()).any(|i| {
        let (a, b) = (loop_[i], loop_[(i + 1) % loop_.len()]);
        super::plane_overlay::side_is_straight(leaves, key, face, a.min(b), a.max(b)) == Some(false)
    });
    if !curved {
        return None;
    }
    // The face is planar here: its region is the polygon of its sides
    // sampled through the net (a cap triangle chart may be degenerate at a
    // corner, so inverting the sample through the chart is not reliable).
    let uvs = net.loop_uv().to_vec();
    const PER_SIDE: usize = 64;
    let mut boundary: Vec<Point> = Vec::with_capacity(uvs.len() * PER_SIDE);
    for i in 0..uvs.len() {
        let (a, b) = (uvs[i], uvs[(i + 1) % uvs.len()]);
        for k in 0..PER_SIDE {
            let t = k as f64 / PER_SIDE as f64;
            boundary.push(super::plane_overlay::eval_net(
                net,
                a[0] + t * (b[0] - a[0]),
                a[1] + t * (b[1] - a[1]),
            )?);
        }
    }
    let normal = unit(newell(&boundary))?;
    let d = dot(normal, boundary[0]);
    let scale = 1.0 + sample.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    if (dot(normal, sample) - d).abs() > slack + 1.0e-9 * scale {
        return Some(false);
    }
    let drop = (0..3)
        .max_by(|x, y| normal[*x].abs().total_cmp(&normal[*y].abs()))
        .unwrap_or(2);
    let (ax, ay) = match drop {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let mut inside = false;
    for i in 0..boundary.len() {
        let (a, b) = (boundary[i], boundary[(i + 1) % boundary.len()]);
        if (a[ay] > sample[ay]) != (b[ay] > sample[ay]) {
            let x = a[ax] + (sample[ay] - a[ay]) / (b[ay] - a[ay]) * (b[ax] - a[ax]);
            if x > sample[ax] {
                inside = !inside;
            }
        }
    }
    Some(inside)
}

/// The previous sampled rule (LOOK_SAMPLED_COINCIDENT, and the fallback for
/// faces that are not exactly planar).
fn sampled_coincident_leaves(
    fragments: &Fragments,
    fragment: usize,
    owner: usize,
    leaves: &[LeafSolid],
    facets: &[FacetIndex],
) -> Vec<(usize, bool)> {
    let mut found = Vec::new();
    let Some(geometry) = fragments
        .fragments()
        .get(fragment)
        .and_then(|f| f.geometry())
    else {
        return found;
    };
    let Some(own_leaf) = leaves.get(owner) else {
        return found;
    };
    let own_boundary = own_leaf.boundary();
    let Some(own_face) = own_boundary
        .faces()
        .get(geometry.provenance().face() as usize)
    else {
        return found;
    };
    let Some(own_points) = face_points(own_boundary, own_face.loop_()) else {
        return found;
    };
    let Some(own_normal) = unit(newell(&own_points)) else {
        return found;
    };
    let own_band = facets[owner].band;
    // A curved own face is not one plane: no single normal stands for it.
    if own_points
        .iter()
        .any(|point| dot(sub(*point, own_points[0]), own_normal).abs() > own_band)
    {
        return found;
    }
    let Some(sample) = seed_float::fragment_sample_point(geometry) else {
        return found;
    };
    for (other, leaf) in leaves.iter().enumerate() {
        if other == owner {
            continue;
        }
        let boundary = leaf.boundary();
        let mut verdict: Option<bool> = None;
        facets[other].any_near(boundary, sample, |face_index, first, second, third| {
            let Some(normal) = unit(cross(sub(second, first), sub(third, first))) else {
                return false;
            };
            // A facet of a face whose net is curved is a chord of it, not
            // its surface: four coplanar corners (a band between two
            // generators lying in one plane, F1 power_unit m012 knots 10/11)
            // make a facet flat in a plane the band bulges off by 0.7 mm.
            // Such a facet is never coincident with a planar fragment.
            // `LOOK_NO_COINCIDENT_NET=1` = old.
            if norm(cross(normal, own_normal)) <= COINCIDENT_SINE
                && (std::env::var_os("LOOK_NO_COINCIDENT_NET").is_some()
                    || super::support_audit::net_on_plane(
                        leaves,
                        (other, face_index as u32),
                        normal,
                        dot(normal, first),
                    ))
            {
                verdict = Some(dot(normal, own_normal) > 0.0);
            }
            false
        });
        let Some(same) = verdict else {
            continue;
        };
        // The whole fragment must lie on that leaf's surface, not only its
        // sample: a whole face overlapping a near-coplanar face of the other
        // leaf only in part (synthetic grid ff_flush at a 1e-7 gap; the
        // imprint did not pair the planes, so nothing cut the face) is not
        // coincident. Every fragment vertex must lie within the band of the
        // other leaf's surface (the normal test above is at the sample).
        if std::env::var_os("LOOK_COINCIDENT_SAMPLE_ONLY").is_none() {
            let band = facets[other].band;
            let all_on = geometry
                .vertices()
                .iter()
                .all(|vertex| super::geomap::fan_distance_within(*vertex, leaf, band).is_some());
            if !all_on {
                if std::env::var_os("LOOK_COINCIDENT_PARTIAL_TRACE").is_some() {
                    let off: Vec<f64> = geometry
                        .vertices()
                        .iter()
                        .map(|v| {
                            super::geomap::fan_distance_within(*v, leaf, 1.0)
                                .unwrap_or(f64::INFINITY)
                        })
                        .collect();
                    eprintln!(
                        "COINCPARTIAL fragment={fragment} owner={owner} face={} other={other} n={} band={:e} off={off:?}",
                        geometry.provenance().face(),
                        off.len(),
                        facets[other].band
                    );
                }
                crate::boolean::witness::event("r4", "coincident_sampled_partial"); // @witness(r4.coincident_sampled_partial)
                continue;
            }
        }
        found.push((other, same));
    }
    found
}

fn norm(vector: Point) -> f64 {
    dot(vector, vector).sqrt()
}

fn unit(vector: Point) -> Option<Point> {
    let length = norm(vector);
    (length > 0.0 && length.is_finite())
        .then(|| [vector[0] / length, vector[1] / length, vector[2] / length])
}

/// The incident-leaf indicator `I(F)` of a fragment on `owner`.
fn incident_signature(leaves: usize, owner: usize) -> Signature {
    let bits: Vec<bool> = (0..leaves).map(|index| index == owner).collect();
    Signature::from_bits(&bits)
}

/// How one graph edge transfers the side signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EdgeKind {
    /// An authored 1-cell: the side signature is unchanged.
    Authored,
    /// An intersection-arc 1-cell: the partner leaf's bit flips.
    Trace,
}

impl EdgeKind {
    /// The stable label the cycle-conflict detail uses.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Authored => "authored",
            Self::Trace => "trace",
        }
    }
}

/// One adjacency edge `(neighbor, kind, cell, partner)`; `None` is a bridge.
pub(crate) type GraphEdge = (usize, EdgeKind, (u64, u64), Option<usize>);

/// Builds every leaf's fragment graph: one edge per undirected 1-cell used by
/// exactly two fragments of that leaf, plus the authored/trace/unpaired counts.
pub(crate) fn fragment_graph(fragments: &Fragments) -> (Vec<Vec<GraphEdge>>, usize, usize, usize) {
    let mut adjacency: Vec<Vec<GraphEdge>> = vec![Vec::new(); fragments.len()];
    let mut uses: BTreeMap<(usize, u64, u64), Vec<(usize, CellSegmentSource, Option<usize>)>> =
        BTreeMap::new();
    let mut unpaired_cells = 0usize;
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            // @allow(R2-silent-loss): a geometry-less fragment has no 1-cells to enter the graph
            continue;
        };
        let owner = geometry.provenance().leaf();
        for (((from, to), source), partner) in geometry
            .edges()
            .into_iter()
            .zip(geometry.edge_sources().iter().copied())
            .zip(geometry.edge_partners().iter().copied())
        {
            if from == to {
                unpaired_cells += 1;
                continue;
            }
            let key = if from < to {
                (owner, from, to)
            } else {
                (owner, to, from)
            };
            uses.entry(key).or_default().push((index, source, partner));
        }
    }
    let mut authored_edges = 0usize;
    let mut trace_edges = 0usize;
    for ((_, from, to), members) in uses {
        let (Some(&(left, left_source, left_partner)), Some(&(right, right_source, right_partner))) =
            (members.first(), members.get(1))
        else {
            unpaired_cells += 1;
            continue;
        };
        if members.len() != 2 || left == right {
            unpaired_cells += 1;
            continue;
        }
        let kind = if left_source == CellSegmentSource::Trace
            || right_source == CellSegmentSource::Trace
        {
            EdgeKind::Trace
        } else {
            EdgeKind::Authored
        };
        let partner = merge_partners(left_partner, right_partner);
        match kind {
            EdgeKind::Authored => authored_edges += 1,
            EdgeKind::Trace => trace_edges += 1,
        }
        push_bidirectional(&mut adjacency, left, right, kind, (from, to), partner);
    }
    (adjacency, authored_edges, trace_edges, unpaired_cells)
}

/// The union of every face enclosure of one leaf: a certified enclosure of the
/// whole boundary and hence of the leaf (RZ-66).
pub(crate) fn leaf_enclosure(leaf: &LeafSolid) -> Option<[[f64; 3]; 2]> {
    let mut enclosure: Option<[[f64; 3]; 2]> = None;
    for face in 0..leaf.boundary().faces().len() {
        let Some(box_) = leaf.boundary().face_bbox(face) else {
            // @allow(R2-silent-loss): a face with no bbox contributes nothing to the union; the caller refuses the seed typed when the enclosure is absent
            continue;
        };
        enclosure = Some(match enclosure {
            None => box_,
            Some([mut lo, mut hi]) => {
                for axis in 0..3 {
                    lo[axis] = lo[axis].min(box_[0][axis]);
                    hi[axis] = hi[axis].max(box_[1][axis]);
                }
                [lo, hi]
            }
        });
    }
    enclosure
}

/// Strict axis-aligned separation: every point of one box is outside the other.
pub(crate) fn disjoint_enclosures(left: [[f64; 3]; 2], right: [[f64; 3]; 2]) -> bool {
    (0..3).any(|axis| left[1][axis] < right[0][axis] || left[0][axis] > right[1][axis])
}

/// The connected components of every leaf's fragment graph, in ascending
/// fragment order (leaf order, then first fragment index).
pub(crate) fn fragment_components(
    owners: &[usize],
    adjacency: &[Vec<GraphEdge>],
    leaf_count: usize,
) -> Vec<Vec<usize>> {
    let mut visited = vec![false; owners.len()];
    let mut components = Vec::new();
    for leaf in 0..leaf_count {
        for start in 0..owners.len() {
            if owners[start] != leaf || visited[start] {
                continue;
            }
            let mut component = Vec::new();
            let mut queue = VecDeque::new();
            visited[start] = true;
            queue.push_back(start);
            while let Some(fragment) = queue.pop_front() {
                component.push(fragment);
                for &(neighbor, _, _, _) in adjacency.get(fragment).into_iter().flatten() {
                    if !visited[neighbor] {
                        visited[neighbor] = true;
                        queue.push_back(neighbor);
                    }
                }
            }
            component.sort_unstable();
            components.push(component);
        }
    }
    components
}

/// The ordered seed candidates of one fragment.
///
/// The carrier owns the face's parameterization: on a whole face its centre is
/// the first candidate. On a split face that centre can lie outside the
/// fragment, so the first candidate is an interior point of the fragment's own
/// sub-loop; the sub-loop centroids that fall outside the fragment are dropped.
/// A cell the carrier family does not cover still classifies from the recorded
/// sub-loop centroids (the membership predicate is the closed authored
/// boundary, not a surface-kind branch).
fn seed_candidates(leaf: &LeafSolid, geometry: &FragmentGeometry, split: bool) -> Vec<Point> {
    let mut candidates = Vec::new();
    if split {
        if let Some(seed) = geometry.seed() {
            candidates.push(seed);
        } else if let Some(seed) = interior_seed(leaf, geometry) {
            candidates.push(seed);
        }
        candidates.extend(
            candidate_seeds(geometry)
                .into_iter()
                .filter(|seed| point_in_fragment(*seed, geometry.vertices(), geometry.loops())),
        );
    } else {
        if let Ok(point) = eval_fragment_face(leaf, geometry.provenance(), [0.5, 0.5]) {
            if point.iter().all(|coordinate| coordinate.is_finite()) {
                candidates.push(point);
            }
        }
        candidates.extend(candidate_seeds(geometry));
    }
    candidates
}

/// The candidate seed points of a fragment: the centroid of each recorded
/// sub-loop. They are exact averages of the fragment's authored sub-vertices,
/// so no tolerance interning enters the identity.
fn candidate_seeds(geometry: &FragmentGeometry) -> Vec<Point> {
    let mut seeds = Vec::new();
    let vertices = geometry.vertices();
    for loop_ in geometry.loops() {
        let mut sum = [0.0f64; 3];
        let mut count = 0usize;
        let mut finite = true;
        for &index in loop_ {
            let Some(vertex) = vertices.get(index) else {
                finite = false;
                break;
            };
            if !vertex.iter().all(|coordinate| coordinate.is_finite()) {
                finite = false;
                break;
            }
            for (slot, coordinate) in sum.iter_mut().zip(vertex.iter()) {
                *slot += coordinate;
            }
            count += 1;
        }
        if finite && count > 0 {
            let scale = count as f64;
            seeds.push([sum[0] / scale, sum[1] / scale, sum[2] / scale]);
        }
    }
    seeds
}

/// Strict membership of one point in one closed authored leaf: `Some(true)` or
/// `Some(false)` when the ray parity is certified, `None` when the point lies
/// on the leaf boundary (the parity is undefined there, so the seed is
/// uncertifiable).
fn leaf_membership(point: Point, leaf: &LeafSolid) -> Option<bool> {
    let boundary = leaf.boundary();
    let band = BOUNDARY_BAND * boundary_extent(boundary);
    if point_on_boundary(point, boundary, band) {
        return None;
    }
    Some(ray_parity(point, boundary))
}

/// Whether `point` lies in the closed boundary surface within `band` (a
/// conservative test: the seed is refused if it cannot be strictly placed).
fn point_on_boundary(point: Point, boundary: &LeafBoundary, band: f64) -> bool {
    for face in boundary.faces() {
        let Some(points) = face_points(boundary, face.loop_()) else {
            // @allow(R2-silent-loss): no resolvable loop points means no fan triangle can be near the point; conservative false
            continue;
        };
        let Some(&first) = points.first() else {
            // @allow(R2-silent-loss): an empty loop has no fan; conservative false
            continue;
        };
        let mut index = 1usize;
        while let (Some(&second), Some(&third)) = (points.get(index), points.get(index + 1)) {
            if point_near_triangle(point, first, second, third, band) {
                return true;
            }
            index += 1;
        }
    }
    false
}

/// The odd/even ray parity of one point against the closed boundary's fan
/// triangulation.
fn ray_parity(point: Point, boundary: &LeafBoundary) -> bool {
    let mut hits = 0usize;
    for face in boundary.faces() {
        let Some(points) = face_points(boundary, face.loop_()) else {
            // @allow(R2-silent-loss): no points means no ray hits; conservative parity false
            continue;
        };
        let Some(&first) = points.first() else {
            // @allow(R2-silent-loss): an empty loop contributes no ray hits
            continue;
        };
        let mut index = 1usize;
        while let (Some(&second), Some(&third)) = (points.get(index), points.get(index + 1)) {
            if ray_hits_triangle(point, RAY_DIRECTION, first, second, third) {
                hits += 1;
            }
            index += 1;
        }
    }
    hits % 2 == 1
}

/// The world points of one authored face loop.
fn face_points<'a>(boundary: &'a LeafBoundary, loop_: &'a [usize]) -> Option<Vec<Point>> {
    let mut points = Vec::with_capacity(loop_.len());
    for &index in loop_ {
        points.push(*boundary.vertices().get(index)?);
    }
    Some(points)
}

/// The fragment pieces per `(leaf, face)`: how many fragments share one
/// authored face. A face with more than one piece needs an own-sub-loop seed.
fn fragment_pieces(fragments: &Fragments) -> BTreeMap<(usize, u32), usize> {
    let mut pieces: BTreeMap<(usize, u32), usize> = BTreeMap::new();
    for fragment in fragments.fragments() {
        if let Some(geometry) = fragment.geometry() {
            // @allow(R2-if-let-drop): a geometry-less fragment has no (leaf,face) piece; the census counts pieces only
            *pieces
                .entry((geometry.provenance().leaf(), geometry.provenance().face()))
                .or_insert(0) += 1;
        }
    }
    pieces
}

/// An interior point of a fragment's own outer sub-loop, evaluated back onto
/// the owning face's surface, together with the loop membership check.
///
/// The current centroid of the whole authored face (the pre-G-3 seed) lies
/// outside one piece of every split face. This picks the centroid of the
/// largest interior triangle of the fragment's own sub-loop triangulation, so
/// the point is strictly inside that sub-loop; it removes holes from the
/// candidate set. A point that does not project onto the face is still returned
/// (its membership is decided against the closed authored boundary, never a
/// surface-kind branch), but a projected point is preferred.
fn interior_seed(leaf: &LeafSolid, geometry: &FragmentGeometry) -> Option<Point> {
    let vertices = geometry.vertices();
    let Some(outer) = geometry.loops().first() else {
        return None;
    };
    let points: Vec<Point> = outer
        .iter()
        .filter_map(|index| vertices.get(*index).copied())
        .collect();
    if points.len() != outer.len() {
        return None;
    }
    let triangles = super::nassemble::triangulate_loop(&points);
    let mut best: Option<(f64, Point)> = None;
    for triangle in triangles {
        let (Some(&a), Some(&b), Some(&c)) = (
            points.get(triangle[0]),
            points.get(triangle[1]),
            points.get(triangle[2]),
        ) else {
            continue;
        };
        let area = triangle_area(a, b, c);
        if !area.is_finite() || area <= 0.0 {
            continue;
        }
        let centroid = [
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ];
        if !point_in_fragment(centroid, vertices, geometry.loops()) {
            continue;
        }
        if best.is_none_or(|(current, _)| area > current) {
            best = Some((area, centroid));
        }
    }
    let raw = if let Some((_, point)) = best {
        point
    } else {
        // A degenerate ear-clipping projection (a collinear or nearly planar
        // sliver): fall back to the loop centroid when it is inside.
        let mut sum = [0.0f64; 3];
        for point in &points {
            for (slot, coordinate) in sum.iter_mut().zip(point.iter()) {
                *slot += coordinate;
            }
        }
        let scale = points.len() as f64;
        let centroid = [sum[0] / scale, sum[1] / scale, sum[2] / scale];
        if !point_in_fragment(centroid, vertices, geometry.loops()) {
            return None;
        }
        centroid
    };
    Some(project_seed(leaf, geometry.provenance(), raw).unwrap_or(raw))
}

/// Evaluate one model point back onto the owning authored face, when the exact
/// face surface can be built and inverted. Falls back to the raw point at the
/// call site.
fn project_seed(leaf: &LeafSolid, provenance: super::nary::FaceRef, point: Point) -> Option<Point> {
    let face = super::float_cover::face_surface(leaf, provenance).ok()?;
    let target = Point3::new(point[0], point[1], point[2]);
    let (u, v) = face.surface.search_nearest_parameter(target, None, 20)?;
    let projected = face.surface.subs(u, v);
    let out = [projected.x, projected.y, projected.z];
    out.iter()
        .all(|coordinate| coordinate.is_finite())
        .then_some(out)
}

fn triangle_area(a: Point, b: Point, c: Point) -> f64 {
    let ab = sub(b, a);
    let ac = sub(c, a);
    0.5 * cross(ab, ac)
        .iter()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt()
}

/// Whether a point is inside the fragment's outer sub-loop and outside every
/// hole loop, projected onto the loop's best-fit plane.
pub(crate) fn point_in_fragment(seed: Point, vertices: &[[f64; 3]], loops: &[Vec<usize>]) -> bool {
    let Some(outer) = loops.first() else {
        return false;
    };
    if !point_in_loop(seed, vertices, outer) {
        return false;
    }
    for hole in loops.iter().skip(1) {
        if point_in_loop(seed, vertices, hole) {
            return false;
        }
    }
    true
}

fn point_in_loop(seed: Point, vertices: &[[f64; 3]], loop_: &[usize]) -> bool {
    let points: Vec<Point> = loop_
        .iter()
        .filter_map(|index| vertices.get(*index).copied())
        .collect();
    if points.len() < 3 {
        return false;
    }
    let normal = newell(points.as_slice());
    let drop_axis = {
        let components = [normal[0], normal[1], normal[2]];
        let mut axis = 0usize;
        let mut best = components[0].abs();
        for (candidate, value) in components.iter().enumerate() {
            if value.abs() > best {
                best = value.abs();
                axis = candidate;
            }
        }
        axis
    };
    let project = |point: Point| -> [f64; 2] {
        match drop_axis {
            0 => [point[1], point[2]],
            1 => [point[0], point[2]],
            _ => [point[0], point[1]],
        }
    };
    let seed2 = project(seed);
    let mut inside = false;
    let count = points.len();
    for index in 0..count {
        let (Some(&current), Some(&next)) = (points.get(index), points.get((index + 1) % count))
        // @allow(R2-silent-loss): both indices are bounded by points.len(); the else is unreachable, not a drop
        else {
            continue;
        };
        let a = project(current);
        let b = project(next);
        if (a[1] > seed2[1]) != (b[1] > seed2[1]) {
            let intersection = a[0] + (seed2[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if seed2[0] < intersection {
                inside = !inside;
            }
        }
    }
    inside
}

fn newell(points: &[[f64; 3]]) -> Point {
    let mut normal = [0.0f64; 3];
    let count = points.len();
    for index in 0..count {
        let (Some(a), Some(b)) = (points.get(index), points.get((index + 1) % count)) else {
            // @allow(R2-silent-loss): both indices are bounded by points.len(); the else is unreachable, not a drop
            continue;
        };
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    normal
}

/// Whether two signatures agree on every bit either carries.
fn same_signature(left: &Signature, right: &Signature) -> bool {
    let width = left.width().max(right.width());
    (0..width).all(|bit| left.bit(bit) == right.bit(bit))
}

/// The composition `σ⁻ △ I(F)`.
fn xor_signature(left: &Signature, right: &Signature) -> Signature {
    let width = left.width().max(right.width()).max(64);
    let bits: Vec<bool> = (0..width)
        .map(|bit| left.bit(bit) ^ right.bit(bit))
        .collect();
    Signature::from_bits(&bits)
}

/// The typed uncertifiable seed refusal (R4, §6.3 kind 5).
fn seed_uncertified(fragment: usize, detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::SeedUncertified,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R4-classify".to_string()),
            predicate: Some(format!("fragment {fragment}: {detail}")),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The typed parity refusal (R4, §6.3 kind 4).
fn parity(left: usize, right: usize, detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::ClassificationParity,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R4-classify".to_string()),
            predicate: Some(format!("fragments {left} and {right}: {detail}")),
            ..Evidence::default()
        },
        partial: None,
    }
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Whether `point` is within `band` of the closed triangle, inclusive of its
/// edges and vertices.
fn point_near_triangle(point: Point, a: Point, b: Point, c: Point, band: f64) -> bool {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let normal = cross(ab, ac);
    let normal2 = dot(normal, normal);
    if normal2 <= 0.0 {
        return false;
    }
    let offset = dot(sub(point, a), normal);
    if offset * offset > band * band * normal2 {
        return false;
    }
    let ap = sub(point, a);
    let d00 = dot(ab, ab);
    let d01 = dot(ab, ac);
    let d11 = dot(ac, ac);
    let d20 = dot(ap, ab);
    let d21 = dot(ap, ac);
    let denominator = d00 * d11 - d01 * d01;
    if denominator.abs() <= 0.0 {
        return false;
    }
    let v = (d11 * d20 - d01 * d21) / denominator;
    let w = (d00 * d21 - d01 * d20) / denominator;
    let u = 1.0 - v - w;
    u >= -BOUNDARY_SLACK && v >= -BOUNDARY_SLACK && w >= -BOUNDARY_SLACK
}

/// Moller-Trumbore ray/triangle intersection (a strictly positive hit).
fn ray_hits_triangle(origin: Point, direction: Point, a: Point, b: Point, c: Point) -> bool {
    let edge1 = sub(b, a);
    let edge2 = sub(c, a);
    let h = cross(direction, edge2);
    let determinant = dot(edge1, h);
    if determinant.abs() <= RAY_DETERMINANT_FLOOR {
        return false;
    }
    let inverse = 1.0 / determinant;
    let s = sub(origin, a);
    let u = inverse * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross(s, edge1);
    let v = inverse * dot(direction, q);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let t = inverse * dot(edge2, q);
    t > RAY_DETERMINANT_FLOOR
}

// ---------------------------------------------------------------------------
// GM-1: the non-refusing classifier census (measurement only).
//
// The production `nary_classify` above stops at the first parity disagreement.
// This census runs the identical seed rule and the identical adjacency rule
// without refusing, so every fragment's side signature and every disagreeing
// adjacent pair can be itemized. It reads the same private helpers; it never
// changes a production value.
// ---------------------------------------------------------------------------

/// The non-refusing seed census of one fragment.
#[derive(Clone, Debug, PartialEq)]
pub struct FragmentSeedCensus {
    /// The fragment index in R3 order.
    pub fragment: usize,
    /// The owning leaf.
    pub owner: usize,
    /// The owning authored face.
    pub face: u32,
    /// Every candidate seed, in the production order (face centre first, then
    /// the recorded sub-loop centroids).
    pub candidates: Vec<Point>,
    /// The index of the first candidate the production rule would certify.
    pub chosen: Option<usize>,
    /// The chosen seed point.
    pub seed: Option<Point>,
    /// Whether a certified seed was found at all.
    pub certified: bool,
    /// The `σ⁻` side signature, when a seed certified.
    pub minus: Option<Signature>,
    /// The `σ⁺` side signature, when a seed certified.
    pub plus: Option<Signature>,
    /// The incident-leaf indicator `I(F)`.
    pub incident: Signature,
    /// Whether the fragment's recorded incident indicator agrees with its
    /// provenance.
    pub incident_agrees: bool,
    /// Whether the chosen seed lies inside the fragment's own sub-loop (I2).
    pub inside_own_loop: bool,
}

/// The non-refusing adjacency census of one undirected 1-cell pair.
#[derive(Clone, Debug, PartialEq)]
pub struct AdjacencyCensus {
    /// The first fragment of the pair.
    pub left: usize,
    /// The second fragment of the pair.
    pub right: usize,
    /// The shared undirected 1-cell identity `(lo, hi)` with `lo < hi`.
    pub shared: (u64, u64),
    /// The R2 source of the shared 1-cell.
    pub source: CellSegmentSource,
    /// Whether `σ⁻` disagrees.
    pub minus_disagrees: bool,
    /// Whether `σ⁺` disagrees.
    pub plus_disagrees: bool,
    /// Whether this is an authored-edge pair whose sides disagree (the T3
    /// refusal condition). Arc pairs are excluded from same-side adjacency.
    pub disagrees: bool,
    /// For an arc 1-cell, whether exactly the other operand's bit flips across
    /// it (the stronger invariant R4 checks separately).
    pub arc_flip_ok: Option<bool>,
}

/// The whole non-refusing R4 census.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassifierCensus {
    /// One row per fragment, index-aligned with `Fragments`.
    pub fragments: Vec<FragmentSeedCensus>,
    /// Every adjacent pair found by the census adjacency rule.
    pub pairs: Vec<AdjacencyCensus>,
}

/// Runs the pre-G-3A per-fragment seed rule and the shared 1-cell adjacency
/// rule without refusing, recording every candidate, the chosen seed, both
/// side signatures and every pair.
///
/// The seed formulas are the RZ-38 per-fragment rule: the first candidate is
/// `eval_fragment_face(leaf, provenance, [0.5, 0.5])` when it is finite, then
/// the centroid of every recorded sub-loop; a candidate is accepted when
/// [`leaf_membership`] certifies it against every other leaf. Adjacency is the
/// shared 1-cell rule. This is the GM-1 measurement; production
/// [`nary_classify`] propagates T3 labels instead. Nothing here decides; the
/// census only reports.
pub fn classify_census(fragments: &Fragments, leaves: &[LeafSolid]) -> ClassifierCensus {
    let pieces = fragment_pieces(fragments);
    let mut rows: Vec<FragmentSeedCensus> = Vec::with_capacity(fragments.len());
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let mut row = FragmentSeedCensus {
            fragment: index,
            owner: 0,
            face: 0,
            candidates: Vec::new(),
            chosen: None,
            seed: None,
            certified: false,
            minus: None,
            plus: None,
            incident: Signature::default(),
            incident_agrees: true,
            inside_own_loop: false,
        };
        let Some(geometry) = fragment.geometry() else {
            rows.push(row);
            continue;
        };
        let owner = geometry.provenance().leaf();
        row.owner = owner;
        row.face = geometry.provenance().face();
        let Some(leaf) = leaves.get(owner) else {
            rows.push(row);
            continue;
        };
        let split = pieces
            .get(&(owner, geometry.provenance().face()))
            .is_some_and(|count| *count > 1);
        let candidates = seed_candidates(leaf, geometry, split);
        row.candidates = candidates.clone();
        let incident = incident_signature(leaves.len(), owner);
        row.incident_agrees = same_signature(fragment.incident(), &incident);
        row.incident = incident.clone();
        let (minus, chosen) = seed_signature_census(owner, &candidates, leaves);
        if let Some(minus) = minus {
            row.chosen = chosen;
            row.seed = chosen.and_then(|slot| candidates.get(slot).copied());
            row.certified = true;
            row.inside_own_loop = row
                .seed
                .is_some_and(|seed| point_in_fragment(seed, geometry.vertices(), geometry.loops()));
            row.plus = Some(xor_signature(&minus, &incident));
            row.minus = Some(minus);
        }
        rows.push(row);
    }

    let mut pairs = Vec::new();
    for (left, right, shared, source) in adjacency_pairs_with_key(fragments) {
        let (Some(a), Some(b)) = (rows.get(left), rows.get(right)) else {
            continue;
        };
        let minus_disagrees = match (a.minus.as_ref(), b.minus.as_ref()) {
            (Some(left), Some(right)) => !same_signature(left, right),
            _ => false,
        };
        let plus_disagrees = match (a.plus.as_ref(), b.plus.as_ref()) {
            (Some(left), Some(right)) => !same_signature(left, right),
            _ => false,
        };
        let same_side = source == CellSegmentSource::FaceBoundary;
        let arc_flip_ok = (source == CellSegmentSource::Trace).then(|| {
            matches!(
                (a.minus.as_ref(), b.minus.as_ref()),
                (Some(left), Some(right))
                    if arc_flip_holds(left, right, a.owner, leaves.len())
            )
        });
        pairs.push(AdjacencyCensus {
            left,
            right,
            shared,
            source,
            minus_disagrees,
            plus_disagrees,
            disagrees: same_side && (minus_disagrees || plus_disagrees),
            arc_flip_ok,
        });
    }
    ClassifierCensus {
        fragments: rows,
        pairs,
    }
}

/// Whether two fragments separated by an intersection arc differ in exactly the
/// other operand's membership bit (the owner bit and every other bit agree).
fn arc_flip_holds(left: &Signature, right: &Signature, owner: usize, leaves: usize) -> bool {
    (0..leaves).all(|bit| {
        if bit == owner {
            left.bit(bit) == right.bit(bit)
        } else {
            left.bit(bit) != right.bit(bit)
        }
    })
}

/// The census form of the per-fragment seed rule: the first certifying
/// candidate and its side signature, or `None` when no candidate certifies.
fn seed_signature_census(
    owner: usize,
    candidates: &[Point],
    leaves: &[LeafSolid],
) -> (Option<Signature>, Option<usize>) {
    for (slot, &seed) in candidates.iter().enumerate() {
        let mut bits: Vec<bool> = Vec::with_capacity(leaves.len());
        let mut certified = true;
        for (index, leaf) in leaves.iter().enumerate() {
            if index == owner {
                bits.push(true);
                continue;
            }
            match leaf_membership(seed, leaf) {
                Some(inside) => bits.push(inside),
                None => {
                    certified = false;
                    break;
                }
            }
        }
        if certified {
            return (Some(Signature::from_bits(&bits)), Some(slot));
        }
    }
    (None, None)
}

/// The census adjacency rule, additionally returning the shared identity.
fn adjacency_pairs_with_key(
    fragments: &Fragments,
) -> Vec<(usize, usize, (u64, u64), CellSegmentSource)> {
    let mut uses: BTreeMap<(usize, u64, u64), Vec<(usize, CellSegmentSource)>> = BTreeMap::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            // @allow(R2-silent-loss): a geometry-less fragment carries no cells; census adjacency skips it
            continue;
        };
        let owner = geometry.provenance().leaf();
        for ((from, to), source) in geometry
            .edges()
            .into_iter()
            .zip(geometry.edge_sources().iter().copied())
        {
            if from == to {
                continue;
            }
            let key = if from < to {
                (owner, from, to)
            } else {
                (owner, to, from)
            };
            uses.entry(key).or_default().push((index, source));
        }
    }
    let mut pairs = Vec::new();
    for (key, members) in uses {
        if members.len() != 2 {
            continue;
        }
        if let (Some(&(left, left_source)), Some(&(right, right_source))) =
            (members.first(), members.get(1))
        {
            if left != right {
                let source = if left_source == CellSegmentSource::Trace
                    || right_source == CellSegmentSource::Trace
                {
                    CellSegmentSource::Trace
                } else {
                    CellSegmentSource::FaceBoundary
                };
                pairs.push((left, right, (key.1, key.2), source));
            }
        }
    }
    pairs
}

// ---------------------------------------------------------------------------
// GM-3: the non-refusing conflict site census (measurement only).
//
// Production `nary_classify` stops at the first parity disagreement. This
// census runs the same seed and propagation rules, records every fragment's
// parent edge, and reports the two propagation paths that meet at the first
// conflict together with the labels on both sides. It also reruns propagation
// with the offending 1-cell excluded (the alternate branch) so the at-risk
// area can be bounded. Nothing here decides and nothing here is promoted.
// ---------------------------------------------------------------------------

/// One propagation step of a conflict path: the fragment reached and the
/// undirected 1-cell crossed to reach it.
#[derive(Clone, Debug, PartialEq)]
pub struct ConflictStep {
    /// The reached fragment index (R3 order).
    pub fragment: usize,
    /// The owning leaf of that fragment.
    pub leaf: usize,
    /// The owning authored face of that fragment.
    pub face: u32,
    /// The crossed undirected 1-cell identity `(lo, hi)` with `lo < hi`.
    pub crossed_cell: (u64, u64),
    /// The 1-cell kind (`trace` or `authored`).
    pub kind: &'static str,
}

/// The first T3 cycle conflict, itemized without refusing.
#[derive(Clone, Debug, PartialEq)]
pub struct ConflictSite {
    /// The fragment whose label was being propagated.
    pub left: usize,
    /// The adjacent fragment whose existing label disagrees.
    pub right: usize,
    /// The leaf owning `left`.
    pub left_leaf: usize,
    /// The face owning `left`.
    pub left_face: u32,
    /// The leaf owning `right`.
    pub right_leaf: usize,
    /// The face owning `right`.
    pub right_face: u32,
    /// The conflicting undirected 1-cell identity.
    pub cell: (u64, u64),
    /// The 1-cell kind.
    pub kind: &'static str,
    /// The seed fragment at the start of the left path.
    pub left_root: usize,
    /// The seed fragment at the start of the right path.
    pub right_root: usize,
    /// The propagation steps from the left seed to `left`.
    pub path_left: Vec<ConflictStep>,
    /// The propagation steps from the right seed to `right`.
    pub path_right: Vec<ConflictStep>,
    /// The labels on `left` before crossing the conflict cell.
    pub left_labels: Vec<Option<bool>>,
    /// The labels already present on `right`.
    pub right_labels: Vec<Option<bool>>,
    /// The labels the left propagation would assign to `right`.
    pub incoming_labels: Vec<Option<bool>>,
}

/// The whole non-refusing R4 conflict census.
#[derive(Clone, Debug, PartialEq)]
pub struct ConflictCensus {
    /// The first conflict, or `None` when the propagation is consistent.
    pub conflict: Option<ConflictSite>,
    /// The number of fragments.
    pub fragments: usize,
    /// The number of certified seeds.
    pub seeds: usize,
    /// The number of leaf components.
    pub components: usize,
    /// The labels reached before the conflict (partial when a conflict exists).
    pub labels: Vec<Vec<Option<bool>>>,
    /// The labels reached with the conflicting 1-cell excluded.
    pub alternate_labels: Vec<Vec<Option<bool>>>,
    /// The number of leaves.
    pub leaves: usize,
}

#[derive(Clone, Copy, Debug)]
struct ParentEdge {
    parent: usize,
    cell: (u64, u64),
    kind: EdgeKind,
}

struct PendingConflict {
    left: usize,
    right: usize,
    cell: (u64, u64),
    kind: EdgeKind,
    incoming: Vec<Option<bool>>,
}

fn conflict_face(fragments: &Fragments, index: usize) -> u32 {
    fragments
        .get(index)
        .and_then(|fragment| fragment.geometry())
        .map_or(0, |geometry| geometry.provenance().face())
}

#[allow(clippy::too_many_arguments)]
fn propagate_with_parents(
    fragments: &Fragments,
    leaves: &[LeafSolid],
    owners: &[usize],
    adjacency: &[Vec<GraphEdge>],
    components: &[Vec<usize>],
    enclosures: &[Option<[[f64; 3]; 2]>],
    exclude: Option<(usize, u64, u64)>,
) -> (
    Vec<Vec<Option<bool>>>,
    Vec<Option<ParentEdge>>,
    Vec<(usize, usize)>,
    Option<PendingConflict>,
) {
    let leaf_count = leaves.len();
    let mut labels: Vec<Vec<Option<bool>>> = Vec::with_capacity(fragments.len());
    for &owner in owners {
        let mut bits = vec![None; leaf_count];
        if let Some(bit) = bits.get_mut(owner) {
            *bit = Some(true);
        }
        labels.push(bits);
    }
    let mut parents: Vec<Option<ParentEdge>> = vec![None; fragments.len()];
    let mut seeds: Vec<(usize, usize)> = Vec::new();
    for (component_index, component) in components.iter().enumerate() {
        let Some(&first) = component.first() else {
            continue;
        };
        let owner = *owners.get(first).unwrap_or(&0);
        for other in 0..leaf_count {
            if other == owner {
                continue;
            }
            let Some(enclosure) = enclosures.get(other).copied().flatten() else {
                continue;
            };
            let mut chosen = None;
            for &fragment in component {
                let Some(geometry) = fragments // @allow(R2-silent-loss): a geometry-less fragment is not a seed candidate; a missing seed is handled typed at 1266
                    .get(fragment)
                    .and_then(|fragment| fragment.geometry())
                else {
                    continue;
                };
                let face = geometry.provenance().face() as usize;
                let Some(own) = leaves // @allow(R2-silent-loss): a missing own bbox cannot prove disjointness; the candidate is skipped
                    .get(owner)
                    .and_then(|leaf| leaf.boundary().face_bbox(face))
                else {
                    continue;
                };
                if disjoint_enclosures(own, enclosure) {
                    chosen = Some(fragment);
                    break;
                }
            }
            let Some(fragment) = chosen else {
                let _ = component_index;
                continue;
            };
            if let Some(bit) = labels[fragment].get_mut(other) {
                if *bit == Some(true) {
                    continue;
                }
                *bit = Some(false);
            }
            seeds.push((fragment, other));
        }
    }

    let mut queue: VecDeque<usize> = seeds.iter().map(|&(fragment, _)| fragment).collect();
    while let Some(fragment) = queue.pop_front() {
        let source = labels[fragment].clone();
        let owner = *owners.get(fragment).unwrap_or(&0);
        for &(neighbor, kind, cell, partner) in adjacency.get(fragment).into_iter().flatten() {
            if exclude == Some((owner, cell.0, cell.1)) {
                continue;
            }
            let flip = trace_flip(kind, partner, owner, leaf_count);
            let incoming: Vec<Option<bool>> = source
                .iter()
                .enumerate()
                .map(|(bit, value)| {
                    value.map(|inside| if flip == Some(bit) { !inside } else { inside })
                })
                .collect();
            let mut changed = false;
            for (bit, value) in incoming.iter().enumerate() {
                let Some(value) = value else {
                    continue;
                };
                match labels[neighbor][bit] {
                    Some(existing) if existing != *value => {
                        return (
                            labels,
                            parents,
                            seeds,
                            Some(PendingConflict {
                                left: fragment,
                                right: neighbor,
                                cell,
                                kind,
                                incoming,
                            }),
                        );
                    }
                    None => {
                        labels[neighbor][bit] = Some(*value);
                        changed = true;
                    }
                    Some(_) => {}
                }
            }
            if changed {
                if parents[neighbor].is_none() {
                    parents[neighbor] = Some(ParentEdge {
                        parent: fragment,
                        cell,
                        kind,
                    });
                }
                queue.push_back(neighbor);
            }
        }
    }
    (labels, parents, seeds, None)
}

fn conflict_path(
    fragments: &Fragments,
    owners: &[usize],
    parents: &[Option<ParentEdge>],
    start: usize,
) -> (usize, Vec<ConflictStep>) {
    let mut steps = Vec::new();
    let mut node = start;
    let mut guard = 0usize;
    while let Some(edge) = parents.get(node).copied().flatten() {
        steps.push(ConflictStep {
            fragment: node,
            leaf: *owners.get(node).unwrap_or(&0),
            face: conflict_face(fragments, node),
            crossed_cell: edge.cell,
            kind: edge.kind.label(),
        });
        node = edge.parent;
        guard += 1;
        if guard > fragments.len() + 1 {
            break;
        }
    }
    steps.reverse();
    let root = node;
    (root, steps)
}

/// Runs the production R4 seed and propagation rule without refusing, records
/// every fragment's parent edge, and reports the first T3 cycle conflict and
/// the two paths that meet there.
pub fn nary_conflict_census(fragments: &Fragments, leaves: &[LeafSolid]) -> ConflictCensus {
    let leaf_count = leaves.len();
    let mut owners: Vec<usize> = Vec::with_capacity(fragments.len());
    for fragment in fragments.fragments() {
        owners.push(
            fragment
                .geometry()
                .map_or(0, |geometry| geometry.provenance().leaf()),
        );
    }
    let (adjacency, _authored, _trace, _unpaired) = fragment_graph(fragments);
    let enclosures: Vec<Option<[[f64; 3]; 2]>> = leaves.iter().map(leaf_enclosure).collect();
    let components = fragment_components(&owners, &adjacency, leaf_count);
    let (labels, parents, seeds, pending) = propagate_with_parents(
        fragments,
        leaves,
        &owners,
        &adjacency,
        &components,
        &enclosures,
        None,
    );

    let Some(pending) = pending else {
        return ConflictCensus {
            conflict: None,
            fragments: fragments.len(),
            seeds: seeds.len(),
            components: components.len(),
            alternate_labels: labels.clone(),
            labels,
            leaves: leaf_count,
        };
    };

    let (left_root, path_left) = conflict_path(fragments, &owners, &parents, pending.left);
    let (right_root, path_right) = conflict_path(fragments, &owners, &parents, pending.right);
    let left_leaf = *owners.get(pending.left).unwrap_or(&0);
    let right_leaf = *owners.get(pending.right).unwrap_or(&0);
    let site = ConflictSite {
        left: pending.left,
        right: pending.right,
        left_leaf,
        left_face: conflict_face(fragments, pending.left),
        right_leaf,
        right_face: conflict_face(fragments, pending.right),
        cell: pending.cell,
        kind: pending.kind.label(),
        left_root,
        right_root,
        path_left,
        path_right,
        left_labels: labels.get(pending.left).cloned().unwrap_or_default(),
        right_labels: labels.get(pending.right).cloned().unwrap_or_default(),
        incoming_labels: pending.incoming,
    };
    let (alternate_labels, _parents, _seeds, _none) = propagate_with_parents(
        fragments,
        leaves,
        &owners,
        &adjacency,
        &components,
        &enclosures,
        Some((left_leaf, pending.cell.0, pending.cell.1)),
    );
    ConflictCensus {
        conflict: Some(site),
        fragments: fragments.len(),
        seeds: seeds.len(),
        components: components.len(),
        labels,
        alternate_labels,
        leaves: leaf_count,
    }
}

#[cfg(test)]
mod trace1_tests;

#[cfg(test)]
mod tests {
    use super::{leaf_membership, nary_classify, point_near_triangle, same_signature};
    use crate::boolean::boolfn::Signature;
    use crate::boolean::nary::{
        tetra_boundary_for_tests, CellSegmentSource, FaceRef, FragmentGeometry, LeafSolid,
    };
    use crate::boolean::select::{Fragment, Fragments};
    use truck_epistemics::realize::{CauseInfo, RefusalKind};

    use super::trace1_tests::box_boundary;

    fn cell_sources(groups: &[(CellSegmentSource, usize)]) -> Vec<CellSegmentSource> {
        let mut sources = Vec::new();
        for &(source, count) in groups {
            sources.extend(std::iter::repeat(source).take(count));
        }
        sources
    }

    fn authored(count: usize) -> Vec<CellSegmentSource> {
        cell_sources(&[(CellSegmentSource::FaceBoundary, count)])
    }

    fn trace(count: usize) -> Vec<CellSegmentSource> {
        cell_sources(&[(CellSegmentSource::Trace, count)])
    }

    fn fragment(
        owner: usize,
        leaves: usize,
        face: u32,
        coords: &[[f64; 3]],
        loops: Vec<Vec<usize>>,
        ids: &[u64],
        sources: &[CellSegmentSource],
    ) -> Fragment {
        let partners = vec![None; sources.len()];
        let Some(geometry) = FragmentGeometry::from_parts_with_sources_and_partners(
            FaceRef::new(owner, face),
            0,
            coords.to_vec(),
            loops,
            ids.to_vec(),
            sources.to_vec(),
            partners,
        ) else {
            unreachable!("an audited cell geometry");
        };
        let mut bits = vec![false; leaves];
        if let Some(bit) = bits.get_mut(owner) {
            *bit = true;
        }
        Fragment::certified(Signature::from_bits(&bits), geometry)
    }

    #[test]
    fn r4_propagates_one_far_seed_across_a_notch_cut() {
        let leaves = vec![
            LeafSolid::from_boundary(10, box_boundary([-1.0, -1.0, 0.0], [1.0, 1.0, 2.0])),
            LeafSolid::from_boundary(11, box_boundary([-0.5, -0.5, 1.0], [0.5, 0.5, 3.0])),
        ];
        let coords0 = [
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
            [-1.0, -1.0, 2.0],
            [1.0, -1.0, 2.0],
            [1.0, 1.0, 2.0],
            [-1.0, 1.0, 2.0],
            [-0.5, -0.5, 2.0],
            [0.5, -0.5, 2.0],
            [0.5, 0.5, 2.0],
            [-0.5, 0.5, 2.0],
        ];
        let ids0 = [0, 1, 2, 3, 4, 5, 6, 7, 100, 101, 102, 103];
        let bottom = fragment(
            0,
            2,
            0,
            &coords0,
            vec![vec![0, 3, 2, 1]],
            &ids0,
            &authored(4),
        );
        let side = fragment(
            0,
            2,
            5,
            &coords0,
            vec![vec![3, 0, 4, 7]],
            &ids0,
            &authored(4),
        );
        let ring = fragment(
            0,
            2,
            1,
            &coords0,
            vec![vec![4, 5, 6, 7], vec![8, 9, 10, 11]],
            &ids0,
            &cell_sources(&[
                (CellSegmentSource::FaceBoundary, 4),
                (CellSegmentSource::Trace, 4),
            ]),
        );
        let inside = fragment(
            0,
            2,
            1,
            &coords0,
            vec![vec![8, 9, 10, 11]],
            &ids0,
            &trace(4),
        );

        let coords1 = [
            [-0.5, -0.5, 1.0],
            [0.5, -0.5, 1.0],
            [0.5, 0.5, 1.0],
            [-0.5, 0.5, 1.0],
            [-0.5, -0.5, 3.0],
            [0.5, -0.5, 3.0],
            [0.5, 0.5, 3.0],
            [-0.5, 0.5, 3.0],
            [-0.5, -0.5, 2.0],
            [0.5, -0.5, 2.0],
        ];
        let ids1 = [0, 1, 2, 3, 4, 5, 6, 7, 200, 201];
        let top = fragment(
            1,
            2,
            1,
            &coords1,
            vec![vec![4, 5, 6, 7]],
            &ids1,
            &authored(4),
        );
        let upper = fragment(
            1,
            2,
            2,
            &coords1,
            vec![vec![4, 5, 9, 8]],
            &ids1,
            &cell_sources(&[
                (CellSegmentSource::FaceBoundary, 3),
                (CellSegmentSource::Trace, 1),
            ]),
        );
        let lower = fragment(
            1,
            2,
            2,
            &coords1,
            vec![vec![8, 9, 1, 0]],
            &ids1,
            &cell_sources(&[
                (CellSegmentSource::Trace, 1),
                (CellSegmentSource::FaceBoundary, 3),
            ]),
        );
        let bottom1 = fragment(
            1,
            2,
            0,
            &coords1,
            vec![vec![0, 3, 2, 1]],
            &ids1,
            &authored(4),
        );

        let fragments =
            Fragments::new(vec![bottom, side, ring, inside, top, upper, lower, bottom1]);
        let signatures = nary_classify(&fragments, &leaves).expect("the notch cut classifies");

        let points = [
            [0.0, 0.0, 0.0],
            [-1.0, 0.0, 1.0],
            [0.8, 0.0, 2.0],
            [0.0, 0.0, 2.0],
            [0.0, 0.0, 3.0],
            [0.0, -0.5, 2.5],
            [0.0, -0.5, 1.5],
            [0.0, 0.0, 1.0],
        ];
        for (index, point) in points.into_iter().enumerate() {
            let owner = usize::from(index >= 4);
            let other = 1 - owner;
            let inside = leaf_membership(point, &leaves[other])
                .expect("the sample point is off the other leaf's boundary");
            let signature = signatures.get(index).expect("one signature per fragment");
            assert!(
                signature.minus().bit(owner),
                "fragment {index} owns its leaf"
            );
            assert_eq!(signature.minus().bit(other), inside, "fragment {index}");
        }
    }

    #[test]
    fn r4_flips_the_partner_bit_across_an_arc_cell() {
        let leaves = vec![
            LeafSolid::from_boundary(20, box_boundary([-1.0, -1.0, 0.0], [1.0, 1.0, 2.0])),
            LeafSolid::from_boundary(21, box_boundary([0.8, 0.8, 1.5], [0.9, 0.9, 2.5])),
        ];
        let coords0 = [
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ];
        let ids0 = [0, 1, 2, 3];
        let far = fragment(
            0,
            2,
            0,
            &coords0,
            vec![vec![0, 1, 2, 3]],
            &ids0,
            &cell_sources(&[
                (CellSegmentSource::FaceBoundary, 2),
                (CellSegmentSource::Trace, 1),
                (CellSegmentSource::FaceBoundary, 1),
            ]),
        );
        let coords1 = [
            [1.0, 1.0, 2.0],
            [1.0, 2.0, 2.0],
            [2.0, 2.0, 2.0],
            [2.0, 1.0, 2.0],
        ];
        let ids1 = [2, 3, 4, 5];
        let near = fragment(
            0,
            2,
            1,
            &coords1,
            vec![vec![0, 1, 2, 3]],
            &ids1,
            &cell_sources(&[
                (CellSegmentSource::Trace, 1),
                (CellSegmentSource::FaceBoundary, 3),
            ]),
        );
        let fragments = Fragments::new(vec![far, near]);
        let signatures = nary_classify(&fragments, &leaves).expect("the arc pair classifies");
        let first = signatures.get(0).expect("first signature");
        let second = signatures.get(1).expect("second signature");
        assert!(first.minus().bit(0));
        assert!(second.minus().bit(0));
        assert!(!first.minus().bit(1));
        assert!(second.minus().bit(1));
        assert_eq!(first.minus().bit(0), second.minus().bit(0));
        assert_ne!(first.minus().bit(1), second.minus().bit(1));
    }

    #[test]
    fn r4_decides_an_inconsistent_cycle_by_direct_membership() {
        // G-3A (2026-11-13): a T3 parity cycle no longer refuses the row. The
        // conflicting fragments are classified by the direct membership test
        // at their own samples (FloatDecided); here every sample is far
        // outside leaf 1, so the conflict resolves.
        let leaves = vec![
            LeafSolid::from_boundary(30, box_boundary([-1.0, -1.0, 0.0], [1.0, 1.0, 2.0])),
            LeafSolid::from_boundary(31, box_boundary([10.0, 10.0, 10.0], [11.0, 11.0, 11.0])),
        ];
        let coords = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.2, 0.2, 0.0],
        ];
        let ids = [0, 1, 2, 100];
        let first = fragment(0, 2, 0, &coords, vec![vec![0, 1, 3]], &ids, &authored(3));
        let second = fragment(
            0,
            2,
            0,
            &coords,
            vec![vec![1, 2, 3]],
            &ids,
            &cell_sources(&[
                (CellSegmentSource::FaceBoundary, 1),
                (CellSegmentSource::Trace, 1),
                (CellSegmentSource::FaceBoundary, 1),
            ]),
        );
        let third = fragment(
            0,
            2,
            0,
            &coords,
            vec![vec![2, 0, 3]],
            &ids,
            &cell_sources(&[
                (CellSegmentSource::FaceBoundary, 2),
                (CellSegmentSource::Trace, 1),
            ]),
        );
        let fragments = Fragments::new(vec![first, second, third]);
        let classified = nary_classify(&fragments, &leaves);
        assert!(
            classified.is_ok(),
            "the direct fallback decides the cycle: {:?}",
            classified.err().map(|cause| cause.evidence().predicate)
        );
    }

    #[test]
    fn r4_refuses_trace_cells_when_more_than_two_leaves() {
        let leaves = vec![
            LeafSolid::from_boundary(40, box_boundary([-1.0, -1.0, 0.0], [1.0, 1.0, 2.0])),
            LeafSolid::from_boundary(41, box_boundary([10.0, 10.0, 10.0], [11.0, 11.0, 11.0])),
            LeafSolid::from_boundary(42, box_boundary([20.0, 20.0, 20.0], [21.0, 21.0, 21.0])),
        ];
        let coords0 = [
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ];
        let ids0 = [0, 1, 2, 3];
        let far = fragment(
            0,
            3,
            0,
            &coords0,
            vec![vec![0, 1, 2, 3]],
            &ids0,
            &cell_sources(&[
                (CellSegmentSource::FaceBoundary, 2),
                (CellSegmentSource::Trace, 1),
                (CellSegmentSource::FaceBoundary, 1),
            ]),
        );
        let coords1 = [
            [1.0, 1.0, 2.0],
            [1.0, 2.0, 2.0],
            [2.0, 2.0, 2.0],
            [2.0, 1.0, 2.0],
        ];
        let ids1 = [2, 3, 4, 5];
        let near = fragment(
            0,
            3,
            1,
            &coords1,
            vec![vec![0, 1, 2, 3]],
            &ids1,
            &cell_sources(&[
                (CellSegmentSource::Trace, 1),
                (CellSegmentSource::FaceBoundary, 3),
            ]),
        );
        let fragments = Fragments::new(vec![far, near]);
        let cause = match nary_classify(&fragments, &leaves) {
            Err(cause) => cause,
            Ok(_) => unreachable!("n>2 trace must refuse"),
        };
        assert_eq!(cause.kind(), RefusalKind::SeedUncertified);
        let detail = cause.evidence().predicate.unwrap_or_default();
        assert!(
            detail.contains("needs the partner leaf on trace 1-cells")
                && detail.contains("partnerless_edges="),
            "{detail}"
        );
    }

    #[test]
    fn ray_membership_is_strict_inside_outside() {
        let leaf = LeafSolid::from_boundary(5, tetra_boundary_for_tests());
        assert_eq!(leaf_membership([0.2, 0.2, 0.2], &leaf), Some(true));
        assert_eq!(leaf_membership([2.0, 2.0, 2.0], &leaf), Some(false));
        // A point on the authored boundary is uncertifiable, never guessed.
        assert_eq!(leaf_membership([0.5, 0.5, 0.0], &leaf), None);
    }

    #[test]
    fn triangle_proximity_is_inclusive_of_edges_and_interior() {
        let band = 1.0e-9;
        let a = [0.0, 0.0, 0.0];
        let b = [1.0, 0.0, 0.0];
        let c = [0.0, 1.0, 0.0];
        assert!(point_near_triangle([0.2, 0.2, 0.0], a, b, c, band));
        assert!(point_near_triangle([0.5, 0.0, 0.0], a, b, c, band));
        assert!(!point_near_triangle([0.2, 0.2, 0.1], a, b, c, band));
    }

    #[test]
    fn signature_difference_is_bit_exact() {
        assert!(same_signature(
            &Signature::from_bits(&[true, false]),
            &Signature::from_bits(&[true, false])
        ));
        assert!(!same_signature(
            &Signature::from_bits(&[true, false]),
            &Signature::from_bits(&[true, true])
        ));
    }
}
