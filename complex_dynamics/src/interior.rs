//! Interior Riemann maps of the bounded Fatou components of a hyperbolic z² + c (any
//! hyperbolic component of the Mandelbrot set: main cardioid, rabbit, airplane, …),
//! interior rays, and the conformal welding with the exterior.
//!
//! # Model
//!
//! c has an attracting cycle z*₀ → z*₁ → … → z*_{p−1} → z*₀ of period p, with
//! multiplier λ = Π 2z*ⱼ, |λ| < 1. Its Fatou components are U₀ ∋ 0 (critical point),
//! U₁ ∋ c (critical value), …, U_{p−1}. The map f : U₀ → U₁ has degree 2; every other
//! f : Uⱼ → Uⱼ₊₁ is conformal. Let φ₀ : U₀ → 𝔻 be the Riemann map with φ₀(z*₀) = 0 and
//! φ₀(r₀) = 1, where r₀ is the unique fixed point of f^p on ∂U₀ (the root). Define
//! φⱼ on the other components by φⱼ₊₁∘f = φⱼ (j ≠ 0). Then φ₁∘f = B∘φ₀ with the
//! degree-2 Blaschke product
//!
//! ```text
//!     B(w) = u·w·(w + a)/(1 + ā·w),    u = (1−λ)/(1−λ̄),   a = λ·ū,
//! ```
//!
//! fixed by B(0) = 0, B′(0) = λ and B(1) = 1; φⱼ∘f^p = B∘φⱼ for every j. In φ
//! coordinates one step of f is the identity, except U₀ → U₁, which is B. The
//! *interior ray* of angle s in Uⱼ is φⱼ⁻¹([0,1)·e^{2πis}), the hyperbolic geodesic from
//! z*ⱼ to ∂Uⱼ. For c in the main cardioid p = 1, U₀ = U₁ = K° and J = ∂U₀.
//!
//! # Welding
//!
//! On the circle, b = B|S¹ is an expanding degree-2 covering
//! (|B′| = 1 + (1−|a|²)/|ζ+a|² > 1). Interior angles are coded by *symbolic angles*
//! σ ∈ ℝ/ℤ: the binary digits of σ choose the inverse branch of b (0 onto [0, s(½)],
//! 1 onto [s(½), 1]), so s(2σ) = b(s(σ)). For rational σ the doubling orbit is exact
//! (integers); periodic cycles are solved by iterating the contracting inverse branches
//! around the cycle.
//!
//! The external angles landing on ∂U₁ (from the side of U₁) form the set Θ₁ of angles
//! whose orbit under θ ↦ 2^p·θ stays in the two intervals
//!
//! ```text
//!     L = [θ₋, (θ₊ + (2^p−1)θ₋)/2^p],    R = [(θ₋ + (2^p−1)θ₊)/2^p, θ₊],
//! ```
//!
//! where [θ₋, θ₊] is the characteristic arc: the shortest arc between consecutive
//! external angles landing at the root r₁ = φ₁⁻¹(1). Its sector contains c. The L/R
//! itinerary is the binary expansion of the symbolic interior angle. For p = 1 this is
//! all of ℝ/ℤ and the welding is the classical one: external ray θ continues as
//! interior ray s(θ). Θⱼ = 2^{j−1}·Θ₁ (interior angles are preserved along
//! U₁ → U₂ → … → U₀). For c ≠ 0 the welding is a singular homeomorphism, so evenly
//! spaced external angles give very uneven interior angles and vice versa.
//!
//! The characteristic arc comes from exray: trace all angles of period p (denominator
//! 2^p − 1) and keep those landing at r₁.
//!
//! # Preimage components
//!
//! Every other bounded Fatou component U′ is mapped conformally onto some Uⱼ by f^n,
//! with φ_{U′} = φⱼ∘f^n. Its rays are those of Uⱼ pulled back n times. The first
//! square-root sign at each level is fixed by an anchor:
//! - for evenly spaced rays, the centre of U′, from enumerating the preimage tree;
//! - for a continued external ray θ, the landing point of 2^k·θ (from exray).
//!
//! The remaining signs are certified as below. The external ray θ continues into the
//! component(s) adjacent to it: the first n with 2ⁿθ ∈ Θⱼ, where 2^{n−1}θ ∉ Θⱼ₋₁.
//! Rays landing at a contact point (such as the rabbit's α) continue into both
//! components adjacent to them.
//!
//! # Evaluating φⱼ⁻¹
//!
//! Iterate the φ-coordinate dynamics until |v| is small. There φ⁻¹ is given by its
//! Taylor series at 0, with the tail bounded by de Branges (|aₙ| ≤ n; each φⱼ⁻¹ is
//! univalent on 𝔻). The coefficients come from φ₁⁻¹∘B = f^p∘φ₁⁻¹. Then pull back
//! with square roots. The constant φ₀′(z*₀) is global information: with the Königs
//! maps of f^p at z*₀ and of B at 0, κ_B∘φ₀ = φ₀′(z*₀)·κ_F. φ₀ maps the critical
//! point 0 to the critical point w_c of B, so φ₀′(z*₀) = κ_B(w_c)/κ_F(0). In the
//! superattracting case (λ = 0) it is the Böttcher constant Π_{j≥1} 2z*ⱼ. Pulling
//! back towards the attracting cycle expands errors by 1/|λ| per period, so values are
//! carried as z − z*ⱼ with relative precision.
//!
//! # Certificate for the square-root sign
//!
//! Samples along a radius are processed outward from w = 0, whose value at every level
//! is the cycle point. At each level the sign is certified by one of two references:
//! - the sample's own series value (de Branges error bound);
//! - a first-order prediction from the previous sample. With F(ζ) = φ⁻¹(M(ζ)), M the
//!   Möbius map with M(0) = v_p, F is univalent, so
//!   |F(ζ) − F(0) − F′(0)ζ| ≤ |F′(0)|(r/(1−r)² − r). This is O(r²), so steps across
//!   the critical point are certified too.
//!
//! If neither certifies the step, the step is bisected.
//!
//! # Points near J
//!
//! A point near the circle is kept as (ζ_m, τ) with w = ζ_m·e^{−τ}. ζ_m is the exact
//! boundary orbit, evaluated for each m separately and never iterated forward. τ is
//! updated by a formula with relative accuracy, so rays approach J far below the f64
//! resolution of w.
//!
//! # Where a ray stops
//!
//! Koebe's ¼ theorem bounds the distance to J by |(φ⁻¹)′(w)|·(1 − |w|²). A ray is
//! traced until this bound is below `end_distance`. The tail beyond that is not
//! certified. `rays` joins it to the landing point from exray and reports the gap.

use num_complex::Complex64 as C64;
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::OnceLock;

/// Switch from (ζ, τ) to plain w once |τ| exceeds this.
const T_SWITCH: f64 = 0.25;
/// First-order base: |v| below this. The error 2ε²·|φ⁻¹′(0)| is magnified by |λ|⁻ᵏ ≈ |w|/ε
/// on the way back, so it ends up ≈ 2ε|w|·|φ⁻¹′(0)|.
const EPS_BASE: f64 = 1e-17;
/// Taylor-series base (used when |λ| ≥ SERIES_MIN_LAMBDA): order and radius. Tail bound
/// with |gₙ| ≤ n·|φ⁻¹′(0)|: ≈ 49·0.3⁴⁹ ≈ 1e-24.
const SERIES_ORDER: usize = 48;
const SERIES_RADIUS: f64 = 0.3;
const SERIES_MIN_LAMBDA: f64 = 0.25;
/// Cap on levels of a single sample (orbits converge like |λ|^{k/p}).
const MAX_LEVELS: usize = 5_000_000;
/// Cap on period × sweeps when solving a welding cycle.
const MAX_CYCLE_WORK: usize = 50_000_000;
/// Longest attracting cycle searched for.
pub const MAX_PERIOD: usize = 64;
/// Longest period for which the characteristic arc is computed (2^p − 1 rays traced).
pub const MAX_ARC_PERIOD: usize = 14;

fn expm1c(z: C64) -> C64 {
    // e^{x+iy} − 1 = (e^x − 1)·cos y + (cos y − 1) + i·e^x·sin y
    let (s, c) = z.im.sin_cos();
    let h = (0.5 * z.im).sin();
    C64::new(z.re.exp_m1() * c - 2.0 * h * h, z.re.exp() * s)
}

