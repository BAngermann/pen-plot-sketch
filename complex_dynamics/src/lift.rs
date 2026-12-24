//! External rays by lifting, at angles of (almost) unlimited resolution.
//!
//! R_θ is one of the two preimages of R_2θ under f(z) = z² + c. Given R_2θ as a list of
//! points, R_θ is ±√(w − c) along it, with the sign fixed by continuity from the top,
//! where R_θ is computed directly ([`exray::initial_point`]). So all rays with angles
//! n/(odd·2^b) follow from the rays k/odd, which the certified engine traces to their
//! landing points. The work per ray does not depend on b. Tracing by levels
//! ([`exray::trace_rays`]) needs about 64·b steps for each ray and u64 angles.
//!
//! This matters at branch points with a multiplier |λ| near 1. There the distance of
//! the ray end from the branch point shrinks by 1/|λ| per angle bit, so 0.05 mm on
//! paper can take several hundred bits.
//!
//! Accuracy: every stored point is a lift of a stored point, never of a chord, so
//! thinning the polylines adds no error along the orbit. The sign is certain as long as
//! consecutive points w_a, w_b satisfy q = |w_b − w_a| / |w_a − c| < 1. To keep q small
//! in all later lifts, steps are at most a fixed fraction of the distance to the critical
//! orbit c, f(c), f²(c), … Away from it, lifting is a contraction, so this survives
//! lifting. It matters most for Misiurewicz c, where rays land at c.
//!
//! The search for angles needs only the ray ends. These are exact for any thinning, so it
//! uses coarse polylines ([`Search`]); [`RayTree::ensure`] then computes the chosen rays
//! finely and keeps no others.

use crate::dd::{Cx, DD};
use crate::exray::{self, Keep, RayConfig};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

const LIMBS: usize = 16;
/// Resolution of [`Angle`]: multiples of 2^-ANGLE_BITS/odd.
pub const ANGLE_BITS: u32 = 64 * LIMBS as u32;
/// Largest step of the polylines that are lifted, relative to the distance from the
/// critical orbit: for drawing, and where only the ends are needed.
const FINE_STEP: f64 = 0.05;
const COARSE_STEP: f64 = 0.1;
/// A new ray must end this fraction of the gap away from both neighbours.
const BALANCE: f64 = 0.25;

/// The angle (k + x)/odd turns, 0 ≤ k < odd, x ∈ [0, 1) a binary fraction. `odd` is
/// kept outside. The order is the order of the angles.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Angle {
    pub k: u64,
    /// x, most significant limb first
    x: [u64; LIMBS],
}

impl Angle {
    /// n/(odd·2^s)
    pub fn new(n: u64, s: u32) -> Self {
        debug_assert!(s < 64);
        let mut x = [0; LIMBS];
        if s > 0 {
            x[0] = n << (64 - s);
        }
        Angle { k: n >> s, x }
    }

    /// a/b turns, if it is a multiple of 1/(odd·2^63)
    pub fn from_fraction(a: u64, b: u64, odd: u64) -> Option<Self> {
        let s = b.trailing_zeros();
        let n = (a % b) as u128 * odd as u128;
        let b_odd = (b >> s) as u128;
        let n = n.is_multiple_of(b_odd).then_some(n / b_odd)?;
        (s < 64).then(|| Angle { k: (n >> s) as u64, x: Angle::new((n & ((1u128 << s) - 1)) as u64, s).x })
    }

    /// Number of binary digits of x.
    pub fn bits(&self) -> u32 {
        match self.x.iter().rposition(|&l| l != 0) {
            Some(i) => 64 * (i as u32 + 1) - self.x[i].trailing_zeros(),
            None => 0,
        }
    }

    /// 2θ mod 1
    pub fn double(&self, odd: u64) -> Self {
        let mut x = [0; LIMBS];
        for i in 0..LIMBS {
            x[i] = self.x[i] << 1 | self.x.get(i + 1).map_or(0, |l| l >> 63);
        }
        let k = 2 * self.k + (self.x[0] >> 63);
        Angle { k: if k >= odd { k - odd } else { k }, x }
    }

