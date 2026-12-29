#![deny(clippy::unwrap_used)]

//! Geometric identity invariants G1-G4 over the cover's final arcs, at the
//! R3 -> R4 handoff (`docs/IDENTITY_AUTHORITY_PROPOSITION.md` §6, §9).
//!
//! K1-K3 (`identity_table::check_invariants`) check the id bookkeeping. These
//! check the geometry the ids claim, so a rule that silently drops, splits or
//! misplaces an identity shows as a nonzero count instead of as a wrong solid
//! three stages later:
//!
//! * G1 one point: every copy of one id names (to the coincidence band) one
//!   model point;
//! * G2 realization: every placed copy's exact surface image is its own
//!   canonical point, binned by residual;
//! * G3 membership: every placed copy lies inside its face's authored trim or
//!   on it (by an explicit boundary test, never the polygon test alone);
//! * G4 separation: two distinct ids never sit within the coincidence band of
//!   each other (an undecided coincidence).
//!
//! Decides nothing. Every bin is predefined, including the unevaluable ones.

use std::collections::{BTreeMap, BTreeSet};

use truck_geometry::prelude::ParametricSurface;

use super::fast_surface::SharedSurface;

use super::float_cover::{face_trim, trim_side, FaceArc, TrimSide};
use super::nary::{FaceRef, LeafSolid};

/// The amended S9a coincidence band (mm): points this close are one point.
pub(super) const COINCIDENCE_BAND: f64 = 1.0e-6;

/// Upper edges of the G2 residual bins (mm); a sixth bin holds the rest.
pub(super) const G2_EDGES: [f64; 5] = [1.0e-12, 1.0e-9, 1.0e-6, 1.0e-3, 1.0e-1];

type SegmentCopyMap = BTreeMap<(u64, u64), Vec<((usize, u32), [f64; 3], f64)>>;
type WorstSegmentList<'a> = Vec<(f64, &'a str, (usize, u32), u64, u64)>;

fn kind_name(kind: usize) -> &'static str {
    KIND_NAMES.get(kind).copied().unwrap_or("other")
}

/// The G1-G4 counts of one cover.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct GeometricCounts {
    /// Distinct ids seen.
    pub(super) ids: usize,
    /// G1: ids whose copies span more than the coincidence band.
    pub(super) g1_spread_over: usize,
    /// G1: the largest span (mm).
    pub(super) g1_spread_max: f64,
    /// G2: placed copies per residual bin (`G2_EDGES`, then above).
    pub(super) g2_bins: [usize; 6],
    /// G2: placed copies with no surface or a non-finite image.
    pub(super) g2_unevaluated: usize,
    /// G2: placed copies per id kind (`KIND_NAMES`) beyond 1e-6 mm.
    pub(super) g2_over_by_kind: [usize; 5],
    /// G3: copies inside the trim, on its boundary, outside, or on a face
    /// with no authored trim.
    pub(super) g3: [usize; 4],
    /// G4: pairs of distinct ids within the coincidence band.
    pub(super) g4_near_pairs: usize,
    /// G4: the same pairs by kind pair (`KIND_NAMES`, lower kind first).
    pub(super) g4_by_kind: BTreeMap<(usize, usize), usize>,
    /// G4: the smallest gap between two distinct ids (mm), when any pair is
    /// within 10x the band.
    pub(super) g4_min_gap: Option<f64>,
}

impl GeometricCounts {
    /// The census line.
    pub(super) fn line(&self) -> String {
        format!(
            "G1_ids={} G1_spread_over_band={} G1_spread_max={:.3e} \
             G2_residual[<=1e-12,<=1e-9,<=1e-6,<=1e-3,<=1e-1,>1e-1]={:?} G2_unevaluated={} \
             G2_over_1e-6_by_kind[seed,arc,spike,triple,other]={:?} \
             G3[inside,boundary,outside,no_trim]={:?} G4_near_pairs={} G4_by_kind={} \
             G4_min_gap={}",
            self.ids,
            self.g1_spread_over,
            self.g1_spread_max,
            self.g2_bins,
            self.g2_unevaluated,
            self.g2_over_by_kind,
            self.g3,
            self.g4_near_pairs,
            self.g4_by_kind
                .iter()
                .map(|((a, b), count)| format!("{}-{}:{count}", kind_name(*a), kind_name(*b)))
                .collect::<Vec<_>>()
                .join(","),
            self.g4_min_gap
                .map_or_else(|| "none".to_string(), |gap| format!("{gap:.3e}"))
        )
    }
}

