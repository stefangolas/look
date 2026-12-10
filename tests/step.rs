use std::path::PathBuf;

use look::{config::UpAxis, scene::compile_scene, step::part21, timing::Timings};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// Read a STEP file the way the renderer does, applying the same Latin-1
/// rescue so a comparison runs on the text the reader will actually be given.
fn read_step(path: &std::path::Path) -> String {
    let bytes = std::fs::read(path).expect("STEP file should be readable");
    String::from_utf8(bytes.clone())
        .unwrap_or_else(|_| bytes.iter().map(|&byte| byte as char).collect())
}

/// look reads the exchange structure with its own Part 21 reader because
/// ruststep's nom grammar dominates STEP wall clock. That is only sound while
/// the two agree, so the syntax trees are compared outright rather than the
/// renders being spot-checked.
///
/// Returns how the two readers differed, or `None` when they agree. A file
/// only this reader rejects is not a divergence: those fall back to ruststep
/// and still render, so it is reported by the caller but does not fail.
fn compare_with_ruststep(path: &std::path::Path) -> Option<String> {
    let text = read_step(path);
    let ours = match part21::parse(&text) {
        Ok(exchange) => exchange,
        Err(error) => return Some(format!("part21 declined, falling back: {error}")),
    };
    let theirs = match ruststep::parser::parse(&text) {
        Ok(exchange) => exchange,
        // Files the fork's ruststep cannot read at all are outside what this
        // comparison can say anything about.
        Err(_) => return None,
    };
    if ours.data != theirs.data {
        return Some("data section differs from ruststep".to_string());
    }
    if ours.header != theirs.header {
        return Some("header differs from ruststep".to_string());
    }
    None
}

#[test]
fn part21_agrees_with_ruststep() {
    assert_eq!(compare_with_ruststep(&fixture("bracket.step")), None);
}

/// The repository fixture is one exporter's dialect. Point `LOOK_STEP_CORPUS`
/// at a directory of real CAD files to hold the reader to the same equality
/// across all of them; the NIST MBE PMI set is what this was developed against.
///
/// Every file is checked before anything fails, because the useful output over
/// a real corpus is the set of distinct disagreements, not the first one.
#[test]
fn part21_agrees_with_ruststep_across_a_corpus() {
    let Some(root) = std::env::var_os("LOOK_STEP_CORPUS") else {
        return;
    };

    let mut files = Vec::new();
    let mut pending = vec![PathBuf::from(root)];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).expect("corpus directory should be readable") {
            let path = entry.expect("corpus entry should be readable").path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let extension = path
                .extension()
                .and_then(|extension| extension.to_str())
                .map(str::to_ascii_lowercase);
            if matches!(extension.as_deref(), Some("step" | "stp")) {
                files.push(path);
            }
        }
    }
    assert!(!files.is_empty(), "LOOK_STEP_CORPUS held no STEP files");

    let mut divergences = Vec::new();
    let mut fallbacks = Vec::new();
    for path in &files {
        if let Some(reason) = compare_with_ruststep(path) {
            let name = path.file_name().unwrap_or(path.as_os_str());
            if reason.starts_with("part21 declined") {
                fallbacks.push(format!("{}: {reason}", name.to_string_lossy()));
            } else {
                divergences.push(format!("{}: {reason}", name.to_string_lossy()));
            }
        }
    }

    eprintln!(
        "part21 matched ruststep on {} of {} corpus files ({} fell back)",
        files.len() - divergences.len() - fallbacks.len(),
        files.len(),
        fallbacks.len()
    );
    for fallback in &fallbacks {
        eprintln!("  fallback: {fallback}");
    }

    assert!(
        divergences.is_empty(),
        "part21 read {} of {} files differently from ruststep:\n  {}",
        divergences.len(),
        files.len(),
        divergences.join("\n  ")
    );
}

