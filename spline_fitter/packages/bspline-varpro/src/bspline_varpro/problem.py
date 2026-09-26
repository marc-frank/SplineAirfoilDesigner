"""Variable projection formulation of constrained B-spline curve fitting.

For data D, parameters t, and control points P, the separable problem

    min_{t, P}  ||N(t) P - D||² + P' (lambda S + reg I) P   s.t.  C P = d

is linear in P. Variable projection (Golub & Pereyra 1973) eliminates P by
solving the equality-constrained least-squares (KKT) system

    [N'N + lambda S + reg I   C'] [P*]   [N'D]
    [C                        0 ] [mu] = [d  ]

for every t, leaving a reduced problem in t alone. Its residual is
``[N(t) P*(t) - D ; R P*(t)]`` with ``R'R = lambda S + reg I``, so the outer
objective equals the inner one exactly.

The exact reduced Jacobian has a direct term (moving t_j moves point j along
the curve) and a coupling term through dP*/dt_j, obtained by differentiating
the KKT system. Because t_j only affects row j of N, all n sensitivities come
from one batched solve with the already factored KKT matrix.

References:
    Golub & Pereyra (1973), "The Differentiation of Pseudo-Inverses and
    Nonlinear Least Squares Problems Whose Variables Separate".
    Kaufman (1975), "A variable projection method for solving separable
    nonlinear least squares problems".
    O'Leary & Rust (2013), "Variable projection for nonlinear least squares
    problems".
"""

from __future__ import annotations

from typing import List, Optional, Sequence, Tuple

import numpy as np
from scipy.linalg import lu_factor, lu_solve

from .basis import basis_derivative_matrix, basis_matrix, bending_energy_matrix
from .constraints import build_constraints


class KKTSolver:
    """LU-factored KKT matrix ``[[A, C'], [C, 0]]`` for repeated solves."""

    def __init__(self, A: np.ndarray, C: np.ndarray, regularization: float = 1e-12):
        self.n_ctrl = A.shape[0]
        self.n_c = C.shape[0]
        size = self.n_ctrl + self.n_c
        K = np.zeros((size, size))
        K[:self.n_ctrl, :self.n_ctrl] = A + regularization * np.eye(self.n_ctrl)
        K[:self.n_ctrl, self.n_ctrl:] = C.T
        K[self.n_ctrl:, :self.n_ctrl] = C
        self._lu = lu_factor(K)

    def solve(self, rhs: np.ndarray, d: Optional[np.ndarray] = None) -> np.ndarray:
        """Solve with control-point block ``rhs`` (n_ctrl, k) and constraint values ``d``.

        ``d = None`` means homogeneous constraints. Returns the (n_ctrl, k)
        control-point block of the solution.
        """
        full = np.zeros((self.n_ctrl + self.n_c,) + rhs.shape[1:])
        full[:self.n_ctrl] = rhs
        if d is not None:
            full[self.n_ctrl:] = d
        return lu_solve(self._lu, full)[:self.n_ctrl]


