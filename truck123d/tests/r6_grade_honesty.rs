//! Wave 3C (T1.6 — Authority A7 & Audit F19): Refusal Subjects, Stage
//! Checkers & Grade Honesty Accounting.
//!
//! Covers:
//! 1. `stage()` non-dummy verdict checking (verifies stage obligations, policy
//!    grades under `CertifiedMinimum` vs `SnappedAllowed`, and `LOOK_TRACE=1`
//!    refusal on malformed stage artifacts).
//! 2. `Proposition` attribution (`BoundaryManifold`, `SolidAdmissible`,
//!    `SolidConstructed`) across stages, including R6 `AssemblyNonManifold`
//!    distinguishing `BoundaryManifold` (P1) vs upstream inconclusive `P2`
//!    (`SolidAdmissible`).
//! 3. `Realized::eq` structural compatibility (`ff28ace6`) paired with
//!    `same_geometry_and_grade` and honest grade accessors.
//! 4. `shell_rewrite` build-first preservation with `ConstructionGrade`
//!    downgrade and `StageOutput` / witness residuals on
//!    `curved_wall_planar_fallback` and uncertified stars.
//! 5. `nassemble` post-repair `Snapped { eta }` accounting and zero-area
//!    face-collapse refusal typed with `Proposition::BoundaryManifold`.

use std::sync::Mutex;

use truck_epistemics::realize::{
    Cause, ClaimVerdict, Evidence, NodeId, Proposition, Reason, RefusalKind, Stage, Violation,
    stage_run,
};
use truck_epistemics::{
    P2Grade, P2GradeRequirement, PerProperty, Policy, Requirement, with_construction_policy,
};
use truck_shapeops::boolean::boolfn::Signature;
use truck_shapeops::boolean::nary::{
    CarrierClass, ConstructionGrade, LeafBoundary, LeafFaceInput, RationalNet,
};
use truck_shapeops::boolean::nassemble::probe_repair_grade_and_collapse_honesty;
use truck_shapeops::boolean::result_table::ResultTable;
use truck_shapeops::boolean::select::{Fragment, FragmentSignature, Fragments, Signatures};
use truck_shapeops::boolean::shell_rewrite::shell_result_table_stage;
use truck123d::ModeValue;
use truck123d::bd_bridge::{BooleanNode, PartSpec, ShellRewriteNode, SolidSpec, TreeNode};
use truck123d::realize::query::solid_set_accuracy;
use truck123d::realize::{
    Backing, Realized, realize_tree, solid_set_facts, verify_r6_assembly_attribution,
    verify_realized_through_stage,
};

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct EnvGuard {
    key: &'static str,
    prev: Option<std::ffi::OsString>,
}

impl EnvGuard {
    fn set(key: &'static str, val: &str) -> Self {
        let prev = std::env::var_os(key);
        // SAFETY: serialized by `ENV_LOCK` across tests in this integration file.
        unsafe { std::env::set_var(key, val) };
        Self { key, prev }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match self.prev.take() {
            // SAFETY: serialized by `ENV_LOCK` across tests in this integration file.
            Some(v) => unsafe { std::env::set_var(self.key, v) },
            // SAFETY: serialized by `ENV_LOCK` across tests in this integration file.
            None => unsafe { std::env::remove_var(self.key) },
        }
    }
}

