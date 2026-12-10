use look::{step::parse_step, timing::Timings};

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
