"""Fit parametric B-spline curves by Levenberg-Marquardt variable projection."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Callable, List, Optional, Sequence, Tuple, Union

import numpy as np
from scipy.interpolate import BSpline
from scipy.optimize import least_squares

from .basis import centripetal_parameters, open_uniform_knots
from .constraints import ContinuitySpec, End
from .problem import VarProProblem
from .reparam import eta_jacobian_block, eta_to_t, t_to_eta

Callback = Callable[[List[np.ndarray], float], Optional[bool]]


@dataclass
class FitResult:
    """Fitted curve sections.

    Attributes:
        control_points: One (n_ctrl_s, dim) array per section.
        parameters: Fitted parameter value of every data point, one array per section.
        knots: Clamped knot vector on [0, 1], one per section.
        degree: Spline degree.
        rms_error: sqrt(mean squared distance) between each data point and its
            curve point. Excludes the smoothing penalty.
        max_residual: Largest distance between a data point and its curve point
            (an upper bound of the orthogonal deviation).
        nfev: Number of residual evaluations.
        success: True if the solver met a convergence tolerance.
        message: Solver termination message.
        continuity: Label per junction, e.g. ``"G2"``.
        shape_parameters: ``(alpha, beta, gamma)`` of the reparameterization
            linking each junction ((1, 0, 0) for parametric joins).
        theta: Raw constraint parameters (shape and tangent magnitudes), usable
            as ``initial_theta`` to warm start another fit.
    """

    control_points: List[np.ndarray]
    parameters: List[np.ndarray]
    knots: List[np.ndarray]
    degree: int
    rms_error: float
    max_residual: float
    nfev: int
    success: bool
    message: str
    continuity: List[str] = field(default_factory=list)
    shape_parameters: List[Tuple[float, float, float]] = field(default_factory=list)
    theta: np.ndarray = field(default_factory=lambda: np.zeros(0))

    @property
    def num_control_points(self) -> List[int]:
        return [len(cp) for cp in self.control_points]

    def curves(self) -> List[BSpline]:
        """One :class:`scipy.interpolate.BSpline` per section, defined on [0, 1]."""
        return [BSpline(k, cp, self.degree) for k, cp in zip(self.knots, self.control_points)]

    def deviations(self, sections: Sequence[np.ndarray]) -> List[np.ndarray]:
        """Orthogonal distance of every point to its section's curve."""
        from .diagnostics import section_deviations
        return section_deviations(sections, self.curves())


class _Stop(Exception):
    """Aborts least_squares from inside the residual when the callback asks to stop."""


def as_sections(points) -> List[np.ndarray]:
    """Normalize one (n, dim) array or a sequence of arrays to a list of sections."""
    if isinstance(points, np.ndarray) and points.ndim == 2:
        return [np.asarray(points, dtype=np.float64)]
    points = list(points)
    if points and np.ndim(points[0]) == 1:
        return [np.asarray(points, dtype=np.float64)]
    return [np.asarray(sec, dtype=np.float64) for sec in points]


def _validate_sections(sections: List[np.ndarray]) -> None:
    if not sections or any(
        sec.ndim != 2 or len(sec) < 2 or not np.all(np.isfinite(sec)) for sec in sections
    ):
        raise ValueError("Each section needs at least two finite points shaped (n, dim).")
    if len({sec.shape[1] for sec in sections}) != 1:
        raise ValueError("All sections must have the same dimension.")


def _validate_parameters(t_sections, sections) -> List[np.ndarray]:
    t_sections = [np.array(t, dtype=np.float64) for t in t_sections]
    if len(t_sections) != len(sections) or any(
        t.ndim != 1 or len(t) != len(sec) or not np.all(np.isfinite(t))
        or np.any(np.diff(t) < 0) or not np.isclose(t[0], 0) or not np.isclose(t[-1], 1)
        for t, sec in zip(t_sections, sections)
    ):
        raise ValueError("Parameters must match each section and increase from 0 to 1.")
    return t_sections


