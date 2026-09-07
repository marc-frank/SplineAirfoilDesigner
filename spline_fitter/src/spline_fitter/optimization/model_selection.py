"""Select GN VarPro complexity by refitted, ordered three-fold validation.

Every interior point is withheld once. Endpoints/junctions are structural
constraints and stay in training. Validation measures geometric distance within
the two surrounding fitted training parameters, never a training residual or
the regularized objective. See docs/automatic_gn_varpro.md for search limits.
"""
from __future__ import annotations

from dataclasses import dataclass, replace
from typing import Callable, Optional, Sequence

import numpy as np
from scipy.interpolate import BSpline, PPoly
from scipy.linalg import LinAlgWarning
import warnings

from .models import AirfoilData, OptimizationConfig, SplineConfig
from .optimizers.gn_varpro import GNVarProConfig, GNVarProOptimizer
from ..spline.spline import create_open_uniform_knots


class SelectionCancelled(ValueError):
    """Cancellation leaves the previous displayed fit intact."""


@dataclass(frozen=True)
class AutoFitConfig:
    # None searches every count supported by the smallest training section.
    # An explicit cap is available for callers with a runtime budget.
    max_control_points: Optional[int] = None
    folds: int = 3
    smoothing_weights: tuple = (0.0, 1e-7, 1e-5, 1e-3, 1e-1, 10.0)
    refinement_rounds: int = 2
    max_nfev: int = 120
    tolerance: float = 1e-8
    control_point_counts: Optional[tuple] = None


def _fold_indices(sections: Sequence[np.ndarray], folds: int):
    """Deterministic interleaved splits preserve coverage of each airfoil side."""
    splits = []
    for fold in range(folds):
        per_section = []
        for section in sections:
            indices = np.arange(len(section))
            validation = indices[1:-1][np.arange(len(section) - 2) % folds == fold]
            train = np.setdiff1d(indices, validation)
            per_section.append((train, validation))
        splits.append(per_section)
    return splits


def _squared_distances(points, left, right, control_points, degree):
    """Global minimum of squared distance on each ordered parameter interval.

    Test endpoints and all real stationary roots on every intersecting knot
    span. A single Newton/bounded-minimization start can miss another minimum.
    """
    cp = np.asarray(control_points)
    knots = create_open_uniform_knots(degree, len(cp))
    px = PPoly.from_spline((knots, cp[:, 0], degree))
    py = PPoly.from_spline((knots, cp[:, 1], degree))
    curve = BSpline(knots, cp, degree)
    distances = []
    for point, lo, hi in zip(points, left, right):
        candidates = [float(lo), float(hi)]
        for i, (a, b) in enumerate(zip(px.x[:-1], px.x[1:])):
            low, high = max(a, lo), min(b, hi)
            if high <= low:
                continue
            x, y = px.c[:, i].copy(), py.c[:, i].copy()
            x[-1] -= point[0]
            y[-1] -= point[1]
            derivative = np.polyadd(np.polymul(x, np.polyder(x)),
                                    np.polymul(y, np.polyder(y)))
            roots = np.roots(derivative)
            candidates.extend([low, high])
            candidates.extend(float(root.real + a) for root in roots
                              if abs(root.imag) < 1e-9 and low <= root.real + a <= high)
        residual = curve(np.asarray(candidates)) - point
        distances.append(float(np.min(np.sum(residual ** 2, axis=1))))
    return np.asarray(distances)


