#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R3-split: the arrangement fragmenter (`realize.yaml`).
//!
//! RZ-30 (amendment 2) lands the body: R3 consumes the R2
//! [`IntersectionCover`](super::nary::IntersectionCover) (the P4.1 completeness
//! authority, carried on [`Contacts`]) and materializes one geometry-carrying
//! [`Fragment`] per certified regular leaf — the domain partition R2 emitted.
//! The fragments retain the cover, so the R2->R3 round-trip carries every
//! witness intact.
//!
//! The split is sound only over a **complete** cover with no excluded leaves;
//! an incomplete cover (or an excluded leaf) is refused honestly
//! (`ClassificationParity`, `Inconclusive`) rather than approximated, because
//! the gluing invariant cannot be certified over a partition R2 did not close
//! (D2). The independent gluing checker is
//! [`check_fragments`](super::checks::check_fragments).
//!
//! RZ-40 de-branching: this stage never matches on a surface kind. It consumes
//! only the carrier-agnostic `Contacts` cover and mints fragments from the
//! certified cells, so the E7 defect (refusing a spline trace because of its
//! surface kind) is unrepresentable here.

use std::collections::{BTreeMap, BTreeSet};

use truck_epistemics::realize::{AuthoredFaceId, Backing, Cause, Evidence, NodeId, RefusalKind};
use truck_epistemics::P2Grade;

use super::boolfn::Signature;
use super::nary::{
    not_built, Contacts, ExhaustivenessTier, FragmentGeometry, Fragments, IntersectionCover,
    LeafSolid, TraceFailure, WholeFaceDecision,
};
use super::nassemble::{is_shared_identity, LOCAL_ID_BASE, SHARED_ID_BASE};
use super::select::Fragment;

