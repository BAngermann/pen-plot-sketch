"""Every preset of every ColorSwatch sketch must list every parameter of that
sketch, draw, and be readable by colorcal (``chart_params``).

vsketch leaves parameters absent from a loaded config at their *current* GUI
value, so a preset missing a key only loads reproducibly after a fresh start.
Run with vsketch's Python: ``python ColorSwatch/tests/test_presets.py``.
"""
import glob, importlib, json, pathlib, sys
HERE = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))
import vsketch
from colorcal.chart import build_chart

SKETCHES = {"single": "SwatchSingleSketch", "overprint": "SwatchOverprintSketch",
            "cmyk": "SwatchCmykSketch"}


def test_presets_complete_and_draw():
    for mode, cls_name in SKETCHES.items():
        cls = getattr(importlib.import_module(f"{mode}.sketch_swatch_{mode}"), cls_name)
        params = {k: v.value for k, v in cls.get_params().items()}
        files = sorted(glob.glob(str(HERE / mode / "config" / "*.json")))
        assert files, f"{mode} has no presets"
        for f in files:
            name = f"{mode}/{pathlib.Path(f).name}"
            cfg = json.load(open(f))
            missing = [k for k in params if k not in cfg]
            unknown = [k for k in cfg if k not in params and k != "__seed__"]
            assert not missing, f"{name} is missing {missing}"
            assert not unknown, f"{name} has unknown keys {unknown}"
            assert build_chart(cfg).params["mode"] == mode, name
            s = cls()
            for k in params:
                setattr(s, k, cfg[k])
            vsk = vsketch.Vsketch()
            s.draw(vsk)
            assert vsk.document.layers, f"{name} drew nothing"


if __name__ == "__main__":
    test_presets_complete_and_draw(); print("ok")
