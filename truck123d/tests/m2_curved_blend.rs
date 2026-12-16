//! M2 acceptance: rolling-ball blends along edges between curved faces.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use truck_epistemics::{
    P2GradeRequirement, PerProperty, Policy, Requirement, with_construction_policy,
};
use truck_shapeops::boolean::blend_curved::rewrite_curved_edge;
use truck_shapeops::boolean::blend_rewrite::{
    BlendKind, VariableBlendKind, rewrite_blend, rewrite_variable_blend,
};
use truck_shapeops::boolean::result_table::{
    EdgeCarrier, EdgeConvexity, EdgeHandle, FaceCarrier, ResultEdge, ResultTable,
};
use truck_shapeops::boolean::witness;
use truck123d::realize::{realize_tree, solid_set_facts};
use truck123d::{
    BlendHandleRow, BlendRewriteNode, BooleanNode, ModeValue, PartSpec, ProfileEdge, SolidSpec,
    SplineNet, TreeNode,
};

fn placed_part(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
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

fn cyl_node(r: f64, h: f64, axis: &str, x: f64, y: f64, z: f64) -> TreeNode {
    placed_part(
        SolidSpec::Cylinder {
            radius: r,
            height: h,
            axis: axis.to_string(),
        },
        x,
        y,
        z,
    )
}

fn sphere_node(r: f64) -> TreeNode {
    placed_part(SolidSpec::Sphere { radius: r }, 0.0, 0.0, 0.0)
}

fn bool_node(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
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

fn dump(label: &str, t: &ResultTable) {
    eprintln!("== {label}: {} faces", t.faces().len());
    for (i, f) in t.faces().iter().enumerate() {
        let net = match &f.carrier {
            FaceCarrier::Cylinder { net, .. }
            | FaceCarrier::Sphere { net, .. }
            | FaceCarrier::Cone { net, .. }
            | FaceCarrier::Torus { net, .. } => net.as_ref().map(|n| n.loop_uv().len()),
            FaceCarrier::Rational { net } => Some(net.loop_uv().len()),
            _ => None,
        };
        eprintln!(
            "  face {i} {} grp={:?} outer={} holes={} net_loop={net:?}",
            f.carrier.geom_type_name(),
            f.group_id.0 % 1000,
            f.outer.len(),
            f.holes.len()
        );
    }
    for e in t.logical_edges() {
        let kind = match &e.carrier {
            EdgeCarrier::Line { .. } => "line".to_string(),
            EdgeCarrier::Circle { radius, .. } => format!("circle r={radius:.4}"),
            EdgeCarrier::Polyline { points } => format!("poly n={}", points.len()),
        };
        eprintln!(
            "  edge {kind} periodic={} conv={:?} chain={} faces=({}, {}) segfaces={:?}",
            e.periodic,
            e.convexity,
            e.chain.len(),
            t.faces()[e.face_left].carrier.geom_type_name(),
            t.faces()[e.face_right].carrier.geom_type_name(),
            e.segment_faces
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
        );
    }
}

#[test]
#[ignore]
fn probe_curved_edge_tables() {
    let boss = bool_node(
        ModeValue::Add,
        sphere_node(5.0),
        cyl_node(2.0, 8.0, "z", 0.0, 0.0, 4.0),
    );
    let set = realize_tree(&boss).expect("sphere + boss");
    let t = set.members()[0].realized().result_table().expect("table");
    dump("sphere+boss", t);
    eprintln!("vol {:?}", t.exact_volume_and_area());

    let tee = bool_node(
        ModeValue::Add,
        cyl_node(3.0, 12.0, "y", 0.0, 0.0, 0.0),
        cyl_node(1.5, 6.0, "z", 0.0, 0.0, 3.0),
    );
    let set = realize_tree(&tee).expect("tee");
    let t = set.members()[0].realized().result_table().expect("table");
    dump("tee", t);
    eprintln!("vol {:?}", t.exact_volume_and_area());
}

fn detail(c: &truck_epistemics::realize::Cause) -> String {
    match c {
        truck_epistemics::realize::Cause::Local { evidence, .. } => {
            format!("{:?}", evidence.residual)
        }
        other => format!("{other:?}"),
    }
}

fn box_node(l: f64, w: f64, h: f64, x: f64, y: f64, z: f64) -> TreeNode {
    placed_part(
        SolidSpec::Box {
            length: l,
            width: w,
            height: h,
        },
        x,
        y,
        z,
    )
}

fn table_of(tree: &TreeNode) -> ResultTable {
    let set = realize_tree(tree).expect("realizes");
    set.members()[0]
        .realized()
        .result_table()
        .expect("table")
        .clone()
}

fn closed_edge(t: &ResultTable, pick: impl Fn(&ResultEdge) -> bool) -> EdgeHandle {
    t.logical_edges()
        .find(|e| e.periodic && pick(e))
        .expect("closed edge")
        .handle
}

/// The generic curved path reproduces the Step 3 closed-form torus fillet at
/// a boss root (plane-cylinder) where the analytic rim path is exact.
#[test]
fn generic_path_matches_the_boss_root_torus_closed_form() {
    let tree = bool_node(
        ModeValue::Add,
        box_node(12.0, 12.0, 4.0, 0.0, 0.0, 0.0),
        cyl_node(2.0, 6.0, "z", 0.0, 0.0, 3.0),
    );
    let t = table_of(&tree);
    let v_boss = 12.0 * 12.0 * 4.0 + PI * 4.0 * 4.0;
    let h = closed_edge(&t, |e| {
        matches!(e.carrier, EdgeCarrier::Circle { .. })
            && (e.carrier.center()[2] - 2.0).abs() < 1e-4
    });
    let r = 0.5;
    let (out, report) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: r })
        .unwrap_or_else(|e| panic!("fillet: {}", detail(&e)));
    eprintln!("{report:?}");
    let dv = 2.0 * PI * r * r * (2.0 * (1.0 - PI / 4.0) + r * (5.0 / 6.0 - PI / 4.0));
    let (v, _) = out.exact_volume_and_area();
    let rel = (v - (v_boss + dv)).abs() / (v_boss + dv);
    eprintln!("boss root: v={v} expected={} rel={rel:e}", v_boss + dv);
    assert!(rel < 1.0e-4, "rel {rel:e}");
    assert!(report.canal_deviation < 1.0e-6);
    assert_eq!(out.witnesses().len(), 2);
}

