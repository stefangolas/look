//! Scale-invariance (`10^-3`, `1.0`, `10^3`) and far-translation (`FAR`, `FAR_1E4`, `far_rot`)
//! integration tests for exact `ResultTable` surface facts, `12xi64` topology invariants,
//! behavioral `exact_at`/`scale_of` feature-preservation, and `f32` GLB mesh quantization
//! vs `f64` exact surface facts.

use std::collections::HashMap;
use std::f64::consts::PI;

use truck123d::ModeValue;
use truck123d::bd_bridge::{
    BlendHandleRow, BlendRewriteNode, BooleanNode, PartSpec, Placement, RotationFrame,
    ShellRewriteNode, SolidSpec, TreeNode,
};
use truck123d::glb_emit::GlbMesh;
use truck123d::realize::query::realized_to_glb_mesh_with_tol;
use truck123d::realize::{RealizedFacts, SolidSet, realize_tree, solid_set_edges, solid_set_facts};

const TIGHT_REL_TOL: f64 = 1.0e-12; // H-3: dimensionless relative tolerance
const MICRO_FAR_REL_TOL: f64 = 1.0e-8; // H-3: dimensionless relative tolerance (IEEE-754 micro-far floor)
const SCALES: [f64; 3] = [1.0e-3, 1.0, 1.0e3]; // H-3: dimensionless test scale factors
const MICRO_SCALE_MAX: f64 = 1.0e-2; // H-3: dimensionless micro scale threshold
const F32_ULP_SPAN_RATIO: f64 = 1.0e-3; // H-3: dimensionless f32 ULP-to-span threshold

const FAR_SHIFT: [f64; 3] = [1234.5678, -2345.6789, 3456.7891];
const FAR_1E4_SHIFT: [f64; 3] = [8765.4321, -9876.5432, 7654.3210];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RigidMode {
    Id,
    Far,
    Far1e4,
    FarRot,
    Far1e4Rot,
}

impl RigidMode {
    fn label(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Far => "far",
            Self::Far1e4 => "far_1e4",
            Self::FarRot => "far_rot",
            Self::Far1e4Rot => "far_1e4_rot",
        }
    }

    fn shift(self) -> [f64; 3] {
        match self {
            Self::Id => [0.0, 0.0, 0.0],
            Self::Far | Self::FarRot => FAR_SHIFT,
            Self::Far1e4 | Self::Far1e4Rot => FAR_1E4_SHIFT,
        }
    }

    fn has_rot(self) -> bool {
        matches!(self, Self::FarRot | Self::Far1e4Rot)
    }

    fn is_micro_far(self, s: f64) -> bool {
        s < MICRO_SCALE_MAX
            && matches!(
                self,
                Self::Far | Self::Far1e4 | Self::FarRot | Self::Far1e4Rot
            )
    }

    fn effective_tol(self, s: f64, allow_micro_far_floor: bool) -> f64 {
        if allow_micro_far_floor && self.is_micro_far(s) {
            MICRO_FAR_REL_TOL
        } else if s == 1.0 && matches!(self, Self::Far1e4 | Self::Far1e4Rot) {
            // At ||T|| ~ 1.52e4 and s = 1.0, IEEE-754 f64 placement `T + v`
            // truncates coordinates to ~2e-12 (e.g. (7654.321 - 3.0) - 7654.321
            // = -3.000000000003638, rel = 1.21e-12). ID, FAR, and FarRot keep 10^-12.
            5.0e-12
        } else {
            TIGHT_REL_TOL
        }
    }
}

fn far_rot_matrix() -> [[f64; 3]; 3] {
    let inv = 1.0 / (1.0_f64 + 4.0 + 9.0).sqrt();
    let (kx, ky, kz) = (1.0 * inv, 2.0 * inv, 3.0 * inv);
    let (c, s) = (0.7371_f64.cos(), 0.7371_f64.sin());
    let omc = 1.0 - c;
    [
        [
            c + kx * kx * omc,
            kx * ky * omc - kz * s,
            kx * kz * omc + ky * s,
        ],
        [
            ky * kx * omc + kz * s,
            c + ky * ky * omc,
            ky * kz * omc - kx * s,
        ],
        [
            kz * kx * omc - ky * s,
            kz * ky * omc + kx * s,
            c + kz * kz * omc,
        ],
    ]
}

