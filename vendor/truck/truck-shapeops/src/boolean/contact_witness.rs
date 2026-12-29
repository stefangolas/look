#![deny(clippy::unwrap_used)]

//! Restricted contact witnesses and the exact analytic contact catalogue.
//!
//! A [`ContactWitness`] is a proposition about two faces of one result
//! revision: where they meet (a curve restriction or a point), how their
//! tangent planes relate there, which side of each other they lie on when
//! that is known, and the grade of each part. It is valid only on its
//! restriction: a split narrows the restriction, an invertible affine map
//! transports it, and a replaced face invalidates it.
//!
//! First-order tangency does not decide sidedness: `z = 0` touches
//! `z = x^2`, crosses `z = x^3` and coincides with `z = 0`, all with the same
//! tangent plane along `x = 0`. A witness therefore records sidedness
//! separately from the tangent-plane relation, and leaves it `Unknown` when
//! nothing proves it.
//!
//! [`analytic_contact`] decides the contact of two analytic carriers in
//! closed form for the pairs it names; every other pair returns
//! [`AnalyticContact::Unsupported`] rather than a guess.

use truck_epistemics::P2Grade;

use super::result_table::{add, cross, dot, norm, normalize, scale, sub, FaceCarrier, FaceId};

/// How the tangent planes of the two faces relate on the restriction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TangentRelation {
    /// The tangent planes differ: a crossing intersection.
    Transverse,
    /// The tangent planes agree (normals parallel or antiparallel).
    Tangent,
    /// The two carriers are the same surface on the restriction.
    Coincident,
}

/// The local side relation of the two faces near the restriction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sidedness {
    /// Each face stays on one side of the other (a touch).
    Touching,
    /// The faces cross each other.
    Crossing,
    /// Not established.
    Unknown,
}

/// The geometric restriction a witness speaks for.
#[derive(Clone, Debug, PartialEq)]
pub enum ContactRestriction {
    /// An ordered run of points along the contact curve. `closed` marks a
    /// loop whose last point joins the first.
    Curve {
        /// The station points, in order.
        points: Vec<[f64; 3]>,
        /// Whether the run is a closed loop.
        closed: bool,
    },
    /// An isolated contact point.
    Point([f64; 3]),
}

/// Where a witness came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WitnessProvenance {
    /// The spring curve of an authored blend against its support face.
    BlendSpring,
    /// Decided by the closed-form analytic catalogue.
    AnalyticCatalogue,
}

/// A restricted contact proposition between two faces of one revision.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactWitness {
    /// The two faces, lower id first.
    pub faces: (FaceId, FaceId),
    /// The restriction the witness covers.
    pub restriction: ContactRestriction,
    /// Tangent-plane relation on the restriction.
    pub relation: TangentRelation,
    /// Side relation, when proved.
    pub sidedness: Sidedness,
    /// Grade of the incidence part (the points lie on both faces).
    pub incidence_grade: P2Grade,
    /// Grade of the tangent-plane part.
    pub relation_grade: P2Grade,
    /// The largest measured residual behind the grades.
    pub residual: f64,
    /// Origin of the proposition.
    pub provenance: WitnessProvenance,
}

impl ContactWitness {
    /// Whether this witness speaks for `face`.
    pub fn touches_face(&self, face: FaceId) -> bool {
        self.faces.0 == face || self.faces.1 == face
    }

    /// Transports the witness through `x -> a x + b`. Incidence, tangent
    /// relation and sidedness are preserved by an invertible affine map;
    /// the residual grows by at most the spectral norm of `a`, which is
    /// bounded here by its Frobenius norm. A singular map refuses.
    pub fn transported(&self, a: [[f64; 3]; 3], b: [f64; 3]) -> Option<Self> {
        let det = dot(a[0], cross(a[1], a[2]));
        if !(det.is_finite() && det.abs() > 1.0e-300) {
            return None;
        }
        let map = |p: [f64; 3]| add([dot(a[0], p), dot(a[1], p), dot(a[2], p)], b);
        let restriction = match &self.restriction {
            ContactRestriction::Curve { points, closed } => ContactRestriction::Curve {
                points: points.iter().map(|&p| map(p)).collect(),
                closed: *closed,
            },
            ContactRestriction::Point(p) => ContactRestriction::Point(map(*p)),
        };
        let frob = a.iter().map(|row| dot(*row, *row)).sum::<f64>().sqrt();
        Some(Self {
            restriction,
            residual: self.residual * frob,
            ..self.clone()
        })
    }

