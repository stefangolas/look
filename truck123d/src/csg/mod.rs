#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The CSG intermediate representation (spec §3) and the R0/T4 entry points of
//! the CSG realization pipeline (`loop/assembly/realize.yaml`).
//!
//! RZ-11 freezes the seam types and the two entry signatures; every stage body
//! is an honest [`NotBuilt`] stub (ORCHESTRATOR §9.4 — no `todo!()`, no panic).
//! Wave 2 lanes write only against these signatures:
//!
//! - [`normalize_tree`] (R0): `&TreeNode -> Result<Csg, _>`, implemented by
//!   RZ-20 in `csg/normalize.rs`;
//! - [`eval`] (T4): `&Csg` point membership, implemented by RZ-20 in
//!   `csg/eval.rs`.
//!
//! The seam types are ([`Csg`], [`Recipe`], [`Placement`], [`NodeId`]); the
//! Boolean function and signature live in `truck_shapeops::boolean::boolfn`.

pub mod id;
pub mod ir;

pub use id::NodeId;
pub use ir::{Affine3, AuthoredEdgeRef, Csg, Placement, Recipe};

use crate::bd_bridge::TreeNode;

/// An unbuilt stage's honest refusal (ORCHESTRATOR §9.4): names the
/// realization-map link whose implementation owns this input class. It says
/// nothing about the object.
///
/// RZ-10's typed `Refusal` expresses `NotBuilt` through its `Backing` and the
/// §6.3 `NotBuilt { link }` kind; that kind lands with RZ-10b, so RZ-11 carries
/// this local carrier and RZ-12's composed entry maps it to the typed refusal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotBuilt {
    /// The `realize.yaml` link id that owns this input class.
    pub link: &'static str,
}

impl NotBuilt {
    /// The owning map link id.
    pub const fn link(&self) -> &'static str {
        self.link
    }
}

/// Normalize a recorded tree into the CSG IR (R0; spec §3 rules N1–N5, T1).
///
/// Not built yet: returns `NotBuilt { link: "R0-normalize" }`. The
/// implementation lands in RZ-20.
// @theorem N1-N5,T1
pub fn normalize_tree(_tree: &TreeNode) -> Result<Csg, NotBuilt> {
    Err(NotBuilt {
        link: "R0-normalize",
    })
}

/// The CSG denotation oracle (spec §4, T4): whether a point is in the set the
/// tree denotes, computed from the leaves' certified memberships.
///
/// Not built yet: returns `NotBuilt { link: "R0-normalize" }`. The
/// implementation lands in RZ-20.
pub fn eval(_csg: &Csg, _point: [f64; 3]) -> Result<bool, NotBuilt> {
    Err(NotBuilt {
        link: "R0-normalize",
    })
}

#[cfg(test)]
mod tests {
    use super::{Affine3, Csg, NodeId, NotBuilt, Placement, Recipe, eval, normalize_tree};
    use crate::bd_bridge::{SolidSpec, TreeNode};

    fn leaf() -> Csg {
        Csg::Leaf {
            id: NodeId::from_digest([0u8; 32]),
            recipe: Recipe::Solid(SolidSpec::Sphere { radius: 1.0 }),
            place: Placement::new(Affine3::from_rows([
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ])),
        }
    }

    #[test]
    fn stage_stubs_name_their_link_and_never_panic() {
        let tree = TreeNode::SkipMarker {
            skip_marker: "noop".to_string(),
        };
        assert_eq!(
            normalize_tree(&tree).err(),
            Some(NotBuilt {
                link: "R0-normalize"
            })
        );
        assert_eq!(
            eval(&leaf(), [0.0, 0.0, 0.0]).err(),
            Some(NotBuilt {
                link: "R0-normalize"
            })
        );
        assert_eq!(NotBuilt { link: "R5-select" }.link(), "R5-select");
    }
}
