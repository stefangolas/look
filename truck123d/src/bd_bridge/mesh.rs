//! The mesh region of the drop-in executor binding (SPLIT-M1-MESH).
//!
//! The `Triangle` type, the mesh caches and builders, and the STL/GLB emit
//! writers, split verbatim out of `bd_bridge.rs`. The parent re-exports every
//! root name this region defined so no consumer path changes.

#![cfg_attr(
    not(test),
    warn(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

use super::*;

// ---------------------------------------------------------------------------
// STL meshing
// ---------------------------------------------------------------------------

/// One triangle: nine `f64` coordinates (three `x y z` vertices), world
/// space.
pub(crate) type Triangle = [f64; 9];

/// The angular resolution of the mesh (fixed, deterministic).
pub(crate) const MESH_SEGMENTS: usize = 64;

/// LP-TUBESHELL-READ-1: the closed-form area deficit of a regular
/// `segments`-gon inscribed in its circumscribing circle, measured against that
/// circle: `1 - N/(2pi) sin(2pi/N)`. This is the per-ring chord deficit H1
/// predicts for a circular tube section carried as an inscribed polygon. A
/// degenerate (fewer than three) segment count contributes no deficit.
pub fn predicted_chord_deficit(segments: usize) -> f64 {
    if segments < 3 {
        return 0.0;
    }
    let n = segments as f64;
    1.0 - (n / TAU) * (TAU / n).sin()
}

/// LP-TUBESHELL-READ-1: the `LOOK_TRACE`-gated `tubesweep_diag` seam. Emits one
/// line per segmented sweep/tube carrier with the angular segment count, the
/// requested mesh deflection (if any), the swept ring count and the closed-form
/// chord deficit that segment count predicts. INSTRUMENTATION ONLY: with the
/// trace off this returns before building a string; with it on the line is a
/// pure side effect (no geometry, carrier, mesh or verdict changes).
pub fn emit_tubesweep_diag(segments: usize, deflection: Option<f64>, ring_count: usize) {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    let deflection = match deflection {
        Some(value) => format!("{value}"),
        None => "none".to_string(),
    };
    look_trace(&format!(
        "tubesweep_diag segments={segments} deflection={deflection} ring_count={ring_count} predicted_chord_deficit={}",
        predicted_chord_deficit(segments)
    ));
}

/// LP-TUBESHELL-READ-1: emits the per-tube-shell diag for a Loft whose every
/// section is a single exact circle edge (the `bd.sweep(Circle(r), spline)`
/// tube carrier). The angular segment count is the landed `MESH_SEGMENTS`
/// tessellation the extraction/flux path consumes; the ring count is the number
/// of recorded stations swept (the ruled-loft path resolution). A section stack
/// that is not an all-single-circle tube emits nothing, so the seam is a strict
/// no-op for every other carrier.
pub(crate) fn emit_tube_shell_diag(sections: &[Vec<ProfileEdge>], deflection: Option<f64>) {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    if sections.len() < 2 {
        return;
    }
    let is_tube = sections
        .iter()
        .all(|section| matches!(section.as_slice(), [ProfileEdge::Circle { .. }]));
    if is_tube {
        emit_tubesweep_diag(MESH_SEGMENTS, deflection, sections.len());
    }
}

/// Angular segments for a circular sweep of `radius` under the requested
/// linear deflection: the chord sagitta `r(1 - cos(pi/n))` stays within the
/// deflection. `None` keeps the landed fixed `MESH_SEGMENTS` (the
/// deterministic fingerprint rule) bit-for-bit; the result is clamped to
/// `[8, 16384]`.
fn sweep_segments(radius: f64, deflection: Option<f64>) -> usize {
    match deflection {
        Some(d) if d.is_finite() && d > 0.0 => {
            let ratio = (1.0 - d / radius).clamp(-1.0, 1.0);
            let n = (std::f64::consts::PI / ratio.acos()).ceil();
            (n as usize).clamp(8, 16384)
        }
        _ => MESH_SEGMENTS,
    }
}

/// The memoized tessellation cache of one emit pass: the canonical solid spec
/// bytes plus the requested deflection maps to the shared local triangle soup.
/// It is a pure memo (lookup only); every artifact is assembled in fixed tree
/// order, so hash iteration never reaches an output.
#[derive(Default)]
struct MeshCache {
    meshes: std::collections::HashMap<MeshKey, std::rc::Rc<Vec<Triangle>>>,
}

/// The exact content key of one cached local mesh: the canonical serialized
/// solid spec and the deflection bits. The kernel's carriers are deterministic
/// canonical specs, so the key is an exact content identity -- never a fuzzy
/// geometric match and never coordinates-as-identity.
#[derive(PartialEq, Eq, Hash)]
struct MeshKey {
    spec: Vec<u8>,
    deflection: Option<u64>,
}

/// The canonical content bytes of one solid spec (the cache key's spec
/// component).
fn solid_spec_key(solid: &SolidSpec) -> Result<Vec<u8>, Refusal> {
    serde_json::to_vec(solid).map_err(|_| Refusal::Empty)
}

/// The shared local mesh of one solid: tessellate once per unique
/// `(spec, deflection)` and reuse the same allocation on every later copy.
fn cached_solid_mesh(
    cache: &mut MeshCache,
    solid: &SolidSpec,
    deflection: Option<f64>,
) -> Result<std::rc::Rc<Vec<Triangle>>, Refusal> {
    let key = MeshKey {
        spec: solid_spec_key(solid)?,
        deflection: deflection.map(f64::to_bits),
    };
    if let Some(mesh) = cache.meshes.get(&key) {
        return Ok(std::rc::Rc::clone(mesh));
    }
    let mesh = std::rc::Rc::new(solid_mesh(solid, deflection)?);
    cache.meshes.insert(key, std::rc::Rc::clone(&mesh));
    Ok(mesh)
}

/// Generates the world-space triangle soup of every part in the tree. The
/// `None`-deflection path (the landed fixed-resolution fingerprint rule)
/// bypasses the cache entirely and expands the bit-identical mesh; a requested
/// deflection memoizes one tessellation per unique solid and reuses it.
fn tree_mesh(root: &TreeNode, deflection: Option<f64>) -> Result<Vec<Triangle>, Refusal> {
    let mut triangles = Vec::new();
    if deflection.is_none() {
        append_node_mesh(root, &mut triangles, deflection)?;
        return Ok(triangles);
    }
    let mut cache = MeshCache::default();
    append_node_mesh_cached(root, &mut triangles, deflection, &mut cache)?;
    Ok(triangles)
}

/// Places one part's local triangle soup into world space: rotate each local
/// triangle by the recorded frame (or the pure-z `rz`), reflect the rotated
/// triangle across the recorded mirror plane, then translate by the recorded
/// origin. The composition is `translate(M o) Ã¢Ë†Ëœ mirror Ã¢Ë†Ëœ R`, which is exactly
/// the world reflection `M Ã¢Ë†Ëœ (translate(o) Ã¢Ë†Ëœ R)` for ANY rotation frame -- the
/// reflected origin is already recorded on the row, so the mirror is not
/// applied to the translation a second time.
fn place_part_triangles(part: &PartSpec, local: &[Triangle]) -> Vec<Triangle> {
    let rz = part.rz.to_radians();
    let cos = rz.cos();
    let sin = rz.sin();
    let mut placed = Vec::with_capacity(local.len());
    for tri in local {
        // The recorded per-axis scale acts in the local frame, first; a
        // negative determinant reverses the winding with the orientation.
        let tri = &match part.scale {
            Some([sx, sy, sz]) => {
                let mut t = *tri;
                for v in 0..3 {
                    t[v * 3] *= sx;
                    t[v * 3 + 1] *= sy;
                    t[v * 3 + 2] *= sz;
                }
                if sx * sy * sz < 0.0 {
                    for c in 0..3 {
                        t.swap(3 + c, 6 + c);
                    }
                }
                t
            }
            None => *tri,
        };
        let rotated = match part.rotation {
            Some(frame) => place_triangle_frame(*tri, frame, 0.0, 0.0, 0.0),
            None => place_triangle(*tri, cos, sin, 0.0, 0.0, 0.0),
        };
        let reflected = match part.mirror.as_deref() {
            Some(axis) => reflect_triangle(rotated, axis),
            None => rotated,
        };
        placed.push(place_triangle(reflected, 1.0, 0.0, part.x, part.y, part.z));
    }
    placed
}

// ---------------------------------------------------------------------------
// BO-060 D2/D3 -- the boolean result realization seam.
//
// The pipeline's consumers are wired here: a boolean whose result has been
// realized (a [`ResultGeometry`]: the assembled canonical solid plus its
// world-space triangle soup) is emitted as the boolean row's mesh (D2) and its
// plain facts are consulted by the facts path (D3). The realization is
// produced by the wired pipeline at the integration sweep; until a result is
// recorded for a node the emit leg keeps the landed base-operand behavior
// bit-for-bit, so single-tool recordings and existing renders are unchanged.
// ---------------------------------------------------------------------------

/// The process-wide memo of realized boolean results, keyed by the boolean
/// node's canonical content key. Pure lookup; hash iteration order never
/// reaches an output.
#[cfg(not(test))]
fn realized_result_memo() -> &'static Mutex<HashMap<ContentKey, crate::bo020_shim::ResultGeometry>>
{
    static MEMO: OnceLock<Mutex<HashMap<ContentKey, crate::bo020_shim::ResultGeometry>>> =
        OnceLock::new();
    MEMO.get_or_init(|| Mutex::new(HashMap::new()))
}

/// BO-060 D2: records the realized result geometry of a boolean node. Called by
/// the wired pipeline (D2) when a boolean row is executed into a canonical
/// solid; the recorded soup is what the emit leg then tessellates out.
#[cfg(not(test))]
pub fn record_realized_result(node: &TreeNode, geometry: crate::bo020_shim::ResultGeometry) {
    if let Some(key) = content_key(node) {
        lock_memo(realized_result_memo()).insert(key, geometry);
    }
}

/// The realized result of a node, when one has been recorded.
#[cfg(not(test))]
#[must_use]
pub fn realized_result_of(node: &TreeNode) -> Option<crate::bo020_shim::ResultGeometry> {
    let key = content_key(node)?;
    lock_memo(realized_result_memo()).get(&key).cloned()
}

// ISLAND: kept for the lib re-export surface (`lib.rs` re-exports it) and the
// BO-060/063/080 harness contract. HARNESS-ONLY (production API, no in-crate
// generator caller). planned: none.
/// BO-060 D2 probe seam: the emitted world-space triangle soup of a tree,
/// exactly the path [`write_tree_stl`] meshes. A realized boolean result is
/// emitted as the boolean row's mesh.
pub fn tree_mesh_triangles(
    root: &TreeNode,
    deflection: Option<f64>,
) -> Result<Vec<[f64; 9]>, Refusal> {
    tree_mesh(root, deflection)
}

/// BO-060 D3: the plain facts of an emitted result geometry. Faces and validity
/// come from the canonical solid; the volume (P4, REPORTED, never gating) is
/// the divergence-theorem volume of the world triangle soup; the bbox is the
/// soup's.
#[cfg(not(test))]
#[must_use]
pub fn result_facts(
    geometry: &crate::bo020_shim::ResultGeometry,
) -> crate::bo020_shim::ResultFacts {
    use truck_topology::shell::ShellCondition;
    let faces: usize = geometry
        .solid
        .boundaries()
        .iter()
        .map(|shell| shell.face_iter().count())
        .sum();
    let valid = !geometry.solid.boundaries().is_empty()
        && geometry
            .solid
            .boundaries()
            .iter()
            .all(|shell| shell.shell_condition() == ShellCondition::Closed);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut volume = 0.0f64;
    for tri in &geometry.triangles {
        for vertex in 0..3 {
            let p = [tri[vertex * 3], tri[vertex * 3 + 1], tri[vertex * 3 + 2]];
            for axis in 0..3 {
                if p[axis] < min[axis] {
                    min[axis] = p[axis];
                }
                if p[axis] > max[axis] {
                    max[axis] = p[axis];
                }
            }
        }
        let a = [tri[0], tri[1], tri[2]];
        let b = [tri[3], tri[4], tri[5]];
        let c = [tri[6], tri[7], tri[8]];
        let cross = [
            (b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]),
            (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]),
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]),
        ];
        volume += (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0;
    }
    crate::bo020_shim::ResultFacts {
        faces,
        valid,
        volume_p4: Some(volume.abs()),
        bbox: [min, max],
    }
}

// ---------------------------------------------------------------------------
// BO-070 L-emit-realization -- the production realization of a boolean row.
//
// BO-060 landed the CONSUME side (a realized result is emitted and probed);
// BO-070 wires the PRODUCE side into the production emit leg. The Boolean arm
// of `append_node_mesh` / `append_node_mesh_cached` / `collect_node_payloads`
// now attempts the realization itself: it stitches both operands (their
// recorded placement baked in), runs the shapeops boolean, tessellates the
// RESULT solid with the meshalgo robust tessellator and records the
// `ResultGeometry` in the BO-060 memo. A construction refusal propagates TYPED;
// the landed base-operand mesh fallback is gone, so a row can never silently
// ship the uncut skin again.
// ---------------------------------------------------------------------------

