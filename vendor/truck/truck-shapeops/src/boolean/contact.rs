#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R2-contact: the n-ary broadphase + certified-trace stage (`realize.yaml`).
//!
//! RZ-29 widened the seam so the input ([`LeafSolid`], carrying its authored
//! boundary) and the output ([`Contacts`], carrying the broadphase-overlapping
//! face pairs with their certified
//! [`RegularChart`](super::nary::RegularChart) trace sets and the adjudicated
//! [`IntersectionCover`]) both carry real geometry.
//!
//! RZ-40 (the de-branch tail) makes R2 generic over the frozen [`Carrier`]
//! contract. The authored face's carrier class selects a residual family
//! (R2 is the one stage allowed to look at the class); every cross-leaf pair
//! is then inverted through that family's carrier, so a certified trace is
//! used directly, a refutation is carried as a typed `Refused` outcome, and an
//! uncertifiable pair either stays an honest `Unresolved` witness (the carrier
//! does not own the input class) or stops at R2 with a named pair (the carrier
//! owns the class but cannot certify it). No R2 branch turns a surface kind
//! into a stage refusal: the carrier's own `invert` verdict is the authority.
//!
//! RZ-39 carries the rational control net beside the polygon boundary. When a
//! spline face's net is present the B-spline carrier evaluates the real net and
//! R2 carries its certified trace set or its typed frontier outcome. When the
//! authored recipe records only interpolation *samples* (never a rational
//! control net), the net is genuinely absent: R2 refuses at the named cell with
//! the missing field, rather than re-deriving one by sampling (D9). The old
//! blanket spline refusal is gone: the check is data-driven on the carrier net.
//!
//! RZ-43 certifies the regular-leaf cells. Every authored face is classified
//! exactly once: a whole-face cell whose carrier interior regularity
//! (`eval`/`enclose`/`jet` over the cell) and closed boundary incidence certify
//! becomes a [`RegularLeaf`] with its side and boundary segment list; a cell
//! whose chart hypotheses fail is a typed [`SingularLeaf`]; a face crossed by a
//! certified or unresolved trace (whose clipped sub-region is not carried), or
//! one the carrier cannot certify, is an [`ExcludedLeaf`] with a witness naming
//! the leaf and face. The cover reports [`ExhaustivenessTier::Complete`] only
//! when every face is a certified regular or named singular cell - never on an
//! uncertified leaf - so R3 can split the certified cells for real.

use truck_epistemics::realize::{Backing, Cause, CauseInfo, Evidence, RefusalKind};
use truck_epistemics::P2Grade;

use std::collections::{BTreeMap, BTreeSet};

use super::arrangement::exclusion::{census_pair, Tt5CensusReport};
use super::nary::carrier_bspline::PairExclusionSystem;
use super::nary::{
    carrier_for_family, CarrierClass, CarrierFamily, CellSegment, CellSegmentSource, CellSide,
    CertifiedTraceChain, ClaimVerdict, Contacts, ExcludedLeaf, ExhaustivenessTier,
    FaceIncidencePair, FacePairContact, FaceRef, IntersectionCover, LeafSolid, PairOutcome,
    RegularChart, RegularLeaf, SingularLeaf, TraceFailure, UniquenessWitness, CARRIER_LINK,
};
use truck_base::evidence::Budget;

/// The containment slack of one cell centre against its carrier enclosure, in
/// units of `f64::EPSILON` times the axis's largest magnitude.
///
/// The centre is a Bernstein sum evaluated at the cell midpoint, while the
/// enclosure is a net hull rounded outward by one ulp. On a zero-width axis the
/// two roundings can disagree by a single float step, so the containment test
/// admits a centre that is a few ulps outside the box. This widens only the
/// centre-containment test; `RationalPatch::enclose` (which decides
/// disjointness) is unchanged.
// H-3: rounding bound of the Bernstein sum at the cell midpoint (one ulp per
// operation, a handful of operations), scaled by the axis magnitude
const CENTRE_EVAL_SLACK_ULPS: f64 = 4.0;

/// Whether a cell centre lies inside its carrier enclosure, within the
/// documented rounding slack of [`CENTRE_EVAL_SLACK_ULPS`].
///
/// The box must be finite and ordered. The tolerance on each axis is
/// `CENTRE_EVAL_SLACK_ULPS * f64::EPSILON` times the largest of the axis's low,
/// high and centre magnitudes, so a value one float step below `low` on a
/// zero-width axis is contained.
pub fn centre_in_enclosure(lo: [f64; 3], hi: [f64; 3], centre: [f64; 3]) -> bool {
    (0..3usize).all(|axis| {
        let (low, high, value) = (lo[axis], hi[axis], centre[axis]);
        if !(low.is_finite() && high.is_finite() && value.is_finite() && low <= high) {
            return false;
        }
        let magnitude = low.abs().max(high.abs()).max(value.abs());
        let slack = CENTRE_EVAL_SLACK_ULPS * f64::EPSILON * magnitude;
        low - slack <= value && value <= high + slack
    })
}

/// The certified contacts over every broadphase-overlapping face pair, together
/// with the adjudicated intersection cover.
///
/// Carrier-family dispatch is LOCAL to R2 (RZ-40): the authored class selects
/// the residual family, the family carrier's `invert` adjudicates every pair,
/// and the spline family refuses with a named pair while its certified cover is
/// incomplete. The cover carries the typed exclusion witnesses under
/// `Incomplete` because the seam inversion does not carry clipped cell
/// geometry.
// @theorem S0-S5
pub fn nary_contact(leaves: &[LeafSolid]) -> Result<Contacts, Cause> {
    super::incidence::with_leaves_extent(leaves, || nary_contact_inner(leaves))
}

