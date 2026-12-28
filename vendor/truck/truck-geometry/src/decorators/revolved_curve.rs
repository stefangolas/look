use super::*;
use std::f64::consts::PI;
use truck_base::evidence::{
    Budget, Certificate, Certified, Margin, Method, Modulus, Outcome, PropMap,
};

impl Revolution {
    fn new(origin: Point3, axis: Vector3) -> Self {
        Self {
            origin,
            axis: axis.normalize(),
        }
    }
    #[inline(always)]
    fn rotation_matrix(self, v: f64) -> Matrix3 {
        Matrix3::from_axis_angle(self.axis, Rad(v))
    }
    #[inline(always)]
    fn invert(&mut self) {
        self.axis *= -1.0;
    }
    #[inline(always)]
    fn inverse(mut self) -> Self {
        self.axis *= -1.0;
        self
    }
    #[inline(always)]
    fn contains(self, p: Point3) -> bool {
        let d = (p - self.origin).magnitude();
        let scale = if d.is_finite() && d > 0.0 {
            d.max(1.0)
        } else {
            1.0
        };
        let Ok(ctx) = ToleranceCtx::new(scale, TOLERANCE, TOLERANCE, TOLERANCE) else {
            return false;
        };
        ctx.value
            .is_small_len((p - self.origin).cross(self.axis).magnitude()) // BG-TOL-001: model
    }
    #[inline(always)]
    fn proj_point(&self, p: Point3) -> Point2 {
        let r = p - self.origin;
        let z = r.dot(self.axis);
        let h = r - z * self.axis;
        Point2::new(z, h.magnitude())
    }
    #[inline(always)]
    fn proj_vector(&self, p: Point3, v: Vector3) -> Vector2 {
        let r = self.proj_point(p).y;
        let vz = v.dot(self.axis);
        let vxy = v - vz * self.axis;
        let vq = (p - self.origin).dot(vxy) / r;
        Vector2::new(vz, vq)
    }
    #[inline(always)]
    fn proj_vector2(&self, p: Point3, v: Vector3, v2: Vector3) -> Vector2 {
        let r = self.proj_point(p).y;
        let v2z = v2.dot(self.axis);
        let v2xy = v2 - v2z * self.axis;
        let vz = v.dot(self.axis);
        let vxy = v - vz * self.axis;
        let a = (vxy.dot(vxy) + (p - self.origin).dot(v2xy)) / r;
        let b = f64::powi((p - self.origin).dot(vxy), 2) / (r * r * r);
        Vector2::new(v2z, a - b)
    }
    #[inline(always)]
    fn proj_angle(&self, p: Point3, q: Point3) -> f64 {
        let (p, q) = (p - self.origin, q - self.origin);
        let hp = (p - p.dot(self.axis) * self.axis).normalize();
        let hq = (q - q.dot(self.axis) * self.axis).normalize();
        // The signed angle from `hp` to `hq` about the axis, in (−π, π].
        //
        // The old `acos` + cross-product-sign test flipped between ~0 and 2π
        // on the sign noise of a near-zero cross product: a point on the
        // profile plane (v ≈ 0, the plane where `hp` and `hq` coincide) came
        // back as ~0 or ~2π depending on rounding, so consecutive inverse
        // lookups landed on opposite branches of the periodic parameter and
        // flipped boundary orientation (BG-CE-006-r2). `atan2` measures the
        // same angle continuously; a point near the profile plane returns ~0
        // rather than ~2π. The result is negative for points ahead of the
        // profile plane, which is a legitimate representative of a periodic
        // parameter: `subs` is periodic, and `search_parameter` promises an
        // inverse, not a branch.
        f64::atan2(
            hp.cross(hq).dot(self.axis),
            f64::clamp(hp.dot(hq), -1.0, 1.0),
        )
    }
}

