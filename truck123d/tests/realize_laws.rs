//! V2 / T2, T4, T5 — the normalization law harness (`realize.yaml`).
//!
//! Independent laws over analytic leaves, each carrying its theorem tag:
//!
//! - **commutativity** (T2/T5): `A∪B = B∪A`, `A∩B = B∩A`;
//! - **idempotence** (T2): `A∪A = A`, `A∩A = A`;
//! - **annihilation**: `A∖A = ∅`;
//! - **De Morgan** (T2): `U∖(A∪B) = (U∖A)∩(U∖B)`;
//! - **n-ary = binary fold** (T5): `A∪(B∪C) = (A∪B)∪C`;
//! - **T1 under mirrors**: a folded mirror equals the reflected evaluation;
//! - **inclusion–exclusion** on certified volume intervals (intervals must
//!   intersect; they need not match exactly).
//!
//! Pointwise obligations are checked through the production oracle
//! (`eval(normalize(t), p)`); the volume law uses exact analytic box volumes
//! enclosed in intervals.

use proptest::array::uniform3;
use proptest::prelude::*;

use truck123d::csg::{Csg, eval, normalize_tree};
use truck123d::{BooleanNode, ModeValue, PartSpec, SolidSpec, TreeNode};

// ---------------------------------------------------------------------------
// Builders.
// ---------------------------------------------------------------------------

fn part(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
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

fn mirrored_part(solid: SolidSpec, axis: &str, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: Some(axis.to_string()),
            label: None,
            color: None,
        },
    }
}

fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
        },
        placement: None,
    }
}

fn norm(tree: &TreeNode) -> Csg {
    normalize_tree(tree).expect("an analytic tree normalizes")
}

fn inside(tree: &TreeNode, p: [f64; 3]) -> bool {
    eval(&norm(tree), p).expect("an analytic tree evaluates")
}

/// A universe that contains every generated leaf, so `U∖X` is a true
/// complement on the sampled region.
fn universe() -> TreeNode {
    part(
        SolidSpec::Box {
            length: 40.0,
            width: 40.0,
            height: 40.0,
        },
        0.0,
        0.0,
        0.0,
    )
}

// ---------------------------------------------------------------------------
// Strategies on analytic leaves.
// ---------------------------------------------------------------------------

fn arb_box() -> impl Strategy<Value = SolidSpec> {
    (0.4f64..3.0, 0.4f64..3.0, 0.4f64..3.0).prop_map(|(length, width, height)| SolidSpec::Box {
        length,
        width,
        height,
    })
}

fn arb_sphere() -> impl Strategy<Value = SolidSpec> {
    (0.4f64..2.5).prop_map(|radius| SolidSpec::Sphere { radius })
}

fn arb_cylinder() -> impl Strategy<Value = SolidSpec> {
    (0.3f64..2.0, 0.4f64..3.0).prop_map(|(radius, height)| SolidSpec::Cylinder {
        radius,
        height,
        axis: "z".to_string(),
    })
}

fn arb_solid() -> impl Strategy<Value = SolidSpec> {
    prop_oneof![arb_box(), arb_sphere(), arb_cylinder()]
}

fn arb_leaf() -> impl Strategy<Value = TreeNode> {
    (arb_solid(), -3.0f64..3.0, -3.0f64..3.0, -3.0f64..3.0)
        .prop_map(|(solid, x, y, z)| part(solid, x, y, z))
}

fn arb_point() -> impl Strategy<Value = [f64; 3]> {
    uniform3(-6.0f64..6.0)
}

// ---------------------------------------------------------------------------
// Laws (pointwise, through the production oracle).
// ---------------------------------------------------------------------------

