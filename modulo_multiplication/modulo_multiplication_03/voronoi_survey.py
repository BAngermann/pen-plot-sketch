#!/usr/bin/env python3
"""
Survey Voronoi cell statistics for modulo multiplication patterns.

For every (n, multiplier) with n ∈ [5, 250] and multiplier ∈ [2, n-1]:
  - chord-intersection histogram: how many bounded cells have k chords through their seed
  - area statistics across those bounded cells: min, Q1, median, Q3, max

Output: long-format TSV, one row per (n, multiplier, chord_count).
Area stats are repeated on every row for the same (n, multiplier) so the
file can be filtered or pivoted without a join.

Usage:
    python voronoi_survey.py [output.tsv]      # default: voronoi_survey.tsv
"""

import sys
import math
import csv
from collections import Counter

import numpy as np
from scipy.spatial import Voronoi


# ── geometry ───────────────────────────────────────────────────────────────────

def _polygon_area(vertices):
    """Shoelace formula for a polygon given its vertex array (N×2)."""
    x, y = vertices[:, 0], vertices[:, 1]
    return 0.5 * abs(float(np.dot(x, np.roll(y, -1)) - np.dot(y, np.roll(x, -1))))


# ── core survey ────────────────────────────────────────────────────────────────

def survey(n, multiplier, r=4.0):
    """Return statistics for one (n, multiplier) pair, or None if degenerate."""
    twopi = 2.0 * math.pi
    tpn = twopi / n
    idx = np.arange(n)

    # Chord endpoints
    x1 = -r * np.cos(idx * tpn)
    y1 =  r * np.sin(idx * tpn)
    jj = (idx * multiplier) % n
    x2 = -r * np.cos(jj * tpn)
    y2 =  r * np.sin(jj * tpn)

    # All pairs (p < q) — upper triangle
    pi, qi = np.triu_indices(n, k=1)
    ax, ay = x1[pi], y1[pi]
    bx, by = x2[pi], y2[pi]
    cx, cy = x1[qi], y1[qi]
    dx, dy = x2[qi], y2[qi]

    rx, ry = bx - ax, by - ay
    sx, sy = dx - cx, dy - cy
    denom = rx * sy - ry * sx

    qx, qy = cx - ax, cy - ay
    safe = np.abs(denom) > 1e-12
    d_safe = np.where(safe, denom, 1.0)
    t = np.where(safe, (qx * sy - qy * sx) / d_safe, -1.0)
    u = np.where(safe, (qx * ry - qy * rx) / d_safe, -1.0)

    # Exclude intersections at shared endpoints (same boundary point)
    end_pi = (pi * multiplier) % n
    end_qi = (qi * multiplier) % n
    shared = (pi == qi) | (pi == end_qi) | (end_pi == qi) | (end_pi == end_qi)

    valid = safe & ~shared & (t >= 0) & (t <= 1) & (u >= 0) & (u <= 1)

    px = (ax + t * rx)[valid]
    py = (ay + t * ry)[valid]

    # Deduplicate: round to 6 dp and count how many pairs collide at each point.
    # k*(k-1)/2 colliding pairs  →  k chords through that point.
    px_r = np.round(px, 6)
    py_r = np.round(py, 6)
    pair_counter = Counter(zip(px_r.tolist(), py_r.tolist()))

    unique_pts: list[list[float]] = []
    chord_counts: list[int] = []
    for (xi, yi), pc in pair_counter.items():
        k = int(round((1.0 + math.sqrt(max(0.0, 1.0 + 8.0 * pc))) / 2.0))
        unique_pts.append([xi, yi])
        chord_counts.append(k)

    n_int = len(unique_pts)   # number of chord-intersection seed points

    # Add the n boundary circle points as extra Voronoi seeds (chord_count = 0).
    # These are ALWAYS included here, regardless of any display option in the
    # sketch.  They anchor the diagram so that every chord-intersection cell is
    # bounded — without them, cells near the perimeter extend to infinity and
    # would be omitted from the statistics.  n_bounded in the output therefore
    # reflects the "add_circle = True" mode of the sketch; running the sketch
    # with add_circle = False will give fewer bounded cells for the same (n, m).
    circ = [[-r * math.cos(i * tpn), r * math.sin(i * tpn)] for i in range(n)]
    if unique_pts:
        all_pts = np.array(unique_pts + circ, dtype=np.float64)
    else:
        all_pts = np.array(circ, dtype=np.float64)
    all_counts = chord_counts + [0] * n

    if len(all_pts) < 4:
        return None

    try:
        vor = Voronoi(all_pts)
    except Exception:
        return None

    # Compute stats only for chord-intersection cells (indices 0 … n_int-1)
    areas: list[float] = []
    hist_chord: list[int] = []
    n_bounded = 0
    n_unbounded = 0

    for i in range(n_int):
        region = vor.regions[vor.point_region[i]]
        if -1 in region or len(region) < 3:
            n_unbounded += 1
            continue
        n_bounded += 1
        verts = vor.vertices[region]
        areas.append(_polygon_area(verts))
        hist_chord.append(all_counts[i])

    if not areas:
        return None

    a = np.array(areas, dtype=np.float64)
    q0, q1, q2, q3, q4 = np.quantile(a, [0.0, 0.25, 0.5, 0.75, 1.0])

    return {
        'n_bounded':   n_bounded,
        'n_unbounded': n_unbounded,
        'area_min':    float(q0),
        'area_q1':     float(q1),
        'area_median': float(q2),
        'area_q3':     float(q3),
        'area_max':    float(q4),
        'hist':        Counter(hist_chord),
    }


# ── main ───────────────────────────────────────────────────────────────────────

FIELDS = [
    'n', 'multiplier',
    'chord_count', 'n_cells_at_count',
    'n_bounded', 'n_unbounded',
    'area_min', 'area_q1', 'area_median', 'area_q3', 'area_max',
]


def main():
    out_path = sys.argv[1] if len(sys.argv) > 1 else 'voronoi_survey.tsv'

    combos = [(n, m) for n in range(5, 251) for m in range(2, n)]
    total = len(combos)
    skipped = 0

    with open(out_path, 'w', newline='') as f:
        w = csv.writer(f, delimiter='\t')
        w.writerow(FIELDS)

        for done, (n, m) in enumerate(combos, 1):
            stats = survey(n, m)

            if done % 200 == 0 or done == total:
                pct = 100.0 * done / total
                print(f'\r{done:5d}/{total}  {pct:5.1f}%  n={n:3d} m={m:<3d}  skipped={skipped}',
                      end='', flush=True)

            if stats is None:
                skipped += 1
                continue

            common = [
                stats['n_bounded'], stats['n_unbounded'],
                f"{stats['area_min']:.8f}",
                f"{stats['area_q1']:.8f}",
                f"{stats['area_median']:.8f}",
                f"{stats['area_q3']:.8f}",
                f"{stats['area_max']:.8f}",
            ]
            for chord_count, cell_count in sorted(stats['hist'].items()):
                w.writerow([n, m, chord_count, cell_count] + common)

    print(f'\nDone → {out_path}  ({skipped} pairs skipped)')


if __name__ == '__main__':
    main()
