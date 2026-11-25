//! Which leaves of an n-ary computation interact.
//!
//! A shared pass realizes several members of a group over the union of their
//! leaves. Two leaves that never appear in the same member's Boolean function
//! never meet in any member's answer, so the pass neither intersects them
//! (R2, and through R2 the R3 trace), nor detects coincidences between them
//! (plane overlay, coplanar faces, cross-leaf vertex classes), nor classifies
//! one against the other (R4: such a bit is don't-care).
//!
//! The mask is process-wide for the duration of one shared pass
//! ([`with_mask`]); shared passes run one at a time. Outside a pass every pair
//! interacts, so every other computation is unchanged.

use std::sync::{Arc, RwLock};

static MASK: RwLock<Option<Arc<Vec<Vec<bool>>>>> = RwLock::new(None);

/// Whether leaves `a` and `b` of the current computation interact (always
/// true outside a shared pass, and for a leaf with itself).
pub fn leaves_interact(a: usize, b: usize) -> bool {
    match MASK.read() {
        Ok(guard) => interacts_in(guard.as_deref().map(Vec::as_slice), a, b),
        Err(_) => true,
    }
}

/// The rule [`leaves_interact`] applies to a given mask (`None`: no pass).
fn interacts_in(mask: Option<&[Vec<bool>]>, a: usize, b: usize) -> bool {
    if a == b {
        return true;
    }
    match mask {
        Some(mask) => mask
            .get(a)
            .and_then(|row| row.get(b))
            .copied()
            .unwrap_or(true), // @allow(R2-semantic-default): a leaf outside the mask is not part of a shared pass, so it interacts as in any computation
        None => true,
    }
}

/// Whether a shared pass with a mask is running.
pub fn masked() -> bool {
    MASK.read().map(|guard| guard.is_some()).unwrap_or(false)
}

/// Runs `f` with `mask` (`mask[a][b]`: leaves `a` and `b` interact) in force,
/// then clears it.
pub fn with_mask<R>(mask: Vec<Vec<bool>>, f: impl FnOnce() -> R) -> R {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            if let Ok(mut guard) = MASK.write() {
                *guard = None;
            }
        }
    }
    if let Ok(mut guard) = MASK.write() {
        *guard = Some(Arc::new(mask));
    }
    let _clear = Clear;
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The global mask is never set here: other tests run on parallel
    // threads in this process and would see it.
    #[test]
    fn the_rule_reads_the_mask_and_defaults_to_interacting() {
        let mask = vec![vec![true, false], vec![false, true]];
        assert!(!interacts_in(Some(&mask), 0, 1));
        assert!(interacts_in(Some(&mask), 1, 1));
        assert!(interacts_in(Some(&mask), 0, 7));
        assert!(interacts_in(None, 0, 1));
    }
}
