# Modulo Multiplication

Each sketch in this folder visualises the same underlying structure: connect point `i` on a circle to point `(i × multiplier) mod n`. Varying `n` and `multiplier` produces cardioids, roses, and other envelope patterns familiar from times-table drawings.

The sketches approach that structure from different directions:

- **`modulo_multiplication_01`** — a single multiplication table at high resolution. Fix `n` and `multiplier`, then explore the geometry deeply: straight chords, hyperbolic geodesics, circle inversion, clipping. Good for producing a finished piece from one particular table.
- **`modulo_multiplication_01_b`** — a generative multiples grid. Sweep ranges of `n` and `multiplier` simultaneously to see many tables at once and spot patterns across them (symmetries, duplicates, families of shapes).
- **`modulo_multiplication_02`** — non-overlapping circles centred on the chord intersection points, either half the nearest-neighbour distance or grown until each touches a neighbour. The chords themselves are not drawn.
- **`modulo_multiplication_03`** — a Voronoi diagram seeded at the chord intersections, with optional pattern fills.

---

## `modulo_multiplication_01` — single table, detailed view

### Geometry
| Parameter | Default | Description |
|-----------|---------|-------------|
| `r` | 4.0 | Radius of the boundary circle (cm) |
| `n` | 500 | Number of points equally spaced on the circle |
| `multiplier` | 8 | The multiplication factor; each point `i` connects to `(i × multiplier) mod n` |

### Drawing modes
| Parameter | Default | Description |
|-----------|---------|-------------|
| `hyperbolic` | False | Draw lines as hyperbolic geodesics (circular arcs orthogonal to the boundary circle) instead of straight chords |
| `draw_interior` | True | Draw the interior lines/arcs (inside the boundary circle) |
| `interior_i_start` | 0 | First index `i` to include in interior drawing (inclusive) |
| `interior_i_stop` | 0 | Last index `i` to include in interior drawing (exclusive); 0 = draw all up to `n` |
| `draw_inverted` | False | Draw the image of each line/arc under inversion in the boundary circle. For chords this produces arcs through the origin; for hyperbolic arcs it produces the complementary arc on the same circle, which lies outside the boundary |
| `exterior_i_start` | 0 | First index `i` to include in inverted/exterior drawing (inclusive) |
| `exterior_i_stop` | 0 | Last index `i` to include in inverted/exterior drawing (exclusive); 0 = draw all up to `n` |

### Clipping (applies to inverted arcs and exterior geometry)
| Parameter | Default | Description |
|-----------|---------|-------------|
| `cutoff_r` | 4.5 | Half-height of the clip region (cm); also the radius for circular clipping |
| `square_clip` | False | Clip to a rectangle instead of a circle/ellipse |
| `clip_aspect_ratio` | 1.0 | Width-to-height ratio of the clip region; half-width = `cutoff_r × clip_aspect_ratio` |
| `clip_box_offset_x` | 0.0 | Shift the clip region centre horizontally (cm) |
| `clip_box_offset_y` | 0.0 | Shift the clip region centre vertically (cm) |
| `show_clip_boundary` | False | Draw the clip boundary (circle, ellipse, or rectangle) as a visible line |

### Page & layout
| Parameter | Default | Description |
|-----------|---------|-------------|
| `page_size` | "10cmx10cm" | Page size; accepts vpype format strings (`"a4"`, `"15cmx10cm"`, etc.) |
| `landscape` | False | Rotate page to landscape orientation |
| `offset_x` | 0.0 | Shift the entire drawing horizontally from the page centre (cm) |
| `offset_y` | 0.0 | Shift the entire drawing vertically from the page centre (cm) |
| `multipass` | True | Run vpype `multipass` in `finalize` to double every stroke (useful for pen plotters); disable to export single-pass lines |

### Labels
| Parameter | Default | Description |
|-----------|---------|-------------|
| `show_circle` | True | Draw the boundary circle |
| `show_text` | True | Draw `n` and `multiplier` labels at the bottom corners of the clip region |
| `text_size` | 0.5 | Font size of the labels (cm) |
| `text_offset_x` | 0.0 | Nudge both labels inward from the clip corners (positive = toward centre) |
| `text_offset_y` | 0.0 | Shift both labels vertically from the clip bottom edge (cm) |

