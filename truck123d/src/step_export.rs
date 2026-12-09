#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Exact STEP AP214 / AP242 B-rep export from realized [`SolidSet`]s.
//!
//! Serializes every realized member's [`ResultTable`] directly onto
//! `truck-stepio::out` (`MANIFOLD_SOLID_BREP` / `BREP_WITH_VOIDS`,
//! `CLOSED_SHELL`, `FACE_SURFACE`, `FACE_OUTER_BOUND` / `FACE_BOUND`,
//! `EDGE_CURVE`, `VERTEX_POINT`) using exact analytic carriers (`PLANE`,
//! `CYLINDRICAL_SURFACE`, `CONICAL_SURFACE`, `SPHERICAL_SURFACE`,
//! `TOROIDAL_SURFACE`) and exact rational B-spline patches (`RationalNet`),
//! without lossy tessellation or faceted fallback.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Formatter, Result as FmtResult};

use truck_epistemics::realize::{
    Backing, Cause, ClaimVerdict, Evidence, NodeId, Refusal, RefusalKind, Stage, stage_run,
};
use truck_geometry::prelude::{
    BSplineCurve, BSplineSurface, InnerSpace, Invertible, KnotVec, Line, NurbsCurve, NurbsSurface,
    ParametricCurve, Point3, Vector3, Vector4,
};
use truck_shapeops::boolean::nary::RationalNet;
use truck_shapeops::boolean::result_table::{EdgeCarrier, FaceCarrier, ResultFace, ResultTable};
use truck_stepio::common::PartAttrs;
use truck_stepio::out::{
    DisplayByStep, FloatDisplay, StepCurve, StepDesign, StepDisplay, StepHeaderDescriptor,
    StepLength, StepModel, StepSchema, StepSurface, VectorAsDirection,
};
use truck_topology::compress::{
    CompressedEdge, CompressedEdgeIndex, CompressedFace, CompressedShell, CompressedSolid,
};

use crate::realize::SolidSet;

#[inline]
fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn neg(a: [f64; 3]) -> [f64; 3] {
    [-a[0], -a[1], -a[2]]
}

#[inline]
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

#[inline]
fn normalize(a: [f64; 3]) -> Option<[f64; 3]> {
    let n = norm(a);
    let min_norm = 1.0e-15; // H-3: non-zero vector norm guard for division
    (n > min_norm && n.is_finite()).then(|| scale(a, 1.0 / n))
}

/// Summary report returned after exporting a [`SolidSet`] to STEP.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StepExportReport {
    pub schema: String,
    pub solids: usize,
    pub shells: usize,
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    pub volume: f64,
    pub area: f64,
    pub bytes: usize,
}

/// Parses a STEP schema identifier (`"ap214"` or `"ap242"`).
pub fn parse_step_schema(tag: Option<&str>) -> Result<StepSchema, String> {
    match tag.unwrap_or("ap214").to_ascii_lowercase().as_str() {
        "ap214" | "214" => Ok(StepSchema::Ap214),
        "ap242" | "242" => Ok(StepSchema::Ap242),
        other => Err(format!(
            "unsupported STEP schema {other:?}; expected 'ap214' or 'ap242'"
        )),
    }
}

fn schema_label(schema: StepSchema) -> &'static str {
    match schema {
        StepSchema::Ap203 => "ap203",
        StepSchema::Ap214 => "ap214",
        StepSchema::Ap242 => "ap242",
    }
}

fn refusal_not_built(detail: impl Into<String>) -> Cause {
    Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::NotBuilt {
            link: "R9-step-export".to_string(),
        },
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.into()),
            ..Evidence::default()
        },
        partial: None,
    }
}

fn refusal_unsupported(detail: impl Into<String>) -> Cause {
    Cause::Local {
        backing: Backing::Disproven,
        kind: RefusalKind::TranscendentalCarrier,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.into()),
            ..Evidence::default()
        },
        partial: None,
    }
}

fn refusal_nonmanifold(detail: impl Into<String>) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.into()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// Exact STEP surface representation emitted for a realized [`ResultFace`].
#[derive(Clone, Debug)]
enum ExportSurface {
    Plane {
        origin: Point3,
        normal: Vector3,
        x_dir: Vector3,
        same_sense: bool,
    },
    Cylinder {
        origin: Point3,
        axis: Vector3,
        x_dir: Vector3,
        radius: f64,
        same_sense: bool,
    },
    Cone {
        origin: Point3,
        axis: Vector3,
        x_dir: Vector3,
        radius: f64,
        semi_angle: f64,
        same_sense: bool,
    },
    Sphere {
        center: Point3,
        axis: Vector3,
        x_dir: Vector3,
        radius: f64,
        same_sense: bool,
    },
    Torus {
        center: Point3,
        axis: Vector3,
        x_dir: Vector3,
        major_radius: f64,
        minor_radius: f64,
        same_sense: bool,
    },
    BSpline {
        surface: BSplineSurface<Point3>,
        same_sense: bool,
    },
    Nurbs {
        surface: NurbsSurface<Vector4>,
        same_sense: bool,
    },
}

fn fmt_placement_surface(
    idx: usize,
    f: &mut Formatter<'_>,
    entity: &str,
    scalar_args: Option<&str>,
    origin: Point3,
    axis: Vector3,
    x_dir: Vector3,
) -> FmtResult {
    let pos_idx = idx + 1;
    let loc_idx = idx + 2;
    let z_idx = idx + 3;
    let x_idx = idx + 4;
    match scalar_args {
        Some(args) => f.write_fmt(format_args!("#{idx} = {entity}('', #{pos_idx}, {args});\n"))?,
        None => f.write_fmt(format_args!("#{idx} = {entity}('', #{pos_idx});\n"))?,
    }
    f.write_fmt(format_args!(
        "#{pos_idx} = AXIS2_PLACEMENT_3D('', #{loc_idx}, #{z_idx}, #{x_idx});\n"
    ))?;
    DisplayByStep::fmt(&origin, loc_idx, f)?;
    DisplayByStep::fmt(&VectorAsDirection(axis), z_idx, f)?;
    DisplayByStep::fmt(&VectorAsDirection(x_dir), x_idx, f)
}

impl DisplayByStep for ExportSurface {
    fn fmt(&self, idx: usize, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Plane {
                origin,
                normal,
                x_dir,
                ..
            } => fmt_placement_surface(idx, f, "PLANE", None, *origin, *normal, *x_dir),
            Self::Cylinder {
                origin,
                axis,
                x_dir,
                radius,
                ..
            } => fmt_placement_surface(
                idx,
                f,
                "CYLINDRICAL_SURFACE",
                Some(&format!("{}", FloatDisplay(*radius))),
                *origin,
                *axis,
                *x_dir,
            ),
            Self::Cone {
                origin,
                axis,
                x_dir,
                radius,
                semi_angle,
                ..
            } => fmt_placement_surface(
                idx,
                f,
                "CONICAL_SURFACE",
                Some(&format!(
                    "{}, {}",
                    FloatDisplay(*radius),
                    FloatDisplay(*semi_angle)
                )),
                *origin,
                *axis,
                *x_dir,
            ),
            Self::Sphere {
                center,
                axis,
                x_dir,
                radius,
                ..
            } => fmt_placement_surface(
                idx,
                f,
                "SPHERICAL_SURFACE",
                Some(&format!("{}", FloatDisplay(*radius))),
                *center,
                *axis,
                *x_dir,
            ),
            Self::Torus {
                center,
                axis,
                x_dir,
                major_radius,
                minor_radius,
                ..
            } => fmt_placement_surface(
                idx,
                f,
                "TOROIDAL_SURFACE",
                Some(&format!(
                    "{}, {}",
                    FloatDisplay(*major_radius),
                    FloatDisplay(*minor_radius)
                )),
                *center,
                *axis,
                *x_dir,
            ),
            Self::BSpline { surface, .. } => DisplayByStep::fmt(surface, idx, f),
            Self::Nurbs { surface, .. } => DisplayByStep::fmt(surface, idx, f),
        }
    }
}

impl StepLength for ExportSurface {
    fn step_length(&self) -> usize {
        match self {
            Self::Plane { .. }
            | Self::Cylinder { .. }
            | Self::Cone { .. }
            | Self::Sphere { .. }
            | Self::Torus { .. } => 5,
            Self::BSpline { surface, .. } => surface.step_length(),
            Self::Nurbs { surface, .. } => surface.step_length(),
        }
    }
}

impl StepSurface for ExportSurface {
    fn same_sense(&self) -> bool {
        match self {
            Self::Plane { same_sense, .. }
            | Self::Cylinder { same_sense, .. }
            | Self::Cone { same_sense, .. }
            | Self::Sphere { same_sense, .. }
            | Self::Torus { same_sense, .. }
            | Self::BSpline { same_sense, .. }
            | Self::Nurbs { same_sense, .. } => *same_sense,
        }
    }
}

/// Exact STEP 3D curve representation emitted for an edge.
#[derive(Clone, Debug)]
enum ExportCurve {
    Line(Line<Point3>),
    Circle {
        center: Point3,
        axis: Vector3,
        x_dir: Vector3,
        radius: f64,
    },
    BSpline(BSplineCurve<Point3>),
    Nurbs(NurbsCurve<Vector4>),
}

