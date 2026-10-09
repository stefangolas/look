//! S3 realized-root identity, the S4 certified root cache contract, and the S5
//! decision evidence/reuse rule (BC-SHIM-1C).
//!
//! These are additive to the BC-SHIM-1 crate. Definitions are copied from
//! `docs/BC_THEORY_NOTES_T1_T9.md` section S3 (realized roots and windows), S4
//! (the certified root cache) and S5 (evidence identity and reuse), and frozen
//! here as Rust types for BC-030 (ParamTrace carries realization/pair/branch
//! ids), BC-050 (windows cut from realized roots) and BC-060 (a DecisionKey on
//! every decision).
//!
//! No geometry is named: every reference is a raw id or a numeric parameter
//! window, so the crate stays at the bottom of the dependency graph.
#![deny(clippy::unwrap_used)]

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

/// The provenance marker that identifies a [`RootKey`] which is not a realized
/// root but an earlier approximate window promoted to a root.
///
/// S3 forbids this ancestry: a window is cut from a realized root, never from
/// an earlier approximate window. [`CarrierRef::try_new`] refuses a root that
/// carries this marker.
pub const WINDOW_PROVENANCE_PREFIX: &str = "window:";

/// An immutable realized root identity (S3):
/// `(provenance_root, realization_id, geometry_version)`.
///
/// A snap installs a NEW `realization_id`; see [`RootKey::snapped`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RootKey {
    /// The provenance chain of the root. A realized root's provenance never
    /// starts with [`WINDOW_PROVENANCE_PREFIX`].
    pub provenance_root: String,
    /// The realized geometry identity. Two keys with the same provenance and
    /// geometry version but different realization ids are different realized
    /// roots (a snap installs a new one).
    pub realization_id: u64,
    /// The version of the realized geometry.
    pub geometry_version: u64,
}

impl RootKey {
    /// A realized root over `provenance_root`.
    #[must_use]
    pub fn new(
        provenance_root: impl Into<String>,
        realization_id: u64,
        geometry_version: u64,
    ) -> Self {
        Self {
            provenance_root: provenance_root.into(),
            realization_id,
            geometry_version,
        }
    }

    /// A root that is itself an earlier approximate window (the forbidden
    /// ancestry): its provenance carries [`WINDOW_PROVENANCE_PREFIX`] and any
    /// [`CarrierRef`] built over it is refused.
    #[must_use]
    pub fn derived_from_window(
        window_provenance_root: impl Into<String>,
        realization_id: u64,
        geometry_version: u64,
    ) -> Self {
        Self {
            provenance_root: format!(
                "{WINDOW_PROVENANCE_PREFIX}{}",
                window_provenance_root.into()
            ),
            realization_id,
            geometry_version,
        }
    }

    /// Whether this "root" is in fact a promoted approximate window.
    #[must_use]
    pub fn is_window_derived(&self) -> bool {
        self.provenance_root.starts_with(WINDOW_PROVENANCE_PREFIX)
    }

    /// The realization produced by a snap: same provenance and geometry
    /// version, a fresh `realization_id`. S5 says a snap creates a new realized
    /// geometry identity and invalidates affected descendants.
    #[must_use]
    pub fn snapped(&self) -> Self {
        Self {
            provenance_root: self.provenance_root.clone(),
            realization_id: self.realization_id.wrapping_add(1),
            geometry_version: self.geometry_version,
        }
    }
}

/// A `(u,v)` parameter window, closed and ordered (`min <= max`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParamWindow {
    /// The `u` interval `[min, max]`.
    pub u: (f64, f64),
    /// The `v` interval `[min, max]`.
    pub v: (f64, f64),
}

/// A window cut from a realized root (S3):
/// `{ root, lifted_window, quotient_and_sheet_id }`.
///
/// The rejecting constructor is [`CarrierRef::try_new`]; the field layout is
/// the frozen S3 shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CarrierRef {
    /// The realized root the window is cut from.
    pub root: RootKey,
    /// The lifted parameter window on the root, when the carrier is windowed.
    pub lifted_window: Option<ParamWindow>,
    /// The quotient occurrence and sheet identity, when the carrier carries it.
    pub quotient_and_sheet_id: Option<u64>,
}