impl<C: ParametricCurve3D> ParametricSurface for RevolutedCurve<C> {
    type Point = Point3;
    type Vector = Vector3;
    #[inline(always)]
    fn der_mn(&self, m: usize, n: usize, u: f64, v: f64) -> Vector3 {
        let center = match (m, n) {
            (0, 0) => self.origin().to_vec(),
            _ => Vector3::zero(),
        };
        let u_part = match m {
            0 => self.curve.subs(u) - self.origin(),
            _ => self.curve.der_n(m, u),
        };
        let v_part = from_axis_angle_derivation(n, self.axis(), Rad(v));
        v_part * u_part + center
    }
    #[inline(always)]
    fn subs(&self, u: f64, v: f64) -> Point3 {
        let mat = self.revolution.rotation_matrix(v);
        let (p, o) = (self.curve.subs(u), self.origin());
        o + mat * (p - o)
    }
    #[inline(always)]
    fn uder(&self, u: f64, v: f64) -> Vector3 {
        self.revolution.rotation_matrix(v) * self.curve.der(u)
    }
    #[inline(always)]
    fn vder(&self, u: f64, v: f64) -> Vector3 {
        let u_part = self.curve.subs(u) - self.origin();
        let v_part = from_axis_angle_derivation(1, self.axis(), Rad(v));
        v_part * u_part
    }
    #[inline(always)]
    fn uuder(&self, u: f64, v: f64) -> Vector3 {
        self.revolution.rotation_matrix(v) * self.curve.der2(u)
    }
    #[inline(always)]
    fn vvder(&self, u: f64, v: f64) -> Vector3 {
        let u_part = self.curve.subs(u) - self.origin();
        let v_part = from_axis_angle_derivation(2, self.axis(), Rad(v));
        v_part * u_part
    }
    #[inline(always)]
    fn uvder(&self, u: f64, v: f64) -> Vector3 {
        let u_part = self.curve.der(u);
        let v_part = from_axis_angle_derivation(1, self.axis(), Rad(v));
        v_part * u_part
    }
    #[inline(always)]
    fn parameter_range(&self) -> (ParameterRange, ParameterRange) {
        let u_range = if let Some((t0, t1)) = self.curve.try_range_tuple() {
            let p0 = self.curve.subs(t0) - self.origin();
            let p1 = self.curve.subs(t1) - self.origin();
            let axis = self.axis();
            let r0 = p0 - p0.dot(axis) * axis;
            let r1 = p1 - p1.dot(axis) * axis;
            let rd = r1 - r0;
            let rd2 = rd.magnitude2();
            if rd2 > 1.0e-12 {
                let t_apex = t0 - r0.dot(rd) / rd2;
                let u_min = f64::min(t0, t_apex);
                let u_max = f64::max(t1, t0 + 10.0 * (t1 - t0).abs().max(1.0));
                (Bound::Included(u_min), Bound::Included(u_max))
            } else {
                self.curve.parameter_range()
            }
        } else {
            self.curve.parameter_range()
        };
        (u_range, (Bound::Included(0.0), Bound::Excluded(2.0 * PI)))
    }
    #[inline(always)]
    fn u_period(&self) -> Option<f64> {
        self.curve.period()
    }
    #[inline(always)]
    fn v_period(&self) -> Option<f64> {
        Some(2.0 * PI)
    }
}

impl<C: ParametricCurve3D + BoundedCurve> ParametricSurface3D for RevolutedCurve<C> {
    #[inline(always)]
    fn normal(&self, u: f64, v: f64) -> Vector3 {
        let (u0, u1) = self.curve.range_tuple();
        let on_axis_at = |pt: Point3| {
            let lever = (pt - self.origin()).magnitude();
            let scale = if lever.is_finite() && lever > 0.0 {
                lever.max(1.0)
            } else {
                1.0
            };
            let radius = self.axis().cross(pt - self.origin());
            let Ok(ctx) = ToleranceCtx::new(scale, TOLERANCE, TOLERANCE, TOLERANCE) else {
                return false;
            };
            ctx.value.is_small_len(radius.magnitude()) // BG-TOL-001: model
        };
        let (uder, vder) = if (u - u0).abs() <= TOLERANCE {
            // BG-TOL-001: param
            let pt = self.curve.subs(u);
            if on_axis_at(pt) {
                let uder = self.curve.der(u);
                (uder, self.axis().cross(uder))
            } else {
                (self.uder(u, v), self.vder(u, v))
            }
        } else if (u - u1).abs() <= TOLERANCE {
            // BG-TOL-001: param
            let pt = self.curve.subs(u);
            if on_axis_at(pt) {
                let uder = self.curve.der(u);
                (uder, uder.cross(self.axis()))
            } else {
                (self.uder(u, v), self.vder(u, v))
            }
        } else {
            (self.uder(u, v), self.vder(u, v))
        };
        uder.cross(vder).normalize()
    }
}

impl<C: ParametricCurve3D + BoundedCurve> BoundedSurface for RevolutedCurve<C> {}

impl<C: Clone> Invertible for RevolutedCurve<C> {
    #[inline(always)]
    fn invert(&mut self) {
        self.revolution.invert()
    }
    #[inline(always)]
    fn inverse(&self) -> Self {
        RevolutedCurve {
            curve: self.curve.clone(),
            revolution: self.revolution.inverse(),
        }
    }
}

#[derive(Clone, Debug)]
struct ProjectedCurve<C> {
    curve: C,
    revolution: Revolution,
}

impl<C: ParametricCurve3D> ParametricCurve for ProjectedCurve<C> {
    type Point = Point2;
    type Vector = Vector2;
    #[inline(always)]
    fn der_n(&self, n: usize, t: f64) -> Self::Vector {
        match n {
            0 => self.subs(t).to_vec(),
            1 => self.der(t),
            2 => self.der2(t),
            _ => unimplemented!(),
        }
    }
    #[inline(always)]
    fn subs(&self, t: f64) -> Self::Point {
        self.revolution.proj_point(self.curve.subs(t))
    }
    #[inline(always)]
    fn der(&self, t: f64) -> Self::Vector {
        self.revolution
            .proj_vector(self.curve.subs(t), self.curve.der(t))
    }
    #[inline(always)]
    fn der2(&self, t: f64) -> Self::Vector {
        self.revolution
            .proj_vector2(self.curve.subs(t), self.curve.der(t), self.curve.der2(t))
    }
    #[inline(always)]
    fn parameter_range(&self) -> ParameterRange {
        self.curve.parameter_range()
    }
    #[inline(always)]
    fn period(&self) -> Option<f64> {
        self.curve.period()
    }
}

impl<C: ParametricCurve3D + BoundedCurve> BoundedCurve for ProjectedCurve<C> {}