def select_gn_varpro_settings(
    spline_config: SplineConfig,
    opt_config: OptimizationConfig,
    airfoil: AirfoilData,
    settings: Optional[AutoFitConfig] = None,
    progress: Optional[Callable[[str], bool]] = None,
) -> dict:
    """Return a JSON-ready search report; True from progress cancels the search.

    We compare raw held-out mean squared geometric distances, with fewer control
    points breaking numerical ties. Lambda is scaled by training/full sample
    count because GN VarPro minimizes a SUM of squares, not a mean.
    Each candidate is refit from training-only centripetal initialization.
    """
    settings = settings or AutoFitConfig()
    if (settings.folds < 2 or settings.max_nfev < 1 or
            settings.refinement_rounds < 0 or not 0 < settings.tolerance < 1):
        raise ValueError("Invalid automatic fitting search configuration.")
    sections = [np.asarray(sec, dtype=float) for sec in airfoil.sections]
    if not sections or any(sec.ndim != 2 or sec.shape[1] != 2 or
                           len(sec) < settings.folds + 2 or not np.isfinite(sec).all()
                           for sec in sections):
        raise ValueError("Automatic fitting needs at least folds + 2 finite points per section.")
    # Exact repeated samples must not appear in both training and validation.
    if any(len(np.unique(sec, axis=0)) != len(sec) for sec in sections):
        raise ValueError("Remove duplicate points within each section before automatic fitting.")
    splits = _fold_indices(sections, settings.folds)
    minimum = spline_config.continuity.minimum_control_points(spline_config.degree)
    supported_max = min(len(train) for split in splits for train, _ in split)
    upper = (supported_max if settings.max_control_points is None
             else min(settings.max_control_points, supported_max))
    counts = (list(range(minimum, upper + 1)) if settings.control_point_counts is None
              else sorted(set(settings.control_point_counts)))
    if (not counts or any(int(n) != n or n < minimum or n > supported_max for n in counts)):
        raise ValueError("Insufficient training points for the requested control-point search.")
    weights = sorted(set(float(w) for w in settings.smoothing_weights))
    if not weights or any(not np.isfinite(w) or w < 0 for w in weights):
        raise ValueError("Search smoothing weights must be finite and nonnegative.")

    def notify(message):
        if progress is not None and progress(message):
            raise SelectionCancelled("Automatic fitting cancelled; previous fit retained.")

    trials = []
    cache = {}
    total_points = sum(map(len, sections))
    for_split = []
    for split in splits:
        training = tuple(tuple(map(tuple, sec[train])) for sec, (train, _) in zip(sections, split))
        training_airfoil = replace(airfoil, sections=training,
                                  coordinates=tuple(p for sec in training for p in sec),
                                  junction_indices=tuple(np.cumsum([len(s) for s in training])[:-1] - 1))
        for_split.append(training_airfoil)

    def evaluate(n_ctrl, weight):
        key = (int(n_ctrl), float(weight))
        if key in cache:
            return cache[key]
        candidate = {"num_control_points": key[0], "smoothing_weight": key[1],
                     "validation_mse": None, "fold_mse": [], "failure": None}
        label = f"Automatic fit: candidate {len(trials) + 1}, {n_ctrl} CP, smoothing {weight:.3g}"
        notify(label)
        squared_errors = []
        try:
            for fold, (split, training_airfoil) in enumerate(zip(splits, for_split)):
                notify(f"{label}, fold {fold + 1}/{settings.folds}")
                training_size = sum(len(sec) for sec in training_airfoil.sections)
                fold_weight = weight * training_size / total_points
                fit_options = replace(opt_config, auto_select=False, custom_parameters=None,
                                      smoothing_weight=fold_weight)
                solver = GNVarProOptimizer(GNVarProConfig(
                    smoothing_weight=fold_weight, max_nfev=settings.max_nfev,
                    tolerance=settings.tolerance,
                ))
                cancelled = [False]

                def check_cancel(x, error):
                    cancelled[0] = bool(progress and progress(
                        f"{label}, fold {fold + 1}/{settings.folds}"))
                    return cancelled[0]

                with warnings.catch_warnings():
                    warnings.simplefilter("error", LinAlgWarning)
                    fitted = solver.fit(replace(spline_config, num_control_points=int(n_ctrl)),
                                        fit_options, training_airfoil, callback=check_cancel)
                    if cancelled[0]:
                        raise SelectionCancelled("Automatic fitting cancelled; previous fit retained.")
                    # Give a slow candidate more time; never rank a failed fit as converged.
                    if not fitted.success:
                        solver.config.max_nfev = settings.max_nfev * 4
                        fitted = solver.fit(
                            replace(spline_config, num_control_points=int(n_ctrl)),
                            replace(fit_options, custom_parameters=fitted.parameters),
                            training_airfoil, callback=check_cancel)
                if cancelled[0]:
                    raise SelectionCancelled("Automatic fitting cancelled; previous fit retained.")
                if not fitted.success or not np.isfinite(fitted.x).all():
                    raise ValueError("Candidate did not converge within its evaluation budget.")
                fold_errors = []
                for sec, (train, validation), cp, params in zip(
                    sections, split, fitted.section_control_points, fitted.parameters
                ):
                    positions = np.searchsorted(train, validation)
                    fold_errors.extend(_squared_distances(sec[validation], params[positions - 1],
                                                         params[positions], cp, spline_config.degree))
                if not np.isfinite(fold_errors).all():
                    raise ValueError("Nonfinite validation distances.")
                squared_errors.extend(fold_errors)
                candidate["fold_mse"].append(float(np.mean(fold_errors)))
            candidate["validation_mse"] = float(np.mean(squared_errors))
        except SelectionCancelled:
            raise
        except (ValueError, np.linalg.LinAlgError, LinAlgWarning) as exc:
            candidate["failure"] = str(exc)
        trials.append(candidate)
        cache[key] = candidate
        return candidate

    def best_of(candidates):
        valid = [c for c in candidates if c["validation_mse"] is not None]
        if not valid:
            raise ValueError("No automatic fitting candidate converged. "
                             "Increase AutoFitConfig.max_nfev or inspect the input data.")
        best = min(valid, key=lambda c: (c["validation_mse"], c["num_control_points"]))
        # Only machine-level numerical ties prefer smaller models, not a heuristic penalty.
        tied = [c for c in valid if np.isclose(c["validation_mse"], best["validation_mse"],
                                             rtol=1e-8, atol=1e-24)]
        return min(tied, key=lambda c: (c["num_control_points"], c["validation_mse"]))

    for count in counts:
        per_count = [evaluate(count, weight) for weight in weights]
        # Refine lambda for EVERY count so complexity and smoothing are selected jointly.
        for _ in range(settings.refinement_rounds):
            if not any(c["validation_mse"] is not None for c in per_count):
                break
            best = best_of(per_count)
            tested = sorted(c["smoothing_weight"] for c in per_count)
            weight = best["smoothing_weight"]
            index = tested.index(weight)
            extra = []
            if weight == 0:
                positive = [w for w in tested if w > 0]
                if positive:
                    extra.append(positive[0] / 10)
            else:
                lower = tested[index - 1] if index else 0
                extra.append(np.sqrt(lower * weight) if lower > 0 else weight / 10)
                extra.append(np.sqrt(weight * tested[index + 1]) if index + 1 < len(tested)
                             else weight * 10)
            per_count.extend(evaluate(count, float(w)) for w in extra)

    best = best_of(trials)
    selected_count = best["num_control_points"]
    same_count = [c for c in trials if c["num_control_points"] == selected_count]
    warnings_out = []
    if selected_count == max(counts):
        warnings_out.append("Selected count is at the search ceiling. " +
                            ("A larger search may improve it." if max(counts) < supported_max
                             else "More data are needed to validate larger counts."))
    if best["smoothing_weight"] > 0 and best["smoothing_weight"] == max(
        c["smoothing_weight"] for c in same_count
    ):
        warnings_out.append("Selected smoothing is at the upper search boundary.")
    failed = sum(c["failure"] is not None for c in trials)
    if failed:
        warnings_out.append(f"{failed} candidates failed or did not converge and were excluded.")
    notify(f"Selected {selected_count} CP, smoothing {best['smoothing_weight']:.6g}; refitting all points")
    return {"method": "ordered geometric cross-validation", "folds": settings.folds,
            "num_control_points": selected_count, "smoothing_weight": best["smoothing_weight"],
            "validation_rms": float(np.sqrt(best["validation_mse"])),
            "control_point_range": [min(counts), max(counts)],
            "supported_max_control_points": supported_max,
            "warnings": warnings_out, "candidates": trials}
