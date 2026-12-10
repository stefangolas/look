use look::{step::parse_step, timing::Timings};

#[test]
fn reversed_nurbs_face_keeps_closure_on_the_swapped_axis() {
    use look::step::{lattice, meshing_policy::MeshingPolicy, policy_geometry};
    use truck_stepio::r#in::Table;

    let input = include_str!("fixtures/step-mesh/reversed-nurbs-seam.stepdata");
    let table = Table::from_step(input).unwrap();
    let shell_id = 999999;
    let shell = table
        .to_compressed_shell(shell_id, &table.shell[&shell_id])
        .unwrap();
    let closures = lattice::spline_closure_map(&table);
    let wrapped =
        policy_geometry::wrap_shell_with_closure(shell, MeshingPolicy::DEFAULT, &closures);
    let surface = &wrapped.faces[0].surface;
    assert!(surface.u_quotient().is_some());
    assert!(surface.v_quotient().is_none());

    let (_, indices, _) = parse_step(input.as_bytes(), &mut Timings::default()).unwrap();
    assert!(!indices.is_empty());
}

#[test]
fn conical_band_stays_between_its_two_source_rings() {
    let (positions, indices, _) = parse_step(
        include_bytes!("fixtures/step-mesh/case-03.stepdata"),
        &mut Timings::default(),
    )
    .unwrap();
    assert!(!indices.is_empty());
    let (min, max) = positions
        .iter()
        .map(|p| p[2])
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), z| {
            (min.min(z), max.max(z))
        });
    assert!((min - 2.672928).abs() < 1e-4, "lower axial bound: {min}");
    assert!((max - 2.927072).abs() < 1e-4, "upper axial bound: {max}");
}