impl<C: ParametricCurve3D + BoundedCurve> SearchParameter<D1> for ProjectedCurve<C> {
    type Point = Point2;
    fn search_parameter<H: Into<SPHint1D>>(
        &self,
        point: Self::Point,
        hint: H,
        trials: usize,
    ) -> Option<f64> {
        let hint = hint.into();
        let search_hint = match hint {
            SPHint1D::Parameter(t) => t,
            SPHint1D::Range(x, y) => {
                algo::curve::presearch(self, point, (x, y), PRESEARCH_DIVISION)
            }
            SPHint1D::None => {
                let (t0, t1) = self.range_tuple();
                let span = (t1 - t0).abs().max(1.0);
                algo::curve::presearch(
                    self,
                    point,
                    (t0 - 10.0 * span, t1 + 10.0 * span),
                    PRESEARCH_DIVISION,
                )
            }
        };
        algo::curve::search_parameter(self, point, search_hint, trials)
            .map(|t| normalize_branch(t, self.curve.period(), self.range_tuple().0, hint))
    }
}

impl<C: ParametricCurve3D + BoundedCurve> SearchNearestParameter<D1> for ProjectedCurve<C> {
    type Point = Point2;
    fn search_nearest_parameter<H: Into<SPHint1D>>(
        &self,
        point: Self::Point,
        hint: H,
        trials: usize,
    ) -> Option<f64> {
        let hint = hint.into();
        let search_hint = match hint {
            SPHint1D::Parameter(t) => t,
            SPHint1D::Range(x, y) => {
                algo::curve::presearch(self, point, (x, y), PRESEARCH_DIVISION)
            }
            SPHint1D::None => {
                let (t0, t1) = self.range_tuple();
                let span = (t1 - t0).abs().max(1.0);
                algo::curve::presearch(
                    self,
                    point,
                    (t0 - 10.0 * span, t1 + 10.0 * span),
                    PRESEARCH_DIVISION,
                )
            }
        };
        algo::curve::search_nearest_parameter(self, point, search_hint, trials)
            .map(|t| normalize_branch(t, self.curve.period(), self.range_tuple().0, hint))
    }
}

impl<C> RevolutedCurve<C> {
    /// Creates a surface by revoluting a curve.
    #[inline(always)]
    pub fn by_revolution(curve: C, origin: Point3, axis: Vector3) -> Self {
        RevolutedCurve {
            curve,
            revolution: Revolution::new(origin, axis),
        }
    }
    /// Returns the curve before revoluted.
    #[inline(always)]
    pub const fn entity_curve(&self) -> &C {
        &self.curve
    }
    /// Into the curve before revoluted.
    #[inline(always)]
    pub fn into_entity_curve(self) -> C {
        self.curve
    }
    /// Returns origin of revolution
    #[inline(always)]
    pub const fn origin(&self) -> Point3 {
        self.revolution.origin
    }
    /// Returns axis of revolution
    #[inline(always)]
    pub const fn axis(&self) -> Vector3 {
        self.revolution.axis
    }
}

impl<C: ParametricCurve3D + BoundedCurve> RevolutedCurve<C> {
    /// Returns true if the front point of the curve is on the axis of rotation.
    /// # Examples
    /// ```
    /// use truck_geometry::prelude::*;
    /// let line = BSplineCurve::new(
    ///     KnotVec::bezier_knot(1),
    ///     vec![Point3::new(0.0, 0.0, 0.0), Point3::new(0.0, 0.0, 1.0)],
    /// );
    /// let surface0 = RevolutedCurve::by_revolution(line.clone(), Point3::origin(), Vector3::unit_y());
    /// assert!(surface0.is_front_fixed());
    /// let surface1 = RevolutedCurve::by_revolution(line, Point3::new(1.0, 0.0, 0.0), Vector3::unit_y());
    /// assert!(!surface1.is_front_fixed());
    /// ```
    #[inline(always)]
    pub fn is_front_fixed(&self) -> bool {
        self.revolution.contains(self.curve.front())
    }
    /// Returns true if the back point of the curve is on the axis of rotation.
    /// # Examples
    /// ```
    /// use truck_geometry::prelude::*;
    /// let line = BSplineCurve::new(
    ///     KnotVec::bezier_knot(1),
    ///     vec![Point3::new(0.0, 0.0, 1.0), Point3::new(0.0, 0.0, 0.0)],
    /// );
    /// let surface0 = RevolutedCurve::by_revolution(line.clone(), Point3::origin(), Vector3::unit_y());
    /// assert!(surface0.is_back_fixed());
    /// let surface1 = RevolutedCurve::by_revolution(line, Point3::new(1.0, 0.0, 0.0), Vector3::unit_y());
    /// assert!(!surface1.is_back_fixed());
    /// ```
    #[inline(always)]
    pub fn is_back_fixed(&self) -> bool {
        self.revolution.contains(self.curve.back())
    }
}

fn revolved_tolerance_ctx<C: ParametricCurve3D + BoundedCurve>(
    rev: &RevolutedCurve<C>,
    points: &[Point3],
) -> Option<ToleranceCtx> {
    let mut scale = 1.0_f64;
    for p in [rev.curve.front(), rev.curve.back()]
        .iter()
        .chain(points.iter())
    {
        let d = (*p - rev.origin()).magnitude();
        if d.is_finite() && d > scale {
            scale = d;
        }
    }
    ToleranceCtx::new(scale, TOLERANCE, TOLERANCE, TOLERANCE)
        .ok()
        .map(|cert| cert.value)
}