fn identity_matrix() -> [[f64; 3]; 3] {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

fn mat_vec(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn rot_frame(m: &[[f64; 3]; 3]) -> RotationFrame {
    RotationFrame {
        x_dir: [m[0][0], m[1][0], m[2][0]],
        y_dir: [m[0][1], m[1][1], m[2][1]],
        z_dir: [m[0][2], m[1][2], m[2][2]],
    }
}

fn apply_rigid(node: &TreeNode, mode: RigidMode) -> TreeNode {
    if mode == RigidMode::Id {
        return node.clone();
    }
    let m = if mode.has_rot() {
        far_rot_matrix()
    } else {
        identity_matrix()
    };
    let shift = mode.shift();
    let placement = Placement {
        x: shift[0],
        y: shift[1],
        z: shift[2],
        rz: 0.0,
        rotation: mode.has_rot().then(|| rot_frame(&m)),
        mirror: None,
        scale: None,
    };
    match node {
        TreeNode::Part { part } => {
            let mut out = part.clone();
            let pos = mat_vec(&m, [part.x, part.y, part.z]);
            out.x = pos[0] + shift[0];
            out.y = pos[1] + shift[1];
            out.z = pos[2] + shift[2];
            if mode.has_rot() {
                let base_rot = match part.rotation {
                    Some(r) => r,
                    None => {
                        let (s, c) = part.rz.to_radians().sin_cos();
                        RotationFrame {
                            x_dir: [c, s, 0.0],
                            y_dir: [-s, c, 0.0],
                            z_dir: [0.0, 0.0, 1.0],
                        }
                    }
                };
                out.rz = 0.0;
                out.rotation = Some(RotationFrame {
                    x_dir: mat_vec(&m, base_rot.x_dir),
                    y_dir: mat_vec(&m, base_rot.y_dir),
                    z_dir: mat_vec(&m, base_rot.z_dir),
                });
            }
            TreeNode::Part { part: out }
        }
        TreeNode::Boolean {
            boolean,
            placement: p,
        } => {
            assert!(p.is_none(), "expected unplaced boolean node");
            TreeNode::Boolean {
                boolean: BooleanNode {
                    mode: boolean.mode,
                    a: Box::new(apply_rigid(&boolean.a, mode)),
                    b: Box::new(apply_rigid(&boolean.b, mode)),
                    label: boolean.label.clone(),
                    color: boolean.color.clone(),
                },
                placement: None,
            }
        }
        TreeNode::BlendRewrite { blend_rewrite } => {
            assert!(blend_rewrite.placement.is_none(), "expected unplaced blend");
            let mut out = blend_rewrite.clone();
            out.placement = Some(placement);
            TreeNode::BlendRewrite { blend_rewrite: out }
        }
        TreeNode::ShellRewrite { shell_rewrite } => {
            assert!(shell_rewrite.placement.is_none(), "expected unplaced shell");
            let mut out = shell_rewrite.clone();
            out.placement = Some(placement);
            TreeNode::ShellRewrite { shell_rewrite: out }
        }
        other => panic!("unsupported node for apply_rigid: {other:?}"),
    }
}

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

fn part_scaled(solid: SolidSpec, x: f64, y: f64, z: f64, s: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            scale: Some([s, s, s]),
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

fn topology_vector(facts: &RealizedFacts) -> [i64; 12] {
    [
        i64::from(facts.valid),
        facts.faces as i64,
        facts.logical_faces as i64,
        facts.edges as i64,
        facts.shells as i64,
        facts.components as i64,
        facts.euler_characteristic,
        facts.normalized_euler_characteristic,
        facts.open_edges as i64,
        facts.nonmanifold_edges as i64,
        facts.pinch_vertices as i64,
        facts.irregular_vertex_links as i64,
    ]
}

fn has_exact_tables(set: &SolidSet) -> bool {
    !set.is_empty()
        && set
            .members()
            .iter()
            .all(|m| m.realized().result_table().is_some())
}

fn assert_normalized_close(
    label: &str,
    facts: &RealizedFacts,
    exact_available: bool,
    unit_vol: f64,
    unit_area: f64,
    unit_bbox: Option<[[f64; 3]; 2]>,
    unit_topo: Option<[i64; 12]>,
    s: f64,
    mode: RigidMode,
    tol: f64,
) {
    assert!(
        exact_available,
        "{label} (s={s:e}, {}): exact ResultTable must be available",
        mode.label()
    );
    assert!(
        facts.valid,
        "{label} (s={s:e}, {}): solid must be valid",
        mode.label()
    );
    assert_eq!(
        facts.open_edges,
        0,
        "{label} (s={s:e}, {}): open_edges must be 0",
        mode.label()
    );
    assert_eq!(
        facts.nonmanifold_edges,
        0,
        "{label} (s={s:e}, {}): nonmanifold_edges must be 0",
        mode.label()
    );

    let v_hat = facts.volume / (s * s * s);
    let a_hat = facts.area / (s * s);
    let v_rel = (v_hat - unit_vol).abs() / unit_vol.abs().max(1.0);
    let a_rel = (a_hat - unit_area).abs() / unit_area.abs().max(1.0);
    assert!(
        v_rel <= tol,
        "{label} (s={s:e}, {}): V/s^3 mismatch: got {v_hat:.16}, expected {unit_vol:.16}, rel={v_rel:.3e} > {tol:.3e}",
        mode.label()
    );
    assert!(
        a_rel <= tol,
        "{label} (s={s:e}, {}): A/s^2 mismatch: got {a_hat:.16}, expected {unit_area:.16}, rel={a_rel:.3e} > {tol:.3e}",
        mode.label()
    );

    if let (Some(ubox), false) = (unit_bbox, mode.has_rot()) {
        let shift = mode.shift();
        for end in 0..2 {
            for k in 0..3 {
                let got = (facts.bbox[end][k] - shift[k]) / s;
                let exp = ubox[end][k];
                let err = (got - exp).abs();
                let scale = exp.abs().max(1.0);
                assert!(
                    err <= tol * scale,
                    "{label} (s={s:e}, {}): bbox[{end}][{k}] mismatch: got {got:.16}, expected {exp:.16}, err={err:.3e}",
                    mode.label()
                );
            }
        }
    }

    if let Some(utopo) = unit_topo {
        let topo = topology_vector(facts);
        assert_eq!(
            topo,
            utopo,
            "{label} (s={s:e}, {}): 12xi64 topology vector mismatch",
            mode.label()
        );
    }
}

fn build_rounded_box(s: f64) -> TreeNode {
    let base = box_part(10.0 * s, 8.0 * s, 6.0 * s, 0.0, 0.0, 0.0);
    let base_set = realize_tree(&base).expect("base box realizes");
    let handles: Vec<BlendHandleRow> = solid_set_edges(&base_set)
        .into_iter()
        .map(|e| e.handle)
        .collect();
    assert_eq!(handles.len(), 12);
    TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(base),
            kind: "fillet".to_string(),
            size: 1.0 * s,
            handles,
            placement: None,
            label: None,
            color: None,
        },
    }
}

fn build_shelled_box(s: f64, open_top: bool) -> TreeNode {
    let base = box_part(10.0 * s, 8.0 * s, 6.0 * s, 0.0, 0.0, 0.0);
    let opening_faces = if open_top {
        let base_set = realize_tree(&base).expect("base box realizes");
        let tbl = base_set.members()[0]
            .realized()
            .result_table()
            .expect("base ResultTable");
        let top_face = tbl
            .faces()
            .iter()
            .find(|f| f.centroid[2] > 2.9 * s)
            .expect("top +Z face");
        vec![top_face.id.0]
    } else {
        vec![]
    };
    TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(base),
            thickness: -1.0 * s,
            opening_faces,
            mode: Some(if open_top { "auto" } else { "global_miter" }.to_string()),
            placement: None,
            label: None,
            color: None,
        },
    }
}

