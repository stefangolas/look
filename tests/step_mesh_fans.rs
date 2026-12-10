use look::{step::parse_step, timing::Timings};

#[test]
fn trimmed_analytic_faces_do_not_span_the_interior_of_their_carriers() {
    let cases = [
        (
            "04",
            include_bytes!("fixtures/step-mesh/case-04-streak.stepdata").as_slice(),
            [2.0, 1.96, 0.04, 4.04, 0.0, 0.0],
            0.006716,
        ),
        (
            "05",
            include_bytes!("fixtures/step-mesh/case-05-streak.stepdata").as_slice(),
            [5.1, 4.6, 0.5, 10.9, 0.11, 0.0],
            0.014916,
        ),
        (
            "08",
            include_bytes!("fixtures/step-mesh/case-08.stepdata").as_slice(),
            [6.5, 6.0, 0.5, 6.5, 0.0, 0.0],
            0.019340,
        ),
        (
            "09",
            include_bytes!("fixtures/step-mesh/case-09.stepdata").as_slice(),
            [2.5, 2.3, 0.2, 3.7, 0.0, 0.0],
            0.006733,
        ),
        (
            "10",
            include_bytes!("fixtures/step-mesh/case-10.stepdata").as_slice(),
            [3.75, 3.35, 0.4, 12.6, 0.0, 0.0],
            0.003722,
        ),
    ];
    for (name, fixture, [radius, major, minor, height, cx, cy], tol) in cases {
        let (positions, indices, _) = parse_step(fixture, &mut Timings::default()).unwrap();
        assert!(!indices.is_empty());
        let mut max: f64 = 0.0;
        for triangle in indices.chunks_exact(3) {
            let mut center = [0.0; 3];
            for &i in triangle {
                for (coordinate, &value) in center.iter_mut().zip(&positions[i as usize]) {
                    *coordinate += f64::from(value) / 3.0;
                }
            }
            let radial = (center[0] - cx).hypot(center[1] - cy);
            let cylinder_error = (radial - radius).abs();
            let torus_error = ((radial - major).hypot(center[2] - height) - minor).abs();
            max = max.max(cylinder_error.min(torus_error));
        }
        eprintln!("case {name}: maximum centroid deviation {max:.8}");
        assert!(
            max < 2.0 * tol,
            "case {name}: deviation {max} exceeds twice {tol}"
        );
    }
}