impl<C: ParametricCurve3D + BoundedCurve> SearchParameter<D2> for RevolutedCurve<C> {
    type Point = Point3;
    fn search_parameter<H: Into<SPHint2D>>(
        &self,
        point: Point3,
        hint: H,
        trials: usize,
    ) -> Option<(f64, f64)> {
        let ctx = revolved_tolerance_ctx(self, &[point])?;
        let (t0, t1) = self.curve.range_tuple();
        if self.is_front_fixed() && ctx.near_pt(self.curve.front(), point) {
            // BG-TOL-001: model
            match hint.into() {
                SPHint2D::Parameter(_, y) => Some((t0, y)),
                SPHint2D::Range((_, y), _) => Some((t0, y)),
                SPHint2D::None => Some((t0, 0.0)),
            }
        } else if self.is_back_fixed() && ctx.near_pt(self.curve.back(), point) {
            // BG-TOL-001: model
            match hint.into() {
                SPHint2D::Parameter(_, y) => Some((t1, y)),
                SPHint2D::Range(_, (_, y)) => Some((t1, y)),
                SPHint2D::None => Some((t1, 2.0 * PI)),
            }
        } else {
            let proj_curve = ProjectedCurve {
                curve: &self.curve,
                revolution: self.revolution,
            };
            let p = self.revolution.proj_point(point);
            let hint2d = hint.into();
            let hint0 = match hint2d {
                SPHint2D::Parameter(x, _) => SPHint1D::Parameter(x),
                SPHint2D::Range((x0, _), (x1, _)) => SPHint1D::Range(x0, x1),
                SPHint2D::None => SPHint1D::None,
            };
            let hint_v = match hint2d {
                SPHint2D::Parameter(_, y) => Some(y),
                SPHint2D::Range((_, y0), _) => Some(y0),
                SPHint2D::None => None,
            };
            let t = proj_curve.search_parameter(p, hint0, trials)?;
            let t = normalize_branch(t, self.curve.period(), t0, hint0);
            let p_eval = self.curve.subs(t);
            let p_rad = p_eval - self.origin();
            let r_vec = p_rad - p_rad.dot(self.axis()) * self.axis();
            let q_rad = point - self.origin();
            let q_vec = q_rad - q_rad.dot(self.axis()) * self.axis();

            let ang = if r_vec.magnitude2() < 1.0e-12 || q_vec.magnitude2() < 1.0e-12 {
                hint_v.unwrap_or(0.0)
            } else {
                self.revolution.proj_angle(p_eval, point)
            };

            match self.subs(t, ang).distance(point) <= 1.0e-5 {
                true => Some((t, ang)),
                false => None,
            }
        }
    }
}

impl<C: ParametricCurve3D + BoundedCurve> SearchNearestParameter<D2> for RevolutedCurve<C> {
    type Point = Point3;
    fn search_nearest_parameter<H: Into<SPHint2D>>(
        &self,
        point: Point3,
        hint: H,
        trials: usize,
    ) -> Option<(f64, f64)> {
        let ctx = revolved_tolerance_ctx(self, &[point])?;
        let (t0, t1) = self.curve.range_tuple();
        let on_axis = move |o: Point3, normal: Vector3| {
            let op = point - o;
            ctx.is_small_len(op.cross(self.revolution.axis).magnitude()) // BG-TOL-001: model
                && op.dot(normal) >= 0.0
        };
        if self.is_front_fixed() && on_axis(self.curve.front(), self.normal(t0, 0.0)) {
            match hint.into() {
                SPHint2D::Parameter(_, y) => Some((t0, y)),
                SPHint2D::Range((_, y), _) => Some((t0, y)),
                SPHint2D::None => Some((t0, 0.0)),
            }
        } else if self.is_back_fixed() && on_axis(self.curve.back(), self.normal(t1, 0.0)) {
            match hint.into() {
                SPHint2D::Parameter(_, y) => Some((t1, y)),
                SPHint2D::Range(_, (_, y)) => Some((t1, y)),
                SPHint2D::None => Some((t1, 2.0 * PI)),
            }
        } else {
            let proj_curve = ProjectedCurve {
                curve: &self.curve,
                revolution: self.revolution,
            };
            let p = self.revolution.proj_point(point);
            let hint0 = match hint.into() {
                SPHint2D::Parameter(x, _) => SPHint1D::Parameter(x),
                SPHint2D::Range((x0, _), (x1, _)) => SPHint1D::Range(x0, x1),
                SPHint2D::None => SPHint1D::None,
            };
            let t = proj_curve.search_nearest_parameter(p, hint0, trials)?;
            let t = normalize_branch(t, self.curve.period(), t0, hint0);
            let p = self.curve.subs(t);
            Some((t, self.revolution.proj_angle(p, point)))
        }
    }
}

