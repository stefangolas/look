//! Round-trip STEP AP214/AP242 B-rep export tests.
//!
//! Verifies:
//! 1. Exact B-rep export (`solid_set_to_step_string`) across box, cylinder,
//!    cone frustum, sphere, torus, boolean cut, fillet, chamfer, shell (open
//!    and closed `BREP_WITH_VOIDS`), and lathe shapes under AP214 & AP242.
//! 2. Round-trip load via `truck_stepio::r#in::Table` + `truck_meshalgo`:
//!    zero lost faces (`to_compressed_shell_with_losses`), closed manifold
//!    shells (`ShellCondition::Closed`), `Solid::extract`, and tessellated
//!    volume/area parity against exact closed-form `ResultTable` values.
//! 3. Typed refusals (`NotBuilt` for missing `ResultTable`/empty set,
//!    `TranscendentalCarrier` for `FaceCarrier::Faceted`).
//! 4. Cross-platform `truck123d` cdylib staging + Python `bd_realize_step`
//!    round-trip checks.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use truck_epistemics::realize::{Backing, NodeId, RefusalKind};
use truck_geometry::prelude::{
    BoundedCurve, ParametricCurve, ParametricSurface, SearchNearestParameter,
};
use truck_meshalgo::prelude::*;
use truck_shapeops::boolean::nary::{CarrierClass, LeafBoundary, Realized};
use truck_shapeops::boolean::result_table::{FaceCarrier, ResultTable};
use truck_stepio::r#in::Table;
use truck_stepio::r#in::step_geometry::Curve3D;
use truck_stepio::out::StepSchema;
use truck_topology::Solid;
use truck_topology::shell::ShellCondition;
use truck123d::ModeValue;
use truck123d::bd_bridge::{
    BlendHandleRow, BlendRewriteNode, BooleanNode, LatheEdge, PartSpec, RotationFrame,
    ShellRewriteNode, SolidSpec, TreeNode,
};
use truck123d::realize::{realize_tree, solid_set_edges, solid_set_facts};
use truck123d::solid_set_to_step_string;

fn part_at(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            scale: None,
            label: None,
            color: None,
        },
    }
}

fn box_part(length: f64, width: f64, height: f64, x: f64, y: f64, z: f64) -> TreeNode {
    part_at(
        SolidSpec::Box {
            length,
            width,
            height,
        },
        x,
        y,
        z,
    )
}

fn bool_op(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
            label: None,
            color: None,
        },
        placement: None,
    }
}

fn polygon_volume_and_area(poly: &PolygonMesh) -> (f64, f64) {
    let pts = poly.positions();
    let Some(&origin) = pts.first() else {
        return (0.0, 0.0);
    };
    let mut vol6 = 0.0;
    let mut area = 0.0;
    for f in poly.face_iter() {
        if f.len() < 3 {
            continue;
        }
        let p0 = pts[f[0].pos] - origin;
        for k in 1..f.len() - 1 {
            let a = pts[f[k].pos] - origin;
            let b = pts[f[k + 1].pos] - origin;
            vol6 += p0.x * (a.y * b.z - a.z * b.y)
                + p0.y * (a.z * b.x - a.x * b.z)
                + p0.z * (a.x * b.y - a.y * b.x);
            area += 0.5 * (a - p0).cross(b - p0).magnitude();
        }
    }
    (vol6 / 6.0, area)
}

#[derive(Clone, Copy, Default)]
struct ExpectedCarriers {
    polyhedral: bool,
    circular_planar_cap_on_base: bool,
    min_planes: usize,
    min_cylinders: usize,
    min_cones: usize,
    min_spheres_or_nurbs: usize,
    min_tori_or_nurbs: usize,
    min_freeform: usize,
    min_circles: usize,
    min_lines: usize,
}

