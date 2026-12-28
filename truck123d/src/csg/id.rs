#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Content-addressed node identity (spec §3, normalization rule N5).
//!
//! A [`NodeId`] is the BLAKE3 digest of a normalized subtree's canonical
//! encoding (sorted map keys, `f64` by bit pattern, recorded leaf order). The
//! field is private and the only constructor is producer-visible (G3), so a
//! `NodeId` value proves its producer (`normalize_tree`, N5) ran. The digest
//! computation itself lands with N5 in RZ-20; RZ-11 freezes the type and its
//! producer-only constructor.

use serde::{Deserialize, Serialize};

/// A content-addressed identity of a normalized subtree (spec §3).
///
/// The field is private and the constructor is visible only inside the CSG
/// module family (G3). Comparing, hashing or serializing a `NodeId` never
/// needs the producer; only minting one does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct NodeId([u8; 32]);

impl NodeId {
    /// The producer-only constructor (N5): wraps the 32-byte canonical digest
    /// of the normalized subtree. Visible only inside `truck123d::csg`, where
    /// `normalize_tree` computes the bottom-up digest (RZ-20); no other module
    /// can mint an identity.
    #[allow(dead_code)] // producer-only: first used by normalize (RZ-20)
    pub(in crate::csg) const fn from_digest(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The raw digest bytes (read-only).
    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::NodeId;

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
    #[test]
    fn node_id_is_content_addressed_and_round_trips_through_serde() {
        let a = NodeId::from_digest([7u8; 32]);
        let b = NodeId::from_digest([7u8; 32]);
        let c = NodeId::from_digest([8u8; 32]);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.bytes(), &[7u8; 32]);

        let text = serde_json::to_string(&a).must("a node id serializes");
        let again: NodeId = serde_json::from_str(&text).must("a node id re-parses");
        assert_eq!(again, a);
    }
}
