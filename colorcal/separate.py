"""Colour separation: invert a fitted overprint model.

``separate(lab, model)`` finds nominal coverages ``c ∈ [0, 1]^k`` whose
predicted colour matches ``lab``.  Several coverage vectors often match
(e.g. CMY grey vs K), so a small ink penalty prefers less ink; ``ink_limit``
caps total coverage and ``max_inks`` restricts each colour to the best subset
of at most that many inks (extended-gamut sets: pick the neighbouring hues).

``build_lut`` precomputes separations on an sRGB grid so whole images separate
by trilinear interpolation (``apply_lut``).
"""
from __future__ import annotations

import itertools
from typing import Optional, Sequence

import numpy as np
from scipy.interpolate import RegularGridInterpolator
from scipy.optimize import least_squares

from .colorspace import linear_to_lab, srgb_to_linear
from .model import predict_lab


def _seed_table(model: dict, per_axis: Optional[int] = None):
    k = len(model["pens"])
    if per_axis is None:
        per_axis = {1: 11, 2: 9, 3: 7, 4: 6, 5: 5}.get(k, 4)
    grid = np.linspace(0, 1, per_axis)
    C = np.array(list(itertools.product(grid, repeat=k))) if per_axis ** k <= 20000 else \
        np.random.default_rng(0).random((20000, k))
    return C, predict_lab(model, C)


def separate(lab_target: Sequence[float], model: dict, *, ink_limit: Optional[float] = None,
             max_inks: Optional[int] = None, ink_weight: float = 0.5,
             seeds=None) -> dict:
    """Coverages for one Lab target.  Returns ``{"c", "lab", "de76"}``."""
    target = np.asarray(lab_target, float)
    k = len(model["pens"])
    C_seed, L_seed = seeds if seeds is not None else _seed_table(model)
    subsets = [tuple(range(k))] if not max_inks or max_inks >= k else \
        list(itertools.combinations(range(k), max_inks))
    best = None
    for sub in subsets:
        mask = np.zeros(k, bool)
        mask[list(sub)] = True
        ok = np.all(C_seed[:, ~mask] == 0, axis=1) if (~mask).any() else np.ones(len(C_seed), bool)
        idx = np.where(ok)[0]
        if len(idx) == 0:
            x0 = np.full(len(sub), 0.3)
        else:
            j = idx[np.argmin(np.linalg.norm(L_seed[idx] - target, axis=1))]
            x0 = C_seed[j, mask]

        def resid(x):
            c = np.zeros(k)
            c[mask] = x
            r = list(predict_lab(model, c[None])[0] - target)
            r.append(ink_weight * float(np.sum(x)))
            if ink_limit is not None:
                r.append(50.0 * max(0.0, float(np.sum(x)) - ink_limit))
            return r

        res = least_squares(resid, np.clip(x0, 1e-3, 1 - 1e-3), bounds=(0, 1))
        c = np.zeros(k)
        c[mask] = res.x
        lab = predict_lab(model, c[None])[0]
        de = float(np.linalg.norm(lab - target))
        score = de + ink_weight * float(np.sum(c)) * 0.1
        if best is None or score < best[0]:
            best = (score, c, lab, de)
    return {"c": best[1], "lab": best[2], "de76": best[3]}


def build_lut(model: dict, grid: int = 9, **kw) -> np.ndarray:
    """Separations on a ``grid³`` sRGB cube: array ``(g, g, g, k)``."""
    seeds = _seed_table(model)
    axis = np.linspace(0, 1, grid)
    k = len(model["pens"])
    lut = np.zeros((grid, grid, grid, k))
    for i, r in enumerate(axis):
        for j, g in enumerate(axis):
            for l, b in enumerate(axis):
                lab = linear_to_lab(srgb_to_linear(np.array([r, g, b])))
                lut[i, j, l] = separate(lab, model, seeds=seeds, **kw)["c"]
    return lut


def apply_lut(lut: np.ndarray, rgb: np.ndarray) -> np.ndarray:
    """sRGB image ``(H, W, 3)`` in [0, 1] -> coverages ``(H, W, k)``."""
    g = lut.shape[0]
    axis = np.linspace(0, 1, g)
    interp = RegularGridInterpolator((axis, axis, axis), lut)
    flat = np.clip(rgb.reshape(-1, 3), 0, 1)
    return interp(flat).reshape(rgb.shape[:2] + (lut.shape[-1],))
