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

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::boolfn::BoolFn;
use super::nary::LeafSolid;

static NEXT_ROI_ID: AtomicU64 = AtomicU64::new(1);

/// The pruned faces of one realization and, per pruned face, an implied
/// leaf (not its owner) whose box it misses.
#[derive(Debug, Default)]
pub struct RoiMask {
    id: u64,
    false_leaf: BTreeMap<(usize, u32), usize>,
    pruned_set: HashSet<(usize, u32)>,
    /// Union of all non-pruned faces' certified 3D bounding boxes.
    kept_box: Option<[[f64; 3]; 2]>,
}

impl RoiMask {
    /// Unique non-zero identifier of this mask instance (for memo keys).
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Whether face `face` of leaf `leaf` is pruned.
    pub fn pruned(&self, leaf: usize, face: u32) -> bool {
        self.pruned_set.contains(&(leaf, face))
    }

    /// The implied leaf a pruned face lies outside of.
    pub fn outside_of(&self, leaf: usize, face: u32) -> Option<usize> {
        self.false_leaf.get(&(leaf, face)).copied()
    }

    /// Union of all non-pruned faces' 3D bounding boxes.
    pub fn kept_box(&self) -> Option<[[f64; 3]; 2]> {
        self.kept_box
    }

    /// Whether a 3D box `[lo, hi]` is strictly disjoint from `kept_box` by more
    /// than `pad` on at least one axis.
    pub fn box_disjoint_from_kept(&self, lo: [f64; 3], hi: [f64; 3], pad: f64) -> bool {
        let Some([klo, khi]) = self.kept_box else {
            return false;
        };
        lo.into_iter()
            .zip(hi)
            .zip(klo.into_iter().zip(khi))
            .any(|((l, h), (kl, kh))| h + pad < kl || kh + pad < l)
    }

    /// Whether a 3D point `p` is strictly outside `kept_box` padded by `pad`.
    pub fn point_outside_kept(&self, p: [f64; 3], pad: f64) -> bool {
        let Some([klo, khi]) = self.kept_box else {
            return false;
        };
        p.into_iter()
            .zip(klo.into_iter().zip(khi))
            .any(|(pk, (kl, kh))| pk + pad < kl || pk - pad > kh)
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
    a[0].into_iter()
        .zip(a[1])
        .zip(b[0].into_iter().zip(b[1]))
        .any(|((a0, a1), (b0, b1))| a1 + pad < b0 || b1 + pad < a0)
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

    // Exact set absorption: a complete sphere strictly contained in a coaxial
    // solid cylinder (`s ⊆ c`) that is Boolean-absorbed by `c` in `cur_f`
    // contributes nothing to the result and would only create tangent
    // T-junctions on third leaves.
    let contained = super::carrier::contained_sphere_in_cylinder_leaves(leaves);
    if !contained.is_empty() {
        let mut absorbed = BTreeSet::new();
        for &(s, c) in &contained {
            if cur_f.is_absorbed_by(s, c) {
                absorbed.insert(s);
            }
        }
        if !absorbed.is_empty() {
            if let Some((next_f, kept_local)) = cur_f.prune_false(&absorbed) {
                super::witness::event_by(
                    "roi",
                    "absorbed_inscribed_sphere_pruned",
                    (cur_map.len().saturating_sub(kept_local.len())) as u64,
                ); // @witness(roi.absorbed_inscribed_sphere_pruned)
                cur_map = kept_local
                    .into_iter()
                    .filter_map(|i| cur_map.get(i).copied())
                    .collect();
                cur_f = next_f;
            }
        }
    }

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
            let Some(Some(bounds)) = boxes.get(orig).copied() else {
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
        let next_map: Vec<usize> = kept_local
            .into_iter()
            .filter_map(|i| cur_map.get(i).copied())
            .collect();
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
    let kept_leaves = cur_map
        .into_iter()
        .filter_map(|i| leaves.get(i).cloned())
        .collect();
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
    let mut pruned_set = HashSet::new();
    let mut kept_box: Option<[[f64; 3]; 2]> = None;
    let mut all_kept_boxed = true;
    for (index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        for face in 0..boundary.faces().len() {
            let Some(bounds) = boundary.face_bbox(face) else {
                all_kept_boxed = false;
                continue;
            };
            // An implied leaf other than the owner whose box the face
            // misses (a face always lies within its own leaf's box).
            if let Some(&(outside, _)) = implied
                .iter()
                .find(|(other, other_box)| *other != index && apart(bounds, *other_box))
            {
                let key = (index, face as u32);
                false_leaf.insert(key, outside);
                pruned_set.insert(key);
            } else {
                kept_box = Some(match kept_box {
                    None => bounds,
                    Some([a, b]) => [
                        [
                            a[0].min(bounds[0][0]),
                            a[1].min(bounds[0][1]),
                            a[2].min(bounds[0][2]),
                        ],
                        [
                            b[0].max(bounds[1][0]),
                            b[1].max(bounds[1][1]),
                            b[2].max(bounds[1][2]),
                        ],
                    ],
                });
            }
        }
    }
    if !all_kept_boxed {
        kept_box = None;
    }
    (!false_leaf.is_empty()).then(|| RoiMask {
        id: NEXT_ROI_ID.fetch_add(1, Ordering::Relaxed),
        false_leaf,
        pruned_set,
        kept_box,
    })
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

/// Identifier of the active mask on this thread (`0` when no mask is active).
pub fn current_id() -> u64 {
    CURRENT.with(|slot| slot.borrow().as_ref().map_or(0, |m| m.id()))
}

/// The faces a mask prunes, for reporting.
pub fn pruned_faces(mask: &RoiMask) -> BTreeSet<(usize, u32)> {
    mask.false_leaf.keys().copied().collect()
}
