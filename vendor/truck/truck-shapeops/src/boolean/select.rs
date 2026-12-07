#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing
)]

//! R5-select (T2): the ONE fragment selection rule of the CSG realization.
//!
//! The selection stage consumes the arrangement's [`Fragments`] (R3's split,
//! which records each fragment's incident-leaf set `I(F)`) and the
//! classification's [`Signatures`] (R4, which records the two side
//! signatures `σ⁻` and `σ⁺` of every fragment), and returns the
//! [`Selected`] decision list the assembler (R6) consumes.
//!
//! The rule is exactly one line of mathematics and admits no alternative:
//! a fragment `F` is on the result's boundary iff the result membership
//! differs across its two sides, `f(σ⁻) ≠ f(σ⁺)`; it is kept with its normal
//! oriented toward the empty side, so `flip = f(σ⁺)`. Equal sides are an
//! internal wall (or a fully interior/exterior carrier) and are dropped.
//!
//! ```text
//!   keep(F) ⇔ f(σ⁻) ≠ f(σ⁺)
//!   flip(F) =  f(σ⁺)                       (orient the obtuse side to f = 0)
//! ```
//!
//! T2's hypothesis — `σ⁻` and `σ⁺` differ exactly on `I(F)`, `σ⁺ = σ⁻ △ I(F)`
//! — is the partition contract R3/R4 must satisfy; it is the *fixture's*
//! obligation, never the rule's, so this module does not consult `I(F)` to
//! decide. The independently written postcondition checker lives in
//! [`super::checks::check_selected`].

use truck_epistemics::P2Grade;

use super::boolfn::{BoolFn, Signature};
use super::nary::{FragmentGeometry, IntersectionCover};
use super::FragmentDecision;

/// The incidence `I(F)` of one boundary fragment: the set of leaf boundaries
/// whose carriers the fragment lies on. Moving across `F` crosses exactly the
/// boundaries in `I(F)`; it is the indicator `1_{I(F)}` of T2's hypothesis.
///
/// RZ-30 amendment 2 widens the fragment to carry the geometry R3 produces and
/// R6 consumes ([`FragmentGeometry`]: the clipped sub-vertex loops, the owning
/// face provenance, and the 1-cell adjacency) while keeping the `incident`
/// signature view R5's [`nary_select`] reads. The geometry is `None` for the
/// signatures-only fixtures R5's tests build; R3 attaches it through the
/// crate-private [`Fragment::certified`] (producer-only pin). Both fields are
/// private.
#[derive(Clone, Debug, PartialEq)]
pub struct Fragment {
    incident: Signature,
    geometry: Option<FragmentGeometry>,
    grade: P2Grade,
}

impl Fragment {
    /// Build a signatures-only fragment from its incident-leaf indicator
    /// `I(F)` (the R5 fixture path; no geometry attached). A fixture fragment
    /// is `Certified` by construction (it certifies no graded decision).
    pub fn new(incident: Signature) -> Self {
        Self {
            incident,
            geometry: None,
            grade: P2Grade::Certified,
        }
    }

    /// The producer-only constructor (R3 `nary_split`): a fragment with its
    /// certified clipped geometry. Crate-private, so only the boolean stages
    /// can attach geometry to a fragment.
    #[doc(hidden)]
    pub(crate) fn certified(incident: Signature, geometry: FragmentGeometry) -> Self {
        Self {
            incident,
            geometry: Some(geometry),
            grade: P2Grade::Certified,
        }
    }

    /// The producer-only graded constructor (R3 `nary_split`): a fragment that
    /// carries the non-certified grade of the leaf it materialized. A
    /// `Certified` grade is refused; certified fragments go through
    /// [`Self::certified`].
    #[doc(hidden)]
    pub(crate) fn graded(
        incident: Signature,
        geometry: FragmentGeometry,
        grade: P2Grade,
    ) -> Option<Self> {
        if matches!(grade, P2Grade::Certified) {
            return None;
        }
        Some(Self {
            incident,
            geometry: Some(geometry),
            grade,
        })
    }