    /// Midpoint of the arc from `self` counterclockwise to `to` (the whole circle if
    /// they are equal); None if it needs more than `max_bits` binary digits.
    pub fn midpoint(&self, to: &Self, odd: u64, max_bits: u32) -> Option<Self> {
        // sum of both, with `to` unrolled past self
        let turn = if to <= self { odd as u128 } else { 0 };
        let mut x = [0; LIMBS];
        let mut carry = 0u128;
        for i in (0..LIMBS).rev() {
            let t = self.x[i] as u128 + to.x[i] as u128 + carry;
            x[i] = t as u64;
            carry = t >> 64;
        }
        let k = self.k as u128 + to.k as u128 + turn + carry;
        if x[LIMBS - 1] & 1 == 1 {
            return None;
        }
        let mut h = [0; LIMBS];
        for i in 0..LIMBS {
            h[i] = x[i] >> 1 | if i == 0 { (k as u64 & 1) << 63 } else { x[i - 1] << 63 };
        }
        let m = Angle { k: ((k >> 1) % odd as u128) as u64, x: h };
        (m.bits() <= max_bits).then_some(m)
    }

    /// The numerator over odd·2^s, rounded down.
    pub fn numerator(&self, s: u32) -> u64 {
        debug_assert!(s < 64);
        if s == 0 { self.k } else { self.k << s | self.x[0] >> (64 - s) }
    }

    /// Sort key that spreads consecutive angles of the same `bits()` evenly over the
    /// circle: the binary digits, last one first.
    pub fn bit_reversed(&self) -> ([u64; LIMBS], u64) {
        let mut r = self.x;
        r.reverse();
        r.iter_mut().for_each(|l| *l = l.reverse_bits());
        (r, self.k.reverse_bits())
    }
}

/// Bisect the arcs between neighbouring angles whose ray ends are further apart than
/// `threshold`, widest first, up to `max_rays` angles with at most `max_bits` binary
/// digits. `angles` must be sorted; `ends_of` returns the ray ends of new angles.
/// Returns the sorted angles and the widest gap left.
///
/// Each pass takes the gaps within a factor 2 of the widest. Bisecting all of them
/// would spend `max_rays` on gaps that are nearly fine already, and leave wide ones at
/// branch points with |λ| near 1. There a bisection narrows a gap only by 1/|λ|: the
/// midpoint ends almost where one of the neighbours does. Such a midpoint is not added.
/// Instead the wide half is bisected further until a ray ends at least `BALANCE` of the
/// gap away from both neighbours.
pub fn refine_widest(
    mut angles: Vec<Angle>,
    odd: u64,
    threshold: f64,
    max_rays: usize,
    max_bits: u32,
    ends_of: &mut dyn FnMut(&[Angle]) -> Vec<(f64, f64)>,
) -> (Vec<Angle>, f64) {
    let mut ends = ends_of(&angles);
    let mut closed: HashSet<Angle> = HashSet::new();
    loop {
        let m = angles.len();
        let mut widest = 0.0f64;
        let mut open: Vec<(f64, usize)> = Vec::new();
        for i in 0..m {
            let j = (i + 1) % m;
            let w = (ends[i].0 - ends[j].0).hypot(ends[i].1 - ends[j].1);
            widest = widest.max(w);
            if w > threshold || m == 1 {
                open.push((w, i));
            }
        }
        open.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        // (gap, its first ray, arc still searched)
        let mut search: Vec<(f64, usize, Angle, Angle)> = Vec::new();
        let mut cut = None;
        for &(w, i) in &open {
            if search.len() >= max_rays.saturating_sub(m) || cut.is_some_and(|c| w < c) {
                break;
            }
            let (a, b) = (angles[i], angles[(i + 1) % m]);
            if !closed.contains(&a) {
                cut.get_or_insert(0.5 * w);
                search.push((w, i, a, b));
            }
        }
        if search.is_empty() {
            return (angles, widest);
        }
        let mut new: Vec<(Angle, (f64, f64))> = Vec::new();
        while !search.is_empty() {
            let mut mid = Vec::with_capacity(search.len());
            search.retain(|&(_, i, a, b)| match a.midpoint(&b, odd, max_bits) {
                Some(q) => {
                    mid.push(q);
                    true
                }
                None => {
                    // resolution used up; the gap stays
                    closed.insert(angles[i]);
                    false
                }
            });
            let mid_ends = ends_of(&mid);
            search = search
                .into_iter()
                .zip(mid.into_iter().zip(mid_ends))
                .filter_map(|((w, i, a, b), (q, e))| {
                    let dist = |o: (f64, f64)| (e.0 - o.0).hypot(e.1 - o.1);
                    let (da, db) = (dist(ends[i]), dist(ends[(i + 1) % m]));
                    if da.min(db) >= BALANCE * w || m == 1 {
                        new.push((q, e));
                        None
                    } else if da < db {
                        Some((w, i, q, b))
                    } else {
                        Some((w, i, a, q))
                    }
                })
                .collect();
        }
        let mut merged: Vec<(Angle, (f64, f64))> = angles.into_iter().zip(ends).chain(new).collect();
        merged.sort_by_key(|e| e.0);
        (angles, ends) = merged.into_iter().unzip();
    }
}

