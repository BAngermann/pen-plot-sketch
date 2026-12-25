#!/usr/bin/env python3
"""Presets for `rays`: real Misiurewicz points with the real axis on the bottom edge
(real_shift_*) or on the diagonal (real_rotate_*) of the plotting area.

For each view, from the points of the presets mis_n*_layer with Im c = 0:
  - LAYER single points in the grey layer style, as evenly spread in c as possible
  - CMYK combinations of four nearby points, in random assignment to the inks: a random
    c, then four of the six points nearest to it. They take turns with 1, 2, 3 and 4
    rays per coverage cell and ink (the _x1 to _x4 in the name)
Both views get the same points. Run from complex_dynamics/; the seed makes it repeatable.
"""
import argparse
import glob
import json
import os
import random

RAYS = "parameters/rays"
# rays per coverage cell and ink, line opacity
COVERAGE = [(1, 0.6), (2, 0.4), (3, 0.3), (4, 0.25)]
VIEWS = {"shift": "RealAxisAtBottom", "rotate": "RealAxisOnDiagonal"}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--layer", type=int, default=40, help="single points per view [40]")
    ap.add_argument("--cmyk", type=int, default=60, help="CMYK combinations per view [60]")
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    rng = random.Random(args.seed)

    points = {}
    for f in glob.glob(f"{RAYS}/mis_n*_layer.json"):
        with open(f) as fh:
            p = json.load(fh)
        if p["c_imaginary"] == 0:
            points[os.path.basename(f)[: -len(".json")]] = p
    c = {n: p["c_real"] for n, p in points.items()}
    names = sorted(points, key=c.get)
    assert len(names) >= 6, "run pcf_finder first (see README.md)"

    # farthest-point selection, starting from both ends
    single = [names[0], names[-1]][: args.layer]
    while len(single) < min(args.layer, len(names)):
        rest = [n for n in names if n not in single]
        single.append(max(rest, key=lambda n: min(abs(c[n] - c[m]) for m in single)))

    combos = []
    while len(combos) < args.cmyk:
        x = rng.uniform(c[names[0]], c[names[-1]])
        four = rng.sample(sorted(names, key=lambda n: abs(c[n] - x))[:6], 4)
        if four not in combos:
            combos.append(four)
    combos.sort(key=lambda four: sum(c[n] for n in four))

    count = 0
    for tag, view in VIEWS.items():
        out = {}
        for n in single:
            out[f"real_{tag}_{n}"] = points[n] | {"view": view, "cmyk_presets": ""}
        for i, four in enumerate(combos, 1):
            cov, opacity = COVERAGE[(i - 1) % len(COVERAGE)]
            out[f"real_{tag}_cmyk_{i:02}_x{cov}"] = points[four[0]] | {
                "view": view,
                "cmyk_presets": ", ".join(four),
                "max_coverage": cov,
                "line_opacity": opacity,
                "level_set_opacity": opacity,
            }
        for name, p in out.items():
            with open(f"{RAYS}/{name}.json", "w") as fh:
                json.dump(p, fh, indent=2)
        count += len(out)
    print(f"{count} presets written")


if __name__ == "__main__":
    main()
