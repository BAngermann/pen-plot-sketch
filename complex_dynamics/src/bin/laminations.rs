use complex_dynamics::*;
use complex_dynamics::leaf_image::{self, LeafImageConfig, LeafImages};
use whiskers::prelude::*;
use vsvg::Color;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f64::consts::PI;

// ── Serialisable parameter snapshot ──────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Default)]
struct SavedParams {
    misiurewicz_mode: Option<bool>,
    p: Option<usize>,
    q: Option<usize>,
    angle_num: Option<i64>,
    angle_den: Option<i64>,
    depth: Option<usize>,
    mating_mode: Option<bool>,
    p2: Option<usize>,
    q2: Option<usize>,
    scale: Option<f64>,
    margin_x_cm: Option<f64>,
    margin_y_cm: Option<f64>,
    generation_color: Option<bool>,
    // Exterior / Julia map. Missing in older presets: loading leaves them unchanged.
    hyperbolic_arcs: Option<bool>,
    primary_exterior: Option<bool>,
    mating_exterior: Option<bool>,
    julia_map: Option<bool>,
    c_re: Option<f64>,
    c_im: Option<f64>,
    julia_tolerance_mm: Option<f64>,
    julia_simplify_mm: Option<f64>,
}

// ── Cache key ─────────────────────────────────────────────────────────────────

#[derive(Default, PartialEq, Clone)]
struct LamParams {
    misiurewicz_mode: bool,
    p: usize,
    q: usize,
    angle_num: i64,
    angle_den: i64,
    depth: usize,
    mating_mode: bool,
    p2: usize,
    q2: usize,
}

/// Everything the Julia leaf images depend on.
#[derive(PartialEq, Clone)]
struct JuliaKey {
    lam: LamParams,
    c: (f64, f64),
    hyperbolic: bool,
    primary: bool,
    mating: bool,
    tol_mm: f64,
    simplify_mm: f64,
    scale: f64,
}

// ── App struct ────────────────────────────────────────────────────────────────

#[sketch_app]
struct LaminationsSketch {
    /// Toggle between satellite (p/q) and Misiurewicz mode
    misiurewicz_mode: bool,

    // ── Satellite parameters (used when !misiurewicz_mode) ──
    #[param(slider, min = 1, max = 20, step = 1)]
    p: usize,

    #[param(slider, min = 2, max = 20, step = 1)]
    q: usize,

    // ── Misiurewicz parameters (used when misiurewicz_mode) ──
    #[param(slider, min = 1, max = 60, step = 1)]
    angle_num: i64,

    #[param(slider, min = 2, max = 60, step = 1)]
    angle_den: i64,

    // ── Common ──
    #[param(slider, min = 1, max = 15, step = 1)]
    depth: usize,

    // ── Mating ──
    mating_mode: bool,

    /// Draw the second mating lamination outside the unit disk via z → 1/z
    mating_exterior: bool,

    #[param(slider, min = 1, max = 20, step = 1)]
    p2: usize,

    #[param(slider, min = 2, max = 20, step = 1)]
    q2: usize,

    // ── Visual ──
    #[param(slider, min = 10.0, max = 200.0)]
    scale: f64,

    /// Left/right margin (cm): everything outside the plotting area is cropped exactly
    #[param(slider, min = 0.0, max = 5.0)]
    margin_x_cm: f64,

    /// Top/bottom margin (cm)
    #[param(slider, min = 0.0, max = 5.0)]
    margin_y_cm: f64,

    /// Colour leaves by generation (false = monochrome for plotting)
    generation_color: bool,

    /// Draw leaves as circular arcs perpendicular to the unit circle (hyperbolic geodesics)
    hyperbolic_arcs: bool,

    /// Map primary lamination leaves through z → 1/z, drawing them outside the unit disk
    primary_exterior: bool,

    // ── Julia set mapping ──

    /// Use the Böttcher inverse Φ⁻¹ to map exterior chords onto the Julia set (requires
    /// primary_exterior or mating_exterior to be enabled)
    julia_map: bool,

    #[param(slider, min = -2.5, max = 1.0)]
    c_re: f64,

    #[param(slider, min = -1.5, max = 1.5)]
    c_im: f64,

    /// Leaf images end within this distance (mm on the page) of their landing points;
    /// certified samples are accurate to a fifth of the smaller tolerance
    #[param(slider, min = 0.005, max = 0.5)]
    julia_tolerance_mm: f64,

    /// Douglas–Peucker / sampling tolerance of the leaf images (mm on the page)
    #[param(slider, min = 0.002, max = 0.2)]
    julia_simplify_mm: f64,