    /// Narrows a curve witness to the stations `range` (inclusive start,
    /// exclusive end). A closed loop becomes an open run. Returns `None` when
    /// the range leaves fewer than two stations or the witness is a point.
    pub fn restricted(&self, range: std::ops::Range<usize>) -> Option<Self> {
        let ContactRestriction::Curve { points, .. } = &self.restriction else {
            return None;
        };
        if range.len() < 2 {
            return None;
        }
        let sliced = points.get(range)?;
        Some(Self {
            restriction: ContactRestriction::Curve {
                points: sliced.to_vec(),
                closed: false,
            },
            ..self.clone()
        })
    }
}

/// The closed-form contact of two analytic carriers.
#[derive(Clone, Debug, PartialEq)]
pub enum AnalyticContact {
    /// The carriers do not meet.
    Disjoint,
    /// The carriers meet transversally (no tangency anywhere on their
    /// intersection), with the intersection type left to the tracer.
    Transverse,
    /// The carriers touch along a straight ruling.
    TangentLine {
        /// A point on the ruling.
        point: [f64; 3],
        /// The unit ruling direction.
        direction: [f64; 3],
    },
    /// The carriers touch along a circle.
    TangentCircle {
        /// Circle centre.
        center: [f64; 3],
        /// Unit circle axis.
        axis: [f64; 3],
        /// Circle radius.
        radius: f64,
    },
    /// The carriers touch at one point.
    TangentPoint([f64; 3]),
    /// The carriers are the same surface.
    Coincident,
    /// Two equal-radius cylinders whose axes cross: the intersection is two
    /// ellipses in the bisector planes through the axis crossing point,
    /// meeting at the two points on the common perpendicular where the
    /// surfaces are tangent.
    CrossingEllipses {
        /// The axis crossing point.
        center: [f64; 3],
        /// Unit normals of the two bisector planes, `a - b` and `a + b`.
        plane_normals: [[f64; 3]; 2],
        /// The two tangent points.
        tangent_points: [[f64; 3]; 2],
    },
    /// The pair is outside the catalogue.
    Unsupported,
}

/// Decides the contact of two analytic carriers in closed form.
///
/// `tol` is the absolute length tolerance for the equalities the decision
/// turns on (radii sums, distances); `ang_tol` the tolerance on unit-vector
/// dot products. A decision taken within a tolerance is a snapped decision;
/// [`analytic_contact_graded`] returns the gap with it.
pub fn analytic_contact(a: &FaceCarrier, b: &FaceCarrier, tol: f64) -> AnalyticContact {
    analytic_contact_graded(a, b, tol).0
}

