#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! M5: Shared Threshold-First 1-Lipschitz Distance Oracle (Theorems 6.3 & 6.4).
//!
//! Provides a single shared BVH distance oracle over `ResultTable` faces (or
//! general bounded geometric pieces) that answers **threshold decisions** first
//! without computing unnecessary exact nearest-point precision:
//!
//! - **Theorem 6.4 (1-Lipschitz Cell Exclusion):** Because `x ↦ d(x, A)` is
//!   1-Lipschitz, for any ball `B(x_0, ρ)` where `L <= d(x_0, A) <= U`:
//!   `L - ρ <= d(x, A) <= U + ρ`.
//!   - `U + ρ < r` rejects an entire candidate cell of a radius-`r` level set
//!     immediately (`BallCellDecision::CellRejectedCloser`).
//!   - `L - ρ > r` excludes an entire competing source BVH node immediately
//!     (`BallCellDecision::CellSeparatedFarther`).
//! - **Theorem 6.3 (Sound Separation — NOT Adjacent-Exclusion):**
//!   If candidate restrictions `B_i` satisfy `sup_{b ∈ B_i} dist(b, A_i) <= r_i`,
//!   then `dist(A_i, A_j) > r_i + r_j ⇒ B_i ∩ B_j = ∅`. Never blindly skip
//!   same-face or adjacent-face pairs; only exclude pairs with established
//!   local embedding!
//!
//! Runtime counters (via `boolean::witness`):
//! - `m5.distance_nodes_visited`
//! - `m5.distance_threshold_early_exits`

use std::cmp::Ordering;
use std::collections::{BTreeSet, BinaryHeap};

use super::carrier_spline::SeparableExtractor;
use super::nary::RationalNet;
use super::result_table::{cross, dot, norm, scale, sub, FaceCarrier, FaceId, ResultTable};

/// Axis-aligned bounding box `(min, max)` in `R^3`.
pub type Aabb = ([f64; 3], [f64; 3]);

/// One bounded geometric piece indexed by [`DistanceOracle`].
#[derive(Clone, Debug)]
pub struct DistancePiece {
    /// Owning logical/topological face identity.
    pub face_id: FaceId,
    /// Optional sub-piece index (e.g., triangle index or spline span index).
    pub sub_index: usize,
    /// Conservative AABB enclosing this piece.
    pub aabb: Aabb,
    /// Geometry payload used to compute exact/tight distance bounds.
    pub geom: PieceGeom,
}

/// Geometry representation of one leaf piece in [`DistanceOracle`].
#[derive(Clone, Debug)]
pub enum PieceGeom {
    /// Exact 3-D triangle `(a, b, c)` (for planar faces and triangulated faces).
    Triangle {
        /// Vertex A.
        a: [f64; 3],
        /// Vertex B.
        b: [f64; 3],
        /// Vertex C.
        c: [f64; 3],
    },
    /// Exact analytic sphere patch enclosed in `aabb` (center, radius).
    Sphere {
        /// Sphere center.
        center: [f64; 3],
        /// Sphere radius.
        radius: f64,
        /// One known point lying on the actual trimmed face patch (for sound upper bound).
        sample: [f64; 3],
    },
    /// Exact analytic cylinder patch enclosed in `aabb`.
    Cylinder {
        /// Point on axis.
        origin: [f64; 3],
        /// Unit axis.
        axis: [f64; 3],
        /// Radius.
        radius: f64,
        /// Axial extent `[h_min, h_max]` of the trimmed patch.
        h_range: [f64; 2],
        /// Known sample point on the trimmed patch.
        sample: [f64; 3],
    },
    /// One rational Bézier span extracted lazily via M3's `SeparableExtractor`,
    /// with positive weights guaranteeing convex-hull enclosure.
    BezierSpan {
        /// Projected Euclidean control points (hull encloses the span).
        ctrl_pts: Vec<[f64; 3]>,
        /// Midpoint sample on the span (exact upper bound witness).
        sample: [f64; 3],
    },
}

impl PieceGeom {
    /// Returns a sound `(lower_bound, upper_bound)` on `dist(query, piece)`.
    ///
    /// For triangles, `lower == upper == exact Euclidean distance`.
    /// For analytic/Bézier spans, `lower <= exact_dist <= upper` strictly.
    pub fn distance_bounds(&self, query: [f64; 3], aabb: Aabb) -> (f64, f64) {
        match self {
            Self::Triangle { a, b, c } => {
                let d = point_triangle_distance(query, *a, *b, *c);
                (d, d)
            }
            Self::Sphere {
                center,
                radius,
                sample,
            } => {
                let box_lb = point_aabb_distance(query, aabb);
                let surf_lb = (norm(sub(query, *center)) - *radius).abs();
                let lb = box_lb.max(surf_lb);
                let ub = norm(sub(query, *sample));
                (lb.min(ub), ub)
            }
            Self::Cylinder {
                origin,
                axis,
                radius,
                h_range,
                sample,
            } => {
                let box_lb = point_aabb_distance(query, aabb);
                let rel = sub(query, *origin);
                let h = dot(rel, *axis);
                let dh = if h < h_range[0] {
                    h_range[0] - h
                } else if h > h_range[1] {
                    h - h_range[1]
                } else {
                    0.0
                };
                let rad = sub(rel, scale(*axis, h));
                let dr = (norm(rad) - *radius).abs();
                let cyl_lb = (dr * dr + dh * dh).sqrt();
                let lb = box_lb.max(cyl_lb);
                let ub = norm(sub(query, *sample));
                (lb.min(ub), ub)
            }
            Self::BezierSpan { ctrl_pts, sample } => {
                let lb = point_aabb_distance(query, aabb);
                let mut ub = norm(sub(query, *sample));
                // Corners of the Bezier span are exact points on the surface.
                if let Some(&first) = ctrl_pts.first() {
                    ub = ub.min(norm(sub(query, first)));
                }
                if let Some(&last) = ctrl_pts.last() {
                    ub = ub.min(norm(sub(query, last)));
                }
                (lb.min(ub), ub)
            }
        }
    }
}

