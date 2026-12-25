pub mod dd;
pub mod exray;
pub mod interior;
pub mod lift;
pub mod leaf_image;
pub mod pcf;

use std::f64::consts::PI;
use std::fs;
use std::path::PathBuf;
use num_complex::Complex;
use serde::{Serialize, de::DeserializeOwned};
use whiskers::prelude::{PageSize, Unit};
pub use num_rational::Rational64;

// ── Shared types ─────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct RayPoint {
    pub r: f64,
    pub z: Complex<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct CachedRay {
    pub angle: f64,
    pub points: Vec<RayPoint>,
    pub is_base: bool,
}

// ── Preset file utilities ─────────────────────────────────────────────────────
//
// Each binary stores its presets under  parameters/<binary_name>/*.json.
// The `binary` argument is typically the binary's own name (e.g. "rays").

pub fn params_dir(binary: &str) -> PathBuf {
    PathBuf::from("parameters").join(binary)
}

pub fn ensure_params_dir(binary: &str) -> anyhow::Result<()> {
    let dir = params_dir(binary);
    if !dir.exists() {
        fs::create_dir_all(&dir)?;
    }
    Ok(())
}

pub fn load_preset_list(binary: &str) -> Vec<String> {
    let dir = params_dir(binary);
    if !dir.exists() {
        return Vec::new();
    }
    let mut presets = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Some(ext) = entry.path().extension() {
                if ext == "json" {
                    if let Some(stem) = entry.path().file_stem() {
                        presets.push(stem.to_string_lossy().to_string());
                    }
                }
            }
        }
    }
    presets.sort();
    presets
}

pub fn save_preset<T: Serialize>(binary: &str, name: &str, params: &T) -> anyhow::Result<()> {
    ensure_params_dir(binary)?;
    let path = params_dir(binary).join(format!("{}.json", name));
    let json = serde_json::to_string_pretty(params)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn load_preset<T: DeserializeOwned>(binary: &str, name: &str) -> anyhow::Result<T> {
    let path = params_dir(binary).join(format!("{}.json", name));
    let json = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&json)?)
}

// ── Drawing utilities ─────────────────────────────────────────────────────────

/// Put the drawing origin (z = 0) at the centre of the page. Call before any other
/// transform in `update`.
pub fn origin_at_page_centre(sketch: &mut whiskers::prelude::Sketch) {
    use whiskers::prelude::Transforms;
    let (w, h) = (sketch.width(), sketch.height());
    sketch.translate(w / 2.0, h / 2.0);
}

/// `page` turned so that its long side runs along the longer side of `bbox` =
/// (x0, x1, y0, y1). Unchanged if the box is square to within 1%.
pub fn oriented_page(page: PageSize, bbox: (f64, f64, f64, f64)) -> PageSize {
    let (w, h) = (bbox.1 - bbox.0, bbox.3 - bbox.2);
    let (pw, ph) = page.to_pixels();
    let turn = (w > 1.01 * h && pw < ph) || (h > 1.01 * w && pw > ph);
    if turn { page.flip() } else { page }
}

/// The page minus the margins (cm), as (x0, y0, x1, y1) in px.
pub fn plotting_area(sketch: &whiskers::prelude::Sketch, margin_x_cm: f64, margin_y_cm: f64) -> (f64, f64, f64, f64) {
    let (w, h) = (sketch.width(), sketch.height());
    let mx = f64::from(margin_x_cm.max(0.0) * Unit::Cm).min(w / 2.0);
    let my = f64::from(margin_y_cm.max(0.0) * Unit::Cm).min(h / 2.0);
    (mx, my, w - mx, h - my)
}

/// Crop everything drawn so far to the page minus the margins (cm; `margin_x` left and
/// right, `margin_y` top and bottom). Uses vsvg's exact crop: line segments are cut at
/// their intersection with the boundary, Bézier curves (arcs, circles) at the
/// intersection parameter. Nothing is snapped to a sample point.
///
/// The margins are symmetric, so the runner's "Centered" layout (applied after
/// `update`) keeps the cropped content inside them.
pub fn crop_to_margins(sketch: &mut whiskers::prelude::Sketch, margin_x_cm: f64, margin_y_cm: f64) {
    let (x0, y0, x1, y1) = plotting_area(sketch, margin_x_cm, margin_y_cm);
    let doc = sketch.document_mut();
    doc.crop(x0, y0, x1, y1);
    // cropping can leave paths with no segments
    for layer in doc.layers.values_mut() {
        layer.paths.retain(|p| p.data.elements().len() > 1);
    }
}