    /// The incident-leaf indicator `I(F)`.
    pub fn incident(&self) -> &Signature {
        &self.incident
    }

    /// The certified clipped geometry R3 attached, or `None` for a
    /// signatures-only fixture.
    pub fn geometry(&self) -> Option<&FragmentGeometry> {
        self.geometry.as_ref()
    }

    /// The grade R3 carried for this fragment (G-1). `Certified` keeps its
    /// original meaning; a graded fragment is never reported as certified.
    pub fn grade(&self) -> &P2Grade {
        &self.grade
    }
}

/// The fragments R3's `nary_split` produces, in fragment order. R5 only reads
/// its length and order (the rule is a function of the signatures alone); R6
/// consumes it beside the [`Selected`] list. When R3 produced them, the
/// [`IntersectionCover`] it consumed travels with them (the R2->R3 round-trip).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fragments {
    fragments: Vec<Fragment>,
    cover: Option<IntersectionCover>,
}

impl Fragments {
    /// Wrap a fragment list, preserving index order (no cover attached).
    pub fn new(fragments: Vec<Fragment>) -> Self {
        Self {
            fragments,
            cover: None,
        }
    }

    /// The producer-only constructor (R3 `nary_split`): the split's fragments
    /// together with the intersection cover they were materialized from.
    #[doc(hidden)]
    pub(crate) fn with_cover(fragments: Vec<Fragment>, cover: IntersectionCover) -> Self {
        Self {
            fragments,
            cover: Some(cover),
        }
    }

    /// The intersection cover R3 consumed, when present.
    pub fn cover(&self) -> Option<&IntersectionCover> {
        self.cover.as_ref()
    }

    /// The number of fragments.
    pub fn len(&self) -> usize {
        self.fragments.len()
    }

    /// Whether there are no fragments.
    pub fn is_empty(&self) -> bool {
        self.fragments.is_empty()
    }

    /// The fragment at `index`, if it exists.
    pub fn get(&self, index: usize) -> Option<&Fragment> {
        self.fragments.get(index)
    }

    /// All fragments in order.
    pub fn fragments(&self) -> &[Fragment] {
        &self.fragments
    }

    /// Iterate the fragments in order.
    pub fn iter(&self) -> impl Iterator<Item = &Fragment> + '_ {
        self.fragments.iter()
    }
}

/// The two side signatures of one fragment (T3's per-fragment witness):
/// `minus` is `σ⁻`, the side the fragment's normal points away from; `plus`
/// is `σ⁺`, the side it points to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FragmentSignature {
    minus: Signature,
    plus: Signature,
}

impl FragmentSignature {
    /// Build the witness pair from the `-` side signature and the `+` side
    /// signature. T2's hypothesis `plus = minus △ I(F)` is what the producer
    /// (R4) certifies.
    pub fn new(minus: Signature, plus: Signature) -> Self {
        Self { minus, plus }
    }

    /// The `σ⁻` side signature.
    pub fn minus(&self) -> &Signature {
        &self.minus
    }

    /// The `σ⁺` side signature.
    pub fn plus(&self) -> &Signature {
        &self.plus
    }
}

/// The side signatures R4's `nary_classify` produces, one per fragment,
/// index-aligned with [`Fragments`].
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Signatures {
    signatures: Vec<FragmentSignature>,
    grade: super::nary::ConstructionGrade,
}

impl Signatures {
    /// Wrap a signature list, preserving index order.
    pub fn new(signatures: Vec<FragmentSignature>) -> Self {
        Self {
            signatures,
            grade: super::nary::ConstructionGrade::CERTIFIED,
        }
    }

    /// Attach the worst classification grade produced by R4.
    pub fn with_grade(mut self, grade: super::nary::ConstructionGrade) -> Self {
        self.grade = grade;
        self
    }

    /// Worst epistemic grade encountered while producing these signatures.
    pub fn construction_grade(&self) -> &super::nary::ConstructionGrade {
        &self.grade
    }

    /// The number of signature pairs.
    pub fn len(&self) -> usize {
        self.signatures.len()
    }

