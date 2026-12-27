//! Authored face surface construction, caching, and parameter-loop lookup.

use super::*;

/// An exact truck NURBS surface for one authored face (Arc-backed, preclassified).
pub(in crate::boolean) struct FaceSurface {
    pub(in crate::boolean) surface: SharedSurface,
}

impl FaceSurface {
    /// Parameter domain `[u_min, u_max] x [v_min, v_max]` of this face surface.
    #[allow(dead_code)]
    #[inline]
    pub(super) fn domain(&self) -> UvDomain {
        self.surface.domain()
    }
}

/// Returns the parameter domain of `(leaf, face)`, falling back to `UvDomain::UNIT`.
pub(super) fn face_uv_domain(leaves: &[LeafSolid], face: (usize, u32)) -> UvDomain {
    leaves
        .get(face.0)
        .and_then(|leaf| leaf.boundary().faces().get(face.1 as usize))
        .and_then(|f| f.net())
        .map(|net| UvDomain::from_slices(net.knots_u(), net.knots_v()))
        .unwrap_or(UvDomain::UNIT)
}

/// Builds the exact NURBS surface of one authored face: the recorded rational
/// net (degree, knots, control points, weights) when present, otherwise the
/// exact bilinear corner net of a straight-edge quad (the same corner rule the
/// carrier's face-local patch uses).
pub(in crate::boolean) fn face_surface(
    leaf: &LeafSolid,
    face: FaceRef,
) -> Result<FaceSurface, String> {
    // A pure function of the leaf (interned by its witness digest) and the
    // face: built and L1-checked once per process, not once per call site.
    type Cache =
        std::sync::Mutex<std::collections::HashMap<(u64, u32, u64), Result<SharedSurface, String>>>;
    static CACHE: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let key = (
        leaf.witness(),
        face.face(),
        face_fingerprint(leaf, face.face()),
    );
    // This thread's copy first (no lock), then the process cache.
    type Local = std::collections::HashMap<(u64, u32, u64), Result<SharedSurface, String>>;
    thread_local! {
        static LOCAL: std::cell::RefCell<Local> = std::cell::RefCell::new(Local::new());
    }
    if let Some(hit) = LOCAL.with(|local| local.borrow().get(&key).cloned()) {
        super::witness::event("perf", "face_surface_cached"); // @witness(perf.face_surface_cached)
        return hit.map(|surface| FaceSurface { surface });
    }
    if let Some(hit) = cache.lock().ok().and_then(|map| map.get(&key).cloned()) {
        super::witness::event("perf", "face_surface_cached"); // @witness(perf.face_surface_cached)
        LOCAL.with(|local| local.borrow_mut().insert(key, hit.clone()));
        return hit.map(|surface| FaceSurface { surface });
    }
    let built = face_surface_uncached(leaf, face).map(|built| built.surface);
    if let Ok(mut map) = cache.lock() {
        map.insert(key, built.clone());
    }
    LOCAL.with(|local| local.borrow_mut().insert(key, built.clone()));
    built.map(|surface| FaceSurface { surface })
}

/// A hash of one face's loop vertex coordinates (outer + holes), carrier tag,
/// and full rational net (degrees, knots, control points, weights, loop
/// parameters, pole): part of the memo key, so two leaves that share a
/// witness value but not geometry (hand-built fixtures, multi-span carriers,
/// or multi-loop faces) never share an entry.
pub(super) fn face_fingerprint(leaf: &LeafSolid, face: u32) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    // Feed byte-by-byte into FNV-1a rather than 64-bit words: word-wise FNV-1a
    // preserves bit 63 across `(h ^ x) * odd_prime`, so an even number of sign-bit
    // flips on symmetric f64 coordinates cancels out completely.
    let mut eat = |x: u64| {
        for b in x.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let boundary = leaf.boundary();
    if let Some(f) = boundary.faces().get(face as usize) {
        eat(u64::from(f.net().is_some()));
        if let Some(net) = f.net() {
            let (du, dv) = net.degrees();
            eat(du as u64);
            eat(dv as u64);
            eat(net.knots_u().len() as u64);
            for &k in net.knots_u() {
                eat(k.to_bits());
            }
            eat(net.knots_v().len() as u64);
            for &k in net.knots_v() {
                eat(k.to_bits());
            }
            eat(net.points().len() as u64);
            for pt in net.points() {
                for c in pt {
                    eat(c.to_bits());
                }
            }
            eat(net.weights().len() as u64);
            for &w in net.weights() {
                eat(w.to_bits());
            }
            eat(net.loop_uv().len() as u64);
            for uv in net.loop_uv() {
                for c in uv {
                    eat(c.to_bits());
                }
            }
            if let Some((at, depart)) = net.pole() {
                eat(1);
                eat(at as u64);
                eat(depart[0].to_bits());
                eat(depart[1].to_bits());
            } else {
                eat(0);
            }
        }
        eat(f.carrier_id().map_or(u64::MAX, |c| u64::from(c.0)));
        eat(f.holes().len() as u64);
        for lp in f.all_loops() {
            eat(lp.len() as u64);
            for &v in lp {
                if let Some(p) = boundary.vertices().get(v) {
                    for c in p {
                        eat(c.to_bits());
                    }
                }
            }
        }
    }
    // MurmurHash3 fmix64 finalizer for full 64-bit avalanche.
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^= h >> 33;
    h
}

