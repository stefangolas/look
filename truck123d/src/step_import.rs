//! AP203 / AP214 / AP242 STEP ingestion into exact `ResultTable` / `Realized` solids.
//!
//! Converts closed `MANIFOLD_SOLID_BREP` / `BREP_WITH_VOIDS` (and standalone
//! `CLOSED_SHELL`s when no solid entity is present) into exact `ResultTable`
//! carriers (`Plane`, `Cylinder`, `Cone`, `Sphere`, `Torus`, `Rational`) while
//! honoring per-shell `GEOMETRIC_REPRESENTATION_CONTEXT` units and
//! `UNCERTAINTY_MEASURE_WITH_UNIT`.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};
use std::path::Path;

use serde::{Deserialize, Serialize};
use truck_epistemics::{
    P2Grade, P2GradeRequirement, Policy,
    realize::{
        Backing, Cause, ClaimVerdict, Evidence, NodeId, Refusal, RefusalKind, Stage, stage_run,
    },
};
use truck_geometry::prelude::{
    BSplineSurface, BoundedCurve, D2, EuclideanSpace, InnerSpace, Invertible, KnotVec, Matrix4,
    ParametricCurve, ParametricSurface, ParametricSurface3D, Point3, SearchNearestParameter, Torus,
    Transform, Vector3, Vector4,
};
use truck_shapeops::boolean::nary::{
    CarrierClass, ConstructionGrade, FaceProvenance, LeafBoundary, LeafFaceInput, RationalNet,
    Realized,
};
use truck_shapeops::boolean::result_table::{FaceCarrier, FacePatchSpec, ResultTable};
use truck_stepio::r#in::{
    Table,
    ruststep::{self, ast::Name, tables::PlaceHolder},
    step_geometry::{
        self, Conic3D, Curve3D, ElementarySurface, StepOffsetSurface, Surface, SweptCurve,
    },
};
use truck_topology::compress::{
    CompressedEdgeIndex, CompressedFace, CompressedShell, OuterBoundStanding,
};

use crate::glb_emit::GlbMesh;
use crate::realize::query::{RealizedFacts, realized_member_facts, realized_to_glb_mesh_with_tol};

/// Options controlling AP203 / AP214 / AP242 STEP ingestion.
#[derive(Clone, Debug)]
pub struct StepImportConfig {
    /// Epistemic grade policy enforced on every imported solid.
    pub grade_policy: Policy,
    /// Minimum segments used when discretizing a closed periodic edge.
    pub closed_edge_segments: usize,
    /// Target angular step (radians) when discretizing conic arcs.
    pub max_arc_step_rad: f64,
}

impl Default for StepImportConfig {
    fn default() -> Self {
        Self {
            grade_policy: Policy::default_construction(),
            closed_edge_segments: 32,
            max_arc_step_rad: PI / 16.0,
        }
    }
}

/// One imported closed solid with its exact `ResultTable`-backed [`Realized`] form.
#[derive(Clone, Debug)]
pub struct ImportedSolid {
    pub name: Option<String>,
    pub realized: Realized,
    pub facts: RealizedFacts,
    pub unit_scale_to_mm: f64,
    pub source_geometric_uncertainty_mm: Option<f64>,
    pub observed_max_gap_mm: f64,
    pub face_losses: usize,
    pub mesh_volume: Option<f64>,
}

/// Full report returned by [`import_step_str`] / [`import_step_file`].
#[derive(Clone, Debug)]
pub struct StepImportReport {
    pub schema: Option<String>,
    pub solids: Vec<ImportedSolid>,
    pub ignored_open_shells: usize,
    pub total_faces: usize,
    pub total_edges: usize,
    pub total_vertices: usize,
    pub total_volume_mm3: f64,
    pub total_area_mm2: f64,
    pub total_mesh_volume_mm3: Option<f64>,
    pub grade: ConstructionGrade,
}

/// JSON summary emitted by `bd_inspect_step` and `bd_import_step`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StepInspectSolidSummary {
    pub name: Option<String>,
    pub volume: f64,
    pub area: f64,
    pub faces: usize,
    pub unit_scale_to_mm: f64,
    pub source_geometric_uncertainty_mm: Option<f64>,
    pub observed_max_gap_mm: f64,
    pub grade: String,
    pub max_eta: f64,
}

/// Machine-readable JSON payload returned by `bd_inspect_step` / `bd_import_step`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StepInspectPayload {
    pub ok: bool,
    pub schema: Option<String>,
    pub solids: usize,
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    pub volume: f64,
    pub area: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesh_volume: Option<f64>,
    pub ignored_open_shells: usize,
    pub grade: String,
    pub max_eta: f64,
    pub per_solid: Vec<StepInspectSolidSummary>,
}

fn grade_is_certified(grade: &ConstructionGrade) -> bool {
    matches!(grade.worst(), P2Grade::Certified) && grade.max_eta() == 0.0
}

fn grade_label(grade: &ConstructionGrade) -> &'static str {
    match grade.worst() {
        P2Grade::Certified => "certified",
        P2Grade::Snapped { .. } => "snapped",
        P2Grade::FloatDecided => "float_decided",
    }
}

fn satisfies_grade_policy(grade: &ConstructionGrade, policy: &Policy) -> bool {
    match policy.required_p2_grade {
        P2GradeRequirement::CertifiedMinimum => grade_is_certified(grade),
        P2GradeRequirement::SnappedAllowed => true,
    }
}

impl StepImportReport {
    /// Converts this import report into the JSON payload expected by `bd_inspect_step`.
    pub fn to_inspect_payload(&self) -> StepInspectPayload {
        StepInspectPayload {
            ok: true,
            schema: self.schema.clone(),
            solids: self.solids.len(),
            faces: self.total_faces,
            edges: self.total_edges,
            vertices: self.total_vertices,
            volume: self.total_volume_mm3,
            area: self.total_area_mm2,
            mesh_volume: self.total_mesh_volume_mm3,
            ignored_open_shells: self.ignored_open_shells,
            grade: grade_label(&self.grade).to_string(),
            max_eta: self.grade.max_eta(),
            per_solid: self
                .solids
                .iter()
                .map(|s| StepInspectSolidSummary {
                    name: s.name.clone(),
                    volume: s.facts.volume,
                    area: s.facts.area,
                    faces: s.facts.faces,
                    unit_scale_to_mm: s.unit_scale_to_mm,
                    source_geometric_uncertainty_mm: s.source_geometric_uncertainty_mm,
                    observed_max_gap_mm: s.observed_max_gap_mm,
                    grade: grade_label(s.realized.construction_grade()).to_string(),
                    max_eta: s.realized.construction_grade().max_eta(),
                })
                .collect(),
        }
    }
}

fn step_node_id() -> NodeId {
    NodeId::new([0x53u8; 32])
}

fn refusal_cause(backing: Backing, kind: RefusalKind, detail: impl Into<String>) -> Cause {
    Cause::Local {
        backing,
        kind,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.into()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// Model-scaled exact-arithmetic threshold matching `ArithmeticBound`/`ExactBand`
/// without any absolute `.max(1.0)` length clamp.
fn step_exact_at(points: &[[f64; 3]]) -> f64 {
    const SPAN_SCALE: f64 = 1.0e-11; // H-3: model-span exactness coefficient
    const COORD_SCALE: f64 = 1.0e-12; // H-3: coordinate-magnitude exactness coefficient
    if points.is_empty() {
        return f64::MIN_POSITIVE;
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut max_abs = 0.0_f64;
    for p in points {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(p[axis]);
            hi[axis] = hi[axis].max(p[axis]);
            max_abs = max_abs.max(p[axis].abs());
        }
    }
    let dx = hi[0] - lo[0];
    let dy = hi[1] - lo[1];
    let dz = hi[2] - lo[2];
    let span = (dx * dx + dy * dy + dz * dz).sqrt();
    (SPAN_SCALE * span)
        .max(COORD_SCALE * max_abs)
        .max(f64::MIN_POSITIVE)
}

#[inline]
fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn scale3(v: [f64; 3], s: f64) -> [f64; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

#[inline]
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn norm3(v: [f64; 3]) -> f64 {
    dot3(v, v).sqrt()
}

#[inline]
fn normalize3(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = norm3(v);
    if len.is_finite() && len > f64::MIN_POSITIVE {
        Some([v[0] / len, v[1] / len, v[2] / len])
    } else {
        None
    }
}

#[inline]
fn pt_to_arr(p: Point3, scale: f64) -> [f64; 3] {
    [p.x * scale, p.y * scale, p.z * scale]
}

#[inline]
fn vec_to_arr(v: Vector3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

#[inline]
fn arr_to_pt(p: [f64; 3], scale: f64) -> Point3 {
    Point3::new(p[0] * scale, p[1] * scale, p[2] * scale)
}

fn extract_schema(exchange: &ruststep::ast::Exchange) -> Option<String> {
    for record in &exchange.header {
        if record.name.eq_ignore_ascii_case("FILE_SCHEMA") {
            if let ruststep::ast::Parameter::List(outer) = &record.parameter {
                for item in outer {
                    if let ruststep::ast::Parameter::List(inner) = item {
                        for elem in inner {
                            if let ruststep::ast::Parameter::String(s) = elem {
                                return Some(s.clone());
                            }
                        }
                    } else if let ruststep::ast::Parameter::String(s) = item {
                        return Some(s.clone());
                    }
                }
            }
        }
    }
    None
}

enum ShellTarget<'a> {
    Direct(u64, &'a truck_stepio::r#in::ShellHolder),
    Oriented(u64, &'a truck_stepio::r#in::OrientedShellHolder),
}

impl<'a> ShellTarget<'a> {
    fn shell_id(&self) -> u64 {
        match self {
            Self::Direct(id, _) | Self::Oriented(id, _) => *id,
        }
    }

    fn convert(
        &self,
        table: &Table,
        edge_tol: f64,
        declared_uncertainty: Option<f64>,
    ) -> Result<
        (
            CompressedShell<Point3, Curve3D, Surface>,
            Vec<truck_stepio::r#in::convert::FaceLoss>,
        ),
        Cause,
    > {
        let res = match self {
            Self::Direct(id, holder) => table.to_compressed_shell_with_losses_and_tol(
                *id,
                *holder,
                edge_tol,
                declared_uncertainty,
            ),
            Self::Oriented(id, holder) => table.to_compressed_shell_with_losses_and_tol(
                *id,
                *holder,
                edge_tol,
                declared_uncertainty,
            ),
        };
        res.map_err(|err| {
            refusal_cause(
                Backing::Inconclusive,
                RefusalKind::AssemblyNonManifold,
                format!("STEP shell #{} conversion failed: {err}", self.shell_id()),
            )
        })
    }
}

fn resolve_shell_target_by_id<'a>(table: &'a Table, id: u64) -> Option<ShellTarget<'a>> {
    if let Some(sh) = table.shell.get(&id) {
        return Some(ShellTarget::Direct(id, sh));
    }
    if let Some(osh) = table.oriented_shell.get(&id) {
        if let PlaceHolder::Ref(Name::Entity(underlying)) = osh.shell_element {
            if table.shell.contains_key(&underlying) {
                return Some(ShellTarget::Oriented(underlying, osh));
            }
        }
    }
    None
}

fn resolve_shell_target<'a>(
    table: &'a Table,
    ph: &PlaceHolder<truck_stepio::r#in::ShellAnyHolder>,
) -> Option<ShellTarget<'a>> {
    let PlaceHolder::Ref(Name::Entity(id)) = ph else {
        return None;
    };
    resolve_shell_target_by_id(table, *id)
}

fn resolve_oriented_shell_target<'a>(
    table: &'a Table,
    ph: &PlaceHolder<truck_stepio::r#in::OrientedShellHolder>,
) -> Option<ShellTarget<'a>> {
    let PlaceHolder::Ref(Name::Entity(id)) = ph else {
        return None;
    };
    resolve_shell_target_by_id(table, *id)
}

/// Imports an AP203 / AP214 / AP242 STEP document from a UTF-8 string into exact
/// `ResultTable`-backed [`Realized`] solids.
pub fn import_step_str(
    step_str: &str,
    config: &StepImportConfig,
) -> Result<StepImportReport, Refusal> {
    let root = step_node_id();
    stage_run(
        Stage::R0,
        &root,
        &(),
        |_| import_step_str_inner(step_str, config),
        |_, _| ClaimVerdict::Proven(()),
    )
}

/// Imports an AP203 / AP214 / AP242 STEP file from disk into exact
/// `ResultTable`-backed [`Realized`] solids.
pub fn import_step_file(
    path: &Path,
    config: &StepImportConfig,
) -> Result<StepImportReport, Refusal> {
    let root = step_node_id();
    stage_run(
        Stage::R0,
        &root,
        &(),
        |_| {
            let step_str = std::fs::read_to_string(path).map_err(|err| {
                refusal_cause(
                    Backing::Disproven,
                    RefusalKind::AssemblyNonManifold,
                    format!("failed to read STEP file {}: {err}", path.display()),
                )
            })?;
            import_step_str_inner(&step_str, config)
        },
        |_, _| ClaimVerdict::Proven(()),
    )
}

fn import_step_str_inner(
    step_str: &str,
    config: &StepImportConfig,
) -> Result<StepImportReport, Cause> {
    let exchange = ruststep::parser::parse(step_str).map_err(|err| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::Conditioning,
            format!("STEP Part-21 parse error: {err}"),
        )
    })?;
    if exchange.data.is_empty() {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::AssemblyNonManifold,
            "STEP file contains no DATA section",
        ));
    }
    let schema = extract_schema(&exchange);
    let table = Table::from_data_section(&exchange.data[0]);

    // Deterministic ordering by STEP entity id.
    let mut brep_ids: Vec<u64> = table.manifold_solid_brep.keys().copied().collect();
    brep_ids.sort_unstable();

    let mut solid_shells: Vec<(Option<String>, Vec<ShellTarget<'_>>)> = Vec::new();
    let mut used_closed_shell_ids = BTreeSet::new();

    for solid_id in brep_ids {
        let solid = &table.manifold_solid_brep[&solid_id];
        let outer = resolve_shell_target(&table, &solid.outer).ok_or_else(|| {
            refusal_cause(
                Backing::Disproven,
                RefusalKind::AssemblyNonManifold,
                format!("MANIFOLD_SOLID_BREP #{solid_id} outer shell unresolved"),
            )
        })?;
        used_closed_shell_ids.insert(outer.shell_id());
        let mut shells = vec![outer];
        for void_ph in &solid.voids {
            let void_sh = resolve_oriented_shell_target(&table, void_ph).ok_or_else(|| {
                refusal_cause(
                    Backing::Disproven,
                    RefusalKind::AssemblyNonManifold,
                    format!("MANIFOLD_SOLID_BREP #{solid_id} void shell unresolved"),
                )
            })?;
            used_closed_shell_ids.insert(void_sh.shell_id());
            shells.push(void_sh);
        }
        let name = (!solid.label.is_empty()).then(|| solid.label.clone());
        solid_shells.push((name, shells));
    }

    let mut ignored_open_shells = table.open_shell_ids.len();

    if solid_shells.is_empty() {
        // Fallback: closed shells referenced by SHELL_BASED_SURFACE_MODEL or bare CLOSED_SHELL.
        let mut sbsm_ids: Vec<u64> = table.shell_based_surface_model.keys().copied().collect();
        sbsm_ids.sort_unstable();
        for sbsm_id in sbsm_ids {
            let model = &table.shell_based_surface_model[&sbsm_id];
            for b in &model.sbsm_boundary {
                if let Some(target) = resolve_shell_target(&table, b) {
                    let sid = target.shell_id();
                    if table.closed_shell_ids.contains(&sid) && used_closed_shell_ids.insert(sid) {
                        let name = (!model.label.is_empty()).then(|| model.label.clone());
                        solid_shells.push((name, vec![target]));
                    }
                }
            }
        }
        let closed_ids: Vec<u64> = table.closed_shell_ids.iter().copied().collect();
        for sid in closed_ids {
            if used_closed_shell_ids.insert(sid) {
                if let Some(sh) = table.shell.get(&sid) {
                    let name = (!sh.label.is_empty()).then(|| sh.label.clone());
                    solid_shells.push((name, vec![ShellTarget::Direct(sid, sh)]));
                }
            }
        }
    } else {
        // Stray SHELL_BASED_SURFACE_MODEL open surfaces (e.g. nist-ctc-02 / nist-ctc-04) are ignored.
        for model in table.shell_based_surface_model.values() {
            for b in &model.sbsm_boundary {
                if let Some(sid) = table.shell_entity_id(b) {
                    if !table.open_shell_ids.contains(&sid) && !used_closed_shell_ids.contains(&sid)
                    {
                        ignored_open_shells += 1;
                    }
                }
            }
        }
    }

    if solid_shells.is_empty() {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::AssemblyNonManifold,
            "STEP document contains no closed MANIFOLD_SOLID_BREP or CLOSED_SHELL",
        ));
    }

    let mut solids = Vec::with_capacity(solid_shells.len());
    let mut total_faces = 0usize;
    let mut total_edges = 0usize;
    let mut total_vertices = 0usize;
    let mut total_volume_mm3 = 0.0f64;
    let mut total_area_mm2 = 0.0f64;
    let mut total_mesh_vol = 0.0f64;
    let mut all_mesh_ok = true;
    let mut overall_grade = ConstructionGrade::CERTIFIED;

    for (name, shell_targets) in solid_shells {
        let imported = import_one_solid(&table, name, &shell_targets, config)?;
        total_faces += imported.facts.faces;
        total_edges += imported.facts.edges;
        total_vertices += imported
            .realized
            .result_table()
            .map(|t| t.vertices().len())
            .unwrap_or(0);
        total_volume_mm3 += imported.facts.volume;
        total_area_mm2 += imported.facts.area;
        if let Some(mv) = imported.mesh_volume {
            total_mesh_vol += mv;
        } else {
            all_mesh_ok = false;
        }
        overall_grade.join_grade(imported.realized.construction_grade());
        solids.push(imported);
    }

    Ok(StepImportReport {
        schema,
        solids,
        ignored_open_shells,
        total_faces,
        total_edges,
        total_vertices,
        total_volume_mm3,
        total_area_mm2,
        total_mesh_volume_mm3: all_mesh_ok.then_some(total_mesh_vol),
        grade: overall_grade,
    })
}