    // ── Preset management ──
    save_preset_name: String,
    save_preset: bool,
    load_preset_name: String,
    load_preset: bool,
    refresh_presets: bool,

    // ── Cache (hidden from UI) ──
    #[skip]
    #[serde(skip)]
    cache_valid: bool,
    #[skip]
    #[serde(skip)]
    cached_params: LamParams,
    /// Leaf angles by generation (mating leaves unreflected), parallel to cached_leaves*
    #[skip]
    #[serde(skip)]
    cached_angles: Vec<Vec<(Rational64, Rational64)>>,
    #[skip]
    #[serde(skip)]
    cached_angles2: Vec<Vec<(Rational64, Rational64)>>,
    /// Pre-converted leaf segments grouped by generation: cached_leaves[g] = Vec of (p1, p2)
    #[skip]
    #[serde(skip)]
    cached_leaves: Vec<Vec<((f64, f64), (f64, f64))>>,
    /// Same for the mating's second lamination (reflected θ → 1−θ)
    #[skip]
    #[serde(skip)]
    cached_leaves2: Vec<Vec<((f64, f64), (f64, f64))>>,
    #[skip]
    #[serde(skip)]
    cached_error: String,

    // ── Julia leaf-image cache (hidden from UI) ──
    #[skip]
    #[serde(skip)]
    cached_julia_key: Option<JuliaKey>,
    /// Leaf images: sets [primary gen 0.., mating gen 0..]
    #[skip]
    #[serde(skip)]
    cached_julia: Option<LeafImages>,
    #[skip]
    #[serde(skip)]
    cached_julia_info: Vec<(String, String)>,
}

impl Default for LaminationsSketch {
    fn default() -> Self {
        Self {
            misiurewicz_mode: false,
            p: 1,
            q: 3,
            angle_num: 1,
            angle_den: 6,
            depth: 8,
            mating_mode: false,
            mating_exterior: false,
            p2: 1,
            q2: 2,
            scale: 50.0,
            margin_x_cm: 1.0,
            margin_y_cm: 1.0,
            generation_color: false,
            hyperbolic_arcs: false,
            primary_exterior: false,
            julia_map: false,
            c_re: 0.0,
            c_im: 0.0,
            julia_tolerance_mm: 0.05,
            julia_simplify_mm: 0.01,
            save_preset_name: String::new(),
            save_preset: false,
            load_preset_name: String::new(),
            load_preset: false,
            refresh_presets: false,
            cache_valid: false,
            cached_params: LamParams::default(),
            cached_leaves: Vec::new(),
            cached_leaves2: Vec::new(),
            cached_error: String::new(),
            cached_angles: Vec::new(),
            cached_angles2: Vec::new(),
            cached_julia_key: None,
            cached_julia: None,
            cached_julia_info: Vec::new(),
        }
    }
}

// ── Coordinate helpers ────────────────────────────────────────────────────────

/// θ=0 → right (3 o'clock); y increases downward (page coordinates).
/// Coordinates are on the unit circle (radius = 1); use `sketch.scale()` to size the drawing.
fn angle_to_pt(theta: f64) -> (f64, f64) {
    let t = 2.0 * PI * theta;
    (t.cos(), t.sin())
}

fn leaf_to_pts(leaf: &(Rational64, Rational64)) -> ((f64, f64), (f64, f64)) {
    let a = *leaf.0.numer() as f64 / *leaf.0.denom() as f64;
    let b = *leaf.1.numer() as f64 / *leaf.1.denom() as f64;
    (angle_to_pt(a), angle_to_pt(b))
}

/// Convert a `Generations` map into a Vec of leaf angles indexed by generation.
fn generations_to_angles(gens: &HashMap<usize, Vec<(Rational64, Rational64)>>) -> Vec<Vec<(Rational64, Rational64)>> {
    let max_gen = *gens.keys().max().unwrap_or(&0);
    let mut by_gen: Vec<Vec<(Rational64, Rational64)>> = vec![Vec::new(); max_gen + 1];
    for (&g, leaves) in gens {
        by_gen[g].extend(leaves.iter().copied());
    }
    by_gen
}