fn sub_include<C0, C1>(
    surface: &RevolutedCurve<C0>,
    curve: &C1,
    knots: &[f64],
    degree: usize,
) -> bool
where
    C0: ParametricCurve3D + BoundedCurve,
    C1: ParametricCurve3D + BoundedCurve,
{
    let first = curve.subs(knots[0]);
    let mut hint = match surface.search_parameter(first, None, INCLUDE_CURVE_TRIALS) {
        Some(hint) => hint,
        None => return false,
    };
    knots
        .windows(2)
        .flat_map(move |knot| {
            (1..=degree).map(move |i| {
                let s = i as f64 / degree as f64;
                knot[0] * (1.0 - s) + knot[1] * s
            })
        })
        .all(move |t| {
            let pt = ParametricCurve::subs(curve, t);
            surface
                .search_parameter(pt, Some(hint), INCLUDE_CURVE_TRIALS)
                .or_else(|| surface.search_parameter(pt, None, INCLUDE_CURVE_TRIALS))
                .map(|res| hint = res)
                .is_some()
        })
}

impl IncludeCurve<BSplineCurve<Point3>> for RevolutedCurve<&BSplineCurve<Point3>> {
    fn include(&self, curve: &BSplineCurve<Point3>) -> Outcome<bool> {
        let knots = curve.knot_vec().to_single_multi().0;
        let degree = usize::max(2, usize::max(curve.degree(), self.curve.degree()));
        Ok(Certified::new(
            sub_include(self, curve, &knots, degree),
            Certificate {
                props: PropMap::new(),
                method: Method::Float,
                budget_left: Budget::new(0, 0, 0),
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ))
    }
}

impl IncludeCurve<BSplineCurve<Point3>> for RevolutedCurve<BSplineCurve<Point3>> {
    fn include(&self, curve: &BSplineCurve<Point3>) -> Outcome<bool> {
        let knots = curve.knot_vec().to_single_multi().0;
        let degree = usize::max(2, usize::max(curve.degree(), self.curve.degree()));
        Ok(Certified::new(
            sub_include(self, curve, &knots, degree),
            Certificate {
                props: PropMap::new(),
                method: Method::Float,
                budget_left: Budget::new(0, 0, 0),
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ))
    }
}

impl IncludeCurve<BSplineCurve<Point3>> for RevolutedCurve<&NurbsCurve<Vector4>> {
    fn include(&self, curve: &BSplineCurve<Point3>) -> Outcome<bool> {
        let knots = curve.knot_vec().to_single_multi().0;
        let degree = curve.degree() + usize::max(2, self.curve.degree());
        Ok(Certified::new(
            sub_include(self, curve, &knots, degree),
            Certificate {
                props: PropMap::new(),
                method: Method::Float,
                budget_left: Budget::new(0, 0, 0),
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ))
    }
}

impl IncludeCurve<BSplineCurve<Point3>> for RevolutedCurve<NurbsCurve<Vector4>> {
    fn include(&self, curve: &BSplineCurve<Point3>) -> Outcome<bool> {
        let knots = curve.knot_vec().to_single_multi().0;
        let degree = curve.degree() + usize::max(2, self.curve.degree());
        Ok(Certified::new(
            sub_include(self, curve, &knots, degree),
            Certificate {
                props: PropMap::new(),
                method: Method::Float,
                budget_left: Budget::new(0, 0, 0),
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ))
    }
}

impl IncludeCurve<NurbsCurve<Vector4>> for RevolutedCurve<&BSplineCurve<Point3>> {
    fn include(&self, curve: &NurbsCurve<Vector4>) -> Outcome<bool> {
        let knots = curve.knot_vec().to_single_multi().0;
        let degree = curve.degree() + usize::max(2, self.curve.degree());
        Ok(Certified::new(
            sub_include(self, curve, &knots, degree),
            Certificate {
                props: PropMap::new(),
                method: Method::Float,
                budget_left: Budget::new(0, 0, 0),
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ))
    }
}

impl IncludeCurve<NurbsCurve<Vector4>> for RevolutedCurve<BSplineCurve<Point3>> {
    fn include(&self, curve: &NurbsCurve<Vector4>) -> Outcome<bool> {
        let knots = curve.knot_vec().to_single_multi().0;
        let degree = curve.degree() + usize::max(2, self.curve.degree());
        Ok(Certified::new(
            sub_include(self, curve, &knots, degree),
            Certificate {
                props: PropMap::new(),
                method: Method::Float,
                budget_left: Budget::new(0, 0, 0),
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ))
    }
}

impl IncludeCurve<NurbsCurve<Vector4>> for RevolutedCurve<&NurbsCurve<Vector4>> {
    fn include(&self, curve: &NurbsCurve<Vector4>) -> Outcome<bool> {
        let knots = curve.knot_vec().to_single_multi().0;
        let degree = curve.degree() + usize::max(2, self.curve.degree());
        Ok(Certified::new(
            sub_include(self, curve, &knots, degree),
            Certificate {
                props: PropMap::new(),
                method: Method::Float,
                budget_left: Budget::new(0, 0, 0),
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ))
    }
}

impl IncludeCurve<NurbsCurve<Vector4>> for RevolutedCurve<NurbsCurve<Vector4>> {
    fn include(&self, curve: &NurbsCurve<Vector4>) -> Outcome<bool> {
        let knots = curve.knot_vec().to_single_multi().0;
        let degree = curve.degree() + usize::max(2, self.curve.degree());
        Ok(Certified::new(
            sub_include(self, curve, &knots, degree),
            Certificate {
                props: PropMap::new(),
                method: Method::Float,
                budget_left: Budget::new(0, 0, 0),
                margin: Margin::UNBOUNDED,
                modulus: Modulus::Unbounded,
            },
        ))
    }
}

/// Ceiling on the samples taken around one revolution.
///
/// See the use site: the count is derived from a radius and a parameter span
/// that both arrive from imported geometry, and neither is bounded.
const MAX_CIRCLE_DIVISION: usize = 1 << 12;

/// A checked sample count (RES-001).
///
/// `NUM-SUBDIVISION-GROWTH-001`: any count derived from imported (untrusted)
/// geometry and used as an allocation size must be bounded and total. The
/// constructor is the boundary where an untrusted request is checked: a
/// non-finite or negative count is refused, never floored into an allocation
/// size. The value is the number of periodic-axis cells the revolved sampling
/// uses (`1 + floor(requested)`, the ceiling-less answer the tolerance asks
/// for before `MAX_CIRCLE_DIVISION` is applied).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleCount(usize);

/// Why a [`SampleCount`] request was refused (RES-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleCountError {
    /// The requested count is `NaN` or infinite: no allocation can honor it.
    NonFinite,
    /// The requested count is negative: a cell count cannot be.
    Negative,
}

impl SampleCount {
    /// The checked constructor (RES-001): refuses a non-finite or negative
    /// request and floors a positive finite one to whole cells.
    ///
    /// The constructor never clamps: whether the request fit
    /// `MAX_CIRCLE_DIVISION` is a separate, observable decision
    /// ([`SampleDivision`]) so a capped request is not ordinary success
    /// (RES-003).
    fn try_new(requested: f64) -> std::result::Result<SampleCount, SampleCountError> {
        if !requested.is_finite() {
            return Err(SampleCountError::NonFinite);
        }
        if requested < 0.0 {
            return Err(SampleCountError::Negative);
        }
        Ok(SampleCount(1 + requested.floor().max(0.0) as usize))
    }

