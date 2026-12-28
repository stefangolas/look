#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Filleted leaf family (RZ-22a, absorbing RZ-22e's fillet half).
//!
//! The fillet's blend patches are part of the leaf's authored `K`. The
//! representable carrier is a box whose (all) edges are rounded by radius `r`:
//! the rounded solid is the Minkowski sum of the inset box with a ball of
//! radius `r`, meshed as a radial boundary over a shared-vertex UV sphere, so
//! every blend patch shares its boundary edges with its neighbours. A radius
//! that swallows an adjacent face (`r >= min half-extent`) refuses typed
//! (`OffsetDegenerate`) naming the radius and the half-extent, and a
//! selected-subset blend or a non-box base has no landed carrier and refuses
//! typed rather than healing.

use std::f64::consts::PI;

use truck_epistemics::realize::RefusalKind;

use crate::bd_bridge::SolidSpec;
use crate::csg::{AuthoredEdgeRef, Recipe};

use super::{AuthoredK, Cause, EdgeGeom, LeafBuilt, P3, orient_outward, refuse, refuse_not_built};

/// UV resolution of the authored rounded-box blend.
const BLEND_LON: usize = 32;
const BLEND_LAT: usize = 16;

/// Builds a `Filleted` `K`.
pub(crate) fn build(base: &Recipe, edges: &[AuthoredEdgeRef], r: f64) -> Result<LeafBuilt, Cause> {
    if !(r > 0.0) {
        return Err(refuse(
            RefusalKind::OffsetDegenerate,
            "fillet radius is not positive",
        ));
    }
    if let Recipe::Solid(SolidSpec::Box {
        length,
        width,
        height,
    }) = base
    {
        let (a, b, c) = (length * 0.5, width * 0.5, height * 0.5);
        let min_half = a.min(b).min(c);
        if r >= min_half {
            return Err(refuse(
                RefusalKind::OffsetDegenerate,
                &format!(
                    "fillet radius {r} swallows an adjacent face (min half-extent {min_half})"
                ),
            ));
        }
        if edges.is_empty() {
            return super::build_local(base);
        }
        if edges.len() != 12 {
            return Err(refuse_not_built(
                "selected-subset box fillet blend carrier not authored",
            ));
        }
        return rounded_box(a, b, c, r);
    }
    if edges.is_empty() {
        return super::build_local(base);
    }
    Err(refuse_not_built(
        "fillet blend carrier for a non-box base is not authored",
    ))
}

/// The rounded-box membership predicate (Minkowski sum of the inset box with a
/// ball of radius `r`), used by the checker to compare against the built `K`.
pub(crate) fn contains(base: &Recipe, edges: &[AuthoredEdgeRef], r: f64, p: P3) -> Option<bool> {
    if let Recipe::Solid(SolidSpec::Box {
        length,
        width,
        height,
    }) = base
    {
        let (a, b, c) = (length * 0.5, width * 0.5, height * 0.5);
        let min_half = a.min(b).min(c);
        if r > 0.0 && r < min_half && edges.len() == 12 {
            let inner = [a - r, b - r, c - r];
            return Some(rounded_contains(inner, r, p));
        }
    }
    super::recipe_contains(base, p)
}

fn rounded_contains(inner: [f64; 3], r: f64, p: P3) -> bool {
    let q = [
        p[0].clamp(-inner[0], inner[0]),
        p[1].clamp(-inner[1], inner[1]),
        p[2].clamp(-inner[2], inner[2]),
    ];
    let dx = p[0] - q[0];
    let dy = p[1] - q[1];
    let dz = p[2] - q[2];
    dx * dx + dy * dy + dz * dz <= r * r
}

fn rounded_box(a: f64, b: f64, c: f64, r: f64) -> Result<LeafBuilt, Cause> {
    let inner = [a - r, b - r, c - r];
    let mut k = AuthoredK::default();

    let north = k.vertex(boundary(inner, [0.0, 0.0, 1.0], r));
    let south = k.vertex(boundary(inner, [0.0, 0.0, -1.0], r));
    let mut rings: Vec<Vec<usize>> = Vec::with_capacity(BLEND_LAT - 1);
    for j in 1..BLEND_LAT {
        let phi = PI * (j as f64) / (BLEND_LAT as f64);
        let (sp, cp) = phi.sin_cos();
        let mut ring = Vec::with_capacity(BLEND_LON);
        for i in 0..BLEND_LON {
            let theta = 2.0 * PI * (i as f64) / (BLEND_LON as f64);
            let (st, ct) = theta.sin_cos();
            let d = [sp * ct, sp * st, cp];
            ring.push(k.vertex(boundary(inner, d, r)));
        }
        rings.push(ring);
    }
    for w in rings.windows(2) {
        let lo = &w[0];
        let hi = &w[1];
        for i in 0..BLEND_LON {
            let j = (i + 1) % BLEND_LON;
            k.face(&[lo[i], lo[j], hi[j], hi[i]], &[EdgeGeom::Line; 4]);
        }
    }
    if let Some(top) = rings.first() {
        for i in 0..BLEND_LON {
            let j = (i + 1) % BLEND_LON;
            k.face(&[north, top[i], top[j]], &[EdgeGeom::Line; 3]);
        }
    }
    if let Some(bottom) = rings.last() {
        for i in 0..BLEND_LON {
            let j = (i + 1) % BLEND_LON;
            k.face(&[south, bottom[j], bottom[i]], &[EdgeGeom::Line; 3]);
        }
    }
    orient_outward(&mut k);

    // The rounded box contains the inset box and is contained by the outer
    // box, so those closed forms bracket its volume.
    let inner_vol = (a - r) * (b - r) * (c - r) * 8.0;
    let outer_vol = a * b * c * 8.0;
    let corner = [a, b, c];
    Ok(LeafBuilt {
        k,
        chi: 2,
        volume: [inner_vol, outer_vol],
        probes: vec![[0.0, 0.0, 0.0], corner, [1.0e3, 1.0e3, 1.0e3]],
    })
}