/// The refinement used before [`refine_widest`]: each pass bisects *all* arcs whose ray
/// ends are further apart than `threshold`, and a pass that would exceed `max_rays` ends
/// it. The rays gather where a few passes suffice, and the surroundings of weakly
/// repelling branch points stay light. Kept for that look.
pub fn refine_all(
    mut angles: Vec<Angle>,
    odd: u64,
    threshold: f64,
    max_rays: usize,
    max_bits: u32,
    ends_of: &mut dyn FnMut(&[Angle]) -> Vec<(f64, f64)>,
) -> (Vec<Angle>, f64) {
    let mut ends = ends_of(&angles);
    loop {
        let m = angles.len();
        let gap = |i: usize| (ends[i].0 - ends[(i + 1) % m].0).hypot(ends[i].1 - ends[(i + 1) % m].1);
        let widest = (0..m).map(gap).fold(0.0, f64::max);
        let new: Option<Vec<Angle>> =
            (0..m).filter(|&i| gap(i) > threshold).map(|i| angles[i].midpoint(&angles[(i + 1) % m], odd, max_bits)).collect();
        // None: the resolution is used up
        let Some(new) = new.filter(|n| !n.is_empty() && m + n.len() <= max_rays) else { return (angles, widest) };
        let new_ends = ends_of(&new);
        let mut merged: Vec<(Angle, (f64, f64))> =
            angles.into_iter().zip(ends).chain(new.into_iter().zip(new_ends)).collect();
        merged.sort_by_key(|e| e.0);
        (angles, ends) = merged.into_iter().unzip();
    }
}

/// A ray from far out to its landing point.
#[derive(Clone, Default)]
pub struct LiftedRay {
    pub z: Vec<(f64, f64)>,
    /// log₂ of the potential at each point of `z`. The landing point carries the value of
    /// the point before it.
    pub lv: Vec<f64>,
    /// Distance between the last two points: the part closed by a straight segment to
    /// the landing point. Where that is unknown, a bound on the distance to it.
    pub gap: f64,
    /// Largest q of all lifting steps (see the module comment); below 1 the signs are
    /// certain. Steps within tol² of c are not counted: their lifts are within tol of 0,
    /// whatever the sign.
    pub max_q: f64,
}

impl LiftedRay {
    pub fn end(&self) -> (f64, f64) {
        *self.z.last().unwrap()
    }
}

/// Rays n/(odd·2^b) of one c, computed on demand.
pub struct RayTree {
    c: (f64, f64),
    odd: u64,
    cfg: RayConfig,
    dd: bool,
    tol: f64,
    /// c, f(c), f²(c), … up to the first repetition
    critical_orbit: Vec<(f64, f64)>,
    /// the periodic rays k/odd; false: landing point not found
    base: HashMap<u64, (LiftedRay, bool)>,
    /// the rays asked for, thinned for drawing (see [`thin`])
    pub rays: HashMap<Angle, LiftedRay>,
    pub base_certified: bool,
    pub base_max_q: f64,
}

/// Coarse polylines of the rays met while searching for angles.
#[derive(Default)]
pub struct Search {
    rays: HashMap<Angle, LiftedRay>,
}

