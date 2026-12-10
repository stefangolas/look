#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::wildcard_enum_match_arm)]

//! STEP AP214 / AP242 B-rep export from realized [`SolidSet`]s.
//!
//! Serializes every realized member's [`ResultTable`] onto
//! `truck-stepio::out` (`MANIFOLD_SOLID_BREP` / `BREP_WITH_VOIDS`,
//! `CLOSED_SHELL`, `FACE_SURFACE`, `FACE_OUTER_BOUND` / `FACE_BOUND`,
//! `EDGE_CURVE`, `VERTEX_POINT`). Analytic surface carriers (`PLANE`,
//! `CYLINDRICAL_SURFACE`, `CONICAL_SURFACE`, `SPHERICAL_SURFACE`,
//! `TOROIDAL_SURFACE`), `RationalNet` patches, and analytic/rational edge
//! curves (`LINE`, `CIRCLE`, `RationalNet` iso-curves) are serialized directly
//! without tessellation. Curved-curved intersection trace edges without an
//! exact analytic or rational curve carrier are interpolated as cubic B-splines
//! through the trace points (typically within `~10^-9` of model size).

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

/// Model-scaled and dimensionless tolerances for STEP B-rep export.
///
/// All length tolerances scale homogeneously with `scale_ref` (no `.max(1.0)`
/// clamping) so sub-unit (e.g. `10^-3`) and large-scale models behave uniformly.
#[derive(Clone, Copy, Debug)]
struct StepExportTol {
    apex_offset: f64,
    newton_residual: f64,
    ray_converge: f64,
    proj_residual: f64,
    max_proj_step: f64,
    carrier_parity: f64,
    dedup: f64,
    collinear: f64,
    refine_mid: f64,
    ruling: f64,
    box_slack: f64,
    boundary_band: f64,
    ray_hit_dedup: f64,
    net_invert: f64,
}

impl StepExportTol {
    const MIN_SCALE: f64 = 1.0e-12; // H-3: non-zero model scale floor
    const MIN_NORM: f64 = 1.0e-15; // H-3: dimensionless unit-vector norm guard
    const MIN_UV_AREA: f64 = 1.0e-15; // H-3: dimensionless [0,1]^2 UV chart area guard
    const WEIGHT_UNIFORM_REL: f64 = 1.0e-12; // H-3: dimensionless weight uniformity ratio
    const DET_MIN: f64 = 1.0e-10; // H-3: unit-normal Gram determinant singularity guard
    const KNOT_SPAN: f64 = 1.0e-12; // H-3: dimensionless knot-domain boundary tolerance
    const KNOT_MATCH: f64 = 1.0e-13; // H-3: dimensionless knot multiplicity match
    const UV_ISO: f64 = 1.0e-9; // H-3: normalized [0,1]^2 iso-curve constant coord tol
    const UV_SPAN_MIN: f64 = 1.0e-11; // H-3: normalized [0,1]^2 iso-curve minimum span
    const SIN_ORIENT_MIN: f64 = 1.0e-12; // H-3: dimensionless sine orientation threshold
    const MIN_PIVOT: f64 = 1.0e-14; // H-3: dimensionless basis matrix pivot guard
    const SIN_COLLINEAR: f64 = 1.0e-6; // H-3: dimensionless unit-vector sine collinearity
    const COS_PARALLEL_MIN: f64 = 1.0 - 1.0e-7; // H-3: dimensionless unit-normal cosine check
    const HALF_ANGLE_TOL: f64 = 1.0e-9; // H-3: dimensionless cone half-angle parity (rad)
    const GRAZING_SIN: f64 = 1.0e-5; // H-3: dimensionless grazing-ray sine threshold
    const UV_TRIM_SLACK: f64 = 1.0e-9; // H-3: normalized [0,1]^2 UV trim edge slack
    const UV_CONTAIN_MARGIN: f64 = 1.0e-6; // H-3: normalized [0,1]^2 Newton bound margin
    const SCANLINE_MIN_FRAC: f64 = 1.0e-12; // H-3: dimensionless scanline span fraction
    const STEREO_POLE_MIN: f64 = 1.0e-6; // H-3: dimensionless stereographic antipode guard

    fn from_scale(scale_ref: f64) -> Self {
        let s = if scale_ref.is_finite() && scale_ref > Self::MIN_SCALE {
            scale_ref
        } else {
            Self::MIN_SCALE
        };
        Self {
            apex_offset: 1.0e-6 * s,      // H-3: model-scaled cone apex offset threshold
            newton_residual: 1.0e-12 * s, // H-3: model-scaled Newton residual
            ray_converge: 1.0e-10 * s,    // H-3: model-scaled ray-surface convergence
            proj_residual: 1.0e-9 * s,    // H-3: model-scaled intersection projection residual
            max_proj_step: 0.5 * s,
            carrier_parity: 1.0e-5 * s, // H-3: model-scaled carrier/endpoint parity
            dedup: 1.0e-12 * s,         // H-3: model-scaled vertex deduplication
            collinear: 1.0e-8 * s,      // H-3: model-scaled collinearity threshold
            refine_mid: 1.0e-9 * s,     // H-3: model-scaled chord sag refinement
            ruling: 1.0e-8 * s,         // H-3: model-scaled straight-ruling check
            box_slack: 1.0e-6 * s,      // H-3: model-scaled AABB enclosure slack
            boundary_band: 1.0e-7 * s,  // H-3: model-scaled shell boundary band
            ray_hit_dedup: 1.0e-7 * s,  // H-3: model-scaled ray-hit deduplication
            net_invert: 1.0e-4 * s,     // H-3: model-scaled RationalNet UV inversion
        }
    }

    #[inline]
    fn weight_uniform_tol(w0: f64) -> f64 {
        Self::WEIGHT_UNIFORM_REL * w0.abs().max(1.0)
    }
}

