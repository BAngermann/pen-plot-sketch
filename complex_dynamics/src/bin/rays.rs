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
use complex_dynamics::lift::{ANGLE_BITS, Angle, LiftedRay, RayTree, Search, refine_all, refine_widest};
use complex_dynamics::*;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Instant;
use vsvg::{Color, DocumentTrait, LayerTrait, PathTrait};
use whiskers::prelude::*;

/// Drawing convention: points are drawn as z·100 with `sketch.scale(scale/100)`, so one
/// z-unit is `scale` px (1 px = 1/96 in).
fn mm_per_unit(scale: f64) -> f64 {
    scale * 25.4 / 96.0
}

/// Points further than this from 0 (z-units) are not drawn.
const CLIP: f64 = 10.0;

/// c counts as outside M if its potential is above this. Below, the rays look as for the
/// nearby c ∈ M: a Misiurewicz point rounded to f64 has potentials like 2^-60.
const OUTSIDE_M: f64 = 1e-9;

/// Never trace deeper than this (log₂ of the potential).
const FLOOR_LOG2_POTENTIAL: f64 = -4000.0;

/// Cap on rays in adaptive refinement.
const MAX_RAYS: usize = 65536;

// ── Serialisable parameter snapshot ──────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone)]
struct SavedParams {
    /// Page size and orientation (the runner's setting; restored as an override)
    page_size: Option<PageSize>,
    scale: Option<f64>,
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
    bisect_all_gaps: Option<bool>,
    min_sep_mm: Option<f64>,
    max_coverage: Option<usize>,
    coverage_cell_mm: Option<f64>,
    coverage_stops_ray: Option<bool>,
    snap_to_level_sets: Option<bool>,
    line_width_mm: Option<f64>,
    snap_levels_per_halving: Option<f64>,
    snap_to_larger_level: Option<bool>,
    priority_angles: Option<String>,
    margin_x_cm: Option<f64>,
    margin_y_cm: Option<f64>,
    interior_denominator: Option<usize>,
    interior_symbolic: Option<bool>,
    interior_depth: Option<usize>,
    interior_min_size_mm: Option<f64>,
    interior_density_mode: Option<bool>,
    interior_max_gap_mm: Option<f64>,
    interior_bisect_all_gaps: Option<bool>,
    interior_min_sep_mm: Option<f64>,
    interior_priority_angles: Option<String>,
    interior_max_coverage: Option<usize>,
    interior_coverage_cell_mm: Option<f64>,
    interior_coverage_stops_ray: Option<bool>,
    interior_snap_to_level_sets: Option<bool>,
    interior_line_width_mm: Option<f64>,
    interior_snap_to_larger_level: Option<bool>,
    interior_level_spacing: Option<f64>,
    interior_draw_level_sets: Option<bool>,
    line_color: Option<Color>,
    line_opacity: Option<f64>,
    level_set_color: Option<Color>,
    level_set_opacity: Option<f64>,
    auto_orientation: Option<bool>,
    view: Option<View>,
    cmyk_presets: Option<String>,
}

/// Where the plane lies on the page (scale unchanged).
#[sketch_widget]
#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum View {
    /// 0 at the page centre
    #[default]
    Centred,
    /// The real axis on the bottom edge of the plotting area, 0 in its middle
    RealAxisAtBottom,
    /// 0 at the page centre, the real axis on the plotting area's diagonal, from the
    /// lower left to the upper right
    RealAxisOnDiagonal,
}

/// Inks of `cmyk_presets`: layer name and preview colour.
const INKS: [(&str, Color); 4] = [
    ("cyan", Color::new(0, 174, 239, 255)),
    ("magenta", Color::new(236, 0, 140, 255)),
    ("yellow", Color::new(255, 242, 0, 255)),
    ("black", Color::new(0, 0, 0, 255)),
];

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
    /// refine by bisecting all gaps in each pass
    bisect_all: bool,
    /// density mode culling (default = off outside density mode)
    cull: Cull,
    /// snapping levels per halving of the potential (0 unless snapping)
    snap_levels: f64,
    /// only part of the key in density mode (simplification happens during selection)
    density_simplify_units: f64,
    /// density mode: priority angles (a, b) = a/b, reduced, 0 ≤ a < b
    priority: Vec<(u64, u64)>,
}

// ── App struct ────────────────────────────────────────────────────────────────

#[sketch_app]
struct ExternalRaySketch {
    /// External rays at angles k/denominator (0 = no external rays)
    #[param(slider, min = 0, max = 2048)]
    denominator: usize,

    #[param(slider, min = -2.0, max = 1.5, step = 0.00000001)]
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

    /// Where the rays go if the 65 536 allowed do not suffice for `max_gap_mm`. Off: the
    /// widest gaps are bisected first, so J is covered evenly. On: every gap is bisected
    /// in each pass (the method up to December 2026), so the rays gather in the easily
    /// reached parts and leave light halos around branch points
    bisect_all_gaps: bool,

    /// Density mode: rays stop when closer than this (mm) to an already drawn ray (0 = never)
    #[param(slider, min = 0.0, max = 2.0)]
    min_sep_mm: f64,

    /// Density mode: coverage limit for light pens that need many layers. The page is
    /// rasterized into cells of `coverage_cell_mm`; a ray is not drawn through a cell
    /// that this many earlier rays already cross (0 = off)
    #[param(slider, min = 0, max = 64)]
    max_coverage: usize,

    /// Density mode: raster cell size (mm) of the coverage count
    #[param(slider, min = 0.05, max = 2.0)]
    coverage_cell_mm: f64,

    /// Density mode: at a full cell the rest of the ray, out to infinity, is skipped
    /// (else only the stretch through full cells, and the ray resumes beyond)
    coverage_stops_ray: bool,

    /// Pen line width (mm) of the external rays: in density mode gaps narrower than two
    /// widths are bridged and pieces shorter than two widths dropped; also the drawn
    /// stroke width
    #[param(slider, min = 0.0, max = 2.0)]
    line_width_mm: f64,

    /// Density mode: cut ends of rays move onto equipotentials (`snap_levels_per_halving`
    /// of them per halving of the potential), so the ends trace out level sets
    snap_to_level_sets: bool,

    /// Density mode: snapping levels per halving of the potential. They are spaced
    /// evenly in log potential: far from J they are far apart. The drawn level sets
    /// coincide with them for level_set_spacing = samples_per_doubling / this.
    #[param(slider, min = 1.0, max = 1024.0)]
    snap_levels_per_halving: f64,

    /// Snap to the next level set of larger potential (the line gets longer) instead
    /// of smaller potential (shorter)
    snap_to_larger_level: bool,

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

    /// Like `bisect_all_gaps`, for the interior rays
    interior_bisect_all_gaps: bool,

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

    /// Interior density mode: coverage limit (rays per raster cell, 0 = off)
    #[param(slider, min = 0, max = 64)]
    interior_max_coverage: usize,

    /// Interior density mode: raster cell size (mm) of the coverage count
    #[param(slider, min = 0.05, max = 2.0)]
    interior_coverage_cell_mm: f64,

    /// Interior density mode: at a full cell the rest of the ray, in to the centre, is
    /// skipped (else only the stretch through full cells)
    interior_coverage_stops_ray: bool,

    /// Pen line width (mm) of the interior rays (see `line_width_mm`)
    #[param(slider, min = 0.0, max = 2.0)]
    interior_line_width_mm: f64,

    /// Interior density mode: cut ends move onto the interior level sets
    interior_snap_to_level_sets: bool,

    /// Snap to the next interior level set of larger level, i.e. nearer J (the line
    /// gets shorter), instead of nearer the centre (longer)
    interior_snap_to_larger_level: bool,

    /// Interior level sets |φ| = const (for snapping and drawing): hyperbolic distance
    /// between them, from the centre (|φ| = tanh(k·spacing/2)). Like equipotentials they
    /// crowd towards J
    #[param(slider, min = 0.05, max = 8.0)]
    interior_level_spacing: f64,

    /// Draw the interior level sets through all interior rays (dark blue)
    interior_draw_level_sets: bool,

    /// Draw every n-th sample level as a level set
    #[param(slider, min = 1, max = 400)]
    level_set_spacing: usize,

    #[param(slider, min = 1, max = 256)]
    level_set_refinement: usize,

    adaptive_refinement: bool,

    #[param(slider, min = 0.001, max = 0.5)]
    adaptive_threshold: f64,

    /// Colour of the external and interior rays (opacity: `line_opacity`)
    line_color: Color,

    /// Opacity of the rays. Overlapping lines add up, like layers of a light pen
    #[param(slider, min = 0.0, max = 1.0)]
    line_opacity: f64,

    /// Colour of the external and interior level sets (opacity: `level_set_opacity`)
    level_set_color: Color,

    /// Opacity of the level sets
    #[param(slider, min = 0.0, max = 1.0)]
    level_set_opacity: f64,

    /// Turn the page to portrait or landscape to match the bounding box of J
    auto_orientation: bool,

    /// Position of the plane on the page
    view: View,

    /// Four presets "cyan, magenta, yellow, black" ("-" leaves an ink out). Only their c,
    /// denominator and priority angles are used; each is drawn with all other settings
    /// from here, in its ink on its own layer. Empty: one drawing for c in `line_color`
    cmyk_presets: String,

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
    cached_select_key: Option<(Cull, u64, Vec<(u64, u64)>, u64)>,
    /// Interior Riemann-map rays
    #[skip]
    #[serde(skip)]
    cached_interior: InteriorCache,
    /// Page size restored from a preset. The runner owns the page size and the app
    /// cannot change its setting, so the preset's size replaces the runner's in every
    /// update until the runner's page size is changed.
    #[skip]
    #[serde(skip)]
    page_override: Option<PageSize>,
    /// The runner's page size when the override was set
    #[skip]
    #[serde(skip)]
    runner_page_at_load: Option<PageSize>,
    /// The page size of the current drawing (what a preset saves)
    #[skip]
    #[serde(skip)]
    page_size_now: Option<PageSize>,
    /// (c, bounding box of J), for `auto_orientation`
    #[skip]
    #[serde(skip)]
    cached_bbox: Option<((f64, f64), (f64, f64, f64, f64))>,
    /// Per ink: its settings (JSON) and its paths in drawing units (z·100)
    #[skip]
    #[serde(skip)]
    cached_inks: [Option<(String, Vec<vsvg::Path>)>; 4],
    /// Draw in drawing units: no page, no view, no crop (for `cached_inks`)
    #[skip]
    #[serde(skip)]
    unplaced: bool,
    /// Why the last CMYK drawing is incomplete
    #[skip]
    #[serde(skip)]
    ink_error: Option<String>,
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
            bisect_all_gaps: false,
            min_sep_mm: 0.25,
            max_coverage: 0,
            coverage_cell_mm: 0.5,
            coverage_stops_ray: true,
            snap_to_level_sets: false,
            line_width_mm: 0.3,
            snap_levels_per_halving: 64.0,
            snap_to_larger_level: true,
            priority_angles: String::new(),
            draw_level_sets: false,
            only_closest_level_set: false,
            interior_denominator: 0,
            interior_symbolic: false,
            interior_depth: 3,
            interior_min_size_mm: 2.0,
            interior_density_mode: false,
            interior_max_gap_mm: 0.5,
            interior_bisect_all_gaps: false,
            interior_min_sep_mm: 0.25,
            interior_priority_angles: String::new(),
            interior_max_coverage: 0,
            interior_coverage_cell_mm: 0.5,
            interior_coverage_stops_ray: true,
            interior_snap_to_level_sets: false,
            interior_line_width_mm: 0.3,
            interior_snap_to_larger_level: false,
            interior_level_spacing: 1.0,
            interior_draw_level_sets: false,
            level_set_spacing: 64,
            level_set_refinement: 4,
            adaptive_refinement: false,
            adaptive_threshold: 0.05,
            line_color: Color::DARK_GREEN,
            line_opacity: 1.0,
            level_set_color: Color::DARK_BLUE,
            level_set_opacity: 1.0,
            auto_orientation: false,
            view: View::Centred,
            cmyk_presets: String::new(),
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
            page_override: None,
            runner_page_at_load: None,
            page_size_now: None,
            cached_bbox: None,
            cached_inks: Default::default(),
            unplaced: false,
            ink_error: None,
        }
    }
}

// ── Preset helpers ────────────────────────────────────────────────────────────

