#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The CSG intermediate representation (spec §3): the normalized tree, its
//! leaf recipes and their folded placements.
//!
//! These are the seam types of `loop/assembly/realize.yaml`. The struct types
//! ([`NodeId`], [`Placement`]) carry private fields and producer-only
//! constructors (G3), so a value proves its producing stage ran. The enums
//! ([`Csg`], [`Recipe`]) are drawn as public enums by §3; only
//! `normalize_tree` (R0) constructs them.

use serde::{Deserialize, Serialize};

use truck_shapeops::boolean::boolfn::BoolFn;

use crate::bd_bridge::{BlendHandleRow, SolidSpec, TreeNode};

pub use super::id::NodeId;

/// A 4x4 affine map, row-major: the concrete carrier of a [`Placement`]'s
/// recorded map `m` (spec §3, T1).
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Affine3 {
    rows: [[f64; 4]; 4],
}

impl Affine3 {
    /// The producer-visible constructor from raw rows.
    #[allow(dead_code)] // producer-only: first used by normalize (RZ-20)
    pub(in crate::csg) const fn from_rows(rows: [[f64; 4]; 4]) -> Self {
        Self { rows }
    }

    /// The row-major matrix.
    pub const fn rows(&self) -> &[[f64; 4]; 4] {
        &self.rows
    }

    /// The determinant of the 3x3 linear part. Its sign is the orientation
    /// parity [`Placement::det_sign`] records (T1): a bijective affine map
    /// reverses face orientation exactly when this is negative.
    pub fn linear_det(&self) -> f64 {
        let r = &self.rows;
        let (a, b, c) = (r[0][0], r[0][1], r[0][2]);
        let (d, e, f) = (r[1][0], r[1][1], r[1][2]);
        let (g, h, i) = (r[2][0], r[2][1], r[2][2]);
        a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    }
}

/// A leaf's placement, folded down to the leaf by normalization (N2, T1):
/// the affine map `m` and the sign of its linear part, `det_sign ∈ {+1,-1}`.
///
/// A negative determinant reverses face orientation; `build_leaf` (R1) flips
/// accordingly. Fields are private and the only constructor is producer-visible
/// (G3), so `det_sign` can never disagree with `m`.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Placement {
    m: Affine3,
    det_sign: i8,
}

impl Placement {
    /// The producer-only constructor (N2). `det_sign` is derived from `m`, so
    /// the recorded parity is always the map's true parity.
    #[allow(dead_code)] // producer-only: first used by normalize (RZ-20)
    pub(in crate::csg) fn new(m: Affine3) -> Self {
        let det_sign = if m.linear_det() < 0.0 { -1 } else { 1 };
        Self { m, det_sign }
    }

    /// The orientation parity: `+1` preserves orientation, `-1` reverses it.
    pub const fn det_sign(&self) -> i8 {
        self.det_sign
    }

    /// The affine map.
    pub const fn matrix(&self) -> &Affine3 {
        &self.m
    }
}

/// An authored edge reference on a leaf (raw indices; the CSG IR names no
/// geometry).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct AuthoredEdgeRef {
    /// The authored face id the edge lies on.
    pub face: u32,
    /// The authored edge id.
    pub edge: u32,
}

/// Kind of Step 3 analytic boundary rewrite.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ShellRewriteMode {
    /// Local analytic shelling (M5 Track D-A), falling back to global M7 arrangement on non-local collisions for closed shells.
    Auto,
    /// Local analytic shelling only (M5 Track D-A), using sharp miter joins.
    Local,
    /// Local analytic shelling only (M5 Track D-A), using rolling-ball round joins (`Kind::ARC`).
    LocalArc,
    /// Local analytic shelling (M5 Track D-A) with rolling-ball round joins (`Kind::ARC`), falling back to global M7 arrangement on non-local collisions for closed shells.
    AutoArc,
    /// Global candidate-boundary arrangement with sharp miter joins (M7 Track D-B).
    GlobalMiter,
    /// Global candidate-boundary arrangement with rounded Euclidean reflex canals (M7 Track D-B).
    GlobalRound,
    /// C5 declarative morphological opening `Open_r(M) = (M ⊖ B_r) ⊕ B_r`.
    MorphOpen,
    /// C5 declarative morphological closing `Close_r(M) = (M ⊕ B_r) ⊖ B_r`.
    MorphClose,
    /// W5-3B closed-solid grow/shrink offset with sharp miter joins (`Kind::INTERSECTION`).
    SolidIntersection,
    /// W5-3B closed-solid grow/shrink offset with rolling-ball round joins (`Kind::ARC`).
    SolidArc,
}

