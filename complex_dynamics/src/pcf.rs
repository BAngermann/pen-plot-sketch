//! Post-critically finite parameters of z² + c: centres of hyperbolic components and
//! Misiurewicz points, with the external angles that belong to them.
//!
//! Write φ_k(c) = f_c^k(0). The type (n, p) is the preperiod and period of the critical
//! point 0:
//!
//! * n = 0: centres of the period-p components, the roots of φ_p that are not roots of
//!   φ_d for a proper divisor d of p.
//! * n = 1: impossible (the only preimage of c is 0).
//! * n ≥ 2: Misiurewicz points. φ_{n+p} = φ_n with exact preperiod n means
//!   φ_{n−1+p} = −φ_{n−1}. The degree-2^{n+p−2} polynomial φ_{n−1+p} + φ_{n−1} has
//!   exactly these roots besides: type (n, d) for proper divisors d of p, and the centres
//!   of period d | gcd(n−1, p), where both terms vanish.
//!
//! All these roots are simple, so the number of points of each type is known exactly.
//!
//! **Roots.** No polynomial is expanded (the coefficients are huge and ill-conditioned).
//! The logarithmic derivative P′/P comes from iterating z² + c, and the roots of the
//! lower types are divided out as −Σ 1/(c − r). Ehrlich–Aberth finds all the remaining
//! roots at once. Each is polished by Newton in double-double. [`find`] returns an error
//! unless every root has the exact type (n, p), all are distinct, and their number is
//! the exact one.
//!
//! **Angles.** For centres: the characteristic arc of the component
//! ([`InteriorMap::characteristic_arc`]). For Misiurewicz points: the dynamic rays
//! landing at the critical value c. Their angles are also the angles of the parameter
//! rays landing at c.

use crate::dd::{Cx, DD, Real};
use crate::exray::{self, Keep, RayConfig, angle_orbit_type};
use crate::interior::InteriorMap;
use anyhow::{bail, ensure};
use num_complex::Complex;
use num_integer::Integer;
use rayon::prelude::*;
use std::collections::HashMap;

type C64 = Complex<f64>;

/// Largest number of simultaneous unknowns accepted (Aberth costs its square per sweep).
const MAX_DEGREE: usize = 1 << 13;

/// A post-critically finite parameter.
#[derive(Clone, Copy, Debug)]
pub struct PcfPoint {
    /// Preperiod of 0 (0 = centre)
    pub n: usize,
    /// Period
    pub p: usize,
    pub c: Cx<DD>,
}

impl PcfPoint {
    pub fn c_f64(&self) -> (f64, f64) {
        self.c.to_f64()
    }
}

fn proper_divisors(p: usize) -> impl Iterator<Item = usize> {
    (1..p).filter(move |d| p % d == 0)
}

/// The lower types whose points are also roots of the polynomial of type (n, p).
fn lower_types(n: usize, p: usize) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = proper_divisors(p).map(|d| (n, d)).collect();
    if n >= 2 {
        let g = (n - 1).gcd(&p);
        v.extend((1..=g).filter(|d| g % d == 0).map(|d| (0, d)));
    }
    v
}

/// Exact number of parameters of type (n, p), conjugates counted separately.
pub fn count(n: usize, p: usize) -> usize {
    assert!(p >= 1 && n + p <= 60);
    if n == 1 {
        return 0;
    }
    let degree = if n == 0 { 1usize << (p - 1) } else { 1usize << (n + p - 2) };
    degree - lower_types(n, p).into_iter().map(|(a, b)| count(a, b)).sum::<usize>()
}

/// P′/P at c, for P = φ_p (n = 0) or φ_{n−1+p} + φ_{n−1}. None at an exact root.
fn log_derivative(n: usize, p: usize, c: C64) -> Option<C64> {
    let (last, early) = if n == 0 { (p, 0) } else { (n - 1 + p, n - 1) };
    let (mut z, mut d) = (C64::ZERO, C64::ZERO);
    let (mut z0, mut d0) = (z, d);
    for k in 1..=last {
        d = 2.0 * z * d + 1.0;
        z = z * z + c;
        if k == early {
            (z0, d0) = (z, d);
        }
        if z.norm() > 1e20 {
            // escaped: from here on φ_{k+1} = φ_k² up to rounding, so φ′/φ doubles, and
            // φ_{n−1} is negligible unless it is itself still to come (impossible to
            // cancel then either: φ_last dominates it by a square at least)
            return Some(d / z * 2f64.powi((last - k) as i32));
        }
    }
    let (v, dv) = (z + z0, d + d0);
    (v != C64::ZERO).then(|| dv / v)
}

