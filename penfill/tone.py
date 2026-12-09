"""Density-controlled fills: render a polygon at a *nominal coverage*.

A tone method turns a coverage ``c`` (fraction of the area that should be
inked, given the pen width ``w``) into strokes.  ``c`` is either a float
(uniform tone — what calibration charts use) or a callable ``c(x, y)`` (a tone
field, for image sketches).  All lengths are in drawing units (mm by
convention); angles in degrees.

Nominal coverage is *geometric*: it assumes the pen lays exactly ``w`` of ink.
Real pens differ — the scanned line width is the ground truth, and
:func:`actual_coverage` re-derives the geometric coverage for a measured width
so the calibration (``colorcal``) can separate "the line is wider than
assumed" from optical dot gain.

Methods (``TONE_METHODS``):

``hatch``       parallel lines at pitch ``p = w / c``.
``crosshatch``  two perpendicular hatches; each at ``c1 = 1 - sqrt(1 - c)`` so
                the union covers ``c``.
``stipple``     ink dots of diameter ``dot_scale * w`` on a hex lattice whose
                spacing gives coverage ``c`` (a dot is a circle of radius
                ``(d - w) / 2``).
``squiggle``    carrier lines at fixed pitch; a sine of growing amplitude adds
                ink length until the laid ink matches ``c``.
``ed_dash``     lines at fixed pitch ``ed_pitch``, cut into cells of length
                ``ed_cell``; error diffusion over the cells picks which are
                inked, runs of inked cells become dashes.  ``ed_kernel``:
                ``"1d"`` (strict scanline: error stays on its line), ``"fs"``
                (Floyd–Steinberg) or ``"jjn"`` (Jarvis–Judice–Ninke).
                ``min_dash`` (mm) with ``min_dash_pct`` (%) asks that at most
                that share of dashes be shorter; ``ed_vary_pitch`` widens the
                line spacing in light tones to achieve it (up to
                ``ed_max_pitch``), short dashes beyond the share are dropped.

Common params: ``width`` (pen width, required), ``angle`` (deg), ``origin``.
"""
from __future__ import annotations

import math
from functools import lru_cache
from typing import Callable, Dict, List, Sequence, Tuple, Union

import numpy as np
from shapely.geometry import LineString, Point, Polygon
from shapely.prepared import prep

from .geometry import Geometry, clip_polyline

Coverage = Union[float, Callable[[float, float], float]]

TONE_METHODS = ["hatch", "crosshatch", "stipple", "squiggle", "ed_dash"]
ED_KERNELS = ["1d", "fs", "jjn"]

# (dy, dx, weight) — dy is the next line, dx along the line.
_KERNELS = {
    "1d": [(0, 1, 1.0)],
    "fs": [(0, 1, 7 / 16), (1, -1, 3 / 16), (1, 0, 5 / 16), (1, 1, 1 / 16)],
    "jjn": [(0, 1, 7 / 48), (0, 2, 5 / 48),
            (1, -2, 3 / 48), (1, -1, 5 / 48), (1, 0, 7 / 48), (1, 1, 5 / 48), (1, 2, 3 / 48),
            (2, -2, 1 / 48), (2, -1, 3 / 48), (2, 0, 5 / 48), (2, 1, 3 / 48), (2, 2, 1 / 48)],
}

HEX_PACKING = math.pi / (2 * math.sqrt(3))   # max coverage of touching dots on a hex lattice


# ── helpers ────────────────────────────────────────────────────────────────────

def _frame(poly: Polygon, angle_deg: float, origin) -> Tuple[float, float, float, float, float, float, float, float]:
    """Bounds of ``poly`` in the line frame (u along lines, v across)."""
    a = math.radians(angle_deg)
    ca, sa = math.cos(a), math.sin(a)
    ox, oy = origin
    minx, miny, maxx, maxy = poly.bounds
    corners = [(minx, miny), (maxx, miny), (maxx, maxy), (minx, maxy)]
    us = [(x - ox) * ca + (y - oy) * sa for x, y in corners]
    vs = [-(x - ox) * sa + (y - oy) * ca for x, y in corners]
    return min(us), max(us), min(vs), max(vs), ca, sa, ox, oy