/// Leaf endpoints on the unit circle, by generation. With `reflect`, the mating
/// reflection θ → 1 − θ is applied. Apply `sketch.scale()` at render time.
fn angles_to_canvas(by_gen: &[Vec<(Rational64, Rational64)>], reflect: bool) -> Vec<Vec<((f64, f64), (f64, f64))>> {
    let one = Rational64::new(1, 1);
    by_gen
        .iter()
        .map(|leaves| {
            leaves
                .iter()
                .map(|leaf| {
                    // mating reflection θ → 1 − θ (the endpoints of a leaf are unordered)
                    let l = if reflect { (one - leaf.0, one - leaf.1) } else { *leaf };
                    leaf_to_pts(&l)
                })
                .collect()
        })
        .collect()
}

// ── Colour helpers ────────────────────────────────────────────────────────────

/// Pick a colour for generation `g` out of `max_gen`.
/// For `generation_color = false` the lamination is monochrome (black / dark red for mating).
/// For `generation_color = true` opacity fades with depth.
fn leaf_color(g: usize, max_gen: usize, generation_color: bool, is_second: bool) -> Color {
    let base = if is_second { Color::DARK_RED } else { Color::DARK_BLUE };
    if !generation_color {
        return if is_second { Color::DARK_RED } else { Color::BLACK };
    }
    let opacity = (1.0 - 0.75 * (g as f32 / max_gen.max(1) as f32)).max(0.12);
    base.with_opacity(opacity)
}

// ── Leaf drawing ─────────────────────────────────────────────────────────────

/// Draw a single leaf either as a straight chord or as a hyperbolic geodesic arc.
///
/// A circular arc is perpendicular to the unit circle iff its center `c` satisfies
/// `P·c = 1` for both endpoints P₁ and P₂. Solving gives:
///   c = (cos(φ_avg) / cos(φ_half), sin(φ_avg) / cos(φ_half))
///   r = |tan(φ_half)|
/// where φ_avg = (φ₁+φ₂)/2 and φ_half = (φ₂-φ₁)/2.
/// The center lies outside the unit disk on the opposite side of the chord from the origin.
/// Normalising the sweep to (−π, π] selects the arc that stays inside the disk.
fn draw_leaf(sketch: &mut Sketch, p1: (f64, f64), p2: (f64, f64), hyperbolic: bool) {
    if !hyperbolic {
        sketch.polyline(vec![p1, p2], false);
        return;
    }

    let phi1 = p1.1.atan2(p1.0);
    let phi2 = p2.1.atan2(p2.0);
    let phi_half = (phi2 - phi1) / 2.0;
    let cos_ph = phi_half.cos();

    if cos_ph.abs() < 1e-9 {
        // Chord is a diameter — the geodesic is the straight line itself
        sketch.polyline(vec![p1, p2], false);
        return;
    }

    let phi_avg = (phi1 + phi2) / 2.0;
    let cx = phi_avg.cos() / cos_ph;
    let cy = phi_avg.sin() / cos_ph;
    let r = phi_half.tan().abs();

    let alpha1 = (p1.1 - cy).atan2(p1.0 - cx);
    let alpha2 = (p2.1 - cy).atan2(p2.0 - cx);

    // Normalize sweep to (−π, π] — this always picks the arc inside the unit disk
    let mut sweep = alpha2 - alpha1;
    if sweep > PI {
        sweep -= 2.0 * PI;
    } else if sweep <= -PI {
        sweep += 2.0 * PI;
    }

    sketch.arc(cx, cy, r, r, alpha1, sweep, 0.0);
}