fn box_part(length: f64, width: f64, height: f64, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid: SolidSpec::Box {
                length,
                width,
                height,
            },
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

fn boolean_node(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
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

fn certified_minimum_policy() -> Policy {
    Policy::new(
        0.1,
        0.1,
        0.1,
        PerProperty {
            p1: Requirement::Required,
            p2: Requirement::Required,
            p3: Requirement::Required,
            p4: Requirement::Reported,
            p5: Requirement::Required,
        },
        P2GradeRequirement::CertifiedMinimum,
    )
    .expect("valid CertifiedMinimum policy")
}

#[test]
fn stage_checker_enforces_grades_and_obligations_without_dropping_build_first() {
    let _lock = ENV_LOCK.lock().expect("env lock");
    let _trace = EnvGuard::set("LOOK_TRACE", "1");

    let union = boolean_node(
        ModeValue::Add,
        box_part(2.0, 2.0, 2.0, 0.0, 0.0, 0.0),
        box_part(2.0, 2.0, 2.0, 1.0, 0.0, 0.0),
    );
    let set = realize_tree(&union).expect("clean union realizes with stage checkers active");
    let facts = solid_set_facts(&set);
    assert!((facts.volume - 12.0).abs() < 1.0e-8, "vol={}", facts.volume);

    let node = NodeId::new([1u8; 32]);
    let base_realized = set.members()[0].realized().clone();

    // 1. A witness-only Realized with no assembled boundary must be disproven by
    //    `stage()`, proving `stage()` is no longer a dummy `Proven(())` closure.
    let missing_asm = Realized::from_witness(0xdead_beef);
    let refusal = verify_realized_through_stage(&node, missing_asm)
        .expect_err("stage() must refuse Realized with no assembled boundary under LOOK_TRACE=1");
    assert_eq!(refusal.stage(), Stage::R6);
    assert_eq!(refusal.backing(), Backing::Disproven);
    assert_eq!(refusal.kind(), RefusalKind::AssemblyNonManifold);
    assert_eq!(refusal.subject(), Proposition::BoundaryManifold);

    // 2. Downgraded Snapped/FloatDecided grades pass under SnappedAllowed
    //    (build-first preserved), but refuse honestly under CertifiedMinimum.
    let mut snapped_grade = ConstructionGrade::CERTIFIED;
    snapped_grade.join(&P2Grade::Snapped { eta: 2.0e-4 }, 2.0e-4);
    let snapped = base_realized
        .clone()
        .with_construction_grade(&snapped_grade);

    assert!(
        verify_realized_through_stage(&node, snapped.clone()).is_ok(),
        "SnappedAllowed must preserve build-first"
    );

    let strict = certified_minimum_policy();
    let strict_refusal =
        with_construction_policy(strict, || verify_realized_through_stage(&node, snapped))
            .expect_err("CertifiedMinimum must refuse Snapped Realized");
    assert_eq!(strict_refusal.stage(), Stage::R6);
    assert_eq!(strict_refusal.backing(), Backing::Inconclusive);
    assert_eq!(strict_refusal.kind(), RefusalKind::Conditioning);
    assert_eq!(strict_refusal.subject(), Proposition::SolidAdmissible);
}

#[test]
fn proposition_attribution_distinguishes_p1_boundary_p2_admissible_and_p3_constructed() {
    let node = NodeId::new([2u8; 32]);
    let cause_r6 = || Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R6-assemble".to_string()),
            predicate: Some("unpaired edge".to_string()),
            ..Evidence::default()
        },
        partial: None,
    };

    // Certified upstream -> R6 AssemblyNonManifold concerns candidate boundary (P1).
    let frags = Fragments::new(vec![Fragment::new(Signature::from_bits(&[true]))]);
    let sigs_cert = Signatures::new(vec![FragmentSignature::new(
        Signature::from_bits(&[false]),
        Signature::from_bits(&[true]),
    )]);
    let r6_p1 = verify_r6_assembly_attribution(&node, &frags, &sigs_cert, cause_r6())
        .expect_err("R6 refuses");
    assert_eq!(r6_p1.stage(), Stage::R6);
    assert_eq!(r6_p1.subject(), Proposition::BoundaryManifold);

    // Upstream inconclusive (FloatDecided or Snapped) -> R6 AssemblyNonManifold
    // is attributed to upstream P2 admissibility (`SolidAdmissible`).
    let mut float_grade = ConstructionGrade::CERTIFIED;
    float_grade.join(&P2Grade::FloatDecided, 0.0);
    let sigs_float = sigs_cert.clone().with_grade(float_grade);
    let r6_p2 = verify_r6_assembly_attribution(&node, &frags, &sigs_float, cause_r6())
        .expect_err("R6 refuses with upstream float grade");
    assert_eq!(r6_p2.stage(), Stage::R6);
    assert_eq!(r6_p2.subject(), Proposition::SolidAdmissible);

    let mut snapped_grade = ConstructionGrade::CERTIFIED;
    snapped_grade.join(&P2Grade::Snapped { eta: 1.0e-3 }, 1.0e-3);
    let sigs_snapped = sigs_cert.with_grade(snapped_grade);
    let r6_p2_snapped = verify_r6_assembly_attribution(&node, &frags, &sigs_snapped, cause_r6())
        .expect_err("R6 refuses with upstream snapped grade");
    assert_eq!(r6_p2_snapped.subject(), Proposition::SolidAdmissible);

    // NotBuilt refusals (R0 SkipMarker, R6 empty A - A) report SolidConstructed (P3).
    let skip_refusal = realize_tree(&TreeNode::SkipMarker {
        skip_marker: "unbuilt".to_string(),
    })
    .expect_err("SkipMarker refuses");
    assert_eq!(skip_refusal.backing(), Backing::NotBuilt);
    assert_eq!(skip_refusal.subject(), Proposition::SolidConstructed);

    let box_a = box_part(2.0, 2.0, 2.0, 0.0, 0.0, 0.0);
    let empty_refusal = realize_tree(&boolean_node(ModeValue::Subtract, box_a.clone(), box_a))
        .expect_err("A - A refuses as empty set");
    assert_eq!(empty_refusal.stage(), Stage::R6);
    assert_eq!(empty_refusal.backing(), Backing::NotBuilt);
    assert_eq!(empty_refusal.subject(), Proposition::SolidConstructed);

    // R4 upstream inconclusive stage refusal reports SolidAdmissible (P2).
    let r4_refusal = stage_run(
        Stage::R4,
        &node,
        &(),
        |_| {
            Err::<(), _>(Cause::Local {
                backing: Backing::Inconclusive,
                kind: RefusalKind::ClassificationParity,
                leaves: Vec::new(),
                evidence: Evidence::default(),
                partial: None,
            })
        },
        |_, _| ClaimVerdict::Proven(()),
    )
    .expect_err("R4 parity refuses");
    assert_eq!(r4_refusal.subject(), Proposition::SolidAdmissible);
}

