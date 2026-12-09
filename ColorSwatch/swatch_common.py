"""Shared parts of the three ColorSwatch sketches (single / overprint / cmyk).

The chart layout lives in ``colorcal.chart`` so the scan reader
(``python -m colorcal measure``) can rebuild it from a sketch's saved config.
Layer 1 holds fiducials and labels (plot it black); pen ``i`` is layer ``i + 2``.

vsketch only picks up Params defined on the sketch class itself, so the
parameters every sketch shares are created fresh per class by
:func:`attach_common`.
"""
import pathlib
import sys

import vsketch

REPO = pathlib.Path(__file__).resolve().parents[1]
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))
from colorcal.chart import DEFAULT_PARAMS, build_chart            # noqa: E402
from colorcal.pens_io import config_names                         # noqa: E402
from penfill import draw_geometry, install_swatches, load_pens    # noqa: E402
from penfill.tone import ED_KERNELS, TONE_METHODS                 # noqa: E402

PENS_DIR = REPO / "pens"
PENS = load_pens(PENS_DIR)                     # {pen name: "#rrggbb"}
PEN_NAMES = list(PENS)
CONFIG_CHOICES = ["none"] + list(config_names(PENS_DIR))
install_swatches(PENS)                         # colour swatches in GUI dropdowns

D = DEFAULT_PARAMS


def common_params() -> dict:
    """Page, ramp and fill-method parameters shared by all three sketches."""
    P = vsketch.Param
    return {
        "method": P(D["method"], choices=TONE_METHODS),
        # Estimated pen width (mm); 0 = use the scanned width from pens/calibration.
        "pen_width": P(D["pen_width"], min_value=0.0, decimals=2),
        "solid_coverage": P(D["solid_coverage"], min_value=1.0, decimals=2),
        "steps": P(D["steps"]),                         # tone ramp, percent
        "patch_size": P(D["patch_size"], min_value=5.0, decimals=1),   # mm
        "page": P(D["page"], choices=["a4", "a3"]),
        "page_index": P(D["page_index"], min_value=0),
        "label_size": P(D["label_size"], min_value=1.0, decimals=1),
        # ── method details (ignored by methods that don't use them) ──────────
        "ed_pitch": P(D["ed_pitch"], min_value=0.0, decimals=2),       # 0 = pen width
        "ed_cell": P(D["ed_cell"], min_value=0.0, decimals=2),         # 0 = pen width
        "ed_kernel": P(D["ed_kernel"], choices=ED_KERNELS),
        "serpentine": P(D["serpentine"]),
        # At most min_dash_pct % of dashes may be shorter than min_dash (mm).
        "min_dash": P(D["min_dash"], min_value=0.0, decimals=2),
        "min_dash_pct": P(D["min_dash_pct"], min_value=0.0, max_value=100.0, decimals=1),
        # Widen ED line spacing in light tones so dashes reach min_dash.
        "ed_vary_pitch": P(D["ed_vary_pitch"]),
        "ed_max_pitch": P(D["ed_max_pitch"], min_value=0.0, decimals=2),   # 0 = 4×ed_pitch
        "dash_start_gain": P(D["dash_start_gain"], decimals=2),
        "dot_scale": P(D["dot_scale"], min_value=1.0, decimals=2),
        "squiggle_pitch": P(D["squiggle_pitch"], min_value=0.0, decimals=2),  # 0 = 3×w
    }


def mix_params() -> dict:
    """Overprint-chart parameters shared by the overprint and cmyk sketches."""
    P = vsketch.Param
    return {
        "pair_levels": P(D["pair_levels"]),             # pair grid, percent
        "n_validation": P(D["n_validation"], min_value=0),
        "validation_seed": P(D["validation_seed"]),
    }


def attach(cls, params: dict):
    """Add Params to a sketch class (after its own, so they list below them)."""
    for name, param in params.items():
        setattr(cls, name, param)
    return cls


def sketch_config(sketch) -> dict:
    """The sketch's current parameter values (what vsketch saves as a config)."""
    return {name: getattr(sketch, name) for name in type(sketch).get_params()}


def draw_chart(sketch, vsk: vsketch.Vsketch) -> None:
    chart = build_chart(sketch_config(sketch), PENS_DIR)
    W, H = chart.page_size
    vsk.size(f"{W}mmx{H}mm")
    vsk.scale("mm")
    geom, texts = chart.render()
    draw_geometry(vsk, geom)
    vsk.stroke(1)
    for text, x, y, size, align in texts:
        vsk.text(text, x, y, size=size, align=align)
    cmds = ['color --layer 1 #000000 name --layer 1 "labels + fiducials"']
    for p in chart.pens:
        name = p.name.replace('"', "'")
        cmds.append(f'color --layer {p.layer} {p.color} name --layer {p.layer} "{name}"')
    vsk.vpype(" ".join(cmds))


def finalize_chart(vsk: vsketch.Vsketch) -> None:
    vsk.vpype("linemerge linesimplify reloop linesort")
