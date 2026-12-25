# Complex dynamics

Sketches for pen plotting that draw the combinatorics of quadratic polynomials
f(z) = z² + c: external and interior rays of Julia sets, and laminations of
the circle under angle doubling. The sketches are written in Rust with
[whiskers](https://github.com/abey79/vsvg) (`#[sketch_app]`). A command-line
program, `pcf_finder`, finds post-critically finite parameters and writes them as
presets for `rays`.

```
complex_dynamics/
├── Cargo.toml
├── src/
│   ├── lib.rs              shared math: legacy ray tracing, laminations, presets
│   ├── exray.rs            certified external-ray engine (pull-back on the doubling closure)
│   ├── dd.rs               f64 / double-double (xprec) scalar + complex type for the engine
│   ├── leaf_image.rs       certified images of lamination leaves under Φ⁻¹ (laminations' Julia map)
│   ├── lift.rs             external rays by lifting, at angles of up to 1024 bits (density mode)
│   ├── interior.rs         interior Riemann maps of the bounded Fatou components, interior rays, welding
│   ├── pcf.rs              centres and Misiurewicz points with their external angles
│   └── bin/
│       ├── rays.rs         external and interior rays of a Julia set
│       ├── ray_check.rs    verification harness for the ray engine
│       ├── pcf_finder.rs   writes `rays` presets for post-critically finite parameters
│       └── laminations.rs  σ₂-invariant laminations, matings, and their image on the Julia set
└── parameters/
    ├── rays/*.json         presets for `rays`
    └── laminations/*.json  presets for `laminations`
```

## Running

Run these from this directory, because presets are read from and written to
`parameters/<binary>/` relative to the working directory:

```sh
cargo run --release --bin rays
cargo run --release --bin laminations
```

Both sketches have the same preset controls: type a name into
`save_preset_name` / `load_preset_name` and tick `save_preset` / `load_preset`.
`refresh_presets` rescans the folder.

Both sketches put z = 0 at the page centre. `margin_x_cm` (left/right) and
`margin_y_cm` (top/bottom), 1 cm by default, define the plotting area.
Everything drawn outside it is cropped exactly with vsvg's `Document::crop`:
- line segments are cut at their intersection with the boundary;
- arcs and circles are cut at the intersection parameter.

The margins are symmetric, so the "Centered" layout option also keeps the
result inside them.

`Cargo.toml` turns off `debug-assertions` for `icrate`/`objc2`. icrate 0.0.4
has a wrong Objective-C type encoding on Apple Silicon, which makes debug
builds panic. Leave this in place until whiskers upgrades.

## Sketches

### `rays`: external rays of a Julia set

This sketch traces the external rays at angles k/`denominator` for the given
`c_real + i·c_imaginary` with the certified engine in `exray.rs` (see
[Ray numerics](#ray-numerics)). `denominator` 0 draws no external rays (for
interior rays alone); their caches are kept, so turning them back on retraces
nothing. Results are cached and recomputed only when c,
the denominator, a refinement setting, S, the precision or the end tolerance
changes.

- **Accuracy controls.**
  - `samples_per_doubling` (S, default 64) sets how smooth the drawn rays are.
  - `end_tolerance_mm` (default 0.05) traces each ray until it ends that close
    to its true landing point, in mm at the current `scale`.
  - `simplify_tolerance_mm` (default 0.005) is the maximum Douglas–Peucker
    deviation of the drawn polyline from the computed ray.
  - `double_double` switches the whole computation to ~32-digit arithmetic.
    It is slower and normally unnecessary (see below). In density mode it applies
    only to the periodic rays that all others are lifted from.

  The inspector shows the certificate, the depth reached and the worst end gap.
- **Density mode** (`density_mode`, `max_gap_mm`, `min_sep_mm`): for
  even line density on paper.
  1. Angles are bisected adaptively until neighbouring ray ends on J are at
     most `max_gap_mm` apart, widest gaps first. If the limit of 65 536 rays
     comes first, the gaps that remain are similar in width. A bisection that
     lands almost on a neighbouring ray is skipped and the wide part searched
     further. Rays are computed by lifting (`lift.rs`): R_θ is a preimage of
     R_2θ, so angles can have 1024 bits. Branch points with a multiplier |λ|
     near 1 need them: a gap there shrinks only by 1/|λ| per bit. For c ∉ M rays
     are traced by levels instead, with angles down to 2⁻⁵².
     With `bisect_all_gaps` every gap is bisected in each pass instead, and
     refinement ends before the pass that would exceed the limit. This is the
     method used up to December 2026. Rays gather where few passes suffice, and
     branch points get light halos, some bridged by straight level-set
     segments. It chooses the same angles as the old code (tested), at the new
     speed. If the limit is not reached, the two methods differ little.
  2. Rays are accepted in priority order: base rays first, then refinement
     depth, bit-reversed within a depth for even coverage.
     `priority_angles` (e.g. `1/7,2/7,4/7` for the rabbit) puts the backward
     orbits of the listed angles first, by preimage depth k (2ᵏθ in the list).
     Those rays land at the corresponding pinch points and their preimages,
     and they are drawn in full in preference to the rays around them. This
     needs a denominator divisible by the angles' odd denominators (e.g.
     1792 = 7·256). Changing it reruns only the selection.
  3. Each ray is drawn from J outward until it comes within `min_sep_mm` of a
     ray already drawn. Stubs shorter than 2 × `min_sep_mm` are dropped.

  So J is densely fringed and funnels never get darker than `min_sep_mm`
  allows.

  **Coverage limit** (`max_coverage`, `coverage_cell_mm`,
  `coverage_stops_ray`), for light pens that need many layers to saturate,
  where overplotting is welcome until the paper is dark. The page is
  rasterized into cells of `coverage_cell_mm`. Walking each ray from J
  outward (priority order as above), a cell already crossed by
  `max_coverage` earlier rays is full. With `coverage_stops_ray` the ray ends
  before the first full cell; otherwise only the stretch through full cells
  is skipped, and the ray resumes beyond it. Cells are counted at the walk's
  sample points (every half cell), so a line clipping a cell's corner between
  them is not counted: the limit is approximate by design. It combines with
  `min_sep_mm` (0 = off): a ray stops at whichever comes first.
  - With the coverage limit alone, rays can bunch closer than the simplify
    tolerance in funnel necks, and their simplified polylines then cross
    (micrometres apart, inside what plots as one line). Keep a small
    `min_sep_mm` where strictly crossing-free output matters; a small
    `min_sep_mm` is slow (0.05 mm: ≈ 9 s for the rabbit).
  - **Line width** (`line_width_mm`, default 0.3, also the drawn stroke
    width) keeps short strokes few. A ray continues across gaps narrower than
    two line widths, and then pieces shorter than two line widths are
    dropped. Skipping still makes many pieces in dense regions: the rabbit at
    1792 with 12 per 0.3 mm gives 115 000 pieces from 5564 rays at width 0,
    and 24 000 at 0.3 mm. Bridged gaps run through full cells, so the
    coverage goes over the limit there (99.9% of cells ≤ 19 instead of ≤ 15).

  **Level-set snapping** (`snap_to_level_sets`, `snap_levels_per_halving`,
  `snap_to_larger_level`): every cut point (a ray's end, and with skipping
  each start after a skipped stretch) moves along the ray to the next
  equipotential of larger (or smaller) potential, so the ends of the cut rays
  line up along level sets. The equipotentials are log₂ G = j /
  `snap_levels_per_halving`, interpolated in log₂ G between the stored
  points (each stored point keeps its potential). Like all equipotentials
  they crowd towards J and spread far from it: at 64 per halving they are
  ≈1 mm apart 2.5 units out. With level_set_spacing = samples_per_doubling /
  snap_levels_per_halving the drawn level sets are the snapping ones.
  Snapping to the larger level lengthens cut rays, so it can overshoot the
  coverage limit by up to one level step; with skipping, gaps keep their
  length but shift. Rays drawn in full are not changed.

  With the coverage limit and snapping, the rabbit at 1792 / scale 158 with
  `max_gap_mm` 0.5 selects in ≈1.5 s (12 per 0.3 mm: 3550 rays in full, 2002 cut,
  12 dropped; 99.9% of cells within the limit).

  Rays are cached by exact angle, thinned to within end_tolerance/50. A cached ray
  is reused whenever it was computed at least as accurately as now requested:
  - `min_sep_mm`, simplify tolerance, coverage and snapping settings:
    selection only (≈1.5–2.5 s for the rabbit).
  - `level_set_spacing`: level points only, read off the cached rays.
  - `max_gap_mm`, `denominator`: the angles are searched again, and only rays not
    yet cached are computed. A denominator with another odd part starts afresh.
  - `end_tolerance_mm`, `scale`: everything is retraced if the tolerance in
    z-units gets smaller.
  - `samples_per_doubling`, `double_double`: reused if traced with at least
    this S, or in double-double.
  - c: everything is retraced.

  Level sets join *all* candidates in angle order, so they are densest exactly
  where the rays spread.

  Speed for the rabbit: at 0.5 / 0.25 mm (denominator 2044, scale 195), 6496
  candidates take 1.6 s and 2263 are drawn, without crossings. At a `max_gap_mm`
  of 0.05 (1792, scale 158), the limit of 65 536 candidates takes about 4 s, leaves gaps of up to 0.1 mm and
  caches about 0.6 GB.
- **Refinement.** In *uniform* mode the rays are evenly spaced
  (`level_set_refinement` × denominator). In *adaptive* mode
  (`adaptive_refinement`, `adaptive_threshold`) a ray is inserted wherever two
  neighbouring rays land further apart than the threshold, widest gaps first,
  up to 65 536 rays. This gives smooth level sets near pinched parts of the
  Julia set. Angles go down to 2⁻⁵², so gaps can remain at branch points
  with a multiplier |λ| near 1; density mode has no such limit.
  `bisect_all_gaps` applies here too.
- **Level sets.** Equipotentials are drawn by joining same-potential points
  across all rays (`draw_level_sets`, `level_set_spacing` in sample levels,
  `only_closest_level_set`, which joins the ray ends).
- **Interior rays** (any hyperbolic c: main cardioid, rabbit, basilica,
  airplane, …; `interior.rs`). They have their own settings, independent of
  the external rays, and mirror them:
  - `interior_denominator` N (0 = none) draws the rays at angles k/N in every
    bounded Fatou component drawn: the cycle's components, plus their
    preimages down to `interior_depth` (0–64). Components smaller than
    `interior_min_size_mm` (roughly the distance from centre to J) are skipped.
    At most 4096 components are drawn, shallowest first. The number roughly
    doubles per level, so without a size limit the cap is reached at depth
    ≈ 11 (the inspector says so). A larger depth helps only when
    `interior_min_size_mm` prunes the small components: in the rabbit at
    0.5 mm, depth 64 gives 59 components, down to depth 8.
  - By default k/N are interior angles, evenly spaced at the component's
    centre. With `interior_symbolic` they are symbolic (dynamical) angles
    instead. In the main cardioid, symbolic interior ray k/N lands exactly
    where external ray k/N does, so with N equal to `denominator` the interior
    rays continue the external ones. For c ≠ 0 the welding is singular: the
    symbolic rays bunch up at the centre, and the two rays meet at J at an
    angle. For c = 0 both conventions give the radii.
  - **Interior density mode** (`interior_density_mode`,
    `interior_max_gap_mm`, `interior_min_sep_mm`) works like the external one:
    1. In each component the angles are bisected until neighbouring ray ends
       on J are at most `interior_max_gap_mm` apart, widest gaps of all
       components first (up to 65 536 rays). `interior_bisect_all_gaps` switches
       to bisecting all gaps in each pass, as for external rays.
    2. Rays are accepted by refinement depth (the k/N fan first), then
       component (cycle components first), bit-reversed within a depth.
       `interior_priority_angles` (e.g. `0` for the rays to each component's
       root, or `1/7,2/7,4/7` in the rabbit) puts the listed angles first.
       With `interior_symbolic`, their backward orbits come first as well:
       rays with 2ᵏσ in the list, by k, since σ ↦ 2σ is how the first return
       map acts on the rays. With interior angles only exact matches count.
       Only candidates count, so the odd parts of the listed denominators must
       divide `interior_denominator`. The inspector shows how the priority
       rays fared ("interior priority"). Changing the list only reorders and
       reruns the culling.
    3. Each ray is drawn from J inward until it comes within
       `interior_min_sep_mm` of an interior ray already drawn. Stubs shorter
       than 2 × `interior_min_sep_mm` are dropped. Rays with a common end
       (beside a contact point, or at a component's root) do not block each
       other.

    4. The same coverage limit (`interior_max_coverage`,
       `interior_coverage_cell_mm`, `interior_coverage_stops_ray`: the rest
       of the ray in to the centre is skipped) and level-set snapping
       (`interior_snap_to_level_sets`, `interior_snap_to_larger_level`), and
       the line width (`interior_line_width_mm`), as for external rays. The
       interior level sets are |φ| = const, every `interior_level_spacing` of
       hyperbolic distance from the centre, interpolated in |φ| near the centre
       and in hyperbolic distance further out. A larger level is nearer J, so snapping to it shortens a ray.
       Snapping to the smaller level can carry rays cut near the centre all
       the way in, where they converge closer than the simplify tolerance.
       `interior_draw_level_sets` draws these level sets through all
       candidate rays (dark blue), closed where every ray reaches them.

    Interior and external rays are culled separately, since they only meet
    at J.
  - Caching: rays are kept by exact angle, so `interior_max_gap_mm` and
    `interior_denominator` trace only new angles, and `interior_min_sep_mm`,
    `interior_priority_angles` and the coverage, snapping and interior
    level-set settings only rerun the culling. `interior_depth` and
    `interior_min_size_mm` reuse the traced rays of the cycle components and only redo the pull-backs. c,
    `interior_symbolic`, `end_tolerance_mm`, `simplify_tolerance_mm` and
    `scale` start again.
  - Every square-root sign is certified, and every point's error is bounded
    (typically below 1e-12 units). A ray is traced until the Koebe bound on its
    distance to J is below 0.1 × `end_tolerance_mm`. Unlike the old Königs
    internal rays, these never branch.
  - For c outside every hyperbolic component the sketch says so and draws
    nothing.
  - Speed: the rabbit at 150 px/unit (9 components to depth 2, 1 mm gap) needs
    700 rays, traced and culled in 0.03 s.
- **Colours.** `line_color` and `line_opacity` apply to external and interior rays
  (default dark green, opaque), drawn at `line_width_mm` and
  `interior_line_width_mm`; `level_set_color` and `level_set_opacity` to both kinds
  of level sets (default dark blue, opaque). Overlapping lines add up, so a low
  opacity previews layers of a light pen. The alpha in the colour picker is ignored.
- **Orientation.** With `auto_orientation` the page is turned to portrait or
  landscape to match the bounding box of J (from the ends of 2048 rays). If the box is
  square to within 1%, as for c = 0, the page stays as it is. This overrides the
  orientation chosen in the runner panel.
- **View.** `view` places the plane on the page without changing the scale: `Centred`;
  `RealAxisAtBottom`, the real axis on the bottom edge of the plotting area (page
  minus margins), so only the upper half shows; `RealAxisOnDiagonal`, turned so that
  the real axis runs from its lower left to its upper right corner. The coverage
  cells turn with the picture, so the rays drawn are the same in all views.
- **CMYK.** `cmyk_presets` names four presets, "cyan, magenta, yellow, black" (`-`
  leaves an ink out). Only c, `denominator` and `priority_angles` come from them;
  each is drawn with all other settings of the sketch, in its ink on its own layer
  (1–4, named). `max_coverage` counts per ink. `--render` marks the layers to
  multiply, so inks mix as on paper; the window and SVGs saved from it blend them
  as opaque paint, which hides lower layers somewhat.

Presets: `rabbit`, `airplane`, `dendrite`, `no_interior`; in density mode inside and
out, with coverage culling, `filled_rabbit`, `filled_rabbit_2`, `flower`,
`flower_stripes`, `Splattered Rabbit` and `layer_example`. The last two are the
templates of the generated `*_other` and `*_layer` presets (see
[`pcf_finder`](#pcf_finder-presets-for-post-critically-finite-parameters)).
All of these have `bisect_all_gaps` and `interior_bisect_all_gaps` on; the generated
presets have them off.

A `rays` preset stores every parameter, plus the page size and orientation. The
page size is the runner's setting, and a sketch cannot change it. So a loaded page
size replaces the runner's in the drawing until you pick a page size in the runner
panel. Until then, the inspector shows `page size … from preset`, and the panel
still names the old size. The runner's layout option (Off/Center) cannot be
read by the sketch and is not saved; the sketch starts with it Off. Presets
saved before the page size and scale were stored keep the current ones when loaded.

**Rendering presets without the window.** `rays` writes presets as SVG from the
command line, exactly as the sketch draws them:

```sh
cargo run --release --bin rays -- --render cull --subfolders NAME...
```

- `--subfolders` sorts CMYK presets into `cmyk/`, `*_layer` presets into `layer/` and
  all others into `other/`; views other than `Centred` get these inside `shift/`
  (real axis at the bottom) and `rotate/` (on the diagonal).
- `--jobs N` presets are drawn at once (default: a quarter of the cores; each
  takes up to 4 GB in density mode). Presets for the same c share their rays.
- Files that exist are skipped, so an interrupted run can be resumed.

`python3 real_axis_presets.py` writes 100 presets for each of the two views
(`real_shift_*`, `real_rotate_*`, git-ignored) from the generated `mis_n*_layer`
presets with real c: 40 single points in grey layers and 60 random CMYK combinations
of four nearby points, with 1 to 4 rays per cell and ink (`_x1` to `_x4`). `--seed N`
gives other combinations.

When testing, c = 0 gives the unit circle, c = −0.5 the main cardioid and
c = −1 the basilica. The default c = i lies on the Mandelbrot boundary, so it
has no attracting cycle and shows no interior rays.

### `laminations`: σ₂-invariant laminations

This sketch builds laminations of the unit disk invariant under angle doubling.
It uses exact rational arithmetic (`Rational64`) and pulls leaves back
generation by generation. Each leaf has 4 preimage candidates, and a candidate
is kept only if it crosses no existing leaf. `depth` sets the number of
generations.

- **Satellite mode** (default): the lamination of the p/q bulb. Its seed is the
  α-fixed-point orbit portrait polygon together with the critical gap polygon.
- **Misiurewicz mode**: seeded by the critical diameter (θ/2, (θ+1)/2) for
  θ = `angle_num`/`angle_den`.
- **Mating mode**: overlays a second p₂/q₂ satellite lamination, reflected by
  θ → 1 − θ (dark red), as in formal matings.
- **Drawing options**:
  - `hyperbolic_arcs` draws each leaf as a geodesic arc instead of a straight
    chord.
  - `generation_color` fades older generations. Leave it off for monochrome
    plotting.
  - `primary_exterior` / `mating_exterior` map either lamination outside the
    disk with z → 1/z.
- **Julia map** (`julia_map`, `c_re`, `c_im`): the exterior image is also
  pushed through the inverse Böttcher map Φ⁻¹ for z² + c. This draws the
  leaves on the dynamical plane, around the Julia set. It is computed by
  `leaf_image.rs` on top of the certified ray engine:
  - Each leaf is sampled at exact dyadic subdivisions of its angular span. The
    lamination is invariant under doubling, so this angle set is (almost)
    closed under doubling. Φ⁻¹ is read off the ray *at that exact angle*, with
    only a radial correction to the nearest potential level. That correction
    carries a de Branges bound, which is tightened by tracing on 8 shifted
    potential grids.
  - Sampling is refined by bisection until each midpoint lies within
    `julia_simplify_mm` of its chord.
  - Near an endpoint a geodesic hugs its ray. The leaf joins that ray once it
    stays within half the simplify tolerance of it, and the ray is traced to
    its landing point within `julia_tolerance_mm`. Each tail is drawn once,
    even when several leaves share it.
  - The inspector shows the certificate, the largest sample error, end gaps
    and junction gaps in mm.

  Rabbit, depth 8 (2046 leaves) at about 80 mm per unit: 7 s, all steps
  certified, largest sample error 0.002 mm, ends within 0.05 mm. The raw
  polylines touch only at joins and landing points. After simplification,
  leaves that share an endpoint can interleave where they are closer together
  than the 0.01 mm simplify tolerance.

  Straight chords (`hyperbolic_arcs` off) meet the circle at an angle, so for
  them the final ray tail is only an approximation.
  `cargo test --release --bin laminations -- --ignored --nocapture` runs the
  rabbit check. `LEAF_MIS=1/6 LEAF_C=0,1` switches it to the dendrite, and
  `LEAF_SVG=out.svg` writes the drawing.

Presets cover satellites (`1_4`, `2_5`, `3_7`, `5_11`, `golden_8_13`,
`rabbit`, `basilica`, …), Misiurewicz points (`misiu_1_4`,
`misiu_1_6`, `misiu_5_12`, …) and matings (`mating_rabbit_basilica`,
`mating_rabbit_airplane`, `mating_1_5_vs_2_5`).

Each preset stores the c that matches its lamination, so turning on
`julia_map` lines the leaves up with the Julia set:
- **Satellite p/q:** the centre of the p/q bulb, checked by tracing the
  portrait rays and confirming they all land on α.
- **Misiurewicz θ:** the landing point of the parameter ray θ, checked by
  confirming the dynamic ray θ lands on the critical value.
- **Matings:** the c of the first lamination.

### `pcf_finder`: presets for post-critically finite parameters

A command-line program that finds all centres of hyperbolic components and all
Misiurewicz points of given types, and writes a `rays` preset for each to
`parameters/rays/`. It needs neither Sage nor anything else outside the crate.

```sh
cargo run --release --bin pcf_finder -- 0,1-5                # centres of periods 1 to 5
cargo run --release --bin pcf_finder -- 2-4,1-2              # Misiurewicz points
cargo run --release --bin pcf_finder -- 0,3 --template filled_rabbit
cargo run --release --bin pcf_finder -- 6,1 --dry-run        # only list
```

A type `n,p` is the preperiod and period of the critical point 0; n = 0 gives
centres, n ≥ 2 Misiurewicz points, and n = 1 does not occur. Of each conjugate
pair only the point with Im c > 0 is kept.

- **Presets** are named after their type and smallest external angle:
  `centre_p3_1-7` (the rabbit), `mis_n2p2_1-6` (c = i). Each sets
  - `c_real`, `c_imaginary`;
  - `priority_angles`: the characteristic pair of a centre, or all angles landing
    at a Misiurewicz point;
  - `denominator`: the largest 2^k·D ≤ 2048, or ≤ the template's or
    `--denominator`, with D the angles' common denominator;
  - `interior_denominator`: 0 for Misiurewicz points; for centres 16 unless the
    template has one;
  - `double_double` for Misiurewicz points. At some of them (c = −2, θ = 1/4),
    tracing by levels in f64 (outside density mode) cuts the rays into preimages
    of 0, at distances far below the pen width; double-double does not.

  With `--template`, the template's page is also turned to portrait or landscape to
  match the bounding box of J, and the listing says if J is cropped at its scale.
  `--set KEY=JSON` sets further entries, and `--suffix` keeps variants apart.

  Generated presets (`centre_p*`, `mis_n*`) are ignored by git. These commands
  recreate them, in two styles: `*_layer` (black at 10% opacity) and `*_other`
  (opaque black).

  ```sh
  black='{"r":0,"g":0,"b":0,"a":255}'
  cargo run --release --bin pcf_finder -- 0,1-6 2-5,1-5 --template layer_example \
    --suffix _layer --denominator 2048 --set auto_orientation=true \
    --set "line_color=$black" --set line_opacity=0.1 \
    --set "level_set_color=$black" --set level_set_opacity=0.1 \
    --set bisect_all_gaps=false --set interior_bisect_all_gaps=false
  cargo run --release --bin pcf_finder -- 0,1-6 2-5,1-5 --template "Splattered Rabbit" \
    --suffix _other --denominator 2048 --set auto_orientation=true \
    --set "line_color=$black" --set line_opacity=1.0 \
    --set "level_set_color=$black" --set level_set_opacity=1.0 \
    --set bisect_all_gaps=false --set interior_bisect_all_gaps=false
  ```

  Everything else comes from `--template`. Without one it is left out, and `rays`
  keeps its current settings on loading. Existing presets are kept unless
  `--force` is given.
- **Method** (`src/pcf.rs`). Ehrlich–Aberth on the iterated map finds all roots at
  once, with the lower types divided out, and Newton polishes them in
  double-double. The program stops with an error unless each root has the exact
  type, all are distinct, and their number is the exact one. Angles come from the
  certified ray engine, not from sorting heuristics: the characteristic arc for
  centres, the rays landing at c for Misiurewicz points. The tests check that
  every angle of a type belongs to exactly one point.
- **Cost.** Roots take well under a second (period 12: 0.2 s). Angles dominate:
  periods 1–5 take seconds, period 9 about a minute. Angles with denominators above
  `--max-angle-den` (4096) are not searched; such points still get a preset,
  without priority angles.

## Ray numerics

External rays are computed by `exray::trace_rays` / `trace_to_landing`. The
module docs in `src/exray.rs` have the full argument; in short:

- **Pure pull-back, no guessing.** For angles n/D the set {n/D} is closed under
  doubling. Böttcher's equation gives the exact identity
  R_θ(V) = ±√(R_{2θ}(2V) − c). All rays share the potential grid
  V_j = V₀·2^(−j/S), so each new level is one square root per ray from a level
  already computed. Nothing is iterated forward and no initial guess is needed.
- **Certified branch choice.** The sign of the root is taken by continuity
  along the parent ray. The Koebe distortion theorem bounds where the parent's
  segment can lie between two samples. If that disk misses c, the choice is
  provably correct, and every step records its ratio q (certified iff q < 1).
  For c ∈ M this holds for any S ≥ 16; in practice q ≤ 0.04.
- **Stable.** Every step contracts in the Böttcher coordinate, so rounding
  errors don't accumulate. f64 and double-double (`xprec`, generic `Real`
  trait in `dd.rs`) agree to ~1e-13 mm on A4 for every parameter tested.
- **Rays end where they land.** Each ray's landing point is computed in
  double-double: Newton on f^p(z) = z, then pulled back along the preperiod.
  The ray is traced deeper until its end is within tolerance of that point.
  The depth needed comes from the multiplier λ: the gap shrinks by |λ|^(1/p)
  per halving of potential. Weakly repelling points (rabbit α: |λ| ≈ 1.1) need
  log₂V ≈ −70. The old fixed stop at V = 1e-10 (log₂V ≈ −33) left ends up to
  ~2.7 mm short on A4. Milnor's distance estimate also gives a rigorous upper
  bound on dist(end, J), lifted along the ray as ζ = V·dz/dV.
- **Bounded simplification.** Drawn polylines are Douglas–Peucker simplified
  with a tolerance in mm. The old greedy `simplify_polyline` has no error bound,
  and with it the rabbit preset already draws 68 crossings even though the
  underlying rays don't cross.

**Density mode** uses the same identity ray by ray (`src/lift.rs`). Only the periodic
rays k/D′, D′ the odd part of the denominator, are traced as above. Every other ray
is ±√(w − c) along the points w of the ray at twice its angle, with the sign taken by
continuity and the landing point lifted along.
- The work per ray does not depend on how fine its angle is, so angles have up to
  1024 bits instead of 52.
- A sign is certain while steps are shorter than the distance to c (q < 1, shown in
  the inspector). Steps are kept short relative to the distance from the critical
  orbit, a property that lifting preserves.
- The tests compare lifted rays with traced ones: ends agree within 2e-6 units.
- Misiurewicz points rounded to f64 lie slightly outside M. They are lifted too; c
  counts as outside M only if its potential exceeds 1e-9.

For c ∉ M (Cantor Julia sets), steps below the critical potential cannot be
certified this way. They are counted as `below_critical`, and `ray_check`
compares them against double-double instead.

### Verification: `ray_check`

```sh
cargo run --release --bin ray_check -- --c -0.1226,0.7449 --den 1792
cargo run --release --bin ray_check -- --sweep --out sweep_S64.jsonl
cargo run --release --bin ray_check -- --sweep --only rabbit,eggbeater --s 128 --quick
```

For each parameter set the checker measures, in mm on A4 with the whole of J
drawn:

- the branch certificate;
- f64 vs double-double on every sample;
- |ray end − landing point|;
- crossings between drawn polylines;
- the same numbers for the old forward-iteration method.

The sweep covers the presets plus funnel and near-parabolic parameters: the
cauliflower in and out of M, the 1/3 root and both sides of it, Siegel,
Feigenbaum, seahorse valley, outside the 1/2 root, and Chebyshev c = −2, whose
rays are known exactly.

Results of `ray_check --sweep` (S = 64, A4 scale, tolerance 0.05 mm). Every
case passes: all branch choices are
certified (or, for c ∉ M, accepted by the ratio test with rays into precritical
points cut), every ray ends within 0.05 mm of its landing point, and nothing crosses.
The last two columns are the old `riemann_iteration` method on the same rays.

| case | c | max q | max end gap (mm) | f64 vs DD (mm) | crossings drawn | old: max end gap (mm) | old: crossings drawn |
|---|---|---|---|---|---|---|---|
| rabbit | -0.1226+0.7449i | 0.035 | 0.0496 | 3.13e-13 | 0 | 1.78 | 68 |
| airplane | -1.75488+0i | 0.037 | 2.35e-07 | 2.61e-13 | 0 | 9.62e-07 | 64 |
| dendrite | 0+1i | 0.036 | 0.000201 | 2.94e-13 | 0 | 0.00183 | 196 |
| no_interior | -0.65+0.76i | 0.379 (c∉M) | 0.00564 | 3.26e-13 | 0 | 0.0298 | 50 |
| basilica | -1+0i | 0.035 | 2.12e-14 | 1.7e-13 | 0 | 2.19e-12 | 8 |
| cauliflower | 0.25+0i | 0.034 | 0.0484 | 3.05e-13 | 0 | 3.74 | 0 |
| cauliflower_in | 0.2499+0i | 0.034 | 0.0488 | 3.09e-13 | 0 | 2.71 | 0 |
| eggbeater | 0.26+0i | 0.740 (c∉M) | 2.3e-06 | 4.16e-13 | 0 | 4.85e-05 | 0 |
| eggbeater_dyadic | 0.26+0i | 0.740 (c∉M) | 0 | 0 | 0 | 0 | 0 |
| root_1_3 | -0.125+0.649519i | 0.035 | 0.05 | 3.18e-13 | 0 | 19.5 | 16 |
| near_1_3_in | -0.124997+0.645194i | 0.035 | 0.05 | 3.18e-13 | 0 | 6.89 | 14 |
| near_1_3_out | -0.129+0.655519i | 0.035 | 0.0496 | 3.18e-13 | 0 | 17.4 | 12 |
| siegel | -0.390541−0.586788i | 0.035 | 3.3e-14 | 3.41e-13 | 0 | 4.19e-11 | 0 |
| feigenbaum | -1.40116+0i | 0.036 | 3.13e-14 | 1.95e-13 | 0 | 1.43e-13 | 0 |
| seahorse | -0.7454+0.113i | 0.035 (c∉M) | 0.0497 | 3.31e-13 | 0 | 6.31 | 8 |
| near_half_out | -0.75+0.02i | 0.035 (c∉M) | 2.29e-14 | 3.28e-13 | 0 | 1.29e-11 | 0 |
| chebyshev | -2+0i | 0.038 | 1.75e-10 | 5.28e-12 | 0 | 9.07e-09 | 70 |

## Interior Riemann maps (`interior.rs`)

c has an attracting cycle z*₀ → … → z*_{p−1} of period p, with multiplier
λ = Π 2z*ⱼ. Its components are U₀ ∋ 0, U₁ ∋ c, …, U_{p−1}. The Riemann maps φⱼ
are normalised by φ₀(z*₀) = 0 and φ₀(root) = 1, and φⱼ₊₁∘f = φⱼ for j ≠ 0.
In these coordinates every step of f is the identity, except U₀ → U₁, which is
the Blaschke product B(w) = u·w(w + a)/(1 + āw), with u = (1−λ)/(1−λ̄) and
a = λū. So B(0) = 0, B′(0) = λ and B(1) = 1. For the main cardioid p = 1 and J = ∂U₀.

- **Interior angles.** Interior angles are coded by symbolic angles, binary
  digits that choose the inverse branches of b = B|S¹. Rational symbolic angles
  give the exact boundary orbit.
- **Welding.** The external angles landing on ∂U₁, from U₁'s side, are those
  whose orbit under ×2^p stays in two intervals inside the characteristic arc
  [θ₋, θ₊]. Their L/R itinerary is the symbolic interior angle. For the rabbit
  [θ₋, θ₊] = [1/7, 2/7].
  - The arc is found once per c with exray: trace all 2^p − 1 angles of period p
    and keep those landing at the root φ₁⁻¹(1). This works up to p = 14.
  - Θⱼ = 2^{j−1}Θ₁. A ray θ continues into the component of depth n over Uⱼ for
    the first n with 2ⁿθ ∈ Θⱼ (and 2^{n−1}θ ∉ Θⱼ₋₁).
- **Preimage components.** These are pulled back from the cycle's components.
  The first sign at each level is anchored at the centre of the component's
  image (for evenly spaced rays) or at the exray landing point of 2^kθ (for
  continued rays). All other signs are certified as below.
- **φⱼ⁻¹.** Iterate the φ-dynamics into a base disk, then pull back with square
  roots.
  - The base is the Taylor series of φⱼ⁻¹ (48 terms, |v| < 0.3). Its
    coefficients come from φ₁⁻¹∘B = f^p∘φ₁⁻¹, and its tail is bounded by
    de Branges. When |λ| < 0.25 the base is the first-order term at |v| < 1e-17.
  - φ₀′(z*₀) = κ_B(w_c)/κ_F(0), from the Königs maps of F = f^p and B. At the
    centre of the component (λ = 0) it is the Böttcher constant Π_{j≥1} 2z*ⱼ.
  - Values are carried as z − z*ⱼ, because pulling back towards the cycle
    expands errors by 1/|λ| per period.
- **Certificate.** A sign is certified by one of two references:
  - the sample's own series value, or
  - a first-order prediction from the neighbouring sample, whose error is O(r²)
    by de Branges, so steps across the critical point are certified too.

  Failing steps are bisected.
- **Near J.** Points are stored as (ζ, τ), with w = ζe^{−τ} and relative
  accuracy in τ.
- **Tests** (`cargo test --release --lib interior`):
  - c = 0 gives the radii.
  - φ₁⁻¹(B(w_c)) = c, and all the conjugacies φ₁⁻¹∘B = f∘φ₀⁻¹ and
    φⱼ₊₁⁻¹ = f∘φⱼ⁻¹ hold, at 9 parameters including the rabbit's centre, the
    basilica and the airplane.
  - The characteristic arcs of the rabbit, its conjugate, the basilica and the
    airplane come out right.
  - Continued rays land on exray's certified landing points within 1–3e-7,
    for the main cardioid, the rabbit, the basilica and the airplane, including
    preimage components to depth 3.
  - The rabbit's contact points come out right: 1/7 continues into U₀ and U₁,
    and 1/14 into U₀ and −U₂.
  - Pulled-back components map onto their targets.
- **Cost.** About 0.1–0.4 ms per ray, and 3–9 ms near a component boundary
  (|λ| ≈ 0.99).
- **Not supported.** Siegel and parabolic parameters would need other models.

## State of the project

- **`rays`** is stable. It uses the certified engine (`exray.rs`), and in density mode
  rays lifted from it (`lift.rs`). All 17 cases of the verification sweep pass (table
  above); the sweep does not cover lifted rays, which have their own tests. The old
  `riemann_iteration` path remains only as the baseline in `ray_check`.
- With 65 536 rays, gaps of 0.1–0.5 mm on J can remain at A4 size where branch points
  repel weakly (e.g. the centres of periods 5 and 6), seen as small light flecks.
- **`laminations`** works and is committed for satellite, Misiurewicz and
  mating laminations. The Julia-map drawing now goes through `leaf_image.rs`
  (certified). The exterior is clipped at |w| = 8. Presets save the
  Julia-map settings; older presets leave them unchanged when loaded.
- **`pcf_finder`** (Rust) replaces the Sage scripts and writes `rays` presets.

Possible next steps:
- Let `laminations` take its c from `pcf.rs` (the matching centre or
  Misiurewicz point), so the lamination and the Julia set line up
  automatically.