// Legacy simplifier, still used for internal rays. Its error is unbounded: dropped
// points can drift arbitrarily far from the kept chord. `ray_check` showed it alone
// draws dozens of crossings in the presets. External rays use `exray::simplify_dp`.
//
// Simplify a polyline by removing redundant interior points. The first and last
// points are always kept. An interior point is removed if either:
//  - it is closer than `min_distance` to both its predecessor (last kept point)
//    and its successor (next original point), or
//  - the turning angle between the incoming and outgoing segments is less than
//    `angle_threshold` (in radians), meaning the three points are nearly collinear.
// Uses a single greedy forward pass; predecessor for angle/distance checks is the
// last point that was kept, not the original previous point.
pub fn simplify_polyline(
    points: &[(f64, f64)],
    angle_threshold: f64,
    min_distance: f64,
) -> Vec<(f64, f64)> {
    if points.len() <= 2 {
        return points.to_vec();
    }

    let mut result = Vec::with_capacity(points.len());
    result.push(points[0]);

    for i in 1..points.len() - 1 {
        let prev = *result.last().unwrap();
        let curr = points[i];
        let next = points[i + 1];

        let dist_prev = ((curr.0 - prev.0).powi(2) + (curr.1 - prev.1).powi(2)).sqrt();
        let dist_next = ((curr.0 - next.0).powi(2) + (curr.1 - next.1).powi(2)).sqrt();
        if dist_prev < min_distance && dist_next < min_distance {
            continue;
        }

        let v1 = (curr.0 - prev.0, curr.1 - prev.1);
        let v2 = (next.0 - curr.0, next.1 - curr.1);
        let cross = v1.0 * v2.1 - v1.1 * v2.0;
        let dot = v1.0 * v2.0 + v1.1 * v2.1;
        let angle = cross.atan2(dot).abs();
        if angle < angle_threshold {
            continue;
        }

        result.push(curr);
    }

    result.push(*points.last().unwrap());
    result
}

/// Compute a simplified polyline from ray points (pure computation, no sketch access).
pub fn compute_ray_polyline(combined: &[RayPoint], visibility_threshold: f64) -> Vec<(f64, f64)> {
    let polyline_points: Vec<(f64, f64)> = combined
        .iter()
        .filter(|p| p.z.norm() < visibility_threshold)
        .map(|p| (p.z.re * 100.0, p.z.im * 100.0))
        .collect();

    simplify_polyline(
        &polyline_points,
        PI / 2880.0,
        0.3 * Unit::Mm.to_px::<f64>(),
    )
}

// ── External ray computation ──────────────────────────────────────────────────

/// Compute √z choosing the branch consistent with a reference point `w`.
///
/// There are two square roots of any nonzero complex number; this picks whichever
/// one has a non-negative real inner product with `w`. When `w` varies continuously
/// along a path, this guarantees the result also varies continuously — i.e. it
/// analytically continues the square root along that path without jumping sheets.
pub fn continuous_sqrt(z: Complex<f64>, w: Complex<f64>) -> Complex<f64> {
    let mut t = z.sqrt();
    if (t.re * w.re + t.im * w.im) < 0.0 {
        t = -t;
    }
    t
}