/// The kind of one id, for binning: 0 seed class, 1 traced arc point,
/// 2 spike tip (arc ordinals from 0x00d0_0000, which only split a border),
/// 3 triple point, 4 other (authored, local, fallback).
pub(super) fn id_kind(id: u64) -> usize {
    use super::nassemble::{SHARED_ARC_BASE, SHARED_ID_BASE};
    if (SHARED_ID_BASE..SHARED_ARC_BASE).contains(&id) {
        0
    } else if id >> 60 == 0x5 {
        if (id >> 24) & 0x00ff_ffff >= 0x00d0_0000 {
            2
        } else {
            1
        }
    } else if id >> 60 == 0x6 {
        3
    } else {
        4
    }
}

/// The kind names, aligned with [`id_kind`].
pub(super) const KIND_NAMES: [&str; 5] = ["seed", "arc", "spike", "triple", "other"];

fn distance(left: [f64; 3], right: [f64; 3]) -> f64 {
    (left[0] - right[0])
        .hypot(left[1] - right[1])
        .hypot(left[2] - right[2])
}

/// Records the counts as witness events (they reach every sweep record).
/// Spike tips are counted apart: a tip is an artificial border split.
pub(super) fn record_witness(counts: &GeometricCounts) {
    use super::witness::event_by;
    event_by(
        "identity",
        "g1_spread_over_band",
        counts.g1_spread_over as u64,
    ); // @witness(identity.g1_spread_over_band)
    let over_band: usize = counts.g2_bins[3..].iter().sum();
    event_by("identity", "g2_over_band", over_band as u64); // @witness(identity.g2_over_band)
    event_by("identity", "g2_over_tau", counts.g2_bins[5] as u64); // @witness(identity.g2_over_tau)
    event_by(
        "identity",
        "g2_over_band_seed",
        counts.g2_over_by_kind[0] as u64,
    ); // @witness(identity.g2_over_band_seed)
    event_by(
        "identity",
        "g2_over_band_triple",
        counts.g2_over_by_kind[3] as u64,
    ); // @witness(identity.g2_over_band_triple)
    event_by("identity", "g2_unevaluated", counts.g2_unevaluated as u64); // @witness(identity.g2_unevaluated)
    event_by("identity", "g3_outside_trim", counts.g3[2] as u64); // @witness(identity.g3_outside_trim)
    let spike_pairs: usize = counts
        .g4_by_kind
        .iter()
        .filter(|((a, b), _)| *a == 2 || *b == 2)
        .map(|(_, count)| *count)
        .sum();
    event_by(
        "identity",
        "g4_undecided_pairs",
        (counts.g4_near_pairs - spike_pairs) as u64,
    ); // @witness(identity.g4_undecided_pairs)
    event_by("identity", "g4_spike_pairs", spike_pairs as u64); // @witness(identity.g4_spike_pairs)
}

/// Where one uv sits against one trim polygon: 0 inside, 1 on the boundary,
/// 2 outside (the shared [`trim_side`] primitive).
pub(super) fn trim_membership(uv: [f64; 2], polygon: &[[f64; 2]]) -> usize {
    match trim_side(uv, polygon) {
        TrimSide::Inside => 0,
        TrimSide::Boundary => 1,
        TrimSide::Outside => 2,
    }
}

