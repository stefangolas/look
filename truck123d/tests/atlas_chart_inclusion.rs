//! CT-401A-CHART-INCLUSION required suite — the Krawczyk chart certificate C1.
//!
//! The harness under test is `truck123d/src/atlas/chart_inclusion.rs`. The
//! CT-000 spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare
//! this Wave-4 leaf, and the packet's `write_allow` covers only the module and
//! this suite, so no module-registration edit is made (that would be a
//! writeset violation). The suite compiles `contract.rs` and
//! `chart_inclusion.rs` directly with `#[path]` and re-exports them under an
//! `atlas` module so the module's `crate::atlas::contract` paths resolve
//! exactly as they will once a later integration packet registers it — the
//! landed `atlas_cosupport.rs` pattern.
//!
//! The suite pins the packet's four obligations: (a) a transversal contact
//! certifies a chart through a known intersection edge and the containment is
//! asserted; (b) a tangential contact refuses with `NoChartCertificate`;
//! (c) the same seed certifies to the bit-identical box on repeated runs; and
//! (d) a plane-plane line intersection certifies with the marching coordinate
//! equal to the line direction's dominant axis.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract.rs` symbols this suite pulls in.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
        }
    }
    pub use crate::{chart_inclusion, contract};
}

use atlas::chart_inclusion::{
    ChartCertificate, ChartRefusal, ContactBox, ContactJacobian, ContactSystem, Interval,
    certify_chart,
};
use atlas::contract::{interval_add, interval_scale, next_down, next_up};

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers for the analytic fixtures.
//
// `chart_inclusion`'s own multiplication helpers are private to the module; the
// fixtures re-derive the same outward-rounded product so the ground truth is
// independent of the harness.
// ---------------------------------------------------------------------------

/// The degenerate interval `[x, x]`.
fn iv(x: f64) -> [f64; 2] {
    [x, x]
}

/// The outward-rounded interval product `a * b`.
fn mul(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// The outward-rounded square `a * a`.
fn sq(a: [f64; 2]) -> [f64; 2] {
    mul(a, a)
}

/// The outward-rounded interval difference `a - s` by a scalar.
fn sub_scalar(a: [f64; 2], s: f64) -> [f64; 2] {
    [next_down(a[0] - s), next_up(a[1] - s)]
}

/// The exact dot product of a vector with a point.
fn dot(point: [f64; 3], normal: [f64; 3]) -> f64 {
    point[0] * normal[0] + point[1] * normal[1] + point[2] * normal[2]
}

// ---------------------------------------------------------------------------
// Fixture (a): a sphere and a plane, two transversally intersecting surfaces
// whose intersection is the known circle `x^2 + y^2 = 1, z = 0`.
// ---------------------------------------------------------------------------

/// `F1 = x^2 + y^2 + z^2 - 1` (the unit sphere), `F2 = n . p - d` (a plane).
struct SpherePlane {
    normal: [f64; 3],
    offset: f64,
}

impl ContactSystem for SpherePlane {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [
            point[0] * point[0] + point[1] * point[1] + point[2] * point[2] - 1.0,
            dot(point, self.normal) - self.offset,
        ]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        let sphere = interval_add(
            interval_add(interval_add(iv(-1.0), sq(domain[0])), sq(domain[1])),
            sq(domain[2]),
        );
        let mut plane = iv(-self.offset);
        for axis in 0..3 {
            plane = interval_add(plane, interval_scale(domain[axis], self.normal[axis]));
        }
        [sphere, plane]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        [
            [
                interval_scale(domain[0], 2.0),
                interval_scale(domain[1], 2.0),
                interval_scale(domain[2], 2.0),
            ],
            [iv(self.normal[0]), iv(self.normal[1]), iv(self.normal[2])],
        ]
    }
}

// ---------------------------------------------------------------------------
// Fixture (b): two internally tangent spheres. Their contact is tangential at
// `(0, 0, 1)`: the gradients are antiparallel, the contact curve degenerates to
// a point, and the midpoint graph Jacobian is singular.
// ---------------------------------------------------------------------------

/// `F1 = x^2 + y^2 + z^2 - 1`, `F2 = x^2 + y^2 + (z - 2)^2 - 1`.
struct TangentSpheres;

impl ContactSystem for TangentSpheres {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [
            point[0] * point[0] + point[1] * point[1] + point[2] * point[2] - 1.0,
            point[0] * point[0] + point[1] * point[1] + (point[2] - 2.0) * (point[2] - 2.0) - 1.0,
        ]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        let first = interval_add(
            interval_add(interval_add(iv(-1.0), sq(domain[0])), sq(domain[1])),
            sq(domain[2]),
        );
        let shifted = sub_scalar(domain[2], 2.0);
        let second = interval_add(
            interval_add(interval_add(iv(-1.0), sq(domain[0])), sq(domain[1])),
            sq(shifted),
        );
        [first, second]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        [
            [
                interval_scale(domain[0], 2.0),
                interval_scale(domain[1], 2.0),
                interval_scale(domain[2], 2.0),
            ],
            [
                interval_scale(domain[0], 2.0),
                interval_scale(domain[1], 2.0),
                interval_scale(sub_scalar(domain[2], 2.0), 2.0),
            ],
        ]
    }
}

// ---------------------------------------------------------------------------
// Fixture (d): two non-parallel planes. Their intersection is the known line
// whose direction is `n1 x n2`.
// ---------------------------------------------------------------------------