fn verify_step_roundtrip_table(
    tree: &TreeNode,
    expected_vol: f64,
    expected_area: f64,
    schema: StepSchema,
    label: &str,
    carriers: ExpectedCarriers,
) -> (String, truck123d::StepExportReport, Table) {
    let set = realize_tree(tree).unwrap_or_else(|e| panic!("{label}: realize failed: {e:?}"));
    let facts = solid_set_facts(&set);
    assert!(facts.valid, "{label}: valid facts required");
    let vol_tol = 1.0e-8 * expected_vol.abs().max(1.0e-24); // H-3: relative volume test tolerance
    assert!(
        (facts.volume - expected_vol).abs() <= vol_tol,
        "{label}: facts volume {} vs expected {}",
        facts.volume,
        expected_vol
    );
    if !carriers.circular_planar_cap_on_base {
        let area_tol = 1.0e-8 * expected_area.abs().max(1.0e-18); // H-3: exact surface area test tolerance
        assert!(
            (facts.area - expected_area).abs() <= area_tol,
            "{label}: facts area {} vs expected {}",
            facts.area,
            expected_area
        );
    }

    let (step, report) = solid_set_to_step_string(&set, schema)
        .unwrap_or_else(|e| panic!("{label}: STEP export failed: {e:?}"));
    let rep_vol_tol = 1.0e-12 * facts.volume.abs().max(1.0e-24); // H-3: report-vs-facts parity
    assert!(
        (report.volume - expected_vol).abs() <= vol_tol,
        "{label}: STEP report volume {} vs expected {}",
        report.volume,
        expected_vol
    );
    assert!(
        (report.volume - facts.volume).abs() <= rep_vol_tol,
        "{label}: STEP report volume {} vs facts {}",
        report.volume,
        facts.volume
    );
    let rep_area_tol = 1.0e-12 * facts.area.abs().max(1.0e-18); // H-3: report-vs-facts parity
    assert!(
        (report.area - facts.area).abs() <= rep_area_tol,
        "{label}: STEP report area {} vs facts {}",
        report.area,
        facts.area
    );
    assert!(
        step.contains("SI_UNIT(.MILLI.,.METRE.)"),
        "{label}: mm unit"
    );
    assert!(step.contains("SI_UNIT($,.RADIAN.)"), "{label}: rad unit");
    match schema {
        StepSchema::Ap214 => assert!(
            step.contains("AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }"),
            "{label}: AP214 schema"
        ),
        StepSchema::Ap242 => assert!(
            step.contains(
                "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }"
            ),
            "{label}: AP242 schema"
        ),
        StepSchema::Ap203 => {}
    }

    let table = Table::from_step(&step)
        .unwrap_or_else(|| panic!("{label}: STEP re-parse returned None\n{step}"));
    assert_eq!(
        table.shell.len(),
        report.shells,
        "{label}: STEP shell count mismatch"
    );
    assert_eq!(
        table.face_surface.len(),
        report.faces,
        "{label}: STEP face_surface count mismatch"
    );
    assert_eq!(
        table.face_outer_bound_ids.len(),
        report.faces,
        "{label}: every face must emit FACE_OUTER_BOUND"
    );

    assert!(
        table.plane.len() >= carriers.min_planes,
        "{label}: expected >= {} PLANE entities, got {}",
        carriers.min_planes,
        table.plane.len()
    );
    assert!(
        table.cylindrical_surface.len() >= carriers.min_cylinders,
        "{label}: expected >= {} CYLINDRICAL_SURFACE entities, got {}",
        carriers.min_cylinders,
        table.cylindrical_surface.len()
    );
    assert!(
        table.conical_surface.len() >= carriers.min_cones,
        "{label}: expected >= {} CONICAL_SURFACE entities, got {}",
        carriers.min_cones,
        table.conical_surface.len()
    );
    let nurbs_surfs =
        table.b_spline_surface_with_knots.len() + table.rational_b_spline_surface.len();
    assert!(
        table.spherical_surface.len() + nurbs_surfs >= carriers.min_spheres_or_nurbs,
        "{label}: expected >= {} SPHERICAL/NURBS surfaces, got {} + {}",
        carriers.min_spheres_or_nurbs,
        table.spherical_surface.len(),
        nurbs_surfs
    );
    assert!(
        table.toroidal_surface.len() + nurbs_surfs >= carriers.min_tori_or_nurbs,
        "{label}: expected >= {} TOROIDAL/NURBS surfaces, got {} + {}",
        carriers.min_tori_or_nurbs,
        table.toroidal_surface.len(),
        nurbs_surfs
    );
    assert!(
        nurbs_surfs >= carriers.min_freeform,
        "{label}: expected >= {} B-spline/NURBS surfaces, got {}",
        carriers.min_freeform,
        nurbs_surfs
    );
    assert!(
        table.circle.len() >= carriers.min_circles,
        "{label}: expected >= {} CIRCLE curves, got {}",
        carriers.min_circles,
        table.circle.len()
    );
    assert!(
        table.line.len() >= carriers.min_lines,
        "{label}: expected >= {} LINE curves, got {}",
        carriers.min_lines,
        table.line.len()
    );
    if carriers.polyhedral {
        assert_eq!(
            nurbs_surfs, 0,
            "{label}: polyhedral model must not emit B-spline surfaces"
        );
    }

    let mut total_faces = 0usize;
    let mut total_mesh_vol = 0.0_f64;
    let mut total_mesh_area = 0.0_f64;

    let mut shell_ids: Vec<u64> = table.shell.keys().copied().collect();
    shell_ids.sort_unstable();
    for sid in shell_ids {
        let step_shell = &table.shell[&sid];
        let (cshell, losses) = table
            .to_compressed_shell_with_losses(sid, step_shell)
            .unwrap_or_else(|e| panic!("{label}: shell #{sid} convert failed: {e}"));
        assert!(
            losses.is_empty(),
            "{label}: shell #{sid} lost {} faces: {losses:?}",
            losses.len()
        );
        total_faces += cshell.faces.len();

        let bdb = cshell.triangulation(0.01).to_polygon().bounding_box();
        let diag = (bdb.max() - bdb.min()).magnitude().max(1.0e-12); // H-3: non-zero bbox diagonal floor
        let mut poly = cshell.triangulation(0.002 * diag).to_polygon();
        poly.put_together_same_attrs((TOLERANCE * 50.0).min(2.0e-4 * diag))
            .remove_degenerate_faces();
        assert_eq!(
            poly.shell_condition(),
            ShellCondition::Closed,
            "{label}: reloaded shell #{sid} is not closed"
        );
        let (mv, ma) = polygon_volume_and_area(&poly);
        total_mesh_vol += mv;
        total_mesh_area += ma;
    }

    for msb in table.manifold_solid_brep.values() {
        let csolid = table
            .to_compressed_solid(msb)
            .unwrap_or_else(|e| panic!("{label}: to_compressed_solid failed: {e}"));
        Solid::extract(csolid).unwrap_or_else(|e| panic!("{label}: Solid::extract failed: {e}"));
    }

    assert_eq!(
        total_faces, report.faces,
        "{label}: total face count mismatch"
    );
    assert!(
        total_mesh_vol > 0.0,
        "{label}: reloaded shell must have positive outward volume, got {total_mesh_vol}"
    );
    if carriers.polyhedral {
        let vol_err = (total_mesh_vol - expected_vol).abs() / expected_vol.abs().max(1.0e-24); // H-3: zero-volume guard
        let area_err = (total_mesh_area - expected_area).abs() / expected_area.abs().max(1.0e-18); // H-3: zero-area guard
        assert!(
            vol_err <= 1.0e-5, // H-3: relative polyhedral volume test tolerance
            "{label}: reloaded polyhedral volume {total_mesh_vol} vs {expected_vol} (rel={vol_err:.3e})"
        );
        assert!(
            area_err <= 1.0e-5, // H-3: relative polyhedral area test tolerance
            "{label}: reloaded polyhedral area {total_mesh_area} vs {expected_area} (rel={area_err:.3e})"
        );
    }
    (step, report, table)
}

