"""Geometry for modulo_multiplication_02: chord intersections and circle radii.

Pure numpy/scipy, no vsketch, so it can be unit-tested on its own.
"""

import heapq
import math

import numpy as np
from scipy.spatial import cKDTree

BOUNDARY_MODES = ["wall", "points", "none"]


def boundary_points(n, r):
    """The n points on the boundary circle, in the sketch's orientation."""
    t = np.arange(n) * (2.0 * math.pi / n)
    return np.column_stack([-r * np.cos(t), r * np.sin(t)])


def chord_intersections(n, multiplier, r, merge_tol=1e-9):
    """Distinct points where two chords i -> (i*multiplier) mod n cross.

    Pairs that share an endpoint, are parallel or degenerate are skipped.
    Points closer than merge_tol * r (several chords through one point)
    are merged into one.
    """
    pts = boundary_points(n, r)
    idx = np.arange(n)
    end = (idx * multiplier) % n

    p, q = np.triu_indices(n, k=1)
    a, b = pts[p], pts[end[p]]
    c, d = pts[q], pts[end[q]]
    rv, sv = b - a, d - c
    denom = rv[:, 0] * sv[:, 1] - rv[:, 1] * sv[:, 0]
    qa = c - a

    ok = np.abs(denom) > 1e-12 * r * r
    dd = np.where(ok, denom, 1.0)
    t = (qa[:, 0] * sv[:, 1] - qa[:, 1] * sv[:, 0]) / dd
    u = (qa[:, 0] * rv[:, 1] - qa[:, 1] * rv[:, 0]) / dd

    shared = (p == end[q]) | (end[p] == q) | (end[p] == end[q])
    valid = ok & ~shared & (t >= 0) & (t <= 1) & (u >= 0) & (u <= 1)
    hits = a[valid] + t[valid, None] * rv[valid]
    if len(hits) == 0:
        return hits

    # Merge near-identical points (union-find over close pairs).
    parent = np.arange(len(hits))

    def find(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, j in cKDTree(hits).query_pairs(merge_tol * r):
        ri, rj = find(i), find(j)
        if ri != rj:
            parent[max(ri, rj)] = min(ri, rj)
    roots = np.array([find(i) for i in range(len(hits))])
    return hits[np.unique(roots)]


def half_nearest_radii(centres, obstacles):
    """Radius = half the distance to the nearest other centre or obstacle point.

    No two circles overlap; a circle only touches another when the two
    centres are each other's nearest neighbour.
    """
    allpts = np.vstack([centres, obstacles]) if len(obstacles) else centres
    dist, _ = cKDTree(allpts).query(centres, k=2)
    return dist[:, 1] / 2.0


def grow_radii(centres, r, boundary="wall", boundary_pts=None):
    """Grow all circles at the same rate; each stops when it touches another
    circle or the boundary.

    boundary:
      "wall"   - circles stay inside the disk of radius r (stop at the rim)
      "points" - boundary_pts are zero-size obstacles
      "none"   - only other circles stop growth (circles may leave the disk)

    The result never overlaps, and every circle touches at least one other
    circle or the boundary. Growing simultaneously treats symmetric circles
    alike, so the pattern's symmetry is kept.
    """
    centres = np.asarray(centres, dtype=float)
    m = len(centres)
    if m == 0:
        return np.zeros(0)
    if boundary not in BOUNDARY_MODES:
        raise ValueError(f"boundary must be one of {BOUNDARY_MODES}")

    wall = r - np.hypot(centres[:, 0], centres[:, 1])
    if boundary == "wall":
        limit = wall.copy()
    elif boundary == "points":
        limit = cKDTree(boundary_pts).query(centres)[0]
    else:
        limit = np.full(m, np.inf)

    if m == 1:
        return np.array([limit[0] if np.isfinite(limit[0]) else wall[0]])

    # Final radius r_i <= d_i (nearest-centre distance), so j can only block i
    # if d_ij <= d_i + d_j <= 2 max(d_i, d_j): searching a ball of 2 d_i around
    # every i finds each relevant pair from at least one side.
    tree = cKDTree(centres)
    nn = tree.query(centres, k=2)[0][:, 1]
    nbrs = [set() for _ in range(m)]
    for i, js in enumerate(tree.query_ball_point(centres, 2.0 * nn)):
        for j in js:
            if j != i and np.hypot(*(centres[i] - centres[j])) <= nn[i] + nn[j] + 1e-12:
                nbrs[i].add(j)
                nbrs[j].add(i)
    nbrs = [np.fromiter(s, dtype=int) for s in nbrs]
    dists = [np.hypot(*(centres[js] - centres[i]).T) for i, js in enumerate(nbrs)]

    radius = np.full(m, np.nan)
    frozen = np.zeros(m, dtype=bool)

    def stop_time(i):
        js, dj = nbrs[i], dists[i]
        # Touch time with a growing neighbour is d/2, with a stopped one d - r_j.
        t = np.where(frozen[js], dj - np.nan_to_num(radius[js]), dj / 2.0)
        return min(float(t.min()) if len(t) else math.inf, float(limit[i]))

    heap = [(stop_time(i), i) for i in range(m)]
    heapq.heapify(heap)
    eps = 1e-12 * r
    while heap:
        t, i = heapq.heappop(heap)
        if frozen[i]:
            continue
        # Neighbours that stopped since t was computed only push it later.
        t_now = stop_time(i)
        if t_now > t + eps:
            heapq.heappush(heap, (t_now, i))
            continue
        radius[i] = t_now
        frozen[i] = True
    return radius