#[test]
fn pipe_tee_concave_fillet_constructs_and_is_consistent() {
    let tee = |axis_big: &str, axis_small: &str| {
        bool_node(
            ModeValue::Add,
            cyl_node(3.0, 12.0, axis_big, 0.0, 0.0, 0.0),
            cyl_node(1.5, 6.0, axis_small, 0.0, 0.0, 3.0),
        )
    };
    let t = table_of(&tee("y", "z"));
    let (v0, _) = t.exact_volume_and_area();
    let h = closed_edge(&t, |e| matches!(e.carrier, EdgeCarrier::Polyline { .. }));
    let r = 0.4;
    let (out, report) =
        rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: r }).expect("tee fillet");
    let (v1, _) = out.exact_volume_and_area();
    eprintln!("tee: {report:?} v0={v0} v1={v1} dv={}", v1 - v0);
    assert!(v1 > v0, "a concave fillet adds material");
    assert!(report.station_residual < 1.0e-9);
    assert!(report.canal_deviation < 1.0e-6, "{report:?}");
    // Every station of an analytic pair is proved unique in a tiny box.
    assert_eq!(report.stations_certified, report.stations, "{report:?}");
    assert!(report.center_enclosure < 1.0e-9 && report.spring_enclosure < 1.0e-8);
    // The witnesses survive until a support is replaced.
    assert_eq!(out.witnesses().len(), 2);
    // Larger radius adds more material.
    let (out2, _) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: 0.6 }).expect("r=0.6");
    let (v2, _) = out2.exact_volume_and_area();
    assert!(v2 > v1);
}

fn tee(axis_big: &str, axis_small: &str) -> TreeNode {
    bool_node(
        ModeValue::Add,
        cyl_node(3.0, 12.0, axis_big, 0.0, 0.0, 0.0),
        cyl_node(1.5, 6.0, axis_small, 0.0, 0.0, 3.0),
    )
}

fn assert_rel(actual: f64, expected: f64, tol: f64, label: &str) {
    let rel = (actual - expected).abs() / expected.abs().max(1.0);
    assert!(
        rel <= tol,
        "{label}: actual={actual} expected={expected} rel={rel:e}"
    );
}

/// Convex rims through the generic path agree with the Step 3 torus closed
/// forms (boss top rim and hole lip).
#[test]
fn generic_path_matches_convex_rim_closed_forms() {
    let t = table_of(&cyl_node(4.0, 6.0, "z", 0.0, 0.0, 0.0));
    let h = closed_edge(&t, |e| e.carrier.center()[2] > 2.5);
    let (r, big_r) = (1.0, 4.0);
    let (out, rep) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: r })
        .unwrap_or_else(|e| panic!("boss rim: {}", detail(&e)));
    let dv = 2.0 * PI * r * r * (big_r * (1.0 - PI / 4.0) - r * (5.0 / 6.0 - PI / 4.0));
    assert_rel(
        out.exact_volume_and_area().0,
        PI * 16.0 * 6.0 - dv,
        1.0e-9,
        "boss rim",
    );
    assert!(rep.canal_deviation < 1.0e-6, "{rep:?}");

    let t = table_of(&bool_node(
        ModeValue::Subtract,
        box_node(10.0, 10.0, 4.0, 0.0, 0.0, 0.0),
        cyl_node(2.0, 6.0, "z", 0.0, 0.0, 0.0),
    ));
    let h = closed_edge(&t, |e| e.carrier.center()[2] > 1.5);
    let (r, big_r) = (0.5, 2.0);
    let (out, _) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: r })
        .unwrap_or_else(|e| panic!("hole lip: {}", detail(&e)));
    let dv = 2.0 * PI * r * r * (big_r * (1.0 - PI / 4.0) + r * (5.0 / 6.0 - PI / 4.0));
    assert_rel(
        out.exact_volume_and_area().0,
        400.0 - PI * 16.0 - dv,
        1.0e-5,
        "hole lip",
    );
}

/// Rotating the tee does not change the fillet.
#[test]
fn tee_fillet_is_rotation_invariant() {
    let dv = |big: &str, small: &str| {
        let t = table_of(&tee(big, small));
        let h = closed_edge(&t, |e| matches!(e.carrier, EdgeCarrier::Polyline { .. }));
        let (v0, _) = t.exact_volume_and_area();
        let (out, _) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: 0.4 })
            .unwrap_or_else(|e| panic!("tee {big}/{small}: {}", detail(&e)));
        out.exact_volume_and_area().0 - v0
    };
    let a = dv("y", "z");
    let b = dv("x", "z");
    assert!((a - b).abs() <= 1.0e-4 * a.abs(), "dv {a} vs {b}");
}

/// A hole through a pipe wall: the convex lip fillets and removes material.
#[test]
fn pipe_wall_hole_lip_fillet_removes_material() {
    let t = table_of(&bool_node(
        ModeValue::Subtract,
        cyl_node(3.0, 12.0, "y", 0.0, 0.0, 0.0),
        cyl_node(1.0, 4.0, "z", 0.0, 0.0, 3.0),
    ));
    let (v0, _) = t.exact_volume_and_area();
    let h = closed_edge(&t, |e| matches!(e.carrier, EdgeCarrier::Polyline { .. }));
    let (out, rep) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: 0.3 })
        .unwrap_or_else(|e| panic!("lip: {}", detail(&e)));
    let (v1, _) = out.exact_volume_and_area();
    eprintln!("lip: {rep:?} dv={}", v1 - v0);
    assert!(v1 < v0);
    assert!(rep.canal_deviation < 1.0e-6, "{rep:?}");
}

/// An oversize radius or chamfer distance refuses typed and leaves the input
/// revision as it was.
#[test]
fn oversize_tee_fillet_refuses_atomically() {
    let t = table_of(&tee("y", "z"));
    let before = t.clone();
    let h = closed_edge(&t, |e| matches!(e.carrier, EdgeCarrier::Polyline { .. }));
    assert!(rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: 4.0 }).is_err());
    assert_eq!(t, before);
    assert!(rewrite_curved_edge(&t, h, BlendKind::Chamfer { distance: 4.0 }).is_err());
    assert_eq!(t, before);
}

/// Witnesses carry over until a later rewrite replaces their support.
#[test]
fn spring_witnesses_follow_the_replacement_lifecycle() {
    let t = table_of(&tee("y", "z"));
    let h = closed_edge(&t, |e| matches!(e.carrier, EdgeCarrier::Polyline { .. }));
    let (out, _) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: 0.4 })
        .unwrap_or_else(|e| panic!("tee: {}", detail(&e)));
    assert_eq!(out.witnesses().len(), 2);
    // Fillet the small cylinder's top rim: the small cylinder is replaced.
    let top = out
        .logical_edges()
        .find(|e| e.periodic && (e.carrier.center()[2] - 6.0).abs() < 1.0e-6)
        .expect("top rim")
        .handle;
    let next = rewrite_blend(&out, &[top], BlendKind::Fillet { radius: 0.2 })
        .unwrap_or_else(|e| panic!("top rim: {}", detail(&e)));
    assert_eq!(
        next.witnesses().len(),
        1,
        "the big-cylinder witness survives"
    );
}

