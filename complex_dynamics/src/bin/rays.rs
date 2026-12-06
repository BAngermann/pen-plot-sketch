//! External (and internal) rays of the Julia set of z² + c.
//!
//! External rays come from the certified pull-back engine in `complex_dynamics::exray`
//! (see the module docs there and `ray_check` for the verification harness). Every
//! branch choice carries a Koebe certificate, and rays are traced until each one ends
//! within `end_tolerance_mm` of its true landing point. The drawn polylines are
//! Douglas–Peucker simplified with a bounded error (`simplify_tolerance_mm`).

use complex_dynamics::dd::DD;
use complex_dynamics::exray::{self, Keep, RayConfig, RaySet};
use complex_dynamics::interior::{Component, InteriorMap, InteriorRay, InteriorRayConfig};
use complex_dynamics::*;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Instant;
use vsvg::Color;
use whiskers::prelude::*;

/// Drawing convention: points are drawn as z·100 with `sketch.scale(scale/100)`, so one
/// z-unit is `scale` px (1 px = 1/96 in).
fn mm_per_unit(scale: f64) -> f64 {
    scale * 25.4 / 96.0
}

/// Points further than this from 0 (z-units) are not drawn.
const CLIP: f64 = 10.0;

/// Never trace deeper than this (log₂ of the potential).
const FLOOR_LOG2_POTENTIAL: f64 = -4000.0;

/// Cap on rays in adaptive refinement.
const MAX_RAYS: usize = 65536;

// ── Serialisable parameter snapshot ──────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone)]
struct SavedParams {
    denominator: Option<usize>,
    c_real: Option<f64>,
    c_imaginary: Option<f64>,
    draw_level_sets: Option<bool>,
    only_closest_level_set: Option<bool>,
    level_set_spacing: Option<usize>,
    level_set_refinement: Option<usize>,
    adaptive_refinement: Option<bool>,
    adaptive_threshold: Option<f64>,
    samples_per_doubling: Option<usize>,
    end_tolerance_mm: Option<f64>,
    simplify_tolerance_mm: Option<f64>,
    double_double: Option<bool>,
    density_mode: Option<bool>,
    max_gap_mm: Option<f64>,
    min_sep_mm: Option<f64>,
    priority_angles: Option<String>,
    margin_x_cm: Option<f64>,
    margin_y_cm: Option<f64>,
    interior_denominator: Option<usize>,
    interior_symbolic: Option<bool>,
    interior_depth: Option<usize>,
    interior_min_size_mm: Option<f64>,
    interior_density_mode: Option<bool>,
    interior_max_gap_mm: Option<f64>,
    interior_min_sep_mm: Option<f64>,
    interior_priority_angles: Option<String>,
}

// ── Cache key ─────────────────────────────────────────────────────────────────

#[derive(Clone, PartialEq, Default)]
struct RayParams {
    denominator: usize,
    c: (f64, f64),
    level_set_refinement: usize,
    level_set_spacing: usize,
    adaptive_refinement: bool,
    adaptive_threshold: f64,
    samples_per_doubling: usize,
    end_tolerance_units: f64,
    double_double: bool,
    density_mode: bool,
    max_gap_units: f64,
    min_sep_units: f64,
    /// only part of the key in density mode (simplification happens during selection)
    density_simplify_units: f64,
    /// density mode: priority angles (a, b) = a/b, reduced, 0 ≤ a < b
    priority: Vec<(u64, u64)>,
}

// ── App struct ────────────────────────────────────────────────────────────────

#[sketch_app]
struct ExternalRaySketch {
    #[param(slider, min = 1, max = 2048)]
    denominator: usize,

    #[param(slider, min = -1.8, max = 1.5, step = 0.00000001)]
    c_real: f64,

    #[param(slider, min = -1.8, max = 1.5, step = 0.00000001)]
    c_imaginary: f64,

    /// Size of one z-unit in px (1 px = 1/96 in)
    #[param(slider, min = 0.5, max = 500.0)]
    scale: f64,

    /// Left/right margin (cm): everything outside the plotting area is cropped exactly
    #[param(slider, min = 0.0, max = 5.0)]
    margin_x_cm: f64,

    /// Top/bottom margin (cm)
    #[param(slider, min = 0.0, max = 5.0)]
    margin_y_cm: f64,

    /// Samples per halving of the potential (smoothness of the drawn rays)
    #[param(slider, min = 16, max = 256)]
    samples_per_doubling: usize,

    /// Trace until every ray ends this close (mm, at the current scale) to its landing point
    #[param(slider, min = 0.005, max = 1.0)]
    end_tolerance_mm: f64,

    /// Max deviation (mm) of the simplified polyline from the computed ray
    #[param(slider, min = 0.0, max = 0.1)]
    simplify_tolerance_mm: f64,

    /// Compute in double-double instead of f64 (slower; f64 is verified adequate by ray_check)
    double_double: bool,

    /// Density mode: rays chosen so their ends on J are at most `max_gap_mm` apart, each
    /// drawn from J outward until it comes within `min_sep_mm` of a higher-priority ray
    density_mode: bool,

    /// Density mode: max distance (mm) between neighbouring ray ends along J
    #[param(slider, min = 0.05, max = 5.0)]
    max_gap_mm: f64,

    /// Density mode: rays stop when closer than this (mm) to an already drawn ray (0 = never)
    #[param(slider, min = 0.0, max = 2.0)]
    min_sep_mm: f64,

    /// Density mode: angles whose backward orbits are drawn first, e.g. "1/7,2/7,4/7"
    /// (the rabbit's α portrait: these rays land at α and its preimages). Rays with
    /// 2^k·θ in the list go before all others, by increasing k. Needs a denominator
    /// that is a multiple of the angles' odd denominators.
    priority_angles: String,

    draw_level_sets: bool,

    only_closest_level_set: bool,

    /// Interior rays (c hyperbolic): rays k/N of the interior Riemann map in every
    /// bounded Fatou component drawn (N = this; 0 = none)
    #[param(slider, min = 0, max = 512)]
    interior_denominator: usize,

    /// Interior rays: k/N are symbolic (dynamical) angles instead of angles evenly spaced
    /// at the centre. In the main cardioid interior ray k/N then lands where external ray
    /// k/N does.
    interior_symbolic: bool,

    /// Interior rays: also in preimages of the cycle's components up to this depth
    /// (at most 4096 components; `interior_min_size_mm` usually stops them sooner)
    #[param(slider, min = 0, max = 64)]
    interior_depth: usize,

    /// Interior rays: skip components smaller than this (mm, ≈ distance from the centre
    /// to J)
    #[param(slider, min = 0.0, max = 20.0)]
    interior_min_size_mm: f64,

    /// Interior density mode: angles bisected in each component until neighbouring ray
    /// ends on J are at most `interior_max_gap_mm` apart, each ray drawn from J inward
    /// until it comes within `interior_min_sep_mm` of an earlier one
    interior_density_mode: bool,

    /// Interior density mode: max distance (mm) between neighbouring ray ends along J
    #[param(slider, min = 0.05, max = 5.0)]
    interior_max_gap_mm: f64,

    /// Interior density mode: rays stop when closer than this (mm) to an already drawn
    /// interior ray (0 = never)
    #[param(slider, min = 0.0, max = 2.0)]
    interior_min_sep_mm: f64,

    /// Interior density mode: angles drawn first, e.g. "0" (the rays to each component's
    /// root). With `interior_symbolic` their backward orbits come first too: rays with
    /// 2^k·σ in the list, by increasing k (σ ↦ 2σ is the first-return map on the
    /// rays). Only angles among the candidates count, so the odd parts of their
    /// denominators must divide `interior_denominator`.
    interior_priority_angles: String,

    /// Draw every n-th sample level as a level set
    #[param(slider, min = 1, max = 400)]
    level_set_spacing: usize,

    #[param(slider, min = 1, max = 256)]
    level_set_refinement: usize,

    adaptive_refinement: bool,

    #[param(slider, min = 0.001, max = 0.5)]
    adaptive_threshold: f64,

    save_preset_name: String,
    save_preset: bool,
    load_preset_name: String,
    load_preset: bool,
    refresh_presets: bool,

    #[skip]
    #[serde(skip)]
    cache_valid: bool,
    #[skip]
    #[serde(skip)]
    cached_params: RayParams,
    #[skip]
    #[serde(skip)]
    cached_set: Option<RaySet>,
    /// Indices into cached_set.rays of the rays that are drawn
    #[skip]
    #[serde(skip)]
    cached_base: Vec<usize>,
    #[skip]
    #[serde(skip)]
    cached_simplify: (f64, f64),
    #[skip]
    #[serde(skip)]
    cached_polylines: Vec<Vec<(f64, f64)>>,
    #[skip]
    #[serde(skip)]
    cached_info: Vec<(String, String)>,
    /// Density-mode rays (by angle), candidates and level sets
    #[skip]
    #[serde(skip)]
    cached_density: DensityCache,
    #[skip]
    #[serde(skip)]
    cached_select_key: Option<(u64, u64, Vec<(u64, u64)>)>,
    /// Interior Riemann-map rays
    #[skip]
    #[serde(skip)]
    cached_interior: InteriorCache,
}

impl Default for ExternalRaySketch {
    fn default() -> Self {
        Self {
            denominator: 15,
            c_real: 0.0,
            c_imaginary: 1.0,
            scale: 10.0,
            margin_x_cm: 1.0,
            margin_y_cm: 1.0,
            samples_per_doubling: 64,
            end_tolerance_mm: 0.05,
            simplify_tolerance_mm: 0.005,
            double_double: false,
            density_mode: false,
            max_gap_mm: 0.5,
            min_sep_mm: 0.25,
            priority_angles: String::new(),
            draw_level_sets: false,
            only_closest_level_set: false,
            interior_denominator: 0,
            interior_symbolic: false,
            interior_depth: 3,
            interior_min_size_mm: 2.0,
            interior_density_mode: false,
            interior_max_gap_mm: 0.5,
            interior_min_sep_mm: 0.25,
            interior_priority_angles: String::new(),
            level_set_spacing: 64,
            level_set_refinement: 4,
            adaptive_refinement: false,
            adaptive_threshold: 0.05,
            save_preset_name: String::new(),
            save_preset: false,
            load_preset_name: String::new(),
            load_preset: false,
            refresh_presets: false,
            cache_valid: false,
            cached_params: RayParams::default(),
            cached_set: None,
            cached_base: Vec::new(),
            cached_simplify: (f64::NAN, f64::NAN),
            cached_polylines: Vec::new(),
            cached_info: Vec::new(),
            cached_density: DensityCache::default(),
            cached_select_key: None,
            cached_interior: InteriorCache::default(),
        }
    }
}

