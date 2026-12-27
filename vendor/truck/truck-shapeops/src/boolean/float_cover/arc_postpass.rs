//! Post-trace arc passes: coincident-run merging, placement unification, coplanar imprinting, T-junctions, and triple-point welding.

use super::*;

/// The largest gap between a polyline's points and another polyline,
/// both in face uv.
pub(super) fn polyline_gap_uv(points: &[[f64; 2]], other: &[[f64; 2]]) -> f64 {
    points
        .iter()
        .map(|&point| {
            other
                .windows(2)
                .map(|pair| point_segment_gap_uv(point, pair[0], pair[1]))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

/// Two arcs on one face that both run between the same two shared
/// identities (no other shared identity between) along one path are one
/// cut of that face there: kept twice, the run is a slit whose 1-cells one
/// fragment uses both ways (corner_fl m015 face 1:56: arcs 633 against 0:254
/// and 835 against 19:22, coplanar faces of two leaves, both from 0x159 to
/// 0x19). The run is cut out of the later arc; the ratio of the paths' gap
/// to the run's chord is at most `COINCIDENT_RUN_RATIO`.
/// The gap-to-chord ratio at or below which two runs of different arcs on
/// one face are one path: rounding (corner_fl m015: 1e-11). Two distinct
/// curves between the same two points can be a thin lens (corner_rl m011:
/// arcs 149 and 158, 0.015 mm apart over 1.4 mm, ratio 5e-3), so this is
/// not the retrace sag ratio.
pub(super) const COINCIDENT_RUN_RATIO: f64 = 1.0e-6;

#[cfg(test)]
pub(super) fn drop_coincident_runs(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    drop_coincident_runs_with(out, &BTreeSet::new());
}

/// The run gap-to-chord ratio for arcs whose partner faces are tagged
/// coplanar: one curve marched against two coincident planes, so their
/// polylines differ by chord sag (the retrace ratio), not only rounding.
pub(super) const COPLANAR_RUN_RATIO: f64 = INTERIOR_RETRACE_RATIO;

/// Exact squared distance from `p` to the 2-D segment `a -> b`.
#[inline]
pub(super) fn point_segment_gap_uv_sq(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ex = a[0] + t * dx - p[0];
    let ey = a[1] + t * dy - p[1];
    ex * ex + ey * ey
}

/// True iff every point of `points` lies within `max_gap` of `other` (i.e.
/// `polyline_gap_uv(points, other) <= max_gap`), short-circuiting immediately
/// on UV bbox separation or on the first point (testing midpoint first) whose
/// distance to `other` exceeds `max_gap`.
pub(super) fn polyline_gap_uv_within(
    points: &[[f64; 2]],
    other: &[[f64; 2]],
    max_gap: f64,
) -> bool {
    if points.is_empty() {
        return true;
    }
    if other.len() < 2 {
        return false;
    }
    let (mut olo_u, mut ohi_u, mut olo_v, mut ohi_v) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for p in other {
        olo_u = olo_u.min(p[0]);
        ohi_u = ohi_u.max(p[0]);
        olo_v = olo_v.min(p[1]);
        ohi_v = ohi_v.max(p[1]);
    }
    let lo_u = olo_u - max_gap;
    let hi_u = ohi_u + max_gap;
    let lo_v = olo_v - max_gap;
    let hi_v = ohi_v + max_gap;
    for p in points {
        if p[0] < lo_u || p[0] > hi_u || p[1] < lo_v || p[1] > hi_v {
            return false;
        }
    }
    let max_gap2 = max_gap * max_gap;
    let seg_count = other.len() - 1;
    let seg_ok = |point: [f64; 2], s: usize| -> bool {
        let a = other[s];
        let b = other[s + 1];
        let min_u = a[0].min(b[0]) - max_gap;
        let max_u = a[0].max(b[0]) + max_gap;
        if point[0] < min_u || point[0] > max_u {
            return false;
        }
        let min_v = a[1].min(b[1]) - max_gap;
        let max_v = a[1].max(b[1]) + max_gap;
        if point[1] < min_v || point[1] > max_v {
            return false;
        }
        point_segment_gap_uv_sq(point, a, b) <= max_gap2
    };
    let point_ok = |point: [f64; 2], last_seg: &mut usize| -> bool {
        let cur = *last_seg;
        if seg_ok(point, cur) {
            return true;
        }
        let max_d = cur.max(seg_count - 1 - cur);
        for d in 1..=max_d {
            if cur + d < seg_count && seg_ok(point, cur + d) {
                *last_seg = cur + d;
                return true;
            }
            if d <= cur && seg_ok(point, cur - d) {
                *last_seg = cur - d;
                return true;
            }
        }
        false
    };
    let mid = points.len() / 2;
    let mut mid_seg = 0usize;
    if !point_ok(points[mid], &mut mid_seg) {
        return false;
    }
    // Walk outward from `mid` so `last_seg` tracks adjacent segments in O(1)
    // along both forward and reversed coincident runs.
    let mut seg = mid_seg;
    for &point in &points[mid + 1..] {
        if !point_ok(point, &mut seg) {
            return false;
        }
    }
    seg = mid_seg;
    for &point in points[..mid].iter().rev() {
        if !point_ok(point, &mut seg) {
            return false;
        }
    }
    true
}

fn uv_arc_len(arc: &FaceArc) -> f64 {
    arc.points
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

fn cmp_point<const K: usize>(a: &[f64; K], b: &[f64; K]) -> std::cmp::Ordering {
    for d in 0..K {
        let ord = a[d].total_cmp(&b[d]);
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    std::cmp::Ordering::Equal
}

fn is_forward_pts<const K: usize>(pts: &[[f64; K]]) -> bool {
    for (a, b) in pts.iter().zip(pts.iter().rev()) {
        let ord = cmp_point(a, b);
        if ord != std::cmp::Ordering::Equal {
            return ord == std::cmp::Ordering::Less;
        }
    }
    true
}

fn cmp_pts_sym<const K: usize>(a: &[[f64; K]], b: &[[f64; K]]) -> std::cmp::Ordering {
    let len_ord = a.len().cmp(&b.len());
    if len_ord != std::cmp::Ordering::Equal {
        return len_ord;
    }
    let fa = is_forward_pts(a);
    let fb = is_forward_pts(b);
    for idx in 0..a.len() {
        let pa = &a[if fa { idx } else { a.len() - 1 - idx }];
        let pb = &b[if fb { idx } else { b.len() - 1 - idx }];
        let ord = cmp_point(pa, pb);
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    std::cmp::Ordering::Equal
}

/// Leaf- and ordinal-independent ordering so kept-arc selection is symmetric
/// under CSG operand reversal (`rev`), breaking ties only by geometry first.
fn cmp_face_arc_symmetric(lhs: &FaceArc, rhs: &FaceArc) -> std::cmp::Ordering {
    lhs.ids
        .len()
        .cmp(&rhs.ids.len())
        .then_with(|| uv_arc_len(lhs).total_cmp(&uv_arc_len(rhs)))
        .then_with(|| cmp_pts_sym(&lhs.points, &rhs.points))
        .then_with(|| cmp_pts_sym(&lhs.canonical, &rhs.canonical))
        .then_with(|| lhs.ids.cmp(&rhs.ids))
        .then_with(|| lhs.origin.cmp(&rhs.origin))
        .then_with(|| lhs.partner.cmp(&rhs.partner))
}

#[inline]
fn is_interior_arc_point(id: u64) -> bool {
    let is_spike = ((id >> 24) & 0x00ff_ffff) >= 0x00d0_0000;
    (SHARED_ARC_BASE..TRIPLE_POINT_BASE).contains(&id) && !is_spike
}

#[inline]
fn merge_point_boxes(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])) -> ([f64; 3], [f64; 3]) {
    (
        [a.0[0].min(b.0[0]), a.0[1].min(b.0[1]), a.0[2].min(b.0[2])],
        [a.1[0].max(b.1[0]), a.1[1].max(b.1[1]), a.1[2].max(b.1[2])],
    )
}

#[inline]
fn point_box_diag(b: ([f64; 3], [f64; 3])) -> f64 {
    ((b.1[0] - b.0[0]).powi(2) + (b.1[1] - b.0[1]).powi(2) + (b.1[2] - b.0[2]).powi(2)).sqrt()
}

fn point_segment_proj_3d(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> (f64, f64) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let len2 = dx * dx + dy * dy + dz * dz;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy + (p[2] - a[2]) * dz) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ex = a[0] + t * dx - p[0];
    let ey = a[1] + t * dy - p[1];
    let ez = a[2] + t * dz - p[2];
    (ex * ex + ey * ey + ez * ez, t)
}

fn polyline_gap_3d_within(points: &[[f64; 3]], other: &[[f64; 3]], max_gap: f64) -> bool {
    if points.is_empty() {
        return true;
    }
    if other.len() < 2 {
        return false;
    }
    let max_gap2 = max_gap * max_gap;
    points.iter().all(|&p| {
        other
            .windows(2)
            .map(|w| point_segment_proj_3d(p, w[0], w[1]).0)
            .fold(f64::INFINITY, f64::min)
            <= max_gap2
    })
}

fn interpolate_uv_on_3d_polyline(
    canon: &[[f64; 3]],
    uvs: &[[f64; 2]],
    query: [f64; 3],
) -> [f64; 2] {
    let mut best_seg = 0usize;
    let mut best_t = 0.0_f64;
    let mut best_d2 = f64::INFINITY;
    for s in 0..canon.len().saturating_sub(1) {
        let (d2, t) = point_segment_proj_3d(query, canon[s], canon[s + 1]);
        if d2 < best_d2 {
            best_d2 = d2;
            best_seg = s;
            best_t = t;
        }
    }
    let a = uvs[best_seg];
    let b = uvs[(best_seg + 1).min(uvs.len().saturating_sub(1))];
    [a[0] + best_t * (b[0] - a[0]), a[1] + best_t * (b[1] - a[1])]
}

fn cmp_ids_sym(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
    let fa = a.iter().cmp(a.iter().rev()) != std::cmp::Ordering::Greater;
    let fb = b.iter().cmp(b.iter().rev()) != std::cmp::Ordering::Greater;
    let len_ord = a.len().cmp(&b.len());
    if len_ord != std::cmp::Ordering::Equal {
        return len_ord;
    }
    for i in 0..a.len() {
        let va = a[if fa { i } else { a.len() - 1 - i }];
        let vb = b[if fb { i } else { b.len() - 1 - i }];
        let ord = va.cmp(&vb);
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    std::cmp::Ordering::Equal
}

/// Synchronizes private `0x5...` interior stations across coincident runs of
/// multi-arc (`k >= 3`) bundles so partner faces always carry identical edge
/// decompositions before per-face deduplication drops redundant copies.
fn point_line_dist2_3d(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let len2 = dx * dx + dy * dy + dz * dz;
    if !(len2 > 0.0) {
        return (p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2) + (p[2] - a[2]).powi(2);
    }
    let t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy + (p[2] - a[2]) * dz) / len2;
    let ex = a[0] + t * dx - p[0];
    let ey = a[1] + t * dy - p[1];
    let ez = a[2] + t * dz - p[2];
    ex * ex + ey * ey + ez * ez
}

fn interior_points_coincide_3d(
    points: &[[f64; 3]],
    other: &[[f64; 3]],
    tol_3d: f64,
    end_tol: f64,
) -> bool {
    let n = points.len();
    let m = other.len();
    if n < 2 || m < 2 {
        return false;
    }
    let tol2 = tol_3d * tol_3d;
    let end_tol2 = end_tol * end_tol;
    let interior_collinear = n < 4
        || points[1..n - 1]
            .iter()
            .all(|&p| point_line_dist2_3d(p, points[1], points[n - 2]) <= tol2);
    for &p in &points[1..n - 1] {
        let mut best_seg = 0usize;
        let mut best_d2 = f64::INFINITY;
        for (s, w) in other.windows(2).enumerate() {
            let (d2, _) = point_segment_proj_3d(p, w[0], w[1]);
            if d2 < best_d2 {
                best_d2 = d2;
                best_seg = s;
            }
        }
        if best_d2 <= tol2 {
            continue;
        }
        if best_d2 > end_tol2 {
            return false;
        }
        let seg_count = m - 1;
        let touches_start = best_seg == 0;
        let touches_end = best_seg + 1 == seg_count;
        if !touches_start && !touches_end {
            return false;
        }
        if m >= 4 {
            let line_ok = (touches_start && point_line_dist2_3d(p, other[1], other[2]) <= tol2)
                || (touches_end && point_line_dist2_3d(p, other[m - 3], other[m - 2]) <= tol2);
            if !line_ok {
                return false;
            }
        } else if !interior_collinear {
            return false;
        }
    }
    true
}

/// True iff two runs between already-shared endpoints represent one 3D curve:
/// strictly `exact_at` along interior points, permitting shared-endpoint seed
/// cluster spread (`<= 2 * exact_at`) on endpoints and endpoint-incident chords.
fn runs_coincide_3d(canon_a: &[[f64; 3]], canon_b: &[[f64; 3]]) -> bool {
    let (Some(&a0), Some(&a1)) = (canon_a.first(), canon_a.last()) else {
        return false;
    };
    let (Some(&b0), Some(&b1)) = (canon_b.first(), canon_b.last()) else {
        return false;
    };
    let tol_3d = super::incidence::exact_at(&[a0, a1, b0, b1]);
    if polyline_gap_3d_within(canon_b, canon_a, tol_3d)
        && polyline_gap_3d_within(canon_a, canon_b, tol_3d)
    {
        return true;
    }
    let end_tol = 2.0 * tol_3d;
    let end_tol2 = end_tol * end_tol;
    let dist2 = |p: [f64; 3], q: [f64; 3]| {
        (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)
    };
    let ends_match = (dist2(a0, b0) <= end_tol2 && dist2(a1, b1) <= end_tol2)
        || (dist2(a0, b1) <= end_tol2 && dist2(a1, b0) <= end_tol2);
    ends_match
        && interior_points_coincide_3d(canon_a, canon_b, tol_3d, end_tol)
        && interior_points_coincide_3d(canon_b, canon_a, tol_3d, end_tol)
}

fn synchronize_coincident_partner_runs(
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
    coplanar: &BTreeSet<((usize, u32), (usize, u32))>,
) {
    let mut id_origin: rustc_hash::FxHashMap<u64, Option<usize>> = rustc_hash::FxHashMap::default();
    for arcs in out.values() {
        for arc in arcs {
            let ord_opt = (!arc.is_border_split())
                .then_some(arc.origin)
                .flatten()
                .map(|(ord, _)| ord);
            for &id in &arc.ids {
                if !is_interior_arc_point(id) {
                    id_origin.insert(id, None);
                    continue;
                }
                match id_origin.entry(id) {
                    std::collections::hash_map::Entry::Vacant(v) => {
                        v.insert(ord_opt);
                    }
                    std::collections::hash_map::Entry::Occupied(mut o) => {
                        if *o.get() != ord_opt {
                            *o.get_mut() = None;
                        }
                    }
                }
            }
        }
    }
    let is_private_id = |id: u64| id_origin.get(&id).copied().flatten().is_some();

    let mut candidate_pairs: BTreeSet<(u64, u64)> = BTreeSet::new();
    for arcs in out.values() {
        if arcs.len() < 2 {
            continue;
        }
        let mut sorted: Vec<&FaceArc> = arcs.iter().collect();
        sorted.sort_by(|lhs, rhs| cmp_face_arc_symmetric(lhs, rhs));
        let mut carriers: rustc_hash::FxHashMap<u64, Vec<usize>> = rustc_hash::FxHashMap::default();
        for (idx, arc) in sorted.iter().enumerate() {
            for &id in &arc.ids {
                let list = carriers.entry(id).or_default();
                if list.last() != Some(&idx) {
                    list.push(idx);
                }
            }
        }
        let mut hit_count = vec![0u32; sorted.len()];
        let mut hit_stamp = vec![0u32; sorted.len()];
        let mut stamp = 0u32;
        for (ib, b) in sorted.iter().enumerate() {
            stamp = stamp.wrapping_add(1);
            let mut cands = Vec::new();
            for &id in &b.ids {
                for &ia in carriers.get(&id).into_iter().flatten() {
                    if ia >= ib {
                        continue;
                    }
                    if hit_stamp[ia] != stamp {
                        hit_stamp[ia] = stamp;
                        hit_count[ia] = 1;
                    } else {
                        hit_count[ia] += 1;
                        if hit_count[ia] == 2 {
                            cands.push(ia);
                        }
                    }
                }
            }
            for ia in cands {
                let a = sorted[ia];
                let shared: Vec<usize> = b
                    .ids
                    .iter()
                    .enumerate()
                    .filter_map(|(pos, id)| a.ids.contains(id).then_some(pos))
                    .collect();
                for pair in shared.windows(2) {
                    let (from_b, to_b) = (pair[0], pair[1]);
                    let (u, v) = (b.ids[from_b], b.ids[to_b]);
                    if u == v {
                        continue;
                    }
                    let (Some(from_a), Some(to_a)) = (
                        a.ids.iter().position(|&x| x == u),
                        a.ids.iter().position(|&x| x == v),
                    ) else {
                        continue;
                    };
                    let (low_a, high_a) = (from_a.min(to_a), from_a.max(to_a));
                    if high_a == low_a
                        || a.ids[low_a + 1..high_a].iter().any(|id| b.ids.contains(id))
                    {
                        continue;
                    }
                    let both_len_two = high_a == low_a + 1 && to_b == from_b + 1;
                    if both_len_two {
                        continue;
                    }
                    let a_priv = a.ids[low_a + 1..high_a].iter().all(|&id| is_private_id(id));
                    let b_priv = b.ids[from_b + 1..to_b].iter().all(|&id| is_private_id(id));
                    if !a_priv && !b_priv {
                        continue;
                    }
                    let run_b = &b.points[from_b..=to_b];
                    let run_a = &a.points[low_a..=high_a];
                    let chord = (run_b[0][0] - run_b[run_b.len() - 1][0])
                        .hypot(run_b[0][1] - run_b[run_b.len() - 1][1]);
                    if !(chord > 0.0) {
                        continue;
                    }
                    let limit = if partners_coplanar(coplanar, a, b) {
                        COPLANAR_RUN_RATIO
                    } else {
                        COINCIDENT_RUN_RATIO
                    };
                    let max_gap = limit * chord;
                    let canon_b = &b.canonical[from_b..=to_b];
                    let canon_a = &a.canonical[low_a..=high_a];
                    if polyline_gap_uv_within(run_b, run_a, max_gap)
                        && polyline_gap_uv_within(run_a, run_b, max_gap)
                        && runs_coincide_3d(canon_b, canon_a)
                    {
                        candidate_pairs.insert((u.min(v), u.max(v)));
                    }
                }
            }
        }
    }
    if candidate_pairs.is_empty() {
        return;
    }

    #[derive(Clone)]
    struct RunRef {
        face: (usize, u32),
        arc_idx: usize,
        lo: usize,
        hi: usize,
        forward_uv: bool,
        ids_uv: Vec<u64>,
        canon_uv: Vec<[f64; 3]>,
        all_private: bool,
    }

    let mut by_pair: BTreeMap<(u64, u64), Vec<RunRef>> = BTreeMap::new();
    for (&face, arcs) in out.iter() {
        for (arc_idx, arc) in arcs.iter().enumerate() {
            if arc.is_border_split()
                || arc.ids.len() < 2
                || arc.points.len() != arc.ids.len()
                || arc.canonical.len() != arc.ids.len()
            {
                continue;
            }
            for lo in 0..arc.ids.len() - 1 {
                let u = arc.ids[lo];
                for hi in lo + 1..arc.ids.len() {
                    let v = arc.ids[hi];
                    if u == v {
                        break;
                    }
                    let key = (u.min(v), u.max(v));
                    if !candidate_pairs.contains(&key) {
                        continue;
                    }
                    if arc.ids[lo + 1..hi].iter().any(|&x| x == u || x == v) {
                        continue;
                    }
                    let forward_uv = u < v;
                    let (ids_uv, canon_uv): (Vec<u64>, Vec<[f64; 3]>) = if forward_uv {
                        (arc.ids[lo..=hi].to_vec(), arc.canonical[lo..=hi].to_vec())
                    } else {
                        (
                            arc.ids[lo..=hi].iter().copied().rev().collect(),
                            arc.canonical[lo..=hi].iter().copied().rev().collect(),
                        )
                    };
                    let all_private = arc.ids[lo + 1..hi].iter().all(|&id| is_private_id(id));
                    by_pair.entry(key).or_default().push(RunRef {
                        face,
                        arc_idx,
                        lo,
                        hi,
                        forward_uv,
                        ids_uv,
                        canon_uv,
                        all_private,
                    });
                }
            }
        }
    }

    let mut rewrites: Vec<(RunRef, Vec<u64>, Vec<[f64; 3]>)> = Vec::new();
    for runs in by_pair.into_values() {
        if runs.len() < 2 {
            continue;
        }
        let mut used = vec![false; runs.len()];
        for i in 0..runs.len() {
            if used[i] {
                continue;
            }
            used[i] = true;
            let mut cluster = vec![i];
            let ci = &runs[i].canon_uv;
            let chord_3d = {
                let (p, q) = (ci[0], ci[ci.len() - 1]);
                ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
            };
            if !(chord_3d > 0.0) {
                continue;
            }
            for j in i + 1..runs.len() {
                if used[j] {
                    continue;
                }
                let cj = &runs[j].canon_uv;
                if runs_coincide_3d(ci, cj) {
                    used[j] = true;
                    cluster.push(j);
                }
            }
            if cluster.len() < 2 {
                continue;
            }
            let has_diff = cluster
                .iter()
                .any(|&idx| runs[idx].ids_uv != runs[cluster[0]].ids_uv);
            if !has_diff {
                continue;
            }
            // Pick one symmetric winner (`W`) across the 3D bundle; if a run
            // carries non-private interior stations, prefer keeping them only
            // when all other synchronizable runs in the bundle are private.
            let winner_idx = cluster.iter().copied().min_by(|&a, &b| {
                let ra = &runs[a];
                let rb = &runs[b];
                ra.all_private
                    .cmp(&rb.all_private)
                    .then_with(|| rb.ids_uv.len().cmp(&ra.ids_uv.len()))
                    .then_with(|| cmp_pts_sym(&ra.canon_uv, &rb.canon_uv))
                    .then_with(|| cmp_ids_sym(&ra.ids_uv, &rb.ids_uv))
            });
            let Some(w_idx) = winner_idx else {
                continue;
            };
            let w_ids = runs[w_idx].ids_uv.clone();
            let w_canon = runs[w_idx].canon_uv.clone();
            for &idx in &cluster {
                let r = &runs[idx];
                if r.all_private && r.ids_uv != w_ids {
                    rewrites.push((r.clone(), w_ids.clone(), w_canon.clone()));
                }
            }
        }
    }

    if rewrites.is_empty() {
        return;
    }
    // Apply per-(face, arc_idx) edits in reverse `lo` order so spliced indices
    // never shift earlier spans on the same arc.
    rewrites.sort_by(|a, b| {
        a.0.face
            .cmp(&b.0.face)
            .then_with(|| a.0.arc_idx.cmp(&b.0.arc_idx))
            .then_with(|| b.0.lo.cmp(&a.0.lo))
    });
    for (r, w_ids_uv, w_canon_uv) in rewrites {
        let Some(arc) = out.get_mut(&r.face).and_then(|v| v.get_mut(r.arc_idx)) else {
            continue;
        };
        if r.hi >= arc.ids.len()
            || arc.ids.len() != arc.points.len()
            || arc.ids.len() != arc.canonical.len()
        {
            continue;
        }
        let (target_ids, target_canon): (Vec<u64>, Vec<[f64; 3]>) = if r.forward_uv {
            (w_ids_uv, w_canon_uv)
        } else {
            (
                w_ids_uv.into_iter().rev().collect(),
                w_canon_uv.into_iter().rev().collect(),
            )
        };
        if arc.ids[r.lo] != target_ids[0] || arc.ids[r.hi] != target_ids[target_ids.len() - 1] {
            continue;
        }
        let old_canon = &arc.canonical[r.lo..=r.hi];
        let old_uv = &arc.points[r.lo..=r.hi];
        let mut target_uv = Vec::with_capacity(target_ids.len());
        target_uv.push(old_uv[0]);
        for &p in &target_canon[1..target_canon.len() - 1] {
            target_uv.push(interpolate_uv_on_3d_polyline(old_canon, old_uv, p));
        }
        target_uv.push(old_uv[old_uv.len() - 1]);

        let mut final_canon = Vec::with_capacity(target_canon.len());
        final_canon.push(old_canon[0]);
        final_canon.extend_from_slice(&target_canon[1..target_canon.len() - 1]);
        final_canon.push(old_canon[old_canon.len() - 1]);

        let span_pairs: BTreeSet<(u64, u64)> = arc.ids[r.lo..=r.hi]
            .windows(2)
            .map(|w| (w[0].min(w[1]), w[0].max(w[1])))
            .collect();
        let mut transfer_leaves: BTreeSet<usize> = arc
            .also
            .iter()
            .filter_map(|&(pair, leaf)| span_pairs.contains(&pair).then_some(leaf))
            .collect();
        if let Some(p) = arc.partner {
            transfer_leaves.remove(&p);
        }
        arc.also.retain(|(pair, _)| !span_pairs.contains(pair));
        arc.ids.splice(r.lo..=r.hi, target_ids.iter().copied());
        arc.points.splice(r.lo..=r.hi, target_uv);
        arc.canonical.splice(r.lo..=r.hi, final_canon);
        if !transfer_leaves.is_empty() {
            for w in target_ids.windows(2) {
                let pair = (w[0].min(w[1]), w[0].max(w[1]));
                for &leaf in &transfer_leaves {
                    if !arc.also.contains(&(pair, leaf)) {
                        arc.also.push((pair, leaf));
                    }
                }
            }
        }
    }
}

pub(super) fn drop_coincident_runs_with(
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
    coplanar: &BTreeSet<((usize, u32), (usize, u32))>,
) {
    if !out.values().any(|arcs| arcs.len() >= 2) {
        super::witness::event_by("cover", "coincident_run_cut", 0); // @witness(cover.coincident_run_cut)
        return;
    }
    synchronize_coincident_partner_runs(out, coplanar);
    // Snapshot station IDs per (face, curve_ordinal, partner_face) before
    // draining `out`, so we never drop `b[from_b..=to_b]` if `a[low_a..=high_a]`
    // introduces unshared interior stations missing on `b`'s partner face.
    type PartnerStationKey = (usize, (usize, u32));
    let mut partner_stations: BTreeMap<(usize, u32), BTreeMap<PartnerStationKey, BTreeSet<u64>>> =
        BTreeMap::new();
    for (&face, arcs) in out.iter() {
        for arc in arcs {
            if let Some((ord, partner)) = arc.origin {
                partner_stations
                    .entry(face)
                    .or_default()
                    .entry((ord, partner))
                    .or_default()
                    .extend(arc.ids.iter().copied());
            }
        }
    }
    let mut work_faces: Vec<((usize, u32), Vec<FaceArc>)> = Vec::new();
    for (&key, arcs) in out.iter_mut() {
        if arcs.len() >= 2 {
            work_faces.push((key, std::mem::take(arcs)));
        }
    }
    let processed = super::contact::par_map(&work_faces, |(key, arcs_in)| {
        let mut local_cut = 0u64;
        let mut hit_stamp: Vec<u32> = Vec::new();
        let mut hit_count: Vec<u32> = Vec::new();
        let mut candidates: Vec<usize> = Vec::new();
        let mut shared: Vec<usize> = Vec::new();
        let mut stamp: u32 = 0;
        let total = arcs_in.len();
        let mut work: Vec<FaceArc> = arcs_in.clone();
        // Sort in reverse symmetric order so `work.pop()` visits smallest first.
        work.sort_by(|lhs, rhs| cmp_face_arc_symmetric(rhs, lhs));
        let mut kept: Vec<FaceArc> = Vec::with_capacity(total);
        let mut carriers: rustc_hash::FxHashMap<u64, Vec<usize>> = rustc_hash::FxHashMap::default();
        let mut first_pos_maps: Vec<Option<rustc_hash::FxHashMap<u64, usize>>> =
            Vec::with_capacity(total);
        let admit = |carriers: &mut rustc_hash::FxHashMap<u64, Vec<usize>>,
                     first_pos_maps: &mut Vec<Option<rustc_hash::FxHashMap<u64, usize>>>,
                     arc: &FaceArc,
                     position: usize| {
            let map = if arc.ids.len() > 16 {
                let mut m = rustc_hash::FxHashMap::with_capacity_and_hasher(
                    arc.ids.len(),
                    Default::default(),
                );
                for (pos, id) in arc.ids.iter().enumerate() {
                    m.entry(*id).or_insert(pos);
                }
                Some(m)
            } else {
                None
            };
            first_pos_maps.push(map);
            for id in &arc.ids {
                let list = carriers.entry(*id).or_default();
                if list.last() != Some(&position) {
                    list.push(position);
                }
            }
        };
        if let Some(first) = work.pop() {
            admit(&mut carriers, &mut first_pos_maps, &first, 0);
            kept.push(first);
        }
        let run_merge_trace = crate::boolean::diag::on("LOOK_RUN_MERGE_TRACE");
        while let Some(b) = work.pop() {
            let kept_len = kept.len();
            let mut replaced: Option<Vec<FaceArc>> = None;
            let mut extra: Vec<(usize, Vec<(u64, u64)>, usize)> = Vec::new();
            if hit_stamp.len() < kept_len {
                hit_stamp.resize(kept_len, 0);
                hit_count.resize(kept_len, 0);
            }
            stamp = stamp.wrapping_add(1);
            if stamp == 0 {
                hit_stamp.fill(0);
                stamp = 1;
            }
            candidates.clear();
            for id in &b.ids {
                for &earlier in carriers.get(id).into_iter().flatten() {
                    if hit_stamp[earlier] != stamp {
                        hit_stamp[earlier] = stamp;
                        hit_count[earlier] = 1;
                    } else {
                        hit_count[earlier] += 1;
                        if hit_count[earlier] == 2 {
                            candidates.push(earlier);
                        }
                    }
                }
            }
            candidates.sort_unstable();
            let in_b_set: Option<rustc_hash::FxHashSet<u64>> =
                if !candidates.is_empty() && b.ids.len() > 16 {
                    Some(b.ids.iter().copied().collect())
                } else {
                    None
                };
            let b_partner_ids = b.origin.and_then(|(b_ord, b_partner)| {
                partner_stations
                    .get(&b_partner)
                    .and_then(|by_origin| by_origin.get(&(b_ord, *key)))
            });
            'earlier: for &earlier in &candidates {
                let a = &kept[earlier];
                let first_in_a_map = first_pos_maps[earlier].as_ref();
                let pos_in_a = |id: u64| -> Option<usize> {
                    match first_in_a_map {
                        Some(m) => m.get(&id).copied(),
                        None => a.ids.iter().position(|&x| x == id),
                    }
                };
                let b_contains = |id: u64| -> bool {
                    match &in_b_set {
                        Some(s) => s.contains(&id),
                        None => b.ids.contains(&id),
                    }
                };
                shared.clear();
                for (position, &id) in b.ids.iter().enumerate() {
                    if pos_in_a(id).is_some() {
                        shared.push(position);
                    }
                }
                for pair in shared.windows(2) {
                    let (from_b, to_b) = (pair[0], pair[1]);
                    let (Some(from_a), Some(to_a)) =
                        (pos_in_a(b.ids[from_b]), pos_in_a(b.ids[to_b]))
                    else {
                        continue;
                    };
                    let (low_a, high_a) = (from_a.min(to_a), from_a.max(to_a));
                    if high_a == low_a || a.ids[low_a + 1..high_a].iter().any(|&id| b_contains(id))
                    {
                        continue;
                    }
                    if let Some(partner_ids) = b_partner_ids {
                        if a.ids[low_a + 1..high_a]
                            .iter()
                            .any(|id| !partner_ids.contains(id))
                        {
                            continue;
                        }
                    }
                    let run_b = &b.points[from_b..=to_b];
                    let run_a = &a.points[low_a..=high_a];
                    let chord = {
                        let (p, q) = (run_b[0], run_b[run_b.len() - 1]);
                        (p[0] - q[0]).hypot(p[1] - q[1])
                    };
                    if !(chord > 0.0) {
                        continue;
                    }
                    let limit = if partners_coplanar(coplanar, a, &b) {
                        COPLANAR_RUN_RATIO
                    } else {
                        COINCIDENT_RUN_RATIO
                    };
                    let max_gap = limit * chord;
                    if !polyline_gap_uv_within(run_b, run_a, max_gap)
                        || !polyline_gap_uv_within(run_a, run_b, max_gap)
                    {
                        continue;
                    }
                    let piece = |range: std::ops::RangeInclusive<usize>| {
                        let sub_ids = b.ids[range.clone()].to_vec();
                        let sub_pairs: std::collections::BTreeSet<(u64, u64)> = sub_ids
                            .windows(2)
                            .map(|w| (w[0].min(w[1]), w[0].max(w[1])))
                            .collect();
                        let sub_also: Vec<((u64, u64), usize)> = b
                            .also
                            .iter()
                            .copied()
                            .filter(|(pair, _)| sub_pairs.contains(pair))
                            .collect();
                        FaceArc {
                            points: b.points[range.clone()].to_vec(),
                            ids: sub_ids,
                            canonical: b.canonical[range].to_vec(),
                            partner: b.partner,
                            origin: b.origin,
                            also: sub_also,
                        }
                    };
                    let mut pieces = Vec::new();
                    if from_b > 0 {
                        pieces.push(piece(0..=from_b));
                    }
                    if to_b + 1 < b.ids.len() {
                        pieces.push(piece(to_b..=b.ids.len() - 1));
                    }
                    if run_merge_trace {
                        let gap = polyline_gap_uv(run_b, run_a).max(polyline_gap_uv(run_a, run_b));
                        eprintln!(
                            "RUNMERGE origin={:?} vs {:?} run {:#x}..{:#x} gap/chord={:e}",
                            b.origin,
                            a.origin,
                            b.ids[from_b],
                            b.ids[to_b],
                            gap / chord
                        );
                    }
                    let run_pairs: Vec<(u64, u64)> = a.ids[low_a..=high_a]
                        .windows(2)
                        .map(|pair| (pair[0].min(pair[1]), pair[0].max(pair[1])))
                        .collect();
                    let dropped_b_pairs: std::collections::BTreeSet<(u64, u64)> = b.ids
                        [from_b..=to_b]
                        .windows(2)
                        .map(|pair| (pair[0].min(pair[1]), pair[0].max(pair[1])))
                        .collect();
                    if let Some(merged) = b.partner.filter(|leaf| Some(*leaf) != a.partner) {
                        extra.push((earlier, run_pairs.clone(), merged));
                    }
                    // Carry every leaf already recorded in `b.also` along the
                    // dropped span so 3+-way coplanar merges never lose leaves.
                    for &(pair, leaf_also) in &b.also {
                        if dropped_b_pairs.contains(&pair) && Some(leaf_also) != a.partner {
                            extra.push((earlier, run_pairs.clone(), leaf_also));
                        }
                    }
                    replaced = Some(pieces);
                    break 'earlier;
                }
            }
            for (target, pairs, leaf) in extra {
                if let Some(kept_arc) = kept.get_mut(target) {
                    for pair in pairs {
                        if !kept_arc.also.contains(&(pair, leaf)) {
                            kept_arc.also.push((pair, leaf));
                        }
                    }
                }
            }
            if let Some(pieces) = replaced {
                local_cut += 1;
                // Push pieces in reverse so the first piece is popped next.
                for piece in pieces.into_iter().rev() {
                    work.push(piece);
                }
                continue;
            }
            admit(&mut carriers, &mut first_pos_maps, &b, kept_len);
            kept.push(b);
        }
        (*key, kept, local_cut)
    });
    let mut cut = 0u64;
    for (key, kept, local_cut) in processed {
        cut += local_cut;
        out.insert(key, kept);
    }
    super::witness::event_by("cover", "coincident_run_cut", cut); // @witness(cover.coincident_run_cut)
}

/// An arc point whose model point is an authored corner of its face to
/// rounding (the identity band (`incidence::same_point`)) is placed exactly on that corner
/// (uv and model), on every face, so the arrangement makes one vertex there
/// and the authored identity wins it (`canonical_vertices`). Left 1e-12 off,
/// it is a second vertex joined to the corner by a zero-length edge on this
/// face only (drivetrain m035: seed 0x23 at vertex 0x33 split face 50's edge
/// 32-33, face 14 did not). Identities are not rewritten.
/// The corner snap at a degenerate chart corner: the hint nudge (1e-6 uv)
/// times a derivative of up to ~20 mm per unit uv.
pub(super) const DEGENERATE_CORNER_SNAP: f64 = 2.0e-5;
/// P4: runs a placement reconciler with the table's points frozen. Every
/// arc point named by an edge list (`owned`) keeps the uv and model point it
/// had before the pass: the table placed it on its edge (split_own_faces
/// phase 1) and no later rule may move it. The four placement passes
/// (incident sides, placement unify, dangling-end snap, corner snap) changed
/// 311 F1 members' covers by re-placing exactly those points (census auth23).
pub(super) fn with_table_points_frozen(
    owned: &rustc_hash::FxHashSet<((usize, u32), u64)>,
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
    pass: impl FnOnce(&mut BTreeMap<(usize, u32), Vec<FaceArc>>),
) {
    super::witness::event("ran", "with_table_points_frozen"); // @witness(ran.with_table_points_frozen)
    let mut saved: Vec<((usize, u32), usize, usize, u64, [f64; 2], [f64; 3])> = Vec::new();
    for (face, arcs) in out.iter() {
        for (a, arc) in arcs.iter().enumerate() {
            if arc.ids.len() != arc.points.len() || arc.canonical.len() != arc.points.len() {
                continue;
            }
            for (k, id) in arc.ids.iter().enumerate() {
                if owned.contains(&(*face, *id)) {
                    saved.push((*face, a, k, *id, arc.points[k], arc.canonical[k]));
                }
            }
        }
    }
    pass(out);
    let mut restored = 0u64;
    for (face, a, k, id, uv, model) in saved {
        let Some(arc) = out.get_mut(&face).and_then(|arcs| arcs.get_mut(a)) else {
            continue;
        };
        if arc.ids.get(k) != Some(&id) || k >= arc.points.len() || k >= arc.canonical.len() {
            continue;
        }
        if arc.points[k] != uv || arc.canonical[k] != model {
            arc.points[k] = uv;
            arc.canonical[k] = model;
            restored += 1;
        }
    }
    super::witness::event_by("cover", "table_point_restored", restored); // @witness(cover.table_point_restored)
}

/// Shared identities (seeds, triple points, arc points) whose model points
/// coincide to rounding (the identity band (`incidence::same_point`)) on the final face arcs
/// are one point: every face's copy is renamed to one representative (a
/// seed before a triple point before an arc point, then the smallest id) and
/// takes its model point. Rewritten on every face at once, so no face keeps
/// a second name (corner_fl m009: arcs 0x29, 0x2a and 0x2d end at one point
/// under three ids and faces 20 and 52 never pair there). Authored vertices
/// are left to `snap_arc_points_onto_corners`.
pub(super) fn unify_coincident_shared_points(
    owned: &rustc_hash::FxHashSet<u64>,
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
) {
    super::witness::event("ran", "unify_coincident_shared_points"); // @witness(ran.unify_coincident_shared_points)
    let mut places: rustc_hash::FxHashMap<u64, [f64; 3]> = rustc_hash::FxHashMap::default();
    for arcs in out.values() {
        for arc in arcs {
            for (id, model) in arc.ids.iter().zip(&arc.canonical) {
                if super::nassemble::is_shared_identity(*id) {
                    places.entry(*id).or_insert(*model);
                }
            }
        }
    }
    let mut keys: Vec<u64> = Vec::with_capacity(places.len());
    let mut coords: Vec<[f64; 3]> = Vec::with_capacity(places.len());
    for (&k, &p) in &places {
        keys.push(k);
        coords.push(p);
    }
    let mut parent: Vec<usize> = (0..keys.len()).collect();
    let mut cluster_box: Vec<([f64; 3], [f64; 3])> = coords.iter().map(|&p| (p, p)).collect();
    // Only exactly coincident names collapse (1e-9 of scale). Two names
    // within the band but not exact are two points the table kept apart;
    // merging them here would also move each without its uv.
    let coincide = |p: [f64; 3], q: [f64; 3]| super::incidence::exact_at(&[p, q]);
    // the band cell x 1e-3 = 1e-9 x (1 + max abs x)
    let cell = (1.0e-3 * same_point_cell(coords.iter())).max(1.0e-12);
    // Tilted-axis 1D sort-and-sweep: `cell` upper-bounds `coincide(p, q)` for
    // every pair, and Cauchy-Schwarz guarantees |p.d - q.d| <= ||p - q||.
    const SWEEP_DIR: [f64; 3] = [0.8023039618207144, 0.4958511160448078, 0.3323251789861733];
    let sweep_tol = cell * (1.0 + 1.0e-9) + 1.0e-15;
    let mut swept: Vec<(f64, usize)> = coords
        .iter()
        .enumerate()
        .map(|(i, p)| {
            (
                p[0] * SWEEP_DIR[0] + p[1] * SWEEP_DIR[1] + p[2] * SWEEP_DIR[2],
                i,
            )
        })
        .collect();
    swept.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for a_idx in 0..swept.len() {
        let (ti, i) = swept[a_idx];
        let p = coords[i];
        let limit = ti + sweep_tol;
        for &(tj, j) in &swept[a_idx + 1..] {
            if tj > limit {
                break;
            }
            let q = coords[j];
            let dx = p[0] - q[0];
            if dx.abs() > cell {
                continue;
            }
            let dy = p[1] - q[1];
            if dy.abs() > cell {
                continue;
            }
            let dz = p[2] - q[2];
            if dz.abs() > cell {
                continue;
            }
            let gap = (dx * dx + dy * dy + dz * dz).sqrt();
            if gap <= coincide(p, q) {
                // Never merge an artificial border-split spike tip (kind 2) onto a
                // non-spike point (e.g. its own base on a tiny face at large coordinates),
                // while still merging coincident spike tips with each other.
                if (super::identity_census::id_kind(keys[i]) == 2)
                    != (super::identity_census::id_kind(keys[j]) == 2)
                {
                    continue;
                }
                let a = census_root(&mut parent, i);
                let b = census_root(&mut parent, j);
                if a != b {
                    let merged = merge_point_boxes(cluster_box[a], cluster_box[b]);
                    let max_diag = 2.0 * super::incidence::exact_at(&[merged.0, merged.1]);
                    if point_box_diag(merged) > max_diag {
                        super::witness::event("cover", "shared_point_weld_chain_refused"); // @witness(cover.shared_point_weld_chain_refused)
                        continue;
                    }
                    parent[a] = b;
                    cluster_box[b] = merged;
                }
            }
        }
    }
    // The table's name wins a coincident group (P4: an overlay node the
    // table kept over a seed was renamed back to the seed here, chassis
    // 0x369), then a seed before a triple point before an arc point.
    let rank = |id: u64| -> (u8, u8, u64) {
        let kind = match identity_kind(id) {
            "seed" => 0,
            "triple" => 1,
            _ => 2,
        };
        (u8::from(!owned.contains(&id)), kind, id)
    };
    let mut rep_idx: Vec<usize> = vec![usize::MAX; keys.len()];
    for (i, &key) in keys.iter().enumerate() {
        let r = census_root(&mut parent, i);
        let cur = rep_idx[r];
        if cur == usize::MAX || rank(key) < rank(keys[cur]) {
            rep_idx[r] = i;
        }
    }
    let mut rename: rustc_hash::FxHashMap<u64, (u64, [f64; 3])> = rustc_hash::FxHashMap::default();
    for (i, &key) in keys.iter().enumerate() {
        let r = census_root(&mut parent, i);
        let ri = rep_idx[r];
        let rep = keys[ri];
        if rep != key {
            rename.insert(key, (rep, coords[ri]));
        }
    }
    if rename.is_empty() {
        return;
    }
    super::witness::event_by("cover", "coincident_point_renamed", rename.len() as u64); // @witness(cover.coincident_point_renamed)
    if super::provenance::on() {
        for (old, (rep, _)) in &rename {
            let rep = *rep;
            super::provenance::note(*old, || {
                format!("unify_coincident_shared_points: renamed to {rep:#x} (exact)")
            });
        }
    }
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            for index in 0..arc.ids.len() {
                if let Some((rep, model)) = rename.get(&arc.ids[index]) {
                    arc.ids[index] = *rep;
                    if let Some(slot) = arc.canonical.get_mut(index) {
                        *slot = *model;
                    }
                }
            }
            // A rename can make two neighbours one point: keep one.
            let mut index = 1;
            while index < arc.ids.len() {
                if arc.ids[index] == arc.ids[index - 1] && arc.ids.len() > 2 {
                    arc.ids.remove(index);
                    arc.points.remove(index);
                    arc.canonical.remove(index);
                } else {
                    index += 1;
                }
            }
        }
    }
}

