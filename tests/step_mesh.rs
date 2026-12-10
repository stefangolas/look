use look::{step::parse_step, timing::Timings};

#[test]
fn rational_rim_preserves_the_planar_hole_at_assembly_scale() {
    let (positions, indices, _) = parse_step(
        include_bytes!("fixtures/step-mesh/planar-trim.stepdata"),
        &mut Timings::default(),
    )
    .unwrap();
    let area: f32 = indices
        .chunks_exact(3)
        .map(|tri| {
            let a = glam::Vec3::from_array(positions[tri[0] as usize]);
            let b = glam::Vec3::from_array(positions[tri[1] as usize]);
            let c = glam::Vec3::from_array(positions[tri[2] as usize]);
            if a.x > 0.0 {
                return 0.0;
            }
            let center = (a + b + c) / 3.0;
            assert!((center.x + 5.25).abs() >= 0.4 || (center.z - 3.0).abs() >= 0.4);
            (b - a).cross(c - a).length() * 0.5
        })
        .sum();
    let expected = std::f32::consts::PI * 0.75_f32.powi(2) - 0.64;
    assert!((area - expected).abs() < 0.08 * expected, "area {area}");
}

#[test]
fn closed_spline_corner_meshes_at_assembly_scale() {
    let (positions, indices, _) = parse_step(
        include_bytes!("fixtures/step-mesh/spline-corner.stepdata"),
        &mut Timings::default(),
    )
    .unwrap();
    let area: f32 = indices
        .chunks_exact(3)
        .map(|tri| {
            let a = glam::Vec3::from_array(positions[tri[0] as usize]);
            let b = glam::Vec3::from_array(positions[tri[1] as usize]);
            let c = glam::Vec3::from_array(positions[tri[2] as usize]);
            // The other face is far away and only sets the chord tolerance.
            if a.x > 0.0 {
                return 0.0;
            }
            assert!(
                a.x >= -1.95001 && a.x <= -1.89999,
                "corner escaped its trim"
            );
            (b - a).cross(c - a).length() * 0.5
        })
        .sum();
    let expected = std::f32::consts::FRAC_PI_2 * 0.05_f32.powi(2);
    assert!((area - expected).abs() < 0.12 * expected, "area {area}");
}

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