impl ExternalRaySketch {
    fn to_saved_params(&self) -> SavedParams {
        SavedParams {
            page_size: self.page_size_now,
            scale: Some(self.scale),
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
            bisect_all_gaps: Some(self.bisect_all_gaps),
            min_sep_mm: Some(self.min_sep_mm),
            max_coverage: Some(self.max_coverage),
            coverage_cell_mm: Some(self.coverage_cell_mm),
            coverage_stops_ray: Some(self.coverage_stops_ray),
            snap_to_level_sets: Some(self.snap_to_level_sets),
            line_width_mm: Some(self.line_width_mm),
            snap_levels_per_halving: Some(self.snap_levels_per_halving),
            snap_to_larger_level: Some(self.snap_to_larger_level),
            priority_angles: Some(self.priority_angles.clone()),
            margin_x_cm: Some(self.margin_x_cm),
            margin_y_cm: Some(self.margin_y_cm),
            interior_denominator: Some(self.interior_denominator),
            interior_symbolic: Some(self.interior_symbolic),
            interior_depth: Some(self.interior_depth),
            interior_min_size_mm: Some(self.interior_min_size_mm),
            interior_density_mode: Some(self.interior_density_mode),
            interior_max_gap_mm: Some(self.interior_max_gap_mm),
            interior_bisect_all_gaps: Some(self.interior_bisect_all_gaps),
            interior_min_sep_mm: Some(self.interior_min_sep_mm),
            interior_priority_angles: Some(self.interior_priority_angles.clone()),
            interior_max_coverage: Some(self.interior_max_coverage),
            interior_coverage_cell_mm: Some(self.interior_coverage_cell_mm),
            interior_coverage_stops_ray: Some(self.interior_coverage_stops_ray),
            interior_snap_to_level_sets: Some(self.interior_snap_to_level_sets),
            interior_line_width_mm: Some(self.interior_line_width_mm),
            interior_snap_to_larger_level: Some(self.interior_snap_to_larger_level),
            interior_level_spacing: Some(self.interior_level_spacing),
            interior_draw_level_sets: Some(self.interior_draw_level_sets),
            line_color: Some(self.line_color),
            line_opacity: Some(self.line_opacity),
            level_set_color: Some(self.level_set_color),
            level_set_opacity: Some(self.level_set_opacity),
            auto_orientation: Some(self.auto_orientation),
            view: Some(self.view),
            cmyk_presets: Some(self.cmyk_presets.clone()),
        }
    }

    fn from_saved_params(&mut self, saved: SavedParams) {
        if let Some(v) = saved.page_size { self.page_override = Some(v); }
        if let Some(v) = saved.scale { self.scale = v; }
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
        if let Some(v) = saved.bisect_all_gaps { self.bisect_all_gaps = v; }
        if let Some(v) = saved.min_sep_mm { self.min_sep_mm = v; }
        if let Some(v) = saved.max_coverage { self.max_coverage = v; }
        if let Some(v) = saved.coverage_cell_mm { self.coverage_cell_mm = v; }
        if let Some(v) = saved.coverage_stops_ray { self.coverage_stops_ray = v; }
        if let Some(v) = saved.snap_to_level_sets { self.snap_to_level_sets = v; }
        if let Some(v) = saved.line_width_mm { self.line_width_mm = v; }
        if let Some(v) = saved.snap_levels_per_halving { self.snap_levels_per_halving = v; }
        if let Some(v) = saved.snap_to_larger_level { self.snap_to_larger_level = v; }
        if let Some(v) = saved.priority_angles { self.priority_angles = v; }
        if let Some(v) = saved.margin_x_cm { self.margin_x_cm = v; }
        if let Some(v) = saved.margin_y_cm { self.margin_y_cm = v; }
        if let Some(v) = saved.interior_denominator { self.interior_denominator = v; }
        if let Some(v) = saved.interior_symbolic { self.interior_symbolic = v; }
        if let Some(v) = saved.interior_depth { self.interior_depth = v; }
        if let Some(v) = saved.interior_min_size_mm { self.interior_min_size_mm = v; }
        if let Some(v) = saved.interior_density_mode { self.interior_density_mode = v; }
        if let Some(v) = saved.interior_max_gap_mm { self.interior_max_gap_mm = v; }
        if let Some(v) = saved.interior_bisect_all_gaps { self.interior_bisect_all_gaps = v; }
        if let Some(v) = saved.interior_min_sep_mm { self.interior_min_sep_mm = v; }
        if let Some(v) = saved.interior_priority_angles { self.interior_priority_angles = v; }
        if let Some(v) = saved.interior_max_coverage { self.interior_max_coverage = v; }
        if let Some(v) = saved.interior_coverage_cell_mm { self.interior_coverage_cell_mm = v; }
        if let Some(v) = saved.interior_coverage_stops_ray { self.interior_coverage_stops_ray = v; }
        if let Some(v) = saved.interior_snap_to_level_sets { self.interior_snap_to_level_sets = v; }
        if let Some(v) = saved.interior_line_width_mm { self.interior_line_width_mm = v; }
        if let Some(v) = saved.interior_snap_to_larger_level { self.interior_snap_to_larger_level = v; }
        if let Some(v) = saved.interior_level_spacing { self.interior_level_spacing = v; }
        if let Some(v) = saved.interior_draw_level_sets { self.interior_draw_level_sets = v; }
        if let Some(v) = saved.line_color { self.line_color = v; }
        if let Some(v) = saved.line_opacity { self.line_opacity = v; }
        if let Some(v) = saved.level_set_color { self.level_set_color = v; }
        if let Some(v) = saved.level_set_opacity { self.level_set_opacity = v; }
        if let Some(v) = saved.auto_orientation { self.auto_orientation = v; }
        if let Some(v) = saved.view { self.view = v; }
        if let Some(v) = saved.cmyk_presets { self.cmyk_presets = v; }
    }

    fn write_preset(&self, name: &str) -> anyhow::Result<()> {
        save_preset("rays", name, &self.to_saved_params())
    }

    fn read_preset(&mut self, name: &str) -> anyhow::Result<()> {
        let saved: SavedParams = load_preset("rays", name)?;
        self.from_saved_params(saved);
        Ok(())
    }

    /// Transform from drawing units (z·100) to the page: scale and `view`.
    fn place(&self, sketch: &mut Sketch) {
        if self.unplaced {
            return;
        }
        let (w, h) = (sketch.width(), sketch.height());
        let (x0, y0, x1, y1) = plotting_area(sketch, self.margin_x_cm, self.margin_y_cm);
        match self.view {
            View::Centred => origin_at_page_centre(sketch),
            View::RealAxisAtBottom => {
                sketch.translate(w / 2.0, y1);
            }
            View::RealAxisOnDiagonal => {
                // y points down on the page
                sketch.translate(w / 2.0, h / 2.0).rotate(-(y1 - y0).atan2(x1 - x0));
            }
        }
        sketch.scale(self.scale / 100.0);
    }

    fn crop(&self, sketch: &mut Sketch) {
        if !self.unplaced {
            crop_to_margins(sketch, self.margin_x_cm, self.margin_y_cm);
        }
    }

    /// Draw the four presets of `cmyk_presets`, each in its ink on its layer (1–4).
    fn draw_inks(&mut self, sketch: &mut Sketch, ctx: &mut Context) -> anyhow::Result<()> {
        let names: Vec<String> = self.cmyk_presets.split(',').map(|n| n.trim().to_string()).collect();
        anyhow::ensure!(names.len() == INKS.len(), "cmyk_presets: expected four presets, got {}", names.len());
        self.place(sketch);
        for (k, (name, (ink, color))) in names.iter().zip(INKS).enumerate() {
            if name == "-" {
                continue;
            }
            let point: SavedParams = load_preset("rays", name).map_err(|e| anyhow::anyhow!("preset {name}: {e}"))?;
            ctx.inspect(ink, format!("{name}, c = {} {:+}i", point.c_real.unwrap_or(0.0), point.c_imaginary.unwrap_or(0.0)));
            let settings = SavedParams {
                c_real: point.c_real,
                c_imaginary: point.c_imaginary,
                denominator: point.denominator,
                priority_angles: point.priority_angles,
                line_color: Some(color),
                level_set_color: Some(color),
                // not used by an unplaced drawing
                page_size: None,
                margin_x_cm: None,
                margin_y_cm: None,
                auto_orientation: None,
                view: None,
                cmyk_presets: None,
                ..self.to_saved_params()
            };
            let key = serde_json::to_string(&settings)?;
            if self.cached_inks[k].as_ref().is_none_or(|(k0, _)| *k0 != key) {
                // the rays take gigabytes: only the drawn paths are kept
                let mut app = ExternalRaySketch { unplaced: true, ..Default::default() };
                app.from_saved_params(settings);
                let mut doc = run_headless(&mut app)?.into_document();
                let paths = std::mem::take(&mut doc.layers).into_values().flat_map(|l| l.paths).collect();
                self.cached_inks[k] = Some((key, paths));
            }
            let layer = k + 1;
            sketch.set_layer(layer);
            sketch.document_mut().get_mut(layer).metadata_mut().name = Some(ink.into());
            for p in &self.cached_inks[k].as_ref().unwrap().1 {
                sketch.color(p.metadata().color).stroke_width(p.metadata().stroke_width).add_path(p.data.clone());
            }
        }
        self.crop(sketch);
        sketch.document_mut().layers.retain(|_, l| !l.paths.is_empty());
        Ok(())
    }