pub(super) fn face_surface_uncached(
    leaf: &LeafSolid,
    face: FaceRef,
) -> Result<FaceSurface, String> {
    let authored = leaf
        .boundary()
        .faces()
        .get(face.face() as usize)
        .ok_or_else(|| "the face index is outside the authored boundary".to_string())?;
    let surface = if let Some(net) = authored.net() {
        net_surface(net)?
    } else {
        quad_surface(leaf, face)?
    };
    let shared = SharedSurface::from_nurbs(surface);
    let domain = shared.domain();
    // L1: the converted surface must evaluate identically to the carrier's
    // face-local rational patch. This is the check the producer records; it is
    // never skipped and never relaxed.
    if domain.is_unit()
        && authored.net().is_none_or(|n| {
            n.knots_u().len() == 2 * (n.degrees().0 + 1)
                && n.knots_v().len() == 2 * (n.degrees().1 + 1)
        })
    {
        let patch = face_local_patch(leaf, face)
            .map_err(|cause| format!("the face-local patch refused: {cause:?}"))?;
        for (u, v) in [(0.1, 0.2), (0.25, 0.75), (0.5, 0.5), (0.8, 0.4), (0.9, 0.9)] {
            let a = shared.nurbs().subs(u, v);
            let b = patch
                .eval(u, v)
                .map_err(|cause| format!("the face-local patch refused a grid point: {cause:?}"))?;
            let scale = 1.0 + a.x.abs() + a.y.abs() + a.z.abs();
            if (a.x - b[0]).abs() > 1.0e-12 * scale
                || (a.y - b[1]).abs() > 1.0e-12 * scale
                || (a.z - b[2]).abs() > 1.0e-12 * scale
            {
                return Err(format!(
                    "the converted NURBS surface deviates from the face-local patch at ({u}, {v})"
                ));
            }
        }
    }
    Ok(FaceSurface { surface: shared })
}

/// Builds the NURBS surface of one recorded rational net.
pub(in crate::boolean) fn net_surface(
    net: &super::nary::RationalNet,
) -> Result<NurbsSurface<Vector4>, String> {
    let (degree_u, degree_v) = net.degrees();
    let knots_u = net.knots_u();
    let knots_v = net.knots_v();
    let control_u = knots_u
        .len()
        .checked_sub(degree_u + 1)
        .ok_or_else(|| "the u knot vector is shorter than its degree".to_string())?;
    let control_v = knots_v
        .len()
        .checked_sub(degree_v + 1)
        .ok_or_else(|| "the v knot vector is shorter than its degree".to_string())?;
    let expected = control_u
        .checked_mul(control_v)
        .ok_or_else(|| "the control net size overflows".to_string())?;
    let points = net.points();
    let weights = net.weights();
    if points.len() != expected || weights.len() != expected {
        return Err("the recorded control net does not match its knots".to_string());
    }
    let mut control: Vec<Vec<Vector4>> = Vec::with_capacity(control_u);
    for i in 0..control_u {
        let mut row = Vec::with_capacity(control_v);
        for j in 0..control_v {
            let index = i + control_u * j;
            let point = *points
                .get(index)
                .ok_or_else(|| "the control point index is outside the net".to_string())?;
            let weight = *weights
                .get(index)
                .ok_or_else(|| "the control weight index is outside the net".to_string())?;
            if !weight.is_finite() || weight == 0.0 {
                return Err("the recorded net carries a non-finite or zero weight".to_string());
            }
            row.push(Vector4::new(
                point[0] * weight,
                point[1] * weight,
                point[2] * weight,
                weight,
            ));
        }
        control.push(row);
    }
    Ok(NurbsSurface::new(BSplineSurface::new(
        (
            KnotVec::from(knots_u.to_vec()),
            KnotVec::from(knots_v.to_vec()),
        ),
        control,
    )))
}

