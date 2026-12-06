//! Images of lamination leaves under the inverse Böttcher map ψ = φ⁻¹, with certified
//! samples.
//!
//! A leaf between angles θa and θb is drawn in the unit disk as a hyperbolic geodesic
//! (or a straight chord), inverted to |w| > 1, and mapped by ψ onto the dynamical plane
//! of z² + c. The image is a curve in the basin of ∞ that lands at the landing points
//! of the external rays θa and θb.
//!
//! **Exact sample angles.** Each geodesic is a graph over angle, so it is sampled at the
//! dyadic subdivision angles θ(u) = θa + u·Δ, u = i/2^B, with Δ the shorter arc. These are
//! exact rationals over den = D·2^B, and the set is (nearly) closed under doubling: the
//! image of leaf L is a leaf σ(L) with twice the span and the same u. ψ is then taken
//! from the ray *at that exact angle* (`exray::psi_on_rays`). The only correction is
//! radial (to the nearest potential level), with a rigorous de Branges bound.
//!
//! **Sampling.** The parameter u starts on a uniform grid, plus geometric points 2^-k
//! toward both ends. Intervals are then bisected until the image midpoint lies within
//! the simplification tolerance of the chord (a midpoint test: a heuristic, not a proof).
//!
//! **Ends.** Near an endpoint a geodesic meets the circle at a right angle, so its angle
//! offset is O(V²) at potential V. Below the last sample it follows the ray θa to within
//! about |ψ'·h|, which is computed and reported as the junction gap. The curve is
//! continued along the ray, traced to its landing point by `exray::trace_to_landing`
//! (within the end tolerance). Leaves sharing an endpoint share that tail, so each tail
//! is returned once (`LeafImages::tails`). Straight chords meet the circle obliquely,
//! so for them the ray tail is only an approximation.

use crate::exray::{self, Keep, RayConfig};
use crate::Rational64;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::{LN_2, PI};

/// Ratio |w| beyond which the inverted leaf is clipped (input points with |p| < 1/8).
pub const W_CLIP: f64 = 8.0;

