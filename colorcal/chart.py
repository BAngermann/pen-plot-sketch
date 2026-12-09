"""Calibration chart layout: the single source of truth.

``build_chart(params)`` turns the ColorSwatch sketch parameters into a page of
patches.  The sketch draws it; the scan reader rebuilds it from the same config
JSON, so nothing else has to travel with the scan.  Positions never depend on
pen widths or colours, only patch *contents* do.

Coordinates are mm, origin top-left, portrait.  Layer 1 carries fiducials and
labels (plot it with a black pen); pen ``i`` of the chart is layer ``i + 2``.
"""
from __future__ import annotations

import hashlib
import itertools
import json
import math
import pathlib
import random
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Tuple

from .colorspace import hex_to_lab, lab_hue_chroma
from .pens_io import PENS_DIR, config_names, load_calibration

PAGE_SIZES = {"a4": (210.0, 297.0), "a3": (297.0, 420.0)}
FID_MARGIN = 10.0          # fiducial centre distance from the page edge
FID_RADIUS = 4.0
ORIENT_RADIUS = 2.0
ORIENT_OFFSET = 12.0       # orientation dot: right of the top-left fiducial
WIDTH_HATCH_PITCH = 1.0    # mm; sparse hatch used to cross-check line width
WIDTH_LINE_FRACS = (0.25, 0.5, 0.75)
LABEL_LAYER = 1
NEW_PEN_COLOR = "#888888"
DEFAULT_WIDTH = 0.4

DEFAULT_PARAMS = {
    "mode": "single", "pen_config": "none", "pens": "", "angles": "15,75,0,45",
    "method": "hatch", "pen_width": 0.4, "solid_coverage": 1.1,
    "steps": "5,10,20,35,50,70,85", "pair_levels": "25,50,75",
    "n_validation": 24, "validation_seed": 0, "max_primary_inks": 3,
    "patch_size": 10.0, "page": "a4", "page_index": 0, "order": "file",
    "ed_pitch": 0.0, "ed_cell": 0.0, "min_dash": 0.0, "min_dash_pct": 10.0,
    "ed_vary_pitch": False, "ed_max_pitch": 0.0, "ed_kernel": "1d",
    "serpentine": True, "dash_start_gain": 0.0, "dot_scale": 2.0,
    "squiggle_pitch": 0.0, "label_size": 2.6,
    "grey_levels": "20,40,60,80", "grey_offset": 8.0,
}

MODES = ["single", "overprint", "cmyk"]
CMYK_ROLES = ("C", "M", "Y", "K")
# Rich blacks for cmyk mode: (C, M, Y) % under solid K.
RICH_BLACKS = [(30, 30, 30), (50, 40, 40), (60, 50, 50), (50, 0, 0), (0, 40, 40)]


@dataclass
class ChartPen:
    name: str
    color: str          # preview / nominal hex
    width: float        # mm the geometry is generated for
    angle: float
    layer: int
    is_new: bool = False


@dataclass
class Patch:
    id: str
    kind: str           # paper | width_lines | width_hatch | solid | ramp | primary | pair | validation
    page: int
    row: int
    col: int
    rect: Tuple[float, float, float, float]       # x, y, w, h (mm)
    inks: List[Tuple[int, float]] = field(default_factory=list)  # (pen index, nominal coverage)

    def to_json(self) -> dict:
        return {"id": self.id, "kind": self.kind, "page": self.page, "row": self.row,
                "col": self.col, "rect": list(self.rect), "inks": [list(i) for i in self.inks]}


