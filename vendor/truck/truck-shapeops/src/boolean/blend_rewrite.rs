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

use truck_base::tolerance::{ToleranceCtx, TOLERANCE};
use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};

use super::nary::RationalNet;
use super::result_table::{
    add, cross, dot, hash_authored_face, neg, norm, normalize, plane_basis, scale, sub,
    EdgeCarrier, EdgeConvexity, EdgeHandle, FaceCarrier, FacePatchSpec, ResultTable,
};

/// Minimum dihedral clearance from `pi` in radians for distance-angle chamfers.
const DIHEDRAL_CLEARANCE_RAD: f64 = 1.0e-4; // H-3: dimensionless angle clearance in radians

/// Builds a translation-invariant tolerance context from the bounding-box span of `table`.
pub(crate) fn blend_tol_ctx(table: &ResultTable) -> Result<ToleranceCtx, Cause> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in table.vertices() {
        for k in 0..3 {
            lo[k] = lo[k].min(v.point[k]);
            hi[k] = hi[k].max(v.point[k]);
        }
    }
    let span = (0..3).fold(0.0_f64, |acc, k| acc.max(hi[k] - lo[k]));
    let scale = if span.is_finite() && span > 0.0 {
        span
    } else {
        1.0
    };
    ToleranceCtx::new(scale, TOLERANCE, TOLERANCE, TOLERANCE)
        .map(|c| c.value)
        .map_err(|_| blend_refusal("degenerate model scale for blend tolerance context"))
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

    pub(crate) fn validate(&self, ctx: &ToleranceCtx) -> Result<(), Cause> {
        let min_len = ctx.length_margin();
        let pos = |x: f64| x.is_finite() && x > min_len;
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
                let theta = angle_deg.to_radians();
                if !(angle_deg.is_finite()
                    && theta > ctx.sin_margin()
                    && theta < std::f64::consts::PI - ctx.sin_margin())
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
        ctx: &ToleranceCtx,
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
        let area_tol = area_a.max(area_b) * ctx.sin_margin();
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
        ctx: &ToleranceCtx,
    ) -> Result<(f64, f64), Cause> {
        match self {
            Self::Chamfer { distance } => Ok((*distance, *distance)),
            Self::ChamferTwoDistance {
                distance1,
                distance2,
                ..
            } => {
                let ref_is_a = self.resolve_chamfer_ref_is_a(
                    group_a, group_b, is_plane_a, is_plane_b, area_a, area_b, ctx,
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
                    group_a, group_b, is_plane_a, is_plane_b, area_a, area_b, ctx,
                )?;
                let theta = angle_deg.to_radians();
                if !(theta > ctx.sin_margin()
                    && wedge_angle_rad + theta < std::f64::consts::PI - DIHEDRAL_CLEARANCE_RAD)
                {
                    return Err(blend_refusal("chamfer angle exceeds dihedral wedge limit"));
                }
                let d_other = *distance * theta.sin() / (wedge_angle_rad + theta).sin();
                if !(d_other.is_finite() && d_other > ctx.length_margin()) {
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
fn adaptive_arc_chords(radius: f64) -> usize {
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

/// Applies an atomic analytic boundary rewrite to `table` along `handles`.
///
/// On any admissibility, resolution, or topological failure, returns a typed
/// [`Cause`] and leaves `table` completely unchanged.
pub fn rewrite_blend(
    table: &ResultTable,
    handles: &[EdgeHandle],
    kind: BlendKind,
) -> Result<ResultTable, Cause> {
    let ctx = blend_tol_ctx(table)?;
    kind.validate(&ctx)?;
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

    // Partition into planar-planar straight edges vs periodic circular rim edges.
    let mut straight_handles: Vec<EdgeHandle> = Vec::new();
    let mut rim_handles: Vec<EdgeHandle> = Vec::new();
    let mut curved_handles: Vec<EdgeHandle> = Vec::new();
    for &idx in &selected_indices {
        let edge = &table.all_edges()[idx];
        let fl = &table.faces()[edge.face_left].carrier;
        let fr = &table.faces()[edge.face_right].carrier;
        match (&edge.carrier, fl, fr) {
            (EdgeCarrier::Line { .. }, FaceCarrier::Plane { .. }, FaceCarrier::Plane { .. }) => {
                if !matches!(
                    edge.convexity,
                    EdgeConvexity::Convex | EdgeConvexity::Concave
                ) {
                    return Err(blend_refusal(
                        "planar edge must be strictly convex or concave",
                    ));
                }
                straight_handles.push(edge.handle);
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
            ) if dot(*normal, *axis).abs() >= 1.0 - 1.0e-6 => {
                rim_handles.push(edge.handle);
            }
            // Any other edge between two analytic faces: rolling-ball fillet or
            // chamfer over the curved supports (open edges need planar end faces).
            (_, l, r) if is_analytic(l) && is_analytic(r) => {
                curved_handles.push(edge.handle);
            }
            _ => {
                return Err(blend_refusal(
                    "edge support geometry is outside the admitted analytic blend class",
                ));
            }
        }
    }

    let mut current = table.clone();
    if !straight_handles.is_empty() {
        current = rewrite_planar_network(&current, &straight_handles, &kind, &ctx)?;
    }
    if !rim_handles.is_empty() {
        for rim_h in rim_handles {
            current = rewrite_circular_rim(&current, rim_h, &kind, &ctx)?;
        }
    }
    // Each curved edge is rewritten on the revision the previous one
    // published. A rewrite can renumber the restrictions of a face pair, so a
    // later edge is found again by its face pair and recorded midpoint.
    let targets: Vec<(EdgeHandle, [f64; 3])> = curved_handles
        .iter()
        .map(|&h| {
            let idx = table.resolve_edge(h)?;
            Ok((h, table.all_edges()[idx].carrier.center()))
        })
        .collect::<Result<_, Cause>>()?;
    for (h, mid) in targets {
        let found = current
            .logical_edges()
            .filter(|e| e.handle.face_a == h.face_a && e.handle.face_b == h.face_b)
            .min_by(|x, y| {
                let dx = norm(sub(x.carrier.center(), mid));
                let dy = norm(sub(y.carrier.center(), mid));
                dx.total_cmp(&dy)
            })
            .map(|e| e.handle)
            .unwrap_or(h);
        current = super::blend_curved::rewrite_curved_edge(&current, found, kind.clone())?.0;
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
        if wm <= 0.05 {
            return None;
        }
        let q1 = add(c, scale(em, self.size / wm));
        Some(([q0, q1, q2], wm))
    }

    /// Projects a point `q` along `self.tangent` onto a plane `(plane_pt, plane_n)`.
    fn project_onto_plane(
        &self,
        q: [f64; 3],
        plane_pt: [f64; 3],
        plane_n: [f64; 3],
    ) -> Option<[f64; 3]> {
        let denom = dot(self.tangent, plane_n);
        if denom.abs() < 1.0e-7 {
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
    ctx: &ToleranceCtx,
) -> Result<ResultTable, Cause> {
    let verts = table.vertices();
    let faces = table.faces();
    let scale_ref = verts
        .iter()
        .flat_map(|v| v.point.iter())
        .fold(1.0_f64, |acc, c| acc.max(c.abs()));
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
                kind.resolve_chamfer_distances(gl, gr, true, true, al, ar, beta, ctx)?
            }
        };
        if !(setback_left.is_finite()
            && setback_right.is_finite()
            && setback_left > ctx.length_margin()
            && setback_right > ctx.length_margin())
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

    // 2. Build vertex -> incident selected edges map and vertex -> all incident faces map.
    //    For each selected edge `si`, record `(si, is_end: bool)` (`false` = `v0`, `true` = `v1`).
    let mut sel_at_vertex: BTreeMap<usize, Vec<(usize, bool)>> = BTreeMap::new();
    for (si, sp) in specs.iter().enumerate() {
        sel_at_vertex.entry(sp.v0).or_default().push((si, false));
        sel_at_vertex.entry(sp.v1).or_default().push((si, true));
    }

    let mut faces_at_vertex: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    for (fi, f) in faces.iter().enumerate() {
        for &v in f.outer.iter().chain(f.holes.iter().flatten()) {
            faces_at_vertex.entry(v).or_default().insert(fi);
        }
    }

    // Mutable pool of vertex coordinates (starts with all existing vertices so
    // unaffected faces keep their exact vertex indices).
    let mut pool: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let mut push_vertex = |p: [f64; 3]| -> usize {
        let idx = pool.len();
        pool.push(p);
        idx
    };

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
        let p_v = verts[v].point;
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

                let p_v0 = verts[sp.v0].point;
                let ql_raw = sp.q_left_at(p_v0, 0.0);
                let qr_raw = sp.q_right_at(p_v0, 0.0);
                let ql_pt = sp
                    .project_onto_plane(ql_raw, p_v, n_term)
                    .ok_or_else(|| blend_refusal("terminal plane is parallel to selected edge"))?;
                let qr_pt = sp
                    .project_onto_plane(qr_raw, p_v, n_term)
                    .ok_or_else(|| blend_refusal("terminal plane is parallel to selected edge"))?;

                let (curve_verts, ctrl) = if kind.is_fillet() {
                    let (raw_ctrl, wm) = sp.section_arc_ctrl(p_v0).ok_or_else(|| {
                        blend_refusal("arc dihedral angle too sharp for single quadratic")
                    })?;
                    let c0 = sp
                        .project_onto_plane(raw_ctrl[0], p_v, n_term)
                        .ok_or_else(|| blend_refusal("oblique projection failed"))?;
                    let c1 = sp
                        .project_onto_plane(raw_ctrl[1], p_v, n_term)
                        .ok_or_else(|| blend_refusal("oblique projection failed"))?;
                    let c2 = sp
                        .project_onto_plane(raw_ctrl[2], p_v, n_term)
                        .ok_or_else(|| blend_refusal("oblique projection failed"))?;
                    let mut cvs = Vec::with_capacity(arc_chords + 1);
                    for k in 0..=arc_chords {
                        let u = k as f64 / arc_chords as f64;
                        let pt = if k == 0 {
                            c0
                        } else if k == arc_chords {
                            c2
                        } else {
                            eval_rational_quad(c0, c1, c2, wm, u)
                        };
                        cvs.push(push_vertex(pt));
                    }
                    (cvs, Some(([c0, c1, c2], wm)))
                } else {
                    let vl = push_vertex(ql_pt);
                    let vr = push_vertex(qr_pt);
                    (vec![vl, vr], None)
                };

                let vl = curve_verts[0];
                let vr = *curve_verts
                    .last()
                    .ok_or_else(|| blend_refusal("empty curve"))?;

                // Orientation on F_term:
                // At v0 (edge starts at v0): F_L leaves v0 along edge -> F_L enters v0 from F_term's side,
                // so F_term traverses `F_L_edge -> v0 -> F_R_edge`? Let's derive strictly from half-edges!
                // Blend face traverses:
                // - at v0: `vl -> ... -> vr` (from F_L to F_R).
                //   So F_term MUST traverse `vr -> ... -> vl` (opposite to blend face!).
                // - at v1: blend face traverses `vr -> ... -> vl` (from F_R to F_L).
                //   So F_term MUST traverse `vl -> ... -> vr` (opposite to blend face!).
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
                let (u2_shared, s2_shared_setback, _u2_other) = if s2_shared_is_left {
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
                // or construct an exact asymmetric chamfer step miter when setbacks differ.
                let p1_v0 = verts[sp1.v0].point;
                let p2_v0 = verts[sp2.v0].point;
                if kind.is_fillet() {
                    let (raw1, wm1) = sp1
                        .section_arc_ctrl(p1_v0)
                        .ok_or_else(|| blend_refusal("sharp miter arc"))?;
                    let (raw2, wm2) = sp2
                        .section_arc_ctrl(p2_v0)
                        .ok_or_else(|| blend_refusal("sharp miter arc"))?;
                    let proj =
                        |sp: &PlanarEdgeSpec, raw: [[f64; 3]; 3]| -> Result<[[f64; 3]; 3], Cause> {
                            Ok([
                                sp.project_onto_plane(raw[0], p_v, n_miter)
                                    .ok_or_else(|| blend_refusal("miter projection singular"))?,
                                sp.project_onto_plane(raw[1], p_v, n_miter)
                                    .ok_or_else(|| blend_refusal("miter projection singular"))?,
                                sp.project_onto_plane(raw[2], p_v, n_miter)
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
                    let tol = 1.0e-5 * scale_ref.max(1.0); // H-3: miter tolerance scaled by scale_ref
                    let mid1 = eval_rational_quad(c1_so[0], c1_so[1], c1_so[2], wm1, 0.5);
                    let mid2 = eval_rational_quad(c2_so[0], c2_so[1], c2_so[2], wm2, 0.5);
                    if norm(sub(c1_so[0], c2_so[0])) > tol
                        || norm(sub(c1_so[2], c2_so[2])) > tol
                        || norm(sub(mid1, mid2)) > tol * 5.0
                    {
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
                        let pt = if k == 0 {
                            shared_so[0]
                        } else if k == arc_chords {
                            shared_so[2]
                        } else {
                            eval_rational_quad(shared_so[0], shared_so[1], shared_so[2], wm, u)
                        };
                        vs.push(push_vertex(pt));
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
                        .project_onto_plane(q1_other_raw, p_v, n_o2)
                        .ok_or_else(|| blend_refusal("chamfer miter projection singular"))?;
                    let q2_o = sp2
                        .project_onto_plane(q2_other_raw, p_v, n_o1)
                        .ok_or_else(|| blend_refusal("chamfer miter projection singular"))?;
                    let tol = 1.0e-5 * scale_ref.max(1.0); // H-3: miter tolerance scaled by scale_ref
                    let v_s = push_vertex(q_s);
                    insert_unique_replacement(&mut face_vert_replacements, f_shared, v, vec![v_s])?;

                    if norm(sub(q1_o, q2_o)) <= tol {
                        let q_o = scale(add(q1_o, q2_o), 0.5);
                        let v_o = push_vertex(q_o);
                        let c1_verts = if s1_shared_is_left {
                            vec![v_s, v_o]
                        } else {
                            vec![v_o, v_s]
                        };
                        let c2_verts = if s2_shared_is_left {
                            vec![v_s, v_o]
                        } else {
                            vec![v_o, v_s]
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
                        if denom.abs() < ctx.sin_margin() {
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
                        let v_deep_o = push_vertex(q_deep_o);
                        let v_m = push_vertex(q_m);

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
                        let prev_dir = normalize(sub(verts[lp[(pos + m - 1) % m]].point, p_v))
                            .ok_or_else(|| blend_refusal("degenerate shallow face edge"))?;
                        let shallow_seq = if dot(prev_dir, d_other) >= dot(prev_dir, shallow_away) {
                            vec![v_deep_o, v_m]
                        } else {
                            vec![v_m, v_deep_o]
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
                            vec![v_s, v_m, v_deep_o]
                        } else {
                            vec![v_deep_o, v_m, v_s]
                        };
                        let shallow_verts = if shallow_shared_left {
                            vec![v_s, v_m]
                        } else {
                            vec![v_m, v_s]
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
                for &(si, _) in incident {
                    if specs[si].sigma < 0.0 {
                        return Err(blend_refusal(
                            "concave degree-3 corner is outside the admitted spherical corner class",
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
                    // Solve n_k . (C - p_v) = -r for the exact rolling-ball center C.
                    let delta_c = solve_3x3(n_ord[0], n_ord[1], n_ord[2], [-r, -r, -r])
                        .ok_or_else(|| blend_refusal("coplanar normals at degree-3 corner"))?;
                    let center = add(p_v, delta_c);
                    let t_pts = [
                        add(center, scale(n_ord[0], r)),
                        add(center, scale(n_ord[1], r)),
                        add(center, scale(n_ord[2], r)),
                    ];
                    let t_verts = [
                        push_vertex(t_pts[0]),
                        push_vertex(t_pts[1]),
                        push_vertex(t_pts[2]),
                    ];
                    for k in 0..3 {
                        insert_unique_replacement(
                            &mut face_vert_replacements,
                            f_ord[k],
                            v,
                            vec![t_verts[k]],
                        )?;
                    }

                    // Build exact great-circle arcs between each pair `(i, j)` in `{(0,1), (1,2), (2,0)}`.
                    let mut pair_arcs: HashMap<(usize, usize), (Vec<usize>, [[f64; 3]; 3], f64)> =
                        HashMap::new();
                    for &(i, j) in &[(0usize, 1usize), (1, 2), (2, 0)] {
                        let a_ang = dot(n_ord[i], n_ord[j]).clamp(-1.0, 1.0).acos();
                        let wm = (0.5 * a_ang).cos();
                        let em = normalize(add(n_ord[i], n_ord[j]))
                            .ok_or_else(|| blend_refusal("antipodal normals at corner"))?;
                        let mid_ctrl = add(center, scale(em, r / wm));
                        let ctrl = [t_pts[i], mid_ctrl, t_pts[j]];
                        let mut arc_v = Vec::with_capacity(arc_chords + 1);
                        arc_v.push(t_verts[i]);
                        for k in 1..arc_chords {
                            let u = k as f64 / arc_chords as f64;
                            let pt = eval_rational_quad(ctrl[0], ctrl[1], ctrl[2], wm, u);
                            arc_v.push(push_vertex(pt));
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

                    // Assign each incident edge's end curve from `pair_arcs`.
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

                    // Build the outward-oriented spherical corner patch bounded by
                    // T0 -> ... -> T1 -> ... -> T2 -> ... -> T0!
                    // Check outward orientation: det(n0, n1, n2) > 0 => triangle (T0, T1, T2) is CCW
                    // viewed from outside the sphere!
                    // Also check each cylinder's end traversal:
                    // For a convex box corner (F0=top +z, F1=right +x, F2=front -y? check det:
                    // n0=(0,0,1), n1=(1,0,0), n2=(0,1,0) => det = +1!
                    // Edge e01 between top (+z) and right (+x): top is left => tangent = (0,-1,0),
                    // ending at corner v=(1,1,1)? No, starting at (1,1,1) going to (1,0,1)!
                    // At v0: blend face traverses `vl(T0) -> ... -> vr(T1)`.
                    // So the corner face MUST traverse `T1 -> ... -> T0`, i.e., `T0 -> T2 -> T1`?
                    // WAIT! Verify `n0=(0,0,1), n1=(1,0,0), n2=(0,1,0)`:
                    // `(T1-T0) x (T2-T0) = (1,0,-1) x (0,1,-1) = (1, 1, 1)` -> OUTWARD!
                    // Wait: why did blend face at v0 traverse `T0 -> T1`?
                    // Check `e01` on cube `[0,1]^3` at corner `v=(1,1,1)`:
                    // Top face (+z) CCW: `(0,0,1)->(1,0,1)->(1,1,1)->(0,1,1)`.
                    // Along edge `x=1, z=1`: top face traverses `(1,0,1) -> (1,1,1)`!
                    // So `v=(1,1,1)` is `v1` (`is_end = true`), NOT `v0`!!
                    // At `v1`, blend face traverses `Q_R(v1) -> Q_L(v1)`, i.e. `T1 -> T0`!!
                    // Therefore the spherical corner face MUST traverse `T0 -> T1 -> T2 -> T0` —
                    // WHICH IS EXACTLY CCW OUTWARD (`det(n0, n1, n2) > 0`)!!
                    // Topology confirms geometry 100%!
                    let (a01, _, _) = &pair_arcs[&(f_ord[0], f_ord[1])];
                    let (a12, _, _) = &pair_arcs[&(f_ord[1], f_ord[2])];
                    let (a20, _, _) = &pair_arcs[&(f_ord[2], f_ord[0])];
                    let mut corner_loop: Vec<usize> = Vec::with_capacity(3 * arc_chords);
                    corner_loop.extend_from_slice(&a01[..arc_chords]);
                    corner_loop.extend_from_slice(&a12[..arc_chords]);
                    corner_loop.extend_from_slice(&a20[..arc_chords]);

                    // Build exact rational sphere patch with pole when one face is perpendicular
                    // to the other two (all boxes and straight prisms!).
                    let sph_net = build_spherical_corner_net(center, r, n_ord, &corner_loop);
                    let fid = hash_authored_face(table.revision(), b"sph_corner", v as u64);
                    extra_corner_faces.push(FacePatchSpec {
                        id: fid,
                        group_id: fid,
                        carrier: FaceCarrier::Sphere {
                            center,
                            radius: r,
                            outward_radial: true,
                            net: sph_net,
                        },
                        outer: corner_loop,
                        holes: Vec::new(),
                        provenance: None,
                    });
                } else {
                    // 3-way Chamfer Corner: exact planar triangle (T0, T1, T2)!
                    // On each face F_k, find the intersection T_k of the two incident edges'
                    // contact lines lying on F_k.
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
                        push_vertex(t_pts[0]),
                        push_vertex(t_pts[1]),
                        push_vertex(t_pts[2]),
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
                            verts: vec![vl, vr],
                            ctrl: None,
                        });
                    }
                    let cn = normalize(cross(sub(t_pts[1], t_pts[0]), sub(t_pts[2], t_pts[0])))
                        .ok_or_else(|| blend_refusal("degenerate 3-way chamfer corner triangle"))?;
                    if dot(cn, add(add(n_ord[0], n_ord[1]), n_ord[2])) <= 0.0 {
                        return Err(blend_refusal(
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
                // ---- DEGREE >= 4: Setback Corner ----
                let all_inc = faces_at_vertex
                    .get(&v)
                    .ok_or_else(|| blend_refusal("vertex missing from face incidence"))?;
                if all_inc.len() != n {
                    return Err(blend_refusal(
                        "setback corner requires every edge at the vertex to be blended",
                    ));
                }
                if incident.iter().any(|&(si, _)| specs[si].sigma < 0.0) {
                    return Err(blend_refusal(
                        "concave setback corner is outside the admitted class",
                    ));
                }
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
                        vs.push(push_vertex(pt));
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
                    let prev = normalize(sub(verts[lp[(pos + m - 1) % m]].point, p_v))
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
                let pieces = setback_pieces(&rim, &mut push_vertex, outward, scale_ref)?;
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

            _ => {
                return Err(blend_refusal(
                    "vertex with more than 3 selected chamfer edges is not admitted",
                ));
            }
        }
    }

    // 4. Validate non-inversion of every trimmed edge contact line (§7 admissibility):
    //    Along each selected edge `v0 -> v1`, the contact segment `q(start) -> q(end)`
    //    must keep strictly positive projection along `sp.tangent` (no oversized radius!).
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
        let min_len = 1.0e-6 * scale_ref.max(1.0);
        if dot(sub(ql_end, ql_start), sp.tangent) <= min_len
            || dot(sub(qr_end, qr_start), sp.tangent) <= min_len
        {
            return Err(blend_refusal(
                "blend size exceeds available edge length (contact curve inverted)",
            ));
        }
    }

    // 5. Rebuild all affected original faces (preserving their FaceIds & holes!).
    let mut affected_faces: BTreeSet<usize> = BTreeSet::new();
    for &(fi, _) in face_vert_replacements.keys() {
        affected_faces.insert(fi);
    }
    for sp in &specs {
        affected_faces.insert(sp.f_left);
        affected_faces.insert(sp.f_right);
    }

    // Also drop any intermediate collinear vertices strictly inside a selected edge's chain.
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
        let orig = &faces[fi];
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
            while out.len() > 1 && out.first() == out.last() {
                out.pop();
            }
            out
        };
        let new_outer = rebuild_loop(&orig.outer);
        if new_outer.len() < 3 {
            return Err(blend_refusal(
                "blend consumed a support or terminal face completely",
            ));
        }
        let mut new_holes = Vec::with_capacity(orig.holes.len());
        for h in &orig.holes {
            let nh = rebuild_loop(h);
            if nh.len() < 3 {
                return Err(blend_refusal("blend collapsed an interior hole loop"));
            }
            new_holes.push(nh);
        }

        // §7 Admissibility check on trimmed planar faces:
        // (a) signed area stays strictly positive (same outward normal, never flipped/consumed!),
        // (b) no self-intersecting edges,
        // (c) every interior hole stays strictly inside the trimmed outer loop!
        let face = FacePatchSpec {
            id: orig.id,
            group_id: orig.group_id,
            carrier: orig.carrier.clone(),
            outer: new_outer,
            holes: new_holes,
            provenance: orig.provenance,
        };
        // A face the blends trimmed to zero width vanishes at publication
        // (`ResultTable::replace_faces`); only a face with width is checked.
        if let FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } = face.carrier
        {
            if !super::result_table::is_vanishing_face(&pool, &face) {
                validate_trimmed_planar_face(
                    &pool,
                    &face.outer,
                    &face.holes,
                    origin,
                    normal,
                    u_axis,
                    v_axis,
                )?;
            }
        }
        new_faces.push(face);
    }

    // 6. Author one exact blend face per selected straight edge.
    for (si, sp) in specs.iter().enumerate() {
        let start_c = end_curves[si][0]
            .as_ref()
            .ok_or_else(|| blend_refusal("missing start curve"))?;
        let end_c = end_curves[si][1]
            .as_ref()
            .ok_or_else(|| blend_refusal("missing end curve"))?;

        // Loop order:
        // `start_c[0..=N]` (from Q_L(start) across start arc to Q_R(start))
        // followed by `end_c[N..=0]` (from Q_R(end) across end arc back to Q_L(end)).
        // Wait: check edge directions!
        // - `Q_L(end) -> Q_L(start)` is the last-to-first wrap edge: opposite to F_L's `Q_L(start) -> Q_L(end)`!
        // - `start_c[0] -> ... -> start_c[N]` is the start arc `Q_L(start) -> Q_R(start)`.
        // - `Q_R(start) -> Q_R(end)` is opposite to F_R's `Q_R(end) -> Q_R(start)`!
        // - `end_c[N] -> ... -> end_c[0]` is the end arc `Q_R(end) -> Q_L(end)`.
        let mut blend_loop = Vec::with_capacity(start_c.verts.len() + end_c.verts.len());
        blend_loop.extend_from_slice(&start_c.verts);
        for &v in end_c.verts.iter().rev() {
            blend_loop.push(v);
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
            let p_v0 = verts[sp.v0].point;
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
    table.replace_faces(pool, &affected_faces, new_faces)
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
    let floor = 1.0e-12 * scale_ref.max(1.0) * scale_ref.max(1.0);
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
fn build_ruled_arc_net(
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

/// Builds an exact degree-(2,2) rational sphere patch with collapsed pole for a
/// 3-face convex corner where one face normal is perpendicular to the other two
/// (covers all boxes and all straight prisms of arbitrary polygon angles!).
fn build_spherical_corner_net(
    center: [f64; 3],
    radius: f64,
    n_ord: [[f64; 3]; 3],
    corner_loop: &[usize],
) -> Option<RationalNet> {
    // Find an index `p_idx` whose normal is perpendicular to the other two.
    let p_idx = (0..3).find(|&k| {
        let a = (k + 1) % 3;
        let b = (k + 2) % 3;
        dot(n_ord[k], n_ord[a]).abs() <= 1.0e-6 && dot(n_ord[k], n_ord[b]).abs() <= 1.0e-6
    })?;
    let a_idx = (p_idx + 1) % 3;
    let b_idx = (p_idx + 2) % 3;

    let np = n_ord[p_idx];
    let na = n_ord[a_idx];
    let nb = n_ord[b_idx];

    // Equatorial arc from `na` to `nb` (angle `theta`), weight `wu = cos(theta/2)`.
    let theta = dot(na, nb).clamp(-1.0, 1.0).acos();
    let wu = (0.5 * theta).cos();
    let nm = normalize(add(na, nb))?;
    let wv = std::f64::consts::FRAC_1_SQRT_2; // quarter-circle meridian from equator to pole!
    if wu <= 0.1 {
        return None;
    }

    // u runs from `na` (u=0) to `nb` (u=1).
    // v runs from equator (v=0) to pole `np` (v=1, collapsed side!).
    // Wait: check outward orientation of `du x dv`!
    // `du` points from `na` toward `nb` (CCW around `np` since `det(np, na, nb) > 0`!).
    // `dv` points from equator toward `np` (upward!).
    // Then `du x dv` points OUTWARD along the sphere radial!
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

    // `corner_loop` traverses:
    // `[0..ARC_CHORDS]`: `T0 -> T1`
    // `[ARC_CHORDS..2*ARC_CHORDS]`: `T1 -> T2`
    // `[2*ARC_CHORDS..3*ARC_CHORDS]`: `T2 -> T0`
    // Match each loop vertex to its exact `(u, v)` parameter and pole departure!
    if corner_loop.len() % 3 != 0 || corner_loop.is_empty() {
        return None;
    }
    let n_ch = corner_loop.len() / 3;
    let mut loop_uv = vec![[0.0; 2]; 3 * n_ch];
    // Segment `p_idx -> a_idx`: u=0, v goes 1 -> 0 (departing pole at `[0.0, 1.0]`).
    // Segment `a_idx -> b_idx`: v=0, u goes 0 -> 1.
    // Segment `b_idx -> p_idx`: u=1, v goes 0 -> 1 (arriving at pole at `[1.0, 1.0]`).
    let seg_offset = |seg: usize| seg * n_ch;
    for k in 0..n_ch {
        let t = k as f64 / n_ch as f64;
        // `p_idx -> a_idx`
        loop_uv[seg_offset(p_idx) + k] = [0.0, 1.0 - t];
        // `a_idx -> b_idx`
        loop_uv[seg_offset(a_idx) + k] = [t, 0.0];
        // `b_idx -> p_idx`
        loop_uv[seg_offset(b_idx) + k] = [1.0, t];
    }
    // At vertex `seg_offset(p_idx)` (the pole `T_p`):
    // arrival from `b_idx -> p_idx` is `[1.0, 1.0]`, departure along `p_idx -> a_idx` is `[0.0, 1.0]`!
    let pole_slot = seg_offset(p_idx);
    loop_uv[pole_slot] = [1.0, 1.0];
    let depart = [0.0, 1.0];

    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    RationalNet::from_parts_with_pole(
        2,
        2,
        knots.clone(),
        knots,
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
    ctx: &ToleranceCtx,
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
    let scale_ref = verts
        .iter()
        .flat_map(|v| v.point.iter())
        .fold(1.0_f64, |acc, c| acc.max(c.abs()));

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
            ctx,
        )?
    };
    let tol = 1.0e-6 * scale_ref.max(1.0); // H-3: rim clearance scaled by scale_ref
    if cyl_extent <= d_cyl + tol {
        return Err(blend_refusal(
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
    if r_plane <= tol {
        return Err(blend_refusal(
            "rim blend size exceeds cylinder radius (plane contact collapsed)",
        ));
    }
    let z_cyl = cyl_side * d_cyl;
    let r_center = big_r + radial_sign * size;
    let z_center = cyl_side * size;
    // Torus outward radial: away from torus center circle for convex (boss or hole lip),
    // toward torus center circle for concave (boss root where cyl_side > 0).
    let torus_outward = cyl_side < 0.0;

    // Extract the unique ordered ring of rim vertices (excluding duplicate closing vertex)
    // and track the adjacent cylinder face per segment so cone/torus chunks align
    // identically to the cylinder quadrant seams.
    let base_len = edge.chain.len().saturating_sub(1);
    if base_len < 3 {
        return Err(blend_refusal("rim ring has fewer than 3 vertices"));
    }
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

    let mut pool: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();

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
    let sub_per_seg = if max_rim_r > target_sagitta {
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
    let ring_len = base_len * sub_per_seg;

    // Create new plane-contact ring (`p_ring`) and cylinder-contact ring (`c_ring`).
    let mut p_ring: Vec<usize> = Vec::with_capacity(ring_len);
    let mut c_ring: Vec<usize> = Vec::with_capacity(ring_len);
    let mut old_to_p: HashMap<usize, usize> = HashMap::with_capacity(base_len);
    let mut old_to_c: HashMap<usize, usize> = HashMap::with_capacity(base_len);
    let mut seg_mid_p: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut seg_mid_c: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut rad_hats: Vec<[f64; 3]> = Vec::with_capacity(ring_len);

    let ring_ccw_base = dot(cross(base_hats[0], base_hats[1 % base_len]), plane_n) > 0.0;
    let turn_axis_base = if ring_ccw_base { plane_n } else { neg(plane_n) };

    for i in 0..base_len {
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
            let pt_p = add(center, scale(r_hat, r_plane));
            let pt_c = add(add(center, scale(r_hat, big_r)), scale(plane_n, z_cyl));
            let vp = pool.len();
            pool.push(pt_p);
            let vc = pool.len();
            pool.push(pt_c);
            p_ring.push(vp);
            c_ring.push(vc);
            if s == 0 {
                old_to_p.insert(rv_a, vp);
                old_to_c.insert(rv_a, vc);
            } else {
                mids_p.push(vp);
                mids_c.push(vc);
            }
        }
        if !mids_p.is_empty() {
            seg_mid_p.insert((rv_a, rv_b), mids_p);
            mids_c.reverse();
            seg_mid_c.insert((rv_b, rv_a), mids_c);
        }
    }

    // 1. Rebuild the planar face `plane_fi`, replacing the rim ring vertices with `p_ring`.
    let orig_plane = &faces[plane_fi];
    let map_plane_loop = |lp: &[usize]| -> Vec<usize> {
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

    // §7 Admissibility check on the trimmed planar face (ensures expanded hole
    // rim does not collide with the box outer boundary or another hole!).
    validate_trimmed_planar_face(
        &pool,
        &new_plane_outer,
        &new_plane_holes,
        plane_origin,
        plane_n,
        plane_u,
        plane_v,
    )?;

    let mut affected: BTreeSet<usize> = BTreeSet::new();
    affected.insert(plane_fi);
    let mut new_faces: Vec<FacePatchSpec> = Vec::new();
    new_faces.push(FacePatchSpec {
        id: orig_plane.id,
        group_id: orig_plane.group_id,
        carrier: orig_plane.carrier.clone(),
        outer: new_plane_outer,
        holes: new_plane_holes,
        provenance: orig_plane.provenance,
    });

    // 2. Rebuild every cylinder patch face in `cyl_faces`, shifting rim vertices to `c_ring`
    //    and updating its exact cylindrical `RationalNet`!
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
    for &cf in &cyl_faces {
        affected.insert(cf);
        let orig_cyl = &faces[cf];
        let new_outer = map_cyl_loop(&orig_cyl.outer);
        let new_holes: Vec<Vec<usize>> = orig_cyl.holes.iter().map(|h| map_cyl_loop(h)).collect();
        let updated_net =
            rebuild_trimmed_cylinder_net(&pool, &new_outer, center, plane_n, cyl_r, outward_radial);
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

    // 3. Author exact blend band patches around the full circle!
    //    Align chunk boundaries to the cylinder quadrant seams (subdividing any
    //    span > 90 deg) so every shared circular edge has identical rational
    //    quadratic parameterization on both sides.
    let mut seam_bounds: Vec<usize> = vec![0];
    if ring_cyl_faces.len() == base_len {
        for i in 1..base_len {
            if ring_cyl_faces[i] != ring_cyl_faces[i - 1] {
                seam_bounds.push(i * sub_per_seg);
            }
        }
    }
    seam_bounds.push(ring_len);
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
        // Author intermediate latitude rings between `p_ring` (phi=0) and `c_ring` (phi=pi/2)
        // for clean manifold topology matching the exact degree-(2,2) torus nets!
        let n_lat = ARC_CHORDS;
        let mut lat_rings: Vec<Vec<usize>> = Vec::with_capacity(n_lat + 1);
        lat_rings.push(p_ring.clone());
        for s in 1..n_lat {
            let theta = std::f64::consts::FRAC_PI_2 * (s as f64 / n_lat as f64);
            let mut lr = Vec::with_capacity(ring_len);
            for i in 0..ring_len {
                let r_hat = rad_hats[i];
                // Center of tube at angle i: `center + r_center * r_hat + z_center * plane_n`.
                // Vector to plane contact (theta=0): `-cyl_side * size * plane_n`.
                // Vector to cyl contact (theta=pi/2): `-radial_sign * size * r_hat`.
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

        // Determine traversal sign around `plane_n` so we build the torus net with exact turn angle.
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
            // Loop orientation:
            // Plane face traverses `p_ring[i] -> p_ring[i+1]`.
            // Cylinder face traverses `c_ring[i+1] -> c_ring[i]`.
            // So blend patch MUST traverse:
            //   1. `p_ring[i_end] -> ... -> p_ring[i_start]` (opposite to plane!)
            //   2. `lat[1..=n_lat][i_start]` (down meridian at `i_start`)
            //   3. `c_ring[i_start+1..=i_end]` (opposite to cylinder!)
            //   4. `lat[n_lat-1..=1][i_end]` (up meridian at `i_end`)
            let mut loop_verts = Vec::with_capacity(2 * segs + 2 * n_lat);
            for k in (i_start..=i_end).rev() {
                loop_verts.push(lat_rings[0][k % ring_len]);
            }
            for s in 1..=n_lat {
                loop_verts.push(lat_rings[s][i_start % ring_len]);
            }
            for k in (i_start + 1)..=i_end {
                loop_verts.push(lat_rings[n_lat][k % ring_len]);
            }
            for s in (1..n_lat).rev() {
                loop_verts.push(lat_rings[s][i_end % ring_len]);
            }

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
            );
            let fid = hash_authored_face(
                table.revision(),
                b"rim_torus",
                ((idx as u64) << 16) | (ci as u64),
            );
            new_faces.push(FacePatchSpec {
                id: fid,
                group_id: blend_gid,
                carrier: FaceCarrier::Torus {
                    center: add(center, scale(plane_n, z_center)),
                    axis: plane_n,
                    major_radius: r_center,
                    minor_radius: size,
                    outward_radial: torus_outward,
                    net,
                },
                outer: loop_verts,
                holes: Vec::new(),
                provenance: None,
            });
        }
    } else {
        // Chamfer Rim: exact revolved linear segment (frustum cone) in seam-aligned exact degree-(2,1) patches!
        let r0 = rad_hats[0];
        let r1 = rad_hats[1 % ring_len];
        let ring_ccw_around_plane_n = dot(cross(r0, r1), plane_n) > 0.0;

        // Exact cone apex along axis: line from `(r_plane, 0)` to `(big_r, z_cyl)` hits `r = 0` at
        // `h_apex = z_cyl * r_plane / (r_plane - big_r)`.
        let h_apex = z_cyl * r_plane / (r_plane - big_r);
        let apex = add(center, scale(plane_n, h_apex));
        let half_angle = d_plane.atan2(d_cyl);

        for ci in 0..num_chunks {
            let i_start = chunk_bounds[ci];
            let i_end = chunk_bounds[ci + 1];
            let segs = i_end - i_start;
            if segs == 0 {
                continue;
            }
            let mut loop_verts = Vec::with_capacity(2 * (segs + 1));
            for k in (i_start..=i_end).rev() {
                loop_verts.push(p_ring[k % ring_len]);
            }
            for k in i_start..=i_end {
                loop_verts.push(c_ring[k % ring_len]);
            }
            let net = build_cone_rim_patch_net(
                center,
                plane_n,
                r_plane,
                big_r,
                z_cyl,
                &rad_hats,
                i_start,
                i_end,
                ring_len,
                ring_ccw_around_plane_n,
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
/// c_ring[i_start+1..=i_end], up meridian at i_end]`.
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

    // u runs from `i_end` (u=0) to `i_start` (u=1) along `-turn_axis` (matching loop's top edge!).
    // v runs from plane contact (v=0) to cylinder contact (v=1).
    let r_mid = normalize(add(r_a, r_b))?;
    let r_ctrl = [r_b, scale(r_mid, 1.0 / wu), r_a];
    let wus = [1.0, wu, 1.0];
    let wvs = [1.0, wv, 1.0];

    let e_plane = scale(plane_n, -cyl_side);
    // For each circumferential control column `i` (`r_ctrl[i]` with weight `wus[i]`):
    //   j=0 (plane):    r_rad = r_center, z = 0
    //   j=1 (mid-ctrl): r_rad = r_center - radial_sign * r_minor, z = 0  (intersection of tangents!)
    //   j=2 (cylinder): r_rad = r_center - radial_sign * r_minor = R, z = z_center
    // WAIT: verify the tangent intersection of a quarter-circle arc!
    // Center is `(r_center, z_center)`.
    // P0 = `(r_center, 0)` (vector from center is `e_plane * r_minor`).
    // P2 = `(r_center - radial_sign * r_minor, z_center)` (vector from center is `-radial_sign * r_minor`).
    // Tangent corner P1 = `center_pt + e_plane * r_minor + (-radial_sign) * r_minor`
    //                   = `(r_center - radial_sign * r_minor, 0)`!!
    let radii_j = [
        r_center,
        r_center - radial_sign * r_minor,
        r_center - radial_sign * r_minor,
    ];
    let zs_j = [0.0, 0.0, z_center];
    let _ = e_plane;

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
        // `k` runs from `i_end` (alpha=0) down to `i_start` (alpha=turn).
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

    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    RationalNet::from_parts(2, 2, knots.clone(), knots, points, weights, loop_uv)
}

/// Builds an exact degree-(2,1) rational cone frustum patch net for a chamfer rim chunk.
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
        points.push(add(center, scale(rc, r_plane)));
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
    let mut loop_uv = Vec::with_capacity(2 * (segs + 1));
    for k in (i_start..=i_end).rev() {
        loop_uv.push([arc_u(k), 0.0]);
    }
    for k in i_start..=i_end {
        loop_uv.push([arc_u(k), 1.0]);
    }
    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let knots_v = vec![0.0, 0.0, 1.0, 1.0];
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

/// Validates a trimmed planar face (Step 3 §7):
/// 1. Outer polygon has strictly positive signed area in `(u_axis, v_axis)`.
/// 2. No non-adjacent segments of the outer loop self-intersect.
/// 3. Every vertex of every interior hole lies strictly inside the outer polygon,
///    and no hole edge intersects the outer loop (catches fillet/chamfer colliding
///    with a drilled hole!).
pub(crate) fn validate_trimmed_planar_face(
    pool: &[[f64; 3]],
    outer: &[usize],
    holes: &[Vec<usize>],
    origin: [f64; 3],
    _normal: [f64; 3],
    u_axis: [f64; 3],
    v_axis: [f64; 3],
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
    if !(area.is_finite() && area > 1.0e-10) {
        return Err(blend_refusal(
            "trimmed planar face inverted or collapsed to zero area",
        ));
    }
    if polygon_self_intersects_2d(&o2) {
        return Err(blend_refusal(
            "trimmed planar face boundary self-intersects (oversized blend)",
        ));
    }
    for hole in holes {
        let h2 = proj(hole);
        let h_area = signed_area_2d(&h2);
        if !(h_area.is_finite() && h_area < -1.0e-10) {
            return Err(blend_refusal(
                "trimmed planar face hole inverted or collapsed",
            ));
        }
        for &pt in &h2 {
            if !point_in_polygon_2d(pt, &o2) {
                return Err(blend_refusal(
                    "blend intruded into or crossed an interior hole on a support face",
                ));
            }
        }
        if loops_intersect_2d(&o2, &h2) {
            return Err(blend_refusal(
                "blend boundary intersects an interior hole on a support face",
            ));
        }
    }
    Ok(())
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
    let eps = 1.0e-11;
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

fn eval_rational_quad(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], w1: f64, u: f64) -> [f64; 3] {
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