impl RayTree {
    /// `odd`: odd part of the denominator. `tol`: end tolerance (z-units).
    pub fn new(c: (f64, f64), odd: u64, cfg: &RayConfig, dd: bool, tol: f64) -> Self {
        assert!(odd % 2 == 1);
        let mut cfg = cfg.clone();
        cfg.samples_per_doubling = cfg.samples_per_doubling.max(16);
        let mut critical_orbit = vec![c];
        while critical_orbit.len() < 200 {
            let z = *critical_orbit.last().unwrap();
            let w = (z.0 * z.0 - z.1 * z.1 + c.0, 2.0 * z.0 * z.1 + c.1);
            if w.0.hypot(w.1) > 4.0 || critical_orbit.iter().any(|p| (p.0 - w.0).hypot(p.1 - w.1) < 1e-7) {
                break;
            }
            critical_orbit.push(w);
        }
        RayTree {
            c, odd, cfg, dd, tol, critical_orbit,
            base: HashMap::new(), rays: HashMap::new(), base_certified: true, base_max_q: 0.0,
        }
    }

    /// Those of `angles` and their forward orbits that `have` does not hold, by number of
    /// binary digits. Traces the periodic rays they run into. Fails if one of these is cut
    /// at a precritical point (only for c ∉ M or beyond precision).
    fn closure(&mut self, angles: &[Angle], have: &HashMap<Angle, LiftedRay>) -> Result<Vec<Vec<Angle>>, String> {
        let mut levels: Vec<Vec<Angle>> = vec![Vec::new()];
        let mut seen: HashSet<Angle> = HashSet::new();
        for &a0 in angles {
            let mut a = a0;
            while !have.contains_key(&a) && seen.insert(a) {
                let b = a.bits() as usize;
                if levels.len() <= b {
                    levels.resize(b + 1, Vec::new());
                }
                levels[b].push(a);
                if b == 0 {
                    break; // periodic; the engine finds its orbit itself
                }
                a = a.double(self.odd);
            }
        }
        let new: Vec<u64> = levels[0].iter().map(|a| a.k).filter(|k| !self.base.contains_key(k)).collect();
        self.trace_base(&new)?;
        Ok(levels)
    }

    /// The ends of the rays `angles`.
    pub fn ends(&mut self, search: &mut Search, angles: &[Angle]) -> Result<Vec<(f64, f64)>, String> {
        for (b, level) in self.closure(angles, &search.rays)?.into_iter().enumerate() {
            let rays: Vec<LiftedRay> = level
                .par_iter()
                .map(|a| {
                    if b == 0 {
                        let r = &self.base[&a.k].0;
                        self.thinned(COARSE_STEP, r.z.iter().copied().zip(r.lv.iter().copied()), r)
                    } else {
                        self.lift(a, &search.rays[&a.double(self.odd)], COARSE_STEP)
                    }
                })
                .collect();
            search.rays.extend(level.into_iter().zip(rays));
        }
        Ok(angles.iter().map(|a| search.rays[a].end()).collect())
    }

    /// Compute the rays `angles` into `rays`, unless present. Fails like [`Self::ends`].
    pub fn ensure(&mut self, angles: &[Angle]) -> Result<(), String> {
        let wanted: HashSet<Angle> = angles.iter().filter(|a| !self.rays.contains_key(a)).copied().collect();
        let list: Vec<Angle> = wanted.iter().copied().collect();
        // The rays of one level are lifted from those of the level before. Stored rays are
        // thinned, so they cannot serve as parents.
        let mut above: HashMap<Angle, LiftedRay> = HashMap::new();
        for (b, level) in self.closure(&list, &HashMap::new())?.into_iter().enumerate() {
            let rays: Vec<(LiftedRay, Option<LiftedRay>)> = level
                .par_iter()
                .map(|a| {
                    let r = if b == 0 {
                        self.base[&a.k].0.clone()
                    } else {
                        self.lift(a, &above[&a.double(self.odd)], FINE_STEP)
                    };
                    let kept = wanted.contains(a).then(|| thin(&r, self.tol / 50.0));
                    (r, kept)
                })
                .collect();
            above.clear();
            for (a, (r, kept)) in level.into_iter().zip(rays) {
                above.insert(a, r);
                if let Some(k) = kept {
                    self.rays.insert(a, k);
                }
            }
        }
        Ok(())
    }