/// [`analytic_contact`] together with the largest equality gap the decision
/// relied on (`0.0` when every equality held exactly).
pub fn analytic_contact_graded(
    a: &FaceCarrier,
    b: &FaceCarrier,
    tol: f64,
) -> (AnalyticContact, f64) {
    let ang_tol = 1.0e-9;
    match (a, b) {
        (FaceCarrier::Plane { .. }, FaceCarrier::Plane { .. }) => plane_plane(a, b, tol, ang_tol),
        (FaceCarrier::Plane { origin, normal, .. }, other)
        | (other, FaceCarrier::Plane { origin, normal, .. }) => {
            let h = dot(*normal, *origin);
            plane_with(*normal, h, other, tol, ang_tol)
        }
        (
            FaceCarrier::Cylinder {
                origin: o1,
                axis: a1,
                radius: r1,
                ..
            },
            FaceCarrier::Cylinder {
                origin: o2,
                axis: a2,
                radius: r2,
                ..
            },
        ) => cylinder_cylinder(
            CylSpec {
                origin: *o1,
                axis: *a1,
                radius: *r1,
            },
            CylSpec {
                origin: *o2,
                axis: *a2,
                radius: *r2,
            },
            tol,
            ang_tol,
        ),
        (
            FaceCarrier::Sphere {
                center: c1,
                radius: r1,
                ..
            },
            FaceCarrier::Sphere {
                center: c2,
                radius: r2,
                ..
            },
        ) => sphere_sphere(*c1, *r1, *c2, *r2, tol),
        (
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius,
                ..
            },
            FaceCarrier::Sphere {
                center, radius: rs, ..
            },
        )
        | (
            FaceCarrier::Sphere {
                center, radius: rs, ..
            },
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius,
                ..
            },
        ) => cylinder_sphere(*origin, *axis, *radius, *center, *rs, tol),
        (
            FaceCarrier::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
                ..
            },
            FaceCarrier::Cylinder {
                origin,
                axis: ca,
                radius,
                ..
            },
        )
        | (
            FaceCarrier::Cylinder {
                origin,
                axis: ca,
                radius,
                ..
            },
            FaceCarrier::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
                ..
            },
        ) => torus_cylinder(
            TorusSpec {
                center: *center,
                axis: *axis,
                big_r: *major_radius,
                small_r: *minor_radius,
            },
            CylSpec {
                origin: *origin,
                axis: *ca,
                radius: *radius,
            },
            tol,
            ang_tol,
        ),
        _ => (AnalyticContact::Unsupported, 0.0),
    }
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    normalize(v)
}

fn plane_plane(a: &FaceCarrier, b: &FaceCarrier, tol: f64, ang_tol: f64) -> (AnalyticContact, f64) {
    let (
        FaceCarrier::Plane {
            origin: o1,
            normal: n1,
            ..
        },
        FaceCarrier::Plane {
            origin: o2,
            normal: n2,
            ..
        },
    ) = (a, b)
    else {
        return (AnalyticContact::Unsupported, 0.0);
    };
    let c = dot(*n1, *n2);
    if (c.abs() - 1.0).abs() > ang_tol {
        return (AnalyticContact::Transverse, 0.0);
    }
    let gap = dot(*n1, sub(*o2, *o1)).abs();
    if gap <= tol {
        (AnalyticContact::Coincident, gap)
    } else {
        (AnalyticContact::Disjoint, 0.0)
    }
}

