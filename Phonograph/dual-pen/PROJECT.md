# 02 — Dual-Pen Sum/Difference Overlay

## Goal

Plot the two derived channels — **sum** (L+R) and **difference** (L−R) — as two
separate traces with two different pens (colours), overlaid in the same
coordinate space. Deliberately **not** physically faithful: a real groove
encodes both channels in one path, not two. The appeal is the visual
interference between the two traces — moiré, beating, and colour mixing where
the strokes cross or overlap.

This is the "conceptual liberty" exploration. It reuses the sum/difference
decomposition already needed elsewhere, so it is cheap to prototype once that
exists.

## Prerequisites

Read the top-level `README.md` for the shared physical model and the
audio→geometry pipeline. Assume 16-bit stereo WAV. The core input here is just
the two signals `sum = (L+R)/2` and `diff = (L−R)/2` sampled over the groove
angle; no wall geometry is strictly required, though you may render each channel
*as* a groove-style ridgeline for continuity with the seed piece.

## What to build

### 1. Channel extraction

- From the shared pipeline: `sum(θ)` and `diff(θ)` over one or a few
  revolutions.
- Normalize the two channels independently *or* on a common scale — make it a
  parameter. Common scale is more physically meaningful (diff is usually much
  smaller than sum for mono-compatible material, so it will appear as a fainter,
  smaller trace — which is itself informative). Independent scaling makes the
  interference more visually active. Support both.

### 2. Trace geometry

Two rendering styles, both worth having as a switch:

- **Ridgeline style** (continuity with the seed piece): each channel is drawn as
  a stack of horizontal traces, JD-style, one trace per decimated slice, with
  hidden-line clipping *within* each channel's own stack. The two channels'
  stacks are then overlaid.
- **Spiral style**: each channel modulates an Archimedean spiral centreline
  (see 01's spiral math). Two overlaid spirals, slightly different because their
  drives differ, produce the moiré.

### 3. Overlay / registration

- Both pens draw in the **same coordinate frame** so the interference is
  spatial, not just stacked. This means the plotter does two passes (pen change
  between passes) over the same paper — standard multi-pen plotting.
- Consider a small deliberate registration offset (translation/rotation between
  the two passes) as a creative parameter: exact registration gives clean
  overlap, a tiny offset amplifies moiré. Expose as `overlay_offset`.
- Emit per-pen layers (vpype layers / separate SVG groups) so the plotter
  workflow can pause for pen changes.

### 4. Colour / blend intent

- The interesting effect is at **crossings and overlaps**. Choose pens whose
  overlap reads as a distinct third colour (e.g. transparent/translucent inks,
  or complementary colours). Document the intended pen pairing.
- No software blending is needed — the paper does it — but you may want a
  *preview* renderer that approximates ink-over-ink (multiply blend) so you can
  judge before plotting.

### 5. Recoverability

Softer requirement here, since the piece is explicitly non-physical. But keep it
meaningful: since you are plotting sum and diff *directly and separately*,
recovering L and R is trivial algebra (`L = sum + diff`, `R = sum − diff`) —
verify this holds on the plotted (decimated) data and note the band-limiting
from decimation. This keeps a thread of the project's recoverability discipline
even in the most liberal piece.

## Toolchain

- **Python + vsketch/vpype** is the natural fit: native multi-layer output, easy
  SVG-per-pen, and the moiré is best judged in a quick raster preview
  (`matplotlib` or vsketch's display). This subproject is a good vsketch
  practice vehicle.
- Rust/whiskers possible but the multi-layer plotting ergonomics are easier in
  the Python plotting stack; recommend Python here.
- R prototype (shared): acoustic check only, and here it is nearly trivial.

## Deliverables

```
dual-pen/
├── PROJECT.md
├── channels.py         # extract sum/diff, scaling options
├── traces.py           # ridgeline OR spiral trace geometry per channel
├── overlay.py          # registration offset, per-pen layer assignment
├── preview.py          # multiply-blend raster preview of the overlay
└── export.py           # per-pen SVG layers for the plotter (vpype)
```

## Suggested build order

1. `channels.py` → confirm sum/diff extraction and trivial L/R recovery.
2. `traces.py` in ridgeline style first (reuses seed-piece hidden-line logic).
3. `overlay.py` + `preview.py` — tune `overlay_offset` and scaling against the
   raster preview until the interference looks right.
4. `export.py` → two-layer SVG, plot with a pen change.
5. Try spiral style once ridgeline works.

## Risks / notes

- Diff channel may be very small for mono-compatible material; if it nearly
  vanishes, either boost its independent scale or pick a more stereo-active
  excerpt.
- Multi-pen registration on the iDraw depends on repeatable homing; check that
  the two passes align to within the moiré tolerance you want.
- This is the lowest-risk, fastest subproject — good candidate to build first as
  a warm-up that also validates the shared channel-extraction code.
