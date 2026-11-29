//! Edge blends by exact cutters, planar split, slots, Bezier edges, sweeps
//! built as one exact tube, and the build123d `Solid` constructors: each
//! recorded by the door and realized, against closed-form answers.
//!
//! Tests:
//!   1. `box_top_chamfer_removes_the_known_volume`
//!   2. `hexagon_vertical_edge_fillets_remove_the_known_volume`
//!   3. `hexagon_top_rim_chamfer_matches_the_inset_formula`
//!   4. `cylinder_rim_fillet_matches_pappus`
//!   5. `split_keeps_the_half_on_the_plane_normal_side`
//!   6. `slot_and_bezier_are_exact_carriers`
//!   7. `arc_path_sweep_is_a_torus_piece`
//!   8. `spline_sweep_biarcs_stay_within_tolerance`
//!   9. `three_fillets_at_a_corner_construct_and_make_cylinder_sits_on_its_plane`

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
        let staging = std::env::temp_dir().join(format!(
            "truck123d_long_tail_cutters_{}",
            std::process::id()
        ));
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

#[test]
fn box_top_chamfer_removes_the_known_volume() {
    // The motorbike idiom: a moved box, its top edges picked by world centre,
    // chamfered through the Shape method.
    let v = door_json(
        r#"
case = bd.Box(40.0, 30.0, 20.0).moved(bd.Location((5.0, -3.0, 7.0)))
edges = [e for e in case.edges() if abs(e.center().Z - (7.0 + 10.0)) < 1e-6]
out = case.chamfer(4.0, None, edges)
print(json.dumps({"n": len(edges), "node": door._kernel_node(out._node())}))
"#,
    );
    assert_eq!(v["n"], 4);
    let (l, w, h, d) = (40.0, 30.0, 20.0, 4.0);
    let exact = l * w * h - d * d * (l + w) + 4.0 * d * d * d / 3.0;
    let got = realized_volume(&v["node"]);
    assert!(
        (got - exact).abs() <= 1.0e-6 * exact,
        "got {got}, exact {exact}"
    );
}

#[test]
fn hexagon_vertical_edge_fillets_remove_the_known_volume() {
    // Each vertical edge of interior angle theta, filleted by r, removes
    // r^2 (cot(theta / 2) - (pi - theta) / 2) per unit height. The top rim
    // (fillets sharing corners) records as one composite cutter.
    let v = door_json(
        r#"
pts = [(10.0 * math.cos(math.radians(60 * k)), 10.0 * math.sin(math.radians(60 * k))) for k in range(6)]
prism = bd.extrude(bd.make_face(bd.Polygon(*pts)), 8.0)
vertical = prism.edges().filter_by(bd.Axis.Z)
out = bd.fillet(vertical, 1.5)
top = [e for e in prism.edges() if abs(e.center().Z - 8.0) < 1e-9]
r = refuses(lambda: bd.fillet(top, 1.0))
print(json.dumps({"n": len(vertical), "refused": r, "node": door._kernel_node(out._node()),
                  "base": door._kernel_node(prism._node())}))
"#,
    );
    assert_eq!(v["n"], 6);
    assert!(
        v["refused"].is_null(),
        "the mitred top rim records: {}",
        v["refused"]
    );
    let (r, h, theta) = (1.5_f64, 8.0_f64, 2.0 * PI / 3.0);
    let per_corner = r * r * (1.0 / (0.5 * theta).tan() - 0.5 * (PI - theta)) * h;
    let removed = 6.0 * per_corner;
    let got = realized_volume(&v["base"]) - realized_volume(&v["node"]);
    // The arcs are chorded: each removes at most the chord segments' area more.
    let arc = PI - theta;
    let chords = (arc / (PI / 16.0)).ceil();
    let step = arc / chords;
    let slack = 6.0 * chords * 0.5 * r * r * (step - step.sin()) * h + 1.0e-9;
    assert!(
        (got - removed).abs() <= slack,
        "removed {got}, exact {removed}, slack {slack}"
    );
}

