"""colorcal command line.  Run with vsketch's Python from the repo root:

    PY=~/.local/pipx/venvs/vsketch/bin/python
    $PY -m colorcal measure     --config ColorSwatch/cmyk/config/X.json --scan scan.tif
    $PY -m colorcal update-pens --measurements scan.measure/measurements.json --toml pens/Emott.toml
    $PY -m colorcal fit-set     --measurements scan.measure/measurements.json --name diamine-cmyk
    $PY -m colorcal report      --measurements scan.measure/measurements.json
    $PY -m colorcal separate    --set diamine-cmyk --image photo.jpg --out out/
    $PY -m colorcal synth       --config ColorSwatch/cmyk/config/X.json --out fake_scan.png

``measure`` never touches ``pens/``: inspect its overlay first, then commit
with ``update-pens`` / ``fit-set``.
"""
from __future__ import annotations

import argparse
import json
import pathlib
import sys

import numpy as np

from . import pens_io
from .chart import ChartPen, build_chart, load_config
from .colorspace import delta_e2000, hex_to_lab, linear_to_hex


def _chart_from_measurements(meas: dict):
    """Rebuild the chart exactly as plotted (pens/widths as recorded)."""
    pens = [ChartPen(**p) for p in meas["chart"]["pens"]]
    return build_chart(meas["config"], pens=pens)


def _layout_mismatch(meas: dict):
    """Share of inked patches that read as paper, and of paper patches that
    read as inked: a wrong config or page still registers (same fiducials)."""
    white = np.array([100.0, 0.0, 0.0])
    inked = [r for r in meas["patches"] if r["kind"] not in ("paper",)
             and (r["kind"].startswith("width") or max((c for _, c in r["inks"]), default=0) >= 0.1)]
    paper = [r for r in meas["patches"] if r["kind"] == "paper"]
    de = lambda r: float(np.linalg.norm(np.asarray(r["lab"]) - white))  # noqa: E731
    blank = np.mean([de(r) < 1.5 for r in inked]) if inked else 0.0
    dirty = np.mean([de(r) > 4.0 for r in paper]) if paper else 0.0
    return float(blank), float(dirty)


def cmd_measure(a):
    from .scan import load_scan, measure, overlay, register

    cfg = load_config(a.config)
    if a.page is not None:
        cfg["page_index"] = a.page
    chart = build_chart(cfg)
    img, dpi = load_scan(a.scan)
    dpi = a.dpi or dpi
    manual = [float(v) for v in a.fiducials.split(",")] if a.fiducials else None
    reg = register(img, chart, dpi, manual)
    meas = measure(img, chart, reg)
    meas.update({"chart": chart.summary(), "config": chart.params, "scan": str(a.scan),
                 "dpi": dpi, "px_per_mm": reg.px_per_mm,
                 "registration": {"rms_mm": reg.rms_mm, "max_mm": reg.max_mm,
                                  "fiducials_px": reg.fiducials_px, "orient_px": reg.orient_px}})
    out = pathlib.Path(a.out or (str(a.scan) + ".measure"))
    out.mkdir(parents=True, exist_ok=True)
    (out / "measurements.json").write_text(json.dumps(meas, indent=1))
    overlay(img, chart, reg, meas, out / "overlay.png")

    print(f"chart {chart.chart_id}  page {chart.page_index + 1}/{chart.n_pages}  "
          f"{reg.px_per_mm * 25.4:.0f} dpi  registration rms {reg.rms_mm:.3f} mm (max {reg.max_mm:.3f})")
    if reg.max_mm > 0.3:
        print("  WARNING: large registration residual — scan distorted or wrong fiducials")
    if chart.params.get("pen_width", 1) == 0:
        print("  NOTE: pen_width=0 used calibrated widths; they are recorded with the measurement")
    print(f"paper (absolute) Lab {np.round(meas['paper_lab_abs'], 1).tolist()}")
    blank, inked = _layout_mismatch(meas)
    if blank > 0.2 or inked > 0.2:
        print(f"  WARNING: {blank:.0%} of inked patches look blank and {inked:.0%} of paper patches "
              "look inked — is this the right config / page_index for this scan?")
    for rec in meas["patches"]:
        if rec["kind"] == "width_lines":
            pen = chart.pens[int(rec["inks"][0][0])]
            w = f"{rec['width_mm']:.3f} mm" if rec.get("width_mm") else "n/a (low contrast)"
            print(f"  width  {pen.name:<28} {w}  (drawn for {pen.width:.2f})")
    for rec in meas["patches"]:
        if rec["kind"] in ("solid",) or (rec["kind"] == "primary" and len(rec["inks"]) == 1):
            pen = chart.pens[int(rec["inks"][0][0])]
            print(f"  solid  {pen.name:<28} {rec['hex']}  Lab {np.round(rec['lab'], 1).tolist()}")
    print(f"\nwrote {out / 'measurements.json'}\ninspect {out / 'overlay.png'} before update-pens / fit-set")


def _single_results(meas):
    from .model import fit_single

    chart = _chart_from_measurements(meas)
    return chart, fit_single(meas, chart)