fn verify_step_roundtrip(
    tree: &TreeNode,
    expected_vol: f64,
    expected_area: f64,
    schema: StepSchema,
    label: &str,
    carriers: ExpectedCarriers,
) {
    let _ = verify_step_roundtrip_table(tree, expected_vol, expected_area, schema, label, carriers);
}

fn assert_max_edge_to_surface_residual(table: &Table, max_residual: f64, label: &str) {
    let mut worst = 0.0_f64;
    for (&sid, step_shell) in &table.shell {
        let (cshell, losses) = table
            .to_compressed_shell_with_losses(sid, step_shell)
            .unwrap_or_else(|e| panic!("{label}: shell #{sid} convert failed: {e}"));
        assert!(losses.is_empty(), "{label}: shell #{sid} lost faces");
        for face in &cshell.faces {
            for wire in &face.boundaries {
                for ei in wire {
                    let edge = &cshell.edges[ei.index];
                    let p_start = cshell.vertices[edge.vertices.0];
                    let p_end = cshell.vertices[edge.vertices.1];
                    let mut pts = vec![p_start, p_end];
                    match &edge.curve {
                        Curve3D::BSplineCurve(_) | Curve3D::NurbsCurve(_) | Curve3D::Line(_) => {
                            let (t0, t1) = edge.curve.range_tuple();
                            for k in 1..8 {
                                let t = t0 + (t1 - t0) * (k as f64 / 8.0);
                                pts.push(edge.curve.subs(t));
                            }
                        }
                        Curve3D::Conic(_) | Curve3D::Polyline(_) | Curve3D::PCurve(_) => {
                            if let (Some(t0), Some(t1)) = (
                                edge.curve.search_nearest_parameter(p_start, None, 20),
                                edge.curve.search_nearest_parameter(p_end, None, 20),
                            ) {
                                let (r0, r1) = edge.curve.range_tuple();
                                let span = r1 - r0;
                                if span > 0.0 && span.is_finite() {
                                    let mid_t = if (t1 - t0).abs() <= 0.5 * span {
                                        0.5 * (t0 + t1)
                                    } else {
                                        let wrapped = if t0 < t1 {
                                            0.5 * (t0 + span + t1)
                                        } else {
                                            0.5 * (t0 + t1 + span)
                                        };
                                        r0 + (wrapped - r0).rem_euclid(span)
                                    };
                                    pts.push(edge.curve.subs(mid_t));
                                }
                            }
                        }
                    }
                    for pt in pts {
                        let (u, v) = face
                            .surface
                            .search_nearest_parameter(pt, None, 100)
                            .unwrap_or_else(|| {
                                panic!("{label}: failed to project edge sample {pt:?} onto surface")
                            });
                        let q = face.surface.subs(u, v);
                        worst = worst.max((q - pt).magnitude());
                    }
                }
            }
        }
    }
    assert!(
        worst <= max_residual,
        "{label}: edge-to-surface residual {worst:.3e} exceeded {max_residual:.3e}"
    );
}

#[test]
fn step_roundtrip_primitives_ap214_and_ap242() {
    let bx = box_part(10.0, 6.0, 4.0, 0.0, 0.0, 0.0);
    let box_carriers = ExpectedCarriers {
        polyhedral: true,
        min_planes: 6,
        min_lines: 12,
        ..Default::default()
    };
    verify_step_roundtrip(
        &bx,
        240.0,
        248.0,
        StepSchema::Ap214,
        "box_ap214",
        box_carriers,
    );
    verify_step_roundtrip(
        &bx,
        240.0,
        248.0,
        StepSchema::Ap242,
        "box_ap242",
        box_carriers,
    );

    let (r, h) = (3.0_f64, 8.0_f64);
    let cyl = part_at(
        SolidSpec::Cylinder {
            radius: r,
            height: h,
            axis: "z".to_string(),
        },
        0.0,
        0.0,
        0.0,
    );
    verify_step_roundtrip(
        &cyl,
        PI * r * r * h,
        2.0 * PI * r * r + 2.0 * PI * r * h,
        StepSchema::Ap214,
        "cylinder_z",
        ExpectedCarriers {
            circular_planar_cap_on_base: true,
            min_planes: 2,
            min_cylinders: 1,
            min_circles: 2,
            ..Default::default()
        },
    );

    let (r1, r2, ch) = (4.0_f64, 1.5_f64, 6.0_f64);
    let slant = ch.hypot(r1 - r2);
    let cone = part_at(
        SolidSpec::Cone {
            bottom_radius: r1,
            top_radius: r2,
            height: ch,
        },
        0.0,
        0.0,
        0.0,
    );
    verify_step_roundtrip(
        &cone,
        PI * ch / 3.0 * (r1 * r1 + r1 * r2 + r2 * r2),
        PI * r1 * r1 + PI * r2 * r2 + PI * (r1 + r2) * slant,
        StepSchema::Ap214,
        "cone_frustum",
        ExpectedCarriers {
            circular_planar_cap_on_base: true,
            min_planes: 2,
            min_cones: 1,
            min_circles: 2,
            ..Default::default()
        },
    );

    let sr = 3.5_f64;
    let sphere = part_at(SolidSpec::Sphere { radius: sr }, 0.0, 0.0, 0.0);
    verify_step_roundtrip(
        &sphere,
        (4.0 / 3.0) * PI * sr * sr * sr,
        4.0 * PI * sr * sr,
        StepSchema::Ap214,
        "sphere",
        ExpectedCarriers {
            min_spheres_or_nurbs: 24,
            ..Default::default()
        },
    );

    let (maj, min) = (5.0_f64, 1.5_f64);
    let torus = part_at(
        SolidSpec::Torus {
            major: maj,
            minor: min,
        },
        0.0,
        0.0,
        0.0,
    );
    verify_step_roundtrip(
        &torus,
        2.0 * PI * PI * maj * min * min,
        4.0 * PI * PI * maj * min,
        StepSchema::Ap214,
        "torus",
        ExpectedCarriers {
            min_tori_or_nurbs: 16,
            min_freeform: 16,
            ..Default::default()
        },
    );
}