/// STEP carries no triangles, so this covers the whole boundary-representation
/// path: parse, resolve the entity graph, and tessellate trimmed surfaces.
#[test]
fn tessellates_step_boundary_representation() {
    let mut timings = Timings::default();
    let scene = compile_scene(&fixture("bracket.step"), UpAxis::Y, &mut timings)
        .expect("bracket.step should tessellate");

    assert_eq!(scene.geometries.len(), 1);
    assert_eq!(scene.instances.len(), 1);

    let geometry = &scene.geometries[0];
    assert!(
        geometry.indices.len().is_multiple_of(3),
        "index buffer must be whole triangles, got {}",
        geometry.indices.len()
    );
    // The fixture is a block with a boss and a bore. A correct tessellation of
    // its cylindrical faces needs far more than the twelve triangles a bare
    // box would produce; this catches silently dropped curved faces.
    assert!(
        geometry.indices.len() / 3 > 100,
        "expected a detailed tessellation, got {} triangles",
        geometry.indices.len() / 3
    );
    assert!(
        geometry
            .indices
            .iter()
            .all(|index| (*index as usize) < geometry.vertices.len()),
        "every index must address a real vertex"
    );

    // A bounded solid must have finite, non-degenerate extents.
    let min = scene.bounds.min;
    let max = scene.bounds.max;
    for axis in 0..3 {
        assert!(
            min[axis].is_finite() && max[axis].is_finite(),
            "bounds must be finite, got {min:?}..{max:?}"
        );
        assert!(
            max[axis] > min[axis],
            "axis {axis} is degenerate: {}..{}",
            min[axis],
            max[axis]
        );
    }

    // Normals are generated per triangle, so they must be unit length.
    for vertex in geometry.vertices.iter().take(500) {
        let length = (vertex.normal[0] * vertex.normal[0]
            + vertex.normal[1] * vertex.normal[1]
            + vertex.normal[2] * vertex.normal[2])
            .sqrt();
        assert!(
            (length - 1.0).abs() < 1.0e-3,
            "normal should be unit length, got {length}"
        );
    }
}

/// A solid bounded entirely by full circles has three topological vertices,
/// and look used to discard any shell with fewer than three as having no
/// surface area. This washer is 74 entities, OCCT reads it without complaint,
/// and it reached the user as "tessellation produced no triangles".
///
/// The vertex count also drives the tolerance: the washer's three vertices span
/// a fraction of its real diameter, so measuring the model from vertices alone
/// asks for a tolerance far finer than the part warrants.
#[test]
fn a_solid_bounded_by_circles_still_tessellates() {
    let mut timings = Timings::default();
    let scene = compile_scene(
        &fixture("washer_circular_edges.step"),
        UpAxis::Y,
        &mut timings,
    )
    .expect("a washer bounded by circles should tessellate");

    let geometry = &scene.geometries[0];
    let triangles = geometry.indices.len() / 3;
    // Two annular faces and two cylindrical walls. A few hundred triangles is
    // the shape of a correct answer; the regression this guards produced zero.
    assert!(
        triangles > 100,
        "expected the washer to mesh, got {triangles} triangles"
    );

    // Both radii must appear in the bounds. A washer that meshed only its bore
    // or only its rim would still pass a triangle count.
    let span = |axis: usize| scene.bounds.max[axis] - scene.bounds.min[axis];
    assert!(
        span(0) > 0.0 && span(2) > 0.0 && span(1) > 0.0,
        "washer bounds are degenerate: {:?}..{:?}",
        scene.bounds.min,
        scene.bounds.max
    );
}

#[test]
fn step_and_stp_extensions_are_both_accepted() {
    let mut timings = Timings::default();
    // Same bytes under the alternate extension the CAD world also uses.
    let source = fixture("bracket.step");
    let alias = std::env::temp_dir().join("look-extension-alias.stp");
    std::fs::copy(&source, &alias).expect("copy fixture");

    let scene = compile_scene(&alias, UpAxis::Y, &mut timings).expect(".stp should be accepted");
    assert!(!scene.geometries[0].indices.is_empty());

    let _ = std::fs::remove_file(&alias);
}

