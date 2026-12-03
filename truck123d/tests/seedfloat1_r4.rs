//! SEEDFLOAT-1: the graded three-axis point seed when no box seed applies.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test seedfloat1_r4 -- --nocapture
//! ```

#![deny(clippy::unwrap_used)]

use std::path::PathBuf;
use std::time::Instant;

use truck_shapeops::boolean::nary::{
    CarrierClass, Contacts, ExhaustivenessTier, IntersectionCover, LeafBoundary, LeafSolid,
    RegularChart, RegularLeaf, UniquenessWitness,
};
use truck_shapeops::boolean::nclassify::nary_classify;
use truck_shapeops::boolean::nsplit::nary_split;
use truck_shapeops::boolean::select::{Fragments, Signatures};
use truck_shapeops::boolean::witness;
use truck123d::realize::realize_tree;
use truck123d::{BooleanNode, ModeValue, TreeNode};

const BOX_QUADS: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];

fn corners(lo: [f64; 3], hi: [f64; 3]) -> Vec<[f64; 3]> {
    vec![
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ]
}

fn box_faces(offset: usize, reversed: bool) -> Vec<(Vec<usize>, Vec<CarrierClass>)> {
    BOX_QUADS
        .iter()
        .map(|quad| {
            let mut loop_: Vec<usize> = quad.iter().map(|index| index + offset).collect();
            if reversed {
                loop_.reverse();
            }
            (loop_, vec![CarrierClass::Line; 4])
        })
        .collect()
}

fn box_leaf(witness: u64, lo: [f64; 3], hi: [f64; 3]) -> LeafSolid {
    let boundary = LeafBoundary::from_parts(corners(lo, hi), box_faces(0, false))
        .expect("the synthetic box is closed and oriented");
    LeafSolid::from_boundary(witness, boundary)
}

fn hollow_leaf(
    witness: u64,
    lo: [f64; 3],
    hi: [f64; 3],
    inner_lo: [f64; 3],
    inner_hi: [f64; 3],
) -> LeafSolid {
    let mut vertices = corners(lo, hi);
    vertices.extend(corners(inner_lo, inner_hi));
    let mut faces = box_faces(0, false);
    faces.extend(box_faces(8, true));
    let boundary = LeafBoundary::from_parts(vertices, faces)
        .expect("the synthetic hollow box is closed and oriented");
    LeafSolid::from_boundary(witness, boundary)
}

fn chart() -> RegularChart {
    let existence = UniquenessWitness::certified([0.0; 3], [1.0; 3], 0.5)
        .expect("the synthetic chart witness is well formed");
    RegularChart::from_parts(0, (1.0, 2.0), existence, Vec::new())
        .expect("the synthetic chart is non-singular")
}

fn whole_face_contacts(leaves: &[LeafSolid]) -> Contacts {
    let chart = chart();
    let mut regular = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let ids: Vec<u64> = (0..leaf.boundary().vertices().len() as u64).collect();
        for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
            let cell = RegularLeaf::certified(
                leaf_index,
                face_index as u32,
                0,
                leaf.boundary().vertices().to_vec(),
                vec![face.loop_().to_vec()],
                ids.clone(),
                chart.clone(),
            )
            .expect("the whole authored face is a regular cell");
            regular.push(cell);
        }
    }
    let cover = IntersectionCover::from_parts(
        regular,
        Vec::new(),
        Vec::new(),
        ExhaustivenessTier::Complete,
    );
    Contacts::from_parts(Vec::new(), cover)
}

fn pipeline(leaves: &[LeafSolid]) -> Result<(Fragments, Signatures), String> {
    let contacts = whole_face_contacts(leaves);
    let fragments = nary_split(leaves, &contacts).map_err(|cause| format!("{cause:?}"))?;
    let signatures = nary_classify(&fragments, leaves).map_err(|cause| {
        use truck_epistemics::realize::CauseInfo;
        format!("{cause:?} predicate={:?}", cause.evidence().predicate)
    })?;
    Ok((fragments, signatures))
}

static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    match TEST_LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn float_attempts() -> u64 {
    witness::snapshot()
        .events
        .get(&("r4.float_seed", "attempts"))
        .copied()
        .unwrap_or(0)
}

fn small_leaf_bits(fragments: &Fragments, signatures: &Signatures, small: usize) -> Vec<bool> {
    let mut bits = Vec::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        if geometry.provenance().leaf() == small {
            bits.push(
                signatures
                    .get(index)
                    .is_some_and(|signature| signature.minus().bit(0)),
            );
        }
    }
    bits
}