#[inline]
fn normalize(a: [f64; 3]) -> Option<[f64; 3]> {
    let n = norm(a);
    (n > StepExportTol::MIN_NORM && n.is_finite()).then(|| scale(a, 1.0 / n))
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

/// STEP surface representation emitted for a realized [`ResultFace`].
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

/// STEP 3D curve representation emitted for an edge.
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
    if uv_area.abs() <= StepExportTol::MIN_UV_AREA {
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
    let w_tol = StepExportTol::weight_uniform_tol(w0);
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
    tol: &StepExportTol,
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
            let (origin, ref_radius) = if h_min.is_finite() && h_min > tol.apex_offset {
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
            "faceted face carrier cannot be exported as STEP B-rep",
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

fn closest_uv_on_net(net: &RationalNet, target: [f64; 3], tol: &StepExportTol) -> Option<[f64; 2]> {
    const GRID: usize = 6;
    let mut best_uv = [0.5, 0.5];
    let mut best_d2 = f64::INFINITY;
    for iu in 0..=GRID {
        let u = iu as f64 / GRID as f64;
        for iv in 0..=GRID {
            let v = iv as f64 / GRID as f64;
            if let Some(p) = net.eval_uv([u, v]) {
                let d = sub(p, target);
                let d2 = dot(d, d);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_uv = [u, v];
                }
            }
        }
    }
    let mut uv = best_uv;
    let eps = tol.newton_residual;
    for _ in 0..12 {
        let (p, du, dv) = net.eval_jet_uv(uv)?;
        let r = sub(p, target);
        if norm(r) <= eps {
            break;
        }
        let j00 = dot(du, du);
        let j01 = dot(du, dv);
        let j11 = dot(dv, dv);
        let det = j00 * j11 - j01 * j01;
        if !det.is_finite() || det.abs() <= StepExportTol::MIN_NORM * j00 * j11 {
            break;
        }
        let b0 = -dot(du, r);
        let b1 = -dot(dv, r);
        let step_u = (j11 * b0 - j01 * b1) / det;
        let step_v = (-j01 * b0 + j00 * b1) / det;
        uv[0] = (uv[0] + step_u).clamp(0.0, 1.0);
        uv[1] = (uv[1] + step_v).clamp(0.0, 1.0);
    }
    Some(uv)
}

fn surface_implicit(
    carrier: &FaceCarrier,
    p: [f64; 3],
    tol: &StepExportTol,
) -> Option<(f64, [f64; 3])> {
    if let Some(analytic) = analytic_implicit(carrier, p) {
        return Some(analytic);
    }
    let net = carrier.rational_net()?;
    let uv = closest_uv_on_net(net, p, tol)?;
    let (q, su, sv) = net.eval_jet_uv(uv)?;
    let n = normalize(cross(su, sv))?;
    Some((dot(sub(p, q), n), n))
}

fn project_onto_intersection(
    mut p: [f64; 3],
    c1: &FaceCarrier,
    c2: &FaceCarrier,
    tol: &StepExportTol,
) -> Option<[f64; 3]> {
    let orig = p;
    for _ in 0..8 {
        let (g1, n1) = surface_implicit(c1, p, tol)?;
        let (g2, n2) = surface_implicit(c2, p, tol)?;
        if g1.abs() <= tol.newton_residual && g2.abs() <= tol.newton_residual {
            return Some(p);
        }
        let a11 = dot(n1, n1);
        let a12 = dot(n1, n2);
        let a22 = dot(n2, n2);
        let det = a11 * a22 - a12 * a12;
        if det <= StepExportTol::DET_MIN {
            return None;
        }
        let l1 = (a22 * g1 - a12 * g2) / det;
        let l2 = (-a12 * g1 + a11 * g2) / det;
        p = sub(p, add(scale(n1, l1), scale(n2, l2)));
    }
    let (g1, _) = surface_implicit(c1, p, tol)?;
    let (g2, _) = surface_implicit(c2, p, tol)?;
    if g1.abs() <= tol.proj_residual
        && g2.abs() <= tol.proj_residual
        && norm(sub(p, orig)) <= tol.max_proj_step
    {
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
    if hi - lo <= StepExportTol::KNOT_SPAN {
        return None;
    }

    if lo > t_min + StepExportTol::KNOT_SPAN {
        let mult = knots
            .iter()
            .filter(|&&k| (k - lo).abs() <= StepExportTol::KNOT_MATCH)
            .count();
        for _ in mult..=p {
            boehm_insert_1d(&mut knots, &mut ctrl, p, lo);
        }
    }
    if hi < t_max - StepExportTol::KNOT_SPAN {
        let mult = knots
            .iter()
            .filter(|&&k| (k - hi).abs() <= StepExportTol::KNOT_MATCH)
            .count();
        for _ in mult..=p {
            boehm_insert_1d(&mut knots, &mut ctrl, p, hi);
        }
    }

    let n = ctrl.len();
    let start_knot = if lo <= t_min + StepExportTol::KNOT_SPAN {
        0
    } else {
        knots
            .iter()
            .position(|&k| k >= lo - StepExportTol::KNOT_MATCH)?
    };
    let end_knot = if hi >= t_max - StepExportTol::KNOT_SPAN {
        knots.len() - 1
    } else {
        knots
            .iter()
            .rposition(|&k| k <= hi + StepExportTol::KNOT_MATCH)?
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
    let w_tol = StepExportTol::weight_uniform_tol(w0);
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
    tol: &StepExportTol,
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

    let curve = if (ua[0] - ub[0]).abs() <= StepExportTol::UV_ISO
        && (ua[1] - ub[1]).abs() > StepExportTol::UV_SPAN_MIN
    {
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
    } else if (ua[1] - ub[1]).abs() <= StepExportTol::UV_ISO
        && (ua[0] - ub[0]).abs() > StepExportTol::UV_SPAN_MIN
    {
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
    if (front - pt3(p_a)).magnitude() <= tol.carrier_parity
        && (back - pt3(p_b)).magnitude() <= tol.carrier_parity
    {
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
    let ra = sub(p_a, center);
    if let Some(pm) = p_mid_hint {
        let rm = sub(pm, center);
        let c = dot(cross(ra, rm), ax);
        if c.abs() > StepExportTol::SIN_ORIENT_MIN * norm(ra) * norm(rm) {
            return Some(if c < 0.0 { neg(ax) } else { ax });
        }
    }
    let rb = sub(p_b, center);
    let c = dot(cross(ra, rb), ax);
    if c.abs() > StepExportTol::SIN_ORIENT_MIN * norm(ra) * norm(rb) {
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
        if !max_val.is_finite() || max_val <= StepExportTol::MIN_PIVOT {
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
    tol: &StepExportTol,
) -> Result<ExportCurve, Cause> {
    let mut pts: Vec<[f64; 3]> = Vec::with_capacity(raw_pts.len());
    for &p in raw_pts {
        if pts
            .last()
            .is_none_or(|&prev| norm(sub(p, prev)) > tol.dedup)
        {
            pts.push(p);
        }
    }
    if pts.len() < 2 {
        return Err(refusal_unsupported("degenerate edge curve with < 2 points"));
    }

    // Refine coarse trace chords (including 2-point curved sub-chains) onto the
    // exact surface intersection before testing linearity/collinearity.
    for _ in 0..4 {
        if pts.len() >= 24 {
            break;
        }
        let mut added = false;
        let mut refined = Vec::with_capacity(pts.len() * 2);
        for w in pts.windows(2) {
            refined.push(w[0]);
            let mid = scale(add(w[0], w[1]), 0.5);
            if let Some(proj) = project_onto_intersection(mid, c_left, c_right, tol) {
                if norm(sub(proj, mid)) > tol.refine_mid
                    && norm(sub(proj, w[0])) > tol.dedup
                    && norm(sub(proj, w[1])) > tol.dedup
                {
                    refined.push(proj);
                    added = true;
                }
            }
        }
        if let Some(&last) = pts.last() {
            refined.push(last);
        }
        pts = refined;
        if !added {
            break;
        }
    }

    if pts.len() == 2 {
        return Ok(ExportCurve::Line(Line(pt3(pts[0]), pt3(pts[1]))));
    }
    if points_collinear(&pts, tol.collinear) {
        return Ok(ExportCurve::Line(Line(
            pt3(pts[0]),
            pt3(pts[pts.len() - 1]),
        )));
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
    tol: &StepExportTol,
) -> Result<ExportCurve, Cause> {
    let p_a = *verts
        .get(u)
        .ok_or_else(|| refusal_unsupported("missing edge start vertex"))?;
    let p_b = *verts
        .get(v)
        .ok_or_else(|| refusal_unsupported("missing edge end vertex"))?;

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
        if norm(sub(*c1, *c2)) <= tol.carrier_parity && (r1 - r2).abs() <= tol.carrier_parity {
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
                            Some(norm(sub(mid, gc_mid)) <= tol.carrier_parity)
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
                    if points_collinear(&[p_a, mid, p_b], tol.ruling) {
                        return Ok(ExportCurve::Line(Line(pt3(p_a), pt3(p_b))));
                    }
                }
                if let Some(curve) = try_extract_net_iso_curve(net, s_uv, e_uv, pa, pb, tol) {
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
        ) => {
            let ax = normalize(*a1)
                .ok_or_else(|| refusal_unsupported("degenerate cylinder seam axis"))?;
            let ax2 = normalize(*a2)
                .ok_or_else(|| refusal_unsupported("degenerate cylinder seam axis"))?;
            let rel = sub(*o2, *o1);
            let perp = sub(rel, scale(ax, dot(rel, ax)));
            let same_cyl = dot(ax, ax2).abs() >= StepExportTol::COS_PARALLEL_MIN
                && (r1 - r2).abs() <= tol.carrier_parity
                && norm(perp) <= tol.carrier_parity;
            if same_cyl {
                if let Some(d) = normalize(sub(p_b, p_a)) {
                    if norm(cross(d, ax)) <= StepExportTol::SIN_COLLINEAR {
                        return Ok(ExportCurve::Line(Line(pt3(p_a), pt3(p_b))));
                    }
                }
                if dot(sub(p_b, p_a), ax).abs() <= tol.carrier_parity {
                    let c = add(*o1, scale(ax, dot(sub(p_a, *o1), ax)));
                    if let Some(oriented_ax) = orient_circle_axis(c, ax, p_a, p_b, None) {
                        if let Some(circle) = circle_curve(c, oriented_ax, *r1, p_a) {
                            return Ok(circle);
                        }
                    }
                }
            }
            Err(refusal_unsupported("unrecognized cylinder seam curve"))
        }
        (
            FaceCarrier::Cone {
                apex: ap1,
                axis: a1,
                half_angle: h1,
                ..
            },
            FaceCarrier::Cone {
                apex: ap2,
                axis: a2,
                half_angle: h2,
                ..
            },
        ) => {
            let ax =
                normalize(*a1).ok_or_else(|| refusal_unsupported("degenerate cone seam axis"))?;
            let ax2 =
                normalize(*a2).ok_or_else(|| refusal_unsupported("degenerate cone seam axis"))?;
            let same_cone = (h1 - h2).abs() <= StepExportTol::HALF_ANGLE_TOL
                && dot(ax, ax2).abs() >= StepExportTol::COS_PARALLEL_MIN
                && norm(sub(*ap2, *ap1)) <= tol.carrier_parity;
            if same_cone {
                if let (Some(da), Some(db)) = (normalize(sub(p_a, *ap1)), normalize(sub(p_b, *ap1)))
                {
                    if norm(cross(da, db)) <= StepExportTol::SIN_COLLINEAR {
                        return Ok(ExportCurve::Line(Line(pt3(p_a), pt3(p_b))));
                    }
                }
                if dot(sub(p_b, p_a), ax).abs() <= tol.carrier_parity {
                    let h = dot(sub(p_a, *ap1), ax);
                    let c = add(*ap1, scale(ax, h));
                    let r = norm(sub(p_a, c));
                    if let Some(oriented_ax) = orient_circle_axis(c, ax, p_a, p_b, None) {
                        if let Some(circle) = circle_curve(c, oriented_ax, r, p_a) {
                            return Ok(circle);
                        }
                    }
                }
            }
            Err(refusal_unsupported("unrecognized cone seam curve"))
        }
        (
            FaceCarrier::Torus {
                center: c1,
                axis: a1,
                major_radius: maj1,
                minor_radius: min1,
                ..
            },
            FaceCarrier::Torus {
                center: c2,
                axis: a2,
                major_radius: maj2,
                minor_radius: min2,
                ..
            },
        ) => {
            let ax =
                normalize(*a1).ok_or_else(|| refusal_unsupported("degenerate torus seam axis"))?;
            let ax2 =
                normalize(*a2).ok_or_else(|| refusal_unsupported("degenerate torus seam axis"))?;
            let same_torus = (maj1 - maj2).abs() <= tol.carrier_parity
                && (min1 - min2).abs() <= tol.carrier_parity
                && dot(ax, ax2).abs() >= StepExportTol::COS_PARALLEL_MIN
                && norm(sub(*c2, *c1)) <= tol.carrier_parity;
            if same_torus {
                let da = sub(p_a, *c1);
                let db = sub(p_b, *c1);
                // Constant-latitude parallel circle.
                if (dot(da, ax) - dot(db, ax)).abs() <= tol.carrier_parity {
                    let c = add(*c1, scale(ax, dot(da, ax)));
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
                    let is_coplanar = norm(cross(ra_dir, rad_b)) <= tol.carrier_parity;
                    if is_coplanar {
                        let c = add(*c1, scale(ra_dir, *maj1));
                        let mer_ax = cross(ax, ra_dir);
                        if let Some(oriented_ax) = orient_circle_axis(c, mer_ax, p_a, p_b, None) {
                            if let Some(circle) = circle_curve(c, oriented_ax, *min1, p_a) {
                                return Ok(circle);
                            }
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
                surface_implicit(&fi.carrier, mid, tol),
                surface_implicit(&fj.carrier, mid, tol),
            ) {
                if g1.abs() <= tol.ruling && g2.abs() <= tol.ruling {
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

struct PlaneTrim {
    origin: [f64; 3],
    normal: [f64; 3],
    u_axis: [f64; 3],
    v_axis: [f64; 3],
    outer: Vec<[f64; 2]>,
    holes: Vec<Vec<[f64; 2]>>,
}

struct NetChart {
    samples: Vec<([f64; 2], [f64; 3])>,
    sag: f64,
    outer_uv: Vec<[f64; 2]>,
    hole_uvs: Vec<Vec<[f64; 2]>>,
}

struct ShellFaceData {
    face_idx: usize,
    bbox: Option<([f64; 3], [f64; 3])>,
    plane: Option<PlaneTrim>,
    chart: Option<NetChart>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShellPointClass {
    Inside,
    Outside,
    OnBoundary,
    Indeterminate,
}

const CONTAINMENT_RAYS: [[f64; 3]; 5] = [
    [0.9213, 0.3374, 0.1931],
    [0.2517, 0.8869, 0.3874],
    [0.3592, 0.1491, 0.9213],
    [0.618_033_988_7, 0.5312, 0.5794],
    [0.414_213_562_4, 0.732_050_807_6, 0.5409],
];

fn ray_box_hits(
    origin: [f64; 3],
    d: [f64; 3],
    lo: [f64; 3],
    hi: [f64; 3],
    pad: f64,
) -> Option<f64> {
    let mut t0 = 0.0_f64;
    let mut t1 = f64::INFINITY;
    for k in 0..3 {
        let a = lo[k] - pad;
        let b = hi[k] + pad;
        if d[k].abs() < f64::MIN_POSITIVE {
            if origin[k] < a || origin[k] > b {
                return None;
            }
            continue;
        }
        let mut ta = (a - origin[k]) / d[k];
        let mut tb = (b - origin[k]) / d[k];
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb);
    }
    (t0 <= t1).then_some(t1)
}

fn point_segment_dist_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let denom = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if denom > 0.0 {
        ((ap[0] * ab[0] + ap[1] * ab[1]) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = ap[0] - t * ab[0];
    let dy = ap[1] - t * ab[1];
    (dx * dx + dy * dy).sqrt()
}

fn min_edge_dist_2d_rings(p: [f64; 2], outer: &[[f64; 2]], holes: &[Vec<[f64; 2]>]) -> f64 {
    let mut best = f64::INFINITY;
    for ring in std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)) {
        let n = ring.len();
        for k in 0..n {
            best = best.min(point_segment_dist_2d(p, ring[k], ring[(k + 1) % n]));
        }
    }
    best
}

fn point_in_2d_rings(p: [f64; 2], outer: &[[f64; 2]], holes: &[Vec<[f64; 2]>]) -> bool {
    let mut inside = false;
    for ring in std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)) {
        let n = ring.len();
        for k in 0..n {
            let a = ring[k];
            let b = ring[(k + 1) % n];
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x_int = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if p[0] < x_int {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

fn interior_point_in_2d_rings(outer: &[[f64; 2]], holes: &[Vec<[f64; 2]>]) -> Option<[f64; 2]> {
    let mut vs: Vec<f64> = Vec::new();
    for ring in std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)) {
        for p in ring {
            if p[1].is_finite() {
                vs.push(p[1]);
            }
        }
    }
    if vs.len() < 3 {
        return None;
    }
    vs.sort_by(f64::total_cmp);
    let v_span = vs.last().copied()? - vs.first().copied()?;
    if !(v_span > 0.0 && v_span.is_finite()) {
        return None;
    }
    let mut best_score = 0.0_f64;
    let mut best_pt: Option<[f64; 2]> = None;
    for w in vs.windows(2) {
        let dv = w[1] - w[0];
        if dv <= StepExportTol::SCANLINE_MIN_FRAC * v_span {
            continue;
        }
        let v_mid = 0.5 * (w[0] + w[1]);
        let mut xs: Vec<f64> = Vec::new();
        for ring in std::iter::once(outer).chain(holes.iter().map(Vec::as_slice)) {
            let n = ring.len();
            for k in 0..n {
                let a = ring[k];
                let b = ring[(k + 1) % n];
                if (a[1] > v_mid) != (b[1] > v_mid) {
                    xs.push(a[0] + (v_mid - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for pair in xs.chunks_exact(2) {
            let du = pair[1] - pair[0];
            let score = du.min(dv);
            if score > best_score {
                best_score = score;
                best_pt = Some([0.5 * (pair[0] + pair[1]), v_mid]);
            }
        }
    }
    best_pt
}

fn resolve_hole_uvs(
    net: &RationalNet,
    holes_3d: &[Vec<usize>],
    hole_uvs_hint: &[Vec<[f64; 2]>],
    raw_verts: &[[f64; 3]],
    tol: &StepExportTol,
) -> Vec<Vec<[f64; 2]>> {
    if hole_uvs_hint.len() == holes_3d.len() {
        return hole_uvs_hint.to_vec();
    }
    holes_3d
        .iter()
        .filter_map(|ring| {
            let mut uv_ring = Vec::with_capacity(ring.len());
            for &vi in ring {
                let p = *raw_verts.get(vi)?;
                let uv = closest_uv_on_net(net, p, tol)?;
                let q = net.eval_uv(uv)?;
                if norm(sub(q, p)) > tol.net_invert {
                    return None;
                }
                uv_ring.push(uv);
            }
            Some(uv_ring)
        })
        .collect()
}

fn build_net_chart(
    net: &RationalNet,
    holes_3d: &[Vec<usize>],
    hole_uvs_hint: &[Vec<[f64; 2]>],
    raw_verts: &[[f64; 3]],
    tol: &StepExportTol,
) -> NetChart {
    const N: usize = 16;
    let mut samples = Vec::with_capacity((N + 1) * (N + 1));
    for i in 0..=N {
        let u = i as f64 / N as f64;
        for j in 0..=N {
            let v = j as f64 / N as f64;
            let p = net.eval_uv([u, v]).unwrap_or([0.0; 3]);
            samples.push(([u, v], p));
        }
    }
    let mut sag = 0.0_f64;
    for i in 0..N {
        for j in 0..N {
            let corner = |a: usize, b: usize| samples[a * (N + 1) + b].1;
            let (p00, p01, p10, p11) = (
                corner(i, j),
                corner(i, j + 1),
                corner(i + 1, j),
                corner(i + 1, j + 1),
            );
            let mean = [
                0.25 * (p00[0] + p01[0] + p10[0] + p11[0]),
                0.25 * (p00[1] + p01[1] + p10[1] + p11[1]),
                0.25 * (p00[2] + p01[2] + p10[2] + p11[2]),
            ];
            if let Some(c) = net.eval_uv([(i as f64 + 0.5) / N as f64, (j as f64 + 0.5) / N as f64])
            {
                sag = sag.max(norm(sub(c, mean)));
            }
        }
    }
    let hole_uvs = resolve_hole_uvs(net, holes_3d, hole_uvs_hint, raw_verts, tol);
    NetChart {
        samples,
        sag: 2.0 * sag + tol.proj_residual,
        outer_uv: net.trim_uv(),
        hole_uvs,
    }
}

fn build_shell_face_data(
    f_list: &[usize],
    faces: &[ResultFace],
    boundary_faces: &[truck_shapeops::boolean::nary::LeafFace],
    raw_verts: &[[f64; 3]],
    tol: &StepExportTol,
) -> Vec<ShellFaceData> {
    f_list
        .iter()
        .map(|&fi| {
            let face = &faces[fi];
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            let mut grow = |p: [f64; 3]| {
                for c in 0..3 {
                    lo[c] = lo[c].min(p[c]);
                    hi[c] = hi[c].max(p[c]);
                }
            };
            for &vi in face.outer.iter().chain(face.holes.iter().flatten()) {
                if let Some(&p) = raw_verts.get(vi) {
                    grow(p);
                }
            }
            let net_opt = face.carrier.rational_net();
            if let Some(net) = net_opt {
                for &cp in net.points() {
                    grow(cp);
                }
            } else if let FaceCarrier::Sphere { center, radius, .. } = &face.carrier {
                grow([center[0] - radius, center[1] - radius, center[2] - radius]);
                grow([center[0] + radius, center[1] + radius, center[2] + radius]);
            }
            let has_finite_bbox = matches!(
                face.carrier,
                FaceCarrier::Plane { .. } | FaceCarrier::Sphere { .. }
            ) || net_opt.is_some();
            let bbox = (has_finite_bbox && lo[0].is_finite()).then_some((lo, hi));

            let plane = if let FaceCarrier::Plane {
                origin,
                normal,
                u_axis,
                ..
            } = &face.carrier
            {
                normalize(*normal).and_then(|n| {
                    let u_ax = orthogonal_x_dir(n, Some(*u_axis))?;
                    let v_ax = cross(n, u_ax);
                    let proj = |ring: &[usize]| -> Vec<[f64; 2]> {
                        ring.iter()
                            .filter_map(|&vi| raw_verts.get(vi))
                            .map(|&p| {
                                let d = sub(p, *origin);
                                [dot(d, u_ax), dot(d, v_ax)]
                            })
                            .collect()
                    };
                    Some(PlaneTrim {
                        origin: *origin,
                        normal: n,
                        u_axis: u_ax,
                        v_axis: v_ax,
                        outer: proj(&face.outer),
                        holes: face.holes.iter().map(|h| proj(h)).collect(),
                    })
                })
            } else {
                None
            };

            let hole_uvs_hint = boundary_faces
                .get(fi)
                .map(|lf| lf.hole_uvs())
                .unwrap_or(&[]);
            let chart =
                net_opt.map(|net| build_net_chart(net, &face.holes, hole_uvs_hint, raw_verts, tol));

            ShellFaceData {
                face_idx: fi,
                bbox,
                plane,
                chart,
            }
        })
        .collect()
}

fn void_sample_points(
    f_list: &[usize],
    faces: &[ResultFace],
    boundary_faces: &[truck_shapeops::boolean::nary::LeafFace],
    raw_verts: &[[f64; 3]],
    tol: &StepExportTol,
) -> Vec<[f64; 3]> {
    let mut ranked: Vec<(f64, usize)> = f_list
        .iter()
        .map(|&fi| (faces[fi].area.abs(), fi))
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut samples = Vec::new();
    for (_, fi) in ranked {
        if samples.len() >= 6 {
            break;
        }
        let face = &faces[fi];
        let pt_opt = match &face.carrier {
            FaceCarrier::Plane {
                origin,
                normal,
                u_axis,
                ..
            } => normalize(*normal).and_then(|n| {
                let u_ax = orthogonal_x_dir(n, Some(*u_axis))?;
                let v_ax = cross(n, u_ax);
                let proj = |ring: &[usize]| -> Vec<[f64; 2]> {
                    ring.iter()
                        .filter_map(|&vi| raw_verts.get(vi))
                        .map(|&p| {
                            let d = sub(p, *origin);
                            [dot(d, u_ax), dot(d, v_ax)]
                        })
                        .collect()
                };
                let outer_2d = proj(&face.outer);
                let holes_2d: Vec<Vec<[f64; 2]>> = face.holes.iter().map(|h| proj(h)).collect();
                let uv = interior_point_in_2d_rings(&outer_2d, &holes_2d)?;
                Some(add(*origin, add(scale(u_ax, uv[0]), scale(v_ax, uv[1]))))
            }),
            FaceCarrier::Cylinder { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. }
            | FaceCarrier::Rational { .. }
            | FaceCarrier::Faceted => {
                if let Some(net) = face.carrier.rational_net() {
                    let hole_uvs_hint = boundary_faces
                        .get(fi)
                        .map(|lf| lf.hole_uvs())
                        .unwrap_or(&[]);
                    let hole_uvs =
                        resolve_hole_uvs(net, &face.holes, hole_uvs_hint, raw_verts, tol);
                    interior_point_in_2d_rings(&net.trim_uv(), &hole_uvs)
                        .and_then(|uv| net.eval_uv(uv))
                } else {
                    let mut p = face.centroid;
                    for _ in 0..4 {
                        if let Some((g, n)) = analytic_implicit(&face.carrier, p) {
                            p = sub(p, scale(n, g));
                        }
                    }
                    all_finite3(p).then_some(p)
                }
            }
        };
        if let Some(p) = pt_opt {
            if all_finite3(p)
                && !samples
                    .iter()
                    .any(|&prev| norm(sub(prev, p)) <= tol.boundary_band)
            {
                samples.push(p);
            }
        }
    }
    samples
}

fn point_on_shell_boundary(
    p: [f64; 3],
    shell_faces: &[ShellFaceData],
    faces: &[ResultFace],
    tol: &StepExportTol,
) -> bool {
    let band = tol.boundary_band;
    for sfd in shell_faces {
        if let Some((lo, hi)) = sfd.bbox {
            if (0..3).any(|c| p[c] < lo[c] - band || p[c] > hi[c] + band) {
                continue;
            }
        }
        let face = &faces[sfd.face_idx];
        if let Some(pt) = &sfd.plane {
            let d = (dot(sub(p, pt.origin), pt.normal)).abs();
            if d <= band {
                let rel = sub(p, pt.origin);
                let uv = [dot(rel, pt.u_axis), dot(rel, pt.v_axis)];
                if point_in_2d_rings(uv, &pt.outer, &pt.holes)
                    || min_edge_dist_2d_rings(uv, &pt.outer, &pt.holes) <= band
                {
                    return true;
                }
            }
        } else if let (Some(nc), Some(net)) = (&sfd.chart, face.carrier.rational_net()) {
            if let Some(uv) = closest_uv_on_net(net, p, tol) {
                if let Some(q) = net.eval_uv(uv) {
                    if norm(sub(q, p)) <= band
                        && (point_in_2d_rings(uv, &nc.outer_uv, &nc.hole_uvs)
                            || min_edge_dist_2d_rings(uv, &nc.outer_uv, &nc.hole_uvs)
                                <= StepExportTol::UV_TRIM_SLACK)
                    {
                        return true;
                    }
                }
            }
        } else if let Some((g, _)) = analytic_implicit(&face.carrier, p) {
            if g.abs() <= band {
                return true;
            }
        }
    }
    false
}

fn det3(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn ray_net_hits(
    net: &RationalNet,
    nc: &NetChart,
    carrier: &FaceCarrier,
    origin: [f64; 3],
    d: [f64; 3],
    tol: &StepExportTol,
) -> Option<usize> {
    const N: usize = 16;
    if nc.samples.len() != (N + 1) * (N + 1) {
        return None;
    }
    let dd = dot(d, d);
    let mut starts: Vec<([f64; 2], f64)> = Vec::new();
    for i in 0..N {
        for j in 0..N {
            let mut clo = [f64::INFINITY; 3];
            let mut chi = [f64::NEG_INFINITY; 3];
            for (a, b) in [(i, j), (i, j + 1), (i + 1, j), (i + 1, j + 1)] {
                let p = nc.samples[a * (N + 1) + b].1;
                for k in 0..3 {
                    clo[k] = clo[k].min(p[k]);
                    chi[k] = chi[k].max(p[k]);
                }
            }
            let Some(exit) = ray_box_hits(origin, d, clo, chi, nc.sag) else {
                continue;
            };
            if exit < 0.0 {
                continue;
            }
            let uv = [(i as f64 + 0.5) / N as f64, (j as f64 + 0.5) / N as f64];
            if let Some(c) = net.eval_uv(uv) {
                let t = (dot(sub(c, origin), d) / dd).max(0.0);
                starts.push((uv, t));
            }
        }
    }

    let conv_tol = tol.ray_converge;
    let mut hits: Vec<[f64; 3]> = Vec::new();
    for ([u0, v0], t_start) in starts {
        let (mut u, mut v, mut t) = (u0, v0, t_start);
        let mut converged = false;
        let mut singular_near = false;
        let mut best_res = f64::INFINITY;
        let mut best_in_trim = false;
        for _ in 0..40 {
            let (s, su, sv) = net.eval_jet_uv([u, v])?;
            let r = add(origin, scale(d, t));
            let res = sub(s, r);
            let res_norm = norm(res);
            if res_norm < best_res {
                best_res = res_norm;
                best_in_trim = t > 0.0
                    && (point_in_2d_rings([u, v], &nc.outer_uv, &nc.hole_uvs)
                        || min_edge_dist_2d_rings([u, v], &nc.outer_uv, &nc.hole_uvs)
                            <= StepExportTol::UV_TRIM_SLACK);
            }
            if res_norm <= conv_tol {
                converged = true;
                break;
            }
            let m = [
                [su[0], sv[0], -d[0]],
                [su[1], sv[1], -d[1]],
                [su[2], sv[2], -d[2]],
            ];
            let dm = det3(m);
            let deriv_scale = norm(su) * norm(sv);
            if !(deriv_scale > 0.0 && dm.abs() > StepExportTol::MIN_PIVOT * deriv_scale) {
                if t > 0.0
                    && res_norm <= nc.sag.max(tol.box_slack)
                    && (point_in_2d_rings([u, v], &nc.outer_uv, &nc.hole_uvs)
                        || min_edge_dist_2d_rings([u, v], &nc.outer_uv, &nc.hole_uvs)
                            <= StepExportTol::UV_TRIM_SLACK)
                {
                    singular_near = true;
                }
                break;
            }
            let rhs = neg(res);
            let col = |c: usize| {
                let mut copy = m;
                for row in 0..3 {
                    copy[row][c] = rhs[row];
                }
                det3(copy) / dm
            };
            u += col(0);
            v += col(1);
            t += col(2);
            if !(u.is_finite() && v.is_finite() && t.is_finite()) {
                break;
            }
            if !(-0.05..=1.05).contains(&u) || !(-0.05..=1.05).contains(&v) {
                break;
            }
        }
        if singular_near {
            return None;
        }
        if !converged {
            if best_in_trim && best_res <= tol.box_slack {
                return None;
            }
            continue;
        }
        if t <= 0.0 {
            continue;
        }
        let uv = [u, v];
        if !(0.0 - StepExportTol::UV_CONTAIN_MARGIN..=1.0 + StepExportTol::UV_CONTAIN_MARGIN)
            .contains(&u)
            || !(0.0 - StepExportTol::UV_CONTAIN_MARGIN..=1.0 + StepExportTol::UV_CONTAIN_MARGIN)
                .contains(&v)
        {
            continue;
        }
        if min_edge_dist_2d_rings(uv, &nc.outer_uv, &nc.hole_uvs) <= StepExportTol::UV_TRIM_SLACK {
            return None;
        }
        if !point_in_2d_rings(uv, &nc.outer_uv, &nc.hole_uvs) {
            continue;
        }
        let q = add(origin, scale(d, t));
        if let Some((_, su, sv)) = net.eval_jet_uv(uv) {
            let Some(n_surf) = normalize(cross(su, sv)) else {
                return None;
            };
            if dot(n_surf, d).abs() <= StepExportTol::GRAZING_SIN {
                return None;
            }
        }
        if let Some((g, n_ana)) = analytic_implicit(carrier, q) {
            if dot(n_ana, d).abs() <= StepExportTol::GRAZING_SIN || g.abs() > tol.carrier_parity {
                return None;
            }
        }
        if !hits.iter().any(|&h| norm(sub(h, q)) <= tol.ray_hit_dedup) {
            hits.push(q);
        }
    }
    Some(hits.len())
}

fn ray_netless_analytic_hits(
    face: &ResultFace,
    raw_verts: &[[f64; 3]],
    origin: [f64; 3],
    d: [f64; 3],
    tol: &StepExportTol,
) -> Option<usize> {
    match &face.carrier {
        FaceCarrier::Sphere { center, radius, .. } => {
            let oc = sub(origin, *center);
            let b = dot(oc, d);
            let c = dot(oc, oc) - radius * radius;
            let disc = b * b - c;
            let grazing_disc = (StepExportTol::GRAZING_SIN * radius).powi(2);
            if disc.abs() <= grazing_disc {
                return None;
            }
            if disc < 0.0 {
                return Some(0);
            }
            let s = disc.sqrt();
            let rad_cen = normalize(sub(face.centroid, *center))?;
            let x_ax = orthogonal_x_dir(rad_cen, None)?;
            let y_ax = cross(rad_cen, x_ax);
            let proj_sphere = |p: [f64; 3]| -> Option<[f64; 2]> {
                let u = normalize(sub(p, *center))?;
                let denom = 1.0 + dot(u, rad_cen);
                if denom <= StepExportTol::STEREO_POLE_MIN {
                    return None;
                }
                Some([dot(u, x_ax) / denom, dot(u, y_ax) / denom])
            };
            let outer_2d: Vec<[f64; 2]> = face
                .outer
                .iter()
                .filter_map(|&vi| raw_verts.get(vi).and_then(|&p| proj_sphere(p)))
                .collect();
            if outer_2d.len() != face.outer.len() {
                return None;
            }
            let holes_2d: Vec<Vec<[f64; 2]>> = face
                .holes
                .iter()
                .map(|ring| {
                    ring.iter()
                        .filter_map(|&vi| raw_verts.get(vi).and_then(|&p| proj_sphere(p)))
                        .collect()
                })
                .collect();
            let mut count = 0usize;
            for t in [-b - s, -b + s] {
                if t <= 0.0 {
                    continue;
                }
                let q = add(origin, scale(d, t));
                if let Some(n) = normalize(sub(q, *center)) {
                    if dot(n, d).abs() <= StepExportTol::GRAZING_SIN {
                        return None;
                    }
                }
                let Some(uv) = proj_sphere(q) else {
                    continue;
                };
                if min_edge_dist_2d_rings(uv, &outer_2d, &holes_2d) <= StepExportTol::UV_TRIM_SLACK
                {
                    return None;
                }
                if point_in_2d_rings(uv, &outer_2d, &holes_2d) {
                    count += 1;
                }
            }
            Some(count)
        }
        FaceCarrier::Cylinder {
            origin: co,
            axis,
            radius,
            ..
        } => {
            let ax = normalize(*axis)?;
            let d_perp = sub(d, scale(ax, dot(d, ax)));
            let a = dot(d_perp, d_perp);
            let oc = sub(origin, *co);
            let oc_perp = sub(oc, scale(ax, dot(oc, ax)));
            if a <= StepExportTol::GRAZING_SIN * StepExportTol::GRAZING_SIN {
                if (norm(oc_perp) - radius).abs() <= tol.boundary_band {
                    return None;
                }
                return Some(0);
            }
            let b = dot(oc_perp, d_perp);
            let c = dot(oc_perp, oc_perp) - radius * radius;
            let disc = b * b - a * c;
            let grazing_disc = (StepExportTol::GRAZING_SIN * radius).powi(2) * a;
            if disc.abs() <= grazing_disc {
                return None;
            }
            if disc < 0.0 {
                return Some(0);
            }
            let s = disc.sqrt();
            let x_ax = orthogonal_x_dir(ax, Some(sub(face.centroid, *co)))?;
            let y_ax = cross(ax, x_ax);
            let theta_ref = {
                let rel = sub(face.centroid, *co);
                dot(rel, y_ax).atan2(dot(rel, x_ax))
            };
            let unwrap_pt = |p: [f64; 3]| -> [f64; 2] {
                let rel = sub(p, *co);
                let z = dot(rel, ax);
                let th = dot(rel, y_ax).atan2(dot(rel, x_ax));
                let mut dth = th - theta_ref;
                while dth > std::f64::consts::PI {
                    dth -= std::f64::consts::TAU;
                }
                while dth < -std::f64::consts::PI {
                    dth += std::f64::consts::TAU;
                }
                [dth, z]
            };
            let outer_2d: Vec<[f64; 2]> = face
                .outer
                .iter()
                .filter_map(|&vi| raw_verts.get(vi).map(|&p| unwrap_pt(p)))
                .collect();
            let holes_2d: Vec<Vec<[f64; 2]>> = face
                .holes
                .iter()
                .map(|ring| {
                    ring.iter()
                        .filter_map(|&vi| raw_verts.get(vi).map(|&p| unwrap_pt(p)))
                        .collect()
                })
                .collect();
            let mut count = 0usize;
            for t in [(-b - s) / a, (-b + s) / a] {
                if t <= 0.0 {
                    continue;
                }
                let q = add(origin, scale(d, t));
                if let Some((_, n)) = analytic_implicit(&face.carrier, q) {
                    if dot(n, d).abs() <= StepExportTol::GRAZING_SIN {
                        return None;
                    }
                }
                let uv = unwrap_pt(q);
                if min_edge_dist_2d_rings(uv, &outer_2d, &holes_2d) <= tol.boundary_band {
                    return None;
                }
                if point_in_2d_rings(uv, &outer_2d, &holes_2d) {
                    count += 1;
                }
            }
            Some(count)
        }
        FaceCarrier::Plane { .. }
        | FaceCarrier::Cone { .. }
        | FaceCarrier::Torus { .. }
        | FaceCarrier::Rational { .. }
        | FaceCarrier::Faceted => None,
    }
}

fn ray_face_hits(
    sfd: &ShellFaceData,
    face: &ResultFace,
    raw_verts: &[[f64; 3]],
    origin: [f64; 3],
    d: [f64; 3],
    tol: &StepExportTol,
) -> Option<usize> {
    if let Some((lo, hi)) = sfd.bbox {
        let Some(exit) = ray_box_hits(origin, d, lo, hi, tol.box_slack) else {
            return Some(0);
        };
        if exit < 0.0 {
            return Some(0);
        }
    }
    if let Some(pt) = &sfd.plane {
        let along = dot(pt.normal, d);
        let off = dot(pt.normal, origin) - dot(pt.normal, pt.origin);
        if along.abs() <= StepExportTol::GRAZING_SIN {
            return if off.abs() <= tol.boundary_band {
                None
            } else {
                Some(0)
            };
        }
        let t = -off / along;
        if t <= 0.0 {
            return Some(0);
        }
        let q = add(origin, scale(d, t));
        let rel = sub(q, pt.origin);
        let uv = [dot(rel, pt.u_axis), dot(rel, pt.v_axis)];
        if min_edge_dist_2d_rings(uv, &pt.outer, &pt.holes) <= tol.boundary_band {
            return None;
        }
        return Some(usize::from(point_in_2d_rings(uv, &pt.outer, &pt.holes)));
    }
    if let (Some(nc), Some(net)) = (&sfd.chart, face.carrier.rational_net()) {
        return ray_net_hits(net, nc, &face.carrier, origin, d, tol);
    }
    ray_netless_analytic_hits(face, raw_verts, origin, d, tol)
}

fn classify_point_in_shell(
    p: [f64; 3],
    shell_faces: &[ShellFaceData],
    faces: &[ResultFace],
    raw_verts: &[[f64; 3]],
    tol: &StepExportTol,
) -> ShellPointClass {
    if point_on_shell_boundary(p, shell_faces, faces, tol) {
        return ShellPointClass::OnBoundary;
    }
    let mut in_votes = 0usize;
    let mut out_votes = 0usize;
    for raw_dir in CONTAINMENT_RAYS {
        let Some(d) = normalize(raw_dir) else {
            continue;
        };
        let mut hits = 0usize;
        let mut ok = true;
        for sfd in shell_faces {
            let Some(h) = ray_face_hits(sfd, &faces[sfd.face_idx], raw_verts, p, d, tol) else {
                ok = false;
                break;
            };
            hits += h;
        }
        if !ok {
            continue;
        }
        if hits % 2 == 1 {
            in_votes += 1;
        } else {
            out_votes += 1;
        }
        if (in_votes >= 2 && out_votes == 0) || (out_votes >= 2 && in_votes == 0) {
            break;
        }
    }
    if in_votes >= 2 && in_votes >= out_votes + 2 {
        ShellPointClass::Inside
    } else if out_votes >= 2 && out_votes >= in_votes + 2 {
        ShellPointClass::Outside
    } else if in_votes + out_votes >= 3 && in_votes > out_votes {
        ShellPointClass::Inside
    } else if in_votes + out_votes >= 3 && out_votes > in_votes {
        ShellPointClass::Outside
    } else {
        ShellPointClass::Indeterminate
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
    let (mut bb_lo, mut bb_hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &raw_verts {
        for c in 0..3 {
            bb_lo[c] = bb_lo[c].min(p[c]);
            bb_hi[c] = bb_hi[c].max(p[c]);
        }
    }
    let scale_ref = if bb_lo[0].is_finite() {
        (0..3)
            .map(|c| bb_hi[c] - bb_lo[c])
            .fold(0.0_f64, f64::max)
            .max(StepExportTol::MIN_SCALE)
    } else {
        StepExportTol::MIN_SCALE
    };
    let tol = StepExportTol::from_scale(scale_ref);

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
                for idx in 1..m - 1 {
                    let v = chain[idx];
                    let deg = adj_edges.get(&v).map_or(0, BTreeSet::len);
                    let same_pair = edge.segment_faces.get(idx - 1) == edge.segment_faces.get(idx);
                    if deg != 2 || !same_pair {
                        is_keep[idx] = true;
                    }
                }
                if is_closed && m == 3 {
                    is_keep[1] = true;
                } else if is_closed && m >= 4 {
                    let kept_interior = is_keep[1..m - 1].iter().filter(|&&k| k).count();
                    if kept_interior < 2 {
                        is_keep[m / 3] = true;
                        is_keep[(2 * m) / 3] = true;
                    }
                }
                // Walk sub-chains between kept vertices (including 2-point runs across patch seams).
                let mut start_idx = 0usize;
                while start_idx + 1 < m {
                    let mut end_idx = start_idx + 1;
                    while end_idx < m && !is_keep[end_idx] {
                        end_idx += 1;
                    }
                    // Guard against an unexpected closed sub-loop with identical endpoints.
                    if chain[start_idx] == chain[end_idx] && end_idx - start_idx >= 2 {
                        end_idx = (start_idx + end_idx) / 2;
                        is_keep[end_idx] = true;
                    }
                    let sub_chain = &chain[start_idx..=end_idx];
                    let (fl, fr) = edge
                        .segment_faces
                        .get(start_idx)
                        .copied()
                        .unwrap_or((edge.face_left, edge.face_right));
                    let a = sub_chain[0];
                    let b = sub_chain[sub_chain.len() - 1];
                    if a != b {
                        let mut pts: Vec<[f64; 3]> =
                            sub_chain.iter().map(|&vi| raw_verts[vi]).collect();
                        let (key, dir_fl, dir_fr) = if a < b {
                            ((a, b), fl, fr)
                        } else {
                            pts.reverse();
                            ((b, a), fr, fl)
                        };
                        if sub_chain.len() >= 3 {
                            collapse_chain_in_loop(&mut work_outer[fl], sub_chain);
                            for h in &mut work_holes[fl] {
                                collapse_chain_in_loop(h, sub_chain);
                            }
                            collapse_chain_in_loop(&mut work_outer[fr], sub_chain);
                            for h in &mut work_holes[fr] {
                                collapse_chain_in_loop(h, sub_chain);
                            }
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
        export_surfaces.push(convert_face_carrier(face, &raw_verts, &tol)?);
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
        let mut origin: Option<[f64; 3]> = None;
        for &fi in &f_list {
            for lp in std::iter::once(&work_outer[fi]).chain(work_holes[fi].iter()) {
                for &vi in lp {
                    let p = raw_verts[vi];
                    if origin.is_none() {
                        origin = Some(p);
                    }
                    for c in 0..3 {
                        lo[c] = lo[c].min(p[c]);
                        hi[c] = hi[c].max(p[c]);
                    }
                }
                if let (Some(orig), Some(&p0_raw)) =
                    (origin, lp.first().and_then(|&vi| raw_verts.get(vi)))
                {
                    let p0 = sub(p0_raw, orig);
                    for k in 1..lp.len().saturating_sub(1) {
                        let a = sub(raw_verts[lp[k]], orig);
                        let b = sub(raw_verts[lp[k + 1]], orig);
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
    let build_compressed_shell = |f_list: &[usize]| -> Result<
        CompressedShell<Point3, ExportCurve, ExportSurface>,
        Cause,
    > {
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
        let mut shell_faces: Vec<CompressedFace<ExportSurface>> = Vec::with_capacity(f_list.len());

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
                                &tol,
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
                            infer_seam_edge_curve(u, v, &faces[fl], &faces[fr], &raw_verts, &tol)?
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
    if !neg_indices.is_empty() {
        let boundary_faces = table.boundary().faces();
        let mut pos_shell_cache: Vec<Option<Vec<ShellFaceData>>> =
            (0..pos_indices.len()).map(|_| None).collect();
        for neg_idx in neg_indices {
            let nb = shell_infos[neg_idx].bbox;
            let bbox_candidates: Vec<(usize, usize)> = pos_indices
                .iter()
                .copied()
                .enumerate()
                .filter(|&(_, pi)| {
                    let pb = shell_infos[pi].bbox;
                    (0..3).all(|c| {
                        pb[0][c] <= nb[0][c] + tol.box_slack && pb[1][c] >= nb[1][c] - tol.box_slack
                    })
                })
                .collect();
            if bbox_candidates.is_empty() {
                return Err(refusal_nonmanifold(
                    "void shell is not enclosed by any positive-volume outer shell",
                ));
            }
            let samples = void_sample_points(
                &shell_infos[neg_idx].face_indices,
                faces,
                boundary_faces,
                &raw_verts,
                &tol,
            );
            if samples.is_empty() {
                return Err(refusal_nonmanifold(
                    "void shell has no valid interior sample point for containment check",
                ));
            }
            let mut containing: Vec<(usize, f64)> = Vec::new();
            for (pos_slot, pi) in bbox_candidates {
                let shell_data = pos_shell_cache[pos_slot].get_or_insert_with(|| {
                    build_shell_face_data(
                        &shell_infos[pi].face_indices,
                        faces,
                        boundary_faces,
                        &raw_verts,
                        &tol,
                    )
                });
                let mut decided: Option<bool> = None;
                for &pt in &samples {
                    match classify_point_in_shell(pt, shell_data, faces, &raw_verts, &tol) {
                        ShellPointClass::Inside => {
                            decided = Some(true);
                            break;
                        }
                        ShellPointClass::Outside => {
                            decided = Some(false);
                            break;
                        }
                        ShellPointClass::OnBoundary => continue,
                        ShellPointClass::Indeterminate => {
                            return Err(refusal_nonmanifold(
                                "ambiguous point-in-shell containment parity for void shell",
                            ));
                        }
                    }
                }
                match decided {
                    Some(true) => containing.push((pos_slot, shell_infos[pi].signed_vol)),
                    Some(false) => {}
                    None => {
                        return Err(refusal_nonmanifold(
                            "void shell sample points lie on candidate outer shell boundary",
                        ));
                    }
                }
            }
            let (host, _) = containing
                .into_iter()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .ok_or_else(|| {
                    refusal_nonmanifold(
                        "void shell is not enclosed by any positive-volume outer shell",
                    )
                })?;
            solid_shells[host].push(neg_idx);
        }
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
///
/// Analytic surface carriers, `RationalNet` patches, and analytic/rational edge curves
/// are written directly without tessellation; curved-curved intersection trace edges
/// without an exact analytic/rational curve carrier are interpolated as cubic B-splines.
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
                        "realized member carries no ResultTable for STEP B-rep export",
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
                description: "truck123d B-rep export".to_string(),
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
///
/// Analytic surface carriers, `RationalNet` patches, and analytic/rational edge curves
/// are serialized directly without tessellation; curved-curved intersection trace edges
/// without an exact analytic/rational curve carrier are interpolated as cubic B-splines
/// through the trace points (typically within `~10^-9` of model size).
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
///
/// Analytic surface carriers, `RationalNet` patches, and analytic/rational edge curves
/// are serialized directly without tessellation; curved-curved intersection trace edges
/// without an exact analytic/rational curve carrier are interpolated as cubic B-splines
/// through the trace points (typically within `~10^-9` of model size).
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
