"""ColorSwatch / overprint — any ink set (extended gamut, up to ~7 inks).

Solid overprints (Neugebauer primaries), single-ink ramps, pair grids and
held-out validation mixes, for ``python -m colorcal fit-set``.  For a plain
C, M, Y, K set use the ``cmyk`` sketch instead.
"""
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import vsketch                                                     # noqa: E402
from swatch_common import (D, attach, common_params, draw_chart,   # noqa: E402
                           finalize_chart, mix_params)


class SwatchOverprintSketch(vsketch.SketchClass):
    # Pens in plot (= layer) order, one per line or ';'-separated.  Names not in
    # pens/*.toml are new pens; "Name=#rrggbb" sets their preview colour.
    pens = vsketch.Param(D["pens"])
    angles = vsketch.Param(D["angles"])               # degrees, cycled over the pens
    max_primary_inks = vsketch.Param(D["max_primary_inks"], min_value=1, max_value=7)

    def draw(self, vsk: vsketch.Vsketch) -> None:
        draw_chart(self, vsk)

    def finalize(self, vsk: vsketch.Vsketch) -> None:
        finalize_chart(vsk)


attach(SwatchOverprintSketch, mix_params())
attach(SwatchOverprintSketch, common_params())

if __name__ == "__main__":
    SwatchOverprintSketch.display()