    fn trace_base(&mut self, nums: &[u64]) -> Result<(), String> {
        if nums.is_empty() {
            return Ok(());
        }
        // A preimage of a ray passing near c loses half the digits of its end (√), so
        // ask for the square of the tolerance.
        let tol = self.tol.min(0.1 * self.tol * self.tol).max(1e-12);
        let keep = Keep { full: (0..nums.len()).collect(), min_step: tol / 20.0, ..Default::default() };
        let lr = if self.dd {
            exray::trace_to_landing::<DD>(self.c, self.odd, nums, &keep, &self.cfg, tol)
        } else {
            exray::trace_to_landing::<f64>(self.c, self.odd, nums, &keep, &self.cfg, tol)
        };
        self.base_certified &= lr.set.stats.uncertified == 0;
        self.base_max_q = self.base_max_q.max(lr.set.stats.max_q);
        if lr.set.rays.iter().any(|r| r.crash_level.is_some()) {
            return Err("a periodic ray is cut at a precritical point".into());
        }
        for (i, r) in lr.set.rays.into_iter().enumerate() {
            let landing = lr.landing[i].as_ref().map(|l| l.z);
            let last = r.end_log2_potential;
            let tail = [Some(r.end), landing].into_iter().flatten().map(|p| (p, last));
            let head = LiftedRay { gap: lr.gap[i], ..Default::default() };
            let ray = self.thinned(FINE_STEP, r.z.iter().copied().zip(r.z_log2_potential.iter().copied()).chain(tail), &head);
            self.base.insert(nums[i], (ray, landing.is_some()));
        }
        Ok(())
    }

    /// Lift the ray at 2a to the one at a.
    fn lift(&self, a: &Angle, parent: &LiftedRay, step: f64) -> LiftedRay {
        let s_per = self.cfg.samples_per_doubling;
        let top = self.cfg.top_potential.log2();
        // Potentials between V₀ and V₀/2, above the lift of the parent's first point.
        // Rounding the angle to 52 bits moves these points by less than 1e-13.
        let s = 51 - ((self.odd as f64).log2().ceil() as u32).min(51);
        let (n, den) = (a.numerator(s), self.odd << s);
        let c = Cx::<f64>::new(self.c.0, self.c.1);
        let mut pts: Vec<((f64, f64), f64)> = Vec::with_capacity(s_per + parent.z.len());
        for j in 0..s_per {
            let l = top - j as f64 / s_per as f64;
            pts.push((exray::initial_point(n, den, l.exp2(), c).0.to_f64(), l));
        }
        let mut prev = pts.last().unwrap().0;
        let mut max_q = parent.max_q;
        let m = parent.z.len();
        for (i, (w, l)) in parent.z.iter().zip(&parent.lv).enumerate() {
            let r = (Cx::<f64>::new(w.0, w.1) - c).sqrt();
            prev = if r.re * prev.0 + r.im * prev.1 < 0.0 { (-r.re, -r.im) } else { (r.re, r.im) };
            pts.push((prev, l - 1.0));
            if i > 0 && i + 1 < m {
                let v = parent.z[i - 1];
                let dc = (v.0 - self.c.0).hypot(v.1 - self.c.1);
                if dc > self.tol * self.tol {
                    max_q = max_q.max((w.0 - v.0).hypot(w.1 - v.1) / dc);
                }
            }
        }
        let (e, v) = (prev, pts[pts.len() - 2].0);
        let gap = if self.lands(a) {
            (e.0 - v.0).hypot(e.1 - v.1)
        } else {
            parent.gap / (2.0 * e.0.hypot(e.1))
        };
        self.thinned(step, pts.into_iter(), &LiftedRay { gap, max_q, ..Default::default() })
    }

    /// Does the periodic ray that `a` runs into have a known landing point?
    fn lands(&self, a: &Angle) -> bool {
        if self.base.values().all(|b| b.1) {
            return true;
        }
        let mut a = *a;
        while a.bits() > 0 {
            a = a.double(self.odd);
        }
        self.base.get(&a.k).is_some_and(|b| b.1)
    }

