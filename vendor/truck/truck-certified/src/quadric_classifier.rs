//! Clean-room pure-rational Tu-Wang-Mourrain-Wang (2009) quadric intersection classifier.
//!
//! Reference:
//! - Tu, C., Wang, W., Mourrain, B., & Wang, J. (2009). Using signature sequences
//!   to classify intersection curves of two quadrics. *Computer Aided Geometric Design*,
//!   26(3), 317-335 (arXiv:cs/0701121).
//!
//! All pencil determinants, characteristic polynomials, Yun squarefree factorizations,
//! Sturm root isolations, Sylvester inertias, and determinant-divisor Segre symbols
//! execute strictly in exact arbitrary-precision rational arithmetic (`ExactRat`)
//! with zero floating-point rounding (N1), fixed evaluation order (N2), zero hash-map
//! nondeterminism (N3), and zero transcendental/square-root calls (N4).

use std::cmp::Ordering;

use crate::formal::exact::CertifiedSign;

// ---------------------------------------------------------------------------
// Exact arbitrary-precision integer & rational substrate (N1-N4)
// ---------------------------------------------------------------------------

/// Arbitrary-precision signed integer in little-endian base-`2^64` limbs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ExactInt {
    neg: bool,
    limbs: Vec<u64>,
}

impl ExactInt {
    #[inline]
    fn zero() -> Self {
        Self {
            neg: false,
            limbs: Vec::new(),
        }
    }

    #[inline]
    fn one() -> Self {
        Self {
            neg: false,
            limbs: vec![1],
        }
    }

    #[inline]
    fn from_u64(v: u64) -> Self {
        if v == 0 {
            Self::zero()
        } else {
            Self {
                neg: false,
                limbs: vec![v],
            }
        }
    }

    #[inline]
    fn from_i64(v: i64) -> Self {
        if v == 0 {
            Self::zero()
        } else {
            Self {
                neg: v < 0,
                limbs: vec![v.unsigned_abs()],
            }
        }
    }

    fn normalize(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        if self.limbs.is_empty() {
            self.neg = false;
        }
    }

    #[inline]
    fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    #[inline]
    fn is_one(&self) -> bool {
        !self.neg && self.limbs.len() == 1 && self.limbs[0] == 1
    }

    #[inline]
    fn sign(&self) -> CertifiedSign {
        if self.limbs.is_empty() {
            CertifiedSign::Zero
        } else if self.neg {
            CertifiedSign::Negative
        } else {
            CertifiedSign::Positive
        }
    }

    #[inline]
    fn neg(&self) -> Self {
        if self.is_zero() {
            Self::zero()
        } else {
            Self {
                neg: !self.neg,
                limbs: self.limbs.clone(),
            }
        }
    }

    #[inline]
    fn abs(&self) -> Self {
        Self {
            neg: false,
            limbs: self.limbs.clone(),
        }
    }

    fn cmp_abs_slices(a: &[u64], b: &[u64]) -> Ordering {
        match a.len().cmp(&b.len()) {
            Ordering::Equal => {
                for i in (0..a.len()).rev() {
                    match a[i].cmp(&b[i]) {
                        Ordering::Equal => {}
                        ord => return ord,
                    }
                }
                Ordering::Equal
            }
            ord => ord,
        }
    }

    fn add_abs_slices(a: &[u64], b: &[u64]) -> Vec<u64> {
        let len = a.len().max(b.len());
        let mut out = Vec::with_capacity(len + 1);
        let mut carry = 0u128;
        for i in 0..len {
            let av = a.get(i).copied().unwrap_or(0) as u128;
            let bv = b.get(i).copied().unwrap_or(0) as u128;
            let sum = av + bv + carry;
            out.push(sum as u64);
            carry = sum >> 64;
        }
        if carry != 0 {
            out.push(carry as u64);
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    // Precondition: |a| >= |b|.
    fn sub_abs_slices(a: &[u64], b: &[u64]) -> Vec<u64> {
        let mut out = Vec::with_capacity(a.len());
        let mut borrow = 0i128;
        for i in 0..a.len() {
            let av = a[i] as i128;
            let bv = b.get(i).copied().unwrap_or(0) as i128;
            let mut diff = av - bv - borrow;
            if diff < 0 {
                diff += 1i128 << 64;
                borrow = 1;
            } else {
                borrow = 0;
            }
            out.push(diff as u64);
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    fn mul_abs_slices(a: &[u64], b: &[u64]) -> Vec<u64> {
        if a.is_empty() || b.is_empty() {
            return Vec::new();
        }
        let mut out = vec![0u64; a.len() + b.len()];
        for i in 0..a.len() {
            let ai = a[i] as u128;
            let mut carry = 0u128;
            for j in 0..b.len() {
                let prod = ai * (b[j] as u128) + (out[i + j] as u128) + carry;
                out[i + j] = prod as u64;
                carry = prod >> 64;
            }
            out[i + b.len()] = carry as u64;
        }
        while out.last() == Some(&0) {
            out.pop();
        }
        out
    }

    fn add(&self, other: &Self) -> Self {
        if self.is_zero() {
            return other.clone();
        }
        if other.is_zero() {
            return self.clone();
        }
        if self.neg == other.neg {
            let mut out = Self {
                neg: self.neg,
                limbs: Self::add_abs_slices(&self.limbs, &other.limbs),
            };
            out.normalize();
            out
        } else {
            match Self::cmp_abs_slices(&self.limbs, &other.limbs) {
                Ordering::Equal => Self::zero(),
                Ordering::Greater => {
                    let mut out = Self {
                        neg: self.neg,
                        limbs: Self::sub_abs_slices(&self.limbs, &other.limbs),
                    };
                    out.normalize();
                    out
                }
                Ordering::Less => {
                    let mut out = Self {
                        neg: other.neg,
                        limbs: Self::sub_abs_slices(&other.limbs, &self.limbs),
                    };
                    out.normalize();
                    out
                }
            }
        }
    }

    fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut out = Self {
            neg: self.neg ^ other.neg,
            limbs: Self::mul_abs_slices(&self.limbs, &other.limbs),
        };
        out.normalize();
        out
    }

    fn shl_bits(&self, bits: usize) -> Self {
        if self.is_zero() || bits == 0 {
            return self.clone();
        }
        let limb_shift = bits / 64;
        let bit_shift = (bits % 64) as u32;
        let mut limbs = vec![0u64; limb_shift + self.limbs.len() + usize::from(bit_shift > 0)];
        if bit_shift == 0 {
            limbs[limb_shift..limb_shift + self.limbs.len()].copy_from_slice(&self.limbs);
        } else {
            let mut carry = 0u64;
            for (i, &w) in self.limbs.iter().enumerate() {
                limbs[limb_shift + i] = (w << bit_shift) | carry;
                carry = w >> (64 - bit_shift);
            }
            if carry != 0 {
                limbs[limb_shift + self.limbs.len()] = carry;
            }
        }
        let mut out = Self {
            neg: self.neg,
            limbs,
        };
        out.normalize();
        out
    }

    fn trailing_zeros_slices(a: &[u64]) -> usize {
        for (i, &w) in a.iter().enumerate() {
            if w != 0 {
                return i * 64 + w.trailing_zeros() as usize;
            }
        }
        0
    }

    fn shr_slices_in_place(a: &mut Vec<u64>, bits: usize) {
        if a.is_empty() || bits == 0 {
            return;
        }
        let limb_shift = bits / 64;
        if limb_shift >= a.len() {
            a.clear();
            return;
        }
        let bit_shift = (bits % 64) as u32;
        if limb_shift > 0 {
            a.drain(0..limb_shift);
        }
        if bit_shift > 0 {
            let len = a.len();
            for i in 0..len {
                let lo = a[i] >> bit_shift;
                let hi = if i + 1 < len {
                    a[i + 1] << (64 - bit_shift)
                } else {
                    0
                };
                a[i] = lo | hi;
            }
        }
        while a.last() == Some(&0) {
            a.pop();
        }
    }

    fn bit_len_slices(a: &[u64]) -> usize {
        if let Some(&top) = a.last() {
            (a.len() - 1) * 64 + (64 - top.leading_zeros() as usize)
        } else {
            0
        }
    }

    fn shl1_add_bit_in_place(a: &mut Vec<u64>, bit: u64) {
        let mut carry = bit & 1;
        for w in a.iter_mut() {
            let next_carry = *w >> 63;
            *w = (*w << 1) | carry;
            carry = next_carry;
        }
        if carry != 0 {
            a.push(carry);
        }
    }

    fn sub_abs_in_place(a: &mut Vec<u64>, b: &[u64]) {
        let mut borrow = 0i128;
        for i in 0..a.len() {
            let av = a[i] as i128;
            let bv = b.get(i).copied().unwrap_or(0) as i128;
            let mut diff = av - bv - borrow;
            if diff < 0 {
                diff += 1i128 << 64;
                borrow = 1;
            } else {
                borrow = 0;
            }
            a[i] = diff as u64;
        }
        while a.last() == Some(&0) {
            a.pop();
        }
    }

    fn div_rem_abs_slices(a: &[u64], b: &[u64]) -> (Vec<u64>, Vec<u64>) {
        if a.is_empty() || Self::cmp_abs_slices(a, b) == Ordering::Less {
            return (Vec::new(), a.to_vec());
        }
        if b.len() == 1 {
            let d = b[0] as u128;
            let mut q = vec![0u64; a.len()];
            let mut rem = 0u128;
            for i in (0..a.len()).rev() {
                let cur = (rem << 64) | (a[i] as u128);
                q[i] = (cur / d) as u64;
                rem = cur % d;
            }
            while q.last() == Some(&0) {
                q.pop();
            }
            let r = if rem == 0 {
                Vec::new()
            } else {
                vec![rem as u64]
            };
            return (q, r);
        }
        let nbits = Self::bit_len_slices(a);
        let mut q = vec![0u64; a.len()];
        let mut r: Vec<u64> = Vec::with_capacity(b.len() + 1);
        for bit_idx in (0..nbits).rev() {
            let limb = bit_idx / 64;
            let bit = (a[limb] >> (bit_idx % 64)) & 1;
            Self::shl1_add_bit_in_place(&mut r, bit);
            if Self::cmp_abs_slices(&r, b) != Ordering::Less {
                Self::sub_abs_in_place(&mut r, b);
                q[limb] |= 1u64 << (bit_idx % 64);
            }
        }
        while q.last() == Some(&0) {
            q.pop();
        }
        (q, r)
    }

    fn gcd_abs_slices(a_in: &[u64], b_in: &[u64]) -> Vec<u64> {
        if a_in.is_empty() {
            return b_in.to_vec();
        }
        if b_in.is_empty() {
            return a_in.to_vec();
        }
        let mut a = a_in.to_vec();
        let mut b = b_in.to_vec();
        let tz_a = Self::trailing_zeros_slices(&a);
        let tz_b = Self::trailing_zeros_slices(&b);
        let shift = tz_a.min(tz_b);
        Self::shr_slices_in_place(&mut a, tz_a);
        Self::shr_slices_in_place(&mut b, tz_b);
        loop {
            match Self::cmp_abs_slices(&a, &b) {
                Ordering::Equal => break,
                Ordering::Greater => std::mem::swap(&mut a, &mut b),
                Ordering::Less => {}
            }
            Self::sub_abs_in_place(&mut b, &a);
            if b.is_empty() {
                break;
            }
            let tz = Self::trailing_zeros_slices(&b);
            Self::shr_slices_in_place(&mut b, tz);
        }
        let out = Self {
            neg: false,
            limbs: a,
        };
        out.shl_bits(shift).limbs
    }

    fn gcd(&self, other: &Self) -> Self {
        let mut out = Self {
            neg: false,
            limbs: Self::gcd_abs_slices(&self.limbs, &other.limbs),
        };
        out.normalize();
        out
    }

    fn div_exact_abs(&self, divisor: &Self) -> Self {
        let (q, _) = Self::div_rem_abs_slices(&self.limbs, &divisor.limbs);
        let mut out = Self {
            neg: false,
            limbs: q,
        };
        out.normalize();
        out
    }
}

impl Ord for ExactInt {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.sign(), other.sign()) {
            (CertifiedSign::Negative, CertifiedSign::Zero | CertifiedSign::Positive) => {
                Ordering::Less
            }
            (CertifiedSign::Zero, CertifiedSign::Positive) => Ordering::Less,
            (CertifiedSign::Zero, CertifiedSign::Negative) => Ordering::Greater,
            (CertifiedSign::Positive, CertifiedSign::Zero | CertifiedSign::Negative) => {
                Ordering::Greater
            }
            (CertifiedSign::Zero, CertifiedSign::Zero) => Ordering::Equal,
            (CertifiedSign::Positive, CertifiedSign::Positive) => {
                Self::cmp_abs_slices(&self.limbs, &other.limbs)
            }
            (CertifiedSign::Negative, CertifiedSign::Negative) => {
                Self::cmp_abs_slices(&other.limbs, &self.limbs)
            }
        }
    }
}

impl PartialOrd for ExactInt {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Reduced exact rational number `num / den` (`den > 0`, `gcd(|num|, den) == 1`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ExactRat {
    num: ExactInt,
    den: ExactInt,
}

#[inline]
fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

impl ExactRat {
    #[inline]
    fn zero() -> Self {
        Self {
            num: ExactInt::zero(),
            den: ExactInt::one(),
        }
    }

    #[inline]
    fn one() -> Self {
        Self {
            num: ExactInt::one(),
            den: ExactInt::one(),
        }
    }

    #[inline]
    fn from_i64(v: i64) -> Self {
        Self {
            num: ExactInt::from_i64(v),
            den: ExactInt::one(),
        }
    }

    fn reduce(mut num: ExactInt, mut den: ExactInt) -> Option<Self> {
        if den.is_zero() {
            return None;
        }
        if num.is_zero() {
            return Some(Self::zero());
        }
        let neg = num.neg ^ den.neg;
        num.neg = false;
        den.neg = false;
        if num.limbs.len() == 1 && den.limbs.len() == 1 {
            let g = gcd_u64(num.limbs[0], den.limbs[0]);
            num.limbs[0] /= g;
            den.limbs[0] /= g;
        } else {
            let g = ExactInt::gcd_abs_slices(&num.limbs, &den.limbs);
            if !(g.len() == 1 && g[0] == 1) {
                num.limbs = ExactInt::div_rem_abs_slices(&num.limbs, &g).0;
                den.limbs = ExactInt::div_rem_abs_slices(&den.limbs, &g).0;
            }
        }
        num.neg = neg;
        num.normalize();
        den.normalize();
        Some(Self { num, den })
    }

    /// Lossless IEEE-754 `f64` -> `ExactRat` conversion (zero rounding, N1/N4).
    fn from_f64(x: f64) -> Option<Self> {
        if !x.is_finite() {
            return None;
        }
        if x == 0.0 {
            return Some(Self::zero());
        }
        let bits = x.to_bits();
        let neg = (bits >> 63) != 0;
        let exp_bits = ((bits >> 52) & 0x7ff) as i32;
        let frac = bits & ((1u64 << 52) - 1);
        let (mantissa, shift) = if exp_bits == 0 {
            (frac, -1074i32)
        } else {
            ((1u64 << 52) | frac, exp_bits - 1075i32)
        };
        let tz = mantissa.trailing_zeros() as i32;
        let m = mantissa >> (tz as u32);
        let s = shift + tz;
        let (mut num, den) = if s >= 0 {
            (ExactInt::from_u64(m).shl_bits(s as usize), ExactInt::one())
        } else {
            (
                ExactInt::from_u64(m),
                ExactInt::one().shl_bits((-s) as usize),
            )
        };
        num.neg = neg;
        num.normalize();
        Some(Self { num, den })
    }

    #[inline]
    fn is_zero(&self) -> bool {
        self.num.is_zero()
    }

    #[inline]
    fn sign(&self) -> CertifiedSign {
        self.num.sign()
    }

    #[inline]
    fn neg(&self) -> Self {
        Self {
            num: self.num.neg(),
            den: self.den.clone(),
        }
    }

    #[inline]
    fn abs(&self) -> Self {
        Self {
            num: self.num.abs(),
            den: self.den.clone(),
        }
    }

    fn add(&self, other: &Self) -> Self {
        if self.is_zero() {
            return other.clone();
        }
        if other.is_zero() {
            return self.clone();
        }
        if self.den == other.den {
            return Self::reduce(self.num.add(&other.num), self.den.clone())
                .unwrap_or_else(Self::zero);
        }
        let num = self.num.mul(&other.den).add(&other.num.mul(&self.den));
        let den = self.den.mul(&other.den);
        Self::reduce(num, den).unwrap_or_else(Self::zero)
    }

    fn sub(&self, other: &Self) -> Self {
        self.add(&other.neg())
    }

    fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        if self.den.is_one() && other.den.is_one() {
            return Self {
                num: self.num.mul(&other.num),
                den: ExactInt::one(),
            };
        }
        let g1 = self.num.gcd(&other.den);
        let g2 = other.num.gcd(&self.den);
        let a_num = if g1.is_one() {
            self.num.abs()
        } else {
            self.num.div_exact_abs(&g1)
        };
        let b_den = if g1.is_one() {
            other.den.clone()
        } else {
            other.den.div_exact_abs(&g1)
        };
        let b_num = if g2.is_one() {
            other.num.abs()
        } else {
            other.num.div_exact_abs(&g2)
        };
        let a_den = if g2.is_one() {
            self.den.clone()
        } else {
            self.den.div_exact_abs(&g2)
        };
        let mut num = a_num.mul(&b_num);
        num.neg = self.num.neg ^ other.num.neg;
        num.normalize();
        Self {
            num,
            den: a_den.mul(&b_den),
        }
    }

    fn div(&self, other: &Self) -> Option<Self> {
        if other.is_zero() {
            return None;
        }
        let mut inv_num = other.den.clone();
        inv_num.neg = other.num.neg;
        let inv_den = other.num.abs();
        let inv = Self {
            num: inv_num,
            den: inv_den,
        };
        Some(self.mul(&inv))
    }

    fn midpoint(&self, other: &Self) -> Self {
        let sum = self.add(other);
        let two = Self::from_i64(2);
        sum.div(&two).unwrap_or_else(Self::zero)
    }
}

impl Ord for ExactRat {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.sign(), other.sign()) {
            (CertifiedSign::Negative, CertifiedSign::Zero | CertifiedSign::Positive) => {
                Ordering::Less
            }
            (CertifiedSign::Zero, CertifiedSign::Positive) => Ordering::Less,
            (CertifiedSign::Zero, CertifiedSign::Negative) => Ordering::Greater,
            (CertifiedSign::Positive, CertifiedSign::Zero | CertifiedSign::Negative) => {
                Ordering::Greater
            }
            (CertifiedSign::Zero, CertifiedSign::Zero) => Ordering::Equal,
            _ => {
                if self.den == other.den {
                    self.num.cmp(&other.num)
                } else {
                    self.num.mul(&other.den).cmp(&other.num.mul(&self.den))
                }
            }
        }
    }
}

