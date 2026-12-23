"""Writes the texts of exports.json anew with the Python version's exporter.

    py -3.12 make_fixtures.py <python checkout>

The checkout is one of this repository from before the Rust workspace took
the Python version's place. The curves, names, scales and units are those the
file has; the time stamps are written as STAMP.
"""
import json
import re
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(sys.argv[1]) / "packages" / "bspline-varpro" / "src"))
from scipy.interpolate import BSpline  # noqa: E402
from bspline_varpro import export  # noqa: E402


def without_stamps(text):
    return re.sub(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d|\d{8}\.\d{6}", "STAMP", text)


path = Path(__file__).with_name("exports.json")
cases = json.loads(path.read_text(encoding="utf-8"))
for case in cases:
    curves = [BSpline(np.array(c["knots"]), np.array(c["control_points"]), c["degree"]) for c in case["curves"]]
    name, scale = case["name"], case["scale"]
    for units, texts in case["texts"].items():
        texts["step"] = without_stamps(export.to_step(curves, name=name, scale=scale, units=units))
        texts["iges"] = without_stamps(export.to_iges(curves, name=name, scale=scale, units=units))
        texts["dxf"] = export.to_dxf(curves, scale=scale, layer=case["layer"], units=units)
    merged = export.merge_curves(curves)
    case["merged"] = {"degree": int(merged.k), "knots": merged.t.tolist(), "control_points": merged.c.tolist()}
path.write_text(json.dumps(cases, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