    /// The number of cells.
    pub fn cells(self) -> usize {
        self.0
    }
}

/// The observable outcome of one periodic-axis sample request.
///
/// RES-003 (`NUM-SUBDIVISION-GROWTH-001`): a request that hit the cap must be
/// reported as `ResourceCapped { requested, used, achieved_error }` and must
/// not claim the tolerance it was asked for. The `ParameterDivision2D` trait
/// cannot carry the report (its signature returns plain vectors), so the
/// decision is exposed here and the trait method is a thin wrapper over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SampleDivision {
    /// The request fit inside `MAX_CIRCLE_DIVISION`: `cells` reaches the
    /// requested tolerance.
    Within {
        /// The number of cells actually used.
        cells: usize,
    },
    /// The request hit the cap; see [`ResourceCapped`] (RES-003).
    Capped(ResourceCapped),
}

/// What a capped request could not deliver (RES-003).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResourceCapped {
    /// The cell count the tolerance asked for (the unbounded `1 + requested`),
    /// for the report; the request is never silently rounded down.
    pub requested: f64,
    /// The cell count actually used (the cap).
    pub used: usize,
    /// The chord error the returned division achieves at the revolved radius,
    /// so the caller can see how far the capped answer is from the tolerance it
    /// was asked for. A full revolution at the cap has a chord error of about
    /// `2.3e-7` of the radius.
    pub achieved_error: f64,
}

impl SampleDivision {
    /// The number of periodic-axis cells actually used.
    pub fn used_cells(self) -> usize {
        match self {
            Self::Within { cells } => cells,
            Self::Capped(capped) => capped.used,
        }
    }

    /// Whether the request hit the cap (RES-003).
    pub fn is_resource_capped(self) -> bool {
        matches!(self, Self::Capped(_))
    }