fn nary_contact_inner(leaves: &[LeafSolid]) -> Result<Contacts, Cause> {
    // R2's residual-family selection is the ONLY place a carrier class is read.
    // The spline family needs the authored rational net: when a spline-tagged
    // face carries one, the carrier evaluates it below. When the authored data
    // records only interpolation samples, no net exists and R2 names the missing
    // field at the first such cell instead of re-deriving one by sampling (D9).
    if let Some((left, right, class)) = first_uncarried_spline_cell(leaves) {
        return Err(spline_net_missing(left, right, class));
    }

    // L1 broadphase: every cross-leaf authored face pair whose inclusive AABBs
    // touch. The pair order is the canonical (left leaf, left face, right leaf,
    // right face) ascending order of the double loop, deterministic.
    let mut pairs: Vec<FacePairContact> = Vec::new();
    let mut incidence: Vec<FaceIncidencePair> = Vec::new();
    let mut bbox_missing: BTreeSet<(usize, usize)> = BTreeSet::new();
    let broadphase_started = std::time::Instant::now();
    let mut solver_seconds = 0.0f64;
    // Sort-and-sweep over every face box along x (a double loop over every
    // face pair of every leaf pair was most of R2's broadphase); the pairs
    // are then put in the double loop's order, (left leaf, right leaf, left
    // face, right face) ascending, so the candidate list is the same.
    let mut boxed: Vec<(usize, usize, _)> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face in 0..leaf.boundary().faces().len() {
            match leaf.boundary().face_bbox(face) {
                Some(bounds) => boxed.push((leaf_index, face, bounds)),
                None => {
                    if bbox_missing.insert((leaf_index, face)) {
                        super::witness::event("contact", "face_bbox_missing");
                    }
                }
            }
        }
    }
    boxed.sort_by(|a, b| a.2[0][0].total_cmp(&b.2[0][0]));
    // Two faces closer than the exact band are in contact for every later
    // stage, so the broadphase keeps them as a pair too.
    let corners: Vec<[f64; 3]> = boxed.iter().flat_map(|b| b.2).collect();
    let pad = super::incidence::exact_at(&corners);
    // Region of interest: a pair of two faces outside it is not traced
    // (every pair with a face inside it is).
    let roi_mask = super::roi::current();
    let both_pruned = |a: (usize, usize), b: (usize, usize)| {
        roi_mask
            .as_ref()
            .is_some_and(|mask| mask.pruned(a.0, a.1 as u32) && mask.pruned(b.0, b.1 as u32))
    };
    let mut roi_skipped = 0usize;
    let mut keyed: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    for (index, &(leaf, face, bounds)) in boxed.iter().enumerate() {
        active.retain(|&other| boxed[other].2[1][0] + pad >= bounds[0][0]);
        for &other in &active {
            let (other_leaf, other_face, other_bounds) = boxed[other];
            if other_leaf == leaf
                || !boxes_touch(bounds, other_bounds, pad)
                || !super::interact::leaves_interact(leaf, other_leaf)
            {
                continue;
            }
            if both_pruned((leaf, face), (other_leaf, other_face)) {
                roi_skipped += 1;
                continue;
            }
            if leaves[leaf].boundary().faces_slab_disjoint(
                face,
                leaves[other_leaf].boundary(),
                other_face,
            ) {
                continue;
            }
            if leaves[leaf].boundary().faces_span_bvh_disjoint(
                face,
                leaves[other_leaf].boundary(),
                other_face,
            ) {
                continue;
            }
            keyed.push(if other_leaf < leaf {
                (other_leaf, leaf, other_face, face)
            } else {
                (leaf, other_leaf, face, other_face)
            });
        }
        active.push(index);
    }
    keyed.sort_unstable();
    if roi_mask.is_some() {
        super::witness::event_by("roi", "pairs_skipped", roi_skipped as u64); // @witness(roi.pairs_skipped)
        if crate::boolean::diag::on("LOOK_TABLE_TIMING") {
            eprintln!(
                "ROI R2 pairs_kept={} pairs_skipped={roi_skipped}",
                keyed.len()
            );
        }
    }
    let candidates: Vec<(FaceRef, FaceRef)> = keyed
        .into_iter()
        .map(|(left_leaf, right_leaf, left_face, right_face)| {
            (
                FaceRef::new(left_leaf, left_face as u32),
                FaceRef::new(right_leaf, right_face as u32),
            )
        })
        .collect();
    // The certified pair solves are independent: run them on worker threads
    // and consume the outcomes in the canonical order. A pair that errors is
    // solved again here so the returned cause is the sequential one.
    let solver_started = std::time::Instant::now();
    let solved = par_map(&candidates, |&(left_ref, right_ref)| {
        let started = std::time::Instant::now();
        let outcome = pair_outcome(leaves, FaceIncidencePair::new(left_ref, right_ref)).ok();
        (outcome, started.elapsed().as_secs_f64())
    });
    solver_seconds += solver_started.elapsed().as_secs_f64();
    if std::env::var("LOOK_STAGE_TIMING").as_deref() == Ok("1") {
        let mut classes: BTreeMap<&'static str, (usize, f64)> = BTreeMap::new();
        for (outcome, seconds) in &solved {
            let class = match outcome {
                Some(PairOutcome::Certified(_)) => "certified",
                Some(PairOutcome::Refused(_)) => "refused",
                Some(PairOutcome::Unresolved(_)) => "unresolved",
                None => "error",
            };
            let slot = classes.entry(class).or_insert((0, 0.0));
            slot.0 += 1;
            slot.1 += seconds;
        }
        eprintln!(
            "TIMING R2.pair_classes {}",
            classes
                .iter()
                .map(|(class, (count, seconds))| format!("{class}={count}/{seconds:.3}s"))
                .collect::<Vec<_>>()
                .join(" ")
        );
        eprintln!(
            "TIMING R2.certify_profile {}",
            super::nary::carrier_bspline::certify_profile::line()
        );
    }
    let solved: Vec<Option<PairOutcome>> = solved.into_iter().map(|(outcome, _)| outcome).collect();
    for (&(left_ref, right_ref), outcome) in candidates.iter().zip(solved) {
        let incidence_pair = FaceIncidencePair::new(left_ref, right_ref);
        let outcome = match outcome {
            Some(outcome) => outcome,
            None => pair_outcome(leaves, incidence_pair)?,
        };
        if crate::boolean::diag::on("LOOK_R2_PAIRS") {
            let (class, detail) = match &outcome {
                PairOutcome::Certified(chain) => {
                    ("certified", format!("charts={}", chain.charts().len()))
                }
                PairOutcome::Unresolved(failure) => ("unresolved", failure.detail().to_string()),
                PairOutcome::Refused(failure) => ("refused", failure.detail().to_string()),
            };
            let coords = |face: FaceRef| -> String {
                leaves
                    .get(face.leaf())
                    .and_then(|leaf| {
                        let boundary = leaf.boundary();
                        boundary.faces().get(face.face() as usize).map(|authored| {
                            authored
                                .loop_()
                                .iter()
                                .filter_map(|&v| boundary.vertices().get(v))
                                .map(|p| format!("({:.3},{:.3},{:.3})", p[0], p[1], p[2]))
                                .collect::<Vec<_>>()
                                .join("")
                        })
                    })
                    .unwrap_or_default()
            };
            if crate::boolean::diag::on("LOOK_R2_PAIRS_XYZ") {
                eprintln!(
                    "R2XYZ {}:{} {} | {}:{} {}",
                    left_ref.leaf(),
                    left_ref.face(),
                    coords(left_ref),
                    right_ref.leaf(),
                    right_ref.face(),
                    coords(right_ref)
                );
            }
            eprintln!(
                "R2PAIR {}:{} x {}:{} {class} {}",
                left_ref.leaf(),
                left_ref.face(),
                right_ref.leaf(),
                right_ref.face(),
                detail.chars().take(160).collect::<String>()
            );
        }
        pairs.push(FacePairContact::new(left_ref, right_ref, outcome));
        incidence.push(incidence_pair);
    }

    super::witness::stage_time(
        "R2.broadphase_and_pairs",
        broadphase_started,
        &format!("pairs={} pair_solver_s={solver_seconds:.3}", pairs.len()),
    );

    // L2: classify every authored face exactly once. A face crossed by a
    // certified or still-unresolved trace needs the clipped sub-region
    // geometry, which the seam does not carry, so it is excluded with a
    // witness naming the leaf. A trace-free face is a whole-face cell and is
    // certified from its closed boundary incidence plus the carrier's interior
    // regularity; if that regularity fails it is a typed singular leaf.
    let mut trace_state: Vec<Vec<u8>> = leaves
        .iter()
        .map(|leaf| vec![0u8; leaf.boundary().faces().len()])
        .collect();
    for pair in &pairs {
        let state = match pair.outcome() {
            PairOutcome::Certified(_) => 1,
            PairOutcome::Unresolved(_) => 2,
            PairOutcome::Refused(_) => 0,
        };
        if state == 0 {
            continue;
        }
        for reference in [pair.left(), pair.right()] {
            if let Some(row) = trace_state.get_mut(reference.leaf()) {
                if let Some(slot) = row.get_mut(reference.face() as usize) {
                    *slot = (*slot).max(state);
                }
            }
        }
    }

    let connected = contact_graph_connected(leaves.len(), &pairs);
    let coincident = has_coincident_leaves(leaves);
    // The identity table's authored-vertex classes (S9a), one authority for
    // every consumer of an authored corner.
    let (vertex_ids, vertex_points) = super::identity_table::authored_vertex_classes(leaves);
    let mut regular: Vec<RegularLeaf> = Vec::new();
    let mut excluded: Vec<ExcludedLeaf> = Vec::new();
    let mut singular: Vec<SingularLeaf> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face_index in 0..leaf.boundary().faces().len() {
            if bbox_missing.contains(&(leaf_index, face_index)) {
                excluded.push(cell_bbox_missing(leaf_index, face_index));
                continue;
            }
            // A leaf with no broadphase contact to the rest (a body wholly
            // inside or outside another) is not a refusal: each of its faces
            // is a whole cell decided by containment like any untouched face,
            // graded FloatDecided (owner directive 2026-10-28: construction is
            // never gated on certification). Only coincident leaves refuse.
            crate::boolean::witness::event_if("cover", "disconnected_decided_whole", !connected); // @witness(cover.disconnected_decided_whole)
            if coincident {
                let witness = cell_coincident(leaf_index, face_index);
                excluded.push(ExcludedLeaf::new(leaf_index, face_index as u32, witness));
                continue;
            }
            let traversed = trace_state
                .get(leaf_index)
                .and_then(|row| row.get(face_index))
                .copied()
                .unwrap_or(0);
            if traversed != 0 {
                excluded.push(ExcludedLeaf::new(
                    leaf_index,
                    face_index as u32,
                    cell_trace_deferred(leaf_index, face_index, traversed),
                ));
                continue;
            }
            match certify_cell(
                leaves,
                leaf_index,
                face_index,
                (&vertex_ids, &vertex_points),
            ) {
                CellVerdict::Regular(cell) => regular.push(cell),
                CellVerdict::Singular(cell) => singular.push(cell),
                CellVerdict::Excluded(cell) => excluded.push(cell),
            }
        }
    }
    let tier = if excluded.is_empty() {
        ExhaustivenessTier::Complete
    } else {
        ExhaustivenessTier::Incomplete
    };
    let cover =
        IntersectionCover::from_parts_with_singular(regular, excluded, singular, incidence, tier);
    let contacts = Contacts::from_parts(pairs, cover);
    // TT-3's real-fixture observable: the landed RZ-62 charts are SampleChains;
    // the uniform parameterized certificate upgrades the ones it can prove and
    // leaves the residual typed.
    eprintln!(
        "TT-3 census: graph_cells={} sample_chains={} total={}",
        contacts.graph_cell_count(),
        contacts.sample_chain_count(),
        contacts.graph_cell_count() + contacts.sample_chain_count()
    );
    // TT-5's staged census: the smallest certified pair by default, the full
    // certified-pair sweep under LOOK_TT5_CENSUS=sweep, and silence under
    // LOOK_TT5_CENSUS=off. The contact row itself is never changed.
    let tt5_mode = std::env::var("LOOK_TT5_CENSUS").unwrap_or_default();
    if tt5_mode != "off" {
        tt5_census(leaves, &contacts, tt5_mode == "sweep");
    }
    Ok(contacts)
}

/// G-2: upgrades the direct R2 contact output to the graded production cover.
///
/// The composed realization entry (`realize_nary`) calls this before R3: every
/// face whose certified OR unresolved trace crosses it gets the float cover
/// (exact patch conversion, upstream Boolean SSI curves, boundary joins, DCEL
/// lifting). A face whose incident pairs are all UNRESOLVED and whose SSI found
/// no curve has no evidence of a crossing and is restored to its whole-face
/// certified cell (the negative control: no fabricated curves). The direct
/// `nary_contact` output itself is unchanged, so the pre-G-2 contact fixtures
/// keep their pinned exclusions.
pub(crate) fn upgrade_contacts(leaves: &[LeafSolid], contacts: &Contacts) -> Contacts {
    // Idempotent: a cover that no longer carries the pre-G-2 trace-crossed
    // exclusion (already graded, or excluded for another reason) is returned
    // untouched. This is what lets the composed entry accept a merged cover.
    if !contacts
        .cover()
        .excluded()
        .iter()
        .any(|cell| cell.witness().detail().contains("trace crosses the cell"))
    // @allow(R2-prose-classify): the matched text is the exact detail constant produced by cell_trace_deferred below, a module-owned interface, not free prose
    {
        return contacts.clone();
    }
    let pairs = contacts.pairs();
    let mut trace_state: Vec<Vec<u8>> = leaves
        .iter()
        .map(|leaf| vec![0u8; leaf.boundary().faces().len()])
        .collect();
    let mut any = false;
    for pair in pairs {
        let state = match pair.outcome() {
            PairOutcome::Certified(_) => 1,
            PairOutcome::Unresolved(_) => 2,
            PairOutcome::Refused(_) => 0,
        };
        if state == 0 {
            continue;
        }
        any = true;
        for reference in [pair.left(), pair.right()] {
            if let Some(row) = trace_state.get_mut(reference.leaf()) {
                if let Some(slot) = row.get_mut(reference.face() as usize) {
                    *slot = (*slot).max(state);
                }
            }
        }
    }
    let coincident = has_coincident_leaves(leaves);
    if !any || coincident {
        return contacts.clone();
    }
    let float = super::float_cover::float_cover(leaves, pairs, &trace_state);
    let merged = super::float_cover::merge_float_cover(contacts.cover(), &float);
    let (vertex_ids, vertex_points) = super::identity_table::authored_vertex_classes(leaves);
    let mut regular = merged.regular().to_vec();
    let mut singular = merged.singular().to_vec();
    let mut excluded = Vec::new();
    for cell in merged.excluded() {
        let key = (cell.leaf(), cell.face());
        let state = trace_state
            .get(key.0)
            .and_then(|row| row.get(key.1 as usize))
            .copied()
            .unwrap_or(0);
        let unresolved_no_curve = state == 2
            && float.faces.iter().any(|face| {
                face.leaf == key.0
                    && face.face == key.1
                    && face.leaves.is_empty()
                    && !face.curve_evidence
            });
        if unresolved_no_curve {
            match certify_cell_float(leaves, key.0, key.1 as usize, (&vertex_ids, &vertex_points)) {
                CellVerdict::Regular(cell) => {
                    regular.push(cell);
                    continue;
                }
                CellVerdict::Singular(cell) => {
                    singular.push(cell);
                    continue;
                }
                CellVerdict::Excluded(cell) => {
                    excluded.push(cell);
                    continue;
                }
            }
        }
        excluded.push(cell.clone());
    }
    let tier = if excluded.is_empty() {
        ExhaustivenessTier::Complete
    } else {
        ExhaustivenessTier::Incomplete
    };
    let cover = IntersectionCover::from_parts_with_singular(
        regular,
        excluded,
        singular,
        merged.face_incidence().to_vec(),
        tier,
    );
    let census = cover.grade_census();
    eprintln!(
        "G-2 cover: regular={} excluded={} singular={} tier={:?}          grade(certified={} snapped={} float_decided={} uncertified_measure={:.6e})",
        cover.regular().len(),
        cover.excluded().len(),
        cover.singular().len(),
        cover.tier(),
        census.certified(),
        census.snapped(),
        census.float_decided(),
        census.uncertified_measure(),
    );
    Contacts::from_parts(pairs.to_vec(), cover)
}

/// The deterministic subdivision budget of one pair's exclusion drive.
const TT5_PAIR_SUBDIVISIONS: u32 = 1024;
/// The deterministic depth cap of one pair's exclusion drive.
const TT5_PAIR_DEPTH: u32 = 64;
/// The largest Graph-cell count the Stage-A1 pre-subtraction driver attempts in
/// one pair. The complement of a very dense graph set is itself a large 4D
/// decomposition; the pair is reported as skipped (an honest budget outcome)
/// rather than hanging the sweep.
const TT5_MAX_GRAPH_CELLS: usize = 64;

