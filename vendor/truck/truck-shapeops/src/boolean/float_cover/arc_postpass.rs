//! Post-trace arc passes: coincident-run merging, placement unification, coplanar imprinting, T-junctions, and triple-point welding.

use truck_certified::formal::exact::CertifiedSign;
use truck_certified::indirect_geom::{
    orient2d_direct, point_in_polygon_explicit, point_on_segment_explicit, IndirectPoint2,
    PointInPolygon,
};

use super::*;

/// Authority A1 helper on `FaceArc`: unified crossing set for one 1-cell
/// `pair` `(lo, hi)`, combining `arc.partner` and every entry in `arc.also`
/// matching `pair`.
pub(super) fn arc_pair_crossing_set(arc: &FaceArc, pair: (u64, u64)) -> nary::LeafSet {
    let key = (pair.0.min(pair.1), pair.0.max(pair.1));
    let mut set = nary::LeafSet::new();
    if let Some(leaf) = arc.partner {
        set.insert(leaf);
    }
    for &(entry_pair, leaf) in &arc.also {
        if entry_pair == key {
            set.insert(leaf);
        }
    }
    set
}

/// Authority A1 helper on `FaceArc`: adds every leaf in `leaves` to `arc` on
/// 1-cell `pair`, preserving `arc.partner` and deduplicating `arc.also`.
/// Empty `leaves` (e.g. non-crossing contacts) adds nothing.
pub(super) fn add_arc_pair_crossings(arc: &mut FaceArc, pair: (u64, u64), leaves: &nary::LeafSet) {
    let key = (pair.0.min(pair.1), pair.0.max(pair.1));
    for leaf in leaves.iter() {
        if arc.partner != Some(leaf) && !arc.also.contains(&(key, leaf)) {
            arc.also.push((key, leaf));
        }
    }
}

/// Remaps `arc.also` 1-cell keys through `map_id`, dropping collapsed
/// zero-length pairs and deduplicating.
fn remap_arc_also_pairs(
    also: Vec<((u64, u64), usize)>,
    mut map_id: impl FnMut(u64) -> u64,
) -> Vec<((u64, u64), usize)> {
    let mut remapped: Vec<((u64, u64), usize)> = Vec::with_capacity(also.len());
    for ((a, b), leaf) in also {
        let ra = map_id(a);
        let rb = map_id(b);
        if ra != rb {
            let entry = ((ra.min(rb), ra.max(rb)), leaf);
            if !remapped.contains(&entry) {
                remapped.push(entry);
            }
        }
    }
    remapped
}

/// Propagates any `arc.also` entries on `old_pair` onto the subdivided chain
/// segments `chain.windows(2)` when an edge is split in-place.
pub(super) fn split_arc_also_pair(arc: &mut FaceArc, old_pair: (u64, u64), chain: &[u64]) {
    if arc.also.is_empty() || chain.len() < 2 {
        return;
    }
    let key = (old_pair.0.min(old_pair.1), old_pair.0.max(old_pair.1));
    let mut carried = nary::LeafSet::new();
    arc.also.retain(|&(pair, leaf)| {
        if pair == key {
            carried.insert(leaf);
            false
        } else {
            true
        }
    });
    if !carried.is_empty() {
        for w in chain.windows(2) {
            if w[0] != w[1] {
                add_arc_pair_crossings(arc, (w[0], w[1]), &carried);
            }
        }
    }
}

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

