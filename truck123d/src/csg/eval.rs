#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The CSG denotation oracle (spec §4, T4) and the pre-normalization evaluator.
//!
//! T4 — *oracle soundness.* At any point `p` where each leaf's membership is
//! certified, `p ∈ ⟦T⟧ ⇔ f(χ(p)) = 1`. [`eval`] implements the denotation on
//! the normalized [`Csg`] by delegating each leaf to its recipe's analytic
//! membership (after folding out the leaf's placement); [`eval_tree`] is the
//! same evaluation over the *recorded* tree, used by the R0 round-trip checker
//! (`eval(normalize(t), p) == eval_tree(t, p)`).
//!
//! Only the analytic leaf recipes (Box, Cylinder, Cone, Sphere, Torus) have a
//! membership implementation at RZ-20; every other recipe (and a `Filleted`
//! base) refuses `NotBuilt { link: "R0-normalize" }` rather than guessing.

use truck_shapeops::boolean::boolfn::Signature;

use crate::bd_bridge::{PartSpec, SolidSpec, TreeNode};
use crate::facade::ModeValue;

use super::normalize::{NORMALIZE_LINK, placement_of_bool, placement_of_part, recipe_of_part};
use super::{Affine3, Csg, NotBuilt, Placement, Recipe};

fn not_built() -> NotBuilt {
    NotBuilt {
        link: NORMALIZE_LINK,
    }
}

/// The CSG denotation oracle (T4): whether `point` is in the set the normalized
/// tree denotes, computed from the leaves' memberships.
///
/// A group denotes the union of its members (the D1 default, matching
/// `normalize_tree`'s group-operand expansion).
// @theorem T4
pub fn eval(csg: &Csg, point: [f64; 3]) -> Result<bool, NotBuilt> {
    match csg {
        Csg::Leaf { recipe, place, .. } => leaf_membership(recipe, place, point),
        Csg::Op { f, args, .. } => {
            let mut bits = Vec::with_capacity(args.len());
            for arg in args {
                bits.push(eval(arg, point)?);
            }
            Ok(f.eval(&Signature::from_bits(&bits)))
        }
        Csg::Compound { members, .. } => {
            let mut inside = false;
            for member in members {
                if eval(member, point)? {
                    inside = true;
                }
            }
            Ok(inside)
        }
    }
}

/// The pre-normalization evaluator: the same denotation computed directly over
/// the recorded tree. Used as the independent side of the R0 round trip.
pub fn eval_tree(tree: &TreeNode, point: [f64; 3]) -> Result<bool, NotBuilt> {
    match tree {
        TreeNode::Part { part } => eval_part(part, None, point),
        TreeNode::Fillet { fillet } => {
            let base = match &*fillet.base {
                TreeNode::Part { part } => part,
                TreeNode::Group { .. }
                | TreeNode::Boolean { .. }
                | TreeNode::Fillet { .. }
                | TreeNode::BlendRewrite { .. }
                | TreeNode::ShellRewrite { .. }
                | TreeNode::SkipMarker { .. } => return Err(not_built()),
            };
            eval_part(base, Some(fillet), point)
        }
        TreeNode::BlendRewrite { .. } | TreeNode::ShellRewrite { .. } => Err(not_built()),
        TreeNode::Boolean { boolean, placement } => {
            let local = match placement {
                Some(pl) => {
                    let inverse = inverse(placement_of_bool(pl)?.matrix()).ok_or_else(not_built)?;
                    apply(&inverse, point)
                }
                None => point,
            };
            let a = eval_tree(&boolean.a, local)?;
            let b = eval_tree(&boolean.b, local)?;
            Ok(match boolean.mode {
                ModeValue::Add => a || b,
                ModeValue::Intersect => a && b,
                ModeValue::Subtract => a && !b,
            })
        }
        TreeNode::Group { group, .. } => {
            let mut inside = false;
            for child in group {
                if eval_tree(child, point)? {
                    inside = true;
                }
            }
            Ok(inside)
        }
        TreeNode::SkipMarker { .. } => Err(not_built()),
    }
}