#[derive(Clone, Debug)]
pub struct LeafImageConfig {
    pub c: (f64, f64),
    pub hyperbolic: bool,
    /// Ray ends within this of their landing points (z-units).
    pub end_tolerance: f64,
    /// Douglas–Peucker tolerance and midpoint-test tolerance (z-units).
    pub simplify_tolerance: f64,
    pub samples_per_doubling: usize,
    /// Maximum number of bisection passes.
    pub max_passes: usize,
    /// Potential-grid phases for `exray::psi_on_rays` (bound ∝ 1/phases²).
    pub phases: usize,
    /// Douglas–Peucker-simplify the output (false: raw certified samples).
    pub simplify: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LeafImageStats {
    pub leaves: usize,
    pub samples: usize,
    pub passes: usize,
    pub max_bound: f64,
    /// Samples dropped: ray cut at a precritical point (c ∉ M) or bound above tolerance.
    pub dropped: usize,
    pub max_junction_gap: f64,
    pub max_end_gap: f64,
    pub tails_over_tolerance: usize,
    pub uncertified_steps: u64,
    pub below_critical_steps: u64,
    pub max_q: f64,
    /// Midpoint tests still failing when `max_passes` ran out.
    pub unresolved_intervals: usize,
    pub sample_den: u64,
}

pub struct LeafImages {
    /// curves[set][leaf] = polylines (usually one; more if samples were dropped).
    pub curves: Vec<Vec<Vec<Vec<(f64, f64)>>>>,
    /// Endpoint ray tails (set index, polyline from the highest junction to the landing
    /// point), one per endpoint angle.
    pub tails: Vec<(usize, Vec<(f64, f64)>)>,
    pub stats: LeafImageStats,
}

fn gcd(a: u128, b: u128) -> u128 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// The curve of one leaf, in exact numerators.
#[derive(Clone, Copy, Debug)]
enum Spec {
    /// From angle s/D over the shorter arc of span d/D (0 < 2d < D).
    Arc { s: u64, d: u64 },
    /// Diameter half: radial segment at angle n/D from |w| = W_CLIP to the circle.
    Radial { n: u64 },
}

/// log₂ V at parameter u ∈ (0, 1) of a leaf of span Δ (turns), or None if clipped.
fn arc_log2v(delta: f64, u: f64, hyperbolic: bool) -> Option<f64> {
    let a = PI * delta;
    let cos_a = a.cos();
    // cos β − cos A = 2 sin(πΔu) sin(πΔ(1−u)), β = A(2u − 1)
    let diff = 2.0 * (PI * delta * u).sin() * (PI * delta * (1.0 - u)).sin();
    let wm1 = if hyperbolic {
        // |w| = D cos β + √(D² cos²β − 1), D = sec A
        let root = ((2.0 * PI * delta * u).sin() * (2.0 * PI * delta * (1.0 - u)).sin()).max(0.0).sqrt();
        (diff + root) / cos_a
    } else {
        diff / cos_a
    };
    if !(wm1 > 0.0) || 1.0 + wm1 > W_CLIP {
        return None;
    }
    Some((wm1.ln_1p() / LN_2).log2())
}

/// Distance from p to the segment ab.
fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Nearest point of `poly` to p: (segment index k, parameter t ∈ [0, 1] on (k, k+1),
/// the point, distance).
fn nearest_on(poly: &[(f64, f64)], p: (f64, f64)) -> (usize, f64, (f64, f64), f64) {
    if poly.len() < 2 {
        let q = poly.first().copied().unwrap_or((f64::NAN, f64::NAN));
        return (0, 0.0, q, (q.0 - p.0).hypot(q.1 - p.1));
    }
    let mut best = (0, 0.0, poly[0], f64::INFINITY);
    for k in 0..poly.len() - 1 {
        let (a, b) = (poly[k], poly[k + 1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let q = (a.0 + t * dx, a.1 + t * dy);
        let d = (p.0 - q.0).hypot(p.1 - q.1);
        if d < best.3 {
            best = (k, t, q, d);
        }
    }
    best
}

/// Images of the leaves in `sets` (each a list of (θa, θb) pairs).
pub fn leaf_images(sets: &[Vec<(Rational64, Rational64)>], cfg: &LeafImageConfig) -> anyhow::Result<LeafImages> {
    let mut stats = LeafImageStats::default();
    // ── Common denominator ──────────────────────────────────────────────────
    let mut d_l: u128 = 1;
    for set in sets {
        for &(a, b) in set {
            for r in [a, b] {
                let q = *r.denom() as u128;
                d_l = d_l / gcd(d_l, q) * q;
                anyhow::ensure!(d_l < (1u128 << 40), "leaf angle denominators too large (lcm ≥ 2^40)");
            }
        }
    }
    let d_l = d_l as u64;
    let bits_dl = 64 - d_l.leading_zeros();
    let b_bits: u32 = (52 - bits_dl).min(36);
    anyhow::ensure!(b_bits >= 12, "leaf angle denominators too large for exact sampling");
    let ticks: u64 = 1 << b_bits;
    let den: u64 = d_l << b_bits;
    stats.sample_den = den;
    let num_of = |r: Rational64| -> u64 {
        let r = r - Rational64::new(r.numer().div_euclid(*r.denom()), 1);
        (*r.numer() as u64) * (d_l / *r.denom() as u64)
    };

    // ── Curve specs ─────────────────────────────────────────────────────────
    // curve_of[set][leaf] = list of spec indices
    let mut specs: Vec<Spec> = Vec::new();
    let mut curve_of: Vec<Vec<Vec<usize>>> = Vec::new();
    for set in sets {
        let mut v = Vec::with_capacity(set.len());
        for &(a, b) in set {
            let (na, nb) = (num_of(a), num_of(b));
            let fwd = (nb + d_l - na) % d_l;
            let mut ids = Vec::new();
            if fwd == 0 {
                // degenerate leaf
            } else if 2 * fwd == d_l {
                ids.push(specs.len());
                specs.push(Spec::Radial { n: na });
                ids.push(specs.len());
                specs.push(Spec::Radial { n: nb });
            } else if 2 * fwd < d_l {
                ids.push(specs.len());
                specs.push(Spec::Arc { s: na, d: fwd });
            } else {
                ids.push(specs.len());
                specs.push(Spec::Arc { s: nb, d: d_l - fwd });
            }
            v.push(ids);
        }
        stats.leaves += set.len();
        curve_of.push(v);
    }

    // ── Samples ─────────────────────────────────────────────────────────────
    let ray_cfg = RayConfig {
        samples_per_doubling: cfg.samples_per_doubling,
        floor_log2_potential: -4000.0,
        ..Default::default()
    };
    let bound_limit = 0.2 * cfg.simplify_tolerance.min(cfg.end_tolerance);
    // samples[spec] = tick → Some(z) (None: clipped, cut or uncertified)
    let mut samples: Vec<BTreeMap<u64, Option<(f64, f64)>>> = vec![BTreeMap::new(); specs.len()];
    let query_of = |spec: &Spec, i: u64| -> Option<(u64, f64)> {
        match *spec {
            Spec::Arc { s, d } => {
                let delta = d as f64 / d_l as f64;
                let l = arc_log2v(delta, i as f64 / ticks as f64, cfg.hyperbolic)?;
                Some(((s << b_bits) + i * d, l))
            }
            Spec::Radial { n } => {
                // first grid level inside the clip radius: exact sample, zero offset
                let lt = ray_cfg.top_potential.log2();
                let sp = ray_cfg.samples_per_doubling.max(16) as f64;
                let l = lt - ((lt - W_CLIP.log2().log2()) * sp).ceil() / sp;
                Some((n << b_bits, l))
            }
        }
    };
    let evaluate = |pending: Vec<(usize, u64)>, samples: &mut Vec<BTreeMap<u64, Option<(f64, f64)>>>, stats: &mut LeafImageStats| {
        let mut qs = Vec::new();
        let mut owners = Vec::new();
        for (k, i) in pending {
            match query_of(&specs[k], i) {
                Some(q) => {
                    qs.push(q);
                    owners.push((k, i));
                }
                None => {
                    samples[k].insert(i, None);
                }
            }
        }
        let (mut vals, st) = exray::psi_on_rays::<f64>(cfg.c, den, &qs, &ray_cfg, cfg.phases);
        stats.uncertified_steps += st.uncertified;
        stats.below_critical_steps += st.below_critical;
        stats.max_q = stats.max_q.max(st.max_q);
        // bound ∝ (level offset)²: retry the few finite misses on an 8× finer phase grid
        let retry: Vec<usize> = (0..vals.len()).filter(|&q| vals[q].bound.is_finite() && vals[q].bound > bound_limit).collect();
        if !retry.is_empty() {
            let rq: Vec<(u64, f64)> = retry.iter().map(|&q| qs[q]).collect();
            let (rv, st) = exray::psi_on_rays::<f64>(cfg.c, den, &rq, &ray_cfg, 8 * cfg.phases);
            stats.uncertified_steps += st.uncertified;
            stats.below_critical_steps += st.below_critical;
            stats.max_q = stats.max_q.max(st.max_q);
            for (&q, v) in retry.iter().zip(rv) {
                if v.bound < vals[q].bound {
                    vals[q] = v;
                }
            }
        }
        for ((k, i), v) in owners.into_iter().zip(vals) {
            stats.samples += 1;
            let ok = v.bound <= bound_limit;
            if ok {
                stats.max_bound = stats.max_bound.max(v.bound);
            } else {
                stats.dropped += 1;
            }
            samples[k].insert(i, if ok { Some(v.z) } else { None });
        }
    };

    let mut init = Vec::new();
    for (k, spec) in specs.iter().enumerate() {
        if let Spec::Arc { .. } = spec {
            let mut set: HashSet<u64> = HashSet::new();
            for j in 1..32 {
                set.insert(j * (ticks >> 5));
            }
            for e in 6..=b_bits {
                set.insert(ticks >> e);
                set.insert(ticks - (ticks >> e));
            }
            init.extend(set.into_iter().map(|i| (k, i)));
        } else {
            init.push((k, 0));
        }
    }
    evaluate(init, &mut samples, &mut stats);
    stats.passes = 1;

    // Bisection: an interval is accepted once its midpoint is within tol of its chord.
    let tol = cfg.simplify_tolerance;
    let mut accepted: Vec<HashSet<u64>> = vec![HashSet::new(); specs.len()];
    let mut parent: HashMap<(usize, u64), (u64, u64)> = HashMap::new();
    for _ in 0..cfg.max_passes {
        let mut pending = Vec::new();
        for (k, sm) in samples.iter().enumerate() {
            let pts: Vec<(u64, Option<(f64, f64)>)> = sm.iter().map(|(&i, &z)| (i, z)).collect();
            for w in pts.windows(2) {
                let ((ia, za), (ib, zb)) = (w[0], w[1]);
                if ib - ia < 2 || za.is_none() || zb.is_none() || accepted[k].contains(&ia) {
                    continue;
                }
                let m = ia + (ib - ia) / 2;
                pending.push((k, m));
                parent.insert((k, m), (ia, ib));
            }
        }
        if pending.is_empty() {
            break;
        }
        let tested = pending.clone();
        evaluate(pending, &mut samples, &mut stats);
        stats.passes += 1;
        for (k, m) in tested {
            let (ia, ib) = parent[&(k, m)];
            let (za, zm, zb) = (samples[k][&ia], samples[k][&m], samples[k][&ib]);
            if let (Some(za), Some(zm), Some(zb)) = (za, zm, zb) {
                if seg_dist(zm, za, zb) <= 0.5 * tol {
                    accepted[k].insert(ia);
                    accepted[k].insert(m);
                }
            }
        }
    }
    for (k, sm) in samples.iter().enumerate() {
        let pts: Vec<(u64, Option<(f64, f64)>)> = sm.iter().map(|(&i, &z)| (i, z)).collect();
        for w in pts.windows(2) {
            if w[1].0 - w[0].0 >= 2 && w[0].1.is_some() && w[1].1.is_some() && !accepted[k].contains(&w[0].0) {
                stats.unresolved_intervals += 1;
            }
        }
    }

    // ── Tails: endpoint rays traced to their landing points ─────────────────
    let mut ends: Vec<u64> = Vec::new();
    for spec in &specs {
        match *spec {
            Spec::Arc { s, d } => {
                ends.push(s);
                ends.push((s + d) % d_l);
            }
            Spec::Radial { n } => ends.push(n),
        }
    }
    ends.sort_unstable();
    ends.dedup();
    let keep = Keep { full: (0..ends.len()).collect(), ..Default::default() };
    let lr = exray::trace_to_landing::<f64>(cfg.c, d_l, &ends, &keep, &ray_cfg, cfg.end_tolerance);
    stats.uncertified_steps += lr.set.stats.uncertified;
    stats.below_critical_steps += lr.set.stats.below_critical;
    stats.max_q = stats.max_q.max(lr.set.stats.max_q);
    let tails: HashMap<u64, Vec<(f64, f64)>> = ends
        .iter()
        .enumerate()
        .map(|(k, &n)| {
            let r = &lr.set.rays[k];
            let mut z = r.z.clone();
            if r.crash_level.is_none() {
                if let Some(ld) = lr.landing[k] {
                    if z.last() != Some(&ld.z) {
                        z.push(ld.z);
                    }
                }
                stats.max_end_gap = stats.max_end_gap.max(lr.gap[k]);
                if lr.gap[k] > cfg.end_tolerance {
                    stats.tails_over_tolerance += 1;
                }
            }
            (n, z)
        })
        .collect();
    // ── Assemble ────────────────────────────────────────────────────────────
    // Leaves sharing an endpoint share that ray's tail, so each tail is drawn once:
    // from the highest junction of the leaves using it down to the landing point, in
    // the lowest-index set using it. Each leaf curve stops at its junction, which lies
    // on the tail (within `max_junction_gap`).
    let mut spec_set: Vec<usize> = vec![usize::MAX; specs.len()];
    for (si, set) in curve_of.iter().enumerate() {
        for ids in set {
            for &k in ids {
                spec_set[k] = spec_set[k].min(si);
            }
        }
    }
    // Join tolerance: a leaf curve is replaced by its endpoint's tail where it stays
    // within this distance of that ray all the way down.
    let join_tol = 0.5 * tol;
    // endpoint → (set, (segment, t) of the highest join, join point)
    let mut tail_use: HashMap<u64, (usize, (usize, f64), (f64, f64))> = HashMap::new();
    let mut use_tail = |n: u64, k: usize, t: f64, q: (f64, f64), set: usize| {
        let e = tail_use.entry(n).or_insert((set, (k, t), q));
        e.0 = e.0.min(set);
        if (k, t) < e.1 {
            e.1 = (k, t);
            e.2 = q;
        }
    };
    let mut spec_lines: Vec<Vec<Vec<(f64, f64)>>> = Vec::with_capacity(specs.len());
    for (k, spec) in specs.iter().enumerate() {
        let sm = &samples[k];
        let mut lines: Vec<Vec<(f64, f64)>> = Vec::new();
        match *spec {
            Spec::Radial { n } => {
                if let Some(Some(p)) = sm.get(&0) {
                    let (sk, t, q, d) = nearest_on(&tails[&n], *p);
                    stats.max_junction_gap = stats.max_junction_gap.max(d);
                    use_tail(n, sk, t, q, spec_set[k]);
                }
            }
            Spec::Arc { s, d } => {
                let mut pts: Vec<Option<(f64, f64)>> = sm.values().copied().collect();
                let len = pts.len();
                // start: last sample of the leading run within join_tol of ray s
                let mut head: Option<(f64, f64)> = None;
                if sm.get(&1).is_some_and(|z| z.is_some()) {
                    let t = &tails[&s];
                    let mut cut = None;
                    for (i, z) in pts.iter().enumerate() {
                        let Some(z) = z else { break };
                        let (sk, tt, q, dist) = nearest_on(t, *z);
                        if dist > join_tol {
                            break;
                        }
                        cut = Some((i, sk, tt, q, dist));
                    }
                    if let Some((i, sk, tt, q, dist)) = cut {
                        stats.max_junction_gap = stats.max_junction_gap.max(dist);
                        use_tail(s, sk, tt, q, spec_set[k]);
                        for z in pts.iter_mut().take(i) {
                            *z = None;
                        }
                        head = Some(q);
                    }
                }
                let mut tail_pt: Option<(f64, f64)> = None;
                let e = (s + d) % d_l;
                if sm.get(&(ticks - 1)).is_some_and(|z| z.is_some()) {
                    let t = &tails[&e];
                    let mut cut = None;
                    for i in (0..len).rev() {
                        let Some(z) = pts[i] else { break };
                        let (sk, tt, q, dist) = nearest_on(t, z);
                        if dist > join_tol {
                            break;
                        }
                        cut = Some((i, sk, tt, q, dist));
                    }
                    if let Some((i, sk, tt, q, dist)) = cut {
                        stats.max_junction_gap = stats.max_junction_gap.max(dist);
                        use_tail(e, sk, tt, q, spec_set[k]);
                        for z in pts.iter_mut().skip(i + 1) {
                            *z = None;
                        }
                        tail_pt = Some(q);
                    }
                }
                let mut cur: Vec<(f64, f64)> = Vec::new();
                if let (Some(q), Some(Some(_))) = (head, pts.iter().find(|z| z.is_some())) {
                    cur.push(q);
                }
                let first_valid = pts.iter().position(|z| z.is_some());
                let last_valid = pts.iter().rposition(|z| z.is_some());
                for (i, &z) in pts.iter().enumerate() {
                    match z {
                        Some(p) => cur.push(p),
                        None if Some(i) > first_valid && Some(i) < last_valid => {
                            if cur.len() >= 2 {
                                lines.push(std::mem::take(&mut cur));
                            }
                            cur.clear();
                        }
                        None => {}
                    }
                }
                if let Some(q) = tail_pt {
                    cur.push(q);
                }
                if cur.len() >= 2 {
                    lines.push(cur);
                }
            }
        }
        spec_lines.push(lines.into_iter().map(|l| if cfg.simplify { exray::simplify_dp(&l, tol) } else { l }).collect());
    }
    let curves = curve_of
        .into_iter()
        .map(|set| set.into_iter().map(|ids| ids.into_iter().flat_map(|k| spec_lines[k].clone()).collect()).collect())
        .collect();
    let mut tail_lines: Vec<(usize, Vec<(f64, f64)>)> = tail_use
        .into_iter()
        .filter_map(|(n, (set, (k, _), q))| {
            let t = &tails[&n];
            let mut l = vec![q];
            l.extend_from_slice(&t[(k + 1).min(t.len())..]);
            (l.len() >= 2).then(|| (set, if cfg.simplify { exray::simplify_dp(&l, tol) } else { l }))
        })
        .collect();
    tail_lines.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(LeafImages { curves, tails: tail_lines, stats })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// c = −2: ψ(w) = w + 1/w, the image of a leaf is known exactly.
    #[test]
    fn chebyshev_leaf_images_are_exact() {
        let leaves = vec![
            (Rational64::new(1, 3), Rational64::new(2, 3)),
            (Rational64::new(1, 6), Rational64::new(5, 6)),
            (Rational64::new(1, 12), Rational64::new(5, 12)),
            (Rational64::new(0, 1), Rational64::new(1, 2)),
        ];
        let tol = 1e-4;
        for hyperbolic in [true, false] {
            let cfg = LeafImageConfig {
                c: (-2.0, 0.0),
                hyperbolic,
                end_tolerance: tol,
                simplify_tolerance: tol,
                samples_per_doubling: 32,
                max_passes: 12,
                phases: 16,
                simplify: true,
            };
            let res = leaf_images(&[leaves.clone()], &cfg).unwrap();
            let st = &res.stats;
            eprintln!("{st:?}");
            assert_eq!(st.uncertified_steps, 0);
            assert!(st.max_junction_gap < tol, "junction {}", st.max_junction_gap);
            // every drawn vertex lies on J's exterior image curve: check against ψ
            assert_eq!(res.tails.len(), 8, "one tail per endpoint angle");
            for (li, curve) in res.curves[0].iter().enumerate() {
                assert!(!curve.is_empty() || li == 3, "leaf {li} empty");
                for line in curve {
                    for &(x, y) in line {
                        // for c = −2, z = w + 1/w ⇒ w = (z ± √(z² − 4))/2 with |w| ≥ 1
                        let z = crate::dd::Cx::<f64>::new(x, y);
                        let four = crate::dd::Cx::<f64>::new(4.0, 0.0);
                        let r = (z * z - four).sqrt();
                        let half = crate::dd::Cx::<f64>::new(0.5, 0.0);
                        let mut w = (z + r) * half;
                        if w.norm() < 1.0 {
                            w = (z - r) * half;
                        }
                        // w must lie on the inverted leaf (or its landing point on |w| = 1)
                        let (a, b) = leaves[li];
                        let (ta, tb) = (*a.numer() as f64 / *a.denom() as f64, *b.numer() as f64 / *b.denom() as f64);
                        let p = (w.re / (w.norm() * w.norm()), -w.im / (w.norm() * w.norm()) * -1.0);
                        let (pa, pb) = ((2.0 * PI * ta).cos(), (2.0 * PI * ta).sin());
                        let (qa, qb) = ((2.0 * PI * tb).cos(), (2.0 * PI * tb).sin());
                        let dist = if hyperbolic && (tb - ta - 0.5).abs() > 1e-12 {
                            // circle through both endpoints orthogonal to the unit circle
                            let phi_m = PI * (ta + tb);
                            let half_span = PI * (tb - ta);
                            let (phi_m, half_span) = if half_span > PI / 2.0 { (phi_m + PI, PI - half_span) } else { (phi_m, half_span) };
                            let (cx, cy) = (phi_m.cos() / half_span.cos(), phi_m.sin() / half_span.cos());
                            ((p.0 - cx).hypot(p.1 - cy) - half_span.tan()).abs()
                        } else {
                            seg_dist(p, (pa, pb), (qa, qb))
                        };
                        // distance in the disk, measured in z units via |dz/dp| ≲ |w|²·|ψ'|
                        assert!(dist * w.norm().powi(2) < 1e-3 || (z.re.abs() <= 2.0 + tol && z.im.abs() < tol),
                            "leaf {li} hyperbolic={hyperbolic}: vertex ({x},{y}) off the curve by {dist:e} in the disk");
                    }
                }
            }
        }
    }
}