pub(super) fn drop_coincident_runs_with(
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
    coplanar: &BTreeSet<((usize, u32), (usize, u32))>,
) {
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
        work.reverse();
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
            let mut extra: Vec<(usize, Vec<(u64, u64)>, nary::LeafSet)> = Vec::new();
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
                    let mut dropped_crossings = nary::LeafSet::new();
                    for pair in b.ids[from_b..=to_b].windows(2) {
                        dropped_crossings.union_with(&arc_pair_crossing_set(
                            &b,
                            (pair[0].min(pair[1]), pair[0].max(pair[1])),
                        ));
                    }
                    if !dropped_crossings.is_empty() {
                        extra.push((earlier, run_pairs, dropped_crossings));
                    }
                    replaced = Some(pieces);
                    break 'earlier;
                }
            }
            for (target, pairs, leaves) in extra {
                if let Some(kept_arc) = kept.get_mut(target) {
                    for pair in pairs {
                        add_arc_pair_crossings(kept_arc, pair, &leaves);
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
    let mut places: BTreeMap<u64, [f64; 3]> = BTreeMap::new();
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
    swept.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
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
                    parent[a] = b;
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
    let mut rename: BTreeMap<u64, (u64, [f64; 3])> = BTreeMap::new();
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
            if !arc.also.is_empty() {
                arc.also = remap_arc_also_pairs(std::mem::take(&mut arc.also), |id| {
                    rename.get(&id).map_or(id, |&(rep, _)| rep)
                });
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
const ONE_PLACE_UV: f64 = 1.0e-9;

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
        let mut ordered_places: Vec<(u64, &PlaceSlot)> =
            places.iter().map(|(&id, slot)| (id, slot)).collect();
        ordered_places.sort_unstable_by_key(|&(id, _)| id);
        for (id, slot) in ordered_places {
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
                    if uv != target && gap <= ONE_PLACE_UV {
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
        .max(1.0e-3);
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
                                || dot(a.1, b.1) < 1.0 - 1.0e-12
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
                                        super::incidence::InputUncertainty::from_tau_in(1.0e-6)
                                            .capped_by_feature(1.0e-6, 1.0e-6),
                                    ),
                                super::incidence::ArithmeticBound::of_coords(&box_pts),
                            )
                            .as_f64();
                            if !(0..3).all(|k| a.3[k] <= b.4[k] + pad && b.3[k] <= a.4[k] + pad) {
                                continue;
                            }
                            let coplanar_tol = super::incidence::ExactBand::from_span(geom_extent)
                                .with_arithmetic(super::incidence::ArithmeticBound::of_coords(
                                    &b.5,
                                ));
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
        // (kept index, the 1-cell id pair, unified crossing set carried from dropped arc)
        let mut merged: Vec<(usize, (u64, u64), nary::LeafSet)> = Vec::new();
        let mut keep = vec![true; arcs.len()];
        for (index, arc) in arcs.iter().enumerate() {
            if arc.ids.is_empty() || (!arc.is_border_split() && arc.ids.len() < 2) {
                continue;
            }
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
                for w in forward.windows(2) {
                    let pair = (w[0].min(w[1]), w[0].max(w[1]));
                    let set = arc_pair_crossing_set(arc, pair);
                    if !set.is_empty() {
                        merged.push((kept, pair, set));
                    }
                }
            } else {
                seen.push((forward, split_uv));
            }
        }
        for (kept, pair, set) in merged {
            if let Some(arc) = arcs.get_mut(kept) {
                add_arc_pair_crossings(arc, pair, &set);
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
    const UV_GAP: f64 = 1.0e-9;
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
            arc_boxes.push(bb);
        }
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
                        && (uv[0] < hbb[0] - UV_GAP
                            || uv[0] > hbb[1] + UV_GAP
                            || uv[1] < hbb[2] - UV_GAP
                            || uv[1] > hbb[3] + UV_GAP)
                    {
                        continue;
                    }
                    if hit.ids.contains(&id) {
                        continue;
                    }
                    for segment in 0..hit.points.len().saturating_sub(1) {
                        let (a, b) = (hit.points[segment], hit.points[segment + 1]);
                        if !coplanar_pair
                            && (uv[0] < a[0].min(b[0]) - UV_GAP
                                || uv[0] > a[0].max(b[0]) + UV_GAP
                                || uv[1] < a[1].min(b[1]) - UV_GAP
                                || uv[1] > a[1].max(b[1]) + UV_GAP)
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
                        let weld_gap =
                            super::incidence::InputUncertainty::from_tau_in(ARC_POINT_WELD_GAP)
                                .capped_by_feature(ARC_POINT_WELD_GAP, 1.0e-6)
                                .max(
                                    super::incidence::ArithmeticBound::of_coords(&[model]).as_f64(),
                                );
                        let end_margin = if model_length > 0.0 {
                            (weld_gap / model_length).min(1.0e-6)
                        } else {
                            1.0e-6
                        };
                        if !(t > end_margin && t < 1.0 - end_margin) {
                            continue;
                        }
                        let gx = uv[0] - a[0] - t * dx;
                        let gy = uv[1] - a[1] - t * dy;
                        let gap2 = gx * gx + gy * gy;
                        if !coplanar_pair && gap2 > UV_GAP * UV_GAP {
                            continue;
                        }
                        let gap = gap2.sqrt();
                        let key = (hit.ids[segment], hit.ids[segment + 1]);
                        let tagged = gap > UV_GAP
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
                        if (gap <= UV_GAP || tagged) && insert_keys.insert((curve, key, id)) {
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
            if (0.0..=1.0).contains(&t) && (-1.0e-9..=1.0 + 1.0e-9).contains(&s) {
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
    let inside =
        |x: [f64; 2]| matches!(point_in_polygon_explicit(x, &poly), PointInPolygon::Inside);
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
    let on = same_point_cell(seeds.iter().map(|seed| &seed.model));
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
                let replaced_crossings = if let Some(arcs) = out.get_mut(&host) {
                    let before = arcs.len();
                    // Along the chord: every model point within the coplanar
                    // run ratio of the chord's length from the segment, capped
                    // at a bounded construction tolerance so wide chords never
                    // swallow distinct nearby arcs.
                    let chord = sub(end.2, start.2);
                    let chord2 = dot(chord, chord);
                    let tau_in = Policy::default_construction().tau_in;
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
                    let mut replaced_crossings = nary::LeafSet::new();
                    arcs.retain(|arc| {
                        let drop = (same_ends(arc) || along(arc))
                            && arc
                                .origin
                                .is_some_and(|origin| replaceable.contains(&(host, origin.0)));
                        if drop {
                            for w in arc.ids.windows(2) {
                                replaced_crossings
                                    .union_with(&arc_pair_crossing_set(arc, (w[0], w[1])));
                            }
                            if arc.ids.len() < 2 {
                                if let Some(leaf) = arc.partner {
                                    replaced_crossings.insert(leaf);
                                }
                            }
                        }
                        !drop
                    });
                    super::witness::event_by(
                        "cover",
                        "coplanar_imprint_replaced",
                        (before - arcs.len()) as u64,
                    ); // @witness(cover.coplanar_imprint_replaced)
                    if !replaced_crossings.is_empty() {
                        for arc in arcs.iter_mut() {
                            if same_ends(arc) {
                                let pairs: Vec<(u64, u64)> =
                                    arc.ids.windows(2).map(|w| (w[0], w[1])).collect();
                                for pair in pairs {
                                    add_arc_pair_crossings(arc, pair, &replaced_crossings);
                                }
                            }
                        }
                    }
                    replaced_crossings
                } else {
                    nary::LeafSet::new()
                };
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
                            let mut chain_ids = Vec::with_capacity(chain.len() + 2);
                            let end_id = arc.ids[k];
                            chain_ids.push(arc.ids[k - 1]);
                            for (offset, point) in chain.into_iter().enumerate() {
                                chain_ids.push(point.0);
                                arc.ids.insert(k + offset, point.0);
                                arc.points.insert(k + offset, point.1);
                                arc.canonical.insert(k + offset, point.2);
                            }
                            chain_ids.push(end_id);
                            split_arc_also_pair(arc, (start.0, end.0), &chain_ids);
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
                if !replaced_crossings.is_empty() {
                    let pairs: Vec<(u64, u64)> = arc.ids.windows(2).map(|w| (w[0], w[1])).collect();
                    for pair in pairs {
                        add_arc_pair_crossings(&mut arc, pair, &replaced_crossings);
                    }
                }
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

/// Arc points closer than this in model space are one point.
pub(super) const ARC_POINT_WELD_GAP: f64 = 1.0e-6;

pub(super) fn weld_coincident_arc_points(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    let max_abs = out
        .values()
        .flat_map(|arcs| arcs.iter())
        .flat_map(|arc| arc.canonical.iter())
        .flat_map(|p| p.iter())
        .filter(|x| x.is_finite())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    let gap_limit = super::incidence::InputUncertainty::from_tau_in(ARC_POINT_WELD_GAP)
        .capped_by_feature(ARC_POINT_WELD_GAP, 1.0e-6)
        .max(super::incidence::ArithmeticBound::of_magnitude(max_abs).as_f64());
    // Spike tips (arc ordinals 0x00d0_0000 and up) only split a border and
    // are dropped as slits; two tips a fraction of gap_limit from one border point
    // on two faces are different points and never weld.
    let is_spike = |id: u64| ((id >> 24) & 0x00ff_ffff) >= 0x00d0_0000;
    let is_arc_point =
        |id: u64| (SHARED_ARC_BASE..TRIPLE_POINT_BASE).contains(&id) && !is_spike(id);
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
                let dropped = arc.ids[1];
                let kept_end = arc.ids[0];
                if !arc.also.is_empty() {
                    arc.also = remap_arc_also_pairs(std::mem::take(&mut arc.also), |id| {
                        if id == dropped {
                            kept_end
                        } else {
                            id
                        }
                    });
                }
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
                let dropped = arc.ids[index];
                let kept_end = arc.ids[arc.ids.len() - 1];
                if !arc.also.is_empty() {
                    arc.also = remap_arc_also_pairs(std::mem::take(&mut arc.also), |id| {
                        if id == dropped {
                            kept_end
                        } else {
                            id
                        }
                    });
                }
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
    points.sort_by(|left, right| {
        left.1[0]
            .total_cmp(&right.1[0])
            .then_with(|| left.1[1].total_cmp(&right.1[1]))
            .then_with(|| left.1[2].total_cmp(&right.1[2]))
            .then_with(|| left.0.cmp(&right.0))
    });
    // Tilted-axis 1D sort-and-sweep: unit direction with irrational ratios so
    // no axis-aligned plane piles up at one coordinate. By Cauchy-Schwarz,
    // |p.d - q.d| <= ||p - q||, so scanning proj_j - proj_i <= sweep_tol has
    // zero false negatives while avoiding 27-cell hash-grid probing.
    const SWEEP_DIR: [f64; 3] = [0.8023039618207144, 0.4958511160448078, 0.3323251789861733];
    let sweep_tol = gap_limit * (1.0 + 1.0e-9) + 1.0e-15;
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
    swept.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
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
            if (pi[0] - pj[0]).abs() <= gap_limit
                && (pi[1] - pj[1]).abs() <= gap_limit
                && (pi[2] - pj[2]).abs() <= gap_limit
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
    let merge_boxes = |a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])| {
        (
            [a.0[0].min(b.0[0]), a.0[1].min(b.0[1]), a.0[2].min(b.0[2])],
            [a.1[0].max(b.1[0]), a.1[1].max(b.1[1]), a.1[2].max(b.1[2])],
        )
    };
    let box_diag = |b: ([f64; 3], [f64; 3])| {
        ((b.1[0] - b.0[0]).powi(2) + (b.1[1] - b.0[1]).powi(2) + (b.1[2] - b.0[2]).powi(2)).sqrt()
    };
    let mut first_of: rustc_hash::FxHashMap<u64, usize> = rustc_hash::FxHashMap::default();
    for (index, (id, _)) in points.iter().enumerate() {
        let first = *first_of.entry(*id).or_insert(index);
        let (a, b) = (root(&mut parent, first), root(&mut parent, index));
        if a != b {
            parent[b] = a;
            cluster_box[a] = merge_boxes(cluster_box[a], cluster_box[b]);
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
        if gap <= gap_limit {
            let (a, b) = (root(&mut parent, index), root(&mut parent, other_index));
            if a != b {
                let merged = merge_boxes(cluster_box[a], cluster_box[b]);
                if box_diag(merged) > 2.0 * gap_limit {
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
                arc.also = remap_arc_also_pairs(std::mem::take(&mut arc.also), |id| {
                    target.get(&id).map_or(id, |&(k, _)| k)
                });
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

/// A crossing this close to either end of a segment, as a fraction of the
/// segment, is that polyline vertex, which already carries an identity
/// (H-3: dimensionless segment parameter).
pub(super) const CROSSING_END_MARGIN: f64 = 1.0e-9;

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

/// True iff `a0` and `a1` are copies of the same traced arc running in opposite
/// identity directions (supports both open arcs and closed loops).
fn arcs_reversed(a0: &FaceArc, a1: &FaceArc) -> bool {
    a0.ids.len() == a1.ids.len()
        && a0.ids.len() >= 2
        && a0.ids.iter().rev().eq(a1.ids.iter())
        && a0.ids != a1.ids
}

/// Damped Gauss-Newton / Levenberg-Marquardt least-squares solver for the
/// common 3D point of `k >= 3` surfaces `S_i(u_i, v_i) ~ P`.
/// Returns `(uvs, point, max_surface_residual)` when finite and converged.
fn solve_multi_surface_point(
    surfaces: &[&SharedSurface],
    start: &[[f64; 2]],
) -> Option<(Vec<[f64; 2]>, [f64; 3], f64)> {
    let k = surfaces.len();
    if k < 3 || start.len() != k {
        return None;
    }
    if !start
        .iter()
        .all(|uv| uv[0].is_finite() && uv[1].is_finite())
    {
        return None;
    }
    let mut uvs = start.to_vec();
    let eval_points = |uvs: &[[f64; 2]]| -> Option<Vec<[f64; 3]>> {
        let mut pts = Vec::with_capacity(uvs.len());
        for (surf, uv) in surfaces.iter().zip(uvs.iter()) {
            let p = surf.subs(uv[0], uv[1]);
            if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
                return None;
            }
            pts.push([p.x, p.y, p.z]);
        }
        Some(pts)
    };
    let mean_of = |pts: &[[f64; 3]]| -> [f64; 3] {
        let inv = 1.0 / pts.len() as f64;
        let mut m = [0.0f64; 3];
        for p in pts {
            m[0] += p[0] * inv;
            m[1] += p[1] * inv;
            m[2] += p[2] * inv;
        }
        m
    };
    let mut pts = eval_points(&uvs)?;
    let mut center = mean_of(&pts);
    let mut lambda = 1.0e-12_f64;

    for _ in 0..30 {
        let scale = super::incidence::current_model_extent()
            .unwrap_or(1.0)
            .max(1.0e-12);
        let mut err2 = 0.0_f64;
        let mut max_res = 0.0_f64;
        for p in &pts {
            let d2 = (p[0] - center[0]).powi(2)
                + (p[1] - center[1]).powi(2)
                + (p[2] - center[2]).powi(2);
            err2 += d2;
            max_res = max_res.max(d2.sqrt());
        }
        let converge_tol = (1.0e-12
            * super::incidence::current_model_extent()
                .unwrap_or(1.0)
                .max(1.0e-12))
        .max(super::incidence::ArithmeticBound::of_coords(&[center]).as_f64());
        if max_res <= converge_tol {
            return Some((uvs, center, max_res));
        }
        // Per-surface 2x2 metric inverse and normal projector Q_i = I - J_i A_i^{-1} J_i^T.
        let mut jac_inv: Vec<([f64; 3], [f64; 3], [[f64; 2]; 2])> = Vec::with_capacity(k);
        let mut h = [[0.0f64; 3]; 3];
        let mut rhs = [0.0f64; 3];
        for (i, (surf, uv)) in surfaces.iter().zip(uvs.iter()).enumerate() {
            let du_v = surf.uder(uv[0], uv[1]);
            let dv_v = surf.vder(uv[0], uv[1]);
            let du = [du_v.x, du_v.y, du_v.z];
            let dv = [dv_v.x, dv_v.y, dv_v.z];
            if !du.iter().chain(dv.iter()).all(|x| x.is_finite()) {
                return None;
            }
            let dot3 = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let g00 = dot3(du, du);
            let g01 = dot3(du, dv);
            let g11 = dot3(dv, dv);
            let reg = 1.0e-14 * (g00 + g11).max(1.0e-24 * scale * scale);
            let a00 = g00 + reg;
            let a11 = g11 + reg;
            let det = a00 * a11 - g01 * g01;
            if !(det.is_finite() && det > 0.0) {
                return None;
            }
            let inv_a = [[a11 / det, -g01 / det], [-g01 / det, a00 / det]];
            let apply_q = |v: [f64; 3]| -> [f64; 3] {
                let c0 = dot3(du, v);
                let c1 = dot3(dv, v);
                let w0 = inv_a[0][0] * c0 + inv_a[0][1] * c1;
                let w1 = inv_a[1][0] * c0 + inv_a[1][1] * c1;
                [
                    v[0] - (du[0] * w0 + dv[0] * w1),
                    v[1] - (du[1] * w0 + dv[1] * w1),
                    v[2] - (du[2] * w0 + dv[2] * w1),
                ]
            };
            for col in 0..3 {
                let mut e = [0.0f64; 3];
                if let Some(slot) = e.get_mut(col) {
                    *slot = 1.0;
                }
                let qcol = apply_q(e);
                for row in 0..3 {
                    h[row][col] += qcol[row];
                }
            }
            let diff = [
                pts[i][0] - center[0],
                pts[i][1] - center[1],
                pts[i][2] - center[2],
            ];
            let qdiff = apply_q(diff);
            for axis in 0..3 {
                rhs[axis] += qdiff[axis];
            }
            jac_inv.push((du, dv, inv_a));
        }

        let trace_h = (h[0][0] + h[1][1] + h[2][2]).max(1.0e-24);
        let mut accepted = false;
        let mut trial_lambda = lambda * 0.25;
        for _ in 0..10 {
            let mut m = [[0.0f64; 4]; 3];
            let damp = trial_lambda * trace_h;
            for r in 0..3 {
                for c in 0..3 {
                    m[r][c] = h[r][c];
                }
                m[r][r] += damp;
                m[r][3] = rhs[r];
            }
            let Some(dp) = solve_3x3(m) else {
                trial_lambda *= 10.0;
                continue;
            };
            let cand_center = [center[0] + dp[0], center[1] + dp[1], center[2] + dp[2]];
            let mut cand_uvs = Vec::with_capacity(k);
            for (i, &(du, dv, inv_a)) in jac_inv.iter().enumerate() {
                let target = [
                    cand_center[0] - pts[i][0],
                    cand_center[1] - pts[i][1],
                    cand_center[2] - pts[i][2],
                ];
                let c0 = du[0] * target[0] + du[1] * target[1] + du[2] * target[2];
                let c1 = dv[0] * target[0] + dv[1] * target[1] + dv[2] * target[2];
                let du_step = inv_a[0][0] * c0 + inv_a[0][1] * c1;
                let dv_step = inv_a[1][0] * c0 + inv_a[1][1] * c1;
                if !(du_step.is_finite() && dv_step.is_finite()) {
                    cand_uvs.clear();
                    break;
                }
                cand_uvs.push([uvs[i][0] + du_step, uvs[i][1] + dv_step]);
            }
            if cand_uvs.len() != k {
                trial_lambda *= 10.0;
                continue;
            }
            let Some(cand_pts) = eval_points(&cand_uvs) else {
                trial_lambda *= 10.0;
                continue;
            };
            let cand_mean = mean_of(&cand_pts);
            let mut cand_err2 = 0.0_f64;
            for p in &cand_pts {
                cand_err2 += (p[0] - cand_mean[0]).powi(2)
                    + (p[1] - cand_mean[1]).powi(2)
                    + (p[2] - cand_mean[2]).powi(2);
            }
            let step_norm = (dp[0] * dp[0] + dp[1] * dp[1] + dp[2] * dp[2]).sqrt();
            if cand_err2 <= err2 || step_norm <= 1.0e-13 * scale {
                uvs = cand_uvs;
                pts = cand_pts;
                center = cand_mean;
                lambda = trial_lambda.max(1.0e-15);
                accepted = true;
                if step_norm <= 1.0e-13 * scale
                    && (err2 - cand_err2).abs() <= 1.0e-24 * scale * scale
                {
                    let max_res = pts
                        .iter()
                        .map(|p| {
                            ((p[0] - center[0]).powi(2)
                                + (p[1] - center[1]).powi(2)
                                + (p[2] - center[2]).powi(2))
                            .sqrt()
                        })
                        .fold(0.0_f64, f64::max);
                    return Some((uvs, center, max_res));
                }
                break;
            }
            trial_lambda *= 10.0;
        }
        if !accepted {
            break;
        }
    }

    let max_res = pts
        .iter()
        .map(|p| {
            ((p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2) + (p[2] - center[2]).powi(2))
                .sqrt()
        })
        .fold(0.0_f64, f64::max);
    max_res.is_finite().then_some((uvs, center, max_res))
}

fn solve_3x3(mut m: [[f64; 4]; 3]) -> Option<[f64; 3]> {
    let scale = m
        .iter()
        .flat_map(|row| row[..3].iter())
        .fold(0.0_f64, |acc, v| acc.max(v.abs()));
    if !(scale > 0.0) {
        return None;
    }
    for col in 0..3 {
        let pivot = (col..3).max_by(|&a, &b| m[a][col].abs().total_cmp(&m[b][col].abs()))?;
        if m[pivot][col].abs() <= 1.0e-15 * scale {
            return None;
        }
        m.swap(col, pivot);
        for row in (col + 1)..3 {
            let factor = m[row][col] / m[col][col];
            for k in col..4 {
                m[row][k] -= factor * m[col][k];
            }
        }
    }
    let mut x = [0.0f64; 3];
    for row in (0..3).rev() {
        let mut v = m[row][3];
        for k in (row + 1)..3 {
            v -= m[row][k] * x[k];
        }
        x[row] = v / m[row][row];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// Canonical cyclic order of 4 rays around `center`, rotated so ray `0` is
/// first. Returns `None` if any ray collapses or two rays become collinear.
fn cyclic_order_4(center: [f64; 2], rays: [[f64; 2]; 4]) -> Option<[usize; 4]> {
    let mut items: Vec<(f64, [f64; 2], usize)> = Vec::with_capacity(4);
    for (idx, pt) in rays.iter().enumerate() {
        let dx = pt[0] - center[0];
        let dy = pt[1] - center[1];
        let len = dx.hypot(dy);
        if !(len > 1.0e-14 && len.is_finite()) {
            return None;
        }
        items.push((dy.atan2(dx), [dx / len, dy / len], idx));
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    for i in 0..4 {
        let u = items[i].1;
        let v = items[(i + 1) % 4].1;
        let cross = u[0] * v[1] - u[1] * v[0];
        let dot = u[0] * v[0] + u[1] * v[1];
        if cross.abs() <= 1.0e-14 && dot > 0.0 {
            return None;
        }
    }
    let pos0 = items.iter().position(|x| x.2 == 0)?;
    Some([
        items[pos0].2,
        items[(pos0 + 1) % 4].2,
        items[(pos0 + 2) % 4].2,
        items[(pos0 + 3) % 4].2,
    ])
}

/// Extracts an outgoing UV ray along `arc` from `crossing.uv`, stepping past
/// tiny chord segments so chord-sag shifts do not spuriously flip cyclic order.
fn stepped_arc_ray(
    arc: &FaceArc,
    seg: usize,
    center: [f64; 2],
    forward: bool,
    min_dist: f64,
) -> Option<[f64; 2]> {
    if forward {
        let mut idx = (seg + 1).min(arc.points.len().saturating_sub(1));
        while idx + 1 < arc.points.len() {
            let p = arc.points[idx];
            if (p[0] - center[0]).hypot(p[1] - center[1]) >= min_dist {
                return Some(p);
            }
            idx += 1;
        }
        arc.points.get(idx).copied()
    } else {
        let mut idx = seg.min(arc.points.len().saturating_sub(1));
        while idx > 0 {
            let p = arc.points[idx];
            if (p[0] - center[0]).hypot(p[1] - center[1]) >= min_dist {
                return Some(p);
            }
            idx -= 1;
        }
        arc.points.first().copied()
    }
}

/// Evaluates and welds one incidence cluster (of any arity `k >= 3`), enforcing:
/// - complete carrier coverage across all cluster faces and arcs,
/// - least-squares surface residual within `tau_in` (and `same_point` across
///   multi-triple merges when `k >= 4`),
/// - local cyclic embedding preservation (no edge/sector collapse or ray flip).
/// Returns `true` if welded, `false` if left unmerged (with `dlog`/residual).
fn try_weld_incidence_cluster(
    out: &BTreeMap<FaceKey2, Vec<FaceArc>>,
    surfaces: Option<&BTreeMap<FaceKey2, SharedSurface>>,
    group: &[&ArcCrossing],
    tau_in: f64,
    next_id: &mut u64,
    obligations: &mut Vec<super::subdivision::Obligation>,
) -> bool {
    if group.len() < 2 {
        super::witness::event("cover", "triple_point_single"); // @witness(cover.triple_point_single)
        return false;
    }
    let host_faces: BTreeSet<FaceKey2> = group.iter().map(|c| c.face).collect();
    if host_faces.len() < 3 {
        super::witness::event("cover", "triple_point_incomplete"); // @witness(cover.triple_point_incomplete)
        return false;
    }
    let mut all_triple_faces: BTreeSet<FaceKey2> = BTreeSet::new();
    for c in group {
        for &f in &c.triple {
            all_triple_faces.insert(f);
        }
    }
    if all_triple_faces != host_faces {
        super::witness::event("cover", "triple_point_incomplete"); // @witness(cover.triple_point_incomplete)
        return false;
    }
    // Check that each triple on a face is consistent (at most one crossing per unordered arc pair on a face).
    let mut seen_pair_on_face: BTreeSet<(FaceKey2, usize, usize)> = BTreeSet::new();
    for c in group {
        let a = c.arcs[0].0.min(c.arcs[1].0);
        let b = c.arcs[0].0.max(c.arcs[1].0);
        if !seen_pair_on_face.insert((c.face, a, b)) {
            super::witness::event("cover", "triple_point_ambiguous"); // @witness(cover.triple_point_ambiguous)
            return false;
        }
    }

    let mut model = [0.0f64; 3];
    for crossing in group {
        for (axis, value) in model.iter_mut().enumerate() {
            *value += crossing.model.get(axis).copied().unwrap_or(0.0) / group.len() as f64;
            // @allow(R2-semantic-default): axis < 3 always; the default is unreachable
        }
    }

    let face_list: Vec<FaceKey2> = host_faces.iter().copied().collect();
    let k = face_list.len();
    let mut uv_init_by_face: BTreeMap<FaceKey2, [f64; 2]> = BTreeMap::new();
    for &face in &face_list {
        let mut sum = [0.0f64; 2];
        let mut count = 0usize;
        for c in group {
            if c.face == face {
                sum[0] += c.uv[0];
                sum[1] += c.uv[1];
                count += 1;
            }
        }
        if count == 0 {
            return false;
        }
        uv_init_by_face.insert(face, [sum[0] / count as f64, sum[1] / count as f64]);
    }

    let log_unmerged = |outcome: &'static str,
                        gap: f64,
                        allow_name: &'static str,
                        allow: f64,
                        pt: [f64; 3],
                        detail: String| {
        super::witness::event("cover", "incidence_cluster_unmerged"); // @witness(cover.incidence_cluster_unmerged)
        super::dlog::record("cover", "incidence_cluster_unmerged")
            .outcome(outcome)
            .gap(gap, allow_name, allow)
            .point(pt)
            .text(|| detail)
            .emit();
    };

    let mut solved_uv: BTreeMap<FaceKey2, [f64; 2]> = BTreeMap::new();
    if let Some(surfaces_map) = surfaces {
        let Some(surf_refs): Option<Vec<&SharedSurface>> =
            face_list.iter().map(|f| surfaces_map.get(f)).collect()
        else {
            log_unmerged(
                "missing_surface",
                f64::NAN,
                "tau_in",
                tau_in,
                model,
                format!("k={k} missing surface in cluster"),
            );
            return false;
        };
        let uvs_init: Vec<[f64; 2]> = face_list.iter().map(|f| uv_init_by_face[f]).collect();
        // Check initial model agreement on the surfaces before deciding whether
        // a large Newton step along a grazing curve can fall back to `model`.
        let init_surface_residual = face_list
            .iter()
            .zip(surf_refs.iter())
            .map(|(f, s)| {
                let uv = uv_init_by_face[f];
                let q = s.subs(uv[0], uv[1]);
                ((q.x - model[0]).powi(2) + (q.y - model[1]).powi(2) + (q.z - model[2]).powi(2))
                    .sqrt()
            })
            .fold(0.0_f64, f64::max);
        let init_cluster_spread = group
            .iter()
            .map(|c| {
                ((c.model[0] - model[0]).powi(2)
                    + (c.model[1] - model[1]).powi(2)
                    + (c.model[2] - model[2]).powi(2))
                .sqrt()
            })
            .fold(0.0_f64, f64::max);
        let solved = if k == 3 {
            super::realization::solve_triple_point(
                [surf_refs[0], surf_refs[1], surf_refs[2]],
                [uvs_init[0], uvs_init[1], uvs_init[2]],
            )
            .map(|(uvs3, pt)| {
                let res = [0, 1, 2]
                    .into_iter()
                    .map(|i| {
                        let q = surf_refs[i].subs(uvs3[i][0], uvs3[i][1]);
                        ((q.x - pt[0]).powi(2) + (q.y - pt[1]).powi(2) + (q.z - pt[2]).powi(2))
                            .sqrt()
                    })
                    .fold(0.0_f64, f64::max);
                (uvs3.to_vec(), pt, res)
            })
        } else {
            solve_multi_surface_point(&surf_refs, &uvs_init)
        };
        if let Some((uvs_out, point, surface_residual)) = solved {
            let in_domains = surf_refs.iter().zip(uvs_out.iter()).all(|(s, uv)| {
                let dom = s.domain();
                uv[0] >= dom.u[0] - 1.0e-9
                    && uv[0] <= dom.u[1] + 1.0e-9
                    && uv[1] >= dom.v[0] - 1.0e-9
                    && uv[1] <= dom.v[1] + 1.0e-9
            });
            let crossing_shift = group
                .iter()
                .map(|c| {
                    ((point[0] - c.model[0]).powi(2)
                        + (point[1] - c.model[1]).powi(2)
                        + (point[2] - c.model[2]).powi(2))
                    .sqrt()
                })
                .fold(0.0_f64, f64::max);
            // For k >= 4 multi-surface merges, require the exact surface residual
            // to stay within the coincidence scale (bounded by tau_in) so nearby
            // thin-feature triple points cannot collapse into one vertex.
            let same_pt = super::incidence::same_point(&[point]);
            let (residual_limit, residual_name) = if k >= 4 && same_pt < tau_in {
                (same_pt, "same_point")
            } else {
                (tau_in, "tau_in")
            };
            if in_domains
                && surface_residual.is_finite()
                && surface_residual <= residual_limit
                && crossing_shift.is_finite()
                && crossing_shift <= tau_in
            {
                super::witness::event("cover", "triple_point_solved"); // @witness(cover.triple_point_solved)
                if k == 3 {
                    if let (Some(i0), Some(i1), Some(i2)) = (
                        surf_refs[0].span_index(),
                        surf_refs[1].span_index(),
                        surf_refs[2].span_index(),
                    ) {
                        let h = 1.0e-6;
                        if let (Ok(b0), Ok(b1), Ok(b2), Ok(b3), Ok(b4), Ok(b5)) = (
                            crate::boolean::interval::Interval::try_from((
                                uvs_out[0][0] - h,
                                uvs_out[0][0] + h,
                            )),
                            crate::boolean::interval::Interval::try_from((
                                uvs_out[0][1] - h,
                                uvs_out[0][1] + h,
                            )),
                            crate::boolean::interval::Interval::try_from((
                                uvs_out[1][0] - h,
                                uvs_out[1][0] + h,
                            )),
                            crate::boolean::interval::Interval::try_from((
                                uvs_out[1][1] - h,
                                uvs_out[1][1] + h,
                            )),
                            crate::boolean::interval::Interval::try_from((
                                uvs_out[2][0] - h,
                                uvs_out[2][0] + h,
                            )),
                            crate::boolean::interval::Interval::try_from((
                                uvs_out[2][1] - h,
                                uvs_out[2][1] + h,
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
                }
                model = point;
                for (face, uv) in face_list.iter().zip(uvs_out) {
                    solved_uv.insert(*face, uv);
                }
            } else {
                super::witness::event("cover", "triple_point_solve_rejected"); // @witness(cover.triple_point_solve_rejected)
                                                                               // If k == 3 and the chord crossings themselves already lie on
                                                                               // all 3 surfaces within tau_in (shallow grazing intersection where
                                                                               // Newton slid > tau_in along the tangent), keep the chord mean.
                if k == 3
                    && init_surface_residual.is_finite()
                    && init_surface_residual <= tau_in
                    && init_cluster_spread.is_finite()
                    && init_cluster_spread <= tau_in
                {
                    // Keep chord mean on shallow grazing k == 3 intersections.
                } else {
                    let (allow, allow_name) = if surface_residual > residual_limit || !in_domains {
                        (residual_limit, residual_name)
                    } else {
                        (tau_in, "tau_in")
                    };
                    log_unmerged(
                        if surface_residual > residual_limit || !in_domains {
                            "surface_residual_exceeded"
                        } else {
                            "crossing_shift_exceeded"
                        },
                        surface_residual.max(crossing_shift),
                        allow_name,
                        allow,
                        model,
                        format!(
                            "k={k} surface_residual={surface_residual:.3e} crossing_shift={crossing_shift:.3e} init_res={init_surface_residual:.3e} in_domains={in_domains} limit={allow:.3e}"
                        ),
                    );
                    return false;
                }
            }
        } else {
            super::witness::event("cover", "triple_point_solve_failed"); // @witness(cover.triple_point_solve_failed)
            if k == 3
                && init_surface_residual.is_finite()
                && init_surface_residual <= tau_in
                && init_cluster_spread.is_finite()
                && init_cluster_spread <= tau_in
            {
                // Keep chord mean when k == 3 chord crossings already lie within tau_in.
            } else {
                log_unmerged(
                    "solve_failed",
                    init_surface_residual,
                    "tau_in",
                    tau_in,
                    model,
                    format!(
                        "k={k} least-squares solve failed (init_res={init_surface_residual:.3e})"
                    ),
                );
                return false;
            }
        }
    }

    // Local cyclic embedding postcondition:
    // Every crossing whose stepped outgoing UV rays have a well-defined cyclic
    // order must preserve that cyclic order around `new_uv` without collapsing
    // rays. For k == 3, fall back to chord `crossing.uv`/`model` on short-chord
    // flips instead of dropping the weld.
    let mut cyclic_revert_k3 = false;
    if !solved_uv.is_empty() {
        for crossing in group {
            let Some(&new_uv) = solved_uv.get(&crossing.face) else {
                continue;
            };
            let Some(face_arcs) = out.get(&crossing.face) else {
                return false;
            };
            let ((oa, sa, _), (ob, sb, _)) = (crossing.arcs[0], crossing.arcs[1]);
            let Some(arc_a) = face_arcs
                .iter()
                .find(|a| a.origin.is_some_and(|o| o.0 == oa))
            else {
                return false;
            };
            let Some(arc_b) = face_arcs
                .iter()
                .find(|a| a.origin.is_some_and(|o| o.0 == ob))
            else {
                return false;
            };
            let shift = (new_uv[0] - crossing.uv[0]).hypot(new_uv[1] - crossing.uv[1]);
            let min_dist = (shift * 2.0).max(1.0e-12);
            let (Some(pa0), Some(pa1), Some(pb0), Some(pb1)) = (
                stepped_arc_ray(arc_a, sa, crossing.uv, false, min_dist),
                stepped_arc_ray(arc_a, sa, crossing.uv, true, min_dist),
                stepped_arc_ray(arc_b, sb, crossing.uv, false, min_dist),
                stepped_arc_ray(arc_b, sb, crossing.uv, true, min_dist),
            ) else {
                return false;
            };
            let rays = [pa0, pb0, pa1, pb1];
            if let Some(ord_before) = cyclic_order_4(crossing.uv, rays) {
                let ord_after = cyclic_order_4(new_uv, rays);
                if ord_after.is_none() || ord_after != Some(ord_before) {
                    if k == 3 {
                        cyclic_revert_k3 = true;
                        break;
                    }
                    let outcome = if ord_after.is_none() {
                        "cyclic_embedding_collapsed"
                    } else {
                        "cyclic_embedding_flipped"
                    };
                    log_unmerged(
                        outcome,
                        shift,
                        "tau_in",
                        tau_in,
                        model,
                        format!("k={k} cyclic embedding changed at face {:?}", crossing.face),
                    );
                    return false;
                }
            }
        }
    }
    if cyclic_revert_k3 {
        let mut mean_model = [0.0f64; 3];
        for crossing in group {
            for (axis, value) in mean_model.iter_mut().enumerate() {
                *value += crossing.model.get(axis).copied().unwrap_or(0.0) / group.len() as f64;
                // @allow(R2-semantic-default): axis < 3 always; the default is unreachable
            }
        }
        model = mean_model;
        solved_uv.clear();
    }

    // Per arc: collect entries grouped by the two incident faces.
    let mut carriers: BTreeMap<usize, BTreeMap<FaceKey2, Vec<(f64, [f64; 2])>>> = BTreeMap::new();
    for crossing in group {
        let uv_here = solved_uv
            .get(&crossing.face)
            .copied()
            .unwrap_or(crossing.uv);
        for &(ordinal, segment, t) in &crossing.arcs {
            carriers
                .entry(ordinal)
                .or_default()
                .entry(crossing.face)
                .or_default()
                .push((segment as f64 + t, uv_here));
        }
    }

    // Prepare obligations per arc, checking carrier completeness & no-swallow.
    let mut pending_obs: Vec<(super::subdivision::Obligation, bool)> = Vec::new();
    for (ordinal, by_face) in carriers {
        if by_face.len() != 2 {
            super::witness::event("cover", "triple_point_incomplete_arc"); // @witness(cover.triple_point_incomplete_arc)
            if k >= 4 {
                return false;
            }
            continue;
        }
        let mut iter = by_face.into_iter();
        let (Some((f0, pts0)), Some((f1, pts1))) = (iter.next(), iter.next()) else {
            if k >= 4 {
                return false;
            }
            continue;
        };
        let f0_arc = out.get(&f0).and_then(|arcs| {
            arcs.iter()
                .find(|arc| arc.origin.is_some_and(|o| o.0 == ordinal))
        });
        let f1_arc = out.get(&f1).and_then(|arcs| {
            arcs.iter()
                .find(|arc| arc.origin.is_some_and(|o| o.0 == ordinal))
        });
        let (Some(a0), Some(a1)) = (f0_arc, f1_arc) else {
            super::witness::event("cover", "triple_point_copy_mismatch"); // @witness(cover.triple_point_copy_mismatch)
            if k >= 4 {
                return false;
            }
            continue;
        };
        let rev = arcs_reversed(a0, a1);
        let len_m1 = (a0.ids.len().saturating_sub(1)) as f64;
        let norm1: Vec<f64> = pts1
            .iter()
            .map(|&(p, _)| if rev { len_m1 - p } else { p })
            .collect();
        let p0_min = pts0.iter().map(|&(p, _)| p).fold(f64::INFINITY, f64::min);
        let p0_max = pts0
            .iter()
            .map(|&(p, _)| p)
            .fold(f64::NEG_INFINITY, f64::max);
        let p1_min = norm1.iter().copied().fold(f64::INFINITY, f64::min);
        let p1_max = norm1.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let p_lo = p0_min.min(p1_min);
        let p_hi = p0_max.max(p1_max);
        let p_mean = (pts0.iter().map(|&(p, _)| p).sum::<f64>() + norm1.iter().sum::<f64>())
            / (pts0.len() + norm1.len()) as f64;

        let lo = (p_lo.floor().max(0.0) as usize).min(a0.ids.len().saturating_sub(2));
        let hi = ((p_hi.floor().max(0.0) as usize) + 1).min(a0.ids.len().saturating_sub(1));
        if lo >= hi {
            super::witness::event("cover", "triple_point_copy_mismatch"); // @witness(cover.triple_point_copy_mismatch)
            if k >= 4 {
                return false;
            }
            continue;
        }
        let skew = hi - lo > 1;
        // For multi-surface (k >= 4) clusters, a skewed span may only replace
        // intermediate sample/arc stations, never an existing shared vertex.
        if skew && k >= 4 {
            let swallows_shared = ((lo + 1)..hi).any(|idx| {
                a0.ids
                    .get(idx)
                    .is_some_and(|&vid| vid < SHARED_ARC_BASE || vid >= TRIPLE_POINT_BASE)
            });
            if swallows_shared {
                log_unmerged(
                    "embedding_swallow_refused",
                    f64::NAN,
                    "tau_in",
                    tau_in,
                    model,
                    format!("k={k} arc={ordinal} span {lo}..{hi} contains shared vertex"),
                );
                return false;
            }
        }
        let (Some(&from), Some(&to)) = (a0.ids.get(lo), a0.ids.get(hi)) else {
            super::witness::event("cover", "triple_point_copy_mismatch"); // @witness(cover.triple_point_copy_mismatch)
            if k >= 4 {
                return false;
            }
            continue;
        };
        let uv0 = pts0.first().map(|x| x.1).unwrap_or([0.0, 0.0]);
        let uv1 = pts1.first().map(|x| x.1).unwrap_or([0.0, 0.0]);
        let mut uv = BTreeMap::new();
        uv.insert(f0, uv0);
        uv.insert(f1, uv1);
        let t_norm = ((p_mean - lo as f64) / (hi - lo) as f64).clamp(0.0, 1.0);
        pending_obs.push((
            super::subdivision::Obligation {
                from,
                to,
                t: t_norm,
                id: 0, // assigned after all arcs pass
                model,
                uv,
                curve: Some(ordinal),
                replaces: skew,
            },
            skew,
        ));
    }

    if pending_obs.is_empty() {
        return false;
    }
    let id = TRIPLE_POINT_BASE | (*next_id & 0x0fff_ffff_ffff_ffff);
    *next_id += 1;
    for (mut ob, skew) in pending_obs {
        ob.id = id;
        super::witness::event_if("cover", "triple_point_skew", skew); // @witness(cover.triple_point_skew)
        obligations.push(ob);
    }
    super::witness::event("cover", "triple_point_welded"); // @witness(cover.triple_point_welded)
    if k > 3 {
        super::witness::event("cover", "multi_surface_point_welded"); // @witness(cover.multi_surface_point_welded)
    }
    true
}

/// [`weld_triple_points`], with the faces' exact surfaces: a cluster of `k >= 3`
/// intersecting faces is solved by exact/least-squares surface intersection
/// within `tau_in` and validated against the local cyclic embedding
/// postcondition. Clusters exceeding `tau_in` or violating local embedding are
/// left unmerged (with logged `dlog`/residual) so thin-feature triple points do
/// not collapse.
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

    // Determine canonical arc orientation for each ordinal so forward and
    // reversed copies align in parameter space.
    let mut arc_copies: BTreeMap<usize, Vec<(FaceKey2, &FaceArc)>> = BTreeMap::new();
    for (&face, arcs) in out.iter() {
        for arc in arcs {
            if let Some((ordinal, _)) = arc.origin {
                arc_copies.entry(ordinal).or_default().push((face, arc));
            }
        }
    }
    let mut arc_rev_hi: BTreeMap<usize, (FaceKey2, usize, bool)> = BTreeMap::new();
    for (ordinal, list) in &arc_copies {
        if let [(f0, a0), (f1, a1)] = list.as_slice() {
            if f0 != f1 {
                let rev = arcs_reversed(a0, a1);
                arc_rev_hi.insert(*ordinal, (*f1, a0.ids.len().saturating_sub(1), rev));
            }
        }
    }

    let norm_pos = |ordinal: usize, face: FaceKey2, segment: usize, t: f64| -> f64 {
        let raw_pos = segment as f64 + t;
        match arc_rev_hi.get(&ordinal) {
            Some(&(f_hi, len_m1, true)) if face == f_hi => len_m1 as f64 - raw_pos,
            _ => raw_pos,
        }
    };

    // Phase 1: Baseline exact per-(triple, ordinal) nearest-neighbor grouping.
    // Preserving these exact constituent k=3 triples ensures multi-triple
    // clustering or box limits never orphan a valid k=3 triple point.
    let mut triple_parent: Vec<usize> = (0..crossings.len()).collect();
    let mut by_triple_arc: BTreeMap<([FaceKey2; 3], usize), Vec<(usize, FaceKey2, f64)>> =
        BTreeMap::new();
    for (index, crossing) in crossings.iter().enumerate() {
        for &(ordinal, segment, t) in &crossing.arcs {
            by_triple_arc
                .entry((crossing.triple, ordinal))
                .or_default()
                .push((
                    index,
                    crossing.face,
                    norm_pos(ordinal, crossing.face, segment, t),
                ));
        }
    }
    for list in by_triple_arc.values() {
        for &(index, face, position) in list {
            let nearest = list
                .iter()
                .filter(|other| other.1 != face)
                .map(|other| (other.0, (other.2 - position).abs()))
                .filter(|other| other.1 <= 1.0)
                .min_by(|left, right| left.1.total_cmp(&right.1).then(left.0.cmp(&right.0)));
            if let Some((other, _)) = nearest {
                let a = find_seed_root(&mut triple_parent, index);
                let b = find_seed_root(&mut triple_parent, other);
                if a != b {
                    if let Some(slot) = triple_parent.get_mut(a.max(b)) {
                        *slot = a.min(b);
                    }
                }
            }
        }
    }
    let mut exact_triple_groups_raw: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for index in 0..crossings.len() {
        let root = find_seed_root(&mut triple_parent, index);
        exact_triple_groups_raw.entry(root).or_default().push(index);
    }
    let mut exact_triples: Vec<Vec<usize>> = Vec::new();
    let mut member_to_exact_triple: Vec<Option<usize>> = vec![None; crossings.len()];
    for members in exact_triple_groups_raw.into_values() {
        if members.len() == 3 {
            let mut faces: BTreeSet<FaceKey2> = BTreeSet::new();
            let valid = crossings.get(members[0]).is_some_and(|first| {
                members.iter().all(|&m| {
                    crossings
                        .get(m)
                        .is_some_and(|c| c.triple == first.triple && faces.insert(c.face))
                }) && first.triple.iter().all(|f| faces.contains(f))
            });
            if valid {
                let tid = exact_triples.len();
                for &m in &members {
                    member_to_exact_triple[m] = Some(tid);
                }
                exact_triples.push(members);
            }
        }
    }

    // Phase 2: Group copies across arbitrary-arity clusters: per arc ordinal,
    // join nearby crossings within 1 segment along the arc (and within bounded
    // 3D proximity when surfaces are available, or UV coincidence on the same
    // face when surfaces are absent).
    let tau_in = Policy::default_construction().tau_in;
    let mut parent: Vec<usize> = (0..crossings.len()).collect();
    let mut cluster_box: Vec<([f64; 3], [f64; 3])> =
        crossings.iter().map(|c| (c.model, c.model)).collect();
    let merge_boxes = |a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])| {
        (
            [a.0[0].min(b.0[0]), a.0[1].min(b.0[1]), a.0[2].min(b.0[2])],
            [a.1[0].max(b.1[0]), a.1[1].max(b.1[1]), a.1[2].max(b.1[2])],
        )
    };
    let box_diag = |b: ([f64; 3], [f64; 3])| {
        ((b.1[0] - b.0[0]).powi(2) + (b.1[1] - b.0[1]).powi(2) + (b.1[2] - b.0[2]).powi(2)).sqrt()
    };

    let mut by_arc: BTreeMap<usize, Vec<(usize, FaceKey2, f64)>> = BTreeMap::new();
    for (index, crossing) in crossings.iter().enumerate() {
        for &(ordinal, segment, t) in &crossing.arcs {
            by_arc.entry(ordinal).or_default().push((
                index,
                crossing.face,
                norm_pos(ordinal, crossing.face, segment, t),
            ));
        }
    }
    for list in by_arc.values_mut() {
        list.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        for i in 0..list.len() {
            let (idx_i, face_i, pos_i) = list[i];
            for &(idx_j, face_j, pos_j) in &list[i + 1..] {
                if pos_j - pos_i > 1.0 {
                    break;
                }
                let ci = &crossings[idx_i];
                let cj = &crossings[idx_j];
                let same_triple = ci.triple == cj.triple;
                let close_enough = if solve.is_some() {
                    let d = ((ci.model[0] - cj.model[0]).powi(2)
                        + (ci.model[1] - cj.model[1]).powi(2)
                        + (ci.model[2] - cj.model[2]).powi(2))
                    .sqrt();
                    d <= 2.0 * tau_in
                } else if same_triple {
                    face_i != face_j
                } else {
                    face_i == face_j && (ci.uv[0] - cj.uv[0]).hypot(ci.uv[1] - cj.uv[1]) <= 1.0e-6
                };
                if !close_enough {
                    continue;
                }
                let a = find_seed_root(&mut parent, idx_i);
                let b = find_seed_root(&mut parent, idx_j);
                if a != b {
                    let merged = merge_boxes(cluster_box[a], cluster_box[b]);
                    if solve.is_some() && box_diag(merged) > 2.0 * tau_in {
                        continue;
                    }
                    let (keep, drop) = (a.min(b), a.max(b));
                    if let Some(slot) = parent.get_mut(drop) {
                        *slot = keep;
                    }
                    cluster_box[keep] = merged;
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
    let mut handled_exact_triples: Vec<bool> = vec![false; exact_triples.len()];
    for members in groups.values() {
        let group: Vec<&ArcCrossing> = members.iter().filter_map(|&m| crossings.get(m)).collect();
        let distinct_faces: BTreeSet<FaceKey2> = group.iter().map(|c| c.face).collect();
        if distinct_faces.len() >= 4
            || (distinct_faces.len() == 3
                && !members.iter().all(|&m| member_to_exact_triple[m].is_some()))
        {
            if try_weld_incidence_cluster(
                out,
                solve,
                &group,
                tau_in,
                &mut next_id,
                &mut obligations,
            ) {
                welded_members.extend(members.iter().copied());
                for &m in members {
                    if let Some(tid) = member_to_exact_triple[m] {
                        handled_exact_triples[tid] = true;
                    }
                }
                continue;
            }
        }
        // Weld any constituent Phase-1 exact triples independently (or try
        // direct by_triple fallback if no Phase-1 triple matched).
        let mut sub_tids: BTreeSet<usize> = BTreeSet::new();
        for &m in members {
            if let Some(tid) = member_to_exact_triple[m] {
                sub_tids.insert(tid);
            }
        }
        if !sub_tids.is_empty() {
            for tid in sub_tids {
                if handled_exact_triples[tid] {
                    continue;
                }
                handled_exact_triples[tid] = true;
                let sub_members = &exact_triples[tid];
                let sub_group: Vec<&ArcCrossing> = sub_members
                    .iter()
                    .filter_map(|&m| crossings.get(m))
                    .collect();
                if try_weld_incidence_cluster(
                    out,
                    solve,
                    &sub_group,
                    tau_in,
                    &mut next_id,
                    &mut obligations,
                ) {
                    welded_members.extend(sub_members.iter().copied());
                }
            }
        } else {
            let mut by_triple: BTreeMap<[FaceKey2; 3], Vec<usize>> = BTreeMap::new();
            for &m in members {
                if let Some(c) = crossings.get(m) {
                    by_triple.entry(c.triple).or_default().push(m);
                }
            }
            for sub_members in by_triple.values() {
                let sub_group: Vec<&ArcCrossing> = sub_members
                    .iter()
                    .filter_map(|&m| crossings.get(m))
                    .collect();
                if try_weld_incidence_cluster(
                    out,
                    solve,
                    &sub_group,
                    tau_in,
                    &mut next_id,
                    &mut obligations,
                ) {
                    welded_members.extend(sub_members.iter().copied());
                }
            }
        }
    }
    // Weld any remaining Phase-1 exact triple whose crossings were isolated in Phase 2.
    for (tid, sub_members) in exact_triples.iter().enumerate() {
        if handled_exact_triples[tid] {
            continue;
        }
        if sub_members.iter().any(|m| welded_members.contains(m)) {
            continue;
        }
        let sub_group: Vec<&ArcCrossing> = sub_members
            .iter()
            .filter_map(|&m| crossings.get(m))
            .collect();
        if try_weld_incidence_cluster(
            out,
            solve,
            &sub_group,
            tau_in,
            &mut next_id,
            &mut obligations,
        ) {
            welded_members.extend(sub_members.iter().copied());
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
            let inside = |x: f64| x > CROSSING_END_MARGIN && x < 1.0 - CROSSING_END_MARGIN;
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
                    if !inside(ta) || !inside(tb) {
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

    let arc_reversed = |a0: &FaceArc, a1: &FaceArc| -> bool { arcs_reversed(a0, a1) };

    let tau_in = Policy::default_construction().tau_in;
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
                if fi == fj || fi == face || fj == face || !uv_boxes_meet(bi, bj) {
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
                            let inside =
                                |x: f64| x > CROSSING_END_MARGIN && x < 1.0 - CROSSING_END_MARGIN;
                            if !inside(t) || !inside(u) {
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
                            let inside =
                                |x: f64| x > CROSSING_END_MARGIN && x < 1.0 - CROSSING_END_MARGIN;
                            if !inside(t) || !inside(u) {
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
    let o1 = orient2d_direct(p0, p1, q0);
    let o2 = orient2d_direct(p0, p1, q1);
    let o3 = orient2d_direct(q0, q1, p0);
    let o4 = orient2d_direct(q0, q1, p1);
    if (o1 != CertifiedSign::Zero && o1 == o2) || (o3 != CertifiedSign::Zero && o3 == o4) {
        return None;
    }
    if o1 == CertifiedSign::Zero && o2 == CertifiedSign::Zero {
        return None;
    }
    if (o1 == CertifiedSign::Zero && !point_on_segment_explicit(q0, p0, p1))
        || (o2 == CertifiedSign::Zero && !point_on_segment_explicit(q1, p0, p1))
        || (o3 == CertifiedSign::Zero && !point_on_segment_explicit(p0, q0, q1))
        || (o4 == CertifiedSign::Zero && !point_on_segment_explicit(p1, q0, q1))
    {
        return None;
    }
    let r = [p1[0] - p0[0], p1[1] - p0[1]];
    let s = [q1[0] - q0[0], q1[1] - q0[1]];
    let denominator = r[0] * s[1] - r[1] * s[0];
    if denominator != 0.0 {
        let w = [q0[0] - p0[0], q0[1] - p0[1]];
        let t = ((w[0] * s[1] - w[1] * s[0]) / denominator).clamp(0.0, 1.0);
        let u = ((w[0] * r[1] - w[1] * r[0]) / denominator).clamp(0.0, 1.0);
        if t.is_finite() && u.is_finite() {
            return Some((t, u));
        }
    }
    let pt = IndirectPoint2::ssi(p0, p1, q0, q1)?.approx()?;
    let r2 = r[0] * r[0] + r[1] * r[1];
    let s2 = s[0] * s[0] + s[1] * s[1];
    if r2 <= 0.0 || s2 <= 0.0 {
        return None;
    }
    let t = (((pt[0] - p0[0]) * r[0] + (pt[1] - p0[1]) * r[1]) / r2).clamp(0.0, 1.0);
    let u = (((pt[0] - q0[0]) * s[0] + (pt[1] - q0[1]) * s[1]) / s2).clamp(0.0, 1.0);
    (t.is_finite() && u.is_finite()).then_some((t, u))
}

/// Dedups consecutive points and, when identity and coordinate are present in
/// lockstep, their triples. A point with no `ids`/`canonical` (a certified
/// fallback arc) is still kept: `ordered` expresses the absence, and the old
/// `let ... else { continue }` dropped the whole arc on it.
pub(super) fn dedup_face_arc(arc: FaceArc) -> FaceArc {
    let mut points: Vec<[f64; 2]> = Vec::with_capacity(arc.points.len());
    let mut ids: Vec<u64> = Vec::with_capacity(arc.ids.len());
    let mut canonical: Vec<[f64; 3]> = Vec::with_capacity(arc.canonical.len());
    let mut id_remap: Vec<(u64, u64)> = Vec::new();
    let ordered = arc.ids.len() == arc.points.len() && arc.canonical.len() == arc.points.len();
    for index in 0..arc.points.len() {
        let point = arc.points[index];
        let duplicate = points.last().is_some_and(|last| {
            (last[0] - point[0]).abs() <= POINT_TOL && (last[1] - point[1]).abs() <= POINT_TOL
        });
        if duplicate {
            if ordered {
                if let (Some(&dropped), Some(&kept)) = (arc.ids.get(index), ids.last()) {
                    if dropped != kept {
                        id_remap.push((dropped, kept));
                    }
                }
            }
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
    let also = if ordered && !id_remap.is_empty() && !arc.also.is_empty() {
        remap_arc_also_pairs(arc.also, |id| {
            id_remap
                .iter()
                .find_map(|&(from, to)| (from == id).then_some(to))
                .unwrap_or(id)
        })
    } else {
        arc.also
    };
    FaceArc {
        points,
        ids: if ordered { ids } else { Vec::new() },
        canonical: if ordered { canonical } else { Vec::new() },
        partner: arc.partner,
        origin: arc.origin,
        also,
    }
}

#[cfg(test)]
mod tests {
    use truck_certified::formal::exact::CertifiedSign;
    use truck_certified::indirect_geom::{
        orient2d_direct, point_in_polygon_explicit, point_on_segment_explicit, PointInPolygon,
    };

    use super::*;

    #[test]
    fn c6_drop_duplicate_arcs_preserves_partner_and_also_across_128() {
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        let kept = FaceArc {
            points: vec![[0.1, 0.1], [0.5, 0.5], [0.9, 0.9]],
            ids: vec![10, 11, 12],
            canonical: vec![[0.1, 0.1, 0.0], [0.5, 0.5, 0.0], [0.9, 0.9, 0.0]],
            partner: Some(2),
            origin: Some((1, (2, 0))),
            also: vec![((10, 11), 3)],
        };
        let dropped = FaceArc {
            points: vec![[0.9, 0.9], [0.5, 0.5], [0.1, 0.1]],
            ids: vec![12, 11, 10],
            canonical: vec![[0.9, 0.9, 0.0], [0.5, 0.5, 0.0], [0.1, 0.1, 0.0]],
            partner: Some(6),
            origin: Some((2, (6, 0))),
            also: vec![((10, 11), 9), ((11, 12), 200)],
        };
        out.insert((0, 0), vec![kept, dropped]);
        drop_duplicate_arcs(&mut out);
        let surviving = &out[&(0, 0)];
        assert_eq!(surviving.len(), 1);
        assert_eq!(
            arc_pair_crossing_set(&surviving[0], (10, 11))
                .iter()
                .collect::<Vec<_>>(),
            vec![2, 3, 6, 9]
        );
        assert_eq!(
            arc_pair_crossing_set(&surviving[0], (11, 12))
                .iter()
                .collect::<Vec<_>>(),
            vec![2, 6, 200]
        );
    }

    #[test]
    fn unify_coincident_shared_points_remaps_also_keys() {
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        let first = FaceArc {
            points: vec![[0.2, 0.2], [0.8, 0.8]],
            ids: vec![0x5000_0000_0000_0001, 0x5000_0000_0000_0002],
            canonical: vec![[0.2, 0.2, 0.0], [0.8, 0.8, 0.0]],
            partner: Some(1),
            origin: Some((1, (1, 0))),
            also: Vec::new(),
        };
        let second = FaceArc {
            points: vec![[0.2, 0.2], [0.5, 0.5]],
            ids: vec![0x5000_0000_0000_0003, 0x5000_0000_0000_0004],
            canonical: vec![[0.2, 0.2, 0.0], [0.5, 0.5, 0.0]],
            partner: Some(2),
            origin: Some((2, (2, 0))),
            also: vec![((0x5000_0000_0000_0003, 0x5000_0000_0000_0004), 150)],
        };
        out.insert((0, 0), vec![first, second]);
        let owned = rustc_hash::FxHashSet::default();
        unify_coincident_shared_points(&owned, &mut out);
        let arc2 = &out[&(0, 0)][1];
        assert_eq!(
            arc_pair_crossing_set(arc2, (arc2.ids[0], arc2.ids[1]))
                .iter()
                .collect::<Vec<_>>(),
            vec![2, 150]
        );
    }

    fn planar_surface(origin: [f64; 3], u_dir: [f64; 3], v_dir: [f64; 3]) -> SharedSurface {
        use truck_base::cgmath64::Vector4;
        use truck_geometry::prelude::{BSplineSurface, KnotVec, NurbsSurface};
        let pt = |u: f64, v: f64| {
            Vector4::new(
                origin[0] + u * u_dir[0] + v * v_dir[0],
                origin[1] + u * u_dir[1] + v * v_dir[1],
                origin[2] + u * u_dir[2] + v * v_dir[2],
                1.0,
            )
        };
        SharedSurface::from_nurbs(NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![pt(0.0, 0.0), pt(0.0, 1.0)],
                vec![pt(1.0, 0.0), pt(1.0, 1.0)],
            ],
        )))
    }

    fn add_shared_plane_arcs(
        faces: &[(FaceKey2, [f64; 3], [f64; 3], [f64; 3])],
        common: [f64; 3],
        delta_by_face: &BTreeMap<FaceKey2, [f64; 3]>,
        out: &mut BTreeMap<FaceKey2, Vec<FaceArc>>,
        surfaces: &mut BTreeMap<FaceKey2, SharedSurface>,
    ) {
        for &(face, origin, u_dir, v_dir) in faces {
            surfaces.insert(face, planar_surface(origin, u_dir, v_dir));
        }
        let inv_uv = |face_idx: usize, p: [f64; 3]| -> [f64; 2] {
            let (_, o, u, v) = faces[face_idx];
            let d = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
            let uu = u[0] * u[0] + u[1] * u[1] + u[2] * u[2];
            let vv = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
            [
                (d[0] * u[0] + d[1] * u[1] + d[2] * u[2]) / uu,
                (d[0] * v[0] + d[1] * v[1] + d[2] * v[2]) / vv,
            ]
        };
        let mut ordinal = 1usize;
        for i in 0..faces.len() {
            for j in (i + 1)..faces.len() {
                let (fi, _, ui, vi) = faces[i];
                let (fj, _, uj, vj) = faces[j];
                let cross3 = |a: [f64; 3], b: [f64; 3]| {
                    [
                        a[1] * b[2] - a[2] * b[1],
                        a[2] * b[0] - a[0] * b[2],
                        a[0] * b[1] - a[1] * b[0],
                    ]
                };
                let ni = cross3(ui, vi);
                let nj = cross3(uj, vj);
                let dir = cross3(ni, nj);
                let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
                if len <= 1.0e-12 {
                    continue;
                }
                let unit = [dir[0] / len, dir[1] / len, dir[2] / len];
                let di = delta_by_face.get(&fi).copied().unwrap_or([0.0; 3]);
                let dj = delta_by_face.get(&fj).copied().unwrap_or([0.0; 3]);
                let mid = [
                    common[0] + 0.5 * (di[0] + dj[0]),
                    common[1] + 0.5 * (di[1] + dj[1]),
                    common[2] + 0.5 * (di[2] + dj[2]),
                ];
                let p0 = [
                    mid[0] - 0.3 * unit[0],
                    mid[1] - 0.3 * unit[1],
                    mid[2] - 0.3 * unit[2],
                ];
                let p1 = [
                    mid[0] + 0.3 * unit[0],
                    mid[1] + 0.3 * unit[1],
                    mid[2] + 0.3 * unit[2],
                ];
                let id0 = shared_arc_identity(ordinal as u64, 0);
                let id1 = shared_arc_identity(ordinal as u64, 1);
                let push_copy = |out: &mut BTreeMap<FaceKey2, Vec<FaceArc>>,
                                 f: FaceKey2,
                                 f_idx: usize,
                                 other: FaceKey2,
                                 rev: bool| {
                    let mut pts = vec![inv_uv(f_idx, p0), inv_uv(f_idx, p1)];
                    let mut ids = vec![id0, id1];
                    let mut canon = vec![p0, p1];
                    if rev {
                        pts.reverse();
                        ids.reverse();
                        canon.reverse();
                    }
                    out.entry(f).or_default().push(FaceArc {
                        points: pts,
                        ids,
                        canonical: canon,
                        partner: Some(other.0),
                        origin: Some((ordinal, other)),
                        also: Vec::new(),
                    });
                };
                push_copy(out, fi, i, fj, false);
                push_copy(out, fj, j, fi, ordinal % 2 == 1);
                ordinal += 1;
            }
        }
    }

    #[test]
    fn a8_four_and_six_surface_concurrency_weld_to_single_identity_per_vertex() {
        // 4-surface pyramid concurrency: 4 tilted planes meeting at (0.5, 0.5, 0.5).
        let center = [0.5, 0.5, 0.5];
        let faces4 = [
            ((0, 0), [0.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            ((1, 0), [1.0, 0.0, 0.0], [-1.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            ((2, 0), [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 1.0]),
            ((3, 0), [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, -1.0, 1.0]),
        ];
        let mut out4 = BTreeMap::new();
        let mut surf4 = BTreeMap::new();
        add_shared_plane_arcs(&faces4, center, &BTreeMap::new(), &mut out4, &mut surf4);
        weld_triple_points_with(&mut out4, Some(&surf4));
        let welded4: BTreeSet<u64> = out4
            .values()
            .flatten()
            .flat_map(|a| a.ids.iter().copied())
            .filter(|&id| id >= TRIPLE_POINT_BASE && id < 0x7000_0000_0000_0000)
            .collect();
        assert_eq!(
            welded4.len(),
            1,
            "4-surface concurrency must weld to one shared identity: {welded4:?}"
        );
        assert_eq!(
            super::super::subdivision::arc_copies_disagree(&out4, 0).1,
            0
        );

        // 6-surface concurrency: 6 distinct tilted planes all passing through (0.5, 0.5, 0.5).
        let faces6 = [
            ((0, 0), [0.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            ((1, 0), [1.0, 0.0, 0.0], [-1.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
            ((2, 0), [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 1.0]),
            ((3, 0), [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, -1.0, 1.0]),
            ((4, 0), [0.25, 0.0, 0.0], [0.5, 0.0, 1.0], [0.0, 1.0, 0.0]),
            ((5, 0), [0.0, 0.25, 0.0], [1.0, 0.0, 0.0], [0.0, 0.5, 1.0]),
        ];
        let mut out6 = BTreeMap::new();
        let mut surf6 = BTreeMap::new();
        add_shared_plane_arcs(&faces6, center, &BTreeMap::new(), &mut out6, &mut surf6);
        weld_triple_points_with(&mut out6, Some(&surf6));
        let welded6: BTreeSet<u64> = out6
            .values()
            .flatten()
            .flat_map(|a| a.ids.iter().copied())
            .filter(|&id| id >= TRIPLE_POINT_BASE && id < 0x7000_0000_0000_0000)
            .collect();
        assert_eq!(
            welded6.len(),
            1,
            "6-surface concurrency must weld to one shared identity: {welded6:?}"
        );
        for arcs in out6.values() {
            for arc in arcs {
                assert_eq!(
                    arc.ids.len(),
                    3,
                    "every arc copy in 6-surface cluster carries the shared vertex"
                );
            }
        }
        assert_eq!(
            super::super::subdivision::arc_copies_disagree(&out6, 0).1,
            0
        );
    }

    #[test]
    fn a8_near_but_distinct_thin_feature_grid_does_not_false_merge() {
        // Two transverse planes F0 (x=0.5), F1 (y=0.5) intersecting two parallel
        // thin-wall faces F2 (z=0.5) and F3 (z=0.5 + delta) across a delta grid.
        // P1 = F0∩F1∩F2 and P2 = F0∩F1∩F3 are distinct triple points and must
        // NEVER false-merge into one vertex across any delta in the grid.
        for delta in [1.0e-5, 1.0e-4, 1.0e-3, 1.0e-2, 5.0e-2, 0.25] {
            let f0 = (0usize, 0u32);
            let f1 = (1usize, 0u32);
            let f2 = (2usize, 0u32);
            let f3 = (3usize, 0u32);
            let mut surfaces = BTreeMap::new();
            surfaces.insert(
                f0,
                planar_surface([0.5, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            );
            surfaces.insert(
                f1,
                planar_surface([0.0, 0.5, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            );
            surfaces.insert(
                f2,
                planar_surface([0.0, 0.0, 0.5], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            );
            surfaces.insert(
                f3,
                planar_surface([0.0, 0.0, 0.5 + delta], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            );
            let mut out: BTreeMap<FaceKey2, Vec<FaceArc>> = BTreeMap::new();
            let mk = |ord: usize, other: FaceKey2, pts: Vec<[f64; 2]>, canon: Vec<[f64; 3]>| {
                let ids = (0..pts.len())
                    .map(|i| shared_arc_identity(ord as u64, i as u64))
                    .collect();
                FaceArc {
                    points: pts,
                    ids,
                    canonical: canon,
                    partner: Some(other.0),
                    origin: Some((ord, other)),
                    also: Vec::new(),
                }
            };
            // Arc 1: F0 ∩ F1 along x=0.5, y=0.5, z in [0.1, 0.9] (1 segment spanning both P1 and P2).
            let c1 = vec![[0.5, 0.5, 0.1], [0.5, 0.5, 0.9]];
            out.entry(f0)
                .or_default()
                .push(mk(1, f1, vec![[0.5, 0.1], [0.5, 0.9]], c1.clone()));
            out.entry(f1)
                .or_default()
                .push(mk(1, f0, vec![[0.5, 0.1], [0.5, 0.9]], c1));
            // Arc 2: F0 ∩ F2 at z=0.5; Arc 3: F1 ∩ F2 at z=0.5.
            let c2 = vec![[0.5, 0.1, 0.5], [0.5, 0.9, 0.5]];
            out.entry(f0)
                .or_default()
                .push(mk(2, f2, vec![[0.1, 0.5], [0.9, 0.5]], c2.clone()));
            out.entry(f2)
                .or_default()
                .push(mk(2, f0, vec![[0.5, 0.1], [0.5, 0.9]], c2));
            let c3 = vec![[0.1, 0.5, 0.5], [0.9, 0.5, 0.5]];
            out.entry(f1)
                .or_default()
                .push(mk(3, f2, vec![[0.1, 0.5], [0.9, 0.5]], c3.clone()));
            out.entry(f2)
                .or_default()
                .push(mk(3, f1, vec![[0.1, 0.5], [0.9, 0.5]], c3));
            // Arc 4: F0 ∩ F3 at z=0.5+delta; Arc 5: F1 ∩ F3 at z=0.5+delta.
            let c4 = vec![[0.5, 0.1, 0.5 + delta], [0.5, 0.9, 0.5 + delta]];
            out.entry(f0).or_default().push(mk(
                4,
                f3,
                vec![[0.1, 0.5 + delta], [0.9, 0.5 + delta]],
                c4.clone(),
            ));
            out.entry(f3)
                .or_default()
                .push(mk(4, f0, vec![[0.5, 0.1], [0.5, 0.9]], c4));
            let c5 = vec![[0.1, 0.5, 0.5 + delta], [0.9, 0.5, 0.5 + delta]];
            out.entry(f1).or_default().push(mk(
                5,
                f3,
                vec![[0.1, 0.5 + delta], [0.9, 0.5 + delta]],
                c5.clone(),
            ));
            out.entry(f3)
                .or_default()
                .push(mk(5, f1, vec![[0.1, 0.5], [0.9, 0.5]], c5));

            weld_triple_points_with(&mut out, Some(&surfaces));
            let arc1_f0 = out[&f0]
                .iter()
                .find(|a| a.origin.is_some_and(|o| o.0 == 1))
                .expect("arc 1 on f0");
            let triple_ids: Vec<u64> = arc1_f0
                .ids
                .iter()
                .copied()
                .filter(|&id| id >= TRIPLE_POINT_BASE && id < 0x7000_0000_0000_0000)
                .collect();
            assert_eq!(
                triple_ids.len(),
                2,
                "delta={delta}: thin-feature triple points must remain two distinct vertices: {:?}",
                arc1_f0.ids
            );
            assert_ne!(triple_ids[0], triple_ids[1]);
            assert_eq!(super::super::subdivision::arc_copies_disagree(&out, 0).1, 0);
        }
    }

    #[test]
    fn a8_cluster_exceeding_tau_in_or_violating_cyclic_embedding_stays_unmerged() {
        let _guard = crate::boolean::witness::test_lock();
        crate::boolean::witness::reset();
        // Three faces whose arcs cross cleanly on all 3 faces, with f2's surface
        // displaced by 0.02 > tau_in (1e-3) so the solve exceeds tau_in and
        // stays unmerged with cover.incidence_cluster_unmerged recorded.
        let (f0, f1, f2) = ((0usize, 0u32), (1usize, 0u32), (2usize, 0u32));
        let mut surfaces = BTreeMap::new();
        surfaces.insert(
            f0,
            planar_surface([0.5, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        );
        surfaces.insert(
            f1,
            planar_surface([0.0, 0.5, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        );
        surfaces.insert(
            f2,
            planar_surface([0.0, 0.0, 0.52], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        );
        let mk = |ord: usize, other: FaceKey2, pts: Vec<[f64; 2]>, canon: Vec<[f64; 3]>| {
            let ids = (0..pts.len())
                .map(|i| shared_arc_identity(ord as u64, i as u64))
                .collect();
            FaceArc {
                points: pts,
                ids,
                canonical: canon,
                partner: Some(other.0),
                origin: Some((ord, other)),
                also: Vec::new(),
            }
        };
        let mut out: BTreeMap<FaceKey2, Vec<FaceArc>> = BTreeMap::new();
        let c1 = vec![[0.5, 0.5, 0.1], [0.5, 0.5, 0.9]];
        out.entry(f0)
            .or_default()
            .push(mk(1, f1, vec![[0.5, 0.1], [0.5, 0.9]], c1.clone()));
        out.entry(f1)
            .or_default()
            .push(mk(1, f0, vec![[0.5, 0.1], [0.5, 0.9]], c1));
        let c2 = vec![[0.5, 0.1, 0.5], [0.5, 0.9, 0.5]];
        out.entry(f0)
            .or_default()
            .push(mk(2, f2, vec![[0.1, 0.5], [0.9, 0.5]], c2.clone()));
        out.entry(f2)
            .or_default()
            .push(mk(2, f0, vec![[0.5, 0.1], [0.5, 0.9]], c2));
        let c3 = vec![[0.1, 0.5, 0.5], [0.9, 0.5, 0.5]];
        out.entry(f1)
            .or_default()
            .push(mk(3, f2, vec![[0.1, 0.5], [0.9, 0.5]], c3.clone()));
        out.entry(f2)
            .or_default()
            .push(mk(3, f1, vec![[0.1, 0.5], [0.9, 0.5]], c3));

        // Verify least-squares solver also measures > tau_in residual on inconsistent 4-plane system.
        let s3 = planar_surface([0.02, 0.0, 1.5], [1.0, 0.0, -1.0], [0.0, 1.0, -1.0]);
        let s2_exact = planar_surface([0.0, 0.0, 0.5], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let (_, _, ls_res) = solve_multi_surface_point(
            &[&surfaces[&f0], &surfaces[&f1], &s2_exact, &s3],
            &[[0.5, 0.5]; 4],
        )
        .expect("LS solver converges on inconsistent 4-plane cluster");
        assert!(ls_res > 1.0e-3);

        let tight = Policy::with_budget(1.0e-3).expect("valid budget");
        truck_epistemics::with_construction_policy(tight, || {
            weld_triple_points_with(&mut out, Some(&surfaces));
        });
        for arcs in out.values() {
            for arc in arcs {
                assert!(
                    arc.ids.iter().all(|&id| id < TRIPLE_POINT_BASE),
                    "cluster exceeding tau_in must stay unmerged: {:?}",
                    arc.ids
                );
            }
        }
        let snap = crate::boolean::witness::snapshot();
        assert!(
            snap.events
                .get(&("cover", "incidence_cluster_unmerged"))
                .copied()
                .unwrap_or(0)
                >= 1
        );
        crate::boolean::witness::reset();

        // Check cyclic_order_4 rejects a folded/inverted center while accepting interior crossings.
        let rays = [[0.0, 0.5], [0.5, 0.0], [1.0, 0.5], [0.5, 1.0]];
        assert!(cyclic_order_4([0.5, 0.5], rays).is_some());
        // Moving center past an endpoint/edge reverses/collapses the cyclic order.
        assert_ne!(
            cyclic_order_4([0.5, 0.5], rays),
            cyclic_order_4([0.5, -0.2], rays)
        );
        assert!(cyclic_order_4([0.0, 0.5], rays).is_none());
    }
}
