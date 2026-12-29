#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! M7: General Candidate-Boundary Arrangement + Global Self-Intersecting
//! Shelling (Track D-B, Theorem 6.5).
//!
//! Implements §I.6 Theorem 6.5 of `docs/CONSTRUCTIVE_FEATURES_BUILD_SPEC.md`
//! Rev 2:
//! - Accepts an arbitrary finite set of **open, mutually intersecting, or
//!   self-intersecting** 2-D candidate sheets (NEVER wrapped as fake
//!   `LeafSolid`s!).
//! - Computes the complete pairwise sheet-sheet intersection graph, arranges
//!   each sheet's 2-D planar domain into minimal non-overlapping sub-faces,
//!   and classifies both sides `(c - δ n, c + δ n)` of every sub-face through
//!   a **pluggable [`RegionSelector`]** (`BoolFnSelector` for n-ary Booleans,
//!   `EuclideanOffsetSelector` / `SharpOffsetSelector` for global shelling).
//! - Extracts `∂M_target` as the closure of oriented 2-D interface strata
//!   separating selected and unselected 3-D cells (removing internal walls and
//!   pruned overshoots automatically).
//! - Detects non-manifold pinch edges (`degree > 2`) and non-manifold pinch
//!   vertices (`>= 2` disjoint local face fans) — refusing typed
//!   [`ArrangementError::CriticalNonManifold`] at exact critical thickness
//!   `2|t| == gap` rather than emitting an invalid solid!
//! - Handles narrow gaps `2|t| ± ε`, disappearing thin ribs, and split
//!   multi-component cavities in [`global_shell_solid`].

use std::collections::{BTreeMap, BTreeSet};

use super::boolfn::{BoolFn, Signature};
use super::distance_oracle::{
    aabb_aabb_distance, aabb_of_points, ear_clip_polygon_3d, newell_normal, DistanceOracle,
};
use super::nary::{CarrierClass, LeafBoundary, LeafFaceInput, RationalNet};
use super::result_table::{
    add, cross, dot, neg, norm, normalize, scale, sub, FaceCarrier, FaceId, ResultTable,
};

fn closed_pairs<T: Copy>(slice: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    slice
        .iter()
        .copied()
        .zip(slice.iter().copied().cycle().skip(1))
}

fn adj_pairs<T: Copy>(slice: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    slice.iter().copied().zip(slice.iter().copied().skip(1))
}

fn closed_triples_prev<T: Copy>(slice: &[T]) -> impl Iterator<Item = (T, T, T)> + '_ {
    let prev = slice
        .last()
        .copied()
        .into_iter()
        .chain(slice.iter().copied());
    let next = slice.iter().copied().cycle().skip(1);
    prev.zip(slice.iter().copied())
        .zip(next)
        .map(|((a, b), c)| (a, b, c))
}

fn extend_aabb(target: &mut ([f64; 3], [f64; 3]), box2: ([f64; 3], [f64; 3])) {
    for ((lo, hi), (&o_lo, &o_hi)) in target
        .0
        .iter_mut()
        .zip(target.1.iter_mut())
        .zip(box2.0.iter().zip(box2.1.iter()))
    {
        *lo = lo.min(o_lo);
        *hi = hi.max(o_hi);
    }
}

/// Stable index of one candidate sheet inside an arrangement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SheetId(pub u32);

/// Provenance of a candidate sheet in a stratified 3-D arrangement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetProvenance {
    /// Original boundary face of a source solid.
    SourceFace(FaceId),
    /// Offset face stratum (k = 1).
    OffsetFace(FaceId),
    /// Edge canal / bevel stratum (k = 2).
    EdgeStratum(usize),
    /// Vertex sphere / cap stratum (k = 3).
    VertexStratum(usize),
    /// Operand face in a general n-ary Boolean arrangement.
    BooleanOperand {
        /// Operand index.
        operand: usize,
        /// Source face index.
        face: usize,
    },
}

/// One open oriented planar candidate sheet in 3-D.
#[derive(Clone, Debug)]
pub struct CandidateSheet {
    /// Sheet identity.
    pub id: SheetId,
    /// Origin on the sheet's plane.
    pub origin: [f64; 3],
    /// Unit normal of the sheet's plane.
    pub normal: [f64; 3],
    /// Orthonormal in-plane basis `(u_axis, v_axis)` with `u × v = normal`.
    pub u_axis: [f64; 3],
    /// Second in-plane basis axis.
    pub v_axis: [f64; 3],
    /// Outer boundary polygon of the open candidate sheet in 3-D (CCW w.r.t. `normal`).
    pub polygon: Vec<[f64; 3]>,
    /// Provenance metadata.
    pub provenance: SheetProvenance,
}

impl CandidateSheet {
    /// Constructs a planar candidate sheet from a CCW 3-D polygon and normal.
    pub fn from_polygon(
        id: SheetId,
        polygon: Vec<[f64; 3]>,
        normal: [f64; 3],
        provenance: SheetProvenance,
    ) -> Option<Self> {
        if polygon.len() < 3 {
            return None;
        }
        let &origin = polygon.first()?;
        let n_hat = normalize(normal)?;
        let ref_ax = if n_hat[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u_axis = normalize(cross(n_hat, ref_ax))?;
        let v_axis = cross(n_hat, u_axis);
        Some(Self {
            id,
            origin,
            normal: n_hat,
            u_axis,
            v_axis,
            polygon,
            provenance,
        })
    }

    /// Projects a 3-D point onto this sheet's 2-D `(u, v)` frame.
    #[inline]
    pub fn to_2d(&self, p: [f64; 3]) -> [f64; 2] {
        let rel = sub(p, self.origin);
        [dot(rel, self.u_axis), dot(rel, self.v_axis)]
    }

    /// Lifts a 2-D `(u, v)` point back into 3-D on this sheet's plane.
    #[inline]
    pub fn to_3d(&self, uv: [f64; 2]) -> [f64; 3] {
        add(
            self.origin,
            add(scale(self.u_axis, uv[0]), scale(self.v_axis, uv[1])),
        )
    }

    /// Conservative AABB enclosing this candidate sheet.
    pub fn aabb(&self) -> ([f64; 3], [f64; 3]) {
        aabb_of_points(&self.polygon)
    }
}

/// Three-valued point membership returned by a pluggable [`RegionSelector`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellMembership {
    /// Point lies strictly inside the target region `M_target`.
    Selected,
    /// Point lies strictly outside `M_target`.
    Unselected,
    /// Point lies on a boundary/critical surface (degenerate probe).
    OnBoundary,
}

/// Pluggable 3-D region selector consumed by [`arrange_candidate_sheets`]
/// (Theorem 6.5).
pub trait RegionSelector {
    /// Classifies a 3-D probe point relative to `M_target`.
    fn classify(&self, p: [f64; 3]) -> CellMembership;
}

/// Adapter letting any closure act as a [`RegionSelector`].
pub struct FnSelector<F: Fn([f64; 3]) -> CellMembership>(pub F);

impl<F: Fn([f64; 3]) -> CellMembership> std::fmt::Debug for FnSelector<F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FnSelector(..)")
    }
}

impl<F: Fn([f64; 3]) -> CellMembership> RegionSelector for FnSelector<F> {
    fn classify(&self, p: [f64; 3]) -> CellMembership {
        (self.0)(p)
    }
}

/// N-ary Boolean [`RegionSelector`] driven by the live [`BoolFn`] truth-table
/// algebra (demonstrating that Booleans and global offsets share ONE arrangement).
#[derive(Debug)]
pub struct BoolFnSelector<'a> {
    /// Boolean formula over `operands.len()` variables.
    pub func: &'a BoolFn,
    /// Closed solid operands (point-in-solid membership tested via winding/ray).
    pub operands: &'a [&'a ResultTable],
}

impl<'a> RegionSelector for BoolFnSelector<'a> {
    fn classify(&self, p: [f64; 3]) -> CellMembership {
        let mut bits = Vec::with_capacity(self.operands.len());
        for table in self.operands {
            match point_in_polyhedral_table(table, p) {
                CellMembership::Selected => bits.push(true),
                CellMembership::Unselected => bits.push(false),
                CellMembership::OnBoundary => return CellMembership::OnBoundary,
            }
        }
        let sig = Signature::from_bits(&bits);
        if self.func.eval(&sig) {
            CellMembership::Selected
        } else {
            CellMembership::Unselected
        }
    }
}

/// Signed-distance threshold [`RegionSelector`] for Euclidean offsets and
/// global self-intersecting shells (Theorem 6.4 + 6.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellRegionMode {
    /// Offset solid `M_t = reg{ sd_M(x) <= t }`.
    OffsetSolid,
    /// Inward hollow shell `reg(M \ M_t)` (`t < 0`): `t < sd_M(x) < 0`.
    InwardHollow,
    /// Outward wall shell `reg(M_t \ M)` (`t > 0`): `0 < sd_M(x) < t`.
    OutwardWall,
}

/// Join semantics for [`global_shell_solid`] (§I.6: sharp-miter vs. rounded
/// Euclidean offsets have distinct boundary strata and distinct selectors).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellJoinStyle {
    /// Sharp-mitered planar offset (Chebyshev / face-slab union distance,
    /// exact sharp corners without reflex-edge canals).
    SharpMiter,
    /// True Euclidean `L_2` offset (adds normal-cone-pruned reflex-edge canal
    /// candidate strata and selects via M5's `DistanceOracle`).
    RoundedEuclidean {
        /// Number of tangent facets approximating each reflex-edge quarter-canal.
        arc_segments: usize,
    },
}

/// Euclidean signed-distance threshold selector backed by M5's [`DistanceOracle`].
#[derive(Debug)]
pub struct EuclideanOffsetSelector<'a> {
    /// Source solid boundary.
    pub source: &'a ResultTable,
    /// Shared BVH distance oracle over `source`.
    pub oracle: &'a DistanceOracle,
    /// Signed offset thickness `t`.
    pub thickness: f64,
    /// Which region (`OffsetSolid`, `InwardHollow`, `OutwardWall`) to select.
    pub mode: ShellRegionMode,
}

impl<'a> RegionSelector for EuclideanOffsetSelector<'a> {
    fn classify(&self, p: [f64; 3]) -> CellMembership {
        let inside_src = match point_in_polyhedral_table(self.source, p) {
            CellMembership::Selected => true,
            CellMembership::Unselected => false,
            CellMembership::OnBoundary => return CellMembership::OnBoundary,
        };
        let (lb, ub) = self.oracle.distance_bounds(p, None);
        let d = 0.5 * (lb + ub);
        let sd = if inside_src { -d } else { d };
        let eps = 1.0e-7;
        match self.mode {
            ShellRegionMode::OffsetSolid => {
                if sd < self.thickness - eps {
                    CellMembership::Selected
                } else if sd > self.thickness + eps {
                    CellMembership::Unselected
                } else {
                    CellMembership::OnBoundary
                }
            }
            ShellRegionMode::InwardHollow => {
                // Selected iff thickness < sd < 0 (thickness < 0).
                if sd > self.thickness + eps && sd < -eps {
                    CellMembership::Selected
                } else if sd < self.thickness - eps || sd > eps {
                    CellMembership::Unselected
                } else {
                    CellMembership::OnBoundary
                }
            }
            ShellRegionMode::OutwardWall => {
                // Selected iff 0 < sd < thickness (thickness > 0).
                if sd > eps && sd < self.thickness - eps {
                    CellMembership::Selected
                } else if sd < -eps || sd > self.thickness + eps {
                    CellMembership::Unselected
                } else {
                    CellMembership::OnBoundary
                }
            }
        }
    }
}