#[test]
fn realized_eq_compat_and_same_geometry_and_grade_never_mistake_downgrades() {
    let set = realize_tree(&box_part(2.0, 2.0, 2.0, 0.0, 0.0, 0.0)).expect("box realizes");
    let certified = set.members()[0].realized().clone();

    let mut snapped_grade = ConstructionGrade::CERTIFIED;
    snapped_grade.join(&P2Grade::Snapped { eta: 5.0e-5 }, 5.0e-5);
    let snapped = certified.clone().with_construction_grade(&snapped_grade);

    let mut float_grade = ConstructionGrade::CERTIFIED;
    float_grade.join(&P2Grade::FloatDecided, 0.0);
    let float_decided = certified
        .clone()
        .with_construction_grade(&float_grade)
        .with_residuals(vec!["shell.uncertified_star:vertex=0".to_string()]);

    // Existing ff28ace6 structural PartialEq compatibility stays intact.
    assert_eq!(certified, snapped);
    assert_eq!(certified, float_decided);

    // Honest grade/proposition accessors distinguish Certified from downgrades.
    assert!(certified.is_certified());
    assert!(!snapped.is_certified());
    assert!(!float_decided.is_certified());
    assert_eq!(certified.construction_grade_label(), "certified");
    assert_eq!(snapped.construction_grade_label(), "snapped");
    assert_eq!(float_decided.construction_grade_label(), "float_decided");
    assert!(!certified.same_geometry_and_grade(&snapped));
    assert!(!certified.same_geometry_and_grade(&float_decided));
    assert!(!snapped.same_geometry_and_grade(&float_decided));
    assert!(certified.same_geometry_and_grade(&certified));
    assert!(certified.satisfies_grade_policy(&certified_minimum_policy()));
    assert!(!snapped.satisfies_grade_policy(&certified_minimum_policy()));
    assert!(!float_decided.satisfies_grade_policy(&certified_minimum_policy()));
}

