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

// C2 Tolerance Category Audit (4 distinct uncertainty types — never conflate):
// 1. Algebraic predicate slack (`BOUNDARY_SLACK = 1e-9`, `RAY_DETERMINANT_FLOOR = 1e-12`):
//    dimensionless barycentric/determinant floors guarding division-by-zero in ray hits.
// 2. Coincident-surface band (`COINCIDENT_BAND = 1e-9 * extent`, floored by the exact band of the coordinates):
//    exact-carrier geometric coincidence between independently placed faces.
// 3. Tier-1 conservative mesh-chord clearance (`10 * tau_in = 1.0 mm`, `thin < tau_in`):
//    guards against faceted chord sag on coarse polygons when propagating via neighbors.
// 4. Tier-2 exact-surface clearance (`TIER2_CLEARANCE_REL * extent`, floor `1e-6`):
//    invoked ONLY when Tier-1 neighbor voting leaves undecided bits on small features
//    (e.g., 0.5 mm O-ring torus grooves where every fragment sits inside 1.0 mm);
//    safe because `membership::on_surface` evaluates exact rational surfaces, not chords.

/// Relative Tier-2 exact-surface clearance band (C2 clearance escalation).
const TIER2_CLEARANCE_REL: f64 = 1.0e-5;

/// Single-owner Tier-2 exact-surface clearance for an `(owner, other)` leaf pair.
///
/// Uses [`super::incidence::ExactBand`] when both leaves are all-planar so
/// sub-clearance planar gaps are not swallowed by `TIER2_CLEARANCE_REL * extent`,
/// and preserves `TIER2_CLEARANCE_REL * extent` on curved leaf pairs.
fn tier2_clearance(
    extent: f64,
    arith: super::incidence::ArithmeticBound,
    both_planar: bool,
) -> f64 {
    if both_planar {
        super::incidence::ExactBand::from_span(extent)
            .with_arithmetic(arith)
            .max(1.0e-12 * extent) // H-3: dimensionless relative arithmetic floor
    } else {
        (TIER2_CLEARANCE_REL * extent)
            .max(arith.as_f64())
            .max(1.0e-12 * extent) // H-3: dimensionless relative arithmetic floor
    }
}

/// One side signature per arrangement 2-cell (T3).
///
/// Seeds every fragment from single-leaf membership over its recorded sub-loop,
/// proves the composition signature and the adjacency cycle parity, and returns
/// the `Signatures` view R5 consumes unchanged.
// @theorem T3
pub fn nary_classify(fragments: &Fragments, leaves: &[LeafSolid]) -> Result<Signatures, Cause> {
    super::incidence::with_leaves_extent(leaves, || nary_classify_inner(fragments, leaves))
}