fn estimate_shell_diag_native(table: &Table, shell: &ShellTarget<'_>) -> f64 {
    let Some((lo, hi)) = table.shell_vertex_points_bbox(shell.shell_id()) else {
        return 1.0;
    };
    let dx = hi[0] - lo[0];
    let dy = hi[1] - lo[1];
    let dz = hi[2] - lo[2];
    let diag = (dx * dx + dy * dy + dz * dz).sqrt();
    if diag.is_finite() && diag > f64::MIN_POSITIVE {
        diag
    } else {
        1.0
    }
}

fn import_one_solid(
    table: &Table,
    name: Option<String>,
    shell_targets: &[ShellTarget<'_>],
    config: &StepImportConfig,
) -> Result<ImportedSolid, Cause> {
    let primary_id = shell_targets[0].shell_id();
    let unit_scale_to_mm = table.shell_length_unit_to_mm(primary_id);
    let uncertainty_native = table.source_geometric_uncertainty(primary_id);
    let uncertainty_mm = table.source_geometric_uncertainty_mm(primary_id);

    let mut diag_native = 0.0_f64;
    for target in shell_targets {
        diag_native = diag_native.max(estimate_shell_diag_native(table, target));
    }
    const SLACK_FRAC: f64 = 1.0e-2; // H-3: 1% of native bounding-box diagonal when uncertainty declared
    let edge_tol_native = if uncertainty_native.is_some() {
        diag_native * SLACK_FRAC
    } else {
        0.0
    };

    let mut converted_shells = Vec::with_capacity(shell_targets.len());
    let mut total_losses = 0usize;
    let mut loss_reasons = Vec::new();
    for target in shell_targets {
        let (cshell, losses) = target.convert(table, edge_tol_native, uncertainty_native)?;
        if !losses.is_empty() {
            total_losses += losses.len();
            if loss_reasons.len() < 4 {
                for l in &losses {
                    loss_reasons.push(format!("{:?}", l.reason));
                }
            }
        }
        converted_shells.push((target.shell_id(), cshell));
    }

    if total_losses > 0 || converted_shells.iter().all(|(_, s)| s.faces.is_empty()) {
        if uncertainty_mm.is_none() {
            return Err(refusal_cause(
                Backing::Inconclusive,
                RefusalKind::SeedUncertified,
                format!(
                    "gapped STEP shell #{primary_id} lost {total_losses} face(s) ({}) and declares no UNCERTAINTY_MEASURE_WITH_UNIT",
                    loss_reasons.join(", ")
                ),
            ));
        }
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::AssemblyNonManifold,
            format!(
                "STEP shell #{primary_id} lost {total_losses} face(s): {}",
                loss_reasons.join(", ")
            ),
        ));
    }

    // Measure worst edge endpoint residual in millimeters.
    let mut observed_max_gap_mm = 0.0_f64;
    for (_, cshell) in &converted_shells {
        for edge in &cshell.edges {
            let p0 = cshell.vertices[edge.vertices.0];
            let p1 = cshell.vertices[edge.vertices.1];
            let f = edge.curve.front();
            let b = edge.curve.back();
            let gap_fwd = (f - p0).magnitude().max((b - p1).magnitude());
            let gap_rev = (f - p1).magnitude().max((b - p0).magnitude());
            let gap_mm = gap_fwd.min(gap_rev) * unit_scale_to_mm;
            if gap_mm.is_finite() {
                observed_max_gap_mm = observed_max_gap_mm.max(gap_mm);
            }
        }
    }

    // Collect vertices (scaled to mm), subdivide edges canonically, and construct
    // FaceInputs + STEP carriers.
    let mut vertices_mm: Vec<[f64; 3]> = Vec::new();
    let mut step_faces: Vec<PreparedStepFace> = Vec::new();

    for (_sid, cshell) in &converted_shells {
        let v_offset = vertices_mm.len();
        for &p in &cshell.vertices {
            let arr = pt_to_arr(p, unit_scale_to_mm);
            if !arr.iter().all(|c| c.is_finite()) {
                return Err(refusal_cause(
                    Backing::Disproven,
                    RefusalKind::NonFinite,
                    "STEP vertex contains non-finite coordinate",
                ));
            }
            vertices_mm.push(arr);
        }

        let subdivided_edges =
            subdivide_shell_edges(cshell, v_offset, unit_scale_to_mm, config, &mut vertices_mm)?;

        for face in &cshell.faces {
            prepare_step_face(
                face,
                cshell,
                &subdivided_edges,
                v_offset,
                unit_scale_to_mm,
                diag_native,
                &mut vertices_mm,
                &mut step_faces,
            )?;
        }
    }

    if step_faces.is_empty() {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::AssemblyNonManifold,
            "STEP shell produced zero faces after conversion",
        ));
    }

    let exact_at_mm = step_exact_at(&vertices_mm);

    // Measure surface residual at vertices as well so gapped shells without
    // UNCERTAINTY_MEASURE_WITH_UNIT cannot sneak through with exact-looking edges.
    for sf in &step_faces {
        for &vi in &sf.outer {
            if let Some(d) = face_carrier_point_distance(&sf.carrier, vertices_mm[vi]) {
                if d.is_finite() {
                    observed_max_gap_mm = observed_max_gap_mm.max(d);
                }
            }
        }
        for h in &sf.holes {
            for &vi in h {
                if let Some(d) = face_carrier_point_distance(&sf.carrier, vertices_mm[vi]) {
                    if d.is_finite() {
                        observed_max_gap_mm = observed_max_gap_mm.max(d);
                    }
                }
            }
        }
    }

    if uncertainty_mm.is_none() && observed_max_gap_mm > exact_at_mm {
        return Err(refusal_cause(
            Backing::Inconclusive,
            RefusalKind::SeedUncertified,
            format!(
                "gapped STEP shell #{primary_id} has gap {observed_max_gap_mm:.3e} mm > exact_at {exact_at_mm:.3e} mm without UNCERTAINTY_MEASURE_WITH_UNIT"
            ),
        ));
    }

    // Check analytic band azimuthal winding and swap 2-ring outer/hole if needed.
    for sf in &mut step_faces {
        if sf.holes.len() == 1
            && analytic_band_needs_outer_hole_swap(
                &sf.carrier,
                &vertices_mm,
                &sf.outer,
                &sf.holes[0],
            )
        {
            std::mem::swap(&mut sf.outer, &mut sf.holes[0]);
            std::mem::swap(&mut sf.outer_carriers, &mut sf.hole_carriers[0]);
        }
    }

    // Split 2-loop periodic analytic bands (`Cylinder`, `Cone`, `Torus`) into two open
    // half-bands and attach exact `RationalNet`s to hole-free curved analytic faces so
    // adaptive tessellation refines curved interiors and rims within scale-aware deflection.
    step_faces = split_and_parameterize_analytic_faces(step_faces, &vertices_mm);

    let face_inputs: Vec<LeafFaceInput> = step_faces
        .iter()
        .map(|sf| {
            let (net, outer_uv, hole_uvs) = match &sf.carrier {
                FaceCarrier::Rational { net } => {
                    (Some(net.clone()), sf.outer_uv.clone(), sf.hole_uvs.clone())
                }
                FaceCarrier::Cylinder { net: Some(net), .. }
                | FaceCarrier::Cone { net: Some(net), .. }
                | FaceCarrier::Sphere { net: Some(net), .. }
                | FaceCarrier::Torus { net: Some(net), .. }
                    if sf.holes.is_empty() && net.loop_uv().len() == sf.outer.len() =>
                {
                    (Some(net.clone()), sf.outer_uv.clone(), Vec::new())
                }
                _ => (None, Vec::new(), Vec::new()),
            };
            LeafFaceInput {
                loop_: sf.outer.clone(),
                carriers: sf.outer_carriers.clone(),
                holes: sf.holes.clone(),
                hole_carriers: sf.hole_carriers.clone(),
                net,
                outer_uv,
                hole_uvs,
                carrier_id: None,
                span_uv_domain: None,
            }
        })
        .collect();

    let provenances: Vec<FaceProvenance> = (0..step_faces.len())
        .map(|idx| FaceProvenance::new(0, 0, idx as u32))
        .collect();

    let boundary =
        LeafBoundary::from_face_inputs(vertices_mm.clone(), face_inputs).ok_or_else(|| {
            refusal_cause(
                Backing::Disproven,
                RefusalKind::AssemblyNonManifold,
                format!(
                    "STEP shell #{primary_id} failed closed oriented manifold boundary validation"
                ),
            )
        })?;
    let mesh_realized = Realized::from_assembly(0, boundary.clone(), provenances.clone());

    let init_table = ResultTable::from_assembly(None, &boundary, &provenances);

    // Attach exact STEP FaceCarriers via replace_faces where from_assembly left Faceted
    // or where STEP specifies exact AnalyticChart carriers (Cylinder/Cone/Sphere/Torus/Plane).
    let mut removed = BTreeSet::new();
    let mut patches = Vec::new();
    for (fi, rface) in init_table.faces().iter().enumerate() {
        let Some(prov) = rface.provenance else {
            continue;
        };
        let step_idx = prov.source_face() as usize;
        let Some(sf) = step_faces.get(step_idx) else {
            continue;
        };
        let needs_attach = match (&rface.carrier, &sf.carrier) {
            (FaceCarrier::Plane { .. }, FaceCarrier::Plane { .. }) => false,
            (FaceCarrier::Rational { .. }, FaceCarrier::Rational { .. }) => false,
            _ => true,
        };
        if needs_attach {
            removed.insert(fi);
            patches.push(FacePatchSpec {
                id: rface.id,
                group_id: rface.group_id,
                carrier: sf.carrier.clone(),
                outer: rface.outer.clone(),
                holes: rface.holes.clone(),
                provenance: rface.provenance,
            });
        }
    }

    let final_table = if removed.is_empty() {
        init_table
    } else {
        let init_verts: Vec<[f64; 3]> = init_table.vertices().iter().map(|v| v.point).collect();
        init_table.replace_faces(init_verts, &removed, patches)?
    };

    let mut grade = ConstructionGrade::CERTIFIED;
    if let Some(u_mm) = uncertainty_mm {
        if observed_max_gap_mm > u_mm.max(exact_at_mm) {
            grade.join(&P2Grade::FloatDecided, observed_max_gap_mm);
        } else if u_mm > exact_at_mm {
            let eta = u_mm.max(observed_max_gap_mm);
            grade.join(&P2Grade::Snapped { eta }, eta);
        }
    }

    let realized = Realized::from_result_table(final_table).with_construction_grade(&grade);

    if !satisfies_grade_policy(realized.construction_grade(), &config.grade_policy) {
        return Err(refusal_cause(
            Backing::Inconclusive,
            RefusalKind::SeedUncertified,
            format!(
                "STEP solid #{} grade {} (eta={:.3e}) fails required policy {:?}",
                primary_id,
                grade_label(realized.construction_grade()),
                realized.construction_grade().max_eta(),
                config.grade_policy.required_p2_grade
            ),
        ));
    }

    let facts = realized_member_facts(&realized);
    if !facts.volume.is_finite() || !facts.area.is_finite() {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::NonFinite,
            "STEP solid produced non-finite volume or surface area",
        ));
    }
    if facts.volume <= 0.0 || facts.area <= 0.0 {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::WindingAuditFailed,
            format!(
                "STEP solid produced non-positive volume ({:.6e}) or area ({:.6e})",
                facts.volume, facts.area
            ),
        ));
    }

    let dx = facts.bbox[1][0] - facts.bbox[0][0];
    let dy = facts.bbox[1][1] - facts.bbox[0][1];
    let dz = facts.bbox[1][2] - facts.bbox[0][2];
    let bbox_diag = (dx * dx + dy * dy + dz * dz).sqrt();
    let deflection = (bbox_diag.is_finite() && bbox_diag > 0.0)
        .then(|| (5.0e-4 * bbox_diag).clamp(1.0e-7, 0.02)); // H-3: matches run.py _scale_aware_deflection
    let mesh_volume = realized_to_glb_mesh_with_tol(&mesh_realized, deflection)
        .ok()
        .map(|(mesh, _)| glb_mesh_signed_volume(&mesh).abs());

    Ok(ImportedSolid {
        name,
        realized,
        facts,
        unit_scale_to_mm,
        source_geometric_uncertainty_mm: uncertainty_mm,
        observed_max_gap_mm,
        face_losses: total_losses,
        mesh_volume,
    })
}

fn face_carrier_point_distance(carrier: &FaceCarrier, p: [f64; 3]) -> Option<f64> {
    match carrier {
        FaceCarrier::Plane { origin, normal, .. } => Some(dot3(sub3(p, *origin), *normal).abs()),
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            ..
        } => {
            let rel = sub3(p, *origin);
            let h = dot3(rel, *axis);
            let radial = norm3(sub3(rel, scale3(*axis, h)));
            Some((radial - radius).abs())
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            ..
        } => {
            let rel = sub3(p, *apex);
            let along = dot3(rel, *axis);
            let radial = norm3(sub3(rel, scale3(*axis, along)));
            let (s, c) = half_angle.sin_cos();
            Some((radial * c - along.abs() * s).abs())
        }
        FaceCarrier::Sphere { center, radius, .. } => {
            Some((norm3(sub3(p, *center)) - radius).abs())
        }
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            ..
        } => {
            let rel = sub3(p, *center);
            let h = dot3(rel, *axis);
            let radial = norm3(sub3(rel, scale3(*axis, h)));
            Some(((radial - major_radius).hypot(h) - minor_radius).abs())
        }
        FaceCarrier::Rational { .. } | FaceCarrier::Faceted => None,
    }
}