/// BO-070: the number of boolean rows the production emit leg has answered from
/// a realized result in this process. This is the L1 observable of
/// `L-emit-realization`: it increments on the real tree, never on a fixture
/// that records a result directly.
#[cfg(not(test))]
static BOOLEAN_REALIZATIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// BO-070 L1: the process-wide boolean-realization counter.
#[cfg(not(test))]
#[must_use]
pub fn boolean_realizations() -> u64 {
    BOOLEAN_REALIZATIONS.load(std::sync::atomic::Ordering::Relaxed)
}

/// BO-070 L1: resets the boolean-realization counter (tests and reuse).
#[cfg(not(test))]
pub fn reset_boolean_realizations() {
    BOOLEAN_REALIZATIONS.store(0, std::sync::atomic::Ordering::Relaxed);
}

/// Records one realized boolean row on the production emit leg.
#[cfg(not(test))]
fn record_boolean_realization() {
    BOOLEAN_REALIZATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// BO-070: the shapeops boolean mode of a recorded construction mode.
#[cfg(not(test))]
fn shapeops_boolean_mode(mode: crate::facade::ModeValue) -> truck_shapeops::facade::Mode {
    match mode {
        crate::facade::ModeValue::Add => truck_shapeops::facade::Mode::Add,
        crate::facade::ModeValue::Subtract => truck_shapeops::facade::Mode::Subtract,
        crate::facade::ModeValue::Intersect => truck_shapeops::facade::Mode::Intersect,
    }
}

/// BO-070: the affine placement of one recorded part as the shapeops/modeling
/// `Matrix4`: `translate(o) o mirror o R`, exactly the composition
/// [`place_part_triangles`] bakes into the emitted vertices. The recorded
/// origin already carries the reflected frame origin, so the mirror is applied
/// to the rotation only (never a second time to the translation).
#[cfg(not(test))]
fn placement_matrix(part: &PartSpec) -> truck_modeling::Matrix4 {
    use truck_modeling::{Matrix4, Rad, SquareMatrix, Vector3, Vector4};
    let rotation = match part.rotation {
        Some(frame) => Matrix4::from_cols(
            Vector4::new(frame.x_dir[0], frame.x_dir[1], frame.x_dir[2], 0.0),
            Vector4::new(frame.y_dir[0], frame.y_dir[1], frame.y_dir[2], 0.0),
            Vector4::new(frame.z_dir[0], frame.z_dir[1], frame.z_dir[2], 0.0),
            Vector4::new(0.0, 0.0, 0.0, 1.0),
        ),
        None => Matrix4::from_angle_z(Rad(part.rz.to_radians())),
    };
    let mirror = match part.mirror.as_deref() {
        Some("x") => Matrix4::from_nonuniform_scale(-1.0, 1.0, 1.0),
        Some("z") => Matrix4::from_nonuniform_scale(1.0, 1.0, -1.0),
        Some(_) => Matrix4::from_nonuniform_scale(1.0, -1.0, 1.0),
        None => Matrix4::identity(),
    };
    Matrix4::from_translation(Vector3::new(part.x, part.y, part.z)) * mirror * rotation
}

/// BO-070: stitches one boolean operand into a closed solid in WORLD space. The
/// operand must be a placed part: the stitcher consumes its `SolidSpec` and the
/// recorded placement is applied to the closed solid, so both operands enter
/// the boolean in their common world frame. A non-part operand (a nested
/// boolean, a group, a fillet) is the depth-2 composition cell and refuses
/// typed rather than being silently realized at depth 1.
#[cfg(not(test))]
fn stitch_placed_operand(node: &TreeNode) -> Result<crate::bo020_shim::StitchedSolid, Refusal> {
    let TreeNode::Part { part } = node else {
        // RZ-00: name the encountered operand kind. The n-ary fold's leaf index
        // is not reachable from this depth-1 site (the caller carries only the
        // node), so the `TreeNode` variant is the fingerprint the packet
        // authorizes in place of `#{i}`.
        let kind = match node {
            TreeNode::Part { .. } => "Part",
            TreeNode::Group { .. } => "Group",
            TreeNode::Boolean { .. } => "Boolean",
            TreeNode::Fillet { .. } => "Fillet",
            TreeNode::BlendRewrite { .. } => "BlendRewrite",
            TreeNode::ShellRewrite { .. } => "ShellRewrite",
            TreeNode::SkipMarker { .. } => "SkipMarker",
        };
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            crate::stitch::truncate_refusal_detail(format!(
                "boolean realization requires depth-1 part operands: operand={kind}"
            ))
            .as_str()
        ));
    };
    if part.scale.is_some() {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "a scaled boolean operand is answered by the realize path"
        ));
    }
    let stitched = crate::stitch::stitch_solid_spec(&part.solid).map_err(|stitch_err| {
        // RZ-00 L1: carry the stitcher's cause. `StitchRefusal` has Debug only
        // (adding `Display` is a public-surface change out of scope), so the
        // detail names the variant explicitly and fingerprints the refused
        // operand by its `SolidSpec` variant plus local bbox. The leaf fixture
        // is dumped behind `LOOK_FIXTURE_DUMP` inside the helper.
        envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            crate::stitch::operand_stitch_refusal_detail(&part.solid, &stitch_err).as_str()
        )
    })?;
    let placed = truck_modeling::builder::transformed(&stitched.solid, placement_matrix(part));
    crate::bo020_shim::StitchedSolid::try_new(placed, stitched.provenance)
}

/// BO-070: the emit-leg tessellation of a realized boolean result. Meshalgo's
/// robust tessellator (the same crate the shapeops pipeline consumes
/// transitively) turns the canonical result solid into polygons; a face whose
/// constraints could not be inserted carries no polygon and refuses typed
/// (`ConstructRefused`) rather than dropping geometry. The returned soup is the
/// world-space `[ax, ay, az, bx, by, bz, cx, cy, cz]` form the memo carries.
#[cfg(not(test))]
#[allow(clippy::result_large_err)]
fn tessellate_result_solid(
    solid: &crate::bo020_shim::CanonicalSolid,
    deflection: Option<f64>,
) -> Result<Vec<Triangle>, Refusal> {
    use truck_meshalgo::tessellation::{MeshedShape, RobustMeshableShape};
    // The emit-leg tolerance: the recorded deflection, or the shipped render
    // default when absent. The robust tessellator requires tol > 0.
    let tol = deflection.unwrap_or(0.4).max(1.0e-3);
    let meshed = solid.robust_triangulation(tol);
    for shell in meshed.boundaries() {
        for face in shell.face_iter() {
            if face.surface().is_none() {
                return Err(envelope_refuse!(
                    Refusal::UnsupportedEnvelope(EnvelopeCase::ConstructRefused),
                    "boolean result face failed robust tessellation"
                ));
            }
        }
    }
    let polygon = meshed.to_polygon();
    let positions = polygon.positions();
    let mut triangles: Vec<Triangle> = Vec::new();
    for face in polygon.face_iter() {
        if face.len() < 3 {
            continue;
        }
        let anchor = face[0].pos;
        for k in 1..face.len() - 1 {
            let (Some(pa), Some(pb), Some(pc)) = (
                positions.get(anchor),
                positions.get(face[k].pos),
                positions.get(face[k + 1].pos),
            ) else {
                return Err(envelope_refuse!(
                    Refusal::UnsupportedEnvelope(EnvelopeCase::ConstructRefused),
                    "tessellation vertex index out of range"
                ));
            };
            triangles.push([pa.x, pa.y, pa.z, pb.x, pb.y, pb.z, pc.x, pc.y, pc.z]);
        }
    }
    if triangles.is_empty() {
        return Err(Refusal::Empty);
    }
    Ok(triangles)
}

/// BO-070: attempts the production realization of one boolean row. Returns the
/// recorded result geometry on success; every construction refusal (operand
/// stitch, boolean lift/split, tessellation) propagates typed.
#[cfg(not(test))]
fn realize_boolean_node(
    boolean: &BooleanNode,
    deflection: Option<f64>,
) -> Result<crate::bo020_shim::ResultGeometry, Refusal> {
    let a = stitch_placed_operand(&boolean.a)?;
    let b = stitch_placed_operand(&boolean.b)?;
    let mut budget = Budget::new(1 << 14, 1 << 12, 64);
    let solid = crate::stitch::boolean_op_stitched(
        &a,
        shapeops_boolean_mode(boolean.mode),
        &b,
        &mut budget,
    )?;
    let triangles = tessellate_result_solid(&solid, deflection)?;
    crate::bo020_shim::ResultGeometry::try_new(solid, triangles)
}

/// The emitted mesh of one fillet row: the base box is built in its local
/// frame with planar faces (the carrier the exact kernel fillet consumes), the
/// recorded straight edges are blended by that fillet (quarter-cylinder edges,
/// sphere corners), and the result is tessellated and placed by the base
/// part's frame. A base or edge set outside the kernel fillet's envelope
/// refuses typed; the unfilleted base is never emitted.
#[cfg(not(test))]
fn realize_fillet_node(
    fillet: &FilletNode,
    deflection: Option<f64>,
) -> Result<Vec<Triangle>, Refusal> {
    use truck_shapeops::facade::BlendSpec;
    use truck_shapeops::rewrite::FilletSpec;
    let part = fillet_base_part(fillet)?;
    let SolidSpec::Box {
        length,
        width,
        height,
    } = &part.solid
    else {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "a fillet mesh needs a box base"
        ));
    };
    let half = truck_modeling::Point3::new(0.5 * length, 0.5 * width, 0.5 * height);
    let base =
        truck_modeling::primitive::cuboid(truck_base::bounding_box::BoundingBox::from_iter([
            truck_modeling::Point3::new(-half.x, -half.y, -half.z),
            half,
        ]));
    let specs: Vec<BlendSpec> = fillet
        .edges
        .iter()
        .map(|edge| {
            BlendSpec::Straight(FilletSpec {
                a: truck_modeling::Point3::new(edge.a[0], edge.a[1], edge.a[2]),
                b: truck_modeling::Point3::new(edge.b[0], edge.b[1], edge.b[2]),
                radius: fillet.radius,
            })
        })
        .collect();
    let mut budget = Budget::new(1 << 14, 1 << 12, 64);
    let solid = truck_shapeops::facade::fillet(&base, &specs, &mut budget)?.value;
    let local = tessellate_result_solid(&solid, deflection)?;
    Ok(place_part_triangles(part, &local))
}

/// The typed refusal of a fillet mesh consumer in a build without the
/// realization producer: the base-operand fallback is deleted.
#[cfg(test)]
fn fillet_mesh_refusal() -> Refusal {
    envelope_refuse!(
        Refusal::UnsupportedEnvelope(EnvelopeCase::ConstructRefused),
        "fillet realization producer unavailable in this build"
    )
}

/// The typed refusal of a boolean mesh consumer in a build that carries no
/// realization producer (the crate's own unit-test build and the `#[path]`
/// module-tree harnesses): the operand fallback is DELETED, so a boolean row
/// without an available realization refuses rather than shipping the base
/// operand.
#[cfg(test)]
fn boolean_mesh_refusal() -> Refusal {
    envelope_refuse!(
        Refusal::UnsupportedEnvelope(EnvelopeCase::ConstructRefused),
        "boolean realization producer unavailable in this build"
    )
}

fn append_node_mesh(
    node: &TreeNode,
    out: &mut Vec<Triangle>,
    deflection: Option<f64>,
) -> Result<(), Refusal> {
    match node {
        TreeNode::Part { part } => {
            let local = solid_mesh(&part.solid, deflection)?;
            out.extend(place_part_triangles(part, &local));
            Ok(())
        }
        // BO-070 L-emit-realization: a boolean row emits its REALIZED result
        // soup (the assembled solid's triangulation), never the base operand's.
        // A result recorded by the wired pipeline is consumed; otherwise the
        // emit leg realizes the row itself (stitch -> boolean -> tessellate ->
        // record). A construction refusal propagates typed; the base-operand
        // fallback is DELETED. BO-063 placement (merge resolution): the
        // Boolean node's own placement transforms the realized soup at emit;
        // the recorded result stays pre-placement.
        TreeNode::Boolean { boolean, placement } => {
            dispatch_boolean(boolean)?;
            #[cfg(not(test))]
            {
                if let Some(geometry) = realized_result_of(node) {
                    match placement {
                        Some(placement) => {
                            out.extend(placement.place_triangles(&geometry.triangles))
                        }
                        None => out.extend(geometry.triangles),
                    }
                    record_boolean_realization();
                    return Ok(());
                }
                let geometry = realize_boolean_node(boolean, deflection)?;
                let emitted = match placement {
                    Some(placement) => placement.place_triangles(&geometry.triangles),
                    None => geometry.triangles.clone(),
                };
                out.extend(emitted);
                record_realized_result(node, geometry);
                record_boolean_realization();
                Ok(())
            }
            #[cfg(test)]
            {
                let _ = boolean;
                Err(boolean_mesh_refusal())
            }
        }
        TreeNode::Fillet { fillet } => {
            #[cfg(not(test))]
            {
                out.extend(realize_fillet_node(fillet, deflection)?);
                Ok(())
            }
            #[cfg(test)]
            {
                let _ = (fillet, deflection);
                Err(fillet_mesh_refusal())
            }
        }
        TreeNode::BlendRewrite { .. } | TreeNode::ShellRewrite { .. } => Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "blend/shell rewrite mesh is emitted through bd_realize_glb"
        )),
        TreeNode::Group { group, .. } => {
            for child in group {
                append_node_mesh(child, out, deflection)?;
            }
            Ok(())
        }
        // A skip marker has no mesh; emitting nothing would be the silent-skip
        // class, so the mesh consumer refuses it typed.
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
}