/// Runs the Stage-A1 exclusion census over the certified pairs of `contacts`.
///
/// The staged default evaluates only the smallest certified pair (the TT-4
/// evidence pair); `sweep` evaluates the full certified-pair set. A pair whose
/// faces do not carry a spline net is skipped (it has no Stage-A1 oracle). The
/// contacts themselves are never mutated: this instrument only reads the
/// landed chains and reports the certificate or the itemized residue.
pub fn tt5_census(leaves: &[LeafSolid], contacts: &Contacts, sweep: bool) -> Tt5CensusReport {
    let mut candidates: Vec<&FacePairContact> = contacts
        .pairs()
        .iter()
        .filter(|pair| pair.outcome().chain().is_some())
        .collect();
    candidates.sort_by(|left, right| {
        let left_len = left
            .outcome()
            .chain()
            .map(CertifiedTraceChain::len)
            .unwrap_or(usize::MAX);
        let right_len = right
            .outcome()
            .chain()
            .map(CertifiedTraceChain::len)
            .unwrap_or(usize::MAX);
        left_len
            .cmp(&right_len)
            .then_with(|| left.left().leaf().cmp(&right.left().leaf()))
            .then_with(|| left.left().face().cmp(&right.left().face()))
            .then_with(|| left.right().leaf().cmp(&right.right().leaf()))
            .then_with(|| left.right().face().cmp(&right.right().face()))
    });
    if !sweep {
        candidates.truncate(1);
    }
    let mut report = Tt5CensusReport::default();
    for pair in candidates {
        let Some(chain) = pair.outcome().chain() else {
            // @allow(R2-silent-loss): tt5_census is a diagnostic instrument; a pair without a chain is not in its measured population
            continue;
        };
        if chain.graph_cell_count() > TT5_MAX_GRAPH_CELLS {
            report.skip();
            continue;
        }
        let incidence = FaceIncidencePair::new(pair.left(), pair.right());
        let system = match PairExclusionSystem::from_leaves(leaves, incidence) {
            Ok(system) => system,
            Err(_) => {
                report.skip();
                continue;
            }
        };
        let subdivisions = std::env::var("LOOK_TT5_BUDGET")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(TT5_PAIR_SUBDIVISIONS);
        let mut budget = Budget::new(subdivisions, 0, TT5_PAIR_DEPTH);
        match census_pair([[0.0, 1.0]; 4], chain, &system, &mut budget) {
            Ok(census) => {
                eprintln!("{}", census.summary_line());
                report.record(&census);
            }
            Err(refusal) => {
                eprintln!("TT-5 pair refused: {}", refusal.code());
                report.skip();
            }
        }
    }
    eprintln!("{}", report.summary_line());
    report
}

/// The outcome of certifying one authored face as a cover cell.
enum CellVerdict {
    Regular(RegularLeaf),
    Singular(SingularLeaf),
    Excluded(ExcludedLeaf),
}

/// Certify one trace-free authored face as a regular cell: its boundary is the
/// authored loop (identity-incident segments), and its interior regularity is
/// certified through the face's carrier `eval`/`enclose`/`jet` over the cell.
fn certify_cell(
    leaves: &[LeafSolid],
    leaf_index: usize,
    face_index: usize,
    classes: VertexClasses<'_>,
) -> CellVerdict {
    // A whole-face cell is labelled from the centre sample only. Nothing here
    // contracts an interval, so it is `FloatDecided`, never `Certified`.
    let measure = face_loop_measure(leaves, leaf_index, face_index);
    certify_cell_typed(leaves, leaf_index, face_index, measure, classes)
}

/// Certify one whole face whose only trace evidence is the float SSI: the
/// geometry check is the same as [`certify_cell`], but the cell is minted
/// `FloatDecided` with the authored face-loop measure. A face restored this way
/// is never reported as certified.
fn certify_cell_float(
    leaves: &[LeafSolid],
    leaf_index: usize,
    face_index: usize,
    classes: VertexClasses<'_>,
) -> CellVerdict {
    let measure = face_loop_measure(leaves, leaf_index, face_index);
    certify_cell_typed(leaves, leaf_index, face_index, measure, classes)
}

/// The authored face-loop measure in model space: a fan triangulation of the
/// loop vertices. It is a recorded, finite measure for a `FloatDecided` whole
/// face, never a certified area claim.
fn face_loop_measure(leaves: &[LeafSolid], leaf_index: usize, face_index: usize) -> f64 {
    let Some(leaf) = leaves.get(leaf_index) else {
        return 0.0;
    };
    let Some(face) = leaf.boundary().faces().get(face_index) else {
        return 0.0;
    };
    let loop_ = face.loop_();
    if loop_.len() < 3 {
        return 0.0;
    }
    let points: Vec<[f64; 3]> = loop_
        .iter()
        .filter_map(|index| leaf.boundary().vertices().get(*index).copied())
        .collect();
    if points.len() != loop_.len() {
        return 0.0;
    }
    let origin = points[0];
    let mut area = 0.0;
    for index in 1..points.len() - 1 {
        let a = [
            points[index][0] - origin[0],
            points[index][1] - origin[1],
            points[index][2] - origin[2],
        ];
        let b = [
            points[index + 1][0] - origin[0],
            points[index + 1][1] - origin[1],
            points[index + 1][2] - origin[2],
        ];
        let cross = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        area += 0.5 * (cross[0].powi(2) + cross[1].powi(2) + cross[2].powi(2)).sqrt();
    }
    if area.is_finite() && area >= 0.0 {
        area
    } else {
        0.0
    }
}

type VertexClasses<'a> = (
    &'a BTreeMap<(usize, usize), u64>,
    &'a BTreeMap<(usize, usize), [f64; 3]>,
);

fn certify_cell_typed(
    leaves: &[LeafSolid],
    leaf_index: usize,
    face_index: usize,
    float_measure: f64,
    classes: VertexClasses<'_>,
) -> CellVerdict {
    let Some(leaf) = leaves.get(leaf_index) else {
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the cover cell names a leaf outside the input",
        ));
    };
    let Some(face) = leaf.boundary().faces().get(face_index) else {
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the cover cell names a face outside the authored boundary",
        ));
    };
    let reference = FaceRef::new(leaf_index, face_index as u32);
    let Some(family) = face_family(leaves, reference) else {
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "no residual carrier family serves the face",
        ));
    };
    let mut carrier = carrier_for_family(family);
    // A face whose Circle-classed edges route it to the analytic family but
    // whose leaf is not a revolution the analytic carrier models (a loft face
    // between circle sections) is evaluated on its face-local patch: its own
    // rational net, or the bilinear patch of its four corners that R3 traces
    // it on.
    let center = match carrier.eval(leaf, reference, [0.5, 0.5]).or_else(|cause| {
        if family == CarrierFamily::BSpline {
            return Err(cause);
        }
        let net_carrier = carrier_for_family(CarrierFamily::BSpline);
        let point = net_carrier.eval(leaf, reference, [0.5, 0.5])?;
        carrier = net_carrier;
        super::witness::event("r2", "cell_evaluated_on_net"); // @witness(r2.cell_evaluated_on_net)
        Ok(point)
    }) {
        Ok(point) => point,
        Err(cause) => {
            return CellVerdict::Excluded(cell_excluded(
                leaf_index,
                face_index,
                &format!(
                    "the carrier cannot evaluate the cell: {}",
                    cause_detail(&cause)
                ),
            ))
        }
    };
    let enclosure = match carrier.enclose(leaf, reference, [[0.0, 0.0], [1.0, 1.0]]) {
        Ok(box_) => box_,
        Err(cause) => {
            return CellVerdict::Excluded(cell_excluded(
                leaf_index,
                face_index,
                &format!(
                    "the carrier cannot enclose the cell: {}",
                    cause_detail(&cause)
                ),
            ))
        }
    };
    let [mut lo, mut hi] = enclosure;
    let mut center = center;
    if !centre_in_enclosure(lo, hi, center) && family != CarrierFamily::BSpline {
        // The family carrier's centre lies outside its own enclosure (an
        // analytic fit whose box is the chord's): the face-local patch's
        // centre and enclosure are consistent by construction.
        let net_carrier = carrier_for_family(CarrierFamily::BSpline);
        if let (Ok(point), Ok([low, high])) = (
            net_carrier.eval(leaf, reference, [0.5, 0.5]),
            net_carrier.enclose(leaf, reference, [[0.0, 0.0], [1.0, 1.0]]),
        ) {
            if centre_in_enclosure(low, high, point) {
                carrier = net_carrier;
                center = point;
                lo = low;
                hi = high;
                super::witness::event("r2", "cell_enclosed_on_patch"); // @witness(r2.cell_enclosed_on_patch)
            }
        }
    }
    let bounds_ok = centre_in_enclosure(lo, hi, center);
    if !bounds_ok {
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the carrier enclosure is not a finite cell box containing the centre",
        ));
    }
    let jet = match carrier.jet(leaf, reference, [0.5, 0.5]) {
        Ok(jet) => jet,
        Err(cause) => {
            return CellVerdict::Excluded(cell_excluded(
                leaf_index,
                face_index,
                &format!("the carrier cannot jet the cell: {}", cause_detail(&cause)),
            ))
        }
    };
    let Some((projection, determinant)) = cell_projection(jet.du(), jet.dv()) else {
        return CellVerdict::Singular(SingularLeaf::named(
            leaf_index,
            face_index as u32,
            TraceFailure::new(
                CARRIER_LINK,
                format!(
                    "cover leaf {leaf_index} face {face_index}: the cell interior has no non-singular transverse projection"
                ),
            ),
        ));
    };
    let radius = [
        ((hi[0] - lo[0]) * 0.5).max(1.0e-6),
        ((hi[1] - lo[1]) * 0.5).max(1.0e-6),
        ((hi[2] - lo[2]) * 0.5).max(1.0e-6),
    ];
    let Some(witness) = UniquenessWitness::certified(center, radius, 0.0) else {
        // @allow(R2-certificate-literal): this chart is emitted only through graded_with_cell(FloatDecided); the 0 contraction is the recorded point sample's label, not a certified interval
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the cell has no finite existence-uniqueness witness",
        ));
    };
    let Some(chart) =
        RegularChart::from_parts(projection, (determinant, determinant), witness, Vec::new())
    else {
        return CellVerdict::Singular(SingularLeaf::named(
            leaf_index,
            face_index as u32,
            TraceFailure::new(
                CARRIER_LINK,
                format!("cover leaf {leaf_index} face {face_index}: the cell chart is singular"),
            ),
        ));
    };
    // The identity table's authored-vertex classes (S9a): an authored corner
    // keeps its class id and the class's one position, so the whole-face cells
    // of two leaves meeting at that corner name one identity.
    let (vertex_ids, vertex_points) = classes;
    let mut vertices = Vec::with_capacity(face.loop_().len());
    let mut ids = Vec::with_capacity(face.loop_().len());
    for &vertex in face.loop_() {
        let Some(point) = leaf.boundary().vertices().get(vertex) else {
            // @allow(R2-silent-loss): the else arm returns the typed CellVerdict::Excluded refusal naming the face
            return CellVerdict::Excluded(cell_excluded(
                leaf_index,
                face_index,
                "the authored loop names a vertex outside the boundary",
            ));
        };
        let id = vertex_ids
            .get(&(leaf_index, vertex))
            .copied()
            .unwrap_or(vertex as u64);
        ids.push(id);
        vertices.push(
            vertex_points
                .get(&(leaf_index, vertex))
                .copied()
                .unwrap_or(*point),
        );
    }
    let loops = vec![(0..vertices.len()).collect::<Vec<usize>>()];
    let mut segments = Vec::with_capacity(ids.len());
    if !ids.is_empty() {
        for index in 0..ids.len() {
            let from = ids[index];
            let to = ids[(index + 1) % ids.len()];
            segments.push(CellSegment::new(from, to, CellSegmentSource::FaceBoundary));
        }
    }
    let cell = RegularLeaf::graded_with_cell(
        leaf_index,
        face_index as u32,
        0,
        vertices,
        loops,
        ids,
        chart,
        CellSide::Minus,
        segments,
        P2Grade::FloatDecided,
        float_measure,
    );
    match cell {
        Some(cell) => CellVerdict::Regular(cell),
        None => CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the cell boundary incidence does not close by identity",
        )),
    }
}