    /// Whether there are no signature pairs.
    pub fn is_empty(&self) -> bool {
        self.signatures.is_empty()
    }

    /// The signature pair at `index`, if it exists.
    pub fn get(&self, index: usize) -> Option<&FragmentSignature> {
        self.signatures.get(index)
    }

    /// All signature pairs in order.
    pub fn signatures(&self) -> &[FragmentSignature] {
        &self.signatures
    }

    /// Iterate the signature pairs in order.
    pub fn iter(&self) -> impl Iterator<Item = &FragmentSignature> + '_ {
        self.signatures.iter()
    }
}

/// The selection result: one [`FragmentDecision`] per input fragment,
/// index-aligned with [`Fragments`]. R6's `nary_assemble` consumes it beside
/// the fragments.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Selected {
    decisions: Vec<FragmentDecision>,
}

impl Selected {
    /// Wrap a decision list, preserving index order.
    pub fn new(decisions: Vec<FragmentDecision>) -> Self {
        Self { decisions }
    }

    /// The number of decisions.
    pub fn len(&self) -> usize {
        self.decisions.len()
    }

    /// Whether there are no decisions.
    pub fn is_empty(&self) -> bool {
        self.decisions.is_empty()
    }

    /// The decision at `index`, if it exists.
    pub fn get(&self, index: usize) -> Option<FragmentDecision> {
        self.decisions.get(index).copied()
    }

    /// All decisions in order.
    pub fn decisions(&self) -> &[FragmentDecision] {
        &self.decisions
    }

    /// Iterate the decisions in order.
    pub fn iter(&self) -> impl Iterator<Item = FragmentDecision> + '_ {
        self.decisions.iter().copied()
    }

    /// Iterate the kept fragments as `(fragment_index, flip)` in order.
    pub fn kept(&self) -> impl Iterator<Item = (usize, bool)> + '_ {
        self.decisions
            .iter()
            .enumerate()
            .filter_map(|(index, decision)| match decision {
                FragmentDecision::Keep { flip } => Some((index, *flip)),
                FragmentDecision::Discard => None,
            })
    }
}

/// The T2 selection rule: keep fragment `F` iff `f(σ⁻) ≠ f(σ⁺)`, oriented
/// toward the empty side (`flip = f(σ⁺)`); drop it when the two sides agree
/// (internal wall / internal carrier).
///
/// This is THE selection rule — every kept fragment straddles the result
/// boundary and every dropped one does not. It reads only the two side
/// signatures; `fragments` supplies the output's length and order. A missing
/// signature pair defaults to `Discard` (R4 aligns the two lists; the
/// default is a total, panic-free fallback, never a silent keep).
// @theorem T2
pub fn nary_select(f: &BoolFn, fragments: &Fragments, signatures: &Signatures) -> Selected {
    let decisions: Vec<FragmentDecision> = fragments
        .fragments()
        .iter()
        .enumerate()
        .map(|(index, _fragment)| match signatures.get(index) {
            Some(signature) => decide(f, signature),
            None => FragmentDecision::Discard,
        })
        .collect();
    Selected::new(decisions)
}

/// The rule applied to one fragment's side signatures (the body of T2).
fn decide(f: &BoolFn, signature: &FragmentSignature) -> FragmentDecision {
    let minus = f.eval(signature.minus());
    let plus = f.eval(signature.plus());
    if minus == plus {
        FragmentDecision::Discard
    } else {
        FragmentDecision::Keep { flip: plus }
    }
}

#[cfg(test)]
mod tests {
    use super::{nary_select, Fragment, FragmentSignature, Fragments, Selected, Signatures};
    use crate::boolean::boolfn::{BoolFn, Expr, Signature};
    use crate::boolean::{BoolOp, FragmentDecision, State};

    struct MaterialState {
        minus: u8,
        plus: u8,
    }

    fn material_state_keep(state: MaterialState) -> Option<bool> {
        match (state.minus, state.plus) {
            (1, 0) => Some(true),
            (0, 1) => Some(false),
            _ => None,
        }
    }