impl CarrierRef {
    /// The S3 constructor. Refuses a `root` that is itself a window (its
    /// provenance is window-derived): windows are cut from realized roots,
    /// never from an earlier approximate window.
    ///
    /// # Errors
    /// [`CarrierRefInvalid::RootIsWindow`] when `root.is_window_derived()`.
    pub fn try_new(
        root: RootKey,
        lifted_window: Option<ParamWindow>,
        quotient_and_sheet_id: Option<u64>,
    ) -> Result<Self, CarrierRefInvalid> {
        if root.is_window_derived() {
            return Err(CarrierRefInvalid::RootIsWindow {
                provenance_root: root.provenance_root,
            });
        }
        Ok(Self {
            root,
            lifted_window,
            quotient_and_sheet_id,
        })
    }

    /// Promote this window to a root key. The result is marked window-derived,
    /// so re-windowing it (constructing a [`CarrierRef`] over it) is refused
    /// (S3: no window-of-a-window extraction ancestry).
    #[must_use]
    pub fn to_window_root(&self, realization_id: u64, geometry_version: u64) -> RootKey {
        RootKey::derived_from_window(
            self.root.provenance_root.clone(),
            realization_id,
            geometry_version,
        )
    }
}

/// A [`CarrierRef`] was built over a window instead of a realized root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CarrierRefInvalid {
    /// The supplied root carries the window provenance marker (S3).
    RootIsWindow {
        /// The offending provenance chain.
        provenance_root: String,
    },
}

/// The kind of a P2 decision, for the S5 [`DecisionKey`].
///
/// The distinction that matters for reuse is [`DecisionKind::survives_root_snap`]:
/// a root-only carrier fact can survive a trim edit (and a snap); trim-filtered
/// intersections, membership and region identities cannot.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    /// A fact about the carrier alone (root-only): survives a trim edit.
    RootOnlyCarrier,
    /// A certified exclusion on a domain.
    Exclusion,
    /// A material membership decision.
    Membership,
    /// A trim-filtered intersection decision.
    Intersection,
    /// An arrangement region identity.
    RegionIdentity,
    /// A snap decision (installs a new realization).
    Snap,
    /// A chart/sheet selection.
    ChartSheet,
}

impl DecisionKind {
    /// Whether a fact of this kind survives a root snap / trim edit (S5).
    ///
    /// Only a root-only carrier fact does; everything downstream of the trim
    /// domain must be re-derived.
    #[must_use]
    pub fn survives_root_snap(&self) -> bool {
        matches!(self, DecisionKind::RootOnlyCarrier)
    }
}

/// The S5 decision evidence identity:
/// `(realized_root_keys, semantic_locus_id, decision_kind, required_versions,
/// chart_sheet_data, policy_family)`.
///
/// This is the cache key of S4: it binds geometry ([`RootKey`]), the semantic
/// locus, the decision kind, the required domain/trim versions, chart/sheet
/// data and the policy family, so cached evidence is reused only under the
/// same assumptions.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DecisionKey {
    /// The realized roots the decision depends on.
    pub realized_root_keys: Vec<RootKey>,
    /// The semantic locus this decision is about.
    pub semantic_locus_id: String,
    /// What kind of decision this is.
    pub decision_kind: DecisionKind,
    /// The versions of every dependency (domain/trim edits bump these).
    pub required_versions: Vec<u64>,
    /// Chart/sheet identity the decision was made under.
    pub chart_sheet_data: Option<u64>,
    /// The policy family (arithmetic assumptions, budgets) in force.
    pub policy_family: String,
}

