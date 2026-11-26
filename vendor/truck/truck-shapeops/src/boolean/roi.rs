//! Region of interest of one n-ary realization.
//!
//! The result of `f` lies inside every leaf `f` implies
//! ([`BoolFn::implied_vars`]), so inside the box those leaves' certified face
//! boxes share. A face whose certified box (`face_bbox`: corner hull and
//! control-net enclosure) misses that box bounds no part of the result: it
//! is *pruned*. On axis-aligned boxes, missing the shared box means missing
//! one implied leaf's own box, so every point of a pruned face is outside
//! that leaf and the fragment's bit for it is false - truthfully, not by
//! convention - and `f` is false on it.
//!
//! What the stages do with the mask (all within one realization, on the
//! thread that runs it):
//! - R2 traces every pair with at least one kept face (a kept face's
//!   fragments are exactly those of a full run) and skips pairs of two
//!   pruned faces;
//! - R4 decides a pruned fragment's bits from the mask instead of
//!   propagating them, and carries no bit across a 1-cell to a pruned
//!   fragment.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::boolfn::BoolFn;
use super::nary::LeafSolid;

/// The pruned faces of one realization and, per pruned face, an implied
/// leaf (not its owner) whose box it misses.
#[derive(Debug, Default)]
pub struct RoiMask {
    false_leaf: BTreeMap<(usize, u32), usize>,
}

impl RoiMask {
    /// Whether face `face` of leaf `leaf` is pruned.
    pub fn pruned(&self, leaf: usize, face: u32) -> bool {
        self.false_leaf.contains_key(&(leaf, face))
    }

    /// The implied leaf a pruned face lies outside of.
    pub fn outside_of(&self, leaf: usize, face: u32) -> Option<usize> {
        self.false_leaf.get(&(leaf, face)).copied()
    }

    /// The number of pruned faces.
    pub fn len(&self) -> usize {
        self.false_leaf.len()
    }

    /// Whether no face is pruned.
    pub fn is_empty(&self) -> bool {
        self.false_leaf.is_empty()
    }
}

/// The union of a leaf's face boxes (`None` when a face has no box).
fn leaf_box(leaf: &LeafSolid) -> Option<[[f64; 3]; 2]> {
    let boundary = leaf.boundary();
    let mut out: Option<[[f64; 3]; 2]> = None;
    for index in 0..boundary.faces().len() {
        let [lo, hi] = boundary.face_bbox(index)?;
        out = Some(match out {
            None => [lo, hi],
            Some([a, b]) => [
                [a[0].min(lo[0]), a[1].min(lo[1]), a[2].min(lo[2])],
                [b[0].max(hi[0]), b[1].max(hi[1]), b[2].max(hi[2])],
            ],
        });
    }
    out
}

/// Whether two boxes are apart on some axis by more than a pad of 1e-9 of
/// their coordinate scale (rounding of the boxes themselves).
fn apart(a: [[f64; 3]; 2], b: [[f64; 3]; 2]) -> bool {
    let scale = 1.0
        + a.iter()
            .chain(b.iter())
            .flatten()
            .fold(0.0_f64, |acc, v| acc.max(v.abs()));
    let pad = 1.0e-9 * scale;
    (0..3).any(|k| a[1][k] + pad < b[0][k] || b[1][k] + pad < a[0][k])
}

/// The result of whole-leaf region-of-interest pruning: the surviving leaves
/// (in recorded order) and the simplified Boolean function over them.
#[derive(Debug)]
pub struct PrunedLeaves {
    /// Surviving leaves after dropping those outside the implied region.
    pub leaves: Vec<LeafSolid>,
    /// Simplified Boolean function over `leaves`.
    pub f: BoolFn,
    /// Number of dropped leaves.
    pub dropped: usize,
}

/// Drops leaves whose certified bounding box is strictly disjoint from at
/// least one leaf implied by `f`. On every point of the result and its
/// boundary, such a leaf's membership bit is truthfully `false`, so
/// substituting `false` into `f` and removing unread leaves preserves the exact
/// solid. Iterates to a fixed point in case simplification exposes further
/// implied leaves.
pub fn prune_leaves(f: &BoolFn, leaves: &[LeafSolid]) -> Option<PrunedLeaves> {
    let boxes: Vec<Option<[[f64; 3]; 2]>> = leaves.iter().map(leaf_box).collect();
    let mut cur_f = f.clone();
    let mut cur_map: Vec<usize> = (0..leaves.len()).collect();
    loop {
        let implied: Vec<(usize, [[f64; 3]; 2])> = cur_f
            .implied_vars()
            .into_iter()
            .filter_map(|local| Some((local, (*boxes.get(*cur_map.get(local)?)?)?)))
            .collect();
        if implied.is_empty() {
            break;
        }
        let mut falses = BTreeSet::new();
        for (local, &orig) in cur_map.iter().enumerate() {
            let Some(bounds) = boxes[orig] else {
                continue;
            };
            if implied
                .iter()
                .any(|(other, other_box)| *other != local && apart(bounds, *other_box))
            {
                falses.insert(local);
            }
        }
        if falses.is_empty() {
            break;
        }
        let (next_f, kept_local) = cur_f.prune_false(&falses)?;
        let next_map: Vec<usize> = kept_local.into_iter().map(|i| cur_map[i]).collect();
        if next_map.len() == cur_map.len() {
            break;
        }
        cur_f = next_f;
        cur_map = next_map;
    }
    let dropped = leaves.len().saturating_sub(cur_map.len());
    if dropped == 0 {
        return None;
    }
    let kept_leaves = cur_map.into_iter().map(|i| leaves[i].clone()).collect();
    Some(PrunedLeaves {
        leaves: kept_leaves,
        f: cur_f,
        dropped,
    })
}

/// The mask of `f` over `leaves`, or `None` when `f` implies no leaf with a
/// box or nothing is pruned.
pub fn compute(f: &BoolFn, leaves: &[LeafSolid]) -> Option<RoiMask> {
    let implied: Vec<(usize, [[f64; 3]; 2])> = f
        .implied_vars()
        .into_iter()
        .filter_map(|index| Some((index, leaf_box(leaves.get(index)?)?)))
        .collect();
    if implied.is_empty() {
        return None;
    }
    let mut false_leaf = BTreeMap::new();
    for (index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        for face in 0..boundary.faces().len() {
            let Some(bounds) = boundary.face_bbox(face) else {
                continue;
            };
            // An implied leaf other than the owner whose box the face
            // misses (a face always lies within its own leaf's box).
            if let Some(&(outside, _)) = implied
                .iter()
                .find(|(other, other_box)| *other != index && apart(bounds, *other_box))
            {
                false_leaf.insert((index, face as u32), outside);
            }
        }
    }
    (!false_leaf.is_empty()).then_some(RoiMask { false_leaf })
}

thread_local! {
    static CURRENT: std::cell::RefCell<Option<Arc<RoiMask>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `f` with `mask` in force on this thread, then restores the previous
/// mask.
pub fn with_mask<R>(mask: Option<Arc<RoiMask>>, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Arc<RoiMask>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            CURRENT.with(|slot| *slot.borrow_mut() = previous);
        }
    }
    let previous = CURRENT.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), mask));
    let _restore = Restore(previous);
    f()
}

/// The mask in force on this thread.
pub fn current() -> Option<Arc<RoiMask>> {
    CURRENT.with(|slot| slot.borrow().clone())
}

/// The faces a mask prunes, for reporting.
pub fn pruned_faces(mask: &RoiMask) -> BTreeSet<(usize, u32)> {
    mask.false_leaf.keys().copied().collect()
}