impl DisplayByStep for ExportCurve {
    fn fmt(&self, idx: usize, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Line(line) => DisplayByStep::fmt(line, idx, f),
            Self::Circle {
                center,
                axis,
                x_dir,
                radius,
            } => fmt_placement_surface(
                idx,
                f,
                "CIRCLE",
                Some(&format!("{}", FloatDisplay(*radius))),
                *center,
                *axis,
                *x_dir,
            ),
            Self::BSpline(curve) => DisplayByStep::fmt(curve, idx, f),
            Self::Nurbs(curve) => DisplayByStep::fmt(curve, idx, f),
        }
    }
}

impl StepLength for ExportCurve {
    fn step_length(&self) -> usize {
        match self {
            Self::Line(line) => line.step_length(),
            Self::Circle { .. } => 5,
            Self::BSpline(curve) => curve.step_length(),
            Self::Nurbs(curve) => curve.step_length(),
        }
    }
}

impl StepCurve for ExportCurve {
    fn same_sense(&self) -> bool {
        true
    }
}

fn pt3(p: [f64; 3]) -> Point3 {
    Point3::new(p[0], p[1], p[2])
}

fn vec3(v: [f64; 3]) -> Vector3 {
    Vector3::new(v[0], v[1], v[2])
}

fn all_finite3(p: [f64; 3]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite()
}

fn orthogonal_x_dir(axis: [f64; 3], hint: Option<[f64; 3]>) -> Option<[f64; 3]> {
    let a = normalize(axis)?;
    if let Some(h) = hint {
        let proj = sub(h, scale(a, dot(h, a)));
        if let Some(u) = normalize(proj) {
            return Some(u);
        }
    }
    let seed = if a[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    normalize(sub(seed, scale(a, dot(seed, a))))
}

fn loop_newell(verts: &[[f64; 3]], lp: &[usize]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    let n = lp.len();
    if n < 3 {
        return sum;
    }
    for k in 0..n {
        let (Some(&a), Some(&b)) = (verts.get(lp[k]), verts.get(lp[(k + 1) % n])) else {
            continue;
        };
        sum[0] += (a[1] - b[1]) * (a[2] + b[2]);
        sum[1] += (a[2] - b[2]) * (a[0] + b[0]);
        sum[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    sum
}

fn convert_rational_net_surface(
    net: &RationalNet,
    verts: &[[f64; 3]],
    outer: &[usize],
) -> Result<ExportSurface, Cause> {
    let (du, dv) = net.degrees();
    let ku = net.knots_u();
    let kv = net.knots_v();
    let cu = ku.len().saturating_sub(du + 1);
    let cv = kv.len().saturating_sub(dv + 1);
    if cu == 0 || cv == 0 || net.points().len() != cu * cv || net.weights().len() != cu * cv {
        return Err(refusal_unsupported(
            "rational net dimensions do not match knot vectors",
        ));
    }
    let knot_u = KnotVec::try_from(ku.to_vec())
        .map_err(|_| refusal_unsupported("invalid rational net u-knot vector"))?;
    let knot_v = KnotVec::try_from(kv.to_vec())
        .map_err(|_| refusal_unsupported("invalid rational net v-knot vector"))?;

    // Compute orientation from the UV domain polygon `trim_uv()` (handles poles).
    let uv = net.trim_uv();
    let m = uv.len();
    let uv_area: f64 = if m >= 3 {
        (0..m)
            .map(|k| uv[k][0] * uv[(k + 1) % m][1] - uv[(k + 1) % m][0] * uv[k][1])
            .sum()
    } else {
        0.0
    };
    let mut same_sense = uv_area >= 0.0;
    let min_uv_area = 1.0e-15; // H-3: dimensionless [0,1]^2 UV chart area guard
    if uv_area.abs() <= min_uv_area {
        // Fallback: compare surface S_u x S_v at patch center against Newell normal.
        if let Some((_, su, sv)) = net.eval_jet_uv([0.5, 0.5]) {
            let n_surf = cross(su, sv);
            let n_loop = loop_newell(verts, outer);
            if norm(n_surf) > 0.0 && norm(n_loop) > 0.0 {
                same_sense = dot(n_surf, n_loop) >= 0.0;
            }
        }
    }

    let weights = net.weights();
    let w0 = *weights
        .first()
        .ok_or_else(|| refusal_unsupported("empty rational net weights"))?;
    let w_tol = 1.0e-12 * w0.abs().max(1.0); // H-3: dimensionless weight uniformity
    let is_polynomial =
        w0.is_finite() && w0 > 0.0 && weights.iter().all(|&w| (w - w0).abs() <= w_tol);

    let points = net.points();
    if is_polynomial {
        let mut grid = Vec::with_capacity(cu);
        for i in 0..cu {
            let mut row = Vec::with_capacity(cv);
            for j in 0..cv {
                let p = points[i + cu * j];
                if !all_finite3(p) {
                    return Err(refusal_unsupported("non-finite rational net control point"));
                }
                row.push(pt3(p));
            }
            grid.push(row);
        }
        let surface = BSplineSurface::try_new((knot_u, knot_v), grid)
            .map_err(|_| refusal_unsupported("invalid B-spline surface control grid"))?;
        Ok(ExportSurface::BSpline {
            surface,
            same_sense,
        })
    } else {
        let mut grid = Vec::with_capacity(cu);
        for i in 0..cu {
            let mut row = Vec::with_capacity(cv);
            for j in 0..cv {
                let p = points[i + cu * j];
                let w = weights[i + cu * j];
                if !all_finite3(p) || !w.is_finite() || w <= 0.0 {
                    return Err(refusal_unsupported(
                        "non-finite or non-positive weight in rational surface",
                    ));
                }
                row.push(Vector4::new(p[0] * w, p[1] * w, p[2] * w, w));
            }
            grid.push(row);
        }
        let surface = BSplineSurface::try_new((knot_u, knot_v), grid)
            .map_err(|_| refusal_unsupported("invalid NURBS surface control grid"))?;
        Ok(ExportSurface::Nurbs {
            surface: NurbsSurface::new(surface),
            same_sense,
        })
    }
}

fn convert_face_carrier(
    face: &ResultFace,
    verts: &[[f64; 3]],
    scale_ref: f64,
) -> Result<ExportSurface, Cause> {
    match &face.carrier {
        FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            ..
        } => {
            let mut n =
                normalize(*normal).ok_or_else(|| refusal_unsupported("degenerate plane normal"))?;
            let newell = loop_newell(verts, &face.outer);
            if norm(newell) > 0.0 && dot(n, newell) < 0.0 {
                n = neg(n);
            }
            let x_dir = orthogonal_x_dir(n, Some(*u_axis))
                .ok_or_else(|| refusal_unsupported("degenerate plane x_dir"))?;
            if !all_finite3(*origin) || !all_finite3(n) || !all_finite3(x_dir) {
                return Err(refusal_unsupported("non-finite plane parameters"));
            }
            Ok(ExportSurface::Plane {
                origin: pt3(*origin),
                normal: vec3(n),
                x_dir: vec3(x_dir),
                same_sense: true,
            })
        }
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            outward_radial,
            ..
        } => {
            if !radius.is_finite() || *radius <= 0.0 || !all_finite3(*origin) {
                return Err(refusal_unsupported("degenerate cylinder carrier"));
            }
            let ax =
                normalize(*axis).ok_or_else(|| refusal_unsupported("degenerate cylinder axis"))?;
            // Put x_dir opposite the patch centroid radial so patch stays away from theta = 0.
            let c_rel = sub(face.centroid, *origin);
            let c_rad = sub(c_rel, scale(ax, dot(c_rel, ax)));
            let hint = normalize(c_rad).map(neg);
            let x_dir = orthogonal_x_dir(ax, hint)
                .ok_or_else(|| refusal_unsupported("degenerate cylinder x_dir"))?;
            Ok(ExportSurface::Cylinder {
                origin: pt3(*origin),
                axis: vec3(ax),
                x_dir: vec3(x_dir),
                radius: *radius,
                same_sense: *outward_radial,
            })
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            outward_radial,
            ..
        } => {
            if !half_angle.is_finite()
                || *half_angle <= 0.0
                || *half_angle >= std::f64::consts::FRAC_PI_2
                || !all_finite3(*apex)
            {
                return Err(refusal_unsupported("degenerate cone carrier"));
            }
            let mut ax =
                normalize(*axis).ok_or_else(|| refusal_unsupported("degenerate cone axis"))?;
            // Ensure +ax points from apex toward the active nappe of this face.
            let mut h_min = f64::INFINITY;
            let mut h_max = f64::NEG_INFINITY;
            let mut h_far = 0.0_f64;
            for &vi in face.outer.iter().chain(face.holes.iter().flatten()) {
                if let Some(&p) = verts.get(vi) {
                    let h = dot(sub(p, *apex), ax);
                    if h.abs() > h_far.abs() {
                        h_far = h;
                    }
                }
            }
            if h_far < 0.0 {
                ax = neg(ax);
            }
            for &vi in face.outer.iter().chain(face.holes.iter().flatten()) {
                if let Some(&p) = verts.get(vi) {
                    let h = dot(sub(p, *apex), ax);
                    h_min = h_min.min(h);
                    h_max = h_max.max(h);
                }
            }
            let apex_tol = 1.0e-6 * scale_ref.max(1.0); // H-3: model-scaled apex offset threshold
            let (origin, ref_radius) = if h_min.is_finite() && h_min > apex_tol {
                (add(*apex, scale(ax, h_min)), h_min * half_angle.tan())
            } else {
                (*apex, 0.0)
            };
            let c_rel = sub(face.centroid, *apex);
            let c_rad = sub(c_rel, scale(ax, dot(c_rel, ax)));
            let hint = normalize(c_rad).map(neg);
            let x_dir = orthogonal_x_dir(ax, hint)
                .ok_or_else(|| refusal_unsupported("degenerate cone x_dir"))?;
            Ok(ExportSurface::Cone {
                origin: pt3(origin),
                axis: vec3(ax),
                x_dir: vec3(x_dir),
                radius: ref_radius,
                semi_angle: *half_angle,
                same_sense: *outward_radial,
            })
        }
        FaceCarrier::Sphere {
            center,
            radius,
            outward_radial,
            ..
        } => {
            if !radius.is_finite() || *radius <= 0.0 || !all_finite3(*center) {
                return Err(refusal_unsupported("degenerate sphere carrier"));
            }
            // Place x_dir opposite patch centroid and z_axis orthogonal to it so
            // the patch interior stays near (u = pi, v = 0), clear of poles & seam.
            let radial = normalize(sub(face.centroid, *center))
                .or_else(|| {
                    face.outer
                        .iter()
                        .filter_map(|&vi| verts.get(vi).and_then(|p| normalize(sub(*p, *center))))
                        .next()
                })
                .ok_or_else(|| refusal_unsupported("degenerate sphere radial direction"))?;
            let x_dir = neg(radial);
            let ax = orthogonal_x_dir(x_dir, None)
                .ok_or_else(|| refusal_unsupported("degenerate sphere axis"))?;
            Ok(ExportSurface::Sphere {
                center: pt3(*center),
                axis: vec3(ax),
                x_dir: vec3(x_dir),
                radius: *radius,
                same_sense: *outward_radial,
            })
        }
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            outward_radial,
            net,
        } => {
            if !major_radius.is_finite()
                || !minor_radius.is_finite()
                || *major_radius <= 0.0
                || *minor_radius <= 0.0
                || !all_finite3(*center)
            {
                return Err(refusal_unsupported("degenerate torus carrier"));
            }
            if let Some(rnet) = net {
                return convert_rational_net_surface(rnet, verts, &face.outer);
            }
            if *major_radius <= *minor_radius {
                return Err(refusal_unsupported(
                    "self-intersecting spindle torus without rational net",
                ));
            }
            let ax =
                normalize(*axis).ok_or_else(|| refusal_unsupported("degenerate torus axis"))?;
            let c_rel = sub(face.centroid, *center);
            let c_rad = sub(c_rel, scale(ax, dot(c_rel, ax)));
            let hint = normalize(c_rad).map(neg);
            let x_dir = orthogonal_x_dir(ax, hint)
                .ok_or_else(|| refusal_unsupported("degenerate torus x_dir"))?;
            Ok(ExportSurface::Torus {
                center: pt3(*center),
                axis: vec3(ax),
                x_dir: vec3(x_dir),
                major_radius: *major_radius,
                minor_radius: *minor_radius,
                same_sense: *outward_radial,
            })
        }
        FaceCarrier::Rational { net } => convert_rational_net_surface(net, verts, &face.outer),
        FaceCarrier::Faceted => Err(refusal_unsupported(
            "faceted face carrier cannot be exported as exact STEP B-rep",
        )),
    }
}