/// The arrangement fragments partitioning every certified regular leaf of the
/// intersection cover, each carrying its clipped sub-vertex geometry.
///
/// Refuses `NotBuilt { link: "R3-split" }` when an individual cell fails the
/// geometry audit, and `ClassificationParity`/`Inconclusive` when the cover is
/// not a completeness certificate.
// @theorem S9
pub fn nary_split(leaves: &[LeafSolid], contacts: &Contacts) -> Result<Fragments, Cause> {
    let cover = contacts.cover();

    // COVER-1: a proven non-contacting excluded face is decided whole, never
    // refused. The decision is a `FloatDecided` whole-face fragment whose
    // identity is the authored face's own loop/ids; the cover records it and
    // stays honestly `Incomplete`.
    let whole = super::cover_term::whole_face_fragments(leaves, contacts);
    let decided: BTreeSet<(usize, u32)> = whole
        .iter()
        .map(|(decision, _)| (decision.leaf(), decision.face()))
        .collect();

    // Certification is coverage, not a gate (graded realization, G-1): R3
    // proceeds when every excluded leaf carries a graded or whole-decided
    // resolution. An excluded leaf with neither, or a singular leaf, is the
    // honest remainder, so the itemized refusal names exactly that remainder. A
    // cover that is neither `Complete` nor carries any resolution at all keeps
    // the landed refusal.
    let ungraded = cover
        .excluded()
        .iter()
        .any(|cell| cell.grade().is_none() && !decided.contains(&(cell.leaf(), cell.face())));
    let has_singular = !cover.singular().is_empty();
    let graded_present = cover
        .regular()
        .iter()
        .any(|cell| !matches!(cell.grade(), P2Grade::Certified))
        || cover.excluded().iter().any(|cell| cell.grade().is_some())
        || !whole.is_empty();
    let certified_cover = cover.tier() == ExhaustivenessTier::Complete
        && cover.excluded().is_empty()
        && cover.singular().is_empty();
    eprintln!(
        "COVER-1 cover: excluded={} decided_whole={} undecided={} singular={} tier={}",
        cover.excluded().len(),
        whole.len(),
        cover
            .excluded()
            .iter()
            .filter(|cell| cell.grade().is_none() && !decided.contains(&(cell.leaf(), cell.face())))
            .count(),
        cover.singular().len(),
        tier_label(cover.tier()),
    );
    if !certified_cover && (ungraded || has_singular || !graded_present) {
        return Err(incomplete_cover(cover, leaves, &decided));
    }

    let mut fragments: Vec<Fragment> = Vec::new();
    for cell in cover.regular() {
        // The provenance must name a real face of a real input leaf.
        let leaf = match leaves.get(cell.leaf()) {
            Some(leaf) => leaf,
            None => return Err(not_built("R3-split")),
        };
        if cell.face() as usize >= leaf.boundary().faces().len() {
            return Err(not_built("R3-split"));
        }
        let provenance = super::nary::FaceRef::new(cell.leaf(), cell.face());
        let sources = cell
            .segments()
            .iter()
            .map(|segment| segment.source())
            .collect::<Vec<_>>();
        let crossings = cell
            .segments()
            .iter()
            .map(|segment| segment.crossing_set().clone())
            .collect::<Vec<_>>();
        let contacts = cell
            .segments()
            .iter()
            .map(|segment| segment.contact_set().clone())
            .collect::<Vec<_>>();
        let Some(geometry) = FragmentGeometry::from_parts_with_crossings(
            // @allow(R2-silent-loss): the else arm returns the typed not_built refusal
            provenance,
            cell.param(),
            cell.vertices().to_vec(),
            cell.loops().to_vec(),
            cell.ids().to_vec(),
            sources,
            crossings,
        ) else {
            return Err(not_built("R3-split"));
        };
        let geometry = geometry
            .with_seed(cell.seed())
            .with_edge_contacts(contacts)
            .with_uvs(cell.uvs().to_vec());
        let incident = Signature::from_bits(&incidence_bits(leaves.len(), cell.leaf()));
        let fragment = match cell.grade() {
            P2Grade::Certified => Fragment::certified(incident, geometry),
            P2Grade::Snapped { .. } => Fragment::graded(incident, geometry, cell.grade().clone())
                .ok_or_else(|| not_built("R3-split"))?,
            P2Grade::FloatDecided => Fragment::graded(incident, geometry, P2Grade::FloatDecided)
                .ok_or_else(|| not_built("R3-split"))?,
        };
        fragments.push(fragment);
    }

    // The decided whole authored faces are emitted after the certified regular
    // cells, in cover order. Their identity is the authored loop/ids, so the
    // 1-cell incidence they carry pairs with the neighbouring authored faces.
    let mut decisions: Vec<WholeFaceDecision> = Vec::with_capacity(whole.len());
    for (decision, fragment) in whole {
        fragments.push(fragment);
        decisions.push(decision);
    }

    let certified = fragments
        .iter()
        .filter(|fragment| matches!(fragment.grade(), P2Grade::Certified))
        .count();
    eprintln!(
        "G-3C2 census: fragments={} certified={} float={}",
        fragments.len(),
        certified,
        fragments.len() - certified
    );
    static CHAINED_PRINTED: std::sync::Once = std::sync::Once::new();
    CHAINED_PRINTED.call_once(|| {
        eprintln!(
            "G-3C2 dcel: chained={}",
            crate::face_arrangement::dcel_chained_total()
        );
    });

    check_r3_identities(leaves, &fragments)?;

    // Conservation: a face that is only a graded excluded cell (or has no cell
    // at all) is not covered. Name every such authored face instead of letting
    // the graded band stand in for it.
    let missing = super::r3_conserve::uncovered_faces(leaves, cover, &decided);
    if !missing.is_empty() {
        let itemized = missing
            .iter()
            .take(10)
            .map(|(leaf, face)| format!("(leaf={leaf},face={face})"))
            .collect::<Vec<_>>()
            .join(",");
        return Err(r3_contract_cause(
            "r3_conservation",
            vec![format!(
                "uncovered_faces count={} first=[{itemized}]",
                missing.len()
            )],
        ));
    }

    Ok(Fragments::with_cover(
        fragments,
        cover.clone().with_whole_face_decisions(decisions),
    ))
}