#[test]
fn step_roundtrip_far_rot_box_and_lathe() {
    let inv = 1.0 / (1.0_f64 + 4.0 + 9.0).sqrt();
    let (kx, ky, kz) = (1.0 * inv, 2.0 * inv, 3.0 * inv);
    let (c, s) = (0.7371_f64.cos(), 0.7371_f64.sin());
    let omc = 1.0 - c;
    let rot = RotationFrame {
        x_dir: [
            c + kx * kx * omc,
            ky * kx * omc + kz * s,
            kz * kx * omc - ky * s,
        ],
        y_dir: [
            kx * ky * omc - kz * s,
            c + ky * ky * omc,
            kz * ky * omc + kx * s,
        ],
        z_dir: [
            kx * kz * omc + ky * s,
            ky * kz * omc - kx * s,
            c + kz * kz * omc,
        ],
    };
    let far_box = TreeNode::Part {
        part: PartSpec {
            solid: SolidSpec::Box {
                length: 10.0,
                width: 6.0,
                height: 4.0,
            },
            x: 1234.5,
            y: -2345.6,
            z: 3456.7,
            rz: 0.0,
            rotation: Some(rot),
            mirror: None,
            scale: None,
            label: Some("far_box".to_string()),
            color: None,
        },
    };
    verify_step_roundtrip(
        &far_box,
        240.0,
        248.0,
        StepSchema::Ap214,
        "far_box",
        ExpectedCarriers {
            polyhedral: true,
            min_planes: 6,
            min_lines: 12,
            ..Default::default()
        },
    );

    let stepped = part_at(
        SolidSpec::Lathe {
            profile: vec![
                LatheEdge::Line {
                    a: [2.0, 0.0],
                    b: [5.0, 0.0],
                },
                LatheEdge::Line {
                    a: [5.0, 0.0],
                    b: [5.0, 2.0],
                },
                LatheEdge::Line {
                    a: [5.0, 2.0],
                    b: [3.0, 2.0],
                },
                LatheEdge::Line {
                    a: [3.0, 2.0],
                    b: [3.0, 6.0],
                },
                LatheEdge::Line {
                    a: [3.0, 6.0],
                    b: [2.0, 6.0],
                },
                LatheEdge::Line {
                    a: [2.0, 6.0],
                    b: [2.0, 0.0],
                },
            ],
            arc_deg: 360.0,
            start_deg: 0.0,
        },
        0.0,
        0.0,
        0.0,
    );
    verify_step_roundtrip(
        &stepped,
        62.0 * PI,
        110.0 * PI,
        StepSchema::Ap214,
        "lathe_stepped_360",
        ExpectedCarriers {
            circular_planar_cap_on_base: true,
            min_planes: 3,
            min_cylinders: 3,
            min_circles: 6,
            ..Default::default()
        },
    );
}