fn check_archetype_across_strata(
    label: &str,
    build: impl Fn(f64) -> TreeNode,
    unit_vol: f64,
    unit_area: f64,
    unit_bbox: Option<[[f64; 3]; 2]>,
    allow_micro_far_floor: bool,
) {
    let unit_tree = build(1.0);
    let unit_set = realize_tree(&unit_tree).expect("unit baseline realizes");
    let unit_facts = solid_set_facts(&unit_set);
    let unit_topo = topology_vector(&unit_facts);
    assert_normalized_close(
        label,
        &unit_facts,
        has_exact_tables(&unit_set),
        unit_vol,
        unit_area,
        unit_bbox,
        Some(unit_topo),
        1.0,
        RigidMode::Id,
        TIGHT_REL_TOL,
    );

    let modes = [
        RigidMode::Id,
        RigidMode::Far,
        RigidMode::Far1e4,
        RigidMode::FarRot,
        RigidMode::Far1e4Rot,
    ];
    let mut errs = Vec::new();
    for s in SCALES {
        let scaled_base = build(s);
        for mode in modes {
            let tree = apply_rigid(&scaled_base, mode);
            let res = realize_tree(&tree);
            let (facts, exact_available) = match res {
                Ok(set) => (solid_set_facts(&set), has_exact_tables(&set)),
                Err(e) => {
                    errs.push(format!(
                        "{label} (s={s:e}, {}): REFUSED {e:?}",
                        mode.label()
                    ));
                    continue;
                }
            };
            let tol = mode.effective_tol(s, allow_micro_far_floor);
            let v_hat = facts.volume / (s * s * s);
            let a_hat = facts.area / (s * s);
            let v_rel = (v_hat - unit_vol).abs() / unit_vol.abs().max(1.0);
            let a_rel = (a_hat - unit_area).abs() / unit_area.abs().max(1.0);
            let topo_ok = topology_vector(&facts) == unit_topo;
            let mut bbox_err = 0.0_f64;
            if let (Some(ubox), false) = (unit_bbox, mode.has_rot()) {
                let shift = mode.shift();
                for end in 0..2 {
                    for k in 0..3 {
                        let got = (facts.bbox[end][k] - shift[k]) / s;
                        let exp = ubox[end][k];
                        bbox_err = bbox_err.max((got - exp).abs() / exp.abs().max(1.0));
                    }
                }
            }
            if !exact_available
                || !facts.valid
                || facts.open_edges != 0
                || facts.nonmanifold_edges != 0
                || v_rel > tol
                || a_rel > tol
                || bbox_err > tol
                || !topo_ok
            {
                errs.push(format!(
                    "{label} (s={s:e}, {}): exact={} valid={} v_rel={v_rel:.3e} a_rel={a_rel:.3e} bbox_rel={bbox_err:.3e} topo_ok={topo_ok} (tol={tol:.1e})",
                    mode.label(),
                    exact_available,
                    facts.valid,
                ));
            }
        }
    }
    assert!(errs.is_empty(), "failures:\n{}", errs.join("\n"));
}