/// Sample a curve (straight chord or hyperbolic geodesic arc) from `q1` to `q2`
/// inside the unit disk, map each sample point outside the disk, and draw a polyline.
///
/// Each sample is mapped via the geometric inversion (x, y) → (x, y) / |z|².
/// (The Julia map Φ⁻¹ of the leaves is computed separately, see `leaf_image`.)
fn draw_exterior(
    sketch: &mut Sketch,
    q1: (f64, f64),
    q2: (f64, f64),
    hyperbolic: bool,
) {
    const N: usize = 256;

    let source_pt: Box<dyn Fn(f64) -> (f64, f64)> = if hyperbolic {
        let phi1 = q1.1.atan2(q1.0);
        let phi2 = q2.1.atan2(q2.0);
        let phi_half = (phi2 - phi1) / 2.0;
        let cos_ph = phi_half.cos();

        if cos_ph.abs() < 1e-9 {
            Box::new(move |t: f64| {
                ((1.0 - t) * q1.0 + t * q2.0, (1.0 - t) * q1.1 + t * q2.1)
            })
        } else {
            let phi_avg = (phi1 + phi2) / 2.0;
            let cx = phi_avg.cos() / cos_ph;
            let cy = phi_avg.sin() / cos_ph;
            let r = phi_half.tan().abs();

            let alpha1 = (q1.1 - cy).atan2(q1.0 - cx);
            let alpha2 = (q2.1 - cy).atan2(q2.0 - cx);
            let mut sweep = alpha2 - alpha1;
            if sweep > PI {
                sweep -= 2.0 * PI;
            } else if sweep <= -PI {
                sweep += 2.0 * PI;
            }

            Box::new(move |t: f64| {
                let angle = alpha1 + t * sweep;
                (cx + r * angle.cos(), cy + r * angle.sin())
            })
        }
    } else {
        Box::new(move |t: f64| {
            ((1.0 - t) * q1.0 + t * q2.0, (1.0 - t) * q1.1 + t * q2.1)
        })
    };

    // Clip exterior at radius 4 from centre: skip input points whose inversion
    // would land beyond that (|z_inv| > 8  ⟺  |z_in| < 1/8  ⟺  r2 < 1/64).
    const CLIP_R2: f64 = 64.0;

    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(N + 1);

    let flush = |sketch: &mut Sketch, pts: &mut Vec<(f64, f64)>| {
        if pts.len() >= 2 {
            sketch.polyline(std::mem::take(pts), false);
        } else {
            pts.clear();
        }
    };

    for i in 0..=N {
        let (x, y) = source_pt(i as f64 / N as f64);
        let r2 = x * x + y * y;
        if r2 < 1.0 / CLIP_R2 {
            flush(sketch, &mut pts);
            continue;
        }
        let wx = x / r2;
        let wy = y / r2;

        pts.push((wx, wy));
    }

    flush(sketch, &mut pts);
}

/// Draw the Julia images of the leaves in set `k` (see `compute_julia`).
fn draw_julia_set(sketch: &mut Sketch, j: &LeafImages, k: usize) {
    for (_, line) in j.tails.iter().filter(|t| t.0 == k) {
        if line.len() >= 2 {
            sketch.polyline(line.clone(), false);
        }
    }
    if let Some(set) = j.curves.get(k) {
        for curve in set {
            for line in curve {
                if line.len() >= 2 {
                    sketch.polyline(line.clone(), false);
                }
            }
        }
    }
}

/// Draw the image of a mating leaf outside the unit disk via z → 1/z.
/// The stored points are mating-reflected (θ → 1−θ), i.e. equal to Q̄_i;
/// this undoes that reflection before calling `draw_exterior`.
fn draw_leaf_exterior(
    sketch: &mut Sketch,
    p1: (f64, f64),
    p2: (f64, f64),
    hyperbolic: bool,
) {
    let q1 = (p1.0, -p1.1);
    let q2 = (p2.0, -p2.1);
    draw_exterior(sketch, q1, q2, hyperbolic);
}

// ── Preset helpers ────────────────────────────────────────────────────────────

impl LaminationsSketch {
    fn to_saved_params(&self) -> SavedParams {
        SavedParams {
            misiurewicz_mode: Some(self.misiurewicz_mode),
            p: Some(self.p),
            q: Some(self.q),
            angle_num: Some(self.angle_num),
            angle_den: Some(self.angle_den),
            depth: Some(self.depth),
            mating_mode: Some(self.mating_mode),
            p2: Some(self.p2),
            q2: Some(self.q2),
            scale: Some(self.scale),
            margin_x_cm: Some(self.margin_x_cm),
            margin_y_cm: Some(self.margin_y_cm),
            generation_color: Some(self.generation_color),
            hyperbolic_arcs: Some(self.hyperbolic_arcs),
            primary_exterior: Some(self.primary_exterior),
            mating_exterior: Some(self.mating_exterior),
            julia_map: Some(self.julia_map),
            c_re: Some(self.c_re),
            c_im: Some(self.c_im),
            julia_tolerance_mm: Some(self.julia_tolerance_mm),
            julia_simplify_mm: Some(self.julia_simplify_mm),
        }
    }

