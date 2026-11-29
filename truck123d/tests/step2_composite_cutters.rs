//! Edge fillets that meet at corners: one composite cutter per connected set
//! of filleted edges (mitred edge cells and rolling-ball corner cells
//! authored into one closed polyhedron), recorded by the door and realized,
//! against closed forms; and a circular tube of line and arc pieces as one
//! leaf inside a boolean.
//!
//! Tests:
//!   1. `two_top_fillets_at_a_box_corner_are_mitred_exactly`
//!   2. `top_and_vertical_fillets_at_a_box_corner_are_mitred_exactly`
//!   3. `box_top_rim_is_one_genus_one_cutter`
//!   4. `three_fillets_at_a_box_corner_meet_a_rolling_ball_cell`
//!   5. `hexagon_top_rim_is_mitred_at_every_corner`
//!   6. `hexagon_corner_of_three_fillets_matches_the_closed_form`
//!   7. `unequal_dihedral_corners_refuse_typed`
//!   8. `bent_tube_constructs_inside_a_boolean`
//!   9. `square_apex_loft_is_a_pyramid_on_a_prism`
//!  10. `circular_apex_loft_is_a_cone_on_a_cylinder`
//!  11. `an_apex_section_refuses_without_the_opt_in`
//!  12. `diag_crossing_cutters` (ignored): the separate-cutter boolean that
//!      the composite replaces, with the stage that refuses it.
//!  13. `diag_tube_boolean_measure` (ignored): realized volumes of a tube
//!      under both face measures.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

fn corpus_ttc_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
}

fn python_prefix() -> &'static Path {
    static PREFIX: OnceLock<PathBuf> = OnceLock::new();
    PREFIX.get_or_init(|| {
        if let Ok(home) = std::env::var("PYTHONHOME")
            && !home.is_empty()
        {
            return PathBuf::from(home);
        }
        let output = Command::new("python")
            .args(["-c", "import sys; print(sys.prefix)"])
            .output();
        if let Ok(output) = output
            && output.status.success()
        {
            let home = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !home.is_empty() {
                return PathBuf::from(home);
            }
        }
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default()
    })
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging =
            std::env::temp_dir().join(format!("truck123d_step2_cutters_{}", std::process::id()));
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
        if let Some(libunwind) = find_on_path("libunwind.dll") {
            let _ = std::fs::copy(libunwind, staging.join("libunwind.dll"));
        }
        staging
    })
}

