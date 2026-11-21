//! CAP-1: a loft's end cap is one flat face, not a fan of triangles.
//!
//! REWORK 2 replaces the fan-shaped ear clip of the loft cap with a balanced
//! clip (the widest valid ear at every step) and makes every rim edge of a cap
//! triangle carry its authored curve, not a straight chord.
//!
//! Each test below names the premise it checks:
//!
//! * P8 `cap1_balanced_cap_covers_the_ring`: every ring edge is used by
//!   exactly one cap triangle and every diagonal by exactly two, and the
//!   triangles' area sum is the ring's area.
//! * P9 `cap1_balanced_cap_has_no_hub`: the balanced clip has no high-valence
//!   fan hub; the largest vertex valence is at most 6 on a 27-vertex ellipse
//!   ring, against 26 for the checked fan clip.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use truck_shapeops::boolean::cap_chart::triangle_chart;
use truck_shapeops::boolean::nary::RationalNet;
use truck123d::realize::leaf::{earclip_balanced, earclip_checked};

fn ellipse_ring(count: usize, rx: f64, ry: f64) -> Vec<(f64, f64)> {
    (0..count)
        .map(|index| {
            let angle = std::f64::consts::TAU * (index as f64) / (count as f64);
            (rx * angle.cos(), ry * angle.sin())
        })
        .collect()
}

