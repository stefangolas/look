//! RENDER-1: the first render of the monocoque cut.
//!
//! Builds the EC-1 monocoque cut (`mono_skin.json` minus `mono_cavity.json`),
//! realizes it, facets the assembled cell loops with
//! `nassemble::triangulate_loop`, and emits one GLB root node named
//! `monocoque` through `truck123d::emit_glb`. The result is **FloatDecided**:
//! a picture of what the kernel built, not a claim that it is right.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test render1_mono_glb -- --ignored \
//!   --nocapture --test-threads=1
//! ```
//!
//! H-1 applies to this new file: helpers never unwrap, expect, or panic; they
//! return `Result<_, String>` and propagate with `?`. H-3 marks every float
//! literal on its own line.

use std::path::PathBuf;
use std::time::Instant;

use serde_json::json;
use truck_epistemics::realize::stage_trace;
use truck_shapeops::boolean::nary::LeafBoundary;
use truck_shapeops::boolean::nassemble::triangulate_loop;
use truck123d::realize::realize_tree;
use truck123d::{BooleanNode, GlbMesh, GlbNodePayload, ModeValue, SrgbColor, TreeNode, emit_glb};

fn repo_root() -> Result<PathBuf, String> {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .map_err(|error| format!("the repository root exists: {error}"))
}

fn corpus_part(name: &str) -> Result<TreeNode, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join(name);
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    match serde_json::from_str::<TreeNode>(&text)
        .map_err(|error| format!("{} parses: {error}", path.display()))?
    {
        part @ TreeNode::Part { .. } => Ok(part),
        other => Err(format!("{name} is not a single part: {other:?}")),
    }
}

fn mono_cut() -> Result<TreeNode, String> {
    Ok(TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(corpus_part("mono_skin.json")?),
            b: Box::new(corpus_part("mono_cavity.json")?),
        },
        placement: None,
    })
}

/// The faceted mesh of one assembled boundary: every face loop triangulated in
/// its best-fit plane, with indices mapped back to the boundary's vertex list.
/// Returns the mesh, the triangle count and the number of faces that produced
/// no triangle at all.
fn facet(boundary: &LeafBoundary) -> Result<(GlbMesh, usize, usize), String> {
    let vertices = boundary.vertices();
    let mut positions = Vec::with_capacity(vertices.len() * 3);
    for vertex in vertices {
        positions.push(vertex[0] as f32);
        positions.push(vertex[1] as f32);
        positions.push(vertex[2] as f32);
    }

    let mut indices: Vec<u32> = Vec::new();
    let mut degenerate = 0usize;
    for face in boundary.faces() {
        let loop_ = face.loop_();
        let mut points = Vec::with_capacity(loop_.len());
        for index in loop_ {
            let point = vertices
                .get(*index)
                .ok_or_else(|| format!("face vertex {index} is out of range"))?;
            points.push(*point);
        }
        let triangles = triangulate_loop(&points);
        if triangles.is_empty() {
            degenerate += 1;
        }
        for triangle in triangles {
            for local in triangle {
                let global = loop_
                    .get(local)
                    .copied()
                    .ok_or_else(|| format!("triangle index {local} is out of range"))?;
                let index = u32::try_from(global)
                    .map_err(|_| format!("vertex index {global} does not fit u32"))?;
                indices.push(index);
            }
        }
    }

    let triangle_count = indices.len() / 3;
    Ok((GlbMesh { positions, indices }, triangle_count, degenerate))
}

/// The signed volume enclosed by the faceted boundary (divergence theorem:
/// the sum of a·(b×c)/6 over every triangle). Positive for an outward-oriented
/// shell. Faceting from the cell loops (no surface refinement) under-counts a
/// convex curved region by its chordal sagitta.
fn faceted_volume(boundary: &LeafBoundary) -> Result<f64, String> {
    let vertices = boundary.vertices();
    let mut volume = 0.0_f64; // H-3: accumulator start
    for face in boundary.faces() {
        let loop_ = face.loop_();
        let mut points = Vec::with_capacity(loop_.len());
        for index in loop_ {
            let point = vertices
                .get(*index)
                .ok_or_else(|| format!("face vertex {index} is out of range"))?;
            points.push(*point);
        }
        for [i, j, k] in triangulate_loop(&points) {
            let (Some(a), Some(b), Some(c)) = (points.get(i), points.get(j), points.get(k)) else {
                return Err("triangle index out of range".to_string());
            };
            volume += tetra_volume(*a, *b, *c);
        }
    }
    Ok(volume)
}