/// Builds the exact bilinear corner surface of a straight-edge quad face.
pub(super) fn quad_surface(
    leaf: &LeafSolid,
    face: FaceRef,
) -> Result<NurbsSurface<Vector4>, String> {
    let authored = leaf
        .boundary()
        .faces()
        .get(face.face() as usize)
        .ok_or_else(|| "the face index is outside the authored boundary".to_string())?;
    let loop_ = authored.loop_();
    if loop_.len() != 4 {
        return Err("the face carries no rational net and is not a quad".to_string());
    }
    let mut corners = [[0.0f64; 3]; 4];
    for (slot, index) in corners.iter_mut().zip(loop_) {
        let point = leaf
            .boundary()
            .vertices()
            .get(*index)
            .copied()
            .ok_or_else(|| "the face loop names a vertex outside the boundary".to_string())?;
        *slot = point;
    }
    Ok(quad_surface_from_corners(corners))
}

/// The exact bilinear surface through four authored corners (loop order).
pub(in crate::boolean) fn quad_surface_from_corners(
    corners: [[f64; 3]; 4],
) -> NurbsSurface<Vector4> {
    let homogeneous = |point: [f64; 3]| Vector4::new(point[0], point[1], point[2], 1.0);
    let control = vec![
        vec![homogeneous(corners[0]), homogeneous(corners[3])],
        vec![homogeneous(corners[1]), homogeneous(corners[2])],
    ];
    NurbsSurface::new(BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        control,
    ))
}

/// The authored loop parameters of one face, in loop order.
///
/// The recorded `loop_uv` candidate set can be transposed relative to the
/// authored loop (the same corner parameters in a different order). Each loop
/// vertex is matched to the nearest unused candidate on the exact surface, the
/// same correction the trace uses, so a corner id is attached to the DCEL
/// vertex that actually carries that authored vertex.
pub(in crate::boolean) fn authored_loop_uv(
    leaf: &LeafSolid,
    reference: FaceRef,
) -> Option<Vec<[f64; 2]>> {
    // Pure in (leaf, face), like `face_surface`: computed once per process.
    type Cache =
        std::sync::Mutex<std::collections::HashMap<(u64, u32, u64), Option<Vec<[f64; 2]>>>>;
    static CACHE: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let key = (
        leaf.witness(),
        reference.face(),
        face_fingerprint(leaf, reference.face()),
    );
    // This thread's copy first (no lock), then the process cache.
    type Local = std::collections::HashMap<(u64, u32, u64), Option<Vec<[f64; 2]>>>;
    thread_local! {
        static LOCAL: std::cell::RefCell<Local> = std::cell::RefCell::new(Local::new());
    }
    if let Some(hit) = LOCAL.with(|local| local.borrow().get(&key).cloned()) {
        super::witness::event("perf", "authored_loop_uv_cached"); // @witness(perf.authored_loop_uv_cached)
        return hit;
    }
    if let Some(hit) = cache.lock().ok().and_then(|map| map.get(&key).cloned()) {
        super::witness::event("perf", "authored_loop_uv_cached"); // @witness(perf.authored_loop_uv_cached)
        LOCAL.with(|local| local.borrow_mut().insert(key, hit.clone()));
        return hit;
    }
    let built = authored_loop_uv_uncached(leaf, reference);
    if let Ok(mut map) = cache.lock() {
        map.insert(key, built.clone());
    }
    LOCAL.with(|local| local.borrow_mut().insert(key, built.clone()));
    built
}