impl PartialOrd for ExactRat {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// ---------------------------------------------------------------------------
// Exact polynomials over Q[lambda]
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct PolyQ {
    /// Coefficients `c[i]` for `lambda^i`, trimmed so `c.last()` is nonzero.
    coeffs: Vec<ExactRat>,
}

impl PolyQ {
    fn zero() -> Self {
        Self { coeffs: Vec::new() }
    }

    fn one() -> Self {
        Self::constant(ExactRat::one())
    }

    fn constant(c: ExactRat) -> Self {
        if c.is_zero() {
            Self::zero()
        } else {
            Self { coeffs: vec![c] }
        }
    }

    fn linear(c0: ExactRat, c1: ExactRat) -> Self {
        let mut out = Self {
            coeffs: vec![c0, c1],
        };
        out.trim();
        out
    }

    fn from_coeffs(coeffs: Vec<ExactRat>) -> Self {
        let mut out = Self { coeffs };
        out.trim();
        out
    }

    fn trim(&mut self) {
        while self.coeffs.last().is_some_and(ExactRat::is_zero) {
            self.coeffs.pop();
        }
    }

    #[inline]
    fn is_zero(&self) -> bool {
        self.coeffs.is_empty()
    }

    #[inline]
    fn deg(&self) -> usize {
        self.coeffs.len().saturating_sub(1)
    }

    fn lead(&self) -> Option<&ExactRat> {
        self.coeffs.last()
    }

    fn eval(&self, x: &ExactRat) -> ExactRat {
        let mut acc = ExactRat::zero();
        for c in self.coeffs.iter().rev() {
            acc = acc.mul(x).add(c);
        }
        acc
    }

    fn add(&self, other: &Self) -> Self {
        let len = self.coeffs.len().max(other.coeffs.len());
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let a = self.coeffs.get(i);
            let b = other.coeffs.get(i);
            let sum = match (a, b) {
                (Some(x), Some(y)) => x.add(y),
                (Some(x), None) => x.clone(),
                (None, Some(y)) => y.clone(),
                (None, None) => ExactRat::zero(),
            };
            out.push(sum);
        }
        Self::from_coeffs(out)
    }

    fn sub(&self, other: &Self) -> Self {
        self.add(&other.neg())
    }

    fn neg(&self) -> Self {
        Self {
            coeffs: self.coeffs.iter().map(ExactRat::neg).collect(),
        }
    }

    fn scale(&self, s: &ExactRat) -> Self {
        if s.is_zero() || self.is_zero() {
            return Self::zero();
        }
        Self::from_coeffs(self.coeffs.iter().map(|c| c.mul(s)).collect())
    }

    fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut out = vec![ExactRat::zero(); self.coeffs.len() + other.coeffs.len() - 1];
        for (i, a) in self.coeffs.iter().enumerate() {
            if a.is_zero() {
                continue;
            }
            for (j, b) in other.coeffs.iter().enumerate() {
                if b.is_zero() {
                    continue;
                }
                out[i + j] = out[i + j].add(&a.mul(b));
            }
        }
        Self::from_coeffs(out)
    }

    fn derivative(&self) -> Self {
        if self.coeffs.len() <= 1 {
            return Self::zero();
        }
        let mut out = Vec::with_capacity(self.coeffs.len() - 1);
        for i in 1..self.coeffs.len() {
            out.push(self.coeffs[i].mul(&ExactRat::from_i64(i as i64)));
        }
        Self::from_coeffs(out)
    }

    fn monic(&self) -> Self {
        let Some(lead) = self.lead() else {
            return Self::zero();
        };
        if let Some(inv) = ExactRat::one().div(lead) {
            self.scale(&inv)
        } else {
            Self::zero()
        }
    }

    /// Divides `self` by a positive rational content so all coefficients are coprime
    /// integers, strictly preserving `sign(P(x))` for every `x`.
    fn primitive_sign_preserving(&self) -> Self {
        if self.is_zero() {
            return Self::zero();
        }
        let mut lcm_den = ExactInt::one();
        for c in &self.coeffs {
            if !c.is_zero() {
                let g = lcm_den.gcd(&c.den);
                lcm_den = lcm_den.div_exact_abs(&g).mul(&c.den);
            }
        }
        let mut ints = Vec::with_capacity(self.coeffs.len());
        let mut content = ExactInt::zero();
        for c in &self.coeffs {
            if c.is_zero() {
                ints.push(ExactInt::zero());
            } else {
                let scaled = c.num.mul(&lcm_den.div_exact_abs(&c.den));
                content = if content.is_zero() {
                    scaled.abs()
                } else {
                    content.gcd(&scaled)
                };
                ints.push(scaled);
            }
        }
        if content.is_zero() {
            return Self::zero();
        }
        let coeffs = ints
            .into_iter()
            .map(|n| {
                if n.is_zero() {
                    ExactRat::zero()
                } else {
                    let mut q = n.div_exact_abs(&content);
                    q.neg = n.neg;
                    q.normalize();
                    ExactRat {
                        num: q,
                        den: ExactInt::one(),
                    }
                }
            })
            .collect();
        Self::from_coeffs(coeffs)
    }

    fn div_rem(&self, divisor: &Self) -> Option<(Self, Self)> {
        let d_lead = divisor.lead()?;
        if self.is_zero() {
            return Some((Self::zero(), Self::zero()));
        }
        let d_deg = divisor.deg();
        if self.deg() < d_deg {
            return Some((Self::zero(), self.clone()));
        }
        let mut rem = self.coeffs.clone();
        let mut q = vec![ExactRat::zero(); self.deg() - d_deg + 1];
        for k in (d_deg..self.coeffs.len()).rev() {
            let factor = rem[k].div(d_lead)?;
            if factor.is_zero() {
                continue;
            }
            let q_idx = k - d_deg;
            q[q_idx] = factor.clone();
            for j in 0..=d_deg {
                let prod = factor.mul(&divisor.coeffs[j]);
                rem[q_idx + j] = rem[q_idx + j].sub(&prod);
            }
        }
        Some((Self::from_coeffs(q), Self::from_coeffs(rem)))
    }

    fn exact_div(&self, divisor: &Self) -> Option<Self> {
        let (q, r) = self.div_rem(divisor)?;
        if r.is_zero() {
            Some(q)
        } else {
            None
        }
    }

    fn gcd(&self, other: &Self) -> Self {
        if self.is_zero() {
            return other.monic();
        }
        if other.is_zero() {
            return self.monic();
        }
        let mut a = self.primitive_sign_preserving();
        let mut b = other.primitive_sign_preserving();
        while !b.is_zero() {
            let Some((_, rem)) = a.div_rem(&b) else {
                break;
            };
            a = b;
            b = rem.primitive_sign_preserving();
        }
        a.monic()
    }
}

// ---------------------------------------------------------------------------
// Public Classification Types (Spec §5)
// ---------------------------------------------------------------------------

/// Symmetric 4x4 homogeneous quadric surface `X^T A X = 0` over exact rationals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuadricSurface {
    matrix: [[ExactRat; 4]; 4],
}

/// Complete real Segre symbol for a regular 4x4 symmetric quadric pencil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegreSymbol {
    /// `[1,1,1,1]` — four simple eigenvalues.
    Simple4,
    /// `[2,1,1]` — one double eigenvalue (geom. mult. 1) + two simple.
    Node211,
    /// `[3,1]` — one triple eigenvalue (geom. mult. 1) + one simple.
    Cusp31,
    /// `[2,2]` — two double eigenvalues (geom. mult. 1 each).
    TwistedCubicSecant22,
    /// `[4]` — one quadruple eigenvalue (geom. mult. 1).
    TwistedCubicTangent4,
    /// `[(1,1),1,1]` — one double eigenvalue (geom. mult. 2) + two simple.
    PlanePairSecant,
    /// `[(2,1),1]` — one triple eigenvalue (geom. mult. 2) + one simple.
    PlanePairTangent,
    /// `[(1,1),2]` — one double (geom. mult. 2) + one double (geom. mult. 1).
    PlanePairCone,
    /// `[(1,1),(1,1)]` — two double eigenvalues (geom. mult. 2 each).
    TwoPlanePairs,
    /// `[(1,1,1),1]` — one triple eigenvalue (geom. mult. 3) + one simple.
    DoublePlaneSimple,
    /// `[(2,2)]` — one quadruple eigenvalue (geom. mult. 2, blocks 2+2).
    Quad22,
    /// `[(3,1)]` — one quadruple eigenvalue (geom. mult. 2, blocks 3+1).
    Quad31,
    /// `[(2,1,1)]` — one quadruple eigenvalue (geom. mult. 3, blocks 2+1+1).
    Quad211,
    /// Singular pencil (`det(lambda*A - mu*B) === 0` identically).
    Singular,
}

/// Sylvester inertia `(n_pos, n_neg, n_zero)` of a symmetric rational matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inertia {
    /// Number of strictly positive eigenvalues.
    pub pos: u8,
    /// Number of strictly negative eigenvalues.
    pub neg: u8,
    /// Nullity (dimension of kernel).
    pub zero: u8,
}

impl Inertia {
    /// TWM index `min(pos, neg)`.
    pub const fn index(self) -> u8 {
        if self.pos < self.neg {
            self.pos
        } else {
            self.neg
        }
    }
}

