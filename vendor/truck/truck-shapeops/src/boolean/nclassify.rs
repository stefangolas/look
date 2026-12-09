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
    eval_fragment_face, CellSegmentSource, FragmentGeometry, Fragments, LeafBoundary, LeafSet,
    LeafSolid,
};
use super::seed_float::{self, boundary_extent};
use super::select::{FragmentSignature, Signatures};
use super::trace1_partner::push_bidirectional;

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
    let (adjacency, cochain, authored_edges, trace_edges, unpaired_cells) =
        fragment_graph_and_cochain(
            fragments,
            if any_pruned { &pruned } else { &[] },
            leaf_count,
        );
    lap("cochain");
    if leaf_count > 2 {
        if let Some((fragment, detail)) = empty_crossing_trace_refusal(&adjacency, &cochain) {
            // LOOK_PARTNERLESS_TRACE (diagnostic): the fragment, its face and
            // every boundary 1-cell with its source and crossing set.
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
                                    "PARTNERCELL fragment={index} face={}:{} source={:?} crossings={:?} loop_edges={}",
                                    geometry.provenance().leaf(),
                                    geometry.provenance().face(),
                                    geometry.edge_sources().get(k),
                                    geometry.crossing_set(k),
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
                            "PARTNERLESS   {a:#x}->{b:#x} source={:?} crossings={:?}",
                            geometry.edge_sources().get(index),
                            geometry.crossing_set(index)
                        );
                    }
                }
            }
            return Err(seed_uncertified(fragment, &detail));
        }
    }

    lap("leaf_count_check");
    let enclosures: Vec<Option<[[f64; 3]; 2]>> = leaves.iter().map(leaf_enclosure).collect();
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
    enum SeedSlot {
        Certified(usize, usize),
        Float {
            component_no: usize,
            owner: usize,
            other: usize,
            first: usize,
        },
    }
    let mut seed_plan: Vec<SeedSlot> = Vec::new();
    let mut float_inputs: Vec<(usize, usize, usize, usize)> = Vec::new();
    for (component_no, component) in components.iter().enumerate() {
        let Some(&first) = component.first() else {
            continue;
        };
        if pruned.get(first).copied().unwrap_or(false) {
            continue;
        }
        let owner = owners[first];
        for other in 0..leaf_count {
            if other == owner || !super::interact::leaves_interact(owner, other) {
                continue;
            }
            let Some(enclosure) = enclosures[other] else {
                return Err(seed_uncertified(
                    first,
                    &format!("leaf {other} has no face enclosure"),
                ));
            };
            let enclosures_certified = leaves[owner].boundary().enclosure_notes().is_empty()
                && leaves[other].boundary().enclosure_notes().is_empty();
            let scan_started = std::time::Instant::now();
            let mut chosen = None;
            if enclosures_certified {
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
            }
            seed_cost.2 += scan_started.elapsed().as_nanos();
            if let Some(fragment) = chosen {
                seed_cost.0 += 1;
                seed_plan.push(SeedSlot::Certified(fragment, other));
            } else {
                seed_cost.1 += 1;
                let idx = float_inputs.len();
                float_inputs.push((component_no, owner, other, first));
                seed_plan.push(SeedSlot::Float {
                    component_no,
                    owner,
                    other,
                    first: idx,
                });
            }
        }
    }
    let choose_started = std::time::Instant::now();
    let float_results: Vec<(Option<(usize, bool, bool)>, Vec<super::witness::Captured>)> =
        if float_inputs.len() >= 2 {
            super::contact::par_map(&float_inputs, |&(component_no, owner, other, _)| {
                super::witness::capture(|| {
                    seed_float::choose_seed(
                        None,
                        &components[component_no],
                        fragments,
                        leaves.get(other),
                        owner,
                        component_no,
                        leaves.get(owner),
                        other,
                    )
                })
            })
        } else {
            float_inputs
                .iter()
                .map(|&(component_no, owner, other, _)| {
                    (
                        seed_float::choose_seed(
                            None,
                            &components[component_no],
                            fragments,
                            leaves.get(other),
                            owner,
                            component_no,
                            leaves.get(owner),
                            other,
                        ),
                        Vec::new(),
                    )
                })
                .collect()
        };
    seed_cost.3 += choose_started.elapsed().as_nanos();

    for slot in seed_plan {
        let (fragment, other, inside, certified) = match slot {
            SeedSlot::Certified(fragment, other) => (fragment, other, false, true),
            SeedSlot::Float {
                component_no,
                owner,
                other,
                first,
            } => {
                let (res, captured) = &float_results[first];
                if !captured.is_empty() {
                    super::witness::replay(captured);
                }
                let Some((fragment, inside, certified)) = *res else {
                    let orig_first = float_inputs[first].3;
                    return Err(seed_uncertified(
                        orig_first,
                        &format!(
                            "no seed of leaf {owner} component {component_no} classifies against leaf {other}"
                        ),
                    ));
                };
                (fragment, other, inside, certified)
            }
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
    let multi_leaf_cells = cochain.multi_leaf_cell_count();
    if multi_leaf_cells > 0 {
        crate::boolean::witness::event_by("r4", "partner_set_cells", multi_leaf_cells as u64);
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
    let mut coincident_all: Vec<Vec<(usize, bool)>> = if owners.len() >= 8 {
        let _ = super::membership::surface_index(leaves);
        let items: Vec<(usize, usize)> = owners.iter().copied().enumerate().collect();
        let raw = super::contact::par_map(&items, |&(fragment, owner)| {
            super::witness::capture(|| {
                if pruned[fragment] {
                    Vec::new()
                } else {
                    coincident_leaves(fragments, fragment, owner, leaves, &facets)
                }
            })
        });
        let mut out = Vec::with_capacity(raw.len());
        for (list, captured) in raw {
            if !captured.is_empty() {
                super::witness::replay(&captured);
            }
            out.push(list);
        }
        out
    } else {
        owners
            .iter()
            .enumerate()
            .map(|(fragment, owner)| {
                if pruned[fragment] {
                    Vec::new()
                } else {
                    coincident_leaves(fragments, fragment, *owner, leaves, &facets)
                }
            })
            .collect()
    };
    let mut coincident_of: Vec<BTreeSet<usize>> = coincident_all
        .iter()
        .map(|list| list.iter().map(|(other, _)| *other).collect())
        .collect();
    let count = coincident_of.iter().filter(|set| !set.is_empty()).count();
    crate::boolean::witness::event_by("r4", "coincident_bit_free", count as u64);
    // @witness(r4.coincident_bit_free)
    let (cycle_checked, cycle_mismatches) = check_cochain_cycle_consistency(
        &owners,
        &adjacency,
        &cochain,
        &on_surface,
        &coincident_of,
        &pruned,
    );
    if cycle_checked > 0 {
        crate::boolean::witness::event_by("r4", "a1_cycle_checked", cycle_checked as u64);
        // @witness(r4.a1_cycle_checked)
    }
    if cycle_mismatches > 0 {
        crate::boolean::witness::event_by("r4", "a1_cycle_mismatch", cycle_mismatches as u64);
        // @witness(r4.a1_cycle_mismatch)
    }
    let mut direct_seeded = 0usize;
    lap("pre_propagate");
    // Outside a shared pass every pair of leaves interacts.
    let masked = super::interact::masked();
    let words = leaf_count.max(1).div_ceil(64);
    let frag_count = labels.len();
    let mut decided_words = vec![0u64; frag_count * words];
    let mut val_words = vec![0u64; frag_count * words];
    for (fragment, row) in labels.iter().enumerate() {
        let base = fragment * words;
        for (bit, &val) in row.iter().enumerate() {
            if let Some(inside) = val {
                decided_words[base + bit / 64] |= 1u64 << (bit % 64);
                if inside {
                    val_words[base + bit / 64] |= 1u64 << (bit % 64);
                }
            }
        }
    }
    let mut coinc_words = vec![0u64; frag_count * words];
    for (fragment, list) in coincident_all.iter().enumerate() {
        let base = fragment * words;
        for &(other, _) in list {
            if other < leaf_count {
                coinc_words[base + other / 64] |= 1u64 << (other % 64);
            }
        }
    }
    let interact_words: Vec<u64> = if masked {
        let mut table = vec![0u64; leaf_count * words];
        for owner in 0..leaf_count {
            let base = owner * words;
            for bit in 0..leaf_count {
                if super::interact::leaves_interact(owner, bit) {
                    table[base + bit / 64] |= 1u64 << (bit % 64);
                }
            }
        }
        table
    } else {
        Vec::new()
    };
    let tail_mask = if leaf_count == 0 {
        0u64
    } else if leaf_count % 64 == 0 {
        u64::MAX
    } else {
        (1u64 << (leaf_count % 64)) - 1
    };
    let word_valid_mask = |w: usize| -> u64 {
        if leaf_count == 0 {
            0
        } else if w + 1 == words {
            tail_mask
        } else {
            u64::MAX
        }
    };
    let mut scratch_delta = vec![0u64; words];
    let mut scratch_block = vec![0u64; words];
    let mut scratch_delta_bits: Vec<usize> = Vec::new();
    loop {
        while let Some(fragment) = queue.pop_front() {
            let owner = owners[fragment];
            let f_base = fragment * words;
            for (edge_pos, &(neighbor, kind, cell, _)) in
                adjacency.get(fragment).into_iter().flatten().enumerate()
            {
                if neighbor == fragment {
                    continue;
                }
                let delta = cochain.edge_crossing_set(fragment, edge_pos);
                let surface_block = if kind == EdgeKind::Authored {
                    on_surface.get(&(owner, cell.0.min(cell.1), cell.0.max(cell.1)))
                } else {
                    None
                };
                let neighbor_owner = owners[neighbor];
                let n_base = neighbor * words;

                scratch_delta_bits.clear();
                for bit in delta.iter() {
                    if bit != owner && bit < leaf_count {
                        scratch_delta[bit / 64] |= 1u64 << (bit % 64);
                        scratch_delta_bits.push(bit);
                    }
                }
                for w in 0..words {
                    let mut blk = coinc_words[f_base + w] | coinc_words[n_base + w];
                    if masked {
                        blk |= !interact_words[owner * words + w]
                            | !interact_words[neighbor_owner * words + w];
                    }
                    scratch_block[w] = blk;
                }
                if let Some(leaves_on) = surface_block {
                    for &bit in leaves_on {
                        if bit < leaf_count {
                            scratch_block[bit / 64] |= 1u64 << (bit % 64);
                        }
                    }
                }

                let mut changed = false;
                for w in 0..words {
                    let transferable =
                        decided_words[f_base + w] & !scratch_block[w] & word_valid_mask(w);
                    let implied = val_words[f_base + w] ^ scratch_delta[w];
                    let nd = decided_words[n_base + w];
                    let nv = val_words[n_base + w];
                    let mut conf = transferable & nd & (nv ^ implied);
                    while conf != 0 {
                        let tz = conf.trailing_zeros() as usize;
                        conf &= conf - 1;
                        let bit = w * 64 + tz;
                        if collect_all {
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
                        } else {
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
                        }
                    }
                    let new_bits = transferable & !nd;
                    if new_bits != 0 {
                        decided_words[n_base + w] = nd | new_bits;
                        val_words[n_base + w] = (nv & !new_bits) | (implied & new_bits);
                        changed = true;
                    }
                }
                for &bit in &scratch_delta_bits {
                    scratch_delta[bit / 64] &= !(1u64 << (bit % 64));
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
        'find: for fragment in 0..frag_count {
            let f_base = fragment * words;
            for w in 0..words {
                let mut missing =
                    !(decided_words[f_base + w] | coinc_words[f_base + w]) & word_valid_mask(w);
                while missing != 0 {
                    let tz = missing.trailing_zeros() as usize;
                    missing &= missing - 1;
                    let bit = w * 64 + tz;
                    let Some(geometry) = fragments.fragments()[fragment].geometry() else {
                        continue;
                    };
                    let Some(raw_sample) = seed_float::fragment_sample_point(geometry) else {
                        continue;
                    };
                    let sample = seed_float::surface_projected_sample(
                        &leaves[owners[fragment]],
                        geometry,
                        raw_sample,
                    );
                    let (answer, _) = seed_float::point_in_solid(sample, &leaves[bit]);
                    if let Some(inside) = answer {
                        decided_words[f_base + w] |= 1u64 << tz;
                        if inside {
                            val_words[f_base + w] |= 1u64 << tz;
                        }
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
    for (fragment, row) in labels.iter_mut().enumerate() {
        let base = fragment * words;
        for (bit, slot) in row.iter_mut().enumerate() {
            let (w, b) = (bit / 64, bit % 64);
            if ((decided_words[base + w] >> b) & 1) != 0 {
                *slot = Some(((val_words[base + w] >> b) & 1) != 0);
            }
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
    let mut vote_conflicts = 0usize;
    let mut post_fallback_mismatches = 0u64;
    let had_propagation_conflict = propagation_conflict.is_some();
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
            let Some(raw_sample) = geometry.and_then(|geometry| {
                seed_float::most_interior_sample(geometry)
                    .or_else(|| seed_float::fragment_sample_point(geometry))
            }) else {
                undecided += 1;
                continue;
            };
            let sample = geometry.map_or(raw_sample, |g| {
                seed_float::surface_projected_sample(&leaves[*owner], g, raw_sample)
            });
            // A fragment thinner than the construction tolerance is narrower
            // than the polygon meshes' chord sag the rays test against: its
            // ray answer is not trusted, its neighbours' vote decides below.
            let input_unc = super::incidence::InputUncertainty::default_construction();
            let thin_tol = input_unc.capped_by_feature(input_unc.as_f64(), 0.1);
            let thin = geometry
                .and_then(|geometry| seed_float::fragment_inradius(geometry, sample))
                .is_some_and(|inradius| inradius < thin_tol);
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
                // A sample within the clearance band of the other leaf's true
                // surface is decided by the neighbour vote, not by its rays.
                // Measure on the exact surface (`membership::on_surface`), not
                // the corner-to-corner polygon fan, whose chord on a 90-degree
                // conic face cuts deep into the solid's interior.
                let clearance_max = 10.0 * input_unc.as_f64();
                let clearance = super::incidence::InputUncertainty::from_tau_in(clearance_max)
                    .capped_by_feature(clearance_max, 0.1);
                let near_leaf_box = enclosures[other].is_none_or(|[lo, hi]| {
                    sample[0] >= lo[0] - clearance
                        && sample[0] <= hi[0] + clearance
                        && sample[1] >= lo[1] - clearance
                        && sample[1] <= hi[1] + clearance
                        && sample[2] >= lo[2] - clearance
                        && sample[2] <= hi[2] + clearance
                });
                if near_leaf_box && super::membership::on_surface(sample, leaf, clearance) {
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
            vote_conflicts += vote_undecided_bits(
                &mut labels,
                &owners,
                &adjacency,
                &cochain,
                &on_surface,
                &coincident_of,
                leaf_count,
                "tier1",
            );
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
                        let mut agreed_same: Option<bool> = None;
                        let mut consistent = true;
                        for &n in &neighbours {
                            if let Some(&(_, same)) =
                                coincident_all[n].iter().find(|&&(b, _)| b == bit)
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
                            coincident_all[fragment].push((bit, same));
                            coincident_of[fragment].insert(bit);
                            labels[fragment][bit] = Some(false);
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
                let any_none = labels[fragment]
                    .iter()
                    .enumerate()
                    .any(|(b, v)| b != *owner && v.is_none());
                if !any_none {
                    continue;
                }
                let geometry = fragments.fragments()[fragment].geometry();
                let Some(raw_sample) = geometry.and_then(|g| {
                    seed_float::most_interior_sample(g)
                        .or_else(|| seed_float::fragment_sample_point(g))
                }) else {
                    continue;
                };
                let sample = geometry.map_or(raw_sample, |g| {
                    seed_float::surface_projected_sample(&leaves[*owner], g, raw_sample)
                });
                for (other, leaf) in leaves.iter().enumerate() {
                    if other == *owner || labels[fragment][other].is_some() {
                        continue;
                    }
                    let extent = enclosures[other]
                        .map(|[lo, hi]| (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]))
                        .unwrap_or(1.0);
                    let tier2_clearance = (TIER2_CLEARANCE_REL * extent)
                        .max(super::incidence::ArithmeticBound::of_coords(&[sample]).as_f64())
                        .max(1.0e-12 * extent);
                    let too_thin = geometry
                        .and_then(|g| seed_float::fragment_inradius(g, sample))
                        .is_some_and(|inradius| inradius < tier2_clearance);
                    if too_thin {
                        continue;
                    }
                    let near_box = enclosures[other].is_none_or(|[lo, hi]| {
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
                    if let Some(inside) = answer {
                        labels[fragment][other] = Some(inside);
                        escalated_any = true;
                        crate::boolean::witness::event("c2", "tier2_clearance_escalated");
                    }
                }
            }
            if escalated_any {
                vote_conflicts += vote_undecided_bits(
                    &mut labels,
                    &owners,
                    &adjacency,
                    &cochain,
                    &on_surface,
                    &coincident_of,
                    leaf_count,
                    "tier2",
                );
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
                            .enumerate()
                            .map(|(edge_pos, &(n, kind, cell, partner))| {
                                format!(
                                    "{n}:{kind:?}:{partner:?}:{:?}:blocked={}:crossings={:?}:own={}",
                                    labels[n].get(bit).copied().flatten(),
                                    blocked(owners[n], kind, cell, bit),
                                    cochain
                                        .edge_crossing_set(fragment, edge_pos)
                                        .iter()
                                        .collect::<Vec<_>>(),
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
        // Verify post-fallback coboundary consistency across non-coincident,
        // non-blocked shared 1-cells and record any residual disagreement.
        let mut post_mismatches = 0u64;
        for (fragment, edges) in adjacency.iter().enumerate() {
            for &(neighbor, kind, cell, _) in edges {
                if fragment >= neighbor {
                    continue;
                }
                let delta = cochain.crossing_set(owners[fragment], kind, cell);
                for bit in 0..leaf_count {
                    if bit == owners[fragment]
                        || bit == owners[neighbor]
                        || coincident_of[fragment].contains(&bit)
                        || coincident_of[neighbor].contains(&bit)
                        || blocked(owners[fragment], kind, cell, bit)
                    {
                        continue;
                    }
                    if let (Some(a), Some(b)) = (labels[fragment][bit], labels[neighbor][bit]) {
                        let flip = delta.contains(bit);
                        if (a ^ flip) != b {
                            post_mismatches += 1;
                        }
                    }
                }
            }
        }
        if post_mismatches > 0 {
            post_fallback_mismatches = post_mismatches;
            crate::boolean::witness::event_by(
                "r4",
                "post_fallback_coboundary_mismatch",
                post_mismatches,
            ); // @witness(r4.post_fallback_coboundary_mismatch)
            super::dlog::record("R4", "post_fallback_coboundary_mismatch")
                .outcome("mismatch")
                .text(|| format!("post_mismatches={post_mismatches}"))
                .emit();
        }
        eprintln!(
            "G-3A R4 direct_fallback: {detail}; fragments of leaves {conflict_leaves:?} classified by their own samples"
        );
    }
    lap("conflict_report");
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
        fill_coincident_bits(&mut labels, &coincident_all);
    }
    let (second_checked, second_mismatches) = second_sample_cross_check(
        fragments,
        leaves,
        &owners,
        &components,
        &seeds,
        &labels,
        &enclosures,
        &coincident_of,
        &pruned,
    );
    if second_checked > 0 {
        crate::boolean::witness::event_by("r4", "a1_second_sample_checked", second_checked as u64);
        // @witness(r4.a1_second_sample_checked)
    }
    if second_mismatches > 0 {
        crate::boolean::witness::event_by(
            "r4",
            "a1_second_sample_mismatch",
            second_mismatches as u64,
        );
        // @witness(r4.a1_second_sample_mismatch)
    }
    lap("cross_checks");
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
                        coincident_all[fragment].clone()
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
        let coincident = coincident_all[fragment].clone();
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
                            .enumerate()
                            .map(|(edge_pos, (n, k, c, p))| format!(
                                "{n}:{}:{:#x}-{:#x}:{p:?}:crossings={:?}",
                                k.label(),
                                c.0,
                                c.1,
                                cochain.edge_crossing_set(fragment, edge_pos).iter().collect::<Vec<_>>()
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

    let seeds_float = seeds.iter().filter(|seed| !seed.3).count();
    if vote_conflicts > 0 {
        crate::boolean::witness::event_by(
            "r4",
            "vote_coboundary_conflict_total",
            vote_conflicts as u64,
        ); // @witness(r4.vote_coboundary_conflict_total)
        super::dlog::record("R4", "vote_coboundary_conflict_total")
            .outcome("conflict")
            .text(|| format!("vote_conflicts={vote_conflicts}"))
            .emit();
    }
    let grade = classify_grade(
        seeds_float,
        cycle_mismatches,
        second_mismatches,
        vote_conflicts,
        post_fallback_mismatches,
        direct_seeded,
        had_propagation_conflict,
    );
    eprintln!(
        "G-3A R4: leaves={leaf_count} components={} seeds_certified={} seeds_float={} authored_edges={authored_edges} trace_edges={trace_edges} unpaired_cells={unpaired_cells} conflicts={vote_conflicts} cross_checks={cross_checks} cycle_mismatches={cycle_mismatches} second_checks={second_checked} second_mismatches={second_mismatches}",
        components.len(),
        seeds.iter().filter(|seed| seed.3).count(),
        seeds_float
    );
    Ok(Signatures::new(sides).with_grade(grade))
}

fn classify_grade(
    seeds_float: usize,
    cycle_mismatches: usize,
    second_mismatches: usize,
    vote_conflicts: usize,
    post_mismatches: u64,
    direct_seeded: usize,
    had_propagation_conflict: bool,
) -> super::nary::ConstructionGrade {
    let mut grade = super::nary::ConstructionGrade::CERTIFIED;
    if seeds_float > 0
        || cycle_mismatches > 0
        || second_mismatches > 0
        || vote_conflicts > 0
        || post_mismatches > 0
        || direct_seeded > 0
        || had_propagation_conflict
    {
        grade.join(&truck_epistemics::P2Grade::FloatDecided, 0.0);
    }
    grade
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
        for &(_, kind, cell, _) in edges {
            if kind == EdgeKind::Authored {
                wanted.insert((owners[fragment], cell.0.min(cell.1), cell.0.max(cell.1)));
            }
        }
    }
    let mut found: rustc_hash::FxHashMap<(usize, u64, u64), Vec<usize>> =
        rustc_hash::FxHashMap::default();
    let mut tested: rustc_hash::FxHashSet<(usize, u64, u64)> =
        rustc_hash::FxHashSet::with_capacity_and_hasher(wanted.len(), Default::default());
    if wanted.is_empty() {
        return found;
    }
    // Discovery once for all leaves (reusing the cached face spatial index).
    let surfaces = super::membership::surface_index(leaves);
    let max_band = facets.iter().map(|f| f.band).fold(0.0f64, f64::max);
    let mut tasks: Vec<((usize, u64, u64), [f64; 3], [f64; 3], [f64; 3])> = Vec::new();
    for (fragment, owner) in owners.iter().enumerate() {
        let Some(geometry) = fragments.fragments()[fragment].geometry() else {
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
                let chord_mid = [
                    (a[0] + b[0]) / 2.0,
                    (a[1] + b[1]) / 2.0,
                    (a[2] + b[2]) / 2.0,
                ];
                // On a curved RationalNet edge (e.g. a circular cap rim meeting
                // a tangent sphere), the straight chord midpoint sags off the
                // true curve by R*(1 - cos(dtheta/2)) > band. Evaluate the true
                // curve midpoint at the UV midpoint when the loop endpoints
                // agree with the net.
                let mid = net
                    .and_then(|n| {
                        let (&uva, &uvb) = (uvs.get(ia)?, uvs.get(ib)?);
                        let pa = n.eval_uv(uva)?;
                        let pb = n.eval_uv(uvb)?;
                        let chord_tol = super::incidence::InputUncertainty::from_tau_in(1.0e-3)
                            .capped_by_feature(1.0e-3, 1.0e-3)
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
                    })
                    .unwrap_or(chord_mid);
                tasks.push((key, a, b, mid));
            }
        }
    }
    if tasks.len() >= 16 {
        let hits = super::contact::par_map(&tasks, |&(key, a, b, mid)| {
            surfaces.leaves_on_segment(a, b, mid, key.0, max_band, |leaf| facets[leaf].band)
        });
        for ((key, _, _, _), hit) in tasks.into_iter().zip(hits) {
            if !hit.is_empty() {
                found.insert(key, hit);
            }
        }
    } else {
        for (key, a, b, mid) in tasks {
            let hit =
                surfaces.leaves_on_segment(a, b, mid, key.0, max_band, |leaf| facets[leaf].band);
            if !hit.is_empty() {
                found.insert(key, hit);
            }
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
    for fragment in 0..labels.len() {
        if labels[fragment].iter().all(|bit| bit.is_some()) {
            continue;
        }
        let coincident = coincident_all[fragment].clone();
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
/// translation-invariant [`FacetIndex`] bands so unowned `membership`'s
/// `1 + |x|` floor never collapses `1e-6` gaps at large world coordinates.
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
    let Some(sample) = seed_float::exact_interior_sample(&leaves[owner], geometry) else {
        return Vec::new();
    };
    let raw = super::membership::coincident(sample, owner, geometry.provenance().face(), leaves)
        .unwrap_or_default();
    if raw.is_empty() {
        return raw;
    }
    let is_planar = super::float_cover::face_surface(&leaves[owner], geometry.provenance())
        .is_ok_and(|fs| fs.surface.is_planar());
    if !is_planar {
        return raw;
    }
    let own_band = facets.get(owner).map_or(0.0, |f| f.band);
    if !super::membership::on_surface(sample, &leaves[owner], own_band) {
        return raw;
    }
    raw.into_iter()
        .filter(|&(other, _)| {
            let band = own_band.max(facets.get(other).map_or(0.0, |f| f.band));
            super::membership::on_surface(sample, &leaves[other], band)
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

static EMPTY_LEAF_SET: LeafSet = LeafSet::new();

/// Authority A1: unified crossing cochain $\delta(e) \in \mathbb{F}_2^n$ on the
/// fragment adjacency graph. Single owner of which leaves change side across
/// each 1-cell `e`.
pub(crate) struct CrossingCochain {
    /// Per-fragment adjacency edge crossing sets, aligned 1:1 with `adjacency[fragment]`.
    per_edge: Vec<Vec<LeafSet>>,
    /// Deterministic lookup by undirected cell `(owner, lo, hi)`.
    by_cell: BTreeMap<(usize, u64, u64), LeafSet>,
}

impl CrossingCochain {
    /// Single-authority lookup of $\delta(e)$ for undirected cell `cell` on `owner`.
    pub(crate) fn crossing_set(&self, owner: usize, kind: EdgeKind, cell: (u64, u64)) -> &LeafSet {
        if kind != EdgeKind::Trace {
            return &EMPTY_LEAF_SET;
        }
        let key = (owner, cell.0.min(cell.1), cell.0.max(cell.1));
        self.by_cell.get(&key).unwrap_or(&EMPTY_LEAF_SET)
    }

    /// O(1) slice access aligned with `adjacency[fragment][edge_pos]`.
    pub(crate) fn edge_crossing_set(&self, fragment: usize, edge_pos: usize) -> &LeafSet {
        self.per_edge
            .get(fragment)
            .and_then(|row| row.get(edge_pos))
            .unwrap_or(&EMPTY_LEAF_SET)
    }

    /// Number of trace 1-cells crossing more than one leaf.
    pub(crate) fn multi_leaf_cell_count(&self) -> usize {
        self.by_cell.values().filter(|set| set.len() > 1).count()
    }
}

/// Refuses when `leaf_count > 2` and any trace 1-cell has an empty crossing set.
fn empty_crossing_trace_refusal(
    adjacency: &[Vec<GraphEdge>],
    cochain: &CrossingCochain,
) -> Option<(usize, String)> {
    let mut missing: BTreeSet<(u64, u64)> = BTreeSet::new();
    let mut first_fragment = None;
    for (fragment, edges) in adjacency.iter().enumerate() {
        for (edge_pos, &(_, kind, cell, _)) in edges.iter().enumerate() {
            if kind != EdgeKind::Trace || !cochain.edge_crossing_set(fragment, edge_pos).is_empty()
            {
                continue;
            }
            let key = (cell.0.min(cell.1), cell.0.max(cell.1));
            if missing.insert(key) && first_fragment.is_none() {
                first_fragment = Some(fragment);
            }
        }
    }
    let first = missing.iter().next().copied()?;
    let fragment = first_fragment.unwrap_or(0);
    Some((
        fragment,
        format!(
            "T3 propagation for n>2 needs the partner leaf on trace 1-cells: partnerless_edges={} first_cell=({}, {})",
            missing.len(),
            first.0,
            first.1
        ),
    ))
}

#[allow(clippy::too_many_arguments)]
fn vote_undecided_bits(
    labels: &mut [Vec<Option<bool>>],
    owners: &[usize],
    adjacency: &[Vec<GraphEdge>],
    cochain: &CrossingCochain,
    on_surface: &rustc_hash::FxHashMap<(usize, u64, u64), Vec<usize>>,
    coincident_of: &[BTreeSet<usize>],
    leaf_count: usize,
    tier_label: &str,
) -> usize {
    let mut conflicts = 0usize;
    let mut active_frags: Vec<usize> = (0..labels.len())
        .filter(|&fragment| {
            (0..leaf_count).any(|bit| {
                labels[fragment][bit].is_none() && !coincident_of[fragment].contains(&bit)
            })
        })
        .collect();
    loop {
        if active_frags.is_empty() {
            break;
        }
        let mut assigned: Vec<(usize, usize, bool)> = Vec::new();
        let mut next_active: Vec<usize> = Vec::with_capacity(active_frags.len());
        for &fragment in &active_frags {
            let mut still_has_undecided = false;
            for bit in 0..leaf_count {
                if labels[fragment][bit].is_some() || coincident_of[fragment].contains(&bit) {
                    continue;
                }
                let (mut yes, mut no) = (0usize, 0usize);
                for (edge_pos, &(neighbor, kind, cell, _)) in
                    adjacency.get(fragment).into_iter().flatten().enumerate()
                {
                    let neighbor_blocked = kind == EdgeKind::Authored
                        && on_surface
                            .get(&(owners[neighbor], cell.0.min(cell.1), cell.0.max(cell.1)))
                            .is_some_and(|leaves_on| leaves_on.contains(&bit));
                    if neighbor_blocked || coincident_of[neighbor].contains(&bit) {
                        continue;
                    }
                    let Some(value) = labels[neighbor][bit] else {
                        continue;
                    };
                    let flip = cochain.edge_crossing_set(fragment, edge_pos).contains(bit);
                    let implied = if flip { !value } else { value };
                    if implied {
                        yes += 1;
                    } else {
                        no += 1;
                    }
                }
                if yes > 0 && no > 0 {
                    conflicts += 1;
                    crate::boolean::witness::event("r4", "vote_coboundary_conflict"); // @witness(r4.vote_coboundary_conflict)
                    super::dlog::record("R4", "vote_coboundary_conflict")
                        .outcome("conflict")
                        .text(|| {
                            format!(
                                "{tier_label} fragment {fragment} bit {bit}: {yes} yes vs {no} no"
                            )
                        })
                        .emit();
                }
                if yes != no {
                    assigned.push((fragment, bit, yes > no));
                } else {
                    still_has_undecided = true;
                }
            }
            if still_has_undecided {
                next_active.push(fragment);
            }
        }
        if assigned.is_empty() {
            break;
        }
        for (fragment, bit, value) in assigned {
            labels[fragment][bit] = Some(value);
        }
        active_frags = next_active;
    }
    conflicts
}

/// Authority A1 postcondition: linear-time spanning-forest cycle consistency
/// ($\bigoplus_{e \in C} \delta(e) = 0$ over unblocked 1-cells) recorded as
/// witness/dlog evidence. Build-first: never converts a valid construction
/// into a refusal.
fn check_cochain_cycle_consistency(
    owners: &[usize],
    adjacency: &[Vec<GraphEdge>],
    cochain: &CrossingCochain,
    on_surface: &rustc_hash::FxHashMap<(usize, u64, u64), Vec<usize>>,
    coincident_of: &[BTreeSet<usize>],
    pruned: &[bool],
) -> (usize, usize) {
    let n = owners.len();
    let mut visited = vec![false; n];
    let mut potential: Vec<LeafSet> = vec![LeafSet::new(); n];
    let mut tree_parent_edge: Vec<Option<(usize, (u64, u64))>> = vec![None; n];
    let mut comp_verts: Vec<usize> = Vec::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut checked_edges = 0usize;
    let mut mismatches = 0usize;

    for start in 0..n {
        if visited[start] || pruned.get(start).copied().unwrap_or(false) {
            continue;
        }
        visited[start] = true;
        comp_verts.clear();
        queue.clear();
        queue.push_back(start);
        let owner = owners[start];
        let mut comp_blocked = LeafSet::singleton(owner);

        while let Some(u) = queue.pop_front() {
            comp_verts.push(u);
            for &bit in &coincident_of[u] {
                comp_blocked.insert(bit);
            }
            for (edge_pos, &(v, kind, cell, _)) in
                adjacency.get(u).into_iter().flatten().enumerate()
            {
                if pruned.get(v).copied().unwrap_or(false) || v == u {
                    continue;
                }
                let key = (cell.0.min(cell.1), cell.0.max(cell.1));
                if kind == EdgeKind::Authored {
                    if let Some(leaves_on) = on_surface.get(&(owner, key.0, key.1)) {
                        for &bit in leaves_on {
                            comp_blocked.insert(bit);
                        }
                    }
                }
                if !visited[v] {
                    visited[v] = true;
                    let mut next_pot = potential[u].clone();
                    next_pot.xor_with(cochain.edge_crossing_set(u, edge_pos));
                    potential[v] = next_pot;
                    tree_parent_edge[v] = Some((u, key));
                    queue.push_back(v);
                }
            }
        }

        for &u in &comp_verts {
            for (edge_pos, &(v, kind, cell, _)) in
                adjacency.get(u).into_iter().flatten().enumerate()
            {
                if u >= v || pruned.get(v).copied().unwrap_or(false) {
                    continue;
                }
                let key = (cell.0.min(cell.1), cell.0.max(cell.1));
                if tree_parent_edge[v] == Some((u, key)) || tree_parent_edge[u] == Some((v, key)) {
                    continue;
                }
                checked_edges += 1;
                let mut cycle_xor = potential[u].clone();
                cycle_xor.xor_with(&potential[v]);
                cycle_xor.xor_with(cochain.edge_crossing_set(u, edge_pos));
                cycle_xor.difference_with(&comp_blocked);
                if !cycle_xor.is_empty() {
                    mismatches += 1;
                    let bits: Vec<usize> = cycle_xor.iter().collect();
                    super::dlog::record("R4", "a1_cycle_mismatch")
                        .outcome("mismatch")
                        .text(|| {
                            format!(
                                "owner={owner} u={u} v={v} kind={} cell=({:#x},{:#x}) bits={bits:?}",
                                kind.label(),
                                key.0,
                                key.1
                            )
                        })
                        .emit();
                }
            }
        }
    }

    (checked_edges, mismatches)
}

/// Authority A1 completeness check: at a second, independent interior sample
/// per `(component, other)` (distinct from the component's seed fragment),
/// compare the propagated signature bit with a direct membership query,
/// recorded as evidence without turning valid constructions into refusals.
#[allow(clippy::too_many_arguments)]
fn second_sample_cross_check(
    fragments: &Fragments,
    leaves: &[LeafSolid],
    owners: &[usize],
    components: &[Vec<usize>],
    seeds: &[(usize, usize, bool, bool)],
    labels: &[Vec<Option<bool>>],
    enclosures: &[Option<[[f64; 3]; 2]>],
    coincident_of: &[BTreeSet<usize>],
    pruned: &[bool],
) -> (usize, usize) {
    let mut comp_of = vec![usize::MAX; owners.len()];
    for (cno, comp) in components.iter().enumerate() {
        for &frag in comp {
            if let Some(slot) = comp_of.get_mut(frag) {
                *slot = cno;
            }
        }
    }
    let mut seed_by_comp_other: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for &(frag, other, _, _) in seeds {
        let cno = comp_of.get(frag).copied().unwrap_or(usize::MAX);
        if cno != usize::MAX {
            seed_by_comp_other.entry((cno, other)).or_insert(frag);
        }
    }

    let mut checked = 0usize;
    let mut mismatches = 0usize;
    let mut tasks: Vec<(usize, usize, usize, usize)> = Vec::new();
    for (cno, component) in components.iter().enumerate() {
        if component.len() < 2 {
            continue;
        }
        let Some(&first) = component.first() else {
            continue;
        };
        if pruned.get(first).copied().unwrap_or(false) {
            continue;
        }
        let owner = owners[first];
        let owner_certified = leaves[owner].boundary().enclosure_notes().is_empty();
        for (other, leaf) in leaves.iter().enumerate() {
            if other == owner || !super::interact::leaves_interact(owner, other) {
                continue;
            }
            let Some(&seed_frag) = seed_by_comp_other.get(&(cno, other)) else {
                continue;
            };
            let seed_val = labels[seed_frag][other];
            let candidate = component
                .iter()
                .copied()
                .find(|&f| {
                    f != seed_frag
                        && !pruned.get(f).copied().unwrap_or(false)
                        && !coincident_of[f].contains(&other)
                        && labels[f][other].is_some()
                        && labels[f][other] != seed_val
                })
                .or_else(|| {
                    component.iter().copied().rev().find(|&f| {
                        f != seed_frag
                            && !pruned.get(f).copied().unwrap_or(false)
                            && !coincident_of[f].contains(&other)
                            && labels[f][other].is_some()
                    })
                });
            let Some(f2) = candidate else {
                continue;
            };
            let Some(geometry) = fragments.fragments()[f2].geometry() else {
                continue;
            };
            let enclosures_certified =
                owner_certified && leaf.boundary().enclosure_notes().is_empty();
            if enclosures_certified {
                if let (Some(own), Some(other_box)) = (
                    leaves[owner]
                        .boundary()
                        .face_bbox(geometry.provenance().face() as usize),
                    enclosures[other],
                ) {
                    if disjoint_enclosures(own, other_box) {
                        checked += 1;
                        if labels[f2][other] != Some(false) {
                            mismatches += 1;
                            super::dlog::record("R4", "a1_second_sample_mismatch")
                                .outcome("mismatch")
                                .text(|| {
                                    format!(
                                        "owner={owner} comp={cno} f2={f2} other={other} propagated={:?} direct=false(disjoint)",
                                        labels[f2][other]
                                    )
                                })
                                .emit();
                        }
                        continue;
                    }
                }
            }
            tasks.push((cno, owner, f2, other));
        }
    }
    let eval_task =
        |&(cno, owner, f2, other): &(usize, usize, usize, usize)| -> (bool, Option<String>) {
            let Some(geometry) = fragments.fragments()[f2].geometry() else {
                return (false, None);
            };
            let leaf = &leaves[other];
            let Some(raw_sample) = seed_float::most_interior_sample(geometry)
                .or_else(|| seed_float::fragment_sample_point(geometry))
            else {
                return (false, None);
            };
            let sample = seed_float::surface_projected_sample(&leaves[owner], geometry, raw_sample);
            let extent = enclosures[other]
                .map(|[lo, hi]| (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]))
                .unwrap_or(1.0);
            let clearance = (TIER2_CLEARANCE_REL * extent)
                .max(super::incidence::ArithmeticBound::of_coords(&[sample]).as_f64())
                .max(1.0e-12 * extent);
            let too_thin = seed_float::fragment_inradius(geometry, sample)
                .is_some_and(|inradius| inradius < clearance);
            if too_thin || super::membership::on_surface(sample, leaf, clearance) {
                return (false, None);
            }
            let (Some(direct_inside), _) = seed_float::point_in_solid(sample, leaf) else {
                return (false, None);
            };
            let mismatch = if labels[f2][other] != Some(direct_inside) {
                Some(format!(
                "owner={owner} comp={cno} f2={f2} other={other} propagated={:?} direct={direct_inside}",
                labels[f2][other]
            ))
            } else {
                None
            };
            (true, mismatch)
        };
    let results: Vec<(bool, Option<String>)> = if tasks.len() >= 8 {
        super::contact::par_map(&tasks, eval_task)
    } else {
        tasks.iter().map(eval_task).collect()
    };
    for (was_checked, mismatch) in results {
        if was_checked {
            checked += 1;
        }
        if let Some(msg) = mismatch {
            mismatches += 1;
            super::dlog::record("R4", "a1_second_sample_mismatch")
                .outcome("mismatch")
                .text(|| msg)
                .emit();
        }
    }
    (checked, mismatches)
}

/// Compatibility anchor keeping unowned `trace1_partner` helper symbols
/// reachable under `--release` (`#![deny(warnings)]`) while R4 uses the
/// unified [`CrossingCochain`] authority.
#[doc(hidden)]
pub fn legacy_trace1_partner_compat(
    left: Option<usize>,
    right: Option<usize>,
    owner: usize,
    leaf_count: usize,
) -> (Option<usize>, Option<usize>, Option<(usize, String)>) {
    let adjacency: Vec<Vec<GraphEdge>> = Vec::new();
    let _ = super::trace1_partner::partnerless_trace_cells(&adjacency);
    (
        super::trace1_partner::merge_partners(left, right),
        super::trace1_partner::trace_flip(EdgeKind::Trace, left, owner, leaf_count),
        super::trace1_partner::partnerless_trace_refusal(&adjacency),
    )
}

pub(crate) fn fragment_graph(fragments: &Fragments) -> (Vec<Vec<GraphEdge>>, usize, usize, usize) {
    let (adjacency, _, authored, trace, unpaired) = fragment_graph_and_cochain(fragments, &[], 0);
    (adjacency, authored, trace, unpaired)
}

/// Deterministic single-pass builder for the fragment graph and unified
/// [`CrossingCochain`]. Uses `BTreeMap` so adjacency and cochain order never
/// depends on hash iteration.
fn fragment_graph_and_cochain(
    fragments: &Fragments,
    pruned: &[bool],
    leaf_count: usize,
) -> (Vec<Vec<GraphEdge>>, CrossingCochain, usize, usize, usize) {
    type UseEntry = (usize, CellSegmentSource, LeafSet, LeafSet);
    enum EdgeUse {
        One(UseEntry),
        Two(UseEntry, UseEntry),
        Many,
    }
    let mut adjacency: Vec<Vec<GraphEdge>> = vec![Vec::new(); fragments.len()];
    let mut per_edge: Vec<Vec<LeafSet>> = vec![Vec::new(); fragments.len()];
    let mut by_cell: BTreeMap<(usize, u64, u64), LeafSet> = BTreeMap::new();
    let mut uses: rustc_hash::FxHashMap<(usize, u64, u64), EdgeUse> =
        rustc_hash::FxHashMap::with_capacity_and_hasher(fragments.len() * 4, Default::default());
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
        let edge_crossings = geometry.edge_crossings();
        let edge_contacts = geometry.edge_contacts();
        for (edge_idx, (from, to)) in geometry.iter_edges().enumerate() {
            let Some(&source) = sources.get(edge_idx) else {
                continue;
            };
            let Some(raw_crossings) = edge_crossings.get(edge_idx) else {
                continue;
            };
            if from == to {
                unpaired_cells += 1;
                continue;
            }
            let contacts = edge_contacts.get(edge_idx).cloned().unwrap_or_default();
            let mut crossings = if source == CellSegmentSource::Trace {
                raw_crossings.clone()
            } else {
                LeafSet::new()
            };
            crossings.remove(owner);
            crossings.difference_with(&contacts);
            let lo = from.min(to);
            let hi = from.max(to);
            let key = (owner, lo, hi);
            let entry = (index, source, crossings, contacts);
            match uses.entry(key) {
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(EdgeUse::One(entry));
                }
                std::collections::hash_map::Entry::Occupied(mut slot) => match slot.get_mut() {
                    EdgeUse::One(first) => {
                        let first = std::mem::replace(
                            first,
                            (
                                0,
                                CellSegmentSource::FaceBoundary,
                                LeafSet::new(),
                                LeafSet::new(),
                            ),
                        );
                        *slot.get_mut() = EdgeUse::Two(first, entry);
                    }
                    EdgeUse::Two(_, _) | EdgeUse::Many => *slot.get_mut() = EdgeUse::Many,
                },
            }
        }
    }
    let mut ordered_uses: Vec<((usize, u64, u64), EdgeUse)> = uses.into_iter().collect();
    ordered_uses.sort_unstable_by_key(|(key, _)| *key);
    let mut authored_edges = 0usize;
    let mut trace_edges = 0usize;
    for ((owner, from, to), members) in ordered_uses {
        let (left, right) = match members {
            EdgeUse::Two(left, right) if left.0 != right.0 => (left, right),
            EdgeUse::One(_) | EdgeUse::Two(_, _) | EdgeUse::Many => {
                unpaired_cells += 1;
                continue;
            }
        };
        let (left_idx, left_source, mut left_crossings, left_contacts) = left;
        let (right_idx, right_source, right_crossings, right_contacts) = right;
        let kind = if left_source == CellSegmentSource::Trace
            || right_source == CellSegmentSource::Trace
        {
            EdgeKind::Trace
        } else {
            EdgeKind::Authored
        };
        let delta = if kind == EdgeKind::Trace {
            left_crossings.union_with(&right_crossings);
            left_crossings.difference_with(&left_contacts);
            left_crossings.difference_with(&right_contacts);
            left_crossings.remove(owner);
            if left_crossings.is_empty() && leaf_count == 2 {
                left_crossings.insert(1 - owner);
            }
            left_crossings
        } else {
            LeafSet::new()
        };
        let legacy_partner = if kind == EdgeKind::Trace {
            delta.single()
        } else {
            None
        };
        match kind {
            EdgeKind::Authored => authored_edges += 1,
            EdgeKind::Trace => {
                trace_edges += 1;
                if !delta.is_empty() {
                    by_cell.insert((owner, from, to), delta.clone());
                }
            }
        }
        push_bidirectional(
            &mut adjacency,
            left_idx,
            right_idx,
            kind,
            (from, to),
            legacy_partner,
        );
        if let Some(slot) = per_edge.get_mut(left_idx) {
            slot.push(delta.clone());
        }
        if let Some(slot) = per_edge.get_mut(right_idx) {
            slot.push(delta);
        }
    }
    (
        adjacency,
        CrossingCochain { per_edge, by_cell },
        authored_edges,
        trace_edges,
        unpaired_cells,
    )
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
        for start in 0..owners.len() {
            if owners[start] != leaf
                || visited[start]
                || pruned.get(start).copied().unwrap_or(false)
            {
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

#[allow(clippy::too_many_arguments)]
fn propagate_with_parents(
    fragments: &Fragments,
    leaves: &[LeafSolid],
    owners: &[usize],
    adjacency: &[Vec<GraphEdge>],
    components: &[Vec<usize>],
    enclosures: &[Option<[[f64; 3]; 2]>],
    exclude: Option<(usize, u64, u64)>,
    cochain: &CrossingCochain,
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
        for (edge_pos, &(neighbor, kind, cell, _)) in
            adjacency.get(fragment).into_iter().flatten().enumerate()
        {
            if exclude == Some((owner, cell.0, cell.1)) {
                continue;
            }
            let delta = cochain.edge_crossing_set(fragment, edge_pos);
            let incoming: Vec<Option<bool>> = source
                .iter()
                .enumerate()
                .map(|(bit, value)| {
                    let flip = bit != owner && delta.contains(bit);
                    value.map(|inside| if flip { !inside } else { inside })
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
    let (adjacency, cochain, _authored, _trace, _unpaired) =
        fragment_graph_and_cochain(fragments, &[], leaf_count);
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
        &cochain,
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
        &cochain,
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
        .expect("a cell with a hole")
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

    /// Authority A1: a trace 1-cell exposes one unified crossing set across
    /// all leaves (including `>128`), while authored 1-cells and other owners
    /// return empty.
    #[test]
    fn a_trace_cell_crosses_its_partner_and_every_leaf_in_its_partner_set() {
        let mut by_cell = std::collections::BTreeMap::new();
        by_cell.insert(
            (0usize, 3u64, 7u64),
            [1usize, 5, 200]
                .into_iter()
                .collect::<crate::boolean::nary::LeafSet>(),
        );
        let cochain = super::CrossingCochain {
            per_edge: Vec::new(),
            by_cell,
        };
        let cross =
            |kind: super::EdgeKind, bit| cochain.crossing_set(0, kind, (7, 3)).contains(bit);
        assert!(cross(super::EdgeKind::Trace, 1));
        assert!(cross(super::EdgeKind::Trace, 5));
        assert!(cross(super::EdgeKind::Trace, 200));
        assert!(!cross(super::EdgeKind::Trace, 0));
        assert!(!cross(super::EdgeKind::Trace, 4));
        assert!(!cross(super::EdgeKind::Authored, 5));
        // The set belongs to leaf 0's face: the same cell ids on another
        // leaf's face cross nothing.
        assert!(!cochain
            .crossing_set(2, super::EdgeKind::Trace, (3, 7))
            .contains(5));
    }

    #[test]
    fn a_partner_set_keeps_leaves_past_one_hundred_twenty_eight() {
        use crate::boolean::nary::LeafSet;
        let leaves = 201;
        let shared =
            |owner: usize, coords: [[f64; 3]; 4], ids: [u64; 4], crossings: Vec<LeafSet>| {
                let sources = crossings
                    .iter()
                    .map(|set| {
                        if set.is_empty() {
                            CellSegmentSource::FaceBoundary
                        } else {
                            CellSegmentSource::Trace
                        }
                    })
                    .collect();
                let Some(geometry) = FragmentGeometry::from_parts_with_crossings(
                    FaceRef::new(owner, 0),
                    0,
                    coords.to_vec(),
                    vec![vec![0, 1, 2, 3]],
                    ids.to_vec(),
                    sources,
                    crossings,
                ) else {
                    unreachable!("an audited cell geometry");
                };
                let mut bits = vec![false; leaves];
                bits[owner] = true;
                Fragment::certified(Signature::from_bits(&bits), geometry)
            };
        let left = shared(
            0,
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            [0, 1, 2, 3],
            vec![
                LeafSet::new(),
                [150, 200].into_iter().collect(),
                LeafSet::new(),
                LeafSet::new(),
            ],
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
            vec![
                LeafSet::new(),
                LeafSet::new(),
                LeafSet::new(),
                LeafSet::singleton(1),
            ],
        );
        let fragments = Fragments::new(vec![left, right]);
        let (_adj, cochain, _, _, _) = super::fragment_graph_and_cochain(&fragments, &[], leaves);
        let set = cochain.crossing_set(0, super::EdgeKind::Trace, (1, 2));
        assert_eq!(set.iter().collect::<Vec<_>>(), vec![1, 150, 200]);
    }

    #[test]
    fn c4_neighbor_vote_applies_full_crossing_set_past_128_and_separates_contacts() {
        use crate::boolean::nary::LeafSet;
        let leaves = 201;
        let coords0 = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let coords1 = [
            [1.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        let make_frag = |coords: [[f64; 3]; 4],
                         ids: [u64; 4],
                         edge_idx: usize,
                         cross: LeafSet,
                         contact: LeafSet| {
            let mut sources = vec![CellSegmentSource::FaceBoundary; 4];
            sources[edge_idx] = CellSegmentSource::Trace;
            let mut crossings = vec![LeafSet::new(); 4];
            crossings[edge_idx] = cross;
            let mut contacts = vec![LeafSet::new(); 4];
            contacts[edge_idx] = contact;
            let geom = FragmentGeometry::from_parts_with_crossings(
                FaceRef::new(0, 0),
                0,
                coords.to_vec(),
                vec![vec![0, 1, 2, 3]],
                ids.to_vec(),
                sources,
                crossings,
            )
            .expect("valid cell geometry")
            .with_edge_contacts(contacts);
            let mut bits = vec![false; leaves];
            bits[0] = true;
            Fragment::certified(Signature::from_bits(&bits), geom)
        };
        let left = make_frag(
            coords0,
            [0, 1, 2, 3],
            1,
            [5, 160, 200].into_iter().collect(),
            [160].into_iter().collect(),
        );
        let right = make_frag(
            coords1,
            [1, 4, 5, 2],
            3,
            [5, 200].into_iter().collect(),
            LeafSet::new(),
        );
        let fragments = Fragments::new(vec![left, right]);
        let owners = [0usize, 0usize];
        let (adjacency, cochain, _, _, _) =
            super::fragment_graph_and_cochain(&fragments, &[], leaves);
        let on_surface = rustc_hash::FxHashMap::default();
        let coincident_of = vec![std::collections::BTreeSet::new(); 2];
        let mut labels = vec![vec![Some(false); leaves], vec![None; leaves]];
        labels[1][0] = Some(true);
        labels[0][0] = Some(true);
        let vote_conflicts = super::vote_undecided_bits(
            &mut labels,
            &owners,
            &adjacency,
            &cochain,
            &on_surface,
            &coincident_of,
            leaves,
            "test",
        );
        assert_eq!(vote_conflicts, 0);
        // Crossings 5 and 200 both flip; contact 160 does NOT flip.
        assert_eq!(labels[1][5], Some(true));
        assert_eq!(labels[1][200], Some(true));
        assert_eq!(labels[1][160], Some(false));
        assert_eq!(labels[1][4], Some(false));
    }

    #[test]
    fn spanning_forest_cycle_consistency_detects_inconsistency_without_refusal() {
        use crate::boolean::nary::LeafSet;
        // 4 fragments arranged in a 2x2 grid sharing center vertex 8:
        // f0 --e01-- f1 --e13-- f3 --e32-- f2 --e20-- f0.
        let coords = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let make_box_frag =
            |ids: [u64; 4], sources: [CellSegmentSource; 4], cross: [LeafSet; 4]| {
                let geom = FragmentGeometry::from_parts_with_crossings(
                    FaceRef::new(0, 0),
                    0,
                    coords.to_vec(),
                    vec![vec![0, 1, 2, 3]],
                    ids.to_vec(),
                    sources.to_vec(),
                    cross.to_vec(),
                )
                .expect("valid cell");
                Fragment::certified(Signature::from_bits(&[true, false]), geom)
            };
        let t = CellSegmentSource::Trace;
        let a = CellSegmentSource::FaceBoundary;
        let f0 = make_box_frag(
            [10, 11, 18, 13],
            [a, t, t, a],
            [
                LeafSet::new(),
                LeafSet::singleton(150),
                LeafSet::singleton(150),
                LeafSet::new(),
            ],
        );
        let f1 = make_box_frag(
            [11, 12, 14, 18],
            [a, a, t, t],
            [
                LeafSet::new(),
                LeafSet::new(),
                LeafSet::singleton(150),
                LeafSet::singleton(150),
            ],
        );
        let f3 = make_box_frag(
            [18, 14, 15, 16],
            [t, a, a, t],
            [
                LeafSet::singleton(150),
                LeafSet::new(),
                LeafSet::new(),
                LeafSet::singleton(150),
            ],
        );
        let f2 = make_box_frag(
            [13, 18, 16, 17],
            [t, t, a, a],
            [
                LeafSet::singleton(150),
                LeafSet::singleton(150),
                LeafSet::new(),
                LeafSet::new(),
            ],
        );
        let consistent = Fragments::new(vec![f0.clone(), f1.clone(), f3.clone(), f2.clone()]);
        let (adj, cochain, _, _, _) = super::fragment_graph_and_cochain(&consistent, &[], 200);
        let on_surface = rustc_hash::FxHashMap::default();
        let coinc = vec![std::collections::BTreeSet::new(); 4];
        let (checked, mismatches) = super::check_cochain_cycle_consistency(
            &[0, 0, 0, 0],
            &adj,
            &cochain,
            &on_surface,
            &coinc,
            &[],
        );
        assert_eq!(checked, 1);
        assert_eq!(mismatches, 0);

        // Now drop the crossing on the f3-f2 edge (e32) on both sides so the cycle XOR != 0.
        let f3_bad = make_box_frag(
            [18, 14, 15, 16],
            [t, a, a, a],
            [
                LeafSet::singleton(150),
                LeafSet::new(),
                LeafSet::new(),
                LeafSet::new(),
            ],
        );
        let f2_bad = make_box_frag(
            [13, 18, 16, 17],
            [t, a, a, a],
            [
                LeafSet::singleton(150),
                LeafSet::new(),
                LeafSet::new(),
                LeafSet::new(),
            ],
        );
        let inconsistent = Fragments::new(vec![f0, f1, f3_bad, f2_bad]);
        let (adj_b, cochain_b, _, _, _) =
            super::fragment_graph_and_cochain(&inconsistent, &[], 200);
        let (checked_b, mismatches_b) = super::check_cochain_cycle_consistency(
            &[0, 0, 0, 0],
            &adj_b,
            &cochain_b,
            &on_surface,
            &coinc,
            &[],
        );
        assert_eq!(checked_b, 1);
        assert_eq!(mismatches_b, 1);
    }

    #[test]
    fn second_sample_cross_check_flags_missed_crossing_without_refusal() {
        let leaves = vec![
            LeafSolid::from_boundary(70, box_boundary([0.0, 0.0, 0.0], [2.0, 2.0, 2.0])),
            LeafSolid::from_boundary(71, box_boundary([1.0, 0.0, -1.0], [3.0, 2.0, 1.0])),
        ];
        // Two fragments on face z=0 of leaf 0: f0 at x in [0,1] (outside leaf 1),
        // f1 at x in [1,2] (inside leaf 1).
        let make_cell = |x0: f64, x1: f64, ids: [u64; 4], src1: CellSegmentSource| {
            let geom = FragmentGeometry::from_parts_with_crossings(
                FaceRef::new(0, 0),
                0,
                vec![
                    [x0, 0.0, 0.0],
                    [x1, 0.0, 0.0],
                    [x1, 2.0, 0.0],
                    [x0, 2.0, 0.0],
                ],
                vec![vec![0, 1, 2, 3]],
                ids.to_vec(),
                vec![
                    CellSegmentSource::FaceBoundary,
                    src1,
                    CellSegmentSource::FaceBoundary,
                    CellSegmentSource::FaceBoundary,
                ],
                vec![crate::boolean::nary::LeafSet::new(); 4],
            )
            .expect("valid cell");
            Fragment::certified(Signature::from_bits(&[true, false]), geom)
        };
        let f0 = make_cell(0.0, 1.0, [0, 1, 2, 3], CellSegmentSource::FaceBoundary);
        let f1 = make_cell(1.0, 2.0, [1, 4, 5, 2], CellSegmentSource::FaceBoundary);
        let fragments = Fragments::new(vec![f0, f1]);
        let owners = [0, 0];
        let components = vec![vec![0, 1]];
        let enclosures: Vec<_> = leaves.iter().map(super::leaf_enclosure).collect();
        let coinc = vec![std::collections::BTreeSet::new(); 2];
        // Suppose propagation missed the crossing so f1 kept false (wrong).
        let labels = vec![vec![Some(true), Some(false)], vec![Some(true), Some(false)]];
        let (checked, mismatches) = super::second_sample_cross_check(
            &fragments,
            &leaves,
            &owners,
            &components,
            &[(0, 1, false, true)],
            &labels,
            &enclosures,
            &coinc,
            &[],
        );
        assert_eq!(checked, 1);
        assert_eq!(mismatches, 1);

        // With the crossing propagated (f1 has true), mismatch drops to 0.
        let labels_ok = vec![vec![Some(true), Some(false)], vec![Some(true), Some(true)]];
        let (checked_ok, mismatches_ok) = super::second_sample_cross_check(
            &fragments,
            &leaves,
            &owners,
            &components,
            &[(0, 1, false, true)],
            &labels_ok,
            &enclosures,
            &coinc,
            &[],
        );
        assert_eq!(checked_ok, 1);
        assert_eq!(mismatches_ok, 0);
    }

    #[test]
    fn vote_coboundary_conflict_downgrades_grade_and_counts_conflicts() {
        use crate::boolean::nary::LeafSet;
        use truck_epistemics::P2Grade;
        // 3 neighbors around an undecided fragment (index 0): neighbors 1 and 2
        // imply `true` for leaf 1, while neighbor 3 implies `false`.
        let coords = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let make_frag = |ids: [u64; 4], bit1: bool| {
            let geom = FragmentGeometry::from_parts_with_crossings(
                FaceRef::new(0, 0),
                0,
                coords.to_vec(),
                vec![vec![0, 1, 2, 3]],
                ids.to_vec(),
                vec![CellSegmentSource::FaceBoundary; 4],
                vec![LeafSet::new(); 4],
            )
            .expect("valid cell");
            Fragment::certified(Signature::from_bits(&[true, bit1]), geom)
        };
        let f0 = make_frag([10, 11, 12, 13], false);
        let f1 = make_frag([10, 20, 21, 11], true);
        let f2 = make_frag([11, 22, 23, 12], true);
        let f3 = make_frag([12, 24, 25, 13], false);
        let fragments = Fragments::new(vec![f0, f1, f2, f3]);
        let owners = [0usize; 4];
        let (adjacency, cochain, _, _, _) = super::fragment_graph_and_cochain(&fragments, &[], 2);
        let on_surface = rustc_hash::FxHashMap::default();
        let coincident_of = vec![std::collections::BTreeSet::new(); 4];
        let mut labels = vec![
            vec![Some(true), None],
            vec![Some(true), Some(true)],
            vec![Some(true), Some(true)],
            vec![Some(true), Some(false)],
        ];
        let conflicts = super::vote_undecided_bits(
            &mut labels,
            &owners,
            &adjacency,
            &cochain,
            &on_surface,
            &coincident_of,
            2,
            "tier1",
        );
        assert_eq!(conflicts, 1);
        // Build-first majority vote still assigns `true` (2 yes vs 1 no).
        assert_eq!(labels[0][1], Some(true));
        // Grade honestly downgrades to FloatDecided when vote_conflicts > 0.
        let grade = super::classify_grade(0, 0, 0, conflicts, 0, 0, false);
        assert_eq!(grade.worst(), &P2Grade::FloatDecided);
        let clean = super::classify_grade(0, 0, 0, 0, 0, 0, false);
        assert_eq!(clean.worst(), &P2Grade::Certified);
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
                [far[0] + 2.0, far[1] + 2.0, far[2] + 10.0 + 1.0e-6],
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
            facets[0].band < 1.0e-6 && facets[1].band < 1.0e-6 && exact_diag < 1.0e-6,
            "translation-invariant FacetIndex / ExactBand at FAR must be < 1e-6: {:?} ({exact_diag:e})",
            facets.iter().map(|f| f.band).collect::<Vec<_>>()
        );
        assert!(
            (facets[0].band - exact_diag).abs() <= 1.0e-12,
            "FacetIndex::of should agree with ExactBand at FAR: {} vs {exact_diag}",
            facets[0].band
        );
        let probe = [far[0] + 5.0, far[1] + 5.0, far[2] + 10.0];
        assert_eq!(
            leaf_membership(probe, &leaves[1]),
            Some(false),
            "1e-6 gap at FAR must remain strictly outside B in leaf_membership"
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
        .expect("top face fragment");
        let frags = Fragments::new(vec![Fragment::certified(
            Signature::from_bits(&[true, false]),
            geom,
        )]);
        let coinc = super::coincident_leaves(&frags, 0, 0, &leaves, &facets);
        assert!(
            coinc.is_empty(),
            "1e-6 gap at FAR must NOT be reported as coincident: {coinc:?}"
        );
    }
}
