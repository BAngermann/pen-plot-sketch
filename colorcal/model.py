"""Fit pen and overprint models to chart measurements.

Reflectances are paper-relative linear RGB (paper = 1).

Single pen (Yule–Nielsen):
    R(a) = ((1 - a) + a · P^(1/n))^n
``P`` is the ink's full-coverage reflectance and ``n`` the Yule–Nielsen factor
(optical dot gain: light entering paper beside a line exits under it).  The
*geometric* coverage ``a`` of each sample window is computed from the chart's
actual geometry stroked at the **scanned** line width: the scan is the ground
truth, so a sparse 5 % hatch that happens to put 1 or 2 lines into a window is
handled exactly.  Remaining deviations (ink spread, dash-start blobs, pen
skipping) are captured per ramp step as an effective coverage ``a_eff`` and
stored as a tone LUT ``c -> a``.

Overprint (Yule–Nielsen-modified Neugebauer, Demichel weights):
    R^(1/n) = Σ_S w_S(a) · P_S^(1/n),   w_S = Π_{i∈S} a_i · Π_{j∉S} (1 - a_j)
with the primaries ``P_S`` measured as solid overprints (in plot order).
"""
from __future__ import annotations

import itertools
import math
from typing import Dict, List, Optional, Tuple

import numpy as np
from scipy.optimize import least_squares, minimize_scalar
from shapely.geometry import LineString
from shapely.ops import unary_union

from penfill import rect_polygon
from penfill.tone import actual_coverage

from .chart import WIDTH_HATCH_PITCH, Chart, Patch, _floats
from .colorspace import delta_e2000, linear_to_hex, linear_to_lab

EPS = 1e-4
# Patch kinds never used for fitting, only to report prediction error.
HELD_OUT = ("validation", "grey", "neutral", "rich_black")


# ── geometry ──────────────────────────────────────────────────────────────────

def window_coverage(chart: Chart, patch: Patch, pen_idx: int, c: float,
                    width: float, win) -> float:
    """Union ink coverage of one ink inside the window ``win`` at line ``width``."""
    region = rect_polygon(*win)
    shapes = []
    for prim in chart.ink_geometry(patch, pen_idx, c):
        pts, closed = prim[2], prim[3]
        line = LineString(list(pts) + ([pts[0]] if closed else []))
        if line.distance(region) <= width:
            shapes.append(line.buffer(width / 2))
    if not shapes:
        return 0.0
    return min(1.0, unary_union(shapes).intersection(region).area / region.area)


# ── forward models ────────────────────────────────────────────────────────────

def yn_single(a, P, n):
    a = np.asarray(a, float)[..., None]
    P = np.clip(np.asarray(P, float), EPS, None)
    return ((1 - a) + a * P ** (1 / n)) ** n


def demichel(A: np.ndarray) -> np.ndarray:
    """(N, k) coverages -> (N, 2^k) Demichel weights, mask bit i = ink i."""
    A = np.atleast_2d(A)
    N, k = A.shape
    W = np.ones((N, 2 ** k))
    for m in range(2 ** k):
        for i in range(k):
            W[:, m] *= A[:, i] if (m >> i) & 1 else (1 - A[:, i])
    return W


def ynn(A: np.ndarray, primaries: np.ndarray, n: float) -> np.ndarray:
    """Yule–Nielsen Neugebauer: (N, k) coverages, (2^k, 3) primaries -> (N, 3)."""
    W = demichel(A)
    return (W @ np.clip(primaries, EPS, None) ** (1 / n)) ** n


def _lab(rgb):
    return linear_to_lab(np.clip(rgb, EPS, None))


def _invert_a(rgb_meas, f, lo=0.0, hi=1.0) -> float:
    """Coverage a in [lo, hi] whose prediction f(a) best matches ``rgb_meas`` (ΔE76)."""
    target = _lab(rgb_meas)
    res = minimize_scalar(lambda a: float(np.sum((_lab(f(a)) - target) ** 2)),
                          bounds=(lo, hi), method="bounded", options={"xatol": 1e-4})
    return float(res.x)


# ── measurement bookkeeping ──────────────────────────────────────────────────

def _records(meas: dict) -> Dict[str, dict]:
    return {r["id"]: r for r in meas["patches"]}


def _patch_of(chart: Chart, rec: dict) -> Patch:
    return next(p for p in chart.patches if p.id == rec["id"] and p.page == rec["page"])