pub(super) fn authored_loop_uv_uncached(
    leaf: &LeafSolid,
    reference: FaceRef,
) -> Option<Vec<[f64; 2]>> {
    let face = leaf.boundary().faces().get(reference.face() as usize)?;
    let loop_ = face.loop_();
    let candidates: Vec<[f64; 2]> = if let Some(net) = face.net() {
        // A collapsed side has two parameters at one vertex: there is no
        // per-vertex view. Its consumers read the face's sides through the
        // trim (`face_trim`), never a vertex-aligned list.
        if net.pole().is_some() {
            return None;
        }
        net.loop_uv().to_vec()
    } else if loop_.len() == 4 {
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    } else {
        return None;
    };
    if candidates.len() != loop_.len() {
        return None;
    }
    let surface = face_surface(leaf, reference).ok()?.surface;
    let mut cand_pts: Vec<Point3> = Vec::with_capacity(candidates.len());
    let mut exact_in_order = true;
    for (idx, uv) in candidates.iter().enumerate() {
        let point = surface.subs(uv[0], uv[1]);
        cand_pts.push(point);
        if exact_in_order {
            let Some(&vi) = loop_.get(idx) else {
                exact_in_order = false;
                continue;
            };
            let authored = leaf.boundary().vertices().get(vi)?;
            let target = Point3::new(authored[0], authored[1], authored[2]);
            let gap = ((point.x - target.x).powi(2)
                + (point.y - target.y).powi(2)
                + (point.z - target.z).powi(2))
            .sqrt();
            let scale = 1.0_f64
                .max(target.x.abs())
                .max(target.y.abs())
                .max(target.z.abs());
            if gap > 1.0e-9 * scale {
                exact_in_order = false;
            }
        }
    }
    if exact_in_order {
        return Some(candidates);
    }
    let mut used = vec![false; candidates.len()];
    let mut out = Vec::with_capacity(loop_.len());
    for &vertex in loop_ {
        let authored = leaf.boundary().vertices().get(vertex)?;
        let target = Point3::new(authored[0], authored[1], authored[2]);
        let mut best: Option<(f64, usize, [f64; 2])> = None;
        for (index, (uv, &point)) in candidates.iter().zip(cand_pts.iter()).enumerate() {
            // @allow(R2-semantic-default): index comes from candidates.iter().enumerate(), so the read is always present
            if used.get(index).copied().unwrap_or(true) {
                // @allow(R2-semantic-default): index comes from candidates.iter().enumerate(), so the read is always present
                continue;
            }
            let gap = ((point.x - target.x).powi(2)
                + (point.y - target.y).powi(2)
                + (point.z - target.z).powi(2))
            .sqrt();
            if best.is_none_or(|(current, _, _)| gap < current) {
                best = Some((gap, index, *uv));
            }
        }
        let (_, index, uv) = best?;
        if let Some(slot) = used.get_mut(index) {
            *slot = true;
        }
        out.push(uv);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::nary::{CarrierClass, FaceRef, LeafBoundary, LeafSolid, RationalNet};
    use truck_base::cgmath64::InnerSpace;
    use truck_geometry::prelude::ParametricSurface3D;

    #[test]
    fn face_fingerprint_distinguishes_flipped_net_and_avoids_cache_collision() -> Result<(), String>
    {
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
        let loops = [
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ];
        let make_cube = |flip_face0: bool| -> Result<LeafSolid, String> {
            let mut faces = Vec::with_capacity(6);
            for (idx, lp) in loops.iter().enumerate() {
                let net = if idx == 0 {
                    let c = [verts[lp[0]], verts[lp[1]], verts[lp[2]], verts[lp[3]]];
                    let pts = if flip_face0 {
                        vec![c[0], c[3], c[1], c[2]]
                    } else {
                        vec![c[0], c[1], c[3], c[2]]
                    };
                    Some(
                        RationalNet::from_parts(
                            1,
                            1,
                            vec![0.0, 0.0, 1.0, 1.0],
                            vec![0.0, 0.0, 1.0, 1.0],
                            pts,
                            vec![1.0; 4],
                            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        )
                        .ok_or_else(|| "cube face net invalid".to_string())?,
                    )
                } else {
                    None
                };
                faces.push((lp.clone(), vec![CarrierClass::Line; 4], net));
            }
            let boundary = LeafBoundary::from_parts_with_nets(verts.clone(), faces)
                .ok_or_else(|| "unit cube boundary invalid".to_string())?;
            Ok(LeafSolid::from_boundary(1, boundary))
        };

        let normal_cube = make_cube(false)?;
        let flipped_cube = make_cube(true)?;
        assert_ne!(
            face_fingerprint(&normal_cube, 0),
            face_fingerprint(&flipped_cube, 0),
            "faces with identical witness, face, first, and last control points must still get distinct fingerprints when interior control points flip"
        );

        let f0 = FaceRef::new(0, 0);
        let s_normal = face_surface(&normal_cube, f0)?;
        let s_flipped = face_surface(&flipped_cube, f0)?;
        let n_normal = s_normal.surface.normal(0.5, 0.5);
        let n_flipped = s_flipped.surface.normal(0.5, 0.5);
        assert!(
            n_normal.dot(n_flipped) < -0.9,
            "face_surface cache must not alias normal and flipped nets: n_normal={n_normal:?}, n_flipped={n_flipped:?}"
        );
        Ok(())
    }
}