/// The rewritten tee re-enters a Boolean through the tree: trimming 1 off
/// each pipe end removes exactly two 1-long slices of the pipe.
#[test]
fn filleted_tee_reenters_a_boolean() {
    let t = table_of(&tee("y", "z"));
    let h = closed_edge(&t, |e| matches!(e.carrier, EdgeCarrier::Polyline { .. }));
    let (whole, _) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: 0.4 })
        .unwrap_or_else(|e| panic!("tee: {}", detail(&e)));
    let v_whole = whole.exact_volume_and_area().0;
    let filleted = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(tee("y", "z")),
            kind: "fillet".to_string(),
            size: 0.4,
            handles: vec![BlendHandleRow {
                face_a: h.face_a.0,
                face_b: h.face_b.0,
                restriction: h.restriction,
                id: h.id.0,
            }],
            placement: None,
            label: None,
            color: None,
        },
    };
    let ends = bool_node(
        ModeValue::Add,
        box_node(10.0, 2.0, 10.0, 0.0, 6.0, 0.0),
        box_node(10.0, 2.0, 10.0, 0.0, -6.0, 0.0),
    );
    let cut = bool_node(ModeValue::Subtract, filleted, ends);
    let set = realize_tree(&cut).expect("boolean over the curved fillet constructs");
    let v_cut = solid_set_facts(&set).volume;
    assert_rel(v_cut, v_whole - 2.0 * PI * 9.0, 1.0e-5, "trimmed tee");
    // Every edge of the filleted part is one curve on both of its faces: the
    // incidence table finds no two exact sides that disagree beyond the band.
    // (No test in this file produces one, so concurrent tests cannot either.)
    let disagree = witness::snapshot()
        .events
        .get(&("incidence", "edge_nets_disagree_kept"))
        .copied()
        .unwrap_or(0);
    assert_eq!(disagree, 0, "edges whose two faces disagree on re-entry");
}

fn corpus_ttc_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
}

fn python_prefix() -> PathBuf {
    let output = Command::new("python")
        .args(["-c", "import sys; print(sys.prefix)"])
        .output();
    match output {
        Ok(o) if o.status.success() => {
            PathBuf::from(String::from_utf8_lossy(&o.stdout).trim().to_string())
        }
        _ => PathBuf::new(),
    }
}

fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging = std::env::temp_dir().join(format!("truck123d_m2_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).expect("staging dir");
        let dll = deps.join("truck123d.dll");
        if dll.is_file() {
            let _ = std::fs::copy(&dll, staging.join("truck123d.pyd"));
        }
        let prefix = python_prefix();
        for name in [
            "python3.dll",
            "python314.dll",
            "vcruntime140.dll",
            "vcruntime140_1.dll",
        ] {
            let src = prefix.join(name);
            if src.is_file() {
                let _ = std::fs::copy(&src, staging.join(name));
            }
        }
        if let Some(path) = std::env::var_os("PATH") {
            if let Some(lib) = std::env::split_paths(&path)
                .map(|d| d.join("libunwind.dll"))
                .find(|c| c.is_file())
            {
                let _ = std::fs::copy(lib, staging.join("libunwind.dll"));
            }
        }
        staging
    })
}

/// The build123d door selects the tee's intersection edge and fillets it
/// through the same rewrite.
#[test]
fn python_door_fillets_a_pipe_tee() {
    let native_dir = staged_native_dir();
    if !native_dir.join("truck123d.pyd").is_file() {
        eprintln!("skipping: truck123d.dll not staged");
        return;
    }
    let script = r#"
import json, sys
sys.path.insert(0, sys.argv[1])
sys.path.insert(0, sys.argv[2])
import truck123d
import door
door._T123D = truck123d
door._REALIZE = True
bd = door
pipe = bd.Cylinder(3.0, 12.0, rotation=(90, 0, 0))
branch = bd.Pos(0, 0, 3) * bd.Cylinder(1.5, 6.0)
tee = pipe + branch
curved = tee.edges().filter_by(bd.GeomType.BSPLINE)
assert len(curved) == 1, f"expected 1 intersection edge, got {len(curved)}"
filleted = bd.fillet(curved, 0.4)
dv = filleted.volume - tee.volume
assert 0.15 < dv < 0.25, f"fillet added {dv}"
print(json.dumps({"ok": True, "dv": dv}))
"#;
    let output = Command::new("python")
        .arg("-c")
        .arg(script)
        .arg(native_dir)
        .arg(corpus_ttc_dir())
        .output()
        .expect("spawn python");
    assert!(
        output.status.success(),
        "python door failed:
stdout: {}
stderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let out: serde_json::Value = serde_json::from_slice(&output.stdout).expect("json");
    assert_eq!(out["ok"], serde_json::json!(true));
}

/// A half-cylinder boss lying on a plate: the plate/boss edges are straight
/// plane-cylinder lines ending on the boss's end faces. The fillet is a prism
/// of the 2-D fillet section, so its volume is exact.
#[test]
fn half_cylinder_boss_open_edge_fillet_matches_the_prism_closed_form() {
    let (big_r, len, h_axis) = (2.0_f64, 6.0_f64, 0.5_f64);
    let tree = bool_node(
        ModeValue::Add,
        box_node(12.0, 10.0, 2.0, 0.0, 0.0, 0.0),
        cyl_node(big_r, len, "x", 0.0, 0.0, 1.0 + h_axis),
    );
    let t = table_of(&tree);
    let (v0, _) = t.exact_volume_and_area();
    let h = t
        .logical_edges()
        .find(|e| {
            matches!(e.carrier, EdgeCarrier::Line { .. })
                && (1.5..3.0).contains(&e.carrier.center()[1])
                && (e.carrier.center()[2] - 1.0).abs() < 1.0e-6
        })
        .expect("plate/boss edge at y > 0")
        .handle;
    let r = 0.4_f64;
    let (out, rep) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: r })
        .unwrap_or_else(|e| panic!("open fillet: {}", detail(&e)));
    // Section in (y, z - plate top): boss circle centre O = (0, h), contact
    // E on the plate, ball centre C at height r, springs A0 and P on OC.
    let o = [0.0, h_axis];
    let e = [(big_r * big_r - h_axis * h_axis).sqrt(), 0.0];
    let c = [((big_r + r).powi(2) - (r - h_axis).powi(2)).sqrt(), r];
    let a0 = [c[0], 0.0];
    let poly = [e, a0, c, o];
    let shoelace = 0.5
        * (0..4)
            .map(|i| {
                let (p, q) = (poly[i], poly[(i + 1) % 4]);
                p[0] * q[1] - q[0] * p[1]
            })
            .sum::<f64>();
    let angle = |u: [f64; 2], v: [f64; 2]| {
        (u[0] * v[1] - u[1] * v[0])
            .abs()
            .atan2(u[0] * v[0] + u[1] * v[1])
    };
    let phi = angle([a0[0] - c[0], a0[1] - c[1]], [o[0] - c[0], o[1] - c[1]]);
    let alpha = angle([e[0] - o[0], e[1] - o[1]], [c[0] - o[0], c[1] - o[1]]);
    let area = shoelace - 0.5 * r * r * phi - 0.5 * big_r * big_r * alpha;
    let (v1, _) = out.exact_volume_and_area();
    eprintln!("open: {rep:?} dv={} expected={}", v1 - v0, len * area);
    assert_rel(v1 - v0, len * area, 1.0e-9, "prism fillet added volume");
    // Both plate/boss edges in one call through the dispatcher.
    let both: Vec<EdgeHandle> = t
        .logical_edges()
        .filter(|e| {
            matches!(e.carrier, EdgeCarrier::Line { .. })
                && (1.5..3.0).contains(&e.carrier.center()[1].abs())
                && (e.carrier.center()[2] - 1.0).abs() < 1.0e-6
        })
        .map(|e| e.handle)
        .collect();
    assert_eq!(both.len(), 2);
    let out2 = rewrite_blend(&t, &both, BlendKind::Fillet { radius: r })
        .unwrap_or_else(|e| panic!("both: {}", detail(&e)));
    assert_rel(
        out2.exact_volume_and_area().0 - v0,
        2.0 * len * area,
        1.0e-9,
        "two prism fillets",
    );
}