    /// External (unless denominator = 0), then interior rays, each at its line width.
    fn draw_rays(&self, sketch: &mut Sketch) {
        let none = Vec::new();
        let external = if self.denominator == 0 { &none } else { &self.cached_polylines };
        for (polys, w) in [
            (external, self.line_width_mm),
            (&self.cached_interior.polylines, self.interior_line_width_mm),
        ] {
            sketch.color(with_opacity(self.line_color, self.line_opacity)).stroke_width(w.max(0.05) * Unit::Mm);
            for poly in polys.iter().filter(|p| p.len() >= 2) {
                sketch.polyline(poly.clone(), false);
            }
        }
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
            bisect_all: dm && self.interior_bisect_all_gaps,
            cull: if dm {
                Cull {
                    min_sep: self.interior_min_sep_mm / mpu,
                    max_cov: self.interior_max_coverage as u32,
                    cell: self.interior_coverage_cell_mm / mpu,
                    cov_stop: self.interior_coverage_stops_ray,
                    // walked from J inward: a larger level (nearer J) shortens the line
                    snap: self.interior_snap_to_level_sets.then_some(!self.interior_snap_to_larger_level),
                    line_width: self.interior_line_width_mm / mpu,
                }
            } else {
                Cull::default()
            },
            level_spacing: self.interior_level_spacing.max(0.01),
            draw_levels: self.interior_draw_level_sets,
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
            bisect_all: self.bisect_all_gaps && (self.density_mode || self.adaptive_refinement),
            cull: if self.density_mode {
                let mpu = mm_per_unit(self.scale);
                Cull {
                    min_sep: self.min_sep_mm / mpu,
                    max_cov: self.max_coverage as u32,
                    cell: self.coverage_cell_mm / mpu,
                    cov_stop: self.coverage_stops_ray,
                    snap: self.snap_to_level_sets.then_some(self.snap_to_larger_level),
                    line_width: self.line_width_mm / mpu,
                }
            } else {
                Cull::default()
            },
            snap_levels: if self.density_mode && self.snap_to_level_sets { self.snap_levels_per_halving } else { 0.0 },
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
    let (d, nums, _) = refine_angles(p, cfg, MAX_RAYS);
    let step = d / den;
    let base = nums.iter().enumerate().filter(|(_, n)| *n % step == 0).map(|(i, _)| i).collect();
    (d, nums, base)
}

/// Adaptive angles for tracing by levels: starting from k/denominator, bisect the angle
/// gaps whose ray ends are further apart than `adaptive_threshold`, widest first
/// ([`refine_widest`]) or all in each pass ([`refine_all`]), up to `max_rays` rays and a resolution of 2^-52.
/// Returns (D, nums, largest remaining gap in z-units).
fn refine_angles(p: &RayParams, cfg: &RayConfig, max_rays: usize) -> (u64, Vec<u64>, f64) {
    let (odd, base) = base_angles(p.denominator);
    let bits = (0..52).take_while(|&b| (odd as u128) << b < 1u128 << 52).last().unwrap_or(0);
    let d = odd << bits;
    // Ray ends in f64 at a fixed depth; only the final set is traced to tolerance. A ray
    // at angle distance 2^-m from another separates from it at potential ~2^-m, so the
    // depth has to follow the angle resolution.
    let mut ends_of = |angles: &[Angle]| -> Vec<(f64, f64)> {
        let finest = angles.iter().map(|a| a.bits()).max().unwrap_or(0);
        let depth = (odd as f64).log2() + finest as f64 + 12.0;
        // `refine_all` keeps the fixed depth it always had: rays that land slowly end
        // short of J there, which decides where it refines
        let depth = if p.bisect_all { 40.0 } else { depth.max(40.0) };
        let pass_cfg = RayConfig { min_log2_potential: -depth, ..cfg.clone() };
        let nums: Vec<u64> = angles.iter().map(|a| a.numerator(bits)).collect();
        let mut out = Vec::with_capacity(nums.len());
        for chunk in nums.chunks(8192) {
            out.extend(exray::trace_rays::<f64>(p.c, d, chunk, &Keep::default(), &pass_cfg).rays.iter().map(|r| r.end));
        }
        out
    };
    let refine = if p.bisect_all { refine_all } else { refine_widest };
    let (angles, widest) = refine(base, odd, p.adaptive_threshold, max_rays, bits, &mut ends_of);
    // coarsest common denominator that still is a multiple of `denominator`
    let den = p.denominator as u64;
    let bits = angles.iter().map(|a| a.bits()).max().unwrap_or(0).max(den.trailing_zeros());
    println!(
        "adaptive refinement: {} rays, denominator {odd}·2^{bits}, widest gap {:.2}× the requested one",
        angles.len(), widest / p.adaptive_threshold
    );
    (odd << bits, angles.iter().map(|a| a.numerator(bits)).collect(), widest)
}

/// The angles k/den and the odd part of den.
fn base_angles(den: usize) -> (u64, Vec<Angle>) {
    let den = den as u64;
    let s = den.trailing_zeros();
    (den >> s, (0..den).map(|n| Angle::new(n, s)).collect())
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

// ── Culling (density modes) ───────────────────────────────────────────────────

/// How rays are thinned in density mode (lengths in z-units). Rays are processed in
/// priority order and walked from J outward (external) or inward (interior).
#[derive(Clone, PartialEq, Default, Debug)]
struct Cull {
    /// a ray stops where it comes within this of an accepted ray (0 = off)
    min_sep: f64,
    /// coverage limit: at most this many rays cross one raster cell (0 = off)
    max_cov: u32,
    /// raster cell size of the coverage count
    cell: f64,
    /// a saturated cell ends the ray; else only the saturated stretch is skipped
    cov_stop: bool,
    /// cut points move to a level set: Some(true) the next one in the walking direction
    /// (a ray's outer end gets longer), Some(false) the previous one. Starts after a
    /// skipped stretch move the same way, so gaps keep their length.
    snap: Option<bool>,
    /// pen line width: gaps narrower than two widths are bridged, then pieces shorter
    /// than two widths are dropped (0 = neither)
    line_width: f64,
}

impl Cull {
    fn active(&self) -> bool {
        self.min_sep > 0.0 || (self.max_cov > 0 && self.cell > 0.0)
    }
}

#[derive(Default, Debug, Clone, Copy)]
struct CullStats {
    full: usize,
    cut: usize,
    dropped: usize,
    /// drawn pieces (more than the drawn rays when saturated stretches are skipped)
    pieces: usize,
    /// the same for priority rays
    p_full: usize,
    p_cut: usize,
    p_drop: usize,
}

impl CullStats {
    fn line(&self) -> String {
        let drawn = self.full + self.cut;
        let extra = if self.pieces > drawn { format!(" ({} pieces)", self.pieces) } else { String::new() };
        format!("{} drawn in full, {} cut{extra}, {} dropped", self.full, self.cut, self.dropped)
    }
    fn prio_line(&self) -> String {
        format!("{} in full, {} cut, {} dropped", self.p_full, self.p_cut, self.p_drop)
    }
}

/// Cumulative arc length along a polyline.
fn arclength(pts: &[(f64, f64)]) -> Vec<f64> {
    let mut cum = Vec::with_capacity(pts.len());
    let mut s = 0.0;
    for (k, p) in pts.iter().enumerate() {
        if k > 0 {
            s += (p.0 - pts[k - 1].0).hypot(p.1 - pts[k - 1].1);
        }
        cum.push(s);
    }
    cum
}

/// The part of a polyline between arc lengths a ≤ b.
fn sub_polyline(pts: &[(f64, f64)], cum: &[f64], a: f64, b: f64) -> Vec<(f64, f64)> {
    let at = |s: f64| -> (f64, f64) {
        let i = cum.partition_point(|&c| c <= s).clamp(1, pts.len() - 1);
        let (p, q) = (pts[i - 1], pts[i]);
        let len = cum[i] - cum[i - 1];
        let t = if len > 0.0 { ((s - cum[i - 1]) / len).clamp(0.0, 1.0) } else { 0.0 };
        (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1))
    };
    let mut out = vec![at(a)];
    out.extend(pts.iter().zip(cum).filter(|(_, c)| **c > a && **c < b).map(|(p, _)| *p));
    out.push(at(b));
    out
}

/// Where a parameter that is monotone along a polyline crosses a grid of levels.
/// `seg(a, b)` lists the levels (id, t ∈ [0, 1]) crossed between parameter values a and
/// b of consecutive points. Returns (level id, arc length, point), in polyline order,
/// each level once.
fn level_crossings(
    pts: &[(f64, f64)],
    cum: &[f64],
    param: &[f64],
    seg: &dyn Fn(f64, f64) -> Vec<(i64, f64)>,
) -> Vec<(i64, f64, (f64, f64))> {
    let mut out: Vec<(i64, f64, (f64, f64))> = Vec::new();
    for k in 0..pts.len().saturating_sub(1).min(param.len().saturating_sub(1)) {
        let mut hits = seg(param[k], param[k + 1]);
        hits.sort_by(|x, y| x.1.total_cmp(&y.1));
        for (id, t) in hits {
            if out.last().is_some_and(|l| l.0 == id) {
                continue;
            }
            let (p, q) = (pts[k], pts[k + 1]);
            out.push((id, cum[k] + t * (cum[k + 1] - cum[k]), (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1))));
        }
    }
    out
}

/// External levels: log₂ of the potential on the grid j/n (n levels per halving),
/// interpolated linearly in log₂ potential.
fn external_levels(n: f64) -> impl Fn(f64, f64) -> Vec<(i64, f64)> {
    move |a: f64, b: f64| {
        let (lo, hi) = (a.min(b) * n, a.max(b) * n);
        if !(hi > lo) {
            return Vec::new();
        }
        (lo.ceil() as i64..=hi.floor() as i64).map(|j| (j, (j as f64 / n - a) / (b - a))).collect()
    }
}

/// Interior levels: hyperbolic distance h from the centre on the grid j·step,
/// interpolated linearly in |φ| = tanh(h/2) near the centre (where z is nearly linear
/// in φ) and in h further out (where the samples are dense).
fn interior_levels(step: f64) -> impl Fn(f64, f64) -> Vec<(i64, f64)> {
    move |a: f64, b: f64| {
        let (lo, hi) = (a.min(b) / step, a.max(b) / step);
        if !(hi > lo) {
            return Vec::new();
        }
        let near = a.max(b) <= 2.0;
        let f = |h: f64| if near { (0.5 * h).tanh() } else { h };
        (lo.ceil() as i64..=hi.floor() as i64).map(|j| (j, (f(j as f64 * step) - f(a)) / (f(b) - f(a)))).collect()
    }
}

/// The walk's samples along a polyline: every vertex segment split into ⌈len/step⌉
/// equal parts; `f(arc length, point)` returns false to stop.
fn for_samples(pts: &[(f64, f64)], cum: &[f64], step: f64, f: &mut dyn FnMut(f64, (f64, f64)) -> bool) {
    for k in 0..pts.len() {
        let (p, q) = if k == 0 { (pts[0], pts[0]) } else { (pts[k - 1], pts[k]) };
        let d = (q.0 - p.0).hypot(q.1 - p.1);
        let n = if k == 0 { 1 } else { (d / step).ceil().max(1.0) as usize };
        for m in 1..=n {
            let t = m as f64 / n as f64;
            let x = (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1));
            let s = if k == 0 { 0.0 } else { cum[k - 1] + t * (cum[k] - cum[k - 1]) };
            if !f(s, x) {
                return;
            }
        }
    }
}

/// Rays accepted so far: the min-sep occupancy and the coverage raster.
struct Culler {
    cull: Cull,
    occ: Occupancy,
    cov: HashMap<(i64, i64), u32>,
    /// walking step
    step: f64,
    stats: CullStats,
}

impl Culler {
    fn new(cull: &Cull) -> Self {
        let mut step = f64::INFINITY;
        if cull.min_sep > 0.0 {
            step = step.min(0.5 * cull.min_sep);
        }
        if cull.max_cov > 0 && cull.cell > 0.0 {
            step = step.min(0.5 * cull.cell);
        }
        Culler {
            cull: cull.clone(),
            occ: Occupancy { cell: if cull.min_sep > 0.0 { cull.min_sep } else { 1.0 }, grid: HashMap::new() },
            cov: HashMap::new(),
            step,
            stats: CullStats::default(),
        }
    }

    fn cov_key(&self, q: (f64, f64)) -> (i64, i64) {
        ((q.0 / self.cull.cell).floor() as i64, (q.1 / self.cull.cell).floor() as i64)
    }

    fn saturated(&self, q: (f64, f64)) -> bool {
        self.cull.max_cov > 0 && self.cov.get(&self.cov_key(q)).is_some_and(|&n| n >= self.cull.max_cov)
    }

    /// Cull one ray: `pts` from J outward, `cum` its arc length, `levels` the ascending
    /// arc-length positions of the snapping level sets on it. `ignore(o)`: ray o lands
    /// with this one and never blocks it. Returns the drawn pieces (from J outward).
    fn ray(
        &mut self,
        pts: &[(f64, f64)],
        cum: &[f64],
        levels: &[f64],
        id: u32,
        ignore: &dyn Fn(u32) -> bool,
        prio: bool,
    ) -> Vec<Vec<(f64, f64)>> {
        let c = self.cull.clone();
        let mut pieces: Vec<(f64, f64)> = Vec::new();
        if pts.len() >= 2 {
            let total = *cum.last().unwrap();
            let mut open: Option<f64> = None;
            let mut last_ok = 0.0;
            let mut stopped = false;
            {
                let (occ, cov_ok) = (&self.occ, |x: (f64, f64)| !self.saturated(x));
                for_samples(pts, cum, self.step, &mut |s, x| {
                    if c.min_sep > 0.0 && occ.conflict(x, id, ignore) {
                        // as close as min_sep allows
                        if let Some(a) = open.take() {
                            pieces.push((a, s));
                        }
                        stopped = true;
                        return false;
                    }
                    if !cov_ok(x) {
                        // end before the full cell
                        if let Some(a) = open.take() {
                            pieces.push((a, last_ok));
                        }
                        if c.cov_stop {
                            stopped = true;
                            return false;
                        }
                    } else {
                        if open.is_none() {
                            open = Some(s);
                        }
                        last_ok = s;
                    }
                    true
                });
            }
            if !stopped {
                if let Some(a) = open {
                    pieces.push((a, total));
                }
            }
            // keep short strokes few: continue across gaps narrower than two line widths,
            // then drop pieces shorter than two line widths
            if c.line_width > 0.0 {
                let w2 = 2.0 * c.line_width;
                let mut merged: Vec<(f64, f64)> = Vec::new();
                for (a, b) in pieces {
                    match merged.last_mut() {
                        Some(last) if a - last.1 < w2 => last.1 = b,
                        _ => merged.push((a, b)),
                    }
                }
                merged.retain(|(a, b)| b - a >= w2);
                pieces = merged;
            }
            // snap every cut point (ends, and starts after a skipped stretch) to the next
            // level set in the chosen direction
            if let (Some(extend), false) = (c.snap, levels.is_empty()) {
                let eps = 1e-12 * (1.0 + total);
                let next = |s: f64| levels.iter().copied().find(|&l| l >= s - eps);
                let prev = |s: f64| levels.iter().rev().copied().find(|&l| l <= s + eps);
                pieces = pieces
                    .into_iter()
                    .filter_map(|(a, b)| {
                        let b = if b < total - eps {
                            if extend { next(b).unwrap_or(total) } else { prev(b)? }
                        } else {
                            b
                        };
                        let a = if a > eps {
                            if extend { next(a).unwrap_or(a) } else { prev(a).unwrap_or(0.0) }
                        } else {
                            a
                        };
                        (a < b).then_some((a, b))
                    })
                    .collect();
                // pieces snapped onto the same level may touch
                let mut merged: Vec<(f64, f64)> = Vec::new();
                for (a, b) in pieces {
                    match merged.last_mut() {
                        Some(last) if a <= last.1 => last.1 = last.1.max(b),
                        _ => merged.push((a, b)),
                    }
                }
                pieces = merged;
            }
            // drop stubs
            let min_len = (2.0 * c.min_sep).max(2.0 * c.line_width);
            pieces.retain(|(a, b)| b - a >= min_len && b > a);
            let full = pieces.len() == 1 && pieces[0].0 <= 0.0 && pieces[0].1 >= total;
            if pieces.is_empty() {
                self.stats.dropped += 1;
                self.stats.p_drop += prio as usize;
            } else if full {
                self.stats.full += 1;
                self.stats.p_full += prio as usize;
            } else {
                self.stats.cut += 1;
                self.stats.p_cut += prio as usize;
            }
        } else {
            self.stats.dropped += 1;
            self.stats.p_drop += prio as usize;
        }
        self.stats.pieces += pieces.len();
        // register
        let polys: Vec<Vec<(f64, f64)>> = pieces.iter().map(|&(a, b)| sub_polyline(pts, cum, a, b)).collect();
        let mut cells: Vec<(i64, i64)> = Vec::new();
        for poly in &polys {
            if c.min_sep > 0.0 {
                occupy(&mut self.occ, poly, id, 0.5 * c.min_sep);
            }
            if c.max_cov > 0 {
                // the snapped end points (the rest comes from the walk's samples)
                cells.push(self.cov_key(poly[0]));
                cells.push(self.cov_key(*poly.last().unwrap()));
            }
        }
        if c.max_cov > 0 && !pieces.is_empty() {
            // the cells of the walk's own samples inside the drawn pieces: exactly the
            // cells the walk checked
            let mut pi = 0;
            for_samples(pts, cum, self.step, &mut |s, x| {
                while pi < pieces.len() && s > pieces[pi].1 {
                    pi += 1;
                }
                if pi == pieces.len() {
                    return false;
                }
                if s >= pieces[pi].0 {
                    cells.push(self.cov_key(x));
                }
                true
            });
        }
        cells.sort_unstable();
        cells.dedup();
        for k in cells {
            *self.cov.entry(k).or_insert(0) += 1;
        }
        polys
    }
}

