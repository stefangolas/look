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

use truck_base::cgmath64::Vector4;
use truck_geometry::prelude::{NurbsSurface, ParametricSurface};

use super::float_cover::{face_trim, in_trim_polygon, point_segment_gap_uv, FaceArc};
use super::nary::{FaceRef, LeafSolid};

/// The amended S9a coincidence band (mm): points this close are one point.
pub(super) const COINCIDENCE_BAND: f64 = 1.0e-6;

/// Upper edges of the G2 residual bins (mm); a sixth bin holds the rest.
pub(super) const G2_EDGES: [f64; 5] = [1.0e-12, 1.0e-9, 1.0e-6, 1.0e-3, 1.0e-1];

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
                .map(|((a, b), count)| format!("{}-{}:{count}", KIND_NAMES[*a], KIND_NAMES[*b]))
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

/// Where one uv sits against one trim polygon: 0 inside, 1 on the boundary
/// (within 1e-9 in uv of a segment), 2 outside.
pub(super) fn trim_membership(uv: [f64; 2], polygon: &[[f64; 2]]) -> usize {
    let count = polygon.len();
    if (0..count).any(|index| {
        point_segment_gap_uv(uv, polygon[index], polygon[(index + 1) % count]) <= 1.0e-9
    }) {
        1
    } else if in_trim_polygon(uv, polygon) {
        0
    } else {
        2
    }
}

/// Runs G1-G4 over the final arcs. `examples` prints the first few
/// offenders of each invariant.
pub(super) fn geometric_census(
    leaves: &[LeafSolid],
    surfaces: &BTreeMap<(usize, u32), NurbsSurface<Vector4>>,
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> GeometricCounts {
    let mut counts = GeometricCounts::default();
    // Per id: every canonical copy (deduplicated by bits) and one
    // representative point.
    let mut copies: BTreeMap<u64, Vec<[f64; 3]>> = BTreeMap::new();
    let mut trims: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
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
        let trim = trims
            .entry(*face)
            .or_insert_with(|| {
                leaves
                    .get(face.0)
                    .and_then(|leaf| face_trim(leaf, FaceRef::new(face.0, face.1)))
                    .map(|trim| trim.polygon)
            })
            .clone();
        let surface = surfaces.get(face);
        for arc in arcs {
            for ((id, uv), canonical) in arc.ids.iter().zip(&arc.points).zip(&arc.canonical) {
                let list = copies.entry(*id).or_default();
                if !list.iter().any(|point| {
                    point[0].to_bits() == canonical[0].to_bits()
                        && point[1].to_bits() == canonical[1].to_bits()
                        && point[2].to_bits() == canonical[2].to_bits()
                }) {
                    list.push(*canonical);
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
                        counts.g2_bins[bin] += 1;
                        if bin >= 3 {
                            counts.g2_over_by_kind[id_kind(*id)] += 1;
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
                        counts.g3[class] += 1;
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
            KIND_NAMES[id_kind(*id)]
        );
    }
    counts.ids = copies.len();
    // G1: the span of one id's copies.
    for (id, list) in &copies {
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
    // G4: distinct ids within the band, by a uniform grid of 10x the band
    // (so the reported minimum gap also covers near misses).
    let cell = 10.0 * COINCIDENCE_BAND;
    let key = |point: [f64; 3]| -> Option<[i64; 3]> {
        let scaled = [point[0] / cell, point[1] / cell, point[2] / cell];
        scaled
            .iter()
            .all(|value| value.is_finite() && value.abs() < 9.0e15)
            .then(|| {
                [
                    scaled[0].floor() as i64,
                    scaled[1].floor() as i64,
                    scaled[2].floor() as i64,
                ]
            })
    };
    let mut grid: BTreeMap<[i64; 3], Vec<(u64, [f64; 3])>> = BTreeMap::new();
    for (id, list) in &copies {
        let Some(point) = list.first().copied() else {
            continue;
        };
        if let Some(cell_key) = key(point) {
            grid.entry(cell_key).or_default().push((*id, point));
        }
    }
    let mut seen: BTreeSet<(u64, u64)> = BTreeSet::new();
    for (cell_key, members) in &grid {
        for (id, point) in members {
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let neighbour = [cell_key[0] + dx, cell_key[1] + dy, cell_key[2] + dz];
                        let Some(others) = grid.get(&neighbour) else {
                            continue;
                        };
                        for (other, other_point) in others {
                            if other <= id || !seen.insert((*id, *other)) {
                                continue;
                            }
                            let gap = distance(*point, *other_point);
                            if gap <= cell {
                                counts.g4_min_gap =
                                    Some(counts.g4_min_gap.map_or(gap, |best| best.min(gap)));
                            }
                            if gap <= COINCIDENCE_BAND {
                                counts.g4_near_pairs += 1;
                                let kinds = (id_kind(*id), id_kind(*other));
                                let kinds = (kinds.0.min(kinds.1), kinds.0.max(kinds.1));
                                *counts.g4_by_kind.entry(kinds).or_default() += 1;
                                // Spike pairs are reported in the counts only:
                                // the examples show the undecided ones.
                                if examples && printed[3] < 8 && kinds.1 != 2 {
                                    printed[3] += 1;
                                    eprintln!(
                                        "INVARIANT_G4 ids={id:#x},{other:#x} kinds={}-{} gap={gap:.3e} at={point:?}",
                                        KIND_NAMES[kinds.0],
                                        KIND_NAMES[kinds.1]
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    counts
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test fixtures: a failed expectation is the test failure"
)]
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
        assert_eq!(clean.g3[3], 2);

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
