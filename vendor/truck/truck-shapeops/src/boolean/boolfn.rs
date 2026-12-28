#![deny(clippy::unwrap_used)]

//! The n-ary Boolean function and the n-bit side signature (spec §3).
//!
//! This GENERALIZES the existing two-operand `boolean::BoolOp` /
//! `boolean::SideState` primitive (n = 2 is the existing case) without touching
//! it: [`BoolFn`] is a small Boolean expression over leaf variables, and
//! [`Signature`] is the n-bit side signature a fragment carries. RZ-23's
//! selection rule consumes both; the legacy types stay exactly as landed.

/// The n-bit side signature of a fragment (spec §3). Bit `i` is the `+`-side
/// membership of leaf `i`; its complement (the `-` side) differs exactly on the
/// carrier's incident-leaf set. This replaces `SideState` for n > 2
/// (`SideState` is the packed n = 2 case).
///
/// Stored as little-endian 64-bit words: bit `i` is bit `i % 64` of word
/// `i / 64`. The field is private; the constructor is the crate-visible
/// producer entry so a `Signature` proves its producer (R4 `nary_classify`)
/// ran. Read `bit` never needs the producer.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Signature(Vec<u64>);

impl Signature {
    /// The producer constructor: bit `i` of the signature is `bits[i]`.
    /// Produced only by R4 `nary_classify` (T3); exposed so the classification
    /// and its checkers can agree on the packing.
    pub fn from_bits(bits: &[bool]) -> Self {
        let mut words = vec![0u64; bits.len().div_ceil(64)];
        for (i, &bit) in bits.iter().enumerate() {
            if let Some(word) = words.get_mut(i / 64) {
                if bit {
                    *word |= 1u64 << (i % 64);
                }
            }
        }
        Self(words)
    }

    /// Bit `i` of the signature (`false` past the stored width).
    pub fn bit(&self, i: usize) -> bool {
        self.0
            .get(i / 64)
            .is_some_and(|word| word & (1u64 << (i % 64)) != 0)
    }

    /// The stored width in bits (the last word's unused high bits included).
    pub fn width(&self) -> usize {
        self.0.len() * 64
    }
}

/// A Boolean expression over leaf variables (spec §3):
/// `Var(i) | Not | And(Vec) | Or(Vec)`. `Var(i)` reads leaf `i`'s membership
/// bit; an empty `And` is `true` and an empty `Or` is `false` (the identities).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Expr {
    /// Leaf variable `i` (0-based, in recorded leaf order).
    Var(u32),
    /// Logical negation.
    Not(Box<Expr>),
    /// Logical conjunction (`true` on the empty list).
    And(Vec<Expr>),
    /// Logical disjunction (`false` on the empty list).
    Or(Vec<Expr>),
}

impl Expr {
    fn eval(&self, bits: &Signature) -> bool {
        match self {
            Expr::Var(i) => bits.bit(*i as usize),
            Expr::Not(inner) => !inner.eval(bits),
            Expr::And(args) => args.iter().all(|arg| arg.eval(bits)),
            Expr::Or(args) => args.iter().any(|arg| arg.eval(bits)),
        }
    }

    fn arity(&self) -> usize {
        match self {
            Expr::Var(i) => *i as usize + 1,
            Expr::Not(inner) => inner.arity(),
            Expr::And(args) | Expr::Or(args) => args.iter().map(Expr::arity).max().unwrap_or(0),
        }
    }
}

/// An n-ary Boolean function over leaf variables (spec §3): a thin wrapper over
/// [`Expr`] carrying `eval` and `arity`. Produced by `normalize_tree` (N1) and
/// consumed by R5's selection rule (T2).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BoolFn(Expr);

impl BoolFn {
    /// The producer constructor. Only `normalize_tree` builds a `BoolFn` from a
    /// recorded tree (N1); the wrapper exists so the field stays private.
    pub fn new(expr: Expr) -> Self {
        Self(expr)
    }

    /// The wrapped expression, for inspection by the selection rule.
    pub fn expr(&self) -> &Expr {
        &self.0
    }

    /// The truth value of the function on a fragment's side signature (T2):
    /// whether the fragment's `+` side is material in the result.
    pub fn eval(&self, bits: &Signature) -> bool {
        self.0.eval(bits)
    }

    /// The number of leaf variables the function reads (`max var + 1`).
    pub fn arity(&self) -> usize {
        self.0.arity()
    }

    /// The leaves the function's true set lies inside: every `i` with
    /// `f(bits) => bits[i]`, found structurally (a variable implies itself,
    /// a conjunction the union of its arguments', a disjunction the
    /// intersection, a negation nothing). Sound, not complete.
    pub fn implied_vars(&self) -> Vec<usize> {
        fn implied(expr: &Expr) -> std::collections::BTreeSet<usize> {
            match expr {
                Expr::Var(i) => std::iter::once(*i as usize).collect(),
                Expr::Not(_) => std::collections::BTreeSet::new(),
                Expr::And(args) => args.iter().flat_map(implied).collect(),
                Expr::Or(args) => {
                    let mut sets = args.iter().map(implied);
                    let Some(first) = sets.next() else {
                        return std::collections::BTreeSet::new();
                    };
                    sets.fold(first, |acc, set| acc.intersection(&set).copied().collect())
                }
            }
        }
        implied(&self.0).into_iter().collect()
    }

