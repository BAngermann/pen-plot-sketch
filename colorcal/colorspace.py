"""Colour-space conversions (numpy, vectorised over the last axis).

Scans are treated as sRGB-encoded.  Colorimetry is *relative to paper*:
reflectances are divided by the paper white before conversion, so paper maps
to L* = 100 and the D50 white point.  Lab is CIE 1976 L*a*b* (D50, Bradford
adapted from sRGB's D65), the ICC print convention.
"""
from __future__ import annotations

import numpy as np

_M_SRGB_TO_XYZ_D65 = np.array([[0.4124564, 0.3575761, 0.1804375],
                               [0.2126729, 0.7151522, 0.0721750],
                               [0.0193339, 0.1191920, 0.9503041]])
_BRADFORD_D65_TO_D50 = np.array([[1.0478112, 0.0228866, -0.0501270],
                                 [0.0295424, 0.9904844, -0.0170491],
                                 [-0.0092345, 0.0150436, 0.7521316]])
_M_LIN_TO_XYZ_D50 = _BRADFORD_D65_TO_D50 @ _M_SRGB_TO_XYZ_D65
_M_XYZ_D50_TO_LIN = np.linalg.inv(_M_LIN_TO_XYZ_D50)
WHITE_D50 = _M_LIN_TO_XYZ_D50 @ np.ones(3)          # = linear (1,1,1)


def srgb_to_linear(v):
    v = np.asarray(v, dtype=float)
    return np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)


def linear_to_srgb(v):
    v = np.clip(np.asarray(v, dtype=float), 0, None)
    return np.where(v <= 0.0031308, 12.92 * v, 1.055 * np.power(v, 1 / 2.4) - 0.055)


def linear_to_xyz(rgb):
    return np.asarray(rgb, dtype=float) @ _M_LIN_TO_XYZ_D50.T


def xyz_to_linear(xyz):
    return np.asarray(xyz, dtype=float) @ _M_XYZ_D50_TO_LIN.T


def _f(t):
    d = 6 / 29
    return np.where(t > d ** 3, np.cbrt(t), t / (3 * d * d) + 4 / 29)


def _finv(t):
    d = 6 / 29
    return np.where(t > d, t ** 3, 3 * d * d * (t - 4 / 29))


def xyz_to_lab(xyz, white=WHITE_D50):
    t = np.asarray(xyz, dtype=float) / white
    fx, fy, fz = _f(t[..., 0]), _f(t[..., 1]), _f(t[..., 2])
    return np.stack([116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)], axis=-1)


def lab_to_xyz(lab, white=WHITE_D50):
    lab = np.asarray(lab, dtype=float)
    fy = (lab[..., 0] + 16) / 116
    fx = fy + lab[..., 1] / 500
    fz = fy - lab[..., 2] / 200
    return np.stack([_finv(fx), _finv(fy), _finv(fz)], axis=-1) * white


def linear_to_lab(rgb):
    """Paper-relative linear RGB reflectance -> Lab (D50)."""
    return xyz_to_lab(linear_to_xyz(rgb))


def lab_to_linear(lab):
    return xyz_to_linear(lab_to_xyz(lab))


def hex_to_linear(hexc: str):
    h = hexc.lstrip("#")
    return srgb_to_linear(np.array([int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]))


def linear_to_hex(rgb) -> str:
    s = np.clip(np.round(linear_to_srgb(np.clip(rgb, 0, 1)) * 255), 0, 255).astype(int)
    return "#%02x%02x%02x" % tuple(s)


def lab_to_hex(lab) -> str:
    return linear_to_hex(lab_to_linear(lab))


def hex_to_lab(hexc: str):
    return linear_to_lab(hex_to_linear(hexc))


def lab_hue_chroma(lab):
    lab = np.asarray(lab, dtype=float)
    return (np.degrees(np.arctan2(lab[..., 2], lab[..., 1])) % 360,
            np.hypot(lab[..., 1], lab[..., 2]))


def delta_e76(lab1, lab2):
    return np.linalg.norm(np.asarray(lab1, float) - np.asarray(lab2, float), axis=-1)


def delta_e2000(lab1, lab2):
    """CIEDE2000 (Sharma, Wu & Dalal 2005), vectorised."""
    L1, a1, b1 = np.moveaxis(np.asarray(lab1, dtype=float), -1, 0)
    L2, a2, b2 = np.moveaxis(np.asarray(lab2, dtype=float), -1, 0)
    C1, C2 = np.hypot(a1, b1), np.hypot(a2, b2)
    Cb = (C1 + C2) / 2
    G = 0.5 * (1 - np.sqrt(Cb ** 7 / (Cb ** 7 + 25.0 ** 7)))
    a1p, a2p = (1 + G) * a1, (1 + G) * a2
    C1p, C2p = np.hypot(a1p, b1), np.hypot(a2p, b2)
    h1p = np.degrees(np.arctan2(b1, a1p)) % 360
    h2p = np.degrees(np.arctan2(b2, a2p)) % 360
    dLp = L2 - L1
    dCp = C2p - C1p
    dh = h2p - h1p
    dh = np.where(dh > 180, dh - 360, np.where(dh < -180, dh + 360, dh))
    dh = np.where(C1p * C2p == 0, 0, dh)
    dHp = 2 * np.sqrt(C1p * C2p) * np.sin(np.radians(dh / 2))
    Lbp = (L1 + L2) / 2
    Cbp = (C1p + C2p) / 2
    hsum = h1p + h2p
    hbp = np.where(C1p * C2p == 0, hsum,
                   np.where(np.abs(h1p - h2p) <= 180, hsum / 2,
                            np.where(hsum < 360, (hsum + 360) / 2, (hsum - 360) / 2)))
    T = (1 - 0.17 * np.cos(np.radians(hbp - 30)) + 0.24 * np.cos(np.radians(2 * hbp))
         + 0.32 * np.cos(np.radians(3 * hbp + 6)) - 0.20 * np.cos(np.radians(4 * hbp - 63)))
    dtheta = 30 * np.exp(-(((hbp - 275) / 25) ** 2))
    Rc = 2 * np.sqrt(Cbp ** 7 / (Cbp ** 7 + 25.0 ** 7))
    Sl = 1 + 0.015 * (Lbp - 50) ** 2 / np.sqrt(20 + (Lbp - 50) ** 2)
    Sc = 1 + 0.045 * Cbp
    Sh = 1 + 0.015 * Cbp * T
    Rt = -np.sin(np.radians(2 * dtheta)) * Rc
    return np.sqrt((dLp / Sl) ** 2 + (dCp / Sc) ** 2 + (dHp / Sh) ** 2
                   + Rt * (dCp / Sc) * (dHp / Sh))