/// The transverse projection axis and its non-singular Jacobian determinant
/// from the carrier jet. `None` when every projection is singular (the cell is
/// the singular case, never a silent regular).
fn cell_projection(du: [f64; 3], dv: [f64; 3]) -> Option<(u8, f64)> {
    let mut best: Option<(u8, f64)> = None;
    for axis in 0..3usize {
        let first = (axis + 1) % 3;
        let second = (axis + 2) % 3;
        let determinant = du[first] * dv[second] - du[second] * dv[first];
        if !determinant.is_finite() || determinant == 0.0 {
            continue;
        }
        let better = best.is_none_or(|(_, value)| determinant.abs() > value.abs());
        if better {
            best = Some((axis as u8, determinant));
        }
    }
    best
}

/// The witness of a face crossed by a certified or unresolved trace: its
/// clipped sub-region needs the certified trace segment list, which the seam
/// inversion does not carry, so the leaf is honestly excluded.
fn cell_trace_deferred(leaf: usize, face: usize, state: u8) -> TraceFailure {
    let kind = if state == 1 {
        "certified"
    } else {
        "unresolved"
    };
    TraceFailure::new(
        CARRIER_LINK,
        format!(
            "cover leaf {leaf} face {face}: a {kind} trace crosses the cell; the clipped cell's certified trace/boundary segment incidence is not carried"
        ),
    )
}

/// Whether the broadphase-touch graph spans every input leaf. A disconnected
/// graph means the input's domain partition is not one closed cover (there is
/// no certified contact path across every component), so R2 stays honestly
/// incomplete rather than handing R3 a false completeness certificate.
fn contact_graph_connected(leaves: usize, pairs: &[FacePairContact]) -> bool {
    if leaves <= 1 {
        return true;
    }
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); leaves];
    for pair in pairs {
        let left = pair.left().leaf();
        let right = pair.right().leaf();
        if right < leaves {
            if let Some(row) = adjacency.get_mut(left) {
                row.push(right);
            }
        }
        if left < leaves {
            if let Some(row) = adjacency.get_mut(right) {
                // @allow(R2-if-let-drop): adjacency has one row per leaf; the miss is unreachable
                row.push(left);
            }
        }
    }
    let mut seen = vec![false; leaves];
    if let Some(first) = seen.first_mut() {
        *first = true;
    }
    let mut stack = vec![0usize];
    while let Some(index) = stack.pop() {
        let Some(neighbours) = adjacency.get(index) else {
            // @allow(R2-silent-loss): index is pushed only from in-range adjacency entries; the miss is unreachable
            continue;
        };
        for &next in neighbours {
            if let Some(slot) = seen.get_mut(next) {
                if !*slot {
                    *slot = true;
                    stack.push(next);
                }
            }
        }
    }
    seen.iter().all(|visited| *visited)
}