#[test]
fn hexagon_top_rim_chamfer_matches_the_inset_formula() {
    // A convex prism's whole top rim chamfered by d removes
    // P d^2 / 2 - (sum cot(theta_i / 2)) d^3 / 3 (the inner parallel polygon).
    let v = door_json(
        r#"
pts = [(10.0 * math.cos(math.radians(60 * k)), 10.0 * math.sin(math.radians(60 * k))) for k in range(6)]
prism = bd.extrude(bd.make_face(bd.Polygon(*pts)), 8.0)
top = [e for e in prism.edges() if abs(e.center().Z - 8.0) < 1e-9]
out = bd.chamfer(top, 2.0)
print(json.dumps({"n": len(top), "node": door._kernel_node(out._node()),
                  "base": door._kernel_node(prism._node())}))
"#,
    );
    assert_eq!(v["n"], 6);
    let (side, d) = (10.0_f64, 2.0_f64);
    let perimeter = 6.0 * side;
    let k = 6.0 / (PI / 3.0).tan();
    let removed = perimeter * d * d / 2.0 - k * d * d * d / 3.0;
    let base = realized_volume(&v["base"]);
    let got = base - realized_volume(&v["node"]);
    assert!(
        (got - removed).abs() <= 1.0e-6 * removed,
        "removed {got}, exact {removed}"
    );
}

#[test]
fn cylinder_rim_fillet_matches_pappus() {
    let v = door_json(
        r#"
c = bd.Cylinder(10.0, 12.0)
rims = c.edges().filter_by(bd.GeomType.CIRCLE)
top = rims > bd.Axis.Z
out = bd.fillet(top, 2.0)
print(json.dumps({"n": len(rims), "node": door._kernel_node(out._node()),
                  "base": door._kernel_node(c._node())}))
"#,
    );
    assert_eq!(v["n"], 2);
    let (big_r, r) = (10.0_f64, 2.0_f64);
    let area = r * r * (1.0 - PI / 4.0);
    let centroid = r * (5.0 / 6.0 - PI / 4.0) / (1.0 - PI / 4.0);
    let removed = 2.0 * PI * (big_r - centroid) * area;
    let got = realized_volume(&v["base"]) - realized_volume(&v["node"]);
    // Faceted at the ring's 32 steps and the profile's chords.
    assert!(
        got > 0.97 * removed && got < 1.02 * removed,
        "removed {got}, exact {removed}"
    );
}

#[test]
fn split_keeps_the_half_on_the_plane_normal_side() {
    let v = door_json(
        r#"
b = bd.Box(4.0, 6.0, 8.0)
top = bd.split(b, bisect_by=bd.Plane.XY.offset(1.0), keep=bd.Keep.TOP)
both = b.split(bd.Plane.XY, keep=bd.Keep.BOTH)
print(json.dumps({"top": door._kernel_node(top._node()), "both": len(both.children)}))
"#,
    );
    assert_eq!(v["both"], 2);
    let got = realized_volume(&v["top"]);
    let exact = 4.0 * 6.0 * 3.0;
    assert!(
        (got - exact).abs() <= 1.0e-9 * exact,
        "got {got}, exact {exact}"
    );
}