/// The cache-aware sibling of [`append_node_mesh`]: identical parts share one
/// tessellation, expanded into world space per part. The tree order (and so
/// the output soup order) is unchanged.
fn append_node_mesh_cached(
    node: &TreeNode,
    out: &mut Vec<Triangle>,
    deflection: Option<f64>,
    cache: &mut MeshCache,
) -> Result<(), Refusal> {
    match node {
        TreeNode::Part { part } => {
            let local = cached_solid_mesh(cache, &part.solid, deflection)?;
            out.extend(place_part_triangles(part, local.as_slice()));
            Ok(())
        }
        TreeNode::Boolean { boolean, placement } => {
            dispatch_boolean(boolean)?;
            #[cfg(not(test))]
            {
                if let Some(geometry) = realized_result_of(node) {
                    match placement {
                        Some(placement) => {
                            out.extend(placement.place_triangles(&geometry.triangles))
                        }
                        None => out.extend(geometry.triangles),
                    }
                    record_boolean_realization();
                    return Ok(());
                }
                let geometry = realize_boolean_node(boolean, deflection)?;
                let emitted = match placement {
                    Some(placement) => placement.place_triangles(&geometry.triangles),
                    None => geometry.triangles.clone(),
                };
                out.extend(emitted);
                record_realized_result(node, geometry);
                record_boolean_realization();
                Ok(())
            }
            #[cfg(test)]
            {
                let _ = (boolean, &cache);
                Err(boolean_mesh_refusal())
            }
        }
        TreeNode::Fillet { fillet } => {
            let _ = cache;
            #[cfg(not(test))]
            {
                out.extend(realize_fillet_node(fillet, deflection)?);
                Ok(())
            }
            #[cfg(test)]
            {
                let _ = (fillet, deflection);
                Err(fillet_mesh_refusal())
            }
        }
        TreeNode::BlendRewrite { .. } | TreeNode::ShellRewrite { .. } => Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "blend/shell rewrite mesh is emitted through bd_realize_glb"
        )),
        TreeNode::Group { group, .. } => {
            for child in group {
                append_node_mesh_cached(child, out, deflection, cache)?;
            }
            Ok(())
        }
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
}

/// Reflects one local triangle across the recorded mirror coordinate plane.
fn reflect_triangle(tri: Triangle, axis: &str) -> Triangle {
    let mut reflected = [0.0f64; 9];
    for vertex in 0..3 {
        let p = [tri[vertex * 3], tri[vertex * 3 + 1], tri[vertex * 3 + 2]];
        let q = mirror_point(p, axis);
        reflected[vertex * 3] = q[0];
        reflected[vertex * 3 + 1] = q[1];
        reflected[vertex * 3 + 2] = q[2];
    }
    reflected
}

/// Translates a triangle by the part's world frame.
fn place_triangle(tri: Triangle, cos: f64, sin: f64, x: f64, y: f64, z: f64) -> Triangle {
    let mut placed = [0.0f64; 9];
    for vertex in 0..3 {
        let vx = tri[vertex * 3];
        let vy = tri[vertex * 3 + 1];
        let vz = tri[vertex * 3 + 2];
        let (px, py) = if sin == 0.0 && cos == 1.0 {
            (vx, vy)
        } else {
            (vx * cos - vy * sin, vx * sin + vy * cos)
        };
        placed[vertex * 3] = px + x;
        placed[vertex * 3 + 1] = py + y;
        placed[vertex * 3 + 2] = vz + z;
    }
    placed
}

/// Translates a triangle by the part's world frame carrying a recorded full
/// orthonormal rotation (the frame replaces the pure-z rotation path).
fn place_triangle_frame(tri: Triangle, frame: RotationFrame, x: f64, y: f64, z: f64) -> Triangle {
    let mut placed = [0.0f64; 9];
    for vertex in 0..3 {
        let vx = tri[vertex * 3];
        let vy = tri[vertex * 3 + 1];
        let vz = tri[vertex * 3 + 2];
        let p = frame.apply([vx, vy, vz]);
        placed[vertex * 3] = p[0] + x;
        placed[vertex * 3 + 1] = p[1] + y;
        placed[vertex * 3 + 2] = p[2] + z;
    }
    placed
}

/// The local (origin-frame) triangle soup of one solid.
pub(crate) fn solid_mesh(
    solid: &SolidSpec,
    deflection: Option<f64>,
) -> Result<Vec<Triangle>, Refusal> {
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => Ok(box_mesh(*length, *width, *height)),
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => {
            let about_z = cylinder_z_mesh(*radius, *height, deflection)?;
            Ok(match axis.as_str() {
                // the corpus's (0, 90, 0) rotation: z axis -> x axis
                "x" => about_z.iter().map(|tri| rotate_mesh_y90(*tri)).collect(),
                // the corpus's (90, 0, 0) rotation: z axis -> y axis
                "y" => about_z
                    .iter()
                    .map(|tri| rotate_mesh_x_neg90(*tri))
                    .collect(),
                _ => about_z,
            })
        }
        SolidSpec::Sphere { radius } => sphere_mesh(*radius, deflection),
        SolidSpec::Cone {
            bottom_radius,
            top_radius,
            height,
        } => cone_z_mesh(*bottom_radius, *top_radius, *height, deflection),
        SolidSpec::Torus { major, minor } => torus_mesh(*major, *minor, deflection),
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => lathe_mesh(profile, *arc_deg, *start_deg, deflection),
        SolidSpec::SectionLathe { .. } => {
            // The revolved multi-contour cap is the annular band between
            // corresponding rings; the landed lathe mesh arm builds only a
            // single-ring cap fan, so a multi-contour revolution refuses typed
            // naming the case rather than emitting a fan that double-covers the
            // hole.
            Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ))
        }
        SolidSpec::Prism {
            profile,
            amount,
            both,
        } => prism_mesh(profile, *amount, *both),
        SolidSpec::SectionPrism {
            profile,
            holes,
            amount,
            both,
        } => prism_mesh_multi(profile, holes, *amount, *both),
        SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            trim_curve,
            trim_net,
            tolerance,
        } => {
            if trim_net.is_empty() && !trim_curve.is_empty() {
                let spans = trim_prism_spans(profile, trim_curve, trim_net)?;
                return spline_prism_facts(&spans, *amount, *both).map(|(_, _, mesh)| mesh);
            }
            trim_amount_guard(*amount)?;
            crate::python::binding::trim_extrude_solid(
                profile, *amount, *both, trim_curve, trim_net, *tolerance,
            )
            .map(|facts| facts.mesh)
            .map_err(trim_binding_error_to_refusal)
        }
        SolidSpec::Loft {
            sections,
            closed,
            reconcile,
        } if split_loft_apexes(sections).is_some() => {
            // The core loft plus a fan from each apex over its end ring. The
            // core's end cap stays inside the solid (hidden by the cone).
            let (first, last, core) = split_loft_apexes(sections).ok_or(Refusal::Empty)?;
            let mut out = solid_mesh(
                &SolidSpec::Loft {
                    sections: core.clone(),
                    closed: *closed,
                    reconcile: *reconcile,
                },
                deflection,
            )?;
            for (apex, section) in [(first, core.first()), (last, core.last())] {
                let (Some(apex), Some(section)) = (apex, section) else {
                    continue;
                };
                let ring = profile_loop(section)?.verts;
                let n = ring.len() as f64;
                let c = ring.iter().fold([0.0; 3], |acc, p| {
                    [acc[0] + p[0] / n, acc[1] + p[1] / n, acc[2] + p[2] / n]
                });
                let inside = [
                    0.5 * (c[0] + apex[0]),
                    0.5 * (c[1] + apex[1]),
                    0.5 * (c[2] + apex[2]),
                ];
                for k in 0..ring.len() {
                    let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                    let u = [a[0] - apex[0], a[1] - apex[1], a[2] - apex[2]];
                    let w = [b[0] - apex[0], b[1] - apex[1], b[2] - apex[2]];
                    let nrm = [
                        u[1] * w[2] - u[2] * w[1],
                        u[2] * w[0] - u[0] * w[2],
                        u[0] * w[1] - u[1] * w[0],
                    ];
                    let mid = [
                        (apex[0] + a[0] + b[0]) / 3.0 - inside[0],
                        (apex[1] + a[1] + b[1]) / 3.0 - inside[1],
                        (apex[2] + a[2] + b[2]) / 3.0 - inside[2],
                    ];
                    let outward = nrm[0] * mid[0] + nrm[1] * mid[1] + nrm[2] * mid[2] > 0.0;
                    let (p, q) = if outward { (a, b) } else { (b, a) };
                    out.push([
                        apex[0], apex[1], apex[2], p[0], p[1], p[2], q[0], q[1], q[2],
                    ]);
                }
            }
            Ok(out)
        }
        SolidSpec::Loft {
            sections, closed, ..
        } => {
            // LP-TUBESHELL-READ-1: the tube-shell attribution seam (mesh path).
            emit_tube_shell_diag(sections, deflection);
            match transport_circle_stations(sections, *closed) {
                Some(transported) => loft_mesh(&transported, *closed),
                None => loft_mesh(sections, *closed),
            }
        }
        SolidSpec::Member {
            profile, stations, ..
        } => member_mesh(&member_sections(profile, stations)?),
        SolidSpec::ScrewSweep {
            section,
            origin,
            axis,
            lead,
            turn,
        } => solid_mesh(
            &SolidSpec::Loft {
                sections: screw_stations(section, *origin, *axis, *lead, *turn),
                closed: false,
                reconcile: false,
            },
            deflection,
        ),
        SolidSpec::Polyhedron { vertices, faces } => polyhedron_mesh(vertices, faces),
        SolidSpec::Tube {
            radius,
            x_dir,
            y_dir,
            pieces,
        } => tube_mesh(*radius, (*x_dir, *y_dir), pieces),
    }
}

/// The local mesh of an extruded prism: the profile boundary swept between the
/// two end planes plus cap fans. Deterministic, closed, no duplicate vertices.
pub(crate) fn prism_mesh(
    profile: &[ProfileEdge],
    amount: f64,
    both: bool,
) -> Result<Vec<Triangle>, Refusal> {
    let geom = prism_geom(profile, amount, both)?;
    let norm = geom.loop3.normal;
    let verts = &geom.loop3.verts;
    let count = verts.len();
    let centroid = {
        let mut c = [0.0f64; 3];
        for v in verts {
            c[0] += v[0];
            c[1] += v[1];
            c[2] += v[2];
        }
        let k = 1.0 / count as f64;
        [c[0] * k, c[1] * k, c[2] * k]
    };
    let bottom: Vec<[f64; 3]> = verts
        .iter()
        .map(|v| {
            [
                v[0] + geom.t_lo * norm[0],
                v[1] + geom.t_lo * norm[1],
                v[2] + geom.t_lo * norm[2],
            ]
        })
        .collect();
    let top: Vec<[f64; 3]> = verts
        .iter()
        .map(|v| {
            [
                v[0] + geom.t_hi * norm[0],
                v[1] + geom.t_hi * norm[1],
                v[2] + geom.t_hi * norm[2],
            ]
        })
        .collect();
    let cb = [
        centroid[0] + geom.t_lo * norm[0],
        centroid[1] + geom.t_lo * norm[1],
        centroid[2] + geom.t_lo * norm[2],
    ];
    let ct = [
        centroid[0] + geom.t_hi * norm[0],
        centroid[1] + geom.t_hi * norm[1],
        centroid[2] + geom.t_hi * norm[2],
    ];
    let mut out = Vec::new();
    for i in 0..count {
        let j = (i + 1) % count;
        push_quad(&mut out, bottom[i], bottom[j], top[j], top[i]);
    }
    for i in 0..count {
        let j = (i + 1) % count;
        push_tri(&mut out, cb, bottom[j], bottom[i]);
        push_tri(&mut out, ct, top[i], top[j]);
    }
    Ok(out)
}