    /// The cap report, present exactly when the request was capped (RES-003).
    pub fn resource_capped(self) -> Option<ResourceCapped> {
        match self {
            Self::Capped(capped) => Some(capped),
            Self::Within { .. } => None,
        }
    }
}

impl<C> RevolutedCurve<C> {
    /// The checked sample-count constructor (RES-001): refuses a non-finite or
    /// negative `requested` cell count and floors a positive finite one.
    pub fn checked_sample_count(
        requested: f64,
    ) -> std::result::Result<SampleCount, SampleCountError> {
        SampleCount::try_new(requested)
    }
}

/// The periodic-axis cell decision for one revolved-surface request.
///
/// `max_radius` is the largest radius the generatrix reaches over `urange`;
/// the requested cell count is `(v1 - v0) / acos(1 - tol / max_radius)`, which
/// is unbounded and reaches this code with untrusted numbers.
///
/// - a zero radius makes `tol / max` infinite and `acos` NaN, and a radius
///   small against the tolerance puts the argument below `-1` and does the
///   same: the request is not finite, and a usable single-cell division is
///   returned (the landed fallback, locked by the existing regression tests);
/// - a finite request that fits the cap returns the exact ceiling-less count;
/// - a finite request that exceeds `MAX_CIRCLE_DIVISION` returns the cap with
///   the [`ResourceCapped`] report (RES-003), never silent ordinary success.
fn circle_cell_decision(max_radius: f64, (v0, v1): (f64, f64), tol: f64) -> SampleDivision {
    let acos = f64::acos(1.0 - tol / max_radius);
    let requested = (v1 - v0) / acos;
    match requested.is_finite() {
        false => SampleDivision::Within { cells: 1 },
        true => {
            let floored = requested.floor().max(0.0) as usize;
            if floored > MAX_CIRCLE_DIVISION {
                let used = 1 + MAX_CIRCLE_DIVISION;
                SampleDivision::Capped(ResourceCapped {
                    requested: 1.0 + requested,
                    used,
                    achieved_error: chord_error(max_radius, (v1 - v0) / used as f64),
                })
            } else {
                SampleDivision::Within { cells: 1 + floored }
            }
        }
    }
}

/// The chord error (sagitta) of one angular step of size `step` on a circle of
/// radius `radius`. Steps beyond a half turn are clamped: the sagitta of a
/// half turn is the diameter, the worst a chord on the circle can do.
fn chord_error(radius: f64, step: f64) -> f64 {
    let step = step.min(PI);
    radius * (1.0 - f64::cos(step / 2.0))
}

impl<C> RevolutedCurve<C>
where
    C: ParametricCurve3D + ParameterDivision1D<Point = Point3>,
{
    /// The periodic-axis sampling decision for one request, with the cap report
    /// observable (RES-003). The number of cells equals what
    /// [`ParameterDivision2D::parameter_division`] uses, so a caller can see a
    /// capped request without changing the produced division.
    pub fn sample_division(
        &self,
        (urange, vrange): ((f64, f64), (f64, f64)),
        tol: f64,
    ) -> SampleDivision {
        let max_radius = self.max_revolved_radius(urange, tol);
        circle_cell_decision(max_radius, vrange, tol)
    }

    /// The largest radius the generatrix reaches over `urange`.
    fn max_revolved_radius(&self, urange: (f64, f64), tol: f64) -> f64 {
        let curve_division = self.curve.parameter_division(urange, tol);
        curve_division
            .1
            .into_iter()
            .fold(0.0, |max2, pt| {
                let h = self.revolution.proj_point(pt).y;
                f64::max(max2, h)
            })
            .sqrt()
    }
}

impl<C> ParameterDivision2D for RevolutedCurve<C>
where
    C: ParametricCurve3D + ParameterDivision1D<Point = Point3>,
{
    fn parameter_division(
        &self,
        (urange, vrange): ((f64, f64), (f64, f64)),
        tol: f64,
    ) -> (Vec<f64>, Vec<f64>) {
        // Nothing bounded this, and it is reached with untrusted numbers.
        //
        // `acos` collapses toward zero as the revolved radius grows against the
        // tolerance, and `vrange` is the bounding box of a face's lifted
        // boundary, which a bad lift can make span many periods. Either alone
        // sends the sample count to something no machine can allocate; the
        // product is worse. Measured on ABC `00000730`: a request for
        // 6,638,692,106,004,871,184 bytes of `f64`, which aborts the process
        // and loses the whole model rather than one face.
        //
        // Degenerate inputs arrive here too. A zero radius makes `tol / max`
        // infinite and `acos` NaN; a radius small against the tolerance puts
        // the argument below -1 and does the same. Both are caught by asking
        // for a finite answer rather than by testing each case.
        //
        // This is the same trade `MAX_DIVISION_CELLS` makes in
        // `sub_parameter_division`: a face needing more samples than this is
        // pathological rather than detailed, and an approximate face beats an
        // aborted process. A full revolution at the cap has a chord error of
        // about 2.3e-7 of its radius, far finer than any tolerance that reaches
        // this code.
        //
        // The trait method cannot report a capped request (RES-003); the
        // decision and its report are exposed through [`RevolutedCurve::sample_division`].
        let curve_division = self.curve.parameter_division(urange, tol);
        let max_radius = curve_division
            .1
            .iter()
            .fold(0.0, |max2, pt| {
                let h = self.revolution.proj_point(*pt).y;
                f64::max(max2, h)
            })
            .sqrt();
        let div = circle_cell_decision(max_radius, vrange, tol).used_cells();
        let circle_division = (0..=div)
            .map(|j| vrange.0 + (vrange.1 - vrange.0) * j as f64 / div as f64)
            .collect();
        (curve_division.0, circle_division)
    }
}

fn normalize_branch(t: f64, period: Option<f64>, t0: f64, hint: SPHint1D) -> f64 {
    let Some(period) = period.filter(|p| *p > 0.0 && p.is_finite()) else {
        return t;
    };
    match hint {
        // No hint: fold the result into the profile's principal period.
        SPHint1D::None => t0 + (t - t0).rem_euclid(period),
        // A hint names the branch the caller is on: shift by whole periods to
        // the copy nearest it.
        SPHint1D::Parameter(hint) => t - ((t - hint) / period).round() * period,
        SPHint1D::Range(hint0, _) => t - ((t - hint0) / period).round() * period,
    }
}

fn from_axis_angle_derivation(n: usize, axis: Vector3, angle: Rad<f64>) -> Matrix3 {
    let (s, c) = Rad::sin_cos(angle);
    let (s, c) = match n % 4 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    };
    let _1subc = match n {
        0 => 1.0 - c,
        _ => -c,
    };