    fn from_saved_params(&mut self, saved: SavedParams) {
        if let Some(v) = saved.misiurewicz_mode {
            self.misiurewicz_mode = v;
        }
        if let Some(v) = saved.p {
            self.p = v;
        }
        if let Some(v) = saved.q {
            self.q = v;
        }
        if let Some(v) = saved.angle_num {
            self.angle_num = v;
        }
        if let Some(v) = saved.angle_den {
            self.angle_den = v;
        }
        if let Some(v) = saved.depth {
            self.depth = v;
        }
        if let Some(v) = saved.mating_mode {
            self.mating_mode = v;
        }
        if let Some(v) = saved.p2 {
            self.p2 = v;
        }
        if let Some(v) = saved.q2 {
            self.q2 = v;
        }
        if let Some(v) = saved.scale {
            self.scale = v;
        }
        if let Some(v) = saved.margin_x_cm {
            self.margin_x_cm = v;
        }
        if let Some(v) = saved.margin_y_cm {
            self.margin_y_cm = v;
        }
        if let Some(v) = saved.generation_color {
            self.generation_color = v;
        }
        if let Some(v) = saved.hyperbolic_arcs {
            self.hyperbolic_arcs = v;
        }
        if let Some(v) = saved.primary_exterior {
            self.primary_exterior = v;
        }
        if let Some(v) = saved.mating_exterior {
            self.mating_exterior = v;
        }
        if let Some(v) = saved.julia_map {
            self.julia_map = v;
        }
        if let Some(v) = saved.c_re {
            self.c_re = v;
        }
        if let Some(v) = saved.c_im {
            self.c_im = v;
        }
        if let Some(v) = saved.julia_tolerance_mm {
            self.julia_tolerance_mm = v;
        }
        if let Some(v) = saved.julia_simplify_mm {
            self.julia_simplify_mm = v;
        }
    }

    fn write_preset(&self, name: &str) -> anyhow::Result<()> {
        save_preset("laminations", name, &self.to_saved_params())
    }

    fn read_preset(&mut self, name: &str) -> anyhow::Result<()> {
        let saved: SavedParams = load_preset("laminations", name)?;
        self.from_saved_params(saved);
        Ok(())
    }

    /// Leaf images under Φ⁻¹ (certified, see `complex_dynamics::leaf_image`). Sets are
    /// [primary gen 0..n, mating gen 0..m]; disabled parts are left empty.
    fn compute_julia(&mut self, key: &JuliaKey) {
        let t0 = std::time::Instant::now();
        // page units: sketch.scale(scale) maps 1 z-unit to `scale` px (96 px/in)
        let mm_per_unit = key.scale * 25.4 / 96.0;
        let mut sets: Vec<Vec<(Rational64, Rational64)>> = Vec::new();
        for g in &self.cached_angles {
            sets.push(if key.primary { g.clone() } else { Vec::new() });
        }
        for g in &self.cached_angles2 {
            sets.push(if key.mating { g.clone() } else { Vec::new() });
        }
        let cfg = LeafImageConfig {
            c: key.c,
            hyperbolic: key.hyperbolic,
            end_tolerance: key.tol_mm / mm_per_unit,
            simplify_tolerance: key.simplify_mm / mm_per_unit,
            samples_per_doubling: 64,
            max_passes: 16,
            phases: 8,
            simplify: true,
        };
        let mut info: Vec<(String, String)> = Vec::new();
        match leaf_image::leaf_images(&sets, &cfg) {
            Ok(res) => {
                let st = &res.stats;
                let mm = |u: f64| format!("{:.2e} mm", u * mm_per_unit);
                let cert = if st.uncertified_steps == 0 && st.below_critical_steps == 0 {
                    format!("all steps certified (max q = {:.3})", st.max_q)
                } else {
                    format!(
                        "NOT certified: {} steps q ≥ 1, {} below critical level (c ∉ M)",
                        st.uncertified_steps, st.below_critical_steps
                    )
                };
                info.push(("julia certificate".into(), cert));
                info.push((
                    "julia samples".into(),
                    format!("{} leaves, {} samples ({} passes), {} dropped", st.leaves, st.samples, st.passes, st.dropped),
                ));
                info.push(("julia max sample error".into(), mm(st.max_bound)));
                info.push((
                    "julia ends".into(),
                    format!(
                        "max gap to landing {} ({} over tol), max ray junction {}",
                        mm(st.max_end_gap),
                        st.tails_over_tolerance,
                        mm(st.max_junction_gap)
                    ),
                ));
                if st.unresolved_intervals > 0 {
                    info.push(("julia unresolved intervals".into(), st.unresolved_intervals.to_string()));
                }
                self.cached_julia = Some(res);
            }
            Err(e) => {
                info.push(("julia error".into(), e.to_string()));
                self.cached_julia = None;
            }
        }
        info.push(("julia time".into(), format!("{:.2}s", t0.elapsed().as_secs_f64())));
        self.cached_julia_info = info;
    }