/// Pappus volume of the concave fillet between the plate top `z = z0` and
/// a frustum whose side runs from `(rho0, 0)` to `(rho1, h)` in `(rho, z)`.
fn frustum_root_fillet_volume(rho0: f64, rho1: f64, h: f64, z0: f64, r: f64) -> f64 {
    let len = ((rho0 - rho1).powi(2) + h * h).sqrt();
    // Outward unit normal of the side line (toward larger rho).
    let n = [h / len, (rho0 - rho1) / len];
    let zc = z0 + r;
    let rho_c = rho0 + (r - n[1] * zc) / n[0];
    let c = [rho_c, zc];
    let e = [rho0 - (rho0 - rho1) * z0 / h, z0];
    let a0 = [rho_c, z0];
    let p = [c[0] - r * n[0], c[1] - r * n[1]];
    let start = (a0[1] - c[1]).atan2(a0[0] - c[0]);
    let mut end = (p[1] - c[1]).atan2(p[0] - c[0]);
    // The arc runs the short way from the plate spring to the side spring.
    while end - start > PI {
        end -= 2.0 * PI;
    }
    while start - end > PI {
        end += 2.0 * PI;
    }
    let mut poly = vec![e, a0];
    let steps = 20_000;
    for k in 1..steps {
        let t = start + (end - start) * k as f64 / steps as f64;
        poly.push([c[0] + r * t.cos(), c[1] + r * t.sin()]);
    }
    poly.push(p);
    let mut mx = 0.0;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let cr = a[0] * b[1] - b[0] * a[1];
        mx += (a[0] + b[0]) * cr / 6.0;
    }
    // Pappus: V = 2 pi * (first moment about the axis).
    2.0 * PI * mx.abs()
}

/// A frustum standing in a plate, built from the analytic cone and as a
/// loft of two exact spline circles (B-spline side faces): both root
/// fillets match the Pappus volume of the exact 2-D fillet section.
#[test]
fn frustum_root_fillet_on_cone_and_loft_matches_pappus() {
    let (rho0, rho1, h, r) = (3.0_f64, 1.5_f64, 5.0_f64, 0.5_f64);
    let plate = || box_node(12.0, 12.0, 2.0, 0.0, 0.0, 0.0);
    let expected = frustum_root_fillet_volume(rho0, rho1, h, 1.0, r);
    let cone = placed_part(
        SolidSpec::Cone {
            bottom_radius: rho0,
            top_radius: rho1,
            height: h,
        },
        0.0,
        0.0,
        0.5 * h,
    );
    let loft = placed_part(
        SolidSpec::Loft {
            sections: vec![spline_circle(rho0, 0.0), spline_circle(rho1, h)],
            closed: false,
            reconcile: true,
        },
        0.0,
        0.0,
        0.0,
    );
    for (label, solid) in [("cone", cone), ("loft", loft)] {
        let t = table_of(&bool_node(ModeValue::Add, plate(), solid));
        let (v0, _) = t.exact_volume_and_area();
        let root = t
            .logical_edges()
            .filter(|e| e.periodic && (e.carrier.center()[2] - 1.0).abs() < 1.0e-6)
            .find(|e| e.convexity == EdgeConvexity::Concave)
            .unwrap_or_else(|| panic!("{label}: concave root edge"))
            .handle;
        let (out, rep) = rewrite_curved_edge(&t, root, BlendKind::Fillet { radius: r })
            .unwrap_or_else(|e| panic!("{label}: {}", detail(&e)));
        let dv = out.exact_volume_and_area().0 - v0;
        eprintln!("{label}: {rep:?} dv={dv} pappus={expected}");
        // Analytic supports certify every station; a rational support has
        // no interval field yet and stays float-decided.
        let want = if label == "cone" { rep.stations } else { 0 };
        assert_eq!(rep.stations_certified, want, "{label}: {rep:?}");
        assert!(
            (dv - expected).abs() <= 2.0e-4 * expected,
            "{label}: dv={dv} pappus={expected}"
        );
    }
}

/// The same input gives the same rewritten table, twice in one process
/// (hash-ordered walks once changed where a closed chain started).
#[test]
fn curved_fillet_is_deterministic() {
    let t = table_of(&tee("y", "z"));
    let h = closed_edge(&t, |e| matches!(e.carrier, EdgeCarrier::Polyline { .. }));
    let run = || {
        rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: 0.4 })
            .unwrap_or_else(|e| panic!("tee: {}", detail(&e)))
            .0
    };
    let (a, b) = (run(), run());
    assert_eq!(a, b);
    let again = table_of(&tee("y", "z"));
    assert_eq!(t, again, "the realized base table is reproducible");
}

/// Cutting the filleted tee on either symmetry plane, through its fillet
/// patches, keeps exactly half the volume on each side.
#[test]
fn symmetric_cuts_through_the_fillet_halve_its_volume() {
    let t = table_of(&tee("y", "z"));
    let h = closed_edge(&t, |e| matches!(e.carrier, EdgeCarrier::Polyline { .. }));
    let (whole, _) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: 0.4 })
        .unwrap_or_else(|e| panic!("tee: {}", detail(&e)));
    let v_whole = whole.exact_volume_and_area().0;
    let filleted = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(tee("y", "z")),
            kind: "fillet".to_string(),
            size: 0.4,
            handles: vec![BlendHandleRow {
                face_a: h.face_a.0,
                face_b: h.face_b.0,
                restriction: h.restriction,
                id: h.id.0,
            }],
            placement: None,
            label: None,
            color: None,
        },
    };
    for (label, x, y, w, l) in [
        ("keep -x", 5.0, 0.0, 10.0, 20.0),
        ("keep +x", -5.0, 0.0, 10.0, 20.0),
        ("keep -y", 0.0, 10.0, 20.0, 20.0),
        ("keep +y", 0.0, -10.0, 20.0, 20.0),
    ] {
        let cut = bool_node(
            ModeValue::Subtract,
            filleted.clone(),
            box_node(w, l, 20.0, x, y, 0.0),
        );
        let set = realize_tree(&cut).unwrap_or_else(|e| panic!("{label}: {e:?}"));
        assert_rel(solid_set_facts(&set).volume, 0.5 * v_whole, 1.0e-8, label);
    }
}