/// One Newton step for P in double-double.
fn newton_step(n: usize, p: usize, c: Cx<DD>) -> Cx<DD> {
    let one = Cx::from_f64(1.0, 0.0);
    let two = DD::from_f64(2.0);
    let (last, early) = if n == 0 { (p, 0) } else { (n - 1 + p, n - 1) };
    let mut z: Cx<DD> = Cx::from_f64(0.0, 0.0);
    let mut d = z;
    let (mut z0, mut d0) = (z, d);
    for k in 1..=last {
        d = (d * z).scale(two) + one;
        z = z * z + c;
        if k == early {
            (z0, d0) = (z, d);
        }
    }
    (z + z0) / (d + d0)
}

/// All remaining roots by Ehrlich–Aberth, with `known` roots divided out.
fn aberth(n: usize, p: usize, known: &[C64], m: usize) -> anyhow::Result<Vec<C64>> {
    // Start just outside M. The offset breaks the symmetry under conjugation: a
    // symmetric start stays symmetric and cannot separate two real roots.
    let mut x: Vec<C64> = (0..m)
        .map(|i| C64::from_polar(1.5, std::f64::consts::TAU * (i as f64 + 0.3) / m as f64) - 0.5)
        .collect();
    let mut done = vec![false; m];
    for _ in 0..20_000 {
        let step: Vec<C64> = (0..m)
            .into_par_iter()
            .map(|i| {
                if done[i] {
                    return C64::ZERO;
                }
                let Some(mut s) = log_derivative(n, p, x[i]) else { return C64::ZERO };
                for r in known {
                    s -= (x[i] - r).inv();
                }
                for (j, r) in x.iter().enumerate() {
                    if j != i {
                        s -= (x[i] - r).inv();
                    }
                }
                let w = s.inv();
                // keep far-off iterates from being thrown out of the region of M
                if !w.is_finite() { C64::new(1e-3, 1e-3) } else if w.norm() > 0.5 { w * (0.5 / w.norm()) } else { w }
            })
            .collect();
        for i in 0..m {
            x[i] -= step[i];
            done[i] |= step[i].norm() < 1e-13;
        }
        if done.iter().all(|&d| d) {
            return Ok(x);
        }
    }
    bail!("type ({n}, {p}): {} of {m} roots did not converge", done.iter().filter(|d| !**d).count())
}

/// Check that the critical orbit at c has exactly the type (n, p), in double-double.
fn check_type(n: usize, p: usize, c: Cx<DD>) -> anyhow::Result<()> {
    let mut orbit: Vec<Cx<DD>> = vec![Cx::from_f64(0.0, 0.0)];
    for k in 0..n + p {
        orbit.push(orbit[k] * orbit[k] + c);
    }
    let close = (orbit[n + p] - orbit[n]).norm().as_f64();
    let (re, im) = c.to_f64();
    ensure!(close < 1e-18, "c = {re}{im:+}i: |f^{}(0) − f^{n}(0)| = {close:e}", n + p);
    for i in 0..n + p {
        for j in 0..i {
            let d = (orbit[i] - orbit[j]).norm().as_f64();
            ensure!(d > 1e-12, "c = {re}{im:+}i: type smaller than ({n}, {p}), points {j} and {i} agree");
        }
    }
    Ok(())
}

/// Finds points type by type. Lower types are needed again and again, so they are kept.
#[derive(Default)]
pub struct Finder {
    all: HashMap<(usize, usize), Vec<Cx<DD>>>,
}

