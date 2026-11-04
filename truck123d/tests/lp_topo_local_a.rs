//! TOPO-LOCAL-A (LOCAL-1) required suite — the restricted interval route.
//!
//! The seed stage's interval evaluations (`residual_interval`, `jacobian`,
//! `hessian`) evaluate the interval Bernstein basis over the queried
//! sub-interval against the FULL coefficient net (the classical loose bound).
//! LOCAL-1 replaces that route with exact de Casteljau restriction onto the
//! queried box followed by the tight convex-hull-of-sub-net bound, widened by
//! the kernel-parametric radius `epsilon = ((1+eta)^d - 1) M` (theory
//! Theorem 1.3).
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-ADM-2B / 2N2 / 2P precedent).
//!
//! Coverage (PACKET.md done-when 2):
//! * (a) `restricted_enclosure_contains_the_true_range_and_is_tighter` —
//!   restriction exactness for a curved fixture box.
//! * (b) `restricted_route_decides_where_the_global_route_is_loose` — a
//!   manufactured case where the global basis intervals straddle the decision
//!   threshold; the restricted enclosure decides and still contains every true
//!   value (soundness).
//! * (c) the three audits, each pinned: outward splits, root-net directness,
//!   rational positive-weight refusal.
//! * (d) `route_counters_emit_both_routes` — `net_products` / `restrict_passes`
//!   on both routes.
//! * (e) `route_toggle_is_source_pinned` — the production default.
//! * (f) `differential_certified_set_is_a_superset` — the restricted seed set
//!   contains the global one (set-inclusion, never bitwise).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure
)]

pub use truck123d::test_internals::chart_inclusion as atlas_chart_inclusion;

pub use truck123d::test_internals::atlas as atlas_spine;

pub use truck123d::test_internals::tangent_tube as atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
}

use truck123d::test_internals::bd_bridge;
use truck123d::test_internals::exceptions;
use truck123d::test_internals::facade;
use truck123d::test_internals::gil;
use truck123d::test_internals::glb_emit;
use truck123d::test_internals::marshal;
use truck123d::test_internals::python;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use atlas::characteristic::{CharacteristicConfig, CharacteristicPair, Point4, seed_pair};
use atlas::contract::{next_down, next_up};

use bd_bridge::membership::{
    Iv, Patch, RESTRICT_ETA, SEED_RESTRICTED_ROUTE, extraction_epsilon, local_eval_census,
    patch_derivative_u, patch_derivative_v, patch_eval, patch_from_nets, patch_hessian_global,
    patch_range, reset_local_eval_census, restrict_levels, restricted_patch_derivative_u,
    restricted_patch_derivative_v, restricted_patch_hessian, restricted_patch_range,
    root_magnitude,
};

type Interval = [f64; 2];

fn iv(u: [f64; 2], v: [f64; 2]) -> (Iv, Iv) {
    (Iv { lo: u[0], hi: u[1] }, Iv { lo: v[0], hi: v[1] })
}

