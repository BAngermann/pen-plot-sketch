# Game of Life

Conway's Game of Life (B3/S23, or HighLife B36/S23) as a stack of isometric voxel slices: generation 0
on one side of the volume, each later generation one slice further along the time
axis. Rendered with [isometric](../isometric) (exact hidden-surface removal) and
filled per facing with [penfill](../penfill) — one pattern / colour / angle each
for the top, right and left faces.

## Model and coordinates

- **Unbounded universe.** Live cells are a sparse set (no edges, no wrap), so the
  universe has arbitrary size. The *bounding box only selects what is rendered*;
  cells outside it keep evolving and can drift into view.
- **Cell coordinates** are integers `(cx, cy)`, with `cx` growing right and `cy`
  growing down in the pattern text (row 0 is the first row). The universe origin
  `(0, 0)` is where every initial state is centred.
- **Generations** are numbered from 0 (the initial state). Each generation is one
  voxel thick, and consecutive generations are adjacent slices.
- Every live cell is a unit voxel; its edge is `voxel_size` cm on the page.

## Rule

`rule` — `life` (Conway, B3/S23) or `highlife` (B36/S23: also a birth with 6
neighbours; survival is unchanged). HighLife has a small replicator, so patterns
can differ markedly from Conway even from the same soup.

## Initial state

All initial states are centred on cell `(0, 0)`.

- `initial` — `random`, `custom`, or a named pattern: `r_pentomino`, `acorn`,
  `diehard`, `glider`, `gosper_glider_gun`, `pentadecathlon`, `lwss`, `31P8H4V0`.
- **Named patterns / `custom`:** the pattern's bounding box is centred with
  integer division, i.e. the cell at `((min+max)//2, (min+max)//2)` of its own
  extent sits on `(0, 0)`. `custom_pattern` is rows separated by `/`; `O`, `#` or
  `1` is alive, anything else (e.g. `.`) is dead. Example, a glider: `.O./..O/OOO`.
  `31P8H4V0` is a 31-cell period-8 spaceship travelling at c/2 toward −x (4 cells
  per 8 generations), so with time along `z` it leans across the stack; widen
  `box_width` or shift `offset_x` to follow it.
- **`random` soup:** `soup_width` × `soup_height` cells (`soup_width` along `cx`,
  `soup_height` along `cy`), each alive with probability `soup_density` (0–1).
  The soup covers `cx ∈ [-W//2, W - W//2 - 1]` and `cy ∈ [-H//2, H - H//2 - 1]`
  (integer division), so it is centred on the origin:
  - a 20 × 20 soup covers `[-10, 9] × [-10, 9]` (**not** `[0, 19]`);
  - a 21 × 21 soup covers `[-10, 10] × [-10, 10]`, symmetric about `(0, 0)`.

  Randomness comes from vsketch's own seed (the seed control in the GUI), so the
  soup changes when that seed changes. Cells outside the soup rectangle start
  dead; the soup is just the *initial* state, and its descendants spread freely.

Defaults mirror `config/default.json` (17 × 17 soup at 0.3, 60³ box, time `z`
`increasing`, hatch on all faces, no outline).

## Bounding box (what gets rendered)

The window is half-open: it includes its min corner and excludes the far edge.

| parameter | meaning |
|---|---|
| `box_width` | number of cell columns rendered (along `cx`) |
| `box_height` | number of cell rows rendered (along `cy`) |
| `box_time` | number of generations (slices) rendered |
| `offset_x` | `cx` of the window's first column (min corner), may be negative |
| `offset_y` | `cy` of the window's first row (min corner), may be negative |
| `time_offset` | first rendered generation; may be **negative** — generations before 0 are taken to be entirely dead, so those slices are empty (the initial state then appears `−time_offset` slices into the volume). Generations between 0 and it are simulated but not drawn |

So the window covers `cx ∈ [offset_x, offset_x + box_width)`,
`cy ∈ [offset_y, offset_y + box_height)` and generations
`[time_offset, time_offset + box_time)`. With the defaults (`offset = -15`,
`box = 30`) a window is centred on the origin and covers `[-15, 14]`.
To frame a soup exactly, set `offset_x = -(soup_width // 2)` (and likewise for y)
and `box_width = soup_width`.

