//! Contact cases the long-tail reductions create, realized through the default
//! pipeline (`realize_tree`) with known answers.
//!
//! 1. A box minus the prism of a fillet corner region (a line/arc profile):
//!    the prism's two strips lie in the box's faces by construction, and its
//!    end caps lie in the box's end faces (or pass through them).
//!    Exact volume: 8 - r^2 (1 - pi/4) L.
//! 2. A slab united with a cylinder that touches the slab's top face from the
//!    inside along a whole line (the tangent contact of a shell neighborhood).
//!    Exact volume: slab + half the cylinder.
//!
//! The realized boundary is faceted, so the volume is compared within the
//! chord deficit of its arcs. The volume is the census measure (each face's
//! loop triangulated), which is only valid while curved faces stay one facet
//! per face; a merged curved band is under-measured by it, so cases where a
//! cylinder crosses both faces of a slab are not checked here.

use serde_json::json;
use truck123d::TreeNode;

fn part(solid: serde_json::Value, x: f64, y: f64, z: f64) -> serde_json::Value {
    json!({ "part": { "solid": solid, "x": x, "y": y, "z": z, "rz": 0.0 } })
}

fn boolean(mode: &str, a: serde_json::Value, b: serde_json::Value) -> TreeNode {
    serde_json::from_value(json!({ "boolean": { "mode": mode, "a": a, "b": b } }))
        .expect("the boolean tree parses")
}

/// The prism of the corner region of the box edge along x at (y, z) = (-1, -1):
/// the corner minus the quarter disk of radius `r` tangent to both faces,
/// profiled in the plane x = `x0` and extruded `length` along +x.
fn corner_prism(r: f64, x0: f64, length: f64) -> serde_json::Value {
    let p0 = [x0, -1.0, -1.0];
    let p1 = [x0, -1.0 + r, -1.0];
    let p2 = [x0, -1.0, -1.0 + r];
    part(
        json!({
            "kind": "prism",
            "amount": length,
            "profile": [
                { "kind": "line", "a": p0, "b": p1 },
                { "kind": "arc", "center": [x0, -1.0 + r, -1.0 + r], "radius": r,
                  "normal": [-1.0, 0.0, 0.0], "x_dir": [0.0, 0.0, -1.0],
                  "start_angle": 0.0, "end_angle": 90.0 },
                { "kind": "line", "a": p2, "b": p0 },
            ],
        }),
        0.0,
        0.0,
        0.0,
    )
}

fn box2() -> serde_json::Value {
    part(
        json!({ "kind": "box", "length": 2.0, "width": 2.0, "height": 2.0 }),
        0.0,
        0.0,
        0.0,
    )
}

/// The faceted volume of the realized boundary, or the refusal text.
fn realized_volume(tree: &TreeNode) -> Result<(f64, usize), String> {
    let set = truck123d::realize::realize_tree(tree).map_err(|r| format!("{r:?}"))?;
    let boundary = set.assembled().ok_or("no assembled boundary")?;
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
    Ok((volume, boundary.faces().len()))
}

fn quarter_chord_slack(r: f64, length: f64) -> f64 {
    // A quarter arc realized with at least 8 chords: the area between arc and
    // chords is at most 8 (r^2 / 2)(theta - sin theta), theta = pi / 16.
    let theta = std::f64::consts::PI / 16.0;
    8.0 * 0.5 * r * r * (theta - theta.sin()) * length
}

#[test]
fn box_minus_corner_prism_with_coplanar_caps() {
    let r = 0.25;
    let tree = boolean("subtract", box2(), corner_prism(r, -1.0, 2.0));
    let (volume, faces) = realized_volume(&tree).expect("the corner cut constructs");
    let exact = 8.0 - r * r * (1.0 - std::f64::consts::FRAC_PI_4) * 2.0;
    let slack = quarter_chord_slack(r, 2.0) + 1.0e-9;
    assert!(
        (volume - exact).abs() <= slack,
        "volume {volume} exact {exact} slack {slack}"
    );
    assert!(faces >= 7, "faces {faces}");
}