// ── Preset helpers ────────────────────────────────────────────────────────────

impl ExternalRaySketch {
    fn to_saved_params(&self) -> SavedParams {
        SavedParams {
            denominator: Some(self.denominator),
            c_real: Some(self.c_real),
            c_imaginary: Some(self.c_imaginary),
            draw_level_sets: Some(self.draw_level_sets),
            only_closest_level_set: Some(self.only_closest_level_set),
            level_set_spacing: Some(self.level_set_spacing),
            level_set_refinement: Some(self.level_set_refinement),
            adaptive_refinement: Some(self.adaptive_refinement),
            adaptive_threshold: Some(self.adaptive_threshold),
            samples_per_doubling: Some(self.samples_per_doubling),
            end_tolerance_mm: Some(self.end_tolerance_mm),
            simplify_tolerance_mm: Some(self.simplify_tolerance_mm),
            double_double: Some(self.double_double),
            density_mode: Some(self.density_mode),
            max_gap_mm: Some(self.max_gap_mm),
            min_sep_mm: Some(self.min_sep_mm),
            priority_angles: Some(self.priority_angles.clone()),
            margin_x_cm: Some(self.margin_x_cm),
            margin_y_cm: Some(self.margin_y_cm),
            interior_denominator: Some(self.interior_denominator),
            interior_symbolic: Some(self.interior_symbolic),
            interior_depth: Some(self.interior_depth),
            interior_min_size_mm: Some(self.interior_min_size_mm),
            interior_density_mode: Some(self.interior_density_mode),
            interior_max_gap_mm: Some(self.interior_max_gap_mm),
            interior_min_sep_mm: Some(self.interior_min_sep_mm),
            interior_priority_angles: Some(self.interior_priority_angles.clone()),
        }
    }

    fn from_saved_params(&mut self, saved: SavedParams) {
        if let Some(v) = saved.denominator { self.denominator = v; }
        if let Some(v) = saved.c_real { self.c_real = v; }
        if let Some(v) = saved.c_imaginary { self.c_imaginary = v; }
        if let Some(v) = saved.draw_level_sets { self.draw_level_sets = v; }
        if let Some(v) = saved.only_closest_level_set { self.only_closest_level_set = v; }
        if let Some(v) = saved.level_set_spacing { self.level_set_spacing = v; }
        if let Some(v) = saved.level_set_refinement { self.level_set_refinement = v; }
        if let Some(v) = saved.adaptive_refinement { self.adaptive_refinement = v; }
        if let Some(v) = saved.adaptive_threshold { self.adaptive_threshold = v; }
        if let Some(v) = saved.samples_per_doubling { self.samples_per_doubling = v; }
        if let Some(v) = saved.end_tolerance_mm { self.end_tolerance_mm = v; }
        if let Some(v) = saved.simplify_tolerance_mm { self.simplify_tolerance_mm = v; }
        if let Some(v) = saved.double_double { self.double_double = v; }
        if let Some(v) = saved.density_mode { self.density_mode = v; }
        if let Some(v) = saved.max_gap_mm { self.max_gap_mm = v; }
        if let Some(v) = saved.min_sep_mm { self.min_sep_mm = v; }
        if let Some(v) = saved.priority_angles { self.priority_angles = v; }
        if let Some(v) = saved.margin_x_cm { self.margin_x_cm = v; }
        if let Some(v) = saved.margin_y_cm { self.margin_y_cm = v; }
        if let Some(v) = saved.interior_denominator { self.interior_denominator = v; }
        if let Some(v) = saved.interior_symbolic { self.interior_symbolic = v; }
        if let Some(v) = saved.interior_depth { self.interior_depth = v; }
        if let Some(v) = saved.interior_min_size_mm { self.interior_min_size_mm = v; }
        if let Some(v) = saved.interior_density_mode { self.interior_density_mode = v; }
        if let Some(v) = saved.interior_max_gap_mm { self.interior_max_gap_mm = v; }
        if let Some(v) = saved.interior_min_sep_mm { self.interior_min_sep_mm = v; }
        if let Some(v) = saved.interior_priority_angles { self.interior_priority_angles = v; }
    }

    fn write_preset(&self, name: &str) -> anyhow::Result<()> {
        save_preset("rays", name, &self.to_saved_params())
    }

    fn read_preset(&mut self, name: &str) -> anyhow::Result<()> {
        let saved: SavedParams = load_preset("rays", name)?;
        self.from_saved_params(saved);
        Ok(())
    }

    fn interior_request(&self) -> InteriorRequest {
        let mpu = mm_per_unit(self.scale);
        let dm = self.interior_density_mode;
        InteriorRequest {
            c: (self.c_real, self.c_imaginary),
            den: self.interior_denominator,
            symbolic: self.interior_symbolic,
            depth: self.interior_depth,
            min_size: self.interior_min_size_mm / mpu,
            max_gap: if dm { self.interior_max_gap_mm / mpu } else { 0.0 },
            min_sep: if dm { self.interior_min_sep_mm / mpu } else { 0.0 },
            priority: if dm { parse_angles(&self.interior_priority_angles) } else { Vec::new() },
            tol: self.end_tolerance_mm / mpu,
            simplify: self.simplify_tolerance_mm / mpu,
        }
    }

    fn current_params(&self) -> RayParams {
        RayParams {
            denominator: self.denominator.max(1),
            c: (self.c_real, self.c_imaginary),
            level_set_refinement: self.level_set_refinement.max(1),
            level_set_spacing: self.level_set_spacing.max(1),
            adaptive_refinement: self.adaptive_refinement,
            adaptive_threshold: self.adaptive_threshold,
            samples_per_doubling: self.samples_per_doubling,
            end_tolerance_units: self.end_tolerance_mm / mm_per_unit(self.scale),
            double_double: self.double_double,
            density_mode: self.density_mode,
            max_gap_units: if self.density_mode { self.max_gap_mm / mm_per_unit(self.scale) } else { 0.0 },
            min_sep_units: if self.density_mode { self.min_sep_mm / mm_per_unit(self.scale) } else { 0.0 },
            priority: if self.density_mode { parse_angles(&self.priority_angles) } else { Vec::new() },
            density_simplify_units: if self.density_mode {
                self.simplify_tolerance_mm / mm_per_unit(self.scale)
            } else {
                0.0
            },
        }
    }
}

// ── Ray computation ───────────────────────────────────────────────────────────

/// Choose the angle set: n/D for n in `nums`. Returns (D, nums, indices of drawn rays).
fn choose_angles(p: &RayParams, cfg: &RayConfig) -> (u64, Vec<u64>, Vec<usize>) {
    let den = p.denominator as u64;
    if !p.adaptive_refinement {
        let d = den * p.level_set_refinement as u64;
        let nums: Vec<u64> = (0..d).collect();
        let base = (0..d as usize).step_by(p.level_set_refinement).collect();
        return (d, nums, base);
    }
    // Adaptive: bisect angle gaps whose ray ends are further apart than the threshold.
    // Passes trace to a fixed depth in f64; only the final set is traced to tolerance.
    let pass_cfg = RayConfig { min_log2_potential: -40.0, ..cfg.clone() };
    let mut d = den;
    let mut nums: Vec<u64> = (0..den).collect();
    loop {
        let rs = exray::trace_rays::<f64>(p.c, d, &nums, &Keep::default(), &pass_cfg);
        let mut next = Vec::with_capacity(nums.len() * 2);
        let mut added = 0;
        for i in 0..nums.len() {
            let j = (i + 1) % nums.len();
            next.push(2 * nums[i]);
            let (a, b) = (rs.rays[i].end, rs.rays[j].end);
            if (a.0 - b.0).hypot(a.1 - b.1) > p.adaptive_threshold {
                // midpoint of n_i/d and n_j/d (wrapping at 1) is (2n_i + 1)/(2d) only for
                // neighbours one apart at resolution 2d, which holds after doubling.
                let gap = if j == 0 { nums[0] + d - nums[i] } else { nums[j] - nums[i] };
                if gap >= 1 {
                    next.push((2 * nums[i] + gap) % (2 * d));
                    added += 1;
                }
            }
        }
        if added == 0 || next.len() > MAX_RAYS || 2 * d >= (1 << 52) {
            break;
        }
        next.sort_unstable();
        next.dedup();
        nums = next;
        d *= 2;
        println!("adaptive refinement: {} rays at denominator {}", nums.len(), d);
    }
    let step = d / den;
    let base = nums.iter().enumerate().filter(|(_, n)| *n % step == 0).map(|(i, _)| i).collect();
    (d, nums, base)
}

fn compute(p: &RayParams) -> (RaySet, Vec<usize>, Vec<(String, String)>) {
    let t = Instant::now();
    let cfg = RayConfig {
        samples_per_doubling: p.samples_per_doubling,
        min_log2_potential: -40.0,
        floor_log2_potential: FLOOR_LOG2_POTENTIAL,
        ..Default::default()
    };
    let (d, nums, base) = choose_angles(p, &cfg);
    let keep = Keep { full: base.clone(), level_stride: p.level_set_spacing, min_step: 0.0, store_zeta: false, probes: Vec::new() };
    let lr = if p.double_double {
        exray::trace_to_landing::<DD>(p.c, d, &nums, &keep, &cfg, p.end_tolerance_units)
    } else {
        exray::trace_to_landing::<f64>(p.c, d, &nums, &keep, &cfg, p.end_tolerance_units)
    };
    let rs = lr.set;
    let st = &rs.stats;
    let max_gap = lr.gap.iter().cloned().fold(0.0, f64::max);
    let n_fail = lr.landing.iter().filter(|l| l.is_none()).count();
    let certificate = if st.uncertified == 0 && st.below_critical == 0 {
        format!("all {} steps certified (max q = {:.3})", st.steps, st.max_q)
    } else {
        format!(
            "NOT certified: {} steps q ≥ 1, {} below critical level (c ∉ M)",
            st.uncertified, st.below_critical
        )
    };
    let info = vec![
        ("rays (closure)".into(), format!("{} ({})", nums.len(), rs.closure_size)),
        (
            "depth log2 V".into(),
            format!(
                "{:.1} all rays, deepest {:.1} ({} rounds)",
                rs.log2_potential(rs.levels - 1),
                rs.rays.iter().map(|r| r.end_log2_potential).fold(f64::INFINITY, f64::min),
                lr.rounds
            ),
        ),
        ("certificate".into(), certificate),
        (
            "max end gap".into(),
            format!(
                "{:.2e} units{}{}",
                max_gap,
                if lr.within_tolerance { "" } else { "  ABOVE TOLERANCE (hit depth floor)" },
                if n_fail > 0 { format!("; {n_fail} landing points not found (Koebe bound used)") } else { String::new() }
            ),
        ),
        (
            "special rays".into(),
            format!(
                "{} cut at a precritical point (c ∉ M), {} parabolic tails lifted, {} closed by a measured straight segment",
                st.crashed,
                rs.rays.iter().filter(|r| r.decimated && r.end_log2_potential < -4000.0).count(),
                rs.rays.iter().filter(|r| r.tail_closed.is_some()).count()
            ),
        ),
        ("precision".into(), rs.precision.to_string()),
        ("time".into(), format!("{:.2}s", t.elapsed().as_secs_f64())),
    ];
    for (k, v) in &info {
        println!("{k}: {v}");
    }
    (rs, base, info)
}