/// Singularity type for `[2,1,1]` nodal quartics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// Transverse figure-8 self-crossing node (`Ind = 2 -> 1 -> 2`).
    Crunode,
    /// Isolated acnode point together with a separate oval branch.
    AcnodePlusOval,
}

/// Contact type for reducible two-conic intersections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConicContact {
    /// Two distinct conics crossing at 2 real points (e.g. Steinmetz).
    Secant,
    /// Two conics tangent at 1 point.
    Tangent,
    /// Coincident double conic (e.g. equal-radius sphere inside cylinder).
    DoubleConic,
    /// Real plane pair cutting disjoint or non-intersecting real conics.
    DisjointReal,
}

/// Line incidence type for twisted cubic + line intersections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineIncidence {
    /// Twisted cubic + real bisecant line (`[2,2]`).
    Bisecant,
    /// Twisted cubic + tangent line (`[4]`).
    Tangent,
    /// Complex conjugate double roots (no real twisted cubic / disjoint).
    ComplexPair,
}

/// Classification of singular pencils (`det(lambda*A - mu*B) === 0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingularPencilKind {
    /// Scalar multiples of the same quadric surface.
    Identical,
    /// Parallel-axis cylinders reduced rationally to 2D circle-circle relations.
    ParallelCylinders(ParallelCircleRelation),
    /// Shared plane or common vertex/axis singular pencil.
    SharedComponent,
}

/// Exact rational classification of two parallel cylinders in perpendicular projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParallelCircleRelation {
    /// Equal axis and equal radius (`d == 0`, `r1 == r2`).
    CoaxialEqual,
    /// Equal or parallel axes, one strictly inside the other without touching.
    ContainedDisjoint,
    /// Internally tangent along one generator line (`d == |r1 - r2| > 0`).
    InternallyTangent,
    /// Cross transversely along two distinct generator lines (`|r1 - r2| < d < r1 + r2`).
    TwoGenerators,
    /// Externally tangent along one generator line (`d == r1 + r2`).
    ExternallyTangent,
    /// Strictly outside each other (`d > r1 + r2`).
    Disjoint,
}

/// Exact topological and algebraic morphology of the real quadric intersection curve (QSIC).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QsicMorphology {
    /// Empty real intersection (`Ind == 0` on some regular pencil member).
    Empty,
    /// Single isolated real tangency point (acnode with no curve branch).
    SinglePoint,
    /// Finite set of isolated real points (e.g., 2 or 4 points).
    FinitePoints(u8),
    /// Smooth degree-4 space curve with `components` (`1` or `2`) real connected loops.
    SmoothQuartic {
        /// Number of real connected components (`1` or `2`).
        components: u8,
    },
    /// Nodal degree-4 curve (`[2,1,1]`).
    NodalQuartic {
        /// Whether the node is a transverse figure-8 crunode or acnode + oval.
        node_kind: NodeKind,
    },
    /// Cuspidal degree-4 curve (`[3,1]`).
    CuspidalQuartic,
    /// Reducible twisted cubic union a line (`[2,2]` or `[4]`).
    TwistedCubicAndLine {
        /// Incidence of the line with the twisted cubic.
        line_incidence: LineIncidence,
    },
    /// Reducible pair of conics (`[(1,1),1,1]`, `[(2,1),1]`, `[(1,1,1),1]`).
    TwoConics {
        /// Contact geometry of the two conics.
        contact: ConicContact,
    },
    /// Reducible conic union two lines (`[(1,1),2]`).
    ConicAndTwoLines,
    /// Reducible union of lines (`[(1,1),(1,1)]`, `[(2,2)]`, `[(3,1)]`, `[(2,1,1)]`).
    LinesConfiguration,
    /// Singular pencil (`det(lambda*A - mu*B) === 0` identically).
    SingularPencil(SingularPencilKind),
}

/// Complete certified output of the TWM quadric pencil classifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuadricClassification {
    /// Segre symbol of the pencil.
    pub segre: SegreSymbol,
    /// Algebraic multiplicities of the isolated real roots (in ascending order).
    pub real_root_multiplicities: Vec<u8>,
    /// Inertia at each sample point `q_0..q_r` between real roots.
    pub interval_inertias: Vec<Inertia>,
    /// Inertia at each isolated real root `lambda_1..lambda_r`.
    pub root_inertias: Vec<Inertia>,
    /// Final exact QSIC morphology.
    pub morphology: QsicMorphology,
}

/// Exact rational classification of a plane intersecting a quadric surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaneQuadricRelation {
    /// Plane and quadric have no real intersection points in `R^3`.
    Empty,
    /// Plane touches the quadric at a single isolated real point (e.g. sphere tangency).
    SinglePoint,
    /// Plane is tangent to a cylinder or cone along a single ruling line.
    TangentLine,
    /// Plane cuts a cylinder, cone, or hyperbolic quadric in two real lines.
    TwoLines,
    /// Plane cuts the quadric in a non-degenerate real conic (circle, ellipse, parabola, hyperbola).
    Conic,
    /// Plane lies wholly inside a degenerate quadric.
    CoincidentPlane,
}

// ---------------------------------------------------------------------------
// QuadricSurface constructors (N4 rational-only)
// ---------------------------------------------------------------------------

impl QuadricSurface {
    /// Constructs a quadric from a symmetric 4x4 `f64` matrix (`None` if non-finite or asymmetric).
    pub fn from_f64_matrix(matrix: [[f64; 4]; 4]) -> Option<Self> {
        let mut rats = std::array::from_fn(|_| std::array::from_fn(|_| ExactRat::zero()));
        for i in 0..4 {
            for j in 0..4 {
                if !matrix[i][j].is_finite() || matrix[i][j] != matrix[j][i] {
                    return None;
                }
                rats[i][j] = ExactRat::from_f64(matrix[i][j])?;
            }
        }
        Some(Self { matrix: rats })
    }

    /// Constructs an exact sphere (`None` if non-finite or `radius <= 0.0`).
    pub fn sphere(center: [f64; 3], radius: f64) -> Option<Self> {
        if !radius.is_finite() || radius <= 0.0 {
            return None;
        }
        let cx = ExactRat::from_f64(center[0])?;
        let cy = ExactRat::from_f64(center[1])?;
        let cz = ExactRat::from_f64(center[2])?;
        let r = ExactRat::from_f64(radius)?;
        let c2 = cx.mul(&cx).add(&cy.mul(&cy)).add(&cz.mul(&cz));
        let d0 = c2.sub(&r.mul(&r));
        let one = ExactRat::one();
        let zero = ExactRat::zero();
        Some(Self {
            matrix: [
                [one.clone(), zero.clone(), zero.clone(), cx.neg()],
                [zero.clone(), one.clone(), zero.clone(), cy.neg()],
                [zero.clone(), zero, one, cz.neg()],
                [cx.neg(), cy.neg(), cz.neg(), d0],
            ],
        })
    }

    /// Constructs an exact circular cylinder without normalizing `axis` (N4).
    /// Returns `None` if non-finite, `axis == 0`, or `radius <= 0.0`.
    pub fn cylinder(origin: [f64; 3], axis: [f64; 3], radius: f64) -> Option<Self> {
        if !radius.is_finite() || radius <= 0.0 {
            return None;
        }
        let p0 = [
            ExactRat::from_f64(origin[0])?,
            ExactRat::from_f64(origin[1])?,
            ExactRat::from_f64(origin[2])?,
        ];
        let a = [
            ExactRat::from_f64(axis[0])?,
            ExactRat::from_f64(axis[1])?,
            ExactRat::from_f64(axis[2])?,
        ];
        let r = ExactRat::from_f64(radius)?;
        let s = a[0].mul(&a[0]).add(&a[1].mul(&a[1])).add(&a[2].mul(&a[2]));
        if s.is_zero() {
            return None;
        }
        let mut a3 = std::array::from_fn(|_| std::array::from_fn(|_| ExactRat::zero()));
        for i in 0..3 {
            for j in 0..3 {
                let diag = if i == j { s.clone() } else { ExactRat::zero() };
                a3[i][j] = diag.sub(&a[i].mul(&a[j]));
            }
        }
        let a3_p0 = mat3_vec(&a3, &p0);
        let b = [a3_p0[0].neg(), a3_p0[1].neg(), a3_p0[2].neg()];
        let d0 = dot3(&p0, &a3_p0).sub(&r.mul(&r).mul(&s));
        Some(Self::from_blocks(a3, b, d0))
    }

    /// Constructs an exact circular cone from `apex`, unnormalized `axis`, and
    /// algebraic `slope = r / |h|` (zero `atan`/`tan`/`sqrt`, N4).
    pub fn cone_with_slope(apex: [f64; 3], axis: [f64; 3], slope: f64) -> Option<Self> {
        if !slope.is_finite() || slope <= 0.0 {
            return None;
        }
        let v = [
            ExactRat::from_f64(apex[0])?,
            ExactRat::from_f64(apex[1])?,
            ExactRat::from_f64(apex[2])?,
        ];
        let a = [
            ExactRat::from_f64(axis[0])?,
            ExactRat::from_f64(axis[1])?,
            ExactRat::from_f64(axis[2])?,
        ];
        let k = ExactRat::from_f64(slope)?;
        let s = a[0].mul(&a[0]).add(&a[1].mul(&a[1])).add(&a[2].mul(&a[2]));
        if s.is_zero() {
            return None;
        }
        let one_plus_k2 = ExactRat::one().add(&k.mul(&k));
        let mut a3 = std::array::from_fn(|_| std::array::from_fn(|_| ExactRat::zero()));
        for i in 0..3 {
            for j in 0..3 {
                let diag = if i == j { s.clone() } else { ExactRat::zero() };
                a3[i][j] = one_plus_k2.mul(&a[i]).mul(&a[j]).sub(&diag);
            }
        }
        let a3_v = mat3_vec(&a3, &v);
        let b = [a3_v[0].neg(), a3_v[1].neg(), a3_v[2].neg()];
        let d0 = dot3(&v, &a3_v);
        Some(Self::from_blocks(a3, b, d0))
    }

    /// Constructs a degenerate plane pair `h1 * h2 = 0` (`h = [nx, ny, nz, d]`).
    pub fn plane_pair(h1: [f64; 4], h2: [f64; 4]) -> Option<Self> {
        let mut r1 = [
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
        ];
        let mut r2 = [
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
        ];
        for i in 0..4 {
            r1[i] = ExactRat::from_f64(h1[i])?;
            r2[i] = ExactRat::from_f64(h2[i])?;
        }
        if r1.iter().all(ExactRat::is_zero) || r2.iter().all(ExactRat::is_zero) {
            return None;
        }
        let mut matrix = std::array::from_fn(|_| std::array::from_fn(|_| ExactRat::zero()));
        for i in 0..4 {
            for j in 0..4 {
                matrix[i][j] = r1[i].mul(&r2[j]).add(&r2[i].mul(&r1[j]));
            }
        }
        Some(Self { matrix })
    }

    fn from_blocks(a3: [[ExactRat; 3]; 3], b: [ExactRat; 3], d0: ExactRat) -> Self {
        let mut matrix = std::array::from_fn(|_| std::array::from_fn(|_| ExactRat::zero()));
        for i in 0..3 {
            for j in 0..3 {
                matrix[i][j] = a3[i][j].clone();
            }
            matrix[i][3] = b[i].clone();
            matrix[3][i] = b[i].clone();
        }
        matrix[3][3] = d0;
        Self { matrix }
    }
}

fn mat3_vec(a: &[[ExactRat; 3]; 3], v: &[ExactRat; 3]) -> [ExactRat; 3] {
    [
        a[0][0]
            .mul(&v[0])
            .add(&a[0][1].mul(&v[1]))
            .add(&a[0][2].mul(&v[2])),
        a[1][0]
            .mul(&v[0])
            .add(&a[1][1].mul(&v[1]))
            .add(&a[1][2].mul(&v[2])),
        a[2][0]
            .mul(&v[0])
            .add(&a[2][1].mul(&v[1]))
            .add(&a[2][2].mul(&v[2])),
    ]
}

fn dot3(u: &[ExactRat; 3], v: &[ExactRat; 3]) -> ExactRat {
    u[0].mul(&v[0]).add(&u[1].mul(&v[1])).add(&u[2].mul(&v[2]))
}

// ---------------------------------------------------------------------------
// Exact 4x4 & 3x3 linear algebra, minors, inertia, kernel (N1-N4)
// ---------------------------------------------------------------------------

type RatMat4 = [[ExactRat; 4]; 4];
type PolyMat4 = [[PolyQ; 4]; 4];

fn eval_pencil(a: &RatMat4, b: &RatMat4, lambda: &ExactRat) -> RatMat4 {
    std::array::from_fn(|i| std::array::from_fn(|j| lambda.mul(&a[i][j]).sub(&b[i][j])))
}

fn pencil_poly_matrix(a: &RatMat4, b: &RatMat4) -> PolyMat4 {
    std::array::from_fn(|i| std::array::from_fn(|j| PolyQ::linear(b[i][j].neg(), a[i][j].clone())))
}

fn det2_poly(m: &PolyMat4, r0: usize, r1: usize, c0: usize, c1: usize) -> PolyQ {
    m[r0][c0].mul(&m[r1][c1]).sub(&m[r0][c1].mul(&m[r1][c0]))
}

fn det3_poly(m: &PolyMat4, rows: [usize; 3], cols: [usize; 3]) -> PolyQ {
    let t0 = m[rows[0]][cols[0]].mul(&det2_poly(m, rows[1], rows[2], cols[1], cols[2]));
    let t1 = m[rows[0]][cols[1]].mul(&det2_poly(m, rows[1], rows[2], cols[0], cols[2]));
    let t2 = m[rows[0]][cols[2]].mul(&det2_poly(m, rows[1], rows[2], cols[0], cols[1]));
    t0.sub(&t1).add(&t2)
}