/// LOOK_CURVED_CHORD: the interior of an edge-side arc along a curved
/// authored edge E, exact on E. Each interior point's edge-side uv is put on
/// its square side and evaluated on the edge-side face (the point of E); its
/// host uv is the verified inversion of that point from the march's host uv.
/// `None` (keep the chord) when E is straight to S9a, the side is not a
/// square side, or any inversion misses.
#[allow(clippy::type_complexity)]
/// Inserts every named point lying exactly on E (the edge-side face's
/// `side`, within the identity band) strictly between the chord's
/// ends into the kept polyline (host uv, edge uv, model, id), ordered by its
/// parameter along E.
#[allow(clippy::type_complexity)]
/// The fixed parameter of domain side `side` (0: u low, 1: u high, 2: v
/// low, 3: v high), on the surface's own domain rather than the unit square.
pub(super) fn side_parameter(domain: UvDomain, side: usize) -> f64 {
    match side {
        0 => domain.u[0],
        1 => domain.u[1],
        2 => domain.v[0],
        _ => domain.v[1],
    }
}

pub(super) fn insert_named_on_edge(
    host: &SharedSurface,
    edge: &SharedSurface,
    side: usize,
    chord: &mut (Vec<[f64; 2]>, Vec<[f64; 2]>, Vec<[f64; 3]>, Vec<u64>),
    named: impl Iterator<Item = (u64, [f64; 3])>,
) {
    use truck_geometry::prelude::SearchNearestParameter;
    let (host_uv, edge_uv, models, kept) = chord;
    let n = models.len();
    if n < 2 {
        return;
    }
    let along = if side < 2 { 1 } else { 0 };
    let fixed = side_parameter(edge.domain(), side);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for m in models.iter() {
        for k in 0..3 {
            lo[k] = lo[k].min(m[k] - 1.0e-3);
            hi[k] = hi[k].max(m[k] + 1.0e-3);
        }
    }
    let (w0, w1) = (edge_uv[0][along], edge_uv[n - 1][along]);
    let (wmin, wmax) = (w0.min(w1), w0.max(w1));
    let mut added = 0u64;
    for (id, p) in named {
        if kept.contains(&id) || !(0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k]) {
            continue;
        }
        let hint = edge_uv
            .iter()
            .min_by(|a, b| {
                let da = edge.subs(a[0], a[1]);
                let db = edge.subs(b[0], b[1]);
                let d =
                    |q: Point3| (q.x - p[0]).powi(2) + (q.y - p[1]).powi(2) + (q.z - p[2]).powi(2);
                d(da).total_cmp(&d(db))
            })
            .copied()
            .unwrap_or(edge_uv[0]);
        let point = Point3::new(p[0], p[1], p[2]);
        let Some((u, v)) = edge.search_nearest_parameter(point, Some((hint[0], hint[1])), 20)
        else {
            continue;
        };
        let mut uv = [u, v];
        uv[1 - along] = fixed;
        let w = uv[along];
        if !(w > wmin && w < wmax) {
            continue;
        }
        let q = edge.subs(uv[0], uv[1]);
        if ((q.x - p[0]).powi(2) + (q.y - p[1]).powi(2) + (q.z - p[2]).powi(2)).sqrt()
            > same_point(&[p])
        {
            continue;
        }
        let at = (1..edge_uv.len()).find(|&i| {
            let (a, b) = (edge_uv[i - 1][along], edge_uv[i][along]);
            (a.min(b)..=a.max(b)).contains(&w)
        });
        let Some(at) = at else {
            continue;
        };
        let h = host_uv[at - 1];
        let Some((hu, hv)) = host.search_nearest_parameter(point, Some((h[0], h[1])), 20) else {
            continue;
        };
        let r = host.subs(hu, hv);
        if ((r.x - p[0]).powi(2) + (r.y - p[1]).powi(2) + (r.z - p[2]).powi(2)).sqrt()
            > same_point(&[p])
        {
            continue;
        }
        host_uv.insert(at, [hu, hv]);
        edge_uv.insert(at, uv);
        models.insert(at, p);
        kept.insert(at, id);
        added += 1;
    }
    super::witness::event_by("cover", "edge_seed_inserted", added); // @witness(cover.edge_seed_inserted)
}

/// The host copy of an edge run from the frozen edge list (P2, I6): the run's
/// two end ids and canonical points stay; between them come E's list points
/// strictly inside the run's parameter span, ordered along the run, each
/// placed on the host by the host surface's inversion (hinted by the nearest
/// marched point, verified to E's band) and on the edge-side face at E's
/// exact side uv. `None` when E cannot be identified in 3D or a point does
/// not invert (the caller keeps its own reconstruction).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn table_edge_chord(
    incidence: &super::incidence::Incidence,
    lists: &super::incidence::EdgeLists,
    partner: (usize, u32),
    host_surface: Option<&SharedSurface>,
    host_points: &[[f64; 2]],
    edge_points: &[[f64; 2]],
    canonical: &[[f64; 3]],
    ids: &[u64],
) -> Option<(Vec<[f64; 2]>, Vec<[f64; 2]>, Vec<[f64; 3]>, Vec<u64>)> {
    use truck_geometry::prelude::SearchNearestParameter;
    let n = ids.len();
    if n < 2 || host_points.len() != n || edge_points.len() != n || canonical.len() != n {
        return None;
    }
    let host_surface = host_surface?;
    let (a, b) = (canonical[0], canonical[n - 1]);
    let gap = |p: [f64; 3], q: [f64; 3]| {
        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    };
    // E: the edge-side face's own edge holding both ends and the middle
    let region = incidence.region(partner)?;
    let (key, curve) = region.edges().iter().find_map(|(key, _)| {
        let curve = incidence.edge(*key)?;
        if !curve.may_reach(a) || !curve.may_reach(b) {
            return None;
        }
        let band = curve.band();
        let on = |p: [f64; 3], slack: f64| curve.project(p).gap <= slack;
        (on(a, band) && on(b, band) && on(canonical[n / 2], band.max(super::incidence::SAMPLE_SAG)))
            .then_some((*key, curve))
    })?;
    let band = curve.band();
    let (ta, tb) = (curve.project(a).t, curve.project(b).t);
    let (lo, hi) = (ta.min(tb), ta.max(tb));
    let mut inside: Vec<super::incidence::EdgePoint> = lists
        .points(key)
        .iter()
        .filter(|q| q.t > lo && q.t < hi && gap(q.point, a) > band && gap(q.point, b) > band)
        .copied()
        .collect();
    if ta > tb {
        inside.reverse();
    }
    let mut host_uv = vec![host_points[0]];
    let mut edge_uv = vec![edge_points[0]];
    let mut models = vec![a];
    let mut kept = vec![ids[0]];
    for q in inside {
        // hint: the marched point nearest in 3D
        let nearest = (0..n)
            .min_by(|&i, &j| gap(canonical[i], q.point).total_cmp(&gap(canonical[j], q.point)))
            .unwrap_or(0);
        let hint = host_points[nearest];
        let target = Point3::new(q.point[0], q.point[1], q.point[2]);
        let (u, v) = host_surface.search_nearest_parameter(target, Some((hint[0], hint[1])), 20)?;
        let image = host_surface.subs(u, v);
        if gap([image.x, image.y, image.z], q.point) > band {
            return None;
        }
        host_uv.push([u, v]);
        edge_uv.push(curve.uv_on(partner.1, q.t)?);
        models.push(q.point);
        kept.push(q.id);
    }
    host_uv.push(host_points[n - 1]);
    edge_uv.push(edge_points[n - 1]);
    models.push(b);
    kept.push(ids[n - 1]);
    Some((host_uv, edge_uv, models, kept))
}

pub(super) fn exact_curved_chord(
    host: Option<&SharedSurface>,
    edge: Option<&SharedSurface>,
    host_points: &[[f64; 2]],
    edge_points: &[[f64; 2]],
    side: Option<usize>,
    canonical: &[[f64; 3]],
    ids: &[u64],
) -> Option<(Vec<[f64; 2]>, Vec<[f64; 2]>, Vec<[f64; 3]>, Vec<u64>)> {
    use truck_geometry::prelude::SearchNearestParameter;
    let (host, edge, side) = (host?, edge?, side?);
    let n = ids.len();
    if n <= 2 || host_points.len() != n || edge_points.len() != n || canonical.len() != n {
        return None;
    }
    let (a, b) = (canonical[0], canonical[n - 1]);
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let d2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if !(d2 > 0.0) {
        return None;
    }
    let off_chord = |p: [f64; 3]| {
        let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / d2)
            .clamp(0.0, 1.0);
        ((p[0] - a[0] - t * d[0]).powi(2)
            + (p[1] - a[1] - t * d[1]).powi(2)
            + (p[2] - a[2] - t * d[2]).powi(2))
        .sqrt()
    };
    // A straight E collapses to its ends only when the host's uv chord IS
    // the 3D chord: on a non-affine host chart (a cap triangle with curved
    // rim sides) the uv segment between the ends bows off E (gridshell
    // capcut_flat_bare: 0.125 mm at the midpoint, the cutter line then met
    // the inner rim at an unnamed vertex).
    let bows = {
        let (ua, ub) = (host_points[0], host_points[n - 1]);
        let mid = host.subs(0.5 * (ua[0] + ub[0]), 0.5 * (ua[1] + ub[1]));
        let chord_mid = [
            0.5 * (a[0] + b[0]),
            0.5 * (a[1] + b[1]),
            0.5 * (a[2] + b[2]),
        ];
        ((mid.x - chord_mid[0]).powi(2)
            + (mid.y - chord_mid[1]).powi(2)
            + (mid.z - chord_mid[2]).powi(2))
        .sqrt()
            > same_point(&[chord_mid])
    };
    if !bows
        && !canonical[1..n - 1]
            .iter()
            .any(|p| off_chord(*p) > same_point(&[*p]))
    {
        return None;
    }
    super::witness::event_if("cover", "edge_chord_chart_bow", bows); // @witness(cover.edge_chord_chart_bow)
    let mut host_uv = vec![host_points[0]];
    let mut edge_uv = vec![edge_points[0]];
    let mut models = vec![a];
    let mut kept = vec![ids[0]];
    let side_value = side_parameter(edge.domain(), side);
    for i in 1..n - 1 {
        let mut uv = edge_points[i];
        uv[usize::from(side >= 2)] = side_value;
        let p = edge.subs(uv[0], uv[1]);
        let model = [p.x, p.y, p.z];
        let last = models[models.len() - 1];
        let step = ((model[0] - last[0]).powi(2)
            + (model[1] - last[1]).powi(2)
            + (model[2] - last[2]).powi(2))
        .sqrt();
        if step <= same_point(&[model]) {
            continue;
        }
        let hint = (host_points[i][0], host_points[i][1]);
        let (u, v) = host.search_nearest_parameter(p, Some(hint), 20)?;
        let q = host.subs(u, v);
        let miss = ((q.x - p.x).powi(2) + (q.y - p.y).powi(2) + (q.z - p.z).powi(2)).sqrt();
        if miss > same_point(&[model]) {
            return None;
        }
        host_uv.push([u, v]);
        edge_uv.push(uv);
        models.push(model);
        kept.push(ids[i]);
    }
    host_uv.push(host_points[n - 1]);
    edge_uv.push(edge_points[n - 1]);
    models.push(b);
    kept.push(ids[n - 1]);
    Some((host_uv, edge_uv, models, kept))
}