fn local_a_census() -> bd_bridge::membership::LocalEvalCensus {
    local_eval_census()
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// `P(u,v) = (u, v, 0.5 - (u-0.5)^2 - (v-0.5)^2)`: the z Bernstein coefficients
/// are `[0.25, -0.25, 0.25]` in each axis, so the FULL-net hull is the loose
/// `[0, 1]` while the true range over the centre box is `[0.48, 0.50]`.
fn bump_patch() -> Patch {
    let a = [0.25_f64, -0.25, 0.25];
    let mut data = vec![[0.0_f64; 3]; 9];
    for i in 0..3 {
        for j in 0..3 {
            data[i * 3 + j] = [i as f64 / 2.0, j as f64 / 2.0, 0.5 - a[i] - a[j]];
        }
    }
    patch_from_nets(3, 3, data, vec![1.0; 9], 1.0).expect("an admitted bump patch")
}

/// `Q(s,t) = (s, t, 0.6)`: the flat plane strictly above the bump's centre box.
fn flat_plane(z: f64) -> Patch {
    let data = vec![[0.0, 0.0, z], [0.0, 1.0, z], [1.0, 0.0, z], [1.0, 1.0, z]];
    patch_from_nets(2, 2, data, vec![1.0; 4], 1.0).expect("an admitted flat plane")
}

// ---------------------------------------------------------------------------
// The route-selectable `CharacteristicPair` adapter over two landed patches.
// ---------------------------------------------------------------------------

struct RoutePair {
    p: Patch,
    q: Patch,
    restricted: bool,
}

impl RoutePair {
    fn range(&self, patch: &Patch, u: [f64; 2], v: [f64; 2]) -> ([f64; 3], [f64; 3]) {
        let (u, v) = iv(u, v);
        if self.restricted {
            restricted_patch_range(patch, u, v)
        } else {
            patch_range(patch, u, v)
        }
    }

    fn du(&self, patch: &Patch, u: [f64; 2], v: [f64; 2]) -> [Iv; 3] {
        let (u, v) = iv(u, v);
        if self.restricted {
            restricted_patch_derivative_u(patch, u, v)
        } else {
            patch_derivative_u(patch, u, v)
        }
    }

    fn dv(&self, patch: &Patch, u: [f64; 2], v: [f64; 2]) -> [Iv; 3] {
        let (u, v) = iv(u, v);
        if self.restricted {
            restricted_patch_derivative_v(patch, u, v)
        } else {
            patch_derivative_v(patch, u, v)
        }
    }

    fn hess(&self, patch: &Patch, u: [f64; 2], v: [f64; 2]) -> [[[Iv; 2]; 2]; 3] {
        let (u, v) = iv(u, v);
        if self.restricted {
            restricted_patch_hessian(patch, u, v)
        } else {
            patch_hessian_global(patch, u, v)
        }
    }
}

fn pair_neg(a: Iv) -> Interval {
    [next_down(-a.hi), next_up(-a.lo)]
}

fn pair(a: Iv) -> Interval {
    [a.lo, a.hi]
}

fn pair_cross(a: [Iv; 3], b: [Iv; 3]) -> [Interval; 3] {
    let mul = |x: Interval, y: Interval| -> Interval {
        let candidates = [x[0] * y[0], x[0] * y[1], x[1] * y[0], x[1] * y[1]];
        let lo = candidates.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = candidates.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        [next_down(lo), next_up(hi)]
    };
    let sub =
        |x: Interval, y: Interval| -> Interval { [next_down(x[0] - y[1]), next_up(x[1] - y[0])] };
    [
        sub(mul(pair(a[1]), pair(b[2])), mul(pair(a[2]), pair(b[1]))),
        sub(mul(pair(a[2]), pair(b[0])), mul(pair(a[0]), pair(b[2]))),
        sub(mul(pair(a[0]), pair(b[1])), mul(pair(a[1]), pair(b[0]))),
    ]
}

impl CharacteristicPair for RoutePair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let p = patch_eval(&self.p, x[0], x[1]);
        let q = patch_eval(&self.q, x[2], x[3]);
        [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
    }

    fn residual_interval(&self, b: &[[f64; 2]; 4]) -> [Interval; 3] {
        let (p_lo, p_hi) = self.range(&self.p, b[0], b[1]);
        let (q_lo, q_hi) = self.range(&self.q, b[2], b[3]);
        std::array::from_fn(|axis| {
            [
                next_down(p_lo[axis] - q_hi[axis]),
                next_up(p_hi[axis] - q_lo[axis]),
            ]
        })
    }

    fn jacobian(&self, b: &[[f64; 2]; 4]) -> [[Interval; 4]; 3] {
        let pu = self.du(&self.p, b[0], b[1]);
        let pv = self.dv(&self.p, b[0], b[1]);
        let qu = self.du(&self.q, b[2], b[3]);
        let qv = self.dv(&self.q, b[2], b[3]);
        std::array::from_fn(|row| {
            [
                pair(pu[row]),
                pair(pv[row]),
                pair_neg(qu[row]),
                pair_neg(qv[row]),
            ]
        })
    }

    fn hessian(&self, b: &[[f64; 2]; 4]) -> [[[Interval; 4]; 4]; 3] {
        let p = self.hess(&self.p, b[0], b[1]);
        let q = self.hess(&self.q, b[2], b[3]);
        std::array::from_fn(|row| {
            let mut h = [[[0.0; 2]; 4]; 4];
            h[0][0] = pair(p[row][0][0]);
            h[0][1] = pair(p[row][0][1]);
            h[1][0] = pair(p[row][1][0]);
            h[1][1] = pair(p[row][1][1]);
            h[2][2] = pair_neg(q[row][0][0]);
            h[2][3] = pair_neg(q[row][0][1]);
            h[3][2] = pair_neg(q[row][1][0]);
            h[3][3] = pair_neg(q[row][1][1]);
            h
        })
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        pair_cross(
            patch_derivative_u(
                &self.p,
                Iv { lo: u[0], hi: u[1] },
                Iv { lo: v[0], hi: v[1] },
            ),
            patch_derivative_v(
                &self.p,
                Iv { lo: u[0], hi: u[1] },
                Iv { lo: v[0], hi: v[1] },
            ),
        )
    }

    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        pair_cross(
            patch_derivative_u(
                &self.q,
                Iv { lo: s[0], hi: s[1] },
                Iv { lo: t[0], hi: t[1] },
            ),
            patch_derivative_v(
                &self.q,
                Iv { lo: s[0], hi: s[1] },
                Iv { lo: t[0], hi: t[1] },
            ),
        )
    }
}