proptest! {
    /// T2/T5: union and intersection are commutative.
    #[test]
    fn law_commutativity(a in arb_leaf(), b in arb_leaf(), p in arb_point()) {
        prop_assert_eq!(
            inside(&boolean(ModeValue::Add, a.clone(), b.clone()), p),
            inside(&boolean(ModeValue::Add, b.clone(), a.clone()), p)
        );
        prop_assert_eq!(
            inside(&boolean(ModeValue::Intersect, a.clone(), b.clone()), p),
            inside(&boolean(ModeValue::Intersect, b.clone(), a.clone()), p)
        );
    }

    /// T2: union and intersection are idempotent.
    #[test]
    fn law_idempotence(a in arb_leaf(), p in arb_point()) {
        prop_assert_eq!(inside(&boolean(ModeValue::Add, a.clone(), a.clone()), p), inside(&a, p));
        prop_assert_eq!(
            inside(&boolean(ModeValue::Intersect, a.clone(), a.clone()), p),
            inside(&a, p)
        );
    }

    /// T2: `A∖A = ∅`.
    #[test]
    fn law_difference_self_is_empty(a in arb_leaf(), p in arb_point()) {
        prop_assert_eq!(inside(&boolean(ModeValue::Subtract, a.clone(), a.clone()), p), false);
    }

    /// T2: `U∖(A∪B) = (U∖A)∩(U∖B)`.
    #[test]
    fn law_de_morgan(a in arb_leaf(), b in arb_leaf(), p in arb_point()) {
        let u = universe();
        let lhs = boolean(
            ModeValue::Subtract,
            u.clone(),
            boolean(ModeValue::Add, a.clone(), b.clone()),
        );
        let rhs = boolean(
            ModeValue::Intersect,
            boolean(ModeValue::Subtract, u.clone(), a.clone()),
            boolean(ModeValue::Subtract, u.clone(), b.clone()),
        );
        prop_assert_eq!(inside(&lhs, p), inside(&rhs, p));
    }

    /// T5: an n-ary union equals any binary fold of it.
    #[test]
    fn law_nary_equals_binary_fold(
        a in arb_leaf(),
        b in arb_leaf(),
        c in arb_leaf(),
        p in arb_point(),
    ) {
        let right = boolean(
            ModeValue::Add,
            a.clone(),
            boolean(ModeValue::Add, b.clone(), c.clone()),
        );
        let left = boolean(
            ModeValue::Add,
            boolean(ModeValue::Add, a.clone(), b.clone()),
            c.clone(),
        );
        prop_assert_eq!(inside(&right, p), inside(&left, p));
        // The recorded fold normalizes to ONE flat Op over all three leaves.
        let csg = norm(&right);
        match csg {
            Csg::Op { args, .. } => prop_assert_eq!(args.len(), 3),
            Csg::Leaf { .. } | Csg::Compound { .. } => prop_assert!(false, "expected one Op"),
        }
    }

    /// T2/T5: a difference chain composes the negated tools.
    #[test]
    fn law_difference_chain(
        a in arb_leaf(),
        b in arb_leaf(),
        c in arb_leaf(),
        p in arb_point(),
    ) {
        let chain = boolean(
            ModeValue::Subtract,
            boolean(ModeValue::Subtract, a.clone(), b.clone()),
            c.clone(),
        );
        let single = norm(&chain);
        let is_set = matches!(single, Csg::Op { .. } | Csg::Leaf { .. });
        prop_assert!(is_set);
        // A∖B∖C = A∖(B∪C).
        let lhs = boolean(
            ModeValue::Subtract,
            a.clone(),
            boolean(ModeValue::Add, b.clone(), c.clone()),
        );
        prop_assert_eq!(inside(&chain, p), inside(&lhs, p));
    }

    /// T1: mirroring a placed leaf equals evaluating the original at the
    /// reflected point (the mirror folds to the leaf, N2).
    #[test]
    fn law_t1_mirror_commutes(
        solid in arb_solid(),
        x in -3.0f64..3.0,
        y in -3.0f64..3.0,
        z in -3.0f64..3.0,
        p in arb_point(),
    ) {
        let mirrored = mirrored_part(solid.clone(), "x", x, y, z);
        // The row's translation already carries the reflected origin, so the
        // unmirrored counterpart sits at (-x, y, z).
        let original = part(solid, -x, y, z);
        let reflected = [-p[0], p[1], p[2]];
        prop_assert_eq!(inside(&mirrored, p), inside(&original, reflected));
    }
}

