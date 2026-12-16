#![deny(clippy::unwrap_used)]
#![allow(missing_docs)]

//! Step 3 P2–P5: Analytic Boundary Rewriting over [`ResultTable`].
//!
//! Maps a frozen revision `I_k -> I_{k+1}` atomically for a selected edge set
//! and blend specification (`Fillet { radius }` or `Chamfer { distance }`):
//!
//! - **P2/P3:** Planar–planar straight edges (convex and concave, arbitrary
//!   dihedral angle `phi`, setback `s = r * tan(alpha / 2) = r * cot(phi / 2)`,
//!   perpendicular and oblique planar terminal trims).
//! - **P4:** Circular rims where a plane is perpendicular to a cylinder axis
//!   (convex boss rim, convex bore/hole lip, and concave boss root), authoring
//!   exact degree-(2,2) rational torus bands (fillet) or cone bands (chamfer).
//! - **P5:** Joint vertex treatments over the selected edge incidence graph:
//!   - degree 1: terminal trim (planar, perpendicular or oblique);
//!   - degree 2: equal-radius miter with shared exact interface ellipse/line;
//!   - degree 3: convex rolling-ball spherical corner (`RationalNet` with pole)
//!     or planar chamfer triangle;
//!   - degree >= 4 (fillets): convex setback corner. Each fillet is cut back
//!     on a section plane past the reach of its neighbours' springs; the
//!     2n-sided region between the cut arcs and the face chords is filled by
//!     Hermite ribbons G1 to the faces and fillets, capped by hub quads;
//!   - unsupported star: typed refusal leaving `I_k` untouched.
//!
//! No boolean is ever invoked to rediscover authored contacts; every published
//! revision passes the independent closed-manifold, homology and domain checks.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use truck_epistemics::realize::{Backing, Cause, Evidence, Proposition, RefusalKind};
use truck_epistemics::P2Grade;

use super::incidence::{local_span, ArithmeticBound, ExactBand, IdentityDisplacement};
use super::nary::{ConstructionGrade, RationalNet, StageOutput};
use super::result_table::{
    add, cross, dot, hash_authored_face, neg, norm, normalize, plane_basis, scale, sub,
    EdgeCarrier, EdgeConvexity, EdgeHandle, FaceCarrier, FacePatchSpec, ResultEdge, ResultTable,
};

/// Translation- and scale-invariant tolerance bands derived from a model's
/// local feature span and coordinate arithmetic bound (A6).
#[derive(Clone, Copy, Debug)]
pub(crate) struct BlendBands {
    pub(crate) feature_span: f64,
    pub(crate) arith: f64,
    pub(crate) exact: f64,
    pub(crate) identity: f64,
}

impl BlendBands {
    pub(crate) fn from_points(points: &[[f64; 3]]) -> Self {
        let feature_span = local_span(points);
        let arith_b = ArithmeticBound::of_coords(points);
        let arith = arith_b.as_f64();
        let exact = ExactBand::from_span(feature_span).with_arithmetic(arith_b);
        let identity = IdentityDisplacement::from_span(feature_span).with_arithmetic(arith_b);
        Self {
            feature_span,
            arith,
            exact,
            identity,
        }
    }
}

/// Blend operation kind for [`rewrite_blend`].
#[derive(Clone, Debug, PartialEq)]
pub enum BlendKind {
    /// Constant-radius rolling-ball fillet.
    Fillet {
        /// Fillet radius (`> 0`).
        radius: f64,
    },
    /// Equal-setback linear chamfer.
    Chamfer {
        /// Setback distance along each support face (`> 0`).
        distance: f64,
    },
    /// Asymmetric two-distance linear chamfer.
    ChamferTwoDistance {
        /// Setback distance along the reference support face (`> 0`).
        distance1: f64,
        /// Setback distance along the opposite support face (`> 0`).
        distance2: f64,
        /// Logical face group ids identifying the reference support face (empty = auto).
        reference_faces: Vec<u64>,
    },
    /// Asymmetric distance-angle linear chamfer.
    ChamferDistanceAngle {
        /// Setback distance along the reference support face (`> 0`).
        distance: f64,
        /// Bevel angle in degrees (`0 < angle_deg < 180`, constrained by dihedral).
        angle_deg: f64,
        /// Logical face group ids identifying the reference support face (empty = auto).
        reference_faces: Vec<u64>,
    },
}

impl BlendKind {
    pub(crate) fn size(&self) -> f64 {
        match self {
            Self::Fillet { radius } => *radius,
            Self::Chamfer { distance } => *distance,
            Self::ChamferTwoDistance {
                distance1,
                distance2,
                ..
            } => distance1.max(*distance2),
            Self::ChamferDistanceAngle { distance, .. } => *distance,
        }
    }

    pub(crate) fn is_fillet(&self) -> bool {
        matches!(self, Self::Fillet { .. })
    }

    pub(crate) fn validate(&self) -> Result<(), Cause> {
        let pos = |x: f64| x.is_finite() && x > 1.0e-9; // H-3: positive user input guard
        match self {
            Self::Fillet { radius } => {
                if !pos(*radius) {
                    return Err(blend_refusal("blend size must be finite and positive"));
                }
            }
            Self::Chamfer { distance } => {
                if !pos(*distance) {
                    return Err(blend_refusal("blend size must be finite and positive"));
                }
            }
            Self::ChamferTwoDistance {
                distance1,
                distance2,
                ..
            } => {
                if !pos(*distance1) || !pos(*distance2) {
                    return Err(blend_refusal(
                        "two-distance chamfer lengths must be finite and positive",
                    ));
                }
            }
            Self::ChamferDistanceAngle {
                distance,
                angle_deg,
                ..
            } => {
                if !pos(*distance) {
                    return Err(blend_refusal(
                        "chamfer distance must be finite and positive",
                    ));
                }
                const MIN_ANGLE_DEG: f64 = 1.0e-6; // H-3: dimensionless degree angle guard
                if !(angle_deg.is_finite()
                    && *angle_deg > MIN_ANGLE_DEG
                    && *angle_deg < 180.0 - MIN_ANGLE_DEG)
                {
                    return Err(blend_refusal(
                        "chamfer angle must be finite and strictly within (0, 180) degrees",
                    ));
                }
            }
        }
        Ok(())
    }

    fn reference_faces(&self) -> &[u64] {
        match self {
            Self::ChamferTwoDistance {
                reference_faces, ..
            }
            | Self::ChamferDistanceAngle {
                reference_faces, ..
            } => reference_faces,
            Self::Fillet { .. } | Self::Chamfer { .. } => &[],
        }
    }

    /// Resolves whether support `a` is the reference face for an edge between
    /// logical face groups `group_a` and `group_b` in a rigid-transform-invariant way.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resolve_chamfer_ref_is_a(
        &self,
        group_a: u64,
        group_b: u64,
        is_plane_a: bool,
        is_plane_b: bool,
        area_a: f64,
        area_b: f64,
    ) -> Result<bool, Cause> {
        let refs = self.reference_faces();
        if !refs.is_empty() {
            let a_hit = refs.contains(&group_a);
            let b_hit = refs.contains(&group_b);
            return match (a_hit, b_hit) {
                (true, false) => Ok(true),
                (false, true) => Ok(false),
                (true, true) => Err(blend_refusal(
                    "chamfer reference matches both support faces of an edge",
                )),
                (false, false) => Err(blend_refusal(
                    "chamfer reference matches neither support face of an edge",
                )),
            };
        }
        if is_plane_a != is_plane_b {
            return Ok(!is_plane_a);
        }
        let area_tol = 1.0e-9 * area_a.max(area_b).max(1.0); // H-3: relative face area tie-breaker
        if (area_a - area_b).abs() > area_tol {
            return Ok(area_a > area_b);
        }
        Ok(true)
    }

    /// Resolves `(setback_a, setback_b)` for a chamfer edge given support metadata
    /// and the wedge angle `beta in (0, pi)` between the two support half-planes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn resolve_chamfer_distances(
        &self,
        group_a: u64,
        group_b: u64,
        is_plane_a: bool,
        is_plane_b: bool,
        area_a: f64,
        area_b: f64,
        wedge_angle_rad: f64,
    ) -> Result<(f64, f64), Cause> {
        match self {
            Self::Chamfer { distance } => Ok((*distance, *distance)),
            Self::ChamferTwoDistance {
                distance1,
                distance2,
                ..
            } => {
                let ref_is_a = self.resolve_chamfer_ref_is_a(
                    group_a, group_b, is_plane_a, is_plane_b, area_a, area_b,
                )?;
                Ok(if ref_is_a {
                    (*distance1, *distance2)
                } else {
                    (*distance2, *distance1)
                })
            }
            Self::ChamferDistanceAngle {
                distance,
                angle_deg,
                ..
            } => {
                let ref_is_a = self.resolve_chamfer_ref_is_a(
                    group_a, group_b, is_plane_a, is_plane_b, area_a, area_b,
                )?;
                let theta = angle_deg.to_radians();
                const MIN_THETA_RAD: f64 = 1.0e-6; // H-3: dimensionless radian angle guard
                const DIHEDRAL_MARGIN_RAD: f64 = 1.0e-4; // H-3: dimensionless dihedral clearance
                if !(theta > MIN_THETA_RAD
                    && wedge_angle_rad + theta < std::f64::consts::PI - DIHEDRAL_MARGIN_RAD)
                {
                    return Err(blend_refusal("chamfer angle exceeds dihedral wedge limit"));
                }
                let d_other = *distance * theta.sin() / (wedge_angle_rad + theta).sin();
                const MIN_SETBACK: f64 = 1.0e-9; // H-3: positive setback lower bound
                if !(d_other.is_finite() && d_other > MIN_SETBACK) {
                    return Err(blend_refusal("degenerate distance-angle chamfer setback"));
                }
                Ok(if ref_is_a {
                    (*distance, d_other)
                } else {
                    (d_other, *distance)
                })
            }
            Self::Fillet { radius } => Ok((*radius, *radius)),
        }
    }
}

/// Minimum number of chord segments used to represent a circular blend arc in
/// the manifold boundary loop (matching the exact `RationalNet` `loop_uv`).
const ARC_CHORDS: usize = 8;