impl Finder {
    /// All parameters of type (n, p), both halves.
    fn all(&mut self, n: usize, p: usize) -> anyhow::Result<Vec<Cx<DD>>> {
        ensure!(p >= 1, "the period must be at least 1");
        ensure!(n + p <= 40, "type ({n}, {p}) is too large");
        if let Some(v) = self.all.get(&(n, p)) {
            return Ok(v.clone());
        }
        let m = count(n, p);
        ensure!(m <= MAX_DEGREE, "type ({n}, {p}) has {m} points, more than the limit of {MAX_DEGREE}");
        let mut known = Vec::new();
        for (a, b) in lower_types(n, p) {
            known.extend(self.all(a, b)?.iter().map(|c| { let (x, y) = c.to_f64(); C64::new(x, y) }));
        }
        let mut roots = if m == 0 { Vec::new() } else { aberth(n, p, &known, m)? }
            .into_par_iter()
            .map(|r| {
                let mut c: Cx<DD> = Cx::from_f64(r.re, r.im);
                for _ in 0..6 {
                    c = c - newton_step(n, p, c);
                }
                // exact zeros for real points
                if c.im.as_f64().abs() < 1e-20 {
                    c.im = DD::from_f64(0.0);
                }
                if c.re.as_f64().abs() < 1e-20 {
                    c.re = DD::from_f64(0.0);
                }
                check_type(n, p, c).map(|_| c)
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        roots.sort_by(|a, b| a.to_f64().partial_cmp(&b.to_f64()).unwrap());
        for (i, a) in roots.iter().enumerate() {
            for b in roots[i + 1..].iter().take_while(|b| b.re.as_f64() - a.re.as_f64() < 1e-12) {
                ensure!((*a - *b).norm().as_f64() > 1e-12, "type ({n}, {p}): a root was found twice");
            }
        }
        self.all.insert((n, p), roots.clone());
        Ok(roots)
    }

    /// All parameters of type (n, p) with Im c ≥ 0: one of each conjugate pair.
    /// Sorted by Re c, then Im c.
    pub fn find(&mut self, n: usize, p: usize) -> anyhow::Result<Vec<PcfPoint>> {
        let all = self.all(n, p)?;
        let sign = |s: f64| all.iter().filter(|c| c.im.as_f64() * s > 0.0).count();
        ensure!(sign(1.0) == sign(-1.0), "type ({n}, {p}): roots are not symmetric under conjugation");
        Ok(all.into_iter().filter(|c| c.im.as_f64() >= 0.0).map(|c| PcfPoint { n, p, c }).collect())
    }
}

/// External angles of a point, reduced, in increasing order:
/// the characteristic pair θ₋, θ₊ of a centre's component (only 0 for c = 0), or all
/// angles whose rays land at a Misiurewicz point.
///
/// At a Misiurewicz point these angles have preperiod n − 1 and period m·p for an unknown
/// m ≥ 1, i.e. denominator 2^{n−1}(2^{mp} − 1). Denominators up to `max_den` are
/// searched; Ok(None) if no ray is found among them.
pub fn external_angles(pt: &PcfPoint, max_den: u64) -> anyhow::Result<Option<Vec<(u64, u64)>>> {
    let c = pt.c_f64();
    let reduce = |a: u64, b: u64| (a / a.gcd(&b), b / a.gcd(&b));
    if pt.n == 0 {
        if pt.p == 1 {
            return Ok(Some(vec![(0, 1)]));
        }
        if pt.p >= 63 || (1u64 << pt.p) - 1 > max_den {
            return Ok(None);
        }
        let arc = InteriorMap::new(c)?.characteristic_arc().map_err(|e| anyhow::anyhow!("c = {}{:+}i: {e}", c.0, c.1))?;
        return Ok(Some(vec![reduce(arc.minus, arc.den), reduce(arc.plus, arc.den)]));
    }
    let pre = pt.n - 1;
    for m in 1.. {
        let q = m * pt.p;
        if pre + q >= 62 || ((1u64 << q) - 1) << pre > max_den {
            return Ok(None);
        }
        let den = ((1u64 << q) - 1) << pre;
        let nums: Vec<u64> = (0..den).filter(|&k| angle_orbit_type(k, den) == (pre, q)).collect();
        if nums.is_empty() {
            continue;
        }
        let keep = Keep::default();
        let lr = exray::trace_to_landing::<f64>(c, den, &nums, &keep, &RayConfig::default(), 1e-7);
        let at: Vec<(u64, u64)> = nums
            .iter()
            .zip(&lr.landing)
            .filter(|(_, l)| l.is_some_and(|l| (l.z.0 - c.0).hypot(l.z.1 - c.1) < 1e-9))
            .map(|(&k, _)| reduce(k, den))
            .collect();
        // all rays at a landing point have the same period
        if !at.is_empty() {
            return Ok(Some(at));
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).hypot(a.1 - b.1) < 1e-9
    }

    #[test]
    fn counts() {
        // OEIS A000740: period-p components
        let centres: Vec<usize> = (1..=10).map(|p| count(0, p)).collect();
        assert_eq!(centres, [1, 1, 3, 6, 15, 27, 63, 120, 252, 495]);
        assert_eq!((count(1, 3), count(2, 1), count(2, 2), count(3, 1)), (0, 1, 2, 3));
    }

    #[test]
    fn known_points() {
        let mut f = Finder::default();
        let mut one = |n, p| f.find(n, p).unwrap().iter().map(|q| q.c_f64()).collect::<Vec<_>>();
        assert_eq!(one(0, 1), [(0.0, 0.0)]);
        assert_eq!(one(0, 2), [(-1.0, 0.0)]);
        let p3 = one(0, 3);
        assert!(p3.len() == 2 && near(p3[0], (-1.7548776662466927, 0.0)) && near(p3[1], (-0.12256116687665362, 0.7448617666197442)));
        assert!(one(1, 4).is_empty());
        assert_eq!(one(2, 1), [(-2.0, 0.0)]);
        assert_eq!(one(2, 2), [(0.0, 1.0)]);
    }

    /// `find` itself checks type, distinctness and the total number.
    #[test]
    fn all_types_complete() {
        let mut f = Finder::default();
        for (n, p) in (1..=10).map(|p| (0, p)).chain((2..=6).flat_map(|n| (1..=5).map(move |p| (n, p)))) {
            let v = f.find(n, p).unwrap();
            let real = v.iter().filter(|q| q.c_f64().1 == 0.0).count();
            assert_eq!(2 * v.len() - real, count(n, p), "({n}, {p})");
        }
    }

    #[test]
    fn known_angles() {
        let mut f = Finder::default();
        let mut ang = |n, p| f.find(n, p).unwrap().iter().map(|q| external_angles(q, 4096).unwrap().unwrap()).collect::<Vec<_>>();
        assert_eq!(ang(0, 3), [vec![(3, 7), (4, 7)], vec![(1, 7), (2, 7)]]);
        assert_eq!(ang(2, 1), [vec![(1, 2)]]);
        assert_eq!(ang(2, 2), [vec![(1, 6)]]);
        // the real band-merging point, and the landing point of 1/4 in the 1/3 limb
        assert_eq!(ang(3, 1), [vec![(5, 12), (7, 12)], vec![(1, 4)]]);
    }

    /// Every period-p angle belongs to exactly one component.
    #[test]
    fn centre_angles_partition() {
        let mut f = Finder::default();
        for p in 2..=7usize {
            let den = (1u64 << p) - 1;
            let mut seen: Vec<u64> = Vec::new();
            for q in f.find(0, p).unwrap() {
                let a = external_angles(&q, 4096).unwrap().unwrap();
                let nums: Vec<u64> = a.iter().map(|&(a, b)| a * (den / b)).collect();
                seen.extend(&nums);
                if q.c_f64().1 > 0.0 {
                    seen.extend(nums.iter().map(|k| den - k));
                }
            }
            seen.sort_unstable();
            let want: Vec<u64> = (0..den).filter(|&k| angle_orbit_type(k, den) == (0, p)).collect();
            assert_eq!(seen, want, "period {p}");
        }
    }

    /// Every angle of preperiod n − 1 and period p lands at exactly one Misiurewicz
    /// point, of type (n, d) with d | p.
    #[test]
    fn misiurewicz_angles_partition() {
        let mut f = Finder::default();
        for (n, p) in [(2, 2), (2, 3), (2, 4), (3, 1), (3, 2), (3, 3), (3, 4), (4, 2), (4, 3), (5, 2), (4, 4)] {
            let den = ((1u64 << p) - 1) << (n - 1);
            let mut seen: Vec<u64> = Vec::new();
            for d in (1..=p).filter(|d| p % d == 0) {
                for q in f.find(n, d).unwrap() {
                    let Some(a) = external_angles(&q, 4096).unwrap() else { continue };
                    if angle_orbit_type(a[0].0, a[0].1) != (n - 1, p) {
                        continue;
                    }
                    let nums: Vec<u64> = a.iter().map(|&(a, b)| a * (den / b)).collect();
                    seen.extend(&nums);
                    if q.c_f64().1 > 0.0 {
                        seen.extend(nums.iter().map(|k| den - k));
                    }
                }
            }
            seen.sort_unstable();
            let want: Vec<u64> = (0..den).filter(|&k| angle_orbit_type(k, den) == (n - 1, p)).collect();
            assert_eq!(seen, want, "({n}, {p})");
        }
    }
}