---

## `modulo_multiplication_01_b` — comparison grid

Draws a grid of circles: rows correspond to values of `n`, columns to values of `multiplier`. Each cell shows the full multiplication table for that `(n, multiplier)` pair, making symmetries and duplicates immediately visible across the grid.

For each row the sketch also prints, to the console, how many of that row's multipliers produce identical wiring diagrams (`redundant pairs`) — a quick way to gauge how much of a multiplier range is duplicate before committing to a plot.

### Grid
| Parameter | Default | Description |
|-----------|---------|-------------|
| `r` | 1.0 | Radius of each circle in the grid (cm) |
| `n_min` | 2 | First value of `n` to draw (inclusive) |
| `n_max` | 8 | Last value of `n` to draw (inclusive) |
| `multiplier_min` | 0 | First multiplier column to draw (inclusive) |
| `multiplier_max` | −1 | Last multiplier column to draw (inclusive); −1 = use `n` for each row, i.e. show all multipliers 0 … n |

### Multiplier window shift
By default every row draws the same multiplier range. These parameters slide that window as `n` increases, so each row can show a different band of multipliers (e.g. tracking `multiplier ≈ n/2`).

| Parameter | Default | Description |
|-----------|---------|-------------|
| `multiplier_min_step` | 0 | Amount added to `multiplier_min` per increment of `n` (0 = off) |
| `multiplier_max_step` | 0 | Amount added to `multiplier_max` per increment of `n` (0 = off) |
| `multiplier_step_parity` | "all" | Apply the step on every row (`all`) or only on rows whose `n` is `even` / `odd` |
| `align_by_multiplier` | False | Shift each row right so columns line up by multiplier value (a staircase gap opens on the left) instead of every row starting at the page edge |

### Layout
| Parameter | Default | Description |
|-----------|---------|-------------|
| `page_margin_x` | 1.5 | Horizontal margin from the page edge to the grid (cm) |
| `page_margin_y` | 1.5 | Vertical margin from the page edge to the grid (cm) |
| `plot_margin_x` | 0.7 | Horizontal gap between circles (cm) |
| `plot_margin_y` | 0.7 | Vertical gap between circles (cm) |
| `hex_grid` | False | Pack rows in a hexagonal (offset) arrangement: odd rows are shifted half a column and row pitch drops to `√3·r`, so with zero plot margins neighbouring circles become tangent |
| `hex_shift_right` | True | Shift the offset rows right (False = left) |

### Hex-gap fill
When the hex grid packs circles tangent (zero plot margins), the curvilinear-triangle gaps between each triple of mutually tangent circles can be filled with concentric arcs drawn around the three circle centres. Only active when `hex_grid` is on.

| Parameter | Default | Description |
|-----------|---------|-------------|
| `fill_hex_gaps` | False | Fill the triangular gaps between tangent circles with concentric arcs |
| `gap_arc_step` | 0.03 | Radius increment between successive arcs (cm) |
| `fill_boundary` | True | Also arc the exposed (boundary) sectors of edge circles, so the grid outline matches the weight of the filled interior |

### Labels
| Parameter | Default | Description |
|-----------|---------|-------------|
| `show_text` | True | Draw row labels (`n=…`) and column headers (multiplier values). Column headers are suppressed for the hex grid or once a multiplier-window shift is active, since columns no longer map to a single multiplier |
| `text_scale` | 0.2 | Font size of the labels (cm) |

### Page
| Parameter | Default | Description |
|-----------|---------|-------------|
| `page_size` | "a4" | Page size; accepts vpype format strings (`"a4"`, `"a3"`, `"15cmx10cm"`, etc.) |
| `landscape` | False | Rotate page to landscape orientation |
| `show_guides` | False | Draw a centre-line guide that bisects the longer page dimension (or both axes for a square page); useful when plotting a large format in two passes on a smaller plotter |

---

## `modulo_multiplication_02` — circles at chord intersections