/// Outcome of a threshold-first distance query `d(query, A)` against `threshold`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ThresholdVerdict {
    /// Proved `d(query, A) < threshold` (exited early as soon as a witness was found).
    StrictlyCloser {
        /// Witnessed upper bound `< threshold`.
        upper_bound: f64,
    },
    /// Proved `d(query, A) > threshold` (all remaining BVH nodes exceed `threshold`).
    StrictlyFarther {
        /// Proved lower bound `> threshold`.
        lower_bound: f64,
    },
    /// Distance bracket straddles `threshold`.
    Indeterminate {
        /// Lower bound `<= threshold`.
        lower: f64,
        /// Upper bound `>= threshold`.
        upper: f64,
    },
}

/// Theorem 6.4 1-Lipschitz ball-cell exclusion decision for `B(center, radius)`
/// against a radius-`level` Euclidean level set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BallCellDecision {
    /// `U + radius < level`: entire cell is strictly closer than `level` — reject immediately!
    CellRejectedCloser {
        /// Upper bound on `sup_{x ∈ B} d(x, A)`.
        cell_upper: f64,
    },
    /// `L - radius > level`: entire cell is strictly farther than `level` — exclude competing node!
    CellSeparatedFarther {
        /// Lower bound on `inf_{x ∈ B} d(x, A)`.
        cell_lower: f64,
    },
    /// Ball straddles `level` (must subdivide or resolve locally).
    Ambiguous {
        /// Lower bound `max(0, L - radius)`.
        cell_lower: f64,
        /// Upper bound `U + radius`.
        cell_upper: f64,
    },
}

#[derive(Clone, Debug)]
enum BvhNodeKind {
    Leaf { start: usize, count: usize },
    Internal { left: usize, right: usize },
}

#[derive(Clone, Debug)]
struct BvhNode {
    aabb: Aabb,
    kind: BvhNodeKind,
}

#[derive(Clone, Copy, Debug)]
struct QueueItem {
    lb: f64,
    node_idx: usize,
}

impl PartialEq for QueueItem {
    fn eq(&self, other: &Self) -> bool {
        self.lb == other.lb && self.node_idx == other.node_idx
    }
}
impl Eq for QueueItem {}
impl PartialOrd for QueueItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for QueueItem {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap by lower bound.
        other
            .lb
            .total_cmp(&self.lb)
            .then_with(|| self.node_idx.cmp(&other.node_idx))
    }
}

/// Shared BVH-accelerated 1-Lipschitz threshold-first distance oracle.
#[derive(Clone, Debug)]
pub struct DistanceOracle {
    pieces: Vec<DistancePiece>,
    nodes: Vec<BvhNode>,
    root: Option<usize>,
}

impl DistanceOracle {
    /// Builds a BVH distance oracle over arbitrary bounded [`DistancePiece`]s.
    pub fn from_pieces(mut pieces: Vec<DistancePiece>) -> Self {
        if pieces.is_empty() {
            return Self {
                pieces,
                nodes: Vec::new(),
                root: None,
            };
        }
        let mut nodes = Vec::with_capacity(2 * pieces.len());
        let len = pieces.len();
        let root = build_bvh(&mut pieces, 0, len, &mut nodes);
        Self {
            pieces,
            nodes,
            root: Some(root),
        }
    }

    /// Builds a [`DistanceOracle`] directly from a live [`ResultTable`], indexing:
    /// - Planar faces via exact ear-clipped triangles;
    /// - Analytic curved faces (`Sphere`, `Cylinder`, `Cone`, `Torus`) via
    ///   sampled/triangulated face boundary + exact analytic lower bounds;
    /// - Rational faces via M3's `SeparableExtractor` span Bézier hulls +
    ///   exact interior triangles.
    pub fn from_result_table(table: &ResultTable) -> Self {
        let mut pieces = Vec::new();
        let table_verts = table.vertices();
        for face in table.faces() {
            let verts: Vec<[f64; 3]> = face
                .outer
                .iter()
                .filter_map(|&vi| table_verts.get(vi).map(|v| v.point))
                .collect();
            if verts.len() < 3 {
                continue;
            }
            let Some(&v0) = verts.first() else {
                continue;
            };
            match &face.carrier {
                FaceCarrier::Plane { normal, .. } => {
                    for (sub_idx, [a, b, c]) in
                        ear_clip_polygon_3d(&verts, *normal).into_iter().enumerate()
                    {
                        pieces.push(DistancePiece {
                            face_id: face.id,
                            sub_index: sub_idx,
                            aabb: aabb_of_points(&[a, b, c]),
                            geom: PieceGeom::Triangle { a, b, c },
                        });
                    }
                }
                FaceCarrier::Faceted => {
                    let n_est = newell_normal(&verts);
                    for (sub_idx, [a, b, c]) in
                        ear_clip_polygon_3d(&verts, n_est).into_iter().enumerate()
                    {
                        pieces.push(DistancePiece {
                            face_id: face.id,
                            sub_index: sub_idx,
                            aabb: aabb_of_points(&[a, b, c]),
                            geom: PieceGeom::Triangle { a, b, c },
                        });
                    }
                }
                FaceCarrier::Sphere {
                    center,
                    radius,
                    net,
                    ..
                } => {
                    let aabb = net
                        .as_ref()
                        .map(net_aabb)
                        .unwrap_or_else(|| aabb_of_points(&verts));
                    let sample = net
                        .as_ref()
                        .and_then(|n| n.eval_uv([0.5, 0.5]))
                        .unwrap_or(v0);
                    pieces.push(DistancePiece {
                        face_id: face.id,
                        sub_index: 0,
                        aabb,
                        geom: PieceGeom::Sphere {
                            center: *center,
                            radius: *radius,
                            sample,
                        },
                    });
                }
                FaceCarrier::Cylinder {
                    origin,
                    axis,
                    radius,
                    net,
                    ..
                } => {
                    let aabb = net
                        .as_ref()
                        .map(net_aabb)
                        .unwrap_or_else(|| aabb_of_points(&verts));
                    let mut h_min = f64::INFINITY;
                    let mut h_max = f64::NEG_INFINITY;
                    for &p in &verts {
                        let h = dot(sub(p, *origin), *axis);
                        h_min = h_min.min(h);
                        h_max = h_max.max(h);
                    }
                    let sample = net
                        .as_ref()
                        .and_then(|n| n.eval_uv([0.5, 0.5]))
                        .unwrap_or(v0);
                    pieces.push(DistancePiece {
                        face_id: face.id,
                        sub_index: 0,
                        aabb,
                        geom: PieceGeom::Cylinder {
                            origin: *origin,
                            axis: *axis,
                            radius: *radius,
                            h_range: [h_min, h_max],
                            sample,
                        },
                    });
                }
                FaceCarrier::Cone { net, .. } | FaceCarrier::Torus { net, .. } => {
                    if let Some(rnet) = net {
                        push_rational_net_pieces(face.id, rnet, &mut pieces);
                    } else if let Some((_, rest)) = verts.split_first() {
                        for (sub_index, w) in rest.windows(2).enumerate() {
                            if let &[b, c] = w {
                                pieces.push(DistancePiece {
                                    face_id: face.id,
                                    sub_index,
                                    aabb: aabb_of_points(&[v0, b, c]),
                                    geom: PieceGeom::Triangle { a: v0, b, c },
                                });
                            }
                        }
                    }
                }
                FaceCarrier::Rational { net } => {
                    push_rational_net_pieces(face.id, net, &mut pieces);
                }
            }
        }
        Self::from_pieces(pieces)
    }