/// One identity, one place per face. An identity is one point, so on one
/// face every placement of it should be a uv whose image is that point. A
/// trace arc can carry an identity it marched through at the tracer's uv while
/// another arc (an overlay imprint line, an exact chart) places it where the
/// surface actually realizes the point (corner_fl m015 face 19:26: seed 0x2a
/// at u 0.328651 on traced arc 2173, 1.45e-3 mm off its point, and at
/// u 0.328568 on the imprint line, exact; the arrangement minted a local
/// vertex where the two copies cross and R4 saw one cell with two partners).
/// A placement whose image misses the identity's point by more than S9a moves
/// to the nearest (in uv) placement on the same face that realizes it within
/// S9a. Placements that all realize the point (a seam carrying a vertex
/// twice) never move; with no realizing placement nothing moves.
/// Copies of one identity on one face closer than this in uv are one place
/// (H-3: rounding of one point reached along different curves, 1e-13
/// measured; a seam copy is a whole period away).
pub(super) fn unify_face_placements(
    surfaces: &BTreeMap<(usize, u32), SharedSurface>,
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
) {
    enum PlaceSlot {
        One(usize, usize, [f64; 2], [f64; 3]),
        Many(Vec<(usize, usize, [f64; 2], [f64; 3])>),
    }
    super::witness::event("ran", "unify_face_placements"); // @witness(ran.unify_face_placements)
    let trace = super::diag::on("LOOK_PLACEMENT_TRACE");
    let mut moved = 0u64;
    let mut unrealized = 0u64;
    let mut places: rustc_hash::FxHashMap<u64, PlaceSlot> = rustc_hash::FxHashMap::default();
    let mut updates: Vec<(usize, usize, [f64; 2])> = Vec::new();
    for (&face, arcs) in out.iter_mut() {
        let Some(surface) = surfaces.get(&face) else {
            continue;
        };
        let dom = surface.domain();
        let uv_span = (dom.u[1] - dom.u[0]).abs().max((dom.v[1] - dom.v[0]).abs());
        let one_place_uv =
            super::incidence::exact_uv_for_span(if uv_span > 0.0 { uv_span } else { 1.0 });
        let miss = |uv: [f64; 2], point: [f64; 3]| {
            let image = surface.subs(uv[0], uv[1]);
            ((image.x - point[0]).powi(2)
                + (image.y - point[1]).powi(2)
                + (image.z - point[2]).powi(2))
            .sqrt()
        };
        // id -> [(arc, index, uv, point)]; single-occurrence ids stay inline
        // without heap Vec allocation.
        places.clear();
        for (a, arc) in arcs.iter().enumerate() {
            if arc.canonical.len() != arc.points.len() || arc.ids.len() != arc.points.len() {
                continue;
            }
            if arc.is_border_split()
                || arc
                    .ids
                    .iter()
                    .any(|id| super::identity_census::id_kind(*id) == 2)
            {
                continue;
            }
            for (k, ((id, uv), point)) in arc
                .ids
                .iter()
                .zip(arc.points.iter())
                .zip(arc.canonical.iter())
                .enumerate()
            {
                match places.entry(*id) {
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        slot.insert(PlaceSlot::One(a, k, *uv, *point));
                    }
                    std::collections::hash_map::Entry::Occupied(mut slot) => match slot.get_mut() {
                        PlaceSlot::One(a0, k0, uv0, p0) => {
                            let first = (*a0, *k0, *uv0, *p0);
                            *slot.get_mut() = PlaceSlot::Many(vec![first, (a, k, *uv, *point)]);
                        }
                        PlaceSlot::Many(list) => list.push((a, k, *uv, *point)),
                    },
                }
            }
        }
        updates.clear();
        for (&id, slot) in &places {
            let PlaceSlot::Many(list) = slot else {
                continue;
            };
            let first = list[0].2;
            if list.iter().all(|entry| entry.2 == first) {
                continue;
            }
            let misses: Vec<f64> = list.iter().map(|entry| miss(entry.2, entry.3)).collect();
            if trace {
                let parts: Vec<String> = list
                    .iter()
                    .zip(misses.iter())
                    .map(|(entry, m)| {
                        format!(
                            "arc{}[{}] uv=({:.12},{:.12}) miss={:.3e}",
                            entry.0, entry.1, entry.2[0], entry.2[1], m
                        )
                    })
                    .collect();
                eprintln!(
                    "PLACEMENT face={}:{} id={id:#x} {}",
                    face.0,
                    face.1,
                    parts.join(" ")
                );
            }
            let realizing: Vec<usize> = (0..list.len())
                .filter(|&i| misses[i] <= same_point(&[list[i].3]))
                .collect();
            // One identity, one place on a face: copies that each realize
            // the point but differ in uv by rounding (a point on several
            // surfaces, reached along each curve through it) take the copy
            // that misses least. The arrangement compares coordinates
            // exactly, so three copies 1e-13 apart are three vertices and
            // the cells between them pair with nothing. Copies a period
            // apart (a seam) are different places and stay.
            if let Some(&rep) = realizing
                .iter()
                .min_by(|&&x, &&y| misses[x].total_cmp(&misses[y]))
            {
                let target = list[rep].2;
                for &i in &realizing {
                    let uv = list[i].2;
                    let gap = ((uv[0] - target[0]).powi(2) + (uv[1] - target[1]).powi(2)).sqrt();
                    if uv != target && gap <= one_place_uv {
                        updates.push((list[i].0, list[i].1, target));
                        moved += 1;
                        super::witness::event("cover", "one_place_unified");
                        // @witness(cover.one_place_unified)
                    }
                }
            }
            for i in 0..list.len() {
                if misses[i] <= same_point(&[list[i].3]) {
                    continue;
                }
                let uv = list[i].2;
                let best = realizing
                    .iter()
                    .copied()
                    .filter(|&j| {
                        // The same point: the identities' coordinates agree.
                        let (p, q) = (list[i].3, list[j].3);
                        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2))
                            .sqrt()
                            <= same_point(&[p, q])
                    })
                    .min_by(|&x, &y| {
                        let d = |j: usize| {
                            let w = list[j].2;
                            (w[0] - uv[0]).powi(2) + (w[1] - uv[1]).powi(2)
                        };
                        d(x).total_cmp(&d(y))
                    });
                match best {
                    Some(j) => {
                        updates.push((list[i].0, list[i].1, list[j].2));
                        moved += 1;
                        let (from, to, missed) = (list[i].2, list[j].2, misses[i]);
                        super::provenance::note(id, || {
                            format!("unify_face_placements: face {face:?} uv {from:?} -> {to:?} (missed its point by {missed:.3e})")
                        });
                    }
                    None => unrealized += 1,
                }
            }
        }
        for &(a, k, uv) in &updates {
            if let Some(slot) = arcs.get_mut(a).and_then(|arc| arc.points.get_mut(k)) {
                *slot = uv;
            }
        }
    }
    super::witness::event_by("cover", "placement_unified", moved); // @witness(cover.placement_unified)
    super::witness::event_by("cover", "placement_unrealized", unrealized); // @witness(cover.placement_unrealized)
}

/// The parameter `t` of the point of a face's uv side `uv_a -> uv_b` (the
/// image of an authored edge, curved or straight) nearest `model`, and that
/// distance: 64 samples, then golden section around the best. The one
/// point-to-edge-parameter primitive for curved edges (a chord ratio is the
/// edge's parameter only when the edge is a uniformly parameterized line).
pub(in crate::boolean) fn side_param<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    uv_a: [f64; 2],
    uv_b: [f64; 2],
    model: [f64; 3],
) -> (f64, f64) {
    let gap = |t: f64| {
        let p = surface.subs(
            uv_a[0] + t * (uv_b[0] - uv_a[0]),
            uv_a[1] + t * (uv_b[1] - uv_a[1]),
        );
        (p.x - model[0]).powi(2) + (p.y - model[1]).powi(2) + (p.z - model[2]).powi(2)
    };
    const SAMPLES: usize = 64;
    let step = 1.0 / SAMPLES as f64;
    let best = super::incidence::first_least_sample(SAMPLES, gap);
    let (mut lo, mut hi) = ((best - step).max(0.0), (best + step).min(1.0));
    (lo, hi) = super::incidence::golden_section(lo, hi, 80, &gap);
    let t = 0.5 * (lo + hi);
    (t, gap(t).sqrt())
}

/// The parameter overshoot past the unit square that is rounding: a march
/// clipped onto a face side lands a few ulps to 1e-9 outside it (corner_fl
/// m009 arc 0 on face 2:6 ends at v = 1 + 1e-9); left outside, the
/// arrangement drops the point's identity (a local fallback id) on that
/// face only.
pub(super) const ARC_UV_OVERSHOOT: f64 = 1.0e-8;

/// Places every arc point within `ARC_UV_OVERSHOOT` outside the face's
/// parameter domain on its boundary, on every face.
pub(super) fn clamp_arc_points_onto_domain(
    leaves: &[LeafSolid],
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
) {
    let mut clamped = 0u64;
    for (&face, arcs) in out.iter_mut() {
        let domain = face_uv_domain(leaves, face);
        for arc in arcs.iter_mut() {
            for point in arc.points.iter_mut() {
                let u_clamped =
                    UvDomain::clamp_axis_overshoot(point[0], domain.u, ARC_UV_OVERSHOOT);
                if u_clamped != point[0] {
                    point[0] = u_clamped;
                    clamped += 1;
                }
                let v_clamped =
                    UvDomain::clamp_axis_overshoot(point[1], domain.v, ARC_UV_OVERSHOOT);
                if v_clamped != point[1] {
                    point[1] = v_clamped;
                    clamped += 1;
                }
            }
        }
    }
    super::witness::event_by("cover", "arc_uv_clamped_onto_square", clamped); // @witness(cover.arc_uv_clamped_onto_square)
}

/// Unit-square specialization retained for unit tests without `LeafSolid` context.
#[cfg(test)]
pub(super) fn clamp_arc_points_onto_square(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    let mut clamped = 0u64;
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            for point in arc.points.iter_mut() {
                for value in point.iter_mut() {
                    let over = (-*value).max(*value - 1.0);
                    if over > 0.0 && over <= ARC_UV_OVERSHOOT {
                        *value = value.clamp(0.0, 1.0);
                        clamped += 1;
                    }
                }
            }
        }
    }
    super::witness::event_by("cover", "arc_uv_clamped_onto_square", clamped); // @witness(cover.arc_uv_clamped_onto_square)
}

/// LOOK_RECIPE_CENSUS (debug only, decides nothing): coincidences between
/// input leaves as R1 built them. Planar faces of different leaves on one
/// plane (normals parallel, offsets equal) with overlapping boxes, bucketed
/// by the largest distance of one face's vertices to the other's plane;
/// identical leaves; and authored vertices of one leaf lying on a planar
/// face plane of another inside its box. Prints RECIPECOPLANAR,
/// RECIPEDUP and RECIPEVERTEX lines and one RECIPECENSUS summary.
pub(super) fn recipe_census(leaves: &[LeafSolid]) {
    type P = [f64; 3];
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // (leaf, face, unit normal, offset, bbox lo, bbox hi, vertices)
    let mut planes: Vec<(usize, u32, P, f64, P, P, Vec<P>)> = Vec::new();
    let geom_extent = super::incidence::leaves_extent(leaves);
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        let vertices = boundary.vertices();
        for (face_index, face) in boundary.faces().iter().enumerate() {
            let points: Vec<P> = face
                .loop_()
                .iter()
                .filter_map(|&i| vertices.get(i).copied())
                .collect();
            if points.len() < 3 {
                continue;
            }
            let mut n = [0.0f64; 3];
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                n[0] += (a[1] - b[1]) * (a[2] + b[2]);
                n[1] += (a[2] - b[2]) * (a[0] + b[0]);
                n[2] += (a[0] - b[0]) * (a[1] + b[1]);
            }
            let len = dot(n, n).sqrt();
            if !(len > 0.0) {
                continue;
            }
            let n = [n[0] / len, n[1] / len, n[2] / len];
            let d = dot(n, points[0]);
            let flat_tol = super::incidence::ExactBand::from_span(geom_extent)
                .with_arithmetic(super::incidence::ArithmeticBound::of_coords(&points));
            let flat = points.iter().all(|p| (dot(n, *p) - d).abs() <= flat_tol);
            if !flat {
                continue;
            }
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for p in &points {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            planes.push((leaf_index, face_index as u32, n, d, lo, hi, points));
        }
    }
    let overlap = |alo: P, ahi: P, blo: P, bhi: P, pad: f64| {
        (0..3).all(|k| alo[k] <= bhi[k] + pad && blo[k] <= ahi[k] + pad)
    };
    let mut buckets = [0usize; 6]; // 0, <1e-12, <1e-9, <1e-6, <1e-3, (unused)
    let mut shown = 0usize;
    for i in 0..planes.len() {
        for j in i + 1..planes.len() {
            let (a, b) = (&planes[i], &planes[j]);
            if a.0 == b.0 {
                continue;
            }
            let c = dot(a.2, b.2);
            if c.abs() < 1.0 - 1.0e-12 {
                continue;
            }
            if !overlap(a.4, a.5, b.4, b.5, 1.0e-6) {
                continue;
            }
            let residual =
                b.6.iter()
                    .map(|p| (dot(a.2, *p) - a.3).abs())
                    .fold(0.0, f64::max);
            if residual > 1.0e-3 {
                continue;
            }
            let bucket = if residual == 0.0 {
                0
            } else if residual < 1.0e-12 {
                1
            } else if residual < 1.0e-9 {
                2
            } else if residual < 1.0e-6 {
                3
            } else {
                4
            };
            buckets[bucket] += 1;
            if shown < 400 {
                shown += 1;
                eprintln!(
                    "RECIPECOPLANAR {}:{} {}:{} facing={} residual={residual:e}",
                    a.0,
                    a.1,
                    b.0,
                    b.1,
                    if c > 0.0 { "same" } else { "opposite" }
                );
            }
        }
    }
    let mut duplicates = 0usize;
    for i in 0..leaves.len() {
        for j in i + 1..leaves.len() {
            if leaves[i].boundary().vertices() == leaves[j].boundary().vertices() {
                duplicates += 1;
                eprintln!("RECIPEDUP {i} {j}");
            }
        }
    }
    let mut on_plane = 0usize;
    let mut vertex_shown = 0usize;
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for (vertex_index, v) in leaf.boundary().vertices().iter().enumerate() {
            for plane in &planes {
                if plane.0 == leaf_index || !overlap(*v, *v, plane.4, plane.5, 1.0e-6) {
                    continue;
                }
                let gap = (dot(plane.2, *v) - plane.3).abs();
                if gap <= 1.0e-6 {
                    on_plane += 1;
                    if vertex_shown < 200 {
                        vertex_shown += 1;
                        eprintln!(
                            "RECIPEVERTEX {leaf_index}:v{vertex_index} on {}:{} gap={gap:e}",
                            plane.0, plane.1
                        );
                    }
                }
            }
        }
    }
    let _ = sub;
    eprintln!(
        "RECIPECENSUS planar_faces={} coplanar_pairs exact={} <1e-12={} <1e-9={} <1e-6={} <1e-3={} duplicate_leaves={duplicates} vertices_on_other_planes={on_plane}",
        planes.len(),
        buckets[0],
        buckets[1],
        buckets[2],
        buckets[3],
        buckets[4]
    );
}

/// Planar faces of DIFFERENT leaves that lie in one plane (normals parallel
/// to 1e-12, offsets equal to 1e-9 of the extent) with overlapping boxes:
/// coincident by construction. The recipe census found every such pair
/// exact or within 1 ulp, with nothing between 1e-9 and 1e-3, so this is a
/// clean separation. Keys are sorted (face, face).
pub(in crate::boolean) fn coplanar_face_pairs(
    leaves: &[LeafSolid],
) -> BTreeSet<((usize, u32), (usize, u32))> {
    if std::env::var_os("LOOK_PLANE_OF").is_none() {
        thread_local! {
            static MEMO: std::cell::RefCell<Option<(u64, std::rc::Rc<BTreeSet<((usize, u32), (usize, u32))>>)>> =
                const { std::cell::RefCell::new(None) };
        }
        let key = super::membership::leaf_set_key(leaves);
        if let Some(hit) = MEMO.with(|m| {
            m.borrow()
                .as_ref()
                .filter(|(k, _)| *k == key)
                .map(|(_, v)| v.clone())
        }) {
            super::witness::event_by("cover", "coplanar_face_pairs", hit.len() as u64);
            return (*hit).clone();
        }
        let computed = std::rc::Rc::new(compute_coplanar_face_pairs(leaves));
        MEMO.with(|m| *m.borrow_mut() = Some((key, computed.clone())));
        super::witness::event_by("cover", "coplanar_face_pairs", computed.len() as u64);
        return (*computed).clone();
    }
    let out = compute_coplanar_face_pairs(leaves);
    out
}

