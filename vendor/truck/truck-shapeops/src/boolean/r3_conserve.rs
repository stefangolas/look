#![deny(clippy::unwrap_used)]

//! R3 conservation (PATHFIX-1 Stage 1): every authored face of every input
//! leaf must be exactly one of: has a regular cell, has a whole-face decision,
//! or is named in a refusal. A face that is only a graded excluded cell, with
//! no regular cell, is not covered: the graded band resolved the cell, not the
//! face. This module computes that remainder; the caller names it in the R3
//! refusal.

use std::collections::BTreeSet;

use super::nary::{IntersectionCover, LeafSolid};

/// The authored faces of `leaves` with no regular cell and no whole-face
/// decision. A face with only a graded or ungraded excluded cell is listed: an
/// exclusion is not coverage of the face. The result is in `(leaf, face)` order.
pub fn uncovered_faces(
    leaves: &[LeafSolid],
    cover: &IntersectionCover,
    decided: &BTreeSet<(usize, u32)>,
) -> Vec<(usize, u32)> {
    let mut covered: BTreeSet<(usize, u32)> = cover
        .regular()
        .iter()
        .map(|cell| (cell.leaf(), cell.face()))
        .collect();
    covered.extend(decided.iter().copied());
    let mut missing = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face in 0..leaf.boundary().faces().len() {
            let key = (leaf_index, face as u32);
            if !covered.contains(&key) {
                missing.push(key);
            }
        }
    }
    missing
}