/// One placed part's membership, delegating to its recipe.
fn eval_part(
    part: &PartSpec,
    fillet: Option<&crate::bd_bridge::FilletNode>,
    point: [f64; 3],
) -> Result<bool, NotBuilt> {
    let recipe = recipe_of_part(part, fillet);
    let place = placement_of_part(part)?;
    leaf_membership(&recipe, &place, point)
}

/// A leaf's membership: map the point into the leaf's local frame, then test
/// the recipe.
fn leaf_membership(recipe: &Recipe, place: &Placement, point: [f64; 3]) -> Result<bool, NotBuilt> {
    let inverse = inverse(place.matrix()).ok_or_else(not_built)?;
    let local = apply(&inverse, point);
    match recipe {
        Recipe::Solid(spec) => solid_membership(spec, local),
        Recipe::Filleted { .. } | Recipe::BlendRewrite { .. } | Recipe::ShellRewrite { .. } => {
            Err(not_built())
        }
    }
}

/// The analytic membership of a solid recipe at a local point. The regularized
/// leaf is closed, so the boundary belongs to the solid (`<=`).
fn solid_membership(spec: &SolidSpec, p: [f64; 3]) -> Result<bool, NotBuilt> {
    let [x, y, z] = p;
    match spec {
        SolidSpec::Box {
            length,
            width,
            height,
        } => Ok(x.abs() <= length / 2.0 && y.abs() <= width / 2.0 && z.abs() <= height / 2.0),
        SolidSpec::Sphere { radius } => Ok(x * x + y * y + z * z <= radius * radius),
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => {
            let radial = match axis.as_str() {
                "z" => x * x + y * y,
                "x" => y * y + z * z,
                "y" => x * x + z * z,
                _ => return Err(not_built()),
            };
            let axial = match axis.as_str() {
                "z" => z,
                "x" => x,
                "y" => y,
                _ => return Err(not_built()),
            };
            Ok(radial <= radius * radius && axial.abs() <= height / 2.0)
        }
        SolidSpec::Cone {
            bottom_radius,
            top_radius,
            height,
        } => {
            if *height <= 0.0 {
                return Err(not_built());
            }
            if z.abs() > height / 2.0 {
                return Ok(false);
            }
            let t = (z + height / 2.0) / height;
            let radius = bottom_radius + (top_radius - bottom_radius) * t;
            Ok(x * x + y * y <= radius * radius)
        }
        SolidSpec::Torus { major, minor } => {
            let radial = (x * x + y * y).sqrt() - major;
            Ok(radial * radial + z * z <= minor * minor)
        }
        SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Loft { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. } => Err(not_built()),
    }
}

/// The inverse of a bijective affine map, or `None` when its linear part is
/// singular or non-finite.
fn inverse(m: &Affine3) -> Option<Affine3> {
    let r = m.rows();
    let (a, b, c) = (r[0][0], r[0][1], r[0][2]);
    let (d, e, f) = (r[1][0], r[1][1], r[1][2]);
    let (g, h, i) = (r[2][0], r[2][1], r[2][2]);
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if !det.is_finite() || det == 0.0 {
        return None;
    }
    let inv = 1.0 / det;
    let l = [
        [
            (e * i - f * h) * inv,
            (c * h - b * i) * inv,
            (b * f - c * e) * inv,
        ],
        [
            (f * g - d * i) * inv,
            (a * i - c * g) * inv,
            (c * d - a * f) * inv,
        ],
        [
            (d * h - e * g) * inv,
            (b * g - a * h) * inv,
            (a * e - b * d) * inv,
        ],
    ];
    let t = [r[0][3], r[1][3], r[2][3]];
    let it = [
        -(l[0][0] * t[0] + l[0][1] * t[1] + l[0][2] * t[2]),
        -(l[1][0] * t[0] + l[1][1] * t[1] + l[1][2] * t[2]),
        -(l[2][0] * t[0] + l[2][1] * t[1] + l[2][2] * t[2]),
    ];
    Some(Affine3::from_rows([
        [l[0][0], l[0][1], l[0][2], it[0]],
        [l[1][0], l[1][1], l[1][2], it[1]],
        [l[2][0], l[2][1], l[2][2], it[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]))
}

/// Applies an affine map to a point.
fn apply(m: &Affine3, p: [f64; 3]) -> [f64; 3] {
    let r = m.rows();
    [
        r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2] + r[0][3],
        r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2] + r[1][3],
        r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2] + r[2][3],
    ]
}