fn ring_azimuth_turn(
    origin: [f64; 3],
    axis: [f64; 3],
    vertices: &[[f64; 3]],
    ring: &[usize],
) -> f64 {
    if ring.len() < 3 {
        return 0.0;
    }
    let up = if axis[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let Some(e1) = normalize3(cross3(axis, up)) else {
        return 0.0;
    };
    let e2 = cross3(axis, e1);
    let ang_at = |p: [f64; 3]| -> f64 {
        let rel = sub3(p, origin);
        dot3(rel, e2).atan2(dot3(rel, e1))
    };
    let mut total = 0.0_f64;
    let mut prev = ang_at(vertices[ring[0]]);
    for &vi in ring.iter().skip(1).chain(std::iter::once(&ring[0])) {
        let cur = ang_at(vertices[vi]);
        let mut d = cur - prev;
        while d > PI {
            d -= TAU;
        }
        while d < -PI {
            d += TAU;
        }
        total += d;
        prev = cur;
    }
    total
}

fn analytic_band_needs_outer_hole_swap(
    carrier: &FaceCarrier,
    vertices: &[[f64; 3]],
    outer: &[usize],
    hole: &[usize],
) -> bool {
    let (origin, axis, outward) = match carrier {
        FaceCarrier::Cylinder {
            origin,
            axis,
            outward_radial,
            ..
        } => (*origin, *axis, *outward_radial),
        FaceCarrier::Cone {
            apex,
            axis,
            outward_radial,
            ..
        } => (*apex, *axis, *outward_radial),
        FaceCarrier::Torus {
            center,
            axis,
            outward_radial,
            ..
        } => (*center, *axis, *outward_radial),
        FaceCarrier::Sphere {
            center,
            outward_radial,
            ..
        } => (*center, [0.0, 0.0, 1.0], *outward_radial),
        FaceCarrier::Plane { .. } | FaceCarrier::Rational { .. } | FaceCarrier::Faceted => {
            return false;
        }
    };
    let t_outer = ring_azimuth_turn(origin, axis, vertices, outer);
    let t_hole = ring_azimuth_turn(origin, axis, vertices, hole);
    if outward {
        t_outer < -PI && t_hole > PI
    } else {
        t_outer > PI && t_hole < -PI
    }
}

fn split_and_parameterize_analytic_faces(
    step_faces: Vec<PreparedStepFace>,
    vertices_mm: &[[f64; 3]],
) -> Vec<PreparedStepFace> {
    let mut out = Vec::with_capacity(step_faces.len());
    for mut sf in step_faces {
        if sf.holes.len() == 1 {
            if let Some((h1, h2)) = try_split_analytic_periodic_band(&sf, vertices_mm) {
                for mut half in [h1, h2] {
                    attach_analytic_rational_net(&mut half, vertices_mm);
                    out.push(half);
                }
                continue;
            }
        }
        attach_analytic_rational_net(&mut sf, vertices_mm);
        out.push(sf);
    }
    out
}

fn axis_frame(axis: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let up = if axis[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let e1 = normalize3(cross3(axis, up))?;
    let e2 = normalize3(cross3(axis, e1))?;
    Some((e1, e2))
}

fn wrap_pi(mut d: f64) -> f64 {
    while d > PI {
        d -= TAU;
    }
    while d < -PI {
        d += TAU;
    }
    d
}

fn try_split_analytic_periodic_band(
    sf: &PreparedStepFace,
    vertices_mm: &[[f64; 3]],
) -> Option<(PreparedStepFace, PreparedStepFace)> {
    let (origin, axis, cut_class) = match &sf.carrier {
        FaceCarrier::Cylinder { origin, axis, .. } => (*origin, *axis, CarrierClass::Line),
        FaceCarrier::Cone { apex, axis, .. } => (*apex, *axis, CarrierClass::Line),
        FaceCarrier::Torus { center, axis, .. } => (*center, *axis, CarrierClass::Circle),
        _ => return None,
    };
    let a = &sf.outer;
    let b = sf.holes.first()?;
    if a.len() < 4 || b.len() < 4 || a.iter().any(|v| b.contains(v)) {
        return None;
    }
    let t_a = ring_azimuth_turn(origin, axis, vertices_mm, a);
    let t_b = ring_azimuth_turn(origin, axis, vertices_mm, b);
    if t_a.abs() <= PI || t_b.abs() <= PI || t_a * t_b >= 0.0 {
        return None;
    }
    let (e1, e2) = axis_frame(axis)?;
    let ang_of = |vi: usize| -> f64 {
        let rel = sub3(vertices_mm[vi], origin);
        dot3(rel, e2).atan2(dot3(rel, e1))
    };
    let dist2 = |u: usize, v: usize| -> f64 {
        let d = sub3(vertices_mm[u], vertices_mm[v]);
        dot3(d, d)
    };
    let na = a.len();
    let nb = b.len();
    let mid_a = na / 2;
    let ang0 = ang_of(a[0]);
    let angm = ang_of(a[mid_a]);
    let k0 = (0..nb).min_by(|&i, &j| {
        let da = wrap_pi(ang_of(b[i]) - ang0).abs();
        let db = wrap_pi(ang_of(b[j]) - ang0).abs();
        da.total_cmp(&db)
            .then_with(|| dist2(b[i], a[0]).total_cmp(&dist2(b[j], a[0])))
    })?;
    let k1 = (0..nb).filter(|&i| i != k0).min_by(|&i, &j| {
        let da = wrap_pi(ang_of(b[i]) - angm).abs();
        let db = wrap_pi(ang_of(b[j]) - angm).abs();
        da.total_cmp(&db)
            .then_with(|| dist2(b[i], a[mid_a]).total_cmp(&dist2(b[j], a[mid_a])))
    })?;

    let a_c = &sf.outer_carriers;
    let b_c = &sf.hole_carriers[0];

    let mut h1_v = Vec::with_capacity(mid_a + 1 + nb);
    let mut h1_c = Vec::with_capacity(mid_a + 1 + nb);
    for idx in 0..mid_a {
        h1_v.push(a[idx]);
        h1_c.push(a_c[idx]);
    }
    h1_v.push(a[mid_a]);
    h1_c.push(cut_class);
    let mut kb = k1;
    loop {
        h1_v.push(b[kb]);
        if kb == k0 {
            h1_c.push(cut_class);
            break;
        }
        h1_c.push(b_c[kb]);
        kb = (kb + 1) % nb;
    }

    let mut h2_v = Vec::with_capacity((na - mid_a) + 1 + nb);
    let mut h2_c = Vec::with_capacity((na - mid_a) + 1 + nb);
    for idx in mid_a..na {
        h2_v.push(a[idx]);
        h2_c.push(a_c[idx]);
    }
    h2_v.push(a[0]);
    h2_c.push(cut_class);
    let mut kb2 = k0;
    loop {
        h2_v.push(b[kb2]);
        if kb2 == k1 {
            h2_c.push(cut_class);
            break;
        }
        h2_c.push(b_c[kb2]);
        kb2 = (kb2 + 1) % nb;
    }

    if h1_v.len() < 4 || h2_v.len() < 4 {
        return None;
    }
    Some((
        PreparedStepFace {
            carrier: sf.carrier.clone(),
            outer: h1_v,
            outer_carriers: h1_c,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
        },
        PreparedStepFace {
            carrier: sf.carrier.clone(),
            outer: h2_v,
            outer_carriers: h2_c,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
        },
    ))
}

fn unwrap_angle_sequence(raw: &[f64]) -> (Vec<f64>, f64, f64) {
    let mut out = Vec::with_capacity(raw.len());
    let mut prev = raw[0];
    let mut lo = prev;
    let mut hi = prev;
    out.push(prev);
    for &a in raw.iter().skip(1) {
        let cur = prev + wrap_pi(a - prev);
        out.push(cur);
        lo = lo.min(cur);
        hi = hi.max(cur);
        prev = cur;
    }
    (out, lo, hi)
}

fn pad_periodic_angle_bounds(lo: f64, hi: f64) -> Option<(f64, f64)> {
    const ANG_PAD_MIN: f64 = 1.0e-4; // H-3: dimensionless radian padding floor
    const TAU_MARGIN: f64 = 2.0e-4; // H-3: dimensionless open-arc headroom below 2*pi
    const AVAIL_MARGIN: f64 = 1.0e-4; // H-3: dimensionless radian slack before seam
    let span = hi - lo;
    if !(span.is_finite() && span >= 0.0 && span <= TAU - TAU_MARGIN) {
        return None;
    }
    let avail = (TAU - AVAIL_MARGIN) - span;
    let pad = (span * 0.02).max(ANG_PAD_MIN).min(0.45 * avail);
    Some((lo - pad, hi + pad))
}

struct ArcNurbs1D {
    knots: Vec<f64>,
    cos_h: Vec<f64>,
    sin_h: Vec<f64>,
    weights: Vec<f64>,
}

fn quadratic_arc_1d(th0: f64, th1: f64) -> ArcNurbs1D {
    const MIN_ARC_RAD: f64 = 1.0e-5; // H-3: dimensionless radian arc floor
    let span = (th1 - th0).max(MIN_ARC_RAD);
    let n_arcs = ((span / (PI * 0.5)).ceil() as usize).clamp(1, 4);
    let dtheta = span / (n_arcs as f64);
    let w_mid = (0.5 * dtheta).cos();
    let mut knots = Vec::with_capacity(2 * n_arcs + 4);
    knots.extend_from_slice(&[0.0, 0.0, 0.0]);
    for a in 1..n_arcs {
        let u = (a as f64) / (n_arcs as f64);
        knots.push(u);
        knots.push(u);
    }
    knots.extend_from_slice(&[1.0, 1.0, 1.0]);
    let n_cp = 2 * n_arcs + 1;
    let mut cos_h = Vec::with_capacity(n_cp);
    let mut sin_h = Vec::with_capacity(n_cp);
    let mut weights = Vec::with_capacity(n_cp);
    for a in 0..n_arcs {
        let ta = th0 + (a as f64) * dtheta;
        let tb = th0 + ((a + 1) as f64) * dtheta;
        let tm = 0.5 * (ta + tb);
        if a == 0 {
            cos_h.push(ta.cos());
            sin_h.push(ta.sin());
            weights.push(1.0);
        }
        cos_h.push(tm.cos());
        sin_h.push(tm.sin());
        weights.push(w_mid);
        cos_h.push(tb.cos());
        sin_h.push(tb.sin());
        weights.push(1.0);
    }
    ArcNurbs1D {
        knots,
        cos_h,
        sin_h,
        weights,
    }
}

fn angle_to_quadratic_arc_u(theta: f64, th0: f64, th1: f64) -> f64 {
    const MIN_ARC_RAD: f64 = 1.0e-5; // H-3: dimensionless radian arc floor
    let span = (th1 - th0).max(MIN_ARC_RAD);
    let n_arcs = ((span / (PI * 0.5)).ceil() as usize).clamp(1, 4);
    let dtheta = span / (n_arcs as f64);
    let tan_quarter = (0.25 * dtheta).tan();
    if !(tan_quarter.is_finite() && tan_quarter.abs() > MIN_ARC_RAD * 0.1) {
        return ((theta - th0) / span).clamp(0.0, 1.0);
    }
    let rel = (theta - th0).clamp(0.0, span);
    let idx = ((rel / dtheta).floor() as usize).min(n_arcs - 1);
    let ta = th0 + (idx as f64) * dtheta;
    let tm = ta + 0.5 * dtheta;
    let u_signed = (0.5 * (theta - tm)).tan() / tan_quarter;
    let s_local = (0.5 * (1.0 + u_signed)).clamp(0.0, 1.0);
    (((idx as f64) + s_local) / (n_arcs as f64)).clamp(0.0, 1.0)
}

fn verify_analytic_net_loop(
    net: &RationalNet,
    outer: &[usize],
    vertices_mm: &[[f64; 3]],
    scale: f64,
) -> bool {
    const MIN_WEIGHT: f64 = 1.0e-6; // H-3: dimensionless positive NURBS weight floor
    const VERT_FIT_REL: f64 = 1.0e-5; // H-3: scale-relative vertex fit tolerance
    if net.loop_uv().len() != outer.len()
        || net
            .weights()
            .iter()
            .any(|&w| !(w.is_finite() && w > MIN_WEIGHT))
    {
        return false;
    }
    let tol = VERT_FIT_REL * scale.max(f64::MIN_POSITIVE);
    for (&vi, &uv) in outer.iter().zip(net.loop_uv().iter()) {
        let Some(ep) = net.eval_uv(uv) else {
            return false;
        };
        if norm3(sub3(ep, vertices_mm[vi])) > tol {
            return false;
        }
    }
    true
}

fn attach_analytic_rational_net(sf: &mut PreparedStepFace, vertices_mm: &[[f64; 3]]) {
    if !sf.holes.is_empty() || sf.outer.len() < 3 {
        return;
    }
    match &sf.carrier {
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            outward_radial,
            net: None,
        } => {
            let Some((e1, e2)) = axis_frame(*axis) else {
                return;
            };
            let mut raw_th = Vec::with_capacity(sf.outer.len());
            let mut zs = Vec::with_capacity(sf.outer.len());
            let mut z_min = f64::INFINITY;
            let mut z_max = f64::NEG_INFINITY;
            for &vi in &sf.outer {
                let rel = sub3(vertices_mm[vi], *origin);
                let z = dot3(rel, *axis);
                let rad = sub3(rel, scale3(*axis, z));
                raw_th.push(dot3(rad, e2).atan2(dot3(rad, e1)));
                zs.push(z);
                z_min = z_min.min(z);
                z_max = z_max.max(z);
            }
            let (ths, th_obs0, th_obs1) = unwrap_angle_sequence(&raw_th);
            let Some((th0, th1)) = pad_periodic_angle_bounds(th_obs0, th_obs1) else {
                return;
            };
            const DZ_REL_MIN: f64 = 1.0e-12; // H-3: radius-relative axial span floor
            const Z_PAD_REL: f64 = 1.0e-5; // H-3: radius-relative axial padding floor
            let dz_obs = z_max - z_min;
            if !(dz_obs.is_finite() && dz_obs > DZ_REL_MIN * radius.max(f64::MIN_POSITIVE)) {
                return;
            }
            let z_pad = (dz_obs * 0.02).max(Z_PAD_REL * *radius);
            let mut z0 = z_min - z_pad;
            let mut z1 = z_max + z_pad;
            let mut loop_uv: Vec<[f64; 2]> = zs
                .iter()
                .zip(ths.iter())
                .map(|(&z, &th)| [(z - z0) / (z1 - z0), angle_to_quadratic_arc_u(th, th0, th1)])
                .collect();
            if signed_uv_area(&loop_uv) < 0.0 {
                std::mem::swap(&mut z0, &mut z1);
                for uv in &mut loop_uv {
                    uv[0] = 1.0 - uv[0];
                }
            }
            let arc = quadratic_arc_1d(th0, th1);
            let nv = arc.weights.len();
            let mut points = Vec::with_capacity(2 * nv);
            let mut weights = Vec::with_capacity(2 * nv);
            for j in 0..nv {
                let w = arc.weights[j];
                let r_dir = add3(scale3(e1, arc.cos_h[j] / w), scale3(e2, arc.sin_h[j] / w));
                let radial = scale3(r_dir, *radius);
                for z in [z0, z1] {
                    points.push(add3(*origin, add3(scale3(*axis, z), radial)));
                    weights.push(w);
                }
            }
            let scale = (*radius).max(dz_obs);
            if let Some(net) = RationalNet::from_parts(
                1,
                2,
                vec![0.0, 0.0, 1.0, 1.0],
                arc.knots,
                points,
                weights,
                loop_uv.clone(),
            ) {
                if verify_analytic_net_loop(&net, &sf.outer, vertices_mm, scale) {
                    sf.carrier = FaceCarrier::Cylinder {
                        origin: *origin,
                        axis: *axis,
                        radius: *radius,
                        outward_radial: *outward_radial,
                        net: Some(net),
                    };
                    sf.outer_uv = loop_uv;
                }
            }
        }
        FaceCarrier::Cone {
            apex,
            axis,
            half_angle,
            outward_radial,
            net: None,
        } => {
            let Some((e1, e2)) = axis_frame(*axis) else {
                return;
            };
            let tan_a = half_angle.tan();
            if !(tan_a.is_finite() && tan_a > 0.0) {
                return;
            }
            let mut raw_th = Vec::with_capacity(sf.outer.len());
            let mut zs = Vec::with_capacity(sf.outer.len());
            let mut z_min = f64::INFINITY;
            let mut z_max = f64::NEG_INFINITY;
            for &vi in &sf.outer {
                let rel = sub3(vertices_mm[vi], *apex);
                let z = dot3(rel, *axis);
                let rad = sub3(rel, scale3(*axis, z));
                raw_th.push(dot3(rad, e2).atan2(dot3(rad, e1)));
                zs.push(z);
                z_min = z_min.min(z);
                z_max = z_max.max(z);
            }
            let (ths, th_obs0, th_obs1) = unwrap_angle_sequence(&raw_th);
            let Some((th0, th1)) = pad_periodic_angle_bounds(th_obs0, th_obs1) else {
                return;
            };
            const CONE_Z_REL_MIN: f64 = 1.0e-6; // H-3: apex clearance ratio
            const CONE_DZ_REL_MIN: f64 = 1.0e-12; // H-3: axial span ratio
            let dz_obs = z_max - z_min;
            if !(z_min > CONE_Z_REL_MIN * z_max.max(f64::MIN_POSITIVE)
                && dz_obs > CONE_DZ_REL_MIN * z_max)
            {
                return;
            }
            let z_pad = (dz_obs * 0.02).min(0.45 * z_min);
            let mut z0 = z_min - z_pad;
            let mut z1 = z_max + z_pad;
            let mut loop_uv: Vec<[f64; 2]> = zs
                .iter()
                .zip(ths.iter())
                .map(|(&z, &th)| [(z - z0) / (z1 - z0), angle_to_quadratic_arc_u(th, th0, th1)])
                .collect();
            if signed_uv_area(&loop_uv) < 0.0 {
                std::mem::swap(&mut z0, &mut z1);
                for uv in &mut loop_uv {
                    uv[0] = 1.0 - uv[0];
                }
            }
            let arc = quadratic_arc_1d(th0, th1);
            let nv = arc.weights.len();
            let mut points = Vec::with_capacity(2 * nv);
            let mut weights = Vec::with_capacity(2 * nv);
            for j in 0..nv {
                let w = arc.weights[j];
                let r_dir = add3(scale3(e1, arc.cos_h[j] / w), scale3(e2, arc.sin_h[j] / w));
                for z in [z0, z1] {
                    let r = z * tan_a;
                    points.push(add3(*apex, add3(scale3(*axis, z), scale3(r_dir, r))));
                    weights.push(w);
                }
            }
            let scale = z_max * tan_a.max(1.0);
            if let Some(net) = RationalNet::from_parts(
                1,
                2,
                vec![0.0, 0.0, 1.0, 1.0],
                arc.knots,
                points,
                weights,
                loop_uv.clone(),
            ) {
                if verify_analytic_net_loop(&net, &sf.outer, vertices_mm, scale) {
                    sf.carrier = FaceCarrier::Cone {
                        apex: *apex,
                        axis: *axis,
                        half_angle: *half_angle,
                        outward_radial: *outward_radial,
                        net: Some(net),
                    };
                    sf.outer_uv = loop_uv;
                }
            }
        }
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            outward_radial,
            net: None,
        } => {
            let Some((e1, e2)) = axis_frame(*axis) else {
                return;
            };
            let mut raw_th = Vec::with_capacity(sf.outer.len());
            let mut raw_ph = Vec::with_capacity(sf.outer.len());
            for &vi in &sf.outer {
                let rel = sub3(vertices_mm[vi], *center);
                let z = dot3(rel, *axis);
                let rad_v = sub3(rel, scale3(*axis, z));
                let r_maj = norm3(rad_v);
                raw_th.push(dot3(rad_v, e2).atan2(dot3(rad_v, e1)));
                raw_ph.push(z.atan2(r_maj - *major_radius));
            }
            let (ths, th_obs0, th_obs1) = unwrap_angle_sequence(&raw_th);
            let (phs, ph_obs0, ph_obs1) = unwrap_angle_sequence(&raw_ph);
            let (Some((th0, th1)), Some((ph0, ph1))) = (
                pad_periodic_angle_bounds(th_obs0, th_obs1),
                pad_periodic_angle_bounds(ph_obs0, ph_obs1),
            ) else {
                return;
            };
            let mut loop_uv: Vec<[f64; 2]> = ths
                .iter()
                .zip(phs.iter())
                .map(|(&th, &ph)| {
                    [
                        angle_to_quadratic_arc_u(th, th0, th1),
                        angle_to_quadratic_arc_u(ph, ph0, ph1),
                    ]
                })
                .collect();
            let flip_u = signed_uv_area(&loop_uv) < 0.0;
            if flip_u {
                for uv in &mut loop_uv {
                    uv[0] = 1.0 - uv[0];
                }
            }
            let mut arc_u = quadratic_arc_1d(th0, th1);
            if flip_u {
                arc_u.cos_h.reverse();
                arc_u.sin_h.reverse();
                arc_u.weights.reverse();
                arc_u.knots = arc_u.knots.iter().rev().map(|&k| 1.0 - k).collect();
            }
            let arc_v = quadratic_arc_1d(ph0, ph1);
            let nu = arc_u.weights.len();
            let nv = arc_v.weights.len();
            let mut points = Vec::with_capacity(nu * nv);
            let mut weights = Vec::with_capacity(nu * nv);
            for j in 0..nv {
                let wv = arc_v.weights[j];
                let r_h = *major_radius * wv + *minor_radius * arc_v.cos_h[j];
                let z_h = *minor_radius * arc_v.sin_h[j];
                for i in 0..nu {
                    let wu = arc_u.weights[i];
                    let w = wu * wv;
                    let xy = add3(
                        scale3(e1, r_h * arc_u.cos_h[i]),
                        scale3(e2, r_h * arc_u.sin_h[i]),
                    );
                    let p_h = add3(xy, scale3(*axis, wu * z_h));
                    points.push(add3(*center, scale3(p_h, 1.0 / w)));
                    weights.push(w);
                }
            }
            let scale = *major_radius + *minor_radius;
            if let Some(net) = RationalNet::from_parts(
                2,
                2,
                arc_u.knots,
                arc_v.knots,
                points,
                weights,
                loop_uv.clone(),
            ) {
                if verify_analytic_net_loop(&net, &sf.outer, vertices_mm, scale) {
                    sf.carrier = FaceCarrier::Torus {
                        center: *center,
                        axis: *axis,
                        major_radius: *major_radius,
                        minor_radius: *minor_radius,
                        outward_radial: *outward_radial,
                        net: Some(net),
                    };
                    sf.outer_uv = loop_uv;
                }
            }
        }
        FaceCarrier::Sphere {
            center,
            radius,
            outward_radial,
            net: None,
        } => {
            let mut sum_r = [0.0; 3];
            let mut dirs = Vec::with_capacity(sf.outer.len());
            for &vi in &sf.outer {
                let Some(d) = normalize3(sub3(vertices_mm[vi], *center)) else {
                    return;
                };
                sum_r = add3(sum_r, d);
                dirs.push(d);
            }
            let Some(n_cap) = normalize3(sum_r) else {
                return;
            };
            if dirs.iter().any(|&d| dot3(d, n_cap) <= -0.25) {
                return;
            }
            let Some((mut e1, mut e2)) = axis_frame(n_cap) else {
                return;
            };
            if dot3(cross3(e1, e2), n_cap) < 0.0 {
                e2 = scale3(e2, -1.0);
            }
            let mut us = Vec::with_capacity(dirs.len());
            let mut vs = Vec::with_capacity(dirs.len());
            let mut u_min = f64::INFINITY;
            let mut u_max = f64::NEG_INFINITY;
            let mut v_min = f64::INFINITY;
            let mut v_max = f64::NEG_INFINITY;
            for d in &dirs {
                let denom = 1.0 + dot3(*d, n_cap);
                if !(denom > 0.1) {
                    return;
                }
                let u = dot3(*d, e1) / denom;
                let v = dot3(*d, e2) / denom;
                us.push(u);
                vs.push(v);
                u_min = u_min.min(u);
                u_max = u_max.max(u);
                v_min = v_min.min(v);
                v_max = v_max.max(v);
            }
            const STEREO_PAD_MIN: f64 = 1.0e-4; // H-3: dimensionless stereographic pad floor
            const MIN_SPHERE_WEIGHT: f64 = 1.0e-6; // H-3: dimensionless positive NURBS weight floor
            let u_pad = ((u_max - u_min) * 0.02).max(STEREO_PAD_MIN);
            let v_pad = ((v_max - v_min) * 0.02).max(STEREO_PAD_MIN);
            let mut u0 = u_min - u_pad;
            let mut u1 = u_max + u_pad;
            let v0 = v_min - v_pad;
            let v1 = v_max + v_pad;
            let mut loop_uv: Vec<[f64; 2]> = us
                .iter()
                .zip(vs.iter())
                .map(|(&u, &v)| [(u - u0) / (u1 - u0), (v - v0) / (v1 - v0)])
                .collect();
            if signed_uv_area(&loop_uv) < 0.0 {
                e1 = scale3(e1, -1.0);
                let new_u0 = -u1;
                let new_u1 = -u0;
                u0 = new_u0;
                u1 = new_u1;
                for uv in &mut loop_uv {
                    uv[0] = 1.0 - uv[0];
                }
            }
            let su = [u0, 0.5 * (u0 + u1), u1];
            let su2 = [u0 * u0, u0 * u1, u1 * u1];
            let tv = [v0, 0.5 * (v0 + v1), v1];
            let tv2 = [v0 * v0, v0 * v1, v1 * v1];
            let mut points = Vec::with_capacity(9);
            let mut weights = Vec::with_capacity(9);
            for j in 0..3 {
                for i in 0..3 {
                    let w = 1.0 + su2[i] + tv2[j];
                    if !(w.is_finite() && w > MIN_SPHERE_WEIGHT) {
                        return;
                    }
                    let xh = 2.0 * su[i];
                    let yh = 2.0 * tv[j];
                    let zh = 1.0 - su2[i] - tv2[j];
                    let pt = add3(
                        *center,
                        scale3(
                            add3(scale3(e1, xh), add3(scale3(e2, yh), scale3(n_cap, zh))),
                            *radius / w,
                        ),
                    );
                    points.push(pt);
                    weights.push(w);
                }
            }
            let bez = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            if let Some(net) =
                RationalNet::from_parts(2, 2, bez.clone(), bez, points, weights, loop_uv.clone())
            {
                if verify_analytic_net_loop(&net, &sf.outer, vertices_mm, *radius) {
                    sf.carrier = FaceCarrier::Sphere {
                        center: *center,
                        radius: *radius,
                        outward_radial: *outward_radial,
                        net: Some(net),
                    };
                    sf.outer_uv = loop_uv;
                }
            }
        }
        _ => {}
    }
}

