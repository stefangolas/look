//! G-0 probe (CSG spec §16.3): truck's tolerance Boolean on the real mono
//! leaves. Measurement only; no production path calls this.
//!
//! Stitches the recorded `mono_skin` and `mono_cavity` parts into closed truck
//! solids, runs `truck_shapeops::and(skin, !cavity, tol)` (the cut) at each
//! tolerance in `G0_TOLS` (comma-separated, default `0.1`), and prints one
//! `G0 ...` line per run: wall time, outcome, shell count and closure, face
//! count, and the tessellated signed volume next to the operands'. With
//! `G0_OUT` set, each result is written there as an ASCII STL for `look`.
//!
//! ```console
//! G0_TOLS=0.1,0.01 G0_OUT=<dir> cargo test --profile quick -p truck123d \
//!     --test g0_tolerance_boolean_probe -- --ignored --nocapture
//! ```

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use truck_meshalgo::tessellation::{MeshedShape, RobustMeshableShape};
use truck_topology::shell::ShellCondition;
use truck123d::{PartSpec, TreeNode, stitch_solid_spec};

type CanonicalSolid = truck_topology::Solid<
    truck_geometry::prelude::Point3,
    truck_modeling::Curve,
    truck_modeling::Surface,
>;

/// The recorded part `name`, or the file at env `override_var` when set (e.g.
/// `G0_SKIN=truck123d/tests/fixtures/mono_skin_closed.json`).
fn corpus_part(name: &str, override_var: &str) -> PartSpec {
    let path = std::env::var_os(override_var)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("corpus")
                .join("ttc")
                .join("trees")
                .join("f1")
                .join("fixtures")
                .join(name)
        });
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match serde_json::from_str::<TreeNode>(&text).expect("a recorded corpus tree parses") {
        TreeNode::Part { part } => part,
        other => panic!("{name} is not a single part: {other:?}"),
    }
}

/// Tessellates `solid` at `tol` and returns (triangles, signed volume); with
/// `stl` set, also writes the triangles there.
fn mesh_volume(solid: &CanonicalSolid, tol: f64, stl: Option<&Path>) -> (usize, f64) {
    let polygon = solid.robust_triangulation(tol).to_polygon();
    let positions = polygon.positions();
    let mut triangles = Vec::new();
    for face in polygon.face_iter() {
        for k in 1..face.len().saturating_sub(1) {
            triangles.push([
                positions[face[0].pos],
                positions[face[k].pos],
                positions[face[k + 1].pos],
            ]);
        }
    }
    let volume = triangles
        .iter()
        .map(|[a, b, c]| {
            (a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                + a.z * (b.x * c.y - b.y * c.x))
                / 6.0
        })
        .sum();
    if let Some(path) = stl {
        let mut out = std::io::BufWriter::new(std::fs::File::create(path).expect("stl file"));
        writeln!(out, "solid g0").unwrap();
        for [a, b, c] in &triangles {
            writeln!(out, " facet normal 0 0 0\n  outer loop").unwrap();
            for p in [a, b, c] {
                writeln!(out, "   vertex {} {} {}", p.x, p.y, p.z).unwrap();
            }
            writeln!(out, "  endloop\n endfacet").unwrap();
        }
        writeln!(out, "endsolid g0").unwrap();
    }
    (triangles.len(), volume)
}

fn describe(solid: &CanonicalSolid) -> String {
    let shells = solid.boundaries();
    let closed = shells
        .iter()
        .filter(|shell| shell.shell_condition() == ShellCondition::Closed)
        .count();
    let faces: usize = shells.iter().map(|shell| shell.len()).sum();
    format!("shells={} closed={closed} faces={faces}", shells.len())
}

#[test]
#[ignore = "G-0 probe: minutes to hours on the real leaves; run explicitly"]
fn g0_truck_tolerance_cut_on_the_real_mono_leaves() {
    let out_dir = std::env::var_os("G0_OUT").map(PathBuf::from);
    let tols: Vec<f64> = std::env::var("G0_TOLS")
        .unwrap_or_else(|_| "0.1".into())
        .split(',')
        .map(|t| {
            t.trim()
                .parse()
                .expect("G0_TOLS is a comma-separated f64 list")
        })
        .collect();
    let mesh_tol = 0.4;

    let started = Instant::now();
    let skin = stitch_solid_spec(&corpus_part("mono_skin.json", "G0_SKIN").solid);
    let cavity = stitch_solid_spec(&corpus_part("mono_cavity.json", "G0_CAVITY").solid);
    println!(
        "G0 stitch skin={} cavity={}",
        skin.as_ref()
            .map_or_else(|e| format!("refused({e:?})"), |_| "ok".into()),
        cavity
            .as_ref()
            .map_or_else(|e| format!("refused({e:?})"), |_| "ok".into()),
    );
    let (Ok(skin), Ok(cavity)) = (skin, cavity) else {
        return;
    };
    let (skin, cavity) = (skin.solid, cavity.solid);
    let (_, skin_volume) = mesh_volume(&skin, mesh_tol, None);
    let (_, cavity_volume) = mesh_volume(&cavity, mesh_tol, None);
    println!(
        "G0 operands stitch_s={:.1} skin[{} vol={skin_volume:.6e}] cavity[{} vol={cavity_volume:.6e}]",
        started.elapsed().as_secs_f64(),
        describe(&skin),
        describe(&cavity),
    );

    let mut not_cavity = cavity.clone();
    not_cavity.not();
    for tol in tols {
        let started = Instant::now();
        let result = truck_shapeops::and(&skin, &not_cavity, tol);
        let wall = started.elapsed().as_secs_f64();
        match result {
            None => println!("G0 cut tol={tol} wall_s={wall:.1} outcome=None"),
            Some(cut) => {
                let stl = out_dir
                    .as_ref()
                    .map(|dir| dir.join(format!("g0_mono_cut_tol{tol}.stl")));
                let (triangles, volume) = mesh_volume(&cut, mesh_tol, stl.as_deref());
                println!(
                    // A valid cut lies in [skin - cavity, skin].
                    "G0 cut tol={tol} wall_s={wall:.1} outcome=Some {} triangles={triangles} vol={volume:.6e} expected_in=[{:.6e}, {skin_volume:.6e}]",
                    describe(&cut),
                    skin_volume - cavity_volume,
                );
            }
        }
    }
}