def cmd_update_pens(a):
    meas = json.loads(pathlib.Path(a.measurements).read_text())
    chart, results = _single_results(meas)
    if a.only:
        keep = set(a.only.split(","))
        results = {k: v for k, v in results.items() if k in keep or k.split(": ")[-1] in keep}
    log = pens_io.update_pens(results, a.toml, config=a.config, new_config=a.new_config,
                              dry_run=a.dry_run, chart_id=meas["chart"]["chart_id"],
                              method=chart.params["method"])
    print(f"{'pen':<28} {'old':>8} {'new':>8} {'ΔE00':>6}  width old -> new    n   fit ΔE")
    for row in log:
        res = results.get(row["name"]) or next(v for k, v in results.items() if k.endswith(row["name"]))
        de = (f"{float(delta_e2000(hex_to_lab(row['old_color']), res['lab'])):6.1f}"
              if row["old_color"] else "   new")
        print(f"{row['name']:<28} {row['old_color'] or '-':>8} {row['color']:>8} {de}  "
              f"{row['old_width'] or '-':>7} -> {row['width']:<8} {res['n']:4.2f}  "
              f"{res['tone']['de2000_mean']:.2f}")
        for w in res.get("warnings", []):
            print(f"    ! {w}")
    print("(dry run — nothing written)" if a.dry_run else f"wrote {a.toml} and its sidecar")


def cmd_fit_set(a):
    from .model import fit_set

    meas = json.loads(pathlib.Path(a.measurements).read_text())
    chart = _chart_from_measurements(meas)
    if chart.params["mode"] not in ("overprint", "cmyk"):
        sys.exit("fit-set needs an overprint or cmyk chart")
    model = fit_set(meas, chart)
    model["name"] = a.name
    s = model["stats"]
    print(f"Yule–Nielsen n = {model['n']:.2f}")
    for k, v in s.items():
        if v:
            print(f"  {k:<10} ΔE00 mean {v['mean']:.2f}  p95 {v['p95']:.2f}  max {v['max']:.2f}  (n={v['count']})")
    for p in model["pens"]:
        print(f"  {p['name']:<24} {p['hex']}  width {p['width_mm']:.3f} mm  "
              f"tone {[round(x, 2) for x in p['lut_a']]}")
    if model.get("grey_balance"):
        print("  CMY grey balance (model):  C -> M, Y   (residual chroma)")
        for g in model["grey_balance"]:
            print(f"    {g['c']:.2f} -> {g['m']:.2f}, {g['y']:.2f}   L*={g['lab'][0]:.1f}  C*={g['chroma']:.1f}")
    for w in model["warnings"]:
        print(f"  ! {w}")
    if model["estimated_primaries"]:
        print(f"  {len(model['estimated_primaries'])} primaries estimated (not on chart)")
    if a.dry_run:
        print("(dry run — nothing written)")
    elif a.out:
        pathlib.Path(a.out).write_text(json.dumps(model, indent=2) + "\n")
        print(f"wrote {a.out}")
    else:
        print(f"wrote {pens_io.save_set(model, a.name)}")