#[cfg(test)]
mod tests {
    use super::{eval, eval_tree};
    use crate::bd_bridge::{BooleanNode, PartSpec, SolidSpec, TreeNode};
    use crate::csg::{NodeId, NotBuilt, normalize_tree};

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }

    use crate::facade::ModeValue;

    fn part(solid: SolidSpec, x: f64) -> TreeNode {
        TreeNode::Part {
            part: PartSpec {
                scale: None,
                solid,
                x,
                y: 0.0,
                z: 0.0,
                rz: 0.0,
                rotation: None,
                mirror: None,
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
                label: None,
                color: None,
            },
            placement: None,
        }
    }

    #[test]
    fn eval_reads_the_unit_sphere_center_as_inside() {
        let tree = part(SolidSpec::Sphere { radius: 1.0 }, 0.0);
        let csg = normalize_tree(&tree).must("normalizes");
        assert_eq!(eval(&csg, [0.0, 0.0, 0.0]), Ok(true));
        assert_eq!(eval(&csg, [0.0, 0.0, 2.0]), Ok(false));
    }

    #[test]
    fn difference_membership_follows_the_boolean_function() {
        let tree = boolean(
            ModeValue::Subtract,
            part(SolidSpec::Sphere { radius: 2.0 }, 0.0),
            part(SolidSpec::Sphere { radius: 1.0 }, 0.0),
        );
        let csg = normalize_tree(&tree).must("normalizes");
        assert_eq!(eval(&csg, [0.0, 0.0, 0.0]), Ok(false), "inside the tool");
        assert_eq!(eval(&csg, [0.0, 0.0, 1.5]), Ok(true), "shell of the base");
    }

    #[test]
    fn eval_and_eval_tree_agree_on_the_recorded_tree() {
        let tree = boolean(
            ModeValue::Intersect,
            part(SolidSpec::Sphere { radius: 1.5 }, 0.5),
            part(SolidSpec::Sphere { radius: 1.5 }, -0.5),
        );
        let csg = normalize_tree(&tree).must("normalizes");
        for point in [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, 1.0]] {
            assert_eq!(eval(&csg, point), eval_tree(&tree, point), "{point:?}");
        }
    }

    #[test]
    fn unsupported_leaf_membership_refuses_typed() {
        let tree = part(
            SolidSpec::Loft {
                sections: Vec::new(),
                closed: false,
                reconcile: true,
            },
            0.0,
        );
        let csg = normalize_tree(&tree).must("a Loft part normalizes");
        assert_eq!(
            eval(&csg, [0.0, 0.0, 0.0]).err(),
            Some(NotBuilt {
                link: "R0-normalize"
            })
        );
        assert_eq!(
            eval_tree(&tree, [0.0, 0.0, 0.0]),
            eval(&csg, [0.0, 0.0, 0.0])
        );
    }

    #[test]
    fn the_oracle_reports_the_node_it_reads() {
        let tree = part(
            SolidSpec::Box {
                length: 2.0,
                width: 2.0,
                height: 2.0,
            },
            0.0,
        );
        let csg = normalize_tree(&tree).must("normalizes");
        match &csg {
            crate::csg::Csg::Leaf { id, .. } => assert_ne!(*id, NodeId::from_digest([0u8; 32])),
            crate::csg::Csg::Op { .. } | crate::csg::Csg::Compound { .. } => {
                panic!("expected a leaf")
            }
        }
    }
}
