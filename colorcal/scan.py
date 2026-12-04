"""Read a flatbed scan of a ColorSwatch chart.

1. Find the four corner fiducials and the orientation dot, fit a homography
   (chart mm -> scan px).
2. Sample every patch's inner window and average its *linear* reflectance
   (a plain mean: hatched patches are bimodal, and the scanner-integrated mean
   is exactly what an eye at a distance sees).
3. Normalise by paper white (fitted as a plane over the paper patches, so slow
   illumination falloff across the bed cancels) and convert to Lab.
4. Measure line widths across the isolated lines (FWHM of the absorbance
   profile) — the ground truth for the pen width.

The scan is assumed sRGB-encoded (scan with colour management off / as sRGB).
"""
from __future__ import annotations

import itertools
import math
import pathlib
from dataclasses import dataclass
from typing import Dict, List, Optional, Sequence, Tuple

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

from .chart import (FID_RADIUS, ORIENT_OFFSET, ORIENT_RADIUS, Chart, Patch)
from .colorspace import linear_to_hex, linear_to_lab, srgb_to_linear

Image.MAX_IMAGE_PIXELS = None   # 1200 dpi A3 scans are legitimately huge

SAMPLE_FRAC = 0.8         # patch window used for colour (centred)
WIDTH_HALF_WINDOW = 1.4   # mm either side of a width line


# ── loading ───────────────────────────────────────────────────────────────────

def load_scan(path) -> Tuple[np.ndarray, Optional[float]]:
    """Image as an ``(H, W, 3)`` float32 array of *encoded* values in [0, 1],
    and its DPI (or None).  16-bit TIFFs are read with ``tifffile`` if it is
    installed; Pillow reads 8-bit RGB."""
    path = pathlib.Path(path)
    dpi = None
    if path.suffix.lower() in (".tif", ".tiff"):
        try:
            import tifffile  # type: ignore
            arr = tifffile.imread(str(path))
            with Image.open(path) as im:
                dpi = _dpi(im)
            arr = np.asarray(arr)
            scale = 65535.0 if arr.dtype == np.uint16 else 255.0
            return (arr[..., :3].astype(np.float32) / scale), dpi
        except ImportError:
            pass
    with Image.open(path) as im:
        dpi = _dpi(im)
        if im.mode not in ("RGB", "RGBA"):
            im = im.convert("RGB")
        arr = np.asarray(im)[..., :3]
    return arr.astype(np.float32) / 255.0, dpi


def _dpi(im) -> Optional[float]:
    d = im.info.get("dpi")
    if d and d[0] and float(d[0]) > 30:
        return float(d[0])
    return None


# ── homography ────────────────────────────────────────────────────────────────

def fit_homography(src: Sequence[Sequence[float]], dst: Sequence[Sequence[float]]) -> np.ndarray:
    """Normalised DLT: 3x3 ``H`` with ``dst ~ H @ src``."""
    src, dst = np.asarray(src, float), np.asarray(dst, float)

    def norm(p):
        c = p.mean(0)
        s = math.sqrt(2) / np.mean(np.linalg.norm(p - c, axis=1))
        return np.array([[s, 0, -s * c[0]], [0, s, -s * c[1]], [0, 0, 1]])

    Ts, Td = norm(src), norm(dst)
    sh = (Ts @ np.c_[src, np.ones(len(src))].T).T
    dh = (Td @ np.c_[dst, np.ones(len(dst))].T).T
    A = []
    for (x, y, _), (u, v, _) in zip(sh, dh):
        A.append([-x, -y, -1, 0, 0, 0, u * x, u * y, u])
        A.append([0, 0, 0, -x, -y, -1, v * x, v * y, v])
    _, _, vt = np.linalg.svd(np.asarray(A))
    Hn = vt[-1].reshape(3, 3)
    Hm = np.linalg.inv(Td) @ Hn @ Ts
    return Hm / Hm[2, 2]


