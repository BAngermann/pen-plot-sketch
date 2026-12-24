//! Certified external rays of f(z) = z² + c by exact pull-back ("ray lifting").
//!
//! # Why the old method could make rays cross
//!
//! `riemann_iteration` iterates a *guess* forward until it escapes and then pulls back
//! with square roots. It picks each root by comparing with the guess's own forward
//! orbit. Near J forward iteration magnifies errors, and nothing guarantees the
//! comparison picks the right root. A wrong pick puts the point on another ray, which
//! is what shows up as crossings for some (c, step, iteration count) choices.
//!
//! # Method
//!
//! Write R_θ(V) for the point of the ray of angle θ at potential V (V = log₂|φ|).
//! Böttcher's equation φ(f(z)) = φ(z)² gives the exact identity
//!
//! ```text
//!     R_θ(V)² + c = R_{2θ}(2V)        ⇒   R_θ(V) = ±√(R_{2θ}(2V) − c)
//! ```
//!
//! For rational angles n/D the set {n/D} is closed under doubling, so every ray is a
//! square root of another ray *in the same set*. Sample all rays on one geometric
//! potential grid V_j = V₀·2^(−j/S) (S samples per halving), so the parent of level j
//! is level j−S. Every level is then computed from earlier ones by one square root per
//! ray. There is no forward iteration and no initial guess. The only decision is the
//! sign of the root, taken by continuity with the previous sample of the same ray.
//!
//! # Certificate for the sign
//!
//! The sign is the analytic continuation of √(w − c) along the parent's ray segment
//! from w_a = R_{2θ}(P_a) to w_b = R_{2θ}(P_b). That segment is the image under
//! ψ = φ⁻¹ of the radial segment [r_b, r_a]·e^{2πi·2θ}, r = 2^P. For c ∈ M, ψ is
//! univalent on |ζ| > 1, so on the disk B(r_a, r_a − 1). The Koebe distortion theorem
//! applied there (τ = (r_a − r_b)/(r_a − 1)) puts the whole segment inside the disk
//!
//! ```text
//!     D = D(w_a, |w_b − w_a| · ((1+τ)/(1−τ))²).
//! ```
//!
//! If c ∉ D, √(w − c) has a single-valued branch on D whose values stay within ±45° of
//! each other, so "the root nearest the previous sample" is the continuation. Each step
//! records q = radius(D)/|w_a − c|, and q < 1 certifies the step. (For c ∈ M Koebe's ¼
//! theorem also gives q ≤ 4τ(1+τ)²/(1−τ)⁴, so already S ≳ 6 suffices; S only controls
//! how smooth the drawn polyline is.) For c ∉ M the disk must avoid the critical level
//! r₀ = 2^{V(0)}; below it a step cannot be certified this way and is counted
//! separately.
//!
//! # Stability
//!
//! Every step is a contraction in the Böttcher coordinate (angles halve), so each
//! sample's rounding error does not accumulate. The result is accurate to a few ulps
//! of the local scale, except where an orbit passes extremely close to the critical
//! point. Running the same code in double-double (`exray::<DD>`) measures this
//! directly; `ray_check` does that.
//!
//! # Distance to J
//!
//! Alongside z the engine lifts ζ = V·dz/dV (chain rule: ζ_θ(V) = ζ_{2θ}(2V)/(2 R_θ(V))).
//! Milnor's distance estimate gives, with G = V ln2 and |∇G| = ln2/|dz/dV|,
//!
//! ```text
//!     sinh G / (2 e^G |∇G|)  <  dist(z, K)  <  2 sinh G / |∇G|,
//! ```
//!
//! so `dist_upper = 2·sinh(V ln2)/(V ln2)·|ζ|` is a rigorous upper bound on how far
//! a ray's end is from the filled Julia set.

use crate::dd::{Cx, Real};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f64::consts::LN_2;

/// Engine parameters.
#[derive(Clone, Debug)]
pub struct RayConfig {
    /// S: samples per halving of the potential (clamped to ≥ 16 so the Koebe
    /// certificate holds in the initial band).
    pub samples_per_doubling: usize,
    /// V₀: potential of level 0 (|w| = 2^V₀ there). The initial band V ∈ [V₀/2, V₀]
    /// is computed directly and must lie well outside J: with V₀ = 4, |w| ≥ 4, so
    /// |ψ(w) − w|/|w| ≈ |c|/(2|w|²) ≤ 6% for |c| ≤ 2 and the start is unambiguous.
    /// Larger V₀ only adds levels at high potential, where the geometric grid is
    /// coarse in Böttcher radius and the Koebe certificate gets weak.
    pub top_potential: f64,
    /// Trace at least down to log₂ V = this.
    pub min_log2_potential: f64,
    /// If set (in z-units): keep tracing past `min_log2_potential` until every stored
    /// ray's Koebe distance bound to K is below this, or `floor_log2_potential` is hit.
    pub end_tolerance: Option<f64>,
    pub floor_log2_potential: f64,
    /// For steps the Koebe certificate cannot cover (c ∉ M, below the critical
    /// level): a step is accepted only if the parent's step is shorter than this
    /// fraction of its distance to c. Otherwise the ray is marked as crashing there.
    pub ambiguity_threshold: f64,
}

impl Default for RayConfig {
    fn default() -> Self {
        Self {
            samples_per_doubling: 64,
            top_potential: 4.0,
            min_log2_potential: -40.0,
            end_tolerance: None,
            floor_log2_potential: -1000.0,
            ambiguity_threshold: 0.25,
        }
    }
}