#[test]
fn shell_rewrite_preserves_build_first_while_downgrading_grade_and_recording_residuals() {
    // 1. Planar box shelling through TreeNode::ShellRewrite stays Certified and
    //    reports `exact_planar` with zero fallback residuals.
    let box_shell = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(box_part(6.0, 6.0, 6.0, 0.0, 0.0, 0.0)),
            thickness: -0.5,
            opening_faces: Vec::new(),
            mode: Some("local".to_string()),
            placement: None,
            label: None,
            color: None,
        },
    };
    let box_set = realize_tree(&box_shell).expect("planar box local shell builds");
    let box_realized = box_set.members()[0].realized();
    assert!(box_realized.is_certified());
    assert!(box_realized.residuals().is_empty());
    let box_report = solid_set_accuracy(&box_set, Some(&box_shell), 0.05, None).expect("accuracy");
    assert_eq!(box_report.grade, "exact_planar");

    // 2. Curved carrier shelling on a closed 4-quarter cylinder ResultTable:
    //    every barrel patch is FaceCarrier::Cylinder, so local shelling emits
    //    planar fallback nets while preserving build-first, downgrading
    //    ConstructionGrade to FloatDecided, and recording explicit residuals.
    let r = 3.0_f64;
    let h = 4.0_f64;
    let hz = 0.5 * h;
    let mut cyl_verts = Vec::new();
    for z in [-hz, hz] {
        for k in 0..8 {
            let th = (k as f64) * std::f64::consts::FRAC_PI_4;
            cyl_verts.push([r * th.cos(), r * th.sin(), z]);
        }
    }
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let mut cyl_faces = Vec::new();
    cyl_faces.push(LeafFaceInput {
        loop_: (0..8).rev().collect(),
        carriers: vec![CarrierClass::Line; 8],
        holes: Vec::new(),
        hole_carriers: Vec::new(),
        net: None,
        outer_uv: Vec::new(),
        hole_uvs: Vec::new(),
        carrier_id: None,
        span_uv_domain: None,
    });
    cyl_faces.push(LeafFaceInput {
        loop_: (8..16).collect(),
        carriers: vec![CarrierClass::Line; 8],
        holes: Vec::new(),
        hole_carriers: Vec::new(),
        net: None,
        outer_uv: Vec::new(),
        hole_uvs: Vec::new(),
        carrier_id: None,
        span_uv_domain: None,
    });
    for q in 0..4 {
        let a0 = (q as f64) * std::f64::consts::FRAC_PI_2;
        let a2 = ((q + 1) as f64) * std::f64::consts::FRAC_PI_2;
        let am = 0.5 * (a0 + a2);
        let p0 = [r * a0.cos(), r * a0.sin()];
        let p2 = [r * a2.cos(), r * a2.sin()];
        let rm = r * std::f64::consts::SQRT_2;
        let p1 = [rm * am.cos(), rm * am.sin()];
        let net = RationalNet::from_parts(
            2,
            1,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![
                [p0[0], p0[1], -hz],
                [p1[0], p1[1], -hz],
                [p2[0], p2[1], -hz],
                [p0[0], p0[1], hz],
                [p1[0], p1[1], hz],
                [p2[0], p2[1], hz],
            ],
            vec![1.0, w, 1.0, 1.0, w, 1.0],
            vec![
                [0.0, 0.0],
                [0.5, 0.0],
                [1.0, 0.0],
                [1.0, 1.0],
                [0.5, 1.0],
                [0.0, 1.0],
            ],
        );
        let b0 = 2 * q;
        let b1 = 2 * q + 1;
        let b2 = (2 * q + 2) % 8;
        cyl_faces.push(LeafFaceInput {
            loop_: vec![b0, b1, b2, 8 + b2, 8 + b1, 8 + b0],
            carriers: vec![CarrierClass::Circle; 6],
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        });
    }
    let cyl_boundary =
        LeafBoundary::from_face_inputs(cyl_verts, cyl_faces).expect("cylinder boundary");
    let cyl_table = ResultTable::from_assembly(None, &cyl_boundary, &[]);
    let cyl_top_id = cyl_table
        .faces()
        .iter()
        .find(|f| f.centroid[2] > hz - 1.0e-3)
        .expect("top cap")
        .id;
    let cyl_stage = shell_result_table_stage(&cyl_table, -0.25, &[cyl_top_id])
        .expect("curved cylinder local shell preserves build-first");
    assert!(cyl_stage.grade.is_float_decided());
    assert!(!cyl_stage.is_certified());
    assert!(
        cyl_stage
            .residuals
            .iter()
            .any(|res| res.contains("curved_wall_planar_fallback")),
        "residuals must record curved_wall_planar_fallback: {:?}",
        cyl_stage.residuals
    );
    let (cyl_out_table, cyl_rep) = cyl_stage.value;
    assert_eq!(cyl_rep.curved_wall_fallbacks, 4);
    let cyl_realized = Realized::from_result_table(cyl_out_table)
        .with_construction_grade(&cyl_stage.grade)
        .with_residuals(cyl_stage.residuals);
    let node = NodeId::new([7u8; 32]);
    assert!(verify_realized_through_stage(&node, cyl_realized.clone()).is_ok());
    assert!(
        with_construction_policy(certified_minimum_policy(), || {
            verify_realized_through_stage(&node, cyl_realized)
        })
        .is_err(),
        "CertifiedMinimum must refuse downgraded curved-wall shell"
    );

    // 3. Uncertified vertex star on a valid 3-plane tetrahedron whose outward
    //    normals at vertex 0 are n0 ~ (+0.99, +0.10, -0.05), n1 ~ (-0.99, +0.10, -0.05),
    //    n2 ~ (0, -0.08, +0.997): `find_star_projection` fails on all candidates,
    //    while exact 3x3 plane intersection solves cleanly. Shelling builds
    //    first while recording `uncertified_star` and downgrading to FloatDecided.
    let verts = vec![
        [0.0, 0.0, 0.0],
        [0.956, -9.86, -0.792],
        [0.0, -10.0, -20.0],
        [-0.956, -9.86, -0.792],
    ];
    let make_planar_face = |lp: Vec<usize>| -> LeafFaceInput {
        let p00 = verts[lp[0]];
        let p10 = verts[lp[1]];
        let p01 = verts[lp[2]];
        let p11 = [
            p10[0] + p01[0] - p00[0],
            p10[1] + p01[1] - p00[1],
            p10[2] + p01[2] - p00[2],
        ];
        let net = RationalNet::from_parts(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![p00, p10, p01, p11],
            vec![1.0; 4],
            vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        );
        LeafFaceInput {
            loop_: lp,
            carriers: vec![CarrierClass::Line; 3],
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net,
            outer_uv: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        }
    };
    let boundary = LeafBoundary::from_face_inputs(
        verts.clone(),
        vec![
            make_planar_face(vec![0, 1, 2]),
            make_planar_face(vec![0, 2, 3]),
            make_planar_face(vec![0, 3, 1]),
            make_planar_face(vec![1, 3, 2]),
        ],
    )
    .expect("closed skewed tetrahedron");
    let table = ResultTable::from_assembly(None, &boundary, &[]);
    let stage_out =
        shell_result_table_stage(&table, 0.05, &[]).expect("skewed tetra shells build-first");
    let (_, ref rep) = stage_out.value;
    assert!(
        rep.stars_uncertified >= 1,
        "expected at least one uncertified star on skewed tetrahedron: {rep:?}"
    );
    assert!(stage_out.grade.is_float_decided());
    assert!(!stage_out.is_certified());
    assert!(
        stage_out
            .residuals
            .iter()
            .any(|r| r.contains("uncertified_star")),
        "residuals must record uncertified_star: {:?}",
        stage_out.residuals
    );
}