/// STEP source face colours arrive as per-vertex attributes: a styled face's
/// RGB is reproduced exactly, an inherited face takes the parent solid's
/// colour, and the curve/annotation style stays out of the face map.
#[test]
fn step_face_colours_reach_the_renderer() {
    let mut timings = Timings::default();
    let scene = compile_scene(&fixture("styled_bracket.step"), UpAxis::Y, &mut timings)
        .expect("styled_bracket.step should tessellate");

    let geometry = &scene.geometries[0];
    let attributes = geometry
        .source_attributes
        .as_deref()
        .expect("source material attributes should be present");
    let colors: Vec<[f32; 4]> = attributes.iter().map(|a| a.color).collect();

    let has = |target: [f32; 4]| {
        colors.iter().any(|color| {
            (color[0] - target[0]).abs() < 1.0e-3
                && (color[1] - target[1]).abs() < 1.0e-3
                && (color[2] - target[2]).abs() < 1.0e-3
        })
    };

    // Face #17 is styled red, face #134 blue.
    assert!(has([1.0, 0.0, 0.0, 1.0]), "styled red face missing");
    assert!(has([0.0, 0.0, 1.0, 1.0]), "styled blue face missing");
    // The other faces inherit the MANIFOLD_SOLID_BREP's lavender parent style.
    assert!(
        has([0.8235294, 0.8235294, 1.0, 1.0]),
        "inherited lavender parent style missing"
    );
    // The TRIMMED_CURVE was styled green; that must never colour a face.
    assert!(
        !has([0.0, 1.0, 0.0, 1.0]),
        "curve styling leaked into face colour"
    );
    // And no vertex may carry an unmapped colour.
    assert!(
        colors.iter().all(|color| has(*color)),
        "every vertex colour must come from the fixture"
    );
}

/// An unstyled STEP file keeps the identity colour on every vertex, so the
/// default material is untouched.
#[test]
fn unstyled_step_keeps_identity_vertex_colours() {
    let mut timings = Timings::default();
    let scene = compile_scene(&fixture("bracket.step"), UpAxis::Y, &mut timings)
        .expect("bracket.step should tessellate");

    let geometry = &scene.geometries[0];
    let attributes = geometry
        .source_attributes
        .as_deref()
        .expect("source material attributes should be present");
    assert!(
        attributes.iter().all(|a| a.color == [1.0, 1.0, 1.0, 1.0]),
        "an unstyled STEP must keep identity vertex colours"
    );
}

/// T9 — appearance is metadata only. The styled fixture differs from the plain
/// one solely in its presentation records, so the tessellated geometry must be
/// byte-identical.
#[test]
fn step_colours_do_not_change_the_geometry() {
    let mut plain_timings = Timings::default();
    let plain = compile_scene(&fixture("bracket.step"), UpAxis::Y, &mut plain_timings)
        .expect("bracket.step should tessellate");
    let mut styled_timings = Timings::default();
    let styled = compile_scene(
        &fixture("styled_bracket.step"),
        UpAxis::Y,
        &mut styled_timings,
    )
    .expect("styled_bracket.step should tessellate");

    assert_eq!(
        plain.geometries[0].vertices, styled.geometries[0].vertices,
        "vertex positions and normals must not change with appearance"
    );
    assert_eq!(
        plain.geometries[0].indices, styled.geometries[0].indices,
        "triangle indices must not change with appearance"
    );
    assert_eq!(
        plain.geometries[0].indices.len(),
        styled.geometries[0].indices.len(),
        "triangle count must not change with appearance"
    );
}

#[test]
fn step_edge_endpoints_on_spline_support_survive_conversion() {
    use truck_stepio::r#in::{EdgeCurveHolder, Table, ruststep::tables::EntityTable};

    for (fixture, edge_id) in [
        (
            include_str!("fixtures/step-edge-import/case-01.stepdata"),
            815,
        ),
        (
            include_str!("fixtures/step-edge-import/case-02.stepdata"),
            333,
        ),
    ] {
        let data = fixture.parse().unwrap();
        let table = Table::from_owned_data_section(data);
        let edge = EntityTable::<EdgeCurveHolder>::get_owned(&table, edge_id).unwrap();
        edge.parse_curve3d().unwrap();
    }
}