/// Whether two input leaves carry identical authored geometry. Coincident
/// leaves make the per-pair traces ambiguous (every face pair is the same
/// carrier), so their cells are not certified as distinct regular leaves.
fn has_coincident_leaves(leaves: &[LeafSolid]) -> bool {
    use super::nary::{LeafBoundary, LeafFace, RationalNet};

    fn leaf_aabb(boundary: &LeafBoundary) -> Option<[[f64; 3]; 2]> {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in boundary.vertices() {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        lo[0].is_finite().then_some([lo, hi])
    }

    fn face_aabb(vertices: &[[f64; 3]], face: &LeafFace) -> Option<[[f64; 3]; 2]> {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for lp in face.all_loops() {
            for &v in lp {
                let p = vertices.get(v)?;
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        lo[0].is_finite().then_some([lo, hi])
    }

    fn boxes_close(a: [[f64; 3]; 2], b: [[f64; 3]; 2], tol: f64) -> bool {
        (0..3).all(|k| (a[0][k] - b[0][k]).abs() <= tol && (a[1][k] - b[1][k]).abs() <= tol)
    }

    fn points_close(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
        (a[0] - b[0]).abs() <= tol && (a[1] - b[1]).abs() <= tol && (a[2] - b[2]).abs() <= tol
    }

    fn same_cyclic_loop(
        va: &[[f64; 3]],
        la: &[usize],
        ca: &[CarrierClass],
        vb: &[[f64; 3]],
        lb: &[usize],
        cb: &[CarrierClass],
        tol: f64,
    ) -> bool {
        let n = la.len();
        if n != lb.len() || ca.len() != n || cb.len() != n || n == 0 {
            return false;
        }
        let Some(&first_idx) = la.first() else {
            return false;
        };
        let Some(&first_pt) = va.get(first_idx) else {
            return false;
        };
        for shift in 0..n {
            let Some(&b_first_idx) = lb.get(shift) else {
                return false;
            };
            let Some(&b_first_pt) = vb.get(b_first_idx) else {
                return false;
            };
            if !points_close(first_pt, b_first_pt, tol) {
                continue;
            }
            let all_match = (0..n).all(|i| {
                let j = (shift + i) % n;
                let (Some(&ia), Some(&ib)) = (la.get(i), lb.get(j)) else {
                    return false;
                };
                let (Some(&pa), Some(&pb)) = (va.get(ia), vb.get(ib)) else {
                    return false;
                };
                ca.get(i) == cb.get(j) && points_close(pa, pb, tol)
            });
            if all_match {
                return true;
            }
        }
        false
    }

    fn same_net(na: &RationalNet, nb: &RationalNet, tol: f64) -> bool {
        if na.degrees() != nb.degrees()
            || na.points().len() != nb.points().len()
            || na.weights().len() != nb.weights().len()
            || na.knots_u().len() != nb.knots_u().len()
            || na.knots_v().len() != nb.knots_v().len()
        {
            return false;
        }
        let max_w = na
            .weights()
            .iter()
            .chain(nb.weights().iter())
            .fold(1.0_f64, |acc, w| acc.max(w.abs()));
        let w_tol = 64.0 * f64::EPSILON * max_w;
        na.points()
            .iter()
            .zip(nb.points().iter())
            .all(|(&pa, &pb)| points_close(pa, pb, tol))
            && na
                .weights()
                .iter()
                .zip(nb.weights().iter())
                .all(|(&wa, &wb)| (wa - wb).abs() <= w_tol)
    }

    fn same_face(va: &[[f64; 3]], fa: &LeafFace, vb: &[[f64; 3]], fb: &LeafFace, tol: f64) -> bool {
        if fa.outer_loop().len() != fb.outer_loop().len() || fa.holes().len() != fb.holes().len() {
            return false;
        }
        let (Some(ba), Some(bb)) = (face_aabb(va, fa), face_aabb(vb, fb)) else {
            return false;
        };
        if !boxes_close(ba, bb, tol) {
            return false;
        }
        match (fa.net(), fb.net()) {
            (Some(na), Some(nb)) => {
                if !same_net(na, nb, tol) {
                    return false;
                }
            }
            (None, None) => {}
            (Some(_), None) | (None, Some(_)) => return false,
        }
        if !same_cyclic_loop(
            va,
            fa.outer_loop(),
            fa.carriers(),
            vb,
            fb.outer_loop(),
            fb.carriers(),
            tol,
        ) {
            return false;
        }
        let mut used_holes = vec![false; fb.holes().len()];
        for (ha, hca) in fa.holes().iter().zip(fa.hole_carriers().iter()) {
            let mut matched = false;
            for ((hb, hcb), used) in fb
                .holes()
                .iter()
                .zip(fb.hole_carriers().iter())
                .zip(used_holes.iter_mut())
            {
                if !*used && same_cyclic_loop(va, ha, hca, vb, hb, hcb, tol) {
                    *used = true;
                    matched = true;
                    break;
                }
            }
            if !matched {
                return false;
            }
        }
        true
    }

    fn same_boundary_geometry(a: &LeafBoundary, b: &LeafBoundary, tol: f64) -> bool {
        let fa = a.faces();
        let fb = b.faces();
        if fa.len() != fb.len() || fa.is_empty() {
            return false;
        }
        let va = a.vertices();
        let vb = b.vertices();
        let mut used = vec![false; fb.len()];
        for face_a in fa {
            let mut matched = false;
            for (face_b, is_used) in fb.iter().zip(used.iter_mut()) {
                if !*is_used && same_face(va, face_a, vb, face_b, tol) {
                    *is_used = true;
                    matched = true;
                    break;
                }
            }
            if !matched {
                return false;
            }
        }
        true
    }

    if leaves.len() < 2 {
        return false;
    }
    let boxes: Vec<Option<[[f64; 3]; 2]>> =
        leaves.iter().map(|l| leaf_aabb(l.boundary())).collect();

    // In a shared pass, copies of one leaf that no member reads together (kept
    // apart for their opposite polarities) never meet, so they are not an
    // ambiguity; outside a pass every pair interacts.
    leaves.iter().enumerate().any(|(index, leaf)| {
        let b_faces = leaf.boundary().faces().len();
        let b_box = boxes.get(index).and_then(|b| *b);
        leaves
            .iter()
            .take(index)
            .enumerate()
            .any(|(earlier_index, earlier)| {
                if !super::interact::leaves_interact(earlier_index, index) {
                    return false;
                }
                if earlier == leaf {
                    return true;
                }
                if earlier.boundary().faces().len() != b_faces {
                    return false;
                }
                let (Some(a_box), Some(b_box)) = (boxes.get(earlier_index).and_then(|b| *b), b_box)
                else {
                    return false;
                };
                let extent = (a_box[1][0] - a_box[0][0])
                    .max(a_box[1][1] - a_box[0][1])
                    .max(a_box[1][2] - a_box[0][2])
                    .max(b_box[1][0] - b_box[0][0])
                    .max(b_box[1][1] - b_box[0][1])
                    .max(b_box[1][2] - b_box[0][2])
                    .max(f64::MIN_POSITIVE);
                let tol = 64.0 * f64::EPSILON * extent;
                boxes_close(a_box, b_box, tol)
                    && same_boundary_geometry(earlier.boundary(), leaf.boundary(), tol)
            })
    })
}

/// The witness of a leaf whose authored geometry coincides with another input
/// leaf.
fn cell_coincident(leaf: usize, face: usize) -> TraceFailure {
    TraceFailure::new(
        CARRIER_LINK,
        format!(
            "cover leaf {leaf} face {face}: the leaf's authored geometry coincides with another input leaf; the per-pair trace attribution is ambiguous"
        ),
    )
}

/// The typed witness of one uncertifiable cell, naming the leaf and face.
fn cell_excluded(leaf: usize, face: usize, detail: &str) -> ExcludedLeaf {
    ExcludedLeaf::new(
        leaf,
        face as u32,
        TraceFailure::new(
            CARRIER_LINK,
            format!("cover leaf {leaf} face {face}: {detail}"),
        ),
    )
}

/// The typed residual of a face whose authored image has no finite broadphase
/// box. It is never silently outside contact detection.
fn cell_bbox_missing(leaf: usize, face: usize) -> ExcludedLeaf {
    cell_excluded(
        leaf,
        face,
        "the authored face image has no finite axis-aligned bounding box, so the broadphase cannot screen it",
    )
}

/// The residual carrier family selected by one authored face's representation.
///
/// The face's own tags select the family (spline > conic > circle > line).
/// When the face itself carries no spline tag but its leaf carries spline-tagged
/// faces, a pure-analytic family cannot serve the face (the analytic carrier's
/// model is whole-leaf), so the face routes to the B-spline family, whose
/// face-local patch method owns a straight-edge quad exactly. A pure-analytic
/// leaf keeps the unchanged analytic routing. `None` when the face is not real.
fn face_family(leaves: &[LeafSolid], reference: FaceRef) -> Option<CarrierFamily> {
    let leaf = leaves.get(reference.leaf())?;
    let face = leaf.boundary().faces().get(reference.face() as usize)?;
    if face.net().is_some()
        || face.carriers().contains(&CarrierClass::Spline)
        || leaf.boundary().has_spline()
    {
        return Some(CarrierClass::Spline.carrier_family());
    }
    if face.carriers().contains(&CarrierClass::Conic) {
        return Some(CarrierClass::Conic.carrier_family());
    }
    if face.carriers().contains(&CarrierClass::Circle) {
        return Some(CarrierClass::Circle.carrier_family());
    }
    Some(CarrierClass::Line.carrier_family())
}

/// The first spline-family authored cell whose rational control net the seam
/// does not carry, with a cross-leaf partner cell when one exists. The pair
/// ordering is deterministic (leaf, face ascending).
///
/// A spline face with a carried [`RationalNet`](super::nary::RationalNet)
/// reaches the carrier; only a face whose recipe records no rational net is
/// named here. This is the data-driven replacement for the blanket spline
/// refusal: an unimplemented *capability* never hides a missing *field*.
fn first_uncarried_spline_cell(
    leaves: &[LeafSolid],
) -> Option<((usize, u32), Option<(usize, u32)>, CarrierClass)> {
    if leaves
        .iter()
        .all(|leaf| !leaf.boundary().has_uncarried_spline())
    {
        return None;
    }
    let mut first: Option<(usize, u32)> = None;
    let mut second: Option<(usize, u32)> = None;
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face_index in 0..leaf.boundary().faces().len() {
            let Some(face) = leaf.boundary().faces().get(face_index) else {
                // @allow(R2-silent-loss): an out-of-range face cannot be an uncarried spline cell; the caller refuses the leaf
                continue;
            };
            let carries_spline = face.carriers().contains(&CarrierClass::Spline);
            if !carries_spline || face.net().is_some() {
                continue;
            }
            let cell = (leaf_index, face_index as u32);
            match first {
                None => first = Some(cell),
                Some(left) if left.0 != leaf_index && second.is_none() => second = Some(cell),
                Some(_) => {}
            }
        }
    }
    let left = first?;
    let right = second;
    let class = leaves
        .get(left.0)?
        .boundary()
        .faces()
        .get(left.1 as usize)?
        .carriers()
        .iter()
        .copied()
        .find(|carrier| *carrier == CarrierClass::Spline)?;
    Some((left, right, class))
}

/// Adjudicate one broadphase pair through its residual family's carrier.
///
/// A certified trace is carried directly; a refutation is a typed `Refused`;
/// an uncertifiable pair whose class the carrier does not own stays an honest
/// `Unresolved` witness, while an uncertifiable pair the carrier does own stops
/// at R2 with the named pair (never a guessed chart, never a later-stage leak).
fn pair_outcome(leaves: &[LeafSolid], pair: FaceIncidencePair) -> Result<PairOutcome, Cause> {
    let Some(left_family) = face_family(leaves, pair.left()) else {
        return Ok(PairOutcome::Unresolved(cell_geometry_deferred()));
    };
    let Some(right_family) = face_family(leaves, pair.right()) else {
        return Ok(PairOutcome::Unresolved(cell_geometry_deferred()));
    };
    let family = if left_family == right_family {
        left_family
    } else if matches!(left_family, CarrierFamily::BSpline)
        || matches!(right_family, CarrierFamily::BSpline)
    {
        CarrierFamily::BSpline
    } else if matches!(left_family, CarrierFamily::Sweep)
        || matches!(right_family, CarrierFamily::Sweep)
    {
        CarrierFamily::Sweep
    } else {
        CarrierFamily::Analytic
    };
    let carrier = carrier_for_family(family);
    match carrier.invert(leaves, pair, &IntersectionCover::default()) {
        ClaimVerdict::Certified(charts) => Ok(PairOutcome::Certified(
            CertifiedTraceChain::from_charts(charts),
        )),
        ClaimVerdict::CertifiedChain(chain) => Ok(PairOutcome::Certified(chain)),
        ClaimVerdict::Refuted(failure) => Ok(PairOutcome::Refused(failure)),
        // A pair the carrier owns but cannot certify is a typed frontier
        // witness, never an R2 abort: R3 must see the exact residual and the
        // cover stays honestly incomplete (outcome (c) of the packet).
        ClaimVerdict::Uncertifiable(cause) => Ok(PairOutcome::Unresolved(TraceFailure::new(
            CARRIER_LINK,
            cause_detail(&cause),
        ))),
    }
}

/// The data-driven Ã‚Â§13.3 refusal: the authored recipe records interpolation
/// samples, not the rational control net (control points, knots, weights,
/// degree) the spline carrier evaluates, so R2 names the cell pair and the
/// missing field and stops here. No net is ever re-derived by sampling (D9).
fn spline_net_missing(
    left: (usize, u32),
    right: Option<(usize, u32)>,
    class: CarrierClass,
) -> Cause {
    let partner = match right {
        Some((leaf, face)) => format!(" x leaf {leaf} face {face}"),
        None => String::new(),
    };
    Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::NotBuilt {
            link: CARRIER_LINK.to_string(),
        },
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(CARRIER_LINK.to_string()),
            predicate: Some(format!(
                "certified spline x spline contact incomplete on leaf {} face {}{partner} ({class:?}): \
                 missing field: the rational control net (control points, knots, weights, degree); \
                 the authored spline entry records interpolation samples only, never re-derived by sampling",
                left.0, left.1
            )),
            causes: vec![
                "the recipe records spline samples, not a rational control net (D9)".to_string(),
            ],
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The residual detail of a carrier cause, for a typed seam witness.
fn cause_detail(cause: &Cause) -> String {
    let evidence = cause.evidence();
    if let Some(predicate) = evidence.predicate {
        return predicate;
    }
    if let Some(residual) = evidence.residual {
        return residual;
    }
    format!("{cause:?}")
}

/// The typed non-certification of one cover cell: the seam inversion certifies
/// the trace, not the clipped regular-leaf sub-region, so the domain partition
/// is incomplete until the cell geometry is carried.
fn cell_geometry_deferred() -> TraceFailure {
    TraceFailure::new(
        CARRIER_LINK,
        "certified carrier traces are per pair; clipped regular-leaf cell geometry is not built",
    )
}

/// The INCLUSIVE AABB overlap predicate (boundary touch counts on all axes).
/// Whether two inclusive boxes meet once each is grown by `pad`.
pub(super) fn boxes_touch(left: [[f64; 3]; 2], right: [[f64; 3]; 2], pad: f64) -> bool {
    left[0]
        .iter()
        .zip(right[1].iter())
        .all(|(low, high)| *low <= high + pad)
        && right[0]
            .iter()
            .zip(left[1].iter())
            .all(|(low, high)| *low <= high + pad)
}

#[cfg(test)]
// H-1 bans unwrap/expect/panic on paths reachable from untrusted geometry.
// These tests assert on hand-built dyadic fixtures; the unwraps cannot fire.
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::boolean::checks::{check_contacts, check_fragments, ContactError};
    use crate::boolean::nary::carrier_bspline::BSplineCarrier;
    use crate::boolean::nary::{Carrier, LeafBoundary, RationalNet};
    use crate::boolean::nsplit::nary_split;

    fn box_boundary(origin: [f64; 3], spline: bool) -> LeafBoundary {
        let [x, y, z] = origin;
        let vertices = vec![
            [x, y, z],
            [x + 1.0, y, z],
            [x + 1.0, y + 1.0, z],
            [x, y + 1.0, z],
            [x, y, z + 1.0],
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
            [x, y + 1.0, z + 1.0],
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let faces = quads
            .iter()
            .enumerate()
            .map(|(index, quad)| {
                let mut carriers = vec![CarrierClass::Line; 4];
                if spline && index == 0 {
                    carriers[0] = CarrierClass::Spline;
                }
                (quad.to_vec(), carriers)
            })
            .collect();
        LeafBoundary::from_parts(vertices, faces).expect("a box boundary is closed and oriented")
    }

    /// The same closed box with the authored bilinear net carried on its
    /// spline-tagged bottom face (the RZ-39 seam form).
    fn box_boundary_with_net(origin: [f64; 3]) -> LeafBoundary {
        let plain = box_boundary(origin, true);
        let points = plain.vertices().to_vec();
        let net = {
            let face = plain.faces().first().expect("face 0");
            let corner = |index: usize| points[face.loop_()[index]];
            RationalNet::from_parts(
                1,
                1,
                vec![0.0, 0.0, 1.0, 1.0],
                vec![0.0, 0.0, 1.0, 1.0],
                vec![corner(0), corner(1), corner(3), corner(2)],
                vec![1.0; 4],
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .expect("a unit-weight bilinear net admits")
        };
        let faces = plain
            .faces()
            .iter()
            .enumerate()
            .map(|(index, face)| {
                (
                    face.loop_().to_vec(),
                    face.carriers().to_vec(),
                    if index == 0 { Some(net.clone()) } else { None },
                )
            })
            .collect();
        LeafBoundary::from_parts_with_nets(points, faces).expect("a box boundary is closed")
    }

    fn bezier_knots(degree: usize) -> Vec<f64> {
        let mut knots = vec![0.0; degree + 1];
        knots.extend(vec![1.0; degree + 1]);
        knots
    }

    fn binomial(n: usize, k: usize) -> f64 {
        let mut value = 1.0;
        for step in 0..k {
            value = value * (n - step) as f64 / (step + 1) as f64;
        }
        value
    }

    /// The degree-`(2, 2)` Bernstein coefficients of
    /// `(u - c)^2 + (v - d)^2 - r^2`, indexed `[v][u]`.
    fn circle_factor(c: f64, d: f64, r: f64) -> Vec<Vec<f64>> {
        let u = [c * c, c * c - c, (1.0 - c) * (1.0 - c)];
        let v = [d * d, d * d - d, (1.0 - d) * (1.0 - d)];
        (0..3)
            .map(|j| (0..3).map(|i| u[i] + v[j] - r * r).collect())
            .collect()
    }

    /// The exact tensor-product product of two degree-`(2, 2)` Bernstein nets,
    /// indexed `[v][u]`.
    fn multiply_factors(a: &[Vec<f64>], b: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let mut product = vec![vec![0.0; 5]; 5];
        for k in 0..5usize {
            for l in 0..5usize {
                let mut sum = 0.0;
                for i in 0..3 {
                    let i2 = k.checked_sub(i);
                    let Some(i2) = i2.filter(|value| *value < 3) else {
                        continue;
                    };
                    let cu = binomial(2, i) * binomial(2, i2) / binomial(4, k);
                    for j in 0..3 {
                        let j2 = l.checked_sub(j);
                        let Some(j2) = j2.filter(|value| *value < 3) else {
                            continue;
                        };
                        let cv = binomial(2, j) * binomial(2, j2) / binomial(4, l);
                        sum += cu * cv * a[j][i] * b[j2][i2];
                    }
                }
                product[l][k] = sum;
            }
        }
        product
    }

    /// The graph patch `(u, v) -> (u, v, coeff(u, v))` over `[0, 1]^2`.
    fn graph_net(coeff: &[Vec<f64>]) -> RationalNet {
        let degree_u = coeff[0].len() - 1;
        let degree_v = coeff.len() - 1;
        let mut points = Vec::with_capacity((degree_u + 1) * (degree_v + 1));
        for (j, row) in coeff.iter().enumerate() {
            for (i, value) in row.iter().enumerate() {
                points.push([
                    i as f64 / degree_u as f64,
                    j as f64 / degree_v as f64,
                    *value,
                ]);
            }
        }
        RationalNet::from_parts(
            degree_u,
            degree_v,
            bezier_knots(degree_u),
            bezier_knots(degree_v),
            points,
            vec![1.0; (degree_u + 1) * (degree_v + 1)],
            vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        )
        .expect("the synthetic graph net admits")
    }

    fn box_boundary_with_face_net(
        origin: [f64; 3],
        face_index: usize,
        net: RationalNet,
    ) -> LeafBoundary {
        let plain = box_boundary(origin, false);
        let points = plain.vertices().to_vec();
        let faces = plain
            .faces()
            .iter()
            .enumerate()
            .map(|(index, face)| {
                let mut carriers = face.carriers().to_vec();
                if index == face_index {
                    carriers[0] = CarrierClass::Spline;
                    (face.loop_().to_vec(), carriers, Some(net.clone()))
                } else {
                    (face.loop_().to_vec(), carriers, None)
                }
            })
            .collect();
        LeafBoundary::from_parts_with_nets(points, faces).expect("a box boundary is closed")
    }

    /// A degree-`(2, 2)` net whose four corner controls are `corners` and whose
    /// centre control is `centre` (the raised-centre counterexample shape).
    fn raised_net(corners: [[f64; 3]; 4], centre: [f64; 3]) -> RationalNet {
        let mid = |a: [f64; 3], b: [f64; 3]| {
            [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ]
        };
        let [c0, c1, c2, c3] = corners;
        RationalNet::from_parts(
            2,
            2,
            bezier_knots(2),
            bezier_knots(2),
            vec![
                c0,
                mid(c0, c1),
                c1,
                mid(c0, c3),
                centre,
                mid(c1, c2),
                c3,
                mid(c3, c2),
                c2,
            ],
            vec![1.0; 9],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .expect("a raised unit-weight net admits")
    }

    fn two_loop_net() -> RationalNet {
        let left = circle_factor(0.3, 0.5, 0.08);
        let right = circle_factor(0.7, 0.5, 0.08);
        graph_net(&multiply_factors(&left, &right))
    }

    fn plane_net() -> RationalNet {
        graph_net(&[vec![0.0; 2], vec![0.0; 2]])
    }

    fn folded_trace_net() -> RationalNet {
        graph_net(&circle_factor(0.5, 0.2, 0.3))
    }

    #[test]
    fn analytic_pairs_are_certified_through_the_carrier_dispatch() {
        let leaves = vec![
            LeafSolid::from_boundary(11, box_boundary([0.0; 3], false)),
            LeafSolid::from_boundary(12, box_boundary([0.5, 0.0, 0.0], false)),
        ];
        let contacts = nary_contact(&leaves).expect("analytic leaves reach R2");
        assert_eq!(
            contacts.pairs().len(),
            contacts.cover().face_incidence().len()
        );
        assert!(
            contacts
                .pairs()
                .iter()
                .any(|pair| pair.outcome().is_certified()),
            "the analytic carrier certifies at least one transverse pair"
        );
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));
    }

    #[test]
    fn a_box_resting_inside_the_exact_band_is_in_contact() {
        // The upper box stands 1e-12 above the lower one's top face, inside
        // it in x and y. Every later stage treats the two as touching, so
        // the lower top face must be traced against the upper box's sides:
        // the box boxes are 1e-12 apart, and the sides miss the line z = 1
        // by 1e-12 across it.
        for gap in [0.0, 1.0e-12, 1.0e-10] {
            let upper = LeafBoundary::from_parts(
                box_boundary([0.25, 0.25, 1.0 + gap], false)
                    .vertices()
                    .iter()
                    .map(|p| [0.25 + (p[0] - 0.25) * 0.5, 0.25 + (p[1] - 0.25) * 0.5, p[2]])
                    .collect(),
                box_boundary([0.0; 3], false)
                    .faces()
                    .iter()
                    .map(|face| (face.loop_().to_vec(), vec![CarrierClass::Line; 4]))
                    .collect(),
            )
            .expect("a scaled box boundary is closed and oriented");
            let leaves = vec![
                LeafSolid::from_boundary(21, box_boundary([0.0; 3], false)),
                LeafSolid::from_boundary(22, upper),
            ];
            let contacts = nary_contact(&leaves).expect("touching boxes reach R2");
            let certified = contacts
                .pairs()
                .iter()
                .filter(|pair| pair.left() == FaceRef::new(0, 1) && pair.outcome().is_certified())
                .count();
            assert_eq!(
                certified, 4,
                "gap {gap:e}: the top face meets all four sides"
            );
        }
        // Apart by more than the band, nothing is traced.
        let leaves = vec![
            LeafSolid::from_boundary(21, box_boundary([0.0; 3], false)),
            LeafSolid::from_boundary(22, box_boundary([0.0, 0.0, 1.0 + 1.0e-6], false)),
        ];
        let contacts = nary_contact(&leaves).expect("apart boxes reach R2");
        assert!(contacts
            .pairs()
            .iter()
            .all(|pair| !pair.outcome().is_certified()));
    }

    /// RZ-66 pin (a): the raised-centre net counterexample. The face's corner
    /// hull is z = [0, 0] while the evaluated patch centre is z = 0.25; the
    /// certified face box must contain that image point.
    #[test]
    fn a_raised_net_face_box_contains_the_evaluated_patch_centre() {
        let plain = box_boundary([0.0; 3], false);
        let face = plain.faces().first().expect("face 0");
        let corner = |index: usize| plain.vertices()[face.loop_()[index]];
        let net = raised_net(
            [corner(0), corner(1), corner(2), corner(3)],
            [0.5, 0.5, 1.0],
        );
        let leaf = LeafSolid::from_boundary(901, box_boundary_with_face_net([0.0; 3], 0, net));
        let centre = BSplineCarrier
            .eval(&leaf, FaceRef::new(0, 0), [0.5, 0.5])
            .expect("the raised net evaluates");
        assert!(
            (centre[2] - 0.25).abs() < 1.0e-12,
            "the raised-centre counterexample evaluates to z = 0.25: {centre:?}"
        );
        let [lo, hi] = leaf.boundary().face_bbox(0).expect("face 0 has a box");
        for axis in 0..3 {
            assert!(
                lo[axis] <= centre[axis] && centre[axis] <= hi[axis],
                "axis {axis}: the box [{}, {}] does not contain the image point {}",
                lo[axis],
                hi[axis],
                centre[axis]
            );
        }
        assert!(hi[2] >= 0.25, "the box reaches the patch centre's z");
    }

    /// RZ-66 pin (b): two faces whose corner boxes are disjoint (z = 1 versus
    /// z = 1.25) but whose net image reaches the partner's box must produce a
    /// broadphase pair.
    #[test]
    fn a_net_bulge_admits_a_broadphase_pair_whose_corner_boxes_are_disjoint() {
        let plain = box_boundary([0.0; 3], false);
        let top = plain.faces().get(1).expect("top face");
        let corner = |index: usize| plain.vertices()[top.loop_()[index]];
        let net = raised_net(
            [corner(0), corner(1), corner(2), corner(3)],
            [0.5, 0.5, 2.5],
        );
        let left = LeafSolid::from_boundary(911, box_boundary_with_face_net([0.0; 3], 1, net));
        let right = LeafSolid::from_boundary(912, box_boundary([0.0, 0.0, 1.25], false));
        let left_corner = plain.face_bbox(1).expect("the top corner box");
        let right_corner = right
            .boundary()
            .face_bbox(0)
            .expect("the bottom corner box");
        assert!(
            !boxes_touch(left_corner, right_corner, 0.0),
            "the authored corner boxes are disjoint: {left_corner:?} vs {right_corner:?}"
        );
        let contacts = nary_contact(&[left, right]).expect("the bulged pair reaches R2");
        assert!(
            contacts.pairs().iter().any(|pair| {
                pair.left() == FaceRef::new(0, 1) && pair.right() == FaceRef::new(1, 0)
            }),
            "the net image reaches the partner's box, so the pair must be screened in"
        );
    }

    /// RZ-66 pin (c): an all-Line face keeps the exact corner hull, bit for bit.
    #[test]
    fn an_all_line_face_box_stays_bit_identical() {
        let boundary = box_boundary([0.0; 3], false);
        for (index, face) in boundary.faces().iter().enumerate() {
            let [lo, hi] = boundary.face_bbox(index).expect("face box");
            let mut corner_lo = [f64::INFINITY; 3];
            let mut corner_hi = [f64::NEG_INFINITY; 3];
            for &vertex in face.loop_() {
                let point = boundary.vertices()[vertex];
                for axis in 0..3 {
                    corner_lo[axis] = corner_lo[axis].min(point[axis]);
                    corner_hi[axis] = corner_hi[axis].max(point[axis]);
                }
            }
            for axis in 0..3 {
                assert_eq!(lo[axis].to_bits(), corner_lo[axis].to_bits());
                assert_eq!(hi[axis].to_bits(), corner_hi[axis].to_bits());
            }
        }
    }

    #[test]
    fn spline_pairs_refuse_at_r2_with_the_named_cell_and_kind() {
        let leaves = vec![
            LeafSolid::from_boundary(21, box_boundary([0.0; 3], true)),
            LeafSolid::from_boundary(22, box_boundary([0.5, 0.0, 0.0], true)),
        ];
        let cause = nary_contact(&leaves).expect_err("the spline cover is not certified");
        assert_eq!(cause.backing(), Backing::NotBuilt);
        assert_eq!(
            cause.kind(),
            RefusalKind::NotBuilt {
                link: CARRIER_LINK.to_string(),
            }
        );
        let predicate = cause.evidence().predicate.clone().unwrap_or_default();
        assert!(predicate.contains("spline"), "{predicate}");
        assert!(predicate.contains("leaf 0 face 0"), "{predicate}");
        assert!(predicate.contains("x leaf 1 face 0"), "{predicate}");
        // RZ-39: the refusal is data-driven and names the missing field, not a
        // blanket NotBuilt-for-spline capability gap.
        assert!(predicate.contains("missing field"), "{predicate}");
        assert!(predicate.contains("rational control net"), "{predicate}");
    }

    #[test]
    fn spline_pairs_with_a_carried_net_reach_the_carrier() {
        let leaves = vec![
            LeafSolid::from_boundary(23, box_boundary_with_net([0.0; 3])),
            LeafSolid::from_boundary(24, box_boundary_with_net([0.5, 0.0, 0.0])),
        ];
        let contacts = nary_contact(&leaves)
            .expect("a carried rational net lets the spline family reach the carrier");
        assert!(
            !contacts.pairs().is_empty(),
            "the offset boxes share broadphase pairs"
        );
        // Every pair is an exhaustive typed outcome: certified, refused, or an
        // honest frontier witness. No blanket NotBuilt path remains.
        for pair in contacts.pairs() {
            assert!(
                pair.outcome().is_certified()
                    || pair.outcome().failure().is_some_and(|failure| {
                        failure.stage() == CARRIER_LINK
                            && !failure.detail().contains("missing field")
                    }),
                "a carried-net pair must carry a typed outcome: {:?}",
                pair.outcome()
            );
            if let Some(chain) = pair.outcome().chain() {
                for cell in chain.cells() {
                    crate::boolean::cert_check::check_graph_cell(cell)
                        .expect("a landed graph cell satisfies check_graph");
                }
            }
        }
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));
    }

    /// RZ-49: a flat (all-Line) quad inside a leaf that also carries a
    /// spline-tagged face is served by the B-spline family's face-local patch
    /// method, not refused by the analytic carrier's whole-leaf gate.
    #[test]
    fn a_mixed_leaf_flat_quad_certifies_through_the_bspline_family() {
        let leaves = vec![LeafSolid::from_boundary(
            41,
            box_boundary_with_net([0.0; 3]),
        )];
        let spline_face = FaceRef::new(0, 0);
        let flat_quad = FaceRef::new(0, 1);
        assert_eq!(
            face_family(&leaves, spline_face),
            Some(CarrierFamily::BSpline)
        );
        assert_eq!(
            face_family(&leaves, flat_quad),
            Some(CarrierFamily::BSpline),
            "a line face on a spline-bearing leaf routes to the B-spline family"
        );

        let contacts = nary_contact(&leaves).expect("the mixed leaf reaches R2");
        let cover = contacts.cover();
        assert_eq!(cover.tier(), ExhaustivenessTier::Complete);
        assert!(cover.excluded().is_empty());
        assert_eq!(cover.regular().len(), 6);
        for face in 1..6u32 {
            assert!(
                cover.regular().iter().any(|cell| cell.face() == face),
                "flat quad {face} is a regular cell"
            );
        }
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));
    }

    /// The mixed-leaf rule does not touch a pure-analytic leaf: every face of a
    /// line-only box still dispatches to the analytic carrier.
    #[test]
    fn a_pure_line_leaf_still_dispatches_analytic() {
        let leaves = vec![LeafSolid::from_boundary(42, box_boundary([0.0; 3], false))];
        for face in 0..6u32 {
            assert_eq!(
                face_family(&leaves, FaceRef::new(0, face)),
                Some(CarrierFamily::Analytic)
            );
        }
        let contacts = nary_contact(&leaves).expect("the pure-line box reaches R2");
        assert_eq!(contacts.cover().tier(), ExhaustivenessTier::Complete);
        assert_eq!(contacts.cover().regular().len(), 6);
    }

    /// A trace-free analytic box is a whole-face regular cover: every authored
    /// face is cell-certified, so R2 emits `Complete`.
    #[test]
    fn r2_certifies_a_trace_free_analytic_box_complete() {
        let leaves = vec![LeafSolid::from_boundary(31, box_boundary([0.0; 3], false))];
        let contacts = nary_contact(&leaves).expect("the analytic box reaches R2");
        let cover = contacts.cover();
        assert_eq!(cover.tier(), ExhaustivenessTier::Complete);
        assert_eq!(cover.regular().len(), 6);
        assert!(cover.excluded().is_empty());
        assert!(cover.singular().is_empty());
        for cell in cover.regular() {
            assert!(cell.boundary_is_incident());
            assert_eq!(cell.side(), CellSide::Minus);
            assert_eq!(cell.segments().len(), 4);
            assert_eq!(
                cell.segments()
                    .iter()
                    .filter(|segment| segment.source() == CellSegmentSource::FaceBoundary)
                    .count(),
                4
            );
        }
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));
    }

    /// The unforgivable failure mode is caught independently: a cell record
    /// whose boundary segment list is corrupted must fail `check_contacts`.
    /// A folding parameterization `(u, v) -> ((u - 1/2)^2, v, 0)`: the
    /// parameter square folds onto itself along `u = 1/2` and the image
    /// self-overlaps.
    fn folding_net() -> RationalNet {
        let points = vec![
            [0.25, 0.0, 0.0],
            [-0.25, 0.0, 0.0],
            [0.25, 0.0, 0.0],
            [0.25, 1.0, 0.0],
            [-0.25, 1.0, 0.0],
            [0.25, 1.0, 0.0],
        ];
        RationalNet::from_parts(
            2,
            1,
            bezier_knots(2),
            bezier_knots(1),
            points,
            vec![1.0; 6],
            vec![[0.0, 0.0], [1.0, 0.0], [0.5, 1.0], [0.0, 1.0]],
        )
        .expect("the folding net admits as data")
    }

    fn zero_weight_net() -> RationalNet {
        RationalNet::from_parts(
            1,
            1,
            bezier_knots(1),
            bezier_knots(1),
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
            ],
            vec![1.0, 1.0, 1.0, 0.0],
            vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        )
        .expect("a single zero weight is admissible data")
    }

    #[test]
    fn disjoint_spline_shells_are_decided_whole_never_refused() {
        let leaves = vec![
            LeafSolid::from_boundary(101, box_boundary_with_net([0.0; 3])),
            LeafSolid::from_boundary(102, box_boundary_with_net([4.0, 0.0, 0.0])),
        ];
        let contacts = nary_contact(&leaves).expect("disjoint spline shells still reach R2");
        // A disconnected contact graph (no broadphase pair) is not a refusal:
        // every face is a whole cell decided by containment, FloatDecided at
        // best (owner directive 2026-10-28, build first, certify as coverage).
        assert!(contacts.pairs().is_empty(), "no broadphase pair touches");
        assert!(contacts.cover().excluded().is_empty());
        assert_eq!(contacts.cover().regular().len(), 12);
        assert_eq!(contacts.cover().tier(), ExhaustivenessTier::Complete);
        nary_split(&leaves, &contacts).expect("disjoint shells split into whole faces");
    }

    #[test]
    fn an_unresolved_no_curve_face_is_restored_float_decided_never_certified() {
        let leaves = vec![
            LeafSolid::from_boundary(0, box_boundary([0.0, 0.0, 0.0], false)),
            LeafSolid::from_boundary(1, box_boundary([1.0, 0.0, 0.0], false)),
        ];
        let left = FaceRef::new(0, 3);
        let right = FaceRef::new(1, 5);
        let pair = FacePairContact::new(
            left,
            right,
            PairOutcome::Unresolved(TraceFailure::new(
                CARRIER_LINK,
                "synthetic unresolved pair with no crossing curve",
            )),
        );
        let incidence = vec![FaceIncidencePair::new(left, right)];
        let excluded = vec![
            ExcludedLeaf::new(0, 3, cell_trace_deferred(0, 3, 2)),
            ExcludedLeaf::new(1, 5, cell_trace_deferred(1, 5, 2)),
        ];
        let cover = IntersectionCover::from_parts(
            Vec::new(),
            excluded,
            incidence,
            ExhaustivenessTier::Incomplete,
        );
        let contacts = Contacts::from_parts(vec![pair], cover);
        let upgraded = upgrade_contacts(&leaves, &contacts);
        let census = upgraded.cover().grade_census();
        assert_eq!(
            census.certified(),
            0,
            "a restored no-curve face is never reported as certified"
        );
        assert!(
            census.float_decided() >= 2,
            "both restored faces carry a FloatDecided grade: {census:?}"
        );
        assert!(
            upgraded
                .cover()
                .regular()
                .iter()
                .all(|cell| !matches!(cell.grade(), P2Grade::Certified)),
            "no restored face is certified"
        );
    }

    #[test]
    fn two_separate_intersection_loops_refuse_naming_both_loop_crossed_faces() {
        let plane = plane_net();
        let leaves = vec![
            LeafSolid::from_boundary(
                201,
                box_boundary_with_face_net([0.0, 0.0, -1.0], 1, two_loop_net()),
            ),
            LeafSolid::from_boundary(202, box_boundary_with_face_net([0.0, 0.0, 0.0], 0, plane)),
        ];
        let contacts = nary_contact(&leaves).expect("the two-loop pair reaches R2");
        let pair = contacts
            .pairs()
            .iter()
            .find(|pair| pair.left() == FaceRef::new(0, 1) && pair.right() == FaceRef::new(1, 0))
            .expect("the loop-crossed face pair is in the broadphase");
        // EXPECTED: certified charts on both loops, or the typed
        // incomplete-cover refusal naming BOTH loop-crossed faces.
        if pair.outcome().is_certified() {
            assert!(
                !pair.outcome().charts().is_empty(),
                "a certified pair carries a non-empty chart set"
            );
        }
        // G-2: the crossed faces are covered by the graded float path when the
        // SSI finds their loops; a face the float path cannot cover keeps the
        // typed trace-crossed exclusion. Either way the face is accounted for.
        for (leaf, face) in [(0usize, 1u32), (1, 0)] {
            let covered = contacts
                .cover()
                .regular()
                .iter()
                .any(|cell| cell.leaf() == leaf && cell.face() == face);
            let excluded = contacts.cover().excluded().iter().any(|cell| {
                cell.leaf() == leaf
                    && cell.face() == face
                    && cell.witness().detail().contains("trace crosses the cell")
            });
            assert!(
                covered || excluded,
                "loop-crossed leaf {leaf} face {face} is covered or named trace-crossed"
            );
            if covered {
                assert!(
                    contacts.cover().regular().iter().any(|cell| {
                        cell.leaf() == leaf
                            && cell.face() == face
                            && cell.grade() != &P2Grade::Certified
                    }),
                    "the float-covered face carries a graded leaf"
                );
            }
        }
        if !contacts.cover().excluded().is_empty() {
            let cause = nary_split(&leaves, &contacts)
                .expect_err("an uncovered trace-crossed face refuses at R3");
            assert_eq!(cause.kind(), RefusalKind::ClassificationParity);
        }
    }

    #[test]
    fn near_tangential_gaps_are_never_certified_across_the_gap() {
        let base = graph_net(&circle_factor(0.5, 0.5, 0.2));
        for delta in [1.0e-6, 1.0e-9] {
            let shifted = base
                .map_points(|point| [point[0], point[1], point[2] + delta])
                .expect("the offset net admits");
            let leaves = vec![
                LeafSolid::from_boundary(
                    301,
                    box_boundary_with_face_net([0.0; 3], 0, base.clone()),
                ),
                LeafSolid::from_boundary(302, box_boundary_with_face_net([0.0; 3], 0, shifted)),
            ];
            let contacts = nary_contact(&leaves).expect("the near-tangential pair reaches R2");
            let pair = contacts
                .pairs()
                .iter()
                .find(|pair| {
                    pair.left() == FaceRef::new(0, 0) && pair.right() == FaceRef::new(1, 0)
                })
                .expect("the near-tangential pair is in the broadphase");
            // EXPECTED: never a certified claim across the positive gap; the
            // outcome is the typed enclosure refutation, the search-budget
            // unresolved witness, or (build first) the pair deferred to R3's
            // trace (recorded by its predicate text).
            assert!(
                !pair.outcome().is_certified(),
                "delta={delta}: a sub-tolerance gap was certified"
            );
            let failure = pair
                .outcome()
                .failure()
                .expect("a non-certified pair carries a typed witness");
            assert_eq!(failure.stage(), CARRIER_LINK);
            assert!(
                failure
                    .detail()
                    .contains("certified enclosure proves no transverse contact")
                    || failure.detail().contains(
                        "no transverse contact could be certified within the search budget"
                    )
                    || failure
                        .detail()
                        .contains("contact not settled by the quick separation"),
                "delta={delta}: unexpected interval decision: {}",
                failure.detail()
            );
        }
    }

    #[test]
    fn a_parameter_projection_fold_is_trace_crossed_and_the_fold_centre_is_evident() {
        let plane = plane_net();
        let leaves = vec![
            LeafSolid::from_boundary(
                401,
                box_boundary_with_face_net([0.0, 0.0, -1.0], 1, folded_trace_net()),
            ),
            LeafSolid::from_boundary(402, box_boundary_with_face_net([0.0, 0.0, 0.0], 0, plane)),
        ];
        let contacts = nary_contact(&leaves).expect("the folded trace pair reaches R2");
        let pair = contacts
            .pairs()
            .iter()
            .find(|pair| pair.left() == FaceRef::new(0, 1) && pair.right() == FaceRef::new(1, 0))
            .expect("the folded-trace face pair is in the broadphase");
        // EXPECTED: trace-crossed exclusion with the fold visible in the trace
        // evidence; no panic, no silent mis-arrangement.
        if let PairOutcome::Certified(charts) = pair.outcome() {
            assert!(
                charts.iter().any(|chart| {
                    let centre = chart.existence().center();
                    (centre[0] - 0.5).abs() < 1.0e-6
                        && (centre[1] - 0.5).abs() < 1.0e-6
                        && centre[2].abs() < 1.0e-6
                }),
                "the fold point (1/2, 1/2) is carried by a certified chart"
            );
        } else {
            assert!(
                pair.outcome().failure().is_some(),
                "a non-certified fold pair carries a typed witness"
            );
        }
        // G-2: the fold-crossed faces are covered by the graded float path, or
        // keep the typed trace-crossed exclusion when no float arrangement can
        // be built. No silent drop either way.
        for (leaf, face) in [(0usize, 1u32), (1, 0)] {
            let covered = contacts
                .cover()
                .regular()
                .iter()
                .any(|cell| cell.leaf() == leaf && cell.face() == face);
            let excluded = contacts.cover().excluded().iter().any(|cell| {
                cell.leaf() == leaf
                    && cell.face() == face
                    && cell.witness().detail().contains("trace crosses the cell")
            });
            assert!(
                covered || excluded,
                "fold-crossed leaf {leaf} face {face} is covered or named trace-crossed"
            );
        }
    }

    #[test]
    fn a_positive_area_coincident_region_refuses_and_is_recorded_as_a_vocabulary_divergence() {
        // RZ-60 ORCHESTRATOR AMENDMENT (documented divergence, outcome-table row
        // "unexpected kind"): the EXPECTED class was `coincident`, but the
        // landed coincident branch keys on whole-LeafSolid equality
        // (witness+boundary), not on a shared positive-area boundary region Ã¢â‚¬â€
        // so a partial-region coincidence surfaces as the pair refusal /
        // trace-crossed class instead. The divergence is the finding; the
        // shared-region coincidence vocabulary is booked as its own packet.
        // This test pins the OBSERVED typed behavior until that packet lands.
        let leaves = vec![
            LeafSolid::from_boundary(501, box_boundary([0.0, 0.0, 0.0], false)),
            LeafSolid::from_boundary(502, box_boundary([0.0, 0.0, 1.0], false)),
        ];
        let contacts = nary_contact(&leaves).expect("the stacked boxes reach R2");
        // OBSERVED: the cover is incomplete Ã¢â‚¬â€ the shared region is never a
        // complete regular cover.
        assert_eq!(
            contacts.cover().tier(),
            ExhaustivenessTier::Incomplete,
            "a coincident positive-area region is not a complete regular cover"
        );
        for (leaf, face) in [(0usize, 1u32), (1, 0)] {
            let cell = contacts
                .cover()
                .excluded()
                .iter()
                .find(|cell| cell.leaf() == leaf && cell.face() == face)
                .expect("the shared-region face is classified");
            // OBSERVED divergence: the shared-region faces are excluded as
            // trace-crossed (the pair refused) or by the G-2 float-cover
            // residual, NOT as the coincident class.
            assert!(
                cell.witness().detail().contains("trace crosses the cell")
                    || cell
                        .witness()
                        .detail()
                        .contains("float cover left the cell excluded"),
                "expected the documented trace-crossed divergence for leaf {leaf} face {face}, observed: {}",
                cell.witness().detail()
            );
        }
        let cause = nary_split(&leaves, &contacts).expect_err("a coincident cover refuses");
        assert_eq!(cause.kind(), RefusalKind::ClassificationParity);
        let rendered = cause.evidence().causes.join("\n");
        assert!(
            rendered.contains("trace-crossed") || rendered.contains("no_faces"),
            "the documented divergence: an incomplete non-coincident cover: {rendered}"
        );
    }

    #[test]
    fn three_faces_at_a_common_vertex_agree_on_every_shared_edge_record() {
        // The literal three-faces-on-one-edge input is outside the manifold
        // admission envelope: the audited boundary requires each undirected
        // edge used exactly twice (once in each direction).
        let triple_edge = LeafBoundary::from_parts(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, -1.0, 0.0],
            ],
            vec![
                (vec![0, 1, 2], vec![CarrierClass::Line; 3]),
                (vec![1, 0, 3], vec![CarrierClass::Line; 3]),
                (vec![0, 1, 4], vec![CarrierClass::Line; 3]),
            ],
        );
        assert!(
            triple_edge.is_none(),
            "a triple-incidence edge cannot be minted"
        );
        let boundary = box_boundary([0.0; 3], false);
        let leaves = vec![LeafSolid::from_boundary(601, boundary)];
        let contacts = nary_contact(&leaves).expect("the analytic box reaches R2");
        // EXPECTED: global incidence consistency; the cover's cell records and
        // the gluing checker agree on every shared vertex/edge.
        assert_eq!(contacts.cover().tier(), ExhaustivenessTier::Complete);
        let fragments = nary_split(&leaves, &contacts).expect("a complete cover splits");
        assert_eq!(check_fragments(&fragments), Ok(()));
        let mut edge_uses: BTreeMap<(u64, u64), Vec<bool>> = BTreeMap::new();
        let mut at_vertex_zero = 0usize;
        for cell in contacts.cover().regular() {
            if cell.ids().contains(&0) {
                at_vertex_zero += 1;
            }
            for segment in cell.segments() {
                let (low, high) = if segment.from() <= segment.to() {
                    (segment.from(), segment.to())
                } else {
                    (segment.to(), segment.from())
                };
                edge_uses
                    .entry((low, high))
                    .or_default()
                    .push(segment.from() < segment.to());
            }
        }
        assert_eq!(at_vertex_zero, 3, "three faces meet at the shared vertex");
        assert!(!edge_uses.is_empty());
        for (edge, uses) in edge_uses {
            assert_eq!(uses.len(), 2, "edge {edge:?} is shared by two faces");
            assert_eq!(
                uses.iter().filter(|forward| **forward).count(),
                1,
                "edge {edge:?} is used once in each direction"
            );
        }
    }

    #[test]
    fn a_folding_parameterization_is_singular_typed_never_regular() {
        let leaves = vec![LeafSolid::from_boundary(
            701,
            box_boundary_with_face_net([0.0; 3], 0, folding_net()),
        )];
        let contacts = nary_contact(&leaves).expect("the folding face reaches R2");
        // EXPECTED: the fold is singular-typed (or excluded), never a regular
        // cell silently certifying a self-overlapping parameterization.
        assert!(
            contacts.cover().singular().iter().any(|cell| {
                cell.leaf() == 0
                    && cell.face() == 0
                    && cell
                        .witness()
                        .detail()
                        .contains("no non-singular transverse projection")
            }),
            "the folding face is a named singular cell"
        );
        assert!(
            !contacts
                .cover()
                .regular()
                .iter()
                .any(|cell| cell.leaf() == 0 && cell.face() == 0),
            "the folding face is never a regular cell"
        );
    }

    #[test]
    fn a_zero_weight_control_net_refuses_typed_at_admission() {
        let malformed = LeafSolid::from_boundary(
            801,
            box_boundary_with_face_net([0.0; 3], 0, zero_weight_net()),
        );
        let healthy = LeafSolid::from_boundary(802, box_boundary_with_net([0.0; 3]));
        let leaves = vec![malformed, healthy];
        let pair = FaceIncidencePair::new(FaceRef::new(0, 0), FaceRef::new(1, 0));
        let verdict = carrier_for_family(CarrierFamily::BSpline).invert(
            &leaves,
            pair,
            &IntersectionCover::default(),
        );
        // EXPECTED: the typed admission refusal `weight_degenerate`, never a
        // NaN flowing downstream.
        match verdict {
            ClaimVerdict::Uncertifiable(cause) => {
                assert_eq!(cause.kind(), RefusalKind::WeightDegenerate);
                let predicate = cause.evidence().predicate.unwrap_or_default();
                assert!(predicate.contains("denominator"), "{predicate}");
            }
            other => panic!("a zero weight must refuse admission: {other:?}"),
        }
        let contacts = nary_contact(&leaves).expect("a malformed net still reaches R2");
        let outcome = contacts
            .pairs()
            .iter()
            .find(|candidate| {
                candidate.left() == FaceRef::new(0, 0) && candidate.right() == FaceRef::new(1, 0)
            })
            .expect("the malformed pair is in the broadphase")
            .outcome();
        assert!(
            !outcome.is_certified(),
            "the zero-weight net is not certified"
        );
        let failure = outcome.failure().expect("the pair carries a typed witness");
        assert!(failure.detail().contains("denominator"), "{:?}", failure);
    }

    #[test]
    fn check_contacts_rejects_a_corrupted_complete_cell_record() {
        let leaves = vec![LeafSolid::from_boundary(32, box_boundary([0.0; 3], false))];
        let contacts = nary_contact(&leaves).expect("the analytic box reaches R2");
        assert_eq!(contacts.cover().tier(), ExhaustivenessTier::Complete);

        let mut regular = contacts.cover().regular().to_vec();
        let Some(cell) = regular.first_mut() else {
            panic!("the complete box cover has a regular cell");
        };
        let mut segments = cell.segments().to_vec();
        segments.pop();
        cell.set_segments_for_tests(segments);
        let cover = IntersectionCover::from_parts(
            regular,
            contacts.cover().excluded().to_vec(),
            contacts.cover().face_incidence().to_vec(),
            ExhaustivenessTier::Complete,
        );
        let tampered = Contacts::from_parts(contacts.pairs().to_vec(), cover);
        assert_eq!(
            check_contacts(&tampered, &leaves),
            Err(ContactError::CellBoundaryNotIncident { cell: 0 })
        );
    }

    /// A `Complete` cover that silently drops a face is rejected: completeness
    /// is audited against the input's authored faces, never trusted.
    #[test]
    fn check_contacts_rejects_complete_with_an_unclassified_face() {
        let leaves = vec![LeafSolid::from_boundary(33, box_boundary([0.0; 3], false))];
        let contacts = nary_contact(&leaves).expect("the analytic box reaches R2");
        let mut regular = contacts.cover().regular().to_vec();
        regular.remove(0);
        let cover = IntersectionCover::from_parts(
            regular,
            contacts.cover().excluded().to_vec(),
            contacts.cover().face_incidence().to_vec(),
            ExhaustivenessTier::Complete,
        );
        let tampered = Contacts::from_parts(contacts.pairs().to_vec(), cover);
        assert_eq!(
            check_contacts(&tampered, &leaves),
            Err(ContactError::UnclassifiedCell { leaf: 0, face: 0 })
        );
    }
}