#[test]
fn primitives_scale_and_far_translation_invariance() {
    let mut all_errs = Vec::new();
    let mut run = |label: &str,
                   build: &dyn Fn(f64) -> TreeNode,
                   v: f64,
                   a: f64,
                   bb: [[f64; 3]; 2]| {
        let unit_tree = build(1.0);
        let unit_set = realize_tree(&unit_tree).expect("unit baseline realizes");
        let unit_facts = solid_set_facts(&unit_set);
        let unit_topo = topology_vector(&unit_facts);
        for s in SCALES {
            let scaled_base = build(s);
            for mode in [
                RigidMode::Id,
                RigidMode::Far,
                RigidMode::Far1e4,
                RigidMode::FarRot,
                RigidMode::Far1e4Rot,
            ] {
                let tree = apply_rigid(&scaled_base, mode);
                let set = realize_tree(&tree).expect("primitive realizes");
                let facts = solid_set_facts(&set);
                let tol = mode.effective_tol(s, true);
                let v_rel = (facts.volume / (s * s * s) - v).abs() / v;
                let a_rel = (facts.area / (s * s) - a).abs() / a;
                let topo_ok = topology_vector(&facts) == unit_topo;
                let mut bbox_err = 0.0_f64;
                if !mode.has_rot() {
                    let shift = mode.shift();
                    for end in 0..2 {
                        for k in 0..3 {
                            let got = (facts.bbox[end][k] - shift[k]) / s;
                            bbox_err =
                                bbox_err.max((got - bb[end][k]).abs() / bb[end][k].abs().max(1.0));
                        }
                    }
                }
                if !has_exact_tables(&set)
                    || !facts.valid
                    || v_rel > tol
                    || a_rel > tol
                    || bbox_err > tol
                    || !topo_ok
                {
                    all_errs.push(format!(
                        "{label} (s={s:e}, {}): v_rel={v_rel:.3e} a_rel={a_rel:.3e} bbox_rel={bbox_err:.3e} topo_ok={topo_ok} (tol={tol:.1e})",
                        mode.label()
                    ));
                }
            }
        }
    };

    run(
        "box_10_20_30",
        &|s| box_part(10.0 * s, 20.0 * s, 30.0 * s, 0.0, 0.0, 0.0),
        6000.0,
        2200.0,
        [[-5.0, -10.0, -15.0], [5.0, 10.0, 15.0]],
    );
    run(
        "cylinder_r5_h12",
        &|s| {
            part_at(
                SolidSpec::Cylinder {
                    radius: 5.0 * s,
                    height: 12.0 * s,
                    axis: "z".to_string(),
                },
                0.0,
                0.0,
                0.0,
            )
        },
        300.0 * PI,
        170.0 * PI,
        [[-5.0, -5.0, -6.0], [5.0, 5.0, 6.0]],
    );
    run(
        "sphere_r5",
        &|s| part_at(SolidSpec::Sphere { radius: 5.0 * s }, 0.0, 0.0, 0.0),
        (500.0 / 3.0) * PI,
        100.0 * PI,
        [[-5.0, -5.0, -5.0], [5.0, 5.0, 5.0]],
    );
    run(
        "torus_R10_r3",
        &|s| {
            part_at(
                SolidSpec::Torus {
                    major: 10.0 * s,
                    minor: 3.0 * s,
                },
                0.0,
                0.0,
                0.0,
            )
        },
        180.0 * PI * PI,
        120.0 * PI * PI,
        [[-13.0, -13.0, -3.0], [13.0, 13.0, 3.0]],
    );
    assert!(all_errs.is_empty(), "failures:\n{}", all_errs.join("\n"));
}

#[test]
fn part_spec_uniform_scale_field_invariance() {
    let unit_vol = (500.0 / 3.0) * PI;
    let unit_area = 100.0 * PI;
    let unit_bbox = Some([[-5.0, -5.0, -5.0], [5.0, 5.0, 5.0]]);
    for s in SCALES {
        for mode in [
            RigidMode::Id,
            RigidMode::Far,
            RigidMode::Far1e4,
            RigidMode::Far1e4Rot,
        ] {
            let tree = apply_rigid(
                &part_scaled(SolidSpec::Sphere { radius: 5.0 }, 0.0, 0.0, 0.0, s),
                mode,
            );
            let set = realize_tree(&tree).expect("PartSpec.scale sphere realizes");
            let facts = solid_set_facts(&set);
            let tol = mode.effective_tol(s, true);
            assert_normalized_close(
                "sphere_part_spec_scale",
                &facts,
                has_exact_tables(&set),
                unit_vol,
                unit_area,
                unit_bbox,
                None,
                s,
                mode,
                tol,
            );
        }
    }
}

#[test]
fn known_kernel_bug_micro_sphere_at_far_1e4_misclassified_as_plane() {
    let unit_vol = (500.0 / 3.0) * PI;
    let unit_area = 100.0 * PI;
    let unit_bbox = Some([[-5.0, -5.0, -5.0], [5.0, 5.0, 5.0]]);
    let s = 1.0e-3; // H-3: test micro scale factor
    for tree in [
        apply_rigid(
            &part_at(SolidSpec::Sphere { radius: 5.0 * s }, 0.0, 0.0, 0.0),
            RigidMode::Far1e4,
        ),
        apply_rigid(
            &part_scaled(SolidSpec::Sphere { radius: 5.0 }, 0.0, 0.0, 0.0, s),
            RigidMode::Far1e4,
        ),
    ] {
        let set = realize_tree(&tree).expect("micro sphere realizes");
        let facts = solid_set_facts(&set);
        assert_normalized_close(
            "micro_sphere_far_1e4",
            &facts,
            has_exact_tables(&set),
            unit_vol,
            unit_area,
            unit_bbox,
            None,
            s,
            RigidMode::Far1e4,
            MICRO_FAR_REL_TOL,
        );
    }
}