class VarProProblem:
    """Reduced residual and exact Jacobian as functions of the data parameters t.

    Args:
        sections: Ordered data points per section, each shaped (n_s, dim).
        knots: Clamped knot vector shared by all sections.
        degree: Spline degree.
        continuity: Parametric derivative order matched at junctions (0-3).
        fix_junctions: Pin each junction to the last point of its section.
        smoothing: Weight lambda of the bending-energy penalty.
        regularization: Ridge ``reg`` that keeps the KKT system nonsingular.
    """

    def __init__(
        self,
        sections: Sequence[np.ndarray],
        knots: np.ndarray,
        degree: int,
        continuity: int = 1,
        fix_junctions: bool = True,
        smoothing: float = 0.0,
        regularization: float = 1e-12,
    ):
        self.sections = [np.asarray(sec, dtype=np.float64) for sec in sections]
        self.data = np.vstack(self.sections)
        self.knots = np.asarray(knots, dtype=np.float64)
        self.degree = degree
        self.n_ctrl = len(self.knots) - degree - 1
        self.dim = self.data.shape[1]
        self.num_sections = len(self.sections)
        self.section_sizes = [len(sec) for sec in self.sections]
        self.total_pts = len(self.data)
        self.total_ctrl = self.n_ctrl * self.num_sections
        self.smoothing = smoothing
        self.regularization = regularization

        self.bending_energy: Optional[np.ndarray] = None
        penalty = regularization * np.eye(self.total_ctrl)
        if smoothing > 0:
            self.bending_energy = np.kron(
                np.eye(self.num_sections), bending_energy_matrix(self.knots, degree)
            )
            penalty += smoothing * self.bending_energy
        eigenvalues, eigenvectors = np.linalg.eigh(penalty)
        self.penalty_root = np.sqrt(np.maximum(eigenvalues, 0.0))[:, None] * eigenvectors.T

        self.C, self.d = build_constraints(
            self.sections, self.knots, degree, continuity, fix_junctions
        )

        self._cache_key: Optional[bytes] = None
        self._cache: Tuple = ()
        self.last_control_points: Optional[np.ndarray] = None
        self.last_rms_error = float("nan")

    def split(self, t_flat: np.ndarray) -> List[np.ndarray]:
        """Split a flat parameter vector into per-section arrays."""
        return np.split(t_flat, np.cumsum(self.section_sizes)[:-1])

    def _block_matrix(self, t_flat: np.ndarray, derivative: bool) -> np.ndarray:
        M = np.zeros((self.total_pts, self.total_ctrl))
        row = 0
        for s, t_sec in enumerate(self.split(t_flat)):
            col = s * self.n_ctrl
            block = (basis_derivative_matrix(t_sec, self.knots, self.degree) if derivative
                     else basis_matrix(t_sec, self.knots, self.degree))
            M[row:row + len(t_sec), col:col + self.n_ctrl] = block
            row += len(t_sec)
        return M

    def solve(
        self, t_flat: np.ndarray, with_derivatives: bool = False,
    ) -> Tuple[np.ndarray, np.ndarray, Optional[np.ndarray], KKTSolver]:
        """Return ``(N, P*, dN or None, kkt)`` at t, cached for the last t."""
        key = t_flat.tobytes()
        if self._cache_key == key and (not with_derivatives or self._cache[2] is not None):
            return self._cache

        N = self._block_matrix(t_flat, derivative=False)
        dN = self._block_matrix(t_flat, derivative=True) if with_derivatives else None

        A = N.T @ N
        if self.bending_energy is not None:
            A = A + self.smoothing * self.bending_energy
        kkt = KKTSolver(A, self.C, self.regularization)
        P = kkt.solve(N.T @ self.data, self.d)

        self._cache_key = key
        self._cache = (N, P, dN, kkt)
        return self._cache

    def control_points(self, t_flat: np.ndarray) -> np.ndarray:
        """Optimal stacked control points P*(t), shape (total_ctrl, dim)."""
        return self.solve(t_flat)[1]

    def residual(self, t_flat: np.ndarray) -> np.ndarray:
        """Data residuals then penalty residuals, each flattened point-major.

        Shape ``(dim * (total_pts + total_ctrl),)``. Also records
        ``last_control_points`` and the data-only ``last_rms_error``.
        """
        N, P, _, _ = self.solve(t_flat)
        data_residual = N @ P - self.data
        self.last_control_points = P
        self.last_rms_error = float(np.sqrt(np.sum(data_residual ** 2) / self.total_pts))
        return np.concatenate((data_residual.ravel(), (self.penalty_root @ P).ravel()))

    def jacobian(self, t_flat: np.ndarray) -> np.ndarray:
        """Exact derivative of :meth:`residual` w.r.t. t, shape (len(residual), total_pts).

        ``dr_i/dt_j = [i == j] dN_i P* + N_i dP*/dt_j`` for data rows and
        ``R dP*/dt_j`` for penalty rows.
        """
        N, P, dN, kkt = self.solve(t_flat, with_derivatives=True)
        n, dim = self.total_pts, self.dim
        tangent = dN @ P
        misfit = self.data - N @ P
        diagonal = np.arange(n)

        J_data = np.empty((n * dim, n))
        J_penalty = np.empty((self.total_ctrl * dim, n))
        for k in range(dim):
            # Column j is d(N'D - A P*)/dt_j for coordinate k (constraints do not depend on t).
            dP = kkt.solve(dN.T * misfit[:, k] - N.T * tangent[:, k])
            coupling = N @ dP
            coupling[diagonal, diagonal] += tangent[:, k]
            J_data[k::dim] = coupling
            J_penalty[k::dim] = self.penalty_root @ dP
        return np.vstack((J_data, J_penalty))