/// Plane `n . x = h` against another analytic carrier.
fn plane_with(
    n: [f64; 3],
    h: f64,
    other: &FaceCarrier,
    tol: f64,
    ang_tol: f64,
) -> (AnalyticContact, f64) {
    match other {
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            ..
        } => {
            // Tangent ruling iff the axis lies in a plane parallel to the
            // plane and the axis is at distance R from it.
            let along = dot(n, *axis);
            let dist = h - dot(n, *origin);
            if along.abs() > ang_tol {
                return (AnalyticContact::Transverse, 0.0);
            }
            let gap = (dist.abs() - radius).abs();
            if gap <= tol {
                let point = add(*origin, scale(n, dist));
                let Some(direction) = unit(*axis) else {
                    return (AnalyticContact::Unsupported, 0.0);
                };
                (AnalyticContact::TangentLine { point, direction }, gap)
            } else if dist.abs() > *radius {
                (AnalyticContact::Disjoint, 0.0)
            } else {
                (AnalyticContact::Transverse, 0.0)
            }
        }
        FaceCarrier::Sphere { center, radius, .. } => {
            let dist = h - dot(n, *center);
            let gap = (dist.abs() - radius).abs();
            if gap <= tol {
                (
                    AnalyticContact::TangentPoint(add(*center, scale(n, dist))),
                    gap,
                )
            } else if dist.abs() > *radius {
                (AnalyticContact::Disjoint, 0.0)
            } else {
                (AnalyticContact::Transverse, 0.0)
            }
        }
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            ..
        } => {
            // Only the plane perpendicular to the torus axis is decided: it
            // touches the torus along the top or bottom circle of radius R.
            if (dot(n, *axis).abs() - 1.0).abs() > ang_tol {
                return (AnalyticContact::Unsupported, 0.0);
            }
            let dist = h - dot(n, *center);
            let gap = (dist.abs() - minor_radius).abs();
            if gap <= tol {
                let Some(ax) = unit(*axis) else {
                    return (AnalyticContact::Unsupported, 0.0);
                };
                (
                    AnalyticContact::TangentCircle {
                        center: add(*center, scale(n, dist)),
                        axis: ax,
                        radius: *major_radius,
                    },
                    gap,
                )
            } else if dist.abs() > *minor_radius {
                (AnalyticContact::Disjoint, 0.0)
            } else {
                (AnalyticContact::Transverse, 0.0)
            }
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            ..
        } => {
            // A plane through the apex at angle pi/2 - alpha to the axis
            // touches the cone along one ruling.
            let through_apex = (dot(n, *apex) - h).abs();
            let s = dot(n, *axis).abs();
            let gap_ang = (s - half_angle.sin()).abs();
            if through_apex <= tol && gap_ang <= ang_tol.max(1.0e-12) {
                let Some(ax) = unit(*axis) else {
                    return (AnalyticContact::Unsupported, 0.0);
                };
                // Ruling direction: the axis tilted by alpha away from n.
                let radial = sub(n, scale(ax, dot(n, ax)));
                let Some(radial) = unit(radial) else {
                    return (AnalyticContact::Unsupported, 0.0);
                };
                let sign = if dot(n, ax) > 0.0 { -1.0 } else { 1.0 };
                let dir = add(
                    scale(ax, half_angle.cos()),
                    scale(radial, sign * half_angle.sin()),
                );
                let direction = unit(dir).unwrap_or(ax);
                (
                    AnalyticContact::TangentLine {
                        point: *apex,
                        direction,
                    },
                    through_apex.max(gap_ang),
                )
            } else {
                (AnalyticContact::Unsupported, 0.0)
            }
        }
        _ => (AnalyticContact::Unsupported, 0.0),
    }
}

#[derive(Clone, Copy)]
struct CylSpec {
    origin: [f64; 3],
    axis: [f64; 3],
    radius: f64,
}

#[derive(Clone, Copy)]
struct TorusSpec {
    center: [f64; 3],
    axis: [f64; 3],
    big_r: f64,
    small_r: f64,
}