#[test]
fn known_kernel_bug_micro_fillet_at_far_result_table_scale_ref() {
    let (ap, bp, cp, r) = (8.0_f64, 6.0_f64, 4.0_f64, 1.0_f64);
    let flat_area = 2.0 * (ap * bp + bp * cp + cp * ap);
    let fillet_vol =
        ap * bp * cp + r * flat_area + PI * r * r * (ap + bp + cp) + (4.0 / 3.0) * PI * r * r * r;
    let fillet_area = flat_area + 2.0 * PI * r * (ap + bp + cp) + 4.0 * PI * r * r;
    let unit_topo = topology_vector(&solid_set_facts(
        &realize_tree(&build_rounded_box(1.0)).expect("unit"),
    ));
    let s = 1.0e-3; // H-3: test micro scale factor
    let base = build_rounded_box(s);
    for mode in [RigidMode::Far, RigidMode::Far1e4] {
        let set = realize_tree(&apply_rigid(&base, mode)).expect("micro fillet");
        let facts = solid_set_facts(&set);
        assert_normalized_close(
            "micro_fillet_far",
            &facts,
            has_exact_tables(&set),
            fillet_vol,
            fillet_area,
            Some([[-5.0, -4.0, -3.0], [5.0, 4.0, 3.0]]),
            Some(unit_topo),
            s,
            mode,
            MICRO_FAR_REL_TOL,
        );
    }
}

#[test]
fn boolean_fillet_shell_scale_invariance() {
    // Box(10, 10, 6) - Cyl(2, 10): V = 600 - 24*pi, A = 440 + 16*pi.
    check_archetype_across_strata(
        "box_cylinder_cut",
        |s| {
            let bx = box_part(10.0 * s, 10.0 * s, 6.0 * s, 0.0, 0.0, 0.0);
            let cyl = part_at(
                SolidSpec::Cylinder {
                    radius: 2.0 * s,
                    height: 10.0 * s,
                    axis: "z".to_string(),
                },
                0.0,
                0.0,
                0.0,
            );
            bool_op(ModeValue::Subtract, bx, cyl)
        },
        600.0 - 24.0 * PI,
        440.0 + 16.0 * PI,
        Some([[-5.0, -5.0, -3.0], [5.0, 5.0, 3.0]]),
        true,
    );

    // Rounded box all-12 fillet r=1 on 10x8x6:
    // At s = 10^-3 + FAR/FAR_1E4, ResultTable's world max|coord| scale_ref
    // misclassifies micro fillet arcs as planes (covered by the ignored bug test below).
    let (ap, bp, cp, r) = (8.0_f64, 6.0_f64, 4.0_f64, 1.0_f64);
    let flat_area = 2.0 * (ap * bp + bp * cp + cp * ap);
    let fillet_vol =
        ap * bp * cp + r * flat_area + PI * r * r * (ap + bp + cp) + (4.0 / 3.0) * PI * r * r * r;
    let fillet_area = flat_area + 2.0 * PI * r * (ap + bp + cp) + 4.0 * PI * r * r;
    let rounded_unit = build_rounded_box(1.0);
    let rounded_unit_facts = solid_set_facts(&realize_tree(&rounded_unit).expect("unit rounded"));
    let rounded_unit_topo = topology_vector(&rounded_unit_facts);
    for s in SCALES {
        let base = build_rounded_box(s);
        for mode in [
            RigidMode::Id,
            RigidMode::Far,
            RigidMode::Far1e4,
            RigidMode::FarRot,
            RigidMode::Far1e4Rot,
        ] {
            let tree = apply_rigid(&base, mode);
            let set = realize_tree(&tree).expect("rounded box realizes");
            let facts = solid_set_facts(&set);
            let tol = mode.effective_tol(s, true);
            assert_normalized_close(
                "rounded_box_all12",
                &facts,
                has_exact_tables(&set),
                fillet_vol,
                fillet_area,
                Some([[-5.0, -4.0, -3.0], [5.0, 4.0, 3.0]]),
                Some(rounded_unit_topo),
                s,
                mode,
                tol,
            );
        }
    }

    // Open-top inward shell t=-1 on 10x8x6.
    check_archetype_across_strata(
        "shelled_box_open_top",
        |s| build_shelled_box(s, true),
        240.0,
        516.0,
        Some([[-5.0, -4.0, -3.0], [5.0, 4.0, 3.0]]),
        true,
    );

    // Closed global miter shell t=-1 on 10x8x6.
    check_archetype_across_strata(
        "shelled_box_closed",
        |s| build_shelled_box(s, false),
        288.0,
        584.0,
        Some([[-5.0, -4.0, -3.0], [5.0, 4.0, 3.0]]),
        true,
    );
}