def pen_widths(meas: dict, chart: Chart) -> Dict[int, Tuple[float, Optional[float], bool]]:
    """``{pen index: (width mm, spread, measured?)}`` from the width-line patches."""
    out = {}
    for rec in meas["patches"]:
        if rec["kind"] == "width_lines" and rec["inks"]:
            i = int(rec["inks"][0][0])
            if rec.get("width_mm"):
                out[i] = (rec["width_mm"], rec.get("width_spread"), True)
    for i, pen in enumerate(chart.pens):
        out.setdefault(i, (pen.width, None, False))
    return out


# ── single pen ────────────────────────────────────────────────────────────────

def fit_pen(chart: Chart, recs: List[dict], pen_idx: int, width: float,
            n_fixed: Optional[float] = None, P_fixed=None) -> dict:
    """Fit one pen from its single-ink records (solid/primary, ramp, width_hatch)."""
    method = chart.params["method"]
    tp = chart.tone_params(pen_idx)
    data = []   # (kind, c, a_win, rgb, rec)
    for rec in recs:
        if rec["kind"] not in ("solid", "primary", "ramp", "width_hatch"):
            continue
        p = _patch_of(chart, rec)
        c = float(rec["inks"][0][1])
        a = window_coverage(chart, p, pen_idx, c, width, rec["window"])
        data.append((rec["kind"], c, a, np.asarray(rec["rgb"]), rec))
    if not data:
        raise ValueError(f"no patches for pen {chart.pens[pen_idx].name}")
    solids = [d for d in data if d[0] in ("solid", "primary")]
    P0 = solids[0][3] if solids else min(data, key=lambda d: -d[2])[3]
    a_arr = np.array([d[2] for d in data])
    meas_lab = _lab(np.array([d[3] for d in data]))

    def unpack(x):
        n = n_fixed if n_fixed is not None else x[0]
        P = np.asarray(P_fixed) if P_fixed is not None else x[-3:]
        return n, P

    x0, lo, hi = [], [], []
    if n_fixed is None:
        x0 += [1.5]; lo += [1.0]; hi += [12.0]
    if P_fixed is None:
        x0 += list(np.clip(P0, 0.01, 1.0)); lo += [EPS] * 3; hi += [1.2] * 3
    # The solid patch pins the ink colour (weight 4); a soft-L1 loss keeps one
    # odd ramp step (near-touching lines, a skipping pen) from dragging it —
    # such deviations belong in the tone LUT, not in the ink colour.
    wts = np.array([4.0 if d[0] in ("solid", "primary") else 1.0 for d in data])[:, None]
    if x0:
        res = least_squares(
            lambda x: (wts * (_lab(yn_single(a_arr, unpack(x)[1], unpack(x)[0])) - meas_lab)).ravel(),
            x0, bounds=(lo, hi), loss="soft_l1", f_scale=1.0)
        n, P = unpack(res.x)
    else:
        n, P = n_fixed, np.asarray(P_fixed)
    pred = yn_single(a_arr, P, n)
    de = delta_e2000(_lab(pred), meas_lab)

    # tone LUT: effective coverage per ramp step, window-corrected to the patch average
    lut = [(0.0, 0.0, 0.0)]
    width_hatch = None
    for kind, c, a_win, rgb, rec in data:
        a_eff = _invert_a(rgb, lambda a: yn_single(a, P, n), 0.0, 1.0)
        if kind == "ramp":
            a_exp = actual_coverage(method, c, tp, width)
            gain = a_eff / a_win if a_win > 0.003 else 1.0
            lut.append((c, min(1.0, a_exp * gain), a_exp))
        elif kind == "width_hatch":
            width_hatch = a_eff * WIDTH_HATCH_PITCH / (a_win / (width / WIDTH_HATCH_PITCH)) \
                if a_win > 0 else None
    solid_c = float(chart.params["solid_coverage"])
    solid_a = [d[2] for d in solids]
    lut.append((solid_c, 1.0, min(1.0, solid_c * width / tp["width"])))
    lut.sort()
    lut_c = [x[0] for x in lut]
    lut_a = list(np.maximum.accumulate([x[1] for x in lut]))
    return {
        "name": chart.pens[pen_idx].name, "rgb": [float(v) for v in P],
        "lab": [float(v) for v in linear_to_lab(np.clip(P, EPS, None))], "hex": linear_to_hex(P),
        "n": float(n), "solid_coverage": float(np.mean(solid_a)) if solid_a else None,
        "width_hatch_mm": float(width_hatch) if width_hatch else None,
        "tone": {"n": float(n), "lut_c": lut_c, "lut_a": [float(v) for v in lut_a],
                 "lut_a_geom": [float(x[2]) for x in lut], "pen_width_drawn": tp["width"],
                 "de2000_mean": float(de.mean()), "de2000_max": float(de.max())},
        "patches": [{"id": d[4]["id"], "c": d[1], "a_win": d[2], "de2000": float(e)}
                    for d, e in zip(data, de)],
    }