/// The oriented rings of a planar multi-contour section: the outer boundary
/// first, then one ring per hole. Every ring is independently connected by the
/// landed `orient_profile_ring` (through `profile_loop`); each hole is
/// normalized to the winding opposite the outer ring (negative flux through the
/// same per-patch machinery). The rings must be coplanar with the outer plane
/// and strictly nested (a hole inside the outer ring, holes disjoint), and the
/// matched cap strip needs the same vertex count as the outer ring; anything
/// ambiguous refuses typed (`E_NESTING_INVALID` at the door).
fn prism_section_rings(
    profile: &[ProfileEdge],
    holes: &[Vec<ProfileEdge>],
) -> Result<Vec<ProfileLoop>, Refusal> {
    let outer = profile_loop(profile)?;
    if holes.is_empty() {
        return Ok(vec![outer]);
    }
    let n = outer.normal;
    let scale = outer.scale.max(1.0);
    let plane_tol = 1e-7 * scale;
    let hit_tol = 1e-9 * scale;
    let origin = *outer.verts.first().ok_or(Refusal::Empty)?;
    let (u, v) = section_plane_basis(n)?;
    let outer2 = project_loop(&outer, u, v);
    let mut rings = Vec::with_capacity(holes.len() + 1);
    rings.push(outer);
    for hole in holes {
        let mut h = profile_loop(hole)?;
        // Coplanarity with the outer section plane.
        for p in &h.verts {
            let rel = v3_sub(*p, origin);
            if v3_dot(rel, n).abs() > plane_tol {
                return Err(envelope_refuse!(
                    Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                    ""
                ));
            }
        }
        // Normalize the hole winding opposite the outer ring.
        if v3_dot(h.normal, n) > 0.0 {
            h.verts.reverse();
            h.normal = [-h.normal[0], -h.normal[1], -h.normal[2]];
        }
        // Strict nesting: every hole vertex inside the outer ring, and no hole
        // vertex inside another hole (a crossing/overlap is detected by
        // containment of the other ring's vertices).
        let h2 = project_loop(&h, u, v);
        for p in &h2 {
            if !point_in_polygon(*p, &outer2, hit_tol) {
                return Err(envelope_refuse!(
                    Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                    ""
                ));
            }
        }
        for other in rings.iter().skip(1) {
            let o2 = project_loop(other, u, v);
            for p in &h2 {
                if point_in_polygon(*p, &o2, hit_tol) {
                    return Err(envelope_refuse!(
                        Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                        ""
                    ));
                }
            }
        }
        rings.push(h);
    }
    Ok(rings)
}

/// The local mesh of an extruded multi-contour prism: the outer wall plus one
/// inward wall per hole, and the planar cap as the matched quad strip between
/// the outer ring and each hole (no centroid fan, so the 4b degenerate-normal-
/// cone class never arises). Deterministic and closed.
fn prism_mesh_multi(
    profile: &[ProfileEdge],
    holes: &[Vec<ProfileEdge>],
    amount: f64,
    both: bool,
) -> Result<Vec<Triangle>, Refusal> {
    let geom = prism_geom(profile, amount, both)?;
    let rings = prism_section_rings(profile, holes)?;
    let outer = rings.first().ok_or(Refusal::Empty)?;
    let norm = outer.normal;
    let t_lo = geom.t_lo;
    let t_hi = geom.t_hi;
    let mut out = Vec::new();
    for (index, ring) in rings.iter().enumerate() {
        let verts = &ring.verts;
        let count = verts.len();
        for i in 0..count {
            let j = (i + 1) % count;
            let (Some(v_i), Some(v_j)) = (verts.get(i), verts.get(j)) else {
                return Err(Refusal::Empty);
            };
            let b_i = offset_point(*v_i, norm, t_lo);
            let b_j = offset_point(*v_j, norm, t_lo);
            let t_i = offset_point(*v_i, norm, t_hi);
            let t_j = offset_point(*v_j, norm, t_hi);
            if index == 0 {
                push_quad(&mut out, b_i, b_j, t_j, t_i);
            } else {
                // The hole wall faces into the void.
                push_quad(&mut out, b_j, b_i, t_i, t_j);
            }
        }
    }
    for hole in rings.iter().skip(1) {
        let ov = &outer.verts;
        let hv = &hole.verts;
        if ov.len() != hv.len() || ov.len() < 3 {
            return Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ));
        }
        let count = ov.len();
        for i in 0..count {
            let j = (i + 1) % count;
            let (Some(o_i), Some(o_j), Some(h_i), Some(h_j)) =
                (ov.get(i), ov.get(j), hv.get(i), hv.get(j))
            else {
                return Err(Refusal::Empty);
            };
            let hb_i = offset_point(*h_i, norm, t_lo);
            let hb_j = offset_point(*h_j, norm, t_lo);
            let ob_i = offset_point(*o_i, norm, t_lo);
            let ob_j = offset_point(*o_j, norm, t_lo);
            push_quad(&mut out, hb_i, hb_j, ob_j, ob_i);
            let ht_i = offset_point(*h_i, norm, t_hi);
            let ht_j = offset_point(*h_j, norm, t_hi);
            let ot_i = offset_point(*o_i, norm, t_hi);
            let ot_j = offset_point(*o_j, norm, t_hi);
            push_quad(&mut out, ot_i, ot_j, ht_j, ht_i);
        }
    }
    Ok(out)
}

/// The deterministic in-plane basis `(u, v)` of the section plane normal.
fn section_plane_basis(n: [f64; 3]) -> Result<([f64; 3], [f64; 3]), Refusal> {
    let mag = v3_norm(n);
    if !mag.is_finite() || mag <= 0.0 {
        return Err(Refusal::Empty);
    }
    let unit = [n[0] / mag, n[1] / mag, n[2] / mag];
    let u = perp_unit(unit);
    Ok((u, v3_cross(unit, u)))
}

/// Projects a loop's vertices into the section plane basis.
fn project_loop(loop3: &ProfileLoop, u: [f64; 3], v: [f64; 3]) -> Vec<[f64; 2]> {
    loop3
        .verts
        .iter()
        .map(|p| [v3_dot(*p, u), v3_dot(*p, v)])
        .collect()
}

/// Whether `p` lies inside (or on the boundary of) the simple polygon `poly`.
fn point_in_polygon(p: [f64; 2], poly: &[[f64; 2]], tol: f64) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (Some(a), Some(b)) = (poly.get(i), poly.get(j)) else {
            return false;
        };
        let (a, b) = (*a, *b);
        if point_on_segment(p, a, b, tol) {
            return true;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0];
            if p[0] < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Whether `p` lies on the segment `a`-`b` within `tol`.
fn point_on_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2], tol: f64) -> bool {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let len = (ab[0] * ab[0] + ab[1] * ab[1]).sqrt();
    if len <= 0.0 {
        return false;
    }
    if ((ab[0] * ap[1] - ab[1] * ap[0]) / len).abs() > tol {
        return false;
    }
    let dot = ap[0] * ab[0] + ap[1] * ab[1];
    dot >= -tol && dot <= len * len + tol
}

/// Offsets a point along the section normal by `t`.
fn offset_point(p: [f64; 3], n: [f64; 3], t: f64) -> [f64; 3] {
    [p[0] + t * n[0], p[1] + t * n[1], p[2] + t * n[2]]
}

// ---------------------------------------------------------------------------
// MONO-4-TRIM-IDIOMS: the corpus spline-profile extrude idiom.
// ---------------------------------------------------------------------------
//
// `surfaces.rounded_plate_pts` / `suspension._plate` author a closed plate
// section as ONE periodic spline and extrude it symmetrically:
//
//     bd.extrude(plane * bd.make_face(bd.Spline(*pts, periodic=True)),
//                amount, both=True)
//
// (the rear-wing louvre cutters, `rear_wing.py:390`; the suspension `_plate`
// profiles, `suspension.py:162`). The door records that composition as a
// `trim_prism` row with an EMPTY line base profile and no pullback net: the
// recorded spline curve is the base profile, not a trim. The landed trim
// constructor reads a spline carrier as a trim loop over the base's bounding
// rectangle and refuses typed (`trim_pullback_missing`) because no pullback
// net is recorded. The idiom is not a trim at all -- it is the local-frame
// extrude stage over a closed spline base loop -- so this arm realizes it
// exactly with the landed clamped-cubic reconstruction and the Green's-theorem
// loop area the lathe/loft/member arms already integrate. No intersection
// between spline-carried solids is involved; a later `surfaces.cut` of such a
// prism against a spline-carried shell is the wave-3 boolean frontier and
// stays a typed refusal at the boolean boundary.

/// The reconstructed closed boundary of an admitted trimmed-prism row.
///
/// Two recorded shapes are admitted as an exact prism over a closed planar
/// boundary:
///
///  * the spline-profile extrude idiom (MONO-4): an empty line profile and a
///    closed recorded spline curve (the corpus periodic outline);
///  * the mixed boundary: the recorded line edges plus one or more spline runs
///    whose concatenated samples are `trim_curve` (the corpus `_sill_cutter` /
///    `_xz_band` side profiles), chained into one closed ring.
///
/// A recorded pullback net means the binding's real-trim constructor owns the
/// row; a boundary the line edges and spline runs cannot chain into one closed
/// ring (a genuine interior trim loop) is outside the envelope and refuses
/// typed naming the missing piece.
pub(crate) fn trim_prism_ring(
    profile: &[ProfileEdge],
    trim_curve: &[[f64; 3]],
    trim_net: &[Vec<f64>],
) -> Result<Vec<ProfileEdge>, Refusal> {
    if !trim_net.is_empty() {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::ConstructRefused),
            ""
        ));
    }
    if trim_curve.is_empty() {
        return Err(Refusal::Empty);
    }
    if profile.is_empty() {
        // The pure spline-profile idiom records one closed spline curve (the
        // door appends the closure sample). An open recorded curve is not a
        // closed base profile and refuses typed, never a bounded guess.
        let mut scale = 0.0f64;
        for p in trim_curve {
            for c in p {
                if !c.is_finite() {
                    return Err(Refusal::Empty);
                }
                scale = scale.max(c.abs());
            }
        }
        let first = *trim_curve.first().ok_or(Refusal::Empty)?;
        let last = *trim_curve.last().ok_or(Refusal::Empty)?;
        if v3_norm(v3_sub(last, first)) > 1.0e-9 * (1.0 + scale) {
            return Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ));
        }
        return Ok(vec![ProfileEdge::Spline {
            points: trim_curve.to_vec(),
            net: None,
        }]);
    }
    mixed_trim_prism_ring(profile, trim_curve)
}

/// Whether one recorded line edge joins the two samples `a`-`b` (either
/// orientation) within `tol`.
fn line_edge_matches(edge: &ProfileEdge, a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    let ProfileEdge::Line { a: ea, b: eb } = edge else {
        return false;
    };
    let forward = v3_norm(v3_sub(*ea, a)) <= tol && v3_norm(v3_sub(*eb, b)) <= tol;
    let reverse = v3_norm(v3_sub(*ea, b)) <= tol && v3_norm(v3_sub(*eb, a)) <= tol;
    forward || reverse
}

/// Whether the sample `p` is the start or end vertex of one recorded line edge
/// (either orientation) within `tol`. These are exactly the vertices at which
/// the recorded line edges meet the spline runs of the concatenated
/// `trim_curve`; a break between two such vertices is a recorded segment
/// boundary, not a smooth continuation of one spline run.
fn line_vertex_matches(profile: &[ProfileEdge], p: [f64; 3], tol: f64) -> bool {
    profile.iter().any(|edge| {
        let ProfileEdge::Line { a, b } = edge else {
            return false;
        };
        v3_norm(v3_sub(*a, p)) <= tol || v3_norm(v3_sub(*b, p)) <= tol
    })
}

/// The mixed line+spline boundary ring: splits the concatenated spline samples
/// at the segments that coincide with a recorded line edge and at the breaks
/// where two recorded line-edge vertices meet (the concatenation seam between
/// two spline runs, e.g. the mirrored halves of the hypercar floor outline),
/// then joins the spline runs and the remaining line edges into one edge list.
/// The result is oriented and closure-checked by [`spline_loop_spans`]; a
/// genuine interior trim loop (disconnected from the base boundary) fails that
/// closure and refuses.
fn mixed_trim_prism_ring(
    profile: &[ProfileEdge],
    trim_curve: &[[f64; 3]],
) -> Result<Vec<ProfileEdge>, Refusal> {
    let mut scale = 0.0f64;
    for p in trim_curve {
        for c in p {
            if !c.is_finite() {
                return Err(Refusal::Empty);
            }
            scale = scale.max(c.abs());
        }
    }
    for edge in profile {
        if let Some((a, b)) = profile_edge_endpoints(edge) {
            for p in [a, b] {
                for c in p {
                    if !c.is_finite() {
                        return Err(Refusal::Empty);
                    }
                    scale = scale.max(c.abs());
                }
            }
        }
    }
    let tol = 1.0e-9 * (1.0 + scale);
    // The door closes a recorded spline outline on its first sample; the
    // appended duplicate is not a boundary segment.
    let mut points = trim_curve.to_vec();
    if points.len() >= 2 {
        let first = points[0];
        let last = *points.last().ok_or(Refusal::Empty)?;
        if v3_norm(v3_sub(last, first)) <= tol {
            points.pop();
        }
    }
    if points.len() < 2 {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::ConstructRefused),
            ""
        ));
    }
    let mut matched = vec![false; profile.len()];
    let mut ring: Vec<ProfileEdge> = Vec::new();
    let mut run_start = 0usize;
    for i in 0..points.len() - 1 {
        let a = points[i];
        let b = points[i + 1];
        let hit = profile
            .iter()
            .enumerate()
            .find(|(index, edge)| !matched[*index] && line_edge_matches(edge, a, b, tol));
        if let Some((index, _)) = hit {
            if i > run_start {
                ring.push(ProfileEdge::Spline {
                    points: points[run_start..=i].to_vec(),
                    net: None,
                });
            }
            ring.push(profile[index].clone());
            matched[index] = true;
            run_start = i + 1;
        } else if i > run_start
            && line_vertex_matches(profile, a, tol)
            && line_vertex_matches(profile, b, tol)
        {
            // Two recorded line-edge vertices meet across this sample pair but
            // the pair is not itself a recorded line edge: the concatenated
            // samples of one spline run end at `a` and the next run starts at
            // `b`. Close the current run and begin the next; the following
            // line edges are chained by `orient_profile_ring`.
            ring.push(ProfileEdge::Spline {
                points: points[run_start..=i].to_vec(),
                net: None,
            });
            run_start = i + 1;
        }
    }
    if points.len() - 1 > run_start {
        ring.push(ProfileEdge::Spline {
            points: points[run_start..].to_vec(),
            net: None,
        });
    }
    for (index, edge) in profile.iter().enumerate() {
        if !matched[index] {
            ring.push(edge.clone());
        }
    }
    Ok(ring)
}

