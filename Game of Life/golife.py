"""Game of Life on an unbounded plane, plus the cell/time -> voxel mapping.

The universe is a *sparse set of live cells* (no edges, no wrap-around), so it is
effectively infinite; the render window only selects which cells/generations
become voxels.  Pure Python (no vsketch), so it is testable headless.
"""
from __future__ import annotations

from collections import Counter
from typing import Dict, FrozenSet, Iterable, List, Set, Tuple

Cell = Tuple[int, int]
Cells = FrozenSet[Cell]

# Plain-text patterns: rows split by "/", 'O' (or '#', '1') = alive.
PATTERNS: Dict[str, str] = {
    "r_pentomino": ".OO/OO./.O.",
    "acorn": ".O...../...O.../OO..OOO",
    "diehard": "......O./OO....../.O...OOO",
    "glider": ".O./..O/OOO",
    "gosper_glider_gun": (
        "........................O.........../"
        "......................O.O.........../"
        "............OO......OO............OO/"
        "...........O...O....OO............OO/"
        "OO........O.....O...OO............../"
        "OO........O...O.OO....O.O........../"
        "..........O.....O.......O........../"
        "...........O...O.................../"
        "............OO......................"),
    "pentadecathlon": "..O....O../OO.OOOO.OO/..O....O..",
    "lwss": ".O..O/O..../O...O/OOOO.",
    # Smallest known period-8 c/2 orthogonal spaceship (31 cells, Jason Summers
    # 2002); moves 4 cells toward -x every 8 generations.
    "31P8H4V0": (".OOOOO...../.O....O..../.O........./..O....O.../....O....../"
                 ".....OO..O./...O..O...O/.O.......O./O.....O..O./O...OO...../"
                 "OOOO..OO..."),
}
PATTERN_NAMES = list(PATTERNS) + ["random", "custom"]


def parse_pattern(text: str) -> Cells:
    """Parse a '/'-separated (or multi-line) ASCII pattern, centred on (0, 0)."""
    rows = [r for r in text.replace("\n", "/").split("/") if r.strip()]
    live = [(x, y) for y, row in enumerate(rows) for x, ch in enumerate(row.strip())
            if ch in "O#1"]
    if not live:
        return frozenset()
    cx = (max(x for x, _ in live) + min(x for x, _ in live)) // 2
    cy = (max(y for _, y in live) + min(y for _, y in live)) // 2
    return frozenset((x - cx, y - cy) for x, y in live)


def random_soup(width: int, height: int, density: float, rand) -> Cells:
    """Random rectangle of cells centred on (0, 0).

    ``rand()`` returns a float in [0, 1) — pass vsketch's seeded ``vsk.random(1)``
    so the soup follows the GUI seed.
    """
    return frozenset((x - width // 2, y - height // 2)
                     for y in range(height) for x in range(width)
                     if rand() < density)


# rule name -> (birth counts, survival counts)
RULES = {"life": ({3}, {2, 3}),            # Conway  B3/S23
         "highlife": ({3, 6}, {2, 3})}     # HighLife B36/S23
RULE_NAMES = list(RULES)


def step(live: Cells, rule: str = "life") -> Cells:
    """One generation of ``rule`` (see :data:`RULES`) on the unbounded plane."""
    birth, survive = RULES[rule]
    counts: Counter = Counter()
    for x, y in live:
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                if dx or dy:
                    counts[(x + dx, y + dy)] += 1
    return frozenset(c for c, n in counts.items()
                     if (n in survive if c in live else n in birth))


_cache: Dict[Tuple[Cells, str], List[Cells]] = {}


def generations(initial: Cells, upto: int, rule: str = "life") -> List[Cells]:
    """Generations ``0..upto`` inclusive (cached and extended lazily).

    Once the universe is empty it stays empty, so the list is padded cheaply.
    """
    gens = _cache.setdefault((initial, rule), [initial])
    if len(_cache) > 4:                      # keep memory bounded
        for k in list(_cache)[:-4]:
            del _cache[k]
    while len(gens) <= upto:
        gens.append(step(gens[-1], rule) if gens[-1] else gens[-1])
    return gens


# Time axis -> the two cell axes (u, v), cyclic so handedness is preserved.
_CELL_AXES = {"z": ("x", "y"), "x": ("y", "z"), "y": ("z", "x")}
_AXIS_INDEX = {"x": 0, "y": 1, "z": 2}


def box_dims(width: int, height: int, duration: int, time_axis: str = "z",
             swap_cells: bool = False) -> Tuple[int, int, int]:
    """Extent ``(dx, dy, dz)`` in voxels of the full render window, i.e. where
    each of width / height / duration lands for this axis choice (the same
    mapping as :func:`build_voxels`, whether or not any cell is alive)."""
    u_ax, v_ax = _CELL_AXES[time_axis]
    if swap_cells:
        u_ax, v_ax = v_ax, u_ax
    d = [0, 0, 0]
    d[_AXIS_INDEX[u_ax]], d[_AXIS_INDEX[v_ax]], d[_AXIS_INDEX[time_axis]] = \
        width, height, duration
    return d[0], d[1], d[2]


def build_voxels(initial: Cells, *, cell_x: int, cell_y: int, width: int,
                 height: int, t_start: int, duration: int, time_axis: str = "z",
                 decreasing: bool = True, swap_cells: bool = False,
                 rule: str = "life") -> Dict[Tuple[int, int, int], int]:
    """Voxels for the render window ``[cell_x, cell_x+width) x [cell_y, ...) x
    generations [t_start, t_start+duration)``, each mapped to its **age**: the
    number of consecutive generations (counting the current one) the cell has
    been alive.  A newborn has age 1, a cell that survived one step age 2, and
    so on; a cell that dies and is later reborn starts again at 1.  Ages count
    from generation 0 (the initial cells are age 1 there), including for a
    window that starts later (``t_start``), so ages stay correct mid-run.  ``t_start`` may be negative: every generation
    before 0 is taken to be completely dead, so those slices are empty.

    ``decreasing`` -> generation ``t_start`` sits at the *high* end of the time
    axis and time runs toward lower coordinates (for ``z``: starts at the top,
    stacks downward).  The universe outside the window still evolves; it simply
    isn't rendered.
    """
    gens = generations(initial, t_start + duration - 1, rule)
    u_ax, v_ax = _CELL_AXES[time_axis]
    if swap_cells:
        u_ax, v_ax = v_ax, u_ax
    iu, iv, it = _AXIS_INDEX[u_ax], _AXIS_INDEX[v_ax], _AXIS_INDEX[time_axis]
    out: Dict[Tuple[int, int, int], int] = {}
    ages: Dict[Cell, int] = {}
    for g in range(t_start + duration):
        ages = {c: ages.get(c, 0) + 1 for c in gens[g]}   # dead last step -> 1
        if g < t_start:
            continue
        s = g - t_start
        w = duration - 1 - s if decreasing else s
        for cell in ages:
            u, v = cell[0] - cell_x, cell[1] - cell_y
            if 0 <= u < width and 0 <= v < height:
                p = [0, 0, 0]
                p[iu], p[iv], p[it] = u, v, w
                out[tuple(p)] = ages[cell]
    return out


def build_volume(initial: Cells, **kw) -> Set[Tuple[int, int, int]]:
    """Just the occupied voxels of :func:`build_voxels` (same arguments)."""
    return set(build_voxels(initial, **kw))