    /// Compute the primary lamination and return canvas-ready leaf groups.
    fn compute_primary(&self) -> anyhow::Result<Vec<Vec<(Rational64, Rational64)>>> {
        let gens = if self.misiurewicz_mode {
            let theta = Rational64::new(self.angle_num, self.angle_den);
            build_misiurewicz_lamination(theta, self.depth)?
        } else {
            let portrait = find_alpha_portrait(self.p as i64, self.q as u32)?;
            build_lamination(&portrait, self.depth)
        };
        Ok(generations_to_angles(&gens))
    }

    /// Compute the second (mating) lamination (unreflected angles).
    fn compute_mating(&self) -> anyhow::Result<Vec<Vec<(Rational64, Rational64)>>> {
        let portrait2 = find_alpha_portrait(self.p2 as i64, self.q2 as u32)?;
        let gens2 = build_lamination(&portrait2, self.depth);
        Ok(generations_to_angles(&gens2))
    }
}

// ── App implementation ────────────────────────────────────────────────────────

impl App for LaminationsSketch {
    fn update(&mut self, sketch: &mut Sketch, ctx: &mut Context) -> anyhow::Result<()> {
        // ── Preset handling ────────────────────────────────────────────────────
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
                    self.cache_valid = false;
                }
            }
        }

        if self.refresh_presets {
            self.refresh_presets = false;
            let presets = load_preset_list("laminations");
            for (i, preset) in presets.iter().enumerate() {
                ctx.inspect(format!("preset {i}"), preset);
            }
        }

        // ── Cache invalidation ─────────────────────────────────────────────────
        let current_params = LamParams {
            misiurewicz_mode: self.misiurewicz_mode,
            p: self.p,
            q: self.q,
            angle_num: self.angle_num,
            angle_den: self.angle_den,
            depth: self.depth,
            mating_mode: self.mating_mode,
            p2: self.p2,
            q2: self.q2,
        };

        if !self.cache_valid || current_params != self.cached_params {
            self.cached_error = String::new();

            match self.compute_primary() {
                Ok(angles) => {
                    self.cached_leaves = angles_to_canvas(&angles, false);
                    self.cached_angles = angles;
                }
                Err(e) => {
                    self.cached_error = e.to_string();
                    self.cached_leaves = Vec::new();
                    self.cached_angles = Vec::new();
                }
            }

            if self.mating_mode {
                match self.compute_mating() {
                    Ok(angles) => {
                        self.cached_leaves2 = angles_to_canvas(&angles, true);
                        self.cached_angles2 = angles;
                    }
                    Err(e) => {
                        if !self.cached_error.is_empty() {
                            self.cached_error.push_str(" | ");
                        }
                        self.cached_error.push_str(&format!("mating: {}", e));
                        self.cached_leaves2 = Vec::new();
                        self.cached_angles2 = Vec::new();
                    }
                }
            } else {
                self.cached_leaves2 = Vec::new();
                self.cached_angles2 = Vec::new();
            }

            self.cached_params = current_params;
            self.cache_valid = true;
        }

        // ── Inspector ──────────────────────────────────────────────────────────
        if !self.cached_error.is_empty() {
            ctx.inspect("error", &self.cached_error);
        }
        let total_leaves: usize = self.cached_leaves.iter().map(|g| g.len()).sum();
        ctx.inspect("leaves", total_leaves);
        ctx.inspect("generations", self.cached_leaves.len().saturating_sub(1));

        // ── Julia leaf images ──────────────────────────────────────────────────
        let want_julia = self.julia_map && (self.primary_exterior || (self.mating_mode && self.mating_exterior));
        if want_julia {
            let key = JuliaKey {
                lam: self.cached_params.clone(),
                c: (self.c_re, self.c_im),
                hyperbolic: self.hyperbolic_arcs,
                primary: self.primary_exterior,
                mating: self.mating_mode && self.mating_exterior,
                tol_mm: self.julia_tolerance_mm,
                simplify_mm: self.julia_simplify_mm,
                scale: self.scale,
            };
            if self.cached_julia_key.as_ref() != Some(&key) {
                self.compute_julia(&key);
                self.cached_julia_key = Some(key);
            }
            for (k, v) in &self.cached_julia_info {
                ctx.inspect(k, v);
            }
        }

        // ── Drawing ────────────────────────────────────────────────────────────
        origin_at_page_centre(sketch);
        sketch.scale(self.scale);

        // Unit circle boundary
        sketch.color(Color::GRAY).stroke_width(0.2 * Unit::Mm);
        sketch.circle(0.0, 0.0, 1.0);

        let julia = if want_julia { self.cached_julia.as_ref() } else { None };
        let n_primary = self.cached_angles.len();

        // Primary lamination (gen 0 thickest, opacity fades)
        let max_gen = self.cached_leaves.len().saturating_sub(1);
        for (g, gen_leaves) in self.cached_leaves.iter().enumerate() {
            if gen_leaves.is_empty() {
                continue;
            }
            let color = leaf_color(g, max_gen, self.generation_color, false);
            let width_mm = if g == 0 {
                0.4
            } else {
                (0.35 - 0.02 * g as f64).max(0.1)
            };
            sketch.color(color).stroke_width(width_mm * Unit::Mm);
            if let (true, Some(j)) = (self.primary_exterior, julia) {
                draw_julia_set(sketch, j, g);
                continue;
            }
            for &(p1, p2) in gen_leaves {
                if self.primary_exterior {
                    draw_exterior(sketch, p1, p2, self.hyperbolic_arcs);
                } else {
                    draw_leaf(sketch, p1, p2, self.hyperbolic_arcs);
                }
            }
        }

        // Mating second lamination
        if self.mating_mode && !self.cached_leaves2.is_empty() {
            let max_gen2 = self.cached_leaves2.len().saturating_sub(1);
            for (g, gen_leaves) in self.cached_leaves2.iter().enumerate() {
                if gen_leaves.is_empty() {
                    continue;
                }
                let color = leaf_color(g, max_gen2, self.generation_color, true);
                let width_mm = if g == 0 {
                    0.4
                } else {
                    (0.35 - 0.02 * g as f64).max(0.1)
                };
                sketch.color(color).stroke_width(width_mm * Unit::Mm);
                if let (true, Some(j)) = (self.mating_exterior, julia) {
                    draw_julia_set(sketch, j, n_primary + g);
                    continue;
                }
                for &(p1, p2) in gen_leaves {
                    if self.mating_exterior {
                        draw_leaf_exterior(sketch, p1, p2, self.hyperbolic_arcs);
                    } else {
                        draw_leaf(sketch, p1, p2, self.hyperbolic_arcs);
                    }
                }
            }
        }

        crop_to_margins(sketch, self.margin_x_cm, self.margin_y_cm);
        Ok(())
    }
}