/// The exact closed span loop of an admitted trimmed-prism row, or the typed
/// refusal naming the piece the boundary cannot supply. `spline_loop_spans`
/// reports a non-canonical carrier for a ring that does not close; the
/// admission boundary renames that to the constructive refusal so a missing
/// boundary piece is never a bare envelope case.
pub(crate) fn trim_prism_spans(
    profile: &[ProfileEdge],
    trim_curve: &[[f64; 3]],
    trim_net: &[Vec<f64>],
) -> Result<Vec<SpanPoly3>, Refusal> {
    let ring = trim_prism_ring(profile, trim_curve, trim_net)?;
    match spline_loop_spans(&ring) {
        Ok(spans) => Ok(spans),
        Err(Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier)) => {
            Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::ConstructRefused),
                ""
            ))
        }
        Err(other) => Err(other),
    }
}

/// The realized `(volume, local_bbox, local_mesh)` of one trimmed-prism row.
type SplinePrismFacts = (f64, [[f64; 3]; 2], Vec<Triangle>);

/// The exact local facts of one admitted trimmed-prism row: the prism over the
/// reconstructed closed boundary loop, swept along the loop's plane normal.
/// The boundary is supplied already closed (see [`trim_prism_spans`]); a
/// degenerate or zero-area loop refuses typed, never a bounded guess.
pub(crate) fn spline_prism_facts(
    spans: &[SpanPoly3],
    amount: f64,
    both: bool,
) -> Result<SplinePrismFacts, Refusal> {
    if !amount.is_finite() || amount == 0.0 {
        return Err(Refusal::Empty);
    }
    let area_vec = spline_loop_area_vector(spans);
    let area = v3_norm(area_vec);
    if !area.is_finite() || area <= 0.0 {
        return Err(Refusal::Empty);
    }
    let normal = [area_vec[0] / area, area_vec[1] / area, area_vec[2] / area];
    // A signed amount sweeps along the loop's negative normal (the build123d
    // extrude direction); `both` is symmetric.
    let (t_lo, t_hi) = if both {
        (-amount.abs(), amount.abs())
    } else if amount > 0.0 {
        (0.0, amount)
    } else {
        (amount, 0.0)
    };
    let volume = area * (t_hi - t_lo);

    // The exact local AABB: the loop's span-extrema box widened along the
    // sweep normal (the sweep parameter is independent of the cross-section).
    let [b_lo, b_hi] = spline_loop_bbox3(spans)?;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for (((normal_axis, lo), hi), (b_lo_axis, b_hi_axis)) in normal
        .iter()
        .zip(min.iter_mut())
        .zip(max.iter_mut())
        .zip(b_lo.iter().zip(b_hi.iter()))
    {
        let (d_min, d_max) = if *normal_axis >= 0.0 {
            (t_lo * normal_axis, t_hi * normal_axis)
        } else {
            (t_hi * normal_axis, t_lo * normal_axis)
        };
        *lo = *b_lo_axis + d_min;
        *hi = *b_hi_axis + d_max;
    }
    if !min[0].is_finite() || !max[0].is_finite() {
        return Err(Refusal::Empty);
    }

    // The deterministic swept mesh: the sampled reconstructed loop at the two
    // sweep planes plus the two cap fans (the spline-profile `prism_mesh`).
    let profile = sample_loop3(spans);
    let count = profile.len();
    if count < 3 {
        return Err(Refusal::Empty);
    }
    let mut bottom = Vec::with_capacity(count);
    let mut top = Vec::with_capacity(count);
    for v in &profile {
        bottom.push([
            v[0] + t_lo * normal[0],
            v[1] + t_lo * normal[1],
            v[2] + t_lo * normal[2],
        ]);
        top.push([
            v[0] + t_hi * normal[0],
            v[1] + t_hi * normal[1],
            v[2] + t_hi * normal[2],
        ]);
    }
    let cb = centroid3(&bottom);
    let ct = centroid3(&top);
    let mut mesh = Vec::new();
    for i in 0..count {
        let j = (i + 1) % count;
        let (Some(b0), Some(b1)) = (bottom.get(i), bottom.get(j)) else {
            return Err(Refusal::Empty);
        };
        let (Some(t0), Some(t1)) = (top.get(i), top.get(j)) else {
            return Err(Refusal::Empty);
        };
        push_quad(&mut mesh, *b0, *b1, *t1, *t0);
    }
    for i in 0..count {
        let j = (i + 1) % count;
        let (Some(b0), Some(b1)) = (bottom.get(i), bottom.get(j)) else {
            return Err(Refusal::Empty);
        };
        let (Some(t0), Some(t1)) = (top.get(i), top.get(j)) else {
            return Err(Refusal::Empty);
        };
        push_tri(&mut mesh, cb, *b1, *b0);
        push_tri(&mut mesh, ct, *t0, *t1);
    }
    Ok((volume, [min, max], mesh))
}

/// The local mesh of a loft chain: ruled quads between matching vertices of
/// consecutive sections, plus cap fans on the two end sections of an open
/// chain. A closed halo row's last station repeats the first station, so the
/// side surface closes on itself and needs no caps.
fn loft_mesh(sections: &[Vec<ProfileEdge>], closed: bool) -> Result<Vec<Triangle>, Refusal> {
    // The certified spline-section class meshes through the reconstructed
    // ruled surface; a closed smooth chain has no certificate.
    if loft_sections(sections).is_err() {
        if closed {
            return Err(open_smooth_loft());
        }
        return spline_loft_mesh(sections);
    }
    let validated = loft_sections(sections)?;
    let loops = &validated.loops;
    let mut out = Vec::new();
    // A matched conic/curved stack re-samples every section with the same
    // per-segment sample count so the corresponding mesh vertices line up even
    // when the recorded arc spans (and hence the landed tessellation counts)
    // differ. A polygon/circle stack keeps the landed vertex list unchanged.
    let owns_segments = loops.iter().any(|loop3| loop3.segments.is_some());
    let rings: Vec<Vec<[f64; 3]>> = if owns_segments {
        loops
            .iter()
            .map(|loop3| matched_segment_ring(loop3, MESH_SEGMENTS))
            .collect()
    } else {
        Vec::new()
    };
    let ring_at = |i: usize| -> &[[f64; 3]] {
        if owns_segments {
            &rings[i]
        } else {
            &loops[i].verts
        }
    };
    let seg_count = loops.len() - 1;
    for j in 0..seg_count {
        let a = ring_at(j);
        let b = ring_at(j + 1);
        let n = a.len();
        for i in 0..n {
            let k = (i + 1) % n;
            push_quad(&mut out, a[i], a[k], b[k], b[i]);
        }
    }
    if !closed {
        let c_first = if owns_segments {
            ring_centroid(&rings[0])
        } else {
            loop_centroid(&loops[0])
        };
        let last_index = loops.len() - 1;
        let c_last = if owns_segments {
            ring_centroid(&rings[last_index])
        } else {
            loop_centroid(&loops[last_index])
        };
        let first = ring_at(0);
        let n = first.len();
        for i in 0..n {
            let j = (i + 1) % n;
            push_tri(&mut out, c_first, first[i], first[j]);
        }
        let last = ring_at(last_index);
        let n = last.len();
        for i in 0..n {
            let j = (i + 1) % n;
            push_tri(&mut out, c_last, last[i], last[j]);
        }
    }
    Ok(out)
}

/// The matched mesh ring of one section: a fixed number of samples per exact
/// segment for a conic/curved section, the landed tessellation otherwise.
fn matched_segment_ring(loop3: &ProfileLoop, samples_per_segment: usize) -> Vec<[f64; 3]> {
    match &loop3.segments {
        Some(segs) => {
            let n = samples_per_segment.max(1);
            let mut out = Vec::with_capacity(segs.len() * n);
            for seg in segs {
                for k in 0..n {
                    out.push(segment_point(*seg, k as f64 / n as f64));
                }
            }
            out
        }
        None => loop3.verts.clone(),
    }
}

/// The centroid of a mesh ring (the cap fan apex).
fn ring_centroid(ring: &[[f64; 3]]) -> [f64; 3] {
    if ring.is_empty() {
        return [0.0; 3];
    }
    let mut c = [0.0f64; 3];
    for v in ring {
        c[0] += v[0];
        c[1] += v[1];
        c[2] += v[2];
    }
    let k = 1.0 / ring.len() as f64;
    [c[0] * k, c[1] * k, c[2] * k]
}

fn loop_centroid(loop3: &ProfileLoop) -> [f64; 3] {
    let n = loop3.verts.len();
    let mut c = [0.0f64; 3];
    for v in &loop3.verts {
        c[0] += v[0];
        c[1] += v[1];
        c[2] += v[2];
    }
    let k = 1.0 / n as f64;
    [c[0] * k, c[1] * k, c[2] * k]
}

/// Applies the rotation used for x-axis cylinders: `(x, y, z) -> (z, y, -x)`
/// (the sign is immaterial for a symmetric cylinder).
fn rotate_mesh_y90(tri: Triangle) -> Triangle {
    let mut out = [0.0f64; 9];
    for vertex in 0..3 {
        let x = tri[vertex * 3];
        let y = tri[vertex * 3 + 1];
        let z = tri[vertex * 3 + 2];
        out[vertex * 3] = z;
        out[vertex * 3 + 1] = y;
        out[vertex * 3 + 2] = -x;
    }
    out
}

/// Applies the rotation used for y-axis cylinders: `(x, y, z) -> (x, z, -y)`.
fn rotate_mesh_x_neg90(tri: Triangle) -> Triangle {
    let mut out = [0.0f64; 9];
    for vertex in 0..3 {
        let x = tri[vertex * 3];
        let y = tri[vertex * 3 + 1];
        let z = tri[vertex * 3 + 2];
        out[vertex * 3] = x;
        out[vertex * 3 + 1] = z;
        out[vertex * 3 + 2] = -y;
    }
    out
}

/// A unit box centered on the origin: six faces, two triangles each.
fn box_mesh(length: f64, width: f64, height: f64) -> Vec<Triangle> {
    let (hx, hy, hz) = (length / 2.0, width / 2.0, height / 2.0);
    let c = [
        [-hx, -hy, -hz],
        [hx, -hy, -hz],
        [hx, hy, -hz],
        [-hx, hy, -hz],
        [-hx, -hy, hz],
        [hx, -hy, hz],
        [hx, hy, hz],
        [-hx, hy, hz],
    ];
    let mut out = Vec::new();
    // +z, -z, +x, -x, +y, -y faces (each two triangles)
    push_quad(&mut out, c[4], c[5], c[6], c[7]);
    push_quad(&mut out, c[0], c[3], c[2], c[1]);
    push_quad(&mut out, c[1], c[5], c[6], c[2]);
    push_quad(&mut out, c[0], c[4], c[7], c[3]);
    push_quad(&mut out, c[3], c[7], c[6], c[2]);
    push_quad(&mut out, c[0], c[1], c[5], c[4]);
    out
}

/// A z-axis cylinder mesh (radius `r`, height `h`, centered on the origin).
fn cylinder_z_mesh(
    radius: f64,
    height: f64,
    deflection: Option<f64>,
) -> Result<Vec<Triangle>, Refusal> {
    if radius <= 0.0 || height <= 0.0 || !radius.is_finite() || !height.is_finite() {
        return Err(Refusal::Empty);
    }
    let segments = sweep_segments(radius, deflection);
    let ring = ring_points(radius, segments);
    let z_top = height / 2.0;
    let z_bottom = -height / 2.0;
    let mut out = Vec::new();
    for segment in 0..segments {
        let next = segment + 1;
        let (x0, y0) = ring_point(&ring, segment);
        let (x1, y1) = ring_point(&ring, next);
        push_quad(
            &mut out,
            [x0, y0, z_bottom],
            [x1, y1, z_bottom],
            [x1, y1, z_top],
            [x0, y0, z_top],
        );
    }
    for z in [z_top, z_bottom] {
        for segment in 0..segments {
            let next = segment + 1;
            let (x0, y0) = ring_point(&ring, segment);
            let (x1, y1) = ring_point(&ring, next);
            push_tri(&mut out, [0.0, 0.0, z], [x0, y0, z], [x1, y1, z]);
        }
    }
    Ok(out)
}