    /// Returns `true` iff `sub` is semantically absorbed by `sup` under the
    /// geometric containment invariant `sub ⊆ sup` (`Var(sub) => Var(sup)`).
    ///
    /// Proof: when `Var(sup) == false`, `sub ⊆ sup` guarantees `Var(sub) == false`,
    /// so substituting `Var(sub) := false` is unchanged. When `Var(sup) == true`,
    /// if simplifying `self[Var(sup) := true]` eliminates every occurrence of
    /// `Var(sub)`, then `self` is independent of `Var(sub)` there too. Hence
    /// `self` and `self[Var(sub) := false]` agree at every point of `R^3`.
    pub fn is_absorbed_by(&self, sub: usize, sup: usize) -> bool {
        if sub == sup {
            return false;
        }
        #[derive(Clone)]
        enum Simp {
            Const(bool),
            Expr(Expr),
        }
        fn simp_true(expr: &Expr, sup: usize) -> Simp {
            match expr {
                Expr::Var(i) => {
                    if *i as usize == sup {
                        Simp::Const(true)
                    } else {
                        Simp::Expr(Expr::Var(*i))
                    }
                }
                Expr::Not(inner) => match simp_true(inner, sup) {
                    Simp::Const(v) => Simp::Const(!v),
                    Simp::Expr(e) => Simp::Expr(Expr::Not(Box::new(e))),
                },
                Expr::And(args) => {
                    let mut kept = Vec::with_capacity(args.len());
                    for arg in args {
                        match simp_true(arg, sup) {
                            Simp::Const(false) => return Simp::Const(false),
                            Simp::Const(true) => {}
                            Simp::Expr(e) => kept.push(e),
                        }
                    }
                    match kept.len() {
                        0 => Simp::Const(true),
                        1 => Simp::Expr(kept.into_iter().next().unwrap_or(Expr::And(Vec::new()))),
                        _ => Simp::Expr(Expr::And(kept)),
                    }
                }
                Expr::Or(args) => {
                    let mut kept = Vec::with_capacity(args.len());
                    for arg in args {
                        match simp_true(arg, sup) {
                            Simp::Const(true) => return Simp::Const(true),
                            Simp::Const(false) => {}
                            Simp::Expr(e) => kept.push(e),
                        }
                    }
                    match kept.len() {
                        0 => Simp::Const(false),
                        1 => Simp::Expr(kept.into_iter().next().unwrap_or(Expr::Or(Vec::new()))),
                        _ => Simp::Expr(Expr::Or(kept)),
                    }
                }
            }
        }
        fn mentions(expr: &Expr, target: usize) -> bool {
            match expr {
                Expr::Var(i) => *i as usize == target,
                Expr::Not(inner) => mentions(inner, target),
                Expr::And(args) | Expr::Or(args) => args.iter().any(|a| mentions(a, target)),
            }
        }
        match simp_true(&self.0, sup) {
            Simp::Const(_) => true,
            Simp::Expr(e) => !mentions(&e, sub),
        }
    }

