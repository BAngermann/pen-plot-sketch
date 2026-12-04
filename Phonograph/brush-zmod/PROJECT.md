# 01 — Brush-Pen Z-Modulation (Full G-code)

## Goal

Plot record grooves as **arcs** (following the Archimedean spiral, or stylized
concentric segments) using a **brush pen** under full G-code control, where the
Z-axis modulates brush pressure and therefore line width. Lateral pen
displacement encodes the audio; brush width becomes a *second* rendered data
channel. The plotter's Z servo/stepper is driven continuously, not just
pen-up/pen-down.

This is the "physical actuation" exploration: the aesthetic comes from the
nonlinear, medium-dependent response of a real brush to pressure, which no
pure-vector plot can reproduce.

## Prerequisites

Read the top-level `README.md` for the shared physical model, constants, the
sum/difference axis assignment, cutting limits, and the audio→geometry
pipeline. Assume 16-bit stereo WAV input. The two-wall stereo decomposition and
its recoverability inverse are the starting point.

## What to build

### 1. Spiral path generation

- Archimedean spiral: `r(θ) = r0 − (pitch / 2π)·θ`. Parameterize by θ over the
  number of revolutions you want (few grooves, high detail — start with 1–2).
- Map audio time → angle at **constant angular velocity** (true to 33⅓ RPM):
  one revolution = 1.8 s. This makes outer grooves carry more audio per unit
  arc length and lets high-frequency modulation "bunch" toward the centre — a
  physically correct artifact worth keeping.
- Offer a `stylized_concentric` mode (independent circular arcs at fixed radii)
  as an alternative to the true spiral, for cleaner brush arcs.

### 2. Two-channel modulation → (lateral, width)

- **Lateral** displacement of the groove centreline along the local radial
  normal ← the signal you choose to put on position. Two options, make it a
  parameter:
  - `lateral = difference (L−R)` (physically consistent with the groove model), or
  - `lateral = mono sum` (simpler, more legible).
- **Width** (via Z / brush pressure) ← the *other* channel. This is the novel
  part: the brush's ink footprint width encodes amplitude.
- Keep both within cutting/limit constraints from the README.

### 3. Brush pressure→width calibration (the hard, medium-specific part)

The brush response is **nonlinear, hysteretic, and brush/paper-dependent**. Do
not assume linear. Build an empirical calibration step:

- Emit a G-code **calibration swatch**: a set of straight strokes at a ladder of
  Z heights (e.g. 10–20 steps spanning brush-just-touching → heavily loaded).
- Plot it, scan/photograph, measure stroke width per Z (manual or simple image
  thresholding).
- Fit a monotonic response curve `width = f(Z)` (spline or piecewise-linear;
  isotonic regression if you want to enforce monotonicity). Invert to
  `Z = f⁻¹(width_target)`.
- Store the fit as JSON so it can be reloaded per brush/paper combination.

Open questions to resolve empirically and document:
- Hysteresis: does width depend on approach direction (loading vs. unloading)?
  If so, either limit slew rate or model direction-dependence.
- Ink depletion over a long stroke (width drift as the brush dries). May need
  periodic re-inking moves, or accept the drift as a feature.
- Minimum radius the brush can turn without smearing on the spiral's inner arcs.

### 4. G-code emission

- Emit GRBL-1.1h-compatible G-code for the iDraw 2.0 / Drawcore V2.0.
- Continuous coordinated motion in X, Y, **and Z** (Z as pressure, not binary
  pen lift). Confirm the Drawcore/GRBL config maps Z to the brush servo/stepper
  with the range and resolution you need.
- Feed-rate control: brush width also depends on **speed** (faster = thinner,
  less ink deposited). Decide whether to (a) hold feed constant and modulate
  only Z, or (b) co-modulate feed and Z. Starting recommendation: constant feed,
  Z-only, to keep the calibration one-dimensional. Note feed as a known
  confounder for a later iteration.
- Respect machine limits (max Z rate, acceleration) so pressure modulation
  doesn't lag the XY path.

### 5. Recoverability

Even though this is a physical/aesthetic piece, keep the recoverability harness:
the *commanded* lateral + width sequences must invert to the two audio channels.
Verify in software on the commanded G-code (parse it back) before plotting.
Physical recovery from the plotted brush strokes is out of scope, but the
command-level invertibility keeps the piece honest.

## Toolchain

- Geometry + G-code core: **Python** (good G-code ecosystem; `vpype` for any
  vector pre/post-processing) or **Rust** if you want the practice — the spiral
  math and calibration fit are both straightforward in either. Recommendation:
  Python here, because the calibration image-measurement step benefits from
  `numpy`/`scipy`/`opencv`.
- Calibration fit: `scipy.optimize` / `scipy.interpolate`, or
  `sklearn.isotonic.IsotonicRegression`.
- R prototype (shared): reuse only for the acoustic recoverability check.

## Deliverables

```
brush-zmod/
├── PROJECT.md
├── spiral.py            # spiral / concentric path generation
├── modulate.py          # audio → (lateral, width) channels
├── brush_calib.py       # emit swatch, fit width=f(Z), save/load JSON
├── gcode.py             # coordinated XYZ G-code emission (GRBL 1.1h)
├── verify.py            # parse emitted G-code, invert → recovered WAV
└── calib/               # saved per-brush/paper response JSON
```

## Suggested build order

1. `spiral.py` + `modulate.py`, verify lateral/width channels invert (`verify.py`).
2. `gcode.py` emitting a static test (unmodulated spiral) — confirm the plotter
   traces a clean brush spiral at fixed Z.
3. `brush_calib.py` swatch → measure → fit. This gates everything visual.
4. Wire the calibration into `gcode.py`; plot a short modulated arc.
5. Iterate on feed/hysteresis confounders only after the basic effect works.

## Risks / notes

- The calibration is the whole ballgame; budget most effort there.
- Brush pens vary enormously — pin one brush + one paper before calibrating.
- Continuous Z on GRBL may need config changes (Z as a normal linear axis with
  appropriate steps/mm or servo PWM mapping); verify before assuming it works.
