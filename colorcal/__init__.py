"""colorcal — colour calibration of pens from scanned swatch charts.

Workflow (see ``colorcal/README.md``): plot a ColorSwatch chart, scan it on a
flatbed, ``python -m colorcal measure`` (writes an overlay to inspect, touches
nothing in ``pens/``), then ``update-pens`` and/or ``fit-set``.
"""
import pathlib as _pathlib
import sys as _sys

_REPO = _pathlib.Path(__file__).resolve().parents[1]
if str(_REPO) not in _sys.path:          # penfill lives at the repo root
    _sys.path.insert(0, str(_REPO))