#[test]
fn thin_wall_cut_preserves_1e_minus_6_feature_at_micro_scale() {
    // s * 10 x s * 10 x s * 6 block minus centered s * (10 - 2*wall) x s * 8 x s * 10 slot,
    // leaving two walls of thickness t = s * 10^-3 (at s = 10^-3, wall thickness is 10^-6).
    let wall = 1.0e-3_f64; // H-3: dimensionless wall thickness ratio per unit span
    let slot_len = 10.0 - 2.0 * wall;
    let unit_vol = (10.0 * 10.0 - slot_len * 8.0) * 6.0;
    let unit_area = 2.0 * (10.0 * 10.0 - slot_len * 8.0)
        + 2.0 * (10.0 + 10.0) * 6.0
        + 2.0 * (slot_len + 8.0) * 6.0;
    check_archetype_across_strata(
        "thin_wall_box_cut",
        |s| {
            let outer = box_part(10.0 * s, 10.0 * s, 6.0 * s, 0.0, 0.0, 0.0);
            let inner = box_part(slot_len * s, 8.0 * s, 10.0 * s, 0.0, 0.0, 0.0);
            bool_op(ModeValue::Subtract, outer, inner)
        },
        unit_vol,
        unit_area,
        Some([[-5.0, -5.0, -3.0], [5.0, 5.0, 3.0]]),
        true,
    );

    // Cylindrical thin wall: Box(10s, 10s, 6s) minus Cylinder(r = (5 - wall)s, h = 10s).
    // Minimum wall thickness at axis intersections is s * 10^-3 (10^-6 at s = 10^-3).
    // At s = 1.0 with far_rot (||T|| ~ 4.35e3), rotating and shifting the 32-gon cylinder
    // across a 10^-3 wall gap introduces ~1.4e-12 f64 input-coordinate rounding in the
    // cylinder-plane intersection integral; ID and all other scales/modes stay <= 10^-12 / 10^-8.
    let rc = 5.0 - wall;
    let cyl_unit_vol = 600.0 - PI * rc * rc * 6.0;
    let cyl_unit_area = 2.0 * (100.0 - PI * rc * rc) + 240.0 + 2.0 * PI * rc * 6.0;
    let cyl_unit_tree = {
        let outer = box_part(10.0, 10.0, 6.0, 0.0, 0.0, 0.0);
        let hole = part_at(
            SolidSpec::Cylinder {
                radius: rc,
                height: 10.0,
                axis: "z".to_string(),
            },
            0.0,
            0.0,
            0.0,
        );
        bool_op(ModeValue::Subtract, outer, hole)
    };
    let cyl_unit_topo = topology_vector(&solid_set_facts(
        &realize_tree(&cyl_unit_tree).expect("unit cyl thin wall"),
    ));
    for s in SCALES {
        let outer = box_part(10.0 * s, 10.0 * s, 6.0 * s, 0.0, 0.0, 0.0);
        let hole = part_at(
            SolidSpec::Cylinder {
                radius: rc * s,
                height: 10.0 * s,
                axis: "z".to_string(),
            },
            0.0,
            0.0,
            0.0,
        );
        let base = bool_op(ModeValue::Subtract, outer, hole);
        for mode in [
            RigidMode::Id,
            RigidMode::Far,
            RigidMode::Far1e4,
            RigidMode::FarRot,
            RigidMode::Far1e4Rot,
        ] {
            let tree = apply_rigid(&base, mode);
            let set = realize_tree(&tree).expect("thin_wall_cyl_cut realizes");
            let facts = solid_set_facts(&set);
            let mut tol = mode.effective_tol(s, true);
            if s == 1.0 && mode == RigidMode::FarRot {
                // `ulp(FAR) / wall` input placement rounding across the micro wall yields 1.40e-12.
                tol = 5.0e-12;
            }
            assert_normalized_close(
                "thin_wall_cyl_cut",
                &facts,
                has_exact_tables(&set),
                cyl_unit_vol,
                cyl_unit_area,
                Some([[-5.0, -5.0, -3.0], [5.0, 5.0, 3.0]]),
                Some(cyl_unit_topo),
                s,
                mode,
                tol,
            );
        }
    }
}