def fit(
    points: Union[np.ndarray, Sequence[np.ndarray]],
    num_control_points: Union[int, Sequence[int], None] = None,
    degree: int = 3,
    *,
    knots: Union[np.ndarray, Sequence[np.ndarray], None] = None,
    continuity: Union[ContinuitySpec, Sequence[ContinuitySpec]] = "G1",
    fix_junctions: bool = True,
    fix_ends: bool = True,
    start_tangent: Optional[Sequence[float]] = None,
    end_tangent: Optional[Sequence[float]] = None,
    smoothing: float = 1e-3,
    regularization: float = 1e-12,
    initial_parameters: Optional[Sequence[np.ndarray]] = None,
    initial_theta: Optional[np.ndarray] = None,
    max_nfev: int = 200,
    tolerance: float = 1e-10,
    exact_jacobian: bool = True,
    verbose: int = 0,
    callback: Optional[Callback] = None,
) -> FitResult:
    """Least-squares fit of a chain of clamped B-spline curves to ordered points.

    Control points and the curve parameter of every data point are optimized
    jointly. Control points are eliminated by variable projection, and the
    parameters (plus the shape parameters of geometric junctions and tangent
    magnitudes) are optimized with Levenberg-Marquardt using the exact reduced
    Jacobian. The parameters stay strictly increasing within each section
    through a softplus reparameterization.

    Args:
        points: Ordered points, shape (n, dim), for a single curve, or a sequence
            of such arrays for a chain of sections. Each section needs at least
            two points.
        num_control_points: Control points per section (one int for all sections
            or one per section), with uniformly spaced knots. Ignored if
            ``knots`` is given.
        degree: Spline degree.
        knots: Clamped knot vectors on [0, 1], one shared or one per section.
        continuity: Continuity at the junctions: one spec for all or a list with
            one per junction. ``"G1"``-``"G3"`` geometric, ``"C0"``-``"C3"`` or
            ``0``-``3`` parametric, or a
            :class:`~bspline_varpro.constraints.Junction` for full control.
        fix_junctions: Pin the junction between section j and j + 1 to the last
            point of section j. If False, the junction position is fitted.
        fix_ends: Interpolate the first and last point of the chain.
        start_tangent, end_tangent: Optional directions of travel at the chain ends.
        smoothing: Weight of the integrated squared second derivative penalty
            (bending energy, normalized to trace = control-point count). 0 disables it.
        regularization: Small ridge term keeping the linear solve well posed.
        initial_parameters: Starting parameter values, one increasing array from
            0 to 1 per section. Defaults to centripetal parameterization.
        initial_theta: Starting raw constraint parameters (``FitResult.theta``).
        max_nfev: Maximum number of residual evaluations.
        tolerance: ``ftol``, ``xtol`` and ``gtol`` for the solver.
        exact_jacobian: Use the analytic reduced Jacobian instead of finite differences.
        verbose: Verbosity passed to :func:`scipy.optimize.least_squares`.
        callback: Called after every residual evaluation as
            ``callback(control_points, rms_error)`` with one control-point array
            per section. Return True to stop; the result then holds the last
            evaluated state and ``success`` is False.

    Returns:
        :class:`FitResult`.
    """
    sections = as_sections(points)
    _validate_sections(sections)
    num_sections = len(sections)
    if knots is None:
        if num_control_points is None:
            raise ValueError("Give num_control_points or knots.")
        counts = ([int(num_control_points)] * num_sections if np.ndim(num_control_points) == 0
                  else [int(n) for n in num_control_points])
        if len(counts) != num_sections:
            raise ValueError("Need one control-point count per section.")
        if min(counts) < degree + 1:
            raise ValueError("Control-point count must be at least degree + 1.")
        knot_vectors = [open_uniform_knots(degree, n) for n in counts]
    else:
        knot_vectors = [knots] * num_sections if np.ndim(knots[0]) == 0 else list(knots)
    if not np.isfinite(smoothing) or smoothing < 0:
        raise ValueError("Smoothing weight must be finite and nonnegative.")
    if max_nfev < 1:
        raise ValueError("max_nfev must be at least 1.")

    if initial_parameters is None:
        t_sections = [centripetal_parameters(sec) for sec in sections]
    else:
        t_sections = _validate_parameters(initial_parameters, sections)

    problem = VarProProblem(
        sections, knot_vectors, degree,
        continuity=continuity,
        fix_junctions=fix_junctions,
        smoothing=smoothing,
        regularization=regularization,
        start=End(fixed=fix_ends, tangent=None if start_tangent is None else tuple(start_tangent)),
        end=End(fixed=fix_ends, tangent=None if end_tangent is None else tuple(end_tangent)),
    )
    theta0 = problem.theta
    if initial_theta is not None:
        theta0 = np.asarray(initial_theta, dtype=np.float64)
        if theta0.shape != (problem.num_params,):
            raise ValueError(f"initial_theta must have {problem.num_params} entries.")
    return solve_problem(problem, t_sections, theta0, max_nfev=max_nfev, tolerance=tolerance,
                         exact_jacobian=exact_jacobian, verbose=verbose, callback=callback)