/// **Legacy.** Used only by `ray_check` as the baseline it compares against. `rays` uses
/// the certified engine in [`exray`], and `laminations` uses [`leaf_image`]. This method picks branches by
/// comparing with the forward orbit of a guess and has no guarantee of correctness.
/// `ray_check` found NaN rays (basilica, `no_interior`) and ray ends up to several mm
/// short of J on A4, because of the fixed stop at V = 1e-10.
///
/// Douady-Hubbard Pulling-Back Method for Computing External Rays
///
/// This function implements the classic algorithm for tracing external rays of the Julia set
/// of f(z) = z² + c, based on analytically continuing the Böttcher coordinate (also called
/// the Riemann mapping) from infinity.
///
/// # Mathematical Background
///
/// The **Böttcher coordinate** φ(z) is a conformal map from the basin of infinity to the
/// exterior of the unit disk that conjugates f(z) = z² + c to the doubling map w ↦ w²:
///
/// ```text
///     φ(f(z)) = φ(z)²
/// ```
///
/// This map is normalized so that φ(z)/z → 1 as z → ∞, and it can be written as:
///
/// ```text
///     φ(z) = lim_{n→∞} (f^n(z))^(1/2^n)
/// ```
///
/// The **potential** V(z) = log₂|φ(z)| measures how far a point is from the Julia set
/// (the boundary of the filled Julia set K). Points with V(z) = V have |φ(z)| = 2^V.
///
/// An **external ray** at angle θ is the curve {z : arg(φ(z)) = 2πθ} for fixed θ ∈ [0,1).
/// These rays are the level curves of the argument of φ, and they approach the
/// Julia set as V → 0.
///
/// # The Algorithm: Why Forward Iteration + Square Roots Works
///
/// The key insight is that φ satisfies φ(f(z)) = φ(z)², which means:
///
/// ```text
///     φ(z) = √(φ(f(z)) - c)    (choosing the continuous branch)
/// ```
///
/// Given an approximate position z on the ray at potential V and angle θ:
///
/// 1. **Forward iterate** z under f repeatedly: z → f(z) → f²(z) → ... → f^n(z)
///    Stop when |f^n(z)| exceeds escape_radius.
///    After n iterations, the potential has doubled n times: V(f^n(z)) ≈ V · 2^n
///    and the angle has also doubled n times (mod 1): arg(φ(f^n(z))) ≈ θ · 2^n (mod 1)
///
/// 2. **Replace the endpoint** with the exact point on the equipotential:
///    For large |z|, φ(z) ≈ z, so we set:
/// ```text
///        f^n(z) := 2^(V·2^n) · exp(2πi · θ · 2^n)
/// ```
///    This is the exact Böttcher coordinate at potential V·2^n and angle θ·2^n.
///
/// 3. **Pull back via square roots**: Apply the inverse of f iteratively:
/// ```text
///        z_{n-1} := √(z_n - c)    (choosing the branch close to the original orbit)
///        z_{n-2} := √(z_{n-1} - c)
///        ...
///        z_0 := √(z_1 - c)
/// ```
///    Each square root analytically continues φ^(-1), and choosing the branch closest to
///    the original forward orbit ensures we stay on the correct sheet of the Riemann surface.
///
/// The final z_0 is the corrected position on the ray at potential V and angle θ.
pub fn riemann_iteration(
    potential: f64,
    angle: f64,
    z: Complex<f64>,
    c: Complex<f64>,
    escape_radius: f64,
) -> Complex<f64> {
    const LENGTH: usize = 16000;

    let mut orbit = [Complex::new(0.0, 0.0); LENGTH];
    let mut backward_orbit = [Complex::new(0.0, 0.0); LENGTH];
    let mut n: usize;

    // Step 1: Forward iterate until escape
    orbit[0] = z;
    n = 0;
    let mut potential_curr = potential;
    let mut ang_curr = angle;

    for i in 0..(LENGTH - 1) {
        if orbit[i].norm() > escape_radius {
            break;
        }
        orbit[i + 1] = orbit[i] * orbit[i] + c;
        n += 1;
        potential_curr = 2.0 * potential_curr;
        ang_curr = (2.0 * ang_curr) % 1.0;
    }

    // Step 2: Replace endpoint with exact Böttcher coordinate
    backward_orbit[n] =
        Complex::from_polar(2.0_f64.powf(potential_curr), 2.0 * PI * ang_curr);

    // Step 3: Pull back via continuous square roots
    // The continuous_sqrt picks the branch closest to orbit[i-1],
    // ensuring we stay on the correct sheet of the Riemann surface.
    for i in (1..=n).rev() {
        backward_orbit[i - 1] = continuous_sqrt(backward_orbit[i] - c, orbit[i - 1]);
    }

    backward_orbit[0]
}