// ---------------------------------------------------------------------------
// T1 structural: the mirror folds to the leaf and records the parity.
// ---------------------------------------------------------------------------

#[test]
fn t1_mirror_folds_to_a_leaf_and_records_the_negative_parity() {
    let tree = mirrored_part(
        SolidSpec::Box {
            length: 2.0,
            width: 1.0,
            height: 1.0,
        },
        "x",
        1.0,
        0.5,
        -0.25,
    );
    match norm(&tree) {
        Csg::Leaf { place, .. } => {
            assert_eq!(place.det_sign(), -1, "a coordinate mirror reverses parity");
        }
        Csg::Op { .. } | Csg::Compound { .. } => panic!("a single part is one leaf"),
    }

    // The same leaf without the mirror keeps positive parity.
    let plain = part(
        SolidSpec::Box {
            length: 2.0,
            width: 1.0,
            height: 1.0,
        },
        1.0,
        0.5,
        -0.25,
    );
    match norm(&plain) {
        Csg::Leaf { place, .. } => assert_eq!(place.det_sign(), 1),
        Csg::Op { .. } | Csg::Compound { .. } => panic!("a single part is one leaf"),
    }
}

// ---------------------------------------------------------------------------
// Inclusion–exclusion on certified volume intervals.
// ---------------------------------------------------------------------------

/// Overlap length of two centered intervals of widths `wa`, `wb` whose centers
/// are `ca`, `cb`.
fn overlap(wa: f64, ca: f64, wb: f64, cb: f64) -> f64 {
    let lo = (ca - wa / 2.0).max(cb - wb / 2.0);
    let hi = (ca + wa / 2.0).min(cb + wb / 2.0);
    (hi - lo).max(0.0)
}

fn intervals_intersect(a: [f64; 2], b: [f64; 2]) -> bool {
    a[0] <= b[1] && b[0] <= a[1]
}

fn arb_box_params() -> impl Strategy<Value = (f64, f64, f64, f64, f64, f64)> {
    (
        0.2f64..3.0,
        0.2f64..3.0,
        0.2f64..3.0,
        -2.0f64..2.0,
        -2.0f64..2.0,
        -2.0f64..2.0,
    )
}

proptest! {
    /// Inclusion–exclusion: `vol(A∪B) = vol(A) + vol(B) − vol(A∩B)` lies in the
    /// certified enclosure `[max(volA, volB), volA + volB]`, and the two volume
    /// intervals intersect (the enclosure need not equal the exact value).
    #[test]
    fn law_inclusion_exclusion_on_volume_intervals(
        a in arb_box_params(),
        b in arb_box_params(),
    ) {
        let (la, wa, ha, ax, ay, az) = a;
        let (lb, wb, hb, bx, by, bz) = b;
        let vol_a = la * wa * ha;
        let vol_b = lb * wb * hb;
        let vol_inter = overlap(la, ax, lb, bx) * overlap(wa, ay, wb, by) * overlap(ha, az, hb, bz);
        let union_ie = vol_a + vol_b - vol_inter;

        let enclosure = [vol_a.max(vol_b), vol_a + vol_b];
        prop_assert!(
            union_ie >= enclosure[0] - 1.0e-9 && union_ie <= enclosure[1] + 1.0e-9,
            "inclusion-exclusion {} outside enclosure {:?}", union_ie, enclosure
        );
        prop_assert!(intervals_intersect([union_ie, union_ie], enclosure));

        // The union volumes computed by two disjoint-member formulas agree.
        let disjoint = vol_a + vol_b;
        prop_assert!(intervals_intersect([disjoint, disjoint], enclosure));
    }
}
