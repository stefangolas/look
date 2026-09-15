//! CT-401B-CHART-EXCLUSION — the C0 exclusion predicate.
//!
//! Build-spec Wave 4. Normative theory: `docs/CONTACT_ATLAS_SPEC.md` §8 (the
//! exclusion certificate C0); the theory gap is
//! `docs/THEORY_GAPS_ADMISSION_CONTACT.md`. This is the second obligation of
//! the P7 chart device: [`crate::atlas::chart_inclusion`] certifies that a
//! parameter box CONTAINS a unique contact-curve branch (C1); this module
//! certifies that a parameter box contains NO point of the contact curve (C0).
//! Exclusion is what makes the covering finite: boxes that exclude are
//! discarded, boxes that include become chart seeds.
//!
//! # The predicate
//!
//! The contact system is `F : R^3 -> R^2`, `F(x, y, t) = 0`, built from the
//! CT-000 residual model; its zero set is the one-dimensional contact curve.
//! For a parameter box `X`, evaluate each component's range `F_i(X)` with the
//! shared outward-rounded interval evaluator
//! ([`ContactSystem::residual_interval`]). If any component's range is
//! sign-definite nonzero — `0 ∉ F_i(X)` — then `F = 0` has no solution in `X`:
//! the box excludes and CT-402 discards it.
//!
//! # Two-valued and total
//!
//! The answer is exactly [`ExclusionAnswer::Excluded`] (carrying the index of
//! the first component that fired) or [`ExclusionAnswer::Inconclusive`] (every
//! component's range straddles zero). There is no probabilistic, "probably
//! empty", or partially-decided answer. Exclusion is component-wise
//! sign-definiteness and nothing else: no interval Newton, no second-order
//! test. Weak exclusion is compensated by CT-402's subdivision, never here.
//!
//! # No new arithmetic
//!
//! The predicate performs no arithmetic of its own: it consumes the
//! outward-rounded component ranges produced by the shared residual evaluator
//! and only tests their signs. The module is additive and inert: it changes no
//! solver behavior and the certified boolean funnel is untouched.

use serde::{Deserialize, Serialize};

use crate::atlas::chart_inclusion::{ContactBox, ContactSystem, Interval};

/// The C0 exclusion answer: two-valued and total.
///
/// `Excluded(component)` records the index of the first component whose
/// outward-rounded range is sign-definite nonzero; `Inconclusive` records that
/// every component's range straddles zero, so the box cannot be discarded. The
/// consultation order is the component order, so the recorded component is the
/// earliest one that fires — the telemetry CT-402's subdivision order consumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionAnswer {
    /// A component's range is sign-definite nonzero: no contact-curve point
    /// lies in the box. Carries the zero-based component index that fired.
    Excluded(usize),
    /// Every component's range straddles zero: the box is not certified empty.
    Inconclusive,
}

impl ExclusionAnswer {
    /// The index of the component that fired, if any.
    pub fn component(self) -> Option<usize> {
        match self {
            ExclusionAnswer::Excluded(component) => Some(component),
            ExclusionAnswer::Inconclusive => None,
        }
    }

    /// Whether the box is certified empty.
    pub fn is_excluded(self) -> bool {
        matches!(self, ExclusionAnswer::Excluded(_))
    }
}

/// Whether an outward-rounded component range is sign-definite nonzero:
/// `0 ∉ [lo, hi]`. A NaN endpoint fails both comparisons, so the range is not
/// sign-definite and the honest answer stays inconclusive.
pub fn excludes(range: Interval) -> bool {
    range[0] > 0.0 || range[1] < 0.0
}

/// Runs the C0 predicate on already-evaluated component ranges, consulting
/// them in order and returning the first that fires.
pub fn exclude_ranges(ranges: &[Interval]) -> ExclusionAnswer {
    for (component, range) in ranges.iter().enumerate() {
        if excludes(*range) {
            return ExclusionAnswer::Excluded(component);
        }
    }
    ExclusionAnswer::Inconclusive
}

/// Certifies whether the parameter box `domain` contains no point of the
/// contact curve, by interval-evaluating every component of `system` over the
/// box and testing each range's sign.
pub fn exclude_box(system: &impl ContactSystem, domain: &ContactBox) -> ExclusionAnswer {
    exclude_ranges(&system.residual_interval(domain))
}