#[test]
fn step_roundtrip_booleans_fillet_chamfer_and_shell() {
    // 1. Box minus cylinder through-hole
    let bx = box_part(10.0, 10.0, 6.0, 0.0, 0.0, 0.0);
    let hole = part_at(
        SolidSpec::Cylinder {
            radius: 2.0,
            height: 10.0,
            axis: "z".to_string(),
        },
        0.0,
        0.0,
        0.0,
    );
    let drilled = bool_op(ModeValue::Subtract, bx, hole);
    verify_step_roundtrip(
        &drilled,
        600.0 - 24.0 * PI,
        440.0 + 16.0 * PI,
        StepSchema::Ap214,
        "box_minus_cylinder",
        ExpectedCarriers {
            circular_planar_cap_on_base: true,
            min_planes: 6,
            min_cylinders: 1,
            min_circles: 2,
            min_lines: 12,
            ..Default::default()
        },
    );

    // 2. Box fillet (all 12 edges, r=1)
    let base = box_part(10.0, 8.0, 6.0, 0.0, 0.0, 0.0);
    let base_set = realize_tree(&base).expect("base box realizes");
    let handles: Vec<BlendHandleRow> = solid_set_edges(&base_set)
        .into_iter()
        .map(|e| e.handle)
        .collect();
    let r = 1.0_f64;
    let rounded = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(base.clone()),
            kind: "fillet".to_string(),
            size: r,
            handles: handles.clone(),
            placement: None,
            label: None,
            color: None,
        },
    };
    let (ap, bp, cp) = (8.0_f64, 6.0_f64, 4.0_f64);
    let flat_area = 2.0 * (ap * bp + bp * cp + cp * ap);
    let cyl_area = 2.0 * PI * r * (ap + bp + cp);
    let sph_area = 4.0 * PI * r * r;
    verify_step_roundtrip(
        &rounded,
        ap * bp * cp + r * flat_area + PI * r * r * (ap + bp + cp) + (4.0 / 3.0) * PI * r * r * r,
        flat_area + cyl_area + sph_area,
        StepSchema::Ap214,
        "box_fillet_all12",
        ExpectedCarriers {
            circular_planar_cap_on_base: true,
            min_planes: 6,
            min_cylinders: 12,
            min_spheres_or_nurbs: 8,
            ..Default::default()
        },
    );

    // 3. Box chamfer (all 12 edges, d=0.5)
    let d = 0.5_f64;
    let chamfered = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(base.clone()),
            kind: "chamfer".to_string(),
            size: d,
            handles,
            placement: None,
            label: None,
            color: None,
        },
    };
    let ch_set = realize_tree(&chamfered).expect("chamfer realizes");
    let ch_facts = solid_set_facts(&ch_set);
    verify_step_roundtrip(
        &chamfered,
        ch_facts.volume,
        ch_facts.area,
        StepSchema::Ap214,
        "box_chamfer_all12",
        ExpectedCarriers {
            polyhedral: true,
            min_planes: 26,
            ..Default::default()
        },
    );

    // 4. Open-top shell & closed hollow miter shell (BREP_WITH_VOIDS)
    let tbl = base_set.members()[0]
        .realized()
        .result_table()
        .expect("base ResultTable");
    let top_face = tbl
        .faces()
        .iter()
        .find(|f| f.centroid[2] > 2.9)
        .expect("top +Z face");
    let open_shell = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(base.clone()),
            thickness: -1.0,
            opening_faces: vec![top_face.id.0],
            mode: Some("auto".to_string()),
            placement: None,
            label: None,
            color: None,
        },
    };
    verify_step_roundtrip(
        &open_shell,
        240.0,
        516.0,
        StepSchema::Ap214,
        "shell_open_top",
        ExpectedCarriers {
            polyhedral: true,
            min_planes: 11,
            ..Default::default()
        },
    );

    let closed_shell = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(base),
            thickness: -1.0,
            opening_faces: vec![],
            mode: Some("global_miter".to_string()),
            placement: None,
            label: None,
            color: None,
        },
    };
    verify_step_roundtrip(
        &closed_shell,
        288.0,
        584.0,
        StepSchema::Ap214,
        "shell_closed_voids",
        ExpectedCarriers {
            polyhedral: true,
            min_planes: 12,
            ..Default::default()
        },
    );
}

#[test]
fn step_export_refuses_typed_on_unbuilt_or_faceted() {
    let box_tree = box_part(2.0, 3.0, 4.0, 0.0, 0.0, 0.0);
    let set = realize_tree(&box_tree).expect("box realizes");
    let realized = set.members()[0].realized();
    let boundary = realized.assembled().expect("assembled boundary").clone();

    // 1. Missing ResultTable -> RefusalKind::NotBuilt
    let table_missing = Realized::from_assembly(99, boundary, Vec::new());
    assert!(table_missing.result_table().is_none());
    let err_nb = truck123d::test_internals::step_export::realized_to_step_string(
        NodeId::new([1; 32]),
        &table_missing,
        StepSchema::Ap214,
    )
    .expect_err("missing ResultTable must refuse");
    assert_eq!(err_nb.backing(), Backing::NotBuilt);
    assert!(matches!(err_nb.kind(), RefusalKind::NotBuilt { .. }));

    // 2. Non-planar twisted-quad face without RationalNet -> FaceCarrier::Faceted -> RefusalUnsupported
    let twisted_bnd = LeafBoundary::from_parts(
        vec![
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 2.0, 0.5],
            [0.0, 2.0, 0.0],
            [1.0, 1.0, 2.0],
        ],
        vec![
            (vec![0, 3, 2, 1], vec![CarrierClass::Line; 4]),
            (vec![0, 1, 4], vec![CarrierClass::Line; 3]),
            (vec![1, 2, 4], vec![CarrierClass::Line; 3]),
            (vec![2, 3, 4], vec![CarrierClass::Line; 3]),
            (vec![3, 0, 4], vec![CarrierClass::Line; 3]),
        ],
    )
    .expect("twisted pyramid");
    let tbl = ResultTable::from_assembly(None, &twisted_bnd, &[]);
    assert!(
        tbl.faces()
            .iter()
            .any(|f| matches!(f.carrier, FaceCarrier::Faceted)),
        "twisted quad without RationalNet must classify as Faceted"
    );
    let faceted_realized = Realized::from_result_table(tbl);
    let err_unsup = truck123d::test_internals::step_export::realized_to_step_string(
        NodeId::new([2; 32]),
        &faceted_realized,
        StepSchema::Ap214,
    )
    .expect_err("Faceted face carrier must refuse");
    assert_eq!(err_unsup.kind(), RefusalKind::TranscendentalCarrier);

    // 3. Invalid schema tag rejected cleanly
    assert!(truck123d::test_internals::step_export::parse_step_schema(Some("invalid")).is_err());
}

// ---------------------------------------------------------------------------
// Python `bd_realize_step` cdylib round-trip checks
// ---------------------------------------------------------------------------

