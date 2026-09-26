"""Fit parametric B-spline curves by Levenberg-Marquardt variable projection."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable, List, Optional, Sequence, Union

import numpy as np
from scipy.interpolate import BSpline
from scipy.optimize import least_squares

from .basis import centripetal_parameters, open_uniform_knots
from .problem import VarProProblem
from .reparam import eta_jacobian_block, eta_to_t, t_to_eta

Callback = Callable[[np.ndarray, float], Optional[bool]]


@dataclass
class FitResult:
    """Fitted curve sections.

    Attributes:
        control_points: Shape (num_sections, num_control_points, dim).
        parameters: Fitted parameter value of every data point, one array per section.
        knots: Clamped knot vector shared by all sections.
        degree: Spline degree.
        rms_error: sqrt(mean squared distance) between each data point and its
            curve point. Excludes the smoothing penalty.
        nfev: Number of residual evaluations.
        success: True if the solver met a convergence tolerance.
        message: Solver termination message.
    """

    control_points: np.ndarray
    parameters: List[np.ndarray]
    knots: np.ndarray
    degree: int
    rms_error: float
    nfev: int
    success: bool
    message: str

    def curves(self) -> List[BSpline]:
        """One :class:`scipy.interpolate.BSpline` per section, defined on [0, 1]."""
        return [BSpline(self.knots, cp, self.degree) for cp in self.control_points]


class _Stop(Exception):
    """Aborts least_squares from inside the residual when the callback asks to stop."""


def _as_sections(points) -> List[np.ndarray]:
    if isinstance(points, np.ndarray) and points.ndim == 2:
        return [np.asarray(points, dtype=np.float64)]
    points = list(points)
    if points and np.ndim(points[0]) == 1:
        return [np.asarray(points, dtype=np.float64)]
    return [np.asarray(sec, dtype=np.float64) for sec in points]


def fit(
    points: Union[np.ndarray, Sequence[np.ndarray]],
    num_control_points: int,
    degree: int = 3,
    *,
    continuity: int = 1,
    fix_junctions: bool = True,
    smoothing: float = 1e-3,
    regularization: float = 1e-12,
    initial_parameters: Optional[Sequence[np.ndarray]] = None,
    max_nfev: int = 200,
    tolerance: float = 1e-10,
    exact_jacobian: bool = True,
    verbose: int = 0,
    callback: Optional[Callback] = None,
) -> FitResult:
    """Least-squares fit of a chain of clamped B-spline curves to ordered points.

    Control points and the curve parameter of every data point are optimized
    jointly. Control points are eliminated by variable projection, and the
    parameters are optimized with Levenberg-Marquardt using the exact reduced
    Jacobian. The parameters stay strictly increasing within each section
    through a softplus reparameterization.

    Args:
        points: Ordered points, shape (n, dim), for a single curve, or a sequence
            of such arrays for a chain of sections. Each section needs at least
            two points.
        num_control_points: Control points per section (at least ``degree + 1``).
        degree: Spline degree.
        continuity: Order k of parametric (C^k) continuity at junctions, 0-3.
            Must not exceed ``degree``.
        fix_junctions: Pin the junction between section j and j + 1 to the last
            point of section j. If False, the junction position is fitted.
        smoothing: Weight of the integrated squared second derivative penalty
            (bending energy, normalized to trace = control-point count). 0 disables it.
        regularization: Small ridge term keeping the linear solve well posed.
        initial_parameters: Starting parameter values, one increasing array from
            0 to 1 per section. Defaults to centripetal parameterization.
        max_nfev: Maximum number of residual evaluations.
        tolerance: ``ftol``, ``xtol`` and ``gtol`` for the solver.
        exact_jacobian: Use the analytic reduced Jacobian instead of finite differences.
        verbose: Verbosity passed to :func:`scipy.optimize.least_squares`.
        callback: Called after every residual evaluation as
            ``callback(control_points, rms_error)``, with control points shaped
            (num_sections, num_control_points, dim). Return True to stop; the
            result then holds the last evaluated state and ``success`` is False.

    The first and last points of the whole chain are always interpolated.

    Returns:
        :class:`FitResult`.
    """
    sections = _as_sections(points)
    if not sections or any(
        sec.ndim != 2 or len(sec) < 2 or not np.all(np.isfinite(sec)) for sec in sections
    ):
        raise ValueError("Each section needs at least two finite points shaped (n, dim).")
    if len({sec.shape[1] for sec in sections}) != 1:
        raise ValueError("All sections must have the same dimension.")
    if num_control_points < degree + 1:
        raise ValueError("Control-point count must be at least degree + 1.")
    if not 0 <= continuity <= min(degree, 3):
        raise ValueError("Continuity must be between 0 and min(degree, 3).")
    if not np.isfinite(smoothing) or smoothing < 0:
        raise ValueError("Smoothing weight must be finite and nonnegative.")
    if max_nfev < 1:
        raise ValueError("max_nfev must be at least 1.")

    if initial_parameters is None:
        t_sections = [centripetal_parameters(sec) for sec in sections]
    else:
        t_sections = [np.array(t, dtype=np.float64) for t in initial_parameters]
    if len(t_sections) != len(sections) or any(
        t.ndim != 1 or len(t) != len(sec) or not np.all(np.isfinite(t))
        or np.any(np.diff(t) < 0) or not np.isclose(t[0], 0) or not np.isclose(t[-1], 1)
        for t, sec in zip(t_sections, sections)
    ):
        raise ValueError("Parameters must match each section and increase from 0 to 1.")

    knots = open_uniform_knots(degree, num_control_points)
    problem = VarProProblem(
        sections, knots, degree,
        continuity=continuity,
        fix_junctions=fix_junctions,
        smoothing=smoothing,
        regularization=regularization,
    )
    sizes = problem.section_sizes
    shape = (problem.num_sections, num_control_points, problem.dim)

    nfev = 0
    last_eta: Optional[np.ndarray] = None

    def residual(eta: np.ndarray) -> np.ndarray:
        nonlocal nfev, last_eta
        r = problem.residual(eta_to_t(eta, sizes)[0])
        nfev += 1
        last_eta = eta.copy()
        if callback is not None and callback(
            problem.last_control_points.reshape(shape), problem.last_rms_error
        ):
            raise _Stop
        return r

    def jacobian(eta: np.ndarray) -> np.ndarray:
        t_flat, t_secs = eta_to_t(eta, sizes)
        J_t = problem.jacobian(t_flat)
        J_eta = np.empty((J_t.shape[0], len(eta)))
        t_off = eta_off = 0
        for n_s, t_sec in zip(sizes, t_secs):
            G = eta_jacobian_block(eta[eta_off:eta_off + n_s - 1], t_sec)
            J_eta[:, eta_off:eta_off + n_s - 1] = J_t[:, t_off:t_off + n_s] @ G
            t_off += n_s
            eta_off += n_s - 1
        return J_eta

    eta0 = t_to_eta(t_sections)
    try:
        solution = least_squares(
            residual,
            eta0,
            jac=jacobian if exact_jacobian else "2-point",
            method="lm",
            ftol=tolerance,
            xtol=tolerance,
            gtol=tolerance,
            x_scale="jac",
            max_nfev=max_nfev,
            verbose=verbose,
        )
        t_final = eta_to_t(solution.x, sizes)[0]
        success, message = bool(solution.success), str(solution.message)
    except _Stop:
        t_final = eta_to_t(last_eta, sizes)[0]
        success, message = False, "Stopped by callback."
    except (ValueError, np.linalg.LinAlgError) as exc:
        raise ValueError(f"VarPro fit failed: {exc}") from exc

    problem.residual(t_final)
    return FitResult(
        control_points=problem.last_control_points.reshape(shape).copy(),
        parameters=problem.split(t_final),
        knots=knots,
        degree=degree,
        rms_error=problem.last_rms_error,
        nfev=nfev,
        success=success,
        message=message,
    )