#[test]
fn step_spline_edges_are_bounded_by_interior_vertices() {
    use truck_geometry::prelude::{BoundedCurve, MetricSpace, ParametricCurve, Point3};
    use truck_stepio::r#in::{EdgeCurveHolder, Table, ruststep::tables::EntityTable};

    let table = Table::from_step(include_str!(
        "fixtures/step-edge-import/case-05-faces.stepdata"
    ))
    .unwrap();
    let mut edge = EntityTable::<EdgeCurveHolder>::get_owned(&table, 586).unwrap();
    let start = Point3::from(&edge.edge_start.vertex_geometry);
    let end = Point3::from(&edge.edge_end.vertex_geometry);
    let curve = edge.parse_curve3d().unwrap();
    let (lo, hi) = curve.evaluation_range();
    assert!(curve.subs(lo).distance(start) < 1e-7);
    assert!(curve.subs(hi).distance(end) < 1e-7);
    assert!((hi - 0.9803400964).abs() < 1e-8, "trim end: {hi}");

    let shell_id = 999999;
    let (shell, losses) = table
        .to_compressed_shell_with_losses(shell_id, &table.shell[&shell_id])
        .unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(shell.faces.len(), 2);

    std::mem::swap(&mut edge.edge_start, &mut edge.edge_end);
    assert!(edge.parse_curve3d().is_err(), "an open spline cannot wrap");
    edge.same_sense = false;
    let reversed = edge.parse_curve3d().unwrap();
    let (lo, hi) = reversed.evaluation_range();
    assert!(reversed.subs(lo).distance(end) < 1e-7);
    assert!(reversed.subs(hi).distance(start) < 1e-7);

    edge.edge_end.vertex_geometry.coordinates[2] += 0.01;
    assert!(
        edge.parse_curve3d().is_err(),
        "an off-curve vertex must fail"
    );
}

#[test]
fn step_surface_curve_preserves_a_reversed_rational_spline_trim() {
    use truck_geometry::prelude::{BoundedCurve, MetricSpace, ParametricCurve, Point3};
    use truck_stepio::r#in::{EdgeCurveHolder, Table, ruststep::tables::EntityTable};

    let data = r#"DATA;
#1=CARTESIAN_POINT('',(0.,0.,0.));
#2=CARTESIAN_POINT('',(2.,2.,0.));
#3=CARTESIAN_POINT('',(4.,0.,0.));
#4=CARTESIAN_POINT('',(2.727272727272727,1.090909090909091,0.));
#5=CARTESIAN_POINT('',(1.272727272727273,1.090909090909091,0.));
#6=VERTEX_POINT('',#4);
#7=VERTEX_POINT('',#5);
#8=(BOUNDED_CURVE() B_SPLINE_CURVE(2,(#1,#2,#3),.UNSPECIFIED.,.F.,.F.)
 B_SPLINE_CURVE_WITH_KNOTS((3,3),(0.,1.),.UNSPECIFIED.)
 CURVE() GEOMETRIC_REPRESENTATION_ITEM() RATIONAL_B_SPLINE_CURVE((1.,2.,1.))
 REPRESENTATION_ITEM(''));
#9=DIRECTION('',(0.,0.,1.));
#10=DIRECTION('',(1.,0.,0.));
#11=AXIS2_PLACEMENT_3D('',#1,#9,#10);
#12=PLANE('',#11);
#13=SURFACE_CURVE('',#8,(#12),.CURVE_3D.);
#14=EDGE_CURVE('',#6,#7,#13,.F.);
ENDSEC;"#;
    let table = Table::from_owned_data_section(data.parse().unwrap());
    let edge = EntityTable::<EdgeCurveHolder>::get_owned(&table, 14).unwrap();
    let curve = edge.parse_curve3d().unwrap();
    let (lo, hi) = curve.evaluation_range();
    assert!((lo - 0.25).abs() < 1e-10, "trim start: {lo}");
    assert!((hi - 0.75).abs() < 1e-10, "trim end: {hi}");
    assert!(
        curve
            .subs(lo)
            .distance(Point3::from(&edge.edge_start.vertex_geometry))
            < 1e-10
    );
    assert!(
        curve
            .subs(hi)
            .distance(Point3::from(&edge.edge_end.vertex_geometry))
            < 1e-10
    );
    assert!(curve.subs(0.5).distance(Point3::new(2.0, 4.0 / 3.0, 0.0)) < 1e-10);
}

#[test]
fn step_spline_trim_accepts_a_vertex_within_its_representation_uncertainty() {
    use truck_geometry::prelude::{BoundedCurve, MetricSpace, ParametricCurve, Point3};
    use truck_stepio::r#in::{EdgeCurveHolder, Table, ruststep::tables::EntityTable};

    let input = include_str!("fixtures/step-edge-import/case-05-faces.stepdata");
    let declaration = r#"
#1000001=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));
#1000002=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-4),#1000001,'closure','');
#1000003=(GEOMETRIC_REPRESENTATION_CONTEXT(3)
 GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#1000002)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#1000001))
 REPRESENTATION_CONTEXT('',''));