/// Maximum explicit reference face ids carried inline on [`BlendRewriteKind`].
pub const MAX_BLEND_REF_FACES: usize = 32;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum BlendRewriteKind {
    /// Constant-radius rolling-ball fillet.
    Fillet {
        /// Fillet radius.
        radius: f64,
    },
    /// Equal-setback linear chamfer.
    Chamfer {
        /// Setback distance.
        distance: f64,
    },
    /// Asymmetric two-distance linear chamfer.
    ChamferTwoDistance {
        /// Setback distance along the reference face.
        distance1: f64,
        /// Setback distance along the opposite face.
        distance2: f64,
        /// Sorted logical reference face ids (`[..ref_len]`).
        reference_faces: [u64; MAX_BLEND_REF_FACES],
        /// Number of active entries in `reference_faces`.
        ref_len: u8,
    },
    /// Asymmetric distance-angle linear chamfer.
    ChamferDistanceAngle {
        /// Setback distance along the reference face.
        distance: f64,
        /// Bevel angle in degrees.
        angle_deg: f64,
        /// Sorted logical reference face ids (`[..ref_len]`).
        reference_faces: [u64; MAX_BLEND_REF_FACES],
        /// Number of active entries in `reference_faces`.
        ref_len: u8,
    },
    /// W9.3 variable-radius rolling-ball fillet (`r0` -> `r1`).
    VariableFillet {
        /// Radius at `s = 0`.
        r0: f64,
        /// Radius at `s = 1`.
        r1: f64,
        /// `false` for linear variation, `true` for symmetric corner-eased variation.
        symmetric_ease: bool,
    },
    /// W9.3 quarter-ellipse cross-section fillet `(r_a, r_b)`.
    EllipticFillet {
        /// Setback along left support.
        r_a: f64,
        /// Setback along right support.
        r_b: f64,
    },
    /// W9.3 curvature-continuous G2 quartic fillet.
    G2Fillet {
        /// Nominal radius scale.
        radius: f64,
    },
    /// W9.3 linearly varying chamfer setback (`d0` -> `d1`).
    VariableChamfer {
        /// Setback at `s = 0`.
        d0: f64,
        /// Setback at `s = 1`.
        d1: f64,
    },
}

/// A leaf recipe (spec §3): a primitive [`SolidSpec`] recipe, a legacy fillet
/// of a recursive base recipe (N3), or a Step 3 analytic boundary rewrite over
/// any base subtree.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Recipe {
    /// A primitive recipe, verbatim from the recorded tree's `SolidSpec`.
    Solid(SolidSpec),
    /// A fillet of a base recipe: round the authored `edges` of `base` by
    /// radius `r` (N3). A fillet whose base is not a leaf refuses
    /// `NotBuilt { link: "R0-normalize" }`.
    Filleted {
        /// The base recipe the fillet is applied to.
        base: Box<Recipe>,
        /// The authored edges rounded.
        edges: Vec<AuthoredEdgeRef>,
        /// The blend radius.
        r: f64,
    },
    /// Step 3 analytic boundary rewrite over an arbitrary realized base tree.
    BlendRewrite {
        /// Base construction tree (primitive, boolean, loft, revolve, or rewrite).
        base: Box<TreeNode>,
        /// Blend kind and size.
        kind: BlendRewriteKind,
        /// Manifest-backed replayable edge handles.
        handles: Vec<BlendHandleRow>,
    },
    /// M5/M7 analytic shelling rewrite over an arbitrary realized base tree.
    ShellRewrite {
        /// Base construction tree.
        base: Box<TreeNode>,
        /// Signed offset thickness (`< 0` inward hollowing, `> 0` outward wall).
        thickness: f64,
        /// Optional planar opening face IDs (`FaceId`).
        opening_faces: Vec<u64>,
        /// Shelling mode selector.
        mode: ShellRewriteMode,
    },
}

/// The normalized constructive tree (spec §3): the single representation the
/// realization pipeline consumes. Produced only by `normalize_tree` (R0).
///
/// After N1–N5 no consumer inspects nesting depth: an `Op` over only
/// `Op`/`Leaf` descendants is flattened into ONE `Op` whose [`BoolFn`]
/// variables index the leaves in recorded leaf order.
#[derive(Clone, PartialEq, Debug)]
pub enum Csg {
    /// A placed leaf: its content-addressed id, its recipe, its folded
    /// placement.
    Leaf {
        /// The content-addressed node id.
        id: NodeId,
        /// The leaf recipe.
        recipe: Recipe,
        /// The leaf's folded placement.
        place: Placement,
    },
    /// An n-ary Boolean operator. `f`'s variables index the leaves reachable
    /// through `args` in recorded leaf order.
    Op {
        /// The content-addressed node id.
        id: NodeId,
        /// The Boolean function over the leaf variables.
        f: BoolFn,
        /// The operand subtrees.
        args: Vec<Csg>,
    },
    /// A group/compound (N4): members under an authored label and color; no
    /// set operation is implied by grouping (owner decision O1).
    Compound {
        /// The content-addressed node id.
        id: NodeId,
        /// The authored label, when the group recorded one.
        label: Option<String>,
        /// The authored color, when the group recorded one.
        color: Option<String>,
        /// The member subtrees, in script order.
        members: Vec<Csg>,
    },
}

#[cfg(test)]
mod tests {
    use super::{Affine3, AuthoredEdgeRef, Csg, NodeId, Placement, Recipe};
    use crate::bd_bridge::SolidSpec;

    fn identity() -> Affine3 {
        Affine3::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    #[test]
    fn placement_records_the_orientation_parity_of_its_map() {
        let keep = Placement::new(identity());
        assert_eq!(keep.det_sign(), 1);

        let mut mirror = *identity().rows();
        mirror[0][0] = -1.0;
        let flip = Placement::new(Affine3::from_rows(mirror));
        assert_eq!(flip.det_sign(), -1);
        assert_eq!(flip.matrix().rows()[0][0], -1.0);
    }

    #[test]
    fn recipe_and_csg_build_from_the_recorded_vocabulary_and_serde_round_trip() {
        let recipe = Recipe::Filleted {
            base: Box::new(Recipe::Solid(SolidSpec::Sphere { radius: 2.5 })),
            edges: vec![AuthoredEdgeRef { face: 0, edge: 3 }],
            r: 0.25,
        };
        let text = serde_json::to_string(&recipe).expect("a recipe serializes");
        let again: Recipe = serde_json::from_str(&text).expect("a recipe re-parses");
        assert_eq!(again, recipe);

        let csg = Csg::Leaf {
            id: NodeId::from_digest([1u8; 32]),
            recipe,
            place: Placement::new(identity()),
        };
        assert!(matches!(csg, Csg::Leaf { .. }));
    }
}