/// A cylinder's volume, and its top rim filleted by the analytic torus path
/// and by the curved path, match their closed forms: the flat disks are
/// chord polygons whose strips against the curved faces close exactly.
#[test]
fn cylinder_and_rim_fillet_volumes_are_exact() {
    let t = table_of(&cyl_node(4.0, 6.0, "z", 0.0, 0.0, 0.0));
    let v_cyl = PI * 16.0 * 6.0;
    assert_rel(t.exact_volume_and_area().0, v_cyl, 1.0e-12, "cylinder");
    let h = closed_edge(&t, |e| e.carrier.center()[2] > 2.5);
    for r in [0.25, 0.5, 1.0] {
        let dv = 2.0 * PI * r * r * (4.0 * (1.0 - PI / 4.0) - r * (5.0 / 6.0 - PI / 4.0));
        let rim = rewrite_blend(&t, &[h], BlendKind::Fillet { radius: r }).expect("rim");
        assert_rel(
            rim.exact_volume_and_area().0,
            v_cyl - dv,
            1.0e-11,
            "torus rim",
        );
        let (out, _) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: r }).expect("curved");
        assert_rel(
            out.exact_volume_and_area().0,
            v_cyl - dv,
            1.0e-9,
            "curved rim",
        );
    }
}

/// A half-cylinder boss whose axis lies in the plate's top plane: the plane
/// holds the cylinder's patch seams, and on the 2-thick plate the cylinder
/// also rests on the bottom face from inside along its lowest ruling, which
/// is a patch seam too. Both unions are exact.
#[test]
fn boss_axis_in_the_plate_plane_unions_exactly() {
    for (label, height, z) in [("thin", 2.0, 0.0), ("thick", 4.0, -1.0)] {
        let tree = bool_node(
            ModeValue::Add,
            box_node(12.0, 10.0, height, 0.0, 0.0, z),
            cyl_node(2.0, 6.0, "x", 0.0, 0.0, 1.0),
        );
        let set = realize_tree(&tree).unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let exact = 12.0 * 10.0 * height + 0.5 * PI * 4.0 * 6.0;
        assert_rel(solid_set_facts(&set).volume, exact, 1.0e-12, label);
    }
}

/// A closed spline section carrying the exact rational quadratic circle
/// (nine controls on the circumscribed square, corner weights sqrt(2)/2);
/// the samples repeat the start point exactly.
fn spline_circle(radius: f64, z: f64) -> Vec<ProfileEdge> {
    let n = 48;
    let points = (0..=n)
        .map(|k| {
            let t = 2.0 * PI * (k % n) as f64 / n as f64;
            [radius * t.cos(), radius * t.sin(), z]
        })
        .collect();
    let w = 0.5_f64.sqrt();
    let corners = [
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [-1.0, 1.0],
        [-1.0, 0.0],
        [-1.0, -1.0],
        [0.0, -1.0],
        [1.0, -1.0],
        [1.0, 0.0],
    ];
    let net = SplineNet {
        degree: 2,
        control_points: corners
            .iter()
            .map(|c| [radius * c[0], radius * c[1], z])
            .collect(),
        weights: (0..9).map(|k| if k % 2 == 1 { w } else { 1.0 }).collect(),
        knots: vec![
            0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0,
        ],
        knot_multiplicities: Vec::new(),
    };
    vec![ProfileEdge::Spline {
        points,
        net: Some(net),
    }]
}

fn pyramid(rz: f64) -> TreeNode {
    let mut node = placed_part(
        SolidSpec::Polyhedron {
            vertices: vec![
                [-2.0, -2.0, 0.0],
                [2.0, -2.0, 0.0],
                [2.0, 2.0, 0.0],
                [-2.0, 2.0, 0.0],
                [0.0, 0.0, 3.0],
            ],
            faces: vec![
                vec![0, 3, 2, 1],
                vec![0, 1, 4],
                vec![1, 2, 4],
                vec![2, 3, 4],
                vec![3, 0, 4],
            ],
            nets: Vec::new(),
            face_nets: Vec::new(),
        },
        0.0,
        0.0,
        0.0,
    );
    if let TreeNode::Part { part } = &mut node {
        part.rz = rz;
    }
    node
}

/// The four edges meeting at a square pyramid's apex, all filleted: a
/// 4-valent convex corner, filled by the setback rule. The fill is part of a
/// closed solid that re-enters Booleans (inclusion-exclusion with a slab
/// through the fillets), is invariant under the pyramid's quarter turn, and
/// every edge of it is one curve on both of its faces.
#[test]
fn four_valent_apex_setback_corner_reenters_and_is_symmetric() {
    let filleted = |rz: f64| -> (TreeNode, f64) {
        let t = table_of(&pyramid(rz));
        let apex = [0.0, 0.0, 3.0];
        let handles: Vec<EdgeHandle> = t
            .logical_edges()
            .filter(|e| {
                let ends = [e.chain[0], e.chain[e.chain.len() - 1]];
                ends.iter().any(|&v| {
                    let p = t.vertices()[v].point;
                    (p[0] - apex[0]).abs() + (p[1] - apex[1]).abs() + (p[2] - apex[2]).abs()
                        < 1.0e-9
                })
            })
            .map(|e| e.handle)
            .collect();
        assert_eq!(handles.len(), 4, "apex edges");
        let out = rewrite_blend(&t, &handles, BlendKind::Fillet { radius: 0.3 })
            .unwrap_or_else(|e| panic!("setback corner: {}", detail(&e)));
        let node = TreeNode::BlendRewrite {
            blend_rewrite: BlendRewriteNode {
                base: Box::new(pyramid(rz)),
                kind: "fillet".to_string(),
                size: 0.3,
                handles: handles
                    .iter()
                    .map(|h| BlendHandleRow {
                        face_a: h.face_a.0,
                        face_b: h.face_b.0,
                        restriction: h.restriction,
                        id: h.id.0,
                    })
                    .collect(),
                placement: None,
                label: None,
                color: None,
            },
        };
        (node, out.exact_volume_and_area().0)
    };
    let v_pyramid = 16.0;
    let (node, v) = filleted(0.0);
    assert!(
        v < v_pyramid && v > v_pyramid - 0.5,
        "fillets remove a little: {v}"
    );
    let (_, v_turned) = filleted(90.0);
    assert_rel(v_turned, v, 1.0e-10, "quarter turn");
    // Inclusion-exclusion with a slab through the lower fillets.
    let slab = || box_node(10.0, 10.0, 1.0, 0.0, 0.0, 0.4);
    let facts = |mode| {
        let set = realize_tree(&bool_node(mode, node.clone(), slab()))
            .unwrap_or_else(|e| panic!("{mode:?}: {e:?}"));
        solid_set_facts(&set).volume
    };
    let (minus, inter) = (facts(ModeValue::Subtract), facts(ModeValue::Intersect));
    assert_rel(minus + inter, v, 1.0e-8, "slab inclusion-exclusion");
    let disagree = witness::snapshot()
        .events
        .get(&("incidence", "edge_nets_disagree_kept"))
        .copied()
        .unwrap_or(0);
    assert_eq!(disagree, 0, "edges whose two faces disagree on re-entry");
}

