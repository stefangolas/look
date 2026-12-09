#![deny(clippy::unwrap_used)]

//! RZ-40a: the analytic carrier (lines, circles/arcs, conics).
//!
//! RZ-40-shim froze the [`Carrier`] contract; RZ-40a fills it for the analytic
//! family.
//!
//! The carrier reconstructs the RZ-22a analytic leaves from the authored
//! boundary it receives: a six-quad `Box` is a polyhedral plane complex, and a
//! leaf carrying circle/conic carriers is a surface of revolution (cylinder,
//! cone, sphere or torus). All five operations are closed form over those
//! reconstructed parameters; an unrecognised boundary refuses typed.

use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI};

use truck_certified::formal::exact::CertifiedInterval;
use truck_certified::quadric_classifier::{
    classify_plane_quadric, classify_quadric_intersection, is_quadric_pair_disjoint_with_hint,
    PlaneQuadricRelation, QuadricClassification, QuadricSurface,
};
use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};

use super::{
    Carrier, CarrierClass, CarrierFamily, CarrierJet, ClaimVerdict, FaceIncidencePair, FaceParam,
    FaceRef, IntersectionCover, LeafBoundary, LeafSolid, RegularChart, TraceFailure, CARRIER_LINK,
};

/// The analytic carrier.
#[derive(Clone, Copy, Debug, Default)]
pub struct AnalyticCarrier;