fn main() -> Result {
    LaminationsSketch::runner()
        .with_page_size_options(PageSize::A5H)
        .with_layout_options(LayoutOptions::Off)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rabbit lamination mapped onto the rabbit Julia set at A4 scale. Prints stats and
    /// timing; writes an SVG to $LEAF_SVG if set.
    /// cargo test --release --bin laminations -- --ignored --nocapture
    #[test]
    #[ignore]
    fn rabbit_leaf_images() {
        let depth: usize = std::env::var("LEAF_DEPTH").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
        let hyperbolic = std::env::var("LEAF_CHORDS").is_err();
        // LEAF_MIS=num/den: Misiurewicz lamination; LEAF_C=re,im: parameter
        let gens = match std::env::var("LEAF_MIS") {
            Ok(m) => {
                let (n, d) = m.split_once('/').unwrap();
                build_misiurewicz_lamination(Rational64::new(n.parse().unwrap(), d.parse().unwrap()), depth).unwrap()
            }
            Err(_) => build_lamination(&find_alpha_portrait(1, 3).unwrap(), depth),
        };
        let angles = generations_to_angles(&gens);
        let c = std::env::var("LEAF_C")
            .ok()
            .map(|s| {
                let (a, b) = s.split_once(',').unwrap();
                (a.parse().unwrap(), b.parse().unwrap())
            })
            .unwrap_or((-0.1226, 0.7449));
        let mm_per_unit = 80.0; // J ≈ 2.6 units wide → ≈ 210 mm
        let cfg = LeafImageConfig {
            c,
            hyperbolic,
            end_tolerance: 0.05 / mm_per_unit,
            simplify_tolerance: 0.01 / mm_per_unit,
            samples_per_doubling: 64,
            max_passes: 16,
            phases: 8,
            simplify: std::env::var("LEAF_RAW").is_err(),
        };
        let t0 = std::time::Instant::now();
        let res = leaf_image::leaf_images(&angles, &cfg).unwrap();
        let st = &res.stats;
        eprintln!("depth {depth}: {:.2}s", t0.elapsed().as_secs_f64());
        eprintln!("{st:?}");
        eprintln!(
            "max sample error {:.2e} mm, max end gap {:.2e} mm, max junction {:.2e} mm",
            st.max_bound * mm_per_unit,
            st.max_end_gap * mm_per_unit,
            st.max_junction_gap * mm_per_unit
        );
        let mut lines: Vec<Vec<(f64, f64)>> =
            res.curves.iter().flatten().flatten().cloned().collect();
        let n_curves = lines.len();
        lines.extend(res.tails.iter().map(|t| t.1.clone()));
        let x = complex_dynamics::exray::find_crossings(&lines, 0.01);
        // Leaves sharing an endpoint angle share its ray tail, and leaves landing at the
        // same point meet there: only crossings away from all landing points count.
        let ends: Vec<(f64, f64)> = lines.iter().flat_map(|l| [l[0], *l.last().unwrap()]).collect();
        let near_end = |p: (f64, f64)| ends.iter().map(|e| (e.0 - p.0).hypot(e.1 - p.1)).fold(f64::INFINITY, f64::min);
        let mut far: Vec<f64> = x.iter().map(|c| near_end(c.2)).collect();
        far.sort_by(|a, b| b.total_cmp(a));
        eprintln!(
            "{} polylines, {} vertices, {} crossings; distance of crossings to the nearest landing point (mm): max {:.3e}, top 5 {:?}",
            lines.len(),
            lines.iter().map(|l| l.len()).sum::<usize>(),
            x.len(),
            far.first().copied().unwrap_or(0.0) * mm_per_unit,
            far.iter().take(5).map(|d| format!("{:.2e}", d * mm_per_unit)).collect::<Vec<_>>()
        );
        {
            // which leaves do the far crossings involve?
            let _ = n_curves;
            let mut owner: Vec<(usize, usize)> = Vec::new();
            for (si, set) in res.curves.iter().enumerate() {
                for (li, curve) in set.iter().enumerate() {
                    for _ in curve {
                        owner.push((si, li));
                    }
                }
            }
            let mut shown = 0;
            for c in &x {
                if near_end(c.2) * mm_per_unit > 1.0 && shown < 8 && c.0 < owner.len() && c.1 < owner.len() {
                    let (a, b) = (owner[c.0], owner[c.1]);
                    let la = angles[a.0][a.1];
                    let lb = angles[b.0][b.1];
                    eprintln!("crossing at {:?}: gen {} {}–{}  ×  gen {} {}–{}", c.2, a.0, la.0, la.1, b.0, lb.0, lb.1);
                    shown += 1;
                }
            }
        }
        if let Ok(path) = std::env::var("LEAF_SVG") {
            let mut svg = String::from("<svg xmlns='http://www.w3.org/2000/svg' viewBox='-1.6 -1.4 3.2 2.8' width='1600' height='1400'>\n");
            for l in &lines {
                svg.push_str("<polyline fill='none' stroke='black' stroke-width='0.0015' points='");
                for p in l {
                    svg.push_str(&format!("{:.6},{:.6} ", p.0, -p.1));
                }
                svg.push_str("'/>\n");
            }
            svg.push_str("</svg>\n");
            std::fs::write(path, svg).unwrap();
        }
        assert_eq!(st.uncertified_steps, 0);
        if !cfg.simplify {
            // raw certified polylines: curves only meet at joins and landing points
            assert!(far.first().copied().unwrap_or(0.0) < 1e-9, "genuine crossings");
        }
    }
}