fn cylinder_cylinder(c1: CylSpec, c2: CylSpec, tol: f64, ang_tol: f64) -> (AnalyticContact, f64) {
    let CylSpec {
        origin: o1,
        axis: a1,
        radius: r1,
    } = c1;
    let CylSpec {
        origin: o2,
        axis: a2,
        radius: r2,
    } = c2;
    let (Some(a1), Some(a2)) = (unit(a1), unit(a2)) else {
        return (AnalyticContact::Unsupported, 0.0);
    };
    let c = dot(a1, a2);
    if (c.abs() - 1.0).abs() <= ang_tol {
        // Parallel axes: separation of the axes decides.
        let d = sub(o2, o1);
        let perp = sub(d, scale(a1, dot(d, a1)));
        let sep = norm(perp);
        if sep <= tol {
            let gap = (r1 - r2).abs();
            return if gap <= tol {
                (AnalyticContact::Coincident, sep.max(gap))
            } else {
                (AnalyticContact::Disjoint, 0.0)
            };
        }
        let Some(dir) = unit(perp) else {
            return (AnalyticContact::Unsupported, 0.0);
        };
        let ext = (sep - (r1 + r2)).abs();
        let int = (sep - (r1 - r2).abs()).abs();
        if ext <= tol {
            let point = add(o1, scale(dir, r1));
            return (
                AnalyticContact::TangentLine {
                    point,
                    direction: a1,
                },
                ext,
            );
        }
        if int <= tol {
            // Internal tangency: the contact is on the far side of the
            // smaller cylinder, along the direction from the larger axis.
            let point = if r1 >= r2 {
                add(o1, scale(dir, r1))
            } else {
                add(o2, scale(dir, -r2))
            };
            return (
                AnalyticContact::TangentLine {
                    point,
                    direction: a1,
                },
                int,
            );
        }
        if sep > r1 + r2 || sep < (r1 - r2).abs() {
            return (AnalyticContact::Disjoint, 0.0);
        }
        return (AnalyticContact::Transverse, 0.0);
    }
    // Non-parallel axes. The equal-radius case with intersecting axes is the
    // two-ellipse degenerate intersection.
    let n = cross(a1, a2);
    let n_len = norm(n);
    let d = sub(o2, o1);
    let skew = dot(d, n).abs() / n_len;
    let eq = (r1 - r2).abs();
    if skew <= tol && eq <= tol {
        // Axis crossing point: o1 + s a1 = o2 + t a2.
        let w = d;
        let b = c;
        let den = 1.0 - b * b;
        let s = (dot(w, a1) - b * dot(w, a2)) / den;
        let center = add(o1, scale(a1, s));
        let (Some(pa), Some(pb)) = (unit(sub(a1, a2)), unit(add(a1, a2))) else {
            return (AnalyticContact::Unsupported, 0.0);
        };
        let Some(nu) = unit(n) else {
            return (AnalyticContact::Unsupported, 0.0);
        };
        let r = 0.5 * (r1 + r2);
        return (
            AnalyticContact::CrossingEllipses {
                center,
                plane_normals: [pa, pb],
                tangent_points: [add(center, scale(nu, r)), sub(center, scale(nu, r))],
            },
            skew.max(eq),
        );
    }
    (AnalyticContact::Transverse, 0.0)
}

fn sphere_sphere(c1: [f64; 3], r1: f64, c2: [f64; 3], r2: f64, tol: f64) -> (AnalyticContact, f64) {
    let d = sub(c2, c1);
    let dist = norm(d);
    if dist <= tol {
        let gap = (r1 - r2).abs();
        return if gap <= tol {
            (AnalyticContact::Coincident, dist.max(gap))
        } else {
            (AnalyticContact::Disjoint, 0.0)
        };
    }
    let dir = scale(d, 1.0 / dist);
    let ext = (dist - (r1 + r2)).abs();
    if ext <= tol {
        return (AnalyticContact::TangentPoint(add(c1, scale(dir, r1))), ext);
    }
    let int = (dist - (r1 - r2).abs()).abs();
    if int <= tol {
        let p = if r1 >= r2 {
            add(c1, scale(dir, r1))
        } else {
            sub(c1, scale(dir, r1))
        };
        return (AnalyticContact::TangentPoint(p), int);
    }
    if dist > r1 + r2 || dist < (r1 - r2).abs() {
        (AnalyticContact::Disjoint, 0.0)
    } else {
        (AnalyticContact::Transverse, 0.0)
    }
}

fn cylinder_sphere(
    o: [f64; 3],
    axis: [f64; 3],
    rc: f64,
    c: [f64; 3],
    rs: f64,
    tol: f64,
) -> (AnalyticContact, f64) {
    let Some(a) = unit(axis) else {
        return (AnalyticContact::Unsupported, 0.0);
    };
    let d = sub(c, o);
    let off_axis = norm(sub(d, scale(a, dot(d, a))));
    if off_axis > tol {
        // Off-axis sphere-cylinder contact is a point contact at a distance
        // condition; the catalogue only decides the coaxial case.
        return (AnalyticContact::Unsupported, 0.0);
    }
    let gap = (rs - rc).abs();
    let foot = add(o, scale(a, dot(d, a)));
    if gap <= tol {
        (
            AnalyticContact::TangentCircle {
                center: foot,
                axis: a,
                radius: rc,
            },
            gap.max(off_axis),
        )
    } else if rs < rc {
        (AnalyticContact::Disjoint, 0.0)
    } else {
        (AnalyticContact::Transverse, 0.0)
    }
}

