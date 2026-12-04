"""ColorSwatch — calibration charts for pens and CMYK / extended-gamut overprints.

The layout lives in ``colorcal.chart`` so the scan reader (``python -m colorcal
measure``) can rebuild it from the same config JSON.  Layer 1 holds fiducials
and labels (plot it black); pen ``i`` is layer ``i + 2``.
"""
import pathlib
import sys

import vsketch

_REPO = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(_REPO))
from colorcal.chart import DEFAULT_PARAMS, build_chart          # noqa: E402
from colorcal.pens_io import config_names                       # noqa: E402
from penfill import draw_geometry, install_swatches, load_pens  # noqa: E402
from penfill.tone import ED_KERNELS, TONE_METHODS               # noqa: E402

PENS = load_pens(_REPO / "pens")
CONFIG_CHOICES = ["none"] + list(config_names(_REPO / "pens"))
install_swatches(PENS)

D = DEFAULT_PARAMS


class ColorswatchSketch(vsketch.SketchClass):
    # ── what to plot ─────────────────────────────────────────────────────────
    mode = vsketch.Param(D["mode"], choices=["single", "overprint"])
    pen_config = vsketch.Param(D["pen_config"], choices=CONFIG_CHOICES)
    # Extra pens, one per line (or ';'-separated), in plot order.  Names not in
    # pens/*.toml are new pens; "Name=#rrggbb" sets their preview colour.
    pens = vsketch.Param(D["pens"])
    order = vsketch.Param(D["order"], choices=["file", "hue"])
    method = vsketch.Param(D["method"], choices=TONE_METHODS)
    # Estimated pen width (mm); 0 = use the scanned width from pens/calibration.
    pen_width = vsketch.Param(D["pen_width"], min_value=0.0, decimals=2)
    angles = vsketch.Param(D["angles"])            # degrees, cycled over pens (overprint)
    solid_coverage = vsketch.Param(D["solid_coverage"], min_value=1.0, decimals=2)
    steps = vsketch.Param(D["steps"])              # tone ramp, percent
    pair_levels = vsketch.Param(D["pair_levels"])  # overprint pair grid, percent
    n_validation = vsketch.Param(D["n_validation"], min_value=0)
    validation_seed = vsketch.Param(D["validation_seed"])
    max_primary_inks = vsketch.Param(D["max_primary_inks"], min_value=1, max_value=7)
    # ── page ────────────────────────────────────────────────────────────────
    patch_size = vsketch.Param(D["patch_size"], min_value=5.0, decimals=1)   # mm
    page = vsketch.Param(D["page"], choices=["a4", "a3"])
    page_index = vsketch.Param(D["page_index"], min_value=0)
    label_size = vsketch.Param(D["label_size"], min_value=1.0, decimals=1)
    # ── method details ───────────────────────────────────────────────────────
    ed_pitch = vsketch.Param(D["ed_pitch"], min_value=0.0, decimals=2)   # 0 = pen width
    ed_cell = vsketch.Param(D["ed_cell"], min_value=0.0, decimals=2)     # 0 = pen width
    min_dash = vsketch.Param(D["min_dash"], min_value=0.0, decimals=2)
    ed_kernel = vsketch.Param(D["ed_kernel"], choices=ED_KERNELS)
    serpentine = vsketch.Param(D["serpentine"])
    dash_start_gain = vsketch.Param(D["dash_start_gain"], decimals=2)
    dot_scale = vsketch.Param(D["dot_scale"], min_value=1.0, decimals=2)
    squiggle_pitch = vsketch.Param(D["squiggle_pitch"], min_value=0.0, decimals=2)  # 0 = 3×w

    def chart_params(self) -> dict:
        return {k: getattr(self, k) for k in DEFAULT_PARAMS}

    def draw(self, vsk: vsketch.Vsketch) -> None:
        chart = build_chart(self.chart_params(), _REPO / "pens")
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

    def finalize(self, vsk: vsketch.Vsketch) -> None:
        vsk.vpype("linemerge linesimplify reloop linesort")


if __name__ == "__main__":
    ColorswatchSketch.display()