fn glb_mesh_signed_volume(mesh: &GlbMesh) -> f64 {
    let mut sum6 = 0.0_f64;
    for tri in mesh.indices.chunks_exact(3) {
        let i0 = 3 * tri[0] as usize;
        let i1 = 3 * tri[1] as usize;
        let i2 = 3 * tri[2] as usize;
        let ax = mesh.positions[i0] as f64;
        let ay = mesh.positions[i0 + 1] as f64;
        let az = mesh.positions[i0 + 2] as f64;
        let bx = mesh.positions[i1] as f64;
        let by = mesh.positions[i1 + 1] as f64;
        let bz = mesh.positions[i1 + 2] as f64;
        let cx = mesh.positions[i2] as f64;
        let cy = mesh.positions[i2 + 1] as f64;
        let cz = mesh.positions[i2 + 2] as f64;
        sum6 += ax * (by * cz - bz * cy) - ay * (bx * cz - bz * cx) + az * (bx * cy - by * cx);
    }
    sum6 / 6.0
}

struct SubdividedEdge {
    v_start: usize,
    v_end: usize,
    interior: Vec<usize>,
    class: CarrierClass,
}

fn subdivide_shell_edges(
    cshell: &CompressedShell<Point3, Curve3D, Surface>,
    v_offset: usize,
    scale: f64,
    config: &StepImportConfig,
    vertices_mm: &mut Vec<[f64; 3]>,
) -> Result<Vec<SubdividedEdge>, Cause> {
    let mut out = Vec::with_capacity(cshell.edges.len());
    for edge in &cshell.edges {
        let v_start = v_offset + edge.vertices.0;
        let v_end = v_offset + edge.vertices.1;
        let p0 = cshell.vertices[edge.vertices.0];
        let p1 = cshell.vertices[edge.vertices.1];
        let mut interior = Vec::new();
        let class = match &edge.curve {
            Curve3D::Line(_) => CarrierClass::Line,
            Curve3D::Polyline(poly) => {
                for p in poly.iter().skip(1).take(poly.len().saturating_sub(2)) {
                    interior.push(vertices_mm.len());
                    vertices_mm.push(pt_to_arr(*p, scale));
                }
                CarrierClass::Line
            }
            Curve3D::Conic(conic) => {
                let (t0, t1) = conic.range_tuple();
                let n_seg = if v_start == v_end {
                    config.closed_edge_segments.max(8)
                } else {
                    let span = (t1 - t0).abs();
                    ((span / config.max_arc_step_rad).ceil() as usize)
                        .clamp(4, config.closed_edge_segments.max(8))
                };
                let (ts, te) =
                    directed_param_endpoints(&edge.curve, t0, t1, p0, p1, v_start == v_end);
                for k in 1..n_seg {
                    let t = ts + (te - ts) * (k as f64) / (n_seg as f64);
                    let pt = conic.subs(t);
                    interior.push(vertices_mm.len());
                    vertices_mm.push(pt_to_arr(pt, scale));
                }
                match conic {
                    Conic3D::Circle(_) => CarrierClass::Circle,
                    _ => CarrierClass::Conic,
                }
            }
            Curve3D::BSplineCurve(_) | Curve3D::NurbsCurve(_) | Curve3D::PCurve(_) => {
                let (t0, t1) = edge.curve.range_tuple();
                let n_seg = if v_start == v_end {
                    config.closed_edge_segments.max(12)
                } else {
                    let span_count = match &edge.curve {
                        Curve3D::BSplineCurve(b) => {
                            let kv = b.knot_vec();
                            kv.as_slice()
                                .windows(2)
                                .filter(|w| w[1] > w[0])
                                .count()
                                .max(1)
                        }
                        Curve3D::NurbsCurve(n) => {
                            let kv = n.knot_vec();
                            kv.as_slice()
                                .windows(2)
                                .filter(|w| w[1] > w[0])
                                .count()
                                .max(1)
                        }
                        _ => 4,
                    };
                    (span_count * 4).clamp(6, config.closed_edge_segments.max(16))
                };
                let (ts, te) =
                    directed_param_endpoints(&edge.curve, t0, t1, p0, p1, v_start == v_end);
                for k in 1..n_seg {
                    let t = ts + (te - ts) * (k as f64) / (n_seg as f64);
                    let pt = edge.curve.subs(t);
                    interior.push(vertices_mm.len());
                    vertices_mm.push(pt_to_arr(pt, scale));
                }
                CarrierClass::Spline
            }
        };
        out.push(SubdividedEdge {
            v_start,
            v_end,
            interior,
            class,
        });
    }
    Ok(out)
}

fn directed_param_endpoints(
    curve: &Curve3D,
    t0: f64,
    t1: f64,
    p0: Point3,
    p1: Point3,
    is_closed: bool,
) -> (f64, f64) {
    if is_closed {
        return (t0, t1);
    }
    let c0 = curve.subs(t0);
    let c1 = curve.subs(t1);
    let d_fwd = (c0 - p0).magnitude() + (c1 - p1).magnitude();
    let d_rev = (c0 - p1).magnitude() + (c1 - p0).magnitude();
    if d_fwd <= d_rev { (t0, t1) } else { (t1, t0) }
}

struct PreparedStepFace {
    carrier: FaceCarrier,
    outer: Vec<usize>,
    outer_carriers: Vec<CarrierClass>,
    holes: Vec<Vec<usize>>,
    hole_carriers: Vec<Vec<CarrierClass>>,
    outer_uv: Vec<[f64; 2]>,
    hole_uvs: Vec<Vec<[f64; 2]>>,
}

fn wire_to_vertices_and_carriers(
    wire: &[CompressedEdgeIndex],
    sub_edges: &[SubdividedEdge],
) -> (Vec<usize>, Vec<CarrierClass>) {
    let mut verts = Vec::new();
    let mut classes = Vec::new();
    for ce in wire {
        let se = &sub_edges[ce.index];
        if ce.orientation {
            verts.push(se.v_start);
            classes.push(se.class);
            for &iv in &se.interior {
                verts.push(iv);
                classes.push(se.class);
            }
        } else {
            verts.push(se.v_end);
            classes.push(se.class);
            for &iv in se.interior.iter().rev() {
                verts.push(iv);
                classes.push(se.class);
            }
        }
    }
    (verts, classes)
}

/// Splits a single topological wire containing cancelling back-and-forth seam
/// edges into disjoint simple loops (e.g. a full periodic cylinder wall's
/// `[seam+, top_circle, seam-, bot_circle]` into `[top_circle]` and `[bot_circle]`).
fn strip_cancelling_seams(wire: Vec<CompressedEdgeIndex>) -> Vec<Vec<CompressedEdgeIndex>> {
    fn recurse(w: Vec<CompressedEdgeIndex>, out: &mut Vec<Vec<CompressedEdgeIndex>>) {
        let n = w.len();
        for i in 0..n {
            for j in (i + 1)..n {
                if w[i].index == w[j].index && w[i].orientation != w[j].orientation {
                    let inner: Vec<CompressedEdgeIndex> = w[i + 1..j].to_vec();
                    let mut outer: Vec<CompressedEdgeIndex> = Vec::with_capacity(n - (j - i + 1));
                    outer.extend_from_slice(&w[j + 1..]);
                    outer.extend_from_slice(&w[..i]);
                    if !inner.is_empty() {
                        recurse(inner, out);
                    }
                    if !outer.is_empty() {
                        recurse(outer, out);
                    }
                    return;
                }
            }
        }
        if !w.is_empty() {
            out.push(w);
        }
    }
    let mut out = Vec::new();
    recurse(wire, &mut out);
    out
}

fn ordered_face_wires(face: &CompressedFace<Surface>) -> Vec<Vec<CompressedEdgeIndex>> {
    let mut wires: Vec<Vec<CompressedEdgeIndex>> = face.boundaries.clone();
    if !face.orientation {
        for wire in &mut wires {
            wire.reverse();
            for ce in wire.iter_mut() {
                ce.orientation = !ce.orientation;
            }
        }
    }
    if let OuterBoundStanding::Declared { bound_index, .. } = face.provenance.outer_bound {
        let idx = bound_index as usize;
        if idx > 0 && idx < wires.len() {
            wires.swap(0, idx);
        }
    }
    wires
}

fn prepare_step_face(
    face: &CompressedFace<Surface>,
    _cshell: &CompressedShell<Point3, Curve3D, Surface>,
    sub_edges: &[SubdividedEdge],
    _v_offset: usize,
    scale: f64,
    diag_native: f64,
    vertices_mm: &mut Vec<[f64; 3]>,
    out_faces: &mut Vec<PreparedStepFace>,
) -> Result<(), Cause> {
    let mut surface = face.surface.clone();
    if !face.orientation {
        surface.invert();
    }

    let wires = ordered_face_wires(face);

    // Handle untrimmed full closed Sphere (`VERTEX_LOOP` collapsed all wires).
    if wires.is_empty() {
        if let Surface::ElementarySurface(ElementarySurface::Sphere(sph)) = &surface {
            emit_octant_sphere_patches(sph, scale, vertices_mm, out_faces);
            return Ok(());
        }
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::AssemblyNonManifold,
            "non-sphere STEP face has no boundary wires",
        ));
    }

    // Preliminary vertex loop sample for analytic detection & outward sign.
    let (sample_verts, _) = wire_to_vertices_and_carriers(&wires[0], sub_edges);
    if sample_verts.len() < 3 {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::AssemblyNonManifold,
            "STEP face boundary loop has fewer than 3 vertices",
        ));
    }
    let sample_pts_mm: Vec<[f64; 3]> = sample_verts.iter().map(|&vi| vertices_mm[vi]).collect();

    // Try classifying as an exact Analytic carrier (`Plane`, `Cylinder`, `Cone`, `Sphere`, `Torus`).
    if let Some(carrier) = try_analytic_carrier(&surface, &sample_pts_mm, scale)? {
        // On analytic periodic bands, strip any single-wire cancelling seam so
        // `AnalyticChart::loops_unwrapped` integrates cleanly without 2*pi seam jumps.
        let mut clean_wires = Vec::new();
        for w in wires {
            let split = strip_cancelling_seams(w);
            if split.is_empty() {
                continue;
            }
            for s in split {
                clean_wires.push(s);
            }
        }
        if clean_wires.is_empty() {
            return Err(refusal_cause(
                Backing::Disproven,
                RefusalKind::AssemblyNonManifold,
                "analytic STEP face collapsed after seam stripping",
            ));
        }

        let mut loops = Vec::with_capacity(clean_wires.len());
        let mut carriers_per_loop = Vec::with_capacity(clean_wires.len());
        for w in &clean_wires {
            let (v, c) = wire_to_vertices_and_carriers(w, sub_edges);
            if v.len() < 3 {
                return Err(refusal_cause(
                    Backing::Disproven,
                    RefusalKind::AssemblyNonManifold,
                    "analytic STEP face loop has fewer than 3 vertices",
                ));
            }
            loops.push(v);
            carriers_per_loop.push(c);
        }

        // If a Plane declared no `FACE_OUTER_BOUND` and has multiple loops, pick the
        // loop with largest positive signed area along `normal` as outer.
        if let FaceCarrier::Plane { normal, .. } = &carrier {
            if loops.len() > 1
                && !matches!(
                    face.provenance.outer_bound,
                    OuterBoundStanding::Declared { .. }
                )
            {
                let mut best_idx = 0usize;
                let mut best_area = f64::NEG_INFINITY;
                for (li, lv) in loops.iter().enumerate() {
                    let a = signed_planar_area(vertices_mm, lv, *normal);
                    if a > best_area {
                        best_area = a;
                        best_idx = li;
                    }
                }
                if best_idx != 0 {
                    loops.swap(0, best_idx);
                    carriers_per_loop.swap(0, best_idx);
                }
            }
        }

        let outer = loops.remove(0);
        let outer_carriers = carriers_per_loop.remove(0);
        out_faces.push(PreparedStepFace {
            carrier,
            outer,
            outer_carriers,
            holes: loops,
            hole_carriers: carriers_per_loop,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
        });
        return Ok(());
    }

    // Non-analytic surface (`BSplineSurface`, `NurbsSurface`, `ExtrudedCurve`,
    // `RevolutedCurve`, `OffsetSurface`, or fallback `DegenerateTorus`): convert to exact `RationalNet`.
    if wires.len() == 1 {
        if let Some(split_faces) = try_split_seamed_non_analytic_face(
            &surface,
            &wires[0],
            sub_edges,
            vertices_mm,
            scale,
            diag_native,
        )? {
            out_faces.extend(split_faces);
            return Ok(());
        }
    }

    let mut loops = Vec::with_capacity(wires.len());
    let mut carriers_per_loop = Vec::with_capacity(wires.len());
    for w in &wires {
        let (v, c) = wire_to_vertices_and_carriers(w, sub_edges);
        if v.len() < 3 {
            return Err(refusal_cause(
                Backing::Disproven,
                RefusalKind::AssemblyNonManifold,
                "rational STEP face loop has fewer than 3 vertices",
            ));
        }
        loops.push(v);
        carriers_per_loop.push(c);
    }

    let outer_declared = matches!(
        face.provenance.outer_bound,
        OuterBoundStanding::Declared { .. }
    );
    let (net, outer_uv, hole_uvs) = surface_to_rational_net(
        &surface,
        &mut loops,
        &mut carriers_per_loop,
        outer_declared,
        vertices_mm,
        scale,
        diag_native,
    )?;

    let outer = loops.remove(0);
    let outer_carriers = carriers_per_loop.remove(0);
    out_faces.push(PreparedStepFace {
        carrier: FaceCarrier::Rational { net },
        outer,
        outer_carriers,
        holes: loops,
        hole_carriers: carriers_per_loop,
        outer_uv,
        hole_uvs,
    });
    Ok(())
}