#[test]
fn box_minus_corner_prism_passing_through_the_end_faces() {
    let r = 0.25;
    let tree = boolean("subtract", box2(), corner_prism(r, -1.5, 3.0));
    let (volume, _) = realized_volume(&tree).expect("the through corner cut constructs");
    let exact = 8.0 - r * r * (1.0 - std::f64::consts::FRAC_PI_4) * 2.0;
    let slack = quarter_chord_slack(r, 2.0) + 1.0e-9;
    assert!(
        (volume - exact).abs() <= slack,
        "volume {volume} exact {exact} slack {slack}"
    );
}

#[test]
fn slab_union_cylinder_touching_its_top_face_from_inside() {
    // Slab [0, 2] x [0, 0.5] x [0, 1]; cylinder of radius 0.5 on the z axis
    // through (1, 0): it touches y = 0.5 along the line (1, 0.5, z).
    let slab = part(
        json!({ "kind": "box", "length": 2.0, "width": 0.5, "height": 1.0 }),
        1.0,
        0.25,
        0.5,
    );
    let cylinder = part(
        json!({ "kind": "cylinder", "radius": 0.5, "height": 1.0, "axis": "z" }),
        1.0,
        0.0,
        0.5,
    );
    let tree = boolean("union", slab, cylinder);
    let (volume, _) = realized_volume(&tree).expect("the tangent union constructs");
    // The realized cylinder is the 32-gon prism, whose lower half has area
    // 8 r^2 sin(pi / 16); the union is exact on that faceting.
    let faceted = 1.0 + 8.0 * 0.25 * (std::f64::consts::PI / 16.0).sin();
    assert!(
        (volume - faceted).abs() <= 1.0e-7,
        "volume {volume} faceted {faceted}"
    );
}

/// A tray wall resting flush on its base: the wall's bottom lies wholly in
/// the base's top and shares the base's outer edges.
fn tray_base() -> serde_json::Value {
    part(
        json!({ "kind": "box", "length": 80.0, "width": 60.0, "height": 3.0 }),
        0.0,
        0.0,
        1.5,
    )
}

fn tray_wall() -> serde_json::Value {
    part(
        json!({ "kind": "box", "length": 0.8, "width": 60.0, "height": 22.0 }),
        39.6,
        0.0,
        14.0,
    )
}

const TRAY_BASE: f64 = 80.0 * 60.0 * 3.0;
const TRAY_WALL: f64 = 0.8 * 60.0 * 22.0;

#[test]
fn a_wall_flush_on_its_base_unites_in_either_order() {
    for (label, tree) in [
        ("base+wall", boolean("union", tray_base(), tray_wall())),
        ("wall+base", boolean("union", tray_wall(), tray_base())),
    ] {
        let (volume, _) = realized_volume(&tree).unwrap_or_else(|e| panic!("{label}: {e}"));
        let exact = TRAY_BASE + TRAY_WALL;
        assert!(
            (volume - exact).abs() <= 1.0e-6 * exact,
            "{label}: volume {volume} exact {exact}"
        );
    }
}

#[test]
fn a_wall_resting_on_its_base_subtracts_nothing() {
    let tree = boolean("subtract", tray_base(), tray_wall());
    let (volume, _) = realized_volume(&tree).expect("the resting cut constructs");
    assert!(
        (volume - TRAY_BASE).abs() <= 1.0e-6 * TRAY_BASE,
        "volume {volume} exact {TRAY_BASE}"
    );
}

/// Three leaves flush along one line: a back plate standing on a base and a
/// block resting on the base against the plate.
#[test]
fn a_block_flush_in_the_corner_of_an_l_unites() {
    let base = part(
        json!({ "kind": "box", "length": 80.0, "width": 50.0, "height": 8.0 }),
        0.0,
        0.0,
        4.0,
    );
    let back = part(
        json!({ "kind": "box", "length": 80.0, "width": 8.0, "height": 50.0 }),
        0.0,
        21.0,
        33.0,
    );
    let block = part(
        json!({ "kind": "box", "length": 8.0, "width": 10.0, "height": 10.0 }),
        0.0,
        12.0,
        13.0,
    );
    let l: TreeNode = boolean("union", base, back);
    let l = serde_json::to_value(&l).expect("the L serializes");
    let tree = boolean("union", l, block);
    let (volume, _) = realized_volume(&tree).expect("the corner block unites");
    let exact = 80.0 * 50.0 * 8.0 + 80.0 * 8.0 * 50.0 + 8.0 * 10.0 * 10.0;
    assert!(
        (volume - exact).abs() <= 1.0e-6 * exact,
        "volume {volume} exact {exact}"
    );
}