/// Implicit `(signed_value, unit_or_scaled_gradient)` of an analytic carrier,
/// used to refine interior points on intersection B-spline curves.
fn analytic_implicit(carrier: &FaceCarrier, p: [f64; 3]) -> Option<(f64, [f64; 3])> {
    match carrier {
        FaceCarrier::Plane { origin, normal, .. } => {
            let n = normalize(*normal)?;
            Some((dot(sub(p, *origin), n), n))
        }
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            ..
        } => {
            let ax = normalize(*axis)?;
            let rel = sub(p, *origin);
            let rad = sub(rel, scale(ax, dot(rel, ax)));
            let r = norm(rad);
            let n = normalize(rad)?;
            Some((r - *radius, n))
        }
        FaceCarrier::Sphere { center, radius, .. } => {
            let rel = sub(p, *center);
            let r = norm(rel);
            let n = normalize(rel)?;
            Some((r - *radius, n))
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            ..
        } => {
            let ax = normalize(*axis)?;
            let rel = sub(p, *apex);
            let h = dot(rel, ax);
            let rad = sub(rel, scale(ax, h));
            let r = norm(rad);
            let r_hat = normalize(rad)?;
            let (s, c) = half_angle.sin_cos();
            let sign_h = if h >= 0.0 { 1.0 } else { -1.0 };
            let val = r * c - h.abs() * s;
            let grad = add(scale(r_hat, c), scale(ax, -sign_h * s));
            Some((val, grad))
        }
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            ..
        } => {
            let ax = normalize(*axis)?;
            let rel = sub(p, *center);
            let h = dot(rel, ax);
            let rad = sub(rel, scale(ax, h));
            let r_hat = normalize(rad)?;
            let tc = add(*center, scale(r_hat, *major_radius));
            let diff = sub(p, tc);
            let d = norm(diff);
            let n = normalize(diff)?;
            Some((d - *minor_radius, n))
        }
        FaceCarrier::Rational { .. } | FaceCarrier::Faceted => None,
    }
}

fn project_onto_intersection(
    mut p: [f64; 3],
    c1: &FaceCarrier,
    c2: &FaceCarrier,
    scale_ref: f64,
) -> Option<[f64; 3]> {
    let orig = p;
    let newton_tol = 1.0e-12 * scale_ref; // H-3: model-scaled Newton residual
    let det_min = 1.0e-10; // H-3: unit-normal Gram determinant singularity guard
    for _ in 0..8 {
        let (g1, n1) = analytic_implicit(c1, p)?;
        let (g2, n2) = analytic_implicit(c2, p)?;
        if g1.abs() <= newton_tol && g2.abs() <= newton_tol {
            return Some(p);
        }
        let a11 = dot(n1, n1);
        let a12 = dot(n1, n2);
        let a22 = dot(n2, n2);
        let det = a11 * a22 - a12 * a12;
        if det <= det_min {
            return None;
        }
        let l1 = (a22 * g1 - a12 * g2) / det;
        let l2 = (-a12 * g1 + a11 * g2) / det;
        p = sub(p, add(scale(n1, l1), scale(n2, l2)));
    }
    let (g1, _) = analytic_implicit(c1, p)?;
    let (g2, _) = analytic_implicit(c2, p)?;
    let proj_tol = 1.0e-9 * scale_ref; // H-3: model-scaled projection residual
    if g1.abs() <= proj_tol && g2.abs() <= proj_tol && norm(sub(p, orig)) <= 0.5 * scale_ref {
        Some(p)
    } else {
        None
    }
}