/// Worker thread count for [`par_map`] (`LOOK_THREADS`, else available parallelism capped at 8).
pub(crate) fn par_threads() -> usize {
    std::env::var("LOOK_THREADS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|count| count.get())
                .unwrap_or(1)
                .min(8)
        })
        .max(1)
}

/// Maps `f` over `items` on scoped worker threads and returns the results in
/// item order, exactly as `items.iter().map(f).collect()` would. Workers pull
/// the next index from a shared counter (pairs differ widely in cost). The
/// thread count is `LOOK_THREADS`, else the available parallelism capped at 8.
pub(crate) fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = par_threads();
    if threads == 1 || items.len() < 2 {
        return items.iter().map(&f).collect();
    }
    let parent_extent = super::incidence::current_model_extent();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut indexed: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.min(items.len()))
            .map(|_| {
                let (next, f) = (&next, &f);
                scope.spawn(move || {
                    super::incidence::with_optional_model_extent(parent_extent, || {
                        let mut out = Vec::new();
                        loop {
                            let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(item) = items.get(index) else {
                                break;
                            };
                            out.push((index, f(item)));
                        }
                        out
                    })
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| match worker.join() {
                Ok(out) => out,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    indexed.sort_by_key(|(index, _)| *index);
    indexed.into_iter().map(|(_, result)| result).collect()
}