    /// A polyline for further lifting: leaves out points within `step`·(distance to the
    /// critical orbit) of the last one kept. The last two points always stay. `like`
    /// supplies gap and max_q.
    fn thinned(&self, step: f64, pts: impl Iterator<Item = ((f64, f64), f64)>, like: &LiftedRay) -> LiftedRay {
        let min_step = if step == FINE_STEP { self.tol / 20.0 } else { f64::INFINITY };
        let floor = 0.01 * self.tol.min(self.tol * self.tol);
        let mut out = LiftedRay { gap: like.gap, max_q: like.max_q, ..Default::default() };
        let mut held: Option<((f64, f64), f64)> = None;
        let mut it = pts.peekable();
        while let Some((p, l)) = it.next() {
            let far = out.z.last().is_none_or(|q| {
                let d = self.critical_orbit.iter().map(|o| (p.0 - o.0).hypot(p.1 - o.1)).fold(f64::INFINITY, f64::min);
                (p.0 - q.0).hypot(p.1 - q.1) > min_step.min(step * d).max(floor)
            });
            if far || it.peek().is_none() {
                if it.peek().is_none() {
                    if let Some((h, hl)) = held {
                        out.z.push(h);
                        out.lv.push(hl);
                    }
                }
                out.z.push(p);
                out.lv.push(l);
                held = None;
            } else {
                held = Some((p, l));
            }
        }
        out
    }
}

