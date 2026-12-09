//! Shared-curve subdivision: the one writer of the points a shared curve
//! gains after tracing.
//!
//! A curve shared by several faces (an intersection branch on its two faces,
//! a coincident run on the faces it lies on) has one ordered vertex sequence,
//! and every face copy carries it. Copies name the same points with the same
//! identities, so a curve segment is named by its two consecutive end
//! identities on whichever face it is read. A producer that finds a new
//! point of a curve (a crossing with another curve on a face, an arc end
//! lying on a curve) states it as an [`Obligation`] on that segment; [`close`]
//! inserts it into every copy that carries the segment.
//! [`arc_copies_disagree`] checks the result.

use std::collections::BTreeMap;

use super::FaceArc;

type FaceKey = (usize, u32);

/// "The segment `from`-`to` of a shared curve gains `id`."
#[derive(Clone, Debug)]
pub(super) struct Obligation {
    pub(super) from: u64,
    pub(super) to: u64,
    /// Fraction along the segment, measured from `from`.
    pub(super) t: f64,
    pub(super) id: u64,
    pub(super) model: [f64; 3],
    /// The point's parameter on faces where its producer placed it on the
    /// surface; other copies take the segment's point at `t`.
    pub(super) uv: BTreeMap<FaceKey, [f64; 2]>,
    /// The traced arc the segment belongs to, when its producer knows it:
    /// two curves can share both ends of a segment, so only copies of that
    /// arc take the point.
    pub(super) curve: Option<usize>,
    /// The point replaces the stations between `from` and `to` instead of
    /// joining them: its copies were found on different segments of the
    /// curve, so the stations between are a sampling the point resolves.
    pub(super) replaces: bool,
}