/// A z-axis frustum mesh (bottom radius `r0` at `z = -h/2`, top radius `r1` at
/// `z = +h/2`). A zero radius degenerates its cap to the axis point.
fn cone_z_mesh(
    bottom_radius: f64,
    top_radius: f64,
    height: f64,
    deflection: Option<f64>,
) -> Result<Vec<Triangle>, Refusal> {
    if !bottom_radius.is_finite()
        || !top_radius.is_finite()
        || !height.is_finite()
        || bottom_radius < 0.0
        || top_radius < 0.0
        || height <= 0.0
        || bottom_radius == 0.0 && top_radius == 0.0
    {
        return Err(Refusal::Empty);
    }
    let segments = sweep_segments(bottom_radius.max(top_radius), deflection);
    let bottom = ring_points(bottom_radius, segments);
    let top = ring_points(top_radius, segments);
    let z_bottom = -height / 2.0;
    let z_top = height / 2.0;
    let mut out = Vec::new();
    for segment in 0..segments {
        let next = segment + 1;
        let (bx0, by0) = ring_point(&bottom, segment);
        let (bx1, by1) = ring_point(&bottom, next);
        let (tx0, ty0) = ring_point(&top, segment);
        let (tx1, ty1) = ring_point(&top, next);
        push_quad(
            &mut out,
            [bx0, by0, z_bottom],
            [bx1, by1, z_bottom],
            [tx1, ty1, z_top],
            [tx0, ty0, z_top],
        );
    }
    for segment in 0..segments {
        let next = segment + 1;
        let (bx0, by0) = ring_point(&bottom, segment);
        let (bx1, by1) = ring_point(&bottom, next);
        if bottom_radius > 0.0 {
            push_tri(
                &mut out,
                [0.0, 0.0, z_bottom],
                [bx0, by0, z_bottom],
                [bx1, by1, z_bottom],
            );
        }
        let (tx0, ty0) = ring_point(&top, segment);
        let (tx1, ty1) = ring_point(&top, next);
        if top_radius > 0.0 {
            push_tri(
                &mut out,
                [0.0, 0.0, z_top],
                [tx1, ty1, z_top],
                [tx0, ty0, z_top],
            );
        }
    }
    Ok(out)
}

fn ring_point(ring: &[(f64, f64)], index: usize) -> (f64, f64) {
    if index == ring.len() {
        ring.first().copied().unwrap_or((0.0, 0.0))
    } else {
        ring.get(index).copied().unwrap_or((0.0, 0.0))
    }
}

fn ring_points(radius: f64, count: usize) -> Vec<(f64, f64)> {
    (0..count)
        .map(|segment| {
            let angle = TAU * segment as f64 / count as f64;
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect()
}

/// A UV sphere (meridian `MESH_SEGMENTS`, `MESH_SEGMENTS/2` latitude bands,
/// poles included as degenerate rings so the fanning is uniform).
fn sphere_mesh(radius: f64, deflection: Option<f64>) -> Result<Vec<Triangle>, Refusal> {
    if radius <= 0.0 || !radius.is_finite() {
        return Err(Refusal::Empty);
    }
    let segments = sweep_segments(radius, deflection);
    let bands = segments / 2;
    // ring `i` sits at latitude pi*i/bands; rings 0 and `bands` are the poles.
    let rings: Vec<Vec<(f64, f64, f64)>> = (0..=bands)
        .map(|i| {
            let theta = std::f64::consts::PI * i as f64 / bands as f64;
            let z = radius * theta.cos();
            let r = radius * theta.sin();
            (0..segments)
                .map(|segment| {
                    let angle = TAU * segment as f64 / segments as f64;
                    (r * angle.cos(), r * angle.sin(), z)
                })
                .collect()
        })
        .collect();
    let mut out = Vec::new();
    for band in 0..bands {
        let lower = ring3(&rings, band);
        let upper = ring3(&rings, band + 1);
        for segment in 0..segments {
            let next = segment + 1;
            let a = ring3_at(lower, segment);
            let b = ring3_at(lower, next);
            let c = ring3_at(upper, next);
            let d = ring3_at(upper, segment);
            push_quad(&mut out, a, b, c, d);
        }
    }
    Ok(out)
}

fn ring3(rings: &[Vec<(f64, f64, f64)>], index: usize) -> &[(f64, f64, f64)] {
    rings.get(index).map(|ring| ring.as_slice()).unwrap_or(&[])
}

fn ring3_at(ring: &[(f64, f64, f64)], index: usize) -> [f64; 3] {
    if index == ring.len() {
        ring.first()
            .map(|(x, y, z)| [*x, *y, *z])
            .unwrap_or([0.0, 0.0, 0.0])
    } else {
        ring.get(index)
            .map(|(x, y, z)| [*x, *y, *z])
            .unwrap_or([0.0, 0.0, 0.0])
    }
}

/// A torus about the z axis centered on the origin.
fn torus_mesh(major: f64, minor: f64, deflection: Option<f64>) -> Result<Vec<Triangle>, Refusal> {
    if major <= 0.0 || minor <= 0.0 || !major.is_finite() || !minor.is_finite() {
        return Err(Refusal::Empty);
    }
    let ring_segments = sweep_segments(major + minor, deflection);
    let tube_segments = sweep_segments(minor, deflection);
    let mut out = Vec::new();
    for ring_segment in 0..ring_segments {
        let ring_a = TAU * ring_segment as f64 / ring_segments as f64;
        let ring_b = TAU * (ring_segment + 1) as f64 / ring_segments as f64;
        for tube_segment in 0..tube_segments {
            let tube_a = TAU * tube_segment as f64 / tube_segments as f64;
            let tube_b = TAU * (tube_segment + 1) as f64 / tube_segments as f64;
            let p00 = torus_point(major, minor, ring_a, tube_a);
            let p10 = torus_point(major, minor, ring_b, tube_a);
            let p11 = torus_point(major, minor, ring_b, tube_b);
            let p01 = torus_point(major, minor, ring_a, tube_b);
            push_quad(&mut out, p00, p10, p11, p01);
        }
    }
    Ok(out)
}

fn torus_point(major: f64, minor: f64, ring_angle: f64, tube_angle: f64) -> [f64; 3] {
    let ring_radius = major + minor * tube_angle.cos();
    [
        ring_radius * ring_angle.cos(),
        ring_radius * ring_angle.sin(),
        minor * tube_angle.sin(),
    ]
}

/// The number of linear subdivisions per reconstructed spline span in the
/// lathe mesh (fixed, deterministic).
const SPLINE_MESH_STEPS: usize = 4;

/// A lathe mesh: sample the profile boundary (line edges exactly, spline edges
/// at the fixed subdivision of each reconstructed span) and sweep each
/// consecutive sample segment over the angular segments. A full revolution is
/// the closed band surface (a closed profile's swept boundary covers the whole
/// surface, so no caps are needed); a partial arc additionally closes the two
/// planar cut faces at the sector endpoints (DOOR-PARTIAL-ARC-FLIP). For an
/// all-line profile the ring is exactly the vertex loop, so the
/// full-revolution mesh is identical to the landed line-profile mesh.
fn lathe_mesh(
    profile: &[LatheEdge],
    arc_deg: f64,
    start_deg: f64,
    deflection: Option<f64>,
) -> Result<Vec<Triangle>, Refusal> {
    let arc = validate_lathe_arc(arc_deg, start_deg)?;
    let ring = profile_ring(profile)?;
    // The sweep radius is the profile's largest excursion from the axis: the
    // chord sagitta of the angular segments is bounded by the deflection at
    // that radius.
    let sweep_radius = ring.iter().map(|p| p[0].hypot(p[1])).fold(0.0f64, f64::max);
    let segments = sweep_segments(sweep_radius, deflection);
    if arc == 360.0 {
        return sweep_ring_mesh(&ring, segments);
    }
    let theta0 = start_deg.rem_euclid(360.0).to_radians();
    sweep_ring_mesh_arc(&ring, theta0, arc.to_radians(), segments)
}

/// Appends `p` to the ring unless it equals the current last ring point.
fn push_ring_point(ring: &mut Vec<[f64; 2]>, p: [f64; 2]) {
    let duplicate = ring.last().is_some_and(|last| *last == p);
    if !duplicate {
        ring.push(p);
    }
}

/// The ordered ring of boundary samples of the profile, one point per sample
/// (no duplicate closing point).
fn profile_ring(profile: &[LatheEdge]) -> Result<Vec<[f64; 2]>, Refusal> {
    check_profile_edges(profile)?;
    let mut ring: Vec<[f64; 2]> = Vec::new();
    for edge in profile {
        match edge {
            LatheEdge::Line { a, b } => {
                push_ring_point(&mut ring, *a);
                push_ring_point(&mut ring, *b);
            }
            LatheEdge::Spline {
                points, tangents, ..
            } => {
                for sample in spline_ring_samples(points, tangents.as_ref())? {
                    push_ring_point(&mut ring, sample);
                }
            }
            LatheEdge::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                for sample in lathe_arc_samples(*center, *radius, *start_angle, *end_angle) {
                    push_ring_point(&mut ring, sample);
                }
            }
        }
    }
    // Drop the trailing duplicate of the ring start, if any.
    if ring.len() > 1 {
        let first = ring[0];
        if let Some(last) = ring.last() {
            if *last == first {
                ring.pop();
            }
        }
    }
    Ok(ring)
}

/// The sampled polyline of one spline profile edge: its exact samples at the
/// reconstructed span joints plus the fixed interior subdivision of each span.
fn spline_ring_samples(
    points: &[[f64; 2]],
    tangents: Option<&[[f64; 2]; 2]>,
) -> Result<Vec<[f64; 2]>, Refusal> {
    let spans = super::spline_math::spline_spans_t(points, tangents)?;
    let mut out = Vec::new();
    out.push(points[0]);
    for (i, span) in spans.iter().enumerate() {
        for s in 1..SPLINE_MESH_STEPS {
            let u = s as f64 / SPLINE_MESH_STEPS as f64;
            out.push(eval_span(span, u));
        }
        if i + 1 < points.len() {
            out.push(points[i + 1]);
        }
    }
    Ok(out)
}

/// Evaluates a reconstructed span at `u in [0, 1]`.
pub(super) fn eval_span(span: &SpanPoly, u: f64) -> [f64; 2] {
    [
        span.r[0] + u * (span.r[1] + u * (span.r[2] + u * span.r[3])),
        span.z[0] + u * (span.z[1] + u * (span.z[2] + u * span.z[3])),
    ]
}

/// Sweeps the boundary ring over the angular segments.
fn sweep_ring_mesh(ring: &[[f64; 2]], segments: usize) -> Result<Vec<Triangle>, Refusal> {
    if ring.len() < 3 {
        return Err(Refusal::Empty);
    }
    for point in ring {
        if point[0] < 0.0 || !point[0].is_finite() || !point[1].is_finite() {
            return Err(Refusal::Empty);
        }
    }
    emit_tubesweep_diag(segments, None, ring.len());
    let mut out = Vec::new();
    for ring_index in 0..ring.len() {
        let next = (ring_index + 1) % ring.len();
        let x0 = ring[ring_index][0];
        let z0 = ring[ring_index][1];
        let x1 = ring[next][0];
        let z1 = ring[next][1];
        for segment in 0..segments {
            let angle_a = TAU * segment as f64 / segments as f64;
            let angle_b = TAU * (segment + 1) as f64 / segments as f64;
            let a = [x0 * angle_a.cos(), x0 * angle_a.sin(), z0];
            let b = [x0 * angle_b.cos(), x0 * angle_b.sin(), z0];
            let c = [x1 * angle_b.cos(), x1 * angle_b.sin(), z1];
            let d = [x1 * angle_a.cos(), x1 * angle_a.sin(), z1];
            push_quad(&mut out, a, b, c, d);
        }
    }
    Ok(out)
}

/// The number of angular segments a partial-arc sweep is subdivided into: the
/// full-revolution angular resolution, so a wedge's bands have the same arc
/// length as the full mesh's bands (deterministic, at least one segment).
fn arc_segments(arc: f64, segments_full: usize) -> usize {
    let per_segment = TAU / segments_full as f64;
    let segments = (arc / per_segment).ceil() as usize;
    segments.max(1)
}

/// Sweeps the boundary ring over a partial angular sector `[theta0, theta0 +
/// arc]` and closes the two planar caps at the sector endpoints. The side
/// surface is the same conical quad strip as the full sweep, restricted to the
/// sector; the caps are centroid fans of the sampled ring, so the mesh is
/// closed against the side surface.
fn sweep_ring_mesh_arc(
    ring: &[[f64; 2]],
    theta0: f64,
    arc: f64,
    segments_full: usize,
) -> Result<Vec<Triangle>, Refusal> {
    if ring.len() < 3 {
        return Err(Refusal::Empty);
    }
    for point in ring {
        if point[0] < 0.0 || !point[0].is_finite() || !point[1].is_finite() {
            return Err(Refusal::Empty);
        }
    }
    let segments = arc_segments(arc, segments_full);
    emit_tubesweep_diag(segments, None, ring.len());
    let mut out = Vec::new();
    let closed = ring.iter().chain(ring.iter().take(1));
    let mut previous: Option<[f64; 2]> = None;
    for point in closed {
        if let Some(prev) = previous {
            let x0 = prev[0];
            let z0 = prev[1];
            let x1 = point[0];
            let z1 = point[1];
            for segment in 0..segments {
                let angle_a = theta0 + arc * segment as f64 / segments as f64;
                let angle_b = theta0 + arc * (segment + 1) as f64 / segments as f64;
                let a = [x0 * angle_a.cos(), x0 * angle_a.sin(), z0];
                let b = [x0 * angle_b.cos(), x0 * angle_b.sin(), z0];
                let c = [x1 * angle_b.cos(), x1 * angle_b.sin(), z1];
                let d = [x1 * angle_a.cos(), x1 * angle_a.sin(), z1];
                push_quad(&mut out, a, b, c, d);
            }
        }
        previous = Some(*point);
    }
    append_lathe_cap(&mut out, ring, theta0);
    append_lathe_cap(&mut out, ring, theta0 + arc);
    Ok(out)
}

/// Appends the planar cap of the profile region at the given sweep angle as a
/// centroid fan over the sampled boundary ring. Every cap point lies in the
/// plane at `theta`, so the fan is the region's planar triangulation.
fn append_lathe_cap(out: &mut Vec<Triangle>, ring: &[[f64; 2]], theta: f64) {
    let count = ring.len();
    if count < 3 {
        return;
    }
    let mut center_r = 0.0;
    let mut center_z = 0.0;
    for point in ring {
        center_r += point[0];
        center_z += point[1];
    }
    let scale = 1.0 / count as f64;
    let center_r = center_r * scale;
    let center_z = center_z * scale;
    let (sin, cos) = theta.sin_cos();
    let center = [center_r * cos, center_r * sin, center_z];
    let closed = ring.iter().chain(ring.iter().take(1));
    let mut previous: Option<[f64; 2]> = None;
    for point in closed {
        if let Some(p) = previous {
            let q = *point;
            let a = [p[0] * cos, p[0] * sin, p[1]];
            let b = [q[0] * cos, q[0] * sin, q[1]];
            push_tri(out, center, a, b);
        }
        previous = Some(*point);
    }
}

/// Appends one triangle.
pub(crate) fn push_tri(out: &mut Vec<Triangle>, a: [f64; 3], b: [f64; 3], c: [f64; 3]) {
    out.push([a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]);
}

/// Appends a quad as two triangles.
pub(crate) fn push_quad(
    out: &mut Vec<Triangle>,
    a: [f64; 3],
    b: [f64; 3],
    c: [f64; 3],
    d: [f64; 3],
) {
    push_tri(out, a, b, c);
    push_tri(out, a, c, d);
}

// ---------------------------------------------------------------------------
// STL writer
// ---------------------------------------------------------------------------

/// Writes the tree's triangle soup as a binary STL file at `path`, returning
/// the triangle count. Binary STL: 80-byte header, u32 triangle count, then
/// per triangle a normal (zeroed), three vertices as f32 and a u16 attribute.
/// `deflection` of `None` keeps the landed fixed-resolution deterministic
/// mesh (the recorded fingerprint rule) bit-for-bit.
pub fn write_tree_stl(
    root: &TreeNode,
    path: &str,
    deflection: Option<f64>,
) -> Result<u64, Refusal> {
    let mesh_started = std::time::Instant::now();
    let triangles = tree_mesh(root, deflection)?;
    add_phase(&PHASE_MESH_NS, mesh_started);
    if triangles.is_empty() {
        return Err(Refusal::Empty);
    }
    let count = u64::try_from(triangles.len()).map_err(|_| Refusal::Empty)?;
    let triangle_count = u32::try_from(triangles.len()).map_err(|_| Refusal::Empty)?;
    let write_started = std::time::Instant::now();
    let mut bytes: Vec<u8> = Vec::new();
    bytes.extend_from_slice(&[0u8; 80]);
    bytes.extend_from_slice(&triangle_count.to_le_bytes());
    for tri in &triangles {
        bytes.extend_from_slice(&[0u8; 12]); // normal (0,0,0) as three f32
        for coordinate in tri {
            bytes.extend_from_slice(&(*coordinate as f32).to_le_bytes());
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
    }
    std::fs::write(path, bytes).map_err(|_| Refusal::Empty)?;
    add_phase(&PHASE_STL_WRITE_NS, write_started);
    Ok(count)
}

// ---------------------------------------------------------------------------
// GLB emission (the render artifact: indexed meshes + per-part script colors)
// ---------------------------------------------------------------------------

/// One per-part entry collected from the tree: the part's recorded label and
/// color (client metadata, carried verbatim), its shared LOCAL triangle soup
/// (the same allocation for identical parts), the exact cache key, and the
/// per-node local transform that places the local mesh in world space.
struct LeafMesh {
    label: Option<String>,
    color: Option<String>,
    local: std::rc::Rc<Vec<Triangle>>,
    spec_key: Vec<u8>,
    deflection: Option<u64>,
    matrix: [f32; 16],
}

/// Collects every placed part's local mesh, label, color and node transform,
/// mirroring [`append_node_mesh`]'s placement composition (`translate(t) Ã¢Ë†Ëœ
/// mirror Ã¢Ë†Ëœ R`) but keeping one entry per part (the GLB node granularity) and
/// sharing the tessellation across identical solids.
fn collect_node_payloads(
    node: &TreeNode,
    deflection: Option<f64>,
    cache: &mut MeshCache,
    out: &mut Vec<LeafMesh>,
) -> Result<(), Refusal> {
    match node {
        TreeNode::Part { part } => {
            let spec_key = solid_spec_key(&part.solid)?;
            let local = cached_solid_mesh(cache, &part.solid, deflection)?;
            out.push(LeafMesh {
                label: part.label.clone(),
                color: part.color.clone(),
                local,
                spec_key,
                deflection: deflection.map(f64::to_bits),
                matrix: part_node_matrix(part),
            });
            Ok(())
        }
        TreeNode::Boolean { boolean, placement } => {
            dispatch_boolean(boolean)?;
            // BO-070 L-emit-realization: a realized boolean row contributes its
            // RESULT soup as one identity-placed payload, whether the result was
            // recorded by the wired pipeline or realized here. The base-operand
            // collection fallback is DELETED. BO-063 placement (merge
            // resolution): the node's placement transforms the realized soup;
            // the recorded result stays pre-placement.
            #[cfg(not(test))]
            {
                let geometry = match realized_result_of(node) {
                    Some(geometry) => geometry,
                    None => {
                        let geometry = realize_boolean_node(boolean, deflection)?;
                        record_realized_result(node, geometry.clone());
                        geometry
                    }
                };
                let local = match placement {
                    Some(placement) => placement.place_triangles(&geometry.triangles),
                    None => geometry.triangles,
                };
                out.push(LeafMesh {
                    label: None,
                    color: None,
                    local: std::rc::Rc::new(local),
                    spec_key: Vec::new(),
                    deflection: deflection.map(f64::to_bits),
                    matrix: [
                        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
                        1.0,
                    ],
                });
                record_boolean_realization();
                Ok(())
            }
            #[cfg(test)]
            {
                let _ = (boolean, &cache);
                Err(boolean_mesh_refusal())
            }
        }
        TreeNode::Fillet { fillet } => {
            #[cfg(not(test))]
            {
                let _ = cache;
                out.push(LeafMesh {
                    label: None,
                    color: None,
                    local: std::rc::Rc::new(realize_fillet_node(fillet, deflection)?),
                    spec_key: Vec::new(),
                    deflection: deflection.map(f64::to_bits),
                    matrix: [
                        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
                        1.0,
                    ],
                });
                Ok(())
            }
            #[cfg(test)]
            {
                let _ = (fillet, deflection, cache);
                Err(fillet_mesh_refusal())
            }
        }
        TreeNode::BlendRewrite { .. } | TreeNode::ShellRewrite { .. } => Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "blend/shell rewrite mesh is emitted through bd_realize_glb"
        )),
        TreeNode::Group { group, .. } => {
            for child in group {
                collect_node_payloads(child, deflection, cache, out)?;
            }
            Ok(())
        }
        TreeNode::SkipMarker { .. } => Err(skip_marker_refusal()),
    }
}