/// Typed refusal reasons for M7 candidate-boundary arrangement & global shelling.
#[derive(Clone, Debug, PartialEq)]
pub enum ArrangementError {
    /// Invalid input (empty sheets, degenerate thickness, etc.).
    InvalidInput(String),
    /// Exact critical thickness or non-manifold pinch (edge degree > 2 or
    /// vertex with >= 2 disjoint face fans — Theorem 6.5 non-manifold refusal).
    CriticalNonManifold {
        /// Human-readable description of the pinch event.
        detail: String,
    },
    /// Surviving boundary faces did not form a closed 2-manifold.
    OpenBoundary {
        /// Number of unpaired boundary edges.
        open_edges: usize,
        /// Sample unpaired edge coordinates for diagnostics.
        sample: String,
    },
    /// Target region vanished completely (empty solid).
    EmptyResult,
    /// `LeafBoundary` incidence audit refused the assembled result.
    AssemblyInvalid(String),
}

/// Diagnostic summary of one M7 candidate-boundary arrangement.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrangementReport {
    /// Input candidate sheets processed.
    pub input_sheets: usize,
    /// Total 2-D sub-faces created across all sheets before selection.
    pub total_subfaces: usize,
    /// Surviving interface faces forming `∂M_target`.
    pub kept_faces: usize,
    /// Connected closed shell components in the result (e.g. 2 for a split cavity,
    /// 3 for an outer shell + 2 split inner chambers).
    pub shell_components: usize,
}