/// Runs G1-G4 over the final arcs. `examples` prints the first few
/// offenders of each invariant.
pub(super) fn geometric_census(
    leaves: &[LeafSolid],
    surfaces: &BTreeMap<(usize, u32), SharedSurface>,
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> GeometricCounts {
    enum CopySlot {
        One([f64; 3]),
        Many(Vec<[f64; 3]>),
    }
    #[inline]
    fn same_bits(a: [f64; 3], b: [f64; 3]) -> bool {
        a[0].to_bits() == b[0].to_bits()
            && a[1].to_bits() == b[1].to_bits()
            && a[2].to_bits() == b[2].to_bits()
    }
    let mut counts = GeometricCounts::default();
    // Per id: every canonical copy (deduplicated by bits) and one
    // representative point. Most ids have one unique point, avoiding per-id Vecs.
    let mut copies: rustc_hash::FxHashMap<u64, CopySlot> = rustc_hash::FxHashMap::default();
    let mut printed = [0usize; 4];
    type Worst = (
        f64,
        (usize, u32),
        u64,
        [f64; 2],
        Option<(usize, (usize, u32))>,
    );
    let mut g2_worst: Vec<Worst> = Vec::new();
    for (face, arcs) in out {
        let trim: Option<Vec<[f64; 2]>> = leaves
            .get(face.0)
            .and_then(|leaf| face_trim(leaf, FaceRef::new(face.0, face.1)))
            .map(|trim| trim.polygon);
        let surface = surfaces.get(face);
        for arc in arcs {
            for ((id, uv), canonical) in arc.ids.iter().zip(&arc.points).zip(&arc.canonical) {
                match copies.entry(*id) {
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        slot.insert(CopySlot::One(*canonical));
                    }
                    std::collections::hash_map::Entry::Occupied(mut slot) => match slot.get_mut() {
                        CopySlot::One(first) => {
                            if !same_bits(*first, *canonical) {
                                let prev = *first;
                                *slot.get_mut() = CopySlot::Many(vec![prev, *canonical]);
                            }
                        }
                        CopySlot::Many(list) => {
                            if !list.iter().any(|point| same_bits(*point, *canonical)) {
                                list.push(*canonical);
                            }
                        }
                    },
                }
                // G2: the exact image of this copy against its own canonical.
                let residual = surface.and_then(|surface| {
                    if !uv[0].is_finite() || !uv[1].is_finite() {
                        return None;
                    }
                    let image = surface.subs(uv[0], uv[1]);
                    let residual = distance([image.x, image.y, image.z], *canonical);
                    residual.is_finite().then_some(residual)
                });
                match residual {
                    Some(residual) => {
                        let bin = G2_EDGES
                            .iter()
                            .position(|edge| residual <= *edge)
                            .unwrap_or(G2_EDGES.len());
                        if let Some(slot) = counts.g2_bins.get_mut(bin) {
                            *slot += 1;
                        }
                        if bin >= 3 {
                            if let Some(slot) = counts.g2_over_by_kind.get_mut(id_kind(*id)) {
                                *slot += 1;
                            }
                            if examples {
                                g2_worst.push((residual, *face, *id, *uv, arc.origin));
                            }
                        }
                    }
                    None => counts.g2_unevaluated += 1,
                }
                // G3: membership by an explicit boundary test.
                match trim.as_deref() {
                    Some(polygon) if polygon.len() >= 3 => {
                        let class = trim_membership(*uv, polygon);
                        if let Some(slot) = counts.g3.get_mut(class) {
                            *slot += 1;
                        }
                        if examples && class == 2 && printed[2] < 8 {
                            printed[2] += 1;
                            eprintln!(
                                "INVARIANT_G3 face={face:?} id={id:#x} uv={uv:?} origin={:?}",
                                arc.origin
                            );
                        }
                    }
                    _ => counts.g3[3] += 1,
                }
            }
        }
    }
    // The largest realization residuals first.
    g2_worst.sort_by(|left, right| right.0.total_cmp(&left.0));
    for (residual, face, id, uv, origin) in g2_worst.iter().take(8) {
        eprintln!(
            "INVARIANT_G2 face={face:?} id={id:#x} kind={} uv={uv:?} residual={residual:.3e} origin={origin:?}",
            kind_name(id_kind(*id))
        );
    }
    counts.ids = copies.len();
    // G1: the span of one id's copies (only needed when an id has >1 distinct point).
    let mut reps: Vec<(u64, [f64; 3])> = Vec::with_capacity(copies.len());
    for (&id, slot) in &copies {
        match slot {
            CopySlot::One(point) => {
                reps.push((id, *point));
            }
            CopySlot::Many(list) => {
                if let Some(&first) = list.first() {
                    reps.push((id, first));
                }
                let mut span = 0.0f64;
                for (index, left) in list.iter().enumerate() {
                    for right in list.iter().skip(index + 1) {
                        span = span.max(distance(*left, *right));
                    }
                }
                counts.g1_spread_max = counts.g1_spread_max.max(span);
                if span > COINCIDENCE_BAND {
                    counts.g1_spread_over += 1;
                    if examples && printed[0] < 8 {
                        printed[0] += 1;
                        eprintln!(
                            "INVARIANT_G1 id={id:#x} copies={} span={span:.3e}",
                            list.len()
                        );
                    }
                }
            }
        }
    }
    // G4: distinct ids within 10x the band, via tilted-axis 1D sort-and-sweep.
    // Cauchy-Schwarz guarantees |p.d - q.d| <= ||p - q|| for unit d.
    let cell = 10.0 * COINCIDENCE_BAND;
    const SWEEP_DIR: [f64; 3] = [0.8023039618207144, 0.4958511160448078, 0.3323251789861733];
    let sweep_tol = cell * (1.0 + 1.0e-9) + 1.0e-15;
    let mut swept: Vec<(f64, u64, [f64; 3])> = reps
        .into_iter()
        .filter(|&(_, p)| {
            p.iter()
                .all(|value| value.is_finite() && (value / cell).abs() < 9.0e15)
        })
        .map(|(id, p)| {
            (
                p[0] * SWEEP_DIR[0] + p[1] * SWEEP_DIR[1] + p[2] * SWEEP_DIR[2],
                id,
                p,
            )
        })
        .collect();
    swept.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (i, &(ti, id_i, p)) in swept.iter().enumerate() {
        let limit = ti + sweep_tol;
        let Some(rest) = swept.get(i + 1..) else {
            continue;
        };
        for &(tj, id_j, q) in rest {
            if tj > limit {
                break;
            }
            if (p[0] - q[0]).abs() > cell
                || (p[1] - q[1]).abs() > cell
                || (p[2] - q[2]).abs() > cell
            {
                continue;
            }
            let gap = distance(p, q);
            if gap <= cell {
                counts.g4_min_gap = Some(counts.g4_min_gap.map_or(gap, |best| best.min(gap)));
            }
            if gap <= COINCIDENCE_BAND {
                counts.g4_near_pairs += 1;
                let (id, other) = if id_i < id_j {
                    (id_i, id_j)
                } else {
                    (id_j, id_i)
                };
                let kinds = (id_kind(id), id_kind(other));
                let kinds = (kinds.0.min(kinds.1), kinds.0.max(kinds.1));
                *counts.g4_by_kind.entry(kinds).or_default() += 1;
                if examples && printed[3] < 8 && kinds.1 != 2 {
                    printed[3] += 1;
                    eprintln!(
                        "INVARIANT_G4 ids={id:#x},{other:#x} kinds={}-{} gap={gap:.3e} at={p:?}",
                        kind_name(kinds.0),
                        kind_name(kinds.1)
                    );
                }
            }
        }
    }
    counts
}

