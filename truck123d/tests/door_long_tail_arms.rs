//! Door authoring arms that used to drop an option silently: each option is
//! now either answered exactly or refused typed.
//!
//! Tests:
//!   1. `fillet_polyline_off_the_xy_plane_keeps_its_height`
//!   2. `fillet_polyline_3d_corner_is_tangent_and_continuous`
//!   3. `extrude_taper_refuses_and_zero_taper_records`
//!   4. `extrude_dir_along_and_against_the_normal`
//!   5. `extrude_dir_on_a_region_boolean_uses_the_face_normal`
//!   6. `sweep_frenet_refuses_a_non_circular_section`
//!   7. `spline_sweep_stations_lie_on_the_spline_at_arc_density`
//!   8. `three_sample_spline_position_and_tangent_cover_the_whole_path`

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
            std::env::temp_dir().join(format!("truck123d_door_long_tail_{}", std::process::id()));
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
fn run_door(body: &str) -> String {
    let script = format!(
        "import json, math, sys\nsys.path.insert(0, sys.argv[1])\nimport door\n\
         import truck123d\ndoor._T123D = truck123d\nbd = door._build_truck_module()\n\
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

#[test]
fn fillet_polyline_off_the_xy_plane_keeps_its_height() {
    let out = run_door(
        r#"
w0 = bd.FilletPolyline((0,0,0),(10,0,0),(10,8,0),(0,8,0), radius=2, close=True)
w5 = bd.FilletPolyline((0,0,5),(10,0,5),(10,8,5),(0,8,5), radius=2, close=True)
assert [e.kind for e in w0.edges] == [e.kind for e in w5.edges]
for e0, e5 in zip(w0.edges, w5.edges):
    for t in (0.0, 0.3, 1.0):
        p0 = e0.position_at(t).to_tuple(); p5 = e5.position_at(t).to_tuple()
        assert abs(p0[0]-p5[0]) < 1e-12 and abs(p0[1]-p5[1]) < 1e-12, (p0, p5)
        assert abs(p5[2]-5.0) < 1e-12, p5
print("ok")
"#,
    );
    assert_eq!(out.trim(), "ok");
}

#[test]
fn fillet_polyline_3d_corner_is_tangent_and_continuous() {
    let out = run_door(
        r#"
w = bd.FilletPolyline((0,0,0),(10,0,0),(10,10,10),(0,10,20), radius=3)
es = w.edges
assert [e.kind for e in es] == ["line","arc","line","arc","line"], [e.kind for e in es]
def unit(v):
    n = math.sqrt(sum(c*c for c in v)); return tuple(c/n for c in v)
def tangent(e, t, h=1e-7):
    lo, hi = max(t - h, 0.0), min(t + h, 1.0)
    p, q = e.position_at(lo).to_tuple(), e.position_at(hi).to_tuple()
    return unit(tuple(q[i] - p[i] for i in range(3)))
for a, b in zip(es, es[1:]):
    pa = a.position_at(1.0).to_tuple(); pb = b.position_at(0.0).to_tuple()
    assert max(abs(pa[i]-pb[i]) for i in range(3)) < 1e-9, (pa, pb)
    ta = tangent(a, 1.0); tb = tangent(b, 0.0)
    assert max(abs(ta[i]-tb[i]) for i in range(3)) < 1e-5, (a.kind, b.kind, ta, tb)
for e in es:
    if e.kind == "arc":
        c = e.center.to_tuple()
        for t in (0.0, 0.5, 1.0):
            assert abs(math.dist(e.position_at(t).to_tuple(), c) - 3.0) < 1e-9
print("ok")
"#,
    );
    assert_eq!(out.trim(), "ok");
}

#[test]
fn tapered_extrude_is_the_exact_frustum() {
    // A tapered square is the frustum h/3 (A1 + A2 + sqrt(A1 A2)), a tapered
    // circle the cone frustum, both exact on the facts path; a taper that
    // collapses the profile refuses; taper=0 is the plain prism.
    let out = run_door(
        r#"
door._REALIZE = False
f = bd.make_face(bd.Polyline((0,0),(10,0),(10,10),(0,10), close=True))
p = bd.extrude(f, 5.0, taper=10)
assert p._node()["part"]["solid"]["kind"] == "loft"
d = 5*math.tan(math.radians(10)); a1 = 100.0; a2 = (10 - 2*d)**2
v = json.loads(truck123d.bd_facts(json.dumps(door._kernel_node(p._node()))))["volume"]
want = 5/3*(a1 + a2 + math.sqrt(a1*a2))
assert abs(v - want) <= 1e-9 * want, (v, want)
c = bd.extrude(bd.make_face(bd.Circle(4)), 6.0, taper=5)
R, r = 4.0, 4.0 - 6*math.tan(math.radians(5))
v = json.loads(truck123d.bd_facts(json.dumps(door._kernel_node(c._node()))))["volume"]
want = math.pi*6/3*(R*R + R*r + r*r)
assert abs(v - want) <= 1e-9 * want, (v, want)
assert bd.extrude(f, 2.0, taper=0)._node()["part"]["solid"]["kind"] == "prism"
print(refuses(lambda: bd.extrude(bd.make_face(bd.Polyline((0,0),(6,0),(0,6), close=True)), 10, taper=30)))
print(refuses(lambda: bd.extrude(f, 2.0, taper=5, both=True)))
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, ["Refused", "Refused"]);
}

#[test]
fn extrude_dir_along_and_against_the_normal() {
    let out = run_door(
        r#"
f = bd.Plane.YZ.offset(5) * bd.make_face(bd.Polyline((0,0),(4,0),(4,3),(0,3), close=True))
plain = json.dumps(bd.extrude(f, 2.0)._node(), sort_keys=True)
along = json.dumps(bd.extrude(f, 2.0, dir=(1,0,0))._node(), sort_keys=True)
against = json.dumps(bd.extrude(f, 2.0, dir=(-1,0,0))._node(), sort_keys=True)
minus = json.dumps(bd.extrude(f, -2.0)._node(), sort_keys=True)
print(plain == along, against == minus, against != plain)
print(refuses(lambda: bd.extrude(f, 2.0, dir=(1,1,0))))
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "True True True");
    assert_eq!(lines[1], "Refused");
}

#[test]
fn extrude_dir_on_a_region_boolean_uses_the_face_normal() {
    let out = run_door(
        r#"
a = bd.Plane.YZ.offset(5) * bd.make_face(bd.Polyline((0,0),(3,0),(3,2),(0,2), close=True))
b = bd.Plane.YZ.offset(5) * bd.make_face(bd.Polyline((1,0.5),(2,0.5),(2,1.5),(1,1.5), close=True))
plain = json.dumps(bd.extrude(a - b, 2.0)._node(), sort_keys=True)
along = json.dumps(bd.extrude(a - b, 2.0, dir=(1,0,0))._node(), sort_keys=True)
print(plain == along)
"#,
    );
    assert_eq!(out.trim(), "True");
}

#[test]
fn sweep_along_a_fillet_polyline_places_every_station_on_the_path() {
    let out = run_door(
        r#"
import os
os.environ["LOOK_NO_ARC_PIECES"] = "1"
path = bd.FilletPolyline((0,0,0),(100,0,0),(100,100,0), radius=20)
sec = bd.Plane(origin=(0,0,0), z_dir=(1,0,0)) * bd.Circle(5)
node = bd.sweep(sec, path)._node()
solid = node["part"]["solid"]
assert solid["kind"] == "loft" and not solid["closed"], solid["kind"]
secs = solid["sections"]
# line (2 stations) + arc of 90 degrees at 11.25-degree steps (8 more) + line (1 more)
assert len(secs) == 11, len(secs)
for s in secs:
    c, n = s[0]["center"], s[0]["normal"]
    x, y = c[0], c[1]
    if x <= 80.0:
        on = abs(y) < 1e-9 and abs(n[0] - 1.0) < 1e-12
    elif y >= 20.0:
        on = abs(x - 100.0) < 1e-9 and abs(n[1] - 1.0) < 1e-12
    else:
        d = math.hypot(x - 80.0, y - 20.0)
        radial = ((x - 80.0) / d, (y - 20.0) / d)
        on = abs(d - 20.0) < 1e-9 and abs(radial[0]*n[0] + radial[1]*n[1]) < 1e-9
    assert on, (c, n)
print("ok")
"#,
    );
    assert_eq!(out.trim(), "ok");
}

#[test]
fn sharp_polyline_sweeps_miter_with_transition_right() {
    // A section centred on the path: every mitered run is cut through the
    // section's centroid, so the volume is area x centreline length exactly
    // (planar L, non-planar 3-run path, an oblique 3-D corner). ROUND, the
    // default TRANSFORMED and a circle section at a sharp corner refuse.
    let out = run_door(
        r#"
door._REALIZE = False
def vol(part):
    return json.loads(truck123d.bd_facts(json.dumps(door._kernel_node(part._node()))))["volume"]
def close(a, b):
    assert abs(a - b) <= 1e-9 * b, (a, b)
sq = bd.Plane(origin=(0,0,0), z_dir=(1,0,0)) * bd.Rectangle(2, 2)
R = bd.Transition.RIGHT
close(vol(bd.sweep(sq, bd.Polyline((0,0,0),(10,0,0),(10,10,0)), transition=R)), 80.0)
close(vol(bd.sweep(sq, bd.Polyline((0,0,0),(10,0,0),(10,10,0),(10,10,10)), transition=R)), 120.0)
legs = 10.0 + math.sqrt(25 + 64 + 9)
close(vol(bd.sweep(sq, bd.Polyline((0,0,0),(10,0,0),(15,8,3)), transition=R)), 4.0 * legs)
sharp = bd.Polyline((0,0,0),(100,0,0),(100,100,0))
print(refuses(lambda: bd.sweep(sq, sharp, transition=bd.Transition.ROUND)))
print(refuses(lambda: bd.sweep(sq, sharp)))
circle = bd.Plane(origin=(0,0,0), z_dir=(1,0,0)) * bd.Circle(5)
print(refuses(lambda: bd.sweep(circle, sharp, transition=R)))
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, ["Refused", "Refused", "Refused"]);
}

#[test]
fn three_point_and_center_arcs_are_exact() {
    let out = run_door(
        r#"
a = bd.ThreePointArc((10,0,0),(0,10,0),(-10,0,0))
assert max(abs(v) for v in a.center.to_tuple()) < 1e-12 and abs(a.radius - 10) < 1e-12
assert max(abs(p - q) for p, q in zip(a.position_at(0.5).to_tuple(), (0,10,0))) < 1e-9
assert max(abs(p - q) for p, q in zip(a.position_at(1.0).to_tuple(), (-10,0,0))) < 1e-9
b = bd.ThreePointArc((10,0,0),(0,-10,0),(-10,0,0))
assert max(abs(p - q) for p, q in zip(b.position_at(0.5).to_tuple(), (0,-10,0))) < 1e-9
c = bd.CenterArc((1,2,0), 3, 30, -60)
start = (1 + 3*math.cos(math.radians(30)), 2 + 3*math.sin(math.radians(30)), 0)
end = (1 + 3*math.cos(math.radians(-30)), 2 + 3*math.sin(math.radians(-30)), 0)
assert max(abs(p - q) for p, q in zip(c.position_at(0.0).to_tuple(), start)) < 1e-9
assert max(abs(p - q) for p, q in zip(c.position_at(1.0).to_tuple(), end)) < 1e-9
print("ok")
"#,
    );
    assert_eq!(out.trim(), "ok");
}

#[test]
fn vertex_fillet_of_a_face_extrudes_and_revolves_exactly() {
    // The legacy facts path integrates line and arc edges exactly: a
    // rectangle with all four corners rounded has area w h - (4 - pi) r^2,
    // and revolved about z its centroid radius is unchanged (Pappus).
    let out = run_door(
        r#"
door._REALIZE = False
w, h, r = 10.0, 6.0, 1.5
area = w*h - (4 - math.pi)*r*r
f = bd.make_face(bd.Polyline((0,0),(w,0),(w,h),(0,h), close=True))
g = bd.fillet(f.vertices(), r)
assert [e.kind for e in g.edges] == ["line", "arc"] * 4, [e.kind for e in g.edges]
v = json.loads(truck123d.bd_facts(json.dumps(door._kernel_node(bd.extrude(g, 2.0)._node()))))["volume"]
assert abs(v - 2*area) <= 1e-9 * v, (v, 2*area)
f2 = bd.make_face(bd.Polyline((5,0),(15,0),(15,6),(5,6), close=True))
solid = bd.revolve(bd.Plane.XZ * bd.fillet(f2.vertices(), r), axis=bd.Axis.Z, revolution_arc=360)
node = door._kernel_node(solid._node())
assert sum(1 for e in node["part"]["solid"]["profile"] if e["kind"] == "arc") == 4
v2 = json.loads(truck123d.bd_facts(json.dumps(node)))["volume"]
assert abs(v2 - 2*math.pi*10*area) <= 1e-9 * v2, (v2, 2*math.pi*10*area)
print(refuses(lambda: bd.fillet(f.vertices(), 3.5)))
"#,
    );
    assert_eq!(
        out.trim(),
        "ValueError",
        "an oversized radius raises like OCC"
    );
}

#[test]
fn scale_records_a_local_scale_and_refuses_what_it_cannot_express() {
    let out = run_door(
        r#"
ball = bd.Pos(10, 0, 0) * bd.Sphere(2)
e = bd.scale(ball, (3, 1.5, 0.5))
node = e._node()["part"]
assert node["scale"] == [3.0, 1.5, 0.5], node
assert (node["x"], node["y"], node["z"]) == (30.0, 0.0, 0.0), node
moved = bd.Pos(0, 5, 0) * e
m = moved._node()["part"]
assert m["scale"] == [3.0, 1.5, 0.5] and m["y"] == 5.0, m
u = bd.scale(bd.Rot(0, 0, 30) * bd.Box(1, 2, 3), 2)
assert u._node()["part"]["scale"] == [2.0, 2.0, 2.0]
print(refuses(lambda: bd.scale(bd.Rot(0, 0, 30) * bd.Box(1, 2, 3), (1, 2, 3))))
print(refuses(lambda: bd.scale(bd.Sphere(1), (1, -1, 1))))
print(refuses(lambda: bd.scale(bd.Sphere(1), 0)))
print("unscaled" if "scale" not in bd.Sphere(1)._node()["part"] else "leak")
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, ["Refused", "Refused", "Refused", "unscaled"]);
}

#[test]
fn offset_shells_primitives_as_part_minus_inner() {
    // The trees h1_primitive_shell realizes: the door must record exactly
    // these booleans.
    let out = run_door(
        r#"
# Recorded trees only (as the corpus recorder does): realize correctness is
# h1_primitive_shell's, and the legacy facts row cannot certify a
# cylinder-minus-cylinder volume.
door._T123D = None
box = bd.Pos(3, -2, 1) * bd.Box(10, 10, 10)
faces = box.faces()
assert faces.sort_by(bd.Axis.Z)[-1].key == "+z" and (faces > bd.Axis.Z)[0].key == "+z"
assert (faces < bd.Axis.X)[0].key == "-x" and len(faces.filter_by(bd.Axis.Y)) == 2
node = bd.offset(box, -1.0, openings=faces.sort_by(bd.Axis.Z)[-1])._node()["boolean"]
assert node["mode"] == "subtract", node["mode"]
inner = node["b"]["part"]
assert inner["solid"] == {"kind": "box", "length": 8.0, "width": 8.0, "height": 10.0}, inner["solid"]
assert (inner["x"], inner["y"], inner["z"]) == (3.0, -2.0, 2.0), inner
closed = bd.offset(bd.Box(10, 10, 10), -1.0)._node()["boolean"]["b"]["part"]["solid"]
assert closed == {"kind": "box", "length": 8.0, "width": 8.0, "height": 8.0}, closed
cyl = bd.Cylinder(3, 8)
c = bd.offset(cyl, -0.5, openings=cyl.faces() > bd.Axis.Z)._node()["boolean"]["b"]["part"]
assert c["solid"]["radius"] == 2.5 and c["solid"]["height"] == 8.0 and c["z"] == 0.5, c
grown = bd.offset(bd.Box(2, 2, 2), 0.5, kind=bd.Kind.INTERSECTION)._node()["part"]["solid"]
assert grown == {"kind": "box", "length": 3.0, "width": 3.0, "height": 3.0}, grown
door._T123D = truck123d
print(refuses(lambda: bd.offset(bd.Box(4, 4, 4), -10.0)))
print(refuses(lambda: bd.offset(bd.Box(4, 4, 4), 0.5)))
print(refuses(lambda: bd.offset(bd.Sphere(2), -0.5)))
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, ["Refused", "Refused", "Refused"]);
}

#[test]
fn face_offset_matches_the_closed_form_areas() {
    // Areas through the exact facts volume of a unit extrude. A 10 x 10
    // square grown by 1: ARC joins 140 + pi, INTERSECTION joins 144; shrunk
    // by 1: 64. The L of area 64 shrunk by 1: INTERSECTION 28 (a sharp
    // reflex corner); ARC (the true erosion) 28 + 1 - pi/4, the reflex corner
    // square minus the quarter disk about the original vertex.
    let out = run_door(
        r#"
door._REALIZE = False
def area(face):
    return json.loads(truck123d.bd_facts(json.dumps(door._kernel_node(bd.extrude(face, 1.0)._node()))))["volume"]
def close(a, b):
    assert abs(a - b) <= 1e-9 * max(1.0, abs(b)), (a, b)
sq = bd.make_face(bd.Polyline((0,0),(10,0),(10,10),(0,10), close=True))
close(area(bd.offset(sq, 1.0)), 140 + math.pi)
close(area(bd.offset(sq, 1.0, kind=bd.Kind.INTERSECTION)), 144)
close(area(bd.offset(sq, -1.0)), 64)
L = bd.make_face(bd.Polyline((0,0),(10,0),(10,4),(4,4),(4,10),(0,10), close=True))
close(area(bd.offset(L, -1.0, kind=bd.Kind.INTERSECTION)), 28)
close(area(bd.offset(L, -1.0)), 29 - math.pi/4)
print(refuses(lambda: bd.offset(sq, -6.0)))
"#,
    );
    assert_eq!(out.trim(), "Refused");
}

#[test]
fn thicken_of_a_planar_face_is_its_extrude() {
    let out = run_door(
        r#"
door._T123D = None
f = bd.make_face(bd.Polyline((0,0),(4,0),(4,3),(0,3), close=True))
same = lambda a, b: json.dumps(a._node(), sort_keys=True) == json.dumps(b._node(), sort_keys=True)
assert same(bd.thicken(f, 2.0), bd.extrude(f, 2.0))
assert same(bd.thicken(f, 2.0, both=True), bd.extrude(f, 2.0, both=True))
assert same(bd.thicken(f, 2.0, normal_override=(0, 0, -1)), bd.extrude(f, -2.0))
door._T123D = truck123d
print(refuses(lambda: bd.thicken(f, 2.0, normal_override=(1, 0, 0))))
print(refuses(lambda: bd.thicken(bd.Box(1, 1, 1), 2.0)))
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, ["Refused", "Refused"]);
}

#[test]
fn sweep_frenet_refuses_a_non_circular_section() {
    let out = run_door(
        r#"
path = bd.Spline((0,0,0),(10,2,1),(20,0,4))
t0 = path % 0
sq = bd.Plane(origin=(0,0,0), z_dir=t0) * bd.Rectangle(2, 1)
ci = bd.Plane(origin=(0,0,0), z_dir=t0) * bd.Circle(1)
print(refuses(lambda: bd.sweep(sq, path, is_frenet=True)))
plain = json.dumps(bd.sweep(ci, path)._node(), sort_keys=True)
frenet = json.dumps(bd.sweep(ci, path, is_frenet=True)._node(), sort_keys=True)
print(plain == frenet)
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "Refused");
    assert_eq!(lines[1], "True");
}

#[test]
fn spline_sweep_stations_lie_on_the_spline_at_arc_density() {
    let out = run_door(
        r#"
import os
os.environ["LOOK_NO_ARC_PIECES"] = "1"
path = bd.Spline((0,0,0),(100,80,0),(200,-80,30),(300,0,0))
t0 = path % 0
ci = bd.Plane(origin=(0,0,0), z_dir=t0) * bd.Circle(5)
secs = bd.sweep(ci, path)._node()["part"]["solid"]["sections"]
samples = [path @ (i / 20000) for i in range(20001)]
def turn(a, b):
    la = math.sqrt(sum(x*x for x in a)); lb = math.sqrt(sum(x*x for x in b))
    return math.degrees(math.acos(max(-1.0, min(1.0, sum(x*y for x, y in zip(a, b)) / (la*lb)))))
worst_on = 0.0
for s in secs:
    c = s[0]["center"]
    worst_on = max(worst_on, min(math.dist(c, (p.X, p.Y, p.Z)) for p in samples))
turns = [turn(a[0]["normal"], b[0]["normal"]) for a, b in zip(secs, secs[1:])]
print(len(secs) > 4, worst_on < 0.05, max(turns) <= 11.25 + 1e-6)
print(secs[0][0]["center"] == [0.0, 0.0, 0.0], secs[-1][0]["center"] == [300.0, 0.0, 0.0])
os.environ["LOOK_NO_SPLINE_DENSIFY"] = "1"
old = bd.sweep(ci, path)._node()["part"]["solid"]["sections"]
print(len(old))
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "True True True", "{out}");
    assert_eq!(lines[1], "True True", "{out}");
    assert_eq!(
        lines[2], "4",
        "the rollback switch keeps the recorded samples"
    );
}

#[test]
fn three_sample_spline_position_and_tangent_cover_the_whole_path() {
    let out = run_door(
        r#"
path = bd.Spline((0,0,0),(10,5,0),(20,0,0))
mid = path @ 0.75
end = path @ 1.0
tan = path % 0.75
print(round(end.X, 9), round(end.Y, 9), mid.X > 10.0, tan.Y < 0.0)
"#,
    );
    assert_eq!(out.trim(), "20.0 0.0 True True");
}