#[test]
fn nassemble_repair_keeps_snapped_grade_and_refuses_zero_area_collapse_with_p1() {
    let (ok_res, collapse_res) = probe_repair_grade_and_collapse_honesty();
    let realized = ok_res.expect("valid subtolerance repair builds");
    match realized.construction_grade().worst() {
        P2Grade::Snapped { eta } => assert!((*eta - 1.0e-3).abs() < 1.0e-12),
        other => panic!("expected Snapped grade after repair, got {other:?}"),
    }
    assert!((realized.construction_grade().max_eta() - 1.0e-3).abs() < 1.0e-12);

    let node = NodeId::new([9u8; 32]);
    let refusal = stage_run(
        Stage::R6,
        &node,
        &(),
        |_| collapse_res,
        |_, _| ClaimVerdict::Proven(()),
    )
    .expect_err("zero-area post-repair collapse must refuse");
    assert_eq!(refusal.stage(), Stage::R6);
    assert_eq!(refusal.backing(), Backing::Inconclusive);
    assert_eq!(refusal.kind(), RefusalKind::AssemblyNonManifold);
    assert_eq!(refusal.subject(), Proposition::BoundaryManifold);
    let _ = Violation {
        kind: RefusalKind::ClaimRefuted,
        detail: String::new(),
    };
    let _ = Reason {
        kind: RefusalKind::Conditioning,
        detail: String::new(),
    };
}