fn det4_poly(m: &PolyMat4) -> PolyQ {
    const PAIRS: [(usize, usize, usize, usize, bool); 6] = [
        (0, 1, 2, 3, true),
        (0, 2, 1, 3, false),
        (0, 3, 1, 2, true),
        (1, 2, 0, 3, true),
        (1, 3, 0, 2, false),
        (2, 3, 0, 1, true),
    ];
    let mut acc = PolyQ::zero();
    for (c0, c1, d0, d1, pos) in PAIRS {
        let top = det2_poly(m, 0, 1, c0, c1);
        let bot = det2_poly(m, 2, 3, d0, d1);
        let prod = top.mul(&bot);
        if pos {
            acc = acc.add(&prod);
        } else {
            acc = acc.sub(&prod);
        }
    }
    acc
}

fn det2_rat(a: &ExactRat, b: &ExactRat, c: &ExactRat, d: &ExactRat) -> ExactRat {
    a.mul(d).sub(&b.mul(c))
}

fn rational_inertia_4x4(mut m: RatMat4) -> Inertia {
    let mut pos = 0u8;
    let mut neg = 0u8;
    let mut k = 0usize;
    while k < 4 {
        let mut pivot_diag = None;
        for i in k..4 {
            if !m[i][i].is_zero() {
                pivot_diag = Some(i);
                break;
            }
        }
        if let Some(p) = pivot_diag {
            if p != k {
                m.swap(k, p);
                for row in 0..4 {
                    m[row].swap(k, p);
                }
            }
            let d = m[k][k].clone();
            match d.sign() {
                CertifiedSign::Positive => pos += 1,
                CertifiedSign::Negative => neg += 1,
                CertifiedSign::Zero => {}
            }
            for j in (k + 1)..4 {
                if m[j][k].is_zero() {
                    continue;
                }
                let factor = m[j][k].div(&d).unwrap_or_else(ExactRat::zero);
                for l in j..4 {
                    let delta = factor.mul(&m[k][l]);
                    let val = m[j][l].sub(&delta);
                    m[j][l] = val.clone();
                    m[l][j] = val;
                }
            }
            k += 1;
        } else {
            let mut off_pair = None;
            'outer: for i in k..4 {
                for j in (i + 1)..4 {
                    if !m[i][j].is_zero() {
                        off_pair = Some((i, j));
                        break 'outer;
                    }
                }
            }
            let Some((pi, pj)) = off_pair else {
                let zero = (4 - k) as u8;
                return Inertia { pos, neg, zero };
            };
            if pi != k {
                m.swap(k, pi);
                for row in 0..4 {
                    m[row].swap(k, pi);
                }
            }
            if pj != k + 1 {
                m.swap(k + 1, pj);
                for row in 0..4 {
                    m[row].swap(k + 1, pj);
                }
            }
            let b = m[k][k + 1].clone();
            pos += 1;
            neg += 1;
            for j in (k + 2)..4 {
                for l in j..4 {
                    let num = m[j][k].mul(&m[l][k + 1]).add(&m[j][k + 1].mul(&m[l][k]));
                    let delta = num.div(&b).unwrap_or_else(ExactRat::zero);
                    let val = m[j][l].sub(&delta);
                    m[j][l] = val.clone();
                    m[l][j] = val;
                }
            }
            k += 2;
        }
    }
    Inertia { pos, neg, zero: 0 }
}

fn rational_inertia_3x3(mut m: [[ExactRat; 3]; 3]) -> Inertia {
    let mut pos = 0u8;
    let mut neg = 0u8;
    let mut k = 0usize;
    while k < 3 {
        let mut pivot_diag = None;
        for i in k..3 {
            if !m[i][i].is_zero() {
                pivot_diag = Some(i);
                break;
            }
        }
        if let Some(p) = pivot_diag {
            if p != k {
                m.swap(k, p);
                for row in 0..3 {
                    m[row].swap(k, p);
                }
            }
            let d = m[k][k].clone();
            match d.sign() {
                CertifiedSign::Positive => pos += 1,
                CertifiedSign::Negative => neg += 1,
                CertifiedSign::Zero => {}
            }
            for j in (k + 1)..3 {
                if m[j][k].is_zero() {
                    continue;
                }
                let factor = m[j][k].div(&d).unwrap_or_else(ExactRat::zero);
                for l in j..3 {
                    let delta = factor.mul(&m[k][l]);
                    let val = m[j][l].sub(&delta);
                    m[j][l] = val.clone();
                    m[l][j] = val;
                }
            }
            k += 1;
        } else {
            let mut off_pair = None;
            'outer: for i in k..3 {
                for j in (i + 1)..3 {
                    if !m[i][j].is_zero() {
                        off_pair = Some((i, j));
                        break 'outer;
                    }
                }
            }
            let Some((pi, pj)) = off_pair else {
                let zero = (3 - k) as u8;
                return Inertia { pos, neg, zero };
            };
            if pi != k {
                m.swap(k, pi);
                for row in 0..3 {
                    m[row].swap(k, pi);
                }
            }
            if pj != k + 1 {
                m.swap(k + 1, pj);
                for row in 0..3 {
                    m[row].swap(k + 1, pj);
                }
            }
            let b = m[k][k + 1].clone();
            pos += 1;
            neg += 1;
            for j in (k + 2)..3 {
                for l in j..3 {
                    let num = m[j][k].mul(&m[l][k + 1]).add(&m[j][k + 1].mul(&m[l][k]));
                    let delta = num.div(&b).unwrap_or_else(ExactRat::zero);
                    let val = m[j][l].sub(&delta);
                    m[j][l] = val.clone();
                    m[l][j] = val;
                }
            }
            k += 2;
        }
    }
    Inertia { pos, neg, zero: 0 }
}

/// Exact RREF nullspace basis of a 4x4 rational matrix.
fn rational_kernel_4x4(m_in: &RatMat4) -> Vec<[ExactRat; 4]> {
    let mut m = m_in.clone();
    let mut pivot_cols = [None; 4];
    let mut row = 0usize;
    for col in 0..4 {
        let mut piv = None;
        for r in row..4 {
            if !m[r][col].is_zero() {
                piv = Some(r);
                break;
            }
        }
        let Some(p) = piv else {
            continue;
        };
        m.swap(row, p);
        let inv = ExactRat::one()
            .div(&m[row][col])
            .unwrap_or_else(ExactRat::zero);
        for c in col..4 {
            m[row][c] = m[row][c].mul(&inv);
        }
        for r in 0..4 {
            if r == row || m[r][col].is_zero() {
                continue;
            }
            let factor = m[r][col].clone();
            for c in col..4 {
                let delta = factor.mul(&m[row][c]);
                m[r][c] = m[r][c].sub(&delta);
            }
        }
        pivot_cols[row] = Some(col);
        row += 1;
        if row == 4 {
            break;
        }
    }

    let mut is_pivot = [false; 4];
    for c in pivot_cols.iter().flatten() {
        is_pivot[*c] = true;
    }
    let mut basis = Vec::new();
    for free_col in 0..4 {
        if is_pivot[free_col] {
            continue;
        }
        let mut v = [
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
        ];
        v[free_col] = ExactRat::one();
        for (r, pc) in pivot_cols.iter().enumerate() {
            if let Some(c) = pc {
                v[*c] = m[r][free_col].neg();
            }
        }
        basis.push(v);
    }
    basis
}

fn rational_kernel_3x3(m_in: &[[ExactRat; 3]; 3]) -> Vec<[ExactRat; 3]> {
    let mut m = m_in.clone();
    let mut pivot_cols = [None; 3];
    let mut row = 0usize;
    for col in 0..3 {
        let mut piv = None;
        for r in row..3 {
            if !m[r][col].is_zero() {
                piv = Some(r);
                break;
            }
        }
        let Some(p) = piv else {
            continue;
        };
        m.swap(row, p);
        let inv = ExactRat::one()
            .div(&m[row][col])
            .unwrap_or_else(ExactRat::zero);
        for c in col..3 {
            m[row][c] = m[row][c].mul(&inv);
        }
        for r in 0..3 {
            if r == row || m[r][col].is_zero() {
                continue;
            }
            let factor = m[r][col].clone();
            for c in col..3 {
                let delta = factor.mul(&m[row][c]);
                m[r][c] = m[r][c].sub(&delta);
            }
        }
        pivot_cols[row] = Some(col);
        row += 1;
        if row == 3 {
            break;
        }
    }

    let mut is_pivot = [false; 3];
    for c in pivot_cols.iter().flatten() {
        is_pivot[*c] = true;
    }
    let mut basis = Vec::new();
    for free_col in 0..3 {
        if is_pivot[free_col] {
            continue;
        }
        let mut v = [ExactRat::zero(), ExactRat::zero(), ExactRat::zero()];
        v[free_col] = ExactRat::one();
        for (r, pc) in pivot_cols.iter().enumerate() {
            if let Some(c) = pc {
                v[*c] = m[r][free_col].neg();
            }
        }
        basis.push(v);
    }
    basis
}

fn quad_eval_4(m: &RatMat4, u: &[ExactRat; 4], v: &[ExactRat; 4]) -> ExactRat {
    let mut acc = ExactRat::zero();
    for i in 0..4 {
        for j in 0..4 {
            if !m[i][j].is_zero() {
                acc = acc.add(&u[i].mul(&m[i][j]).mul(&v[j]));
            }
        }
    }
    acc
}

// ---------------------------------------------------------------------------
// Step 3: Yun's squarefree decomposition & Sturm root isolation
// ---------------------------------------------------------------------------

fn yun_squarefree(f: &PolyQ) -> [PolyQ; 4] {
    let fm = f.monic();
    let fp = fm.derivative();
    let g = fm.gcd(&fp);
    if g.deg() == 0 {
        return [fm, PolyQ::one(), PolyQ::one(), PolyQ::one()];
    }
    let mut w = fm.exact_div(&g).unwrap_or_else(PolyQ::one);
    let mut y = fp.exact_div(&g).unwrap_or_else(PolyQ::zero);
    let mut z = y.sub(&w.derivative());
    let mut factors = [PolyQ::one(), PolyQ::one(), PolyQ::one(), PolyQ::one()];
    for slot in &mut factors {
        if z.is_zero() {
            *slot = w.monic();
            break;
        }
        let a = w.gcd(&z);
        *slot = a.clone();
        w = w.exact_div(&a).unwrap_or_else(PolyQ::one);
        y = z.exact_div(&a).unwrap_or_else(PolyQ::zero);
        z = y.sub(&w.derivative());
    }
    factors
}

fn sturm_sequence(p: &PolyQ) -> Vec<PolyQ> {
    let s0 = p.primitive_sign_preserving();
    if s0.is_zero() {
        return Vec::new();
    }
    if s0.deg() == 0 {
        return vec![s0];
    }
    let s1 = s0.derivative().primitive_sign_preserving();
    let mut seq = vec![s0, s1];
    while let Some(last) = seq.last() {
        if last.deg() == 0 {
            break;
        }
        let prev = &seq[seq.len() - 2];
        let Some((_, rem)) = prev.div_rem(last) else {
            break;
        };
        if rem.is_zero() {
            break;
        }
        seq.push(rem.neg().primitive_sign_preserving());
    }
    seq
}

fn sign_variations(seq: &[PolyQ], x: &ExactRat) -> usize {
    let mut prev: Option<CertifiedSign> = None;
    let mut count = 0usize;
    for p in seq {
        let s = p.eval(x).sign();
        if s == CertifiedSign::Zero {
            continue;
        }
        if let Some(ps) = prev {
            if ps != s {
                count += 1;
            }
        }
        prev = Some(s);
    }
    count
}

fn cauchy_root_bound(p: &PolyQ) -> ExactRat {
    let Some(lead) = p.lead() else {
        return ExactRat::one();
    };
    let mut max_ratio = ExactRat::zero();
    for c in &p.coeffs[..p.coeffs.len().saturating_sub(1)] {
        if let Some(q) = c.div(lead) {
            let abs_q = q.abs();
            if abs_q > max_ratio {
                max_ratio = abs_q;
            }
        }
    }
    ExactRat::one().add(&max_ratio)
}

#[derive(Debug, Clone)]
enum IsolatedRootKind {
    Rational(ExactRat),
    Irrational {
        lo: ExactRat,
        hi: ExactRat,
        factor: PolyQ,
        sturm: Vec<PolyQ>,
    },
}

#[derive(Debug, Clone)]
struct IsolatedRoot {
    kind: IsolatedRootKind,
    multiplicity: u8,
}

impl IsolatedRoot {
    fn left_bound(&self) -> &ExactRat {
        match &self.kind {
            IsolatedRootKind::Rational(r) => r,
            IsolatedRootKind::Irrational { lo, .. } => lo,
        }
    }

    fn right_bound(&self) -> &ExactRat {
        match &self.kind {
            IsolatedRootKind::Rational(r) => r,
            IsolatedRootKind::Irrational { hi, .. } => hi,
        }
    }

    fn bisect_once(&mut self) {
        let IsolatedRootKind::Irrational {
            lo,
            hi,
            factor,
            sturm,
        } = &mut self.kind
        else {
            return;
        };
        let mid = lo.midpoint(hi);
        if factor.eval(&mid).is_zero() {
            self.kind = IsolatedRootKind::Rational(mid);
            return;
        }
        let v_lo = sign_variations(sturm, lo);
        let v_mid = sign_variations(sturm, &mid);
        if v_lo > v_mid {
            *hi = mid;
        } else {
            *lo = mid;
        }
    }
}

