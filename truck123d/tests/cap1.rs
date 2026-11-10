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
    assert_eq!(balanced.len(), 25, "a 27-gon triangulates into 25 triangles");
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
            assert_eq!(*uses, 2, "diagonal {edge:?} is used by exactly two triangles");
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