/// The R3 identity/incidence contract (G-3B).
///
/// **I-ID.** Every vertex id of every regular fragment is in exactly one
/// namespace: AUTHORED (`id < authored vertex count` and the coordinate is
/// bit-equal to that authored vertex), SHARED (`is_shared_identity`), or LOCAL
/// (`local_vertex_identity`'s `LOCAL_ID_BASE` prefix). Identity is decided by
/// exact bits, never a tolerance.
///
/// **I-INC** (spec §5). Within each leaf, every undirected 1-cell of the
/// fragments is used by exactly two fragments, once in each direction.
fn check_r3_identities(leaves: &[LeafSolid], fragments: &[Fragment]) -> Result<(), Cause> {
    let mut foreign: Vec<(usize, u32, u64)> = Vec::new();
    for fragment in fragments {
        let Some(geometry) = fragment.geometry() else {
            // @allow(R2-silent-loss): a fragment without geometry carries no identity or 1-cell to check
            continue;
        };
        let leaf_index = geometry.provenance().leaf();
        let face = geometry.provenance().face();
        let Some(leaf) = leaves.get(leaf_index) else {
            // @allow(R2-silent-loss): the missing leaf is recorded in the foreign-id refusal list, not dropped
            foreign.extend(geometry.ids().iter().map(|&id| (leaf_index, face, id)));
            continue;
        };
        let authored = leaf.boundary().vertices();
        for (id, coordinate) in geometry.ids().iter().zip(geometry.vertices().iter()) {
            let admitted = if let Some(expected) = usize::try_from(*id)
                .ok()
                .and_then(|index| authored.get(index))
            {
                expected
                    .iter()
                    .zip(coordinate.iter())
                    .all(|(authored, actual)| authored.to_bits() == actual.to_bits())
            } else if let Some(vertex) = ((*id >> 32) == leaf_index as u64)
                .then(|| (*id & 0xffff_ffff) as usize)
                .and_then(|vertex| authored.get(vertex))
            {
                // The identity table's singleton class id `(leaf << 32) | v`:
                // it names this leaf's authored vertex, whose position is the
                // class's own (a singleton is not snapped).
                vertex
                    .iter()
                    .zip(coordinate.iter())
                    .all(|(authored, actual)| authored.to_bits() == actual.to_bits())
            } else {
                is_shared_identity(*id) || (LOCAL_ID_BASE..SHARED_ID_BASE).contains(id)
            };
            if !admitted {
                foreign.push((leaf_index, face, *id));
                // `LOOK_FOREIGN_TRACE=1`: the refused id's fragment, whole.
                if super::diag::on("LOOK_FOREIGN_TRACE") {
                    eprintln!(
                        "FOREIGN leaf={leaf_index} face={face} id={id:#x} at={coordinate:?}                          fragment={:?}",
                        geometry
                            .ids()
                            .iter()
                            .zip(geometry.vertices().iter())
                            .map(|(id, p)| format!("{id:#x}@{p:?}"))
                            .collect::<Vec<_>>()
                    );
                }
            }
        }
    }
    if !foreign.is_empty() {
        let itemized = foreign
            .iter()
            .take(10)
            .map(|(leaf, face, id)| format!("(leaf={leaf},face={face},id={id})"))
            .collect::<Vec<_>>()
            .join(",");
        return Err(r3_contract_cause(
            "r3_identity",
            vec![format!(
                "foreign_ids count={} first=[{itemized}]",
                foreign.len()
            )],
        ));
    }

    // I-INC: the uses of each undirected 1-cell of each leaf.
    let mut uses: BTreeMap<(usize, u64, u64), Vec<(usize, bool)>> = BTreeMap::new();
    for (index, fragment) in fragments.iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            // @allow(R2-silent-loss): a fragment without geometry carries no identity or 1-cell to check
            continue;
        };
        let leaf = geometry.provenance().leaf();
        for (from, to) in geometry.iter_edges() {
            if from == to {
                continue;
            }
            let key = if from < to {
                (leaf, from, to)
            } else {
                (leaf, to, from)
            };
            uses.entry(key).or_default().push((index, from < to));
        }
    }
    let mut histogram: BTreeMap<usize, usize> = BTreeMap::new();
    let mut unpaired: Vec<(usize, u64, u64, usize)> = Vec::new();
    for (&(leaf, a, b), members) in &uses {
        *histogram.entry(members.len()).or_default() += 1;
        let two_fragments = members.len() == 2
            && members
                .first()
                .zip(members.last())
                .is_some_and(|(first, last)| first.0 != last.0);
        let both_directions = members.iter().filter(|(_, forward)| *forward).count() == 1;
        if !two_fragments || !both_directions {
            unpaired.push((leaf, a, b, members.len()));
        }
    }
    for (leaf, a, b, count) in &unpaired {
        super::dlog::record("R3", "unpaired_cell")
            .outcome("refusal")
            .ids(&[*a, *b])
            .text(|| format!("leaf {leaf}, uses {count}"))
            .emit();
    }
    if !unpaired.is_empty() && crate::boolean::diag::on("LOOK_UNPAIRED_TRACE") {
        // Unpaired 1-cells grouped by the source face of each member fragment.
        let mut by_face: BTreeMap<(usize, u32), usize> = BTreeMap::new();
        let mut once_ids = [0usize; 4];
        for (leaf, a, b, _) in &unpaired {
            for &(index, _) in uses.get(&(*leaf, *a, *b)).into_iter().flatten() {
                if let Some(geometry) = fragments
                    .get(index)
                    .and_then(|fragment| fragment.geometry())
                {
                    *by_face
                        .entry((*leaf, geometry.provenance().face()))
                        .or_default() += 1;
                }
            }
            for id in [*a, *b] {
                let class = if is_shared_identity(id) {
                    2
                } else if (LOCAL_ID_BASE..SHARED_ID_BASE).contains(&id) {
                    1
                } else if id < LOCAL_ID_BASE {
                    0
                } else {
                    3
                };
                once_ids[class] += 1;
            }
        }
        let mut ranked: Vec<_> = by_face.into_iter().collect();
        ranked.sort_by(|left, right| right.1.cmp(&left.1));
        eprintln!(
            "UNPAIRED faces={} id_classes authored={} local={} shared={} other={}",
            ranked.len(),
            once_ids[0],
            once_ids[1],
            once_ids[2],
            once_ids[3]
        );
        for ((leaf, face), count) in ranked.iter().take(40) {
            eprintln!("UNPAIRED face {leaf}:{face} cells={count}");
        }
        let mut shown: BTreeSet<usize> = BTreeSet::new();
        for (leaf, a, b, _) in unpaired.iter().take(6) {
            for &(index, _) in uses.get(&(*leaf, *a, *b)).into_iter().flatten() {
                if !shown.insert(index) {
                    continue;
                }
                let Some(geometry) = fragments.get(index).and_then(|f| f.geometry()) else {
                    continue;
                };
                for (loop_no, loop_) in geometry.loops().iter().enumerate() {
                    let steps: Vec<String> = loop_
                        .iter()
                        .map(|&v| {
                            let p = geometry.vertices().get(v).copied().unwrap_or([f64::NAN; 3]);
                            format!(
                                "{:#x}@({:.6},{:.6},{:.6})",
                                geometry.ids().get(v).copied().unwrap_or(0),
                                p[0],
                                p[1],
                                p[2]
                            )
                        })
                        .collect();
                    eprintln!("UNPAIRED frag={index} loop={loop_no} {}", steps.join(" "));
                }
            }
        }
        // Bins by the identity class of each end and how the 1-cell is used.
        let class = |id: u64| -> &'static str {
            if id >= 0x7000_0000_0000_0000 {
                "fallback"
            } else if id >= 0x6000_0000_0000_0000 {
                "triple"
            } else if id >= 0x5000_0000_0000_0000 {
                "arc"
            } else if id >= SHARED_ID_BASE {
                "seed"
            } else if id >= LOCAL_ID_BASE {
                "local"
            } else {
                "authored"
            }
        };
        let mut bins: BTreeMap<String, usize> = BTreeMap::new();
        for (leaf, a, b, count) in &unpaired {
            let (mut x, mut y) = (class(*a), class(*b));
            if x > y {
                std::mem::swap(&mut x, &mut y);
            }
            let usage = match count {
                1 => "once".to_string(),
                2 => {
                    let forward = uses
                        .get(&(*leaf, *a, *b))
                        .map_or(0, |members| members.iter().filter(|(_, f)| *f).count());
                    if forward == 1 {
                        "twice_same_fragment".to_string()
                    } else {
                        "twice_same_direction".to_string()
                    }
                }
                n => format!("{n}x"),
            };
            *bins.entry(format!("{x}-{y} {usage}")).or_default() += 1;
        }
        for (bin, count) in &bins {
            eprintln!("UNPAIRED bin {bin} = {count}");
        }
        for (leaf, a, b, count) in unpaired.iter().take(12) {
            let members: Vec<String> = uses
                .get(&(*leaf, *a, *b))
                .into_iter()
                .flatten()
                .filter_map(|&(index, forward)| {
                    let geometry = fragments.get(index)?.geometry()?;
                    let position = geometry.edges().iter().position(|&(from, to)| {
                        (from == *a && to == *b) || (from == *b && to == *a)
                    })?;
                    let source = geometry
                        .edge_sources()
                        .get(position)
                        .map(|source| format!("{source:?}"))
                        .unwrap_or_default();
                    let at = |id: u64| {
                        geometry
                            .ids()
                            .iter()
                            .position(|&candidate| candidate == id)
                            .and_then(|slot| geometry.vertices().get(slot).copied())
                    };
                    Some(format!(
                        "frag={index} face={} fwd={forward} src={source} loop_len={} a_at={:?} b_at={:?}",
                        geometry.provenance().face(),
                        geometry.ids().len(),
                        at(*a),
                        at(*b)
                    ))
                })
                .collect();
            eprintln!(
                "UNPAIRED cell leaf={leaf} a={a:#x} b={b:#x} uses={count} members={members:?}"
            );
            if super::provenance::on() {
                eprintln!(
                    "  PROV {a:#x} ({}): {}",
                    super::provenance::name(*a),
                    super::provenance::line(*a)
                );
                eprintln!(
                    "  PROV {b:#x} ({}): {}",
                    super::provenance::name(*b),
                    super::provenance::line(*b)
                );
            }
        }
    }
    if !unpaired.is_empty() {
        let itemized = unpaired
            .iter()
            .take(10)
            .map(|(leaf, a, b, uses)| format!("(leaf={leaf},a={a},b={b},uses={uses})"))
            .collect::<Vec<_>>()
            .join(",");
        return Err(r3_contract_cause(
            "r3_incidence",
            vec![format!(
                "unpaired_cells count={} histogram={histogram:?} first=[{itemized}]",
                unpaired.len()
            )],
        ));
    }

    eprintln!(
        "G-3B R3: fragments={} foreign_ids=0 unpaired_cells=0",
        fragments.len()
    );
    Ok(())
}