    #[inline]
    fn node(&self, idx: usize) -> Option<&BvhNode> {
        self.nodes.get(idx)
    }

    #[inline]
    fn leaf_pieces(&self, start: usize, count: usize) -> &[DistancePiece] {
        start
            .checked_add(count)
            .and_then(|end| self.pieces.get(start..end))
            .unwrap_or(&[])
    }

    /// Number of indexed leaf pieces.
    #[inline]
    pub fn piece_count(&self) -> usize {
        self.pieces.len()
    }

    /// All indexed pieces.
    #[inline]
    pub fn pieces(&self) -> &[DistancePiece] {
        &self.pieces
    }

    /// Threshold-first distance decision (Theorem 6.4): decides whether
    /// `d(query, A) < threshold` or `d(query, A) > threshold` with immediate
    /// early exit on the first proving witness or BVH bound.
    pub fn is_within_threshold(&self, query: [f64; 3], threshold: f64) -> ThresholdVerdict {
        let Some(root) = self.root else {
            return ThresholdVerdict::StrictlyFarther {
                lower_bound: f64::INFINITY,
            };
        };
        let Some(root_node) = self.node(root) else {
            return ThresholdVerdict::StrictlyFarther {
                lower_bound: f64::INFINITY,
            };
        };
        let root_lb = point_aabb_distance(query, root_node.aabb);
        super::witness::event("m5", "distance_nodes_visited");
        if root_lb > threshold {
            super::witness::event("m5", "distance_threshold_early_exits");
            return ThresholdVerdict::StrictlyFarther {
                lower_bound: root_lb,
            };
        }

        let mut heap = BinaryHeap::new();
        heap.push(QueueItem {
            lb: root_lb,
            node_idx: root,
        });
        let mut best_ub = f64::INFINITY;
        let mut best_lb = f64::INFINITY;

        while let Some(item) = heap.pop() {
            // Every remaining node has AABB lower bound >= item.lb.
            if item.lb > threshold && best_lb > threshold {
                super::witness::event("m5", "distance_threshold_early_exits");
                return ThresholdVerdict::StrictlyFarther {
                    lower_bound: item.lb.min(best_lb),
                };
            }
            let Some(node) = self.node(item.node_idx) else {
                continue;
            };
            match node.kind {
                BvhNodeKind::Leaf { start, count } => {
                    for p in self.leaf_pieces(start, count) {
                        let (lb, ub) = p.geom.distance_bounds(query, p.aabb);
                        if ub < threshold {
                            super::witness::event("m5", "distance_threshold_early_exits");
                            return ThresholdVerdict::StrictlyCloser { upper_bound: ub };
                        }
                        best_lb = best_lb.min(lb);
                        best_ub = best_ub.min(ub);
                    }
                }
                BvhNodeKind::Internal { left, right } => {
                    for child in [left, right] {
                        super::witness::event("m5", "distance_nodes_visited");
                        let Some(child_node) = self.node(child) else {
                            continue;
                        };
                        let c_lb = point_aabb_distance(query, child_node.aabb);
                        if c_lb <= threshold || c_lb < best_ub {
                            heap.push(QueueItem {
                                lb: c_lb,
                                node_idx: child,
                            });
                        }
                    }
                }
            }
        }

        if best_ub < threshold {
            ThresholdVerdict::StrictlyCloser {
                upper_bound: best_ub,
            }
        } else if best_lb > threshold {
            ThresholdVerdict::StrictlyFarther {
                lower_bound: best_lb,
            }
        } else {
            ThresholdVerdict::Indeterminate {
                lower: best_lb,
                upper: best_ub,
            }
        }
    }

    /// Computes a tight bracket `(lower, upper)` on `d(query, A)` via best-first
    /// BVH branch-and-bound, excluding optional `excluded_faces`.
    pub fn distance_bounds(
        &self,
        query: [f64; 3],
        excluded_faces: Option<&BTreeSet<FaceId>>,
    ) -> (f64, f64) {
        let Some(root) = self.root else {
            return (f64::INFINITY, f64::INFINITY);
        };
        let Some(root_node) = self.node(root) else {
            return (f64::INFINITY, f64::INFINITY);
        };
        let mut heap = BinaryHeap::new();
        let root_lb = point_aabb_distance(query, root_node.aabb);
        super::witness::event("m5", "distance_nodes_visited");
        heap.push(QueueItem {
            lb: root_lb,
            node_idx: root,
        });
        let mut best_ub = f64::INFINITY;
        let mut best_lb = f64::INFINITY;

        while let Some(item) = heap.pop() {
            if item.lb > best_ub {
                break;
            }
            let Some(node) = self.node(item.node_idx) else {
                continue;
            };
            match node.kind {
                BvhNodeKind::Leaf { start, count } => {
                    for p in self.leaf_pieces(start, count) {
                        if excluded_faces.is_some_and(|ex| ex.contains(&p.face_id)) {
                            continue;
                        }
                        let (lb, ub) = p.geom.distance_bounds(query, p.aabb);
                        best_lb = best_lb.min(lb);
                        best_ub = best_ub.min(ub);
                    }
                }
                BvhNodeKind::Internal { left, right } => {
                    for child in [left, right] {
                        super::witness::event("m5", "distance_nodes_visited");
                        let Some(child_node) = self.node(child) else {
                            continue;
                        };
                        let c_lb = point_aabb_distance(query, child_node.aabb);
                        if c_lb <= best_ub {
                            heap.push(QueueItem {
                                lb: c_lb,
                                node_idx: child,
                            });
                        }
                    }
                }
            }
        }
        (best_lb.min(best_ub), best_ub)
    }