/// Density-mode cache. Rays are kept in a [`RayTree`], which computes them by lifting
/// and is reused across denominators with the same odd part and across `max_gap`
/// settings. It is started afresh if it was computed less accurately than now requested:
/// lower S, f64 where double-double is asked, or a larger end tolerance. The candidate
/// set, the selection and the level sets are derived from it and have their own (cheap)
/// keys.
///
/// Where lifting is not possible (c ∉ M: rays may be cut at precritical points), the
/// tree is filled with rays traced by levels, at angles up to a resolution of 2^-52.
#[derive(Default)]
struct DensityCache {
    c: Option<(f64, f64)>,
    odd: u64,
    tree: Option<RayTree>,
    /// (S, double-double, end tolerance) of the tree
    accuracy: (usize, bool, f64),
    /// rays are traced by levels, not lifted
    by_levels: bool,
    /// by levels only: rays cut at a precritical point; any uncertified steps
    cut: std::collections::HashSet<Angle>,
    uncertified: bool,
    /// candidate angles for (denominator, max_gap, bisect_all). S and precision only move ray ends
    /// by ~1e-13, far below any max_gap, so they are not part of the key.
    angles_key: Option<(usize, u64, bool)>,
    angles: Vec<Angle>,
    widest: f64,
    /// level sets for this spacing of the current candidates
    levels_key: Option<usize>,
    levels: Vec<Vec<Option<(f64, f64)>>>,
    /// candidates computed in the last update (0 = all reused)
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
    fn ray(&self, i: usize) -> Option<&LiftedRay> {
        self.tree.as_ref()?.rays.get(&self.angles[i])
    }

    /// Bring the cache up to date for `p`. Returns true if the candidate set or any
    /// candidate ray changed.
    fn update(&mut self, p: &RayParams, want_levels: bool) -> bool {
        let t = Instant::now();
        let mut changed = false;
        self.traced_last = 0;
        let (odd, base) = base_angles(p.denominator);
        if self.c != Some(p.c) || self.odd != odd {
            *self = DensityCache { c: Some(p.c), odd, ..Default::default() };
        }
        let cfg = RayConfig {
            samples_per_doubling: p.samples_per_doubling,
            min_log2_potential: -40.0,
            floor_log2_potential: FLOOR_LOG2_POTENTIAL,
            ..Default::default()
        };
        let tol = p.end_tolerance_units;
        let (s, dd, tol_now) = self.accuracy;
        if self.tree.is_none() || s < p.samples_per_doubling || (p.double_double && !dd) || tol < tol_now {
            let mut tree = RayTree::new(p.c, odd, &cfg, p.double_double, tol);
            self.by_levels = exray::critical_value_potential(p.c).is_some_and(|v| v > OUTSIDE_M) || tree.ends(&mut Search::default(), &base).is_err();
            self.tree = Some(tree);
            self.accuracy = (p.samples_per_doubling, p.double_double, tol);
            self.cut.clear();
            self.uncertified = false;
            self.levels_key = None;
            changed = true;
        }
        let tree = self.tree.as_mut().unwrap();
        // ── candidate angles ──
        let akey = (p.denominator, p.max_gap_units.to_bits(), p.bisect_all);
        let refine = self.angles_key != Some(akey);
        if refine && (self.by_levels || p.bisect_all) {
            let sel = RayParams { adaptive_refinement: true, adaptive_threshold: p.max_gap_units, ..p.clone() };
            let (d, nums, widest) = refine_angles(&sel, &cfg, MAX_RAYS);
            self.angles = nums.iter().map(|&n| Angle::new(n, d.trailing_zeros())).collect();
            self.widest = widest;
        } else if refine {
            let mut search = Search::default();
            let mut ends_of = |angles: &[Angle]| -> Vec<(f64, f64)> {
                tree.ends(&mut search, angles).expect("all periodic rays were traced with the first angles")
            };
            (self.angles, self.widest) = refine_widest(base, odd, p.max_gap_units, MAX_RAYS, ANGLE_BITS, &mut ends_of);
            println!(
                "adaptive refinement: {} rays, denominator {odd}·2^{}, widest gap {:.2}× the requested one",
                self.angles.len(),
                self.angles.iter().map(|a| a.bits()).max().unwrap_or(0),
                self.widest / p.max_gap_units
            );
        }
        if refine {
            self.angles_key = Some(akey);
            self.levels_key = None;
            changed = true;
        }
        // ── rays not in the tree yet ──
        let need: Vec<Angle> = self.angles.iter().filter(|a| !tree.rays.contains_key(a)).copied().collect();
        if !need.is_empty() {
            self.traced_last += need.len();
            changed = true;
            if self.by_levels {
                self.trace_by_levels(p, &cfg, &need);
            } else {
                tree.ensure(&need).expect("all periodic rays were traced with the first angles");
            }
        }
        // keep memory bounded: drop rays outside the current candidate set
        let tree = self.tree.as_mut().unwrap();
        if tree.rays.len() > 3 * self.angles.len() + 4096 {
            let cur: std::collections::HashSet<Angle> = self.angles.iter().copied().collect();
            tree.rays.retain(|k, _| cur.contains(k));
        }
        // ── level sets: the points of all candidates at every `spacing`-th level ──
        if want_levels && (changed || self.levels_key != Some(p.level_set_spacing)) {
            let step = p.level_set_spacing.max(1) as f64 / p.samples_per_doubling as f64;
            let top = cfg.top_potential.log2();
            let targets: Vec<f64> = (0..).map(|k| top - k as f64 * step).take_while(|&l| l >= cfg.min_log2_potential).collect();
            let per_ray: Vec<Vec<Option<(f64, f64)>>> = (0..self.angles.len())
                .into_par_iter()
                .map(|i| match self.ray(i) {
                    Some(r) => points_at(r, &targets, !self.cut.contains(&self.angles[i])),
                    None => vec![None; targets.len()],
                })
                .collect();
            self.levels = (0..targets.len()).into_par_iter().map(|k| per_ray.iter().map(|r| r[k]).collect()).collect();
            self.levels_key = Some(p.level_set_spacing);
        }
        self.trace_time = t.elapsed().as_secs_f64();
        changed
    }

    /// Trace the rays `need` with the engine and put them into the tree.
    fn trace_by_levels(&mut self, p: &RayParams, cfg: &RayConfig, need: &[Angle]) {
        let tol = p.end_tolerance_units;
        let bits = need.iter().map(|a| a.bits()).max().unwrap_or(0);
        let d = self.odd << bits;
        let tree = self.tree.as_mut().unwrap();
        for chunk in need.chunks(4096) {
            let nums: Vec<u64> = chunk.iter().map(|a| a.numerator(bits)).collect();
            let keep = Keep { full: (0..chunk.len()).collect(), min_step: tol / 20.0, ..Default::default() };
            let lr = if p.double_double {
                exray::trace_to_landing::<DD>(p.c, d, &nums, &keep, cfg, tol)
            } else {
                exray::trace_to_landing::<f64>(p.c, d, &nums, &keep, cfg, tol)
            };
            self.uncertified |= lr.set.stats.uncertified > 0;
            let max_q = lr.set.stats.max_q;
            for (k, mut r) in lr.set.rays.into_iter().enumerate() {
                // decimation may have dropped the final sample: end exactly at the end
                if r.z.last() != Some(&r.end) {
                    r.z.push(r.end);
                    r.z_log2_potential.push(r.end_log2_potential);
                }
                if r.crash_level.is_some() {
                    self.cut.insert(chunk[k]);
                }
                tree.rays.insert(chunk[k], LiftedRay { z: r.z, lv: r.z_log2_potential, gap: lr.gap[k], max_q });
            }
        }
    }

    fn ends(&self) -> Vec<(f64, f64)> {
        (0..self.angles.len()).map(|i| self.ray(i).map(|r| r.end()).unwrap_or((f64::NAN, f64::NAN))).collect()
    }

    fn info(&self) -> Vec<(String, String)> {
        let rays: Vec<&LiftedRay> = (0..self.angles.len()).filter_map(|i| self.ray(i)).collect();
        let Some(tree) = &self.tree else { return Vec::new() };
        let max_q = rays.iter().map(|r| r.max_q).fold(tree.base_max_q, f64::max);
        let certified = !self.uncertified && tree.base_certified && max_q < 1.0;
        let max_gap = rays.iter().map(|r| r.gap).fold(0.0, f64::max);
        vec![
            ("candidates".into(), format!(
                "{} rays (denominator {}·2^{}), {} computed now, {} cached, {}",
                self.angles.len(), self.odd, self.angles.iter().map(|a| a.bits()).max().unwrap_or(0),
                self.traced_last, tree.rays.len(), if self.by_levels { "traced by levels" } else { "lifted" }
            )),
            ("widest gap on J".into(), format!("{:.2e} units", self.widest)),
            ("certificate".into(), format!(
                "{} (max q = {max_q:.3}); {} rays cut at precritical points",
                if certified { "all steps certified" } else { "UNCERTIFIED steps" }, self.cut.len()
            )),
            ("max end gap".into(), format!("{max_gap:.2e} units")),
            ("trace time".into(), format!("{:.2}s", self.trace_time)),
        ]
    }
}

/// The points of a ray at the log₂ potentials `targets` (decreasing). Past the end of the
/// polyline a landing ray stays at its landing point; a cut one has no points there.
fn points_at(r: &LiftedRay, targets: &[f64], lands: bool) -> Vec<Option<(f64, f64)>> {
    let mut i = 0;
    targets
        .iter()
        .map(|&l| {
            while i + 1 < r.lv.len() && r.lv[i + 1] > l {
                i += 1;
            }
            let Some(&next) = r.lv.get(i + 1) else { return lands.then(|| r.end()) };
            let (a, b, h) = (r.z[i], r.z[i + 1], r.lv[i] - next);
            let t = if h > 0.0 { ((r.lv[i] - l) / h).clamp(0.0, 1.0) } else { 1.0 };
            Some((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)))
        })
        .collect()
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

/// [`pullback_depth`] for a candidate angle; `prio` as angles over the same odd part.
fn angle_pullback_depth(mut a: Angle, odd: u64, prio: &[Angle]) -> Option<u32> {
    if prio.is_empty() {
        return None;
    }
    // once periodic, 128 more steps cover every period that matters for the priority
    (0..a.bits() + 128).find(|_| {
        let hit = prio.contains(&a);
        a = a.double(odd);
        hit
    })
}