/// The typed refusal of a broken R3 identity/incidence contract. It keeps the
/// landed R3 refusal carrier (`ClassificationParity`, `Inconclusive`,
/// `R3-split`) and adds the itemized contract detail.
fn r3_contract_cause(predicate: &str, causes: Vec<String>) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::ClassificationParity,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R3-split".to_string()),
            predicate: Some(predicate.to_string()),
            causes,
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The landed exclusion-cause vocabulary of a cover-completeness refusal. The
/// labels are data: they name the R2 emitter's exclusion reason, never a new
/// R3 diagnosis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ExclusionClass {
    /// A certified or unresolved trace crosses the cell (trace-segment carrier
    /// not yet populated).
    TraceCrossed,
    /// The cell's chart is singular.
    Singular,
    /// The leaf's authored geometry coincides with another input leaf.
    Coincident,
    /// The leaf is in a disconnected cover component.
    Disconnected,
    /// The carrier could not certify the cell (eval/enclose/jet/incidence).
    CarrierRefused,
}

impl ExclusionClass {
    /// Every class in the vocabulary's stable reporting order.
    const ALL: [Self; 5] = [
        Self::TraceCrossed,
        Self::Singular,
        Self::Coincident,
        Self::Disconnected,
        Self::CarrierRefused,
    ];

