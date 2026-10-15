#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R2–R6: the n-ary Boolean realization core (`loop/assembly/realize.yaml`).
//!
//! RZ-12 pre-declares the seam types and the honest `NotBuilt` stage stubs so
//! Wave 2 lanes (RZ-30, RZ-40) write only their own files. Every stage body is
//! an `Err(Cause)` naming its map link (ORCHESTRATOR `§9.4`): no `todo!()`, no
//! panic. The stages are chained by [`realize_nary`], the composed entry the
//! map names as the R2–R6 caller.
//!
//! The seam types are opaque: their fields are private and a value is minted
//! through the stage's producer constructor. `LeafSolid` is the one seam a
//! producer in the composing crate (R1 in `truck123d`) builds, so its
//! constructor is `pub` and documented as producer-only.

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};

use super::boolfn::BoolFn;
use super::contact::nary_contact;
use super::nassemble::nary_assemble;
use super::nclassify::nary_classify;
use super::nsplit::nary_split;
use super::select::nary_select;
// INTEGRATION AMENDMENT (orchestrator, 2026-10-15, recorded in STATE): the
// R5 seam types are RZ-23's real definitions in the select module; the
// RZ-12 skeleton witnesses were duplicates and are deleted. Re-exported
// here so the stage files' use-super-nary type paths resolve unchanged.
pub use super::select::{Fragments, Selected, Signatures};

/// The honest `NotBuilt` cause of an unbuilt stage (RZ-12 skeleton). The map
/// link that owns the input class rides `evidence.residual`; the backing is
/// `NotBuilt` — no claim about the object (E-R1/E-R3). The §6.3 `NotBuilt{link}`
/// kind lands with RZ-10b, so the local `RefusalKind::Budget` slot carries a
/// value here while the real class fact is `Backing::NotBuilt`.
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

/// A built leaf solid (R1 output, `build_leaf`). Private interior; the
/// producer constructor is visible across the crate seam because R1 lives in
/// the composing crate.
#[derive(Clone, Debug, PartialEq)]
pub struct LeafSolid {
    witness: u64,
}

impl LeafSolid {
    /// The producer-only constructor (R1 `build_leaf`).
    #[doc(hidden)]
    pub const fn from_witness(witness: u64) -> Self {
        Self { witness }
    }

    /// The opaque witness of the built leaf (read-only; never a constructor).
    pub const fn witness(&self) -> u64 {
        self.witness
    }
}

/// The R2 contact output: certified traces with their exhaustiveness tier.
#[derive(Clone, Debug, PartialEq)]
pub struct Contacts {
    witness: u64,
}

impl Contacts {
    /// The producer-only constructor (R2 `nary_contact`).
    #[doc(hidden)]
    pub const fn from_witness(witness: u64) -> Self {
        Self { witness }
    }

    /// The opaque witness (read-only).
    pub const fn witness(&self) -> u64 {
        self.witness
    }
}

/// The R6 assembly output: a closed, manifold, oriented result solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Realized {
    witness: u64,
}

impl Realized {
    /// The producer-only constructor (R6 `nary_assemble`).
    #[doc(hidden)]
    pub const fn from_witness(witness: u64) -> Self {
        Self { witness }
    }

    /// The opaque witness (read-only).
    pub const fn witness(&self) -> u64 {
        self.witness
    }
}

/// The composed R2–R6 entry (`loop/assembly/realize.yaml`: the caller of every
/// Boolean stage). It chains contact, split, classify, select and assemble in
/// order; the first unbuilt stage returns its honest `NotBuilt` cause, which
/// the composing entry turns into the one typed `Refusal` (E-R4).
pub fn realize_nary(f: &BoolFn, leaves: &[LeafSolid]) -> Result<Realized, Cause> {
    let contacts = nary_contact(leaves)?;
    let fragments = nary_split(leaves, &contacts)?;
    let signatures = nary_classify(&fragments, leaves)?;
    let selected = nary_select(f, &fragments, &signatures);
    nary_assemble(&fragments, &selected)
}