fn isolate_roots_for_factor(factor: &PolyQ, multiplicity: u8, out: &mut Vec<IsolatedRoot>) {
    if factor.is_zero() || factor.deg() == 0 {
        return;
    }
    if factor.deg() == 1 {
        // c0 + c1 * x = 0 => x = -c0 / c1
        if let Some(root) = factor.coeffs[0].neg().div(&factor.coeffs[1]) {
            out.push(IsolatedRoot {
                kind: IsolatedRootKind::Rational(root),
                multiplicity,
            });
        }
        return;
    }
    let sturm = sturm_sequence(factor);
    let bound = cauchy_root_bound(factor);
    let neg_bound = bound.neg();
    let v_left = sign_variations(&sturm, &neg_bound);
    let v_right = sign_variations(&sturm, &bound);
    let total = v_left.saturating_sub(v_right);
    if total == 0 {
        return;
    }

    let mut stack = vec![(neg_bound, bound, v_left, v_right)];
    while let Some((lo, hi, vl, vr)) = stack.pop() {
        let count = vl.saturating_sub(vr);
        if count == 0 {
            continue;
        }
        if count == 1 {
            out.push(IsolatedRoot {
                kind: IsolatedRootKind::Irrational {
                    lo,
                    hi,
                    factor: factor.clone(),
                    sturm: sturm.clone(),
                },
                multiplicity,
            });
            continue;
        }
        let mid = lo.midpoint(&hi);
        if factor.eval(&mid).is_zero() {
            out.push(IsolatedRoot {
                kind: IsolatedRootKind::Rational(mid.clone()),
                multiplicity,
            });
            // Split around the exact rational root `mid` by factoring out (x - mid).
            let lin = PolyQ::linear(mid.neg(), ExactRat::one());
            if let Some(deflated) = factor.exact_div(&lin) {
                isolate_roots_for_factor(&deflated, multiplicity, out);
                return;
            }
        }
        let vm = sign_variations(&sturm, &mid);
        stack.push((mid.clone(), hi, vm, vr));
        stack.push((lo, mid, vl, vm));
    }
}

fn isolate_all_real_roots(factors: &[PolyQ; 4]) -> Vec<IsolatedRoot> {
    let mut roots = Vec::new();
    for (idx, g_m) in factors.iter().enumerate() {
        isolate_roots_for_factor(g_m, (idx + 1) as u8, &mut roots);
    }
    // Refine any overlapping intervals across distinct factors until strictly disjoint.
    roots.sort_by(|a, b| a.left_bound().cmp(b.left_bound()));
    let mut i = 0usize;
    while i + 1 < roots.len() {
        let overlap = roots[i].right_bound() >= roots[i + 1].left_bound();
        if overlap {
            if matches!(roots[i].kind, IsolatedRootKind::Irrational { .. }) {
                roots[i].bisect_once();
            }
            if matches!(roots[i + 1].kind, IsolatedRootKind::Irrational { .. }) {
                roots[i + 1].bisect_once();
            }
            roots.sort_by(|a, b| a.left_bound().cmp(b.left_bound()));
        } else {
            i += 1;
        }
    }
    roots
}

// ---------------------------------------------------------------------------
// Step 5: Exact inertia at an algebraic root (Descartes + Sturm)
// ---------------------------------------------------------------------------

fn poly_char_coeffs_of_pencil(a: &RatMat4, b: &RatMat4) -> [PolyQ; 4] {
    let m = pencil_poly_matrix(a, b);
    // C(t, lambda) = det(t*I - M(lambda)) = t^4 + a3*t^3 + a2*t^2 + a1*t + a0
    let trace = m[0][0].add(&m[1][1]).add(&m[2][2]).add(&m[3][3]);
    let a3 = trace.neg();

    let mut a2 = PolyQ::zero();
    for i in 0..4 {
        for j in (i + 1)..4 {
            a2 = a2.add(&det2_poly(&m, i, j, i, j));
        }
    }

    let mut a1 = PolyQ::zero();
    for drop in 0..4 {
        let mut idx = [0usize; 3];
        let mut p = 0;
        for c in 0..4 {
            if c != drop {
                idx[p] = c;
                p += 1;
            }
        }
        a1 = a1.sub(&det3_poly(&m, idx, idx));
    }

    let a0 = det4_poly(&m);
    [a0, a1, a2, a3]
}

fn sign_of_poly_at_root(poly: &PolyQ, root: &mut IsolatedRoot) -> CertifiedSign {
    match &root.kind {
        IsolatedRootKind::Rational(r) => poly.eval(r).sign(),
        IsolatedRootKind::Irrational { .. } => {
            if poly.is_zero() {
                return CertifiedSign::Zero;
            }
            let factor = match &root.kind {
                IsolatedRootKind::Irrational { factor, .. } => factor.clone(),
                IsolatedRootKind::Rational(_) => return CertifiedSign::Zero,
            };
            let g = poly.gcd(&factor);
            if g.deg() > 0 {
                let g_sturm = sturm_sequence(&g);
                if let IsolatedRootKind::Irrational { lo, hi, .. } = &root.kind {
                    if sign_variations(&g_sturm, lo) > sign_variations(&g_sturm, hi) {
                        return CertifiedSign::Zero;
                    }
                }
            }
            // Build squarefree part of `poly` (by dividing out gcd(poly, poly')) so Sturm
            // cleanly verifies zero roots on [lo, hi].
            let p_sf = {
                let pm = poly.monic();
                let gp = pm.gcd(&pm.derivative());
                if gp.deg() == 0 {
                    pm
                } else {
                    pm.exact_div(&gp).unwrap_or(pm)
                }
            };
            let p_sturm = sturm_sequence(&p_sf);
            loop {
                match &root.kind {
                    IsolatedRootKind::Rational(r) => return poly.eval(r).sign(),
                    IsolatedRootKind::Irrational { lo, hi, .. } => {
                        if !p_sf.eval(lo).is_zero()
                            && !p_sf.eval(hi).is_zero()
                            && sign_variations(&p_sturm, lo) == sign_variations(&p_sturm, hi)
                        {
                            let mid = lo.midpoint(hi);
                            return poly.eval(&mid).sign();
                        }
                    }
                }
                root.bisect_once();
            }
        }
    }
}

fn inertia_at_root(
    a: &RatMat4,
    b: &RatMat4,
    char_coeffs: &[PolyQ; 4],
    root: &mut IsolatedRoot,
) -> Inertia {
    if let IsolatedRootKind::Rational(r) = &root.kind {
        let m = eval_pencil(a, b, r);
        return rational_inertia_4x4(m);
    }
    let s1 = sign_of_poly_at_root(&char_coeffs[1], root);
    let s2 = sign_of_poly_at_root(&char_coeffs[2], root);
    let s3 = sign_of_poly_at_root(&char_coeffs[3], root);
    let signs = [CertifiedSign::Zero, s1, s2, s3, CertifiedSign::Positive];
    let mut zero = 0u8;
    for s in &signs {
        if *s == CertifiedSign::Zero {
            zero += 1;
        } else {
            break;
        }
    }
    let mut pos = 0u8;
    let mut prev: Option<CertifiedSign> = None;
    for s in signs.iter().rev() {
        if *s == CertifiedSign::Zero {
            continue;
        }
        if let Some(ps) = prev {
            if ps != *s {
                pos += 1;
            }
        }
        prev = Some(*s);
    }
    let neg = 4u8.saturating_sub(zero).saturating_sub(pos);
    Inertia { pos, neg, zero }
}

// ---------------------------------------------------------------------------
// Step 6: Determinant divisors & Segre symbol
// ---------------------------------------------------------------------------

fn segre_symbol_for_pencil(
    a: &RatMat4,
    b: &RatMat4,
    f: &PolyQ,
    factors: &[PolyQ; 4],
) -> SegreSymbol {
    if factors[0].deg() == 4 {
        return SegreSymbol::Simple4;
    }
    let m = pencil_poly_matrix(a, b);
    let d4 = f.monic();

    // 10 distinct 3x3 minors of symmetric 4x4 matrix M(lambda).
    const TRIPLES: [[usize; 3]; 4] = [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]];
    let mut d3 = PolyQ::zero();
    for i in 0..4 {
        for j in i..4 {
            let minor = det3_poly(&m, TRIPLES[i], TRIPLES[j]);
            d3 = d3.gcd(&minor);
            if !d3.is_zero() && d3.deg() == 0 {
                break;
            }
        }
        if !d3.is_zero() && d3.deg() == 0 {
            break;
        }
    }

    let d2 = if d3.deg() == 0 {
        PolyQ::one()
    } else {
        const PAIRS: [[usize; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];
        let mut g = PolyQ::zero();
        for i in 0..6 {
            for j in i..6 {
                let minor = det2_poly(&m, PAIRS[i][0], PAIRS[i][1], PAIRS[j][0], PAIRS[j][1]);
                g = g.gcd(&minor);
                if !g.is_zero() && g.deg() == 0 {
                    break;
                }
            }
            if !g.is_zero() && g.deg() == 0 {
                break;
            }
        }
        g
    };

    let d1 = if d2.deg() == 0 {
        PolyQ::one()
    } else {
        let mut g = PolyQ::zero();
        for i in 0..4 {
            for j in i..4 {
                g = g.gcd(&m[i][j]);
                if !g.is_zero() && g.deg() == 0 {
                    break;
                }
            }
            if !g.is_zero() && g.deg() == 0 {
                break;
            }
        }
        g
    };

    let i4 = d4.exact_div(&d3).unwrap_or(d4);
    let i3 = d3.exact_div(&d2).unwrap_or(d3);
    let i2 = d2.exact_div(&d1).unwrap_or(d2);
    let _i1 = d1;

    let d_g1 = factors[0].deg();
    let d_g2 = factors[1].deg();
    let d_g3 = factors[2].deg();
    let d_g4 = factors[3].deg();

    if d_g4 == 1 {
        let g4 = &factors[3];
        if i2.exact_div(g4).is_some() {
            return SegreSymbol::Quad211;
        }
        let g4_sq = g4.mul(g4);
        if i3.exact_div(&g4_sq).is_some() {
            return SegreSymbol::Quad22;
        }
        if i3.exact_div(g4).is_some() {
            return SegreSymbol::Quad31;
        }
        return SegreSymbol::TwistedCubicTangent4;
    }

    if d_g3 == 1 && d_g1 == 1 {
        let g3 = &factors[2];
        if i2.exact_div(g3).is_some() {
            return SegreSymbol::DoublePlaneSimple;
        }
        if i3.exact_div(g3).is_some() {
            return SegreSymbol::PlanePairTangent;
        }
        return SegreSymbol::Cusp31;
    }

    if d_g2 == 2 {
        return match i3.deg() {
            0 => SegreSymbol::TwistedCubicSecant22,
            1 => SegreSymbol::PlanePairCone,
            _ => SegreSymbol::TwoPlanePairs,
        };
    }

    if d_g2 == 1 && d_g1 == 2 {
        let g2 = &factors[1];
        if i3.exact_div(g2).is_some() || i4.deg() == 3 && i3.deg() >= 1 {
            return SegreSymbol::PlanePairSecant;
        }
        return SegreSymbol::Node211;
    }

    SegreSymbol::Simple4
}

// ---------------------------------------------------------------------------
// Step 1: Singular pencil classification (including exact parallel cylinders)
// ---------------------------------------------------------------------------

fn try_extract_circular_cylinder(
    m: &RatMat4,
) -> Option<([ExactRat; 3], [ExactRat; 3], ExactRat, ExactRat)> {
    // Upper-left 3x3 block A3.
    let a3: [[ExactRat; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| m[i][j].clone()));
    // Check det(A3) == 0 via 3x3 inertia.
    let inertia3 = rational_inertia_3x3(a3.clone());
    if inertia3.zero != 1 || inertia3.index() != 0 {
        return None;
    }
    // Extract 1-D kernel `axis` of A3.
    let k3 = rational_kernel_3x3(&a3);
    let axis = k3.first()?.clone();
    let s = dot3(&axis, &axis);
    if s.is_zero() {
        return None;
    }
    // Verify `axis_hom = (axis, 0)` is in ker(m) (so it's a cylinder, not a paraboloid).
    let b = [m[0][3].clone(), m[1][3].clone(), m[2][3].clone()];
    if !dot3(&axis, &b).is_zero() {
        return None;
    }
    let trace = a3[0][0].add(&a3[1][1]).add(&a3[2][2]);
    if trace.is_zero() {
        return None;
    }
    // Canonical scale: tr(s*I - a*a^T) = 2*s.
    let two_s = s.add(&s);
    let scale = two_s.div(&trace)?;
    // Verify A3 * scale == s*I - a*a^T (circular, not elliptic).
    for i in 0..3 {
        for j in 0..3 {
            let expected = if i == j {
                s.sub(&axis[i].mul(&axis[j]))
            } else {
                axis[i].mul(&axis[j]).neg()
            };
            if a3[i][j].mul(&scale) != expected {
                return None;
            }
        }
    }
    let b_norm = [b[0].mul(&scale), b[1].mul(&scale), b[2].mul(&scale)];
    let d0_norm = m[3][3].mul(&scale);
    let center = [
        b_norm[0].neg().div(&s)?,
        b_norm[1].neg().div(&s)?,
        b_norm[2].neg().div(&s)?,
    ];
    let r2 = dot3(&center, &center).sub(&d0_norm.div(&s)?);
    if r2.sign() != CertifiedSign::Positive {
        return None;
    }
    Some((axis, center, s, r2))
}

fn classify_parallel_cylinders(a: &RatMat4, b: &RatMat4) -> Option<ParallelCircleRelation> {
    let (axis_a, c1, _, r1_sq) = try_extract_circular_cylinder(a)?;
    let (axis_b, c2, _, r2_sq) = try_extract_circular_cylinder(b)?;
    // Parallel axes iff axis_a x axis_b == 0.
    let cross = [
        axis_a[1].mul(&axis_b[2]).sub(&axis_a[2].mul(&axis_b[1])),
        axis_a[2].mul(&axis_b[0]).sub(&axis_a[0].mul(&axis_b[2])),
        axis_a[0].mul(&axis_b[1]).sub(&axis_a[1].mul(&axis_b[0])),
    ];
    if !cross.iter().all(ExactRat::is_zero) {
        return None;
    }
    // Perpendicular distance squared between the two axes (both centers satisfy c · axis == 0).
    let diff = [c1[0].sub(&c2[0]), c1[1].sub(&c2[1]), c1[2].sub(&c2[2])];
    let d_sq = dot3(&diff, &diff);
    if d_sq.is_zero() && r1_sq == r2_sq {
        return Some(ParallelCircleRelation::CoaxialEqual);
    }
    let delta = d_sq.sub(&r1_sq).sub(&r2_sq);
    let four = ExactRat::from_i64(4);
    let p = four.mul(&r1_sq).mul(&r2_sq);
    let delta_sq = delta.mul(&delta);
    match delta.sign() {
        CertifiedSign::Negative => match delta_sq.cmp(&p) {
            Ordering::Greater => Some(ParallelCircleRelation::ContainedDisjoint),
            Ordering::Equal => Some(ParallelCircleRelation::InternallyTangent),
            Ordering::Less => Some(ParallelCircleRelation::TwoGenerators),
        },
        CertifiedSign::Zero => Some(ParallelCircleRelation::TwoGenerators),
        CertifiedSign::Positive => match delta_sq.cmp(&p) {
            Ordering::Less => Some(ParallelCircleRelation::TwoGenerators),
            Ordering::Equal => Some(ParallelCircleRelation::ExternallyTangent),
            Ordering::Greater => Some(ParallelCircleRelation::Disjoint),
        },
    }
}

