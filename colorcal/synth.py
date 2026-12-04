"""Synthetic scans: rasterise a chart as if plotted with known pens.

Used by the tests and for dry runs of the pipeline without a plotter.  Each pen
layer is rasterised (supersampled, round caps) to a coverage mask; the page
reflectance is multiplied by ``1 - mask * (1 - ink)`` per layer, i.e. inks are
ideal transparent filters (Murray–Davies within a pen, multiplicative
overprints).  The page is placed on a larger white "scanner bed" with a small
rotation and offset, and written as an 8-bit sRGB image with DPI metadata.
"""
from __future__ import annotations

import math
from typing import Dict, Optional, Sequence, Tuple

import numpy as np
from PIL import Image, ImageDraw

from .chart import LABEL_LAYER, Chart
from .colorspace import hex_to_linear, linear_to_srgb


def render_scan(chart: Chart, inks: Dict[int, Tuple[Sequence[float], float]], *,
                dpi: float = 400, supersample: int = 2,
                paper: Sequence[float] = (0.86, 0.85, 0.82),
                bed_margin: float = 12.0, rotate_deg: float = 0.6,
                offset_mm: Tuple[float, float] = (4.0, 6.0),
                label_ink: Tuple[Sequence[float], float] = ((0.03, 0.03, 0.03), 0.35),
                noise: float = 0.004, seed: int = 0, scatter_mm: float = 0.0,
                path: Optional[str] = None) -> Image.Image:
    """``inks``: ``{pen index: (linear RGB of the ink on white, true width mm)}``.

    ``scatter_mm`` > 0 adds lateral light scatter in the paper (optical dot
    gain): with ink transmittance ``T`` (``T² = ink``), ``R = paper · T ·
    blur_σ(T)`` — light enters through the ink, spreads, exits through it.
    """
    W, H = chart.page_size
    ppm = dpi / 25.4
    bw, bh = W + 2 * bed_margin, H + 2 * bed_margin
    npx = (int(round(bw * ppm)), int(round(bh * ppm)))
    img = np.ones((npx[1], npx[0], 3), dtype=np.float32)
    # page area (paper) — rotate about page centre, then offset on the bed
    a = math.radians(rotate_deg)
    ca, sa = math.cos(a), math.sin(a)
    cx0, cy0 = W / 2, H / 2

    def to_px(x, y, k=1.0):
        dx, dy = x - cx0, y - cy0
        X = cx0 + dx * ca - dy * sa + bed_margin + offset_mm[0]
        Y = cy0 + dx * sa + dy * ca + bed_margin + offset_mm[1]
        return X * ppm * k, Y * ppm * k

    page_mask = Image.new("L", npx, 0)
    ImageDraw.Draw(page_mask).polygon([to_px(0, 0), to_px(W, 0), to_px(W, H), to_px(0, H)], fill=255)
    pm = np.asarray(page_mask, dtype=np.float32)[..., None] / 255
    trans = np.ones(img.shape, dtype=np.float32)   # product of layer factors

    geom, _ = chart.render()
    by_layer: Dict[int, list] = {}
    for prim in geom:
        if prim[0] == "S":
            by_layer.setdefault(prim[1], []).append(prim)
    pen_by_layer = {p.layer: i for i, p in enumerate(chart.pens)}
    ss = supersample
    for layer, prims in sorted(by_layer.items()):
        if layer == LABEL_LAYER:
            ink, width = label_ink
        else:
            ink, width = inks[pen_by_layer[layer]]
        ink = np.asarray(ink, dtype=np.float32)
        mask = Image.new("L", (npx[0] * ss, npx[1] * ss), 0)
        d = ImageDraw.Draw(mask)
        wpx = max(1.0, width * ppm * ss)
        r = max(0.5, wpx / 2 - 0.5)       # PIL fills polygon edges inclusively
        for _, _, pts, closed in prims:
            q = [to_px(x, y, ss) for x, y in pts]
            if closed:
                q = q + [q[0]]
            # Exact-width segment quads (PIL's wide lines are narrower when
            # diagonal) plus round caps/joins.
            for (xa, ya), (xb, yb) in zip(q[:-1], q[1:]):
                L = math.hypot(xb - xa, yb - ya)
                if L > 1e-9:
                    nx, ny = -(yb - ya) / L * r, (xb - xa) / L * r
                    d.polygon([(xa + nx, ya + ny), (xb + nx, yb + ny),
                               (xb - nx, yb - ny), (xa - nx, ya - ny)], fill=255)
            for (x, y) in (q if len(q) <= 4 or r > 1.5 else (q[0], q[-1])):
                d.ellipse([x - r, y - r, x + r, y + r], fill=255)
        bbox = mask.getbbox()
        if not bbox:
            continue
        x0, y0 = bbox[0] // ss, bbox[1] // ss
        x1, y1 = -(-bbox[2] // ss), -(-bbox[3] // ss)
        crop = mask.crop((x0 * ss, y0 * ss, x1 * ss, y1 * ss)).reduce(ss)
        m = np.asarray(crop, dtype=np.float32)[..., None] / 255
        trans[y0:y1, x0:x1] *= 1 - m * (1 - ink)
    if scatter_mm > 0:
        from scipy.ndimage import gaussian_filter
        T = np.sqrt(trans)
        trans = T * np.stack([gaussian_filter(T[..., c], scatter_mm * ppm) for c in range(3)], -1)
    img = img * (1 - pm) + pm * np.asarray(paper, dtype=np.float32) * trans
    if noise:
        img += np.random.default_rng(seed).normal(0, noise, img.shape).astype(np.float32)
    out = Image.fromarray(np.clip(np.round(linear_to_srgb(img) * 255), 0, 255).astype(np.uint8))
    if path:
        out.save(path, dpi=(dpi, dpi))
    out.info["dpi"] = (dpi, dpi)
    return out


def ink_from_hex(hexc: str):
    return hex_to_linear(hexc)