fn try_split_seamed_non_analytic_face(
    surface: &Surface,
    wire: &[CompressedEdgeIndex],
    sub_edges: &[SubdividedEdge],
    vertices_mm: &[[f64; 3]],
    scale: f64,
    diag_native: f64,
) -> Result<Option<Vec<PreparedStepFace>>, Cause> {
    let n = wire.len();
    let mut seam_pair = None;
    'outer_search: for i in 0..n {
        for j in (i + 1)..n {
            if wire[i].index == wire[j].index && wire[i].orientation != wire[j].orientation {
                seam_pair = Some((i, j));
                break 'outer_search;
            }
        }
    }
    let Some((i, j)) = seam_pair else {
        return Ok(None);
    };
    let mut k = 1usize;
    while i + k < j - k + 1
        && wire[i + k].index == wire[j - k].index
        && wire[i + k].orientation != wire[j - k].orientation
    {
        k += 1;
    }
    let seam_edges = &wire[i..i + k];
    let inner_edges = &wire[i + k..=j - k];
    let mut outer_edges = Vec::with_capacity(n - (j - i + 1));
    outer_edges.extend_from_slice(&wire[j + 1..]);
    outer_edges.extend_from_slice(&wire[..i]);
    if inner_edges.is_empty() || outer_edges.is_empty() {
        return Ok(None);
    }

    let (seam_verts, seam_c) = wire_to_vertices_and_carriers(seam_edges, sub_edges);
    let (a_verts, a_c) = wire_to_vertices_and_carriers(inner_edges, sub_edges);
    let (b_verts, b_c) = wire_to_vertices_and_carriers(&outer_edges, sub_edges);
    if seam_verts.is_empty()
        || a_verts.len() < 3
        || b_verts.len() < 3
        || seam_verts[0] != b_verts[0]
    {
        return Ok(None);
    }

    let mid_a = a_verts.len() / 2;
    let p_a = vertices_mm[a_verts[mid_a]];
    let mut mid_b = 1usize;
    let mut best_d2 = f64::INFINITY;
    for idx in 1..b_verts.len() {
        let p_b = vertices_mm[b_verts[idx]];
        let dx = p_b[0] - p_a[0];
        let dy = p_b[1] - p_a[1];
        let dz = p_b[2] - p_a[2];
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2 < best_d2 {
            best_d2 = d2;
            mid_b = idx;
        }
    }

    // Half 1: seam_fwd -> loop_a[0..mid_a] -> cut(mid_a->mid_b) -> loop_b[mid_b..nb]
    let mut h1_verts = Vec::with_capacity(seam_verts.len() + mid_a + 1 + (b_verts.len() - mid_b));
    let mut h1_c = Vec::with_capacity(h1_verts.capacity());
    h1_verts.extend_from_slice(&seam_verts);
    h1_c.extend_from_slice(&seam_c);
    h1_verts.extend_from_slice(&a_verts[..mid_a]);
    h1_c.extend_from_slice(&a_c[..mid_a]);
    h1_verts.push(a_verts[mid_a]);
    h1_c.push(CarrierClass::Spline);
    h1_verts.extend_from_slice(&b_verts[mid_b..]);
    h1_c.extend_from_slice(&b_c[mid_b..]);

    // Half 2: seam_rev -> loop_b[0..mid_b] -> cut(mid_b->mid_a) -> loop_a[mid_a..na]
    let mut h2_verts = Vec::with_capacity(seam_verts.len() + mid_b + 1 + (a_verts.len() - mid_a));
    let mut h2_c = Vec::with_capacity(h2_verts.capacity());
    h2_verts.push(a_verts[0]);
    for &sv in seam_verts[1..].iter().rev() {
        h2_verts.push(sv);
    }
    for &sc in seam_c.iter().rev() {
        h2_c.push(sc);
    }
    h2_verts.extend_from_slice(&b_verts[..mid_b]);
    h2_c.extend_from_slice(&b_c[..mid_b]);
    h2_verts.push(b_verts[mid_b]);
    h2_c.push(CarrierClass::Spline);
    h2_verts.extend_from_slice(&a_verts[mid_a..]);
    h2_c.extend_from_slice(&a_c[mid_a..]);

    let mut out = Vec::with_capacity(2);
    for (verts, carriers) in [(h1_verts, h1_c), (h2_verts, h2_c)] {
        let mut loop_slice = [verts];
        let mut carrier_slice = [carriers];
        let (net, outer_uv, _) = surface_to_rational_net(
            surface,
            &mut loop_slice,
            &mut carrier_slice,
            true,
            vertices_mm,
            scale,
            diag_native,
        )?;
        let [outer] = loop_slice;
        let [carriers] = carrier_slice;
        out.push(PreparedStepFace {
            carrier: FaceCarrier::Rational { net },
            outer,
            outer_carriers: carriers,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            outer_uv,
            hole_uvs: Vec::new(),
        });
    }
    Ok(Some(out))
}

fn signed_planar_area(vertices: &[[f64; 3]], loop_idx: &[usize], normal: [f64; 3]) -> f64 {
    if loop_idx.len() < 3 {
        return 0.0;
    }
    let origin = vertices[loop_idx[0]];
    let mut acc = [0.0; 3];
    for k in 1..loop_idx.len() - 1 {
        let e1 = sub3(vertices[loop_idx[k]], origin);
        let e2 = sub3(vertices[loop_idx[k + 1]], origin);
        acc = add3(acc, cross3(e1, e2));
    }
    0.5 * dot3(acc, normal)
}

fn emit_octant_sphere_patches(
    sph: &step_geometry::SphericalSurface,
    scale: f64,
    vertices_mm: &mut Vec<[f64; 3]>,
    out_faces: &mut Vec<PreparedStepFace>,
) {
    let sph_ent = sph.entity().0;
    let tr = sph.transform();
    let center_nat = tr.transform_point(sph_ent.center());
    let p_sample_nat =
        tr.transform_point(sph_ent.center() + Vector3::new(sph_ent.radius(), 0.0, 0.0));
    let center = pt_to_arr(center_nat, scale);
    let radius = (p_sample_nat - center_nat).magnitude() * scale;
    let p_sample = pt_to_arr(p_sample_nat, scale);
    let outward_radial = match step_surface_outward_normal_at(sph, &[p_sample], scale) {
        Some((_, n_step)) => dot3(n_step, sub3(p_sample, center)) >= 0.0,
        None => {
            dot3(
                vec_to_arr(sph.normal(PI * 0.5, 0.0)),
                sub3(p_sample, center),
            ) >= 0.0
        }
    };

    let mut pts = [[0.0; 3]; 6];
    let axes = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let mut axis_v = [0usize; 6];
    for i in 0..6 {
        pts[i] = add3(center, scale3(axes[i], radius));
        axis_v[i] = vertices_mm.len();
        vertices_mm.push(pts[i]);
    }

    const N_ARC: usize = 8;
    let mut edge_cache: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    let mut get_arc = |a: usize, b: usize, verts: &mut Vec<[f64; 3]>| -> Vec<usize> {
        let key = if a < b { (a, b) } else { (b, a) };
        if let Some(seq) = edge_cache.get(&key) {
            return if a < b {
                seq.clone()
            } else {
                seq.iter().copied().rev().collect()
            };
        }
        let va = axes[key.0];
        let vb = axes[key.1];
        let mut seq = Vec::with_capacity(N_ARC - 1);
        for k in 1..N_ARC {
            let ang = (PI * 0.5) * (k as f64) / (N_ARC as f64);
            let dir = add3(scale3(va, ang.cos()), scale3(vb, ang.sin()));
            let idx = verts.len();
            verts.push(add3(center, scale3(dir, radius)));
            seq.push(idx);
        }
        edge_cache.insert(key, seq.clone());
        if a < b {
            seq
        } else {
            seq.into_iter().rev().collect()
        }
    };

    // 8 spherical octants oriented outward (or reversed for inward cavity).
    let octants = [
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ];
    let carrier = FaceCarrier::Sphere {
        center,
        radius,
        outward_radial,
        net: None,
    };
    for mut tri in octants {
        if !outward_radial {
            tri.swap(1, 2);
        }
        let mut loop_v = Vec::with_capacity(3 * N_ARC);
        for side in 0..3 {
            let a = tri[side];
            let b = tri[(side + 1) % 3];
            loop_v.push(axis_v[a]);
            loop_v.extend(get_arc(a, b, vertices_mm));
        }
        let outer_carriers = vec![CarrierClass::Circle; loop_v.len()];
        out_faces.push(PreparedStepFace {
            carrier: carrier.clone(),
            outer: loop_v,
            outer_carriers,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
        });
    }
}

fn step_surface_outward_normal_at<S>(
    surf: &S,
    pts_mm: &[[f64; 3]],
    scale: f64,
) -> Option<([f64; 3], [f64; 3])>
where
    S: ParametricSurface3D + SearchNearestParameter<D2, Point = Point3>,
{
    let inv_scale = 1.0 / scale;
    for &p_mm in pts_mm {
        let p_nat = arr_to_pt(p_mm, inv_scale);
        if let Some((u, v)) = surf.search_nearest_parameter(p_nat, None, 100) {
            let n = surf.normal(u, v);
            if let Some(n_unit) = normalize3(vec_to_arr(n)) {
                return Some((p_mm, n_unit));
            }
        }
    }
    None
}

fn try_analytic_carrier(
    surface: &Surface,
    sample_pts_mm: &[[f64; 3]],
    scale: f64,
) -> Result<Option<FaceCarrier>, Cause> {
    match surface {
        Surface::ElementarySurface(ElementarySurface::Plane(pl)) => {
            plane_to_carrier(pl, sample_pts_mm, scale).map(Some)
        }
        Surface::ElementarySurface(ElementarySurface::CylindricalSurface(cyl)) => {
            cylinder_from_surf(cyl, sample_pts_mm, scale).map(Some)
        }
        Surface::ElementarySurface(ElementarySurface::ConicalSurface(cone)) => {
            cone_from_surf(cone, sample_pts_mm, scale).map(Some)
        }
        Surface::ElementarySurface(ElementarySurface::Sphere(sph)) => {
            sphere_from_surf(sph, sample_pts_mm, scale).map(Some)
        }
        Surface::ElementarySurface(ElementarySurface::ToroidalSurface(tor)) => {
            torus_from_inner_parts(tor, tor.entity(), tor.transform(), sample_pts_mm, scale)
                .map(Some)
        }
        Surface::ElementarySurface(ElementarySurface::DegenerateToroidalSurface(dtor)) => {
            let tor_cand = torus_from_inner_parts(
                dtor,
                dtor.entity().inner(),
                dtor.transform(),
                sample_pts_mm,
                scale,
            )?;
            if let FaceCarrier::Torus {
                major_radius,
                minor_radius,
                ..
            } = &tor_cand
            {
                if *major_radius >= *minor_radius {
                    return Ok(Some(tor_cand));
                }
            }
            Ok(None)
        }
        Surface::SweptCurve(SweptCurve::ExtrudedCurve(ext)) => {
            let ev = ext.extruding_vector();
            let Some(ev_dir) = normalize3(vec_to_arr(ev)) else {
                return Ok(None);
            };
            match ext.entity_curve() {
                Curve3D::Line(line) => {
                    let origin = pt_to_arr(line.0, scale);
                    let u_raw = vec_to_arr(line.1 - line.0);
                    if let (Some(u_axis), Some(n_raw)) =
                        (normalize3(u_raw), normalize3(cross3(u_raw, ev_dir)))
                    {
                        let n_step = step_surface_outward_normal_at(ext, sample_pts_mm, scale)
                            .map(|(_, n)| n)
                            .unwrap_or(n_raw);
                        let normal = if dot3(n_raw, n_step) >= 0.0 {
                            n_raw
                        } else {
                            scale3(n_raw, -1.0)
                        };
                        let v_axis = normalize3(cross3(normal, u_axis)).unwrap_or(ev_dir);
                        return Ok(Some(FaceCarrier::Plane {
                            origin,
                            normal,
                            u_axis,
                            v_axis,
                        }));
                    }
                    Ok(None)
                }
                Curve3D::Conic(Conic3D::Circle(circ)) => {
                    let c0 = circ.subs(0.0);
                    let c1 = circ.subs(PI * 0.5);
                    let c2 = circ.subs(PI);
                    let center_nat = c0 + (c2 - c0) * 0.5;
                    let r0 = c0 - center_nat;
                    let r1 = c1 - center_nat;
                    let Some(c_norm) = normalize3(vec_to_arr(r0.cross(r1))) else {
                        return Ok(None);
                    };
                    const COS_PAR: f64 = 1.0 - 1.0e-8; // H-3: unit-normal parallelism check
                    if dot3(c_norm, ev_dir).abs() >= COS_PAR {
                        let radius = r0.magnitude() * scale;
                        let origin = pt_to_arr(center_nat, scale);
                        let cand = FaceCarrier::Cylinder {
                            origin,
                            axis: c_norm,
                            radius,
                            outward_radial: true,
                            net: None,
                        };
                        let outward_radial =
                            match step_surface_outward_normal_at(ext, sample_pts_mm, scale) {
                                Some((p_mm, n_step)) => {
                                    let n_cand = cand.outward_normal_at(p_mm).unwrap_or(n_step);
                                    dot3(n_step, n_cand) >= 0.0
                                }
                                None => true,
                            };
                        return Ok(Some(FaceCarrier::Cylinder {
                            origin,
                            axis: c_norm,
                            radius,
                            outward_radial,
                            net: None,
                        }));
                    }
                    Ok(None)
                }
                _ => Ok(None),
            }
        }
        Surface::SweptCurve(SweptCurve::RevolutedCurve(rev)) => {
            if let Curve3D::Line(line) = rev.entity().entity_curve() {
                let tr = rev.transform();
                let origin_w = pt_to_arr(tr.transform_point(rev.entity().origin()), scale);
                let Some(axis_w) = normalize3(vec_to_arr(tr.transform_vector(rev.entity().axis())))
                else {
                    return Ok(None);
                };
                let p0 = pt_to_arr(tr.transform_point(line.0), scale);
                let p1 = pt_to_arr(tr.transform_point(line.1), scale);
                let Some(dline) = normalize3(sub3(p1, p0)) else {
                    return Ok(None);
                };
                const COS_EPS: f64 = 1.0e-9; // H-3: dimensionless direction cosine threshold
                const SLOPE_EPS: f64 = 1.0e-12; // H-3: dimensionless cone slope threshold
                let cos_ang = dot3(dline, axis_w).abs();
                if cos_ang <= COS_EPS {
                    let n_step = step_surface_outward_normal_at(rev, sample_pts_mm, scale)
                        .map(|(_, n)| n)
                        .unwrap_or(axis_w);
                    let normal = if dot3(axis_w, n_step) >= 0.0 {
                        axis_w
                    } else {
                        scale3(axis_w, -1.0)
                    };
                    let u_axis = dline;
                    let v_axis = normalize3(cross3(normal, u_axis)).unwrap_or([0.0, 1.0, 0.0]);
                    return Ok(Some(FaceCarrier::Plane {
                        origin: p0,
                        normal,
                        u_axis,
                        v_axis,
                    }));
                } else if cos_ang >= 1.0 - COS_EPS {
                    let rel = sub3(p0, origin_w);
                    let radial = sub3(rel, scale3(axis_w, dot3(rel, axis_w)));
                    let radius = norm3(radial);
                    let cand = FaceCarrier::Cylinder {
                        origin: origin_w,
                        axis: axis_w,
                        radius,
                        outward_radial: true,
                        net: None,
                    };
                    let outward_radial =
                        match step_surface_outward_normal_at(rev, sample_pts_mm, scale) {
                            Some((p_mm, n_step)) => {
                                dot3(n_step, cand.outward_normal_at(p_mm).unwrap_or(n_step)) >= 0.0
                            }
                            None => true,
                        };
                    return Ok(Some(FaceCarrier::Cylinder {
                        origin: origin_w,
                        axis: axis_w,
                        radius,
                        outward_radial,
                        net: None,
                    }));
                } else {
                    let r0_vec = sub3(
                        sub3(p0, origin_w),
                        scale3(axis_w, dot3(sub3(p0, origin_w), axis_w)),
                    );
                    let r1_vec = sub3(
                        sub3(p1, origin_w),
                        scale3(axis_w, dot3(sub3(p1, origin_w), axis_w)),
                    );
                    let r0 = norm3(r0_vec);
                    let r1 = norm3(r1_vec);
                    let h0 = dot3(sub3(p0, origin_w), axis_w);
                    let h1 = dot3(sub3(p1, origin_w), axis_w);
                    let dr = r1 - r0;
                    let dh = h1 - h0;
                    if dr.abs() > SLOPE_EPS * dh.abs() {
                        let t_apex = -r0 / dr;
                        let apex = add3(origin_w, scale3(axis_w, h0 + t_apex * dh));
                        let half_angle = (dr.abs() / dh.abs()).atan();
                        let axis = if dot3(sub3(sample_pts_mm[0], apex), axis_w) >= 0.0 {
                            axis_w
                        } else {
                            scale3(axis_w, -1.0)
                        };
                        let cand = FaceCarrier::Cone {
                            apex,
                            axis,
                            half_angle,
                            outward_radial: true,
                            net: None,
                        };
                        let outward_radial =
                            match step_surface_outward_normal_at(rev, sample_pts_mm, scale) {
                                Some((p_mm, n_step)) => {
                                    dot3(n_step, cand.outward_normal_at(p_mm).unwrap_or(n_step))
                                        >= 0.0
                                }
                                None => true,
                            };
                        return Ok(Some(FaceCarrier::Cone {
                            apex,
                            axis,
                            half_angle,
                            outward_radial,
                            net: None,
                        }));
                    }
                }
            }
            Ok(None)
        }
        Surface::OffsetSurface(off) => try_offset_analytic(off, sample_pts_mm, scale),
        Surface::BSplineSurface(_) | Surface::NurbsSurface(_) => Ok(None),
    }
}

