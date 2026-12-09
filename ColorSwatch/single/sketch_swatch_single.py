"""ColorSwatch / single — one row per pen: width lines, solid and a tone ramp.

For measuring pens (colour, true line width, tone response) and updating
pens/*.toml via ``python -m colorcal measure`` + ``update-pens``.
"""
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import vsketch                                                     # noqa: E402
from swatch_common import (CONFIG_CHOICES, D, attach, common_params,  # noqa: E402
                           draw_chart, finalize_chart)


class SwatchSingleSketch(vsketch.SketchClass):
    pen_config = vsketch.Param(D["pen_config"], choices=CONFIG_CHOICES)  # all pens of a TOML
    # Extra pens, one per line (or ';'-separated).  Names not in pens/*.toml are
    # new pens; "Name=#rrggbb" sets their preview colour.
    pens = vsketch.Param(D["pens"])
    order = vsketch.Param(D["order"], choices=["file", "hue"])
    angle = vsketch.Param(15.0, decimals=1)          # hatch angle, degrees

    def draw(self, vsk: vsketch.Vsketch) -> None:
        draw_chart(self, vsk)

    def finalize(self, vsk: vsketch.Vsketch) -> None:
        finalize_chart(vsk)


attach(SwatchSingleSketch, common_params())

if __name__ == "__main__":
    SwatchSingleSketch.display()