/// The G5 segment counts of one cover.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SegmentCounts {
    /// Segments checked (consecutive id pairs of every placed arc copy,
    /// spike stubs excluded).
    pub(super) segments: usize,
    /// G5-edge: segments with both ends on one authored edge curve E.
    pub(super) edge_segments: usize,
    /// G5-edge: of those, the ones whose chart midpoint image is off E by
    /// more than twice E's own sag over the segment plus the identity band
    /// (the copy is not E: a bowing chart chord, a wrong side).
    pub(super) edge_over: usize,
    /// G5-edge: the largest excess (mm).
    pub(super) edge_max: f64,
    /// G5-pair: id pairs carried by two or more copies.
    pub(super) pairs: usize,
    /// G5-pair: pairs whose copies' midpoint images disagree by more than the
    /// band plus twice the closest copy's own sag (one segment, two curves).
    pub(super) pair_over: usize,
    /// G5-pair: the largest excess (mm).
    pub(super) pair_max: f64,
}

impl SegmentCounts {
    pub(super) fn line(&self) -> String {
        format!(
            "G5_segments={} G5_edge_segments={} G5_edge_over={} G5_edge_max={:.3e} \
             G5_pairs={} G5_pair_over={} G5_pair_max={:.3e}",
            self.segments,
            self.edge_segments,
            self.edge_over,
            self.edge_max,
            self.pairs,
            self.pair_over,
            self.pair_max
        )
    }
}