Instead of drawing the chords themselves, this sketch finds every point where two chords cross inside the boundary circle and draws a circle centred on each one. The chords never appear in the output; the pattern emerges from the circles alone.

How it works:

1. Build the `n` chords from point `i` to `(i × multiplier) mod n`.
2. Intersect every pair of chords (vectorised segment–segment test). Pairs that share an endpoint, are parallel, or are degenerate are skipped, and intersection points closer than `1e-9 × r` (several chords through one point) are merged.
3. Give each intersection a radius according to `circle_mode` (below) and draw the circle.
4. Label `n` (bottom left) and the multiplier as `x=…` (bottom right).

The number of intersection points is printed to the console. Intersection finding is O(n²) in numpy and the neighbour searches use a scipy KD-tree, so `n` in the hundreds is quick.

### Circle modes

- **`half_nn`** (default): find the distance `d` to the nearest *other* intersection or boundary point and use radius `d/2`. Two circles' radii never add up to more than the distance between their centres, so circles never overlap. They touch only when two points are each other's nearest neighbour; elsewhere gaps remain. Circles are small where intersections crowd together and large where they are sparse. `boundary` is ignored in this mode.
- **`grow`**: all circles grow at the same rate, and each one stops as soon as it touches another circle or the boundary. Circles still never overlap, but now every circle touches at least one neighbour (or the boundary), and each radius lies between `d/2` and `d`. Because all circles grow together, circles that are images of each other under the pattern's symmetries end up the same size, so mirror and rotational symmetry are kept.

In `grow` mode, `boundary` decides what stops circles near the edge:

| `boundary` | Effect |
|------------|--------|
| `wall` (default) | Circles stay inside the boundary circle and may stop against it |
| `points` | The `n` boundary points act as zero-size obstacles, as in `half_nn` |
| `none` | Only other circles stop growth, so every circle touches another circle; circles near the edge may extend outside the boundary |

The geometry lives in [`circle_geometry.py`](modulo_multiplication_02/circle_geometry.py) and is tested in `modulo_multiplication_02/tests/` (run `~/.local/pipx/venvs/vsketch/bin/python -m unittest discover tests` from `modulo_multiplication_02/`).

`finalize` runs vpype `linemerge linesimplify reloop linesort` to tidy the output for plotting.

| Parameter | Default | Description |
|-----------|---------|-------------|
| `r` | 4.0 | Radius of the boundary circle (cm) |
| `n` | 10 | Number of points on the circle |
| `multiplier` | 8 | Each point `i` connects to `(i × multiplier) mod n` |
| `circle_mode` | `half_nn` | `half_nn` or `grow`, see above |
| `boundary` | `wall` | What stops growth at the edge in `grow` mode: `wall`, `points` or `none` |

The boundary circle itself is not drawn.

### Display
| Parameter | Default | Description |
|-----------|---------|-------------|
| `show_text` | True | Draw `n` and `multiplier` labels |
| `text_size` | 0.25 | Label font size (cm) |
| `text_offset_x/y` | 0.0 | Nudge label position |

### Page & layout
| Parameter | Default | Description |
|-----------|---------|-------------|
| `page_size` | "10cmx10cm" | Page size |
| `landscape` | False | Swap the page's width and height |
| `pen_width` | 0.3 | Pen width (mm); sets vsketch's stroke width |
| `offset_x/y` | 0.0 | Shift the diagram from page centre (cm) |

---

## `modulo_multiplication_03` — Voronoi diagram of chord intersections

Computes every intersection point of the `n` chords, builds a Voronoi diagram seeded at those points, and draws the bounded cell edges. Each cell is labelled by how many chords pass through its seed point. Optionally fills cells using the shared [`penfill`](../../penfill/) library — solid, hatch, or glyph-grid patterns — and overlays the original chords.

Intersection coordinates are computed with 25-digit precision (via `mpmath`) to avoid catastrophic cancellation in nearly-parallel chord pairs, which otherwise breaks symmetry in symmetric diagrams.