Moving the window never changes the simulation, only what is cropped out of it.
Simulating up to generation `time_offset + box_time - 1` is the main cost, so very
large offsets or populations are slow (generations are cached across redraws).

## Orientation

- `time_axis` — the voxel axis (`z`, `x` or `y`) that time runs along.
- `time_direction` — `decreasing`: generation `time_offset` sits at the *high*
  end of the axis and later generations step toward lower coordinates;
  `increasing`: the first generation is at coordinate 0 and time runs upward.
  The defaults (`z`, `decreasing`) start at the top of the picture and stack
  downward.
- The two remaining axes carry the cell grid, cyclically: time `z` → `(cx, cy)` =
  `(x, y)`; time `x` → `(y, z)`; time `y` → `(z, x)`. `box_width` always limits
  `cx` and `box_height` always limits `cy`, whichever axes they land on.
  `swap_cell_axes` exchanges the two axes (transposing the cell grid).
- **View:** true 30° isometric, seen from the `+x +y +z` corner. On the page `+z`
  is up, `+x` goes down-right, `+y` goes down-left. Visible faces are the top
  (`+z`), right (`+x`) and left (`+y`); faces hidden behind nearer voxels are
  removed, not overdrawn. Which side of the volume you see therefore depends on
  `time_axis` / `time_direction`: with time along `z` you look at the newest or
  oldest slice from above, with time along `x` or `y` you see a side wall of the
  stack.

## Page

- `page_size` — any size vsketch/vpype accepts: a named size (`a4` default, `a3`,
  `a5`, `letter`, …) or explicit dimensions such as `21x29.7cm` / `210x297mm`.
- `landscape` — swaps the page's width and height (portrait by default). The
  panel grid, margins and centring all use the resulting page size.
- `voxel_size` — cm per voxel edge. The drawing is not auto-scaled: a large box
  with a large `voxel_size` will run off the page.
- `pen_width` — mm (the only parameter using vsketch's pixel-converting `unit="mm"`).

## Panel layout

As in [Lsys](../L-Systems/Lsys): a `panels_x` × `panels_y` grid of equal panels,
filled row by row from the top left; each panel renders its own volume and the
drawing is centred in it. Layers are shared across panels, so the plot is
organised per pen, not per panel.

- `margin_x`, `margin_y` — exterior page margin (cm); `gap_x`, `gap_y` — space
  between panels (cm). Margins/gaps that leave no room raise an error.
- `panel_center` — what is centred in the panel: `box` (default) the full render
  window's isometric silhouette (the projection of the box's eight corners), so
  placement doesn't depend on which cells are alive — panels with different
  `time_offset`s line up, and empty slices keep their space; or `drawing` the
  bounding box of the lines actually drawn (the original behaviour, which
  re-centres whenever the live cells change). With `panel_fit` this is also the
  box that is scaled to the panel. The saved presets use `drawing`, so they plot
  exactly as before.
- `panel_fit` — scale each drawing uniformly to fill its panel (otherwise it is
  drawn at `voxel_size`, and may overflow a small panel). Fitting scales the
  hatching with the drawing.
- `panel_crop` — crop each drawing to its panel rectangle. The drawing is placed
  exactly as without cropping (centred, scaled by `panel_fit` if on) and then
  whatever lies outside the panel is cut off, so overflowing drawings never
  touch neighbouring panels or the margins. Strokes are clipped and solid fills
  intersected; no frame is drawn along the cut (add one yourself with the
  outline if needed). It has no visible effect with `panel_fit`, since a fitted
  drawing already lies inside its panel.
- `panel_time_step` — panel *k* starts at generation
  `time_offset + k × panel_time_step` (which can go negative; those slices are
  empty), so successive panels show
  consecutive stretches of the same evolution (set it to `box_time` for a
  seamless continuation).
- `panel_seed_step` — panel *k* uses seed `seed + k × panel_seed_step`, where
  `seed` is vsketch's GUI seed. It only affects the `random` soup. With 0 (the
  default) every panel uses the same soup, so combining it with
  `panel_time_step` gives panels of one universe at different times.
  Panel 0 always uses the plain GUI seed.