/// Trace an external ray from infinity toward the Julia set.
///
/// Steps along the ray from large potential down to `min_potential`, calling
/// `riemann_iteration` at each step with the previous point as the initial guess.
pub fn draw_ray_iteration_f64(
    level: f64,
    angle: f64,
    c: Complex<f64>,
    escape_radius: f64,
    min_potential: f64,
) -> Vec<RayPoint> {
    // Geometric decay factor: 80 steps per halving of potential
    let step_factor: f64 = 2.0_f64.powf(-1.0 / 80.0);

    let mut points = Vec::new();

    // Increase potential until |φ(z)| = 2^potential exceeds escape_radius
    let mut potential = level;
    while 2.0_f64.powf(potential) < escape_radius {
        potential *= 2.0;
    }

    let mut z = Complex::from_polar(2.0_f64.powf(potential), 2.0 * PI * angle);
    let mut prev_z;

    points.push(RayPoint { r: potential, z });

    loop {
        potential *= step_factor;
        prev_z = z;
        z = riemann_iteration(potential, angle, prev_z, c, escape_radius);

        points.push(RayPoint { r: potential, z });

        if potential <= min_potential {
            break;
        }
    }

    points
}

/// Wrapper for `draw_ray_iteration_f64` that takes a rational angle (num/den).
pub fn draw_ray_iteration(
    level: f64,
    ang_num: usize,
    ang_den: usize,
    c: Complex<f64>,
    escape_radius: f64,
    min_potential: f64,
) -> Vec<RayPoint> {
    let angle = ang_num as f64 / ang_den as f64;
    draw_ray_iteration_f64(level, angle, c, escape_radius, min_potential)
}

// ── Lamination math ───────────────────────────────────────────────────────────
//
// Exact rational arithmetic throughout (mirroring Python's Fraction).
// All angles are in [0, 1) as reduced Rational64 fractions.

/// Angle doubling map: θ ↦ 2θ mod 1.
pub fn sigma2(theta: Rational64) -> Rational64 {
    let r = theta * Rational64::new(2, 1);
    let floor = *r.numer() / *r.denom(); // integer division = floor for non-negative
    r - Rational64::new(floor, 1)
}

/// Normalize a leaf so that a < b, reducing both to [0,1). Returns None if degenerate.
pub fn normalize_leaf(a: Rational64, b: Rational64) -> Option<(Rational64, Rational64)> {
    let fa = *a.numer() / *a.denom();
    let fb = *b.numer() / *b.denom();
    let a = a - Rational64::new(fa, 1);
    let b = b - Rational64::new(fb, 1);
    if a == b {
        return None;
    }
    if a > b { Some((b, a)) } else { Some((a, b)) }
}

/// Two chords on the circle cross iff exactly one endpoint of the second
/// lies in the open arc cut by the first.
pub fn leaves_cross(l1: &(Rational64, Rational64), l2: &(Rational64, Rational64)) -> bool {
    let (a1, b1) = l1;
    let (a2, b2) = l2;
    if a1 == a2 || a1 == b2 || b1 == a2 || b1 == b2 {
        return false;
    }
    (a1 < a2 && a2 < b1) != (a1 < b2 && b2 < b1)
}

/// All 4 candidate preimage leaves of a leaf under σ₂ (gap-aware pullback).
pub fn all_preimage_candidates(
    leaf: &(Rational64, Rational64),
) -> Vec<(Rational64, Rational64)> {
    let (a, b) = leaf;
    let half = Rational64::new(1, 2);
    let one = Rational64::new(1, 1);
    [
        (a * half, b * half),
        ((a + one) * half, (b + one) * half),
        (a * half, (b + one) * half),
        ((a + one) * half, b * half),
    ]
    .into_iter()
    .filter_map(|(ap, bp)| normalize_leaf(ap, bp))
    .collect()
}

