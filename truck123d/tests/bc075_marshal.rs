//! BC-075 required suite -- the marshal vocabulary for the new-path results.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the BC-070 / BC-040
//! precedent) and exercises the extended `TreeNode` vocabulary over the landed
//! canonical evaluation. Every float comparison is annotated `// H-3` on the
//! same line.
//!
//! Coverage (PACKET.md task 4): serde round-trips for every variant including
//! the dry-trace skip marker; the sweep's failing monocoque tree round-trips;
//! the facts arithmetic consumes the grouped n-ary fuse row; classification and
//! the facts arithmetic typed-refuse the skip marker (never a silent skip); and
//! a genuinely unknown shape refuses with the NEW distinct `E_VOCABULARY_GAP`
//! code, never the borrowed `E_UNSUPPORTED_ENVELOPE`.

#![deny(clippy::unwrap_used)]
#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    dead_code,
    unused_imports
)]

use truck123d::test_internals::bd_bridge;
use truck123d::test_internals::exceptions;
use truck123d::test_internals::facade;
use truck123d::test_internals::gil;
use truck123d::test_internals::glb_emit;
use truck123d::test_internals::marshal;
use truck123d::test_internals::python;

pub use exceptions::{Refused, TruckError, Unresolved};

use bd_bridge::{BooleanNode, FilletNode, PartSpec, SolidSpec, TreeNode};
use facade::ModeValue;
use truck_epistemics::Policy;

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// A placed construction part at `(x, y, z)`.
fn placed(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// A placed construction part at the local origin.
fn part(solid: SolidSpec) -> TreeNode {
    placed(solid, 0.0, 0.0, 0.0)
}

/// A canonical box solid centered on the local origin.
fn box_solid(length: f64, width: f64, height: f64) -> SolidSpec {
    SolidSpec::Box {
        length,
        width,
        height,
    }
}

// ---------------------------------------------------------------------------
// Serde round-trips for every TreeNode variant
// ---------------------------------------------------------------------------

#[test]
fn every_tree_node_variant_round_trips() {
    let p = part(box_solid(1.0, 1.0, 1.0));
    let group = TreeNode::Group {
        group: vec![p.clone(), p.clone()],
        label: Some("group".to_string()),
        color: None,
    };
    let boolean = TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(p.clone()),
            b: Box::new(p.clone()),
            label: None,
            color: None,
        },
        placement: None,
    };
    let fillet = TreeNode::Fillet {
        fillet: FilletNode {
            base: Box::new(p.clone()),
            radius: 0.5,
            edges: Vec::new(),
        },
    };
    let skip = TreeNode::SkipMarker {
        skip_marker: "fuse".to_string(),
    };

    for node in [p, group, boolean, fillet, skip] {
        let json = serde_json::to_string(&node).expect("a TreeNode serializes");
        let back: TreeNode = serde_json::from_str(&json).expect("a TreeNode re-parses");
        assert_eq!(node, back, "round trip must be lossless: {json}");
    }
}

// ---------------------------------------------------------------------------
// The sweep's failing monocoque tree round-trips
// ---------------------------------------------------------------------------

#[test]
fn mono_shape_round_trips() {
    // The exact tree the dry-trace SWEEP-BC sweep produced for f1/monocoque
    // before BC-075 (`{"skip_marker": ...}` inside the monocoque group). It
    // collapses into a vocabulary gap under the old four-variant TreeNode.
    let mono = r#"{"group":[{"skip_marker":"fuse"},{"skip_marker":"fuse"}],"label":"monocoque"}"#;
    let tree: TreeNode = serde_json::from_str(mono).expect("the sweep's monocoque tree parses");

    match &tree {
        TreeNode::Group { group, label, .. } => {
            assert_eq!(label.as_deref(), Some("monocoque"));
            assert_eq!(group.len(), 2, "the survival cell and the roll structure");
            for child in group {
                match child {
                    TreeNode::SkipMarker { skip_marker } => {
                        assert_eq!(
                            skip_marker, "fuse",
                            "the n-ary proud fuse is recorded as a fuse"
                        );
                    }
                    other => panic!("expected a dry-trace skip marker, got {other:?}"),
                }
            }
        }
        other => panic!("expected the monocoque group, got {other:?}"),
    }

    let round = serde_json::to_string(&tree).expect("the monocoque tree serializes");
    let again: TreeNode = serde_json::from_str(&round).expect("the monocoque tree re-parses");
    assert_eq!(tree, again, "the sweep's failing shape now round-trips");
}

// ---------------------------------------------------------------------------
// Consumers: the facts arithmetic consumes the grouped n-ary fuse row
// ---------------------------------------------------------------------------