/// The per-node local transform of one placed part, as the column-major 4x4
/// matrix glTF stores. The composition is `world = M R local + t`, exactly the
/// placement [`place_part_triangles`] bakes into world-space vertices:
/// `translate(t) Ã¢Ë†Ëœ mirror Ã¢Ë†Ëœ R`. Keeping it on the node is what lets identical
/// parts share one accessor while each instance keeps its own placement.
fn part_node_matrix(part: &PartSpec) -> [f32; 16] {
    let (r00, r10, r20, r01, r11, r21, r02, r12, r22) = match part.rotation {
        Some(frame) => {
            let [r00, r10, r20] = frame.x_dir;
            let [r01, r11, r21] = frame.y_dir;
            let [r02, r12, r22] = frame.z_dir;
            (r00, r10, r20, r01, r11, r21, r02, r12, r22)
        }
        None => {
            let angle = part.rz.to_radians();
            let (sin, cos) = angle.sin_cos();
            (cos, sin, 0.0, -sin, cos, 0.0, 0.0, 0.0, 1.0)
        }
    };
    let (mx, my, mz) = match part.mirror.as_deref() {
        Some("x") => (-1.0, 1.0, 1.0),
        Some("z") => (1.0, 1.0, -1.0),
        Some(_) => (1.0, -1.0, 1.0),
        None => (1.0, 1.0, 1.0),
    };
    // The recorded local scale multiplies column j by s_j (A = M R S).
    let [sx, sy, sz] = part.scale.unwrap_or([1.0, 1.0, 1.0]);
    let (r00, r10, r20) = (r00 * sx, r10 * sx, r20 * sx);
    let (r01, r11, r21) = (r01 * sy, r11 * sy, r21 * sy);
    let (r02, r12, r22) = (r02 * sz, r12 * sz, r22 * sz);
    // A = M R (M diagonal, so row i scales by m_i); column-major storage with
    // the recorded origin as the translation column.
    [
        (mx * r00) as f32,
        (my * r10) as f32,
        (mz * r20) as f32,
        0.0,
        (mx * r01) as f32,
        (my * r11) as f32,
        (mz * r21) as f32,
        0.0,
        (mx * r02) as f32,
        (my * r12) as f32,
        (mz * r22) as f32,
        0.0,
        part.x as f32,
        part.y as f32,
        part.z as f32,
        1.0,
    ]
}

/// Converts a triangle soup into an indexed mesh: bitwise-identical vertices
/// share one position record (the glTF indexed form the viewers stream).
fn triangles_to_glb_mesh(triangles: &[Triangle]) -> GlbMesh {
    let mut index_map = std::collections::HashMap::<[u32; 3], u32>::new();
    let mut positions = Vec::with_capacity(triangles.len() * 3);
    let mut indices = Vec::with_capacity(triangles.len() * 3);
    for tri in triangles {
        for vertex in 0..3 {
            let key = [
                tri[vertex * 3] as f32,
                tri[vertex * 3 + 1] as f32,
                tri[vertex * 3 + 2] as f32,
            ];
            let bits = [key[0].to_bits(), key[1].to_bits(), key[2].to_bits()];
            let next = (positions.len() / 3) as u32;
            let index = *index_map.entry(bits).or_insert_with(|| {
                positions.extend_from_slice(&key);
                next
            });
            indices.push(index);
        }
    }
    GlbMesh { positions, indices }
}

/// Parses the client color record (the door's `_color_record` textual form:
/// an sRGB hex string, or the JSON of an RGB(A) tuple in 0-1 or 0-255 scale).
/// Unrecognized records fall back to the neutral steel gray.
fn parse_client_color(recorded: &str) -> SrgbColor {
    let channel = |v: f64| -> f32 {
        let scaled = if v > 1.0 { v / 255.0 } else { v };
        scaled.clamp(0.0, 1.0) as f32
    };
    let text = recorded.trim();
    if let Some(hex) = text.strip_prefix('#') {
        if hex.len() == 6 || hex.len() == 8 {
            if let Ok(value) = u32::from_str_radix(hex, 16) {
                let (r, g, b, a) = match hex.len() {
                    6 => ((value >> 16) & 0xff, (value >> 8) & 0xff, value & 0xff, 255),
                    _ => (
                        (value >> 24) & 0xff,
                        (value >> 16) & 0xff,
                        (value >> 8) & 0xff,
                        value & 0xff,
                    ),
                };
                return SrgbColor::new(
                    r as f32 / 255.0,
                    g as f32 / 255.0,
                    b as f32 / 255.0,
                    a as f32 / 255.0,
                );
            }
        }
        return SrgbColor::new(0.62, 0.65, 0.70, 1.0);
    }
    if let Ok(values) = serde_json::from_str::<Vec<f64>>(text) {
        if values.len() >= 3 {
            return SrgbColor::new(
                channel(values[0]),
                channel(values[1]),
                channel(values[2]),
                values.get(3).map(|a| channel(*a)).unwrap_or(1.0),
            );
        }
    }
    SrgbColor::new(0.62, 0.65, 0.70, 1.0)
}