    /// The stable class label.
    const fn label(self) -> &'static str {
        match self {
            Self::TraceCrossed => "trace-crossed",
            Self::Singular => "singular",
            Self::Coincident => "coincident",
            Self::Disconnected => "disconnected",
            Self::CarrierRefused => "carrier-refused",
        }
    }

    /// The class of one excluded cell, read from the landed R2 witness text.
    fn of_excluded(witness: &TraceFailure) -> Self {
        let detail = witness.detail();
        if detail.contains("trace crosses the cell") {
            // @allow(R2-prose-classify): stable producer-owned detail vocabulary written by nary/contact; this is the vocabulary adapter, not free prose
            Self::TraceCrossed
        } else if detail.contains("coincides with another input leaf") {
            // @allow(R2-prose-classify): stable producer-owned detail vocabulary; the class label is its only reader
            Self::Coincident
        } else if detail.contains("disconnected cover component") {
            // @allow(R2-prose-classify): stable producer-owned detail vocabulary; the class label is its only reader
            Self::Disconnected
        } else if detail.contains("singular") {
            // @allow(R2-prose-classify): stable producer-owned detail vocabulary; the class label is its only reader
            Self::Singular
        } else {
            Self::CarrierRefused
        }
    }
}

/// The stable tier label carried with the witness list.
fn tier_label(tier: ExhaustivenessTier) -> &'static str {
    match tier {
        ExhaustivenessTier::Complete => "complete",
        ExhaustivenessTier::Incomplete => "incomplete",
    }
}

