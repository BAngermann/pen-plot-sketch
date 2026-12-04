"""Every config/*.json preset must list every sketch parameter.

vsketch leaves parameters absent from a loaded config at their *current* GUI
value, so a preset missing a key only loads reproducibly after a fresh start.
Run with vsketch's Python: ``python tests/test_presets.py``.
"""
import glob, json, pathlib, sys
HERE = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE))
import vsketch
import sketch_colorswatch as m


def test_presets_complete_and_draw():
    params = {k: v.value for k, v in vars(m.ColorswatchSketch).items()
              if isinstance(v, vsketch.Param)}
    files = sorted(glob.glob(str(HERE / "config" / "*.json")))
    assert files
    for f in files:
        cfg = json.load(open(f))
        missing = [k for k in params if k not in cfg]
        unknown = [k for k in cfg if k not in params and k != "__seed__"]
        assert not missing, f"{pathlib.Path(f).name} is missing {missing}"
        assert not unknown, f"{pathlib.Path(f).name} has unknown keys {unknown}"
        s = m.ColorswatchSketch()
        for k in params:
            setattr(s, k, cfg[k])
        vsk = vsketch.Vsketch()
        if "__seed__" in cfg:
            vsk.random_seed = cfg["__seed__"]
        s.draw(vsk)
        assert vsk.document.layers, f"{pathlib.Path(f).name} drew nothing"


if __name__ == "__main__":
    test_presets_complete_and_draw(); print("ok")
