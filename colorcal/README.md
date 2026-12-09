# colorcal

Scan-based colour calibration for pen plotting. It reads flatbed scans of
[ColorSwatch](../ColorSwatch/) charts, measures pens (colour, true line width,
tone response), updates [`pens/`](../pens/), and fits overprint models for
colour separation and halftoning. Pure numpy, scipy, Pillow and shapely, all
already in the vsketch venv.

For the workflow and CLI, see [ColorSwatch/README.md](../ColorSwatch/README.md#workflow).
Run `python -m colorcal -h` with vsketch's Python.

## Model

Reflectances are paper-relative linear RGB: the scan is decoded from sRGB and
divided by a paper-white plane fitted over the chart's paper patches. Lab is
D50.

- **Geometry first.** The scanned line width is the ground truth. The geometric
  coverage of every sample window is computed exactly from the chart's own
  strokes, buffered at that width. Sparse patches with one or two lines in the
  window, ED dashes and stipple dots are therefore all handled exactly. None of
  this depends on the width you guessed.
- **Single pen.** Yule–Nielsen: `R(a) = ((1−a) + a·P^(1/n))^n`.
  - `P` (the ink) and `n` are fitted with a robust loss, and the solid patch is
    weighted heavily.
  - Residual deviations per ramp step (ink spread, dash blobs, skipping) are
    stored as a tone LUT `c → a_eff`, corrected for the sampling window.
- **Overprint.** Yule–Nielsen-modified Neugebauer with Demichel weights:
  - the primaries are the measured solid overprints, in plot order;
  - primaries that are not on the chart are estimated multiplicatively;
  - n is global and fitted on the ramps and pairs;
  - validation mixes are held out to report ΔE2000. On cmyk charts the
    grey-balance, neutral and rich-black patches are held out too and
    reported separately;
  - for cmyk sets, `grey_balance` stores the CMY neutral axis predicted by
    the model.
- **Separation.** Bounded least squares on Lab, with a small ink penalty,
  optional `ink_limit` and `max_inks` (best subset). `build_lut` and
  `apply_lut` precompute a separation on an sRGB grid for whole images.

## Files

| module | role |
|---|---|
| `chart.py` | chart layout from sketch params (shared by the sketch and the reader) |
| `scan.py` | load the scan, detect fiducials, homography, patch sampling, FWHM widths, overlay PNG |
| `model.py` | window coverage, single-pen fit, overprint (YNN) fit, `predict` |
| `separate.py` | inverse model, separation LUT |
| `pens_io.py` | pen TOML read/write (vpype format), sidecars `pens/calibration/` |
| `colorspace.py` | sRGB, linear, XYZ and Lab conversions, CIEDE2000 |
| `synth.py` | synthetic scans (optional paper light scatter) for tests and dry runs |

The density-controlled fills themselves are in
[`penfill/tone.py`](../penfill/tone.py). They accept a float or a field
`c(x, y)`, so image sketches can feed separated coverages straight in.

Data written to `pens/`:

- `pens/<config>.toml`: the measured `color` and `pen_width`. vpype still reads
  it.
- `pens/calibration/<config>.json`: per pen, Lab, width and spread, nominal
  values, and the tone LUT for each method.
- `pens/calibration/sets/<name>-<method>.json`: overprint models.

## Tests

```sh
~/.local/pipx/venvs/vsketch/bin/python colorcal/tests/test_colorcal.py   # ~45 s
```

The tests cover:

- Lab round trips and CIEDE2000 against the Sharma reference pairs;
- tone coverage for every method;
- ED mass preservation, and that `1d` mode keeps error on its own line;
- FWHM width at 1200 dpi (±0.02 mm);
- synthetic end-to-end single and overprint fits;
- the separation round trip;
- the pen TOML and sidecar round trip, which must still load in vpype.