/// Writes the tree as a colored indexed GLB at `path`, one node per placed
/// part, returning `(parts, triangles)`. The certification artifact stays the
/// STL path; this is the render artifact (colors from the recorded client
/// metadata, indexed geometry at the requested deflection). Identical
/// `(spec, deflection, color)` parts share one accessor/buffer and one mesh;
/// each node keeps its own label, color and local transform.
pub(crate) fn write_tree_glb(
    root: &TreeNode,
    path: &str,
    deflection: Option<f64>,
) -> Result<(u64, u64), Refusal> {
    let mut cache = MeshCache::default();
    let mut leaves = Vec::new();
    collect_node_payloads(root, deflection, &mut cache, &mut leaves)?;
    if leaves.is_empty() {
        return Err(Refusal::Empty);
    }
    let (parts, triangles, bytes) = emit_shared_glb(&leaves)?;
    std::fs::write(path, bytes).map_err(|_| Refusal::Empty)?;
    Ok((parts, triangles))
}

/// The neutral steel-gray fallback for a part with no recorded color.
fn default_part_color() -> SrgbColor {
    SrgbColor::new(0.62, 0.65, 0.70, 1.0)
}

/// The GLB container header magic (`"glTF"`), format version and chunk types
/// (the glTF 2.0 binary layout the sibling `glb_emit` writer emits).
const GLB_MAGIC: u32 = 0x4654_6c67;
const GLB_VERSION: u32 = 2;
const CHUNK_JSON: u32 = 0x4e4f_534a;
const CHUNK_BIN: u32 = 0x004e_4942;
const COMPONENT_TYPE_FLOAT: u16 = 5126;
const COMPONENT_TYPE_UNSIGNED_INT: u16 = 5125;
const TARGET_ARRAY_BUFFER: u16 = 34962;
const TARGET_ELEMENT_ARRAY_BUFFER: u16 = 34963;
const GLB_MODE_TRIANGLES: u16 = 4;
const GLB_METALLIC: f64 = 1.0;
const GLB_ROUGHNESS: f64 = 0.5;
const GLB_SRGB_CUTOFF: f64 = 0.04045;

/// The GLB dedup key of one shared mesh: canonical spec bytes, deflection bits
/// and the parsed color's channel bits.
type GlbMeshKey = (Vec<u8>, Option<u64>, [u32; 4]);

/// Assembles the shared-accessor GLB: one POSITION+index accessor pair per
/// unique `(spec, deflection, color)`, one mesh per unique triple, one node
/// per non-empty part carrying its own transform. Nodes are built in fixed
/// tree order and the dedup maps are lookups only, so no hash ordering can
/// reach the bytes.
fn emit_shared_glb(leaves: &[LeafMesh]) -> Result<(u64, u64, Vec<u8>), Refusal> {
    let mut binary: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<serde_json::Value> = Vec::new();
    let mut accessors: Vec<serde_json::Value> = Vec::new();
    let mut meshes: Vec<serde_json::Value> = Vec::new();
    let mut materials: Vec<serde_json::Value> = Vec::new();
    let mut node_values: Vec<serde_json::Value> = Vec::new();
    let mut mesh_cache: std::collections::HashMap<GlbMeshKey, u32> =
        std::collections::HashMap::new();
    let mut material_cache: std::collections::HashMap<[u32; 4], u32> =
        std::collections::HashMap::new();
    let mut total_triangles = 0_u64;

    for (index, leaf) in leaves.iter().enumerate() {
        if leaf.local.is_empty() {
            continue;
        }
        let color = leaf
            .color
            .as_deref()
            .map(parse_client_color)
            .unwrap_or_else(default_part_color);
        let color_bits = [
            color.r.to_bits(),
            color.g.to_bits(),
            color.b.to_bits(),
            color.a.to_bits(),
        ];
        let material_index = match material_cache.get(&color_bits) {
            Some(index) => *index,
            None => {
                let index = glb_len_u32_checked(materials.len())?;
                materials.push(glb_material(color));
                material_cache.insert(color_bits, index);
                index
            }
        };
        let mesh_key = (leaf.spec_key.clone(), leaf.deflection, color_bits);
        let mesh_index = match mesh_cache.get(&mesh_key) {
            Some(index) => *index,
            None => {
                let mesh = triangles_to_glb_mesh(leaf.local.as_slice());
                let (position_accessor, index_accessor) =
                    append_glb_geometry(&mut binary, &mut buffer_views, &mut accessors, &mesh)?;
                let index = glb_len_u32_checked(meshes.len())?;
                meshes.push(serde_json::json!({
                    "primitives": [{
                        "attributes": { "POSITION": position_accessor },
                        "indices": index_accessor,
                        "material": material_index,
                        "mode": GLB_MODE_TRIANGLES,
                    }]
                }));
                mesh_cache.insert(mesh_key, index);
                index
            }
        };
        total_triangles += leaf.local.len() as u64;
        let name = leaf
            .label
            .clone()
            .unwrap_or_else(|| format!("part_{index:04}"));
        node_values.push(serde_json::json!({
            "name": name,
            "matrix": leaf.matrix.iter().map(|c| f64::from(*c)).collect::<Vec<f64>>(),
            "mesh": mesh_index,
        }));
    }

    if node_values.is_empty() {
        return Err(Refusal::Empty);
    }
    let node_count = glb_len_u32_checked(node_values.len())?;
    pad_glb_to_multiple(&mut binary, 0);
    let bin_length = glb_len_u32(&binary)?;
    let roots: Vec<u32> = (0..node_count).collect();
    let document = serde_json::json!({
        "asset": {
            "version": "2.0",
            "generator": "truck123d bridge GLB emission (BD-EMIT-MESH-CACHE)",
        },
        "scene": 0,
        "scenes": [{ "nodes": roots }],
        "nodes": node_values,
        "meshes": meshes,
        "materials": materials,
        "bufferViews": buffer_views,
        "accessors": accessors,
        "buffers": [{ "byteLength": bin_length }],
    });
    let bytes = assemble_glb_bytes(&document, &binary)?;
    Ok((u64::from(node_count), total_triangles, bytes))
}

/// One GLB material for a client color: the RGB channels linearized, alpha
/// passed through, with the fixed metallic/roughness defaults.
fn glb_material(color: SrgbColor) -> serde_json::Value {
    serde_json::json!({
        "pbrMetallicRoughness": {
            "baseColorFactor": [
                glb_srgb_to_linear(f64::from(color.r)),
                glb_srgb_to_linear(f64::from(color.g)),
                glb_srgb_to_linear(f64::from(color.b)),
                f64::from(color.a),
            ],
            "metallicFactor": GLB_METALLIC,
            "roughnessFactor": GLB_ROUGHNESS,
        }
    })
}

/// The standard sRGB -> linear transfer (glTF base colors are linear).
fn glb_srgb_to_linear(channel: f64) -> f64 {
    if channel <= GLB_SRGB_CUTOFF {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// Appends one mesh's positions and indices to the binary buffer and pushes
/// its bufferViews/accessors, returning the `(POSITION, indices)` accessor
/// indices.
fn append_glb_geometry(
    binary: &mut Vec<u8>,
    buffer_views: &mut Vec<serde_json::Value>,
    accessors: &mut Vec<serde_json::Value>,
    mesh: &GlbMesh,
) -> Result<(u32, u32), Refusal> {
    let ((min_x, min_y, min_z), (max_x, max_y, max_z)) =
        glb_component_bounds(&mesh.positions).ok_or(Refusal::Empty)?;
    let vertex_count = glb_len_u32_checked(mesh.positions.len() / 3)?;
    let index_count = glb_len_u32_checked(mesh.indices.len())?;

    let position_offset = glb_len_u32(binary)?;
    for component in &mesh.positions {
        binary.extend_from_slice(&component.to_le_bytes());
    }
    let position_bytes = glb_len_u32_checked(mesh.positions.len() * 4)?;

    let index_offset = glb_len_u32(binary)?;
    for &vertex in &mesh.indices {
        binary.extend_from_slice(&vertex.to_le_bytes());
    }
    let index_bytes = glb_len_u32_checked(mesh.indices.len() * 4)?;

    let position_view = glb_len_u32_checked(buffer_views.len())?;
    buffer_views.push(serde_json::json!({
        "buffer": 0,
        "byteOffset": position_offset,
        "byteLength": position_bytes,
        "target": TARGET_ARRAY_BUFFER,
    }));
    let position_accessor = glb_len_u32_checked(accessors.len())?;
    accessors.push(serde_json::json!({
        "bufferView": position_view,
        "componentType": COMPONENT_TYPE_FLOAT,
        "count": vertex_count,
        "type": "VEC3",
        "min": [f64::from(min_x), f64::from(min_y), f64::from(min_z)],
        "max": [f64::from(max_x), f64::from(max_y), f64::from(max_z)],
    }));

    let index_view = glb_len_u32_checked(buffer_views.len())?;
    buffer_views.push(serde_json::json!({
        "buffer": 0,
        "byteOffset": index_offset,
        "byteLength": index_bytes,
        "target": TARGET_ELEMENT_ARRAY_BUFFER,
    }));
    let index_accessor = glb_len_u32_checked(accessors.len())?;
    accessors.push(serde_json::json!({
        "bufferView": index_view,
        "componentType": COMPONENT_TYPE_UNSIGNED_INT,
        "count": index_count,
        "type": "SCALAR",
    }));

    Ok((position_accessor, index_accessor))
}

/// The per-axis bounds of a position list: `(min, max)`, each an `xyz` triple.
type GlbAxisBounds = ((f32, f32, f32), (f32, f32, f32));

/// The per-axis bounds of a position list as `(min, max)` triples. `None` only
/// when the list is not a whole number of `xyz` triplets.
fn glb_component_bounds(positions: &[f32]) -> Option<GlbAxisBounds> {
    let mut values = positions.iter();
    let (Some(x), Some(y), Some(z)) = (values.next(), values.next(), values.next()) else {
        return None;
    };
    let mut min = (*x, *y, *z);
    let mut max = (*x, *y, *z);
    loop {
        match (values.next(), values.next(), values.next()) {
            (Some(x), Some(y), Some(z)) => {
                min.0 = min.0.min(*x);
                min.1 = min.1.min(*y);
                min.2 = min.2.min(*z);
                max.0 = max.0.max(*x);
                max.1 = max.1.max(*y);
                max.2 = max.2.max(*z);
            }
            (None, None, None) => break,
            _ => return None,
        }
    }
    Some((min, max))
}

/// Assembles the GLB container: 12-byte header, padded JSON chunk, padded BIN
/// chunk. `binary` is already 4-byte padded; the JSON chunk is padded with
/// spaces to the required 4-byte alignment.
fn assemble_glb_bytes(document: &serde_json::Value, binary: &[u8]) -> Result<Vec<u8>, Refusal> {
    let mut json_bytes = serde_json::to_vec(document).map_err(|_| Refusal::Empty)?;
    pad_glb_to_multiple(&mut json_bytes, b' ');

    let json_length = glb_len_u32(&json_bytes)?;
    let bin_length = glb_len_u32(binary)?;
    let payload_length = json_bytes
        .len()
        .checked_add(binary.len())
        .ok_or(Refusal::Empty)?;
    let total_length = glb_len_u32_checked(
        12usize
            .checked_add(8)
            .and_then(|header| header.checked_add(payload_length))
            .and_then(|header| header.checked_add(8))
            .ok_or(Refusal::Empty)?,
    )?;

    let mut glb = Vec::with_capacity(total_length as usize);
    glb.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    glb.extend_from_slice(&GLB_VERSION.to_le_bytes());
    glb.extend_from_slice(&total_length.to_le_bytes());
    glb.extend_from_slice(&json_length.to_le_bytes());
    glb.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&bin_length.to_le_bytes());
    glb.extend_from_slice(&CHUNK_BIN.to_le_bytes());
    glb.extend_from_slice(binary);
    Ok(glb)
}

/// Pads `bytes` up to a 4-byte multiple with `value` (the JSON chunk pads with
/// spaces, the BIN chunk with zeros).
fn pad_glb_to_multiple(bytes: &mut Vec<u8>, value: u8) {
    while !bytes.len().is_multiple_of(4) {
        bytes.push(value);
    }
}

/// The current length of a byte buffer as `u32` (GLB lengths are `u32`).
fn glb_len_u32(bytes: &[u8]) -> Result<u32, Refusal> {
    glb_len_u32_checked(bytes.len())
}

/// A `usize` length/index as `u32`, refusing when it exceeds the format width.
fn glb_len_u32_checked(value: usize) -> Result<u32, Refusal> {
    u32::try_from(value).map_err(|_| Refusal::Empty)
}
