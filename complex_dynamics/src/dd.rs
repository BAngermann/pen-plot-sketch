//! Real/complex arithmetic that is generic over `f64` and double-double.
//!
//! Double-double is `xprec::Df64` (~106-bit significand, ~32 digits). Crates checked
//! (Dec 2026), measured on 1/d·d − 1, √x² − x, cos(2π/3) + ½, exp2(½)² − 2:
//!
//! * `xprec` 0.2.4: all ≲ 4e-32. Used here.
//! * `qd` 0.8: arithmetic ≲ 3e-33; transcendentals not checked.
//! * `twofloat` 0.8.4: **division is only f64-accurate** (1/7·7 − 1 = −5.6e-17). Its
//!   Joldes et al. Alg. 18 computes `1.0 - rhs.hi * th` without FMA. Its sin/cos/exp
//!   are also f64-grade. Not used.
//!
//! The tests below re-check those identities so a dependency update cannot silently
//! reduce precision.

use num_traits::{Float, FloatConst};
use std::ops::{Add, Div, Mul, Neg, Sub};

pub use xprec::Df64 as DD;

/// Scalar the ray engine runs on: f64 or DD.
pub trait Real: Float + FloatConst + Send + Sync + std::fmt::Debug {
    const NAME: &'static str;

    #[inline]
    fn from_f64(x: f64) -> Self { <Self as num_traits::NumCast>::from(x).unwrap() }
    #[inline]
    fn as_f64(self) -> f64 { num_traits::ToPrimitive::to_f64(&self).unwrap() }

    /// n / d for integers below 2^53, rounded to the type's precision.
    fn ratio(n: u64, d: u64) -> Self {
        assert!(n < (1 << 53) && d < (1 << 53));
        Self::from_f64(n as f64) / Self::from_f64(d as f64)
    }

    /// (cos 2πx, sin 2πx) for x = n/d, with the reduction mod 1 done exactly.
    fn cis_turns(n: u64, d: u64) -> (Self, Self) {
        let n = n % d;
        // Reduce to [0, ½] turns in integers so the float angle is ∈ [0, π].
        let (num, neg) = if 2 * n > d { (d - n, true) } else { (n, false) };
        let a = Self::PI() * Self::from_f64(2.0) * Self::ratio(num, d);
        let (s, c) = a.sin_cos();
        (c, if neg { -s } else { s })
    }
}

impl Real for f64 {
    const NAME: &'static str = "f64";
}

impl Real for DD {
    const NAME: &'static str = "double-double";
}

// ── Complex ───────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cx<T> {
    pub re: T,
    pub im: T,
}

impl<T: Real> Cx<T> {
    #[inline]
    pub fn new(re: T, im: T) -> Self { Cx { re, im } }
    pub fn from_f64(re: f64, im: f64) -> Self { Cx::new(T::from_f64(re), T::from_f64(im)) }
    pub fn to_f64(self) -> (f64, f64) { (self.re.as_f64(), self.im.as_f64()) }
    #[inline]
    pub fn norm_sqr(self) -> T { self.re * self.re + self.im * self.im }
    #[inline]
    pub fn norm(self) -> T { self.norm_sqr().sqrt() }
    #[inline]
    pub fn scale(self, s: T) -> Self { Cx::new(self.re * s, self.im * s) }
    /// Re(self · conj(o)): the real inner product of the two vectors.
    #[inline]
    pub fn dot(self, o: Self) -> T { self.re * o.re + self.im * o.im }
    pub fn recip(self) -> Self {
        let d = self.norm_sqr();
        Cx::new(self.re / d, -self.im / d)
    }

    /// Principal square root, computed without cancellation.
    pub fn sqrt(self) -> Self {
        let zero = T::zero();
        let r = self.norm();
        if r == zero {
            return Cx::new(zero, zero);
        }
        let half = T::from_f64(0.5);
        if self.re >= zero {
            let s = ((r + self.re) * half).sqrt();
            Cx::new(s, self.im / (s + s))
        } else {
            let t = ((r - self.re) * half).sqrt();
            Cx::new(self.im.abs() / (t + t), if self.im < zero { -t } else { t })
        }
    }
}

