"""Reproducible automatic-fit benchmark. Run from the repository with PYTHONPATH=src."""
from __future__ import annotations
import argparse
import json
from pathlib import Path
import time
import numpy as np

from spline_fitter.geometry import create_airfoil_data
from spline_fitter.optimization.engine import run_optimization
from spline_fitter.optimization.models import SplineConfig, OptimizationConfig, OptimizerType, FairnessWeights
from spline_fitter.optimization.model_selection import AutoFitConfig, _squared_distances


def naca0012(noise=0.0, count=51):
    x = (1 - np.cos(np.linspace(0, np.pi, count))) / 2
    y = 0.6 * (0.2969 * np.sqrt(x) - 0.1260*x - 0.3516*x**2 + 0.2843*x**3 - 0.1015*x**4)
    upper, lower = np.column_stack((x[::-1], y[::-1])), np.column_stack((x, -y))
    rng = np.random.default_rng(20260906)
    for sec in [upper, lower]:
        sec[1:-1, 1] += rng.normal(0, noise, count - 2)
    return create_airfoil_data(list(map(tuple, np.vstack((upper, lower[1:])))),
                              name=f"NACA 0012 noise={noise:g}")


def known_curve_rms(result):
    truth = naca0012(count=151)
    errors = []
    for section, cp in zip(truth.sections, result.section_control_points):
        errors.extend(_squared_distances(np.asarray(section), np.zeros(len(section)),
                                         np.ones(len(section)), cp, 5))
    return float(np.sqrt(np.mean(errors)))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--quick", action="store_true")
    parser.add_argument("--output", default="docs/auto_fit_benchmark.json")
    parser.add_argument("--case", choices=["all", "ag25", "clean", "noisy"], default="all")
    args = parser.parse_args()
    repository = Path(__file__).resolve().parents[1]
    stored = json.loads((repository / "docs" / "AG 25.asfproj").read_text())
    ag25 = create_airfoil_data([tuple(p) for p in stored["airfoil"]["coordinates"]], name="AG 25")
    cases = {"ag25": ag25, "clean": naca0012(), "noisy": naca0012(2e-4)}
    settings = (AutoFitConfig(control_point_counts=(6, 10, 14), refinement_rounds=0)
                if args.quick else AutoFitConfig())
    records = []
    for key, airfoil in cases.items():
        if args.case not in ("all", key):
            continue
        start = time.perf_counter()
        cpu_start = time.process_time()
        last_print = [start - 20]
        def progress(message):
            if time.perf_counter() - last_print[0] >= 20:
                print(airfoil.name, message, flush=True)
                last_print[0] = time.perf_counter()
            return False
        result = run_optimization(SplineConfig(degree=5),
                                  OptimizationConfig(optimizer=OptimizerType.GN_VARPRO,
                                                     auto_select=True, max_iterations=2000),
                                  airfoil, FairnessWeights(), [],
                                  selection_progress=progress, auto_fit_config=settings)
        record = {"airfoil": airfoil.name, "points": airfoil.num_points,
                  "elapsed_seconds": time.perf_counter() - start,
                  "cpu_seconds": time.process_time() - cpu_start,
                  "training_rms": result.fun, "converged": result.success,
                  "selection": result.model_selection}
        if key in ("clean", "noisy"):
            record["known_curve_rms"] = known_curve_rms(result)
            manual = run_optimization(SplineConfig(degree=5, num_control_points=25),
                                      OptimizationConfig(optimizer=OptimizerType.GN_VARPRO,
                                                         smoothing_weight=1e-3, max_iterations=2000),
                                      airfoil, FairnessWeights(), [])
            record["manual_reference"] = {
                "num_control_points": 25, "smoothing_weight": 1e-3,
                "training_rms": manual.fun, "known_curve_rms": known_curve_rms(manual),
                "converged": manual.success,
            }
        records.append(record)
        print(json.dumps({k: v for k, v in record.items() if k != "selection"}), flush=True)
        report = result.model_selection
        print(json.dumps({k: v for k, v in report.items() if k != "candidates"}), flush=True)
        Path(args.output).write_text(json.dumps(records, indent=2, allow_nan=False) + "\n")


if __name__ == "__main__":
    main()
