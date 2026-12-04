# 00 — Single-Groove Cross-Section Ridgeline (Seed Piece)

## Goal

The seed piece: a deliberate misinterpretation of the *Unknown Pleasures*
cover. Where the album stacks CP 1919's pulsar pulses as waveform traces, this
stacks **groove cross-sections** of the opening track "Disorder" — the visual
subject is the **groove itself**, not an abstracted signal. It is the *inverse*
of the cover's move: the cover renders a signal *as if* it were terrain; this
renders the physical *groove* (the thing that actually stores the signal) as a
ridgeline. The waveform is present, but it lives in the lateral wiggle of the
V-notch down the page rather than in the outline of each trace.

Constraint that defines the piece: **geometric recoverability**. A simulated
stylus following the plotted valley floor down the stack must reproduce a
recognizable (band-limited) "Disorder". This is what earns the "inverse of the
pulsar" claim — the plot is not a picture of a signal, it is a groove that still
plays.

## Scope for iteration 1

**One groove**, high slice density. The plot is the ride between two adjacent
ridges: one V valley plus the flanking flat land. This removes the multi-groove
radial-walk entirely — there is exactly one valley to track, so recoverability
is trivial to verify. High detail (many slices), only ~1.8 s of audio (one
revolution).

## Prerequisites

Read the top-level `README.md` for the shared physical model, constants, the
sum→depth / diff→lateral axis assignment, the rest-depth vs signal-mean
distinction, and cutting limits. Assume 16-bit stereo WAV. The two-wall stereo
model and its recoverability inverse (below) are the core of this subproject —
the other subprojects build on the geometry established here.

## The two-wall model (core of this piece)

For each angular slice θ over one revolution:

- Drives: `L(θ)`, `R(θ)` — audio resampled to `M` slices (M = effective sample
  rate; `M ≈ 8000` → ~4.4 kHz, ~2.2 kHz usable; fine for bass-heavy "Disorder").
- Limit the difference `(R−L)` so walls can't cross or overflow the land
  (`diff_max = 0.9·(pitch − 2·w_half)/(A/√2)`); this is the cutting-lathe
  limiter, a faithful detail.
- Wall top edges, each modulated along its own 45° normal:
  - `xL = −w_half + (A/√2)·L`
  - `xR =  w_half − (A/√2)·R_lim`
- Wall lines: left `z = −slope·(x − xL)` for `x ≥ xL`; right
  `z = −slope·(xR − x)` for `x ≤ xR`. Intersection = **floor** (the recoverable
  point):
  - `x_floor = (xL + xR)/2`  (carries L−R)
  - `z_floor = −slope·(x_floor − xL)`  (carries L+R)
- Per-slice polyline (5 vertices):
  `(−pitch/2, 0) → (xL, 0) → (x_floor, z_floor) → (xR, 0) → (pitch/2, 0)`.

Recoverability inverse (linear, ignoring clamp/interp):
`(L+R) = 2·(w_half + z_floor/slope)/(A/√2)`,
`(L−R) = 2·x_floor/(A/√2)`, then `L = (sum+diff)/2`, `R = (sum−diff)/2`.
Compare recovered R against the **limited** drive, not the original — you cannot
recover what the geometry refused to cut.

## What to build

### 1. Geometry core

- WAV → normalize → resample one revolution to `M` slices → `L(θ), R(θ)`.
- Apply the difference limiter; build `profile[slice]` as the 5-vertex polylines
  above. Keep the full-`M` floor track for the recoverability check.

### 2. Recoverability harness (gates everything)

- Invert the floor track → recovered stereo WAV → **listen**. Do this before any
  rendering. If "Disorder" is recognizable (rough, band-limited, fine), proceed.
- Report: effective sample rate, % of slices clamped by the limiter, per-channel
  RMS recovery error (R vs. limited drive).
- Also assert no slice overflows: `z_floor` never positive (else the sum drive
  exceeded `w_half` and you need a sum limiter too), and `xR − xL < pitch`.

### 3. Ridgeline rendering

- Stack the per-slice polylines down the page: vertical page offset per slice is
  a constant **plot** spacing (not physical); the small `z`-excursion of the
  notch is added on top of that offset, JD-style.
- **Hidden-line removal** is what gives the *Unknown Pleasures* look and is the
  one real plotting problem. Implement the running upper-envelope: for each x
  column, track the max y drawn so far; clip each new (lower) line below it.
  ~20 lines, language-agnostic. `vsketch`/`vpype` will **not** do this for you.
- Decimate for ink: plot ~200–400 lines even though `M` is much larger. The
  recoverability claim holds on the full data; the drawn lines are a subsampled
  view — state this honestly.

### 4. Composition (cover-adjacent)

- Match the *Unknown Pleasures* framing: centred stack, generous black margin,
  portrait. But the subject reads as a **groove** (visible V-notch cross-section
  per line) rather than smooth pulses — that legible V is the whole conceptual
  point, so do not over-smooth it away.
- Expose knobs: number of drawn lines, vertical spacing, `z` exaggeration
  (vertical scale on the notch), horizontal scale, amplitude `A`. The notch must
  stay visibly a notch at plotting scale — tune `z` exaggeration for that.

## Toolchain

- Geometry core: **Python** (vsketch) or **Rust** (whiskers) — this is the
  natural place to pick your practice language, since the seed geometry is small
  and self-contained. Rust/whiskers is a clean fit here (pure geometry, the
  hidden-line envelope is a tidy algorithm, preset save/load via serde as in your
  existing whiskers workflow). Python/vsketch is faster to first plot.
- R prototype: the **throwaway acoustic-verification harness only** (WAV in,
  recovered WAV out). Not shipped. Fastest path to "does it sound right" thanks
  to vectorized resampling. See `prototype/` at repo root.

## Deliverables

```
groove/
├── PROJECT.md
├── geometry.(py|rs)     # WAV → two-wall model → profile[] + floor track
├── recover.(py|rs)      # invert floor → recovered stereo WAV + error report
├── ridgeline.(py|rs)    # stacking + hidden-line upper-envelope
├── compose.(py|rs)      # cover-adjacent layout, exposed knobs → SVG
└── (shared) prototype/verify.R  # acoustic check (repo-root R harness)
```

## Suggested build order

1. R harness (`prototype/verify.R`): confirm the floor track inverts to a
   recognizable WAV. **Do not proceed until this sounds right.**
2. Port the verified geometry to the chosen language (`geometry`, `recover`);
   re-confirm recovery in-language.
3. `ridgeline` — stacking + hidden-line envelope on a few slices; confirm
   occlusion looks correct.
4. `compose` — cover-adjacent framing, tune `z` exaggeration so the V stays
   legible; export SVG; plot.

## Relationship to the other subprojects

This is the foundation. 01/02/03 reuse the geometry and channel decomposition
established here:
- **02 (dual-pen)** reuses the sum/diff extraction directly.
- **01 (brush-zmod)** and **03 (specular)** extend the single-groove geometry to
  the full spiral / 3D surface.
Build this first.

## Risks / notes

- If the notch smooths into a plain wavy line, you have lost the concept — keep
  `z` exaggeration high enough that each line reads as a cross-section.
- Aliasing from naive resampling roughens recovery; acceptable for iteration 1,
  swap to `scipy.signal.resample_poly` / `rubato` later.
- One groove = one revolution = ~1.8 s only. That is the deliberate scope; more
  audio means more grooves and the multi-groove complexity from the README.
