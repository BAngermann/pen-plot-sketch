"""Headless checks: python tests/test_life.py"""
import pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import golife


def test_blinker_and_glider():
    blinker = frozenset({(-1, 0), (0, 0), (1, 0)})
    assert golife.step(golife.step(blinker)) == blinker
    assert golife.step(blinker) == frozenset({(0, -1), (0, 0), (0, 1)})
    g = golife.parse_pattern(golife.PATTERNS["glider"])
    g4 = golife.generations(g, 4)[4]
    assert g4 == frozenset((x + 1, y + 1) for x, y in g)   # glider moves (1,1)/4 gens


def test_volume_direction_and_window():
    blinker = frozenset({(-1, 0), (0, 0), (1, 0)})
    kw = dict(cell_x=-2, cell_y=-2, width=5, height=5, t_start=0, duration=3)
    down = golife.build_volume(blinker, **kw)                       # z, decreasing
    assert {p[2] for p in down} == {0, 1, 2}
    lone = frozenset({(0, 0)})                                      # dies after gen 0
    assert golife.build_volume(lone, **kw) == {(2, 2, 2)}           # gen0 at top
    assert golife.build_volume(lone, decreasing=False, **kw) == {(2, 2, 0)}
    # window clips but the universe is still evolving outside it
    small = golife.build_volume(blinker, cell_x=0, cell_y=0, width=1, height=1,
                                t_start=1, duration=1)
    assert small == {(0, 0, 0)}
    ax = golife.build_volume(blinker, time_axis="x", **kw)
    assert {p[0] for p in ax} == {0, 1, 2}


def test_31p8h4v0_spaceship():
    c = golife.parse_pattern(golife.PATTERNS["31P8H4V0"])
    assert len(c) == 31
    g = golife.generations(c, 8)
    assert g[8] == frozenset((x - 4, y) for x, y in c)       # c/2, toward -x


def test_ages():
    blinker = frozenset({(-1, 0), (0, 0), (1, 0)})
    kw = dict(cell_x=-2, cell_y=-2, width=5, height=5, t_start=0, duration=4,
              decreasing=False)
    v = golife.build_voxels(blinker, **kw)       # z = generation
    # Gen 0: everything is age 1.  Centre cell lives throughout: ages 1,2,3,4.
    assert [v[(2, 2, z)] for z in range(4)] == [1, 2, 3, 4]
    # An end cell of the horizontal phase dies in gen 1 and is reborn in gen 2.
    assert v[(1, 2, 0)] == 1 and (1, 2, 1) not in v and v[(1, 2, 2)] == 1
    assert v[(2, 1, 1)] == 1 and v[(2, 1, 3)] == 1
    # A window starting mid-run still reports true ages.
    late = golife.build_voxels(blinker, cell_x=-2, cell_y=-2, width=5, height=5,
                               t_start=3, duration=1)
    assert late[(2, 2, 0)] == 4
    assert golife.build_volume(blinker, **kw) == set(v)


def test_highlife():
    # 6 live neighbours around (0,0): born in highlife, not in life
    ring = frozenset({(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1)})
    assert (0, 0) in golife.step(ring, "highlife")
    assert (0, 0) not in golife.step(ring, "life")


if __name__ == "__main__":
    test_blinker_and_glider(); test_volume_direction_and_window(); test_ages(); test_highlife(); test_31p8h4v0_spaceship(); print("ok")
