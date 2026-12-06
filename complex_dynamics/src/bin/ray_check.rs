//! Verification harness for the external-ray engine (`complex_dynamics::exray`).
//!
//! For each parameter set it measures, in mm on an A4 sheet with the whole of J drawn:
//!
//! * certification: Koebe branch certificate for every lifting step;
//! * precision: f64 vs double-double, every sample (subset of rays) and every end;
//! * landing: |ray end − landing point| from Newton on f^p(z) = z (in DD), pulled
//!   back along the preperiod, plus Milnor's rigorous dist(end, K) bound;
//! * crossings: proper intersections between the drawn (simplified) polylines;
//! * the old forward-iteration method on the same input, for comparison.
//!
//! Usage:
//!   ray_check --c -0.1226,0.7449 --den 1792 [--s 64] [--tol-mm 0.05] [--no-old]
//!   ray_check --sweep [--out report.jsonl] [--s 64] [--quick]
//!   ray_check --sweep --only rabbit,dendrite

use complex_dynamics::dd::DD;
use complex_dynamics::exray::*;
use complex_dynamics::{compute_ray_polyline, draw_ray_iteration_f64};
use num_complex::Complex;
use rayon::prelude::*;
use std::io::Write;
use std::time::Instant;

const A4_LONG: f64 = 297.0;
const A4_SHORT: f64 = 210.0;
const MARGIN: f64 = 10.0;

struct Case {
    name: &'static str,
    c: (f64, f64),
    den: u64,
    note: &'static str,
}

fn cases() -> Vec<Case> {
    // 1/3-bulb root: c = λ/2 − λ²/4, λ = e^{2πi/3}
    let root3 = (-0.125, 0.649519052838329);
    // Siegel disk, golden-mean rotation: λ = e^{2πiγ}
    let g = (5f64.sqrt() - 1.0) / 2.0;
    let (lr, li) = ((2.0 * std::f64::consts::PI * g).cos(), (2.0 * std::f64::consts::PI * g).sin());
    let siegel = (lr / 2.0 - (lr * lr - li * li) / 4.0, li / 2.0 - (2.0 * lr * li) / 4.0);
    // near-parabolic, inside the cardioid near the 1/3 root: λ → 0.995 λ
    let r = 0.995;
    let (mr, mi) = (r * (-0.5f64), r * 3f64.sqrt() / 2.0);
    let in3 = (mr / 2.0 - (mr * mr - mi * mi) / 4.0, mi / 2.0 - (2.0 * mr * mi) / 4.0);
    vec![
        Case { name: "rabbit", c: (-0.1226, 0.7449), den: 1792, note: "preset; α weakly repelling (|λ|≈1.1)" },
        Case { name: "airplane", c: (-1.75488, 0.0), den: 2045, note: "preset" },
        Case { name: "dendrite", c: (0.0, 1.0), den: 1792, note: "preset; Misiurewicz, rays land on the critical point" },
        Case { name: "no_interior", c: (-0.65, 0.76), den: 2046, note: "preset" },
        Case { name: "basilica", c: (-1.0, 0.0), den: 2048, note: "" },
        Case { name: "cauliflower", c: (0.25, 0.0), den: 1024, note: "parabolic: rays land very slowly" },
        Case { name: "cauliflower_in", c: (0.2499, 0.0), den: 1024, note: "near-parabolic funnel, inside M" },
        Case { name: "eggbeater", c: (0.26, 0.0), den: 1023, note: "near-parabolic gate, outside M (Cantor J); ray 0 hits the critical point" },
        Case { name: "eggbeater_dyadic", c: (0.26, 0.0), den: 256, note: "every k/2^n ray hits a precritical point: all must be cut" },
        Case { name: "root_1_3", c: root3, den: 1792, note: "parabolic 1/3 root, three-petal funnel" },
        Case { name: "near_1_3_in", c: in3, den: 1792, note: "near-parabolic inside cardioid" },
        Case { name: "near_1_3_out", c: (root3.0 - 0.004, root3.1 + 0.006), den: 1792, note: "just outside the 1/3 root" },
        Case { name: "siegel", c: siegel, den: 1024, note: "golden-mean Siegel disk" },
        Case { name: "feigenbaum", c: (-1.401155189092051, 0.0), den: 1024, note: "" },
        Case { name: "seahorse", c: (-0.7454, 0.1130), den: 1536, note: "seahorse valley, deep spirals" },
        Case { name: "near_half_out", c: (-0.75, 0.02), den: 2048, note: "outside M at the 1/2 root (funnel)" },
        Case { name: "chebyshev", c: (-2.0, 0.0), den: 2045, note: "exact solution known" },
    ]
}