// ---------------------------------------------------------------------------
// (a) Restriction exactness: contain the true range, tighter than global.
// ---------------------------------------------------------------------------

#[test]
fn restricted_enclosure_contains_the_true_range_and_is_tighter() {
    let patch = bump_patch();
    let u = [0.4_f64, 0.6];
    let v = [0.4_f64, 0.6];

    let global = patch_range(&patch, iv(u, v).0, iv(u, v).1);
    let restricted = restricted_patch_range(&patch, iv(u, v).0, iv(u, v).1);

    // Containment of the true image at probe points (the T1 soundness core).
    for &uu in &[0.4_f64, 0.45, 0.5, 0.55, 0.6] {
        for &vv in &[0.4_f64, 0.45, 0.5, 0.55, 0.6] {
            let image = patch_eval(&patch, uu, vv);
            for axis in 0..3 {
                assert!(
                    restricted.0[axis] <= image[axis] && image[axis] <= restricted.1[axis],
                    "axis {axis} image {image:?} escapes the restricted enclosure {restricted:?}"
                );
                assert!(
                    global.0[axis] <= image[axis] && image[axis] <= global.1[axis],
                    "axis {axis} image {image:?} escapes the global enclosure {global:?}"
                );
            }
        }
    }

    // The restricted z-enclosure is strictly tighter than the full-net hull.
    let global_width = global.1[2] - global.0[2];
    let restricted_width = restricted.1[2] - restricted.0[2];
    assert!(
        restricted_width < global_width,
        "restricted z-width {restricted_width} must be below the global {global_width}"
    );
    // The restricted enclosure stays inside the global one up to the outward
    // extraction radius (the fine-grained ULP check, H-3 same-line epsilon).
    let slack = extraction_epsilon(restrict_levels(3, 3), root_magnitude(&patch)[2]) + 1.0e-15; // H-3
    for axis in 0..3 {
        assert!(
            restricted.0[axis] >= global.0[axis] - slack,
            "axis {axis} lower"
        );
        assert!(
            restricted.1[axis] <= global.1[axis] + slack,
            "axis {axis} upper"
        );
    }
}

// ---------------------------------------------------------------------------
// (b) The restricted route decides where the global route is loose.
// ---------------------------------------------------------------------------