// ── Density mode ──────────────────────────────────────────────────────────────

/// 2-adic valuation, capped.
fn v2(n: u64, cap: u32) -> u32 {
    if n == 0 { cap } else { n.trailing_zeros().min(cap) }
}

/// Spatial hash of accepted ray points for the min-separation test.
struct Occupancy {
    cell: f64,
    grid: HashMap<(i64, i64), Vec<(f64, f64, u32)>>,
}

impl Occupancy {
    fn key(&self, p: (f64, f64)) -> (i64, i64) {
        ((p.0 / self.cell).floor() as i64, (p.1 / self.cell).floor() as i64)
    }
    /// Is there a point of another ray within `self.cell` of p? Rays for which
    /// `ignore(other_id)` holds (those landing at the same point) do not count.
    fn conflict(&self, p: (f64, f64), id: u32, ignore: &dyn Fn(u32) -> bool) -> bool {
        let (kx, ky) = self.key(p);
        let r2 = self.cell * self.cell;
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(v) = self.grid.get(&(kx + dx, ky + dy)) {
                    if v.iter().any(|&(x, y, o)| {
                        o != id && (x - p.0).powi(2) + (y - p.1).powi(2) < r2 && !ignore(o)
                    }) {
                        return true;
                    }
                }
            }
        }
        false
    }
    fn insert(&mut self, p: (f64, f64), id: u32) {
        let k = self.key(p);
        self.grid.entry(k).or_default().push((p.0, p.1, id));
    }
}

/// Walk a ray from its J end outward, resampled at `h`, until it comes within
/// `occ.cell` of another ray (other than those `ignore` exempts). Returns the kept
/// part, from J outward.
fn walk_from_j(z: &[(f64, f64)], occ: &Occupancy, id: u32, h: f64, ignore: &dyn Fn(u32) -> bool) -> Vec<(f64, f64)> {
    let mut kept: Vec<(f64, f64)> = Vec::new();
    let mut iter = z.iter().rev().copied().filter(|p| p.0.hypot(p.1) < CLIP);
    let Some(mut prev) = iter.next() else { return kept };
    if occ.conflict(prev, id, ignore) {
        return kept;
    }
    kept.push(prev);
    for p in iter {
        let d = (p.0 - prev.0).hypot(p.1 - prev.1);
        let n = (d / h).ceil().max(1.0) as usize;
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let q = (prev.0 + t * (p.0 - prev.0), prev.1 + t * (p.1 - prev.1));
            if occ.conflict(q, id, ignore) {
                kept.push(q);
                return kept;
            }
        }
        kept.push(p);
        prev = p;
    }
    kept
}

/// Register a kept ray's points, resampled at `h`, so later rays see it.
fn occupy(occ: &mut Occupancy, kept: &[(f64, f64)], id: u32, h: f64) {
    let mut prev = kept[0];
    occ.insert(prev, id);
    for &q in &kept[1..] {
        let dist = (q.0 - prev.0).hypot(q.1 - prev.1);
        let n = (dist / h).ceil().max(1.0) as usize;
        for m in 1..=n {
            let t = m as f64 / n as f64;
            occ.insert((prev.0 + t * (q.0 - prev.0), prev.1 + t * (q.1 - prev.1)), id);
        }
        prev = q;
    }
}