def _to_xy(u, v, ca, sa, ox, oy):
    return (ox + u * ca - v * sa, oy + u * sa + v * ca)


def _radical_inverse(k: int, base: int = 2) -> float:
    inv, f = 0.0, 1.0 / base
    while k > 0:
        inv += f * (k % base)
        k //= base
        f /= base
    return inv


def _field_value(coverage: Coverage, x: float, y: float) -> float:
    return float(coverage(x, y)) if callable(coverage) else float(coverage)


def _segments_where(us: np.ndarray, on: np.ndarray) -> List[Tuple[float, float]]:
    """Merge consecutive ``on`` samples (at positions ``us``) into [u0, u1] runs."""
    runs, start = [], None
    du = us[1] - us[0] if len(us) > 1 else 0.0
    for u, o in zip(us, on):
        if o and start is None:
            start = u - du / 2
        elif not o and start is not None:
            runs.append((start, u - du / 2))
            start = None
    if start is not None:
        runs.append((start, us[-1] + du / 2))
    return runs


# ── hatch / crosshatch ────────────────────────────────────────────────────────

def _hatch_lines(poly, pitch, angle, origin, layer) -> Geometry:
    umin, umax, vmin, vmax, ca, sa, ox, oy = _frame(poly, angle, origin)
    k0, k1 = math.floor(vmin / pitch), math.ceil(vmax / pitch)
    geom: Geometry = []
    for k in range(k0, k1 + 1):
        v = k * pitch
        geom += clip_polyline([_to_xy(umin, v, ca, sa, ox, oy), _to_xy(umax, v, ca, sa, ox, oy)],
                              poly, layer)
    return geom


def _hatch_field(poly, coverage, w, c_max, angle, origin, layer, step) -> Geometry:
    """Variable-density hatch: lines at the densest pitch, each switched on where
    ``c(x,y)/c_max`` exceeds its bit-reversal rank, so any density keeps the
    surviving lines spread evenly (an ordered dither across lines)."""
    pitch = w / c_max
    umin, umax, vmin, vmax, ca, sa, ox, oy = _frame(poly, angle, origin)
    k0, k1 = math.floor(vmin / pitch), math.ceil(vmax / pitch)
    n = max(2, int(math.ceil((umax - umin) / step)) + 1)
    us = np.linspace(umin, umax, n)
    geom: Geometry = []
    for k in range(k0, k1 + 1):
        v = k * pitch
        rank = _radical_inverse(k - k0)
        on = np.array([_field_value(coverage, *_to_xy(u, v, ca, sa, ox, oy)) / c_max > rank
                       for u in us])
        for u0, u1 in _segments_where(us, on):
            geom += clip_polyline([_to_xy(u0, v, ca, sa, ox, oy), _to_xy(u1, v, ca, sa, ox, oy)],
                                  poly, layer)
    return geom


def render_hatch(poly: Polygon, coverage: Coverage, params: dict, layer: int) -> Geometry:
    w, angle = params["width"], params.get("angle", 0.0)
    origin = tuple(params.get("origin", (0.0, 0.0)))
    if callable(coverage):
        return _hatch_field(poly, coverage, w, params.get("c_max", 1.0), angle, origin,
                            layer, params.get("field_step", 0.5))
    if coverage <= 0:
        return []
    return _hatch_lines(poly, w / coverage, angle, origin, layer)


def _cross_single(c: float) -> float:
    """Per-direction coverage so two crossed hatches cover ``c``."""
    if c >= 1:
        return c  # solid or overfilled: each direction alone already covers
    return 1 - math.sqrt(max(0.0, 1 - c))


def render_crosshatch(poly: Polygon, coverage: Coverage, params: dict, layer: int) -> Geometry:
    p2 = dict(params)
    angle = params.get("angle", 0.0)
    if callable(coverage):
        cov = lambda x, y: _cross_single(min(_field_value(coverage, x, y), 0.999))  # noqa: E731
    else:
        cov = _cross_single(coverage)
    geom = render_hatch(poly, cov, p2, layer)
    p2["angle"] = angle + 90
    return geom + render_hatch(poly, cov, p2, layer)


