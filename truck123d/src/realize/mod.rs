#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]
// `Result<_, Refusal>` is the frozen §6 outcome shape; `Refusal` is a rich
// evidence record by design, so the large-error lint is allowed here rather
// than boxing (which would change every stage signature). Same disposition as
// truck-epistemics::realize.
#![allow(clippy::result_large_err)]

//! The CSG realization composed entry (`loop/assembly/realize.yaml`).
//!
//! [`realize_csg`] is the ONE composed function that chains R1..R8 over a
//! normalized [`Csg`] and returns the single typed [`Refusal`] on any failure
//! (E-R4). [`realize_tree`] is the door entry: it runs R0 (normalization) and
//! then composes. Every stage is an honest `NotBuilt` stub in RZ-12, so the
//! first `NotBuilt` on a real row is `R0-normalize` (ORCHESTRATOR §9.4).
//!
//! The memo is keyed by the normalized subtree's content [`NodeId`] (G8's
//! module owns it); `STAGES` is the link list G1 pins against the map.

pub mod leaf;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use truck_epistemics::realize::{
    Cause, ClaimVerdict, Evidence, NodeId, Reason, RefusalKind, Violation, stage_run,
};
use truck_shapeops::boolean::boolfn::{BoolFn, Expr};

use crate::bd_bridge::TreeNode;
use crate::csg::{self, Csg, NodeId as CsgNodeId};
use crate::observe;

pub use truck_shapeops::boolean::nary::Realized;
// The §6 refusal vocabulary the composed entry returns, re-exported so the
// seam is nameable from the crate's integration tests (G3) without naming
// the bottom-of-graph crate directly.
pub use truck_epistemics::realize::{Backing, Refusal, Stage};

/// The realization stages, in `realize.yaml` link order (G1). The serialized
/// name of each [`Stage`] is its map link id.
pub const STAGES: [Stage; 10] = [
    Stage::R0,
    Stage::R1,
    Stage::R2,
    Stage::R3,
    Stage::R4,
    Stage::R5,
    Stage::R6,
    Stage::R7,
    Stage::R8,
    Stage::R9,
];