/// Evaluates clamped B-spline basis values of degree `p` at `t`.
fn bspline_basis_1d(knots: &[f64], p: usize, count: usize, t: f64) -> Vec<f64> {
    let t = t.clamp(knots[p], knots[count]);
    let mut span = p;
    while span + 1 < count && knots[span + 1] <= t {
        span += 1;
    }
    let mut n = vec![0.0; p + 1];
    n[0] = 1.0;
    let mut left = vec![0.0; p + 1];
    let mut right = vec![0.0; p + 1];
    for j in 1..=p {
        left[j] = t - knots[span + 1 - j];
        right[j] = knots[span + j] - t;
        let mut saved = 0.0;
        for r in 0..j {
            let denom = right[r + 1] + left[j - r];
            let temp = if denom != 0.0 { n[r] / denom } else { 0.0 };
            n[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        n[j] = saved;
    }
    let mut out = vec![0.0; count];
    for (r, val) in n.into_iter().enumerate() {
        if let Some(slot) = out.get_mut(span - p + r) {
            *slot = val;
        }
    }
    out
}

/// Inserts a knot `t` into a 1D homogeneous B-spline `(knots, ctrl)` of degree `p`.
fn boehm_insert_1d(knots: &mut Vec<f64>, ctrl: &mut Vec<[f64; 4]>, p: usize, t: f64) {
    let n = ctrl.len();
    if knots.len() != n + p + 1 || n == 0 {
        return;
    }
    let mut k = p;
    while k + 1 < n && knots[k + 1] <= t {
        k += 1;
    }
    let mut new_ctrl = Vec::with_capacity(n + 1);
    for i in 0..=n {
        if i <= k.saturating_sub(p) {
            new_ctrl.push(ctrl[i]);
        } else if i > k {
            new_ctrl.push(ctrl[i - 1]);
        } else {
            let denom = knots[i + p] - knots[i];
            let alpha = if denom.abs() > 0.0 {
                (t - knots[i]) / denom
            } else {
                0.0
            };
            let a = ctrl[i - 1];
            let b = ctrl[i];
            new_ctrl.push([
                (1.0 - alpha) * a[0] + alpha * b[0],
                (1.0 - alpha) * a[1] + alpha * b[1],
                (1.0 - alpha) * a[2] + alpha * b[2],
                (1.0 - alpha) * a[3] + alpha * b[3],
            ]);
        }
    }
    knots.insert(k + 1, t);
    *ctrl = new_ctrl;
}

/// Extracts and trims a 1D curve from a clamped homogeneous curve over `[t0, t1]`,
/// returning an `ExportCurve` (`BSpline` or `Nurbs`).
fn trim_homogeneous_curve_1d(
    mut knots: Vec<f64>,
    mut ctrl: Vec<[f64; 4]>,
    p: usize,
    t0: f64,
    t1: f64,
) -> Option<ExportCurve> {
    if ctrl.len() < p + 1 || knots.len() != ctrl.len() + p + 1 {
        return None;
    }
    let t_min = *knots.get(p)?;
    let t_max = *knots.get(ctrl.len())?;
    let lo = t0.min(t1).clamp(t_min, t_max);
    let hi = t0.max(t1).clamp(t_min, t_max);
    let knot_span_tol = 1.0e-12; // H-3: dimensionless knot-domain boundary tolerance
    let knot_match_tol = 1.0e-13; // H-3: dimensionless knot multiplicity match
    if hi - lo <= knot_span_tol {
        return None;
    }

    if lo > t_min + knot_span_tol {
        let mult = knots
            .iter()
            .filter(|&&k| (k - lo).abs() <= knot_match_tol)
            .count();
        for _ in mult..=p {
            boehm_insert_1d(&mut knots, &mut ctrl, p, lo);
        }
    }
    if hi < t_max - knot_span_tol {
        let mult = knots
            .iter()
            .filter(|&&k| (k - hi).abs() <= knot_match_tol)
            .count();
        for _ in mult..=p {
            boehm_insert_1d(&mut knots, &mut ctrl, p, hi);
        }
    }

    let n = ctrl.len();
    let start_knot = if lo <= t_min + knot_span_tol {
        0
    } else {
        knots.iter().position(|&k| k >= lo - knot_match_tol)?
    };
    let end_knot = if hi >= t_max - knot_span_tol {
        knots.len() - 1
    } else {
        knots.iter().rposition(|&k| k <= hi + knot_match_tol)?
    };
    let sub_ctrl_start = start_knot;
    let sub_ctrl_end = end_knot.checked_sub(p + 1)?;
    if sub_ctrl_end < sub_ctrl_start + p {
        return None;
    }
    let mut sub_knots: Vec<f64> = knots[start_knot..=end_knot].to_vec();
    let mut sub_ctrl: Vec<[f64; 4]> = ctrl[sub_ctrl_start..=sub_ctrl_end].to_vec();
    let span = hi - lo;
    for k in &mut sub_knots {
        *k = ((*k - lo) / span).clamp(0.0, 1.0);
    }
    for k in sub_knots.iter_mut().take(p + 1) {
        *k = 0.0;
    }
    let slen = sub_knots.len();
    for k in sub_knots.iter_mut().skip(slen - (p + 1)) {
        *k = 1.0;
    }
    if t0 > t1 {
        sub_ctrl.reverse();
        sub_knots = sub_knots.iter().rev().map(|&k| 1.0 - k).collect();
    }
    let _ = n;
    let w0 = sub_ctrl.first()?[3];
    let w_tol = 1.0e-12 * w0.abs().max(1.0); // H-3: dimensionless weight uniformity
    let is_poly = w0 > 0.0 && sub_ctrl.iter().all(|h| (h[3] - w0).abs() <= w_tol);
    let kv = KnotVec::try_from(sub_knots).ok()?;
    if is_poly {
        let pts: Vec<Point3> = sub_ctrl
            .iter()
            .map(|h| Point3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3]))
            .collect();
        let bsp = BSplineCurve::try_new(kv, pts).ok()?;
        Some(ExportCurve::BSpline(bsp))
    } else {
        let vecs: Vec<Vector4> = sub_ctrl
            .iter()
            .map(|h| Vector4::new(h[0], h[1], h[2], h[3]))
            .collect();
        let bsp = BSplineCurve::try_new(kv, vecs).ok()?;
        Some(ExportCurve::Nurbs(NurbsCurve::new(bsp)))
    }
}

fn try_extract_net_iso_curve(
    net: &RationalNet,
    ua: [f64; 2],
    ub: [f64; 2],
    p_a: [f64; 3],
    p_b: [f64; 3],
    scale_ref: f64,
) -> Option<ExportCurve> {
    let (du, dv) = net.degrees();
    let ku = net.knots_u();
    let kv = net.knots_v();
    let cu = ku.len().checked_sub(du + 1)?;
    let cv = kv.len().checked_sub(dv + 1)?;
    let points = net.points();
    let weights = net.weights();
    if points.len() != cu * cv || weights.len() != cu * cv {
        return None;
    }

    let uv_iso_tol = 1.0e-9; // H-3: normalized [0,1]^2 iso-curve constant coord tolerance
    let uv_span_min = 1.0e-11; // H-3: normalized [0,1]^2 iso-curve minimum span
    let curve = if (ua[0] - ub[0]).abs() <= uv_iso_tol && (ua[1] - ub[1]).abs() > uv_span_min {
        let u0 = 0.5 * (ua[0] + ub[0]);
        let nu = bspline_basis_1d(ku, du, cu, u0);
        let mut ctrl = Vec::with_capacity(cv);
        for j in 0..cv {
            let mut acc = [0.0; 4];
            for i in 0..cu {
                let w = weights[i + cu * j];
                let p = points[i + cu * j];
                let b = nu[i];
                acc[0] += b * w * p[0];
                acc[1] += b * w * p[1];
                acc[2] += b * w * p[2];
                acc[3] += b * w;
            }
            ctrl.push(acc);
        }
        trim_homogeneous_curve_1d(kv.to_vec(), ctrl, dv, ua[1], ub[1])?
    } else if (ua[1] - ub[1]).abs() <= uv_iso_tol && (ua[0] - ub[0]).abs() > uv_span_min {
        let v0 = 0.5 * (ua[1] + ub[1]);
        let nv = bspline_basis_1d(kv, dv, cv, v0);
        let mut ctrl = Vec::with_capacity(cu);
        for i in 0..cu {
            let mut acc = [0.0; 4];
            for j in 0..cv {
                let w = weights[i + cu * j];
                let p = points[i + cu * j];
                let b = nv[j];
                acc[0] += b * w * p[0];
                acc[1] += b * w * p[1];
                acc[2] += b * w * p[2];
                acc[3] += b * w;
            }
            ctrl.push(acc);
        }
        trim_homogeneous_curve_1d(ku.to_vec(), ctrl, du, ua[0], ub[0])?
    } else {
        return None;
    };

    let (front, back) = match &curve {
        ExportCurve::BSpline(c) => (c.subs(0.0), c.subs(1.0)),
        ExportCurve::Nurbs(c) => (c.subs(0.0), c.subs(1.0)),
        ExportCurve::Line(l) => (l.0, l.1),
        ExportCurve::Circle { .. } => return Some(curve),
    };
    let tol = 1.0e-5 * scale_ref.max(1.0); // H-3: model-scaled carrier/endpoint parity tolerance
    if (front - pt3(p_a)).magnitude() <= tol && (back - pt3(p_b)).magnitude() <= tol {
        Some(curve)
    } else {
        None
    }
}

fn find_net_edge_uv(
    face: &ResultFace,
    net: &RationalNet,
    u: usize,
    v: usize,
) -> Option<([f64; 2], [f64; 2])> {
    let n = face.outer.len();
    let uv = net.loop_uv();
    if uv.len() != n || n < 3 {
        return None;
    }
    let starts = net.side_start_uv(uv);
    for k in 0..n {
        let a = face.outer[k];
        let b = face.outer[(k + 1) % n];
        if a == u && b == v {
            return Some((starts[k], uv[(k + 1) % n]));
        }
        if a == v && b == u {
            return Some((uv[(k + 1) % n], starts[k]));
        }
    }
    None
}

fn circle_curve(
    center: [f64; 3],
    axis: [f64; 3],
    radius: f64,
    p_a: [f64; 3],
) -> Option<ExportCurve> {
    let ax = normalize(axis)?;
    let x_dir = orthogonal_x_dir(ax, Some(sub(p_a, center)))?;
    if !radius.is_finite() || radius <= 0.0 || !all_finite3(center) {
        return None;
    }
    Some(ExportCurve::Circle {
        center: pt3(center),
        axis: vec3(ax),
        x_dir: vec3(x_dir),
        radius,
    })
}