def fit_single(meas: dict, chart: Chart) -> Dict[str, dict]:
    """Per-pen results for every pen with single-ink patches on the page."""
    widths = pen_widths(meas, chart)
    by_pen: Dict[int, List[dict]] = {}
    for rec in meas["patches"]:
        if len(rec["inks"]) == 1:
            by_pen.setdefault(int(rec["inks"][0][0]), []).append(rec)
    out = {}
    for i, recs in sorted(by_pen.items()):
        w, spread, measured = widths[i]
        res = fit_pen(chart, recs, i, w)
        res.update({"width_mm": float(w) if measured else None,
                    "width_spread": spread, "warnings": []})
        if not measured:
            res["warnings"].append("width not measured (low contrast?) — kept nominal")
        if res["solid_coverage"] is not None and res["solid_coverage"] < 0.97:
            res["warnings"].append(f"solid patch only {res['solid_coverage']:.0%} covered "
                                   "(pen narrower than assumed; ink colour extrapolated)")
        if res["tone"]["de2000_max"] > 3:
            res["warnings"].append(f"tone fit max ΔE2000 {res['tone']['de2000_max']:.1f}")
        out[chart.pens[i].name] = res
    return out


# ── overprint set ─────────────────────────────────────────────────────────────

def _mask(inks) -> int:
    m = 0
    for i, _ in inks:
        m |= 1 << int(i)
    return m


def _fill_primaries(measured: Dict[int, np.ndarray], k: int) -> Tuple[np.ndarray, List[int]]:
    P = np.ones((2 ** k, 3))
    estimated = []
    for m in range(1, 2 ** k):
        if m in measured:
            P[m] = measured[m]
            continue
        # largest measured sub-mask, times the remaining single inks
        subs = [s for s in measured if s & m == s]
        base = max(subs, key=lambda s: bin(s).count("1")) if subs else 0
        v = P[base].copy() if base else np.ones(3)
        for i in range(k):
            if (m >> i) & 1 and not (base >> i) & 1:
                v = v * measured.get(1 << i, np.ones(3))
        P[m] = v
        estimated.append(m)
    return P, estimated