def solve_problem(
    problem: VarProProblem,
    t_sections: Sequence[np.ndarray],
    theta0: np.ndarray,
    *,
    max_nfev: int = 200,
    tolerance: float = 1e-10,
    exact_jacobian: bool = True,
    verbose: int = 0,
    callback: Optional[Callback] = None,
) -> FitResult:
    """Run Levenberg-Marquardt on a prepared :class:`VarProProblem`."""
    sizes = problem.section_sizes
    n_eta = sum(n - 1 for n in sizes)
    nfev = 0
    last_x: Optional[np.ndarray] = None

    def unpack(x):
        return eta_to_t(x[:n_eta], sizes), x[n_eta:]

    def residual(x: np.ndarray) -> np.ndarray:
        nonlocal nfev, last_x
        (t_flat, _), theta = unpack(x)
        r = problem.residual(t_flat, theta)
        nfev += 1
        last_x = x.copy()
        if callback is not None and callback(
            problem.split_control_points(problem.last_control_points), problem.last_rms_error
        ):
            raise _Stop
        return r

    def jacobian(x: np.ndarray) -> np.ndarray:
        (t_flat, t_secs), theta = unpack(x)
        eta = x[:n_eta]
        J_t = problem.jacobian(t_flat, theta)
        J = np.empty((J_t.shape[0], len(x)))
        t_off = eta_off = 0
        for n_s, t_sec in zip(sizes, t_secs):
            G = eta_jacobian_block(eta[eta_off:eta_off + n_s - 1], t_sec)
            J[:, eta_off:eta_off + n_s - 1] = J_t[:, t_off:t_off + n_s] @ G
            t_off += n_s
            eta_off += n_s - 1
        J[:, n_eta:] = problem.parameter_jacobian(t_flat, theta)
        return J

    x0 = np.concatenate([t_to_eta(t_sections), theta0])
    try:
        solution = least_squares(
            residual,
            x0,
            jac=jacobian if exact_jacobian else "2-point",
            method="lm",
            ftol=tolerance,
            xtol=tolerance,
            gtol=tolerance,
            x_scale="jac",
            max_nfev=max_nfev,
            verbose=verbose,
        )
        x_final = solution.x
        success, message = bool(solution.success), str(solution.message)
    except _Stop:
        x_final = last_x
        success, message = False, "Stopped by callback."
    except (ValueError, np.linalg.LinAlgError) as exc:
        raise ValueError(f"VarPro fit failed: {exc}") from exc

    (t_final, _), theta = unpack(x_final)
    problem.theta = theta.copy()
    problem.residual(t_final, theta)
    P = problem.last_control_points
    N = problem.solve(t_final, theta=theta)[0]
    return FitResult(
        control_points=[cp.copy() for cp in problem.split_control_points(P)],
        parameters=problem.split(t_final),
        knots=[k.copy() for k in problem.knots],
        degree=problem.degree,
        rms_error=problem.last_rms_error,
        max_residual=float(np.max(np.linalg.norm(N @ P - problem.data, axis=1))),
        nfev=nfev,
        success=success,
        message=message,
        continuity=[jn.label for jn in problem.junctions],
        shape_parameters=problem.constraints.shape_values(theta),
        theta=theta.copy(),
    )