/// `F1 = n1 . p - d1`, `F2 = n2 . p - d2`.
struct PlanePlane {
    n1: [f64; 3],
    d1: f64,
    n2: [f64; 3],
    d2: f64,
}

impl ContactSystem for PlanePlane {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [dot(point, self.n1) - self.d1, dot(point, self.n2) - self.d2]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        let mut first = iv(-self.d1);
        let mut second = iv(-self.d2);
        for axis in 0..3 {
            first = interval_add(first, interval_scale(domain[axis], self.n1[axis]));
            second = interval_add(second, interval_scale(domain[axis], self.n2[axis]));
        }
        [first, second]
    }

    fn jacobian(&self, _domain: &ContactBox) -> ContactJacobian {
        [
            [iv(self.n1[0]), iv(self.n1[1]), iv(self.n1[2])],
            [iv(self.n2[0]), iv(self.n2[1]), iv(self.n2[2])],
        ]
    }
}

/// A box `[-half, half]^3`.
fn centered_box(half: f64) -> ContactBox {
    [[-half, half], [-half, half], [-half, half]]
}

/// Asserts the certificate's strict interior containment, axis by axis.
fn assert_contained(certificate: &ChartCertificate) {
    for axis in 0..2 {
        assert!(
            certificate.krawczyk_box[axis][0] > certificate.graph_box[axis][0],
            "axis {axis}: lower edge not strictly inside"
        );
        assert!(
            certificate.krawczyk_box[axis][1] < certificate.graph_box[axis][1],
            "axis {axis}: upper edge not strictly inside"
        );
    }
    let ratio = certificate.containment_ratio();
    assert!(
        ratio >= 0.0 && ratio < 1.0,
        "containment ratio must be in [0, 1), got {ratio}"
    );
}

// ---------------------------------------------------------------------------
// (a) A transversal contact certifies a chart; the containment is asserted.
// ---------------------------------------------------------------------------

#[test]
fn transversal_contact_certifies_a_chart() {
    // The unit sphere and the plane `z = 0` meet transversally in the unit
    // circle; the seed `(1, 0, 0)` is a known point on that edge.
    let system = SpherePlane {
        normal: [0.0, 0.0, 1.0],
        offset: 0.0,
    };
    let half = 1.0e-3;
    let domain = [[1.0 - half, 1.0 + half], [-half, half], [-half, half]];
    let certificate = certify_chart(&system, [1.0, 0.0, 0.0], domain)
        .expect("the transversal circle must certify a chart");

    // The tangent at the seed is `(0, -2, 0)`: the dominant axis is `y`.
    assert_eq!(certificate.marching, 1);
    assert_eq!(certificate.marching_name(), "y");
    assert_eq!(certificate.graph_axes, [0, 2]);
    assert_contained(&certificate);
}

// ---------------------------------------------------------------------------
// (b) A tangential contact refuses with `NoChartCertificate`.
// ---------------------------------------------------------------------------

#[test]
fn tangential_contact_refuses() {
    // Two internally tangent spheres: the contact curves merge at `(0, 0, 1)`
    // and the midpoint graph Jacobian is singular, so no chart exists.
    let half = 1.0e-2;
    let domain = [[-half, half], [-half, half], [1.0 - half, 1.0 + half]];
    let refusal = certify_chart(&TangentSpheres, [0.0, 0.0, 1.0], domain)
        .expect_err("a tangential contact has no chart certificate");
    assert_eq!(refusal, ChartRefusal::NoChartCertificate);
}

// ---------------------------------------------------------------------------
// (c) Determinism: the same seed certifies to the bit-identical box.
// ---------------------------------------------------------------------------

#[test]
fn repeated_certification_is_bit_identical() {
    let system = SpherePlane {
        normal: [0.0, 0.0, 1.0],
        offset: 0.0,
    };
    let half = 1.0e-3;
    let domain = [[1.0 - half, 1.0 + half], [-half, half], [-half, half]];
    let seed = [1.0, 0.0, 0.0];
    let first = certify_chart(&system, seed, domain).expect("first run certifies");
    let second = certify_chart(&system, seed, domain).expect("second run certifies");
    assert_eq!(first, second, "the certificate must be bit-identical");
    assert_eq!(first.krawczyk_box, second.krawczyk_box);
    assert_eq!(first.marching, second.marching);
}

// ---------------------------------------------------------------------------
// (d) A plane-plane line certifies with the marching coordinate on the line
// direction's dominant axis.
// ---------------------------------------------------------------------------

#[test]
fn plane_plane_line_marches_along_the_dominant_axis() {
    // `x = 0` and `y = 0` meet in the `z` axis, direction `(0, 0, 1)`: the
    // dominant axis is the third one (`t`).
    let system = PlanePlane {
        n1: [1.0, 0.0, 0.0],
        d1: 0.0,
        n2: [0.0, 1.0, 0.0],
        d2: 0.0,
    };
    let domain = centered_box(0.1);
    let certificate =
        certify_chart(&system, [0.0, 0.0, 0.0], domain).expect("the plane-plane line must certify");
    assert_eq!(certificate.marching, 2);
    assert_eq!(certificate.marching_name(), "t");
    assert_eq!(certificate.graph_axes, [0, 1]);
    // The affine system certifies one-shot: the image collapses to the seed.
    assert!(certificate.containment_ratio() < 1.0e-12);
    assert_contained(&certificate);
}
