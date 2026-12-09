import pathlib
import sys

import vpype as vp
import vsketch

# Make the sibling geometry module importable when run via `vsk run`.
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from circle_geometry import (BOUNDARY_MODES, boundary_points, chord_intersections,
                             grow_radii, half_nearest_radii)


class ModuloMultiplication01Sketch(vsketch.SketchClass):
    r = vsketch.Param(4.0)
    multiplier = vsketch.Param(8)
    n = vsketch.Param(10)
    # half_nn: radius = half the nearest-neighbour distance (never overlap, rarely touch)
    # grow:    all circles grow together until each touches a circle or the boundary
    circle_mode = vsketch.Param("half_nn", choices=["half_nn", "grow"])
    boundary = vsketch.Param("wall", choices=BOUNDARY_MODES)   # grow mode only
    # Page & layout
    page_size = vsketch.Param("10cmx10cm")
    landscape = vsketch.Param(False)
    pen_width = vsketch.Param(0.3, min_value=0.01, decimals=2, unit="mm")
    offset_x = vsketch.Param(0.0)
    offset_y = vsketch.Param(0.0)
    # Labels
    show_text = vsketch.Param(True)
    text_size = vsketch.Param(0.25)
    text_offset_x = vsketch.Param(0.0)
    text_offset_y = vsketch.Param(0.0)

    def draw(self, vsk: vsketch.Vsketch) -> None:
        vsk.size(self.page_size, landscape=self.landscape, center=False)
        vsk.penWidth(self.pen_width)  # Param unit="mm" -> value already in px
        vsk.scale("cm")

        centres = chord_intersections(self.n, self.multiplier, self.r)
        circle = boundary_points(self.n, self.r)
        if self.circle_mode == "grow":
            radii = grow_radii(centres, self.r, self.boundary, circle)
        else:
            radii = half_nearest_radii(centres, circle)
        print(str(len(centres)))

        # Diagram centre at the page centre, shifted by the offsets (cm).
        px_per_cm = vp.convert_length("1cm")
        vsk.translate(
            vsk.width / px_per_cm / 2 + self.offset_x,
            vsk.height / px_per_cm / 2 + self.offset_y,
        )

        for (x, y), rad in zip(centres, radii):
            vsk.circle(x, y, radius=rad)

        if self.show_text:
            sz = str(self.text_size)
            ty = self.r + self.text_offset_y
            vsk.text(text=f'n={self.n}',          x=-self.r + self.text_offset_x, y=ty, size=sz, mode="transform", font="futural")
            vsk.text(text=f'x={self.multiplier}', x= self.r - self.text_offset_x, y=ty, size=sz, mode="transform", font="futural", align="right")


    def finalize(self, vsk: vsketch.Vsketch) -> None:
        vsk.vpype("linemerge linesimplify reloop linesort")


if __name__ == "__main__":
    ModuloMultiplication01Sketch.display()