fn orient_circle_axis(
    center: [f64; 3],
    axis: [f64; 3],
    p_a: [f64; 3],
    p_b: [f64; 3],
    p_mid_hint: Option<[f64; 3]>,
) -> Option<[f64; 3]> {
    let ax = normalize(axis)?;
    let sin_eps = 1.0e-12; // H-3: dimensionless sine threshold
    let ra = sub(p_a, center);
    if let Some(pm) = p_mid_hint {
        let rm = sub(pm, center);
        let c = dot(cross(ra, rm), ax);
        if c.abs() > sin_eps * norm(ra) * norm(rm) {
            return Some(if c < 0.0 { neg(ax) } else { ax });
        }
    }
    let rb = sub(p_b, center);
    let c = dot(cross(ra, rb), ax);
    if c.abs() > sin_eps * norm(ra) * norm(rb) {
        return Some(if c < 0.0 { neg(ax) } else { ax });
    }
    Some(ax)
}

fn points_collinear(pts: &[[f64; 3]], tol: f64) -> bool {
    if pts.len() < 2 {
        return true;
    }
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let Some(dir) = normalize(sub(b, a)) else {
        return false;
    };
    pts.iter().all(|&p| {
        let rel = sub(p, a);
        norm(sub(rel, scale(dir, dot(rel, dir)))) <= tol
    })
}

fn solve_linear_system(mut a: Vec<Vec<f64>>, mut b: Vec<[f64; 3]>) -> Option<Vec<[f64; 3]>> {
    let n = a.len();
    if n == 0 || b.len() != n {
        return None;
    }
    for col in 0..n {
        let mut piv = col;
        let mut max_val = a[col][col].abs();
        for (row, rvec) in a.iter().enumerate().skip(col + 1) {
            if rvec[col].abs() > max_val {
                max_val = rvec[col].abs();
                piv = row;
            }
        }
        let min_piv = 1.0e-14; // H-3: dimensionless basis matrix pivot guard
        if !max_val.is_finite() || max_val <= min_piv {
            return None;
        }
        if piv != col {
            a.swap(col, piv);
            b.swap(col, piv);
        }
        let inv = 1.0 / a[col][col];
        for k in col..n {
            a[col][k] *= inv;
        }
        for c in 0..3 {
            b[col][c] *= inv;
        }
        for row in 0..n {
            if row == col {
                continue;
            }
            let factor = a[row][col];
            if factor == 0.0 {
                continue;
            }
            for k in col..n {
                a[row][k] -= factor * a[col][k];
            }
            for c in 0..3 {
                b[row][c] -= factor * b[col][c];
            }
        }
    }
    Some(b)
}

fn interpolate_bspline_curve(
    raw_pts: &[[f64; 3]],
    c_left: &FaceCarrier,
    c_right: &FaceCarrier,
    scale_ref: f64,
) -> Result<ExportCurve, Cause> {
    let dedup_tol = 1.0e-12 * scale_ref.max(1.0); // H-3: model-scaled dedup tolerance
    let mut pts: Vec<[f64; 3]> = Vec::with_capacity(raw_pts.len());
    for &p in raw_pts {
        if pts
            .last()
            .is_none_or(|&prev| norm(sub(p, prev)) > dedup_tol)
        {
            pts.push(p);
        }
    }
    if pts.len() < 2 {
        return Err(refusal_unsupported("degenerate edge curve with < 2 points"));
    }
    if pts.len() == 2 {
        return Ok(ExportCurve::Line(Line(pt3(pts[0]), pt3(pts[1]))));
    }
    let col_tol = 1.0e-8 * scale_ref.max(1.0); // H-3: model-scaled collinearity tolerance
    if points_collinear(&pts, col_tol) {
        return Ok(ExportCurve::Line(Line(
            pt3(pts[0]),
            pt3(pts[pts.len() - 1]),
        )));
    }

    // Refine coarse trace chords onto analytic surface intersections when needed.
    if pts.len() < 24 {
        let mid_tol = 1.0e-9 * scale_ref.max(1.0); // H-3: model-scaled refinement threshold
        let mut refined = Vec::with_capacity(pts.len() * 2);
        for w in pts.windows(2) {
            refined.push(w[0]);
            let mid = scale(add(w[0], w[1]), 0.5);
            if let Some(proj) = project_onto_intersection(mid, c_left, c_right, scale_ref) {
                if norm(sub(proj, mid)) > mid_tol {
                    refined.push(proj);
                }
            }
        }
        if let Some(&last) = pts.last() {
            refined.push(last);
        }
        pts = refined;
    }

    if pts.len() == 3 {
        let d0 = norm(sub(pts[1], pts[0]));
        let d1 = norm(sub(pts[2], pts[1]));
        let t = (d0 / (d0 + d1)).clamp(0.05, 0.95);
        let denom = 2.0 * t * (1.0 - t);
        let p1 = [
            (pts[1][0] - (1.0 - t) * (1.0 - t) * pts[0][0] - t * t * pts[2][0]) / denom,
            (pts[1][1] - (1.0 - t) * (1.0 - t) * pts[0][1] - t * t * pts[2][1]) / denom,
            (pts[1][2] - (1.0 - t) * (1.0 - t) * pts[0][2] - t * t * pts[2][2]) / denom,
        ];
        let bsp = BSplineCurve::try_new(
            KnotVec::bezier_knot(2),
            vec![pt3(pts[0]), pt3(p1), pt3(pts[2])],
        )
        .map_err(|_| refusal_unsupported("failed to build quadratic B-spline edge"))?;
        return Ok(ExportCurve::BSpline(bsp));
    }

    let n = pts.len();
    let mut stations = Vec::with_capacity(n);
    stations.push(0.0);
    let mut total = 0.0;
    for w in pts.windows(2) {
        total += norm(sub(w[1], w[0]));
        stations.push(total);
    }
    if !(total > 0.0) {
        return Err(refusal_unsupported("zero-length polyline edge"));
    }
    for s in &mut stations {
        *s /= total;
    }
    stations[n - 1] = 1.0;

    let degree = 3;
    let mut knot_vec = Vec::with_capacity(n + degree + 1);
    knot_vec.extend(std::iter::repeat_n(0.0, degree + 1));
    for j in 1..(n - degree) {
        let sum: f64 = stations[j..(j + degree)].iter().sum();
        knot_vec.push(sum / (degree as f64));
    }
    knot_vec.extend(std::iter::repeat_n(1.0, degree + 1));
    let kv = KnotVec::try_from(knot_vec)
        .map_err(|_| refusal_unsupported("invalid B-spline interpolation knot vector"))?;
    let knots = kv.as_slice();
    let mut mat = vec![vec![0.0; n]; n];
    for (row, &t) in stations.iter().enumerate() {
        mat[row] = bspline_basis_1d(knots, degree, n, t);
    }
    let ctrl = solve_linear_system(mat, pts)
        .ok_or_else(|| refusal_unsupported("singular B-spline interpolation matrix"))?;
    let ctrl_pts: Vec<Point3> = ctrl.into_iter().map(pt3).collect();
    let bsp = BSplineCurve::try_new(kv, ctrl_pts)
        .map_err(|_| refusal_unsupported("invalid interpolated cubic B-spline edge"))?;
    Ok(ExportCurve::BSpline(bsp))
}