fn torus_cylinder(
    torus: TorusSpec,
    cyl: CylSpec,
    tol: f64,
    ang_tol: f64,
) -> (AnalyticContact, f64) {
    let TorusSpec {
        center: tc,
        axis: ta,
        big_r,
        small_r,
    } = torus;
    let CylSpec {
        origin: co,
        axis: ca,
        radius: rc,
    } = cyl;
    let (Some(ta), Some(ca)) = (unit(ta), unit(ca)) else {
        return (AnalyticContact::Unsupported, 0.0);
    };
    if (dot(ta, ca).abs() - 1.0).abs() > ang_tol {
        return (AnalyticContact::Unsupported, 0.0);
    }
    let d = sub(tc, co);
    let off_axis = norm(sub(d, scale(ca, dot(d, ca))));
    if off_axis > tol {
        return (AnalyticContact::Unsupported, 0.0);
    }
    // Coaxial: the cylinder touches the outer equator at R + r and the
    // inner equator at R - r.
    let outer = (rc - (big_r + small_r)).abs();
    let inner = (rc - (big_r - small_r)).abs();
    if outer <= tol || inner <= tol {
        return (
            AnalyticContact::TangentCircle {
                center: tc,
                axis: ta,
                radius: rc,
            },
            outer.min(inner).max(off_axis),
        );
    }
    if rc > big_r + small_r || rc < big_r - small_r {
        (AnalyticContact::Disjoint, 0.0)
    } else {
        (AnalyticContact::Transverse, 0.0)
    }
}

#[cfg(test)]
mod tests {
    trait TestExpect<T> {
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
    use super::*;

    fn plane(o: [f64; 3], n: [f64; 3]) -> FaceCarrier {
        let (u, v) = super::super::result_table::plane_basis(n);
        FaceCarrier::Plane {
            origin: o,
            normal: n,
            u_axis: u,
            v_axis: v,
        }
    }
    fn cyl(o: [f64; 3], a: [f64; 3], r: f64) -> FaceCarrier {
        FaceCarrier::Cylinder {
            origin: o,
            axis: a,
            radius: r,
            outward_radial: true,
            net: None,
        }
    }
    fn sph(c: [f64; 3], r: f64) -> FaceCarrier {
        FaceCarrier::Sphere {
            center: c,
            radius: r,
            outward_radial: true,
            net: None,
        }
    }
    fn torus(c: [f64; 3], a: [f64; 3], big: f64, small: f64) -> FaceCarrier {
        FaceCarrier::Torus {
            center: c,
            axis: a,
            major_radius: big,
            minor_radius: small,
            outward_radial: true,
            net: None,
        }
    }
    const TOL: f64 = 1.0e-9;