# ── stipple ───────────────────────────────────────────────────────────────────

def _dot_polyline(cx, cy, r, w) -> Tuple[List[Tuple[float, float]], bool]:
    """A dot: a small circle (closed) or, if smaller than the pen, a tiny tap."""
    if r < 0.05 * w:
        return [(cx - 0.02, cy), (cx + 0.02, cy)], False
    n = max(8, int(2 * math.pi * r / (0.25 * w)))
    return [(cx + r * math.cos(2 * math.pi * i / n), cy + r * math.sin(2 * math.pi * i / n))
            for i in range(n)], True


def _hex_spacing(c: float, d: float) -> float:
    """Hex-lattice spacing giving coverage ``c`` with dots of diameter ``d``."""
    c = min(c, HEX_PACKING)
    return math.sqrt(math.pi * d * d / (2 * math.sqrt(3) * c))


def render_stipple(poly: Polygon, coverage: Coverage, params: dict, layer: int) -> Geometry:
    w = params["width"]
    d = params.get("dot_scale", 2.0) * w
    r = max(0.0, (d - w) / 2)
    angle = params.get("angle", 0.0)
    origin = tuple(params.get("origin", (0.0, 0.0)))
    c_ref = params.get("c_max", HEX_PACKING) if callable(coverage) else coverage
    if c_ref <= 0:
        return []
    s = _hex_spacing(c_ref, d)
    umin, umax, vmin, vmax, ca, sa, ox, oy = _frame(poly, angle, origin)
    row_h = s * math.sqrt(3) / 2
    inner = prep(poly.buffer(-d / 2)) if not poly.buffer(-d / 2).is_empty else None
    pp = prep(poly)
    geom: Geometry = []
    j0, j1 = math.floor(vmin / row_h), math.ceil(vmax / row_h)
    for j in range(j0, j1 + 1):
        v = j * row_h
        shift = (s / 2) if j % 2 else 0.0
        i0, i1 = math.floor((umin - shift) / s), math.ceil((umax - shift) / s)
        for i in range(i0, i1 + 1):
            u = i * s + shift
            x, y = _to_xy(u, v, ca, sa, ox, oy)
            if not pp.contains(Point(x, y)):
                continue
            if callable(coverage):
                # Ordered dither over a 2-D low-discrepancy rank.
                rank = (_radical_inverse(i - i0, 2) + _radical_inverse(j - j0, 3)) % 1.0
                if _field_value(coverage, x, y) / c_ref <= rank:
                    continue
            pts, closed = _dot_polyline(x, y, r, w)
            if inner is not None and inner.contains(Point(x, y)):
                geom.append(("S", layer, pts, closed))
            else:
                geom += clip_polyline(pts + ([pts[0]] if closed else []), poly, layer)
    return geom


# ── squiggle ──────────────────────────────────────────────────────────────────

def _sine_length_ratio(amp: float, wavelength: float) -> float:
    """Arc length of ``amp * sin(2πu/λ)`` per unit of u."""
    if amp <= 0:
        return 1.0
    t = np.linspace(0, 2 * math.pi, 257)
    k = 2 * math.pi * amp / wavelength
    return float(np.trapezoid(np.sqrt(1 + (k * np.cos(t)) ** 2), t) / (2 * math.pi))


def _squiggle_shape(c: float, w: float, pitch: float, wavelength: float) -> Tuple[float, float, float]:
    """(carrier pitch, amplitude, wavelength) whose laid ink matches ``c``."""
    c0 = w / pitch
    if c <= c0:
        return (w / c if c > 0 else float("inf")), 0.0, wavelength
    target = c / c0
    a_max = max(0.0, pitch / 2 - w / 2)
    lam = wavelength
    while _sine_length_ratio(a_max, lam) < target and lam > 2 * w:
        lam *= 0.8
    lo, hi = 0.0, a_max
    for _ in range(40):
        mid = (lo + hi) / 2
        if _sine_length_ratio(mid, lam) < target:
            lo = mid
        else:
            hi = mid
    return pitch, (lo + hi) / 2, lam