#[test]
fn a_component_inside_the_other_leafs_box_seeds_inside_from_a_point() {
    let _guard = lock();
    witness::reset();
    let big = box_leaf(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0]); // H-3: synthetic unit-box corners
    let small = box_leaf(1, [3.7, 4.1, 4.3], [5.9, 6.2, 5.7]); // H-3: strictly inside, off the fan diagonals
    let (fragments, signatures) = pipeline(&[big, small]).expect("the inside pair classifies");

    let bits = small_leaf_bits(&fragments, &signatures, 1);
    assert!(!bits.is_empty(), "the small leaf has fragments");
    assert!(
        bits.iter().all(|inside| *inside),
        "the small leaf is inside"
    );
    assert!(float_attempts() > 0, "the box test cannot seed this leaf");
}

#[test]
fn a_component_inside_a_concave_leafs_box_seeds_outside_from_a_point() {
    let _guard = lock();
    witness::reset();
    let big = hollow_leaf(
        0,
        [0.0, 0.0, 0.0],    // H-3: outer corner
        [10.0, 10.0, 10.0], // H-3: outer corner
        [3.0, 3.0, 3.0],    // H-3: cavity corner
        [7.0, 7.0, 7.0],    // H-3: cavity corner
    );
    let small = box_leaf(1, [4.3, 4.6, 4.4], [5.7, 5.9, 5.6]); // H-3: inside the cavity, off the fan diagonals
    let (fragments, signatures) = pipeline(&[big, small]).expect("the hollow pair classifies");

    let bits = small_leaf_bits(&fragments, &signatures, 1);
    assert!(!bits.is_empty(), "the small leaf has fragments");
    assert!(
        bits.iter().all(|inside| !*inside),
        "the small leaf is outside the concave solid"
    );
    assert!(float_attempts() > 0, "the box test cannot seed this leaf");
}

#[test]
fn a_box_seed_keeps_the_certified_path_and_fires_no_point_test() {
    let _guard = lock();
    witness::reset();
    let left = box_leaf(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0]); // H-3: synthetic box
    let right = box_leaf(1, [20.0, 20.0, 20.0], [21.0, 21.0, 21.0]); // H-3: disjoint box
    let (fragments, signatures) = pipeline(&[left, right]).expect("the disjoint pair classifies");

    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        let other = 1 - geometry.provenance().leaf();
        assert!(
            !signatures
                .get(index)
                .expect("one signature per fragment")
                .minus()
                .bit(other),
            "a box-seeded fragment keeps the certified outside answer"
        );
    }
    assert_eq!(
        float_attempts(),
        0,
        "the box path must not fire the point test"
    );
}

#[test]
fn a_component_with_no_agreeing_vote_still_refuses_seed_uncertified() {
    let _guard = lock();
    let slab = box_leaf(0, [0.0, 0.0, 0.0], [10.0, 10.0, 1.0e-10]); // H-3: thin slab
    let film = box_leaf(1, [4.0, 4.0, 0.0], [6.0, 6.0, 1.0e-10]); // H-3: film inside the slab box
    let cause = pipeline(&[slab, film]).expect_err("no axis can decide this component");
    assert!(cause.contains("SeedUncertified"), "{cause}");
}

fn fixture(name: &str) -> TreeNode {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures");
    let path = if name == "rim_bead" {
        base.join("mono_downstream").join("rim_bead.json")
    } else {
        base.join(name)
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str::<TreeNode>(&text).expect("a recorded corpus tree parses")
}

fn row_tree() -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Add,
            a: Box::new(fixture("mono_skin.json")),
            b: Box::new(fixture("rim_bead")),
            label: None,
            color: None,
        },
        placement: None,
    }
}

#[test]
#[ignore = "measurement tier"]
fn the_grown_rim_bead_row_reports_its_first_refusing_stage() {
    let _guard = lock();
    let started = Instant::now();
    match realize_tree(&row_tree()) {
        Ok(_) => eprintln!(
            "SEEDFLOAT-1 row: CONSTRUCTED ms={}",
            started.elapsed().as_millis()
        ),
        Err(refusal) => eprintln!(
            "SEEDFLOAT-1 row: REFUSED stage={:?} refusal={refusal:?} ms={}",
            refusal.stage(),
            started.elapsed().as_millis()
        ),
    }
}