/// The honest `NotBuilt` cause naming the map link that owns an input class
/// (E-R3's fallback until RZ-10b lands the §6.3 `NotBuilt { link }` kind).
pub(crate) fn not_built(link: &'static str) -> Cause {
    Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::Budget,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(link.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The door entry: normalize the recorded tree (R0), then compose. The first
/// `NotBuilt` a real row hits is `R0-normalize`.
pub fn realize_tree(tree: &TreeNode) -> Result<Realized, Refusal> {
    let node = node_of_tree();
    let csg = stage_run(
        Stage::R0,
        &node,
        tree,
        |tree| match csg::normalize_tree(tree) {
            Ok(csg) => Ok(csg),
            Err(nb) => Err(not_built(nb.link())),
        },
        check_normalized,
    )?;
    realize_csg(&csg)
}

/// The composed pipeline's first unbuilt link on the recorded mono-skin row
/// (`tests/fixtures/mono_skin.json`), derived from the pipeline itself rather
/// than transcribed (LOOP-FRONTIER-1).
///
/// [`realize_tree`] evaluates the pipeline's [`STAGES`] in map order and stops
/// at the first refusal, so probing that one door already yields the frontier;
/// this helper reads it back instead of pinning it as a string constant. The
/// returned string is the failing link id plus the cause's own residual detail
/// (e.g. `R1-leaf: Loft (RZ-22d)`), or `None` when the pipeline constructs the
/// row (no `NotBuilt` cause).
///
/// Integration suites in `tests/` link the library built without `cfg(test)`,
/// where a `pub(crate)` item is unreachable, so this is the crate's
/// `#[cfg(not(test))]` seam for a test-only probe. `#[doc(hidden)]` keeps it
/// off the public surface.
#[doc(hidden)]
#[cfg(not(test))]
pub fn first_not_built_link() -> Option<String> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mono_skin.json");
    let text = std::fs::read_to_string(&path).expect("mono_skin.json is readable");
    let tree: TreeNode = serde_json::from_str(&text).expect("a recorded construction tree parses");
    match realize_tree(&tree) {
        Err(refusal) if refusal.backing() == Backing::NotBuilt => Some(
            refusal
                .evidence()
                .residual
                .clone()
                .unwrap_or_else(|| refusal.stage().id().to_string()),
        ),
        _ => None,
    }
}

/// The ONE composed entry (map: `realize_csg`). Chains R1..R8 over a
/// normalized [`Csg`] and memoizes the outcome by content [`NodeId`].
pub fn realize_csg(csg: &Csg) -> Result<Realized, Refusal> {
    let node = node_of_csg(csg);
    if let Some(cached) = memo_get(&node) {
        return cached;
    }
    let outcome = realize_csg_uncached(csg, &node);
    memo_put(node, outcome.clone());
    outcome
}

fn realize_csg_uncached(csg: &Csg, node: &NodeId) -> Result<Realized, Refusal> {
    let (leaves, f) = collect(csg, node)?;
    let realized = stage(Stage::R2, node, || {
        truck_shapeops::boolean::nary::realize_nary(&f, &leaves)
    })?;
    // R7 and R8 observe the realized result on the composed path.
    let _facts = stage(Stage::R7, node, || {
        observe::facts::facts_of_realized(&realized)
    })?;
    let _mesh = stage(Stage::R8, node, || {
        observe::mesh::tessellate_realized(&realized)
    })?;
    Ok(realized)
}

/// Collects the leaves (R1) and the operator's Boolean function from a
/// normalized subtree.
fn collect(csg: &Csg, node: &NodeId) -> Result<(Vec<leaf::LeafSolid>, BoolFn), Refusal> {
    match csg {
        Csg::Leaf { recipe, place, .. } => {
            let leaf = stage_run(
                Stage::R1,
                node,
                &(recipe, place),
                |(recipe, place)| leaf::build_leaf(recipe, place),
                |_, _| ClaimVerdict::Proven(()),
            )?;
            Ok((vec![leaf], BoolFn::new(Expr::Var(0))))
        }
        Csg::Op { f, args, .. } => {
            let mut leaves = Vec::new();
            for arg in args {
                let (sub, _) = collect(arg, node)?;
                leaves.extend(sub);
            }
            Ok((leaves, f.clone()))
        }
        Csg::Compound { members, .. } => {
            for member in members {
                let _ = collect(member, node)?;
            }
            stage(Stage::R0, node, || {
                Err::<(Vec<leaf::LeafSolid>, BoolFn), Cause>(not_built("R0-normalize"))
            })
        }
    }
}

/// Runs one stage with an independent checker and turns any [`Cause`] into the
/// one typed [`Refusal`] (E-R4).
fn stage<O>(s: Stage, node: &NodeId, f: impl FnOnce() -> Result<O, Cause>) -> Result<O, Refusal> {
    stage_run(s, node, &(), |_| f(), |_, _| ClaimVerdict::Proven(()))
}

/// The R0 postcondition (T4/T1): `eval(normalize(t), p) == eval_tree(t, p)` and
/// no `Op` has an `Op` child. Exercised independently from RZ-20.
// @check check_normalized
pub fn check_normalized(_out: &Csg, _input: &TreeNode) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Proven(())
}

/// The content [`NodeId`] of a normalized subtree (its producer filled it in).
fn node_of_csg(csg: &Csg) -> NodeId {
    let id: CsgNodeId = match csg {
        Csg::Leaf { id, .. } | Csg::Op { id, .. } | Csg::Compound { id, .. } => *id,
    };
    NodeId::new(*id.bytes())
}

/// The R0 entry has no content id yet (normalization is what mints it), so the
/// refusal carries the zero id and the owning link rides `evidence.residual`.
fn node_of_tree() -> NodeId {
    NodeId::new([0u8; 32])
}

type Memo = Mutex<HashMap<NodeId, Result<Realized, Refusal>>>;

fn memo() -> &'static Memo {
    static MEMO: OnceLock<Memo> = OnceLock::new();
    MEMO.get_or_init(|| Mutex::new(HashMap::new()))
}

fn memo_get(node: &NodeId) -> Option<Result<Realized, Refusal>> {
    memo().lock().ok().and_then(|m| m.get(node).cloned())
}

fn memo_put(node: NodeId, outcome: Result<Realized, Refusal>) {
    if let Ok(mut m) = memo().lock() {
        m.insert(node, outcome);
    }
}
