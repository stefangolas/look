//! Face parameter trim domains, boundary predicates, certified fallback arcs, and `FaceArc`.

use super::*;

/// A polyline in one face's `(u, v)` parameter square.
pub(super) type UvPolyline = Vec<[f64; 2]>;

#[cfg(test)]
/// The clipped and joined form of one float curve on one face.
#[derive(Debug)]
pub(super) struct JoinedCurve {
    pub(super) polyline: UvPolyline,
    /// The largest model-space distance of any tolerance join on the curve.
    pub(super) joined_distance: f64,
    /// Whether any point was moved to the face boundary (a tolerance join).
    pub(super) joined: bool,
}

/// Evaluates one exact face surface at a finite parameter point.
pub(super) fn surface_point<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    uv: [f64; 2],
) -> Option<Point3> {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let point = surface.subs(uv[0], uv[1]);
    (point.x.is_finite() && point.y.is_finite() && point.z.is_finite()).then_some(point)
}

/// The model-space distance between two parameter points on one face.
#[cfg(test)]
pub(super) fn model_distance<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    left: [f64; 2],
    right: [f64; 2],
) -> Option<f64> {
    let left = surface_point(surface, left)?;
    let right = surface_point(surface, right)?;
    Some(
        ((left.x - right.x).powi(2) + (left.y - right.y).powi(2) + (left.z - right.z).powi(2))
            .sqrt(),
    )
}

/// Clips one refined curve to `[0, 1]^2`, joins ends within `tau_in` (model
/// space) of the face boundary, and itemizes an end that is farther away.
/// Returns `None` with the residual when the curve cannot be used. The uv
/// distance is a secondary diagnostic; every recorded eta is the 3D distance
/// between the curve end and the boundary point it joins to.
#[cfg(test)]
pub(super) fn clip_and_join(
    raw: &[[f64; 2]],
    tau_in: f64,
    pair: (FaceRef, FaceRef),
    surface: &NurbsSurface<Vector4>,
) -> Result<Option<JoinedCurve>, FloatResidual> {
    if raw.len() < 2 {
        return Err(FloatResidual::new(
            FloatResidualKind::Degenerate,
            Some(pair),
            None,
            "the curve carries fewer than two parameter points",
        ));
    }
    let mut points: UvPolyline = Vec::with_capacity(raw.len());
    let mut joined_distance = 0.0_f64;
    let mut joined = false;
    let mut max_outside = 0.0_f64;
    for &uv in raw {
        if !uv[0].is_finite() || !uv[1].is_finite() {
            return Err(FloatResidual::new(
                FloatResidualKind::Projection,
                Some(pair),
                None,
                "the curve carries a non-finite parameter point",
            ));
        }
        let clamped = [uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)];
        let outside = if clamped == uv {
            0.0
        } else {
            model_distance(surface, uv, clamped).ok_or_else(|| {
                FloatResidual::new(
                    FloatResidualKind::Projection,
                    Some(pair),
                    None,
                    "the exact surface cannot evaluate a curve point outside the domain",
                )
            })?
        };
        if outside > tau_in {
            max_outside = max_outside.max(outside);
            continue;
        }
        if outside > 0.0 {
            joined = true;
        }
        joined_distance = joined_distance.max(outside);
        points.push(clamped);
    }
    if max_outside > tau_in {
        return Err(FloatResidual::new(
            FloatResidualKind::OutsideDomain,
            Some(pair),
            Some(max_outside),
            format!(
                "the curve leaves the face domain by {max_outside:.6e} model units (> tau_in {tau_in:.6e})"
            ),
        ));
    }
    points.dedup_by(|left, right| {
        (left[0] - right[0]).abs() <= POINT_TOL && (left[1] - right[1]).abs() <= POINT_TOL
    });
    if points.len() < 2 {
        return Err(FloatResidual::new(
            FloatResidualKind::Degenerate,
            Some(pair),
            None,
            "the clipped curve collapses to fewer than two distinct points",
        ));
    }
    let closed = if let (Some(first), Some(last)) = (points.first(), points.last()) {
        (first[0] - last[0]).abs() <= POINT_TOL && (first[1] - last[1]).abs() <= POINT_TOL
    } else {
        false
    };
    if !closed {
        for end in [0usize, 1usize] {
            let Some(point) = points.get_mut(end) else {
                continue;
            };
            let target = nearest_boundary_point(*point);
            let uv_distance = boundary_distance(*point);
            if uv_distance <= POINT_TOL {
                continue;
            }
            let distance = model_distance(surface, *point, target).ok_or_else(|| {
                FloatResidual::new(
                    FloatResidualKind::Projection,
                    Some(pair),
                    None,
                    "the exact surface cannot evaluate a curve end or its boundary target",
                )
            })?;
            if distance > tau_in {
                return Err(FloatResidual::new(
                    FloatResidualKind::FarEnd,
                    Some(pair),
                    Some(distance),
                    format!(
                        "a curve end is {distance:.6e} model units from the face boundary (> tau_in {tau_in:.6e}); uv distance {uv_distance:.6e}"
                    ),
                ));
            }
            joined = true;
            joined_distance = joined_distance.max(distance);
            *point = target;
        }
        points.dedup_by(|left, right| {
            (left[0] - right[0]).abs() <= POINT_TOL && (left[1] - right[1]).abs() <= POINT_TOL
        });
    }
    if points.len() < 2 {
        return Err(FloatResidual::new(
            FloatResidualKind::Degenerate,
            Some(pair),
            None,
            "the joined curve collapses to fewer than two distinct points",
        ));
    }
    Ok(Some(JoinedCurve {
        polyline: points,
        joined_distance,
        joined,
    }))
}