fn matrices_proportional(a: &RatMat4, b: &RatMat4) -> bool {
    let mut piv = None;
    for i in 0..4 {
        for j in 0..4 {
            if !a[i][j].is_zero() {
                piv = Some((i, j));
                break;
            }
        }
        if piv.is_some() {
            break;
        }
    }
    let Some((pi, pj)) = piv else {
        return true;
    };
    let ap = &a[pi][pj];
    let bp = &b[pi][pj];
    if bp.is_zero() {
        return b.iter().flatten().all(ExactRat::is_zero);
    }
    for i in 0..4 {
        for j in 0..4 {
            if bp.mul(&a[i][j]) != ap.mul(&b[i][j]) {
                return false;
            }
        }
    }
    true
}

fn classify_singular_pencil(a: &RatMat4, b: &RatMat4) -> QuadricClassification {
    let kind = if let Some(rel) = classify_parallel_cylinders(a, b) {
        SingularPencilKind::ParallelCylinders(rel)
    } else if matrices_proportional(a, b) {
        SingularPencilKind::Identical
    } else {
        SingularPencilKind::SharedComponent
    };
    QuadricClassification {
        segre: SegreSymbol::Singular,
        real_root_multiplicities: Vec::new(),
        interval_inertias: Vec::new(),
        root_inertias: Vec::new(),
        morphology: QsicMorphology::SingularPencil(kind),
    }
}

// ---------------------------------------------------------------------------
// Step 7: Complete morphology dispatch
// ---------------------------------------------------------------------------

fn restrict_2d_kernel_morphology(
    other_quadric: &RatMat4,
    kernel_basis: &[[ExactRat; 4]],
) -> QsicMorphology {
    if kernel_basis.len() < 2 {
        return QsicMorphology::SinglePoint;
    }
    let u = &kernel_basis[0];
    let v = &kernel_basis[1];
    let r00 = quad_eval_4(other_quadric, u, u);
    let r01 = quad_eval_4(other_quadric, u, v);
    let r11 = quad_eval_4(other_quadric, v, v);
    let det = det2_rat(&r00, &r01, &r01, &r11);
    match det.sign() {
        CertifiedSign::Positive => QsicMorphology::Empty,
        CertifiedSign::Zero => QsicMorphology::SinglePoint,
        CertifiedSign::Negative => QsicMorphology::FinitePoints(2),
    }
}

fn classify_morphology(
    segre: &SegreSymbol,
    a_prime: &RatMat4,
    b_prime: &RatMat4,
    roots: &[IsolatedRoot],
    interval_inertias: &[Inertia],
    root_inertias: &[Inertia],
) -> QsicMorphology {
    if interval_inertias.iter().any(|in_| in_.index() == 0) {
        return QsicMorphology::Empty;
    }

    // Any point-cone (3,0,1) or (0,3,1) in the pencil confines the entire
    // real intersection to its single vertex!
    if root_inertias
        .iter()
        .any(|in_| in_.index() == 0 && in_.zero == 1)
    {
        return QsicMorphology::SinglePoint;
    }

    let r_count = roots.len();
    match segre {
        SegreSymbol::Simple4 => {
            let components = if r_count == 2 { 1 } else { 2 };
            QsicMorphology::SmoothQuartic { components }
        }
        SegreSymbol::Node211 => {
            let Some(d_idx) = roots.iter().position(|rt| rt.multiplicity == 2) else {
                return QsicMorphology::Empty;
            };
            let left_ind = interval_inertias.get(d_idx).map_or(0, |in_| in_.index());
            let right_ind = interval_inertias
                .get(d_idx + 1)
                .map_or(0, |in_| in_.index());
            if left_ind == 2 && right_ind == 2 {
                QsicMorphology::NodalQuartic {
                    node_kind: NodeKind::Crunode,
                }
            } else if r_count == 1 {
                QsicMorphology::SinglePoint
            } else {
                QsicMorphology::NodalQuartic {
                    node_kind: NodeKind::AcnodePlusOval,
                }
            }
        }
        SegreSymbol::Cusp31 => QsicMorphology::CuspidalQuartic,
        SegreSymbol::TwistedCubicSecant22 => {
            if r_count == 0 {
                QsicMorphology::TwistedCubicAndLine {
                    line_incidence: LineIncidence::ComplexPair,
                }
            } else {
                QsicMorphology::TwistedCubicAndLine {
                    line_incidence: LineIncidence::Bisecant,
                }
            }
        }
        SegreSymbol::TwistedCubicTangent4 => QsicMorphology::TwistedCubicAndLine {
            line_incidence: LineIncidence::Tangent,
        },
        SegreSymbol::PlanePairSecant => {
            let Some(p_idx) = roots.iter().position(|rt| rt.multiplicity == 2) else {
                return QsicMorphology::TwoConics {
                    contact: ConicContact::DisjointReal,
                };
            };
            if root_inertias[p_idx].index() == 0 {
                if let IsolatedRootKind::Rational(r) = &roots[p_idx].kind {
                    let m = eval_pencil(a_prime, b_prime, r);
                    let ker = rational_kernel_4x4(&m);
                    return restrict_2d_kernel_morphology(a_prime, &ker);
                }
                return QsicMorphology::FinitePoints(2);
            }
            if r_count == 3 {
                QsicMorphology::TwoConics {
                    contact: ConicContact::Secant,
                }
            } else {
                QsicMorphology::TwoConics {
                    contact: ConicContact::DisjointReal,
                }
            }
        }
        SegreSymbol::PlanePairTangent => {
            let Some(p_idx) = roots.iter().position(|rt| rt.multiplicity == 3) else {
                return QsicMorphology::TwoConics {
                    contact: ConicContact::Tangent,
                };
            };
            if root_inertias[p_idx].index() == 0 {
                if let IsolatedRootKind::Rational(r) = &roots[p_idx].kind {
                    let m = eval_pencil(a_prime, b_prime, r);
                    let ker = rational_kernel_4x4(&m);
                    return restrict_2d_kernel_morphology(a_prime, &ker);
                }
                return QsicMorphology::SinglePoint;
            }
            QsicMorphology::TwoConics {
                contact: ConicContact::Tangent,
            }
        }
        SegreSymbol::DoublePlaneSimple => QsicMorphology::TwoConics {
            contact: ConicContact::DoubleConic,
        },
        SegreSymbol::PlanePairCone => {
            for (idx, rt) in roots.iter().enumerate() {
                if root_inertias[idx].zero == 2 && root_inertias[idx].index() == 0 {
                    if let IsolatedRootKind::Rational(r) = &rt.kind {
                        let m = eval_pencil(a_prime, b_prime, r);
                        let ker = rational_kernel_4x4(&m);
                        return restrict_2d_kernel_morphology(a_prime, &ker);
                    }
                }
            }
            QsicMorphology::ConicAndTwoLines
        }
        SegreSymbol::TwoPlanePairs => {
            if r_count == 0 {
                return QsicMorphology::FinitePoints(4);
            }
            for (idx, rt) in roots.iter().enumerate() {
                if root_inertias[idx].zero == 2 && root_inertias[idx].index() == 0 {
                    if let IsolatedRootKind::Rational(r) = &rt.kind {
                        let m = eval_pencil(a_prime, b_prime, r);
                        let ker = rational_kernel_4x4(&m);
                        return restrict_2d_kernel_morphology(a_prime, &ker);
                    }
                }
            }
            QsicMorphology::LinesConfiguration
        }
        SegreSymbol::Quad211 => {
            if let Some(rt) = roots.first() {
                if root_inertias.first().is_some_and(|in_| in_.zero == 3) {
                    if let IsolatedRootKind::Rational(r) = &rt.kind {
                        let m = eval_pencil(a_prime, b_prime, r);
                        let ker = rational_kernel_4x4(&m);
                        if ker.len() == 3 {
                            // Restrict A' onto the 3-D plane subspace span(ker[0], ker[1], ker[2]).
                            let c: [[ExactRat; 3]; 3] = std::array::from_fn(|i| {
                                std::array::from_fn(|j| quad_eval_4(a_prime, &ker[i], &ker[j]))
                            });
                            let in3 = rational_inertia_3x3(c);
                            if in3.index() == 0 && in3.zero == 1 {
                                return QsicMorphology::SinglePoint;
                            }
                            if in3.index() == 0 && in3.zero == 0 {
                                return QsicMorphology::Empty;
                            }
                        }
                    }
                }
            }
            QsicMorphology::LinesConfiguration
        }
        SegreSymbol::Quad22 | SegreSymbol::Quad31 => QsicMorphology::LinesConfiguration,
        SegreSymbol::Singular => {
            QsicMorphology::SingularPencil(SingularPencilKind::SharedComponent)
        }
    }
}

// ---------------------------------------------------------------------------
// Public entry points (Spec §5)
// ---------------------------------------------------------------------------

/// Classifies the exact projective intersection curve morphology of two quadrics
/// `a` and `b` using pure-rational Tu-Wang-Mourrain-Wang signature sequences.
pub fn classify_quadric_intersection(
    a: &QuadricSurface,
    b: &QuadricSurface,
) -> QuadricClassification {
    if matrices_proportional(&a.matrix, &b.matrix) {
        return classify_singular_pencil(&a.matrix, &b.matrix);
    }
    let m_ab = pencil_poly_matrix(&a.matrix, &b.matrix);
    let f_ab = det4_poly(&m_ab);
    if f_ab.is_zero() {
        return classify_singular_pencil(&a.matrix, &b.matrix);
    }

    // Step 2: Projective shift ensuring det(A') != 0, reusing `f_ab` when unshifted.
    let c4 = f_ab.coeffs.get(4).cloned().unwrap_or_else(ExactRat::zero);
    let c0 = f_ab.coeffs.first().cloned().unwrap_or_else(ExactRat::zero);
    let (a_prime, b_prime, f_prime) = if !c4.is_zero() {
        (a.matrix.clone(), b.matrix.clone(), f_ab)
    } else if !c0.is_zero() {
        let mut rev = vec![ExactRat::zero(); 5];
        for (k, c) in f_ab.coeffs.iter().enumerate() {
            rev[4 - k] = c.clone();
        }
        (b.matrix.clone(), a.matrix.clone(), PolyQ::from_coeffs(rev))
    } else {
        let mut chosen_alpha = ExactRat::one();
        for alpha_i in [1i64, -1, 2, -2, 3] {
            let alpha = ExactRat::from_i64(alpha_i);
            if !f_ab.eval(&alpha).is_zero() {
                chosen_alpha = alpha;
                break;
            }
        }
        let shifted = eval_pencil(&a.matrix, &b.matrix, &chosen_alpha);
        let m_prime = pencil_poly_matrix(&shifted, &a.matrix);
        let f_shifted = det4_poly(&m_prime);
        (shifted, a.matrix.clone(), f_shifted)
    };

    // Step 3: Exact squarefree factorization & Sturm root isolation.
    let factors = yun_squarefree(&f_prime);
    let mut roots = isolate_all_real_roots(&factors);

    // Build regular sample points q_0 < lambda_1 < q_1 < ... < lambda_r < q_r.
    let samples: Vec<ExactRat> = if roots.is_empty() {
        vec![ExactRat::zero()]
    } else {
        let mut pts = Vec::with_capacity(roots.len() + 1);
        pts.push(roots[0].left_bound().sub(&ExactRat::one()));
        for i in 0..roots.len() - 1 {
            pts.push(roots[i].right_bound().midpoint(roots[i + 1].left_bound()));
        }
        pts.push(roots[roots.len() - 1].right_bound().add(&ExactRat::one()));
        pts
    };

    // Step 4: Interval inertias.
    let interval_inertias: Vec<Inertia> = samples
        .iter()
        .map(|q| rational_inertia_4x4(eval_pencil(&a_prime, &b_prime, q)))
        .collect();

    // Step 5: Exact inertia at algebraic roots.
    // Simple roots (multiplicity == 1) always have a single eigenvalue crossing zero,
    // so inertia follows from the adjacent regular intervals without symbolic minors.
    let need_symbolic = roots
        .iter()
        .any(|rt| rt.multiplicity > 1 && matches!(rt.kind, IsolatedRootKind::Irrational { .. }));
    let char_coeffs = if need_symbolic {
        Some(poly_char_coeffs_of_pencil(&a_prime, &b_prime))
    } else {
        None
    };
    let root_inertias: Vec<Inertia> = roots
        .iter_mut()
        .enumerate()
        .map(|(idx, rt)| {
            if rt.multiplicity == 1 {
                let left = interval_inertias[idx];
                let right = interval_inertias[idx + 1];
                Inertia {
                    pos: left.pos.min(right.pos),
                    neg: left.neg.min(right.neg),
                    zero: 1,
                }
            } else if let IsolatedRootKind::Rational(r) = &rt.kind {
                rational_inertia_4x4(eval_pencil(&a_prime, &b_prime, r))
            } else if let Some(cc) = &char_coeffs {
                inertia_at_root(&a_prime, &b_prime, cc, rt)
            } else {
                Inertia {
                    pos: 0,
                    neg: 0,
                    zero: 4,
                }
            }
        })
        .collect();

    // Step 6: Exact Segre symbol over Q[lambda].
    let segre = segre_symbol_for_pencil(&a_prime, &b_prime, &f_prime, &factors);
    let real_root_multiplicities: Vec<u8> = roots.iter().map(|rt| rt.multiplicity).collect();

    // Step 7: Complete morphological classification.
    let morphology = classify_morphology(
        &segre,
        &a_prime,
        &b_prime,
        &roots,
        &interval_inertias,
        &root_inertias,
    );

    QuadricClassification {
        segre,
        real_root_multiplicities,
        interval_inertias,
        root_inertias,
        morphology,
    }
}

