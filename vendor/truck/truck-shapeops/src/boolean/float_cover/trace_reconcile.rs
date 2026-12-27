//! Seed identity unioning, endpoint snapping, retracing guards, and `trace_face_arcs`.

use super::*;

/// The G-3C conformity counters of one float-cover run.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::boolean) struct SeedConformity {
    pub(super) corners: usize,
    pub(super) corner_eta_max: f64,
    pub(super) snapped: usize,
    pub(super) duv_max: f64,
    pub(super) non_axis: usize,
    pub(super) snap_refused: usize,
    pub(super) slits_dropped: usize,
    pub(super) rebuild_rejected: usize,
    pub(in crate::boolean) residual_checked: usize,
    pub(in crate::boolean) residual_unverified: usize,
    pub(in crate::boolean) unverified_endpoints: usize,
    pub(in crate::boolean) residual_differing: usize,
    pub(in crate::boolean) residual_owned_better: usize,
    pub(in crate::boolean) residual_arc_better: usize,
    pub(in crate::boolean) residual_equal: usize,
}

impl SeedConformity {
    pub(super) fn merge(&mut self, other: &Self) {
        self.corners += other.corners;
        self.corner_eta_max = self.corner_eta_max.max(other.corner_eta_max);
        self.snapped += other.snapped;
        self.duv_max = self.duv_max.max(other.duv_max);
        self.non_axis += other.non_axis;
        self.snap_refused += other.snap_refused;
        self.slits_dropped += other.slits_dropped;
        self.rebuild_rejected += other.rebuild_rejected;
        self.residual_checked += other.residual_checked;
        self.residual_unverified += other.residual_unverified;
        self.unverified_endpoints += other.unverified_endpoints;
        self.residual_differing += other.residual_differing;
        self.residual_owned_better += other.residual_owned_better;
        self.residual_arc_better += other.residual_arc_better;
        self.residual_equal += other.residual_equal;
    }
}

/// A UV chord can cross several subdivisions of one boundary side. Require
/// coverage along the chord so endpoints on separate sides cannot hide an
/// interior crossing.
fn covered_by_uv_edges(a: [f64; 2], b: [f64; 2], edges: &[([f64; 2], [f64; 2])]) -> bool {
    const GAP: f64 = 1.0e-6;
    if edges
        .iter()
        .any(|&(c, d)| point_segment_gap_uv(a, c, d) <= GAP && point_segment_gap_uv(b, c, d) <= GAP)
    {
        return true;
    }
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length = dx.hypot(dy);
    if length <= GAP {
        return false;
    }
    let [ux, uy] = [dx / length, dy / length];
    let project = |p: [f64; 2]| {
        let [x, y] = [p[0] - a[0], p[1] - a[1]];
        ((x * uy - y * ux).abs() <= GAP).then_some(x * ux + y * uy)
    };
    let mut intervals: Vec<_> = edges
        .iter()
        .filter_map(|&(c, d)| {
            let (c, d) = (project(c)?, project(d)?);
            Some((c.min(d), c.max(d)))
        })
        .collect();
    intervals.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut covered = 0.0_f64;
    for (lo, hi) in intervals {
        if lo > covered + GAP {
            break;
        }
        covered = covered.max(hi);
        if covered >= length - GAP {
            return true;
        }
    }
    false
}

#[cfg(test)]
#[test]
fn the_inward_normal_points_into_every_segment_of_a_non_convex_loop() {
    // A U-shaped loop: the centroid sits in the notch, outside the face,
    // so a step toward it points out across the notch's inner sides.
    let u = [
        [0.0, 0.0],
        [3.0, 0.0],
        [3.0, 3.0],
        [2.0, 3.0],
        [2.0, 0.5],
        [1.0, 0.5],
        [1.0, 3.0],
        [0.0, 3.0],
    ];
    let inside = |q: [f64; 2], ring: &[[f64; 2]]| {
        let mut odd = false;
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            if (a[1] > q[1]) != (b[1] > q[1])
                && q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
            {
                odd = !odd;
            }
        }
        odd
    };
    let mut reversed = u.to_vec();
    reversed.reverse();
    for ring in [u.to_vec(), reversed] {
        let n = ring.len();
        let centre = ring.iter().fold([0.0, 0.0], |s, p| {
            [s[0] + p[0] / n as f64, s[1] + p[1] / n as f64]
        });
        assert!(!inside(centre, &ring), "the centroid is in the notch");
        for k in 0..n {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let inward = left_or_right_normal(
                loop_uv_ccw(&ring),
                (b[0] - a[0]) / length,
                (b[1] - a[1]) / length,
            );
            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            let probe = [mid[0] + 1.0e-3 * inward[0], mid[1] + 1.0e-3 * inward[1]];
            assert!(inside(probe, &ring), "segment {k} steps out of the face");
        }
    }
}

#[cfg(test)]
#[test]
fn uv_edge_cover_distinguishes_subdivisions_from_an_interior_chord() {
    let edges = [
        ([0.0, 0.0], [0.4, 0.0]),
        ([0.4, 0.0], [1.0, 0.0]),
        ([1.0, 0.0], [1.0, 1.0]),
    ];
    assert!(covered_by_uv_edges([0.1, 0.0], [0.9, 0.0], &edges));
    assert!(!covered_by_uv_edges([0.1, 0.0], [1.0, 0.5], &edges));
    assert!(!covered_by_uv_edges([0.1, 0.0], [0.9, 0.0], &edges[1..]));
}

/// Whether joining the identity groups of `root_a` and `root_b` keeps every
/// identity at one place per face: a merged identity is one vertex, so on a
/// face both groups touch, their parameter positions must agree. Refusing a
/// join that would put one identity at two places on one face stops a chain
/// of individually-close merges from collapsing a feature (a sliver face
/// narrower than tau_in) in identity while the face's arrangement still
/// carries it.
fn collect_group_records(
    seeds: &[super::float_trace::EdgeFaceSeed],
    indices: &[usize],
    root: usize,
    positions: &mut Vec<((usize, u32), [f64; 2], [f64; 3], (usize, usize, usize))>,
    partner: &mut Vec<(usize, (usize, u32), [f64; 3])>,
) {
    for &index in indices {
        let s = &seeds[index];
        let edge_key = (s.id.edge_leaf, s.id.edge_lo, s.id.edge_hi);
        for &(face, uv) in &s.uv_incident {
            positions.push((face, uv, s.model, edge_key));
            partner.push((root, face, s.model));
        }
        // The crossed (partner) face too: a class realized there at two
        // places is the K2 violation (proposition Â§9 R1: a merge must be
        // realizable at one place on every face the class appears on).
        partner.push((root, (s.id.other_leaf, s.id.other_face), s.model));
    }
}

fn seed_groups_agree_members(
    seeds: &[super::float_trace::EdgeFaceSeed],
    members_a: &[usize],
    members_b: &[usize],
    root_a: usize,
    root_b: usize,
    agree_trace: bool,
) -> bool {
    let mut positions_a: Vec<((usize, u32), [f64; 2], [f64; 3], (usize, usize, usize))> =
        Vec::new();
    let mut positions_b: Vec<((usize, u32), [f64; 2], [f64; 3], (usize, usize, usize))> =
        Vec::new();
    let mut partner_a_b: Vec<(usize, (usize, u32), [f64; 3])> = Vec::new();
    collect_group_records(seeds, members_a, root_a, &mut positions_a, &mut partner_a_b);
    collect_group_records(seeds, members_b, root_b, &mut positions_b, &mut partner_a_b);
    // Realization bound on the crossed face (proposition Â§9 R1, graded
    // policy): the two groups' members on a shared crossed face are points of
    // that face; joining them is accepted only if they lie within
    // PARTNER_REALIZATION_BOUND of each other (Snapped). Measured: corner_fl
    // m009's wrong merges are >= 15 um apart, drivetrain m001's required
    // near-touch is 1.3 um. A chosen bound, not a derived one.
    for (root_x, face_x, model_x) in &partner_a_b {
        for (root_y, face_y, model_y) in &partner_a_b {
            if root_x == root_y || face_x != face_y || *root_x != root_a {
                continue;
            }
            let gap = ((model_x[0] - model_y[0]).powi(2)
                + (model_x[1] - model_y[1]).powi(2)
                + (model_x[2] - model_y[2]).powi(2))
            .sqrt();
            let partner_bound =
                super::incidence::InputUncertainty::from_tau_in(PARTNER_REALIZATION_BOUND)
                    .capped_by_feature(PARTNER_REALIZATION_BOUND, 1.0e-2) // H-3: bounded partner fraction
                    .max(
                        super::incidence::ArithmeticBound::of_coords(&[*model_x, *model_y])
                            .as_f64(),
                    );
            if gap > partner_bound {
                if agree_trace {
                    eprintln!(
                        "BOUND refused a={:?} b={:?} face={face_x:?} gap={gap:e}",
                        seeds[root_a].id, seeds[root_b].id
                    );
                }
                return false;
            }
        }
    }
    const AGREE_UV_TOL: f64 = 1.0e-6; // H-3: parameter agreement band
    const SAME_EDGE_AGREE_MM: f64 = 1.0e-3; // H-3: same-edge seam bound
    let agree = positions_a.iter().all(|&(face_a, uv_a, model_a, edge_a)| {
        positions_b.iter().all(|&(face_b, uv_b, model_b, edge_b)| {
            if face_a != face_b {
                return true;
            }
            if (uv_a[0] - uv_b[0]).abs() <= AGREE_UV_TOL
                && (uv_a[1] - uv_b[1]).abs() <= AGREE_UV_TOL
            {
                return true;
            }
            // Same authored edge crossing two adjacent faces of the other leaf
            // within 1 um in 3D (e.g. a curved-cap seam gap of 0.2 um on a short
            // edge where duv > AGREE_UV_TOL): one crossing point, well below
            // PARTNER_REALIZATION_BOUND (10 um).
            if edge_a == edge_b {
                let d2 = (model_a[0] - model_b[0]).powi(2)
                    + (model_a[1] - model_b[1]).powi(2)
                    + (model_a[2] - model_b[2]).powi(2);
                let same_edge_bound =
                    super::incidence::InputUncertainty::from_tau_in(SAME_EDGE_AGREE_MM) // H-3: same-edge seam bound
                        .capped_by_feature(SAME_EDGE_AGREE_MM, SAME_EDGE_AGREE_MM) // H-3: feature-scaled cap
                        .max(
                            super::incidence::ArithmeticBound::of_coords(&[model_a, model_b])
                                .as_f64(),
                        );
                return d2 <= same_edge_bound * same_edge_bound;
            }
            false
        })
    });
    if !agree && agree_trace {
        // Model distance between the two groups' members on the face where
        // they disagree, and whether the incident-only rule refused too.
        let mut worst = 0.0f64;
        let mut incident_disagree = false;
        for &ia in members_a {
            let a = &seeds[ia];
            for &ib in members_b {
                let b = &seeds[ib];
                let d = ((a.model[0] - b.model[0]).powi(2)
                    + (a.model[1] - b.model[1]).powi(2)
                    + (a.model[2] - b.model[2]).powi(2))
                .sqrt();
                worst = worst.max(d);
                if !incident_disagree {
                    for (fa, ua) in &a.uv_incident {
                        for (fb, ub) in &b.uv_incident {
                            if fa == fb
                                && ((ua[0] - ub[0]).abs() > AGREE_UV_TOL
                                    || (ua[1] - ub[1]).abs() > AGREE_UV_TOL)
                            {
                                incident_disagree = true;
                            }
                        }
                    }
                }
            }
        }
        eprintln!(
            "AGREE refused a={:?} b={:?} model_gap_max={worst:e} incident_rule_also={incident_disagree}",
            seeds[root_a].id, seeds[root_b].id
        );
    }
    agree
}

#[cfg(test)]
pub(super) fn seed_groups_agree(
    parent: &mut [usize],
    seeds: &[super::float_trace::EdgeFaceSeed],
    root_a: usize,
    root_b: usize,
) -> bool {
    let mut members_a = Vec::new();
    let mut members_b = Vec::new();
    for index in 0..seeds.len() {
        let root = find_seed_root(parent, index);
        if root == root_a {
            members_a.push(index);
        } else if root == root_b {
            members_b.push(index);
        }
    }
    seed_groups_agree_members(
        seeds,
        &members_a,
        &members_b,
        root_a,
        root_b,
        crate::boolean::diag::on("LOOK_AGREE_TRACE"),
    )
}

/// The largest model distance (mm) between two realizations of one snapped
/// class on a shared crossed face (proposition Â§9 R1). A graded policy bound
/// (Snapped), chosen between the measured required merge (1.3e-3 mm,
/// drivetrain m001) and the measured wrong ones (>= 1.5e-2 mm, corner_fl m009).
pub(super) const PARTNER_REALIZATION_BOUND: f64 = 1.0e-2;

// "Same point" across leaves is the identity band
// (`incidence::same_point`), scale-relative like the table's, so the
// cover and the table answer the question with one measure.

pub(super) fn find_seed_root(parent: &mut [usize], mut index: usize) -> usize {
    while parent.get(index).copied().unwrap_or(index) != index {
        let grand = parent.get(parent[index]).copied().unwrap_or(index);
        if let Some(slot) = parent.get_mut(index) {
            *slot = grand;
        }
        index = grand;
    }
    index
}

/// Unifies edgeâ€“edge corners (S2) and assigns one shared identity per point of
/// `Z` on the 1-skeleton.
///
/// Two seeds are an edgeâ€“edge corner only when their leaves differ and their
/// other faces are mutually incident to the partner seed's edge. Identity is a
/// product-space incidence test plus the recorded `tau_in` snap, never a
/// model-space proximity merge. The representative is the smaller `SeedId::key`.
#[allow(clippy::type_complexity)]
pub(super) fn seed_identities(
    seeds: &[super::float_trace::EdgeFaceSeed],
    tau_in: f64,
    stats: &mut SeedConformity,
) -> (
    BTreeMap<super::float_trace::SeedId, u64>,
    BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    BTreeMap<super::float_trace::SeedId, usize>,
    BTreeMap<usize, Vec<usize>>,
) {
    seed_identities_with(seeds, tau_in, stats, None, &[])
}

/// The model gap (mm) of a seed's point from a straight authored edge
/// `(leaf, lo, hi)`: the distance to the segment between its two vertices.
/// `None` when the edge is not a `Line` carrier on some face of its leaf
/// (a curved edge is not its chord, so no test is made).
/// An authored edge's exact side: the surface of the lowest-index face of
/// its leaf that carries it, its encloser, and the uv of the edge's `lo` and
/// `hi` vertices on that face.
pub(super) struct EdgeSide {
    surface: SharedSurface,
    encloser: super::enclosure::FaceEncloser,
    lo_uv: [f64; 2],
    hi_uv: [f64; 2],
}

pub(super) fn edge_side(leaves: &[LeafSolid], edge: (usize, usize, usize)) -> Option<EdgeSide> {
    let (leaf_index, lo, hi) = edge;
    let leaf = leaves.get(leaf_index)?;
    for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
        let loop_ = face.loop_();
        let n = loop_.len();
        for i in 0..n {
            let (x, y) = (loop_[i], loop_[(i + 1) % n]);
            if !((x == lo && y == hi) || (x == hi && y == lo)) {
                continue;
            }
            let reference = FaceRef::new(leaf_index, face_index as u32);
            let uvs = authored_loop_uv(leaf, reference)?;
            let surface = face_surface(leaf, reference).ok()?.surface;
            let encloser = super::enclosure::FaceEncloser::new(surface.nurbs())?;
            let (lo_uv, hi_uv) = if x == lo {
                (*uvs.get(i)?, *uvs.get((i + 1) % n)?)
            } else {
                (*uvs.get((i + 1) % n)?, *uvs.get(i)?)
            };
            return Some(EdgeSide {
                surface,
                encloser,
                lo_uv,
                hi_uv,
            });
        }
    }
    None
}

/// Whether two seeds on different edges are one point by the edges
/// themselves: the certified edge-edge predicate finds a transverse
/// crossing X of the two exact edges near the seeds, and both seeds lie
/// within `band` of X. Two independently solved roots of one crossing agree
/// only to the solver's accuracy, far coarser than exact coincidence; the
/// crossing of the exact edges is the reason that identifies them. Nearly
/// parallel (or overlapping) edges give no crossing reason: `false`.
pub(super) fn seeds_at_one_edge_crossing(
    sides: &mut BTreeMap<(usize, usize, usize), Option<EdgeSide>>,
    leaves: &[LeafSolid],
    edges: [(usize, usize, usize); 2],
    seeds: [[f64; 3]; 2],
    band: f64,
) -> bool {
    use super::enclosure::{curves_meet, Decision, SideCurve};
    for edge in edges {
        sides.entry(edge).or_insert_with(|| edge_side(leaves, edge));
    }
    let (Some(Some(a)), Some(Some(b))) = (sides.get(&edges[0]), sides.get(&edges[1])) else {
        return false;
    };
    let mid = [
        0.5 * (seeds[0][0] + seeds[1][0]),
        0.5 * (seeds[0][1] + seeds[1][1]),
        0.5 * (seeds[0][2] + seeds[1][2]),
    ];
    // a window of each edge around the parameter nearest the seeds
    let window = |side: &EdgeSide| -> ([f64; 2], [f64; 2], [f64; 3]) {
        let uv = |t: f64| {
            [
                side.lo_uv[0] + t * (side.hi_uv[0] - side.lo_uv[0]),
                side.lo_uv[1] + t * (side.hi_uv[1] - side.lo_uv[1]),
            ]
        };
        let eval = |t: f64| {
            let q = uv(t);
            let p = side.surface.subs(q[0], q[1]);
            [p.x, p.y, p.z]
        };
        const SCAN: usize = 256;
        let mut best = 0.5;
        let mut best_d2 = f64::INFINITY;
        for k in 0..=SCAN {
            let t = k as f64 / SCAN as f64;
            let p = eval(t);
            let d2 = (p[0] - mid[0]).powi(2) + (p[1] - mid[1]).powi(2) + (p[2] - mid[2]).powi(2);
            if d2.total_cmp(&best_d2).is_lt() {
                best_d2 = d2;
                best = t;
            }
        }
        let (t0, t1) = (
            (best - 2.0 / SCAN as f64).max(0.0),
            (best + 2.0 / SCAN as f64).min(1.0),
        );
        let (p0, p1) = (eval(t0), eval(t1));
        (
            uv(t0),
            uv(t1),
            [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]],
        )
    };
    let (a0, a1, da) = window(a);
    let (b0, b1, db) = window(b);
    let cross = [
        da[1] * db[2] - da[2] * db[1],
        da[2] * db[0] - da[0] * db[2],
        da[0] * db[1] - da[1] * db[0],
    ];
    let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let (la, lb) = (norm(da), norm(db));
    if !(la > 0.0 && lb > 0.0) || norm(cross) < 1.0e-3 * la * lb {
        super::witness::event("cover", "seed_edges_parallel_no_crossing"); // @witness(cover.seed_edges_parallel_no_crossing)
        return false;
    }
    let side_a = SideCurve {
        encloser: &a.encloser,
        surface: a.surface.nurbs(),
        a: a0,
        b: a1,
    };
    let side_b = SideCurve {
        encloser: &b.encloser,
        surface: b.surface.nurbs(),
        a: b0,
        b: b1,
    };
    let exact = super::incidence::exact_at(&seeds);
    let edge_tangent_to_curved_other =
        |dir: [f64; 3], len: f64, other: &EdgeSide, uv0: [f64; 2], uv1: [f64; 2]| -> bool {
            if other.surface.is_affine_planar() {
                return false;
            }
            let um = 0.5 * (uv0[0] + uv1[0]);
            let vm = 0.5 * (uv0[1] + uv1[1]);
            let su = other.surface.uder(um, vm);
            let sv = other.surface.vder(um, vm);
            let n = [
                su.y * sv.z - su.z * sv.y,
                su.z * sv.x - su.x * sv.z,
                su.x * sv.y - su.y * sv.x,
            ];
            let nl = norm(n);
            if !(nl > 0.0) {
                return false;
            }
            const TANGENT_SIN_TOL: f64 = 1.0e-3; // H-3: dimensionless curved-surface grazing-angle threshold
            let dot_val = dir[0] * n[0] + dir[1] * n[1] + dir[2] * n[2];
            dot_val.abs() <= TANGENT_SIN_TOL * len * nl
        };
    let (decision, at) = curves_meet(&side_a, &side_b, exact);
    match decision {
        Decision::On { .. } => {
            let tol_a = if edge_tangent_to_curved_other(da, la, b, b0, b1) {
                band
            } else {
                band.min(exact)
            };
            let tol_b = if edge_tangent_to_curved_other(db, lb, a, a0, a1) {
                band
            } else {
                band.min(exact)
            };
            let near = dist3(seeds[0], at) <= tol_a && dist3(seeds[1], at) <= tol_b;
            super::witness::event_if("cover", "seed_edge_crossing_certified", near); // @witness(cover.seed_edge_crossing_certified)
            near
        }
        Decision::Off { .. } => {
            super::witness::event("cover", "seed_edges_certified_apart"); // @witness(cover.seed_edges_certified_apart)
            false
        }
        Decision::Unresolved { .. } => {
            super::witness::event("cover", "seed_edge_crossing_unresolved"); // @witness(cover.seed_edge_crossing_unresolved)
            false
        }
    }
}

/// The authored edge two faces of one leaf share, as `(leaf, lo, hi)`.
pub(super) fn shared_face_edge(
    leaves: &[LeafSolid],
    a: (usize, u32),
    b: (usize, u32),
) -> Option<(usize, usize, usize)> {
    if a.0 != b.0 || a.1 == b.1 {
        return None;
    }
    let faces = leaves.get(a.0)?.boundary().faces();
    let edges = |face: u32| -> Option<Vec<(usize, usize)>> {
        let loop_ = faces.get(face as usize)?.loop_();
        let n = loop_.len();
        Some(
            (0..n)
                .map(|i| {
                    let (x, y) = (loop_[i], loop_[(i + 1) % n]);
                    (x.min(y), x.max(y))
                })
                .collect(),
        )
    };
    let (ea, eb) = (edges(a.1)?, edges(b.1)?);
    ea.into_iter()
        .find(|e| eb.contains(e))
        .map(|(lo, hi)| (a.0, lo, hi))
}

fn straight_edge_endpoints(
    leaves: &[LeafSolid],
    edge: (usize, usize, usize),
    geometric: bool,
) -> Option<([f64; 3], [f64; 3])> {
    let leaf = leaves.get(edge.0)?;
    let straight = leaf
        .boundary()
        .faces()
        .iter()
        .enumerate()
        .any(|(face_index, face)| {
            let loop_ = face.loop_();
            let count = loop_.len();
            (0..count).any(|i| {
                let (x, y) = (loop_[i], loop_[(i + 1) % count]);
                ((x == edge.1 && y == edge.2) || (x == edge.2 && y == edge.1))
                    && (matches!(
                        face.carriers().get(i),
                        Some(super::nary::CarrierClass::Line)
                    ) || (geometric
                        && super::plane_overlay::side_is_straight(
                            leaves,
                            (edge.0, face_index as u32),
                            face,
                            edge.1,
                            edge.2,
                        ) == Some(true)))
            })
        });
    if !straight {
        return None;
    }
    let vertices = leaf.boundary().vertices();
    let (p, q) = (*vertices.get(edge.1)?, *vertices.get(edge.2)?);
    let e2 = (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2);
    (e2 > 0.0).then_some((p, q))
}

fn point_segment_dist(m: [f64; 3], p: [f64; 3], q: [f64; 3]) -> Option<f64> {
    let e = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
    let e2 = e[0] * e[0] + e[1] * e[1] + e[2] * e[2];
    if !(e2 > 0.0) {
        return None;
    }
    let t =
        (((m[0] - p[0]) * e[0] + (m[1] - p[1]) * e[1] + (m[2] - p[2]) * e[2]) / e2).clamp(0.0, 1.0);
    let foot = [p[0] + t * e[0], p[1] + t * e[1], p[2] + t * e[2]];
    Some(((m[0] - foot[0]).powi(2) + (m[1] - foot[1]).powi(2) + (m[2] - foot[2]).powi(2)).sqrt())
}

fn cached_planar_face(
    cache: &mut rustc_hash::FxHashMap<(usize, u32), bool>,
    leaves: &[LeafSolid],
    face: (usize, u32),
) -> bool {
    *cache
        .entry(face)
        .or_insert_with(|| exactly_planar_face(leaves, face))
}

fn cached_line_edge(
    cache: &mut [Option<rustc_hash::FxHashSet<(usize, usize)>>],
    leaves: &[LeafSolid],
    leaf_idx: usize,
    lo: usize,
    hi: usize,
) -> bool {
    let Some(slot) = cache.get_mut(leaf_idx) else {
        return false;
    };
    if slot.is_none() {
        let mut set = rustc_hash::FxHashSet::default();
        if let Some(leaf) = leaves.get(leaf_idx) {
            for face in leaf.boundary().faces() {
                let ring = face.loop_();
                let n = ring.len();
                for i in 0..n {
                    if matches!(
                        face.carriers().get(i),
                        Some(super::nary::CarrierClass::Line)
                    ) {
                        let (u, v) = (ring[i], ring[(i + 1) % n]);
                        set.insert((u.min(v), u.max(v)));
                    }
                }
            }
        }
        *slot = Some(set);
    }
    slot.as_ref()
        .is_some_and(|set| set.contains(&(lo.min(hi), lo.max(hi))))
}

/// Whether a face's authored polygon and rational net lie on a plane within
/// the exact model-scaled band (`support_audit::face_plane`).
pub(super) fn exactly_planar_face(leaves: &[LeafSolid], face: (usize, u32)) -> bool {
    let Some(leaf) = leaves.get(face.0) else {
        return false;
    };
    let vertices = leaf.boundary().vertices();
    let Some(authored) = leaf.boundary().faces().get(face.1 as usize) else {
        return false;
    };
    let points: Vec<[f64; 3]> = authored
        .loop_()
        .iter()
        .filter_map(|&v| vertices.get(v).copied())
        .collect();
    if points.len() < 3 {
        return false;
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let geom_extent = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2))
        .sqrt()
        .max(1.0e-12); // H-3: non-zero extent floor
    let arith_extent = super::incidence::ArithmeticBound::of_coords(&points).as_f64() / 1.0e-9; // H-3: dimensionless face_plane ratio
    super::support_audit::face_plane(leaves, face, geom_extent.max(arith_extent)).is_some()
}

/// Invariant K6 (proposition Â§9 R3, R8): every authored edge shared by two
/// faces is split at the same set of point ids on both faces. Census only;
/// decides nothing. Returns (edges checked, edges whose two faces disagree).
/// An id splits an edge on a face when an arc point carrying it lies on the
/// edge's chart segment (within 1e-9 uv), strictly between its corners.
pub(super) fn subdivision_census(
    leaves: &[LeafSolid],
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> (usize, usize) {
    let mut cache: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
    // (leaf, lo, hi) -> face -> split ids
    let mut splits: BTreeMap<(usize, usize, usize), BTreeMap<(usize, u32), BTreeSet<u64>>> =
        BTreeMap::new();
    let mut faces: BTreeSet<(usize, u32)> = out.keys().copied().collect();
    // Include each face's neighbours across its authored edges (a face with
    // no arcs still carries the edge, unsplit).
    for &(leaf_index, face) in out.keys() {
        let Some(leaf) = leaves.get(leaf_index) else {
            continue;
        };
        let Some(authored) = leaf.boundary().faces().get(face as usize) else {
            continue;
        };
        let loop_ = authored.loop_();
        for (other_index, other) in leaf.boundary().faces().iter().enumerate() {
            let other_loop = other.loop_();
            let n = other_loop.len();
            let shares = (0..n).any(|i| {
                let (a, b) = (other_loop[i], other_loop[(i + 1) % n]);
                let m = loop_.len();
                (0..m).any(|j| {
                    let (c, d) = (loop_[j], loop_[(j + 1) % m]);
                    (a == c && b == d) || (a == d && b == c)
                })
            });
            if shares {
                faces.insert((leaf_index, other_index as u32));
            }
        }
    }
    for &key in &faces {
        let Some(leaf) = leaves.get(key.0) else {
            continue;
        };
        let Some(authored) = leaf.boundary().faces().get(key.1 as usize) else {
            continue;
        };
        let loop_ = authored.loop_().to_vec();
        let n = loop_.len();
        for i in 0..n {
            let (a, b) = (loop_[i], loop_[(i + 1) % n]);
            let (lo, hi) = (a.min(b), a.max(b));
            let entry = splits
                .entry((key.0, lo, hi))
                .or_default()
                .entry(key)
                .or_default();
            let Some((c_lo, c_hi)) = chart_edge_corners(leaves, key, lo, hi, &mut cache) else {
                continue;
            };
            let Some(arcs) = out.get(&key) else {
                continue;
            };
            let d = [c_hi[0] - c_lo[0], c_hi[1] - c_lo[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            if !(len2 > 0.0) {
                continue;
            }
            for arc in arcs {
                for (id, uv) in arc.ids.iter().zip(arc.points.iter()) {
                    let t = ((uv[0] - c_lo[0]) * d[0] + (uv[1] - c_lo[1]) * d[1]) / len2;
                    if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
                        continue;
                    }
                    let foot = [c_lo[0] + t * d[0], c_lo[1] + t * d[1]];
                    if (foot[0] - uv[0]).abs() <= 1.0e-9 && (foot[1] - uv[1]).abs() <= 1.0e-9 {
                        entry.insert(*id);
                    }
                }
            }
        }
    }
    let (mut checked, mut disagree) = (0usize, 0usize);
    for (edge, per_face) in &splits {
        if per_face.len() != 2 {
            continue;
        }
        checked += 1;
        let mut sets = per_face.iter();
        let (Some((fa, a)), Some((fb, b))) = (sets.next(), sets.next()) else {
            continue;
        };
        if a != b {
            disagree += 1;
            if examples {
                let only = |x: &BTreeSet<u64>, y: &BTreeSet<u64>| {
                    x.difference(y)
                        .map(|id| format!("{id:#x}"))
                        .collect::<Vec<_>>()
                };
                eprintln!(
                    "INVARIANT_K6 edge={edge:?} {fa:?}_only={:?} {fb:?}_only={:?}",
                    only(a, b),
                    only(b, a)
                );
            }
        }
    }
    (checked, disagree)
}

/// Invariant K6, cross-leaf supports (proposition Â§10.5 step 1; census only,
/// decides nothing). Every arc on a face that runs along an authored edge E
/// of its partner leaf (an edge chord or an imprint chord) must carry the
/// same split points as E carries on the partner's own faces within the
/// arc's span. Returns (arcs checked, arcs whose split sets differ).
pub(super) fn cross_leaf_subdivision_census(
    leaves: &[LeafSolid],
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> (usize, usize) {
    let (checked, missing) = cross_leaf_missing_splits(leaves, out, examples);
    (checked, missing.len())
}

/// One arc's missing cross-leaf split points: (host face, arc index, ids
/// with their model points) -- see [`cross_leaf_subdivision_census`].
pub(super) type MissingSplits = Vec<((usize, u32), usize, Vec<(u64, [f64; 3])>)>;

/// The K6X scan, collecting what each arc is missing.
pub(super) fn cross_leaf_missing_splits(
    leaves: &[LeafSolid],
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> (usize, MissingSplits) {
    type P = [f64; 3];
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let dist = |a: P, b: P| dot(sub(a, b), sub(a, b)).sqrt();
    let mut cache: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
    // Split points of every authored edge on its own leaf's faces.
    let mut edge_points: BTreeMap<(usize, usize, usize), BTreeMap<u64, P>> = BTreeMap::new();
    for (&key, arcs) in out.iter() {
        let Some(face) = leaves
            .get(key.0)
            .and_then(|leaf| leaf.boundary().faces().get(key.1 as usize))
        else {
            continue;
        };
        let loop_ = face.loop_().to_vec();
        let n = loop_.len();
        for i in 0..n {
            let (a, b) = (loop_[i], loop_[(i + 1) % n]);
            let (lo, hi) = (a.min(b), a.max(b));
            let Some((c0, c1)) = chart_edge_corners(leaves, key, lo, hi, &mut cache) else {
                continue;
            };
            let d = [c1[0] - c0[0], c1[1] - c0[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            if !(len2 > 0.0) {
                continue;
            }
            for arc in arcs {
                for ((id, uv), model) in arc
                    .ids
                    .iter()
                    .zip(arc.points.iter())
                    .zip(arc.canonical.iter())
                {
                    let t = ((uv[0] - c0[0]) * d[0] + (uv[1] - c0[1]) * d[1]) / len2;
                    if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
                        continue;
                    }
                    let foot = [c0[0] + t * d[0], c0[1] + t * d[1]];
                    if (foot[0] - uv[0]).abs() <= 1.0e-9 && (foot[1] - uv[1]).abs() <= 1.0e-9 {
                        edge_points
                            .entry((key.0, lo, hi))
                            .or_default()
                            .insert(*id, *model);
                    }
                }
            }
        }
    }
    let mut checked = 0usize;
    let mut found: MissingSplits = Vec::new();
    for (&host, arcs) in out.iter() {
        for (arc_index, arc) in arcs.iter().enumerate() {
            let Some(partner) = arc.partner else {
                continue;
            };
            if partner == host.0 || arc.canonical.len() < 2 || arc.ids.len() != arc.canonical.len()
            {
                continue;
            }
            let (p0, p1) = (arc.canonical[0], arc.canonical[arc.canonical.len() - 1]);
            let chord = sub(p1, p0);
            let chord2 = dot(chord, chord);
            if !(chord2 > 0.0) {
                continue;
            }
            let Some(leaf) = leaves.get(partner) else {
                continue;
            };
            let vertices = leaf.boundary().vertices();
            // The partner edge every point of the arc lies on.
            let mut along: Option<(usize, usize)> = None;
            'faces: for face in leaf.boundary().faces() {
                let loop_ = face.loop_();
                let n = loop_.len();
                for i in 0..n {
                    let (a, b) = (loop_[i], loop_[(i + 1) % n]);
                    let (Some(&va), Some(&vb)) = (vertices.get(a), vertices.get(b)) else {
                        continue;
                    };
                    let e = sub(vb, va);
                    let e2 = dot(e, e);
                    if !(e2 > 0.0) {
                        continue;
                    }
                    let on = |x: &P| {
                        let t = dot(sub(*x, va), e) / e2;
                        (-1.0e-9..=1.0 + 1.0e-9).contains(&t)
                            && dist(*x, [va[0] + t * e[0], va[1] + t * e[1], va[2] + t * e[2]])
                                <= 1.0e-6
                    };
                    if arc.canonical.iter().all(on) {
                        along = Some((a.min(b), a.max(b)));
                        break 'faces;
                    }
                }
            }
            let Some((lo, hi)) = along else {
                continue;
            };
            checked += 1;
            let expected: BTreeMap<u64, P> = edge_points
                .get(&(partner, lo, hi))
                .map(|points| {
                    points
                        .iter()
                        .filter(|(_, model)| {
                            let s = dot(sub(**model, p0), chord) / chord2;
                            s > 1.0e-9 && s < 1.0 - 1.0e-9
                        })
                        .map(|(id, model)| (*id, *model))
                        .collect()
                })
                .unwrap_or_default();
            let carried: BTreeSet<u64> = arc.ids[1..arc.ids.len() - 1].iter().copied().collect();
            let missing: Vec<(u64, P)> = expected
                .into_iter()
                .filter(|(id, _)| !carried.contains(id) && !arc.ids.contains(id))
                .collect();
            if !missing.is_empty() {
                if examples {
                    eprintln!(
                        "INVARIANT_K6X host={host:?} origin={:?} along=({partner}, {lo}, {hi}) missing={:?}",
                        arc.origin,
                        missing
                            .iter()
                            .map(|(id, _)| format!("{id:#x}"))
                            .collect::<Vec<_>>()
                    );
                }
                found.push((host, arc_index, missing));
            }
        }
    }
    (checked, found)
}

/// The end seeds of each traced arc that the trace proved distinct: an
/// open arc from one seed to another, farther apart than rounding. The
/// identity table must not merge them (slice 2, cannot-link).
pub(in crate::boolean) fn distinct_arc_ends(
    seeds: &[super::float_trace::EdgeFaceSeed],
    arcs: &[super::float_trace::TraceArc],
) -> Vec<(super::float_trace::SeedId, super::float_trace::SeedId)> {
    let model: rustc_hash::FxHashMap<super::float_trace::SeedId, [f64; 3]> =
        seeds.iter().map(|seed| (seed.id, seed.model)).collect();
    let mut out = Vec::new();
    for arc in arcs {
        let (Some(start), Some(end)) = (arc.start, arc.end) else {
            continue;
        };
        if arc.closed || start == end {
            continue;
        }
        let (Some(a), Some(b)) = (model.get(&start), model.get(&end)) else {
            continue;
        };
        let gap = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        if gap > same_point(&[*a, *b]) {
            out.push((start, end));
        }
    }
    out
}

/// The rule that nominated a seed merge (identity table slice 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum UnionRule {
    Corner,
    SameEdgeOrVertex,
    Round,
}

#[allow(clippy::type_complexity)]
pub(in crate::boolean) fn seed_identities_with(
    seeds: &[super::float_trace::EdgeFaceSeed],
    tau_in: f64,
    stats: &mut SeedConformity,
    leaves: Option<&[LeafSolid]>,
    distinct: &[(super::float_trace::SeedId, super::float_trace::SeedId)],
) -> (
    BTreeMap<super::float_trace::SeedId, u64>,
    BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    BTreeMap<super::float_trace::SeedId, usize>,
    BTreeMap<usize, Vec<usize>>,
) {
    super::witness::event("ran", "seed_identities_with"); // @witness(ran.seed_identities_with)
    let corner_trace = crate::boolean::diag::on("LOOK_CORNER_EDGE_TRACE");
    let geometric_straight = !crate::boolean::diag::on("LOOK_CARRIER_STRAIGHT_ONLY");
    let mut parent: Vec<usize> = (0..seeds.len()).collect();
    let mut nominated: Vec<(usize, usize, f64, UnionRule)> = Vec::new();
    // Shared memoized incidence table, resolved lazily if a curved corner needs it.
    let mut curved_incidence: Option<std::sync::Arc<super::incidence::Incidence>> = None;
    let mut straight_edge_cache: rustc_hash::FxHashMap<
        (usize, usize, usize),
        Option<([f64; 3], [f64; 3])>,
    > = rustc_hash::FxHashMap::default();
    let mut face_planar_cache: rustc_hash::FxHashMap<(usize, u32), bool> =
        rustc_hash::FxHashMap::default();
    let mut exact_gap_cache: rustc_hash::FxHashMap<(usize, usize, usize, usize), Option<f64>> =
        rustc_hash::FxHashMap::default();
    let mut incident: rustc_hash::FxHashMap<(usize, u32), Vec<usize>> =
        rustc_hash::FxHashMap::default();
    for (index, seed) in seeds.iter().enumerate() {
        for (key, _) in &seed.uv_incident {
            incident.entry(*key).or_default().push(index);
        }
    }
    for (a_index, a) in seeds.iter().enumerate() {
        let other_a = (a.id.other_leaf, a.id.other_face);
        let Some(candidates) = incident.get(&other_a) else {
            continue;
        };
        for &b_index in candidates {
            if b_index <= a_index {
                continue;
            }
            let b = &seeds[b_index];
            if a.id.edge_leaf == b.id.edge_leaf {
                continue;
            }
            let other_b = (b.id.other_leaf, b.id.other_face);
            if !a.uv_incident.iter().any(|(key, _)| *key == other_b) {
                continue;
            }
            let dx = a.model[0] - b.model[0];
            let dy = a.model[1] - b.model[1];
            let dz = a.model[2] - b.model[2];
            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
            super::witness::margin("cover.seed_corner", distance, tau_in); // @witness(cover.seed_corner)
            if distance > tau_in {
                continue;
            }
            if let Some(leaves) = leaves {
                // Each seed's point on the other's face must lie on the
                // other's edge: then both are the one crossing of the edges.
                let edge = |seed: &super::float_trace::EdgeFaceSeed| {
                    (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi)
                };
                let ea = edge(a);
                let eb = edge(b);
                let gap_b_straight = straight_edge_cache
                    .entry(ea)
                    .or_insert_with(|| straight_edge_endpoints(leaves, ea, geometric_straight))
                    .and_then(|(p, q)| point_segment_dist(b.model, p, q));
                let gap_a_straight = straight_edge_cache
                    .entry(eb)
                    .or_insert_with(|| straight_edge_endpoints(leaves, eb, geometric_straight))
                    .and_then(|(p, q)| point_segment_dist(a.model, p, q));
                if corner_trace {
                    eprintln!(
                        "CORNEREDGE a={:?} b={:?} distance={distance:e} gap_a={gap_a_straight:?} gap_b={gap_b_straight:?}",
                        a.id, b.id
                    );
                }
                // Theory Â§2.3 on planar input: two seeds of straight edges
                // against exactly planar facets are LPIs, the same point only
                // if equal, which f64 shows as rounding-level coincidence.
                // Beyond rounding (the audit's genuine 0.016-0.06 mm wrong
                // merges) they are two points. Curved-face seeds keep the
                // corner snap (corner_fl m003's near-misses are on its lofts).
                let planar_pair = gap_a_straight.is_some()
                    && gap_b_straight.is_some()
                    && cached_planar_face(
                        &mut face_planar_cache,
                        leaves,
                        (a.id.other_leaf, a.id.other_face),
                    )
                    && cached_planar_face(
                        &mut face_planar_cache,
                        leaves,
                        (b.id.other_leaf, b.id.other_face),
                    );
                let off = planar_pair && distance > super::incidence::exact_at(&[a.model, b.model]);
                if off {
                    super::witness::event("cover", "seed_corner_off_edge_refused"); // @witness(cover.seed_corner_off_edge_refused)
                    continue;
                }
                // The corner union's incidence reason: two seeds are one corner only
                // if each lies on the OTHER's edge, within the identity band. Then the
                // class is one point on both edges and the edge table lists it on both.
                // Seeds within tau_in whose edges do not meet there are two points.
                super::witness::event("considered", "seed_corner_union"); // @witness(considered.seed_corner_union)
                {
                    let band = same_point(&[a.model, b.model]);
                    // straight edges by the chord, curved ones on their exact
                    // curve (the incidence authority)
                    let mut exact_gap =
                        |seed_idx: usize,
                         seed: &super::float_trace::EdgeFaceSeed,
                         e: (usize, usize, usize)| {
                            let key = (seed_idx, e.0, e.1.min(e.2), e.1.max(e.2));
                            *exact_gap_cache.entry(key).or_insert_with(|| {
                                let incidence = curved_incidence.get_or_insert_with(|| {
                                    super::incidence::Incidence::cached(leaves)
                                });
                                incidence
                                    .edge(super::incidence::EdgeKey::new(e.0, e.1, e.2))
                                    .map(|curve| curve.project(seed.model).gap)
                            })
                        };
                    // Reject known straight misses before building or querying curved incidence.
                    let mut on_each_other = !gap_a_straight.is_some_and(|g| g > band)
                        && !gap_b_straight.is_some_and(|g| g > band);
                    if on_each_other {
                        let gap_a = gap_a_straight.or_else(|| exact_gap(a_index, a, eb));
                        if !gap_a.is_some_and(|g| g <= band) {
                            on_each_other = false;
                        } else {
                            let gap_b = gap_b_straight.or_else(|| exact_gap(b_index, b, ea));
                            on_each_other = gap_b.is_some_and(|g| g <= band);
                        }
                    }
                    if !on_each_other {
                        super::witness::event("cover", "seed_corner_not_on_each_others_edge"); // @witness(cover.seed_corner_not_on_each_others_edge)
                        continue;
                    }
                }
            }
            nominated.push((a_index, b_index, distance, UnionRule::Corner));
        }
    }
    // One authored edge crossing an edge of the other leaf meets both faces
    // of that edge at one point: two seeds on the same edge, against faces
    // of the same other leaf, within tau_in, are that one point (the edge
    // passes through one place once). Unmerged, the faces on either side of
    // the authored edge split it at two identities and its 1-cells never
    // pair.
    // Seeds on one edge against faces of DIFFERENT other leaves are one
    // point only when they coincide to rounding (the identity band (`incidence::same_point`)):
    // coplanar faces of two leaves crossed by one edge (corner_fl m015: leaf
    // 1 edge 3-23 through 0:254 and 19:22, 5e-15 apart in uv, two identities
    // at one point and a slit between their arcs on face 1:56).
    let mut by_edge: BTreeMap<(usize, usize, usize), Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        by_edge
            .entry((
                seed.id.edge_leaf,
                seed.id.edge_lo,
                seed.id.edge_hi,
                // (the other leaf is compared per pair below)
            ))
            .or_default()
            .push(index);
    }
    // Likewise one vertex of a leaf lying on a face of the other leaf: every
    // edge of that leaf through the vertex crosses the face there, so seeds
    // of the same leaf against the same face within tau_in are that vertex.
    let mut by_face: BTreeMap<(usize, usize, u32), Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        by_face
            .entry((seed.id.edge_leaf, seed.id.other_leaf, seed.id.other_face))
            .or_default()
            .push(index);
    }
    let mut at_corner_cache: Vec<Option<bool>> = vec![None; seeds.len()];
    let mut face_dom_cache: rustc_hash::FxHashMap<(usize, u32), super::UvDomain> =
        rustc_hash::FxHashMap::default();
    let mut leaf_line_edges: Vec<Option<rustc_hash::FxHashSet<(usize, usize)>>> = (0..leaves
        .map_or(0, <[LeafSolid]>::len))
        .map(|_| None)
        .collect();
    for members in by_edge.values().chain(by_face.values()) {
        if members.len() < 2 {
            continue;
        }
        let mut consider_pair = |a_index: usize, b_index: usize| {
            let (a, b) = (&seeds[a_index], &seeds[b_index]);
            let same_edge = a.id.edge_lo == b.id.edge_lo && a.id.edge_hi == b.id.edge_hi;
            let same_other_leaf = a.id.other_leaf == b.id.other_leaf;
            if same_edge == (same_other_leaf && a.id.other_face == b.id.other_face) {
                // same edge and same face: one root set, already deduped;
                // different edge and different face: no shared feature.
                return;
            }
            let dx = a.model[0] - b.model[0];
            let dy = a.model[1] - b.model[1];
            let dz = a.model[2] - b.model[2];
            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
            let upper = tau_in.max(super::incidence::exact_at(&[a.model, b.model]));
            if distance > upper {
                return;
            }
            // Different edges meet only at a vertex of their leaf: both
            // seeds must sit at a corner of their faces' parameter squares
            // OR at a shared authored vertex of both edges (e.g. an
            // intermediate boundary vertex on a multi-span loft face whose
            // UV lies at an interior knot rather than a unit-square corner).
            let mut at_corner = |idx: usize| -> bool {
                if let Some(cached) = at_corner_cache[idx] {
                    return cached;
                }
                let seed = &seeds[idx];
                let res = !seed.uv_incident.is_empty()
                    && seed.uv_incident.iter().all(|&(face, uv)| {
                        let dom = *face_dom_cache.entry(face).or_insert_with(|| {
                            leaves
                                .and_then(|ls| ls.get(face.0))
                                .and_then(|leaf| leaf.boundary().face_net(face.1 as usize))
                                .map(|net| {
                                    super::UvDomain::from_slices(net.knots_u(), net.knots_v())
                                })
                                .unwrap_or(super::UvDomain::UNIT)
                        });
                        let tol_u =
                            super::incidence::exact_uv_for_span((dom.u[1] - dom.u[0]).abs());
                        let tol_v =
                            super::incidence::exact_uv_for_span((dom.v[1] - dom.v[0]).abs());
                        let near = |value: f64, bounds: [f64; 2], tol: f64| {
                            (value - bounds[0]).abs() <= tol || (value - bounds[1]).abs() <= tol
                        };
                        near(uv[0], dom.u, tol_u) && near(uv[1], dom.v, tol_v)
                    });
                at_corner_cache[idx] = Some(res);
                res
            };
            let at_shared_vertex = || -> bool {
                if a.id.edge_leaf != b.id.edge_leaf {
                    return false;
                }
                let shared = [a.id.edge_lo, a.id.edge_hi]
                    .into_iter()
                    .find(|&v| v == b.id.edge_lo || v == b.id.edge_hi);
                let Some(v) = shared else {
                    return false;
                };
                let Some(v_pt) = leaves.and_then(|ls| {
                    ls.get(a.id.edge_leaf)?
                        .boundary()
                        .vertices()
                        .get(v)
                        .copied()
                }) else {
                    return false;
                };
                // Exact vertex hit only (matching `at_corner`'s exact UV
                // tolerance and floored by coordinate ArithmeticBound):
                // translation-invariant so far models do not merge crossings
                // 50 nm off a vertex (drivetrain__m032).
                let tol = super::incidence::InputUncertainty::from_tau_in(1.0e-8) // H-3: bounded vertex hit tol
                    .capped_by_feature(1.0e-8, 1.0e-8) // H-3: feature-scaled vertex cap
                    .max(
                        super::incidence::ArithmeticBound::of_coords(&[v_pt, a.model, b.model])
                            .as_f64(),
                    );
                let dist = |p: [f64; 3]| {
                    ((p[0] - v_pt[0]).powi(2) + (p[1] - v_pt[1]).powi(2) + (p[2] - v_pt[2]).powi(2))
                        .sqrt()
                };
                dist(a.model) <= tol && dist(b.model) <= tol
            };
            if !same_edge && !(at_corner(a_index) && at_corner(b_index)) && !at_shared_vertex() {
                return;
            }
            let straight_on_planar = leaves.is_some_and(|ls| {
                cached_line_edge(
                    &mut leaf_line_edges,
                    ls,
                    a.id.edge_leaf,
                    a.id.edge_lo,
                    a.id.edge_hi,
                ) && (same_edge
                    || cached_line_edge(
                        &mut leaf_line_edges,
                        ls,
                        b.id.edge_leaf,
                        b.id.edge_lo,
                        b.id.edge_hi,
                    ))
                    && cached_planar_face(
                        &mut face_planar_cache,
                        ls,
                        (a.id.other_leaf, a.id.other_face),
                    )
                    && cached_planar_face(
                        &mut face_planar_cache,
                        ls,
                        (b.id.other_leaf, b.id.other_face),
                    )
            });
            let limit = if straight_on_planar {
                super::incidence::exact_at(&[a.model, b.model])
            } else if same_other_leaf {
                tau_in
            } else {
                super::incidence::exact_at(&[a.model, b.model])
            };
            if distance > limit {
                return;
            }
            nominated.push((a_index, b_index, distance, UnionRule::SameEdgeOrVertex));
        };
        if members.len() > 16 && members.iter().all(|&i| seeds[i].model[0].is_finite()) {
            let max_abs = members
                .iter()
                .flat_map(|&i| seeds[i].model.iter())
                .filter(|x| x.is_finite())
                .fold(0.0f64, |m, x| m.max(x.abs()));
            let bucket_cell =
                super::incidence::same_point_cell(members.iter().map(|&i| &seeds[i].model));
            let sweep_pad = tau_in
                .max(bucket_cell)
                .max(super::incidence::SAME_POINT * 4.0 * max_abs.max(1.0));
            let mut sorted: Vec<(f64, usize)> = members
                .iter()
                .map(|&idx| (seeds[idx].model[0], idx))
                .collect();
            sorted.sort_by(|x, y| x.0.total_cmp(&y.0));
            for i in 0..sorted.len() {
                let (x_i, idx1) = sorted[i];
                for &(x_j, idx2) in &sorted[i + 1..] {
                    if x_j - x_i > sweep_pad {
                        break;
                    }
                    let (a_index, b_index) = if idx1 < idx2 {
                        (idx1, idx2)
                    } else {
                        (idx2, idx1)
                    };
                    consider_pair(a_index, b_index);
                }
            }
        } else {
            for (position, &a_index) in members.iter().enumerate() {
                for &b_index in &members[position + 1..] {
                    consider_pair(a_index, b_index);
                }
            }
        }
    }
    // One point to rounding is one point: any two seeds whose model points
    // coincide within the exact band share an identity, whatever their
    // edges and faces. Seeds farther apart are two points unless an
    // incidence rule above names them one: two crossings a micrometre apart
    // bound a thin cell, and merging them leaves its sides unpaired.
    {
        let cell = same_point_cell(seeds.iter().map(|seed| &seed.model));
        let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
        for (index, seed) in seeds.iter().enumerate() {
            let c = [
                (seed.model[0] / cell).floor() as i64,
                (seed.model[1] / cell).floor() as i64,
                (seed.model[2] / cell).floor() as i64,
            ];
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(list) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                            continue;
                        };
                        for &other in list {
                            let b = &seeds[other];
                            let gap = ((seed.model[0] - b.model[0]).powi(2)
                                + (seed.model[1] - b.model[1]).powi(2)
                                + (seed.model[2] - b.model[2]).powi(2))
                            .sqrt();
                            if gap > super::incidence::exact_at(&[seed.model, b.model]) {
                                continue;
                            }
                            let shares_vertex = seed.id.edge_leaf == b.id.edge_leaf
                                && (seed.id.edge_lo == b.id.edge_lo
                                    || seed.id.edge_lo == b.id.edge_hi
                                    || seed.id.edge_hi == b.id.edge_lo
                                    || seed.id.edge_hi == b.id.edge_hi);
                            let same_face = seed.id.other_leaf == b.id.other_leaf
                                && seed.id.other_face == b.id.other_face;
                            // Seeds of one leaf on two edges through one
                            // vertex against one face (the vertex lies on the
                            // face) stay with the by_face rule above, which
                            // unions them only at exact chart corners:
                            // unioned here, steering_rack m001 (leaf 1
                            // vertices on face 0:123) fails R6. Not yet
                            // understood; kept out of this pass.
                            if shares_vertex && same_face {
                                continue;
                            }
                            nominated.push((index, other, gap, UnionRule::Round));
                        }
                    }
                }
            }
            grid.entry(c).or_default().push(index);
        }
    }
    // Identity table slice 2 (theory doc Â§4): the rule passes above only
    // nominate merges. They are applied here, most certain first:
    // rounding-level coincidence (S9a) before any wider merge, then by
    // increasing distance, so a rounding-level class forms before any wider
    // snap can chain through it (drivetrain m028 builds). Optionally
    // (LOOK_CANNOT_LINK=1), a merge joining the two end seeds of one traced
    // arc is refused.
    let rank = |c: &(usize, usize, f64, UnionRule)| {
        u8::from(c.2 > same_point(&[seeds[c.0].model, seeds[c.1].model]))
    };
    nominated.sort_by(|left, right| {
        rank(left)
            .cmp(&rank(right))
            .then(left.2.total_cmp(&right.2))
            .then(left.3.cmp(&right.3))
            .then(left.0.cmp(&right.0))
            .then(left.1.cmp(&right.1))
    });
    let mut cannot: Vec<Vec<usize>> = vec![Vec::new(); seeds.len()];
    // Refuse merging the two ends of a real traced arc whose span exceeds the
    // identity band (2*same_point): preserves real short arcs while still
    // allowing sub-band numerical micro-artefacts at near-touching vertices to
    // weld. LOOK_CANNOT_LINK=1 enforces cannot-links unconditionally.
    let force_cannot_link = crate::boolean::diag::on("LOOK_CANNOT_LINK");
    {
        let index_of: rustc_hash::FxHashMap<super::float_trace::SeedId, usize> = seeds
            .iter()
            .enumerate()
            .map(|(index, seed)| (seed.id, index))
            .collect();
        for (start, end) in distinct {
            let (Some(&i), Some(&j)) = (index_of.get(start), index_of.get(end)) else {
                continue;
            };
            if i != j {
                let pa = seeds[i].model;
                let pb = seeds[j].model;
                let span =
                    ((pa[0] - pb[0]).powi(2) + (pa[1] - pb[1]).powi(2) + (pa[2] - pb[2]).powi(2))
                        .sqrt();
                if force_cannot_link || span > 2.0 * same_point(&[pa, pb]) {
                    cannot[i].push(j);
                    cannot[j].push(i);
                }
            }
        }
    }
    let mut class_members: Vec<Vec<usize>> = (0..seeds.len()).map(|index| vec![index]).collect();
    let union_trace = crate::boolean::diag::on("LOOK_SEED_UNION_TRACE");
    let agree_trace = crate::boolean::diag::on("LOOK_AGREE_TRACE");
    let mut edge_sides: BTreeMap<(usize, usize, usize), Option<EdgeSide>> = BTreeMap::new();
    for &(a_index, b_index, distance, rule) in &nominated {
        let root_a = find_seed_root(&mut parent, a_index);
        let root_b = find_seed_root(&mut parent, b_index);
        if root_a == root_b {
            continue;
        }
        if !seed_groups_agree_members(
            seeds,
            &class_members[root_a],
            &class_members[root_b],
            root_a,
            root_b,
            agree_trace,
        ) {
            if rule == UnionRule::Round {
                super::witness::event("cover", "seed_round_union_refused"); // @witness(cover.seed_round_union_refused)
            } else {
                super::witness::event("cover", "seed_union_refused_two_places");
                // @witness(cover.seed_union_refused_two_places)
            }
            continue;
        }
        let mut separated = false;
        for &member in &class_members[root_a] {
            for &other in &cannot[member] {
                if find_seed_root(&mut parent, other) == root_b {
                    separated = true;
                }
            }
        }
        // An identity is ONE point: the merged class's diameter (the largest
        // distance between any two members' model points) must stay within the
        // identity band. Union-find is transitive, so pairwise tests alone can
        // chain neighbours into one class far wider than the band (a fan of
        // edges into one vertex, crossed near the vertex).
        if !separated {
            let mut diameter = 0.0f64;
            let mut max_abs = 0.0f64;
            for &m in &class_members[root_a] {
                for &o in &class_members[root_b] {
                    let (p, q) = (seeds[m].model, seeds[o].model);
                    diameter = diameter.max(
                        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2))
                            .sqrt(),
                    );
                    max_abs = max_abs.max(
                        p.iter()
                            .chain(q.iter())
                            .fold(0.0f64, |acc, x| acc.max(x.abs())),
                    );
                }
            }
            let band = if matches!(rule, UnionRule::Corner) {
                same_point(&[[max_abs, 0.0, 0.0]])
            } else {
                super::incidence::InputUncertainty::from_tau_in(super::incidence::SAME_POINT)
                    .capped_by_feature(super::incidence::SAME_POINT, super::incidence::SAME_POINT)
                    .max(super::incidence::ArithmeticBound::of_magnitude(max_abs).as_f64())
            };
            if diameter > band {
                super::witness::event("cover", "seed_union_refused_diameter"); // @witness(cover.seed_union_refused_diameter)
                if union_trace {
                    eprintln!(
                        "UNION refused_diameter rule={rule:?} a={a_index} b={b_index} distance={distance:e} diameter={diameter:e}"
                    );
                }
                continue;
            }
        }
        // Seeds merged without a common construction (the Round rule: any two
        // within the band; the Corner rule: each within the band of the other's
        // edge) are one point when they coincide exactly (1e-9 of scale), or
        // when they lie on different edges that the certified edge-edge
        // predicate shows crossing at one point near both (the roots of one
        // crossing agree only to the solver's accuracy). Two edges that pass
        // within the band without meeting give two roots that are two points;
        // merging them would give one name two places on a thin face.
        let (sa, sb) = (&seeds[a_index], &seeds[b_index]);
        let edge_of = |seed: &super::float_trace::EdgeFaceSeed| {
            (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi)
        };
        if (rule == UnionRule::Corner || rule == UnionRule::Round)
            && distance > super::incidence::exact_at(&[sa.model, sb.model])
            && !leaves.is_some_and(|leaves| {
                // The edge whose crossing identifies the two roots: the other
                // seed's edge, or, for two roots of one edge against two faces
                // of one other leaf, the edge those two faces share.
                let partner = if edge_of(sa) != edge_of(sb) {
                    Some(edge_of(sb))
                } else {
                    shared_face_edge(
                        leaves,
                        (sa.id.other_leaf, sa.id.other_face),
                        (sb.id.other_leaf, sb.id.other_face),
                    )
                };
                partner.is_some_and(|partner| {
                    seeds_at_one_edge_crossing(
                        &mut edge_sides,
                        leaves,
                        [edge_of(sa), partner],
                        [sa.model, sb.model],
                        same_point(&[sa.model, sb.model]),
                    )
                })
            })
        {
            super::witness::event("cover", "seed_corner_snapped_kept_apart"); // @witness(cover.seed_corner_snapped_kept_apart)
            if union_trace {
                eprintln!(
                    "UNION refused_snapped_corner a={a_index} b={b_index} distance={distance:e}"
                );
            }
            continue;
        }
        if separated {
            super::witness::event("cover", "seed_union_refused_distinct"); // @witness(cover.seed_union_refused_distinct)
            if union_trace {
                eprintln!(
                    "UNION refused_distinct rule={rule:?} a={:?} b={:?} distance={distance:e}",
                    seeds[a_index].id, seeds[b_index].id
                );
            }
            continue;
        }
        let keep_left = if seeds[root_a].id.edge_leaf == seeds[root_b].id.edge_leaf {
            seeds[root_a].id.key() <= seeds[root_b].id.key()
        } else {
            let mut corner_rep_rank = |seed: &super::float_trace::EdgeFaceSeed| {
                leaves.map_or((false, false), |ls| {
                    let edge = (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi);
                    let edge_straight = straight_edge_cache
                        .entry(edge)
                        .or_insert_with(|| straight_edge_endpoints(ls, edge, geometric_straight))
                        .is_some();
                    let face_planar = cached_planar_face(
                        &mut face_planar_cache,
                        ls,
                        (seed.id.other_leaf, seed.id.other_face),
                    );
                    (face_planar, edge_straight)
                })
            };
            let ra = &seeds[root_a];
            let rb = &seeds[root_b];
            corner_rep_rank(ra)
                .cmp(&corner_rep_rank(rb))
                .then_with(|| ra.edge_side_gap.total_cmp(&rb.edge_side_gap))
                .then_with(|| ra.model[0].total_cmp(&rb.model[0]))
                .then_with(|| ra.model[1].total_cmp(&rb.model[1]))
                .then_with(|| ra.model[2].total_cmp(&rb.model[2]))
                .then_with(|| ra.id.key().cmp(&rb.id.key()))
                .is_le()
        };
        let (keep, drop) = if keep_left {
            (root_a, root_b)
        } else {
            (root_b, root_a)
        };
        parent[drop] = keep;
        let moved = std::mem::take(&mut class_members[drop]);
        class_members[keep].extend(moved);
        if union_trace {
            eprintln!(
                "UNION {rule:?} keep={:?} drop={:?} a={:?} b={:?} distance={distance:e}",
                seeds[keep].id, seeds[drop].id, seeds[a_index].model, seeds[b_index].model
            );
        }
        match rule {
            UnionRule::Corner => {
                stats.corners += 1;
                stats.corner_eta_max = stats.corner_eta_max.max(distance);
            }
            UnionRule::SameEdgeOrVertex => {
                super::witness::event("cover", "seed_same_edge_merged"); // @witness(cover.seed_same_edge_merged)
            }
            UnionRule::Round => {
                super::witness::event("cover", "seed_round_union"); // @witness(cover.seed_round_union)
                super::witness::margin(
                    "cover.seed_round_union",
                    distance,
                    same_point(&[seeds[a_index].model, seeds[b_index].model]),
                );
            }
        }
    }
    let mut ids: BTreeMap<super::float_trace::SeedId, u64> = BTreeMap::new();
    let mut models: BTreeMap<super::float_trace::SeedId, [f64; 3]> = BTreeMap::new();
    let mut rep_of: BTreeMap<super::float_trace::SeedId, usize> = BTreeMap::new();
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        let root = find_seed_root(&mut parent, index);
        ids.insert(seed.id, shared_seed_identity(root as u64));
        models.insert(seed.id, seeds[root].model);
        rep_of.insert(seed.id, root);
        members.entry(root).or_default().push(index);
    }
    if let Ok(wanted) = std::env::var("LOOK_SEED_TRACE") {
        for (root, list) in &members {
            let identity = shared_seed_identity(*root as u64);
            if wanted != "all"
                && !wanted.split(',').any(|item| {
                    u64::from_str_radix(item.trim_start_matches("0x"), 16).ok() == Some(identity)
                })
            {
                continue;
            }
            for &index in list {
                let seed = &seeds[index];
                eprintln!(
                    "SEED {identity:#x} id={:?} model={:?} incident={:?}",
                    seed.id, seed.model, seed.uv_incident
                );
            }
        }
    }
    (ids, models, rep_of, members)
}

/// The arrangement-chart corners of one authored edge in one face, in the same
/// order `canonical_vertices` places them.
pub(in crate::boolean) fn chart_edge_corners(
    leaves: &[LeafSolid],
    key: (usize, u32),
    edge_lo: usize,
    edge_hi: usize,
    cache: &mut BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>>,
) -> Option<([f64; 2], [f64; 2])> {
    let parameters = match cache.get(&key) {
        Some(value) => value.clone(),
        None => {
            let value = leaves
                .get(key.0)
                .and_then(|leaf| authored_loop_uv(leaf, FaceRef::new(key.0, key.1)));
            cache.insert(key, value.clone());
            value
        }
    }?;
    let leaf = leaves.get(key.0)?;
    let face = leaf.boundary().faces().get(key.1 as usize)?;
    let loop_ = face.loop_();
    let count = loop_.len();
    if parameters.len() != count {
        return None;
    }
    for index in 0..count {
        let a = *loop_.get(index)?;
        let b = *loop_.get((index + 1) % count)?;
        if (a == edge_lo && b == edge_hi) || (a == edge_hi && b == edge_lo) {
            return Some((parameters[index], parameters[(index + 1) % count]));
        }
    }
    None
}

/// Places one arc endpoint exactly on the authored chart side (S1).
///
/// A coordinate that is a shared bound of both edge corners is set bit-exactly
/// to that chart boundary. A non-axis side is counted, never snapped. A snap
/// that exceeds [`super::incidence::exact_uv_for_span`] is refused and counted.
pub(in crate::boolean) fn snap_endpoint_to_side(
    uv: &mut [f64; 2],
    c_lo: [f64; 2],
    c_hi: [f64; 2],
    stats: &mut SeedConformity,
) {
    let mut bound: [Option<f64>; 2] = [None, None];
    for axis in 0..2 {
        // @allow(R2-semantic-default): c_lo/c_hi are [f64; 2] and axis is 0..2, so both reads are always present
        let lo = c_lo.get(axis).copied().unwrap_or(f64::NAN); // @allow(R2-semantic-default): c_lo/c_hi are [f64; 2] and axis is 0..2, so the read is always present
                                                              // @allow(R2-semantic-default): c_lo/c_hi are [f64; 2] and axis is 0..2, so both reads are always present
        let hi = c_hi.get(axis).copied().unwrap_or(f64::NAN); // @allow(R2-semantic-default): c_lo/c_hi are [f64; 2] and axis is 0..2, so the read is always present
        bound[axis] = ((lo - hi).abs() <= POINT_TOL).then(|| {
            let mid = 0.5 * (lo + hi);
            if mid.abs() <= POINT_TOL {
                0.0
            } else if (mid - 1.0).abs() <= POINT_TOL {
                1.0
            } else {
                mid
            }
        });
    }
    if bound.iter().all(Option::is_none) {
        stats.non_axis += 1;
        return;
    }
    let mut candidate = *uv;
    let mut duv = 0.0_f64;
    for (axis, value) in bound.iter().enumerate() {
        if let Some(bound) = value {
            let delta = (uv[axis] - bound).abs();
            duv = duv.max(delta);
            candidate[axis] = *bound;
        }
    }
    let span = (c_hi[0] - c_lo[0])
        .abs()
        .max((c_hi[1] - c_lo[1]).abs())
        .max(1.0);
    if duv > super::incidence::exact_uv_for_span(span) {
        stats.snap_refused += 1;
        return;
    }
    *uv = candidate;
    stats.snapped += 1;
    stats.duv_max = stats.duv_max.max(duv);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn snap_arc_endpoint(
    leaves: &[LeafSolid],
    key: (usize, u32),
    seed_id: super::float_trace::SeedId,
    uv: &mut [f64; 2],
    seeds: &[super::float_trace::EdgeFaceSeed],
    rep_of: &BTreeMap<super::float_trace::SeedId, usize>,
    members: &BTreeMap<usize, Vec<usize>>,
    cache: &mut BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>>,
    stats: &mut SeedConformity,
) {
    let Some(&representative) = rep_of.get(&seed_id) else {
        return;
    };
    let Some(group) = members.get(&representative) else {
        return;
    };
    for &index in group {
        let Some(seed) = seeds.get(index) else {
            continue;
        };
        if !seed.uv_incident.iter().any(|(face, _)| *face == key) {
            continue;
        }
        let Some((c_lo, c_hi)) =
            chart_edge_corners(leaves, key, seed.id.edge_lo, seed.id.edge_hi, cache)
        else {
            continue;
        };
        snap_endpoint_to_side(uv, c_lo, c_hi, stats);
        return;
    }
}

/// Builds the per-face arc lists from the trace, carrying the cross-operand
/// canonical identity and coordinate of every arc vertex.
///
/// The canonical identity of a seed endpoint is the seed's deterministic
/// ordinal; an interior point is `(arc ordinal, point index)`. All identities
/// live in the shared namespace [`super::nassemble::SHARED_ID_BASE`], so R6
/// welds them across operands. The canonical coordinate is evaluated once on
/// the pair's lower (canonical) face; seed endpoints use the seed's recorded
/// canonical model point, which is exactly the coordinate the two incident
/// authored faces of the edge share.
/// The largest point-to-chord distance an interior re-trace may keep from the
/// boundary-seeded arc it repeats, as a fraction of that arc's nearest segment
/// length (H-3: dimensionless; the measured chord sag between two independent
/// marches of one curve on ladder/02 leaf 3 face 314 is 9.0e-3 of the segment).
pub(super) const INTERIOR_RETRACE_RATIO: f64 = 5.0e-2;

/// Whether `arc` is an interior-seeded march of an open curve already traced
/// from its boundary seeds. Interior starts exist to find closed components;
/// one that ends at a boundary seed another, boundary-seeded arc of the same
/// pair also ends at lies on an open component, and every open component is
/// traced from its boundary seeds first. Keeping both puts the curve into the
/// arrangement twice: the two polylines interleave by chord sag, cut slivers,
/// and each copy flips the partner's side bit, so R4 meets an odd T3 cycle.
/// The geometry must agree too: every point of `arc` lies within
/// [`INTERIOR_RETRACE_RATIO`] of the local segment length of the anchored arc
/// on both faces. Returns the largest ratio seen when it drops.
pub(super) fn interior_retrace(
    ordinal: usize,
    arc: &super::float_trace::TraceArc,
    arcs: &[super::float_trace::TraceArc],
    anchors: &super::sliver_cell::Anchors,
) -> Option<f64> {
    if arc.start.is_some() || arc.closed || arc.unmatched {
        return None;
    }
    let end = arc.end?;
    let candidates = anchors.get(&(arc.pair.0, arc.pair.1, end))?;
    for &index in candidates {
        if index == ordinal {
            continue;
        }
        let Some(anchored) = arcs.get(index) else {
            // @allow(R2-silent-loss): an anchor index outside the arc list names no arc to compare; the candidate is skipped and the arc is kept
            continue;
        };
        if anchored.start.is_none() || anchored.unmatched || anchored.pair != arc.pair {
            continue;
        }
        let left = chord_ratio(&arc.left_points, &anchored.left_points);
        let right = chord_ratio(&arc.right_points, &anchored.right_points);
        // One curve when the polylines coincide on either face (see
        // `unmatched_retrace`).
        if let (Some(left), Some(right)) = (left, right) {
            let ratio = left.min(right);
            if ratio <= INTERIOR_RETRACE_RATIO {
                return Some(ratio);
            }
        }
        let ml = interior_retrace_mean_step_ratio(
            &arc.left_points,
            &anchored.left_points,
            INTERIOR_RETRACE_RATIO,
        );
        let mr = interior_retrace_mean_step_ratio(
            &arc.right_points,
            &anchored.right_points,
            INTERIOR_RETRACE_RATIO,
        );
        match (ml, mr) {
            (Some(a), Some(b)) => return Some(a.min(b)),
            (Some(one), None) | (None, Some(one)) => return Some(one),
            (None, None) => {}
        }
    }
    None
}

/// Whether `arc` is a march with no seed at either end (an interior start
/// that left the domain instead of closing) repeating an open curve already
/// traced between two seeds of the same pair. Interior starts exist to find
/// closed components, so an open one with no seed end that follows a seeded
/// arc is a re-trace: every point lies within [`INTERIOR_RETRACE_RATIO`] of
/// that arc on both faces, except one overshoot tail of at most one march
/// step past one of its ends (steering_rack m005: arc 168 on leaf 0 face 56
/// x leaf 2 face 6 starts on arc 167 and overshoots face 6 to v=1.013, then
/// meets face 56's border at no seed). Returns the largest ratio seen.
pub(super) fn unseeded_retrace(
    ordinal: usize,
    arc: &super::float_trace::TraceArc,
    arcs: &[super::float_trace::TraceArc],
) -> Option<f64> {
    if arc.start.is_some() || arc.end.is_some() || arc.closed {
        return None;
    }
    arcs.iter()
        .enumerate()
        .filter(|(index, anchored)| {
            *index != ordinal
                && anchored.pair == arc.pair
                && anchored.start.is_some()
                && anchored.end.is_some()
                && !anchored.unmatched
                && !anchored.closed
        })
        .find_map(|(_, anchored)| {
            [false, true].into_iter().find_map(|far_is_first| {
                let left = tail_chord_ratio(&arc.left_points, &anchored.left_points, far_is_first)?;
                let right =
                    tail_chord_ratio(&arc.right_points, &anchored.right_points, far_is_first)?;
                let ratio = left.max(right);
                (ratio <= INTERIOR_RETRACE_RATIO).then_some(ratio)
            })
        })
}

/// Whether an open march returns to the seed it started from while another
/// arc of the same pair leaves that seed: the march folded back on itself
/// (out along the other arc's curve and back), so it is no curve of its
/// own. A transverse intersection curve through a seed cannot come back to
/// that seed without closing (drivetrain m000 arc 10309: 49:135 x 50:33 out
/// 0.05 mm along arc 10310 and back to seed 49:74-82).
pub(super) fn folded_retrace(
    ordinal: usize,
    arc: &super::float_trace::TraceArc,
    arcs: &[super::float_trace::TraceArc],
) -> bool {
    let Some(seed) = arc.start else {
        return false;
    };
    // A point contact (a collapsed stub, `[first, first]`) also ends on its
    // start seed; only a march with an interior point folded.
    if arc.closed || arc.end != Some(seed) || arc.left_points.len() < 3 {
        return false;
    }
    arcs.iter().enumerate().any(|(index, other)| {
        index != ordinal
            && other.pair == arc.pair
            && other.start != other.end
            && (other.start == Some(seed) || other.end == Some(seed))
    })
}

/// One piece of an edge-side arc, point by point.
pub(super) struct EdgeArcPiece {
    left: Vec<[f64; 2]>,
    right: Vec<[f64; 2]>,
    canonical: Vec<[f64; 3]>,
    ids: Vec<u64>,
}

/// Splits an edge-side arc at the authored corners of its edge-side face
/// that lie on it strictly between its ends and carry a seed (a seed whose
/// uv on that face is the corner, with an identity and a uv on the host).
/// The arc point nearest each corner is replaced by the seed. One piece when
/// there is none, so every arc without such a corner keeps its path.
#[allow(clippy::too_many_arguments)]
pub(super) fn split_edge_arc_at_corners(
    leaves: &[LeafSolid],
    (host, partner): ((usize, u32), (usize, u32)),
    side: usize,
    arc: EdgeArcPiece,
    seeds: &[super::float_trace::EdgeFaceSeed],
    seeds_on_partner: Option<&[usize]>,
    seed_ids: &BTreeMap<super::float_trace::SeedId, u64>,
    seed_models: &BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    host_surface: Option<&SharedSurface>,
    vertex_ids: &BTreeMap<(usize, usize), u64>,
    vertex_points: &BTreeMap<(usize, usize), [f64; 3]>,
) -> Vec<EdgeArcPiece> {
    use truck_geometry::prelude::SearchNearestParameter;
    let count = arc.left.len();
    if count < 2
        || arc.right.len() != count
        || arc.canonical.len() != count
        || arc.ids.len() != count
    {
        return vec![arc];
    }
    let Some(partner_leaf) = leaves.get(partner.0) else {
        return vec![arc];
    };
    let Some(partner_face) = partner_leaf.boundary().faces().get(partner.1 as usize) else {
        return vec![arc];
    };
    let Some(corners) = authored_loop_uv(partner_leaf, FaceRef::new(partner.0, partner.1)) else {
        return vec![arc];
    };
    let (host_pts, edge): (&[[f64; 2]], &[[f64; 2]]) = if side == 1 {
        (&arc.left, &arc.right)
    } else {
        (&arc.right, &arc.left)
    };
    let (mut e_lo, mut e_hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in edge {
        e_lo[0] = e_lo[0].min(p[0]);
        e_lo[1] = e_lo[1].min(p[1]);
        e_hi[0] = e_hi[0].max(p[0]);
        e_hi[1] = e_hi[1].max(p[1]);
    }
    let near =
        |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() <= 1.0e-9 && (a[1] - b[1]).abs() <= 1.0e-9;
    #[derive(Clone, Copy)]
    struct CornerBreak {
        pos: f64,
        host_uv: [f64; 2],
        edge_uv: [f64; 2],
        identity: u64,
        model: [f64; 3],
    }
    let mut breaks: Vec<CornerBreak> = Vec::new();
    for (corner_idx, corner) in corners.into_iter().enumerate() {
        if corner[0] < e_lo[0] - 1.0e-8
            || corner[0] > e_hi[0] + 1.0e-8
            || corner[1] < e_lo[1] - 1.0e-8
            || corner[1] > e_hi[1] + 1.0e-8
        {
            continue;
        }
        if near(corner, edge[0]) || near(corner, edge[count - 1]) {
            continue;
        }
        // Locate the segment of `edge` carrying `corner` (within 1e-9 UV).
        let mut best_seg: Option<(usize, f64, f64)> = None;
        for seg in 0..(count - 1) {
            let gap = point_segment_gap_uv(corner, edge[seg], edge[seg + 1]);
            if gap <= 1.0e-9 && best_seg.is_none_or(|(_, _, bg)| gap < bg) {
                let da = [
                    edge[seg + 1][0] - edge[seg][0],
                    edge[seg + 1][1] - edge[seg][1],
                ];
                let len2 = da[0] * da[0] + da[1] * da[1];
                let t = if len2 > 0.0 {
                    (((corner[0] - edge[seg][0]) * da[0] + (corner[1] - edge[seg][1]) * da[1])
                        / len2)
                        .clamp(0.0, 1.0)
                } else {
                    0.0
                };
                best_seg = Some((seg, t, gap));
            }
        }
        let Some((seg, t, _)) = best_seg else {
            continue;
        };
        let check_seed = |seed: &super::float_trace::EdgeFaceSeed| {
            if !seed.uv_on(partner).is_some_and(|uv| near(uv, corner)) {
                return None;
            }
            let host_uv = seed.uv_on(host)?;
            Some((
                *seed_ids.get(&seed.id)?,
                *seed_models.get(&seed.id)?,
                host_uv,
            ))
        };
        let found = match seeds_on_partner {
            Some(indices) => indices
                .iter()
                .find_map(|&idx| seeds.get(idx).and_then(check_seed)),
            None => seeds.iter().find_map(check_seed),
        };
        let resolved = found.or_else(|| {
            // M3 multi-span carrier fallback: intermediate authored vertices along
            // a multi-span loft boundary have no interior seam edge and therefore
            // no `EdgeFaceSeed`, yet they still split consecutive authored edges
            // of `partner` so `table_edge_chord` can resolve each edge cleanly.
            let hs = host_surface?;
            let &v_idx = partner_face.loop_().get(corner_idx)?;
            let raw_pt = partner_leaf.boundary().vertices().get(v_idx)?;
            let identity = vertex_ids
                .get(&(partner.0, v_idx))
                .copied()
                .unwrap_or(((partner.0 as u64) << 32) | (v_idx as u64));
            let model = vertex_points
                .get(&(partner.0, v_idx))
                .copied()
                .unwrap_or(*raw_pt);
            let h0 = host_pts[seg];
            let h1 = host_pts[seg + 1];
            let hint = (h0[0] + t * (h1[0] - h0[0]), h0[1] + t * (h1[1] - h0[1]));
            let target = Point3::new(model[0], model[1], model[2]);
            let (u, v) = hs.search_nearest_parameter(target, Some(hint), 20)?;
            let img = hs.subs(u, v);
            let miss = ((img.x - model[0]).powi(2)
                + (img.y - model[1]).powi(2)
                + (img.z - model[2]).powi(2))
            .sqrt();
            let miss_tol = super::incidence::InputUncertainty::from_tau_in(1.0e-4) // H-3: corner projection bound
                .capped_by_feature(1.0e-4, 1.0e-4) // H-3: feature-scaled cap
                .max(same_point(&[model]));
            if miss > miss_tol {
                return None;
            }
            Some((identity, model, [u, v]))
        });
        let Some((identity, model, host_uv)) = resolved else {
            continue;
        };
        let pos = seg as f64 + t;
        if pos <= 1.0e-9 || pos >= (count - 1) as f64 - 1.0e-9 {
            continue;
        }
        if !breaks
            .iter()
            .any(|existing| (existing.pos - pos).abs() <= 1.0e-9 || near(existing.edge_uv, corner))
        {
            breaks.push(CornerBreak {
                pos,
                host_uv,
                edge_uv: corner,
                identity,
                model,
            });
        }
    }
    if breaks.is_empty() {
        return vec![arc];
    }
    breaks.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    let mut bounds: Vec<(f64, Option<CornerBreak>)> = vec![(0.0, None)];
    bounds.extend(breaks.iter().map(|item| (item.pos, Some(*item))));
    bounds.push(((count - 1) as f64, None));
    bounds
        .windows(2)
        .map(|pair| {
            let ((start_pos, start_c), (end_pos, end_c)) = (pair[0], pair[1]);
            let mut left = Vec::new();
            let mut right = Vec::new();
            let mut canonical = Vec::new();
            let mut ids = Vec::new();
            let push_corner = |c: CornerBreak,
                               left: &mut Vec<[f64; 2]>,
                               right: &mut Vec<[f64; 2]>,
                               canonical: &mut Vec<[f64; 3]>,
                               ids: &mut Vec<u64>| {
                if side == 1 {
                    left.push(c.host_uv);
                    right.push(c.edge_uv);
                } else {
                    left.push(c.edge_uv);
                    right.push(c.host_uv);
                }
                canonical.push(c.model);
                ids.push(c.identity);
            };
            if let Some(c) = start_c {
                push_corner(c, &mut left, &mut right, &mut canonical, &mut ids);
            } else {
                left.push(arc.left[0]);
                right.push(arc.right[0]);
                canonical.push(arc.canonical[0]);
                ids.push(arc.ids[0]);
            }
            for i in 1..(count - 1) {
                let p = i as f64;
                if p > start_pos + 1.0e-6 && p < end_pos - 1.0e-6 {
                    left.push(arc.left[i]);
                    right.push(arc.right[i]);
                    canonical.push(arc.canonical[i]);
                    ids.push(arc.ids[i]);
                }
            }
            if let Some(c) = end_c {
                push_corner(c, &mut left, &mut right, &mut canonical, &mut ids);
            } else {
                left.push(arc.left[count - 1]);
                right.push(arc.right[count - 1]);
                canonical.push(arc.canonical[count - 1]);
                ids.push(arc.ids[count - 1]);
            }
            EdgeArcPiece {
                left,
                right,
                canonical,
                ids,
            }
        })
        .collect()
}

/// The largest uv displacement from its start seed at which a march that
/// stopped without reaching a seed is a stub (one rounding-sized step, 1e-9
/// in corner_fl m007, before leaving the partner face at that same seed;
/// 4.7e-7 in drivetrain m015 arc 1503, 1.5e-6 mm, which split face 63's edge
/// at a phantom point next to seed 0x47d). 1e-6 uv is well under any real
/// march step (H_INIT = 0.05 mm).
pub(super) const STUB_MARCH_UV: f64 = 1.0e-6;

/// A march from a seed that stops at no seed after moving less than
/// [`STUB_MARCH_UV`] on both faces is a point contact at that seed: the curve
/// leaves the partner face there (the seed is a corner of it). As a march it
/// ends at a new arc point 3e-8 mm from the seed, which becomes a one-face
/// chord splitting the edge at a phantom point (corner_fl m007 arcs 4146,
/// 4171, 4429). It becomes a point arc at the seed (end = start, both points
/// the start), which the point-contact rule handles.
pub(super) fn collapse_stub_marches(arcs: &mut [super::float_trace::TraceArc]) {
    for arc in arcs.iter_mut() {
        if arc.closed || arc.end.is_some() || arc.start.is_none() {
            continue;
        }
        let stub = |points: &[[f64; 2]]| {
            points.first().is_some_and(|first| {
                points.iter().all(|point| {
                    (point[0] - first[0]).abs() <= STUB_MARCH_UV
                        && (point[1] - first[1]).abs() <= STUB_MARCH_UV
                })
            })
        };
        if !stub(&arc.left_points) || !stub(&arc.right_points) {
            continue;
        }
        let (Some(&left), Some(&right)) = (arc.left_points.first(), arc.right_points.first())
        else {
            continue;
        };
        arc.left_points = vec![left, left];
        arc.right_points = vec![right, right];
        arc.end = arc.start;
        arc.unmatched = false;
        arc.stop = "stub_point_contact";
        super::witness::event("cover", "stub_march_point_contact"); // @witness(cover.stub_march_point_contact)
    }
}

/// Truncates an unmatched march at the first seed of its own pair that it
/// passes. Both marches of one curve can miss the far seed: the partner
/// domain exit at an edge-edge crossing is not detected, so each runs on to
/// the next left-domain exit (track_rod: leaf 0 face 5 x leaf 1 face 18, arc 4
/// from seed (1,18-44) passes seed (1,19-45) and overshoots face 18 to
/// u=1.062; arc 5 does the same the other way). The true curve ends at the
/// passed seed. A seed counts when it lies on both faces of the arc pair and
/// within [`INTERIOR_RETRACE_RATIO`] of the same segment on both faces; the
/// truncated arc ends at that seed, matched, and a reversed copy of it is
/// then dropped by the coincident-endpoint rule.
pub(super) fn truncate_unmatched_at_seeds(
    arcs: &[super::float_trace::TraceArc],
    seeds: &[super::float_trace::EdgeFaceSeed],
    seed_ids: Option<&BTreeMap<super::float_trace::SeedId, u64>>,
) -> Vec<super::float_trace::TraceArc> {
    super::witness::event("ran", "truncate_unmatched_at_seeds"); // @witness(ran.truncate_unmatched_at_seeds)
                                                                 // An unmatched arc that a re-trace rule already drops against a
                                                                 // matched copy is left as it is, so the matched copy is the one kept.
    let anchors = super::sliver_cell::seeded_anchors(arcs);
    let mut out: Vec<super::float_trace::TraceArc> = arcs.to_vec();
    for (ordinal, arc) in out.iter_mut().enumerate() {
        if !arc.unmatched || arc.closed {
            continue;
        }
        if super::sliver_cell::retrace_drop(arc, arcs, &anchors).is_some()
            || unmatched_retrace(ordinal, arc, arcs, &anchors).is_some()
        {
            continue;
        }
        let Some(start) = arc.start else {
            continue;
        };
        let count = arc.left_points.len().min(arc.right_points.len());
        // With the identity table, "the start or a coincident twin of it" is
        // decided by identity, not by skipping the first segment: a one-step
        // march that overshoots a trimmed face (a triangle's diagonal, corner
        // m003 arc 369 passing seed (6,147-161) at 64% of its only step) is
        // truncated too.
        let start_id = seed_ids.and_then(|ids| ids.get(&start).copied());
        let first_segment = if start_id.is_some() { 0 } else { 1 };
        if count < if start_id.is_some() { 2 } else { 3 } {
            continue;
        }
        let mut best: Option<(f64, usize, super::float_trace::SeedId, [f64; 2], [f64; 2])> = None;
        for seed in seeds {
            if seed.id == start {
                continue;
            }
            if let (Some(ids), Some(start_id)) = (seed_ids, start_id) {
                if ids.get(&seed.id) == Some(&start_id) {
                    continue;
                }
            }
            let (Some(left_uv), Some(right_uv)) = (seed.uv_on(arc.pair.0), seed.uv_on(arc.pair.1))
            else {
                continue;
            };
            // Without identities, skip the arc's first segment: a seed there
            // is its own start or a coincident twin of it.
            for k in first_segment..count - 1 {
                let (Some(&a0), Some(&a1), Some(&b0), Some(&b1)) = (
                    arc.left_points.get(k),
                    arc.left_points.get(k + 1),
                    arc.right_points.get(k),
                    arc.right_points.get(k + 1),
                ) else {
                    continue;
                };
                let (Some((left_ratio, t)), Some((right_ratio, _))) = (
                    segment_ratio(left_uv, a0, a1),
                    segment_ratio(right_uv, b0, b1),
                ) else {
                    continue;
                };
                if left_ratio.max(right_ratio) > INTERIOR_RETRACE_RATIO {
                    continue;
                }
                let position = k as f64 + t;
                if best.is_none_or(|(current, ..)| position < current) {
                    best = Some((position, k, seed.id, left_uv, right_uv));
                }
            }
        }
        if let Some((_, k, seed, left_uv, right_uv)) = best {
            arc.left_points.truncate(k + 1);
            arc.right_points.truncate(k + 1);
            arc.left_points.push(left_uv);
            arc.right_points.push(right_uv);
            arc.end = Some(seed);
            arc.unmatched = false;
            arc.stop = "seed_truncated";
            super::witness::event("cover", "unmatched_truncated_at_seed"); // @witness(cover.unmatched_truncated_at_seed)
        }
    }
    out
}

/// The distance from `point` to segment `a b` as a fraction of its length,
/// with the segment parameter of the nearest point.
pub(super) fn segment_ratio(point: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Option<(f64, f64)> {
    let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    if length <= 0.0 {
        return None;
    }
    let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
        / (length * length))
        .clamp(0.0, 1.0);
    let dx = point[0] - a[0] - t * (b[0] - a[0]);
    let dy = point[1] - a[1] - t * (b[1] - a[1]);
    Some(((dx * dx + dy * dy).sqrt() / length, t))
}

/// Whether `arc` is an unmatched march back along an anchored arc of the same
/// pair. From a boundary seed the curve enters both domains in one direction;
/// a second arc leaving the far seed of an already-traced arc retraces it and,
/// missing the near seed by chord sag, overshoots the domain unmatched
/// (ladder/07 arc 213 against arc 214 on L0f1108 x L8f37: it leaves leaf 8
/// face 37 at u=1.0096, crossing the trim at a LOCAL vertex and leaving a
/// slit). `sliver_cell::retrace_drop` covers this case with an absolute
/// 1e-6 uv bound, below the chord sag of two coarse marches (~1e-4).
/// Every point must lie within [`INTERIOR_RETRACE_RATIO`] of the local
/// segment of the anchored arc, except a tail past the anchored arc's far end
/// no longer than its last segment (one march step of overshoot).
pub(super) fn unmatched_retrace(
    ordinal: usize,
    arc: &super::float_trace::TraceArc,
    arcs: &[super::float_trace::TraceArc],
    anchors: &super::sliver_cell::Anchors,
) -> Option<f64> {
    if !arc.unmatched || arc.closed {
        return None;
    }
    let start = arc.start?;
    let candidates = anchors.get(&(arc.pair.0, arc.pair.1, start))?;
    for &index in candidates {
        if index == ordinal {
            continue;
        }
        let Some(anchored) = arcs.get(index) else {
            // @allow(R2-silent-loss): an anchor index outside the arc list names no arc to compare; the candidate is skipped and the arc is kept
            continue;
        };
        if anchored.unmatched || anchored.pair != arc.pair {
            continue;
        }
        // The anchored arc's end at the shared seed; the other end is far.
        let far_is_first = if anchored.end == Some(start) {
            true
        } else if anchored.start == Some(start) {
            false
        } else {
            continue;
        };
        let left = tail_chord_ratio(&arc.left_points, &anchored.left_points, far_is_first);
        let right = tail_chord_ratio(&arc.right_points, &anchored.right_points, far_is_first);
        // Both marches lie on the same pair's intersection, and a face's
        // (u, v) is one model point: polylines that coincide on either face
        // are one curve. The other face can disagree by more where the curve
        // is ill-conditioned there (sidepod m000: leaf 1 face 1349 x leaf 15
        // face 138, a hook on face 1349 with ratio 6e-2 while face 138 agrees
        // to 7e-5). The overshoot tail must still pass on both faces.
        if let (Some(left), Some(right)) = (left, right) {
            let ratio = left.min(right);
            if ratio <= INTERIOR_RETRACE_RATIO {
                return Some(ratio);
            }
        }
    }
    None
}

/// Trims an allowed one-step overshoot tail past `anchored`'s far end,
/// returning the kept interior points (at least 2) or `None` if a tail point
/// overshoots by more than one march step.
pub(super) fn trim_overshoot_tail(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    far_is_first: bool,
) -> Option<Vec<[f64; 2]>> {
    let (far, near_far) = if far_is_first {
        (*anchored.first()?, *anchored.get(1)?)
    } else {
        (
            *anchored.last()?,
            *anchored.get(anchored.len().checked_sub(2)?)?,
        )
    };
    let anchored_step = ((far[0] - near_far[0]).powi(2) + (far[1] - near_far[1]).powi(2)).sqrt();
    if anchored_step <= 0.0 {
        return None;
    }
    // The overshoot is one step of the overshooting march; the anchored
    // arc's end segment can be shorter (its end was settled onto the seed:
    // ladder/07 arc 214, 7.66e-4 against the 8.35e-4 overshoot).
    let own_step = candidate
        .windows(2)
        .last()
        .and_then(|pair| Some((*pair.first()?, *pair.get(1)?)))
        .map(|(a, b)| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt())
        .unwrap_or(0.0); // @allow(R2-semantic-default): a one-point candidate has no step; the anchored step bounds the tail alone
    let step = anchored_step.max(own_step);
    let mut kept: Vec<[f64; 2]> = Vec::with_capacity(candidate.len());
    for point in candidate {
        // Beyond the far end: the projection onto the far segment's line
        // passes the far point.
        let along = (point[0] - far[0]) * (far[0] - near_far[0])
            + (point[1] - far[1]) * (far[1] - near_far[1]);
        if along > 0.0 {
            let gap = ((point[0] - far[0]).powi(2) + (point[1] - far[1]).powi(2)).sqrt();
            if gap > step {
                return None;
            }
            continue;
        }
        kept.push(*point);
    }
    (kept.len() >= 2).then_some(kept)
}

/// `chord_ratio` with an allowed overshoot tail: a point nearest the anchored
/// arc's far end, beyond it, counts as tail when within one last-segment
/// length of that end.
pub(super) fn tail_chord_ratio(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    far_is_first: bool,
) -> Option<f64> {
    let kept = trim_overshoot_tail(candidate, anchored, far_is_first)?;
    chord_ratio(&kept, anchored)
}

/// The largest distance from a point of `candidate` to the polyline
/// `anchored`, each divided by the length of the anchored segment it is
/// nearest to. `None` when the anchored polyline has no positive segment.
pub(super) fn chord_ratio(candidate: &[[f64; 2]], anchored: &[[f64; 2]]) -> Option<f64> {
    chord_ratio_up_to(candidate, anchored, f64::INFINITY)?.ok()
}

/// [`chord_ratio`], stopping once the running largest ratio exceeds `bound`:
/// `Ok(ratio)` (the same value) when it never does, `Err(())` when the ratio
/// is above `bound`, `None` when [`chord_ratio`] is `None`.
pub(super) fn chord_ratio_up_to(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    bound: f64,
) -> Option<Result<f64, ()>> {
    if candidate.is_empty() || anchored.len() < 2 {
        return None;
    }
    // No usable segment (each one skipped by `length <= 0.0` below): every
    // point finds none (the `best?` below).
    if anchored.windows(2).all(|segment| {
        let length = ((segment[1][0] - segment[0][0]).powi(2)
            + (segment[1][1] - segment[0][1]).powi(2))
        .sqrt();
        length <= 0.0
    }) {
        return None;
    }
    let finite = candidate
        .iter()
        .chain(anchored.iter())
        .all(|p| p[0].is_finite() && p[1].is_finite());
    if anchored.len() > 64 && finite {
        return Some(chunked_chord_ratio_up_to(candidate, anchored, bound));
    }
    scan_chord_ratio_up_to(candidate, anchored, bound)
}

/// The scan form of [`chord_ratio_up_to`] (every anchored segment for every
/// point; the reference of the chunked form).
pub(super) fn scan_chord_ratio_up_to(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    bound: f64,
) -> Option<Result<f64, ()>> {
    let mut largest: f64 = 0.0; // H-3: initial largest ratio
    for point in candidate {
        let mut best: Option<(f64, f64)> = None;
        for segment in anchored.windows(2) {
            let (Some(a), Some(b)) = (segment.first(), segment.get(1)) else {
                // @allow(R2-silent-loss): windows(2) always yields two points; the else is unreachable
                continue;
            };
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if length <= 0.0 {
                continue;
            }
            let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
                / (length * length))
                .clamp(0.0, 1.0);
            let dx = point[0] - a[0] - t * (b[0] - a[0]);
            let dy = point[1] - a[1] - t * (b[1] - a[1]);
            let distance = (dx * dx + dy * dy).sqrt();
            if best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, length));
            }
        }
        let (distance, length) = best?;
        largest = largest.max(distance / length);
        if largest > bound {
            return Some(Err(()));
        }
    }
    Some(Ok(largest))
}

/// [`chord_ratio_up_to`] for a long anchored polyline with finite points and
/// at least one segment of positive length: each point's nearest segment is
/// the first (lowest index) of least distance, as the scan finds it,
/// searched by chunks of segments in order of their box's distance. A chunk
/// is passed over only when its box is farther than the best distance by
/// 1e-9 x (1 + the coordinate scale), far beyond the rounding of either
/// distance, so it holds no segment the scan would pick.
pub(super) fn chunked_chord_ratio_up_to(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    bound: f64,
) -> Result<f64, ()> {
    const CHUNK: usize = 32;
    let max_uv = candidate
        .iter()
        .chain(anchored.iter())
        .flat_map(|p| p.iter())
        .filter(|x| x.is_finite())
        .fold(0.0_f64, |acc, x| acc.max(x.abs()));
    let mut uv_lo = [f64::INFINITY; 2];
    let mut uv_hi = [f64::NEG_INFINITY; 2];
    for p in candidate.iter().chain(anchored.iter()) {
        if p[0].is_finite() && p[1].is_finite() {
            uv_lo[0] = uv_lo[0].min(p[0]);
            uv_lo[1] = uv_lo[1].min(p[1]);
            uv_hi[0] = uv_hi[0].max(p[0]);
            uv_hi[1] = uv_hi[1].max(p[1]);
        }
    }
    let uv_span = if uv_lo[0].is_finite() {
        (uv_hi[0] - uv_lo[0]).max(uv_hi[1] - uv_lo[1]).max(1.0)
    } else {
        1.0
    };
    let margin = super::incidence::BroadPhasePad::from_band_and_arith(
        1.0e-9 * uv_span, // H-3: dimensionless UV chunk padding ratio
        super::incidence::ArithmeticBound::of_magnitude(max_uv),
    )
    .as_f64();
    let segments = anchored.len() - 1;
    let chunks: Vec<(usize, usize, [f64; 4])> = (0..segments)
        .step_by(CHUNK)
        .map(|start| {
            let end = (start + CHUNK).min(segments);
            let mut b = [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ];
            for p in &anchored[start..=end] {
                b = [
                    b[0].min(p[0]),
                    b[1].max(p[0]),
                    b[2].min(p[1]),
                    b[3].max(p[1]),
                ];
            }
            (start, end, b)
        })
        .collect();
    let mut hint_seg: usize = 0;
    let mut largest: f64 = 0.0; // H-3: initial largest ratio
    for point in candidate {
        // (distance, segment index, length): the least distance, then the
        // lowest index - the scan's strict `<` keeps the first.
        let mut best: (f64, usize, f64) = (f64::INFINITY, usize::MAX, 0.0);
        // Seed `best` from the previous point's nearest segment and its
        // immediate neighbours so the chunk scan skips distant chunks without
        // sorting or taking square roots on them.
        let h_lo = hint_seg.saturating_sub(1);
        let h_hi = (hint_seg + 2).min(segments);
        for index in h_lo..h_hi {
            let (a, b) = (anchored[index], anchored[index + 1]);
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if length <= 0.0 {
                continue;
            }
            let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
                / (length * length))
                .clamp(0.0, 1.0);
            let dx = point[0] - a[0] - t * (b[0] - a[0]);
            let dy = point[1] - a[1] - t * (b[1] - a[1]);
            let distance = (dx * dx + dy * dy).sqrt();
            if distance < best.0 || (distance == best.0 && index < best.1) {
                best = (distance, index, length);
            }
        }
        let mut limit2 = if best.1 != usize::MAX {
            let lim = best.0 + margin;
            lim * lim
        } else {
            f64::INFINITY
        };
        for &(start, end, b) in &chunks {
            let dx = (b[0] - point[0]).max(point[0] - b[1]).max(0.0);
            let dy = (b[2] - point[1]).max(point[1] - b[3]).max(0.0);
            if best.1 != usize::MAX && dx * dx + dy * dy > limit2 {
                continue;
            }
            for index in start..end {
                let (a, b) = (anchored[index], anchored[index + 1]);
                let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                if length <= 0.0 {
                    continue;
                }
                let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
                    / (length * length))
                    .clamp(0.0, 1.0);
                let dx = point[0] - a[0] - t * (b[0] - a[0]);
                let dy = point[1] - a[1] - t * (b[1] - a[1]);
                let distance = (dx * dx + dy * dy).sqrt();
                if distance < best.0 || (distance == best.0 && index < best.1) {
                    best = (distance, index, length);
                    let lim = best.0 + margin;
                    limit2 = lim * lim;
                }
            }
        }
        if best.1 != usize::MAX {
            hint_seg = best.1;
        }
        largest = largest.max(best.0 / best.2);
        if largest > bound {
            return Err(());
        }
    }
    Ok(largest)
}

/// Dimensionless retrace check for two marches of the SAME curve between
/// identical canonical endpoints `(pair, id_a, id_b)` when adaptive step
/// refinement at a multi-span bend shrinks a single segment of `anchored`
/// far below the curve's typical step size (making raw `d / local_seg` spike
/// even when the two polylines agree within `1e-4` of total arc length).
/// Requires BOTH global Hausdorff proximity (`max_d <= 5e-3 * arc_len`) AND
/// `d / max(anch_seg, cand_seg, mean_seg) <= bound` at every point.
pub(super) fn coincident_retrace_mean_step_ratio(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    bound: f64,
) -> Option<f64> {
    if candidate.len() < 2 || anchored.len() < 2 {
        return None;
    }
    let mut arc_len = 0.0_f64;
    let mut pos_segs = 0usize;
    for seg in anchored.windows(2) {
        let l = ((seg[1][0] - seg[0][0]).powi(2) + (seg[1][1] - seg[0][1]).powi(2)).sqrt();
        if l > 0.0 && l.is_finite() {
            arc_len += l;
            pos_segs += 1;
        }
    }
    if !(arc_len > 0.0) || pos_segs == 0 {
        return None;
    }
    let mean_seg = arc_len / pos_segs as f64;
    let max_global = 5.0e-3 * arc_len;
    let mut largest_ratio = 0.0_f64;
    let n = candidate.len();
    for (ci, point) in candidate.iter().enumerate() {
        let prev_l = if ci > 0 {
            let p = candidate[ci - 1];
            ((point[0] - p[0]).powi(2) + (point[1] - p[1]).powi(2)).sqrt()
        } else {
            0.0
        };
        let next_l = if ci + 1 < n {
            let q = candidate[ci + 1];
            ((q[0] - point[0]).powi(2) + (q[1] - point[1]).powi(2)).sqrt()
        } else {
            0.0
        };
        let cand_step = prev_l.max(next_l);
        let mut best: Option<(f64, f64)> = None;
        for seg in anchored.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if length <= 0.0 {
                continue;
            }
            let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
                / (length * length))
                .clamp(0.0, 1.0);
            let dx = point[0] - a[0] - t * (b[0] - a[0]);
            let dy = point[1] - a[1] - t * (b[1] - a[1]);
            let distance = (dx * dx + dy * dy).sqrt();
            if best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, length));
            }
        }
        let (distance, length) = best?;
        if distance > max_global {
            return None;
        }
        let denom = length.max(cand_step).max(mean_seg);
        let ratio = distance / denom;
        if ratio > bound {
            return None;
        }
        largest_ratio = largest_ratio.max(ratio);
    }
    Some(largest_ratio)
}

/// Dimensionless retrace check for an interior-seeded open march (`arc.start == None`)
/// that exits at the same boundary seed as a boundary-seeded `anchored` curve of the
/// same face pair. On long multi-span curves (`mean_seg ~ 1e-3`), two independent
/// marches of the same curve agree to `~1e-7` almost everywhere but can differ by
/// `0.1..0.35` of a single step at isolated knot-seam bends (`f1/engine_cover_core`
/// `(0, 48) x (18, 0)` arcs `697..704` vs `695`). Requires:
/// - global Hausdorff proximity `distance <= 5e-3 * arc_len` at every point,
/// - peak step ratio `distance / max(anch_seg, cand_seg, mean_seg) <= 0.5` at every point,
/// - at least 95% of points within `bound` (`INTERIOR_RETRACE_RATIO`, or all points when `< 20`).
pub(super) fn interior_retrace_mean_step_ratio(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    bound: f64,
) -> Option<f64> {
    if candidate.len() < 2 || anchored.len() < 2 {
        return None;
    }
    let mut arc_len = 0.0_f64;
    let mut pos_segs = 0usize;
    for seg in anchored.windows(2) {
        let l = ((seg[1][0] - seg[0][0]).powi(2) + (seg[1][1] - seg[0][1]).powi(2)).sqrt();
        if l > 0.0 && l.is_finite() {
            arc_len += l;
            pos_segs += 1;
        }
    }
    if !(arc_len > 0.0) || pos_segs == 0 {
        return None;
    }
    let mean_seg = arc_len / pos_segs as f64;
    let max_global = 5.0e-3 * arc_len;
    let peak_bound = bound.max(0.5);
    let n = candidate.len();
    let max_outliers = n / 20;
    let mut outliers = 0usize;
    let mut largest_inlier = 0.0_f64;
    let seg_count = anchored.len() - 1;
    let mut hint: usize = 0;
    for (ci, point) in candidate.iter().enumerate() {
        let prev_l = if ci > 0 {
            let p = candidate[ci - 1];
            ((point[0] - p[0]).powi(2) + (point[1] - p[1]).powi(2)).sqrt()
        } else {
            0.0
        };
        let next_l = if ci + 1 < n {
            let q = candidate[ci + 1];
            ((q[0] - point[0]).powi(2) + (q[1] - point[1]).powi(2)).sqrt()
        } else {
            0.0
        };
        let cand_step = prev_l.max(next_l);
        let seg_dist = |idx: usize| -> Option<(f64, f64)> {
            let (a, b) = (anchored[idx], anchored[idx + 1]);
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if length <= 0.0 {
                return None;
            }
            let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
                / (length * length))
                .clamp(0.0, 1.0);
            let dx = point[0] - a[0] - t * (b[0] - a[0]);
            let dy = point[1] - a[1] - t * (b[1] - a[1]);
            Some(((dx * dx + dy * dy).sqrt(), length))
        };
        // Fast local window around the previous point's nearest segment; fall back
        // to full scan whenever the local best exceeds the inlier threshold.
        let mut best: Option<(f64, f64, usize)> = None;
        let lo = hint.saturating_sub(4);
        let hi = (hint + 5).min(seg_count);
        for idx in lo..hi {
            if let Some((d, l)) = seg_dist(idx) {
                if best.is_none_or(|(bd, _, _)| d < bd) {
                    best = Some((d, l, idx));
                }
            }
        }
        let need_full = match best {
            Some((d, l, _)) => {
                let denom = l.max(cand_step).max(mean_seg);
                d > max_global || d / denom > bound
            }
            None => true,
        };
        if need_full {
            for idx in 0..seg_count {
                if idx >= lo && idx < hi {
                    continue;
                }
                if let Some((d, l)) = seg_dist(idx) {
                    if best.is_none_or(|(bd, _, _)| d < bd) {
                        best = Some((d, l, idx));
                    }
                }
            }
        }
        let (distance, length, best_idx) = best?;
        hint = best_idx;
        if distance > max_global {
            return None;
        }
        let denom = length.max(cand_step).max(mean_seg);
        let ratio = distance / denom;
        if ratio > peak_bound {
            return None;
        }
        if ratio > bound {
            outliers += 1;
            if outliers > max_outliers {
                return None;
            }
        } else {
            largest_inlier = largest_inlier.max(ratio);
        }
    }
    Some(largest_inlier)
}

/// The authored loop segment of `face` a uv point lies on (within 1e-9 in
/// uv): its edge `(leaf, lo, hi)`, the segment's two uvs, and the unit uv
/// direction into the face from it.
/// Whether a uv loop runs counter-clockwise (positive signed area).
fn loop_uv_ccw(loop_uv: &[[f64; 2]]) -> bool {
    let n = loop_uv.len();
    let twice_area: f64 = (0..n)
        .map(|k| {
            let (a, b) = (loop_uv[k], loop_uv[(k + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    twice_area > 0.0
}

/// The unit normal into a loop's interior from a segment with unit direction
/// `(dx, dy)`: on the left of a counter-clockwise loop, the right of a
/// clockwise one. This holds on every segment of a non-convex loop, where a
/// step toward the loop's centroid can point out of it.
fn left_or_right_normal(ccw: bool, dx: f64, dy: f64) -> [f64; 2] {
    if ccw {
        [-dy, dx]
    } else {
        [dy, -dx]
    }
}

/// One authored loop segment on a face's boundary in UV, with its edge id
/// and unit UV inward direction.
#[derive(Clone, Copy, Debug)]
pub(super) struct BorderSegment {
    pub(super) edge: (usize, usize, usize),
    pub(super) a: [f64; 2],
    pub(super) b: [f64; 2],
    pub(super) inward: [f64; 2],
}

fn face_uv_tol(leaf: &LeafSolid, face: u32) -> f64 {
    let span = leaf
        .boundary()
        .faces()
        .get(face as usize)
        .and_then(|f| f.net())
        .map(|net| {
            let dom = UvDomain::from_slices(net.knots_u(), net.knots_v());
            (dom.u[1] - dom.u[0]).abs().max((dom.v[1] - dom.v[0]).abs())
        })
        .unwrap_or(1.0);
    super::incidence::exact_uv_for_span(span)
}

fn face_border_segments(leaf: &LeafSolid, face: (usize, u32)) -> Option<(Vec<BorderSegment>, f64)> {
    let loop_ = leaf.boundary().faces().get(face.1 as usize)?.loop_();
    let loop_uv = authored_loop_uv(leaf, FaceRef::new(face.0, face.1))?;
    let count = loop_.len();
    if count < 3 || loop_uv.len() != count {
        return None;
    }
    let ccw = loop_uv_ccw(&loop_uv);
    let mut segments = Vec::with_capacity(count);
    for index in 0..count {
        let next = (index + 1) % count;
        let (a, b) = (loop_uv[index], loop_uv[next]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = (dx * dx + dy * dy).sqrt();
        if !(length > 0.0) {
            continue;
        }
        let inward = left_or_right_normal(ccw, dx / length, dy / length);
        let (lo, hi) = (loop_[index], loop_[next]);
        segments.push(BorderSegment {
            edge: (face.0, lo.min(hi), lo.max(hi)),
            a,
            b,
            inward,
        });
    }
    if segments.is_empty() {
        return None;
    }
    Some((segments, face_uv_tol(leaf, face.1)))
}

fn pick_border_segment_with_tol(
    segments: &[BorderSegment],
    uv_tol: f64,
    uv: [f64; 2],
    adj_uv: Option<[f64; 2]>,
) -> Option<BorderSegment> {
    let arc_dir = adj_uv.and_then(|adj| {
        let dx = adj[0] - uv[0];
        let dy = adj[1] - uv[1];
        let len = dx.hypot(dy);
        (len > 0.0).then_some([dx / len, dy / len])
    });
    let mut best: Option<((u8, u8, f64, f64), BorderSegment)> = None;
    for &seg in segments {
        let gap = point_segment_gap_uv(uv, seg.a, seg.b);
        if gap > uv_tol {
            continue;
        }
        let key = if let (Some(adj), Some(ad)) = (adj_uv, arc_dir) {
            let adj_gap = point_segment_gap_uv(adj, seg.a, seg.b);
            let sdx = seg.b[0] - seg.a[0];
            let sdy = seg.b[1] - seg.a[1];
            let slen = sdx.hypot(sdy);
            let abs_dot = if slen > 0.0 {
                ((sdx / slen) * ad[0] + (sdy / slen) * ad[1]).abs()
            } else {
                0.0
            };
            (
                u8::from(adj_gap > uv_tol),
                u8::from(abs_dot < 0.9),
                adj_gap,
                gap,
            )
        } else {
            (0, 0, gap, gap)
        };
        if best.is_none_or(|(best_key, _)| {
            (key.0, key.1).cmp(&(best_key.0, best_key.1)) == std::cmp::Ordering::Less
                || ((key.0, key.1) == (best_key.0, best_key.1)
                    && (key.2.total_cmp(&best_key.2) == std::cmp::Ordering::Less
                        || (key.2.total_cmp(&best_key.2) == std::cmp::Ordering::Equal
                            && key.3.total_cmp(&best_key.3) == std::cmp::Ordering::Less)))
        }) {
            best = Some((key, seg));
        }
    }
    best.map(|(_, seg)| seg)
}

pub(super) fn border_segment_at(
    leaf: &LeafSolid,
    face: (usize, u32),
    uv: [f64; 2],
) -> Option<((usize, usize, usize), [f64; 2], [f64; 2], [f64; 2])> {
    border_segment_along(leaf, face, uv, None)
}

fn border_segment_along(
    leaf: &LeafSolid,
    face: (usize, u32),
    uv: [f64; 2],
    adj_uv: Option<[f64; 2]>,
) -> Option<((usize, usize, usize), [f64; 2], [f64; 2], [f64; 2])> {
    let (segments, uv_tol) = face_border_segments(leaf, face)?;
    let seg = pick_border_segment_with_tol(&segments, uv_tol, uv, adj_uv)?;
    Some((seg.edge, seg.a, seg.b, seg.inward))
}

/// The face of `edge.0` across authored edge `edge` from `face`, with that
/// edge's two uvs on it and the unit uv direction into it.
pub(super) fn face_across_edge(
    leaf: &LeafSolid,
    face: u32,
    edge: (usize, usize, usize),
) -> Option<(u32, [f64; 2], [f64; 2], [f64; 2])> {
    let faces = leaf.boundary().faces();
    let (other, segment) = faces.iter().enumerate().find_map(|(index, candidate)| {
        if index as u32 == face {
            return None;
        }
        let loop_ = candidate.loop_();
        let count = loop_.len();
        (0..count)
            .find(|&k| {
                let (a, b) = (loop_[k], loop_[(k + 1) % count]);
                a.min(b) == edge.1 && a.max(b) == edge.2
            })
            .map(|k| (index as u32, k))
    })?;
    let loop_uv = authored_loop_uv(leaf, FaceRef::new(edge.0, other))?;
    let count = loop_uv.len();
    let (a, b) = (*loop_uv.get(segment)?, *loop_uv.get((segment + 1) % count)?);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = (dx * dx + dy * dy).sqrt();
    if !(length > 0.0) {
        return None;
    }
    let inward = left_or_right_normal(loop_uv_ccw(&loop_uv), dx / length, dy / length);
    Some((other, a, b, inward))
}

/// The outcome of the four-face test at one station of a shared edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SharedEdgeStation {
    /// The two leaves' face pairs alternate around the edge: each leaf's
    /// boundary separates the other leaf's two faces there.
    Cross,
    /// Each leaf's two faces lie in one sector of the other leaf's pair.
    Touch,
    /// A direction could not be formed, or two directions coincide in angle
    /// (tangent faces): no decision.
    Ambiguous,
}

/// A point of a shared edge where the four-face outcome changes (a third
/// surface pair's transversal curve meets the edge there).
#[derive(Clone, Copy, Debug)]
pub(super) struct SharedEdgeSwitch {
    /// The station before it.
    station: usize,
    /// Its model point (exactly on the edge: face A evaluated on its border).
    model: [f64; 3],
    /// Its uv on face A, face B, A's face across, B's face across.
    uv: [[f64; 2]; 4],
    /// Across faces `(A_across, B_across)` at this switch.
    across: [(usize, u32); 2],
    /// Authored edge ids `(A_edge, B_edge)` at this switch.
    edges: [(usize, usize, usize); 2],
}

/// Output of [`shared_edge_stations`] over a `both_border` arc.
pub(super) struct SharedEdgeStations {
    pub(super) stations: Vec<SharedEdgeStation>,
    pub(super) station_across: Vec<[(usize, u32); 2]>,
    pub(super) switches: Vec<SharedEdgeSwitch>,
}

/// An arc on the border of BOTH its faces lies on authored edges of each
/// face's leaf (two leaves sharing a boundary curve). Around the shared
/// curve meet four faces: the arc's two faces and, per leaf, the face across
/// its edge. In the plane normal to the curve each face leaves in one
/// direction (its uv stepped inward from the edge). The other leaf's
/// side bit differs between a leaf's two faces iff exactly one of the other
/// leaf's two directions lies between them: the cyclic order alternates
/// leaf/other/leaf/other. That needs no face orientation, and it is symmetric:
/// when the leaves cross, both leaves' bits flip across their edges.
/// Resolves each station against its own authored border segment so multi-
/// segment rims (e.g. subdivided circles or O-grid caps) match cleanly across
/// all segments, and returns per-station outcomes, across faces, and switches.
#[allow(clippy::too_many_arguments)]
pub(super) fn shared_edge_stations(
    leaves: &[LeafSolid],
    surfaces: &mut BTreeMap<(usize, u32), SharedSurface>,
    pair: ((usize, u32), (usize, u32)),
    left: &[[f64; 2]],
    right: &[[f64; 2]],
    canonical: &[[f64; 3]],
) -> Option<SharedEdgeStations> {
    use truck_geometry::prelude::SearchNearestParameter;
    let count = canonical.len();
    if count < 2 || left.len() != count || right.len() != count {
        return None;
    }
    #[derive(Clone, Copy)]
    struct AcrossSegment {
        face: (usize, u32),
        a: [f64; 2],
        b: [f64; 2],
        inward: [f64; 2],
    }
    let mid = count / 2;
    let leaf_a = leaves.get(pair.0 .0)?;
    let leaf_b = leaves.get(pair.1 .0)?;
    let (segs_0, uv_tol_0) = face_border_segments(leaf_a, pair.0)?;
    let (segs_1, uv_tol_1) = face_border_segments(leaf_b, pair.1)?;

    let resolve_side = |leaf: &LeafSolid,
                        face: (usize, u32),
                        segs: &[BorderSegment],
                        uv_tol: f64,
                        points: &[[f64; 2]]|
     -> Option<(
        Vec<BorderSegment>,
        BTreeMap<(usize, usize, usize), AcrossSegment>,
        Vec<AcrossSegment>,
    )> {
        let mut across_map: BTreeMap<(usize, usize, usize), Option<AcrossSegment>> =
            BTreeMap::new();
        let mut lookup_across = |edge: (usize, usize, usize)| -> Option<AcrossSegment> {
            *across_map.entry(edge).or_insert_with(|| {
                face_across_edge(leaf, face.1, edge).map(|(other, a, b, inward)| AcrossSegment {
                    face: (face.0, other),
                    a,
                    b,
                    inward,
                })
            })
        };
        let adj_of = |idx: usize| {
            (idx + 1 < count)
                .then(|| points[idx + 1])
                .or_else(|| (idx > 0).then(|| points[idx - 1]))
        };
        let mid_seg = pick_border_segment_with_tol(segs, uv_tol, points[mid], adj_of(mid))?;
        let _ = lookup_across(mid_seg.edge)?;
        let mut station_segs = Vec::with_capacity(count);
        let mut valid_across: BTreeMap<(usize, usize, usize), AcrossSegment> = BTreeMap::new();
        let mut unique_across: Vec<AcrossSegment> = Vec::new();
        let mut seen_across: BTreeSet<((usize, u32), [u64; 4])> = BTreeSet::new();
        for idx in 0..count {
            let picked = pick_border_segment_with_tol(segs, uv_tol, points[idx], adj_of(idx))
                .filter(|s| lookup_across(s.edge).is_some())
                .unwrap_or(mid_seg);
            if let Some(ac) = lookup_across(picked.edge) {
                valid_across.insert(picked.edge, ac);
                let key = (
                    ac.face,
                    [
                        ac.a[0].to_bits(),
                        ac.a[1].to_bits(),
                        ac.b[0].to_bits(),
                        ac.b[1].to_bits(),
                    ],
                );
                if seen_across.insert(key) {
                    unique_across.push(ac);
                }
            }
            station_segs.push(picked);
        }
        Some((station_segs, valid_across, unique_across))
    };

    let (station_segs_0, across_map_0, unique_across_0) =
        resolve_side(leaf_a, pair.0, &segs_0, uv_tol_0, left)?;
    let (station_segs_1, across_map_1, unique_across_1) =
        resolve_side(leaf_b, pair.1, &segs_1, uv_tol_1, right)?;
    let mid_across = [
        across_map_0.get(&station_segs_0[mid].edge)?.face,
        across_map_1.get(&station_segs_1[mid].edge)?.face,
    ];

    let mut needed_faces: BTreeSet<(usize, u32)> = BTreeSet::new();
    needed_faces.insert(pair.0);
    needed_faces.insert(pair.1);
    for ac in unique_across_0.iter().chain(unique_across_1.iter()) {
        needed_faces.insert(ac.face);
    }
    for key in needed_faces {
        if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
            let leaf = leaves.get(key.0)?;
            if let Ok(found) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                slot.insert(found.surface);
            }
        }
    }
    let (s0, s1) = (surfaces.get(&pair.0)?, surfaces.get(&pair.1)?);
    let direction_on = |surface: &SharedSurface,
                        uv: [f64; 2],
                        inward: [f64; 2],
                        tangent: truck_base::cgmath64::Vector3|
     -> Option<truck_base::cgmath64::Vector3> {
        let dom = surface.domain();
        let du = (dom.u[1] - dom.u[0]).abs();
        let dv = (dom.v[1] - dom.v[0]).abs();
        let span_dir = (du * inward[0]).hypot(dv * inward[1]);
        let step = if span_dir > 0.0 {
            super::incidence::SAMPLE_SAG * span_dir
        } else {
            super::incidence::SAMPLE_SAG
        };
        let base = surface.subs(uv[0], uv[1]);
        let probe = surface.subs(uv[0] + step * inward[0], uv[1] + step * inward[1]);
        let d = probe - base;
        let d = d - tangent * d.dot(tangent);
        let length = d.magnitude();
        let min_len =
            super::incidence::exact_at(&[[base.x, base.y, base.z]]) * super::incidence::SAMPLE_SAG;
        (length.is_finite() && length > min_len).then(|| d / length)
    };
    let uv_tol_of = |surface: &SharedSurface| -> f64 {
        let dom = surface.domain();
        let span = (dom.u[1] - dom.u[0]).abs().max((dom.v[1] - dom.v[0]).abs());
        (super::incidence::SAME_POINT * span).max(super::incidence::exact_uv_for_span(span))
    };
    let invert_on_segment = |surface: &SharedSurface,
                             a: [f64; 2],
                             b: [f64; 2],
                             target: Point3,
                             previous: Option<[f64; 2]>|
     -> Option<[f64; 2]> {
        let target_arr = [target.x, target.y, target.z];
        let point_tol = super::incidence::same_point(&[target_arr]);
        let uv_tol = uv_tol_of(surface);
        let accept = |hint: (f64, f64)| -> Option<[f64; 2]> {
            let (u, v) = surface.search_nearest_parameter(target, Some(hint), 30)?;
            let on_point = (surface.subs(u, v) - target).magnitude() <= point_tol;
            let on_segment = point_segment_gap_uv([u, v], a, b) <= uv_tol;
            (on_point && on_segment).then_some([u, v])
        };
        if let Some(found) = previous.and_then(|p| accept((p[0], p[1]))) {
            return Some(found);
        }
        let mut samples = [(0.0_f64, (0.0_f64, 0.0_f64)); 11];
        let mut max_step2 = 0.0_f64;
        let mut prev_pt: Option<Point3> = None;
        for (k, slot) in samples.iter_mut().enumerate() {
            let s = k as f64 / 10.0;
            let u = a[0] + s * (b[0] - a[0]);
            let v = a[1] + s * (b[1] - a[1]);
            let pt = surface.subs(u, v);
            if let Some(pp) = prev_pt {
                let d = pt - pp;
                max_step2 = max_step2.max(d.x * d.x + d.y * d.y + d.z * d.z);
            }
            prev_pt = Some(pt);
            let dt = pt - target;
            *slot = (dt.x * dt.x + dt.y * dt.y + dt.z * dt.z, (u, v));
        }
        samples.sort_by(|x, y| x.0.total_cmp(&y.0));
        let reach = (4.0 * max_step2.sqrt() + point_tol).powi(2);
        if samples[0].0 > reach {
            return None;
        }
        samples.iter().take(3).find_map(|&(_, hint)| accept(hint))
    };
    let invert_across = |side: usize,
                         seg: BorderSegment,
                         target: Point3,
                         previous: Option<((usize, u32), [f64; 2])>|
     -> Option<(AcrossSegment, [f64; 2])> {
        let (across_map, unique_across) = if side == 0 {
            (&across_map_0, &unique_across_0)
        } else {
            (&across_map_1, &unique_across_1)
        };
        if let Some(&primary) = across_map.get(&seg.edge) {
            if let Some(q_surf) = surfaces.get(&primary.face) {
                let prev = previous.filter(|p| p.0 == primary.face).map(|p| p.1);
                if let Some(uv) = invert_on_segment(q_surf, primary.a, primary.b, target, prev) {
                    return Some((primary, uv));
                }
            }
        }
        for &alt in unique_across {
            if let Some(q_surf) = surfaces.get(&alt.face) {
                let prev = previous.filter(|p| p.0 == alt.face).map(|p| p.1);
                if let Some(uv) = invert_on_segment(q_surf, alt.a, alt.b, target, prev) {
                    return Some((alt, uv));
                }
            }
        }
        None
    };
    // The four-face outcome at one point of E: `uv_a`, `uv_b` are the point
    // on the two arc faces, `hints` the previous `(across_face, uv)`.
    let evaluate = |origin: Point3,
                    tangent: truck_base::cgmath64::Vector3,
                    uv_a: [f64; 2],
                    seg_a: BorderSegment,
                    uv_b: [f64; 2],
                    seg_b: BorderSegment,
                    hints: &mut [Option<((usize, u32), [f64; 2])>; 2],
                    trace: Option<usize>|
     -> Option<(SharedEdgeStation, [(usize, u32); 2])> {
        let mut dirs = Vec::with_capacity(4);
        let mut across_here = mid_across;
        for (side, (uv, seg)) in [(uv_a, seg_a), (uv_b, seg_b)].into_iter().enumerate() {
            let surface = if side == 0 { s0 } else { s1 };
            dirs.push((side, direction_on(surface, uv, seg.inward, tangent)?));
            let (ac, found) = invert_across(side, seg, origin, hints[side])?;
            hints[side] = Some((ac.face, found));
            across_here[side] = ac.face;
            let q = surfaces.get(&ac.face)?;
            dirs.push((side, direction_on(q, found, ac.inward, tangent)?));
        }
        let e1 = dirs[0].1;
        let e2 = tangent.cross(e1);
        let mut angles: Vec<(f64, usize)> = dirs
            .iter()
            .map(|(side, d)| (d.dot(e2).atan2(d.dot(e1)), *side))
            .collect();
        angles.sort_by(|a, b| a.0.total_cmp(&b.0));
        let gap_min = (0..4)
            .map(|k| {
                let next = if k == 3 {
                    angles[0].0 + std::f64::consts::TAU
                } else {
                    angles[k + 1].0
                };
                next - angles[k].0
            })
            .fold(f64::INFINITY, f64::min);
        let alternates = (0..4).all(|k| angles[k].1 != angles[(k + 1) % 4].1);
        if let Some(index) = trace {
            if super::diag::face("LOOK_BB_ANGLES", pair.0 .0, pair.0 .1)
                && super::diag::face("LOOK_BB_ANGLES", pair.1 .0, pair.1 .1)
            {
                let raw: Vec<(usize, f64)> = dirs
                    .iter()
                    .map(|(side, d)| (*side, d.dot(e2).atan2(d.dot(e1)).to_degrees()))
                    .collect();
                eprintln!(
                    "BBANGLE {pair:?} i={index} [A,QA,B,QB]={raw:.4?} gap_min={gap_min:.3e} alt={alternates}"
                );
            }
        }
        if !(gap_min > 1.0e-6) {
            return Some((SharedEdgeStation::Ambiguous, across_here));
        }
        let outcome = if alternates {
            SharedEdgeStation::Cross
        } else {
            SharedEdgeStation::Touch
        };
        Some((outcome, across_here))
    };
    let tangent_at = |i: usize, j: usize| -> Option<truck_base::cgmath64::Vector3> {
        let (p, q) = (canonical[i], canonical[j]);
        let t = truck_base::cgmath64::Vector3::new(q[0] - p[0], q[1] - p[1], q[2] - p[2]);
        let length = t.magnitude();
        (length > 0.0).then(|| t / length)
    };
    let mut hints: [Option<((usize, u32), [f64; 2])>; 2] = [None, None];
    let mut stations = vec![SharedEdgeStation::Ambiguous; count];
    let mut station_across = vec![mid_across; count];
    let mut station_hints = Vec::with_capacity(count);
    for index in 0..count {
        let evaluated = (|| -> Option<(SharedEdgeStation, [(usize, u32); 2])> {
            let tangent = tangent_at(index.saturating_sub(1), (index + 1).min(count - 1))?;
            let c = canonical[index];
            let origin = Point3::new(c[0], c[1], c[2]);
            evaluate(
                origin,
                tangent,
                left[index],
                station_segs_0[index],
                right[index],
                station_segs_1[index],
                &mut hints,
                Some(index),
            )
        })();
        if let Some((station, across_here)) = evaluated {
            stations[index] = station;
            station_across[index] = across_here;
        }
        station_hints.push(hints);
    }
    // Switch points: between two consecutive decided interior stations that
    // disagree, the point of E where the outcome changes, by bisection along
    // the arc face A's border uv (a point of E exactly). The face B uv is its
    // verified inversion on B's own border segment.
    let mut switches: Vec<SharedEdgeSwitch> = Vec::new();
    for index in 1..count.saturating_sub(2) {
        let (here, there) = (stations[index], stations[index + 1]);
        if here == SharedEdgeStation::Ambiguous
            || there == SharedEdgeStation::Ambiguous
            || here == there
        {
            continue;
        }
        let found = (|| -> Option<SharedEdgeSwitch> {
            let tangent = tangent_at(index, index + 1)?;
            let mut local = station_hints[index];
            let (mut lo, mut hi) = (0.0f64, 1.0f64);
            let mut best: Option<(
                Point3,
                [f64; 2],
                [f64; 2],
                [Option<((usize, u32), [f64; 2])>; 2],
                [(usize, u32); 2],
                [(usize, usize, usize); 2],
            )> = None;
            let seg_a0 = station_segs_0[index];
            let seg_a1 = station_segs_0[index + 1];
            let seg_b0 = station_segs_1[index];
            let seg_b1 = station_segs_1[index + 1];
            for _ in 0..42 {
                let t = 0.5 * (lo + hi);
                let uv_a = [
                    left[index][0] + t * (left[index + 1][0] - left[index][0]),
                    left[index][1] + t * (left[index + 1][1] - left[index][1]),
                ];
                let seg_a =
                    pick_border_segment_with_tol(&segs_0, uv_tol_0, uv_a, Some(left[index + 1]))
                        .unwrap_or(if t <= 0.5 { seg_a0 } else { seg_a1 });
                let origin = s0.subs(uv_a[0], uv_a[1]);
                let hint_b = [
                    right[index][0] + t * (right[index + 1][0] - right[index][0]),
                    right[index][1] + t * (right[index + 1][1] - right[index][1]),
                ];
                let uv_b = invert_on_segment(s1, seg_b0.a, seg_b0.b, origin, Some(hint_b))
                    .or_else(|| {
                        (seg_b1.edge != seg_b0.edge)
                            .then(|| {
                                invert_on_segment(s1, seg_b1.a, seg_b1.b, origin, Some(hint_b))
                            })
                            .flatten()
                    })?;
                let seg_b =
                    pick_border_segment_with_tol(&segs_1, uv_tol_1, uv_b, Some(right[index + 1]))
                        .unwrap_or(if t <= 0.5 { seg_b0 } else { seg_b1 });
                let (outcome, across_here) =
                    evaluate(origin, tangent, uv_a, seg_a, uv_b, seg_b, &mut local, None)?;
                if outcome == SharedEdgeStation::Ambiguous {
                    break;
                }
                if outcome == here {
                    lo = t;
                } else {
                    hi = t;
                }
                best = Some((
                    origin,
                    uv_a,
                    uv_b,
                    local,
                    across_here,
                    [seg_a.edge, seg_b.edge],
                ));
            }
            let (origin, uv_a, uv_b, across_uv, across_here, edges) = best?;
            Some(SharedEdgeSwitch {
                station: index,
                model: [origin.x, origin.y, origin.z],
                uv: [uv_a, uv_b, across_uv[0]?.1, across_uv[1]?.1],
                across: across_here,
                edges,
            })
        })();
        super::witness::event_if("cover", "shared_edge_switch_unresolved", found.is_none()); // @witness(cover.shared_edge_switch_unresolved)
        if let Some(switch) = found {
            switches.push(switch);
        }
    }
    Some(SharedEdgeStations {
        stations,
        station_across,
        switches,
    })
}

/// The uv on segment [a, b] of a face whose image is `target`: 65 samples
/// along the segment, then golden section; verified to the model-scaled identity band.
pub(super) fn invert_on_uv_segment(
    surface: &SharedSurface,
    a: [f64; 2],
    b: [f64; 2],
    target: [f64; 3],
) -> Option<[f64; 2]> {
    let at = |t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
    let gap = |t: f64| {
        let uv = at(t);
        let p = surface.subs(uv[0], uv[1]);
        (p.x - target[0]).powi(2) + (p.y - target[1]).powi(2) + (p.z - target[2]).powi(2)
    };
    let samples = 64usize;
    let step = 1.0 / samples as f64;
    let best = super::incidence::first_least_sample(samples, gap);
    let (mut lo, mut hi) = ((best - step).max(0.0), (best + step).min(1.0));
    (lo, hi) = super::incidence::golden_section(lo, hi, 90, &gap);
    let t = 0.5 * (lo + hi);
    let tol = super::incidence::same_point(&[target]);
    (gap(t).sqrt() <= tol).then(|| at(t))
}

/// Position of a model point along a polyline: (arc length to its nearest
/// point, distance to it).
pub(super) fn polyline_position(points: &[[f64; 3]], p: [f64; 3]) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    let mut walked = 0.0;
    for w in points.windows(2) {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
        let length2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        let length = length2.sqrt();
        let r = [p[0] - w[0][0], p[1] - w[0][1], p[2] - w[0][2]];
        let t = if length2 > 0.0 {
            ((r[0] * d[0] + r[1] * d[1] + r[2] * d[2]) / length2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let gap =
            ((r[0] - t * d[0]).powi(2) + (r[1] - t * d[1]).powi(2) + (r[2] - t * d[2]).powi(2))
                .sqrt();
        if best.is_none_or(|(_, g)| gap < g) {
            best = Some((walked + t * length, gap));
        }
        walked += length;
    }
    best
}

fn stretch_cumulative_lengths(points: &[[f64; 3]]) -> Vec<f64> {
    let mut station_s = Vec::with_capacity(points.len());
    let mut walked = 0.0;
    for (index, point) in points.iter().enumerate() {
        if index > 0 {
            walked += dist3(points[index - 1], *point);
        }
        station_s.push(walked);
    }
    station_s
}

fn span_cross_or_touch(
    cross: &[Option<bool>],
    station_s: &[f64],
    lo: f64,
    hi: f64,
    min_cell_span: f64,
) -> (bool, bool) {
    let count = cross.len();
    let mut inside: Vec<Option<bool>> = (1..count.saturating_sub(1))
        .filter(|&i| station_s[i] > lo + min_cell_span && station_s[i] < hi - min_cell_span)
        .map(|i| cross[i])
        .collect();
    if inside.is_empty() {
        let mid = 0.5 * (lo + hi);
        if let Some(i) = (1..count.saturating_sub(1)).min_by(|&i, &j| {
            (station_s[i] - mid)
                .abs()
                .total_cmp(&(station_s[j] - mid).abs())
        }) {
            inside.push(cross[i]);
        }
    }
    (
        inside.iter().any(|c| *c == Some(false)),
        inside.iter().any(|c| *c == Some(true)),
    )
}

fn chained_shared_edge_crosses(
    stretches: &[&super::identity_table::SharedEdgeStretch],
    a: [f64; 3],
    b: [f64; 3],
    on_stretch: f64,
    min_cell_span: f64,
) -> bool {
    let chord = dist3(a, b);
    if !(chord > min_cell_span) || stretches.len() < 2 {
        return false;
    }
    let dir = [
        (b[0] - a[0]) / chord,
        (b[1] - a[1]) / chord,
        (b[2] - a[2]) / chord,
    ];
    let proj =
        |p: [f64; 3]| (p[0] - a[0]) * dir[0] + (p[1] - a[1]) * dir[1] + (p[2] - a[2]) * dir[2];
    let gap_tol = on_stretch.max(0.05 * chord);
    let max_walked = 1.5 * chord + on_stretch;

    let mut cum_s = Vec::with_capacity(stretches.len());
    let mut totals = Vec::with_capacity(stretches.len());
    for stretch in stretches {
        let s = stretch_cumulative_lengths(&stretch.points);
        let total = s.last().copied().unwrap_or(0.0);
        cum_s.push(s);
        totals.push(total);
    }

    // Queue entries: `(last_idx, used_mask, curr_exit_pt, walked, any_cross)`
    let mut queue: Vec<(usize, u64, [f64; 3], f64, bool)> = Vec::new();
    for (idx, stretch) in stretches.iter().enumerate() {
        if idx >= 64 {
            break;
        }
        let Some((sa, ga)) = polyline_position(&stretch.points, a) else {
            continue;
        };
        if ga > on_stretch {
            continue;
        }
        let total = totals[idx];
        for (end_idx, end_s) in [(0usize, 0.0), (stretch.points.len() - 1, total)] {
            let exit_pt = stretch.points[end_idx];
            let span = (sa - end_s).abs();
            let p_exit = proj(exit_pt);
            if span <= min_cell_span || p_exit <= min_cell_span || p_exit >= chord - min_cell_span {
                continue;
            }
            let (has_touch, has_cross) = span_cross_or_touch(
                &stretch.cross,
                &cum_s[idx],
                sa.min(end_s),
                sa.max(end_s),
                min_cell_span,
            );
            if !has_touch && span <= max_walked {
                queue.push((idx, 1u64 << idx, exit_pt, span, has_cross));
            }
        }
    }

    let mut head = 0usize;
    while head < queue.len() {
        let (last_idx, used, curr_exit, walked, any_cross) = queue[head];
        head += 1;
        let depth = used.count_ones();
        let p_curr = proj(curr_exit);
        for (next_idx, next_stretch) in stretches.iter().enumerate() {
            if next_idx >= 64 || (used & (1u64 << next_idx)) != 0 {
                continue;
            }
            let total = totals[next_idx];
            let last_pt_idx = next_stretch.points.len() - 1;
            let ends = [(0usize, 0.0), (last_pt_idx, total)];
            for (entry_idx, entry_s) in ends {
                let entry_pt = next_stretch.points[entry_idx];
                let gap = dist3(curr_exit, entry_pt);
                if gap > gap_tol || proj(entry_pt) < p_curr - on_stretch {
                    continue;
                }
                if let Some((sb, gb)) = polyline_position(&next_stretch.points, b) {
                    let tail_span = (sb - entry_s).abs();
                    if gb <= on_stretch && tail_span > min_cell_span {
                        let (has_touch, has_cross) = span_cross_or_touch(
                            &next_stretch.cross,
                            &cum_s[next_idx],
                            entry_s.min(sb),
                            entry_s.max(sb),
                            min_cell_span,
                        );
                        if !has_touch
                            && (any_cross || has_cross)
                            && walked + gap + tail_span <= max_walked
                        {
                            return true;
                        }
                    }
                }
                if depth < 4 {
                    let exit_idx = if entry_idx == 0 { last_pt_idx } else { 0usize };
                    let next_exit = next_stretch.points[exit_idx];
                    let p_next = proj(next_exit);
                    if total > min_cell_span
                        && p_next > p_curr + min_cell_span
                        && p_next < chord - min_cell_span
                        && walked + gap + total <= max_walked
                    {
                        let (has_touch, has_cross) = span_cross_or_touch(
                            &next_stretch.cross,
                            &cum_s[next_idx],
                            0.0,
                            total,
                            min_cell_span,
                        );
                        if !has_touch {
                            queue.push((
                                next_idx,
                                used | (1u64 << next_idx),
                                next_exit,
                                walked + gap + total,
                                any_cross || has_cross,
                            ));
                        }
                    }
                }
            }
        }
        let _ = last_idx;
    }
    false
}

/// A boundary 1-cell from `a` to `b` on a face with shared-edge stretches:
/// the other leaf whose bit it flips, when both ends lie on one stretch
/// (1e-3 mm: the stretch is a polyline of exact points, its chords sag) and
/// every decided station strictly inside the cell's span (the corner
/// stations excluded; the nearest interior station when none falls inside)
/// is a crossing. Any touching station there, on any stretch, means no flip.
pub(super) fn shared_edge_flip(
    stretches: &[super::identity_table::SharedEdgeStretch],
    a: [f64; 3],
    b: [f64; 3],
) -> crate::boolean::nary::LeafSet {
    // The run predicate's chord tolerance (`incidence::SAMPLE_SAG`,
    // never tighter than the band at the ends), not a constant of its own.
    let on_stretch = super::incidence::InputUncertainty::from_tau_in(super::incidence::SAMPLE_SAG)
        .capped_by_feature(super::incidence::SAMPLE_SAG, 1.0e-3) // H-3: bounded stretch tolerance
        .max(super::incidence::band_between(a, b));
    let min_cell_span = super::incidence::exact_at(&[a, b]);
    let mut crossing = crate::boolean::nary::LeafSet::new();
    let mut touching = crate::boolean::nary::LeafSet::new();
    let mut candidates = crate::boolean::nary::LeafSet::new();
    for stretch in stretches {
        let count = stretch.points.len();
        if count < 3 || stretch.cross.len() != count {
            continue;
        }
        candidates.insert(stretch.other_leaf);
        let (Some((sa, ga)), Some((sb, gb))) = (
            polyline_position(&stretch.points, a),
            polyline_position(&stretch.points, b),
        ) else {
            continue;
        };
        if ga > on_stretch || gb > on_stretch || (sa - sb).abs() <= min_cell_span {
            continue;
        }
        let (lo, hi) = (sa.min(sb), sa.max(sb));
        let station_s = stretch_cumulative_lengths(&stretch.points);
        let (has_touch, has_cross) =
            span_cross_or_touch(&stretch.cross, &station_s, lo, hi, min_cell_span);
        if has_touch {
            touching.insert(stretch.other_leaf);
        } else if has_cross {
            crossing.insert(stretch.other_leaf);
        }
    }
    for leaf in candidates.iter() {
        if crossing.contains(leaf) || touching.contains(leaf) {
            continue;
        }
        let leaf_stretches: Vec<&super::identity_table::SharedEdgeStretch> = stretches
            .iter()
            .filter(|s| {
                s.other_leaf == leaf && s.points.len() >= 3 && s.cross.len() == s.points.len()
            })
            .collect();
        if chained_shared_edge_crosses(&leaf_stretches, a, b, on_stretch, min_cell_span) {
            crossing.insert(leaf);
        }
    }
    let mixed = !touching.is_empty() && !crossing.is_empty();
    super::witness::event_if("cover", "shared_edge_cell_mixed", mixed); // @witness(cover.shared_edge_cell_mixed)
    let mut out = crate::boolean::nary::LeafSet::new();
    for leaf in crossing.iter() {
        if !touching.contains(leaf) {
            out.insert(leaf);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
/// Per face of the other leaf: the boundary 1-cells (unordered identity
/// pairs) along an authored edge E that the host's chords split, with every
/// host leaf whose bit flips across that cell.
pub(in crate::boolean) type EdgeTraceCells =
    BTreeMap<(usize, u32), BTreeMap<(u64, u64), crate::boolean::nary::LeafSet>>;

/// Which sides of `face`'s chart (`0 = u_min, 1 = u_max, 2 = v_min,
/// 3 = v_max`) map to a single model point: a loft apex's pole.
fn collapsed_sides(leaves: &[LeafSolid], face: (usize, u32), domain: UvDomain) -> [bool; 4] {
    let Some(surface) = leaves
        .get(face.0)
        .and_then(|leaf| face_surface(leaf, FaceRef::new(face.0, face.1)).ok())
        .map(|found| found.surface)
    else {
        return [false; 4];
    };
    let at = |u: f64, v: f64| surface.subs(u, v);
    let ([u0, u1], [v0, v1]) = (domain.u, domain.v);
    let (um, vm) = (0.5 * (u0 + u1), 0.5 * (v0 + v1));
    let side = |a: Point3, b: Point3, c: Point3| {
        let tol = (1.0e-12 // H-3: collapsed-side model ratio
            * super::incidence::current_model_extent()
                .unwrap_or(1.0)
                .max(1.0e-12)) // H-3: non-zero extent floor
        .max(
            super::incidence::ArithmeticBound::of_coords(&[
                [a.x, a.y, a.z],
                [b.x, b.y, b.z],
                [c.x, c.y, c.z],
            ])
            .as_f64(),
        );
        (a - b).magnitude() <= tol && (a - c).magnitude() <= tol
    };
    [
        side(at(u0, v0), at(u0, v1), at(u0, vm)),
        side(at(u1, v0), at(u1, v1), at(u1, vm)),
        side(at(u0, v0), at(u1, v0), at(um, v0)),
        side(at(u0, v1), at(u1, v1), at(um, v1)),
    ]
}

/// Whether `uv` lies (within `tol`) on one of the `collapsed` sides.
fn on_collapsed_side(domain: UvDomain, collapsed: [bool; 4], uv: [f64; 2], tol: f64) -> bool {
    let near = [
        (uv[0] - domain.u[0]).abs(),
        (uv[0] - domain.u[1]).abs(),
        (uv[1] - domain.v[0]).abs(),
        (uv[1] - domain.v[1]).abs(),
    ];
    (0..4).any(|side| collapsed[side] && near[side] <= tol)
}

/// Whether a two-point arc that lies on a side of `face` in uv runs along
/// that side: its ends lie on a curved side whatever the arc does between
/// them (a plane 1e-5 inside a cylinder's rim meets the cap in a straight
/// chord whose ends are rim points). The side's midpoint must not be
/// certified off the `other` face's surface. Longer arcs are decided by their
/// points.
fn border_meets_partner(
    surfaces: &BTreeMap<(usize, u32), SharedSurface>,
    incidence: &super::incidence::Incidence,
    face: (usize, u32),
    points: &[[f64; 2]],
    other: (usize, u32),
) -> bool {
    if points.len() != 2 {
        return true;
    }
    let Some(surface) = surfaces
        .get(&face)
        .or_else(|| incidence.region(face).map(|r| r.surface()))
    else {
        return true;
    };
    let Some(region) = incidence.region(other) else {
        return true;
    };
    let p = surface.subs(
        0.5 * (points[0][0] + points[1][0]),
        0.5 * (points[0][1] + points[1][1]),
    );
    let p = [p.x, p.y, p.z];
    let band = super::incidence::same_point(&[p]);
    !matches!(
        region.certified_on_surface(p, band),
        Some((super::enclosure::Decision::Off { .. }, _))
    )
}

fn border_chain_for_grazing(
    leaves: &[LeafSolid],
    face: (usize, u32),
    points: &[[f64; 2]],
) -> Option<Vec<BorderSegment>> {
    let leaf = leaves.get(face.0)?;
    let (segments, _) = face_border_segments(leaf, face)?;
    let dom = face_uv_domain(leaves, face);
    let dom_u = (dom.u[1] - dom.u[0]).abs().max(1.0e-12); // H-3: non-zero UV domain span floor
    let dom_v = (dom.v[1] - dom.v[0]).abs().max(1.0e-12); // H-3: non-zero UV domain span floor
    let norm = |p: [f64; 2]| [p[0] / dom_u, p[1] / dom_v];
    let along_span: f64 = points
        .windows(2)
        .map(|w| {
            let a = norm(w[0]);
            let b = norm(w[1]);
            (b[0] - a[0]).hypot(b[1] - a[1])
        })
        .sum();
    if !(along_span > 0.0) {
        return None;
    }
    let norm_segments: Vec<BorderSegment> = segments
        .iter()
        .map(|s| BorderSegment {
            edge: s.edge,
            a: norm(s.a),
            b: norm(s.b),
            inward: s.inward,
        })
        .collect();
    let unit_dir = |s: &BorderSegment| -> [f64; 2] {
        let dx = s.b[0] - s.a[0];
        let dy = s.b[1] - s.a[1];
        let l = dx.hypot(dy);
        [dx / l, dy / l]
    };
    const MAX_NORM_UV_GAP: f64 = 1.0e-4; // H-3: dimensionless fraction of UV domain
    const MAX_PERP_TO_ALONG: f64 = 1.0e-2; // H-3: dimensionless grazing run aspect ratio
    let mut perp_max = 0.0_f64;
    let mut ref_dir: Option<[f64; 2]> = None;
    let mut ref_origin: Option<[f64; 2]> = None;
    for (idx, &pt) in points.iter().enumerate() {
        let np = norm(pt);
        let adj = (idx + 1 < points.len())
            .then(|| norm(points[idx + 1]))
            .or_else(|| (idx > 0).then(|| norm(points[idx - 1])));
        let seg = pick_border_segment_with_tol(&norm_segments, MAX_NORM_UV_GAP, np, adj)?;
        perp_max = perp_max.max(point_segment_gap_uv(np, seg.a, seg.b));
        let dir = unit_dir(&seg);
        if let (Some(rd), Some(ro)) = (ref_dir, ref_origin) {
            if dir[0] * rd[0] + dir[1] * rd[1] < 0.999 {
                return None;
            }
            let perp_a = ((seg.a[0] - ro[0]) * (-rd[1]) + (seg.a[1] - ro[1]) * rd[0]).abs();
            let perp_b = ((seg.b[0] - ro[0]) * (-rd[1]) + (seg.b[1] - ro[1]) * rd[0]).abs();
            if perp_a > MAX_NORM_UV_GAP || perp_b > MAX_NORM_UV_GAP {
                return None;
            }
        } else {
            ref_dir = Some(dir);
            ref_origin = Some(seg.a);
        }
    }
    if perp_max > MAX_NORM_UV_GAP || perp_max > MAX_PERP_TO_ALONG * along_span {
        return None;
    }
    let (rd, ro) = (ref_dir?, ref_origin?);
    let chain: Vec<BorderSegment> = segments
        .into_iter()
        .zip(norm_segments.iter())
        .filter(|(_, ns)| {
            let dir = unit_dir(ns);
            let aligned = dir[0] * rd[0] + dir[1] * rd[1] >= 0.999;
            let perp_a = ((ns.a[0] - ro[0]) * (-rd[1]) + (ns.a[1] - ro[1]) * rd[0]).abs();
            let perp_b = ((ns.b[0] - ro[0]) * (-rd[1]) + (ns.b[1] - ro[1]) * rd[0]).abs();
            aligned && perp_a <= MAX_NORM_UV_GAP && perp_b <= MAX_NORM_UV_GAP
        })
        .map(|(orig, _)| orig)
        .collect();
    (!chain.is_empty()).then_some(chain)
}

fn project_onto_border_chain(
    surface: &SharedSurface,
    chain: &[BorderSegment],
    hint_uv: [f64; 2],
    target: Point3,
) -> Option<([f64; 2], Point3)> {
    let mut ranked: Vec<(f64, &BorderSegment)> = chain
        .iter()
        .map(|seg| (point_segment_gap_uv(hint_uv, seg.a, seg.b), seg))
        .collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<(f64, [f64; 2], Point3)> = None;
    for &(_, seg) in ranked.iter().take(2) {
        let dx = seg.b[0] - seg.a[0];
        let dy = seg.b[1] - seg.a[1];
        let len2 = dx * dx + dy * dy;
        if !(len2 > 0.0) {
            continue;
        }
        let t0 =
            (((hint_uv[0] - seg.a[0]) * dx + (hint_uv[1] - seg.a[1]) * dy) / len2).clamp(0.0, 1.0);
        let at = |t: f64| [seg.a[0] + t * dx, seg.a[1] + t * dy];
        let gap = |t: f64| {
            let uv = at(t);
            let p = surface.subs(uv[0], uv[1]);
            (p - target).magnitude2()
        };
        let lo = (t0 - 0.15).max(0.0);
        let hi = (t0 + 0.15).min(1.0);
        let (a, b) = super::incidence::golden_section(lo, hi, 55, &gap);
        let t = 0.5 * (a + b);
        let uv = at(t);
        let pt = surface.subs(uv[0], uv[1]);
        let d2 = (pt - target).magnitude2();
        if d2.is_finite() && best.is_none_or(|(best_d2, _, _)| d2 < best_d2) {
            best = Some((d2, uv, pt));
        }
    }
    best.map(|(_, uv, pt)| (uv, pt))
}

/// Detects an arc along a tangent grazing rim whose two faces share an
/// authored boundary curve to `exact_at` while 1-ULP radial jitter pushed the
/// traced intersection slightly off the border by curvature amplification
/// `O(sqrt(2 * R * eps))`. Projects the points onto both border chains so
/// downstream `shared_edge_stations` treats it identically to `both_border`.
fn grazing_tangent_rim_on_borders(
    leaves: &[LeafSolid],
    surfaces: &mut BTreeMap<(usize, u32), SharedSurface>,
    pair: ((usize, u32), (usize, u32)),
    left: &[[f64; 2]],
    right: &[[f64; 2]],
    canonical: &[[f64; 3]],
) -> Option<(Vec<[f64; 2]>, Vec<[f64; 2]>, Vec<[f64; 3]>)> {
    use truck_geometry::prelude::ParametricSurface3D;
    let count = canonical.len();
    if count < 2 || left.len() != count || right.len() != count {
        return None;
    }
    let left_chain = border_chain_for_grazing(leaves, pair.0, left)?;
    let right_chain = border_chain_for_grazing(leaves, pair.1, right)?;
    for key in [pair.0, pair.1] {
        if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
            let leaf = leaves.get(key.0)?;
            if let Ok(found) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                slot.insert(found.surface);
            }
        }
    }
    let (proj_left, proj_right, proj_canonical, mid_proj) = {
        let s_l = surfaces.get(&pair.0)?;
        let s_r = surfaces.get(&pair.1)?;
        const TANGENT_SIN_TOL: f64 = 1.0e-3; // H-3: dimensionless sine of normal angle
        let normals_tangent = |uv_l: [f64; 2], uv_r: [f64; 2]| -> bool {
            let nl = s_l.normal(uv_l[0], uv_l[1]);
            let nr = s_r.normal(uv_r[0], uv_r[1]);
            let sin_a = nl.cross(nr).magnitude();
            sin_a.is_finite() && sin_a <= TANGENT_SIN_TOL
        };
        for (&uv_l, &uv_r) in left.iter().zip(right.iter()) {
            if !normals_tangent(uv_l, uv_r) {
                return None;
            }
        }
        let extent = super::incidence::current_model_extent()
            .unwrap_or_else(|| super::incidence::local_span(canonical));
        let verify_and_project = |uv_l: [f64; 2],
                                  uv_r: [f64; 2],
                                  c: [f64; 3]|
         -> Option<([f64; 2], [f64; 2], [f64; 3])> {
            let c_pt = Point3::new(c[0], c[1], c[2]);
            let (uv_l_b, p_l) = project_onto_border_chain(s_l, &left_chain, uv_l, c_pt)?;
            let (uv_r_b, p_r) = project_onto_border_chain(s_r, &right_chain, uv_r, p_l)?;
            let p_l_arr = [p_l.x, p_l.y, p_l.z];
            let p_r_arr = [p_r.x, p_r.y, p_r.z];
            let exact = super::incidence::exact_at(&[c, p_l_arr, p_r_arr]);
            if (p_l - p_r).magnitude() > exact {
                return None;
            }
            if !normals_tangent(uv_l_b, uv_r_b) {
                return None;
            }
            let grazing_bound = (10.0 * (2.0 * extent * exact).sqrt())
                .min(super::incidence::SAMPLE_SAG * extent)
                .max(exact);
            let arc_l = s_l.subs(uv_l[0], uv_l[1]);
            let arc_r = s_r.subs(uv_r[0], uv_r[1]);
            if (arc_l - p_l).magnitude() > grazing_bound
                || (arc_r - p_r).magnitude() > grazing_bound
            {
                return None;
            }
            Some((uv_l_b, uv_r_b, p_l_arr))
        };
        let mid_proj = if count == 2 {
            let mid_l = [
                0.5 * (left[0][0] + left[1][0]),
                0.5 * (left[0][1] + left[1][1]),
            ];
            let mid_r = [
                0.5 * (right[0][0] + right[1][0]),
                0.5 * (right[0][1] + right[1][1]),
            ];
            if !normals_tangent(mid_l, mid_r) {
                return None;
            }
            let mid_c = s_l.subs(mid_l[0], mid_l[1]);
            Some(verify_and_project(
                mid_l,
                mid_r,
                [mid_c.x, mid_c.y, mid_c.z],
            )?)
        } else {
            None
        };
        let mut proj_left = Vec::with_capacity(count);
        let mut proj_right = Vec::with_capacity(count);
        let mut proj_canonical = Vec::with_capacity(count);
        for k in 0..count {
            let (uv_l_b, uv_r_b, p_l_arr) = verify_and_project(left[k], right[k], canonical[k])?;
            proj_left.push(uv_l_b);
            proj_right.push(uv_r_b);
            proj_canonical.push(p_l_arr);
        }
        (proj_left, proj_right, proj_canonical, mid_proj)
    };
    // Only collapse a grazing near-border arc when the projected border chain
    // itself is a true four-face crossing (not Touch/Ambiguous, where
    // dropping the interior arc would erase a sub-band tangent overlap).
    let stations = if let Some((mid_uv_l, mid_uv_r, mid_p)) = mid_proj {
        let lp3 = [proj_left[0], mid_uv_l, proj_left[1]];
        let rp3 = [proj_right[0], mid_uv_r, proj_right[1]];
        let cp3 = [proj_canonical[0], mid_p, proj_canonical[1]];
        shared_edge_stations(leaves, surfaces, pair, &lp3, &rp3, &cp3)?.stations
    } else {
        shared_edge_stations(
            leaves,
            surfaces,
            pair,
            &proj_left,
            &proj_right,
            &proj_canonical,
        )?
        .stations
    };
    let interior = if stations.len() >= 3 {
        &stations[1..stations.len() - 1]
    } else {
        &stations[..]
    };
    if !interior.contains(&SharedEdgeStation::Cross) || interior.contains(&SharedEdgeStation::Touch)
    {
        return None;
    }
    Some((proj_left, proj_right, proj_canonical))
}

/// Detects an arc hugging the border of ONE tangent face while that face
/// moves strictly to one side of its partner inward from the border (e.g. a
/// cone's lateral wall tangent to a sphere along its cap rim). Such an arc
/// records a pure one-sided boundary tangency with no transversal crossing.
fn is_one_sided_grazing_tangent_rim(
    leaves: &[LeafSolid],
    surfaces: &mut BTreeMap<(usize, u32), SharedSurface>,
    pair: ((usize, u32), (usize, u32)),
    left: &[[f64; 2]],
    right: &[[f64; 2]],
    canonical: &[[f64; 3]],
) -> bool {
    use truck_geometry::prelude::{ParametricSurface3D, SearchNearestParameter};
    let count = canonical.len();
    if count < 2 || left.len() != count || right.len() != count {
        return false;
    }
    let left_chain = border_chain_for_grazing(leaves, pair.0, left);
    let right_chain = border_chain_for_grazing(leaves, pair.1, right);
    let (border_face, border_pts, border_chain, partner_face, partner_pts) =
        match (left_chain, right_chain) {
            (Some(chain), None) => (pair.0, left, chain, pair.1, right),
            (None, Some(chain)) => (pair.1, right, chain, pair.0, left),
            _ => return false,
        };
    for key in [border_face, partner_face] {
        if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
            let Some(leaf) = leaves.get(key.0) else {
                return false;
            };
            if let Ok(found) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                slot.insert(found.surface);
            }
        }
    }
    let (Some(s_border), Some(s_partner)) =
        (surfaces.get(&border_face), surfaces.get(&partner_face))
    else {
        return false;
    };
    let Some(border_leaf) = leaves.get(border_face.0) else {
        return false;
    };
    let border_dom = face_uv_domain(leaves, border_face);
    let dom_u = (border_dom.u[1] - border_dom.u[0]).abs();
    let dom_v = (border_dom.v[1] - border_dom.v[0]).abs();
    if !(dom_u > 0.0 && dom_v > 0.0) {
        return false;
    }
    let border_trim =
        face_trim(border_leaf, FaceRef::new(border_face.0, border_face.1)).map(|t| t.polygon);
    let extent = super::incidence::current_model_extent()
        .unwrap_or_else(|| super::incidence::local_span(canonical));
    const TANGENT_SIN_TOL: f64 = 1.0e-3; // H-3: dimensionless sine of normal angle
    let normals_tangent = |uv_b: [f64; 2], uv_p: [f64; 2]| -> bool {
        let nb = s_border.normal(uv_b[0], uv_b[1]);
        let np = s_partner.normal(uv_p[0], uv_p[1]);
        let sin_a = nb.cross(np).magnitude();
        sin_a.is_finite() && sin_a <= TANGENT_SIN_TOL
    };

    let mut side_sign: Option<bool> = None;
    if count == 2 {
        let mid_b = [
            0.5 * (border_pts[0][0] + border_pts[1][0]),
            0.5 * (border_pts[0][1] + border_pts[1][1]),
        ];
        let mid_p = [
            0.5 * (partner_pts[0][0] + partner_pts[1][0]),
            0.5 * (partner_pts[0][1] + partner_pts[1][1]),
        ];
        if !normals_tangent(mid_b, mid_p) {
            return false;
        }
    }
    for k in 0..count {
        let uv_b = border_pts[k];
        let uv_p = partner_pts[k];
        if !normals_tangent(uv_b, uv_p) {
            return false;
        }
        let c = canonical[k];
        let c_pt = Point3::new(c[0], c[1], c[2]);
        let Some((uv_chain, p_chain)) =
            project_onto_border_chain(s_border, &border_chain, uv_b, c_pt)
        else {
            return false;
        };
        let p_chain_arr = [p_chain.x, p_chain.y, p_chain.z];
        let exact = super::incidence::exact_at(&[c, p_chain_arr]);
        let grazing_bound = (10.0 * (2.0 * extent * exact).sqrt())
            .min(super::incidence::SAMPLE_SAG * extent)
            .max(exact);
        let arc_b = s_border.subs(uv_b[0], uv_b[1]);
        if (arc_b - p_chain).magnitude() > grazing_bound {
            return false;
        }
        let Some(seg) = pick_border_segment_with_tol(
            &border_chain,
            face_uv_tol(border_leaf, border_face.1).max(1.0e-4 * dom_u.max(dom_v)), // H-3: scaled UV border lookup
            uv_chain,
            None,
        ) else {
            return false;
        };
        const INWARD_STEPS: [f64; 4] = [0.0, 1.0e-3, 1.0e-2, 5.0e-2]; // H-3: dimensionless border + inward UV probe fractions
        for step in INWARD_STEPS {
            let uv_in = if step == 0.0 {
                [
                    uv_chain[0].clamp(border_dom.u[0], border_dom.u[1]),
                    uv_chain[1].clamp(border_dom.v[0], border_dom.v[1]),
                ]
            } else {
                let candidate = [
                    uv_chain[0] + step * dom_u * seg.inward[0],
                    uv_chain[1] + step * dom_v * seg.inward[1],
                ];
                if !border_dom.contains(candidate) {
                    continue;
                }
                if border_trim
                    .as_ref()
                    .is_some_and(|poly| trim_side(candidate, poly) == TrimSide::Outside)
                {
                    continue;
                }
                candidate
            };
            let p_in = s_border.subs(uv_in[0], uv_in[1]);
            let Some((pu, pv)) =
                s_partner.search_nearest_parameter(p_in, Some((uv_p[0], uv_p[1])), 30)
            else {
                continue;
            };
            let foot = s_partner.subs(pu, pv);
            let n_p = s_partner.normal(pu, pv);
            let off = (p_in - foot).dot(n_p);
            let probe_exact =
                super::incidence::exact_at(&[[p_in.x, p_in.y, p_in.z], [foot.x, foot.y, foot.z]]);
            if off.is_finite() && off.abs() > probe_exact {
                let pos = off > 0.0;
                if let Some(prev) = side_sign {
                    if prev != pos {
                        return false;
                    }
                } else {
                    side_sign = Some(pos);
                }
            }
        }
    }
    side_sign.is_some()
}

/// The point of the curve `left` x `right` near the middle of the chord
/// between an arc's two ends, as its uv on each surface: the chord's model
/// midpoint, alternately projected onto both surfaces until the two
/// projections agree within the identity band.
fn chord_midpoint_on_both(
    left: Option<&SharedSurface>,
    right: Option<&SharedSurface>,
    left_uv: [[f64; 2]; 2],
    right_uv: [[f64; 2]; 2],
) -> Option<([f64; 2], [f64; 2])> {
    use truck_geometry::prelude::SearchNearestParameter;
    let (left, right) = (left?, right?);
    let (a, b) = (
        left.subs(left_uv[0][0], left_uv[0][1]),
        left.subs(left_uv[1][0], left_uv[1][1]),
    );
    let mut target = Point3::new(0.5 * (a.x + b.x), 0.5 * (a.y + b.y), 0.5 * (a.z + b.z));
    let mut hint_left = (
        0.5 * (left_uv[0][0] + left_uv[1][0]),
        0.5 * (left_uv[0][1] + left_uv[1][1]),
    );
    let mut hint_right = (
        0.5 * (right_uv[0][0] + right_uv[1][0]),
        0.5 * (right_uv[0][1] + right_uv[1][1]),
    );
    for _ in 0..16 {
        hint_left = left.search_nearest_parameter(target, Some(hint_left), 30)?;
        let on_left = left.subs(hint_left.0, hint_left.1);
        hint_right = right.search_nearest_parameter(on_left, Some(hint_right), 30)?;
        let on_right = right.subs(hint_right.0, hint_right.1);
        let gap = (on_left - on_right).magnitude();
        let p = [on_left.x, on_left.y, on_left.z];
        if gap <= super::incidence::exact_at(&[p]) {
            return Some(([hint_left.0, hint_left.1], [hint_right.0, hint_right.1]));
        }
        target = Point3::new(
            0.5 * (on_left.x + on_right.x),
            0.5 * (on_left.y + on_right.y),
            0.5 * (on_left.z + on_right.z),
        );
    }
    None
}

pub(super) fn trace_face_arcs(
    leaves: &[LeafSolid],
    surfaces: &mut BTreeMap<(usize, u32), SharedSurface>,
    trace: &super::float_trace::TraceOutcome,
    tau_in: f64,
    conformity: &mut SeedConformity,
    edge_traces: &mut EdgeTraceCells,
    table: &mut super::identity_table::IdentityTable,
) -> BTreeMap<(usize, u32), Vec<FaceArc>> {
    // The one identity table of this evaluation (built by the caller), with
    // its one owned-uv table: the trace and the overlay share both.
    let (seed_ids, seed_models, rep_of, members) = (
        table.ids.clone(),
        table.models.clone(),
        table.rep_of.clone(),
        table.members.clone(),
    );
    // The frozen split lists and the one incidence instance (P2): read-only
    // here, so a snapshot keeps them clear of the table's mutable uses.
    // Section times of the cover's main arc loop (PASSTIME main:<name>
    // under LOOK_TABLE_TIMING; timed records in the decision log).
    let main_timing = super::diag::on("LOOK_TABLE_TIMING");
    let main_clock = std::cell::Cell::new(std::time::Instant::now());
    let main_lap = |name: &'static str| {
        let started = main_clock.get();
        if main_timing {
            eprintln!(
                "PASSTIME main:{name} {:.1} ms",
                started.elapsed().as_secs_f64() * 1e3
            );
        }
        super::dlog::timed("time", "cover_main", started)
            .text(|| name.to_string())
            .emit();
        main_clock.set(std::time::Instant::now());
    };
    if super::diag::on("LOOK_TABLE_TIMING") {
        eprintln!("PASSTIME enter_trace_face_arcs 0 ms");
    }
    let edge_lists = table.edge_lists.clone();
    let incidence_authority = table.incidence.clone();
    // Faces the plane overlay plans draw their coplanar edges themselves
    // until the overlay reads the table too (P2 step 4); two producers of
    // one curve on one face disagree on its vertices (gridshell capcut, the
    // cutter's x = L face: R6).
    let overlay_faces: BTreeSet<(usize, u32)> = table
        .overlay
        .as_ref()
        .map(|plan| plan.faces.clone())
        .unwrap_or_default();
    let mut corner_cache: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
    // A local copy of the accepted placements: endpoint settling reads it
    // while the same pass records its own observations on the table.
    let owned = table.realizations.clone();
    let mut truncated = truncate_unmatched_at_seeds(&trace.arcs, &trace.seeds, Some(&seed_ids));
    collapse_stub_marches(&mut truncated);
    let trace_arcs: &[super::float_trace::TraceArc] = &truncated;
    let anchors = super::sliver_cell::seeded_anchors_in_classes(trace_arcs, &seed_ids);
    let mut seeds_by_face: rustc_hash::FxHashMap<(usize, u32), Vec<usize>> =
        rustc_hash::FxHashMap::default();
    for (idx, seed) in trace.seeds.iter().enumerate() {
        for &(face, _) in &seed.uv_incident {
            seeds_by_face.entry(face).or_default().push(idx);
        }
        let other = (seed.id.other_leaf, seed.id.other_face);
        if !seed.uv_incident.iter().any(|&(f, _)| f == other) {
            seeds_by_face.entry(other).or_default().push(idx);
        }
    }
    let mut kept_by_endpoints: BTreeMap<
        (
            (super::float_trace::FaceKey, super::float_trace::FaceKey),
            u64,
            u64,
        ),
        Vec<usize>,
    > = BTreeMap::new();
    // Index seeded non-closed arcs by face pair so a sub-arc or mutual-cover
    // retrace on the same face pair (sharing one endpoint or zero endpoints,
    // e.g. two nearly-coincident seeds at each end of a shifted coaxial cut)
    // is caught and deduplicated to a single copy.
    let mut seeded_by_pair: rustc_hash::FxHashMap<
        (super::float_trace::FaceKey, super::float_trace::FaceKey),
        Vec<usize>,
    > = rustc_hash::FxHashMap::default();
    for (idx, ta) in trace_arcs.iter().enumerate() {
        if ta.closed || ta.unmatched || ta.left_points.len() != ta.right_points.len() {
            continue;
        }
        if let (Some(s), Some(e)) = (ta.start, ta.end) {
            if seed_ids.contains_key(&s) && seed_ids.contains_key(&e) {
                seeded_by_pair.entry(ta.pair).or_default().push(idx);
            }
        }
    }
    let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
    // Edge-coincident arcs. An arc whose points on one face all lie on one
    // side of that face's unit square follows an authored edge E that lies
    // on the other (host) face. E is a single straight segment of its leaf
    // (an untouched face is its corner loop), so the arc carries only its two
    // end seeds: on the host it is the chord E, and on the face along E it
    // splits nothing but the edge at its ends. E bounds two faces of its
    // leaf and each traced the same curve, so the host takes the chord once
    // per (host face, end identities); every edge-side face takes its own.
    let mut host_chords: BTreeSet<((usize, u32), usize, u64, u64)> = BTreeSet::new();
    // Per (host, partner leaf, end identities): the host arc to add, and every
    // edge-side face of that partner leaf along E; decided per partner leaf so
    // two different leaves touching host along one edge never mix side tests.
    struct PendingChord {
        host: (usize, u32),
        arc: FaceArc,
        host_mid: [f64; 2],
        edge_faces: Vec<((usize, u32), Vec<[f64; 2]>)>,
    }
    let mut pending_chords: BTreeMap<((usize, u32), usize, u64, u64), PendingChord> =
        BTreeMap::new();
    // Switch points on shared edges (see `shared_edge_stations`): the four
    // faces, the two leaves' edges, the point. Resolved after every arc is
    // placed, below.
    let mut shared_switches: Vec<(
        [(usize, u32); 4],
        [(usize, usize, usize); 2],
        SharedEdgeSwitch,
    )> = Vec::new();
    let mut pending_shared_edges: Vec<(
        (usize, u32),
        (usize, u32),
        usize,
        Vec<[f64; 3]>,
        Vec<Option<bool>>,
        Option<[[f64; 2]; 2]>,
        Option<[[f64; 2]; 2]>,
    )> = Vec::new();
    let mut both_border_cross_endpoints: Vec<((usize, u32), [f64; 2], u64, [f64; 3])> = Vec::new();
    // A point on a collapsed side (a loft apex: the whole side is one model
    // point) has no meaningful u there, so it lies on every ruling into the
    // pole; a run along a side up to the apex is decided by its other points.
    let square_side = |face: (usize, u32), points: &[[f64; 2]]| -> Option<usize> {
        let domain = face_uv_domain(leaves, face);
        let uv_span = (domain.u[1] - domain.u[0])
            .abs()
            .max((domain.v[1] - domain.v[0]).abs());
        let uv_tol = super::incidence::exact_uv_for_span(uv_span);
        let collapsed = collapsed_sides(leaves, face, domain);
        if !collapsed.iter().any(|&c| c) {
            return domain.side_of_points(points, uv_tol);
        }
        let kept: Vec<[f64; 2]> = points
            .iter()
            .copied()
            .filter(|uv| !on_collapsed_side(domain, collapsed, *uv, uv_tol))
            .collect();
        if kept.len() < 2 {
            return domain.side_of_points(points, uv_tol);
        }
        domain
            .side_of_points(&kept, uv_tol)
            .filter(|side| !collapsed[*side])
    };
    // The same run along a border edge that is not a side of the unit square
    // (a fan triangle's rim chord runs diagonally in its parameters): every
    // point lies within `uv_tol` in uv of one authored loop segment. Returns the
    // authored edge and the unit uv direction into the face from it. Used
    // only where `square_side` finds no side.
    // P2 switch, fact I2 (opt-in LOOK_INCIDENCE_I2=1): when the uv test
    // misses, the incidence authority decides in 3D whether the run lies
    // along a loop segment's edge (every point within the edge's band of its
    // exact curve, parameter monotone). Marched uv drifts 1e-8..1e-4 off the
    // side (P2-I6 census d3_only) and the uv test cannot see it.
    let i2_on = crate::boolean::diag::on("LOOK_INCIDENCE_I2");
    let incidence_i2 = Some(table.incidence.clone());
    let border_run =
        |face: (usize, u32), points: &[[f64; 2]]| -> Option<((usize, usize, usize), [f64; 2])> {
            if points.len() < 2 {
                return None;
            }
            let leaf = leaves.get(face.0)?;
            let (segments, uv_tol) = face_border_segments(leaf, face)?;
            segments.into_iter().find_map(|seg| {
                if !points
                    .iter()
                    .all(|point| point_segment_gap_uv(*point, seg.a, seg.b) <= uv_tol)
                    && !incidence_i2
                        .as_ref()
                        .filter(|_| i2_on)
                        .is_some_and(|incidence| {
                            incidence.run_along(
                                face,
                                super::incidence::EdgeKey::new(face.0, seg.edge.1, seg.edge.2),
                                points,
                            )
                        })
                {
                    return None;
                }
                Some((seg.edge, seg.inward))
            })
        };
    let on_border = |face: (usize, u32), points: &[[f64; 2]]| {
        square_side(face, points).is_some() || border_run(face, points).is_some()
    };
    // LOOK_ARC_DUMP=<ordinals or leaf:face list>: every selected trace arc
    // with its seeds, stop reason and points, and its fate here (which
    // rule dropped it, or where it went).
    let arc_fate = |ordinal: usize, arc: &super::float_trace::TraceArc, fate: &str| {
        if super::diag::number("LOOK_ARC_DUMP", ordinal as u64)
            || super::diag::face("LOOK_ARC_DUMP", arc.pair.0 .0, arc.pair.0 .1)
            || super::diag::face("LOOK_ARC_DUMP", arc.pair.1 .0, arc.pair.1 .1)
        {
            eprintln!(
                "ARCDUMP {ordinal} fate={fate} pair={:?} start={:?} end={:?} closed={} unmatched={} stop={} L={:?} R={:?}",
                arc.pair,
                arc.start,
                arc.end,
                arc.closed,
                arc.unmatched,
                arc.stop,
                arc.left_points,
                arc.right_points
            );
        }
    };
    // Identity by construction: a host face H traced against a partner P that
    // is coplanar with a face G of H's own leaf, G sharing an authored edge E
    // with H, meets P exactly along E (H's plane-section by G's plane). The
    // arc is H's border E, not a cut; P's side is the coplanar imprint chord
    // (drivetrain m014: leaf 3's cap against leaf 2's wall facets, coplanar
    // with leaf 3's own facets, marched 0.17 mm inside the rim by chord sag).
    let coplanar_tags = coplanar_face_pairs(leaves);
    let mut face_neighbours: BTreeMap<(usize, u32), BTreeSet<u32>> = BTreeMap::new();
    if !coplanar_tags.is_empty() {
        for (leaf_index, leaf) in leaves.iter().enumerate() {
            let mut by_edge: BTreeMap<(usize, usize), Vec<u32>> = BTreeMap::new();
            for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
                let loop_ = face.loop_();
                for i in 0..loop_.len() {
                    let (a, b) = (loop_[i], loop_[(i + 1) % loop_.len()]);
                    by_edge
                        .entry((a.min(b), a.max(b)))
                        .or_default()
                        .push(face_index as u32);
                }
            }
            for faces in by_edge.values() {
                for &f in faces {
                    for &g in faces {
                        if f != g {
                            face_neighbours
                                .entry((leaf_index, f))
                                .or_default()
                                .insert(g);
                        }
                    }
                }
            }
        }
    }
    let geom_extent = super::incidence::leaves_extent(leaves);
    let planar_face = |face: (usize, u32)| -> bool {
        let Some(leaf) = leaves.get(face.0) else {
            return false;
        };
        let vertices = leaf.boundary().vertices();
        let Some(authored) = leaf.boundary().faces().get(face.1 as usize) else {
            return false;
        };
        let points: Vec<[f64; 3]> = authored
            .loop_()
            .iter()
            .filter_map(|&v| vertices.get(v).copied())
            .collect();
        if points.len() < 3 {
            return false;
        }
        let mut n = [0.0f64; 3];
        for i in 0..points.len() {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if !(len > 0.0) {
            return false;
        }
        let n = [n[0] / len, n[1] / len, n[2] / len];
        let d = n[0] * points[0][0] + n[1] * points[0][1] + n[2] * points[0][2];
        let tol = super::incidence::ExactBand::from_span(geom_extent)
            .with_arithmetic(super::incidence::ArithmeticBound::of_coords(&points));
        points
            .iter()
            .all(|p| (n[0] * p[0] + n[1] * p[1] + n[2] * p[2] - d).abs() <= tol)
            && super::support_audit::net_on_plane(leaves, face, n, d)
    };
    let on_own_edge = |host: (usize, u32), partner: (usize, u32)| {
        planar_face(host)
            && face_neighbours.get(&host).is_some_and(|neighbours| {
                neighbours.iter().any(|&g| {
                    let g = (host.0, g);
                    coplanar_tags.contains(&(g.min(partner), g.max(partner)))
                })
            })
    };
    // A CURVED host meets the partner's plane along its own edge E when E is
    // shared with a neighbour G coplanar with the partner (a loft band whose
    // end-station ring lies in another leaf's coplanar cap). The planar rule
    // above cannot see it (since faces are planar only when their net is:
    // net_on_plane, hypercar aero regressed without this); every host-uv
    // point of the arc must lie on E's uv side, so a band crossing the plane
    // elsewhere keeps its arc.
    let mut loop_uv_cache: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
    // Whether every segment of the host-uv arc lies on one of the host's
    // edges shared with a neighbour coplanar with the partner: `None` when
    // the host's authored chart is not available to decide it.
    let mut on_shared_coplanar_edges =
        |host: (usize, u32), partner: (usize, u32), uv: &[[f64; 2]]| -> Option<bool> {
            if uv.len() < 2 {
                return None;
            }
            let neighbours = face_neighbours.get(&host)?;
            let leaf = leaves.get(host.0)?;
            let faces = leaf.boundary().faces();
            let face = faces.get(host.1 as usize)?;
            let corners = loop_uv_cache
                .entry(host)
                .or_insert_with(|| authored_loop_uv(leaf, FaceRef::new(host.0, host.1)))
                .clone()?;
            let loop_ = face.loop_();
            if corners.len() != loop_.len() {
                return None;
            }
            let shared_uv_edges: Vec<([f64; 2], [f64; 2])> = (0..loop_.len())
                .filter_map(|i| {
                    let (a, b) = (loop_[i], loop_[(i + 1) % loop_.len()]);
                    let shared_with_coplanar = neighbours.iter().any(|&g| {
                        let g_loop = faces.get(g as usize).map(|f| f.loop_()).unwrap_or(&[]);
                        let n = g_loop.len();
                        (0..n).any(|k| {
                            let (x, y) = (g_loop[k], g_loop[(k + 1) % n]);
                            (x == a && y == b) || (x == b && y == a)
                        }) && {
                            let g = (host.0, g);
                            coplanar_tags.contains(&(g.min(partner), g.max(partner)))
                        }
                    });
                    shared_with_coplanar.then(|| (corners[i], corners[(i + 1) % loop_.len()]))
                })
                .collect();
            Some(
                uv.windows(2)
                    .all(|pair| covered_by_uv_edges(pair[0], pair[1], &shared_uv_edges)),
            )
        };
    // The partner's copy of an arc whose host copy is the host's own edge:
    // replaced by the coplanar imprint's exact chord when there is one.
    let mut replaceable: BTreeSet<((usize, u32), usize)> = BTreeSet::new();
    let mut imprint_bow = ImprintBow::default();
    let imprint_plan = coplanar_imprint(
        leaves,
        None,
        &mut imprint_bow,
        Some(&mut *surfaces),
        Some((&*incidence_authority, &edge_lists)),
        &replaceable,
        &trace.seeds,
        &seed_ids,
        &seed_models,
        table
            .overlay
            .as_ref()
            .map(|plan| (plan, &table.realizations)),
    );
    // The partner P's copy of an arc whose host H copy is H's own edge E is
    // the exact imprint chord of H's neighbour G (coplanar with P) on P,
    // when the plan resolved (P, G): the marched copy is dropped at trace
    // time, before it splits G's authored edge at marched points.
    let covered = |host: (usize, u32), partner: (usize, u32)| {
        face_neighbours.get(&host).is_some_and(|neighbours| {
            neighbours.iter().any(|&g| {
                let g = (host.0, g);
                coplanar_tags.contains(&(g.min(partner), g.max(partner)))
                    && imprint_plan.contains(&(partner, g))
            })
        })
    };
    // The names of trace exits that kept a fresh name (no seed within
    // the band); only these are joined after rule B (`arc_end_join_late`).
    main_lap("setup");
    // Section totals inside the arc loop (PASSTIME arcs:<name>, with
    // LOOK_TABLE_TIMING). A tick names the section that starts there and
    // charges the time since the previous tick to the section that was
    // running, so an arc that leaves the loop early charges its section.
    let arc_clock = std::cell::Cell::new(std::time::Instant::now());
    let arc_section: std::cell::Cell<&'static str> = std::cell::Cell::new("before_loop");
    let arc_sections: std::cell::RefCell<Vec<(&'static str, f64)>> =
        std::cell::RefCell::new(Vec::new());
    let arc_tick = |name: &'static str| {
        if !main_timing {
            return;
        }
        let now = std::time::Instant::now();
        let spent = now.duration_since(arc_clock.get()).as_secs_f64() * 1e3;
        arc_clock.set(now);
        let name = arc_section.replace(name);
        let mut sections = arc_sections.borrow_mut();
        match sections.iter_mut().find(|(known, _)| *known == name) {
            Some(entry) => entry.1 += spent,
            None => sections.push((name, spent)),
        }
    };
    // (comparisons, sum of La x Lb over both charts, comparisons within
    // the bound) of the coincident-seed retrace check.
    let retrace_cost: std::cell::Cell<(u64, u64, u64)> = std::cell::Cell::new((0, 0, 0));
    let mut fresh_exit_ids: BTreeSet<u64> = BTreeSet::new();
    for (ordinal, arc) in trace_arcs.iter().enumerate() {
        arc_tick("checks");
        if arc.left_points.len() != arc.right_points.len() {
            arc_fate(ordinal, arc, "skipped:point_count_mismatch");
            continue;
        }
        // Only the host's copy is its border; the partner's copy is a cut.
        // A planar host meets the partner's plane along the line of its
        // shared edge, but a host that is not convex there continues past the
        // edge along that line: a copy that leaves the edge is a cut.
        let (planar_left, planar_right) = (
            on_own_edge(arc.pair.0, arc.pair.1)
                && on_shared_coplanar_edges(arc.pair.0, arc.pair.1, &arc.left_points)
                    != Some(false),
            on_own_edge(arc.pair.1, arc.pair.0)
                && on_shared_coplanar_edges(arc.pair.1, arc.pair.0, &arc.right_points)
                    != Some(false),
        );
        // The curved rule only contributes to a FULL drop (both copies go:
        // each is its face's own edge or covered by the imprint; hypercar
        // aero's straight edge on band 0:25). A curved own copy whose partner
        // copy survives is left to the edge-chord path, which also splits
        // the edge-side face at the kept copy's points (dropping it alone
        // left body's rear-station cells unpaired).
        let (curved_left, curved_right) = (
            on_shared_coplanar_edges(arc.pair.0, arc.pair.1, &arc.left_points) == Some(true),
            on_shared_coplanar_edges(arc.pair.1, arc.pair.0, &arc.right_points) == Some(true),
        );
        let drops = |own_left: bool, own_right: bool| {
            (
                own_left || (own_right && covered(arc.pair.1, arc.pair.0)),
                own_right || (own_left && covered(arc.pair.0, arc.pair.1)),
            )
        };
        let (planar_drop_left, planar_drop_right) = drops(planar_left, planar_right);
        let (curved_drop_left, curved_drop_right) =
            drops(planar_left || curved_left, planar_right || curved_right);
        let (drop_left, drop_right) = if curved_drop_left && curved_drop_right {
            (true, true)
        } else {
            (planar_drop_left, planar_drop_right)
        };
        super::witness::event_if(
            "cover",
            "curved_own_edge_arc",
            drop_left && drop_right && !(planar_drop_left && planar_drop_right),
        ); // @witness(cover.curved_own_edge_arc)
        if drop_left && drop_right {
            super::witness::event("cover", "coplanar_edge_arc_dropped"); // @witness(cover.coplanar_edge_arc_dropped)
            arc_fate(ordinal, arc, "dropped:coplanar_own_edge");
            continue;
        }
        super::witness::event_if(
            "cover",
            "coplanar_edge_copy_dropped",
            drop_left || drop_right,
        ); // @witness(cover.coplanar_edge_copy_dropped)
        arc_tick("retrace");
        if let Some(drop) = super::sliver_cell::retrace_drop(arc, trace_arcs, &anchors) {
            super::witness::event_by("cover", "retrace_dropped", 1); // @witness(cover.retrace_dropped)
            super::witness::margin(
                "cover.retrace_dropped",
                drop.largest_distance,
                super::sliver_cell::RETRACE_UV_BOUND,
            );
            arc_fate(ordinal, arc, "dropped:retrace");
            continue;
        }
        if let Some(ratio) = unmatched_retrace(ordinal, arc, trace_arcs, &anchors) {
            super::witness::event_by("cover", "unmatched_retrace_dropped", 1); // @witness(cover.unmatched_retrace_dropped)
            super::witness::margin(
                "cover.unmatched_retrace_dropped",
                ratio,
                INTERIOR_RETRACE_RATIO,
            );
            arc_fate(ordinal, arc, "dropped:unmatched_retrace");
            continue;
        }
        if let Some(ratio) = interior_retrace(ordinal, arc, trace_arcs, &anchors) {
            super::witness::event_by("cover", "interior_retrace_dropped", 1); // @witness(cover.interior_retrace_dropped)
            super::witness::margin(
                "cover.interior_retrace_dropped",
                ratio,
                INTERIOR_RETRACE_RATIO,
            );
            arc_fate(ordinal, arc, "dropped:interior_retrace");
            continue;
        }
        if folded_retrace(ordinal, arc, trace_arcs) {
            super::witness::event_by("cover", "folded_retrace_dropped", 1); // @witness(cover.folded_retrace_dropped)
            arc_fate(ordinal, arc, "dropped:folded_retrace");
            continue;
        }
        if let Some(ratio) = unseeded_retrace(ordinal, arc, trace_arcs) {
            super::witness::event_by("cover", "unseeded_retrace_dropped", 1); // @witness(cover.unseeded_retrace_dropped)
            super::witness::margin(
                "cover.unseeded_retrace_dropped",
                ratio,
                INTERIOR_RETRACE_RATIO,
            );
            arc_fate(ordinal, arc, "dropped:unseeded_retrace");
            continue;
        }
        arc_tick("endpoint_dup_check");
        // Two seeds at one model point (an edge of A crossing an edge of B)
        // are two SeedIds with one canonical identity; the tracer consumes
        // each, so the curve between them is marched twice. Keep the first
        // arc per (pair, endpoint identities) and drop a later one that
        // follows it within the chord-sag ratio on both faces.
        let endpoints = match (arc.start, arc.end) {
            (Some(start), Some(end)) if !arc.closed && !arc.unmatched => {
                match (seed_ids.get(&start), seed_ids.get(&end)) {
                    (Some(&a), Some(&b)) => Some((arc.pair, a.min(b), a.max(b))),
                    _ => None,
                }
            }
            _ => None,
        };
        if super::diag::number("LOOK_RETRACE_TRACE", ordinal as u64) {
            let show = |seed: Option<super::float_trace::SeedId>| {
                seed.map(|seed| {
                    (
                        format!("{:?}", seed.key()),
                        seed_ids.get(&seed).map(|id| format!("{id:#x}")),
                        seed_models.get(&seed).copied(),
                    )
                })
            };
            eprintln!(
                "RETRACE arc={ordinal} pair={:?} start={:?} end={:?}",
                arc.pair,
                show(arc.start),
                show(arc.end)
            );
        }
        if let Some(key) = endpoints {
            let duplicate = kept_by_endpoints.get(&key).and_then(|kept: &Vec<usize>| {
                kept.iter().find_map(|&index| {
                    let anchored = trace_arcs.get(index)?;
                    let traced = super::diag::number("LOOK_RETRACE_TRACE", ordinal as u64);
                    if !traced {
                        if main_timing {
                            let mut cost = retrace_cost.get();
                            cost.0 += 1;
                            cost.1 += (arc.left_points.len() * anchored.left_points.len()
                                + arc.right_points.len() * anchored.right_points.len())
                                as u64;
                            retrace_cost.set(cost);
                        }
                        // One chart within the bound decides; a side above it
                        // cannot be the minimum, so it stops early.
                        let left = chord_ratio_up_to(
                            &arc.left_points,
                            &anchored.left_points,
                            INTERIOR_RETRACE_RATIO,
                        )?;
                        let right = chord_ratio_up_to(
                            &arc.right_points,
                            &anchored.right_points,
                            INTERIOR_RETRACE_RATIO,
                        )?;
                        if main_timing && (left.is_ok() || right.is_ok()) {
                            let mut cost = retrace_cost.get();
                            cost.2 += 1;
                            retrace_cost.set(cost);
                        }
                        return match (left, right) {
                            (Ok(left), Ok(right)) => Some(left.min(right)),
                            (Ok(one), Err(())) | (Err(()), Ok(one)) => Some(one),
                            (Err(()), Err(())) => {
                                let ml = coincident_retrace_mean_step_ratio(
                                    &arc.left_points,
                                    &anchored.left_points,
                                    INTERIOR_RETRACE_RATIO,
                                );
                                let mr = coincident_retrace_mean_step_ratio(
                                    &arc.right_points,
                                    &anchored.right_points,
                                    INTERIOR_RETRACE_RATIO,
                                );
                                match (ml, mr) {
                                    (Some(a), Some(b)) => Some(a.min(b)),
                                    (Some(one), None) | (None, Some(one)) => Some(one),
                                    (None, None) => None,
                                }
                            }
                        };
                    }
                    let left = chord_ratio(&arc.left_points, &anchored.left_points)?;
                    let right = chord_ratio(&arc.right_points, &anchored.right_points)?;
                    // Both copies are the same 3D points on both faces; the
                    // ratio is chart-relative (a wide planar chart makes the
                    // marched steps tiny in uv, inflating it: gridshell
                    // capcut_bare band 1.3e-2 vs plane 2.0e-1). Two different
                    // curves between the same seeds (halves of a loop) differ
                    // on BOTH charts, so one chart agreeing suffices.
                    let ratio = left.min(right);
                    if super::diag::number("LOOK_RETRACE_TRACE", ordinal as u64) {
                        eprintln!("RETRACE arc={ordinal} vs {index}: left={left:.3e} right={right:.3e} bound={INTERIOR_RETRACE_RATIO:e}");
                    }
                    if ratio <= INTERIOR_RETRACE_RATIO {
                        Some(ratio)
                    } else {
                        let ml = coincident_retrace_mean_step_ratio(
                            &arc.left_points,
                            &anchored.left_points,
                            INTERIOR_RETRACE_RATIO,
                        );
                        let mr = coincident_retrace_mean_step_ratio(
                            &arc.right_points,
                            &anchored.right_points,
                            INTERIOR_RETRACE_RATIO,
                        );
                        match (ml, mr) {
                            (Some(a), Some(b)) => Some(a.min(b)),
                            (Some(one), None) | (None, Some(one)) => Some(one),
                            (None, None) => None,
                        }
                    }
                })
            });
            if let Some(ratio) = duplicate {
                super::witness::event_by("cover", "coincident_seed_retrace_dropped", 1); // @witness(cover.coincident_seed_retrace_dropped)
                super::witness::margin(
                    "cover.coincident_seed_retrace_dropped",
                    ratio,
                    INTERIOR_RETRACE_RATIO,
                );
                arc_fate(ordinal, arc, "dropped:coincident_seed_retrace");
                continue;
            }
            // Sub-arc & mutual-cover retrace on the same face pair:
            // - Strict containment (`arc` covered by `other`, `other` not covered
            //   by `arc`): requires sharing at least one endpoint ID (multi-span
            //   intermediate vertex sub-arc).
            // - Mutual coverage (both charts agree in both directions within
            //   INTERIOR_RETRACE_RATIO): the two arcs trace the exact same curve
            //   from distinct seed IDs (sharing 0 or 1 endpoints). Keeping both
            //   double-counts the cut and flips R4 parity twice; break the tie
            //   deterministically by preferring smaller endpoint UV overshoot
            //   outside the face domains, then lower ordinal.
            if key.1 != key.2 {
                let sub_retrace = seeded_by_pair.get(&key.0).and_then(|list| {
                    list.iter().find_map(|&other_idx| {
                        if other_idx == ordinal {
                            return None;
                        }
                        let other = trace_arcs.get(other_idx)?;
                        let (oa, ob) = (seed_ids.get(&other.start?)?, seed_ids.get(&other.end?)?);
                        let (olo, ohi) = ((*oa).min(*ob), (*oa).max(*ob));
                        if (olo, ohi) == (key.1, key.2) {
                            return None;
                        }
                        let shares_end =
                            olo == key.1 || olo == key.2 || ohi == key.1 || ohi == key.2;
                        let lr = chord_ratio_up_to(
                            &arc.left_points,
                            &other.left_points,
                            INTERIOR_RETRACE_RATIO,
                        )?
                        .ok()?;
                        let rr = chord_ratio_up_to(
                            &arc.right_points,
                            &other.right_points,
                            INTERIOR_RETRACE_RATIO,
                        )?
                        .ok()?;
                        let rev_l = chord_ratio_up_to(
                            &other.left_points,
                            &arc.left_points,
                            INTERIOR_RETRACE_RATIO,
                        );
                        let rev_r = chord_ratio_up_to(
                            &other.right_points,
                            &arc.right_points,
                            INTERIOR_RETRACE_RATIO,
                        );
                        let mutual = matches!(rev_l, Some(Ok(_))) && matches!(rev_r, Some(Ok(_)));
                        if !mutual {
                            if !shares_end {
                                return None;
                            }
                            return Some(lr.max(rr));
                        }
                        let uv_overshoot = |a: &super::float_trace::TraceArc| -> f64 {
                            let dom_l = surfaces
                                .get(&a.pair.0)
                                .map(|s| s.domain())
                                .unwrap_or(UvDomain::UNIT);
                            let dom_r = surfaces
                                .get(&a.pair.1)
                                .map(|s| s.domain())
                                .unwrap_or(UvDomain::UNIT);
                            let exc = |pts: &[[f64; 2]], dom: UvDomain| -> f64 {
                                let mut m = 0.0f64;
                                for p in [pts.first(), pts.last()].into_iter().flatten() {
                                    m = m
                                        .max(dom.u[0] - p[0])
                                        .max(p[0] - dom.u[1])
                                        .max(dom.v[0] - p[1])
                                        .max(p[1] - dom.v[1]);
                                }
                                m
                            };
                            exc(&a.left_points, dom_l).max(exc(&a.right_points, dom_r))
                        };
                        let my_over = uv_overshoot(arc);
                        let other_over = uv_overshoot(other);
                        let my_is_chord = arc.stop == "seed_chord";
                        let other_is_chord = other.stop == "seed_chord";
                        let other_wins = if my_is_chord != other_is_chord {
                            // A real marched intersection curve always outranks a
                            // synthetic fallback seed chord covering the same curve.
                            my_is_chord
                        } else if (my_over - other_over).abs() > 1.0e-12 {
                            other_over < my_over
                        } else {
                            other_idx < ordinal
                        };
                        other_wins.then(|| lr.max(rr))
                    })
                });
                if let Some(ratio) = sub_retrace {
                    super::witness::event_by("cover", "coincident_seed_retrace_dropped", 1); // @witness(cover.coincident_seed_retrace_dropped)
                    super::witness::margin(
                        "cover.coincident_seed_retrace_dropped",
                        ratio,
                        INTERIOR_RETRACE_RATIO,
                    );
                    arc_fate(ordinal, arc, "dropped:sub_arc_retrace");
                    continue;
                }
            }
            kept_by_endpoints.entry(key).or_default().push(ordinal);
        }
        arc_tick("surface_cache");
        let left_key = arc.pair.0;
        for key in [arc.pair.0, arc.pair.1] {
            if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
                // @allow(R2-if-let-drop): surface cache entry build is not a drop; the pair outcome carries the typed residual
                if let Some(leaf) = leaves.get(key.0) {
                    // @allow(R2-if-let-drop): the surface cache is optional; a missing leaf leaves the trace outcome typed
                    if let Ok(face) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                        // @allow(R2-if-let-drop): a non-rational face has no surface; the trace outcome carries the typed residual
                        slot.insert(face.surface);
                    }
                }
            }
        }
        arc_tick("settle_snap");
        let mut left_points = arc.left_points.clone();
        let mut right_points = arc.right_points.clone();
        if let Some(start) = arc.start {
            if let Some(first) = left_points.first_mut() {
                if !super::seed_uv::settle_seed_endpoint(
                    arc.pair.0,
                    start,
                    first,
                    &seed_ids,
                    &owned,
                    &seed_models,
                    surfaces,
                    conformity,
                ) {
                    snap_arc_endpoint(
                        leaves,
                        arc.pair.0,
                        start,
                        first,
                        &trace.seeds,
                        &rep_of,
                        &members,
                        &mut corner_cache,
                        conformity,
                    );
                }
            }
            if let Some(first) = right_points.first_mut() {
                if !super::seed_uv::settle_seed_endpoint(
                    arc.pair.1,
                    start,
                    first,
                    &seed_ids,
                    &owned,
                    &seed_models,
                    surfaces,
                    conformity,
                ) {
                    snap_arc_endpoint(
                        leaves,
                        arc.pair.1,
                        start,
                        first,
                        &trace.seeds,
                        &rep_of,
                        &members,
                        &mut corner_cache,
                        conformity,
                    );
                }
            }
        }
        if let Some(end) = arc.end {
            if let Some(last) = left_points.last_mut() {
                if !super::seed_uv::settle_seed_endpoint(
                    arc.pair.0,
                    end,
                    last,
                    &seed_ids,
                    &owned,
                    &seed_models,
                    surfaces,
                    conformity,
                ) {
                    snap_arc_endpoint(
                        leaves,
                        arc.pair.0,
                        end,
                        last,
                        &trace.seeds,
                        &rep_of,
                        &members,
                        &mut corner_cache,
                        conformity,
                    );
                }
            }
            if let Some(last) = right_points.last_mut() {
                if !super::seed_uv::settle_seed_endpoint(
                    arc.pair.1,
                    end,
                    last,
                    &seed_ids,
                    &owned,
                    &seed_models,
                    surfaces,
                    conformity,
                ) {
                    snap_arc_endpoint(
                        leaves,
                        arc.pair.1,
                        end,
                        last,
                        &trace.seeds,
                        &rep_of,
                        &members,
                        &mut corner_cache,
                        conformity,
                    );
                }
            }
        }
        // A two-point arc whose uv segment lies on a side of one face but
        // which is not that side (see `border_meets_partner`) is a sliver of
        // zero width in that face's chart; the curve bows off the side
        // between its ends. Its midpoint, placed on both surfaces, gives the
        // arrangement that bow.
        if left_points.len() == 2 && right_points.len() == 2 {
            let chord_on_side = |face, points: &[[f64; 2]], other| {
                on_border(face, points)
                    && !border_meets_partner(surfaces, &incidence_authority, face, points, other)
            };
            if chord_on_side(arc.pair.0, &left_points, arc.pair.1)
                || chord_on_side(arc.pair.1, &right_points, arc.pair.0)
            {
                if let Some(mid) = chord_midpoint_on_both(
                    surfaces.get(&arc.pair.0),
                    surfaces.get(&arc.pair.1),
                    [left_points[0], left_points[1]],
                    [right_points[0], right_points[1]],
                ) {
                    left_points.insert(1, mid.0);
                    right_points.insert(1, mid.1);
                    super::witness::event("cover", "border_chord_midpoint"); // @witness(cover.border_chord_midpoint)
                }
            }
        }
        arc_tick("observe");
        // Observe the endpoint placements this producer actually saw, on each
        // face, against the class canonical point. An observation never
        // changes which parameter the consumers use; it keeps the measured
        // residual and provenance for the endpoint-realization migration.
        for (endpoint, first) in [(arc.start, true), (arc.end, false)] {
            let Some(seed) = endpoint else {
                continue;
            };
            let Some(&identity) = seed_ids.get(&seed) else {
                continue;
            };
            let Some(&canonical) = seed_models.get(&seed) else {
                continue;
            };
            for (face, points) in [
                (arc.pair.0, &arc.left_points),
                (arc.pair.1, &arc.right_points),
            ] {
                let Some(surface) = surfaces.get(&face) else {
                    continue;
                };
                let raw = if first { points.first() } else { points.last() };
                let Some(&raw) = raw else {
                    continue;
                };
                if let Some(record) = table.realizations.realize(
                    raw,
                    canonical,
                    Some(surface),
                    None,
                    super::realization::RealizationSource::TraceMarched,
                    Some((seed.edge_leaf, seed.edge_lo, seed.edge_hi)),
                    false,
                ) {
                    table.realizations.observe(identity, face, record);
                }
            }
        }
        arc_tick("canonical_ids");
        let mut canonical: Vec<[f64; 3]> = Vec::with_capacity(left_points.len());
        if let Some(surface) = surfaces.get(&left_key) {
            // @allow(R2-if-let-drop): the surface cache is a lookup; a missing entry means no arc can be traced, recorded by the trace
            for uv in &left_points {
                let point = surface.subs(uv[0], uv[1]);
                canonical.push([point.x, point.y, point.z]);
            }
        }
        if canonical.len() != left_points.len()
            || !canonical
                .iter()
                .all(|point| point.iter().all(|value| value.is_finite()))
        {
            arc_fate(ordinal, arc, "dropped:non_finite_canonical");
            continue;
        }
        if super::provenance::on() {
            for (seed, point) in [
                (arc.start, canonical.first().copied()),
                (arc.end, canonical.last().copied()),
            ] {
                if let (Some(seed), Some(point)) = (seed, point) {
                    if let (Some(&id), Some(model)) = (seed_ids.get(&seed), seed_models.get(&seed))
                    {
                        let gap = dist3(point, *model);
                        super::provenance::note(id, || {
                            format!(
                                "trace arc {ordinal} end on {:?}x{:?}: named by seed {:?}, the march point {gap:.3e} from the class model",
                                arc.pair.0,
                                arc.pair.1,
                                seed.key()
                            )
                        });
                    }
                }
            }
        }
        if let Some(start) = arc.start {
            if let (Some(model), Some(first)) = (seed_models.get(&start), canonical.first_mut()) {
                *first = *model;
            }
        }
        if let Some(end) = arc.end {
            if let (Some(model), Some(last)) = (seed_models.get(&end), canonical.last_mut()) {
                *last = *model;
            }
        }
        // One name, one position: an end that takes its class's model point
        // takes that point's uv on both faces too (projected onto each face's
        // exact surface from the march uv). The march may stop a little away
        // from the seed it was matched to, and the arrangement works in uv: two
        // uvs for one name break the chain there.
        let n = canonical.len();
        for (k, seed) in [(0usize, arc.start), (n.saturating_sub(1), arc.end)] {
            if seed.is_none() || n == 0 {
                continue;
            }
            let model = canonical[k];
            for (face, points) in [
                (arc.pair.0, &mut left_points),
                (arc.pair.1, &mut right_points),
            ] {
                let (Some(region), Some(uv)) =
                    (table.incidence.region(face), points.get(k).copied())
                else {
                    continue;
                };
                let projection = region.project(model, Some(uv));
                let band = same_point(&[model]);
                if projection.gap > band {
                    super::witness::event("cover", "end_uv_sync_unverified"); // @witness(cover.end_uv_sync_unverified)
                    continue;
                }
                let moved = ((projection.uv[0] - uv[0]).powi(2)
                    + (projection.uv[1] - uv[1]).powi(2))
                .sqrt();
                if moved > 1.0e-12 {
                    super::witness::event("cover", "end_uv_synced"); // @witness(cover.end_uv_synced)
                    if moved > 1.0e-6 {
                        super::witness::event("cover", "end_uv_synced_far");
                        // @witness(cover.end_uv_synced_far)
                    }
                    points[k] = projection.uv;
                }
            }
        }
        let length = left_points.len();
        let ids: Vec<u64> = (0..length)
            .map(|index| {
                if index == 0 {
                    if let Some(seed) = arc.start {
                        if let Some(identity) = seed_ids.get(&seed) {
                            return *identity;
                        }
                    }
                }
                if index + 1 == length {
                    if let Some(seed) = arc.end {
                        if let Some(identity) = seed_ids.get(&seed) {
                            return *identity;
                        }
                    }
                }
                shared_arc_identity(ordinal as u64, index as u64)
            })
            .collect();
        if arc.end.is_none()
            && !arc.unmatched
            && !arc.closed
            && matches!(arc.stop, "left_domain" | "partner_domain")
        {
            if let Some(&last) = ids.last() {
                fresh_exit_ids.insert(last);
            }
        }
        // The overlay's nodes are named points of the table's edge lists
        // (on every edge they lie on), so an arc end at a node is renamed by
        // the table (list collisions, `join_arc_ends_to_lists`), not by a
        // separate endpoint reconciler with its own claims and tolerance.
        arc_tick("overlay");
        // Which side (if exactly one) runs along its face's boundary.
        arc_tick("edge_side");
        let mut left_on_border = on_border(arc.pair.0, &arc.left_points)
            && border_meets_partner(
                surfaces,
                &incidence_authority,
                arc.pair.0,
                &arc.left_points,
                arc.pair.1,
            );
        let mut right_on_border = on_border(arc.pair.1, &arc.right_points)
            && border_meets_partner(
                surfaces,
                &incidence_authority,
                arc.pair.1,
                &arc.right_points,
                arc.pair.0,
            );
        let (mut left_points, mut right_points, mut canonical, ids) =
            (left_points, right_points, canonical, ids);
        if !(left_on_border && right_on_border) {
            if let Some((proj_left, proj_right, proj_canonical)) = grazing_tangent_rim_on_borders(
                leaves,
                surfaces,
                arc.pair,
                &left_points,
                &right_points,
                &canonical,
            ) {
                left_points = proj_left;
                right_points = proj_right;
                canonical = proj_canonical;
                left_on_border = true;
                right_on_border = true;
                super::witness::event("cover", "grazing_tangent_rim_both_border");
                // @witness(cover.grazing_tangent_rim_both_border)
            } else if is_one_sided_grazing_tangent_rim(
                leaves,
                surfaces,
                arc.pair,
                &left_points,
                &right_points,
                &canonical,
            ) {
                super::witness::event("cover", "one_sided_grazing_tangent_rim_dropped");
                // @witness(cover.one_sided_grazing_tangent_rim_dropped)
                arc_fate(ordinal, arc, "dropped:one_sided_grazing_rim");
                continue;
            }
        }
        let edge_side = match (left_on_border, right_on_border) {
            (false, true) => Some(1usize),
            (true, false) => Some(0usize),
            _ => None,
        };
        if edge_side.is_some()
            && square_side(arc.pair.0, &arc.left_points).is_none()
            && square_side(arc.pair.1, &arc.right_points).is_none()
        {
            super::witness::event("cover", "edge_arc_on_loop_segment"); // @witness(cover.edge_arc_on_loop_segment)
        }
        // An arc on the border of BOTH faces is an authored edge of each
        // (two leaves sharing a boundary curve: airbox m000's lip loft
        // station on the duct rim, arcs 1362-1386 along face 0:405's u=1 and
        // face 1:115's v=1 within 2e-13). It splits neither face; kept as an
        // interior arc it lies 1e-14 off the authored loop and shatters the
        // face into slivers (airbox 51019 unpaired cells -> 7, drivetrain
        // m012 219177 -> 771, suspension_rear m002 83556 -> 7).
        arc_tick("both_border");
        if left_on_border && right_on_border {
            // The shared curve still decides side bits: where the leaves
            // cross along it (four-face test), each leaf's boundary 1-cells
            // on it flip the other leaf's bit on both of that leaf's faces
            // (recorded here, applied at cell rebuild). Point contacts (a
            // curve shorter than exact_at) carry no stretch.
            let span: f64 = canonical
                .windows(2)
                .map(|w| {
                    ((w[1][0] - w[0][0]).powi(2)
                        + (w[1][1] - w[0][1]).powi(2)
                        + (w[1][2] - w[0][2]).powi(2))
                    .sqrt()
                })
                .sum();
            let min_span = super::incidence::exact_at(&canonical);
            let found = if span > min_span && canonical.len() >= 3 {
                shared_edge_stations(
                    leaves,
                    surfaces,
                    arc.pair,
                    &left_points,
                    &right_points,
                    &canonical,
                )
            } else if span > min_span
                && canonical.len() == 2
                && left_points.len() == 2
                && right_points.len() == 2
            {
                // A 2-point straight shared edge still carries a crossing/touch
                // decision: probe its midpoint station rather than dropping it.
                let lp3 = [
                    left_points[0],
                    [
                        0.5 * (left_points[0][0] + left_points[1][0]),
                        0.5 * (left_points[0][1] + left_points[1][1]),
                    ],
                    left_points[1],
                ];
                let rp3 = [
                    right_points[0],
                    [
                        0.5 * (right_points[0][0] + right_points[1][0]),
                        0.5 * (right_points[0][1] + right_points[1][1]),
                    ],
                    right_points[1],
                ];
                let cp3 = [
                    canonical[0],
                    [
                        0.5 * (canonical[0][0] + canonical[1][0]),
                        0.5 * (canonical[0][1] + canonical[1][1]),
                        0.5 * (canonical[0][2] + canonical[1][2]),
                    ],
                    canonical[1],
                ];
                shared_edge_stations(leaves, surfaces, arc.pair, &lp3, &rp3, &cp3)
            } else {
                None
            };
            if let Some(res) = &found {
                let cross: Vec<Option<bool>> = res
                    .stations
                    .iter()
                    .map(|s| match s {
                        SharedEdgeStation::Cross => Some(true),
                        SharedEdgeStation::Touch => Some(false),
                        SharedEdgeStation::Ambiguous => None,
                    })
                    .collect();
                let any_cross = cross.iter().any(|c| *c == Some(true));
                super::witness::event_if("cover", "shared_edge_crossing", any_cross); // @witness(cover.shared_edge_crossing)
                if any_cross && !res.switches.is_empty() {
                    for switch in &res.switches {
                        shared_switches.push((
                            [arc.pair.0, arc.pair.1, switch.across[0], switch.across[1]],
                            switch.edges,
                            *switch,
                        ));
                    }
                }
                if any_cross {
                    let is_authored_corner = |face: (usize, u32), uv: [f64; 2], model: [f64; 3]| {
                        let Some(leaf) = leaves.get(face.0) else {
                            return false;
                        };
                        let Some(authored) = leaf.boundary().faces().get(face.1 as usize) else {
                            return false;
                        };
                        let vertices = leaf.boundary().vertices();
                        for &v_idx in authored.loop_() {
                            if let Some(&corner) = vertices.get(v_idx) {
                                let d = ((model[0] - corner[0]).powi(2)
                                    + (model[1] - corner[1]).powi(2)
                                    + (model[2] - corner[2]).powi(2))
                                .sqrt();
                                if d <= super::incidence::exact_at(&[model, corner]) {
                                    return true;
                                }
                            }
                        }
                        if let Some(loop_uv) = authored_loop_uv(leaf, FaceRef::new(face.0, face.1))
                        {
                            let uv_tol = face_uv_tol(leaf, face.1);
                            if loop_uv
                                .iter()
                                .any(|c| (uv[0] - c[0]).hypot(uv[1] - c[1]) <= uv_tol)
                            {
                                return true;
                            }
                        }
                        false
                    };
                    if canonical.len() >= 2
                        && ids.len() == canonical.len()
                        && left_points.len() == canonical.len()
                        && right_points.len() == canonical.len()
                    {
                        for (has_end, idx) in [
                            (arc.start.is_some(), 0usize),
                            (arc.end.is_some(), canonical.len() - 1),
                        ] {
                            if !has_end {
                                continue;
                            }
                            let id = ids[idx];
                            if !(SHARED_ID_BASE..SHARED_ARC_BASE).contains(&id) {
                                continue;
                            }
                            let model = canonical[idx];
                            let uv_l = left_points[idx];
                            let uv_r = right_points[idx];
                            if is_authored_corner(arc.pair.0, uv_l, model)
                                || is_authored_corner(arc.pair.1, uv_r, model)
                            {
                                both_border_cross_endpoints.push((arc.pair.0, uv_l, id, model));
                                both_border_cross_endpoints.push((arc.pair.1, uv_r, id, model));
                            }
                        }
                    }
                    let across_uv_of = |side_face: (usize, u32),
                                        across_face: (usize, u32),
                                        pts: &[[f64; 2]],
                                        p_start: [f64; 3],
                                        p_end: [f64; 3]| {
                        if pts.is_empty() {
                            return None;
                        }
                        let leaf = leaves.get(side_face.0)?;
                        let surf = surfaces.get(&across_face)?;
                        let (edge_a, _, _, _) =
                            border_segment_along(leaf, side_face, pts[0], pts.get(1).copied())?;
                        let (_, aa0, ab0, _) = face_across_edge(leaf, side_face.1, edge_a)?;
                        let (edge_b, _, _, _) = border_segment_along(
                            leaf,
                            side_face,
                            pts[pts.len() - 1],
                            pts.len().checked_sub(2).and_then(|i| pts.get(i).copied()),
                        )?;
                        let (_, aa1, ab1, _) = face_across_edge(leaf, side_face.1, edge_b)?;
                        let ua = invert_on_uv_segment(surf, aa0, ab0, p_start);
                        let ub = invert_on_uv_segment(surf, aa1, ab1, p_end);
                        Some(ua.zip(ub).map_or([aa0, ab1], |(u0, u1)| [u0, u1]))
                    };
                    for (side_idx, (face, other_leaf, face_pts)) in [
                        (arc.pair.0, arc.pair.1 .0, &left_points),
                        (arc.pair.1, arc.pair.0 .0, &right_points),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let Some(&first_pair) = res.station_across.first() else {
                            continue;
                        };
                        let first_across = first_pair[side_idx];
                        let single_across = res
                            .station_across
                            .iter()
                            .all(|pair_across| pair_across[side_idx] == first_across);
                        if single_across
                            || res.station_across.len() != canonical.len()
                            || face_pts.len() != canonical.len()
                        {
                            let face_uv = (!face_pts.is_empty())
                                .then(|| [face_pts[0], face_pts[face_pts.len() - 1]]);
                            let across_uv = across_uv_of(
                                face,
                                first_across,
                                face_pts,
                                canonical[0],
                                canonical[canonical.len() - 1],
                            );
                            pending_shared_edges.push((
                                face,
                                first_across,
                                other_leaf,
                                canonical.clone(),
                                cross.clone(),
                                face_uv,
                                across_uv,
                            ));
                        } else {
                            let mut run_start = 0usize;
                            while run_start < res.station_across.len() {
                                let across_face = res.station_across[run_start][side_idx];
                                let mut run_end = run_start;
                                while run_end + 1 < res.station_across.len()
                                    && res.station_across[run_end + 1][side_idx] == across_face
                                {
                                    run_end += 1;
                                }
                                if run_end > run_start {
                                    let mut run_pts = canonical[run_start..=run_end].to_vec();
                                    let mut run_cross = cross[run_start..=run_end].to_vec();
                                    if run_pts.len() == 2 {
                                        let mid_pt = [
                                            0.5 * (run_pts[0][0] + run_pts[1][0]),
                                            0.5 * (run_pts[0][1] + run_pts[1][1]),
                                            0.5 * (run_pts[0][2] + run_pts[1][2]),
                                        ];
                                        run_pts.insert(1, mid_pt);
                                        run_cross.insert(1, run_cross[0].or(run_cross[1]));
                                    }
                                    let run_face_pts = &face_pts[run_start..=run_end];
                                    let face_uv = Some([
                                        run_face_pts[0],
                                        run_face_pts[run_face_pts.len() - 1],
                                    ]);
                                    let across_uv = across_uv_of(
                                        face,
                                        across_face,
                                        run_face_pts,
                                        canonical[run_start],
                                        canonical[run_end],
                                    );
                                    pending_shared_edges.push((
                                        face,
                                        across_face,
                                        other_leaf,
                                        run_pts,
                                        run_cross,
                                        face_uv,
                                        across_uv,
                                    ));
                                }
                                run_start = run_end + 1;
                            }
                        }
                    }
                }
            }
            if crate::boolean::diag::on("LOOK_BB_TRACE") {
                let summary: String = match &found {
                    Some(res) => res
                        .stations
                        .iter()
                        .map(|s| match s {
                            SharedEdgeStation::Cross => 'X',
                            SharedEdgeStation::Touch => 't',
                            SharedEdgeStation::Ambiguous => '?',
                        })
                        .collect(),
                    None => "none".into(),
                };
                eprintln!(
                    "BBTRACE {ordinal} pair={:?} across={:?} n={} ids={:x?}..{:x?} stations={summary}",
                    arc.pair,
                    found
                        .as_ref()
                        .and_then(|res| res.station_across.get(res.station_across.len() / 2).copied()),
                    canonical.len(),
                    ids.first(),
                    ids.last()
                );
            }
            super::witness::event("cover", "border_both_arc_dropped"); // @witness(cover.border_both_arc_dropped)
            arc_fate(ordinal, arc, "dropped:border_both");
            continue;
        }
        arc_tick("edge_side_arc");
        let degenerate_point_contact = left_points.len() <= 2
            && right_points.len() <= 2
            && ids.first().is_some()
            && ids.first() == ids.last();
        if let Some(side) = edge_side.filter(|_| !degenerate_point_contact) {
            let ends = |points: &mut Vec<[f64; 2]>| {
                if points.len() > 2 {
                    let (first, last) = (points[0], points[points.len() - 1]);
                    *points = vec![first, last];
                }
            };
            let host = if side == 1 { arc.pair.0 } else { arc.pair.1 };
            if (side == 1 && drop_left) || (side == 0 && drop_right) {
                arc_fate(ordinal, arc, "dropped:coplanar_own_edge_chord");
                continue;
            }
            // The edge side's copy is its own edge by construction: the
            // host's chord is replaceable by the coplanar imprint.
            if (side == 1 && drop_right) || (side == 0 && drop_left) {
                replaceable.insert((host, ordinal));
            }
            let partner = if side == 1 { arc.pair.1 } else { arc.pair.0 };
            // An arc along a border that spans several authored edges of the
            // edge-side face (a loft station through rim vertices) bends at
            // each vertex between its ends; one end-to-end chord would cut
            // the host across that bend (sidepod m000 arc 1529: leaf 1 face
            // 82's v=1 side through vertex 0xaa, 0.05 mm off). It splits at
            // every such vertex that carries a seed with a uv on the host.
            let pieces = split_edge_arc_at_corners(
                leaves,
                (host, partner),
                side,
                EdgeArcPiece {
                    left: left_points,
                    right: right_points,
                    canonical,
                    ids,
                },
                &trace.seeds,
                seeds_by_face.get(&partner).map(Vec::as_slice),
                &seed_ids,
                &seed_models,
                surfaces
                    .get(&host)
                    .or_else(|| incidence_authority.region(host).map(|r| r.surface())),
                &table.vertex_ids,
                &table.vertex_points,
            );
            super::witness::event_if("cover", "edge_arc_split_at_corner", pieces.len() > 1); // @witness(cover.edge_arc_split_at_corner)
            for piece in pieces {
                let EdgeArcPiece {
                    left: mut left_points,
                    right: mut right_points,
                    mut canonical,
                    mut ids,
                } = piece;
                let edge_points = if side == 1 {
                    right_points.clone()
                } else {
                    left_points.clone()
                };
                // LOOK_CURVED_CHORD (opt-in): a curved E keeps its interior
                // points, moved exactly onto E (the edge-side face evaluated on
                // its side) and inverted onto the host; the chord-split pass
                // below then splits E at the same ids on every face of E.
                // P2 (fact I6): the copy of E on the host is E's frozen list
                // between the run's ends - named points and samples, the same
                // ids every other copy of E carries.
                // Every copy reads the table, overlay hosts included: an
                // overlay host kept the raw traced polyline while the edge's
                // own faces split at the table's names, so the two sides of
                // one curve never paired at R6 (drivetrain m022, power_unit
                // m012). The overlay's support nodes are the lists' first
                // names, so the overlay's identities are kept.
                // LOOK_OVERLAY_RAW_CHORD=1 = the old overlay path.
                let from_table = if !overlay_faces.contains(&host)
                    || !crate::boolean::diag::on("LOOK_OVERLAY_RAW_CHORD")
                {
                    let (host_side, edge_side_points) = if side == 1 {
                        (&left_points, &right_points)
                    } else {
                        (&right_points, &left_points)
                    };
                    table_edge_chord(
                        &incidence_authority,
                        &edge_lists,
                        partner,
                        surfaces
                            .get(&host)
                            .or_else(|| incidence_authority.region(host).map(|r| r.surface())),
                        host_side,
                        edge_side_points,
                        &canonical,
                        &ids,
                    )
                } else {
                    None
                };
                let table_used = from_table.is_some();
                super::witness::event_if("cover", "edge_chord_from_table", table_used); // @witness(cover.edge_chord_from_table)
                let curved = if table_used {
                    from_table
                } else {
                    let (host_side, edge_side_points) = if side == 1 {
                        (&left_points, &right_points)
                    } else {
                        (&right_points, &left_points)
                    };
                    exact_curved_chord(
                        surfaces.get(&host),
                        surfaces.get(&partner),
                        host_side,
                        edge_side_points,
                        square_side(partner, edge_side_points),
                        &canonical,
                        &ids,
                    )
                };
                super::witness::event_if("cover", "edge_arc_curved_kept", curved.is_some()); // @witness(cover.edge_arc_curved_kept)
                                                                                             // Named points ON E between the kept points become vertices of
                                                                                             // the host copy too (gridshell capcut_bare: the cutter's exact
                                                                                             // crossing with the inner rim lies on E but between two marched
                                                                                             // points; the polyline missed it by 4e-4 and the cutter line
                                                                                             // met it at an unnamed vertex).
                let curved = match curved {
                    Some(chord) if table_used => Some(chord),
                    Some(mut chord) => {
                        if let (Some(host_surface), Some(edge_surface), Some(edge_side)) = (
                            surfaces.get(&host),
                            surfaces.get(&partner),
                            square_side(partner, &chord.1),
                        ) {
                            let mut named: BTreeMap<u64, [f64; 3]> = BTreeMap::new();
                            for (seed, id) in seed_ids.iter() {
                                if let Some(model) = seed_models.get(seed) {
                                    named.entry(*id).or_insert(*model);
                                }
                            }
                            insert_named_on_edge(
                                host_surface,
                                edge_surface,
                                edge_side,
                                &mut chord,
                                named.into_iter(),
                            );
                        }
                        Some(chord)
                    }
                    other => other,
                };
                if let Some((host_uv, edge_uv, models, kept)) = curved {
                    if side == 1 {
                        left_points = host_uv;
                        right_points = edge_uv;
                    } else {
                        right_points = host_uv;
                        left_points = edge_uv;
                    }
                    canonical = models;
                    ids = kept;
                } else {
                    ends(&mut left_points);
                    ends(&mut right_points);
                    if canonical.len() > 2 {
                        canonical = vec![canonical[0], canonical[canonical.len() - 1]];
                    }
                    if ids.len() > 2 {
                        ids = vec![ids[0], ids[ids.len() - 1]];
                    }
                }
                super::witness::event("cover", "edge_arc_chord"); // @witness(cover.edge_arc_chord)
                                                                  // LOOK_EDGE_CHORD_TRACE=<ordinals> (debug only): the host copy
                                                                  // as it leaves this site.
                if super::diag::number("LOOK_EDGE_CHORD_TRACE", ordinal as u64) {
                    let host_points = if side == 1 {
                        &left_points
                    } else {
                        &right_points
                    };
                    for (index, id) in ids.iter().enumerate() {
                        eprintln!(
                            "EDGECHORD {ordinal} host={host:?} i={index} id={id:#x} uv={:?} p={:?}",
                            host_points.get(index),
                            canonical.get(index)
                        );
                    }
                }
                let key = (
                    host,
                    partner.0,
                    ids[0].min(ids[ids.len() - 1]),
                    ids[0].max(ids[ids.len() - 1]),
                );
                // The edge-side face's boundary already is E: the chord would
                // be a second edge between the same two points there. Only the
                // host takes it, once per (host face, end identities), and only
                // if the other leaf crosses the host along E (decided below).
                let host_points = if side == 1 { left_points } else { right_points };
                host_chords.insert(key);
                let entry = pending_chords.entry(key).or_insert_with(|| PendingChord {
                    host,
                    host_mid: match (host_points.first(), host_points.last()) {
                        (Some(a), Some(b)) => [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])],
                        _ => [0.5, 0.5],
                    },
                    arc: FaceArc {
                        points: host_points,
                        ids,
                        canonical,
                        partner: Some(partner.0),
                        origin: Some((ordinal, partner)),
                        also: Vec::new(),
                    },
                    edge_faces: Vec::new(),
                });
                if entry.edge_faces.iter().any(|(face, _)| *face == partner) {
                    // the same face traced E twice
                } else {
                    if !entry.edge_faces.is_empty() {
                        super::witness::event("cover", "edge_arc_shared"); // @witness(cover.edge_arc_shared)
                    }
                    entry.edge_faces.push((partner, edge_points));
                }
            }
            arc_fate(
                ordinal,
                arc,
                if side == 1 {
                    "edge_chord:host=left"
                } else {
                    "edge_chord:host=right"
                },
            );
            continue;
        }
        arc_fate(ordinal, arc, "kept:both_faces");
        arc_tick("emit");
        if drop_left {
            replaceable.insert((arc.pair.1, ordinal));
        }
        if drop_right {
            replaceable.insert((arc.pair.0, ordinal));
        }
        if !drop_left {
            out.entry(arc.pair.0).or_default().push(FaceArc {
                points: left_points,
                ids: ids.clone(),
                canonical: canonical.clone(),
                partner: Some(arc.pair.1 .0),
                origin: Some((ordinal, arc.pair.1)),
                also: Vec::new(),
            });
        }
        if !drop_right {
            out.entry(arc.pair.1).or_default().push(FaceArc {
                points: right_points,
                ids,
                canonical,
                partner: Some(arc.pair.0 .0),
                origin: Some((ordinal, arc.pair.0)),
                also: Vec::new(),
            });
        }
    }
    // Crossing or touching along E. Each edge-side face is sampled just
    // inside E (its edge-side points moved 1e-3 into the unit square) and
    // the point's side of the host surface is the sign of its offset along
    // the host normal at the nearest host point. Faces on opposite sides:
    // the other leaf crosses the host along E, the chord is a trace 1-cell.
    // Every face on one side: the other leaf only touches the host along E;
    // crossing E changes no side bit, so the host is not split there.
    // A single traced edge-side face has E's other face probed from the
    // leaf's topology (below); only when that fails is the chord kept.
    // The authored edge of the other leaf a chord follows: the loop edge of an
    // edge-side face whose two corners lie on the side its points ride.
    let edge_of = |face: (usize, u32), points: &[[f64; 2]]| -> Option<(usize, usize, usize)> {
        let Some(side) = square_side(face, points) else {
            return border_run(face, points).map(|(edge, _)| edge);
        };
        let domain = face_uv_domain(leaves, face);
        let leaf = leaves.get(face.0)?;
        let loop_ = leaf
            .boundary()
            .faces()
            .get(face.1 as usize)?
            .loop_()
            .to_vec();
        let loop_uv = authored_loop_uv(leaf, FaceRef::new(face.0, face.1))?;
        let on = |uv: &[f64; 2]| match side {
            0 => (uv[0] - domain.u[0]).abs() <= 1.0e-9,
            1 => (uv[0] - domain.u[1]).abs() <= 1.0e-9,
            2 => (uv[1] - domain.v[0]).abs() <= 1.0e-9,
            _ => (uv[1] - domain.v[1]).abs() <= 1.0e-9,
        };
        let count = loop_.len();
        let on_side: Vec<((usize, usize, usize), [f64; 2], [f64; 2])> = (0..count)
            .filter_map(|index| {
                let next = (index + 1) % count;
                let ua = *loop_uv.get(index)?;
                let ub = *loop_uv.get(next)?;
                if on(&ua) && on(&ub) {
                    let (a, b) = (loop_[index], loop_[next]);
                    Some(((face.0, a.min(b), a.max(b)), ua, ub))
                } else {
                    None
                }
            })
            .collect();
        match on_side.as_slice() {
            [] => None,
            [(edge, _, _)] => Some(*edge),
            many => {
                // Multi-span carrier side: multiple authored edges share this
                // domain boundary; pick the segment that actually contains
                // `points` (preventing chords of different spans from merging).
                let best = many
                    .iter()
                    .map(|&(edge, ua, ub)| {
                        let worst = points
                            .iter()
                            .map(|&p| point_segment_gap_uv(p, ua, ub))
                            .fold(0.0_f64, f64::max);
                        (worst, edge)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))?;
                (best.0 <= 1.0e-4).then_some(best.1)
            }
        }
    };
    let mut kept_chords: BTreeMap<(usize, u32), Vec<(Option<(usize, usize, usize)>, FaceArc)>> =
        BTreeMap::new();
    arc_tick("after_loop");
    for (name, spent) in arc_sections.borrow().iter() {
        eprintln!("PASSTIME arcs:{name} {spent:.1} ms");
    }
    if main_timing {
        let (comparisons, products, within) = retrace_cost.get();
        eprintln!(
            "RETRACECOST arcs={} comparisons={comparisons} la_x_lb={products} within_bound={within} kept_keys={}",
            trace_arcs.len(),
            kept_by_endpoints.len()
        );
    }
    main_lap("trace_arcs");
    for (_, chord) in pending_chords {
        let host_surface = surfaces.get(&chord.host).cloned();
        let mut sides: Vec<f64> = Vec::new();
        for (face, points) in &chord.edge_faces {
            let (Some(surface), Some(host_surface)) = (surfaces.get(face), host_surface.as_ref())
            else {
                continue;
            };
            let (Some(a), Some(b)) = (points.first(), points.last()) else {
                continue;
            };
            let mut probe = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            match square_side(*face, points) {
                Some(0) => probe[0] += 1.0e-3,
                Some(1) => probe[0] -= 1.0e-3,
                Some(2) => probe[1] += 1.0e-3,
                Some(_) => probe[1] -= 1.0e-3,
                None => {
                    let Some((_, inward)) = border_run(*face, points) else {
                        continue;
                    };
                    probe[0] += 1.0e-3 * inward[0];
                    probe[1] += 1.0e-3 * inward[1];
                }
            }
            let point = surface.subs(probe[0], probe[1]);
            use truck_geometry::prelude::{ParametricSurface3D, SearchNearestParameter};
            let Some((u, v)) = host_surface.search_nearest_parameter(
                point,
                Some((chord.host_mid[0], chord.host_mid[1])),
                20,
            ) else {
                continue;
            };
            let foot = host_surface.subs(u, v);
            let normal = host_surface.normal(u, v);
            let offset = (point - foot).dot(normal);
            if offset.is_finite() {
                sides.push(offset);
            }
        }
        // One traced side only: E's other face Q is known from the leaf's
        // own topology, so its side is probed the same way instead of keeping
        // the chord by default. Pieces of E traced from P and from Q end at
        // different arc points when the marches stop unmatched, so they never
        // share a chord key (cylinder | cone: the cone's base rim on the
        // coaxial r = 62 wall; one-sided chords kept, R4 flipped across them).
        if sides.len() == 1 && chord.edge_faces.len() == 1 {
            let completed = (|| -> Option<f64> {
                use truck_geometry::prelude::{ParametricSurface3D, SearchNearestParameter};
                let (face, points) = chord.edge_faces.first()?;
                let edge = edge_of(*face, points)?;
                let leaf = leaves.get(edge.0)?;
                let faces = leaf.boundary().faces();
                let (other, segment) =
                    faces.iter().enumerate().find_map(|(index, candidate)| {
                        if index as u32 == face.1 {
                            return None;
                        }
                        let loop_ = candidate.loop_();
                        let count = loop_.len();
                        (0..count)
                            .find(|&k| {
                                let (a, b) = (loop_[k], loop_[(k + 1) % count]);
                                a.min(b) == edge.1 && a.max(b) == edge.2
                            })
                            .map(|k| (index as u32, k))
                    })?;
                let other_key = (edge.0, other);
                let other_surface = surfaces.get(&other_key)?;
                let face_surface = surfaces.get(face)?;
                let host_surface = host_surface.as_ref()?;
                let loop_uv = authored_loop_uv(leaf, FaceRef::new(edge.0, other))?;
                let count = loop_uv.len();
                let (ua, ub) = (*loop_uv.get(segment)?, *loop_uv.get((segment + 1) % count)?);
                let (_, inward) = border_run(other_key, &[ua, ub])?;
                let (a, b) = (points.first()?, points.last()?);
                let mid = face_surface.subs(0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]));
                let (u, v) = other_surface.search_nearest_parameter(
                    mid,
                    Some((0.5 * (ua[0] + ub[0]), 0.5 * (ua[1] + ub[1]))),
                    20,
                )?;
                // The projection must land on E itself (Q passes through the
                // chord's midpoint), within the identity band.
                let mid_pt = [mid.x, mid.y, mid.z];
                if (other_surface.subs(u, v) - mid).magnitude() > same_point(&[mid_pt]) {
                    return None;
                }
                let point = other_surface.subs(u + 1.0e-3 * inward[0], v + 1.0e-3 * inward[1]);
                let (hu, hv) = host_surface.search_nearest_parameter(
                    point,
                    Some((chord.host_mid[0], chord.host_mid[1])),
                    20,
                )?;
                let offset = (point - host_surface.subs(hu, hv)).dot(host_surface.normal(hu, hv));
                let exact = super::incidence::exact_at(&[[point.x, point.y, point.z]]);
                (offset.is_finite() && offset.abs() > exact).then_some(offset)
            })();
            if let Some(offset) = completed {
                super::witness::event("cover", "edge_chord_side_completed"); // @witness(cover.edge_chord_side_completed)
                sides.push(offset);
            }
        }
        {
            if super::diag::face("LOOK_FACE_ARCS", chord.host.0, chord.host.1) {
                eprintln!(
                    "CHORDSIDE host={:?} faces={:?} offsets={:?}",
                    chord.host,
                    chord
                        .edge_faces
                        .iter()
                        .map(|(face, _)| *face)
                        .collect::<Vec<_>>(),
                    sides
                );
            }
        }
        let touching = sides.len() >= 2
            && (sides.iter().all(|offset| *offset > 0.0)
                || sides.iter().all(|offset| *offset < 0.0));
        super::witness::event_if("cover", "edge_chord_sides_incomplete", sides.len() < 2); // @witness(cover.edge_chord_sides_incomplete)
        super::witness::event_if("cover", "edge_chord_touching", touching); // @witness(cover.edge_chord_touching)
        if !touching {
            let edge = chord
                .edge_faces
                .iter()
                .find_map(|(face, points)| edge_of(*face, points));
            kept_chords
                .entry(chord.host)
                .or_default()
                .push((edge, chord.arc));
        }
    }
    // Chords along one authored edge E of the other leaf, traced from both
    // faces of E and in pieces, overlap on the host: overlapping trace 1-cells
    // flip a side bit more than once (R4 T3 conflict), and pieces of a curved
    // E form thin triangles of chords. Per host, chords of one edge E are
    // merged: every distinct endpoint is ordered by its model distance from
    // E's first vertex and each consecutive pair becomes one chord, once.
    // Every chord endpoint per authored edge E, for splitting E on the
    // other leaf's faces below.
    main_lap("pending_chords");
    let mut edge_points: BTreeMap<(usize, usize, usize), Vec<(u64, [f64; 3])>> = BTreeMap::new();
    // Imprint chords subdivided on a bowing host chart split the guest's
    // authored edge at the same ids (see [`ImprintBow`]).
    for (edge, points) in &imprint_bow.edges {
        edge_points
            .entry(*edge)
            .or_default()
            .extend(points.iter().copied());
    }
    // The id pairs of every chord emitted on a host, per authored edge E, each
    // with its host's leaf: the stretches of E that lie on a host, and only
    // those, flip that host's bit. One E can lie on hosts of several leaves
    // (a rim along faces of two other bodies), so the leaf belongs to the
    // stretch, not to E.
    let mut edge_pairs: BTreeMap<
        (usize, usize, usize),
        BTreeMap<(u64, u64), crate::boolean::nary::LeafSet>,
    > = BTreeMap::new();
    let note_pair = |pairs: &mut BTreeMap<(u64, u64), crate::boolean::nary::LeafSet>,
                     pair: (u64, u64),
                     leaf: usize| {
        let set = pairs.entry(pair).or_default();
        let had_other = !set.is_empty() && !set.contains(leaf);
        set.insert(leaf);
        super::witness::event_if("cover", "edge_pair_two_host_leaves", had_other);
        // @witness(cover.edge_pair_two_host_leaves)
    };
    let mut emitted: Vec<((usize, u32), FaceArc)> = Vec::new();
    for (host, chords) in kept_chords {
        for (edge, chord) in &chords {
            if let Some(edge) = edge {
                // LOOK_EDGE_HOST_TRACE=<vertex,..> (debug only): which host's
                // chord makes an authored edge a crossing of that host.
                if super::diag::number("LOOK_EDGE_HOST_TRACE", edge.1 as u64)
                    || super::diag::number("LOOK_EDGE_HOST_TRACE", edge.2 as u64)
                {
                    eprintln!(
                        "EDGEHOST edge={edge:?} host={host:?} chord_ids={:x?} partner={:?} origin={:?}",
                        chord.ids, chord.partner, chord.origin
                    );
                }
                let list = edge_points.entry(*edge).or_default();
                for (id, model) in chord.ids.iter().zip(chord.canonical.iter()) {
                    if !list.iter().any(|(existing, _)| existing == id) {
                        list.push((*id, *model));
                    }
                }
            }
        }
        let mut groups: Vec<(Option<(usize, usize, usize)>, Vec<FaceArc>)> = Vec::new();
        for (edge, chord) in chords {
            match edge.and_then(|edge| groups.iter().position(|(key, _)| *key == Some(edge))) {
                Some(index) => groups[index].1.push(chord),
                None => groups.push((edge, vec![chord])),
            }
        }
        for (edge, group) in groups {
            let origin_point = edge
                .and_then(|(leaf, lo, _)| leaves.get(leaf)?.boundary().vertices().get(lo).copied());
            // The authored edge's own vertices are chord ends where a seed
            // with a uv on the host sits at them (to rounding): the edge is
            // known exactly, so its stretch on the host runs vertex to
            // vertex, whatever the march along it reached. A triangle cap
            // carried as a quad stops an edge-riding march early (drivetrain
            // m014: leaf 3's rim edge 2-4 on coplanar facet 2:0 reached 0.7%
            // of the facet, so 2:0 was never split at the rim).
            let mut vertex_ends: Vec<(u64, [f64; 2], [f64; 3])> = Vec::new();
            if let Some((leaf, lo, hi)) = edge {
                for vertex in [lo, hi] {
                    let Some(point) = leaves
                        .get(leaf)
                        .and_then(|solid| solid.boundary().vertices().get(vertex).copied())
                    else {
                        continue;
                    };
                    let found = trace
                        .seeds
                        .iter()
                        .filter_map(|seed| {
                            let gap = ((seed.model[0] - point[0]).powi(2)
                                + (seed.model[1] - point[1]).powi(2)
                                + (seed.model[2] - point[2]).powi(2))
                            .sqrt();
                            if gap > super::incidence::exact_at(&[seed.model, point]) {
                                return None;
                            }
                            let uv = seed.uv_on(host)?;
                            let id = *seed_ids.get(&seed.id)?;
                            let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                            Some((gap, (id, uv, model)))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, entry)| entry);
                    if let Some(end) = found {
                        vertex_ends.push(end);
                    }
                }
            }
            let extends = !vertex_ends.is_empty()
                && vertex_ends
                    .iter()
                    .any(|(id, _, _)| !group.iter().any(|chord| chord.ids.contains(id)));
            if extends {
                super::witness::event("cover", "edge_chord_vertex_end"); // @witness(cover.edge_chord_vertex_end)
            }
            // Both vertices of a straight authored edge on the host: the chord
            // is that edge, vertex to vertex. Interior points from partial
            // marches along it would split it on the host only, while the
            // other leaf's faces keep the authored edge whole (drivetrain
            // m014 facet 2:3: pieces at u 0.035 and 0.557).
            let straight = edge.is_some_and(|(leaf, lo, hi)| {
                leaves.get(leaf).is_some_and(|solid| {
                    solid.boundary().faces().iter().any(|face| {
                        let loop_ = face.loop_();
                        let count = loop_.len();
                        (0..count).any(|i| {
                            let (a, b) = (loop_[i], loop_[(i + 1) % count]);
                            ((a == lo && b == hi) || (a == hi && b == lo))
                                && matches!(
                                    face.carriers().get(i),
                                    Some(super::nary::CarrierClass::Line)
                                )
                        })
                    })
                })
            });
            let whole = vertex_ends.len() == 2 && straight;
            let (Some(origin_point), true) = (origin_point, group.len() > 1 || extends || whole)
            else {
                if let Some(edge) = edge {
                    let pairs = edge_pairs.entry(edge).or_default();
                    for chord in &group {
                        // A kept curved chord (LOOK_CURVED_CHORD) changes geometry
                        // and splits only, never flip semantics: E's faces get the
                        // same end-to-end pair as a plain chord. Flipping every
                        // piece swapped the leaf-0 bits of two fragments on
                        // power_unit m002 face 5:30 (chord 367, host 0:64);
                        // with the end pair, which no longer names a 1-cell once
                        // E is split, the member constructs as without the flag.
                        if let (Some(&a), Some(&b)) = (chord.ids.first(), chord.ids.last()) {
                            note_pair(pairs, (a.min(b), a.max(b)), host.0);
                        }
                    }
                }
                emitted.extend(group.into_iter().map(|chord| (host, chord)));
                continue;
            };
            super::witness::event_by("cover", "edge_chords_merged", group.len() as u64); // @witness(cover.edge_chords_merged)
                                                                                         // (t along the line, id, uv, model, partner, origin)
            let mut ends: Vec<(f64, u64, [f64; 2], [f64; 3])> = Vec::new();
            for chord in &group {
                for (index, uv) in chord.points.iter().enumerate() {
                    let (Some(&id), Some(&model)) =
                        (chord.ids.get(index), chord.canonical.get(index))
                    else {
                        continue;
                    };
                    if ends.iter().any(|end| end.1 == id) {
                        continue;
                    }
                    let t = ((model[0] - origin_point[0]).powi(2)
                        + (model[1] - origin_point[1]).powi(2)
                        + (model[2] - origin_point[2]).powi(2))
                    .sqrt();
                    ends.push((t, id, *uv, model));
                }
            }
            if whole {
                super::witness::event("cover", "edge_chord_whole_edge"); // @witness(cover.edge_chord_whole_edge)
                ends.clear();
            }
            if extends || whole {
                for (id, uv, model) in &vertex_ends {
                    if ends.iter().any(|end| end.1 == *id) {
                        continue;
                    }
                    let t = ((model[0] - origin_point[0]).powi(2)
                        + (model[1] - origin_point[1]).powi(2)
                        + (model[2] - origin_point[2]).powi(2))
                    .sqrt();
                    ends.push((t, *id, *uv, *model));
                }
            }
            ends.sort_by(|left, right| left.0.total_cmp(&right.0));
            let template = &group[0];
            for pair in ends.windows(2) {
                let (first, second) = (&pair[0], &pair[1]);
                if first.1 == second.1 || (second.0 - first.0).abs() <= 1.0e-15 {
                    continue;
                }
                if let Some(edge) = edge {
                    note_pair(
                        edge_pairs.entry(edge).or_default(),
                        (first.1.min(second.1), first.1.max(second.1)),
                        host.0,
                    );
                }
                emitted.push((
                    host,
                    FaceArc {
                        points: vec![first.2, second.2],
                        ids: vec![first.1, second.1],
                        canonical: vec![first.3, second.3],
                        partner: template.partner,
                        origin: template.origin,
                        also: Vec::new(),
                    },
                ));
            }
        }
    }
    // A chord whose two ends both lie within tau_in of one border edge of its
    // host (a straight segment between two authored corners) is that border
    // edge, not a crossing: the other leaf's outline runs along the host's
    // own edge to within tolerance. It is dropped, and the border edge is
    // split at its interior endpoint(s) on both faces that share the edge
    // (the host and its neighbour across it), so both leaves name the border
    // by the same chain of identities.
    main_lap("kept_chords");
    let mut border_points: Vec<((usize, u32), usize, usize, u64, [f64; 3])> = Vec::new();
    for (host, chord) in emitted {
        let (Some(&a_model), Some(&b_model)) = (chord.canonical.first(), chord.canonical.last())
        else {
            out.entry(host).or_default().push(chord);
            continue;
        };
        // In the host's own parameters a border edge is a straight segment
        // between two loop corners; a chord whose two ends both lie on the
        // same such segment (to 1e-6 in uv) runs along the host's true,
        // curved border, which the mesh draws as the straight segment
        // between the corners.
        let (Some(&a_uv), Some(&b_uv)) = (chord.points.first(), chord.points.last()) else {
            out.entry(host).or_default().push(chord);
            continue;
        };
        let along_border = leaves.get(host.0).and_then(|leaf| {
            let face = leaf.boundary().faces().get(host.1 as usize)?;
            let loop_ = face.loop_();
            let count = loop_.len();
            let loop_uv = authored_loop_uv(leaf, FaceRef::new(host.0, host.1))?;
            let point = |index: usize| {
                leaf.boundary()
                    .vertices()
                    .get(index)
                    .map(|v| Point3::new(v[0], v[1], v[2]))
            };
            let uv_gap = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let length2 = dx * dx + dy * dy;
                if !(length2 > 0.0) {
                    return f64::INFINITY;
                }
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2).clamp(0.0, 1.0);
                ((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)).sqrt()
            };
            (0..count).find_map(|index| {
                let next = (index + 1) % count;
                let (lo, hi) = (loop_[index], loop_[next]);
                let (ua, ub) = (*loop_uv.get(index)?, *loop_uv.get(next)?);
                // EVERY point on the segment, not only the ends: a curved
                // arc can leave a straight border edge and come back to it
                // (gridshell body_shell: the inner rim crosses outer cap
                // triangle 0:98's diagonal twice; its ends-only test dropped
                // the rim's host chord, R6 non-manifold).
                // `LOOK_BORDER_CHORD_ENDS_ONLY=1` = old.
                // The chord leaves the edge: it is on this face only if it
                // leaves INTO the face (body_shell: the inner rim bulges into
                // outer cap triangle 0:98 and cuts it). A chord bulging
                // outward is not on this face (glazing 1:313-315: kept, its
                // cells were used 4x) and goes as before.
                let inside_loop = |p: [f64; 2]| {
                    let mut inside = false;
                    for i in 0..loop_uv.len() {
                        let (a, b) = (loop_uv[i], loop_uv[(i + 1) % loop_uv.len()]);
                        if (a[1] > p[1]) != (b[1] > p[1]) {
                            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                            if x > p[0] {
                                inside = !inside;
                            }
                        }
                    }
                    inside
                };
                // OPT-IN (LOOK_BORDER_CHORD_INTERIOR=1): it fixes gridshell
                // body_shell but sends glazing to R3; the incidence authority
                // decides this once (docs/INCIDENCE_AUTHORITY_PLAN.md).
                // P2 fact I2: the
                // authority decides in 3D. The chord cuts the face iff some
                // point is off E's exact curve (beyond a tight band) AND
                // inside the face's trim; otherwise it lies along E.
                let authority = incidence_i2.as_ref().map(|incidence| {
                    !incidence.chord_cuts(
                        host,
                        super::incidence::EdgeKey::new(host.0, lo, hi),
                        &chord.points,
                    )
                });
                let all_on = if let Some(along) = authority {
                    along
                } else {
                    !crate::boolean::diag::on("LOOK_BORDER_CHORD_INTERIOR")
                    // interior points: march noise along a border stays far
                    // under 1e-4 in uv; a curve that leaves the edge does not
                    || chord.points.iter().all(|p| uv_gap(*p, ua, ub) <= 1.0e-4)
                    || !chord
                        .points
                        .iter()
                        .filter(|p| uv_gap(**p, ua, ub) > 1.0e-4)
                        .all(|p| inside_loop(*p))
                };
                if uv_gap(a_uv, ua, ub) <= 1.0e-6
                    && uv_gap(b_uv, ua, ub) <= 1.0e-6
                    && !all_on
                    && super::diag::on("LOOK_BORDER_CHORD_TRACE")
                {
                    let worst = chord.points.iter().map(|p| uv_gap(*p, ua, ub)).fold(0.0f64, f64::max);
                    eprintln!(
                        "BORDERCHORD host={host:?} n={} worst_uv={worst:e} origin={:?} ends={:x?}/{:x?}",
                        chord.points.len(),
                        chord.origin,
                        chord.ids.first(),
                        chord.ids.last()
                    );
                }
                if uv_gap(a_uv, ua, ub) <= 1.0e-6 && uv_gap(b_uv, ua, ub) <= 1.0e-6 && all_on {
                    Some((lo, hi, point(lo)?, point(hi)?))
                } else {
                    None
                }
            })
        });
        let _ = (a_model, b_model);
        match along_border {
            Some((lo, hi, pa, pb)) => {
                super::witness::event("cover", "chord_on_border_dropped"); // @witness(cover.chord_on_border_dropped)
                for (id, model) in chord.ids.iter().zip(chord.canonical.iter()) {
                    let m = Point3::new(model[0], model[1], model[2]);
                    let corner_tol = super::incidence::exact_at(&[
                        *model,
                        [pa.x, pa.y, pa.z],
                        [pb.x, pb.y, pb.z],
                    ]);
                    let at_corner =
                        (m - pa).magnitude() <= corner_tol || (m - pb).magnitude() <= corner_tol;
                    if !at_corner
                        && !border_points
                            .iter()
                            .any(|entry| entry.0 == host && entry.3 == *id)
                    {
                        border_points.push((host, lo, hi, *id, *model));
                    }
                }
            }
            None => out.entry(host).or_default().push(chord),
        }
    }
    // A seed on an authored edge E that one face of E uses as an arc point
    // must split E on every face of E: where the crossing curve ends at E on
    // one side only (the other leaf's own edge meets E there), the face
    // across E has no arc at the seed and keeps E whole, so E's 1-cells never
    // pair. Such points join the border points, which split E on each face
    // bordering it.
    {
        let mut seed_edges: BTreeMap<u64, Vec<(usize, usize, usize)>> = BTreeMap::new();
        let mut seed_model: BTreeMap<u64, [f64; 3]> = BTreeMap::new();
        for seed in &trace.seeds {
            let (Some(&id), Some(&model)) = (seed_ids.get(&seed.id), seed_models.get(&seed.id))
            else {
                continue;
            };
            let edge = (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi);
            let edge_key = super::incidence::EdgeKey::new(edge.0, edge.1, edge.2);
            let canonical_id = table
                .edge_lists
                .renamed(id)
                .map_or(id, |(winner, _)| winner);
            if !table
                .edge_lists
                .points(edge_key)
                .iter()
                .any(|q| q.id == id || q.id == canonical_id)
            {
                continue;
            }
            let list = seed_edges.entry(id).or_default();
            if !list.contains(&edge) {
                list.push(edge);
            }
            seed_model.entry(id).or_insert(model);
        }
        // Also by geometry: a point of an arc (end or interior) lying on one
        // of its face's authored edges (in the face's uv, away from the
        // edge's corners) is a point of that edge whatever produced it - an
        // edge of the other leaf crossing this edge (edge-edge contact) names
        // the point after its own edge.
        for (key, arcs) in &out {
            let Some(leaf) = leaves.get(key.0) else {
                continue;
            };
            let Some(face) = leaf.boundary().faces().get(key.1 as usize) else {
                continue;
            };
            let Some(loop_uv) = authored_loop_uv(leaf, FaceRef::new(key.0, key.1)) else {
                continue;
            };
            let loop_ = face.loop_();
            let count = loop_.len();
            if count == 0 || loop_uv.len() != count {
                continue;
            }
            for arc in arcs {
                for ((&id, &uv), &model) in arc
                    .ids
                    .iter()
                    .zip(arc.points.iter())
                    .zip(arc.canonical.iter())
                {
                    if !(SHARED_ID_BASE..SHARED_ARC_BASE).contains(&id) {
                        continue;
                    }
                    for index in 0..count {
                        let (ua, ub) = (loop_uv[index], loop_uv[(index + 1) % count]);
                        let (dx, dy) = (ub[0] - ua[0], ub[1] - ua[1]);
                        let length2 = dx * dx + dy * dy;
                        if !(length2 > 0.0) {
                            continue;
                        }
                        let t = ((uv[0] - ua[0]) * dx + (uv[1] - ua[1]) * dy) / length2;
                        if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
                            continue;
                        }
                        let gap = ((uv[0] - ua[0] - t * dx).powi(2)
                            + (uv[1] - ua[1] - t * dy).powi(2))
                        .sqrt();
                        if gap > 1.0e-9 {
                            continue;
                        }
                        let (lo, hi) = (loop_[index], loop_[(index + 1) % count]);
                        let list = seed_edges.entry(id).or_default();
                        if !list.iter().any(|e| {
                            e.0 == key.0 && e.1.min(e.2) == lo.min(hi) && e.1.max(e.2) == lo.max(hi)
                        }) {
                            list.push((key.0, lo, hi));
                        }
                        seed_model.entry(id).or_insert(model);
                    }
                }
            }
        }
        let face_ids: BTreeMap<(usize, u32), BTreeSet<u64>> = out
            .iter()
            .map(|(key, arcs)| {
                (
                    *key,
                    arcs.iter()
                        .filter(|arc| !is_degenerate_point_contact(arc))
                        .flat_map(|arc| arc.ids.iter().copied())
                        .collect(),
                )
            })
            .collect();
        let mut added = 0u64;
        for (key, ids) in &face_ids {
            let Some(leaf) = leaves.get(key.0) else {
                continue;
            };
            let Some(face) = leaf.boundary().faces().get(key.1 as usize) else {
                continue;
            };
            let loop_ = face.loop_();
            let count = loop_.len();
            let has_edge = |face_loop: &[usize], lo: usize, hi: usize| {
                let n = face_loop.len();
                (0..n).any(|index| {
                    let (a, b) = (face_loop[index], face_loop[(index + 1) % n]);
                    (a == lo && b == hi) || (a == hi && b == lo)
                })
            };
            for id in ids {
                let (Some(edges), Some(&model)) = (seed_edges.get(id), seed_model.get(id)) else {
                    continue;
                };
                for &(edge_leaf, lo, hi) in edges {
                    if edge_leaf != key.0 || count == 0 || !has_edge(loop_, lo, hi) {
                        continue;
                    }
                    let missing =
                        leaf.boundary()
                            .faces()
                            .iter()
                            .enumerate()
                            .any(|(index, other)| {
                                index as u32 != key.1
                                    && has_edge(other.loop_(), lo, hi)
                                    && !face_ids
                                        .get(&(key.0, index as u32))
                                        .is_some_and(|other_ids| other_ids.contains(id))
                            });
                    if missing
                        && !border_points.iter().any(|entry| {
                            entry.0 .0 == key.0 && entry.1 == lo && entry.2 == hi && entry.3 == *id
                        })
                    {
                        border_points.push((*key, lo, hi, *id, model));
                        added += 1;
                    }
                }
            }
        }
        if added > 0 {
            super::witness::event_by("cover", "one_sided_edge_seed_split", added);
            // @witness(cover.one_sided_edge_seed_split)
        }
    }
    for (face_key, uv, id, model) in both_border_cross_endpoints {
        let Some(leaf) = leaves.get(face_key.0) else {
            continue;
        };
        let Some(face) = leaf.boundary().faces().get(face_key.1 as usize) else {
            continue;
        };
        let Some(loop_uv) = authored_loop_uv(leaf, FaceRef::new(face_key.0, face_key.1)) else {
            continue;
        };
        let loop_ = face.loop_();
        let count = loop_.len();
        if count == 0 || loop_uv.len() != count {
            continue;
        }
        let uv_tol = face_uv_tol(leaf, face_key.1);
        for index in 0..count {
            let (ua, ub) = (loop_uv[index], loop_uv[(index + 1) % count]);
            let (dx, dy) = (ub[0] - ua[0], ub[1] - ua[1]);
            let length2 = dx * dx + dy * dy;
            if !(length2 > 0.0) {
                continue;
            }
            let length = length2.sqrt();
            let margin = (uv_tol / length).clamp(1.0e-9, 0.1); // H-3: dimensionless edge parameter interior margin
            let t = ((uv[0] - ua[0]) * dx + (uv[1] - ua[1]) * dy) / length2;
            if !(t > margin && t < 1.0 - margin) {
                continue;
            }
            let gap = ((uv[0] - ua[0] - t * dx).powi(2) + (uv[1] - ua[1] - t * dy).powi(2)).sqrt();
            if gap > uv_tol {
                continue;
            }
            let (lo, hi) = (loop_[index], loop_[(index + 1) % count]);
            if !border_points.iter().any(|entry| {
                entry.0 .0 == face_key.0
                    && entry.1.min(entry.2) == lo.min(hi)
                    && entry.1.max(entry.2) == lo.max(hi)
                    && entry.3 == id
            }) {
                border_points.push((face_key, lo, hi, id, model));
            }
        }
    }
    main_lap("border_points_collect");
    for (host, lo, hi, id, model) in border_points {
        let Some(leaf) = leaves.get(host.0) else {
            continue;
        };
        for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
            let loop_ = face.loop_();
            let count = loop_.len();
            let Some(position) = (0..count).find(|&index| {
                let (a, b) = (loop_[index], loop_[(index + 1) % count]);
                (a == lo && b == hi) || (a == hi && b == lo)
            }) else {
                continue;
            };
            let key = (host.0, face_index as u32);
            let Some(loop_uv) = authored_loop_uv(leaf, FaceRef::new(key.0, key.1)) else {
                continue;
            };
            let (Some(&uv_a), Some(&uv_b)) =
                (loop_uv.get(position), loop_uv.get((position + 1) % count))
            else {
                continue;
            };
            if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
                if let Ok(face_surface) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                    slot.insert(face_surface.surface);
                }
            }
            let Some(surface) = surfaces.get(&key) else {
                continue;
            };
            use truck_geometry::prelude::SearchNearestParameter;
            let (dx, dy) = (uv_b[0] - uv_a[0], uv_b[1] - uv_a[1]);
            let length2 = dx * dx + dy * dy;
            if !(length2 > 0.0) {
                continue;
            }
            // The point on the edge's uv segment nearest the projection. When
            // the projection fails (a degenerate chart near a collinear
            // corner), the point's position along the edge between its two
            // authored vertices stands in for it.
            let t = match surface.search_nearest_parameter(
                Point3::new(model[0], model[1], model[2]),
                None,
                20,
            ) {
                Some((u, v)) => {
                    (((u - uv_a[0]) * dx + (v - uv_a[1]) * dy) / length2).clamp(0.0, 1.0)
                }
                None => {
                    let vertices = leaf.boundary().vertices();
                    let (Some(start), Some(finish)) = (
                        vertices.get(loop_[position]),
                        vertices.get(loop_[(position + 1) % count]),
                    ) else {
                        continue;
                    };
                    let d = |p: &[f64; 3], q: &[f64; 3]| {
                        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2))
                            .sqrt()
                    };
                    let (to_start, to_finish) = (d(&model, start), d(&model, finish));
                    if !(to_start + to_finish > 0.0) {
                        continue;
                    }
                    super::witness::event("cover", "border_split_by_edge_length"); // @witness(cover.border_split_by_edge_length)
                    to_start / (to_start + to_finish)
                }
            };
            // The 2D nearest-point search can land off the side on a cap
            // triangle chart (gridshell coaxial_pair: cap 0:62 lost a seed its
            // band neighbour carried); the edge's own uv side is searched in
            // 1D when the 2D answer is off the surface.
            let mut t = t;
            {
                let at = surface.subs(uv_a[0] + t * dx, uv_a[1] + t * dy);
                let miss = ((at.x - model[0]).powi(2)
                    + (at.y - model[1]).powi(2)
                    + (at.z - model[2]).powi(2))
                .sqrt();
                if miss > 1.0e-6 {
                    let (found, gap) = side_param(surface, uv_a, uv_b, model);
                    if gap < miss {
                        t = found;
                        super::witness::event("cover", "border_spike_side_param");
                        // @witness(cover.border_spike_side_param)
                    }
                }
            }
            if t <= 1.0e-9 || t >= 1.0 - 1.0e-9 {
                continue;
            }
            let on_edge = [uv_a[0] + t * dx, uv_a[1] + t * dy];
            // The spike's edge point must BE the split point on this face:
            // a point that projects onto this face's copy of the edge from
            // far away is not on it (glazing: edge-chord arc 76's points
            // landed 72 mm off on face 1:314's u = 1 side, ~1000 off-surface
            // cells at R3).
            let at = surface.subs(on_edge[0], on_edge[1]);
            let miss =
                ((at.x - model[0]).powi(2) + (at.y - model[1]).powi(2) + (at.z - model[2]).powi(2))
                    .sqrt();
            // A real split point lies on the edge to rounding (S9a).
            let split_tol = super::incidence::InputUncertainty::from_tau_in(1.0e-6) // H-3: border split tolerance
                .capped_by_feature(1.0e-6, 1.0e-6) // H-3: feature-scaled split cap
                .max(super::incidence::ArithmeticBound::of_coords(&[model]).as_f64());
            if !(miss <= split_tol) {
                super::witness::event("cover", "border_spike_off_face_skipped"); // @witness(cover.border_spike_off_face_skipped)
                continue;
            }
            super::witness::event("cover", "border_split_point"); // @witness(cover.border_split_point)
            out.entry(key)
                .or_default()
                .push(FaceArc::border_split(on_edge, id, model));
        }
    }
    // E stays one authored edge on the faces of its own leaf, while the host
    // splits it into a chain at every chord endpoint: a T-junction R6 cannot
    // weld. Each face bordering E takes a direct boundary split point at every
    // endpoint not at its corner; the arrangement inserts it directly into
    // `ring_ends`, so E is split at the same identities on both leaves with no
    // synthetic interior spike or trace 1-cell.
    // A switch point P on a shared edge is where a transversal curve of two
    // of the four faces meets the edge; the march along that curve stalls
    // just short of P, where the two faces become tangent (airbox m000: arc
    // 123, lip 1:126 x duct 0:6, ends 2e-8 in uv inside both faces and is
    // dropped as a slit, so neither leaf's edge is split where the crossing
    // starts). By construction P takes the identity of that curve's end
    // nearest to it (within 1e-3 mm), the curve ends exactly at P on every
    // face carrying it, and both leaves' edges are split at P on all four
    // faces (the edge-split pass below). No curve end near P: no split.
    main_lap("border_points");
    let mut placed_switches: Vec<[f64; 3]> = Vec::new();
    for (faces, edges, switch) in &shared_switches {
        let p = switch.model;
        let gap = |q: [f64; 3]| {
            ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt()
        };
        if placed_switches
            .iter()
            .any(|q| gap(*q) <= same_point(&[*q, p]))
        {
            continue;
        }
        // The curve: a kept arc between two of the four faces whose end is
        // nearest P (within 1 mm) and lies on that face's edge segment to
        // 1e-6 in uv (the stalled march hugs the edge).
        let mut nearest: Option<(u64, f64, usize, [f64; 2])> = None;
        for (slot, face) in faces.iter().enumerate() {
            let Some(leaf) = leaves.get(face.0) else {
                continue;
            };
            let Some((_, sa, sb, _)) = border_segment_at(leaf, *face, switch.uv[slot]) else {
                continue;
            };
            for arc in out.get(face).map(|arcs| arcs.as_slice()).unwrap_or(&[]) {
                let Some((_, partner)) = arc.origin else {
                    continue;
                };
                if !faces.contains(&partner) {
                    continue;
                }
                let count = arc.canonical.len();
                for index in [0, count.saturating_sub(1)] {
                    let (Some(q), Some(&id), Some(&uv)) = (
                        arc.canonical.get(index),
                        arc.ids.get(index),
                        arc.points.get(index),
                    ) else {
                        continue;
                    };
                    let d = gap(*q);
                    if crate::boolean::diag::on("LOOK_BB_TRACE") && d <= 1.0 {
                        eprintln!(
                            "BBNEAR p={p:?} face={face:?} id={id:#x} d={d:.3e} seg_gap={:.3e}",
                            point_segment_gap_uv(uv, sa, sb)
                        );
                    }
                    if d <= 1.0
                        && point_segment_gap_uv(uv, sa, sb) <= 1.0e-6
                        && nearest.is_none_or(|(_, best, _, _)| d < best)
                    {
                        nearest = Some((id, d, slot, uv));
                    }
                }
            }
        }
        let Some((id, distance, arc_slot, arc_uv)) = nearest else {
            super::witness::event("cover", "shared_edge_switch_no_curve"); // @witness(cover.shared_edge_switch_no_curve)
            continue;
        };
        // P': the curve end projected onto E on the arc's face (uv closest
        // point of the edge segment, evaluated), then placed on all four
        // faces by a 1D search along each face's own segment for E.
        let placed = (|| -> Option<([f64; 3], [[f64; 2]; 4])> {
            let mut uvs = [[0.0; 2]; 4];
            let face = faces[arc_slot];
            let leaf = leaves.get(face.0)?;
            let (_, sa, sb, _) = border_segment_at(leaf, face, switch.uv[arc_slot])?;
            let (dx, dy) = (sb[0] - sa[0], sb[1] - sa[1]);
            let length2 = dx * dx + dy * dy;
            if !(length2 > 0.0) {
                return None;
            }
            let t =
                (((arc_uv[0] - sa[0]) * dx + (arc_uv[1] - sa[1]) * dy) / length2).clamp(0.0, 1.0);
            let on_edge = [sa[0] + t * dx, sa[1] + t * dy];
            let point = surfaces.get(&face)?.subs(on_edge[0], on_edge[1]);
            let model = [point.x, point.y, point.z];
            for (slot, other) in faces.iter().enumerate() {
                if slot == arc_slot {
                    uvs[slot] = on_edge;
                    continue;
                }
                let leaf = leaves.get(other.0)?;
                let (_, oa, ob, _) = border_segment_at(leaf, *other, switch.uv[slot])?;
                uvs[slot] = invert_on_uv_segment(surfaces.get(other)?, oa, ob, model)?;
            }
            Some((model, uvs))
        })();
        let Some((model, uvs)) = placed else {
            super::witness::event("cover", "shared_edge_switch_unplaced"); // @witness(cover.shared_edge_switch_unplaced)
            continue;
        };
        if crate::boolean::diag::on("LOOK_BB_TRACE") {
            eprintln!(
                "BBSWITCH faces={faces:?} edges={edges:?} station={} p={p:?} id={id:#x} gap={distance:.3e} placed={model:?}",
                switch.station
            );
        }
        super::witness::event("cover", "shared_edge_switch_placed"); // @witness(cover.shared_edge_switch_placed)
        placed_switches.push(p);
        let p = model;
        for (slot, face) in faces.iter().enumerate() {
            let Some(arcs) = out.get_mut(face) else {
                continue;
            };
            for arc in arcs.iter_mut() {
                for index in 0..arc.ids.len() {
                    if arc.ids[index] == id {
                        if let Some(c) = arc.canonical.get_mut(index) {
                            *c = p;
                        }
                        if let Some(uv) = arc.points.get_mut(index) {
                            *uv = uvs[slot];
                        }
                    }
                }
            }
        }
        for edge in edges {
            let list = edge_points.entry(*edge).or_default();
            if !list.iter().any(|(existing, _)| *existing == id) {
                list.push((id, p));
            }
        }
    }
    main_lap("switches");
    // The faces of each authored edge, per leaf, built once: ascending face
    // order, each face's first loop position on the edge (what a scan of
    // every face of the leaf for every listed edge found).
    let mut adjacency: BTreeMap<
        usize,
        std::collections::HashMap<(usize, usize), Vec<(usize, usize)>>,
    > = BTreeMap::new();
    for ((leaf_index, lo, hi), points) in edge_points {
        let Some(leaf) = leaves.get(leaf_index) else {
            continue;
        };
        let faces_of = adjacency.entry(leaf_index).or_insert_with(|| {
            let mut map: std::collections::HashMap<(usize, usize), Vec<(usize, usize)>> =
                std::collections::HashMap::new();
            for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
                let loop_ = face.loop_();
                let count = loop_.len();
                let mut seen: std::collections::HashSet<(usize, usize)> =
                    std::collections::HashSet::new();
                for index in 0..count {
                    let (a, b) = (loop_[index], loop_[(index + 1) % count]);
                    let key = (a.min(b), a.max(b));
                    if seen.insert(key) {
                        map.entry(key).or_default().push((face_index, index));
                    }
                }
            }
            map
        });
        let on_edge = faces_of
            .get(&(lo.min(hi), lo.max(hi)))
            .cloned()
            .unwrap_or_default();
        for (face_index, position) in on_edge {
            let Some(face) = leaf.boundary().faces().get(face_index) else {
                continue;
            };
            let loop_ = face.loop_();
            let count = loop_.len();
            let key = (leaf_index, face_index as u32);
            let Some(loop_uv) = authored_loop_uv(leaf, FaceRef::new(key.0, key.1)) else {
                continue;
            };
            let (Some(&uv_a), Some(&uv_b)) =
                (loop_uv.get(position), loop_uv.get((position + 1) % count))
            else {
                continue;
            };
            let side = (0..4usize).find(|&side| {
                let on = |uv: [f64; 2]| match side {
                    0 => uv[0].abs() <= 1.0e-9,
                    1 => (uv[0] - 1.0).abs() <= 1.0e-9,
                    2 => uv[1].abs() <= 1.0e-9,
                    _ => (uv[1] - 1.0).abs() <= 1.0e-9,
                };
                on(uv_a) && on(uv_b)
            });
            // `None`: E is not a side of the face's unit square (a cap
            // triangle's diagonal, a planar polygon net edge); the spike is
            // placed on E's own uv segment, as the border points are.
            if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
                if let Ok(face_surface) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                    slot.insert(face_surface.surface);
                }
            }
            let Some(surface) = surfaces.get(&key) else {
                continue;
            };
            // The stretches of E the host's chords cover flip the host bit on
            // this face too (the spikes below split E at their ends). When E
            // lies on the host end to end (both its vertices on a host
            // surface to 1e-6 mm), the whole of E is where the leaves cross:
            // every 1-cell along it flips, including the pieces from E's own
            // vertices to the first chord end, or one closed crossing curve
            // (a section ring lying in an end face) would flip only in part.
            if let Some(pairs) = edge_pairs.get(&(leaf_index, lo, hi)) {
                let cells = edge_traces.entry(key).or_default();
                for (pair, host_leaves) in pairs {
                    cells.entry(*pair).or_default().union_with(host_leaves);
                }
            }
            let edge_p_a = surface.subs(uv_a[0], uv_a[1]);
            let edge_p_b = surface.subs(uv_b[0], uv_b[1]);
            let edge_ab = [
                edge_p_b.x - edge_p_a.x,
                edge_p_b.y - edge_p_a.y,
                edge_p_b.z - edge_p_a.z,
            ];
            let edge_ab_len2 =
                edge_ab[0] * edge_ab[0] + edge_ab[1] * edge_ab[1] + edge_ab[2] * edge_ab[2];
            let (du_edge, dv_edge) = (uv_b[0] - uv_a[0], uv_b[1] - uv_a[1]);
            for (id, model) in &points {
                use truck_geometry::prelude::SearchNearestParameter;
                let target = Point3::new(model[0], model[1], model[2]);
                // The inversion is verified: it must evaluate back onto the
                // point (the degenerate-chart bound). An unhinted search on a
                // degenerate chart can stall at its start (power_unit m002:
                // seed 0x2d placed at u = 0.5002 on fan face 0:93, 4.4 mm from
                // its point, where its own arc has it at u = 0.7716). On a
                // miss the search is retried from a uv this face already
                // carries for the same id; failing that, no spike is placed.
                let verified = |uv: (f64, f64)| {
                    let p = surface.subs(uv.0, uv.1);
                    ((p.x - model[0]).powi(2) + (p.y - model[1]).powi(2) + (p.z - model[2]).powi(2))
                        .sqrt()
                        <= DEGENERATE_CORNER_SNAP
                };
                // LOOK_CURVED_CHORD: a split point lies on E, the image of this
                // face's uv segment for E, so it is placed by a 1D search along
                // that segment first. Try O(1) chord projection (exact on
                // affine planar faces) + warm 1D Newton along the segment
                // before falling back to a coarse scan + golden section.
                let on_segment = {
                    let at = |t: f64| (uv_a[0] + t * du_edge, uv_a[1] + t * dv_edge);
                    let fast_try = if surface.is_affine_planar() && edge_ab_len2 > 0.0 {
                        let t = (((model[0] - edge_p_a.x) * edge_ab[0]
                            + (model[1] - edge_p_a.y) * edge_ab[1]
                            + (model[2] - edge_p_a.z) * edge_ab[2])
                            / edge_ab_len2)
                            .clamp(0.0, 1.0);
                        Some(at(t)).filter(|uv| verified(*uv))
                    } else {
                        let da = ((edge_p_a.x - model[0]).powi(2)
                            + (edge_p_a.y - model[1]).powi(2)
                            + (edge_p_a.z - model[2]).powi(2))
                        .sqrt();
                        let db = ((edge_p_b.x - model[0]).powi(2)
                            + (edge_p_b.y - model[1]).powi(2)
                            + (edge_p_b.z - model[2]).powi(2))
                        .sqrt();
                        let mut t = if da + db > 0.0 {
                            (da / (da + db)).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        for _ in 0..8 {
                            let (u, v) = at(t);
                            let (c, su, sv, suu, suv, svv) = surface.eval_ders2(u, v);
                            let rx = c.x - model[0];
                            let ry = c.y - model[1];
                            let rz = c.z - model[2];
                            let d1 = su * du_edge + sv * dv_edge;
                            let f = rx * d1.x + ry * d1.y + rz * d1.z;
                            let d2 = suu * (du_edge * du_edge)
                                + suv * (2.0 * du_edge * dv_edge)
                                + svv * (dv_edge * dv_edge);
                            let fp = d1.dot(d1) + rx * d2.x + ry * d2.y + rz * d2.z;
                            if !(fp > 0.0) || !f.is_finite() {
                                break;
                            }
                            let step = (f / fp).clamp(-0.25, 0.25);
                            let next = (t - step).clamp(0.0, 1.0);
                            if (next - t).abs() <= 1.0e-13 {
                                t = next;
                                break;
                            }
                            t = next;
                        }
                        Some(at(t)).filter(|uv| verified(*uv))
                    };
                    fast_try.or_else(|| {
                        let gap = |t: f64| {
                            let (u, v) = at(t);
                            let p = surface.subs(u, v);
                            (p.x - model[0]).powi(2)
                                + (p.y - model[1]).powi(2)
                                + (p.z - model[2]).powi(2)
                        };
                        let samples = 32usize;
                        let step = 1.0 / samples as f64;
                        let best = super::incidence::first_least_sample(samples, gap);
                        let (mut lo_t, mut hi_t) = ((best - step).max(0.0), (best + step).min(1.0));
                        (lo_t, hi_t) = super::incidence::golden_section(lo_t, hi_t, 30, &gap);
                        let mut t = 0.5 * (lo_t + hi_t);
                        for _ in 0..6 {
                            let (u, v) = at(t);
                            let (c, su, sv, suu, suv, svv) = surface.eval_ders2(u, v);
                            let rx = c.x - model[0];
                            let ry = c.y - model[1];
                            let rz = c.z - model[2];
                            let d1 = su * du_edge + sv * dv_edge;
                            let f = rx * d1.x + ry * d1.y + rz * d1.z;
                            let d2 = suu * (du_edge * du_edge)
                                + suv * (2.0 * du_edge * dv_edge)
                                + svv * (dv_edge * dv_edge);
                            let fp = d1.dot(d1) + rx * d2.x + ry * d2.y + rz * d2.z;
                            if !(fp > 0.0) || !f.is_finite() {
                                break;
                            }
                            let next = (t - (f / fp).clamp(-0.25, 0.25)).clamp(0.0, 1.0);
                            if (next - t).abs() <= 1.0e-13 {
                                t = next;
                                break;
                            }
                            t = next;
                        }
                        Some(at(t)).filter(|uv| verified(*uv))
                    })
                };
                super::witness::event_if(
                    "cover",
                    "edge_split_spike_on_segment",
                    on_segment.is_some(),
                ); // @witness(cover.edge_split_spike_on_segment)
                   // The fallbacks run only when the segment search found no uv
                   // (the chosen uv is the same; they were computed for every
                   // point).
                let found = if on_segment.is_some() {
                    on_segment
                } else {
                    // The uv this face already carries for the id is its position
                    // on this face (identity by construction); on a folded chart
                    // a fresh search can find a second uv of the same point.
                    let hint = out.get(&key).and_then(|arcs| {
                        arcs.iter().find_map(|arc| {
                            arc.ids
                                .iter()
                                .position(|other| other == id)
                                .and_then(|index| arc.points.get(index))
                                .map(|uv| (uv[0], uv[1]))
                        })
                    });
                    let own = hint.filter(|uv| verified(*uv));
                    super::witness::event_if("cover", "edge_split_spike_own_uv", own.is_some()); // @witness(cover.edge_split_spike_own_uv)
                    let first = surface.search_nearest_parameter(target, None, 20);
                    // A failed check on the fresh search is counted but not acted
                    // on: refusing those spikes left edges unsplit (corner_fl
                    // m009, R3).
                    if own.is_none() {
                        super::witness::event_if(
                            "cover",
                            "edge_split_spike_inversion_unverified",
                            !first.is_some_and(verified),
                        ); // @witness(cover.edge_split_spike_inversion_unverified)
                    }
                    // LOOK_CURVED_CHORD: a fresh search that misses its point is
                    // retried from E's own uv segment at the point's chord-length
                    // fraction between E's two vertices (a degenerate fan chart
                    // near its apex stalls an unhinted search).
                    let first = if own.is_none() && !first.is_some_and(verified) {
                        let vertices = leaf.boundary().vertices();
                        let from = vertices.get(loop_[position]).copied();
                        let to = vertices.get(loop_[(position + 1) % count]).copied();
                        let retry = from.zip(to).and_then(|(from, to)| {
                            let d = |p: [f64; 3]| {
                                ((p[0] - model[0]).powi(2)
                                    + (p[1] - model[1]).powi(2)
                                    + (p[2] - model[2]).powi(2))
                                .sqrt()
                            };
                            let (da, db) = (d(from), d(to));
                            if !(da + db > 0.0) {
                                return None;
                            }
                            let t = da / (da + db);
                            let hint = (
                                uv_a[0] + t * (uv_b[0] - uv_a[0]),
                                uv_a[1] + t * (uv_b[1] - uv_a[1]),
                            );
                            surface
                                .search_nearest_parameter(target, Some(hint), 50)
                                .filter(|uv| verified(*uv))
                        });
                        // Still missing: the point lies on E, the image of this
                        // face's uv segment, so a 1D search along the segment
                        // (65 samples, then golden section around the best)
                        // cannot stall on a degenerate chart as a 2D one can.
                        let retry = retry.or_else(|| {
                            let at = |t: f64| {
                                (
                                    uv_a[0] + t * (uv_b[0] - uv_a[0]),
                                    uv_a[1] + t * (uv_b[1] - uv_a[1]),
                                )
                            };
                            let gap = |t: f64| {
                                let (u, v) = at(t);
                                let p = surface.subs(u, v);
                                (p.x - model[0]).powi(2)
                                    + (p.y - model[1]).powi(2)
                                    + (p.z - model[2]).powi(2)
                            };
                            let samples = 64usize;
                            let step = 1.0 / samples as f64;
                            let best = super::incidence::first_least_sample(samples, gap);
                            let (mut lo_t, mut hi_t) =
                                ((best - step).max(0.0), (best + step).min(1.0));
                            (lo_t, hi_t) = super::incidence::golden_section(lo_t, hi_t, 80, &gap);
                            let found = Some(at(0.5 * (lo_t + hi_t))).filter(|uv| verified(*uv));
                            super::witness::event_if(
                                "cover",
                                "edge_split_spike_segment_search",
                                found.is_some(),
                            ); // @witness(cover.edge_split_spike_segment_search)
                            found
                        });
                        super::witness::event_if(
                            "cover",
                            "edge_split_spike_side_retry",
                            retry.is_some(),
                        ); // @witness(cover.edge_split_spike_side_retry)
                        retry.or(first)
                    } else {
                        first
                    };
                    own.or(first)
                };
                let Some((u, v)) = found else {
                    continue;
                };
                let mut on_edge = [u, v];
                match side {
                    Some(0) => on_edge[0] = 0.0,
                    Some(1) => on_edge[0] = 1.0,
                    Some(2) => on_edge[1] = 0.0,
                    Some(_) => on_edge[1] = 1.0,
                    None => {
                        let (dx, dy) = (uv_b[0] - uv_a[0], uv_b[1] - uv_a[1]);
                        let length2 = dx * dx + dy * dy;
                        if !(length2 > 0.0) {
                            continue;
                        }
                        let t =
                            (((u - uv_a[0]) * dx + (v - uv_a[1]) * dy) / length2).clamp(0.0, 1.0);
                        if t <= 1.0e-9 || t >= 1.0 - 1.0e-9 {
                            continue;
                        }
                        on_edge = [uv_a[0] + t * dx, uv_a[1] + t * dy];
                        super::witness::event("cover", "edge_split_spike_off_side");
                        // @witness(cover.edge_split_spike_off_side)
                    }
                }
                let at_corner = loop_uv.iter().any(|corner| {
                    (corner[0] - on_edge[0]).abs() <= 1.0e-9
                        && (corner[1] - on_edge[1]).abs() <= 1.0e-9
                });
                let on_this_segment = point_segment_gap_uv(on_edge, uv_a, uv_b) <= 1.0e-6;
                let key_domain = surface.domain();
                if at_corner || !on_this_segment || !key_domain.contains(on_edge) {
                    continue;
                }
                super::witness::event("cover", "edge_split_point"); // @witness(cover.edge_split_point)
                out.entry(key)
                    .or_default()
                    .push(FaceArc::border_split(on_edge, *id, *model));
            }
        }
    }
    // A curve that begins and ends at one identity with no interior is a
    // point contact (another leaf's corner or edge touching this face at a
    // single point): it splits nothing. Dropped, so a face that only has
    // such contacts is decided whole like any uncrossed face.
    // A point contact on the face's border still splits the border there
    // (its neighbour across that edge carries the same identity): it becomes
    // a direct boundary split point inserted into `ring_ends`. One inside
    // the face splits nothing and is dropped.
    // The border is the unit square's sides and, on a face whose authored
    // loop runs diagonally in parameter space (a fan triangle), the loop's
    // own segments: the neighbour across such a segment splits it at the
    // point too.
    main_lap("edge_points");
    drop_point_contact_arcs(leaves, &mut out);
    coplanar_imprint(
        leaves,
        Some(&mut out),
        &mut imprint_bow,
        None,
        None,
        &replaceable,
        &trace.seeds,
        &seed_ids,
        &seed_models,
        table
            .overlay
            .as_ref()
            .map(|plan| (plan, &table.realizations)),
    );
    // P2/P4: one own-face splitter reads the frozen lists (split_own_faces,
    // below); the per-producer splitters (overlay border, support stretch,
    // share_edge_splits, cross-leaf splits) are gone.
    main_lap("per_face_finish");
    out.retain(|_, arcs| !arcs.is_empty());
    let audit = super::diag::on("LOOK_COPY_AUDIT");
    let invariants = super::diag::on("LOOK_IDENTITY_INVARIANTS");
    // Postcondition of the identity table: no point class is wider than the
    // construction tolerance (its members are one point).
    let (worst, over) = table.diameter_census(trace, tau_in);
    super::witness::event_by("check", "class_wider_than_tau", over as u64); // @witness(check.class_wider_than_tau)
    if worst > 0.0 {
        super::witness::margin("check.class_diameter", worst, tau_in); // @margin(check.class_diameter)
    }
    if invariants {
        let vertex_eta = table
            .vertex_grades
            .values()
            .filter_map(|grade| {
                if let P2Grade::Snapped { eta } = grade {
                    Some(*eta)
                } else {
                    None
                }
            })
            .fold(0.0_f64, f64::max);
        eprintln!(
            "INVARIANTS K5 classes={} diameter_max={worst:.3e} over_tau={over} vertex_snap_max={vertex_eta:.3e}",
            table.members.len()
        );
    }
    let mut diverged: BTreeSet<usize> = BTreeSet::new();
    let mut previous: Option<super::identity_table::InvariantCounts> = None;
    // LOOK_TRACK_ID=<hex id>@<leaf>:<face>: where that id sits on that face
    // after every pass (diagnostic: finds the pass that moves or mints it).
    let track: Option<(u64, (usize, u32))> = std::env::var("LOOK_TRACK_ID").ok().and_then(|spec| {
        let (id, face) = spec.split_once('@')?;
        let (leaf, face) = face.split_once(':')?;
        Some((
            u64::from_str_radix(id.trim_start_matches("0x"), 16).ok()?,
            (leaf.parse().ok()?, face.parse().ok()?),
        ))
    });
    // P4 census (LOOK_PASS_EFFECT=1): which passes change the arcs at all; a
    // pass that never changes them under the authorities is deleted.
    let pass_effect = super::diag::on("LOOK_PASS_EFFECT");
    let mut pass_hash: Option<u64> = None;
    main_lap("coplanar_imprint");
    let pass_timing = super::diag::on("LOOK_TABLE_TIMING");
    let mut pass_clock = std::time::Instant::now();
    // The table's lists as this cover extends them (table_point_rules adds
    // arc ends on edges): a working copy, because the pass-trace closure
    // below holds the table immutably.
    let mut edge_lists = table.edge_lists.clone();
    let mut stage = |name: &str, out: &BTreeMap<(usize, u32), Vec<FaceArc>>, last: bool| {
        if pass_timing {
            eprintln!(
                "PASSTIME {name} {:.1} ms",
                pass_clock.elapsed().as_secs_f64() * 1e3
            );
            pass_clock = std::time::Instant::now();
        }
        if pass_effect {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for (face, arcs) in out {
                face.hash(&mut h);
                for arc in arcs {
                    arc.ids.hash(&mut h);
                    for uv in &arc.points {
                        uv[0].to_bits().hash(&mut h);
                        uv[1].to_bits().hash(&mut h);
                    }
                }
            }
            let now = h.finish();
            if pass_hash.is_some_and(|before| before != now) {
                eprintln!("PASSEFFECT {name} changed");
            }
            pass_hash = Some(now);
        }
        if let Some((id, face)) = track {
            let places: Vec<String> = out
                .get(&face)
                .into_iter()
                .flatten()
                .flat_map(|arc| {
                    arc.ids
                        .iter()
                        .zip(&arc.points)
                        .zip(&arc.canonical)
                        .filter(|((x, _), _)| **x == id)
                        .map(move |((_, uv), model)| {
                            format!(
                                "arc={:?} n={} uv={uv:?} model={model:?}",
                                arc.origin,
                                arc.ids.len()
                            )
                        })
                })
                .collect();
            eprintln!("TRACKID pass={name} {places:?}");
        }
        if audit {
            copy_audit(out, name, &mut diverged, last);
        }
        // Runtime invariants K1-K3 after each pass (proposition Â§6): decides
        // nothing; a count that rises names the pass that broke it.
        if invariants {
            let counts = super::identity_table::check_invariants(
                table,
                out.iter().flat_map(|(face, arcs)| {
                    arcs.iter().map(move |arc| super::identity_table::ArcView {
                        face: *face,
                        origin: arc.origin.map(|origin| origin.0),
                        ids: &arc.ids,
                        points: &arc.points,
                    })
                }),
                std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                    .ok()
                    .as_deref()
                    == Some(name),
            );
            let mark = match previous {
                Some(before) if before != counts => " CHANGED",
                _ => "",
            };
            eprintln!(
                "INVARIANTS pass={name} K1_foreign_seed_ids={} minted[arc,triple,local,fallback,other]={:?} K2_two_places={} K3_copy_mismatch={}{mark}",
                counts.foreign_seed_ids, counts.minted, counts.two_places, counts.copy_mismatch
            );
            previous = Some(counts);
        }
    };
    stage("built", &out, false);
    // P2 table mode: one name per point, as the table decided it.
    {
        let renamed = edge_lists.apply_renames(&table.incidence, &mut out);
        super::witness::event_by("cover", "table_renamed", renamed as u64); // @witness(cover.table_renamed)
        stage("table_renames", &out, false);
        let (joined, ambiguous) =
            super::incidence::join_arc_ends_to_lists(&table.incidence, &edge_lists, &mut out);
        super::witness::event_by("cover", "arc_end_joined_to_list", joined as u64); // @witness(cover.arc_end_joined_to_list)
        super::witness::event_by("cover", "arc_end_join_ambiguous", ambiguous as u64); // @witness(cover.arc_end_join_ambiguous)
        stage("arc_end_join", &out, false);
        // I6: a run along another leaf's edge is that edge's list
        let (inserted, unverified) = super::incidence::complete_foreign_runs(
            &table.incidence,
            leaves,
            &edge_lists,
            &table.vertex_ids,
            &table.vertex_points,
            &mut out,
        );
        super::witness::event_by("cover", "foreign_run_replaced", inserted as u64); // @witness(cover.foreign_run_replaced)
        super::witness::event_by("cover", "foreign_run_left_unverified", unverified as u64); // @witness(cover.foreign_run_left_unverified)
        stage("complete_foreign_runs", &out, false);
        // P2/P4: the table decides vertex and edge incidence of arc points
        // (replaces the corner snap, the incident-side placement and the
        // dangling-end snap, each of which decided it with its own tolerance)
        let (to_vertex, to_edge) = super::incidence::table_point_rules(
            &table.incidence,
            leaves,
            &table.vertex_ids,
            &mut edge_lists,
            &mut out,
        );
        super::witness::event_by("cover", "arc_point_is_vertex", to_vertex as u64); // @witness(cover.arc_point_is_vertex)
        super::witness::event_by("cover", "arc_end_listed_on_edge", to_edge as u64); // @witness(cover.arc_end_listed_on_edge)
        stage("table_point_rules", &out, false);
        // Rule B lists the first fresh exit name on an edge; another fresh
        // exit at the same point (the neighbouring face's march leaving
        // through it) takes that name here, so the point has one name on every
        // face. Restricted to fresh exit names: other ends were named by their
        // construction and must not be renamed onto points listed after it.
        if !fresh_exit_ids.is_empty() {
            let (joined, ambiguous) = super::incidence::join_arc_ends_to_lists_only(
                &table.incidence,
                &edge_lists,
                &mut out,
                Some(&fresh_exit_ids),
            );
            super::witness::event_by("cover", "arc_end_joined_late", joined as u64); // @witness(cover.arc_end_joined_late)
            super::witness::event_by("cover", "arc_end_join_late_ambiguous", ambiguous as u64); // @witness(cover.arc_end_join_late_ambiguous)
            stage("arc_end_join_late", &out, false);
        }
    }
    // P2 shadow (incidence authority plan): the arcs as built, before any pass.
    let built_snapshot = super::diag::on("LOOK_INCIDENCE_SHADOW").then(|| out.clone());
    weld_triple_points_with(&mut out, Some(&*surfaces));
    stage("weld_triple_points", &out, false);
    weld_coincident_arc_points(&mut out);
    stage("weld_coincident_arc_points", &out, false);
    // P4: the table owns every edge-list point ON THE FACES OF THAT EDGE
    // (split_own_faces places it there); elsewhere (a seed of another leaf
    // interior to this face) the reconcilers keep their job (unit test
    // u1_the_trace_owns_a_partner_seed_across_two_arcs).
    let mut owned_on: rustc_hash::FxHashSet<((usize, u32), u64)> = rustc_hash::FxHashSet::default();
    let mut owned: rustc_hash::FxHashSet<u64> = rustc_hash::FxHashSet::default();
    let mut edge_faces_buf: Vec<(usize, u32)> = Vec::new();
    for (key, points) in edge_lists.edges() {
        edge_faces_buf.clear();
        if let Some(curve) = table.incidence.edge(*key) {
            for side in curve.sides() {
                let face = (key.leaf, side.face);
                if table.incidence.region(face).is_some() {
                    edge_faces_buf.push(face);
                }
            }
        }
        if edge_faces_buf.is_empty() {
            continue;
        }
        for q in points {
            owned.insert(q.id);
            for &face in &edge_faces_buf {
                owned_on.insert((face, q.id));
            }
        }
    }
    let same_support = {
        let mut tags = coplanar_face_pairs(leaves);
        tags.extend(super::membership::co_surface_pairs(leaves).iter().copied());
        tags
    };
    insert_arc_t_junctions_with(&mut out, &same_support);
    stage("insert_arc_t_junctions", &out, false);
    // The table merges coincident names only on edge lists; two shared
    // names at one point interior to a face (on no list) are merged here,
    // when they coincide exactly.
    unify_coincident_shared_points(&owned, &mut out);
    stage("unify_coincident_shared_points", &out, false);
    clamp_arc_points_onto_domain(leaves, &mut out);
    // An arc point already named after an authored corner of this face must
    // sit at that corner's exact authored UV rather than a re-projected seed UV.
    for (&face, arcs) in out.iter_mut() {
        let Some(leaf) = leaves.get(face.0) else {
            continue;
        };
        let Some(authored) = leaf.boundary().faces().get(face.1 as usize) else {
            continue;
        };
        let Some(loop_uv) = authored_loop_uv(leaf, FaceRef::new(face.0, face.1)) else {
            continue;
        };
        if loop_uv.len() != authored.loop_().len() {
            continue;
        }
        let corners: Vec<(u64, [f64; 2])> = authored
            .loop_()
            .iter()
            .zip(loop_uv)
            .filter_map(|(&v, uv)| table.vertex_ids.get(&(face.0, v)).map(|&id| (id, uv)))
            .collect();
        if corners.is_empty() {
            continue;
        }
        let dom = face_uv_domain(leaves, face);
        let dom_diag = (dom.u[1] - dom.u[0]).hypot(dom.v[1] - dom.v[0]);
        if !(dom_diag > 0.0) {
            continue;
        }
        let snap_tol = 1.0e-4 * dom_diag; // H-3: dimensionless fraction of face UV domain diagonal
        for arc in arcs.iter_mut() {
            let n = arc.points.len().min(arc.ids.len());
            for k in 0..n {
                let id = arc.ids[k];
                let uv = arc.points[k];
                if let Some((_, best_uv)) = corners
                    .iter()
                    .filter(|&&(cid, _)| cid == id)
                    .map(|&(cid, cuv)| (cid, cuv, (uv[0] - cuv[0]).hypot(uv[1] - cuv[1])))
                    .filter(|&(_, _, d)| d <= snap_tol)
                    .min_by(|a, b| a.2.total_cmp(&b.2))
                    .map(|(cid, cuv, _)| (cid, cuv))
                {
                    arc.points[k] = best_uv;
                }
            }
        }
    }
    stage("clamp_arc_points_onto_square", &out, false);
    {
        let (added, unplaced) =
            super::incidence::split_own_faces(&table.incidence, &mut edge_lists, &mut out);
        super::witness::event_by("cover", "own_face_splits", added as u64); // @witness(cover.own_face_splits)
        super::witness::event_by("cover", "own_face_splits_unplaced", unplaced as u64); // @witness(cover.own_face_splits_unplaced)
        stage("split_own_faces", &out, false);
    }
    // Theory doc A2: the ends split_own_faces creates or cuts are T-junctions
    // too. Without a second pass, an arc end lying on another arc of the face
    // (drivetrain m017 face 11:19: ends 0x545/0x546 within 1e-16 uv of an
    // imprint chord) is never inserted, and the two copies of one line enclose
    // a zero-area sliver (a slit at R3). The strict rule only (uv gap <=
    // 1e-9), applied to every copy by segment ids.
    insert_arc_t_junctions(&mut out);
    stage("insert_arc_t_junctions_late", &out, false);
    // A tagged partner pair lies on one support. Both shared endpoint IDs and
    // the bidirectional UV run check are still required. Drivetrain m017 has
    // curved runs that share those identities with a distinct tessellation.
    drop_coincident_runs_with(&mut out, &same_support);
    stage("drop_coincident_runs", &out, false);
    // Uv re-projection covers points a pass moves; two copies of a
    // point that no pass moved (a partner seed interior to the face) can
    // still differ in uv by rounding, and this pass gives them one place.
    with_table_points_frozen(&owned_on, &mut out, |out| {
        unify_face_placements(surfaces, out)
    });
    stage("unify_face_placements", &out, false);
    drop_duplicate_arcs(&mut out);
    // A 1-point border_split at an endpoint already carried by a multi-point
    // arc on the same face is redundant because build_dcel_with inserts every
    // arc endpoint into `ring_ends`.
    for arcs in out.values_mut() {
        let arc_ends: Vec<(u64, [f64; 2])> = arcs
            .iter()
            .filter(|arc| {
                !arc.is_border_split()
                    && arc.points.len() >= 2
                    && super::arc_postpass::dedup_face_arc((*arc).clone())
                        .points
                        .len()
                        >= 2
            })
            .flat_map(|arc| {
                let first = arc.ids.first().copied().zip(arc.points.first().copied());
                let last = arc.ids.last().copied().zip(arc.points.last().copied());
                first.into_iter().chain(last)
            })
            .collect();
        if arc_ends.is_empty() {
            continue;
        }
        arcs.retain(|arc| {
            if !arc.is_border_split() {
                return true;
            }
            let (id, uv) = (arc.ids[0], arc.points[0]);
            !arc_ends.iter().any(|&(end_id, end_uv)| {
                end_id == id
                    && (end_uv[0] - uv[0]).abs() <= crate::face_arrangement::POINT_TOL
                    && (end_uv[1] - uv[1]).abs() <= crate::face_arrangement::POINT_TOL
            })
        });
    }
    stage("drop_duplicate_arcs", &out, true);
    // Defer shared-edge retagging until kept arcs are final: when a tiny shift
    // leaves a kept trace arc running parallel along an authored edge on either
    // incident face, that arc already carries the leaf crossing and the edge
    // itself lies on one side of the partner rather than crossing it.
    let arc_uv_parallels_stretch = |face: (usize, u32), other_leaf: usize, seg: [[f64; 2]; 2]| {
        let (ua, ub) = (seg[0], seg[1]);
        let (du, dv) = (ub[0] - ua[0], ub[1] - ua[1]);
        let len2 = du * du + dv * dv;
        let len = len2.sqrt();
        if !(len > 0.0) {
            return false;
        }
        let tol = 1.0e-3 * len; // H-3: dimensionless UV offset tolerance along authored edge
        let Some(arcs) = out.get(&face) else {
            return false;
        };
        arcs.iter().any(|arc| {
            if arc.is_border_split() || arc.points.len() < 2 {
                return false;
            }
            let same_partner = arc.partner == Some(other_leaf)
                || arc.origin.is_some_and(|(_, p)| p.0 == other_leaf);
            if !same_partner {
                return false;
            }
            let mut intervals: Vec<(f64, f64)> = Vec::new();
            for w in arc.points.windows(2) {
                let t0 = ((w[0][0] - ua[0]) * du + (w[0][1] - ua[1]) * dv) / len2;
                let t1 = ((w[1][0] - ua[0]) * du + (w[1][1] - ua[1]) * dv) / len2;
                let s0 = ((w[0][0] - ua[0]) * dv - (w[0][1] - ua[1]) * du) / len;
                let s1 = ((w[1][0] - ua[0]) * dv - (w[1][1] - ua[1]) * du) / len;
                let (mut a_t, mut a_s, mut b_t, mut b_s) = if t0 <= t1 {
                    (t0, s0, t1, s1)
                } else {
                    (t1, s1, t0, s0)
                };
                if b_t <= 0.0 || a_t >= 1.0 {
                    continue;
                }
                let span_t = b_t - a_t;
                if span_t > 0.0 {
                    let slope = (b_s - a_s) / span_t;
                    if a_t < 0.0 {
                        a_s += (0.0 - a_t) * slope;
                        a_t = 0.0;
                    }
                    if b_t > 1.0 {
                        b_s += (1.0 - b_t) * slope;
                        b_t = 1.0;
                    }
                }
                let a_t = a_t.clamp(0.0, 1.0);
                let b_t = b_t.clamp(0.0, 1.0);
                if b_t > a_t && a_s.abs() <= tol && b_s.abs() <= tol {
                    intervals.push((a_t, b_t));
                }
            }
            if intervals.is_empty() {
                return false;
            }
            intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut covered, mut cur_a, mut cur_b) = (0.0_f64, intervals[0].0, intervals[0].1);
            for &(ia, ib) in &intervals[1..] {
                if ia <= cur_b {
                    cur_b = cur_b.max(ib);
                } else {
                    covered += cur_b - cur_a;
                    cur_a = ia;
                    cur_b = ib;
                }
            }
            covered += cur_b - cur_a;
            covered >= 0.5
        })
    };
    let arc_parallels_stretch = |face: (usize, u32),
                                 other_leaf: usize,
                                 points: &[[f64; 3]],
                                 uv_seg: Option<[[f64; 2]; 2]>| {
        if let Some(seg) = uv_seg {
            if arc_uv_parallels_stretch(face, other_leaf, seg) {
                return true;
            }
        }
        let (Some(&sa), Some(&sb)) = (points.first(), points.last()) else {
            return false;
        };
        let d = [sb[0] - sa[0], sb[1] - sa[1], sb[2] - sa[2]];
        let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        let len = len2.sqrt();
        if !(len > 0.0) {
            return false;
        }
        let tol = 1.0e-4 * len; // H-3: dimensionless relative tolerance along shared edge
        let Some(arcs) = out.get(&face) else {
            return false;
        };
        arcs.iter().any(|arc| {
            if arc.is_border_split() || arc.points.len() < 2 {
                return false;
            }
            let same_partner = arc.partner == Some(other_leaf)
                || arc.origin.is_some_and(|(_, p)| p.0 == other_leaf);
            if !same_partner {
                return false;
            }
            let (mut t_min, mut t_max) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in &arc.canonical {
                let raw_t =
                    ((p[0] - sa[0]) * d[0] + (p[1] - sa[1]) * d[1] + (p[2] - sa[2]) * d[2]) / len2;
                let t = raw_t.clamp(0.0, 1.0);
                let perp = ((p[0] - sa[0] - t * d[0]).powi(2)
                    + (p[1] - sa[1] - t * d[1]).powi(2)
                    + (p[2] - sa[2] - t * d[2]).powi(2))
                .sqrt();
                if perp > tol {
                    return false;
                }
                t_min = t_min.min(t);
                t_max = t_max.max(t);
            }
            (t_max - t_min) >= 0.5
        })
    };
    for (face, across_face, other_leaf, points, cross, face_uv, across_uv) in pending_shared_edges {
        if arc_parallels_stretch(face, other_leaf, &points, face_uv)
            || arc_parallels_stretch(across_face, other_leaf, &points, across_uv)
        {
            continue;
        }
        for target in [face, across_face] {
            table.shared_edges.entry(target).or_default().push(
                super::identity_table::SharedEdgeStretch {
                    other_leaf,
                    points: points.clone(),
                    cross: cross.clone(),
                },
            );
        }
    }
    // R3's pairing condition per edge (diagnostic, LOOK_PAIR_EDGES=N): the
    // two own faces of every authored edge split it at the same names.
    if let Some(print) = std::env::var("LOOK_PAIR_EDGES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        let (checked, differing) = super::incidence::compare_own_copies(
            &table.incidence,
            leaves,
            &edge_lists,
            &out,
            print,
        );
        eprintln!("PAIRS summary checked={checked} differing={differing}");
    }
    // Invariant checks, always counted as witnesses (LOOK_CHECKS=N prints
    // N examples each): I-1 one point per name, and the copies of each
    // traced arc agree on the span they share.
    {
        let print = std::env::var("LOOK_CHECKS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let (names, over) =
            super::incidence::check_class_diameters(&trace.seeds, &table.ids, &edge_lists, print);
        let (arcs, differ) = super::subdivision::arc_copies_disagree(&out, print);
        if print > 0 {
            eprintln!(
                "CHECKS i1 names={names} over_band={over} arcs={arcs} copies_disagree={differ}"
            );
        }
    }
    // I-K2 (diagnostic, LOOK_IK2=N prints N differing copies): every copy of
    // an authored edge carries exactly the table's list.
    if let Some(print) = std::env::var("LOOK_IK2")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        let (checked, differing) =
            super::incidence::check_edge_copies(&table.incidence, leaves, &edge_lists, &out, print);
        eprintln!("IK2 summary checked={checked} differing={differing}");
        super::witness::event_by("cover", "ik2_copies_differing", differing as u64);
        // @witness(cover.ik2_copies_differing)
    }
    // G1-G4 (identity_census): always recorded as witness counts, so every
    // sweep row carries them; the line and examples are diagnostics.
    {
        let geometric = super::identity_census::geometric_census(
            leaves,
            surfaces,
            &out,
            std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                .ok()
                .as_deref()
                == Some("G"),
        );
        super::identity_census::record_witness(&geometric);
        if super::diag::on("LOOK_IDENTITY_INVARIANTS") {
            eprintln!("INVARIANTS G {}", geometric.line());
        }
        // G5 segment realization (decides nothing). Opt-in (`LOOK_G5=1`): up
        // to 4 s on a 185k-segment hypercar brakes member.
        if crate::boolean::diag::on("LOOK_G5") {
            let started = std::time::Instant::now();
            let authority = &table.incidence;
            let segments = super::identity_census::segment_census(
                authority,
                leaves,
                surfaces,
                &out,
                std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                    .ok()
                    .as_deref()
                    == Some("G5"),
            );
            super::identity_census::record_segment_witness(&segments);
            if super::diag::on("LOOK_IDENTITY_INVARIANTS") {
                eprintln!(
                    "INVARIANTS {} ms={}",
                    segments.line(),
                    started.elapsed().as_millis()
                );
            }
        }
    }
    if super::diag::on("LOOK_INCIDENCE_SHADOW") {
        eprintln!("{}", super::incidence::shadow_census(leaves));
        if let Some(built) = built_snapshot.as_ref() {
            eprintln!("{}", super::incidence::split_census(leaves, built, &out));
        }
        eprintln!(
            "{}",
            super::incidence::edge_copy_census(&table.incidence, leaves, &out)
        );
        eprintln!(
            "{}",
            super::incidence::edge_list_census(&edge_lists, &table.incidence, leaves, &out)
        );
    }
    if super::diag::on("LOOK_IDENTITY_INVARIANTS") {
        let (checked, disagree) = subdivision_census(
            leaves,
            &out,
            std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                .ok()
                .as_deref()
                == Some("K6"),
        );
        eprintln!("INVARIANTS K6 shared_edges={checked} split_sets_differ={disagree}");
        let (net_edges, curve_differ, curve_worst, curve_examples) =
            super::plane_overlay::edge_curve_agreement(leaves);
        eprintln!(
            "INVARIANTS E1 net_edges={net_edges} curves_differ={curve_differ} worst={curve_worst:.3e} examples={curve_examples:?}"
        );
        let (cross, cross_differ) = cross_leaf_subdivision_census(
            leaves,
            &out,
            std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                .ok()
                .as_deref()
                == Some("K6X"),
        );
        eprintln!("INVARIANTS K6X edge_on_face_arcs={cross} missing_splits={cross_differ}");
        let examples = std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
            .ok()
            .as_deref()
            == Some("K6S");
        let report = super::support_audit::census(leaves, &out, examples);
        eprintln!("INVARIANTS K6S {}", report.line());
    }
    if super::diag::on("LOOK_PLANE_OVERLAY") {
        let overlay = super::plane_overlay::build_with(leaves, Some(&table.vertex_ids));
        eprintln!("INVARIANTS PLANE_OVERLAY {}", overlay.stats.line());
        for (index, group) in overlay.groups.iter().enumerate() {
            if let Some(refusal) = &group.refused {
                let sides: usize = group.regions.iter().map(|region| region.sides.len()).sum();
                eprintln!(
                    "OVERLAY group={index} refused={refusal:?} regions={} sides={sides}",
                    group.regions.len()
                );
            }
        }
    }
    if super::diag::on("LOOK_IDENTITY_TABLE_AUDIT") {
        identity_table_audit(leaves, &trace.seeds, &seed_ids, &seed_models, &out);
    }
    if super::diag::on("LOOK_IDENTITY_CENSUS") {
        identity_census(leaves, tau_in, &out);
    }
    if super::diag::on("LOOK_COINCIDENCE_CENSUS") {
        super::coincidence::census(leaves, &same_support);
    }
    if super::diag::on("LOOK_RECIPE_CENSUS") {
        recipe_census(leaves);
    }
    // I-2 (one place): see incidence::check_one_place.
    {
        let show = std::env::var("LOOK_TWO_PLACES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        super::incidence::check_one_place(&table.incidence, &out, show);
        // I-5: every arc end on a face side carries the record's incidence for
        // that side's edge.
        let show5 = std::env::var("LOOK_CHECK_I5")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        super::incidence::check_end_attachment(&table.incidence, &edge_lists, &out, show5);
    }
    if super::diag::on("LOOK_FACE_ARCS") {
        // LOOK_FACE_ARCS_FULL=1 adds every point, identity and model point.
        let full = super::diag::on("LOOK_FACE_ARCS_FULL");
        for (face, arcs) in &out {
            if !super::diag::face("LOOK_FACE_ARCS", face.0, face.1) {
                continue;
            }
            for arc in arcs {
                eprintln!(
                    "FACEARC {face:?} origin={:?} partner={:?} n={} ends={:x?}/{:x?} uv0={:?} uv1={:?}",
                    arc.origin,
                    arc.partner,
                    arc.points.len(),
                    arc.ids.first(),
                    arc.ids.last(),
                    arc.points.first(),
                    arc.points.last()
                );
                if full {
                    eprintln!(
                        "FACEARC_FULL {face:?} ids={:x?} uv={:?} model={:?}",
                        arc.ids, arc.points, arc.canonical
                    );
                }
            }
        }
    }
    if crate::boolean::diag::on("LOOK_DANGLING_TRACE") {
        // Arc ends that meet neither another arc's end (by identity) nor the
        // unit-square boundary of their face: dead ends that leave a slit.
        let mut bins: BTreeMap<String, usize> = BTreeMap::new();
        let mut shown = 0usize;
        for (face, arcs) in &out {
            let mut end_uses: BTreeMap<u64, usize> = BTreeMap::new();
            for arc in arcs {
                for id in [arc.ids.first(), arc.ids.last()].into_iter().flatten() {
                    *end_uses.entry(*id).or_default() += 1;
                }
                for id in arc.ids.iter().skip(1).take(arc.ids.len().saturating_sub(2)) {
                    *end_uses.entry(*id).or_default() += 1;
                }
            }
            for arc in arcs {
                if arc.is_border_split() {
                    continue;
                }
                let chord = arc.points.len() == 2;
                for (id, uv) in [
                    (arc.ids.first(), arc.points.first()),
                    (arc.ids.last(), arc.points.last()),
                ] {
                    let (Some(id), Some(uv)) = (id, uv) else {
                        continue;
                    };
                    let gap = uv[0]
                        .abs()
                        .min((1.0 - uv[0]).abs())
                        .min(uv[1].abs())
                        .min((1.0 - uv[1]).abs());
                    let shared = end_uses.get(id).copied().unwrap_or(0) > 1;
                    if shared || gap <= 1.0e-9 {
                        continue;
                    }
                    let bin = format!(
                        "{} gap{}",
                        if chord { "chord" } else { "curve" },
                        if gap < 1e-6 {
                            "<1e-6"
                        } else if gap < 1e-3 {
                            "<1e-3"
                        } else {
                            ">=1e-3"
                        }
                    );
                    *bins.entry(bin).or_default() += 1;
                    if shown < 8 {
                        shown += 1;
                        eprintln!(
                            "DANGLING face={face:?} id={id:#x} uv={uv:?} gap={gap:e} chord={chord} origin={:?}",
                            arc.origin
                        );
                    }
                }
            }
        }
        for (bin, count) in &bins {
            eprintln!("DANGLING bin {bin} = {count}");
        }
    }
    out
}

/// Whether `arc` is a 0D degenerate point contact (at most two points closing
/// directly on a single shared identity) rather than a 1D curve or border split.
#[inline]
fn is_degenerate_point_contact(arc: &FaceArc) -> bool {
    !arc.is_border_split()
        && arc.points.len() <= 2
        && arc.ids.first().is_some()
        && arc.ids.first() == arc.ids.last()
}

/// Drops 0D degenerate `[id, id]` point contacts from `out`, emitting a
/// boundary `border_split` only when `id` is already carried by a real arc on
/// another face so an isolated 0D tangent contact never pinches two shells.
fn drop_point_contact_arcs(leaves: &[LeafSolid], out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    const UV_BORDER_TOL: f64 = 1.0e-9; // H-3: dimensionless UV boundary match tolerance
    const UV_EXTENT_TOL: f64 = 1.0e-6; // H-3: dimensionless UV extent separating point contacts from real arcs
    let real_arc_ids: BTreeSet<u64> = out
        .values()
        .flatten()
        .filter(|arc| !is_degenerate_point_contact(arc))
        .flat_map(|arc| arc.ids.iter().copied())
        .collect();
    for (key, arcs) in out.iter_mut() {
        let loop_uv = leaves
            .get(key.0)
            .and_then(|leaf| authored_loop_uv(leaf, FaceRef::new(key.0, key.1)));
        // Ends of the arcs with real extent (beyond `UV_EXTENT_TOL`; a
        // two-seed sliver at one point is dropped downstream): a border
        // point one of them ends at is already split there by that arc.
        let arc_ends: Vec<[f64; 2]> = arcs
            .iter()
            .filter(|arc| {
                let Some(first) = arc.points.first() else {
                    return false;
                };
                arc.points.iter().any(|point| {
                    (point[0] - first[0]).abs() > UV_EXTENT_TOL
                        || (point[1] - first[1]).abs() > UV_EXTENT_TOL
                })
            })
            .flat_map(|arc| arc.points.first().into_iter().chain(arc.points.last()))
            .copied()
            .collect();
        let existing_splits: Vec<(u64, [f64; 2])> = arcs
            .iter()
            .filter(|arc| arc.is_border_split())
            .map(|arc| (arc.ids[0], arc.points[0]))
            .collect();
        let mut border_splits: Vec<FaceArc> = Vec::new();
        arcs.retain(|arc| {
            if !is_degenerate_point_contact(arc) {
                return true;
            }
            crate::boolean::witness::event("cover", "point_contact_arc_dropped"); // @witness(cover.point_contact_arc_dropped)
            let (Some(&uv), Some(&id), Some(&model)) =
                (arc.points.first(), arc.ids.first(), arc.canonical.first())
            else {
                return false;
            };
            if !real_arc_ids.contains(&id) {
                return false;
            }
            let on_square = uv[0].abs() <= UV_BORDER_TOL
                || (uv[0] - 1.0).abs() <= UV_BORDER_TOL
                || uv[1].abs() <= UV_BORDER_TOL
                || (uv[1] - 1.0).abs() <= UV_BORDER_TOL;
            let split_already = arc_ends.iter().any(|end| {
                (end[0] - uv[0]).abs() <= UV_BORDER_TOL && (end[1] - uv[1]).abs() <= UV_BORDER_TOL
            });
            super::witness::event_if("cover", "point_contact_at_arc_end", split_already); // @witness(cover.point_contact_at_arc_end)
            let segment_foot = if !on_square && !split_already {
                loop_uv.as_ref().and_then(|loop_uv| {
                    let count = loop_uv.len();
                    if count < 3 {
                        return None;
                    }
                    let mut best: Option<(f64, [f64; 2])> = None;
                    for index in 0..count {
                        let a = loop_uv[index];
                        let b = loop_uv[(index + 1) % count];
                        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                        let len2 = dx * dx + dy * dy;
                        let t = if len2 > 0.0 {
                            (((uv[0] - a[0]) * dx + (uv[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let foot = [a[0] + t * dx, a[1] + t * dy];
                        let gap = (uv[0] - foot[0]).hypot(uv[1] - foot[1]);
                        if gap <= UV_BORDER_TOL && best.is_none_or(|(d, _)| gap < d) {
                            best = Some((gap, foot));
                        }
                    }
                    best.map(|(_, foot)| foot)
                })
            } else {
                None
            };
            super::witness::event_if(
                "cover",
                "point_contact_on_loop_segment",
                segment_foot.is_some(),
            ); // @witness(cover.point_contact_on_loop_segment)
            let snapped = if on_square && !split_already {
                let mut p = uv;
                if p[0].abs() <= UV_BORDER_TOL {
                    p[0] = 0.0;
                } else if (p[0] - 1.0).abs() <= UV_BORDER_TOL {
                    p[0] = 1.0;
                }
                if p[1].abs() <= UV_BORDER_TOL {
                    p[1] = 0.0;
                } else if (p[1] - 1.0).abs() <= UV_BORDER_TOL {
                    p[1] = 1.0;
                }
                Some(p)
            } else {
                segment_foot
            };
            if let Some(on_edge) = snapped {
                let same_split = |sid: u64, suv: [f64; 2]| {
                    sid == id
                        && (suv[0] - on_edge[0]).abs() <= UV_BORDER_TOL
                        && (suv[1] - on_edge[1]).abs() <= UV_BORDER_TOL
                };
                if !existing_splits
                    .iter()
                    .any(|&(sid, suv)| same_split(sid, suv))
                    && !border_splits
                        .iter()
                        .any(|s| same_split(s.ids[0], s.points[0]))
                {
                    border_splits.push(FaceArc::border_split(on_edge, id, model));
                }
            }
            false
        });
        arcs.extend(border_splits);
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn unit_plane(z_offset: f64, scale_v: f64) -> SharedSurface {
        use truck_base::cgmath64::Vector4;
        use truck_geometry::prelude::{BSplineSurface, KnotVec, NurbsSurface};
        let pt = |u: f64, v: f64| Vector4::new(u, v * scale_v, z_offset, 1.0);
        SharedSurface::from_nurbs(NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![pt(0.0, 0.0), pt(0.0, 1.0)],
                vec![pt(1.0, 0.0), pt(1.0, 1.0)],
            ],
        )))
    }

    #[test]
    fn multi_segment_border_picker_breaks_corner_ties_and_projects_along_chain() {
        let segs = [
            BorderSegment {
                edge: (0, 10, 11),
                a: [0.0, 1.0],
                b: [0.5, 1.0],
                inward: [0.0, -1.0],
            },
            BorderSegment {
                edge: (0, 11, 12),
                a: [0.5, 1.0],
                b: [1.0, 1.0],
                inward: [0.0, -1.0],
            },
            BorderSegment {
                edge: (0, 10, 13),
                a: [0.0, 0.0],
                b: [0.0, 1.0],
                inward: [1.0, 0.0],
            },
        ];
        let uv_tol = super::incidence::exact_uv_for_span(1.0);
        // Corner [0.0, 1.0] moving along v=1 picks the first v=1 segment, not u=0.
        let at_corner = pick_border_segment_with_tol(&segs, uv_tol, [0.0, 1.0], Some([0.35, 1.0]))
            .expect("corner segment");
        assert_eq!(at_corner.edge, (0, 10, 11));
        // Joint [0.5, 1.0] moving into the second v=1 segment picks the second segment.
        let at_joint = pick_border_segment_with_tol(&segs, uv_tol, [0.5, 1.0], Some([0.75, 1.0]))
            .expect("joint segment");
        assert_eq!(at_joint.edge, (0, 11, 12));

        let plane = unit_plane(0.0, 1.0);
        let (uv, pt) = project_onto_border_chain(
            &plane,
            &segs[..2],
            [0.6, 1.0 - 1.0e-5], // H-3: dimensionless UV offset in test
            Point3::new(0.62, 1.0, 0.0),
        )
        .expect("chain projection");
        assert!((uv[0] - 0.62).abs() <= uv_tol && (uv[1] - 1.0).abs() <= uv_tol);
        assert!((pt.x - 0.62).abs() <= uv_tol && (pt.y - 1.0).abs() <= uv_tol);
    }

    #[test]
    fn chained_shared_edge_flip_bridges_tangent_stall_and_rejects_mixed_touch() {
        let a = [0.0, 0.0, 0.0];
        let b = [1.0, 0.0, 0.0];
        let first = super::identity_table::SharedEdgeStretch {
            other_leaf: 1,
            points: vec![[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.2, 0.0, 0.0]],
            cross: vec![Some(true), Some(true), Some(true)],
        };
        let second = super::identity_table::SharedEdgeStretch {
            other_leaf: 1,
            points: vec![[0.22, 0.0, 0.0], [0.6, 0.0, 0.0], [1.0, 0.0, 0.0]],
            cross: vec![Some(true), Some(true), Some(true)],
        };
        let flips = shared_edge_flip(&[first.clone(), second], a, b);
        assert!(flips.contains(1));

        let mixed = super::identity_table::SharedEdgeStretch {
            other_leaf: 1,
            points: vec![[0.22, 0.0, 0.0], [0.6, 0.0, 0.0], [1.0, 0.0, 0.0]],
            cross: vec![Some(true), Some(false), Some(true)],
        };
        assert!(shared_edge_flip(&[first.clone(), mixed], a, b).is_empty());

        let wide_gap = super::identity_table::SharedEdgeStretch {
            other_leaf: 1,
            points: vec![[0.4, 0.0, 0.0], [0.7, 0.0, 0.0], [1.0, 0.0, 0.0]],
            cross: vec![Some(true), Some(true), Some(true)],
        };
        assert!(shared_edge_flip(&[first, wide_gap], a, b).is_empty());
    }

    #[test]
    fn point_contact_arc_cleanup_skips_border_split_for_isolated_point_contact() {
        use crate::boolean::nary::{CarrierClass, LeafBoundary, LeafSolid};
        let line = vec![CarrierClass::Line; 4];
        let verts = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        let faces = vec![
            (vec![0, 3, 2, 1], line.clone()),
            (vec![4, 5, 6, 7], line.clone()),
            (vec![0, 1, 5, 4], line.clone()),
            (vec![1, 2, 6, 5], line.clone()),
            (vec![2, 3, 7, 6], line.clone()),
            (vec![3, 0, 4, 7], line),
        ];
        let leaves = [LeafSolid::from_boundary(
            1,
            LeafBoundary::from_parts(verts, faces).unwrap_or_else(|| panic!("box invalid")),
        )];
        let id_iso = shared_seed_identity(81);
        let id_shared = shared_seed_identity(82);
        let id_other = shared_seed_identity(83);

        // Isolated 0D point contact: neither face carries `id_iso` on a real arc.
        let mut isolated_out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        isolated_out.insert(
            (0, 2),
            vec![FaceArc {
                points: vec![[0.5, 1.0], [0.5, 1.0]],
                ids: vec![id_iso, id_iso],
                canonical: vec![[0.5, 0.0, 1.0], [0.5, 0.0, 1.0]],
                partner: Some(1),
                origin: None,
                also: Vec::new(),
            }],
        );
        drop_point_contact_arcs(&leaves, &mut isolated_out);
        assert!(
            isolated_out.get(&(0, 2)).is_some_and(Vec::is_empty),
            "isolated 0D point contact must not emit a border_split: {:?}",
            isolated_out.get(&(0, 2))
        );

        // Shared 0D point contact: neighbour face `(0, 1)` carries `id_shared` on a real arc.
        let mut shared_out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        shared_out.insert(
            (0, 2),
            vec![FaceArc {
                points: vec![[0.5, 1.0], [0.5, 1.0]],
                ids: vec![id_shared, id_shared],
                canonical: vec![[0.5, 0.0, 1.0], [0.5, 0.0, 1.0]],
                partner: Some(1),
                origin: None,
                also: Vec::new(),
            }],
        );
        shared_out.insert(
            (0, 1),
            vec![FaceArc {
                points: vec![[0.5, 0.0], [0.5, 0.5]],
                ids: vec![id_shared, id_other],
                canonical: vec![[0.5, 0.0, 1.0], [0.5, 0.5, 1.0]],
                partner: Some(1),
                origin: None,
                also: Vec::new(),
            }],
        );
        drop_point_contact_arcs(&leaves, &mut shared_out);
        let kept = shared_out
            .get(&(0, 2))
            .unwrap_or_else(|| panic!("shared face missing"));
        assert_eq!(kept.len(), 1);
        assert!(kept[0].is_border_split());
        assert_eq!(kept[0].ids, vec![id_shared]);
    }

    #[test]
    fn seeds_at_one_edge_crossing_allows_curved_tangent_drift_and_rejects_transverse(
    ) -> Result<(), String> {
        use crate::boolean::nary::{CarrierClass, LeafBoundary, LeafSolid, RationalNet};

        let r = 3.0_f64;
        let z0 = -8.0_f64;
        let z1 = 8.0_f64;
        let w_mid = std::f64::consts::FRAC_1_SQRT_2;
        let cyl_verts = vec![
            [r, 0.0, z0],
            [0.0, r, z0],
            [-r, 0.0, z0],
            [0.0, -r, z0],
            [r, 0.0, z1],
            [0.0, r, z1],
            [-r, 0.0, z1],
            [0.0, -r, z1],
        ];
        let mid_xy = [[r, r], [-r, r], [-r, -r], [r, -r]];
        let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let kv = vec![0.0, 0.0, 1.0, 1.0];
        let mut cyl_faces = Vec::with_capacity(6);
        for k in 0..4 {
            let a = k;
            let b = (k + 1) % 4;
            let c = b + 4;
            let d = a + 4;
            let net = RationalNet::from_parts(
                2,
                1,
                ku.clone(),
                kv.clone(),
                vec![
                    cyl_verts[a],
                    [mid_xy[k][0], mid_xy[k][1], z0],
                    cyl_verts[b],
                    cyl_verts[d],
                    [mid_xy[k][0], mid_xy[k][1], z1],
                    cyl_verts[c],
                ],
                vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .ok_or_else(|| "quarter cylinder net invalid".to_string())?;
            cyl_faces.push((
                vec![a, b, c, d],
                vec![
                    CarrierClass::Circle,
                    CarrierClass::Line,
                    CarrierClass::Circle,
                    CarrierClass::Line,
                ],
                Some(net),
            ));
        }
        cyl_faces.push((vec![0, 3, 2, 1], vec![CarrierClass::Circle; 4], None));
        cyl_faces.push((vec![4, 5, 6, 7], vec![CarrierClass::Circle; 4], None));
        let cyl_boundary = LeafBoundary::from_parts_with_nets(cyl_verts, cyl_faces)
            .ok_or_else(|| "cylinder boundary invalid".to_string())?;
        let cyl_leaf = LeafSolid::from_boundary(0, cyl_boundary);

        let mk_box = |leaf_id: u64,
                      x0: f64,
                      x1: f64,
                      y0: f64,
                      y1: f64,
                      bz0: f64,
                      bz1: f64|
         -> Result<LeafSolid, String> {
            let line = vec![CarrierClass::Line; 4];
            let verts = vec![
                [x0, y0, bz0],
                [x1, y0, bz0],
                [x1, y1, bz0],
                [x0, y1, bz0],
                [x0, y0, bz1],
                [x1, y0, bz1],
                [x1, y1, bz1],
                [x0, y1, bz1],
            ];
            let faces = vec![
                (vec![0, 3, 2, 1], line.clone()),
                (vec![4, 5, 6, 7], line.clone()),
                (vec![0, 1, 5, 4], line.clone()),
                (vec![1, 2, 6, 5], line.clone()),
                (vec![2, 3, 7, 6], line.clone()),
                (vec![3, 0, 4, 7], line),
            ];
            let bnd = LeafBoundary::from_parts(verts, faces)
                .ok_or_else(|| "box boundary invalid".to_string())?;
            Ok(LeafSolid::from_boundary(leaf_id, bnd))
        };

        // Case 1: Box edge (1, 0, 3) meets cylinder meridian (0, 0, 4) tangentially to
        // curved face (0, 0) at [3.0, 0.0, -5.0]; sub-band root drift along the tangent
        // edge must remain accepted.
        let tangent_box = mk_box(1, 3.0, 13.0, -5.0, 5.0, -5.0, 5.0)?;
        let leaves_tan = [cyl_leaf.clone(), tangent_box];
        let mut sides_tan = BTreeMap::new();
        let at_tan = [3.0_f64, 0.0, -5.0];
        let drift_tan = [3.0_f64, 6.23e-7, -5.0]; // H-3: tangential grazing root spread under far_rot
        let band_tan = crate::boolean::incidence::same_point(&[at_tan]);
        assert!(
            crate::boolean::incidence::with_leaves_extent(&leaves_tan, || {
                seeds_at_one_edge_crossing(
                    &mut sides_tan,
                    &leaves_tan,
                    [(0, 0, 4), (1, 0, 3)],
                    [at_tan, drift_tan],
                    band_tan,
                )
            }),
            "grazing root drift tangent to curved surface must stay merged"
        );

        // Case 2: Box edge crosses curved rim (0, 0, 1) transversely at 45 deg; 1 um
        // separation along the crossing must stay rejected.
        let xy_cross = r * std::f64::consts::FRAC_1_SQRT_2;
        let trans_box = mk_box(
            1,
            xy_cross - 1.0,
            xy_cross + 1.0,
            xy_cross,
            xy_cross + 2.0,
            -8.0,
            2.0,
        )?;
        let leaves_trans = [cyl_leaf, trans_box];
        let mut sides_trans = BTreeMap::new();
        let at_trans = [xy_cross, xy_cross, -8.0];
        let off_trans = [xy_cross + 1.0e-6, xy_cross, -8.0]; // H-3: 1 um transverse separation
        let band_trans = crate::boolean::incidence::same_point(&[at_trans]);
        assert!(
            !crate::boolean::incidence::with_leaves_extent(&leaves_trans, || {
                seeds_at_one_edge_crossing(
                    &mut sides_trans,
                    &leaves_trans,
                    [(0, 0, 1), (1, 0, 1)],
                    [at_trans, off_trans],
                    band_trans,
                )
            }),
            "1 um separation at transverse curved crossing must remain distinct"
        );
        Ok(())
    }

    #[test]
    fn one_sided_grazing_tangent_rim_probes_border_step_zero_before_dropping() -> Result<(), String>
    {
        use crate::boolean::incidence::with_leaves_extent;
        use crate::boolean::nary::{CarrierClass, LeafBoundary, RationalNet};
        use truck_geometry::prelude::SearchNearestParameter;

        let mk_sector = |witness: u64,
                         cx: f64,
                         r_in: f64,
                         r_out: f64,
                         t0: f64,
                         t1: f64|
         -> Result<LeafSolid, String> {
            let z0 = -5.0_f64;
            let z1 = 5.0_f64;
            let half = 0.5 * (t1 - t0);
            let w_mid = half.cos();
            let t_mid = 0.5 * (t0 + t1);
            let r_mid_out = r_out / w_mid;
            let r_mid_in = r_in / w_mid;
            let verts = vec![
                [cx + r_out * t0.cos(), r_out * t0.sin(), z0],
                [cx + r_out * t1.cos(), r_out * t1.sin(), z0],
                [cx + r_in * t1.cos(), r_in * t1.sin(), z0],
                [cx + r_in * t0.cos(), r_in * t0.sin(), z0],
                [cx + r_out * t0.cos(), r_out * t0.sin(), z1],
                [cx + r_out * t1.cos(), r_out * t1.sin(), z1],
                [cx + r_in * t1.cos(), r_in * t1.sin(), z1],
                [cx + r_in * t0.cos(), r_in * t0.sin(), z1],
            ];
            let mid_out = [cx + r_mid_out * t_mid.cos(), r_mid_out * t_mid.sin()];
            let mid_in = [cx + r_mid_in * t_mid.cos(), r_mid_in * t_mid.sin()];
            let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let kv = vec![0.0, 0.0, 1.0, 1.0];
            let uv_std = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            let mk_net = |pts: [[f64; 3]; 6]| -> Result<RationalNet, String> {
                RationalNet::from_parts(
                    2,
                    1,
                    ku.clone(),
                    kv.clone(),
                    pts.to_vec(),
                    vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
                    uv_std.clone(),
                )
                .ok_or_else(|| "sector net invalid".to_string())
            };
            let circ = vec![
                CarrierClass::Circle,
                CarrierClass::Line,
                CarrierClass::Circle,
                CarrierClass::Line,
            ];
            let faces = vec![
                (
                    vec![0, 1, 5, 4],
                    circ.clone(),
                    Some(mk_net([
                        verts[0],
                        [mid_out[0], mid_out[1], z0],
                        verts[1],
                        verts[4],
                        [mid_out[0], mid_out[1], z1],
                        verts[5],
                    ])?),
                ),
                (
                    vec![2, 3, 7, 6],
                    circ.clone(),
                    Some(mk_net([
                        verts[2],
                        [mid_in[0], mid_in[1], z0],
                        verts[3],
                        verts[6],
                        [mid_in[0], mid_in[1], z1],
                        verts[7],
                    ])?),
                ),
                (vec![1, 2, 6, 5], vec![CarrierClass::Line; 4], None),
                (vec![3, 0, 4, 7], vec![CarrierClass::Line; 4], None),
                (
                    vec![3, 2, 1, 0],
                    circ.clone(),
                    Some(mk_net([
                        verts[3],
                        [mid_in[0], mid_in[1], z0],
                        verts[2],
                        verts[0],
                        [mid_out[0], mid_out[1], z0],
                        verts[1],
                    ])?),
                ),
                (
                    vec![4, 5, 6, 7],
                    circ,
                    Some(mk_net([
                        verts[4],
                        [mid_out[0], mid_out[1], z1],
                        verts[5],
                        verts[7],
                        [mid_in[0], mid_in[1], z1],
                        verts[6],
                    ])?),
                ),
            ];
            let boundary = LeafBoundary::from_parts_with_nets(verts, faces)
                .ok_or_else(|| "sector solid invalid".to_string())?;
            Ok(LeafSolid::from_boundary(witness, boundary))
        };

        let delta = 1.0e-7_f64; // H-3: sub-micrometre axial crossing past step = 0.0 seam
        let shell = mk_sector(
            0x47a0_0001,
            0.0,
            45.0,
            50.0,
            -std::f64::consts::FRAC_PI_4,
            std::f64::consts::FRAC_PI_4,
        )?;
        let t0_cut = std::f64::consts::PI;
        let t1_cut = std::f64::consts::PI + 2.0 * std::f64::consts::FRAC_PI_3;

        // Genuine crossing: at y = 0 seam (step = 0.0), cutter lies delta inside R = 50,
        // crosses R = 50 inside MAX_NORM_UV_GAP, then moves outside at INWARD_STEPS[1].
        let cx_cross = 50.0 + 10.0 - delta;
        let x_cross = (cx_cross * cx_cross + 2400.0) / (2.0 * cx_cross);
        let y_cross = -(2500.0 - x_cross * x_cross).sqrt();
        let cutter_cross = mk_sector(0x47a0_0002, cx_cross, 5.0, 10.0, t0_cut, t1_cut)?;
        let cross_leaves = [cutter_cross, shell.clone()];
        let dropped_cross = with_leaves_extent(&cross_leaves, || -> Result<bool, String> {
            let mut surfaces: BTreeMap<(usize, u32), SharedSurface> = BTreeMap::new();
            let s_cut = face_surface(&cross_leaves[0], FaceRef::new(0, 0))
                .map_err(|e| format!("cutter surface: {e}"))?
                .surface;
            let s_sh = face_surface(&cross_leaves[1], FaceRef::new(1, 0))
                .map_err(|e| format!("shell surface: {e}"))?
                .surface;
            surfaces.insert((0, 0), s_cut.clone());
            surfaces.insert((1, 0), s_sh.clone());
            let c0 = [x_cross, y_cross, -3.0];
            let c1 = [x_cross, y_cross, 3.0];
            let (u0, v0) = s_cut
                .search_nearest_parameter(Point3::new(c0[0], c0[1], c0[2]), Some((0.0, 0.2)), 30)
                .ok_or_else(|| "cutter uv0".to_string())?;
            let (u1, v1) = s_cut
                .search_nearest_parameter(Point3::new(c1[0], c1[1], c1[2]), Some((0.0, 0.8)), 30)
                .ok_or_else(|| "cutter uv1".to_string())?;
            let (p0, q0) = s_sh
                .search_nearest_parameter(Point3::new(c0[0], c0[1], c0[2]), Some((0.5, 0.2)), 30)
                .ok_or_else(|| "shell uv0".to_string())?;
            let (p1, q1) = s_sh
                .search_nearest_parameter(Point3::new(c1[0], c1[1], c1[2]), Some((0.5, 0.8)), 30)
                .ok_or_else(|| "shell uv1".to_string())?;
            Ok(is_one_sided_grazing_tangent_rim(
                &cross_leaves,
                &mut surfaces,
                ((0, 0), (1, 0)),
                &[[u0, v0], [u1, v1]],
                &[[p0, q0], [p1, q1]],
                &[c0, c1],
            ))
        })?;
        assert!(
            !dropped_cross,
            "border step = 0.0 sign flip must keep genuine thin-wall axial crossing"
        );

        // True one-sided grazing rim: seam lies strictly on the same (+) side as inward probes.
        let cx_graze = 50.0 + 10.0 + delta;
        let cutter_graze = mk_sector(0x47a0_0003, cx_graze, 5.0, 10.0, t0_cut, t1_cut)?;
        let graze_leaves = [cutter_graze, shell];
        let dropped_graze = with_leaves_extent(&graze_leaves, || -> Result<bool, String> {
            let mut surfaces: BTreeMap<(usize, u32), SharedSurface> = BTreeMap::new();
            let s_cut = face_surface(&graze_leaves[0], FaceRef::new(0, 0))
                .map_err(|e| format!("cutter graze surface: {e}"))?
                .surface;
            let s_sh = face_surface(&graze_leaves[1], FaceRef::new(1, 0))
                .map_err(|e| format!("shell graze surface: {e}"))?
                .surface;
            surfaces.insert((0, 0), s_cut);
            surfaces.insert((1, 0), s_sh);
            Ok(is_one_sided_grazing_tangent_rim(
                &graze_leaves,
                &mut surfaces,
                ((0, 0), (1, 0)),
                &[[0.0, 0.2], [0.0, 0.8]],
                &[[0.5, 0.2], [0.5, 0.8]],
                &[[50.0 + delta, 0.0, -3.0], [50.0 + delta, 0.0, 3.0]],
            ))
        })?;
        assert!(
            dropped_graze,
            "true same-side grazing tangent rim must still drop"
        );
        Ok(())
    }
}