/// Runs a door script; `door` and the truck drop-in module `bd` are in scope.
/// Booleans skip the legacy admission probe, as the corpus recorder does.
fn run_door(body: &str) -> String {
    let script = format!(
        "import json, math, sys\nsys.path.insert(0, sys.argv[1])\nimport door\n\
         import truck123d\ndoor._T123D = truck123d\nbd = door._build_truck_module()\n\
         _real_facts = door._kernel_facts\n\
         def _record_facts(node, verb=None, carrier=None, phase=None, via=None):\n    \
         if phase == 'admission' and 'boolean' in json.dumps(node):\n        return None\n    \
         return _real_facts(node, verb=verb, carrier=carrier, phase=phase, via=via)\n\
         door._kernel_facts = _record_facts\n\
         def refuses(fn):\n    try:\n        fn()\n    except Exception as exc:\n        \
         return type(exc).__name__\n    return None\n{body}"
    );
    let staging = staged_native_dir();
    let prefix = python_prefix();
    let mut path_parts = vec![staging.to_path_buf(), prefix.to_path_buf()];
    if let Some(current) = std::env::var_os("PATH") {
        path_parts.extend(std::env::split_paths(&current));
    }
    let output = Command::new("python")
        .env("PYTHONPATH", staging)
        .env("PATH", std::env::join_paths(path_parts).expect("join PATH"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .arg("-c")
        .arg(script)
        .arg(corpus_ttc_dir())
        .output()
        .expect("spawn python");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(
        output.status.success(),
        "python failed (rc {}):\nstdout:{}\nstderr:{}",
        output.status,
        stdout,
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

/// The realized volume of one recorded node (a group is the sum of its
/// members; sweep pieces only touch).
#[allow(dead_code)]
fn realized_volume(node: &serde_json::Value) -> f64 {
    if let Some(members) = node.get("group").and_then(|g| g.as_array()) {
        return members.iter().map(realized_volume).sum();
    }
    let tree: truck123d::TreeNode =
        serde_json::from_value(node.clone()).expect("the recorded node parses");
    let set = truck123d::realize::realize_tree(&tree).expect("the recorded node realizes");
    let boundary = set.assembled().expect("one assembled boundary");
    let vertices = boundary.vertices();
    let mut volume = 0.0;
    for face in boundary.faces() {
        for [i, j, k] in truck_shapeops::boolean::nassemble::triangulate_leaf_face(vertices, face) {
            let (a, b, c) = (vertices[i], vertices[j], vertices[k]);
            volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
        }
    }
    volume
}

/// Runs a door script whose last line prints one JSON object.
fn door_json(body: &str) -> serde_json::Value {
    let out = run_door(body);
    let line = out.lines().last().expect("the script prints a result");
    serde_json::from_str(line).expect("the result is JSON")
}

const PI: f64 = std::f64::consts::PI;

/// Realizes a node and reports the outcome plus the stage trace.
fn report(label: &str, node: &serde_json::Value) {
    let tree: truck123d::TreeNode =
        serde_json::from_value(node.clone()).expect("the recorded node parses");
    let result = truck123d::realize::realize_tree(&tree);
    let trace = truck_epistemics::realize::stage_trace();
    match &result {
        Ok(set) => match set.assembled() {
            Some(_) => println!("[{label}] OK volume {}", realized_volume(node)),
            None => println!("[{label}] no assembled boundary"),
        },
        Err(e) => println!("[{label}] REFUSED: {e}"),
    }
    for t in trace {
        if !matches!(t.outcome, truck_epistemics::realize::StageOutcome::Ok) {
            println!("   stage {:?} -> {:?}", t.stage, t.outcome);
        }
    }
}

/// Two fillet cutters on edges sharing a box corner, subtracted one after
/// the other (the pre-composite recording); plus controls (chamfers, one fillet,
/// corner-disjoint fillets).
#[test]
#[ignore]
fn diag_crossing_cutters() {
    let v = door_json(
        r#"
def cut(base, edges, verb, size):
    frame = door._placed_frame(base)
    out = base
    for spec in door._planar_edge_specs(base, base._solid, edges, verb, size):
        pieces, length = door._cutter_profile(spec, verb, size)
        out = out - door._cutter_part(frame, pieces, length)
    return door._kernel_node(out._node())
b = bd.Box(4.0, 3.0, 2.0)
E = b.edges()
def pick(cx, cy, cz):
    return [e for e in E if (e.center() - bd.Vector(cx, cy, cz)).length < 1e-9][0]
top_x = pick(0.0, 1.5, 1.0)     # top edge along x at y=+1.5
top_y = pick(2.0, 0.0, 1.0)     # top edge along y at x=+2
vert = pick(2.0, 1.5, 0.0)      # vertical edge at (2,1.5)
far = pick(0.0, -1.5, -1.0)     # disjoint bottom edge
out = {}
out["one_fillet"] = cut(b, [top_x], "fillet", 0.4)
out["disjoint_fillets"] = cut(b, [top_x, far], "fillet", 0.4)
out["two_chamfers"] = cut(b, [top_x, top_y], "chamfer", 0.4)
out["two_fillets_top"] = cut(b, [top_x, top_y], "fillet", 0.4)
out["two_fillets_top_vert"] = cut(b, [top_x, vert], "fillet", 0.4)
print(json.dumps(out))
"#,
    );
    for (k, node) in v.as_object().expect("cases") {
        report(k, node);
    }
    let _ = PI;
}

/// The volume of a recorded polyhedron node's own boundary (its fan
/// triangles; the faces are planar convex loops).
fn polyhedron_volume(solid: &serde_json::Value) -> f64 {
    let vertices: Vec<[f64; 3]> =
        serde_json::from_value(solid["vertices"].clone()).expect("vertices");
    let faces: Vec<Vec<usize>> = serde_json::from_value(solid["faces"].clone()).expect("faces");
    let mut six = 0.0;
    for f in &faces {
        let a = vertices[f[0]];
        for k in 1..f.len() - 1 {
            let (b, c) = (vertices[f[k]], vertices[f[k + 1]]);
            six += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
    }
    six / 6.0
}

/// The Euler characteristic of a recorded polyhedron node.
fn polyhedron_euler(solid: &serde_json::Value) -> i64 {
    let vertices = solid["vertices"].as_array().expect("vertices").len() as i64;
    let faces: Vec<Vec<usize>> = serde_json::from_value(solid["faces"].clone()).expect("faces");
    let mut edges = std::collections::HashSet::new();
    for f in &faces {
        for k in 0..f.len() {
            let (a, b) = (f[k], f[(k + 1) % f.len()]);
            edges.insert((a.min(b), a.max(b)));
        }
    }
    vertices - edges.len() as i64 + faces.len() as i64
}

/// Every polyhedron solid in a recorded node tree.
fn polyhedra(node: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
    match node {
        serde_json::Value::Object(map) => {
            if map.get("kind").and_then(|k| k.as_str()) == Some("polyhedron") {
                out.push(node.clone());
            }
            for value in map.values() {
                polyhedra(value, out);
            }
        }
        serde_json::Value::Array(items) => {
            for value in items {
                polyhedra(value, out);
            }
        }
        _ => {}
    }
}

fn cot(x: f64) -> f64 {
    1.0 / x.tan()
}

/// The blend arc chord count (steps of at most pi/16), as the recorder uses.
fn arc_count(sweep: f64) -> usize {
    ((sweep / (PI / 16.0)) - 1.0e-9).ceil().max(1.0) as usize
}

/// Area and first moment (about one face) of the chorded 90-degree fillet
/// section of radius r.
fn chorded_rim_section(r: f64) -> (f64, f64) {
    let n = arc_count(0.5 * PI);
    let mut pts = vec![(0.0, 0.0), (r, 0.0)];
    for k in 1..n {
        let a = -0.5 * PI - 0.5 * PI * k as f64 / n as f64;
        pts.push((r + r * a.cos(), r + r * a.sin()));
    }
    pts.push((0.0, r));
    let (mut area, mut moment) = (0.0, 0.0);
    for k in 0..pts.len() {
        let ((x0, y0), (x1, y1)) = (pts[k], pts[(k + 1) % pts.len()]);
        let cr = x0 * y1 - x1 * y0;
        area += cr;
        moment += (x0 + x1) * cr;
    }
    (area.abs() / 2.0, moment.abs() / 6.0)
}

/// The exact 90-degree fillet section: area and first moment about a face.
fn smooth_rim_section(r: f64) -> (f64, f64) {
    (r * r * (1.0 - PI / 4.0), r.powi(3) * (5.0 / 6.0 - PI / 4.0))
}

/// The chorded section area excess of a dihedral-phi fillet of radius r.
fn chord_excess(r: f64, phi: f64) -> f64 {
    let beta = PI - phi;
    let n = arc_count(beta) as f64;
    0.5 * r * r * (beta - n * (beta / n).sin())
}

/// Records a blend over a box and returns (removed by realize, recorded node).
fn box_blend(selector: &str, r: f64) -> (f64, serde_json::Value) {
    let v = door_json(&format!(
        r#"
b = bd.Box(4.0, 3.0, 2.0)
E = b.edges()
def pick(cx, cy, cz):
    return [e for e in E if (e.center() - bd.Vector(cx, cy, cz)).length < 1e-9][0]
edges = {selector}
out = bd.fillet(edges, {r})
print(json.dumps({{"node": door._kernel_node(out._node()), "base": door._kernel_node(b._node())}}))
"#
    ));
    let removed = realized_volume(&v["base"]) - realized_volume(&v["node"]);
    (removed, v["node"].clone())
}

fn one_composite(node: &serde_json::Value) -> serde_json::Value {
    let mut found = Vec::new();
    polyhedra(node, &mut found);
    assert_eq!(found.len(), 1, "one composite cutter");
    found.remove(0)
}

#[test]
fn two_top_fillets_at_a_box_corner_are_mitred_exactly() {
    // A union B = (A and u <= v) or (B and v <= u): each cell removes
    // A L - cot(theta/2) I at its mitred end (theta = 90 here).
    let r = 0.4;
    let (removed, node) = box_blend("[pick(0, 1.5, 1), pick(2, 0, 1)]", r);
    let cutter = one_composite(&node);
    assert_eq!(polyhedron_euler(&cutter), 2);
    let (a, i) = chorded_rim_section(r);
    let chorded = a * (4.0 + 3.0) - 2.0 * i;
    assert!((polyhedron_volume(&cutter) - chorded).abs() <= 1.0e-12 * chorded);
    assert!(
        (removed - chorded).abs() <= 1.0e-9 * chorded,
        "removed {removed}, chorded {chorded}"
    );
    let (a0, i0) = smooth_rim_section(r);
    let smooth = a0 * 7.0 - 2.0 * i0;
    assert!(removed > smooth && removed - smooth <= chord_excess(r, 0.5 * PI) * 7.0 + 1.0e-12);
}

#[test]
fn top_and_vertical_fillets_at_a_box_corner_are_mitred_exactly() {
    let r = 0.4;
    let (removed, node) = box_blend("[pick(0, 1.5, 1), pick(2, 1.5, 0)]", r);
    let (a, i) = chorded_rim_section(r);
    let chorded = a * (4.0 + 2.0) - 2.0 * i;
    assert!((polyhedron_volume(&one_composite(&node)) - chorded).abs() <= 1.0e-12 * chorded);
    assert!(
        (removed - chorded).abs() <= 1.0e-9 * chorded,
        "removed {removed}, chorded {chorded}"
    );
}

#[test]
fn box_top_rim_is_one_genus_one_cutter() {
    let r = 0.3;
    let (removed, node) = box_blend("[e for e in E if abs(e.center().Z - 1.0) < 1e-9]", r);
    let cutter = one_composite(&node);
    assert_eq!(polyhedron_euler(&cutter), 0, "a ring cutter is a torus");
    let (a, i) = chorded_rim_section(r);
    let chorded = a * 14.0 - 8.0 * i;
    assert!(
        (removed - chorded).abs() <= 1.0e-9 * chorded,
        "removed {removed}, chorded {chorded}"
    );
}

#[test]
fn three_fillets_at_a_box_corner_meet_a_rolling_ball_cell() {
    // Edge cells end on the planes through the ball centre; the corner cell
    // removes r^3 (cot(theta/2) - (pi - theta)/3) = r^3 (1 - pi/6) at 90 deg.
    let r = 0.4;
    let (removed, node) = box_blend("[pick(0, 1.5, 1), pick(2, 0, 1), pick(2, 1.5, 0)]", r);
    let cutter = one_composite(&node);
    assert_eq!(polyhedron_euler(&cutter), 2);
    // The cutter lies inside the box, so the realized removal is its volume.
    let own = polyhedron_volume(&cutter);
    assert!(
        (removed - own).abs() <= 1.0e-9 * own,
        "removed {removed}, cutter {own}"
    );
    let (a0, _) = smooth_rim_section(r);
    let smooth = a0 * (4.0 + 3.0 + 2.0 - 3.0 * r) + r.powi(3) * (1.0 - PI / 6.0);
    let step = 0.5 * PI / arc_count(0.5 * PI) as f64;
    let sphere_slack = 3.0 * (1.0 - (0.5 * step).cos()) * (PI / 2.0) * r.powi(3) / 3.0;
    let slack = chord_excess(r, 0.5 * PI) * 9.0 + sphere_slack;
    assert!(
        removed > smooth && removed - smooth <= slack,
        "removed {removed}, smooth {smooth}, slack {slack}"
    );
}

/// A regular hexagonal prism (side 10, height 8), blended through the door.
fn hexagon_blend(selector: &str, r: f64) -> (f64, serde_json::Value, Option<String>) {
    let v = door_json(&format!(
        r#"
pts = [(10.0 * math.cos(math.radians(60 * k)), 10.0 * math.sin(math.radians(60 * k))) for k in range(6)]
prism = bd.extrude(bd.make_face(bd.Polygon(*pts)), 8.0)
v0 = bd.Vector(10.0, 0.0, 8.0)
def at_v0(e):
    return (e.start_point() - v0).length < 1e-9 or (e.end_point() - v0).length < 1e-9
top = [e for e in prism.edges() if abs(e.center().Z - 8.0) < 1e-9]
vertical = [e for e in prism.edges() if abs(e.start_point().Z - e.end_point().Z) > 1e-9]
edges = {selector}
try:
    out = bd.fillet(edges, {r})
    print(json.dumps({{"node": door._kernel_node(out._node()), "base": door._kernel_node(prism._node()), "refused": None}}))
except Exception as exc:
    print(json.dumps({{"node": None, "base": None, "refused": type(exc).__name__ + ": " + str(exc)}}))
"#
    ));
    if !v["refused"].is_null() {
        return (
            0.0,
            serde_json::Value::Null,
            v["refused"].as_str().map(str::to_string),
        );
    }
    let removed = realized_volume(&v["base"]) - realized_volume(&v["node"]);
    (removed, v["node"].clone(), None)
}

#[test]
fn hexagon_top_rim_is_mitred_at_every_corner() {
    // P A - 2 sum cot(theta_i / 2) I with theta = 120 deg.
    let r = 1.0;
    let (removed, node, refused) = hexagon_blend("top", r);
    assert!(refused.is_none(), "{refused:?}");
    assert_eq!(polyhedron_euler(&one_composite(&node)), 0);
    let (a, i) = chorded_rim_section(r);
    let chorded = a * 60.0 - 12.0 * cot(PI / 3.0) * i;
    assert!(
        (removed - chorded).abs() <= 1.0e-9 * chorded,
        "removed {removed}, chorded {chorded}"
    );
}

#[test]
fn hexagon_corner_of_three_fillets_matches_the_closed_form() {
    // Rims: A (L - m) - cot(theta) I (free far end at an obtuse vertex),
    // vertical: a (h - r), corner: r^3 (cot(theta/2) - (pi - theta)/3).
    let r = 1.0;
    let theta = 2.0 * PI / 3.0;
    let (removed, _node, refused) = hexagon_blend(
        "[e for e in top if at_v0(e)] + [e for e in vertical if at_v0(e)]",
        r,
    );
    assert!(refused.is_none(), "{refused:?}");
    let (a0, i0) = smooth_rim_section(r);
    let m = r * cot(theta / 2.0);
    let a_v = r * r * (cot(theta / 2.0) - (PI - theta) / 2.0);
    let corner = r.powi(3) * (cot(theta / 2.0) - (PI - theta) / 3.0);
    let smooth = 2.0 * (a0 * (10.0 - m) - cot(theta) * i0) + a_v * (8.0 - r) + corner;
    let step = 0.5 * PI / arc_count(0.5 * PI) as f64;
    let sphere_slack = 3.0 * (1.0 - (0.5 * step).cos()) * (PI - theta) * r.powi(3) / 3.0;
    let slack = chord_excess(r, 0.5 * PI) * 22.0 + chord_excess(r, theta) * 8.0 + sphere_slack;
    assert!(
        removed > smooth && removed - smooth <= slack,
        "removed {removed}, smooth {smooth}, slack {slack}"
    );
}

#[test]
fn unequal_dihedral_corners_refuse_typed() {
    // A top edge (90 deg) and a vertical edge (120 deg) sharing a corner: no
    // single removal function, so no miter plane.
    let (_, _, refused) = hexagon_blend(
        "[e for e in top if at_v0(e)][:1] + [e for e in vertical if at_v0(e)]",
        1.0,
    );
    let refused = refused.expect("refuses");
    assert!(refused.starts_with("Refused"), "{refused}");
    assert!(refused.contains("different dihedral angles"), "{refused}");
}

/// Volume by 3-D ear clipping of every face loop (the measure the boolean's
/// result faces get; it under-reads thin curved bands, so it is compared
/// only with itself).
fn volume_3d(node: &serde_json::Value) -> f64 {
    let tree: truck123d::TreeNode = serde_json::from_value(node.clone()).expect("parses");
    let set = truck123d::realize::realize_tree(&tree).expect("realizes");
    let boundary = set.assembled().expect("one boundary");
    let vs = boundary.vertices();
    let mut v = 0.0;
    for face in boundary.faces() {
        for [i, j, k] in truck_shapeops::boolean::nassemble::triangulate_face(
            vs,
            face.outer_loop(),
            face.holes(),
        ) {
            let (a, b, c) = (vs[i], vs[j], vs[k]);
            v += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
        }
    }
    v
}

#[test]
fn bent_tube_constructs_inside_a_boolean() {
    // Line - quarter arc - line, subtracted from a block that contains it:
    // the pieces are one leaf, so the boolean sees one closed boundary. The
    // cut keeps every tube face (removed = the tube under the same measure),
    // the union is the block, and the leaf itself is within the chord
    // allowance of Pappus.
    let v = door_json(
        r#"
import os
os.environ["LOOK_ARC_PIECES"] = "1"
path = bd.FilletPolyline((0, 0, 0), (100, 0, 0), (100, 100, 0), radius=20)
sec = bd.Plane(origin=(0, 0, 0), z_dir=(1, 0, 0)) * bd.Circle(5)
tube = bd.sweep(sec, path).moved(bd.Location((5.0, 0.0, 0.0)))
block = bd.Box(140.0, 140.0, 30.0).moved(bd.Location((55.0, 45.0, 0.0)))
print(json.dumps({"kind": tube._solid["kind"], "tube": door._kernel_node(tube._node()),
                  "cut": door._kernel_node((block - tube)._node()),
                  "fuse": door._kernel_node((block + tube)._node()),
                  "block": door._kernel_node(block._node())}))
"#,
    );
    assert_eq!(v["kind"], "tube");
    let exact = PI * 25.0 * (80.0 + 80.0 + 20.0 * PI / 2.0);
    let leaf = realized_volume(&v["tube"]);
    assert!(
        leaf > 0.99 * exact && leaf <= exact,
        "leaf {leaf}, exact {exact}"
    );
    let block = 140.0 * 140.0 * 30.0;
    let removed = block - volume_3d(&v["cut"]);
    let tube_3d = volume_3d(&v["tube"]);
    assert!(
        (removed - tube_3d).abs() <= 1.0e-9 * block,
        "removed {removed}, tube {tube_3d}"
    );
    assert!((realized_volume(&v["fuse"]) - block).abs() <= 1.0e-9 * block);
}

/// The bent tube alone, placed, and inside a block: realized volumes, face
/// counts and the analytic facts, to separate a measure deficit from a
/// geometry one.
#[test]
#[ignore]
fn diag_tube_boolean_measure() {
    let out = run_door(
        r#"
import os
os.environ["LOOK_ARC_PIECES"] = "1"
path = bd.FilletPolyline((0, 0, 0), (100, 0, 0), (100, 100, 0), radius=20)
sec = bd.Plane(origin=(0, 0, 0), z_dir=(1, 0, 0)) * bd.Circle(5)
tube = bd.sweep(sec, path).moved(bd.Location((5.0, 0.0, 0.0)))
block = bd.Box(140.0, 140.0, 30.0).moved(bd.Location((55.0, 45.0, 0.0)))
straight = bd.sweep(sec, bd.Polyline((0, 0, 0), (100, 0, 0))).moved(bd.Location((5.0, 0.0, 0.0)))
print(json.dumps({"tube": door._kernel_node(tube._node()), "block": door._kernel_node(block._node()),
                  "cut": door._kernel_node((block - tube)._node()),
                  "fuse": door._kernel_node((block + tube)._node()),
                  "straight_cut": door._kernel_node((block - straight)._node()),
                  "straight": door._kernel_node(straight._node())}))
for name, shape in (("tube", tube), ("cut", block - tube), ("straight_cut", block - straight)):
    try:
        facts = json.loads(truck123d.bd_realize(json.dumps(door._kernel_node(shape._node()))))
        print("R7", name, json.dumps(facts.get("v6")))
    except Exception as exc:
        print("R7", name, "refused", exc)
"#,
    );
    for line in out.lines().filter(|l| l.starts_with("R7")) {
        println!("{line}");
    }
    let v: serde_json::Value =
        serde_json::from_str(out.lines().find(|l| l.starts_with('{')).expect("json"))
            .expect("json");
    for key in ["tube", "block", "cut", "fuse", "straight", "straight_cut"] {
        let tree: truck123d::TreeNode = serde_json::from_value(v[key].clone()).expect("parses");
        match truck123d::realize::realize_tree(&tree) {
            Ok(set) => {
                let faces = set.assembled().map(|b| b.faces().len()).unwrap_or(0);
                let mut v3 = 0.0;
                if let Some(boundary) = set.assembled() {
                    let vs = boundary.vertices();
                    for face in boundary.faces() {
                        for [i, j, k] in truck_shapeops::boolean::nassemble::triangulate_face(
                            vs,
                            face.outer_loop(),
                            face.holes(),
                        ) {
                            let (a, b, c) = (vs[i], vs[j], vs[k]);
                            v3 += (a[0] * (b[1] * c[2] - b[2] * c[1])
                                - a[1] * (b[0] * c[2] - b[2] * c[0])
                                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                                / 6.0;
                        }
                    }
                }
                println!(
                    "[{key}] faces {faces} volume {} volume3d {v3}",
                    realized_volume(&v[key])
                );
            }
            Err(e) => println!("[{key}] REFUSED {e}"),
        }
    }
    let exact = PI * 25.0 * (80.0 + 80.0 + 20.0 * PI / 2.0);
    println!("exact tube {exact}, straight {}", PI * 25.0 * 100.0);
}

/// A loft ending at a point (build123d `Vertex`): the cone from the apex over
/// the end ring, recorded with `LOOK_LOFT_APEX=1`.
fn apex_case(body: &str) -> serde_json::Value {
    door_json(&format!(
        r#"
import os
os.environ["LOOK_LOFT_APEX"] = "1"
{body}
"#
    ))
}

#[test]
fn square_apex_loft_is_a_pyramid_on_a_prism() {
    // Square side 4 at z = 0 and z = -2, apex at z = 3: 4^2 * 2 + 4^2 * 3 / 3.
    let v = apex_case(
        r#"
sq = lambda z: bd.Pos((0, 0, z)) * bd.Rectangle(4.0, 4.0)
out = bd.loft([sq(-2.0), sq(0.0), bd.Vertex(0.0, 0.0, 3.0)])
block = bd.Box(20.0, 20.0, 20.0)
print(json.dumps({"node": door._kernel_node(out._node()),
                  "cut": door._kernel_node((block - out)._node()),
                  "block": door._kernel_node(block._node())}))
"#,
    );
    let exact = 16.0 * 2.0 + 16.0 * 3.0 / 3.0;
    let got = realized_volume(&v["node"]);
    assert!(
        (got - exact).abs() <= 1.0e-9 * exact,
        "got {got}, exact {exact}"
    );
    let removed = 8000.0 - volume_3d(&v["cut"]);
    assert!(
        (removed - exact).abs() <= 1.0e-9 * 8000.0,
        "removed {removed}, exact {exact}"
    );
}

#[test]
fn circular_apex_loft_is_a_cone_on_a_cylinder() {
    let v = apex_case(
        r#"
circ = lambda z: bd.Pos((0, 0, z)) * bd.Circle(2.0)
out = bd.loft([bd.Vertex(0.0, 0.0, -4.0), circ(0.0), circ(5.0)])
print(json.dumps({"node": door._kernel_node(out._node())}))
"#,
    );
    let exact = PI * 4.0 * 5.0 + PI * 4.0 * 4.0 / 3.0;
    let got = realized_volume(&v["node"]);
    assert!(
        got > 0.98 * exact && got <= exact * 1.0001,
        "got {got}, exact {exact}"
    );
}

#[test]
fn an_apex_section_refuses_without_the_opt_in() {
    let v = door_json(
        r#"
sq = lambda z: bd.Pos((0, 0, z)) * bd.Rectangle(4.0, 4.0)
import os
os.environ.pop("LOOK_LOFT_APEX", None)
sections = [sq(-2.0), sq(0.0)]
plain = refuses(lambda: bd.loft(sections))
r = refuses(lambda: bd.loft(sections + [bd.Vertex(0.0, 0.0, 3.0)]))
print(json.dumps({"refused": r, "plain": plain}))
"#,
    );
    assert!(
        v["plain"].is_null(),
        "the same loft without the apex records"
    );
    assert_eq!(v["refused"], "Refused");
}

#[test]
fn a_plane_through_the_apex_faces_cuts_an_exact_frustum() {
    // The cover traces the cut across the collapsed-side faces: prism 32 plus
    // the frustum 16 - 16/8 under z = 1.5.
    let v = apex_case(
        r#"
sq = lambda z: bd.Pos((0, 0, z)) * bd.Rectangle(4.0, 4.0)
out = bd.loft([sq(-2.0), sq(0.0), bd.Vertex(0.0, 0.0, 3.0)])
block = bd.Box(20.0, 20.0, 6.5).moved(bd.Location((0.0, 0.0, -1.75)))
print(json.dumps({"node": door._kernel_node((out & block)._node())}))
"#,
    );
    let exact = 32.0 + 16.0 - 2.0;
    let got = volume_3d(&v["node"]);
    assert!(
        (got - exact).abs() <= 1.0e-9 * exact,
        "got {got}, exact {exact}"
    );
}

#[test]
fn f14d_apex_loft_classifies_an_interior_box() {
    // The airframe loft's apex and first two spline stations, in local coordinates.
    let nose: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/f14d_airframe_nose.tree.json"))
            .expect("recorded airframe nose");
    let intersection = serde_json::json!({
        "boolean": {
            "mode": "intersect",
            "a": nose,
            "b": {"part": {
                "solid": {"kind": "box", "length": 4, "width": 4, "height": 4},
                "x": 65, "y": 0, "z": -110, "rz": 0
            }}
        }
    });
    let volume = volume_3d(&intersection);
    assert!((volume - 64.0).abs() < 1.0e-8, "volume {volume}");
}

#[test]
fn faceted_rounded_edge_distinguishes_touch_from_a_shallow_cut() {
    let shapes = door_json(
        r#"
a, b, c = (0, 0, 0), (4, 0, 0), (4, 3, 0)
d, e = (3, 4, 0), (0, 4, 0)
mid = 3 + math.sqrt(0.5)
outline = bd.Wire([
    bd.Edge.make_line(a, b), bd.Edge.make_line(b, c), bd.ThreePointArc(c, (mid, mid, 0), d),
    bd.Edge.make_line(d, e), bd.Edge.make_line(e, a),
])
rounded = bd.extrude(bd.Face(outline), amount=4)

def diagonal_tool(depth):
    centre = 3 + (11 - depth) * math.sqrt(0.5)
    return bd.Pos(centre, centre, 2) * bd.Rot(0, 0, 45) * bd.Box(20, 20, 20)

print(json.dumps({
    key: door._kernel_node(shape._node())
    for key, shape in {
        "whole": rounded,
        "half": rounded & bd.Box(20, 20, 4),
        "touch": rounded - diagonal_tool(0),
        "shallow": rounded - diagonal_tool(0.02),
    }.items()
}))
"#,
    );
    let whole = volume_3d(&shapes["whole"]);
    let half = volume_3d(&shapes["half"]);
    let touch = volume_3d(&shapes["touch"]);
    let shallow = volume_3d(&shapes["shallow"]);
    let analytic_whole = 4.0 * (15.0 + PI / 4.0);
    let chord_offset = 0.98_f64;
    let analytic_slice =
        4.0 * (chord_offset.acos() - chord_offset * (1.0 - chord_offset.powi(2)).sqrt());
    assert!((whole - analytic_whole).abs() < 0.002, "volume {whole}");
    assert!((2.0 * half - whole).abs() < 1.0e-8, "half {half}");
    assert!((touch - whole).abs() < 1.0e-8, "touch {touch}");
    assert!(
        ((whole - shallow) - analytic_slice).abs() < 0.0006,
        "removed {}, expected {analytic_slice}",
        whole - shallow
    );
}

/// Realizes every placed part of a recorded tree (path in LOOK_DIAG_TREE) on
/// its own and prints each face that carries a spline-class edge but no net.
#[test]
#[ignore]
fn diag_uncarried_spline_faces() {
    let Ok(path) = std::env::var("LOOK_DIAG_TREE") else {
        return;
    };
    let text = std::fs::read_to_string(&path).expect("tree file");
    let tree: serde_json::Value = serde_json::from_str(&text).expect("tree json");
    let mut parts = Vec::new();
    fn walk(n: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
        match n {
            serde_json::Value::Object(map) => {
                if map.contains_key("part") {
                    out.push(n.clone());
                    return;
                }
                for v in map.values() {
                    walk(v, out);
                }
            }
            serde_json::Value::Array(items) => {
                for v in items {
                    walk(v, out);
                }
            }
            _ => {}
        }
    }
    walk(&tree, &mut parts);
    let mut reported = 0;
    let (mut parsed, mut realized) = (0, 0);
    for (index, part) in parts.iter().enumerate() {
        let Ok(node) = serde_json::from_value::<truck123d::TreeNode>(part.clone()) else {
            continue;
        };
        parsed += 1;
        let set = match truck123d::realize::realize_tree(&node) {
            Ok(set) => set,
            Err(e) => {
                let solid = &part["part"]["solid"];
                let shape: Vec<usize> = solid["sections"]
                    .as_array()
                    .map(|s| s.iter().map(|x| x.as_array().map_or(0, Vec::len)).collect())
                    .unwrap_or_default();
                let text = format!("{e}");
                println!(
                    "REFUSED part {index} {} sections={shape:?}: {}",
                    solid["kind"].as_str().unwrap_or("?"),
                    &text[..text.len().min(300)]
                );
                continue;
            }
        };
        realized += 1;
        let Some(boundary) = set.assembled() else {
            continue;
        };
        for (face_index, face) in boundary.faces().iter().enumerate() {
            let spline = face
                .carriers()
                .iter()
                .any(|c| *c == truck_shapeops::boolean::nary::CarrierClass::Spline);
            if spline && face.net().is_none() && reported < 12 {
                reported += 1;
                let solid = &part["part"]["solid"];
                let kind = solid["kind"].as_str().unwrap_or("?");
                let shape: Vec<usize> = solid["sections"]
                    .as_array()
                    .map(|s| s.iter().map(|x| x.as_array().map_or(0, Vec::len)).collect())
                    .unwrap_or_default();
                let kinds: std::collections::BTreeSet<String> = solid["sections"]
                    .as_array()
                    .map(|s| {
                        s.iter()
                            .flat_map(|x| x.as_array().cloned().unwrap_or_default())
                            .filter_map(|e| e["kind"].as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                println!(
                    "UNCARRIED part {index} {kind} sections={shape:?} kinds={kinds:?} face {face_index} loop {}",
                    face.outer_loop().len()
                );
            }
        }
    }
    println!(
        "checked {} parts ({parsed} parsed, {realized} realized), {reported} uncarried faces reported",
        parts.len()
    );
}