fn infer_seam_edge_curve(
    u: usize,
    v: usize,
    fi: &ResultFace,
    fj: &ResultFace,
    verts: &[[f64; 3]],
    scale_ref: f64,
) -> Result<ExportCurve, Cause> {
    let p_a = *verts
        .get(u)
        .ok_or_else(|| refusal_unsupported("missing edge start vertex"))?;
    let p_b = *verts
        .get(v)
        .ok_or_else(|| refusal_unsupported("missing edge end vertex"))?;
    let tol = 1.0e-5 * scale_ref.max(1.0); // H-3: model-scaled carrier/endpoint parity tolerance

    // 1. Sphere-sphere seam -> exact great-circle arc if vertices lie on same sphere.
    if let (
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
    ) = (&fi.carrier, &fj.carrier)
    {
        if norm(sub(*c1, *c2)) <= tol && (r1 - r2).abs() <= tol {
            let ra = sub(p_a, *c1);
            let rb = sub(p_b, *c1);
            if let Some(gc_axis) = normalize(cross(ra, rb)) {
                if let Some(mid_dir) = normalize(add(ra, rb)) {
                    let gc_mid = add(*c1, scale(mid_dir, *r1));
                    let net_matches = fi
                        .carrier
                        .rational_net()
                        .and_then(|net| {
                            let (ua, ub) = find_net_edge_uv(fi, net, u, v)?;
                            let mid =
                                net.eval_uv([0.5 * (ua[0] + ub[0]), 0.5 * (ua[1] + ub[1])])?;
                            Some(norm(sub(mid, gc_mid)) <= tol)
                        })
                        .unwrap_or(true);
                    if net_matches {
                        if let Some(c) = circle_curve(*c1, gc_axis, *r1, p_a) {
                            return Ok(c);
                        }
                    }
                }
            }
        }
    }

    // 2. RationalNet exact 1D iso-curve on either adjacent face.
    for (face, a_uv_dir) in [(fi, true), (fj, false)] {
        if let Some(net) = face.carrier.rational_net() {
            if let Some((ua, ub)) = find_net_edge_uv(face, net, u, v) {
                let (s_uv, e_uv, pa, pb) = if a_uv_dir {
                    (ua, ub, p_a, p_b)
                } else {
                    (ub, ua, p_b, p_a)
                };
                // Check if the iso-curve midpoint is collinear (straight ruling).
                if let Some(mid) =
                    net.eval_uv([0.5 * (s_uv[0] + e_uv[0]), 0.5 * (s_uv[1] + e_uv[1])])
                {
                    let ruling_tol = 1.0e-8 * scale_ref.max(1.0); // H-3: model-scaled ruling check
                    if points_collinear(&[p_a, mid, p_b], ruling_tol) {
                        return Ok(ExportCurve::Line(Line(pt3(p_a), pt3(p_b))));
                    }
                }
                if let Some(curve) = try_extract_net_iso_curve(net, s_uv, e_uv, pa, pb, scale_ref) {
                    return Ok(if a_uv_dir {
                        curve
                    } else {
                        reverse_export_curve(curve)
                    });
                }
            }
        }
    }

    // 3. Analytic seam pairs without a rational net.
    match (&fi.carrier, &fj.carrier) {
        (FaceCarrier::Plane { .. }, FaceCarrier::Plane { .. }) => {
            Ok(ExportCurve::Line(Line(pt3(p_a), pt3(p_b))))
        }
        (
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius,
                ..
            },
            FaceCarrier::Cylinder { .. },
        ) => {
            let ax = normalize(*axis)
                .ok_or_else(|| refusal_unsupported("degenerate cylinder seam axis"))?;
            let sin_col = 1.0e-6; // H-3: dimensionless unit-vector sine collinearity check
            if let Some(d) = normalize(sub(p_b, p_a)) {
                if norm(cross(d, ax)) <= sin_col {
                    return Ok(ExportCurve::Line(Line(pt3(p_a), pt3(p_b))));
                }
            }
            if dot(sub(p_b, p_a), ax).abs() <= tol {
                let c = add(*origin, scale(ax, dot(sub(p_a, *origin), ax)));
                if let Some(oriented_ax) = orient_circle_axis(c, ax, p_a, p_b, None) {
                    if let Some(circle) = circle_curve(c, oriented_ax, *radius, p_a) {
                        return Ok(circle);
                    }
                }
            }
            Err(refusal_unsupported("unrecognized cylinder seam curve"))
        }
        (FaceCarrier::Cone { apex, axis, .. }, FaceCarrier::Cone { .. }) => {
            let ax =
                normalize(*axis).ok_or_else(|| refusal_unsupported("degenerate cone seam axis"))?;
            let sin_col = 1.0e-6; // H-3: dimensionless unit-vector sine collinearity check
            if let (Some(da), Some(db)) = (normalize(sub(p_a, *apex)), normalize(sub(p_b, *apex))) {
                if norm(cross(da, db)) <= sin_col {
                    return Ok(ExportCurve::Line(Line(pt3(p_a), pt3(p_b))));
                }
            }
            if dot(sub(p_b, p_a), ax).abs() <= tol {
                let h = dot(sub(p_a, *apex), ax);
                let c = add(*apex, scale(ax, h));
                let r = norm(sub(p_a, c));
                if let Some(oriented_ax) = orient_circle_axis(c, ax, p_a, p_b, None) {
                    if let Some(circle) = circle_curve(c, oriented_ax, r, p_a) {
                        return Ok(circle);
                    }
                }
            }
            Err(refusal_unsupported("unrecognized cone seam curve"))
        }
        (
            FaceCarrier::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
                ..
            },
            FaceCarrier::Torus { .. },
        ) => {
            let ax = normalize(*axis)
                .ok_or_else(|| refusal_unsupported("degenerate torus seam axis"))?;
            let da = sub(p_a, *center);
            let db = sub(p_b, *center);
            // Constant-latitude parallel circle.
            if (dot(da, ax) - dot(db, ax)).abs() <= tol {
                let c = add(*center, scale(ax, dot(da, ax)));
                let r = norm(sub(p_a, c));
                if let Some(oriented_ax) = orient_circle_axis(c, ax, p_a, p_b, None) {
                    if let Some(circle) = circle_curve(c, oriented_ax, r, p_a) {
                        return Ok(circle);
                    }
                }
            }
            // Constant-longitude meridian circle.
            let rad_a = sub(da, scale(ax, dot(da, ax)));
            let rad_b = sub(db, scale(ax, dot(db, ax)));
            if let Some(ra_dir) = normalize(rad_a) {
                let is_coplanar = norm(cross(ra_dir, rad_b)) <= tol;
                if is_coplanar {
                    let c = add(*center, scale(ra_dir, *major_radius));
                    let mer_ax = cross(ax, ra_dir);
                    if let Some(oriented_ax) = orient_circle_axis(c, mer_ax, p_a, p_b, None) {
                        if let Some(circle) = circle_curve(c, oriented_ax, *minor_radius, p_a) {
                            return Ok(circle);
                        }
                    }
                }
            }
            Err(refusal_unsupported("unrecognized torus seam curve"))
        }
        _ => {
            // Check if chord midpoint lies on both carriers (straight ruling).
            let mid = scale(add(p_a, p_b), 0.5);
            if let (Some((g1, _)), Some((g2, _))) = (
                analytic_implicit(&fi.carrier, mid),
                analytic_implicit(&fj.carrier, mid),
            ) {
                let ruling_tol = 1.0e-8 * scale_ref.max(1.0); // H-3: model-scaled ruling check
                if g1.abs() <= ruling_tol && g2.abs() <= ruling_tol {
                    return Ok(ExportCurve::Line(Line(pt3(p_a), pt3(p_b))));
                }
            }
            Err(refusal_unsupported(
                "2-point curved edge lacks an exact analytic or rational curve carrier",
            ))
        }
    }
}

fn reverse_export_curve(curve: ExportCurve) -> ExportCurve {
    match curve {
        ExportCurve::Line(l) => ExportCurve::Line(Line(l.1, l.0)),
        ExportCurve::Circle {
            center,
            axis,
            x_dir,
            radius,
        } => ExportCurve::Circle {
            center,
            axis: -axis,
            x_dir,
            radius,
        },
        ExportCurve::BSpline(mut c) => {
            c.invert();
            ExportCurve::BSpline(c)
        }
        ExportCurve::Nurbs(mut c) => {
            c.invert();
            ExportCurve::Nurbs(c)
        }
    }
}

/// Replaces `sub_chain` `[v_a, v_{a+1}, ..., v_b]` (or its reverse) in `lp`
/// with `[v_a, v_b]` (or `[v_b, v_a]`).
fn collapse_chain_in_loop(lp: &mut Vec<usize>, sub_chain: &[usize]) {
    let m = sub_chain.len();
    if m < 3 || lp.len() < m {
        return;
    }
    let n = lp.len();
    // Try forward match starting at `pos` (wrapping cyclically).
    for rev in [false, true] {
        for pos in 0..n {
            let matches = (0..m).all(|k| {
                let target = if rev {
                    sub_chain[m - 1 - k]
                } else {
                    sub_chain[k]
                };
                lp[(pos + k) % n] == target
            });
            if matches {
                let mut rotated = Vec::with_capacity(n - (m - 2));
                rotated.push(lp[pos]);
                rotated.push(lp[(pos + m - 1) % n]);
                for offset in m..n {
                    rotated.push(lp[(pos + offset) % n]);
                }
                *lp = rotated;
                return;
            }
        }
    }
}

struct BuiltSolid {
    solid: CompressedSolid<Point3, ExportCurve, ExportSurface>,
    shells: usize,
    faces: usize,
    edges: usize,
    vertices: usize,
}

