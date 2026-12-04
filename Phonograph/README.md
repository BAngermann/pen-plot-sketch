# Vinyl Groove Plotter

Pen-plotter renderings derived from the physical geometry of a phonograph
record groove, using audio as the modulation source. The seed piece is a
deliberate misinterpretation of the *Unknown Pleasures* cover: instead of the
pulsar signal from CP 1919, the modulation source is the opening track
"Disorder", and instead of stacked waveform traces the plot renders stacked
**groove cross-sections** — a ridgeline of the V-channel as it wiggles down
the page under the audio drive.

The governing constraint throughout is **geometric recoverability**: the
plotted geometry must be invertible back to the driving audio, so that a
simulated stylus tracing the rendered groove reproduces a recognizable (if
band-limited) version of the track. Fidelity is secondary to plausibility, but
recoverability is non-negotiable — it is what distinguishes this from a
decorative waveform plot.

## Physical model (shared across subprojects)

A stereo groove is a single V-shaped channel, walls at 45° (the Westrex 45/45
system). The two channels modulate the two walls independently along their 45°
normals:

- **lateral** floor displacement encodes the **difference** signal (L−R)
- **depth** of the floor encodes the **sum** signal (L+R)

(Note the axis assignment: it is the opposite of the naive "lateral = mono"
intuition once both walls are modulated along their normals. The forward map
and its inverse are derived in the seed prototype.)

Key constants and mappings:

| quantity | symbol | nominal value | notes |
|---|---|---|---|
| turntable speed | — | 33⅓ RPM | one revolution = 1.8 s of audio |
| groove pitch | `pitch` | 100–150 µm | adjacent-groove spacing |
| V half-width | `w_half` | ~30 µm | unmodulated; also the rest depth via 45° walls |
| groove depth | `d` | ~40 µm | rounded floor (stylus rides walls, not floor) |
| modulation amp | `A` | ~25 µm | along 45° wall normal; keep `A < pitch/2 − w_half` |
| linear velocity | `v` | 0.2–0.5 m/s | outer edge fast, inner slow; maps time→arc length |

**Wall shape.** Straight (linear) facets — the cutting stylus is a fixed-angle
wedge, so slopes are linear, *not* parabolic. The only curvature is a few-µm
radius at the very bottom (so the playback stylus rides the walls); negligible
at plot scale, a sharp tent is fine for iteration 1.

**Rest position vs. signal mean.** Two distinct constants, handled separately:

1. *Geometric rest depth* (`w_half`): a groove at silence is already a finite V.
   The sum signal modulates around this. Added on synthesis, subtracted on
   recovery.
2. *Signal DC*: for signed 16-bit WAV, silence is 0 (zero-mean), so nothing to
   subtract. (Only 8-bit unsigned WAV is centered on 128 and needs a per-channel
   correction *before* the L±R decomposition. This project assumes 16-bit.)

**Cutting limits.** The sum (depth) channel is one-sided: too negative and the
cutter lifts out of the surface, too positive and it punches through the floor.
The difference (opening) channel can overflow the pitch and collide with the
neighbor. Both need clamping/limiting — which is itself a faithful mastering
detail. Heavily out-of-phase bass is a real cutting problem for exactly this
reason.

## Audio → geometry pipeline (shared)

1. Load 16-bit stereo WAV → normalize each channel to [−1, 1].
2. Resample one revolution (1.8 s) to `M` angular slices. `M` **is** the
   effective sample rate: `M/1.8` Hz, usable bandwidth `M/3.6` Hz. `M ≈ 8000`
   gives ~4.4 kHz / ~2.2 kHz usable — thin for music, fine to prove the concept,
   and clearly recognizable for a bass-heavy track like "Disorder".
3. Decompose into sum/difference; apply cutting limiters.
4. Build per-slice geometry (subproject-specific).
5. **Recoverability check**: invert geometry → write recovered WAV → listen.
   This gates everything; do it before any rendering.
6. Render (decimated for ink density; the recoverability claim holds on the full
   `M` data, plotted lines are a subsampled view).

A note on resampling: naive linear interpolation (`approx` in R) aliases. For
clean recovery use a real resampler — `scipy.signal.resample_poly` (Python) or
`rubato` / a polyphase FIR (Rust). Not needed for the first iteration.

## Reference prototype

`prototype/` (to be added) contains the R throwaway harness: WAV → two-wall
stereo model → geometry → **acoustic verification** (write recovered stereo WAV
and listen). R is used *only* for this verification loop because its
vectorized resampling makes it the fastest path to "does it sound right". The
production geometry core is built in Python or Rust (see below); R is not part
of the shipped pipeline.

## Subprojects

The **seed piece** plus three independent explorations, all sharing the physical
model above. Each has a self-contained `PROJECT.md` written to serve as an
implementation prompt. Build **00 first** — the others reuse its geometry and
channel decomposition.

- **[groove](groove/PROJECT.md)** — *Seed piece.* The
  *Unknown Pleasures* misinterpretation: a cover-adjacent ridgeline of stacked
  **groove cross-sections** of "Disorder", one groove at high detail. The
  inverse of the cover's move — it renders the groove (which stores the signal)
  rather than the signal itself, and the plotted groove still plays. Establishes
  the two-wall geometry, the recoverability harness, and the hidden-line
  ridgeline that the other subprojects build on.

- **[brush-zmod](brush-zmod/PROJECT.md)** — Full G-code + brush pen.
  Modulate lateral displacement *and* Z-axis pressure (→ line width) to plot
  grooves as arcs. Physically actuated: the brush's pressure→width response
  becomes a second rendered channel.

- **[dual-pen](dual-pen/PROJECT.md)** — Two overlapping pens plotting the
  sum (L+R) and difference (L−R) channels separately, overlaid. Not physically
  faithful; the appeal is the moiré/interference between traces and colour
  mixing at crossings.

- **[specular](specular/PROJECT.md)** — Specular-reflection rendering.
  Given a light source and viewer, compute glints on the 45° groove walls and
  draw only the highlights, white on black paper, in a zoomed-out
  many-grooves view. Emulates how a real record throws light.

00 is the foundation; the three explorations then span three axes: physical
actuation (01), conceptual liberty (02), and optical realism (03).

## Toolchain

Geometry core: **Python** (vsketch, or Blender via `bpy`) or **Rust**
(whiskers) — chosen per subproject; see each `PROJECT.md`. Render targets
(Blender / vsketch / whiskers) are deferred and noted where relevant.
Plotter: iDraw 2.0, GRBL 1.1h on Drawcore V2.0.

## Repository layout

```
Phonograph/
├── README.md               ← this file
├── prototype/              ← R acoustic-verification harness (to add)
├── groove/PROJECT.md       ← seed piece; build first
├── brush-zmod/PROJECT.md
├── dual-pen/PROJECT.md
└── specular/PROJECT.md
```