/// The `LeafRef` node half of an input leaf: its identity digest, zero-padded
/// into the content-address shape the refusal carrier expects.
fn leaf_node(witness: u64) -> NodeId {
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&witness.to_le_bytes());
    NodeId::new(bytes)
}

/// The witness list of a cover R2 did not close: one entry per non-regular
/// (excluded or singular) cell, grouped by leaf, plus the per-class counts and
/// the tier. The list is data only; the refusal semantics are unchanged.
fn witness_rows(
    cover: &IntersectionCover,
    decided: &BTreeSet<(usize, u32)>,
) -> BTreeMap<usize, Vec<(u32, ExclusionClass)>> {
    let mut per_leaf: BTreeMap<usize, Vec<(u32, ExclusionClass)>> = BTreeMap::new();
    for cell in cover.excluded() {
        // A graded exclusion was resolved by the band producer, and a
        // whole-decided exclusion by COVER-1; the refusal names only the
        // undecided remainder (G-1).
        let graded = cell.grade().is_some();
        let whole_decided = decided.contains(&(cell.leaf(), cell.face()));
        if graded || whole_decided {
            continue;
        }
        if crate::boolean::diag::on("LOOK_EXCLUDED_DETAIL") {
            eprintln!(
                "EXCLUDED leaf={} face={} {:?}",
                cell.leaf(),
                cell.face(),
                cell.witness()
            );
        }
        per_leaf
            .entry(cell.leaf())
            .or_default()
            .push((cell.face(), ExclusionClass::of_excluded(cell.witness())));
    }
    for cell in cover.singular() {
        if crate::boolean::diag::on("LOOK_EXCLUDED_DETAIL") {
            eprintln!(
                "SINGULAR leaf={} face={} {:?}",
                cell.leaf(),
                cell.face(),
                cell.witness()
            );
        }
        per_leaf
            .entry(cell.leaf())
            .or_default()
            .push((cell.face(), ExclusionClass::Singular));
    }
    per_leaf
}