/// Which samples to keep.
#[derive(Clone, Debug, Default)]
pub struct Keep {
    /// Indices (into the requested list) whose every sample is stored.
    pub full: Vec<usize>,
    /// Store all requested rays at every level index that is a multiple of this
    /// (0 = never). Used for equipotential (level-set) drawing.
    pub level_stride: usize,
    /// If > 0, a full ray's sample is stored only once it is more than this far
    /// (z-units) from the last stored one (the first and last are always kept), so
    /// the stored polyline stays within `min_step` of the computed one. 0 stores
    /// every sample, and sample k is then level k.
    pub min_step: f64,
    /// Also store ζ = V·dz/dV for every stored sample of the full rays.
    pub store_zeta: bool,
    /// Single samples to record: (index into the requested list, level). The values
    /// (z, ζ) come back in `RaySet::probe_values`, in this order.
    pub probes: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub struct TracedRay {
    /// Angle numerator over `RaySet::den`.
    pub num: u64,
    /// All samples from level 0, if requested in `Keep::full`; else empty.
    pub z: Vec<(f64, f64)>,
    /// log₂ of the potential at each point of `z` (exact at samples; linear in the
    /// point index along a parabolic tail)
    pub z_log2_potential: Vec<f64>,
    /// ζ for each sample in `z`, if `Keep::store_zeta`.
    pub zeta: Vec<(f64, f64)>,
    /// Final sample and its ζ = V dz/dV.
    pub end: (f64, f64),
    pub end_zeta: (f64, f64),
    /// Rigorous upper bound on dist(end, K) (z-units); NaN for crashed rays.
    pub dist_upper: f64,
    /// log₂ of the potential at the final sample.
    pub end_log2_potential: f64,
    /// Samples per halving this ray was traced with.
    pub samples_per_doubling: usize,
    /// Level at which the ray (or a ray in its forward orbit) hit an ambiguous step:
    /// it runs into a precritical point (only possible for c ∉ M). The ray is cut
    /// there: `z`, `end` stop at the last unambiguous sample.
    pub crash_level: Option<usize>,
    /// True if `z` was stored with `Keep::min_step` decimation (index ≠ level).
    pub decimated: bool,
    /// Parabolic landing only: the tail from the deepest traced sample to the landing
    /// point was closed with a straight segment. The value is the measured deviation
    /// (z-units) of the traced ray from that line over the final stretch, which bounds
    /// the error of the closing segment.
    pub tail_closed: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct CertStats {
    /// Largest Koebe ratio q seen (certified iff < 1).
    pub max_q: f64,
    /// Steps with q ≥ 1 above the critical level. Such a step is never accepted:
    /// the ray is cut there (see `TracedRay::crash_level`).
    pub uncertified: u64,
    /// Steps below the critical level (only possible for c ∉ M; not certified).
    pub below_critical: u64,
    /// Total lifting steps.
    pub steps: u64,
    /// Smallest cos(angle) between a new sample and the previous one (1 = straight).
    pub min_continuity_cos: f64,
    /// Largest heuristic ratio |w_b − w_a|/|w_a − c| over uncertified steps that were
    /// accepted (below `ambiguity_threshold`).
    pub max_q_heuristic: f64,
    /// Requested rays cut at a precritical point.
    pub crashed: usize,
}

#[derive(Clone, Debug)]
pub struct RaySet {
    pub c: (f64, f64),
    pub den: u64,
    pub samples_per_doubling: usize,
    pub top_potential: f64,
    /// Number of levels computed (levels are 0..levels).
    pub levels: usize,
    pub rays: Vec<TracedRay>,
    /// level_points[k] = (level index, point of each requested ray at that level).
    pub level_points: Vec<(usize, Vec<(f64, f64)>)>,
    /// End sample (z, ζ) of every ray in the doubling closure, keyed by numerator.
    pub closure_end: HashMap<u64, ((f64, f64), (f64, f64))>,
    /// Sample one halving above the end (level end − S) of every non-crashed closure ray.
    pub closure_prev: HashMap<u64, (f64, f64)>,
    pub closure_size: usize,
    /// (z, ζ) per `Keep::probes` entry; None if the ray was cut above that level or
    /// the trace stopped before it.
    pub probe_values: Vec<Option<((f64, f64), (f64, f64))>>,
    pub stats: CertStats,
    pub precision: &'static str,
}

impl RaySet {
    /// log₂ of the potential at level j.
    pub fn log2_potential(&self, j: usize) -> f64 {
        self.top_potential.log2() - j as f64 / self.samples_per_doubling as f64
    }
    pub fn potential(&self, j: usize) -> f64 {
        self.log2_potential(j).exp2()
    }
}

/// Potential of the critical value, log₂ form: V(c) = lim log₂|f^n(c)| / 2^n.
/// Returns None when the critical orbit stays bounded (c ∈ M, numerically).
pub fn critical_value_potential(c: (f64, f64)) -> Option<f64> {
    let (cr, ci) = c;
    let (mut x, mut y) = (cr, ci);
    for n in 0..100_000u32 {
        let r2 = x * x + y * y;
        if r2 > 1e40 {
            // V(f^n c) ≈ log₂|f^n c|, so V(c) = that / 2^n
            return Some(0.5 * r2.log2() / 2f64.powi(n as i32));
        }
        let nx = x * x - y * y + cr;
        y = 2.0 * x * y + ci;
        x = nx;
    }
    None
}

#[inline]
fn expm1_2(p: f64) -> f64 {
    // 2^p − 1 without cancellation for small p
    (p * LN_2).exp_m1()
}

/// Koebe factor K = ((1+τ)/(1−τ))² for the parent step between potentials
/// P_a > P_b, with univalence down to radius r₀ = 2^{p0} (p0 = 0 for c ∈ M).
/// Returns None if P_b is at or below the critical level.
fn koebe_factor(log2_pa: f64, log2_pb: f64, p0: f64) -> Option<f64> {
    let tau = if p0 == 0.0 && log2_pa < -30.0 {
        // r = 2^P with P < 2^-30: r − 1 = P ln2 (1 + O(P)), so τ = 1 − P_b/P_a to
        // relative accuracy 1e-9. Works even when P itself underflows f64.
        -expm1_2(log2_pb - log2_pa)
    } else {
        let pa = log2_pa.exp2();
        let pb = log2_pb.exp2();
        if pb <= p0 {
            return None;
        }
        // r_a − r_0 = 2^{p0}(2^{pa−p0} − 1), r_a − r_b = 2^{pb}(2^{pa−pb} − 1)
        let num = pb.exp2() * expm1_2(pa - pb);
        let den = p0.exp2() * expm1_2(pa - p0);
        num / den
    };
    if tau >= 1.0 {
        return None;
    }
    Some(((1.0 + tau) / (1.0 - tau)).powi(2))
}

/// Initial band: R_θ(V) for V ≥ V₀/2, by pulling ψ(W) ≈ W − c/(2W) back from a huge
/// equipotential (|W| ≥ 2^200, where the neglected O(W⁻³) term is below DD precision).
/// Branches here are unambiguous: |R − w| ≈ |c|/(2|w|) ≪ |w|.
pub fn initial_point<T: Real>(num: u64, den: u64, v: T, c: Cx<T>) -> (Cx<T>, Cx<f64>) {
    let mut m = 0u32;
    while v.as_f64() * 2f64.powi(m as i32) < 200.0 {
        m += 1;
    }
    let w_at = |k: u32| -> Cx<T> {
        let pk = v * T::from_f64(2f64.powi(k as i32));
        let r = T::exp2(pk);
        let n_k = ((num as u128 * (1u128 << k)) % den as u128) as u64;
        let (co, si) = T::cis_turns(n_k, den);
        Cx::new(co * r, si * r)
    };
    let big_w = w_at(m);
    let two = T::from_f64(2.0);
    let mut z = big_w - c / big_w.scale(two);
    // ζ = P·dz/dP = P ln2 · W ψ'(W), ψ'(W) ≈ 1 + c/(2W²)
    let p_m = v.as_f64() * 2f64.powi(m as i32);
    let (wr, wi) = big_w.to_f64();
    let wf = Cx::new(wr, wi);
    let (cr, ci) = c.to_f64();
    let cf = Cx::new(cr, ci);
    let mut zeta = (wf + cf / wf.scale(2.0)).scale(p_m * LN_2);
    for k in (0..m).rev() {
        let mut s = (z - c).sqrt();
        if s.dot(w_at(k)) < T::zero() {
            s = -s;
        }
        z = s;
        let (zr, zi) = z.to_f64();
        zeta = zeta / Cx::new(2.0 * zr, 2.0 * zi);
    }
    (z, zeta)
}

/// Trace the rays n/den for every n in `nums`.
///
/// `keep` selects what to store; `rays[i]` corresponds to `nums[i]`.
pub fn trace_rays<T: Real>(
    c: (f64, f64),
    den: u64,
    nums: &[u64],
    keep: &Keep,
    cfg: &RayConfig,
) -> RaySet {
    assert!(den >= 1 && den < (1 << 53));
    let s_per = cfg.samples_per_doubling.max(16);
    let cx: Cx<T> = Cx::from_f64(c.0, c.1);

    // ── Doubling closure ────────────────────────────────────────────────────
    let mut index: HashMap<u64, usize> = HashMap::new();
    let mut angles: Vec<u64> = Vec::new();
    let mut req_idx = Vec::with_capacity(nums.len());
    for &n0 in nums {
        let n0 = n0 % den;
        let mut n = n0;
        while !index.contains_key(&n) {
            index.insert(n, angles.len());
            angles.push(n);
            n = (2 * n as u128 % den as u128) as u64;
        }
        req_idx.push(index[&n0]);
    }
    let parent: Vec<usize> = angles
        .iter()
        .map(|&n| index[&((2 * n as u128 % den as u128) as u64)])
        .collect();
    let r = angles.len();

    // Univalence level: 0 for c ∈ M, V(0) = V(c)/2 otherwise.
    let p0 = critical_value_potential(c).map(|vc| 0.5 * vc).unwrap_or(0.0);
    let log2_v0 = cfg.top_potential.log2();
    let lv = |j: usize| log2_v0 - j as f64 / s_per as f64;

    // ── Storage ─────────────────────────────────────────────────────────────
    let ring_len = s_per + 1;
    let slot = |j: usize| j % ring_len;
    let mut ring_z: Vec<Cx<T>> = vec![Cx::new(T::zero(), T::zero()); ring_len * r];
    let mut ring_zeta: Vec<Cx<f64>> = vec![Cx::new(0.0, 0.0); ring_len * r];

    let mut full_pos: Vec<Option<usize>> = vec![None; nums.len()];
    for (k, &i) in keep.full.iter().enumerate() {
        full_pos[i] = Some(k);
    }
    let mut full_store: Vec<Vec<(f64, f64)>> = vec![Vec::new(); keep.full.len()];
    let mut level_store: Vec<Vec<f64>> = vec![Vec::new(); keep.full.len()];
    let mut zeta_store: Vec<Vec<(f64, f64)>> = vec![Vec::new(); if keep.store_zeta { keep.full.len() } else { 0 }];
    let mut level_points: Vec<(usize, Vec<(f64, f64)>)> = Vec::new();
    let mut probes_at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (p, &(_, lvl)) in keep.probes.iter().enumerate() {
        probes_at.entry(lvl).or_default().push(p);
    }
    let mut probe_values: Vec<Option<((f64, f64), (f64, f64))>> = vec![None; keep.probes.len()];

    let mut record = |j: usize, ring_z: &Vec<Cx<T>>, ring_zeta: &Vec<Cx<f64>>, crash_at: &Vec<Option<usize>>| {
        let base = slot(j) * r;
        if let Some(list) = probes_at.get(&j) {
            for &p in list {
                let i = req_idx[keep.probes[p].0];
                if crash_at[i].is_some_and(|l| l <= j) {
                    continue;
                }
                let zt = ring_zeta[base + i];
                probe_values[p] = Some((ring_z[base + i].to_f64(), (zt.re, zt.im)));
            }
        }
        for (k, &ri) in keep.full.iter().enumerate() {
            if crash_at[req_idx[ri]].is_some_and(|l| l <= j) {
                continue; // samples from the crash level on are not part of the ray
            }
            let p = ring_z[base + req_idx[ri]].to_f64();
            let st = &mut full_store[k];
            if keep.min_step > 0.0 {
                if let Some(&q) = st.last() {
                    if (p.0 - q.0).hypot(p.1 - q.1) <= keep.min_step {
                        continue;
                    }
                }
            }
            st.push(p);
            level_store[k].push(lv(j));
            if keep.store_zeta {
                let zt = ring_zeta[base + req_idx[ri]];
                zeta_store[k].push((zt.re, zt.im));
            }
        }
        if keep.level_stride > 0 && j % keep.level_stride == 0 {
            level_points.push((j, req_idx.iter().map(|&i| ring_z[base + i].to_f64()).collect()));
        }
    };

    let no_crash: Vec<Option<usize>> = vec![None; r];
    // ── Initial band: levels 0..=S ──────────────────────────────────────────
    for j in 0..=s_per {
        let v = T::exp2(T::from_f64(log2_v0) - T::from_f64(j as f64) / T::from_f64(s_per as f64));
        let vals: Vec<(Cx<T>, Cx<f64>)> =
            angles.par_iter().map(|&n| initial_point(n, den, v, cx)).collect();
        let base = slot(j) * r;
        for (i, (z, zeta)) in vals.into_iter().enumerate() {
            ring_z[base + i] = z;
            ring_zeta[base + i] = zeta;
        }
        record(j, &ring_z, &ring_zeta, &no_crash);
    }

    // ── Lifting ─────────────────────────────────────────────────────────────
    let mut stats = CertStats { min_continuity_cos: 1.0, ..Default::default() };
    let min_levels = ((log2_v0 - cfg.min_log2_potential) * s_per as f64).ceil() as usize;
    let max_levels = ((log2_v0 - cfg.floor_log2_potential) * s_per as f64).ceil() as usize;
    // Levels each closure ray is needed to. With probes only (no full rays, no level
    // sets), a ray is needed down to its deepest probe, and its parent S levels less;
    // below that its steps are neither certified nor counted. Otherwise: everywhere.
    let need: Vec<usize> = if keep.full.is_empty() && keep.level_stride == 0 && !keep.probes.is_empty() {
        let mut need = vec![0usize; r];
        let mut work: Vec<usize> = Vec::new();
        for &(ri, lvl) in &keep.probes {
            let i = req_idx[ri];
            if lvl > need[i] {
                need[i] = lvl;
                work.push(i);
            }
        }
        while let Some(i) = work.pop() {
            let p = parent[i];
            let np = need[i].saturating_sub(s_per);
            if np > need[p] {
                need[p] = np;
                work.push(p);
            }
        }
        need
    } else {
        vec![usize::MAX; r]
    };
    let mut j = s_per;
    let mut new_z: Vec<(Cx<T>, Cx<f64>, f64, f64)> = Vec::with_capacity(r);
    let mut crash_at: Vec<Option<usize>> = vec![None; r];
    let mut crash_end: Vec<((f64, f64), (f64, f64))> = vec![((0.0, 0.0), (0.0, 0.0)); r];
    loop {
        // Stopping rule, checked at the start of each new halving.
        if j >= min_levels && (j - s_per) % s_per == 0 {
            let done = match cfg.end_tolerance {
                None => true,
                Some(tol) => {
                    let v = lv(j).exp2();
                    let f = dist_factor(v);
                    let base = slot(j) * r;
                    req_idx.iter().all(|&i| {
                        let zt = ring_zeta[base + i];
                        f * (zt.re.hypot(zt.im)) < tol
                    })
                }
            };
            if done || j >= max_levels {
                break;
            }
        }
        j += 1;

        // Parent step P_a = 2V_{j−1} → P_b = 2V_j, i.e. log₂P = lv(·)+1.
        let kf = koebe_factor(lv(j - 1) + 1.0, lv(j) + 1.0, p0);
        let (sa, sb, sp, sn) = (slot(j - s_per - 1), slot(j - s_per), slot(j - 1), slot(j));
        debug_assert_eq!(sa, sn);
        let rz = &ring_z;
        let rzeta = &ring_zeta;
        (0..r)
            .into_par_iter()
            .map(|i| {
                let p = parent[i];
                let w_a = rz[sa * r + p];
                let w_b = rz[sb * r + p];
                let z_prev = rz[sp * r + i];
                let mut s = (w_b - cx).sqrt();
                if s.dot(z_prev) < T::zero() {
                    s = -s;
                }
                // certificate q = K·|w_b − w_a| / |w_a − c| (K = 1: heuristic ratio
                // where no Koebe disk is available)
                let q = kf.unwrap_or(1.0) * (w_b - w_a).norm().as_f64()
                    / (w_a - cx).norm().as_f64();
                let (sr, si) = s.to_f64();
                let (pr, pi) = z_prev.to_f64();
                let cosang = (sr * pr + si * pi) / (sr.hypot(si) * pr.hypot(pi));
                let zeta = rzeta[sb * r + p] / Cx::new(2.0 * sr, 2.0 * si);
                (s, zeta, q, cosang)
            })
            .collect_into_vec(&mut new_z);
        let base = sn * r;
        for (i, &(z, zeta, q, cosang)) in new_z.iter().enumerate() {
            if crash_at[i].is_none() && j <= need[i] {
                let parent_crashed = crash_at[parent[i]].is_some_and(|l| l + s_per <= j);
                let bad = if kf.is_none() {
                    stats.below_critical += 1;
                    let ok = q < cfg.ambiguity_threshold;
                    if ok && q > stats.max_q_heuristic {
                        stats.max_q_heuristic = q;
                    }
                    !ok
                } else {
                    if !(q < 1.0) {
                        stats.uncertified += 1;
                    } else if q > stats.max_q {
                        stats.max_q = q;
                    }
                    !(q < 1.0)
                };
                if bad || parent_crashed {
                    crash_at[i] = Some(j);
                    let zt = ring_zeta[sp * r + i];
                    crash_end[i] = (ring_z[sp * r + i].to_f64(), (zt.re, zt.im));
                }
            }
            ring_z[base + i] = z;
            ring_zeta[base + i] = zeta;
            if j <= need[i] && cosang < stats.min_continuity_cos {
                stats.min_continuity_cos = cosang;
            }
        }
        stats.steps += r as u64;
        record(j, &ring_z, &ring_zeta, &crash_at);
    }

    // ── Outputs ─────────────────────────────────────────────────────────────
    let base = slot(j) * r;
    let v_end = lv(j).exp2();
    let f = dist_factor(v_end);
    let rays = nums
        .iter()
        .enumerate()
        .map(|(k, &n)| {
            let i = req_idx[k];
            let mut z = full_pos[k].map(|p| std::mem::take(&mut full_store[p])).unwrap_or_default();
            let mut z_lv = full_pos[k].map(|p| std::mem::take(&mut level_store[p])).unwrap_or_default();
            let zeta = if keep.store_zeta {
                full_pos[k].map(|p| std::mem::take(&mut zeta_store[p])).unwrap_or_default()
            } else {
                Vec::new()
            };
            match crash_at[i] {
                None => {
                    let zt = ring_zeta[base + i];
                    TracedRay {
                        num: n % den,
                        z,
                        z_log2_potential: z_lv,
                        zeta,
                        end: ring_z[base + i].to_f64(),
                        end_zeta: (zt.re, zt.im),
                        dist_upper: f * zt.re.hypot(zt.im),
                        end_log2_potential: lv(j),
                        samples_per_doubling: s_per,
                        crash_level: None,
                        decimated: keep.min_step > 0.0,
                        tail_closed: None,
                    }
                }
                Some(l) => {
                    // recording stopped at level l, so `z` already ends before the crash
                    let (e, zt) = crash_end[i];
                    if z.last() != Some(&e) && !z.is_empty() {
                        z.push(e);
                        z_lv.push(lv(l - 1));
                    }
                    TracedRay {
                        num: n % den,
                        z,
                        z_log2_potential: z_lv,
                        zeta,
                        end: e,
                        end_zeta: zt,
                        dist_upper: f64::NAN,
                        end_log2_potential: lv(l - 1),
                        samples_per_doubling: s_per,
                        crash_level: Some(l),
                        decimated: keep.min_step > 0.0,
                        tail_closed: None,
                    }
                }
            }
        })
        .collect();
    let closure_end = angles
        .iter()
        .enumerate()
        .map(|(i, &n)| match crash_at[i] {
            None => {
                let zt = ring_zeta[base + i];
                (n, (ring_z[base + i].to_f64(), (zt.re, zt.im)))
            }
            Some(_) => (n, crash_end[i]),
        })
        .collect();
    stats.crashed = req_idx.iter().filter(|&&i| crash_at[i].is_some()).count();
    let prev_base = slot(j - s_per) * r;
    let closure_prev = angles
        .iter()
        .enumerate()
        .filter(|(i, _)| crash_at[*i].is_none())
        .map(|(i, &n)| (n, ring_z[prev_base + i].to_f64()))
        .collect();

    RaySet {
        c,
        den,
        samples_per_doubling: s_per,
        top_potential: cfg.top_potential,
        levels: j + 1,
        rays,
        level_points,
        closure_end,
        closure_prev,
        closure_size: r,
        probe_values,
        stats,
        precision: T::NAME,
    }
}

/// Bounding box (x0, x1, y0, y1) of J, from the ends of 2048 evenly spaced rays traced
/// close to J.
pub fn julia_bbox(c: (f64, f64)) -> (f64, f64, f64, f64) {
    let cfg = RayConfig { samples_per_doubling: 16, min_log2_potential: -30.0, ..Default::default() };
    let nums: Vec<u64> = (0..2048).collect();
    let rs = trace_rays::<f64>(c, 2048, &nums, &Keep::default(), &cfg);
    rs.rays.iter().fold((f64::MAX, f64::MIN, f64::MAX, f64::MIN), |b, r| {
        (b.0.min(r.end.0), b.1.max(r.end.0), b.2.min(r.end.1), b.3.max(r.end.1))
    })
}

/// dist(z, K) < dist_factor(V)·|ζ|, with ζ = V dz/dV (Milnor's upper estimate).
pub fn dist_factor(v: f64) -> f64 {
    let g = v * LN_2;
    if g < 1e-8 { 2.0 } else { 2.0 * g.sinh() / g }
}

// ── Landing points ───────────────────────────────────────────────────────────

/// Preperiod l and period p of n/den under doubling.
pub fn angle_orbit_type(n: u64, den: u64) -> (usize, usize) {
    let mut seen: HashMap<u64, usize> = HashMap::new();
    let mut x = n % den;
    let mut k = 0;
    loop {
        if let Some(&first) = seen.get(&x) {
            return (first, k - first);
        }
        seen.insert(x, k);
        x = (2 * x as u128 % den as u128) as u64;
        k += 1;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Landing {
    /// Landing point.
    pub z: (f64, f64),
    /// |(f^p)'| at the periodic landing point of 2^l·θ (1 = parabolic).
    pub multiplier: f64,
    pub preperiod: usize,
    pub period: usize,
}

/// Landing point of the ray n/den, computed in precision T.
///
/// The periodic image θ_l = 2^l θ lands at a fixed point of f^p. That point is found
/// by Newton on f^p(z) − z, starting from the traced ray's end. It is then pulled back
/// l times, each time choosing the preimage nearest that angle's traced end. Returns
/// None if Newton does not converge.
pub fn landing_point<T: Real>(rs: &RaySet, n: u64) -> Option<Landing> {
    let den = rs.den;
    let (l, p) = angle_orbit_type(n, den);
    let c: Cx<T> = Cx::from_f64(rs.c.0, rs.c.1);
    let mut chain = Vec::with_capacity(l + 1);
    let mut x = n % den;
    for _ in 0..l {
        chain.push(x);
        x = (2 * x as u128 % den as u128) as u64;
    }
    let (zp, _) = rs.closure_end.get(&x)?;
    let mut z: Cx<T> = Cx::from_f64(zp.0, zp.1);
    let one = Cx::from_f64(1.0, 0.0);
    let two = T::from_f64(2.0);
    let mut lam = one;
    let mut converged = false;
    let mut prev_step = f64::INFINITY;
    for _ in 0..500 {
        let mut w = z;
        let mut d = one;
        for _ in 0..p {
            d = (d * w).scale(two);
            w = w * w + c;
        }
        lam = d;
        let step = (w - z) / (d - one);
        z = z - step;
        let sn = step.norm().as_f64();
        if !sn.is_finite() {
            return None;
        }
        // Converged once the step stops shrinking at roundoff level
        // (parabolic points converge only linearly).
        if sn <= 1e-28 * z.norm().as_f64().max(1.0) || (sn < 1e-14 && sn >= 0.9 * prev_step) {
            converged = true;
            break;
        }
        prev_step = sn;
    }
    if !converged {
        return None;
    }
    let lam_abs = lam.norm().as_f64();
    // Pull back along the preperiodic part.
    for &a in chain.iter().rev() {
        let (ze, _) = rs.closure_end.get(&a)?;
        let mut s = (z - c).sqrt();
        if s.dot(Cx::from_f64(ze.0, ze.1)) < T::zero() {
            s = -s;
        }
        z = s;
    }
    Some(Landing { z: z.to_f64(), multiplier: lam_abs, preperiod: l, period: p })
}

/// Continue one ray past the engine's depth with one sample per halving (S = 1),
/// lifting only its forward orbit. Used for parabolic landings, where the gap shrinks
/// like depth^(−1/q) and far more halvings are needed than any grid can hold.
///
/// Each step is certified like the engine's: with τ = ½ the Koebe factor is
/// K = ((1+τ)/(1−τ))² = 9, and the step is accepted iff 9·|parent step| < |w − c|.
/// The same disk bounds the chord between consecutive points, so the drawn tail is
/// within 9·step of the ray. Points are appended to `z` (decimated by `min_step`)
/// until |end − landing| ≤ tol or `max_halvings`. Returns (halvings done, all certified).
fn tail_lift(
    c: (f64, f64),
    den: u64,
    num: u64,
    end: &HashMap<u64, ((f64, f64), (f64, f64))>,
    prev: &HashMap<u64, (f64, f64)>,
    landing: (f64, f64),
    tol: f64,
    min_step: f64,
    max_halvings: u64,
    z_out: &mut Vec<(f64, f64)>,
) -> Option<(u64, bool, (f64, f64))> {
    // orbit of num (closed under doubling)
    let mut orbit: Vec<u64> = Vec::new();
    let mut idx: HashMap<u64, usize> = HashMap::new();
    let mut x = num % den;
    while !idx.contains_key(&x) {
        idx.insert(x, orbit.len());
        orbit.push(x);
        x = (2 * x as u128 % den as u128) as u64;
    }
    let parent: Vec<usize> = orbit.iter().map(|&n| idx[&((2 * n as u128 % den as u128) as u64)]).collect();
    let cx = Cx::<f64>::new(c.0, c.1);
    let mut a: Vec<Cx<f64>> = Vec::with_capacity(orbit.len());
    let mut b: Vec<Cx<f64>> = Vec::with_capacity(orbit.len());
    for n in &orbit {
        let (e, _) = end.get(n)?;
        let p = prev.get(n)?;
        a.push(Cx::new(e.0, e.1));
        b.push(Cx::new(p.0, p.1));
    }
    let mut certified = true;
    let mut last_stored = *z_out.last()?;
    let mut new = a.clone();
    for k in 1..=max_halvings {
        for i in 0..orbit.len() {
            let p = parent[i];
            let (w_a, w_b) = (b[p], a[p]);
            let mut s = (w_b - cx).sqrt();
            if s.dot(a[i]) < 0.0 {
                s = -s;
            }
            if !(9.0 * (w_b - w_a).norm() < (w_a - cx).norm()) {
                certified = false;
            }
            new[i] = s;
        }
        std::mem::swap(&mut b, &mut a); // b ← old a
        a.copy_from_slice(&new);
        let z = a[0].to_f64();
        if (z.0 - last_stored.0).hypot(z.1 - last_stored.1) > min_step {
            z_out.push(z);
            last_stored = z;
        }
        if (z.0 - landing.0).hypot(z.1 - landing.1) <= tol {
            if z_out.last() != Some(&z) {
                z_out.push(z);
            }
            return Some((k, certified, z));
        }
    }
    let z = a[0].to_f64();
    if z_out.last() != Some(&z) {
        z_out.push(z);
    }
    Some((max_halvings, certified, z))
}

/// Result of [`trace_to_landing`].
pub struct LandedRays {
    pub set: RaySet,
    /// Landing point per requested ray (None where Newton failed).
    pub landing: Vec<Option<Landing>>,
    /// |end − landing| per requested ray (Koebe dist bound where landing is None).
    pub gap: Vec<f64>,
    /// Tracing rounds needed.
    pub rounds: usize,
    /// True if every gap is below the tolerance.
    pub within_tolerance: bool,
}

/// Trace rays deep enough that every ray ends within `tol` (z-units) of its landing
/// point.
///
/// Round 1 traces all rays to `cfg.min_log2_potential` and computes the landing points
/// (in double-double). The depth still needed follows from the multiplier: a ray
/// approaches a repelling periodic point by |λ|^(1/p) per halving of potential, so it
/// needs p·ln(gap/tol)/ln|λ| more halvings. Near-parabolic points (|λ| ≈ 1) converge
/// only like 1/depth, so for those the depth is scaled by gap/tol.
///
/// Later rounds retrace *only the rays still above tolerance*. A ray's doubling
/// closure is just its forward orbit, so this stays cheap at any depth: parabolic
/// landings need log₂V ≈ −2000. The results are spliced into the set; each ray
/// records its own `end_log2_potential`. Stops at `cfg.floor_log2_potential`.
pub fn trace_to_landing<T: Real>(
    c: (f64, f64),
    den: u64,
    nums: &[u64],
    keep: &Keep,
    cfg: &RayConfig,
    tol: f64,
) -> LandedRays {
    let mut cfg = cfg.clone();
    cfg.end_tolerance = None;
    let mut set = trace_rays::<T>(c, den, nums, keep, &cfg);
    let land = |set: &RaySet| -> Vec<Option<Landing>> {
        set.rays
            .par_iter()
            .map(|r| if r.crash_level.is_some() { None } else { landing_point::<crate::dd::DD>(set, r.num) })
            .collect()
    };
    let mut landing = land(&set);
    let gap_of = |r: &TracedRay, l: &Option<Landing>| match (r.crash_level, l) {
        (Some(_), _) => 0.0, // crashed rays have no landing point; reported separately
        (None, Some(ld)) => (r.end.0 - ld.z.0).hypot(r.end.1 - ld.z.1),
        (None, None) => r.dist_upper,
    };
    let mut gap: Vec<f64> = set.rays.iter().zip(&landing).map(|(r, l)| gap_of(r, l)).collect();
    let is_full: Vec<bool> = {
        let mut v = vec![false; nums.len()];
        for &i in &keep.full {
            v[i] = true;
        }
        v
    };
    // Retrace the rays in `idx` with `sub_cfg` and splice them into the set.
    let splice = |set: &mut RaySet,
                      landing: &mut Vec<Option<Landing>>,
                      gap: &mut Vec<f64>,
                      idx: &[usize],
                      sub_cfg: &RayConfig| {
        let sub_nums: Vec<u64> = idx.iter().map(|&i| nums[i]).collect();
        let sub_keep = Keep {
            full: (0..idx.len()).filter(|&k| is_full[idx[k]]).collect(),
            level_stride: 0,
            // retraced rays can be very long (deep or finely sampled): decimate the
            // stored polyline to 1/20 of the end tolerance
            min_step: if keep.min_step > 0.0 { keep.min_step } else { tol / 20.0 },
            store_zeta: false,
            probes: Vec::new(),
        };
        let mut sub = trace_rays::<T>(c, den, &sub_nums, &sub_keep, sub_cfg);
        let sub_land = land(&sub);
        let st = &mut set.stats;
        st.max_q = st.max_q.max(sub.stats.max_q);
        st.max_q_heuristic = st.max_q_heuristic.max(sub.stats.max_q_heuristic);
        st.uncertified += sub.stats.uncertified;
        st.below_critical += sub.stats.below_critical;
        st.steps += sub.stats.steps;
        st.min_continuity_cos = st.min_continuity_cos.min(sub.stats.min_continuity_cos);
        // keep end and one-halving-above samples from the same trace
        for (n, e) in sub.closure_end.drain() {
            set.closure_end.insert(n, e);
            set.closure_prev.remove(&n);
        }
        for (n, p) in sub.closure_prev.drain() {
            set.closure_prev.insert(n, p);
        }
        for (k, (r, l)) in sub.rays.into_iter().zip(sub_land).enumerate() {
            let i = idx[k];
            gap[i] = gap_of(&r, &l);
            landing[i] = l;
            set.rays[i] = r;
        }
    };
    const MAX_REFINED_S: usize = 4096;
    let mut rounds = 1;
    loop {
        // 1. Rays cut at an ambiguous step: retry with 8× finer sampling. Ones still
        //    cut at MAX_REFINED_S genuinely run into a precritical point.
        let ambiguous: Vec<usize> = (0..nums.len())
            .filter(|&i| set.rays[i].crash_level.is_some() && set.rays[i].samples_per_doubling < MAX_REFINED_S)
            .collect();
        // 2. Rays ending too far from their landing point: trace deeper.
        let failing: Vec<usize> = (0..nums.len())
            .filter(|&i| {
                set.rays[i].crash_level.is_none()
                    && gap[i] > tol
                    && set.rays[i].end_log2_potential > cfg.floor_log2_potential + 1e-9
            })
            .collect();
        if (ambiguous.is_empty() && failing.is_empty()) || rounds >= 12 {
            break;
        }
        rounds += 1;
        if !ambiguous.is_empty() {
            // group by current S so each group is retraced at its own next resolution
            let mut by_s: HashMap<usize, Vec<usize>> = HashMap::new();
            for &i in &ambiguous {
                by_s.entry(set.rays[i].samples_per_doubling).or_default().push(i);
            }
            for (s_cur, idx) in by_s {
                let depth = idx.iter().map(|&i| set.rays[i].end_log2_potential).fold(cfg.min_log2_potential, f64::min);
                let sub_cfg = RayConfig {
                    samples_per_doubling: (s_cur * 8).min(MAX_REFINED_S),
                    min_log2_potential: depth,
                    ..cfg.clone()
                };
                splice(&mut set, &mut landing, &mut gap, &idx, &sub_cfg);
            }
        }
        if !failing.is_empty() {
            let mut need_l = f64::INFINITY;
            for &i in &failing {
                let l_now = set.rays[i].end_log2_potential;
                let g = gap[i];
                let extra = match landing[i] {
                    Some(ld) if ld.multiplier > 1.0 + 1e-3 => {
                        ld.period as f64 * (g / tol).ln() / ld.multiplier.ln() + 2.0
                    }
                    // parabolic / unknown: gap ~ 1/depth → scale the depth
                    _ => (-l_now).max(8.0) * (g / tol - 1.0).max(0.25),
                };
                need_l = need_l.min(l_now - extra);
            }
            // keep each ray's own S (refined rays stay refined)
            let mut by_s: HashMap<usize, Vec<usize>> = HashMap::new();
            for &i in &failing {
                by_s.entry(set.rays[i].samples_per_doubling).or_default().push(i);
            }
            for (s_cur, idx) in by_s {
                let sub_cfg = RayConfig {
                    samples_per_doubling: s_cur,
                    min_log2_potential: need_l.max(cfg.floor_log2_potential),
                    ..cfg.clone()
                };
                splice(&mut set, &mut landing, &mut gap, &idx, &sub_cfg);
            }
        }
    }
    set.stats.crashed = set.rays.iter().filter(|r| r.crash_level.is_some()).count();

    // Parabolic landing points: in the repelling petal a ray approaches z* only like
    // depth^(−1/q) for a q-petal point. Rays still short of tolerance at the floor are
    // continued with S = 1 tail lifting (certified, see `tail_lift`), up to
    // MAX_TAIL_HALVINGS. If that is still not enough, the tail is closed with a straight
    // segment to z*, but only if the traced ray's final stretch (within 2× the
    // remaining gap of z*) deviates from that line by less than the tolerance. That
    // measured deviation is reported as the error (`tail_closed`).
    const MAX_TAIL_HALVINGS: u64 = 2_000_000_000;
    let para: Vec<usize> = (0..nums.len())
        .filter(|&i| {
            set.rays[i].crash_level.is_none()
                && gap[i] > tol
                && landing[i].is_some_and(|ld| ld.multiplier < 1.0 + 1e-3)
        })
        .collect();
    if !para.is_empty() {
        // one consistent trace of these rays (and their orbits) at the floor depth
        let floor_cfg = RayConfig {
            min_log2_potential: cfg.floor_log2_potential,
            ..cfg.clone()
        };
        splice(&mut set, &mut landing, &mut gap, &para, &floor_cfg);
        let (ends, prevs) = (set.closure_end.clone(), set.closure_prev.clone());
        let results: Vec<(usize, Vec<(f64, f64)>, Option<(u64, bool, (f64, f64))>)> = para
            .par_iter()
            .filter(|&&i| gap[i] > tol)
            .map(|&i| {
                let mut z = set.rays[i].z.clone();
                if z.is_empty() {
                    z.push(set.rays[i].end);
                }
                let ld = landing[i].unwrap();
                let res = tail_lift(c, den, nums[i] % den, &ends, &prevs, ld.z, tol, tol / 20.0, MAX_TAIL_HALVINGS, &mut z);
                (i, z, res)
            })
            .collect();
        for (i, z, res) in results {
            if let Some((k, cert, e)) = res {
                let r = &mut set.rays[i];
                if is_full[i] {
                    r.z = z;
                }
                r.end = e;
                r.end_log2_potential -= k as f64;
                r.decimated = true;
                r.dist_upper = f64::NAN;
                if !cert {
                    set.stats.uncertified += 1;
                }
                set.stats.steps += k;
                gap[i] = (e.0 - landing[i].unwrap().z.0).hypot(e.1 - landing[i].unwrap().z.1);
            }
        }
    }
    for i in 0..nums.len() {
        let ld = match landing[i] {
            Some(ld) if gap[i] > tol && ld.multiplier < 1.0 + 1e-3 => ld,
            _ => continue,
        };
        let r = &mut set.rays[i];
        if r.z.len() < 3 {
            continue;
        }
        let e = r.end;
        let (dx, dy) = (ld.z.0 - e.0, ld.z.1 - e.1);
        let len = dx.hypot(dy);
        let mut dev: f64 = 0.0;
        let mut n_used = 0;
        for &p in r.z.iter().rev() {
            if (p.0 - ld.z.0).hypot(p.1 - ld.z.1) > 2.0 * len {
                break;
            }
            dev = dev.max(((p.0 - e.0) * dy - (p.1 - e.1) * dx).abs() / len);
            n_used += 1;
        }
        if n_used >= 3 && dev < tol {
            r.z.push(ld.z);
            r.end = ld.z;
            r.tail_closed = Some(dev);
            gap[i] = dev;
        }
    }
    // points appended by a parabolic tail: potentials interpolated linearly in the
    // point index down to the end's
    for r in set.rays.iter_mut() {
        let (n, m) = (r.z.len(), r.z_log2_potential.len());
        if m < n && m > 0 {
            let a = r.z_log2_potential[m - 1];
            let b = r.end_log2_potential.min(a);
            for k in 1..=(n - m) {
                r.z_log2_potential.push(a + (b - a) * k as f64 / (n - m) as f64);
            }
        }
        r.z_log2_potential.truncate(n);
    }
    let within = gap.iter().all(|&g| g <= tol);
    LandedRays { set, landing, gap, rounds, within_tolerance: within }
}

// ── ψ = φ⁻¹ at arbitrary points ───────────────────────────────────────────────

/// First-order estimate of ψ(w) from one ray sample z = ψ(w₀), ζ = V₀·dz/dV at
/// w₀ = 2^V₀·e^{2πiθ₀}, for w = 2^V·e^{2πi(θ₀ + dθ)} (dθ in turns, |dθ| ≤ ½).
/// Returns (estimate, rigorous error bound), or None if w is outside the disk of
/// univalence around w₀ (ψ univalent on |w| > 2^p0).
///
/// ψ'(w₀)·h = ζ·(e^δ − 1)/(V₀ ln2) with h = w − w₀ = w₀(e^δ − 1). By de Branges
/// (|aₙ| ≤ n for the normalised univalent map of the disk B(w₀, ρ), ρ = |w₀| − 2^p0)
/// the remainder is at most |ψ'(w₀)h|·((1 − t)⁻² − 1), t = |h|/ρ.
pub fn first_order(
    z: (f64, f64),
    zeta: (f64, f64),
    log2v0: f64,
    log2v: f64,
    dtheta: f64,
    p0: f64,
) -> Option<((f64, f64), f64)> {
    let v0 = log2v0.exp2();
    let v = log2v.exp2();
    let a = (v - v0) * LN_2;
    let b = 2.0 * std::f64::consts::PI * dtheta;
    // e^δ − 1 without cancellation
    let em1 = (a.exp_m1() * b.cos() - 2.0 * (0.5 * b).sin().powi(2), a.exp() * b.sin());
    let em1_abs = em1.0.hypot(em1.1);
    // ρ/|w₀| = (|w₀| − 2^p0)/|w₀|
    let rho_over_w0 = if p0 == 0.0 { -(-v0 * LN_2).exp_m1() } else { 1.0 - (p0 - v0).exp2() };
    if !(rho_over_w0 > 0.0) {
        return None;
    }
    let t = em1_abs / rho_over_w0;
    if !(t < 1.0) {
        return None;
    }
    let k = 1.0 / (v0 * LN_2);
    let (tx, ty) = zeta;
    let dz = ((tx * em1.0 - ty * em1.1) * k, (tx * em1.1 + ty * em1.0) * k);
    let bound = dz.0.hypot(dz.1) * ((1.0 - t).powi(-2) - 1.0);
    Some(((z.0 + dz.0, z.1 + dz.1), bound))
}

/// ψ at points w with *exact* angles: query k is (numerator over `den`, log₂V).
/// The rays at those angles are traced (certified as in [`trace_rays`]) and ψ(w) is
/// taken from the sample at the nearest level, with a purely radial first-order
/// correction and its de Branges bound. The bound is quadratic in the level offset, so
/// queries are split into `phases` groups by fractional level, and each group is traced
/// on a potential grid shifted to within 1/(2·phases) of a level of its queries. Points
/// on rays cut at a precritical point (c ∉ M) get an infinite bound.
pub fn psi_on_rays<T: Real>(
    c: (f64, f64),
    den: u64,
    queries: &[(u64, f64)],
    cfg: &RayConfig,
    phases: usize,
) -> (Vec<PsiValue>, CertStats) {
    let nan = PsiValue { z: (f64::NAN, f64::NAN), bound: f64::INFINITY };
    let mut out = vec![nan; queries.len()];
    let mut stats = CertStats { min_continuity_cos: 1.0, ..Default::default() };
    if queries.is_empty() {
        return (out, stats);
    }
    let phases = phases.max(1);
    let s = cfg.samples_per_doubling.max(16) as f64;
    let log2_top = cfg.top_potential.log2();
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); phases];
    for (q, &(_, l)) in queries.iter().enumerate() {
        let x = (log2_top - l) * s;
        let b = ((x - x.floor()) * phases as f64).round() as usize % phases;
        groups[b].push(q);
    }
    let p0 = critical_value_potential(c).map(|v| 0.5 * v).unwrap_or(0.0);
    for (b, group) in groups.iter().enumerate() {
        if group.is_empty() {
            continue;
        }
        let top = (log2_top - b as f64 / (phases as f64 * s)).exp2();
        let log2_top_b = top.log2();
        let mut index: HashMap<u64, usize> = HashMap::new();
        let mut nums: Vec<u64> = Vec::new();
        let mut probes = Vec::with_capacity(group.len());
        let mut min_l = f64::INFINITY;
        for &q in group {
            let (n, l) = queries[q];
            let n = n % den;
            let i = *index.entry(n).or_insert_with(|| {
                nums.push(n);
                nums.len() - 1
            });
            let lvl = ((log2_top_b - l) * s).round().max(0.0) as usize;
            probes.push((i, lvl));
            min_l = min_l.min(l);
        }
        let sub_cfg = RayConfig {
            top_potential: top,
            min_log2_potential: min_l - 1.0 / s,
            end_tolerance: None,
            ..cfg.clone()
        };
        let keep = Keep { full: Vec::new(), level_stride: 0, min_step: 0.0, store_zeta: false, probes };
        let set = trace_rays::<T>(c, den, &nums, &keep, &sub_cfg);
        let st = &set.stats;
        stats.max_q = stats.max_q.max(st.max_q);
        stats.max_q_heuristic = stats.max_q_heuristic.max(st.max_q_heuristic);
        stats.uncertified += st.uncertified;
        stats.below_critical += st.below_critical;
        stats.steps += st.steps;
        stats.crashed += st.crashed;
        stats.min_continuity_cos = stats.min_continuity_cos.min(st.min_continuity_cos);
        for ((&q, &(_, lvl)), pv) in group.iter().zip(&keep.probes).zip(&set.probe_values) {
            let Some((z, zeta)) = *pv else { continue };
            if let Some((z, bound)) = first_order(z, zeta, set.log2_potential(lvl), queries[q].1, 0.0, p0) {
                out[q] = PsiValue { z, bound };
            }
        }
    }
    (out, stats)
}

/// Result of [`psi_on_rays`].
#[derive(Clone, Copy, Debug)]
pub struct PsiValue {
    pub z: (f64, f64),
    /// Rigorous bound on |z − ψ(w)| (z-units); infinite if nothing could be certified.
    pub bound: f64,
}

// ── Polylines ────────────────────────────────────────────────────────────────

/// Douglas–Peucker simplification: every removed point is within `tol` of the
/// kept polyline (Hausdorff distance ≤ tol). Iterative, O(n log n) typical.
pub fn simplify_dp(pts: &[(f64, f64)], tol: f64) -> Vec<(f64, f64)> {
    let n = pts.len();
    if n <= 2 || tol <= 0.0 {
        return pts.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    let tol2 = tol * tol;
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (ax, ay) = pts[a];
        let (bx, by) = pts[b];
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        let mut worst = (0.0, a);
        for k in a + 1..b {
            let (px, py) = pts[k];
            let d2 = if len2 == 0.0 {
                (px - ax).powi(2) + (py - ay).powi(2)
            } else {
                let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
                (px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)
            };
            if d2 > worst.0 {
                worst = (d2, k);
            }
        }
        if worst.0 > tol2 {
            keep[worst.1] = true;
            stack.push((a, worst.1));
            stack.push((worst.1, b));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Proper intersections between segments of *different* polylines.
/// Returns (polyline i, polyline j, approximate crossing point).
pub fn find_crossings(polys: &[Vec<(f64, f64)>], cell: f64) -> Vec<(usize, usize, (f64, f64))> {
    let mut grid: HashMap<(i64, i64), Vec<(usize, usize)>> = HashMap::new();
    for (pi, poly) in polys.iter().enumerate() {
        for si in 0..poly.len().saturating_sub(1) {
            let (a, b) = (poly[si], poly[si + 1]);
            let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
            let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
            let (cx0, cx1) = ((x0 / cell).floor() as i64, (x1 / cell).floor() as i64);
            let (cy0, cy1) = ((y0 / cell).floor() as i64, (y1 / cell).floor() as i64);
            if (cx1 - cx0 + 1) * (cy1 - cy0 + 1) > 1_000_000 {
                continue; // absurdly long segment (far outside the drawing)
            }
            for gx in cx0..=cx1 {
                for gy in cy0..=cy1 {
                    grid.entry((gx, gy)).or_default().push((pi, si));
                }
            }
        }
    }
    let orient = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| -> f64 {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    };
    let mut found: HashMap<(usize, usize), (f64, f64)> = HashMap::new();
    for segs in grid.values() {
        for x in 0..segs.len() {
            for y in x + 1..segs.len() {
                let (pa, sa) = segs[x];
                let (pb, sb) = segs[y];
                if pa == pb {
                    continue;
                }
                let key = (pa.min(pb), pa.max(pb));
                if found.contains_key(&key) {
                    continue;
                }
                let (a, b) = (polys[pa][sa], polys[pa][sa + 1]);
                let (c, d) = (polys[pb][sb], polys[pb][sb + 1]);
                let (o1, o2) = (orient(a, b, c), orient(a, b, d));
                let (o3, o4) = (orient(c, d, a), orient(c, d, b));
                if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
                    let t = o1 / (o1 - o2);
                    found.insert(key, (c.0 + t * (d.0 - c.0), c.1 + t * (d.1 - c.1)));
                }
            }
        }
    }
    let mut v: Vec<_> = found.into_iter().map(|((i, j), p)| (i, j, p)).collect();
    v.sort_by_key(|x| (x.0, x.1));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dd::DD;

    fn all(den: u64) -> Vec<u64> { (0..den).collect() }

    /// c = 0: R_θ(V) = 2^V e^{2πiθ} exactly.
    #[test]
    fn c0_exact() {
        let cfg = RayConfig { samples_per_doubling: 16, min_log2_potential: -20.0, ..Default::default() };
        let keep = Keep { full: (0..12).collect(), level_stride: 0, min_step: 0.0, store_zeta: false, probes: Vec::new() };
        let rs = trace_rays::<f64>((0.0, 0.0), 12, &all(12), &keep, &cfg);
        assert_eq!(rs.stats.uncertified, 0);
        for ray in &rs.rays {
            for (j, &(x, y)) in ray.z.iter().enumerate() {
                let v = rs.potential(j);
                let a = 2.0 * std::f64::consts::PI * ray.num as f64 / 12.0;
                let e = ((x - v.exp2() * a.cos()).powi(2) + (y - v.exp2() * a.sin()).powi(2)).sqrt();
                assert!(e < 1e-13 * v.exp2().max(1.0), "θ={}/12 j={j} err={e:e}", ray.num);
            }
        }
    }

    /// c = −2: ψ(w) = w + 1/w exactly (Chebyshev), K = [−2, 2].
    fn chebyshev_err<T: Real>() -> f64 {
        let den = 2045;
        let cfg = RayConfig { samples_per_doubling: 32, min_log2_potential: -30.0, ..Default::default() };
        let nums: Vec<u64> = (0..den).step_by(7).collect();
        let keep = Keep { full: (0..nums.len()).collect(), level_stride: 0, min_step: 0.0, store_zeta: false, probes: Vec::new() };
        let rs = trace_rays::<T>((-2.0, 0.0), den, &nums, &keep, &cfg);
        assert_eq!(rs.stats.uncertified, 0, "{:?}", rs.stats);
        let mut worst: f64 = 0.0;
        for ray in &rs.rays {
            for (j, &(x, y)) in ray.z.iter().enumerate() {
                // exact value in DD
                let v = DD::from_f64(rs.log2_potential(j)).exp2();
                let r = v.exp2();
                let (co, si) = DD::cis_turns(ray.num, den);
                let w = Cx::new(co * r, si * r);
                let ex = w + w.recip();
                let (ex, ey) = ex.to_f64();
                let e = (x - ex).hypot(y - ey);
                worst = worst.max(e);
            }
        }
        worst
    }

    #[test]
    fn chebyshev_f64() {
        // Rays 1/4, 3/4 land on the critical point, where the inverse branch has
        // derivative 1/(2|z|) → ∞; f64 loses digits there but stays far below
        // anything visible (1e-9 z-units ≈ 1e-7 mm on A4).
        let e = chebyshev_err::<f64>();
        eprintln!("chebyshev f64 worst abs error {e:e}");
        assert!(e < 1e-9, "f64 worst abs error {e:e}");
    }

    #[test]
    fn chebyshev_dd() {
        // limited by the final to_f64 rounding of the stored samples
        let e = chebyshev_err::<DD>();
        eprintln!("chebyshev DD worst abs error {e:e}");
        assert!(e < 1e-15, "DD worst abs error {e:e}");
    }

    #[test]
    fn koebe_bound_is_tiny_for_c_in_m() {
        // rabbit, S=64: q should be far below 1 everywhere
        let cfg = RayConfig { samples_per_doubling: 64, min_log2_potential: -30.0, ..Default::default() };
        let rs = trace_rays::<f64>((-0.1226, 0.7449), 448, &all(448), &Keep::default(), &cfg);
        assert_eq!(rs.stats.uncertified, 0);
        assert_eq!(rs.stats.below_critical, 0);
        assert!(rs.stats.max_q < 0.5, "{:?}", rs.stats);
    }

    #[test]
    fn landing_rabbit_alpha() {
        // rays 1/7, 2/7, 4/7 land at the α fixed point of the rabbit
        let c = (-0.12256116687665362, 0.7448617666197442);
        // α is only weakly repelling (|λ| = 2|α| ≈ 1.107), so rays approach it by
        // ~1.107 per halving of potential: 150 halvings → ~2e-7.
        let cfg = RayConfig { samples_per_doubling: 32, min_log2_potential: -150.0, ..Default::default() };
        let rs = trace_rays::<f64>(c, 7, &[1, 2, 4], &Keep::default(), &cfg);
        let a = Cx::<f64>::new(0.25 - c.0, -c.1).sqrt(); // α = 1/2 − √(1/4 − c)
        let alpha = (0.5 - a.re, -a.im);
        for ray in &rs.rays {
            let ld = landing_point::<DD>(&rs, ray.num).unwrap();
            let zl = ld.z;
            assert!((zl.0 - alpha.0).hypot(zl.1 - alpha.1) < 1e-12, "{zl:?} vs {alpha:?}");
            assert!(ld.multiplier > 1.0 && ld.period == 3 && ld.preperiod == 0);
            assert!((ray.end.0 - alpha.0).hypot(ray.end.1 - alpha.1) < 1e-5);
        }
    }

    #[test]
    fn trace_to_landing_reaches_tolerance() {
        let c = (-0.1226, 0.7449);
        let nums: Vec<u64> = (0..448).collect();
        let cfg = RayConfig { samples_per_doubling: 32, min_log2_potential: -20.0, ..Default::default() };
        let lr = trace_to_landing::<f64>(c, 448, &nums, &Keep::default(), &cfg, 1e-4);
        assert!(lr.within_tolerance, "rounds {} max gap {:e}", lr.rounds, lr.gap.iter().cloned().fold(0.0, f64::max));
        assert!(lr.landing.iter().all(|l| l.is_some()));
    }

    /// c = 0.26 ∉ M lies on parameter ray 0, so dynamical ray 0 runs into the critical
    /// point. Every dyadic k/2^n ray maps onto it and must be cut. For den = 255 only
    /// ray 0 (n = 0) is dyadic.
    #[test]
    fn rays_into_precritical_points_are_cut() {
        let cfg = RayConfig { samples_per_doubling: 32, min_log2_potential: -30.0, ..Default::default() };
        let all16: Vec<u64> = (0..16).collect();
        let lr = trace_to_landing::<f64>((0.26, 0.0), 16, &all16, &Keep::default(), &cfg, 1e-3);
        assert_eq!(lr.set.stats.crashed, 16);
        let odd: Vec<u64> = (0..255).collect();
        let lr = trace_to_landing::<f64>((0.26, 0.0), 255, &odd, &Keep::default(), &cfg, 1e-3);
        let cut: Vec<u64> = lr.set.rays.iter().filter(|r| r.crash_level.is_some()).map(|r| r.num).collect();
        assert_eq!(cut, vec![0]);
        assert!(lr.within_tolerance);
    }

    /// Parabolic 1/3 root: rays landing on α converge like depth^(−1/3) and need the
    /// S = 1 tail. They must still end within tolerance, with every step certified.
    #[test]
    fn parabolic_tail_reaches_landing_point() {
        let c = (-0.125, 0.649519052838329);
        let cfg = RayConfig {
            samples_per_doubling: 32,
            min_log2_potential: -40.0,
            floor_log2_potential: -500.0,
            ..Default::default()
        };
        let lr = trace_to_landing::<f64>(c, 7, &[1, 2, 4], &Keep::default(), &cfg, 1e-3);
        assert!(lr.within_tolerance, "{:?}", lr.gap);
        assert_eq!(lr.set.stats.uncertified, 0);
        assert!(lr.landing.iter().all(|l| l.unwrap().multiplier < 1.0 + 1e-9));
    }

    #[test]
    fn dp_respects_tolerance() {
        let pts: Vec<(f64, f64)> = (0..1000).map(|k| {
            let t = k as f64 / 999.0 * 6.0;
            (t, (t * 3.0).sin())
        }).collect();
        let s = simplify_dp(&pts, 0.01);
        assert!(s.len() < 300);
        for &(px, py) in &pts {
            let d = s.windows(2).map(|w| {
                let ((ax, ay), (bx, by)) = (w[0], w[1]);
                let (dx, dy) = (bx - ax, by - ay);
                let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (px - ax - t * dx).hypot(py - ay - t * dy)
            }).fold(f64::INFINITY, f64::min);
            assert!(d <= 0.01 + 1e-12);
        }
    }

    #[test]
    fn crossings_detected() {
        let a = vec![(0.0, 0.0), (1.0, 1.0)];
        let b = vec![(0.0, 1.0), (1.0, 0.0)];
        let c = vec![(2.0, 0.0), (3.0, 0.0)];
        let x = find_crossings(&[a, b, c], 0.3);
        assert_eq!(x.len(), 1);
        assert_eq!((x[0].0, x[0].1), (0, 1));
    }
}