/// Inserts every obligation into every copy carrying its segment. Within one
/// segment the points go in order of `t`; a point stated on a segment that an
/// earlier obligation already split goes into the run between the segment's
/// ends that holds only points this closure inserted. Returns the number of
/// insertions.
pub(super) fn close(
    out: &mut BTreeMap<FaceKey, Vec<FaceArc>>,
    obligations: &mut [Obligation],
) -> usize {
    if obligations.is_empty() {
        return 0;
    }
    // Largest parameter first: each insertion goes right after the segment's
    // start, so descending order leaves several points of one segment in
    // order along it. Break ties deterministically by obligation id.
    obligations.sort_by(|left, right| {
        right
            .t
            .total_cmp(&left.t)
            .then_with(|| left.id.cmp(&right.id))
    });
    // Each arc visits, in the global order, only the obligations whose
    // segment names an id the arc carries at that moment; an id an
    // obligation adds brings in the later obligations that name it.
    let mut by_id: rustc_hash::FxHashMap<u64, Vec<usize>> = rustc_hash::FxHashMap::default();
    for (index, obligation) in obligations.iter().enumerate() {
        by_id.entry(obligation.from).or_default().push(index);
        by_id.entry(obligation.to).or_default().push(index);
    }
    let mut inserted = 0usize;
    for (face, arcs) in out.iter_mut() {
        for arc in arcs.iter_mut() {
            if arc.ids.len() != arc.points.len() || arc.canonical.len() != arc.points.len() {
                continue;
            }
            let ordinal = arc.origin.map(|origin| origin.0);
            let mut pending: std::collections::BTreeSet<usize> = arc
                .ids
                .iter()
                .filter_map(|id| by_id.get(id))
                .flatten()
                .copied()
                .filter(|&index| {
                    obligations[index]
                        .curve
                        .is_none_or(|curve| Some(curve) == ordinal)
                })
                .collect();
            let mut added: rustc_hash::FxHashSet<u64> = rustc_hash::FxHashSet::default();
            while let Some(current) = pending.pop_first() {
                let obligation = &obligations[current];
                let (from, to) = (obligation.from, obligation.to);
                if arc.ids.contains(&obligation.id) {
                    continue;
                }
                if obligation.replaces {
                    let ends = (0..arc.ids.len()).find_map(|i| {
                        let other = match arc.ids[i] {
                            id if id == from => to,
                            id if id == to => from,
                            _ => return None,
                        };
                        let j = (i + 2..arc.ids.len()).find(|&j| arc.ids[j] == other)?;
                        Some((i, j))
                    });
                    let Some((lo, hi)) = ends else {
                        continue;
                    };
                    let uv = obligation.uv.get(face).copied().unwrap_or_else(|| {
                        let (a, b) = (arc.points[lo], arc.points[hi]);
                        let frac = if (0.0..=1.0).contains(&obligation.t) {
                            if arc.ids[lo] == from {
                                obligation.t
                            } else {
                                1.0 - obligation.t
                            }
                        } else {
                            0.5
                        };
                        [a[0] + frac * (b[0] - a[0]), a[1] + frac * (b[1] - a[1])]
                    });
                    let replaced_pairs: Vec<(u64, u64)> =
                        arc.ids[lo..=hi].windows(2).map(|w| (w[0], w[1])).collect();
                    let lo_id = arc.ids[lo];
                    let hi_id = arc.ids[hi];
                    arc.points.splice(lo + 1..hi, [uv]);
                    arc.ids.splice(lo + 1..hi, [obligation.id]);
                    arc.canonical.splice(lo + 1..hi, [obligation.model]);
                    for pair in replaced_pairs {
                        super::arc_postpass::split_arc_also_pair(
                            arc,
                            pair,
                            &[lo_id, obligation.id, hi_id],
                        );
                    }
                    super::witness::event("cover", "subdivision_replaced"); // @witness(cover.subdivision_replaced)
                    added.insert(obligation.id);
                    inserted += 1;
                    for &later in by_id.get(&obligation.id).into_iter().flatten() {
                        if later != current
                            && !arc.ids.contains(&obligations[later].id)
                            && obligations[later]
                                .curve
                                .is_none_or(|curve| Some(curve) == ordinal)
                        {
                            pending.insert(later);
                        }
                    }
                    continue;
                }
                let direct = (0..arc.ids.len().saturating_sub(1)).find(|&index| {
                    (arc.ids[index] == from && arc.ids[index + 1] == to)
                        || (arc.ids[index] == to && arc.ids[index + 1] == from)
                });
                let run = direct.map(|segment| (segment, segment + 1)).or_else(|| {
                    (0..arc.ids.len()).find_map(|i| {
                        if arc.ids[i] != from && arc.ids[i] != to {
                            return None;
                        }
                        let other = if arc.ids[i] == from { to } else { from };
                        let mut j = i + 1;
                        while j < arc.ids.len() && added.contains(&arc.ids[j]) {
                            j += 1;
                        }
                        (j < arc.ids.len() && j > i + 1 && arc.ids[j] == other).then_some((i, j))
                    })
                });
                let Some((lo, hi)) = run else {
                    continue;
                };
                // A reversed copy runs the segment the other way.
                let t = if arc.ids[lo] == from {
                    obligation.t
                } else {
                    1.0 - obligation.t
                };
                let (a, b) = (arc.points[lo], arc.points[hi]);
                let uv = obligation
                    .uv
                    .get(face)
                    .copied()
                    .unwrap_or([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
                // Among the points already in the run, by parameter along the
                // original segment.
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let length2 = (dx * dx + dy * dy).max(f64::MIN_POSITIVE);
                let mut at = lo + 1;
                while at < hi {
                    let p = arc.points[at];
                    let s = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2;
                    if s > t {
                        break;
                    }
                    at += 1;
                }
                if hi > lo + 1 {
                    super::witness::event("cover", "subdivision_split_run"); // @witness(cover.subdivision_split_run)
                }
                let split_pair = (arc.ids[at - 1], arc.ids[at]);
                arc.points.insert(at, uv);
                arc.ids.insert(at, obligation.id);
                arc.canonical.insert(at, obligation.model);
                super::arc_postpass::split_arc_also_pair(
                    arc,
                    split_pair,
                    &[split_pair.0, obligation.id, split_pair.1],
                );
                added.insert(obligation.id);
                inserted += 1;
                for &later in by_id.get(&obligation.id).into_iter().flatten() {
                    if later != current
                        && !arc.ids.contains(&obligations[later].id)
                        && obligations[later]
                            .curve
                            .is_none_or(|curve| Some(curve) == ordinal)
                    {
                        pending.insert(later);
                    }
                }
            }
        }
    }
    super::witness::event_by("cover", "subdivision_inserted", inserted as u64); // @witness(cover.subdivision_inserted)
    inserted
}

/// Restriction consistency of traced arcs: per arc, the copies that disagree. Copies may cover different intervals of the arc (each is
/// the arc restricted to its face), so two copies are compared only between
/// the first and last identity they share: an identity of one copy strictly
/// inside that span that the other lacks is a disagreement. Counted as
/// `check.arc_copies_disagree`; `print` examples go to stderr. Returns
/// (arcs with two or more copies, arcs whose copies disagree).
pub(super) fn arc_copies_disagree(
    out: &BTreeMap<FaceKey, Vec<FaceArc>>,
    print: usize,
) -> (usize, usize) {
    let mut copies: BTreeMap<usize, Vec<(FaceKey, Vec<u64>)>> = BTreeMap::new();
    for (face, arcs) in out {
        for arc in arcs {
            if let Some((ordinal, _)) = arc.origin {
                let ids = arc
                    .ids
                    .iter()
                    .copied()
                    .filter(|id| super::identity_census::id_kind(*id) != 2)
                    .collect();
                copies.entry(ordinal).or_default().push((*face, ids));
            }
        }
    }
    let (mut multi, mut differ, mut shown) = (0usize, 0usize, 0usize);
    for (ordinal, list) in &copies {
        if list.len() < 2 {
            continue;
        }
        multi += 1;
        let mut extra: Vec<(FaceKey, u64)> = Vec::new();
        for (x, (face, a)) in list.iter().enumerate() {
            for (y, (_, b)) in list.iter().enumerate() {
                if x == y {
                    continue;
                }
                let shared: Vec<usize> = (0..a.len()).filter(|&k| b.contains(&a[k])).collect();
                let (Some(&first), Some(&last)) = (shared.first(), shared.last()) else {
                    continue;
                };
                extra.extend(
                    a[first..=last]
                        .iter()
                        .filter(|id| !b.contains(id))
                        .map(|id| (*face, *id)),
                );
            }
        }
        if extra.is_empty() {
            continue;
        }
        differ += 1;
        super::witness::event("check", "arc_copies_disagree"); // @witness(check.arc_copies_disagree)
        if shown < print {
            shown += 1;
            let detail: Vec<String> = extra
                .iter()
                .map(|(face, id)| format!("{face:?}:{id:#x}"))
                .collect();
            eprintln!(
                "CHECK arc copies ordinal={ordinal} unshared inside the shared span {detail:?}"
            );
        }
    }
    (multi, differ)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(ids: Vec<u64>, canonical: Vec<[f64; 3]>) -> FaceArc {
        FaceArc {
            points: canonical.iter().map(|p| [p[0], p[1]]).collect(),
            canonical,
            ids,
            origin: Some((42, (1, 0))),
            ..FaceArc::default()
        }
    }

    fn obligation(from: u64, to: u64, t: f64, id: u64, model: [f64; 3]) -> Obligation {
        Obligation {
            from,
            to,
            t,
            id,
            model,
            uv: BTreeMap::new(),
            curve: Some(42),
            replaces: false,
        }
    }

    #[test]
    fn every_copy_carrying_the_segment_takes_the_point() {
        let mut out: BTreeMap<FaceKey, Vec<FaceArc>> = BTreeMap::new();
        out.insert(
            (0, 0),
            vec![copy(vec![1, 3], vec![[0.0; 3], [1.0, 0.0, 0.0]])],
        );
        out.insert(
            (1, 0),
            vec![copy(vec![3, 1], vec![[1.0, 0.0, 0.0], [0.0; 3]])],
        );
        let mut obligations = vec![obligation(1, 3, 0.25, 2, [0.25, 0.0, 0.0])];
        assert_eq!(close(&mut out, &mut obligations), 2);
        assert_eq!(out[&(0, 0)][0].ids, vec![1, 2, 3]);
        let reversed = &out[&(1, 0)][0];
        assert_eq!(reversed.ids, vec![3, 2, 1]);
        assert!((reversed.points[1][0] - 0.25).abs() < 1.0e-12);
        assert_eq!(arc_copies_disagree(&out, 0), (1, 0));
        assert_eq!(
            close(&mut out, &mut obligations),
            0,
            "closing is idempotent"
        );
    }

    #[test]
    fn points_of_one_segment_go_in_order_of_their_parameter() {
        let mut out: BTreeMap<FaceKey, Vec<FaceArc>> = BTreeMap::new();
        out.insert(
            (0, 0),
            vec![copy(vec![1, 3], vec![[0.0; 3], [1.0, 0.0, 0.0]])],
        );
        let mut obligations = vec![
            obligation(1, 3, 0.2, 7, [0.2, 0.0, 0.0]),
            obligation(1, 3, 0.7, 8, [0.7, 0.0, 0.0]),
            obligation(3, 1, 0.5, 9, [0.5, 0.0, 0.0]),
        ];
        assert_eq!(close(&mut out, &mut obligations), 3);
        assert_eq!(out[&(0, 0)][0].ids, vec![1, 7, 9, 8, 3]);
    }

    #[test]
    fn a_replacing_point_resolves_the_stations_between_its_ends() {
        let mut out: BTreeMap<FaceKey, Vec<FaceArc>> = BTreeMap::new();
        let line = |n: usize| (0..n).map(|k| [k as f64, 0.0, 0.0]).collect::<Vec<_>>();
        out.insert((0, 0), vec![copy(vec![1, 2, 3, 4], line(4))]);
        out.insert((1, 0), vec![copy(vec![4, 3, 2, 1], line(4))]);
        let mut replace = obligation(1, 3, 1.1, 9, [1.1, 0.0, 0.0]);
        replace.replaces = true;
        assert_eq!(close(&mut out, &mut [replace]), 2);
        assert_eq!(out[&(0, 0)][0].ids, vec![1, 9, 3, 4]);
        assert_eq!(out[&(1, 0)][0].ids, vec![4, 3, 9, 1]);
    }

    #[test]
    fn a_copy_restricted_to_part_of_the_arc_agrees() {
        let mut out: BTreeMap<FaceKey, Vec<FaceArc>> = BTreeMap::new();
        let line = |n: usize| (0..n).map(|k| [k as f64, 0.0, 0.0]).collect::<Vec<_>>();
        out.insert((0, 0), vec![copy(vec![1, 2, 3, 4], line(4))]);
        out.insert((1, 0), vec![copy(vec![2, 3], line(2))]);
        assert_eq!(arc_copies_disagree(&out, 0), (1, 0));
    }

    #[test]
    fn copies_with_different_points_on_one_span_disagree() {
        let mut out: BTreeMap<FaceKey, Vec<FaceArc>> = BTreeMap::new();
        let line = |n: usize| (0..n).map(|k| [k as f64, 0.0, 0.0]).collect::<Vec<_>>();
        out.insert((0, 0), vec![copy(vec![1, 2, 3], line(3))]);
        out.insert((1, 0), vec![copy(vec![1, 9, 3], line(3))]);
        assert_eq!(arc_copies_disagree(&out, 0), (1, 1));
    }

    #[test]
    fn a_point_stated_on_one_curve_skips_another_curve_with_the_same_ends() {
        let mut out: BTreeMap<FaceKey, Vec<FaceArc>> = BTreeMap::new();
        let mut other = copy(vec![1, 3], vec![[0.0; 3], [1.0, 0.0, 0.0]]);
        other.origin = Some((7, (2, 0)));
        out.insert(
            (0, 0),
            vec![copy(vec![1, 3], vec![[0.0; 3], [1.0, 0.0, 0.0]]), other],
        );
        let mut obligations = vec![Obligation {
            from: 1,
            to: 3,
            t: 0.5,
            id: 2,
            model: [0.5, 0.0, 0.0],
            uv: BTreeMap::new(),
            curve: Some(42),
            replaces: false,
        }];
        assert_eq!(close(&mut out, &mut obligations), 1);
        assert_eq!(out[&(0, 0)][0].ids, vec![1, 2, 3]);
        assert_eq!(out[&(0, 0)][1].ids, vec![1, 3]);
    }

    #[test]
    fn chained_obligations_with_larger_child_parameter_are_not_missed() {
        let mut out: BTreeMap<FaceKey, Vec<FaceArc>> = BTreeMap::new();
        out.insert(
            (0, 0),
            vec![copy(vec![1, 3], vec![[0.0; 3], [1.0, 0.0, 0.0]])],
        );
        // Parent (1->3, t=0.2, id=2) has SMALLER t than child (2->3, t=0.8, id=4),
        // so descending sort puts child BEFORE parent.
        let mut obligations = vec![
            obligation(1, 3, 0.2, 2, [0.2, 0.0, 0.0]),
            obligation(2, 3, 0.8, 4, [0.84, 0.0, 0.0]),
        ];
        assert_eq!(close(&mut out, &mut obligations), 2);
        assert_eq!(out[&(0, 0)][0].ids, vec![1, 2, 4, 3]);
    }
}
