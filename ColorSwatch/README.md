# ColorSwatch

Calibration charts for pens. Plot a chart, scan it on a flatbed, and feed the
scan to [`colorcal`](../colorcal/) to:

- **measure single pens**: ink colour, real line width and tone response. These
  update or extend the pen definitions in [`pens/`](../pens/).
- **calibrate overprints** (CMYK, or extended gamut with up to 7 inks): fit a
  Yule–Nielsen Neugebauer model per fill method. Colour separation and
  hatching or halftoning use this model.

[PenLayerTest](../PenLayerTest/) is still the quick visual check of how pens
layer. ColorSwatch is the measurable version.

Run with `vsk run` from this directory.

## How it works

The layout is built by `colorcal.chart.build_chart` from the sketch
parameters. The scan reader rebuilds it from the same config JSON, so **save
the config you plot with** (vsketch "Save config"), because that file is how
the scan gets read.

Each page has:

- **Fiducials.** Four filled disks at the corners, plus a small orientation dot
  to the right of the top-left disk. They are on **layer 1**, together with all
  labels and the header (chart id, page, mode, method). Plot layer 1 in black.
- **Patches.** Pen *i* of the chart is on layer *i + 2*, and each layer is
  named after its pen. Patch kinds:
  - `paper`: blank. One per row, so the white reference also corrects uneven
    scanner lighting.
  - `lines`: three isolated lines. Their scanned width (FWHM) is the ground
    truth for the pen width.
  - `1mm`: a hatch at a fixed 1 mm pitch, used to cross-check width from
    coverage.
  - `solid`: hatch at `solid_coverage` (1.1 means pitch = 0.9 × width) to get
    the ink colour. Keep this close to 1. A large overlap double-inks with dye
    inks.
  - ramp steps (`steps`, in percent): the tone response of `method`.
  - overprint mode also adds:
    - every solid overprint (Neugebauer primary): all combinations when there
      are ≤ 5 pens, otherwise those of at most `max_primary_inks`;
    - a `pair_levels` × `pair_levels` grid for every pair of pens;
    - `n_validation` random mixes, which are held out of the fit and used to
      report prediction error.

**Single** mode puts one row per pen, about 20 pens per A4 page. The 40 Emott
pens fit on two pages (`page_index` 0 and 1), or on one A3 page. Use
`order = hue` to group similar colours. **Overprint** mode fills rows with
patches. Plot the pens in layer order, because ink stacking depends on order.

### Fill methods (`method`)

All methods are in [`penfill/tone.py`](../penfill/tone.py). Each renders a
*nominal coverage* `c` for the estimated `pen_width`.

| method | ink layout |
|---|---|
| `hatch` | parallel lines at pitch `w / c` |
| `crosshatch` | two perpendicular hatches |
| `stipple` | dots (diameter `dot_scale × w`) on a hex lattice |
| `squiggle` | carrier lines at `squiggle_pitch`, with sine amplitude growing with `c` |
| `ed_dash` | lines at `ed_pitch`, cut into `ed_cell` cells. Error diffusion picks the inked cells, and runs of inked cells become dashes. |

`ed_dash` options:

- `ed_kernel`:
  - `1d`: strict scanlines. No error passes between lines, and each line starts
    at a staggered error phase so short lines still reach their mean.
  - `fs`: Floyd–Steinberg.
  - `jjn`: Jarvis–Judice–Ninke.
- `serpentine`: alternate the direction of each line.
- `min_dash`: drop dashes shorter than this, carrying their ink forward.
- `dash_start_gain`: shortens each dash to compensate for the ink blob a
  refillable pen leaves where it touches down.

## Parameters

- `mode`: `single` (pen rows) or `overprint` (CMYK or extended gamut).
- `pen_config`: take every pen of a `pens/*.toml` config (for example Emott).
- `pens`: additional pens, one per line (or separated by `;`), in plot order.
  - Names found in `pens/` use their colour.
  - **Unknown names are new pens**, for example a fresh Diamine ink. Their
    preview colour is grey unless you write `Name=#rrggbb`.
  - There is no limit on the number of pens.
- `order`: `file` or `hue`.
- `method`: see above.
- `pen_width` (mm): only an **estimate**. Geometry is generated for it, but
  the measured width is what the model uses. Set it to `0` to use each pen's
  scanned width from `pens/calibration/` (for a second, tighter chart).
- `angles`: comma-separated hatch angles, cycled over the pens in overprint
  mode (single mode uses the first). Give every ink its own angle: the
  Demichel overlap model assumes independent screens.