/// Fast exact check whether two quadrics have an empty real intersection (`Empty`
/// regular pencil or disjoint/contained parallel cylinders), skipping Segre-symbol
/// minor GCDs and root-inertia evaluation when only disjointness is needed.
pub fn is_quadric_pair_disjoint(a: &QuadricSurface, b: &QuadricSurface) -> bool {
    is_quadric_pair_disjoint_with_hint(a, b, None)
}

/// Same as [`is_quadric_pair_disjoint`], accepting an optional `f64` pencil parameter
/// proposal `q_hint` (`D4`: float proposes, exact `ExactRat` Sylvester inertia disposes)
/// to certify definiteness (`(4,0,0)` or `(0,4,0)`) in a single 4x4 diagonalization
/// without polynomial determinant or Sturm root isolation.
pub fn is_quadric_pair_disjoint_with_hint(
    a: &QuadricSurface,
    b: &QuadricSurface,
    q_hint: Option<f64>,
) -> bool {
    if let Some(qh) = q_hint {
        if let Some(q) = ExactRat::from_f64(qh) {
            if rational_inertia_4x4(eval_pencil(&a.matrix, &b.matrix, &q)).index() == 0 {
                return true;
            }
        }
    }
    if matrices_proportional(&a.matrix, &b.matrix) {
        return matches!(
            classify_parallel_cylinders(&a.matrix, &b.matrix),
            Some(ParallelCircleRelation::ContainedDisjoint | ParallelCircleRelation::Disjoint)
        );
    }
    let m_ab = pencil_poly_matrix(&a.matrix, &b.matrix);
    let f_ab = det4_poly(&m_ab);
    if f_ab.is_zero() {
        return matches!(
            classify_parallel_cylinders(&a.matrix, &b.matrix),
            Some(ParallelCircleRelation::ContainedDisjoint | ParallelCircleRelation::Disjoint)
        );
    }
    let c4 = f_ab.coeffs.get(4).cloned().unwrap_or_else(ExactRat::zero);
    let c0 = f_ab.coeffs.first().cloned().unwrap_or_else(ExactRat::zero);
    let (a_prime, b_prime, f_prime) = if !c4.is_zero() {
        (a.matrix.clone(), b.matrix.clone(), f_ab)
    } else if !c0.is_zero() {
        let mut rev = vec![ExactRat::zero(); 5];
        for (k, c) in f_ab.coeffs.iter().enumerate() {
            rev[4 - k] = c.clone();
        }
        (b.matrix.clone(), a.matrix.clone(), PolyQ::from_coeffs(rev))
    } else {
        let mut chosen_alpha = ExactRat::one();
        for alpha_i in [1i64, -1, 2, -2, 3] {
            let alpha = ExactRat::from_i64(alpha_i);
            if !f_ab.eval(&alpha).is_zero() {
                chosen_alpha = alpha;
                break;
            }
        }
        let shifted = eval_pencil(&a.matrix, &b.matrix, &chosen_alpha);
        let m_prime = pencil_poly_matrix(&shifted, &a.matrix);
        let f_shifted = det4_poly(&m_prime);
        (shifted, a.matrix.clone(), f_shifted)
    };
    let factors = yun_squarefree(&f_prime);
    let roots = isolate_all_real_roots(&factors);
    if roots.is_empty() {
        return rational_inertia_4x4(eval_pencil(&a_prime, &b_prime, &ExactRat::zero())).index()
            == 0;
    }
    let mut prev_bound = roots[0].left_bound().sub(&ExactRat::one());
    if rational_inertia_4x4(eval_pencil(&a_prime, &b_prime, &prev_bound)).index() == 0 {
        return true;
    }
    for i in 0..roots.len() - 1 {
        let q = roots[i].right_bound().midpoint(roots[i + 1].left_bound());
        if rational_inertia_4x4(eval_pencil(&a_prime, &b_prime, &q)).index() == 0 {
            return true;
        }
    }
    prev_bound = roots[roots.len() - 1].right_bound().add(&ExactRat::one());
    rational_inertia_4x4(eval_pencil(&a_prime, &b_prime, &prev_bound)).index() == 0
}

/// Classifies the exact rational intersection of a plane `n_x*x + n_y*y + n_z*z + d = 0`
/// (`plane = [nx, ny, nz, d]`) with a quadric surface `quadric`, returning `None` if
/// non-finite or `[nx, ny, nz] == [0, 0, 0]`.
pub fn classify_plane_quadric(
    plane: [f64; 4],
    quadric: &QuadricSurface,
) -> Option<PlaneQuadricRelation> {
    let mut h = [
        ExactRat::zero(),
        ExactRat::zero(),
        ExactRat::zero(),
        ExactRat::zero(),
    ];
    for i in 0..4 {
        h[i] = ExactRat::from_f64(plane[i])?;
    }
    let mut piv = None;
    let mut best_abs = ExactRat::zero();
    for i in 0..3 {
        let abs_v = h[i].abs();
        if abs_v > best_abs {
            best_abs = abs_v;
            piv = Some(i);
        }
    }
    let k = piv?;
    let i0 = (k + 1) % 3;
    let i1 = (k + 2) % 3;
    let nk = &h[k];
    let mut basis = [
        [
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
        ],
        [
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
        ],
        [
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
            ExactRat::zero(),
        ],
    ];
    basis[0][i0] = nk.clone();
    basis[0][k] = h[i0].neg();
    basis[1][i1] = nk.clone();
    basis[1][k] = h[i1].neg();
    basis[2][k] = h[3].neg();
    basis[2][3] = nk.clone();

    let c: [[ExactRat; 3]; 3] = std::array::from_fn(|r| {
        std::array::from_fn(|col| quad_eval_4(&quadric.matrix, &basis[r], &basis[col]))
    });
    let inertia = rational_inertia_3x3(c.clone());
    let ind = inertia.index();
    Some(match inertia.zero {
        3 => PlaneQuadricRelation::CoincidentPlane,
        2 => PlaneQuadricRelation::TangentLine,
        1 => {
            if ind == 1 {
                PlaneQuadricRelation::TwoLines
            } else {
                let ker = rational_kernel_3x3(&c);
                if ker.first().is_some_and(|v| v[2].is_zero()) {
                    PlaneQuadricRelation::Empty
                } else {
                    PlaneQuadricRelation::SinglePoint
                }
            }
        }
        _ => {
            if ind == 0 {
                PlaneQuadricRelation::Empty
            } else {
                PlaneQuadricRelation::Conic
            }
        }
    })
}

/// Returns `true` iff `morphology` contains at least one non-isolated or isolated
/// exact tangency / singular contact (`SinglePoint`, `NodalQuartic`, `CuspidalQuartic`,
/// `TwoConics { contact: Tangent | DoubleConic }`, `TwistedCubicAndLine { Tangent }`,
/// `SingularPencil(ParallelCylinders(InternallyTangent | ExternallyTangent | CoaxialEqual))`,
/// or `LinesConfiguration`).
pub fn has_tangency_singularity(morphology: &QsicMorphology) -> bool {
    matches!(
        morphology,
        QsicMorphology::SinglePoint
            | QsicMorphology::NodalQuartic { .. }
            | QsicMorphology::CuspidalQuartic
            | QsicMorphology::TwoConics {
                contact: ConicContact::Tangent | ConicContact::DoubleConic
            }
            | QsicMorphology::TwistedCubicAndLine {
                line_incidence: LineIncidence::Tangent
            }
            | QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::InternallyTangent
                    | ParallelCircleRelation::ExternallyTangent
                    | ParallelCircleRelation::CoaxialEqual
            ))
            | QsicMorphology::LinesConfiguration
    )
}