#[test]
fn exact_at_and_scale_of_feature_resolution_across_scales_and_far() {
    // Behavioral test of exact_at / scale_of scaling without touching private modules:
    // A thin slab of thickness `gap = gap_rel * s` added beside a `s * 1` cube:
    // - At s = 10^-3, gap = 10^-6 (1000x larger than exact_at ~ 10^-12 at origin, and
    //   still >> ArithmeticBound(~3e-12) at FAR_1E4). Must stay distinct and exact!
    // - At s = 1.0 at FAR_1E4, a 10^-6 absolute gap must NOT be swallowed by
    //   10^-9 * ||FAR_1E4|| = 1.5e-5 (proving exact_at uses local span + ArithmeticBound).
    // - At s = 10^3, gap = 1.0 (10^6x larger than exact_at ~ 10^-6) stays exact.
    let cases: [(&str, f64, f64, RigidMode, f64); 5] = [
        (
            "micro_origin_1e-6_slab",
            1.0e-3, // H-3: test micro scale factor
            1.0e-3, // H-3: dimensionless gap/span ratio
            RigidMode::Id,
            TIGHT_REL_TOL,
        ),
        (
            "micro_far1e4_1e-6_slab",
            1.0e-3, // H-3: test micro scale factor
            1.0e-3, // H-3: dimensionless gap/span ratio
            RigidMode::Far1e4,
            MICRO_FAR_REL_TOL,
        ),
        (
            "unit_far1e4_1e-6_slab",
            1.0,
            1.0e-6, // H-3: dimensionless gap/span ratio
            RigidMode::Far1e4,
            TIGHT_REL_TOL,
        ),
        (
            "unit_far1e4_rot_1e-6_slab",
            1.0,
            1.0e-6, // H-3: dimensionless gap/span ratio
            RigidMode::Far1e4Rot,
            TIGHT_REL_TOL,
        ),
        (
            "macro_far1e4_1e0_slab",
            1.0e3,
            1.0e-3, // H-3: dimensionless gap/span ratio
            RigidMode::Far1e4,
            TIGHT_REL_TOL,
        ),
    ];

    for (name, s, gap_rel, mode, tol) in cases {
        let gap = gap_rel * s;
        // Cube [0, s]^3 plus separate thin slab [s + gap, s + 2*gap] x [0, s]^2.
        let cube = box_part(s, s, s, 0.5 * s, 0.5 * s, 0.5 * s);
        let slab = box_part(gap, s, s, s + 1.5 * gap, 0.5 * s, 0.5 * s);
        let tree = apply_rigid(&bool_op(ModeValue::Add, cube, slab), mode);
        let set = realize_tree(&tree).unwrap_or_else(|e| panic!("{name}: refused ({e:?})"));
        let facts = solid_set_facts(&set);
        let unit_vol = 1.0 + gap_rel;
        let unit_area = 6.0 + (2.0 + 4.0 * gap_rel);
        assert_normalized_close(
            name,
            &facts,
            has_exact_tables(&set),
            unit_vol,
            unit_area,
            None,
            None,
            s,
            mode,
            tol,
        );
        assert_eq!(
            facts.shells, 2,
            "{name}: micro gap must NOT snap together (expected 2 shells, got {})",
            facts.shells
        );
    }

    // Conversely, a sub-exact gap `10^-11 * s` at origin (below exact_at = 10^-9 * s)
    // is inside ExactBand and merges coplanarly into 1 shell (no sliver explosion).
    for s in SCALES {
        let sub_gap = 1.0e-11 * s; // H-3: dimensionless sub-exact ratio below 10^-9
        let a = box_part(s, s, s, 0.5 * s, 0.5 * s, 0.5 * s);
        let b = box_part(s, s, s, 1.5 * s - sub_gap, 0.5 * s, 0.5 * s);
        let tree = bool_op(ModeValue::Add, a, b);
        let set = realize_tree(&tree).expect("sub-exact overlap realizes");
        let facts = solid_set_facts(&set);
        assert!(has_exact_tables(&set) && facts.valid);
        let v_hat = facts.volume / (s * s * s);
        assert!(
            (v_hat - 2.0).abs() < 1.0e-10, // H-3: dimensionless normalized test check
            "s={s:e}: sub-exact overlap volume {v_hat} != 2.0"
        );
    }
}

fn glb_mesh_volume_and_closedness(mesh: &GlbMesh) -> (f64, bool, usize) {
    let n_verts = mesh.positions.len() / 3;
    let pts: Vec<[f64; 3]> = mesh
        .positions
        .chunks_exact(3)
        .map(|c| [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])])
        .collect();
    // Anchor at first vertex so signed-tetrahedron sum avoids large translation cancellation.
    let anchor = pts[0];
    let mut vol6 = 0.0_f64;
    let mut directed_edges: HashMap<(u32, u32), usize> = HashMap::new();
    let mut degenerate_tris = 0usize;
    for tri in mesh.indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0], tri[1], tri[2]);
        assert!((i0 as usize) < n_verts && (i1 as usize) < n_verts && (i2 as usize) < n_verts);
        let a = [
            pts[i0 as usize][0] - anchor[0],
            pts[i0 as usize][1] - anchor[1],
            pts[i0 as usize][2] - anchor[2],
        ];
        let b = [
            pts[i1 as usize][0] - anchor[0],
            pts[i1 as usize][1] - anchor[1],
            pts[i1 as usize][2] - anchor[2],
        ];
        let c = [
            pts[i2 as usize][0] - anchor[0],
            pts[i2 as usize][1] - anchor[1],
            pts[i2 as usize][2] - anchor[2],
        ];
        vol6 += a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cr = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        if cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2] == 0.0 {
            degenerate_tris += 1;
        }
        *directed_edges.entry((i0, i1)).or_insert(0) += 1;
        *directed_edges.entry((i1, i2)).or_insert(0) += 1;
        *directed_edges.entry((i2, i0)).or_insert(0) += 1;
    }
    let closed = !directed_edges.is_empty()
        && directed_edges
            .iter()
            .all(|(&(u, v), &cnt)| cnt == 1 && directed_edges.get(&(v, u)) == Some(&1));
    (vol6 / 6.0, closed, degenerate_tris)
}

#[derive(Debug, PartialEq, Eq)]
enum MeshQuantizationStatus {
    Healthy,
    F32CoordUlpDegraded,
    DeflectionUnscaled,
}

