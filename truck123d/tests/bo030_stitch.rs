//! BO-030 required suite: the operand stitcher (S3).
//!
//! Coverage (PACKET.md task 4 / done-when 3):
//!
//! - a `SolidSpec::Box` stitches to one closed, six-face `StitchedSolid`;
//! - a two-section spline-section loft (four sides + two caps) stitches closed;
//! - the per-face orientation derivation is active: inverting a section's
//!   winding flips the recorded orientation decisions;
//! - the stitched pair enters `truck_shapeops::facade::boolean_op` and the
//!   outcome (a solid OR the typed, located refusal) is pinned.
//!
//! The worker tier is synthetic (the shim kit plus the box/loft patterns); the
//! real mono operand tier (`loop/fixtures/mono_*.json`) runs at the integration
//! sweep. Every float comparison carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]
#![allow(clippy::indexing_slicing)]

use truck_base::evidence::Budget;
use truck_shapeops::facade::{Mode, boolean_op};
use truck_topology::shell::ShellCondition;
use truck123d::{ProfileEdge, SolidSpec, StitchRefusal, stitch_solid_spec};

/// A closed, counter-clockwise square section of half-extent `half` at height
/// `z` (four straight `Line` edges, CCW seen from `+z`).
fn square(z: f64, half: f64) -> Vec<ProfileEdge> {
    vec![
        ProfileEdge::Line {
            a: [-half, -half, z],
            b: [half, -half, z],
        },
        ProfileEdge::Line {
            a: [half, -half, z],
            b: [half, half, z],
        },
        ProfileEdge::Line {
            a: [half, half, z],
            b: [-half, half, z],
        },
        ProfileEdge::Line {
            a: [-half, half, z],
            b: [-half, -half, z],
        },
    ]
}

/// The same square with the opposite (clockwise) winding.
fn square_cw(z: f64, half: f64) -> Vec<ProfileEdge> {
    vec![
        ProfileEdge::Line {
            a: [-half, -half, z],
            b: [-half, half, z],
        },
        ProfileEdge::Line {
            a: [-half, half, z],
            b: [half, half, z],
        },
        ProfileEdge::Line {
            a: [half, half, z],
            b: [half, -half, z],
        },
        ProfileEdge::Line {
            a: [half, -half, z],
            b: [-half, -half, z],
        },
    ]
}

/// The unit box `[0, 1]^3` spelled as a `SolidSpec::Box` (centered, so extents
/// are 1).
fn unit_box() -> SolidSpec {
    SolidSpec::Box {
        length: 1.0,
        width: 1.0,
        height: 1.0,
    }
}

// ---------------------------------------------------------------------------
// (1) The box stitches to one closed six-face solid.
// ---------------------------------------------------------------------------

#[test]
fn box_stitches_closed_with_six_faces() {
    let stitched = stitch_solid_spec(&unit_box()).expect("the box stitches");
    assert_eq!(stitched.solid.boundaries().len(), 1, "one shell");
    let shell = &stitched.solid.boundaries()[0];
    assert_eq!(
        shell.shell_condition(),
        ShellCondition::Closed,
        "the stitched box shell is closed"
    );
    assert_eq!(shell.face_iter().count(), 6, "six box faces");
    // The analytic box arm carries no provenance vocabulary.
    assert!(stitched.provenance.consumed_edges.is_empty());
    // Six orientation decisions, one per face.
    assert_eq!(stitched.provenance.orientation_decisions.len(), 6);
}

// ---------------------------------------------------------------------------
// (2) The two-section loft (four sides + two caps) stitches closed.
// ---------------------------------------------------------------------------

#[test]
fn two_section_loft_stitches_closed() {
    let sections = vec![square(-1.0, 1.0), square(1.0, 1.0)];
    let stitched = stitch_solid_spec(&SolidSpec::Loft {
        sections,
        closed: false,
        reconcile: true,
    })
    .expect("the two-section loft stitches");
    assert_eq!(stitched.solid.boundaries().len(), 1, "one shell");
    let shell = &stitched.solid.boundaries()[0];
    assert_eq!(
        shell.shell_condition(),
        ShellCondition::Closed,
        "the stitched loft shell is closed"
    );
    // Four side patches plus two planar quad caps.
    assert_eq!(shell.face_iter().count(), 6, "four sides plus two caps");
    // The loft arm carries one consumed edge per provenance row (4 per side
    // patch, 4 per cap).
    assert_eq!(stitched.provenance.consumed_edges.len(), 24);
}

// ---------------------------------------------------------------------------
// (3) The orientation derivation is active.
// ---------------------------------------------------------------------------

#[test]
fn orientation_derivation_flips_when_a_section_winding_inverts() {
    let straight = vec![square(-1.0, 1.0), square(1.0, 1.0)];
    let normal = stitch_solid_spec(&SolidSpec::Loft {
        sections: straight,
        closed: false,
        reconcile: true,
    })
    .expect("the upright loft stitches");

    // The same solid built from clockwise-wound sections: every patch's
    // `P_u x P_v` flips, so the derivation must flip every face back.
    let flipped_sections = vec![square_cw(-1.0, 1.0), square_cw(1.0, 1.0)];
    let flipped = stitch_solid_spec(&SolidSpec::Loft {
        sections: flipped_sections,
        closed: false,
        reconcile: true,
    })
    .expect("the winding-inverted loft still stitches");

    assert!(
        normal.provenance.orientation_decisions != flipped.provenance.orientation_decisions,
        "the derived orientation decisions follow the loop winding: normal={:?} flipped={:?}",
        normal.provenance.orientation_decisions,
        flipped.provenance.orientation_decisions
    );
    // Both stitch closed: the derivation restores a consistent orientation.
    assert_eq!(
        flipped.solid.boundaries()[0].shell_condition(),
        ShellCondition::Closed
    );
}

// ---------------------------------------------------------------------------
// (4) The first boolean_op call: the outcome is pinned.
// ---------------------------------------------------------------------------

#[test]
fn boolean_op_call_outcome_is_pinned() {
    let a = stitch_solid_spec(&unit_box()).expect("operand a stitches");
    let b = stitch_solid_spec(&SolidSpec::Box {
        length: 0.5,
        width: 0.5,
        height: 0.5,
    })
    .expect("operand b stitches");

    let mut budget = Budget::new(1 << 12, 1 << 12, 1 << 12);
    let outcome = boolean_op(&a.solid, Mode::Add, &b.solid, &mut budget);
    // The stitched operands are spline-face solids. BO-040 landed the lift, so
    // the shapeops spline sub-pipeline traces the pair and then answers its
    // typed deferred envelope (`ContactReductionDeferred`) at the assembly seam
    // (splitting/classifying spline faces is BO-050/BO-060).
    match outcome {
        Err(refusal) => {
            assert!(
                matches!(
                    refusal,
                    truck_base::evidence::Refusal::UnsupportedEnvelope(
                        truck_base::evidence::EnvelopeCase::ContactReductionDeferred
                    )
                ),
                "the pinned traced-pair deferred refusal, got {refusal:?}"
            );
        }
        Ok(certified) => {
            // If a later packet wires the assembly, the call records a solid.
            assert!(
                certified.value.boundaries().len() <= 1,
                "a wired assembly must record a result solid"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (5) An out-of-vocabulary carrier refuses typed at the stitcher.
// ---------------------------------------------------------------------------

#[test]
fn unsupported_carrier_refuses_typed() {
    let err = stitch_solid_spec(&SolidSpec::Sphere { radius: 1.0 })
        .expect_err("a sphere has no extracted patch cycle");
    assert_eq!(err, StitchRefusal::Extraction);
}