/// Phase A2 (`motorbike/exhaust`): a cylinder united with a sphere of the same
/// radius centered on its end cap. The tangent equator arc rides along the
/// cylinder side's boundary edge `v = 1`; DCEL construction must split
/// collinear overlapping segments (`Hit::Overlap`) and boundary-riding arc
/// vertices so the side faces stay planar and liftable.
#[test]
fn cylinder_plus_tangent_cap_sphere_capsule() {
    let r = 30.0_f64;
    let h = 100.0_f64;
    let cyl = part(
        json!({ "kind": "cylinder", "radius": r, "height": h, "axis": "z" }),
        0.0,
        0.0,
        0.0,
    );
    let sph = part(json!({ "kind": "sphere", "radius": r }), 0.0, 0.0, h * 0.5);
    let tree = boolean("union", cyl, sph);
    let set = truck123d::realize::realize_tree(&tree).expect("tangent capsule unites");
    let volume = truck123d::realize::solid_set_facts(&set).volume;
    let exact = std::f64::consts::PI * r * r * h + (2.0 / 3.0) * std::f64::consts::PI * r.powi(3);
    assert!(
        (volume - exact).abs() <= 5.0e-3 * exact,
        "volume {volume} exact {exact}"
    );
}

/// Phase A2 (`motorbike/exhaust`): an X-axis cylinder united with two spheres
/// of the same radius centered on both end caps. With exact Cobb `(4, 4)`
/// biquartic rational sphere patches, the `x = +/- h/2` equators coincide
/// exactly with the cylinder's end-cap circles instead of dipping inward by
/// polyhedral chords.
#[test]
fn x_axis_muffler_double_tangent_capsule() {
    let r = 40.0_f64;
    let h = 320.0_f64;
    let cyl = part(
        json!({ "kind": "cylinder", "radius": r, "height": h, "axis": "x" }),
        0.0,
        0.0,
        0.0,
    );
    let front = part(json!({ "kind": "sphere", "radius": r }), h * 0.5, 0.0, 0.0);
    let rear = part(json!({ "kind": "sphere", "radius": r }), -h * 0.5, 0.0, 0.0);
    let u1 = serde_json::to_value(boolean("union", cyl, front)).expect("u1");
    let tree = boolean("union", u1, rear);
    let set = truck123d::realize::realize_tree(&tree).expect("x-axis muffler unites");
    let volume = truck123d::realize::solid_set_facts(&set).volume;
    let exact = std::f64::consts::PI * r * r * h + (4.0 / 3.0) * std::f64::consts::PI * r.powi(3);
    assert!(
        (volume - exact).abs() <= 1.0e-3 * exact,
        "volume {volume} exact {exact}"
    );
}

/// Phase A2 (`qdd_actuator/stator`): a narrow tooth box united with a wider
/// shoe box sharing the exact same outer `+X` plane (same-facing coplanar face
/// strictly enclosed in the shoe's outer face, plus a yoke cylinder). COVER-1
/// decides the enclosed same-facing coplanar face whole so R4 keeps one copy.
#[test]
fn stator_tooth_shoe_coplanar_enclosed_face() {
    let stack_h = 14.0_f64;
    let tooth = part(
        json!({ "kind": "box", "length": 10.0, "width": 3.0, "height": stack_h }),
        29.5,
        0.0,
        0.0,
    );
    let shoe = part(
        json!({ "kind": "box", "length": 2.5, "width": 5.5, "height": stack_h }),
        33.25,
        0.0,
        0.0,
    );
    let tree = boolean("union", tooth, shoe);
    let (volume, _) = realized_volume(&tree).expect("tooth + shoe unites");
    let exact = (10.0 * 3.0 + 2.5 * (5.5 - 3.0)) * stack_h;
    assert!(
        (volume - exact).abs() <= 1.0e-5 * exact,
        "volume {volume} exact {exact}"
    );
}