/// Converts a single [`ResultTable`] into one or more [`CompressedSolid`]s.
fn result_table_to_compressed_solids(table: &ResultTable) -> Result<Vec<BuiltSolid>, Cause> {
    let raw_verts: Vec<[f64; 3]> = table.vertices().iter().map(|v| v.point).collect();
    let faces = table.faces();
    if faces.is_empty() {
        return Err(refusal_not_built("ResultTable contains no faces"));
    }
    let scale_ref = raw_verts
        .iter()
        .flat_map(|p| p.iter())
        .fold(1.0_f64, |acc, c| acc.max(c.abs()));

    // 1. Validate loops and verify closed 2-manifold half-edge pairing.
    let mut half_edge_face: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut adj_edges: BTreeMap<usize, BTreeSet<(usize, usize)>> = BTreeMap::new();
    for (fi, face) in faces.iter().enumerate() {
        for lp in std::iter::once(&face.outer).chain(face.holes.iter()) {
            let n = lp.len();
            if n < 3 {
                return Err(refusal_nonmanifold("face loop has fewer than 3 vertices"));
            }
            for k in 0..n {
                let a = lp[k];
                let b = lp[(k + 1) % n];
                if a == b {
                    return Err(refusal_nonmanifold("face loop contains zero-length edge"));
                }
                if half_edge_face.insert((a, b), fi).is_some() {
                    return Err(refusal_nonmanifold(
                        "non-manifold duplicate directed half-edge",
                    ));
                }
                let key = (a.min(b), a.max(b));
                adj_edges.entry(a).or_default().insert(key);
                adj_edges.entry(b).or_default().insert(key);
            }
        }
    }
    for &(a, b) in half_edge_face.keys() {
        if !half_edge_face.contains_key(&(b, a)) {
            return Err(refusal_nonmanifold("shell has an open boundary edge"));
        }
    }

    // 2. Build working face loops and collapse degree-2 intermediate vertices
    //    along `EdgeCarrier::Polyline` chains into smooth B-spline edges.
    let mut work_outer: Vec<Vec<usize>> = faces.iter().map(|f| f.outer.clone()).collect();
    let mut work_holes: Vec<Vec<Vec<usize>>> = faces.iter().map(|f| f.holes.clone()).collect();
    let mut polyline_runs: BTreeMap<(usize, usize), (Vec<[f64; 3]>, usize, usize)> =
        BTreeMap::new();
    let mut circle_seg_map: BTreeMap<(usize, usize), ([f64; 3], [f64; 3], f64, usize, usize)> =
        BTreeMap::new();
    let mut line_seg_set: BTreeSet<(usize, usize)> = BTreeSet::new();

    for edge in table.logical_edges() {
        match &edge.carrier {
            EdgeCarrier::Line { .. } => {
                for w in edge.chain.windows(2) {
                    line_seg_set.insert((w[0].min(w[1]), w[0].max(w[1])));
                }
            }
            EdgeCarrier::Circle {
                center,
                axis,
                radius,
                ..
            } => {
                for (seg_idx, w) in edge.chain.windows(2).enumerate() {
                    let (a, b) = (w[0], w[1]);
                    let (fl, fr) = edge
                        .segment_faces
                        .get(seg_idx)
                        .copied()
                        .unwrap_or((edge.face_left, edge.face_right));
                    let p_a = *raw_verts
                        .get(a)
                        .ok_or_else(|| refusal_nonmanifold("missing circle edge start vertex"))?;
                    let p_b = *raw_verts
                        .get(b)
                        .ok_or_else(|| refusal_nonmanifold("missing circle edge end vertex"))?;
                    let mid_hint = (edge.chain.len() >= 3)
                        .then(|| {
                            if seg_idx + 2 < edge.chain.len() {
                                raw_verts[edge.chain[seg_idx + 2]]
                            } else {
                                raw_verts[edge.chain[0]]
                            }
                        })
                        .filter(|_| edge.chain.len() == 3);
                    let oriented_ax = orient_circle_axis(*center, *axis, p_a, p_b, mid_hint)
                        .ok_or_else(|| refusal_unsupported("degenerate circle axis"))?;
                    // Store canonical direction a -> b (from edge's face_left traversal).
                    circle_seg_map.insert(
                        (a.min(b), a.max(b)),
                        (*center, oriented_ax, *radius, a, fl.min(fr)),
                    );
                }
            }
            EdgeCarrier::Polyline { .. } => {
                let chain = &edge.chain;
                if chain.len() < 2 {
                    continue;
                }
                // Identify junction indices that must remain vertices in topology.
                let m = chain.len();
                let is_closed = chain[0] == chain[m - 1];
                let mut is_keep = vec![false; m];
                is_keep[0] = true;
                is_keep[m - 1] = true;
                if is_closed && m >= 4 {
                    is_keep[m / 2] = true;
                }
                for idx in 1..m - 1 {
                    let v = chain[idx];
                    let deg = adj_edges.get(&v).map_or(0, BTreeSet::len);
                    let same_pair = edge.segment_faces.get(idx - 1) == edge.segment_faces.get(idx);
                    if deg != 2 || !same_pair {
                        is_keep[idx] = true;
                    }
                }
                // Walk sub-chains between kept vertices.
                let mut start_idx = 0usize;
                while start_idx + 1 < m {
                    let mut end_idx = start_idx + 1;
                    while end_idx < m && !is_keep[end_idx] {
                        end_idx += 1;
                    }
                    let sub_chain = &chain[start_idx..=end_idx];
                    let (fl, fr) = edge
                        .segment_faces
                        .get(start_idx)
                        .copied()
                        .unwrap_or((edge.face_left, edge.face_right));
                    if sub_chain.len() >= 3 {
                        let a = sub_chain[0];
                        let b = sub_chain[sub_chain.len() - 1];
                        let mut pts: Vec<[f64; 3]> =
                            sub_chain.iter().map(|&vi| raw_verts[vi]).collect();
                        let (key, dir_fl, dir_fr) = if a < b {
                            ((a, b), fl, fr)
                        } else {
                            pts.reverse();
                            ((b, a), fr, fl)
                        };
                        collapse_chain_in_loop(&mut work_outer[fl], sub_chain);
                        for h in &mut work_holes[fl] {
                            collapse_chain_in_loop(h, sub_chain);
                        }
                        collapse_chain_in_loop(&mut work_outer[fr], sub_chain);
                        for h in &mut work_holes[fr] {
                            collapse_chain_in_loop(h, sub_chain);
                        }
                        polyline_runs.insert(key, (pts, dir_fl, dir_fr));
                    }
                    start_idx = end_idx;
                }
            }
        }
    }

    // 3. Convert each ResultFace's carrier to ExportSurface.
    let mut export_surfaces: Vec<ExportSurface> = Vec::with_capacity(faces.len());
    for face in faces {
        export_surfaces.push(convert_face_carrier(face, &raw_verts, scale_ref)?);
    }

    // 4. Partition faces into edge-connected closed shells using the post-collapse loops.
    let mut work_he_face: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    fn uf_find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let uf_union = |p: &mut [usize], a: usize, b: usize| {
        let ra = uf_find(p, a);
        let rb = uf_find(p, b);
        if ra != rb {
            p[rb] = ra;
        }
    };

    for fi in 0..faces.len() {
        for lp in std::iter::once(&work_outer[fi]).chain(work_holes[fi].iter()) {
            let n = lp.len();
            if n < 2 {
                return Err(refusal_nonmanifold("collapsed loop has < 2 vertices"));
            }
            for k in 0..n {
                let a = lp[k];
                let b = lp[(k + 1) % n];
                if work_he_face.insert((a, b), fi).is_some() {
                    return Err(refusal_nonmanifold(
                        "duplicate half-edge after chain collapse",
                    ));
                }
                if let Some(&fj) = work_he_face.get(&(b, a)) {
                    uf_union(&mut parent, fi, fj);
                }
            }
        }
    }

    let mut shell_groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for fi in 0..faces.len() {
        let root = uf_find(&mut parent, fi);
        shell_groups.entry(root).or_default().push(fi);
    }

    // 5. Compute signed volume and bbox of each shell to separate disjoint solids vs voids.
    struct ShellInfo {
        face_indices: Vec<usize>,
        signed_vol: f64,
        bbox: [[f64; 3]; 2],
    }

    let mut shell_infos: Vec<ShellInfo> = Vec::with_capacity(shell_groups.len());
    for (_, f_list) in shell_groups {
        let mut vol6 = 0.0_f64;
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for &fi in &f_list {
            for lp in std::iter::once(&work_outer[fi]).chain(work_holes[fi].iter()) {
                for &vi in lp {
                    let p = raw_verts[vi];
                    for c in 0..3 {
                        lo[c] = lo[c].min(p[c]);
                        hi[c] = hi[c].max(p[c]);
                    }
                }
                if let Some(&p0) = lp.first().and_then(|&vi| raw_verts.get(vi)) {
                    for k in 1..lp.len().saturating_sub(1) {
                        let a = raw_verts[lp[k]];
                        let b = raw_verts[lp[k + 1]];
                        vol6 += p0[0] * (a[1] * b[2] - a[2] * b[1])
                            + p0[1] * (a[2] * b[0] - a[0] * b[2])
                            + p0[2] * (a[0] * b[1] - a[1] * b[0]);
                    }
                }
            }
        }
        shell_infos.push(ShellInfo {
            face_indices: f_list,
            signed_vol: vol6 / 6.0,
            bbox: [lo, hi],
        });
    }

    // Build CompressedShell for each shell group.
    let build_compressed_shell =
        |f_list: &[usize]| -> Result<CompressedShell<Point3, ExportCurve, ExportSurface>, Cause> {
            let mut vert_remap: BTreeMap<usize, usize> = BTreeMap::new();
            let mut shell_verts: Vec<Point3> = Vec::new();
            let mut get_v = |raw_v: usize| -> usize {
                if let Some(&idx) = vert_remap.get(&raw_v) {
                    return idx;
                }
                let idx = shell_verts.len();
                shell_verts.push(pt3(raw_verts[raw_v]));
                vert_remap.insert(raw_v, idx);
                idx
            };

            let mut edge_map: BTreeMap<(usize, usize), usize> = BTreeMap::new();
            let mut shell_edges: Vec<CompressedEdge<ExportCurve>> = Vec::new();
            let mut shell_faces: Vec<CompressedFace<ExportSurface>> =
                Vec::with_capacity(f_list.len());

            for &fi in f_list {
                let mut boundaries = Vec::with_capacity(1 + work_holes[fi].len());
                for lp in std::iter::once(&work_outer[fi]).chain(work_holes[fi].iter()) {
                    let n = lp.len();
                    let mut wire = Vec::with_capacity(n);
                    for k in 0..n {
                        let a = lp[k];
                        let b = lp[(k + 1) % n];
                        let (u, v, forward) = if a < b { (a, b, true) } else { (b, a, false) };
                        let ei = if let Some(&existing) = edge_map.get(&(u, v)) {
                            existing
                        } else {
                            let fj = *work_he_face
                                .get(&(b, a))
                                .ok_or_else(|| refusal_nonmanifold("missing twin face for edge"))?;
                            let (fl, fr) = if a < b { (fi, fj) } else { (fj, fi) };
                            let curve = if let Some((pts, dfl, dfr)) = polyline_runs.get(&(u, v)) {
                                interpolate_bspline_curve(
                                    pts,
                                    &faces[*dfl].carrier,
                                    &faces[*dfr].carrier,
                                    scale_ref,
                                )?
                            } else if let Some(&(center, axis, radius, start_v, _)) =
                                circle_seg_map.get(&(u, v))
                            {
                                let mut ax = axis;
                                if start_v != u {
                                    ax = neg(ax);
                                }
                                circle_curve(center, ax, radius, raw_verts[u]).ok_or_else(|| {
                                    refusal_unsupported("degenerate circle edge carrier")
                                })?
                            } else if line_seg_set.contains(&(u, v)) {
                                ExportCurve::Line(Line(pt3(raw_verts[u]), pt3(raw_verts[v])))
                            } else {
                                infer_seam_edge_curve(
                                    u, v, &faces[fl], &faces[fr], &raw_verts, scale_ref,
                                )?
                            };
                            let idx = shell_edges.len();
                            let vu = get_v(u);
                            let vv = get_v(v);
                            shell_edges.push(CompressedEdge {
                                vertices: (vu, vv),
                                curve,
                            });
                            edge_map.insert((u, v), idx);
                            idx
                        };
                        wire.push(CompressedEdgeIndex {
                            index: ei,
                            orientation: forward,
                        });
                    }
                    boundaries.push(wire);
                }
                shell_faces.push(CompressedFace {
                    surface: export_surfaces[fi].clone(),
                    boundaries,
                    orientation: true,
                    provenance: Default::default(),
                });
            }

            Ok(CompressedShell {
                vertices: shell_verts,
                edges: shell_edges,
                faces: shell_faces,
                source_geometric_uncertainty: None,
            })
        };

    // Group negative-volume void shells with their smallest enclosing positive-volume outer shell.
    let mut pos_indices: Vec<usize> = Vec::new();
    let mut neg_indices: Vec<usize> = Vec::new();
    for (idx, info) in shell_infos.iter().enumerate() {
        if info.signed_vol >= 0.0 {
            pos_indices.push(idx);
        } else {
            neg_indices.push(idx);
        }
    }
    if pos_indices.is_empty() {
        return Err(refusal_nonmanifold(
            "realized solid has no positive-volume outer shell",
        ));
    }

    let mut solid_shells: Vec<Vec<usize>> = pos_indices.iter().map(|&idx| vec![idx]).collect();
    let box_tol = 1.0e-6 * scale_ref.max(1.0); // H-3: model-scaled void-enclosure bbox slack
    for neg_idx in neg_indices {
        let nb = shell_infos[neg_idx].bbox;
        let host = pos_indices
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, pi)| {
                let pb = shell_infos[pi].bbox;
                (0..3).all(|c| pb[0][c] <= nb[0][c] + box_tol && pb[1][c] >= nb[1][c] - box_tol)
            })
            .min_by(|&(_, a), &(_, b)| {
                shell_infos[a]
                    .signed_vol
                    .total_cmp(&shell_infos[b].signed_vol)
            })
            .map(|(pos_slot, _)| pos_slot)
            .ok_or_else(|| {
                refusal_nonmanifold("void shell is not enclosed by any positive-volume outer shell")
            })?;
        solid_shells[host].push(neg_idx);
    }

    let mut out = Vec::with_capacity(solid_shells.len());
    for group in solid_shells {
        let mut boundaries = Vec::with_capacity(group.len());
        let mut n_faces = 0usize;
        let mut n_edges = 0usize;
        let mut n_verts = 0usize;
        for shell_idx in group {
            let cs = build_compressed_shell(&shell_infos[shell_idx].face_indices)?;
            n_faces += cs.faces.len();
            n_edges += cs.edges.len();
            n_verts += cs.vertices.len();
            boundaries.push(cs);
        }
        let n_shells = boundaries.len();
        out.push(BuiltSolid {
            solid: CompressedSolid { boundaries },
            shells: n_shells,
            faces: n_faces,
            edges: n_edges,
            vertices: n_verts,
        });
    }

    Ok(out)
}

