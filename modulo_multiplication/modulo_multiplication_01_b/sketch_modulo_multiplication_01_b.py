import vsketch
import vpype as vp
import math

class ModuloMultiplication01Sketch(vsketch.SketchClass):
    r = vsketch.Param(1.0)
    page_margin_x = vsketch.Param(1.5, min_value=0,decimals = 2)
    page_margin_y = vsketch.Param(1.5, min_value=0,decimals = 2)
    plot_margin_x = vsketch.Param(.7, min_value=0,decimals = 2)
    plot_margin_y = vsketch.Param(.7, min_value=0,decimals = 2)
    n_min = vsketch.Param(2, min_value=2)
    n_max = vsketch.Param(8, min_value=2)
    multiplier_min = vsketch.Param(0, min_value=0)
    multiplier_max = vsketch.Param(-1)   # -1 = use n for each row
    # Shift the multiplier window as n grows: added per increment of n (0 = off).
    multiplier_min_step = vsketch.Param(0)
    multiplier_max_step = vsketch.Param(0)
    # Apply the step on all rows, or only on rows with even / odd n.
    multiplier_step_parity = vsketch.Param("all", choices=["all", "even", "odd"])
    # Shift each row right so columns align by multiplier value (staircase gap on
    # the left) instead of every row starting at the page edge.
    align_by_multiplier = vsketch.Param(False)
    show_text = vsketch.Param(True)
    text_scale = vsketch.Param(0.2, min_value=0.01)
    page_size = vsketch.Param("a4")
    landscape = vsketch.Param(False)
    show_guides = vsketch.Param(False)
    hex_grid = vsketch.Param(False)
    hex_shift_right = vsketch.Param(True)
    # Hex grid only: give the offset rows one circle fewer (n, n-1, n, ...), so
    # they nest between their neighbours instead of sticking out on one side.
    # Drops the last multiplier when shifting right, the first when shifting left.
    hex_alternate_count = vsketch.Param(False)
    # Fill the gaps between three neighbouring circles (hex grid) with concentric
    # arcs around each centre that grow until they meet the neighbours' arcs.
    fill_hex_gaps = vsketch.Param(False)
    gap_arc_step = vsketch.Param(0.03, min_value=0.001, decimals=3)  # radius increment
    # Also arc the exposed (boundary) sides of edge circles, to match the outline
    # weight of the filled interior.
    fill_boundary = vsketch.Param(True)
    # Outer shape of the boundary fill: "rings" hug the edge circles (out to the
    # lattice circumradius); "rectangle" keeps growing the rings until they fill
    # the bounding box of all circles plus plot_margin_x / plot_margin_y on
    # each side.
    boundary_shape = vsketch.Param("rings", choices=["rings", "rectangle"])
    # Draw the outline of that rectangle (works with or without the fill).
    draw_boundary_rect = vsketch.Param(False)

    def _step_offset(self, n):
        """How many steps to apply at row n, honouring the parity restriction."""
        if self.multiplier_step_parity == "all":
            return n - self.n_min
        parity = 0 if self.multiplier_step_parity == "even" else 1
        return sum(1 for m in range(self.n_min + 1, n + 1) if m % 2 == parity)

    def _mul_range(self, n):
        offset = self._step_offset(n)
        m_min = self.multiplier_min + self.multiplier_min_step * offset
        if self.multiplier_max >= 0:
            stop = self.multiplier_max + self.multiplier_max_step * offset + 1
        else:
            stop = n + 1   # auto: use n
        return range(m_min, stop)

    # ── Hex-gap fill ───────────────────────────────────────────────────────────

    def _neighbors(self, centers, col_step, diag):
        """Indices of lattice neighbours: circles one column step apart in the
        same row, or one diagonal step apart in adjacent rows."""
        tol = 1e-3 * max(col_step, diag)
        n = len(centers)
        neigh = [[] for _ in range(n)]
        for i in range(n):
            xi, yi = centers[i]
            for k in range(i + 1, n):
                d = math.hypot(xi - centers[k][0], yi - centers[k][1])
                if abs(d - col_step) <= tol or abs(d - diag) <= tol:
                    neigh[i].append(k)
                    neigh[k].append(i)
        return neigh

    def _warn_fill_conflicts(self):
        """Print a warning for each setting that stops fill_hex_gaps from
        working."""
        if not self.hex_grid:
            print("WARNING: fill_hex_gaps has no effect unless hex_grid is enabled.")
            return
        if self.gap_arc_step <= 0:
            print("WARNING: fill_hex_gaps has no effect when gap_arc_step <= 0.")

    @staticmethod
    def _circumradius(a, b, c):
        la = math.hypot(b[0] - c[0], b[1] - c[1])
        lb = math.hypot(a[0] - c[0], a[1] - c[1])
        lc = math.hypot(a[0] - b[0], a[1] - b[1])
        area2 = abs((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]))
        return la * lb * lc / (2 * area2) if area2 > 1e-12 else 0.0

    def _fill_hex_gaps(self, vsk, centers, col_step, row_step):
        """Fill the gaps between neighbouring circles with concentric arcs.

        Around each circle the neighbour directions split the full turn into
        sectors.  A sector whose two bounding neighbours are also neighbours of
        each other is a gap triangle: its rings grow until they meet the equal
        rings of the other two circles (on the perpendicular bisectors), so the
        three ring families close at the triangle's circumcentre.  With zero
        plot margins the circles touch and this is the curvilinear-triangle
        fill; with margins the rings also cover the straight gaps between
        circles.

        Any other sector is open (on the grid boundary) and only filled when
        ``fill_boundary`` is set: its rings run up to the lattice circumradius
        and stop at the neighbouring circle's outline (grown by the margin) or
        at the neighbour's equal ring, whichever comes later, so the arcs
        shrink as the radius grows.  With ``boundary_shape == "rectangle"``
        they instead grow until they meet the equal ring of any other circle
        or leave the rectangle (bounding box of the circles plus the plot
        margins), so the boundary cells tile that rectangle.

        Returns the number of gap triangles found.
        """
        r, step = self.r, self.gap_arc_step
        if len(centers) < 2 or step <= 0:
            return 0
        diag = math.hypot(col_step / 2, row_step)
        neigh = self._neighbors(centers, col_step, diag)
        # Circumradius of the lattice triangle (base col_step, legs diag).
        cell_rc = diag * diag / (2 * row_step) if row_step > 0 else col_step
        vsk.stroke(2)            # same layer as the circles
        rect = None
        if self.fill_boundary and self.boundary_shape == "rectangle":
            rect = self._boundary_rect(centers)
        tri_sectors = 0
        for i, (cx, cy) in enumerate(centers):
            if not neigh[i]:
                if rect is not None:            # isolated circle: whole turn open
                    self._voronoi_rect_arcs(vsk, centers, i, 0.0, 2 * math.pi, rect)
                continue
            nbrs = sorted(
                (math.atan2(centers[k][1] - cy, centers[k][0] - cx), k)
                for k in neigh[i]
            )
            m = len(nbrs)
            for a in range(m):
                phi1, j = nbrs[a]
                phi2, k = nbrs[(a + 1) % m]
                if a + 1 == m:
                    phi2 += 2 * math.pi
                d1 = math.hypot(centers[j][0] - cx, centers[j][1] - cy)
                d2 = math.hypot(centers[k][0] - cx, centers[k][1] - cy)
                tri = j != k and k in neigh[j] and phi2 - phi1 < math.pi
                if tri:
                    tri_sectors += 1
                    cap = self._circumradius(centers[i], centers[j], centers[k]) + step
                elif rect is not None:
                    self._voronoi_rect_arcs(vsk, centers, i, phi1, phi2, rect)
                    continue
                elif self.fill_boundary:
                    cap = cell_rc
                else:
                    continue
                self._sector_arcs(vsk, cx, cy, phi1, d1, phi2, d2, tri, cap)
        return tri_sectors // 3

    def _sector_arcs(self, vsk, cx, cy, phi1, d1, phi2, d2, tri, cap):
        """Concentric arcs around (cx, cy) between directions phi1 and phi2,
        clipped against the neighbours at distances d1 and d2."""
        r, step = self.r, self.gap_arc_step

        def angle(c):
            return math.acos(max(-1.0, c)) if c < 1.0 else 0.0

        def clip(d, radius):
            # Ring meets the neighbour's equal ring (perpendicular bisector).
            bisector = angle(d / (2 * radius))
            if tri:
                return bisector
            # Boundary: ring meets the neighbour's outline grown by the margin
            # (radius d - r; just the outline when the circles touch).  Taking
            # the smaller angle keeps the zero-margin look while stopping
            # neighbouring boundary rings from crossing in the margin strip.
            ro = d - r
            outline = angle((radius * radius + d * d - ro * ro) / (2 * radius * d))
            return min(bisector, outline)

        radius = r + step
        while radius <= cap + 1e-9:
            a0 = phi1 + clip(d1, radius)
            a1 = phi2 - clip(d2, radius)
            if a1 - a0 > 1e-3:
                self._draw_arc(vsk, cx, cy, radius, a0, a1)
            elif tri and 2 * radius > max(d1, d2):
                break                               # arc has collapsed
            radius += step

    def _boundary_rect(self, centers):
        """(x0, y0, x1, y1): bounding box of all circles plus the plot margins."""
        r = self.r
        return (
            min(x for x, _ in centers) - r - self.plot_margin_x,
            min(y for _, y in centers) - r - self.plot_margin_y,
            max(x for x, _ in centers) + r + self.plot_margin_x,
            max(y for _, y in centers) + r + self.plot_margin_y,
        )

    def _voronoi_rect_arcs(self, vsk, centers, i, phi1, phi2, rect):
        """Concentric arcs around centre i between directions phi1 and phi2,
        kept to the part of circle i's Voronoi cell inside ``rect``: each ring
        stops where it meets the equal ring of any other circle, or at the
        rectangle edge.  The clipped cell is convex and contains the centre,
        so the arcs only shrink as the radius grows; stop when they vanish."""
        r, step = self.r, self.gap_arc_step
        cx, cy = centers[i]
        x0, y0, x1, y1 = rect
        others = [
            (math.atan2(oy - cy, ox - cx), math.hypot(ox - cx, oy - cy))
            for k, (ox, oy) in enumerate(centers) if k != i
        ]
        twopi = 2 * math.pi
        radius = r + step
        while True:
            excluded = []                       # (centre angle, half-width)
            for phi, d in others:
                if d < 2 * radius:              # nearer to that circle
                    excluded.append((phi, math.acos(d / (2 * radius))))
            # Rectangle sides: (outward direction, distance to the side).
            for phi, dist in ((0.0, x1 - cx), (math.pi, cx - x0),
                              (math.pi / 2, y1 - cy), (-math.pi / 2, cy - y0)):
                if dist < radius:
                    excluded.append((phi, math.acos(max(-1.0, dist / radius))))
            intervals = []
            for phi, h in excluded:
                c = phi1 + (phi - phi1) % twopi     # into [phi1, phi1 + 2pi)
                for shift in (-twopi, 0.0, twopi):
                    lo, hi = c + shift - h, c + shift + h
                    if hi > phi1 and lo < phi2:
                        intervals.append((max(lo, phi1), min(hi, phi2)))
            intervals.sort()
            drew = False
            pos = phi1
            for lo, hi in intervals + [(phi2, phi2)]:
                if lo - pos > 1e-3:
                    self._draw_arc(vsk, cx, cy, radius, pos, lo)
                    drew = True
                pos = max(pos, hi)
            if not drew:
                break
            radius += step

    def _draw_arc(self, vsk, cx, cy, radius, a0, a1):
        span = a1 - a0
        steps = max(2, int(abs(span) * radius / 0.03))   # ~0.3 mm segments
        xs, ys = [], []
        for t in range(steps + 1):
            ang = a0 + span * t / steps
            xs.append(cx + radius * math.cos(ang))
            ys.append(cy + radius * math.sin(ang))
        vsk.polygon(xs, ys, close=False)

    def draw(self, vsk: vsketch.Vsketch) -> None:
        vsk.size(self.page_size, landscape=self.landscape, center=False)
        vsk.scale("cm")

        if self.show_guides:
            px_per_cm = vp.convert_length("1cm")
            pw = vsk.width / px_per_cm
            ph = vsk.height / px_per_cm
            if pw > ph:
                vsk.line(pw / 2, 0, pw / 2, ph)
            elif ph > pw:
                vsk.line(0, ph / 2, pw, ph / 2)
            else:
                vsk.line(pw / 2, 0, pw / 2, ph)
                vsk.line(0, ph / 2, pw, ph / 2)

        twopi = 6.28318530718
        text_gap = 3 * self.text_scale if self.show_text else 0
        vsk.translate(self.page_margin_x, self.page_margin_y)

        col_step = self.plot_margin_x + 2 * self.r
        if self.hex_grid:
            row_step = self.plot_margin_y + math.sqrt(3) * self.r
        else:
            row_step = self.plot_margin_y + 2 * self.r
        hex_half = col_step / 2 if self.hex_shift_right else -col_step / 2

        if self.show_text:
            vsk.pushMatrix()
            vsk.translate(0, text_gap)
            for n in range(self.n_min, self.n_max + 1):
                vsk.text(text=f'n={n}', x=-self.r, y=self.r, size=self.text_scale, mode="transform", font="futural")
                vsk.translate(0, row_step)
            vsk.popMatrix()

            # Column labels assume one multiplier per column, which no longer holds
            # once the multiplier window shifts per row.
            shifting = self.multiplier_min_step != 0 or self.multiplier_max_step != 0
            if not self.hex_grid and not shifting:
                col_stop = self.multiplier_max + 1 if self.multiplier_max >= 0 else self.n_max + 1
                vsk.pushMatrix()
                vsk.translate(text_gap, 0)
                for m in range(self.multiplier_min, col_stop):
                    vsk.text(text=f'{m}', x=self.r, y=self.r, size=self.text_scale, mode="transform", font="futural", align="center")
                    vsk.translate(col_step, 0)
                vsk.popMatrix()

        vsk.translate(text_gap, text_gap)
        vsk.translate(self.r, self.r)

        centers = []
        vsk.pushMatrix()
        for row_idx, n in enumerate(range(self.n_min, self.n_max + 1)):
            mul_range = self._mul_range(n)
            # Offset rows of an alternating hex grid lose the protruding circle.
            drop_first = False
            if self.hex_grid and self.hex_alternate_count and row_idx % 2 == 1:
                if self.hex_shift_right:
                    mul_range = mul_range[:-1]
                else:
                    mul_range = mul_range[1:]
                    drop_first = len(mul_range) > 0

            mul_tabs = []
            for multiplier in mul_range:
                mul_tabs.append(frozenset([frozenset([i, (i * multiplier) % n]) for i in range(0, n)]))

            equal_pairs = []
            for i in range(len(mul_tabs)):
                for j in range(i + 1, len(mul_tabs)):
                    if mul_tabs[i] == mul_tabs[j]:
                        equal_pairs.append(set([i, j]))
            print(f'n={n}: {len(mul_range)} multipliers, {len(equal_pairs)} redundant pairs')

            x_offset = hex_half if (self.hex_grid and row_idx % 2 == 1) else 0
            if self.align_by_multiplier:
                # Place the first circle at its multiplier's column (m_min - base).
                x_offset += self.multiplier_min_step * self._step_offset(n) * col_step
            if drop_first:
                x_offset += col_step   # keep remaining circles in place
            cy = row_idx * row_step

            vsk.pushMatrix()
            vsk.translate(x_offset, 0)
            for j, multiplier in enumerate(mul_range):
                centers.append((x_offset + j * col_step, cy))
                vsk.stroke(1)
                tpn = twopi / n
                for i in range(0, n):
                    vsk.line(
                        -self.r * math.cos(i * tpn),
                         self.r * math.sin(i * tpn),
                        -self.r * math.cos(((i * multiplier) % n) * tpn),
                         self.r * math.sin(((i * multiplier) % n) * tpn),
                    )
                vsk.stroke(2)
                vsk.circle(0, 0, 2 * self.r)
                vsk.translate(col_step, 0)
            vsk.popMatrix()
            vsk.translate(0, row_step)
        vsk.popMatrix()

        if self.fill_hex_gaps:
            self._warn_fill_conflicts()
        if self.fill_hex_gaps and self.hex_grid:
            n_gaps = self._fill_hex_gaps(vsk, centers, col_step, row_step)
            if n_gaps == 0:
                print("WARNING: fill_hex_gaps found no triangle of neighbouring "
                      "circles, so no gaps were filled (e.g. too few circles, or "
                      "align_by_multiplier broke the hex lattice).")

        if self.draw_boundary_rect and centers:
            x0, y0, x1, y1 = self._boundary_rect(centers)
            vsk.stroke(2)
            vsk.rect(x0, y0, x1 - x0, y1 - y0)

        vsk.vpype("color --layer 2 black")

    def finalize(self, vsk: vsketch.Vsketch) -> None:
        vsk.vpype("linemerge linesimplify reloop linesort")


if __name__ == "__main__":
    ModuloMultiplication01Sketch.display()
