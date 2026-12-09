"""colorcal + penfill.tone tests.  pytest-style; also runnable directly with
vsketch's Python (no pytest in that venv):

    ~/.local/pipx/venvs/vsketch/bin/python colorcal/tests/test_colorcal.py
"""
import pathlib
import shutil
import sys
import tempfile

import numpy as np

REPO = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO))

from colorcal.chart import build_chart                                   # noqa: E402
from colorcal.colorspace import (delta_e2000, hex_to_lab, hex_to_linear,  # noqa: E402
                                 lab_to_linear, linear_to_lab)
from colorcal.model import fit_set, fit_single, predict_lab              # noqa: E402
from colorcal.scan import line_width, register, measure                  # noqa: E402
from colorcal.separate import separate                                   # noqa: E402
from colorcal.synth import render_scan                                   # noqa: E402
from penfill import rect_polygon                                         # noqa: E402
from penfill.tone import TONE_METHODS, ed_decide, laid_coverage, render_tone  # noqa: E402

CMY = "C=#00a0e0\nM=#e0207a\nY=#f5e000"


def _scan(chart, width, dpi=600, **kw):
    inks = {i: (hex_to_linear(p.color), width) for i, p in enumerate(chart.pens)}
    img = np.asarray(render_scan(chart, inks, dpi=dpi, rotate_deg=0.6, **kw)).astype(np.float32) / 255
    reg = register(img, chart, dpi)
    m = measure(img, chart, reg)
    m["chart"] = chart.summary()
    return img, reg, m


# ── colour space ────────────────────────────────────────────────────────────

def test_lab_roundtrip():
    rgb = np.random.default_rng(0).random((50, 3))
    assert np.allclose(lab_to_linear(linear_to_lab(rgb)), rgb, atol=1e-9)
    assert np.allclose(linear_to_lab(np.ones(3)), [100, 0, 0], atol=1e-9)


def test_ciede2000_sharma():
    pairs = [((50.0, 2.6772, -79.7751), (50.0, 0.0, -82.7485), 2.0425),
             ((50.0, 0.0, 0.0), (50.0, -1.0, 2.0), 2.3669),
             ((50.0, 2.5, 0.0), (73.0, 25.0, -18.0), 27.1492),
             ((60.2574, -34.0099, 36.2677), (60.4626, -34.1751, 39.4387), 1.2644)]
    for a, b, de in pairs:
        assert abs(float(delta_e2000(a, b)) - de) < 1e-4, (a, b)


# ── tone methods ────────────────────────────────────────────────────────────

def test_tone_coverage():
    poly, inner = rect_polygon(0, 0, 24, 24), rect_polygon(3, 3, 18, 18)
    w = 0.4
    for method in TONE_METHODS:
        for c in (0.1, 0.3, 0.6):
            g = render_tone(poly, method, c, dict(width=w, angle=15, ed_kernel="fs"), 2)
            got = laid_coverage(g, w, inner)
            tol = 0.05 if method == "squiggle" else 0.03 * max(1, c / 0.3)
            assert abs(got - c) < tol, (method, c, got)


def test_ed_1d_keeps_error_on_its_line():
    rng = np.random.default_rng(1)
    v = rng.random((6, 80))
    a = ed_decide(v, "1d", serpentine=True)
    v2 = v.copy()
    v2[0] = 1 - v2[0]                       # change line 0 only
    b = ed_decide(v2, "1d", serpentine=True)
    assert (a[1:] == b[1:]).all()           # other lines unaffected
    for i in range(6):
        assert abs(a[i].sum() - v[i].sum()) <= 1.0
    f = ed_decide(v2, "fs", serpentine=True)
    assert abs(f.mean() - v2.mean()) < 0.02


def test_ed_min_dash_preserves_mean():
    v = np.full((10, 200), 0.15)
    out = ed_decide(v, "fs", min_cells=3)
    runs = []
    for row in out:
        n = 0
        for x in list(row) + [False]:
            if x:
                n += 1
            elif n:
                runs.append(n)
                n = 0
    assert min(runs) >= 3
    assert abs(out.mean() - 0.15) < 0.02


def test_ed_min_dash_percentile_and_vary_pitch():
    from penfill.tone import ed_pitch_for
    poly, inner = rect_polygon(0, 0, 30, 30), rect_polygon(3, 3, 24, 24)
    w, min_dash, pct = 0.4, 1.2, 10
    for vary in (False, True):
        prm = dict(width=w, angle=0, ed_kernel="1d", min_dash=min_dash,
                   min_dash_pct=pct, ed_vary_pitch=vary)
        for c in (0.05, 0.15, 0.3, 0.6):
            g = render_tone(poly, "ed_dash", c, prm, 2)
            lengths = np.array([np.hypot(q[2][1][0] - q[2][0][0], q[2][1][1] - q[2][0][1])
                                + np.pi * w / 4 for q in g])      # = run length in cells
            assert (lengths < min_dash - 1e-6).mean() <= pct / 100 + 0.02, (vary, c)
            assert abs(laid_coverage(g, w, inner) - c) < 0.02 * max(1, c / 0.3), (vary, c)
        if vary:
            assert ed_pitch_for(0.05, prm) > ed_pitch_for(0.6, prm) >= w