fn probe_f32_mesh_quantization(tree: &TreeNode) -> (MeshQuantizationStatus, f64, f64, f64) {
    let set = realize_tree(tree).expect("probe tree realizes");
    let facts = solid_set_facts(&set);
    assert!(
        has_exact_tables(&set),
        "probe requires exact ResultTable facts"
    );
    let v_f64 = facts.volume;
    let [lo, hi] = facts.bbox;
    let span = (hi[0] - lo[0])
        .max(hi[1] - lo[1])
        .max(hi[2] - lo[2])
        .max(1.0e-12); // H-3: non-zero span floor for dimensionless ratio
    let coord_mag = lo
        .iter()
        .chain(hi.iter())
        .fold(0.0_f64, |m, c| m.max(c.abs()));
    let f32_ulp = coord_mag * f64::from(f32::EPSILON);

    let scaled_deflection = (5.0e-4 * span).clamp(1.0e-7, 0.02); // H-3: scale-aware deflection clamped to [10^-7, 0.02]
    let (mesh_default, _) = realized_to_glb_mesh_with_tol(set.members()[0].realized(), Some(0.02))
        .expect("default GLB mesh");
    let (mesh_scaled, _) =
        realized_to_glb_mesh_with_tol(set.members()[0].realized(), Some(scaled_deflection))
            .expect("scaled GLB mesh");

    let (v_def, closed_def, _) = glb_mesh_volume_and_closedness(&mesh_default);
    let (v_scl, closed_scl, _) = glb_mesh_volume_and_closedness(&mesh_scaled);
    let rel_def = (v_def - v_f64).abs() / v_f64.abs().max(1.0e-30); // H-3: nonzero denominator guard
    let rel_scl = (v_scl - v_f64).abs() / v_f64.abs().max(1.0e-30); // H-3: nonzero denominator guard

    let status = if f32_ulp >= F32_ULP_SPAN_RATIO * span {
        MeshQuantizationStatus::F32CoordUlpDegraded
    } else if (!closed_def || rel_def > 2.0e-2) && closed_scl && rel_scl <= 2.0e-2 {
        MeshQuantizationStatus::DeflectionUnscaled
    } else if closed_scl && rel_scl <= 2.0e-2 {
        MeshQuantizationStatus::Healthy
    } else {
        MeshQuantizationStatus::F32CoordUlpDegraded
    };
    (status, v_f64, rel_def, rel_scl)
}

#[test]
fn f32_glb_quantization_diagnosed_separately_from_f64_exact_facts() {
    let unit_sphere = part_at(SolidSpec::Sphere { radius: 5.0 }, 0.0, 0.0, 0.0);
    let (status_unit, v_unit, _, rel_scl_unit) = probe_f32_mesh_quantization(&unit_sphere);
    assert_eq!(status_unit, MeshQuantizationStatus::Healthy);
    assert!(rel_scl_unit <= 2.0e-2);
    assert!(((v_unit / ((500.0 / 3.0) * PI)) - 1.0).abs() <= TIGHT_REL_TOL);

    // At micro scale (10^-3) at origin: span = 0.01, so fixed deflection=0.02 is 2x the diameter
    // (DeflectionUnscaled), whereas scale-aware deflection=5e-6 is Healthy, and
    // f64 ResultTable volume remains exact to 10^-12.
    let micro_sphere = part_at(SolidSpec::Sphere { radius: 5.0e-3 }, 0.0, 0.0, 0.0);
    let (status_micro, v_micro, rel_def_micro, rel_scl_micro) =
        probe_f32_mesh_quantization(&micro_sphere);
    assert!(
        ((v_micro / (1.0e-9 * (500.0 / 3.0) * PI)) - 1.0).abs() <= TIGHT_REL_TOL, // H-3: unit-normalized test assertion
        "f64 ResultTable volume must remain exact at micro scale"
    );
    assert!(
        rel_scl_micro <= 2.0e-2,
        "scale-aware GLB deflection must match f64 volume within 2e-2 (got {rel_scl_micro:.3e})"
    );
    assert!(
        matches!(
            status_micro,
            MeshQuantizationStatus::DeflectionUnscaled | MeshQuantizationStatus::Healthy
        ),
        "unexpected status at micro origin: {status_micro:?} (rel_def={rel_def_micro:.3e}, rel_scl={rel_scl_micro:.3e})"
    );

    // At micro scale (10^-3) placed at FAR_1E4: f32_ulp = 1.5e4 * 1.19e-7 ~ 1.8e-3 >= 10^-3 * span.
    // The f32 GLB vertices quantize into degenerate/collapsed triangles, while f64
    // ResultTable exact_volume_and_area() on a torus stays accurate within <= 10^-8.
    let micro_far_torus = apply_rigid(
        &part_at(
            SolidSpec::Torus {
                major: 10.0e-3,
                minor: 3.0e-3,
            },
            0.0,
            0.0,
            0.0,
        ),
        RigidMode::Far1e4,
    );
    let (status_far, v_far, _, _) = probe_f32_mesh_quantization(&micro_far_torus);
    assert_eq!(status_far, MeshQuantizationStatus::F32CoordUlpDegraded);
    assert!(
        ((v_far / (1.0e-9 * 180.0 * PI * PI)) - 1.0).abs() <= MICRO_FAR_REL_TOL, // H-3: unit-normalized test assertion
        "f64 ResultTable volume must remain exact even when f32 GLB ULP collapses at FAR_1E4"
    );
}