/// A chamfer along a curved edge: the cylinder's top rim chamfered through
/// the curved path matches the Pappus volume of the removed triangle ring
/// and the analytic cone-band path; a chamfer between the tee's two pipes
/// constructs, re-enters a Boolean exactly (inclusion-exclusion with a slab
/// across the small pipe) and every
/// edge of it is one curve on both of its faces.
#[test]
fn curved_chamfer_matches_pappus_and_reenters() {
    let t = table_of(&cyl_node(4.0, 6.0, "z", 0.0, 0.0, 0.0));
    let v_cyl = PI * 16.0 * 6.0;
    let h = closed_edge(&t, |e| e.carrier.center()[2] > 2.5);
    for c in [0.25, 0.5, 1.0] {
        let removed = 2.0 * PI * (4.0 - c / 3.0) * 0.5 * c * c;
        let (out, rep) = rewrite_curved_edge(&t, h, BlendKind::Chamfer { distance: c })
            .unwrap_or_else(|e| panic!("rim chamfer {c}: {}", detail(&e)));
        eprintln!("rim chamfer {c}: {rep:?}");
        assert_rel(
            out.exact_volume_and_area().0,
            v_cyl - removed,
            1.0e-7,
            "rim chamfer",
        );
        let cone = rewrite_blend(&t, &[h], BlendKind::Chamfer { distance: c })
            .unwrap_or_else(|e| panic!("cone band {c}: {}", detail(&e)));
        assert_rel(
            cone.exact_volume_and_area().0,
            v_cyl - removed,
            1.0e-9,
            "cone band",
        );
    }
    let t = table_of(&tee("y", "z"));
    let h = closed_edge(&t, |e| matches!(e.carrier, EdgeCarrier::Polyline { .. }));
    let (whole, rep) = rewrite_curved_edge(&t, h, BlendKind::Chamfer { distance: 0.4 })
        .unwrap_or_else(|e| panic!("tee chamfer: {}", detail(&e)));
    eprintln!("tee chamfer: {rep:?}");
    let v_whole = whole.exact_volume_and_area().0;
    assert!(
        v_whole > t.exact_volume_and_area().0,
        "a concave chamfer adds material"
    );
    let node = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(tee("y", "z")),
            kind: "chamfer".to_string(),
            size: 0.4,
            handles: vec![BlendHandleRow {
                face_a: h.face_a.0,
                face_b: h.face_b.0,
                restriction: h.restriction,
                id: h.id.0,
            }],
            placement: None,
            label: None,
            color: None,
        },
    };
    let slab = || box_node(20.0, 20.0, 2.0, 0.0, 0.0, 4.6);
    let facts = |mode| {
        let set = realize_tree(&bool_node(mode, node.clone(), slab()))
            .unwrap_or_else(|e| panic!("{mode:?}: {e:?}"));
        solid_set_facts(&set).volume
    };
    let (minus, inter) = (facts(ModeValue::Subtract), facts(ModeValue::Intersect));
    assert_rel(
        minus + inter,
        v_whole,
        1.0e-8,
        "tee chamfer inclusion-exclusion",
    );
    let disagree = witness::snapshot()
        .events
        .get(&("incidence", "edge_nets_disagree_kept"))
        .copied()
        .unwrap_or(0);
    assert_eq!(disagree, 0, "edges whose two faces disagree on re-entry");
}

/// The half-cylinder boss of the prism test with a fillet large enough that
/// the cylinder-side spring lies past the boss's patch seam (the ruling at
/// axis height): the support strip between the edge and the seam is consumed
/// whole and the next patch is trimmed at the spring. The prism closed form
/// holds unchanged.
#[test]
fn open_fillet_whose_spring_crosses_a_support_seam_consumes_the_strip() {
    let (big_r, len, h_axis) = (2.0_f64, 6.0_f64, 0.5_f64);
    let tree = bool_node(
        ModeValue::Add,
        box_node(12.0, 10.0, 2.0, 0.0, 0.0, 0.0),
        cyl_node(big_r, len, "x", 0.0, 0.0, 1.0 + h_axis),
    );
    let t = table_of(&tree);
    let (v0, _) = t.exact_volume_and_area();
    let h = t
        .logical_edges()
        .find(|e| {
            matches!(e.carrier, EdgeCarrier::Line { .. })
                && (1.5..3.0).contains(&e.carrier.center()[1])
                && (e.carrier.center()[2] - 1.0).abs() < 1.0e-6
        })
        .expect("plate/boss edge at y > 0")
        .handle;
    let r = 0.8_f64;
    let (out, rep) = rewrite_curved_edge(&t, h, BlendKind::Fillet { radius: r })
        .unwrap_or_else(|e| panic!("seam-crossing fillet: {}", detail(&e)));
    let o = [0.0, h_axis];
    let e = [(big_r * big_r - h_axis * h_axis).sqrt(), 0.0];
    let c = [((big_r + r).powi(2) - (r - h_axis).powi(2)).sqrt(), r];
    let a0 = [c[0], 0.0];
    let poly = [e, a0, c, o];
    let shoelace = 0.5
        * (0..4)
            .map(|i| {
                let (p, q) = (poly[i], poly[(i + 1) % 4]);
                p[0] * q[1] - q[0] * p[1]
            })
            .sum::<f64>();
    let angle = |u: [f64; 2], v: [f64; 2]| {
        (u[0] * v[1] - u[1] * v[0])
            .abs()
            .atan2(u[0] * v[0] + u[1] * v[1])
    };
    let phi = angle([a0[0] - c[0], a0[1] - c[1]], [o[0] - c[0], o[1] - c[1]]);
    let alpha = angle([e[0] - o[0], e[1] - o[1]], [c[0] - o[0], c[1] - o[1]]);
    let area = shoelace - 0.5 * r * r * phi - 0.5 * big_r * big_r * alpha;
    let (v1, _) = out.exact_volume_and_area();
    eprintln!("seam: {rep:?} dv={} expected={}", v1 - v0, len * area);
    assert_rel(v1 - v0, len * area, 1.0e-9, "prism fillet across the seam");
}