@dataclass
class Chart:
    params: dict
    page_size: Tuple[float, float]
    pens: List[ChartPen]
    patches: List[Patch]          # all pages
    page_index: int
    n_pages: int
    chart_id: str
    col_headers: List[Tuple[str, float, float]]
    row_labels: Dict[Tuple[int, int], str]

    # ── geometry of the page ────────────────────────────────────────────────
    @property
    def fiducials(self) -> List[Tuple[float, float]]:
        W, H = self.page_size
        m = FID_MARGIN
        return [(m, m), (W - m, m), (W - m, H - m), (m, H - m)]   # TL, TR, BR, BL

    @property
    def orient_dot(self) -> Tuple[float, float]:
        return (FID_MARGIN + ORIENT_OFFSET, FID_MARGIN)

    def page_patches(self, page: Optional[int] = None) -> List[Patch]:
        p = self.page_index if page is None else page
        return [x for x in self.patches if x.page == p]

    def tone_params(self, pen_idx: int) -> dict:
        p = self.params
        pen = self.pens[pen_idx]
        return {"width": pen.width, "angle": pen.angle, "origin": (0.0, 0.0),
                "ed_pitch": p["ed_pitch"] or None, "ed_cell": p["ed_cell"] or None,
                "min_dash": p["min_dash"], "min_dash_pct": p["min_dash_pct"],
                "ed_vary_pitch": bool(p["ed_vary_pitch"]), "ed_max_pitch": p["ed_max_pitch"] or None,
                "ed_kernel": p["ed_kernel"],
                "serpentine": bool(p["serpentine"]), "dash_start_gain": p["dash_start_gain"],
                "dot_scale": p["dot_scale"], "squiggle_pitch": p["squiggle_pitch"] or None}

    def width_line_xs(self, patch: Patch) -> List[float]:
        x, _, w, _ = patch.rect
        return [x + f * w for f in WIDTH_LINE_FRACS]

    def summary(self) -> dict:
        return {"chart_id": self.chart_id, "page_index": self.page_index,
                "n_pages": self.n_pages, "page_size": list(self.page_size),
                "method": self.params["method"], "mode": self.params["mode"],
                "pens": [vars(p) for p in self.pens]}

    # ── rendering ──────────────────────────────────────────────────────────
    def ink_geometry(self, patch: Patch, pen_idx: int, coverage: float):
        """Geometry of one ink of one patch (penfill IR, on the pen's layer)."""
        from penfill import rect_polygon
        from penfill.tone import render_hatch, render_tone

        x, y, w, h = patch.rect
        pen = self.pens[pen_idx]
        tp = self.tone_params(pen_idx)
        if patch.kind == "width_lines":
            return [("S", pen.layer, [(lx, y + 0.1 * h), (lx, y + 0.9 * h)], False)
                    for lx in self.width_line_xs(patch)]
        poly = rect_polygon(x, y, w, h)
        if patch.kind == "width_hatch":
            return render_hatch(poly, pen.width / WIDTH_HATCH_PITCH,
                                dict(width=pen.width, angle=90.0, origin=(x + WIDTH_HATCH_PITCH / 2, y)),
                                pen.layer)
        if patch.kind in ("solid", "primary"):
            # Solids are method-independent: a slightly overlapping hatch.
            return render_hatch(poly, self.params["solid_coverage"], tp, pen.layer)
        return render_tone(poly, self.params["method"], coverage, tp, pen.layer)

    def render(self):
        """Geometry (penfill IR) and text labels for the current page.

        Returns ``(geometry, texts)``; ``texts`` are ``(text, x, y, size, align)``
        on the label layer.
        """
        geom = []
        for (cx, cy) in self.fiducials:
            geom += _disk(cx, cy, FID_RADIUS)
        geom += _disk(*self.orient_dot, ORIENT_RADIUS)
        for patch in self.page_patches():
            for pen_idx, c in patch.inks:
                geom += self.ink_geometry(patch, pen_idx, c)
        return geom, self._texts()

    def _texts(self):
        W, H = self.page_size
        s = self.params["label_size"]
        mode, method = self.params["mode"], self.params["method"]
        prefix = name_prefix(self.pens)
        texts = [(f"ColorSwatch {self.chart_id}  page {self.page_index + 1}/{self.n_pages}"
                  f"  {mode}  {method}" + (f"  {prefix.strip()}" if prefix else ""),
                  FID_MARGIN + ORIENT_OFFSET + 6, FID_MARGIN + s / 2, s, "left")]
        tag = (lambda i: CMYK_ROLES[i]) if mode == "cmyk" else (lambda i: str(i + 1))
        items = [f"{tag(i)}:{_bare(p.name)[len(prefix):]} {p.width:.2f}" for i, p in enumerate(self.pens)]
        if mode == "single":
            items = [f"{len(self.pens)} pens, w={self.pens[0].width:.2f}mm"] if self.pens else []
        fs = s * 0.8
        x0 = FID_MARGIN + 8
        max_chars = int((W - 2 * x0) / (0.62 * fs))     # conservative glyph width
        lines, cur = [], ""
        for item in items:
            if cur and len(cur) + 2 + len(item) > max_chars:
                lines.append(cur)
                cur = item
            else:
                cur = f"{cur}  {item}" if cur else item
        if cur:
            lines.append(cur)
        y_last = H - FID_MARGIN + s / 2
        for k, line in enumerate(lines[-2:]):        # at most two lines, ending at y_last
            texts.append((line, x0, y_last - (len(lines[-2:]) - 1 - k) * 1.5 * fs, fs, "left"))
        for text, x, y in self.col_headers:
            texts.append((text, x, y, s * 0.8, "center"))
        for (page, row), text in self.row_labels.items():
            if page != self.page_index:
                continue
            ys = [p.rect[1] + p.rect[3] / 2 for p in self.page_patches() if p.row == row]
            xs = [p.rect[0] for p in self.page_patches() if p.row == row]
            if ys:
                texts.append((text, min(xs) - 1.5, ys[0] + s / 3, s, "right"))
        return texts