    /// Substitutes `false` for every variable in `falses`, simplifies constant
    /// branches, and compacts the surviving variables into recorded order
    /// (`0..kept.len()`). Returns `None` when the expression simplifies to a
    /// constant (`true` or `false`) so callers can keep their existing path.
    pub fn prune_false(
        &self,
        falses: &std::collections::BTreeSet<usize>,
    ) -> Option<(BoolFn, Vec<usize>)> {
        #[derive(Clone)]
        enum Simplified {
            Const(bool),
            Expr(Expr),
        }
        fn simplify(expr: &Expr, falses: &std::collections::BTreeSet<usize>) -> Simplified {
            match expr {
                Expr::Var(i) => {
                    if falses.contains(&(*i as usize)) {
                        Simplified::Const(false)
                    } else {
                        Simplified::Expr(Expr::Var(*i))
                    }
                }
                Expr::Not(inner) => match simplify(inner, falses) {
                    Simplified::Const(v) => Simplified::Const(!v),
                    Simplified::Expr(e) => Simplified::Expr(Expr::Not(Box::new(e))),
                },
                Expr::And(args) => {
                    let mut kept = Vec::with_capacity(args.len());
                    for arg in args {
                        match simplify(arg, falses) {
                            Simplified::Const(false) => return Simplified::Const(false),
                            Simplified::Const(true) => {}
                            Simplified::Expr(e) => kept.push(e),
                        }
                    }
                    match kept.len() {
                        0 => Simplified::Const(true),
                        1 => Simplified::Expr(
                            kept.into_iter().next().unwrap_or(Expr::And(Vec::new())),
                        ),
                        _ => Simplified::Expr(Expr::And(kept)),
                    }
                }
                Expr::Or(args) => {
                    let mut kept = Vec::with_capacity(args.len());
                    for arg in args {
                        match simplify(arg, falses) {
                            Simplified::Const(true) => return Simplified::Const(true),
                            Simplified::Const(false) => {}
                            Simplified::Expr(e) => kept.push(e),
                        }
                    }
                    match kept.len() {
                        0 => Simplified::Const(false),
                        1 => Simplified::Expr(
                            kept.into_iter().next().unwrap_or(Expr::Or(Vec::new())),
                        ),
                        _ => Simplified::Expr(Expr::Or(kept)),
                    }
                }
            }
        }
        fn collect(expr: &Expr, used: &mut std::collections::BTreeSet<usize>) {
            match expr {
                Expr::Var(i) => {
                    used.insert(*i as usize);
                }
                Expr::Not(inner) => collect(inner, used),
                Expr::And(args) | Expr::Or(args) => {
                    for arg in args {
                        collect(arg, used);
                    }
                }
            }
        }
        fn remap(expr: &Expr, map: &std::collections::BTreeMap<usize, u32>) -> Expr {
            match expr {
                Expr::Var(i) => Expr::Var(map.get(&(*i as usize)).copied().unwrap_or(*i)),
                Expr::Not(inner) => Expr::Not(Box::new(remap(inner, map))),
                Expr::And(args) => Expr::And(args.iter().map(|a| remap(a, map)).collect()),
                Expr::Or(args) => Expr::Or(args.iter().map(|a| remap(a, map)).collect()),
            }
        }
        let Simplified::Expr(simplified) = simplify(&self.0, falses) else {
            return None;
        };
        let mut used = std::collections::BTreeSet::new();
        collect(&simplified, &mut used);
        let kept: Vec<usize> = used.into_iter().collect();
        let map: std::collections::BTreeMap<usize, u32> = kept
            .iter()
            .enumerate()
            .map(|(new, &old)| (old, new as u32))
            .collect();
        Some((BoolFn::new(remap(&simplified, &map)), kept))
    }
}

#[cfg(test)]
mod tests {
    trait TestExpect<T> {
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
    use super::{BoolFn, Expr, Signature};
    use crate::boolean::{BoolOp, State};

    /// The n = 2 `BoolFn` that reproduces one legacy [`BoolOp`].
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

    #[test]
    fn n2_boolfn_reproduces_the_boolop_truth_tables() {
        for op in [
            BoolOp::Union,
            BoolOp::Intersection,
            BoolOp::Difference,
            BoolOp::Xor,
        ] {
            let f = boolfn_for(op);
            assert_eq!(f.arity(), 2);
            for (in_a, in_b) in [(false, false), (false, true), (true, false), (true, true)] {
                let signature = Signature::from_bits(&[in_a, in_b]);
                assert_eq!(
                    f.eval(&signature),
                    op.eval(State { in_a, in_b }),
                    "{op:?} on ({in_a}, {in_b})"
                );
            }
        }
    }

    #[test]
    fn arity_and_the_empty_identities_are_well_defined() {
        let empty = Signature::from_bits(&[]);
        assert!(BoolFn::new(Expr::And(Vec::new())).eval(&empty));
        assert!(!BoolFn::new(Expr::Or(Vec::new())).eval(&empty));
        assert_eq!(BoolFn::new(Expr::Var(3)).arity(), 4);
        assert_eq!(Signature::from_bits(&[true, false, true]).width(), 64);
        assert!(Signature::from_bits(&[true, false, true]).bit(2));
    }

    #[test]
    fn prune_false_simplifies_and_compacts_surviving_vars() {
        // (v0 & !v1 & !v2) & v3 with v2 = false -> (v0 & !v1) & v3 -> vars [0, 1, 3]
        let expr = Expr::And(vec![
            Expr::And(vec![
                Expr::Var(0),
                Expr::Not(Box::new(Expr::Var(1))),
                Expr::Not(Box::new(Expr::Var(2))),
            ]),
            Expr::Var(3),
        ]);
        let f = BoolFn::new(expr);
        let falses: std::collections::BTreeSet<usize> = [2].into_iter().collect();
        let (pruned, kept) = f.prune_false(&falses).must("survives");
        assert_eq!(kept, vec![0, 1, 3]);
        for bits in 0..8u8 {
            let b0 = bits & 1 != 0;
            let b1 = bits & 2 != 0;
            let b3 = bits & 4 != 0;
            let orig = Signature::from_bits(&[b0, b1, false, b3]);
            let comp = Signature::from_bits(&[b0, b1, b3]);
            assert_eq!(f.eval(&orig), pruned.eval(&comp));
        }
        // If an implied var is false, expression collapses to None (constant false).
        let falses_all: std::collections::BTreeSet<usize> = [3].into_iter().collect();
        assert!(f.prune_false(&falses_all).is_none());
    }
}