#[test]
fn g2_edge_quartic_bezier_exact_and_scale_invariant() {
    const SCALE_MICRO: f64 = 1.0e-3; // H-3: dimensionless scale probe
    const PROBE_REL: f64 = 1.0e-6; // H-3: dimensionless centroid match band
    const G2_REL_TOL: f64 = 1.0e-7; // H-3: dimensionless test relative tolerance
    for (tag, scale, shift) in [
        ("micro", SCALE_MICRO, [0.0, 0.0, 0.0]),
        ("unit", 1.0_f64, [0.0, 0.0, 0.0]),
        ("macro", 1.0e3_f64, [0.0, 0.0, 0.0]),
        ("far", 1.0_f64, [1234.5, -2345.6, 3456.7]),
    ] {
        let box_tree = box_node(
            20.0 * scale,
            10.0 * scale,
            10.0 * scale,
            10.0 * scale + shift[0],
            5.0 * scale + shift[1],
            5.0 * scale + shift[2],
        );
        let tbl = table_of(&box_tree);
        let h = tbl
            .logical_edges()
            .find(|e| {
                let c = e.carrier.center();
                (c[0] - (20.0 * scale + shift[0])).abs() < PROBE_REL * scale
                    && (c[2] - (10.0 * scale + shift[2])).abs() < PROBE_REL * scale
            })
            .expect("+X/+Z edge along Y")
            .handle;

        let out = rewrite_variable_blend(
            &tbl,
            &[h],
            VariableBlendKind::G2Fillet {
                radius: 3.0 * scale,
            },
        )
        .unwrap_or_else(|e| panic!("g2-edge {tag} failed: {}", detail(&e)));
        assert!(
            !out.is_certified(),
            "g2-edge {tag}: quartic spline canal must not claim Certified"
        );
        let out_tbl = out.value;
        let summary = out_tbl.topology_summary();
        assert_eq!(summary.open_edges, 0, "g2-edge {tag}: open edges");
        assert_eq!(summary.nonmanifold_edges, 0, "g2-edge {tag}: nonmanifold");
        assert!(
            out_tbl
                .faces()
                .iter()
                .all(|f| !matches!(f.carrier, FaceCarrier::Faceted)),
            "g2-edge {tag}: no faceted fallback"
        );
        let (v, a) = out_tbl.exact_volume_and_area();
        assert_rel(
            v,
            1991.0 * scale.powi(3),
            G2_REL_TOL,
            &format!("g2-edge {tag} V"),
        );
        assert_rel(
            a,
            989.543_194_396_835_2 * scale.powi(2),
            G2_REL_TOL,
            &format!("g2-edge {tag} A"),
        );

        if tag == "unit" {
            let strict = Policy::new(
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
            .expect("policy");
            let refused = with_construction_policy(strict, || {
                rewrite_variable_blend(&tbl, &[h], VariableBlendKind::G2Fillet { radius: 3.0 })
            });
            assert!(refused.is_err(), "CertifiedMinimum must refuse G2Fillet");
        }
    }
}

#[test]
fn asymmetric_variable_chamfer_exact_and_grade_honest() {
    const SCALE_MICRO: f64 = 1.0e-3; // H-3: dimensionless scale probe
    const PROBE_REL: f64 = 1.0e-6; // H-3: dimensionless centroid match band
    const CHAMFER_REL_TOL: f64 = 1.0e-6; // H-3: dimensionless test relative tolerance
    for (tag, scale, shift) in [
        ("micro", SCALE_MICRO, [0.0, 0.0, 0.0]),
        ("unit", 1.0_f64, [0.0, 0.0, 0.0]),
        ("macro", 1.0e3_f64, [0.0, 0.0, 0.0]),
        ("far", 1.0_f64, [1234.5, -2345.6, 3456.7]),
    ] {
        let box_tree = box_node(
            20.0 * scale,
            10.0 * scale,
            10.0 * scale,
            10.0 * scale + shift[0],
            5.0 * scale + shift[1],
            5.0 * scale + shift[2],
        );
        let tbl = table_of(&box_tree);
        let h = tbl
            .logical_edges()
            .find(|e| {
                let c = e.carrier.center();
                (c[0] - (20.0 * scale + shift[0])).abs() < PROBE_REL * scale
                    && (c[2] - (10.0 * scale + shift[2])).abs() < PROBE_REL * scale
            })
            .expect("+X/+Z edge along Y")
            .handle;

        let (d1_0, d1_1, d2_0, d2_1) = (1.0 * scale, 3.0 * scale, 2.0 * scale, 4.0 * scale);
        let out = rewrite_variable_blend(
            &tbl,
            &[h],
            VariableBlendKind::VariableChamferAsymmetric {
                d1_0,
                d1_1,
                d2_0,
                d2_1,
            },
        )
        .unwrap_or_else(|e| panic!("asymmetric var chamfer {tag} failed: {}", detail(&e)));
        assert!(
            !out.is_certified(),
            "asymmetric var chamfer {tag}: warped quad canal must not claim Certified"
        );
        let out_tbl = out.value;
        let summary = out_tbl.topology_summary();
        assert_eq!(summary.open_edges, 0);
        assert_eq!(summary.nonmanifold_edges, 0);

        // Exact integral along Y (length L = 10 * scale):
        // Note `da` and `db` vary linearly between `(d1_0, d2_0)` and `(d1_1, d2_1)` independent of
        // whether `chain` traverses +Y or -Y (symmetric integral wrt s -> 1 - s).
        let len = 10.0 * scale;
        let v_box = 2000.0 * scale.powi(3);
        let v_rem = len * (19.0 / 6.0) * scale * scale;
        let exp_v = v_box - v_rem;
        // Exact bilinear bevel area via 2D Simpson rule over `S(u, s)` Jacobian `|dS/du x dS/ds|`:
        // `S(u, s) = (20 - u*db(s), 10*s, 10 - (1-u)*da(s))` * scale.
        let n_s = 64;
        let n_u = 32;
        let simp_w = |idx: usize, n: usize| -> f64 {
            if idx == 0 || idx == n {
                1.0
            } else if idx % 2 == 1 {
                4.0
            } else {
                2.0
            }
        };
        let mut bevel_area_unit = 0.0_f64;
        for is in 0..=n_s {
            let s = is as f64 / n_s as f64;
            let ws = simp_w(is, n_s);
            let da = 1.0 + 2.0 * s;
            let db = 2.0 + 2.0 * s;
            for iu in 0..=n_u {
                let u = iu as f64 / n_u as f64;
                let wu = simp_w(iu, n_u);
                let nx = -10.0 * da;
                let ny = -(u * da * 2.0 + (1.0 - u) * db * 2.0);
                let nz = -10.0 * db;
                bevel_area_unit += ws * wu * (nx * nx + ny * ny + nz * nz).sqrt();
            }
        }
        bevel_area_unit /= (3.0 * n_s as f64) * (3.0 * n_u as f64);
        let exp_a =
            1000.0 * scale.powi(2) - (1.0 + 6.0) * scale.powi(2) - len * (2.0 + 3.0) * scale
                + bevel_area_unit * scale.powi(2);
        let (v, a) = out_tbl.exact_volume_and_area();
        assert_rel(
            v,
            exp_v,
            CHAMFER_REL_TOL,
            &format!("asym var chamfer {tag} V"),
        );
        assert_rel(
            a,
            exp_a,
            CHAMFER_REL_TOL,
            &format!("asym var chamfer {tag} A"),
        );

        if tag == "unit" {
            // Single-end pinch on left support (`d1_0 = 0`) + CertifiedMinimum refusal check.
            let pinched = rewrite_variable_blend(
                &tbl,
                &[h],
                VariableBlendKind::VariableChamferAsymmetric {
                    d1_0: 0.0,
                    d1_1: 2.0,
                    d2_0: 1.0,
                    d2_1: 3.0,
                },
            )
            .expect("pinched asymmetric variable chamfer")
            .value;
            let (vp, _) = pinched.exact_volume_and_area();
            assert_rel(
                vp,
                2000.0 - 10.0 * (7.0 / 6.0),
                CHAMFER_REL_TOL,
                "pinched asym V",
            );

            let strict = Policy::new(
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
            .expect("policy");
            let refused = with_construction_policy(strict, || {
                rewrite_variable_blend(
                    &tbl,
                    &[h],
                    VariableBlendKind::VariableChamferAsymmetric {
                        d1_0: 1.0,
                        d1_1: 3.0,
                        d2_0: 2.0,
                        d2_1: 4.0,
                    },
                )
            });
            assert!(
                refused.is_err(),
                "CertifiedMinimum must refuse VariableChamferAsymmetric"
            );
        }
    }
}

#[test]
fn fillet_hole_waist_knife_edge_sliver_strip_and_tiny_face_exact() {
    const REL_6: f64 = 1.0e-6; // H-3: dimensionless test relative tolerance
    // 1. `fillet/hole-waist`: 20x20x2 plate with hole r=3, both rims filleted to r=1.
    let plate = placed_part(
        SolidSpec::Box {
            length: 20.0,
            width: 20.0,
            height: 2.0,
        },
        0.0,
        0.0,
        1.0,
    );
    let bore = cyl_node(3.0, 4.0, "z", 0.0, 0.0, 1.0);
    let drilled = TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(plate),
            b: Box::new(bore),
            label: None,
            color: None,
        },
        placement: None,
    };
    let dtbl = table_of(&drilled);
    let rims: Vec<_> = dtbl
        .logical_edges()
        .filter(|e| matches!(e.carrier, EdgeCarrier::Circle { .. }))
        .map(|e| e.handle)
        .collect();
    assert_eq!(rims.len(), 2);
    let hw_out = rewrite_blend(&dtbl, &rims, BlendKind::Fillet { radius: 1.0 })
        .expect("hole-waist fillet succeeds");
    assert_eq!(hw_out.topology_summary().open_edges, 0);
    let (vhw, ahw) = hw_out.exact_volume_and_area();
    assert_rel(vhw, 734.7586624846977, REL_6, "hole_waist V");
    assert_rel(ahw, 925.8594996794824, REL_6, "hole_waist A");

    // 2. `fillet/knife-edge`: 5-degree wedge prism height=6, edge on z axis filleted to r=0.1.
    let beta = 5.0_f64.to_radians();
    let wedge = placed_part(
        SolidSpec::Prism {
            profile: vec![
                ProfileEdge::Line {
                    a: [0.0, 0.0, 0.0],
                    b: [10.0, 0.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [10.0, 0.0, 0.0],
                    b: [10.0, 10.0 * beta.tan(), 0.0],
                },
                ProfileEdge::Line {
                    a: [10.0, 10.0 * beta.tan(), 0.0],
                    b: [0.0, 0.0, 0.0],
                },
            ],
            amount: 6.0,
            both: false,
        },
        0.0,
        0.0,
        0.0,
    );
    let wtbl = table_of(&wedge);
    let k_edge = wtbl
        .logical_edges()
        .find(|e| e.carrier.center()[0].abs() < 0.05 && e.carrier.center()[1].abs() < 0.05)
        .expect("knife edge")
        .handle;
    let kw_out = rewrite_blend(&wtbl, &[k_edge], BlendKind::Fillet { radius: 0.1 })
        .expect("knife-edge 5 deg fillet");
    let (vk, ak) = kw_out.exact_volume_and_area();
    assert_rel(vk, 24.964002910601035, REL_6, "knife_edge V");
    assert_rel(ak, 108.14792142416658, REL_6, "knife_edge A");

    // 3. `fillet/sliver-strip`: 20x10x2 plate, two horizontal edges of y=10 filleted r=0.9999.
    let slab = placed_part(
        SolidSpec::Box {
            length: 20.0,
            width: 10.0,
            height: 2.0,
        },
        10.0,
        5.0,
        1.0,
    );
    let stbl = table_of(&slab);
    let y10_edges: Vec<_> = stbl
        .logical_edges()
        .filter(|e| {
            (e.carrier.center()[1] - 10.0).abs() < 0.05
                && (e.carrier.center()[0] - 10.0).abs() < 0.05
        })
        .map(|e| e.handle)
        .collect();
    assert_eq!(y10_edges.len(), 2);
    let sl_out = rewrite_blend(&stbl, &y10_edges, BlendKind::Fillet { radius: 0.9999 })
        .expect("sliver-strip fillet");
    let (vs, as_) = sl_out.exact_volume_and_area();
    assert_rel(vs, 391.41764326475004, REL_6, "sliver_strip V");
    assert_rel(as_, 501.97533421296373, REL_6, "sliver_strip A");

    // 4. `fillet/round-swallowing-a-tiny-face`: pentagon with 0.0001 corner chamfered, r=1.
    let pent = placed_part(
        SolidSpec::Prism {
            profile: vec![
                ProfileEdge::Line {
                    a: [0.0, 0.0, 0.0],
                    b: [10.0, 0.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [10.0, 0.0, 0.0],
                    b: [10.0, 9.9999, 0.0],
                },
                ProfileEdge::Line {
                    a: [10.0, 9.9999, 0.0],
                    b: [9.9999, 10.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [9.9999, 10.0, 0.0],
                    b: [0.0, 10.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [0.0, 10.0, 0.0],
                    b: [0.0, 0.0, 0.0],
                },
            ],
            amount: 5.0,
            both: false,
        },
        0.0,
        0.0,
        0.0,
    );
    let ptbl = table_of(&pent);
    let tiny_edges: Vec<_> = ptbl
        .logical_edges()
        .filter(|e| {
            let c = e.carrier.center();
            c[0] > 9.99 && c[1] > 9.99 && (c[2] - 2.5).abs() < 0.1
        })
        .map(|e| e.handle)
        .collect();
    assert_eq!(tiny_edges.len(), 2);
    let tin_out = rewrite_blend(&ptbl, &tiny_edges, BlendKind::Fillet { radius: 1.0 })
        .expect("round-swallowing-a-tiny-face");
    let (vt, at) = tin_out.exact_volume_and_area();
    assert_rel(vt, 498.9269908169872, REL_6, "tiny_face V");
    assert_rel(at, 397.42477796076935, REL_6, "tiny_face A");
}