    #[rustfmt::skip]
    let m = Matrix3::new(
        _1subc * axis.x * axis.x + c,
        _1subc * axis.x * axis.y + s * axis.z,
        _1subc * axis.x * axis.z - s * axis.y,

        _1subc * axis.x * axis.y - s * axis.z,
        _1subc * axis.y * axis.y + c,
        _1subc * axis.y * axis.z + s * axis.x,

        _1subc * axis.x * axis.z + s * axis.y,
        _1subc * axis.y * axis.z - s * axis.x,
        _1subc * axis.z * axis.z + c,
    );
    m
}

#[cfg(test)]
mod parameter_division_bounds {
    use super::*;

    /// A unit line revolved about the z axis, offset by `radius`.
    fn revolved(radius: f64) -> RevolutedCurve<Line<Point3>> {
        RevolutedCurve::by_revolution(
            Line(Point3::new(radius, 0.0, 0.0), Point3::new(radius, 0.0, 1.0)),
            Point3::origin(),
            Vector3::unit_z(),
        )
    }

    /// Each of these aborted the process before the cap existed, so the
    /// assertion is almost beside the point — that the test returns at all is
    /// the regression.
    #[test]
    fn a_large_radius_cannot_demand_unbounded_samples() {
        // `tol / max` underflows toward zero, so `acos` does too.
        let (_, circle) =
            revolved(1.0e12).parameter_division(((0.0, 1.0), (0.0, 2.0 * PI)), 1.0e-4);
        assert!(circle.len() <= MAX_CIRCLE_DIVISION + 2, "{}", circle.len());
    }

    #[test]
    fn a_corrupt_parameter_span_cannot_demand_unbounded_samples() {
        // What a bad lift produces: a boundary bounding box spanning an absurd
        // number of periods.
        let (_, circle) = revolved(1.0).parameter_division(((0.0, 1.0), (0.0, 1.0e18)), 1.0e-3);
        assert!(circle.len() <= MAX_CIRCLE_DIVISION + 2, "{}", circle.len());
    }

    #[test]
    fn a_degenerate_radius_yields_a_usable_division() {
        // Radius zero drives `tol / max` to infinity and `acos` to NaN. The old
        // code cast that to 0 and then divided by it.
        let (_, circle) = revolved(0.0).parameter_division(((0.0, 1.0), (0.0, 2.0 * PI)), 1.0e-3);
        assert!(!circle.is_empty());
        assert!(
            circle.iter().all(|v| v.is_finite()),
            "a division must not contain NaN: {circle:?}"
        );
    }

    #[test]
    fn an_ordinary_face_is_unaffected() {
        // The cap must not perturb geometry that was always fine: a unit
        // cylinder at a millimetre tolerance needs far fewer than the ceiling.
        let (_, circle) = revolved(1.0).parameter_division(((0.0, 1.0), (0.0, 2.0 * PI)), 1.0e-3);
        assert!(circle.len() > 2, "too coarse: {}", circle.len());
        assert!(circle.len() < 200, "too fine: {}", circle.len());
        assert_eq!(circle.first(), Some(&0.0));
        assert_eq!(circle.last(), Some(&(2.0 * PI)));
    }
}

#[cfg(test)]
// BG-CE-006-r2: the projection search on a periodic profile must return
// branch-consistent parameters, or a sweep boundary's successive inverse
// lookups land on arbitrary period copies and flip boundary orientation.
mod periodic_profile_search_tests {
    use super::*;
    use std::f64::consts::TAU;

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

    impl<T, E: std::fmt::Debug> TestExpect<T> for std::result::Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }

    /// A revolved surface whose profile is a placed full-range unit circle at
    /// radius two: periodic with period `TAU`, the profile that used to return
    /// `−10π` and `11π` for the same point.
    fn revolved_circle_profile() -> RevolutedCurve<Curve> {
        let trimmed = TrimmedCurve::new(UnitCircle::<Point3>::new(), (0.0, TAU));
        let placement = Matrix4::from_translation(Vector3::new(2.0, 0.0, 0.0));
        let profile = Processor::with_transform(trimmed, placement).to_same_geometry();
        RevolutedCurve::by_revolution(profile, Point3::origin(), Vector3::unit_z())
    }

    #[test]
    fn search_parameter_is_branch_consistent_for_periodic_profiles() {
        let surface = revolved_circle_profile();
        let point = surface.subs(1.0, 2.0);

        // With a hint in the principal branch, the result stays within half a
        // period of it.
        let (u, _) = surface
            .search_parameter(point, (1.0, 2.0), 100)
            .must("the sample point is on the surface");
        assert!(
            (u - 1.0).abs() <= TAU / 2.0,
            "hinted search drifted off branch: u = {u}"
        );

        // Without a hint, the result lies in the profile's principal period
        // `[0, TAU)` instead of an arbitrary period copy.
        let (u0, _) = surface
            .search_parameter(point, None, 100)
            .must("the sample point is on the surface");
        assert!(
            (0.0..TAU).contains(&u0),
            "hintless search left the principal period: u0 = {u0}"
        );

        // A hint on the found branch reproduces it.
        let (u1, _) = surface
            .search_parameter(point, Some((u0, 2.0)), 100)
            .must("the sample point is on the surface");
        assert!(
            (u1 - u0).abs() <= TAU / 2.0,
            "search returned an inconsistent branch: u0 = {u0}, u1 = {u1}"
        );
    }
}
