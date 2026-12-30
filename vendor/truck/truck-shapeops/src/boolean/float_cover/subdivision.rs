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

fn enqueue_later(
    candidates: &[usize],
    obligations: &[Obligation],
    arc: &FaceArc,
    current: usize,
    ordinal: Option<usize>,
    pending: &mut std::collections::BTreeSet<usize>,
) {
    for &later in candidates {
        let Some(later_ob) = obligations.get(later) else {
            continue;
        };
        if later != current
            && !arc.ids.contains(&later_ob.id)
            && later_ob.curve.is_none_or(|curve| Some(curve) == ordinal)
        {
            pending.insert(later);
        }
    }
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
    // order along it.
    obligations.sort_by(|left, right| right.t.total_cmp(&left.t));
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
        for arc in arcs {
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
                    obligations.get(index).is_some_and(|obligation| {
                        obligation.curve.is_none_or(|curve| Some(curve) == ordinal)
                    })
                })
                .collect();
            let mut added: rustc_hash::FxHashSet<u64> = rustc_hash::FxHashSet::default();
            while let Some(current) = pending.pop_first() {
                let Some(obligation) = obligations.get(current) else {
                    continue;
                };
                let (from, to) = (obligation.from, obligation.to);
                if arc.ids.contains(&obligation.id) {
                    continue;
                }
                if obligation.replaces {
                    let ends = arc.ids.iter().enumerate().find_map(|(i, &id)| {
                        let other = match id {
                            id if id == from => to,
                            id if id == to => from,
                            _ => return None,
                        };
                        let j = arc
                            .ids
                            .iter()
                            .enumerate()
                            .skip(i + 2)
                            .find_map(|(j, &jid)| (jid == other).then_some(j))?;
                        Some((i, j))
                    });
                    let Some((lo, hi)) = ends else {
                        continue;
                    };
                    let uv = obligation.uv.get(face).copied().unwrap_or_else(|| {
                        let (Some(&a), Some(&b)) = (arc.points.get(lo), arc.points.get(hi)) else {
                            return [0.0, 0.0];
                        };
                        let frac = if (0.0..=1.0).contains(&obligation.t) {
                            if arc.ids.get(lo).copied() == Some(from) {
                                obligation.t
                            } else {
                                1.0 - obligation.t
                            }
                        } else {
                            0.5
                        };
                        [a[0] + frac * (b[0] - a[0]), a[1] + frac * (b[1] - a[1])]
                    });
                    arc.points.splice(lo + 1..hi, [uv]);
                    arc.ids.splice(lo + 1..hi, [obligation.id]);
                    arc.canonical.splice(lo + 1..hi, [obligation.model]);
                    super::witness::event("cover", "subdivision_replaced"); // @witness(cover.subdivision_replaced)
                    added.insert(obligation.id);
                    inserted += 1;
                    enqueue_later(
                        by_id.get(&obligation.id).map_or(&[], Vec::as_slice),
                        obligations,
                        arc,
                        current,
                        ordinal,
                        &mut pending,
                    );
                    continue;
                }
                let direct = arc
                    .ids
                    .iter()
                    .copied()
                    .zip(arc.ids.iter().copied().skip(1))
                    .position(|(a, b)| (a == from && b == to) || (a == to && b == from));
                let run = direct.map(|segment| (segment, segment + 1)).or_else(|| {
                    arc.ids.iter().enumerate().find_map(|(i, &id)| {
                        if id != from && id != to {
                            return None;
                        }
                        let other = if id == from { to } else { from };
                        let (j, &end_id) = arc
                            .ids
                            .iter()
                            .enumerate()
                            .skip(i + 1)
                            .find(|(_, &candidate)| !added.contains(&candidate))?;
                        (j > i + 1 && end_id == other).then_some((i, j))
                    })
                });
                let Some((lo, hi)) = run else {
                    continue;
                };
                // A reversed copy runs the segment the other way.
                let t = if arc.ids.get(lo).copied() == Some(from) {
                    obligation.t
                } else {
                    1.0 - obligation.t
                };
                let (Some(&a), Some(&b)) = (arc.points.get(lo), arc.points.get(hi)) else {
                    continue;
                };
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
                    let Some(&p) = arc.points.get(at) else {
                        break;
                    };
                    let s = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2;
                    if s > t {
                        break;
                    }
                    at += 1;
                }
                if hi > lo + 1 {
                    super::witness::event("cover", "subdivision_split_run"); // @witness(cover.subdivision_split_run)
                }
                arc.points.insert(at, uv);
                arc.ids.insert(at, obligation.id);
                arc.canonical.insert(at, obligation.model);
                added.insert(obligation.id);
                inserted += 1;
                enqueue_later(
                    by_id.get(&obligation.id).map_or(&[], Vec::as_slice),
                    obligations,
                    arc,
                    current,
                    ordinal,
                    &mut pending,
                );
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
                let shared: Vec<usize> = a
                    .iter()
                    .enumerate()
                    .filter_map(|(k, id)| b.contains(id).then_some(k))
                    .collect();
                let (Some(&first), Some(&last)) = (shared.first(), shared.last()) else {
                    continue;
                };
                extra.extend(
                    a.get(first..=last)
                        .into_iter()
                        .flatten()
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
    fn every_copy_carrying_the_segment_takes_the_point() -> Result<(), String> {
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
        let fwd = out
            .get(&(0, 0))
            .and_then(|v| v.first())
            .ok_or_else(|| "missing forward arc".to_string())?;
        assert_eq!(fwd.ids, vec![1, 2, 3]);
        let reversed = out
            .get(&(1, 0))
            .and_then(|v| v.first())
            .ok_or_else(|| "missing reversed arc".to_string())?;
        assert_eq!(reversed.ids, vec![3, 2, 1]);
        let mid_pt = reversed
            .points
            .get(1)
            .ok_or_else(|| "missing reversed midpoint".to_string())?;
        assert!((mid_pt[0] - 0.25).abs() < 1.0e-12); // H-3: unit test midpoint tolerance
        assert_eq!(arc_copies_disagree(&out, 0), (1, 0));
        assert_eq!(
            close(&mut out, &mut obligations),
            0,
            "closing is idempotent"
        );
        Ok(())
    }

    #[test]
    fn points_of_one_segment_go_in_order_of_their_parameter() -> Result<(), String> {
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
        let arc0 = out
            .get(&(0, 0))
            .and_then(|v| v.first())
            .ok_or_else(|| "missing arc".to_string())?;
        assert_eq!(arc0.ids, vec![1, 7, 9, 8, 3]);
        Ok(())
    }

    #[test]
    fn a_replacing_point_resolves_the_stations_between_its_ends() -> Result<(), String> {
        let mut out: BTreeMap<FaceKey, Vec<FaceArc>> = BTreeMap::new();
        let line = |n: usize| (0..n).map(|k| [k as f64, 0.0, 0.0]).collect::<Vec<_>>();
        out.insert((0, 0), vec![copy(vec![1, 2, 3, 4], line(4))]);
        out.insert((1, 0), vec![copy(vec![4, 3, 2, 1], line(4))]);
        let mut replace = obligation(1, 3, 1.1, 9, [1.1, 0.0, 0.0]);
        replace.replaces = true;
        assert_eq!(close(&mut out, &mut [replace]), 2);
        let a0 = out
            .get(&(0, 0))
            .and_then(|v| v.first())
            .ok_or_else(|| "missing (0, 0) arc".to_string())?;
        let a1 = out
            .get(&(1, 0))
            .and_then(|v| v.first())
            .ok_or_else(|| "missing (1, 0) arc".to_string())?;
        assert_eq!(a0.ids, vec![1, 9, 3, 4]);
        assert_eq!(a1.ids, vec![4, 3, 9, 1]);
        Ok(())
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
    fn a_point_stated_on_one_curve_skips_another_curve_with_the_same_ends() -> Result<(), String> {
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
        let arcs = out
            .get(&(0, 0))
            .ok_or_else(|| "missing (0, 0) arcs".to_string())?;
        let a0 = arcs.first().ok_or_else(|| "missing arc 0".to_string())?;
        let a1 = arcs.get(1).ok_or_else(|| "missing arc 1".to_string())?;
        assert_eq!(a0.ids, vec![1, 2, 3]);
        assert_eq!(a1.ids, vec![1, 3]);
        Ok(())
    }

    #[test]
    fn chained_obligations_with_larger_child_parameter_are_not_missed() -> Result<(), String> {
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
        let arc0 = out
            .get(&(0, 0))
            .and_then(|v| v.first())
            .ok_or_else(|| "missing (0, 0) arc".to_string())?;
        assert_eq!(arc0.ids, vec![1, 2, 4, 3]);
        Ok(())
    }
}