impl Carrier for AnalyticCarrier {
    fn eval(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<[f64; 3], Cause> {
        require_param(param)?;
        let chart = face_chart(leaf, face)?;
        Ok(chart.eval(param[0], param[1]))
    }

    fn jet(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<CarrierJet, Cause> {
        require_param(param)?;
        let chart = face_chart(leaf, face)?;
        let (point, du, dv) = chart.jet(param[0], param[1]);
        Ok(CarrierJet::new(point, du, dv))
    }

    fn enclose(
        &self,
        leaf: &LeafSolid,
        face: FaceRef,
        domain: [FaceParam; 2],
    ) -> Result<[[f64; 3]; 2], Cause> {
        for param in domain {
            require_param(param)?;
        }
        let chart = face_chart(leaf, face)?;
        Ok(chart.enclose(domain))
    }

    fn invert(
        &self,
        leaves: &[LeafSolid],
        pair: FaceIncidencePair,
        cover: &IntersectionCover,
    ) -> ClaimVerdict {
        let left = pair.left();
        let right = pair.right();
        let Some(left_leaf) = leaves.get(left.leaf()) else {
            return ClaimVerdict::Uncertifiable(unsupported("pair leaf index out of range"));
        };
        let Some(right_leaf) = leaves.get(right.leaf()) else {
            return ClaimVerdict::Uncertifiable(unsupported("pair leaf index out of range"));
        };
        if let Err(cause) = analyse_leaf(left_leaf.boundary()) {
            return ClaimVerdict::Uncertifiable(cause);
        }
        if let Err(cause) = analyse_leaf(right_leaf.boundary()) {
            return ClaimVerdict::Uncertifiable(cause);
        }

        let mut charts: Vec<RegularChart> = Vec::new();
        for cell in cover.regular() {
            let matches_left = cell.leaf() == left.leaf() && cell.face() == left.face();
            let matches_right = cell.leaf() == right.leaf() && cell.face() == right.face();
            if matches_left || matches_right {
                charts.push(cell.chart().clone());
            }
        }
        if !charts.is_empty() {
            return ClaimVerdict::Certified(charts);
        }

        let left_box = left_leaf.boundary().face_bbox(left.face() as usize);
        let right_box = right_leaf.boundary().face_bbox(right.face() as usize);
        if let (Some(a), Some(b)) = (left_box, right_box) {
            let pad = crate::boolean::incidence::exact_at(&[a[0], a[1], b[0], b[1]]);
            if !crate::boolean::contact::boxes_touch(a, b, pad) {
                return ClaimVerdict::Refuted(TraceFailure::new(
                    CARRIER_LINK,
                    "the two face boxes are disjoint",
                ));
            }
        }

        let Ok(left_chart) = face_chart(left_leaf, left) else {
            return ClaimVerdict::Uncertifiable(unsupported("the left face has no analytic chart"));
        };
        let Ok(right_chart) = face_chart(right_leaf, right) else {
            return ClaimVerdict::Uncertifiable(unsupported(
                "the right face has no analytic chart",
            ));
        };
        if let (Some(a), Some(b), Some(ia), Some(ib)) = (
            left_chart.planar(),
            right_chart.planar(),
            left_box,
            right_box,
        ) {
            if planar_faces_miss(left_leaf, left, right_leaf, right) {
                crate::boolean::witness::event("analytic", "planar_line_misses_face"); // @witness(analytic.planar_line_misses_face)
                return ClaimVerdict::Refuted(TraceFailure::new(
                    CARRIER_LINK,
                    "the planar pair's intersection line misses one of the two faces",
                ));
            }
            return match planar_pair_chart(a, b, ia, ib) {
                Ok(Some(chart)) => ClaimVerdict::Certified(vec![chart]),
                Ok(None) => ClaimVerdict::Refuted(TraceFailure::new(
                    CARRIER_LINK,
                    "the planar pair admits no transverse trace",
                )),
                Err(cause) => ClaimVerdict::Uncertifiable(cause),
            };
        }

        if let (FaceChart::Revolved(left_rev), FaceChart::Revolved(right_rev)) =
            (left_chart, right_chart)
        {
            if let Some(q_hint) =
                could_be_provably_disjoint_f64(&left_rev, &right_rev, left_box, right_box)
            {
                if quadric_pair_provably_disjoint(
                    &left_rev.surface,
                    &right_rev.surface,
                    q_hint,
                    left_box,
                    right_box,
                ) {
                    return ClaimVerdict::Refuted(TraceFailure::new(
                        CARRIER_LINK,
                        "quadric pencil is definite (empty intersection)",
                    ));
                }
            }
        } else if let Some((patch, rev_face)) = match (left_chart, right_chart) {
            (FaceChart::Planar(p), FaceChart::Revolved(r)) => Some((p, r)),
            (FaceChart::Revolved(r), FaceChart::Planar(p)) => Some((p, r)),
            _ => None,
        } {
            if let Some((normal, offset)) = patch.plane() {
                if could_plane_quadric_be_disjoint_f64(
                    &patch, normal, offset, &rev_face, left_box, right_box,
                ) && plane_quadric_provably_disjoint(
                    normal,
                    offset,
                    &rev_face.surface,
                    left_box,
                    right_box,
                ) {
                    return ClaimVerdict::Refuted(TraceFailure::new(
                        CARRIER_LINK,
                        "plane and quadric are disjoint",
                    ));
                }
            }
        }

        ClaimVerdict::Uncertifiable(undecided(
            "no certified analytic intersection chart for this face pair",
        ))
    }

    fn class(&self) -> CarrierFamily {
        CarrierFamily::Analytic
    }
}

fn require_param(param: FaceParam) -> Result<(), Cause> {
    if param.iter().all(|value| value.is_finite()) {
        Ok(())
    } else {
        Err(non_finite("a face parameter is not finite"))
    }
}

fn unsupported(detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::NotBuilt {
            link: CARRIER_LINK.to_string(),
        },
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(CARRIER_LINK.to_string()),
            predicate: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

fn non_finite(detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Disproven,
        kind: RefusalKind::NonFinite,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(CARRIER_LINK.to_string()),
            predicate: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

fn undecided(detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::IncompleteStartSet,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(CARRIER_LINK.to_string()),
            predicate: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum AnalyticErr {
    NonFinite(&'static str),
    Unsupported(&'static str),
}

impl AnalyticErr {
    fn into_cause(self) -> Cause {
        match self {
            AnalyticErr::NonFinite(detail) => non_finite(detail),
            AnalyticErr::Unsupported(detail) => unsupported(detail),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum LeafModel {
    Planar,
    Revolution(RevSurface),
    /// A revolved leaf whose profile is several analytic segments: each
    /// lateral face is fitted on its own profile points.
    Profiled(RevFrame),
}

fn analyse_leaf(boundary: &LeafBoundary) -> Result<LeafModel, Cause> {
    boundary
        .analytic_cache()
        .get_or_init(|| analyse_leaf_uncached(boundary))
        .map_err(AnalyticErr::into_cause)
}

fn analyse_leaf_uncached(boundary: &LeafBoundary) -> Result<LeafModel, AnalyticErr> {
    if !boundary
        .vertices()
        .iter()
        .all(|vertex| vertex.iter().all(|value| value.is_finite()))
    {
        return Err(AnalyticErr::NonFinite("a leaf vertex is not finite"));
    }
    let mut has_curved = false;
    let mut has_spline = false;
    for face in boundary.faces() {
        for carrier in face.carriers() {
            match carrier {
                CarrierClass::Line => {}
                CarrierClass::Circle | CarrierClass::Conic => has_curved = true,
                CarrierClass::Spline => has_spline = true,
            }
        }
    }
    if has_spline {
        return Err(AnalyticErr::Unsupported(
            "the analytic carrier does not serve spline carriers",
        ));
    }
    if has_curved {
        return analyse_revolution(boundary);
    }
    let box_like = boundary.faces().len() == 6
        && boundary.faces().iter().all(|face| {
            face.len() == 4 && face.carriers().iter().all(|c| *c == CarrierClass::Line)
        });
    if box_like {
        Ok(LeafModel::Planar)
    } else {
        Err(AnalyticErr::Unsupported(
            "the analytic carrier serves the RZ-22a Box and revolved leaves",
        ))
    }
}

#[derive(Clone, Debug)]
struct CircleRing {
    center: [f64; 3],
    normal: [f64; 3],
    vertices: Vec<usize>,
}

fn circle_rings(boundary: &LeafBoundary) -> Vec<CircleRing> {
    let mut adjacency: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
    for face in boundary.faces() {
        let loop_ = face.loop_();
        let carriers = face.carriers();
        let n = loop_.len();
        for i in 0..n {
            if carriers.get(i) != Some(&CarrierClass::Circle) {
                continue;
            }
            let (Some(&a), Some(&b)) = (loop_.get(i), loop_.get((i + 1) % n)) else {
                continue;
            };
            if a == b {
                continue;
            }
            adjacency.entry(a).or_default().push(b);
            adjacency.entry(b).or_default().push(a);
        }
    }

    let mut visited: FxHashSet<usize> = FxHashSet::default();
    let mut rings = Vec::new();
    let mut starts: Vec<usize> = adjacency.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        if visited.contains(&start) {
            continue;
        }
        let mut component = Vec::new();
        let mut previous = None;
        let mut current = start;
        loop {
            if !visited.insert(current) {
                break;
            }
            component.push(current);
            let Some(neighbours) = adjacency.get(&current) else {
                break;
            };
            let Some(&next) = neighbours.iter().find(|&&next| Some(next) != previous) else {
                break;
            };
            if next == start {
                break;
            }
            previous = Some(current);
            current = next;
        }
        if component.len() >= 3 {
            if let Some(ring) = fit_ring(boundary.vertices(), &component) {
                rings.push(ring);
            }
        }
    }
    rings
}

fn fit_ring(vertices: &[[f64; 3]], component: &[usize]) -> Option<CircleRing> {
    let points: Vec<[f64; 3]> = component
        .iter()
        .filter_map(|index| vertices.get(*index).copied())
        .collect();
    if points.len() < 3 {
        return None;
    }
    let p0 = points[0];
    let mut normal = [0.0; 3];
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        normal = add(normal, cross(sub(a, p0), sub(b, p0)));
    }
    let mut normal = normalize(normal)?;
    if normal.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let mut e1 = normalize(sub(points[1], p0))?;
    let e2 = normalize(cross(normal, e1))?;
    if !e1.iter().all(|value| value.is_finite()) || !e2.iter().all(|value| value.is_finite()) {
        return None;
    }
    e1 = normalize(cross(e2, normal))?;

    let mut flat = Vec::with_capacity(points.len());
    for point in &points {
        let relative = sub(*point, p0);
        flat.push((dot(relative, e1), dot(relative, e2)));
    }
    let (cx, cy, radius, _) = fit_circle_2d(&flat)?;
    let center = add(p0, add(scale(e1, cx), scale(e2, cy)));
    if !center.iter().all(|value| value.is_finite()) || radius <= 0.0 {
        return None;
    }
    if dot(normal, cross(e1, e2)) < 0.0 {
        normal = neg(normal);
    }
    Some(CircleRing {
        center,
        normal,
        vertices: component.to_vec(),
    })
}

fn fit_circle_2d(points: &[(f64, f64)]) -> Option<(f64, f64, f64, f64)> {
    if points.len() < 3 {
        return None;
    }
    let mut matrix = [[0.0f64; 3]; 3];
    let mut rhs = [0.0f64; 3];
    for &(x, y) in points {
        let row = [2.0 * x, 2.0 * y, 1.0];
        let value = x * x + y * y;
        for i in 0..3 {
            rhs[i] += row[i] * value;
            for j in 0..3 {
                matrix[i][j] += row[i] * row[j];
            }
        }
    }
    let solution = solve3(matrix, rhs)?;
    let (cx, cy) = (solution[0], solution[1]);
    if !cx.is_finite() || !cy.is_finite() {
        return None;
    }
    let mut radius = 0.0;
    for &(x, y) in points {
        radius += ((x - cx) * (x - cx) + (y - cy) * (y - cy)).sqrt();
    }
    radius /= points.len() as f64;
    if !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let mut residual: f64 = 0.0;
    for &(x, y) in points {
        let distance = ((x - cx) * (x - cx) + (y - cy) * (y - cy)).sqrt();
        residual = residual.max((distance - radius).abs());
    }
    Some((cx, cy, radius, residual))
}

fn solve3(mut matrix: [[f64; 3]; 3], mut rhs: [f64; 3]) -> Option<[f64; 3]> {
    for column in 0..3 {
        let mut pivot = column;
        for row in (column + 1)..3 {
            if matrix[row][column].abs() > matrix[pivot][column].abs() {
                pivot = row;
            }
        }
        if matrix[pivot][column].abs() < 1.0e-18 {
            return None;
        }
        matrix.swap(column, pivot);
        rhs.swap(column, pivot);
        let diagonal = matrix[column][column];
        for j in column..3 {
            matrix[column][j] /= diagonal;
        }
        rhs[column] /= diagonal;
        for row in 0..3 {
            if row == column {
                continue;
            }
            let factor = matrix[row][column];
            if factor == 0.0 {
                continue;
            }
            for j in column..3 {
                matrix[row][j] -= factor * matrix[column][j];
            }
            rhs[row] -= factor * rhs[column];
        }
    }
    Some(rhs)
}

#[derive(Clone, Copy, Debug)]
enum RevKind {
    Cylinder {
        radius: f64,
    },
    Cone {
        slope: f64,
        intercept: f64,
    },
    Sphere {
        center: [f64; 3],
        radius: f64,
    },
    Torus {
        center: [f64; 3],
        major: f64,
        minor: f64,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RevSurface {
    kind: RevKind,
    axis: [f64; 3],
    origin: [f64; 3],
    e1: [f64; 3],
    e2: [f64; 3],
}

fn analyse_revolution(boundary: &LeafBoundary) -> Result<LeafModel, AnalyticErr> {
    let rings = circle_rings(boundary);
    if rings.is_empty() {
        return Err(AnalyticErr::Unsupported(
            "the revolution leaf carries no circle ring",
        ));
    }
    let first_normal = rings[0].normal;
    let mut axis = [0.0; 3];
    let mut origin = [0.0; 3];
    for ring in &rings {
        let normal = if dot(ring.normal, first_normal) < 0.0 {
            neg(ring.normal)
        } else {
            ring.normal
        };
        axis = add(axis, normal);
        origin = add(origin, ring.center);
    }
    let axis = normalize(axis).ok_or(AnalyticErr::Unsupported(
        "the revolution rings have no common axis",
    ))?;
    let origin = scale(origin, 1.0 / rings.len() as f64);

    let mut lateral: BTreeSet<usize> = BTreeSet::new();
    for ring in &rings {
        for &index in &ring.vertices {
            lateral.insert(index);
        }
    }
    if lateral.is_empty() {
        return Err(AnalyticErr::Unsupported(
            "the revolution leaf has no lateral vertices",
        ));
    }
    let mut min_ring_t = f64::INFINITY;
    let mut max_ring_t = f64::NEG_INFINITY;
    for &index in &lateral {
        if let Some(point) = boundary.vertices().get(index) {
            let t = dot(sub(*point, origin), axis);
            min_ring_t = min_ring_t.min(t);
            max_ring_t = max_ring_t.max(t);
        }
    }
    let ring_tolerance = 1.0e-9 * (max_ring_t - min_ring_t).max(1.0);
    for (index, point) in boundary.vertices().iter().enumerate() {
        if lateral.contains(&index) {
            continue;
        }
        let relative = sub(*point, origin);
        let t = dot(relative, axis);
        let perpendicular = sub(relative, scale(axis, t));
        if norm(perpendicular) <= ring_tolerance
            && (t < min_ring_t - ring_tolerance || t > max_ring_t + ring_tolerance)
        {
            lateral.insert(index);
        }
    }
    let mut reference = None;
    for &index in &lateral {
        let Some(point) = boundary.vertices().get(index) else {
            continue;
        };
        let relative = sub(*point, origin);
        let perpendicular = sub(relative, scale(axis, dot(relative, axis)));
        if norm(perpendicular) > 1.0e-12 {
            reference = Some(perpendicular);
            break;
        }
    }
    let reference = reference.ok_or(AnalyticErr::Unsupported(
        "the axis carries no radial vertex",
    ))?;
    let e1 =
        normalize(reference).ok_or(AnalyticErr::Unsupported("the axis reference is degenerate"))?;
    let e2 = normalize(cross(axis, e1))
        .ok_or(AnalyticErr::Unsupported("the axis frame is degenerate"))?;

    // Ensure unused FxHashSet import isn't flagged if only circle_rings uses it.
    let mut profile: Vec<(f64, f64)> = Vec::new();
    for &index in &lateral {
        let Some(point) = boundary.vertices().get(index) else {
            continue;
        };
        let relative = sub(*point, origin);
        let t = dot(relative, axis);
        let perpendicular = sub(relative, scale(axis, t));
        profile.push((norm(perpendicular), t));
    }
    if profile.len() < 3 {
        return Err(AnalyticErr::Unsupported(
            "the revolution profile has too few vertices",
        ));
    }

    let frame = RevFrame {
        axis,
        origin,
        e1,
        e2,
    };
    match fit_revolution_kind_err(&profile, origin, axis)? {
        Some(kind) => Ok(LeafModel::Revolution(frame.with_kind(kind))),
        // A profile of several segments (a chorded spline, a stepped
        // shaft) is no single analytic family; each lateral face spans one
        // segment and is fitted on its own (`face_chart`).
        None => Ok(LeafModel::Profiled(frame)),
    }
}

/// The axis frame of a revolved leaf, without a profile family.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RevFrame {
    axis: [f64; 3],
    origin: [f64; 3],
    e1: [f64; 3],
    e2: [f64; 3],
}

impl RevFrame {
    fn with_kind(self, kind: RevKind) -> RevSurface {
        RevSurface {
            kind,
            axis: self.axis,
            origin: self.origin,
            e1: self.e1,
            e2: self.e2,
        }
    }

    /// The `(rho, t)` profile point of a model point.
    fn profile_point(&self, point: [f64; 3]) -> (f64, f64) {
        let relative = sub(point, self.origin);
        let t = dot(relative, self.axis);
        (norm(sub(relative, scale(self.axis, t))), t)
    }
}

/// The analytic family of a revolution profile: `Ok(None)` when no single
/// cylinder, cone, sphere or torus carries every profile point.
fn fit_revolution_kind(
    profile: &[(f64, f64)],
    origin: [f64; 3],
    axis: [f64; 3],
) -> Result<Option<RevKind>, Cause> {
    fit_revolution_kind_err(profile, origin, axis).map_err(AnalyticErr::into_cause)
}

fn fit_revolution_kind_err(
    profile: &[(f64, f64)],
    origin: [f64; 3],
    axis: [f64; 3],
) -> Result<Option<RevKind>, AnalyticErr> {
    let min_t = profile
        .iter()
        .map(|(_, t)| *t)
        .fold(f64::INFINITY, f64::min);
    let max_t = profile
        .iter()
        .map(|(_, t)| *t)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_rho = profile
        .iter()
        .map(|(rho, _)| *rho)
        .fold(f64::INFINITY, f64::min);
    let max_rho = profile
        .iter()
        .map(|(rho, _)| *rho)
        .fold(f64::NEG_INFINITY, f64::max);
    if !min_t.is_finite() || !max_t.is_finite() || !min_rho.is_finite() || !max_rho.is_finite() {
        return Err(AnalyticErr::NonFinite(
            "the revolution profile is not finite",
        ));
    }
    let scale_hint = (max_t - min_t).max(max_rho).max(1.0);
    let tolerance = 1.0e-7 * scale_hint;
    if max_rho - min_rho <= tolerance {
        let radius = profile.iter().map(|(rho, _)| *rho).sum::<f64>() / profile.len() as f64;
        return Ok(Some(RevKind::Cylinder { radius }));
    }
    if let Some((slope, intercept, residual)) = fit_profile_line(profile) {
        if residual <= tolerance {
            return Ok(Some(RevKind::Cone { slope, intercept }));
        }
    }
    let Ok((cx, cy, radius, circle_residual)) = circle_profile(profile) else {
        return Ok(None);
    };
    if circle_residual > tolerance {
        return Ok(None);
    }
    Ok(Some(if cx.abs() <= tolerance.max(1.0e-12) {
        RevKind::Sphere {
            center: add(origin, scale(axis, cy)),
            radius,
        }
    } else {
        RevKind::Torus {
            center: add(origin, scale(axis, cy)),
            major: cx,
            minor: radius,
        }
    }))
}

fn fit_profile_line(profile: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    let count = profile.len() as f64;
    let sum_t: f64 = profile.iter().map(|(_, t)| *t).sum();
    let sum_rho: f64 = profile.iter().map(|(rho, _)| *rho).sum();
    let sum_tt: f64 = profile.iter().map(|(_, t)| t * t).sum();
    let sum_tr: f64 = profile.iter().map(|(rho, t)| rho * t).sum();
    let denominator = count * sum_tt - sum_t * sum_t;
    if denominator.abs() < 1.0e-18 {
        return None;
    }
    let slope = (count * sum_tr - sum_t * sum_rho) / denominator;
    let intercept = (sum_rho - slope * sum_t) / count;
    if !slope.is_finite() || !intercept.is_finite() {
        return None;
    }
    let mut residual: f64 = 0.0;
    for &(rho, t) in profile {
        residual = residual.max((rho - (slope * t + intercept)).abs());
    }
    Some((slope, intercept, residual))
}

fn circle_profile(profile: &[(f64, f64)]) -> Result<(f64, f64, f64, f64), Cause> {
    let flat: Vec<(f64, f64)> = profile.iter().map(|(rho, t)| (*rho, *t)).collect();
    fit_circle_2d(&flat).ok_or_else(|| unsupported("the revolution profile has no circle fit"))
}

impl RevSurface {
    fn level_of(&self, point: [f64; 3]) -> f64 {
        match self.kind {
            RevKind::Cylinder { .. } | RevKind::Cone { .. } => {
                dot(sub(point, self.origin), self.axis)
            }
            RevKind::Sphere { center, radius } => {
                let value = dot(sub(point, center), self.axis) / radius;
                value.clamp(-1.0, 1.0).acos()
            }
            RevKind::Torus { center, major, .. } => {
                let relative = sub(point, center);
                let axial = dot(relative, self.axis);
                let radial = sub(relative, scale(self.axis, axial));
                axial.atan2(norm(radial) - major)
            }
        }
    }

    fn unwrap_level(&self, reference: f64, level: f64) -> f64 {
        match self.kind {
            RevKind::Torus { .. } => reference + wrap_angle(level - reference),
            RevKind::Cylinder { .. } | RevKind::Cone { .. } | RevKind::Sphere { .. } => level,
        }
    }

    fn theta_of(&self, point: [f64; 3]) -> Option<f64> {
        let relative = sub(point, self.origin);
        let perpendicular = sub(relative, scale(self.axis, dot(relative, self.axis)));
        if norm(perpendicular) <= 1.0e-12 {
            None
        } else {
            Some(dot(perpendicular, self.e2).atan2(dot(perpendicular, self.e1)))
        }
    }

    fn point_and_derivatives(&self, level: f64, theta: f64) -> ([f64; 3], [f64; 3], [f64; 3]) {
        let (sin, cos) = theta.sin_cos();
        let radial = add(scale(self.e1, cos), scale(self.e2, sin));
        match self.kind {
            RevKind::Cylinder { radius } => {
                let point = add(
                    add(self.origin, scale(self.axis, level)),
                    scale(radial, radius),
                );
                let du = self.axis;
                let dv = scale(add(scale(self.e1, -sin), scale(self.e2, cos)), radius);
                (point, du, dv)
            }
            RevKind::Cone { slope, intercept } => {
                let radius = slope * level + intercept;
                let point = add(
                    add(self.origin, scale(self.axis, level)),
                    scale(radial, radius),
                );
                let du = add(self.axis, scale(radial, slope));
                let dv = scale(add(scale(self.e1, -sin), scale(self.e2, cos)), radius);
                (point, du, dv)
            }
            RevKind::Sphere { center, radius } => {
                let (sin_phi, cos_phi) = level.sin_cos();
                let point = add(
                    center,
                    scale(
                        add(scale(radial, sin_phi), scale(self.axis, cos_phi)),
                        radius,
                    ),
                );
                let du = scale(
                    sub(scale(radial, cos_phi), scale(self.axis, sin_phi)),
                    radius,
                );
                let dv = scale(
                    add(scale(self.e1, -sin), scale(self.e2, cos)),
                    radius * sin_phi,
                );
                (point, du, dv)
            }
            RevKind::Torus {
                center,
                major,
                minor,
            } => {
                let (sin_psi, cos_psi) = level.sin_cos();
                let radial_factor = major + minor * cos_psi;
                let point = add(
                    add(center, scale(radial, radial_factor)),
                    scale(self.axis, minor * sin_psi),
                );
                let du = add(
                    scale(radial, -minor * sin_psi),
                    scale(self.axis, minor * cos_psi),
                );
                let dv = scale(
                    add(scale(self.e1, -sin), scale(self.e2, cos)),
                    radial_factor,
                );
                (point, du, dv)
            }
        }
    }

    fn enclose(&self, level: Interval, theta: Interval) -> [[f64; 3]; 2] {
        let cos_theta = cos_interval(theta);
        let sin_theta = sin_interval(theta);
        let (radial_x, radial_y, radial_z) = (
            add_interval(
                scale_interval(cos_theta, self.e1[0]),
                scale_interval(sin_theta, self.e2[0]),
            ),
            add_interval(
                scale_interval(cos_theta, self.e1[1]),
                scale_interval(sin_theta, self.e2[1]),
            ),
            add_interval(
                scale_interval(cos_theta, self.e1[2]),
                scale_interval(sin_theta, self.e2[2]),
            ),
        );
        match self.kind {
            RevKind::Cylinder { radius } => {
                let mut lo = [0.0; 3];
                let mut hi = [0.0; 3];
                let radial = [
                    scale_interval(radial_x, radius),
                    scale_interval(radial_y, radius),
                    scale_interval(radial_z, radius),
                ];
                for axis in 0..3 {
                    let value = add_interval(
                        constant_interval(self.origin[axis]),
                        add_interval(scale_interval(level, self.axis[axis]), radial[axis]),
                    );
                    lo[axis] = value.lo;
                    hi[axis] = value.hi;
                }
                [lo, hi]
            }
            RevKind::Cone { slope, intercept } => {
                let radius =
                    add_interval(scale_interval(level, slope), constant_interval(intercept));
                let radial = [
                    mul_interval(radial_x, radius),
                    mul_interval(radial_y, radius),
                    mul_interval(radial_z, radius),
                ];
                let mut lo = [0.0; 3];
                let mut hi = [0.0; 3];
                for axis in 0..3 {
                    let value = add_interval(
                        constant_interval(self.origin[axis]),
                        add_interval(scale_interval(level, self.axis[axis]), radial[axis]),
                    );
                    lo[axis] = value.lo;
                    hi[axis] = value.hi;
                }
                [lo, hi]
            }
            RevKind::Sphere { center, radius } => {
                let sin_phi = sin_interval(level);
                let cos_phi = cos_interval(level);
                let radial = [
                    mul_interval(radial_x, sin_phi),
                    mul_interval(radial_y, sin_phi),
                    mul_interval(radial_z, sin_phi),
                ];
                let axial = scale_interval(cos_phi, 1.0);
                let mut lo = [0.0; 3];
                let mut hi = [0.0; 3];
                for axis in 0..3 {
                    let value = add_interval(
                        constant_interval(center[axis]),
                        scale_interval(
                            add_interval(radial[axis], scale_interval(axial, self.axis[axis])),
                            radius,
                        ),
                    );
                    lo[axis] = value.lo;
                    hi[axis] = value.hi;
                }
                [lo, hi]
            }
            RevKind::Torus {
                center,
                major,
                minor,
            } => {
                let sin_psi = sin_interval(level);
                let cos_psi = cos_interval(level);
                let radial_factor =
                    add_interval(constant_interval(major), scale_interval(cos_psi, minor));
                let radial = [
                    mul_interval(radial_x, radial_factor),
                    mul_interval(radial_y, radial_factor),
                    mul_interval(radial_z, radial_factor),
                ];
                let axial = scale_interval(sin_psi, minor);
                let mut lo = [0.0; 3];
                let mut hi = [0.0; 3];
                for axis in 0..3 {
                    let value = add_interval(
                        constant_interval(center[axis]),
                        add_interval(radial[axis], scale_interval(axial, self.axis[axis])),
                    );
                    lo[axis] = value.lo;
                    hi[axis] = value.hi;
                }
                [lo, hi]
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct PlanarPatch {
    p0: [f64; 3],
    p1: [f64; 3],
    p2: [f64; 3],
    p3: [f64; 3],
    quad: bool,
}

impl PlanarPatch {
    fn from_face(boundary: &LeafBoundary, face: &super::LeafFace) -> Result<Self, Cause> {
        let mut points = Vec::new();
        for &index in face.loop_() {
            points.push(
                *boundary
                    .vertices()
                    .get(index)
                    .ok_or_else(|| non_finite("a face loop names an out-of-range vertex"))?,
            );
        }
        if points.len() < 3 {
            return Err(unsupported("a planar face has fewer than three vertices"));
        }
        if points.len() > 4 {
            return Err(unsupported("a planar face has more than four vertices"));
        }
        let p0 = points[0];
        let p1 = points[1];
        let p2 = points[2];
        let p3 = if points.len() == 4 { points[3] } else { p0 };
        let normal = cross(sub(p1, p0), sub(p2, p0));
        if norm(normal) <= 1.0e-15 {
            return Err(unsupported("a planar face is degenerate"));
        }
        Ok(Self {
            p0,
            p1,
            p2,
            p3,
            quad: points.len() == 4,
        })
    }

    fn eval(&self, u: f64, v: f64) -> [f64; 3] {
        if self.quad {
            let a = scale(self.p0, (1.0 - u) * (1.0 - v));
            let b = scale(self.p1, u * (1.0 - v));
            let c = scale(self.p2, u * v);
            let d = scale(self.p3, (1.0 - u) * v);
            add(add(a, b), add(c, d))
        } else {
            add(
                self.p0,
                add(
                    scale(sub(self.p1, self.p0), u),
                    scale(sub(self.p2, self.p0), v),
                ),
            )
        }
    }

    fn jet(&self, u: f64, v: f64) -> ([f64; 3], [f64; 3], [f64; 3]) {
        if self.quad {
            let du = add(
                scale(sub(self.p1, self.p0), 1.0 - v),
                scale(sub(self.p2, self.p3), v),
            );
            let dv = add(
                scale(sub(self.p3, self.p0), 1.0 - u),
                scale(sub(self.p2, self.p1), u),
            );
            (self.eval(u, v), du, dv)
        } else {
            (
                self.eval(u, v),
                sub(self.p1, self.p0),
                sub(self.p2, self.p0),
            )
        }
    }

    fn plane(&self) -> Option<([f64; 3], f64)> {
        let other = if self.quad { self.p3 } else { self.p2 };
        let normal = normalize(cross(sub(self.p1, self.p0), sub(other, self.p0)))?;
        Some((normal, dot(normal, self.p0)))
    }
}

/// Converts a reconstructed [`RevSurface`] into a rational [`QuadricSurface`]
/// (`None` for degree-4 `Torus` or degenerate radii).
fn rev_surface_to_quadric(rev: &RevSurface) -> Option<QuadricSurface> {
    match rev.kind {
        RevKind::Cylinder { radius } => QuadricSurface::cylinder(rev.origin, rev.axis, radius),
        RevKind::Cone { slope, intercept } => {
            if !slope.is_finite() || !intercept.is_finite() {
                return None;
            }
            if slope == 0.0 {
                return QuadricSurface::cylinder(rev.origin, rev.axis, intercept.abs());
            }
            let apex = add(rev.origin, scale(rev.axis, -intercept / slope));
            QuadricSurface::cone_with_slope(apex, rev.axis, slope.abs())
        }
        RevKind::Sphere { center, radius } => QuadricSurface::sphere(center, radius),
        RevKind::Torus { .. } => None,
    }
}

/// Classifies the analytic quadric pair underlying `(left, lface)` and
/// `(right, rface)` when both faces reconstruct to quadric surfaces.
#[allow(dead_code)]
pub(crate) fn classify_analytic_quadric_pair(
    left: &LeafSolid,
    lface: FaceRef,
    right: &LeafSolid,
    rface: FaceRef,
) -> Option<QuadricClassification> {
    let lchart = face_chart(left, lface).ok()?;
    let rchart = face_chart(right, rface).ok()?;
    let (FaceChart::Revolved(lrev), FaceChart::Revolved(rrev)) = (lchart, rchart) else {
        return None;
    };
    let qa = rev_surface_to_quadric(&lrev.surface)?;
    let qb = rev_surface_to_quadric(&rrev.surface)?;
    Some(classify_quadric_intersection(&qa, &qb))
}

fn fit_uncertainty_band(left_box: Option<[[f64; 3]; 2]>, right_box: Option<[[f64; 3]; 2]>) -> f64 {
    let scale = match (left_box, right_box) {
        (Some(a), Some(b)) => [a[0], a[1], b[0], b[1]]
            .iter()
            .flat_map(|p| p.iter())
            .fold(1.0_f64, |acc, v| acc.max(v.abs())),
        _ => 1.0,
    };
    let box_pad = match (left_box, right_box) {
        (Some(a), Some(b)) => crate::boolean::incidence::exact_at(&[a[0], a[1], b[0], b[1]]),
        _ => 0.0,
    };
    (1.0e-8 * scale).max(box_pad).max(1.0e-11)
}

fn box_scale(left_box: Option<[[f64; 3]; 2]>, right_box: Option<[[f64; 3]; 2]>) -> f64 {
    match (left_box, right_box) {
        (Some(a), Some(b)) => {
            let mut span = 1.0_f64;
            for axis in 0..3 {
                let lo = a[0][axis].min(b[0][axis]);
                let hi = a[1][axis].max(b[1][axis]);
                span = span.max(hi - lo);
            }
            span
        }
        _ => 1.0,
    }
}

/// Fast O(1) f64 implicit residual `f(x)` for a quadric `RevSurface` (`None` for `Torus`).
/// Signed such that crossing 0 proves surface intersection.
fn rev_implicit_f64(rev: &RevSurface, point: [f64; 3]) -> Option<f64> {
    match rev.kind {
        RevKind::Sphere { center, radius } => {
            let d = sub(point, center);
            Some(dot(d, d) - radius * radius)
        }
        RevKind::Cylinder { radius } => {
            let d = sub(point, rev.origin);
            let axial = dot(d, rev.axis);
            let perp = sub(d, scale(rev.axis, axial));
            Some(dot(perp, perp) - radius * radius)
        }
        RevKind::Cone { slope, intercept } => {
            if !slope.is_finite() || !intercept.is_finite() {
                return None;
            }
            if slope == 0.0 {
                let d = sub(point, rev.origin);
                let axial = dot(d, rev.axis);
                let perp = sub(d, scale(rev.axis, axial));
                return Some(dot(perp, perp) - intercept * intercept);
            }
            let apex = add(rev.origin, scale(rev.axis, -intercept / slope));
            let d = sub(point, apex);
            let axial = dot(d, rev.axis);
            let perp = sub(d, scale(rev.axis, axial));
            Some(dot(perp, perp) - (slope * slope) * (axial * axial))
        }
        RevKind::Torus { .. } => None,
    }
}

fn straddles_zero_rev(rev_fn: &RevSurface, sample_face: &RevFace, tol: f64) -> bool {
    let mut has_pos = false;
    let mut has_neg = false;
    for u in [0.0, 0.5, 1.0] {
        for v in [0.0, 0.5, 1.0] {
            let pt = sample_face.eval(u, v);
            let Some(val) = rev_implicit_f64(rev_fn, pt) else {
                return false;
            };
            if val > tol {
                has_pos = true;
            } else if val < -tol {
                has_neg = true;
            }
            if has_pos && has_neg {
                return true;
            }
        }
    }
    false
}

#[inline]
fn iv_vec3_sub(a: [f64; 3], b: [f64; 3]) -> [CertifiedInterval; 3] {
    [
        CertifiedInterval::point(a[0]).sub(&CertifiedInterval::point(b[0])),
        CertifiedInterval::point(a[1]).sub(&CertifiedInterval::point(b[1])),
        CertifiedInterval::point(a[2]).sub(&CertifiedInterval::point(b[2])),
    ]
}

#[inline]
fn iv_vec3_dot(u: [CertifiedInterval; 3], v: [CertifiedInterval; 3]) -> CertifiedInterval {
    u[0].mul(&v[0]).add(&u[1].mul(&v[1])).add(&u[2].mul(&v[2]))
}

#[inline]
fn iv_vec3_cross(u: [CertifiedInterval; 3], v: [CertifiedInterval; 3]) -> [CertifiedInterval; 3] {
    [
        u[1].mul(&v[2]).sub(&u[2].mul(&v[1])),
        u[2].mul(&v[0]).sub(&u[0].mul(&v[2])),
        u[0].mul(&v[1]).sub(&u[1].mul(&v[0])),
    ]
}

#[inline]
fn iv_vec3_norm(v: [CertifiedInterval; 3]) -> Option<CertifiedInterval> {
    let sq = iv_vec3_dot(v, v);
    let clamped = CertifiedInterval {
        lo: sq.lo.max(0.0),
        hi: sq.hi.max(0.0),
    };
    clamped.sqrt()
}

/// Fast O(1) `CertifiedInterval` + `f64` Stage-1 gate:
/// Returns `Some(q_hint)` ONLY when the two surfaces could plausibly be provably
/// disjoint across `±fit_uncertainty_band` (where `q_hint` is an optional `D4`
/// pencil proposal for `Empty`), and returns `None` immediately in O(1) when
/// they cross, coincide, or lie within `0.5 * tol` of tangency.
fn could_be_provably_disjoint_f64(
    left: &RevFace,
    right: &RevFace,
    left_box: Option<[[f64; 3]; 2]>,
    right_box: Option<[[f64; 3]; 2]>,
) -> Option<Option<f64>> {
    let span = box_scale(left_box, right_box);
    let tol = fit_uncertainty_band(left_box, right_box);
    let half_tol = 0.5 * tol;
    match (left.surface.kind, right.surface.kind) {
        (RevKind::Cylinder { radius: r1 }, RevKind::Cylinder { radius: r2 }) => {
            let a1_iv = [
                CertifiedInterval::point(left.surface.axis[0]),
                CertifiedInterval::point(left.surface.axis[1]),
                CertifiedInterval::point(left.surface.axis[2]),
            ];
            let a2_iv = [
                CertifiedInterval::point(right.surface.axis[0]),
                CertifiedInterval::point(right.surface.axis[1]),
                CertifiedInterval::point(right.surface.axis[2]),
            ];
            let c_iv = iv_vec3_cross(a1_iv, a2_iv);
            let c_len_iv = iv_vec3_norm(c_iv)?;
            let parallel_thresh = 2.0 * tol / span.max(1.0);
            let diff_iv = iv_vec3_sub(right.surface.origin, left.surface.origin);
            let r_sum_hi = (r1 + r2 + half_tol).next_up();
            let r_diff_lo = ((r1 - r2).abs() - half_tol).next_down();

            if c_len_iv.lo > parallel_thresh {
                let c_unit = [
                    c_iv[0].div(&c_len_iv)?,
                    c_iv[1].div(&c_len_iv)?,
                    c_iv[2].div(&c_len_iv)?,
                ];
                let d_axes_raw = iv_vec3_dot(diff_iv, c_unit);
                let d_axes_lo = if d_axes_raw.lo >= 0.0 {
                    d_axes_raw.lo
                } else if d_axes_raw.hi <= 0.0 {
                    -d_axes_raw.hi
                } else {
                    0.0
                };
                let d_axes_hi = d_axes_raw.lo.abs().max(d_axes_raw.hi.abs());
                let _ = d_axes_lo;
                if d_axes_hi > r_sum_hi {
                    Some(Some(-r2 / r1))
                } else {
                    None
                }
            } else {
                let axial = iv_vec3_dot(diff_iv, a1_iv);
                let perp = [
                    diff_iv[0].sub(&a1_iv[0].mul(&axial)),
                    diff_iv[1].sub(&a1_iv[1].mul(&axial)),
                    diff_iv[2].sub(&a1_iv[2].mul(&axial)),
                ];
                let d_perp_iv = iv_vec3_norm(perp)?;
                if d_perp_iv.hi > r_sum_hi {
                    Some(Some(-r2 / r1))
                } else if d_perp_iv.lo < r_diff_lo {
                    let c = cross(left.surface.axis, right.surface.axis);
                    if c[0] == 0.0 && c[1] == 0.0 && c[2] == 0.0 {
                        Some(None)
                    } else {
                        // Near-parallel tilted infinite cylinders cross at z ~ |r1-r2|/c_len.
                        None
                    }
                } else {
                    None
                }
            }
        }
        (
            RevKind::Sphere {
                center: c1,
                radius: r1,
            },
            RevKind::Sphere {
                center: c2,
                radius: r2,
            },
        ) => {
            let d = norm(sub(c2, c1));
            if d > r1 + r2 + half_tol {
                Some(Some(-r2 / r1))
            } else if d < (r1 - r2).abs() - half_tol {
                Some(Some(r2 / r1))
            } else {
                None
            }
        }
        (
            RevKind::Sphere {
                center: cs,
                radius: rs,
            },
            RevKind::Cylinder { radius: rc },
        ) => {
            let diff = sub(cs, right.surface.origin);
            let axial = dot(diff, right.surface.axis);
            let d_axis = norm(sub(diff, scale(right.surface.axis, axial)));
            if d_axis > rc + rs + half_tol {
                Some(Some(-rs / rc))
            } else if d_axis < rc - rs - half_tol {
                Some(Some(rs / rc))
            } else {
                None
            }
        }
        (
            RevKind::Cylinder { radius: rc },
            RevKind::Sphere {
                center: cs,
                radius: rs,
            },
        ) => {
            let diff = sub(cs, left.surface.origin);
            let axial = dot(diff, left.surface.axis);
            let d_axis = norm(sub(diff, scale(left.surface.axis, axial)));
            if d_axis > rc + rs + half_tol {
                Some(Some(-rc / rs))
            } else if d_axis < rc - rs - half_tol {
                Some(Some(rc / rs))
            } else {
                None
            }
        }
        (RevKind::Torus { .. }, _) | (_, RevKind::Torus { .. }) => None,
        _ => {
            let straddle_tol = 1.0e-4 * span * span;
            if straddles_zero_rev(&left.surface, right, straddle_tol)
                || straddles_zero_rev(&right.surface, left, straddle_tol)
            {
                None
            } else {
                Some(None)
            }
        }
    }
}

/// Fast Stage-1 `f64` filter for plane-vs-quadric pairs: returns `true` only when
/// the pair could plausibly be provably disjoint beyond `±0.5 * fit_uncertainty_band`.
fn could_plane_quadric_be_disjoint_f64(
    patch: &PlanarPatch,
    normal: [f64; 3],
    offset: f64,
    rev: &RevFace,
    left_box: Option<[[f64; 3]; 2]>,
    right_box: Option<[[f64; 3]; 2]>,
) -> bool {
    let span = box_scale(left_box, right_box);
    let tol = fit_uncertainty_band(left_box, right_box);
    let half_tol = 0.5 * tol;
    match rev.surface.kind {
        RevKind::Sphere { center, radius } => {
            (dot(normal, center) - offset).abs() > radius + half_tol
        }
        RevKind::Cylinder { radius } => {
            dot(normal, rev.surface.axis).abs() * span.max(1.0) <= 2.0 * tol
                && (dot(normal, rev.surface.origin) - offset).abs() > radius + half_tol
        }
        RevKind::Torus { .. } => false,
        RevKind::Cone { .. } => {
            let margin = 1.0e-4 * span;
            let mut has_pos = false;
            let mut has_neg = false;
            for u in [0.0, 0.5, 1.0] {
                for v in [0.0, 0.5, 1.0] {
                    let s = dot(normal, rev.eval(u, v)) - offset;
                    if s > margin {
                        has_pos = true;
                    } else if s < -margin {
                        has_neg = true;
                    }
                    if has_pos && has_neg {
                        return false;
                    }
                }
            }
            let qtol = 1.0e-4 * span * span;
            let corners: &[[f64; 3]] = if patch.quad {
                &[patch.p0, patch.p1, patch.p2, patch.p3]
            } else {
                &[patch.p0, patch.p1, patch.p2]
            };
            let mut q_pos = false;
            let mut q_neg = false;
            for &pt in corners {
                let Some(val) = rev_implicit_f64(&rev.surface, pt) else {
                    return true;
                };
                if val > qtol {
                    q_pos = true;
                } else if val < -qtol {
                    q_neg = true;
                }
                if q_pos && q_neg {
                    return false;
                }
            }
            true
        }
    }
}

fn perturb_rev_surface(rev: &RevSurface, delta: f64) -> Option<RevSurface> {
    let kind = match rev.kind {
        RevKind::Cylinder { radius } => {
            let r = radius + delta;
            if !(r.is_finite() && r > 0.0) {
                return None;
            }
            RevKind::Cylinder { radius: r }
        }
        RevKind::Sphere { center, radius } => {
            let r = radius + delta;
            if !(r.is_finite() && r > 0.0) {
                return None;
            }
            RevKind::Sphere { center, radius: r }
        }
        RevKind::Cone { slope, intercept } => {
            let shifted = intercept + delta * (1.0 + slope.abs());
            if !shifted.is_finite() {
                return None;
            }
            RevKind::Cone {
                slope,
                intercept: shifted,
            }
        }
        RevKind::Torus { .. } => return None,
    };
    Some(RevSurface { kind, ..*rev })
}

/// Checks via exact rational TWM that two quadric surfaces remain disjoint across
/// `±fit_uncertainty_band` (so `SinglePoint` or `1e-12` near-tangencies are never
/// silently refuted under `far_rot` fit rounding).
fn quadric_pair_provably_disjoint(
    left: &RevSurface,
    right: &RevSurface,
    q_hint: Option<f64>,
    left_box: Option<[[f64; 3]; 2]>,
    right_box: Option<[[f64; 3]; 2]>,
) -> bool {
    let (Some(qa), Some(qb)) = (rev_surface_to_quadric(left), rev_surface_to_quadric(right)) else {
        return false;
    };
    if !is_quadric_pair_disjoint_with_hint(&qa, &qb, q_hint) {
        return false;
    }
    let tol = fit_uncertainty_band(left_box, right_box);
    for (da, db) in [(tol, tol), (-tol, tol), (tol, -tol)] {
        let Some(la) = perturb_rev_surface(left, da) else {
            return false;
        };
        let Some(rb) = perturb_rev_surface(right, db) else {
            return false;
        };
        let (Some(qa_p), Some(qb_p)) = (rev_surface_to_quadric(&la), rev_surface_to_quadric(&rb))
        else {
            return false;
        };
        if !is_quadric_pair_disjoint_with_hint(&qa_p, &qb_p, q_hint) {
            return false;
        }
    }
    true
}

/// Checks via exact rational plane-conic inertia that a plane and quadric remain
/// disjoint across `±fit_uncertainty_band` (guarding `SinglePoint` / near-tangencies).
fn plane_quadric_provably_disjoint(
    normal: [f64; 3],
    offset: f64,
    rev: &RevSurface,
    left_box: Option<[[f64; 3]; 2]>,
    right_box: Option<[[f64; 3]; 2]>,
) -> bool {
    let Some(q) = rev_surface_to_quadric(rev) else {
        return false;
    };
    if classify_plane_quadric([normal[0], normal[1], normal[2], -offset], &q)
        != Some(PlaneQuadricRelation::Empty)
    {
        return false;
    }
    let tol = fit_uncertainty_band(left_box, right_box);
    let Some(rev_inflated) = perturb_rev_surface(rev, tol) else {
        return false;
    };
    let Some(q_inflated) = rev_surface_to_quadric(&rev_inflated) else {
        return false;
    };
    for d_off in [-tol, tol] {
        if classify_plane_quadric(
            [normal[0], normal[1], normal[2], -(offset + d_off)],
            &q_inflated,
        ) != Some(PlaneQuadricRelation::Empty)
        {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy, Debug)]
struct RevFace {
    surface: RevSurface,
    level0: f64,
    level1: f64,
    theta0: f64,
    theta1: f64,
}

impl RevFace {
    fn from_face(
        surface: RevSurface,
        boundary: &LeafBoundary,
        face: &super::LeafFace,
    ) -> Result<Self, Cause> {
        let mut levels = Vec::new();
        let mut thetas = Vec::new();
        for &index in face.loop_() {
            let point = *boundary
                .vertices()
                .get(index)
                .ok_or_else(|| non_finite("a face loop names an out-of-range vertex"))?;
            levels.push(surface.level_of(point));
            if let Some(theta) = surface.theta_of(point) {
                thetas.push(theta);
            }
        }
        if levels.is_empty() || thetas.len() < 2 {
            return Err(unsupported("a revolved face has no angular span"));
        }
        let level_reference = levels[0];
        let mut level_min = f64::INFINITY;
        let mut level_max = f64::NEG_INFINITY;
        for &level in &levels {
            let level = surface.unwrap_level(level_reference, level);
            level_min = level_min.min(level);
            level_max = level_max.max(level);
        }
        // Sequentially unwrap azimuths around the face loop so revolved faces
        // spanning > pi radians do not fold back across the +/-pi cut.
        let mut cur_theta = thetas[0];
        let mut theta_min = cur_theta;
        let mut theta_max = cur_theta;
        for &theta in &thetas[1..] {
            cur_theta += wrap_angle(theta - cur_theta);
            theta_min = theta_min.min(cur_theta);
            theta_max = theta_max.max(cur_theta);
        }
        if !level_min.is_finite()
            || !level_max.is_finite()
            || !theta_min.is_finite()
            || !theta_max.is_finite()
        {
            return Err(non_finite("a revolved face parameter is not finite"));
        }
        if (theta_max - theta_min).abs() <= 1.0e-15 {
            return Err(unsupported("a revolved face has no angular span"));
        }
        Ok(Self {
            surface,
            level0: level_min,
            level1: level_max,
            theta0: theta_min,
            theta1: theta_max,
        })
    }

    fn eval(&self, u: f64, v: f64) -> [f64; 3] {
        let level = self.level0 + u * (self.level1 - self.level0);
        let theta = self.theta0 + v * (self.theta1 - self.theta0);
        self.surface.point_and_derivatives(level, theta).0
    }

    fn jet(&self, u: f64, v: f64) -> ([f64; 3], [f64; 3], [f64; 3]) {
        let delta_level = self.level1 - self.level0;
        let delta_theta = self.theta1 - self.theta0;
        let level = self.level0 + u * delta_level;
        let theta = self.theta0 + v * delta_theta;
        let (point, d_level, d_theta) = self.surface.point_and_derivatives(level, theta);
        (
            point,
            scale(d_level, delta_level),
            scale(d_theta, delta_theta),
        )
    }
}

#[derive(Clone, Copy, Debug)]
enum FaceChart {
    Planar(PlanarPatch),
    Revolved(RevFace),
}

impl FaceChart {
    fn eval(&self, u: f64, v: f64) -> [f64; 3] {
        match self {
            FaceChart::Planar(patch) => patch.eval(u, v),
            FaceChart::Revolved(face) => face.eval(u, v),
        }
    }

    fn jet(&self, u: f64, v: f64) -> ([f64; 3], [f64; 3], [f64; 3]) {
        match self {
            FaceChart::Planar(patch) => patch.jet(u, v),
            FaceChart::Revolved(face) => face.jet(u, v),
        }
    }

    fn planar(&self) -> Option<PlanarPatch> {
        match self {
            FaceChart::Planar(patch) => Some(*patch),
            FaceChart::Revolved(_) => None,
        }
    }

    fn enclose(&self, domain: [FaceParam; 2]) -> [[f64; 3]; 2] {
        let u0 = domain[0][0].min(domain[1][0]);
        let u1 = domain[0][0].max(domain[1][0]);
        let v0 = domain[0][1].min(domain[1][1]);
        let v1 = domain[0][1].max(domain[1][1]);
        match self {
            FaceChart::Planar(patch) => {
                let mut lo = [f64::INFINITY; 3];
                let mut hi = [f64::NEG_INFINITY; 3];
                for &u in &[u0, u1] {
                    for &v in &[v0, v1] {
                        let point = patch.eval(u, v);
                        for axis in 0..3 {
                            lo[axis] = lo[axis].min(point[axis]);
                            hi[axis] = hi[axis].max(point[axis]);
                        }
                    }
                }
                [lo, hi]
            }
            FaceChart::Revolved(face) => {
                let level_a = face.level0 + u0 * (face.level1 - face.level0);
                let level_b = face.level0 + u1 * (face.level1 - face.level0);
                let theta_a = face.theta0 + v0 * (face.theta1 - face.theta0);
                let theta_b = face.theta0 + v1 * (face.theta1 - face.theta0);
                face.surface.enclose(
                    Interval::new(level_a.min(level_b), level_a.max(level_b)),
                    Interval::new(theta_a.min(theta_b), theta_a.max(theta_b)),
                )
            }
        }
    }
}

fn face_chart(leaf: &LeafSolid, face: FaceRef) -> Result<FaceChart, Cause> {
    let boundary = leaf.boundary();
    let index = face.face() as usize;
    let leaf_face = boundary
        .faces()
        .get(index)
        .ok_or_else(|| unsupported("the face index is out of range"))?;
    match analyse_leaf(boundary) {
        Ok(LeafModel::Planar) => PlanarPatch::from_face(boundary, leaf_face).map(FaceChart::Planar),
        Ok(LeafModel::Revolution(surface)) => {
            let curved = leaf_face
                .carriers()
                .iter()
                .any(|carrier| matches!(carrier, CarrierClass::Circle | CarrierClass::Conic));
            if curved {
                let mut min_level = f64::INFINITY;
                let mut max_level = f64::NEG_INFINITY;
                for &vertex in leaf_face.loop_() {
                    if let Some(point) = boundary.vertices().get(vertex) {
                        let level = surface.level_of(*point);
                        min_level = min_level.min(level);
                        max_level = max_level.max(level);
                    }
                }
                let span = (max_level - min_level).abs();
                let tolerance = 1.0e-9 * (1.0 + max_level.abs().max(min_level.abs()));
                if span > tolerance {
                    RevFace::from_face(surface, boundary, leaf_face).map(FaceChart::Revolved)
                } else {
                    PlanarPatch::from_face(boundary, leaf_face).map(FaceChart::Planar)
                }
            } else {
                PlanarPatch::from_face(boundary, leaf_face).map(FaceChart::Planar)
            }
        }
        Ok(LeafModel::Profiled(frame)) => {
            let curved = leaf_face
                .carriers()
                .iter()
                .any(|carrier| matches!(carrier, CarrierClass::Circle | CarrierClass::Conic));
            if !curved {
                return PlanarPatch::from_face(boundary, leaf_face).map(FaceChart::Planar);
            }
            let mut profile: Vec<(f64, f64)> = Vec::with_capacity(leaf_face.loop_().len());
            for &vertex in leaf_face.loop_() {
                let point = boundary
                    .vertices()
                    .get(vertex)
                    .ok_or_else(|| unsupported("a face vertex is out of range"))?;
                profile.push(frame.profile_point(*point));
            }
            let (min_t, max_t) = profile
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (_, t)| {
                    (lo.min(*t), hi.max(*t))
                });
            let tolerance = 1.0e-9 * (1.0 + max_t.abs().max(min_t.abs()));
            // A ring face (one profile station) is a flat annulus or disc.
            if max_t - min_t <= tolerance {
                return PlanarPatch::from_face(boundary, leaf_face).map(FaceChart::Planar);
            }
            let kind =
                fit_revolution_kind(&profile, frame.origin, frame.axis)?.ok_or_else(|| {
                    unsupported("the face's revolution profile is not an analytic family")
                })?;
            crate::boolean::witness::event("carrier", "revolution_face_fitted"); // @witness(carrier.revolution_face_fitted)
            RevFace::from_face(frame.with_kind(kind), boundary, leaf_face).map(FaceChart::Revolved)
        }
        // RZ-68: the whole-leaf model genuinely needs the whole leaf for pair
        // inversion and revolution analysis, but a pure-Line face's OWN
        // representation can still be served face-locally. A certified planar
        // quad uses the landed PlanarPatch quad branch; a non-quad without an
        // authored net keeps the RZ-49 typed non-quad refusal.
        Err(whole_leaf) => {
            if !boundary
                .vertices()
                .iter()
                .all(|vertex| vertex.iter().all(|value| value.is_finite()))
            {
                return Err(whole_leaf);
            }
            if !leaf_face
                .carriers()
                .iter()
                .all(|carrier| *carrier == CarrierClass::Line)
            {
                return Err(whole_leaf);
            }
            if leaf_face.loop_().len() != 4 {
                return Err(unsupported(
                    "the seam carries no control net for a non-quad face",
                ));
            }
            if !certified_planar_quad(boundary, leaf_face) {
                return Err(unsupported(
                    "the analytic carrier serves only a certified planar all-Line quad face-locally",
                ));
            }
            PlanarPatch::from_face(boundary, leaf_face).map(FaceChart::Planar)
        }
    }
}

/// RZ-68: certify that one all-Line quad face is planar from its own loop
/// vertices. The fourth corner must lie in the plane of the first three within
/// a relative `1e-9` of the coordinate scale, and the first three must not be
/// collinear (otherwise the face has no plane and no chart).
fn certified_planar_quad(boundary: &LeafBoundary, face: &super::LeafFace) -> bool {
    let loop_ = face.loop_();
    if loop_.len() != 4 {
        return false;
    }
    let mut points = [[0.0; 3]; 4];
    for (slot, &index) in loop_.iter().enumerate() {
        let Some(point) = boundary.vertices().get(index) else {
            return false;
        };
        points[slot] = *point;
    }
    let normal = cross(sub(points[1], points[0]), sub(points[2], points[0]));
    let magnitude = norm(normal);
    if !(magnitude > 1.0e-15) {
        return false;
    }
    let deviation = dot(normal, sub(points[3], points[0])).abs() / magnitude;
    let scale = points
        .iter()
        .flat_map(|point| point.iter())
        .fold(1.0_f64, |acc, value| acc.max(value.abs()));
    deviation <= 1.0e-9 * scale
}

/// The polygon of one authored face, in loop order.
fn face_polygon(leaf: &LeafSolid, face: FaceRef) -> Option<Vec<[f64; 3]>> {
    let boundary = leaf.boundary();
    let authored = boundary.faces().get(face.face() as usize)?;
    authored
        .loop_()
        .iter()
        .map(|&index| boundary.vertices().get(index).copied())
        .collect()
}

/// The Newell plane of a polygon: its unit normal and offset.
fn polygon_plane(polygon: &[[f64; 3]]) -> Option<([f64; 3], f64)> {
    let mut normal = [0.0; 3];
    for (index, &a) in polygon.iter().enumerate() {
        let b = polygon[(index + 1) % polygon.len()];
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let normal = normalize(normal)?;
    Some((normal, dot(normal, *polygon.first()?)))
}

/// The parameter intervals of the line `point + t * direction` (lying in the
/// polygon's plane) inside the polygon, by the even-odd rule in the plane's
/// dominant projection.
fn line_in_polygon(
    polygon: &[[f64; 3]],
    normal: [f64; 3],
    point: [f64; 3],
    direction: [f64; 3],
) -> Vec<(f64, f64)> {
    let mut drop = 0usize;
    for axis in 1..3 {
        if normal[axis].abs() > normal[drop].abs() {
            drop = axis;
        }
    }
    let (i, j) = ((drop + 1) % 3, (drop + 2) % 3);
    let (px, py, dx, dy) = (point[i], point[j], direction[i], direction[j]);
    let mut hits: Vec<f64> = Vec::new();
    for (index, &a) in polygon.iter().enumerate() {
        let b = polygon[(index + 1) % polygon.len()];
        let (ex, ey) = (b[i] - a[i], b[j] - a[j]);
        let denominator = dx * ey - dy * ex;
        if denominator == 0.0 {
            continue;
        }
        // Solve point + t d = a + s e.
        let (wx, wy) = (a[i] - px, a[j] - py);
        let t = (wx * ey - wy * ex) / denominator;
        let s = (wx * dy - wy * dx) / denominator;
        // Half-open edge rule so a vertex hit counts once.
        if (0.0..1.0).contains(&s) {
            hits.push(t);
        }
    }
    hits.sort_by(f64::total_cmp);
    if hits.len() % 2 == 1 {
        // A grazing vertex hit: answer the whole hull of the hits, so the
        // caller never proves a miss from an ambiguous count.
        return match (hits.first(), hits.last()) {
            (Some(&lo), Some(&hi)) => vec![(lo, hi)],
            _ => Vec::new(),
        };
    }
    hits.chunks(2)
        .filter(|pair| pair.len() == 2)
        .map(|pair| (pair[0], pair[1]))
        .collect()
}

/// The parameter spans of `point + t direction` (unit `direction`) along
/// which an edge of `polygon` lies within `band` of the line: a polygon
/// beside the line closer than the band touches it.
fn line_near_polygon(
    polygon: &[[f64; 3]],
    point: [f64; 3],
    direction: [f64; 3],
    band: f64,
) -> Vec<(f64, f64)> {
    let along = |p: [f64; 3]| dot(sub(p, point), direction);
    let off = |p: [f64; 3]| {
        let w = sub(p, point);
        norm(sub(w, scale(direction, dot(w, direction))))
    };
    let mut spans = Vec::new();
    for (index, &a) in polygon.iter().enumerate() {
        let b = polygon[(index + 1) % polygon.len()];
        let mut near: Vec<f64> = [a, b]
            .into_iter()
            .filter(|&p| off(p) <= band)
            .map(along)
            .collect();
        // Also check the closest point on the interior of segment a -> b to
        // the intersection line so edges crossing within `band` between their
        // endpoints are never missed.
        let e = sub(b, a);
        let e_perp = sub(e, scale(direction, dot(e, direction)));
        let e_perp2 = dot(e_perp, e_perp);
        if e_perp2 > 1.0e-30 {
            let wa = sub(a, point);
            let wa_perp = sub(wa, scale(direction, dot(wa, direction)));
            let s = (-dot(wa_perp, e_perp) / e_perp2).clamp(0.0, 1.0);
            let q = [a[0] + s * e[0], a[1] + s * e[1], a[2] + s * e[2]];
            if off(q) <= band {
                near.push(along(q));
            }
        }
        if let (Some(lo), Some(hi)) = (
            near.iter().copied().reduce(f64::min),
            near.iter().copied().reduce(f64::max),
        ) {
            spans.push((lo, hi));
        }
    }
    spans
}

/// Whether two planar faces are proven apart: the line where their planes
/// meet passes through each polygon only on parameter intervals that are
/// separated by more than a relative 1e-9 of the faces' size (or misses a
/// polygon altogether). A world-axis box test is loose for tilted faces;
/// this is the exact polygon test. Any degenerate case answers `false`
/// (not proven), so the caller keeps its landed path.
fn planar_faces_miss(
    left_leaf: &LeafSolid,
    left: FaceRef,
    right_leaf: &LeafSolid,
    right: FaceRef,
) -> bool {
    let (Some(a), Some(b)) = (
        face_polygon(left_leaf, left),
        face_polygon(right_leaf, right),
    ) else {
        return false;
    };
    if a.len() < 3 || b.len() < 3 {
        return false;
    }
    let (Some((na, oa)), Some((nb, ob))) = (polygon_plane(&a), polygon_plane(&b)) else {
        return false;
    };
    // Every vertex must lie on its polygon's plane, or the face is not flat.
    let size = a
        .iter()
        .chain(b.iter())
        .map(|p| norm(sub(*p, a[0])))
        .fold(0.0, f64::max)
        .max(1.0);
    let flat = |polygon: &[[f64; 3]], normal: [f64; 3], offset: f64| {
        polygon
            .iter()
            .all(|p| (dot(normal, *p) - offset).abs() <= 1.0e-9 * size)
    };
    if !flat(&a, na, oa) || !flat(&b, nb, ob) {
        return false;
    }
    let direction = cross(na, nb);
    let length = norm(direction);
    if length <= 1.0e-9 {
        return false;
    }
    let direction = scale(direction, 1.0 / length);
    let point = scale(
        cross(sub(scale(nb, oa), scale(na, ob)), cross(na, nb)),
        1.0 / (length * length),
    );
    let band = crate::boolean::incidence::exact_at(&[a.as_slice(), b.as_slice()].concat());
    let spans = |polygon: &[[f64; 3]], normal: [f64; 3]| {
        let mut out = line_in_polygon(polygon, normal, point, direction);
        // Always union near-edge grazing spans so non-convex (e.g. L-shaped)
        // faces that cross the line in one span and run collinearly along
        // another never drop the collinear span.
        out.extend(line_near_polygon(polygon, point, direction, band));
        out
    };
    let left_spans = spans(&a, na);
    let right_spans = spans(&b, nb);
    let margin = 1.0e-9 * size;
    !left_spans.iter().any(|&(l0, l1)| {
        right_spans
            .iter()
            .any(|&(r0, r1)| l0.max(r0) <= l1.min(r1) + margin)
    })
}

fn planar_pair_chart(
    left: PlanarPatch,
    right: PlanarPatch,
    left_box: [[f64; 3]; 2],
    right_box: [[f64; 3]; 2],
) -> Result<Option<RegularChart>, Cause> {
    let Some((left_normal, left_offset)) = left.plane() else {
        return Ok(None);
    };
    let Some((right_normal, right_offset)) = right.plane() else {
        return Ok(None);
    };
    let direction = cross(left_normal, right_normal);
    let length = norm(direction);
    if length <= 1.0e-12 {
        return Ok(None);
    }
    let direction = scale(direction, 1.0 / length);
    let mut projection = 0usize;
    for axis in 1..3 {
        if direction[axis].abs() > direction[projection].abs() {
            projection = axis;
        }
    }
    let other = [(projection + 1) % 3, (projection + 2) % 3];
    let determinant = left_normal[other[0]] * right_normal[other[1]]
        - left_normal[other[1]] * right_normal[other[0]];
    if determinant.abs() <= 1.0e-12 {
        return Ok(None);
    }

    let numerator = cross(
        sub(
            scale(right_normal, left_offset),
            scale(left_normal, right_offset),
        ),
        cross(left_normal, right_normal),
    );
    let point = scale(numerator, 1.0 / (length * length));

    // A face lying in a coordinate plane has a zero-thickness box on that
    // axis; the line's coordinate there equals the box value only up to
    // rounding, so the overlap box is widened by a relative 1e-9 of the
    // coordinate scale (exact separation is decided by `planar_faces_miss`).
    let mut lo = [0.0; 3];
    let mut hi = [0.0; 3];
    for axis in 0..3 {
        let magnitude = left_box[0][axis]
            .abs()
            .max(left_box[1][axis].abs())
            .max(right_box[0][axis].abs())
            .max(right_box[1][axis].abs())
            .max(1.0);
        let slack = 1.0e-9 * magnitude;
        lo[axis] = left_box[0][axis].max(right_box[0][axis]) - slack;
        hi[axis] = left_box[1][axis].min(right_box[1][axis]) + slack;
        if lo[axis] > hi[axis] {
            return Ok(None);
        }
    }
    let mut t_min = f64::NEG_INFINITY;
    let mut t_max = f64::INFINITY;
    for axis in 0..3 {
        if direction[axis].abs() <= 1.0e-15 {
            if point[axis] < lo[axis] || point[axis] > hi[axis] {
                return Ok(None);
            }
        } else {
            let a = (lo[axis] - point[axis]) / direction[axis];
            let b = (hi[axis] - point[axis]) / direction[axis];
            t_min = t_min.max(a.min(b));
            t_max = t_max.min(a.max(b));
        }
    }
    if t_min > t_max || !t_min.is_finite() || !t_max.is_finite() {
        return Ok(None);
    }
    let center = add(point, scale(direction, 0.5 * (t_min + t_max)));
    let radius = [
        (hi[0] - lo[0]).max(1.0e-6),
        (hi[1] - lo[1]).max(1.0e-6),
        (hi[2] - lo[2]).max(1.0e-6),
    ];
    let Some(witness) = super::UniquenessWitness::certified(center, radius, 0.0) else {
        // @allow(R2-certificate-literal): two planes give an affine line–line system, so the closed-form solve and the constant determinant are exact; contraction 0 is the exact contraction, not a sampled guess
        return Ok(None);
    };
    Ok(RegularChart::from_parts(
        projection as u8,
        (determinant, determinant),
        witness,
        Vec::new(),
    ))
}

#[derive(Clone, Copy, Debug)]
struct Interval {
    lo: f64,
    hi: f64,
}

impl Interval {
    fn new(a: f64, b: f64) -> Self {
        Self {
            lo: a.min(b),
            hi: a.max(b),
        }
    }
}

fn constant_interval(value: f64) -> Interval {
    Interval {
        lo: value,
        hi: value,
    }
}

fn add_interval(left: Interval, right: Interval) -> Interval {
    Interval {
        lo: left.lo + right.lo,
        hi: left.hi + right.hi,
    }
}

fn scale_interval(value: Interval, factor: f64) -> Interval {
    if factor >= 0.0 {
        Interval {
            lo: value.lo * factor,
            hi: value.hi * factor,
        }
    } else {
        Interval {
            lo: value.hi * factor,
            hi: value.lo * factor,
        }
    }
}

fn mul_interval(left: Interval, right: Interval) -> Interval {
    let values = [
        left.lo * right.lo,
        left.lo * right.hi,
        left.hi * right.lo,
        left.hi * right.hi,
    ];
    let mut lo = values[0];
    let mut hi = values[0];
    for value in values.iter().skip(1) {
        lo = lo.min(*value);
        hi = hi.max(*value);
    }
    Interval { lo, hi }
}

fn sin_interval(value: Interval) -> Interval {
    trig_interval(value, FRAC_PI_2, 3.0 * FRAC_PI_2)
}

fn cos_interval(value: Interval) -> Interval {
    trig_interval(value, 0.0, PI)
}

fn trig_interval(value: Interval, maximum: f64, minimum: f64) -> Interval {
    let two_pi = 2.0 * PI;
    if !value.lo.is_finite() || !value.hi.is_finite() {
        return Interval { lo: -1.0, hi: 1.0 };
    }
    let lo = value.lo.min(value.hi);
    let hi = value.lo.max(value.hi);
    if hi - lo >= two_pi {
        return Interval { lo: -1.0, hi: 1.0 };
    }
    let function = if maximum == FRAC_PI_2 {
        f64::sin
    } else {
        f64::cos
    };
    let mut values = vec![function(lo), function(hi)];
    let maximum_k = ((lo - maximum) / two_pi).ceil();
    let maximum_angle = maximum + maximum_k * two_pi;
    if maximum_angle <= hi {
        values.push(1.0);
    }
    let minimum_k = ((lo - minimum) / two_pi).ceil();
    let minimum_angle = minimum + minimum_k * two_pi;
    if minimum_angle <= hi {
        values.push(-1.0);
    }
    let mut lo_value = values[0];
    let mut hi_value = values[0];
    for value in values.iter().skip(1) {
        lo_value = lo_value.min(*value);
        hi_value = hi_value.max(*value);
    }
    Interval {
        lo: lo_value.max(-1.0),
        hi: hi_value.min(1.0),
    }
}

fn wrap_angle(value: f64) -> f64 {
    let two_pi = 2.0 * PI;
    let mut wrapped = value % two_pi;
    if wrapped <= -PI {
        wrapped += two_pi;
    } else if wrapped > PI {
        wrapped -= two_pi;
    }
    wrapped
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f64; 3], factor: f64) -> [f64; 3] {
    [a[0] * factor, a[1] * factor, a[2] * factor]
}

fn neg(a: [f64; 3]) -> [f64; 3] {
    [-a[0], -a[1], -a[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

fn normalize(a: [f64; 3]) -> Option<[f64; 3]> {
    let length = norm(a);
    if length.is_finite() && length > 1.0e-15 {
        Some(scale(a, 1.0 / length))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use truck_certified::quadric_classifier::{
        ParallelCircleRelation, QsicMorphology, SingularPencilKind,
    };
    use truck_epistemics::realize::CauseInfo;

    use super::*;

    fn box_boundary(center: [f64; 3], a: f64, b: f64, c: f64) -> LeafBoundary {
        let vertex = |x: f64, y: f64, z: f64| [center[0] + x, center[1] + y, center[2] + z];
        let vertices = vec![
            vertex(-a, -b, -c),
            vertex(a, -b, -c),
            vertex(a, b, -c),
            vertex(-a, b, -c),
            vertex(-a, -b, c),
            vertex(a, -b, c),
            vertex(a, b, c),
            vertex(-a, b, c),
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [3, 7, 6, 2],
            [0, 4, 7, 3],
            [1, 2, 6, 5],
        ];
        let faces = quads
            .iter()
            .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
            .collect();
        LeafBoundary::from_parts(vertices, faces).expect("a box boundary is closed and oriented")
    }

    fn tetra_boundary() -> LeafBoundary {
        LeafBoundary::from_parts(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            vec![
                (vec![0, 2, 1], vec![CarrierClass::Line; 3]),
                (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
                (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
                (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
            ],
        )
        .expect("a tetrahedron boundary is closed and oriented")
    }

    #[test]
    fn box_faces_are_exact_planar_carriers() {
        let leaf = LeafSolid::from_boundary(1, box_boundary([0.0; 3], 1.0, 2.0, 3.0));
        let carrier = AnalyticCarrier;
        let face = FaceRef::new(0, 0);
        let point = carrier
            .eval(&leaf, face, [0.5, 0.5])
            .expect("a box face evaluates");
        assert!((point[0]).abs() < 1.0e-12);
        assert!((point[1]).abs() < 1.0e-12);
        assert!((point[2] + 3.0).abs() < 1.0e-12);

        let jet = carrier
            .jet(&leaf, face, [0.5, 0.5])
            .expect("a box face has a jet");
        assert_eq!(jet.point(), point);
        assert!(jet
            .du()
            .iter()
            .chain(jet.dv().iter())
            .all(|value| value.is_finite()));

        let [lo, hi] = carrier
            .enclose(&leaf, face, [[0.0, 0.0], [1.0, 1.0]])
            .expect("a box face encloses");
        for u in [0.0, 0.5, 1.0] {
            for v in [0.0, 0.5, 1.0] {
                let p = carrier
                    .eval(&leaf, face, [u, v])
                    .expect("a box face evaluates");
                for axis in 0..3 {
                    assert!(lo[axis] - 1.0e-9 <= p[axis]);
                    assert!(p[axis] <= hi[axis] + 1.0e-9);
                }
            }
        }
    }

    #[test]
    fn analytic_pair_through_the_dispatch_produces_a_real_trace_set() {
        let leaves = vec![
            LeafSolid::from_boundary(11, box_boundary([0.0; 3], 1.0, 1.0, 1.0)),
            LeafSolid::from_boundary(12, box_boundary([1.5, 0.0, 0.0], 1.0, 1.0, 1.0)),
        ];
        let carrier = super::super::carrier_for(CarrierClass::Line).expect("the analytic dispatch");
        assert_eq!(carrier.class(), CarrierFamily::Analytic);
        let contacts = super::super::nary_contact(&leaves).expect("analytic leaves reach R2");
        let mut charts = 0usize;
        for pair in contacts.pairs() {
            let incidence = FaceIncidencePair::new(pair.left(), pair.right());
            if let ClaimVerdict::Certified(found) =
                carrier.invert(&leaves, incidence, contacts.cover())
            {
                charts += found.len();
            }
        }
        assert!(charts > 0, "the analytic carrier certifies a real trace");
    }

    #[test]
    fn unrecognised_boundaries_still_refuse_with_the_link() {
        let leaves = vec![LeafSolid::from_boundary(5, tetra_boundary())];
        let carrier = AnalyticCarrier;
        let face = FaceRef::new(0, 0);
        let cause = carrier
            .eval(&leaves[0], face, [0.0, 0.0])
            .expect_err("a non-RZ-22a polyhedron is not an analytic leaf");
        assert_eq!(cause.backing(), Backing::NotBuilt);
        assert_eq!(cause.evidence().residual.as_deref(), Some(CARRIER_LINK));

        let pair = FaceIncidencePair::new(FaceRef::new(0, 0), FaceRef::new(0, 1));
        match carrier.invert(&leaves, pair, &IntersectionCover::default()) {
            ClaimVerdict::Uncertifiable(cause) => {
                assert_eq!(cause.backing(), Backing::NotBuilt);
                assert_eq!(cause.evidence().residual.as_deref(), Some(CARRIER_LINK));
            }
            _ => panic!("an unrecognised leaf is a typed NotBuilt refusal"),
        }
    }

    fn cylinder_boundary(center: [f64; 3], radius: f64, height: f64) -> LeafBoundary {
        let n = 8usize;
        let hz = 0.5 * height;
        let mut vertices = Vec::with_capacity(2 * n);
        for &z in &[center[2] - hz, center[2] + hz] {
            for i in 0..n {
                let ang = 2.0 * PI * (i as f64) / (n as f64);
                let (s, c) = ang.sin_cos();
                vertices.push([center[0] + radius * c, center[1] + radius * s, z]);
            }
        }
        let bot_loop: Vec<usize> = std::iter::once(0).chain((1..n).rev()).collect();
        let top_loop: Vec<usize> = (n..(2 * n)).collect();
        let mut faces = vec![
            (bot_loop, vec![CarrierClass::Circle; n]),
            (top_loop, vec![CarrierClass::Circle; n]),
        ];
        for i in 0..n {
            let next = (i + 1) % n;
            faces.push((
                vec![i, next, n + next, n + i],
                vec![
                    CarrierClass::Circle,
                    CarrierClass::Line,
                    CarrierClass::Circle,
                    CarrierClass::Line,
                ],
            ));
        }
        LeafBoundary::from_parts(vertices, faces).expect("valid cylinder boundary")
    }

    #[test]
    fn quadric_classifier_wiring_refutes_disjoint_and_preserves_near_tangent() {
        let c1 = LeafSolid::from_boundary(1, cylinder_boundary([0.0, 0.0, 0.0], 2.0, 4.0));
        // Disjoint parallel cylinder (d = 3.5 > 2.0 + 1.0), shifted along Z so face boxes overlap in Z
        // and we place it inside a common AABB by testing lateral face pair (face 2).
        let c_disj = LeafSolid::from_boundary(2, cylinder_boundary([3.5, 0.0, 0.0], 1.0, 4.0));
        let cls_disj =
            classify_analytic_quadric_pair(&c1, FaceRef::new(0, 2), &c_disj, FaceRef::new(1, 2))
                .expect("quadric pair classified");
        assert_eq!(
            cls_disj.morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::Disjoint
            ))
        );
        // Directly touching boxes vs disjoint cylinders:
        let c_cont = LeafSolid::from_boundary(3, cylinder_boundary([0.4, 0.0, 0.0], 1.0, 4.0));
        let pair_cont = FaceIncidencePair::new(FaceRef::new(0, 2), FaceRef::new(1, 2));
        let leaves_cont = [c1.clone(), c_cont];
        assert!(matches!(
            AnalyticCarrier.invert(&leaves_cont, pair_cont, &IntersectionCover::default()),
            ClaimVerdict::Refuted(_)
        ));

        // Near-tangent overlapping by 1e-12: face 2 of c1 (x~2, y>=0) vs face 5 of c_near
        // (ang in [3pi/4, pi], x~2, y>=0) have touching bboxes and MUST NOT be falsely refuted!
        let c_near =
            LeafSolid::from_boundary(4, cylinder_boundary([3.0 - 1.0e-12, 0.0, 0.0], 1.0, 4.0));
        let leaves_near = [c1.clone(), c_near];
        let pair_near = FaceIncidencePair::new(FaceRef::new(0, 2), FaceRef::new(1, 5));
        assert!(matches!(
            AnalyticCarrier.invert(&leaves_near, pair_near, &IntersectionCover::default()),
            ClaimVerdict::Uncertifiable(_)
        ));

        // Exact external tangency (SinglePoint / ExternallyTangent) MUST stay conservative
        // (Uncertifiable) under ±fit_uncertainty_band so 1e-14 fit noise never silently refutes!
        let c_ext_tan = LeafSolid::from_boundary(7, cylinder_boundary([3.0, 0.0, 0.0], 1.0, 4.0));
        let leaves_tan = [c1.clone(), c_ext_tan];
        assert!(matches!(
            AnalyticCarrier.invert(&leaves_tan, pair_near, &IntersectionCover::default()),
            ClaimVerdict::Uncertifiable(_)
        ));

        // Clearly transversely crossing parallel cylinders -> fast pre-filter skips ExactRat
        // and returns Uncertifiable. (Face 4 of c_cross has ang in [pi/2, 3pi/4], x in [1.29, 2.0],
        // overlapping face 2 of c1.)
        let c_cross = LeafSolid::from_boundary(8, cylinder_boundary([2.0, 0.0, 0.0], 1.0, 4.0));
        let leaves_cross = [c1.clone(), c_cross];
        let pair_cross = FaceIncidencePair::new(FaceRef::new(0, 2), FaceRef::new(1, 4));
        assert!(matches!(
            AnalyticCarrier.invert(&leaves_cross, pair_cross, &IntersectionCover::default()),
            ClaimVerdict::Uncertifiable(_)
        ));

        // Plane vs cylinder with overlapping face bboxes: oblique box face on plane x + y = 3.0
        // (distance from origin 3/sqrt(2) ~ 2.121 > r=2.0, so plane & cylinder are disjoint
        // despite overlapping world AABBs) -> Refuted by plane_quadric_provably_disjoint!
        let oblique_box_verts = vec![
            [3.0, 0.0, -2.0],
            [0.0, 3.0, -2.0],
            [1.0, 4.0, -2.0],
            [4.0, 1.0, -2.0],
            [3.0, 0.0, 2.0],
            [0.0, 3.0, 2.0],
            [1.0, 4.0, 2.0],
            [4.0, 1.0, 2.0],
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [3, 7, 6, 2],
            [0, 4, 7, 3],
            [1, 2, 6, 5],
        ];
        let oblique_faces = quads
            .iter()
            .map(|q| (q.to_vec(), vec![CarrierClass::Line; 4]))
            .collect();
        let oblique_box = LeafSolid::from_boundary(
            5,
            LeafBoundary::from_parts(oblique_box_verts, oblique_faces).expect("oblique box"),
        );
        let leaves_pl = [c1, oblique_box];
        // Face 2 of oblique_box is [0, 1, 5, 4], lying on x + y = 3.0.
        let pair_pl = FaceIncidencePair::new(FaceRef::new(0, 2), FaceRef::new(1, 2));
        assert!(matches!(
            AnalyticCarrier.invert(&leaves_pl, pair_pl, &IntersectionCover::default()),
            ClaimVerdict::Refuted(_)
        ));
    }
}