def _bare(name: str) -> str:
    """Pen name without a ``"<config>: "`` collision prefix."""
    return name.split(": ", 1)[-1]


def name_prefix(pens) -> str:
    """Leading words shared by all pen names (e.g. ``"Diamine Forever "``),
    printed once in the header instead of on every label; '' if none or if a
    name would be left empty."""
    names = [_bare(p.name) for p in pens]
    if len(names) < 2:
        return ""
    words = [n.split(" ") for n in names]
    k = 0
    while all(len(w) > k + 1 for w in words) and len({w[k] for w in words}) == 1:
        k += 1
    return " ".join(words[0][:k]) + " " if k else ""


def _disk(cx, cy, r, pitch=0.25):
    """A filled disk as concentric circles (layer 1)."""
    out = []
    rr = r - pitch / 2
    while rr > 0.05:
        n = max(12, int(2 * math.pi * rr / 0.3))
        out.append(("S", LABEL_LAYER, [(cx + rr * math.cos(2 * math.pi * i / n),
                                         cy + rr * math.sin(2 * math.pi * i / n))
                                        for i in range(n)], True))
        rr -= pitch
    out.append(("S", LABEL_LAYER, [(cx - 0.05, cy), (cx + 0.05, cy)], False))
    return out


# ── parameter parsing ─────────────────────────────────────────────────────────

def _floats(text: str) -> List[float]:
    return [float(t) for t in str(text).replace(";", ",").split(",") if t.strip()]


def parse_pen_lines(text: str) -> List[Tuple[str, Optional[str]]]:
    out = []
    for line in str(text).replace(";", "\n").splitlines():
        line = line.strip()
        if not line:
            continue
        if "=" in line:
            name, hexc = line.rsplit("=", 1)
            out.append((name.strip(), hexc.strip()))
        else:
            out.append((line, None))
    return out


def resolve_pens(params: dict, pens_dir=PENS_DIR) -> List[ChartPen]:
    from penfill.pens import load_pens

    known = load_pens(pens_dir)
    calib = load_calibration(pens_dir)
    entries: List[Tuple[str, Optional[str]]] = []
    cfg = params.get("pen_config", "none")
    if cfg and cfg != "none":
        for name in config_names(pens_dir).get(cfg, []):
            entries.append((name if name in known else f"{cfg}: {name}", None))
    entries += parse_pen_lines(params.get("pens", ""))

    def lookup(name):
        if name in known:
            return known[name]
        for k, v in known.items():
            if k.endswith(f": {name}"):
                return v
        return None

    resolved = []
    for name, hexc in entries:
        color = hexc or lookup(name)
        resolved.append((name, color or NEW_PEN_COLOR, color is None))
    if params.get("order") == "hue":
        def key(item):
            lab = hex_to_lab(item[1])
            h, c = lab_hue_chroma(lab)
            return (1, -float(lab[0]), 0) if c < 12 else (0, float(h), 0)
        resolved.sort(key=key)

    angles = _floats(params.get("angles", "0")) or [0.0]
    single = params.get("mode") == "single"
    pens = []
    for i, (name, color, is_new) in enumerate(resolved):
        bare = name.split(": ", 1)[-1]
        w = float(params.get("pen_width") or 0)
        if w <= 0:
            w = (calib.get(bare) or calib.get(name) or {}).get("width_mm") or DEFAULT_WIDTH
        angle = angles[0] if single else angles[i % len(angles)]
        pens.append(ChartPen(name, color, float(w), angle, i + 2, is_new))
    return pens