def render_squiggle(poly: Polygon, coverage: Coverage, params: dict, layer: int) -> Geometry:
    w = params["width"]
    pitch = params.get("squiggle_pitch") or 3.0 * w
    lam = params.get("squiggle_wavelength") or pitch
    angle = params.get("angle", 0.0)
    origin = tuple(params.get("origin", (0.0, 0.0)))
    step = params.get("field_step", min(lam / 16, 0.25))
    if callable(coverage):
        carrier = pitch
    else:
        if coverage <= 0:
            return []
        carrier, amp_u, lam = _squiggle_shape(coverage, w, pitch, lam)
    umin, umax, vmin, vmax, ca, sa, ox, oy = _frame(poly, angle, origin)
    k0, k1 = math.floor(vmin / carrier) - 1, math.ceil(vmax / carrier) + 1
    n = max(2, int(math.ceil((umax - umin) / step)) + 1)
    us = np.linspace(umin, umax, n)
    geom: Geometry = []
    for k in range(k0, k1 + 1):
        v0 = k * carrier
        pts = []
        phase = 0.0
        prev_u = us[0]
        for u in us:
            if callable(coverage):
                x, y = _to_xy(u, v0, ca, sa, ox, oy)
                _, amp, lam_l = _squiggle_shape(max(_field_value(coverage, x, y), 1e-6), w, pitch, lam)
            else:
                amp, lam_l = amp_u, lam
            phase += 2 * math.pi * (u - prev_u) / lam_l   # integrate phase: smooth when λ varies
            prev_u = u
            pts.append(_to_xy(u, v0 + amp * math.sin(phase), ca, sa, ox, oy))
        geom += clip_polyline(pts, poly, layer)
    return geom


# ── ed_dash ───────────────────────────────────────────────────────────────────

def ed_decide(values: np.ndarray, kernel: str = "1d", serpentine: bool = True,
              min_cells: int = 1, short_frac: float = 0.0) -> np.ndarray:
    """Error-diffuse a (lines × cells) grid of target fractions in [0, 1].

    NaN marks cells outside the region (or on a dropped line): they are never
    inked and neither receive nor pass on error.

    Runs shorter than ``min_cells`` are *short*.  ``min_dash`` is a percentile,
    not a hard minimum: a short run is kept while kept-short runs stay within
    ``short_frac`` of all runs so far; otherwise it is removed and its ink is
    pushed on through the kernel, so the mean is preserved.
    """
    rows, cols = values.shape
    err = np.zeros((rows + 2, cols + 4))
    out = np.zeros((rows, cols), dtype=bool)
    taps = _KERNELS[kernel]
    stats = {"runs": 0, "short": 0}

    def end_run(i, last_j, sgn, run) -> int:
        """Close a run; returns the ink (cells) removed, 0 if kept."""
        if run <= 0:
            return 0
        if run >= min_cells:
            stats["runs"] += 1
            return 0
        if stats["short"] + 1 <= short_frac * (stats["runs"] + 1):
            stats["runs"] += 1
            stats["short"] += 1
            return 0
        for b in range(run):
            out[i, last_j - sgn * b] = False
        return run

    for i in range(rows):
        rev = serpentine and (i % 2 == 1)
        order = range(cols - 1, -1, -1) if rev else range(cols)
        sgn = -1 if rev else 1
        run = 0
        # Strict 1-D lines share no error, so short lines at low tone would
        # never fire; stagger each line's starting error (bit-reversed line
        # index) instead — still independent per line, mean preserved.
        carry = (_radical_inverse(i + 1) - 0.5) if kernel == "1d" else 0.0
        last_j = None
        for j in order:
            v = values[i, j]
            if np.isnan(v):
                end_run(i, last_j, sgn, run)   # region edge: nothing to push into
                run = 0
                last_j = None
                continue
            target = v + err[i, j + 2] + carry
            carry = 0.0
            on = target >= 0.5
            out[i, j] = on
            e = target - (1.0 if on else 0.0)
            if on:
                run += 1
                last_j = j
            else:
                e += end_run(i, last_j, sgn, run)   # removed ink is pushed on
                run = 0
            # Renormalise over neighbours inside the grid and region, so error
            # is not lost at patch edges (that would bias tones light).
            valid = [(dy, jj, wt) for dy, dx, wt in taps
                     for jj in (j + sgn * dx,)
                     if 0 <= jj < cols and i + dy < rows and not np.isnan(values[i + dy, jj])]
            tot = sum(wt for _, _, wt in valid)
            for dy, jj, wt in valid:
                err[i + dy, jj + 2] += e * wt / tot
        end_run(i, last_j, sgn, run)
    return out