def cmd_report(a):
    from PIL import Image, ImageDraw

    from .model import _lab, fit_set, fit_single, pen_widths, set_arrays, window_coverage, ynn, yn_single

    meas = json.loads(pathlib.Path(a.measurements).read_text())
    chart = _chart_from_measurements(meas)
    preds = {}
    if chart.params["mode"] == "single":
        res = fit_single(meas, chart)
        for name, r in res.items():
            for p in r["patches"]:
                preds[p["id"]] = (yn_single(p["a_win"], r["rgb"], r["n"]), p["de2000"])
    else:
        model = fit_set(meas, chart)
        P, n, _ = set_arrays(model)
        widths = pen_widths(meas, chart)
        for rec in meas["patches"]:
            if rec["kind"] in ("paper", "width_lines", "width_hatch"):
                continue
            patch = next(p for p in chart.patches if p.id == rec["id"])
            A = np.zeros((1, len(chart.pens)))
            for i, c in rec["inks"]:
                A[0, int(i)] = window_coverage(chart, patch, int(i), c, widths[int(i)][0], rec["window"])
            pr = ynn(A, P, n)[0]
            preds[rec["id"]] = (pr, float(delta_e2000(_lab(pr), rec["lab"])))
    recs = [r for r in meas["patches"] if r["id"] in preds]
    cols = max(r["col"] for r in recs) + 1
    rows = max(r["row"] for r in recs) + 1
    cs = 56
    im = Image.new("RGB", (cols * cs, rows * cs), "white")
    d = ImageDraw.Draw(im)
    for r in recs:
        pr, de = preds[r["id"]]
        x, y = r["col"] * cs, r["row"] * cs
        d.rectangle([x + 2, y + 2, x + cs // 2, y + cs - 14], fill=r["hex"])
        d.rectangle([x + cs // 2, y + 2, x + cs - 2, y + cs - 14], fill=linear_to_hex(np.ravel(pr)))
        d.text((x + 4, y + cs - 13), f"{de:.1f}", fill=(200, 0, 0) if de > 2 else (0, 0, 0))
    out = pathlib.Path(a.out or pathlib.Path(a.measurements).with_name("report.png"))
    im.save(out)
    des = np.array([v[1] for v in preds.values()])
    print(f"left = measured, right = model; ΔE00 mean {des.mean():.2f}, max {des.max():.2f}\nwrote {out}")


def cmd_separate(a):
    from PIL import Image

    from .colorspace import linear_to_srgb
    from .model import predict
    from .separate import apply_lut, build_lut

    model = pens_io.load_set(a.set)
    im = Image.open(a.image).convert("RGB")
    im.thumbnail((a.size, a.size))
    rgb = np.asarray(im, dtype=float) / 255
    lut = build_lut(model, grid=a.grid, ink_limit=a.ink_limit, max_inks=a.max_inks)
    cov = apply_lut(lut, rgb)
    out = pathlib.Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    np.save(out / "coverages.npy", cov)
    for i, p in enumerate(model["pens"]):
        Image.fromarray((255 - np.clip(cov[..., i], 0, 1) * 255).astype(np.uint8)).save(
            out / f"{i + 1}_{p['name'].replace('/', '_').replace(' ', '_')}.png")
    sim = predict(model, cov.reshape(-1, cov.shape[-1])).reshape(rgb.shape)
    both = np.concatenate([rgb, linear_to_srgb(np.clip(sim, 0, 1))], axis=1)
    Image.fromarray((both * 255).astype(np.uint8)).save(out / "preview.png")
    print(f"wrote {len(model['pens'])} coverage maps and preview.png (left: input, right: predicted) to {out}")


def cmd_synth(a):
    from .colorspace import hex_to_linear
    from .synth import render_scan

    cfg = load_config(a.config)
    chart = build_chart(cfg)
    w = a.width
    inks = {i: (hex_to_linear(p.color), w or p.width) for i, p in enumerate(chart.pens)}
    render_scan(chart, inks, dpi=a.dpi, path=a.out)
    print(f"wrote synthetic scan {a.out} ({a.dpi} dpi, chart {chart.chart_id})")


def main(argv=None):
    ap = argparse.ArgumentParser(prog="colorcal", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)

    s = sub.add_parser("measure", help="read a scan; writes measurements + overlay only")
    s.add_argument("--config", required=True, help="ColorSwatch config JSON the chart was plotted with")
    s.add_argument("--scan", required=True)
    s.add_argument("--page", type=int, help="override page_index")
    s.add_argument("--dpi", type=float, help="scan resolution if missing from the file")
    s.add_argument("--fiducials", help="manual px: TLx,TLy,TRx,TRy,BRx,BRy,BLx,BLy[,orientx,orienty]")
    s.add_argument("--out", help="output dir (default <scan>.measure)")
    s.set_defaults(func=cmd_measure)

    s = sub.add_parser("update-pens", help="write measured colours/widths into a pen TOML + sidecar")
    s.add_argument("--measurements", required=True)
    s.add_argument("--toml", required=True, help="e.g. pens/Emott.toml or pens/Diamine.toml")
    s.add_argument("--config", help="pen_config name inside the TOML (default: first / file stem)")
    s.add_argument("--new-config", action="store_true", help="create the TOML if missing")
    s.add_argument("--only", help="comma-separated pen names to update")
    s.add_argument("--dry-run", action="store_true")
    s.set_defaults(func=cmd_update_pens)

    s = sub.add_parser("fit-set", help="fit an overprint (YNN) model from an overprint chart")
    s.add_argument("--measurements", required=True)
    s.add_argument("--name", required=True)
    s.add_argument("--out", help="write the model here instead of pens/calibration/sets/")
    s.add_argument("--dry-run", action="store_true")
    s.set_defaults(func=cmd_fit_set)

    s = sub.add_parser("report", help="PNG of measured vs predicted patches")
    s.add_argument("--measurements", required=True)
    s.add_argument("--out")
    s.set_defaults(func=cmd_report)

    s = sub.add_parser("separate", help="separate an image with a fitted set (sanity check)")
    s.add_argument("--set", required=True, help="set name (pens/calibration/sets) or JSON path")
    s.add_argument("--image", required=True)
    s.add_argument("--out", required=True)
    s.add_argument("--size", type=int, default=300)
    s.add_argument("--grid", type=int, default=9)
    s.add_argument("--ink-limit", type=float)
    s.add_argument("--max-inks", type=int)
    s.set_defaults(func=cmd_separate)

    s = sub.add_parser("synth", help="render a synthetic scan of a chart (pipeline dry run)")
    s.add_argument("--config", required=True)
    s.add_argument("--out", required=True)
    s.add_argument("--dpi", type=float, default=600)
    s.add_argument("--width", type=float, help="true pen width (default: drawn width)")
    s.set_defaults(func=cmd_synth)

    a = ap.parse_args(argv)
    a.func(a)


if __name__ == "__main__":
    main()