fn try_offset_analytic(
    off: &StepOffsetSurface,
    sample_pts_mm: &[[f64; 3]],
    scale: f64,
) -> Result<Option<FaceCarrier>, Cause> {
    let Some(base_carrier) = try_analytic_carrier(off.basis(), sample_pts_mm, scale)? else {
        return Ok(None);
    };
    let d_mm = off.distance() * scale;
    let out = match base_carrier {
        FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } => {
            let n_step = step_surface_outward_normal_at(off, sample_pts_mm, scale)
                .map(|(_, n)| n)
                .unwrap_or(normal);
            let shifted_origin = add3(origin, scale3(normal, d_mm));
            let final_normal = if dot3(normal, n_step) >= 0.0 {
                normal
            } else {
                scale3(normal, -1.0)
            };
            let final_v = normalize3(cross3(final_normal, u_axis)).unwrap_or(v_axis);
            FaceCarrier::Plane {
                origin: shifted_origin,
                normal: final_normal,
                u_axis,
                v_axis: final_v,
            }
        }
        FaceCarrier::Cylinder {
            origin,
            axis,
            radius,
            outward_radial,
            ..
        } => {
            let r_new = if outward_radial {
                radius + d_mm
            } else {
                radius - d_mm
            };
            if r_new <= 0.0 {
                return Ok(None);
            }
            let cand = FaceCarrier::Cylinder {
                origin,
                axis,
                radius: r_new,
                outward_radial: true,
                net: None,
            };
            let out_r = match step_surface_outward_normal_at(off, sample_pts_mm, scale) {
                Some((p_mm, n_step)) => {
                    dot3(n_step, cand.outward_normal_at(p_mm).unwrap_or(n_step)) >= 0.0
                }
                None => outward_radial,
            };
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius: r_new,
                outward_radial: out_r,
                net: None,
            }
        }
        FaceCarrier::Sphere {
            center,
            radius,
            outward_radial,
            ..
        } => {
            let r_new = if outward_radial {
                radius + d_mm
            } else {
                radius - d_mm
            };
            if r_new <= 0.0 {
                return Ok(None);
            }
            FaceCarrier::Sphere {
                center,
                radius: r_new,
                outward_radial,
                net: None,
            }
        }
        FaceCarrier::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
            outward_radial,
            ..
        } => {
            let min_new = if outward_radial {
                minor_radius + d_mm
            } else {
                minor_radius - d_mm
            };
            if min_new <= 0.0 {
                return Ok(None);
            }
            FaceCarrier::Torus {
                center,
                axis,
                major_radius,
                minor_radius: min_new,
                outward_radial,
                net: None,
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(out))
}

fn plane_to_carrier(
    pl: &truck_geometry::prelude::Plane,
    sample_pts_mm: &[[f64; 3]],
    scale: f64,
) -> Result<FaceCarrier, Cause> {
    let origin = pt_to_arr(pl.origin(), scale);
    let u_axis = normalize3(vec_to_arr(pl.u_axis())).ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP plane u_axis",
        )
    })?;
    let normal_raw = normalize3(vec_to_arr(pl.normal())).ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP plane normal",
        )
    })?;
    let normal = match step_surface_outward_normal_at(pl, sample_pts_mm, scale) {
        Some((_, n_step)) => {
            if dot3(normal_raw, n_step) >= 0.0 {
                normal_raw
            } else {
                scale3(normal_raw, -1.0)
            }
        }
        None => normal_raw,
    };
    let v_axis = normalize3(cross3(normal, u_axis)).ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP plane frame",
        )
    })?;
    Ok(FaceCarrier::Plane {
        origin,
        normal,
        u_axis,
        v_axis,
    })
}

fn cylinder_from_surf(
    cyl: &step_geometry::CylindricalSurface,
    sample_pts_mm: &[[f64; 3]],
    scale: f64,
) -> Result<FaceCarrier, Cause> {
    let rev = cyl.entity();
    let tr = cyl.transform();
    let origin = pt_to_arr(tr.transform_point(rev.origin()), scale);
    let axis = normalize3(vec_to_arr(tr.transform_vector(rev.axis()))).ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP cylinder axis",
        )
    })?;
    let p_line = pt_to_arr(tr.transform_point(rev.entity_curve().0), scale);
    let rel = sub3(p_line, origin);
    let radial = sub3(rel, scale3(axis, dot3(rel, axis)));
    let radius = norm3(radial);
    if !radius.is_finite() || radius <= 0.0 {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP cylinder radius",
        ));
    }
    let cand = FaceCarrier::Cylinder {
        origin,
        axis,
        radius,
        outward_radial: true,
        net: None,
    };
    let outward_radial = match step_surface_outward_normal_at(cyl, sample_pts_mm, scale) {
        Some((p_mm, n_step)) => dot3(n_step, cand.outward_normal_at(p_mm).unwrap_or(n_step)) >= 0.0,
        None => true,
    };
    Ok(FaceCarrier::Cylinder {
        origin,
        axis,
        radius,
        outward_radial,
        net: None,
    })
}

fn cone_from_surf(
    cone: &step_geometry::ConicalSurface,
    sample_pts_mm: &[[f64; 3]],
    scale: f64,
) -> Result<FaceCarrier, Cause> {
    let rev = cone.entity();
    let tr = cone.transform();
    let c_orig = pt_to_arr(tr.transform_point(rev.origin()), scale);
    let axis0 = normalize3(vec_to_arr(tr.transform_vector(rev.axis()))).ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP cone axis",
        )
    })?;
    let p0 = pt_to_arr(tr.transform_point(rev.entity_curve().0), scale);
    let p1 = pt_to_arr(tr.transform_point(rev.entity_curve().1), scale);
    let d0 = sub3(p0, c_orig);
    let d1 = sub3(p1, c_orig);
    let h0 = dot3(d0, axis0);
    let h1 = dot3(d1, axis0);
    let r0_vec = sub3(d0, scale3(axis0, h0));
    let r1_vec = sub3(d1, scale3(axis0, h1));
    let rad_pick = if norm3(r0_vec) >= norm3(r1_vec) {
        r0_vec
    } else {
        r1_vec
    };
    let rad_dir = normalize3(rad_pick).ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP cone generatrix",
        )
    })?;
    let r0 = dot3(d0, rad_dir);
    let r1 = dot3(d1, rad_dir);
    let dr = r1 - r0;
    let dh = h1 - h0;
    let seg_len = norm3(sub3(p1, p0));
    const SLOPE_EPS: f64 = 1.0e-12; // H-3: dimensionless cone slope threshold
    if dh.abs() <= SLOPE_EPS * seg_len || !seg_len.is_finite() || seg_len <= 0.0 {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP cone axial span",
        ));
    }
    if dr.abs() <= SLOPE_EPS * dh.abs() {
        let origin = c_orig;
        let radius = r0.abs();
        let cand = FaceCarrier::Cylinder {
            origin,
            axis: axis0,
            radius,
            outward_radial: true,
            net: None,
        };
        let outward_radial = match step_surface_outward_normal_at(cone, sample_pts_mm, scale) {
            Some((p_mm, n_step)) => {
                dot3(n_step, cand.outward_normal_at(p_mm).unwrap_or(n_step)) >= 0.0
            }
            None => true,
        };
        return Ok(FaceCarrier::Cylinder {
            origin,
            axis: axis0,
            radius,
            outward_radial,
            net: None,
        });
    }
    let t_apex = -r0 / dr;
    let h_apex = h0 + t_apex * dh;
    let apex = add3(c_orig, scale3(axis0, h_apex));
    let half_angle = (dr.abs() / dh.abs()).atan();

    // AnalyticChart::Cone requires samples to sit on the +axis nappe (h >= 0).
    let mut sum_h = 0.0_f64;
    for &p in sample_pts_mm {
        sum_h += dot3(sub3(p, apex), axis0);
    }
    let axis = if sum_h >= 0.0 {
        axis0
    } else {
        scale3(axis0, -1.0)
    };

    let cand = FaceCarrier::Cone {
        apex,
        axis,
        half_angle,
        outward_radial: true,
        net: None,
    };
    let outward_radial = match step_surface_outward_normal_at(cone, sample_pts_mm, scale) {
        Some((p_mm, n_step)) => dot3(n_step, cand.outward_normal_at(p_mm).unwrap_or(n_step)) >= 0.0,
        None => true,
    };
    Ok(FaceCarrier::Cone {
        apex,
        axis,
        half_angle,
        outward_radial,
        net: None,
    })
}

fn sphere_from_surf(
    sph: &step_geometry::SphericalSurface,
    sample_pts_mm: &[[f64; 3]],
    scale: f64,
) -> Result<FaceCarrier, Cause> {
    let sph_ent = sph.entity().0;
    let tr = sph.transform();
    let center_nat = tr.transform_point(sph_ent.center());
    let p_rad_nat = tr.transform_point(sph_ent.center() + Vector3::new(sph_ent.radius(), 0.0, 0.0));
    let center = pt_to_arr(center_nat, scale);
    let radius = (p_rad_nat - center_nat).magnitude() * scale;
    if !radius.is_finite() || radius <= 0.0 {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP sphere radius",
        ));
    }
    let cand = FaceCarrier::Sphere {
        center,
        radius,
        outward_radial: true,
        net: None,
    };
    let outward_radial = match step_surface_outward_normal_at(sph, sample_pts_mm, scale) {
        Some((p_mm, n_step)) => dot3(n_step, cand.outward_normal_at(p_mm).unwrap_or(n_step)) >= 0.0,
        None => true,
    };
    Ok(FaceCarrier::Sphere {
        center,
        radius,
        outward_radial,
        net: None,
    })
}

fn torus_from_inner_parts<S>(
    tor: &S,
    inner: &Torus,
    tr: &Matrix4,
    sample_pts_mm: &[[f64; 3]],
    scale: f64,
) -> Result<FaceCarrier, Cause>
where
    S: ParametricSurface3D + SearchNearestParameter<D2, Point = Point3>,
{
    let c_nat = tr.transform_point(inner.center());
    let px_nat = tr.transform_point(inner.center() + Vector3::new(inner.large_radius(), 0.0, 0.0));
    let pz_nat = tr.transform_point(inner.center() + Vector3::new(0.0, 0.0, inner.small_radius()));
    let center = pt_to_arr(c_nat, scale);
    let major_radius = (px_nat - c_nat).magnitude() * scale;
    let minor_radius = (pz_nat - c_nat).magnitude() * scale;
    let axis = normalize3(vec_to_arr(tr.transform_vector(Vector3::unit_z()))).ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate STEP torus axis",
        )
    })?;
    let cand = FaceCarrier::Torus {
        center,
        axis,
        major_radius,
        minor_radius,
        outward_radial: true,
        net: None,
    };
    let outward_radial = match step_surface_outward_normal_at(tor, sample_pts_mm, scale) {
        Some((p_mm, n_step)) => dot3(n_step, cand.outward_normal_at(p_mm).unwrap_or(n_step)) >= 0.0,
        None => true,
    };
    Ok(FaceCarrier::Torus {
        center,
        axis,
        major_radius,
        minor_radius,
        outward_radial,
        net: None,
    })
}

/// Inserts a knot `t` into a 1D homogeneous B-spline curve `(degree, knots, cps)`
/// once using Boehm's algorithm.
fn insert_knot_1d_homogeneous(degree: usize, knots: &mut Vec<f64>, cps: &mut Vec<Vector4>, t: f64) {
    const KNOT_EPS: f64 = 1.0e-15; // H-3: dimensionless knot parameter precision
    let n = cps.len();
    if n == 0 || knots.len() != n + degree + 1 {
        return;
    }
    let mut k = degree;
    for idx in degree..(knots.len() - degree - 1) {
        if t >= knots[idx] && t < knots[idx + 1] {
            k = idx;
            break;
        }
        if (t - knots[idx + 1]).abs() <= KNOT_EPS * knots[idx + 1].abs().max(1.0)
            && idx + 1 >= knots.len() - degree - 1
        {
            k = idx;
            break;
        }
    }
    let mut next_cps = vec![Vector4::new(0.0, 0.0, 0.0, 0.0); n + 1];
    for i in 0..=n {
        if i <= k.saturating_sub(degree) {
            next_cps[i] = cps[i];
        } else if i <= k {
            let denom = knots[i + degree] - knots[i];
            let alpha = if denom.abs() > KNOT_EPS {
                (t - knots[i]) / denom
            } else {
                0.0
            };
            next_cps[i] = cps[i - 1] * (1.0 - alpha) + cps[i] * alpha;
        } else {
            next_cps[i] = cps[i - 1];
        }
    }
    knots.insert(k + 1, t);
    *cps = next_cps;
}

/// Ensures a 1D B-spline knot vector is clamped on `[u_min, u_max]` and
/// normalizes it to `[0.0, 1.0]`.
fn clamp_and_normalize_tensor_knots_u(
    degree_u: usize,
    knots_u: &mut Vec<f64>,
    cps: &mut Vec<Vec<Vector4>>,
) -> (f64, f64) {
    const KNOT_REL: f64 = 1.0e-12; // H-3: relative knot multiplicity tolerance
    let u_min = knots_u[degree_u];
    let u_max = knots_u[cps.len()];
    let rel_tol = KNOT_REL * (u_max - u_min).max(KNOT_REL);
    let mut mult_start = knots_u
        .iter()
        .filter(|&&k| (k - u_min).abs() <= rel_tol)
        .count();
    while mult_start < degree_u + 1 {
        let nv = cps[0].len();
        let mut new_cols: Vec<Vec<Vector4>> = vec![Vec::new(); nv];
        let mut new_knots = Vec::new();
        for j in 0..nv {
            let mut col: Vec<Vector4> = cps.iter().map(|row| row[j]).collect();
            let mut kv = knots_u.clone();
            insert_knot_1d_homogeneous(degree_u, &mut kv, &mut col, u_min);
            if j == 0 {
                new_knots = kv;
            }
            new_cols[j] = col;
        }
        *knots_u = new_knots;
        let nu = new_cols[0].len();
        *cps = (0..nu)
            .map(|i| (0..nv).map(|j| new_cols[j][i]).collect())
            .collect();
        mult_start += 1;
    }
    // Trim leading knots before `u_min` if initially unclamped.
    let drop_front = knots_u.iter().take_while(|&&k| k < u_min - rel_tol).count();
    if drop_front > 0 {
        knots_u.drain(0..drop_front);
        cps.drain(0..drop_front);
    }

    let mut mult_end = knots_u
        .iter()
        .filter(|&&k| (k - u_max).abs() <= rel_tol)
        .count();
    while mult_end < degree_u + 1 {
        let nv = cps[0].len();
        let mut new_cols: Vec<Vec<Vector4>> = vec![Vec::new(); nv];
        let mut new_knots = Vec::new();
        for j in 0..nv {
            let mut col: Vec<Vector4> = cps.iter().map(|row| row[j]).collect();
            let mut kv = knots_u.clone();
            insert_knot_1d_homogeneous(degree_u, &mut kv, &mut col, u_max);
            if j == 0 {
                new_knots = kv;
            }
            new_cols[j] = col;
        }
        *knots_u = new_knots;
        let nu = new_cols[0].len();
        *cps = (0..nu)
            .map(|i| (0..nv).map(|j| new_cols[j][i]).collect())
            .collect();
        mult_end += 1;
    }
    let keep_knots = knots_u
        .iter()
        .take_while(|&&k| k <= u_max + rel_tol)
        .count();
    if keep_knots < knots_u.len() {
        let excess = knots_u.len() - keep_knots;
        knots_u.truncate(keep_knots);
        cps.truncate(cps.len().saturating_sub(excess));
    }

    let span = (u_max - u_min).max(f64::MIN_POSITIVE);
    for k in knots_u.iter_mut() {
        *k = ((*k - u_min) / span).clamp(0.0, 1.0);
    }
    for k in knots_u.iter_mut().take(degree_u + 1) {
        *k = 0.0;
    }
    let len = knots_u.len();
    for k in knots_u.iter_mut().skip(len - degree_u - 1) {
        *k = 1.0;
    }
    (u_min, u_max)
}

fn transpose_cps(cps: &[Vec<Vector4>]) -> Vec<Vec<Vector4>> {
    if cps.is_empty() {
        return Vec::new();
    }
    let nu = cps.len();
    let nv = cps[0].len();
    (0..nv)
        .map(|j| (0..nu).map(|i| cps[i][j]).collect())
        .collect()
}