/// Phase A2 (`qdd_actuator/housing`): an annular rear wall fused to an outer
/// barrel and two flush standoffs on the same quadrant face (`z = -22`). The
/// standoff hole cuts must never attach to degree-1 `edge_split_spike` tips on
/// the outer rim, which otherwise survive slit-stripping as partnerless trace
/// edges in R4.
#[test]
fn housing_annular_wall_with_two_flush_standoffs() {
    let barrel = serde_json::to_value(boolean(
        "subtract",
        part(
            json!({ "kind": "cylinder", "radius": 48.0, "height": 60.0, "axis": "z" }),
            0.0,
            0.0,
            0.0,
        ),
        part(
            json!({ "kind": "cylinder", "radius": 45.0, "height": 62.0, "axis": "z" }),
            0.0,
            0.0,
            0.0,
        ),
    ))
    .expect("barrel serializes");
    let rear_wall = serde_json::to_value(boolean(
        "subtract",
        part(
            json!({ "kind": "cylinder", "radius": 45.0, "height": 4.0, "axis": "z" }),
            0.0,
            0.0,
            -20.0,
        ),
        part(
            json!({ "kind": "cylinder", "radius": 13.0, "height": 6.0, "axis": "z" }),
            0.0,
            0.0,
            -20.0,
        ),
    ))
    .expect("rear_wall serializes");
    let enc0 = part(
        json!({ "kind": "cylinder", "radius": 3.0, "height": 2.4, "axis": "z" }),
        0.0,
        17.5,
        -23.2,
    );
    let drv0 = part(
        json!({ "kind": "cylinder", "radius": 3.0, "height": 6.8, "axis": "z" }),
        40.0 * (30.0_f64.to_radians()).cos(),
        40.0 * (30.0_f64.to_radians()).sin(),
        -25.4,
    );
    let u1 = serde_json::to_value(boolean("union", barrel, rear_wall)).expect("u1");
    let u2 = serde_json::to_value(boolean("union", u1, enc0)).expect("u2");
    let tree = boolean("union", u2, drv0);
    let set = truck123d::realize::realize_tree(&tree).expect("housing subset unites");
    let volume = truck123d::realize::solid_set_facts(&set).volume;
    let pi = std::f64::consts::PI;
    let exact = pi * (48.0_f64.powi(2) - 45.0_f64.powi(2)) * 60.0
        + pi * (45.0_f64.powi(2) - 13.0_f64.powi(2)) * 4.0
        + pi * 9.0 * (2.4 + 6.8);
    assert!(
        (volume - exact).abs() <= 5.0e-3 * exact,
        "volume {volume} exact {exact}"
    );
}

#[test]
fn tilted_cylinder_plus_concentric_equal_radius_sphere() {
    // Real geometry from f1/corner_fl group[2] (leaf 9 + leaf 12): an exact
    // Cobb sphere of R=18 strictly inscribed in a concentric tilted R=18, H=42
    // cylinder. The contact is a pure 1-D equatorial tangent circle with zero
    // transversal crossing; the union volume equals the cylinder alone.
    let cyl = json!({
        "part": {
            "solid": { "kind": "cylinder", "radius": 18.0, "height": 42.0, "axis": "z" },
            "x": 152.0,
            "y": 736.0,
            "z": 512.0,
            "rz": 0.0,
            "rotation": {
                "x_dir": [1.0, 0.0, 0.0],
                "y_dir": [0.0, 0.9998598083372817, 0.016744063775983187],
                "z_dir": [0.0, -0.016744063775983187, 0.9998598083372817]
            }
        }
    });
    let sph = part(
        json!({ "kind": "sphere", "radius": 18.0 }),
        152.0,
        736.0,
        512.0,
    );
    let tree = boolean("union", cyl, sph);
    let set = truck123d::realize::realize_tree(&tree)
        .expect("inscribed sphere + coaxial equal-radius cylinder unites");
    let volume = truck123d::realize::solid_set_facts(&set).volume;
    let exact = std::f64::consts::PI * 18.0_f64.powi(2) * 42.0;
    assert!(
        (volume - exact).abs() <= 1.0e-3 * exact,
        "volume {volume} exact {exact}"
    );
}