def apply_h(Hm: np.ndarray, pts) -> np.ndarray:
    pts = np.asarray(pts, float)
    ph = np.c_[pts.reshape(-1, 2), np.ones(pts.size // 2)] @ Hm.T
    return (ph[:, :2] / ph[:, 2:3]).reshape(pts.shape)


# ── fiducials ─────────────────────────────────────────────────────────────────

@dataclass
class Registration:
    H: np.ndarray                 # chart mm -> px
    px_per_mm: float
    fiducials_px: List[Tuple[float, float]]   # TL, TR, BR, BL
    orient_px: Tuple[float, float]
    rms_mm: float
    max_mm: float


def _luminance(img: np.ndarray) -> np.ndarray:
    return img[..., 0] * 0.2126 + img[..., 1] * 0.7152 + img[..., 2] * 0.0722


def _blobs(dark: np.ndarray):
    lab, n = ndimage.label(dark)
    if n == 0:
        return []
    idx = np.arange(1, n + 1)
    areas = ndimage.sum(np.ones_like(lab), lab, idx)
    coms = ndimage.center_of_mass(dark, lab, idx)
    slices = ndimage.find_objects(lab)
    out = []
    for a, (cy, cx), sl in zip(areas, coms, slices):
        h, w = sl[0].stop - sl[0].start, sl[1].stop - sl[1].start
        out.append({"area": float(a), "x": cx, "y": cy, "w": w, "h": h,
                    "fill": a / max(1, w * h), "aspect": w / max(1, h)})
    return out


def _round_blobs(blobs, radius_px):
    """Solid disks of about ``radius_px``: bbox diameter within ±20 %, and the
    area fills the bbox's inscribed ellipse (≈1; a square scores 1.27, a dashed
    or hatched patch well below 1).  Best matches first."""
    d = 2 * radius_px
    out = []
    for b in blobs:
        if not (0.8 * d < b["w"] < 1.2 * d and 0.8 * d < b["h"] < 1.2 * d):
            continue
        ell = b["area"] / (math.pi * b["w"] * b["h"] / 4)
        if 0.88 < ell < 1.12:
            out.append((abs(ell - 1) + abs(b["w"] + b["h"] - 2 * d) / (2 * d), b))
    return [b for _, b in sorted(out, key=lambda t: t[0])]


def _refine(img_lum: np.ndarray, x: float, y: float, r_px: float, paper: float) -> Tuple[float, float]:
    """Centroid of dark pixels in a window around (x, y) at full resolution."""
    rad = int(r_px * 1.6) + 2
    x0, y0 = max(0, int(x) - rad), max(0, int(y) - rad)
    win = img_lum[y0:int(y) + rad, x0:int(x) + rad]
    dark = win < 0.5 * paper
    lab, n = ndimage.label(dark)
    if n == 0:
        return x, y
    # keep the component nearest the window centre
    coms = ndimage.center_of_mass(dark, lab, range(1, n + 1))
    k = int(np.argmin([(cx + x0 - x) ** 2 + (cy + y0 - y) ** 2 for cy, cx in coms]))
    cy, cx = coms[k]
    return cx + x0, cy + y0


def register(img: np.ndarray, chart: Chart, dpi: Optional[float] = None,
             manual: Optional[Sequence[float]] = None) -> Registration:
    """Locate fiducials (or use ``manual`` = TL, TR, BR, BL [, orient] px)."""
    W, H = chart.page_size
    lum = _luminance(img)
    paper = float(np.percentile(lum, 90))
    src = list(chart.fiducials) + [chart.orient_dot]
    if manual is not None:
        pts = np.asarray(manual, float).reshape(-1, 2)
        dst = [tuple(p) for p in pts]
        src_used = src[:len(dst)]
        Hm = fit_homography(src_used, dst)
        ppm = _scale(Hm, W, H)
        return _finish(Hm, src_used, dst, ppm)

    ppm = dpi / 25.4 if dpi else img.shape[1] / (W + 20)
    step = max(1, int(round(ppm / 4)))
    small = lum[::step, ::step]
    s_ppm = ppm / step
    blobs = _blobs(small < 0.5 * paper)
    big = _round_blobs(blobs, FID_RADIUS * s_ppm)
    tiny = _round_blobs(blobs, ORIENT_RADIUS * s_ppm)
    if len(big) < 4:
        raise RuntimeError(f"found {len(big)} fiducial candidates (need 4); "
                           "check DPI (--dpi) or pass --fiducials")
    dw, dh = (W - 2 * 10.0) * s_ppm, (H - 2 * 10.0) * s_ppm
    target = sorted([dw, dw, dh, dh, math.hypot(dw, dh), math.hypot(dw, dh)])
    best, best_err = None, float("inf")
    for combo in itertools.combinations(big[:24], 4):
        ds = sorted(math.hypot(a["x"] - b["x"], a["y"] - b["y"])
                    for a, b in itertools.combinations(combo, 2))
        err = sum(abs(d - t) / t for d, t in zip(ds, target))
        if err < best_err:
            best, best_err = combo, err
    if best_err > 0.25:
        raise RuntimeError(f"fiducials do not form the expected rectangle (err {best_err:.2f}); "
                           "check DPI (--dpi) or pass --fiducials")
    # orientation: the tiny dot next to the top-left fiducial
    o_best, tl = None, None
    for t in tiny:
        for b in best:
            d = math.hypot(t["x"] - b["x"], t["y"] - b["y"]) / s_ppm
            if abs(d - ORIENT_OFFSET) < 3 and (o_best is None or abs(d - ORIENT_OFFSET) < o_best[0]):
                o_best, tl = (abs(d - ORIENT_OFFSET), t), b
    if tl is None:
        raise RuntimeError("orientation dot not found; pass --fiducials")
    o = o_best[1]
    ux, uy = o["x"] - tl["x"], o["y"] - tl["y"]          # page +x direction
    nrm = math.hypot(ux, uy)
    ux, uy = ux / nrm, uy / nrm
    rest = [b for b in best if b is not tl]

    def proj(b):
        dx, dy = b["x"] - tl["x"], b["y"] - tl["y"]
        return dx * ux + dy * uy, -dx * uy + dy * ux       # (along +x, along +y)

    tr = max(rest, key=lambda b: proj(b)[0] - abs(proj(b)[1]))
    bl = max(rest, key=lambda b: proj(b)[1] - abs(proj(b)[0]))
    br = [b for b in rest if b is not tr and b is not bl][0]
    coarse = [(b["x"] * step, b["y"] * step) for b in (tl, tr, br, bl)] + [(o["x"] * step, o["y"] * step)]
    radii = [FID_RADIUS * ppm] * 4 + [ORIENT_RADIUS * ppm]
    dst = [_refine(lum, x, y, r, paper) for (x, y), r in zip(coarse, radii)]
    Hm = fit_homography(src, dst)
    return _finish(Hm, src, dst, _scale(Hm, W, H))


def _scale(Hm, W, H) -> float:
    p = apply_h(Hm, [(0, 0), (W, 0), (0, H)])
    return float((np.linalg.norm(p[1] - p[0]) / W + np.linalg.norm(p[2] - p[0]) / H) / 2)


def _finish(Hm, src, dst, ppm) -> Registration:
    res = np.linalg.norm(apply_h(Hm, src) - np.asarray(dst), axis=1) / ppm
    fid = [tuple(map(float, d)) for d in dst[:4]]
    orient = tuple(map(float, dst[4])) if len(dst) > 4 else fid[0]
    return Registration(Hm, ppm, fid, orient, float(np.sqrt(np.mean(res ** 2))), float(res.max()))


# ── sampling ──────────────────────────────────────────────────────────────────

def window(patch: Patch, frac: float = SAMPLE_FRAC) -> Tuple[float, float, float, float]:
    x, y, w, h = patch.rect
    return (x + w * (1 - frac) / 2, y + h * (1 - frac) / 2, w * frac, h * frac)


def _sample(img: np.ndarray, reg: Registration, xs: np.ndarray, ys: np.ndarray) -> np.ndarray:
    """Nearest-pixel samples (linear RGB) at chart-mm grid ``xs × ys``."""
    X, Y = np.meshgrid(xs, ys)
    p = apply_h(reg.H, np.stack([X.ravel(), Y.ravel()], 1))
    ix = np.clip(np.round(p[:, 0]).astype(int), 0, img.shape[1] - 1)
    iy = np.clip(np.round(p[:, 1]).astype(int), 0, img.shape[0] - 1)
    return srgb_to_linear(img[iy, ix]).reshape(len(ys), len(xs), 3)


def sample_window(img, reg, win) -> Tuple[np.ndarray, np.ndarray]:
    x, y, w, h = win
    step = 1.0 / reg.px_per_mm
    xs = np.arange(x + step / 2, x + w, step)
    ys = np.arange(y + step / 2, y + h, step)
    v = _sample(img, reg, xs, ys).reshape(-1, 3)
    return v.mean(0), v.std(0)


def fit_white(points: List[Tuple[float, float]], values: np.ndarray):
    """Paper white as a plane a + b·x + c·y per channel (centred coordinates);
    returns a callable ``white(x, y) -> rgb``."""
    P = np.asarray(points, float)
    V = np.asarray(values, float)
    c = P.mean(0)
    if len(P) < 3:
        mean = V.mean(0)
        return lambda x, y: mean
    A = np.c_[np.ones(len(P)), P - c]
    coef, *_ = np.linalg.lstsq(A, V, rcond=1e-6)
    return lambda x, y: coef[0] + (x - c[0]) * coef[1] + (y - c[1]) * coef[2]


def line_width(img, reg, white, cx: float, y0: float, y1: float) -> dict:
    """FWHM width (mm) of a vertical line near chart x = ``cx``."""
    step_u = 0.5 / reg.px_per_mm
    us = np.arange(-WIDTH_HALF_WINDOW, WIDTH_HALF_WINDOW + 1e-9, step_u)
    ys = np.arange(y0, y1, 1.0 / reg.px_per_mm)
    v = _sample(img, reg, cx + us, ys) / white(cx, (y0 + y1) / 2)
    prof = 1 - v.mean(0)                        # absorbance-like, (n_u, 3)
    tails = np.abs(us) > WIDTH_HALF_WINDOW - 0.4
    base = np.median(prof[tails], axis=0)
    centre = np.abs(us) < 0.9
    depth = prof[centre].max(0) - base
    ch = int(np.argmax(depth))
    s = prof[:, ch] - base[ch]
    contrast = float(depth[ch])
    if contrast < 0.03:
        return {"width_mm": None, "contrast": contrast, "channel": ch}
    ci = np.where(centre)[0]
    k = ci[np.argmax(s[ci])]
    half = s[k] / 2
    i = k
    while i > 0 and s[i] > half:
        i -= 1
    left = us[i] + (half - s[i]) / (s[i + 1] - s[i]) * step_u if s[i + 1] != s[i] else us[i]
    j = k
    while j < len(s) - 1 and s[j] > half:
        j += 1
    right = us[j - 1] + (s[j - 1] - half) / (s[j - 1] - s[j]) * step_u if s[j - 1] != s[j] else us[j]
    return {"width_mm": float(right - left), "contrast": contrast, "channel": ch,
            "offset_mm": float((left + right) / 2)}


# ── measurement ───────────────────────────────────────────────────────────────

def measure(img: np.ndarray, chart: Chart, reg: Registration) -> dict:
    patches = chart.page_patches()
    raw = {}
    for p in patches:
        win = window(p)
        mean, std = sample_window(img, reg, win)
        raw[p.id] = (win, mean, std)
    paper = [p for p in patches if p.kind == "paper"]
    if not paper:
        raise RuntimeError("chart has no paper patches")
    pts = [(raw[p.id][0][0] + raw[p.id][0][2] / 2, raw[p.id][0][1] + raw[p.id][0][3] / 2) for p in paper]
    white = fit_white(pts, np.array([raw[p.id][1] for p in paper]))
    paper_abs = np.median([raw[p.id][1] for p in paper], axis=0)

    out = []
    for p in patches:
        win, mean, std = raw[p.id]
        cx, cy = win[0] + win[2] / 2, win[1] + win[3] / 2
        wht = white(cx, cy)
        rel = mean / wht
        rec = p.to_json()
        rec.update({"window": list(win), "rgb": rel.tolist(), "rgb_abs": mean.tolist(),
                    "std": (std / wht).tolist(), "lab": linear_to_lab(rel).tolist(),
                    "hex": linear_to_hex(rel)})
        if p.kind == "width_lines":
            x, y, w, h = p.rect
            ws = [line_width(img, reg, white, lx, y + 0.25 * h, y + 0.75 * h)
                  for lx in chart.width_line_xs(p)]
            good = [r["width_mm"] for r in ws if r["width_mm"]]
            rec["lines"] = ws
            rec["width_mm"] = float(np.median(good)) if good else None
            rec["width_spread"] = float(np.ptp(good)) if len(good) > 1 else None
        out.append(rec)
    return {"paper_abs": paper_abs.tolist(), "paper_lab_abs": linear_to_lab(paper_abs).tolist(),
            "patches": out}


# ── debug overlay ─────────────────────────────────────────────────────────────

def overlay(img: np.ndarray, chart: Chart, reg: Registration, meas: dict, path,
            max_width: int = 2000) -> None:
    """Downscaled scan with fiducials (red), sample windows (cyan, with a swatch
    of the measured colour), width profiles (magenta) and patch ids."""
    k = min(1.0, max_width / img.shape[1])
    step = max(1, int(round(1 / k)))
    small = img[::step, ::step]
    im = Image.fromarray(np.clip(small * 255, 0, 255).astype(np.uint8)).convert("RGB")
    d = ImageDraw.Draw(im)
    s = 1.0 / step

    def P(pts):
        return [tuple(q) for q in (apply_h(reg.H, pts) * s)]

    for (x, y) in reg.fiducials_px + [reg.orient_px]:
        r = FID_RADIUS * reg.px_per_mm * s * 1.3
        d.ellipse([x * s - r, y * s - r, x * s + r, y * s + r], outline=(255, 0, 0), width=3)
    by_id = {r["id"]: r for r in meas["patches"]}
    for p in chart.page_patches():
        rec = by_id[p.id]
        x, y, w, h = rec["window"]
        d.polygon(P([(x, y), (x + w, y), (x + w, y + h), (x, y + h)]), outline=(0, 200, 255))
        sw = min(w, h) * 0.35
        d.polygon(P([(x, y), (x + sw, y), (x + sw, y + sw), (x, y + sw)]),
                  fill=rec["hex"], outline=(0, 0, 0))
        tx, ty = P([(p.rect[0], p.rect[1] + p.rect[3] + 0.3)])[0]
        d.text((tx, ty), p.id.split("r", 1)[1] if "r" in p.id else p.id, fill=(255, 0, 128))
        if p.kind == "width_lines":
            for lx, ln in zip(chart.width_line_xs(p), rec.get("lines", [])):
                y0, y1 = p.rect[1] + 0.25 * p.rect[3], p.rect[1] + 0.75 * p.rect[3]
                d.polygon(P([(lx - WIDTH_HALF_WINDOW, y0), (lx + WIDTH_HALF_WINDOW, y0),
                             (lx + WIDTH_HALF_WINDOW, y1), (lx - WIDTH_HALF_WINDOW, y1)]),
                          outline=(255, 0, 255))
            if rec.get("width_mm"):
                tx, ty = P([(p.rect[0], p.rect[1] - 0.2)])[0]
                d.text((tx, ty - 10), f"{rec['width_mm']:.3f}mm", fill=(255, 0, 255))
    pathlib.Path(path).parent.mkdir(parents=True, exist_ok=True)
    im.save(path)