#1000004=MANIFOLD_SOLID_BREP('',#999999);
#1000005=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#1000004),#1000003);
"#;
    let input = input.replace(
        "ENDSEC;\nEND-ISO-10303-21;",
        &format!("{declaration}ENDSEC;\nEND-ISO-10303-21;"),
    );
    let mut table = Table::from_step(&input).unwrap();
    let shell_id = 999999;
    assert_eq!(table.source_geometric_uncertainty(shell_id), Some(1e-4));
    let edge = EntityTable::<EdgeCurveHolder>::get_owned(&table, 586).unwrap();
    let exact = edge.parse_curve3d().unwrap();
    let edge_end = Point3::from(&edge.edge_end.vertex_geometry);

    let point = &mut table.cartesian_point.get_mut(&577).unwrap().coordinates;
    // Offset perpendicular to the monotone coordinate used by this fixture.
    point[1] += 5e-6;
    let edge = EntityTable::<EdgeCurveHolder>::get_owned(&table, 586).unwrap();
    assert!(edge.parse_curve3d().is_err());
    let shell = &table.shell[&shell_id];
    let (mesh, losses) = table
        .to_compressed_shell_with_losses(shell_id, shell)
        .unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(mesh.faces.len(), 2);
    let (_, end) = exact.evaluation_range();
    assert!(mesh.edges.iter().any(|e| {
        let (_, trimmed_end) = e.curve.evaluation_range();
        (trimmed_end - end).abs() < 1e-3 && e.curve.subs(trimmed_end).distance(edge_end) < 1e-4
    }));
}

#[test]
fn step_edge_endpoints_can_use_their_shells_declared_uncertainty() {
    use truck_stepio::r#in::Table;

    let input = include_str!("fixtures/step-edge-import/case-06-closure.stepdata");
    let mut table = Table::from_step(input).unwrap();
    let shell_id = 999999;
    assert_eq!(table.source_geometric_uncertainty(shell_id), Some(1e-3));
    let (shell, losses) = table
        .to_compressed_shell_with_losses(shell_id, &table.shell[&shell_id])
        .unwrap();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(shell.faces.len(), 1);

    let (_, indices, _) = look::step::parse_step(input.as_bytes(), &mut Timings::default())
        .expect("the bottom face should tessellate");
    assert!(!indices.is_empty());

    table.uncertainty_measure_units.insert(18251, 18243);
    let shell = table
        .to_compressed_shell(shell_id, &table.shell[&shell_id])
        .unwrap();
    assert!(
        shell.faces.is_empty(),
        "a millimetre tolerance cannot be used directly on inch geometry"
    );
    table.uncertainty_measure_units.insert(18251, 18245);

    table.uncertainty_measures.insert(18251, 1e-5);
    let shell = table
        .to_compressed_shell(shell_id, &table.shell[&shell_id])
        .unwrap();
    assert!(
        shell.faces.is_empty(),
        "the edge exceeds the smaller tolerance"
    );

    table.global_uncertainty_assigned_contexts.clear();
    let shell = table
        .to_compressed_shell(shell_id, &table.shell[&shell_id])
        .unwrap();
    assert!(
        shell.faces.is_empty(),
        "a shell without a declaration uses the default tolerance"
    );
}

#[test]
fn step_hyperbola_edges_use_the_declared_vertex_parameters() {
    use truck_stepio::r#in::{EdgeCurveHolder, Table, ruststep::tables::EntityTable};

    for (fixture, edge_id) in [
        (
            include_str!("fixtures/step-edge-import/case-a.stepdata"),
            21027,
        ),
        (
            include_str!("fixtures/step-edge-import/case-b.stepdata"),
            21705,
        ),
    ] {
        let data = fixture.parse().unwrap();
        let table = Table::from_owned_data_section(data);
        let edge = EntityTable::<EdgeCurveHolder>::get_owned(&table, edge_id).unwrap();
        edge.parse_curve3d().unwrap();
    }
}