fn signed_uv_area(uv: &[[f64; 2]]) -> f64 {
    let m = uv.len();
    if m < 3 {
        return 0.0;
    }
    let mut area = 0.0_f64;
    for k in 0..m {
        let a = uv[k];
        let b = uv[(k + 1) % m];
        area += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * area
}

fn project_loops_on_surface<S>(
    surf: &S,
    u_range: (f64, f64),
    v_range: (f64, f64),
    loops: &[Vec<usize>],
    vertices_mm: &[[f64; 3]],
    scale: f64,
) -> Vec<Vec<[f64; 2]>>
where
    S: ParametricSurface3D + SearchNearestParameter<D2, Point = Point3>,
{
    const GRID: usize = 16;
    let (u0, u1) = u_range;
    let (v0, v1) = v_range;
    let du = (u1 - u0).max(f64::MIN_POSITIVE);
    let dv = (v1 - v0).max(f64::MIN_POSITIVE);

    // Detect seam periodicity in u and v over the domain so seam vertices snap
    // consistently to 0.0 vs 1.0 alongside neighboring edges.
    const MIN_DIAG: f64 = 1.0e-9; // H-3: degenerate surface span floor
    const SEAM_REL: f64 = 1.0e-5; // H-3: periodic seam coincidence fraction
    let mut max_diag = 0.0_f64;
    let p00 = surf.subs(u0, v0);
    let p11 = surf.subs(u0 + 0.5 * du, v0 + 0.5 * dv);
    max_diag = max_diag.max((p11 - p00).magnitude() * 2.0).max(MIN_DIAG);
    let seam_tol = SEAM_REL * max_diag;
    let u_periodic = [0.25, 0.5, 0.75].iter().all(|&t| {
        (surf.subs(u0, v0 + t * dv) - surf.subs(u1, v0 + t * dv)).magnitude() <= seam_tol
    });
    let v_periodic = [0.25, 0.5, 0.75].iter().all(|&t| {
        (surf.subs(u0 + t * du, v0) - surf.subs(u0 + t * du, v1)).magnitude() <= seam_tol
    });

    let mut grid_uv = Vec::with_capacity((GRID + 1) * (GRID + 1));
    let mut grid_pt = Vec::with_capacity((GRID + 1) * (GRID + 1));
    for iu in 0..=GRID {
        let u = u0 + du * (iu as f64) / (GRID as f64);
        for iv in 0..=GRID {
            let v = v0 + dv * (iv as f64) / (GRID as f64);
            grid_uv.push((u, v));
            grid_pt.push(surf.subs(u, v));
        }
    }

    let inv_scale = 1.0 / scale;
    let mut out = Vec::with_capacity(loops.len());
    for lv in loops {
        let mut loop_uv = Vec::with_capacity(lv.len());
        let mut prev_hint: Option<(f64, f64)> = None;
        for &vi in lv {
            let p_nat = arr_to_pt(vertices_mm[vi], inv_scale);
            let mut best_hint = (u0 + 0.5 * du, v0 + 0.5 * dv);
            let mut best_d2 = f64::INFINITY;
            for (idx, &gp) in grid_pt.iter().enumerate() {
                let d2 = (gp - p_nat).magnitude2();
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_hint = grid_uv[idx];
                }
            }
            if let Some(ph) = prev_hint {
                let d2 = (surf.subs(ph.0, ph.1) - p_nat).magnitude2();
                if d2 < best_d2 {
                    best_hint = ph;
                }
            }
            let refine_uv = |hint: (f64, f64)| -> (f64, f64, f64) {
                let h_d2 = (surf.subs(hint.0, hint.1) - p_nat).magnitude2();
                let (mut u_s, mut v_s) = match surf.search_nearest_parameter(p_nat, Some(hint), 100)
                {
                    Some((uu, vv)) => {
                        let uc = uu.clamp(u0, u1);
                        let vc = vv.clamp(v0, v1);
                        let d_sol = (surf.subs(uc, vc) - p_nat).magnitude2();
                        if d_sol <= h_d2 { (uc, vc) } else { hint }
                    }
                    None => hint,
                };
                // Damped Gauss-Newton polish on `[u0, u1] x [v0, v1]` in case
                // `search_nearest_parameter` hit a step limit on skewed knot spans.
                const GN_RANK_EPS: f64 = 1.0e-22; // H-3: dimensionless surface Jacobian rank guard
                const GN_STEP_EPS: f64 = 1.0e-12; // H-3: dimensionless relative UV step convergence
                let mut cur_d2 = (surf.subs(u_s, v_s) - p_nat).magnitude2();
                for _ in 0..8 {
                    let pt = surf.subs(u_s, v_s);
                    let su = surf.uder(u_s, v_s);
                    let sv = surf.vder(u_s, v_s);
                    let r = p_nat - pt;
                    let g00 = su.magnitude2();
                    let g01 = su.dot(sv);
                    let g11 = sv.magnitude2();
                    let det = g00 * g11 - g01 * g01;
                    if !(det > GN_RANK_EPS * g00 * g11) {
                        break;
                    }
                    let rhs0 = su.dot(r);
                    let rhs1 = sv.dot(r);
                    let step_u = (g11 * rhs0 - g01 * rhs1) / det;
                    let step_v = (g00 * rhs1 - g01 * rhs0) / det;
                    let cand_u = (u_s + step_u).clamp(u0, u1);
                    let cand_v = (v_s + step_v).clamp(v0, v1);
                    let cand_d2 = (surf.subs(cand_u, cand_v) - p_nat).magnitude2();
                    if cand_d2 < cur_d2 {
                        u_s = cand_u;
                        v_s = cand_v;
                        cur_d2 = cand_d2;
                        if (step_u / du).abs().max((step_v / dv).abs()) <= GN_STEP_EPS {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                (u_s, v_s, cur_d2)
            };
            let (mut u_sol, mut v_sol, mut best_sol_d2) = refine_uv(best_hint);
            const SEAM_PROBE_BAND: f64 = 1.0e-3; // H-3: dimensionless periodic boundary retry band
            if u_periodic {
                if (u_sol - u0) / du < SEAM_PROBE_BAND {
                    let (ua, va, d2a) = refine_uv((u1, v_sol));
                    if d2a < best_sol_d2 {
                        u_sol = ua;
                        v_sol = va;
                        best_sol_d2 = d2a;
                    }
                } else if (u1 - u_sol) / du < SEAM_PROBE_BAND {
                    let (ua, va, d2a) = refine_uv((u0, v_sol));
                    if d2a < best_sol_d2 {
                        u_sol = ua;
                        v_sol = va;
                        best_sol_d2 = d2a;
                    }
                }
            }
            if v_periodic {
                if (v_sol - v0) / dv < SEAM_PROBE_BAND {
                    let (ua, va, d2a) = refine_uv((u_sol, v1));
                    if d2a < best_sol_d2 {
                        u_sol = ua;
                        v_sol = va;
                        best_sol_d2 = d2a;
                    }
                } else if (v1 - v_sol) / dv < SEAM_PROBE_BAND {
                    let (ua, va, d2a) = refine_uv((u_sol, v0));
                    if d2a < best_sol_d2 {
                        u_sol = ua;
                        v_sol = va;
                        best_sol_d2 = d2a;
                    }
                }
            }
            let _ = best_sol_d2;
            prev_hint = Some((u_sol, v_sol));
            let un = ((u_sol - u0) / du).clamp(0.0, 1.0);
            let vn = ((v_sol - v0) / dv).clamp(0.0, 1.0);
            loop_uv.push([un, vn]);
        }
        // Unwrap seam-boundary vertices (`<= SEAM_BAND` or `>= 1 - SEAM_BAND`) onto the
        // `0.0` or `1.0` side matching their nearest strictly-interior loop neighbor.
        if (u_periodic || v_periodic) && loop_uv.len() >= 3 {
            const SEAM_BAND: f64 = 1.0e-4; // H-3: dimensionless periodic seam snap band
            let unwrap_axis = |axis: usize, pts: &mut [[f64; 2]]| {
                let m = pts.len();
                let mut resolved: Vec<Option<f64>> = pts
                    .iter()
                    .map(|uv| {
                        let x = uv[axis];
                        (x > SEAM_BAND && x < 1.0 - SEAM_BAND).then_some(x)
                    })
                    .collect();
                for _ in 0..m {
                    let mut changed = false;
                    for k in 0..m {
                        if resolved[k].is_some() {
                            continue;
                        }
                        let prev_r = resolved[(k + m - 1) % m];
                        let next_r = resolved[(k + 1) % m];
                        let target = match (prev_r, next_r) {
                            (Some(a), Some(b)) => Some(if 0.5 * (a + b) < 0.5 { 0.0 } else { 1.0 }),
                            (Some(a), None) | (None, Some(a)) => {
                                Some(if a < 0.5 { 0.0 } else { 1.0 })
                            }
                            (None, None) => None,
                        };
                        if let Some(t) = target {
                            pts[k][axis] = t;
                            resolved[k] = Some(t);
                            changed = true;
                        }
                    }
                    if !changed {
                        break;
                    }
                }
            };
            if u_periodic {
                unwrap_axis(0, &mut loop_uv);
            }
            if v_periodic {
                unwrap_axis(1, &mut loop_uv);
            }
        }
        out.push(loop_uv);
    }
    out
}

fn reorder_outer_by_uv_area(
    outer_declared: bool,
    uvs: &mut [Vec<[f64; 2]>],
    loops: &mut [Vec<usize>],
    carriers: &mut [Vec<CarrierClass>],
) {
    if outer_declared || uvs.len() <= 1 {
        return;
    }
    let mut best_idx = 0usize;
    let mut best_abs_area = f64::NEG_INFINITY;
    for (idx, uv_ring) in uvs.iter().enumerate() {
        let abs_a = signed_uv_area(uv_ring).abs();
        if abs_a > best_abs_area {
            best_abs_area = abs_a;
            best_idx = idx;
        }
    }
    if best_idx != 0 {
        uvs.swap(0, best_idx);
        loops.swap(0, best_idx);
        carriers.swap(0, best_idx);
    }
}

fn surface_to_rational_net(
    surface: &Surface,
    loops: &mut [Vec<usize>],
    carriers: &mut [Vec<CarrierClass>],
    outer_declared: bool,
    vertices_mm: &[[f64; 3]],
    scale: f64,
    diag_native: f64,
) -> Result<(RationalNet, Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>), Cause> {
    let (deg_u, deg_v, mut knots_u, mut knots_v, mut cps_homog, mut loop_uvs) = match surface {
        Surface::BSplineSurface(bs) => {
            let deg_u = bs.udegree();
            let deg_v = bs.vdegree();
            let ku = bs.uknot_vec().to_vec();
            let kv = bs.vknot_vec().to_vec();
            let cps: Vec<Vec<Vector4>> = bs
                .control_points()
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|p| Vector4::new(p.x, p.y, p.z, 1.0))
                        .collect()
                })
                .collect();
            let u0 = ku[deg_u];
            let u1 = ku[cps.len()];
            let v0 = kv[deg_v];
            let v1 = kv[cps[0].len()];
            let uvs = project_loops_on_surface(bs, (u0, u1), (v0, v1), loops, vertices_mm, scale);
            (deg_u, deg_v, ku, kv, cps, uvs)
        }
        Surface::NurbsSurface(ns) => {
            let deg_u = ns.udegree();
            let deg_v = ns.vdegree();
            let ku = ns.uknot_vec().to_vec();
            let kv = ns.vknot_vec().to_vec();
            let cps: Vec<Vec<Vector4>> = ns.control_points().clone();
            let u0 = ku[deg_u];
            let u1 = ku[cps.len()];
            let v0 = kv[deg_v];
            let v1 = kv[cps[0].len()];
            let uvs = project_loops_on_surface(ns, (u0, u1), (v0, v1), loops, vertices_mm, scale);
            (deg_u, deg_v, ku, kv, cps, uvs)
        }
        Surface::SweptCurve(SweptCurve::ExtrudedCurve(ext)) => {
            return extruded_to_rational_net(
                ext,
                loops,
                carriers,
                outer_declared,
                vertices_mm,
                scale,
                diag_native,
            );
        }
        Surface::SweptCurve(SweptCurve::RevolutedCurve(rev)) => {
            return revoluted_to_rational_net(
                rev,
                loops,
                carriers,
                outer_declared,
                vertices_mm,
                scale,
                diag_native,
            );
        }
        other => {
            return sampled_surface_to_rational_net(
                other,
                loops,
                carriers,
                outer_declared,
                vertices_mm,
                scale,
                diag_native,
            );
        }
    };

    let _ = clamp_and_normalize_tensor_knots_u(deg_u, &mut knots_u, &mut cps_homog);
    let mut cps_t = transpose_cps(&cps_homog);
    let _ = clamp_and_normalize_tensor_knots_u(deg_v, &mut knots_v, &mut cps_t);
    cps_homog = transpose_cps(&cps_t);

    reorder_outer_by_uv_area(outer_declared, &mut loop_uvs, loops, carriers);

    // Ensure outer loop has positive (CCW) UV orientation so (S_u x S_v) points outward.
    if signed_uv_area(&loop_uvs[0]) < 0.0 {
        cps_homog.reverse();
        let ku_len = knots_u.len();
        let flipped_ku: Vec<f64> = knots_u.iter().rev().map(|&k| 1.0 - k).collect();
        knots_u = flipped_ku;
        debug_assert_eq!(knots_u.len(), ku_len);
        for lv in &mut loop_uvs {
            for uv in lv.iter_mut() {
                uv[0] = 1.0 - uv[0];
            }
        }
    }

    let nu = cps_homog.len();
    let nv = cps_homog[0].len();
    let mut points = Vec::with_capacity(nu * nv);
    let mut weights = Vec::with_capacity(nu * nv);
    let all_neg = cps_homog.iter().flat_map(|r| r.iter()).all(|c| c.w < 0.0);
    let w_sign = if all_neg { -1.0 } else { 1.0 };
    for j in 0..nv {
        for i in 0..nu {
            let c = cps_homog[i][j];
            let w = c.w * w_sign;
            if !w.is_finite() || w <= 0.0 {
                return Err(refusal_cause(
                    Backing::Disproven,
                    RefusalKind::WeightDegenerate,
                    format!("STEP NURBS surface has non-positive weight {w}"),
                ));
            }
            points.push([
                (c.x / c.w) * scale,
                (c.y / c.w) * scale,
                (c.z / c.w) * scale,
            ]);
            weights.push(w);
        }
    }

    let outer_uv = loop_uvs.remove(0);
    let hole_uvs = loop_uvs;
    let net = RationalNet::from_parts(
        deg_u,
        deg_v,
        knots_u,
        knots_v,
        points,
        weights,
        outer_uv.clone(),
    )
    .ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::LeafPatchIrregular,
            "STEP B-spline/NURBS surface failed RationalNet construction",
        )
    })?;
    Ok((net, outer_uv, hole_uvs))
}

fn curve3d_to_nurbs_1d(
    curve: &Curve3D,
    u_bounds: Option<(f64, f64)>,
) -> Option<(usize, Vec<f64>, Vec<Vector4>, (f64, f64))> {
    match curve {
        Curve3D::Line(line) => {
            let (t0, t1) = u_bounds.unwrap_or((0.0, 1.0));
            let p0 = line.subs(t0);
            let p1 = line.subs(t1);
            Some((
                1,
                vec![0.0, 0.0, 1.0, 1.0],
                vec![
                    Vector4::new(p0.x, p0.y, p0.z, 1.0),
                    Vector4::new(p1.x, p1.y, p1.z, 1.0),
                ],
                (t0, t1),
            ))
        }
        Curve3D::BSplineCurve(bs) => {
            let deg = bs.degree();
            let mut ku = bs.knot_vec().to_vec();
            let mut cps: Vec<Vec<Vector4>> = bs
                .control_points()
                .iter()
                .map(|p| vec![Vector4::new(p.x, p.y, p.z, 1.0)])
                .collect();
            let (u0, u1) = clamp_and_normalize_tensor_knots_u(deg, &mut ku, &mut cps);
            let pts: Vec<Vector4> = cps.into_iter().map(|r| r[0]).collect();
            Some((deg, ku, pts, (u0, u1)))
        }
        Curve3D::NurbsCurve(nc) => {
            let deg = nc.degree();
            let mut ku = nc.knot_vec().to_vec();
            let mut cps: Vec<Vec<Vector4>> = nc.control_points().iter().map(|c| vec![*c]).collect();
            let (u0, u1) = clamp_and_normalize_tensor_knots_u(deg, &mut ku, &mut cps);
            let pts: Vec<Vector4> = cps.into_iter().map(|r| r[0]).collect();
            Some((deg, ku, pts, (u0, u1)))
        }
        Curve3D::Conic(conic) => {
            const MIN_SPAN: f64 = 1.0e-6; // H-3: nonzero conic angular span floor
            let (u0, u1) = u_bounds.unwrap_or((0.0, TAU));
            let span = (u1 - u0).max(MIN_SPAN);
            let n_arcs = ((span / (PI * 0.5)).ceil() as usize).clamp(1, 8);
            let dtheta = span / (n_arcs as f64);
            let w_mid = (dtheta * 0.5).cos();
            let mut cps = Vec::with_capacity(2 * n_arcs + 1);
            let mut knots = Vec::with_capacity(2 * n_arcs + 4);
            knots.push(0.0);
            knots.push(0.0);
            knots.push(0.0);
            for a in 0..n_arcs {
                let t_a = u0 + (a as f64) * dtheta;
                let t_b = u0 + ((a + 1) as f64) * dtheta;
                let p_a = conic.subs(t_a);
                let p_b = conic.subs(t_b);
                let d_a = conic.der_n(1, t_a);
                let d_b = conic.der_n(1, t_b);
                // Intersect tangent lines p_a + s*d_a and p_b + t*d_b in 3D least squares.
                let q = intersect_tangents(p_a, d_a, p_b, d_b).unwrap_or_else(|| {
                    let mid = conic.subs(0.5 * (t_a + t_b));
                    Point3::from_vec(mid.to_vec())
                });
                if a == 0 {
                    cps.push(Vector4::new(p_a.x, p_a.y, p_a.z, 1.0));
                }
                cps.push(Vector4::new(q.x * w_mid, q.y * w_mid, q.z * w_mid, w_mid));
                cps.push(Vector4::new(p_b.x, p_b.y, p_b.z, 1.0));
                let u_end = ((a + 1) as f64) / (n_arcs as f64);
                knots.push(u_end);
                knots.push(u_end);
                if a + 1 == n_arcs {
                    knots.push(1.0);
                }
            }
            Some((2, knots, cps, (u0, u1)))
        }
        Curve3D::Polyline(poly) => {
            if poly.len() < 2 {
                return None;
            }
            let n = poly.len();
            let mut knots = vec![0.0, 0.0];
            for k in 1..n - 1 {
                knots.push((k as f64) / ((n - 1) as f64));
            }
            knots.push(1.0);
            knots.push(1.0);
            let cps = poly
                .iter()
                .map(|p| Vector4::new(p.x, p.y, p.z, 1.0))
                .collect();
            Some((1, knots, cps, (0.0, (n - 1) as f64)))
        }
        Curve3D::PCurve(_) => None,
    }
}

