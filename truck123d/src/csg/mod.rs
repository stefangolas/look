#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The CSG intermediate representation (spec §3) and the R0/T4 entry points of
//! the CSG realization pipeline (`loop/assembly/realize.yaml`).
//!
//! RZ-11 froze the seam types and the two entry signatures; RZ-20 lands their
//! bodies. Unsupported input classes refuse [`NotBuilt`] (ORCHESTRATOR §9.4 —
//! no `todo!()`, no panic). The two entry points are:
//!
//! - [`normalize_tree`] (R0): `&TreeNode -> Result<Csg, _>`, implemented in
//!   `csg/normalize.rs` (N1–N5, T1);
//! - [`eval`] (T4): `&Csg` point membership, implemented in `csg/eval.rs`,
//!   with [`eval_tree`] the pre-normalization evaluator for the round trip.
//!
//! The seam types are ([`Csg`], [`Recipe`], [`Placement`], [`NodeId`]); the
//! Boolean function and signature live in `truck_shapeops::boolean::boolfn`.

pub mod eval;
pub mod id;
pub mod ir;
pub mod normalize;

pub use eval::{eval, eval_tree};
pub use id::NodeId;
pub use ir::{
    Affine3, AuthoredEdgeRef, BlendRewriteKind, Csg, Placement, Recipe, ShellRewriteMode,
};
pub use normalize::{GROUP_DENOTATION, GroupDenotation, normalize_tree};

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

#[cfg(test)]
mod tests {
    use super::{Csg, NotBuilt, eval, normalize_tree};
    use crate::bd_bridge::{PartSpec, SolidSpec, TreeNode};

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

    fn part(solid: SolidSpec) -> TreeNode {
        TreeNode::Part {
            part: PartSpec {
                scale: None,
                solid,
                x: 0.0,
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

    #[test]
    fn stage_stubs_name_their_link_and_never_panic() {
        let skip = TreeNode::SkipMarker {
            skip_marker: "noop".to_string(),
        };
        assert_eq!(
            normalize_tree(&skip).err(),
            Some(NotBuilt {
                link: "R0-normalize"
            })
        );

        // A supported leaf now evaluates; an unbuilt recipe refuses typed.
        let sphere =
            normalize_tree(&part(SolidSpec::Sphere { radius: 1.0 })).must("a sphere normalizes");
        assert!(matches!(sphere, Csg::Leaf { .. }));
        assert_eq!(eval(&sphere, [0.0, 0.0, 0.0]), Ok(true));

        let loft = normalize_tree(&part(SolidSpec::Loft {
            sections: Vec::new(),
            closed: false,
            reconcile: true,
        }))
        .must("a loft part normalizes structurally");
        assert_eq!(
            eval(&loft, [0.0, 0.0, 0.0]).err(),
            Some(NotBuilt {
                link: "R0-normalize"
            })
        );
        assert_eq!(NotBuilt { link: "R5-select" }.link(), "R5-select");
    }
}