    /// An n-bit signature from the little-endian bit mask `mask`.
    fn sig(n: usize, mask: u32) -> Signature {
        let bits: Vec<bool> = (0..n).map(|i| (mask >> i) & 1 == 1).collect();
        Signature::from_bits(&bits)
    }

    /// The n = 2 `BoolFn` reproducing one legacy [`BoolOp`] (the same witness
    /// construction as `boolfn.rs`).
    fn boolfn_for(op: BoolOp) -> BoolFn {
        let a = Expr::Var(0);
        let b = Expr::Var(1);
        let expr = match op {
            BoolOp::Union => Expr::Or(vec![a, b]),
            BoolOp::Intersection => Expr::And(vec![a, b]),
            BoolOp::Difference => Expr::And(vec![a, Expr::Not(Box::new(b))]),
            BoolOp::Xor => Expr::Or(vec![
                Expr::And(vec![a.clone(), Expr::Not(Box::new(b.clone()))]),
                Expr::And(vec![Expr::Not(Box::new(a)), b]),
            ]),
        };
        BoolFn::new(expr)
    }

    /// The legacy rule's decision, mapped onto the fragment codomain.
    fn legacy_decision(state: MaterialState) -> FragmentDecision {
        match material_state_keep(state) {
            None => FragmentDecision::Discard,
            Some(no_flip) => FragmentDecision::Keep { flip: !no_flip },
        }
    }

    #[test]
    fn n2_select_agrees_with_material_state_keep_on_all_four_sigma_pairs() {
        // The equivalence pin: for n = 2 every operation and every operand
        // pair, `nary_select`'s decision equals the legacy
        // `classify::material_state_keep` truth table applied to the two
        // result-side membership bits `(f(σ⁻), f(σ⁺))`.
        let ops = [
            BoolOp::Union,
            BoolOp::Intersection,
            BoolOp::Difference,
            BoolOp::Xor,
        ];
        let mut seen = [false; 4];
        for op in ops {
            let f = boolfn_for(op);
            for incident in 0..4u32 {
                for x in 0..4u32 {
                    let y = x ^ incident;
                    let minus = sig(2, x);
                    let plus = sig(2, y);
                    let m_minus = f.eval(&minus);
                    let m_plus = f.eval(&plus);

                    let fragments = Fragments::new(vec![Fragment::new(sig(2, incident))]);
                    let signatures = Signatures::new(vec![FragmentSignature::new(minus, plus)]);
                    let selected = nary_select(&f, &fragments, &signatures);

                    let expected = legacy_decision(MaterialState {
                        minus: m_minus as u8,
                        plus: m_plus as u8,
                    });
                    assert_eq!(
                        selected.get(0),
                        Some(expected),
                        "op = {op:?}, x = {x}, I(F) = {incident}"
                    );

                    let slot = m_minus as usize * 2 + m_plus as usize;
                    if let Some(entry) = seen.get_mut(slot) {
                        *entry = true;
                    }
                }
            }
        }
        // All four result-side sigma pairs really occur across the fixtures:
        // (0,0) interior, (0,1)/(1,0) oriented boundary, (1,1) interior.
        assert!(
            seen.iter().all(|&hit| hit),
            "the equivalence pin must exercise all four sigma pairs"
        );
    }

    #[test]
    fn orientation_always_points_to_the_empty_side() {
        // Over every n = 2 operation and every operand/incident combination,
        // a kept fragment's applied orientation has the result-empty side
        // pointed to.
        for op in [
            BoolOp::Union,
            BoolOp::Intersection,
            BoolOp::Difference,
            BoolOp::Xor,
        ] {
            let f = boolfn_for(op);
            for incident in 0..4u32 {
                for x in 0..4u32 {
                    let y = x ^ incident;
                    let minus = sig(2, x);
                    let plus = sig(2, y);
                    let m_minus = f.eval(&minus);
                    let m_plus = f.eval(&plus);

                    let fragments = Fragments::new(vec![Fragment::new(sig(2, incident))]);
                    let signatures = Signatures::new(vec![FragmentSignature::new(minus, plus)]);
                    let selected = nary_select(&f, &fragments, &signatures);
                    assert_eq!(selected.len(), 1);

                    match selected.get(0) {
                        Some(FragmentDecision::Keep { flip }) => {
                            assert_ne!(m_minus, m_plus);
                            let outward_material = if flip { m_minus } else { m_plus };
                            assert!(
                                !outward_material,
                                "op = {op:?}: kept fragment must orient toward f = 0"
                            );
                        }
                        Some(FragmentDecision::Discard) => assert_eq!(m_minus, m_plus),
                        None => continue,
                    }
                }
            }
        }
    }