#[test]
fn restricted_route_decides_where_the_global_route_is_loose() {
    let patch = bump_patch();
    let plane = flat_plane(0.6);

    let global = RoutePair {
        p: patch.clone(),
        q: plane.clone(),
        restricted: false,
    };
    let restricted = RoutePair {
        p: patch,
        q: plane,
        restricted: true,
    };
    let box_ = [[0.4, 0.6], [0.4, 0.6], [0.0, 1.0], [0.0, 1.0]];

    let g = global.residual_interval(&box_);
    let r = restricted.residual_interval(&box_);

    // The global basis intervals straddle zero: the decision is inconclusive.
    let g_straddles = (0..3).any(|axis| g[axis][0] <= 0.0 && g[axis][1] >= 0.0);
    assert!(
        g_straddles,
        "the loose global route must straddle zero: {g:?}"
    );

    // The restricted route excludes zero on the z component: the pair is
    // certified zero-free over the box.
    assert!(
        r[2][0] > 0.0 || r[2][1] < 0.0,
        "the restricted route must decide the z component: {r:?}"
    );

    // Soundness: no probe residual value is excluded -- including the probe
    // that defeats the naive "use the enclosure midpoint as a decision".
    for &uu in &[0.4_f64, 0.45, 0.5, 0.55, 0.6] {
        for &vv in &[0.4_f64, 0.45, 0.5, 0.55, 0.6] {
            for &ss in &[0.0_f64, 0.5, 1.0] {
                for &tt in &[0.0_f64, 0.5, 1.0] {
                    let value = restricted.residual([uu, vv, ss, tt]);
                    for axis in 0..3 {
                        assert!(
                            r[axis][0] <= value[axis] && value[axis] <= r[axis][1],
                            "probe value {value:?} escapes the restricted enclosure {r:?}"
                        );
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// (c) The three audits, each pinned by a test.
// ---------------------------------------------------------------------------

#[test]
fn audit_a_split_points_are_rounded_outward() {
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("fn outward_cell"),
        "the outward-split audit helper must exist"
    );

    // Behavioral: a degenerate box at an inexact parameter still encloses the
    // image, because the de Casteljau split points are widened outward.
    let patch = bump_patch();
    let x = 0.1_f64 + 0.2; // 0.30000000000000004, not a tidy neighbour
    let r = restricted_patch_range(&patch, iv([x, x], [x, x]).0, iv([x, x], [x, x]).1);
    let image = patch_eval(&patch, x, x);
    for axis in 0..3 {
        assert!(
            r.0[axis] <= image[axis] && image[axis] <= r.1[axis],
            "axis {axis} image {image:?} escapes the outward split enclosure {r:?}"
        );
    }
}

#[test]
fn audit_b_restriction_is_from_the_root_net_directly() {
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("let (lo, hi) = control_range(patch, &cell);"),
        "the restricted range must restrict from the root net via control_range"
    );
    assert!(
        source.contains("fn outward_cell") && source.contains("let cell = outward_cell(u, v);"),
        "every restricted entry point builds its own cell from the root query"
    );

    // A repeated restriction of the same root box is bit-identical: no chained
    // parent state can leak between calls.
    let patch = bump_patch();
    assert_eq!(
        restricted_patch_range(
            &patch,
            iv([0.3, 0.7], [0.2, 0.8]).0,
            iv([0.3, 0.7], [0.2, 0.8]).1
        ),
        restricted_patch_range(
            &patch,
            iv([0.3, 0.7], [0.2, 0.8]).0,
            iv([0.3, 0.7], [0.2, 0.8]).1
        ),
    );
}

#[test]
fn audit_c_rational_positive_weight_refusal_path() {
    // A non-positive stored weight is refused at construction.
    let data = vec![
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
    ];
    assert!(
        patch_from_nets(2, 2, data.clone(), vec![1.0, 0.0, 1.0, 1.0], 1.0).is_none(),
        "a zero weight must refuse"
    );
    assert!(
        patch_from_nets(2, 2, data, vec![1.0, -0.5, 1.0, 1.0], 1.0).is_none(),
        "a negative weight must refuse"
    );

    // A positive-weight rational patch passes the `w - epsilon > 0` audit and
    // defers to the landed cleared route, which stays sound.
    let patch = patch_from_nets(
        2,
        2,
        vec![
            [0.0, 0.0, 0.4],
            [0.0, 1.0, 0.4],
            [1.0, 0.0, 0.4],
            [1.0, 1.0, 0.4],
        ],
        vec![1.05, 1.1, 1.15, 1.2],
        1.0,
    )
    .expect("an admitted positive-weight rational patch");
    assert!(!patch.unit_weight(), "the fixture is rational");
    let r = restricted_patch_range(&patch, Iv { lo: 0.0, hi: 1.0 }, Iv { lo: 0.0, hi: 1.0 });
    for &x in &[0.0_f64, 0.25, 0.5, 0.75, 1.0] {
        let image = patch_eval(&patch, x, x);
        for axis in 0..3 {
            assert!(
                r.0[axis] <= image[axis] && image[axis] <= r.1[axis],
                "rational axis {axis} image {image:?} escapes {r:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (d) The route counters emit on both routes.
// ---------------------------------------------------------------------------

#[test]
fn route_counters_emit_both_routes() {
    let patch = bump_patch();
    let u = [0.3_f64, 0.7];
    let v = [0.2_f64, 0.8];

    reset_local_eval_census();
    let _ = patch_range(&patch, iv(u, v).0, iv(u, v).1);
    let global = local_a_census();
    assert!(
        global.net_products > 0,
        "the global route must count products"
    );
    assert_eq!(
        global.restrict_passes, 0,
        "the global route never restricts"
    );

    reset_local_eval_census();
    let _ = restricted_patch_range(&patch, iv(u, v).0, iv(u, v).1);
    let _ = restricted_patch_derivative_u(&patch, iv(u, v).0, iv(u, v).1);
    let _ = restricted_patch_derivative_v(&patch, iv(u, v).0, iv(u, v).1);
    let _ = restricted_patch_hessian(&patch, iv(u, v).0, iv(u, v).1);
    let restricted = local_a_census();
    assert!(
        restricted.net_products > 0,
        "the restricted route must count products"
    );
    assert!(
        restricted.restrict_passes >= 4,
        "one restrict per evaluation site; got {}",
        restricted.restrict_passes
    );

    // The flop check: restriction does not add coefficient products (a
    // restricted net has the same coefficient count as the full one).
    assert!(
        restricted.net_products <= 4 * global.net_products,
        "restricted net_products {} vs global {}: flop blow-up",
        restricted.net_products,
        global.net_products
    );

    println!(
        "LOCAL_A_COUNTERS global_net_products={} global_restrict_passes={} restricted_net_products={} restricted_restrict_passes={}",
        global.net_products,
        global.restrict_passes,
        restricted.net_products,
        restricted.restrict_passes
    );
}

// ---------------------------------------------------------------------------
// (e) The route toggle is source-pinned and defaults to restricted.
// ---------------------------------------------------------------------------

#[test]
fn route_toggle_is_source_pinned() {
    assert!(SEED_RESTRICTED_ROUTE, "production default is restricted");

    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("pub const SEED_RESTRICTED_ROUTE: bool = true;"),
        "the toggle const must pin the restricted production default"
    );
    assert!(
        source.contains("restricted_patch_range(self.p"),
        "the residual adapter must call the restricted route"
    );
    assert!(
        source.contains("restricted_patch_derivative_u(self.p"),
        "the jacobian adapter must call the restricted route"
    );
    assert!(
        source.contains("SEED_RESTRICTED_ROUTE && patch.unit_weight()"),
        "the hessian route must be toggled"
    );

    // The recorded kernel-parametric constants.
    assert_eq!(RESTRICT_ETA, 4.0 * (f64::EPSILON / 2.0));
    assert_eq!(restrict_levels(3, 3), 4);
    let eps = extraction_epsilon(4, 1.0);
    assert!(eps > 0.0 && eps < 1.0e-12, "epsilon {eps} out of range");
}

// ---------------------------------------------------------------------------
// (f) Differential acceptance: the certified set grows, never shrinks.
// ---------------------------------------------------------------------------

#[test]
fn differential_certified_set_is_a_superset() {
    // The bump sits strictly below `z = 0.6`, so the pair is zero-free over
    // every sub-box. The global full-net route cannot decide most boxes (its
    // loose hull straddles zero); the restricted route decides them. The
    // certified zero-free set is therefore a superset (set-inclusion, never
    // bitwise; a lost certificate is a hard failure).
    let patch = bump_patch();
    let plane = flat_plane(0.6);
    let global = RoutePair {
        p: patch.clone(),
        q: plane.clone(),
        restricted: false,
    };
    let restricted = RoutePair {
        p: patch,
        q: plane,
        restricted: true,
    };

    let n = 8u32;
    let mut global_certified = 0usize;
    let mut restricted_certified = 0usize;
    let mut lost = 0usize;
    for i in 0..n {
        for j in 0..n {
            let a = i as f64 / n as f64;
            let b = (i + 1) as f64 / n as f64;
            let c = j as f64 / n as f64;
            let d = (j + 1) as f64 / n as f64;
            let cell = [[a, b], [c, d], [0.0, 1.0], [0.0, 1.0]];
            let g = global.residual_interval(&cell);
            let r = restricted.residual_interval(&cell);
            let g_excludes = (0..3).any(|axis| g[axis][0] > 0.0 || g[axis][1] < 0.0);
            let r_excludes = (0..3).any(|axis| r[axis][0] > 0.0 || r[axis][1] < 0.0);
            if g_excludes {
                global_certified += 1;
                if !r_excludes {
                    lost += 1;
                }
            }
            if r_excludes {
                restricted_certified += 1;
            }
        }
    }

    assert_eq!(
        lost, 0,
        "the restricted route lost {lost} global zero-free certificates"
    );
    assert!(
        restricted_certified >= global_certified,
        "restricted certified {restricted_certified} < global {global_certified}"
    );
    println!(
        "LOCAL_A_DIFFERENTIAL global_certified={global_certified} restricted_certified={restricted_certified}"
    );
}

// ---------------------------------------------------------------------------
// The recorded fixture metrics (for RESULT.json).
// ---------------------------------------------------------------------------

#[test]
#[ignore = "measurement tier: run with --ignored when the local-a cascade changes"]
fn cascade_census_on_the_fixture() {
    let patch = bump_patch();
    let plane = flat_plane(0.6);
    let cell = [[0.0_f64, 1.0]; 4];
    for (label, restricted) in [("global", false), ("restricted", true)] {
        let pair = RoutePair {
            p: patch.clone(),
            q: plane.clone(),
            restricted,
        };
        let result = seed_pair(&pair, &cell, CharacteristicConfig::default());
        let census = match &result {
            Ok(set) => &set.census,
            Err(failure) => &failure.census,
        };
        println!(
            "LOCAL_A_CASCADE route={label} face_interval_nodes={} contraction_steps={} face_nodes_pruned_certified={} directions_tried={}",
            census.face_interval_nodes,
            census.contraction_steps,
            census.face_nodes_pruned_certified,
            census.directions_tried
        );
    }
}

#[test]
fn fixture_metrics_are_recorded() {
    let patch = bump_patch();
    let levels = restrict_levels(3, 3);
    let m = root_magnitude(&patch);
    reset_local_eval_census();
    let _ = restricted_patch_range(&patch, Iv { lo: 0.4, hi: 0.6 }, Iv { lo: 0.4, hi: 0.6 });
    let census = local_a_census();
    println!(
        "LOCAL_A_METRICS eta={RESTRICT_ETA:.17e} levels={levels} m_z={:.17e} epsilon_z={:.17e} net_products={} restrict_passes={}",
        m[2],
        extraction_epsilon(levels, m[2]),
        census.net_products,
        census.restrict_passes
    );
}