# ── layout ───────────────────────────────────────────────────────────────────

def _content_box(page_size):
    W, H = page_size
    return 12.0, 22.0, W - 12.0, H - 18.0


def _patch_lists(params, pens) -> Tuple[List[List[Tuple[str, list]]], List[str], List[str]]:
    """Rows of (kind, inks) — before placement — plus column headers and row labels."""
    steps = [s / 100 for s in _floats(params["steps"])]
    solid = params["solid_coverage"]
    k = len(pens)
    if params["mode"] == "single":
        headers = ["paper", "lines", f"{WIDTH_HATCH_PITCH:g}mm", "solid"] + [f"{s * 100:g}" for s in steps]
        rows, labels = [], []
        prefix = name_prefix(pens)
        for i, pen in enumerate(pens):
            row = [("paper", []), ("width_lines", [(i, 0.0)]), ("width_hatch", [(i, 0.0)]),
                   ("solid", [(i, solid)])] + [("ramp", [(i, s)]) for s in steps]
            rows.append(row)
            labels.append(_bare(pen.name)[len(prefix):] + (" *" if pen.is_new else ""))
        return rows, headers, labels
    if params["mode"] == "cmyk" and k != 4:
        raise ValueError(f"cmyk mode needs exactly 4 pens in C, M, Y, K order (got {k})")
    # overprint / cmyk: a flat list, wrapped into rows later
    items = []
    for i in range(k):
        items += [("width_lines", [(i, 0.0)]), ("width_hatch", [(i, 0.0)])]
    max_inks = k if k <= 5 else int(params["max_primary_inks"])
    for m in range(1, max_inks + 1):
        for subset in itertools.combinations(range(k), m):
            items.append(("primary", [(i, solid) for i in subset]))
    for i in range(k):
        items += [("ramp", [(i, s)]) for s in steps]
    levels = [s / 100 for s in _floats(params["pair_levels"])]
    for i, j in itertools.combinations(range(k), 2):
        for a in levels:
            for b in levels:
                items.append(("pair", [(i, a), (j, b)]))
    if params["mode"] == "cmyk":
        items += _cmyk_items(params, solid)
    rng = random.Random(int(params["validation_seed"]))
    for _ in range(int(params["n_validation"])):
        m = rng.choice([x for x in (2, 3, 4) if x <= k] or [1])
        subset = sorted(rng.sample(range(k), m))
        items.append(("validation", [(i, round(rng.uniform(0.1, 0.9), 3)) for i in subset]))
    return [items], [], []


def _cmyk_items(params, solid) -> List[Tuple[str, list]]:
    """CMYK-specific patches (pens 0..3 = C, M, Y, K).

    * ``grey``: grey-balance grids, C at each grey level with M and Y offset by
      ±``grey_offset`` % (3×3), to locate the CMY neutral axis.
    * ``neutral``: CMY grey under K, for K-generation (GCR) trade-offs.
    * ``rich_black``: CMY combinations under solid K.
    """
    items = []
    d = float(params["grey_offset"]) / 100
    clip = lambda v: round(min(1.0, max(0.0, v)), 3)  # noqa: E731
    for g in [x / 100 for x in _floats(params["grey_levels"])]:
        for dm in (-d, 0.0, d):
            for dy in (-d, 0.0, d):
                items.append(("grey", [(0, clip(g)), (1, clip(g + dm)), (2, clip(g + dy))]))
    levels = [s / 100 for s in _floats(params["pair_levels"])]
    for g in levels:
        for kk in levels:
            items.append(("neutral", [(0, g), (1, g), (2, g), (3, kk)]))
    for c, m, y in RICH_BLACKS:
        inks = [(i, v / 100) for i, v in enumerate((c, m, y)) if v > 0]
        items.append(("rich_black", inks + [(3, solid)]))
    return items


CMYK_KEYS = "cmyk"