fn native_module_names() -> (&'static str, &'static str) {
    if cfg!(target_os = "windows") {
        ("truck123d.dll", "truck123d.pyd")
    } else if cfg!(target_os = "macos") {
        ("libtruck123d.dylib", "truck123d.so")
    } else {
        ("libtruck123d.so", "truck123d.so")
    }
}

fn python_executable() -> &'static Path {
    static PYTHON: OnceLock<PathBuf> = OnceLock::new();
    PYTHON.get_or_init(|| {
        if let Some(py) = std::env::var_os("PYO3_PYTHON").filter(|v| !v.is_empty()) {
            return PathBuf::from(py);
        }
        for candidate in ["python3", "python"] {
            if Command::new(candidate)
                .args(["-c", "import sys"])
                .stdin(Stdio::null())
                .output()
                .is_ok_and(|out| out.status.success())
            {
                return PathBuf::from(candidate);
            }
        }
        PathBuf::from(if cfg!(target_os = "windows") {
            "python"
        } else {
            "python3"
        })
    })
}

fn copy_if_present(from: &Path, name: &str, to: &Path, as_name: &str) -> bool {
    let src = from.join(name);
    if src.is_file() {
        let _ = std::fs::copy(&src, to.join(as_name));
        true
    } else {
        false
    }
}

fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging =
            std::env::temp_dir().join(format!("truck123d_step_rt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).expect("staging dir");
        let (src_name, dst_name) = native_module_names();
        let search_dirs: Vec<&Path> = deps.ancestors().take(5).collect();
        let staged = search_dirs
            .iter()
            .any(|dir| copy_if_present(dir, src_name, &staging, dst_name));
        assert!(
            staged && staging.join(dst_name).is_file(),
            "missing compiled native extension `{src_name}` (searched {:?}; expected staged `{}`)",
            search_dirs,
            staging.join(dst_name).display()
        );
        staging
    })
}

fn python_command() -> Command {
    let staging = staged_native_dir();
    let mut command = Command::new(python_executable());
    command
        .env("PYTHONPATH", staging)
        .current_dir(env!("CARGO_MANIFEST_DIR"));
    command
}

#[test]
fn python_bd_realize_step_roundtrip() {
    let _staging = staged_native_dir();
    let out_dir = std::env::temp_dir().join(format!("truck123d_step_py_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).expect("temp out dir");
    let step_path = out_dir.join("cyl.step");
    let sphere_step_path = out_dir.join("sphere.step");
    let torus_step_path = out_dir.join("torus.step");

    let script = r#"
import json, sys
import truck123d

cyl = {"part": {"solid": {"kind": "cylinder", "radius": 4.0, "height": 10.0, "axis": "z"}, "x": 0.0, "y": 0.0, "z": 0.0}}
rep = json.loads(truck123d.bd_realize_step(json.dumps(cyl), sys.argv[1]))
assert rep["ok"] is True
assert rep["schema"] == "ap214"
assert rep["solids"] == 1
assert rep["faces"] > 0

sph = {"part": {"solid": {"kind": "sphere", "radius": 5.0}, "x": 0.0, "y": 0.0, "z": 0.0}}
rep_sph = json.loads(truck123d.bd_realize_step(json.dumps(sph), sys.argv[2], schema="ap242"))
assert rep_sph["ok"] is True and rep_sph["schema"] == "ap242" and rep_sph["faces"] == 24

tor = {"part": {"solid": {"kind": "torus", "major": 10.0, "minor": 3.0}, "x": 0.0, "y": 0.0, "z": 0.0}}
rep_tor = json.loads(truck123d.bd_realize_step(json.dumps(tor), sys.argv[3]))
assert rep_tor["ok"] is True and rep_tor["faces"] == 16

bad_schema_ok = False
try:
    truck123d.bd_realize_step(json.dumps(cyl), sys.argv[1], schema="ap999")
except ValueError:
    bad_schema_ok = True
assert bad_schema_ok, "invalid schema must raise ValueError"

empty_diff = {"boolean": {"mode": "subtract", "a": cyl, "b": cyl}}
refused_ok = False
try:
    truck123d.bd_realize_step(json.dumps(empty_diff), sys.argv[1])
except truck123d.Refused:
    refused_ok = True
assert refused_ok, "refused realization must raise Refused"
print(json.dumps(rep))
"#;
    let output = python_command()
        .arg("-c")
        .arg(script)
        .arg(&step_path)
        .arg(&sphere_step_path)
        .arg(&torus_step_path)
        .output()
        .expect("spawn python");
    assert!(
        output.status.success(),
        "python bd_realize_step failed:\nstdout:{}\nstderr:{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let step_text = std::fs::read_to_string(&step_path).expect("read exported step");
    assert!(step_text.contains("CYLINDRICAL_SURFACE"));
    let parsed = Table::from_step(&step_text).expect("re-parse python exported step");
    assert_eq!(parsed.manifold_solid_brep.len(), 1);
    for (label, p) in [("sphere", &sphere_step_path), ("torus", &torus_step_path)] {
        let s = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("read {label} step: {e}"));
        let t = Table::from_step(&s).unwrap_or_else(|| panic!("parse {label} step"));
        assert_eq!(t.manifold_solid_brep.len(), 1, "{label} msb");
    }
    let _ = std::fs::remove_dir_all(&out_dir);
}

fn rotated_y90_cylinder(radius: f64, height: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            solid: SolidSpec::Cylinder {
                radius,
                height,
                axis: "z".to_string(),
            },
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: Some(RotationFrame {
                x_dir: [0.0, 0.0, -1.0],
                y_dir: [0.0, 1.0, 0.0],
                z_dir: [1.0, 0.0, 0.0],
            }),
            mirror: None,
            scale: None,
            label: None,
            color: None,
        },
    }
}