#[test]
fn facts_arithmetic_consumes_the_grouped_nary_fuse() {
    // The grouped n-ary fuse is recorded as the same-mode left-associated
    // Boolean fold (BC-070); the existing Boolean variant already marshals it.
    // This proves the facts arithmetic still reads the grouped row.
    let base = placed(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5);
    let tools = vec![
        placed(box_solid(1.0, 1.0, 1.0), 2.5, 0.5, 0.5),
        placed(box_solid(1.0, 1.0, 1.0), 4.5, 0.5, 0.5),
    ];
    let policy = Policy::default_construction();
    let outcome = bd_bridge::fuse_nary(&base, &tools, &policy).expect("the grouped fuse delivers");

    // The grouped node is the recorded left-associated binary tree.
    assert!(
        matches!(&outcome.node, TreeNode::Boolean { .. }),
        "the grouped fuse is a same-mode Boolean fold"
    );

    // The node's measured volume (the fold arithmetic) is the grouped union.
    let volume = bd_bridge::node_volume(&outcome.node).expect("the grouped node measures");
    assert!(
        (volume - 3.0).abs() < 1.0e-4,
        "three disjoint unit boxes union to 3"
    ); // H-3

    // The full facts arithmetic consumes the same grouped row. FCT-1 (owner
    // 2026-11-02, "match OCC"): a boolean's facts describe its RESULT, so the
    // union of three disjoint unit boxes is three solids (was 1 under the
    // retired base-operand rule).
    let facts = bd_bridge::tree_facts(&outcome.node).expect("the grouped row answers facts");
    assert_eq!(
        facts.solid_count, 3,
        "three disjoint unit boxes union to three solids"
    );
    // BO-061: volume is OFF the generation path — the facts carry the
    // arithmetic operand-prior BRACKET, not the certified fold value. The
    // sound contract: the bracket CONTAINS the true volume (3.0 = the exact
    // union of three disjoint unit boxes), not that the scalar midpoint
    // equals it.
    let (lo, hi) = (facts.volume_bracket[0], facts.volume_bracket[1]);
    assert!(
        lo <= 3.0 + 1.0e-4 && hi >= 3.0 - 1.0e-4,
        "the arithmetic bracket contains the union's true volume: [{lo}, {hi}]"
    ); // H-3
}

// ---------------------------------------------------------------------------
// Consumers: the new skip-marker kind is refused TYPED, never silently skipped
// ---------------------------------------------------------------------------

#[test]
fn consumers_refuse_a_skip_marker_typed() {
    let marker = TreeNode::SkipMarker {
        skip_marker: "cut".to_string(),
    };
    // Classification has no carrier to classify.
    assert!(
        bd_bridge::operand_carrier_class(&marker).is_err(),
        "classification must refuse a skip marker typed"
    );
    // The facts arithmetic refuses (a nested marker is not silently dropped).
    assert!(
        bd_bridge::tree_facts(&marker).is_err(),
        "the facts arithmetic must refuse a skip marker typed"
    );
    assert!(
        bd_bridge::node_volume(&marker).is_err(),
        "the volume arithmetic must refuse a skip marker typed"
    );
    assert!(
        bd_bridge::node_world_bbox(&marker).is_err(),
        "the bbox evaluation must refuse a skip marker typed"
    );

    // A marker nested in a group is refused too (never a silent skip that would
    // drop a body from the count).
    let nested = TreeNode::Group {
        group: vec![
            part(box_solid(1.0, 1.0, 1.0)),
            TreeNode::SkipMarker {
                skip_marker: "fuse".to_string(),
            },
        ],
        label: None,
        color: None,
    };
    assert!(
        bd_bridge::tree_facts(&nested).is_err(),
        "a group carrying a skip marker must refuse typed"
    );
}

// ---------------------------------------------------------------------------
// A genuinely unknown shape refuses with the NEW typed code
// ---------------------------------------------------------------------------

#[test]
fn unknown_shape_refuses_with_the_new_vocabulary_gap_code() {
    // A node shape outside the recorded vocabulary (an unrecorded solid kind)
    // does not match any TreeNode variant.
    let unknown =
        r#"{"part":{"solid":{"kind":"not_a_recorded_carrier"},"x":0.0,"y":0.0,"z":0.0,"rz":0.0}}"#;
    let error =
        serde_json::from_str::<TreeNode>(unknown).expect_err("an unknown shape must not parse");

    let payload = bd_bridge::vocabulary_gap_payload(&error.to_string());
    assert!(
        payload.case.starts_with("vocabulary gap"),
        "the payload names the gap: {}",
        payload.case
    );
    assert_eq!(payload.envelope.as_deref(), Some("vocabulary_gap"));
    assert_eq!(payload.reason.as_deref(), Some(error.to_string().as_str()));

    // The distinct code, not the borrowed envelope slug.
    assert_eq!(
        marshal::refusal_code_for_case(&payload.case),
        "E_VOCABULARY_GAP"
    );
    assert_ne!(
        marshal::refusal_code_for_case(&payload.case),
        "E_UNSUPPORTED_ENVELOPE"
    );

    // The known cases keep their landed code (the table is unchanged).
    assert_eq!(
        marshal::refusal_code_for_case("unsupported_envelope"),
        "E_UNSUPPORTED_ENVELOPE"
    );
    assert_eq!(
        marshal::refusal_code_for_case("construct_refused"),
        "E_CONSTRUCT_REFUSED"
    );
}