impl DecisionKey {
    /// The S5 dependency rule: stored evidence keyed by `self` may be reused for
    /// `current` only while every dependency matches — same realized roots, same
    /// semantic locus, same decision kind, same chart/sheet data, same policy
    /// family, and the same `required_versions`.
    ///
    /// A trim edit bumps `required_versions` for trim-filtered loci and leaves
    /// root-only loci unchanged; a root-only fact therefore stays valid across a
    /// trim edit while a trim-filtered descendant does not (S5).
    #[must_use]
    pub fn is_valid_for(&self, current: &DecisionKey) -> bool {
        self.semantic_locus_id == current.semantic_locus_id
            && self.decision_kind == current.decision_kind
            && self.chart_sheet_data == current.chart_sheet_data
            && self.policy_family == current.policy_family
            && self.realized_root_keys == current.realized_root_keys
            && self.required_versions == current.required_versions
    }

    /// Whether this key names (any realized root in) the superseded family of
    /// `invalidated`: same provenance and geometry version, not a newer
    /// realization. Used by [`EvidenceLedger::invalidate_descendants`].
    #[must_use]
    pub fn names_superseded_root(&self, invalidated: &RootKey) -> bool {
        self.realized_root_keys.iter().any(|r| {
            r.provenance_root == invalidated.provenance_root
                && r.geometry_version == invalidated.geometry_version
                && r.realization_id <= invalidated.realization_id
        })
    }
}

/// One entry of the S5 evidence ledger: a decision, its opaque evidence payload,
/// and the decisions it was derived from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionEvidence {
    /// The key this evidence is stored under.
    pub key: DecisionKey,
    /// The opaque evidence payload (a certificate/model reference, for BC-030+).
    pub payload: String,
    /// The keys of the decisions this one was derived from (dependency edges).
    pub depends_on: Vec<DecisionKey>,
}

/// The S5 evidence ledger.
///
/// Reuse goes through [`EvidenceLedger::reuse`], which requires
/// [`DecisionKey::is_valid_for`]; there is deliberately no unconditional
/// first-value-wins path. A snap installs a new realization and
/// [`EvidenceLedger::invalidate_descendants`] retires the stale descendants,
/// keeping root-only facts.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EvidenceLedger {
    entries: Vec<DecisionEvidence>,
}

impl EvidenceLedger {
    /// An empty ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a decision and its evidence. Recording is unconditional; reuse is
    /// not — see [`EvidenceLedger::reuse`].
    pub fn record(&mut self, evidence: DecisionEvidence) {
        self.entries.push(evidence);
    }

    /// Reuse stored evidence for `current`, most recent first, returning the
    /// first entry whose key is valid for `current` under the S5 dependency
    /// rule. Nothing is returned when no stored dependency set matches.
    #[must_use]
    pub fn reuse(&self, current: &DecisionKey) -> Option<&DecisionEvidence> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.key.is_valid_for(current))
    }

    /// The entry stored under an exactly matching key, if any.
    #[must_use]
    pub fn get(&self, key: &DecisionKey) -> Option<&DecisionEvidence> {
        self.entries.iter().find(|entry| &entry.key == key)
    }

    /// The number of recorded decisions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the ledger holds no decisions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Retire the decisions invalidated by superseding `invalidated` (a snap's
    /// old root), returning their keys.
    ///
    /// The seed is every snap-sensitive entry naming the superseded realization
    /// family; the closure adds every entry that (transitively) depends on a
    /// retired one. Root-only carrier facts survive (S5).
    pub fn invalidate_descendants(&mut self, invalidated: &RootKey) -> Vec<DecisionKey> {
        let mut retired: HashSet<DecisionKey> = self
            .entries
            .iter()
            .filter(|entry| entry.key.names_superseded_root(invalidated))
            .filter(|entry| !entry.key.decision_kind.survives_root_snap())
            .map(|entry| entry.key.clone())
            .collect();

        let mut changed = true;
        while changed {
            changed = false;
            for entry in &self.entries {
                if !retired.contains(&entry.key)
                    && entry.depends_on.iter().any(|dep| retired.contains(dep))
                {
                    retired.insert(entry.key.clone());
                    changed = true;
                }
            }
        }

        let mut removed = Vec::new();
        self.entries.retain(|entry| {
            if retired.contains(&entry.key) {
                removed.push(entry.key.clone());
                false
            } else {
                true
            }
        });
        removed
    }
}
