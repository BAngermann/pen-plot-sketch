"""ColorSwatch / cmyk — exactly four inks in C, M, Y, K roles.

Everything the overprint chart has, plus grey-balance grids, CMY grey under K
(for K generation) and rich blacks.  ``python -m colorcal fit-set`` on it
also reports the CMY grey axis.
"""
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import vsketch                                                     # noqa: E402
from swatch_common import (D, PEN_NAMES, attach, common_params,    # noqa: E402
                           draw_chart, finalize_chart, mix_params)


def _default(name: str) -> str:
    return name if name in PEN_NAMES else (PEN_NAMES[0] if PEN_NAMES else "")


class SwatchCmykSketch(vsketch.SketchClass):
    # Plotted in this order: C, M, Y, K (layers 2–5).
    pen_c = vsketch.Param(_default("Diamine Forever Aqua Surf"), choices=PEN_NAMES)
    pen_m = vsketch.Param(_default("Diamine Forever Hot Magenta"), choices=PEN_NAMES)
    pen_y = vsketch.Param(_default("Diamine Forever Solar Yellow"), choices=PEN_NAMES)
    pen_k = vsketch.Param(_default("Diamine Forever Raven"), choices=PEN_NAMES)
    angle_c = vsketch.Param(15.0, decimals=1)        # classic screen angles
    angle_m = vsketch.Param(75.0, decimals=1)
    angle_y = vsketch.Param(0.0, decimals=1)
    angle_k = vsketch.Param(45.0, decimals=1)
    grey_levels = vsketch.Param(D["grey_levels"])     # grey-balance levels, percent
    grey_offset = vsketch.Param(D["grey_offset"], min_value=0.0, decimals=1)  # ±M/Y, percent

    def draw(self, vsk: vsketch.Vsketch) -> None:
        draw_chart(self, vsk)

    def finalize(self, vsk: vsketch.Vsketch) -> None:
        finalize_chart(vsk)


attach(SwatchCmykSketch, mix_params())
attach(SwatchCmykSketch, common_params())

if __name__ == "__main__":
    SwatchCmykSketch.display()