fn intersect_tangents(p0: Point3, d0: Vector3, p1: Point3, d1: Vector3) -> Option<Point3> {
    const DET_EPS: f64 = 1.0e-18; // H-3: collinear tangent determinant threshold
    const DET_FLOOR: f64 = 1.0e-30; // H-3: tangent squared-norm underflow floor
    let a = d0.magnitude2();
    let b = d0.dot(d1);
    let c = d1.magnitude2();
    let w = p0 - p1;
    let d = d0.dot(w);
    let e = d1.dot(w);
    let denom = a * c - b * b;
    if denom.abs() <= DET_EPS * (a * c).max(DET_FLOOR) {
        return None;
    }
    let s = (b * e - c * d) / denom;
    let t = (a * e - b * d) / denom;
    let q0 = p0 + d0 * s;
    let q1 = p1 + d1 * t;
    Some(q0 + (q1 - q0) * 0.5)
}

fn unwrap_loop_uv_ranges<S>(
    surf: &S,
    u_periodic: bool,
    v_periodic: bool,
    u_seed_range: (f64, f64),
    v_seed_range: (f64, f64),
    loops: &[Vec<usize>],
    vertices_mm: &[[f64; 3]],
    scale: f64,
) -> (Vec<Vec<[f64; 2]>>, (f64, f64), (f64, f64))
where
    S: ParametricSurface3D + SearchNearestParameter<D2, Point = Point3>,
{
    let (u0, u1) = u_seed_range;
    let (v0, v1) = v_seed_range;
    let mut raw = project_loops_on_surface(surf, (u0, u1), (v0, v1), loops, vertices_mm, scale);
    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    let du = (u1 - u0).max(f64::MIN_POSITIVE);
    let dv = (v1 - v0).max(f64::MIN_POSITIVE);

    for lv in &mut raw {
        let mut prev_u = u0 + lv[0][0] * du;
        let mut prev_v = v0 + lv[0][1] * dv;
        for uv in lv.iter_mut() {
            let mut u = u0 + uv[0] * du;
            let mut v = v0 + uv[1] * dv;
            if u_periodic {
                while u - prev_u > PI {
                    u -= TAU;
                }
                while u - prev_u < -PI {
                    u += TAU;
                }
            }
            if v_periodic {
                while v - prev_v > PI {
                    v -= TAU;
                }
                while v - prev_v < -PI {
                    v += TAU;
                }
            }
            prev_u = u;
            prev_v = v;
            uv[0] = u;
            uv[1] = v;
            u_min = u_min.min(u);
            u_max = u_max.max(u);
            v_min = v_min.min(v);
            v_max = v_max.max(v);
        }
    }
    (raw, (u_min, u_max), (v_min, v_max))
}

fn extruded_to_rational_net(
    ext: &step_geometry::StepExtrudedCurve,
    loops: &mut [Vec<usize>],
    carriers: &mut [Vec<CarrierClass>],
    outer_declared: bool,
    vertices_mm: &[[f64; 3]],
    scale: f64,
    diag_native: f64,
) -> Result<(RationalNet, Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>), Cause> {
    let ev = ext.extruding_vector();
    let ev_len2 = ev.magnitude2();
    if ev_len2 <= f64::MIN_POSITIVE {
        return Err(refusal_cause(
            Backing::Disproven,
            RefusalKind::FrameSingular,
            "degenerate zero extrusion vector",
        ));
    }

    // Estimate v range directly by projecting vertices onto extrusion vector relative to curve origin.
    let inv_scale = 1.0 / scale;
    let p_ref = ext.entity_curve().front();
    let mut v_lo = f64::INFINITY;
    let mut v_hi = f64::NEG_INFINITY;
    for lv in loops.iter() {
        for &vi in lv {
            let p_nat = arr_to_pt(vertices_mm[vi], inv_scale);
            let v_proj = (p_nat - p_ref).dot(ev) / ev_len2;
            v_lo = v_lo.min(v_proj);
            v_hi = v_hi.max(v_proj);
        }
    }
    const V_PAD_FRAC: f64 = 1.0e-3; // H-3: model-relative extrusion parameter padding
    const U_PAD_MIN: f64 = 1.0e-4; // H-3: dimensionless radian padding floor
    let v_pad = ((v_hi - v_lo) * 0.05).max(diag_native * V_PAD_FRAC / ev_len2.sqrt());
    let v_range = (v_lo - v_pad, v_hi + v_pad);

    let is_conic_u = matches!(ext.entity_curve(), Curve3D::Conic(_));
    let u_seed = if is_conic_u {
        (0.0, TAU)
    } else {
        ext.entity_curve().range_tuple()
    };
    let (mut raw_uvs, u_obs, v_obs) = unwrap_loop_uv_ranges(
        ext,
        is_conic_u,
        false,
        u_seed,
        v_range,
        loops,
        vertices_mm,
        scale,
    );

    let u_bounds = if is_conic_u {
        let pad = ((u_obs.1 - u_obs.0) * 0.02).max(U_PAD_MIN);
        let lo = u_obs.0 - pad;
        let hi = (u_obs.1 + pad).min(lo + TAU);
        Some((lo, hi))
    } else {
        None
    };

    let Some((deg_u, mut knots_u, mut cps_u, (u0, u1))) =
        curve3d_to_nurbs_1d(ext.entity_curve(), u_bounds)
    else {
        return sampled_surface_to_rational_net(
            &Surface::SweptCurve(SweptCurve::ExtrudedCurve(ext.clone())),
            loops,
            carriers,
            outer_declared,
            vertices_mm,
            scale,
            diag_native,
        );
    };

    let v0 = v_obs.0 - v_pad;
    let v1 = v_obs.1 + v_pad;
    let du = (u1 - u0).max(f64::MIN_POSITIVE);
    let dv = (v1 - v0).max(f64::MIN_POSITIVE);

    for lv in &mut raw_uvs {
        for uv in lv.iter_mut() {
            uv[0] = ((uv[0] - u0) / du).clamp(0.0, 1.0);
            uv[1] = ((uv[1] - v0) / dv).clamp(0.0, 1.0);
        }
    }

    reorder_outer_by_uv_area(outer_declared, &mut raw_uvs, loops, carriers);

    if signed_uv_area(&raw_uvs[0]) < 0.0 {
        cps_u.reverse();
        knots_u = knots_u.into_iter().rev().map(|k| 1.0 - k).collect();
        for lv in &mut raw_uvs {
            for uv in lv.iter_mut() {
                uv[0] = 1.0 - uv[0];
            }
        }
    }

    let nu = cps_u.len();
    let mut points = Vec::with_capacity(nu * 2);
    let mut weights = Vec::with_capacity(nu * 2);
    for v_param in [v0, v1] {
        let shift = ev * v_param;
        for c in &cps_u {
            let p_nat = Point3::new(c.x / c.w, c.y / c.w, c.z / c.w) + shift;
            points.push(pt_to_arr(p_nat, scale));
            weights.push(c.w.abs());
        }
    }

    let outer_uv = raw_uvs.remove(0);
    let hole_uvs = raw_uvs;
    let net = RationalNet::from_parts(
        deg_u,
        1,
        knots_u,
        vec![0.0, 0.0, 1.0, 1.0],
        points,
        weights,
        outer_uv.clone(),
    )
    .ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::LeafPatchIrregular,
            "extruded STEP curve failed RationalNet construction",
        )
    })?;
    Ok((net, outer_uv, hole_uvs))
}

fn revoluted_to_rational_net(
    rev: &step_geometry::StepRevolutedCurve,
    loops: &mut [Vec<usize>],
    carriers: &mut [Vec<CarrierClass>],
    outer_declared: bool,
    vertices_mm: &[[f64; 3]],
    scale: f64,
    diag_native: f64,
) -> Result<(RationalNet, Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>), Cause> {
    let prof = rev.entity().entity_curve();
    let is_conic_u = matches!(prof, Curve3D::Conic(_));
    let u_seed = if is_conic_u {
        (0.0, TAU)
    } else {
        prof.range_tuple()
    };
    let (mut raw_uvs, u_obs, v_obs) = unwrap_loop_uv_ranges(
        rev,
        is_conic_u,
        true,
        u_seed,
        (0.0, TAU),
        loops,
        vertices_mm,
        scale,
    );
    const ANG_PAD_MIN: f64 = 1.0e-4; // H-3: dimensionless radian padding floor
    let u_bounds = if is_conic_u {
        let pad = ((u_obs.1 - u_obs.0) * 0.02).max(ANG_PAD_MIN);
        let lo = u_obs.0 - pad;
        let hi = (u_obs.1 + pad).min(lo + TAU);
        Some((lo, hi))
    } else {
        None
    };

    let Some((deg_u, mut knots_u, mut cps_u, (u0, u1))) = curve3d_to_nurbs_1d(prof, u_bounds)
    else {
        return sampled_surface_to_rational_net(
            &Surface::SweptCurve(SweptCurve::RevolutedCurve(rev.clone())),
            loops,
            carriers,
            outer_declared,
            vertices_mm,
            scale,
            diag_native,
        );
    };

    let v_pad = ((v_obs.1 - v_obs.0) * 0.02).max(ANG_PAD_MIN);
    let v0 = v_obs.0 - v_pad;
    let v1 = (v_obs.1 + v_pad).min(v0 + TAU);
    let v_span = (v1 - v0).max(ANG_PAD_MIN);
    let n_arcs = ((v_span / (PI * 0.5)).ceil() as usize).clamp(1, 4);
    let dtheta = v_span / (n_arcs as f64);
    let w_mid = (dtheta * 0.5).cos();

    let tr = rev.transform();
    let rev_origin = tr.transform_point(rev.entity().origin());
    let rev_axis = tr.transform_vector(rev.entity().axis()).normalize();

    let mut knots_v = vec![0.0, 0.0, 0.0];
    for a in 0..n_arcs {
        let v_end = ((a + 1) as f64) / (n_arcs as f64);
        knots_v.push(v_end);
        knots_v.push(v_end);
        if a + 1 == n_arcs {
            knots_v.push(1.0);
        }
    }

    let du = (u1 - u0).max(f64::MIN_POSITIVE);
    for lv in &mut raw_uvs {
        for uv in lv.iter_mut() {
            uv[0] = ((uv[0] - u0) / du).clamp(0.0, 1.0);
            uv[1] = ((uv[1] - v0) / v_span).clamp(0.0, 1.0);
        }
    }

    reorder_outer_by_uv_area(outer_declared, &mut raw_uvs, loops, carriers);

    if signed_uv_area(&raw_uvs[0]) < 0.0 {
        cps_u.reverse();
        knots_u = knots_u.into_iter().rev().map(|k| 1.0 - k).collect();
        for lv in &mut raw_uvs {
            for uv in lv.iter_mut() {
                uv[0] = 1.0 - uv[0];
            }
        }
    }

    let nv = 2 * n_arcs + 1;
    let nu = cps_u.len();
    let mut points = vec![[0.0; 3]; nu * nv];
    let mut weights = vec![1.0; nu * nv];

    let rot_point = |p: Point3, ang: f64| -> [f64; 3] {
        let rel = p - rev_origin;
        let along = rev_axis * rel.dot(rev_axis);
        let rad = rel - along;
        let perp = rev_axis.cross(rad);
        let rotated = rev_origin + along + rad * ang.cos() + perp * ang.sin();
        pt_to_arr(rotated, scale)
    };

    for (i, c) in cps_u.iter().enumerate() {
        let p_world = tr.transform_point(Point3::new(c.x / c.w, c.y / c.w, c.z / c.w));
        let wu = c.w.abs();
        for a in 0..n_arcs {
            let ta = v0 + (a as f64) * dtheta;
            let tb = v0 + ((a + 1) as f64) * dtheta;
            let tm = 0.5 * (ta + tb);
            let j0 = 2 * a;
            let jm = 2 * a + 1;
            let j1 = 2 * a + 2;
            if a == 0 {
                points[i + nu * j0] = rot_point(p_world, ta);
                weights[i + nu * j0] = wu;
            }
            // Control point of quadratic arc at `tm` is radial offset scaled by 1 / cos(dtheta/2).
            let rel = p_world - rev_origin;
            let along = rev_axis * rel.dot(rev_axis);
            let rad = rel - along;
            let perp = rev_axis.cross(rad);
            let inv_c = 1.0 / w_mid;
            let mid_pt = rev_origin + along + (rad * tm.cos() + perp * tm.sin()) * inv_c;
            points[i + nu * jm] = pt_to_arr(mid_pt, scale);
            weights[i + nu * jm] = wu * w_mid;
            points[i + nu * j1] = rot_point(p_world, tb);
            weights[i + nu * j1] = wu;
        }
    }

    let outer_uv = raw_uvs.remove(0);
    let hole_uvs = raw_uvs;
    let net = RationalNet::from_parts(
        deg_u,
        2,
        knots_u,
        knots_v,
        points,
        weights,
        outer_uv.clone(),
    )
    .ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::LeafPatchIrregular,
            "revolved STEP curve failed RationalNet construction",
        )
    })?;
    Ok((net, outer_uv, hole_uvs))
}

fn bound_value(b: std::ops::Bound<f64>, fallback: f64) -> f64 {
    match b {
        std::ops::Bound::Included(v) | std::ops::Bound::Excluded(v) if v.is_finite() => v,
        _ => fallback,
    }
}

fn sampled_surface_to_rational_net(
    surface: &Surface,
    loops: &mut [Vec<usize>],
    carriers: &mut [Vec<CarrierClass>],
    outer_declared: bool,
    vertices_mm: &[[f64; 3]],
    scale: f64,
    _diag_native: f64,
) -> Result<(RationalNet, Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>), Cause> {
    let ((ur0, ur1), (vr0, vr1)) = surface.parameter_range();
    let u_seed = (bound_value(ur0, 0.0), bound_value(ur1, TAU));
    let v_seed = (bound_value(vr0, 0.0), bound_value(vr1, TAU));
    let (mut raw_uvs, u_obs, v_obs) = unwrap_loop_uv_ranges(
        surface,
        false,
        false,
        u_seed,
        v_seed,
        loops,
        vertices_mm,
        scale,
    );
    const PARAM_PAD_MIN: f64 = 1.0e-5; // H-3: dimensionless surface parameter pad floor
    let u_pad = ((u_obs.1 - u_obs.0) * 0.02).max(PARAM_PAD_MIN);
    let v_pad = ((v_obs.1 - v_obs.0) * 0.02).max(PARAM_PAD_MIN);
    let u0 = u_obs.0 - u_pad;
    let u1 = u_obs.1 + u_pad;
    let v0 = v_obs.0 - v_pad;
    let v1 = v_obs.1 + v_pad;
    let du = (u1 - u0).max(f64::MIN_POSITIVE);
    let dv = (v1 - v0).max(f64::MIN_POSITIVE);

    for lv in &mut raw_uvs {
        for uv in lv.iter_mut() {
            uv[0] = ((uv[0] - u0) / du).clamp(0.0, 1.0);
            uv[1] = ((uv[1] - v0) / dv).clamp(0.0, 1.0);
        }
    }

    reorder_outer_by_uv_area(outer_declared, &mut raw_uvs, loops, carriers);

    const N_SAMPLE: usize = 8;
    let mut u_samples = Vec::with_capacity(N_SAMPLE + 1);
    let mut v_samples = Vec::with_capacity(N_SAMPLE + 1);
    for k in 0..=N_SAMPLE {
        u_samples.push(u0 + du * (k as f64) / (N_SAMPLE as f64));
        v_samples.push(v0 + dv * (k as f64) / (N_SAMPLE as f64));
    }
    let flip_u = signed_uv_area(&raw_uvs[0]) < 0.0;
    if flip_u {
        u_samples.reverse();
        for lv in &mut raw_uvs {
            for uv in lv.iter_mut() {
                uv[0] = 1.0 - uv[0];
            }
        }
    }

    let pts_grid: Vec<Vec<Point3>> = u_samples
        .iter()
        .map(|&uu| {
            v_samples
                .iter()
                .map(|&vv| {
                    let p = surface.subs(uu, vv);
                    Point3::new(p.x * scale, p.y * scale, p.z * scale)
                })
                .collect()
        })
        .collect();

    let ku = KnotVec::uniform_knot(1, N_SAMPLE);
    let kv = KnotVec::uniform_knot(1, N_SAMPLE);
    let bsp = BSplineSurface::new((ku, kv), pts_grid);
    let nu = bsp.control_points().len();
    let nv = bsp.control_points()[0].len();
    let mut points = Vec::with_capacity(nu * nv);
    let weights = vec![1.0; nu * nv];
    for j in 0..nv {
        for i in 0..nu {
            let p = bsp.control_points()[i][j];
            points.push([p.x, p.y, p.z]);
        }
    }
    let outer_uv = raw_uvs.remove(0);
    let hole_uvs = raw_uvs;
    let net = RationalNet::from_parts(
        1,
        1,
        bsp.uknot_vec().to_vec(),
        bsp.vknot_vec().to_vec(),
        points,
        weights,
        outer_uv.clone(),
    )
    .ok_or_else(|| {
        refusal_cause(
            Backing::Disproven,
            RefusalKind::LeafPatchIrregular,
            "sampled STEP surface failed RationalNet construction",
        )
    })?;
    Ok((net, outer_uv, hole_uvs))
}