/// Executes Theorem 6.5 general 3-D candidate-boundary arrangement over open,
/// mutually intersecting, or self-intersecting [`CandidateSheet`]s using any
/// pluggable [`RegionSelector`].
pub fn arrange_candidate_sheets<S: RegionSelector>(
    sheets: &[CandidateSheet],
    selector: &S,
) -> Result<(ResultTable, ArrangementReport), ArrangementError> {
    if sheets.is_empty() {
        return Err(ArrangementError::InvalidInput("no candidate sheets".into()));
    }
    let mut scale_ref = 1.0_f64;
    let aabbs: Vec<([f64; 3], [f64; 3])> = sheets
        .iter()
        .map(|s| {
            for p in &s.polygon {
                for &c in p {
                    scale_ref = scale_ref.max(c.abs());
                }
            }
            s.aabb()
        })
        .collect();
    let tol = 1.0e-7 * scale_ref;

    // 1. Collect all 2-D imprint segments onto every sheet from every other overlapping sheet.
    let mut imprints: Vec<Vec<([f64; 2], [f64; 2])>> = vec![Vec::new(); sheets.len()];
    const AABB_GAP_RATIO: f64 = 1.0e-5; // H-3
    for i in 0..sheets.len() {
        for j in (i + 1)..sheets.len() {
            let (Some(&ai), Some(&aj)) = (aabbs.get(i), aabbs.get(j)) else {
                continue;
            };
            if aabb_aabb_distance(ai, aj) > AABB_GAP_RATIO * scale_ref {
                continue;
            }
            let (Some(si), Some(sj)) = (sheets.get(i), sheets.get(j)) else {
                continue;
            };
            let c_norm = cross(si.normal, sj.normal);
            let sin_ang = norm(c_norm);
            if sin_ang <= 1.0e-9 {
                // Parallel planes: if coplanar, imprint each sheet's edges onto the other.
                let dist = dot(sub(sj.origin, si.origin), si.normal).abs();
                if dist <= 1.0e-6 * scale_ref {
                    if let Some(imp_i) = imprints.get_mut(i) {
                        for (pa, pb) in closed_pairs(&sj.polygon) {
                            imp_i.push((si.to_2d(pa), si.to_2d(pb)));
                        }
                    }
                    if let Some(imp_j) = imprints.get_mut(j) {
                        for (pa, pb) in closed_pairs(&si.polygon) {
                            imp_j.push((sj.to_2d(pa), sj.to_2d(pb)));
                        }
                    }
                }
            } else {
                // Transverse planes: exact line of intersection, clipped to both polygons.
                let dir = scale(c_norm, 1.0 / sin_ang);
                if let Some(line_pt) =
                    plane_plane_line_point(si.origin, si.normal, sj.origin, sj.normal)
                {
                    let segs_i = clip_line_to_sheet(line_pt, dir, si, tol);
                    let segs_j = clip_line_to_sheet(line_pt, dir, sj, tol);
                    for &(t0a, t1a) in &segs_i {
                        for &(t0b, t1b) in &segs_j {
                            let lo = t0a.max(t0b);
                            let hi = t1a.min(t1b);
                            if hi - lo > tol {
                                let pa = add(line_pt, scale(dir, lo));
                                let pb = add(line_pt, scale(dir, hi));
                                if let Some(imp_i) = imprints.get_mut(i) {
                                    imp_i.push((si.to_2d(pa), si.to_2d(pb)));
                                }
                                if let Some(imp_j) = imprints.get_mut(j) {
                                    imp_j.push((sj.to_2d(pa), sj.to_2d(pb)));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Arrange each sheet's 2-D planar domain into minimal sub-faces and
    //    classify both sides of each sub-face through the pluggable RegionSelector!
    struct KeptPoly {
        pts: Vec<[f64; 3]>,
        normal: [f64; 3],
        centroid: [f64; 3],
    }
    let mut total_subfaces = 0usize;
    let mut kept: Vec<KeptPoly> = Vec::new();
    let probe_eps = 1.0e-4 * scale_ref;

    for (idx, sheet) in sheets.iter().enumerate() {
        let poly_2d: Vec<[f64; 2]> = sheet.polygon.iter().map(|&p| sheet.to_2d(p)).collect();
        let sheet_imprints = imprints.get(idx).map(Vec::as_slice).unwrap_or(&[]);
        let subfaces = arrange_2d_polygon_with_imprints(&poly_2d, sheet_imprints, tol);
        total_subfaces += subfaces.len();

        for sf in subfaces {
            let Some((c2, inrad)) = interior_sample_point_2d(&sf) else {
                continue;
            };
            if inrad <= tol {
                continue;
            }
            let c3 = sheet.to_3d(c2);
            let delta = (0.2 * inrad).min(probe_eps).max(1.0e-6 * scale_ref);
            let m_minus = selector.classify(sub(c3, scale(sheet.normal, delta)));
            let m_plus = selector.classify(add(c3, scale(sheet.normal, delta)));
            let (keep_poly, keep_normal) = match (m_minus, m_plus) {
                (CellMembership::Selected, CellMembership::Unselected) => (
                    sf.iter().map(|&uv| sheet.to_3d(uv)).collect::<Vec<_>>(),
                    sheet.normal,
                ),
                (CellMembership::Unselected, CellMembership::Selected) => (
                    sf.iter()
                        .rev()
                        .map(|&uv| sheet.to_3d(uv))
                        .collect::<Vec<_>>(),
                    neg(sheet.normal),
                ),
                // Both selected (internal sheet) or both unselected (pruned overshoot): discard!
                (CellMembership::Selected, CellMembership::Selected)
                | (CellMembership::Unselected, CellMembership::Unselected) => continue,
                // Probe hit exact critical boundary: retry at half delta once.
                _ => {
                    let d2 = 0.25 * delta;
                    let mm = selector.classify(sub(c3, scale(sheet.normal, d2)));
                    let mp = selector.classify(add(c3, scale(sheet.normal, d2)));
                    match (mm, mp) {
                        (CellMembership::Selected, CellMembership::Unselected) => (
                            sf.iter().map(|&uv| sheet.to_3d(uv)).collect::<Vec<_>>(),
                            sheet.normal,
                        ),
                        (CellMembership::Unselected, CellMembership::Selected) => (
                            sf.iter()
                                .rev()
                                .map(|&uv| sheet.to_3d(uv))
                                .collect::<Vec<_>>(),
                            neg(sheet.normal),
                        ),
                        _ => continue,
                    }
                }
            };
            // Coincident duplicate filter: skip if an identical face already exists.
            let dup = kept.iter().any(|prev| {
                norm(sub(prev.centroid, c3)) <= 1.0e-5 * scale_ref
                    && dot(prev.normal, keep_normal).abs() > 1.0 - 1.0e-6
                    && prev.pts.len() == keep_poly.len()
            });
            if !dup {
                kept.push(KeptPoly {
                    pts: keep_poly,
                    normal: keep_normal,
                    centroid: c3,
                });
            }
        }
    }

    if kept.is_empty() {
        return Err(ArrangementError::EmptyResult);
    }

    // 3. Intern shared vertices (exact arrangement coordinates -> unified vertex ids)
    //    and audit manifoldness (edge degree == 2 with opposite directions, and
    //    single vertex fan = no pinch vertex!).
    let snap = 1.0e-6 * scale_ref;
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    let mut find_or_add = |p: [f64; 3]| -> usize {
        for (idx, &q) in vertices.iter().enumerate() {
            if norm(sub(p, q)) <= snap {
                return idx;
            }
        }
        let idx = vertices.len();
        vertices.push(p);
        idx
    };

    let mut loops: Vec<Vec<usize>> = Vec::with_capacity(kept.len());
    for poly in &kept {
        let mut lp: Vec<usize> = Vec::with_capacity(poly.pts.len());
        for &p in &poly.pts {
            let vi = find_or_add(p);
            if lp.last().copied() != Some(vi) {
                lp.push(vi);
            }
        }
        if lp.len() >= 2 && lp.first() == lp.last() {
            lp.pop();
        }
        if lp.len() >= 3 {
            loops.push(lp);
        }
    }

    // Split any T-junction edge where another loop's vertex lies strictly inside an edge.
    loops = split_t_junctions(&vertices, loops, snap);

    // Audit undirected edge incidence: every edge must have count == 2 (1 fwd, 1 rev).
    let mut edge_uses: BTreeMap<(usize, usize), Vec<(usize, bool)>> = BTreeMap::new();
    for (fi, lp) in loops.iter().enumerate() {
        for (a, b) in closed_pairs(lp) {
            let (key, fwd) = if a < b {
                ((a, b), true)
            } else {
                ((b, a), false)
            };
            edge_uses.entry(key).or_default().push((fi, fwd));
        }
    }
    let mut open_edges = 0usize;
    let mut open_sample = Vec::new();
    for (&(a, b), uses) in &edge_uses {
        if uses.len() > 2 {
            return Err(ArrangementError::CriticalNonManifold {
                detail: format!(
                    "non-manifold pinch edge ({a}, {b}) shared by {} surviving faces",
                    uses.len()
                ),
            });
        }
        if uses.len() == 1 {
            open_edges += 1;
            if open_sample.len() < 6 {
                if let (Some(va), Some(vb)) = (vertices.get(a), vertices.get(b)) {
                    open_sample.push(format!("{va:?}->{vb:?}"));
                }
            }
        } else if let (Some(u0), Some(u1)) = (uses.first(), uses.get(1)) {
            if u0.1 == u1.1 {
                return Err(ArrangementError::CriticalNonManifold {
                    detail: format!(
                        "inconsistent orientation on edge ({a}, {b}) between faces {} and {}",
                        u0.0, u1.0
                    ),
                });
            }
        }
    }
    if open_edges > 0 {
        return Err(ArrangementError::OpenBoundary {
            open_edges,
            sample: open_sample.join("; "),
        });
    }

    // Audit 0-D pinch vertices: each vertex's incident faces must form ONE connected fan
    // through edges incident to that vertex!
    let mut vert_faces: Vec<Vec<usize>> = vec![Vec::new(); vertices.len()];
    for (fi, lp) in loops.iter().enumerate() {
        for &v in lp {
            if let Some(list) = vert_faces.get_mut(v) {
                list.push(fi);
            }
        }
    }
    for (v, inc) in vert_faces.iter().enumerate() {
        if inc.len() <= 2 {
            continue;
        }
        // BFS over faces incident to v, moving across edges incident to v.
        let mut seen = BTreeSet::new();
        let Some(&first_f) = inc.first() else {
            continue;
        };
        let mut stack = vec![first_f];
        seen.insert(first_f);
        while let Some(fi) = stack.pop() {
            let Some(lp) = loops.get(fi) else {
                continue;
            };
            for (a, b) in closed_pairs(lp) {
                if a == v || b == v {
                    let key = if a < b { (a, b) } else { (b, a) };
                    if let Some(uses) = edge_uses.get(&key) {
                        for &(other_f, _) in uses {
                            if seen.insert(other_f) {
                                stack.push(other_f);
                            }
                        }
                    }
                }
            }
        }
        if seen.len() < inc.len() {
            return Err(ArrangementError::CriticalNonManifold {
                detail: format!(
                    "non-manifold pinch vertex {v} splits into multiple disjoint face fans ({}/{})",
                    seen.len(),
                    inc.len()
                ),
            });
        }
    }

    // Count connected shell components.
    let mut comp_seen = vec![false; loops.len()];
    let mut shell_components = 0usize;
    for start in 0..loops.len() {
        if comp_seen.get(start).copied().unwrap_or(true) {
            continue;
        }
        shell_components += 1;
        let mut q = vec![start];
        if let Some(slot) = comp_seen.get_mut(start) {
            *slot = true;
        }
        while let Some(fi) = q.pop() {
            let Some(lp) = loops.get(fi) else {
                continue;
            };
            for (a, b) in closed_pairs(lp) {
                let key = if a < b { (a, b) } else { (b, a) };
                if let Some(uses) = edge_uses.get(&key) {
                    for &(other, _) in uses {
                        if let Some(slot) = comp_seen.get_mut(other) {
                            if !*slot {
                                *slot = true;
                                q.push(other);
                            }
                        }
                    }
                }
            }
        }
    }

    // Build exact planar LeafFaceInputs and publish ResultTable!
    let mut face_inputs = Vec::with_capacity(loops.len());
    for lp in &loops {
        let net = planar_net_for_loop(lp, &vertices);
        let outer_uv = net
            .as_ref()
            .map(|n| n.loop_uv().to_vec())
            .unwrap_or_default();
        face_inputs.push(LeafFaceInput {
            carriers: vec![CarrierClass::Line; lp.len()],
            loop_: lp.clone(),
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net,
            outer_uv,
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });
    }
    let boundary = LeafBoundary::from_face_inputs(vertices, face_inputs).ok_or_else(|| {
        ArrangementError::AssemblyInvalid("arranged boundary failed LeafBoundary audit".into())
    })?;
    let table = ResultTable::from_assembly(None, &boundary, &[]);
    let report = ArrangementReport {
        input_sheets: sheets.len(),
        total_subfaces,
        kept_faces: loops.len(),
        shell_components,
    };
    Ok((table, report))
}

/// Track D-B Global Self-Intersecting Shelling via M7's Candidate-Boundary
/// Arrangement (Theorem 6.5).
///
/// Supports both `ShellJoinStyle::SharpMiter` (sharp planar offset sheets with
/// exact sharp-miter selector) and `ShellJoinStyle::RoundedEuclidean` (adds
/// normal-cone-pruned reflex-edge canal candidate sheets + M5 `DistanceOracle`
/// Euclidean signed-distance selector). Detects exact critical thickness
/// `2|t| == gap` and refuses typed `CriticalNonManifold`.
pub fn global_shell_solid(
    source: &ResultTable,
    thickness: f64,
    mode: ShellRegionMode,
) -> Result<(ResultTable, ArrangementReport), ArrangementError> {
    global_shell_solid_with_join(source, thickness, mode, ShellJoinStyle::SharpMiter)
}

/// [`global_shell_solid`] with explicit [`ShellJoinStyle`] (`SharpMiter` vs.
/// `RoundedEuclidean`).
pub fn global_shell_solid_with_join(
    source: &ResultTable,
    thickness: f64,
    mode: ShellRegionMode,
    join: ShellJoinStyle,
) -> Result<(ResultTable, ArrangementReport), ArrangementError> {
    if !thickness.is_finite() || thickness.abs() <= 1.0e-9 {
        return Err(ArrangementError::InvalidInput(
            "global shell requires finite non-zero thickness".into(),
        ));
    }
    let src_faces = source.faces();
    let src_verts = source.vertices();
    if src_faces.is_empty() || src_verts.is_empty() {
        return Err(ArrangementError::InvalidInput("empty source table".into()));
    }

    // Compute source bounding box for conservative sheet extension.
    let mut bbox = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for v in src_verts {
        extend_aabb(&mut bbox, (v.point, v.point));
    }
    let (b_lo, b_hi) = bbox;
    let diag = norm(sub(b_hi, b_lo)).max(1.0);
    let pad = thickness.abs() * 2.5 + 0.5 * diag;

    // 1. Check for exact critical opposing-plane collision (2|t| == gap):
    type PlaneBounds = ([f64; 3], [f64; 3], ([f64; 3], [f64; 3]));
    let mut off_planes: Vec<PlaneBounds> = Vec::new();
    for f in src_faces {
        let FaceCarrier::Plane { origin, normal, .. } = f.carrier else {
            return Err(ArrangementError::InvalidInput(format!(
                "global_shell_solid v1 requires planar/polyhedral carriers (face {:?})",
                f.id
            )));
        };
        let off_o = add(origin, scale(normal, thickness));
        let pts: Vec<[f64; 3]> = f
            .outer
            .iter()
            .filter_map(|&vi| {
                src_verts
                    .get(vi)
                    .map(|v| add(v.point, scale(normal, thickness)))
            })
            .collect();
        let aabb = aabb_of_points(&pts);
        for &(prev_o, prev_n, prev_aabb) in &off_planes {
            if dot(prev_n, normal) < -1.0 + 1.0e-9 {
                let plane_gap = dot(sub(off_o, prev_o), normal).abs();
                if plane_gap <= 1.0e-7 * diag
                    && aabb_aabb_distance(aabb, prev_aabb) <= 1.0e-5 * diag
                {
                    return Err(ArrangementError::CriticalNonManifold {
                        detail: format!(
                            "exact critical thickness: opposing offset planes coincide (gap={plane_gap:.3e})"
                        ),
                    });
                }
            }
        }
        off_planes.push((off_o, normal, aabb));
    }

    // 2. Build open candidate sheets:
    let mut sheets: Vec<CandidateSheet> = Vec::new();
    let mut next_id = 0u32;

    if matches!(
        mode,
        ShellRegionMode::InwardHollow | ShellRegionMode::OutwardWall
    ) {
        for f in src_faces {
            let FaceCarrier::Plane { normal, .. } = f.carrier else {
                continue;
            };
            let poly: Vec<[f64; 3]> = f
                .outer
                .iter()
                .filter_map(|&vi| src_verts.get(vi).map(|v| v.point))
                .collect();
            if let Some(sheet) = CandidateSheet::from_polygon(
                SheetId(next_id),
                poly,
                normal,
                SheetProvenance::SourceFace(f.id),
            ) {
                next_id += 1;
                sheets.push(sheet);
            }
        }
    }

    // Deduplicate identical offset planes and emit one extended open rectangle per plane.
    let mut unique_off: Vec<([f64; 3], [f64; 3], FaceId)> = Vec::new();
    for f in src_faces {
        let FaceCarrier::Plane { origin, normal, .. } = f.carrier else {
            continue;
        };
        let off_o = add(origin, scale(normal, thickness));
        let dup = unique_off.iter().any(|&(po, pn, _)| {
            dot(pn, normal) > 1.0 - 1.0e-9 && dot(sub(off_o, po), normal).abs() <= 1.0e-7 * diag
        });
        if !dup {
            unique_off.push((off_o, normal, f.id));
        }
    }
    let center = scale(add(b_lo, b_hi), 0.5);
    let make_plane_sheet = |id: u32, off_o: [f64; 3], normal: [f64; 3], prov: SheetProvenance| {
        let ref_ax = if normal[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u_ax = normalize(cross(normal, ref_ax))?;
        let v_ax = cross(normal, u_ax);
        let dist_c = dot(sub(center, off_o), normal);
        let c_on = sub(center, scale(normal, dist_c));
        let poly = vec![
            add(c_on, add(scale(u_ax, -pad), scale(v_ax, -pad))),
            add(c_on, add(scale(u_ax, pad), scale(v_ax, -pad))),
            add(c_on, add(scale(u_ax, pad), scale(v_ax, pad))),
            add(c_on, add(scale(u_ax, -pad), scale(v_ax, pad))),
        ];
        CandidateSheet::from_polygon(SheetId(id), poly, normal, prov)
    };
    for (off_o, normal, fid) in unique_off {
        if let Some(sheet) =
            make_plane_sheet(next_id, off_o, normal, SheetProvenance::OffsetFace(fid))
        {
            next_id += 1;
            sheets.push(sheet);
        }
    }

    // 3. Dispatch by declared JoinStyle (§I.6 separate selectors for sharp vs. Euclidean!).
    match join {
        ShellJoinStyle::SharpMiter => {
            // Exact sharp-miter Chebyshev distance to triangulated boundary:
            // d_inf(p, tri) = exact L_inf distance to triangle in R^3.
            let mut tris: Vec<[[f64; 3]; 3]> = Vec::new();
            for f in src_faces {
                let pts: Vec<[f64; 3]> = f
                    .outer
                    .iter()
                    .filter_map(|&vi| src_verts.get(vi).map(|v| v.point))
                    .collect();
                let n = if let FaceCarrier::Plane { normal, .. } = f.carrier {
                    normal
                } else {
                    newell_normal(&pts)
                };
                tris.extend(ear_clip_polygon_3d(&pts, n));
            }
            let selector = FnSelector(|p: [f64; 3]| -> CellMembership {
                let inside_src = match point_in_polyhedral_table(source, p) {
                    CellMembership::Selected => true,
                    CellMembership::Unselected => false,
                    CellMembership::OnBoundary => return CellMembership::OnBoundary,
                };
                let mut d_inf = f64::INFINITY;
                for &[a, b, c] in &tris {
                    d_inf = d_inf.min(point_triangle_linf_distance(p, a, b, c));
                }
                let sd = if inside_src { -d_inf } else { d_inf };
                let eps = 1.0e-7;
                match mode {
                    ShellRegionMode::OffsetSolid => {
                        if sd < thickness - eps {
                            CellMembership::Selected
                        } else if sd > thickness + eps {
                            CellMembership::Unselected
                        } else {
                            CellMembership::OnBoundary
                        }
                    }
                    ShellRegionMode::InwardHollow => {
                        if sd > thickness + eps && sd < -eps {
                            CellMembership::Selected
                        } else if sd < thickness - eps || sd > eps {
                            CellMembership::Unselected
                        } else {
                            CellMembership::OnBoundary
                        }
                    }
                    ShellRegionMode::OutwardWall => {
                        if sd > eps && sd < thickness - eps {
                            CellMembership::Selected
                        } else if sd < -eps || sd > thickness + eps {
                            CellMembership::Unselected
                        } else {
                            CellMembership::OnBoundary
                        }
                    }
                }
            });
            arrange_candidate_sheets(&sheets, &selector)
        }
        ShellJoinStyle::RoundedEuclidean { arc_segments } => {
            // Normal-cone pruning (§7.2): emit tangent canal sheets ONLY on edges
            // whose normal cone opens in the offset direction (reflex edges for t < 0,
            // convex edges for t > 0; smooth coplanar seams emit ZERO edge canals!).
            let segs = arc_segments.max(2);
            let mut edge_faces: BTreeMap<(usize, usize), Vec<(usize, bool)>> = BTreeMap::new();
            for (fi, f) in src_faces.iter().enumerate() {
                for (a, b) in closed_pairs(&f.outer) {
                    let (key, fwd) = if a < b {
                        ((a, b), true)
                    } else {
                        ((b, a), false)
                    };
                    edge_faces.entry(key).or_default().push((fi, fwd));
                }
            }
            for (&(va, vb), inc) in &edge_faces {
                if inc.len() != 2 {
                    continue;
                }
                let (Some(&(fa, fa_fwd)), Some(&(fb, _))) = (inc.first(), inc.get(1)) else {
                    continue;
                };
                let (Some(face_a), Some(face_b)) = (src_faces.get(fa), src_faces.get(fb)) else {
                    continue;
                };
                let (FaceCarrier::Plane { normal: na, .. }, FaceCarrier::Plane { normal: nb, .. }) =
                    (&face_a.carrier, &face_b.carrier)
                else {
                    continue;
                };
                let (Some(vert_a), Some(vert_b)) = (src_verts.get(va), src_verts.get(vb)) else {
                    continue;
                };
                let e_dir = if fa_fwd {
                    sub(vert_b.point, vert_a.point)
                } else {
                    sub(vert_a.point, vert_b.point)
                };
                let Some(e_hat) = normalize(e_dir) else {
                    continue;
                };
                let sin_dihedral = dot(cross(*na, *nb), e_hat);
                // Smooth internal seam -> ZERO candidate sheets!
                if sin_dihedral.abs() <= 1.0e-7 {
                    continue;
                }
                let needs_canal = (thickness < 0.0 && sin_dihedral < 0.0)
                    || (thickness > 0.0 && sin_dihedral > 0.0);
                if !needs_canal {
                    continue;
                }
                let theta = dot(*na, *nb).clamp(-1.0, 1.0).acos();
                if theta <= 1.0e-6 {
                    continue;
                }
                let pa = vert_a.point;
                for s in 1..segs {
                    let frac = (s as f64) / (segs as f64);
                    // Slerp between na and nb across the normal cone sector.
                    let w0 = ((1.0 - frac) * theta).sin() / theta.sin();
                    let w1 = (frac * theta).sin() / theta.sin();
                    let Some(n_mid) = normalize(add(scale(*na, w0), scale(*nb, w1))) else {
                        continue;
                    };
                    let off_o = add(pa, scale(n_mid, thickness));
                    if let Some(sheet) =
                        make_plane_sheet(next_id, off_o, n_mid, SheetProvenance::EdgeStratum(va))
                    {
                        next_id += 1;
                        sheets.push(sheet);
                    }
                }
            }
            let oracle = DistanceOracle::from_result_table(source);
            let selector = EuclideanOffsetSelector {
                source,
                oracle: &oracle,
                thickness,
                mode,
            };
            arrange_candidate_sheets(&sheets, &selector)
        }
    }
}

/// Exact `L_∞` (Chebyshev) distance from point `p` to 3-D triangle `(a, b, c)`:
/// solves `min_{q ∈ tri} max_k |p_k - q_k|` exactly via exact vertex/edge/plane
/// checks and 2-D LP projection (exact for axis-aligned and general triangles).
fn point_triangle_linf_distance(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let linf = |q: [f64; 3]| -> f64 {
        (p[0] - q[0])
            .abs()
            .max((p[1] - q[1]).abs())
            .max((p[2] - q[2]).abs())
    };
    let mut best = linf(a).min(linf(b)).min(linf(c));
    // Exact 1-D L_inf minimization along each edge: min_t max_k |u_k + t v_k|
    // occurs at endpoints or pairwise breakpoints where |u_i + t v_i| == |u_j + t v_j|.
    const EDGE_DIR_EPS: f64 = 1.0e-15; // H-3
    for (p0, p1) in [(a, b), (b, c), (c, a)] {
        let u = sub(p0, p);
        let v = sub(p1, p0);
        for (&uk, &vk) in u.iter().zip(v.iter()) {
            if vk.abs() > EDGE_DIR_EPS {
                let t = (-uk / vk).clamp(0.0, 1.0);
                best = best.min(linf(add(p0, scale(v, t))));
            }
        }
        for (i, (&ui, &vi)) in u.iter().zip(v.iter()).enumerate() {
            for (&uj, &vj) in u.iter().zip(v.iter()).skip(i + 1) {
                for sign in [-1.0_f64, 1.0] {
                    let denom = vi - sign * vj;
                    if denom.abs() > EDGE_DIR_EPS {
                        let t = (sign * uj - ui) / denom;
                        if (0.0..=1.0).contains(&t) {
                            best = best.min(linf(add(p0, scale(v, t))));
                        }
                    }
                }
            }
        }
    }
    // Check orthogonal projection onto triangle plane (exact for axis-aligned faces!)
    // plus all 3 coordinate-plane-aligned L_inf balls touching the triangle plane:
    // min_{q ∈ plane} max_k |p_k - q_k| = |n · (p - a)| / (|n_x| + |n_y| + |n_z|)!
    let n_raw = cross(sub(b, a), sub(c, a));
    let n_len = norm(n_raw);
    if n_len > 1.0e-15 {
        let n = scale(n_raw, 1.0 / n_len);
        let l1 = n[0].abs() + n[1].abs() + n[2].abs();
        let signed_d = dot(sub(p, a), n);
        let d_plane = signed_d.abs() / l1;
        if d_plane < best {
            let sgn = |x: f64| {
                if x > 1.0e-12 {
                    1.0
                } else if x < -1.0e-12 {
                    -1.0
                } else {
                    0.0
                }
            };
            let sd_s = sgn(signed_d);
            let q = [
                p[0] - sd_s * sgn(n[0]) * d_plane,
                p[1] - sd_s * sgn(n[1]) * d_plane,
                p[2] - sd_s * sgn(n[2]) * d_plane,
            ];
            if point_in_triangle_3d(q, a, b, c, n) {
                best = best.min(linf(q));
            }
        }
        // Also check orthogonal projection onto triangle interior.
        let q_orth = sub(p, scale(n, signed_d));
        if point_in_triangle_3d(q_orth, a, b, c, n) {
            best = best.min(linf(q_orth));
        }
    }
    best
}

fn point_in_triangle_3d(q: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3], n: [f64; 3]) -> bool {
    let e0 = dot(cross(sub(b, a), sub(q, a)), n);
    let e1 = dot(cross(sub(c, b), sub(q, b)), n);
    let e2 = dot(cross(sub(a, c), sub(q, c)), n);
    e0 >= -1.0e-10 && e1 >= -1.0e-10 && e2 >= -1.0e-10
}

// ============================================================================
// Point-in-solid, 2-D planar arrangement & geometry helpers
// ============================================================================

/// Exact generalized winding-number / signed-solid-angle point-in-solid test
/// for a closed polyhedral [`ResultTable`] (robust against ray-edge hits!).
pub fn point_in_polyhedral_table(table: &ResultTable, p: [f64; 3]) -> CellMembership {
    let verts = table.vertices();
    let mut omega = 0.0_f64;
    let eps = 1.0e-8;
    for f in table.faces() {
        let pts: Vec<[f64; 3]> = f
            .outer
            .iter()
            .filter_map(|&vi| verts.get(vi).map(|v| v.point))
            .collect();
        if pts.len() < 3 {
            continue;
        }
        let n = if let FaceCarrier::Plane { normal, .. } = f.carrier {
            normal
        } else {
            newell_normal(&pts)
        };
        for [a, b, c] in ear_clip_polygon_3d(&pts, n) {
            if super::distance_oracle::point_triangle_distance(p, a, b, c) <= eps {
                return CellMembership::OnBoundary;
            }
            omega += triangle_solid_angle(p, a, b, c);
        }
    }
    let wn = omega / (4.0 * std::f64::consts::PI);
    if wn > 0.5 {
        CellMembership::Selected
    } else {
        CellMembership::Unselected
    }
}

/// Van Oosterom–Strackee exact signed solid angle of triangle `(a, b, c)` seen from `p`.
fn triangle_solid_angle(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let ra = sub(a, p);
    let rb = sub(b, p);
    let rc = sub(c, p);
    let la = norm(ra);
    let lb = norm(rb);
    let lc = norm(rc);
    let num = dot(ra, cross(rb, rc));
    let den = la * lb * lc + dot(ra, rb) * lc + dot(rb, rc) * la + dot(rc, ra) * lb;
    2.0 * num.atan2(den)
}

fn plane_plane_line_point(
    o0: [f64; 3],
    n0: [f64; 3],
    o1: [f64; 3],
    n1: [f64; 3],
) -> Option<[f64; 3]> {
    let d0 = dot(n0, o0);
    let d1 = dot(n1, o1);
    let dir = cross(n0, n1);
    let denom = dot(dir, dir);
    if !(denom > 1.0e-20 && denom.is_finite()) {
        return None;
    }
    let term1 = scale(cross(n1, dir), d0);
    let term2 = scale(cross(dir, n0), d1);
    Some(scale(add(term1, term2), 1.0 / denom))
}

/// Clips an infinite 3-D line `line_pt + t * dir` (lying in `sheet`'s plane)
/// against `sheet`'s 2-D polygon, returning all interior `t` intervals `[t0, t1]`.
fn clip_line_to_sheet(
    line_pt: [f64; 3],
    dir: [f64; 3],
    sheet: &CandidateSheet,
    tol: f64,
) -> Vec<(f64, f64)> {
    let p0 = sheet.to_2d(line_pt);
    let d2 = [dot(dir, sheet.u_axis), dot(dir, sheet.v_axis)];
    let poly: Vec<[f64; 2]> = sheet.polygon.iter().map(|&p| sheet.to_2d(p)).collect();
    let mut ts: Vec<f64> = Vec::new();
    for (a, b) in closed_pairs(&poly) {
        let e = [b[0] - a[0], b[1] - a[1]];
        let denom = cross2(d2, e);
        let diff = [a[0] - p0[0], a[1] - p0[1]];
        if denom.abs() <= 1.0e-12 {
            if cross2(diff, d2).abs() <= tol {
                // Collinear with edge: add both edge endpoint parameters.
                let d2_sq = d2[0] * d2[0] + d2[1] * d2[1];
                if d2_sq > 0.0 {
                    ts.push(((a[0] - p0[0]) * d2[0] + (a[1] - p0[1]) * d2[1]) / d2_sq);
                    ts.push(((b[0] - p0[0]) * d2[0] + (b[1] - p0[1]) * d2[1]) / d2_sq);
                }
            }
        } else {
            let t = cross2(diff, e) / denom;
            let s = cross2(diff, d2) / denom;
            if (-1.0e-7..=1.0 + 1.0e-7).contains(&s) {
                ts.push(t);
            }
        }
    }
    ts.sort_by(|a, b| a.total_cmp(b));
    let mut uniq: Vec<f64> = Vec::new();
    for t in ts {
        if uniq.last().is_none_or(|&prev| (t - prev).abs() > tol) {
            uniq.push(t);
        }
    }
    let mut out = Vec::new();
    for (t0, t1) in adj_pairs(&uniq) {
        let tm = 0.5 * (t0 + t1);
        let mid = [p0[0] + tm * d2[0], p0[1] + tm * d2[1]];
        if point_in_poly_2d_inclusive(mid, &poly, tol) {
            out.push((t0, t1));
        }
    }
    out
}

/// Exact 2-D planar straight-line arrangement: splits `outer` polygon + all
/// `imprints` at every pairwise crossing/touch, extracts all minimal bounded
/// CCW faces strictly inside `outer`.
fn arrange_2d_polygon_with_imprints(
    outer: &[[f64; 2]],
    imprints: &[([f64; 2], [f64; 2])],
    tol: f64,
) -> Vec<Vec<[f64; 2]>> {
    let mut raw_segs: Vec<([f64; 2], [f64; 2])> = closed_pairs(outer).collect();
    for &(a, b) in imprints {
        if dist2(a, b) > tol {
            raw_segs.push((a, b));
        }
    }

    // 1. Split every segment at all intersections / endpoints lying on it.
    let m = raw_segs.len();
    let mut split_params: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; m];
    for i in 0..m {
        let Some(&(a0, a1)) = raw_segs.get(i) else {
            continue;
        };
        let da = [a1[0] - a0[0], a1[1] - a0[1]];
        let la2 = da[0] * da[0] + da[1] * da[1];
        if la2 <= tol * tol {
            continue;
        }
        for j in (i + 1)..m {
            let Some(&(b0, b1)) = raw_segs.get(j) else {
                continue;
            };
            let db = [b1[0] - b0[0], b1[1] - b0[1]];
            let lb2 = db[0] * db[0] + db[1] * db[1];
            if lb2 <= tol * tol {
                continue;
            }
            let denom = cross2(da, db);
            let diff = [b0[0] - a0[0], b0[1] - a0[1]];
            if denom.abs() <= 1.0e-12 * (la2 * lb2).sqrt() {
                // Parallel: check collinearity and project endpoints.
                if cross2(diff, da).abs() <= tol * la2.sqrt() {
                    for &pt in &[b0, b1] {
                        let t = ((pt[0] - a0[0]) * da[0] + (pt[1] - a0[1]) * da[1]) / la2;
                        if t > -1.0e-7 && t < 1.0 + 1.0e-7 {
                            if let Some(sp) = split_params.get_mut(i) {
                                sp.push(t.clamp(0.0, 1.0));
                            }
                        }
                    }
                    for &pt in &[a0, a1] {
                        let s = ((pt[0] - b0[0]) * db[0] + (pt[1] - b0[1]) * db[1]) / lb2;
                        if s > -1.0e-7 && s < 1.0 + 1.0e-7 {
                            if let Some(sp) = split_params.get_mut(j) {
                                sp.push(s.clamp(0.0, 1.0));
                            }
                        }
                    }
                }
            } else {
                let t = cross2(diff, db) / denom;
                let s = cross2(diff, da) / denom;
                if (-1.0e-7..=1.0 + 1.0e-7).contains(&t) && (-1.0e-7..=1.0 + 1.0e-7).contains(&s) {
                    if let Some(sp) = split_params.get_mut(i) {
                        sp.push(t.clamp(0.0, 1.0));
                    }
                    if let Some(sp) = split_params.get_mut(j) {
                        sp.push(s.clamp(0.0, 1.0));
                    }
                }
            }
        }
    }

    // 2. Intern 2-D vertices and deduplicate undirected elementary edges.
    let mut verts: Vec<[f64; 2]> = Vec::new();
    let intern = |verts: &mut Vec<[f64; 2]>, p: [f64; 2]| -> usize {
        for (idx, &q) in verts.iter().enumerate() {
            if dist2(p, q) <= 10.0 * tol {
                return idx;
            }
        }
        let idx = verts.len();
        verts.push(p);
        idx
    };

    let mut edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (i, mut ts) in split_params.into_iter().enumerate() {
        ts.sort_by(|a, b| a.total_cmp(b));
        let Some(&(a0, a1)) = raw_segs.get(i) else {
            continue;
        };
        let mut prev_v: Option<usize> = None;
        for t in ts {
            let p = [a0[0] + t * (a1[0] - a0[0]), a0[1] + t * (a1[1] - a0[1])];
            let vi = intern(&mut verts, p);
            if let Some(u) = prev_v {
                if u != vi {
                    if let (Some(&vu), Some(&vvi)) = (verts.get(u), verts.get(vi)) {
                        let mid = [0.5 * (vu[0] + vvi[0]), 0.5 * (vu[1] + vvi[1])];
                        if point_in_poly_2d_inclusive(mid, outer, 10.0 * tol) {
                            let key = if u < vi { (u, vi) } else { (vi, u) };
                            edges.insert(key);
                        }
                    }
                }
            }
            prev_v = Some(vi);
        }
    }

    // 3. Prune dangling degree-1 hair edges iteratively so only cycle edges remain.
    loop {
        let mut deg = vec![0usize; verts.len()];
        for &(u, v) in &edges {
            if let Some(d) = deg.get_mut(u) {
                *d += 1;
            }
            if let Some(d) = deg.get_mut(v) {
                *d += 1;
            }
        }
        let before = edges.len();
        edges.retain(|&(u, v)| {
            deg.get(u).copied().unwrap_or(0) >= 2 && deg.get(v).copied().unwrap_or(0) >= 2
        });
        if edges.len() == before {
            break;
        }
    }
    if edges.is_empty() {
        return Vec::new();
    }

    // 4. Build directed half-edges sorted CCW around each vertex and trace
    //    minimal left-turning bounded cycles (planar DCEL face extraction).
    let mut half_edges: Vec<(usize, usize)> = Vec::with_capacity(edges.len() * 2);
    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); verts.len()];
    for &(u, v) in &edges {
        let he_fwd = half_edges.len();
        half_edges.push((u, v));
        if let Some(list) = outgoing.get_mut(u) {
            list.push(he_fwd);
        }
        let he_rev = half_edges.len();
        half_edges.push((v, u));
        if let Some(list) = outgoing.get_mut(v) {
            list.push(he_rev);
        }
    }
    for (u, list) in outgoing.iter_mut().enumerate() {
        let Some(&pu) = verts.get(u) else {
            continue;
        };
        list.sort_by(|&a, &b| {
            let (Some(&va), Some(&vb)) = (
                half_edges.get(a).and_then(|he| verts.get(he.1)),
                half_edges.get(b).and_then(|he| verts.get(he.1)),
            ) else {
                return std::cmp::Ordering::Equal;
            };
            let ang_a = (va[1] - pu[1]).atan2(va[0] - pu[0]);
            let ang_b = (vb[1] - pu[1]).atan2(vb[0] - pu[0]);
            ang_a.total_cmp(&ang_b)
        });
    }

    let mut visited = vec![false; half_edges.len()];
    let mut faces: Vec<Vec<[f64; 2]>> = Vec::new();
    for start_he in 0..half_edges.len() {
        if visited.get(start_he).copied().unwrap_or(true) {
            continue;
        }
        let mut cycle_verts: Vec<[f64; 2]> = Vec::new();
        let mut cur = start_he;
        let mut steps = 0usize;
        while visited.get(cur).copied() == Some(false) && steps <= half_edges.len() {
            if let Some(slot) = visited.get_mut(cur) {
                *slot = true;
            }
            let Some(&(u, v)) = half_edges.get(cur) else {
                break;
            };
            let Some(&vert_u) = verts.get(u) else {
                break;
            };
            cycle_verts.push(vert_u);
            // Twin of cur is cur ^ 1 (from v to u). Next half-edge for a CCW face
            // is the one IMMEDIATELY BEFORE twin in v's CCW outgoing list!
            let twin = cur ^ 1;
            let Some(list) = outgoing.get(v) else {
                break;
            };
            let Some(pos) = list.iter().position(|&he| he == twin) else {
                break;
            };
            let next_pos = if pos == 0 { list.len() - 1 } else { pos - 1 };
            let Some(&next_he) = list.get(next_pos) else {
                break;
            };
            cur = next_he;
            steps += 1;
        }
        if cur == start_he && cycle_verts.len() >= 3 {
            let area = signed_area_2d(&cycle_verts);
            if area > tol * tol {
                if let Some((c, _)) = interior_sample_point_2d(&cycle_verts) {
                    if point_in_poly_2d_inclusive(c, outer, 10.0 * tol) {
                        faces.push(cycle_verts);
                    }
                }
            }
        }
    }
    faces
}

fn split_t_junctions(verts: &[[f64; 3]], loops: Vec<Vec<usize>>, tol: f64) -> Vec<Vec<usize>> {
    let mut out = Vec::with_capacity(loops.len());
    for lp in loops {
        let mut new_lp = Vec::with_capacity(lp.len());
        for (a, b) in closed_pairs(&lp) {
            new_lp.push(a);
            let (Some(&pa), Some(&pb)) = (verts.get(a), verts.get(b)) else {
                continue;
            };
            let ab = sub(pb, pa);
            let ab2 = dot(ab, ab);
            if ab2 <= tol * tol {
                continue;
            }
            let mut mids: Vec<(f64, usize)> = Vec::new();
            for (vi, &pv) in verts.iter().enumerate() {
                if vi == a || vi == b {
                    continue;
                }
                let ap = sub(pv, pa);
                let t = dot(ap, ab) / ab2;
                if t > 1.0e-6 && t < 1.0 - 1.0e-6 {
                    let proj = add(pa, scale(ab, t));
                    if norm(sub(pv, proj)) <= tol {
                        mids.push((t, vi));
                    }
                }
            }
            mids.sort_by(|x, y| x.0.total_cmp(&y.0));
            for (_, vi) in mids {
                if new_lp.last().copied() != Some(vi) {
                    new_lp.push(vi);
                }
            }
        }
        out.push(new_lp);
    }
    out
}

fn planar_net_for_loop(loop_idx: &[usize], verts: &[[f64; 3]]) -> Option<RationalNet> {
    if loop_idx.len() < 3 {
        return None;
    }
    let pts: Vec<[f64; 3]> = loop_idx
        .iter()
        .filter_map(|&i| verts.get(i).copied())
        .collect();
    let &origin = pts.first()?;
    let mut normal = [0.0_f64; 3];
    for (a, b) in closed_pairs(&pts) {
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let n_hat = normalize(normal)?;
    let ref_ax = if n_hat[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u_ax = normalize(cross(n_hat, ref_ax))?;
    let v_ax = cross(n_hat, u_ax);
    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    for &p in &pts {
        let rel = sub(p, origin);
        let pu = dot(rel, u_ax);
        let pv = dot(rel, v_ax);
        u_min = u_min.min(pu);
        u_max = u_max.max(pu);
        v_min = v_min.min(pv);
        v_max = v_max.max(pv);
    }
    let du = (u_max - u_min).max(1.0e-6);
    let dv = (v_max - v_min).max(1.0e-6);
    let p00 = add(origin, add(scale(u_ax, u_min), scale(v_ax, v_min)));
    let p10 = add(origin, add(scale(u_ax, u_min + du), scale(v_ax, v_min)));
    let p01 = add(origin, add(scale(u_ax, u_min), scale(v_ax, v_min + dv)));
    let p11 = add(
        origin,
        add(scale(u_ax, u_min + du), scale(v_ax, v_min + dv)),
    );
    let loop_uv: Vec<[f64; 2]> = pts
        .iter()
        .map(|&p| {
            let rel = sub(p, origin);
            [
                ((dot(rel, u_ax) - u_min) / du).clamp(0.0, 1.0),
                ((dot(rel, v_ax) - v_min) / dv).clamp(0.0, 1.0),
            ]
        })
        .collect();
    RationalNet::from_parts(
        1,
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
        vec![p00, p10, p01, p11],
        vec![1.0; 4],
        loop_uv,
    )
}

#[inline]
fn cross2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

#[inline]
fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn signed_area_2d(poly: &[[f64; 2]]) -> f64 {
    let mut a = 0.0_f64;
    for (p, q) in closed_pairs(poly) {
        a += p[0] * q[1] - p[1] * q[0];
    }
    0.5 * a
}

fn point_in_poly_2d_inclusive(p: [f64; 2], poly: &[[f64; 2]], tol: f64) -> bool {
    for (a, b) in closed_pairs(poly) {
        if dist_point_seg_2d(p, a, b) <= tol {
            return true;
        }
    }
    point_in_poly_2d_strict(p, poly)
}

fn point_in_poly_2d_strict(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    for (a, b) in closed_pairs(poly) {
        if ((a[1] > p[1]) != (b[1] > p[1]))
            && (p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0])
        {
            inside = !inside;
        }
    }
    inside
}

fn dist_point_seg_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let l2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist2(p, [a[0] + t * ab[0], a[1] + t * ab[1]])
}

/// Returns a guaranteed strictly-interior point of a simple CCW 2-D polygon
/// together with its distance to the polygon boundary (inradius witness).
fn interior_sample_point_2d(poly: &[[f64; 2]]) -> Option<([f64; 2], f64)> {
    let n = poly.len();
    if n < 3 {
        return None;
    }
    let boundary_dist = |p: [f64; 2]| -> f64 {
        let mut best = f64::INFINITY;
        for (a, b) in closed_pairs(poly) {
            best = best.min(dist_point_seg_2d(p, a, b));
        }
        best
    };
    // Try centroid first (works for every convex polygon).
    let mut cx = 0.0;
    let mut cy = 0.0;
    for p in poly {
        cx += p[0];
        cy += p[1];
    }
    let c = [cx / n as f64, cy / n as f64];
    if point_in_poly_2d_strict(c, poly) {
        let d = boundary_dist(c);
        if d > 1.0e-12 {
            return Some((c, d));
        }
    }
    // Concave fallback: search ear triangle centroids and pick the deepest interior point.
    let mut best_pt = None;
    let mut best_d = 0.0_f64;
    for (prev, cur, next) in closed_triples_prev(poly) {
        if cross2(
            [cur[0] - prev[0], cur[1] - prev[1]],
            [next[0] - cur[0], next[1] - cur[1]],
        ) <= 0.0
        {
            continue;
        }
        let tri_c = [
            (prev[0] + cur[0] + next[0]) / 3.0,
            (prev[1] + cur[1] + next[1]) / 3.0,
        ];
        if point_in_poly_2d_strict(tri_c, poly) {
            let d = boundary_dist(tri_c);
            if d > best_d {
                best_d = d;
                best_pt = Some(tri_c);
            }
        }
    }
    best_pt.map(|p| (p, best_d))
}

// ===========================================================================
// C4 (Primitive 3): Curved Boundary-First Stratified Arrangement (Theorem 1.2)
// + Adaptive Locality Frontier (Theorem 1.3)
// ===========================================================================

/// C4 curved boundary-first stratified arrangement over C0 [`SurfaceDag`] and
/// C1 [`ImplicitArc`], plus Theorem 1.3 locality frontier partitioning &
/// overflow expansion.
pub mod curved {
    #![deny(clippy::unwrap_used)]
    #![deny(clippy::wildcard_enum_match_arm)]

    use std::collections::BTreeSet;

    use super::{
        arrange_2d_polygon_with_imprints, interior_sample_point_2d, signed_area_2d, CellMembership,
        RegionSelector, SheetId, SheetProvenance,
    };
    use crate::boolean::distance_oracle::{aabb_aabb_distance, Aabb};
    use crate::boolean::implicit_arc::ImplicitArc;
    use crate::boolean::proc_geom::{DomainBox, ProcGeomRefusal, SurfaceDag, SurfaceId};
    use crate::boolean::result_table::{add, scale, FaceId};
    use crate::boolean::witness;

    /// Theorem 1.3 locality frontier partitioning a solid's faces into the
    /// minimal affected set (`M_new △ M_old ⊆ A`) and the untouched complement
    /// whose geometry & material membership stay byte-identical.
    #[derive(Clone, Debug, PartialEq)]
    pub struct LocalityFrontier {
        /// Conservative affected bounding box `A`.
        pub affected_region: Aabb,
        /// Faces whose certified enclosure intersects `A` (enter the arrangement).
        pub affected_faces: BTreeSet<FaceId>,
        /// Faces disjoint from `A` (bypassed untouched).
        pub untouched_faces: BTreeSet<FaceId>,
        /// Number of adaptive overflow expansion rounds performed.
        pub expansion_rounds: usize,
    }

    impl LocalityFrontier {
        /// Computes the initial Theorem 1.3 locality frontier for `affected_region`
        /// padded by `margin`, recording skipped faces in `c4.frontier_faces_skipped`.
        pub fn compute(face_aabbs: &[(FaceId, Aabb)], affected_region: Aabb, margin: f64) -> Self {
            let mut affected_faces = BTreeSet::new();
            let mut untouched_faces = BTreeSet::new();
            let pad = margin.max(0.0);
            for &(fid, aabb) in face_aabbs {
                if aabb_aabb_distance(aabb, affected_region) <= pad {
                    affected_faces.insert(fid);
                } else {
                    untouched_faces.insert(fid);
                }
            }
            if !untouched_faces.is_empty() {
                witness::event_by("c4", "frontier_faces_skipped", untouched_faces.len() as u64);
            }
            Self {
                affected_region,
                affected_faces,
                untouched_faces,
                expansion_rounds: 0,
            }
        }

        /// Adaptively expands the locality frontier across BOTH topological
        /// face adjacency AND spatial overlap across narrow gaps whenever an
        /// overflowed feature (e.g. blend or offset sheet) reaches `overflow_boxes`
        /// until a certified unaffected frontier fixed point is reached.
        pub fn expand_across_overflow(
            &mut self,
            face_aabbs: &[(FaceId, Aabb)],
            face_adjacency: &[(FaceId, FaceId)],
            overflow_boxes: &[Aabb],
            gap_margin: f64,
        ) {
            let pad = gap_margin.max(0.0);
            for &ov in overflow_boxes {
                super::extend_aabb(&mut self.affected_region, ov);
            }
            loop {
                let mut newly_added = Vec::new();
                // 1. Spatial narrow-gap expansion: any untouched face within `pad` of `affected_region`.
                for &(fid, aabb) in face_aabbs {
                    if self.untouched_faces.contains(&fid)
                        && aabb_aabb_distance(aabb, self.affected_region) <= pad
                    {
                        newly_added.push((fid, aabb));
                    }
                }
                // 2. Topological adjacency expansion for faces touching an overflow box.
                for &(a, b) in face_adjacency {
                    let check_neighbor = |src: FaceId, dst: FaceId| -> Option<(FaceId, Aabb)> {
                        if !self.affected_faces.contains(&src)
                            || !self.untouched_faces.contains(&dst)
                        {
                            return None;
                        }
                        let (_, src_box) = face_aabbs.iter().find(|(id, _)| *id == src)?;
                        let hits_overflow = overflow_boxes
                            .iter()
                            .any(|&ov| aabb_aabb_distance(*src_box, ov) <= pad);
                        if hits_overflow {
                            let (_, dst_box) = face_aabbs.iter().find(|(id, _)| *id == dst)?;
                            Some((dst, *dst_box))
                        } else {
                            None
                        }
                    };
                    if let Some(pair) = check_neighbor(a, b) {
                        newly_added.push(pair);
                    }
                    if let Some(pair) = check_neighbor(b, a) {
                        newly_added.push(pair);
                    }
                }
                if newly_added.is_empty() {
                    break;
                }
                self.expansion_rounds += 1;
                for (fid, aabb) in newly_added {
                    if self.untouched_faces.remove(&fid) {
                        self.affected_faces.insert(fid);
                        super::extend_aabb(&mut self.affected_region, aabb);
                    }
                }
            }
        }
    }

    /// One curved procedural candidate sheet in its 2-D parameter domain `(u, v)`.
    #[derive(Clone, Debug)]
    pub struct CurvedCandidateSheet {
        /// Sheet identity.
        pub id: SheetId,
        /// Procedural surface handle in [`SurfaceDag`].
        pub surface: SurfaceId,
        /// Bounded UV domain box.
        pub domain: DomainBox,
        /// Outer UV trim loop (CCW in parameter space).
        pub outer_uv: Vec<[f64; 2]>,
        /// UV imprint segments (projected directly from C1 [`ImplicitArc`]s,
        /// spring rails, oblique end trims, or seam curves).
        pub uv_imprints: Vec<([f64; 2], [f64; 2])>,
        /// Provenance tag.
        pub provenance: SheetProvenance,
    }

    impl CurvedCandidateSheet {
        /// Creates a curved candidate sheet over the full rectangle of `domain`.
        pub fn from_domain(
            id: SheetId,
            surface: SurfaceId,
            domain: DomainBox,
            provenance: SheetProvenance,
        ) -> Self {
            let outer_uv = vec![
                [domain.u[0], domain.v[0]],
                [domain.u[1], domain.v[0]],
                [domain.u[1], domain.v[1]],
                [domain.u[0], domain.v[1]],
            ];
            Self {
                id,
                surface,
                domain,
                outer_uv,
                uv_imprints: Vec::new(),
                provenance,
            }
        }

        /// Projects a C1 [`ImplicitArc`] onto this sheet's UV domain as exact
        /// chart-pulled UV segments (`side = 0` for `arc.surfaces.0`, `side = 1`
        /// for `arc.surfaces.1`).
        pub fn imprint_implicit_arc(&mut self, arc: &ImplicitArc, side: u8) {
            let uv_of = |q: [f64; 4]| {
                if side == 0 {
                    [q[0], q[1]]
                } else {
                    [q[2], q[3]]
                }
            };
            for chart in &arc.charts {
                let a = uv_of(chart.start_q);
                let b = uv_of(chart.end_q);
                self.uv_imprints.push((a, b));
            }
        }

        /// Adds an explicit UV curve polyline (e.g. an internal seam or spring rail).
        pub fn imprint_uv_polyline(&mut self, pts: &[[f64; 2]]) {
            for (a, b) in super::adj_pairs(pts) {
                self.uv_imprints.push((a, b));
            }
        }
    }

    /// One surviving open 2-D UV cell extracted by Theorem 1.2 (`b^+(f) != b^-(f)`).
    #[derive(Clone, Debug, PartialEq)]
    pub struct CurvedBoundaryCell {
        /// Owning sheet ID.
        pub sheet: SheetId,
        /// Owning procedural surface handle.
        pub surface: SurfaceId,
        /// UV boundary loop of the surviving cell (CCW in UV).
        pub uv_loop: Vec<[f64; 2]>,
        /// Interior UV witness point used for two-sided classification.
        pub interior_uv: [f64; 2],
        /// Lifted 3-D point at `interior_uv`.
        pub interior_point: [f64; 3],
        /// True when the result outward normal matches `surface`'s own normal
        /// (`b^- = Selected, b^+ = Unselected`); false when reversed (`b^+ = Selected, b^- = Unselected`).
        pub orientation_matches_surface: bool,
        /// Signed UV area of this surviving cell.
        pub uv_area: f64,
    }

    /// Outcome of Theorem 1.2 boundary-first curved arrangement on one sheet.
    #[derive(Clone, Debug, PartialEq)]
    pub struct CurvedArrangementResult {
        /// Total 2-D UV cells produced by subdividing the sheet domain.
        pub total_uv_cells: usize,
        /// Cells surviving `b^+(f) != b^-(f)` (zero explicit 3-D cells built!).
        pub surviving_cells: Vec<CurvedBoundaryCell>,
        /// True when the entire face vanished (`surviving_cells.is_empty()`).
        pub face_disappeared: bool,
    }

    /// Theorem 1.2 boundary-first extraction on a curved procedural candidate
    /// sheet: subdivides the 2-D UV domain with all imprinted C1 `ImplicitArc`s,
    /// probes `b^+(f)` and `b^-(f)` at `p ± probe_delta * n` through `selector`,
    /// and retains ONLY cells where `b^+(f) != b^-(f)`.
    pub fn arrange_curved_sheet_uv<S: RegionSelector>(
        sheet: &CurvedCandidateSheet,
        dag: &SurfaceDag,
        selector: &S,
        probe_delta: f64,
        uv_tol: f64,
    ) -> Result<CurvedArrangementResult, ProcGeomRefusal> {
        let cells = arrange_2d_polygon_with_imprints(&sheet.outer_uv, &sheet.uv_imprints, uv_tol);
        let total_uv_cells = cells.len();
        let mut surviving = Vec::new();

        for cell in cells {
            let Some((uv_mid, _)) = interior_sample_point_2d(&cell) else {
                continue;
            };
            let j1 = dag.eval_jet1(sheet.surface, uv_mid)?;
            let p_plus = add(j1.p, scale(j1.normal, probe_delta));
            let p_minus = add(j1.p, scale(j1.normal, -probe_delta));
            let b_plus = selector.classify(p_plus);
            let b_minus = selector.classify(p_minus);
            match (b_minus, b_plus) {
                (CellMembership::Selected, CellMembership::Unselected) => {
                    surviving.push(CurvedBoundaryCell {
                        sheet: sheet.id,
                        surface: sheet.surface,
                        uv_area: signed_area_2d(&cell).abs(),
                        uv_loop: cell,
                        interior_uv: uv_mid,
                        interior_point: j1.p,
                        orientation_matches_surface: true,
                    });
                }
                (CellMembership::Unselected, CellMembership::Selected) => {
                    surviving.push(CurvedBoundaryCell {
                        sheet: sheet.id,
                        surface: sheet.surface,
                        uv_area: signed_area_2d(&cell).abs(),
                        uv_loop: cell,
                        interior_uv: uv_mid,
                        interior_point: j1.p,
                        orientation_matches_surface: false,
                    });
                }
                (CellMembership::Selected, CellMembership::Selected)
                | (CellMembership::Unselected, CellMembership::Unselected)
                | (CellMembership::OnBoundary, _)
                | (_, CellMembership::OnBoundary) => {}
            }
        }

        let face_disappeared = surviving.is_empty();
        Ok(CurvedArrangementResult {
            total_uv_cells,
            surviving_cells: surviving,
            face_disappeared,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::boolean::candidate_arrange::FnSelector;
        use crate::boolean::implicit_arc::{march_procedural_arc, ArcId, ProceduralMarchConfig};
        use crate::boolean::proc_geom::{
            AnalyticSurface, CanalDef, CubicCurve3, DraftDef, RadiusLaw,
        };

        trait TestExpect<T> {
            #[track_caller]
            fn must(self, msg: &str) -> T;
        }

        impl<T> TestExpect<T> for Option<T> {
            #[track_caller]
            fn must(self, msg: &str) -> T {
                match self {
                    Some(v) => v,
                    None => panic!("{msg}"),
                }
            }
        }

        impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
            #[track_caller]
            fn must(self, msg: &str) -> T {
                match self {
                    Ok(v) => v,
                    Err(err) => panic!("{msg}: {err:?}"),
                }
            }
        }
        #[test]
        fn theorem_1_3_locality_frontier_skips_untouched_and_expands_on_overflow() {
            let faces = vec![
                (FaceId(0), ([0.0, 0.0, 0.0], [2.0, 2.0, 2.0])),
                (FaceId(1), ([2.0, 0.0, 0.0], [4.0, 2.0, 2.0])),
                (FaceId(2), ([4.1, 0.0, 0.0], [6.0, 2.0, 2.0])), // narrow 0.1 gap from FaceId(1)!
                (FaceId(3), ([50.0, 50.0, 50.0], [52.0, 52.0, 52.0])),
            ];
            let adj = vec![(FaceId(0), FaceId(1))];
            let mut frontier =
                LocalityFrontier::compute(&faces, ([0.0, 0.0, 0.0], [1.5, 2.0, 2.0]), 0.01);
            assert!(frontier.affected_faces.contains(&FaceId(0)));
            assert!(!frontier.affected_faces.contains(&FaceId(1)));
            assert!(!frontier.affected_faces.contains(&FaceId(3)));
            assert_eq!(frontier.untouched_faces.len(), 3);

            // Feature overflows into FaceId(1)'s region [1.8, 4.05] -> pulls in FaceId(1) AND
            // non-adjacent FaceId(2) across the 0.1 narrow gap, while keeping FaceId(3) untouched!
            frontier.expand_across_overflow(
                &faces,
                &adj,
                &[([1.8, 0.0, 0.0], [4.05, 2.0, 2.0])],
                0.15,
            );
            assert!(frontier.affected_faces.contains(&FaceId(0)));
            assert!(frontier.affected_faces.contains(&FaceId(1)));
            assert!(frontier.affected_faces.contains(&FaceId(2)));
            assert!(frontier.untouched_faces.contains(&FaceId(3)));
            assert!(frontier.expansion_rounds >= 1);
        }

        #[test]
        fn theorem_1_2_partial_mid_edge_seam_consumption_and_oblique_canal_trim() {
            let mut dag = SurfaceDag::new();
            // Cylinder R = 3 along Z, u ∈ [0, 1.5], v ∈ [0, 6] with an internal seam at u = 0.75.
            // Oblique plane z = 3.0 + 0.4 * x cuts across the cylinder AND across the seam u = 0.75!
            let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
                origin: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
                radius: 3.0,
                outward_radial: true,
            });
            let oblique = dag.add_analytic(AnalyticSurface::Plane {
                origin: [0.0, 0.0, 3.0],
                normal: [-0.4 / 1.0_f64.hypot(0.4), 0.0, 1.0 / 1.0_f64.hypot(0.4)],
                u_axis: [1.0 / 1.0_f64.hypot(0.4), 0.0, 0.4 / 1.0_f64.hypot(0.4)],
                v_axis: [0.0, 1.0, 0.0],
            });
            let dom_cyl = DomainBox::new([0.0, 1.5], [0.0, 6.0]).must("dom_cyl");
            let cfg = ProceduralMarchConfig {
                step_length: 0.4,
                max_steps: 30,
                newton_tol: 1.0e-11,
                left_domain: Some(dom_cyl),
                right_domain: None,
            };
            // Seed at u_cyl = 0 => (3, 0, 3 + 1.2 = 4.2) -> plane u_pl = 3 * sqrt(1 + 0.16), v_pl = 0.
            let u_pl0 = 3.0 * 1.0_f64.hypot(0.4);
            let arc = march_procedural_arc(
                ArcId(40),
                &dag,
                cyl,
                oblique,
                [0.0, 4.2, u_pl0, 0.0],
                1.0,
                &cfg,
            )
            .must("oblique SSI");

            let mut sheet = CurvedCandidateSheet::from_domain(
                SheetId(0),
                cyl,
                dom_cyl,
                SheetProvenance::SourceFace(FaceId(0)),
            );
            sheet.imprint_implicit_arc(&arc, 0);
            // Internal seam line u = 0.75 running from v = 0 to v = 6 (partially consumed above oblique plane!).
            sheet.imprint_uv_polyline(&[[0.75, 0.0], [0.75, 6.0]]);

            // Material region: inside cylinder (x^2 + y^2 <= 9) AND below oblique plane (z <= 3 + 0.4 x).
            let selector = FnSelector(|p: [f64; 3]| {
                let in_cyl = p[0] * p[0] + p[1] * p[1] <= 9.0;
                let below = p[2] <= 3.0 + 0.4 * p[0];
                if in_cyl && below {
                    CellMembership::Selected
                } else {
                    CellMembership::Unselected
                }
            });

            let res = arrange_curved_sheet_uv(&sheet, &dag, &selector, 1.0e-3, 1.0e-6)
                .must("curved arrange");
            // 4 UV cells (left/right of seam × below/above oblique cut); ONLY the 2 lower cells survive!
            assert_eq!(
                res.total_uv_cells, 4,
                "2x2 split across seam and oblique cut"
            );
            assert_eq!(
                res.surviving_cells.len(),
                2,
                "only lower half survives (seam partially consumed)"
            );
            assert!(!res.face_disappeared);
            for cell in &res.surviving_cells {
                assert!(cell.orientation_matches_surface);
                assert!(cell.interior_point[2] < 3.0 + 0.4 * cell.interior_point[0]);
            }

            // Disappearing face check: if material is strictly outside cylinder everywhere, 0 cells survive!
            let empty_sel = FnSelector(|_| CellMembership::Unselected);
            let vanished = arrange_curved_sheet_uv(&sheet, &dag, &empty_sel, 1.0e-3, 1.0e-6)
                .must("vanished arrange");
            assert!(vanished.face_disappeared);
            assert!(vanished.surviving_cells.is_empty());
        }

        #[test]
        fn theorem_1_2_ruled_draft_and_canal_end_trim_share_same_arrangement() {
            let mut dag = SurfaceDag::new();
            // Ruled 10° draft surface along straight X base curve cut by plane z = 2.0.
            let draft = dag.add_draft(DraftDef {
                base_curve: CubicCurve3 {
                    ctrl: [
                        [0.0, 0.0, 0.0],
                        [2.0, 0.0, 0.0],
                        [4.0, 0.0, 0.0],
                        [6.0, 0.0, 0.0],
                    ],
                },
                pull_dir: [0.0, 0.0, 1.0],
                draft_angle: 10.0_f64.to_radians(),
            });
            let dom = DomainBox::new([0.0, 1.0], [0.0, 4.0]).must("draft dom");
            let mut sheet = CurvedCandidateSheet::from_domain(
                SheetId(1),
                draft,
                dom,
                SheetProvenance::OffsetFace(FaceId(1)),
            );
            let v_cut = 2.0 / 10.0_f64.to_radians().cos();
            sheet.imprint_uv_polyline(&[[0.0, v_cut], [1.0, v_cut]]);

            // Material region: y >= y_draft(z) and z <= 2.0.
            let tan_a = 10.0_f64.to_radians().tan();
            let sel = FnSelector(|p: [f64; 3]| {
                if p[2] <= 2.0 && p[1] >= -p[2] * tan_a {
                    CellMembership::Selected
                } else {
                    CellMembership::Unselected
                }
            });
            let res = arrange_curved_sheet_uv(&sheet, &dag, &sel, 1.0e-3, 1.0e-6) // H-3: test fixture tolerances
                .must("draft arrange");
            assert_eq!(res.total_uv_cells, 2);
            assert_eq!(res.surviving_cells.len(), 1);
            assert!(res.surviving_cells[0].interior_point[2] < 2.0);

            // Procedural canal trimmed obliquely by plane x = 4.5 (keeps x <= 4.5 half).
            let canal = dag.add_canal(CanalDef {
                spine: CubicCurve3 {
                    ctrl: [
                        [0.0, 0.0, 0.0],
                        [3.0, 0.0, 0.0],
                        [6.0, 0.0, 0.0],
                        [9.0, 0.0, 0.0],
                    ],
                },
                radius: RadiusLaw::Constant(1.0),
                ref_dir: [0.0, 0.0, 1.0],
                outward_radial: true,
            });
            let dom_c = DomainBox::new([0.0, 1.0], [-1.0, 1.0]).must("canal dom");
            let mut c_sheet = CurvedCandidateSheet::from_domain(
                SheetId(2),
                canal,
                dom_c,
                SheetProvenance::EdgeStratum(0),
            );
            c_sheet.imprint_uv_polyline(&[[0.5, -1.0], [0.5, 1.0]]);
            let c_sel = FnSelector(|p: [f64; 3]| {
                if p[0] <= 4.5 && p[1] * p[1] + p[2] * p[2] <= 1.0 {
                    CellMembership::Selected
                } else {
                    CellMembership::Unselected
                }
            });
            let c_res = arrange_curved_sheet_uv(&c_sheet, &dag, &c_sel, 1.0e-3, 1.0e-6)
                .must("canal arrange");
            assert_eq!(c_res.total_uv_cells, 2);
            assert_eq!(c_res.surviving_cells.len(), 1);
            assert!(c_res.surviving_cells[0].interior_point[0] < 4.5);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::boolfn::Expr;
    use crate::boolean::nary::realize_nary;

    /// Extrudes a CCW 2-D polygon along Z in `[z0, z1]` into a closed `ResultTable`.

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }
    fn extrude_poly_2d(poly: &[[f64; 2]], z0: f64, z1: f64) -> ResultTable {
        let n = poly.len();
        let mut verts = Vec::with_capacity(2 * n);
        for &[x, y] in poly {
            verts.push([x, y, z0]);
        }
        for &[x, y] in poly {
            verts.push([x, y, z1]);
        }
        let mut loops: Vec<Vec<usize>> = Vec::with_capacity(n + 2);
        // Bottom cap (CW viewed from +Z -> normal -Z).
        loops.push((0..n).rev().collect());
        // Top cap (CCW -> normal +Z).
        loops.push((n..2 * n).collect());
        // Side quads.
        for i in 0..n {
            let j = (i + 1) % n;
            loops.push(vec![i, j, n + j, n + i]);
        }
        let mut faces = Vec::with_capacity(loops.len());
        for lp in loops {
            let net = planar_net_for_loop(&lp, &verts);
            let outer_uv = net
                .as_ref()
                .map(|m| m.loop_uv().to_vec())
                .unwrap_or_default();
            faces.push(LeafFaceInput {
                carriers: vec![CarrierClass::Line; lp.len()],
                loop_: lp,
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net,
                outer_uv,
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            });
        }
        let boundary = LeafBoundary::from_face_inputs(verts, faces).must("extruded boundary");
        ResultTable::from_assembly(None, &boundary, &[])
    }

    #[test]
    fn m7_boolfn_selector_computes_exact_boolean_difference_via_candidate_arrangement() {
        // Box A: [0, 4]^3 (V = 64), Box B: [2, 6] x [0, 4] x [0, 4] (overlap [2,4]x[0,4]^2 = 32).
        let a = extrude_poly_2d(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]], 0.0, 4.0);
        let b = extrude_poly_2d(&[[2.0, 0.0], [6.0, 0.0], [6.0, 4.0], [2.0, 4.0]], 0.0, 4.0);
        let mut sheets = Vec::new();
        let mut id = 0u32;
        for (op_idx, tbl) in [&a, &b].iter().enumerate() {
            for (fi, f) in tbl.faces().iter().enumerate() {
                let FaceCarrier::Plane { normal, .. } = f.carrier else {
                    continue;
                };
                let poly = f
                    .outer
                    .iter()
                    .map(|&vi| {
                        tbl.vertices()
                            .get(vi)
                            .map(|v| v.point)
                            .ok_or_else(|| format!("vertex {vi} out of range"))
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .must("face outer vertices");
                sheets.push(
                    CandidateSheet::from_polygon(
                        SheetId(id),
                        poly,
                        normal,
                        SheetProvenance::BooleanOperand {
                            operand: op_idx,
                            face: fi,
                        },
                    )
                    .must("sheet"),
                );
                id += 1;
            }
        }
        let diff = BoolFn::new(Expr::And(vec![
            Expr::Var(0),
            Expr::Not(Box::new(Expr::Var(1))),
        ]));
        let selector = BoolFnSelector {
            func: &diff,
            operands: &[&a, &b],
        };
        let (res, rep) = arrange_candidate_sheets(&sheets, &selector).must("bool arrange");
        let (vol, _) = res.exact_volume_and_area();
        assert!(
            (vol - 32.0).abs() < 1.0e-6,
            "expected A\\B vol 32.0, got {vol} (rep={rep:?})"
        );
        assert_eq!(rep.shell_components, 1);
    }

    #[test]
    fn m7_dumbbell_narrow_gap_split_cavity_and_exact_critical_2t_refusal() {
        // Dumbbell polygon extruded along Z in [0, 6]:
        // Left lobe:  x in [-6, -2], y in [-3, 3] (4 x 6 x 6 = 144)
        // Neck bridge: x in [-2,  2], y in [-1, 1] (width W = 2.0 along Y! 4 x 2 x 6 = 48)
        // Right lobe: x in [ 2,  6], y in [-3, 3] (4 x 6 x 6 = 144)
        // Total solid volume = 336.0.
        let dumbbell = [
            [-6.0, -3.0],
            [-2.0, -3.0],
            [-2.0, -1.0],
            [2.0, -1.0],
            [2.0, -3.0],
            [6.0, -3.0],
            [6.0, 3.0],
            [2.0, 3.0],
            [2.0, 1.0],
            [-2.0, 1.0],
            [-2.0, 3.0],
            [-6.0, 3.0],
        ];
        let solid = extrude_poly_2d(&dumbbell, 0.0, 6.0);
        let (v_src, _) = solid.exact_volume_and_area();
        assert!((v_src - 336.0).abs() < 1.0e-6);

        // 1. Sub-critical thickness t = -0.8 (2|t| = 1.6 < W = 2.0):
        //    Inner cavity stays ONE connected component (2 total shells: outer + 1 inner cavity)!
        let (sub_crit, rep_sub) =
            global_shell_solid(&solid, -0.8, ShellRegionMode::InwardHollow).must("sub-critical");
        assert_eq!(
            rep_sub.shell_components, 2,
            "sub-critical hollow dumbbell must have 1 outer + 1 connected inner shell"
        );
        let (v_sub, _) = sub_crit.exact_volume_and_area();
        // Cavity volume: two lobes (4-1.6)x(6-1.6) + neck (4+1.6)x(2-1.6)? Wait:
        // Left cavity x in [-5.2, -2.8] (2.4) x y in [-2.2, 2.2] (4.4) = 10.56
        // Right cavity x in [2.8, 5.2] (2.4) x y in [-2.2, 2.2] (4.4) = 10.56
        // Neck channel x in [-2.8, 2.8] (5.6) x y in [-0.2, 0.2] (0.4) = 2.24
        // Height z in [0.8, 5.2] = 4.4 -> cavity V = (10.56*2 + 2.24)*4.4 = 23.36 * 4.4 = 102.784
        // Shell V = 336.0 - 102.784 = 233.216!
        assert!(
            (v_sub - 233.216).abs() < 1.0e-4,
            "sub-critical dumbbell expected 233.216, got {v_sub}"
        );

        // 2. Exact critical thickness t = -1.0 (2|t| == W == 2.0):
        //    Opposing neck offset planes coincide -> MUST refuse CriticalNonManifold!
        let crit = global_shell_solid(&solid, -1.0, ShellRegionMode::InwardHollow);
        assert!(
            matches!(crit, Err(ArrangementError::CriticalNonManifold { .. })),
            "exact critical thickness 2|t| == W must refuse CriticalNonManifold, got {crit:?}"
        );

        // 3. Super-critical thickness t = -1.2 (2|t| = 2.4 > W = 2.0):
        //    The neck pinches completely shut -> interior cavity SPLITS into TWO disconnected chambers!
        //    (3 total shells: 1 outer + 2 inner cavities!).
        let (split, rep_split) =
            global_shell_solid(&solid, -1.2, ShellRegionMode::InwardHollow).must("split cavity");
        assert_eq!(
            rep_split.shell_components, 3,
            "super-critical dumbbell must split into 1 outer + 2 disconnected inner cavities!"
        );
        // Each chamber: x in [3.2, 4.8] (1.6) x y in [-1.8, 1.8] (3.6) x z in [1.2, 4.8] (3.6) = 20.736
        // Two chambers = 41.472 -> Shell V = 336.0 - 41.472 = 294.528!
        let (v_split, _) = split.exact_volume_and_area();
        assert!(
            (v_split - 294.528).abs() < 1.0e-4,
            "split-cavity dumbbell expected 294.528, got {v_split}"
        );
    }

    #[test]
    fn m7_disappearing_thin_rib_hollows_thick_body_and_reenters_boolean() {
        // Thick block [0, 6] x [0, 6] x [0, 6] (V = 216) with a thin rib protruding along +X:
        // [6, 9] x [2.5, 3.5] x [0, 6] (thickness 1.0 along Y, V = 18). Total V = 234.0.
        let rib_poly = [
            [0.0, 0.0],
            [6.0, 0.0],
            [6.0, 2.5],
            [9.0, 2.5],
            [9.0, 3.5],
            [6.0, 3.5],
            [6.0, 6.0],
            [0.0, 6.0],
        ];
        let body = extrude_poly_2d(&rib_poly, 0.0, 6.0);
        // Hollow by t = -0.8 (2|t| = 1.6 > rib thickness 1.0):
        // The rib vanishes from the inner cavity, leaving a clean cavity [0.8, 5.2]^3 (V = 4.4^3 = 85.184)!
        // Shell volume = 234.0 - 85.184 = 148.816!
        let (shelled, rep) =
            global_shell_solid(&body, -0.8, ShellRegionMode::InwardHollow).must("rib shell");
        assert_eq!(rep.shell_components, 2);
        let (vol, _) = shelled.exact_volume_and_area();
        assert!(
            (vol - 148.816).abs() < 1.0e-4,
            "disappearing-rib shell expected 148.816, got {vol}"
        );

        // Downstream R2-R6 Boolean re-entry: slice in half at z >= 3.0!
        let leaf = shelled.to_leaf_solid().must("to_leaf_solid");
        let cutter = extrude_poly_2d(
            &[[-1.0, -1.0], [10.0, -1.0], [10.0, 7.0], [-1.0, 7.0]],
            3.0,
            8.0,
        )
        .to_leaf_solid()
        .must("cutter");
        let diff = BoolFn::new(Expr::And(vec![
            Expr::Var(0),
            Expr::Not(Box::new(Expr::Var(1))),
        ]));
        let halved = realize_nary(&diff, &[leaf, cutter]).must("M7 shell Boolean re-entry");
        let h_tbl = halved.result_table().cloned().unwrap_or_else(|| {
            ResultTable::from_assembly(None, halved.assembled().must("asm"), &[])
        });
        let (h_vol, _) = h_tbl.exact_volume_and_area();
        assert!(
            (h_vol - 74.408).abs() < 1.0e-3,
            "halved disappearing-rib shell expected 74.408, got {h_vol}"
        );
    }
}