With a single panel and no margins the drawing is simply centred on the page.
Note `panel_crop` (above) cuts to the panel rectangle after this placement.

## Colour mode

`color_mode` chooses what the colour (= plotter layer) depends on:

- `facing` (default): colour by face — `top_color`, `right_color`, `left_color` on
  layers 1/2/3.
- `age`: colour each voxel by its **age**, the number of consecutive generations
  the cell has been alive, counting the current one: a newborn is age 1, a cell
  that survived one step is age 2, and so on. A cell that dies and is later
  reborn starts again at 1. Ages count from generation 0 (initial cells are age
  1 there), also when the window starts later (`time_offset` > 0), so ages are
  true ages, not "age within the window".

**Palette.** `age_color_1` … `age_color_16` are the colours for age 1, 2, …; the
palette ends at the first `none` (at least one colour is always used). Layer *k*
carries palette colour *k*. For a cell older than the palette, `age_overflow`
decides:

- `clamp` — use the last palette colour (all ages ≥ n share it);
- `mod` — wrap around: age *a* uses colour `((a − 1) mod n) + 1`.

With two colours and `clamp` this is the old born / survived colouring (age 1 =
born, age ≥ 2 = survived). Under `highlife` ages work the same; B3 and B6 births
are both age 1.

In `age` mode the per-facing `*_pattern`, `*_spacing` and `*_angle` still apply,
so the three facings remain distinguishable by hatching. Coplanar faces only
merge with neighbours of the same palette colour (so with `clamp`, ages beyond
the palette merge; with different colours they stay separate regions with their
own outline, if `draw_outline` is on). By default the outline is on layer *n* + 1
(`outline_color`); with `outline_by_age` (age mode only, needs `draw_outline`)
each region's outline is instead drawn on its own colour's layer, so it plots in
that colour's pen and the extra layer is unused. `*_color` is ignored in `age`
mode and `age_color_*`/`age_overflow` in `facing` mode.

## Fill, per facing

For each of `top`, `right`, `left` there is a `*_pattern`, `*_spacing`, `*_angle`
and `*_color`. Adjacent coplanar faces of the same facing are merged, so seams
between neighbouring cells are not drawn and hatching runs continuously across
them.

- `*_pattern` — `none` (face left unfilled, outline only), `solid` (vsketch native
  fill), `hatch` (parallel lines), `glyph_grid` (a grid of small glyphs).
- `*_spacing` — line spacing for `hatch`, or grid spacing for `glyph_grid`, in cm
  (not voxel units). Ignored by `solid`/`none`.
- `*_angle` — degrees, measured on the page from horizontal; screen y points down,
  so positive angles tilt clockwise. For `hatch` it is the line direction; for
  `glyph_grid` it rotates the grid. Defaults (top 0°, right 60°, left −60°) echo
  the isometric edge directions.
- `*_color` — (`facing` mode) display colour only (a pen from [../pens](../pens), or `none` →
  black); it does not change the geometry.
- `size_ratio`, `grid_type`, `glyph_type` — shared by all faces and used only when
  a face is `glyph_grid`: glyph size as a fraction of `*_spacing`, grid layout
  (`square`, `hex`, `halton`), and glyph shape (`dash`, `plus`, `circle`, …).
- `draw_outline` / `outline_color` — draw the boundary of every visible face
  region (`none` colour → black).

**Layers:** in `facing` mode top = 1, right = 2, left = 3, outline = 4; in `age` mode
palette colour *k* = layer *k* (1…n) and outline = n + 1 — so each colour can be
plotted with its own pen.

## Files

- `sketch_gameoflife.py` — the vsketch sketch (`vsk run`).
- `golife.py` — simulation + window→voxel mapping (no vsketch dependency).
- `tests/test_life.py` — headless checks (run with vsketch's Python, as the crop test needs shapely).
- `tests/test_presets.py` — every `config/*.json` preset must list **all**
  parameters (vsketch leaves missing keys at the GUI's current value, so an
  incomplete preset only loads correctly after a fresh start) and must draw.
  Run with vsketch's Python; re-run it after adding a parameter and fill the gap
  in the presets (or save them again from the GUI).

All lengths other than `pen_width` are plain numbers (cells, generations, cm), not
`unit="mm"`.