pub(super) fn compute_coplanar_face_pairs(
    leaves: &[LeafSolid],
) -> BTreeSet<((usize, u32), (usize, u32))> {
    type P = [f64; 3];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let geom_extent = super::incidence::leaves_extent(leaves);
    let mut planes: Vec<((usize, u32), P, f64, P, P, Vec<P>)> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let vertices = leaf.boundary().vertices();
        for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
            let points: Vec<P> = face
                .loop_()
                .iter()
                .filter_map(|&i| vertices.get(i).copied())
                .collect();
            if points.len() < 3 {
                continue;
            }
            let mut n = [0.0f64; 3];
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                n[0] += (a[1] - b[1]) * (a[2] + b[2]);
                n[1] += (a[2] - b[2]) * (a[0] + b[0]);
                n[2] += (a[0] - b[0]) * (a[1] + b[1]);
            }
            let len = dot(n, n).sqrt();
            if !(len > 0.0) {
                continue;
            }
            let mut n = [n[0] / len, n[1] / len, n[2] / len];
            // Canonical orientation, so both facings share one key.
            let flip = n
                .iter()
                .find(|c| c.abs() > 1.0e-9)
                .is_some_and(|c| *c < 0.0);
            if flip {
                n = [-n[0], -n[1], -n[2]];
            }
            let d = dot(n, points[0]);
            let flat_tol = super::incidence::ExactBand::from_span(geom_extent)
                .with_arithmetic(super::incidence::ArithmeticBound::of_coords(&points));
            if !points.iter().all(|p| (dot(n, *p) - d).abs() <= flat_tol)
                || !super::support_audit::net_on_plane(
                    leaves,
                    (leaf_index, face_index as u32),
                    n,
                    d,
                )
            {
                continue;
            }
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for p in &points {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            // Diagnostic: LOOK_PLANE_OF=leaf:face;... prints those planes.
            if let Ok(spec) = std::env::var("LOOK_PLANE_OF") {
                if spec
                    .split(';')
                    .any(|f| f == format!("{leaf_index}:{face_index}"))
                {
                    eprintln!(
                        "PLANEOF {leaf_index}:{face_index} n={n:?} d={d:e} lo={lo:?} hi={hi:?}"
                    );
                }
            }
            planes.push(((leaf_index, face_index as u32), n, d, lo, hi, points));
        }
    }
    let max_offset = planes.iter().map(|p| p.2.abs()).fold(0.0f64, f64::max);
    let offset_step = super::incidence::ExactBand::from_span(geom_extent)
        .with_arithmetic(super::incidence::ArithmeticBound::of_magnitude(max_offset))
        .max(1.0e-3); // H-3: minimum bucket offset grid step
    let mut buckets: BTreeMap<[i64; 4], Vec<usize>> = BTreeMap::new();
    for (index, plane) in planes.iter().enumerate() {
        let key = [
            (plane.1[0] * 1.0e6).round() as i64,
            (plane.1[1] * 1.0e6).round() as i64,
            (plane.1[2] * 1.0e6).round() as i64,
            (plane.2 / offset_step).round() as i64,
        ];
        buckets.entry(key).or_default().push(index);
    }
    let mut out = BTreeSet::new();
    for (index, a) in planes.iter().enumerate() {
        let base = [
            (a.1[0] * 1.0e6).round() as i64,
            (a.1[1] * 1.0e6).round() as i64,
            (a.1[2] * 1.0e6).round() as i64,
            (a.2 / offset_step).round() as i64,
        ];
        for dn0 in -1..=1 {
            for dn1 in -1..=1 {
                for dn2 in -1..=1 {
                    for doff in -1..=1 {
                        let probe = [base[0] + dn0, base[1] + dn1, base[2] + dn2, base[3] + doff];
                        let Some(members) = buckets.get(&probe) else {
                            continue;
                        };
                        for &j in members {
                            if j <= index {
                                continue;
                            }
                            let b = &planes[j];
                            if a.0 .0 == b.0 .0
                                || dot(a.1, b.1) < 1.0 - 1.0e-12 // H-3: dimensionless normal dot threshold
                                || !super::interact::leaves_interact(a.0 .0, b.0 .0)
                            {
                                continue;
                            }
                            let box_pts = [a.3, a.4, b.3, b.4];
                            let pad = super::incidence::BroadPhasePad::from_band_and_arith(
                                super::incidence::ExactBand::from_span(geom_extent)
                                    .with_arithmetic(super::incidence::ArithmeticBound::of_coords(
                                        &box_pts,
                                    ))
                                    .max(
                                        super::incidence::InputUncertainty::from_tau_in(1.0e-6) // H-3: bounded broadphase cushion
                                            .capped_by_feature(1.0e-6, 1.0e-6), // H-3: bounded broadphase cushion
                                    ),
                                super::incidence::ArithmeticBound::of_coords(&box_pts),
                            )
                            .as_f64();
                            if !(0..3).all(|k| a.3[k] <= b.4[k] + pad && b.3[k] <= a.4[k] + pad) {
                                continue;
                            }
                            let coplanar_tol =
                                (1.0e-12 * geom_extent.max(1.0e-12)) // H-3: exact-plane coplanarity below sub-nanometre slabs
                                    .max(
                                        super::incidence::ArithmeticBound::of_coords(&b.5).as_f64(),
                                    );
                            if b.5
                                .iter()
                                .all(|p| (dot(a.1, *p) - a.2).abs() <= coplanar_tol)
                            {
                                out.insert((a.0.min(b.0), a.0.max(b.0)));
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// The kind of an identity, for the census.
pub(super) fn identity_kind(id: u64) -> &'static str {
    if id < LOCAL_ID_BASE {
        "authored"
    } else if id < SHARED_ID_BASE {
        "local"
    } else if id < SHARED_ARC_BASE {
        "seed"
    } else if id < TRIPLE_POINT_BASE {
        "arc"
    } else if id < 0x8000_0000_0000_0000 {
        "triple"
    } else {
        "band"
    }
}

/// The census key of an identity: shared identities weld across leaves, so
/// they are global; every other identity is keyed by its leaf.
pub(super) fn census_key(leaf: usize, id: u64) -> (usize, u64) {
    if super::nassemble::is_shared_identity(id) {
        (usize::MAX, id)
    } else {
        (leaf, id)
    }
}

pub(super) fn census_root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// LOOK_IDENTITY_CENSUS (debug only, decides nothing): unions every
/// identity on the final face arcs, plus the authored vertices of those
/// faces, by model position, and reports point classes that carry more than
/// one identity where the assembly would not weld them (two shared ids, or a
/// shared id with a leaf id, or two ids of one leaf), and identities placed
/// at more than one point. Two tiers: rounding (1e-6 mm) and `tau_in`.
pub(super) fn identity_census(
    leaves: &[LeafSolid],
    tau_in: f64,
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
) {
    let gap = |a: [f64; 3], b: [f64; 3]| {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    let mut nodes: Vec<((usize, u64), [f64; 3], (usize, u32))> = Vec::new();
    for (&face, arcs) in out {
        for arc in arcs {
            for (id, model) in arc.ids.iter().zip(&arc.canonical) {
                nodes.push((census_key(face.0, *id), *model, face));
            }
        }
        if let Some(leaf) = leaves.get(face.0) {
            let vertices = leaf.boundary().vertices();
            if let Some(authored) = leaf.boundary().faces().get(face.1 as usize) {
                for &vertex in authored.loop_() {
                    if let Some(model) = vertices.get(vertex) {
                        nodes.push(((face.0, vertex as u64), *model, face));
                    }
                }
            }
        }
    }
    let mut places: BTreeMap<(usize, u64), [f64; 3]> = BTreeMap::new();
    let mut moved: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut moved_shown = 0;
    for (key, model, face) in &nodes {
        match places.get(key) {
            None => {
                places.insert(*key, *model);
            }
            Some(first) => {
                let distance = gap(*first, *model);
                if distance > 1.0e-6 {
                    *moved.entry(identity_kind(key.1)).or_default() += 1;
                    if moved_shown < 6 {
                        moved_shown += 1;
                        eprintln!(
                            "CENSUSMOVED key={}:{:#x} face={face:?} gap={distance:e}",
                            key.0 as i64, key.1
                        );
                    }
                }
            }
        }
    }
    let keys: Vec<(usize, u64)> = places.keys().copied().collect();
    for (tier, limit) in [("round", 1.0e-6_f64), ("tau", tau_in), ("vtau", tau_in)] {
        let mut parent: Vec<usize> = (0..keys.len()).collect();
        let cell = limit.max(1.0e-9);
        let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
        for (i, key) in keys.iter().enumerate() {
            // vtau: vertex-like identities only (no arc interior points, which
            // sit within a march step of their own seed by construction).
            if tier == "vtau" && identity_kind(key.1) == "arc" {
                continue;
            }
            let p = places[key];
            let c = [
                (p[0] / cell).floor() as i64,
                (p[1] / cell).floor() as i64,
                (p[2] / cell).floor() as i64,
            ];
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(list) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                            for &j in list {
                                if gap(places[&keys[j]], p) <= limit {
                                    let a = census_root(&mut parent, i);
                                    let b = census_root(&mut parent, j);
                                    if a != b {
                                        parent[a] = b;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            grid.entry(c).or_default().push(i);
        }
        let mut classes: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..keys.len() {
            let r = census_root(&mut parent, i);
            classes.entry(r).or_default().push(i);
        }
        let mut split = 0usize;
        let mut by_kinds: BTreeMap<String, usize> = BTreeMap::new();
        for members in classes.values() {
            if members.len() < 2 {
                continue;
            }
            let shared = members.iter().filter(|&&i| keys[i].0 == usize::MAX).count();
            let mut leaf_list: Vec<usize> = members
                .iter()
                .filter(|&&i| keys[i].0 != usize::MAX)
                .map(|&i| keys[i].0)
                .collect();
            let leaf_ids = leaf_list.len();
            leaf_list.sort_unstable();
            leaf_list.dedup();
            let two_in_one_leaf = leaf_ids > leaf_list.len();
            // Several leaf ids of different leaves at one point with no
            // shared id is two leaves' own vertices meeting: not a split.
            if shared < 2 && !two_in_one_leaf && !(shared == 1 && leaf_ids > 0) {
                continue;
            }
            split += 1;
            let mut kinds: Vec<&'static str> =
                members.iter().map(|&i| identity_kind(keys[i].1)).collect();
            kinds.sort_unstable();
            kinds.dedup();
            *by_kinds.entry(kinds.join("+")).or_default() += 1;
            let rendered: Vec<String> = members
                .iter()
                .map(|&i| {
                    if keys[i].0 == usize::MAX {
                        format!("S:{:#x}", keys[i].1)
                    } else {
                        format!("{}:{:#x}", keys[i].0, keys[i].1)
                    }
                })
                .collect();
            eprintln!("CENSUSCLASS tier={tier} keys={}", rendered.join(","));
        }
        eprintln!(
            "CENSUS tier={tier} ids={} split_classes={split} kinds={by_kinds:?}",
            keys.len()
        );
    }
    eprintln!("CENSUS moved={moved:?}");
}

/// Two producers can emit the same arc on one face (a border spike recorded
/// once per chord that meets it). An arc whose identity sequence equals an
/// earlier arc's, either way round, is the same curve on that face and is
/// kept once; otherwise its 1-cells are counted twice and never pair.
pub(super) fn drop_duplicate_arcs(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    super::witness::event("ran", "drop_duplicate_arcs"); // @witness(ran.drop_duplicate_arcs)
    let mut dropped = 0u64;
    for arcs in out.values_mut() {
        let mut seen: Vec<(Vec<u64>, Option<[f64; 2]>)> = Vec::new();
        // (kept index, a leaf the dropped arc crosses, the 1-cells it crosses it on)
        let mut merged: Vec<(usize, usize, Vec<(u64, u64)>)> = Vec::new();
        let mut keep = vec![true; arcs.len()];
        for (index, arc) in arcs.iter().enumerate() {
            let forward = arc.ids.clone();
            let mut backward = forward.clone();
            backward.reverse();
            let split_uv = arc.is_border_split().then(|| arc.points[0]);
            if let Some(first) = seen.iter().position(|(ids, uv)| {
                if *ids != forward && *ids != backward {
                    return false;
                }
                match (split_uv, *uv) {
                    (Some(a), Some(b)) => {
                        (a[0] - b[0]).abs() <= 1.0e-9 && (a[1] - b[1]).abs() <= 1.0e-9
                    }
                    (None, None) => true,
                    _ => false,
                }
            }) {
                dropped += 1;
                keep[index] = false;
                // The first arc with these ids is the kept copy.
                let kept = (0..index).filter(|&k| keep[k]).nth(first).unwrap_or(first);
                if let Some(leaf) = arc.partner {
                    let pairs = forward
                        .windows(2)
                        .map(|pair| (pair[0].min(pair[1]), pair[0].max(pair[1])))
                        .collect();
                    merged.push((kept, leaf, pairs));
                }
                // The dropped arc's own per-1-cell crossings carry over too:
                // the kept arc has the same 1-cells, so each entry applies
                // unchanged.
                for &(pair, leaf) in &arc.also {
                    merged.push((kept, leaf, vec![pair]));
                }
            } else {
                seen.push((forward, split_uv));
            }
        }
        for (kept, leaf, pairs) in merged {
            if let Some(arc) = arcs.get_mut(kept) {
                if arc.partner != Some(leaf) {
                    for pair in pairs {
                        if !arc.also.contains(&(pair, leaf)) {
                            arc.also.push((pair, leaf));
                        }
                    }
                }
            }
        }
        let mut position = 0;
        arcs.retain(|_| {
            let kept = keep[position];
            position += 1;
            kept
        });
    }
    if dropped > 0 {
        super::witness::event_by("cover", "duplicate_arc_dropped", dropped); // @witness(cover.duplicate_arc_dropped)
    }
}

/// An arc endpoint that lands on another arc's interior (a T-junction: three
/// leaves' curves meeting at one point on a face) is a vertex of the hit
/// arc too. The face's arrangement splits the hit arc there with a LOCAL
/// identity, while the hit arc's copy on its partner face is not split, so
/// the 1-cells never pair. The endpoint (its identity and model point) is
/// inserted into the hit arc on every face that carries that arc (same
/// origin), at the same segment and parameter (copies share point ids by
/// index).

/// Whether two arcs' partner faces are one plane by construction (tagged by
/// `coplanar_face_pairs`): on their common face they are one curve.
pub(super) fn partners_coplanar(
    coplanar: &BTreeSet<((usize, u32), (usize, u32))>,
    a: &FaceArc,
    b: &FaceArc,
) -> bool {
    match (a.origin, b.origin) {
        (Some((_, pa)), Some((_, pb))) => pa != pb && coplanar.contains(&(pa.min(pb), pa.max(pb))),
        _ => false,
    }
}

/// The gap, as a fraction of the hit segment's model length, at which an end
/// of one arc lies on another arc of the same face whose partner face is
/// tagged coplanar with its own: the two are one curve (the tag is the
/// incidence reason), so the gap is chord sag, the same ratio the coplanar
/// run merge allows (corner_rl m015 face 1:66: arc 737 against 0:255 ends at
/// seed 0x0a on arc 1209 against 25:23; the two zig-zag across each other
/// 24 times. corner_fl m015 face 5:10: arc 545 ends 1.1e-3 mm off arc 1991,
/// 3e-3 of its 0.39 mm segment).
pub(super) const COPLANAR_JOIN_RATIO: f64 = COPLANAR_RUN_RATIO;

pub(super) fn insert_arc_t_junctions(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    insert_arc_t_junctions_with(out, &BTreeSet::new());
}

pub(super) fn insert_arc_t_junctions_with(
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
    coplanar: &BTreeSet<((usize, u32), (usize, u32))>,
) {
    let tagged_trace = crate::boolean::diag::on("LOOK_COPLANAR_TJ_TRACE");
    let mut tagged_ids: BTreeSet<u64> = BTreeSet::new();
    // (origin, segment index, parameter, id, model), found per face.
    // (segment endpoint ids, parameter, id, model): copies of the hit arc
    // share point identities by index, so the segment is found by its ids.
    let mut inserts: Vec<(Option<usize>, (u64, u64), f64, u64, [f64; 3])> = Vec::new();
    let mut insert_keys: rustc_hash::FxHashSet<(Option<usize>, (u64, u64), u64)> =
        rustc_hash::FxHashSet::default();
    let is_spike_arc = |arc: &FaceArc| {
        arc.ids.last().is_some_and(|&id| {
            (SHARED_ARC_BASE..TRIPLE_POINT_BASE).contains(&id)
                && ((id >> 24) & 0x00ff_ffff) >= 0x00d0_0000
        })
    };
    let has_coplanar = !coplanar.is_empty();
    let mut arc_boxes: Vec<[f64; 4]> = Vec::new();
    for arcs in out.values() {
        if arcs.len() < 2 {
            continue;
        }
        arc_boxes.clear();
        arc_boxes.reserve(arcs.len());
        let mut face_bb = [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for arc in arcs {
            let mut bb = [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ];
            for p in &arc.points {
                bb[0] = bb[0].min(p[0]);
                bb[1] = bb[1].max(p[0]);
                bb[2] = bb[2].min(p[1]);
                bb[3] = bb[3].max(p[1]);
            }
            face_bb[0] = face_bb[0].min(bb[0]);
            face_bb[1] = face_bb[1].max(bb[1]);
            face_bb[2] = face_bb[2].min(bb[2]);
            face_bb[3] = face_bb[3].max(bb[3]);
            arc_boxes.push(bb);
        }
        let uv_span = (face_bb[1] - face_bb[0])
            .max(face_bb[3] - face_bb[2])
            .max(1.0);
        let uv_gap = super::incidence::exact_uv_for_span(uv_span);
        for (hit_index, hit) in arcs.iter().enumerate() {
            if hit.points.len() < 2 || is_spike_arc(hit) {
                continue;
            }
            let hbb = arc_boxes[hit_index];
            for (other_index, other) in arcs.iter().enumerate() {
                if other_index == hit_index {
                    continue;
                }
                let coplanar_pair = has_coplanar && partners_coplanar(coplanar, hit, other);
                let end_last = other.points.len().saturating_sub(1);
                let ends: &[usize] = if end_last == 0 { &[0] } else { &[0, end_last] };
                for &end in ends {
                    let (Some(&uv), Some(&id), Some(&model)) = (
                        other.points.get(end),
                        other.ids.get(end),
                        other.canonical.get(end),
                    ) else {
                        continue;
                    };
                    if !coplanar_pair
                        && (uv[0] < hbb[0] - uv_gap
                            || uv[0] > hbb[1] + uv_gap
                            || uv[1] < hbb[2] - uv_gap
                            || uv[1] > hbb[3] + uv_gap)
                    {
                        continue;
                    }
                    if hit.ids.contains(&id) {
                        continue;
                    }
                    for segment in 0..hit.points.len().saturating_sub(1) {
                        let (a, b) = (hit.points[segment], hit.points[segment + 1]);
                        if !coplanar_pair
                            && (uv[0] < a[0].min(b[0]) - uv_gap
                                || uv[0] > a[0].max(b[0]) + uv_gap
                                || uv[1] < a[1].min(b[1]) - uv_gap
                                || uv[1] > a[1].max(b[1]) + uv_gap)
                        {
                            continue;
                        }
                        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                        let length2 = dx * dx + dy * dy;
                        if !(length2 > 0.0) {
                            continue;
                        }
                        let t = ((uv[0] - a[0]) * dx + (uv[1] - a[1]) * dy) / length2;
                        // An end at a segment vertex is that vertex: within
                        // the weld gap of it in model space, the weld names
                        // them one point; past the gap it is a T-junction,
                        // however long the segment.
                        let model_length = {
                            let (ca, cb) =
                                (hit.canonical.get(segment), hit.canonical.get(segment + 1));
                            match (ca, cb) {
                                (Some(ca), Some(cb)) => ((cb[0] - ca[0]).powi(2)
                                    + (cb[1] - ca[1]).powi(2)
                                    + (cb[2] - ca[2]).powi(2))
                                .sqrt(),
                                _ => 0.0,
                            }
                        };
                        let weld_gap = super::incidence::arc_point_weld_gap(
                            model[0].abs().max(model[1].abs()).max(model[2].abs()),
                        );
                        let end_margin = if model_length > 0.0 {
                            (weld_gap / model_length).min(super::incidence::SAME_POINT)
                        } else {
                            super::incidence::SAME_POINT
                        };
                        if !(t > end_margin && t < 1.0 - end_margin) {
                            continue;
                        }
                        let gx = uv[0] - a[0] - t * dx;
                        let gy = uv[1] - a[1] - t * dy;
                        let gap2 = gx * gx + gy * gy;
                        if !coplanar_pair && gap2 > uv_gap * uv_gap {
                            continue;
                        }
                        let gap = gap2.sqrt();
                        let key = (hit.ids[segment], hit.ids[segment + 1]);
                        let tagged = gap > uv_gap
                            && coplanar_pair
                            && {
                                let (ca, cb) = (hit.canonical[segment], hit.canonical[segment + 1]);
                                let q = [
                                    ca[0] + t * (cb[0] - ca[0]),
                                    ca[1] + t * (cb[1] - ca[1]),
                                    ca[2] + t * (cb[2] - ca[2]),
                                ];
                                let model_gap = ((q[0] - model[0]).powi(2)
                                    + (q[1] - model[1]).powi(2)
                                    + (q[2] - model[2]).powi(2))
                                .sqrt();
                                if tagged_trace {
                                    eprintln!(
                                        "COPLANARTJ hit={:?} other={:?} id={id:#x} uv_gap={gap:e} model_gap={model_gap:e} segment={:e}",
                                        hit.origin, other.origin,
                                        ((cb[0] - ca[0]).powi(2) + (cb[1] - ca[1]).powi(2) + (cb[2] - ca[2]).powi(2)).sqrt()
                                    );
                                }
                                let segment_length = ((cb[0] - ca[0]).powi(2)
                                    + (cb[1] - ca[1]).powi(2)
                                    + (cb[2] - ca[2]).powi(2))
                                .sqrt();
                                model_gap <= COPLANAR_JOIN_RATIO * segment_length
                            };
                        let curve = hit.origin.map(|o| o.0);
                        if (gap <= uv_gap || tagged) && insert_keys.insert((curve, key, id)) {
                            if tagged {
                                super::witness::event("cover", "coplanar_t_junction"); // @witness(cover.coplanar_t_junction)
                                tagged_ids.insert(id);
                            }
                            inserts.push((curve, key, t, id, model));
                        }
                    }
                }
            }
        }
    }
    if inserts.is_empty() {
        return;
    }
    super::witness::event_by("cover", "arc_t_junction_inserted", inserts.len() as u64); // @witness(cover.arc_t_junction_inserted)
    let mut obligations: Vec<super::subdivision::Obligation> = inserts
        .into_iter()
        .map(
            |(curve, (from, to), t, id, model)| super::subdivision::Obligation {
                from,
                to,
                t,
                id,
                model,
                uv: BTreeMap::new(),
                curve,
                replaces: false,
            },
        )
        .collect();
    super::subdivision::close(out, &mut obligations);
    // A tagged junction's point was placed on the hit arc by its parameter,
    // chord sag away from where the other arc ends on the same face. One
    // identity is one place on a face: it takes the uv of the arc that ends
    // there (suspension_rear showed a 7e-4 uv split drops both arcs).
    if !tagged_ids.is_empty() {
        for arcs in out.values_mut() {
            let mut at_end: BTreeMap<u64, [f64; 2]> = BTreeMap::new();
            for arc in arcs.iter() {
                for end in [0usize, arc.ids.len().saturating_sub(1)] {
                    if let (Some(&id), Some(&uv)) = (arc.ids.get(end), arc.points.get(end)) {
                        if tagged_ids.contains(&id) {
                            at_end.entry(id).or_insert(uv);
                        }
                    }
                }
            }
            if at_end.is_empty() {
                continue;
            }
            for arc in arcs.iter_mut() {
                for (id, uv) in arc.ids.iter().zip(arc.points.iter_mut()) {
                    if let Some(place) = at_end.get(id) {
                        *uv = *place;
                    }
                }
            }
        }
    }
}

/// LOOK_COPY_AUDIT (debug only, decides nothing): every trace arc has a copy
/// on each of its two faces (the copy on F has origin (ordinal, P), the copy
/// on P has origin (ordinal, F)). One curve must carry one identity sequence
/// on both. Per stage, prints how many ordinals have both copies with
/// different id sets ("diverged") or a copy on one face only ("single"), and
/// the first few ordinals this stage newly diverged. At the last stage,
/// prints a COPYDIV line per diverged ordinal (the ids only one copy has).
pub(super) fn copy_audit(
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    stage: &str,
    diverged: &mut BTreeSet<usize>,
    last: bool,
) {
    // ordinal -> face -> (partner, id set)
    let mut copies: BTreeMap<usize, BTreeMap<(usize, u32), ((usize, u32), BTreeSet<u64>)>> =
        BTreeMap::new();
    for (&face, arcs) in out {
        for arc in arcs {
            let Some((ordinal, partner)) = arc.origin else {
                continue;
            };
            let entry = copies
                .entry(ordinal)
                .or_default()
                .entry(face)
                .or_insert_with(|| (partner, BTreeSet::new()));
            entry.1.extend(arc.ids.iter().copied());
        }
    }
    let mut now: BTreeSet<usize> = BTreeSet::new();
    let mut single = 0usize;
    let mut lines: Vec<String> = Vec::new();
    for (&ordinal, faces) in &copies {
        if faces.len() < 2 {
            single += 1;
            continue;
        }
        let mut sets = faces.iter();
        let (Some((fa, (_, a))), Some((fb, (_, b)))) = (sets.next(), sets.next()) else {
            continue;
        };
        if a != b {
            now.insert(ordinal);
            let only_a: Vec<String> = a.difference(b).map(|id| format!("{id:#x}")).collect();
            let only_b: Vec<String> = b.difference(a).map(|id| format!("{id:#x}")).collect();
            lines.push(format!(
                "ordinal={ordinal} faces={fa:?}/{fb:?} only_a={only_a:?} only_b={only_b:?}"
            ));
        }
    }
    let fresh: Vec<usize> = now.difference(diverged).copied().collect();
    let healed = diverged.difference(&now).count();
    eprintln!(
        "COPYAUDIT stage={stage} arcs={} diverged={} single={single} new={} healed={healed} new_examples={:?}",
        copies.len(),
        now.len(),
        fresh.len(),
        fresh.iter().take(6).collect::<Vec<_>>()
    );
    if last {
        for line in &lines {
            eprintln!("COPYDIV {line}");
        }
    }
    *diverged = now;
}

/// Identity by construction, step 1 (coplanar imprint): for each pair of
/// coplanar planar faces of different leaves (host H, guest G), every
/// authored edge of G is clipped exactly against H's convex polygon. A
/// clipped piece crossing H's interior (not along H's border) bounds G's
/// footprint on H and becomes a chord on H, partner G's leaf, from the seeds
/// at its two ends. The edge is known from R1; no march is needed
/// (drivetrain m014: leaf 3's cap-rim edge across leaf 2's coplanar wall
/// facets 2:0 and 2:4 was marched 0.7% of the way, so those facets were
/// never split at the rim). Pieces already carried by an arc are skipped.
/// The uv of `point` on a planar `face` whose authored chart is affine: the
/// map is fitted on three loop corners and must reproduce every corner to
/// 1e-9; the result is snapped onto 0/1 within 1e-9 and must lie in the unit
/// square. `None` for a non-planar face, a non-affine chart, or a point off
/// the face's plane by more than the identity band (`incidence::same_point`).
pub(in crate::boolean) fn affine_chart_uv(
    leaves: &[LeafSolid],
    face: (usize, u32),
    point: [f64; 3],
) -> Option<[f64; 2]> {
    type P = [f64; 3];
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: P, b: P| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let leaf = leaves.get(face.0)?;
    let uvs = authored_loop_uv(leaf, FaceRef::new(face.0, face.1))?;
    let vertices = leaf.boundary().vertices();
    let corners: Vec<P> = leaf
        .boundary()
        .faces()
        .get(face.1 as usize)?
        .loop_()
        .iter()
        .map(|&v| vertices.get(v).copied())
        .collect::<Option<Vec<_>>>()?;
    if corners.len() < 3 || corners.len() != uvs.len() {
        return None;
    }
    // The widest corner triangle at corner 0.
    let o = corners[0];
    let mut best = (1usize, 2usize, 0.0f64);
    for i in 1..corners.len() {
        for j in i + 1..corners.len() {
            let c = cross(sub(corners[i], o), sub(corners[j], o));
            if dot(c, c) > best.2 {
                best = (i, j, dot(c, c));
            }
        }
    }
    if !(best.2 > 0.0) {
        return None;
    }
    let (e1, e2) = (sub(corners[best.0], o), sub(corners[best.1], o));
    let normal = cross(e1, e2);
    let n2 = dot(normal, normal);
    // Barycentric-style coordinates of x in the (e1, e2) frame.
    let coords = |x: P| -> (f64, f64, f64) {
        let r = sub(x, o);
        let a = dot(cross(r, e2), normal) / n2;
        let b = dot(cross(e1, r), normal) / n2;
        let off = dot(r, normal) / n2.sqrt();
        (a, b, off)
    };
    let (u0, u1, u2) = (uvs[0], uvs[best.0], uvs[best.1]);
    let map = |a: f64, b: f64| {
        [
            u0[0] + a * (u1[0] - u0[0]) + b * (u2[0] - u0[0]),
            u0[1] + a * (u1[1] - u0[1]) + b * (u2[1] - u0[1]),
        ]
    };
    for (corner, uv) in corners.iter().zip(&uvs) {
        let (a, b, off) = coords(*corner);
        let m = map(a, b);
        if off.abs() > same_point(&[*corner])
            || (m[0] - uv[0]).abs() > 1.0e-9
            || (m[1] - uv[1]).abs() > 1.0e-9
        {
            return None;
        }
    }
    let (a, b, off) = coords(point);
    if off.abs() > same_point(&[point]) {
        return None;
    }
    let domain = face_uv_domain(leaves, face);
    let snap_axis = |value: f64, bounds: [f64; 2]| {
        if (value - bounds[0]).abs() <= 1.0e-9 {
            bounds[0]
        } else if (value - bounds[1]).abs() <= 1.0e-9 {
            bounds[1]
        } else {
            value
        }
    };
    let m = map(a, b);
    let uv = [snap_axis(m[0], domain.u), snap_axis(m[1], domain.v)];
    domain.contains(uv).then_some(uv)
}

/// Interior points of coplanar imprint chords whose host chart bows.
///
/// A straight guest side imprinted on a host with a non-affine chart (a cap
/// triangle with curved rim sides) is not the uv segment between its ends:
/// that segment bows off the 3D line (gridshell capcut_bare: 1.2 mm on the
/// outer cap, where it crossed the inner rim at an unnamed vertex). The
/// planning pass places points ON the line (named seeds on it, then
/// bisection until the chart's uv midpoint is within the identity band of
/// the 3D midpoint) and the guest's authored edge is split at the same ids on
/// every face of it. Opt-in (`LOOK_IMPRINT_BOW=1`): it fixes gridshell
/// capcut_bare but refuses hypercar brakes (R6), so it is not yet default.
#[derive(Default)]
pub(super) struct ImprintBow {
    /// (host, start id, end id) -> interior (id, host uv, model), in order.
    pub(super) chords: BTreeMap<((usize, u32), u64, u64), Vec<(u64, [f64; 2], [f64; 3])>>,
    /// The guest's authored edge -> the new interior points on it.
    pub(super) edges: BTreeMap<(usize, usize, usize), Vec<(u64, [f64; 3])>>,
}

/// Bisects the host chart's image of the 3D segment a-b until the chart's uv
/// midpoint lies within `tol` of the 3D midpoint; pushes the interior points
/// in order. `false` when an inversion misses the line (nothing usable).
#[allow(clippy::type_complexity)]
pub(super) fn imprint_bow_split(
    surface: &SharedSurface,
    a: (u64, [f64; 2], [f64; 3]),
    b: (u64, [f64; 2], [f64; 3]),
    tol: f64,
    depth: u32,
    next_id: &mut dyn FnMut() -> u64,
    out: &mut Vec<(u64, [f64; 2], [f64; 3])>,
) -> bool {
    use truck_geometry::prelude::SearchNearestParameter;
    let mid = [
        0.5 * (a.2[0] + b.2[0]),
        0.5 * (a.2[1] + b.2[1]),
        0.5 * (a.2[2] + b.2[2]),
    ];
    let uv = [0.5 * (a.1[0] + b.1[0]), 0.5 * (a.1[1] + b.1[1])];
    let gap = |q: Point3| {
        ((q.x - mid[0]).powi(2) + (q.y - mid[1]).powi(2) + (q.z - mid[2]).powi(2)).sqrt()
    };
    if gap(surface.subs(uv[0], uv[1])) <= tol || depth == 0 {
        return true;
    }
    let target = Point3::new(mid[0], mid[1], mid[2]);
    let Some((u, v)) = surface.search_nearest_parameter(target, Some((uv[0], uv[1])), 20) else {
        return false;
    };
    if gap(surface.subs(u, v)) > same_point(&[mid]) {
        return false;
    }
    let m = (next_id(), [u, v], mid);
    if !imprint_bow_split(surface, a, m, tol, depth - 1, next_id, out) {
        return false;
    }
    out.push(m);
    imprint_bow_split(surface, m, b, tol, depth - 1, next_id, out)
}

#[allow(clippy::too_many_arguments)]
/// The parameter intervals of segment `s0 -> s1` that lie strictly inside the
/// planar polygon `h` (unit normal `n`), off its border by more than `on`.
/// `h` may be non-convex; a stretch running along one of its sides is border,
/// not inside. Adjacent inside stretches are merged.
fn segment_inside_polygon(
    h: &[[f64; 3]],
    n: [f64; 3],
    s0: [f64; 3],
    s1: [f64; 3],
    on: f64,
) -> Vec<(f64, f64)> {
    type P = [f64; 3];
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: P, b: P| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let helper_axis = if n[0].abs() <= n[1].abs() && n[0].abs() <= n[2].abs() {
        [1.0, 0.0, 0.0]
    } else if n[1].abs() <= n[2].abs() {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let u = cross(n, helper_axis);
    let u_len = dot(u, u).sqrt();
    if !(u_len > 0.0) || h.len() < 3 {
        return Vec::new();
    }
    let u = [u[0] / u_len, u[1] / u_len, u[2] / u_len];
    let v = cross(n, u);
    let flat = |x: P| {
        let r = sub(x, h[0]);
        [dot(r, u), dot(r, v)]
    };
    let poly: Vec<[f64; 2]> = h.iter().map(|&x| flat(x)).collect();
    let (a, b) = (flat(s0), flat(s1));
    let d = [b[0] - a[0], b[1] - a[1]];
    let len2 = d[0] * d[0] + d[1] * d[1];
    let len = len2.sqrt();
    if !(len > on) {
        return Vec::new();
    }
    let cross2 = |p: [f64; 2], q: [f64; 2]| p[0] * q[1] - p[1] * q[0];
    let m = poly.len();
    let mut cuts = vec![0.0, 1.0];
    for j in 0..m {
        let (p, q) = (poly[j], poly[(j + 1) % m]);
        let e = [q[0] - p[0], q[1] - p[1]];
        let ap = [p[0] - a[0], p[1] - a[1]];
        let denom = cross2(d, e);
        if denom.abs() > 1.0e-12 * len * (e[0] * e[0] + e[1] * e[1]).sqrt() {
            let t = cross2(ap, e) / denom;
            let s = cross2(ap, d) / denom;
            let seg_tol = super::incidence::exact_uv_for_span(1.0);
            if (0.0..=1.0).contains(&t) && (-seg_tol..=1.0 + seg_tol).contains(&s) {
                cuts.push(t);
            }
        } else if cross2(ap, d).abs() <= on * len {
            // A side along the segment: its ends cut it.
            for end in [p, q] {
                let t = ((end[0] - a[0]) * d[0] + (end[1] - a[1]) * d[1]) / len2;
                if (0.0..=1.0).contains(&t) {
                    cuts.push(t);
                }
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|x, y| (*x - *y).abs() * len <= 0.1 * on);
    let off_border = |x: [f64; 2]| {
        (0..m).all(|j| {
            let (p, q) = (poly[j], poly[(j + 1) % m]);
            let e = [q[0] - p[0], q[1] - p[1]];
            let e2 = e[0] * e[0] + e[1] * e[1];
            let t = if e2 > 0.0 {
                (((x[0] - p[0]) * e[0] + (x[1] - p[1]) * e[1]) / e2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let c = [p[0] + t * e[0] - x[0], p[1] + t * e[1] - x[1]];
            (c[0] * c[0] + c[1] * c[1]).sqrt() > on
        })
    };
    let inside = |x: [f64; 2]| {
        let mut odd = false;
        for j in 0..m {
            let (p, q) = (poly[j], poly[(j + 1) % m]);
            if (p[1] > x[1]) != (q[1] > x[1]) {
                let at = p[0] + (x[1] - p[1]) / (q[1] - p[1]) * (q[0] - p[0]);
                if x[0] < at {
                    odd = !odd;
                }
            }
        }
        odd
    };
    let mut out: Vec<(f64, f64)> = Vec::new();
    for w in cuts.windows(2) {
        let (t0, t1) = (w[0], w[1]);
        if (t1 - t0) * len <= 0.1 * on {
            continue;
        }
        let mid = 0.5 * (t0 + t1);
        let x = [a[0] + mid * d[0], a[1] + mid * d[1]];
        if !(off_border(x) && inside(x)) {
            continue;
        }
        match out.last_mut() {
            Some(last) if (last.1 - t0).abs() * len <= 0.1 * on => last.1 = t1,
            _ => out.push((t0, t1)),
        }
    }
    out
}

pub(super) fn coplanar_imprint(
    leaves: &[LeafSolid],
    mut out: Option<&mut BTreeMap<(usize, u32), Vec<FaceArc>>>,
    bow: &mut ImprintBow,
    mut surfaces: Option<&mut BTreeMap<(usize, u32), SharedSurface>>,
    lists: Option<(&super::incidence::Incidence, &super::incidence::EdgeLists)>,
    replaceable: &BTreeSet<((usize, u32), usize)>,
    seeds: &[super::float_trace::EdgeFaceSeed],
    seed_ids: &BTreeMap<super::float_trace::SeedId, u64>,
    seed_models: &BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    overlay: Option<(
        &super::plane_consume::Plan,
        &super::realization::Realizations,
    )>,
) -> BTreeSet<((usize, u32), (usize, u32))> {
    let mut resolved: BTreeSet<((usize, u32), (usize, u32))> = BTreeSet::new();
    type P = [f64; 3];
    fn sub(a: P, b: P) -> P {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }
    fn dot(a: P, b: P) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }
    fn dist(a: P, b: P) -> f64 {
        dot(sub(a, b), sub(a, b)).sqrt()
    }
    let seed_models_list: Vec<P> = seeds.iter().map(|seed| seed.model).collect();
    let on = if seed_models_list.is_empty() {
        same_point_cell(seeds.iter().map(|seed| &seed.model))
    } else {
        super::incidence::exact_at(&seed_models_list)
    };
    let pairs = coplanar_face_pairs(leaves);
    if pairs.is_empty() {
        return resolved;
    }
    let mut on_face: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        for (face, _) in &seed.uv_incident {
            on_face.entry(*face).or_default().push(index);
        }
        on_face
            .entry((seed.id.other_leaf, seed.id.other_face))
            .or_default()
            .push(index);
    }
    let seed_at = |host: (usize, u32), point: P| -> Option<(u64, [f64; 2], P)> {
        if let Some(found) =
            overlay.and_then(|(plan, owned)| plan.lookup(owned, leaves, host, point))
        {
            return Some(found);
        }
        on_face
            .get(&host)?
            .iter()
            .find_map(|&index| {
                let seed = &seeds[index];
                let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                if dist(model, point) > on {
                    return None;
                }
                // An imprint end clipped at H's border lies on it by
                // construction: a coordinate within 1e-9 of 0 or 1 (either side)
                // is placed on the square side, or the arrangement keeps it
                // 1e-12 inside and never splits the border edge there
                // (suspension_rear m000: seed 0x11e at u = 1.2e-12 on 6:26).
                let uv = seed.uv_on(host)?;
                let snap = |value: f64| {
                    if value.abs() <= 1.0e-9 {
                        0.0
                    } else if (value - 1.0).abs() <= 1.0e-9 {
                        1.0
                    } else {
                        value
                    }
                };
                Some((*seed_ids.get(&seed.id)?, [snap(uv[0]), snap(uv[1])], model))
            })
            .or_else(|| {
                // A point on the host that no host-incident seed names: an
                // edge-edge contact (two authored edges crossing on the host's
                // border, e.g. the corners of a flush footprint; synthetic grid
                // ff_flush d = 0) keeps one seed, incident to the other leaf's
                // faces only. Its identity is that seed's; its host uv is the
                // host's affine chart at the seed's model point.
                let (id, model) = seeds.iter().find_map(|seed| {
                    let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                    (dist(model, point) <= on)
                        .then(|| seed_ids.get(&seed.id).map(|id| (*id, model)))?
                })?;
                let uv = affine_chart_uv(leaves, host, model)?;
                super::witness::event("cover", "coplanar_imprint_affine_end"); // @witness(cover.coplanar_imprint_affine_end)
                Some((id, uv, model))
            })
    };
    let polygon = |face: (usize, u32)| -> Option<Vec<P>> {
        let leaf = leaves.get(face.0)?;
        let vertices = leaf.boundary().vertices();
        leaf.boundary()
            .faces()
            .get(face.1 as usize)?
            .loop_()
            .iter()
            .map(|&v| vertices.get(v).copied())
            .collect()
    };
    let mut serial = 0usize;
    let mut added = 0u64;
    let mut missing = 0u64;
    for &(a, b) in &pairs {
        for (host, guest) in [(a, b), (b, a)] {
            let (Some(h), Some(g)) = (polygon(host), polygon(guest)) else {
                continue;
            };
            // The clip below keeps one interval inside H's outer polygon; a
            // hole in H would leave a chord across it, where H has no face.
            // Such a host is left to the marched trace, as a non-convex one is.
            if leaves[host.0].boundary().faces()[host.1 as usize].has_holes() {
                super::witness::event("cover", "imprint_holed_host_left_to_trace"); // @witness(cover.imprint_holed_host_left_to_trace)
                continue;
            }
            if h.len() < 3 || g.len() < 2 {
                continue;
            }
            let mut n = [0.0f64; 3];
            for i in 0..h.len() {
                let (p, q) = (h[i], h[(i + 1) % h.len()]);
                n[0] += (p[1] - q[1]) * (p[2] + q[2]);
                n[1] += (p[2] - q[2]) * (p[0] + q[0]);
                n[2] += (p[0] - q[0]) * (p[1] + q[1]);
            }
            let length = dot(n, n).sqrt();
            if !(length > 0.0) {
                continue;
            }
            let n = [n[0] / length, n[1] / length, n[2] / length];
            // All or nothing per footprint: a partly imprinted footprint
            // leaves a chord dangling inside H (a slit; suspension_rear m000
            // face 7:9).
            #[allow(clippy::type_complexity)]
            let mut pieces: Vec<(
                (u64, [f64; 2], P),
                (u64, [f64; 2], P),
                (usize, usize, usize),
            )> = Vec::new();
            let mut unresolved = false;
            for i in 0..g.len() {
                if let Some((plan, _)) = overlay {
                    let ring = leaves[guest.0].boundary().faces()[guest.1 as usize].loop_();
                    if plan.faces.contains(&host)
                        && !plan.boundary_side(guest, ring[i], ring[(i + 1) % ring.len()])
                    {
                        continue;
                    }
                }
                // A CURVED guest side is not its chord: the footprint is left
                // to the marched trace, whose two copies are one curve with
                // shared ids (audit 2026-11-22 #1: the chord replaced the
                // cap's copy of the inner rim, hypercar body/glazing R6).
                // `LOOK_IMPRINT_CURVED_CHORD=1` = old.
                {
                    let ring = leaves[guest.0].boundary().faces()[guest.1 as usize].loop_();
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    let face = &leaves[guest.0].boundary().faces()[guest.1 as usize];
                    if !crate::boolean::diag::on("LOOK_IMPRINT_CURVED_CHORD")
                        && super::plane_overlay::side_is_straight(
                            leaves,
                            guest,
                            face,
                            a.min(b),
                            a.max(b),
                        ) != Some(true)
                    {
                        super::witness::event("cover", "imprint_curved_side_left_to_trace"); // @witness(cover.imprint_curved_side_left_to_trace)
                        unresolved = true;
                        break;
                    }
                }
                let (s0, s1) = (g[i], g[(i + 1) % g.len()]);
                if dot(n, sub(s0, h[0])).abs() > on || dot(n, sub(s1, h[0])).abs() > on {
                    continue;
                }
                let d = sub(s1, s0);
                // Every stretch of the guest side strictly inside H (not on
                // its border) is one imprint; H need not be convex.
                for (t0, t1) in segment_inside_polygon(&h, n, s0, s1, on) {
                    let pa = [s0[0] + t0 * d[0], s0[1] + t0 * d[1], s0[2] + t0 * d[2]];
                    let pb = [s0[0] + t1 * d[0], s0[1] + t1 * d[1], s0[2] + t1 * d[2]];
                    if dist(pa, pb) <= on {
                        continue;
                    }
                    let (Some(start), Some(end)) = (seed_at(host, pa), seed_at(host, pb)) else {
                        missing += 1;
                        unresolved = true;
                        if crate::boolean::diag::on("LOOK_IMPRINT_TRACE") {
                            eprintln!(
                            "IMPRINTMISS host={host:?} guest={guest:?} a={pa:?} b={pb:?} found=({},{})",
                            seed_at(host, pa).is_some(),
                            seed_at(host, pb).is_some()
                        );
                            for seed in seeds {
                                let model =
                                    seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                                if dist(model, pa) <= 1.0e-3 || dist(model, pb) <= 1.0e-3 {
                                    eprintln!(
                                    "IMPRINTSEED id={:?} model={model:?} sid={:?} incident={:?}",
                                    seed_ids.get(&seed.id).map(|v| format!("{v:#x}")),
                                    seed.id,
                                    seed.uv_incident.iter().map(|(f, _)| *f).collect::<Vec<_>>()
                                );
                                }
                            }
                        }
                        continue;
                    };
                    if start.0 != end.0 {
                        let ring = leaves[guest.0].boundary().faces()[guest.1 as usize].loop_();
                        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                        pieces.push((start, end, (guest.0, a.min(b), a.max(b))));
                    }
                }
            }
            if unresolved || pieces.is_empty() {
                continue;
            }
            resolved.insert((host, guest));
            // Planning pass, P2 (table mode): the chord is
            // the guest edge's frozen list between its ends, the same points
            // and ids every copy of the edge carries; E's own faces are split
            // at them through `bow.edges`.
            if let (Some(surfaces), Some((incidence, lists))) = (surfaces.as_deref_mut(), lists) {
                if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(host) {
                    if let Ok(face) = face_surface(&leaves[host.0], FaceRef::new(host.0, host.1)) {
                        slot.insert(face.surface);
                    }
                }
                if let Some(surface) = surfaces.get(&host) {
                    for (start, end, edge) in &pieces {
                        let key = (host, start.0, end.0);
                        if bow.chords.contains_key(&key) {
                            continue;
                        }
                        let edge_key = super::incidence::EdgeKey::new(edge.0, edge.1, edge.2);
                        let Some(curve) = incidence.edge(edge_key) else {
                            continue;
                        };
                        let band = curve.band();
                        let (ta, tb) = (curve.project(start.2).t, curve.project(end.2).t);
                        let (lo, hi) = (ta.min(tb), ta.max(tb));
                        let mut inside: Vec<super::incidence::EdgePoint> = lists
                            .points(edge_key)
                            .iter()
                            .filter(|q| {
                                q.t > lo
                                    && q.t < hi
                                    && dist(q.point, start.2) > band
                                    && dist(q.point, end.2) > band
                            })
                            .copied()
                            .collect();
                        if ta > tb {
                            inside.reverse();
                        }
                        let mut interior: Vec<(u64, [f64; 2], P)> = Vec::new();
                        let mut ok = true;
                        for q in inside {
                            // the overlay's node at the point keeps its name
                            if let Some(node) = overlay
                                .and_then(|(plan, owned)| plan.lookup(owned, leaves, host, q.point))
                            {
                                if node.0 != start.0 && node.0 != end.0 {
                                    interior.push(node);
                                }
                                continue;
                            }
                            use truck_geometry::prelude::SearchNearestParameter;
                            let f = if hi > lo { (q.t - ta) / (tb - ta) } else { 0.5 };
                            let hint = [
                                start.1[0] + f * (end.1[0] - start.1[0]),
                                start.1[1] + f * (end.1[1] - start.1[1]),
                            ];
                            let Some((u, v)) = surface.search_nearest_parameter(
                                Point3::new(q.point[0], q.point[1], q.point[2]),
                                Some((hint[0], hint[1])),
                                20,
                            ) else {
                                ok = false;
                                break;
                            };
                            let r = surface.subs(u, v);
                            if dist([r.x, r.y, r.z], q.point) > band {
                                ok = false;
                                break;
                            }
                            interior.push((q.id, [u, v], q.point));
                        }
                        super::witness::event_if("cover", "imprint_from_table", ok); // @witness(cover.imprint_from_table)
                        if !ok || interior.is_empty() {
                            continue;
                        }
                        let list = bow.edges.entry(*edge).or_default();
                        for point in interior.iter().map(|p| (p.0, p.2)) {
                            if !list.iter().any(|existing| existing.0 == point.0) {
                                list.push(point);
                            }
                        }
                        bow.chords.insert(key, interior);
                    }
                }
            } else if let (Some(surfaces), true) = (
                surfaces.as_deref_mut(),
                crate::boolean::diag::on("LOOK_IMPRINT_BOW"),
            ) {
                if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(host) {
                    if let Ok(face) = face_surface(&leaves[host.0], FaceRef::new(host.0, host.1)) {
                        slot.insert(face.surface);
                    }
                }
                if let Some(surface) = surfaces.get(&host) {
                    for (start, end, edge) in &pieces {
                        let key = (host, start.0, end.0);
                        if bow.chords.contains_key(&key) {
                            continue;
                        }
                        let (pa, pb) = (start.2, end.2);
                        let mid = [
                            0.5 * (pa[0] + pb[0]),
                            0.5 * (pa[1] + pb[1]),
                            0.5 * (pa[2] + pb[2]),
                        ];
                        let q = surface
                            .subs(0.5 * (start.1[0] + end.1[0]), 0.5 * (start.1[1] + end.1[1]));
                        if dist([q.x, q.y, q.z], mid) <= on {
                            continue;
                        }
                        // The overlay's own nodes on the line, when it plans
                        // the host; otherwise the named seeds ON the line,
                        // strictly between the ends.
                        let planned = overlay.map(|(plan, owned)| {
                            let arc = plan.subdivide(owned, leaves, host, *start, *end);
                            (0..arc.ids.len())
                                .map(|k| (arc.ids[k], arc.points[k], arc.canonical[k]))
                                .collect::<Vec<_>>()
                        });
                        let d = sub(pb, pa);
                        let dd = dot(d, d);
                        let mut nodes: Vec<(f64, (u64, [f64; 2], P))> = Vec::new();
                        for seed in seeds {
                            let Some(&id) = seed_ids.get(&seed.id) else {
                                continue;
                            };
                            if id == start.0 || id == end.0 || nodes.iter().any(|n| n.1 .0 == id) {
                                continue;
                            }
                            let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                            let t = dot(sub(model, pa), d) / dd;
                            if !(1.0e-9..1.0 - 1.0e-9).contains(&t) {
                                continue;
                            }
                            let foot = [pa[0] + t * d[0], pa[1] + t * d[1], pa[2] + t * d[2]];
                            if dist(foot, model) > on {
                                continue;
                            }
                            let uv = seed.uv_on(host).or_else(|| {
                                use truck_geometry::prelude::SearchNearestParameter;
                                let hint = [
                                    start.1[0] + t * (end.1[0] - start.1[0]),
                                    start.1[1] + t * (end.1[1] - start.1[1]),
                                ];
                                let (u, v) = surface.search_nearest_parameter(
                                    Point3::new(model[0], model[1], model[2]),
                                    Some((hint[0], hint[1])),
                                    20,
                                )?;
                                let r = surface.subs(u, v);
                                (dist([r.x, r.y, r.z], model) <= on).then_some([u, v])
                            });
                            // The overlay names a point it has a node at: one
                            // point, one name (hypercar brakes: seed 0x20 beside
                            // the overlay's node at the same point, R6).
                            let named = overlay
                                .and_then(|(plan, owned)| plan.lookup(owned, leaves, host, model))
                                .or_else(|| uv.map(|uv| (id, uv, model)));
                            if let Some(node) = named {
                                if node.0 != start.0
                                    && node.0 != end.0
                                    && !nodes
                                        .iter()
                                        .any(|n| n.1 .0 == node.0 || dist(n.1 .2, node.2) <= on)
                                    && dist(node.2, pa) > on
                                    && dist(node.2, pb) > on
                                {
                                    nodes.push((t, node));
                                }
                            }
                        }
                        nodes.sort_by(|x, y| x.0.total_cmp(&y.0));
                        // Overlay nodes and named seeds together, ordered along
                        // the line (one id once).
                        for node in planned.unwrap_or_default() {
                            if node.0 == start.0
                                || node.0 == end.0
                                || dist(node.2, pa) <= on
                                || dist(node.2, pb) <= on
                            {
                                continue;
                            }
                            // An overlay node replaces a seed copy of its point.
                            nodes.retain(|n| n.1 .0 != node.0 && dist(n.1 .2, node.2) > on);
                            let t = dot(sub(node.2, pa), d) / dd;
                            nodes.push((t, node));
                        }
                        nodes.sort_by(|x, y| x.0.total_cmp(&y.0));
                        let mut chain = vec![*start];
                        chain.extend(nodes.into_iter().map(|n| n.1));
                        chain.push(*end);
                        let ordinal = 0x00c8_0000 + bow.chords.len() as u64;
                        let mut index = 0u64;
                        let mut next_id = || {
                            index += 1;
                            shared_arc_identity(ordinal, index)
                        };
                        let mut interior: Vec<(u64, [f64; 2], P)> = Vec::new();
                        let mut fresh: Vec<(u64, P)> = Vec::new();
                        let mut ok = true;
                        for (k, pair) in chain.windows(2).enumerate() {
                            if k > 0 {
                                interior.push(pair[0]);
                            }
                            let before = interior.len();
                            if !imprint_bow_split(
                                surface,
                                pair[0],
                                pair[1],
                                same_point(&[pa, pb]),
                                10,
                                &mut next_id,
                                &mut interior,
                            ) {
                                ok = false;
                                break;
                            }
                            fresh.extend(interior[before..].iter().map(|p| (p.0, p.2)));
                        }
                        if !ok {
                            super::witness::event("cover", "imprint_chart_bow_unplaced"); // @witness(cover.imprint_chart_bow_unplaced)
                            continue;
                        }
                        if fresh.is_empty() {
                            continue;
                        }
                        super::witness::event("cover", "imprint_chart_bow"); // @witness(cover.imprint_chart_bow)
                        super::witness::event_by("cover", "imprint_bow_points", fresh.len() as u64); // @witness(cover.imprint_bow_points)
                                                                                                     // Every interior point, named ones too: a seed on the
                                                                                                     // line that E's faces do not carry would be a vertex on
                                                                                                     // the host copy only (gridshell capcut: seed 0x215).
                        let list = bow.edges.entry(*edge).or_default();
                        for point in interior.iter().map(|p| (p.0, p.2)) {
                            if !list.iter().any(|existing| existing.0 == point.0) {
                                list.push(point);
                            }
                        }
                        bow.chords.insert(key, interior);
                    }
                }
            }
            let Some(out) = out.as_deref_mut() else {
                continue;
            };
            for (start, end, _) in pieces {
                let same_ends = |arc: &FaceArc| {
                    let ends = (arc.ids.first().copied(), arc.ids.last().copied());
                    ends == (Some(start.0), Some(end.0)) || ends == (Some(end.0), Some(start.0))
                };
                // A replaceable traced copy between the same ends gives way to
                // the exact chord.
                if let Some(arcs) = out.get_mut(&host) {
                    let before = arcs.len();
                    // Along the chord: every model point within the coplanar
                    // run ratio of the chord's length from the segment, capped
                    // at a bounded construction tolerance so wide chords never
                    // swallow distinct nearby arcs.
                    let chord = sub(end.2, start.2);
                    let chord2 = dot(chord, chord);
                    let tau_in = crate::boolean::incidence::default_scaled_tau_in();
                    let along = |arc: &FaceArc| {
                        let tol = (COPLANAR_RUN_RATIO * chord2.sqrt())
                            .min(tau_in.max(10.0 * same_point(&[start.2, end.2])));
                        let ends_match = match (arc.canonical.first(), arc.canonical.last()) {
                            (Some(&a), Some(&b)) => {
                                (dist(a, start.2) <= tol && dist(b, end.2) <= tol)
                                    || (dist(a, end.2) <= tol && dist(b, start.2) <= tol)
                            }
                            _ => false,
                        };
                        chord2 > 0.0
                            && ends_match
                            && arc.canonical.iter().all(|point| {
                                let t = (dot(sub(*point, start.2), chord) / chord2).clamp(0.0, 1.0);
                                let foot = [
                                    start.2[0] + t * chord[0],
                                    start.2[1] + t * chord[1],
                                    start.2[2] + t * chord[2],
                                ];
                                dist(*point, foot) <= tol
                            })
                    };
                    arcs.retain(|arc| {
                        !((same_ends(arc) || along(arc))
                            && arc
                                .origin
                                .is_some_and(|origin| replaceable.contains(&(host, origin.0))))
                    });
                    super::witness::event_by(
                        "cover",
                        "coplanar_imprint_replaced",
                        (before - arcs.len()) as u64,
                    ); // @witness(cover.coplanar_imprint_replaced)
                }
                let carried = out.get(&host).is_some_and(|arcs| {
                    arcs.iter().any(|arc| {
                        same_ends(arc)
                            || arc.ids.windows(2).any(|pair| {
                                (pair[0] == start.0 && pair[1] == end.0)
                                    || (pair[0] == end.0 && pair[1] == start.0)
                            })
                    })
                });
                if carried {
                    // The copy already carrying the pair reads the same
                    // subdivision E's faces were split at (one list, every
                    // copy: hypercar brakes face 0:1, ids 0x07-0x29 kept as
                    // one segment while leaf 14's faces took 0x5000c8..).
                    if let (Some(interior), Some(arcs)) =
                        (bow.chords.get(&(host, start.0, end.0)), out.get_mut(&host))
                    {
                        let mut spliced = 0u64;
                        for arc in arcs.iter_mut() {
                            let n = arc.ids.len().min(arc.points.len()).min(arc.canonical.len());
                            let Some(k) = (1..n).find(|&k| {
                                (arc.ids[k - 1] == start.0 && arc.ids[k] == end.0)
                                    || (arc.ids[k - 1] == end.0 && arc.ids[k] == start.0)
                            }) else {
                                continue;
                            };
                            let forward = arc.ids[k - 1] == start.0;
                            let mut chain: Vec<(u64, [f64; 2], P)> = interior.clone();
                            if !forward {
                                chain.reverse();
                            }
                            for (offset, point) in chain.into_iter().enumerate() {
                                arc.ids.insert(k + offset, point.0);
                                arc.points.insert(k + offset, point.1);
                                arc.canonical.insert(k + offset, point.2);
                            }
                            spliced += 1;
                        }
                        super::witness::event_by("cover", "imprint_bow_spliced", spliced);
                        // @witness(cover.imprint_bow_spliced)
                    }
                    continue;
                }
                serial += 1;
                added += 1;
                let bowed = bow.chords.get(&(host, start.0, end.0)).map(|interior| {
                    let mut chain = vec![start];
                    chain.extend(interior.iter().copied());
                    chain.push(end);
                    FaceArc {
                        points: chain.iter().map(|p| p.1).collect(),
                        ids: chain.iter().map(|p| p.0).collect(),
                        canonical: chain.iter().map(|p| p.2).collect(),
                        ..FaceArc::default()
                    }
                });
                let mut arc = match bowed {
                    Some(arc) => arc,
                    None => overlay
                        .map(|(plan, owned)| plan.subdivide(owned, leaves, host, start, end))
                        .unwrap_or_else(|| FaceArc {
                            points: vec![start.1, end.1],
                            ids: vec![start.0, end.0],
                            canonical: vec![start.2, end.2],
                            ..FaceArc::default()
                        }),
                };
                arc.partner = Some(guest.0);
                arc.origin = Some((0x00c0_0000 + serial, guest));
                out.entry(host).or_default().push(arc);
            }
        }
    }
    if out.is_some() {
        super::witness::event_by("cover", "coplanar_imprint_chord", added); // @witness(cover.coplanar_imprint_chord)
        super::witness::event_by("cover", "coplanar_imprint_no_seed", missing); // @witness(cover.coplanar_imprint_no_seed)
    }
    resolved
}

/// LOOK_IDENTITY_TABLE_AUDIT (debug only, decides nothing): identity-table
/// slice 1. Measures how today's scattered identity decisions would read as
/// one table: (1) seed merge classes, size and spread (largest member
/// distance); (2) classes with a member more than 1e-6 mm off another
/// member's straight authored edge while within tau_in of it (a corner snap
/// of two different points: corner_fl m009, suspension_rear m006);
/// (3) per face, shared identities used at two uv positions more than 1e-9
/// apart (one id, two places); (4) seeds within 1e-6 mm of an authored
/// vertex of another leaf (the R6 position weld). Prints IDTABLE lines.
pub(super) fn identity_table_audit(
    leaves: &[LeafSolid],
    seeds: &[super::float_trace::EdgeFaceSeed],
    seed_ids: &BTreeMap<super::float_trace::SeedId, u64>,
    seed_models: &BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
) {
    type P = [f64; 3];
    let dist =
        |a: P, b: P| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    // (1) classes
    let mut classes: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        if let Some(id) = seed_ids.get(&seed.id) {
            classes.entry(*id).or_default().push(index);
        }
    }
    let mut spread_bins = [0usize; 6]; // <=1e-9, <=1e-6, <=1e-4, <=1e-2, <=1e-1, >1e-1
    let mut multi = 0usize;
    let mut off_edge_classes = 0usize;
    let mut off_edge_examples: Vec<String> = Vec::new();
    let straight_segment = |edge: (usize, usize, usize)| -> Option<(P, P)> {
        let leaf = leaves.get(edge.0)?;
        let straight = leaf.boundary().faces().iter().any(|face| {
            let loop_ = face.loop_();
            let count = loop_.len();
            (0..count).any(|i| {
                let (x, y) = (loop_[i], loop_[(i + 1) % count]);
                ((x == edge.1 && y == edge.2) || (x == edge.2 && y == edge.1))
                    && matches!(
                        face.carriers().get(i),
                        Some(super::nary::CarrierClass::Line)
                    )
            })
        });
        if !straight {
            return None;
        }
        let vertices = leaf.boundary().vertices();
        Some((*vertices.get(edge.1)?, *vertices.get(edge.2)?))
    };
    let off_segment = |m: P, (p, q): (P, P)| {
        let e = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        let e2 = e[0] * e[0] + e[1] * e[1] + e[2] * e[2];
        if !(e2 > 0.0) {
            return dist(m, p);
        }
        let t = (((m[0] - p[0]) * e[0] + (m[1] - p[1]) * e[1] + (m[2] - p[2]) * e[2]) / e2)
            .clamp(0.0, 1.0);
        dist(m, [p[0] + t * e[0], p[1] + t * e[1], p[2] + t * e[2]])
    };
    for (id, members) in &classes {
        if members.len() < 2 {
            continue;
        }
        multi += 1;
        let mut spread = 0.0f64;
        for (i, &a) in members.iter().enumerate() {
            for &b in &members[i + 1..] {
                spread = spread.max(dist(seeds[a].model, seeds[b].model));
            }
        }
        let bin = [1.0e-9, 1.0e-6, 1.0e-4, 1.0e-2, 1.0e-1]
            .iter()
            .position(|limit| spread <= *limit)
            .unwrap_or(5);
        spread_bins[bin] += 1;
        // (2) a member off another member's straight edge (beyond rounding)
        let mut worst = 0.0f64;
        for &a in members {
            for &b in members {
                if a == b || seeds[a].id.edge_leaf == seeds[b].id.edge_leaf {
                    continue;
                }
                let edge = (
                    seeds[b].id.edge_leaf,
                    seeds[b].id.edge_lo,
                    seeds[b].id.edge_hi,
                );
                if let Some(segment) = straight_segment(edge) {
                    worst = worst.max(off_segment(seeds[a].model, segment));
                }
            }
        }
        if worst > same_point(&[seeds[members[0]].model]) {
            off_edge_classes += 1;
            if off_edge_examples.len() < 6 {
                off_edge_examples.push(format!("{id:#x}:off={worst:.3e}:spread={spread:.3e}"));
            }
        }
    }
    // (3) one id, two places
    let mut two_places = 0usize;
    let mut two_place_examples: Vec<String> = Vec::new();
    for (face, arcs) in out {
        let mut at: BTreeMap<u64, [f64; 2]> = BTreeMap::new();
        let mut flagged: BTreeSet<u64> = BTreeSet::new();
        for arc in arcs {
            for (id, uv) in arc.ids.iter().zip(arc.points.iter()) {
                if !super::nassemble::is_shared_identity(*id) {
                    continue;
                }
                match at.get(id) {
                    None => {
                        at.insert(*id, *uv);
                    }
                    Some(first) => {
                        let gap = (first[0] - uv[0]).hypot(first[1] - uv[1]);
                        if gap > 1.0e-9 && flagged.insert(*id) {
                            two_places += 1;
                            if two_place_examples.len() < 6 {
                                two_place_examples.push(format!("{face:?}:{id:#x}:{gap:.2e}"));
                            }
                        }
                    }
                }
            }
        }
    }
    // (4) seeds at another leaf's authored vertex
    let mut at_vertex = 0usize;
    for seed in seeds {
        let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
        let Some(leaf) = leaves.get(seed.id.other_leaf) else {
            continue;
        };
        if leaf
            .boundary()
            .vertices()
            .iter()
            .any(|v| dist(*v, model) <= same_point(&[model]))
        {
            at_vertex += 1;
        }
    }
    // (5) exact planar identity (theory Â§2.3): seeds of a straight edge
    // against an exactly planar facet are LPIs; their classes under exact
    // equality against today's classes.
    {
        use truck_certified::formal::implicit::{same_point, ImplicitPoint, Plane};
        let mut planes: BTreeMap<(usize, u32), Option<Plane>> = BTreeMap::new();
        let mut plane_of = |face: (usize, u32)| -> Option<Plane> {
            planes
                .entry(face)
                .or_insert_with(|| {
                    let leaf = leaves.get(face.0)?;
                    let vertices = leaf.boundary().vertices();
                    let loop_ = leaf.boundary().faces().get(face.1 as usize)?.loop_();
                    let points: Vec<P> = loop_
                        .iter()
                        .filter_map(|&v| vertices.get(v).copied())
                        .collect();
                    if points.len() < 3 {
                        return None;
                    }
                    // Three vertices spanning the largest triangle from the first.
                    let (a, mut best) = (points[0], (0usize, 0usize, 0.0f64));
                    for i in 1..points.len() {
                        for j in i + 1..points.len() {
                            let (u, w) = (
                                [
                                    points[i][0] - a[0],
                                    points[i][1] - a[1],
                                    points[i][2] - a[2],
                                ],
                                [
                                    points[j][0] - a[0],
                                    points[j][1] - a[1],
                                    points[j][2] - a[2],
                                ],
                            );
                            let c = [
                                u[1] * w[2] - u[2] * w[1],
                                u[2] * w[0] - u[0] * w[2],
                                u[0] * w[1] - u[1] * w[0],
                            ];
                            let area = c[0] * c[0] + c[1] * c[1] + c[2] * c[2];
                            if area > best.2 {
                                best = (i, j, area);
                            }
                        }
                    }
                    if best.2 == 0.0 {
                        return None;
                    }
                    let plane = Plane::through(a, points[best.0], points[best.1]);
                    // Exactly planar: every vertex on the plane.
                    let planar = points.iter().all(|&p| {
                        plane.side(&ImplicitPoint::Explicit(p))
                            == truck_certified::formal::exact::CertifiedSign::Zero
                    });
                    planar.then_some(plane)
                })
                .clone()
        };
        let mut lpis: Vec<(usize, ImplicitPoint, P)> = Vec::new();
        for (index, seed) in seeds.iter().enumerate() {
            let edge = (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi);
            let Some((p, q)) = straight_segment(edge) else {
                continue;
            };
            let Some(plane) = plane_of((seed.id.other_leaf, seed.id.other_face)) else {
                continue;
            };
            let lpi = ImplicitPoint::lpi(p, q, plane);
            let Some(approx) = lpi.approx() else {
                continue;
            };
            lpis.push((index, lpi, approx));
        }
        // Bucket by approximate position (1e-6 cells), then decide exactly.
        let cell = 1.0e-6;
        let key = |p: P| {
            [
                (p[0] / cell).floor() as i64,
                (p[1] / cell).floor() as i64,
                (p[2] / cell).floor() as i64,
            ]
        };
        let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
        for (slot, (_, _, approx)) in lpis.iter().enumerate() {
            grid.entry(key(*approx)).or_default().push(slot);
        }
        let (mut exact_pairs, mut wrong_merges, mut missed_merges) = (0usize, 0usize, 0usize);
        let mut wrong_rounding = 0usize;
        let mut wrong_examples: Vec<String> = Vec::new();
        let id_of = |index: usize| seed_ids.get(&seeds[index].id).copied();
        // Pairs equal exactly but in different classes (missed merges).
        for (slot, (index, lpi, approx)) in lpis.iter().enumerate() {
            let k = key(*approx);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(list) = grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                            continue;
                        };
                        for &other in list {
                            if other <= slot {
                                continue;
                            }
                            let (other_index, other_lpi, _) = &lpis[other];
                            if same_point(lpi, other_lpi) == Some(true) {
                                exact_pairs += 1;
                                if id_of(*index) != id_of(*other_index) {
                                    missed_merges += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        // Pairs merged today but not exactly equal (wrong merges).
        let mut by_id: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
        for (slot, (index, _, _)) in lpis.iter().enumerate() {
            if let Some(id) = id_of(*index) {
                by_id.entry(id).or_default().push(slot);
            }
        }
        for (id, slots) in &by_id {
            for (i, &a) in slots.iter().enumerate() {
                for &b in &slots[i + 1..] {
                    if same_point(&lpis[a].1, &lpis[b].1) == Some(false) {
                        wrong_merges += 1;
                        if dist(lpis[a].2, lpis[b].2) <= 1.0e-9 {
                            wrong_rounding += 1;
                        }
                        if wrong_examples.len() < 6 {
                            wrong_examples
                                .push(format!("{id:#x}:{:.3e}", dist(lpis[a].2, lpis[b].2)));
                        }
                    }
                }
            }
        }
        eprintln!(
            "IDTABLE exact planar_seeds={} of {} exact_equal_pairs={exact_pairs} wrong_merges={wrong_merges} (rounding_level={wrong_rounding}) missed_merges={missed_merges} examples={}",
            lpis.len(),
            seeds.len(),
            wrong_examples.join(" ")
        );
    }
    eprintln!(
        "IDTABLE seeds={} classes={} multi={} spread[<=1e-9,<=1e-6,<=1e-4,<=1e-2,<=1e-1,>1e-1]={spread_bins:?} off_edge_classes={off_edge_classes} two_places={two_places} seeds_at_other_vertex={at_vertex}",
        seeds.len(),
        classes.len(),
        multi
    );
    if !off_edge_examples.is_empty() {
        eprintln!("IDTABLE off_edge {}", off_edge_examples.join(" "));
    }
    if !two_place_examples.is_empty() {
        eprintln!("IDTABLE two_places {}", two_place_examples.join(" "));
    }
}

pub(super) fn weld_coincident_arc_points(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    let max_abs = out
        .values()
        .flat_map(|arcs| arcs.iter())
        .flat_map(|arc| arc.canonical.iter())
        .flat_map(|p| p.iter())
        .filter(|x| x.is_finite())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    let gap_limit = super::incidence::arc_point_weld_gap(max_abs);
    // Spike tips (arc ordinals 0x00d0_0000 and up) only split a border and
    // are dropped as slits; two tips a fraction of gap_limit from one border point
    // on two faces are different points and never weld.
    let is_arc_point = is_interior_arc_point;
    // An interior arc point within gap_limit of its own arc's end carries no
    // geometry (a trace's first or last micro-step). Left in place, two arcs
    // leaving one seed on two faces can weld such points into one identity,
    // putting the same micro-edge inside both faces. Every copy of an arc has
    // the same model points, so the copies stay aligned.
    let near = |a: [f64; 3], b: [f64; 3]| {
        (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
            <= gap_limit * gap_limit
    };
    let mut trimmed = 0u64;
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            while arc.ids.len() > 2
                && arc.canonical.len() == arc.ids.len()
                && arc.points.len() == arc.ids.len()
                && is_arc_point(arc.ids[1])
                && near(arc.canonical[0], arc.canonical[1])
            {
                arc.ids.remove(1);
                arc.points.remove(1);
                arc.canonical.remove(1);
                trimmed += 1;
            }
            while arc.ids.len() > 2
                && arc.canonical.len() == arc.ids.len()
                && arc.points.len() == arc.ids.len()
                && is_arc_point(arc.ids[arc.ids.len() - 2])
                && near(
                    arc.canonical[arc.ids.len() - 1],
                    arc.canonical[arc.ids.len() - 2],
                )
            {
                let index = arc.ids.len() - 2;
                arc.ids.remove(index);
                arc.points.remove(index);
                arc.canonical.remove(index);
                trimmed += 1;
            }
        }
    }
    if trimmed > 0 {
        super::witness::event_by("cover", "arc_end_microstep_dropped", trimmed);
        // @witness(cover.arc_end_microstep_dropped)
    }
    let mut points: Vec<(u64, [f64; 3])> = Vec::new();
    let mut seen_points: rustc_hash::FxHashSet<(u64, [u64; 3])> = rustc_hash::FxHashSet::default();
    for arcs in out.values() {
        for arc in arcs {
            for (id, model) in arc.ids.iter().zip(arc.canonical.iter()) {
                if is_arc_point(*id)
                    && seen_points.insert((
                        *id,
                        [model[0].to_bits(), model[1].to_bits(), model[2].to_bits()],
                    ))
                {
                    points.push((*id, *model));
                }
            }
        }
    }
    points.sort_by(|left, right| left.1[0].total_cmp(&right.1[0]));
    // Tilted-axis 1D sort-and-sweep: unit direction with irrational ratios so
    // no axis-aligned plane piles up at one coordinate. By Cauchy-Schwarz,
    // |p.d - q.d| <= ||p - q||, so scanning proj_j - proj_i <= sweep_tol has
    // zero false negatives while avoiding 27-cell hash-grid probing.
    // Cross-arc interior `0x5...` points weld only when exact (`exact_at`),
    // matching `unify_coincident_shared_points` so distinct micrometre curves stay separate.
    const SWEEP_DIR: [f64; 3] = [0.8023039618207144, 0.4958511160448078, 0.3323251789861733];
    let exact_cell = super::incidence::exact_at(&[[max_abs, max_abs, max_abs]]).max(1.0e-12); // H-3: floor matches unify_coincident_shared_points sweep cell
    let sweep_tol = exact_cell * (1.0 + 1.0e-9) + 1.0e-15; // H-3: dimensionless Cauchy-Schwarz margin
    let mut swept: Vec<(f64, usize)> = points
        .iter()
        .enumerate()
        .map(|(index, (_, p))| {
            (
                p[0] * SWEEP_DIR[0] + p[1] * SWEEP_DIR[1] + p[2] * SWEEP_DIR[2],
                index,
            )
        })
        .collect();
    swept.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for i in 0..swept.len() {
        let (ti, idx_i) = swept[i];
        let (id_i, pi) = points[idx_i];
        let limit = ti + sweep_tol;
        for &(tj, idx_j) in &swept[i + 1..] {
            if tj > limit {
                break;
            }
            let (id_j, pj) = points[idx_j];
            if id_i == id_j {
                continue;
            }
            if (pi[0] - pj[0]).abs() <= exact_cell
                && (pi[1] - pj[1]).abs() <= exact_cell
                && (pi[2] - pj[2]).abs() <= exact_cell
            {
                let (lo, hi) = if idx_i < idx_j {
                    (idx_i, idx_j)
                } else {
                    (idx_j, idx_i)
                };
                pairs.push((lo, hi));
            }
        }
    }
    pairs.sort_unstable();
    // Coincidence is an equivalence with bounded cluster diameter (<= 2*gap_limit)
    // to prevent transitive chain drift across distinct nearby curves.
    let mut parent: Vec<usize> = (0..points.len()).collect();
    let mut cluster_box: Vec<([f64; 3], [f64; 3])> = points.iter().map(|&(_, p)| (p, p)).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut first_of: rustc_hash::FxHashMap<u64, usize> = rustc_hash::FxHashMap::default();
    for (index, (id, _)) in points.iter().enumerate() {
        let first = *first_of.entry(*id).or_insert(index);
        let (a, b) = (root(&mut parent, first), root(&mut parent, index));
        if a != b {
            parent[b] = a;
            cluster_box[a] = merge_point_boxes(cluster_box[a], cluster_box[b]);
        }
    }
    for (index, other_index) in pairs {
        let ((id, model), (other, other_model)) = (&points[index], &points[other_index]);
        if other == id {
            continue;
        }
        let gap = ((model[0] - other_model[0]).powi(2)
            + (model[1] - other_model[1]).powi(2)
            + (model[2] - other_model[2]).powi(2))
        .sqrt();
        let pair_limit = super::incidence::exact_at(&[*model, *other_model]);
        if gap <= pair_limit {
            let (a, b) = (root(&mut parent, index), root(&mut parent, other_index));
            if a != b {
                let merged = merge_point_boxes(cluster_box[a], cluster_box[b]);
                let max_diag = 2.0 * super::incidence::exact_at(&[merged.0, merged.1]);
                if point_box_diag(merged) > max_diag {
                    super::witness::event("cover", "arc_point_weld_chain_refused"); // @witness(cover.arc_point_weld_chain_refused)
                    continue;
                }
                let (keep, drop) = if points[a].0 <= points[b].0 {
                    (a, b)
                } else {
                    (b, a)
                };
                parent[drop] = keep;
                cluster_box[keep] = merged;
            }
        }
    }
    let mut target: rustc_hash::FxHashMap<u64, (u64, [f64; 3])> = rustc_hash::FxHashMap::default();
    for index in 0..points.len() {
        let keep = root(&mut parent, index);
        let (id, keep_point) = (points[index].0, points[keep]);
        if keep_point.0 != id {
            target.insert(id, keep_point);
        }
    }
    if target.is_empty() {
        return;
    }
    super::witness::event_by("cover", "coincident_arc_points_welded", target.len() as u64); // @witness(cover.coincident_arc_points_welded)
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            for (id, model) in arc.ids.iter_mut().zip(arc.canonical.iter_mut()) {
                if let Some(&(keep, keep_model)) = target.get(id) {
                    *id = keep;
                    *model = keep_model;
                }
            }
            if !arc.also.is_empty() {
                let mut remapped_also: Vec<((u64, u64), usize)> =
                    Vec::with_capacity(arc.also.len());
                for ((a, b), leaf) in std::mem::take(&mut arc.also) {
                    let ra = target.get(&a).map_or(a, |&(k, _)| k);
                    let rb = target.get(&b).map_or(b, |&(k, _)| k);
                    if ra != rb {
                        let entry = ((ra.min(rb), ra.max(rb)), leaf);
                        if !remapped_also.contains(&entry) {
                            remapped_also.push(entry);
                        }
                    }
                }
                arc.also = remapped_also;
            }
            // Welding can collapse two adjacent stations into one identity.
            let mut k = 1;
            while k < arc.ids.len() {
                if arc.ids[k] == arc.ids[k - 1] && arc.ids.len() > 2 {
                    arc.ids.remove(k);
                    if k < arc.points.len() {
                        arc.points.remove(k);
                    }
                    if k < arc.canonical.len() {
                        arc.canonical.remove(k);
                    }
                } else {
                    k += 1;
                }
            }
        }
    }
}

/// The first identity of the triple-point sub-namespace. It lies inside the
/// shared range (`is_shared_identity`), above the seed (`0x4...`) and arc-point
/// (`0x5...`) sub-ranges, so R6 welds it across operands.
pub(super) const TRIPLE_POINT_BASE: u64 = 0x6000_0000_0000_0000;

#[inline]
fn crossing_interior_param(x: f64) -> bool {
    let margin = super::incidence::exact_uv_for_span(1.0);
    x > margin && x < 1.0 - margin
}

pub(super) type FaceKey2 = (usize, u32);

/// One proper crossing of two traced arcs on one face.
pub(super) struct ArcCrossing {
    face: FaceKey2,
    triple: [FaceKey2; 3],
    /// `(trace arc ordinal, segment index, segment parameter)` per arc.
    arcs: [(usize, usize, f64); 2],
    uv: [f64; 2],
    model: [f64; 3],
}

/// Welds triple points across faces (I5 for 3-surface vertices).
///
/// A point where faces `a`, `b`, `c` of three operands meet lies on three
/// trace arcs: `k1 = aâˆ©b`, `k2 = aâˆ©c`, `k3 = bâˆ©c`. Face `a`'s arrangement
/// sees it as `k1 Ã— k2`, face `b` as `k1 Ã— k3`, face `c` as `k2 Ã— k3`. Each
/// face computes that crossing from its own chords, so the three copies differ
/// by chord sag and each would get a face-private LOCAL id: the trace 1-cells
/// incident to it can never weld in R6 (ladder/02: 48 of 45470 trace cells,
/// four triple points). Every two copies share an arc whose two face copies
/// carry the same point indices, so copies are grouped by (face triple, shared
/// arc, position along it within one segment). A group gets one shared id and
/// one coordinate (the mean of its copies, `FloatDecided`), and the point is
/// inserted into both copies of each arc whose two faces are in the group, at
/// the same index range on both, so the id sequences agree. Anything that does
/// not group cleanly is left alone and counted.
#[cfg(test)]
pub(super) fn weld_triple_points(out: &mut BTreeMap<FaceKey2, Vec<FaceArc>>) {
    weld_triple_points_with(out, None);
}

/// [`weld_triple_points`], with the faces' exact surfaces: a complete group's
/// point is solved as the common point of its three surfaces and each face is
/// placed at its own solved parameter (the chord crossings differ by chord
/// sag, up to 0.1 mm off their surfaces in the 2026-11-20 corpus census: 6,008
/// placements). A solve that fails, is singular, leaves a face's parameter
/// square or moves farther than tau_in keeps the mean of the copies.
pub(super) fn weld_triple_points_with(
    out: &mut BTreeMap<FaceKey2, Vec<FaceArc>>,
    surfaces: Option<&BTreeMap<FaceKey2, SharedSurface>>,
) {
    let solve = surfaces;
    let started = std::time::Instant::now();
    let crossings = arc_crossings(out);
    if std::env::var("LOOK_TRIPLE_TIMING").is_ok() {
        eprintln!(
            "TRIPLE timing: faces={} crossings={} crossing_search_s={:.3}",
            out.len(),
            crossings.len(),
            started.elapsed().as_secs_f64()
        );
    }
    if crossings.is_empty() {
        let mut next_id = 0u64;
        let mut obligations: Vec<super::subdivision::Obligation> = Vec::new();
        collect_same_pair_crossings(out, solve, &mut next_id, &mut obligations);
        if !obligations.is_empty() {
            super::subdivision::close(out, &mut obligations);
        }
        return;
    }

    // Diagnostic: LOOK_TRIPLE_NEAR=x,y,z prints every face's crossing copy
    // within 0.5 mm of the point (which faces saw the triple point).
    if let Ok(spec) = std::env::var("LOOK_TRIPLE_NEAR") {
        let v: Vec<f64> = spec
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect();
        if let [x, y, z] = v.as_slice() {
            for c in &crossings {
                let g = ((c.model[0] - x).powi(2)
                    + (c.model[1] - y).powi(2)
                    + (c.model[2] - z).powi(2))
                .sqrt();
                if g < 0.5 {
                    eprintln!(
                        "TRIPLENEAR face={:?} triple={:?} arcs={:?} model={:?} gap={:e}",
                        c.face, c.triple, c.arcs, c.model, g
                    );
                }
            }
        }
    }
    // Group copies: per (triple, arc), join each crossing to the nearest
    // crossing of another face within one segment along the arc.
    let mut parent: Vec<usize> = (0..crossings.len()).collect();
    let mut by_arc: BTreeMap<([FaceKey2; 3], usize), Vec<(usize, FaceKey2, f64)>> = BTreeMap::new();
    for (index, crossing) in crossings.iter().enumerate() {
        for &(ordinal, segment, t) in &crossing.arcs {
            by_arc.entry((crossing.triple, ordinal)).or_default().push((
                index,
                crossing.face,
                segment as f64 + t,
            ));
        }
    }
    for list in by_arc.values() {
        for &(index, face, position) in list {
            let nearest = list
                .iter()
                .filter(|other| other.1 != face)
                .map(|other| (other.0, (other.2 - position).abs()))
                .filter(|other| other.1 <= 1.0)
                .min_by(|left, right| left.1.total_cmp(&right.1));
            if let Some((other, _)) = nearest {
                let a = find_seed_root(&mut parent, index);
                let b = find_seed_root(&mut parent, other);
                if a != b {
                    if let Some(slot) = parent.get_mut(a.max(b)) {
                        *slot = a.min(b);
                    }
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for index in 0..crossings.len() {
        let root = find_seed_root(&mut parent, index);
        groups.entry(root).or_default().push(index);
    }

    let mut obligations: Vec<super::subdivision::Obligation> = Vec::new();
    let mut next_id = 0u64;
    let mut welded_members: BTreeSet<usize> = BTreeSet::new();
    let tau_in = crate::boolean::incidence::default_scaled_tau_in();
    for members in groups.values() {
        let group: Vec<&ArcCrossing> = members.iter().filter_map(|&m| crossings.get(m)).collect();
        if group.len() < 2 {
            super::witness::event("cover", "triple_point_single"); // @witness(cover.triple_point_single)
            continue;
        }
        let faces: BTreeSet<FaceKey2> = group.iter().map(|c| c.face).collect();
        if faces.len() != group.len() {
            super::witness::event("cover", "triple_point_ambiguous"); // @witness(cover.triple_point_ambiguous)
            continue;
        }
        // Only a complete group welds: one copy on each face of its triple.
        // A partial weld would give two of the three arcs the shared point
        // while the third still crosses them at a nearby LOCAL vertex.
        let complete = group.len() == 3
            && group.first().is_some_and(|first| {
                group.iter().all(|c| c.triple == first.triple)
                    && first.triple.iter().all(|face| faces.contains(face))
            });
        if !complete {
            super::witness::event("cover", "triple_point_incomplete"); // @witness(cover.triple_point_incomplete)
            continue;
        }
        let mut model = [0.0f64; 3];
        for crossing in &group {
            for (axis, value) in model.iter_mut().enumerate() {
                *value += crossing.model.get(axis).copied().unwrap_or(0.0) / group.len() as f64;
                // @allow(R2-semantic-default): axis < 3 always; the default is unreachable
            }
        }
        let mut solved_uv: BTreeMap<FaceKey2, [f64; 2]> = BTreeMap::new();
        if let (Some(surfaces), [g0, g1, g2]) = (solve, group.as_slice()) {
            if let (Some(s0), Some(s1), Some(s2)) = (
                surfaces.get(&g0.face),
                surfaces.get(&g1.face),
                surfaces.get(&g2.face),
            ) {
                let doms = [s0.domain(), s1.domain(), s2.domain()];
                let in_domains = |uvs: &[[f64; 2]; 3]| {
                    uvs.iter().zip(doms.iter()).all(|(uv, dom)| {
                        uv[0] >= dom.u[0] - 1.0e-9
                            && uv[0] <= dom.u[1] + 1.0e-9
                            && uv[1] >= dom.v[0] - 1.0e-9
                            && uv[1] <= dom.v[1] + 1.0e-9
                    })
                };
                match super::realization::solve_triple_point([s0, s1, s2], [g0.uv, g1.uv, g2.uv]) {
                    Some((uvs, point))
                        if in_domains(&uvs)
                            && ((point[0] - model[0]).powi(2)
                                + (point[1] - model[1]).powi(2)
                                + (point[2] - model[2]).powi(2))
                            .sqrt()
                                <= tau_in =>
                    {
                        super::witness::event("cover", "triple_point_solved"); // @witness(cover.triple_point_solved)
                                                                               // M3c non-blocking coverage: when all 3 carriers carry a
                                                                               // multi-span SpanIndex, attempt coupled 6x6 Krawczyk
                                                                               // certification around the solved root (emits
                                                                               // `m3.triple_6x6_certified` without gating construction).
                        if let (Some(i0), Some(i1), Some(i2)) =
                            (s0.span_index(), s1.span_index(), s2.span_index())
                        {
                            let h = 1.0e-6;
                            if let (Ok(b0), Ok(b1), Ok(b2), Ok(b3), Ok(b4), Ok(b5)) = (
                                crate::boolean::interval::Interval::try_from((
                                    uvs[0][0] - h,
                                    uvs[0][0] + h,
                                )),
                                crate::boolean::interval::Interval::try_from((
                                    uvs[0][1] - h,
                                    uvs[0][1] + h,
                                )),
                                crate::boolean::interval::Interval::try_from((
                                    uvs[1][0] - h,
                                    uvs[1][0] + h,
                                )),
                                crate::boolean::interval::Interval::try_from((
                                    uvs[1][1] - h,
                                    uvs[1][1] + h,
                                )),
                                crate::boolean::interval::Interval::try_from((
                                    uvs[2][0] - h,
                                    uvs[2][0] + h,
                                )),
                                crate::boolean::interval::Interval::try_from((
                                    uvs[2][1] - h,
                                    uvs[2][1] + h,
                                )),
                            ) {
                                let mut budget = truck_base::evidence::Budget::new(4, 0, 0);
                                let _ = crate::boolean::carrier_ssi::certify_triple_carrier_root(
                                    i0,
                                    i1,
                                    i2,
                                    &[b0, b1, b2, b3, b4, b5],
                                    &mut budget,
                                );
                            }
                        }
                        model = point;
                        for (crossing, uv) in [g0, g1, g2].iter().zip(uvs) {
                            solved_uv.insert(crossing.face, uv);
                        }
                    }
                    Some(_) => {
                        super::witness::event("cover", "triple_point_solve_rejected");
                        // @witness(cover.triple_point_solve_rejected)
                    }
                    None => {
                        super::witness::event("cover", "triple_point_solve_failed");
                        // @witness(cover.triple_point_solve_failed)
                    }
                }
            }
        }
        let id = TRIPLE_POINT_BASE | (next_id & 0x0fff_ffff_ffff_ffff);
        next_id += 1;
        // Per arc: the members that carry it (one per face copy).
        let mut carriers: BTreeMap<usize, Vec<(FaceKey2, f64, [f64; 2])>> = BTreeMap::new();
        for crossing in &group {
            for &(ordinal, segment, t) in &crossing.arcs {
                carriers.entry(ordinal).or_default().push((
                    crossing.face,
                    segment as f64 + t,
                    solved_uv
                        .get(&crossing.face)
                        .copied()
                        .unwrap_or(crossing.uv),
                ));
            }
        }
        let mut applied = false;
        for (ordinal, list) in carriers {
            let [(f0, p0, uv0), (f1, mut p1, uv1)] = match list.as_slice() {
                [a, b] if a.0 != b.0 => [*a, *b],
                _ => {
                    super::witness::event("cover", "triple_point_incomplete_arc"); // @witness(cover.triple_point_incomplete_arc)
                    continue;
                }
            };
            // Account for reversed arc copies between f0 and f1 before
            // combining segment indices.
            let f0_arc = out.get(&f0).and_then(|arcs| {
                arcs.iter()
                    .find(|arc| arc.origin.is_some_and(|o| o.0 == ordinal))
            });
            let f1_arc = out.get(&f1).and_then(|arcs| {
                arcs.iter()
                    .find(|arc| arc.origin.is_some_and(|o| o.0 == ordinal))
            });
            if let (Some(a0), Some(a1)) = (f0_arc, f1_arc) {
                if a0.ids.len() == a1.ids.len()
                    && a0.ids.len() >= 2
                    && a0.ids.first() == a1.ids.last()
                    && a0.ids.last() == a1.ids.first()
                    && a0.ids.first() != a0.ids.last()
                {
                    p1 = (a0.ids.len() - 1) as f64 - p1;
                }
            }
            let lo = p0.min(p1).floor().max(0.0) as usize;
            let hi = p0.max(p1).floor().max(0.0) as usize + 1;
            // Copies that see the crossing on different segments of the arc
            // resolve the stations between them to the crossing.
            let skew = hi - lo > 1;
            super::witness::event_if("cover", "triple_point_skew", skew); // @witness(cover.triple_point_skew)
            let ends = f0_arc.and_then(|arc| Some((*arc.ids.get(lo)?, *arc.ids.get(hi)?)));
            let Some((from, to)) = ends else {
                super::witness::event("cover", "triple_point_copy_mismatch"); // @witness(cover.triple_point_copy_mismatch)
                continue;
            };
            let mut uv = BTreeMap::new();
            uv.insert(f0, uv0);
            uv.insert(f1, uv1);
            obligations.push(super::subdivision::Obligation {
                from,
                to,
                t: 0.5 * (p0 + p1) - lo as f64,
                id,
                model,
                uv,
                curve: Some(ordinal),
                replaces: skew,
            });
            applied = true;
        }
        super::witness::event_if("cover", "triple_point_welded", applied); // @witness(cover.triple_point_welded)
        if applied {
            welded_members.extend(members.iter().copied());
        }
    }
    // Census of the crossings left unwelded (decides nothing).
    for (index, crossing) in crossings.iter().enumerate() {
        if welded_members.contains(&index) {
            continue;
        }
        let face = crossing.face;
        let partner_of = |ordinal: usize| -> Option<FaceKey2> {
            out.get(&face)?
                .iter()
                .find(|arc| arc.origin.is_some_and(|origin| origin.0 == ordinal))
                .and_then(|arc| arc.origin.map(|origin| origin.1))
        };
        let segment_dir = |ordinal: usize, segment: usize| -> Option<[f64; 2]> {
            let arc = out
                .get(&face)?
                .iter()
                .find(|arc| arc.origin.is_some_and(|origin| origin.0 == ordinal))?;
            let (a, b) = (arc.points.get(segment)?, arc.points.get(segment + 1)?);
            Some([b[0] - a[0], b[1] - a[1]])
        };
        let ((a, sa, _), (b, sb, _)) = (crossing.arcs[0], crossing.arcs[1]);
        let (Some(pa), Some(pb)) = (partner_of(a), partner_of(b)) else {
            super::witness::event("cover", "unwelded_no_partner"); // @witness(cover.unwelded_no_partner)
            continue;
        };
        let sine = match (segment_dir(a, sa), segment_dir(b, sb)) {
            (Some(u), Some(v)) => {
                let (nu, nv) = (
                    (u[0] * u[0] + u[1] * u[1]).sqrt(),
                    (v[0] * v[0] + v[1] * v[1]).sqrt(),
                );
                if nu > 0.0 && nv > 0.0 {
                    ((u[0] * v[1] - u[1] * v[0]) / (nu * nv)).abs()
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        let third = out.get(&pa).is_some_and(|arcs| {
            arcs.iter()
                .any(|arc| arc.origin.is_some_and(|origin| origin.1 == pb))
        });
        let kind = if pa.0 == pb.0 {
            "unwelded_same_partner_leaf"
        } else if sine < 1.0e-3 {
            "unwelded_near_parallel"
        } else if third {
            "unwelded_third_exists"
        } else {
            "unwelded_no_third"
        };
        super::witness::event("cover", kind); // @witness(cover.unwelded_same_partner_leaf) @witness(cover.unwelded_near_parallel) @witness(cover.unwelded_third_exists) @witness(cover.unwelded_no_third)
        if kind == "unwelded_third_exists" && crate::boolean::diag::on("LOOK_UNWELDED_TRACE") {
            let mut nearest: Option<(f64, u64, FaceKey2)> = None;
            for (key, arcs) in out.iter() {
                for arc in arcs {
                    for (id, model) in arc.ids.iter().zip(arc.canonical.iter()) {
                        if !(SHARED_ID_BASE..SHARED_ARC_BASE).contains(id) {
                            continue;
                        }
                        let d = ((model[0] - crossing.model[0]).powi(2)
                            + (model[1] - crossing.model[1]).powi(2)
                            + (model[2] - crossing.model[2]).powi(2))
                        .sqrt();
                        if nearest.is_none_or(|(current, ..)| d < current) {
                            nearest = Some((d, *id, *key));
                        }
                    }
                }
            }
            eprintln!(
                "UNWELDED face={face:?} arcs={:?} partners=({pa:?},{pb:?}) model={:?} sine={sine:e} nearest_seed={nearest:?}",
                crossing.arcs, crossing.model
            );
        }
    }

    collect_same_pair_crossings(out, solve, &mut next_id, &mut obligations);
    super::subdivision::close(out, &mut obligations);
    if let Some(surfaces) = solve {
        resolve_parallel_same_leaf_crossings(out, surfaces);
    }
}

/// Inserts surface-exact synchronized curve stations along unwelded crossing
/// segments of distinct arcs sharing a partner leaf (`fi.0 == fj.0`, e.g.,
/// concentric thin-wall faces separated by less than march chordal sagitta),
/// eliminating spurious UV polyline crossings before `face_arrangement`.
fn resolve_parallel_same_leaf_crossings(
    out: &mut BTreeMap<FaceKey2, Vec<FaceArc>>,
    surfaces: &BTreeMap<FaceKey2, SharedSurface>,
) {
    use crate::boolean::float_march::{monotone_3x3_corrector_and_deriv, MonotoneAxis};

    const MAX_ROUNDS: usize = 16;
    // Strictly below SAMPLE_ORDINAL_BASE (0x00cc_0000) and the spike-tip threshold
    // (0x00d0_0000), so synchronized points read as interior arc points (id_kind == 1)
    // and arcs carrying them still participate in weld/T-junction/unify passes.
    const PARALLEL_ARC_ORDINAL_BASE: u64 = 0x00ca_0000;
    let tau_in = crate::boolean::incidence::default_scaled_tau_in();
    let mut serial: u64 = 0;

    let partner_segment_uv =
        |arc_face: &FaceArc, seg: usize, arc_partner: &FaceArc| -> Option<([f64; 2], [f64; 2])> {
            let id0 = *arc_face.ids.get(seg)?;
            let id1 = *arc_face.ids.get(seg + 1)?;
            let idx0 = arc_partner.ids.iter().position(|&id| id == id0)?;
            let idx1 = arc_partner.ids.iter().position(|&id| id == id1)?;
            Some((
                *arc_partner.points.get(idx0)?,
                *arc_partner.points.get(idx1)?,
            ))
        };

    for _round in 0..MAX_ROUNDS {
        let crossings = collect_arc_crossings(out, true);
        if crossings.is_empty() {
            break;
        }
        let mut grouped: BTreeMap<(FaceKey2, usize, usize), Vec<(usize, usize, [f64; 3])>> =
            BTreeMap::new();
        for c in crossings {
            let (a0, a1) = (c.arcs[0], c.arcs[1]);
            let (oi, sa, oj, sb) = if a0.0 <= a1.0 {
                (a0.0, a0.1, a1.0, a1.1)
            } else {
                (a1.0, a1.1, a0.0, a0.1)
            };
            grouped
                .entry((c.face, oi, oj))
                .or_default()
                .push((sa, sb, c.model));
        }

        let mut obligations: Vec<super::subdivision::Obligation> = Vec::new();
        let mut projection_ok: BTreeMap<(usize, usize, usize, usize), bool> = BTreeMap::new();
        let mut inserted_t: BTreeMap<(usize, usize), Vec<f64>> = BTreeMap::new();

        for ((face, oi, oj), hits) in grouped {
            let Some(face_arcs) = out.get(&face) else {
                continue;
            };
            let Some(ai_face) = face_arcs
                .iter()
                .find(|a| a.origin.is_some_and(|o| o.0 == oi))
            else {
                continue;
            };
            let Some(aj_face) = face_arcs
                .iter()
                .find(|a| a.origin.is_some_and(|o| o.0 == oj))
            else {
                continue;
            };
            let (Some((_, fi)), Some((_, fj))) = (ai_face.origin, aj_face.origin) else {
                continue;
            };
            let Some(ai_partner) = out
                .get(&fi)
                .and_then(|arcs| arcs.iter().find(|a| a.origin == Some((oi, face))))
            else {
                continue;
            };
            let Some(aj_partner) = out
                .get(&fj)
                .and_then(|arcs| arcs.iter().find(|a| a.origin == Some((oj, face))))
            else {
                continue;
            };
            let (Some(s_face), Some(s_i), Some(s_j)) =
                (surfaces.get(&face), surfaces.get(&fi), surfaces.get(&fj))
            else {
                continue;
            };

            let dom_f = s_face.domain();
            let span_u_f = (dom_f.u[1] - dom_f.u[0]).abs().max(1.0e-12); // H-3: non-zero UV domain span floor
            let span_v_f = (dom_f.v[1] - dom_f.v[0]).abs().max(1.0e-12); // H-3: non-zero UV domain span floor

            let mut solve_on_segment = |target_ord: usize,
                                        target_face_arc: &FaceArc,
                                        target_partner_arc: &FaceArc,
                                        target_partner_face: FaceKey2,
                                        target_surf: &SharedSurface,
                                        target_seg: usize,
                                        seed_uv_face: Option<[f64; 2]>,
                                        c_model: [f64; 3]|
             -> Option<super::subdivision::Obligation> {
                let (Some(&q0), Some(&q1)) = (
                    target_face_arc.points.get(target_seg),
                    target_face_arc.points.get(target_seg + 1),
                ) else {
                    return None;
                };
                let (Some(&from_id), Some(&to_id)) = (
                    target_face_arc.ids.get(target_seg),
                    target_face_arc.ids.get(target_seg + 1),
                ) else {
                    return None;
                };
                let (Some(&c0), Some(&c1)) = (
                    target_face_arc.canonical.get(target_seg),
                    target_face_arc.canonical.get(target_seg + 1),
                ) else {
                    return None;
                };
                let (pq0, pq1) =
                    partner_segment_uv(target_face_arc, target_seg, target_partner_arc)?;
                let dq = [q1[0] - q0[0], q1[1] - q0[1]];
                let len2 = dq[0] * dq[0] + dq[1] * dq[1];
                if !(len2 > 0.0 && len2.is_finite()) {
                    return None;
                }
                let t_proj = match seed_uv_face {
                    Some(uv_t) => ((uv_t[0] - q0[0]) * dq[0] + (uv_t[1] - q0[1]) * dq[1]) / len2,
                    None => 0.5,
                };
                if !crossing_interior_param(t_proj) {
                    return None;
                }
                let uv_f_mid = [q0[0] + t_proj * dq[0], q0[1] + t_proj * dq[1]];
                let uv_p_init = [
                    pq0[0] + t_proj * (pq1[0] - pq0[0]),
                    pq0[1] + t_proj * (pq1[1] - pq0[1]),
                ];
                let (primary_axis, secondary_axis) =
                    if dq[0].abs() / span_u_f >= dq[1].abs() / span_v_f {
                        (MonotoneAxis::U0, MonotoneAxis::V0)
                    } else {
                        (MonotoneAxis::V0, MonotoneAxis::U0)
                    };
                let q_pred_for = |axis: MonotoneAxis| -> [f64; 4] {
                    match axis {
                        MonotoneAxis::U0 => [
                            seed_uv_face.map_or(uv_f_mid[0], |u| u[0]),
                            uv_f_mid[1],
                            uv_p_init[0],
                            uv_p_init[1],
                        ],
                        _ => [
                            uv_f_mid[0],
                            seed_uv_face.map_or(uv_f_mid[1], |u| u[1]),
                            uv_p_init[0],
                            uv_p_init[1],
                        ],
                    }
                };
                let res = monotone_3x3_corrector_and_deriv(
                    s_face,
                    target_surf,
                    primary_axis,
                    q_pred_for(primary_axis),
                    tau_in,
                )
                .or_else(|| {
                    monotone_3x3_corrector_and_deriv(
                        s_face,
                        target_surf,
                        secondary_axis,
                        q_pred_for(secondary_axis),
                        tau_in,
                    )
                })?;

                let accept = super::incidence::same_point(&[c_model]).min(tau_in);
                if !(res.residual.is_finite() && res.residual <= accept) {
                    return None;
                }
                let uv_f = [res.q[0], res.q[1]];
                let uv_p = [res.q[2], res.q[3]];
                let dom_p = target_surf.domain();
                let span_u_p = (dom_p.u[1] - dom_p.u[0]).abs().max(1.0e-12); // H-3: non-zero UV domain span floor
                let span_v_p = (dom_p.v[1] - dom_p.v[0]).abs().max(1.0e-12); // H-3: non-zero UV domain span floor
                const DOMAIN_SLACK: f64 = 1.0e-9; // H-3: dimensionless scaled domain containment slack
                let in_dom = uv_f[0] >= dom_f.u[0] - DOMAIN_SLACK * span_u_f
                    && uv_f[0] <= dom_f.u[1] + DOMAIN_SLACK * span_u_f
                    && uv_f[1] >= dom_f.v[0] - DOMAIN_SLACK * span_v_f
                    && uv_f[1] <= dom_f.v[1] + DOMAIN_SLACK * span_v_f
                    && uv_p[0] >= dom_p.u[0] - DOMAIN_SLACK * span_u_p
                    && uv_p[0] <= dom_p.u[1] + DOMAIN_SLACK * span_u_p
                    && uv_p[1] >= dom_p.v[0] - DOMAIN_SLACK * span_v_p
                    && uv_p[1] <= dom_p.v[1] + DOMAIN_SLACK * span_v_p;
                if !in_dom {
                    return None;
                }
                let t_solved = ((uv_f[0] - q0[0]) * dq[0] + (uv_f[1] - q0[1]) * dq[1]) / len2;
                if !crossing_interior_param(t_solved) {
                    return None;
                }
                let p_f = s_face.subs(uv_f[0], uv_f[1]);
                let model_pt = [p_f.x, p_f.y, p_f.z];
                let chord_pt = [
                    c0[0] + t_solved * (c1[0] - c0[0]),
                    c0[1] + t_solved * (c1[1] - c0[1]),
                    c0[2] + t_solved * (c1[2] - c0[2]),
                ];
                let seg_len =
                    ((c1[0] - c0[0]).powi(2) + (c1[1] - c0[1]).powi(2) + (c1[2] - c0[2]).powi(2))
                        .sqrt();
                let shift = ((model_pt[0] - chord_pt[0]).powi(2)
                    + (model_pt[1] - chord_pt[1]).powi(2)
                    + (model_pt[2] - chord_pt[2]).powi(2))
                .sqrt();
                if !(shift.is_finite() && shift <= 0.5 * seg_len + tau_in) {
                    return None;
                }
                let entry = inserted_t.entry((target_ord, target_seg)).or_default();
                const DEDUP_T_TOL: f64 = 1.0e-9; // H-3: dimensionless segment station deduplication gap
                if entry.iter().any(|&pt| (pt - t_solved).abs() <= DEDUP_T_TOL) {
                    return None;
                }
                entry.push(t_solved);
                let id = shared_arc_identity(
                    PARALLEL_ARC_ORDINAL_BASE + (serial >> 20).min(0x0001_ffff),
                    (serial & 0x000f_ffff) + 1,
                );
                serial = serial.saturating_add(1);
                let mut uv_map = BTreeMap::new();
                uv_map.insert(face, uv_f);
                uv_map.insert(target_partner_face, uv_p);
                Some(super::subdivision::Obligation {
                    from: from_id,
                    to: to_id,
                    t: t_solved,
                    id,
                    model: model_pt,
                    uv: uv_map,
                    curve: Some(target_ord),
                    replaces: false,
                })
            };

            for (sa, sb, c_model) in hits {
                let (Some(&a0), Some(&a1), Some(&b0), Some(&b1)) = (
                    ai_face.canonical.get(sa),
                    ai_face.canonical.get(sa + 1),
                    aj_face.canonical.get(sb),
                    aj_face.canonical.get(sb + 1),
                ) else {
                    continue;
                };
                let seg_len = |p: [f64; 3], q: [f64; 3]| {
                    ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt()
                };
                let exact = super::incidence::exact_at(&[c_model]);
                if seg_len(a0, a1) <= 2.0 * exact && seg_len(b0, b1) <= 2.0 * exact {
                    continue;
                }
                let mut made_progress = false;
                for v_idx in [sa, sa + 1] {
                    let Some(&uv_src) = ai_face.points.get(v_idx) else {
                        continue;
                    };
                    let key = (oj, sb, oi, v_idx);
                    let ok = match projection_ok.get(&key) {
                        Some(&prev) => prev,
                        None => {
                            let res = solve_on_segment(
                                oj,
                                aj_face,
                                aj_partner,
                                fj,
                                s_j,
                                sb,
                                Some(uv_src),
                                c_model,
                            );
                            let ok = res.is_some();
                            if let Some(ob) = res {
                                obligations.push(ob);
                            }
                            projection_ok.insert(key, ok);
                            ok
                        }
                    };
                    if ok {
                        made_progress = true;
                    }
                }
                for v_idx in [sb, sb + 1] {
                    let Some(&uv_src) = aj_face.points.get(v_idx) else {
                        continue;
                    };
                    let key = (oi, sa, oj, v_idx);
                    let ok = match projection_ok.get(&key) {
                        Some(&prev) => prev,
                        None => {
                            let res = solve_on_segment(
                                oi,
                                ai_face,
                                ai_partner,
                                fi,
                                s_i,
                                sa,
                                Some(uv_src),
                                c_model,
                            );
                            let ok = res.is_some();
                            if let Some(ob) = res {
                                obligations.push(ob);
                            }
                            projection_ok.insert(key, ok);
                            ok
                        }
                    };
                    if ok {
                        made_progress = true;
                    }
                }
                if !made_progress {
                    for (
                        ord_a,
                        arc_a,
                        part_a,
                        f_a,
                        surf_a,
                        seg_a,
                        ord_b,
                        arc_b,
                        part_b,
                        f_b,
                        surf_b,
                        seg_b,
                    ) in [
                        (
                            oi, ai_face, ai_partner, fi, s_i, sa, oj, aj_face, aj_partner, fj, s_j,
                            sb,
                        ),
                        (
                            oj, aj_face, aj_partner, fj, s_j, sb, oi, ai_face, ai_partner, fi, s_i,
                            sa,
                        ),
                    ] {
                        if projection_ok.contains_key(&(ord_a, seg_a, usize::MAX, 0)) {
                            continue;
                        }
                        let ob_mid = solve_on_segment(
                            ord_a, arc_a, part_a, f_a, surf_a, seg_a, None, c_model,
                        );
                        projection_ok.insert((ord_a, seg_a, usize::MAX, 0), ob_mid.is_some());
                        if let Some(ob) = ob_mid {
                            if let Some(&uv_mid) = ob.uv.get(&face) {
                                if !projection_ok.contains_key(&(ord_b, seg_b, ord_a, usize::MAX)) {
                                    let ob_sync = solve_on_segment(
                                        ord_b,
                                        arc_b,
                                        part_b,
                                        f_b,
                                        surf_b,
                                        seg_b,
                                        Some(uv_mid),
                                        c_model,
                                    );
                                    projection_ok.insert(
                                        (ord_b, seg_b, ord_a, usize::MAX),
                                        ob_sync.is_some(),
                                    );
                                    if let Some(sync) = ob_sync {
                                        obligations.push(sync);
                                    }
                                }
                            }
                            obligations.push(ob);
                        }
                    }
                }
            }
        }
        if obligations.is_empty() {
            break;
        }
        let inserted = super::subdivision::close(out, &mut obligations);
        if inserted == 0 {
            break;
        }
    }
}

/// Proper interior crossings between two distinct traced arcs of the SAME face
/// pair (e.g. a Steinmetz figure-8 tangency or skew internal pinch when the
/// singular point lies away from face seams). Without welding them here, each
/// face's DCEL assigns its own `local` vertex identity and R6 refuses with
/// unpaired edges at the crossing.
fn collect_same_pair_crossings(
    out: &BTreeMap<FaceKey2, Vec<FaceArc>>,
    surfaces: Option<&BTreeMap<FaceKey2, SharedSurface>>,
    next_id: &mut u64,
    obligations: &mut Vec<super::subdivision::Obligation>,
) {
    #[derive(Clone)]
    struct PairHit {
        sa: usize,
        ta: f64,
        sb: usize,
        tb: f64,
        uv: [f64; 2],
        model: [f64; 3],
    }

    let find_hits_on_face =
        |a: &FaceArc, b: &FaceArc, box_a: [f64; 4], box_b: [f64; 4]| -> Vec<PairHit> {
            let mut hits = Vec::new();
            if !uv_boxes_meet(box_a, box_b) {
                return hits;
            }
            for (sa, (pa, ca)) in a.points.windows(2).zip(a.canonical.windows(2)).enumerate() {
                let (Some(&p0), Some(&p1), Some(&c0), Some(&c1)) =
                    (pa.first(), pa.get(1), ca.first(), ca.get(1))
                else {
                    continue;
                };
                let (px0, px1) = (p0[0].min(p1[0]), p0[0].max(p1[0]));
                let (py0, py1) = (p0[1].min(p1[1]), p0[1].max(p1[1]));
                if px0 > box_b[2] || box_b[0] > px1 || py0 > box_b[3] || box_b[1] > py1 {
                    continue;
                }
                for (sb, pb) in b.points.windows(2).enumerate() {
                    let (Some(&q0), Some(&q1)) = (pb.first(), pb.get(1)) else {
                        continue;
                    };
                    if px0 > q0[0].max(q1[0])
                        || q0[0].min(q1[0]) > px1
                        || py0 > q0[1].max(q1[1])
                        || q0[1].min(q1[1]) > py1
                    {
                        continue;
                    }
                    let Some((ta, tb)) = segment_crossing(p0, p1, q0, q1) else {
                        continue;
                    };
                    if !crossing_interior_param(ta) || !crossing_interior_param(tb) {
                        continue;
                    }
                    hits.push(PairHit {
                        sa,
                        ta,
                        sb,
                        tb,
                        uv: [p0[0] + ta * (p1[0] - p0[0]), p0[1] + ta * (p1[1] - p0[1])],
                        model: [
                            c0[0] + ta * (c1[0] - c0[0]),
                            c0[1] + ta * (c1[1] - c0[1]),
                            c0[2] + ta * (c1[2] - c0[2]),
                        ],
                    });
                }
            }
            hits
        };

    let arc_reversed = |a0: &FaceArc, a1: &FaceArc| -> bool {
        a0.ids.len() == a1.ids.len()
            && a0.ids.len() >= 2
            && a0.ids.first() == a1.ids.last()
            && a0.ids.last() == a1.ids.first()
            && a0.ids.first() != a0.ids.last()
    };

    let tau_in = crate::boolean::incidence::default_scaled_tau_in();
    // Group traced arcs by unordered face pair (f0 < f1).
    let mut pairs: BTreeSet<(FaceKey2, FaceKey2)> = BTreeSet::new();
    for (&face, arcs) in out {
        for arc in arcs {
            if let Some((_, other)) = arc.origin {
                if face < other {
                    pairs.insert((face, other));
                }
            }
        }
    }

    for (f0, f1) in pairs {
        let (Some(arcs0), Some(arcs1)) = (out.get(&f0), out.get(&f1)) else {
            continue;
        };
        let list0: Vec<(usize, &FaceArc, [f64; 4])> = arcs0
            .iter()
            .filter_map(|arc| {
                let (ord, partner) = arc.origin?;
                if partner != f1 || arc.points.len() < 2 || arc.canonical.len() != arc.points.len()
                {
                    return None;
                }
                Some((ord, arc, uv_box(&arc.points)))
            })
            .collect();
        if list0.len() < 2 {
            continue;
        }
        let map1: BTreeMap<usize, (&FaceArc, [f64; 4])> = arcs1
            .iter()
            .filter_map(|arc| {
                let (ord, partner) = arc.origin?;
                if partner != f0 || arc.points.len() < 2 || arc.canonical.len() != arc.points.len()
                {
                    return None;
                }
                Some((ord, (arc, uv_box(&arc.points))))
            })
            .collect();

        for (i, &(oi, ai0, bi0)) in list0.iter().enumerate() {
            let Some(&(ai1, bi1)) = map1.get(&oi) else {
                continue;
            };
            let rev_i = arc_reversed(ai0, ai1);
            for &(oj, aj0, bj0) in list0.iter().skip(i + 1) {
                if oi == oj {
                    continue;
                }
                let Some(&(aj1, bj1)) = map1.get(&oj) else {
                    continue;
                };
                let hits0 = find_hits_on_face(ai0, aj0, bi0, bj0);
                if hits0.is_empty() {
                    continue;
                }
                let hits1 = find_hits_on_face(ai1, aj1, bi1, bj1);
                if hits1.is_empty() {
                    continue;
                }
                let rev_j = arc_reversed(aj0, aj1);
                let mut used1 = vec![false; hits1.len()];
                for h0 in &hits0 {
                    let pi0 = h0.sa as f64 + h0.ta;
                    let pj0 = h0.sb as f64 + h0.tb;
                    let best = hits1
                        .iter()
                        .enumerate()
                        .filter(|&(idx, _)| !used1[idx])
                        .filter_map(|(idx, h1)| {
                            let pi1_raw = h1.sa as f64 + h1.ta;
                            let pj1_raw = h1.sb as f64 + h1.tb;
                            let pi1 = if rev_i {
                                (ai0.ids.len() - 1) as f64 - pi1_raw
                            } else {
                                pi1_raw
                            };
                            let pj1 = if rev_j {
                                (aj0.ids.len() - 1) as f64 - pj1_raw
                            } else {
                                pj1_raw
                            };
                            let di = (pi0 - pi1).abs();
                            let dj = (pj0 - pj1).abs();
                            if di > 1.0 || dj > 1.0 {
                                return None;
                            }
                            let gap = ((h0.model[0] - h1.model[0]).powi(2)
                                + (h0.model[1] - h1.model[1]).powi(2)
                                + (h0.model[2] - h1.model[2]).powi(2))
                            .sqrt();
                            if gap > tau_in {
                                return None;
                            }
                            Some((idx, di + dj, pi1, pj1, h1))
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    let Some((idx1, _, pi1, pj1, h1)) = best else {
                        continue;
                    };
                    used1[idx1] = true;
                    let mut uv0 = h0.uv;
                    let mut uv1 = h1.uv;
                    let mut model = [
                        0.5 * (h0.model[0] + h1.model[0]),
                        0.5 * (h0.model[1] + h1.model[1]),
                        0.5 * (h0.model[2] + h1.model[2]),
                    ];
                    if let (Some(s0), Some(s1)) = (
                        surfaces.and_then(|m| m.get(&f0)),
                        surfaces.and_then(|m| m.get(&f1)),
                    ) {
                        let (dom0, dom1) = (s0.domain(), s1.domain());
                        let project_step = |s: &SharedSurface,
                                            dom: UvDomain,
                                            uv: [f64; 2],
                                            target: [f64; 3]|
                         -> [f64; 2] {
                            let p = s.subs(uv[0], uv[1]);
                            let du = s.uder(uv[0], uv[1]);
                            let dv = s.vder(uv[0], uv[1]);
                            let r = [target[0] - p.x, target[1] - p.y, target[2] - p.z];
                            let g00 = du.x * du.x + du.y * du.y + du.z * du.z;
                            let g01 = du.x * dv.x + du.y * dv.y + du.z * dv.z;
                            let g11 = dv.x * dv.x + dv.y * dv.y + dv.z * dv.z;
                            let det = g00 * g11 - g01 * g01;
                            if !(det.is_finite() && det.abs() > 1.0e-24) {
                                return uv;
                            }
                            let b0 = du.x * r[0] + du.y * r[1] + du.z * r[2];
                            let b1 = dv.x * r[0] + dv.y * r[1] + dv.z * r[2];
                            let su = (g11 * b0 - g01 * b1) / det;
                            let sv = (g00 * b1 - g01 * b0) / det;
                            if !(su.is_finite() && sv.is_finite()) {
                                return uv;
                            }
                            [
                                (uv[0] + su).clamp(dom.u[0], dom.u[1]),
                                (uv[1] + sv).clamp(dom.v[0], dom.v[1]),
                            ]
                        };
                        let mut c_uv0 = [
                            uv0[0].clamp(dom0.u[0], dom0.u[1]),
                            uv0[1].clamp(dom0.v[0], dom0.v[1]),
                        ];
                        let mut c_uv1 = [
                            uv1[0].clamp(dom1.u[0], dom1.u[1]),
                            uv1[1].clamp(dom1.v[0], dom1.v[1]),
                        ];
                        for _ in 0..8 {
                            let q0 = s0.subs(c_uv0[0], c_uv0[1]);
                            let q1 = s1.subs(c_uv1[0], c_uv1[1]);
                            let mid = [
                                0.5 * (q0.x + q1.x),
                                0.5 * (q0.y + q1.y),
                                0.5 * (q0.z + q1.z),
                            ];
                            c_uv0 = project_step(s0, dom0, c_uv0, mid);
                            c_uv1 = project_step(s1, dom1, c_uv1, mid);
                        }
                        let q0 = s0.subs(c_uv0[0], c_uv0[1]);
                        let q1 = s1.subs(c_uv1[0], c_uv1[1]);
                        let gap_s =
                            ((q0.x - q1.x).powi(2) + (q0.y - q1.y).powi(2) + (q0.z - q1.z).powi(2))
                                .sqrt();
                        let move_d = ((0.5 * (q0.x + q1.x) - model[0]).powi(2)
                            + (0.5 * (q0.y + q1.y) - model[1]).powi(2)
                            + (0.5 * (q0.z + q1.z) - model[2]).powi(2))
                        .sqrt();
                        if gap_s.is_finite() && gap_s <= tau_in && move_d <= tau_in {
                            uv0 = c_uv0;
                            uv1 = c_uv1;
                            model = [
                                0.5 * (q0.x + q1.x),
                                0.5 * (q0.y + q1.y),
                                0.5 * (q0.z + q1.z),
                            ];
                        }
                    }
                    let id = TRIPLE_POINT_BASE | (*next_id & 0x0fff_ffff_ffff_ffff);
                    *next_id += 1;
                    for (ord, arc0, p0, p1) in [(oi, ai0, pi0, pi1), (oj, aj0, pj0, pj1)] {
                        let lo = p0.min(p1).floor().max(0.0) as usize;
                        let hi = p0.max(p1).floor().max(0.0) as usize + 1;
                        let Some((&from, &to)) = arc0.ids.get(lo).zip(arc0.ids.get(hi)) else {
                            continue;
                        };
                        let mut uv = BTreeMap::new();
                        uv.insert(f0, uv0);
                        uv.insert(f1, uv1);
                        obligations.push(super::subdivision::Obligation {
                            from,
                            to,
                            t: 0.5 * (p0 + p1) - lo as f64,
                            id,
                            model,
                            uv,
                            curve: Some(ord),
                            replaces: hi - lo > 1,
                        });
                    }
                    super::witness::event("cover", "pair_self_crossing_welded");
                }
            }
        }
    }
}

/// Every proper crossing between two traced arcs of one face whose other faces
/// differ from each other and from the face (a three-face crossing).
pub(super) fn arc_crossings(out: &BTreeMap<FaceKey2, Vec<FaceArc>>) -> Vec<ArcCrossing> {
    collect_arc_crossings(out, false)
}

fn collect_arc_crossings(
    out: &BTreeMap<FaceKey2, Vec<FaceArc>>,
    same_partner_leaf_only: bool,
) -> Vec<ArcCrossing> {
    let mut crossings = Vec::new();
    for (&face, arcs) in out {
        let traced: Vec<(usize, &FaceArc, FaceKey2, [f64; 4])> = arcs
            .iter()
            .filter_map(|arc| {
                let (ordinal, other) = arc.origin?;
                if arc.points.len() < 2 || arc.canonical.len() != arc.points.len() {
                    return None;
                }
                Some((ordinal, arc, other, uv_box(&arc.points)))
            })
            .collect();
        let mut b_segs: Vec<(f64, f64, f64, f64, usize, [f64; 2], [f64; 2])> = Vec::new();
        let mut b_sweep: Vec<(f64, f64, f64, usize)> = Vec::new();
        let mut b_hits: Vec<usize> = Vec::new();
        for (i, &(oi, ai, fi, bi)) in traced.iter().enumerate() {
            for &(oj, aj, fj, bj) in traced.iter().skip(i + 1) {
                if fi == fj
                    || fi == face
                    || fj == face
                    || (same_partner_leaf_only && fi.0 != fj.0)
                    || !uv_boxes_meet(bi, bj)
                {
                    continue;
                }
                let mut triple = [face, fi, fj];
                triple.sort_unstable();
                b_segs.clear();
                for (b, pb) in aj.points.windows(2).enumerate() {
                    let (Some(&q0), Some(&q1)) = (pb.first(), pb.get(1)) else {
                        continue;
                    };
                    let qx0 = q0[0].min(q1[0]);
                    let qy0 = q0[1].min(q1[1]);
                    let qx1 = q0[0].max(q1[0]);
                    let qy1 = q0[1].max(q1[1]);
                    if qx0 <= bi[2] && bi[0] <= qx1 && qy0 <= bi[3] && bi[1] <= qy1 {
                        b_segs.push((qx0, qy0, qx1, qy1, b, q0, q1));
                    }
                }
                if b_segs.is_empty() {
                    continue;
                }
                let use_sweep = ai.points.len().saturating_sub(1) * b_segs.len() > 64;
                if use_sweep {
                    b_sweep.clear();
                    for (idx, &(qx0, _, qx1, _, _, _, _)) in b_segs.iter().enumerate() {
                        b_sweep.push((qx0, qx1, qx1, idx));
                    }
                    b_sweep.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.3.cmp(&y.3)));
                    let mut run_max = f64::NEG_INFINITY;
                    for entry in &mut b_sweep {
                        run_max = run_max.max(entry.1);
                        entry.2 = run_max;
                    }
                }
                let segments_i = ai.points.windows(2).zip(ai.canonical.windows(2));
                for (a, (pa, ca)) in segments_i.enumerate() {
                    let (Some(&p0), Some(&p1), Some(&c0), Some(&c1)) =
                        (pa.first(), pa.get(1), ca.first(), ca.get(1))
                    else {
                        continue;
                    };
                    let px0 = p0[0].min(p1[0]);
                    let py0 = p0[1].min(p1[1]);
                    let px1 = p0[0].max(p1[0]);
                    let py1 = p0[1].max(p1[1]);
                    if px0 > bj[2] || bj[0] > px1 || py0 > bj[3] || bj[1] > py1 {
                        continue;
                    }
                    if use_sweep {
                        let hi = b_sweep.partition_point(|e| e.0 <= px1);
                        b_hits.clear();
                        for j in (0..hi).rev() {
                            let (_, qx1, pmax, idx) = b_sweep[j];
                            if pmax < px0 {
                                break;
                            }
                            if qx1 < px0 {
                                continue;
                            }
                            let (_, qy0, _, qy1, _, _, _) = b_segs[idx];
                            if py0 <= qy1 && qy0 <= py1 {
                                b_hits.push(idx);
                            }
                        }
                        b_hits.sort_unstable();
                        for &idx in &b_hits {
                            let (_, _, _, _, b, q0, q1) = b_segs[idx];
                            let Some((t, u)) = segment_crossing(p0, p1, q0, q1) else {
                                continue;
                            };
                            if !crossing_interior_param(t) || !crossing_interior_param(u) {
                                continue;
                            }
                            crossings.push(ArcCrossing {
                                face,
                                triple,
                                arcs: [(oi, a, t), (oj, b, u)],
                                uv: [p0[0] + t * (p1[0] - p0[0]), p0[1] + t * (p1[1] - p0[1])],
                                model: [
                                    c0[0] + t * (c1[0] - c0[0]),
                                    c0[1] + t * (c1[1] - c0[1]),
                                    c0[2] + t * (c1[2] - c0[2]),
                                ],
                            });
                        }
                    } else {
                        for &(qx0, qy0, qx1, qy1, b, q0, q1) in &b_segs {
                            if px0 > qx1 || qx0 > px1 || py0 > qy1 || qy0 > py1 {
                                continue;
                            }
                            let Some((t, u)) = segment_crossing(p0, p1, q0, q1) else {
                                continue;
                            };
                            if !crossing_interior_param(t) || !crossing_interior_param(u) {
                                continue;
                            }
                            crossings.push(ArcCrossing {
                                face,
                                triple,
                                arcs: [(oi, a, t), (oj, b, u)],
                                uv: [p0[0] + t * (p1[0] - p0[0]), p0[1] + t * (p1[1] - p0[1])],
                                model: [
                                    c0[0] + t * (c1[0] - c0[0]),
                                    c0[1] + t * (c1[1] - c0[1]),
                                    c0[2] + t * (c1[2] - c0[2]),
                                ],
                            });
                        }
                    }
                }
            }
        }
    }
    crossings
}

pub(super) fn uv_box(points: &[[f64; 2]]) -> [f64; 4] {
    let mut out = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for point in points {
        out[0] = out[0].min(point[0]);
        out[1] = out[1].min(point[1]);
        out[2] = out[2].max(point[0]);
        out[3] = out[3].max(point[1]);
    }
    out
}

pub(super) fn uv_boxes_meet(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// The parameters `(t, u)` of the crossing of segments `p0p1` and `q0q1`;
/// `None` when they are parallel or do not meet.
pub(super) fn segment_crossing(
    p0: [f64; 2],
    p1: [f64; 2],
    q0: [f64; 2],
    q1: [f64; 2],
) -> Option<(f64, f64)> {
    let r = [p1[0] - p0[0], p1[1] - p0[1]];
    let s = [q1[0] - q0[0], q1[1] - q0[1]];
    let denominator = r[0] * s[1] - r[1] * s[0];
    if denominator == 0.0 {
        return None;
    }
    let w = [q0[0] - p0[0], q0[1] - p0[1]];
    let t = (w[0] * s[1] - w[1] * s[0]) / denominator;
    let u = (w[0] * r[1] - w[1] * r[0]) / denominator;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

/// Dedups consecutive points and, when identity and coordinate are present in
/// lockstep, their triples. A point with no `ids`/`canonical` (a certified
/// fallback arc) is still kept: `ordered` expresses the absence, and the old
/// `let ... else { continue }` dropped the whole arc on it.
pub(super) fn dedup_face_arc(arc: FaceArc) -> FaceArc {
    let mut points: Vec<[f64; 2]> = Vec::with_capacity(arc.points.len());
    let mut ids: Vec<u64> = Vec::with_capacity(arc.ids.len());
    let mut canonical: Vec<[f64; 3]> = Vec::with_capacity(arc.canonical.len());
    let ordered = arc.ids.len() == arc.points.len() && arc.canonical.len() == arc.points.len();
    for index in 0..arc.points.len() {
        let point = arc.points[index];
        let duplicate = points.last().is_some_and(|last| {
            (last[0] - point[0]).abs() <= POINT_TOL && (last[1] - point[1]).abs() <= POINT_TOL
        });
        if duplicate {
            continue;
        }
        points.push(point);
        if ordered {
            if let (Some(&id), Some(&coordinate)) = (arc.ids.get(index), arc.canonical.get(index)) {
                ids.push(id);
                canonical.push(coordinate);
            }
        }
    }
    FaceArc {
        points,
        ids: if ordered { ids } else { Vec::new() },
        canonical: if ordered { canonical } else { Vec::new() },
        partner: arc.partner,
        origin: arc.origin,
        also: arc.also,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_coincident_runs_keeps_partner_copies_consistent_and_symmetric() {
        let (f0, f1, f2) = ((0usize, 3u32), (1usize, 3u32), (2usize, 2u32));
        let (s0, s1) = (shared_seed_identity(8), shared_seed_identity(20));
        let a_mid = shared_arc_identity(62, 1);
        let b_mid = shared_arc_identity(71, 1);

        let arc_01 = FaceArc {
            points: vec![[0.2, 0.0], [0.2, 0.5], [0.2, 1.0]],
            ids: vec![s0, a_mid, s1],
            canonical: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 10.0], [0.0, 0.0, 20.0]],
            partner: Some(1),
            origin: Some((62, f1)),
            also: Vec::new(),
        };
        let arc_10 = FaceArc {
            origin: Some((62, f0)),
            partner: Some(0),
            ..arc_01.clone()
        };
        let arc_02 = FaceArc {
            points: vec![[0.2, 0.0], [0.2, 0.5], [0.2, 1.0]],
            ids: vec![s0, b_mid, s1],
            canonical: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 10.0], [0.0, 0.0, 20.0]],
            partner: Some(2),
            origin: Some((71, f2)),
            also: Vec::new(),
        };
        let arc_20 = FaceArc {
            origin: Some((71, f0)),
            partner: Some(0),
            ..arc_02.clone()
        };

        let mut out = BTreeMap::new();
        out.insert(f0, vec![arc_01, arc_02]);
        out.insert(f1, vec![arc_10]);
        out.insert(f2, vec![arc_20]);
        drop_coincident_runs_with(&mut out, &BTreeSet::new());

        assert_eq!(
            out[&f0].len(),
            1,
            "coincident partner runs synchronize and collapse to one arc on f0"
        );
        assert_eq!(out[&f0][0].ids, out[&f1][0].ids);
        assert_eq!(out[&f0][0].ids, out[&f2][0].ids);
        let mid_id = out[&f0][0].ids[1];
        assert!(
            out[&f0][0]
                .also
                .contains(&((s0.min(mid_id), s0.max(mid_id)), 2)),
            "kept arc on f0 carries partner leaf 2"
        );
        assert!(
            out[&f0][0]
                .also
                .contains(&((mid_id.min(s1), mid_id.max(s1)), 2)),
            "kept arc on f0 carries partner leaf 2 on second segment"
        );

        // When no partner conflict exists, kept-arc choice must be identical across
        // operand reversal (`rev`) even when ordinals and point order reverse.
        let mk_fwd = |ord: usize, pts: Vec<[f64; 2]>, ids: Vec<u64>| FaceArc {
            canonical: pts.iter().map(|p| [p[0], p[1], 0.0]).collect(),
            points: pts,
            ids,
            partner: Some(ord),
            origin: Some((ord, (ord, 0))),
            also: Vec::new(),
        };
        let short_a = mk_fwd(0, vec![[0.2, 0.2], [0.5, 0.2]], vec![1, 2]);
        let short_b = mk_fwd(1, vec![[0.2, 0.2], [0.35, 0.2], [0.5, 0.2]], vec![1, 30, 2]);
        let mut forward = BTreeMap::new();
        forward.insert((9usize, 0u32), vec![short_a.clone(), short_b.clone()]);
        drop_coincident_runs_with(&mut forward, &BTreeSet::new());

        let mut rev_a = short_a;
        rev_a.points.reverse();
        rev_a.canonical.reverse();
        rev_a.ids.reverse();
        rev_a.origin = Some((99, (99, 0)));
        rev_a.partner = Some(99);
        let mut rev_b = short_b;
        rev_b.points.reverse();
        rev_b.canonical.reverse();
        rev_b.ids.reverse();
        rev_b.origin = Some((1, (1, 0)));
        rev_b.partner = Some(1);
        let mut reversed = BTreeMap::new();
        reversed.insert((9usize, 0u32), vec![rev_b, rev_a]);
        drop_coincident_runs_with(&mut reversed, &BTreeSet::new());

        assert_eq!(forward[&(9, 0)].len(), 1);
        assert_eq!(reversed[&(9, 0)].len(), 1);
        assert_eq!(
            forward[&(9, 0)][0].canonical.len(),
            reversed[&(9, 0)][0].canonical.len()
        );
    }

    #[test]
    fn weld_coincident_arc_points_preserves_thin_wall_and_welds_exact() {
        let a = shared_arc_identity(1, 1);
        let b_far = shared_arc_identity(2, 1);
        let b_exact = shared_arc_identity(3, 1);
        let mk = |ord: usize, id: u64, x: f64| FaceArc {
            points: vec![[0.0, ord as f64], [0.5, ord as f64], [1.0, ord as f64]],
            ids: vec![1, id, 2],
            canonical: vec![[0.0, 0.0, 0.0], [x, 0.0, 0.0], [10.0, 0.0, 0.0]],
            partner: Some(ord),
            origin: Some((ord, (ord, 0))),
            also: Vec::new(),
        };
        let mut out = BTreeMap::new();
        out.insert(
            (0usize, 1u32),
            vec![
                mk(0, a, 5.0),
                mk(1, b_far, 5.0 + 1.0e-6), // H-3: distinct 1 um thin-wall curve must not weld
                mk(2, b_exact, 5.0 + 1.0e-12), // H-3: within exact_at(&[[5.0,0,0]]) must weld
            ],
        );
        weld_coincident_arc_points(&mut out);
        assert_eq!(out[&(0, 1)][0].ids[1], a);
        assert_eq!(out[&(0, 1)][1].ids[1], b_far);
        assert_eq!(out[&(0, 1)][2].ids[1], a);
    }

    #[test]
    fn drop_coincident_runs_k_way_junction_synchronizes_all_partners_and_is_rev_invariant() {
        let (s0, s1) = (shared_seed_identity(1), shared_seed_identity(2));
        let build = |rev: bool| -> BTreeMap<(usize, u32), Vec<FaceArc>> {
            let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
            let faces: [(usize, u32); 4] = if rev {
                [(3, 0), (2, 0), (1, 0), (0, 0)]
            } else {
                [(0, 0), (1, 0), (2, 0), (3, 0)]
            };
            let mut ord = 10usize;
            for i in 0..4usize {
                for j in i + 1..4usize {
                    ord += 1;
                    let fi = faces[i];
                    let fj = faces[j];
                    let mut ids = vec![s0];
                    let mut canon = vec![[0.0, 0.0, 0.0]];
                    let mut pts = vec![[0.2, 0.0]];
                    // Mix 2-point runs and multi-station runs like k3/k6 junctions.
                    if (i + j) % 2 == 1 {
                        let m = shared_arc_identity(ord as u64, 1);
                        let z = 6.0 + ((i * 3 + j) as f64);
                        ids.push(m);
                        canon.push([0.0, 0.0, z]);
                        pts.push([0.2, z / 20.0]);
                    }
                    ids.push(s1);
                    canon.push([0.0, 0.0, 20.0]);
                    pts.push([0.2, 1.0]);
                    if rev {
                        ids.reverse();
                        canon.reverse();
                        pts.reverse();
                    }
                    out.entry(fi).or_default().push(FaceArc {
                        points: pts.clone(),
                        ids: ids.clone(),
                        canonical: canon.clone(),
                        partner: Some(fj.0),
                        origin: Some((ord, fj)),
                        also: Vec::new(),
                    });
                    out.entry(fj).or_default().push(FaceArc {
                        points: pts,
                        ids,
                        canonical: canon,
                        partner: Some(fi.0),
                        origin: Some((ord, fi)),
                        also: Vec::new(),
                    });
                }
            }
            out
        };

        let mut fwd = build(false);
        let mut rev = build(true);
        drop_coincident_runs_with(&mut fwd, &BTreeSet::new());
        drop_coincident_runs_with(&mut rev, &BTreeSet::new());

        let pair_crossing_count = |arc: &FaceArc, pair: (u64, u64)| -> usize {
            let key = (pair.0.min(pair.1), pair.0.max(pair.1));
            let mut leaves: BTreeSet<usize> = arc
                .also
                .iter()
                .filter_map(|&(entry_pair, leaf)| (entry_pair == key).then_some(leaf))
                .collect();
            if let Some(leaf) = arc.partner {
                leaves.insert(leaf);
            }
            leaves.len()
        };

        let expected_ids = fwd[&(0, 0)][0].ids.clone();
        assert!(expected_ids.len() >= 3);
        for leaf in 0..4usize {
            assert_eq!(fwd[&(leaf, 0)].len(), 1);
            assert_eq!(rev[&(leaf, 0)].len(), 1);
            assert_eq!(fwd[&(leaf, 0)][0].ids, expected_ids);
            assert_eq!(
                fwd[&(leaf, 0)][0].canonical.len(),
                rev[&(leaf, 0)][0].canonical.len()
            );
            for w in expected_ids.windows(2) {
                assert_eq!(pair_crossing_count(&fwd[&(leaf, 0)][0], (w[0], w[1])), 3);
                let rev_ids = &rev[&(leaf, 0)][0].ids;
                for rw in rev_ids.windows(2) {
                    assert_eq!(pair_crossing_count(&rev[&(leaf, 0)][0], (rw[0], rw[1])), 3);
                }
            }
        }
    }

    #[test]
    fn unify_coincident_shared_points_bounds_transitive_chain_diameter() {
        let base = [10.0_f64, 0.0, 0.0];
        let step = 0.75 * crate::boolean::incidence::exact_at(&[base]);
        let pts = [
            base,
            [base[0] + step, 0.0, 0.0],
            [base[0] + 2.0 * step, 0.0, 0.0],
            [base[0] + 3.0 * step, 0.0, 0.0],
        ];
        let ids: Vec<u64> = (10..14).map(shared_seed_identity).collect();
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        out.insert(
            (0, 0),
            ids.iter()
                .zip(pts.iter())
                .enumerate()
                .map(|(i, (&id, &p))| FaceArc::border_split([0.1 * (i as f64 + 1.0), 0.5], id, p))
                .collect(),
        );
        unify_coincident_shared_points(&rustc_hash::FxHashSet::default(), &mut out);
        // s0..s2 spans 1.5*exact_at (<= 2.0*exact_at) and unifies; s3 pushes span
        // to 2.25*exact_at (> 2.0*exact_at) and must stay distinct from s0.
        assert_eq!(out[&(0, 0)][1].ids[0], ids[0]);
        assert_ne!(
            out[&(0, 0)][3].ids[0],
            ids[0],
            "transitive chain must not weld endpoints separated by > 2 * exact_at"
        );
    }

    #[test]
    fn drop_coincident_runs_keeps_micrometre_split2_arcs_distinct() {
        let (f0, f1, f2) = ((0usize, 0u32), (1usize, 0u32), (2usize, 0u32));
        let (s0, s1) = (shared_seed_identity(1), shared_seed_identity(2));
        let a_mid = shared_arc_identity(11, 1);
        let b_mid = shared_arc_identity(12, 1);
        let delta_mm = 1.0e-6_f64; // H-3: junction/split2/d1e-06 physical arc separation
        let du = delta_mm / 9.4;

        let arc_01 = FaceArc {
            points: vec![[0.2, 0.0], [0.2, 0.5], [0.2, 1.0]],
            ids: vec![s0, a_mid, s1],
            canonical: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 10.0], [0.0, 0.0, 20.0]],
            partner: Some(1),
            origin: Some((11, f1)),
            also: Vec::new(),
        };
        let arc_10 = FaceArc {
            origin: Some((11, f0)),
            partner: Some(0),
            ..arc_01.clone()
        };
        let arc_02 = FaceArc {
            points: vec![[0.2, 0.0], [0.2 + du, 0.5], [0.2, 1.0]],
            ids: vec![s0, b_mid, s1],
            canonical: vec![[0.0, 0.0, 0.0], [delta_mm, 0.0, 10.0], [0.0, 0.0, 20.0]],
            partner: Some(2),
            origin: Some((12, f2)),
            also: Vec::new(),
        };
        let arc_20 = FaceArc {
            origin: Some((12, f0)),
            partner: Some(0),
            ..arc_02.clone()
        };

        let mut out = BTreeMap::new();
        out.insert(f0, vec![arc_01, arc_02]);
        out.insert(f1, vec![arc_10]);
        out.insert(f2, vec![arc_20]);
        drop_coincident_runs_with(&mut out, &BTreeSet::new());

        assert_eq!(
            out[&f0].len(),
            2,
            "micrometre-separated split2 arcs exceed exact_at and must remain distinct"
        );
        assert_eq!(out[&f0][0].ids, vec![s0, a_mid, s1]);
        assert_eq!(out[&f0][1].ids, vec![s0, b_mid, s1]);
        assert_eq!(out[&f2][0].ids, vec![s0, b_mid, s1]);
    }

    #[test]
    fn drop_coincident_runs_syncs_staggered_concurrent_arcs_within_exact_at() {
        crate::boolean::incidence::with_optional_model_extent(Some(7.2), || {
            let (s_bot, s_top) = (shared_seed_identity(0xde), shared_seed_identity(0xdf));
            let lat_gap = 1.0e-15_f64; // H-3: exact coincident junction lateral residual
            let exact = crate::boolean::incidence::exact_at(&[[0.0, 0.0, 0.0], [0.0, 0.0, 20.0]]);
            let seed_off = 1.5 * exact;
            let build = |rev: bool| -> BTreeMap<(usize, u32), Vec<FaceArc>> {
                let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
                let (f0, f1, f2) = if rev {
                    ((2usize, 0u32), (1usize, 0u32), (0usize, 0u32))
                } else {
                    ((0usize, 0u32), (1usize, 0u32), (2usize, 0u32))
                };
                let (a1, a2) = (shared_arc_identity(0x3a, 1), shared_arc_identity(0x3a, 2));
                let (b1, b2) = (shared_arc_identity(0xd5, 1), shared_arc_identity(0xd5, 2));

                let mut pts_01 = vec![[0.2, 0.0], [0.2, 0.2173 / 20.0], [0.2, 0.5], [0.2, 1.0]];
                let mut ids_01 = vec![s_bot, a1, a2, s_top];
                let mut canon_01 = vec![
                    [seed_off, 0.0, 0.0],
                    [0.0, 0.0, 0.2173],
                    [0.0, 0.0, 10.0],
                    [0.0, 0.0, 20.0],
                ];
                let mut pts_02 = vec![[0.2, 0.0], [0.2, 0.2213 / 20.0], [0.2, 0.6], [0.2, 1.0]];
                let mut ids_02 = vec![s_bot, b1, b2, s_top];
                let mut canon_02 = vec![
                    [seed_off, 0.0, 0.0],
                    [lat_gap, 0.0, 0.2213],
                    [lat_gap, 0.0, 12.0],
                    [0.0, 0.0, 20.0],
                ];
                let mut canon_20 = vec![
                    [0.0, 0.0, 0.0],
                    [lat_gap, 0.0, 0.2213],
                    [lat_gap, 0.0, 12.0],
                    [0.0, 0.0, 20.0],
                ];
                // 2-point seam chord partner arc with offset seed at z = 0.
                let mut pts_seam = vec![[0.2, 0.0], [0.2, 1.0]];
                let mut ids_seam = vec![s_bot, s_top];
                let mut canon_seam = vec![[seed_off, 0.0, 0.0], [0.0, 0.0, 20.0]];

                if rev {
                    pts_01.reverse();
                    ids_01.reverse();
                    canon_01.reverse();
                    pts_02.reverse();
                    ids_02.reverse();
                    canon_02.reverse();
                    canon_20.reverse();
                    pts_seam.reverse();
                    ids_seam.reverse();
                    canon_seam.reverse();
                }

                let arc_01 = FaceArc {
                    points: pts_01.clone(),
                    ids: ids_01.clone(),
                    canonical: canon_01.clone(),
                    partner: Some(f1.0),
                    origin: Some((0x3a, f1)),
                    also: Vec::new(),
                };
                let arc_10 = FaceArc {
                    origin: Some((0x3a, f0)),
                    partner: Some(f0.0),
                    ..arc_01.clone()
                };
                let arc_02 = FaceArc {
                    points: pts_02.clone(),
                    ids: ids_02.clone(),
                    canonical: canon_02,
                    partner: Some(f2.0),
                    origin: Some((0xd5, f2)),
                    also: Vec::new(),
                };
                let arc_20 = FaceArc {
                    points: pts_02,
                    ids: ids_02,
                    canonical: canon_20,
                    origin: Some((0xd5, f0)),
                    partner: Some(f0.0),
                    also: Vec::new(),
                };
                let arc_seam = FaceArc {
                    points: pts_seam,
                    ids: ids_seam,
                    canonical: canon_seam,
                    partner: Some(f2.0),
                    origin: Some((0x416, f2)),
                    also: Vec::new(),
                };

                out.insert(f0, vec![arc_01, arc_02, arc_seam]);
                out.insert(f1, vec![arc_10]);
                out.insert(f2, vec![arc_20]);
                out
            };

            let pair_crossing_leaves = |arc: &FaceArc, pair: (u64, u64)| -> BTreeSet<usize> {
                let key = (pair.0.min(pair.1), pair.0.max(pair.1));
                let mut leaves: BTreeSet<usize> = arc
                    .also
                    .iter()
                    .filter_map(|&(entry_pair, leaf)| (entry_pair == key).then_some(leaf))
                    .collect();
                if let Some(leaf) = arc.partner {
                    leaves.insert(leaf);
                }
                leaves
            };

            let mut fwd = build(false);
            let mut rev = build(true);
            drop_coincident_runs_with(&mut fwd, &BTreeSet::new());
            drop_coincident_runs_with(&mut rev, &BTreeSet::new());

            let expected_fwd = fwd[&(0, 0)][0].ids.clone();
            assert_eq!(expected_fwd.len(), 4);
            assert_eq!(fwd[&(0, 0)].len(), 1);
            assert_eq!(fwd[&(1, 0)].len(), 1);
            assert_eq!(fwd[&(2, 0)].len(), 1);
            assert_eq!(fwd[&(1, 0)][0].ids, expected_fwd);
            assert_eq!(fwd[&(2, 0)][0].ids, expected_fwd);
            for w in expected_fwd.windows(2) {
                let crossing = pair_crossing_leaves(&fwd[&(0, 0)][0], (w[0], w[1]));
                assert!(crossing.contains(&1));
                assert!(crossing.contains(&2));
            }
            assert_eq!(rev[&(2, 0)].len(), 1);
            assert_eq!(rev[&(1, 0)].len(), 1);
            assert_eq!(rev[&(0, 0)].len(), 1);
            assert_eq!(rev[&(0, 0)][0].ids.len(), 4);
            assert_eq!(rev[&(1, 0)][0].ids, rev[&(2, 0)][0].ids);
            assert_eq!(rev[&(0, 0)][0].ids, rev[&(2, 0)][0].ids);
        });
    }

    #[test]
    fn drop_coincident_runs_keeps_micrometre_split2_arcs_distinct_under_model_extent() {
        crate::boolean::incidence::with_optional_model_extent(Some(7.2), || {
            let (f0, f1, f2) = ((0usize, 0u32), (1usize, 0u32), (2usize, 0u32));
            let (s0, s1) = (shared_seed_identity(0xde), shared_seed_identity(0xdf));
            let (a1, a2) = (shared_arc_identity(11, 1), shared_arc_identity(11, 2));
            let (b1, b2) = (shared_arc_identity(12, 1), shared_arc_identity(12, 2));
            let delta_mm = 1.0e-6_f64; // H-3: junction/split2/d1e-06 physical arc separation
            let du = delta_mm / 9.4;

            let arc_01 = FaceArc {
                points: vec![[0.2, 0.0], [0.2, 0.2173 / 20.0], [0.2, 0.5], [0.2, 1.0]],
                ids: vec![s0, a1, a2, s1],
                canonical: vec![
                    [0.0, 0.0, 0.0],
                    [0.0, 0.0, 0.2173],
                    [0.0, 0.0, 10.0],
                    [0.0, 0.0, 20.0],
                ],
                partner: Some(1),
                origin: Some((11, f1)),
                also: Vec::new(),
            };
            let arc_10 = FaceArc {
                origin: Some((11, f0)),
                partner: Some(0),
                ..arc_01.clone()
            };
            let arc_02 = FaceArc {
                points: vec![
                    [0.2, 0.0],
                    [0.2 + du, 0.2213 / 20.0],
                    [0.2 + du, 0.6],
                    [0.2, 1.0],
                ],
                ids: vec![s0, b1, b2, s1],
                canonical: vec![
                    [0.0, 0.0, 0.0],
                    [delta_mm, 0.0, 0.2213],
                    [delta_mm, 0.0, 12.0],
                    [0.0, 0.0, 20.0],
                ],
                partner: Some(2),
                origin: Some((12, f2)),
                also: Vec::new(),
            };
            let arc_20 = FaceArc {
                origin: Some((12, f0)),
                partner: Some(0),
                ..arc_02.clone()
            };

            let mut out = BTreeMap::new();
            out.insert(f0, vec![arc_01, arc_02]);
            out.insert(f1, vec![arc_10]);
            out.insert(f2, vec![arc_20]);
            drop_coincident_runs_with(&mut out, &BTreeSet::new());

            assert_eq!(out[&f0].len(), 2);
            assert_eq!(out[&f0][0].ids, vec![s0, a1, a2, s1]);
            assert_eq!(out[&f0][1].ids, vec![s0, b1, b2, s1]);
            assert_eq!(out[&f2][0].ids, vec![s0, b1, b2, s1]);
        });
    }

    fn thin_wall_cut_fixture() -> (
        BTreeMap<(usize, u32), Vec<FaceArc>>,
        BTreeMap<(usize, u32), SharedSurface>,
        [f64; 2],
        [f64; 2],
        [f64; 3],
    ) {
        use truck_base::cgmath64::Vector4;
        use truck_geometry::prelude::{
            BSplineSurface, KnotVec, NurbsSurface, SearchNearestParameter,
        };

        let w = std::f64::consts::FRAC_1_SQRT_2;
        let make_z_cyl = |r: f64| {
            SharedSurface::from_nurbs(NurbsSurface::new(BSplineSurface::new(
                (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
                vec![
                    vec![
                        Vector4::new(r, 0.0, -20.0, 1.0),
                        Vector4::new(r, 0.0, 20.0, 1.0),
                    ],
                    vec![
                        Vector4::new(r * w, r * w, -20.0 * w, w),
                        Vector4::new(r * w, r * w, 20.0 * w, w),
                    ],
                    vec![
                        Vector4::new(0.0, r, -20.0, 1.0),
                        Vector4::new(0.0, r, 20.0, 1.0),
                    ],
                ],
            )))
        };
        let eps = 1.0e-6_f64; // H-3: thin_wall eps=1e-6 radial wall thickness
        let r_out = 50.0_f64;
        let r_in = r_out - eps;
        let cut_r = 10.0_f64;
        let cy = r_in - cut_r;
        let s_in = make_z_cyl(r_in);
        let s_out = make_z_cyl(r_out);
        // Cutter cylinder along +X centered at (0, cy, 0), u in [0, 1] from +Z to +Y, x in [0, 40].
        let s_cut = SharedSurface::from_nurbs(NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(0.0, cy, cut_r, 1.0),
                    Vector4::new(40.0, cy, cut_r, 1.0),
                ],
                vec![
                    Vector4::new(0.0, (cy + cut_r) * w, cut_r * w, w),
                    Vector4::new(40.0 * w, (cy + cut_r) * w, cut_r * w, w),
                ],
                vec![
                    Vector4::new(0.0, cy + cut_r, 0.0, 1.0),
                    Vector4::new(40.0, cy + cut_r, 0.0, 1.0),
                ],
            ],
        )));

        let sample_pair = |u_cut: f64, radius: f64, s_wall: &SharedSurface| {
            let p_edge = s_cut.subs(u_cut, 0.0);
            let x = (radius * radius - p_edge.y * p_edge.y).sqrt();
            let v_cut = x / 40.0;
            let p_cut = s_cut.subs(u_cut, v_cut);
            let Some((u_w, v_w)) = s_wall.search_nearest_parameter(p_cut, Some((0.5, 0.5)), 30)
            else {
                panic!("expected projection onto concentric wall");
            };
            ([u_cut, v_cut], [u_w, v_w], [p_cut.x, p_cut.y, p_cut.z])
        };

        let (f_in, f_out, f_cut) = ((0usize, 0u32), (0usize, 1u32), (1usize, 0u32));
        let in_u = [0.2_f64, 0.45, 0.7];
        let out_u = [0.2_f64, 0.7];
        let mut cut_in_pts = Vec::new();
        let mut cut_in_can = Vec::new();
        let mut wall_in_pts = Vec::new();
        for &u in &in_u {
            let (uc, uw, m) = sample_pair(u, r_in, &s_in);
            cut_in_pts.push(uc);
            cut_in_can.push(m);
            wall_in_pts.push(uw);
        }
        let mut cut_out_pts = Vec::new();
        let mut cut_out_can = Vec::new();
        let mut wall_out_pts = Vec::new();
        for &u in &out_u {
            let (uc, uw, m) = sample_pair(u, r_out, &s_out);
            cut_out_pts.push(uc);
            cut_out_can.push(m);
            wall_out_pts.push(uw);
        }
        let (sib_end_uv, _, sib_end_model) = sample_pair(0.1_f64, r_out, &s_out);
        let out_seed_uv = cut_out_pts[0];

        let in_ids = vec![
            shared_seed_identity(1),
            shared_arc_identity(2, 1),
            shared_seed_identity(2),
        ];
        let out_ids = vec![shared_seed_identity(3), shared_seed_identity(4)];

        let mut out = BTreeMap::new();
        out.insert(
            f_cut,
            vec![
                FaceArc {
                    points: cut_in_pts,
                    ids: in_ids.clone(),
                    canonical: cut_in_can.clone(),
                    partner: Some(0),
                    origin: Some((2, f_in)),
                    also: Vec::new(),
                },
                FaceArc {
                    points: cut_out_pts,
                    ids: out_ids.clone(),
                    canonical: cut_out_can.clone(),
                    partner: Some(0),
                    origin: Some((3, f_out)),
                    also: Vec::new(),
                },
            ],
        );
        out.insert(
            f_in,
            vec![FaceArc {
                points: wall_in_pts,
                ids: in_ids,
                canonical: cut_in_can,
                partner: Some(1),
                origin: Some((2, f_cut)),
                also: Vec::new(),
            }],
        );
        out.insert(
            f_out,
            vec![FaceArc {
                points: wall_out_pts,
                ids: out_ids,
                canonical: cut_out_can,
                partner: Some(1),
                origin: Some((3, f_cut)),
                also: Vec::new(),
            }],
        );

        let mut surfaces = BTreeMap::new();
        surfaces.insert(f_in, s_in);
        surfaces.insert(f_out, s_out);
        surfaces.insert(f_cut, s_cut);
        (out, surfaces, out_seed_uv, sib_end_uv, sib_end_model)
    }

    #[test]
    fn weld_triple_points_resolves_parallel_thin_wall_chord_crossings() {
        crate::boolean::incidence::with_optional_model_extent(Some(70.0), || {
            let f_cut = (1usize, 0u32);
            let (mut out, surfaces, _, _, _) = thin_wall_cut_fixture();

            assert_eq!(
                arc_crossings(&out).len(),
                2,
                "staggered coarse chords across thin wall must initially cross twice in UV"
            );

            weld_triple_points_with(&mut out, Some(&surfaces));

            assert!(
                arc_crossings(&out).is_empty(),
                "synchronized stations must eliminate spurious UV chord crossings: {:?}",
                out[&f_cut]
            );
            assert_eq!(
                crate::boolean::float_cover::subdivision::arc_copies_disagree(&out, 0).1,
                0
            );
            assert!(out[&f_cut][1].ids.iter().all(|&id| id < TRIPLE_POINT_BASE));
            assert!(
                out[&f_cut]
                    .iter()
                    .flat_map(|arc| arc.ids.iter())
                    .all(|&id| crate::boolean::identity_census::id_kind(id) != 2),
                "parallel crossing stations must keep interior arc kind, not spike tip kind 2"
            );
        });
    }

    #[test]
    fn unify_face_placements_includes_parallel_crossing_synchronized_arcs() {
        crate::boolean::incidence::with_optional_model_extent(Some(70.0), || {
            let (f_out, f_cut) = ((0usize, 1u32), (1usize, 0u32));
            let (mut out, surfaces, exact_seed_uv, sib_end_uv, sib_end_model) =
                thin_wall_cut_fixture();
            let exact_seed_model = out[&f_cut][1].canonical[0];
            let seed_shared = out[&f_cut][1].ids[0];
            const SEED_UV_JITTER: f64 = 1.0e-13; // H-3: dimensionless sub-same_point UV placement difference
            assert!(out.get(&f_cut).is_some_and(|v| v.len() > 1));
            if let Some(arcs) = out.get_mut(&f_cut) {
                arcs[1].points[0][0] += SEED_UV_JITTER;
                arcs.push(FaceArc {
                    points: vec![exact_seed_uv, sib_end_uv],
                    ids: vec![seed_shared, shared_seed_identity(5)],
                    canonical: vec![exact_seed_model, sib_end_model],
                    partner: None,
                    origin: Some((4, f_out)),
                    also: Vec::new(),
                });
            }

            weld_triple_points_with(&mut out, Some(&surfaces));
            assert!(
                out[&f_cut][1].ids.len() > 2,
                "expected synchronized parallel-crossing stations on cut_out arc"
            );

            unify_face_placements(&surfaces, &mut out);
            assert_eq!(
                out[&f_cut][1].points[0], out[&f_cut][2].points[0],
                "synchronized arc must not be skipped by unify_face_placements"
            );
        });
    }
}