def chart_params(cfg: dict) -> dict:
    """Full chart params from any ColorSwatch config.

    Accepts the configs of the three sketches (``single/``, ``overprint/``,
    ``cmyk/``) as well as full params (with ``mode``, e.g. from a measurement
    file).  The sketch is recognised by its keys: ``pen_c`` … ``pen_k`` →
    cmyk, ``pen_config`` → single, otherwise overprint.
    """
    p = {k: v for k, v in cfg.items() if k != "__seed__"}
    if "mode" not in p:
        p["mode"] = "cmyk" if "pen_c" in p else "single" if "pen_config" in p else "overprint"
    if "pen_c" in p:
        p["pens"] = "\n".join(str(p.pop(f"pen_{r}")) for r in CMYK_KEYS)
        p["angles"] = ",".join(f"{float(p.pop(f'angle_{r}')):g}" for r in CMYK_KEYS)
    if "angle" in p:
        p["angles"] = f"{float(p.pop('angle')):g}"
    out = dict(DEFAULT_PARAMS)
    out.update(p)
    return out


def build_chart(params: dict, pens_dir=PENS_DIR, pens: Optional[List[ChartPen]] = None) -> Chart:
    p = chart_params(params)
    page_size = PAGE_SIZES[p["page"]]
    pens = pens if pens is not None else resolve_pens(p, pens_dir)
    x0, y0, x1, y1 = _content_box(page_size)
    ps = float(p["patch_size"])
    gap_x, gap_y = 1.5, 2.5
    single = p["mode"] == "single"
    rows, headers, labels = _patch_lists(p, pens)

    patches: List[Patch] = []
    col_headers: List[Tuple[str, float, float]] = []
    row_labels: Dict[Tuple[int, int], str] = {}
    if single:
        label_w = 38.0
        ncols = len(rows[0]) if rows else len(headers)
        pw = min(1.2 * ps, (x1 - x0 - label_w + gap_x) / max(1, ncols) - gap_x)
        ph = ps
        rows_per_page = max(1, int((y1 - y0 + gap_y) // (ph + gap_y)))
        for r, row in enumerate(rows):
            page, rr = divmod(r, rows_per_page)
            y = y0 + rr * (ph + gap_y)
            for c, (kind, inks) in enumerate(row):
                x = x0 + label_w + c * (pw + gap_x)
                patches.append(Patch(f"p{page}r{rr}c{c}", kind, page, rr, c, (x, y, pw, ph), inks))
            row_labels[(page, rr)] = labels[r]
        for c, text in enumerate(headers):
            col_headers.append((text, x0 + label_w + c * (pw + gap_x) + pw / 2, y0 - 1.5))
        n_pages = max(1, math.ceil(len(rows) / rows_per_page))
    else:
        label_w = 8.0
        pw = ph = ps
        ncols = max(2, int((x1 - x0 - label_w + gap_x) // (pw + gap_x)))
        rows_per_page = max(1, int((y1 - y0 + gap_y) // (ph + gap_y)))
        items = rows[0]
        per_row = ncols - 1                       # column 0 is paper
        n_rows = math.ceil(len(items) / per_row)
        for r in range(n_rows):
            page, rr = divmod(r, rows_per_page)
            y = y0 + rr * (ph + gap_y)
            row_items = [("paper", [])] + items[r * per_row:(r + 1) * per_row]
            for c, (kind, inks) in enumerate(row_items):
                x = x0 + label_w + c * (pw + gap_x)
                patches.append(Patch(f"p{page}r{rr}c{c}", kind, page, rr, c, (x, y, pw, ph), inks))
            row_labels[(page, rr)] = str(rr + 1)
        for c in range(1, ncols):
            col_headers.append((str(c), x0 + label_w + c * (pw + gap_x) + pw / 2, y0 - 1.5))
        n_pages = max(1, math.ceil(n_rows / rows_per_page))

    page_index = min(max(0, int(p["page_index"])), n_pages - 1)
    ident = json.dumps({"p": {k: p[k] for k in sorted(p)},
                        "pens": [(q.name, round(q.width, 3)) for q in pens]}, sort_keys=True, default=str)
    chart_id = hashlib.sha1(ident.encode()).hexdigest()[:6]
    return Chart(p, page_size, pens, patches, page_index, n_pages, chart_id, col_headers, row_labels)


def load_config(path) -> dict:
    return json.loads(pathlib.Path(path).read_text())