def run_lengths(on: np.ndarray) -> List[int]:
    """Lengths (cells) of the inked runs of an ``ed_decide`` result."""
    runs = []
    for row in on:
        n = 0
        for x in list(row) + [False]:
            if x:
                n += 1
            elif n:
                runs.append(n)
                n = 0
    return runs


_F_GRID = [round(0.02 * k, 2) for k in range(1, 51)]


@lru_cache(maxsize=64)
def min_line_fraction(kernel: str, serpentine: bool, min_cells: int, short_frac: float) -> float:
    """Smallest per-line ink fraction ``f`` at which error diffusion (without
    dropping) yields at most ``short_frac`` of runs shorter than ``min_cells``.

    Found by simulating a constant field; ED run lengths grow with ``f``.
    """
    if min_cells <= 1:
        return 0.0
    ok_from = 1.0
    for f in reversed(_F_GRID):           # largest f that still fails -> next one up
        runs = run_lengths(ed_decide(np.full((24, 160), f), kernel, serpentine))
        if runs and sum(r < min_cells for r in runs) / len(runs) > short_frac:
            break
        ok_from = f
    return ok_from


def _ed_settings(params: dict) -> dict:
    w = params["width"]
    cell = params.get("ed_cell") or w
    base = params.get("ed_pitch") or w
    kernel = params.get("ed_kernel", "1d")
    serp = bool(params.get("serpentine", True))
    min_cells = max(1, int(math.ceil((params.get("min_dash") or 0.0) / cell - 1e-9)))
    short_frac = float(params.get("min_dash_pct", 10.0)) / 100.0
    vary = bool(params.get("ed_vary_pitch", False)) and min_cells > 1
    f_min = min_line_fraction(kernel, serp, min_cells, short_frac) if vary else 0.0
    max_pitch = params.get("ed_max_pitch") or 4.0 * base
    return dict(w=w, cell=cell, base=base, kernel=kernel, serp=serp, min_cells=min_cells,
                short_frac=short_frac, vary=vary, f_min=f_min, max_pitch=max(base, max_pitch))


def _pitch_for(c: float, st: dict) -> float:
    """Line pitch for coverage ``c``: the base pitch, widened (up to
    ``ed_max_pitch``) when lines would otherwise carry too little ink per line
    for dashes to reach ``min_dash``.  Coverage is unchanged: ``f = c·p/w``."""
    if not st["vary"] or c <= 0:
        return st["base"]
    f0 = c * st["base"] / st["w"]
    if f0 >= st["f_min"]:
        return st["base"]
    return min(st["max_pitch"], st["w"] * st["f_min"] / c)


def ed_pitch_for(c: float, params: dict) -> float:
    return _pitch_for(c, _ed_settings(params))


