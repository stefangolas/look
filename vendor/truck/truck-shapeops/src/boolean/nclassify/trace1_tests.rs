#![deny(clippy::unwrap_used)]

//! TRACE-1 contract tests moved out of `nclassify.rs`'s `mod tests` so the
//! over-cap file shrinks beneath its G9 base length.

use super::nary_classify;
use crate::boolean::boolfn::Signature;
use crate::boolean::nary::{
    tetra_boundary_for_tests, CellSegmentSource, FaceRef, FragmentGeometry, LeafBoundary, LeafSolid,
};
use crate::boolean::select::{Fragment, Fragments};

pub(crate) fn box_boundary(lo: [f64; 3], hi: [f64; 3]) -> LeafBoundary {
    let template = tetra_boundary_for_tests();
    let Some(first) = template.faces().first() else {
        unreachable!("the tetra template has a face");
    };
    let Some(&carrier) = first.carriers().first() else {
        unreachable!("the tetra template face has a carrier");
    };
    let mut line = first.carriers().to_vec();
    line.push(carrier);
    let Some(boundary) = LeafBoundary::from_parts(
        vec![
            [lo[0], lo[1], lo[2]],
            [hi[0], lo[1], lo[2]],
            [hi[0], hi[1], lo[2]],
            [lo[0], hi[1], lo[2]],
            [lo[0], lo[1], hi[2]],
            [hi[0], lo[1], hi[2]],
            [hi[0], hi[1], hi[2]],
            [lo[0], hi[1], hi[2]],
        ],
        vec![
            (vec![0, 3, 2, 1], line.clone()),
            (vec![4, 5, 6, 7], line.clone()),
            (vec![0, 1, 5, 4], line.clone()),
            (vec![1, 2, 6, 5], line.clone()),
            (vec![2, 3, 7, 6], line.clone()),
            (vec![3, 0, 4, 7], line),
        ],
    ) else {
        unreachable!("the box boundary is closed and oriented");
    };
    boundary
}

fn fragment_with_partners(
    owner: usize,
    leaves: usize,
    face: u32,
    coords: &[[f64; 3]],
    loops: Vec<Vec<usize>>,
    ids: &[u64],
    segments: &[(CellSegmentSource, Option<usize>)],
) -> Fragment {
    let sources: Vec<CellSegmentSource> = segments.iter().map(|(source, _)| *source).collect();
    let partners: Vec<Option<usize>> = segments.iter().map(|(_, partner)| *partner).collect();
    let Some(geometry) = FragmentGeometry::from_parts_with_sources_and_partners(
        FaceRef::new(owner, face),
        0,
        coords.to_vec(),
        loops,
        ids.to_vec(),
        sources,
        partners,
    ) else {
        unreachable!("an audited cell geometry with partners");
    };
    let mut bits = vec![false; leaves];
    if let Some(bit) = bits.get_mut(owner) {
        *bit = true;
    }
    Fragment::certified(Signature::from_bits(&bits), geometry)
}

#[test]
fn r4_flips_the_named_partner_bit_on_a_three_leaf_row() {
    let leaves = vec![
        LeafSolid::from_boundary(50, box_boundary([-1.0, -1.0, 0.0], [1.0, 1.0, 2.0])),
        LeafSolid::from_boundary(51, box_boundary([10.0, 10.0, 10.0], [11.0, 11.0, 11.0])),
        // Leaf 2 really crosses at the trace: it holds the first fragment
        // (z = 0) and not the second (z up to 1). R4 checks a trace flip
        // against the fragments' own samples, so a partner placed far from
        // its own trace (as this test once did, at 20..21) is a touching
        // cell, not a crossing, and is classified directly.
        LeafSolid::from_boundary(52, box_boundary([-1.0, -1.0, -1.0], [2.0, 2.0, 0.2])),
    ];
    let coords = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let ids = [100, 101, 102, 103];
    let trace = CellSegmentSource::Trace;
    let authored = CellSegmentSource::FaceBoundary;
    let first = fragment_with_partners(
        0,
        3,
        0,
        &coords,
        vec![vec![0, 1, 2]],
        &ids,
        &[(trace, Some(2)), (authored, None), (authored, None)],
    );
    let second = fragment_with_partners(
        0,
        3,
        0,
        &coords,
        vec![vec![1, 0, 3]],
        &ids,
        &[(trace, Some(2)), (authored, None), (authored, None)],
    );
    let fragments = Fragments::new(vec![first, second]);
    let Some(signatures) = nary_classify(&fragments, &leaves).ok() else {
        unreachable!("the named partner classifies");
    };
    let Some(left) = signatures.get(0) else {
        unreachable!("first signature");
    };
    let Some(right) = signatures.get(1) else {
        unreachable!("second signature");
    };
    assert!(left.minus().bit(0) && right.minus().bit(0));
    assert_eq!(
        left.minus().bit(1),
        right.minus().bit(1),
        "leaf 1 is untouched by a leaf-2 trace"
    );
    assert_ne!(
        left.minus().bit(2),
        right.minus().bit(2),
        "crossing the trace flips exactly the named partner leaf 2"
    );
}

#[test]
fn r4_treats_an_explicit_two_leaf_partner_as_one_minus_owner() {
    let leaves = vec![
        LeafSolid::from_boundary(60, box_boundary([-1.0, -1.0, 0.0], [1.0, 1.0, 2.0])),
        LeafSolid::from_boundary(61, box_boundary([0.8, 0.8, 1.5], [0.9, 0.9, 2.5])),
    ];
    let coords0 = [
        [-1.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0],
    ];
    let ids0 = [0, 1, 2, 3];
    let trace = CellSegmentSource::Trace;
    let authored = CellSegmentSource::FaceBoundary;
    let far = fragment_with_partners(
        0,
        2,
        0,
        &coords0,
        vec![vec![0, 1, 2, 3]],
        &ids0,
        &[
            (authored, None),
            (trace, Some(1)),
            (authored, None),
            (authored, None),
        ],
    );
    let coords1 = [
        [1.0, 1.0, 2.0],
        [1.0, 2.0, 2.0],
        [2.0, 2.0, 2.0],
        [2.0, 1.0, 2.0],
    ];
    let ids1 = [2, 3, 4, 5];
    let near = fragment_with_partners(
        0,
        2,
        1,
        &coords1,
        vec![vec![0, 1, 2, 3]],
        &ids1,
        &[
            (trace, Some(1)),
            (authored, None),
            (authored, None),
            (authored, None),
        ],
    );
    let fragments = Fragments::new(vec![far, near]);
    let Some(signatures) = nary_classify(&fragments, &leaves).ok() else {
        unreachable!("the arc pair classifies");
    };
    let Some(first) = signatures.get(0) else {
        unreachable!("first signature");
    };
    let Some(second) = signatures.get(1) else {
        unreachable!("second signature");
    };
    assert!(first.minus().bit(0) && second.minus().bit(0));
    assert!(!first.minus().bit(1) && second.minus().bit(1));
}