/// G5 segment realization (decides nothing): a point invariant (G1-G4) cannot
/// see a SEGMENT drawn as the wrong curve. Two failure shapes, both seen as
/// R6 refusals after the fact (gridshell capcut_bare 2026-11-23):
/// * a straight segment of a non-affine chart is not the 3D line between its
///   ends (a cutter line imprinted on a curved-sided cap bowed 1.2 mm and met
///   the inner rim at an unnamed vertex) -> G5-edge;
/// * one id pair drawn as different curves on different faces, or a point on
///   the curve carried by one face's copy only -> G5-pair.
pub(super) fn segment_census(
    incidence: &super::incidence::Incidence,
    leaves: &[LeafSolid],
    surfaces: &BTreeMap<(usize, u32), SharedSurface>,
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> SegmentCounts {
    let mut counts = SegmentCounts::default();
    let extent = super::support_audit::model_extent(leaves).max(1.0);
    let cell = extent / 128.0;
    let key_of = |p: [f64; 3]| {
        (
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        )
    };
    // Edge curves bucketed by samples no farther apart than one cell.
    let curves: Vec<&super::incidence::EdgeCurve> = incidence.edge_curves().collect();
    let mut grid: BTreeMap<(i64, i64, i64), Vec<usize>> = BTreeMap::new();
    for (index, curve) in curves.iter().enumerate() {
        let coarse: Vec<[f64; 3]> = (0..=8).map(|k| curve.eval(k as f64 / 8.0)).collect();
        let length: f64 = coarse
            .windows(2)
            .filter_map(|w| match *w {
                [a, b] => Some(distance(a, b)),
                _ => None,
            })
            .sum();
        let n = ((length / cell).ceil() as usize * 2).clamp(8, 512);
        let mut keys: BTreeSet<(i64, i64, i64)> = BTreeSet::new();
        for k in 0..=n {
            keys.insert(key_of(curve.eval(k as f64 / n as f64)));
        }
        for key in keys {
            grid.entry(key).or_default().push(index);
        }
    }
    let near = |p: [f64; 3]| -> BTreeSet<usize> {
        let (x, y, z) = key_of(p);
        let mut found = BTreeSet::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&(x + dx, y + dy, z + dz)) {
                        found.extend(list.iter().copied());
                    }
                }
            }
        }
        found
    };
    let scale_of = |a: [f64; 3], b: [f64; 3]| {
        1.0 + a.iter().chain(b.iter()).fold(0.0f64, |m, x| m.max(x.abs()))
    };
    // id pair -> (face, midpoint image, own sag)
    let mut copies: SegmentCopyMap = BTreeMap::new();
    let mut worst: WorstSegmentList<'_> = Vec::new();
    for (face, arcs) in out {
        let Some(surface) = surfaces
            .get(face)
            .or_else(|| incidence.region(*face).map(|region| region.surface()))
        else {
            continue;
        };
        for arc in arcs {
            for ((id_pair, canon_pair), uv_pair) in arc
                .ids
                .windows(2)
                .zip(arc.canonical.windows(2))
                .zip(arc.points.windows(2))
            {
                let (&[ia, ib], &[a, b], &[ua, ub]) = (id_pair, canon_pair, uv_pair) else {
                    continue;
                };
                if ia == ib || id_kind(ia) == 2 || id_kind(ib) == 2 {
                    continue;
                }
                if !(ua.iter().chain(ub.iter()).all(|x| x.is_finite())) {
                    continue;
                }
                counts.segments += 1;
                let image = surface.subs(0.5 * (ua[0] + ub[0]), 0.5 * (ua[1] + ub[1]));
                let m = [image.x, image.y, image.z];
                let chord_mid = [
                    0.5 * (a[0] + b[0]),
                    0.5 * (a[1] + b[1]),
                    0.5 * (a[2] + b[2]),
                ];
                let band = COINCIDENCE_BAND * scale_of(a, b);
                copies.entry((ia.min(ib), ia.max(ib))).or_default().push((
                    *face,
                    m,
                    distance(m, chord_mid),
                ));
                // G5-edge
                let mut on_edge = false;
                let mut excess = 0.0f64;
                let mut detail = String::new();
                for index in near(a) {
                    let Some(curve) = curves.get(index).copied() else {
                        continue;
                    };
                    let pa = curve.project(a);
                    if pa.gap > band {
                        continue;
                    }
                    let pb = curve.project(b);
                    if pb.gap > band || (pa.t - pb.t).abs() <= 1.0e-12 {
                        continue;
                    }
                    on_edge = true;
                    let sag = distance(curve.eval(0.5 * (pa.t + pb.t)), chord_mid);
                    let off = curve.project(m).gap;
                    if off - 2.0 * sag - band > excess {
                        excess = off - 2.0 * sag - band;
                        if examples {
                            detail = format!(
                                "edge={:?} straight={} t=[{:.6},{:.6}] a={a:?} b={b:?} uv=[{ua:?},{ub:?}] mid_img={m:?} off={off:.3e} sag={sag:.3e}",
                                curve.key(),
                                curve.is_straight(),
                                pa.t,
                                pb.t
                            );
                        }
                    }
                }
                if on_edge {
                    counts.edge_segments += 1;
                    if excess > 0.0 {
                        counts.edge_over += 1;
                        counts.edge_max = counts.edge_max.max(excess);
                        if examples {
                            worst.push((excess, "edge", *face, ia, ib));
                            eprintln!("G5DETAIL face={face:?} ids={ia:#x}-{ib:#x} {detail}");
                        }
                    }
                }
            }
        }
    }
    for ((ia, ib), list) in &copies {
        if list.len() < 2 {
            continue;
        }
        counts.pairs += 1;
        let own = list.iter().map(|c| c.2).fold(f64::INFINITY, f64::min);
        let mut spread = 0.0f64;
        for (x, first) in list.iter().enumerate() {
            if let Some(rest) = list.get(x + 1..) {
                for second in rest {
                    spread = spread.max(distance(first.1, second.1));
                }
            }
        }
        let Some(head) = list.first() else {
            continue;
        };
        let band = COINCIDENCE_BAND * scale_of(head.1, head.1);
        let excess = spread - 2.0 * own - band;
        if excess > 0.0 {
            counts.pair_over += 1;
            counts.pair_max = counts.pair_max.max(excess);
            if examples {
                worst.push((excess, "pair", head.0, *ia, *ib));
            }
        }
    }
    if examples {
        worst.sort_by(|x, y| y.0.total_cmp(&x.0));
        for (excess, kind, face, ia, ib) in worst.iter().take(12) {
            eprintln!("G5 {kind} face={face:?} ids={ia:#x}-{ib:#x} excess={excess:.3e}");
        }
    }
    counts
}