impl<T: Real> Add for Cx<T> {
    type Output = Self;
    #[inline]
    fn add(self, o: Self) -> Self { Cx::new(self.re + o.re, self.im + o.im) }
}
impl<T: Real> Sub for Cx<T> {
    type Output = Self;
    #[inline]
    fn sub(self, o: Self) -> Self { Cx::new(self.re - o.re, self.im - o.im) }
}
impl<T: Real> Neg for Cx<T> {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self { Cx::new(-self.re, -self.im) }
}
impl<T: Real> Mul for Cx<T> {
    type Output = Self;
    #[inline]
    fn mul(self, o: Self) -> Self {
        Cx::new(self.re * o.re - self.im * o.im, self.re * o.im + self.im * o.re)
    }
}
impl<T: Real> Div for Cx<T> {
    type Output = Self;
    #[inline]
    fn div(self, o: Self) -> Self { self * o.recip() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dd(x: f64) -> DD { DD::from_f64(x) }
    fn small(x: DD, tol: f64) -> bool { x.as_f64().abs() < tol }

    #[test]
    fn dd_arithmetic_is_double_double_accurate() {
        for d in [3.0, 7.0, 2045.0, 0.1, 1e-7] {
            assert!(small(dd(1.0) / dd(d) * dd(d) - dd(1.0), 1e-31), "1/{d}");
        }
        for v in [2.0, 3.0, 1e-10, 12345.678] {
            let s = dd(v).sqrt();
            assert!(small((s * s - dd(v)) / dd(v), 1e-31), "sqrt {v}");
        }
    }

    #[test]
    fn cis_is_double_double_accurate() {
        for (n, d) in [(1u64, 7u64), (3, 8), (1, 3), (5, 2045), (2044, 2045), (1, 4), (1, 6)] {
            let (c, s) = DD::cis_turns(n, d);
            assert!(small(c * c + s * s - dd(1.0), 1e-30), "{n}/{d}");
            let (cf, sf) = f64::cis_turns(n, d);
            assert!((c.as_f64() - cf).abs() < 1e-15 && (s.as_f64() - sf).abs() < 1e-15);
        }
        assert!(small(DD::cis_turns(1, 3).0 + dd(0.5), 1e-31), "cos 2π/3");
        assert!(small(DD::cis_turns(1, 12).1 - dd(0.5), 1e-31), "sin π/6");
        // cos 3a = 4cos³a − 3cos a at a generic angle
        let (c1, _) = DD::cis_turns(5, 2045);
        let (c3, _) = DD::cis_turns(15, 2045);
        assert!(small(c1 * c1 * c1 * dd(4.0) - c1 * dd(3.0) - c3, 1e-30));
    }

    #[test]
    fn exp2_is_double_double_accurate() {
        let x = dd(0.5).exp2();
        assert!(small(x * x - dd(2.0), 1e-30));
        let y = dd(10.25).exp2();
        let y4 = y * y * y * y;
        assert!(small((y4 - dd(2f64.powi(41))) / dd(2f64.powi(41)), 1e-30));
        assert_eq!(dd(7.0).exp2().as_f64(), 128.0);
    }

    #[test]
    fn complex_sqrt_branches() {
        for &(re, im) in &[(3.0, 4.0), (-3.0, 4.0), (-3.0, -4.0), (1e-30, -1.0), (-1.0, 0.0)] {
            let z = Cx::<DD>::from_f64(re, im);
            let s = z.sqrt();
            assert!((s * s - z).norm().as_f64() < 1e-30, "{re},{im}");
            assert!(s.re.as_f64() >= 0.0);
        }
    }
}