/// Density mode selection: walk the candidates in priority order and keep each ray from
/// J outward until it comes within `min_sep` of an already accepted ray.
/// Returns the polylines and info lines.
fn select_density(dc: &DensityCache, p: &RayParams) -> (Vec<Vec<(f64, f64)>>, Vec<(String, String)>) {
    let t = Instant::now();
    let cull = p.cull.clone();
    let mut culler = Culler::new(&cull);
    let mut polylines: Vec<Vec<(f64, f64)>> = Vec::new();
    // Priority: (1) pullback depth k into `priority_angles` (others last), (2) adaptive
    // refinement depth (base fan first), (3) bit-reversed within a depth, which spreads
    // consecutive rays evenly around the circle.
    let base_bits = p.denominator.trailing_zeros();
    let prio_angles: Vec<Angle> = p.priority.iter().filter_map(|&(a, b)| Angle::from_fraction(a, b, dc.odd)).collect();
    let prio: Vec<Option<u32>> = dc.angles.par_iter().map(|&a| angle_pullback_depth(a, dc.odd, &prio_angles)).collect();
    let mut order: Vec<usize> = (0..dc.angles.len()).collect();
    order.sort_by_cached_key(|&i| {
        let a = dc.angles[i];
        (prio[i].unwrap_or(u32::MAX), a.bits().max(base_bits), a.bit_reversed())
    });
    // Rays landing at the same point (α and its preimages carry 3 rays each in the
    // rabbit) all start there, so they would block each other at once. They never
    // cross, so they do not block each other: co-landing = ends within 2× the end
    // tolerance (each end is within the tolerance of its landing point).
    let ends: Vec<(f64, f64)> = dc.ends();
    let land_eps = 2.0 * p.end_tolerance_units;
    let levels_of = external_levels(p.snap_levels);
    for &i in &order {
        let Some(ray) = dc.ray(i) else { continue };
        let (pts, lv): (Vec<(f64, f64)>, Vec<f64>) =
            ray.z.iter().zip(&ray.lv).rev().filter(|(q, _)| q.0.hypot(q.1) < CLIP).map(|(q, l)| (*q, *l)).unzip();
        if !cull.active() {
            if pts.len() >= 2 {
                culler.stats.full += 1;
                culler.stats.pieces += 1;
                culler.stats.p_full += prio[i].is_some() as usize;
                polylines.push(exray::simplify_dp(&pts, p.density_simplify_units));
            }
            continue;
        }
        let cum = arclength(&pts);
        let levels: Vec<f64> = if cull.snap.is_some() && p.snap_levels > 0.0 {
            level_crossings(&pts, &cum, &lv, &levels_of).into_iter().map(|l| l.1).collect()
        } else {
            Vec::new()
        };
        let my_end = ends[i];
        let co_landing = |o: u32| {
            let e = ends[o as usize];
            (e.0 - my_end.0).hypot(e.1 - my_end.1) < land_eps
        };
        for piece in culler.ray(&pts, &cum, &levels, i as u32, &co_landing, prio[i].is_some()) {
            polylines.push(exray::simplify_dp(&piece, p.density_simplify_units));
        }
    }
    let st = culler.stats;
    let mut info = dc.info();
    if !p.priority.is_empty() {
        let n_p = prio.iter().filter(|k| k.is_some()).count();
        let max_k = prio.iter().flatten().max();
        let list = p.priority.iter().map(|(a, b)| format!("{a}/{b}")).collect::<Vec<_>>().join(", ");
        info.push(("priority".into(), if n_p == 0 {
            format!("no candidate is a preimage of {list}: use a denominator divisible by their odd parts")
        } else {
            format!("{n_p} candidates in the backward orbit of {list} (k ≤ {}): {}", max_k.unwrap(), st.prio_line())
        }));
    }
    info.insert(1, ("density mode".into(), st.line()));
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
        // ── Page size: a preset's page size holds until the runner's one changes ──
        let runner_page = sketch.document().metadata().page_size;
        if self.page_override.is_some() && runner_page != self.runner_page_at_load {
            self.page_override = None;
        }
        self.page_size_now = self.page_override.or(runner_page);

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
                    self.runner_page_at_load = runner_page;
                    println!("Loaded preset: {}", name);
                }
            }
        }

        if self.refresh_presets {
            self.refresh_presets = false;
            let presets = load_preset_list("rays");
            ctx.inspect("Available presets", format!("{:?}", presets));
        }

        if let Some(p) = self.page_override {
            sketch.page_size(p);
            ctx.inspect("page size", format!("{p} from preset (pick a page size to replace it)"));
        }
        if let Some(p) = sketch.document().metadata().page_size.filter(|_| self.auto_orientation) {
            let c = (self.c_real, self.c_imaginary);
            let bbox = match self.cached_bbox {
                Some((c0, b)) if c0 == c => b,
                _ => exray::julia_bbox(c),
            };
            self.cached_bbox = Some((c, bbox));
            let q = oriented_page(p, bbox);
            if q != p {
                sketch.page_size(q);
            }
            ctx.inspect("orientation", format!("{q} (J is {:.2} × {:.2} units)", bbox.1 - bbox.0, bbox.3 - bbox.2));
        }
        self.page_size_now = sketch.document().metadata().page_size;

        if !self.cmyk_presets.trim().is_empty() {
            if let Err(e) = self.draw_inks(sketch, ctx) {
                // while typing in the GUI the list is often incomplete
                ctx.inspect("cmyk", format!("{e:#}"));
                self.ink_error = Some(format!("{e:#}"));
            }
            return Ok(());
        }

        let level_color = with_opacity(self.level_set_color, self.level_set_opacity);
        let params = self.current_params();

        // ── Interior rays (independent of the external rays) ──────────────────
        self.cached_interior.update(&self.interior_request());

        // ── External rays: none for denominator 0 (their caches are kept, so
        // turning them back on traces nothing new) ─────────────────────────────
        if self.denominator == 0 {
            ctx.inspect("external rays", "off (denominator 0)");
            for (k, v) in &self.cached_interior.info {
                ctx.inspect(k, v);
            }
            self.place(sketch);
            self.draw_rays(sketch);
            if !self.cached_interior.level_curves.is_empty() {
                draw_level_sets(sketch, level_color, &self.cached_interior.level_curves);
            }
            self.crop(sketch);
            return Ok(());
        }

        // ── External rays ─────────────────────────────────────────────────────
        let needs_recompute = !self.cache_valid || params != self.cached_params;
        if params.density_mode {
            let changed = self.cached_density.update(&params, self.draw_level_sets && !self.only_closest_level_set);
            // the selection depends only on the candidate rays, min_sep and the
            // simplify tolerance
            let sel_key = (params.cull.clone(), params.density_simplify_units.to_bits(), params.priority.clone(), params.snap_levels.to_bits());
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
            self.place(sketch);
            self.draw_rays(sketch);
            if !self.cached_interior.level_curves.is_empty() {
                draw_level_sets(sketch, level_color, &self.cached_interior.level_curves);
            }
            if self.draw_level_sets {
                // level sets through *all* candidates, in angle order: densest where the
                // rays spread
                let dc = &self.cached_density;
                draw_level_sets(sketch, level_color, &level_sets_of(&dc.levels, &dc.ends(), self.only_closest_level_set, params.density_simplify_units));
            }
            self.crop(sketch);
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
        self.place(sketch);

        self.draw_rays(sketch);

        if !self.cached_interior.level_curves.is_empty() {
            draw_level_sets(sketch, level_color, &self.cached_interior.level_curves);
        }
        if self.draw_level_sets {
            let levels: Vec<Vec<Option<(f64, f64)>>> =
                rs.level_points.iter().map(|(_, pts)| pts.iter().map(|&q| Some(q)).collect()).collect();
            let ends: Vec<(f64, f64)> = rs.rays.iter().map(|r| r.end).collect();
            draw_level_sets(sketch, level_color, &level_sets_of(&levels, &ends, self.only_closest_level_set, self.simplify_tolerance_mm / mm_per_unit(self.scale)));
        }

        self.crop(sketch);
        Ok(())
    }
}

// ── Interior rays ─────────────────────────────────────────────────────────────

/// Angles are kept as numerators over N·2^bits < 2^62, so refinement only halves gaps.
fn interior_bits(n: u64) -> u32 {
    n.leading_zeros().saturating_sub(2)
}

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
    /// density mode: bisect all gaps in each pass, not the widest first
    bisect_all: bool,
    /// density mode: culling (default = off)
    cull: Cull,
    /// hyperbolic distance between the interior level sets (snapping, drawing)
    level_spacing: f64,
    draw_levels: bool,
    /// density mode: angles (reduced a/b) drawn first, with their backward orbits when
    /// symbolic
    priority: Vec<(u64, u64)>,
    tol: f64,
    simplify: f64,
}