fn log1pc(z: C64) -> C64 {
    if z.norm_sqr() > 0.25 {
        return (C64::new(1.0, 0.0) + z).ln();
    }
    C64::new(0.5 * (2.0 * z.re + z.norm_sqr()).ln_1p(), z.im.atan2(1.0 + z.re))
}

fn cis(s: f64) -> C64 {
    let (y, x) = (TAU * s).sin_cos();
    C64::new(x, y)
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn reduce(n: u64, d: u64) -> (u64, u64) {
    let n = n % d;
    let g = gcd(n, d).max(1);
    (n / g, d / g)
}

/// (preperiod, period) of n/d under doubling (numerators of the orbit as a list).
fn doubling_orbit(n: u64, d: u64, cap: usize) -> Option<(Vec<u64>, usize)> {
    let (n, d) = reduce(n, d);
    let mut seen: HashMap<u64, usize> = HashMap::new();
    let mut nums = Vec::new();
    let mut x = n;
    loop {
        if let Some(&i) = seen.get(&x) {
            return Some((nums, i));
        }
        if nums.len() >= cap {
            return None;
        }
        seen.insert(x, nums.len());
        nums.push(x);
        x = ((2 * x as u128) % d as u128) as u64;
    }
}

/// A point of the w-disk: near the circle as (ζ, τ), else plain.
#[derive(Clone, Copy, Debug)]
enum V {
    Edge(C64),
    Plain(C64),
}

fn plain_at(zeta: C64, v: V) -> C64 {
    match v {
        V::Plain(w) => w,
        V::Edge(t) => zeta * (-t).exp(),
    }
}

/// The Möbius-centred offset (q − p)/(1 − p̄q) of two points at the same level.
fn mobius_at(zeta: C64, p: V, q: V) -> C64 {
    if let (V::Edge(tp), V::Edge(tq)) = (p, q) {
        // q − p = ζe^{−τp}(e^{τp−τq} − 1),  1 − p̄q = −expm1(−(τ̄p + τq))
        return zeta * (-tp).exp() * expm1c(tp - tq) / -expm1c(-(tp.conj() + tq));
    }
    let (a, b) = (plain_at(zeta, p), plain_at(zeta, q));
    (b - a) / (1.0 - a.conj() * b)
}

fn one_minus_abs2(v: V) -> f64 {
    match v {
        V::Plain(w) => 1.0 - w.norm_sqr(),
        V::Edge(t) => -(-2.0 * t.re).exp_m1(),
    }
}

/// Interior angles s_m = s(2ᵐσ) of a rational symbolic angle σ (b-orbit of s).
#[derive(Clone, Debug)]
pub struct AngleOrbit {
    /// s_m for m < pre + period
    pub s: Vec<f64>,
    zeta: Vec<C64>,
    pub pre: usize,
    pub period: usize,
    /// last change of the cycle iteration (0 for dyadic angles)
    pub residual: f64,
}

impl AngleOrbit {
    fn index(&self, m: usize) -> usize {
        if m < self.pre + self.period { m } else { self.pre + (m - self.pre) % self.period }
    }
    pub fn angle(&self, m: usize) -> f64 {
        self.s[self.index(m)]
    }
    fn zeta(&self, m: usize) -> C64 {
        self.zeta[self.index(m)]
    }
}

/// Values carried for one sample, per level.
#[derive(Clone)]
struct Sample {
    v: Vec<V>,
    /// φ⁻¹(v_k)
    z: Vec<C64>,
    /// z_k − (cycle point of the level's component), with relative precision
    dz: Vec<C64>,
    /// (φ⁻¹)′(v_k), w.r.t. the plain coordinate
    d: Vec<C64>,
    /// bound on |z_k − true|
    e: Vec<f64>,
    /// relative error bound of d_k
    rel: Vec<f64>,
}

/// Level-0 data of a drawn sample, kept for pulling a ray back into preimage components.
#[derive(Clone, Copy, Debug)]
struct Top {
    v: V,
    z: C64,
    d: C64,
    e: f64,
    rel: f64,
}

#[derive(Clone, Debug)]
pub struct InteriorRayConfig {
    /// Hyperbolic distance between consecutive samples (bisected where the certificate
    /// needs it)
    pub hyp_step: f64,
    /// Stop once the Koebe bound on the distance to J is below this (z-units)
    pub end_distance: f64,
    /// Refine the polyline until midpoints are within this of the chords (z-units)
    pub draw_tolerance: f64,
    /// Give up at this hyperbolic distance from the centre (τ ≈ 2e^{−H}; f64 allows ≈ 700)
    pub max_hyp: f64,
}

impl Default for InteriorRayConfig {
    fn default() -> Self {
        Self { hyp_step: 0.5, end_distance: 1e-5, draw_tolerance: 1e-4, max_hyp: 650.0 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct InteriorRay {
    /// Interior angle s (turns) in the component's φ coordinate
    pub s: f64,
    /// Points from the component's centre outward
    pub z: Vec<(f64, f64)>,
    /// Hyperbolic distance from the centre of each point (|φ| = tanh(h/2)). Every
    /// multiple of `hyp_step` up to the end is a sample, so the points with h = k·step
    /// lie exactly on the level sets |φ| = tanh(k·step/2).
    pub h: Vec<f64>,
    /// Koebe upper bound on the distance from the last point to J
    pub dist_upper: f64,
    /// `end_distance` was reached before `max_hyp`
    pub reached: bool,
    pub samples: usize,
    /// Steps whose sign was taken without a certificate
    pub uncertified: usize,
    /// Largest error bound of a drawn point
    pub max_error: f64,
    /// Largest number of levels of one sample
    pub max_levels: usize,
    /// Preimage depth of the component (0 = a component of the attracting cycle)
    pub depth: usize,
    /// The cycle component f^depth maps it onto
    pub target: usize,
    top: Vec<Top>,
    zeta0: C64,
}

/// A bounded Fatou component: f^depth maps it conformally onto cycle component `target`.
#[derive(Clone, Debug)]
pub struct Component {
    pub depth: usize,
    pub target: usize,
    /// Centres of the component and of its images at levels 0..depth (centres[0] is
    /// the component's own centre; empty for cycle components)
    pub centres: Vec<C64>,
    pub centre: C64,
    /// |(φ⁻¹)′(0)|: by Koebe the distance from the centre to J is between ¼ and 1 times this
    pub size: f64,
}

/// The characteristic arc [minus/den, plus/den] (θ₋, θ₊) of the component of c.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharArc {
    pub minus: u64,
    pub plus: u64,
    pub den: u64,
}

/// Interior Riemann maps for a hyperbolic c.
#[derive(Clone, Debug)]
pub struct InteriorMap {
    pub c: C64,
    pub period: usize,
    /// The attracting cycle: cycle[0] ∈ U₀ ∋ 0, cycle[j+1] = f(cycle[j])
    pub cycle: Vec<C64>,
    pub lambda: C64,
    pub u: C64,
    pub a: C64,
    /// Critical point of B in 𝔻 (= φ₀(0))
    pub wc: C64,
    /// φ₀′(z*₀)
    pub phi_prime: C64,
    /// (φⱼ⁻¹)′(0) per component
    pub deriv0: Vec<C64>,
    /// Taylor coefficients g₁..g_M of φⱼ⁻¹ − z*ⱼ per component (empty: first-order base)
    series: Vec<Vec<C64>>,
    arc: OnceLock<Result<CharArc, String>>,
}

/// Find the attracting cycle of z² + c, ordered so that cycle[0] is in the component of 0.
fn attracting_cycle(c: C64) -> anyhow::Result<Vec<C64>> {
    let f = |z: C64| z * z + c;
    let mut z = C64::new(0.0, 0.0);
    for _ in 0..200_000 {
        z = f(z);
        anyhow::ensure!(z.norm() < 2.0 + c.norm(), "c = {}{:+}i is not in the Mandelbrot set", c.re, c.im);
    }
    let mut w = z;
    let mut period = None;
    for p in 1..=MAX_PERIOD {
        w = f(w);
        if (w - z).norm() < 1e-7 {
            period = Some(p);
            break;
        }
    }
    let Some(p) = period else {
        anyhow::bail!(
            "c = {}{:+}i has no attracting cycle of period ≤ {MAX_PERIOD} (not hyperbolic, or too close to a component boundary)",
            c.re,
            c.im
        );
    };
    // the point of the cycle in the component of 0 is lim f^{pk}(0)
    let mut z = C64::new(0.0, 0.0);
    for _ in 0..(200_000 / p).max(1) * p {
        z = f(z);
    }
    let newton = |mut z: C64| {
        for _ in 0..60 {
            let (mut w, mut dw) = (z, C64::new(1.0, 0.0));
            for _ in 0..p {
                dw *= 2.0 * w;
                w = f(w);
            }
            let step = (w - z) / (dw - 1.0);
            z -= step;
            if step.norm() < 1e-17 * (1.0 + z.norm()) {
                break;
            }
        }
        z
    };
    let mut cycle = vec![newton(z)];
    for j in 1..p {
        let next = newton(f(cycle[j - 1]));
        cycle.push(next);
    }
    Ok(cycle)
}

impl InteriorMap {
    pub fn new(c: (f64, f64)) -> anyhow::Result<Self> {
        let c = C64::new(c.0, c.1);
        let one = C64::new(1.0, 0.0);
        let cycle = attracting_cycle(c)?;
        let p = cycle.len();
        let lambda: C64 = cycle.iter().map(|z| 2.0 * z).product();
        if !(lambda.norm() < 1.0 - 1e-9) {
            anyhow::bail!("c = {}{:+}i: the cycle of period {p} is not attracting (|λ| = {:.6})", c.re, c.im, lambda.norm());
        }
        let u = (one - lambda) / (one - lambda.conj());
        let a = lambda * u.conj();
        let wc = if a.norm() == 0.0 { C64::new(0.0, 0.0) } else { -a / (1.0 + (1.0 - a.norm_sqr()).sqrt()) };
        // Böttcher constant Π_{j≥1} 2z*ⱼ (= φ₀′(z*₀) when λ = 0)
        let a2: C64 = cycle[1..].iter().map(|z| 2.0 * z).product();
        let phi_prime = if lambda.norm() == 0.0 {
            a2
        } else {
            // κ_F(0) = lim δₙ/λⁿ, δ the offset from z*₀ of F^n(0), F = f^p; one period
            // multiplies δ/λ by Π(1 + δᵢ/(2z*ᵢ)) over the intermediate offsets δᵢ.
            let mut d = -cycle[0];
            let mut kf = d;
            for _ in 0..MAX_LEVELS {
                let mut ratio = one;
                let mut tmax: f64 = 0.0;
                for zj in &cycle {
                    let t = d / (2.0 * zj);
                    tmax = tmax.max(t.norm());
                    ratio *= one + t;
                    d = d * (2.0 * zj + d);
                }
                if tmax < 1e-18 {
                    break;
                }
                kf *= ratio;
            }
            // κ_B(w_c) = lim Bⁿ(w_c)/λⁿ, B(v)/(λv) = (1 + v/a)/(1 + āv)
            let (mut v, mut kb) = (wc, wc);
            for _ in 0..MAX_LEVELS {
                if (v / a).norm() <= 1e-18 {
                    break;
                }
                kb *= (one + v / a) / (one + a.conj() * v);
                v = u * v * (v + a) / (one + a.conj() * v);
            }
            kb / kf
        };
        // (φⱼ⁻¹)′(0): φ₀⁻¹ = f^{p−1}∘φ₁⁻¹, φⱼ₊₁⁻¹ = f∘φⱼ⁻¹ (j ≥ 1)
        let mut deriv0 = vec![C64::new(0.0, 0.0); p];
        let i1 = 1 % p;
        deriv0[i1] = 1.0 / (phi_prime * a2);
        for j in 1..p {
            deriv0[(j + 1) % p] = 2.0 * cycle[j] * deriv0[j];
        }
        if p == 1 {
            deriv0[0] = 1.0 / phi_prime;
        }
        let mut m = Self {
            c,
            period: p,
            cycle,
            lambda,
            u,
            a,
            wc,
            phi_prime,
            deriv0,
            series: vec![Vec::new(); p],
            arc: OnceLock::new(),
        };
        if lambda.norm() >= SERIES_MIN_LAMBDA {
            m.series = m.taylor_series(SERIES_ORDER);
        }
        Ok(m)
    }

    /// Taylor coefficients of φⱼ⁻¹ − z*ⱼ for every component, from
    /// φ₁⁻¹∘B = f^p∘φ₁⁻¹: with K₀ = φ₁⁻¹, Kᵢ₊₁ = Kᵢ² + c (so Kᵢ = φ₁₊ᵢ⁻¹),
    /// hₙ(λⁿ − λ) = [K_p]ₙ|_{hₙ=0} − Σ_{m<n} hₘ[Bᵐ]ₙ.
    fn taylor_series(&self, order: usize) -> Vec<Vec<C64>> {
        let zero = C64::new(0.0, 0.0);
        let p = self.period;
        // B(w) = λw(1 + w/a)·Σ(−āw)ᵏ
        let ab = self.a.conj();
        let mut geo = vec![zero; order + 1];
        geo[0] = C64::new(1.0, 0.0);
        for k in 1..=order {
            geo[k] = geo[k - 1] * -ab;
        }
        let mut b = vec![zero; order + 1];
        for n in 1..=order {
            let mut t = geo[n - 1];
            if n >= 2 {
                t += geo[n - 2] / self.a;
            }
            b[n] = self.lambda * t;
        }
        let mul = |x: &[C64], y: &[C64]| {
            let mut out = vec![zero; order + 1];
            for i in 1..=order {
                if x[i] == zero {
                    continue;
                }
                for j in 1..=order - i {
                    out[i + j] += x[i] * y[j];
                }
            }
            out
        };
        let mut pows = vec![b.clone()];
        for _ in 2..=order {
            let next = mul(pows.last().unwrap(), &b);
            pows.push(next);
        }
        let i1 = 1 % p;
        // k[i][n]: coefficients of Kᵢ (i = 0..=p), k[i][0] = centre
        let mut k = vec![vec![zero; order + 1]; p + 1];
        let mut pf = vec![C64::new(1.0, 0.0); p + 1]; // ∂Kᵢ[n]/∂hₙ = Π_{l<i} 2Kₗ[0]
        for i in 0..=p {
            k[i][0] = self.cycle[(i1 + i) % p];
            if i > 0 {
                pf[i] = pf[i - 1] * 2.0 * k[i - 1][0];
            }
            k[i][1] = pf[i] * self.deriv0[i1];
        }
        for n in 2..=order {
            // coefficient n of each Kᵢ with hₙ = 0
            let mut rest = vec![zero; p + 1];
            for i in 0..p {
                let mut s = zero;
                for a in 1..n {
                    s += k[i][a] * k[i][n - a];
                }
                rest[i + 1] = s + 2.0 * k[i][0] * rest[i];
            }
            let mut rhs = rest[p];
            for m in 1..n {
                rhs -= k[0][m] * pows[m - 1][n];
            }
            let h = rhs / (self.lambda.powu(n as u32) - self.lambda);
            for i in 0..=p {
                k[i][n] = rest[i] + pf[i] * h;
            }
        }
        let mut out = vec![Vec::new(); p];
        for i in 0..p {
            out[(i1 + i) % p] = k[i][1..].to_vec();
        }
        out
    }

    pub fn blaschke(&self, w: C64) -> C64 {
        self.u * w * (w + self.a) / (1.0 + self.a.conj() * w)
    }

    pub fn blaschke_derivative(&self, w: C64) -> C64 {
        let ab = self.a.conj();
        let den = 1.0 + ab * w;
        self.u * (ab * w * w + 2.0 * w + self.a) / (den * den)
    }

    /// Inverse branch of b = B|S¹ (angles in turns): digit 0 onto [0, s(½)], 1 onto
    /// [s(½), 1].
    fn binv(&self, digit: bool, t: f64) -> f64 {
        let zeta = cis(t);
        // u w² + (u a − ζ ā) w − ζ = 0
        let bq = self.u * self.a - zeta * self.a.conj();
        let disc = bq * bq + 4.0 * self.u * zeta;
        let mut sq = disc.sqrt();
        if (bq.conj() * sq).re < 0.0 {
            sq = -sq;
        }
        let q = -0.5 * (bq + sq);
        let w1 = q / self.u;
        let w2 = -zeta / q;
        let mut ang = [w1.arg() / TAU, w2.arg() / TAU].map(|x| x.rem_euclid(1.0));
        for x in &mut ang {
            if t < 0.5 && *x > 1.0 - 1e-9 {
                *x -= 1.0;
            } else if t >= 0.5 && *x < 1e-9 {
                *x += 1.0;
            }
        }
        if digit { ang[0].max(ang[1]).min(1.0) } else { ang[0].min(ang[1]).max(0.0) }
    }

    /// The interior angles of the symbolic angle σ = n/d and its doubling orbit.
    pub fn angle_orbit(&self, n: u64, d: u64) -> anyhow::Result<AngleOrbit> {
        anyhow::ensure!(d > 0, "denominator 0");
        let (n, d) = reduce(n, d);
        let pre = d.trailing_zeros() as usize;
        let mut nums: Vec<u64> = Vec::new();
        let mut x = n as u128;
        for _ in 0..pre {
            nums.push(x as u64);
            x = (2 * x) % d as u128;
        }
        let start = x;
        loop {
            nums.push(x as u64);
            x = (2 * x) % d as u128;
            if x == start {
                break;
            }
            anyhow::ensure!(nums.len() < (1 << 22), "period of {n}/{d} under doubling too long");
        }
        let period = nums.len() - pre;
        let digit: Vec<bool> = nums.iter().map(|&m| 2 * (m as u128) >= d as u128).collect();
        let mut s: Vec<f64> = nums.iter().map(|&m| m as f64 / d as f64).collect();
        let mut residual = 0.0;
        if !(period == 1 && nums[pre] == 0) {
            let sweeps = (MAX_CYCLE_WORK / period).max(4);
            for _ in 0..sweeps {
                let mut change: f64 = 0.0;
                for k in (pre..pre + period).rev() {
                    let next = if k + 1 == pre + period { s[pre] } else { s[k + 1] };
                    let new = self.binv(digit[k], next);
                    let dlt = (new - s[k]).abs();
                    change = change.max(dlt.min(1.0 - dlt));
                    s[k] = new;
                }
                // contraction per sweep κ ≈ change/previous: remaining error ≈ change·κ/(1−κ);
                // at the rounding floor the change stops decreasing
                let kappa = if residual > 0.0 { change / residual } else { 1.0 };
                residual = change;
                if change <= 1e-17
                    || (kappa < 1.0 && change * kappa / (1.0 - kappa) < 1e-16)
                    || (kappa >= 0.9 && change < 1e-15)
                {
                    break;
                }
            }
        } else {
            s[pre] = 0.0;
        }
        for k in (0..pre).rev() {
            s[k] = self.binv(digit[k], s[k + 1]);
        }
        let zeta = s.iter().map(|&x| cis(x)).collect();
        Ok(AngleOrbit { s, zeta, pre, period, residual })
    }

    /// s(k/2^bits) by pulling 0 back along the digits of k.
    fn symbolic_dyadic(&self, k: u64, bits: u32) -> f64 {
        let mut s = 0.0;
        for j in 0..bits {
            s = self.binv((k >> j) & 1 == 1, s);
        }
        s
    }

    /// A dyadic symbolic angle k/2^bits whose interior angle is closest to s.
    pub fn symbolic_angle_of(&self, s: f64, bits: u32) -> (u64, u64) {
        let bits = bits.min(62);
        let s = s.rem_euclid(1.0);
        let (mut lo, mut hi) = (0u64, 1u64 << bits);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if self.symbolic_dyadic(mid, bits) <= s { lo = mid } else { hi = mid }
        }
        let h_hi = if hi == 1 << bits { 1.0 } else { self.symbolic_dyadic(hi, bits) };
        let k = if s - self.symbolic_dyadic(lo, bits) <= h_hi - s { lo } else { hi };
        (k % (1 << bits), 1 << bits)
    }

    // ── welding with the exterior ──────────────────────────────────────────

    /// The characteristic arc of c's component (computed once; traces 2^p − 1 rays).
    pub fn characteristic_arc(&self) -> Result<CharArc, String> {
        self.arc.get_or_init(|| self.compute_arc()).clone()
    }

    fn compute_arc(&self) -> Result<CharArc, String> {
        use crate::exray::{self, Keep, RayConfig};
        let p = self.period;
        if p == 1 {
            return Ok(CharArc { minus: 0, plus: 1, den: 1 });
        }
        if p > MAX_ARC_PERIOD {
            return Err(format!("period {p} > {MAX_ARC_PERIOD}: characteristic arc not computed"));
        }
        // the root r₁ = φ₁⁻¹(1): interior ray 0 of U₁
        let cfg = InteriorRayConfig { end_distance: 1e-9, draw_tolerance: 1.0, ..Default::default() };
        let ray = self.ray_symbolic(1 % p, 0, 1, &cfg).map_err(|e| e.to_string())?;
        let (rx, ry) = *ray.z.last().unwrap();
        let den = (1u64 << p) - 1;
        let nums: Vec<u64> = (0..den).collect();
        let keep = Keep { full: Vec::new(), level_stride: 0, min_step: 0.0, store_zeta: false, probes: Vec::new() };
        let rc = RayConfig { min_log2_potential: -40.0, ..Default::default() };
        let lr = exray::trace_to_landing::<f64>((self.c.re, self.c.im), den, &nums, &keep, &rc, 1e-9);
        let dist: Vec<f64> = (0..nums.len())
            .map(|i| {
                let z = lr.landing[i].map(|l| l.z).unwrap_or(lr.set.rays[i].end);
                (z.0 - rx).hypot(z.1 - ry)
            })
            .collect();
        let dmin = dist.iter().cloned().fold(f64::INFINITY, f64::min);
        if !(dmin < 1e-5) {
            return Err(format!("no period-{p} ray lands at the root (closest {dmin:.1e})"));
        }
        let mut at: Vec<u64> = nums.iter().zip(&dist).filter(|(_, d)| **d < dmin + 1e-6).map(|(&n, _)| n).collect();
        at.sort_unstable();
        if at.len() < 2 {
            return Err(format!("only {} ray lands at the root", at.len()));
        }
        // shortest arc between cyclically consecutive angles
        let mut best = (u64::MAX, 0, 0);
        for i in 0..at.len() {
            let (lo, hi) = (at[i], at[(i + 1) % at.len()]);
            let len = (hi + den - lo) % den;
            if len < best.0 {
                best = (len, lo, hi);
            }
        }
        if best.2 < best.1 {
            return Err("characteristic arc contains angle 0".into());
        }
        Ok(CharArc { minus: best.1, plus: best.2, den })
    }

    /// If θ = n/d lands on ∂U₁ from the side of U₁, its symbolic interior angle.
    fn symbolic_in_u1(&self, arc: &CharArc, n: u64, d: u64) -> Option<(u64, u64)> {
        let (n, d) = reduce(n, d);
        let p = self.period;
        if p == 1 {
            return Some((n, d));
        }
        // intervals as fractions P/Q: L = [a/D, (b + aD)/(D 2^p)], R = [(a + bD)/(D 2^p), b/D]
        let (a, b, dd) = (arc.minus as u128, arc.plus as u128, arc.den as u128);
        let q2 = dd << p;
        let ge = |x: u128, num: u128, den: u128| x * den >= num * d as u128;
        let le = |x: u128, num: u128, den: u128| x * den <= num * d as u128;
        let mut seen: HashMap<u64, usize> = HashMap::new();
        let mut digits: Vec<bool> = Vec::new();
        let mut x = n;
        let start;
        loop {
            if let Some(&i) = seen.get(&x) {
                start = i;
                break;
            }
            if digits.len() > 62 {
                return None;
            }
            seen.insert(x, digits.len());
            let xx = x as u128;
            let digit = if ge(xx, a, dd) && le(xx, b + a * dd, q2) {
                false
            } else if ge(xx, a + b * dd, q2) && le(xx, b, dd) {
                true
            } else {
                return None;
            };
            digits.push(digit);
            x = ((xx << p) % d as u128) as u64;
        }
        let (l, q) = (start, digits.len() - start);
        if l + q > 62 {
            return None;
        }
        let bits = |ds: &[bool]| ds.iter().fold(0u64, |acc, &b| (acc << 1) | b as u64);
        let (pre, per) = (bits(&digits[..l]), bits(&digits[l..]));
        let qq = (1u64 << q) - 1;
        Some(reduce(pre * qq + per, qq << l))
    }

    /// If θ = n/d lands on ∂Uⱼ adjacent to Uⱼ, its symbolic interior angle in Uⱼ.
    pub fn symbolic_angle(&self, j: usize, n: u64, d: u64) -> Option<(u64, u64)> {
        let arc = self.characteristic_arc().ok()?;
        let p = self.period;
        let e = (j + p - 1) % p; // f-steps from U₁ to Uⱼ
        let (n, d) = reduce(n, d);
        let dd = (d as u128) << e;
        if dd > u64::MAX as u128 {
            return None;
        }
        for i in 0..(1u64 << e) {
            let num = n as u128 + i as u128 * d as u128;
            if let Some(s) = self.symbolic_in_u1(&arc, num as u64, dd as u64) {
                return Some(s);
            }
        }
        None
    }

    /// For the main cardioid: the interior angle s(θ) of the ray landing where external
    /// ray θ = n/d lands (the welding).
    pub fn welding(&self, n: u64, d: u64) -> anyhow::Result<f64> {
        let (sn, sd) = self.symbolic_angle(0, n, d).ok_or_else(|| anyhow::anyhow!("{n}/{d} does not land on ∂U₀"))?;
        Ok(self.angle_orbit(sn, sd)?.angle(0))
    }

    // ── components ─────────────────────────────────────────────────────────

    /// The cycle components and their preimages up to `max_depth`, skipping those with
    /// size below `min_size` (at most `max_count`).
    pub fn components(&self, max_depth: usize, min_size: f64, max_count: usize) -> Vec<Component> {
        let p = self.period;
        let mut out: Vec<Component> = (0..p)
            .map(|j| Component { depth: 0, target: j, centres: Vec::new(), centre: self.cycle[j], size: self.deriv0[j].norm() })
            .collect();
        // depth 1: −Uⱼ for j ≠ 0 (maps onto Uⱼ₊₁)
        let mut frontier: Vec<Component> = (1..p)
            .map(|j| {
                let centre = -self.cycle[j];
                Component {
                    depth: 1,
                    target: (j + 1) % p,
                    centres: vec![centre],
                    centre,
                    size: self.deriv0[(j + 1) % p].norm() / (2.0 * centre.norm()),
                }
            })
            .filter(|cmp| cmp.size >= min_size)
            .collect();
        let mut depth = 1;
        while !frontier.is_empty() && depth <= max_depth && out.len() < max_count {
            let mut next = Vec::new();
            for cmp in frontier {
                if out.len() >= max_count {
                    break;
                }
                if depth < max_depth {
                    let r = (cmp.centre - self.c).sqrt();
                    for y in [r, -r] {
                        let size = cmp.size / (2.0 * y.norm());
                        if size >= min_size {
                            let mut centres = vec![y];
                            centres.extend_from_slice(&cmp.centres);
                            next.push(Component { depth: depth + 1, target: cmp.target, centres, centre: y, size });
                        }
                    }
                }
                out.push(cmp);
            }
            frontier = next;
            depth += 1;
        }
        out
    }

    // ── tracing ────────────────────────────────────────────────────────────

    fn base_radius(&self) -> f64 {
        if self.series[0].is_empty() { EPS_BASE } else { SERIES_RADIUS }
    }

    /// φⱼ⁻¹(w) − z*ⱼ to first order or by the series: (δ, derivative, error bound,
    /// relative derivative error). φⱼ⁻¹ = z*ⱼ + d(w + Σ aₙwⁿ) with |aₙ| ≤ n (de Branges).
    fn base(&self, j: usize, w: C64) -> (C64, C64, f64, f64) {
        let r = w.norm();
        let d0 = self.deriv0[j];
        let s = &self.series[j];
        if !s.is_empty() && r <= SERIES_RADIUS {
            let (mut dz, mut d) = (C64::new(0.0, 0.0), C64::new(0.0, 0.0));
            let mut abs_sum = 0.0;
            for (i, g) in s.iter().enumerate().rev() {
                let n = (i + 1) as f64;
                dz = (dz + g) * w;
                d = d * w + g * n;
                abs_sum = abs_sum * r + g.norm();
            }
            let m = s.len();
            let (mut tail, mut dtail) = (0.0, 0.0);
            let mut rn = r.powi(m as i32);
            for n in (m + 1)..(m + 400) {
                let nf = n as f64;
                dtail += nf * nf * rn;
                rn *= r;
                tail += nf * rn;
            }
            let e = d0.norm() * tail + 4e-16 * abs_sum * r * m as f64;
            let rel = d0.norm() * dtail / d.norm() + 1e-14;
            return (dz, d, e, rel);
        }
        let dz = w * d0;
        let e = d0.norm() * (r / ((1.0 - r) * (1.0 - r)) - r) + 2e-16 * dz.norm();
        let rel = (1.0 + r) / (1.0 - r).powi(3) - 1.0 + 1e-15;
        (dz, d0, e, rel)
    }

    /// The interior ray of Uⱼ at symbolic angle n/d.
    pub fn ray_symbolic(&self, j: usize, n: u64, d: u64, cfg: &InteriorRayConfig) -> anyhow::Result<InteriorRay> {
        let orbit = self.angle_orbit(n, d)?;
        let w = Walk { m: self, j0: j % self.period, orbit: Some(&orbit) };
        let zeta0 = orbit.zeta(0);
        let start = move |h: f64| radial(h, zeta0);
        let end = cfg.end_distance;
        let (mut ray, _) = w.walk(&start, cfg, cfg.max_hyp, &|s| dist_upper(s) < end)?;
        ray.s = orbit.angle(0);
        ray.zeta0 = zeta0;
        ray.target = j % self.period;
        Ok(ray)
    }

    /// The interior ray landing where external ray n/d lands, for c in the main cardioid.
    pub fn ray(&self, n: u64, d: u64, cfg: &InteriorRayConfig) -> anyhow::Result<InteriorRay> {
        anyhow::ensure!(self.period == 1, "ray(): only for the main cardioid; use continuations()");
        let (sn, sd) = self.symbolic_angle(0, n, d).unwrap();
        self.ray_symbolic(0, sn, sd, cfg)
    }

    /// Interior rays continuing external ray n/d into each bounded Fatou component
    /// adjacent to it at its landing point. `landing(m)` gives the landing point of
    /// m/d, needed to anchor pull-backs into preimage components.
    pub fn continuations(
        &self,
        n: u64,
        d: u64,
        cfg: &InteriorRayConfig,
        landing: &dyn Fn(u64) -> Option<(f64, f64)>,
    ) -> anyhow::Result<Vec<InteriorRay>> {
        let p = self.period;
        let d_caller = d;
        let (n, d) = reduce(n, d);
        let scale = d_caller / d; // landing() takes numerators over the caller's denominator
        if p > 1 {
            self.characteristic_arc().map_err(|e| anyhow::anyhow!(e))?;
        }
        let (orbit, start) = doubling_orbit(n, d, 4096).ok_or_else(|| anyhow::anyhow!("orbit of {n}/{d} too long"))?;
        let len = orbit.len().min(MAX_PERIOD + start);
        let mut out = Vec::new();
        for t in 0..len {
            for j in 0..p {
                let Some((sn, sd)) = self.symbolic_angle(j, orbit[t], d) else { continue };
                if t > 0 && self.symbolic_angle((j + p - 1) % p, orbit[t - 1], d).is_some() {
                    continue; // the image of a shallower component
                }
                let ray = self.ray_symbolic(j, sn, sd, cfg)?;
                if t == 0 {
                    out.push(ray);
                    continue;
                }
                let anchors: Option<Vec<C64>> =
                    (0..t).map(|k| landing(orbit[k] * scale).map(|(x, y)| C64::new(x, y))).collect();
                let Some(anchors) = anchors else { anyhow::bail!("landing point of an image of {n}/{d} unknown") };
                out.push(self.pull_back(&ray, &anchors, false)?);
            }
        }
        Ok(out)
    }

    /// Pull a ray of cycle component `ray.target` back into the preimage component
    /// whose images have centres `anchors` (`centres = true`, anchored at the first
    /// sample) or whose ray lands at `anchors` (anchored at the last sample).
    /// anchors[k] belongs to level k (0 = the component itself).
    pub fn pull_back(&self, ray: &InteriorRay, anchors: &[C64], centres: bool) -> anyhow::Result<InteriorRay> {
        let n = anchors.len();
        let len = ray.top.len();
        anyhow::ensure!(len >= 2, "ray has no samples");
        let mut z: Vec<C64> = ray.top.iter().map(|t| t.z).collect();
        let mut d: Vec<C64> = ray.top.iter().map(|t| t.d).collect();
        let mut e: Vec<f64> = ray.top.iter().map(|t| t.e).collect();
        let mut rel: Vec<f64> = ray.top.iter().map(|t| t.rel).collect();
        let anchor = if centres { 0 } else { len - 1 };
        let mut uncertified = ray.uncertified;
        let mut order: Vec<(usize, usize)> = (anchor + 1..len).map(|q| (q, q - 1)).collect();
        order.extend((0..anchor).rev().map(|q| (q, q + 1)));
        for k in (0..n).rev() {
            let (mut nz, mut nd, mut ne, mut nrel) = (z.clone(), d.clone(), e.clone(), rel.clone());
            let set = |i: usize, root: C64, ek: f64, nz: &mut Vec<C64>, nd: &mut Vec<C64>, ne: &mut Vec<f64>, nrel: &mut Vec<f64>| {
                nz[i] = root;
                nd[i] = d[i] / (2.0 * root);
                ne[i] = ek;
                nrel[i] = rel[i] + ek / root.norm() + 1e-15;
            };
            let sqrt_e = |i: usize| {
                let root = (z[i] - self.c).sqrt();
                let m = root.norm();
                (root, e[i] / (m + (m * m - e[i]).max(0.0).sqrt()) + 4e-16 * (m + z[i].norm() / m.max(1e-300)))
            };
            // anchor sample
            let (root, ek) = sqrt_e(anchor);
            let t = anchors[k];
            let chosen = if (root - t).norm() <= (root + t).norm() { root } else { -root };
            if !(3.0 * (chosen - t).norm() < (chosen + t).norm()) {
                uncertified += 1;
            }
            set(anchor, chosen, ek, &mut nz, &mut nd, &mut ne, &mut nrel);
            // the rest by first-order prediction from the neighbour towards the anchor
            for &(q, pi) in &order {
                let (root, ek) = sqrt_e(q);
                let zeta = mobius_at(ray.zeta0, ray.top[pi].v, ray.top[q].v);
                let r = zeta.norm();
                let f1 = nd[pi] * one_minus_abs2(ray.top[pi].v);
                let pred = nz[pi] + f1 * zeta;
                let rl = nrel[pi];
                let bound = if r < 1.0 {
                    f1.norm() * ((1.0 + rl) * (r / ((1.0 - r) * (1.0 - r)) - r) + rl * r)
                } else {
                    f64::INFINITY
                };
                let chosen = if (root - pred).norm() <= (root + pred).norm() { root } else { -root };
                if !(bound + ek + ne[pi] < pred.norm()) {
                    uncertified += 1;
                }
                set(q, chosen, ek, &mut nz, &mut nd, &mut ne, &mut nrel);
            }
            (z, d, e, rel) = (nz, nd, ne, nrel);
        }
        let last = len - 1;
        Ok(InteriorRay {
            s: ray.s,
            z: z.iter().map(|w| (w.re, w.im)).collect(),
            h: ray.h.clone(),
            dist_upper: d[last].norm() * (1.0 + rel[last]) * one_minus_abs2(ray.top[last].v),
            reached: ray.reached,
            samples: ray.samples,
            uncertified,
            max_error: e.iter().cloned().fold(0.0, f64::max),
            max_levels: ray.max_levels + n,
            depth: n,
            target: ray.target,
            top: Vec::new(),
            zeta0: ray.zeta0,
        })
    }

    /// φⱼ⁻¹(w) for a point inside the disk (|w| < 1 − 1e-12), with its error bound and
    /// the number of uncertified steps.
    pub fn eval(&self, j: usize, w: C64, cfg: &InteriorRayConfig) -> anyhow::Result<(C64, f64, usize)> {
        let r = w.norm();
        anyhow::ensure!(r < 1.0 - 1e-12, "|w| too close to 1");
        let j = j % self.period;
        if r == 0.0 {
            return Ok((self.cycle[j], 0.0, 0));
        }
        let dir = w / r;
        let h_end = 2.0 * r.atanh();
        let start = move |h: f64| V::Plain(dir * (0.5 * h).tanh());
        let walk = Walk { m: self, j0: j, orbit: None };
        let (ray, last) = walk.walk(&start, cfg, h_end, &|_| false)?;
        Ok((last.z[0], last.e[0], ray.uncertified))
    }
}

/// Koebe upper bound on the distance from φ⁻¹(v₀) to J.
fn dist_upper(s: &Sample) -> f64 {
    s.d[0].norm() * (1.0 + s.rel[0]) * one_minus_abs2(s.v[0])
}

/// Radial start point at hyperbolic distance H from 0 (ρ = tanh(H/2)).
fn radial(h: f64, zeta0: C64) -> V {
    let t = (-h).exp();
    let tau = t.ln_1p() - (-t).ln_1p(); // −ln ρ
    if tau < T_SWITCH { V::Edge(C64::new(tau, 0.0)) } else { V::Plain(zeta0 * (0.5 * h).tanh()) }
}

/// A radial walk in cycle component j0. Level k lies in component (j0 + k) mod p; the
/// step out of component 0 applies B, all others are the identity in φ coordinates.
struct Walk<'a> {
    m: &'a InteriorMap,
    j0: usize,
    orbit: Option<&'a AngleOrbit>,
}

impl Walk<'_> {
    fn comp(&self, k: usize) -> usize {
        (self.j0 + k) % self.m.period
    }

    /// Number of B steps before level k.
    fn bsteps(&self, k: usize) -> usize {
        let p = self.m.period;
        let first = (p - self.j0) % p;
        if k <= first { 0 } else { (k - 1 - first) / p + 1 }
    }

    fn zeta(&self, k: usize) -> C64 {
        self.orbit.expect("edge point needs an angle orbit").zeta(self.bsteps(k))
    }

    fn plain(&self, k: usize, v: V) -> C64 {
        match v {
            V::Plain(w) => w,
            V::Edge(_) => plain_at(self.zeta(k), v),
        }
    }

    fn step(&self, k: usize, v: V) -> V {
        if self.comp(k) != 0 {
            return v;
        }
        let m = self.m;
        match v {
            V::Plain(w) => V::Plain(m.blaschke(w)),
            V::Edge(t) => {
                let z = self.zeta(k);
                let x = z * expm1c(-t);
                let ab = m.a.conj();
                let t2 = t - log1pc(x / (z + m.a)) + log1pc(ab * x / (1.0 + ab * z));
                if t2.norm() > T_SWITCH { V::Plain(self.zeta(k + 1) * (-t2).exp()) } else { V::Edge(t2) }
            }
        }
    }

    fn mobius(&self, k: usize, p: V, q: V) -> C64 {
        match (p, q) {
            (V::Plain(_), V::Plain(_)) => mobius_at(C64::new(1.0, 0.0), p, q),
            _ => mobius_at(self.zeta(k), p, q),
        }
    }

    fn origin_sample(&self) -> Sample {
        let (dz, d, e, rel) = self.m.base(self.j0, C64::new(0.0, 0.0));
        Sample {
            v: vec![V::Plain(C64::new(0.0, 0.0))],
            z: vec![self.m.cycle[self.j0] + dz],
            dz: vec![dz],
            d: vec![d],
            e: vec![e],
            rel: vec![rel],
        }
    }

    /// Continue a sample's orbit (already in the base disk) to `len` levels.
    fn extend(&self, s: &mut Sample, len: usize) {
        while s.v.len() < len {
            let k = s.v.len() - 1;
            let v = self.step(k, s.v[k]);
            let j = self.comp(k + 1);
            let (dz, d, e, rel) = self.m.base(j, self.plain(k + 1, v));
            s.v.push(v);
            s.z.push(self.m.cycle[j] + dz);
            s.dz.push(dz);
            s.d.push(d);
            s.e.push(e);
            s.rel.push(rel);
        }
    }

    fn forward(&self, v0: V) -> anyhow::Result<Vec<V>> {
        let radius = self.m.base_radius();
        let mut v = vec![v0];
        loop {
            let k = v.len() - 1;
            if let V::Plain(w) = v[k] {
                if w.norm() < radius {
                    return Ok(v);
                }
            }
            anyhow::ensure!(k < MAX_LEVELS, "orbit did not reach the base disk");
            let next = self.step(k, v[k]);
            v.push(next);
        }
    }

    /// φ⁻¹ along the orbit `v`, signs certified against `reference`. Returns the sample
    /// and the number of uncertified steps (only nonzero with `force`).
    fn pullback(&self, v: Vec<V>, reference: &mut Sample, force: bool) -> Result<(Sample, usize), usize> {
        let m = self.m;
        let n = v.len() - 1;
        self.extend(reference, n + 1);
        let zero = C64::new(0.0, 0.0);
        let mut s = Sample {
            z: vec![zero; n + 1],
            dz: vec![zero; n + 1],
            d: vec![zero; n + 1],
            e: vec![0.0; n + 1],
            rel: vec![0.0; n + 1],
            v,
        };
        let jn = self.comp(n);
        let (dz, d, e, rel) = m.base(jn, self.plain(n, s.v[n]));
        (s.z[n], s.dz[n], s.d[n], s.e[n], s.rel[n]) = (m.cycle[jn] + dz, dz, d, e, rel);
        let mut uncertified = 0;
        for k in (0..n).rev() {
            let j = self.comp(k);
            let zc = m.cycle[j];
            // the preimage near z*ⱼ: δ² + 2z*ⱼδ = δ′  ⇒  δ = 2δ′/(L + √(L² + 4δ′)), L = 2z*ⱼ
            let dn = s.dz[k + 1];
            let l = 2.0 * zc;
            let mut sq = (l * l + 4.0 * dn).sqrt();
            if (l.conj() * sq).re < 0.0 {
                sq = -sq;
            }
            let den = l + sq;
            let dplus = if den.norm() > 0.0 { 2.0 * dn / den } else { zero };
            let root = zc + dplus;
            let mm = root.norm();
            let ek = s.e[k + 1] / (mm + (mm * mm - s.e[k + 1]).max(0.0).sqrt())
                + 4e-16 * (dplus.norm() + dn.norm() / mm.max(1e-300));
            let wk = self.plain(k, s.v[k]);
            let nearest = |p: C64| if (root - p).norm() <= (root + p).norm() { root } else { -root };
            // Reference 1: the sample's own series / first-order value.
            let mut chosen = None;
            if wk.norm() < 0.5 {
                let (db, _, eb, _) = m.base(j, wk);
                let pb = zc + db;
                if eb + ek < pb.norm() {
                    chosen = Some(nearest(pb));
                }
            }
            // Reference 2: first-order prediction from the previous sample (O(r²) error).
            let zk = match chosen {
                Some(z) => z,
                None => {
                    let zeta = self.mobius(k, reference.v[k], s.v[k]);
                    let r = zeta.norm();
                    let f1 = reference.d[k] * one_minus_abs2(reference.v[k]);
                    let p = reference.z[k] + f1 * zeta;
                    let rl = reference.rel[k];
                    let bound = if r < 1.0 {
                        f1.norm() * ((1.0 + rl) * (r / ((1.0 - r) * (1.0 - r)) - r) + rl * r)
                    } else {
                        f64::INFINITY
                    };
                    if !(bound + ek + reference.e[k] < p.norm()) {
                        if !force {
                            return Err(k);
                        }
                        uncertified += 1;
                    }
                    nearest(p)
                }
            };
            s.z[k] = zk;
            s.dz[k] = if zk == root { dplus } else { -2.0 * zc - dplus };
            s.e[k] = ek;
            let tp = if j == 0 { m.blaschke_derivative(wk) } else { C64::new(1.0, 0.0) };
            s.d[k] = s.d[k + 1] * tp / (2.0 * zk);
            s.rel[k] = s.rel[k + 1] + ek / mm + 1e-15;
        }
        Ok((s, uncertified))
    }

    fn top(s: &Sample) -> Top {
        Top { v: s.v[0], z: s.z[0], d: s.d[0], e: s.e[0], rel: s.rel[0] }
    }

    /// Walk outward along the radius, from H = 0 to `h_end` (or until `stop` holds).
    fn walk(
        &self,
        start: &dyn Fn(f64) -> V,
        cfg: &InteriorRayConfig,
        h_end: f64,
        stop: &dyn Fn(&Sample) -> bool,
    ) -> anyhow::Result<(InteriorRay, Sample)> {
        let mut out = InteriorRay::default();
        let mut prev = self.origin_sample();
        let mut h_prev = 0.0;
        out.z.push((prev.z[0].re, prev.z[0].im));
        out.h.push(0.0);
        out.top.push(Self::top(&prev));
        loop {
            // the next multiple of the step, so the grid survives bisected steps
            let h_target = (((h_prev / cfg.hyp_step + 1e-9).floor() + 1.0) * cfg.hyp_step).min(h_end);
            let mut h_try = h_target;
            let mut q;
            loop {
                let v = self.forward(start(h_try))?;
                out.max_levels = out.max_levels.max(v.len());
                let force = h_try - h_prev < 1e-9;
                match self.pullback(v, &mut prev, force) {
                    Ok((s, unc)) => {
                        out.uncertified += unc;
                        q = s;
                        break;
                    }
                    Err(_) => h_try = 0.5 * (h_prev + h_try),
                }
            }
            out.samples += 1;
            self.refine(&mut prev, h_prev, &mut q, h_try, start, cfg, &mut out, 0);
            out.z.push((q.z[0].re, q.z[0].im));
            out.h.push(h_try);
            out.top.push(Self::top(&q));
            out.max_error = out.max_error.max(q.e[0]);
            h_prev = h_try;
            let done = stop(&q);
            prev = q;
            if done {
                out.reached = true;
                break;
            }
            if h_prev >= h_end {
                break;
            }
        }
        out.dist_upper = dist_upper(&prev);
        Ok((out, prev))
    }

    /// Insert midpoints between accepted samples p and q until the polyline is within
    /// `draw_tolerance` of the ray.
    #[allow(clippy::too_many_arguments)]
    fn refine(
        &self,
        p: &mut Sample,
        hp: f64,
        q: &mut Sample,
        hq: f64,
        start: &dyn Fn(f64) -> V,
        cfg: &InteriorRayConfig,
        out: &mut InteriorRay,
        depth: usize,
    ) {
        let (a, b) = (p.z[0], q.z[0]);
        if depth > 24 || (b - a).norm() < cfg.draw_tolerance {
            return;
        }
        let hm = 0.5 * (hp + hq);
        let Ok(v) = self.forward(start(hm)) else { return };
        let Ok((mut m, _)) = self.pullback(v, p, false) else { return };
        out.samples += 1;
        let zm = m.z[0];
        let ab = b - a;
        let t = (((zm - a) * ab.conj()).re / ab.norm_sqr()).clamp(0.0, 1.0);
        let dev = (zm - (a + ab * t)).norm();
        if dev <= cfg.draw_tolerance {
            return;
        }
        self.refine(p, hp, &mut m, hm, start, cfg, out, depth + 1);
        out.z.push((zm.re, zm.im));
        out.h.push(hm);
        out.top.push(Self::top(&m));
        out.max_error = out.max_error.max(m.e[0]);
        self.refine(&mut m, hm, q, hq, start, cfg, out, depth + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exray::{self, Keep, RayConfig};

    fn cfg() -> InteriorRayConfig {
        InteriorRayConfig { end_distance: 1e-7, draw_tolerance: 1e-3, ..Default::default() }
    }

    fn external_ends(c: (f64, f64), d: u64, nums: &[u64]) -> exray::LandedRays {
        let keep = Keep { full: Vec::new(), level_stride: 0, min_step: 0.0, store_zeta: false, probes: Vec::new() };
        let rc = RayConfig { min_log2_potential: -40.0, ..Default::default() };
        exray::trace_to_landing::<f64>(c, d, nums, &keep, &rc, 1e-8)
    }

    #[test]
    fn c_zero_is_the_identity() {
        let m = InteriorMap::new((0.0, 0.0)).unwrap();
        for (n, d) in [(0, 1), (1, 3), (1, 7), (3, 10), (5, 16)] {
            let s = m.welding(n, d).unwrap();
            assert!((s - n as f64 / d as f64).abs() < 1e-15, "h({n}/{d}) = {s}");
            let ray = m.ray(n, d, &cfg()).unwrap();
            assert!(ray.reached && ray.uncertified == 0);
            let want = cis(n as f64 / d as f64);
            for &(x, y) in &ray.z[1..] {
                let z = C64::new(x, y);
                assert!((z / z.norm() - want).norm() < 1e-12, "off the radius: {z}");
            }
            let (x, y) = *ray.z.last().unwrap();
            assert!((C64::new(x, y) - want).norm() < 2e-7);
        }
    }

    /// φ₁⁻¹(B(w_c)) = c, and the conjugacies φ₁⁻¹∘B = f∘φ₀⁻¹, φⱼ₊₁⁻¹ = f∘φⱼ⁻¹ at
    /// points reached along different radii.
    #[test]
    fn conjugacy_and_critical_point() {
        // main cardioid, the rabbit's component (and its centre), basilica, airplane
        for c in [(0.2, 0.0), (-0.5, 0.3), (0.2, 0.45), (-0.7, 0.2), (0.35, 0.1), (-0.1, 0.7), (-0.1226, 0.7449), (-1.1, 0.1), (-1.755, 0.0)] {
            let m = InteriorMap::new(c).unwrap();
            let p = m.period;
            let i1 = 1 % p;
            let (z, e, unc) = m.eval(i1, m.blaschke(m.wc), &cfg()).unwrap();
            assert!((z - m.c).norm() <= e.max(1e-14) && e < 1e-10 && unc == 0, "c = {c:?}: φ₁⁻¹(B(w_c)) − c = {} (± {e:.1e})", z - m.c);
            for w in [C64::new(0.3, 0.5), C64::new(-0.8, 0.1), C64::new(0.05, -0.97)] {
                for j in 0..p {
                    let (zw, ew, _) = m.eval(j, w, &cfg()).unwrap();
                    let (zb, eb, _) = if j == 0 { m.eval(i1, m.blaschke(w), &cfg()).unwrap() } else { m.eval(j + 1, w, &cfg()).unwrap() };
                    let f = zw * zw + m.c;
                    let tol = 1e-10 + eb + 2.0 * zw.norm() * ew;
                    assert!((f - zb).norm() < tol, "c = {c:?} (p = {p}), j = {j}, w = {w}: f(φ⁻¹w) = {f}, image {zb}");
                }
            }
        }
    }

    #[test]
    fn characteristic_arcs() {
        for (c, want) in [((-0.1, 0.7), (1, 2, 7)), ((-1.1, 0.1), (1, 2, 3)), ((-1.755, 0.0), (3, 4, 7)), ((-0.1, -0.7), (5, 6, 7))] {
            let m = InteriorMap::new(c).unwrap();
            let arc = m.characteristic_arc().unwrap();
            assert_eq!((arc.minus, arc.plus, arc.den), want, "c = {c:?}");
        }
    }

    /// Continued rays land where the certified external rays land, in every adjacent
    /// component, including preimage components.
    #[test]
    fn continuations_match_external_landing() {
        for (c, d) in [((-0.5, 0.3), 30u64), ((0.2, 0.45), 30), ((-0.74, 0.08), 30), ((-0.1, 0.7), 56), ((-1.1, 0.1), 24), ((-1.755, 0.0), 56)] {
            let m = InteriorMap::new(c).unwrap();
            let nums: Vec<u64> = (0..d).collect();
            let lr = external_ends(c, d, &nums);
            let landing = |k: u64| lr.landing[k as usize].map(|l| l.z).or(Some(lr.set.rays[k as usize].end));
            let (mut max_gap, mut count, mut depth): (f64, usize, usize) = (0.0, 0, 0);
            for &n in &nums {
                let rays = m.continuations(n, d, &cfg(), &landing).unwrap();
                if m.period == 1 {
                    assert_eq!(rays.len(), 1, "c = {c:?}, {n}/{d}");
                }
                let e = landing(n).unwrap();
                for ray in &rays {
                    assert!(ray.reached && ray.uncertified == 0, "c = {c:?}, {n}/{d}: {} uncertified", ray.uncertified);
                    let (x, y) = *ray.z.last().unwrap();
                    max_gap = max_gap.max((x - e.0).hypot(y - e.1));
                    depth = depth.max(ray.depth);
                }
                count += rays.len();
            }
            eprintln!("c = {c:?} (p = {}): {count} continuations of {d} rays, max depth {depth}, max gap {max_gap:.2e}", m.period);
            assert!(max_gap < 1e-5, "c = {c:?}: gap {max_gap}");
        }
    }

    /// For the rabbit, 1/7 lands at α between U₁ and U₀; 2/7 between U₁ and U₂ … and
    /// 1/14 at −α on U₀ and on a preimage of U₂.
    #[test]
    fn rabbit_contact_points() {
        let m = InteriorMap::new((-0.1, 0.7)).unwrap();
        let d = 14;
        let nums: Vec<u64> = (0..d).collect();
        let lr = external_ends((-0.1, 0.7), d, &nums);
        let landing = |k: u64| lr.landing[k as usize].map(|l| l.z);
        let comps = |n: u64| {
            let mut v: Vec<(usize, usize)> =
                m.continuations(n, d, &cfg(), &landing).unwrap().iter().map(|r| (r.depth, r.target)).collect();
            v.sort();
            v
        };
        assert_eq!(comps(2), vec![(0, 0), (0, 1)]); // 1/7 (= 2/14)
        assert_eq!(comps(4), vec![(0, 1), (0, 2)]); // 2/7
        assert_eq!(comps(8), vec![(0, 0), (0, 2)]); // 4/7
        assert_eq!(comps(1), vec![(0, 0), (1, 0)]); // 1/14
    }

    #[test]
    fn components_and_pull_back() {
        let m = InteriorMap::new((-0.1, 0.7)).unwrap();
        let comps = m.components(4, 0.0, 1000);
        // 3 cycle components, then (p−1)·2^{n−1} = 2, 4, 8 preimages per depth up to 4
        assert_eq!(comps.len(), 3 + 2 + 4 + 8 + 16);
        for cmp in comps.iter().filter(|c| c.depth > 0) {
            // f^depth maps the centre onto the target's cycle point
            let mut z = cmp.centre;
            for _ in 0..cmp.depth {
                z = z * z + m.c;
            }
            assert!((z - m.cycle[cmp.target]).norm() < 1e-12);
            let ray = m.ray_symbolic(cmp.target, 1, 3, &cfg()).unwrap();
            let pb = m.pull_back(&ray, &cmp.centres, true).unwrap();
            assert_eq!(pb.uncertified, 0, "{cmp:?}");
            let (x, y) = pb.z[0];
            assert!((C64::new(x, y) - cmp.centre).norm() < 1e-12);
            // every point maps onto the corresponding point of the target ray
            for (a, b) in pb.z.iter().zip(&ray.z) {
                let mut w = C64::new(a.0, a.1);
                for _ in 0..cmp.depth {
                    w = w * w + m.c;
                }
                assert!((w - C64::new(b.0, b.1)).norm() < 1e-9);
            }
        }
    }

    #[test]
    fn symbolic_angle_round_trip() {
        let m = InteriorMap::new((-0.5, 0.3)).unwrap();
        for s in [0.0, 0.1, 0.25, 0.5, 0.77, 0.999] {
            let (k, d) = m.symbolic_angle_of(s, 52);
            let back = m.angle_orbit(k, d).unwrap().angle(0);
            assert!((back - s).abs() < 1e-6, "s = {s}: s({k}/{d}) = {back}");
        }
        let v: Vec<f64> = (0..64).map(|k| m.welding(k, 64).unwrap()).collect();
        assert!(v.windows(2).all(|w| w[0] < w[1]));
    }

    /// Cost per ray: `cargo test --release --lib interior_timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn interior_timing() {
        for c in [(-0.5, 0.3), (0.2, 0.0), (-0.74, 0.08), (0.24, 0.5), (-0.1, 0.7), (-0.1226, 0.7449), (-1.755, 0.0)] {
            let Ok(m) = InteriorMap::new(c) else { continue };
            let cfg = InteriorRayConfig { end_distance: 1e-5, draw_tolerance: 2e-5, ..Default::default() };
            let t = std::time::Instant::now();
            let (mut samples, mut levels, mut unc) = (0, 0, 0);
            for k in 0..64 {
                let r = m.ray_symbolic(1 % m.period, k, 64, &cfg).unwrap();
                samples += r.samples;
                levels = levels.max(r.max_levels);
                unc += r.uncertified;
            }
            eprintln!(
                "c = {c:?} p = {} |λ| = {:.3}: {:.1} ms/ray, {:.0} samples/ray, max levels {levels}, uncertified {unc}",
                m.period,
                m.lambda.norm(),
                t.elapsed().as_secs_f64() * 1000.0 / 64.0,
                samples as f64 / 64.0
            );
        }
    }
}