- `solid_coverage`, `steps`, `pair_levels`, `n_validation`,
  `validation_seed`, `max_primary_inks`: see "How it works".
- `patch_size` (mm), `page` (`a4`/`a3`), `page_index`, `label_size`.
- Method details: `ed_pitch`, `ed_cell` (0 means the pen width),
  `min_dash`, `ed_kernel`, `serpentine`, `dash_start_gain`, `dot_scale`,
  `squiggle_pitch` (0 means 3 × width).

## Workflow

```sh
PY=~/.local/pipx/venvs/vsketch/bin/python      # from the repo root
```

1. **Plot.** Save the config, export the SVG and plot it: layer 1 in black,
   then the pens in layer order. Let ink dry.
2. **Scan** on a flatbed: the whole page, colour management/auto-correction
   **off** (or "sRGB"), no descreening or sharpening. 600 dpi is enough for
   colour; use **1200 dpi** if you want reliable widths (0.3 mm ≈ 14 px).
   8-bit TIFF/PNG is fine (each patch averages ~10⁵ pixels); 16-bit TIFF is
   read if `tifffile` is installed in the vsketch venv.
3. **Measure.** This writes nothing to `pens/`:
   ```sh
   $PY -m colorcal measure --config "ColorSwatch/config/Emott p1.json" --scan scan.tif
   ```
   It writes `scan.tif.measure/measurements.json` and `overlay.png`, and
   prints the widths and solid colours. **Check `overlay.png`**:
   - red circles: the detected fiducials;
   - cyan boxes: the sample windows, each with a small swatch of the measured
     colour;
   - magenta: the width profiles.

   If detection fails, pass `--dpi` or `--fiducials TLx,TLy,TRx,TRy,BRx,BRy,BLx,BLy[,ox,oy]`.
4. **Commit pens:**
   ```sh
   $PY -m colorcal update-pens --measurements scan.tif.measure/measurements.json \
       --toml pens/Emott.toml --dry-run      # review the ΔE / width table, then without --dry-run
   ```
   - The measured colour and width go into the TOML. Lab, width spread,
     nominal values and the tone LUT per method go into
     `pens/calibration/Emott.json`.
   - New pens are appended.
   - For inks with no TOML yet, use `--toml pens/Diamine.toml --new-config`.
   - `--only "Name A,Name B"` restricts the update to those pens.
5. **Overprint model:**
   ```sh
   $PY -m colorcal fit-set --measurements …/measurements.json --name diamine-cmyk
   $PY -m colorcal report  --measurements …/measurements.json        # measured | model, ΔE
   $PY -m colorcal separate --set diamine-cmyk --image photo.jpg --out sep/ --max-inks 3
   ```
   `fit-set` writes `pens/calibration/sets/diamine-cmyk-<method>.json`. Fit one
   set per fill method, because tone response differs between methods.

Dry run without a plotter:
`$PY -m colorcal synth --config … --out fake.png --width 0.5` renders a
synthetic scan of a chart.

## Interpreting results

- **width**: the FWHM of the scanned line profile. It includes a little optical
  spread, which is what matters visually. `width_hatch_mm` (from the 1 mm hatch)
  should agree with it within a few hundredths of a millimetre. A larger
  difference points to pooling or skipping.
- **n** (Yule–Nielsen): 1 means no optical dot gain. Typical paper gives
  1.2–2.
- **tone LUT** `c → a`: the effective coverage per nominal coverage, at the
  real width. A pen 20% wider than estimated shows `a ≈ 1.2 c` at low tones.
- **validation ΔE**: honest prediction error on held-out mixes. The tail is
  dominated by near-touching lines (gaps narrower than a couple of scan
  pixels, or than ink spread), which no area model predicts well. Keep the
  tones you plot below that regime, or calibrate with `pen_width = 0` after a
  first pass.

## Config

[`config/`](config/):

- `Emott p1` and `Emott p2`: all 40 Emott pens, ordered by hue, on two A4
  pages.
- `Diamine single`: all 16 Diamine Forever inks from
  [`pens/Diamine.toml`](../pens/Diamine.toml), ordered by hue, on one A4 page.
  Their colours are nominal, estimated from the maker's swatch photos, until
  you measure them.
- `Diamine CMYK hatch` and `Diamine CMYK ed_dash 1d`: overprint charts for
  Aqua Surf (C), Hot Magenta (M), Solar Yellow (Y) and Raven (K).
- `uni-ball eye single`: the PenLayerTest uni-ball eye set.

## Output

[`output/`](output/) is git-ignored (`*.svg`, `*.hpgl`).
