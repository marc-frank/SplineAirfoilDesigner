"""B-spline basis matrices, knot vectors, and initial data parameterization."""

from __future__ import annotations

import numpy as np
from scipy.interpolate import BSpline


def open_uniform_knots(degree: int, num_control_points: int) -> np.ndarray:
    """Clamped knot vector on [0, 1] with uniformly spaced interior knots.

    The curve starts at the first and ends at the last control point.

    >>> open_uniform_knots(3, 5)
    array([0. , 0. , 0. , 0. , 0.5, 1. , 1. , 1. , 1. ])
    """
    if degree < 1:
        raise ValueError(f"Degree must be at least 1, got {degree}.")
    if num_control_points <= degree:
        raise ValueError(
            f"Number of control points ({num_control_points}) must be greater "
            f"than degree ({degree})."
        )
    num_interior = num_control_points - degree - 1
    interior = np.arange(1, num_interior + 1) * (1.0 / (num_control_points - degree))
    return np.concatenate([np.zeros(degree + 1), interior, np.ones(degree + 1)])


def centripetal_parameters(points: np.ndarray, alpha: float = 0.5) -> np.ndarray:
    """Monotone parameter values in [0, 1] for an ordered polyline.

    ``alpha`` = 0.5 gives centripetal, 1.0 chord-length, and 0.0 uniform
    parameterization. Coincident points fall back to uniform spacing.
    """
    pts = np.asarray(points, dtype=np.float64)
    if len(pts) < 2:
        return np.zeros(len(pts))
    steps = np.linalg.norm(np.diff(pts, axis=0), axis=1) ** alpha
    t = np.concatenate([[0.0], np.cumsum(steps)])
    if t[-1] <= 0:
        return np.linspace(0.0, 1.0, len(pts))
    return t / t[-1]


def basis_matrix(t: np.ndarray, knots: np.ndarray, degree: int) -> np.ndarray:
    """Dense matrix ``N[i, j] = B_j(t_i)``, shape (len(t), n_ctrl)."""
    t_clamped = np.clip(t, 0.0, 1.0)
    return BSpline.design_matrix(t_clamped, knots, degree).toarray()


def basis_derivative_matrix(
    t: np.ndarray, knots: np.ndarray, degree: int, order: int = 1,
) -> np.ndarray:
    """Dense matrix ``dN[i, j] = d^order B_j / dt^order (t_i)``."""
    n_ctrl = len(knots) - degree - 1
    if order > degree:
        return np.zeros((len(t), n_ctrl))
    t_clamped = np.clip(t, 0.0, 1.0)
    identity_spline = BSpline(knots, np.eye(n_ctrl), degree, extrapolate=False)
    return identity_spline.derivative(nu=order)(t_clamped)


def bending_energy_matrix(knots: np.ndarray, degree: int, quad_order: int = 8) -> np.ndarray:
    """Gram matrix ``S[i, j] = integral_0^1 B_i''(t) B_j''(t) dt``.

    ``P.T @ S @ P`` is the integrated squared second parametric derivative of
    the curve. The matrix is scaled so that ``trace(S) == n_ctrl``, which makes
    the smoothing weight roughly independent of the control-point count.
    Integrated exactly by Gauss-Legendre quadrature on each knot span.
    """
    n_ctrl = len(knots) - degree - 1
    S = np.zeros((n_ctrl, n_ctrl))
    if degree < 2:
        return S

    nodes, weights = np.polynomial.legendre.leggauss(quad_order)
    d2_basis = BSpline(knots, np.eye(n_ctrl), degree, extrapolate=False).derivative(nu=2)

    breaks = np.unique(knots)
    for a, b in zip(breaks[:-1], breaks[1:]):
        if b - a < 1e-14:
            continue
        half = 0.5 * (b - a)
        values = d2_basis(0.5 * (a + b) + half * nodes)
        S += values.T @ (values * (weights * half)[:, np.newaxis])

    trace = np.trace(S)
    if trace > 1e-15:
        S *= n_ctrl / trace
    return S