/// Serializes a slice of realized `(node, realized, label)` tuples into an ISO 10303-21 AP214/AP242 STEP string.
fn members_to_step_string<'a>(
    root_node: NodeId,
    members: &[(
        NodeId,
        &'a truck_shapeops::boolean::nary::Realized,
        Option<&'a str>,
    )],
    schema: StepSchema,
) -> Result<(String, StepExportReport), Refusal> {
    stage_run(
        Stage::R9,
        &root_node,
        &(),
        |_| {
            if members.is_empty() {
                return Err(refusal_not_built("cannot export an empty SolidSet to STEP"));
            }
            let mut all_solids: Vec<BuiltSolid> = Vec::new();
            let mut total_vol = 0.0;
            let mut total_area = 0.0;
            let mut product_name = String::from("truck123d_solid");
            for (mi, (_, realized, label)) in members.iter().enumerate() {
                if mi == 0 {
                    if let Some(lbl) = label.filter(|s| !s.is_empty()) {
                        product_name = lbl.replace('\'', "''");
                    }
                }
                let table = realized.result_table().ok_or_else(|| {
                    refusal_not_built(
                        "realized member carries no ResultTable for exact STEP export",
                    )
                })?;
                let (vol, area) = table.exact_volume_and_area();
                total_vol += vol;
                total_area += area;
                all_solids.extend(result_table_to_compressed_solids(table)?);
            }
            if all_solids.is_empty() {
                return Err(refusal_not_built("no solids produced for STEP export"));
            }

            let mut shells = 0usize;
            let mut faces = 0usize;
            let mut edges = 0usize;
            let mut vertices = 0usize;
            let mut models = Vec::with_capacity(all_solids.len());
            for b in &all_solids {
                shells += b.shells;
                faces += b.faces;
                edges += b.edges;
                vertices += b.vertices;
                models.push(StepModel::from(&b.solid).with_outer_bound(true));
            }

            let attrs = PartAttrs {
                id: product_name.clone(),
                name: product_name,
                description: "truck123d exact B-rep export".to_string(),
            };
            let design = StepDesign::from_models(models, attrs);
            let header = StepHeaderDescriptor {
                file_name: "export.step".to_string(),
                organization_system: "truck123d".to_string(),
                ..Default::default()
            };
            let step = StepDisplay::with_schema(header, schema, design).to_string();
            let bytes = step.len();
            let report = StepExportReport {
                schema: schema_label(schema).to_string(),
                solids: all_solids.len(),
                shells,
                faces,
                edges,
                vertices,
                volume: total_vol,
                area: total_area,
                bytes,
            };
            Ok((step, report))
        },
        |_, _| ClaimVerdict::Proven(()),
    )
}

/// Test-only helper to serialize a single [`truck_shapeops::boolean::nary::Realized`] directly.
#[cfg(feature = "test-internals")]
pub fn realized_to_step_string(
    node: NodeId,
    realized: &truck_shapeops::boolean::nary::Realized,
    schema: StepSchema,
) -> Result<(String, StepExportReport), Refusal> {
    members_to_step_string(node, &[(node, realized, None)], schema)
}

/// Serializes a realized [`SolidSet`] into an ISO 10303-21 AP214/AP242 STEP string.
pub fn solid_set_to_step_string(
    set: &SolidSet,
    schema: StepSchema,
) -> Result<(String, StepExportReport), Refusal> {
    let root_node = set
        .members()
        .first()
        .map(|m| m.node())
        .unwrap_or_else(|| NodeId::new([0; 32]));
    let members: Vec<_> = set
        .members()
        .iter()
        .map(|m| (m.node(), m.realized(), m.label()))
        .collect();
    members_to_step_string(root_node, &members, schema)
}

/// Writes a realized [`SolidSet`] as an AP214/AP242 STEP file to `path`.
pub fn write_solid_set_step(
    set: &SolidSet,
    path: &str,
    schema: StepSchema,
) -> Result<Result<StepExportReport, String>, Refusal> {
    let (step, report) = solid_set_to_step_string(set, schema)?;
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                return Ok(Err(format!(
                    "failed to create STEP parent directory {}: {e}",
                    parent.display()
                )));
            }
        }
    }
    match std::fs::write(path, step.as_bytes()) {
        Ok(()) => Ok(Ok(report)),
        Err(e) => Ok(Err(format!("failed to write STEP {path}: {e}"))),
    }
}