#[test]
fn slot_and_bezier_are_exact_carriers() {
    let v = door_json(
        r#"
slot = bd.SlotOverall(20.0, 6.0)
kinds = [e.kind for e in slot.edges]
cc = bd.SlotCenterToCenter(14.0, 6.0)
same = [door._edge3(a) for a in slot.edges] == [door._edge3(b) for b in cc.edges]
cp = [door._edge3(e) for e in bd.SlotCenterPoint((5.0, 0.0), (12.0, 0.0), 6.0).edges]
q = [(0.0, 0.0, 0.0), (1.0, 2.0, 0.5), (3.0, 2.5, -1.0), (4.0, 0.0, 2.0)]
bez = bd.Bezier(*q)
err = 0.0
for i in range(21):
    t = i / 20
    w = [(1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3]
    exact = [sum(w[k] * q[k][c] for k in range(4)) for c in range(3)]
    p = bez @ t
    err = max(err, max(abs(p.X - exact[0]), abs(p.Y - exact[1]), abs(p.Z - exact[2])))
print(json.dumps({"kinds": kinds, "same": same, "cp_x": [cp[1]["center"][0], cp[3]["center"][0]],
                  "bez_err": err}))
"#,
    );
    assert_eq!(
        v["kinds"],
        serde_json::json!(["line", "arc", "line", "arc"])
    );
    assert_eq!(v["same"], true);
    assert_eq!(v["cp_x"], serde_json::json!([12.0, -2.0]));
    assert!(v["bez_err"].as_f64().expect("err") < 1.0e-12, "{v}");
}

#[test]
fn arc_path_sweep_is_a_torus_piece() {
    // A circle swept along line - quarter arc - line: one tube whose two
    // straight runs and torus piece share their joint circles; Pappus gives
    // the volume.
    let v = door_json(
        r#"
import os
os.environ.pop("LOOK_ARC_PIECES", None)
os.environ.pop("LOOK_NO_ARC_PIECES", None)
path = bd.FilletPolyline((0, 0, 0), (100, 0, 0), (100, 100, 0), radius=20)
sec = bd.Plane(origin=(0, 0, 0), z_dir=(1, 0, 0)) * bd.Circle(5)
out = bd.sweep(sec, path)
os.environ["LOOK_NO_ARC_PIECES"] = "1"
station_loft = bd.sweep(sec, path)
print(json.dumps({"kind": out._solid["kind"], "pieces": [p["kind"] for p in out._solid["pieces"]],
                  "node": door._kernel_node(out._node()), "rollback": station_loft._solid["kind"]}))
"#,
    );
    assert_eq!(v["kind"], "tube");
    assert_eq!(v["rollback"], "loft");
    assert_eq!(v["pieces"], serde_json::json!(["line", "arc", "line"]));
    let s = 5.0_f64;
    let exact = PI * s * s * (80.0 + 80.0 + 20.0 * PI / 2.0);
    let got = realized_volume(&v["node"]);
    assert!(
        got > 0.97 * exact && got <= exact + 1.0e-6,
        "got {got}, exact {exact}"
    );
}

#[test]
fn spline_sweep_biarcs_stay_within_tolerance() {
    let v = door_json(
        r#"
import os
os.environ.pop("LOOK_ARC_PIECES", None)
os.environ.pop("LOOK_NO_ARC_PIECES", None)
path = bd.Spline((0, 0, 0), (60, 40, 10), (140, -20, 30), (200, 10, 0))
t0 = path % 0
sec = bd.Plane(origin=(0, 0, 0), z_dir=t0) * bd.Circle(4)
out = bd.sweep(sec, path)
f = out._intent_fidelity
length = 0.0
prev = path @ 0
for i in range(1, 4001):
    p = path @ (i / 4000)
    length += math.dist((p.X, p.Y, p.Z), (prev.X, prev.Y, prev.Z))
    prev = p
print(json.dumps({"tol": f["tolerance"], "dev": f["max_centreline_deviation"],
                  "turn": f["max_tangent_deviation_deg"],
                  "pieces": len(out.children[0]._solid["pieces"]),
                  "length": length, "node": door._kernel_node(out._node())}))
"#,
    );
    let tol = v["tol"].as_f64().expect("tol");
    let dev = v["dev"].as_f64().expect("dev");
    let turn = v["turn"].as_f64().expect("turn").to_radians();
    // Each sample satisfies dev + size * sin(turn) <= tol; the record keeps the
    // two maxima, which may come from different samples, so each is bounded.
    assert!(dev <= tol && 4.0 * turn.sin() <= tol, "{v}");
    assert!(v["pieces"].as_u64().expect("pieces") >= 2);
    let length = v["length"].as_f64().expect("length");
    let exact = PI * 16.0 * length;
    let got = realized_volume(&v["node"]);
    assert!(
        got > 0.97 * exact && got < 1.01 * exact,
        "got {got}, exact {exact}"
    );
}

#[test]
fn three_fillets_at_a_corner_construct_and_make_cylinder_sits_on_its_plane() {
    let v = door_json(
        r#"
b = bd.Box(2.0, 2.0, 2.0)
corner = bd.Vector(1, 1, 1)
three = [e for e in b.edges()
         if (e.start_point() - corner).length < 1e-9 or (e.end_point() - corner).length < 1e-9]
r = refuses(lambda: bd.fillet(three, 0.2))
cyl = bd.Solid.make_cylinder(2.0, 10.0, bd.Plane(origin=(0, 0, 5), z_dir=(0, 0, 1)))
print(json.dumps({"n": len(three), "refused": r, "z": cyl._z}))
"#,
    );
    assert_eq!(v["n"], 3);
    assert!(
        v["refused"].is_null(),
        "the rolling-ball corner records: {}",
        v["refused"]
    );
    assert_eq!(v["z"], 10.0);
}