fn edge_key(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

fn triangle_edges(triangles: &[[usize; 3]]) -> BTreeMap<(usize, usize), usize> {
    let mut counts: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for tri in triangles {
        for slot in 0..3 {
            *counts
                .entry(edge_key(tri[slot], tri[(slot + 1) % 3]))
                .or_default() += 1;
        }
    }
    counts
}

fn max_valence(triangles: &[[usize; 3]]) -> usize {
    let mut valence: BTreeMap<usize, usize> = BTreeMap::new();
    for (a, b) in triangle_edges(triangles).keys() {
        *valence.entry(*a).or_default() += 1;
        *valence.entry(*b).or_default() += 1;
    }
    valence.values().copied().max().unwrap_or(0)
}

fn signed_area(poly: &[(f64, f64)]) -> f64 {
    let mut twice = 0.0;
    for index in 0..poly.len() {
        let a = poly[index];
        let b = poly[(index + 1) % poly.len()];
        twice += a.0 * b.1 - b.0 * a.1;
    }
    0.5 * twice
}

#[test]
fn cap1_balanced_cap_has_no_hub() {
    let poly = ellipse_ring(27, 10.0, 6.0);
    let balanced = earclip_balanced(&poly).expect("the ellipse ring triangulates");
    let fan = earclip_checked(&poly).expect("the ellipse ring triangulates as a fan");
    assert_eq!(
        balanced.len(),
        25,
        "a 27-gon triangulates into 25 triangles"
    );
    assert_eq!(fan.len(), 25, "the checked clip also emits 25 triangles");
    let balanced_valence = max_valence(&balanced);
    let fan_valence = max_valence(&fan);
    assert!(
        balanced_valence <= 6,
        "the balanced cap has no fan hub: largest valence {balanced_valence}, expected <= 6"
    );
    assert_eq!(
        fan_valence, 26,
        "the checked cap is a fan from one rim vertex (valence 26)"
    );
}

#[test]
fn cap1_balanced_cap_covers_the_ring() {
    let poly = ellipse_ring(27, 10.0, 6.0);
    let triangles = earclip_balanced(&poly).expect("the ellipse ring triangulates");
    let counts = triangle_edges(&triangles);
    for index in 0..poly.len() {
        let key = edge_key(index, (index + 1) % poly.len());
        assert_eq!(
            counts.get(&key).copied(),
            Some(1),
            "ring edge {key:?} is used by exactly one cap triangle"
        );
    }
    for (edge, uses) in &counts {
        let lo = edge.0;
        let hi = edge.1;
        let is_ring = hi == lo + 1 || (lo == 0 && hi == poly.len() - 1);
        if !is_ring {
            assert_eq!(
                *uses, 2,
                "diagonal {edge:?} is used by exactly two triangles"
            );
        }
    }
    let ring_area = signed_area(&poly).abs();
    let triangle_area: f64 = triangles
        .iter()
        .map(|tri| {
            let a = poly[tri[0]];
            let b = poly[tri[1]];
            let c = poly[tri[2]];
            let twice = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
            0.5 * twice.abs()
        })
        .sum();
    let relative = (triangle_area - ring_area).abs() / ring_area;
    assert!(
        relative <= 1.0e-9,
        "the cap area {triangle_area} equals the ring area {ring_area} (relative {relative})"
    );
}

fn homogeneous(controls: &[[f64; 3]], weights: &[f64]) -> Vec<[f64; 4]> {
    controls
        .iter()
        .zip(weights.iter())
        .map(|(point, weight)| {
            [
                point[0] * weight,
                point[1] * weight,
                point[2] * weight,
                *weight,
            ]
        })
        .collect()
}

fn dehomogenize(value: [f64; 4]) -> [f64; 3] {
    [
        value[0] / value[3],
        value[1] / value[3],
        value[2] / value[3],
    ]
}

fn eval_curve(controls: &[[f64; 3]], weights: &[f64], t: f64) -> [f64; 3] {
    let mut values = homogeneous(controls, weights);
    let count = values.len();
    for span in 1..count {
        for i in 0..count - span {
            for axis in 0..4 {
                values[i][axis] = (1.0 - t) * values[i][axis] + t * values[i + 1][axis];
            }
        }
    }
    dehomogenize(values[0])
}

fn eval_net(net: &RationalNet, u: f64, v: f64) -> [f64; 3] {
    let (degree_u, degree_v) = net.degrees();
    let control_u = net.knots_u().len() - degree_u - 1;
    let control_v = net.knots_v().len() - degree_v - 1;
    let points = net.points();
    let weights = net.weights();
    let value = |i: usize, j: usize| {
        let index = i + control_u * j;
        let weight = weights[index];
        let point = points[index];
        [
            point[0] * weight,
            point[1] * weight,
            point[2] * weight,
            weight,
        ]
    };
    let mut columns: Vec<[f64; 4]> = Vec::with_capacity(control_v);
    for j in 0..control_v {
        let mut column: Vec<[f64; 4]> = (0..control_u).map(|i| value(i, j)).collect();
        for span in 1..control_u {
            for i in 0..control_u - span {
                for axis in 0..4 {
                    column[i][axis] = (1.0 - u) * column[i][axis] + u * column[i + 1][axis];
                }
            }
        }
        columns.push(column[0]);
    }
    for span in 1..control_v {
        for i in 0..control_v - span {
            for axis in 0..4 {
                columns[i][axis] = (1.0 - v) * columns[i][axis] + v * columns[i + 1][axis];
            }
        }
    }
    dehomogenize(columns[0])
}

fn distance(left: [f64; 3], right: [f64; 3]) -> f64 {
    let d = [left[0] - right[0], left[1] - right[1], left[2] - right[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + t * (b[0] - a[0]),
        a[1] + t * (b[1] - a[1]),
        a[2] + t * (b[2] - a[2]),
    ]
}

fn assert_close(actual: [f64; 3], expected: [f64; 3], label: &str) {
    let error = distance(actual, expected);
    assert!(
        error <= 1.0e-9 * 10.0,
        "{label}: got {actual:?}, expected {expected:?} (error {error})"
    );
}

const SAMPLE: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

#[test]
fn cap1_every_rim_edge_of_an_ear_carries_its_curve() {
    // An ear: two rim edges `a -> b` and `b -> c` meet at the ear tip `b`; the
    // closing diagonal `c -> a` is the straight chord. Both rim curves bulge
    // away from their chords, so a chorded chart cannot reproduce them.
    let a = [0.0, 0.0, 0.0];
    let b = [10.0, 0.0, 0.0];
    let c = [5.0, 8.0, 0.0];
    let ab_controls = vec![a, [6.0, 4.0, 0.0], b];
    let ab_weights = vec![1.0, 1.0, 1.0];
    let bc_controls = vec![b, [9.0, 7.0, 0.0], c];
    let bc_weights = vec![1.0, 1.0, 1.0];
    let net = triangle_chart(
        a,
        b,
        c,
        &ab_controls,
        &ab_weights,
        &bc_controls,
        &bc_weights,
        &[],
        &[],
    )
    .expect("the two-curve ear chart is admitted");
    for t in SAMPLE {
        assert_close(
            eval_net(&net, t, 0.0),
            eval_curve(&ab_controls, &ab_weights, t),
            "the a -> b rim edge follows its authored curve",
        );
        assert_close(
            eval_net(&net, 1.0, t),
            eval_curve(&bc_controls, &bc_weights, t),
            "the b -> c rim edge follows its authored curve",
        );
        assert_close(
            eval_net(&net, t, t),
            lerp(a, c, t),
            "the c -> a diagonal stays the straight chord",
        );
    }
    let ab_bulge = distance(eval_net(&net, 0.5, 0.0), lerp(a, b, 0.5));
    let bc_bulge = distance(eval_net(&net, 1.0, 0.5), lerp(b, c, 0.5));
    assert!(
        ab_bulge > 0.5,
        "the a -> b edge is the curve, not its chord"
    );
    assert!(
        bc_bulge > 0.5,
        "the b -> c edge is the curve, not its chord"
    );
}

#[test]
fn cap1_triangle_chart_refuses_a_row_that_does_not_end_at_its_vertices() {
    let a = [0.0, 0.0, 0.0];
    let b = [10.0, 0.0, 0.0];
    let c = [5.0, 8.0, 0.0];
    let chord = |_start: [f64; 3], _end: [f64; 3]| (Vec::<[f64; 3]>::new(), Vec::<f64>::new());
    let (empty_controls, empty_weights) = chord(a, b);
    assert!(
        triangle_chart(
            a,
            b,
            c,
            &empty_controls,
            &empty_weights,
            &empty_controls,
            &empty_weights,
            &empty_controls,
            &empty_weights,
        )
        .is_some(),
        "an all-chord triangle is admitted"
    );
    let bad_ab = vec![a, [9.0, 0.0, 0.0]];
    let weights = vec![1.0, 1.0];
    assert!(
        triangle_chart(
            a,
            b,
            c,
            &bad_ab,
            &weights,
            &empty_controls,
            &empty_weights,
            &empty_controls,
            &empty_weights,
        )
        .is_none(),
        "an a -> b row that ends away from b is refused"
    );
    let bad_bc = vec![[9.0, 0.0, 0.0], c];
    assert!(
        triangle_chart(
            a,
            b,
            c,
            &empty_controls,
            &empty_weights,
            &bad_bc,
            &weights,
            &empty_controls,
            &empty_weights,
        )
        .is_none(),
        "a b -> c row that starts away from b is refused"
    );
    let bad_ca = vec![c, [2.0, 2.0, 0.0]];
    assert!(
        triangle_chart(
            a,
            b,
            c,
            &empty_controls,
            &empty_weights,
            &empty_controls,
            &empty_weights,
            &bad_ca,
            &weights,
        )
        .is_none(),
        "a c -> a row that ends away from a is refused"
    );
}
