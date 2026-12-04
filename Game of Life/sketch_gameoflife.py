import pathlib
import sys

import vpype as vp
from shapely.geometry import box as shapely_box
import vsketch

# Make the repo-root `penfill` / `isometric` packages and this folder importable.
_HERE = pathlib.Path(__file__).resolve().parent
_REPO = _HERE.parent
sys.path.insert(0, str(_REPO))
sys.path.insert(0, str(_HERE))
from penfill import (FillSpec, GLYPH_TYPES, GRID_TYPES, PATTERN_NAMES,
                     crop_geometry, draw_geometry, install_swatches, load_pens)
from isometric import project, render_voxels
import golife

PENS = load_pens(_REPO / "pens")
PEN_NAMES = list(PENS)
COLOR_CHOICES = ["none"] + PEN_NAMES
FILL_CHOICES = ["none"] + PATTERN_NAMES      # "none" -> outline only for that face
install_swatches(PENS)

# "facing" mode: one layer per visible face kind (outline on layer 4).  "age"
# mode: one layer per palette colour (1..n); its outline goes on layer n+1.
LAYER = {"top": 1, "right": 2, "left": 3}
OUTLINE_LAYER = 4
N_AGE_COLORS = 16



class GameOfLifeSketch(vsketch.SketchClass):
    # NOTE: all lengths below are plain numbers (cells / generations / cm) — no
    # unit="mm" except pen_width, since unit="mm" returns pixels.

    # ── Initial state (lives on an unbounded plane, centred on cell 0,0) ────────
    initial = vsketch.Param("random", choices=golife.PATTERN_NAMES)
    custom_pattern = vsketch.Param(".OO/OO./.O.")   # '/'-separated rows, O = alive
    soup_width = vsketch.Param(17, min_value=1)     # random soup size (cells)
    soup_height = vsketch.Param(17, min_value=1)
    soup_density = vsketch.Param(0.3, min_value=0.0, max_value=1.0, decimals=2)

    # Rule: "life" = Conway B3/S23, "highlife" = B36/S23 (adds birth on 6 neighbours).
    rule = vsketch.Param("life", choices=golife.RULE_NAMES)

    # ── Rendered volume (bounding box) — the universe itself is unbounded ───────
    box_width = vsketch.Param(60, min_value=1)      # cells along first cell axis
    box_height = vsketch.Param(60, min_value=1)     # cells along second cell axis
    box_time = vsketch.Param(60, min_value=1)       # generations (slices)
    # Move the window: universe offsets of the box's min corner (cells), and the
    # first rendered generation.  Negative cell offsets are allowed.
    offset_x = vsketch.Param(-30)
    offset_y = vsketch.Param(-30)
    # May be negative: generations before 0 are taken to be entirely dead, so the
    # slices before the initial state are empty.
    time_offset = vsketch.Param(0)

    # ── Orientation ─────────────────────────────────────────────────────────────
    # time_axis: which voxel axis time runs along.  "decreasing" = generation 0 at
    # the high end, later slices toward lower coordinates (z + decreasing = start
    # at the top, stack downward).  The cell axes are the remaining two (cyclic).
    time_axis = vsketch.Param("z", choices=["z", "x", "y"])
    time_direction = vsketch.Param("increasing", choices=["decreasing", "increasing"])
    swap_cell_axes = vsketch.Param(False)           # transpose the cell grid

    # ── Page ────────────────────────────────────────────────────────────────────
    # page_size: any size vsketch/vpype understands, e.g. "a4", "a3", "letter",
    # or explicit "21x29.7cm" / "210x297mm".  landscape swaps width and height.
    page_size = vsketch.Param("a4")
    landscape = vsketch.Param(False)
    voxel_size = vsketch.Param(0.3, min_value=0.02, decimals=2)   # cm per cell edge
    pen_width = vsketch.Param(0.3, min_value=0.01, decimals=2, unit="mm")

    # ── Panel layout (as in Lsys): a panels_x × panels_y grid of equal panels,
    # filled row by row from the top left.  margin_* = exterior margin, gap_* =
    # space between panels (cm).  Panel k shows the window moved on by
    # k × panel_time_step generations and, for random soups, the vsketch seed
    # advanced by k × panel_seed_step (0 = every panel uses the same soup).
    panels_x = vsketch.Param(1, min_value=1)
    panels_y = vsketch.Param(1, min_value=1)
    margin_x = vsketch.Param(0.0, min_value=0.0, decimals=2)
    margin_y = vsketch.Param(0.0, min_value=0.0, decimals=2)
    gap_x = vsketch.Param(0.0, min_value=0.0, decimals=2)
    gap_y = vsketch.Param(0.0, min_value=0.0, decimals=2)
    # What is centred in (and, with panel_fit, scaled to) the panel: "box" = the
    # full render window's isometric silhouette, so the placement doesn't depend
    # on which cells happen to be alive (panels line up, empty slices keep their
    # space); "drawing" = the bounding box of the lines actually drawn.
    panel_center = vsketch.Param("box", choices=["box", "drawing"])
    panel_fit = vsketch.Param(False)     # scale each drawing to fill its panel
    # Crop each drawing to its panel rectangle (whatever overflows is cut off, so
    # neighbouring panels never overlap).  Composition is unchanged: the drawing
    # is placed first, then cut.  A no-op with panel_fit, which already fits.
    panel_crop = vsketch.Param(False)
    panel_time_step = vsketch.Param(0)   # generations added to time_offset per panel
    panel_seed_step = vsketch.Param(0)   # seed increment per panel (random soup)

    # ── Colour mode ─────────────────────────────────────────────────────────────
    # "facing": colour by face (top/right/left_color below).
    # "age": colour each voxel by its age = the number of consecutive generations
    # the cell has been alive, counting the current one (newborn = 1, survived
    # once = 2, ...).  Age k uses palette colour k; the palette is age_color_1..
    # up to the first "none".  Ages beyond the palette length are clamped to the
    # last colour ("clamp") or wrap around ("mod").  The per-facing pattern/
    # spacing/angle still apply, so the facings stay distinguishable.
    color_mode = vsketch.Param("facing", choices=["facing", "age"])
    age_overflow = vsketch.Param("clamp", choices=["clamp", "mod"])
    age_color_1 = vsketch.Param("Black 24", choices=COLOR_CHOICES)
    age_color_2 = vsketch.Param(next((n for n in PEN_NAMES if n != "Black 24"), "Black 24"),
                                choices=COLOR_CHOICES)
    age_color_3 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_4 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_5 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_6 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_7 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_8 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_9 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_10 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_11 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_12 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_13 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_14 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_15 = vsketch.Param("none", choices=COLOR_CHOICES)
    age_color_16 = vsketch.Param("none", choices=COLOR_CHOICES)

    # ── Fill: one pattern + colour + angle per facing ───────────────────────────
    top_pattern = vsketch.Param("hatch", choices=FILL_CHOICES)
    right_pattern = vsketch.Param("hatch", choices=FILL_CHOICES)
    left_pattern = vsketch.Param("hatch", choices=FILL_CHOICES)
    top_spacing = vsketch.Param(0.07, min_value=0.01, decimals=3)   # cm
    right_spacing = vsketch.Param(0.03, min_value=0.01, decimals=3)
    left_spacing = vsketch.Param(0.05, min_value=0.01, decimals=3)
    top_angle = vsketch.Param(30.0)
    right_angle = vsketch.Param(-30.0)
    left_angle = vsketch.Param(90.0)
    size_ratio = vsketch.Param(0.4, min_value=0.05, decimals=2)    # glyph size/spacing
    grid_type = vsketch.Param("hex", choices=GRID_TYPES)
    glyph_type = vsketch.Param("dash", choices=GLYPH_TYPES)

    top_color = vsketch.Param("Black 24", choices=COLOR_CHOICES)
    right_color = vsketch.Param("Black 24", choices=COLOR_CHOICES)
    left_color = vsketch.Param("Black 24", choices=COLOR_CHOICES)
    draw_outline = vsketch.Param(False)
    outline_color = vsketch.Param("none", choices=COLOR_CHOICES)   # "none" -> black
    # age mode only: draw each outline on its cell's age-colour layer (so in that
    # pen/colour) instead of the shared outline layer / outline_color.
    outline_by_age = vsketch.Param(False)

    # ── helpers ─────────────────────────────────────────────────────────────────
    def _initial_cells(self, vsk: vsketch.Vsketch):
        if self.initial == "random":
            return golife.random_soup(self.soup_width, self.soup_height,
                                      self.soup_density, lambda: vsk.random(1))
        if self.initial == "custom":
            return golife.parse_pattern(self.custom_pattern)
        return golife.parse_pattern(golife.PATTERNS[self.initial])

    def _spec(self, pattern: str, layer: int, spacing: float, angle: float):
        if pattern == "none":
            return None
        if pattern == "solid":
            return FillSpec("solid", layer, {})
        if pattern == "hatch":
            return FillSpec("hatch", layer, dict(spacing=spacing, angle=angle))
        return FillSpec("glyph_grid", layer,
                        dict(grid=self.grid_type, spacing=spacing,
                             size=spacing * self.size_ratio,
                             glyph=self.glyph_type, angle=angle))

    def _age_palette(self):
        """Age-colour pen names, truncated at the first "none" (at least one)."""
        names = []
        for i in range(1, N_AGE_COLORS + 1):
            c = getattr(self, f"age_color_{i}")
            if c == "none":
                break
            names.append(c)
        return names or [PEN_NAMES[0] if PEN_NAMES else "none"]

    def _hex(self, name: str) -> str:
        return "black" if name == "none" else PENS.get(name, "black")

    # ── draw ────────────────────────────────────────────────────────────────────
    def _panel_rects(self, page_w, page_h):
        """(x, y, w, h) in cm of every panel, row by row from the top left."""
        cols, rows = int(self.panels_x), int(self.panels_y)
        w = (page_w - 2 * self.margin_x - (cols - 1) * self.gap_x) / cols
        h = (page_h - 2 * self.margin_y - (rows - 1) * self.gap_y) / rows
        if w <= 0 or h <= 0:
            raise ValueError(f"margins/gaps leave no room for the panels "
                             f"(panel size {w:.2f} x {h:.2f} cm)")
        return [(self.margin_x + c * (w + self.gap_x),
                 self.margin_y + r * (h + self.gap_y), w, h)
                for r in range(rows) for c in range(cols)]

    # ── draw ────────────────────────────────────────────────────────────────────
    def draw(self, vsk: vsketch.Vsketch) -> None:
        # center=False: panels are placed explicitly, so disable vsketch's
        # automatic centring of the whole drawing on the page.
        vsk.size(self.page_size, landscape=self.landscape, center=False)
        vsk.penWidth(self.pen_width)
        vsk.scale("cm")
        px_per_cm = vp.convert_length("1cm")
        page_w, page_h = vsk.width / px_per_cm, vsk.height / px_per_cm

        age_mode = self.color_mode == "age"
        palette = self._age_palette()
        n = len(palette)
        clamp = self.age_overflow == "clamp"
        # Palette layer (1..n) for a cell of the given age.
        layer_of = lambda age: (min(age - 1, n - 1) if clamp else (age - 1) % n) + 1
        faces = {"top": (self.top_pattern, self.top_spacing, self.top_angle),
                 "right": (self.right_pattern, self.right_spacing, self.right_angle),
                 "left": (self.left_pattern, self.left_spacing, self.left_angle)}
        facing_specs = {k: self._spec(v[0], LAYER[k], *v[1:]) for k, v in faces.items()}
        age_specs = {(layer, k): self._spec(v[0], layer, *v[1:])
                     for layer in range(1, n + 1) for k, v in faces.items()}
        age_outline_layer = n + 1
        base_seed = vsk.random_seed           # the GUI seed
        for k, (px, py, pw, ph) in enumerate(self._panel_rects(page_w, page_h)):
            # Panel k: reseed (panel 0 reproduces the plain GUI-seeded soup).
            vsk.randomSeed(base_seed + k * self.panel_seed_step)
            voxels = golife.build_voxels(
                self._initial_cells(vsk),
                cell_x=self.offset_x, cell_y=self.offset_y,
                width=self.box_width, height=self.box_height,
                t_start=self.time_offset + k * self.panel_time_step,
                duration=self.box_time,
                time_axis=self.time_axis,
                decreasing=self.time_direction == "decreasing",
                swap_cells=self.swap_cell_axes, rule=self.rule)
            if age_mode:
                # Voxel colour comes from box.key; group_key stops coplanar
                # merging across cells that map to different palette colours.
                resolver = lambda box, kind, v=voxels: age_specs[(layer_of(v[box.key]), kind)]
                group_key = lambda box, kind, v=voxels: layer_of(v[box.key])
            else:
                resolver = lambda box, kind: facing_specs[kind]
                group_key = None
            outline = (age_outline_layer if age_mode else OUTLINE_LAYER) \
                if self.draw_outline else None
            if outline and age_mode and self.outline_by_age:
                outline = lambda box, kind, v=voxels: layer_of(v[box.key])
            geom = render_voxels(set(voxels), resolver, scale=self.voxel_size,
                                 outline_layer=outline,
                                 group_key=group_key)
            pts = [p for prim in geom for p in prim[2]]
            if not pts:
                continue
            if self.panel_center == "box":
                dx, dy, dz = golife.box_dims(self.box_width, self.box_height,
                                             self.box_time, self.time_axis,
                                             self.swap_cell_axes)
                pts = [project(x, y, z, self.voxel_size)
                       for x in (0, dx) for y in (0, dy) for z in (0, dz)]
            x0, x1 = min(p[0] for p in pts), max(p[0] for p in pts)
            y0, y1 = min(p[1] for p in pts), max(p[1] for p in pts)
            fit = 1.0
            if self.panel_fit and x1 > x0 and y1 > y0:
                fit = min(pw / (x1 - x0), ph / (y1 - y0))
            if self.panel_crop:
                # The panel rectangle expressed in the drawing's own coordinates
                # (it is centred on the drawing's bbox centre, at 1/fit scale).
                cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
                hw, hh = pw / fit / 2, ph / fit / 2
                geom = crop_geometry(geom, shapely_box(cx - hw, cy - hh, cx + hw, cy + hh))
            # Centre the (optionally scaled) drawing's bounding box in its panel.
            vsk.pushMatrix()
            vsk.translate(px + pw / 2, py + ph / 2)
            vsk.scale(fit)
            vsk.translate(-(x0 + x1) / 2, -(y0 + y1) / 2)
            draw_geometry(vsk, geom)
            vsk.popMatrix()

        if age_mode:
            parts = [f"color --layer {i + 1} {self._hex(c)}" for i, c in enumerate(palette)]
            outline_layer = age_outline_layer
        else:
            parts = [f"color --layer {LAYER['top']} {self._hex(self.top_color)}",
                     f"color --layer {LAYER['right']} {self._hex(self.right_color)}",
                     f"color --layer {LAYER['left']} {self._hex(self.left_color)}"]
            outline_layer = OUTLINE_LAYER
        if self.draw_outline and not (age_mode and self.outline_by_age):
            parts.append(f"color --layer {outline_layer} {self._hex(self.outline_color)}")
        vsk.vpype(" ".join(parts))

    def finalize(self, vsk: vsketch.Vsketch) -> None:
        vsk.vpype("linemerge linesimplify reloop linesort")


if __name__ == "__main__":
    GameOfLifeSketch.display()