### Geometry
| Parameter | Default | Description |
|-----------|---------|-------------|
| `r` | 10.0 | Radius of the boundary circle (cm) |
| `n` | 96 | Number of points on the circle |
| `multiplier` | 41 | Each point `i` connects to `(i × multiplier) mod n` |
| `add_circle` | True | Add the `n` boundary points as extra Voronoi seeds; anchors all cells so they are bounded |

### Display
| Parameter | Default | Description |
|-----------|---------|-------------|
| `show_text` | True | Draw `n` and `multiplier` labels |
| `text_size` | 0.25 | Label font size (cm) |
| `text_offset_x/y` | 0.0 | Nudge label position |
| `show_chords` | False | Overlay the chords and boundary circle |
| `chords_on_top` | True | Draw chord overlay above the Voronoi (False = below) |

### Fill
Fills are produced by the shared [`penfill`](../../penfill/) library. Cells are grouped by chord count (or neighbour count); each distinct count gets its own fill style and palette colour.

| Parameter | Default | Description |
|-----------|---------|-------------|
| `fill_cells` | False | Fill Voronoi cells |
| `fill_by_neighbors` | False | Group cells by number of Voronoi neighbours instead of chord count |
| `fill_pattern` | "glyph_grid" | penfill pattern: `solid`, `hatch`, or `glyph_grid` |
| `random_style` | True | Sample a random style per count from `fill_seed`; False = use the deterministic knobs below |
| `fill_seed` | 42 | Seed for per-count style sampling |
| `grid_global_origin` | True | All cells share one grid origin; False = each cell uses its own centroid |
| `fill_spacing` | 0.1 | Grid / hatch spacing (cm) |
| `size_ratio` | 0.3 | Glyph size as a fraction of `fill_spacing` (deterministic glyph_grid only) |

Deterministic knobs (used only when `random_style` is off):

| Parameter | Default | Description |
|-----------|---------|-------------|
| `grid_type` | "square" | Glyph grid lattice: `square`, `hex`, or `halton` |
| `glyph_type` | "dash" | Glyph drawn at each grid point (`dash`, `plus`, `circle`, `chevron`, `sine`, `sawtooth`, `triangle_wave`) |
| `grid_angle` | 0.0 | Rotation of the glyph grid (degrees) |
| `glyph_angle` | 0.0 | Rotation of each glyph (degrees) |
| `halton_base_x/y` | 2 / 3 | Halton bases (used when `grid_type` = `halton`); distinct small primes |
| `hatch_angle` | 45.0 | Hatch line angle (degrees) |
| `hatch_cross` | False | Add a second, perpendicular set of hatch lines |

### Colours
Up to six pen colours form the fill palette; pen names are loaded from the repo-root [`pens/`](../../pens/) configs and shown as swatches in the GUI dropdowns. Each distinct chord-count group is assigned a palette colour in turn (cycling if there are more counts than colours).

| Parameter | Default | Description |
|-----------|---------|-------------|
| `color_1 … color_6` | first pens / `none` | Fill palette; the first `none` slot ends the palette (so set `color_4 = none` to use three colours) |
| `outline_color` | "none" | Colour of the Voronoi outline (`none` = black) |
| `chord_color` | "none" | Colour of the chord overlay (`none` = black) |

### Page & layout
| Parameter | Default | Description |
|-----------|---------|-------------|
| `page_size` | "25cmx25cm" | Page size |
| `landscape` | False | Landscape orientation |
| `pen_width` | 0.3 | Pen width (mm); sets vsketch's stroke width |
| `offset_x/y` | 0.0 | Shift the diagram from page centre (cm) |

### Layer structure
Fills occupy palette layers 1…K (K = number of palette colours); the Voronoi outline is the next layer up, and the chord overlay (when shown) the layer above that. Colours are applied with vpype's `color --layer` command at the end of `draw()` so they appear in the GUI, and only for layers that actually contain geometry.

### Dependencies
`mpmath` is required for full precision. Install with:
```
pipx runpip vsketch install mpmath
```
Without it the sketch falls back to float64 arithmetic and may produce asymmetric results for symmetric `(n, multiplier)` pairs.