def render_ed_dash(poly: Polygon, coverage: Coverage, params: dict, layer: int) -> Geometry:
    """Error-diffused dashed hatching.

    With ``ed_vary_pitch`` the line spacing widens where the tone is light, so
    that at most ``min_dash_pct`` % of dashes are shorter than ``min_dash``.
    For a uniform tone the pitch is exact; for a tone field the base lines are
    thinned by bit-reversal rank (an ordered dither across lines), so spacing
    adapts locally.
    """
    st = _ed_settings(params)
    w, cell = st["w"], st["cell"]
    start_gain = params.get("dash_start_gain", 0.0)
    angle = params.get("angle", 0.0)
    origin = tuple(params.get("origin", (0.0, 0.0)))
    field = callable(coverage)
    pitch = st["base"] if field else _pitch_for(float(coverage), st)
    umin, umax, vmin, vmax, ca, sa, ox, oy = _frame(poly, angle, origin)
    k0, k1 = math.floor(vmin / pitch), math.ceil(vmax / pitch)
    j0, j1 = math.floor(umin / cell), math.ceil(umax / cell)
    pp = prep(poly)
    rows, cols = k1 - k0 + 1, j1 - j0 + 1
    vals = np.full((rows, cols), np.nan)
    for i in range(rows):
        v = (k0 + i) * pitch
        rank = _radical_inverse(i)
        for j in range(cols):
            u = (j0 + j + 0.5) * cell
            x, y = _to_xy(u, v, ca, sa, ox, oy)
            if not pp.contains(Point(x, y)):
                continue
            c = _field_value(coverage, x, y)
            p_here = pitch
            if field and st["vary"]:
                p_here = _pitch_for(c, st)
                if rank >= pitch / p_here:      # this line is dropped here
                    continue
            vals[i, j] = min(1.0, max(0.0, c * p_here / w))
    on = ed_decide(vals, st["kernel"], st["serp"], st["min_cells"], st["short_frac"])
    geom: Geometry = []
    cap = math.pi * w / 4          # round caps add ink: shorten so area = run*cell*w
    for i in range(rows):
        v = (k0 + i) * pitch
        j = 0
        while j < cols:
            if not on[i, j]:
                j += 1
                continue
            s = j
            while j < cols and on[i, j]:
                j += 1
            u0, u1 = (j0 + s) * cell, (j0 + j) * cell
            shrink = (cap + start_gain) / 2
            mid = (u0 + u1) / 2
            half = max(0.01, (u1 - u0) / 2 - shrink)
            geom += clip_polyline([_to_xy(mid - half, v, ca, sa, ox, oy),
                                   _to_xy(mid + half, v, ca, sa, ox, oy)], poly, layer)
    return geom


# ── registry / coverage bookkeeping ───────────────────────────────────────────

RENDERERS: Dict[str, Callable[[Polygon, Coverage, dict, int], Geometry]] = {
    "hatch": render_hatch,
    "crosshatch": render_crosshatch,
    "stipple": render_stipple,
    "squiggle": render_squiggle,
    "ed_dash": render_ed_dash,
}


def render_tone(poly: Polygon, method: str, coverage: Coverage, params: dict,
                layer: int) -> Geometry:
    """Render ``poly`` at nominal ``coverage`` with tone ``method``."""
    return RENDERERS[method](poly, coverage, params, layer)


def actual_coverage(method: str, c: float, params: dict, w_actual: float) -> float:
    """Geometric coverage of a patch rendered for ``params['width']`` at nominal
    ``c`` when the pen really lays ``w_actual`` (union, clipped to [0, 1])."""
    if c <= 0:
        return 0.0
    w = params["width"]
    g = w_actual / w
    if method == "hatch":
        return min(1.0, c * g)
    if method == "crosshatch":
        a1 = min(1.0, _cross_single(c) * g)
        return 1 - (1 - a1) ** 2
    if method == "stipple":
        d = params.get("dot_scale", 2.0) * w
        d_act = max(0.0, d - w) + w_actual
        s = _hex_spacing(c, d)
        return min(1.0, math.pi * d_act ** 2 / (2 * math.sqrt(3) * s * s))
    if method == "ed_dash":
        pitch = ed_pitch_for(c, params)
        line = min(1.0, c * pitch / w)
        return min(1.0, line * w_actual / pitch)
    return min(1.0, c * g)   # squiggle: laid ink scales with width


def laid_coverage(geom: Geometry, width: float, region: Polygon) -> float:
    """Union ink area of ``geom`` (stroked at ``width``, round caps) in ``region``."""
    from shapely.ops import unary_union
    shapes = []
    for prim in geom:
        if prim[0] != "S":
            continue
        pts, closed = prim[2], prim[3]
        line = LineString(list(pts) + ([pts[0]] if closed else []))
        shapes.append(line.buffer(width / 2, cap_style="round"))
    if not shapes:
        return 0.0
    return unary_union(shapes).intersection(region).area / region.area