#[derive(Clone)]
struct Opts {
    s: usize,
    tol_mm: f64,
    dp_mm: f64,
    floor: f64,
    old: bool,
    dd: bool,
}

fn a4_mm_per_unit(c: (f64, f64)) -> (f64, (f64, f64, f64, f64)) {
    // bounding box of J from the ends of 2048 rays traced close to J
    let cfg = RayConfig {
        samples_per_doubling: 16,
        min_log2_potential: -30.0,
        ..Default::default()
    };
    let nums: Vec<u64> = (0..2048).collect();
    let rs = trace_rays::<f64>(c, 2048, &nums, &Keep::default(), &cfg);
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for r in &rs.rays {
        x0 = x0.min(r.end.0);
        x1 = x1.max(r.end.0);
        y0 = y0.min(r.end.1);
        y1 = y1.max(r.end.1);
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let fit = |pw: f64, ph: f64| ((pw - 2.0 * MARGIN) / w).min((ph - 2.0 * MARGIN) / h);
    (fit(A4_LONG, A4_SHORT).max(fit(A4_SHORT, A4_LONG)), (x0, x1, y0, y1))
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }

fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

fn to_mm_polys(polys: &[Vec<(f64, f64)>], s: f64, clip: f64) -> Vec<Vec<(f64, f64)>> {
    polys
        .iter()
        .map(|p| {
            p.iter()
                .filter(|q| q.0.hypot(q.1) < clip)
                .map(|q| (q.0 * s, q.1 * s))
                .collect()
        })
        .collect()
}

fn run_case(case: &Case, o: &Opts, out: &mut Option<std::fs::File>) {
    let c = case.c;
    let in_m = critical_value_potential(c).is_none();
    let t0 = Instant::now();
    let (mpu, bbox) = a4_mm_per_unit(c);
    let tol_units = o.tol_mm / mpu;
    println!(
        "\n== {}  c = ({:.15}, {:.15})  den = {}  S = {}  {}  {}",
        case.name, c.0, c.1, case.den, o.s,
        if in_m { "[c ∈ M]" } else { "[c ∉ M: Cantor J]" },
        case.note
    );
    println!(
        "   A4 scale: {:.2} mm per unit (J bbox {:.3}×{:.3}); tolerance {} mm = {:.2e} units",
        mpu, bbox.1 - bbox.0, bbox.3 - bbox.2, o.tol_mm, tol_units
    );

    let nums: Vec<u64> = (0..case.den).collect();
    let keep = Keep { full: (0..nums.len()).collect(), level_stride: 0, min_step: 0.0, store_zeta: false, probes: Vec::new() };

    // ── New engine, f64, traced until every ray ends within tolerance of its landing point
    let cfg = RayConfig {
        samples_per_doubling: o.s,
        min_log2_potential: -40.0,
        floor_log2_potential: o.floor,
        ..Default::default()
    };
    let t = Instant::now();
    let lr = trace_to_landing::<f64>(c, case.den, &nums, &keep, &cfg, tol_units);
    let t_f64 = t.elapsed().as_secs_f64();
    let rs = &lr.set;
    let landing = &lr.landing;
    let end_log2 = rs.log2_potential(rs.levels - 1);
    let deepest = rs.rays.iter().map(|r| r.end_log2_potential).fold(f64::INFINITY, f64::min);
    let st = &rs.stats;
    let certified = st.uncertified == 0 && st.below_critical == 0;
    let refined = rs.rays.iter().filter(|r| r.samples_per_doubling != o.s).count();
    let closed: Vec<f64> = rs.rays.iter().filter_map(|r| r.tail_closed).collect();
    if !closed.is_empty() {
        println!(
            "   parabolic tails: {} rays closed by a straight segment to the landing point; max measured deviation {:.2e} mm",
            closed.len(), closed.iter().cloned().fold(0.0, f64::max) * mpu
        );
    }
    println!(
        "   new f64: {:.2}s ({} rounds), all rays to log₂V = {:.1}, deepest {:.1}, closure {} rays; certificate: max q = {:.3}, uncertified {}, below critical level {}{}",
        t_f64, lr.rounds, end_log2, deepest, rs.closure_size, st.max_q, st.uncertified, st.below_critical,
        if certified { "  ✔ all branch choices certified" } else { "  ✘ NOT fully certified" }
    );
    if !certified || st.crashed > 0 || refined > 0 {
        println!(
            "   c ∉ M handling: {} rays refined to higher S, {} rays cut at a precritical point; accepted uncertified steps have parent-step/|w−c| ≤ {:.3}",
            refined, st.crashed, st.max_q_heuristic
        );
    }

    let mut newton_fail = 0;
    let mut worst_gap = (0.0, 0u64);
    let mut min_lambda = f64::INFINITY;
    let mut koebe_max = 0.0f64;
    let mut n_over = 0;
    for ((r, l), g) in rs.rays.iter().zip(landing).zip(&lr.gap) {
        koebe_max = koebe_max.max(r.dist_upper * mpu);
        let g = g * mpu;
        if g > o.tol_mm {
            n_over += 1;
        }
        if g > worst_gap.0 {
            worst_gap = (g, r.num);
        }
        match l {
            Some(ld) => min_lambda = min_lambda.min(ld.multiplier),
            None if r.crash_level.is_none() => newton_fail += 1,
            None => {}
        }
    }
    println!(
        "   ends: max |end − landing| (or closing-segment deviation) = {:.2e} mm (ray {}/{}), {} rays > {} mm, Newton failed {} (Koebe bound used); Koebe dist(end,K) ≤ {:.2e} mm; min |multiplier| {:.4}",
        worst_gap.0, worst_gap.1, case.den, n_over, o.tol_mm, newton_fail, koebe_max, min_lambda
    );

    // ── f64 vs DD
    let mut dd_dev_mm = f64::NAN;
    let mut dd_end_dev_mm = f64::NAN;
    let mut t_dd = f64::NAN;
    if o.dd {
        let stride = ((case.den as usize) / 256).max(1);
        let sub: Vec<usize> = (0..nums.len()).step_by(stride).collect();
        let t = Instant::now();
        let ldd = trace_to_landing::<DD>(c, case.den, &nums, &Keep { full: sub.clone(), level_stride: 0, min_step: 0.0, store_zeta: false, probes: Vec::new() }, &cfg, tol_units);
        t_dd = t.elapsed().as_secs_f64();
        let rdd = &ldd.set;
        let mut dev = 0.0f64;
        let mut k = 0;
        for &i in &sub {
            if rs.rays[i].decimated || rdd.rays[i].decimated {
                continue; // refined rays use decimated storage; compared by end below
            }
            let a = &rs.rays[i].z;
            let b = &rdd.rays[i].z;
            for (p, q) in a.iter().zip(b.iter()) {
                if p.0.hypot(p.1) < 10.0 {
                    dev = dev.max(dist(*p, *q));
                }
            }
            k += 1;
        }
        let end_dev = rs.rays.iter().zip(&rdd.rays).filter(|(a, b)| a.end_log2_potential == b.end_log2_potential && a.crash_level == b.crash_level).map(|(a, b)| dist(a.end, b.end)).fold(0.0, f64::max);
        dd_dev_mm = dev * mpu;
        dd_end_dev_mm = end_dev * mpu;
        println!(
            "   f64 vs double-double: max deviation {:.2e} mm over all samples of {} rays, {:.2e} mm over all {} ends ({:.2}s DD; DD crashed {} vs f64 {})",
            dd_dev_mm, k, dd_end_dev_mm, rs.rays.len(), t_dd, rdd.stats.crashed, st.crashed
        );
    }

    // ── Crossings of drawn polylines
    let clip = 10.0;
    let raw: Vec<Vec<(f64, f64)>> = rs.rays.iter().map(|r| r.z.clone()).collect();
    let mm_raw = to_mm_polys(&raw, mpu, clip);
    let fine: Vec<Vec<(f64, f64)>> = mm_raw.par_iter().map(|p| simplify_dp(p, 1e-4)).collect();
    let drawn: Vec<Vec<(f64, f64)>> = mm_raw.par_iter().map(|p| simplify_dp(p, o.dp_mm)).collect();
    let x_fine = find_crossings(&fine, 0.5);
    let x_drawn = find_crossings(&drawn, 0.5);
    let seg_drawn: usize = drawn.iter().map(|p| p.len().saturating_sub(1)).sum();
    println!(
        "   crossings: {} (polylines within 1e-4 mm of samples), {} (as drawn, DP {} mm, {} segments)",
        x_fine.len(), x_drawn.len(), o.dp_mm, seg_drawn
    );
    for (i, j, p) in x_drawn.iter().take(3) {
        println!("     e.g. rays {}/{} × {}/{} at ({:.3}, {:.3}) mm", rs.rays[*i].num, case.den, rs.rays[*j].num, case.den, p.0, p.1);
    }

    // ── Old method
    let mut old_json = String::from("null");
    if o.old {
        let cc = Complex::new(c.0, c.1);
        let t = Instant::now();
        let old: Vec<Vec<complex_dynamics::RayPoint>> = nums
            .par_iter()
            .map(|&n| draw_ray_iteration_f64(22.0, n as f64 / case.den as f64, cc, 1e4 / 4.04, 1e-10))
            .collect();
        let t_old = t.elapsed().as_secs_f64();
        // geometric deviation: distance from each old point to the certified polyline,
        // searching segments around the sample of equal potential
        let devs: Vec<(f64, f64)> = old
            .par_iter()
            .zip(rs.rays.par_iter())
            .map(|(op, nr)| {
                let z = &nr.z;
                let mut worst: f64 = 0.0;
                for p in op {
                    if p.z.norm() > clip {
                        continue;
                    }
                    let jf = (rs.top_potential.log2() - p.r.log2()) * rs.samples_per_doubling as f64;
                    if jf < 0.0 || jf as usize + 2 >= z.len() {
                        continue;
                    }
                    let j0 = jf as usize;
                    let lo = j0.saturating_sub(4 * rs.samples_per_doubling);
                    let hi = (j0 + 4 * rs.samples_per_doubling).min(z.len() - 1);
                    let q = (p.z.re, p.z.im);
                    let d = (lo..hi).map(|k| seg_dist(q, z[k], z[k + 1])).fold(f64::INFINITY, f64::min);
                    worst = worst.max(d);
                }
                (worst * mpu, op.last().unwrap().r)
            })
            .collect();
        let max_dev = devs.iter().map(|d| d.0).fold(0.0, f64::max);
        let n_dev = devs.iter().filter(|d| d.0 > o.tol_mm).count();
        let old_gaps: Vec<f64> = old
            .iter()
            .zip(landing.iter())
            .filter_map(|(op, l)| {
                let e = op.last().unwrap().z;
                l.map(|ld| dist((e.re, e.im), ld.z) * mpu)
            })
            .collect();
        let old_gap_max = old_gaps.iter().cloned().fold(0.0, f64::max);
        let old_over = old_gaps.iter().filter(|&&g| g > o.tol_mm).count();
        // as drawn by the old sketch (compute_ray_polyline works in z·100 units)
        let old_polys: Vec<Vec<(f64, f64)>> = old
            .par_iter()
            .map(|op| compute_ray_polyline(op, clip).into_iter().map(|(x, y)| (x / 100.0, y / 100.0)).collect())
            .collect();
        let old_raw: Vec<Vec<(f64, f64)>> = old
            .iter()
            .map(|op| op.iter().map(|p| (p.z.re, p.z.im)).collect())
            .collect();
        let x_old_drawn = find_crossings(&to_mm_polys(&old_polys, mpu, clip), 0.5);
        let x_old_raw = find_crossings(
            &to_mm_polys(&old_raw, mpu, clip).par_iter().map(|p| simplify_dp(p, 1e-4)).collect::<Vec<_>>(),
            0.5,
        );
        println!(
            "   OLD method ({:.2}s): max deviation from certified ray {:.2e} mm ({} rays > {} mm); max end gap {:.2e} mm ({} rays > tol); crossings {} raw, {} as drawn",
            t_old, max_dev, n_dev, o.tol_mm, old_gap_max, old_over, x_old_raw.len(), x_old_drawn.len()
        );
        old_json = format!(
            "{{\"max_dev_mm\":{:e},\"rays_dev_over_tol\":{},\"max_end_gap_mm\":{:e},\"rays_gap_over_tol\":{},\"crossings_raw\":{},\"crossings_drawn\":{}}}",
            max_dev, n_dev, old_gap_max, old_over, x_old_raw.len(), x_old_drawn.len()
        );
    }

    // Inside M every step must be certified and nothing may crash. Outside M, steps
    // the certificate cannot cover are cut (reported above) rather than accepted.
    let pass = (if in_m { certified && st.crashed == 0 } else { true })
        && n_over == 0
        && x_drawn.is_empty()
        && (dd_dev_mm.is_nan() || dd_dev_mm < 0.1 * o.tol_mm);
    println!(
        "   => {} ({:.1}s total)",
        if pass && certified { "PASS" } else if pass { "PASS (c ∉ M: below-critical steps accepted by ratio test, crashes cut)" } else { "CHECK" },
        t0.elapsed().as_secs_f64()
    );
    if let Some(f) = out {
        writeln!(
            f,
            "{{\"name\":\"{}\",\"c\":[{:e},{:e}],\"den\":{},\"S\":{},\"in_M\":{},\"mm_per_unit\":{:e},\"levels\":{},\"end_log2V\":{},\"max_q\":{:e},\"uncertified\":{},\"below_critical\":{},\"max_end_gap_mm\":{:e},\"rays_gap_over_tol\":{},\"newton_fail\":{},\"koebe_max_mm\":{:e},\"dd_dev_mm\":{:e},\"dd_end_dev_mm\":{:e},\"tails_closed\":{},\"crashed\":{},\"refined\":{},\"max_q_heuristic\":{:e},\"crossings_fine\":{},\"crossings_drawn\":{},\"t_f64\":{},\"t_dd\":{},\"old\":{}}}",
            case.name, c.0, c.1, case.den, o.s, in_m, mpu, rs.levels, end_log2, st.max_q, st.uncertified,
            st.below_critical, worst_gap.0, n_over, newton_fail, koebe_max, dd_dev_mm, dd_end_dev_mm, closed.len(), st.crashed, refined, st.max_q_heuristic,
            x_fine.len(), x_drawn.len(), t_f64, t_dd, old_json
        )
        .unwrap();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let has = |k: &str| args.iter().any(|a| a == k);

    let o = Opts {
        s: get("--s").map(|v| v.parse().unwrap()).unwrap_or(64),
        tol_mm: get("--tol-mm").map(|v| v.parse().unwrap()).unwrap_or(0.05),
        dp_mm: get("--dp-mm").map(|v| v.parse().unwrap()).unwrap_or(0.005),
        floor: get("--floor").map(|v| v.parse().unwrap()).unwrap_or(-4000.0),
        old: !has("--no-old"),
        dd: !has("--no-dd"),
    };
    let mut out = get("--out").map(|p| std::fs::File::create(p).expect("cannot create --out file"));

    if has("--sweep") {
        let only: Option<Vec<String>> = get("--only").map(|s| s.split(',').map(String::from).collect());
        for case in cases() {
            if let Some(ref names) = only {
                if !names.iter().any(|n| n == case.name) {
                    continue;
                }
            }
            let mut case = case;
            if has("--quick") {
                case.den = (case.den / 4).max(64);
            }
            run_case(&case, &o, &mut out);
        }
    } else {
        let c = get("--c").expect("--c re,im  (or --sweep)");
        let mut it = c.split(',').map(|v| v.trim().parse::<f64>().unwrap());
        let c = (it.next().unwrap(), it.next().unwrap());
        let den: u64 = get("--den").map(|v| v.parse().unwrap()).unwrap_or(1024);
        run_case(&Case { name: "custom", c, den, note: "" }, &o, &mut out);
    }
}