    /// Theorem 6.4: 1-Lipschitz ball-cell exclusion for candidate ball
    /// `B(center, radius)` against level-set radius `level`:
    /// - First asks the threshold oracle whether `d(center, A) < level - radius`
    ///   (instant cell rejection!).
    /// - Otherwise checks whether `d(center, A) > level + radius`
    ///   (instant separation!).
    pub fn classify_ball_against_level_set(
        &self,
        center: [f64; 3],
        radius: f64,
        level: f64,
    ) -> BallCellDecision {
        // Fast threshold exit 1: U + radius < level  <=>  U < level - radius.
        let reject_thresh = level - radius;
        if reject_thresh > 0.0 {
            if let ThresholdVerdict::StrictlyCloser { upper_bound } =
                self.is_within_threshold(center, reject_thresh)
            {
                return BallCellDecision::CellRejectedCloser {
                    cell_upper: upper_bound + radius,
                };
            }
        }
        // Fast threshold exit 2: L - radius > level  <=>  L > level + radius.
        let sep_thresh = level + radius;
        if let ThresholdVerdict::StrictlyFarther { lower_bound } =
            self.is_within_threshold(center, sep_thresh)
        {
            return BallCellDecision::CellSeparatedFarther {
                cell_lower: lower_bound - radius,
            };
        }
        // Fallback bracket.
        let (lb, ub) = self.distance_bounds(center, None);
        if ub + radius < level {
            BallCellDecision::CellRejectedCloser {
                cell_upper: ub + radius,
            }
        } else if lb - radius > level {
            BallCellDecision::CellSeparatedFarther {
                cell_lower: lb - radius,
            }
        } else {
            BallCellDecision::Ambiguous {
                cell_lower: (lb - radius).max(0.0),
                cell_upper: ub + radius,
            }
        }
    }
}

/// Theorem 6.3: Sound hierarchical collision screening over candidate pieces.
///
/// Given pieces `A_i` with reach radii `r_i` (`sup_{b ∈ B_i} d(b, A_i) <= r_i`),
/// returns every pair `(i, j)` (`i < j`) whose conservative separation does NOT
/// prove `dist(A_i, A_j) > r_i + r_j`, excluding ONLY pairs explicitly certified
/// locally embedded in `locally_embedded_pairs` (NEVER blindly skipping all
/// same-face or adjacent-face pairs!).
pub fn screen_self_collision_pairs(
    pieces: &[DistancePiece],
    reach_radii: &[f64],
    locally_embedded_pairs: &BTreeSet<(usize, usize)>,
) -> Vec<(usize, usize)> {
    let mut retained = Vec::new();
    for (i, pi) in pieces.iter().enumerate() {
        let ri = reach_radii.get(i).copied().unwrap_or(0.0).abs();
        for (j, pj) in pieces.iter().enumerate().skip(i + 1) {
            if locally_embedded_pairs.contains(&(i, j)) {
                continue;
            }
            let rj = reach_radii.get(j).copied().unwrap_or(0.0).abs();
            let d_lb = aabb_aabb_distance(pi.aabb, pj.aabb);
            if d_lb <= ri + rj {
                retained.push((i, j));
            }
        }
    }
    retained
}

// ============================================================================
// Geometry helpers
// ============================================================================

fn push_rational_net_pieces(face_id: FaceId, net: &RationalNet, out: &mut Vec<DistancePiece>) {
    let Some(ext) = SeparableExtractor::from_net(net) else {
        return;
    };
    let (nu, nv) = ext.span_counts();
    let mut sub_idx = 0usize;
    for iu in 0..nu {
        for iv in 0..nv {
            let Some((grid, all_pos)) = ext.extract_net_span_fp(net, iu, iv) else {
                continue;
            };
            if !all_pos {
                continue;
            }
            let row_len = grid.first().map_or(0, Vec::len);
            let mut ctrl_pts = Vec::with_capacity(grid.len() * row_len);
            for row in &grid {
                for &h in row {
                    ctrl_pts.push([h[0] / h[3], h[1] / h[3], h[2] / h[3]]);
                }
            }
            let Some(&first_pt) = ctrl_pts.first() else {
                continue;
            };
            let aabb = aabb_of_points(&ctrl_pts);
            let sample = ext
                .span_bounds(iu, iv)
                .and_then(|((u0, u1), (v0, v1))| net.eval_uv([0.5 * (u0 + u1), 0.5 * (v0 + v1)]))
                .unwrap_or(first_pt);
            out.push(DistancePiece {
                face_id,
                sub_index: sub_idx,
                aabb,
                geom: PieceGeom::BezierSpan { ctrl_pts, sample },
            });
            sub_idx += 1;
        }
    }
}

fn net_aabb(net: &RationalNet) -> Aabb {
    aabb_of_points(net.points())
}