/// Find the q angles of the α-fixed point orbit portrait for the p/q satellite.
/// Angles are in {1,…,2^q−2}/(2^q−1), forming an orbit under σ₂
/// whose cyclic permutation has rotation number p/q.
pub fn find_alpha_portrait(p: i64, q: u32) -> anyhow::Result<Vec<Rational64>> {
    use std::collections::HashSet;

    let denom: i64 = (1i64 << q) - 1;
    if denom <= 1 {
        anyhow::bail!("q={} too small", q);
    }

    let mut used: HashSet<i64> = HashSet::new();

    for k in 1..denom {
        if used.contains(&k) {
            continue;
        }

        // Build the full q-orbit of k under doubling mod denom
        let mut orb: Vec<i64> = Vec::with_capacity(q as usize);
        let mut current = k;
        for _ in 0..q {
            orb.push(current);
            current = (current * 2) % denom;
        }

        // Must return to k and have exactly q distinct elements
        if current != k || orb.iter().collect::<HashSet<_>>().len() != q as usize {
            used.extend(&orb);
            continue;
        }
        used.extend(&orb);

        // Convert to sorted angles and verify rotation number
        orb.sort_unstable();
        let angles: Vec<Rational64> = orb.iter().map(|&n| Rational64::new(n, denom)).collect();
        let angle_to_idx: std::collections::HashMap<Rational64, usize> =
            angles.iter().enumerate().map(|(i, &a)| (a, i)).collect();

        let ok = angles.iter().enumerate().all(|(i, &a)| {
            let img = sigma2(a);
            angle_to_idx
                .get(&img)
                .map(|&j| (j as i64 - i as i64).rem_euclid(q as i64) == p)
                .unwrap_or(false)
        });

        if ok {
            return Ok(angles);
        }
    }

    anyhow::bail!("No orbit portrait found for p/q = {}/{}", p, q)
}

/// Compute the critical gap vertices for a given orbit portrait.
/// For each portrait angle θ, one of its σ₂-preimages is in the portrait;
/// the other is a critical gap vertex.
pub fn compute_critical_gap(portrait: &[Rational64]) -> Vec<Rational64> {
    use std::collections::HashSet;
    let portrait_set: HashSet<Rational64> = portrait.iter().copied().collect();
    let half = Rational64::new(1, 2);
    let one = Rational64::new(1, 1);

    let mut gap_vertices: Vec<Rational64> = portrait
        .iter()
        .map(|&theta| {
            let pre1 = theta * half;
            let pre2 = (theta + one) * half;
            let p1_in = portrait_set.contains(&pre1);
            let p2_in = portrait_set.contains(&pre2);
            if p1_in && !p2_in {
                pre2
            } else if p2_in && !p1_in {
                pre1
            } else if !p1_in {
                pre1
            } else {
                pre2
            }
        })
        .collect();

    gap_vertices.sort_unstable();
    gap_vertices
}

/// Edges of the convex polygon inscribed in ∂D with given vertices.
pub fn polygon_edges(angles: &[Rational64]) -> Vec<(Rational64, Rational64)> {
    let n = angles.len();
    let mut sa: Vec<Rational64> = angles.to_vec();
    sa.sort_unstable();
    (0..n)
        .filter_map(|i| normalize_leaf(sa[i], sa[(i + 1) % n]))
        .collect()
}

/// Core builder: iterative pullback with all-4-candidates and crossing checks.
fn build_with_crossing_check(
    seed_leaves: &[(Rational64, Rational64)],
    depth: usize,
) -> std::collections::HashMap<usize, Vec<(Rational64, Rational64)>> {
    use std::collections::{HashMap, HashSet};

    let mut all_leaves: Vec<(Rational64, Rational64)> = Vec::new();
    let mut leaf_set: HashSet<(Rational64, Rational64)> = HashSet::new();
    let mut generations: HashMap<usize, Vec<(Rational64, Rational64)>> = HashMap::new();

    // Generation 0: seeds
    let mut gen0: Vec<(Rational64, Rational64)> = Vec::new();
    for &lf in seed_leaves {
        if leaf_set.insert(lf) {
            all_leaves.push(lf);
            gen0.push(lf);
        }
    }
    generations.insert(0, gen0);

    let mut current: Vec<(Rational64, Rational64)> = generations[&0].clone();

    for g in 1..=depth {
        let mut new_leaves: Vec<(Rational64, Rational64)> = Vec::new();

        for parent in &current {
            for cand in all_preimage_candidates(parent) {
                if leaf_set.contains(&cand) {
                    continue;
                }
                if all_leaves.iter().any(|ex| leaves_cross(&cand, ex)) {
                    continue;
                }
                leaf_set.insert(cand);
                all_leaves.push(cand);
                new_leaves.push(cand);
            }
        }

        if new_leaves.is_empty() {
            break;
        }
        current = new_leaves.clone();
        generations.insert(g, new_leaves);
    }

    generations
}