def test_cmyk_chart():
    from collections import Counter
    ch = build_chart(dict(mode="cmyk", pens="C=#00a0e0\nM=#e0207a\nY=#f5e000\nK=#202020"))
    kinds = Counter(p.kind for p in ch.patches)
    assert kinds["primary"] == 15 and kinds["grey"] == 36 and kinds["neutral"] == 9
    assert kinds["rich_black"] == 5 and ch.n_pages == 1
    try:
        build_chart(dict(mode="cmyk", pens=CMY))
        raise AssertionError("3 pens accepted in cmyk mode")
    except ValueError:
        pass


# ── scan reading ────────────────────────────────────────────────────────────

def test_line_width_fwhm():
    ch = build_chart(dict(mode="single", pens="A=#2040c0\nB=#f0d020", pen_width=0.4))
    for true_w in (0.3, 0.55):
        _, _, m = _scan(ch, true_w, dpi=1200, noise=0.002)
        for rec in m["patches"]:
            if rec["kind"] == "width_lines":
                assert abs(rec["width_mm"] - true_w) < 0.02, (true_w, rec["width_mm"])


def test_single_end_to_end():
    ch = build_chart(dict(mode="single", pens="Red=#f40f18\nBlue=#2040c0\nYellow=#f0d020",
                          pen_width=0.4, method="ed_dash"))
    _, reg, m = _scan(ch, 0.48)
    assert reg.max_mm < 0.05
    res = fit_single(m, ch)
    for i, pen in enumerate(ch.pens):
        r = res[pen.name]
        assert float(delta_e2000(r["lab"], hex_to_lab(pen.color))) < 2
        assert abs(r["width_mm"] - 0.48) / 0.48 < 0.05
        # c=5 % at a 1.2x wider pen: effective coverage ≈ 6 %
        assert abs(r["tone"]["lut_a"][1] - 0.05 * 0.48 / 0.4) < 0.01


def test_overprint_fit_and_separation():
    ch = build_chart(dict(mode="overprint", pens=CMY, pen_width=0.4, angles="15,75,45"))
    _, _, m = _scan(ch, 0.45, dpi=400)
    model = fit_set(m, ch)
    assert model["stats"]["fit"]["mean"] < 1.0
    # near-touching lines (sub-pixel gaps) dominate the tail; see README
    assert model["stats"]["validation"]["mean"] < 1.0
    assert model["stats"]["validation"]["p95"] < 4.0
    rng = np.random.default_rng(3)
    for _ in range(8):
        c = rng.uniform(0.1, 0.8, 3)
        r = separate(predict_lab(model, c[None])[0], model, ink_weight=0.0)
        assert r["de76"] < 0.5
        assert np.abs(r["c"] - c).max() < 0.03, (c, r["c"])


# ── pen files ───────────────────────────────────────────────────────────────

def test_update_pens_roundtrip():
    import vpype
    from colorcal.pens_io import load_calibration, update_pens
    from penfill.pens import load_pens

    with tempfile.TemporaryDirectory() as d:
        d = pathlib.Path(d)
        shutil.copy(REPO / "pens" / "Emott.toml", d / "Emott.toml")
        before = load_pens(d)
        res = {"Iris Purple 49": {"hex": "#7a5099", "lab": [40, 30, -30], "width_mm": 0.46,
                                  "width_spread": 0.01, "tone": {"n": 1.3}},
               "Brand New Ink": {"hex": "#123456", "lab": [20, 0, -20], "width_mm": 0.5}}
        update_pens(res, d / "Emott.toml", chart_id="abc", method="hatch")
        after = load_pens(d)
        assert after["Iris Purple 49"] == "#7a5099"
        assert after["Brand New Ink"] == "#123456"
        assert len(after) == len(before) + 1
        side = load_calibration(d)
        assert side["Iris Purple 49"]["nominal_color"] == before["Iris Purple 49"]
        assert side["Iris Purple 49"]["tone"]["hatch"]["n"] == 1.3
        vpype.config_manager.load_config_file(str(d / "Emott.toml"))
        layers = vpype.config_manager.config["pen_config"]["Emott"]["layers"]
        assert layers[0]["pen_width"] == "0.46mm" and layers[-1]["name"] == "Brand New Ink"
        # a new config file for inks
        update_pens(res, d / "Diamine.toml", new_config=True)
        assert "Brand New Ink" in load_pens(d)


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_") and callable(fn):
            fn()
            print("ok", name)