fn tetra_volume(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let cross = [
        b[1] * c[2] - b[2] * c[1],
        b[2] * c[0] - b[0] * c[2],
        b[0] * c[1] - b[1] * c[0],
    ];
    (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0 // H-3: tetrahedron volume factor
}

/// The signed volume of a binary STL (the OCC reference mesh), computed the same
/// way as [`faceted_volume`], as the control for the comparison.
fn stl_volume(path: &std::path::Path) -> Result<(f64, usize), String> {
    let data = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let count_bytes = data.get(80..84).ok_or("STL shorter than its header")?;
    let count = u32::from_le_bytes([
        count_bytes[0],
        count_bytes[1],
        count_bytes[2],
        count_bytes[3],
    ]) as usize;
    let mut volume = 0.0_f64; // H-3: accumulator start
    for triangle in 0..count {
        let base = 84 + triangle * 50 + 12;
        let mut corner = [[0.0_f64; 3]; 3]; // H-3: zero-initialized corners
        for (v, slot) in corner.iter_mut().enumerate() {
            for (axis, value) in slot.iter_mut().enumerate() {
                let at = base + v * 12 + axis * 4;
                let bytes = data.get(at..at + 4).ok_or("STL truncated")?;
                *value = f64::from(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
            }
        }
        volume += tetra_volume(corner[0], corner[1], corner[2]);
    }
    Ok((volume, count))
}

fn bounding_box(vertices: &[[f64; 3]]) -> Result<[[f64; 3]; 2], String> {
    let mut iter = vertices.iter();
    let first = iter
        .next()
        .ok_or("the assembled boundary has no vertices")?;
    let mut low = *first;
    let mut high = *first;
    for vertex in iter {
        for axis in 0..3 {
            if vertex[axis] < low[axis] {
                low[axis] = vertex[axis];
            }
            if vertex[axis] > high[axis] {
                high[axis] = vertex[axis];
            }
        }
    }
    Ok([low, high])
}

fn identity_matrix() -> [f32; 16] {
    let mut matrix = [0.0_f32; 16]; // H-3
    matrix[0] = 1.0; // H-3
    matrix[5] = 1.0; // H-3
    matrix[10] = 1.0; // H-3
    matrix[15] = 1.0; // H-3
    matrix
}

fn write_json(destination: &PathBuf, document: &serde_json::Value) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let rendered =
        serde_json::to_string_pretty(document).map_err(|error| format!("render1.json: {error}"))?;
    std::fs::write(destination, format!("{rendered}\n"))
        .map_err(|error| format!("{}: {error}", destination.display()))
}

#[test]
#[ignore = "measurement tier: RENDER-1 real monocoque cut"]
fn the_real_mono_cut_renders_a_faceted_glb() -> Result<(), String> {
    let root = repo_root()?;
    let report_path = root
        .join("loop")
        .join("geomap")
        .join("f1__monocoque")
        .join("render1.json");
    let glb_path = root
        .join("loop")
        .join("geomap")
        .join("cache")
        .join("f1__monocoque")
        .join("render1.glb");
    let grade = "FloatDecided; faceted from the assembled cell loops, no surface refinement";

    let tree = mono_cut()?;
    let start = Instant::now();
    let set = match realize_tree(&tree) {
        Ok(set) => set,
        Err(refusal) => {
            let document = json!({
                "schema": "render1/1",
                "packet": "RENDER-1",
                "row": "f1__monocoque",
                "cut": "mono_skin - mono_cavity",
                "grade": grade,
                "outcome": "refused",
                "refusal": {
                    "stage": refusal.stage().id(),
                    "kind": format!("{:?}", refusal.kind()),
                    "detail": format!("{refusal:?}"),
                },
                "wall_seconds": start.elapsed().as_secs_f64(),
            });
            write_json(&report_path, &document)?;
            eprintln!(
                "RENDER-1 realize outcome=refused stage={} report={}",
                refusal.stage().id(),
                report_path.display()
            );
            return Ok(());
        }
    };
    let realize_seconds = start.elapsed().as_secs_f64();

    let boundary = set
        .assembled()
        .ok_or("the realized mono cut has no single assembled boundary")?;
    let faces = boundary.faces().len();
    let vertices = boundary.vertices().len();
    let (mesh, triangles, degenerate) = facet(boundary)?;
    let bbox = bounding_box(boundary.vertices())?;
    let trace = stage_trace();
    let stage_times: Vec<serde_json::Value> = trace
        .iter()
        .map(|entry| serde_json::to_value(entry).unwrap_or(serde_json::Value::Null))
        .collect();
    let volume = faceted_volume(boundary)?;
    let occ_cut_volume = 608_993_432.697_363_3_f64; // H-3: loop/references/f1_monocoque_cut.json facts.cut.volume (OCC)
    let (stl_volume_value, stl_triangles) = stl_volume(
        &root
            .join("loop")
            .join("references")
            .join("f1_monocoque_cut_occ.stl"),
    )?;

    let payload = GlbNodePayload {
        name: "monocoque".to_string(),
        color: SrgbColor::new(0.7, 0.7, 0.7, 1.0), // H-3: neutral gray
        mesh: Some(mesh),
        parent: None,
        matrix: identity_matrix(),
    };
    let glb = emit_glb(std::slice::from_ref(&payload))
        .map_err(|refusal| format!("emit_glb refused the mono mesh: {refusal:?}"))?;

    if let Some(parent) = glb_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    std::fs::write(&glb_path, &glb).map_err(|error| format!("{}: {error}", glb_path.display()))?;

    let wall_seconds = start.elapsed().as_secs_f64();
    let document = json!({
        "schema": "render1/1",
        "packet": "RENDER-1",
        "row": "f1__monocoque",
        "cut": "mono_skin - mono_cavity",
        "grade": grade,
        "outcome": "constructed",
        "faces": faces,
        "vertices": vertices,
        "triangles": triangles,
        "degenerate_faces": degenerate,
        "bounding_box": {
            "min": [bbox[0][0], bbox[0][1], bbox[0][2]],
            "max": [bbox[1][0], bbox[1][1], bbox[1][2]],
        },
        "units": "model",
        "glb": "loop/geomap/cache/f1__monocoque/render1.glb (git-ignored)",
        "glb_bytes": glb.len(),
        "realize_seconds": realize_seconds,
        "wall_seconds": wall_seconds,
        "volume": {
            "ours_faceted": volume,
            "occ_cut_exact": occ_cut_volume,
            "occ_stl_faceted": stl_volume_value,
            "occ_stl_triangles": stl_triangles,
            "ours_vs_occ_exact_rel": (volume - occ_cut_volume) / occ_cut_volume,
            "ours_vs_occ_stl_rel": (volume - stl_volume_value) / stl_volume_value,
            "occ_stl_vs_exact_rel": (stl_volume_value - occ_cut_volume) / occ_cut_volume,
            "note": "both meshes are faceted, so compare ours_vs_occ_stl first; occ_stl_vs_exact is the faceting error of a comparable mesh",
        },
        "stage_trace": stage_times,
    });
    write_json(&report_path, &document)?;

    eprintln!(
        "RENDER-1 outcome=constructed faces={faces} vertices={vertices} triangles={triangles} \
         degenerate={degenerate} glb_bytes={} realize_s={realize_seconds:.3} wall_s={wall_seconds:.3} \
         report={} glb={}",
        glb.len(),
        report_path.display(),
        glb_path.display()
    );
    Ok(())
}