fn polyline_length(p: &[(f64, f64)]) -> f64 {
    p.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

/// Density mode: choose rays so neighbouring ends on J are ≤ max_gap apart, then accept
/// them in priority order (base rays first, then by refinement depth, bit-reversed within
/// a depth for even coverage). Each ray is drawn from J outward until it comes within
/// min_sep of an accepted ray. Rays are traced in chunks so memory stays bounded.
/// Returns drawable polylines (z-units, simplified) and inspector info.
/// One traced ray of density mode, cached by its exact angle.
struct DensityRay {
    /// polyline from far out to J, decimated to `min_step`
    z: Vec<(f64, f64)>,
    end: (f64, f64),
    /// |end − landing point| (0 for rays cut at a precritical point)
    gap: f64,
    crashed: bool,
    /// accuracy it was traced with
    samples_per_doubling: usize,
    double_double: bool,
    /// certificate of the chunk it was traced in (conservative)
    max_q: f64,
    uncertified: bool,
}

/// Density-mode cache. Rays are keyed by their reduced angle n/d, so a ray is reused
/// across denominators and `max_gap` settings. It is retraced only if it was computed
/// less accurately than now requested: lower S, f64 where double-double is asked, or
/// an end gap above the current tolerance. The candidate set, the selection and the
/// level sets are derived from it and have their own (cheap) keys.
#[derive(Default)]
struct DensityCache {
    c: Option<(f64, f64)>,
    rays: HashMap<(u64, u64), DensityRay>,
    /// candidate angles for (denominator, max_gap). S and precision only move ray ends
    /// by ~1e-13, far below any max_gap, so they are not part of the key.
    angles_key: Option<(usize, u64)>,
    d: u64,
    nums: Vec<u64>,
    /// level sets for (spacing, double_double) of the current candidates
    levels_key: Option<(usize, bool)>,
    levels: Vec<Vec<Option<(f64, f64)>>>,
    /// rays traced in the last update (0 = all reused)
    traced_last: usize,
    trace_time: f64,
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn reduced(n: u64, d: u64) -> (u64, u64) {
    let g = gcd(n, d).max(1);
    (n / g, d / g)
}

impl DensityCache {
    fn ray(&self, i: usize) -> Option<&DensityRay> {
        self.rays.get(&reduced(self.nums[i], self.d))
    }

    /// Bring the cache up to date for `p`. Returns true if the candidate set or any
    /// candidate ray changed.
    fn update(&mut self, p: &RayParams, want_levels: bool) -> bool {
        let t = Instant::now();
        let mut changed = false;
        self.traced_last = 0;
        if self.c != Some(p.c) {
            *self = DensityCache { c: Some(p.c), ..Default::default() };
            changed = true;
        }
        let cfg = RayConfig {
            samples_per_doubling: p.samples_per_doubling,
            min_log2_potential: -40.0,
            floor_log2_potential: FLOOR_LOG2_POTENTIAL,
            ..Default::default()
        };
        // ── candidate angles ──
        let akey = (p.denominator, p.max_gap_units.to_bits());
        if self.angles_key != Some(akey) {
            let sel = RayParams {
                adaptive_refinement: true,
                adaptive_threshold: p.max_gap_units,
                level_set_refinement: 1,
                ..p.clone()
            };
            let (d, nums, _) = choose_angles(&sel, &cfg);
            self.d = d;
            self.nums = nums;
            self.angles_key = Some(akey);
            self.levels_key = None;
            changed = true;
        }
        // ── rays not cached at the requested accuracy ──
        let tol = p.end_tolerance_units;
        let need: Vec<usize> = (0..self.nums.len())
            .filter(|&i| match self.ray(i) {
                None => true,
                Some(r) => {
                    r.samples_per_doubling < p.samples_per_doubling
                        || (p.double_double && !r.double_double)
                        || (!r.crashed && r.gap > tol)
                }
            })
            .collect();
        const CHUNK: usize = 4096;
        for chunk in need.chunks(CHUNK) {
            let chunk_nums: Vec<u64> = chunk.iter().map(|&i| self.nums[i]).collect();
            let keep = Keep { full: (0..chunk.len()).collect(), min_step: tol / 20.0, ..Default::default() };
            let lr = if p.double_double {
                exray::trace_to_landing::<DD>(p.c, self.d, &chunk_nums, &keep, &cfg, tol)
            } else {
                exray::trace_to_landing::<f64>(p.c, self.d, &chunk_nums, &keep, &cfg, tol)
            };
            let st = &lr.set.stats;
            let (max_q, uncertified) = (st.max_q, st.uncertified > 0);
            for (k, r) in lr.set.rays.into_iter().enumerate() {
                self.rays.insert(
                    reduced(chunk_nums[k], self.d),
                    DensityRay {
                        z: r.z,
                        end: r.end,
                        gap: lr.gap[k],
                        crashed: r.crash_level.is_some(),
                        samples_per_doubling: p.samples_per_doubling,
                        double_double: p.double_double,
                        max_q,
                        uncertified,
                    },
                );
            }
        }
        if !need.is_empty() {
            self.traced_last = need.len();
            changed = true;
        }
        // keep memory bounded: drop rays far outside the current candidate set
        if self.rays.len() > 3 * self.nums.len() + 4096 {
            let cur: std::collections::HashSet<(u64, u64)> =
                self.nums.iter().map(|&n| reduced(n, self.d)).collect();
            self.rays.retain(|k, _| cur.contains(k));
        }
        // ── level sets: points at every `spacing`-th level of all candidates. Only
        // the uniform first-stage trace is needed (no landing), so this is cheap. ──
        let lkey = (p.level_set_spacing, p.double_double);
        if want_levels && (changed || self.levels_key != Some(lkey)) {
            let keep = Keep { level_stride: p.level_set_spacing, ..Default::default() };
            let rs = if p.double_double {
                exray::trace_rays::<DD>(p.c, self.d, &self.nums, &keep, &cfg)
            } else {
                exray::trace_rays::<f64>(p.c, self.d, &self.nums, &keep, &cfg)
            };
            self.levels = rs
                .level_points
                .iter()
                .map(|(lvl, pts)| {
                    pts.iter()
                        .zip(&rs.rays)
                        .map(|(&q, r)| r.crash_level.is_none_or(|c| *lvl < c).then_some(q))
                        .collect()
                })
                .collect();
            self.levels_key = Some(lkey);
        }
        self.trace_time = t.elapsed().as_secs_f64();
        changed
    }

    fn ends(&self) -> Vec<(f64, f64)> {
        (0..self.nums.len()).map(|i| self.ray(i).map(|r| r.end).unwrap_or((f64::NAN, f64::NAN))).collect()
    }

    fn info(&self) -> Vec<(String, String)> {
        let rays: Vec<&DensityRay> = (0..self.nums.len()).filter_map(|i| self.ray(i)).collect();
        let max_q = rays.iter().map(|r| r.max_q).fold(0.0, f64::max);
        let unc = rays.iter().filter(|r| r.uncertified).count();
        let crashed = rays.iter().filter(|r| r.crashed).count();
        let max_gap = rays.iter().map(|r| r.gap).fold(0.0, f64::max);
        vec![
            ("candidates".into(), format!(
                "{} rays (denominator {}), {} traced now, {} cached",
                self.nums.len(), self.d, self.traced_last, self.rays.len()
            )),
            ("certificate".into(), if unc == 0 {
                format!("all steps certified (max q = {max_q:.3}); {crashed} rays cut at precritical points")
            } else {
                format!("{unc} rays from chunks with uncertified steps; {crashed} rays cut at precritical points")
            }),
            ("max end gap".into(), format!("{max_gap:.2e} units")),
            ("trace time".into(), format!("{:.2}s", self.trace_time)),
        ]
    }
}

/// Parse "1/7, 2/7 4/7" (or "0") into reduced fractions in [0, 1); invalid entries are skipped.
fn parse_angles(s: &str) -> Vec<(u64, u64)> {
    let mut v: Vec<(u64, u64)> = s
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter_map(|t| {
            let (a, b) = t.trim().split_once('/').unwrap_or((t.trim(), "1"));
            let (a, b): (u64, u64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
            (b > 0).then(|| reduced(a % b, b))
        })
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Smallest k with 2^k·n/d ≡ a/b (mod 1) for some listed a/b, if any (exact).
fn pullback_depth(n: u64, d: u64, prio: &[(u64, u64)]) -> Option<u32> {
    if prio.is_empty() {
        return None;
    }
    let mut x = (n % d) as u128;
    let d128 = d as u128;
    // the orbit of n/d is preperiodic: preperiod ≤ log₂d, period < d; 128 steps cover
    // every candidate preimage depth that matters for drawing priority
    for k in 0..128u32 {
        if prio.iter().any(|&(a, b)| x * b as u128 == a as u128 * d128) {
            return Some(k);
        }
        x = 2 * x % d128;
    }
    None
}

/// Density mode selection: walk the candidates in priority order and keep each ray from
/// J outward until it comes within `min_sep` of an already accepted ray.
/// Returns the polylines and info lines.
fn select_density(dc: &DensityCache, p: &RayParams) -> (Vec<Vec<(f64, f64)>>, Vec<(String, String)>) {
    let t = Instant::now();
    let min_sep = p.min_sep_units;
    let mut occ = Occupancy { cell: if min_sep > 0.0 { min_sep } else { 1.0 }, grid: HashMap::new() };
    let h = if min_sep > 0.0 { 0.5 * min_sep } else { f64::INFINITY };
    let mut polylines: Vec<Vec<(f64, f64)>> = Vec::new();
    let (mut n_full, mut n_cut, mut n_dropped) = (0usize, 0usize, 0usize);
    // Priority: (1) pullback depth k into `priority_angles` (others last), (2) adaptive
    // refinement depth (base fan first), (3) bit-reversed within a depth, which spreads
    // consecutive rays evenly around the circle.
    let j_max = (dc.d / p.denominator as u64).trailing_zeros();
    let prio: Vec<Option<u32>> = dc.nums.par_iter().map(|&n| pullback_depth(n, dc.d, &p.priority)).collect();
    let mut order: Vec<usize> = (0..dc.nums.len()).collect();
    order.sort_by_key(|&i| {
        let n = dc.nums[i];
        let depth = j_max - v2(n, j_max);
        (prio[i].unwrap_or(u32::MAX), depth, (n >> (j_max - depth)).reverse_bits())
    });
    let (mut p_full, mut p_cut, mut p_drop) = (0usize, 0usize, 0usize);
    // Rays landing at the same point (α and its preimages carry 3 rays each in the
    // rabbit) all start there, so they would block each other at once. They never
    // cross, so they do not block each other: co-landing = ends within 2× the end
    // tolerance (each end is within the tolerance of its landing point).
    let ends: Vec<(f64, f64)> = dc.ends();
    let land_eps = 2.0 * p.end_tolerance_units;
    for &i in &order {
        let Some(ray) = dc.ray(i) else { continue };
        let z = &ray.z;
        let id = i as u32;
        let my_end = ends[i];
        let co_landing = |o: u32| {
            let e = ends[o as usize];
            (e.0 - my_end.0).hypot(e.1 - my_end.1) < land_eps
        };
        let kept = if min_sep > 0.0 {
            walk_from_j(z, &occ, id, h, &co_landing)
        } else {
            z.iter().rev().copied().filter(|q| q.0.hypot(q.1) < CLIP).collect()
        };
        let full_len = z.iter().filter(|q| q.0.hypot(q.1) < CLIP).count();
        if kept.len() < 2 || (min_sep > 0.0 && polyline_length(&kept) < 2.0 * min_sep) {
            n_dropped += 1;
            if prio[i].is_some() {
                p_drop += 1;
            }
            continue;
        }
        if min_sep > 0.0 {
            occupy(&mut occ, &kept, id, h);
        }
        let full = kept.len() >= full_len;
        if full { n_full += 1 } else { n_cut += 1 }
        if prio[i].is_some() {
            if full { p_full += 1 } else { p_cut += 1 }
        }
        polylines.push(exray::simplify_dp(&kept, p.density_simplify_units));
    }
    let mut info = dc.info();
    if !p.priority.is_empty() {
        let n_p = prio.iter().filter(|k| k.is_some()).count();
        let max_k = prio.iter().flatten().max();
        let list = p.priority.iter().map(|(a, b)| format!("{a}/{b}")).collect::<Vec<_>>().join(", ");
        info.push(("priority".into(), if n_p == 0 {
            format!("no candidate is a preimage of {list}: use a denominator divisible by their odd parts")
        } else {
            format!(
                "{n_p} candidates in the backward orbit of {list} (k ≤ {}): {p_full} in full, {p_cut} cut, {p_drop} dropped",
                max_k.unwrap()
            )
        }));
    }
    info.insert(1, ("density mode".into(), format!(
        "{} drawn in full, {} cut at min separation, {} dropped",
        n_full, n_cut, n_dropped
    )));
    info.push(("selection time".into(), format!("{:.2}s", t.elapsed().as_secs_f64())));
    (polylines, info)
}

/// Closed curves through points given in angle order: clipped or missing points split
/// the curve; a curve without gaps is closed.
fn level_curves(levels: &[Vec<Option<(f64, f64)>>]) -> Vec<Vec<(f64, f64)>> {
    let mut out = Vec::new();
    for pts in levels {
        let ok = |q: &Option<(f64, f64)>| q.filter(|q| q.0.hypot(q.1) < CLIP);
        let n = pts.len();
        let Some(start) = (0..n).find(|&i| ok(&pts[i]).is_none()) else {
            // no gaps: closed curve
            let mut v: Vec<(f64, f64)> = pts.iter().map(|q| q.unwrap()).collect();
            if v.len() > 2 {
                v.push(v[0]);
                out.push(v);
            }
            continue;
        };
        // walk once around, starting after a gap
        let mut cur: Vec<(f64, f64)> = Vec::new();
        for k in 1..=n {
            match ok(&pts[(start + k) % n]) {
                Some(q) => cur.push(q),
                None => {
                    if cur.len() >= 2 {
                        out.push(std::mem::take(&mut cur));
                    }
                    cur.clear();
                }
            }
        }
        if cur.len() >= 2 {
            out.push(cur);
        }
    }
    out
}

// ── App implementation ────────────────────────────────────────────────────────

impl App for ExternalRaySketch {
    fn update(&mut self, sketch: &mut Sketch, ctx: &mut Context) -> anyhow::Result<()> {
        if self.save_preset {
            self.save_preset = false;
            if !self.save_preset_name.is_empty() {
                if let Err(e) = self.write_preset(&self.save_preset_name) {
                    eprintln!("Failed to save preset: {}", e);
                } else {
                    println!("Saved preset: {}", self.save_preset_name);
                }
            }
        }

        if self.load_preset {
            self.load_preset = false;
            if !self.load_preset_name.is_empty() {
                let name = self.load_preset_name.clone();
                if let Err(e) = self.read_preset(&name) {
                    eprintln!("Failed to load preset: {}", e);
                } else {
                    println!("Loaded preset: {}", name);
                }
            }
        }

        if self.refresh_presets {
            self.refresh_presets = false;
            let presets = load_preset_list("rays");
            ctx.inspect("Available presets", format!("{:?}", presets));
        }

        let params = self.current_params();

        // ── Interior rays (independent of the external rays) ──────────────────
        self.cached_interior.update(&self.interior_request());

        // ── External rays ─────────────────────────────────────────────────────
        let needs_recompute = !self.cache_valid || params != self.cached_params;
        if params.density_mode {
            let changed = self.cached_density.update(&params, self.draw_level_sets);
            // the selection depends only on the candidate rays, min_sep and the
            // simplify tolerance
            let sel_key = (params.min_sep_units.to_bits(), params.density_simplify_units.to_bits(), params.priority.clone());
            if changed || !self.cache_valid || !self.cached_params.density_mode || self.cached_select_key.as_ref() != Some(&sel_key) {
                self.cached_select_key = Some(sel_key);
                let (polys, info) = select_density(&self.cached_density, &params);
                self.cached_polylines = polys
                    .into_iter()
                    .map(|p| p.into_iter().map(|(x, y)| (x * 100.0, y * 100.0)).collect())
                    .collect();
                self.cached_info = info;
                self.cached_set = None;
                self.cached_base.clear();
                self.cached_params = params.clone();
                self.cache_valid = true;
            }
            for (k, v) in &self.cached_info {
                ctx.inspect(k, v);
            }
            ctx.inspect("drawn points", self.cached_polylines.iter().map(|p| p.len()).sum::<usize>());
            for (k, v) in &self.cached_interior.info {
                ctx.inspect(k, v);
            }
            origin_at_page_centre(sketch);
            sketch.scale(self.scale / 100.0);
            sketch.color(Color::DARK_GREEN).stroke_width(0.3 * Unit::Mm);
            for poly in self.cached_polylines.iter().chain(&self.cached_interior.polylines) {
                if poly.len() >= 2 {
                    sketch.polyline(poly.clone(), false);
                }
            }
            if self.draw_level_sets {
                // level sets through *all* candidates, in angle order: densest where the
                // rays spread
                let dc = &self.cached_density;
                draw_level_sets(sketch, &level_sets_of(&dc.levels, &dc.ends(), self.only_closest_level_set, params.density_simplify_units));
            }
            crop_to_margins(sketch, self.margin_x_cm, self.margin_y_cm);
            return Ok(());
        }
        if needs_recompute || self.cached_set.is_none() {
            let (rs, base, info) = compute(&params);
            self.cached_set = Some(rs);
            self.cached_base = base;
            self.cached_info = info;
            self.cached_params = params.clone();
            self.cached_simplify = (f64::NAN, f64::NAN);
            self.cache_valid = true;
        }
        let rs = self.cached_set.as_ref().unwrap();
        for (k, v) in &self.cached_info {
            ctx.inspect(k, v);
        }

        // Polylines (re-simplified when the tolerance or scale changes)
        let simplify_key = (self.simplify_tolerance_mm, self.scale);
        if needs_recompute || simplify_key != self.cached_simplify {
            let tol_units = self.simplify_tolerance_mm / mm_per_unit(self.scale);
            self.cached_polylines = self
                .cached_base
                .par_iter()
                .map(|&i| {
                    let pts: Vec<(f64, f64)> = rs.rays[i]
                        .z
                        .iter()
                        .filter(|p| p.0.hypot(p.1) < CLIP)
                        .copied()
                        .collect();
                    exray::simplify_dp(&pts, tol_units)
                        .into_iter()
                        .map(|(x, y)| (x * 100.0, y * 100.0))
                        .collect()
                })
                .collect();
            self.cached_simplify = simplify_key;
        }
        let n_pts: usize = self.cached_polylines.iter().map(|p| p.len()).sum();
        ctx.inspect("drawn points", n_pts);

        for (k, v) in &self.cached_interior.info {
            ctx.inspect(k, v);
        }

        // ── Drawing ───────────────────────────────────────────────────────────
        origin_at_page_centre(sketch);
        sketch.scale(self.scale / 100.0);

        sketch.color(Color::DARK_GREEN).stroke_width(0.3 * Unit::Mm);
        for polyline_points in self.cached_polylines.iter().chain(&self.cached_interior.polylines) {
            if polyline_points.len() >= 2 {
                sketch.polyline(polyline_points.clone(), false);
            }
        }

        if self.draw_level_sets {
            let levels: Vec<Vec<Option<(f64, f64)>>> =
                rs.level_points.iter().map(|(_, pts)| pts.iter().map(|&q| Some(q)).collect()).collect();
            let ends: Vec<(f64, f64)> = rs.rays.iter().map(|r| r.end).collect();
            draw_level_sets(sketch, &level_sets_of(&levels, &ends, self.only_closest_level_set, self.simplify_tolerance_mm / mm_per_unit(self.scale)));
        }

        crop_to_margins(sketch, self.margin_x_cm, self.margin_y_cm);
        Ok(())
    }
}

// ── Interior rays ─────────────────────────────────────────────────────────────

/// Angles are kept as numerators over N·2^ANGLE_BITS, so refinement only halves gaps.
const ANGLE_BITS: u32 = 40;

/// Cap on interior rays (all components) in density mode.
const MAX_INTERIOR_RAYS: usize = 65536;

/// Most components drawn.
const MAX_COMPONENTS: usize = 4096;

/// What to draw inside K; parts of it key the cache stages.
#[derive(Clone, PartialEq, Default)]
struct InteriorRequest {
    c: (f64, f64),
    /// N: rays at angles k/N in every component (0 = none)
    den: usize,
    /// k/N are symbolic angles (else interior angles, evenly spaced at the centre)
    symbolic: bool,
    /// preimage depth of the components
    depth: usize,
    /// smallest component (z-units)
    min_size: f64,
    /// density mode: bisect angles until neighbouring ends are this close (0 = off)
    max_gap: f64,
    /// density mode: cull at this separation (0 = off)
    min_sep: f64,
    /// density mode: angles (reduced a/b) drawn first, with their backward orbits when
    /// symbolic
    priority: Vec<(u64, u64)>,
    tol: f64,
    simplify: f64,
}

/// An interior ray in one component (z-units, centre → J).
struct TracedRay {
    z: Vec<(f64, f64)>,
    uncertified: usize,
    reached: bool,
    max_error: f64,
    dist: f64,
    samples: usize,
}

impl TracedRay {
    fn of(r: &InteriorRay) -> Self {
        TracedRay {
            z: r.z.clone(),
            uncertified: r.uncertified,
            reached: r.reached,
            max_error: r.max_error,
            dist: r.dist_upper,
            samples: r.samples,
        }
    }
}

/// Interior Riemann-map rays, cached in stages like density-mode external rays:
/// (1) the map and the traced rays of the cycle components, keyed by c, the angle
/// convention and the tolerances; rays by their reduced angle, so they are reused across
/// N and max_gap; (2) the components (depth, min_size) and the rays pulled back into
/// them; (3) the selected angles (N, max_gap); (4) the culling (min_sep).
#[derive(Default)]
struct InteriorCache {
    map_key: Option<((f64, f64), bool, u64, u64)>,
    map: Option<std::sync::Arc<std::result::Result<InteriorMap, String>>>,
    /// rays of the cycle components by (target, reduced angle)
    base: HashMap<(usize, u64, u64), Option<InteriorRay>>,
    comps_key: Option<(usize, u64)>,
    comps: Vec<Component>,
    /// rays by (component index, reduced angle)
    rays: HashMap<(usize, u64, u64), Option<TracedRay>>,
    sel_key: Option<(usize, u64)>,
    /// candidate (component, numerator over N·2^ANGLE_BITS), in the default order:
    /// refinement depth, component, bit-reversed position
    candidates: Vec<(usize, u64)>,
    order_key: Option<Vec<(u64, u64)>>,
    /// the candidates in drawing order (priority angles first), with their priority k
    selected: Vec<(usize, u64)>,
    sel_prio: Vec<Option<u32>>,
    prio_info: Option<(String, String)>,
    sel_den: u64,
    sel_info: Vec<(String, String)>,
    /// rays traced or pulled back in the last update (0 = all reused)
    traced_last: usize,
    cull_key: Option<u64>,
    /// drawn polylines in drawing units (z·100)
    polylines: Vec<Vec<(f64, f64)>>,
    info: Vec<(String, String)>,
}

impl InteriorCache {
    fn update(&mut self, req: &InteriorRequest) {
        if req.den == 0 {
            if self.map_key.is_some() {
                *self = Self::default();
            }
            return;
        }
        let mk = (req.c, req.symbolic, req.tol.to_bits(), req.simplify.to_bits());
        if self.map_key != Some(mk) {
            let map = InteriorMap::new(req.c).map_err(|e| e.to_string());
            *self = InteriorCache { map_key: Some(mk), map: Some(std::sync::Arc::new(map)), ..Default::default() };
        }
        self.traced_last = 0;
        let map_arc = self.map.clone().unwrap();
        let map = match map_arc.as_ref() {
            Ok(m) => m,
            Err(e) => {
                self.polylines.clear();
                self.info = vec![("interior rays".into(), format!("none: {e}"))];
                return;
            }
        };
        let ck = (req.depth, req.min_size.to_bits());
        if self.comps_key != Some(ck) {
            self.comps = map.components(req.depth, req.min_size, MAX_COMPONENTS);
            self.rays.clear();
            self.comps_key = Some(ck);
            self.sel_key = None;
        }
        let sk = (req.den, req.max_gap.to_bits());
        if self.sel_key != Some(sk) {
            self.select(map, req);
            self.sel_key = Some(sk);
            self.order_key = None;
        }
        if self.order_key.as_ref() != Some(&req.priority) {
            self.order(req);
            self.order_key = Some(req.priority.clone());
            self.cull_key = None;
        }
        if self.cull_key != Some(req.min_sep.to_bits()) {
            let dd = self.sel_den;
            let (raw, prio): (Vec<&[(f64, f64)]>, Vec<bool>) = self
                .selected
                .iter()
                .zip(&self.sel_prio)
                .filter_map(|(&(ci, m), k)| {
                    let (n, d) = reduced(m, dd);
                    self.rays.get(&(ci, n, d))?.as_ref().map(|r| (r.z.as_slice(), k.is_some()))
                })
                .unzip();
            let (polys, line, (p_full, p_cut, p_drop)) = finish_interior(&raw, &prio, req.min_sep, req.simplify, 2.0 * req.tol);
            self.polylines = polys;
            self.info = self.sel_info.clone();
            self.info.extend(line);
            if let Some((k, v)) = &self.prio_info {
                let culled = if req.min_sep > 0.0 && v.starts_with(|c: char| c.is_ascii_digit()) {
                    format!(": {p_full} in full, {p_cut} cut, {p_drop} dropped")
                } else {
                    String::new()
                };
                self.info.push((k.clone(), format!("{v}{culled}")));
            }
            self.cull_key = Some(req.min_sep.to_bits());
        }
    }

    /// Choose the angles: k/N in every component, then (density mode) bisect gaps whose
    /// ray ends are further apart than max_gap, per component. Sorts them in the default
    /// drawing order: by refinement depth, then component, then bit-reversed position.
    fn select(&mut self, map: &InteriorMap, req: &InteriorRequest) {
        let t = Instant::now();
        let cfg = InteriorRayConfig {
            end_distance: 0.1 * req.tol,
            draw_tolerance: if req.simplify > 0.0 { req.simplify } else { 0.1 * req.tol },
            ..Default::default()
        };
        let n = req.den as u64;
        let dd = n << ANGLE_BITS;
        let mut lists: Vec<Vec<u64>> = vec![(0..n).map(|k| k << ANGLE_BITS).collect(); self.comps.len()];
        let mut traced = 0;
        let mut capped = false;
        loop {
            traced += ensure_interior(map, &cfg, req.symbolic, &self.comps, &lists, dd, &mut self.base, &mut self.rays);
            if req.max_gap <= 0.0 {
                break;
            }
            let total: usize = lists.iter().map(|l| l.len()).sum();
            let mut added = 0;
            for (ci, list) in lists.iter_mut().enumerate() {
                let end = |m: u64| {
                    let (a, b) = reduced(m, dd);
                    self.rays.get(&(ci, a, b))?.as_ref()?.z.last().copied()
                };
                let len = list.len();
                let mut next = Vec::with_capacity(2 * len);
                for i in 0..len {
                    next.push(list[i]);
                    let j = (i + 1) % len;
                    let gap = match (list[j] + dd - list[i]) % dd {
                        0 => dd,
                        g => g,
                    };
                    if gap < 2 {
                        continue;
                    }
                    let split = len == 1
                        || matches!((end(list[i]), end(list[j])), (Some(a), Some(b)) if (a.0 - b.0).hypot(a.1 - b.1) > req.max_gap);
                    if split {
                        if total + added >= MAX_INTERIOR_RAYS {
                            capped = true;
                            continue;
                        }
                        next.push((list[i] + gap / 2) % dd);
                        added += 1;
                    }
                }
                next.sort_unstable();
                *list = next;
            }
            if added == 0 {
                break;
            }
        }
        // drawing order
        let level = |m: u64| ANGLE_BITS - m.trailing_zeros().min(ANGLE_BITS);
        let mut sel: Vec<(usize, u64)> =
            lists.iter().enumerate().flat_map(|(ci, l)| l.iter().map(move |&m| (ci, m))).collect();
        sel.sort_by_key(|&(ci, m)| {
            let l = level(m);
            (l, ci, (m >> (ANGLE_BITS - l)).reverse_bits())
        });
        // keep memory bounded: drop rays of earlier selections
        if self.rays.len() > 3 * sel.len() + 4096 {
            let cur: std::collections::HashSet<(usize, u64, u64)> = sel
                .iter()
                .map(|&(ci, m)| {
                    let (a, b) = reduced(m, dd);
                    (ci, a, b)
                })
                .collect();
            self.rays.retain(|k, _| cur.contains(k));
            let targets: std::collections::HashSet<(usize, u64, u64)> =
                cur.iter().map(|&(ci, a, b)| (self.comps[ci].target, a, b)).collect();
            self.base.retain(|k, _| targets.contains(k));
        }
        // statistics of the selection
        let (mut unc, mut not_reached, mut failed, mut samples, mut count) = (0usize, 0usize, 0usize, 0usize, 0usize);
        let (mut max_err, mut max_dist): (f64, f64) = (0.0, 0.0);
        let mut max_level = 0;
        for &(ci, m) in &sel {
            let (a, b) = reduced(m, dd);
            max_level = max_level.max(level(m));
            match self.rays.get(&(ci, a, b)).and_then(|r| r.as_ref()) {
                Some(r) => {
                    count += 1;
                    unc += r.uncertified;
                    not_reached += !r.reached as usize;
                    samples += r.samples;
                    max_err = max_err.max(r.max_error);
                    max_dist = max_dist.max(r.dist);
                }
                None => failed += 1,
            }
        }
        let max_depth = self.comps.iter().map(|c| c.depth).max().unwrap_or(0);
        let angles = if max_level == 0 { format!("k/{n}") } else { format!("k/({n}·2^{max_level})") };
        self.sel_info = vec![
            (
                "interior map".into(),
                format!(
                    "period {}, |λ| = {:.4}, φ₀′(z*₀) = {:.4}{:+.4}i",
                    map.period,
                    map.lambda.norm(),
                    map.phi_prime.re,
                    map.phi_prime.im
                ),
            ),
            (
                "interior rays".into(),
                format!(
                    "{count} rays at {} angles {angles} in {} components (depth ≤ {max_depth}{}), {traced} traced now, \
                     {samples} samples; {}; max error {max_err:.1e}, max dist to J {max_dist:.1e}{}{}{}, {:.2}s",
                    if req.symbolic { "symbolic" } else { "interior" },
                    self.comps.len(),
                    if self.comps.len() >= MAX_COMPONENTS { format!(", capped at {MAX_COMPONENTS} components") } else { String::new() },
                    if unc == 0 { "all signs certified".to_string() } else { format!("{unc} UNCERTIFIED signs") },
                    if not_reached > 0 { format!(", {not_reached} did not reach J") } else { String::new() },
                    if failed > 0 { format!(", {failed} failed") } else { String::new() },
                    if capped { format!(", capped at {MAX_INTERIOR_RAYS} rays") } else { String::new() },
                    t.elapsed().as_secs_f64()
                ),
            ),
        ];
        for (k, v) in &self.sel_info {
            println!("{k}: {v}");
        }
        self.candidates = sel;
        self.sel_den = dd;
        self.traced_last = traced;
    }

    /// Put the priority angles (and, for symbolic angles, their backward orbits) first,
    /// by preimage depth k; the default order otherwise.
    fn order(&mut self, req: &InteriorRequest) {
        let dd = self.sel_den;
        let prio: Vec<Option<u32>> = self
            .candidates
            .par_iter()
            .map(|&(_, m)| {
                if req.symbolic {
                    pullback_depth(m, dd, &req.priority)
                } else {
                    let (a, b) = reduced(m, dd);
                    req.priority.contains(&(a, b)).then_some(0)
                }
            })
            .collect();
        let mut idx: Vec<usize> = (0..self.candidates.len()).collect();
        idx.sort_by_key(|&i| prio[i].unwrap_or(u32::MAX)); // stable
        self.selected = idx.iter().map(|&i| self.candidates[i]).collect();
        self.sel_prio = idx.iter().map(|&i| prio[i]).collect();
        self.prio_info = (!req.priority.is_empty()).then(|| {
            let list = req.priority.iter().map(|(a, b)| format!("{a}/{b}")).collect::<Vec<_>>().join(", ");
            let n_p = prio.iter().filter(|k| k.is_some()).count();
            let v = if n_p == 0 {
                format!("no candidate at {list}: use an interior_denominator divisible by their odd parts")
            } else if req.symbolic {
                format!("{n_p} rays in the backward orbit of {list} (k ≤ {})", prio.iter().flatten().max().unwrap())
            } else {
                format!("{n_p} rays at {list}")
            };
            ("interior priority".into(), v)
        });
    }
}

/// Trace the rays of the cycle components and pull them back into the components for
/// every angle in `lists` (numerators over `dd`) not cached yet. Returns how many
/// component rays were new.
#[allow(clippy::too_many_arguments)]
fn ensure_interior(
    map: &InteriorMap,
    cfg: &InteriorRayConfig,
    symbolic: bool,
    comps: &[Component],
    lists: &[Vec<u64>],
    dd: u64,
    base: &mut HashMap<(usize, u64, u64), Option<InteriorRay>>,
    rays: &mut HashMap<(usize, u64, u64), Option<TracedRay>>,
) -> usize {
    let mut need: Vec<(usize, u64, u64)> = lists
        .iter()
        .enumerate()
        .flat_map(|(ci, l)| {
            l.iter().map(move |&m| {
                let (a, b) = reduced(m, dd);
                (ci, a, b)
            })
        })
        .filter(|k| !rays.contains_key(k))
        .collect();
    need.sort_unstable();
    need.dedup();
    let mut need_base: Vec<(usize, u64, u64)> = need
        .iter()
        .map(|&(ci, a, b)| (comps[ci].target, a, b))
        .filter(|k| !base.contains_key(k))
        .collect();
    need_base.sort_unstable();
    need_base.dedup();
    let traced: Vec<Option<InteriorRay>> = need_base
        .par_iter()
        .map(|&(j, a, b)| {
            let (sn, sd) = if symbolic { (a, b) } else { map.symbolic_angle_of(a as f64 / b as f64, 48) };
            map.ray_symbolic(j, sn, sd, cfg).ok()
        })
        .collect();
    base.extend(need_base.into_iter().zip(traced));
    let base = &*base;
    let pulled: Vec<Option<TracedRay>> = need
        .par_iter()
        .map(|&(ci, a, b)| {
            let cmp = &comps[ci];
            let ray = base.get(&(cmp.target, a, b))?.as_ref()?;
            if cmp.depth == 0 {
                Some(TracedRay::of(ray))
            } else {
                map.pull_back(ray, &cmp.centres, true).ok().map(|r| TracedRay::of(&r))
            }
        })
        .collect();
    let n = need.len();
    rays.extend(need.into_iter().zip(pulled));
    n
}

/// Cull interior rays (z-units, centre → J) like density-mode external rays: in order,
/// each is walked from J inward until it comes within `min_sep` of an accepted interior
/// ray. Rays ending within `land_eps` of each other (in the components beside a contact
/// point, or at a component's root) do not block each other. Then simplify and scale to
/// drawing units.
/// `prio[i]`: ray i is a priority ray; the last result counts how those fared.
fn finish_interior(
    raw: &[&[(f64, f64)]],
    prio: &[bool],
    min_sep: f64,
    simplify: f64,
    land_eps: f64,
) -> (Vec<Vec<(f64, f64)>>, Option<(String, String)>, (usize, usize, usize)) {
    let to_drawing = |pts: &[(f64, f64)]| -> Vec<(f64, f64)> {
        exray::simplify_dp(pts, simplify).into_iter().map(|(x, y)| (x * 100.0, y * 100.0)).collect()
    };
    if min_sep <= 0.0 {
        return (raw.par_iter().map(|p| to_drawing(p)).collect(), None, (0, 0, 0));
    }
    let h = 0.5 * min_sep;
    let mut occ = Occupancy { cell: min_sep, grid: HashMap::new() };
    let ends: Vec<(f64, f64)> = raw.iter().map(|p| *p.last().unwrap()).collect();
    let mut kept_all = Vec::new();
    let (mut n_full, mut n_cut, mut n_dropped) = (0usize, 0usize, 0usize);
    let mut pc = (0usize, 0usize, 0usize);
    for (i, z) in raw.iter().enumerate() {
        let id = i as u32;
        let is_p = prio.get(i).copied().unwrap_or(false);
        let my_end = ends[i];
        let co_landing = |o: u32| {
            let e = ends[o as usize];
            (e.0 - my_end.0).hypot(e.1 - my_end.1) < land_eps
        };
        let kept = walk_from_j(z, &occ, id, h, &co_landing);
        if kept.len() < 2 || polyline_length(&kept) < 2.0 * min_sep {
            n_dropped += 1;
            pc.2 += is_p as usize;
            continue;
        }
        occupy(&mut occ, &kept, id, h);
        if kept.len() >= z.len() {
            n_full += 1;
            pc.0 += is_p as usize;
        } else {
            n_cut += 1;
            pc.1 += is_p as usize;
        }
        kept_all.push(kept);
    }
    let polys = kept_all.par_iter().map(|p| to_drawing(p)).collect();
    (polys, Some(("interior culling".into(), format!("{n_full} in full, {n_cut} cut, {n_dropped} dropped"))), pc)
}

/// Draw level-set curves (z-units).
fn draw_level_sets(sketch: &mut Sketch, curves: &[Vec<(f64, f64)>]) {
    sketch.color(Color::DARK_BLUE).stroke_width(0.2 * Unit::Mm);
    for c in curves {
        sketch.polyline(c.iter().map(|p| (p.0 * 100.0, p.1 * 100.0)).collect::<Vec<_>>(), false);
    }
}

/// Level-set curves: every stored level, or only the curve through the ray ends,
/// Douglas–Peucker-simplified to `tol` (z-units).
fn level_sets_of(levels: &[Vec<Option<(f64, f64)>>], ends: &[(f64, f64)], only_closest: bool, tol: f64) -> Vec<Vec<(f64, f64)>> {
    let curves = if only_closest {
        level_curves(&[ends.iter().map(|&e| Some(e)).collect()])
    } else {
        level_curves(levels)
    };
    curves.into_par_iter().map(|c| exray::simplify_dp(&c, tol)).collect()
}

fn main() -> Result {
    ExternalRaySketch::runner()
        .with_page_size_options(PageSize::A5H)
        .with_layout_options(LayoutOptions::Off)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Headless run of density mode on the rabbit at the GUI's scale; writes an SVG to
    /// $DENSITY_SVG if set. Run: cargo test --release --bin rays density -- --ignored --nocapture
    #[test]
    #[ignore]
    fn density_mode_rabbit() {
        let mut app = ExternalRaySketch::default();
        app.denominator = std::env::var("DEN").ok().and_then(|v| v.parse().ok()).unwrap_or(2044);
        app.priority_angles = std::env::var("PRIORITY").unwrap_or_default();
        app.c_real = -0.1226;
        app.c_imaginary = 0.7449;
        app.scale = std::env::var("SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(195.0);
        app.density_mode = true;
        app.max_gap_mm = std::env::var("MAX_GAP").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
        app.min_sep_mm = std::env::var("MIN_SEP").ok().and_then(|v| v.parse().ok()).unwrap_or(0.25);
        let p = app.current_params();
        let t0 = Instant::now();
        let mut tr = DensityCache::default();
        tr.update(&p, true);
        let t1 = Instant::now();
        let (polys, info) = select_density(&tr, &p);
        for (k, v) in &info {
            println!("{k}: {v}");
        }
        let stored: usize = tr.rays.values().map(|r| r.z.len()).sum();
        println!(
            "trace {:.2}s ({} candidates, {} stored points ≈ {} MB, {} level sets), selection {:.2}s",
            (t1 - t0).as_secs_f64(), tr.nums.len(), stored, stored * 16 / 1_000_000, tr.levels.len(),
            t1.elapsed().as_secs_f64()
        );
        // level spacing: no rays retraced
        let mut a2 = ExternalRaySketch { level_set_spacing: 32, ..app };
        let t2 = Instant::now();
        tr.update(&a2.current_params(), true);
        println!("level_set_spacing 64 → 32: {} rays traced, {:.2}s, {} level sets", tr.traced_last, t2.elapsed().as_secs_f64(), tr.levels.len());
        a2.level_set_spacing = 64;
        tr.update(&a2.current_params(), true);
        let mpu = mm_per_unit(app.scale);
        let polys_mm: Vec<Vec<(f64, f64)>> =
            polys.iter().map(|q| q.iter().map(|&(x, y)| (x * mpu, y * mpu)).collect()).collect();
        let x = exray::find_crossings(&polys_mm, 0.5);
        println!("polylines {}, crossings {}", polys.len(), x.len());
        assert!(x.is_empty());
        if let Ok(path) = std::env::var("DENSITY_SVG") {
            let mut svg = String::from("<svg xmlns='http://www.w3.org/2000/svg' viewBox='-150 -120 300 240' width='3000' height='2400'><rect x='-150' y='-120' width='300' height='240' fill='white'/><g fill='none' stroke='darkgreen' stroke-width='0.08'>");
            for q in &polys_mm {
                svg.push_str("<polyline points='");
                for &(x, y) in q {
                    svg.push_str(&format!("{:.3},{:.3} ", x, y));
                }
                svg.push_str("'/>");
            }
            svg.push_str("</g><g fill='none' stroke='navy' stroke-width='0.05'>");
            for c in level_sets_of(&tr.levels, &tr.ends(), false, p.density_simplify_units) {
                svg.push_str("<polyline points='");
                for &(x, y) in &c {
                    svg.push_str(&format!("{:.3},{:.3} ", x * mpu, y * mpu));
                }
                svg.push_str("'/>");
            }
            svg.push_str("</g></svg>");
            std::fs::write(path, svg).unwrap();
        }
    }

    /// End of the ray drawn for (component, numerator over N·2^ANGLE_BITS).
    fn interior_end(ic: &InteriorCache, ci: usize, m: u64) -> Option<(f64, f64)> {
        let (a, b) = reduced(m, ic.sel_den);
        ic.rays.get(&(ci, a, b))?.as_ref()?.z.last().copied()
    }

    fn write_interior_svg(name: &str, ext: &[Vec<(f64, f64)>], int: &[Vec<(f64, f64)>]) {
        let Ok(dir) = std::env::var("INTERIOR_SVG") else { return };
        // drawing units (z·100): external green, interior red
        let mut svg = String::from("<svg xmlns='http://www.w3.org/2000/svg' viewBox='-170 -170 340 340' width='1600' height='1600'><rect x='-170' y='-170' width='340' height='340' fill='white'/>");
        for (polys, col) in [(ext, "green"), (int, "red")] {
            for poly in polys {
                let pts: Vec<String> = poly.iter().filter(|q| q.0.abs() < 170.0 && q.1.abs() < 170.0).map(|q| format!("{:.3},{:.3}", q.0, -q.1)).collect();
                svg += &format!("<polyline fill='none' stroke='{col}' stroke-width='0.15' points='{}'/>", pts.join(" "));
            }
        }
        svg += "</svg>";
        std::fs::write(format!("{dir}/{name}.svg"), svg).unwrap();
    }

    /// Main cardioid, symbolic angles: interior ray k/N lands where external ray k/N
    /// does; evenly spaced interior angles do not (|λ| > 0).
    #[test]
    fn interior_rays_cardioid() {
        let mut app = ExternalRaySketch::default();
        app.denominator = 15;
        (app.c_real, app.c_imaginary) = (-0.5, 0.3);
        app.scale = 200.0;
        app.interior_denominator = 15;
        app.interior_symbolic = true;
        app.interior_depth = 0;
        let p = app.current_params();
        let (rs, base, _) = compute(&p);
        let mut ic = InteriorCache::default();
        ic.update(&app.interior_request());
        let text = format!("{:?}", ic.info);
        eprintln!("{text}");
        assert!(text.contains("15 rays at symbolic angles k/15 in 1 components"), "{text}");
        assert!(text.contains("all signs certified") && !text.contains("did not reach") && !text.contains("failed"), "{text}");
        assert_eq!(ic.polylines.len(), 15);
        let tol = p.end_tolerance_units;
        let mut worst: f64 = 0.0;
        for &(ci, m) in &ic.selected {
            let k = m >> ANGLE_BITS;
            let l = exray::landing_point::<DD>(&rs, rs.rays[base[k as usize]].num).unwrap().z;
            let e = interior_end(&ic, ci, m).unwrap();
            worst = worst.max((e.0 - l.0).hypot(e.1 - l.1));
        }
        assert!(worst < tol, "interior end to external landing point {worst:.2e} vs tolerance {tol:.2e}");
        let ext: Vec<Vec<(f64, f64)>> = base.iter().map(|&i| rs.rays[i].z.iter().map(|&(x, y)| (x * 100.0, y * 100.0)).collect()).collect();
        write_interior_svg("interior_cardioid", &ext, &ic.polylines);
        // evenly spaced interior angles: a different set of rays, k/15 at the centre
        app.interior_symbolic = false;
        ic.update(&app.interior_request());
        assert_eq!(ic.polylines.len(), 15);
        assert!(format!("{:?}", ic.info).contains("15 rays at interior angles k/15"));
        // zero: nothing
        app.interior_denominator = 0;
        ic.update(&app.interior_request());
        assert!(ic.polylines.is_empty() && ic.info.is_empty());
        // c ∉ M: no rays, an explanation
        app.interior_denominator = 8;
        (app.c_real, app.c_imaginary) = (0.5, 0.5);
        ic.update(&app.interior_request());
        assert!(ic.polylines.is_empty() && format!("{:?}", ic.info).contains("Mandelbrot"), "{:?}", ic.info);
    }

    /// Interior density mode in the rabbit's component: refinement closes the gaps,
    /// culling cuts rays, nothing crosses, and parameter changes reuse traced rays.
    #[test]
    fn interior_density_mode() {
        let mut app = ExternalRaySketch::default();
        (app.c_real, app.c_imaginary) = (-0.1, 0.7);
        app.scale = 150.0;
        app.interior_denominator = 3;
        app.interior_depth = 2;
        app.interior_min_size_mm = 1.0;
        app.interior_density_mode = true;
        app.interior_max_gap_mm = 1.0;
        app.interior_min_sep_mm = 0.4;
        let req = app.interior_request();
        let t = Instant::now();
        let mut ic = InteriorCache::default();
        ic.update(&req);
        let text = format!("{:?}", ic.info);
        eprintln!("{:.2}s: {text}", t.elapsed().as_secs_f64());
        assert!(text.contains("all signs certified") && !text.contains("did not reach") && !text.contains("failed") && !text.contains("capped"), "{text}");
        let n_comps = ic.comps.len();
        assert!(n_comps > 3, "{n_comps} components");
        assert!(ic.selected.len() > 3 * n_comps, "refined: {} rays", ic.selected.len());
        // neighbouring ends within max_gap in every component
        for ci in 0..n_comps {
            let mut ms: Vec<u64> = ic.selected.iter().filter(|s| s.0 == ci).map(|s| s.1).collect();
            ms.sort_unstable();
            for i in 0..ms.len() {
                let (a, b) = (interior_end(&ic, ci, ms[i]).unwrap(), interior_end(&ic, ci, ms[(i + 1) % ms.len()]).unwrap());
                assert!((a.0 - b.0).hypot(a.1 - b.1) <= req.max_gap, "component {ci}: gap above max_gap");
            }
        }
        assert!(text.contains("cut") && ic.polylines.len() <= ic.selected.len());
        let mpu = mm_per_unit(app.scale);
        let mm: Vec<Vec<(f64, f64)>> = ic.polylines.iter().map(|q| q.iter().map(|&(x, y)| (x * mpu / 100.0, y * mpu / 100.0)).collect()).collect();
        let x = exray::find_crossings(&mm, 0.5);
        assert!(x.is_empty(), "{} crossings", x.len());
        write_interior_svg("interior_density", &[], &ic.polylines);
        // culling only: nothing traced, all rays drawn in full without it
        let n_sel = ic.selected.len();
        app.interior_min_sep_mm = 0.0;
        ic.update(&app.interior_request());
        assert_eq!(ic.polylines.len(), n_sel);
        assert!(!format!("{:?}", ic.info).contains("interior culling"));
        // larger max_gap: a subset of the traced rays
        app.interior_max_gap_mm = 2.0;
        ic.update(&app.interior_request());
        assert_eq!(ic.traced_last, 0);
        assert!(ic.selected.len() < n_sel);
        // smaller max_gap: only the new angles
        app.interior_max_gap_mm = 0.5;
        ic.update(&app.interior_request());
        assert!(ic.traced_last > 0 && ic.traced_last < ic.selected.len(), "{} of {}", ic.traced_last, ic.selected.len());
        // doubling N reuses the angles it shares
        app.interior_denominator = 6;
        ic.update(&app.interior_request());
        assert!(ic.traced_last < ic.selected.len(), "{} of {}", ic.traced_last, ic.selected.len());
        // density mode off: k/N only
        app.interior_density_mode = false;
        ic.update(&app.interior_request());
        assert_eq!(ic.selected.len(), 6 * n_comps);
        assert_eq!(ic.traced_last, 0);
    }

    /// Interior priority angles: drawn first, reordering without retracing.
    #[test]
    fn interior_priority_angles() {
        let mut app = ExternalRaySketch::default();
        (app.c_real, app.c_imaginary) = (-0.1, 0.7);
        app.scale = 150.0;
        app.interior_denominator = 7;
        app.interior_symbolic = true;
        app.interior_depth = 2;
        app.interior_min_size_mm = 1.0;
        app.interior_density_mode = true;
        app.interior_max_gap_mm = 1.0;
        app.interior_min_sep_mm = 0.4;
        let mut ic = InteriorCache::default();
        ic.update(&app.interior_request());
        let before = ic.selected.clone();
        // symbolic: 1/7, 2/7, 4/7 and their preimages under doubling
        app.interior_priority_angles = "1/7, 2/7 4/7".into();
        ic.update(&app.interior_request());
        let text = format!("{:?}", ic.info);
        eprintln!("{text}");
        assert_eq!(ic.traced_last, 0);
        let mut a = before.clone();
        let mut b = ic.selected.clone();
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b, "same rays, new order");
        let n_p = ic.sel_prio.iter().filter(|k| k.is_some()).count();
        assert!(n_p >= 3 * ic.comps.len(), "{n_p}");
        assert!(ic.sel_prio[..n_p].iter().all(|k| k.is_some()) && ic.sel_prio[n_p..].iter().all(|k| k.is_none()));
        assert!(ic.sel_prio[..n_p].windows(2).all(|w| w[0] <= w[1]), "by increasing k");
        assert!(text.contains("interior priority") && text.contains("in full"), "{text}");
        // interior angles: exact matches only, one per component
        app.interior_symbolic = false;
        app.interior_priority_angles = "0".into();
        ic.update(&app.interior_request());
        assert_eq!(ic.sel_prio.iter().filter(|k| k.is_some()).count(), ic.comps.len());
        // not among the candidates
        app.interior_priority_angles = "1/3".into();
        ic.update(&app.interior_request());
        assert!(format!("{:?}", ic.info).contains("no candidate at 1/3"));
    }

    /// The external and interior caches are keyed independently: interior settings are
    /// not part of the external key and vice versa. Only c, scale and the tolerances are
    /// shared.
    #[test]
    fn external_and_interior_keys_are_independent() {
        let mk = || ExternalRaySketch { interior_denominator: 8, density_mode: true, interior_density_mode: true, ..Default::default() };
        let base = mk();
        let (ext, int) = (base.current_params(), base.interior_request());
        let interior_changes: Vec<fn(&mut ExternalRaySketch)> = vec![
            |a| a.interior_denominator = 16,
            |a| a.interior_symbolic = true,
            |a| a.interior_depth = 5,
            |a| a.interior_min_size_mm = 0.5,
            |a| a.interior_density_mode = false,
            |a| a.interior_max_gap_mm = 0.2,
            |a| a.interior_min_sep_mm = 0.1,
            |a| a.interior_priority_angles = "0".into(),
        ];
        for f in interior_changes {
            let mut a = mk();
            f(&mut a);
            assert!(a.current_params() == ext, "an interior setting changed the external key");
            assert!(a.interior_request() != int);
        }
        let external_changes: Vec<fn(&mut ExternalRaySketch)> = vec![
            |a| a.denominator = 30,
            |a| a.density_mode = false,
            |a| a.max_gap_mm = 0.2,
            |a| a.min_sep_mm = 0.1,
            |a| a.priority_angles = "1/7".into(),
            |a| a.samples_per_doubling = 128,
            |a| a.double_double = true,
            |a| a.adaptive_refinement = true,
            |a| a.level_set_refinement = 8,
            |a| a.level_set_spacing = 8,
            |a| a.draw_level_sets = true,
        ];
        for f in external_changes {
            let mut a = mk();
            f(&mut a);
            assert!(a.interior_request() == int, "an external setting changed the interior key");
        }
    }

    /// Deep preimages: the component cap is reported, all signs stay certified.
    #[test]
    fn interior_deep_components() {
        let mut app = ExternalRaySketch::default();
        (app.c_real, app.c_imaginary) = (-0.1, 0.7);
        app.scale = 150.0;
        app.interior_denominator = 4;
        app.interior_depth = 64;
        app.interior_min_size_mm = 0.0;
        let t = Instant::now();
        let mut ic = InteriorCache::default();
        ic.update(&app.interior_request());
        let text = format!("{:?}", ic.info);
        eprintln!("{:.2}s: {text}", t.elapsed().as_secs_f64());
        assert!(text.contains(&format!("capped at {MAX_COMPONENTS} components")), "{text}");
        assert!(text.contains("all signs certified") && !text.contains("failed"), "{text}");
        // with a size limit the depth is not the binding constraint
        app.interior_min_size_mm = 0.5;
        ic.update(&app.interior_request());
        let text = format!("{:?}", ic.info);
        eprintln!("{text}");
        assert!(!text.contains("capped"), "{text}");
    }

    /// Density mode: which parameter changes reuse the cached rays.
    #[test]
    fn density_cache_reuse() {
        let mut app = ExternalRaySketch::default();
        app.denominator = 64;
        app.c_real = -0.1226;
        app.c_imaginary = 0.7449;
        app.density_mode = true;
        app.draw_level_sets = true;
        let mut dc = DensityCache::default();
        let upd = |app: &ExternalRaySketch, dc: &mut DensityCache| {
            dc.update(&app.current_params(), true);
            dc.traced_last
        };
        let n0 = upd(&app, &mut dc);
        assert_eq!(n0, dc.nums.len());
        assert!(dc.levels.len() > 10, "{} level sets", dc.levels.len());
        assert!(dc.levels.iter().all(|l| l.len() == dc.nums.len() && l.iter().all(|q| q.is_some())));
        let curves = level_sets_of(&dc.levels, &dc.ends(), false, 0.0);
        assert!(curves.iter().all(|c| c.first() == c.last()), "rabbit level sets are closed");
        let pts = |v: &Vec<Vec<(f64, f64)>>| v.iter().map(|l| l.len()).sum::<usize>();
        let (a, _) = select_density(&dc, &app.current_params());

        // selection-only parameters
        app.min_sep_mm *= 4.0;
        app.simplify_tolerance_mm *= 2.0;
        assert_eq!(upd(&app, &mut dc), 0);
        let (b, _) = select_density(&dc, &app.current_params());
        assert!(pts(&b) < pts(&a), "larger separation draws less");
        // level spacing: new level sets, no rays
        let n_levels = dc.levels.len();
        app.level_set_spacing = 32;
        assert_eq!(upd(&app, &mut dc), 0);
        assert!(dc.levels.len() > n_levels);
        // looser tolerance, lower S, f64 after f64: nothing to do
        app.end_tolerance_mm *= 2.0;
        assert_eq!(upd(&app, &mut dc), 0);
        app.samples_per_doubling = 32;
        assert_eq!(upd(&app, &mut dc), 0);
        // larger max_gap: a subset of the cached angles
        app.max_gap_mm *= 2.0;
        assert_eq!(upd(&app, &mut dc), 0);
        // smaller max_gap: only the new angles
        app.max_gap_mm /= 4.0;
        let n_new = upd(&app, &mut dc);
        assert!(n_new > 0 && n_new < dc.nums.len(), "{n_new} of {}", dc.nums.len());
        // doubling the denominator reuses the even numerators
        let before = dc.nums.len();
        app.denominator = 128;
        let n_new = upd(&app, &mut dc);
        assert!(n_new < dc.nums.len(), "{n_new} of {} (was {before})", dc.nums.len());
        // stricter tolerance: only rays above it are retraced
        app.end_tolerance_mm /= 20.0;
        let n_new = upd(&app, &mut dc);
        let max_gap = (0..dc.nums.len()).filter_map(|i| dc.ray(i)).map(|r| r.gap).fold(0.0, f64::max);
        assert!(max_gap <= app.current_params().end_tolerance_units, "{max_gap}");
        eprintln!("stricter tolerance retraced {n_new} of {}", dc.nums.len());
        // higher S or double-double: retrace
        app.samples_per_doubling = 128;
        assert_eq!(upd(&app, &mut dc), dc.nums.len());
        // c: everything new
        app.c_real = -1.0;
        app.c_imaginary = 0.0;
        assert_eq!(upd(&app, &mut dc), dc.nums.len());
    }

    #[test]
    fn priority_orbits_are_exact() {
        let prio = parse_angles("1/7, 2/7 4/7; junk 3/0");
        assert_eq!(prio, vec![(1, 7), (2, 7), (4, 7)]);
        assert_eq!(parse_angles("0 1/2"), vec![(0, 1), (1, 2)]);
        let d = 1792 * 4; // 7·2^10
        // 1/7 itself, a first preimage 1/14 (2·1/14 = 1/7), 9/14 (→ 2/7), a deep one
        assert_eq!(pullback_depth(d / 7, d, &prio), Some(0));
        assert_eq!(pullback_depth(d / 14, d, &prio), Some(1));
        assert_eq!(pullback_depth(9 * d / 14, d, &prio), Some(1));
        assert_eq!(pullback_depth(d / (7 * 1024), d, &prio), Some(10));
        // 3/7 is on the other cycle (3/7 → 6/7 → 5/7): never reaches the rabbit portrait
        assert_eq!(pullback_depth(3 * d / 7, d, &prio), None);
        // dyadic angles end at 0
        assert_eq!(pullback_depth(5 * 7, d, &prio), None);
    }
}