def fit_set(meas: dict, chart: Chart) -> dict:
    """Fit a YNN overprint model from an overprint chart's measurements."""
    k = len(chart.pens)
    method = chart.params["method"]
    widths = pen_widths(meas, chart)
    recs = meas["patches"]
    measured = {_mask(r["inks"]): np.asarray(r["rgb"]) for r in recs if r["kind"] == "primary"}
    primaries, estimated = _fill_primaries(measured, k)

    # window-coverage of every ink of every ramp/pair/validation patch (n-independent)
    tones = [r for r in recs if r["kind"] in ("ramp", "pair") + HELD_OUT]
    geo = {}
    for r in tones:
        p = _patch_of(chart, r)
        for i, c in r["inks"]:
            i = int(i)
            a_win = window_coverage(chart, p, i, c, widths[i][0], r["window"])
            a_exp = actual_coverage(method, c, chart.tone_params(i), widths[i][0])
            geo[(r["id"], i)] = (a_win, a_exp)

    def pen_luts(n):
        luts = {}
        for i in range(k):
            pts = [(0.0, 0.0)]
            for r in tones:
                if r["kind"] == "ramp" and int(r["inks"][0][0]) == i:
                    c = float(r["inks"][0][1])
                    a_win, a_exp = geo[(r["id"], i)]
                    a_eff = _invert_a(np.asarray(r["rgb"]), lambda a: yn_single(a, primaries[1 << i], n))
                    pts.append((c, min(1.0, a_exp * (a_eff / a_win if a_win > 0.003 else 1.0))))
            pts.append((float(chart.params["solid_coverage"]), 1.0))
            pts.sort()
            luts[i] = ([p[0] for p in pts], list(np.maximum.accumulate([p[1] for p in pts])))
        return luts

    def coverages(r, luts, window_corrected=True):
        a = np.zeros(k)
        for i, c in r["inks"]:
            i = int(i)
            a[i] = np.interp(c, *luts[i])
            if window_corrected:
                a_win, a_exp = geo[(r["id"], i)]
                if a_exp > 0.003:
                    a[i] = min(1.0, a[i] * a_win / a_exp)
        return a

    def errors(n, kinds):
        luts = pen_luts(n)
        sel = [r for r in tones if r["kind"] in kinds]
        if not sel:
            return np.zeros(0), luts
        A = np.array([coverages(r, luts) for r in sel])
        pred = ynn(A, primaries, n)
        return delta_e2000(_lab(pred), _lab(np.array([r["rgb"] for r in sel]))), luts

    res = minimize_scalar(lambda n: float(np.mean(errors(n, ("ramp", "pair"))[0])),
                          bounds=(1.0, 10.0), method="bounded", options={"xatol": 1e-3})
    n = float(res.x)
    fit_de, luts = errors(n, ("ramp", "pair"))
    held = {kind: errors(n, (kind,))[0] for kind in HELD_OUT}

    def stats(de):
        if len(de) == 0:
            return None
        return {"mean": float(np.mean(de)), "p95": float(np.percentile(de, 95)),
                "max": float(np.max(de)), "count": int(len(de))}

    pens = []
    for i, pen in enumerate(chart.pens):
        P = primaries[1 << i]
        pens.append({"name": pen.name, "rgb": P.tolist(), "lab": _lab(P).tolist(),
                     "hex": linear_to_hex(P), "width_mm": widths[i][0],
                     "width_measured": widths[i][2], "angle": pen.angle,
                     "lut_c": luts[i][0], "lut_a": [float(v) for v in luts[i][1]]})
    model = {
        "method": method, "chart_id": meas.get("chart", {}).get("chart_id"),
        "plot_order": [p.name for p in chart.pens],
        "tone_params": {k_: v for k_, v in chart.tone_params(0).items()
                        if k_ not in ("width", "angle", "origin")},
        "solid_coverage": chart.params["solid_coverage"],
        "n": n, "pens": pens,
        "primaries": {format(m, f"0{k}b")[::-1]: primaries[m].tolist() for m in range(2 ** k)},
        "estimated_primaries": [format(m, f"0{k}b")[::-1] for m in estimated],
        "paper_lab_abs": meas.get("paper_lab_abs"),
        "mode": chart.params["mode"],
        "stats": dict({"fit": stats(fit_de)}, **{kind: stats(de) for kind, de in held.items()
                                                 if len(de)}),
        "warnings": ([f"pens share an angle: {sorted(set(a for a in [p.angle for p in chart.pens] if [q.angle for q in chart.pens].count(a) > 1))} — Demichel assumes independent screens"]
                     if len(set(p.angle for p in chart.pens)) < k else []),
    }
    if chart.params["mode"] == "cmyk":
        levels = [g / 100 for g in _floats(chart.params["grey_levels"])]
        model["grey_balance"] = grey_balance(model, sorted(set(levels + [0.1, 0.3, 0.5, 0.7, 0.9])))
    return model


def grey_balance(model: dict, levels) -> List[dict]:
    """CMY neutral axis (cmyk sets): for each C level, the M and Y that make
    the model's prediction neutral (minimum chroma), plus its Lab."""
    from scipy.optimize import minimize

    k = len(model["pens"])
    out = []
    for c in levels:
        def chroma(x):
            v = np.zeros(k)
            v[:3] = (c, x[0], x[1])
            lab = predict_lab(model, v[None])[0]
            return float(lab[1] ** 2 + lab[2] ** 2)
        best = min((minimize(chroma, x0, bounds=[(0, 1), (0, 1)]) for x0 in ([c, c], [c * 0.8, c * 0.8])),
                   key=lambda r: r.fun)
        v = np.zeros(k)
        v[:3] = (c, *best.x)
        out.append({"c": float(c), "m": float(best.x[0]), "y": float(best.x[1]),
                    "lab": predict_lab(model, v[None])[0].tolist(), "chroma": float(np.sqrt(best.fun))})
    return out


# ── using a fitted set ───────────────────────────────────────────────────────

def set_arrays(model: dict) -> Tuple[np.ndarray, float, List[Tuple[list, list]]]:
    k = len(model["pens"])
    P = np.ones((2 ** k, 3))
    for key, v in model["primaries"].items():
        P[int(key[::-1], 2)] = v
    luts = [(p["lut_c"], p["lut_a"]) for p in model["pens"]]
    return P, float(model["n"]), luts


def predict(model: dict, C) -> np.ndarray:
    """Nominal coverages (N, k) -> paper-relative linear RGB (N, 3)."""
    P, n, luts = set_arrays(model)
    C = np.atleast_2d(np.asarray(C, float))
    A = np.stack([np.interp(C[:, i], *luts[i]) for i in range(C.shape[1])], 1)
    return ynn(A, P, n)


def predict_lab(model: dict, C) -> np.ndarray:
    return _lab(predict(model, C))
