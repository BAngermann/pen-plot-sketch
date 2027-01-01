# pen-plot-sketch

A collection of generative pen-plotter sketches and shared support libraries.
Most sketches are built with either [vsketch](https://github.com/abey79/vsketch)
(Python) or [whiskers](https://github.com/abey79/whiskers) (Rust); each gives a
live parameter GUI and SVG output ready for a plotter.

## Sketches

Each folder below has its own README with full parameter docs. The `Preview`
column links to a sample render collected in [`reference/`](reference/).

| Preview | Sketch | Framework | What it draws |
|---------|--------|-----------|---------------|
| <a href="reference/boxes.svg"><img src="reference/boxes.svg" width="300"></a> | [boxes](boxes/) | vsketch | Recursively subdivides a rectangle (randomised guillotine split) and fills each box with solid / hatch / glyph patterns. Doubles as the testbed for the `penfill` library. |
| <a href="reference/crack.svg"><img src="reference/crack.svg" width="300"></a> | [crack](crack/) | vsketch | A solid-fill spin-off of `boxes`: guillotine-split shards coloured per side, with a jagged crack deleted from the top edge to the bottom edge (widening when it runs long). |
| <a href="reference/rays.svg"><img src="reference/rays.svg" width="300"></a> | [complex_dynamics: rays](complex_dynamics/#rays-external-rays-of-a-julia-set) | whiskers (Rust) | External and interior rays of quadratic Julia sets z² + c, traced by a certified engine so each ray ends within 0.05 mm of its landing point without crossings. A density mode, coverage capping and level-set snapping make it suited to light pens and heavy overplotting. Presets for the rabbit, airplane, dendrite and more. |
| | [complex_dynamics: laminations](complex_dynamics/#laminations-σ₂-invariant-laminations) | whiskers (Rust) | σ₂-invariant laminations of the disk in exact rational arithmetic (satellite bulbs, Misiurewicz parameters, formal matings), drawn as chords or hyperbolic arcs and optionally pushed onto the dynamical plane around the Julia set. |
| <a href="reference/epitrochoid.svg"><img src="reference/epitrochoid.svg" width="300"></a> | [epitrochiod](epitrochiod/) | whiskers (Rust) | Spirograph-style epitrochoids/hypotrochoids pushed to extremes: many pen-radius variants overlaid with independent rotation and tiled across a grid, decomposing dense near-solid forms into lighter, emergent shapes. |
| <a href="reference/Game%20of%20Life.svg"><img src="reference/Game%20of%20Life.svg" width="300"></a> | [Game of Life](Game%20of%20Life/) | vsketch | Conway's Life (or HighLife) as an isometric voxel stack, one generation per slice along the time axis; named patterns, custom patterns or random soups, with per-face `penfill` fills and age-based colouring. |
| | [floorplan](floorplan/) | vsketch | Procedurally generated Minoan-ruin mazes, voxelised and eroded into ruins, rendered as isometric pen plots (optionally on a noise terrain). |
| <a href="reference/Lsys.svg"><img src="reference/Lsys.svg" width="300"></a> | [Lsys](L-Systems/Lsys/) | vsketch | Grows L-systems (Lindenmayer systems) from rewrite rules and draws them with a turtle; presets for classic fractals and branching plants. Shares the turtle/rewrite core in `L-Systems/lsys_common`. |
| <a href="reference/ASFT.svg"><img src="reference/ASFT.svg" width="300"></a> | [ASFT](L-Systems/ASFT/) | vsketch | An almost-space-filling tree: an L-system with fixed rules whose branches nearly tile the plane, with randomised RGBK/CMYK pen assignment. Shares `L-Systems/lsys_common` with Lsys. |
| <a href="reference/lovecraftian%20gasket.svg"><img src="reference/lovecraftian%20gasket.svg" width="300"></a> | [lovecraftian gasket](lovecraftian%20gasket/) | vsketch | Fills an Apollonian circle packing and renders each circle as a manga-style eye or a tooth-studded orifice, with a CMA-ES arrangement search. |
| <a href="reference/modulo_multiplication.svg"><img src="reference/modulo_multiplication.svg" width="300"></a> | [modulo_multiplication](modulo_multiplication/) | vsketch | Times-table / modular-multiplication chord patterns on a circle (cardioids, roses), plus a comparison grid and a Voronoi-of-intersections variant. |
| <a href="reference/rolling_circles.svg"><img src="reference/rolling_circles.svg" width="300"></a> | [rolling_circles](rolling_circles/) | whiskers (Rust) | Traces the curve of a pen on the last of a chain of circles rolling without slipping — epitrochoids generalised from two circles to N. |
| <a href="reference/tree-rings.svg"><img src="reference/tree-rings.svg" width="300"></a> | [tree-rings](tree-rings/) | whiskers (Rust) | Grows procedural tree-ring cross-sections via Perlin-modulated growth and relaxation, tiled across a squared dissection of the page. |
| <a href="reference/asemic-writing.svg"><img src="reference/asemic-writing.svg" width="300"></a> | [asemic-writing](asemic-writing/) | whiskers | Build a library of invented glyphs on a hexagonal grid and join them into words. |
| <a href="reference/Takagi.svg"><img src="reference/Takagi.svg" width="300"></a> | [Takagi](Takagi/) | vsketch | Draws the Takagi (blancmange) function and variants, one iteration per layer. |
| <a href="reference/PenLayerTest.svg"><img src="reference/PenLayerTest.svg" width="300"></a> | [PenLayerTest](PenLayerTest/) | vsketch | Draws a grid of overlapping pen swatches to test how different pens (or colours) layer when plotted. |
| | [ColorSwatch](ColorSwatch/) | vsketch | Three calibration-chart sketches (`single`, `overprint`, `cmyk`) for pens and CMYK / extended-gamut overprints (hatch, crosshatch, stipple, squiggle, error-diffused dashes). Scans are read by `colorcal` to measure pen colours and widths and fit overprint models. |
| | [Phonograph](Phonograph/) | — | Planned: plots derived from the physical geometry of a stereo record groove, driven by audio and invertible back to it. Seed piece is a groove cross-section ridgeline; subprojects cover brush-pen Z-modulation, dual-pen sum/difference overlay and specular highlights (design docs only, not yet implemented). |

## Libraries

Shared modules used by the sketches above.

- **[penfill](penfill/)** — Composable polygon fills for vsketch / vpype.
  Patterns (solid, hatch, glyph grids) and density-controlled tone fills
  (`penfill.tone`) return a geometry IR instead of drawing
  directly, so fills are cacheable and composable across layers/colours; also
  handles pen-config loading. Used by `boxes`, `isometric`,
  `modulo_multiplication`, `floorplan`, `Game of Life`, and `lovecraftian gasket`.
- **[isometric](isometric/)** — True 30° isometric rendering of integer voxels
  with exact per-triangle hidden-surface removal and per-face `penfill` fills;
  every function returns the penfill geometry IR. Includes a vsketch testbed
  (`sketch_isobox.py`). Used by `floorplan` and `Game of Life`.
- **[colorcal](colorcal/)** — Scan-based colour calibration: reads flatbed
  scans of `ColorSwatch` charts (fiducials, homography, paper-relative Lab,
  FWHM line widths), updates `pens/` and fits Yule–Nielsen Neugebauer overprint
  models for colour separation. CLI: `python -m colorcal`.
- **[tools](tools/)** — Standalone utilities. Currently
  `drawingbot_to_vpype.py`, which converts DrawingBot pen presets into
  vpype / penfill pen-config TOMLs.

## TODO — folders without a README

Undocumented yet; noted here so they don't get lost.

- **PlotterTest** — vsketch — plotter test sketch.
- **Random_Takagi** — vsketch — randomised Takagi variant.
- **grid** — Rust library — exhaustive squared-square dissection search (used by `tree-rings` for tiling).
- **pens** — data — shared vpype / DrawingBot pen-config TOMLs consumed via `penfill.load_pens`; `pens/calibration/` holds measured data written by `colorcal`.