fn nary_classify_inner(fragments: &Fragments, leaves: &[LeafSolid]) -> Result<Signatures, Cause> {
    let leaf_count = leaves.len();
    let classify_clock = std::time::Instant::now();
    let classify_timing = super::diag::on("LOOK_TABLE_TIMING");
    let lap = |what: &str| {
        if classify_timing {
            eprintln!(
                "CLASSIFYTIME before {what} {:.1} ms",
                classify_clock.elapsed().as_secs_f64() * 1e3
            );
        }
    };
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

    // Region of interest: a fragment of a pruned face lies outside an implied
    // leaf, so `f` is false on it; its bits are decided below and no bit is
    // carried across a 1-cell to or from it.
    let roi_mask = super::roi::current();
    let pruned: Vec<bool> = fragments
        .fragments()
        .iter()
        .map(|fragment| {
            roi_mask.as_ref().is_some_and(|mask| {
                fragment.geometry().is_some_and(|geometry| {
                    mask.pruned(geometry.provenance().leaf(), geometry.provenance().face())
                })
            })
        })
        .collect();
    let any_pruned = pruned.iter().any(|&flag| flag);

    lap("fragment_graph");
    let FragmentGraphOutput {
        adjacency,
        authored_edges,
        trace_edges,
        unpaired_cells,
        also_cells,
        also_flips,
    } = fragment_graph_and_partner_sets(
        fragments,
        if any_pruned { &pruned } else { &[] },
        true,
        true,
    );
    lap("partner_sets");
    let checked: Vec<Vec<GraphEdge>> = adjacency
        .iter()
        .enumerate()
        .map(|(fragment, edges)| {
            let Some(&owner) = owners.get(fragment) else {
                return Vec::new();
            };
            edges
                .iter()
                .copied()
                .filter(|&(_, kind, cell, partner)| {
                    !(kind == EdgeKind::Trace
                        && partner.is_none()
                        && also_cells.contains(&(owner, cell.0.min(cell.1), cell.0.max(cell.1))))
                })
                .collect()
        })
        .collect();
    lap("checked");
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

    lap("leaf_count_check");
    let enclosures: Vec<Option<[[f64; 3]; 2]>> = leaves.iter().map(leaf_enclosure).collect();
    let planar_leaves: Vec<bool> = leaves
        .iter()
        .map(super::membership::leaf_is_all_planar)
        .collect();
    let facets: Vec<FacetIndex> = leaves.iter().map(FacetIndex::of).collect();
    let mut labels: Vec<Vec<Option<bool>>> = Vec::with_capacity(fragments.len());
    for owner in &owners {
        let mut bits = vec![None; leaf_count];
        if let Some(bit) = bits.get_mut(*owner) {
            *bit = Some(true);
        }
        // In a shared pass, the bit of a leaf the owner does not interact
        // with is don't-care: decided here, never seeded, propagated or
        // compared (no member's function reads it on this fragment).
        for (other, bit) in bits.iter_mut().enumerate() {
            if !super::interact::leaves_interact(*owner, other) {
                *bit = Some(false);
            }
        }
        // A pruned fragment: outside the implied leaf its face misses (that
        // bit is false, so `f` is false); the others are never read.
        if pruned.get(labels.len()).copied().unwrap_or(false) {
            for (other, bit) in bits.iter_mut().enumerate() {
                if other != *owner {
                    *bit = Some(false);
                }
            }
        }
        labels.push(bits);
    }

    lap("facets");
    let components = if any_pruned {
        fragment_components_pruned(&owners, &adjacency, &pruned, leaf_count)
    } else {
        fragment_components(&owners, &adjacency, leaf_count)
    };
    let mut seeds: Vec<(usize, usize, bool, bool)> = Vec::new();
    lap("components");
    // (seeds by a disjoint box, seeds by choose_seed's own search, ns in
    // the disjoint scan, ns in choose_seed) - LOOK_TABLE_TIMING only.
    let mut seed_cost = (0usize, 0usize, 0u128, 0u128);
    for (component_no, component) in components.iter().enumerate() {
        let Some(&first) = component.first() else {
            continue;
        };
        if pruned.get(first).copied().unwrap_or(false) {
            continue;
        }
        let Some(&owner) = owners.get(first) else {
            return Err(seed_uncertified(first, "missing owner leaf index"));
        };
        for other in 0..leaf_count {
            if other == owner || !super::interact::leaves_interact(owner, other) {
                continue;
            }
            let Some(enclosure) = enclosures.get(other).copied().flatten() else {
                return Err(seed_uncertified(
                    first,
                    &format!("leaf {other} has no face enclosure"),
                ));
            };
            let Some(owner_leaf) = leaves.get(owner) else {
                return Err(seed_uncertified(first, "missing owner leaf"));
            };
            let Some(other_leaf) = leaves.get(other) else {
                return Err(seed_uncertified(first, "missing other leaf"));
            };
            let enclosures_certified = owner_leaf.boundary().enclosure_notes().is_empty()
                && other_leaf.boundary().enclosure_notes().is_empty();
            let scan_started = std::time::Instant::now();
            let mut chosen = None;
            if enclosures_certified {
                for &fragment in component {
                    let Some(geometry) = fragments
                        .fragments()
                        .get(fragment)
                        .and_then(|f| f.geometry())
                    else {
                        // @allow(R2-silent-loss): a geometry-less fragment cannot be a disjoint candidate; choose_seed refuses typed when none is found
                        continue;
                    };
                    let face = geometry.provenance().face() as usize;
                    let Some(own) = owner_leaf.boundary().face_bbox(face) else {
                        // @allow(R2-silent-loss): a missing own-face bbox cannot prove disjointness; the candidate is skipped and the seed refuses typed
                        continue;
                    };
                    if disjoint_enclosures(own, enclosure) {
                        chosen = Some(fragment);
                        break;
                    }
                }
            }
            seed_cost.2 += scan_started.elapsed().as_nanos();
            if chosen.is_some() {
                seed_cost.0 += 1;
            } else {
                seed_cost.1 += 1;
            }
            let choose_started = std::time::Instant::now();
            let Some((fragment, inside, certified)) = seed_float::choose_seed(
                chosen,
                component,
                fragments,
                leaves,
                owner,
                component_no,
                other,
            ) else {
                return Err(seed_uncertified(
                    first,
                    &format!(
                        "no seed of leaf {owner} component {component_no} classifies against leaf {other}"
                    ),
                ));
            };
            seed_cost.3 += choose_started.elapsed().as_nanos();
            if let Some(bit) = labels.get_mut(fragment).and_then(|row| row.get_mut(other)) {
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

    if super::diag::on("LOOK_TABLE_TIMING") {
        eprintln!(
            "R4SEEDS components={} by_disjoint_box={} by_search={} scan_ms={:.1} choose_ms={:.1}",
            components.len(),
            seed_cost.0,
            seed_cost.1,
            seed_cost.2 as f64 * 1e-6,
            seed_cost.3 as f64 * 1e-6
        );
    }
    // LOOK_T3_ALL: record every T3 conflict instead of stopping at the
    // first (diagnostic; the result still refuses below).
    lap("seeds");
    let collect_all = crate::boolean::diag::on("LOOK_T3_ALL");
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
    lap("pre_on_surface");
    let on_surface =
        authored_cells_on_other_leaves(fragments, &owners, &adjacency, leaves, &facets);
    // Further leaves a trace 1-cell also crosses: coincident copies of the
    // curve against those leaves were merged into it (R3
    // drop_coincident_runs / drop_duplicate_arcs), so crossing it crosses
    // every one of them (partner set).
    lap("on_surface");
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
    // Each fragment's coincident leaves, decided once: four readers below
    // asked membership the same question per fragment (10,782 calls on the
    // monocoque); one answer per fragment, read everywhere.
    let mut coincident_all: Vec<Vec<(usize, bool)>> = owners
        .iter()
        .enumerate()
        .map(|(fragment, owner)| {
            if pruned.get(fragment).copied().unwrap_or(false) {
                Vec::new()
            } else {
                coincident_leaves(fragments, fragment, *owner, leaves, &facets)
            }
        })
        .collect();
    let mut coincident_of: Vec<BTreeSet<usize>> = coincident_all
        .iter()
        .map(|list| list.iter().map(|(other, _)| *other).collect())
        .collect();
    let coincident_mask: Vec<u128> = if leaf_count <= 128 {
        coincident_all
            .iter()
            .map(|list| {
                list.iter()
                    .filter(|(other, _)| *other < 128)
                    .fold(0u128, |m, (other, _)| m | (1u128 << *other))
            })
            .collect()
    } else {
        Vec::new()
    };
    let use_coinc_mask = !coincident_mask.is_empty();
    let count = coincident_of.iter().filter(|set| !set.is_empty()).count();
    crate::boolean::witness::event_by("r4", "coincident_bit_free", count as u64);
    // @witness(r4.coincident_bit_free)
    let mut direct_seeded = 0usize;
    lap("pre_propagate");
    // Outside a shared pass every pair of leaves interacts.
    let masked = super::interact::masked();
    loop {
        while let Some(fragment) = queue.pop_front() {
            let owner = owners
                .get(fragment)
                .copied()
                .ok_or_else(|| seed_uncertified(fragment, "missing fragment owner"))?;
            for &(neighbor, kind, cell, partner) in adjacency.get(fragment).into_iter().flatten() {
                if neighbor == fragment {
                    continue;
                }
                let flip = trace_flip(kind, partner, owner, leaf_count);
                // `blocked` for this 1-cell, looked up once for every bit.
                let surface_block = if kind == EdgeKind::Authored {
                    on_surface.get(&(owner, cell.0.min(cell.1), cell.0.max(cell.1)))
                } else {
                    None
                };
                let extra = if kind == EdgeKind::Trace {
                    also_flips.get(&(owner, cell.0.min(cell.1), cell.0.max(cell.1)))
                } else {
                    None
                };
                let neighbor_owner = owners
                    .get(neighbor)
                    .copied()
                    .ok_or_else(|| seed_uncertified(neighbor, "missing neighbor owner"))?;
                let coinc_union = if use_coinc_mask {
                    coincident_mask.get(fragment).copied().unwrap_or(0)
                        | coincident_mask.get(neighbor).copied().unwrap_or(0)
                } else {
                    0
                };
                let mut changed = false;
                for bit in 0..leaf_count {
                    let Some(src_inside) = labels
                        .get(fragment)
                        .and_then(|row| row.get(bit))
                        .copied()
                        .flatten()
                    else {
                        continue;
                    };
                    let is_coinc = if use_coinc_mask {
                        (coinc_union & (1u128 << bit)) != 0
                    } else {
                        coincident_of
                            .get(fragment)
                            .is_some_and(|set| set.contains(&bit))
                            || coincident_of
                                .get(neighbor)
                                .is_some_and(|set| set.contains(&bit))
                    };
                    if is_coinc
                        || surface_block.is_some_and(|leaves_on| leaves_on.contains(&bit))
                        || (masked
                            && (!super::interact::leaves_interact(owner, bit)
                                || !super::interact::leaves_interact(neighbor_owner, bit)))
                    {
                        continue;
                    }
                    let also_here = bit != owner && extra.is_some_and(|set| set.contains(bit));
                    let value = if flip == Some(bit) || also_here {
                        !src_inside
                    } else {
                        src_inside
                    };
                    match labels
                        .get(neighbor)
                        .and_then(|row| row.get(bit))
                        .copied()
                        .flatten()
                    {
                        Some(existing) if existing != value && collect_all => {
                            let face_of = |index: usize| {
                                fragments
                                    .fragments()
                                    .get(index)
                                    .and_then(|f| f.geometry())
                                    .map(|geometry| {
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
                            conflict_leaves.insert(owner);
                            conflict_leaves.insert(neighbor_owner);
                            conflict_bits.insert((owner, bit));
                            conflict_bits.insert((neighbor_owner, bit));
                            continue;
                        }
                        None => {
                            if let Some(slot) =
                                labels.get_mut(neighbor).and_then(|row| row.get_mut(bit))
                            {
                                *slot = Some(value);
                                changed = true;
                            }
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
        let mut found_reseed: Option<(usize, usize, bool)> = None;
        'find: for (fragment, row) in labels.iter().enumerate() {
            for (bit, val) in row.iter().enumerate() {
                if val.is_some()
                    || coincident_of
                        .get(fragment)
                        .is_some_and(|set| set.contains(&bit))
                {
                    continue;
                }
                let Some(geometry) = fragments
                    .fragments()
                    .get(fragment)
                    .and_then(|f| f.geometry())
                else {
                    continue;
                };
                let Some(raw_sample) = seed_float::fragment_sample_point(geometry) else {
                    continue;
                };
                let Some(owner_leaf) = owners.get(fragment).and_then(|&o| leaves.get(o)) else {
                    continue;
                };
                let Some(bit_leaf) = leaves.get(bit) else {
                    continue;
                };
                let sample = seed_float::surface_projected_sample(owner_leaf, geometry, raw_sample);
                let (answer, _) = seed_float::point_in_solid(sample, bit_leaf);
                if let Some(inside) = answer {
                    found_reseed = Some((fragment, bit, inside));
                    break 'find;
                }
            }
        }
        if let Some((fragment, bit, inside)) = found_reseed {
            if let Some(slot) = labels.get_mut(fragment).and_then(|row| row.get_mut(bit)) {
                *slot = Some(inside);
            }
            queue.push_back(fragment);
            direct_seeded += 1;
            reseeded = true;
        }
        if !reseeded {
            break;
        }
    }
    lap("propagate");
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
            if let Some(row) = labels.get_mut(fragment) {
                for (other, bit) in row.iter_mut().enumerate() {
                    if other != *owner && conflict_bits.contains(&(*owner, other)) {
                        *bit = None;
                    }
                }
            }
        }
        for (fragment, owner) in owners.iter().enumerate() {
            if !conflict_leaves.contains(owner) {
                continue;
            }
            let geometry = fragments
                .fragments()
                .get(fragment)
                .and_then(|f| f.geometry());
            // The direct fallback asks each fragment on its own: its sample
            // must be its most interior point, not a vertex average that a
            // densely split edge drags into the other leaf's clearance band
            // (gridshell kink_cap_shell: a prism face outside the shell was
            // voted "inside" from across its kink edge). The fragment's
            // inradius then gates thin/near as before.
            let Some(raw_sample) = geometry.and_then(|geometry| {
                seed_float::most_interior_sample(geometry)
                    .or_else(|| seed_float::fragment_sample_point(geometry))
            }) else {
                undecided += 1;
                continue;
            };
            let Some(owner_leaf) = leaves.get(*owner) else {
                undecided += 1;
                continue;
            };
            let sample = geometry.map_or(raw_sample, |g| {
                seed_float::surface_projected_sample(owner_leaf, g, raw_sample)
            });
            let input_unc = super::incidence::InputUncertainty::default_construction();
            let inradius =
                geometry.and_then(|geometry| seed_float::fragment_inradius(geometry, sample));
            for (other, leaf) in leaves.iter().enumerate() {
                if other == *owner || !conflict_bits.contains(&(*owner, other)) {
                    continue;
                }
                // A fragment thinner than the construction tolerance is narrower
                // than the polygon meshes' chord sag the rays test against, and
                // a sample within the clearance band of a curved partner's true
                // surface is decided by the neighbour vote rather than rays.
                // When both owner and partner are all-planar, there is zero
                // chord sag, so the exact surface band suffices.
                let other_extent = enclosure_extent(&enclosures, other);
                let exact_band = super::incidence::ExactBand::from_span(other_extent)
                    .with_arithmetic(super::incidence::ArithmeticBound::of_coords(&[sample]));
                let both_planar = planar_leaves.get(*owner).copied().unwrap_or(false)
                    && planar_leaves.get(other).copied().unwrap_or(false);
                let (thin_tol, clearance) = if both_planar {
                    (exact_band, exact_band)
                } else {
                    let clearance_max = 10.0 * input_unc.as_f64();
                    (
                        input_unc.capped_by_feature(input_unc.as_f64(), 0.1),
                        super::incidence::InputUncertainty::from_tau_in(clearance_max)
                            .capped_by_feature(clearance_max, 0.1),
                    )
                };
                let is_none_at = |rows: &[Vec<Option<bool>>]| {
                    rows.get(fragment)
                        .and_then(|r| r.get(other))
                        .copied()
                        .flatten()
                        .is_none()
                };
                let thin = inradius.is_some_and(|r| r < thin_tol);
                if thin {
                    crate::boolean::witness::event("r4", "direct_fallback_thin_voted"); // @witness(r4.direct_fallback_thin_voted)
                    if is_none_at(&labels) {
                        undecided += 1;
                    }
                    continue;
                }
                let near_leaf_box =
                    enclosures
                        .get(other)
                        .copied()
                        .flatten()
                        .is_none_or(|[lo, hi]| {
                            sample[0] >= lo[0] - clearance
                                && sample[0] <= hi[0] + clearance
                                && sample[1] >= lo[1] - clearance
                                && sample[1] <= hi[1] + clearance
                                && sample[2] >= lo[2] - clearance
                                && sample[2] <= hi[2] + clearance
                        });
                if near_leaf_box && super::membership::on_surface(sample, leaf, clearance) {
                    crate::boolean::witness::event("r4", "direct_fallback_near_voted"); // @witness(r4.direct_fallback_near_voted)
                    if is_none_at(&labels) {
                        undecided += 1;
                    }
                    continue;
                }
                let (answer, rays) = seed_float::point_in_solid(sample, leaf);
                if super::diag::on("LOOK_R4_FACE") {
                    let face = fragments
                        .fragments()
                        .get(fragment)
                        .and_then(|f| f.geometry())
                        .map(|geometry| {
                            (geometry.provenance().leaf(), geometry.provenance().face())
                        });
                    if face.is_some_and(|(leaf_no, face_no)| {
                        super::diag::face("LOOK_R4_FACE", leaf_no, face_no)
                    }) {
                        eprintln!(
                            "R4FACE fragment={fragment} face={face:?} vs leaf {other}: sample={sample:?} rays={rays:?} answer={answer:?} propagated={:?}",
                            labels.get(fragment).and_then(|r| r.get(other)).copied().flatten()
                        );
                    }
                }
                match answer {
                    Some(inside) => {
                        if let Some(slot) = labels.get_mut(fragment).and_then(|r| r.get_mut(other))
                        {
                            *slot = Some(inside);
                        }
                    }
                    None => {
                        if is_none_at(&labels) {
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
                for (fragment, row) in labels.iter().enumerate() {
                    for (bit, val) in row.iter().enumerate() {
                        if val.is_some() {
                            continue;
                        }
                        let (mut yes, mut no) = (0usize, 0usize);
                        for &(neighbor, kind, cell, partner) in
                            adjacency.get(fragment).into_iter().flatten()
                        {
                            let Some(&nb_owner) = owners.get(neighbor) else {
                                continue;
                            };
                            if blocked(nb_owner, kind, cell, bit)
                                || coincident_of
                                    .get(neighbor)
                                    .is_some_and(|set| set.contains(&bit))
                            {
                                continue;
                            }
                            let Some(value) = labels
                                .get(neighbor)
                                .and_then(|r| r.get(bit))
                                .copied()
                                .flatten()
                            else {
                                continue;
                            };
                            let flip = crosses(
                                kind,
                                partner,
                                nb_owner,
                                cell,
                                bit,
                                leaf_count,
                                &also_flips,
                            );
                            let implied = if flip { !value } else { value };
                            if implied {
                                yes += 1;
                            } else {
                                no += 1;
                            }
                        }
                        if yes > 0 && no > 0 {
                            crate::boolean::witness::event("r4", "vote_coboundary_conflict"); // @witness(r4.vote_coboundary_conflict)
                            super::dlog::record("R4", "vote_coboundary_conflict")
                                .outcome("conflict")
                                .text(|| {
                                    format!(
                                        "tier1 fragment {fragment} bit {bit}: {yes} yes vs {no} no"
                                    )
                                })
                                .emit();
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
                    if let Some(slot) = labels.get_mut(fragment).and_then(|r| r.get_mut(bit)) {
                        *slot = Some(value);
                    }
                }
            }
            undecided = labels.iter().flatten().filter(|bit| bit.is_none()).count();
        }
        if undecided > 0 {
            // A bit the rays and the vote cannot decide on a fragment lying
            // flat on that leaf is decided per side by the coincident rule
            // below; it is not a conflict.
            undecided = fill_coincident_bits(&mut labels, &coincident_all);
        }
        // A fragment with no sample point (a 3-edge sliver) cannot be tested
        // for coincidence itself: it lies flat on leaf `b` when every neighbour
        // does, and takes the same per-side placeholder (hypercar body 1:713
        // fragment 3258 between leaf-0-coplanar fragments).
        if undecided > 0 {
            for (fragment, row) in labels.iter_mut().enumerate() {
                let sampled = fragments
                    .fragments()
                    .get(fragment)
                    .and_then(|f| f.geometry())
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
                for (bit, val) in row.iter_mut().enumerate() {
                    if val.is_none()
                        && neighbours
                            .iter()
                            .all(|&n| coincident_of.get(n).is_some_and(|set| set.contains(&bit)))
                    {
                        let mut agreed_same: Option<bool> = None;
                        let mut consistent = true;
                        for &n in &neighbours {
                            if let Some(&(_, same)) = coincident_all
                                .get(n)
                                .and_then(|list| list.iter().find(|&&(b, _)| b == bit))
                            {
                                match agreed_same {
                                    None => agreed_same = Some(same),
                                    Some(prev) if prev != same => {
                                        consistent = false;
                                        break;
                                    }
                                    Some(_) => {}
                                }
                            } else {
                                consistent = false;
                                break;
                            }
                        }
                        if let (true, Some(same)) = (consistent, agreed_same) {
                            if let Some(list) = coincident_all.get_mut(fragment) {
                                list.push((bit, same));
                            }
                            if let Some(set) = coincident_of.get_mut(fragment) {
                                set.insert(bit);
                            }
                            *val = Some(false);
                            crate::boolean::witness::event("r4", "sliver_coincident_inherited");
                            // @witness(r4.sliver_coincident_inherited)
                        }
                    }
                }
            }
            undecided = labels.iter().flatten().filter(|bit| bit.is_none()).count();
        }
        // C2 Tier-2 exact-surface clearance escalation: if Tier-1's 10*tau_in
        // clearance band (1.0 mm) plus neighbor voting still left undecided
        // bits (e.g. a 0.5 mm O-ring groove where every fragment lies within
        // 1.0 mm of the partner leaf), re-query undecided fragments using exact
        // rational-surface clearance (`1e-5 * extent`) and re-vote neighbors.
        if undecided > 0 {
            let mut escalated_any = false;
            for (fragment, owner) in owners.iter().enumerate() {
                let any_none = labels.get(fragment).is_some_and(|row| {
                    row.iter()
                        .enumerate()
                        .any(|(b, v)| b != *owner && v.is_none())
                });
                if !any_none {
                    continue;
                }
                let geometry = fragments
                    .fragments()
                    .get(fragment)
                    .and_then(|f| f.geometry());
                let Some(raw_sample) = geometry.and_then(|g| {
                    seed_float::most_interior_sample(g)
                        .or_else(|| seed_float::fragment_sample_point(g))
                }) else {
                    continue;
                };
                let Some(owner_leaf) = leaves.get(*owner) else {
                    continue;
                };
                let sample = geometry.map_or(raw_sample, |g| {
                    seed_float::surface_projected_sample(owner_leaf, g, raw_sample)
                });
                for (other, leaf) in leaves.iter().enumerate() {
                    if other == *owner
                        || labels
                            .get(fragment)
                            .and_then(|r| r.get(other))
                            .copied()
                            .flatten()
                            .is_some()
                    {
                        continue;
                    }
                    let extent = enclosure_extent(&enclosures, other);
                    let tier2_clearance = tier2_clearance(
                        extent,
                        super::incidence::ArithmeticBound::of_coords(&[sample]),
                        planar_leaves.get(*owner).copied().unwrap_or(false)
                            && planar_leaves.get(other).copied().unwrap_or(false),
                    );
                    let too_thin = geometry
                        .and_then(|g| seed_float::fragment_inradius(g, sample))
                        .is_some_and(|inradius| inradius < tier2_clearance);
                    if too_thin {
                        continue;
                    }
                    let near_box =
                        enclosures
                            .get(other)
                            .copied()
                            .flatten()
                            .is_none_or(|[lo, hi]| {
                                sample[0] >= lo[0] - tier2_clearance
                                    && sample[0] <= hi[0] + tier2_clearance
                                    && sample[1] >= lo[1] - tier2_clearance
                                    && sample[1] <= hi[1] + tier2_clearance
                                    && sample[2] >= lo[2] - tier2_clearance
                                    && sample[2] <= hi[2] + tier2_clearance
                            });
                    if near_box && super::membership::on_surface(sample, leaf, tier2_clearance) {
                        continue;
                    }
                    let (answer, _) = seed_float::point_in_solid(sample, leaf);
                    if let (Some(inside), Some(slot)) = (
                        answer,
                        labels.get_mut(fragment).and_then(|r| r.get_mut(other)),
                    ) {
                        *slot = Some(inside);
                        escalated_any = true;
                        crate::boolean::witness::event("c2", "tier2_clearance_escalated");
                    }
                }
            }
            if escalated_any {
                loop {
                    let mut assigned: Vec<(usize, usize, bool)> = Vec::new();
                    for (fragment, row) in labels.iter().enumerate() {
                        for (bit, val) in row.iter().enumerate() {
                            if val.is_some() {
                                continue;
                            }
                            let (mut yes, mut no) = (0usize, 0usize);
                            for &(neighbor, kind, cell, partner) in
                                adjacency.get(fragment).into_iter().flatten()
                            {
                                let Some(&nb_owner) = owners.get(neighbor) else {
                                    continue;
                                };
                                if blocked(nb_owner, kind, cell, bit)
                                    || coincident_of
                                        .get(neighbor)
                                        .is_some_and(|set| set.contains(&bit))
                                {
                                    continue;
                                }
                                let Some(value) = labels
                                    .get(neighbor)
                                    .and_then(|r| r.get(bit))
                                    .copied()
                                    .flatten()
                                else {
                                    continue;
                                };
                                let flip = crosses(
                                    kind,
                                    partner,
                                    nb_owner,
                                    cell,
                                    bit,
                                    leaf_count,
                                    &also_flips,
                                );
                                let implied = if flip { !value } else { value };
                                if implied {
                                    yes += 1;
                                } else {
                                    no += 1;
                                }
                            }
                            if yes > 0 && no > 0 {
                                crate::boolean::witness::event("r4", "vote_coboundary_conflict"); // @witness(r4.vote_coboundary_conflict)
                                super::dlog::record("R4", "vote_coboundary_conflict")
                                    .outcome("conflict")
                                    .text(|| {
                                        format!(
                                            "tier2 fragment {fragment} bit {bit}: {yes} yes vs {no} no"
                                        )
                                    })
                                    .emit();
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
                        if let Some(slot) = labels.get_mut(fragment).and_then(|r| r.get_mut(bit)) {
                            *slot = Some(value);
                        }
                    }
                }
                undecided = labels.iter().flatten().filter(|bit| bit.is_none()).count();
            }
        }
        if undecided > 0 {
            if super::diag::on("LOOK_UNDECIDED_BITS") {
                for (fragment, row) in labels.iter().enumerate() {
                    for (bit, value) in row.iter().enumerate() {
                        if value.is_some() {
                            continue;
                        }
                        let geometry = fragments
                            .fragments()
                            .get(fragment)
                            .and_then(|f| f.geometry());
                        let face = geometry.map(|g| (g.provenance().leaf(), g.provenance().face()));
                        let sample = geometry.and_then(seed_float::fragment_sample_point);
                        let near = sample.zip(leaves.get(bit)).and_then(|(p, leaf)| {
                            super::geomap::fan_distance_within(p, leaf, 1.0e3)
                        });
                        let neighbours: Vec<String> = adjacency
                            .get(fragment)
                            .into_iter()
                            .flatten()
                            .map(|&(n, kind, cell, partner)| {
                                let n_owner = owners.get(n).copied().unwrap_or(0);
                                format!(
                                    "{n}:{kind:?}:{partner:?}:{:?}:blocked={}:flip={:?}:own={n_owner}",
                                    labels.get(n).and_then(|r| r.get(bit)).copied().flatten(),
                                    blocked(n_owner, kind, cell, bit),
                                    trace_flip(kind, partner, n_owner, leaf_count),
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
        // Verify post-fallback coboundary consistency across non-coincident,
        // non-blocked shared 1-cells and record any residual disagreement.
        let mut post_mismatches = 0u64;
        for (fragment, edges) in adjacency.iter().enumerate() {
            let Some(&frag_owner) = owners.get(fragment) else {
                continue;
            };
            for &(neighbor, kind, cell, partner) in edges {
                if fragment >= neighbor {
                    continue;
                }
                let Some(&nb_owner) = owners.get(neighbor) else {
                    continue;
                };
                for bit in 0..leaf_count {
                    if bit == frag_owner
                        || bit == nb_owner
                        || coincident_of
                            .get(fragment)
                            .is_some_and(|set| set.contains(&bit))
                        || coincident_of
                            .get(neighbor)
                            .is_some_and(|set| set.contains(&bit))
                        || blocked(frag_owner, kind, cell, bit)
                    {
                        continue;
                    }
                    if let (Some(a), Some(b)) = (
                        labels
                            .get(fragment)
                            .and_then(|r| r.get(bit))
                            .copied()
                            .flatten(),
                        labels
                            .get(neighbor)
                            .and_then(|r| r.get(bit))
                            .copied()
                            .flatten(),
                    ) {
                        let flip = crosses(
                            kind,
                            partner,
                            frag_owner,
                            cell,
                            bit,
                            leaf_count,
                            &also_flips,
                        );
                        if (a ^ flip) != b {
                            post_mismatches += 1;
                        }
                    }
                }
            }
        }
        if post_mismatches > 0 {
            crate::boolean::witness::event_by(
                "r4",
                "post_fallback_coboundary_mismatch",
                post_mismatches,
            ); // @witness(r4.post_fallback_coboundary_mismatch)
        }
        eprintln!(
            "G-3A R4 direct_fallback: {detail}; fragments of leaves {conflict_leaves:?} classified by their own samples"
        );
    }
    lap("conflict_report");
    let mut cross_checks = 0usize;
    for &(fragment, other, expected, _) in &seeds {
        if coincident_of
            .get(fragment)
            .is_some_and(|set| set.contains(&other))
        {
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
        fill_coincident_bits(&mut labels, &coincident_all);
    }
    lap("cross_checks");
    let mut sides: Vec<FragmentSignature> = Vec::with_capacity(fragments.len());
    for (fragment, &owner) in owners.iter().enumerate() {
        let mut bits: Vec<bool> = Vec::with_capacity(leaf_count);
        let Some(row) = labels.get(fragment) else {
            return Err(seed_uncertified(
                fragment,
                "T3 propagation missing fragment label row",
            ));
        };
        for (bit_index, bit) in row.iter().enumerate() {
            let Some(value) = *bit else {
                if crate::boolean::diag::on("LOOK_UNDETERMINED_TRACE") {
                    let geometry = fragments
                        .fragments()
                        .get(fragment)
                        .and_then(|f| f.geometry());
                    let sample = geometry.and_then(seed_float::fragment_sample_point);
                    eprintln!(
                        "UNDETERMINED fragment={fragment} owner={owner} bit={bit_index} face={:?} sample={sample:?} coincident={:?}",
                        geometry.map(|g| (g.provenance().leaf(), g.provenance().face())),
                        coincident_all.get(fragment).cloned().unwrap_or_default()
                    );
                }
                return Err(seed_uncertified(
                    fragment,
                    "T3 propagation left a side bit undetermined",
                ));
            };
            bits.push(value);
        }
        let incident = incident_signature(leaf_count, owner);
        // A fragment lying flat on a face of another leaf is on that leaf's
        // boundary, so the other leaf's bit differs between its two sides:
        // with the two outward normals the same way, the other leaf is
        // inside below the face and outside above it; opposed, the reverse.
        // A region two leaves share is one face of the result, so only the
        // copy on the lowest-indexed leaf carries it; every other copy gets
        // equal sides and is never selected.
        let coincident = coincident_all.get(fragment).cloned().unwrap_or_default();
        if super::diag::on("LOOK_R4_SIDES") {
            if let Some(geometry) = fragments
                .fragments()
                .get(fragment)
                .and_then(|frag| frag.geometry())
            {
                let face = geometry.provenance().face();
                if super::diag::face("LOOK_R4_SIDES", owner, face) {
                    let sample = seed_float::fragment_sample_point(geometry);
                    let near: Vec<(usize, f64)> = sample
                        .map(|sample| {
                            leaves
                                .iter()
                                .enumerate()
                                .filter(|&(other, _)| other != owner)
                                .filter_map(|(other, leaf)| {
                                    const NEAR_DIAG_CUTOFF: f64 = 1.0e-2; // H-3: diagnostic cutoff capped by feature
                                    let near_cutoff =
                                        super::incidence::InputUncertainty::from_tau_in(
                                            NEAR_DIAG_CUTOFF,
                                        )
                                        .capped_by_feature(NEAR_DIAG_CUTOFF, NEAR_DIAG_CUTOFF);
                                    super::geomap::fan_distance_within(sample, leaf, near_cutoff)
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
                                "{n}:{}:{:#x}-{:#x}:{p:?}:also={:?}",
                                k.label(),
                                c.0,
                                c.1,
                                also_flips.get(&(owner, c.0.min(c.1), c.0.max(c.1))).map(|set| set.iter().collect::<Vec<_>>()).unwrap_or_default()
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
        if let Some(bit) = plus_bits.get_mut(owner) {
            *bit = !*bit;
        }
        for &(other, same) in &coincident {
            if let (Some(below), Some(above)) = (bits.get_mut(other), plus_bits.get_mut(other)) {
                *below = same;
                *above = !same;
            }
        }
        if coincident.iter().any(|&(other, _)| other < owner) {
            crate::boolean::witness::event("r4", "coincident_copy_dropped"); // @witness(r4.coincident_copy_dropped)
            plus_bits = bits.clone();
        }
        sides.push(FragmentSignature::new(
            Signature::from_bits(&bits),
            Signature::from_bits(&plus_bits),
        ));
    }

    let seeds_float = seeds.iter().filter(|seed| !seed.3).count();
    let mut grade = super::nary::ConstructionGrade::CERTIFIED;
    if seeds_float > 0 {
        grade.join(&truck_epistemics::P2Grade::FloatDecided, 0.0);
    }
    eprintln!(
        "G-3A R4: leaves={leaf_count} components={} seeds_certified={} seeds_float={} authored_edges={authored_edges} trace_edges={trace_edges} unpaired_cells={unpaired_cells} conflicts=0 cross_checks={cross_checks}",
        components.len(),
        seeds.iter().filter(|seed| seed.3).count(),
        seeds_float
    );
    Ok(Signatures::new(sides).with_grade(grade))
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
) -> rustc_hash::FxHashMap<(usize, u64, u64), Vec<usize>> {
    let mut wanted: rustc_hash::FxHashSet<(usize, u64, u64)> = rustc_hash::FxHashSet::default();
    for (fragment, edges) in adjacency.iter().enumerate() {
        let Some(&owner) = owners.get(fragment) else {
            continue;
        };
        for &(_, kind, cell, _) in edges {
            if kind == EdgeKind::Authored {
                wanted.insert((owner, cell.0.min(cell.1), cell.0.max(cell.1)));
            }
        }
    }
    let mut found: rustc_hash::FxHashMap<(usize, u64, u64), Vec<usize>> =
        rustc_hash::FxHashMap::default();
    if wanted.is_empty() {
        return found;
    }
    // Discovery once for all leaves (reusing the cached face spatial index).
    let surfaces = super::membership::surface_index(leaves);
    let max_band = facets.iter().map(|f| f.band).fold(0.0f64, f64::max);
    let mut task_map: BTreeMap<(usize, u64, u64), ([f64; 3], [f64; 3], [f64; 3], bool)> =
        BTreeMap::new();
    for (fragment, owner) in owners.iter().enumerate() {
        let Some(geometry) = fragments
            .fragments()
            .get(fragment)
            .and_then(|frag| frag.geometry())
        else {
            continue;
        };
        let (vertices, ids) = (geometry.vertices(), geometry.ids());
        let net = leaves
            .get(*owner)
            .and_then(|leaf| {
                leaf.boundary()
                    .face_net(geometry.provenance().face() as usize)
            })
            .filter(|n| n.pole().is_none());
        let uvs: &[[f64; 2]] = if geometry.uvs().len() == vertices.len() {
            geometry.uvs()
        } else if let Some(n) = net.filter(|n| n.loop_uv().len() == vertices.len()) {
            n.loop_uv()
        } else {
            &[]
        };
        for loop_ in geometry.loops() {
            for (&ia, &ib) in loop_.iter().zip(loop_.iter().cycle().skip(1)) {
                let (Some(&ida), Some(&idb), Some(&a), Some(&b)) =
                    (ids.get(ia), ids.get(ib), vertices.get(ia), vertices.get(ib))
                else {
                    continue;
                };
                let key = (*owner, ida.min(idb), ida.max(idb));
                if !wanted.contains(&key)
                    || task_map
                        .get(&key)
                        .is_some_and(|&(_, _, _, has_net)| has_net)
                {
                    continue;
                }
                let chord_mid = [
                    (a[0] + b[0]) / 2.0,
                    (a[1] + b[1]) / 2.0,
                    (a[2] + b[2]) / 2.0,
                ];
                // On a curved RationalNet edge (e.g. a circular cap rim meeting
                // a tangent sphere), the straight chord midpoint sags off the
                // true curve by R*(1 - cos(dtheta/2)) > band. Evaluate the true
                // curve midpoint at the UV midpoint when the loop endpoints
                // agree with the net; prefer curved net over chord-only cap faces.
                let curve_mid = net.and_then(|n| {
                    let (&uva, &uvb) = (uvs.get(ia)?, uvs.get(ib)?);
                    let pa = n.eval_uv(uva)?;
                    let pb = n.eval_uv(uvb)?;
                    let chord_tol = super::incidence::InputUncertainty::from_tau_in(1.0e-3) // H-3: capped by feature extent
                        .capped_by_feature(1.0e-3, 1.0e-3) // H-3: capped by feature extent
                        .max(max_band);
                    let tol_sq = chord_tol * chord_tol;
                    let d2 = |p: [f64; 3], q: [f64; 3]| {
                        (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)
                    };
                    if d2(pa, a) <= tol_sq && d2(pb, b) <= tol_sq {
                        n.eval_uv([0.5 * (uva[0] + uvb[0]), 0.5 * (uva[1] + uvb[1])])
                    } else {
                        None
                    }
                });
                match curve_mid {
                    Some(mid) => {
                        task_map.insert(key, (a, b, mid, true));
                    }
                    None => {
                        task_map.entry(key).or_insert((a, b, chord_mid, false));
                    }
                }
            }
        }
    }
    for (key, (a, b, mid, _)) in task_map {
        // P3: the cell is on `other` when its ends and midpoint are
        // on other's TRUE surface, inside a trim.
        let hit = surfaces.leaves_on_segment(a, b, mid, key.0, max_band, |leaf| {
            facets.get(leaf).map_or(0.0, |f| f.band)
        });
        if !hit.is_empty() {
            found.insert(key, hit);
        }
    }
    found
}

/// Fills each undecided bit of a fragment that lies flat on that leaf with a
/// placeholder: the coincident rule sets both of its sides from the normals
/// when the signatures are built. Returns the bits still undecided.
fn fill_coincident_bits(
    labels: &mut [Vec<Option<bool>>],
    coincident_all: &[Vec<(usize, bool)>],
) -> usize {
    let mut filled = 0u64;
    for (row, coinc) in labels.iter_mut().zip(coincident_all.iter()) {
        if row.iter().all(|bit| bit.is_some()) {
            continue;
        }
        for &(other, _) in coinc {
            if let Some(bit) = row.get_mut(other).filter(|b| b.is_none()) {
                *bit = Some(false);
                filled += 1;
            }
        }
    }
    if filled > 0 {
        crate::boolean::witness::event_by("r4", "coincident_bit_deferred", filled);
        // @witness(r4.coincident_bit_deferred)
    }
    labels.iter().flatten().filter(|bit| bit.is_none()).count()
}

/// One leaf's surface coincidence band, computed once per classification.
struct FacetIndex {
    band: f64,
}

impl FacetIndex {
    fn of(leaf: &LeafSolid) -> Self {
        let boundary = leaf.boundary();
        let vertices = boundary.vertices();
        let band = super::incidence::ExactBand::from_span(boundary_extent(boundary))
            .with_arithmetic(super::incidence::ArithmeticBound::of_coords(vertices));
        Self { band }
    }
}

/// The other leaves a fragment lies flat on, with whether their outward
/// normals point the same way (`true`) or opposite (`false`): the P3
/// authority (`membership::coincident`), filtered on planar faces against
/// translation-invariant [`FacetIndex`] bands so world-origin coordinate
/// magnitude never collapses distinct near-parallel faces.
/// FloatDecided: the fragment's sample stands for the fragment.
fn coincident_leaves(
    fragments: &Fragments,
    fragment: usize,
    owner: usize,
    leaves: &[LeafSolid],
    facets: &[FacetIndex],
) -> Vec<(usize, bool)> {
    let Some(geometry) = fragments
        .fragments()
        .get(fragment)
        .and_then(|f| f.geometry())
    else {
        return Vec::new();
    };
    // Use an exact interior sample (sampled in 2D parameter space and lifted
    // through `surface.subs` on non-affine rational faces such as cylinder caps
    // and walls, or max-inradius 3D sample on affine planar faces) so coarse
    // 3D boundary chord sagitta can never place a thin crescent's sample inside
    // the partner leaf and misclassify it as coincident.
    let Some(owner_leaf) = leaves.get(owner) else {
        return Vec::new();
    };
    let Some(sample) = seed_float::exact_interior_sample(owner_leaf, geometry) else {
        return Vec::new();
    };
    let raw = super::membership::coincident(sample, owner, geometry.provenance().face(), leaves)
        .unwrap_or_default();
    if raw.is_empty() {
        return raw;
    }
    let own_band = facets.get(owner).map_or(0.0, |f| f.band);
    if !super::membership::on_surface(sample, owner_leaf, own_band) {
        return raw;
    }
    raw.into_iter()
        .filter(|&(other, _)| {
            let band = own_band.max(facets.get(other).map_or(0.0, |f| f.band));
            leaves
                .get(other)
                .is_some_and(|other_leaf| super::membership::on_surface(sample, other_leaf, band))
        })
        .collect()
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
/// The leaves whose side changes across one 1-cell of `owner`'s face, as
/// a test for one leaf `bit`: the cell's partner (or the other leaf of a
/// two-leaf boolean) and every leaf in its partner set. Propagation, the
/// neighbour votes and the conflict census all read this one rule.
pub(crate) fn crosses(
    kind: EdgeKind,
    partner: Option<usize>,
    owner: usize,
    cell: (u64, u64),
    bit: usize,
    leaf_count: usize,
    also_flips: &rustc_hash::FxHashMap<(usize, u64, u64), crate::boolean::nary::LeafSet>,
) -> bool {
    if kind != EdgeKind::Trace {
        return false;
    }
    if trace_flip(kind, partner, owner, leaf_count) == Some(bit) {
        return true;
    }
    bit != owner
        && also_flips
            .get(&(owner, cell.0.min(cell.1), cell.0.max(cell.1)))
            .is_some_and(|set| set.contains(bit))
}

struct FragmentGraphOutput {
    adjacency: Vec<Vec<GraphEdge>>,
    authored_edges: usize,
    trace_edges: usize,
    unpaired_cells: usize,
    also_cells: rustc_hash::FxHashSet<(usize, u64, u64)>,
    also_flips: rustc_hash::FxHashMap<(usize, u64, u64), crate::boolean::nary::LeafSet>,
}

pub(crate) fn fragment_graph(fragments: &Fragments) -> (Vec<Vec<GraphEdge>>, usize, usize, usize) {
    let out = fragment_graph_and_partner_sets(fragments, &[], false, false);
    (
        out.adjacency,
        out.authored_edges,
        out.trace_edges,
        out.unpaired_cells,
    )
}

/// Single-pass builder for the fragment graph together with partner-set cells
/// (`also_cells`, `also_flips`) and disagreeing-partner trace cells, avoiding
/// repeated fragment edge allocations and redundant hash tables.
fn fragment_graph_and_partner_sets(
    fragments: &Fragments,
    pruned: &[bool],
    check_partner_set: bool,
    check_partner_disagree: bool,
) -> FragmentGraphOutput {
    type UseEntry = (usize, CellSegmentSource, Option<usize>);
    enum EdgeUse {
        One(UseEntry),
        Two(UseEntry, UseEntry),
        Many,
    }
    let mut adjacency: Vec<Vec<GraphEdge>> = vec![Vec::new(); fragments.len()];
    let mut uses: rustc_hash::FxHashMap<(usize, u64, u64), EdgeUse> =
        rustc_hash::FxHashMap::default();
    let mut also_cells: rustc_hash::FxHashSet<(usize, u64, u64)> = rustc_hash::FxHashSet::default();
    let mut also_flips: rustc_hash::FxHashMap<(usize, u64, u64), crate::boolean::nary::LeafSet> =
        rustc_hash::FxHashMap::default();
    // (first_partner, every partner seen, multi_flag)
    let mut seen_partners: rustc_hash::FxHashMap<
        (usize, u64, u64),
        (usize, crate::boolean::nary::LeafSet, bool),
    > = rustc_hash::FxHashMap::default();
    let mut unpaired_cells = 0usize;
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        if pruned.get(index).copied().unwrap_or(false) {
            continue;
        }
        let Some(geometry) = fragment.geometry() else {
            // @allow(R2-silent-loss): a geometry-less fragment has no 1-cells to enter the graph
            continue;
        };
        let owner = geometry.provenance().leaf();
        let sources = geometry.edge_sources();
        let partners = geometry.edge_partners();
        let also = geometry.edge_also();
        let has_also = !also.is_empty();
        for (edge_idx, (from, to)) in geometry.iter_edges().enumerate() {
            let lo = from.min(to);
            let hi = from.max(to);
            let key = (owner, lo, hi);
            if has_also {
                if let Some(mask) = also.get(edge_idx) {
                    if !mask.is_empty() {
                        if check_partner_set {
                            also_cells.insert(key);
                        }
                        also_flips.entry(key).or_default().union_with(mask);
                    }
                }
            }
            let partner = partners.get(edge_idx).copied().flatten();
            if check_partner_disagree {
                if let Some(p) = partner {
                    seen_partners
                        .entry(key)
                        .and_modify(|e| {
                            if e.0 != p {
                                e.2 = true;
                            }
                            e.1.insert(p);
                        })
                        .or_insert_with(|| {
                            (
                                p,
                                [p].into_iter().collect::<crate::boolean::nary::LeafSet>(),
                                false,
                            )
                        });
                }
            }
            let Some(&source) = sources.get(edge_idx) else {
                continue;
            };
            if edge_idx >= partners.len() {
                continue;
            }
            if from == to {
                unpaired_cells += 1;
                continue;
            }
            let entry = (index, source, partner);
            match uses.entry(key) {
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(EdgeUse::One(entry));
                }
                std::collections::hash_map::Entry::Occupied(mut slot) => match *slot.get() {
                    EdgeUse::One(first) => *slot.get_mut() = EdgeUse::Two(first, entry),
                    EdgeUse::Two(_, _) | EdgeUse::Many => *slot.get_mut() = EdgeUse::Many,
                },
            }
        }
    }
    for (key, (_, mask, multi)) in seen_partners {
        if multi {
            also_cells.insert(key);
            also_flips.entry(key).or_default().union_with(&mask);
        }
    }
    let mut paired: Vec<((usize, u64, u64), UseEntry, UseEntry)> = Vec::with_capacity(uses.len());
    for (key, members) in uses {
        match members {
            EdgeUse::Two(left, right) if left.0 != right.0 => paired.push((key, left, right)),
            EdgeUse::One(_) | EdgeUse::Two(_, _) | EdgeUse::Many => unpaired_cells += 1,
        }
    }
    // Sort by canonical key so adjacency order matches `BTreeMap` identically.
    paired.sort_unstable_by_key(|(key, _, _)| *key);
    let mut authored_edges = 0usize;
    let mut trace_edges = 0usize;
    for ((_, from, to), (left, left_source, left_partner), (right, right_source, right_partner)) in
        paired
    {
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
    FragmentGraphOutput {
        adjacency,
        authored_edges,
        trace_edges,
        unpaired_cells,
        also_cells,
        also_flips,
    }
}

/// The union of every face enclosure of one leaf: a certified enclosure of the
/// whole boundary and hence of the leaf (RZ-66).
pub(crate) fn leaf_enclosure(leaf: &LeafSolid) -> Option<[[f64; 3]; 2]> {
    let mut enclosure: Option<[[f64; 3]; 2]> = None;
    for (face, _) in leaf.boundary().faces().iter().enumerate() {
        let Some(box_) = leaf.boundary().face_bbox(face) else {
            // @allow(R2-silent-loss): a face with no bbox contributes nothing to the union; the caller refuses the seed typed when the enclosure is absent
            continue;
        };
        enclosure = Some(match enclosure {
            None => box_,
            Some([mut lo, mut hi]) => {
                for ((lo_a, hi_a), (b_lo, b_hi)) in lo
                    .iter_mut()
                    .zip(hi.iter_mut())
                    .zip(box_[0].into_iter().zip(box_[1]))
                {
                    *lo_a = lo_a.min(b_lo);
                    *hi_a = hi_a.max(b_hi);
                }
                [lo, hi]
            }
        });
    }
    enclosure
}

/// Maximum axis extent of one leaf enclosure box (fallback `1.0` when absent).
fn enclosure_extent(enclosures: &[Option<[[f64; 3]; 2]>], leaf: usize) -> f64 {
    enclosures
        .get(leaf)
        .copied()
        .flatten()
        .map(|[lo, hi]| (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]))
        .unwrap_or(1.0)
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
    fragment_components_pruned(owners, adjacency, &[], leaf_count)
}

fn fragment_components_pruned(
    owners: &[usize],
    adjacency: &[Vec<GraphEdge>],
    pruned: &[bool],
    leaf_count: usize,
) -> Vec<Vec<usize>> {
    let mut visited = vec![false; owners.len()];
    let mut components = Vec::new();
    for leaf in 0..leaf_count {
        for (start, &owner) in owners.iter().enumerate() {
            if owner != leaf
                || visited.get(start).copied().unwrap_or(true)
                || pruned.get(start).copied().unwrap_or(false)
            {
                continue;
            }
            let mut component = Vec::new();
            let mut queue = VecDeque::new();
            if let Some(slot) = visited.get_mut(start) {
                *slot = true;
            }
            queue.push_back(start);
            while let Some(fragment) = queue.pop_front() {
                component.push(fragment);
                for &(neighbor, _, _, _) in adjacency.get(fragment).into_iter().flatten() {
                    if let Some(slot) = visited.get_mut(neighbor).filter(|v| !**v) {
                        *slot = true;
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
        // A cell's seed is chosen from its outer cycle before its holes are
        // known, so it can lie in one of them, off the fragment.
        let in_own_hole = |seed: Point| {
            geometry
                .loops()
                .iter()
                .skip(1)
                .any(|hole| point_in_loop(seed, geometry.vertices(), hole))
        };
        if let Some(seed) = geometry.seed().filter(|seed| !in_own_hole(*seed)) {
            candidates.push(seed);
        } else if let Some(seed) = interior_seed(leaf, geometry).filter(|seed| !in_own_hole(*seed))
        {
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
    let band = super::incidence::ExactBand::from_span(boundary_extent(boundary)).with_arithmetic(
        super::incidence::ArithmeticBound::of_coords(boundary.vertices()),
    );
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

struct PropagateInputs<'a> {
    fragments: &'a Fragments,
    leaves: &'a [LeafSolid],
    owners: &'a [usize],
    adjacency: &'a [Vec<GraphEdge>],
    components: &'a [Vec<usize>],
    enclosures: &'a [Option<[[f64; 3]; 2]>],
    also_flips: &'a rustc_hash::FxHashMap<(usize, u64, u64), crate::boolean::nary::LeafSet>,
}

fn propagate_with_parents(
    inputs: &PropagateInputs<'_>,
    exclude: Option<(usize, u64, u64)>,
) -> (
    Vec<Vec<Option<bool>>>,
    Vec<Option<ParentEdge>>,
    Vec<(usize, usize)>,
    Option<PendingConflict>,
) {
    let PropagateInputs {
        fragments,
        leaves,
        owners,
        adjacency,
        components,
        enclosures,
        also_flips,
    } = *inputs;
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
            if let Some(bit) = labels.get_mut(fragment).and_then(|row| row.get_mut(other)) {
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
        let source = labels.get(fragment).cloned().unwrap_or_default();
        let owner = *owners.get(fragment).unwrap_or(&0);
        for &(neighbor, kind, cell, partner) in adjacency.get(fragment).into_iter().flatten() {
            if exclude == Some((owner, cell.0, cell.1)) {
                continue;
            }
            let incoming: Vec<Option<bool>> = source
                .iter()
                .enumerate()
                .map(|(bit, value)| {
                    let flip = crosses(kind, partner, owner, cell, bit, leaf_count, also_flips);
                    value.map(|inside| if flip { !inside } else { inside })
                })
                .collect();
            let mut changed = false;
            for (bit, value) in incoming.iter().enumerate() {
                let Some(value) = value else {
                    continue;
                };
                match labels
                    .get(neighbor)
                    .and_then(|row| row.get(bit))
                    .copied()
                    .flatten()
                {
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
                        if let Some(slot) =
                            labels.get_mut(neighbor).and_then(|row| row.get_mut(bit))
                        {
                            *slot = Some(*value);
                            changed = true;
                        }
                    }
                    Some(_) => {}
                }
            }
            if changed {
                if let Some(parent_slot) = parents.get_mut(neighbor).filter(|p| p.is_none()) {
                    *parent_slot = Some(ParentEdge {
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
    let FragmentGraphOutput {
        adjacency,
        also_flips,
        ..
    } = fragment_graph_and_partner_sets(fragments, &[], false, true);
    let enclosures: Vec<Option<[[f64; 3]; 2]>> = leaves.iter().map(leaf_enclosure).collect();
    let components = fragment_components(&owners, &adjacency, leaf_count);
    let propagate_inputs = PropagateInputs {
        fragments,
        leaves,
        owners: &owners,
        adjacency: &adjacency,
        components: &components,
        enclosures: &enclosures,
        also_flips: &also_flips,
    };
    let (labels, parents, seeds, pending) = propagate_with_parents(&propagate_inputs, None);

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
        &propagate_inputs,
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
pub(crate) mod trace1_tests;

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

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }
    #[test]
    fn a_cell_seed_in_its_own_hole_is_not_used() {
        let leaf = LeafSolid::from_boundary(40, box_boundary([0.0, 0.0, -1.0], [10.0, 10.0, 0.0]));
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [4.0, 4.0, 0.0],
            [4.0, 6.0, 0.0],
            [6.0, 6.0, 0.0],
            [6.0, 4.0, 0.0],
        ];
        let geometry = FragmentGeometry::from_parts(
            FaceRef::new(0, 0),
            0,
            vertices,
            vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7]],
            (1..=8).collect(),
        )
        .must("a cell with a hole")
        .with_seed(Some([5.0, 5.0, 0.0]));
        let candidates = super::seed_candidates(&leaf, &geometry, true);
        let in_hole = |p: &[f64; 3]| (4.0..=6.0).contains(&p[0]) && (4.0..=6.0).contains(&p[1]);
        assert!(!candidates.is_empty());
        assert!(!candidates.iter().any(in_hole), "{candidates:?}");
    }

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
        let signatures = nary_classify(&fragments, &leaves).must("the notch cut classifies");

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
            let other_leaf = leaves.get(other).must("other leaf index in bounds");
            let inside = leaf_membership(point, other_leaf)
                .must("the sample point is off the other leaf's boundary");
            let signature = signatures.get(index).must("one signature per fragment");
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
        let signatures = nary_classify(&fragments, &leaves).must("the arc pair classifies");
        let first = signatures.get(0).must("first signature");
        let second = signatures.get(1).must("second signature");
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

    /// A trace 1-cell that also crosses leaves past index 127 keeps them in
    /// its partner set, both from the cell's own `also` set and from a second
    /// fragment that names a different partner.
    #[test]
    fn a_trace_cell_crosses_its_partner_and_every_leaf_in_its_partner_set() {
        let mut also = rustc_hash::FxHashMap::default();
        also.insert(
            (0usize, 3u64, 7u64),
            [5usize, 200]
                .into_iter()
                .collect::<crate::boolean::nary::LeafSet>(),
        );
        let cross =
            |kind: super::EdgeKind, bit| super::crosses(kind, Some(1), 0, (7, 3), bit, 300, &also);
        assert!(cross(super::EdgeKind::Trace, 1));
        assert!(cross(super::EdgeKind::Trace, 5));
        assert!(cross(super::EdgeKind::Trace, 200));
        assert!(!cross(super::EdgeKind::Trace, 0));
        assert!(!cross(super::EdgeKind::Trace, 4));
        assert!(!cross(super::EdgeKind::Authored, 5));
        // The set belongs to leaf 0's face: the same cell ids on another
        // leaf's face cross nothing extra.
        assert!(!super::crosses(
            super::EdgeKind::Trace,
            Some(1),
            2,
            (3, 7),
            5,
            300,
            &also
        ));
    }

    #[test]
    fn a_partner_set_keeps_leaves_past_one_hundred_twenty_eight() {
        use crate::boolean::nary::LeafSet;
        let leaves = 201;
        let shared = |owner: usize,
                      coords: [[f64; 3]; 4],
                      ids: [u64; 4],
                      partners: [Option<usize>; 4],
                      also: Vec<LeafSet>| {
            let sources = partners
                .into_iter()
                .map(|p| {
                    if p.is_some() {
                        CellSegmentSource::Trace
                    } else {
                        CellSegmentSource::FaceBoundary
                    }
                })
                .collect();
            let Some(geometry) = FragmentGeometry::from_parts_with_sources_and_partners(
                FaceRef::new(owner, 0),
                0,
                coords.to_vec(),
                vec![vec![0, 1, 2, 3]],
                ids.to_vec(),
                sources,
                partners.to_vec(),
            ) else {
                unreachable!("an audited cell geometry");
            };
            let mut bits = vec![false; leaves];
            if let Some(bit) = bits.get_mut(owner) {
                *bit = true;
            }
            Fragment::certified(Signature::from_bits(&bits), geometry.with_edge_also(also))
        };
        let far: LeafSet = [200].into_iter().collect();
        let left = shared(
            0,
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            [0, 1, 2, 3],
            [None, Some(150), None, None],
            vec![LeafSet::new(), far, LeafSet::new(), LeafSet::new()],
        );
        let right = shared(
            0,
            [
                [1.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
            ],
            [1, 4, 5, 2],
            [None, None, None, Some(1)],
            vec![],
        );
        let fragments = Fragments::new(vec![left, right]);
        let super::FragmentGraphOutput {
            also_cells: cells,
            also_flips: flips,
            ..
        } = super::fragment_graph_and_partner_sets(&fragments, &[], true, true);
        assert!(cells.contains(&(0, 1, 2)));
        let set = flips
            .get(&(0, 1, 2))
            .must("the shared trace cell has a partner set");
        assert_eq!(set.iter().collect::<Vec<_>>(), vec![1, 150, 200]);
    }

    #[test]
    fn t15_coincident_leaves_does_not_collapse_1e6_gap_at_far() {
        let far = [1234.5678, -2345.6789, 3456.7891];
        let a = LeafSolid::from_boundary(
            0,
            box_boundary(far, [far[0] + 10.0, far[1] + 10.0, far[2] + 10.0]),
        );
        let b = LeafSolid::from_boundary(
            1,
            box_boundary(
                [far[0] + 2.0, far[1] + 2.0, far[2] + 10.0 + 1.0e-6], // H-3: test gap
                [far[0] + 8.0, far[1] + 8.0, far[2] + 14.0],
            ),
        );
        let leaves = [a, b];
        let facets: Vec<super::FacetIndex> = leaves.iter().map(super::FacetIndex::of).collect();
        let exact_diag = super::super::incidence::ExactBand::from_span((300.0_f64).sqrt())
            .with_arithmetic(super::super::incidence::ArithmeticBound::of_coords(&[
                far,
                [far[0] + 10.0, far[1] + 10.0, far[2] + 10.0],
            ]));
        assert!(
            facets[0].band < 1.0e-6 && facets[1].band < 1.0e-6 && exact_diag < 1.0e-6, // H-3: test assertion
            "translation-invariant FacetIndex / ExactBand at FAR must be < 1e-6: {:?} ({exact_diag:e})", // H-3: test assert
            facets.iter().map(|f| f.band).collect::<Vec<_>>()
        );
        assert!(
            (facets[0].band - exact_diag).abs() <= 1.0e-12, // H-3: test equality tolerance
            "FacetIndex::of should agree with ExactBand at FAR: {} vs {exact_diag}",
            facets[0].band
        );
        let probe = [far[0] + 5.0, far[1] + 5.0, far[2] + 10.0];
        assert_eq!(
            leaf_membership(probe, &leaves[1]),
            Some(false),
            "1e-6 gap at FAR must remain strictly outside B in leaf_membership" // H-3: test assert
        );
        assert_eq!(
            leaf_membership(probe, &leaves[0]),
            None,
            "probe on A's top face at FAR must register on A's boundary"
        );
        // Face 1 on box_boundary is the top face z = z_hi.
        let top_coords = vec![
            [far[0], far[1], far[2] + 10.0],
            [far[0] + 10.0, far[1], far[2] + 10.0],
            [far[0] + 10.0, far[1] + 10.0, far[2] + 10.0],
            [far[0], far[1] + 10.0, far[2] + 10.0],
        ];
        let geom = FragmentGeometry::from_parts(
            FaceRef::new(0, 1),
            0,
            top_coords,
            vec![vec![0, 1, 2, 3]],
            vec![1, 2, 3, 4],
        )
        .must("top face fragment");
        let frags = Fragments::new(vec![Fragment::certified(
            Signature::from_bits(&[true, false]),
            geom,
        )]);
        let coinc = super::coincident_leaves(&frags, 0, 0, &leaves, &facets);
        assert!(
            coinc.is_empty(),
            "1e-6 gap at FAR must NOT be reported as coincident: {coinc:?}" // H-3: test assert
        );
    }

    #[test]
    fn tier2_clearance_preserves_one_micron_planar_gap_and_curved_band() {
        let extent = 10.0;
        let arith = crate::boolean::incidence::ArithmeticBound::of_coords(&[[0.0, 0.0, 0.0]]);
        let planar = super::tier2_clearance(extent, arith, true);
        let curved = super::tier2_clearance(extent, arith, false);
        assert!(
            planar < 1.0e-6, // H-3: test threshold verifying sub-micron planar clearance
            "all-planar tier2_clearance must stay below a one-micron gap (got {planar:e})"
        );
        assert!(
            curved >= super::TIER2_CLEARANCE_REL * extent,
            "curved tier2_clearance must preserve TIER2_CLEARANCE_REL * extent (got {curved:e})"
        );
        assert!(planar < curved);
    }
}