    #[test]
    fn plane_cylinder_tangent_ruling_and_transverse() {
        let c = cyl([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 2.0);
        let p = plane([0.0, 0.0, 2.0], [0.0, 0.0, 1.0]);
        match analytic_contact(&p, &c, TOL) {
            AnalyticContact::TangentLine { point, direction } => {
                assert!((point[2] - 2.0).abs() < 1e-12 && point[1].abs() < 1e-12);
                assert!((direction[0].abs() - 1.0).abs() < 1e-12);
            }
            other => panic!("{other:?}"),
        }
        let p = plane([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]);
        assert_eq!(analytic_contact(&p, &c, TOL), AnalyticContact::Transverse);
        let p = plane([0.0, 0.0, 3.0], [0.0, 0.0, 1.0]);
        assert_eq!(analytic_contact(&p, &c, TOL), AnalyticContact::Disjoint);
        // Axis not parallel to the plane: always a transverse ellipse/line pair.
        let p = plane([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert_eq!(analytic_contact(&p, &c, TOL), AnalyticContact::Transverse);
    }

    #[test]
    fn plane_sphere_point_contact() {
        let s = sph([1.0, 2.0, 3.0], 1.5);
        let p = plane([0.0, 0.0, 4.5], [0.0, 0.0, 1.0]);
        assert_eq!(
            analytic_contact(&s, &p, TOL),
            AnalyticContact::TangentPoint([1.0, 2.0, 4.5])
        );
        let p = plane([0.0, 0.0, 4.0], [0.0, 0.0, 1.0]);
        assert_eq!(analytic_contact(&s, &p, TOL), AnalyticContact::Transverse);
    }

    #[test]
    fn parallel_cylinders_external_internal_coincident() {
        let a = cyl([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0);
        let b = cyl([3.0, 0.0, 5.0], [0.0, 0.0, -1.0], 2.0);
        match analytic_contact(&a, &b, TOL) {
            AnalyticContact::TangentLine { point, .. } => {
                assert!((point[0] - 1.0).abs() < 1e-12 && point[1].abs() < 1e-12)
            }
            other => panic!("{other:?}"),
        }
        let b = cyl([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0);
        match analytic_contact(&a, &b, TOL) {
            AnalyticContact::TangentLine { point, .. } => {
                // Internal: the small cylinder touches the big one at x = -1.
                assert!((point[0] + 1.0).abs() < 1e-12, "{point:?}");
            }
            other => panic!("{other:?}"),
        }
        let b = cyl([0.0, 0.0, 7.0], [0.0, 0.0, 1.0], 1.0);
        assert_eq!(analytic_contact(&a, &b, TOL), AnalyticContact::Coincident);
        // Same axis, different radius: concentric, disjoint.
        let b = cyl([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.5);
        assert_eq!(analytic_contact(&a, &b, TOL), AnalyticContact::Disjoint);
    }

    #[test]
    fn spheres_external_internal_coincident() {
        let a = sph([0.0, 0.0, 0.0], 1.0);
        let b = sph([0.0, 3.0, 0.0], 2.0);
        assert_eq!(
            analytic_contact(&a, &b, TOL),
            AnalyticContact::TangentPoint([0.0, 1.0, 0.0])
        );
        let b = sph([0.0, 1.0, 0.0], 2.0);
        assert_eq!(
            analytic_contact(&a, &b, TOL),
            AnalyticContact::TangentPoint([0.0, -1.0, 0.0])
        );
        assert_eq!(analytic_contact(&a, &a, TOL), AnalyticContact::Coincident);
    }

    #[test]
    fn equal_radius_crossing_cylinders_are_two_ellipses() {
        let r = 1.25;
        let a = cyl([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], r);
        let b = cyl([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], r);
        let AnalyticContact::CrossingEllipses {
            center,
            plane_normals,
            tangent_points,
        } = analytic_contact(&a, &b, TOL)
        else {
            panic!("expected crossing ellipses");
        };
        assert!(norm(center) < 1e-12);
        // Every point of both bisector-plane ellipses lies on both cylinders.
        for pn in plane_normals {
            let (u, v) = super::super::result_table::plane_basis(pn);
            for k in 0..64 {
                let t = std::f64::consts::TAU * k as f64 / 64.0;
                // Solve |x|^2 - x_x^2 = r^2 on the plane: param by radius
                // along each in-plane direction.
                let dir = add(scale(u, t.cos()), scale(v, t.sin()));
                let perp_a = 1.0 - dir[0] * dir[0];
                let s = r / perp_a.sqrt();
                let p = scale(dir, s);
                let on_b = (p[0] * p[0] + p[2] * p[2]).sqrt();
                assert!((on_b - r).abs() < 1e-9, "point off second cylinder");
            }
        }
        for tp in tangent_points {
            assert!((tp[2].abs() - r).abs() < 1e-12);
        }
        // Unequal radii: a transverse quartic, not the degenerate pair.
        let b = cyl([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0);
        assert_eq!(analytic_contact(&a, &b, TOL), AnalyticContact::Transverse);
        // Skew axes: not the degenerate pair either.
        let b = cyl([0.0, 0.0, 0.5], [0.0, 1.0, 0.0], r);
        assert_eq!(analytic_contact(&a, &b, TOL), AnalyticContact::Transverse);
    }

    #[test]
    fn torus_contacts_with_plane_and_coaxial_cylinder() {
        let t = torus([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], 3.0, 0.5);
        let p = plane([0.0, 0.0, 1.5], [0.0, 0.0, 1.0]);
        assert_eq!(
            analytic_contact(&p, &t, TOL),
            AnalyticContact::TangentCircle {
                center: [0.0, 0.0, 1.5],
                axis: [0.0, 0.0, 1.0],
                radius: 3.0
            }
        );
        let c = cyl([0.0, 0.0, -4.0], [0.0, 0.0, 1.0], 2.5);
        assert!(matches!(
            analytic_contact(&t, &c, TOL),
            AnalyticContact::TangentCircle { radius, .. } if (radius - 2.5).abs() < 1e-12
        ));
        let c = cyl([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 3.0);
        assert_eq!(analytic_contact(&t, &c, TOL), AnalyticContact::Transverse);
    }

    #[test]
    fn coaxial_sphere_cylinder_circle() {
        let s = sph([0.0, 0.0, 2.0], 1.0);
        let c = cyl([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0);
        assert!(matches!(
            analytic_contact(&c, &s, TOL),
            AnalyticContact::TangentCircle { center, .. } if (center[2] - 2.0).abs() < 1e-12
        ));
    }

    #[test]
    fn plane_through_apex_touches_cone_along_a_ruling() {
        let alpha: f64 = 0.4;
        let cone = FaceCarrier::Cone {
            apex: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            half_angle: alpha,
            outward_radial: true,
            net: None,
        };
        // Plane through the apex with normal at angle pi/2 - alpha to the axis.
        let n = [alpha.cos(), 0.0, -alpha.sin()];
        let AnalyticContact::TangentLine { direction, .. } =
            analytic_contact(&plane([0.0; 3], n), &cone, TOL)
        else {
            panic!("expected a tangent ruling");
        };
        // The ruling lies on the cone: angle alpha to the axis, in the plane.
        assert!((direction[2].abs() - alpha.cos()).abs() < 1e-12);
        assert!(dot(direction, n).abs() < 1e-12);
    }

    #[test]
    fn witness_transport_and_restriction() {
        let w = ContactWitness {
            faces: (FaceId(1), FaceId(2)),
            restriction: ContactRestriction::Curve {
                points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
                closed: true,
            },
            relation: TangentRelation::Tangent,
            sidedness: Sidedness::Touching,
            incidence_grade: P2Grade::FloatDecided,
            relation_grade: P2Grade::FloatDecided,
            residual: 1.0e-10,
            provenance: WitnessProvenance::BlendSpring,
        };
        let a = [[0.0, -2.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, 2.0]];
        let t = w.transported(a, [1.0, 1.0, 1.0]).must("invertible");
        let ContactRestriction::Curve { points, closed } = &t.restriction else {
            panic!()
        };
        assert!(*closed);
        assert_eq!(points[2], [1.0, 5.0, 1.0]);
        assert_eq!(t.sidedness, Sidedness::Touching);
        assert!(t.residual <= 1.0e-10 * 12.0f64.sqrt() + 1e-24);
        assert!(w.transported([[1.0, 0.0, 0.0]; 3], [0.0; 3]).is_none());
        let r = w.restricted(1..3).must("restricts");
        let ContactRestriction::Curve { points, closed } = &r.restriction else {
            panic!()
        };
        assert_eq!(points.len(), 2);
        assert!(!*closed);
        assert!(w.restricted(2..3).is_none());
    }
}