/// An interior ray in one component (z-units, centre → J).
struct TracedRay {
    z: Vec<(f64, f64)>,
    /// hyperbolic distance from the centre of each point
    h: Vec<f64>,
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
            h: r.h.clone(),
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
    sel_key: Option<(usize, u64, bool)>,
    /// candidate (component, numerator over N·2^bits), in the default order:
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
    cull_key: Option<(Cull, u64, bool)>,
    /// interior level sets (z-units), if drawn
    level_curves: Vec<Vec<(f64, f64)>>,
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
        let sk = (req.den, req.max_gap.to_bits(), req.bisect_all);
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
        let cull_key = (req.cull.clone(), req.level_spacing.to_bits(), req.draw_levels);
        if self.cull_key.as_ref() != Some(&cull_key) {
            let dd = self.sel_den;
            let level_step = req.level_spacing;
            let (raw, prio): (Vec<&TracedRay>, Vec<bool>) = self
                .selected
                .iter()
                .zip(&self.sel_prio)
                .filter_map(|(&(ci, m), k)| {
                    let (n, d) = reduced(m, dd);
                    self.rays.get(&(ci, n, d))?.as_ref().map(|r| (r, k.is_some()))
                })
                .unzip();
            let (polys, st) = finish_interior(&raw, &prio, &req.cull, level_step, req.simplify, 2.0 * req.tol);
            self.polylines = polys;
            self.info = self.sel_info.clone();
            if req.cull.active() {
                self.info.push(("interior culling".into(), st.line()));
            }
            if let Some((k, v)) = &self.prio_info {
                let culled = if req.cull.active() && v.starts_with(|c: char| c.is_ascii_digit()) {
                    format!(": {}", st.prio_line())
                } else {
                    String::new()
                };
                self.info.push((k.clone(), format!("{v}{culled}")));
            }
            self.level_curves = if req.draw_levels { self.interior_level_curves(level_step, req.simplify) } else { Vec::new() };
            self.cull_key = Some(cull_key);
        }
    }

    /// The interior level sets h = k·step through all candidate rays, per component in
    /// angle order (closed where every ray reaches the level).
    fn interior_level_curves(&self, step: f64, simplify: f64) -> Vec<Vec<(f64, f64)>> {
        let dd = self.sel_den;
        let mut by_comp: Vec<Vec<u64>> = vec![Vec::new(); self.comps.len()];
        for &(ci, m) in &self.candidates {
            by_comp[ci].push(m);
        }
        let curves: Vec<Vec<(f64, f64)>> = by_comp
            .par_iter()
            .enumerate()
            .flat_map_iter(|(ci, ms)| {
                let mut ms = ms.clone();
                ms.sort_unstable();
                // per ray: level index → point
                let rays: Vec<HashMap<u64, (f64, f64)>> = ms
                    .iter()
                    .map(|&m| {
                        let (n, d) = reduced(m, dd);
                        let mut lv = HashMap::new();
                        if let Some(Some(r)) = self.rays.get(&(ci, n, d)) {
                            let cum = arclength(&r.z);
                            for (k, _, q) in level_crossings(&r.z, &cum, &r.h, &interior_levels(step)) {
                                if k >= 1 {
                                    lv.insert(k as u64, q);
                                }
                            }
                        }
                        lv
                    })
                    .collect();
                let k_max = rays.iter().flat_map(|r| r.keys().copied()).max().unwrap_or(0);
                let levels: Vec<Vec<Option<(f64, f64)>>> =
                    (1..=k_max).map(|k| rays.iter().map(|r| r.get(&k).copied()).collect()).collect();
                level_curves(&levels).into_iter().map(|c| exray::simplify_dp(&c, simplify)).collect::<Vec<_>>()
            })
            .collect();
        curves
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
        let bits = interior_bits(n);
        let dd = n << bits;
        let mut lists: Vec<Vec<u64>> = vec![(0..n).map(|k| k << bits).collect(); self.comps.len()];
        let mut traced = ensure_interior(map, &cfg, req.symbolic, &self.comps, &lists, dd, &mut self.base, &mut self.rays);
        let mut total: usize = lists.iter().map(|l| l.len()).sum();
        let mut widest;
        let mut capped = false;
        // widest gaps of all components first, as in `refine_widest`, or all in each pass
        loop {
            widest = 0.0f64;
            let mut open: Vec<(f64, usize, u64)> = Vec::new();
            for (ci, list) in lists.iter().enumerate() {
                let len = list.len();
                let ends: Vec<Option<(f64, f64)>> = list
                    .iter()
                    .map(|&m| {
                        let (a, b) = reduced(m, dd);
                        self.rays.get(&(ci, a, b))?.as_ref()?.z.last().copied()
                    })
                    .collect();
                for i in 0..len {
                    let j = (i + 1) % len;
                    let gap = match (list[j] + dd - list[i]) % dd {
                        0 => dd,
                        g => g,
                    };
                    let w = match (ends[i], ends[j]) {
                        _ if len == 1 => f64::INFINITY,
                        (Some(a), Some(b)) => (a.0 - b.0).hypot(a.1 - b.1),
                        _ => 0.0,
                    };
                    if len > 1 {
                        widest = widest.max(w);
                    }
                    if w > req.max_gap && gap >= 2 {
                        open.push((w, ci, (list[i] + gap / 2) % dd));
                    }
                }
            }
            if req.max_gap <= 0.0 || open.is_empty() {
                break;
            }
            let room = MAX_INTERIOR_RAYS.saturating_sub(total);
            if room == 0 {
                capped = true;
                break;
            }
            if req.bisect_all {
                // by component, in angle order; the last pass is cut off at the limit
                open.truncate(room);
            } else {
                open.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
                let cut = 0.5 * open[0].0;
                open.truncate(open.partition_point(|g| g.0 >= cut).min(room));
            }
            let mut new: Vec<Vec<u64>> = vec![Vec::new(); lists.len()];
            for &(_, ci, m) in &open {
                new[ci].push(m);
            }
            traced += ensure_interior(map, &cfg, req.symbolic, &self.comps, &new, dd, &mut self.base, &mut self.rays);
            total += open.len();
            for (list, add) in lists.iter_mut().zip(new) {
                list.extend(add);
                list.sort_unstable();
            }
        }
        // drawing order
        let level = |m: u64| bits - m.trailing_zeros().min(bits);
        let mut sel: Vec<(usize, u64)> =
            lists.iter().enumerate().flat_map(|(ci, l)| l.iter().map(move |&m| (ci, m))).collect();
        sel.sort_by_key(|&(ci, m)| {
            let l = level(m);
            (l, ci, (m >> (bits - l)).reverse_bits())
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
                    if capped { format!(", capped at {MAX_INTERIOR_RAYS} rays with gaps up to {widest:.1e}") } else { String::new() },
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

/// Cull interior rays (centre → J) like density-mode external rays, walking each from J
/// inward. `prio[i]`: ray i is a priority ray. Snapping uses the level sets
/// h = k·`level_step`. Rays ending within `land_eps` of each other (in the components
/// beside a contact point, or at a component's root) do not block each other. Returns
/// the pieces simplified and in drawing units (z·100).
fn finish_interior(
    raw: &[&TracedRay],
    prio: &[bool],
    cull: &Cull,
    level_step: f64,
    simplify: f64,
    land_eps: f64,
) -> (Vec<Vec<(f64, f64)>>, CullStats) {
    let to_drawing = |pts: &[(f64, f64)]| -> Vec<(f64, f64)> {
        exray::simplify_dp(pts, simplify).into_iter().map(|(x, y)| (x * 100.0, y * 100.0)).collect()
    };
    if !cull.active() {
        let st = CullStats { full: raw.len(), pieces: raw.len(), ..Default::default() };
        return (raw.par_iter().map(|r| to_drawing(&r.z)).collect(), st);
    }
    let mut culler = Culler::new(cull);
    let ends: Vec<(f64, f64)> = raw.iter().map(|r| *r.z.last().unwrap()).collect();
    let mut kept_all = Vec::new();
    for (i, r) in raw.iter().enumerate() {
        let my_end = ends[i];
        let co_landing = |o: u32| {
            let e = ends[o as usize];
            (e.0 - my_end.0).hypot(e.1 - my_end.1) < land_eps
        };
        let pts: Vec<(f64, f64)> = r.z.iter().rev().copied().collect();
        let cum = arclength(&pts);
        let levels: Vec<f64> = if cull.snap.is_some() {
            let h: Vec<f64> = r.h.iter().rev().copied().collect();
            level_crossings(&pts, &cum, &h, &interior_levels(level_step)).into_iter().map(|l| l.1).collect()
        } else {
            Vec::new()
        };
        kept_all.extend(culler.ray(&pts, &cum, &levels, i as u32, &co_landing, prio.get(i).copied().unwrap_or(false)));
    }
    (kept_all.par_iter().map(|p| to_drawing(p)).collect(), culler.stats)
}

/// `color` at `opacity` (0–1). The colour's own alpha is ignored.
fn with_opacity(color: Color, opacity: f64) -> Color {
    Color { a: (opacity.clamp(0.0, 1.0) * 255.0).round() as u8, ..color }
}

/// Draw level-set curves (z-units).
fn draw_level_sets(sketch: &mut Sketch, color: Color, curves: &[Vec<(f64, f64)>]) {
    sketch.color(color).stroke_width(0.2 * Unit::Mm);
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

// ── Rendering presets without the GUI ─────────────────────────────────────────

/// One GUI update on an A5 landscape runner page.
fn run_headless(app: &mut ExternalRaySketch) -> anyhow::Result<Sketch> {
    let mut sketch = Sketch::new();
    sketch.page_size(PageSize::A5H);
    let mut ctx = Context {
        rng: SeedableRng::seed_from_u64(1),
        time: 0.0,
        loop_time: 0.0,
        inspect_variables: &mut Default::default(),
    };
    app.update(&mut sketch, &mut ctx)?;
    Ok(sketch)
}

/// Draw the preset `name` exactly as the GUI does and write it to `path`. `app` keeps
/// its caches, so presets for the same c share their rays.
fn render_preset(app: &mut ExternalRaySketch, name: &str, path: &std::path::Path) -> anyhow::Result<()> {
    app.read_preset(name)?;
    app.ink_error = None;
    // the runner's page at load, so that the preset's page size holds
    app.runner_page_at_load = Some(PageSize::A5H);
    let sketch = run_headless(app)?;
    // a partial file must not look finished to a later run
    let tmp = path.with_extension("part");
    if let Some(e) = app.ink_error.take() {
        anyhow::bail!(e);
    }
    if app.cmyk_presets.trim().is_empty() {
        sketch.document().to_svg_file(&tmp)?;
    } else {
        // inks are transparent: without this the upper layers would hide the lower ones
        let svg = sketch.document().to_svg_string()?;
        const LAYER: &str = "inkscape:groupmode=\"layer\"";
        std::fs::write(&tmp, svg.replace(LAYER, &format!("{LAYER} style=\"mix-blend-mode:multiply\"")))?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// rays --render DIR [--subfolders] [--jobs N] PRESET...
fn render_main(args: &[String]) -> anyhow::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    const USAGE: &str = "usage: rays --render DIR [--subfolders] [--jobs N] PRESET...";
    // a drawing in density mode takes 3-4 GB
    let default_jobs = (rayon::current_num_threads() / 4).max(1);
    let (mut dir, mut subfolders, mut jobs, mut names) = (None, false, default_jobs, Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--render" => dir = it.next().map(std::path::PathBuf::from),
            "--subfolders" => subfolders = true,
            "--jobs" => jobs = it.next().and_then(|v| v.parse().ok()).filter(|&j| j > 0).ok_or_else(|| anyhow::anyhow!(USAGE))?,
            _ => {
                anyhow::ensure!(!a.starts_with('-'), "unknown option {a}\n{USAGE}");
                names.push(a.clone());
            }
        }
    }
    let dir = dir.ok_or_else(|| anyhow::anyhow!(USAGE))?;
    anyhow::ensure!(!names.is_empty(), USAGE);
    let mut subs: HashMap<String, std::path::PathBuf> = HashMap::new();
    let mut saved: HashMap<String, SavedParams> = HashMap::new();
    for n in &names {
        let p: SavedParams = load_preset("rays", n).map_err(|e| anyhow::anyhow!("preset {n}: {e}"))?;
        let cmyk = p.cmyk_presets.as_ref().is_some_and(|s| !s.trim().is_empty());
        let style = if cmyk { "cmyk" } else if n.ends_with("_layer") { "layer" } else { "other" };
        let view = match p.view.unwrap_or_default() {
            View::Centred => "",
            View::RealAxisAtBottom => "shift",
            View::RealAxisOnDiagonal => "rotate",
        };
        subs.insert(n.clone(), if subfolders { [view, style].iter().collect() } else { Default::default() });
        saved.insert(n.clone(), p);
    }
    let path_of = |n: &str| dir.join(&subs[n]).join(format!("{n}.svg"));
    for n in &names {
        std::fs::create_dir_all(path_of(n).parent().unwrap())?;
    }
    let total = names.len();
    names.retain(|n| !path_of(n).exists());
    println!("{} to render, {} already there", names.len(), total - names.len());
    // presets for the same c are drawn by the same app, one after the other
    let mut groups: Vec<Vec<String>> = Vec::new();
    let mut index: HashMap<(Option<u64>, Option<u64>, String), usize> = HashMap::new();
    for n in names {
        let p = &saved[&n];
        let key = (p.c_real.map(f64::to_bits), p.c_imaginary.map(f64::to_bits), p.cmyk_presets.clone().unwrap_or_default());
        let i = *index.entry(key).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[i].push(n);
    }
    let count: usize = groups.iter().map(|g| g.len()).sum();
    let (next, done, failed) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    let t0 = Instant::now();
    std::thread::scope(|sc| {
        for _ in 0..jobs.min(groups.len()) {
            sc.spawn(|| {
                // parallel over presets; splitting each one's small loops further costs
                // more in synchronisation than it gains
                let threads = (rayon::current_num_threads() / jobs).max(1);
                let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("thread pool");
                while let Some(names) = groups.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut app = ExternalRaySketch::default();
                    for name in names {
                        let t = Instant::now();
                        let res = pool.install(|| render_preset(&mut app, name, &path_of(name)));
                        let k = done.fetch_add(1, Ordering::Relaxed) + 1;
                        match res {
                            Ok(()) => println!("[{k}/{count} {:.0}s] {name} {:.1}s", t0.elapsed().as_secs_f64(), t.elapsed().as_secs_f64()),
                            Err(e) => {
                                failed.fetch_add(1, Ordering::Relaxed);
                                eprintln!("FAILED {name}: {e:#}");
                            }
                        }
                    }
                }
            });
        }
    });
    let failed = failed.into_inner();
    anyhow::ensure!(failed == 0, "{failed} presets failed");
    Ok(())
}

fn main() -> Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--render") {
        return render_main(&args);
    }
    ExternalRaySketch::runner()
        .with_page_size_options(PageSize::A5H)
        .with_layout_options(LayoutOptions::Off)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every UI parameter (except the preset controls) is saved and restored by a
    /// preset: perturb each one, save, load into a default sketch, compare.
    #[test]
    fn presets_restore_every_parameter() {
        use serde_json::Value;
        const CONTROLS: [&str; 5] = ["save_preset_name", "save_preset", "load_preset_name", "load_preset", "refresh_presets"];
        let perturb_color = |v: &Value| -> Value {
            let c: Color = serde_json::from_value(v.clone()).expect("unhandled parameter type");
            serde_json::to_value(Color::rgb(c.r + 1, c.g + 2, c.b + 3)).unwrap()
        };
        let Value::Object(mut fields) = serde_json::to_value(ExternalRaySketch::default()).unwrap() else { panic!() };
        for c in CONTROLS {
            assert!(fields.remove(c).is_some(), "{c}");
        }
        for (k, v) in fields.iter_mut() {
            *v = match &*v {
                _ if k == "view" => serde_json::to_value(View::RealAxisOnDiagonal).unwrap(),
                Value::Bool(b) => Value::Bool(!*b),
                Value::String(s) => Value::String(format!("{s}1/7")),
                Value::Number(n) if n.is_u64() => Value::from(n.as_u64().unwrap() + 3),
                Value::Number(n) => Value::from(n.as_f64().unwrap() + 0.125),
                other => perturb_color(other),
            };
        }
        let mut full = fields.clone();
        let Value::Object(defaults) = serde_json::to_value(ExternalRaySketch::default()).unwrap() else { panic!() };
        for c in CONTROLS {
            full.insert(c.into(), defaults[c].clone());
        }
        let mut a: ExternalRaySketch = serde_json::from_value(Value::Object(full)).unwrap();
        a.page_size_now = Some(PageSize::A3H);

        let json = serde_json::to_string(&a.to_saved_params()).unwrap();
        let mut b = ExternalRaySketch::default();
        b.from_saved_params(serde_json::from_str(&json).unwrap());

        let Value::Object(got) = serde_json::to_value(&b).unwrap() else { panic!() };
        for (k, v) in &fields {
            assert_eq!(got.get(k), Some(v), "parameter {k} is not saved/restored by presets");
        }
        assert_eq!(b.page_override, Some(PageSize::A3H), "page size not restored");

        // presets saved before the page size and scale were added keep the current ones
        let mut c = ExternalRaySketch::default();
        c.from_saved_params(serde_json::from_str("{}").unwrap());
        assert_eq!(c.page_override, None);
        assert_eq!(c.scale, ExternalRaySketch::default().scale);
    }

    /// `auto_orientation` turns the page to J, and the colours reach the paths.
    #[test]
    fn orientation_and_colour() {
        let mut app = ExternalRaySketch { denominator: 16, auto_orientation: true, line_color: Color::BLACK, line_opacity: 0.1, ..Default::default() };
        for (c, page) in [((-1.0, 0.0), PageSize::A5H), ((0.2822713907669139, 0.5300606175785253), PageSize::A5V), ((0.0, 0.0), PageSize::A5H)] {
            (app.c_real, app.c_imaginary) = c;
            let sketch = run_headless(&mut app).unwrap();
            assert_eq!(sketch.document().metadata().page_size, Some(page), "{c:?}");
            let colors: Vec<Color> = sketch.document().layers.values().flat_map(|l| l.paths.iter().map(|p| p.metadata().color)).collect();
            assert!(!colors.is_empty() && colors.iter().all(|&c| c == Color::new(0, 0, 0, 26)));
        }
    }

    /// The real axis (here J = [-2, 2] for c = -2, drawn as the curve through the ray
    /// ends) lies on the bottom edge or on the diagonal, at unchanged scale; CMYK draws
    /// the same on four layers.
    #[test]
    fn views_and_inks() {
        let mut app = ExternalRaySketch {
            denominator: 16, c_real: -2.0, c_imaginary: 0.0, scale: 100.0, margin_x_cm: 1.0, margin_y_cm: 2.0,
            draw_level_sets: true, only_closest_level_set: true, ..Default::default()
        };
        let cm = f64::from(1.0 * Unit::Cm);
        for view in [View::Centred, View::RealAxisAtBottom, View::RealAxisOnDiagonal] {
            app.view = view;
            let sketch = run_headless(&mut app).unwrap();
            let (w, h) = PageSize::A5H.to_pixels();
            let (a, b) = (w - 2.0 * cm, h - 4.0 * cm);
            let l = a.hypot(b);
            let (o, dir) = match view {
                View::Centred => ((w / 2.0, h / 2.0), (1.0, 0.0)),
                View::RealAxisAtBottom => ((w / 2.0, h - 2.0 * cm), (1.0, 0.0)),
                View::RealAxisOnDiagonal => ((w / 2.0, h / 2.0), (a / l, -b / l)),
            };
            let area = vsvg::exports::kurbo::Rect::new(cm, 2.0 * cm, w - cm, h - 2.0 * cm).inflate(1e-3, 1e-3);
            let paths: Vec<_> = sketch.document().layers.values().flat_map(|l| &l.paths).collect();
            assert!(paths.iter().all(|p| area.union(p.bounds()) == area), "{view:?}");
            // J: the last path, from -2 to 2
            let j: Vec<(f64, f64)> = paths.iter().rev().take(1).flat_map(|p| p.data.elements()).filter_map(|e| e.end_point()).map(|p| (p.x, p.y)).collect();
            let along: Vec<f64> = j.iter().map(|p| (p.0 - o.0) * dir.0 + (p.1 - o.1) * dir.1).collect();
            assert!(j.iter().all(|p| ((p.0 - o.0) * dir.1 - (p.1 - o.1) * dir.0).abs() < 0.3), "{view:?} {j:?}");
            assert!((along.iter().cloned().fold(0.0, f64::max) - 200.0).abs() < 0.3, "{view:?} {along:?}");
        }
    }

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
        app.max_coverage = std::env::var("MAX_COV").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        app.coverage_cell_mm = std::env::var("COV_CELL").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
        app.coverage_stops_ray = std::env::var("COV_SKIP").is_err();
        app.snap_to_level_sets = std::env::var("SNAP").is_ok();
        app.level_set_spacing = std::env::var("LEVELS").ok().and_then(|v| v.parse().ok()).unwrap_or(64);
        app.line_width_mm = std::env::var("LINE_W").ok().and_then(|v| v.parse().ok()).unwrap_or(0.3);
        app.snap_levels_per_halving = std::env::var("SNAP_N").ok().and_then(|v| v.parse().ok()).unwrap_or(64.0);
        app.snap_to_larger_level = std::env::var("SNAP_SMALLER").is_err();
        let p = app.current_params();
        let t0 = Instant::now();
        let mut tr = DensityCache::default();
        tr.update(&p, true);
        let t1 = Instant::now();
        let (polys, info) = select_density(&tr, &p);
        for (k, v) in &info {
            println!("{k}: {v}");
        }
        let stored: usize = tr.tree.as_ref().unwrap().rays.values().map(|r| r.z.len()).sum();
        println!(
            "trace {:.2}s ({} candidates, {} stored points ≈ {} MB, {} level sets), selection {:.2}s",
            (t1 - t0).as_secs_f64(), tr.angles.len(), stored, stored * 16 / 1_000_000, tr.levels.len(),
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
        if std::env::var("CROSS").is_ok() || app.max_coverage == 0 {
            let x = exray::find_crossings(&polys_mm, 0.5);
            println!("polylines {}, crossings {}", polys.len(), x.len());
            assert!(x.is_empty());
        }
        if app.max_coverage > 0 {
            // coverage per cell, counting each piece once
            let cell = app.coverage_cell_mm;
            let mut cov: HashMap<(i64, i64), u32> = HashMap::new();
            for q in &polys_mm {
                let mut cells: Vec<(i64, i64)> = Vec::new();
                for w in q.windows(2) {
                    let d = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
                    let frac: f64 = std::env::var("COV_SAMPLE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.25);
                    let n = (d / (frac * cell)).ceil().max(1.0) as usize;
                    for m in 0..=n {
                        let t = m as f64 / n as f64;
                        cells.push((((w[0].0 + t * (w[1].0 - w[0].0)) / cell).floor() as i64, ((w[0].1 + t * (w[1].1 - w[0].1)) / cell).floor() as i64));
                    }
                }
                cells.sort_unstable();
                cells.dedup();
                for c in cells {
                    *cov.entry(c).or_insert(0) += 1;
                }
            }
            let mut v: Vec<u32> = cov.values().copied().collect();
            v.sort_unstable();
            let over = v.iter().filter(|&&n| n > app.max_coverage as u32).count();
            println!(
                "polylines {}, coverage: max {}, 99.9% {}, {} of {} cells over the limit {}",
                polys.len(), v.last().unwrap(), v[v.len() * 999 / 1000], over, v.len(), app.max_coverage
            );
        }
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

    /// End of the ray drawn for (component, numerator over N·2^bits).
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
            let k = m / (ic.sel_den / app.interior_denominator as u64);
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
            |a| a.interior_bisect_all_gaps = true,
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
            |a| a.bisect_all_gaps = true,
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

    /// Coverage count of drawn pieces (each piece's cells once, per ray id).
    fn coverage_of(pieces: &[(usize, Vec<(f64, f64)>)], cell: f64) -> u32 {
        let mut cov: HashMap<(i64, i64), std::collections::HashSet<usize>> = HashMap::new();
        for (id, poly) in pieces {
            for w in poly.windows(2) {
                let d = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
                let n = (d / (0.1 * cell)).ceil().max(1.0) as usize;
                for m in 0..=n {
                    let t = m as f64 / n as f64;
                    let q = (w[0].0 + t * (w[1].0 - w[0].0), w[0].1 + t * (w[1].1 - w[0].1));
                    cov.entry(((q.0 / cell).floor() as i64, (q.1 / cell).floor() as i64)).or_default().insert(*id);
                }
            }
        }
        cov.values().map(|v| v.len() as u32).max().unwrap_or(0)
    }

    /// A funnel of straight rays converging on (0, 1): the coverage limit holds (up to
    /// the raster's corner cases), skipping makes pieces, and cut ends snap to levels.
    #[test]
    fn culler_coverage_and_snapping() {
        let rays: Vec<Vec<(f64, f64)>> = (0..60)
            .map(|i| {
                let x0 = -0.3 + 0.01 * i as f64;
                (0..=100).map(|k| {
                    let t = k as f64 / 100.0;
                    (x0 * (1.0 - t), t)
                }).collect()
            })
            .collect();
        let step = 0.05;
        for (cov_stop, snap) in [(true, None), (false, None), (true, Some(true)), (true, Some(false)), (false, Some(true)), (false, Some(false))] {
            let cull = Cull { min_sep: 0.0, max_cov: 4, cell: 0.02, cov_stop, snap, line_width: 0.0 };
            let mut culler = Culler::new(&cull);
            let mut drawn: Vec<(usize, Vec<(f64, f64)>)> = Vec::new();
            for (i, pts) in rays.iter().enumerate() {
                let cum = arclength(pts);
                let total = *cum.last().unwrap();
                let levels: Vec<f64> = (1..).map(|k| k as f64 * step).take_while(|&l| l < total).collect();
                for piece in culler.ray(pts, &cum, &levels, i as u32, &|_| false, false) {
                    if snap.is_some() {
                        // every cut end is a level position: its distance from the J end
                        for e in [piece[0], *piece.last().unwrap()] {
                            let s = (e.0 - pts[0].0).hypot(e.1 - pts[0].1);
                            let at_end = s < 1e-12 || (s - total).abs() < 1e-12;
                            let k = (s / step).round();
                            assert!(at_end || (s - k * step).abs() < 1e-9, "end at s = {s} not on a level");
                        }
                    }
                    drawn.push((i, piece));
                }
            }
            let st = culler.stats;
            let max = coverage_of(&drawn, cull.cell);
            eprintln!("stop {cov_stop}, snap {snap:?}: {}, max coverage {max}", st.line());
            assert!(st.cut > 0);
            // snapping moves cut points into full cells, except when it only shortens
            // (stop mode, smaller level); +1 for corners between the walk's samples
            if snap.is_none() || (cov_stop && snap == Some(false)) {
                assert!(max <= cull.max_cov + 1, "coverage {max}");
            }
            if !cov_stop {
                assert!(st.pieces >= st.full + st.cut);
            }
        }
    }

    /// Line width: gaps narrower than two widths are bridged, pieces shorter than two
    /// widths dropped, so skipping makes far fewer strokes.
    #[test]
    fn culler_line_width_limits_short_strokes() {
        let rays: Vec<Vec<(f64, f64)>> = (0..60)
            .map(|i| {
                let x0 = -0.3 + 0.01 * i as f64;
                (0..=100).map(|k| {
                    let t = k as f64 / 100.0;
                    (x0 * (1.0 - t), t)
                }).collect()
            })
            .collect();
        let run = |w: f64| {
            let cull = Cull { min_sep: 0.0, max_cov: 4, cell: 0.02, cov_stop: false, snap: None, line_width: w };
            let mut culler = Culler::new(&cull);
            let mut out: Vec<Vec<Vec<(f64, f64)>>> = Vec::new();
            for (i, pts) in rays.iter().enumerate() {
                let cum = arclength(pts);
                out.push(culler.ray(pts, &cum, &[], i as u32, &|_| false, false));
            }
            (out, culler.stats)
        };
        let (_, plain) = run(0.0);
        let w = 0.01;
        let (out, st) = run(w);
        eprintln!("pieces: {} without, {} with line width {w}", plain.pieces, st.pieces);
        assert!(st.pieces < plain.pieces);
        for (i, pieces) in out.iter().enumerate() {
            let start = rays[i][0];
            let s = |q: (f64, f64)| (q.0 - start.0).hypot(q.1 - start.1);
            for p in pieces {
                assert!(s(*p.last().unwrap()) - s(p[0]) >= 2.0 * w - 1e-12, "short piece");
            }
            for g in pieces.windows(2) {
                assert!(s(g[1][0]) - s(*g[0].last().unwrap()) >= 2.0 * w - 1e-12, "narrow gap");
            }
        }
    }

    /// External density mode with a coverage limit and snapping on the rabbit: cut ends
    /// lie on traced level-set points, nothing crosses.
    #[test]
    fn density_coverage_snaps_to_level_sets() {
        let mut app = ExternalRaySketch::default();
        app.denominator = 64;
        (app.c_real, app.c_imaginary) = (-0.1226, 0.7449);
        app.scale = 100.0;
        app.density_mode = true;
        app.max_gap_mm = 1.0;
        app.min_sep_mm = 0.0;
        app.max_coverage = 3;
        app.coverage_cell_mm = 0.5;
        app.snap_to_level_sets = true;
        app.snap_levels_per_halving = 16.0;
        for (stop, larger) in [(true, true), (false, false)] {
            app.coverage_stops_ray = stop;
            app.snap_to_larger_level = larger;
            let p = app.current_params();
            let mut dc = DensityCache::default();
            dc.update(&p, false);
            let (polys, info) = select_density(&dc, &p);
            let text = format!("{info:?}");
            eprintln!("{text}");
            assert!(text.contains(" cut"), "{text}");
            // every candidate's crossings of the snapping levels
            let cell = 1e-3;
            let mut grid: HashMap<(i64, i64), Vec<(f64, f64)>> = HashMap::new();
            for i in 0..dc.angles.len() {
                let r = dc.ray(i).unwrap();
                assert_eq!(r.z.len(), r.lv.len());
                let (pts, lv): (Vec<(f64, f64)>, Vec<f64>) =
                    r.z.iter().zip(&r.lv).rev().filter(|(q, _)| q.0.hypot(q.1) < CLIP).map(|(q, l)| (*q, *l)).unzip();
                assert!(lv.windows(2).all(|w| w[0] <= w[1]), "potential increases outward");
                let cum = arclength(&pts);
                for (_, _, q) in level_crossings(&pts, &cum, &lv, &external_levels(16.0)) {
                    grid.entry(((q.0 / cell).floor() as i64, (q.1 / cell).floor() as i64)).or_default().push(q);
                }
            }
            let near = |e: (f64, f64), pts: &[(f64, f64)], eps: f64| pts.iter().any(|q| (q.0 - e.0).hypot(q.1 - e.1) < eps);
            let near_level = |e: (f64, f64)| {
                let (kx, ky) = ((e.0 / cell).floor() as i64, (e.1 / cell).floor() as i64);
                (-1..=1).any(|dx| (-1..=1).any(|dy| grid.get(&(kx + dx, ky + dy)).is_some_and(|v| near(e, v, 1e-9))))
            };
            let ends = dc.ends();
            let mut checked = 0;
            for poly in &polys {
                for e in [poly[0], *poly.last().unwrap()] {
                    let at_j = near(e, &ends, 1e-9);
                    // the last sample inside the clip radius (samples are far apart there)
                    let at_clip = e.0.hypot(e.1) > 0.9 * CLIP;
                    if !at_j && !at_clip {
                        if !near_level(e) {
                            let dj = ends.iter().map(|q| (q.0 - e.0).hypot(q.1 - e.1)).fold(f64::INFINITY, f64::min);
                            let dl = grid.values().flatten().map(|q| (q.0 - e.0).hypot(q.1 - e.1)).fold(f64::INFINITY, f64::min);
                            panic!("cut end {e:?} not on a level set: nearest J end {dj:.2e}, nearest level point {dl:.2e}, stop {stop}, poly len {}", poly.len());
                        }
                        checked += 1;
                    }
                }
            }
            assert!(checked > 10, "{checked} cut ends");
            let mpu = mm_per_unit(app.scale);
            let mm: Vec<Vec<(f64, f64)>> = polys.iter().map(|q| q.iter().map(|&(x, y)| (x * mpu, y * mpu)).collect()).collect();
            assert!(exray::find_crossings(&mm, 0.5).is_empty());
            if std::env::var("INTERIOR_SVG").is_ok() {
                let d: Vec<Vec<(f64, f64)>> = polys.iter().map(|q| q.iter().map(|&(x, y)| (x * 100.0, y * 100.0)).collect()).collect();
                write_interior_svg(&format!("coverage_ext_{stop}"), &d, &[]);
            }
        }
    }

    /// Interior density mode with a coverage limit and snapping: cut ends lie on the
    /// interior level sets; the level sets can be drawn.
    #[test]
    fn interior_coverage_snaps_to_level_sets() {
        let mut app = ExternalRaySketch::default();
        (app.c_real, app.c_imaginary) = (-0.1, 0.7);
        app.scale = 150.0;
        app.interior_denominator = 8;
        app.interior_depth = 2;
        app.interior_min_size_mm = 1.0;
        app.interior_density_mode = true;
        app.interior_max_gap_mm = 0.3;
        app.interior_min_sep_mm = 0.0;
        app.interior_max_coverage = 4;
        app.interior_coverage_cell_mm = 0.4;
        app.interior_snap_to_level_sets = true;
        app.interior_level_spacing = 0.7;
        app.interior_draw_level_sets = true;
        let mut ic = InteriorCache::default();
        for (stop, larger) in [(true, false), (false, true)] {
            app.interior_coverage_stops_ray = stop;
            app.interior_snap_to_larger_level = larger;
            ic.update(&app.interior_request());
            let text = format!("{:?}", ic.info);
            eprintln!("{text}");
            assert!(text.contains("interior culling") && text.contains(" cut"), "{text}");
            assert!(!ic.level_curves.is_empty());
            // all level crossings (J → centre, as culled), centres and J ends
            let mut ok: Vec<(f64, f64)> = Vec::new();
            for r in ic.rays.values().flatten() {
                assert_eq!(r.z.len(), r.h.len());
                ok.push(r.z[0]);
                ok.push(*r.z.last().unwrap());
                let pts: Vec<(f64, f64)> = r.z.iter().rev().copied().collect();
                let h: Vec<f64> = r.h.iter().rev().copied().collect();
                let cum = arclength(&pts);
                ok.extend(level_crossings(&pts, &cum, &h, &interior_levels(0.7)).into_iter().map(|l| l.2));
            }
            let mut grid: HashMap<(i64, i64), Vec<(f64, f64)>> = HashMap::new();
            let cell = 1e-3;
            for q in &ok {
                grid.entry(((q.0 / cell).floor() as i64, (q.1 / cell).floor() as i64)).or_default().push(*q);
            }
            for poly in &ic.polylines {
                for e in [poly[0], *poly.last().unwrap()] {
                    let e = (e.0 / 100.0, e.1 / 100.0);
                    let (kx, ky) = ((e.0 / cell).floor() as i64, (e.1 / cell).floor() as i64);
                    let hit = (-1..=1).any(|dx| (-1..=1).any(|dy| {
                        grid.get(&(kx + dx, ky + dy)).is_some_and(|v| v.iter().any(|q| (q.0 - e.0).hypot(q.1 - e.1) < 1e-9))
                    }));
                    assert!(hit, "piece end {e:?} is not on a level set, centre or J end");
                }
            }
            let mpu = mm_per_unit(app.scale);
            let mm: Vec<Vec<(f64, f64)>> = ic.polylines.iter().map(|q| q.iter().map(|&(x, y)| (x * mpu / 100.0, y * mpu / 100.0)).collect()).collect();
            // extending into the centre (no level set below the innermost one) lets
            // rays converge closer than the simplify tolerance there; nowhere else
            for c in exray::find_crossings(&mm, 0.5) {
                let d = ic.comps.iter().map(|k| (k.centre.re * mpu - c.2.0).hypot(k.centre.im * mpu - c.2.1)).fold(f64::INFINITY, f64::min);
                assert!(!larger && d < 1.0, "crossing {d:.3} mm from the nearest centre");
            }
            let lv: Vec<Vec<(f64, f64)>> = ic.level_curves.iter().map(|c| c.iter().map(|&(x, y)| (x * 100.0, y * 100.0)).collect()).collect();
            write_interior_svg(&format!("coverage_int_{stop}"), &lv, &ic.polylines);
        }
    }

    /// c = γ(1/16) lands at a Misiurewicz point whose α has |λ| ≈ 1.17: gaps at the
    /// branch points close very slowly under angle bisection. The budget must go to the
    /// widest gaps, so that none is left standing out.
    #[test]
    fn refinement_reaches_branch_points() {
        let p = RayParams {
            adaptive_refinement: true,
            adaptive_threshold: 1e-4,
            ..ExternalRaySketch {
                c_real: 0.4445568792550437,
                c_imaginary: 0.40993310830098434,
                denominator: 256,
                density_mode: true,
                ..Default::default()
            }
            .current_params()
        };
        let cfg = RayConfig { samples_per_doubling: 32, ..Default::default() };
        let (d, nums, widest) = refine_angles(&p, &cfg, 6000);
        assert!(nums.len() <= 6000 && nums.windows(2).all(|w| w[0] < w[1]) && *nums.last().unwrap() < d);
        assert!((0..256).all(|k| nums.binary_search(&(k * (d / 256))).is_ok()), "base angles must stay");
        // bisecting every gap in each pass leaves one of 0.197 within the same budget
        assert!(widest < 0.05, "widest gap {widest}");
        // a budget that suffices must meet the threshold
        let loose = RayParams { adaptive_threshold: 0.03, ..p };
        let (_, nums, widest) = refine_angles(&loose, &cfg, 6000);
        assert!(widest <= 0.03 && nums.len() < 6000, "{widest} with {} rays", nums.len());
    }

    /// The refinement as it was up to 11e326c, retracing every ray in each pass.
    fn refine_all_reference(p: &RayParams, cfg: &RayConfig, max_rays: usize) -> (u64, Vec<u64>) {
        let den = p.denominator as u64;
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
            if added == 0 || next.len() > max_rays || 2 * d >= (1 << 52) {
                break;
            }
            next.sort_unstable();
            next.dedup();
            nums = next;
            d *= 2;
        }
        (d, nums)
    }

    /// `bisect_all_gaps` chooses exactly the angles of the old refinement.
    #[test]
    fn bisect_all_gaps_matches_old_refinement() {
        let cfg = RayConfig { samples_per_doubling: 32, ..Default::default() };
        // two weakly repelling α (dyadic and other angles), rabbit, dendrite, c ∉ M
        let cases = [
            (0.4445568792550437, 0.40993310830098434, 256),
            (0.3795135880159237, 0.3349323055974976, 248),
            (-0.12256116687665362, 0.7448617666197442, 224),
            (0.0, 1.0, 192),
            (-0.65, 0.76, 256),
        ];
        for (c_real, c_imaginary, denominator) in cases {
            for (gap, max_rays) in [(1e-4, 5000), (0.05, 5000)] {
                let app = ExternalRaySketch { c_real, c_imaginary, denominator, density_mode: true, bisect_all_gaps: true, ..Default::default() };
                let p = RayParams { adaptive_refinement: true, adaptive_threshold: gap, ..app.current_params() };
                let (d0, n0) = refine_all_reference(&p, &cfg, max_rays);
                let (d1, n1, _) = refine_angles(&p, &cfg, max_rays);
                assert!(d0 % d1 == 0 && n0.len() == n1.len(), "{c_real}: {} and {} rays", n0.len(), n1.len());
                assert!(n0.iter().zip(&n1).all(|(a, b)| *a == b * (d0 / d1)), "{c_real}: different angles");
            }
        }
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
        assert_eq!(n0, dc.angles.len());
        assert!(dc.levels.len() > 10, "{} level sets", dc.levels.len());
        assert!(dc.levels.iter().all(|l| l.len() == dc.angles.len() && l.iter().all(|q| q.is_some())));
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
        assert!(n_new > 0 && n_new < dc.angles.len(), "{n_new} of {}", dc.angles.len());
        // doubling the denominator reuses the even numerators
        let before = dc.angles.len();
        app.denominator = 128;
        let n_new = upd(&app, &mut dc);
        assert!(n_new < dc.angles.len(), "{n_new} of {} (was {before})", dc.angles.len());
        // stricter tolerance: only rays above it are retraced
        app.end_tolerance_mm /= 20.0;
        let n_new = upd(&app, &mut dc);
        let max_gap = (0..dc.angles.len()).filter_map(|i| dc.ray(i)).map(|r| r.gap).fold(0.0, f64::max);
        assert!(max_gap <= app.current_params().end_tolerance_units, "{max_gap}");
        eprintln!("stricter tolerance retraced {n_new} of {}", dc.angles.len());
        // higher S or double-double: retrace
        app.samples_per_doubling = 128;
        assert_eq!(upd(&app, &mut dc), dc.angles.len());
        // c: everything new
        app.c_real = -1.0;
        app.c_imaginary = 0.0;
        assert_eq!(upd(&app, &mut dc), dc.angles.len());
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