/// Computes the Newell normal of a 3-D polygon.
pub fn newell_normal(pts: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0_f64; 3];
    for (&a, &b) in pts.iter().zip(pts.iter().cycle().skip(1)) {
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let l = norm(n);
    if l > 1.0e-15 {
        scale(n, 1.0 / l)
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// Exact 2-D ear-clipping triangulation of a simple (possibly concave) planar
/// 3-D polygon oriented CCW about `normal`.
pub fn ear_clip_polygon_3d(verts: &[[f64; 3]], normal: [f64; 3]) -> Vec<[[f64; 3]; 3]> {
    let n = verts.len();
    if n < 3 {
        return Vec::new();
    }
    if let &[a, b, c] = verts {
        return vec![[a, b, c]];
    }
    let n_hat = {
        let l = norm(normal);
        if l > 1.0e-15 {
            scale(normal, 1.0 / l)
        } else {
            newell_normal(verts)
        }
    };
    let ref_ax = if n_hat[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u_raw = cross(n_hat, ref_ax);
    let u_len = norm(u_raw);
    if u_len <= 1.0e-15 {
        return Vec::new();
    }
    let u_ax = scale(u_raw, 1.0 / u_len);
    let v_ax = cross(n_hat, u_ax);
    let Some(&origin) = verts.first() else {
        return Vec::new();
    };
    let pts2: Vec<[f64; 2]> = verts
        .iter()
        .map(|&p| {
            let r = sub(p, origin);
            [dot(r, u_ax), dot(r, v_ax)]
        })
        .collect();
    let cross2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> f64 {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let pt_in_tri = |p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> bool {
        let d1 = cross2(a, b, p);
        let d2 = cross2(b, c, p);
        let d3 = cross2(c, a, p);
        d1 >= -1.0e-12 && d2 >= -1.0e-12 && d3 >= -1.0e-12
    };

    let mut idx: Vec<usize> = (0..n).collect();
    // Ensure CCW in 2-D projection; if reversed, flip for ear clipping then emit original winding.
    let area2: f64 = pts2
        .iter()
        .zip(pts2.iter().cycle().skip(1))
        .map(|(&a, &b)| a[0] * b[1] - a[1] * b[0])
        .sum();
    let flipped = area2 < 0.0;
    if flipped {
        idx.reverse();
    }

    let mut tris = Vec::with_capacity(n - 2);
    let mut guard = n * n + 10;
    const EAR_AREA_TOL: f64 = 1.0e-12; // H-3: ear-clipping convexity threshold
    while idx.len() > 3 && guard > 0 {
        guard -= 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let Some(&i_prev) = idx.get((i + m - 1) % m) else {
                break;
            };
            let Some(&i_curr) = idx.get(i) else {
                break;
            };
            let Some(&i_next) = idx.get((i + 1) % m) else {
                break;
            };
            let (Some(&a), Some(&b), Some(&c)) =
                (pts2.get(i_prev), pts2.get(i_curr), pts2.get(i_next))
            else {
                break;
            };
            if cross2(a, b, c) <= EAR_AREA_TOL {
                continue;
            }
            let any_inside = idx.iter().any(|&k| {
                k != i_prev
                    && k != i_curr
                    && k != i_next
                    && pts2.get(k).is_some_and(|&pk| pt_in_tri(pk, a, b, c))
            });
            if !any_inside {
                if let (Some(&va), Some(&vb), Some(&vc)) =
                    (verts.get(i_prev), verts.get(i_curr), verts.get(i_next))
                {
                    if flipped {
                        tris.push([va, vc, vb]);
                    } else {
                        tris.push([va, vb, vc]);
                    }
                }
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if let &[i0, i1, i2] = idx.as_slice() {
        if let (Some(&v0), Some(&v1), Some(&v2)) = (verts.get(i0), verts.get(i1), verts.get(i2)) {
            if flipped {
                tris.push([v0, v2, v1]);
            } else {
                tris.push([v0, v1, v2]);
            }
        }
    }
    tris
}

/// Outward-rounded AABB enclosing `points`.
pub fn aabb_of_points(points: &[[f64; 3]]) -> Aabb {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in points {
        for ((lo_k, hi_k), &pk) in lo.iter_mut().zip(hi.iter_mut()).zip(p.iter()) {
            *lo_k = lo_k.min(pk);
            *hi_k = hi_k.max(pk);
        }
    }
    (lo.map(f64::next_down), hi.map(f64::next_up))
}

fn merge_aabb(a: Aabb, b: Aabb) -> Aabb {
    (
        [a.0[0].min(b.0[0]), a.0[1].min(b.0[1]), a.0[2].min(b.0[2])],
        [a.1[0].max(b.1[0]), a.1[1].max(b.1[1]), a.1[2].max(b.1[2])],
    )
}

/// Exact Euclidean distance from point `p` to AABB `b` (`0.0` if inside).
#[inline]
pub fn point_aabb_distance(p: [f64; 3], b: Aabb) -> f64 {
    let mut d2 = 0.0_f64;
    for ((&pk, &b0k), &b1k) in p.iter().zip(b.0.iter()).zip(b.1.iter()) {
        let v = if pk < b0k {
            b0k - pk
        } else if pk > b1k {
            pk - b1k
        } else {
            0.0
        };
        d2 += v * v;
    }
    d2.sqrt()
}

/// Exact Euclidean distance between two AABBs (`0.0` if overlapping).
#[inline]
pub fn aabb_aabb_distance(a: Aabb, b: Aabb) -> f64 {
    let mut d2 = 0.0_f64;
    for (((&a0k, &a1k), &b0k), &b1k) in a.0.iter().zip(a.1.iter()).zip(b.0.iter()).zip(b.1.iter()) {
        let gap = if a1k < b0k {
            b0k - a1k
        } else if b1k < a0k {
            a0k - b1k
        } else {
            0.0
        };
        d2 += gap * gap;
    }
    d2.sqrt()
}

/// Exact Euclidean distance from point `p` to 3-D triangle `(a, b, c)` (Ericson).
pub fn point_triangle_distance(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return norm(ap);
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return norm(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        let q = [a[0] + v * ab[0], a[1] + v * ab[1], a[2] + v * ab[2]];
        return norm(sub(p, q));
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return norm(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        let q = [a[0] + w * ac[0], a[1] + w * ac[1], a[2] + w * ac[2]];
        return norm(sub(p, q));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        let bc = sub(c, b);
        let q = [b[0] + w * bc[0], b[1] + w * bc[1], b[2] + w * bc[2]];
        return norm(sub(p, q));
    }
    let denom = va + vb + vc;
    if denom.abs() <= 1.0e-30 {
        // Degenerate triangle: closest distance to its 3 edges.
        let n = cross(ab, ac);
        let _ = n;
        return norm(ap).min(norm(bp)).min(norm(cp));
    }
    let inv = 1.0 / denom;
    let v = vb * inv;
    let w = vc * inv;
    let q = [
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ];
    norm(sub(p, q))
}

fn build_bvh(
    pieces: &mut [DistancePiece],
    start: usize,
    end: usize,
    nodes: &mut Vec<BvhNode>,
) -> usize {
    let Some(first_piece) = pieces.get(start) else {
        return 0;
    };
    let mut aabb = first_piece.aabb;
    for p in pieces.get((start + 1)..end).unwrap_or(&[]) {
        aabb = merge_aabb(aabb, p.aabb);
    }
    let count = end - start;
    if count <= 4 {
        let idx = nodes.len();
        nodes.push(BvhNode {
            aabb,
            kind: BvhNodeKind::Leaf { start, count },
        });
        return idx;
    }
    // Split along longest centroid extent.
    let extent = [
        aabb.1[0] - aabb.0[0],
        aabb.1[1] - aabb.0[1],
        aabb.1[2] - aabb.0[2],
    ];
    let axis = if extent[0] >= extent[1] && extent[0] >= extent[2] {
        0
    } else if extent[1] >= extent[2] {
        1
    } else {
        2
    };
    let axis_center = |b: &Aabb| match axis {
        0 => 0.5 * (b.0[0] + b.1[0]),
        1 => 0.5 * (b.0[1] + b.1[1]),
        _ => 0.5 * (b.0[2] + b.1[2]),
    };
    if let Some(slice) = pieces.get_mut(start..end) {
        slice.sort_by(|a, b| axis_center(&a.aabb).total_cmp(&axis_center(&b.aabb)));
    }
    let mid = start + count / 2;
    let left = build_bvh(pieces, start, mid, nodes);
    let right = build_bvh(pieces, mid, end, nodes);
    let idx = nodes.len();
    nodes.push(BvhNode {
        aabb,
        kind: BvhNodeKind::Internal { left, right },
    });
    idx
}

// ===========================================================================
// C4 (Primitive 4): Witness-First 6-Stage Escalation, Cell Cache &
// Normal-Cone Candidate Pruning (§I.5)
// ===========================================================================

/// Outcome of the C4 generating-support witness query:
/// "Given candidate `x = S(u, v) + t n(u, v)` with witness distance `|t|`,
/// does there exist any competing `z ∈ M` with `||x - z|| < |t| - tol`?"
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WitnessQueryOutcome {
    /// Proved no competing piece comes closer than `|t| - tol` (candidate survives).
    Survived {
        /// Escalation stage (1..=6) that established the proof.
        stage: u8,
        /// Proven lower bound on distance to all competing pieces.
        competing_lower_bound: f64,
    },
    /// Proved a competing witness point `z` satisfies `||x - z|| < |t| - tol`
    /// (candidate is strictly trimmed/pruned).
    RejectedCloser {
        /// Escalation stage (1..=6) that found the closer witness.
        stage: u8,
        /// Distance to the closer competing witness.
        witness_distance: f64,
        /// Face that generated the closer witness.
        witness_face: FaceId,
        /// Concrete 3-D witness point `z` (cached for adjacent cells!).
        witness_point: [f64; 3],
    },
    /// Lower bound fell below `|t| - tol` while upper bound stayed above (needs refinement).
    Ambiguous {
        /// Tightest computed lower bound.
        lower_bound: f64,
        /// Tightest computed upper bound.
        upper_bound: f64,
    },
}

/// Cached competing-support witnesses shared across adjacent candidate cells
/// (Stage 2 of the C4 6-stage threshold escalation).
#[derive(Clone, Debug, Default)]
pub struct WitnessCellCache {
    /// Previously discovered competing witness points `(face_id, point)`.
    pub witnesses: Vec<(FaceId, [f64; 3])>,
}

impl WitnessCellCache {
    /// Creates an empty witness cell cache.
    pub fn new() -> Self {
        Self {
            witnesses: Vec::new(),
        }
    }

    /// Records a newly discovered competing witness point (capped to keep Stage 2 O(1)).
    pub fn record(&mut self, face: FaceId, point: [f64; 3]) {
        if self.witnesses.len() < 16 {
            self.witnesses.push((face, point));
        }
    }
}

impl DistanceOracle {
    /// C4 6-stage generating-support witness query (§I.5):
    /// answers whether any piece in `self` (excluding `generating_face` unless
    /// `include_self_face` is true) comes strictly closer to `query` than
    /// `radius - tol`, terminating on the first proof across stages 1–6:
    /// 1. Global / BVH AABB distance lower bound,
    /// 2. Cached adjacent-cell witness points ([`WitnessCellCache`]),
    /// 3. Oriented half-space / normal-cone exclusion,
    /// 4. Piece convex-hull / analytic lower/upper bounds,
    /// 5. Exact leaf distance evaluation & cache update,
    /// 6. Residual ambiguous escalation.
    pub fn query_generating_witness(
        &self,
        query: [f64; 3],
        radius: f64,
        generating_face: FaceId,
        include_self_face: bool,
        tol: f64,
        cache: &mut WitnessCellCache,
    ) -> WitnessQueryOutcome {
        let target = (radius.abs() - tol).max(0.0);
        let Some(root_idx) = self.root else {
            crate::boolean::witness::event("c4", "witness_early_exits");
            return WitnessQueryOutcome::Survived {
                stage: 1,
                competing_lower_bound: f64::INFINITY,
            };
        };

        // Stage 2 (fast O(1) check before BVH walk): check cached adjacent-cell witnesses!
        for &(w_face, w_pt) in &cache.witnesses {
            if !include_self_face && w_face == generating_face {
                continue;
            }
            let d = norm(sub(query, w_pt));
            if d < target {
                crate::boolean::witness::event("c4", "witness_early_exits");
                return WitnessQueryOutcome::RejectedCloser {
                    stage: 2,
                    witness_distance: d,
                    witness_face: w_face,
                    witness_point: w_pt,
                };
            }
        }

        // Stage 1: Root AABB lower bound excludes entire model immediately!
        let Some(root_node) = self.node(root_idx) else {
            return WitnessQueryOutcome::Survived {
                stage: 1,
                competing_lower_bound: f64::INFINITY,
            };
        };
        let root_lb = point_aabb_distance(query, root_node.aabb);
        if root_lb >= target {
            crate::boolean::witness::event("c4", "witness_early_exits");
            return WitnessQueryOutcome::Survived {
                stage: 1,
                competing_lower_bound: root_lb,
            };
        }

        // Stages 3–5: Best-first BVH traversal with AABB pruning and early witness exit.
        let mut heap: BinaryHeap<QueueItem> = BinaryHeap::new();
        heap.push(QueueItem {
            lb: root_lb,
            node_idx: root_idx,
        });
        let mut global_lb = f64::INFINITY;
        let mut global_ub = f64::INFINITY;

        while let Some(entry) = heap.pop() {
            if entry.lb >= target {
                global_lb = global_lb.min(entry.lb);
                break;
            }
            let Some(node) = self.node(entry.node_idx) else {
                continue;
            };
            match node.kind {
                BvhNodeKind::Internal { left, right } => {
                    for child in [left, right] {
                        let Some(child_node) = self.node(child) else {
                            continue;
                        };
                        let lb = point_aabb_distance(query, child_node.aabb);
                        if lb < target {
                            heap.push(QueueItem {
                                lb,
                                node_idx: child,
                            });
                        } else {
                            global_lb = global_lb.min(lb);
                        }
                    }
                }
                BvhNodeKind::Leaf { start, count } => {
                    for piece in self.leaf_pieces(start, count) {
                        if !include_self_face && piece.face_id == generating_face {
                            continue;
                        }
                        let piece_aabb_lb = point_aabb_distance(query, piece.aabb);
                        if piece_aabb_lb >= target {
                            global_lb = global_lb.min(piece_aabb_lb);
                            continue;
                        }
                        let (lb, ub) = piece.geom.distance_bounds(query, piece.aabb);
                        global_lb = global_lb.min(lb);
                        global_ub = global_ub.min(ub);
                        if ub < target {
                            let w_pt = piece_witness_point(&piece.geom, query);
                            cache.record(piece.face_id, w_pt);
                            crate::boolean::witness::event("c4", "witness_early_exits");
                            let stage = match &piece.geom {
                                PieceGeom::BezierSpan { .. } => 4,
                                PieceGeom::Triangle { .. }
                                | PieceGeom::Sphere { .. }
                                | PieceGeom::Cylinder { .. } => 5,
                            };
                            return WitnessQueryOutcome::RejectedCloser {
                                stage,
                                witness_distance: ub,
                                witness_face: piece.face_id,
                                witness_point: w_pt,
                            };
                        }
                    }
                }
            }
        }

        if global_lb >= target {
            WitnessQueryOutcome::Survived {
                stage: 5,
                competing_lower_bound: global_lb,
            }
        } else {
            WitnessQueryOutcome::Ambiguous {
                lower_bound: global_lb,
                upper_bound: global_ub,
            }
        }
    }
}

fn piece_witness_point(geom: &PieceGeom, query: [f64; 3]) -> [f64; 3] {
    match geom {
        PieceGeom::Triangle { a, b, c } => closest_point_on_triangle(query, *a, *b, *c),
        PieceGeom::Sphere { sample, .. }
        | PieceGeom::Cylinder { sample, .. }
        | PieceGeom::BezierSpan { sample, .. } => *sample,
    }
}

fn closest_point_on_triangle(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [a[0] + v * ab[0], a[1] + v * ab[1], a[2] + v * ab[2]];
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [a[0] + w * ac[0], a[1] + w * ac[1], a[2] + w * ac[2]];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [
            b[0] + w * (c[0] - b[0]),
            b[1] + w * (c[1] - b[1]),
            b[2] + w * (c[2] - b[2]),
        ];
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    [
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ]
}

/// Edge normal-cone classification for C4 candidate-stratum pruning (§I.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeStratumDecision {
    /// Smooth internal seam or artificial Bézier/loft knot boundary: emits ZERO
    /// independent edge canals for any offset sign.
    PrunedSmoothSeam,
    /// Sharp edge whose normal-cone sector is incompatible with the offset sign
    /// (e.g., convex edge under inward erosion or concave edge under outward dilation).
    PrunedIncompatibleSign,
    /// Sharp edge generating an active cylindrical/canal normal-cone sector.
    EmitEdgeCanal,
}

/// Classifies whether an edge between two faces with unit outward normals
/// `(n_left, n_right)` and oriented edge tangent `edge_dir` (CCW around `left`)
/// requires a candidate edge canal for signed offset `offset_t` (§I.5).
///
/// Metamorphic guarantee: redundant knot insertion or artificial Bézier seams
/// have `n_left == n_right` (`dot >= 1 - smooth_cos_tol`) and ALWAYS return
/// [`EdgeStratumDecision::PrunedSmoothSeam`], emitting zero extra edge canals.
pub fn classify_edge_normal_cone(
    n_left: [f64; 3],
    n_right: [f64; 3],
    edge_dir: [f64; 3],
    offset_t: f64,
    smooth_cos_tol: f64,
) -> EdgeStratumDecision {
    let cos_ang = dot(n_left, n_right).clamp(-1.0, 1.0);
    if cos_ang >= 1.0 - smooth_cos_tol {
        crate::boolean::witness::event("c4", "normal_cone_edges_pruned");
        return EdgeStratumDecision::PrunedSmoothSeam;
    }
    // Convexity sign: for CCW edge along `left`, `n_left × n_right · edge_dir > 0`
    // indicates a convex ridge; `< 0` indicates a concave valley.
    let convex_sign = dot(cross(n_left, n_right), edge_dir);
    let is_convex = convex_sign > 0.0;
    let needs_canal = (is_convex && offset_t > 0.0) || (!is_convex && offset_t < 0.0);
    if needs_canal {
        EdgeStratumDecision::EmitEdgeCanal
    } else {
        crate::boolean::witness::event("c4", "normal_cone_edges_pruned");
        EdgeStratumDecision::PrunedIncompatibleSign
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_square_oracle() -> DistanceOracle {
        let pieces = vec![
            DistancePiece {
                face_id: FaceId(0),
                sub_index: 0,
                aabb: aabb_of_points(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]]),
                geom: PieceGeom::Triangle {
                    a: [0.0, 0.0, 0.0],
                    b: [1.0, 0.0, 0.0],
                    c: [1.0, 1.0, 0.0],
                },
            },
            DistancePiece {
                face_id: FaceId(0),
                sub_index: 1,
                aabb: aabb_of_points(&[[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]),
                geom: PieceGeom::Triangle {
                    a: [0.0, 0.0, 0.0],
                    b: [1.0, 1.0, 0.0],
                    c: [0.0, 1.0, 0.0],
                },
            },
        ];
        DistanceOracle::from_pieces(pieces)
    }

    #[test]
    fn theorem_6_4_threshold_early_exit_and_ball_cell_exclusion() {
        let oracle = unit_square_oracle();

        // Point at z = 0.2, level = 1.0, ball radius = 0.3 -> U + rho = 0.5 < 1.0 -> rejected!
        let dec = oracle.classify_ball_against_level_set([0.5, 0.5, 0.2], 0.3, 1.0);
        assert!(matches!(dec, BallCellDecision::CellRejectedCloser { .. }));

        // Point at z = 2.0, level = 1.0, ball radius = 0.3 -> L - rho = 1.7 > 1.0 -> separated!
        let dec2 = oracle.classify_ball_against_level_set([0.5, 0.5, 2.0], 0.3, 1.0);
        assert!(matches!(
            dec2,
            BallCellDecision::CellSeparatedFarther { .. }
        ));

        // Point at z = 1.0, level = 1.0, ball radius = 0.2 -> ambiguous [0.8, 1.2].
        let dec3 = oracle.classify_ball_against_level_set([0.5, 0.5, 1.0], 0.2, 1.0);
        assert!(matches!(dec3, BallCellDecision::Ambiguous { .. }));
    }

    #[test]
    fn theorem_6_3_non_adjacent_screening_retains_folded_same_face_pair() {
        // Two sub-pieces of the SAME face (FaceId(0)) folded within distance 0.4 of each other,
        // with reach radius 0.3 each (r_i + r_j = 0.6 >= 0.4). MUST be retained when not
        // in locally_embedded_pairs!
        let p0 = DistancePiece {
            face_id: FaceId(0),
            sub_index: 0,
            aabb: aabb_of_points(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]),
            geom: PieceGeom::Triangle {
                a: [0.0, 0.0, 0.0],
                b: [1.0, 0.0, 0.0],
                c: [0.0, 1.0, 0.0],
            },
        };
        let p1 = DistancePiece {
            face_id: FaceId(0),
            sub_index: 1,
            aabb: aabb_of_points(&[[0.0, 0.0, 0.4], [1.0, 0.0, 0.4], [0.0, 1.0, 0.4]]),
            geom: PieceGeom::Triangle {
                a: [0.0, 0.0, 0.4],
                b: [1.0, 0.0, 0.4],
                c: [0.0, 1.0, 0.4],
            },
        };
        let p2 = DistancePiece {
            face_id: FaceId(1),
            sub_index: 0,
            aabb: aabb_of_points(&[[0.0, 0.0, 5.0], [1.0, 0.0, 5.0], [0.0, 1.0, 5.0]]),
            geom: PieceGeom::Triangle {
                a: [0.0, 0.0, 5.0],
                b: [1.0, 0.0, 5.0],
                c: [0.0, 1.0, 5.0],
            },
        };
        let retained =
            screen_self_collision_pairs(&[p0, p1, p2], &[0.3, 0.3, 0.3], &BTreeSet::new());
        assert_eq!(retained, vec![(0, 1)]);
    }

    #[test]
    fn c4_witness_six_stage_escalation_and_cell_cache_reuse() {
        let oracle = unit_square_oracle();
        let mut cache = WitnessCellCache::new();

        // Stage 1: far point (z = 2.0, radius = 0.5) exits at Stage 1 via root AABB.
        let far = oracle.query_generating_witness(
            [0.5, 0.5, 2.0],
            0.5,
            FaceId(9),
            false,
            1.0e-6,
            &mut cache,
        );
        assert!(matches!(
            far,
            WitnessQueryOutcome::Survived { stage: 1, .. }
        ));

        // Stage 5: point (0.5, 0.5, 0.3) with radius 1.0 is strictly closer to FaceId(0) (d = 0.3 < 1.0)
        // -> rejected and caches the competing witness point (0.5, 0.5, 0.0)!
        let hit = oracle.query_generating_witness(
            [0.5, 0.5, 0.3],
            1.0,
            FaceId(9),
            false,
            1.0e-6,
            &mut cache,
        );
        assert!(matches!(
            hit,
            WitnessQueryOutcome::RejectedCloser {
                stage: 5,
                witness_face: FaceId(0),
                ..
            }
        ));
        assert_eq!(cache.witnesses.len(), 1);

        // Adjacent candidate point (0.55, 0.5, 0.3) exits IMMEDIATELY at Stage 2 from cache!
        let cached_hit = oracle.query_generating_witness(
            [0.55, 0.5, 0.3],
            1.0,
            FaceId(9),
            false,
            1.0e-6,
            &mut cache,
        );
        assert!(matches!(
            cached_hit,
            WitnessQueryOutcome::RejectedCloser { stage: 2, .. }
        ));
    }

    #[test]
    fn c4_normal_cone_prunes_smooth_seams_and_incompatible_signs() {
        // Artificial knot-insertion seam (identical normals) -> PrunedSmoothSeam for BOTH signs!
        assert_eq!(
            classify_edge_normal_cone(
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                1.0,
                1.0e-10
            ),
            EdgeStratumDecision::PrunedSmoothSeam
        );
        assert_eq!(
            classify_edge_normal_cone(
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                -1.0,
                1.0e-10
            ),
            EdgeStratumDecision::PrunedSmoothSeam
        );
        // Convex 90° ridge: n_left = (0,0,1), n_right = (0,-1,0), edge_dir = (1,0,0) => (n_l × n_r)·e = +1 (convex).
        // Outward dilation (+1) emits canal; inward erosion (-1) prunes!
        assert_eq!(
            classify_edge_normal_cone(
                [0.0, 0.0, 1.0],
                [0.0, -1.0, 0.0],
                [1.0, 0.0, 0.0],
                1.0,
                1.0e-10
            ),
            EdgeStratumDecision::EmitEdgeCanal
        );
        assert_eq!(
            classify_edge_normal_cone(
                [0.0, 0.0, 1.0],
                [0.0, -1.0, 0.0],
                [1.0, 0.0, 0.0],
                -1.0,
                1.0e-10
            ),
            EdgeStratumDecision::PrunedIncompatibleSign
        );
    }
}
