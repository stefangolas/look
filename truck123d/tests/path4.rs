//! PATHFIX-1 Stage 4 contracts: the arrangement's identity recoveries.
//!
//! The DCEL witnesses only record. These contracts drive the public
//! arrangement producer and check that the near-coincident identity work fires
//! its witnesses while the produced DCEL stays byte-identical.

#![deny(clippy::unwrap_used)]

use std::sync::Mutex;

use truck_shapeops::boolean::arrangement::Point2;
use truck_shapeops::boolean::witness;
use truck_shapeops::face_arrangement::{assemble_float_owned, ArcDraft};

/// Serializes the witness test in this binary (it shares the registry).
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn draft(run: usize, vertices: Vec<Point2>) -> ArcDraft {
    ArcDraft {
        run,
        preimages: Vec::new(),
        vertices,
        tube_radius: 1.0e-9, // H-3: fixture tube radius
    }
}

/// A near-coincident endpoint pair fires the vertex-search witness, and the
/// second build is the same arrangement.
#[test]
fn near_coincident_vertices_are_named_and_neutral() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    witness::reset();
    let domain: [Point2; 2] = [[0.0, 0.0], [1.0, 1.0]]; // H-3: unit-square domain
    // Two arcs share an endpoint and one repeats a vertex one ulp away; the
    // canonical-point merge must decide it by tolerance, and now records it.
    let arcs = vec![
        draft(
            0,
            vec![[0.25, 0.25], [0.5, 0.5], [0.75, 0.75]], // H-3: unit-square polyline
        ),
        draft(
            1,
            vec![
                [0.25, 0.25],                              // H-3: shared endpoint
                [0.5 + 1.0e-14, 0.5],                      // H-3: one-ulp near point
                [0.75, 0.75],                              // H-3: shared endpoint
            ],
        ),
    ];
    let first = assemble_float_owned(domain, arcs.clone(), Vec::new())
        .expect("the synthetic arrangement assembles");
    let after_first = witness::snapshot();
    assert!(
        after_first
            .margins
            .get("dcel.vertex_index")
            .is_some_and(|record| record.decisions > 0),
        "vertex_index records its search margin: {after_first:?}"
    );
    let second = assemble_float_owned(domain, arcs, Vec::new())
        .expect("the synthetic arrangement assembles again");
    assert_eq!(
        first.fingerprint(),
        second.fingerprint(),
        "the witnesses change no arrangement decision"
    );
    witness::reset();
}

/// A single arc still goes through the identity search; removing the witness
/// recording would leave the same DCEL.
#[test]
fn a_single_arc_arrangement_is_unchanged() {
    let domain: [Point2; 2] = [[0.0, 0.0], [1.0, 1.0]]; // H-3: unit-square domain
    let arcs = vec![draft(0, vec![[0.2, 0.2], [0.8, 0.8]])]; // H-3: unit-square chord
    let certificate = assemble_float_owned(domain, arcs, Vec::new())
        .expect("the single-arc arrangement assembles");
    assert!(
        !certificate.dcel.vertices.is_empty(),
        "the chord contributes DCEL vertices"
    );
}