/// Build a satellite lamination from an orbit portrait.
/// Seed: portrait polygon edges + critical gap polygon edges.
pub fn build_lamination(
    portrait: &[Rational64],
    depth: usize,
) -> std::collections::HashMap<usize, Vec<(Rational64, Rational64)>> {
    let gap = compute_critical_gap(portrait);
    let mut seed = polygon_edges(portrait);
    seed.extend(polygon_edges(&gap));
    build_with_crossing_check(&seed, depth)
}

/// Build a Misiurewicz lamination from the critical value angle.
/// The critical leaf is the diameter (θ/2, (θ+1)/2).
pub fn build_misiurewicz_lamination(
    theta: Rational64,
    depth: usize,
) -> anyhow::Result<std::collections::HashMap<usize, Vec<(Rational64, Rational64)>>> {
    let half = Rational64::new(1, 2);
    let one = Rational64::new(1, 1);
    let crit_leaf = normalize_leaf(theta * half, (theta + one) * half)
        .ok_or_else(|| anyhow::anyhow!("Degenerate critical leaf for θ = {}", theta))?;
    Ok(build_with_crossing_check(&[crit_leaf], depth))
}

#[cfg(test)]
mod margin_tests {
    use super::*;
    use whiskers::prelude::*;

    /// Lines leaving the plotting area end exactly on its boundary; arcs are cut too.
    #[test]
    fn crop_is_exact() {
        let mut sk = Sketch::new();
        sk.page_size(PageSize::A5H);
        let (w, h) = (sk.width(), sk.height());
        origin_at_page_centre(&mut sk);
        sk.scale(7.0);
        // from the centre out through the right edge at a slant, and a big circle
        sk.polyline(vec![(0.0, 0.0), (w / 7.0, h / 70.0)], false);
        sk.circle(0.0, 0.0, 0.45 * w / 7.0); // crosses the top and bottom edges
        crop_to_margins(&mut sk, 1.0, 1.5);
        let (mx, my) = (f64::from(1.0 * Unit::Cm), f64::from(1.5 * Unit::Cm));
        let mut on_edge = 0;
        let mut n = 0;
        for layer in sk.document().layers.values() {
            for path in &layer.paths {
                for el in path.data.elements() {
                    let pts: Vec<kurbo::Point> = match *el {
                        kurbo::PathEl::MoveTo(p) | kurbo::PathEl::LineTo(p) => vec![p],
                        kurbo::PathEl::CurveTo(a, b, c) => vec![a, b, c],
                        kurbo::PathEl::QuadTo(a, b) => vec![a, b],
                        kurbo::PathEl::ClosePath => vec![],
                    };
                    if let Some(p) = pts.last() {
                        n += 1;
                        assert!(p.x >= mx - 1e-9 && p.x <= w - mx + 1e-9 && p.y >= my - 1e-9 && p.y <= h - my + 1e-9, "{p:?} outside");
                        if (p.x - (w - mx)).abs() < 1e-9 {
                            on_edge += 1;
                        }
                    }
                }
            }
        }
        assert!(n > 4);
        // the slanted line ends exactly on the right edge, at the exact height
        let slope = (h / 70.0) / (w / 7.0);
        let y_exp = h / 2.0 + slope * (w - mx - w / 2.0);
        let found = sk.document().layers.values().flat_map(|l| &l.paths).any(|p| {
            p.data.elements().iter().any(|el| matches!(el, kurbo::PathEl::LineTo(q) if (q.x - (w - mx)).abs() < 1e-9 && (q.y - y_exp).abs() < 1e-9))
        });
        assert!(found, "no exact boundary point");
        assert!(on_edge >= 1);
    }
}