// ---------------------------------------------------------------------------
// Unit tests (Spec §7)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn transform_quadric(q: &QuadricSurface, t: [[ExactRat; 4]; 4]) -> QuadricSurface {
        // Compute T^T * A * T (where X_new = T^{-1} X_old, or here T maps new -> old).
        let mut at: RatMat4 = std::array::from_fn(|_| std::array::from_fn(|_| ExactRat::zero()));
        for i in 0..4 {
            for j in 0..4 {
                let mut s = ExactRat::zero();
                for k in 0..4 {
                    s = s.add(&q.matrix[i][k].mul(&t[k][j]));
                }
                at[i][j] = s;
            }
        }
        let mut res = std::array::from_fn(|_| std::array::from_fn(|_| ExactRat::zero()));
        for i in 0..4 {
            for j in 0..4 {
                let mut s = ExactRat::zero();
                for k in 0..4 {
                    s = s.add(&t[k][i].mul(&at[k][j]));
                }
                res[i][j] = s;
            }
        }
        QuadricSurface { matrix: res }
    }

    #[test]
    fn cc_parallel_all_six_relations_and_one_ulp() {
        let c1 =
            QuadricSurface::cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 3.0], 2.0).expect("valid cyl 1");

        // Coaxial equal
        let c_coax =
            QuadricSurface::cylinder([0.0, 0.0, 5.0], [0.0, 0.0, -7.0], 2.0).expect("coaxial");
        assert_eq!(
            classify_quadric_intersection(&c1, &c_coax).morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::CoaxialEqual
            ))
        );

        // Contained disjoint: d = 0.5 < |2.0 - 1.0| = 1.0
        let c_cont =
            QuadricSurface::cylinder([0.5, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0).expect("contained");
        assert_eq!(
            classify_quadric_intersection(&c1, &c_cont).morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::ContainedDisjoint
            ))
        );

        // Internally tangent: d = 1.0 == |2.0 - 1.0|
        let c_int_tan = QuadricSurface::cylinder([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0)
            .expect("internally tangent");
        let cls_int = classify_quadric_intersection(&c1, &c_int_tan);
        assert_eq!(
            cls_int.morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::InternallyTangent
            ))
        );
        assert!(has_tangency_singularity(&cls_int.morphology));

        // Transversely crossing: d = 2.0, |2.0 - 1.0| < 2.0 < 2.0 + 1.0
        let c_cross =
            QuadricSurface::cylinder([2.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0).expect("crossing");
        assert_eq!(
            classify_quadric_intersection(&c1, &c_cross).morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::TwoGenerators
            ))
        );

        // Externally tangent: d = 3.0 == 2.0 + 1.0
        let c_ext_tan = QuadricSurface::cylinder([3.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0)
            .expect("externally tangent");
        let cls_ext = classify_quadric_intersection(&c1, &c_ext_tan);
        assert_eq!(
            cls_ext.morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::ExternallyTangent
            ))
        );
        assert!(has_tangency_singularity(&cls_ext.morphology));

        // Disjoint: d = 3.5 > 3.0
        let c_disj =
            QuadricSurface::cylinder([3.5, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0).expect("disjoint");
        assert_eq!(
            classify_quadric_intersection(&c1, &c_disj).morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::Disjoint
            ))
        );

        // 1-ULP sensitivity around external tangency (d = 3.0, r1 = 2.0, r2 = 1.0 +/- 1 ULP)
        let r2_plus = f64::from_bits(1.0_f64.to_bits() + 1);
        let r2_minus = f64::from_bits(1.0_f64.to_bits() - 1);
        let c_ulp_plus =
            QuadricSurface::cylinder([3.0, 0.0, 0.0], [0.0, 0.0, 1.0], r2_plus).expect("ulp plus");
        let c_ulp_minus = QuadricSurface::cylinder([3.0, 0.0, 0.0], [0.0, 0.0, 1.0], r2_minus)
            .expect("ulp minus");
        assert_eq!(
            classify_quadric_intersection(&c1, &c_ulp_plus).morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::TwoGenerators
            ))
        );
        assert_eq!(
            classify_quadric_intersection(&c1, &c_ulp_minus).morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::ParallelCylinders(
                ParallelCircleRelation::Disjoint
            ))
        );
    }

    #[test]
    fn cc_intersecting_steinmetz_and_unequal_radii() {
        let c_z = QuadricSurface::cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0).expect("cyl z");
        let c_x_eq =
            QuadricSurface::cylinder([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 2.0).expect("cyl x equal");
        let c_45_eq =
            QuadricSurface::cylinder([0.0, 0.0, 0.0], [1.0, 0.0, 1.0], 2.0).expect("cyl 45 equal");
        for other in [&c_x_eq, &c_45_eq] {
            let cls = classify_quadric_intersection(&c_z, other);
            assert_eq!(cls.segre, SegreSymbol::PlanePairSecant);
            assert_eq!(
                cls.morphology,
                QsicMorphology::TwoConics {
                    contact: ConicContact::Secant
                }
            );
            assert!(!has_tangency_singularity(&cls.morphology));
        }

        let c_x_neq =
            QuadricSurface::cylinder([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 1.0).expect("cyl x unequal");
        let cls_neq = classify_quadric_intersection(&c_z, &c_x_neq);
        assert_eq!(cls_neq.segre, SegreSymbol::Simple4);
        assert_eq!(
            cls_neq.morphology,
            QsicMorphology::SmoothQuartic { components: 2 }
        );
    }

    #[test]
    fn cc_skew_all_five_regimes() {
        let c1 =
            QuadricSurface::cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 3.0).expect("cyl z r=3");
        // 0 < d < |r1 - r2| (r2 = 1 => |r1-r2| = 2, r1+r2 = 4)
        for (axis, d, expected_segre, expected_morph) in [
            (
                [1.0, 0.0, 0.0],
                1.0,
                SegreSymbol::Simple4,
                QsicMorphology::SmoothQuartic { components: 2 },
            ),
            (
                [1.0, 0.0, 0.0],
                2.0,
                SegreSymbol::Node211,
                QsicMorphology::NodalQuartic {
                    node_kind: NodeKind::Crunode,
                },
            ),
            (
                [1.0, 0.0, 0.0],
                3.0,
                SegreSymbol::Simple4,
                QsicMorphology::SmoothQuartic { components: 1 },
            ),
            (
                [1.0, 0.0, 0.0],
                4.0,
                SegreSymbol::Node211,
                QsicMorphology::SinglePoint,
            ),
            (
                [1.0, 0.0, 0.0],
                5.0,
                SegreSymbol::Simple4,
                QsicMorphology::Empty,
            ),
            (
                [1.0, 0.0, 1.0],
                2.0,
                SegreSymbol::Node211,
                QsicMorphology::NodalQuartic {
                    node_kind: NodeKind::Crunode,
                },
            ),
            (
                [1.0, 0.0, 1.0],
                4.0,
                SegreSymbol::Node211,
                QsicMorphology::SinglePoint,
            ),
        ] {
            let c2 = QuadricSurface::cylinder([0.0, d, 0.0], axis, 1.0).expect("cyl 2");
            let cls = classify_quadric_intersection(&c1, &c2);
            assert_eq!(cls.segre, expected_segre, "axis={axis:?} d={d}");
            assert_eq!(cls.morphology, expected_morph, "axis={axis:?} d={d}");
        }
    }

    #[test]
    fn sphere_cone_double_conic_cusp_and_four_lines() {
        // Equal-radius sphere inside cylinder -> DoubleConic [(1,1,1),1]
        let sph = QuadricSurface::sphere([0.0, 0.0, 0.0], 2.0).expect("sphere");
        let cyl =
            QuadricSurface::cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0).expect("cylinder");
        let cls_sc = classify_quadric_intersection(&sph, &cyl);
        assert_eq!(cls_sc.segre, SegreSymbol::DoublePlaneSimple);
        assert_eq!(
            cls_sc.morphology,
            QsicMorphology::TwoConics {
                contact: ConicContact::DoubleConic
            }
        );
        assert!(has_tangency_singularity(&cls_sc.morphology));

        // Disjoint vs externally tangent spheres
        let sph_disj = QuadricSurface::sphere([5.0, 0.0, 0.0], 2.0).expect("disj sphere");
        assert_eq!(
            classify_quadric_intersection(&sph, &sph_disj).morphology,
            QsicMorphology::Empty
        );
        let sph_tan = QuadricSurface::sphere([4.0, 0.0, 0.0], 2.0).expect("tan sphere");
        assert_eq!(
            classify_quadric_intersection(&sph, &sph_tan).morphology,
            QsicMorphology::SinglePoint
        );

        // Cuspidal quartic [3,1]: cone x^2 + y^2 - z^2 = 0 vs sphere x^2 + (y-1)^2 + (z-1)^2 = 2
        let cone =
            QuadricSurface::cone_with_slope([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0).expect("cone");
        let sph_cusp = QuadricSurface::from_f64_matrix([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, -1.0],
            [0.0, 0.0, 1.0, -1.0],
            [0.0, -1.0, -1.0, 0.0],
        ])
        .expect("cusp sphere");
        let cls_cusp = classify_quadric_intersection(&cone, &sph_cusp);
        assert_eq!(cls_cusp.segre, SegreSymbol::Cusp31);
        assert_eq!(cls_cusp.morphology, QsicMorphology::CuspidalQuartic);
        assert!(has_tangency_singularity(&cls_cusp.morphology));

        // Four lines [(1,1),(1,1)]: (x^2 - z^2) = 0 vs (y^2 - w^2) = 0
        let pp1 =
            QuadricSurface::plane_pair([1.0, 0.0, 1.0, 0.0], [1.0, 0.0, -1.0, 0.0]).expect("pp1");
        let pp2 =
            QuadricSurface::plane_pair([0.0, 1.0, 0.0, 1.0], [0.0, 1.0, 0.0, -1.0]).expect("pp2");
        let cls_lines = classify_quadric_intersection(&pp1, &pp2);
        assert_eq!(cls_lines.segre, SegreSymbol::TwoPlanePairs);
        assert_eq!(cls_lines.morphology, QsicMorphology::LinesConfiguration);

        // Conic + two lines [(1,1),2]: x^2 - y^2 + 2*z*w = 0 vs x^2 - y^2 + z^2 = 0
        let hyp_parab = QuadricSurface::from_f64_matrix([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, -1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 0.0],
        ])
        .expect("hyp parab");
        let cone_z = QuadricSurface::from_f64_matrix([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, -1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
        ])
        .expect("cone z");
        let cls_cones = classify_quadric_intersection(&hyp_parab, &cone_z);
        assert_eq!(cls_cones.segre, SegreSymbol::PlanePairCone);
        assert_eq!(cls_cones.morphology, QsicMorphology::ConicAndTwoLines);
    }

    #[test]
    fn plane_quadric_relations_are_exact() {
        let sph = QuadricSurface::sphere([0.0, 0.0, 0.0], 2.0).expect("sphere");
        assert_eq!(
            classify_plane_quadric([0.0, 0.0, 1.0, -3.0], &sph),
            Some(PlaneQuadricRelation::Empty)
        );
        assert_eq!(
            classify_plane_quadric([0.0, 0.0, 1.0, -2.0], &sph),
            Some(PlaneQuadricRelation::SinglePoint)
        );
        assert_eq!(
            classify_plane_quadric([0.0, 0.0, 1.0, -1.0], &sph),
            Some(PlaneQuadricRelation::Conic)
        );

        let cyl = QuadricSurface::cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0).expect("cyl");
        assert_eq!(
            classify_plane_quadric([1.0, 0.0, 0.0, -3.0], &cyl),
            Some(PlaneQuadricRelation::Empty)
        );
        assert_eq!(
            classify_plane_quadric([1.0, 0.0, 0.0, -2.0], &cyl),
            Some(PlaneQuadricRelation::TangentLine)
        );
        assert_eq!(
            classify_plane_quadric([1.0, 0.0, 0.0, -1.0], &cyl),
            Some(PlaneQuadricRelation::TwoLines)
        );
        assert_eq!(
            classify_plane_quadric([0.0, 1.0, 1.0, -5.0], &cyl),
            Some(PlaneQuadricRelation::Conic)
        );
    }

    #[test]
    fn rigid_transform_and_scale_invariance() {
        // Exact rational orthogonal rotation R = (1/7)*[[2,-3,6],[6,2,-3],[-3,6,2]]
        // plus large translation (1e5, -1e5, 1e5) and scaling by 1/1000.
        let one_seventh = ExactRat::from_i64(1)
            .div(&ExactRat::from_i64(7))
            .expect("1/7");
        let scale_inv = ExactRat::from_i64(1000);
        let r = [[2i64, -3, 6], [-6, 2, 3], [3, 6, 2]];
        let tx = ExactRat::from_i64(100_000);
        let ty = ExactRat::from_i64(-100_000);
        let tz = ExactRat::from_i64(100_000);

        let mut t = std::array::from_fn(|_| std::array::from_fn(|_| ExactRat::zero()));
        for i in 0..3 {
            for j in 0..3 {
                t[i][j] = ExactRat::from_i64(r[i][j])
                    .mul(&one_seventh)
                    .mul(&scale_inv);
            }
        }
        t[0][3] = tx;
        t[1][3] = ty;
        t[2][3] = tz;
        t[3][3] = ExactRat::one();

        let c1 = QuadricSurface::cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 3.0).expect("c1");
        let cases = [
            QuadricSurface::cylinder([0.0, 2.0, 0.0], [1.0, 0.0, 0.0], 1.0).expect("crunode"),
            QuadricSurface::cylinder([0.0, 4.0, 0.0], [1.0, 0.0, 0.0], 1.0).expect("single_pt"),
            QuadricSurface::cylinder([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 3.0).expect("steinmetz"),
            QuadricSurface::cylinder([3.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0).expect("par_ext"),
            QuadricSurface::cylinder([0.0, 5.0, 0.0], [1.0, 0.0, 0.0], 1.0).expect("empty"),
        ];

        let c1_t = transform_quadric(&c1, t.clone());
        for other in &cases {
            let base = classify_quadric_intersection(&c1, other);
            let other_t = transform_quadric(other, t.clone());
            let moved = classify_quadric_intersection(&c1_t, &other_t);
            assert_eq!(base.segre, moved.segre);
            assert_eq!(base.morphology, moved.morphology);
        }
    }

    #[test]
    fn twisted_cubic_tangent_conics_irrational_roots_and_identical() {
        // [2,2] Bisecant twisted cubic + line:
        // x*z - y^2 = 0 (rank-3 cone/saddle) vs y*w - x^2 = 0? Use explicit symmetric matrices:
        // A = [[0,0,1,0],[0,-2,0,0],[1,0,0,0],[0,0,0,0]] -> 2xz - 2y^2 = 0
        // B = [[0,0,0,0],[0,0,0,1],[0,0,1,0],[0,1,0,0]] -> z^2 + 2yw = 0?
        // Actually in canonical Jordan blocks:
        // [2,2] with eigenvalues 0 and 1: A = [[0,1,0,0],[1,0,0,0],[0,0,0,1],[0,0,1,0]] (x*y + z*w = 0)
        // B = [[1,0,0,0],[0,0,0,0],[0,0,1,0],[0,0,0,0]]? det(lambda A - mu B) = lambda^2 * (lambda - 0)^2?
        // Take B = [[0,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,0]]? No:
        // lambda*A - mu*B for A=[[0,1],[1,0]], B=[[1,0],[0,0]]: det = -lambda^2.
        // Second block lambda*[[0,1],[1,0]] - mu*[[1,0],[0,1]] -> wait: [[0,1],[1,0]] vs [[1,0],[0,0]] shifted by 1:
        // Block1: A1=[[0,1],[1,0]], B1=[[1,0],[0,0]] (root mu=0, mult 2).
        // Block2: A2=[[0,1],[1,0]], B2=[[0,1],[1,1]] (det(lam*A2 - mu*B2) = lam*(lam-mu) - (lam-mu)^2 -> wait: B2=[[1,1],[1,0]] => det = -(lam-mu)^2! Root lam=mu, mult 2).
        let a_22 = QuadricSurface::from_f64_matrix([
            [0.0, 1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 0.0],
        ])
        .expect("a_22");
        let b_22 = QuadricSurface::from_f64_matrix([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0, 0.0],
        ])
        .expect("b_22");
        let cls_22 = classify_quadric_intersection(&a_22, &b_22);
        assert_eq!(cls_22.segre, SegreSymbol::TwistedCubicSecant22);
        assert_eq!(
            cls_22.morphology,
            QsicMorphology::TwistedCubicAndLine {
                line_incidence: LineIncidence::Bisecant
            }
        );

        // [4] Tangent twisted cubic + line: 4x4 single Jordan block
        let a_4 = QuadricSurface::from_f64_matrix([
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
        ])
        .expect("a_4");
        let b_4 = QuadricSurface::from_f64_matrix([
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
        ])
        .expect("b_4");
        let cls_4 = classify_quadric_intersection(&a_4, &b_4);
        assert_eq!(cls_4.segre, SegreSymbol::TwistedCubicTangent4);
        assert_eq!(
            cls_4.morphology,
            QsicMorphology::TwistedCubicAndLine {
                line_incidence: LineIncidence::Tangent
            }
        );
        assert!(has_tangency_singularity(&cls_4.morphology));

        // [(2,1), 1] Two conics tangent: real plane pair (1,1,2) at lambda=0 + simple root at lambda=mu.
        let a_21_1 = QuadricSurface::from_f64_matrix([
            [0.0, 1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
        ])
        .expect("a_21_1");
        let b_21_1 = QuadricSurface::from_f64_matrix([
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
        ])
        .expect("b_21_1");
        let cls_21_1 = classify_quadric_intersection(&a_21_1, &b_21_1);
        assert_eq!(cls_21_1.segre, SegreSymbol::PlanePairTangent);
        assert_eq!(
            cls_21_1.morphology,
            QsicMorphology::TwoConics {
                contact: ConicContact::Tangent
            }
        );
        assert!(has_tangency_singularity(&cls_21_1.morphology));

        // Irrational roots in Simple4: cylinder vs shifted tilted cylinder with non-rational roots
        let cyl_a = QuadricSurface::cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.5).expect("cyl_a");
        let cyl_b = QuadricSurface::cylinder([0.3, 0.7, 0.0], [1.0, 2.0, 3.0], 1.1).expect("cyl_b");
        let cls_irr = classify_quadric_intersection(&cyl_a, &cyl_b);
        assert_eq!(cls_irr.segre, SegreSymbol::Simple4);
        assert_eq!(
            cls_irr.morphology,
            QsicMorphology::SmoothQuartic { components: 2 }
        );

        // Identical spheres -> SingularPencil(Identical)
        let s = QuadricSurface::sphere([1.0, -2.0, 3.0], 4.0).expect("s");
        let cls_id = classify_quadric_intersection(&s, &s);
        assert_eq!(cls_id.segre, SegreSymbol::Singular);
        assert_eq!(
            cls_id.morphology,
            QsicMorphology::SingularPencil(SingularPencilKind::Identical)
        );

        // Non-finite & invalid guards
        assert!(QuadricSurface::sphere([f64::NAN, 0.0, 0.0], 1.0).is_none());
        assert!(QuadricSurface::sphere([0.0, 0.0, 0.0], 0.0).is_none());
        assert!(QuadricSurface::cylinder([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 1.0).is_none());
        assert!(QuadricSurface::cone_with_slope([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0).is_none());
        assert!(classify_plane_quadric([0.0, 0.0, 0.0, 1.0], &s).is_none());

        // Fast disjointness check agrees with full classifier on empty, tangent, and crossing pairs.
        assert!(is_quadric_pair_disjoint(
            &s,
            &QuadricSurface::sphere([10.0, 0.0, 0.0], 2.0).expect("far")
        ));
        assert!(!is_quadric_pair_disjoint(
            &s,
            &QuadricSurface::sphere([9.0, -2.0, 3.0], 4.0).expect("tan")
        ));
        assert!(!is_quadric_pair_disjoint(&cyl_a, &cyl_b));
        assert!(is_quadric_pair_disjoint(
            &cyl_a,
            &QuadricSurface::cylinder([10.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0).expect("par_disj")
        ));
    }
}
