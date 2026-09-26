"""Linear equality constraints ``C @ P = d`` on the stacked control points."""

from __future__ import annotations

from typing import List, Tuple

import numpy as np
from scipy.interpolate import BSpline


def end_derivative_coefficients(
    knots: np.ndarray, degree: int, order: int,
) -> Tuple[np.ndarray, np.ndarray]:
    """Coefficients mapping control points to the ``order``-th derivative at the ends.

    For a clamped B-spline only the first/last ``order + 1`` control points
    affect the derivative at t = 0 / t = 1::

        C^(order)(1) = coef_end   @ P[-order-1:]
        C^(order)(0) = coef_start @ P[:order+1]

    Returns:
        ``(coef_end, coef_start)``, each of length ``order + 1``.
    """
    n_ctrl = len(knots) - degree - 1
    derivative = BSpline(knots, np.eye(n_ctrl), degree).derivative(nu=order)
    return derivative(1.0)[n_ctrl - order - 1:], derivative(0.0)[:order + 1]


def build_constraints(
    sections: List[np.ndarray],
    knots: np.ndarray,
    degree: int,
    continuity: int,
    fix_junctions: bool,
) -> Tuple[np.ndarray, np.ndarray]:
    """Constraints for a chain of B-spline sections sharing one knot vector.

    Always pins the first control point to the first data point and the last
    control point to the last data point. At each junction between section j
    and j + 1 the end/start control points coincide and the parametric
    derivatives of orders 1..``continuity`` are equal (C^k continuity). With
    ``fix_junctions`` the junction is also pinned to the last data point of
    section j; otherwise its position is solved for.

    Returns:
        ``(C, d)`` with shapes (n_constraints, n_sections * n_ctrl) and
        (n_constraints, dim).
    """
    n_ctrl = len(knots) - degree - 1
    num_sections = len(sections)
    dim = sections[0].shape[1]
    total_ctrl = n_ctrl * num_sections
    coefficients = [end_derivative_coefficients(knots, degree, order)
                    for order in range(1, continuity + 1)]

    rows: List[np.ndarray] = []
    values: List[np.ndarray] = []

    def add(row: np.ndarray, value) -> None:
        rows.append(row)
        values.append(np.broadcast_to(np.asarray(value, dtype=np.float64), (dim,)))

    row = np.zeros(total_ctrl)
    row[0] = 1.0
    add(row, sections[0][0])

    row = np.zeros(total_ctrl)
    row[-1] = 1.0
    add(row, sections[-1][-1])

    for j in range(num_sections - 1):
        end = (j + 1) * n_ctrl - 1
        start = end + 1

        row = np.zeros(total_ctrl)
        row[end] = 1.0
        row[start] = -1.0
        add(row, 0.0)

        if fix_junctions:
            row = np.zeros(total_ctrl)
            row[end] = 1.0
            add(row, sections[j][-1])

        for order, (coef_end, coef_start) in enumerate(coefficients, start=1):
            row = np.zeros(total_ctrl)
            row[end - order:end + 1] = coef_end
            row[start:start + order + 1] -= coef_start
            add(row, 0.0)

    return np.array(rows), np.array(values)