/// The honest refusal of a partition R2 did not close: an UPSTREAM
/// incompleteness surfaced under `ClassificationParity` (`Inconclusive`), never
/// a silent approximation. The payload is widened with the excluded-cell
/// witness list (leaf, faces, cause class, per-class counts, tier); the
/// emitter-fixed tags stay exactly as landed.
fn incomplete_cover(
    cover: &IntersectionCover,
    leaves: &[LeafSolid],
    decided: &BTreeSet<(usize, u32)>,
) -> Cause {
    let per_leaf = witness_rows(cover, decided);
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut leaves_carried = Vec::new();
    let mut causes = Vec::new();
    for (&leaf_index, cells) in &per_leaf {
        let node = leaves
            .get(leaf_index)
            .map_or_else(|| leaf_node(0), |leaf| leaf_node(leaf.witness()));
        let mut faces = String::new();
        for &(face, class) in cells {
            if !faces.is_empty() {
                faces.push(',');
            }
            faces.push_str(&format!("{face}:{}", class.label()));
            *counts.entry(class.label()).or_insert(0) += 1;
            leaves_carried.push((node, Some(AuthoredFaceId(face))));
        }
        causes.push(format!("excluded leaf={leaf_index} faces={faces}"));
    }
    let per_class = ExclusionClass::ALL
        .iter()
        .map(|class| {
            format!(
                "{}={}",
                class.label(),
                counts.get(class.label()).copied().unwrap_or(0)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    causes.push(format!("exclusion_counts {per_class}"));
    causes.push(format!("cover_tier={}", tier_label(cover.tier())));
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::ClassificationParity,
        leaves: leaves_carried,
        evidence: Evidence {
            residual: Some("R3-split".to_string()),
            predicate: Some("cover_complete".to_string()),
            causes,
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The incident-leaf indicator `I(F)` of a fragment on `leaf`: the single bit
/// of the leaf whose boundary it lies on.
fn incidence_bits(leaves: usize, leaf: usize) -> Vec<bool> {
    (0..leaves).map(|index| index == leaf).collect()
}

#[cfg(test)]
// H-1 bans unwrap/expect/panic on paths reachable from untrusted geometry.
// These tests assert on hand-built box fixtures; the unwraps cannot fire.
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::boolean::contact::nary_contact;
    use crate::boolean::nary::{
        CarrierClass, CellSegment, CellSegmentSource, CellSide, ExhaustivenessTier, LeafBoundary,
        LeafSolid, RegularChart, RegularLeaf,
    };
    use truck_epistemics::realize::CauseInfo;

    fn box_boundary(lo: [f64; 3], hi: [f64; 3]) -> LeafBoundary {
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
        LeafBoundary::from_parts(
            corners.to_vec(),
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .expect("the synthetic box is closed and oriented")
    }

    fn box_leaf(leaf: usize, lo: [f64; 3], hi: [f64; 3]) -> LeafSolid {
        LeafSolid::from_boundary(leaf as u64, box_boundary(lo, hi))
    }

    fn cover_with(regular: Vec<RegularLeaf>) -> Contacts {
        Contacts::from_parts(
            Vec::new(),
            IntersectionCover::from_parts(
                regular,
                Vec::new(),
                Vec::new(),
                ExhaustivenessTier::Complete,
            ),
        )
    }

    /// The six regular-chart certificates of the unit box, indexed by face.
    fn box_charts() -> Vec<RegularChart> {
        let leaves = vec![box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])];
        let base = nary_contact(&leaves).expect("the analytic box certifies at R2");
        (0..6)
            .map(|face| {
                base.cover()
                    .regular()
                    .iter()
                    .find(|cell| cell.face() == face)
                    .map(|cell| cell.chart().clone())
                    .expect("every authored box face certifies")
            })
            .collect()
    }

    /// The six whole-face cells of one closed box, with authored ids and
    /// coordinates. Every authored 1-cell is used once in each direction by the
    /// box's own faces.
    fn authored_box_cells(
        leaf_index: usize,
        lo: [f64; 3],
        hi: [f64; 3],
        charts: &[RegularChart],
    ) -> Vec<RegularLeaf> {
        let leaf = box_leaf(leaf_index, lo, hi);
        let boundary = leaf.boundary();
        boundary
            .faces()
            .iter()
            .enumerate()
            .map(|(face, authored)| {
                let loop_ = authored.loop_();
                let ids = loop_
                    .iter()
                    .map(|&vertex| vertex as u64)
                    .collect::<Vec<_>>();
                let vertices = loop_
                    .iter()
                    .map(|&vertex| boundary.vertices()[vertex])
                    .collect::<Vec<_>>();
                let loops = vec![(0..ids.len()).collect::<Vec<usize>>()];
                let segments = (0..ids.len())
                    .map(|step| {
                        CellSegment::new(
                            ids[step],
                            ids[(step + 1) % ids.len()],
                            CellSegmentSource::FaceBoundary,
                        )
                    })
                    .collect::<Vec<_>>();
                RegularLeaf::certified_with_cell(
                    leaf_index,
                    face as u32,
                    0,
                    vertices,
                    loops,
                    ids,
                    charts[face].clone(),
                    CellSide::Minus,
                    segments,
                )
                .expect("the authored face is a structurally audited cell")
            })
            .collect()
    }

    #[test]
    fn r3_refuses_a_foreign_identity_naming_the_face() {
        let leaves = vec![box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])];
        let base = nary_contact(&leaves).expect("the analytic box certifies at R2");
        let cell = base
            .cover()
            .regular()
            .iter()
            .find(|cell| cell.face() == 0 && cell.ids().contains(&0))
            .expect("face 0 names authored vertex 0")
            .clone();
        let position = cell
            .ids()
            .iter()
            .position(|id| *id == 0)
            .expect("the cell names vertex 0");
        let mut vertices = cell.vertices().to_vec();
        vertices[position] = [7.0, 8.0, 9.0];
        let tampered = RegularLeaf::certified_with_cell(
            cell.leaf(),
            cell.face(),
            cell.param(),
            vertices,
            cell.loops().to_vec(),
            cell.ids().to_vec(),
            cell.chart().clone(),
            cell.side(),
            cell.segments().to_vec(),
        )
        .expect("the tampered cell is still structurally audited");
        let contacts = cover_with(vec![tampered]);
        let cause = nary_split(&leaves, &contacts).expect_err("a foreign id refuses at R3");
        assert_eq!(cause.kind(), RefusalKind::ClassificationParity);
        let rendered = cause.evidence().causes.join("\n");
        assert!(rendered.contains("foreign_ids count="), "{rendered}");
        assert!(rendered.contains("(leaf=0,face=0,id=0)"), "{rendered}");
    }

    #[test]
    fn r3_refuses_an_unpaired_cell_naming_the_cell() {
        let leaves = vec![box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])];
        let base = nary_contact(&leaves).expect("the analytic box certifies at R2");
        let cell = base
            .cover()
            .regular()
            .iter()
            .find(|cell| cell.face() == 0)
            .expect("face 0 certifies")
            .clone();
        let contacts = cover_with(vec![cell]);
        let cause = nary_split(&leaves, &contacts).expect_err("an unpaired cell refuses at R3");
        assert_eq!(cause.kind(), RefusalKind::ClassificationParity);
        let rendered = cause.evidence().causes.join("\n");
        assert!(rendered.contains("unpaired_cells count="), "{rendered}");
        assert!(rendered.contains("(leaf=0,a=0,b=1,uses=1)"), "{rendered}");
    }

    #[test]
    fn r3_accepts_a_plane_cut_box_with_every_cell_used_twice() {
        // G-2D's plane-cut-box fixture: the unit box is cut by the x = 0.5 face
        // of a second box. Each closed leaf's authored faces pair exactly.
        let charts = box_charts();
        let mut regular = authored_box_cells(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], &charts);
        regular.extend(authored_box_cells(
            1,
            [0.5, -10.0, -10.0],
            [10.0, 10.0, 10.0],
            &charts,
        ));
        let leaves = vec![
            box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
            box_leaf(1, [0.5, -10.0, -10.0], [10.0, 10.0, 10.0]),
        ];
        let contacts = cover_with(regular);
        let fragments = nary_split(&leaves, &contacts).expect("a paired plane-cut box splits");
        assert_eq!(fragments.len(), 12);
        assert!(check_r3_identities(&leaves, fragments.fragments()).is_ok());
    }

    #[test]
    fn r3_carries_unified_crossing_set_past_128_and_keeps_contacts_separate() {
        use crate::boolean::nary::LeafSet;
        let charts = box_charts();
        let mut regular = authored_box_cells(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], &charts);
        let cell0 = regular[0].clone();
        let mut segments = cell0.segments().to_vec();
        let first = segments[0].clone();
        let far_crossings: LeafSet = [1, 140, 266].into_iter().collect();
        let contacts: LeafSet = [140].into_iter().collect();
        segments[0] = CellSegment::with_crossings(
            first.from(),
            first.to(),
            CellSegmentSource::Trace,
            far_crossings,
        )
        .with_contacts(contacts);
        regular[0] = RegularLeaf::certified_with_cell(
            cell0.leaf(),
            cell0.face(),
            cell0.param(),
            cell0.vertices().to_vec(),
            cell0.loops().to_vec(),
            cell0.ids().to_vec(),
            cell0.chart().clone(),
            cell0.side(),
            segments,
        )
        .expect("rebuilt cell is valid");

        let leaves = vec![box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])];
        let contacts = cover_with(regular);
        let fragments = nary_split(&leaves, &contacts).expect("splits cleanly");
        let geom0 = fragments.fragments()[0].geometry().expect("has geometry");
        let cs = geom0.crossing_set(0).expect("edge 0 has crossing set");
        assert_eq!(cs.iter().collect::<Vec<_>>(), vec![1, 266]);
        assert_eq!(
            geom0.edge_contacts()[0].iter().collect::<Vec<_>>(),
            vec![140]
        );
    }
}