#[cfg(test)]
mod preset_tests {
    use super::*;

    /// Julia-map settings survive a save/load round trip; old presets without them load.
    #[test]
    fn julia_params_round_trip() {
        let mut a = LaminationsSketch::default();
        a.julia_map = true;
        a.primary_exterior = true;
        a.hyperbolic_arcs = true;
        a.c_re = -0.1226;
        a.c_im = 0.7449;
        a.julia_tolerance_mm = 0.02;
        a.julia_simplify_mm = 0.005;
        let json = serde_json::to_string(&a.to_saved_params()).unwrap();
        let mut b = LaminationsSketch::default();
        b.from_saved_params(serde_json::from_str(&json).unwrap());
        assert!(b.julia_map && b.primary_exterior && b.hyperbolic_arcs && !b.mating_exterior);
        assert_eq!((b.c_re, b.c_im, b.julia_tolerance_mm, b.julia_simplify_mm), (-0.1226, 0.7449, 0.02, 0.005));

        let mut old = LaminationsSketch::default();
        old.c_re = 0.3;
        old.from_saved_params(serde_json::from_str(r#"{"p": 1, "q": 3, "depth": 10}"#).unwrap());
        assert_eq!((old.c_re, old.q, old.depth), (0.3, 3, 10));
    }
}
