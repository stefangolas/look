//! RIMBEAD-1: the three unpaired cells that stop the grown rim-bead row at R3.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test rimbead1_sliver -- --nocapture
//! ```

use std::path::PathBuf;
use std::time::Instant;

use truck123d::realize::realize_tree;
use truck123d::{BooleanNode, ModeValue, TreeNode};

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
        },
        placement: None,
    }
}

#[test]
#[ignore = "measurement tier"]
fn the_grown_rim_bead_row_reports_its_first_refusing_stage() {
    let started = Instant::now();
    match realize_tree(&row_tree()) {
        Ok(_) => eprintln!(
            "RIMBEAD-1 row: CONSTRUCTED ms={}",
            started.elapsed().as_millis()
        ),
        Err(refusal) => eprintln!(
            "RIMBEAD-1 row: REFUSED stage={:?} refusal={refusal:?} ms={}",
            refusal.stage(),
            started.elapsed().as_millis()
        ),
    }
}

use truck_shapeops::boolean::contact::nary_contact;
use truck_shapeops::boolean::nary::{
    CarrierClass, Contacts, ExhaustivenessTier, IntersectionCover, LeafBoundary, LeafSolid,
};
use truck_shapeops::boolean::nsplit::nary_split;

fn box_leaf() -> LeafSolid {
    let vertices = vec![
        [0.0, 0.0, 0.0], // H-3: unit-box vertex
        [1.0, 0.0, 0.0], // H-3: unit-box vertex
        [1.0, 1.0, 0.0], // H-3: unit-box vertex
        [0.0, 1.0, 0.0], // H-3: unit-box vertex
        [0.0, 0.0, 1.0], // H-3: unit-box vertex
        [1.0, 0.0, 1.0], // H-3: unit-box vertex
        [1.0, 1.0, 1.0], // H-3: unit-box vertex
        [0.0, 1.0, 1.0], // H-3: unit-box vertex
    ];
    let quads = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let boundary = LeafBoundary::from_parts(
        vertices,
        quads
            .iter()
            .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
            .collect(),
    )
    .expect("the synthetic box is closed and oriented");
    LeafSolid::from_boundary(0, boundary)
}

#[test]
fn an_open_cell_still_refuses_with_unpaired_cells() {
    let leaves = vec![box_leaf()];
    let base = nary_contact(&leaves).expect("the analytic box certifies at R2");
    let cell = base
        .cover()
        .regular()
        .iter()
        .find(|cell| cell.face() == 0)
        .expect("face 0 certifies")
        .clone();
    let contacts = Contacts::from_parts(
        Vec::new(),
        IntersectionCover::from_parts(
            vec![cell],
            Vec::new(),
            Vec::new(),
            ExhaustivenessTier::Complete,
        ),
    );
    let cause = nary_split(&leaves, &contacts).expect_err("an unpaired cell refuses at R3");
    let rendered = format!("{cause:?}");
    assert!(rendered.contains("unpaired_cells count="), "{rendered}");
}