/// Thin a ray for drawing: at every potential the result stays within `eps` of `r`
/// (`eps`·|z|² beyond |z| = 1), so that level sets read off it are accurate as well.
fn thin(r: &LiftedRay, eps: f64) -> LiftedRay {
    let n = r.z.len();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = Vec::new();
    if n > 2 {
        keep[n - 2] = true;
        stack.push((0, n - 2));
    }
    while let Some((i, j)) = stack.pop() {
        let (a, b, h) = (r.z[i], r.z[j], r.lv[i] - r.lv[j]);
        let (mut worst, mut at) = (1.0, 0);
        for k in i + 1..j {
            let t = if h > 0.0 { (r.lv[i] - r.lv[k]) / h } else { 1.0 };
            let p = r.z[k];
            let d = (p.0 - a.0 - t * (b.0 - a.0)).hypot(p.1 - a.1 - t * (b.1 - a.1));
            let e = d / (eps * (p.0 * p.0 + p.1 * p.1).max(1.0));
            if e > worst {
                (worst, at) = (e, k);
            }
        }
        if at > 0 {
            keep[at] = true;
            stack.push((i, at));
            stack.push((at, j));
        }
    }
    let pick = |v: &[(f64, f64)]| v.iter().zip(&keep).filter(|k| *k.1).map(|k| *k.0).collect();
    LiftedRay {
        z: pick(&r.z),
        lv: r.lv.iter().zip(&keep).filter(|k| *k.1).map(|k| *k.0).collect(),
        gap: r.gap,
        max_q: r.max_q,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angle_arithmetic() {
        // 5/12 = (1 + 1/4)/3
        let a = Angle::from_fraction(5, 12, 3).unwrap();
        assert_eq!(a, Angle::new(5, 2));
        assert_eq!((a.k, a.bits(), a.numerator(4)), (1, 2, 20));
        assert_eq!(a.double(3), Angle::from_fraction(5, 6, 3).unwrap());
        assert_eq!(a.double(3).double(3), Angle::from_fraction(2, 3, 3).unwrap());
        assert!(Angle::from_fraction(1, 5, 3).is_none());
        // midpoints, also across 0 and of the whole circle
        let f = |n, d| Angle::from_fraction(n, d, 3).unwrap();
        assert_eq!(f(1, 3).midpoint(&f(2, 3), 3, 9), Some(f(1, 2)));
        assert_eq!(f(11, 12).midpoint(&f(1, 6), 3, 9), Some(f(1, 24)));
        assert_eq!(f(0, 1).midpoint(&f(0, 1), 3, 9), Some(f(1, 2)));
        assert_eq!(f(0, 1).midpoint(&f(1, 6), 3, 1), None);
        // to the resolution limit and back
        let (mut lo, hi) = (f(1, 3), f(2, 3));
        let mut n = 0;
        while let Some(m) = lo.midpoint(&hi, 3, ANGLE_BITS) {
            assert!(lo < m && m < hi);
            lo = m;
            n += 1;
        }
        assert_eq!((n, lo.bits()), (ANGLE_BITS, ANGLE_BITS));
        for _ in 0..ANGLE_BITS {
            lo = lo.double(3);
        }
        assert_eq!(lo.bits(), 0);
    }

    /// Lifted rays agree with the engine's, landing points included.
    #[test]
    fn lifts_match_engine() {
        let tol = 1e-4;
        for (c, odd) in [((-0.12256116687665362, 0.7448617666197442), 7u64), ((0.0, 1.0), 3), ((0.4445568792550437, 0.40993310830098434), 1)] {
            let s = 7;
            let den = odd << s;
            let nums: Vec<u64> = (0..den).collect();
            let cfg = RayConfig::default();
            let keep = Keep { full: (0..nums.len()).collect(), ..Default::default() };
            let lr = exray::trace_to_landing::<DD>(c, den, &nums, &keep, &cfg, 1e-6);
            let mut t = RayTree::new(c, odd, &cfg, true, tol);
            let angles: Vec<Angle> = nums.iter().map(|&n| Angle::new(n, s)).collect();
            let coarse = t.ends(&mut Search::default(), &angles).unwrap();
            t.ensure(&angles).unwrap();
            for (i, a) in angles.iter().enumerate() {
                let (r, e) = (&t.rays[a], &lr.set.rays[i]);
                assert!(r.max_q < 0.5, "{}", r.max_q);
                assert!(r.gap <= tol, "gap {:e}", r.gap);
                let d = (r.end().0 - e.end.0).hypot(r.end().1 - e.end.1);
                let f = (r.end().0 - coarse[i].0).hypot(r.end().1 - coarse[i].1);
                assert!(f < 1e-7, "c {c:?} angle {i}/{den}: coarse end {f:e} off");
                assert!(d < 2e-6, "c {c:?} angle {i}/{den}: ends {d:e} apart");
                // same points at the same potentials
                for (p, l) in r.z.iter().zip(&r.lv).take(r.z.len() - 1) {
                    let j = (2.0 - l) * 64.0;
                    if let Some(q) = e.z.get(j.round() as usize).filter(|_| !e.decimated && j.fract() == 0.0) {
                        assert!((p.0 - q.0).hypot(p.1 - q.1) < 1e-10 * p.0.hypot(p.1).max(1.0), "angle {i}/{den}, level {j}");
                    }
                }
            }
        }
    }

    /// Period-5 centre: α has |λ| = 1.04, so 0.001 from it needs ~150 bits.
    #[test]
    fn reaches_weakly_repelling_branch_point() {
        let c = (0.3795135880159237, 0.3349323055974976);
        let mut t = RayTree::new(c, 31, &RayConfig::default(), true, 1e-3);
        let base: Vec<Angle> = (0..31 * 8).map(|n| Angle::new(n, 3)).collect();
        let mut search = Search::default();
        let mut ends = |a: &[Angle]| t.ends(&mut search, a).unwrap();
        let (_, w52) = refine_widest(base.clone(), 31, 2e-2, 20000, 44, &mut ends);
        let (angles, w) = refine_widest(base, 31, 2e-2, 20000, ANGLE_BITS, &mut ends);
        assert!(w <= 2e-2, "{w}");
        assert!(w52 > 2e-2, "{w52}");
        assert!(angles.windows(2).all(|p| p[0] < p[1]));
        // coarse and fine polylines have the same ends, and safe signs
        let coarse = t.ends(&mut search, &angles).unwrap();
        t.ensure(&angles).unwrap();
        for (a, e) in angles.iter().zip(coarse) {
            let f = t.rays[a].end();
            assert!((e.0 - f.0).hypot(e.1 - f.1) < 1e-12);
            assert!(t.rays[a].max_q < 0.5 && search.rays[a].max_q < 0.9, "{} {}", t.rays[a].max_q, search.rays[a].max_q);
        }
    }
}