/// Records the G5 counts as witness events.
pub(super) fn record_segment_witness(counts: &SegmentCounts) {
    use super::witness::event_by;
    event_by("identity", "g5_edge_over", counts.edge_over as u64); // @witness(identity.g5_edge_over)
    event_by("identity", "g5_pair_over", counts.pair_over as u64); // @witness(identity.g5_pair_over)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc(ids: &[u64], points: &[[f64; 2]], canonical: &[[f64; 3]]) -> FaceArc {
        FaceArc {
            points: points.to_vec(),
            ids: ids.to_vec(),
            canonical: canonical.to_vec(),
            partner: None,
            origin: None,
            also: Vec::new(),
        }
    }

    /// Each invariant counts exactly the defect it names, and nothing on a
    /// clean input: one id at two points (G1), two ids at one point (G4).
    /// Faces without surfaces or trims land in the unevaluable bins.
    #[test]
    fn each_invariant_counts_its_own_defect() {
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        out.insert(
            (0, 0),
            vec![arc(
                &[1, 2],
                &[[0.0, 0.0], [1.0, 0.0]],
                &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            )],
        );
        let surfaces = BTreeMap::new();
        let clean = geometric_census(&[], &surfaces, &out, false);
        assert_eq!(clean.ids, 2);
        assert_eq!(clean.g1_spread_over, 0);
        assert_eq!(clean.g4_near_pairs, 0);
        assert_eq!(clean.g2_unevaluated, 2);
        assert_eq!(clean.g3.get(3).copied(), Some(2));

        // Id 2 copied 1e-3 away on another face: G1.
        out.insert(
            (0, 1),
            vec![arc(&[2], &[[0.5, 0.5]], &[[1.0, 1.0e-3, 0.0]])],
        );
        let split = geometric_census(&[], &surfaces, &out, false);
        assert_eq!(split.g1_spread_over, 1);
        assert!((split.g1_spread_max - 1.0e-3).abs() < 1.0e-12);

        // A third id 5e-7 from id 1: G4 (an undecided coincidence).
        out.insert(
            (0, 2),
            vec![arc(&[3], &[[0.5, 0.5]], &[[5.0e-7, 0.0, 0.0]])],
        );
        let near = geometric_census(&[], &surfaces, &out, false);
        assert_eq!(near.g4_near_pairs, 1);
        assert!(near
            .g4_min_gap
            .is_some_and(|gap| (gap - 5.0e-7).abs() < 1.0e-15));
    }

    /// Ids are binned by the namespaces their producers mint them in.
    #[test]
    fn ids_bin_by_their_producer_namespace() {
        use crate::boolean::nassemble::{shared_arc_identity, SHARED_ID_BASE};
        assert_eq!(id_kind(SHARED_ID_BASE + 0x31), 0);
        assert_eq!(id_kind(shared_arc_identity(0x58b, 10)), 1);
        assert_eq!(id_kind(shared_arc_identity(0x00e8_0000 + 0x88, 0)), 2);
        assert_eq!(id_kind(shared_arc_identity(0x00d0_0000, 0)), 2);
        assert_eq!(id_kind(0x6000_0000_0000_003b), 3);
        assert_eq!(id_kind(0x2000_0900_03f0_0017), 4);
    }

    /// A point on a trim side is "boundary", never decided by the polygon
    /// test's parity; inside and outside are told apart.
    #[test]
    fn membership_reports_the_boundary_explicitly() {
        let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        assert_eq!(trim_membership([0.5, 0.5], &square), 0);
        assert_eq!(trim_membership([0.5, 0.0], &square), 1);
        assert_eq!(trim_membership([1.0, 1.0], &square), 1);
        assert_eq!(trim_membership([0.5, -1.0e-3], &square), 2);
        let triangle = [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]];
        assert_eq!(trim_membership([0.9078020417789763, 0.0], &triangle), 1);
    }
}