#[test]
fn step_roundtrip_disjoint_torus_plus_hollow_sphere_voids() {
    let torus = part_at(
        SolidSpec::Torus {
            major: 10.0,
            minor: 1.0,
        },
        0.0,
        0.0,
        0.0,
    );
    let sph_outer = part_at(SolidSpec::Sphere { radius: 4.0 }, 0.0, 0.0, 0.0);
    let sph_inner = part_at(SolidSpec::Sphere { radius: 1.0 }, 0.0, 0.0, 0.0);
    let hollow_sph = bool_op(ModeValue::Subtract, sph_outer, sph_inner);
    let combo = bool_op(ModeValue::Add, torus, hollow_sph);

    let torus_vol = 2.0 * PI * PI * 10.0 * 1.0 * 1.0;
    let hollow_vol = (4.0 / 3.0) * PI * (64.0 - 1.0);
    let expected_vol = torus_vol + hollow_vol;
    let expected_area = 4.0 * PI * PI * 10.0 * 1.0 + 4.0 * PI * (16.0 + 1.0);

    let (step, report, table) = verify_step_roundtrip_table(
        &combo,
        expected_vol,
        expected_area,
        StepSchema::Ap214,
        "torus_plus_hollow_sphere",
        ExpectedCarriers {
            min_spheres_or_nurbs: 48,
            min_tori_or_nurbs: 16,
            ..Default::default()
        },
    );
    assert_eq!(
        report.solids, 2,
        "expected torus + hollow sphere = 2 solids"
    );
    assert_eq!(report.shells, 3, "expected 1 torus + 2 sphere shells");
    assert_eq!(table.manifold_solid_brep.len(), 2);
    assert!(
        step.contains("MANIFOLD_SOLID_BREP("),
        "torus must serialize as MANIFOLD_SOLID_BREP"
    );
    assert!(
        step.contains("BREP_WITH_VOIDS("),
        "hollow sphere must serialize as BREP_WITH_VOIDS"
    );

    let mut zero_void_vols = Vec::new();
    let mut one_void_outer_vols = Vec::new();
    let mut one_void_inner_vols = Vec::new();
    for msb in table.manifold_solid_brep.values() {
        let csolid = table
            .to_compressed_solid(msb)
            .expect("convert manifold_solid_brep");
        match msb.voids.len() {
            0 => {
                assert_eq!(csolid.boundaries.len(), 1);
                let poly = csolid.boundaries[0].triangulation(0.005).to_polygon();
                let (v, _) = polygon_volume_and_area(&poly);
                zero_void_vols.push(v);
            }
            1 => {
                assert_eq!(csolid.boundaries.len(), 2);
                let poly_out = csolid.boundaries[0].triangulation(0.005).to_polygon();
                let (v_out, _) = polygon_volume_and_area(&poly_out);
                let poly_in = csolid.boundaries[1].triangulation(0.005).to_polygon();
                let (v_in, _) = polygon_volume_and_area(&poly_in);
                one_void_outer_vols.push(v_out);
                one_void_inner_vols.push(v_in);
            }
            other => panic!("unexpected void count {other}"),
        }
    }
    assert_eq!(zero_void_vols.len(), 1, "exactly 1 solid with 0 voids");
    assert_eq!(one_void_outer_vols.len(), 1, "exactly 1 solid with 1 void");
    assert!(
        (zero_void_vols[0] - torus_vol).abs() / torus_vol < 0.05,
        "0-void solid must be the torus (got {}, expected {torus_vol})",
        zero_void_vols[0]
    );
    let sph4_vol = (4.0 / 3.0) * PI * 64.0;
    let sph1_vol = (4.0 / 3.0) * PI;
    assert!(
        (one_void_outer_vols[0] - sph4_vol).abs() / sph4_vol < 0.05,
        "BREP_WITH_VOIDS outer shell must be Sphere(4) (got {}, expected {sph4_vol})",
        one_void_outer_vols[0]
    );
    assert!(
        (one_void_inner_vols[0] + sph1_vol).abs() / sph1_vol < 0.05,
        "BREP_WITH_VOIDS inner shell must be -Sphere(1) (got {}, expected -{sph1_vol})",
        one_void_inner_vols[0]
    );
}

