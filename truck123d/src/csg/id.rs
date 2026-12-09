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

/// Canonical construction key of a placed leaf (Authority A2): the full leaf
/// recipe (including `BlendRewrite` / `ShellRewrite` parameters) and folded
/// placement (`Affine3` matrix + `det_sign`), encoded deterministically.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CanonicalLeafKey(Vec<u8>);

impl CanonicalLeafKey {
    pub(in crate::csg) fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Canonical key bytes (read-only).
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Computes the canonical key of a placed leaf recipe.
    pub fn from_leaf(recipe: &super::Recipe, place: &super::Placement) -> Self {
        super::normalize::canonical_leaf_key(recipe, place)
    }
}

/// Construction identity of a placed leaf (Authority A2): a 64-bit hash
/// `fingerprint` used only for indexing, paired with the full `key`. Equality
/// checks the full `key`, never just `fingerprint`.
#[derive(Clone, Debug)]
pub struct LeafIdentity {
    pub fingerprint: u64,
    pub key: CanonicalLeafKey,
}

impl LeafIdentity {
    /// Computes the full construction identity of a placed leaf recipe.
    pub fn from_leaf(recipe: &super::Recipe, place: &super::Placement) -> Self {
        let key = CanonicalLeafKey::from_leaf(recipe, place);
        let digest = blake3::hash(key.as_bytes());
        let bytes = digest.as_bytes();
        let fingerprint = u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]);
        Self { fingerprint, key }
    }

    #[cfg(test)]
    pub(crate) fn with_fingerprint_for_test(fingerprint: u64, key: CanonicalLeafKey) -> Self {
        Self { fingerprint, key }
    }
}

impl PartialEq for LeafIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for LeafIdentity {}

impl std::hash::Hash for LeafIdentity {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.fingerprint.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::{CanonicalLeafKey, LeafIdentity, NodeId};

    #[test]
    fn node_id_is_content_addressed_and_round_trips_through_serde() {
        let a = NodeId::from_digest([7u8; 32]);
        let b = NodeId::from_digest([7u8; 32]);
        let c = NodeId::from_digest([8u8; 32]);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.bytes(), &[7u8; 32]);

        let text = serde_json::to_string(&a).expect("a node id serializes");
        let again: NodeId = serde_json::from_str(&text).expect("a node id re-parses");
        assert_eq!(again, a);
    }

    #[test]
    fn leaf_identity_equality_checks_full_key_not_just_fingerprint() {
        let a = LeafIdentity::with_fingerprint_for_test(
            0xdead_beef_cafe_babe,
            CanonicalLeafKey::from_bytes(b"leaf-a".to_vec()),
        );
        let b = LeafIdentity::with_fingerprint_for_test(
            0xdead_beef_cafe_babe,
            CanonicalLeafKey::from_bytes(b"leaf-b".to_vec()),
        );
        assert_eq!(a.fingerprint, b.fingerprint);
        assert_ne!(a, b);
        let a2 = LeafIdentity::with_fingerprint_for_test(
            0xdead_beef_cafe_babe,
            CanonicalLeafKey::from_bytes(b"leaf-a".to_vec()),
        );
        assert_eq!(a, a2);
    }
}
