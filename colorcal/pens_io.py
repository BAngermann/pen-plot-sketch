"""Read/write pen definitions (vpype TOML) and calibration sidecars.

* ``pens/<config>.toml`` stays a plain vpype pen config (``layer_id``,
  ``name``, ``color``, ``pen_width``) so ``vpype pens`` keeps working; the
  measured colour and width are written into it.
* ``pens/calibration/<config>.json`` holds everything else per pen: measured
  Lab, line width and its spread, the nominal values it replaced, and the tone
  response per fill method.
* ``pens/calibration/sets/<name>-<method>.json`` holds fitted overprint models.
"""
from __future__ import annotations

import datetime as _dt
import json
import pathlib
import re
import tomllib
from typing import Dict, List, Optional

REPO = pathlib.Path(__file__).resolve().parents[1]
PENS_DIR = REPO / "pens"


def _toml_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def _toml_key(s: str) -> str:
    return s if re.fullmatch(r"[A-Za-z0-9_-]+", s) else _toml_str(s)


def to_toml(configs: Dict[str, List[dict]]) -> str:
    """Serialise ``{config: [layer dict]}`` in the layout of
    ``tools/drawingbot_to_vpype.py`` (one inline table per pen)."""
    blocks = []
    for cfg, layers in configs.items():
        lines = [f"[pen_config.{_toml_key(cfg)}]", "layers = ["]
        for p in layers:
            lines.append(
                f'    {{ layer_id = {p["layer_id"]}, name = {_toml_str(str(p["name"]))}, '
                f'color = {_toml_str(p["color"])}, pen_width = {_toml_str(str(p["pen_width"]))} }},')
        lines.append("]")
        blocks.append("\n".join(lines))
    return "\n\n".join(blocks) + "\n"


def read_toml(path) -> Dict[str, List[dict]]:
    data = tomllib.loads(pathlib.Path(path).read_text())
    return {cfg: [dict(layer) for layer in body.get("layers", [])]
            for cfg, body in (data.get("pen_config") or {}).items()}


def config_names(pens_dir=PENS_DIR) -> Dict[str, List[str]]:
    """``{config name: [pen names]}`` over all ``*.toml`` in ``pens_dir``."""
    out: Dict[str, List[str]] = {}
    for p in sorted(pathlib.Path(pens_dir).glob("*.toml")):
        for cfg, layers in read_toml(p).items():
            out[cfg] = [str(layer.get("name", layer.get("layer_id"))) for layer in layers]
    return out


def calibration_dir(pens_dir=PENS_DIR) -> pathlib.Path:
    return pathlib.Path(pens_dir) / "calibration"


def load_calibration(pens_dir=PENS_DIR) -> Dict[str, dict]:
    """All per-pen sidecar entries as ``{pen name: entry}``."""
    out: Dict[str, dict] = {}
    d = calibration_dir(pens_dir)
    if not d.is_dir():
        return out
    for p in sorted(d.glob("*.json")):
        try:
            data = json.loads(p.read_text())
        except json.JSONDecodeError:
            continue
        for name, entry in (data.get("pens") or {}).items():
            out[name] = dict(entry, config=data.get("config", p.stem))
    return out


def _width_str(mm: float) -> str:
    return f"{mm:.2f}mm"


def update_pens(results: Dict[str, dict], toml_path, config: Optional[str] = None,
                new_config: bool = False, dry_run: bool = False,
                pens_dir=None, chart_id: str = "", method: str = "") -> List[dict]:
    """Write measured pens into ``toml_path`` and its sidecar.

    ``results``: ``{pen name: {"hex", "lab", "width_mm", "width_spread",
    "tone": {...}}}`` (from :func:`colorcal.model.fit_single`).  Pens are
    matched by name (a ``"<config>: "`` prefix is ignored); unmatched pens are
    appended with the next ``layer_id``.  Returns a change log (one dict per
    pen) — with ``dry_run`` nothing is written.
    """
    toml_path = pathlib.Path(toml_path)
    pens_dir = toml_path.parent if pens_dir is None else pens_dir   # sidecar beside the TOML
    if toml_path.exists():
        configs = read_toml(toml_path)
    elif new_config:
        configs = {}
    else:
        raise FileNotFoundError(f"{toml_path} does not exist (use --new-config to create it)")
    cfg = config or (next(iter(configs)) if configs else toml_path.stem)
    layers = configs.setdefault(cfg, [])
    by_name = {str(layer["name"]): layer for layer in layers}

    side_path = calibration_dir(pens_dir) / f"{cfg}.json"
    side = json.loads(side_path.read_text()) if side_path.exists() else {"config": cfg, "pens": {}}
    today = _dt.date.today().isoformat()
    log = []
    for raw_name, res in results.items():
        name = raw_name.split(": ", 1)[1] if raw_name.startswith(f"{cfg}: ") else raw_name
        layer = by_name.get(name)
        old_color = layer["color"] if layer else None
        old_width = layer.get("pen_width") if layer else None
        if layer is None:
            layer = {"layer_id": max([int(x["layer_id"]) for x in layers] or [0]) + 1,
                     "name": name}
            layers.append(layer)
            by_name[name] = layer
        layer["color"] = res["hex"]
        if res.get("width_mm"):
            layer["pen_width"] = _width_str(res["width_mm"])
        else:
            layer.setdefault("pen_width", old_width or "0.40mm")
        entry = side["pens"].get(name, {})
        entry.setdefault("nominal_color", old_color)
        entry.setdefault("nominal_width", old_width)
        entry.update({k: res[k] for k in ("hex", "lab", "width_mm", "width_spread",
                                          "width_hatch_mm", "solid_coverage") if k in res})
        if res.get("tone") and method:
            entry.setdefault("tone", {})[method] = dict(res["tone"], chart_id=chart_id, date=today)
        entry["chart_id"], entry["date"] = chart_id, today
        side["pens"][name] = entry
        log.append({"name": name, "new": old_color is None, "old_color": old_color,
                    "color": res["hex"], "old_width": old_width, "width": layer["pen_width"]})
    if not dry_run:
        toml_path.parent.mkdir(parents=True, exist_ok=True)
        toml_path.write_text(to_toml(configs))
        side_path.parent.mkdir(parents=True, exist_ok=True)
        side_path.write_text(json.dumps(side, indent=2) + "\n")
    return log


def save_set(model: dict, name: str, pens_dir=PENS_DIR) -> pathlib.Path:
    path = calibration_dir(pens_dir) / "sets" / f"{name}-{model['method']}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(model, indent=2) + "\n")
    return path


def load_set(name_or_path, pens_dir=PENS_DIR) -> dict:
    p = pathlib.Path(name_or_path)
    if not p.exists() and not p.is_absolute() and len(p.parts) == 1:
        cands = sorted((calibration_dir(pens_dir) / "sets").glob(f"{name_or_path}*.json"))
        if not cands:
            raise FileNotFoundError(f"no calibrated set matching {name_or_path!r}")
        p = cands[0]
    if not p.exists():
        raise FileNotFoundError(p)
    return json.loads(p.read_text())