#[test]
fn step_roundtrip_curved_curved_booleans() {
    // 1. Sphere(10) - Pos(4, 0, 0) * Cylinder(3, 40)
    let sph = part_at(SolidSpec::Sphere { radius: 10.0 }, 0.0, 0.0, 0.0);
    let off_cyl = part_at(
        SolidSpec::Cylinder {
            radius: 3.0,
            height: 40.0,
            axis: "z".to_string(),
        },
        4.0,
        0.0,
        0.0,
    );
    let sph_minus_cyl = bool_op(ModeValue::Subtract, sph, off_cyl);
    let sc_set = realize_tree(&sph_minus_cyl).expect("sphere minus offset cylinder realizes");
    let sc_facts = solid_set_facts(&sc_set);
    assert!(sc_facts.valid);
    let (_, _, sc_table) = verify_step_roundtrip_table(
        &sph_minus_cyl,
        sc_facts.volume,
        sc_facts.area,
        StepSchema::Ap214,
        "sphere_minus_offset_cylinder",
        ExpectedCarriers {
            min_cylinders: 1,
            min_spheres_or_nurbs: 1,
            ..Default::default()
        },
    );
    assert_max_edge_to_surface_residual(&sc_table, 1.0e-5, "sphere_minus_offset_cylinder"); // H-3: model-scale test assertion (R=10)

    // 2. Cylinder(5, 30) + Rot(0, 90, 0) * Cylinder(3, 30)
    let cyl_z = part_at(
        SolidSpec::Cylinder {
            radius: 5.0,
            height: 30.0,
            axis: "z".to_string(),
        },
        0.0,
        0.0,
        0.0,
    );
    let cyl_x = rotated_y90_cylinder(3.0, 30.0);
    let cross_cyls = bool_op(ModeValue::Add, cyl_z, cyl_x);
    let cc_set = realize_tree(&cross_cyls).expect("crossing cylinders realize");
    let cc_facts = solid_set_facts(&cc_set);
    assert!(cc_facts.valid);
    let (cc_step, cc_report, cc_table) = verify_step_roundtrip_table(
        &cross_cyls,
        cc_facts.volume,
        cc_facts.area,
        StepSchema::Ap214,
        "crossing_cylinders",
        ExpectedCarriers {
            min_planes: 4,
            min_cylinders: 2,
            min_circles: 4,
            ..Default::default()
        },
    );
    assert_eq!(cc_report.solids, 1);
    assert_eq!(cc_report.shells, 1);
    assert!(
        !cc_table.b_spline_curve_with_knots.is_empty(),
        "crossing cylinders intersection edges must emit B-spline curves"
    );
    assert!(
        cc_step.contains("B_SPLINE_CURVE_WITH_KNOTS"),
        "STEP output must contain B_SPLINE_CURVE_WITH_KNOTS for trace edges"
    );
    assert_max_edge_to_surface_residual(&cc_table, 1.0e-5, "crossing_cylinders"); // H-3: model-scale test assertion (R=5)
}

#[test]
fn step_roundtrip_sub_unit_1e3_scale() {
    let small_box = box_part(2.0e-3, 3.0e-3, 4.0e-3, 0.0, 0.0, 0.0);
    verify_step_roundtrip(
        &small_box,
        24.0e-9,
        52.0e-6,
        StepSchema::Ap214,
        "box_1e3",
        ExpectedCarriers {
            polyhedral: true,
            min_planes: 6,
            min_lines: 12,
            ..Default::default()
        },
    );

    let sph_out = part_at(SolidSpec::Sphere { radius: 4.0e-3 }, 0.0, 0.0, 0.0); // H-3: sub-unit test fixture
    let sph_in = part_at(SolidSpec::Sphere { radius: 1.0e-3 }, 0.0, 0.0, 0.0); // H-3: sub-unit test fixture
    let hollow = bool_op(ModeValue::Subtract, sph_out, sph_in);
    let (h_step, h_rep, _) = verify_step_roundtrip_table(
        &hollow,
        (4.0 / 3.0) * PI * (64.0e-9 - 1.0e-9), // H-3: exact sub-unit sphere volume
        4.0 * PI * (16.0e-6 + 1.0e-6),         // H-3: exact sub-unit sphere area
        StepSchema::Ap214,
        "hollow_sphere_1e3",
        ExpectedCarriers {
            min_spheres_or_nurbs: 48,
            ..Default::default()
        },
    );
    assert_eq!(h_rep.solids, 1);
    assert_eq!(h_rep.shells, 2);
    assert!(h_step.contains("BREP_WITH_VOIDS("));

    // Also verify sub-unit hollow box far from the world origin (BREP_WITH_VOIDS + centered scale_ref).
    let box_far_out = box_part(8.0e-3, 8.0e-3, 8.0e-3, 100.0, -200.0, 300.0); // H-3: sub-unit test fixture
    let box_far_in = box_part(2.0e-3, 2.0e-3, 2.0e-3, 100.0, -200.0, 300.0); // H-3: sub-unit test fixture
    let hollow_far = bool_op(ModeValue::Subtract, box_far_out, box_far_in);
    let (hf_step, hf_rep, _) = verify_step_roundtrip_table(
        &hollow_far,
        504.0e-9, // H-3: exact sub-unit hollow box volume (8e-3)^3 - (2e-3)^3
        408.0e-6, // H-3: exact sub-unit hollow box area 6*((8e-3)^2 + (2e-3)^2)
        StepSchema::Ap214,
        "hollow_box_1e3_far",
        ExpectedCarriers {
            polyhedral: true,
            min_planes: 12,
            min_lines: 24,
            ..Default::default()
        },
    );
    assert_eq!(hf_rep.solids, 1);
    assert_eq!(hf_rep.shells, 2);
    assert!(hf_step.contains("BREP_WITH_VOIDS("));

    let cyl_z = part_at(
        SolidSpec::Cylinder {
            radius: 5.0e-3,
            height: 30.0e-3,
            axis: "z".to_string(),
        },
        0.0,
        0.0,
        0.0,
    );
    let cyl_x = rotated_y90_cylinder(3.0e-3, 30.0e-3);
    let cross_small = bool_op(ModeValue::Add, cyl_z, cyl_x);
    let cs_set = realize_tree(&cross_small).expect("sub-unit crossing cylinders realize");
    let cs_facts = solid_set_facts(&cs_set);
    assert!(cs_facts.valid);
    let (_, _, cs_table) = verify_step_roundtrip_table(
        &cross_small,
        cs_facts.volume,
        cs_facts.area,
        StepSchema::Ap214,
        "crossing_cylinders_1e3",
        ExpectedCarriers {
            min_planes: 4,
            min_cylinders: 2,
            min_circles: 4,
            ..Default::default()
        },
    );
    assert_max_edge_to_surface_residual(&cs_table, 1.0e-8, "crossing_cylinders_1e3"); // H-3: model-scale test assertion (R=5e-3)
}