/// Whether a parameter-space point lies on the boundary of `domain`.
pub(super) fn uv_on_domain_boundary(uv: [f64; 2], domain: UvDomain) -> bool {
    domain.on_boundary(uv, POINT_TOL)
}

/// Whether a parameter-space point lies on the boundary of `[0,1]^2`.
pub(super) fn uv_on_square_boundary(uv: [f64; 2]) -> bool {
    uv_on_domain_boundary(uv, UvDomain::UNIT)
}

/// The parameter-space distance from a point to the boundary of `[0,1]^2`.
#[cfg(test)]
pub(super) fn boundary_distance(point: [f64; 2]) -> f64 {
    let mut distance = f64::INFINITY;
    for coord in point {
        distance = distance.min(coord.abs()).min((1.0 - coord).abs());
    }
    distance.max(0.0)
}

/// The nearest point on the boundary of `[0,1]^2`.
#[cfg(test)]
pub(super) fn nearest_boundary_point(point: [f64; 2]) -> [f64; 2] {
    let candidates = [
        [0.0, point[1]],
        [1.0, point[1]],
        [point[0], 0.0],
        [point[0], 1.0],
    ];
    let mut best = candidates[0];
    let mut best_distance = f64::INFINITY;
    for candidate in candidates {
        let distance = (candidate[0] - point[0]).powi(2) + (candidate[1] - point[1]).powi(2);
        if distance < best_distance {
            best_distance = distance;
            best = candidate;
        }
    }
    best
}

/// The marched override arc of one maximal certified chain, on both faces.
pub(super) struct CertifiedArc {
    pub(super) left: Vec<[f64; 2]>,
    pub(super) right: Vec<[f64; 2]>,
    pub(super) eta: f64,
}

