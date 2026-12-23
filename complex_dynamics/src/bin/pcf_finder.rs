//! Finds post-critically finite parameters (centres of hyperbolic components and
//! Misiurewicz points) and writes a `rays` preset for each. See `complex_dynamics::pcf`
//! for the method.

use anyhow::{Context, bail, ensure};
use complex_dynamics::exray::julia_bbox;
use complex_dynamics::{oriented_page, params_dir};
use complex_dynamics::pcf::{Finder, PcfPoint, external_angles};
use num_integer::Integer;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::PathBuf;
use whiskers::prelude::{PageSize, Unit};

const USAGE: &str = "\
Write `rays` presets for post-critically finite parameters of z² + c.

usage: pcf_finder TYPE... [options]        (run from complex_dynamics/)

TYPE is n,p: preperiod and period of the critical point 0. Each may be a range.
  0,3        centres of the period-3 components (rabbit, airplane)
  0,1-5      centres of periods 1 to 5
  2,2        Misiurewicz points of preperiod 2, period 2 (c = i)
  2-4,1-3    all Misiurewicz types in that range
n = 1 does not occur. Of each conjugate pair only the point with Im c > 0 is kept.

options:
  --template NAME     take all other settings from the rays preset NAME; its page is
                      turned to portrait or landscape to match the bounding box of J
  --set KEY=JSON      set one more preset entry, e.g. --set line_opacity=0.1
  --suffix TEXT       append TEXT to the preset names
  --denominator N     aim for this many external rays [template's, else 2048]; the
                      largest multiple 2^k·D ≤ N of the angles' denominator D is used
  --max-angle-den N   search external angles with denominators up to N [4096]
  --out-dir DIR       where the presets go [parameters/rays]
  --force             overwrite existing presets
  --dry-run           only list the points";

/// The `denominator` slider of `rays` ends here.
const MAX_RAYS_DENOMINATOR: u64 = 2048;

/// "3" or "1-5"
fn parse_range(s: &str) -> anyhow::Result<std::ops::RangeInclusive<usize>> {
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    let (a, b) = (a.trim().parse()?, b.trim().parse()?);
    ensure!(a <= b, "empty range {s}");
    Ok(a..=b)
}

fn parse_type(s: &str) -> anyhow::Result<Vec<(usize, usize)>> {
    let (n, p) = s.split_once(',').with_context(|| format!("'{s}' is not of the form n,p"))?;
    let parse = |x| parse_range(x).with_context(|| format!("cannot read type '{s}'"));
    let (n, p) = (parse(n)?, parse(p)?);
    ensure!(*p.start() >= 1, "'{s}': the period must be at least 1");
    Ok(n.flat_map(|n| p.clone().map(move |p| (n, p))).collect())
}

/// External denominator for rays through all `angles`: the largest 2^k·D ≤ target (or D
/// itself), D their common denominator. If D is too large for `rays`, its odd part is
/// enough in density mode, which bisects the angles. None if that is too large as well.
fn ray_denominator(angles: &[(u64, u64)], target: u64) -> Option<u64> {
    let full = angles.iter().fold(1, |l, a| l.lcm(&a.1));
    let odd = full >> full.trailing_zeros();
    let mut d = [full, odd].into_iter().find(|&d| d <= MAX_RAYS_DENOMINATOR)?;
    while 2 * d <= target {
        d *= 2;
    }
    Some(d)
}

fn preset(pt: &PcfPoint, angles: Option<&[(u64, u64)]>, template: &Map<String, Value>, target: u64) -> (Map<String, Value>, u64) {
    let mut m = template.clone();
    let (re, im) = pt.c_f64();
    let den = angles.and_then(|a| ray_denominator(a, target)).unwrap_or(target);
    m.insert("c_real".into(), json!(re));
    m.insert("c_imaginary".into(), json!(im));
    m.insert("denominator".into(), json!(den));
    m.insert("priority_angles".into(), json!(angles.map(|a| fractions(a, "/", ",")).unwrap_or_default()));
    if pt.n > 0 {
        // a dendrite: no bounded Fatou components
        m.insert("interior_denominator".into(), json!(0));
        // Rays through preimages of 0 pass it within f64 rounding at some of these c
        // (e.g. −2): f64 tracing then refines for seconds and cuts them
        m.insert("double_double".into(), json!(true));
    } else {
        m.entry("interior_denominator").or_insert(json!(16));
    }
    (m, den)
}

/// Turn the preset's page to the orientation of J. Returns a remark for the listing.
fn orient(m: &mut Map<String, Value>, c: (f64, f64)) -> anyhow::Result<Option<String>> {
    let Some(page) = m.get("page_size").filter(|v| !v.is_null()) else { return Ok(None) };
    let page: PageSize = serde_json::from_value(page.clone()).context("page_size")?;
    let bbox = julia_bbox(c);
    let page = oriented_page(page, bbox);
    m.insert("page_size".into(), serde_json::to_value(page)?);
    let mut note = page.to_string();
    let num = |k: &str| m.get(k).and_then(Value::as_f64);
    if let Some(scale) = num("scale") {
        // half the page minus the margin; z = 0 is at the page centre
        let room = |px: f64, k: &str| px / 2.0 - num(k).unwrap_or(0.0) * f64::from(1.0 * Unit::Cm);
        let (w, h) = page.to_pixels();
        if bbox.1 * scale > room(w, "margin_x_cm") || bbox.3 * scale > room(h, "margin_y_cm") {
            note += ", J cropped";
        }
    }
    Ok(Some(note))
}

fn fractions(a: &[(u64, u64)], slash: &str, sep: &str) -> String {
    a.iter().map(|&(a, b)| if b == 1 { a.to_string() } else { format!("{a}{slash}{b}") }).collect::<Vec<_>>().join(sep)
}

fn main() -> anyhow::Result<()> {
    let mut types: Vec<(usize, usize)> = Vec::new();
    let (mut template_name, mut denominator, mut out_dir) = (None::<String>, None::<u64>, params_dir("rays"));
    let (mut max_angle_den, mut force, mut dry_run) = (4096u64, false, false);
    let (mut suffix, mut extra) = (String::new(), Map::new());
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--template" => template_name = Some(value()?),
            "--denominator" => denominator = Some(value()?.parse().context("--denominator")?),
            "--max-angle-den" => max_angle_den = value()?.parse().context("--max-angle-den")?,
            "--out-dir" => out_dir = PathBuf::from(value()?),
            "--suffix" => suffix = value()?,
            "--set" => {
                let v = value()?;
                let (k, j) = v.split_once('=').with_context(|| format!("--set {v}: expected KEY=JSON"))?;
                extra.insert(k.into(), serde_json::from_str(j).with_context(|| format!("--set {v}"))?);
            }
            "--force" => force = true,
            "--dry-run" => dry_run = true,
            _ if a.starts_with('-') => bail!("unknown option {a}\n\n{USAGE}"),
            _ => types.extend(parse_type(&a)?),
        }
    }
    if types.is_empty() {
        bail!("no type given\n\n{USAGE}");
    }
    let mut seen = HashSet::new();
    types.retain(|t| seen.insert(*t));

    let mut template: Map<String, Value> = match &template_name {
        Some(name) => {
            let path = params_dir("rays").join(format!("{name}.json"));
            let text = std::fs::read_to_string(&path).with_context(|| format!("template {}", path.display()))?;
            serde_json::from_str(&text).with_context(|| format!("template {}", path.display()))?
        }
        None => Map::new(),
    };
    template.extend(extra);
    let target = denominator
        .or_else(|| template.get("denominator").and_then(Value::as_u64).filter(|&d| d > 0))
        .unwrap_or(MAX_RAYS_DENOMINATOR);
    ensure!((1..=MAX_RAYS_DENOMINATOR).contains(&target), "--denominator must be between 1 and {MAX_RAYS_DENOMINATOR}");
    if !dry_run {
        std::fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    }

    let mut finder = Finder::default();
    let (mut written, mut kept, mut no_angles) = (0, 0, 0);
    for (n, p) in types {
        let points = finder.find(n, p)?;
        match n {
            0 => println!("\ncentres of period {p}: {}", points.len()),
            1 => println!("\npreperiod 1, period {p}: none exist"),
            _ => println!("\nMisiurewicz points of preperiod {n}, period {p}: {}", points.len()),
        }
        for (i, pt) in points.iter().enumerate() {
            let angles = external_angles(pt, max_angle_den)?;
            let (mut m, den) = preset(pt, angles.as_deref(), &template, target);
            // the smallest angle identifies the point: rays land at one point only
            let id = match &angles {
                Some(a) => fractions(&a[..1], "-", ""),
                None => format!("no{}", i + 1),
            };
            let name = if n == 0 { format!("centre_p{p}_{id}{suffix}") } else { format!("mis_n{n}p{p}_{id}{suffix}") };
            let (re, im) = pt.c_f64();
            let mut note = match &angles {
                Some(a) => format!("angles {}", fractions(a, "/", ", ")),
                None => {
                    no_angles += 1;
                    "angles not found".into()
                }
            };
            if let Some(page) = orient(&mut m, (re, im))? {
                note += &format!("  [{page}]");
            }
            if let Some(a) = &angles {
                if a.iter().any(|x| den % (x.1 >> x.1.trailing_zeros()) != 0) {
                    note += " (not among the rays drawn)";
                } else if a.iter().any(|x| den % x.1 != 0) {
                    note += " (drawn only in density mode)";
                }
            }
            if !dry_run {
                let path = out_dir.join(format!("{name}.json"));
                if path.exists() && !force {
                    kept += 1;
                    note += "  [exists, kept]";
                } else {
                    std::fs::write(&path, serde_json::to_string_pretty(&m)? + "\n")
                        .with_context(|| format!("cannot write {}", path.display()))?;
                    written += 1;
                }
            }
            println!("  {name:<24} c = {re:>19.16} {im:+.16}i  den {den:<5} {note}");
        }
    }
    println!();
    if no_angles > 0 {
        println!("{no_angles} points have no external angle with denominator ≤ {max_angle_den}; try a larger --max-angle-den.");
    }
    if dry_run {
        println!("dry run: nothing written");
    } else {
        println!("{written} presets written to {}", out_dir.display());
        if kept > 0 {
            println!("{kept} existing presets kept (--force overwrites them)");
        }
    }
    Ok(())
}