/// The radial boundary point along a unit direction `d` of the rounded box.
fn boundary(inner: [f64; 3], d: P3, r: f64) -> P3 {
    let mut hi = r + (inner[0] * inner[0] + inner[1] * inner[1] + inner[2] * inner[2]).sqrt() + 1.0;
    let mut guard = 0;
    while dist_to_box(inner, d, hi) < r && guard < 128 {
        hi *= 2.0;
        guard += 1;
    }
    let mut lo = 0.0;
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if dist_to_box(inner, d, mid) < r {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let t = 0.5 * (lo + hi);
    [d[0] * t, d[1] * t, d[2] * t]
}

fn dist_to_box(inner: [f64; 3], d: P3, t: f64) -> f64 {
    let p = [d[0] * t, d[1] * t, d[2] * t];
    let q = [
        p[0].clamp(-inner[0], inner[0]),
        p[1].clamp(-inner[1], inner[1]),
        p[2].clamp(-inner[2], inner[2]),
    ];
    let dx = p[0] - q[0];
    let dy = p[1] - q[1];
    let dz = p[2] - q[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use truck_epistemics::realize::{CauseInfo, ClaimVerdict};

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

    fn boxed(length: f64, width: f64, height: f64) -> Recipe {
        Recipe::Solid(SolidSpec::Box {
            length,
            width,
            height,
        })
    }

    fn all_twelve() -> Vec<AuthoredEdgeRef> {
        (0..12)
            .map(|e| AuthoredEdgeRef {
                face: e % 6,
                edge: e,
            })
            .collect()
    }

    fn identity() -> crate::csg::Placement {
        serde_json::from_value(serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                           [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        }))
        .must("identity placement")
    }

    #[test]
    fn a_rounded_box_is_closed_and_excludes_its_corners() {
        let base = boxed(2.0, 2.0, 2.0);
        let b = build(&base, &all_twelve(), 0.25).must("rounded box builds");
        assert_eq!(b.chi, 2);
        assert!(b.k.validate().is_ok());
        let v = b.k.signed_volume();
        assert!((b.volume[0]..=b.volume[1]).contains(&v), "volume {v}");
        assert_eq!(
            contains(&base, &all_twelve(), 0.25, [0.0, 0.0, 0.0]),
            Some(true)
        );
        assert_eq!(
            contains(&base, &all_twelve(), 0.25, [1.0, 1.0, 1.0]),
            Some(false)
        );
    }

    #[test]
    fn a_radius_that_swallows_a_face_refuses_typed() {
        let base = boxed(1.0, 1.0, 1.0);
        let err = build(&base, &all_twelve(), 0.5).expect_err("a swallowing radius refuses");
        assert_eq!(err.kind(), RefusalKind::OffsetDegenerate);
    }

    #[test]
    fn a_selected_subset_blend_refuses_typed_never_heals() {
        let base = boxed(2.0, 2.0, 2.0);
        let subset = vec![AuthoredEdgeRef { face: 0, edge: 0 }];
        assert!(build(&base, &subset, 0.2).is_err());
    }

    #[test]
    fn the_checker_proves_a_clean_fillet() {
        use crate::csg::Recipe as CsgRecipe;
        let recipe = CsgRecipe::Filleted {
            base: Box::new(boxed(2.0, 2.0, 2.0)),
            edges: all_twelve(),
            r: 0.25,
        };
        let place = identity();
        let leaf = super::super::build_leaf(&recipe, &place).must("leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }

    #[test]
    fn empty_edge_list_contains_matches_unfilleted_box_build() {
        let base = boxed(2.0, 2.0, 2.0);
        // A corner near [1, 1, 1] is inside the unfilleted box but outside the rounded box.
        let corner = [0.99, 0.99, 0.99];
        assert_eq!(contains(&base, &[], 0.25, corner), Some(true));
    }
}