/// Why one certified chart did not become an arc.
#[derive(Debug)]
pub(super) enum CertifiedMarchError {
    /// The seed did not converge or produced no transverse tangent.
    NotConverged(String),
    /// A half of the march stopped at an end that cannot be accepted. The arc
    /// is truncated, so it is not emitted.
    Truncated { stop: &'static str, length: f64 },
}

/// An accepted march end is a domain boundary, a met arc or a closed loop. Any
/// other stop means the arc was cut before it resolved and is a residual.
pub(super) fn march_stop_is_accepted(stop: MarchStop) -> bool {
    matches!(
        stop,
        MarchStop::LeftDomain
            | MarchStop::PartnerDomain
            | MarchStop::MetArc
            | MarchStop::ClosedLoop
    )
}

/// Joins the two halves of one certified-seed march. The stops are checked
/// here: a non-accepted stop on either half is a typed `Truncated` residual and
/// the arc is not emitted, never silently shortened.
pub(super) fn combine_certified_halves(
    forward: &MarchOutcome,
    backward: &MarchOutcome,
) -> Result<CertifiedArc, CertifiedMarchError> {
    if forward.points.is_empty() && backward.points.is_empty() {
        return Err(CertifiedMarchError::NotConverged(format!(
            "the certified seed did not converge (forward {} eta {:.6e}, backward {} eta {:.6e})",
            forward.stop.label(),
            forward.eta,
            backward.stop.label(),
            backward.eta
        )));
    }
    for half in [forward, backward] {
        if !march_stop_is_accepted(half.stop) {
            return Err(CertifiedMarchError::Truncated {
                stop: half.stop.label(),
                length: forward.length + backward.length,
            });
        }
    }
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut eta = 0.0_f64;
    for point in backward.points.iter().rev() {
        left.push(point.uv0);
        right.push(point.uv1);
        eta = eta.max(point.residual);
    }
    let skip = if backward.points.is_empty() { 0 } else { 1 };
    for point in forward.points.iter().skip(skip) {
        left.push(point.uv0);
        right.push(point.uv1);
        eta = eta.max(point.residual);
    }
    if left.len() < 2 || right.len() < 2 {
        return Err(CertifiedMarchError::NotConverged(
            "the certified seed march produced fewer than two points".to_string(),
        ));
    }
    Ok(CertifiedArc { left, right, eta })
}

/// Marches the exact intersection from one certified chart's parameter point in
/// both directions and joins the two halves. `Err` is a typed residual (the
/// seed did not converge or the march stopped at an unaccepted end); it is
/// never repaired into geometry.
pub(super) fn march_certified_seed<S: truck_geometry::prelude::ParametricSurface3D>(
    left_surface: &S,
    right_surface: &S,
    seed_left: [f64; 2],
    seed_right: [f64; 2],
    left_trim: Option<&FaceTrim>,
    right_trim: Option<&FaceTrim>,
    tau_in: f64,
) -> Result<CertifiedArc, CertifiedMarchError> {
    let inside_left = |uv: [f64; 2]| {
        left_trim
            .as_ref()
            .is_none_or(|trim| trim.contains_strict(uv))
    };
    let inside_right = |uv: [f64; 2]| {
        right_trim
            .as_ref()
            .is_none_or(|trim| trim.contains_strict(uv))
    };
    let normal_left = left_surface
        .uder(seed_left[0], seed_left[1])
        .cross(left_surface.vder(seed_left[0], seed_left[1]));
    let normal_right = right_surface
        .uder(seed_right[0], seed_right[1])
        .cross(right_surface.vder(seed_right[0], seed_right[1]));
    let tangent = normal_left.cross(normal_right);
    if !tangent.magnitude().is_finite() || tangent.magnitude() < 1.0e-12 {
        return Err(CertifiedMarchError::NotConverged(
            "the certified seed has no transverse tangent".to_string(),
        ));
    }
    let forward = march_intersection(
        left_surface,
        right_surface,
        super::super::float_march::MarchStart {
            uv: (seed_left, seed_right),
            direction: tangent,
            tau_in,
        },
        inside_left,
        inside_right,
        |_| false,
    );
    let backward = march_intersection(
        left_surface,
        right_surface,
        super::super::float_march::MarchStart {
            uv: (seed_left, seed_right),
            direction: -tangent,
            tau_in,
        },
        inside_left,
        inside_right,
        |_| false,
    );
    combine_certified_halves(&forward, &backward)
}

/// The model-space distance from `point` to the segment `a`â€“`b`.
pub(super) fn point_to_segment_distance(point: Point3, a: Point3, b: Point3) -> f64 {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let abz = b.z - a.z;
    let length_squared = abx * abx + aby * aby + abz * abz;
    let t = if length_squared > 0.0 {
        (((point.x - a.x) * abx + (point.y - a.y) * aby + (point.z - a.z) * abz) / length_squared)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = point.x - (a.x + abx * t);
    let dy = point.y - (a.y + aby * t);
    let dz = point.z - (a.z + abz * t);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Whether `point` lies within `tau_in` of the marched curve (not merely of a
/// marched vertex). Coverage is measured point-to-segment in model space, so a
/// chart between two vertices of a long segment is covered.
pub(super) fn arc_covers_point<S: truck_geometry::prelude::ParametricSurface3D>(
    arc: &CertifiedArc,
    surface: &S,
    point: Point3,
    tau_in: f64,
) -> bool {
    let points: Vec<Point3> = arc
        .left
        .iter()
        .map(|uv| surface.subs(uv[0], uv[1]))
        .collect();
    match points.as_slice() {
        [] => false,
        [only] => {
            let d = *only - point;
            (d.x * d.x + d.y * d.y + d.z * d.z).sqrt() <= tau_in
        }
        _ => points.windows(2).any(|pair| {
            if let [a, b] = pair {
                point_to_segment_distance(point, *a, *b) <= tau_in
            } else {
                false
            }
        }),
    }
}

/// The certified Graph-cell override arcs of one pair: each maximal chain is
/// seeded from a certified chart's parameter point and marched along the exact
/// intersection in both directions, then the two halves are joined. A chart
/// already covered by an emitted arc of its chain is not marched again; an arc
/// that stops at an unaccepted end is a `March` residual, never geometry.
pub(super) fn certified_arcs<S: truck_geometry::prelude::ParametricSurface3D>(
    chain: &CertifiedTraceChain,
    left_surface: &S,
    right_surface: &S,
    left_trim: Option<&FaceTrim>,
    right_trim: Option<&FaceTrim>,
    tau_in: f64,
    residuals: &mut Vec<String>,
) -> Vec<CertifiedArc> {
    let mut out = Vec::new();
    for links in chain.maximal_chains() {
        let mut chain_arcs: Vec<CertifiedArc> = Vec::new();
        let mut truncated = false;
        let residuals_before = residuals.len();
        let mut failed: Vec<(usize, Point3, String)> = Vec::new();
        for &link in &links {
            let Some(ChainCell::Graph(cell)) = chain.cells().get(link) else {
                continue;
            };
            let chart = cell.chart_box();
            let seed_left = [
                0.5 * (chart[0][0] + chart[0][1]),
                0.5 * (chart[1][0] + chart[1][1]),
            ];
            let seed_right = [
                0.5 * (chart[2][0] + chart[2][1]),
                0.5 * (chart[3][0] + chart[3][1]),
            ];
            let centre = left_surface.subs(seed_left[0], seed_left[1]);
            if chain_arcs
                .iter()
                .any(|arc| arc_covers_point(arc, left_surface, centre, tau_in))
            {
                continue;
            }
            match march_certified_seed(
                left_surface,
                right_surface,
                seed_left,
                seed_right,
                left_trim,
                right_trim,
                tau_in,
            ) {
                Ok(arc) => chain_arcs.push(arc),
                Err(CertifiedMarchError::Truncated { stop, length }) => {
                    residuals.push(format!(
                        "certified chart {link}: the march stopped {stop} after length {length:.6e}; the arc is not emitted"
                    ));
                    truncated = true;
                }
                Err(CertifiedMarchError::NotConverged(detail)) => {
                    failed.push((link, centre, detail));
                }
            }
        }
        // A failed chart is only a witness count when an emitted arc of its
        // chain covers it. Otherwise its detail is a March residual.
        for (link, centre, detail) in failed {
            if chain_arcs
                .iter()
                .any(|arc| arc_covers_point(arc, left_surface, centre, tau_in))
            {
                witness::event("cover", "certified_chart_failed");
                witness::event_by("cover", "certified_chart_failed_charts", 1);
            // @witness(cover.certified_chart_failed)
            } else if chain_arcs.is_empty() && !truncated {
                residuals.push(format!(
                    "a maximal certified chain produced no marchable chart: chart {link} {detail}"
                ));
            } else {
                residuals.push(format!("certified chart {link}: {detail}"));
            }
        }
        if chain_arcs.is_empty() && !truncated && residuals.len() == residuals_before {
            residuals.push("a maximal certified chain produced no marchable chart".to_string());
        }
        out.extend(chain_arcs);
    }
    out
}

/// Appends the certified Graph-cell override arcs of one pair to the raw
/// per-face arc list. Joins are decided later, across all pairs on the face.
pub(super) fn append_certified_fallback(
    chain: &CertifiedTraceChain,
    keys_wanted: ([(usize, u32); 2], [bool; 2], &BTreeSet<(usize, u32)>),
    out: (
        &mut usize,
        &mut BTreeMap<(usize, u32), Vec<RawArc>>,
        &mut BTreeMap<(usize, u32), Vec<FloatResidual>>,
    ),
    scene: (
        &[LeafSolid],
        &BTreeMap<(usize, u32), SharedSurface>,
        &[float_trace::EdgeFaceSeed],
        f64,
    ),
    pair_ctx: (
        FaceRef,
        FaceRef,
        &mut FloatPairRecord,
        &mut FloatCoverReport,
        &mut FallbackIds,
    ),
) {
    let (keys, wanted, crossed_set) = keys_wanted;
    let (next_run, raw_arcs, residuals) = out;
    let (leaves, surfaces, seeds, tau_in) = scene;
    let (left, right, record, report, fallback_ids) = pair_ctx;
    let pair = (left, right);
    let wanted_left = wanted[0] && crossed_set.contains(&keys[0]);
    let wanted_right = wanted[1] && crossed_set.contains(&keys[1]);
    let stash = fallback_ids.stash;
    if wanted_left || wanted_right || stash.iter().any(|&s| s) {
        if let (Some(left_surface), Some(right_surface)) =
            (surfaces.get(&keys[0]), surfaces.get(&keys[1]))
        {
            let left_trim = leaves
                .get(keys[0].0)
                .and_then(|leaf| face_trim(leaf, FaceRef::new(keys[0].0, keys[0].1)));
            let right_trim = leaves
                .get(keys[1].0)
                .and_then(|leaf| face_trim(leaf, FaceRef::new(keys[1].0, keys[1].1)));
            let mut march_residuals = Vec::new();
            let arcs = certified_arcs(
                chain,
                left_surface,
                right_surface,
                left_trim.as_ref(),
                right_trim.as_ref(),
                tau_in,
                &mut march_residuals,
            );
            for detail in &march_residuals {
                for (key, wanted_key) in [(keys[0], wanted_left), (keys[1], wanted_right)] {
                    if wanted_key {
                        residuals.entry(key).or_default().push(FloatResidual::new(
                            FloatResidualKind::March,
                            Some(pair),
                            None,
                            detail.clone(),
                        ));
                    }
                }
            }
            if arcs.is_empty() && !march_residuals.is_empty() {
                record.failure = Some(march_residuals.join("; "));
            }
            for arc in arcs {
                witness::margin("cover.certified_fallback_eta", arc.eta, tau_in);
                if std::env::var("LOOK_FALLBACK_TRACE").as_deref() == Ok("1") {
                    let model_of = |key: (usize, u32), uv: Option<[f64; 2]>| {
                        uv.and_then(|uv| surfaces.get(&key).and_then(|s| surface_point(s, uv)))
                            .map(|p| [p.x, p.y, p.z])
                    };
                    eprintln!(
                        "FALLBACK arc pair={:?} wanted=[{wanted_left},{wanted_right}] n={} eta={:.3e} left {:?}->{:?} right {:?}->{:?} model {:?}->{:?}",
                        keys,
                        arc.left.len(),
                        arc.eta,
                        arc.left.first(),
                        arc.left.last(),
                        arc.right.first(),
                        arc.right.last(),
                        model_of(keys[0], arc.left.first().copied()),
                        model_of(keys[0], arc.left.last().copied()),
                    );
                }
                for (index, (key, ends)) in [
                    (
                        keys[0],
                        [arc.left.first().copied(), arc.left.last().copied()],
                    ),
                    (
                        keys[1],
                        [arc.right.first().copied(), arc.right.last().copied()],
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let Some(leaf_solid) = leaves.get(key.0) else {
                        continue;
                    };
                    let partner_leaf = if index == 0 { keys[1].0 } else { keys[0].0 };
                    for end in ends.into_iter().flatten() {
                        let end_model = surfaces
                            .get(&key)
                            .and_then(|surface| surface_point(surface, end));
                        let Some(end_model) = end_model else {
                            continue;
                        };
                        if let Some(edge) = fallback_end_edge_without_seed(
                            leaf_solid,
                            key,
                            end,
                            [end_model.x, end_model.y, end_model.z],
                            partner_leaf,
                            seeds,
                            tau_in,
                        ) {
                            witness::event("cover", "fallback_end_without_seed");
                            witness::event_by("cover", "fallback_end_without_seed_edges", 1); // @witness(cover.fallback_end_without_seed)
                            residuals.entry(key).or_default().push(FloatResidual::new(
                                FloatResidualKind::UnmatchedExit,
                                Some(pair),
                                None,
                                format!(
                                    "fallback arc end on authored edge ({}, {}) of leaf {} face {} has no seed",
                                    edge.0, edge.1, key.0, key.1
                                ),
                            ));
                        }
                    }
                }
                // Shared identities for both copies: interior points by
                // (run, index); ends by seed or synthetic edge crossing.
                let run = *next_run as u64;
                let count = arc.left.len().min(arc.right.len());
                let mut ids: Vec<u64> = Vec::with_capacity(count);
                let mut canonical: Vec<[f64; 3]> = Vec::with_capacity(count);
                for (index, uv) in arc.left.iter().take(count).enumerate() {
                    let point = left_surface.subs(uv[0], uv[1]);
                    ids.push(
                        FALLBACK_POINT_BASE
                            | ((run & 0x00ff_ffff) << 24)
                            | (index as u64 & 0x00ff_ffff),
                    );
                    canonical.push([point.x, point.y, point.z]);
                }
                for end in [0, count.saturating_sub(1)] {
                    let (Some(&left_uv), Some(&right_uv), Some(&model)) =
                        (arc.left.get(end), arc.right.get(end), canonical.get(end))
                    else {
                        continue;
                    };
                    if let Some((id, point)) =
                        fallback_ids.end_identity(leaves, seeds, keys, [left_uv, right_uv], model)
                    {
                        if let (Some(slot), Some(coordinate)) =
                            (ids.get_mut(end), canonical.get_mut(end))
                        {
                            *slot = id;
                            *coordinate = point;
                        }
                    }
                }
                let aligned = count == arc.left.len() && count == arc.right.len();
                witness::event_if("cover", "fallback_copies_misaligned", !aligned); // @witness(cover.fallback_copies_misaligned)
                let (ids, canonical) = if aligned {
                    (ids, canonical)
                } else {
                    (Vec::new(), Vec::new())
                };
                let left_arc = RawArc {
                    pair,
                    points: arc.left,
                    ids: ids.clone(),
                    canonical: canonical.clone(),
                };
                let right_arc = RawArc {
                    pair,
                    points: arc.right,
                    ids,
                    canonical,
                };
                if wanted_left {
                    record.arcs_kept += 1;
                    raw_arcs.entry(keys[0]).or_default().push(left_arc);
                } else if stash[0] {
                    fallback_ids.pending.push((keys[0], left_arc));
                }
                if wanted_right {
                    record.arcs_kept += 1;
                    raw_arcs.entry(keys[1]).or_default().push(right_arc);
                } else if stash[1] {
                    fallback_ids.pending.push((keys[1], right_arc));
                }
                *next_run = next_run.saturating_add(1);
            }
        }
    }
    if record.arcs_kept > 0 {
        record.certified_override = true;
        report.pairs_with_certified_override += 1;
    }
    witness::event("cover", "certified_fallback");
    witness::event_by("cover", "certified_fallback_arcs", record.arcs_kept as u64);
    // @witness(cover.certified_fallback)
}

/// Builds a typed R2 witness from a face's residual list.
/// The residual detail of a face the cover carried arcs on but none of
/// which splits its interior (each a single point, or on the face's own
/// border). `cover_term` reads it as a zero-measure contact.
pub(in crate::boolean) const NO_INTERIOR_SPLIT: &str =
    "no arc on the face splits its interior (every arc is a point or on its own border)";

pub(super) fn failure_witness(leaf: usize, face: u32, residuals: &[FloatResidual]) -> TraceFailure {
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for residual in residuals {
        *counts.entry(residual.kind.label()).or_insert(0) += 1;
    }
    let histogram = counts
        .iter()
        .map(|(label, count)| format!("{label}={count}"))
        .collect::<Vec<_>>()
        .join(",");
    let details = residuals
        .iter()
        .take(8)
        .map(|residual| format!("{}:{}", residual.kind.label(), residual.detail))
        .collect::<Vec<_>>()
        .join("; ");
    TraceFailure::new(
        CARRIER_LINK,
        format!(
            "cover leaf {leaf} face {face}: the float cover left the cell excluded \
             (residuals={} [{histogram}]): {details}",
            residuals.len()
        ),
    )
}

/// One pre-arrangement raw arc on one face. It is kept as a polyline until all
/// pair arcs on the face have been collected, so ends can be chained across
/// pair boundaries (amendment 2).
#[derive(Clone, Debug)]
pub(super) struct RawArc {
    pub(super) pair: (FaceRef, FaceRef),
    pub(super) points: UvPolyline,
    /// Shared identities and canonical coordinates, aligned with `points`
    /// (both face copies of one certified arc carry the same lists).
    pub(super) ids: Vec<u64>,
    pub(super) canonical: Vec<[f64; 3]>,
}

/// The first identity of the certified-fallback point sub-namespace (inside
/// the shared range, above the triple points).
pub(super) const FALLBACK_POINT_BASE: u64 = 0x7000_0000_0000_0000;
/// The first identity of the synthetic edge-crossing sub-namespace: a fallback
/// arc end on an authored edge with no edge-face seed.
pub(super) const FALLBACK_EDGE_BASE: u64 = 0x7800_0000_0000_0000;

/// Whether an identity is a synthetic fallback edge crossing.
pub(super) fn is_fallback_edge_id(id: u64) -> bool {
    (FALLBACK_EDGE_BASE..0x8000_0000_0000_0000).contains(&id)
}

pub(super) type EdgePointMap = BTreeMap<(usize, usize, usize, (usize, u32)), Vec<([f64; 3], u64)>>;

/// Identity state for certified fallback arcs. A fallback arc used to carry no
/// identities, so every point was a face-private LOCAL id: its two face copies
/// could not weld, and an end on an authored edge split that edge on one face
/// only (ladder/11: the 0.05 mm curve of leaf 12 face 85 across skin edge
/// 1024-1025, kept on face 956 and absent on face 1024, an R3 sliver).
#[derive(Default)]
pub(super) struct FallbackIds {
    pub(super) seed_ids: BTreeMap<float_trace::SeedId, u64>,
    pub(super) seed_models: BTreeMap<float_trace::SeedId, [f64; 3]>,
    /// (leaf, edge lo, edge hi, partner face) to (model point, id).
    pub(super) edge_points: EdgePointMap,
    pub(super) next_edge: u64,
    /// Per call: which side stashes instead of keeping (see the call site).
    pub(super) stash: [bool; 2],
    /// Stashed arcs per face, decided after every pair is seen.
    pub(super) pending: Vec<((usize, u32), RawArc)>,
}

impl FallbackIds {
    /// The identity and coordinate of one fallback arc end: a seed within
    /// the band (W1; `tau_in` before) keeps the seed identity; an end on an authored edge of either
    /// face gets the synthetic edge-crossing id shared by every fallback end at
    /// that model point; otherwise `None` (the point keeps its arc id).
    pub(super) fn end_identity(
        &mut self,
        leaves: &[LeafSolid],
        seeds: &[float_trace::EdgeFaceSeed],
        keys: [(usize, u32); 2],
        uv: [[f64; 2]; 2],
        model: [f64; 3],
    ) -> Option<(u64, [f64; 3])> {
        // A fallback end is a seed's point, or another fallback end's,
        // only within the identity band (one "same point"); beyond it the
        // end keeps its own name at its own position.
        let near = |a: [f64; 3], b: [f64; 3]| {
            let reach = incidence::band_between(a, b);
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() <= reach
        };
        for seed in seeds {
            if near(seed.model, model) {
                if let (Some(&id), Some(&point)) =
                    (self.seed_ids.get(&seed.id), self.seed_models.get(&seed.id))
                {
                    witness::event("cover", "fallback_end_on_seed"); // @witness(cover.fallback_end_on_seed)
                    return Some((id, point));
                }
            }
        }
        for side in 0..2 {
            let (Some(&key), Some(&end), Some(&other)) =
                (keys.get(side), uv.get(side), keys.get(1 - side))
            else {
                continue;
            };
            let Some(leaf) = leaves.get(key.0) else {
                // @allow(R2-silent-loss): a key outside the leaf list has no authored edge; the end keeps its arc id
                continue;
            };
            let Some(((a, b), gap)) = authored_edge_for(leaf, FaceRef::new(key.0, key.1), end)
            else {
                continue;
            };
            if gap > POINT_TOL {
                continue;
            }
            let slot = self
                .edge_points
                .entry((key.0, a.min(b), a.max(b), other))
                .or_default();
            if let Some(&(point, id)) = slot.iter().find(|(point, _)| near(*point, model)) {
                witness::event("cover", "fallback_edge_id_shared"); // @witness(cover.fallback_edge_id_shared)
                return Some((id, point));
            }
            let id = FALLBACK_EDGE_BASE | (self.next_edge & 0x07ff_ffff_ffff_ffff);
            self.next_edge += 1;
            slot.push((model, id));
            witness::event("cover", "fallback_edge_id_minted"); // @witness(cover.fallback_edge_id_minted)
            return Some((id, model));
        }
        None
    }
}

/// The authored trim loop(s) of one face in its own `(u, v)` coordinates:
/// outer boundary loop plus optional interior hole loops.
#[derive(Clone, Debug)]
pub(in crate::boolean) struct FaceTrim {
    pub(in crate::boolean) polygon: Vec<[f64; 2]>,
    pub(in crate::boolean) holes: Vec<Vec<[f64; 2]>>,
}

impl FaceTrim {
    /// Classifies `point` against this multi-loop trim: `Boundary` if within
    /// `exact_uv_for_span` of any outer or hole side, `Inside` if strictly inside
    /// `polygon` and strictly outside every hole, else `Outside`.
    pub(in crate::boolean) fn side(&self, point: [f64; 2]) -> TrimSide {
        let tol = polygon_uv_tol(&self.polygon);
        let on_loop = |lp: &[[f64; 2]]| {
            polygon_edges(lp).any(|(a, b)| point_segment_gap_uv(point, a, b) <= tol)
        };
        if on_loop(&self.polygon) || self.holes.iter().any(|h| on_loop(h)) {
            return TrimSide::Boundary;
        }
        if in_trim_polygon(point, &self.polygon)
            && !self.holes.iter().any(|h| in_trim_polygon(point, h))
        {
            TrimSide::Inside
        } else {
            TrimSide::Outside
        }
    }

    /// Whether `point` lies strictly inside `polygon` and outside every hole.
    pub(in crate::boolean) fn contains_strict(&self, point: [f64; 2]) -> bool {
        in_trim_polygon(point, &self.polygon)
            && !self.holes.iter().any(|h| in_trim_polygon(point, h))
    }

    /// Whether `point` lies inside or on the boundary of this multi-loop trim.
    pub(in crate::boolean) fn contains_closed(&self, point: [f64; 2]) -> bool {
        self.side(point) != TrimSide::Outside
    }
}

/// Builds the authored trim loop(s) of one face. A face with a recorded net uses
/// the net's domain polygon (`trim_uv`: `loop_uv` with a collapsed side
/// expanded, plus `hole_uvs` when present); a netless quad uses the unit
/// square in loop order.
pub(in crate::boolean) fn face_trim(leaf: &LeafSolid, face: FaceRef) -> Option<FaceTrim> {
    let authored = leaf.boundary().faces().get(face.face() as usize)?;
    let polygon: Vec<[f64; 2]> = if let Some(net) = authored.net() {
        net.trim_uv()
    } else if authored.loop_().len() == 4 {
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    } else {
        return None;
    };
    if polygon.len() < 3 {
        return None;
    }
    let holes = authored.hole_uvs().to_vec();
    Some(FaceTrim { polygon, holes })
}

/// Where a uv point lies against an authored trim: inside, on its boundary
/// (within `exact_uv_for_span` of a segment), or outside. The one membership
/// test: the parity test alone decides a point on a trim side by its last
/// bit (refined run ends were dropped that way), so the boundary is decided
/// first and explicitly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::boolean) enum TrimSide {
    /// Strictly inside the polygon.
    Inside,
    /// On a polygon side, within `exact_uv_for_span`.
    Boundary,
    /// Outside the polygon.
    Outside,
}

/// Scale-invariant UV boundary slack for `polygon`, via `incidence::exact_uv_for_span`.
fn polygon_uv_tol(polygon: &[[f64; 2]]) -> f64 {
    let (mut u0, mut u1, mut v0, mut v1) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for p in polygon {
        if p[0].is_finite() && p[1].is_finite() {
            u0 = u0.min(p[0]);
            u1 = u1.max(p[0]);
            v0 = v0.min(p[1]);
            v1 = v1.max(p[1]);
        }
    }
    let span = if u0.is_finite() && v0.is_finite() {
        (u1 - u0).max(v1 - v0)
    } else {
        1.0
    };
    incidence::exact_uv_for_span(span)
}

fn polygon_edges(points: &[[f64; 2]]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    points.iter().copied().zip(
        points
            .iter()
            .copied()
            .skip(1)
            .chain(points.first().copied()),
    )
}

/// Classifies `point` against `polygon` (see [`TrimSide`]).
pub(in crate::boolean) fn trim_side(point: [f64; 2], polygon: &[[f64; 2]]) -> TrimSide {
    let tol = polygon_uv_tol(polygon);
    if polygon_edges(polygon).any(|(a, b)| point_segment_gap_uv(point, a, b) <= tol) {
        TrimSide::Boundary
    } else if in_trim_polygon(point, polygon) {
        TrimSide::Inside
    } else {
        TrimSide::Outside
    }
}

/// Whether a uv point is inside the authored trim polygon.
pub(in crate::boolean) fn in_trim_polygon(point: [f64; 2], polygon: &[[f64; 2]]) -> bool {
    let mut inside = false;
    for (current, next) in polygon_edges(polygon) {
        if (current[1] > point[1]) != (next[1] > point[1]) {
            let intersection = current[0]
                + (point[1] - current[1]) * (next[0] - current[0]) / (next[1] - current[1]);
            if point[0] < intersection {
                inside = !inside;
            }
        }
    }
    inside
}

/// One per-face arc polyline with its cross-operand canonical identities.
#[derive(Clone, Debug, Default)]
pub(in crate::boolean) struct FaceArc {
    pub(in crate::boolean) points: Vec<[f64; 2]>,
    pub(in crate::boolean) ids: Vec<u64>,
    pub(in crate::boolean) canonical: Vec<[f64; 3]>,
    /// The other leaf of the arc's producing pair (TRACE-1), when known.
    pub(in crate::boolean) partner: Option<usize>,
    /// The trace arc ordinal and the face on the arc's other side, for a
    /// traced arc (the triple-point weld pairs the two copies of one arc).
    pub(in crate::boolean) origin: Option<(usize, (usize, u32))>,
    /// Other leaves this arc also stands for, per 1-cell (keyed by its sorted
    /// end identities): coincident copies of the same curve against those
    /// leaves were merged into it (drop_coincident_runs). Crossing such a
    /// 1-cell crosses every one of those leaves.
    pub(in crate::boolean) also: Vec<((u64, u64), usize)>,
}

impl FaceArc {
    /// A direct boundary-segment split point with no interior segment or
    /// synthetic tip: inserted directly into `face_arrangement::build_dcel_with`'s
    /// `ring_ends`.
    pub(in crate::boolean) fn border_split(uv: [f64; 2], id: u64, model: [f64; 3]) -> Self {
        Self {
            points: vec![uv],
            ids: vec![id],
            canonical: vec![model],
            partner: None,
            origin: None,
            also: Vec::new(),
        }
    }

    /// Whether this entry is a direct 1-point boundary-segment split.
    pub(in crate::boolean) fn is_border_split(&self) -> bool {
        self.points.len() == 1
            && self.ids.len() == 1
            && self.canonical.len() == 1
            && self.partner.is_none()
            && self.origin.is_none()
    }
}

/// The uv distance from a point to the segment `a..b`.
pub(in crate::boolean) fn point_segment_gap_uv(point: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let length2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if length2 > 0.0 {
        (((point[0] - a[0]) * ab[0]) + ((point[1] - a[1]) * ab[1])) / length2
    } else {
        0.0
    }
    .clamp(0.0, 1.0);
    let nearest = [a[0] + t * ab[0], a[1] + t * ab[1]];
    ((point[0] - nearest[0]).powi(2) + (point[1] - nearest[1]).powi(2)).sqrt()
}