/// Exact rational quadratic parameter `u in [0, 1]` for angle `alpha in [0, span]`
/// along a symmetric circular arc of sweep `span` with middle weight `cos(span / 2)`.
///
/// The homogeneous curve `(1-u)^2 e^{-i span/2} + 2 u(1-u) + u^2 e^{i span/2}`
/// factors as `((1-u) e^{-i span/4} + u e^{i span/4})^2`, so by the Law of Sines
/// `u / (1 - u) = sin(alpha / 2) / sin((span - alpha) / 2)`.
pub(crate) fn rational_quad_arc_param(alpha: f64, span: f64) -> f64 {
    let a = (0.5 * alpha).sin().max(0.0);
    let b = (0.5 * (span - alpha)).sin().max(0.0);
    if a + b > 0.0 {
        (a / (a + b)).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Adaptive chord count for a quarter-circle planar fillet arc of radius `radius`,
/// keeping chord sagitta `<= 0.005` model units (`<< tau_in`) while staying compact.
pub(crate) fn adaptive_arc_chords(radius: f64) -> usize {
    const TARGET_SAGITTA: f64 = 0.005;
    if !(radius.is_finite() && radius > TARGET_SAGITTA * 2.0) {
        return ARC_CHORDS;
    }
    let cos_half = (1.0 - TARGET_SAGITTA / radius).clamp(-1.0, 1.0);
    let half_step = cos_half.acos();
    if !(half_step > 1.0e-9) {
        return 32;
    }
    let needed = (std::f64::consts::FRAC_PI_4 / half_step).ceil() as usize;
    needed.clamp(ARC_CHORDS, 32)
}

/// Radius variation law for [`VariableBlendKind::VariableFillet`].
#[derive(Clone, Debug, PartialEq)]
pub enum RadiusProfileLaw {
    /// Linearly varies from `r0` at edge start to `r1` at edge end (supports `0.0` pinch-to-point).
    Linear,
    /// Smoothly eases from `r0` at the center to `r1` at both ends (e.g. tight-corner easing).
    SymmetricEase,
}

/// Extended blend profiles (variable-radius, elliptic-section, G2, variable-chamfer)
/// routed through adaptive `RationalNet` canals with honest [`ConstructionGrade`].
#[derive(Clone, Debug, PartialEq)]
pub enum VariableBlendKind {
    /// Variable-radius rolling-ball fillet `r(s)` between `r0` and `r1`.
    VariableFillet {
        /// Radius at `s = 0` (`>= 0`, at least one of `r0, r1 > 0`).
        r0: f64,
        /// Radius at `s = 1` (`>= 0`).
        r1: f64,
        /// Interpolation law along the spine.
        law: RadiusProfileLaw,
    },
    /// Quarter-ellipse cross-section fillet with semi-axes `(r_a, r_b)` along supports A and B.
    EllipticFillet {
        /// Tangent setback along left support (`> 0`).
        r_a: f64,
        /// Tangent setback along right support (`> 0`).
        r_b: f64,
    },
    /// Curvature-continuous G2 fillet blend (zero boundary curvature at both spring tangencies).
    G2Fillet {
        /// Nominal radius scale (`> 0`).
        radius: f64,
    },
    /// Linearly varying chamfer setback from `d0` at start to `d1` at end.
    VariableChamfer {
        /// Setback at `s = 0` (`>= 0`, at least one of `d0, d1 > 0`).
        d0: f64,
        /// Setback at `s = 1` (`>= 0`).
        d1: f64,
    },
    /// Asymmetric linearly varying chamfer with independent setbacks `(d1_0 -> d1_1)`
    /// along the left support and `(d2_0 -> d2_1)` along the right support.
    VariableChamferAsymmetric {
        /// Left-support setback at `s = 0` (`>= 0`, not both `d1_0, d1_1 == 0`).
        d1_0: f64,
        /// Left-support setback at `s = 1` (`>= 0`).
        d1_1: f64,
        /// Right-support setback at `s = 0` (`>= 0`, not both `d2_0, d2_1 == 0`).
        d2_0: f64,
        /// Right-support setback at `s = 1` (`>= 0`).
        d2_1: f64,
    },
}

impl VariableBlendKind {
    pub(crate) fn validate_for_span(&self, span: f64) -> Result<(), Cause> {
        let min_size = (1.0e-9 * span.max(0.0)).max(1.0e-15); // H-3: model-scaled size positive check
        let pos = |x: f64| x.is_finite() && x > min_size;
        let nonneg = |x: f64| x.is_finite() && x >= 0.0;
        match self {
            Self::VariableFillet { r0, r1, .. } => {
                if !nonneg(*r0) || !nonneg(*r1) || (!pos(*r0) && !pos(*r1)) {
                    return Err(blend_refusal(
                        "variable fillet radii must be finite, non-negative, and not both zero",
                    ));
                }
            }
            Self::EllipticFillet { r_a, r_b } => {
                if !pos(*r_a) || !pos(*r_b) {
                    return Err(blend_refusal(
                        "elliptic fillet semi-axes must be finite and positive",
                    ));
                }
            }
            Self::G2Fillet { radius } => {
                if !pos(*radius) {
                    return Err(blend_refusal(
                        "G2 fillet radius must be finite and positive",
                    ));
                }
            }
            Self::VariableChamfer { d0, d1 } => {
                if !nonneg(*d0) || !nonneg(*d1) || (!pos(*d0) && !pos(*d1)) {
                    return Err(blend_refusal(
                        "variable chamfer distances must be finite, non-negative, and not both zero",
                    ));
                }
            }
            Self::VariableChamferAsymmetric {
                d1_0,
                d1_1,
                d2_0,
                d2_1,
            } => {
                if !nonneg(*d1_0)
                    || !nonneg(*d1_1)
                    || !nonneg(*d2_0)
                    || !nonneg(*d2_1)
                    || (!pos(*d1_0) && !pos(*d1_1))
                    || (!pos(*d2_0) && !pos(*d2_1))
                {
                    return Err(blend_refusal(
                        "asymmetric variable chamfer distances must be finite, non-negative, and positive on at least one end of each support",
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Applies [`rewrite_blend`] and returns a [`StageOutput`] recording the honest
/// [`ConstructionGrade`] and measured residuals across all rewritten components.
pub fn rewrite_blend_stage(
    table: &ResultTable,
    handles: &[EdgeHandle],
    kind: BlendKind,
) -> Result<StageOutput<ResultTable>, Cause> {
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    let out = rewrite_blend_inner(table, handles, kind, Some((&mut grade, &mut residuals)))?;
    Ok(StageOutput::new(out, grade, residuals))
}

/// Applies an extended variable/elliptic/G2 blend profile to `handles`, returning a
/// [`StageOutput`] with honest [`ConstructionGrade`] and measured canal residuals.
pub fn rewrite_variable_blend(
    table: &ResultTable,
    handles: &[EdgeHandle],
    spec: VariableBlendKind,
) -> Result<StageOutput<ResultTable>, Cause> {
    let pts: Vec<[f64; 3]> = table.vertices().iter().map(|v| v.point).collect();
    spec.validate_for_span(local_span(&pts))?;
    if handles.is_empty() {
        return Err(blend_refusal(
            "no edges selected for variable blend rewrite",
        ));
    }
    super::blend_curved::rewrite_variable_blend_component(table, handles, spec)
}

/// Applies an atomic analytic boundary rewrite to `table` along `handles`.
///
/// On any admissibility, resolution, or topological failure, returns a typed
/// [`Cause`] and leaves `table` completely unchanged.
pub fn rewrite_blend(
    table: &ResultTable,
    handles: &[EdgeHandle],
    kind: BlendKind,
) -> Result<ResultTable, Cause> {
    rewrite_blend_inner(table, handles, kind, None)
}

fn rewrite_blend_inner(
    table: &ResultTable,
    handles: &[EdgeHandle],
    kind: BlendKind,
    mut stage_acc: Option<(&mut ConstructionGrade, &mut Vec<String>)>,
) -> Result<ResultTable, Cause> {
    kind.validate()?;
    if handles.is_empty() {
        return Err(blend_refusal("no edges selected for blend rewrite"));
    }

    // Resolve handles unambiguously against the current revision.
    let mut selected_indices: Vec<usize> = Vec::with_capacity(handles.len());
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    for &h in handles {
        let idx = table.resolve_edge(h)?;
        if seen.insert(idx) {
            selected_indices.push(idx);
        }
    }

    // Classify every selected edge and detect endpoint adjacency.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum EdgeClass {
        StraightPlanar,
        PerpCylRim,
        CurvedAnalytic,
    }
    let mut classes: BTreeMap<usize, EdgeClass> = BTreeMap::new();
    let mut vert_to_edges: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &idx in &selected_indices {
        let edge = &table.all_edges()[idx];
        let fl = &table.faces()[edge.face_left].carrier;
        let fr = &table.faces()[edge.face_right].carrier;
        let cls = match (&edge.carrier, fl, fr) {
            (EdgeCarrier::Line { .. }, FaceCarrier::Plane { .. }, FaceCarrier::Plane { .. }) => {
                if !matches!(
                    edge.convexity,
                    EdgeConvexity::Convex | EdgeConvexity::Concave
                ) {
                    return Err(blend_refusal(
                        "planar edge must be strictly convex or concave",
                    ));
                }
                EdgeClass::StraightPlanar
            }
            (
                EdgeCarrier::Circle { periodic: true, .. },
                FaceCarrier::Plane { normal, .. },
                FaceCarrier::Cylinder { axis, .. },
            )
            | (
                EdgeCarrier::Circle { periodic: true, .. },
                FaceCarrier::Cylinder { axis, .. },
                FaceCarrier::Plane { normal, .. },
            ) if dot(*normal, *axis).abs() >= 1.0 - 1.0e-6 => EdgeClass::PerpCylRim, // H-3: unit normal dot
            (_, l, r) if is_analytic(l) && is_analytic(r) => EdgeClass::CurvedAnalytic,
            _ => {
                return Err(blend_refusal(
                    "edge support geometry is outside the admitted analytic blend class",
                ));
            }
        };
        classes.insert(idx, cls);
        if cls != EdgeClass::PerpCylRim {
            if let Some(&v0) = edge.chain.first() {
                vert_to_edges.entry(v0).or_default().push(idx);
            }
            if let Some(&v1) = edge.chain.last() {
                if Some(&v1) != edge.chain.first() {
                    vert_to_edges.entry(v1).or_default().push(idx);
                }
            }
        }
    }

    // Partition non-rim selected edges into connected components via shared endpoints.
    // Purely planar components go to `rewrite_planar_network`; any component containing
    // a curved/mixed edge goes jointly to `blend_curved::rewrite_curved_component`.
    let mut rim_handles: Vec<EdgeHandle> = Vec::new();
    let mut straight_handles: Vec<EdgeHandle> = Vec::new();
    let mut curved_components: Vec<Vec<(EdgeHandle, [f64; 3], [f64; 3], [f64; 3])>> = Vec::new();
    let mut visited: BTreeSet<usize> = BTreeSet::new();

    for &seed_idx in &selected_indices {
        if classes[&seed_idx] == EdgeClass::PerpCylRim {
            rim_handles.push(table.all_edges()[seed_idx].handle);
            continue;
        }
        if !visited.insert(seed_idx) {
            continue;
        }
        let mut stack = vec![seed_idx];
        let mut comp = Vec::new();
        while let Some(cur) = stack.pop() {
            comp.push(cur);
            let e = &table.all_edges()[cur];
            for v_opt in [e.chain.first(), e.chain.last()] {
                if let Some(&v) = v_opt {
                    if let Some(nbrs) = vert_to_edges.get(&v) {
                        for &nb in nbrs {
                            if visited.insert(nb) {
                                stack.push(nb);
                            }
                        }
                    }
                }
            }
        }
        let has_curved = comp
            .iter()
            .any(|idx| classes[idx] == EdgeClass::CurvedAnalytic);
        if !has_curved {
            for idx in comp {
                straight_handles.push(table.all_edges()[idx].handle);
            }
        } else {
            // Preserve input handle order within the component.
            let comp_set: BTreeSet<usize> = comp.into_iter().collect();
            let ordered: Vec<(EdgeHandle, [f64; 3], [f64; 3], [f64; 3])> = selected_indices
                .iter()
                .filter(|idx| comp_set.contains(idx))
                .map(|&idx| {
                    let e = &table.all_edges()[idx];
                    let p0 = table.vertices()[e.chain[0]].point;
                    let p1 = table.vertices()[*e.chain.last().unwrap_or(&e.chain[0])].point;
                    (e.handle, e.carrier.center(), p0, p1)
                })
                .collect();
            curved_components.push(ordered);
        }
    }

    let mut current = table.clone();
    if !straight_handles.is_empty() {
        current = rewrite_planar_network(&current, &straight_handles, &kind)?;
    }
    if !rim_handles.is_empty() {
        for rim_h in rim_handles {
            current = rewrite_circular_rim(&current, rim_h, &kind)?;
        }
    }
    for comp in curved_components {
        let mut resolved = Vec::with_capacity(comp.len());
        for (h, mid, p0, p1) in comp {
            let found = current
                .logical_edges()
                .filter(|e| {
                    (e.handle.face_a == h.face_a && e.handle.face_b == h.face_b)
                        || (e.handle.face_a == h.face_b && e.handle.face_b == h.face_a)
                })
                .min_by(|x, y| {
                    let score = |e: &ResultEdge| {
                        let ep0 = current.vertices()[e.chain[0]].point;
                        let ep1 = current.vertices()[*e.chain.last().unwrap_or(&e.chain[0])].point;
                        let end_gap = (norm(sub(ep0, p0)) + norm(sub(ep1, p1)))
                            .min(norm(sub(ep0, p1)) + norm(sub(ep1, p0)));
                        norm(sub(e.carrier.center(), mid)).min(end_gap)
                    };
                    score(x).total_cmp(&score(y))
                })
                .map(|e| e.handle)
                .unwrap_or(h);
            resolved.push(found);
        }
        let (next, report) =
            super::blend_curved::rewrite_curved_component(&current, &resolved, kind.clone())?;
        if let Some((ref mut grade, ref mut residuals)) = stage_acc {
            let worst = report.canal_deviation.max(report.station_residual);
            if worst > 0.0 || report.stations_certified < report.stations {
                let eta = worst.max(report.edge_agreement);
                grade.join(&P2Grade::FloatDecided, eta);
                residuals.push(format!("blend_curved.canal_deviation={eta:.3e}"));
            }
        }
        current = next;
    }
    Ok(current)
}

/// Carriers the curved blend has a signed distance field for.
fn is_analytic(c: &FaceCarrier) -> bool {
    matches!(
        c,
        FaceCarrier::Plane { .. }
            | FaceCarrier::Cylinder { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
    )
}

// ============================================================================
// P2 / P3 / P5 — Planar-Planar Straight-Edge Network Rewrite
// ============================================================================

#[derive(Clone, Debug)]
struct PlanarEdgeSpec {
    /// Index into `table.all_edges()`.
    edge_idx: usize,
    /// Endpoint vertices in canonical edge chain direction `v0 -> v1`.
    v0: usize,
    v1: usize,
    /// Full vertex chain (usually `[v0, v1]`).
    chain: Vec<usize>,
    /// Left topological face (traverses `v0 -> v1`) and right topological face (`v1 -> v0`).
    f_left: usize,
    f_right: usize,
    /// Outward unit normals of left and right faces.
    n_left: [f64; 3],
    n_right: [f64; 3],
    /// Unit edge tangent `v0 -> v1`.
    tangent: [f64; 3],
    /// In-face unit vectors perpendicular to `tangent` pointing INTO each face.
    u_left: [f64; 3],
    u_right: [f64; 3],
    /// `+1.0` for convex, `-1.0` for concave.
    sigma: f64,
    /// Exterior turn angle `acos(n_left . n_right)` in `(0, pi)`.
    alpha: f64,
    /// Perpendicular setback distance along `f_left`.
    setback_left: f64,
    /// Perpendicular setback distance along `f_right`.
    setback_right: f64,
    /// Fillet radius (or primary chamfer distance).
    size: f64,
}

impl PlanarEdgeSpec {
    /// Point on the left contact line at parameter `s` along `tangent` from `p_v0`.
    fn q_left_at(&self, p_v0: [f64; 3], s: f64) -> [f64; 3] {
        add(
            add(p_v0, scale(self.tangent, s)),
            scale(self.u_left, self.setback_left),
        )
    }

    /// Point on the right contact line at parameter `s` along `tangent` from `p_v0`.
    fn q_right_at(&self, p_v0: [f64; 3], s: f64) -> [f64; 3] {
        add(
            add(p_v0, scale(self.tangent, s)),
            scale(self.u_right, self.setback_right),
        )
    }

    /// Rolling-ball center at parameter `s` along `tangent` from `p_v0` (for fillets).
    fn center_at(&self, p_v0: [f64; 3], s: f64) -> [f64; 3] {
        sub(
            self.q_left_at(p_v0, s),
            scale(self.n_left, self.sigma * self.size),
        )
    }

    /// Exact quadratic Bezier arc control points `[p0, p1, p2]` and middle weight `wm`
    /// in the perpendicular cross-section at `p_v0`.
    fn section_arc_ctrl(&self, p_v0: [f64; 3]) -> Option<([[f64; 3]; 3], f64)> {
        let c = self.center_at(p_v0, 0.0);
        let q0 = self.q_left_at(p_v0, 0.0);
        let q2 = self.q_right_at(p_v0, 0.0);
        let e0 = scale(self.n_left, self.sigma);
        let e1 = scale(self.n_right, self.sigma);
        let em = normalize(add(e0, e1))?;
        let wm = (0.5 * self.alpha).cos();
        let min_wm = 1.0e-6; // H-3: dimensionless half-angle cosine floor
        if wm <= min_wm {
            return None;
        }
        let q1 = add(c, scale(em, self.size / wm));
        Some(([q0, q1, q2], wm))
    }

    /// Projects a point `q` onto `(plane_pt, plane_n)` and logs any tangent miss
    /// as a structured decision record (A3 enumeration completeness).
    fn project_onto_plane_logged(
        &self,
        q: [f64; 3],
        plane_pt: [f64; 3],
        plane_n: [f64; 3],
        site: &'static str,
    ) -> Option<[f64; 3]> {
        let denom = dot(self.tangent, plane_n);
        if denom.abs() < 1.0e-7 {
            super::dlog::record("blend", "project_onto_plane")
                .outcome("miss")
                .gap(denom.abs(), "tangent_dot_min", 1.0e-7) // H-3: dimensionless unit-normal dot guard
                .point(q)
                .text(|| format!("{site}: setback ray parallel to terminal plane"))
                .emit();
            return None;
        }
        let lam = dot(sub(plane_pt, q), plane_n) / denom;
        Some(add(q, scale(self.tangent, lam)))
    }
}

/// Terminal cut geometry computed at one end (`v0` or `v1`) of a `PlanarEdgeSpec`.
#[derive(Clone, Debug)]
struct EndCurve {
    /// Ordered vertex indices from left contact (`F_L`) to right contact (`F_R`).
    /// Length is `2` for chamfer, `ARC_CHORDS + 1` for fillet.
    verts: Vec<usize>,
    /// Exact rational quadratic control points `[P0, P1, P2]` (for fillet; `None` for chamfer).
    ctrl: Option<([[f64; 3]; 3], f64)>,
}

fn rewrite_planar_network(
    table: &ResultTable,
    handles: &[EdgeHandle],
    kind: &BlendKind,
) -> Result<ResultTable, Cause> {
    let verts = table.vertices();
    let faces = table.faces();
    let orig_pts: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let bands = BlendBands::from_points(&orig_pts);
    let mut group_areas: HashMap<u64, f64> = HashMap::new();
    for f in faces {
        *group_areas.entry(f.group_id.0).or_insert(0.0) += f.area;
    }

    // 1. Build PlanarEdgeSpec for every selected straight edge.
    let mut specs: Vec<PlanarEdgeSpec> = Vec::with_capacity(handles.len());
    for &h in handles {
        let idx = table.resolve_edge(h)?;
        let edge = &table.all_edges()[idx];
        if edge.periodic || edge.chain.len() < 2 {
            return Err(blend_refusal(
                "planar blend requires non-periodic straight edge",
            ));
        }
        // Require a single topological face on each side of the straight edge.
        let fl = edge.face_left;
        let fr = edge.face_right;
        if edge.segment_faces.iter().any(|&(a, b)| a != fl || b != fr) {
            return Err(blend_refusal(
                "straight edge spans multiple split topological faces on one side",
            ));
        }
        let (
            FaceCarrier::Plane { normal: n_left, .. },
            FaceCarrier::Plane {
                normal: n_right, ..
            },
        ) = (&faces[fl].carrier, &faces[fr].carrier)
        else {
            return Err(blend_refusal(
                "selected edge does not have two planar supports",
            ));
        };
        let v0 = edge.chain[0];
        let v1 = *edge
            .chain
            .last()
            .ok_or_else(|| blend_refusal("empty chain"))?;
        let p0 = verts[v0].point;
        let p1 = verts[v1].point;
        let tangent = normalize(sub(p1, p0))
            .ok_or_else(|| blend_refusal("zero-length edge cannot be blended"))?;
        let u_left = normalize(cross(*n_left, tangent))
            .ok_or_else(|| blend_refusal("degenerate left face tangent"))?;
        let u_right = normalize(cross(tangent, *n_right))
            .ok_or_else(|| blend_refusal("degenerate right face tangent"))?;
        let sigma = match edge.convexity {
            EdgeConvexity::Convex => 1.0,
            EdgeConvexity::Concave => -1.0,
            _ => return Err(blend_refusal("edge is neither convex nor concave")),
        };
        let cos_a = dot(*n_left, *n_right).clamp(-1.0, 1.0);
        let alpha = cos_a.acos();
        if alpha < 1.0e-4 || alpha > std::f64::consts::PI - 1.0e-4 {
            return Err(blend_refusal("nearly flat or knife-edge dihedral angle"));
        }
        let size = kind.size();
        let (setback_left, setback_right) = match kind {
            BlendKind::Fillet { radius } => {
                let s = radius * (0.5 * alpha).tan();
                (s, s)
            }
            _ => {
                let beta = dot(u_left, u_right).clamp(-1.0, 1.0).acos();
                let gl = faces[fl].group_id.0;
                let gr = faces[fr].group_id.0;
                let al = group_areas.get(&gl).copied().unwrap_or(faces[fl].area);
                let ar = group_areas.get(&gr).copied().unwrap_or(faces[fr].area);
                kind.resolve_chamfer_distances(gl, gr, true, true, al, ar, beta)?
            }
        };
        const MIN_SETBACK: f64 = 1.0e-9; // H-3: positive setback lower bound
        if !(setback_left.is_finite()
            && setback_right.is_finite()
            && setback_left > MIN_SETBACK
            && setback_right > MIN_SETBACK)
        {
            return Err(blend_refusal("degenerate blend setback"));
        }
        specs.push(PlanarEdgeSpec {
            edge_idx: idx,
            v0,
            v1,
            chain: edge.chain.clone(),
            f_left: fl,
            f_right: fr,
            n_left: *n_left,
            n_right: *n_right,
            tangent,
            u_left,
            u_right,
            sigma,
            alpha,
            setback_left,
            setback_right,
            size,
        });
    }

    // Mutable pool of vertex coordinates (starts with all existing vertices so
    // unaffected faces keep their exact vertex indices).
    let mut pool: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let orig_vert_count = pool.len();
    let mut worst_snap_eta: Option<f64> = None;

    // 1b. Merge adjacent parallel edge pairs separated by a tiny sliver planar face
    //     that the blend swallows whole (`fillet/round-swallowing-a-tiny-face`).
    let mut swallowed_faces: BTreeSet<usize> = BTreeSet::new();
    let mut swallowed_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut swallowed_vert_aliases: Vec<(usize, usize, usize, usize, usize)> = Vec::new();
    let mut merged_specs: Vec<PlanarEdgeSpec> = Vec::with_capacity(specs.len());
    let mut skip_spec: BTreeSet<usize> = BTreeSet::new();
    for i in 0..specs.len() {
        if skip_spec.contains(&i) {
            continue;
        }
        let s0 = &specs[i];
        let mut merged = false;
        for j in (i + 1)..specs.len() {
            if skip_spec.contains(&j) {
                continue;
            }
            let s1 = &specs[j];
            let sigma_tol = 1.0e-6; // H-3: unit convexity sign
            let tan_tol = 1.0 - 1.0e-5; // H-3: unit tangent alignment
            if (s0.sigma - s1.sigma).abs() > sigma_tol
                || dot(s0.tangent, s1.tangent).abs() < tan_tol
            {
                continue;
            }
            let cand_sliver = if s0.f_right == s1.f_left {
                Some((s0.f_right, s0.f_left, s1.f_right, false))
            } else if s0.f_left == s1.f_right {
                Some((s0.f_left, s0.f_right, s1.f_left, true))
            } else if s0.f_right == s1.f_right {
                Some((s0.f_right, s0.f_left, s1.f_left, false))
            } else if s0.f_left == s1.f_left {
                Some((s0.f_left, s0.f_right, s1.f_right, true))
            } else {
                None
            };
            let Some((f_sliver, f_ol, f_or, s0_flipped)) = cand_sliver else {
                continue;
            };
            if swallowed_faces.contains(&f_sliver)
                || !faces[f_sliver].holes.is_empty()
                || faces[f_sliver].outer.len() != 4
            {
                continue;
            }
            let Some((a0, a1, b0, b1)) = (|| -> Option<(usize, usize, usize, usize)> {
                let (ea0, ea1) = if !s0_flipped {
                    (s0.v0, s0.v1)
                } else {
                    (s0.v1, s0.v0)
                };
                let adj = |u: usize, v: usize| {
                    let lp = &faces[f_sliver].outer;
                    let m = lp.len();
                    (0..m).any(|k| {
                        let (x, y) = (lp[k], lp[(k + 1) % m]);
                        (x == u && y == v) || (x == v && y == u)
                    })
                };
                let (eb0, eb1) = if adj(ea0, s1.v0) && adj(ea1, s1.v1) {
                    (s1.v0, s1.v1)
                } else if adj(ea0, s1.v1) && adj(ea1, s1.v0) {
                    (s1.v1, s1.v0)
                } else {
                    return None;
                };
                Some((ea0, ea1, eb0, eb1))
            })() else {
                continue;
            };
            let (
                &FaceCarrier::Plane { normal: n_ol, .. },
                &FaceCarrier::Plane { normal: n_or, .. },
            ) = (&faces[f_ol].carrier, &faces[f_or].carrier)
            else {
                continue;
            };
            let Some(mut t_virt) = normalize(cross(n_ol, n_or)) else {
                continue;
            };
            let dir_a = normalize(sub(pool[a1], pool[a0])).unwrap_or(s0.tangent);
            if dot(t_virt, dir_a) < 0.0 {
                t_virt = neg(t_virt);
            }
            let p_a0 = pool[a0];
            let p_b0 = pool[b0];
            let p_a1 = pool[a1];
            let Some(p_virt0) = solve_3x3(
                n_ol,
                n_or,
                t_virt,
                [dot(n_ol, p_a0), dot(n_or, p_b0), dot(t_virt, p_a0)],
            ) else {
                continue;
            };
            let len_virt = dot(sub(p_a1, p_a0), t_virt);
            if len_virt <= bands.identity {
                continue;
            }
            let p_virt1 = add(p_virt0, scale(t_virt, len_virt));
            let Some(u_ol) = normalize(cross(n_ol, t_virt)) else {
                continue;
            };
            let Some(u_or) = normalize(cross(t_virt, n_or)) else {
                continue;
            };
            let cos_virt = dot(n_ol, n_or).clamp(-1.0, 1.0);
            let alpha_virt = cos_virt.acos();
            let min_alpha = 1.0e-4; // H-3: dimensionless dihedral angle bound
            if alpha_virt < min_alpha || alpha_virt > std::f64::consts::PI - min_alpha {
                continue;
            }
            let size = kind.size();
            let (sb_ol, sb_or) = match kind {
                BlendKind::Fillet { radius } => {
                    let s = radius * (0.5 * alpha_virt).tan();
                    (s, s)
                }
                _ => {
                    let beta = dot(u_ol, u_or).clamp(-1.0, 1.0).acos();
                    let gl = faces[f_ol].group_id.0;
                    let gr = faces[f_or].group_id.0;
                    let al = group_areas.get(&gl).copied().unwrap_or(faces[f_ol].area);
                    let ar = group_areas.get(&gr).copied().unwrap_or(faces[f_or].area);
                    let Ok(pair) = kind.resolve_chamfer_distances(gl, gr, true, true, al, ar, beta)
                    else {
                        continue;
                    };
                    pair
                }
            };
            let da = dot(sub(p_a0, p_virt0), u_ol);
            let db = dot(sub(p_b0, p_virt0), u_or);
            let sliver_w = norm(sub(pool[b0], pool[a0])).max(norm(sub(pool[b1], pool[a1])));
            let max_sliver_ratio = 0.25;
            if sliver_w >= max_sliver_ratio * size
                || !(da > 0.0
                    && da < sb_ol - bands.identity
                    && db > 0.0
                    && db < sb_or - bands.identity)
            {
                continue;
            }
            if kind.is_fillet() {
                let c_virt = add(
                    add(p_virt0, scale(u_ol, sb_ol)),
                    scale(n_ol, s0.sigma * size),
                );
                let dist_to_axis = |pt: [f64; 3]| {
                    let rel = sub(pt, c_virt);
                    let perp = sub(rel, scale(t_virt, dot(rel, t_virt)));
                    norm(perp)
                };
                if [a0, a1, b0, b1]
                    .iter()
                    .any(|&vi| dist_to_axis(pool[vi]) < size - bands.identity)
                {
                    continue;
                }
            }
            let v_v0 = push_v(&mut pool, p_virt0);
            let v_v1 = push_v(&mut pool, p_virt1);
            merged_specs.push(PlanarEdgeSpec {
                edge_idx: s0.edge_idx,
                v0: v_v0,
                v1: v_v1,
                chain: vec![v_v0, v_v1],
                f_left: f_ol,
                f_right: f_or,
                n_left: n_ol,
                n_right: n_or,
                tangent: t_virt,
                u_left: u_ol,
                u_right: u_or,
                sigma: s0.sigma,
                alpha: alpha_virt,
                setback_left: sb_ol,
                setback_right: sb_or,
                size,
            });
            swallowed_faces.insert(f_sliver);
            swallowed_edges.insert((a0.min(b0), a0.max(b0)));
            swallowed_edges.insert((a1.min(b1), a1.max(b1)));
            swallowed_vert_aliases.push((v_v0, a0, b0, f_ol, f_or));
            swallowed_vert_aliases.push((v_v1, a1, b1, f_ol, f_or));
            skip_spec.insert(i);
            skip_spec.insert(j);
            merged = true;
            super::dlog::record("blend", "swallow_tiny_face")
                .outcome("merged_sliver_pair")
                .point(p_virt0)
                .emit();
            break;
        }
        if !merged {
            merged_specs.push(s0.clone());
        }
    }
    let specs = merged_specs;

    // 2. Build vertex -> incident selected edges map and vertex -> all incident faces map.
    //    For each selected edge `si`, record `(si, is_end: bool)` (`false` = `v0`, `true` = `v1`).
    let mut sel_at_vertex: BTreeMap<usize, Vec<(usize, bool)>> = BTreeMap::new();
    for (si, sp) in specs.iter().enumerate() {
        sel_at_vertex.entry(sp.v0).or_default().push((si, false));
        sel_at_vertex.entry(sp.v1).or_default().push((si, true));
    }

    let mut faces_at_vertex: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    for (fi, f) in faces.iter().enumerate() {
        if swallowed_faces.contains(&fi) {
            continue;
        }
        for &v in f.outer.iter().chain(f.holes.iter().flatten()) {
            faces_at_vertex.entry(v).or_default().insert(fi);
        }
    }
    for &(v_virt, a, b, _f_ol, _f_or) in &swallowed_vert_aliases {
        let mut combined = BTreeSet::new();
        if let Some(fa) = faces_at_vertex.get(&a) {
            combined.extend(fa.iter().copied());
        }
        if let Some(fb) = faces_at_vertex.get(&b) {
            combined.extend(fb.iter().copied());
        }
        faces_at_vertex.insert(v_virt, combined);
    }

    // Per-selected-edge end curves: `end_curves[si] = [start_curve (at v0), end_curve (at v1)]`.
    let mut end_curves: Vec<[Option<EndCurve>; 2]> = vec![[None, None]; specs.len()];

    // Per-face vertex replacement table:
    // `(face_idx, old_vertex_idx) -> Vec<usize>` (replacement vertices in that face's CCW order!).
    // For a simple corner replacement on a support face, the Vec has 1 vertex (`[q]`).
    // For a terminal face of a degree-1 vertex, the Vec has the arc chord sequence (`[q_a, ..., q_b]`).
    let mut face_vert_replacements: HashMap<(usize, usize), Vec<usize>> = HashMap::new();

    // Newly authored corner faces (degree-3 rolling-ball spherical patches or chamfer triangles).
    let mut extra_corner_faces: Vec<FacePatchSpec> = Vec::new();

    let arc_chords = adaptive_arc_chords(kind.size());

    // 3. Solve every affected vertex jointly by its degree in the selected graph.
    for (&v, incident) in &sel_at_vertex {
        let p_v = pool[v];
        match incident.len() {
            1 => {
                // ---- DEGREE 1: Terminal Trim (P2/P3) ----
                let (si, is_end) = incident[0];
                let sp = &specs[si];
                let all_inc = faces_at_vertex
                    .get(&v)
                    .ok_or_else(|| blend_refusal("vertex missing from face incidence"))?;
                let term_faces: Vec<usize> = all_inc
                    .iter()
                    .copied()
                    .filter(|&fi| fi != sp.f_left && fi != sp.f_right)
                    .collect();
                if term_faces.len() == 2 && !kind.is_fillet() {
                    // Chamfer terminating at a 4-face wedge/pyramid vertex where two
                    // planar terminal faces share an edge leaving `v`.
                    let (ft_a, ft_b) = (term_faces[0], term_faces[1]);
                    let shares_edge_with = |fa: usize, fb: usize| -> Option<usize> {
                        for lp in std::iter::once(&faces[fa].outer).chain(faces[fa].holes.iter()) {
                            let m = lp.len();
                            if let Some(pos) = lp.iter().position(|&x| x == v) {
                                for cand in [lp[(pos + 1) % m], lp[(pos + m - 1) % m]] {
                                    if std::iter::once(&faces[fb].outer)
                                        .chain(faces[fb].holes.iter())
                                        .any(|lp2| {
                                            let m2 = lp2.len();
                                            lp2.iter().position(|&x| x == v).is_some_and(|p2| {
                                                lp2[(p2 + 1) % m2] == cand
                                                    || lp2[(p2 + m2 - 1) % m2] == cand
                                            })
                                        })
                                    {
                                        return Some(cand);
                                    }
                                }
                            }
                        }
                        None
                    };
                    let (ft_l, ft_r) = if shares_edge_with(ft_a, sp.f_left).is_some()
                        && shares_edge_with(ft_b, sp.f_right).is_some()
                    {
                        (ft_a, ft_b)
                    } else if shares_edge_with(ft_b, sp.f_left).is_some()
                        && shares_edge_with(ft_a, sp.f_right).is_some()
                    {
                        (ft_b, ft_a)
                    } else {
                        return Err(blend_refusal(
                            "degree-1 chamfer terminal faces do not border left/right supports",
                        ));
                    };
                    let w_shared = shares_edge_with(ft_l, ft_r).ok_or_else(|| {
                        blend_refusal("degree-1 two-face terminal lacks shared ridge")
                    })?;
                    let (
                        FaceCarrier::Plane { normal: n_tl, .. },
                        FaceCarrier::Plane { normal: n_tr, .. },
                    ) = (&faces[ft_l].carrier, &faces[ft_r].carrier)
                    else {
                        return Err(blend_refusal(
                            "terminal face at blend endpoint is not planar",
                        ));
                    };
                    let p_v0 = pool[sp.v0];
                    let ql_raw = sp.q_left_at(p_v0, 0.0);
                    let qr_raw = sp.q_right_at(p_v0, 0.0);
                    let ql_pt = sp
                        .project_onto_plane_logged(ql_raw, p_v, *n_tl, "deg1_two_term_left")
                        .ok_or_else(|| {
                            blend_refusal("terminal plane is parallel to selected edge")
                        })?;
                    let qr_pt = sp
                        .project_onto_plane_logged(qr_raw, p_v, *n_tr, "deg1_two_term_right")
                        .ok_or_else(|| {
                            blend_refusal("terminal plane is parallel to selected edge")
                        })?;
                    let n_bevel = normalize(cross(sub(qr_raw, ql_raw), sp.tangent))
                        .ok_or_else(|| blend_refusal("degenerate chamfer bevel plane"))?;
                    let d_ridge = normalize(sub(pool[w_shared], p_v))
                        .ok_or_else(|| blend_refusal("degenerate shared terminal ridge"))?;
                    let denom = dot(d_ridge, n_bevel);
                    let denom_tol = 1.0e-9; // H-3: unit dot alignment
                    if denom.abs() < denom_tol {
                        return Err(blend_refusal(
                            "chamfer bevel plane is parallel to terminal ridge",
                        ));
                    }
                    let lam = dot(sub(ql_raw, p_v), n_bevel) / denom;
                    if lam < -bands.identity {
                        return Err(blend_overrun_refusal(
                            "chamfer bevel misses terminal ridge (inverted)",
                        ));
                    }
                    let q_m = add(p_v, scale(d_ridge, lam.max(0.0)));
                    let vl = solve_degenerate_chamfer_point(
                        ql_pt,
                        &[sp.f_left, ft_l],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    let vr = solve_degenerate_chamfer_point(
                        qr_pt,
                        &[sp.f_right, ft_r],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    let vm = solve_degenerate_chamfer_point(
                        q_m,
                        &[ft_l, ft_r],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    let order_on_face = |fi: usize,
                                         a_v: usize,
                                         b_v: usize|
                     -> Result<Vec<usize>, Cause> {
                        let lp = std::iter::once(&faces[fi].outer)
                            .chain(faces[fi].holes.iter())
                            .find(|lp| lp.contains(&v))
                            .ok_or_else(|| blend_refusal("terminal vertex missing from face"))?;
                        let m = lp.len();
                        let pos = lp
                            .iter()
                            .position(|&x| x == v)
                            .ok_or_else(|| blend_refusal("terminal vertex missing"))?;
                        let prev_dir = normalize(sub(pool[lp[(pos + m - 1) % m]], p_v))
                            .ok_or_else(|| blend_refusal("degenerate terminal edge"))?;
                        let da = normalize(sub(pool[a_v], p_v)).unwrap_or(d_ridge);
                        let db = normalize(sub(pool[b_v], p_v)).unwrap_or(d_ridge);
                        let seq = if dot(prev_dir, da) >= dot(prev_dir, db) {
                            vec![a_v, b_v]
                        } else {
                            vec![b_v, a_v]
                        };
                        Ok(dedup_consecutive(seq))
                    };
                    insert_unique_replacement(
                        &mut face_vert_replacements,
                        ft_l,
                        v,
                        order_on_face(ft_l, vl, vm)?,
                    )?;
                    insert_unique_replacement(
                        &mut face_vert_replacements,
                        ft_r,
                        v,
                        order_on_face(ft_r, vm, vr)?,
                    )?;
                    insert_unique_replacement(&mut face_vert_replacements, sp.f_left, v, vec![vl])?;
                    insert_unique_replacement(
                        &mut face_vert_replacements,
                        sp.f_right,
                        v,
                        vec![vr],
                    )?;
                    let curve_verts = dedup_consecutive(vec![vl, vm, vr]);
                    end_curves[si][usize::from(is_end)] = Some(EndCurve {
                        verts: curve_verts,
                        ctrl: None,
                    });
                    continue;
                }
                if term_faces.len() != 1 {
                    return Err(blend_refusal(
                        "degree-1 blend endpoint requires a single planar terminal face",
                    ));
                }
                let f_term = term_faces[0];
                let FaceCarrier::Plane { normal: n_term, .. } = faces[f_term].carrier else {
                    return Err(blend_refusal(
                        "terminal face at blend endpoint is not planar",
                    ));
                };

                let p_v0 = pool[sp.v0];
                let ql_raw = sp.q_left_at(p_v0, 0.0);
                let qr_raw = sp.q_right_at(p_v0, 0.0);
                let ql_pt = sp
                    .project_onto_plane_logged(ql_raw, p_v, n_term, "deg1_term_left")
                    .ok_or_else(|| blend_refusal("terminal plane is parallel to selected edge"))?;
                let qr_pt = sp
                    .project_onto_plane_logged(qr_raw, p_v, n_term, "deg1_term_right")
                    .ok_or_else(|| blend_refusal("terminal plane is parallel to selected edge"))?;

                let (curve_verts, ctrl) = if kind.is_fillet() {
                    let (raw_ctrl, wm) = sp.section_arc_ctrl(p_v0).ok_or_else(|| {
                        blend_refusal("arc dihedral angle too sharp for single quadratic")
                    })?;
                    let c0 = sp
                        .project_onto_plane_logged(raw_ctrl[0], p_v, n_term, "deg1_arc_c0")
                        .ok_or_else(|| blend_refusal("oblique projection failed"))?;
                    let c1 = sp
                        .project_onto_plane_logged(raw_ctrl[1], p_v, n_term, "deg1_arc_c1")
                        .ok_or_else(|| blend_refusal("oblique projection failed"))?;
                    let c2 = sp
                        .project_onto_plane_logged(raw_ctrl[2], p_v, n_term, "deg1_arc_c2")
                        .ok_or_else(|| blend_refusal("oblique projection failed"))?;
                    let mut cvs = Vec::with_capacity(arc_chords + 1);
                    for k in 0..=arc_chords {
                        let u = k as f64 / arc_chords as f64;
                        let vid = if k == 0 {
                            solve_degenerate_chamfer_point(
                                c0,
                                &[sp.f_left, f_term],
                                v,
                                faces,
                                &mut pool,
                                &bands,
                                &mut worst_snap_eta,
                            )
                        } else if k == arc_chords {
                            solve_degenerate_chamfer_point(
                                c2,
                                &[sp.f_right, f_term],
                                v,
                                faces,
                                &mut pool,
                                &bands,
                                &mut worst_snap_eta,
                            )
                        } else {
                            let pt = eval_rational_quad(c0, c1, c2, wm, u);
                            let idx = pool.len();
                            pool.push(pt);
                            idx
                        };
                        cvs.push(vid);
                    }
                    (cvs, Some(([c0, c1, c2], wm)))
                } else {
                    let vl = solve_degenerate_chamfer_point(
                        ql_pt,
                        &[sp.f_left, f_term],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    let vr = solve_degenerate_chamfer_point(
                        qr_pt,
                        &[sp.f_right, f_term],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    (dedup_consecutive(vec![vl, vr]), None)
                };

                let vl = curve_verts[0];
                let vr = *curve_verts
                    .last()
                    .ok_or_else(|| blend_refusal("empty curve"))?;

                // Orientation on F_term:
                // - at v0: blend face traverses `vl -> ... -> vr`, so F_term traverses `vr -> ... -> vl`.
                // - at v1: blend face traverses `vr -> ... -> vl`, so F_term traverses `vl -> ... -> vr`.
                let term_seq = if !is_end {
                    let mut rev = curve_verts.clone();
                    rev.reverse();
                    rev
                } else {
                    curve_verts.clone()
                };

                insert_unique_replacement(&mut face_vert_replacements, f_term, v, term_seq)?;
                insert_unique_replacement(&mut face_vert_replacements, sp.f_left, v, vec![vl])?;
                insert_unique_replacement(&mut face_vert_replacements, sp.f_right, v, vec![vr])?;

                end_curves[si][usize::from(is_end)] = Some(EndCurve {
                    verts: curve_verts,
                    ctrl,
                });
            }

            2 => {
                // ---- DEGREE 2: Equal-Radius Miter (P5) ----
                let (s1, end1) = incident[0];
                let (s2, end2) = incident[1];
                let sp1 = &specs[s1];
                let sp2 = &specs[s2];
                if (sp1.sigma - sp2.sigma).abs() > 1.0e-6 {
                    return Err(blend_refusal(
                        "mixed convex/concave degree-2 vertex is outside the admitted miter class",
                    ));
                }
                let all_inc = faces_at_vertex
                    .get(&v)
                    .ok_or_else(|| blend_refusal("vertex missing from face incidence"))?;
                if all_inc.len() == 4 && !kind.is_fillet() {
                    let pair_faces: Vec<usize> = all_inc
                        .iter()
                        .copied()
                        .filter(|&fi| fi != sp1.f_left && fi != sp1.f_right)
                        .collect();
                    if pair_faces.len() == 2 {
                        let shares_edge = |fa: usize, fb: usize| -> Option<usize> {
                            for lp in
                                std::iter::once(&faces[fa].outer).chain(faces[fa].holes.iter())
                            {
                                let m = lp.len();
                                if let Some(pos) = lp.iter().position(|&x| x == v) {
                                    for cand in [lp[(pos + 1) % m], lp[(pos + m - 1) % m]] {
                                        if std::iter::once(&faces[fb].outer)
                                            .chain(faces[fb].holes.iter())
                                            .any(|lp2| {
                                                let m2 = lp2.len();
                                                lp2.iter().position(|&x| x == v).is_some_and(|p2| {
                                                    lp2[(p2 + 1) % m2] == cand
                                                        || lp2[(p2 + m2 - 1) % m2] == cand
                                                })
                                            })
                                        {
                                            return Some(cand);
                                        }
                                    }
                                }
                            }
                            None
                        };
                        let (fa2, fb2) = if shares_edge(sp1.f_left, pair_faces[0]).is_some()
                            && shares_edge(sp1.f_right, pair_faces[1]).is_some()
                        {
                            (pair_faces[0], pair_faces[1])
                        } else {
                            (pair_faces[1], pair_faces[0])
                        };
                        if let (Some(wa), Some(wb)) =
                            (shares_edge(sp1.f_left, fa2), shares_edge(sp1.f_right, fb2))
                        {
                            let p_v0_1 = pool[sp1.v0];
                            let p_v0_2 = pool[sp2.v0];
                            let s2_a_left = sp2.f_left == fa2;
                            let qa1 = sp1.q_left_at(p_v0_1, 0.0);
                            let qb1 = sp1.q_right_at(p_v0_1, 0.0);
                            let qa2 = if s2_a_left {
                                sp2.q_left_at(p_v0_2, 0.0)
                            } else {
                                sp2.q_right_at(p_v0_2, 0.0)
                            };
                            let qb2 = if s2_a_left {
                                sp2.q_right_at(p_v0_2, 0.0)
                            } else {
                                sp2.q_left_at(p_v0_2, 0.0)
                            };
                            let da_dir = normalize(sub(pool[wa], p_v))
                                .ok_or_else(|| blend_refusal("degenerate ridge at 4-face miter"))?;
                            let db_dir = normalize(sub(pool[wb], p_v))
                                .ok_or_else(|| blend_refusal("degenerate ridge at 4-face miter"))?;
                            let n_bevel_1 = normalize(cross(sub(qb1, qa1), sp1.tangent))
                                .ok_or_else(|| blend_refusal("degenerate bevel plane 1"))?;
                            let n_bevel_2 = normalize(cross(sub(qb2, qa2), sp2.tangent))
                                .ok_or_else(|| blend_refusal("degenerate bevel plane 2"))?;
                            let hit_ridge =
                                |dir: [f64; 3], q: [f64; 3], nb: [f64; 3]| -> Option<[f64; 3]> {
                                    let denom = dot(dir, nb);
                                    let denom_tol = 1.0e-9; // H-3: dimensionless direction-normal dot
                                    if denom.abs() < denom_tol {
                                        return None;
                                    }
                                    let lam = dot(sub(q, p_v), nb) / denom;
                                    (lam >= -bands.identity)
                                        .then(|| add(p_v, scale(dir, lam.max(0.0))))
                                };
                            if let (Some(qa_1), Some(qa_2), Some(qb_1), Some(qb_2)) = (
                                hit_ridge(da_dir, qa1, n_bevel_1),
                                hit_ridge(da_dir, qa2, n_bevel_2),
                                hit_ridge(db_dir, qb1, n_bevel_1),
                                hit_ridge(db_dir, qb2, n_bevel_2),
                            ) {
                                let tol_m =
                                    1.0e-5 * bands.feature_span.max(bands.arith) + bands.arith; // H-3: scaled ridge match tol
                                if norm(sub(qa_1, qa_2)) <= tol_m && norm(sub(qb_1, qb_2)) <= tol_m
                                {
                                    let q_a = scale(add(qa_1, qa_2), 0.5);
                                    let q_b = scale(add(qb_1, qb_2), 0.5);
                                    let va = solve_degenerate_chamfer_point(
                                        q_a,
                                        &[sp1.f_left, fa2],
                                        v,
                                        faces,
                                        &mut pool,
                                        &bands,
                                        &mut worst_snap_eta,
                                    );
                                    let vb = solve_degenerate_chamfer_point(
                                        q_b,
                                        &[sp1.f_right, fb2],
                                        v,
                                        faces,
                                        &mut pool,
                                        &bands,
                                        &mut worst_snap_eta,
                                    );
                                    insert_unique_replacement(
                                        &mut face_vert_replacements,
                                        sp1.f_left,
                                        v,
                                        vec![va],
                                    )?;
                                    insert_unique_replacement(
                                        &mut face_vert_replacements,
                                        fa2,
                                        v,
                                        vec![va],
                                    )?;
                                    insert_unique_replacement(
                                        &mut face_vert_replacements,
                                        sp1.f_right,
                                        v,
                                        vec![vb],
                                    )?;
                                    insert_unique_replacement(
                                        &mut face_vert_replacements,
                                        fb2,
                                        v,
                                        vec![vb],
                                    )?;
                                    end_curves[s1][usize::from(end1)] = Some(EndCurve {
                                        verts: dedup_consecutive(vec![va, vb]),
                                        ctrl: None,
                                    });
                                    let s2_verts = if s2_a_left {
                                        dedup_consecutive(vec![va, vb])
                                    } else {
                                        dedup_consecutive(vec![vb, va])
                                    };
                                    end_curves[s2][usize::from(end2)] = Some(EndCurve {
                                        verts: s2_verts,
                                        ctrl: None,
                                    });
                                    continue;
                                } else if let (
                                    FaceCarrier::Plane { normal: n_fa2, .. },
                                    FaceCarrier::Plane { normal: n_fb2, .. },
                                ) = (&faces[fa2].carrier, &faces[fb2].carrier)
                                {
                                    // Unequal dihedral slopes across the 4-face miter: intersect
                                    // the two bevel planes with each side face `(bevel_1 ∩ bevel_2 ∩ side)`.
                                    let order_two_on_face = |fi: usize, va: usize, vb: usize, pts: &[[f64; 3]]| -> Result<Vec<usize>, Cause> {
                                        for lp in std::iter::once(&faces[fi].outer).chain(faces[fi].holes.iter()) {
                                            if let Some(pos) = lp.iter().position(|&x| x == v) {
                                                let m = lp.len();
                                                let prev_p = pts[lp[(pos + m - 1) % m]];
                                                let Some(prev_dir) = normalize(sub(prev_p, p_v)) else {
                                                    continue;
                                                };
                                                let da = normalize(sub(pts[va], p_v)).unwrap_or(prev_dir);
                                                let db = normalize(sub(pts[vb], p_v)).unwrap_or(prev_dir);
                                                return Ok(if dot(prev_dir, da) >= dot(prev_dir, db) {
                                                    dedup_consecutive(vec![va, vb])
                                                } else {
                                                    dedup_consecutive(vec![vb, va])
                                                });
                                            }
                                        }
                                        Err(blend_refusal("4-face miter face missing corner vertex"))
                                    };
                                    let lam_a1 = dot(sub(qa_1, p_v), da_dir);
                                    let lam_a2 = dot(sub(qa_2, p_v), da_dir);
                                    let lam_b1 = dot(sub(qb_1, p_v), db_dir);
                                    let lam_b2 = dot(sub(qb_2, p_v), db_dir);
                                    let side_a_f =
                                        if lam_a1 >= lam_a2 { *n_fa2 } else { sp1.n_left };
                                    let side_b_f = if lam_b1 >= lam_b2 {
                                        *n_fb2
                                    } else {
                                        sp1.n_right
                                    };
                                    if let (Some(q_ba), Some(q_bb)) = (
                                        solve_3x3(
                                            n_bevel_1,
                                            n_bevel_2,
                                            side_a_f,
                                            [
                                                dot(n_bevel_1, qa1),
                                                dot(n_bevel_2, qa2),
                                                dot(side_a_f, p_v),
                                            ],
                                        ),
                                        solve_3x3(
                                            n_bevel_1,
                                            n_bevel_2,
                                            side_b_f,
                                            [
                                                dot(n_bevel_1, qb1),
                                                dot(n_bevel_2, qb2),
                                                dot(side_b_f, p_v),
                                            ],
                                        ),
                                    ) {
                                        let v_ba = push_v(&mut pool, q_ba);
                                        let v_bb = push_v(&mut pool, q_bb);
                                        let (s1_va, s2_va) = if lam_a1 >= lam_a2 {
                                            let va1 = solve_degenerate_chamfer_point(
                                                qa_1,
                                                &[sp1.f_left, fa2],
                                                v,
                                                faces,
                                                &mut pool,
                                                &bands,
                                                &mut worst_snap_eta,
                                            );
                                            insert_unique_replacement(
                                                &mut face_vert_replacements,
                                                sp1.f_left,
                                                v,
                                                vec![va1],
                                            )?;
                                            insert_unique_replacement(
                                                &mut face_vert_replacements,
                                                fa2,
                                                v,
                                                order_two_on_face(fa2, v_ba, va1, &pool)?,
                                            )?;
                                            (va1, v_ba)
                                        } else {
                                            let va2 = solve_degenerate_chamfer_point(
                                                qa_2,
                                                &[sp1.f_left, fa2],
                                                v,
                                                faces,
                                                &mut pool,
                                                &bands,
                                                &mut worst_snap_eta,
                                            );
                                            insert_unique_replacement(
                                                &mut face_vert_replacements,
                                                fa2,
                                                v,
                                                vec![va2],
                                            )?;
                                            insert_unique_replacement(
                                                &mut face_vert_replacements,
                                                sp1.f_left,
                                                v,
                                                order_two_on_face(sp1.f_left, v_ba, va2, &pool)?,
                                            )?;
                                            (v_ba, va2)
                                        };
                                        let (s1_vb, s2_vb) = if lam_b1 >= lam_b2 {
                                            let vb1 = solve_degenerate_chamfer_point(
                                                qb_1,
                                                &[sp1.f_right, fb2],
                                                v,
                                                faces,
                                                &mut pool,
                                                &bands,
                                                &mut worst_snap_eta,
                                            );
                                            insert_unique_replacement(
                                                &mut face_vert_replacements,
                                                sp1.f_right,
                                                v,
                                                vec![vb1],
                                            )?;
                                            insert_unique_replacement(
                                                &mut face_vert_replacements,
                                                fb2,
                                                v,
                                                order_two_on_face(fb2, v_bb, vb1, &pool)?,
                                            )?;
                                            (vb1, v_bb)
                                        } else {
                                            let vb2 = solve_degenerate_chamfer_point(
                                                qb_2,
                                                &[sp1.f_right, fb2],
                                                v,
                                                faces,
                                                &mut pool,
                                                &bands,
                                                &mut worst_snap_eta,
                                            );
                                            insert_unique_replacement(
                                                &mut face_vert_replacements,
                                                fb2,
                                                v,
                                                vec![vb2],
                                            )?;
                                            insert_unique_replacement(
                                                &mut face_vert_replacements,
                                                sp1.f_right,
                                                v,
                                                order_two_on_face(sp1.f_right, v_bb, vb2, &pool)?,
                                            )?;
                                            (v_bb, vb2)
                                        };
                                        end_curves[s1][usize::from(end1)] = Some(EndCurve {
                                            verts: dedup_consecutive(vec![
                                                s1_va, v_ba, v_bb, s1_vb,
                                            ]),
                                            ctrl: None,
                                        });
                                        let s2_verts = if s2_a_left {
                                            dedup_consecutive(vec![s2_va, v_ba, v_bb, s2_vb])
                                        } else {
                                            dedup_consecutive(vec![s2_vb, v_bb, v_ba, s2_va])
                                        };
                                        end_curves[s2][usize::from(end2)] = Some(EndCurve {
                                            verts: s2_verts,
                                            ctrl: None,
                                        });
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                    return Err(blend_refusal(
                        "4-face degree-2 chamfer miter geometry is outside admitted class",
                    ));
                }
                if all_inc.len() != 3 {
                    return Err(blend_refusal(
                        "degree-2 miter requires a 3-face corner vertex",
                    ));
                }

                // Identify the shared face F_shared and the two other faces F_o1, F_o2.
                let (f_shared, f_o1, f_o2, s1_shared_is_left, s2_shared_is_left) =
                    if sp1.f_left == sp2.f_left {
                        (sp1.f_left, sp1.f_right, sp2.f_right, true, true)
                    } else if sp1.f_left == sp2.f_right {
                        (sp1.f_left, sp1.f_right, sp2.f_left, true, false)
                    } else if sp1.f_right == sp2.f_left {
                        (sp1.f_right, sp1.f_left, sp2.f_right, false, true)
                    } else if sp1.f_right == sp2.f_right {
                        (sp1.f_right, sp1.f_left, sp2.f_left, false, false)
                    } else {
                        return Err(blend_refusal(
                            "degree-2 selected edges do not share a common planar face",
                        ));
                    };

                // Find the direction of the 3rd (unfilleted) edge `F_o1 ∩ F_o2` leaving `v`.
                let FaceCarrier::Plane { normal: n_o1, .. } = faces[f_o1].carrier else {
                    return Err(blend_refusal("miter adjacent face is not planar"));
                };
                let FaceCarrier::Plane { normal: n_o2, .. } = faces[f_o2].carrier else {
                    return Err(blend_refusal("miter adjacent face is not planar"));
                };
                let mut d_other = normalize(cross(n_o1, n_o2))
                    .ok_or_else(|| blend_refusal("degenerate 3rd edge at miter corner"))?;

                // Intersect the two contact lines on `F_shared` to get `Q_s`.
                let (u1_shared, s1_shared_setback, u1_other) = if s1_shared_is_left {
                    (sp1.u_left, sp1.setback_left, sp1.u_right)
                } else {
                    (sp1.u_right, sp1.setback_right, sp1.u_left)
                };
                let (u2_shared, s2_shared_setback, u2_other) = if s2_shared_is_left {
                    (sp2.u_left, sp2.setback_left, sp2.u_right)
                } else {
                    (sp2.u_right, sp2.setback_right, sp2.u_left)
                };
                if dot(d_other, u1_other) < 0.0 {
                    d_other = neg(d_other);
                }
                let p1_line = add(p_v, scale(u1_shared, s1_shared_setback));
                let p2_line = add(p_v, scale(u2_shared, s2_shared_setback));
                let q_s = intersect_coplanar_lines(p1_line, sp1.tangent, p2_line, sp2.tangent)
                    .ok_or_else(|| {
                        blend_refusal("miter contact lines on shared face are parallel")
                    })?;

                // Miter plane passes through `p_v`, `q_s`, and along `d_other`.
                let n_miter = normalize(cross(sub(q_s, p_v), d_other))
                    .ok_or_else(|| blend_refusal("degenerate miter plane"))?;

                // Project both edges' arcs/segments onto the miter plane and verify they match,
                // or construct an exact asymmetric chamfer step miter when setbacks differ!
                let p1_v0 = pool[sp1.v0];
                let p2_v0 = pool[sp2.v0];
                let tol = 1.0e-5 * bands.feature_span.max(1.0e-12) + bands.arith; // H-3: scaled miter agreement tolerance
                                                                                  // Reflex 3-face fillet corner where two equal-radius convex fillets meet at a reflex
                                                                                  // corner of `f_shared` with an unblended perpendicular concave edge `f_o1 ∩ f_o2`:
                                                                                  // emit the exact degree-(2,2) horn-torus sheet (`R = r, r_minor = r`) whose boundary
                                                                                  // on `f_shared` is a circular arc of radius `r` and whose opposite boundary collapses
                                                                                  // to the pole `q_o = p_v + r * d_other` on `f_o1 ∩ f_o2`.
                let e1_away = if sp1.v0 == v {
                    sp1.tangent
                } else {
                    neg(sp1.tangent)
                };
                let e2_away = if sp2.v0 == v {
                    sp2.tangent
                } else {
                    neg(sp2.tangent)
                };
                const REFLEX_DOT_MIN: f64 = 1.0e-6; // H-3: dimensionless reflex outward dot
                let is_reflex_horn_torus = if kind.is_fillet()
                    && sp1.sigma > 0.0
                    && sp2.sigma > 0.0
                    && (sp1.size - sp2.size).abs() <= tol
                    && dot(e1_away, n_o2) > REFLEX_DOT_MIN
                    && dot(e2_away, n_o1) > REFLEX_DOT_MIN
                {
                    if let FaceCarrier::Plane {
                        normal: n_shared, ..
                    } = faces[f_shared].carrier
                    {
                        dot(d_other, neg(n_shared)) >= 1.0 - 1.0e-5 // H-3: dimensionless perpendicular edge alignment
                            && dot(d_other, u1_other) >= 1.0 - 1.0e-5 // H-3: dimensionless vertical alignment
                            && dot(d_other, u2_other) >= 1.0 - 1.0e-5 // H-3: dimensionless vertical alignment
                    } else {
                        false
                    }
                } else {
                    false
                };
                if is_reflex_horn_torus {
                    let FaceCarrier::Plane {
                        normal: n_shared, ..
                    } = faces[f_shared].carrier
                    else {
                        unreachable!();
                    };
                    let r = 0.5 * (sp1.size + sp2.size);
                    let wv = std::f64::consts::FRAC_1_SQRT_2;
                    let q1_s = add(p_v, scale(u1_shared, s1_shared_setback));
                    let q2_s = add(p_v, scale(u2_shared, s2_shared_setback));
                    let q_o_raw = add(p_v, scale(d_other, r));

                    let v1_s = solve_degenerate_chamfer_point(
                        q1_s,
                        &[f_shared],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    let v2_s = solve_degenerate_chamfer_point(
                        q2_s,
                        &[f_shared],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    let v_o = solve_degenerate_chamfer_point(
                        q_o_raw,
                        &[f_o1, f_o2],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    let q_a = pool[v1_s];
                    let q_b = pool[v2_s];
                    let q_o = pool[v_o];

                    // Order `(u_first, u_second)` so `cross(u_first, u_second) . n_shared > 0`
                    // (giving an outward patch normal matching `(dP/du) x (dP/dv)`).
                    let first_is_s1 = dot(cross(u1_shared, u2_shared), n_shared) >= 0.0;
                    let (u_first, u_second, q_first, q_second, v_first, v_second) = if first_is_s1 {
                        (u1_shared, u2_shared, q_a, q_b, v1_s, v2_s)
                    } else {
                        (u2_shared, u1_shared, q_b, q_a, v2_s, v1_s)
                    };
                    let alpha_turn = dot(u_first, u_second).clamp(-1.0, 1.0).acos();
                    let wm_u = (0.5 * alpha_turn).cos();
                    let e_mid = normalize(add(u_first, u_second))
                        .ok_or_else(|| blend_refusal("degenerate reflex torus bisector"))?;
                    let q_mid_u = add(p_v, scale(e_mid, r / wm_u.max(1.0e-6))); // H-3: dimensionless cosine floor

                    let mut vs_shared = Vec::with_capacity(arc_chords + 1);
                    for k in 0..=arc_chords {
                        let u = k as f64 / arc_chords as f64;
                        let vid = if k == 0 {
                            v_first
                        } else if k == arc_chords {
                            v_second
                        } else {
                            let pt = eval_rational_quad(q_first, q_mid_u, q_second, wm_u, u);
                            let idx = pool.len();
                            pool.push(pt);
                            idx
                        };
                        vs_shared.push(vid);
                    }

                    // Build vertical fillet end-curves `[q_a .. q_o]` and `[q_b .. q_o]`.
                    let mut vs_end1_s_to_o = Vec::with_capacity(arc_chords + 1);
                    let mut vs_end2_s_to_o = Vec::with_capacity(arc_chords + 1);
                    for k in 0..=arc_chords {
                        let t_v = k as f64 / arc_chords as f64;
                        if k == 0 {
                            vs_end1_s_to_o.push(v1_s);
                            vs_end2_s_to_o.push(v2_s);
                        } else if k == arc_chords {
                            vs_end1_s_to_o.push(v_o);
                            vs_end2_s_to_o.push(v_o);
                        } else {
                            let p1 = eval_rational_quad(q_a, p_v, q_o, wv, t_v);
                            let i1 = pool.len();
                            pool.push(p1);
                            vs_end1_s_to_o.push(i1);
                            let p2 = eval_rational_quad(q_b, p_v, q_o, wv, t_v);
                            let i2 = pool.len();
                            pool.push(p2);
                            vs_end2_s_to_o.push(i2);
                        }
                    }

                    // Order `f_shared` vertex replacement along its loop `(prev_v -> v -> next_v)`.
                    let w1 = if sp1.v0 == v { sp1.v1 } else { sp1.v0 };
                    let w2 = if sp2.v0 == v { sp2.v1 } else { sp2.v0 };
                    let shared_s1_to_s2 = std::iter::once(&faces[f_shared].outer)
                        .chain(faces[f_shared].holes.iter())
                        .find_map(|lp| {
                            let m = lp.len();
                            lp.iter().position(|&x| x == v).and_then(|pos| {
                                let prev_v = lp[(pos + m - 1) % m];
                                let next_v = lp[(pos + 1) % m];
                                if prev_v == w1 && next_v == w2 {
                                    Some(true)
                                } else if prev_v == w2 && next_v == w1 {
                                    Some(false)
                                } else {
                                    None
                                }
                            })
                        })
                        .ok_or_else(|| {
                            blend_refusal("reflex torus corner edges missing from shared face loop")
                        })?;
                    let shared_repl = if shared_s1_to_s2 == first_is_s1 {
                        vs_shared.clone()
                    } else {
                        vs_shared.iter().copied().rev().collect()
                    };
                    insert_unique_replacement(
                        &mut face_vert_replacements,
                        f_shared,
                        v,
                        shared_repl,
                    )?;
                    insert_unique_replacement(&mut face_vert_replacements, f_o1, v, vec![v_o])?;
                    insert_unique_replacement(&mut face_vert_replacements, f_o2, v, vec![v_o])?;

                    let make_end = |s_to_o: &[usize], q_s_pt: [f64; 3], shared_is_left: bool| {
                        if shared_is_left {
                            EndCurve {
                                verts: s_to_o.to_vec(),
                                ctrl: Some(([q_s_pt, p_v, q_o], wv)),
                            }
                        } else {
                            let mut rev = s_to_o.to_vec();
                            rev.reverse();
                            EndCurve {
                                verts: rev,
                                ctrl: Some(([q_o, p_v, q_s_pt], wv)),
                            }
                        }
                    };
                    end_curves[s1][usize::from(end1)] =
                        Some(make_end(&vs_end1_s_to_o, q_a, s1_shared_is_left));
                    end_curves[s2][usize::from(end2)] =
                        Some(make_end(&vs_end2_s_to_o, q_b, s2_shared_is_left));

                    let (vs_first_edge, vs_second_edge) = if first_is_s1 {
                        (&vs_end1_s_to_o, &vs_end2_s_to_o)
                    } else {
                        (&vs_end2_s_to_o, &vs_end1_s_to_o)
                    };
                    let mut corner_loop = Vec::with_capacity(3 * arc_chords);
                    let mut loop_uv = Vec::with_capacity(3 * arc_chords);
                    for (k, &vid) in vs_shared.iter().take(arc_chords).enumerate() {
                        corner_loop.push(vid);
                        loop_uv.push([k as f64 / arc_chords as f64, 0.0]);
                    }
                    for (k, &vid) in vs_second_edge.iter().take(arc_chords).enumerate() {
                        corner_loop.push(vid);
                        loop_uv.push([1.0, k as f64 / arc_chords as f64]);
                    }
                    let pole_idx = corner_loop.len();
                    corner_loop.push(v_o);
                    loop_uv.push([1.0, 1.0]);
                    for k in (1..arc_chords).rev() {
                        corner_loop.push(vs_first_edge[k]);
                        loop_uv.push([0.0, k as f64 / arc_chords as f64]);
                    }
                    let net = RationalNet::from_parts_with_pole(
                        2,
                        2,
                        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                        vec![
                            q_first, q_mid_u, q_second, // v = 0: circular arc on f_shared
                            p_v, p_v, p_v, // v = 0.5: corner tangency ridge
                            q_o, q_o, q_o, // v = 1: pole on concave vertical edge
                        ],
                        vec![
                            1.0,
                            wm_u,
                            1.0, // v = 0
                            wv,
                            wm_u * wv,
                            wv, // v = 0.5
                            1.0,
                            wm_u,
                            1.0, // v = 1
                        ],
                        loop_uv,
                        pole_idx,
                        [0.0, 1.0],
                    )
                    .ok_or_else(|| blend_refusal("failed to build horn torus corner net"))?;
                    let fid = hash_authored_face(table.revision(), b"horn_torus", v as u64);
                    extra_corner_faces.push(FacePatchSpec {
                        id: fid,
                        group_id: fid,
                        carrier: FaceCarrier::Rational { net },
                        outer: corner_loop,
                        holes: Vec::new(),
                        provenance: None,
                    });
                } else if kind.is_fillet() {
                    let (raw1, wm1) = sp1
                        .section_arc_ctrl(p1_v0)
                        .ok_or_else(|| blend_refusal("sharp miter arc"))?;
                    let (raw2, wm2) = sp2
                        .section_arc_ctrl(p2_v0)
                        .ok_or_else(|| blend_refusal("sharp miter arc"))?;
                    let proj =
                        |sp: &PlanarEdgeSpec, raw: [[f64; 3]; 3]| -> Result<[[f64; 3]; 3], Cause> {
                            Ok([
                                sp.project_onto_plane_logged(raw[0], p_v, n_miter, "deg2_miter_0")
                                    .ok_or_else(|| blend_refusal("miter projection singular"))?,
                                sp.project_onto_plane_logged(raw[1], p_v, n_miter, "deg2_miter_1")
                                    .ok_or_else(|| blend_refusal("miter projection singular"))?,
                                sp.project_onto_plane_logged(raw[2], p_v, n_miter, "deg2_miter_2")
                                    .ok_or_else(|| blend_refusal("miter projection singular"))?,
                            ])
                        };
                    let mut c1 = proj(sp1, raw1)?;
                    let mut c2 = proj(sp2, raw2)?;
                    // Reorder into shared -> other direction to check geometric coincidence.
                    let c1_so = if s1_shared_is_left {
                        c1
                    } else {
                        [c1[2], c1[1], c1[0]]
                    };
                    let c2_so = if s2_shared_is_left {
                        c2
                    } else {
                        [c2[2], c2[1], c2[0]]
                    };
                    let mid1 = eval_rational_quad(c1_so[0], c1_so[1], c1_so[2], wm1, 0.5);
                    let mid2 = eval_rational_quad(c2_so[0], c2_so[1], c2_so[2], wm2, 0.5);
                    let d0 = norm(sub(c1_so[0], c2_so[0]));
                    let d2 = norm(sub(c1_so[2], c2_so[2]));
                    let dm = norm(sub(mid1, mid2));
                    if d0 > tol || d2 > tol || dm > tol * 5.0 {
                        super::dlog::record("blend", "resolve_meeting_round_star")
                            .outcome("unequal_dihedral_miter")
                            .gap(d0.max(d2).max(dm), "miter_tol", tol)
                            .point(p_v)
                            .emit();
                        return Err(blend_refusal(
                            "unequal-dihedral degree-2 miter curves do not meet in a shared plane",
                        ));
                    }
                    // Snap exact shared control points so both rational patches share identical curve.
                    let shared_so = [
                        scale(add(c1_so[0], c2_so[0]), 0.5),
                        scale(add(c1_so[1], c2_so[1]), 0.5),
                        scale(add(c1_so[2], c2_so[2]), 0.5),
                    ];
                    let wm = 0.5 * (wm1 + wm2);
                    c1 = if s1_shared_is_left {
                        shared_so
                    } else {
                        [shared_so[2], shared_so[1], shared_so[0]]
                    };
                    c2 = if s2_shared_is_left {
                        shared_so
                    } else {
                        [shared_so[2], shared_so[1], shared_so[0]]
                    };
                    let mut vs = Vec::with_capacity(arc_chords + 1);
                    for k in 0..=arc_chords {
                        let u = k as f64 / arc_chords as f64;
                        let vid = if k == 0 {
                            solve_degenerate_chamfer_point(
                                shared_so[0],
                                &[f_shared],
                                v,
                                faces,
                                &mut pool,
                                &bands,
                                &mut worst_snap_eta,
                            )
                        } else if k == arc_chords {
                            solve_degenerate_chamfer_point(
                                shared_so[2],
                                &[f_o1, f_o2],
                                v,
                                faces,
                                &mut pool,
                                &bands,
                                &mut worst_snap_eta,
                            )
                        } else {
                            let pt =
                                eval_rational_quad(shared_so[0], shared_so[1], shared_so[2], wm, u);
                            let idx = pool.len();
                            pool.push(pt);
                            idx
                        };
                        vs.push(vid);
                    }
                    let v_s = vs[0];
                    let v_o = *vs.last().ok_or_else(|| blend_refusal("empty miter"))?;
                    let mut verts_o_to_s = vs.clone();
                    verts_o_to_s.reverse();
                    let c1_verts = if s1_shared_is_left {
                        vs.clone()
                    } else {
                        verts_o_to_s.clone()
                    };
                    let c2_verts = if s2_shared_is_left { vs } else { verts_o_to_s };
                    insert_unique_replacement(&mut face_vert_replacements, f_shared, v, vec![v_s])?;
                    insert_unique_replacement(&mut face_vert_replacements, f_o1, v, vec![v_o])?;
                    insert_unique_replacement(&mut face_vert_replacements, f_o2, v, vec![v_o])?;
                    end_curves[s1][usize::from(end1)] = Some(EndCurve {
                        verts: c1_verts,
                        ctrl: Some((c1, wm)),
                    });
                    end_curves[s2][usize::from(end2)] = Some(EndCurve {
                        verts: c2_verts,
                        ctrl: Some((c2, wm)),
                    });
                } else {
                    let q1_other_raw = if s1_shared_is_left {
                        sp1.q_right_at(p1_v0, 0.0)
                    } else {
                        sp1.q_left_at(p1_v0, 0.0)
                    };
                    let q2_other_raw = if s2_shared_is_left {
                        sp2.q_right_at(p2_v0, 0.0)
                    } else {
                        sp2.q_left_at(p2_v0, 0.0)
                    };
                    let q1_o = sp1
                        .project_onto_plane_logged(q1_other_raw, p_v, n_o2, "deg2_chm_1")
                        .ok_or_else(|| blend_refusal("chamfer miter projection singular"))?;
                    let q2_o = sp2
                        .project_onto_plane_logged(q2_other_raw, p_v, n_o1, "deg2_chm_2")
                        .ok_or_else(|| blend_refusal("chamfer miter projection singular"))?;
                    let v_s = solve_degenerate_chamfer_point(
                        q_s,
                        &[f_shared],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    insert_unique_replacement(&mut face_vert_replacements, f_shared, v, vec![v_s])?;

                    if norm(sub(q1_o, q2_o)) <= tol {
                        let q_o = scale(add(q1_o, q2_o), 0.5);
                        let v_o = solve_degenerate_chamfer_point(
                            q_o,
                            &[f_o1, f_o2],
                            v,
                            faces,
                            &mut pool,
                            &bands,
                            &mut worst_snap_eta,
                        );
                        let c1_verts = if s1_shared_is_left {
                            dedup_consecutive(vec![v_s, v_o])
                        } else {
                            dedup_consecutive(vec![v_o, v_s])
                        };
                        let c2_verts = if s2_shared_is_left {
                            dedup_consecutive(vec![v_s, v_o])
                        } else {
                            dedup_consecutive(vec![v_o, v_s])
                        };
                        insert_unique_replacement(&mut face_vert_replacements, f_o1, v, vec![v_o])?;
                        insert_unique_replacement(&mut face_vert_replacements, f_o2, v, vec![v_o])?;
                        end_curves[s1][usize::from(end1)] = Some(EndCurve {
                            verts: c1_verts,
                            ctrl: None,
                        });
                        end_curves[s2][usize::from(end2)] = Some(EndCurve {
                            verts: c2_verts,
                            ctrl: None,
                        });
                    } else {
                        if sp1.sigma < 0.0 {
                            return Err(blend_refusal(
                                "unequal-depth concave degree-2 chamfer miter is outside admitted class",
                            ));
                        }
                        let lam1 = dot(sub(q1_o, p_v), d_other);
                        let lam2 = dot(sub(q2_o, p_v), d_other);
                        if lam1 <= tol || lam2 <= tol {
                            return Err(blend_refusal(
                                "asymmetric degree-2 chamfer miter misses 3rd corner edge",
                            ));
                        }
                        let s1_away = if end1 { neg(sp1.tangent) } else { sp1.tangent };
                        let s2_away = if end2 { neg(sp2.tangent) } else { sp2.tangent };
                        let (
                            deep_s,
                            deep_end,
                            deep_shared_left,
                            deep_away,
                            f_o_deep,
                            q_deep_o,
                            shallow_s,
                            shallow_end,
                            shallow_shared_left,
                            shallow_away,
                            f_o_shallow,
                            q_shallow_o,
                        ) = if lam1 >= lam2 {
                            (
                                s1,
                                end1,
                                s1_shared_is_left,
                                s1_away,
                                f_o1,
                                q1_o,
                                s2,
                                end2,
                                s2_shared_is_left,
                                s2_away,
                                f_o2,
                                q2_o,
                            )
                        } else {
                            (
                                s2,
                                end2,
                                s2_shared_is_left,
                                s2_away,
                                f_o2,
                                q2_o,
                                s1,
                                end1,
                                s1_shared_is_left,
                                s1_away,
                                f_o1,
                                q1_o,
                            )
                        };
                        let n_p_deep =
                            normalize(cross(sub(q_deep_o, q_s), deep_away)).ok_or_else(|| {
                                blend_refusal("degenerate deeper chamfer bevel plane")
                            })?;
                        let denom = dot(shallow_away, n_p_deep);
                        let denom_tol = 1.0e-9; // H-3: unit dot alignment
                        if denom.abs() < denom_tol {
                            return Err(blend_refusal(
                                "asymmetric chamfer bevel and shallow contact line are parallel",
                            ));
                        }
                        let t_m = dot(sub(q_s, q_shallow_o), n_p_deep) / denom;
                        if t_m <= tol {
                            return Err(blend_refusal(
                                "asymmetric chamfer miter intersection reversed along shallow edge",
                            ));
                        }
                        let q_m = add(q_shallow_o, scale(shallow_away, t_m));
                        let v_deep_o = solve_degenerate_chamfer_point(
                            q_deep_o,
                            &[f_o_deep, f_o_shallow],
                            v,
                            faces,
                            &mut pool,
                            &bands,
                            &mut worst_snap_eta,
                        );
                        let v_m = solve_degenerate_chamfer_point(
                            q_m,
                            &[f_o_shallow, f_shared],
                            v,
                            faces,
                            &mut pool,
                            &bands,
                            &mut worst_snap_eta,
                        );

                        // Order `[v_deep_o, v_m]` in `f_o_shallow`'s CCW boundary direction.
                        let lp = std::iter::once(&faces[f_o_shallow].outer)
                            .chain(faces[f_o_shallow].holes.iter())
                            .find(|lp| lp.contains(&v))
                            .ok_or_else(|| {
                                blend_refusal("miter vertex missing from shallow face loop")
                            })?;
                        let m = lp.len();
                        let pos = lp
                            .iter()
                            .position(|&x| x == v)
                            .ok_or_else(|| blend_refusal("miter vertex missing"))?;
                        let prev_dir = normalize(sub(pool[lp[(pos + m - 1) % m]], p_v))
                            .ok_or_else(|| blend_refusal("degenerate shallow face edge"))?;
                        let shallow_seq = if dot(prev_dir, d_other) >= dot(prev_dir, shallow_away) {
                            dedup_consecutive(vec![v_deep_o, v_m])
                        } else {
                            dedup_consecutive(vec![v_m, v_deep_o])
                        };

                        insert_unique_replacement(
                            &mut face_vert_replacements,
                            f_o_deep,
                            v,
                            vec![v_deep_o],
                        )?;
                        insert_unique_replacement(
                            &mut face_vert_replacements,
                            f_o_shallow,
                            v,
                            shallow_seq,
                        )?;

                        let deep_verts = if deep_shared_left {
                            dedup_consecutive(vec![v_s, v_m, v_deep_o])
                        } else {
                            dedup_consecutive(vec![v_deep_o, v_m, v_s])
                        };
                        let shallow_verts = if shallow_shared_left {
                            dedup_consecutive(vec![v_s, v_m])
                        } else {
                            dedup_consecutive(vec![v_m, v_s])
                        };
                        end_curves[deep_s][usize::from(deep_end)] = Some(EndCurve {
                            verts: deep_verts,
                            ctrl: None,
                        });
                        end_curves[shallow_s][usize::from(shallow_end)] = Some(EndCurve {
                            verts: shallow_verts,
                            ctrl: None,
                        });
                    }
                }
            }

            3 => {
                // ---- DEGREE 3: Rolling-Ball Spherical Corner / Chamfer Triangle (P5) ----
                let all_inc = faces_at_vertex
                    .get(&v)
                    .ok_or_else(|| blend_refusal("vertex missing from face incidence"))?;
                if all_inc.len() != 3 {
                    return Err(blend_refusal(
                        "degree-3 corner blend requires exactly 3 incident planar faces",
                    ));
                }
                let sigma0 = specs[incident[0].0].sigma;
                let sigma_tol = 1.0e-6; // H-3: unit convexity sign comparison
                for &(si, _) in incident {
                    if (specs[si].sigma - sigma0).abs() > sigma_tol {
                        return Err(blend_refusal(
                            "mixed convex/concave degree-3 corner is outside the admitted spherical corner class",
                        ));
                    }
                }
                let f_list: Vec<usize> = all_inc.iter().copied().collect();
                let mut normals = [[0.0; 3]; 3];
                for k in 0..3 {
                    let FaceCarrier::Plane { normal, .. } = faces[f_list[k]].carrier else {
                        return Err(blend_refusal("degree-3 corner face is not planar"));
                    };
                    normals[k] = normal;
                }
                // Order the 3 faces positively around the corner so `det(n0, n1, n2) > 0`.
                let mut f_ord = [f_list[0], f_list[1], f_list[2]];
                let mut n_ord = normals;
                if dot(n_ord[0], cross(n_ord[1], n_ord[2])) < 0.0 {
                    f_ord.swap(1, 2);
                    n_ord.swap(1, 2);
                }

                if kind.is_fillet() {
                    let r = kind.size();
                    let rhs = [-sigma0 * r, -sigma0 * r, -sigma0 * r];
                    let delta_c = solve_3x3(n_ord[0], n_ord[1], n_ord[2], rhs)
                        .ok_or_else(|| blend_refusal("coplanar normals at degree-3 corner"))?;
                    let center = add(p_v, delta_c);
                    let u_ord = [
                        scale(n_ord[0], sigma0),
                        scale(n_ord[1], sigma0),
                        scale(n_ord[2], sigma0),
                    ];
                    let t_pts = [
                        add(center, scale(u_ord[0], r)),
                        add(center, scale(u_ord[1], r)),
                        add(center, scale(u_ord[2], r)),
                    ];
                    let t_verts = [
                        push_v(&mut pool, t_pts[0]),
                        push_v(&mut pool, t_pts[1]),
                        push_v(&mut pool, t_pts[2]),
                    ];
                    for k in 0..3 {
                        insert_unique_replacement(
                            &mut face_vert_replacements,
                            f_ord[k],
                            v,
                            vec![t_verts[k]],
                        )?;
                    }

                    let mut pair_arcs: HashMap<(usize, usize), (Vec<usize>, [[f64; 3]; 3], f64)> =
                        HashMap::new();
                    for &(i, j) in &[(0usize, 1usize), (1, 2), (2, 0)] {
                        let a_ang = dot(u_ord[i], u_ord[j]).clamp(-1.0, 1.0).acos();
                        let wm = (0.5 * a_ang).cos();
                        let em = normalize(add(u_ord[i], u_ord[j]))
                            .ok_or_else(|| blend_refusal("antipodal normals at corner"))?;
                        let mid_ctrl = add(center, scale(em, r / wm));
                        let ctrl = [t_pts[i], mid_ctrl, t_pts[j]];
                        let mut arc_v = Vec::with_capacity(arc_chords + 1);
                        arc_v.push(t_verts[i]);
                        for k in 1..arc_chords {
                            let u = k as f64 / arc_chords as f64;
                            let pt = eval_rational_quad(ctrl[0], ctrl[1], ctrl[2], wm, u);
                            arc_v.push(push_v(&mut pool, pt));
                        }
                        arc_v.push(t_verts[j]);
                        pair_arcs.insert((f_ord[i], f_ord[j]), (arc_v.clone(), ctrl, wm));
                        let mut rev_v = arc_v;
                        rev_v.reverse();
                        pair_arcs.insert(
                            (f_ord[j], f_ord[i]),
                            (rev_v, [ctrl[2], ctrl[1], ctrl[0]], wm),
                        );
                    }

                    for &(si, is_end) in incident {
                        let sp = &specs[si];
                        let (arc_v, ctrl, wm) = pair_arcs
                            .get(&(sp.f_left, sp.f_right))
                            .cloned()
                            .ok_or_else(|| blend_refusal("degree-3 corner edge face mismatch"))?;
                        end_curves[si][usize::from(is_end)] = Some(EndCurve {
                            verts: arc_v,
                            ctrl: Some((ctrl, wm)),
                        });
                    }

                    let (a01, _, _) = &pair_arcs[&(f_ord[0], f_ord[1])];
                    let (a12, _, _) = &pair_arcs[&(f_ord[1], f_ord[2])];
                    let (a20, _, _) = &pair_arcs[&(f_ord[2], f_ord[0])];
                    let mut corner_loop: Vec<usize> = Vec::with_capacity(3 * arc_chords);
                    corner_loop.extend_from_slice(&a01[..arc_chords]);
                    corner_loop.extend_from_slice(&a12[..arc_chords]);
                    corner_loop.extend_from_slice(&a20[..arc_chords]);

                    let sph_net = if sigma0 > 0.0 {
                        build_spherical_corner_net(center, r, u_ord, &corner_loop, &pool)
                    } else {
                        let mut rev_pts: Vec<[f64; 3]> = Vec::with_capacity(corner_loop.len());
                        rev_pts.push(pool[corner_loop[0]]);
                        for &vi in corner_loop[1..].iter().rev() {
                            rev_pts.push(pool[vi]);
                        }
                        build_spherical_triangle_net(
                            center,
                            r,
                            [u_ord[0], u_ord[2], u_ord[1]],
                            &rev_pts,
                        )
                        .and_then(|net| net.reversed_loop(true))
                    };
                    let fid = hash_authored_face(table.revision(), b"sph_corner", v as u64);
                    extra_corner_faces.push(FacePatchSpec {
                        id: fid,
                        group_id: fid,
                        carrier: FaceCarrier::Sphere {
                            center,
                            radius: r,
                            outward_radial: sigma0 > 0.0,
                            net: sph_net,
                        },
                        outer: corner_loop,
                        holes: Vec::new(),
                        provenance: None,
                    });
                } else {
                    // 3-way Chamfer Corner: exact planar triangle (T0, T1, T2)!
                    let mut t_pts = [[0.0; 3]; 3];
                    for k in 0..3 {
                        let fk = f_ord[k];
                        let mut lines: Vec<([f64; 3], [f64; 3])> = Vec::new();
                        for &(si, _) in incident {
                            let sp = &specs[si];
                            if sp.f_left == fk {
                                lines.push((
                                    add(p_v, scale(sp.u_left, sp.setback_left)),
                                    sp.tangent,
                                ));
                            } else if sp.f_right == fk {
                                lines.push((
                                    add(p_v, scale(sp.u_right, sp.setback_right)),
                                    sp.tangent,
                                ));
                            }
                        }
                        if lines.len() != 2 {
                            return Err(blend_refusal("degree-3 chamfer face incidence mismatch"));
                        }
                        t_pts[k] = intersect_coplanar_lines(
                            lines[0].0, lines[0].1, lines[1].0, lines[1].1,
                        )
                        .ok_or_else(|| blend_refusal("degree-3 chamfer contact lines parallel"))?;
                    }
                    let t_verts = [
                        solve_degenerate_chamfer_point(
                            t_pts[0],
                            &[f_ord[0]],
                            v,
                            faces,
                            &mut pool,
                            &bands,
                            &mut worst_snap_eta,
                        ),
                        solve_degenerate_chamfer_point(
                            t_pts[1],
                            &[f_ord[1]],
                            v,
                            faces,
                            &mut pool,
                            &bands,
                            &mut worst_snap_eta,
                        ),
                        solve_degenerate_chamfer_point(
                            t_pts[2],
                            &[f_ord[2]],
                            v,
                            faces,
                            &mut pool,
                            &bands,
                            &mut worst_snap_eta,
                        ),
                    ];
                    for k in 0..3 {
                        insert_unique_replacement(
                            &mut face_vert_replacements,
                            f_ord[k],
                            v,
                            vec![t_verts[k]],
                        )?;
                    }
                    let face_to_vert = |f_idx: usize| -> Result<usize, Cause> {
                        for k in 0..3 {
                            if f_ord[k] == f_idx {
                                return Ok(t_verts[k]);
                            }
                        }
                        Err(blend_refusal("degree-3 chamfer face lookup failed"))
                    };
                    for &(si, is_end) in incident {
                        let sp = &specs[si];
                        let vl = face_to_vert(sp.f_left)?;
                        let vr = face_to_vert(sp.f_right)?;
                        end_curves[si][usize::from(is_end)] = Some(EndCurve {
                            verts: dedup_consecutive(vec![vl, vr]),
                            ctrl: None,
                        });
                    }
                    let cn = normalize(cross(sub(t_pts[1], t_pts[0]), sub(t_pts[2], t_pts[0])))
                        .ok_or_else(|| blend_refusal("degenerate 3-way chamfer corner triangle"))?;
                    if dot(cn, add(add(n_ord[0], n_ord[1]), n_ord[2])) <= 0.0 {
                        return Err(blend_overrun_refusal(
                            "3-way chamfer corner triangle inverted (overrun)",
                        ));
                    }
                    let (cu, cv) = plane_basis(cn);
                    let fid = hash_authored_face(table.revision(), b"chm_corner", v as u64);
                    extra_corner_faces.push(FacePatchSpec {
                        id: fid,
                        group_id: fid,
                        carrier: FaceCarrier::Plane {
                            origin: t_pts[0],
                            normal: cn,
                            u_axis: cu,
                            v_axis: cv,
                        },
                        outer: vec![t_verts[0], t_verts[1], t_verts[2]],
                        holes: Vec::new(),
                        provenance: None,
                    });
                }
            }

            n if n >= 4 && kind.is_fillet() => {
                let all_inc = faces_at_vertex
                    .get(&v)
                    .ok_or_else(|| blend_refusal("vertex missing from face incidence"))?;
                if all_inc.len() != n {
                    return Err(blend_refusal(
                        "setback corner requires every edge at the vertex to be blended",
                    ));
                }
                let sigma0 = specs[incident[0].0].sigma;
                let sigma_tol = 1.0e-6; // H-3: unit convexity sign comparison
                if incident
                    .iter()
                    .any(|&(si, _)| (specs[si].sigma - sigma0).abs() > sigma_tol)
                {
                    return Err(blend_refusal(
                        "mixed convex/concave degree>=4 corner is outside the admitted class",
                    ));
                }

                // Order the `n` planar faces cyclically (CCW around `outward = normalize(sum n_k)`).
                let f_unsorted: Vec<usize> = all_inc.iter().copied().collect();
                let mut n_sum = [0.0; 3];
                for &fi in &f_unsorted {
                    let FaceCarrier::Plane { normal, .. } = faces[fi].carrier else {
                        return Err(blend_refusal("degree>=4 corner face is not planar"));
                    };
                    n_sum = add(n_sum, normal);
                }
                let outward_dir = normalize(n_sum)
                    .ok_or_else(|| blend_refusal("degree>=4 corner face normals cancel"))?;
                let (e_u, e_v) = plane_basis(outward_dir);
                let mut f_angle_list: Vec<(f64, usize, [f64; 3])> = f_unsorted
                    .iter()
                    .filter_map(|&fi| {
                        let FaceCarrier::Plane { normal, .. } = faces[fi].carrier else {
                            return None;
                        };
                        let ang = dot(normal, e_v).atan2(dot(normal, e_u));
                        Some((ang, fi, normal))
                    })
                    .collect();
                f_angle_list.sort_by(|a, b| a.0.total_cmp(&b.0));
                let f_ord: Vec<usize> = f_angle_list.iter().map(|x| x.1).collect();
                let n_ord: Vec<[f64; 3]> = f_angle_list.iter().map(|x| x.2).collect();

                let r = kind.size();
                // (1) Check for an exact co-spherical rolling ball tangent to all `n` planes
                //     (`fillet/octahedron-all-edges`).
                let mut best_tri: Option<(f64, usize, usize, usize)> = None;
                for a in 0..n {
                    for b in (a + 1)..n {
                        for c in (b + 1)..n {
                            let d = dot(n_ord[a], cross(n_ord[b], n_ord[c])).abs();
                            if best_tri.is_none_or(|(bd, ..)| d > bd) {
                                best_tri = Some((d, a, b, c));
                            }
                        }
                    }
                }
                let cospherical_center = best_tri.and_then(|(det_abs, a, b, c)| {
                    let det_tol = 1.0e-12; // H-3: unit normal triple-product determinant
                    if det_abs < det_tol {
                        return None;
                    }
                    let rhs = [-sigma0 * r, -sigma0 * r, -sigma0 * r];
                    let dc = solve_3x3(n_ord[a], n_ord[b], n_ord[c], rhs)?;
                    let c_tol = bands.exact.max(1.0e-9 * bands.feature_span.max(1.0e-12)); // H-3: scaled plane residual
                    if n_ord
                        .iter()
                        .all(|&nk| (dot(nk, dc) + sigma0 * r).abs() <= c_tol)
                    {
                        Some(add(p_v, dc))
                    } else {
                        None
                    }
                });

                if let Some(center) = cospherical_center {
                    let u_ord: Vec<[f64; 3]> = n_ord.iter().map(|&nk| scale(nk, sigma0)).collect();
                    let t_pts: Vec<[f64; 3]> =
                        u_ord.iter().map(|&uk| add(center, scale(uk, r))).collect();
                    let t_verts: Vec<usize> =
                        t_pts.iter().map(|&tp| push_v(&mut pool, tp)).collect();
                    for k in 0..n {
                        insert_unique_replacement(
                            &mut face_vert_replacements,
                            f_ord[k],
                            v,
                            vec![t_verts[k]],
                        )?;
                    }
                    let u_pole = scale(outward_dir, sigma0);
                    let p_pole = add(center, scale(u_pole, r));
                    let v_pole = push_v(&mut pool, p_pole);

                    let make_great_arc = |ua: [f64; 3],
                                          ta: [f64; 3],
                                          va: usize,
                                          ub: [f64; 3],
                                          tb: [f64; 3],
                                          vb: usize,
                                          pool: &mut Vec<[f64; 3]>|
                     -> Result<(Vec<usize>, [[f64; 3]; 3], f64), Cause> {
                        let ang = dot(ua, ub).clamp(-1.0, 1.0).acos();
                        let wm = (0.5 * ang).cos();
                        let em = normalize(add(ua, ub))
                            .ok_or_else(|| blend_refusal("antipodal normals at corner"))?;
                        let mid = add(center, scale(em, r / wm));
                        let ctrl = [ta, mid, tb];
                        let mut vs = Vec::with_capacity(arc_chords + 1);
                        vs.push(va);
                        for m in 1..arc_chords {
                            let u = m as f64 / arc_chords as f64;
                            vs.push(push_v(pool, eval_rational_quad(ctrl[0], ctrl[1], ctrl[2], wm, u)));
                        }
                        vs.push(vb);
                        Ok((vs, ctrl, wm))
                    };

                    let mut rim_arcs: BTreeMap<(usize, usize), (Vec<usize>, [[f64; 3]; 3], f64)> =
                        BTreeMap::new();
                    let mut spoke_arcs: Vec<Vec<usize>> = Vec::with_capacity(n);
                    for k in 0..n {
                        let kn = (k + 1) % n;
                        let (arc_v, ctrl, wm) = make_great_arc(
                            u_ord[k],
                            t_pts[k],
                            t_verts[k],
                            u_ord[kn],
                            t_pts[kn],
                            t_verts[kn],
                            &mut pool,
                        )?;
                        rim_arcs.insert((f_ord[k], f_ord[kn]), (arc_v.clone(), ctrl, wm));
                        let mut rev_v = arc_v;
                        rev_v.reverse();
                        rim_arcs.insert(
                            (f_ord[kn], f_ord[k]),
                            (rev_v, [ctrl[2], ctrl[1], ctrl[0]], wm),
                        );
                        let (sp_v, _, _) = make_great_arc(
                            u_pole, p_pole, v_pole, u_ord[k], t_pts[k], t_verts[k], &mut pool,
                        )?;
                        spoke_arcs.push(sp_v);
                    }
                    for &(si, is_end) in incident {
                        let sp = &specs[si];
                        let (arc_v, ctrl, wm) = rim_arcs
                            .get(&(sp.f_left, sp.f_right))
                            .cloned()
                            .ok_or_else(|| {
                                blend_refusal("cospherical corner edge face mismatch")
                            })?;
                        end_curves[si][usize::from(is_end)] = Some(EndCurve {
                            verts: arc_v,
                            ctrl: Some((ctrl, wm)),
                        });
                    }
                    let sph_gid = hash_authored_face(table.revision(), b"sph_cap_grp", v as u64);
                    for k in 0..n {
                        let kn = (k + 1) % n;
                        let (rim_k, _, _) = &rim_arcs[&(f_ord[k], f_ord[kn])];
                        let sp_k = &spoke_arcs[k];
                        let sp_kn = &spoke_arcs[kn];
                        let mut tri_loop = Vec::with_capacity(3 * arc_chords);
                        tri_loop.extend_from_slice(&sp_k[..arc_chords]);
                        tri_loop.extend_from_slice(&rim_k[..arc_chords]);
                        for &sv in sp_kn[1..=arc_chords].iter().rev() {
                            tri_loop.push(sv);
                        }
                        let sph_net = if sigma0 > 0.0 {
                            let pts: Vec<[f64; 3]> = tri_loop.iter().map(|&vi| pool[vi]).collect();
                            build_spherical_triangle_net(
                                center,
                                r,
                                [u_pole, u_ord[k], u_ord[kn]],
                                &pts,
                            )
                        } else {
                            let mut rev_pts = Vec::with_capacity(tri_loop.len());
                            rev_pts.push(pool[tri_loop[0]]);
                            for &vi in tri_loop[1..].iter().rev() {
                                rev_pts.push(pool[vi]);
                            }
                            build_spherical_triangle_net(
                                center,
                                r,
                                [u_pole, u_ord[kn], u_ord[k]],
                                &rev_pts,
                            )
                            .and_then(|net| net.reversed_loop(true))
                        };
                        let fid = hash_authored_face(
                            table.revision(),
                            b"sph_cap_tri",
                            ((v as u64) << 8) | k as u64,
                        );
                        extra_corner_faces.push(FacePatchSpec {
                            id: fid,
                            group_id: sph_gid,
                            carrier: FaceCarrier::Sphere {
                                center,
                                radius: r,
                                outward_radial: sigma0 > 0.0,
                                net: sph_net,
                            },
                            outer: tri_loop,
                            holes: Vec::new(),
                            provenance: None,
                        });
                    }
                    continue;
                }

                // (2) Degree-4 hip-roof ridge decomposition (`fillet/rectangular-pyramid-all-edges`).
                if n == 4 && sigma0 > 0.0 {
                    let try_ridge_pair = |base_k: usize| -> Option<(
                        [f64; 3],
                        [f64; 3],
                        usize,
                        usize,
                        usize,
                        usize,
                    )> {
                        let k0 = base_k;
                        let k1 = (base_k + 1) % 4;
                        let k2 = (base_k + 2) % 4;
                        let k3 = (base_k + 3) % 4;
                        let dc_a = solve_3x3(n_ord[k0], n_ord[k1], n_ord[k3], [-r, -r, -r])?;
                        let dc_b = solve_3x3(n_ord[k2], n_ord[k3], n_ord[k1], [-r, -r, -r])?;
                        if dot(n_ord[k2], dc_a) >= -r - bands.exact
                            || dot(n_ord[k0], dc_b) >= -r - bands.exact
                        {
                            return None;
                        }
                        let ca = add(p_v, dc_a);
                        let cb = add(p_v, dc_b);
                        if norm(sub(cb, ca)) <= bands.identity {
                            return None;
                        }
                        Some((ca, cb, k0, k1, k2, k3))
                    };
                    if let Some((ca, cb, k0, k1, k2, k3)) =
                        try_ridge_pair(0).or_else(|| try_ridge_pair(1))
                    {
                        let (f0, f1, f2, f3) = (f_ord[k0], f_ord[k1], f_ord[k2], f_ord[k3]);
                        let (n0, n1, n2, n3) = (n_ord[k0], n_ord[k1], n_ord[k2], n_ord[k3]);
                        let ta0 = add(ca, scale(n0, r));
                        let ta1 = add(ca, scale(n1, r));
                        let ta3 = add(ca, scale(n3, r));
                        let tb2 = add(cb, scale(n2, r));
                        let tb3 = add(cb, scale(n3, r));
                        let tb1 = add(cb, scale(n1, r));
                        let va0 = push_v(&mut pool, ta0);
                        let va1 = push_v(&mut pool, ta1);
                        let va3 = push_v(&mut pool, ta3);
                        let vb2 = push_v(&mut pool, tb2);
                        let vb3 = push_v(&mut pool, tb3);
                        let vb1 = push_v(&mut pool, tb1);

                        let order_pair_on_face =
                            |fi: usize, va: usize, vb: usize| -> Result<Vec<usize>, Cause> {
                                let lp = std::iter::once(&faces[fi].outer)
                                    .chain(faces[fi].holes.iter())
                                    .find(|lp| lp.contains(&v))
                                    .ok_or_else(|| blend_refusal("ridge face missing corner"))?;
                                let m = lp.len();
                                let pos = lp
                                    .iter()
                                    .position(|&x| x == v)
                                    .ok_or_else(|| blend_refusal("ridge corner missing"))?;
                                let prev_dir = normalize(sub(pool[lp[(pos + m - 1) % m]], p_v))
                                    .ok_or_else(|| blend_refusal("degenerate ridge face edge"))?;
                                let da = normalize(sub(pool[va], p_v)).unwrap_or([0.0; 3]);
                                let db = normalize(sub(pool[vb], p_v)).unwrap_or([0.0; 3]);
                                Ok(if dot(prev_dir, da) >= dot(prev_dir, db) {
                                    vec![va, vb]
                                } else {
                                    vec![vb, va]
                                })
                            };

                        insert_unique_replacement(&mut face_vert_replacements, f0, v, vec![va0])?;
                        insert_unique_replacement(&mut face_vert_replacements, f2, v, vec![vb2])?;
                        insert_unique_replacement(
                            &mut face_vert_replacements,
                            f1,
                            v,
                            order_pair_on_face(f1, va1, vb1)?,
                        )?;
                        insert_unique_replacement(
                            &mut face_vert_replacements,
                            f3,
                            v,
                            order_pair_on_face(f3, va3, vb3)?,
                        )?;

                        let mut build_arc = |c_pt: [f64; 3],
                                             na: [f64; 3],
                                             pa: [f64; 3],
                                             va: usize,
                                             nb: [f64; 3],
                                             pb: [f64; 3],
                                             vb: usize|
                         -> Result<(Vec<usize>, [[f64; 3]; 3], f64), Cause> {
                            let ang = dot(na, nb).clamp(-1.0, 1.0).acos();
                            let wm = (0.5 * ang).cos();
                            let em = normalize(add(na, nb))
                                .ok_or_else(|| blend_refusal("antipodal ridge normals"))?;
                            let ctrl = [pa, add(c_pt, scale(em, r / wm)), pb];
                            let mut vs = Vec::with_capacity(arc_chords + 1);
                            vs.push(va);
                            for m in 1..arc_chords {
                                let u = m as f64 / arc_chords as f64;
                                vs.push(push_v(
                                    &mut pool,
                                    eval_rational_quad(ctrl[0], ctrl[1], ctrl[2], wm, u),
                                ));
                            }
                            vs.push(vb);
                            Ok((vs, ctrl, wm))
                        };

                        let mut edge_arcs: BTreeMap<
                            (usize, usize),
                            (Vec<usize>, [[f64; 3]; 3], f64),
                        > = BTreeMap::new();
                        let mut add_pair =
                            |fa: usize, fb: usize, arc: (Vec<usize>, [[f64; 3]; 3], f64)| {
                                let mut rev = arc.0.clone();
                                rev.reverse();
                                let rev_ctrl = [arc.1[2], arc.1[1], arc.1[0]];
                                let wm = arc.2;
                                edge_arcs.insert((fa, fb), arc);
                                edge_arcs.insert((fb, fa), (rev, rev_ctrl, wm));
                            };
                        let arc_a01 = build_arc(ca, n0, ta0, va0, n1, ta1, va1)?;
                        let arc_a13 = build_arc(ca, n1, ta1, va1, n3, ta3, va3)?;
                        let arc_a30 = build_arc(ca, n3, ta3, va3, n0, ta0, va0)?;
                        add_pair(f0, f1, arc_a01.clone());
                        add_pair(f3, f0, arc_a30.clone());
                        let arc_b23 = build_arc(cb, n2, tb2, vb2, n3, tb3, vb3)?;
                        let arc_b31 = build_arc(cb, n3, tb3, vb3, n1, tb1, vb1)?;
                        let arc_b12 = build_arc(cb, n1, tb1, vb1, n2, tb2, vb2)?;
                        add_pair(f2, f3, arc_b23.clone());
                        add_pair(f1, f2, arc_b12.clone());

                        for &(si, is_end) in incident {
                            let sp = &specs[si];
                            let (arc_v, ctrl, wm) = edge_arcs
                                .get(&(sp.f_left, sp.f_right))
                                .cloned()
                                .ok_or_else(|| blend_refusal("ridge corner edge mismatch"))?;
                            end_curves[si][usize::from(is_end)] = Some(EndCurve {
                                verts: arc_v,
                                ctrl: Some((ctrl, wm)),
                            });
                        }

                        // Spherical triangle A (`f0, f1, f3`).
                        let mut loop_a = Vec::with_capacity(3 * arc_chords);
                        loop_a.extend_from_slice(&arc_a01.0[..arc_chords]);
                        loop_a.extend_from_slice(&arc_a13.0[..arc_chords]);
                        loop_a.extend_from_slice(&arc_a30.0[..arc_chords]);
                        let sph_a_net =
                            build_spherical_corner_net(ca, r, [n0, n1, n3], &loop_a, &pool);
                        let fid_a = hash_authored_face(table.revision(), b"ridge_sph_a", v as u64);
                        extra_corner_faces.push(FacePatchSpec {
                            id: fid_a,
                            group_id: fid_a,
                            carrier: FaceCarrier::Sphere {
                                center: ca,
                                radius: r,
                                outward_radial: true,
                                net: sph_a_net,
                            },
                            outer: loop_a,
                            holes: Vec::new(),
                            provenance: None,
                        });

                        // Spherical triangle B (`f2, f3, f1`).
                        let mut loop_b = Vec::with_capacity(3 * arc_chords);
                        loop_b.extend_from_slice(&arc_b23.0[..arc_chords]);
                        loop_b.extend_from_slice(&arc_b31.0[..arc_chords]);
                        loop_b.extend_from_slice(&arc_b12.0[..arc_chords]);
                        let sph_b_net =
                            build_spherical_corner_net(cb, r, [n2, n3, n1], &loop_b, &pool);
                        let fid_b = hash_authored_face(table.revision(), b"ridge_sph_b", v as u64);
                        extra_corner_faces.push(FacePatchSpec {
                            id: fid_b,
                            group_id: fid_b,
                            carrier: FaceCarrier::Sphere {
                                center: cb,
                                radius: r,
                                outward_radial: true,
                                net: sph_b_net,
                            },
                            outer: loop_b,
                            holes: Vec::new(),
                            provenance: None,
                        });

                        // Ridge cylinder connecting `arc_a13` reversed (`ta3 -> ta1`) to `arc_b31` reversed (`tb1 -> tb3`).
                        let mut ridge_loop = Vec::with_capacity(2 * (arc_chords + 1));
                        for &rv in arc_a13.0.iter().rev() {
                            ridge_loop.push(rv);
                        }
                        for &rv in arc_b31.0.iter().rev() {
                            ridge_loop.push(rv);
                        }
                        ridge_loop = dedup_consecutive_cycle(ridge_loop);
                        let c_start_ridge = [arc_a13.1[2], arc_a13.1[1], arc_a13.1[0]];
                        let c_end_ridge = arc_b31.1;
                        let ridge_net =
                            build_ruled_arc_net(c_start_ridge, c_end_ridge, arc_a13.2, arc_chords)
                                .ok_or_else(|| {
                                    blend_refusal("failed to author ridge cylinder net")
                                })?;
                        let ridge_axis = normalize(sub(cb, ca))
                            .ok_or_else(|| blend_refusal("degenerate ridge cylinder axis"))?;
                        let fid_r = hash_authored_face(table.revision(), b"ridge_cyl", v as u64);
                        extra_corner_faces.push(FacePatchSpec {
                            id: fid_r,
                            group_id: fid_r,
                            carrier: FaceCarrier::Cylinder {
                                origin: ca,
                                axis: ridge_axis,
                                radius: r,
                                outward_radial: true,
                                net: Some(ridge_net),
                            },
                            outer: ridge_loop,
                            holes: Vec::new(),
                            provenance: None,
                        });
                        continue;
                    }
                }

                // (3) Fallback: general convex setback corner.
                if sigma0 < 0.0 {
                    return Err(blend_refusal(
                        "concave setback corner is outside the admitted class",
                    ));
                }
                // ---- DEGREE >= 4: Setback Corner ----
                // Each incident edge's direction away from the corner.
                let away: Vec<[f64; 3]> = incident
                    .iter()
                    .map(|&(si, is_end)| {
                        if is_end {
                            neg(specs[si].tangent)
                        } else {
                            specs[si].tangent
                        }
                    })
                    .collect();
                // The spring line of incident edge `k` on face `f` (its point
                // beside the corner), when `f` is one of its supports.
                let spring_line = |k: usize, f: usize| -> Option<[f64; 3]> {
                    let sp = &specs[incident[k].0];
                    if sp.f_left == f {
                        Some(add(p_v, scale(sp.u_left, sp.setback_left)))
                    } else if sp.f_right == f {
                        Some(add(p_v, scale(sp.u_right, sp.setback_right)))
                    } else {
                        None
                    }
                };
                let pair_on = |f: usize| -> Result<(usize, usize), Cause> {
                    let on: Vec<usize> = (0..n).filter(|&k| spring_line(k, f).is_some()).collect();
                    match on.as_slice() {
                        [a, b] => Ok((*a, *b)),
                        _ => Err(blend_refusal(
                            "setback corner face does not border exactly two blended edges",
                        )),
                    }
                };
                // The cut of each fillet lies past the point where its springs
                // meet its neighbours' on either support face.
                let mut reach: Vec<f64> = incident
                    .iter()
                    .map(|&(si, _)| specs[si].setback_left.max(specs[si].setback_right))
                    .collect();
                for &f in all_inc {
                    let (a, b) = pair_on(f)?;
                    let pa = spring_line(a, f).ok_or_else(|| blend_refusal("no spring line"))?;
                    let pb = spring_line(b, f).ok_or_else(|| blend_refusal("no spring line"))?;
                    let x = intersect_coplanar_lines(pa, away[a], pb, away[b])
                        .ok_or_else(|| blend_refusal("setback corner springs are parallel"))?;
                    for k in [a, b] {
                        reach[k] = reach[k].max(dot(sub(x, p_v), away[k]));
                    }
                }
                let cut: Vec<f64> = reach.iter().map(|r| SETBACK_ADVANCE * r).collect();
                // The fillet section arcs at the cuts (left to right contact).
                let mut arcs: Vec<(Vec<usize>, [[f64; 3]; 3], f64)> = Vec::with_capacity(n);
                for k in 0..n {
                    let (si, is_end) = incident[k];
                    let sp = &specs[si];
                    let at = add(p_v, scale(away[k], cut[k]));
                    let (ctrl, wm) = sp
                        .section_arc_ctrl(at)
                        .ok_or_else(|| blend_refusal("setback arc dihedral too sharp"))?;
                    let mut vs = Vec::with_capacity(arc_chords + 1);
                    for m in 0..=arc_chords {
                        let u = m as f64 / arc_chords as f64;
                        let pt = if m == 0 {
                            ctrl[0]
                        } else if m == arc_chords {
                            ctrl[2]
                        } else {
                            eval_rational_quad(ctrl[0], ctrl[1], ctrl[2], wm, u)
                        };
                        vs.push(push_v(&mut pool, pt));
                    }
                    end_curves[si][usize::from(is_end)] = Some(EndCurve {
                        verts: vs.clone(),
                        ctrl: Some((ctrl, wm)),
                    });
                    arcs.push((vs, ctrl, wm));
                }
                let spring_vertex = |k: usize, f: usize| -> usize {
                    let vs = &arcs[k].0;
                    if specs[incident[k].0].f_left == f {
                        vs[0]
                    } else {
                        vs[vs.len() - 1]
                    }
                };
                // Each face takes the chord between its two springs in place
                // of the corner, in its own loop order.
                for &f in all_inc {
                    let (a, b) = pair_on(f)?;
                    let lp = std::iter::once(&faces[f].outer)
                        .chain(faces[f].holes.iter())
                        .find(|lp| lp.contains(&v))
                        .ok_or_else(|| blend_refusal("corner missing from its face loop"))?;
                    let m = lp.len();
                    let pos = lp
                        .iter()
                        .position(|&x| x == v)
                        .ok_or_else(|| blend_refusal("corner missing from its face loop"))?;
                    let prev = normalize(sub(pool[lp[(pos + m - 1) % m]], p_v))
                        .ok_or_else(|| blend_refusal("degenerate corner face edge"))?;
                    let (first, second) = if dot(prev, away[a]) >= dot(prev, away[b]) {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    insert_unique_replacement(
                        &mut face_vert_replacements,
                        f,
                        v,
                        vec![spring_vertex(first, f), spring_vertex(second, f)],
                    )?;
                }
                // The 2n rim: each cut arc against its fillet's traversal,
                // then the chord on the face it ends on.
                let end_face = |k: usize| {
                    let sp = &specs[incident[k].0];
                    if incident[k].1 {
                        sp.f_right
                    } else {
                        sp.f_left
                    }
                };
                let start_face = |k: usize| {
                    let sp = &specs[incident[k].0];
                    if incident[k].1 {
                        sp.f_left
                    } else {
                        sp.f_right
                    }
                };
                let mut order = vec![0usize];
                loop {
                    let k = order[order.len() - 1];
                    let f = end_face(k);
                    let (a, b) = pair_on(f)?;
                    let j = if a == k { b } else { a };
                    if start_face(j) != f {
                        return Err(blend_refusal(
                            "setback corner rim is not consistently oriented",
                        ));
                    }
                    if j == order[0] {
                        break;
                    }
                    if order.contains(&j) || order.len() >= n {
                        return Err(blend_refusal("setback corner rim is not one cycle"));
                    }
                    order.push(j);
                }
                if order.len() != n {
                    return Err(blend_refusal("setback corner rim is not one cycle"));
                }
                // The corner advance: the largest fraction of each cut (in a
                // fixed halving sequence) that keeps every hub rail beside a
                // face chord at least half the chord's length along it, so
                // no rail turns back against its chord.
                let oriented_end = |k: usize, last: bool| {
                    let c = &arcs[k].1;
                    match (incident[k].1, last) {
                        (true, true) | (false, false) => c[2],
                        (true, false) | (false, true) => c[0],
                    }
                };
                let lambda = SETBACK_ADVANCE_FRACTIONS
                    .iter()
                    .copied()
                    .find(|&lambda| {
                        (0..n).all(|idx| {
                            let (k, j) = (order[idx], order[(idx + 1) % n]);
                            let (a, b) = (oriented_end(k, true), oriented_end(j, false));
                            let ha = add(a, scale(away[k], -lambda * cut[k]));
                            let hb = add(b, scale(away[j], -lambda * cut[j]));
                            let chord = sub(b, a);
                            dot(sub(hb, ha), chord) >= 0.5 * dot(chord, chord)
                        })
                    })
                    .ok_or_else(|| {
                        blend_refusal("setback corner chords are too short for a corner advance")
                    })?;
                let mut rim: Vec<SetbackArc> = Vec::with_capacity(2 * n);
                for (idx, &k) in order.iter().enumerate() {
                    let j = order[(idx + 1) % n];
                    let (vs, ctrl, wm) = &arcs[k];
                    let (verts_k, ctrl_k) = if incident[k].1 {
                        (vs.clone(), *ctrl)
                    } else {
                        (
                            vs.iter().rev().copied().collect::<Vec<_>>(),
                            [ctrl[2], ctrl[1], ctrl[0]],
                        )
                    };
                    let advance_k = scale(away[k], -lambda * cut[k]);
                    let advance_j = scale(away[j], -lambda * cut[j]);
                    let end = *verts_k
                        .last()
                        .ok_or_else(|| blend_refusal("empty setback arc"))?;
                    let vs_j = &arcs[j].0;
                    let next_start = if incident[j].1 {
                        vs_j[0]
                    } else {
                        vs_j[vs_j.len() - 1]
                    };
                    rim.push(SetbackArc::Profile {
                        verts: verts_k,
                        ctrl: ctrl_k,
                        wm: *wm,
                        advance: advance_k,
                    });
                    rim.push(SetbackArc::Spring {
                        from: end,
                        to: next_start,
                        advance: (advance_k, advance_j),
                    });
                }
                let normal_sum =
                    all_inc
                        .iter()
                        .try_fold([0.0; 3], |acc, &f| match faces[f].carrier {
                            FaceCarrier::Plane { normal, .. } => Ok(add(acc, normal)),
                            _ => Err(blend_refusal("setback corner face is not planar")),
                        })?;
                let outward = normalize(normal_sum)
                    .ok_or_else(|| blend_refusal("setback corner faces cancel"))?;
                let pieces = setback_pieces(
                    &rim,
                    &mut |p| push_v(&mut pool, p),
                    outward,
                    bands.feature_span,
                )?;
                for (piece, (net, outer)) in pieces.into_iter().enumerate() {
                    let fid = hash_authored_face(
                        table.revision(),
                        b"setback",
                        ((v as u64) << 8) | piece as u64,
                    );
                    extra_corner_faces.push(FacePatchSpec {
                        id: fid,
                        group_id: fid,
                        carrier: FaceCarrier::Rational { net },
                        outer,
                        holes: Vec::new(),
                        provenance: None,
                    });
                }
            }

            n if n >= 4 && !kind.is_fillet() => {
                // ---- DEGREE >= 4: Coplanar Chamfer Bevel N-Gon (`chamfer/octahedron-all-edges`) ----
                let all_inc = faces_at_vertex
                    .get(&v)
                    .ok_or_else(|| blend_refusal("vertex missing from face incidence"))?;
                if all_inc.len() != n {
                    return Err(blend_refusal(
                        "degree>=4 chamfer corner requires every edge at the vertex to be chamfered",
                    ));
                }
                let f_unsorted: Vec<usize> = all_inc.iter().copied().collect();
                let mut n_sum = [0.0; 3];
                for &fi in &f_unsorted {
                    let FaceCarrier::Plane { normal, .. } = faces[fi].carrier else {
                        return Err(blend_refusal("degree>=4 chamfer face is not planar"));
                    };
                    n_sum = add(n_sum, normal);
                }
                let outward_dir = normalize(n_sum)
                    .ok_or_else(|| blend_refusal("degree>=4 chamfer face normals cancel"))?;
                let (e_u, e_v) = plane_basis(outward_dir);
                let mut f_angle_list: Vec<(f64, usize, [f64; 3])> = f_unsorted
                    .iter()
                    .filter_map(|&fi| {
                        let FaceCarrier::Plane { normal, .. } = faces[fi].carrier else {
                            return None;
                        };
                        let ang = dot(normal, e_v).atan2(dot(normal, e_u));
                        Some((ang, fi, normal))
                    })
                    .collect();
                f_angle_list.sort_by(|a, b| a.0.total_cmp(&b.0));
                let f_ord: Vec<usize> = f_angle_list.iter().map(|x| x.1).collect();

                let mut t_pts = Vec::with_capacity(n);
                for &fk in &f_ord {
                    let mut lines: Vec<([f64; 3], [f64; 3])> = Vec::new();
                    for &(si, _) in incident {
                        let sp = &specs[si];
                        if sp.f_left == fk {
                            lines.push((add(p_v, scale(sp.u_left, sp.setback_left)), sp.tangent));
                        } else if sp.f_right == fk {
                            lines.push((add(p_v, scale(sp.u_right, sp.setback_right)), sp.tangent));
                        }
                    }
                    if lines.len() != 2 {
                        return Err(blend_refusal("degree>=4 chamfer face incidence mismatch"));
                    }
                    t_pts.push(
                        intersect_coplanar_lines(lines[0].0, lines[0].1, lines[1].0, lines[1].1)
                            .ok_or_else(|| {
                                blend_refusal("degree>=4 chamfer contact lines parallel")
                            })?,
                    );
                }
                let mut poly_n = [0.0; 3];
                for k in 0..n {
                    let a = t_pts[k];
                    let b = t_pts[(k + 1) % n];
                    poly_n[0] += (a[1] - b[1]) * (a[2] + b[2]);
                    poly_n[1] += (a[2] - b[2]) * (a[0] + b[0]);
                    poly_n[2] += (a[0] - b[0]) * (a[1] + b[1]);
                }
                let cn = normalize(poly_n)
                    .ok_or_else(|| blend_refusal("degenerate degree>=4 chamfer bevel polygon"))?;
                if dot(cn, outward_dir) <= 0.0 {
                    return Err(blend_overrun_refusal(
                        "degree>=4 chamfer bevel polygon inverted (overrun)",
                    ));
                }
                let plane_tol = bands.exact.max(1.0e-8 * bands.feature_span.max(1.0e-12)); // H-3: scaled coplanarity tolerance
                if t_pts
                    .iter()
                    .any(|&tp| dot(sub(tp, t_pts[0]), cn).abs() > plane_tol)
                {
                    return Err(blend_refusal(
                        "non-coplanar degree>=4 chamfer corner is outside admitted class",
                    ));
                }
                let mut t_verts = Vec::with_capacity(n);
                for k in 0..n {
                    let tv = solve_degenerate_chamfer_point(
                        t_pts[k],
                        &[f_ord[k]],
                        v,
                        faces,
                        &mut pool,
                        &bands,
                        &mut worst_snap_eta,
                    );
                    t_verts.push(tv);
                    insert_unique_replacement(&mut face_vert_replacements, f_ord[k], v, vec![tv])?;
                }
                for &(si, is_end) in incident {
                    let sp = &specs[si];
                    let vl = f_ord
                        .iter()
                        .position(|&fi| fi == sp.f_left)
                        .map(|k| t_verts[k])
                        .ok_or_else(|| blend_refusal("degree>=4 chamfer left lookup failed"))?;
                    let vr = f_ord
                        .iter()
                        .position(|&fi| fi == sp.f_right)
                        .map(|k| t_verts[k])
                        .ok_or_else(|| blend_refusal("degree>=4 chamfer right lookup failed"))?;
                    end_curves[si][usize::from(is_end)] = Some(EndCurve {
                        verts: dedup_consecutive(vec![vl, vr]),
                        ctrl: None,
                    });
                }
                let (cu, cv) = plane_basis(cn);
                let fid = hash_authored_face(table.revision(), b"chm_corner_n", v as u64);
                extra_corner_faces.push(FacePatchSpec {
                    id: fid,
                    group_id: fid,
                    carrier: FaceCarrier::Plane {
                        origin: t_pts[0],
                        normal: cn,
                        u_axis: cu,
                        v_axis: cv,
                    },
                    outer: t_verts,
                    holes: Vec::new(),
                    provenance: None,
                });
            }

            _ => {
                return Err(blend_refusal(
                    "unsupported corner blend degree or configuration",
                ));
            }
        }
    }

    // 3a. Remap any swallowed sliver virtual vertices back onto the original
    //     endpoints of the surviving outer and terminal faces.
    for &(v_virt, a, b, f_ol, f_or) in &swallowed_vert_aliases {
        let mut keys_for_v: Vec<usize> = Vec::new();
        for &(fi, vert) in face_vert_replacements.keys() {
            if vert == v_virt {
                keys_for_v.push(fi);
            }
        }
        keys_for_v.sort_unstable();
        keys_for_v.dedup();
        for fi in keys_for_v {
            if let Some(repl) = face_vert_replacements.remove(&(fi, v_virt)) {
                if fi == f_ol {
                    face_vert_replacements.insert((fi, a), repl);
                } else if fi == f_or {
                    face_vert_replacements.insert((fi, b), repl);
                } else {
                    face_vert_replacements.insert((fi, a), repl);
                    face_vert_replacements.insert((fi, b), Vec::new());
                }
            }
        }
    }

    // 3b. Resolve meeting rounds / coincident spring vertices on affected faces
    //     so kissing arcs/edges share one canonical vertex id before face rebuild.
    let mut affected_faces: BTreeSet<usize> = BTreeSet::new();
    for &(fi, _) in face_vert_replacements.keys() {
        affected_faces.insert(fi);
    }
    for sp in &specs {
        affected_faces.insert(sp.f_left);
        affected_faces.insert(sp.f_right);
    }
    affected_faces.extend(swallowed_faces.iter().copied());
    resolve_meeting_round_star(
        &affected_faces,
        &specs,
        &mut end_curves,
        &mut face_vert_replacements,
        &mut extra_corner_faces,
        &mut pool,
        orig_vert_count,
        &bands,
        &mut worst_snap_eta,
    );

    // 4. Validate non-inversion of every trimmed edge contact line (§7 admissibility)
    //    and classify pinched / zero-length edges (chamfer triangles or vanished strips).
    let mut vanished_edge_specs: BTreeSet<usize> = BTreeSet::new();
    let min_len = 1.0e-6 * bands.feature_span.max(1.0e-12) + bands.arith; // H-3: scaled by feature_span
    for (si, sp) in specs.iter().enumerate() {
        let start_c = end_curves[si][0]
            .as_ref()
            .ok_or_else(|| blend_refusal("missing start curve"))?;
        let end_c = end_curves[si][1]
            .as_ref()
            .ok_or_else(|| blend_refusal("missing end curve"))?;
        let ql_start = pool[start_c.verts[0]];
        let ql_end = pool[end_c.verts[0]];
        let qr_start = pool[*start_c.verts.last().ok_or_else(|| blend_refusal("empty"))?];
        let qr_end = pool[*end_c.verts.last().ok_or_else(|| blend_refusal("empty"))?];
        let len_l = dot(sub(ql_end, ql_start), sp.tangent);
        let len_r = dot(sub(qr_end, qr_start), sp.tangent);

        if len_l < -bands.identity || len_r < -bands.identity {
            return Err(blend_overrun_refusal(
                "blend size exceeds available edge length (contact curve inverted)",
            ));
        }

        if kind.is_fillet() {
            let start_mid = pool[start_c.verts[start_c.verts.len() / 2]];
            let end_mid = pool[end_c.verts[end_c.verts.len() / 2]];
            if norm(sub(ql_end, ql_start)) <= bands.identity
                && norm(sub(qr_end, qr_start)) <= bands.identity
                && norm(sub(start_mid, end_mid)) <= bands.identity
            {
                if start_c.verts.len() == end_c.verts.len() {
                    let mut weld_pairs = BTreeMap::new();
                    for (&a, &b) in start_c.verts.iter().zip(end_c.verts.iter()) {
                        if a != b {
                            let (keep, drop_v) = canonical_pair(a, b, orig_vert_count);
                            let gap = norm(sub(pool[a], pool[b]));
                            record_snap_eta(gap, &bands, &mut worst_snap_eta);
                            weld_pairs.insert(drop_v, keep);
                        }
                    }
                    apply_weld_map(
                        &weld_pairs,
                        &mut end_curves,
                        &mut face_vert_replacements,
                        &mut extra_corner_faces,
                    );
                    super::dlog::record("blend", "resolve_meeting_round_star")
                        .outcome("vanished_fillet_strip")
                        .text(|| format!("fillet edge {} collapsed cleanly between corners", si))
                        .emit();
                    vanished_edge_specs.insert(si);
                    continue;
                }
            }
            if len_l <= min_len || len_r <= min_len {
                return Err(blend_overrun_refusal(
                    "blend size exceeds available edge length (contact curve inverted)",
                ));
            }
        } else {
            let left_pinch =
                start_c.verts[0] == end_c.verts[0] || norm(sub(ql_end, ql_start)) <= bands.identity;
            let right_pinch = start_c.verts.last() == end_c.verts.last()
                || norm(sub(qr_end, qr_start)) <= bands.identity;
            if left_pinch && !right_pinch && len_r > min_len {
                let a = start_c.verts[0];
                let b = end_c.verts[0];
                if a != b {
                    let (keep, drop_v) = canonical_pair(a, b, orig_vert_count);
                    let gap = norm(sub(pool[a], pool[b]));
                    record_snap_eta(gap, &bands, &mut worst_snap_eta);
                    let weld_pairs = BTreeMap::from([(drop_v, keep)]);
                    apply_weld_map(
                        &weld_pairs,
                        &mut end_curves,
                        &mut face_vert_replacements,
                        &mut extra_corner_faces,
                    );
                }
                super::dlog::record("blend", "solve_degenerate_chamfer_point")
                    .outcome("triangle_left_pinch")
                    .point(pool[end_curves[si][0].as_ref().map_or(0, |c| c.verts[0])])
                    .emit();
            } else if right_pinch && !left_pinch && len_l > min_len {
                let a = *start_c.verts.last().ok_or_else(|| blend_refusal("empty"))?;
                let b = *end_c.verts.last().ok_or_else(|| blend_refusal("empty"))?;
                if a != b {
                    let (keep, drop_v) = canonical_pair(a, b, orig_vert_count);
                    let gap = norm(sub(pool[a], pool[b]));
                    record_snap_eta(gap, &bands, &mut worst_snap_eta);
                    let weld_pairs = BTreeMap::from([(drop_v, keep)]);
                    apply_weld_map(
                        &weld_pairs,
                        &mut end_curves,
                        &mut face_vert_replacements,
                        &mut extra_corner_faces,
                    );
                }
                super::dlog::record("blend", "solve_degenerate_chamfer_point")
                    .outcome("triangle_right_pinch")
                    .point(
                        pool[end_curves[si][0]
                            .as_ref()
                            .and_then(|c| c.verts.last().copied())
                            .unwrap_or(0)],
                    )
                    .emit();
            } else if len_l <= min_len || len_r <= min_len {
                return Err(blend_overrun_refusal(
                    "chamfer size exceeds available edge length (contact curve inverted)",
                ));
            }
        }
    }

    // 5. Rebuild all affected original faces (preserving their FaceIds & holes!),
    //    applying the two-way consumed-face discriminator (vanishing vs overrun).
    let mut interior_chain_verts: HashMap<(usize, usize), bool> = HashMap::new();
    for sp in &specs {
        if sp.chain.len() > 2 {
            for &mid_v in &sp.chain[1..sp.chain.len() - 1] {
                interior_chain_verts.insert((sp.f_left, mid_v), true);
                interior_chain_verts.insert((sp.f_right, mid_v), true);
            }
        }
    }

    let mut new_faces: Vec<FacePatchSpec> =
        Vec::with_capacity(affected_faces.len() + specs.len() + extra_corner_faces.len());
    for &fi in &affected_faces {
        if swallowed_faces.contains(&fi) {
            continue;
        }
        if let Some(trimmed) = trim_consumed_planar_face(
            fi,
            &faces[fi],
            &face_vert_replacements,
            &interior_chain_verts,
            &swallowed_edges,
            &pool,
            &bands,
        )? {
            new_faces.push(trimmed);
        }
    }

    // 6. Author one exact blend face per surviving selected straight edge.
    for (si, sp) in specs.iter().enumerate() {
        if vanished_edge_specs.contains(&si) {
            continue;
        }
        let start_c = end_curves[si][0]
            .as_ref()
            .ok_or_else(|| blend_refusal("missing start curve"))?;
        let end_c = end_curves[si][1]
            .as_ref()
            .ok_or_else(|| blend_refusal("missing end curve"))?;

        let mut blend_loop = Vec::with_capacity(start_c.verts.len() + end_c.verts.len());
        blend_loop.extend_from_slice(&start_c.verts);
        for &v in end_c.verts.iter().rev() {
            blend_loop.push(v);
        }
        blend_loop = dedup_consecutive_cycle(blend_loop);
        if blend_loop.len() < 3 {
            return Err(blend_overrun_refusal(
                "blend face collapsed to degenerate loop",
            ));
        }

        let fid = hash_authored_face(table.revision(), b"edge_blend", sp.edge_idx as u64);
        let carrier = if kind.is_fillet() {
            let (c_start, wm_s) = start_c
                .ctrl
                .ok_or_else(|| blend_refusal("missing start rational control points"))?;
            let (c_end, wm_e) = end_c
                .ctrl
                .ok_or_else(|| blend_refusal("missing end rational control points"))?;
            let wm = 0.5 * (wm_s + wm_e);
            let net = build_ruled_arc_net(c_start, c_end, wm, arc_chords)
                .ok_or_else(|| blend_refusal("failed to author exact rational cylinder net"))?;
            let p_v0 = pool[sp.v0];
            let origin = sp.center_at(p_v0, 0.0);
            FaceCarrier::Cylinder {
                origin,
                axis: sp.tangent,
                radius: sp.size,
                outward_radial: sp.sigma > 0.0,
                net: Some(net),
            }
        } else {
            let ql_s = pool[start_c.verts[0]];
            let qr_s = pool[*start_c
                .verts
                .last()
                .ok_or_else(|| blend_refusal("empty chamfer start curve"))?];
            let cn = normalize(cross(sub(qr_s, ql_s), sp.tangent))
                .ok_or_else(|| blend_refusal("degenerate chamfer face"))?;
            let loop_n = newell_normal_3d(&pool, &blend_loop);
            if dot(loop_n, cn) <= 0.0 {
                return Err(blend_overrun_refusal(
                    "chamfer bevel face inverted relative to carrier plane",
                ));
            }
            let (cu, cv) = plane_basis(cn);
            FaceCarrier::Plane {
                origin: ql_s,
                normal: cn,
                u_axis: cu,
                v_axis: cv,
            }
        };

        new_faces.push(FacePatchSpec {
            id: fid,
            group_id: fid,
            carrier,
            outer: blend_loop,
            holes: Vec::new(),
            provenance: None,
        });
    }

    new_faces.extend(extra_corner_faces);

    // 7. Atomic publication through `ResultTable::replace_faces`!
    let mut published = table.replace_faces(pool, &affected_faces, new_faces)?;
    if let Some(eta) = worst_snap_eta {
        super::witness::event("blend", "degenerate_snapped");
        if let Some(first_f) = published.faces().first() {
            let grade = P2Grade::Snapped { eta };
            let cw = super::contact_witness::ContactWitness {
                faces: (first_f.group_id, first_f.group_id),
                restriction: super::contact_witness::ContactRestriction::Point(
                    published.vertices().first().map_or([0.0; 3], |v| v.point),
                ),
                relation: super::contact_witness::TangentRelation::Tangent,
                sidedness: super::contact_witness::Sidedness::Touching,
                incidence_grade: grade.clone(),
                relation_grade: grade,
                residual: eta,
                provenance: super::contact_witness::WitnessProvenance::BlendSpring,
            };
            published = published.with_witnesses(vec![cw]);
        }
    }
    Ok(published)
}

/// How far past its neighbours' spring crossings each fillet is cut back at
/// a setback corner (a multiple of the farthest crossing along the edge).
const SETBACK_ADVANCE: f64 = 1.5;

/// The fractions of a fillet's cut tried, largest first, as the corner
/// advance of a setback corner.
const SETBACK_ADVANCE_FRACTIONS: [f64; 6] = [0.5, 0.25, 0.125, 0.0625, 0.03125, 0.015625];

/// One arc of a setback corner's rim, in rim order.
#[derive(Clone, Debug)]
enum SetbackArc {
    /// A fillet's cut section: its vertices and exact rational quadratic, in
    /// rim direction, and the corner advance shared by both its ends (the
    /// fillet's generator, toward the corner).
    Profile {
        verts: Vec<usize>,
        ctrl: [[f64; 3]; 3],
        wm: f64,
        advance: [f64; 3],
    },
    /// The chord on a planar face between two fillet cuts, with the advances
    /// at its two ends.
    Spring {
        from: usize,
        to: usize,
        advance: ([f64; 3], [f64; 3]),
    },
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    add(a, scale(sub(b, a), t))
}

/// A bicubic rational Bezier patch over `[0,1]^2`: `rows[v][u]` points and
/// weights.
fn bicubic_net(
    rows: [[[f64; 3]; 4]; 4],
    weights: [[f64; 4]; 4],
    loop_uv: Vec<[f64; 2]>,
) -> Option<RationalNet> {
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let points: Vec<[f64; 3]> = rows.iter().flat_map(|r| r.iter().copied()).collect();
    let w: Vec<f64> = weights.iter().flat_map(|r| r.iter().copied()).collect();
    RationalNet::from_parts(3, 3, knots.clone(), knots, points, w, loop_uv)
}

/// Fills a convex setback corner's 2n rim (alternating fillet cuts and face
/// chords) by the corner-advance rule: each rim corner `V` advances by its
/// arc's advance to a hub vertex `H`; arc `k` is spanned to the rail
/// `H_k H_{k+1}` by a Hermite ribbon whose first two rows reproduce the arc
/// and the advance as its cross-derivative (G1 to the face along a chord, to
/// the fillet along its generator), and the hub polygon is capped by `n`
/// quads over consecutive rail pairs and the hub centre. A cut arc is a
/// rational quadratic raised to degree three, so the ribbon carries the
/// fillet's exact section with its parameter; the shared rails and spokes
/// carry one parameter on both faces. Every piece must be regular and face
/// `outward` at every sample, or the corner refuses.
fn setback_pieces(
    rim: &[SetbackArc],
    push_vertex: &mut impl FnMut([f64; 3]) -> usize,
    outward: [f64; 3],
    scale_ref: f64,
) -> Result<Vec<(RationalNet, Vec<usize>)>, Cause> {
    let m = rim.len();
    if m < 8 || m % 2 != 0 {
        return Err(blend_refusal(
            "setback rim must alternate n >= 4 cuts and chords",
        ));
    }
    let start_point = |k: usize| -> [f64; 3] {
        match &rim[k] {
            SetbackArc::Profile { ctrl, .. } => ctrl[0],
            SetbackArc::Spring { .. } => match &rim[(k + m - 1) % m] {
                SetbackArc::Profile { ctrl, .. } => ctrl[2],
                SetbackArc::Spring { .. } => [f64::NAN; 3],
            },
        }
    };
    let start_advance = |k: usize| -> [f64; 3] {
        match &rim[k] {
            SetbackArc::Profile { advance, .. } => *advance,
            SetbackArc::Spring { advance, .. } => advance.0,
        }
    };
    let corners: Vec<[f64; 3]> = (0..m).map(start_point).collect();
    if corners.iter().flatten().any(|c| !c.is_finite()) {
        return Err(blend_refusal(
            "setback rim does not alternate cuts and chords",
        ));
    }
    let hub: Vec<[f64; 3]> = (0..m).map(|k| add(corners[k], start_advance(k))).collect();
    let hub_ids: Vec<usize> = hub.iter().map(|&h| push_vertex(h)).collect();
    let centre = scale(
        hub.iter().fold([0.0; 3], |acc, &h| add(acc, h)),
        1.0 / m as f64,
    );
    let centre_id = push_vertex(centre);

    let mut out = Vec::with_capacity(m + m / 2);
    let mut rail_weights: Vec<[f64; 4]> = Vec::with_capacity(m);
    for k in 0..m {
        let next = (k + 1) % m;
        let (curve, w, cross, rim_ids, rim_u): (
            [[f64; 3]; 4],
            [f64; 4],
            [[f64; 3]; 4],
            Vec<usize>,
            Vec<f64>,
        ) = match &rim[k] {
            SetbackArc::Profile {
                verts,
                ctrl,
                wm,
                advance,
            } => {
                let d = 1.0 + 2.0 * wm;
                let curve = [
                    ctrl[0],
                    scale(add(ctrl[0], scale(ctrl[1], 2.0 * wm)), 1.0 / d),
                    scale(add(scale(ctrl[1], 2.0 * wm), ctrl[2]), 1.0 / d),
                    ctrl[2],
                ];
                let w = [1.0, d / 3.0, d / 3.0, 1.0];
                let last = verts.len().saturating_sub(1).max(1) as f64;
                let us = (0..verts.len()).map(|i| i as f64 / last).collect();
                (curve, w, [*advance; 4], verts.clone(), us)
            }
            SetbackArc::Spring { from, to, advance } => {
                let (a, b) = (corners[k], corners[next]);
                let curve = [a, lerp3(a, b, 1.0 / 3.0), lerp3(a, b, 2.0 / 3.0), b];
                let cross = [
                    advance.0,
                    lerp3(advance.0, advance.1, 1.0 / 3.0),
                    lerp3(advance.0, advance.1, 2.0 / 3.0),
                    advance.1,
                ];
                (curve, [1.0; 4], cross, vec![*from, *to], vec![0.0, 1.0])
            }
        };
        let mut rows = [[[0.0; 3]; 4]; 4];
        for j in 0..4 {
            let t = j as f64 / 3.0;
            rows[0][j] = curve[j];
            rows[1][j] = add(curve[j], scale(cross[j], 1.0 / 3.0));
            rows[3][j] = lerp3(hub[k], hub[next], t);
            rows[2][j] = scale(add(rows[1][j], rows[3][j]), 0.5);
        }
        let mut loop_v = rim_ids;
        let mut loop_uv: Vec<[f64; 2]> = rim_u.iter().map(|&u| [u, 0.0]).collect();
        loop_v.push(hub_ids[next]);
        loop_uv.push([1.0, 1.0]);
        loop_v.push(hub_ids[k]);
        loop_uv.push([0.0, 1.0]);
        let net = bicubic_net(rows, [w; 4], loop_uv)
            .ok_or_else(|| blend_refusal("setback ribbon net rejected"))?;
        rail_weights.push(w);
        out.push((net, loop_v));
    }
    // Hub quads over consecutive rail pairs: the first rail of each pair is
    // carried with that ribbon's rail weights, the rest is polynomial.
    for q in 0..m / 2 {
        let (ka, kb, kc) = (2 * q, 2 * q + 1, (2 * q + 2) % m);
        let (a, b, c) = (hub[ka], hub[kb], hub[kc]);
        if rail_weights[kb].iter().any(|&w| w != 1.0) {
            return Err(blend_refusal("setback hub pairs are out of phase"));
        }
        let mut rows = [[[0.0; 3]; 4]; 4];
        let mut weights = [[1.0; 4]; 4];
        weights[0] = rail_weights[ka];
        for (vi, row) in rows.iter_mut().enumerate() {
            let s = vi as f64 / 3.0;
            for (ui, point) in row.iter_mut().enumerate() {
                let t = ui as f64 / 3.0;
                *point = lerp3(lerp3(a, b, t), lerp3(centre, c, t), s);
            }
        }
        let net = bicubic_net(
            rows,
            weights,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .ok_or_else(|| blend_refusal("setback hub net rejected"))?;
        out.push((net, vec![hub_ids[ka], hub_ids[kb], hub_ids[kc], centre_id]));
    }
    // Regular and outward at every sample (FloatDecided; the pieces' interval
    // certificates are not ported).
    let s = scale_ref.max(1.0e-12); // H-3: MIN_EXTENT floor for sub-unit models
    let floor = 1.0e-12 * s * s; // H-3: scaled area-normal floor
    for (net, _) in &out {
        for i in 0..=6 {
            for j in 0..=6 {
                let uv = [i as f64 / 6.0, j as f64 / 6.0];
                let (_, su, sv) = net
                    .eval_jet_uv(uv)
                    .ok_or_else(|| blend_refusal("setback piece does not evaluate"))?;
                let n = cross(su, sv);
                if !(norm(n) > floor) || dot(n, outward) <= 0.0 {
                    return Err(blend_refusal("setback corner piece folds or is singular"));
                }
            }
        }
    }
    Ok(out)
}

/// Builds the exact degree-(2,1) rational net of a ruled quadratic circular arc
/// between `c_start = [P0, P1, P2]` (at `v=0`) and `c_end = [Q0, Q1, Q2]` (at `v=1`)
/// with middle weight `wm`, aligned with loop `[v=0, u=0..1] ++ [v=1, u=1..0]`.
pub(crate) fn build_ruled_arc_net(
    c_start: [[f64; 3]; 3],
    c_end: [[f64; 3]; 3],
    wm: f64,
    chords: usize,
) -> Option<RationalNet> {
    let points = vec![
        c_start[0], c_start[1], c_start[2], c_end[0], c_end[1], c_end[2],
    ];
    let weights = vec![1.0, wm, 1.0, 1.0, wm, 1.0];
    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
    let mut loop_uv = Vec::with_capacity(2 * (chords + 1));
    for k in 0..=chords {
        loop_uv.push([k as f64 / chords as f64, 0.0]);
    }
    for k in (0..=chords).rev() {
        loop_uv.push([k as f64 / chords as f64, 1.0]);
    }
    RationalNet::from_parts(2, 1, knots_u, knots_v, points, weights, loop_uv)
}

/// Builds an exact rational sphere patch with collapsed pole for a
/// 3-face convex corner (`corner_loop` has `3 * n_ch` vertices ordered `T0 -> T1 -> T2 -> T0`).
fn build_spherical_corner_net(
    center: [f64; 3],
    radius: f64,
    n_ord: [[f64; 3]; 3],
    corner_loop: &[usize],
    pool: &[[f64; 3]],
) -> Option<RationalNet> {
    let n_ch = corner_loop.len() / 3;
    if corner_loop.len() % 3 != 0 || n_ch == 0 {
        return None;
    }
    let loop_pts: Vec<[f64; 3]> = corner_loop.iter().map(|&vi| pool[vi]).collect();
    build_spherical_triangle_net(center, radius, n_ord, &loop_pts)
}

/// Builds an exact rational sphere patch with collapsed pole for any non-coplanar
/// spherical triangle `(center, radius)` with outward corner directions `n_ord`
/// (`det(n_ord) > 0`) and boundary loop points `loop_pts` (`3 * n_ch` points).
///
/// Uses a degree-(2,2) polar patch when one corner direction is perpendicular
/// to the other two, and an exact degree-(4,2) inverse-stereographic patch
/// otherwise.
pub(crate) fn build_spherical_triangle_net(
    center: [f64; 3],
    radius: f64,
    n_ord: [[f64; 3]; 3],
    loop_pts: &[[f64; 3]],
) -> Option<RationalNet> {
    if loop_pts.len() % 3 != 0 || loop_pts.is_empty() || !(radius > 0.0 && radius.is_finite()) {
        return None;
    }
    let n_ch = loop_pts.len() / 3;

    // Fast orthogonal degree-(2,2) path when one corner direction is perpendicular to the other two.
    if let Some(p_idx) = (0..3).find(|&k| {
        let a = (k + 1) % 3;
        let b = (k + 2) % 3;
        dot(n_ord[k], n_ord[a]).abs() <= 1.0e-6 && dot(n_ord[k], n_ord[b]).abs() <= 1.0e-6
    }) {
        let a_idx = (p_idx + 1) % 3;
        let b_idx = (p_idx + 2) % 3;

        let np = n_ord[p_idx];
        let na = n_ord[a_idx];
        let nb = n_ord[b_idx];

        let theta = dot(na, nb).clamp(-1.0, 1.0).acos();
        let wu = (0.5 * theta).cos();
        let nm = normalize(add(na, nb))?;
        let wv = std::f64::consts::FRAC_1_SQRT_2;
        if wu > 0.1 {
            let eq_pts = [
                add(center, scale(na, radius)),
                add(center, scale(nm, radius / wu)),
                add(center, scale(nb, radius)),
            ];
            let mid_pts = [
                add(center, add(scale(na, radius), scale(np, radius))),
                add(center, add(scale(nm, radius / wu), scale(np, radius))),
                add(center, add(scale(nb, radius), scale(np, radius))),
            ];
            let pole_pt = add(center, scale(np, radius));
            let wus = [1.0, wu, 1.0];
            let wvs = [1.0, wv, 1.0];
            let rows = [eq_pts, mid_pts, [pole_pt, pole_pt, pole_pt]];
            let mut points = vec![[0.0; 3]; 9];
            let mut weights = vec![0.0; 9];
            for j in 0..3 {
                for i in 0..3 {
                    points[i + 3 * j] = rows[j][i];
                    weights[i + 3 * j] = wus[i] * wvs[j];
                }
            }

            let mut loop_uv = vec![[0.0; 2]; 3 * n_ch];
            let seg_offset = |seg: usize| seg * n_ch;
            for k in 0..n_ch {
                let t = k as f64 / n_ch as f64;
                loop_uv[seg_offset(p_idx) + k] = [0.0, 1.0 - t];
                loop_uv[seg_offset(a_idx) + k] = [t, 0.0];
                loop_uv[seg_offset(b_idx) + k] = [1.0, t];
            }
            let pole_slot = seg_offset(p_idx);
            loop_uv[pole_slot] = [1.0, 1.0];
            let depart = [0.0, 1.0];
            let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            if let Some(net) = RationalNet::from_parts_with_pole(
                2,
                2,
                knots.clone(),
                knots,
                points,
                weights,
                loop_uv,
                pole_slot,
                depart,
            ) {
                return Some(net);
            }
        }
    }

    // General exact degree-(4,2) rational inverse-stereographic spherical triangle.
    let p_idx = (0..3).max_by(|&i, &j| {
        let score = |idx: usize| -> f64 {
            let a = n_ord[(idx + 1) % 3];
            let b = n_ord[(idx + 2) % 3];
            dot(n_ord[idx], normalize(add(a, b)).unwrap_or(a))
        };
        score(i).total_cmp(&score(j))
    })?;
    let a_idx = (p_idx + 1) % 3;
    let b_idx = (p_idx + 2) % 3;

    let up = normalize(n_ord[p_idx])?;
    let ua = normalize(n_ord[a_idx])?;
    let ub = normalize(n_ord[b_idx])?;
    let e1 = normalize(sub(ua, scale(up, dot(ua, up))))?;
    let mut e2 = cross(up, e1);
    if dot(up, cross(ua, ub)) < 0.0 {
        e2 = neg(e2);
    }

    const POLE_DENOM_MIN: f64 = 1.0e-6; // H-3: dimensionless unit-sphere stereographic pole guard
    const CHORD_LEN2_MIN: f64 = 1.0e-24; // H-3: dimensionless unit-sphere stereographic chord guard
    const COLLINEAR_RATIO: f64 = 1.0e-12; // H-3: dimensionless unit-sphere collinearity guard
    const CIRCUM_DET_MIN: f64 = 1.0e-20; // H-3: dimensionless unit-sphere circumcircle det guard
    const CIRCUM_RAD_MIN: f64 = 1.0e-12; // H-3: dimensionless unit-sphere circumradius guard
    const SEMICIRCLE_GAP_RAD: f64 = 1.0e-3; // H-3: dimensionless radian semicircle guard
    const WEIGHT_MIN: f64 = 1.0e-4; // H-3: dimensionless rational weight floor
    const PATCH_WEIGHT_MIN: f64 = 1.0e-12; // H-3: dimensionless rational weight positivity guard
    let pi = |w: [f64; 3]| -> Option<[f64; 2]> {
        let denom = 1.0 + dot(w, up);
        if denom <= POLE_DENOM_MIN {
            return None;
        }
        Some([dot(w, e1) / denom, dot(w, e2) / denom])
    };
    let a2 = pi(ua)?;
    let b2 = pi(ub)?;
    let m2 = pi(normalize(add(ua, ub))?)?;

    let d2 = |p: [f64; 2], q: [f64; 2]| [p[0] - q[0], p[1] - q[1]];
    let dot2 = |p: [f64; 2], q: [f64; 2]| p[0] * q[0] + p[1] * q[1];
    let cross2 = |p: [f64; 2], q: [f64; 2]| p[0] * q[1] - p[1] * q[0];
    let norm2 = |p: [f64; 2]| dot2(p, p).sqrt();

    let ab = d2(b2, a2);
    let ab_len2 = dot2(ab, ab);
    if ab_len2 <= CHORD_LEN2_MIN {
        return None;
    }
    let tri_area = cross2(d2(m2, a2), ab);
    let (q1, wq, arc_u_fn): ([f64; 2], f64, Box<dyn Fn([f64; 2]) -> f64>) =
        if tri_area.abs() <= COLLINEAR_RATIO * ab_len2 {
            let mid = [0.5 * (a2[0] + b2[0]), 0.5 * (a2[1] + b2[1])];
            (
                mid,
                1.0,
                Box::new(move |p: [f64; 2]| (dot2(d2(p, a2), ab) / ab_len2).clamp(0.0, 1.0)),
            )
        } else {
            // 2D circumcircle through (a2, m2, b2).
            let ax = a2[0];
            let ay = a2[1];
            let mx = m2[0] - ax;
            let my = m2[1] - ay;
            let bx = b2[0] - ax;
            let by = b2[1] - ay;
            let d = 2.0 * (mx * by - my * bx);
            if d.abs() <= CIRCUM_DET_MIN {
                return None;
            }
            let m_sq = mx * mx + my * my;
            let b_sq = bx * bx + by * by;
            let ox = ax + (by * m_sq - my * b_sq) / d;
            let oy = ay + (mx * b_sq - bx * m_sq) / d;
            let o2 = [ox, oy];
            let va = d2(a2, o2);
            let vb = d2(b2, o2);
            let vm = d2(m2, o2);
            let r2 = norm2(va);
            if !(r2 > CIRCUM_RAD_MIN && r2.is_finite()) {
                return None;
            }
            let na = [va[0] / r2, va[1] / r2];
            let nb = [vb[0] / norm2(vb), vb[1] / norm2(vb)];
            let nm = [vm[0] / norm2(vm), vm[1] / norm2(vm)];
            let orient_sign = if cross2(na, nm) >= 0.0 { 1.0 } else { -1.0 };
            let mut span = orient_sign * cross2(na, nb).atan2(dot2(na, nb));
            if span <= 0.0 {
                span += std::f64::consts::TAU;
            }
            if span >= std::f64::consts::PI - SEMICIRCLE_GAP_RAD {
                return None;
            }
            let wq = (0.5 * span).cos();
            if wq <= WEIGHT_MIN {
                return None;
            }
            let perp = [-orient_sign * na[1], orient_sign * na[0]];
            let half = 0.5 * span;
            let n_mid = [
                na[0] * half.cos() + perp[0] * half.sin(),
                na[1] * half.cos() + perp[1] * half.sin(),
            ];
            let q1 = [o2[0] + n_mid[0] * (r2 / wq), o2[1] + n_mid[1] * (r2 / wq)];
            (
                q1,
                wq,
                Box::new(move |p: [f64; 2]| {
                    let vp = d2(p, o2);
                    let len = norm2(vp).max(1.0e-30); // H-3: dimensionless unit-sphere projection floor
                    let np = [vp[0] / len, vp[1] / len];
                    let alpha = (orient_sign * cross2(na, np).atan2(dot2(na, np))).clamp(0.0, span);
                    rational_quad_arc_param(alpha, span)
                }),
            )
        };

    // Bernstein product of two quadratic polynomials into degree 4.
    let mul2 = |a: [f64; 3], b: [f64; 3]| -> [f64; 5] {
        let bin2 = [1.0, 2.0, 1.0];
        let bin4 = [1.0, 4.0, 6.0, 4.0, 1.0];
        let mut out = [0.0; 5];
        for i in 0..3 {
            for j in 0..3 {
                out[i + j] += bin2[i] * bin2[j] * a[i] * b[j];
            }
        }
        for k in 0..5 {
            out[k] /= bin4[k];
        }
        out
    };

    let wu = [1.0, wq, 1.0];
    let px = [a2[0], wq * q1[0], b2[0]];
    let py = [a2[1], wq * q1[1], b2[1]];
    let c_wx = mul2(wu, px);
    let c_wy = mul2(wu, py);
    let c_w2 = mul2(wu, wu);
    let c_xx = mul2(px, px);
    let c_yy = mul2(py, py);
    let mut c_p2 = [0.0; 5];
    for k in 0..5 {
        c_p2[k] = c_xx[k] + c_yy[k];
    }

    let alpha_v = [1.0, 0.5, 0.0];
    let beta_v = [1.0, 0.0, 0.0];
    let mut points = vec![[0.0; 3]; 15];
    let mut weights = vec![0.0; 15];
    for j in 0..3 {
        for k in 0..5 {
            let w_kj = c_w2[k] + beta_v[j] * c_p2[k];
            if !(w_kj > PATCH_WEIGHT_MIN && w_kj.is_finite()) {
                return None;
            }
            let nx = 2.0 * alpha_v[j] * c_wx[k];
            let ny = 2.0 * alpha_v[j] * c_wy[k];
            let nz = c_w2[k] - beta_v[j] * c_p2[k];
            let dir = add(add(scale(e1, nx), scale(e2, ny)), scale(up, nz));
            points[k + 5 * j] = add(center, scale(dir, radius / w_kj));
            weights[k + 5 * j] = w_kj;
        }
    }

    let mut loop_uv = vec![[0.0; 2]; 3 * n_ch];
    let aa = dot2(a2, a2).max(1.0e-24); // H-3: dimensionless unit-sphere projection norm2 floor
    let bb = dot2(b2, b2).max(1.0e-24); // H-3: dimensionless unit-sphere projection norm2 floor
    let seg_offset = |seg: usize| seg * n_ch;
    for k in 0..n_ch {
        let idx_p = seg_offset(p_idx) + k;
        if k == 0 {
            loop_uv[idx_p] = [1.0, 1.0];
        } else {
            let w = normalize(sub(loop_pts[idx_p], center))?;
            let x = pi(w)?;
            let v = (1.0 - dot2(x, a2) / aa).clamp(0.0, 1.0);
            loop_uv[idx_p] = [0.0, v];
        }

        let idx_a = seg_offset(a_idx) + k;
        let u = if k == 0 {
            0.0
        } else {
            let w = normalize(sub(loop_pts[idx_a], center))?;
            arc_u_fn(pi(w)?)
        };
        loop_uv[idx_a] = [u, 0.0];

        let idx_b = seg_offset(b_idx) + k;
        let v = if k == 0 {
            0.0
        } else {
            let w = normalize(sub(loop_pts[idx_b], center))?;
            let x = pi(w)?;
            (1.0 - dot2(x, b2) / bb).clamp(0.0, 1.0)
        };
        loop_uv[idx_b] = [1.0, v];
    }
    let pole_slot = seg_offset(p_idx);
    loop_uv[pole_slot] = [1.0, 1.0];
    let depart = [0.0, 1.0];
    let knots_u = vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0];
    RationalNet::from_parts_with_pole(
        4,
        2,
        knots_u,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        points,
        weights,
        loop_uv,
        pole_slot,
        depart,
    )
}

// ============================================================================
// P4 — Circular Rim Rewrite (Plane perpendicular to Cylinder Axis)
// ============================================================================

fn rewrite_circular_rim(
    table: &ResultTable,
    handle: EdgeHandle,
    kind: &BlendKind,
) -> Result<ResultTable, Cause> {
    let idx = table.resolve_edge(handle)?;
    let edge = &table.all_edges()[idx];
    let EdgeCarrier::Circle {
        center,
        axis: _,
        radius: big_r,
        periodic: true,
        ..
    } = edge.carrier
    else {
        return Err(blend_refusal(
            "rim rewrite requires a periodic circular edge",
        ));
    };

    let faces = table.faces();
    let verts = table.vertices();
    let orig_pts: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let bands = BlendBands::from_points(&orig_pts);

    // Identify the planar face and the cylinder face group.
    let (plane_fi, plane_is_left, cyl_gid) = match (
        &faces[edge.face_left].carrier,
        &faces[edge.face_right].carrier,
    ) {
        (FaceCarrier::Plane { .. }, FaceCarrier::Cylinder { .. }) => {
            (edge.face_left, true, edge.face_group_right)
        }
        (FaceCarrier::Cylinder { .. }, FaceCarrier::Plane { .. }) => {
            (edge.face_right, false, edge.face_group_left)
        }
        _ => return Err(blend_refusal("rim edge does not meet a plane and cylinder")),
    };

    let FaceCarrier::Plane {
        origin: plane_origin,
        normal: plane_n,
        u_axis: plane_u,
        v_axis: plane_v,
    } = faces[plane_fi].carrier
    else {
        return Err(blend_refusal("expected planar face on rim"));
    };

    // Collect all topological cylinder faces participating in this rim.
    let mut cyl_face_set: BTreeSet<usize> = BTreeSet::new();
    for &(fl, fr) in &edge.segment_faces {
        let cf = if plane_is_left { fr } else { fl };
        if faces[cf].group_id != cyl_gid {
            return Err(blend_refusal("rim cylinder group mismatch"));
        }
        cyl_face_set.insert(cf);
    }
    let cyl_faces: Vec<usize> = cyl_face_set.into_iter().collect();
    let FaceCarrier::Cylinder {
        origin: cyl_origin,
        axis: cyl_axis,
        radius: cyl_r,
        outward_radial,
        ..
    } = faces[cyl_faces[0]].carrier
    else {
        return Err(blend_refusal("expected cylinder face on rim"));
    };

    if dot(plane_n, cyl_axis).abs() < 1.0 - 1.0e-6 {
        return Err(blend_refusal(
            "oblique plane-cylinder rim is outside the admitted analytic class",
        ));
    }

    // Determine which side of the plane (`+plane_n` or `-plane_n`) the cylinder extends into.
    let rim_vert_set: BTreeSet<usize> = edge.chain.iter().copied().collect();
    let mut h_min = f64::INFINITY;
    let mut h_max = f64::NEG_INFINITY;
    for &cf in &cyl_faces {
        for &v in &faces[cf].outer {
            if rim_vert_set.contains(&v) {
                continue;
            }
            let h = dot(sub(verts[v].point, center), plane_n);
            h_min = h_min.min(h);
            h_max = h_max.max(h);
        }
    }
    if !h_min.is_finite() {
        return Err(blend_refusal("cylinder face has no non-rim vertices"));
    }
    let cyl_side = if h_max.abs() > h_min.abs() {
        h_max.signum()
    } else {
        h_min.signum()
    };
    let cyl_extent = if cyl_side > 0.0 { h_max } else { -h_min };

    let size = kind.size();
    let (d_plane, d_cyl) = if kind.is_fillet() {
        (size, size)
    } else {
        let cyl_area: f64 = faces
            .iter()
            .filter(|f| f.group_id == cyl_gid)
            .map(|f| f.area)
            .sum();
        kind.resolve_chamfer_distances(
            faces[plane_fi].group_id.0,
            cyl_gid.0,
            true,
            false,
            faces[plane_fi].area,
            cyl_area,
            std::f64::consts::FRAC_PI_2,
        )?
    };
    let tol = 1.0e-6 * bands.feature_span.max(1.0e-12) + bands.arith; // H-3: scaled by feature_span
    let cyl_consumed = (cyl_extent - d_cyl).abs() <= bands.identity
        && cyl_faces.iter().all(|&cf| faces[cf].holes.is_empty());
    if cyl_extent < d_cyl - bands.identity || (!cyl_consumed && cyl_extent <= d_cyl + tol) {
        return Err(blend_overrun_refusal(
            "rim blend size exceeds available cylinder length",
        ));
    }

    // Unified signed offset formulas for all 4 plane-perpendicular-to-cylinder rim cases:
    //   outward_radial=true,  cyl_side=-1 -> -1 (convex boss rim: R - d_plane)
    //   outward_radial=false, cyl_side=-1 -> +1 (convex hole lip: R + d_plane)
    //   outward_radial=true,  cyl_side=+1 -> +1 (concave boss root: R + d_plane)
    //   outward_radial=false, cyl_side=+1 -> -1 (concave blind-hole pocket floor: R - d_plane)
    let radial_sign: f64 = if outward_radial { cyl_side } else { -cyl_side };
    let r_plane = big_r + radial_sign * d_plane;
    let base_len = edge.chain.len().saturating_sub(1);
    if base_len < 3 {
        return Err(blend_refusal("rim ring has fewer than 3 vertices"));
    }
    let plane_is_pure_cap =
        faces[plane_fi].holes.is_empty() && faces[plane_fi].outer.len() == base_len;
    let plane_consumed = r_plane.abs() <= bands.identity && plane_is_pure_cap;
    if r_plane < -bands.identity || (!plane_consumed && r_plane <= tol) {
        return Err(blend_overrun_refusal(
            "rim blend size exceeds cylinder radius (plane contact collapsed)",
        ));
    }
    let z_cyl = cyl_side * d_cyl;
    let r_center = big_r + radial_sign * size;
    let z_center = cyl_side * size;
    // Torus outward radial: away from torus center circle for convex (boss or hole lip),
    // toward torus center circle for concave (boss root where cyl_side > 0).
    let torus_outward = cyl_side < 0.0;

    // Orient ring in the plane face's traversal direction (`plane_loop_ring`).
    let (mut ring, mut ring_cyl_faces): (Vec<usize>, Vec<usize>) = if plane_is_left {
        (
            edge.chain[..base_len].to_vec(),
            edge.segment_faces.iter().map(|&(_, fr)| fr).collect(),
        )
    } else {
        let mut r = edge.chain[..base_len].to_vec();
        r.reverse();
        let seg_c: Vec<usize> = (0..base_len)
            .map(|i| {
                let k = (2 * base_len - 2 - i) % base_len;
                edge.segment_faces[k].0
            })
            .collect();
        (r, seg_c)
    };
    if ring_cyl_faces.len() == base_len {
        if let Some(first_seam) = (0..base_len)
            .find(|&i| ring_cyl_faces[i] != ring_cyl_faces[(i + base_len - 1) % base_len])
        {
            ring.rotate_left(first_seam);
            ring_cyl_faces.rotate_left(first_seam);
        }
    }

    let mut pool: Vec<[f64; 3]> = orig_pts;

    // Compute unit radial directions at every original rim vertex, then subdivide
    // rim segments when a large-radius planar polygon chord would exceed the
    // construction sagitta budget against the exact circular cone/torus rim.
    let mut base_hats: Vec<[f64; 3]> = Vec::with_capacity(base_len);
    for &rv in &ring {
        let p = verts[rv].point;
        let rel = sub(p, center);
        let rad = sub(rel, scale(plane_n, dot(rel, plane_n)));
        let r_hat =
            normalize(rad).ok_or_else(|| blend_refusal("rim vertex sits on cylinder axis"))?;
        base_hats.push(r_hat);
    }
    let tau_rim = truck_epistemics::Policy::default_construction().tau_in;
    let target_sagitta = (0.25 * tau_rim).min(0.02).max(1.0e-4);
    let max_rim_r = r_plane.max(big_r);
    let sub_per_seg = if cyl_consumed {
        1
    } else if max_rim_r > target_sagitta {
        let half = (1.0 - target_sagitta / max_rim_r).clamp(-1.0, 1.0).acos();
        let needed = if half > 1.0e-6 {
            (std::f64::consts::PI / half).ceil() as usize
        } else {
            256
        };
        needed.div_ceil(base_len).clamp(1, 8)
    } else {
        1
    };
    let mut p_ring: Vec<usize> = Vec::with_capacity(base_len);
    let mut c_ring: Vec<usize> = Vec::with_capacity(base_len);
    let mut old_to_p: HashMap<usize, usize> = HashMap::with_capacity(base_len);
    let mut old_to_c: HashMap<usize, usize> = HashMap::with_capacity(base_len);
    let mut seg_mid_p: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut seg_mid_c: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut rad_hats: Vec<[f64; 3]> = Vec::with_capacity(base_len);
    let mut seam_bounds: Vec<usize> = vec![0];

    let pole_vertex = if plane_consumed {
        let vid = pool.len();
        pool.push(center);
        Some(vid)
    } else {
        None
    };

    let ring_ccw_base = dot(cross(base_hats[0], base_hats[1 % base_len]), plane_n) > 0.0;
    let turn_axis_base = if ring_ccw_base { plane_n } else { neg(plane_n) };

    let mut adopted_direct_rim = false;
    if cyl_consumed {
        if ring_cyl_faces.len() != base_len {
            return Err(blend_refusal(
                "consumed cylinder rim segment count mismatch",
            ));
        }
        let mut runs: Vec<(usize, usize, usize)> = Vec::new();
        let mut run_start = 0usize;
        while run_start < base_len {
            let cf = ring_cyl_faces[run_start];
            let mut run_end = run_start + 1;
            while run_end < base_len && ring_cyl_faces[run_end] == cf {
                run_end += 1;
            }
            runs.push((run_start, run_end, cf));
            run_start = run_end;
        }

        let rad_hat_of = |pt: [f64; 3]| -> Option<[f64; 3]> {
            let rel = sub(pt, center);
            let rad = sub(rel, scale(plane_n, dot(rel, plane_n)));
            normalize(rad)
        };

        let mut prepared_runs: Vec<(usize, usize, Vec<usize>, Option<Vec<usize>>)> =
            Vec::with_capacity(runs.len());
        for &(a, b, cf) in &runs {
            let outer = &faces[cf].outer;
            let ol = outer.len();
            let Some(first_non_rim) = (0..ol).find(|&k| {
                rim_vert_set.contains(&outer[(k + ol - 1) % ol])
                    && !rim_vert_set.contains(&outer[k])
            }) else {
                return Err(blend_refusal(
                    "consumed cylinder face lacks non-rim boundary segment",
                ));
            };
            let mut non_rim: Vec<usize> = Vec::new();
            let mut step = 0usize;
            while step < ol && !rim_vert_set.contains(&outer[(first_non_rim + step) % ol]) {
                non_rim.push(outer[(first_non_rim + step) % ol]);
                step += 1;
            }
            let total_non_rim = outer.iter().filter(|v| !rim_vert_set.contains(v)).count();
            if non_rim.len() < 2 || non_rim.len() != total_non_rim {
                return Err(blend_refusal(
                    "consumed cylinder face has non-contiguous opposite boundary",
                ));
            }
            let r_before = outer[(first_non_rim + ol - 1) % ol];
            let r_after = outer[(first_non_rim + step) % ol];
            let rv_start = ring[a];
            let rv_end = ring[b % base_len];
            if r_before == rv_start && r_after == rv_end {
                // Already ordered from `ring[a]` toward `ring[b]`.
            } else if r_before == rv_end && r_after == rv_start {
                non_rim.reverse();
            } else if rv_start == rv_end {
                let mut signed_turn = 0.0;
                for k in 0..(non_rim.len() - 1) {
                    if let (Some(h0), Some(h1)) = (
                        rad_hat_of(pool[non_rim[k]]),
                        rad_hat_of(pool[non_rim[k + 1]]),
                    ) {
                        signed_turn += dot(cross(h0, h1), turn_axis_base);
                    }
                }
                if signed_turn < 0.0 {
                    non_rim.reverse();
                }
            } else {
                return Err(blend_refusal(
                    "consumed cylinder opposite boundary endpoints do not match rim seams",
                ));
            }

            let segs_k = b - a;
            let opp_m = non_rim.len() - 1;
            let split_opt = if opp_m >= segs_k {
                let mut split_idx: Vec<usize> = Vec::with_capacity(segs_k + 1);
                split_idx.push(0);
                let mut ok = true;
                for t in 1..segs_k {
                    let prev_j = *split_idx.last().unwrap_or(&0);
                    let max_j = opp_m - (segs_k - t);
                    let target_hat = base_hats[(a + t) % base_len];
                    let mut best_j: Option<(usize, f64)> = None;
                    for j in (prev_j + 1)..=max_j {
                        if let Some(h) = rad_hat_of(pool[non_rim[j]]) {
                            let d = dot(h, target_hat);
                            if best_j.is_none_or(|(_, bd)| d > bd) {
                                best_j = Some((j, d));
                            }
                        }
                    }
                    if let Some((j, d)) = best_j {
                        if d >= 0.999 {
                            split_idx.push(j);
                        } else {
                            ok = false;
                            break;
                        }
                    } else {
                        ok = false;
                        break;
                    }
                }
                split_idx.push(opp_m);
                if ok {
                    Some(split_idx)
                } else {
                    None
                }
            } else {
                None
            };
            if split_opt.is_none()
                || (rv_start == rv_end
                    && opp_m > 0
                    && split_opt.as_ref().is_some_and(|s| s.len() != segs_k + 1))
            {
                adopted_direct_rim = true;
            }
            prepared_runs.push((a, b, non_rim, split_opt));
        }

        for (run_idx, (a, _b, non_rim, split_opt)) in prepared_runs.iter().enumerate() {
            if run_idx > 0 {
                seam_bounds.push(p_ring.len());
            }
            let opp_m = non_rim.len() - 1;
            if adopted_direct_rim || split_opt.is_none() {
                adopted_direct_rim = true;
                let take_n = if prepared_runs.len() == 1 && non_rim[0] != non_rim[opp_m] {
                    opp_m + 1
                } else {
                    opp_m
                };
                for &vc in non_rim.iter().take(take_n) {
                    let r_hat = rad_hat_of(pool[vc]).ok_or_else(|| {
                        blend_refusal("consumed cylinder opposite vertex sits on axis")
                    })?;
                    let expected_c = add(add(center, scale(r_hat, big_r)), scale(plane_n, z_cyl));
                    if norm(sub(pool[vc], expected_c)) > bands.identity {
                        return Err(blend_refusal(
                            "consumed cylinder opposite vertex deviates from rim offset",
                        ));
                    }
                    let vp = if let Some(v_pole) = pole_vertex {
                        v_pole
                    } else {
                        let pt_p = add(center, scale(r_hat, r_plane));
                        let pid = pool.len();
                        pool.push(pt_p);
                        pid
                    };
                    p_ring.push(vp);
                    c_ring.push(vc);
                    rad_hats.push(r_hat);
                }
            } else if let Some(split_idx) = split_opt {
                let segs_k = split_idx.len() - 1;
                for t in 0..segs_k {
                    let rv_a = ring[a + t];
                    let rv_b = ring[(a + t + 1) % base_len];
                    let j0 = split_idx[t];
                    let j1 = split_idx[t + 1];
                    let mut mids_p = Vec::with_capacity((j1 - j0).saturating_sub(1));
                    for s in 0..(j1 - j0) {
                        let vc = non_rim[j0 + s];
                        let r_hat = rad_hat_of(pool[vc]).ok_or_else(|| {
                            blend_refusal("consumed cylinder opposite vertex sits on axis")
                        })?;
                        let expected_c =
                            add(add(center, scale(r_hat, big_r)), scale(plane_n, z_cyl));
                        if norm(sub(pool[vc], expected_c)) > bands.identity {
                            return Err(blend_refusal(
                                "consumed cylinder opposite vertex deviates from rim offset",
                            ));
                        }
                        let vp = if let Some(v_pole) = pole_vertex {
                            v_pole
                        } else {
                            let pt_p = add(center, scale(r_hat, r_plane));
                            let pid = pool.len();
                            pool.push(pt_p);
                            pid
                        };
                        p_ring.push(vp);
                        c_ring.push(vc);
                        rad_hats.push(r_hat);
                        if s == 0 {
                            old_to_p.insert(rv_a, vp);
                            old_to_c.insert(rv_a, vc);
                        } else if pole_vertex.is_none() {
                            mids_p.push(vp);
                        }
                    }
                    if !mids_p.is_empty() {
                        seg_mid_p.insert((rv_a, rv_b), mids_p);
                    }
                }
            }
        }
    } else {
        p_ring.reserve(base_len * sub_per_seg);
        c_ring.reserve(base_len * sub_per_seg);
        rad_hats.reserve(base_len * sub_per_seg);
        for i in 0..base_len {
            if i > 0
                && ring_cyl_faces.len() == base_len
                && ring_cyl_faces[i] != ring_cyl_faces[i - 1]
            {
                seam_bounds.push(p_ring.len());
            }
            let rv_a = ring[i];
            let rv_b = ring[(i + 1) % base_len];
            let ra = base_hats[i];
            let rb = base_hats[(i + 1) % base_len];
            let d_ang = {
                let c = dot(ra, rb).clamp(-1.0, 1.0);
                let s = dot(cross(ra, rb), turn_axis_base);
                let mut a = s.atan2(c);
                if a <= 0.0 {
                    a += std::f64::consts::TAU;
                }
                a
            };
            let tang = cross(turn_axis_base, ra);
            let mut mids_p = Vec::with_capacity(sub_per_seg.saturating_sub(1));
            let mut mids_c = Vec::with_capacity(sub_per_seg.saturating_sub(1));
            for s in 0..sub_per_seg {
                let r_hat = if s == 0 {
                    ra
                } else {
                    let ang = d_ang * (s as f64 / sub_per_seg as f64);
                    normalize(add(scale(ra, ang.cos()), scale(tang, ang.sin()))).unwrap_or(ra)
                };
                rad_hats.push(r_hat);
                let vp = if let Some(v_pole) = pole_vertex {
                    v_pole
                } else {
                    let pt_p = add(center, scale(r_hat, r_plane));
                    let idx = pool.len();
                    pool.push(pt_p);
                    idx
                };
                let pt_c = add(add(center, scale(r_hat, big_r)), scale(plane_n, z_cyl));
                let vc = {
                    let idx = pool.len();
                    pool.push(pt_c);
                    idx
                };
                p_ring.push(vp);
                c_ring.push(vc);
                if s == 0 {
                    old_to_p.insert(rv_a, vp);
                    old_to_c.insert(rv_a, vc);
                } else {
                    if pole_vertex.is_none() {
                        mids_p.push(vp);
                    }
                    mids_c.push(vc);
                }
            }
            if !mids_p.is_empty() {
                seg_mid_p.insert((rv_a, rv_b), mids_p);
            }
            if !mids_c.is_empty() {
                mids_c.reverse();
                seg_mid_c.insert((rv_b, rv_a), mids_c);
            }
        }
    }
    let ring_len = p_ring.len();
    seam_bounds.push(ring_len);

    let mut affected: BTreeSet<usize> = BTreeSet::new();
    affected.insert(plane_fi);
    let mut new_faces: Vec<FacePatchSpec> = Vec::new();

    if plane_consumed {
        super::dlog::record("blend", "trim_consumed_planar_face")
            .outcome("rim_plane_pole_collapsed")
            .point(center)
            .emit();
    } else {
        // 1. Rebuild the planar face `plane_fi`, replacing the rim ring vertices with `p_ring`.
        let orig_plane = &faces[plane_fi];
        let map_plane_loop = |lp: &[usize]| -> Vec<usize> {
            if adopted_direct_rim && !lp.is_empty() && lp.iter().all(|v| rim_vert_set.contains(v)) {
                return p_ring.clone();
            }
            let mut out = Vec::with_capacity(lp.len() * sub_per_seg);
            let n = lp.len();
            for k in 0..n {
                let a = lp[k];
                let b = lp[(k + 1) % n];
                out.push(old_to_p.get(&a).copied().unwrap_or(a));
                if let Some(mids) = seg_mid_p.get(&(a, b)) {
                    out.extend_from_slice(mids);
                } else if let Some(mids) = seg_mid_p.get(&(b, a)) {
                    out.extend(mids.iter().rev().copied());
                }
            }
            out
        };
        let new_plane_outer = map_plane_loop(&orig_plane.outer);
        let new_plane_holes: Vec<Vec<usize>> =
            orig_plane.holes.iter().map(|h| map_plane_loop(h)).collect();

        let plane_face = FacePatchSpec {
            id: orig_plane.id,
            group_id: orig_plane.group_id,
            carrier: orig_plane.carrier.clone(),
            outer: new_plane_outer,
            holes: new_plane_holes,
            provenance: orig_plane.provenance,
        };
        if !super::result_table::is_vanishing_face(&pool, &plane_face) {
            validate_trimmed_planar_face_with_bands(
                &pool,
                &plane_face.outer,
                &plane_face.holes,
                plane_origin,
                plane_n,
                plane_u,
                plane_v,
                &bands,
            )?;
        }
        new_faces.push(plane_face);
    }

    // 2. Rebuild every cylinder patch face in `cyl_faces` (or prune when consumed to zero height).
    let map_cyl_loop = |lp: &[usize]| -> Vec<usize> {
        let mut out = Vec::with_capacity(lp.len() * sub_per_seg);
        let n = lp.len();
        for k in 0..n {
            let a = lp[k];
            let b = lp[(k + 1) % n];
            out.push(old_to_c.get(&a).copied().unwrap_or(a));
            if let Some(mids) = seg_mid_c.get(&(a, b)) {
                out.extend_from_slice(mids);
            } else if let Some(mids) = seg_mid_c.get(&(b, a)) {
                out.extend(mids.iter().rev().copied());
            }
        }
        out
    };
    if cyl_consumed {
        for &cf in &cyl_faces {
            affected.insert(cf);
        }
        super::dlog::record("blend", "trim_consumed_curved_strip")
            .outcome("rim_cylinder_consumed")
            .point(center)
            .emit();
    } else {
        for &cf in &cyl_faces {
            affected.insert(cf);
            let orig_cyl = &faces[cf];
            let new_outer = map_cyl_loop(&orig_cyl.outer);
            let new_holes: Vec<Vec<usize>> =
                orig_cyl.holes.iter().map(|h| map_cyl_loop(h)).collect();
            let updated_net = rebuild_trimmed_cylinder_net(
                &pool,
                &new_outer,
                center,
                plane_n,
                cyl_r,
                outward_radial,
            );
            new_faces.push(FacePatchSpec {
                id: orig_cyl.id,
                group_id: orig_cyl.group_id,
                carrier: FaceCarrier::Cylinder {
                    origin: cyl_origin,
                    axis: cyl_axis,
                    radius: cyl_r,
                    outward_radial,
                    net: updated_net,
                },
                outer: new_outer,
                holes: new_holes,
                provenance: orig_cyl.provenance,
            });
        }
    }

    // 3. Author exact blend band patches around the full circle!
    let max_chunk_segs = (ring_len / 4).max(1);
    let mut chunk_bounds: Vec<usize> = vec![0];
    for w in seam_bounds.windows(2) {
        let (a, b) = (w[0], w[1]);
        let span = b - a;
        let parts = span.div_ceil(max_chunk_segs).max(1);
        for p in 1..=parts {
            chunk_bounds.push(a + (p * span) / parts);
        }
    }
    let num_chunks = chunk_bounds.len().saturating_sub(1);
    let blend_gid = hash_authored_face(table.revision(), b"rim_blend_grp", idx as u64);

    if kind.is_fillet() {
        let n_lat = ARC_CHORDS;
        let mut lat_rings: Vec<Vec<usize>> = Vec::with_capacity(n_lat + 1);
        lat_rings.push(p_ring.clone());
        for s in 1..n_lat {
            let theta = std::f64::consts::FRAC_PI_2 * (s as f64 / n_lat as f64);
            let mut lr = Vec::with_capacity(ring_len);
            for i in 0..ring_len {
                let r_hat = rad_hats[i];
                let tc = add(
                    add(center, scale(r_hat, r_center)),
                    scale(plane_n, z_center),
                );
                let e_plane = scale(plane_n, -cyl_side);
                let e_cyl = scale(r_hat, -radial_sign);
                let pt = add(
                    tc,
                    add(
                        scale(e_plane, size * theta.cos()),
                        scale(e_cyl, size * theta.sin()),
                    ),
                );
                let vid = pool.len();
                pool.push(pt);
                lr.push(vid);
            }
            lat_rings.push(lr);
        }
        lat_rings.push(c_ring.clone());

        let r0 = rad_hats[0];
        let r1 = rad_hats[1 % ring_len];
        let ring_ccw_around_plane_n = dot(cross(r0, r1), plane_n) > 0.0;

        for ci in 0..num_chunks {
            let i_start = chunk_bounds[ci];
            let i_end = chunk_bounds[ci + 1];
            let segs = i_end - i_start;
            if segs == 0 {
                continue;
            }
            let loop_verts = if let Some(v_pole) = pole_vertex {
                let mut lv = Vec::with_capacity(1 + segs + 2 * n_lat);
                lv.push(v_pole);
                for s in 1..=n_lat {
                    lv.push(lat_rings[s][i_start % ring_len]);
                }
                for k in (i_start + 1)..=i_end {
                    lv.push(lat_rings[n_lat][k % ring_len]);
                }
                for s in (1..n_lat).rev() {
                    lv.push(lat_rings[s][i_end % ring_len]);
                }
                lv
            } else {
                let mut lv = Vec::with_capacity(2 * segs + 2 * n_lat);
                for k in (i_start..=i_end).rev() {
                    lv.push(lat_rings[0][k % ring_len]);
                }
                for s in 1..=n_lat {
                    lv.push(lat_rings[s][i_start % ring_len]);
                }
                for k in (i_start + 1)..=i_end {
                    lv.push(lat_rings[n_lat][k % ring_len]);
                }
                for s in (1..n_lat).rev() {
                    lv.push(lat_rings[s][i_end % ring_len]);
                }
                lv
            };

            let net = build_torus_rim_patch_net(
                center,
                plane_n,
                r_center,
                z_center,
                size,
                cyl_side,
                radial_sign,
                &rad_hats,
                i_start,
                i_end,
                ring_len,
                n_lat,
                ring_ccw_around_plane_n,
                plane_consumed,
            );
            let fid = hash_authored_face(
                table.revision(),
                b"rim_torus",
                ((idx as u64) << 16) | (ci as u64),
            );
            let carrier = if plane_consumed && r_center.abs() <= bands.identity {
                FaceCarrier::Sphere {
                    center: add(center, scale(plane_n, z_center)),
                    radius: size,
                    outward_radial: torus_outward,
                    net,
                }
            } else {
                FaceCarrier::Torus {
                    center: add(center, scale(plane_n, z_center)),
                    axis: plane_n,
                    major_radius: r_center.max(0.0),
                    minor_radius: size,
                    outward_radial: torus_outward,
                    net,
                }
            };
            new_faces.push(FacePatchSpec {
                id: fid,
                group_id: blend_gid,
                carrier,
                outer: loop_verts,
                holes: Vec::new(),
                provenance: None,
            });
        }
    } else {
        // Chamfer Rim: exact revolved linear segment (frustum or full cone) in seam-aligned patches!
        let r0 = rad_hats[0];
        let r1 = rad_hats[1 % ring_len];
        let ring_ccw_around_plane_n = dot(cross(r0, r1), plane_n) > 0.0;

        let r_plane_eff = if plane_consumed { 0.0 } else { r_plane };
        let h_apex = z_cyl * r_plane_eff / (r_plane_eff - big_r);
        let apex = add(center, scale(plane_n, h_apex));
        let half_angle = d_plane.atan2(d_cyl);

        for ci in 0..num_chunks {
            let i_start = chunk_bounds[ci];
            let i_end = chunk_bounds[ci + 1];
            let segs = i_end - i_start;
            if segs == 0 {
                continue;
            }
            let loop_verts = if let Some(v_pole) = pole_vertex {
                let mut lv = Vec::with_capacity(segs + 2);
                lv.push(v_pole);
                for k in i_start..=i_end {
                    lv.push(c_ring[k % ring_len]);
                }
                lv
            } else {
                let mut lv = Vec::with_capacity(2 * (segs + 1));
                for k in (i_start..=i_end).rev() {
                    lv.push(p_ring[k % ring_len]);
                }
                for k in i_start..=i_end {
                    lv.push(c_ring[k % ring_len]);
                }
                lv
            };
            let net = build_cone_rim_patch_net(
                center,
                plane_n,
                r_plane_eff,
                big_r,
                z_cyl,
                &rad_hats,
                i_start,
                i_end,
                ring_len,
                ring_ccw_around_plane_n,
                plane_consumed,
            );
            let fid = hash_authored_face(
                table.revision(),
                b"rim_cone",
                ((idx as u64) << 16) | (ci as u64),
            );
            new_faces.push(FacePatchSpec {
                id: fid,
                group_id: blend_gid,
                carrier: FaceCarrier::Cone {
                    apex,
                    axis: plane_n,
                    half_angle,
                    outward_radial: torus_outward,
                    net,
                },
                outer: loop_verts,
                holes: Vec::new(),
                provenance: None,
            });
        }
    }

    table.replace_faces(pool, &affected, new_faces)
}

/// Builds an exact degree-(2,2) rational torus patch net for one rim chunk
/// matching the loop `[p_ring[i_end..=i_start], down meridian at i_start,
/// c_ring[i_start+1..=i_end], up meridian at i_end]` (or collapsed pole at `v = 0`).
#[allow(clippy::too_many_arguments)]
fn build_torus_rim_patch_net(
    center: [f64; 3],
    plane_n: [f64; 3],
    r_center: f64,
    z_center: f64,
    r_minor: f64,
    cyl_side: f64,
    radial_sign: f64,
    rad_hats: &[[f64; 3]],
    i_start: usize,
    i_end: usize,
    ring_len: usize,
    n_lat: usize,
    ring_ccw: bool,
    pole_at_plane: bool,
) -> Option<RationalNet> {
    let segs = i_end - i_start;
    let r_a = rad_hats[i_start % ring_len];
    let r_b = rad_hats[i_end % ring_len];
    let turn_axis = if ring_ccw { plane_n } else { neg(plane_n) };
    // Compute exact sweep angle from `r_a` to `r_b` around `turn_axis`.
    let c = dot(r_a, r_b).clamp(-1.0, 1.0);
    let s = dot(cross(r_a, r_b), turn_axis);
    let mut turn = s.atan2(c);
    if turn <= 1.0e-9 {
        turn += std::f64::consts::TAU;
    }
    if turn >= std::f64::consts::PI - 1.0e-3 {
        return None;
    }
    let half_turn = 0.5 * turn;
    let wu = half_turn.cos();
    let wv = std::f64::consts::FRAC_1_SQRT_2; // quarter-circle section!

    let r_mid = normalize(add(r_a, r_b))?;
    let r_ctrl = [r_b, scale(r_mid, 1.0 / wu), r_a];
    let wus = [1.0, wu, 1.0];
    let wvs = [1.0, wv, 1.0];

    let _ = scale(plane_n, -cyl_side);
    let r_p = if pole_at_plane { 0.0 } else { r_center };
    let radii_j = [
        r_p,
        r_center - radial_sign * r_minor,
        r_center - radial_sign * r_minor,
    ];
    let zs_j = [0.0, 0.0, z_center];

    let mut points = vec![[0.0; 3]; 9];
    let mut weights = vec![0.0; 9];
    for j in 0..3 {
        for i in 0..3 {
            let p = add(
                add(center, scale(r_ctrl[i], radii_j[j])),
                scale(plane_n, zs_j[j]),
            );
            points[i + 3 * j] = p;
            weights[i + 3 * j] = wus[i] * wvs[j];
        }
    }

    let arc_u = |k: usize| -> f64 {
        let r_k = rad_hats[k % ring_len];
        let ck = dot(r_b, r_k).clamp(-1.0, 1.0);
        let sk = dot(cross(r_b, r_k), neg(turn_axis));
        let alpha = sk.atan2(ck).clamp(0.0, turn);
        rational_quad_arc_param(alpha, turn)
    };
    let lat_v = |s: usize| -> f64 {
        let th = std::f64::consts::FRAC_PI_2 * (s as f64 / n_lat as f64);
        rational_quad_arc_param(th, std::f64::consts::FRAC_PI_2)
    };

    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    if pole_at_plane {
        let mut loop_uv = Vec::with_capacity(1 + segs + 2 * n_lat);
        loop_uv.push([0.0, 0.0]);
        for s in 1..=n_lat {
            loop_uv.push([1.0, lat_v(s)]);
        }
        for k in (i_start + 1)..=i_end {
            loop_uv.push([arc_u(k), 1.0]);
        }
        for s in (1..n_lat).rev() {
            loop_uv.push([0.0, lat_v(s)]);
        }
        return RationalNet::from_parts_with_pole(
            2,
            2,
            knots.clone(),
            knots,
            points,
            weights,
            loop_uv,
            0,
            [1.0, 0.0],
        );
    }

    let mut loop_uv = Vec::with_capacity(2 * segs + 2 * n_lat);
    for k in (i_start..=i_end).rev() {
        loop_uv.push([arc_u(k), 0.0]);
    }
    for s in 1..=n_lat {
        loop_uv.push([1.0, lat_v(s)]);
    }
    for k in (i_start + 1)..=i_end {
        loop_uv.push([arc_u(k), 1.0]);
    }
    for s in (1..n_lat).rev() {
        loop_uv.push([0.0, lat_v(s)]);
    }

    RationalNet::from_parts(2, 2, knots.clone(), knots, points, weights, loop_uv)
}

/// Builds an exact degree-(2,1) rational cone frustum patch net for a chamfer rim chunk
/// (or full cone with collapsed apex pole at `v = 0`).
#[allow(clippy::too_many_arguments)]
fn build_cone_rim_patch_net(
    center: [f64; 3],
    plane_n: [f64; 3],
    r_plane: f64,
    r_cyl: f64,
    z_cyl: f64,
    rad_hats: &[[f64; 3]],
    i_start: usize,
    i_end: usize,
    ring_len: usize,
    ring_ccw: bool,
    pole_at_plane: bool,
) -> Option<RationalNet> {
    let segs = i_end - i_start;
    let r_a = rad_hats[i_start % ring_len];
    let r_b = rad_hats[i_end % ring_len];
    let turn_axis = if ring_ccw { plane_n } else { neg(plane_n) };
    let c = dot(r_a, r_b).clamp(-1.0, 1.0);
    let s = dot(cross(r_a, r_b), turn_axis);
    let mut turn = s.atan2(c);
    if turn <= 1.0e-9 {
        turn += std::f64::consts::TAU;
    }
    if turn >= std::f64::consts::PI - 1.0e-3 {
        return None;
    }
    let wu = (0.5 * turn).cos();
    let r_mid = normalize(add(r_a, r_b))?;
    let r_ctrl = [r_b, scale(r_mid, 1.0 / wu), r_a];

    let mut points = Vec::with_capacity(6);
    for rc in r_ctrl {
        points.push(if pole_at_plane {
            center
        } else {
            add(center, scale(rc, r_plane))
        });
    }
    for rc in r_ctrl {
        points.push(add(add(center, scale(rc, r_cyl)), scale(plane_n, z_cyl)));
    }
    let weights = vec![1.0, wu, 1.0, 1.0, wu, 1.0];
    let arc_u = |k: usize| -> f64 {
        let r_k = rad_hats[k % ring_len];
        let ck = dot(r_b, r_k).clamp(-1.0, 1.0);
        let sk = dot(cross(r_b, r_k), neg(turn_axis));
        let alpha = sk.atan2(ck).clamp(0.0, turn);
        rational_quad_arc_param(alpha, turn)
    };
    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
    if pole_at_plane {
        let mut loop_uv = Vec::with_capacity(segs + 2);
        loop_uv.push([0.0, 0.0]);
        for k in i_start..=i_end {
            loop_uv.push([arc_u(k), 1.0]);
        }
        return RationalNet::from_parts_with_pole(
            2,
            1,
            knots_u,
            knots_v,
            points,
            weights,
            loop_uv,
            0,
            [1.0, 0.0],
        );
    }
    let mut loop_uv = Vec::with_capacity(2 * (segs + 1));
    for k in (i_start..=i_end).rev() {
        loop_uv.push([arc_u(k), 0.0]);
    }
    for k in i_start..=i_end {
        loop_uv.push([arc_u(k), 1.0]);
    }
    RationalNet::from_parts(2, 1, knots_u, knots_v, points, weights, loop_uv)
}

/// Rebuilds an exact degree-(2,1) rational net for a trimmed cylindrical face patch.
fn rebuild_trimmed_cylinder_net(
    pool: &[[f64; 3]],
    outer: &[usize],
    origin: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    outward_radial: bool,
) -> Option<RationalNet> {
    if outer.len() < 4 {
        return None;
    }
    let (u_ax, v_ax) = plane_basis(axis);
    let mut angles = Vec::with_capacity(outer.len());
    let mut hs = Vec::with_capacity(outer.len());
    for &vi in outer {
        let rel = sub(pool[vi], origin);
        let h = dot(rel, axis);
        let rad = sub(rel, scale(axis, h));
        let ang = dot(rad, v_ax).atan2(dot(rad, u_ax));
        angles.push(ang);
        hs.push(h);
    }
    // Unwrap angles continuously relative to `angles[0]`.
    let a0 = angles[0];
    let mut unwrapped = Vec::with_capacity(angles.len());
    for &a in &angles {
        let mut da = a - a0;
        while da > std::f64::consts::PI {
            da -= std::f64::consts::TAU;
        }
        while da < -std::f64::consts::PI {
            da += std::f64::consts::TAU;
        }
        unwrapped.push(a0 + da);
    }
    let a_min = unwrapped.iter().copied().fold(f64::INFINITY, f64::min);
    let a_max = unwrapped.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let h_min = hs.iter().copied().fold(f64::INFINITY, f64::min);
    let h_max = hs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = a_max - a_min;
    let dh = h_max - h_min;
    if !(span > 1.0e-6 && span < std::f64::consts::PI - 1.0e-3 && dh > 1.0e-9) {
        return None;
    }
    let wu = (0.5 * span).cos();
    let rad_at = |ang: f64| add(scale(u_ax, ang.cos()), scale(v_ax, ang.sin()));
    let r_start = rad_at(a_min);
    let r_mid = rad_at(0.5 * (a_min + a_max));
    let r_end = rad_at(a_max);
    let r_ctrl = [r_start, scale(r_mid, 1.0 / wu), r_end];

    let mut points = Vec::with_capacity(6);
    for rc in r_ctrl {
        points.push(add(add(origin, scale(axis, h_min)), scale(rc, radius)));
    }
    for rc in r_ctrl {
        points.push(add(add(origin, scale(axis, h_max)), scale(rc, radius)));
    }
    // Match parameterization orientation to `outward_radial`:
    // With u increasing with angle and v increasing with h, `du x dv` points radially OUTWARD!
    // That is always right-handed; loop_uv orientation follows the face's outer loop orientation!
    let _ = outward_radial;
    let weights = vec![1.0, wu, 1.0, 1.0, wu, 1.0];
    let mut loop_uv = Vec::with_capacity(outer.len());
    for (&ang, &h) in unwrapped.iter().zip(hs.iter()) {
        let alpha = (ang - a_min).clamp(0.0, span);
        let u = rational_quad_arc_param(alpha, span);
        let v = ((h - h_min) / dh).clamp(0.0, 1.0);
        loop_uv.push([u, v]);
    }
    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
    RationalNet::from_parts(2, 1, knots_u, knots_v, points, weights, loop_uv)
}

// ============================================================================
// §7 Admissibility & Geometry Helpers
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub(crate) fn validate_trimmed_planar_face_with_bands(
    pool: &[[f64; 3]],
    outer: &[usize],
    holes: &[Vec<usize>],
    origin: [f64; 3],
    _normal: [f64; 3],
    u_axis: [f64; 3],
    v_axis: [f64; 3],
    bands: &BlendBands,
) -> Result<(), Cause> {
    let proj = |lp: &[usize]| -> Vec<[f64; 2]> {
        lp.iter()
            .map(|&vi| {
                let rel = sub(pool[vi], origin);
                [dot(rel, u_axis), dot(rel, v_axis)]
            })
            .collect()
    };
    let o2 = proj(outer);
    let area = signed_area_2d(&o2);
    let perim = perimeter_2d(&o2);
    let min_area = (bands.exact * perim * 1.0e-3).max(1.0e-24); // H-3: scaled by bands.exact * perim
    if !(area.is_finite() && area > min_area) {
        return Err(blend_overrun_refusal(
            "trimmed planar face inverted or collapsed to zero area",
        ));
    }
    if polygon_self_intersects_2d(&o2) {
        return Err(blend_overrun_refusal(
            "trimmed planar face boundary self-intersects (oversized blend)",
        ));
    }
    for hole in holes {
        let h2 = proj(hole);
        let h_area = signed_area_2d(&h2);
        let h_perim = perimeter_2d(&h2);
        let h_min_area = (bands.exact * h_perim * 1.0e-3).max(1.0e-24); // H-3: scaled by bands.exact * perim
        if !(h_area.is_finite() && h_area < -h_min_area) {
            return Err(blend_overrun_refusal(
                "trimmed planar face hole inverted or collapsed",
            ));
        }
        for &pt in &h2 {
            if !point_in_polygon_2d(pt, &o2) {
                return Err(blend_overrun_refusal(
                    "blend intruded into or crossed an interior hole on a support face",
                ));
            }
        }
        if loops_intersect_2d(&o2, &h2) {
            return Err(blend_overrun_refusal(
                "blend boundary intersects an interior hole on a support face",
            ));
        }
    }
    Ok(())
}

fn perimeter_2d(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    let mut p = 0.0;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        p += (b[0] - a[0]).hypot(b[1] - a[1]);
    }
    p
}

fn signed_area_2d(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    let mut sum = 0.0;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

fn seg_properly_intersects_2d(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let orient = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    let scale = (b[0] - a[0])
        .hypot(b[1] - a[1])
        .max((d[0] - c[0]).hypot(d[1] - c[1]))
        .max(1.0e-12); // H-3: segment length floor
    let eps = 1.0e-11 * scale * scale; // H-3: scaled by segment scale^2
    ((o1 > eps && o2 < -eps) || (o1 < -eps && o2 > eps))
        && ((o3 > eps && o4 < -eps) || (o3 < -eps && o4 > eps))
}

fn polygon_self_intersects_2d(poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let c = poly[j];
            let d = poly[(j + 1) % n];
            if seg_properly_intersects_2d(a, b, c, d) {
                return true;
            }
        }
    }
    false
}

fn loops_intersect_2d(a_loop: &[[f64; 2]], b_loop: &[[f64; 2]]) -> bool {
    let na = a_loop.len();
    let nb = b_loop.len();
    for i in 0..na {
        let a0 = a_loop[i];
        let a1 = a_loop[(i + 1) % na];
        for j in 0..nb {
            let b0 = b_loop[j];
            let b1 = b_loop[(j + 1) % nb];
            if seg_properly_intersects_2d(a0, a1, b0, b1) {
                return true;
            }
        }
    }
    false
}

fn point_in_polygon_2d(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x_int = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x_int {
                inside = !inside;
            }
        }
    }
    inside
}

fn push_v(pool: &mut Vec<[f64; 3]>, pt: [f64; 3]) -> usize {
    let idx = pool.len();
    pool.push(pt);
    idx
}

fn dedup_consecutive(seq: Vec<usize>) -> Vec<usize> {
    let mut out = Vec::with_capacity(seq.len());
    for v in seq {
        if out.last() != Some(&v) {
            out.push(v);
        }
    }
    out
}

fn dedup_consecutive_cycle(seq: Vec<usize>) -> Vec<usize> {
    let mut out = dedup_consecutive(seq);
    while out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

pub(crate) fn newell_normal_3d(pool: &[[f64; 3]], loop_v: &[usize]) -> [f64; 3] {
    let n = loop_v.len();
    let mut acc = [0.0; 3];
    for i in 0..n {
        let a = pool[loop_v[i]];
        let b = pool[loop_v[(i + 1) % n]];
        acc[0] += (a[1] - b[1]) * (a[2] + b[2]);
        acc[1] += (a[2] - b[2]) * (a[0] + b[0]);
        acc[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    acc
}

fn canonical_pair(a: usize, b: usize, orig_vert_count: usize) -> (usize, usize) {
    let a_orig = a < orig_vert_count;
    let b_orig = b < orig_vert_count;
    match (a_orig, b_orig) {
        (true, false) => (a, b),
        (false, true) => (b, a),
        _ => (a.min(b), a.max(b)),
    }
}

fn record_snap_eta(gap: f64, bands: &BlendBands, worst_snap_eta: &mut Option<f64>) {
    if gap > bands.exact {
        *worst_snap_eta = Some(worst_snap_eta.map_or(gap, |w| w.max(gap)));
    }
}

/// Resolves a chamfer/blend setback point against existing vertices on `candidate_faces`
/// within `IdentityDisplacement`, snapping to the canonical existing vertex id when hit.
fn solve_degenerate_chamfer_point(
    pt: [f64; 3],
    candidate_faces: &[usize],
    exclude_v: usize,
    faces: &[super::result_table::ResultFace],
    pool: &mut Vec<[f64; 3]>,
    bands: &BlendBands,
    worst_snap_eta: &mut Option<f64>,
) -> usize {
    let mut candidates = BTreeSet::new();
    for &fi in candidate_faces {
        if let Some(f) = faces.get(fi) {
            for &vi in f.outer.iter().chain(f.holes.iter().flatten()) {
                if vi != exclude_v {
                    candidates.insert(vi);
                }
            }
        }
    }
    let mut best: Option<(usize, f64)> = None;
    for vi in candidates {
        let gap = norm(sub(pt, pool[vi]));
        if gap <= bands.identity && best.is_none_or(|(_, bg)| gap < bg) {
            best = Some((vi, gap));
        }
    }
    if let Some((vi, gap)) = best {
        let grade = if gap <= bands.exact {
            P2Grade::Certified
        } else {
            record_snap_eta(gap, bands, worst_snap_eta);
            P2Grade::Snapped { eta: gap }
        };
        let outcome = if matches!(grade, P2Grade::Certified) {
            "exact"
        } else {
            "snapped"
        };
        super::dlog::record("blend", "solve_degenerate_chamfer_point")
            .outcome(outcome)
            .gap(gap, "identity", bands.identity)
            .point(pool[vi])
            .emit();
        vi
    } else {
        push_v(pool, pt)
    }
}

fn weld_lookup(map: &BTreeMap<usize, usize>, mut v: usize) -> usize {
    while let Some(&next) = map.get(&v) {
        if next == v {
            break;
        }
        v = next;
    }
    v
}

fn apply_weld_map(
    weld_pairs: &BTreeMap<usize, usize>,
    end_curves: &mut [[Option<EndCurve>; 2]],
    face_vert_replacements: &mut HashMap<(usize, usize), Vec<usize>>,
    extra_corner_faces: &mut [FacePatchSpec],
) {
    if weld_pairs.is_empty() {
        return;
    }
    for pair in end_curves.iter_mut() {
        for slot in pair.iter_mut().flatten() {
            for v in &mut slot.verts {
                *v = weld_lookup(weld_pairs, *v);
            }
            if slot.ctrl.is_none() {
                slot.verts = dedup_consecutive(std::mem::take(&mut slot.verts));
            }
        }
    }
    for seq in face_vert_replacements.values_mut() {
        for v in seq.iter_mut() {
            *v = weld_lookup(weld_pairs, *v);
        }
        *seq = dedup_consecutive(std::mem::take(seq));
    }
    for face in extra_corner_faces.iter_mut() {
        for v in &mut face.outer {
            *v = weld_lookup(weld_pairs, *v);
        }
        face.outer = dedup_consecutive_cycle(std::mem::take(&mut face.outer));
    }
}

/// Unifies coincident spring vertices created by meeting fillets/chamfers on
/// shared affected faces before loop reconstruction.
#[allow(clippy::too_many_arguments)]
fn resolve_meeting_round_star(
    affected_faces: &BTreeSet<usize>,
    specs: &[PlanarEdgeSpec],
    end_curves: &mut [[Option<EndCurve>; 2]],
    face_vert_replacements: &mut HashMap<(usize, usize), Vec<usize>>,
    extra_corner_faces: &mut [FacePatchSpec],
    pool: &mut Vec<[f64; 3]>,
    orig_vert_count: usize,
    bands: &BlendBands,
    worst_snap_eta: &mut Option<f64>,
) {
    let mut by_face: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (&(fi, _), seq) in face_vert_replacements.iter() {
        let entry = by_face.entry(fi).or_default();
        for &rv in seq {
            entry.insert(rv);
        }
    }
    for (si, sp) in specs.iter().enumerate() {
        for curve in end_curves[si].iter().flatten() {
            if let Some(&vl) = curve.verts.first() {
                by_face.entry(sp.f_left).or_default().insert(vl);
            }
            if let Some(&vr) = curve.verts.last() {
                by_face.entry(sp.f_right).or_default().insert(vr);
            }
        }
    }

    let mut weld_pairs: BTreeMap<usize, usize> = BTreeMap::new();
    for &fi in affected_faces {
        let Some(verts_set) = by_face.get(&fi) else {
            continue;
        };
        let list: Vec<usize> = verts_set.iter().copied().collect();
        for i in 0..list.len() {
            for j in (i + 1)..list.len() {
                let a = weld_lookup(&weld_pairs, list[i]);
                let b = weld_lookup(&weld_pairs, list[j]);
                if a == b || (a < orig_vert_count && b < orig_vert_count) {
                    continue;
                }
                let gap = norm(sub(pool[a], pool[b]));
                if gap <= bands.identity {
                    let (keep, drop_v) = canonical_pair(a, b, orig_vert_count);
                    weld_pairs.insert(drop_v, keep);
                    record_snap_eta(gap, bands, worst_snap_eta);
                    let outcome = if gap <= bands.exact {
                        "exact"
                    } else {
                        "snapped"
                    };
                    super::dlog::record("blend", "resolve_meeting_round_star")
                        .outcome(outcome)
                        .gap(gap, "identity", bands.identity)
                        .point(pool[keep])
                        .emit();
                }
            }
        }
    }
    apply_weld_map(
        &weld_pairs,
        end_curves,
        face_vert_replacements,
        extra_corner_faces,
    );
}

/// Two-way discriminator for a trimmed planar face:
/// - Exact/tangential consumption (`len < 3` or zero width without edge inversion) prunes
///   or passes to `collapse_vanishing_faces`;
/// - Overrun inversion (`dot(new_edge, old_edge) < 0` or negative signed area) refuses
///   atomically with `Proposition::SolidAdmissible` (`P2`).
fn trim_consumed_planar_face(
    fi: usize,
    orig: &super::result_table::ResultFace,
    face_vert_replacements: &HashMap<(usize, usize), Vec<usize>>,
    interior_chain_verts: &HashMap<(usize, usize), bool>,
    swallowed_edges: &BTreeSet<(usize, usize)>,
    pool: &[[f64; 3]],
    bands: &BlendBands,
) -> Result<Option<FacePatchSpec>, Cause> {
    let rebuild_loop = |lp: &[usize]| -> Vec<usize> {
        let mut out = Vec::with_capacity(lp.len() + 8);
        for &v in lp {
            if interior_chain_verts.contains_key(&(fi, v)) {
                continue;
            }
            if let Some(repl) = face_vert_replacements.get(&(fi, v)) {
                for &rv in repl {
                    if out.last() != Some(&rv) {
                        out.push(rv);
                    }
                }
            } else if out.last() != Some(&v) {
                out.push(v);
            }
        }
        dedup_consecutive_cycle(out)
    };

    // Check orientation non-inversion along surviving outer edges before dropping.
    let n_orig = orig.outer.len();
    for i in 0..n_orig {
        let u = orig.outer[i];
        let v = orig.outer[(i + 1) % n_orig];
        if interior_chain_verts.contains_key(&(fi, u))
            || interior_chain_verts.contains_key(&(fi, v))
            || swallowed_edges.contains(&(u.min(v), u.max(v)))
            || face_vert_replacements
                .get(&(fi, u))
                .is_some_and(Vec::is_empty)
            || face_vert_replacements
                .get(&(fi, v))
                .is_some_and(Vec::is_empty)
        {
            continue;
        }
        let u_end = face_vert_replacements
            .get(&(fi, u))
            .and_then(|s| s.last().copied())
            .unwrap_or(u);
        let v_start = face_vert_replacements
            .get(&(fi, v))
            .and_then(|s| s.first().copied())
            .unwrap_or(v);
        let old_vec = sub(pool[v], pool[u]);
        let new_vec = sub(pool[v_start], pool[u_end]);
        let old_len = norm(old_vec);
        let new_len = norm(new_vec);
        if old_len > bands.identity
            && new_len > bands.identity
            && dot(new_vec, old_vec) < -bands.identity * old_len
        {
            return Err(blend_overrun_refusal(
                "blend setback inverted a support or terminal face edge",
            ));
        }
    }

    let new_outer = rebuild_loop(&orig.outer);
    let mut new_holes = Vec::with_capacity(orig.holes.len());
    for h in &orig.holes {
        let nh = rebuild_loop(h);
        if nh.len() < 3 {
            return Err(blend_overrun_refusal(
                "blend collapsed an interior hole loop",
            ));
        }
        new_holes.push(nh);
    }

    if new_outer.len() < 3 {
        if !orig.holes.is_empty() {
            return Err(blend_overrun_refusal(
                "blend consumed a support face containing an interior hole",
            ));
        }
        super::dlog::record("blend", "trim_consumed_planar_face")
            .outcome("vanished_collapsed_loop")
            .text(|| {
                format!(
                    "face {:?} collapsed to {} vertices",
                    orig.id,
                    new_outer.len()
                )
            })
            .emit();
        return Ok(None);
    }

    let face = FacePatchSpec {
        id: orig.id,
        group_id: orig.group_id,
        carrier: orig.carrier.clone(),
        outer: new_outer,
        holes: new_holes,
        provenance: orig.provenance,
    };
    if let FaceCarrier::Plane {
        origin,
        normal,
        u_axis,
        v_axis,
    } = face.carrier
    {
        let o2: Vec<[f64; 2]> = face
            .outer
            .iter()
            .map(|&vi| {
                let rel = sub(pool[vi], origin);
                [dot(rel, u_axis), dot(rel, v_axis)]
            })
            .collect();
        let area = signed_area_2d(&o2);
        let perim = perimeter_2d(&o2);
        let zero_area_tol = (0.5 * bands.exact * perim).max(1.0e-24); // H-3: scaled by bands.exact * perim
        if area < -zero_area_tol {
            return Err(blend_overrun_refusal(
                "trimmed planar face inverted (negative signed area)",
            ));
        }
        if area.abs() <= zero_area_tol || super::result_table::is_vanishing_face(pool, &face) {
            if !orig.holes.is_empty() {
                return Err(blend_overrun_refusal(
                    "blend consumed a support face containing an interior hole",
                ));
            }
            super::dlog::record("blend", "trim_consumed_planar_face")
                .outcome("vanished_zero_area")
                .gap(area.abs(), "zero_area_tol", zero_area_tol)
                .emit();
            return Ok(Some(face));
        }
        validate_trimmed_planar_face_with_bands(
            pool,
            &face.outer,
            &face.holes,
            origin,
            normal,
            u_axis,
            v_axis,
            bands,
        )?;
    }
    Ok(Some(face))
}

fn insert_unique_replacement(
    map: &mut HashMap<(usize, usize), Vec<usize>>,
    face_idx: usize,
    vert_idx: usize,
    seq: Vec<usize>,
) -> Result<(), Cause> {
    if map.contains_key(&(face_idx, vert_idx)) {
        return Err(blend_refusal(
            "conflicting vertex replacement on same face (unsupported blend interaction)",
        ));
    }
    map.insert((face_idx, vert_idx), seq);
    Ok(())
}

pub(crate) fn eval_rational_quad(
    p0: [f64; 3],
    p1: [f64; 3],
    p2: [f64; 3],
    w1: f64,
    u: f64,
) -> [f64; 3] {
    let b0 = (1.0 - u) * (1.0 - u);
    let b1 = 2.0 * (1.0 - u) * u * w1;
    let b2 = u * u;
    let w = b0 + b1 + b2;
    [
        (b0 * p0[0] + b1 * p1[0] + b2 * p2[0]) / w,
        (b0 * p0[1] + b1 * p1[1] + b2 * p2[1]) / w,
        (b0 * p0[2] + b1 * p1[2] + b2 * p2[2]) / w,
    ]
}

fn intersect_coplanar_lines(
    p1: [f64; 3],
    d1: [f64; 3],
    p2: [f64; 3],
    d2: [f64; 3],
) -> Option<[f64; 3]> {
    let cr = cross(d1, d2);
    let denom = dot(cr, cr);
    if denom < 1.0e-18 {
        return None;
    }
    let t = dot(cross(sub(p2, p1), d2), cr) / denom;
    Some(add(p1, scale(d1, t)))
}

fn solve_3x3(r0: [f64; 3], r1: [f64; 3], r2: [f64; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let det = dot(r0, cross(r1, r2));
    if det.abs() < 1.0e-15 {
        return None;
    }
    let c0 = cross(r1, r2);
    let c1 = cross(r2, r0);
    let c2 = cross(r0, r1);
    let inv = 1.0 / det;
    Some([
        (c0[0] * rhs[0] + c1[0] * rhs[1] + c2[0] * rhs[2]) * inv,
        (c0[1] * rhs[0] + c1[1] * rhs[1] + c2[1] * rhs[2]) * inv,
        (c0[2] * rhs[0] + c1[2] * rhs[1] + c2[2] * rhs[2]) * inv,
    ])
}

/// A blend this builder does not construct. It proves nothing about the
/// blended solid (a fillet as wide as its face exists, but no builder path
/// covers it), so it is `NotBuilt`, never `Disproven`.
pub(crate) fn blend_refusal(detail: &str) -> Cause {
    super::dlog::record("blend", "not_built")
        .outcome("refused")
        .text(|| detail.to_string())
        .emit();
    Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// An admissible-solid overrun refusal: trimming proved that the requested
/// blend inverts or self-intersects a boundary face, attributing the refusal
/// to `Proposition::SolidAdmissible` (`P2`) with `RefusalKind::AssemblyNonManifold`.
pub(crate) fn blend_overrun_refusal(detail: &str) -> Cause {
    super::dlog::record("blend", "overrun")
        .outcome("refused")
        .text(|| detail.to_string())
        .emit();
    Cause::Local {
        backing: Backing::Disproven,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
    .with_subject(Proposition::SolidAdmissible)
}

#[cfg(test)]
mod arc_param_tests {
    use super::*;

    #[test]
    fn rational_quad_arc_param_matches_exact_circle_to_machine_precision() {
        for &span in &[
            std::f64::consts::FRAC_PI_4,
            std::f64::consts::FRAC_PI_2,
            2.0 * std::f64::consts::FRAC_PI_3,
        ] {
            let w = (0.5 * span).cos();
            let p0 = [1.0, 0.0, 0.0];
            let p1 = [(0.5 * span).cos() / w, (0.5 * span).sin() / w, 0.0];
            let p2 = [span.cos(), span.sin(), 0.0];
            for k in 0..=16 {
                let alpha = span * (k as f64) / 16.0;
                let u = rational_quad_arc_param(alpha, span);
                let pt = eval_rational_quad(p0, p1, p2, w, u);
                let exact = [alpha.cos(), alpha.sin(), 0.0];
                let err = norm(sub(pt, exact));
                assert!(err < 1.0e-14, "span={span} alpha={alpha} u={u} err={err}");
            }
        }
    }
}
