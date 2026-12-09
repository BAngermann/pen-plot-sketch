"""Checks for circle_geometry: no overlap, every grown circle is blocked,
and the pattern's symmetry survives.

Run from modulo_multiplication_02/ with the vsketch Python (needs numpy, scipy):
    ~/.local/pipx/venvs/vsketch/bin/python -m unittest discover tests
"""
import math
import pathlib
import sys
import unittest

import numpy as np
from scipy.spatial import cKDTree

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
from circle_geometry import (boundary_points, chord_intersections, grow_radii,
                             half_nearest_radii)

R = 4.0
CASES = [(10, 8), (24, 5), (40, 9), (96, 41), (160, 17)]
TOL = 1e-9


def pair_gaps(c, rad):
    """d_ij - r_i - r_j for all pairs (negative = overlap)."""
    d = np.hypot(*(c[:, None, :] - c[None, :, :]).transpose(2, 0, 1))
    gap = d - rad[:, None] - rad[None, :]
    np.fill_diagonal(gap, np.inf)
    return gap


def assert_same_radii_under(test, c, rad, transform):
    """Mapping the centres by `transform` must give the same radii."""
    moved = transform(c)
    dist, idx = cKDTree(c).query(moved)
    test.assertLess(dist.max(), 1e-7)
    np.testing.assert_allclose(rad[idx], rad, atol=1e-7)


class TestIntersections(unittest.TestCase):
    def test_distinct(self):
        for n, m in CASES:
            c = chord_intersections(n, m, R)
            d, _ = cKDTree(c).query(c, k=2)
            self.assertGreater(d[:, 1].min(), 1e-8, (n, m))

    def test_inside_disk(self):
        for n, m in CASES:
            c = chord_intersections(n, m, R)
            self.assertLess(np.hypot(c[:, 0], c[:, 1]).max(), R)


class TestHalfNearest(unittest.TestCase):
    def test_no_overlap(self):
        for n, m in CASES:
            c = chord_intersections(n, m, R)
            rad = half_nearest_radii(c, boundary_points(n, R))
            self.assertGreaterEqual(pair_gaps(c, rad).min(), -TOL, (n, m))


class TestGrow(unittest.TestCase):
    def check_blocked(self, c, rad, boundary, n):
        gaps = pair_gaps(c, rad)
        touches_circle = gaps.min(axis=1) < TOL
        if boundary == "wall":
            touches_edge = np.abs(R - np.hypot(c[:, 0], c[:, 1]) - rad) < TOL
        elif boundary == "points":
            touches_edge = np.abs(cKDTree(boundary_points(n, R)).query(c)[0] - rad) < TOL
        else:
            touches_edge = np.zeros(len(c), dtype=bool)
        self.assertTrue(np.all(touches_circle | touches_edge))
        return touches_circle

    def test_no_overlap_and_blocked(self):
        for boundary in ["wall", "points", "none"]:
            for n, m in CASES:
                with self.subTest(boundary=boundary, n=n, m=m):
                    c = chord_intersections(n, m, R)
                    rad = grow_radii(c, R, boundary, boundary_points(n, R))
                    self.assertGreaterEqual(pair_gaps(c, rad).min(), -TOL)
                    touching = self.check_blocked(c, rad, boundary, n)
                    if boundary == "none":
                        self.assertTrue(touching.all())

    def test_wall_keeps_circles_inside(self):
        for n, m in CASES:
            c = chord_intersections(n, m, R)
            rad = grow_radii(c, R, "wall")
            self.assertLessEqual((np.hypot(c[:, 0], c[:, 1]) + rad).max(), R + TOL)

    def test_never_smaller_than_half_nearest(self):
        for n, m in CASES:
            c = chord_intersections(n, m, R)
            half = half_nearest_radii(c, np.empty((0, 2)))
            rad = grow_radii(c, R, "none")
            self.assertTrue(np.all(rad >= half - TOL), (n, m))

    def test_mirror_symmetry(self):
        # Point -i joins -m*i, so mirroring top to bottom maps chords to chords.
        for n, m in CASES:
            c = chord_intersections(n, m, R)
            rad = grow_radii(c, R, "wall")
            assert_same_radii_under(self, c, rad, lambda p: p * [1.0, -1.0])

    def test_rotational_symmetry(self):
        # Rotating by k steps maps chords to chords when k*(m-1) = 0 mod n.
        n, m = 160, 17
        k = next(k for k in range(1, n) if (k * (m - 1)) % n == 0)
        a = 2 * math.pi * k / n
        rot = np.array([[math.cos(a), -math.sin(a)], [math.sin(a), math.cos(a)]])
        c = chord_intersections(n, m, R)
        rad = grow_radii(c, R, "wall")
        assert_same_radii_under(self, c, rad, lambda p: p @ rot.T)

    def test_single_circle(self):
        rad = grow_radii(np.array([[1.0, 0.0]]), R, "none")
        self.assertAlmostEqual(rad[0], R - 1.0)


if __name__ == "__main__":
    unittest.main()