    #[test]
    fn equal_sides_drop_and_differing_sides_keep() {
        // Direct truth-table check of the rule over n = 2, independent of the
        // legacy rule: discard iff the two truth values agree.
        let f = BoolFn::new(Expr::Or(vec![Expr::Var(0), Expr::Var(1)]));
        // x = (1,0) is material, y = (0,0) is void: keep, flip = false.
        let fragments = Fragments::new(vec![Fragment::new(sig(2, 0b01))]);
        let signatures = Signatures::new(vec![FragmentSignature::new(sig(2, 0b01), sig(2, 0b00))]);
        let selected = nary_select(&f, &fragments, &signatures);
        assert_eq!(
            selected.get(0),
            Some(FragmentDecision::Keep { flip: false })
        );
        assert_eq!(selected.kept().collect::<Vec<_>>(), vec![(0, false)]);

        // An internal wall: both sides material, drop.
        let internal = Signatures::new(vec![FragmentSignature::new(sig(2, 0b11), sig(2, 0b11))]);
        let selected = nary_select(&f, &fragments, &internal);
        assert_eq!(selected.get(0), Some(FragmentDecision::Discard));
        assert_eq!(selected.kept().count(), 0);
    }

    #[test]
    fn missing_signature_defaults_to_discard_and_selected_is_index_aligned() {
        let f = BoolFn::new(Expr::Or(vec![Expr::Var(0), Expr::Var(1)]));
        let fragments = Fragments::new(vec![
            Fragment::new(sig(2, 0b01)),
            Fragment::new(sig(2, 0b10)),
        ]);
        // Only the first fragment carries a signature; the second has none.
        let signatures = Signatures::new(vec![FragmentSignature::new(sig(2, 0b01), sig(2, 0b00))]);
        let selected = nary_select(&f, &fragments, &signatures);
        assert_eq!(selected.len(), 2);
        assert_eq!(
            selected.get(0),
            Some(FragmentDecision::Keep { flip: false })
        );
        assert_eq!(selected.get(1), Some(FragmentDecision::Discard));
        assert_eq!(Selected::default().len(), 0);
        assert_eq!(Fragments::default().len(), 0);
    }

    #[test]
    fn one_kept_fragment_per_legacy_keep_cell() {
        // Pins the four n = 2 "kept, canonical" cells the legacy table
        // records: union's and difference's exterior faces, intersection's
        // interior faces, and xor's two exterior faces.
        let cells: &[(BoolOp, u32, u32, bool)] = &[
            (BoolOp::Union, 0b01, 0b00, false),
            (BoolOp::Intersection, 0b11, 0b01, false),
            (BoolOp::Difference, 0b01, 0b00, false),
            (BoolOp::Xor, 0b01, 0b00, false),
        ];
        for &(op, x, y, flip) in cells {
            let f = boolfn_for(op);
            let fragments = Fragments::new(vec![Fragment::new(sig(2, x ^ y))]);
            let signatures = Signatures::new(vec![FragmentSignature::new(sig(2, x), sig(2, y))]);
            let selected = nary_select(&f, &fragments, &signatures);
            assert_eq!(
                selected.get(0),
                Some(FragmentDecision::Keep { flip }),
                "op = {op:?}"
            );
        }

        // The legacy `State` carrier still evaluates the same truth table,
        // tying the n = 2 pin back to the untouched primitive.
        assert!(BoolOp::Union.eval(State {
            in_a: true,
            in_b: false
        }));
    }
}
