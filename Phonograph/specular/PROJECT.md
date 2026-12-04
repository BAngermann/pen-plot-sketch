# 03 — Specular-Reflection Rendering (White-on-Black)

## Goal

Render the **specular highlights** a real record throws under a light source:
given a light position and a viewer position, compute where the modulated 45°
groove walls glint, and draw only those bright regions — **white ink on black
paper**, in a **zoomed-out, many-grooves** view. The result emulates the
characteristic arcs and bands of light that sweep across a record as you tilt it.

This is the "optical realism" exploration and the most rendering-heavy of the
three. It is the inverse of the seed piece's regime: many grooves at low
per-groove detail, rather than few grooves at high detail.

## Prerequisites

Read the top-level `README.md` for the shared physical model and constants. This
subproject needs the **full 3D groove geometry with surface normals**, not just
the floor point — the highlights live on the wall facets. Assume 16-bit stereo
WAV.

## What to build

### 1. Full groove surface with normals

- Build the spiral groove as a 3D surface: for each angle θ and each groove,
  the two 45° wall facets plus the flat land between grooves.
- The walls' orientation is modulated by the audio (the sum channel changes
  depth/tilt, the diff channel opens/closes the V — see README), so the **local
  surface normal varies along and across the groove**. This variation is the
  entire point: it is what makes the highlight move.
- Represent the surface densely enough in θ to resolve highlight motion (this is
  where the effective sample rate matters), but remember only a decimated set of
  *strokes* will be drawn.

### 2. Lighting model

- Fixed **light source** position `L_pos` and **viewer/camera** position
  `V_pos`. Directional light is a fine first approximation (sun-like); point
  light is a later refinement.
- Compute a **specular term** per surface sample. Blinn–Phong is sufficient:
  `spec = max(0, n · h)^s` where `h` is the half-vector between light and view
  directions and `s` is the shininess exponent. Vinyl is fairly glossy → high
  `s`, giving tight highlight bands. Expose `s`, `L_pos`, `V_pos` as parameters.
- No diffuse term needed (black paper = black record body); you are drawing only
  the specular glints.

### 3. Highlight extraction → drawable strokes

The rendering problem is converting a continuous specular field into **pen
strokes**, not a raster. Options, in rough order of preference:

- **Thresholded iso-contours**: threshold the specular field, extract the
  boundary contours of the bright regions, draw those as outlines (optionally
  hatch-filled for brighter cores). Clean vector output; the arcs of light
  become closed curves.
- **Bright-ridge polylines**: for each groove, find the θ-intervals where
  `spec > threshold` and draw a stroke segment along the groove there — i.e. the
  highlight appears as bright dashes along each groove. Simplest; reads as the
  familiar "dotted arc of light across the record".
- **Stipple / variable-density**: map specular intensity to stipple density or
  stroke count for a tonal look. Most ink, best gradient rendering, slowest.

Support at least the first two. Multiple brightness thresholds → nested
contours give a sense of highlight falloff.

### 4. Zoomed-out composition

- Render many grooves (tens to hundreds) so the highlights form the large-scale
  arcs/bands characteristic of a whole record face, not individual groove detail.
- At this zoom, individual groove modulation is sub-visible; what reads is the
  *envelope* of where walls happen to catch the light — which still depends on
  the audio, so louder passages (larger modulation) scatter light over a wider
  angular band. That audio-dependence of highlight spread is the payoff; make
  sure it survives the zoom.
- White ink on black paper: output is white strokes; preview should render on a
  black background to judge honestly.

### 5. Recoverability

Recoverability is **not** a goal here — the specular field is a lossy nonlinear
function of the geometry and is not intended to be inverted to audio. State this
explicitly in the piece's description. The audio's role is to *shape* the
highlight distribution, not to be recovered from it. (This is the one subproject
that deliberately drops the recoverability discipline; note why.)

## Toolchain

- **Blender (`bpy`)** is the strong fit: it already has the geometry, camera,
  light, and normal machinery, and can do the specular evaluation natively. Two
  paths:
  - Build the groove mesh in `bpy`, set up light/camera, and either (a) render
    and vectorize the highlight mask, or (b) use Freestyle / a shader-driven mask
    to extract highlight contours as SVG-able lines.
  - Or evaluate Blinn–Phong yourself over sampled geometry and export strokes —
    more control, less engine dependency.
- **Python (numpy)** standalone is also viable and keeps the pipeline uniform
  with 01/02: compute normals and the specular term as arrays, extract contours
  with `skimage.measure.find_contours` or `matplotlib`'s contour engine, export
  via `vpype`. Recommendation: start numpy-standalone for control and
  portability; reach for Blender only if the 3D setup/normals become unwieldy.
- Rust/whiskers is a poorer fit here (contour extraction and lighting are more
  ergonomic in the Python/numpy/skimage stack).

## Deliverables

```
specular/
├── PROJECT.md
├── surface.py          # 3D groove surface + per-sample normals
├── lighting.py         # Blinn–Phong specular field given L_pos, V_pos, s
├── extract.py          # field → strokes: iso-contours / bright-ridges / stipple
├── compose.py          # zoomed-out many-groove layout, black-bg preview
└── export.py           # white-stroke SVG for the plotter
```

## Suggested build order

1. `surface.py` — get correct normals on a static (unmodulated) groove; sanity-
   check by shading a single groove and confirming the highlight sits where
   geometry says it should.
2. `lighting.py` — specular field on the static groove; sweep `L_pos` and watch
   the highlight move.
3. `extract.py` — iso-contour path first; get clean vector highlights.
4. Add audio modulation to `surface.py`; confirm highlight spread tracks
   loudness.
5. `compose.py` zoom-out + black-background preview; tune thresholds and `s`.
6. `export.py` white-on-black SVG.

## Risks / notes

- Getting normals right on the modulated surface is the main correctness risk;
  validate on the static case first.
- Contour extraction can produce noisy, over-fragmented paths — expect a
  simplification/merge pass (`vpype` linemerge/linesimplify).
- White gel/paint pens on black paper vary in opacity and line quality; pin the
  pen before tuning stroke widths.
- This is the most compute- and iteration-heavy subproject; treat it as the last
  of the three unless the optical look is the primary motivation.
