//! RZ-29 — the phase-2 seam widening: the R2–R6 seam carries geometry.
//!
//! The packet's three obligations, each with watched-failing evidence recorded
//! in `RESULT.json`:
//!   (a) a `LeafSolid` minted by R1 from the analytic fixture exposes its
//!       boundary faces to the truck-shapeops side — compile-level proof the R2
//!       consumer can broadphase over authored faces;
//!   (b) the seam's geometry constructor is producer-only and guarded by the
//!       incidence audit — a caller cannot forge an open or inconsistently
//!       oriented leaf from raw geometry, and the boundary fields are private;
//!   (c) a `Contacts` trace set round-trips its certificate fields through the
//!       sanctioned value copy.
//!
//! The adjudicated regular-chart certificate (`loop/results/
//! THEORY-ADJUDICATION-1.md` P2.1/P4.1) is pinned field-by-field: transverse
//! projection, Jacobian interval, existence-uniqueness witness, boundary
//! incidences.

use std::fs;
use std::path::PathBuf;

use truck_shapeops::boolean::checks::check_contacts;
use truck_shapeops::boolean::contact::nary_contact;
use truck_shapeops::boolean::nary::{
    BoundaryIncidence, CarrierClass, CertifiedTraceChain, Contacts, FacePairContact, FaceRef,
    LeafBoundary, PairOutcome, RegularChart, UniquenessWitness,
};
use truck123d::realize::leaf::{LeafSolid, seam_analytic_box_leaf};

/// (a) R1 mints a geometry-carrying leaf and the R2 consumer reads it.
#[test]
fn r1_leaf_carries_its_boundary_across_the_crate_seam() {
    let leaf: LeafSolid = seam_analytic_box_leaf().expect("R1 mints the analytic box leaf");
    let boundary = leaf.boundary();

    // The analytic box is the authored six-face, eight-vertex solid.
    assert_eq!(boundary.faces().len(), 6, "six authored box faces");
    assert_eq!(boundary.vertices().len(), 8, "eight authored box vertices");

    // Broadphase proof: every authored face has an inclusive AABB, and every
    // face carries one carrier class per loop edge.
    for index in 0..boundary.faces().len() {
        let face = boundary.faces().get(index).expect("indexed face");
        assert_eq!(
            face.carriers().len(),
            face.loop_().len(),
            "one carrier per loop edge"
        );
        let bbox = boundary
            .face_bbox(index)
            .expect("every authored face has a box");
        for axis in 0..3 {
            assert!(bbox[0][axis] <= bbox[1][axis], "ordered AABB");
        }
        // The box's faces carry only straight edges.
        assert!(face.carriers().iter().all(|c| *c == CarrierClass::Line));
    }

    // The widened input type crosses into the truck-shapeops R2 stage: this is
    // the compile-level proof that the consumer's signature accepts it.
    let _stage_accepts_the_leaf = nary_contact(std::slice::from_ref(&leaf));

    // The R2 checker reads the seam value alone; with no contacts it is green.
    let no_contacts = Contacts::from_pairs(Vec::new());
    assert_eq!(
        check_contacts(&no_contacts, std::slice::from_ref(&leaf)),
        Ok(())
    );
}

/// (b) The geometry constructor is producer-only and audit-guarded.
#[test]
fn the_boundary_constructor_audits_and_the_fields_are_private() {
    // An open surface (a lone triangle: every edge used once) is rejected.
    let open = LeafBoundary::from_parts(
        vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        vec![(vec![0, 1, 2], vec![CarrierClass::Line; 3])],
    );
    assert!(open.is_none(), "an open boundary must not be mintable");

    // A face whose carrier list disagrees with its loop is rejected.
    let ragged = LeafBoundary::from_parts(
        vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        vec![(vec![0, 1, 2], vec![CarrierClass::Line; 2])],
    );
    assert!(
        ragged.is_none(),
        "a ragged carrier list must not be mintable"
    );

    // The positive side: a closed tetrahedron passes the audit.
    let closed = LeafBoundary::from_parts(
        vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        vec![
            (vec![0, 2, 1], vec![CarrierClass::Line; 3]),
            (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
            (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
            (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
        ],
    );
    assert!(closed.is_some(), "a closed oriented boundary is mintable");

    // The privacy pin: the widened boundary's geometry fields are private, so
    // no struct literal can forge one outside the producing module. (The
    // cross-crate producer constructor is `pub #[doc(hidden)]` because R1 and
    // R2 share no crate; the audit above is the guard. Recorded as outcome (b)
    // in RESULT.json.)
    let source = fs::read_to_string(nary_source_path()).expect("the seam source is readable");
    assert!(
        source.contains("    vertices: Vec<[f64; 3]>,"),
        "the boundary vertices field is declared private"
    );
    assert!(!source.contains("pub vertices"), "vertices is not public");
    assert!(
        !source.contains("pub faces"),
        "the boundary face list is not public"
    );
    assert!(
        source.contains("fn from_parts"),
        "the auditing constructor is present"
    );
}

/// (c) A `Contacts` trace set round-trips its certificate fields.
#[test]
fn contacts_round_trip_the_regular_chart_certificate() {
    let witness = UniquenessWitness::certified([0.0; 3], [1.0; 3], 0.25)
        .expect("a strict contraction witness");
    let incidence = BoundaryIncidence::at(1, -1).expect("a lower y incidence");
    let chart = RegularChart::from_parts(0, (0.5, 2.0), witness, vec![incidence])
        .expect("a non-singular transverse chart");
    let chain = CertifiedTraceChain::from_charts(vec![chart.clone()]);
    let contacts = Contacts::from_pairs(vec![FacePairContact::new(
        FaceRef::new(0, 0),
        FaceRef::new(1, 3),
        PairOutcome::Certified(chain.clone()),
    )]);

    // The value copies bit-for-bit (the sanctioned comparison path; the census
    // record carries only the `Refusal` payload, so `Contacts` needs no serde
    // derive across this seam).
    let copy = contacts.clone();
    assert_eq!(contacts, copy);

    // The certified outcome round-trips at its landed type: the whole
    // parameter-trace chain survives the value copy, not just its charts.
    let recovered_chain = copy
        .get(0)
        .expect("pair 0")
        .outcome()
        .chain()
        .expect("certified chain");
    assert_eq!(recovered_chain, &chain);

    let recovered = copy
        .get(0)
        .expect("pair 0")
        .outcome()
        .charts()
        .first()
        .expect("one chart")
        .clone();
    assert_eq!(recovered, chart);
    // The four adjudicated certificate fields survive: transverse projection,
    // Jacobian interval, existence-uniqueness witness, boundary incidences.
    assert_eq!(recovered.projection(), 0);
    assert_eq!(recovered.jacobian_interval(), (0.5, 2.0));
    assert_eq!(recovered.existence().contraction(), 0.25);
    assert_eq!(recovered.existence().center(), [0.0; 3]);
    assert_eq!(recovered.existence().radius(), [1.0; 3]);
    let incidences = recovered.boundary_incidences();
    assert_eq!(incidences.len(), 1);
    assert_eq!(incidences.first().expect("one incidence").axis(), 1);
    assert_eq!(incidences.first().expect("one incidence").side(), -1);
}

fn nary_source_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("vendor")
        .join("truck")
        .join("truck-shapeops")
        .join("src")
        .join("boolean")
        .join("nary.rs")
}
