"""
Gauss-Newton Variable Projection Optimizer
==========================================

True Variable Projection (VARPRO) with the reduced Jacobian for B-spline fitting.
This implementation provides quadratic convergence near the solution.

Mathematical Background
-----------------------
For the separable nonlinear least squares problem:

    min_{P, t} ||N(t)P - D||²

where P (control points) enters linearly and t (parameters) enters nonlinearly,
Variable Projection eliminates P by substitution:

    P*(t) = argmin_P ||N(t)P - D||² = (N'N)^{-1} N' D   (or KKT for constraints)

The reduced problem becomes:

    min_t φ(t) = ||r(t)||² = ||N(t)P*(t) - D||²

The key insight is that P* is an implicit function of t, so the Jacobian
of the residual r = N(t)P*(t) - D has two contributions:

    ∂r/∂t_j = ∂N/∂t_j · P* + N · ∂P*/∂t_j

The first term (∂N/∂t_j · P*) is the **direct effect**: changing t_j directly
changes the basis functions evaluated at point j.

The second term (N · ∂P*/∂t_j) is the **coupling effect**: changing t_j
changes the optimal P*, which affects ALL residuals through N.

Computing ∂P*/∂t_j requires differentiating the KKT conditions:

    [N'N  C'] [P*]   [N'D]
    [C    0 ] [λ ] = [d  ]

Differentiating w.r.t. t_j:

    [N'N  C'] [∂P*/∂t_j]   [∂(N'D)/∂t_j - ∂(N'N)/∂t_j · P*]
    [C    0 ] [∂λ/∂t_j ] = [0                              ]

Since N depends on t row-wise, ∂N/∂t_j only affects row j of N.

Implementation Details
----------------------
We use scipy.optimize.least_squares with method='lm' (Levenberg-Marquardt) or 'trf'
(Trust Region Reflective), providing the analytically computed Jacobian for
efficient convergence.

Key functions:
- _build_basis_and_derivatives: Compute N(t) and dN/dt for all points
- _solve_kkt_system: Solve for P* given N and constraints
- _compute_p_sensitivity: Compute ∂P*/∂t_j via KKT differentiation
- _compute_varpro_jacobian: Assemble the full reduced Jacobian

References
----------
- Golub & Pereyra (1973): "The Differentiation of Pseudo-Inverses and Nonlinear
  Least Squares Problems Whose Variables Separate"
- O'Leary & Rust (2013): "Variable projection for nonlinear least squares problems"
- Kaufman (1975): "A variable projection method for solving separable nonlinear
  least squares problems"
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Callable, List, Optional, Tuple, TYPE_CHECKING

import numpy as np
from scipy.interpolate import BSpline as ScipyBSpline
from scipy.optimize import least_squares
from scipy.linalg import lu_factor, lu_solve

from .base import AlgebraicOptimizer, RawOptimResult
from ..constraints import compute_derivative_constraint_coeffs

if TYPE_CHECKING:
    from ..models import (
        AirfoilData,
        ContinuityMode,
        OptimizationConfig,
        PointList,
        SplineConfig,
    )


# =============================================================================
# Exceptions
# =============================================================================

class _StopOptimization(Exception):
    """Raised inside residual/Jacobian to break out of scipy.optimize.least_squares.
    
    This is the only reliable way to stop least_squares early (e.g. cancel button,
    GUI early stopping). The last good state is stored before raising.
    """
    pass


# =============================================================================
# Configuration
# =============================================================================

@dataclass
class GNVarProConfig:
    """
    Configuration for Gauss-Newton Variable Projection optimizer.
    
    Attributes:
        max_iterations: Maximum Gauss-Newton iterations
        tol_grad: Gradient norm tolerance for convergence
        tol_step: Step size tolerance for convergence
        tol_cost: Cost function change tolerance
        regularization: Tikhonov regularization for numerical stability
        method: scipy.optimize.least_squares method ('lm', 'trf', or 'dogbox')
        use_exact_jacobian: If True, compute exact Jacobian; else use finite diff
        verbose: Verbosity level (0=silent, 1=summary, 2=per-iteration)
    """
    max_iterations: int = 50
    tol_grad: float = 1e-8
    tol_step: float = 1e-8
    tol_cost: float = 1e-8
    regularization: float = 1e-12
    smoothing_weight: float = 1e-3
    method: str = "lm"  # Levenberg-Marquardt is ideal for nonlinear least squares
    use_exact_jacobian: bool = True
    use_monotone_reparam: bool = True
    verbose: int = 0


# =============================================================================
# Monotone Reparameterization (softplus)
# =============================================================================

def _softplus(x: np.ndarray) -> np.ndarray:
    """Numerically stable softplus: log(1 + exp(x)). Always positive."""
    return np.where(x > 20.0, x, np.log1p(np.exp(np.clip(x, -500.0, 20.0))))


def _sigmoid(x: np.ndarray) -> np.ndarray:
    """Numerically stable sigmoid: 1/(1+exp(-x)). Derivative of softplus."""
    pos = x >= 0
    exp_neg = np.exp(-np.abs(x))
    return np.where(pos, 1.0 / (1.0 + exp_neg), exp_neg / (1.0 + exp_neg))


def _inverse_softplus(y: np.ndarray) -> np.ndarray:
    """Inverse of softplus: log(exp(y) - 1). Requires y > 0."""
    y_safe = np.maximum(y, 1e-15)
    return np.where(y_safe > 20.0, y_safe, np.log(np.expm1(np.clip(y_safe, 1e-15, 20.0))))


def _sections_t_to_eta(
    t_params: List[np.ndarray],
) -> Tuple[np.ndarray, List[int]]:
    """
    Convert per-section monotone t-values to flat unconstrained eta vector.
    
    For each section with n_s points, the n_s - 1 inter-point gaps are
    mapped through inverse-softplus to produce unconstrained eta values.
    
    Args:
        t_params: List of per-section t arrays (each sorted in [0,1])
        
    Returns:
        Tuple of (eta_flat, eta_sizes) where eta_sizes[i] = section_sizes[i] - 1
    """
    eta_sections = []
    eta_sizes = []
    for t_sec in t_params:
        deltas = np.diff(t_sec)
        deltas = np.maximum(deltas, 1e-15)  # ensure strictly positive
        eta_sec = _inverse_softplus(deltas)
        eta_sections.append(eta_sec)
        eta_sizes.append(len(eta_sec))
    return np.concatenate(eta_sections), eta_sizes


def _sections_eta_to_t(
    eta_flat: np.ndarray,
    section_sizes: List[int],
) -> Tuple[np.ndarray, List[np.ndarray]]:
    """
    Convert flat unconstrained eta to flat monotone t-values and per-section arrays.
    
    For each section, applies softplus to get positive gaps, then normalizes
    the cumulative sum to [0, 1].
    
    Args:
        eta_flat: Flat eta vector, length sum(section_sizes) - num_sections
        section_sizes: Number of data points per section
        
    Returns:
        Tuple of (t_flat, t_sections)
    """
    t_sections = []
    eta_offset = 0
    for n_s in section_sizes:
        n_eta = n_s - 1
        eta_sec = eta_flat[eta_offset:eta_offset + n_eta]
        eta_offset += n_eta
        
        deltas = _softplus(eta_sec)
        cumsum = np.cumsum(deltas)
        S = cumsum[-1]
        
        t_sec = np.empty(n_s)
        t_sec[0] = 0.0
        t_sec[1:] = cumsum / S
        t_sections.append(t_sec)
    
    return np.concatenate(t_sections), t_sections


def _build_reparam_jacobian_block(
    eta_sec: np.ndarray,
    t_sec: np.ndarray,
) -> np.ndarray:
    """
    Compute the Jacobian dt/deta for a single section.
    
    For the reparameterization t_k = cumsum(softplus(eta))_k / S:
    
        dt_k/deta_j = sigmoid(eta_j)/S * (1_{j<k} - t_k)
    
    Args:
        eta_sec: Eta values for this section, shape (n_s - 1,)
        t_sec: Resulting t values, shape (n_s,)
        
    Returns:
        G matrix of shape (n_s, n_s - 1)
    """
    n_s = len(t_sec)
    n_eta = len(eta_sec)
    
    sig = _sigmoid(eta_sec)  # (n_eta,)
    deltas = _softplus(eta_sec)
    S = np.sum(deltas)
    
    # indicator[k, j] = 1 if j < k (lower triangular, offset -1)
    indicator = np.tri(n_s, n_eta, k=-1)
    
    # G[k,j] = (sig[j] / S) * (indicator[k,j] - t[k])
    G = (sig / S)[np.newaxis, :] * (indicator - t_sec[:, np.newaxis])
    
    return G


# =============================================================================
# Bending Energy Matrix (smoothness regularization)
# =============================================================================

def _build_bending_energy_matrix(
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
    quad_order: int = 8,
) -> np.ndarray:
    """
    Build the bending energy Gram matrix S for a B-spline basis.
    
    S[i,j] = int_0^1 B_i''(t) * B_j''(t) dt
    
    When used as a regularizer P^T S P, this penalizes the integrated
    squared second derivative of the curve (bending energy), preventing
    loops and oscillations in the control polygon.
    
    Uses Gauss-Legendre quadrature per knot span for accurate integration.
    
    Args:
        knots: Knot vector
        degree: Spline degree
        n_ctrl: Number of control points
        quad_order: Quadrature points per knot span
        
    Returns:
        Symmetric positive semi-definite matrix S of shape (n_ctrl, n_ctrl)
    """
    if degree < 2:
        return np.zeros((n_ctrl, n_ctrl))
    
    # Get Gauss-Legendre nodes and weights on [-1, 1]
    gl_nodes, gl_weights = np.polynomial.legendre.leggauss(quad_order)
    
    S = np.zeros((n_ctrl, n_ctrl))
    
    # Build second-derivative splines for each basis function
    d2_splines = []
    for j in range(n_ctrl):
        coeffs = np.zeros(n_ctrl)
        coeffs[j] = 1.0
        basis = ScipyBSpline(knots, coeffs, degree, extrapolate=False)
        d2_splines.append(basis.derivative(nu=2))
    
    # Integrate over each knot span
    unique_knots = np.unique(knots)
    for i_span in range(len(unique_knots) - 1):
        a = unique_knots[i_span]
        b = unique_knots[i_span + 1]
        if b - a < 1e-14:
            continue
        
        # Map quadrature points from [-1,1] to [a,b]
        half = 0.5 * (b - a)
        mid = 0.5 * (a + b)
        t_quad = mid + half * gl_nodes
        w_quad = gl_weights * half  # Jacobian of the mapping
        
        # Evaluate all second-derivative basis functions at quadrature points
        d2_vals = np.zeros((len(t_quad), n_ctrl))
        for j in range(n_ctrl):
            d2_vals[:, j] = d2_splines[j](t_quad)
        
        # S += d2_vals^T @ diag(w) @ d2_vals
        S += d2_vals.T @ (d2_vals * w_quad[:, np.newaxis])
    
    # Normalize so that trace(S) = n_ctrl.
    # This makes the smoothing weight interpretable: lambda=1e-3 means
    # the smoothing term is ~0.1% of the data term (trace(N'N) ~ n_pts).
    tr = np.trace(S)
    if tr > 1e-15:
        S *= n_ctrl / tr
    
    return S


def _build_block_bending_energy(
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
    num_sections: int,
    quad_order: int = 8,
) -> np.ndarray:
    """
    Build block-diagonal bending energy matrix for multiple sections.
    
    Each section gets the same S matrix on its diagonal block.
    
    Args:
        knots: Knot vector (shared across sections)
        degree: Spline degree
        n_ctrl: Number of control points per section
        num_sections: Number of sections
        quad_order: Quadrature points per knot span
        
    Returns:
        Block-diagonal matrix of shape (total_ctrl, total_ctrl)
    """
    S_single = _build_bending_energy_matrix(knots, degree, n_ctrl, quad_order)
    total_ctrl = n_ctrl * num_sections
    S_full = np.zeros((total_ctrl, total_ctrl))
    
    for s in range(num_sections):
        offset = s * n_ctrl
        S_full[offset:offset + n_ctrl, offset:offset + n_ctrl] = S_single
    
    return S_full


# =============================================================================
# Basis Functions and Derivatives
# =============================================================================

def _build_basis_matrix(
    t_values: np.ndarray,
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
) -> np.ndarray:
    """
    Build the B-spline basis matrix N for given parameter values.
    
    N[i, j] = B_j(t_i) where B_j is the j-th basis function.
    
    Args:
        t_values: Parameter values, shape (n_pts,)
        knots: Knot vector
        degree: Spline degree
        n_ctrl: Number of control points
        
    Returns:
        Basis matrix N of shape (n_pts, n_ctrl)
    """
    t_clamped = np.clip(t_values, 0.0, 1.0)
    
    try:
        N = ScipyBSpline.design_matrix(t_clamped, knots, degree).toarray()
        return N
    except AttributeError:
        pass
    
    # Manual construction fallback
    n_pts = len(t_values)
    N = np.zeros((n_pts, n_ctrl))
    for j in range(n_ctrl):
        coeffs = np.zeros(n_ctrl)
        coeffs[j] = 1.0
        basis = ScipyBSpline(knots, coeffs, degree, extrapolate=False)
        N[:, j] = basis(t_clamped)
    
    return N


def _build_basis_derivatives(
    t_values: np.ndarray,
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
) -> np.ndarray:
    """
    Compute the derivatives of basis functions w.r.t. parameter t.
    
    dN[i, j] = dB_j(t_i)/dt where B_j is the j-th basis function.
    
    Args:
        t_values: Parameter values, shape (n_pts,)
        knots: Knot vector
        degree: Spline degree
        n_ctrl: Number of control points
        
    Returns:
        Basis derivative matrix dN of shape (n_pts, n_ctrl)
    """
    t_clamped = np.clip(t_values, 0.0, 1.0)
    n_pts = len(t_values)
    dN = np.zeros((n_pts, n_ctrl))
    
    # Create the derivative spline for each basis function
    for j in range(n_ctrl):
        coeffs = np.zeros(n_ctrl)
        coeffs[j] = 1.0
        basis = ScipyBSpline(knots, coeffs, degree, extrapolate=False)
        # Take derivative (returns a BSpline of degree-1)
        basis_deriv = basis.derivative(nu=1)
        dN[:, j] = basis_deriv(t_clamped)
    
    return dN


def _build_basis_second_derivatives(
    t_values: np.ndarray,
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
) -> np.ndarray:
    """
    Compute the second derivatives of basis functions w.r.t. parameter t.
    
    d2N[i, j] = d²B_j(t_i)/dt² where B_j is the j-th basis function.
    
    Args:
        t_values: Parameter values, shape (n_pts,)
        knots: Knot vector
        degree: Spline degree
        n_ctrl: Number of control points
        
    Returns:
        Basis second derivative matrix d2N of shape (n_pts, n_ctrl)
    """
    t_clamped = np.clip(t_values, 0.0, 1.0)
    n_pts = len(t_values)
    d2N = np.zeros((n_pts, n_ctrl))
    
    if degree < 2:
        return d2N  # Second derivative is zero for linear splines
    
    for j in range(n_ctrl):
        coeffs = np.zeros(n_ctrl)
        coeffs[j] = 1.0
        basis = ScipyBSpline(knots, coeffs, degree, extrapolate=False)
        basis_deriv2 = basis.derivative(nu=2)
        d2N[:, j] = basis_deriv2(t_clamped)
    
    return d2N


# =============================================================================
# KKT System Solver
# =============================================================================

class KKTSolver:
    """
    Solver for the constrained least-squares KKT system.
    
    Caches the LU factorization for efficient repeated solves.
    
    The KKT system is:
        [N'N  C'] [P]   [N'D]
        [C    0 ] [λ] = [d  ]
    """
    
    def __init__(
        self,
        NtN: np.ndarray,
        C: Optional[np.ndarray],
        reg: float = 1e-12,
    ):
        """
        Initialize the KKT solver.
        
        Args:
            NtN: Normal matrix N'N, shape (n_ctrl, n_ctrl)
            C: Constraint matrix, shape (n_c, n_ctrl), or None
            reg: Regularization for numerical stability
        """
        self.n_ctrl = NtN.shape[0]
        self.n_c = 0 if C is None else C.shape[0]
        
        # Build KKT matrix
        size = self.n_ctrl + self.n_c
        self.KKT = np.zeros((size, size))
        self.KKT[:self.n_ctrl, :self.n_ctrl] = NtN + reg * np.eye(self.n_ctrl)
        
        if C is not None and self.n_c > 0:
            self.KKT[:self.n_ctrl, self.n_ctrl:] = C.T
            self.KKT[self.n_ctrl:, :self.n_ctrl] = C
        
        # LU factorization for efficient repeated solves
        self.lu, self.piv = lu_factor(self.KKT)
    
    def solve(self, NtD: np.ndarray, d: Optional[np.ndarray] = None) -> np.ndarray:
        """
        Solve the KKT system for control points.
        
        Args:
            NtD: Right-hand side N'D, shape (n_ctrl,) or (n_ctrl, 2)
            d: Constraint values, shape (n_c,) or (n_c, 2), or None
            
        Returns:
            Control points P, shape (n_ctrl,) or (n_ctrl, 2)
        """
        if NtD.ndim == 1:
            rhs = np.zeros(self.n_ctrl + self.n_c)
            rhs[:self.n_ctrl] = NtD
            if d is not None and self.n_c > 0:
                rhs[self.n_ctrl:] = d
            
            sol = lu_solve((self.lu, self.piv), rhs)
            return sol[:self.n_ctrl]
        else:
            # Handle 2D case (x and y coordinates)
            rhs_x = np.zeros(self.n_ctrl + self.n_c)
            rhs_y = np.zeros(self.n_ctrl + self.n_c)
            rhs_x[:self.n_ctrl] = NtD[:, 0]
            rhs_y[:self.n_ctrl] = NtD[:, 1]
            
            if d is not None and self.n_c > 0:
                rhs_x[self.n_ctrl:] = d[:, 0] if d.ndim > 1 else d
                rhs_y[self.n_ctrl:] = d[:, 1] if d.ndim > 1 else d
            
            sol_x = lu_solve((self.lu, self.piv), rhs_x)
            sol_y = lu_solve((self.lu, self.piv), rhs_y)
            
            return np.column_stack([sol_x[:self.n_ctrl], sol_y[:self.n_ctrl]])

    def solve_batched(self, RHS: np.ndarray) -> np.ndarray:
        """
        Solve the KKT system for multiple right-hand sides at once.
        
        Uses the cached LU factorization to solve K @ X = RHS for X,
        leveraging LAPACK's batched triangular solve for efficiency.
        
        Args:
            RHS: Right-hand side matrix, shape (n_ctrl + n_c, k)
                 where k is the number of right-hand sides
                 
        Returns:
            Solution matrix X[:n_ctrl, :], shape (n_ctrl, k)
        """
        sol = lu_solve((self.lu, self.piv), RHS)
        return sol[:self.n_ctrl, :]


# =============================================================================
# Control Point Sensitivity (∂P*/∂t_j)
# =============================================================================

def _compute_p_sensitivity_single(
    j: int,
    N: np.ndarray,
    dN_j: np.ndarray,
    P_star: np.ndarray,
    D: np.ndarray,
    kkt_solver: KKTSolver,
) -> np.ndarray:
    """
    Compute ∂P*/∂t_j for a single parameter t_j.
    
    From differentiating the KKT conditions:
    
        [N'N  C'] [∂P*/∂t_j]   [∂(N'D)/∂t_j - ∂(N'N)/∂t_j · P*]
        [C    0 ] [∂λ/∂t_j ] = [0                              ]
    
    Since N depends on t row-wise, ∂N/∂t_j only affects row j:
        - ∂N/∂t_j is zero except for row j which equals dN_j (the derivative at t_j)
    
    The RHS simplifies to:
        ∂(N'D)/∂t_j = dN_j' · D[j]  (outer product contribution)
        ∂(N'N)/∂t_j · P* = (dN_j' · N[j] + N[j]' · dN_j) · P*
                        = dN_j' · (N[j] · P*) + N[j]' · (dN_j · P*)
    
    Since N[j] and dN_j are row vectors:
        N[j] · P* is scalar = curve point at t_j (component-wise)
        dN_j · P* is scalar = curve derivative at t_j (component-wise)
    
    Args:
        j: Index of the parameter t_j
        N: Basis matrix, shape (n_pts, n_ctrl)
        dN_j: Derivative of basis functions at t_j, shape (n_ctrl,)
        P_star: Optimal control points, shape (n_ctrl, 2)
        D: Data points, shape (n_pts, 2)
        kkt_solver: Pre-factored KKT solver
        
    Returns:
        ∂P*/∂t_j, shape (n_ctrl, 2)
    """
    n_ctrl = N.shape[1]
    
    # N[j] is row j of basis matrix, shape (n_ctrl,)
    N_j = N[j, :]
    
    # For each coordinate (x, y):
    # RHS = dN_j' · D[j] - dN_j' · (N[j] · P*) - N[j]' · (dN_j · P*)
    #     = dN_j' · (D[j] - N[j] · P*) - N[j]' · (dN_j · P*)
    #     = dN_j' · r[j] - N[j]' · (dN_j · P*)
    # where r[j] = D[j] - N[j] · P* is the residual at point j
    
    # Residual at point j: r[j] = D[j] - curve(t_j)
    curve_j = N_j @ P_star  # shape (2,)
    r_j = D[j] - curve_j    # shape (2,)
    
    # Curve derivative at t_j: dC/dt = dN_j · P*
    dCurve_j = dN_j @ P_star  # shape (2,)
    
    # Build RHS for x and y
    # RHS_x = dN_j * r_j[0] - N_j * dCurve_j[0]
    # RHS_y = dN_j * r_j[1] - N_j * dCurve_j[1]
    rhs = np.zeros((n_ctrl, 2))
    rhs[:, 0] = dN_j * r_j[0] - N_j * dCurve_j[0]
    rhs[:, 1] = dN_j * r_j[1] - N_j * dCurve_j[1]
    
    # Solve KKT system with zero constraint RHS (constraints don't depend on t)
    d_zeros = np.zeros((kkt_solver.n_c, 2)) if kkt_solver.n_c > 0 else None
    dP_dtj = kkt_solver.solve(rhs, d_zeros)
    
    return dP_dtj


# =============================================================================
# VarPro Residual and Jacobian
# =============================================================================

class VarProProblem:
    """
    Encapsulates the Variable Projection problem for scipy.optimize.least_squares.
    
    Manages the computation of residuals and the reduced Jacobian.
    """
    
    def __init__(
        self,
        sections_data: List[np.ndarray],
        knots: np.ndarray,
        degree: int,
        n_ctrl: int,
        continuity: "ContinuityMode",
        free_junctions: bool,
        reg: float = 1e-12,
        smoothing_weight: float = 1e-4,
    ):
        """
        Initialize the VarPro problem.
        
        Args:
            sections_data: List of data point arrays per section
            knots: Knot vector
            degree: Spline degree
            n_ctrl: Number of control points per section
            continuity: Continuity mode at junctions
            free_junctions: Whether junction positions are free to optimize
            reg: Regularization parameter
            smoothing_weight: Weight for bending energy smoothing (0 = disabled)
        """
        self.sections_data = sections_data
        self.knots = knots
        self.degree = degree
        self.n_ctrl = n_ctrl
        self.continuity = continuity
        self.free_junctions = free_junctions
        self.reg = reg
        
        self.num_sections = len(sections_data)
        self.section_sizes = [len(sec) for sec in sections_data]
        self.total_pts = sum(self.section_sizes)
        self.total_ctrl = n_ctrl * self.num_sections
        
        # Bending energy matrix (precomputed, independent of t)
        self.smoothing_weight = smoothing_weight
        if smoothing_weight > 0:
            self._S = _build_block_bending_energy(
                knots, degree, n_ctrl, self.num_sections
            )
        else:
            self._S = None
        
        # Cache for constraint matrix (doesn't depend on t)
        self._C = None
        self._d = None
        self._constraints_built = False
    
    def _build_constraints(self, sections_data: List[np.ndarray]) -> Tuple[Optional[np.ndarray], Optional[np.ndarray]]:
        """
        Build constraint matrix and values.
        
        Returns:
            Tuple of (C, d) constraint matrix and values
        """
        if self._constraints_built:
            return self._C, self._d
        
        from ..models import ContinuityMode
        
        C_rows = []
        d_rows = []
        
        # First section P[0] = TE start (first data point)
        row = np.zeros(self.total_ctrl)
        row[0] = 1.0
        C_rows.append(row)
        d_rows.append(sections_data[0][0])
        
        # Last section P[-1] = TE end (last data point)
        row = np.zeros(self.total_ctrl)
        row[-1] = 1.0
        C_rows.append(row)
        d_rows.append(sections_data[-1][-1])
        
        # Junction constraints
        for j in range(self.num_sections - 1):
            junction_pt = sections_data[j][-1]  # Last point of section j
            
            ctrl_offset_j = j * self.n_ctrl
            ctrl_offset_j1 = (j + 1) * self.n_ctrl
            
            idx_end_j = ctrl_offset_j + self.n_ctrl - 1
            idx_start_j1 = ctrl_offset_j1
            
            # Position continuity: P_j[-1] = P_{j+1}[0]
            row = np.zeros(self.total_ctrl)
            row[idx_end_j] = 1.0
            row[idx_start_j1] = -1.0
            C_rows.append(row)
            d_rows.append(np.array([0.0, 0.0]))
            
            if not self.free_junctions:
                # Fix junction position
                row = np.zeros(self.total_ctrl)
                row[idx_end_j] = 1.0
                C_rows.append(row)
                d_rows.append(junction_pt)
            
            # G1 continuity
            if self.continuity in (ContinuityMode.G1, ContinuityMode.G2, ContinuityMode.G3):
                coef_end_c1, coef_start_c1 = compute_derivative_constraint_coeffs(
                    self.knots, self.n_ctrl, self.degree, 1
                )
                
                idx_nm1_j = ctrl_offset_j + self.n_ctrl - 2
                idx_1_j1 = ctrl_offset_j1 + 1
                
                row = np.zeros(self.total_ctrl)
                row[idx_nm1_j] = coef_end_c1[0]
                row[idx_end_j] = coef_end_c1[1]
                row[idx_start_j1] = -coef_start_c1[0]
                row[idx_1_j1] = -coef_start_c1[1]
                C_rows.append(row)
                d_rows.append(np.array([0.0, 0.0]))
            
            # G2 continuity
            if self.continuity in (ContinuityMode.G2, ContinuityMode.G3) and self.n_ctrl >= 3:
                coef_end_c2, coef_start_c2 = compute_derivative_constraint_coeffs(
                    self.knots, self.n_ctrl, self.degree, 2
                )
                
                idx_nm1_j = ctrl_offset_j + self.n_ctrl - 2
                idx_nm2_j = ctrl_offset_j + self.n_ctrl - 3
                idx_1_j1 = ctrl_offset_j1 + 1
                idx_2_j1 = ctrl_offset_j1 + 2
                
                row = np.zeros(self.total_ctrl)
                row[idx_nm2_j] = coef_end_c2[0]
                row[idx_nm1_j] = coef_end_c2[1]
                row[idx_end_j] = coef_end_c2[2]
                row[idx_start_j1] = -coef_start_c2[0]
                row[idx_1_j1] = -coef_start_c2[1]
                row[idx_2_j1] = -coef_start_c2[2]
                C_rows.append(row)
                d_rows.append(np.array([0.0, 0.0]))
            
            # G3 continuity
            if self.continuity == ContinuityMode.G3 and self.n_ctrl >= 4:
                coef_end_c3, coef_start_c3 = compute_derivative_constraint_coeffs(
                    self.knots, self.n_ctrl, self.degree, 3
                )
                
                idx_nm1_j = ctrl_offset_j + self.n_ctrl - 2
                idx_nm2_j = ctrl_offset_j + self.n_ctrl - 3
                idx_nm3_j = ctrl_offset_j + self.n_ctrl - 4
                idx_1_j1 = ctrl_offset_j1 + 1
                idx_2_j1 = ctrl_offset_j1 + 2
                idx_3_j1 = ctrl_offset_j1 + 3
                
                row = np.zeros(self.total_ctrl)
                row[idx_nm3_j] = coef_end_c3[0]
                row[idx_nm2_j] = coef_end_c3[1]
                row[idx_nm1_j] = coef_end_c3[2]
                row[idx_end_j] = coef_end_c3[3]
                row[idx_start_j1] = -coef_start_c3[0]
                row[idx_1_j1] = -coef_start_c3[1]
                row[idx_2_j1] = -coef_start_c3[2]
                row[idx_3_j1] = -coef_start_c3[3]
                C_rows.append(row)
                d_rows.append(np.array([0.0, 0.0]))
        
        self._C = np.array(C_rows) if C_rows else None
        self._d = np.array(d_rows) if d_rows else None
        self._constraints_built = True
        
        return self._C, self._d
    
    def flatten_t(self, t_params: List[np.ndarray]) -> np.ndarray:
        """Flatten per-section t-values to a single vector."""
        return np.concatenate(t_params)
    
    def unflatten_t(self, t_flat: np.ndarray) -> List[np.ndarray]:
        """Unflatten t-vector back to per-section arrays."""
        t_params = []
        offset = 0
        for size in self.section_sizes:
            t_params.append(t_flat[offset:offset + size])
            offset += size
        return t_params
    
    def _build_basis_matrices(
        self, t_flat: np.ndarray, with_derivatives: bool = False
    ) -> Tuple[np.ndarray, np.ndarray, Optional[np.ndarray], KKTSolver]:
        """
        Build basis matrices, solve KKT, and optionally compute derivatives.
        
        Caches results so that compute_residual and compute_jacobian called
        at the same t_flat share the expensive computation.
        
        Returns:
            Tuple of (N_full, P_star, dN_full_or_None, kkt_solver)
        """
        t_key = t_flat.tobytes()
        need_derivs = with_derivatives
        
        # Check cache
        if (hasattr(self, '_cache_key') and self._cache_key == t_key
                and (not need_derivs or self._cache_dN is not None)):
            return self._cache_N, self._cache_P, self._cache_dN, self._cache_kkt
        
        t_params = self.unflatten_t(t_flat)
        
        # Build block-diagonal basis matrix (and derivatives if needed)
        N_full = np.zeros((self.total_pts, self.total_ctrl))
        dN_full = np.zeros((self.total_pts, self.total_ctrl)) if need_derivs else None
        
        pts_offset = 0
        for sec_idx, t_sec in enumerate(t_params):
            n_pts = self.section_sizes[sec_idx]
            ctrl_offset = sec_idx * self.n_ctrl
            
            N_sec = _build_basis_matrix(t_sec, self.knots, self.degree, self.n_ctrl)
            N_full[pts_offset:pts_offset + n_pts, ctrl_offset:ctrl_offset + self.n_ctrl] = N_sec
            
            if need_derivs:
                dN_sec = _build_basis_derivatives(t_sec, self.knots, self.degree, self.n_ctrl)
                dN_full[pts_offset:pts_offset + n_pts, ctrl_offset:ctrl_offset + self.n_ctrl] = dN_sec
            
            pts_offset += n_pts
        
        # Get constraints (cached internally)
        C, d = self._build_constraints(self.sections_data)
        
        # Build and factorize KKT system
        NtN = N_full.T @ N_full
        
        # Add bending energy smoothing: N'N + λS
        if self._S is not None and self.smoothing_weight > 0:
            NtN = NtN + self.smoothing_weight * self._S
        
        kkt_solver = KKTSolver(NtN, C, self.reg)
        
        # Solve for optimal control points P*
        all_data = np.vstack(self.sections_data)
        NtD = N_full.T @ all_data
        d_vals = d if d is not None else None
        P_star = kkt_solver.solve(NtD, d_vals)
        
        # Cache results
        self._cache_key = t_key
        self._cache_N = N_full
        self._cache_P = P_star
        self._cache_dN = dN_full
        self._cache_kkt = kkt_solver
        
        return N_full, P_star, dN_full, kkt_solver
    
    def compute_residual(self, t_flat: np.ndarray) -> np.ndarray:
        """
        Compute the residual vector r = N(t)P*(t) - D.
        
        Args:
            t_flat: Flattened parameter values, shape (total_pts,)
            
        Returns:
            Residual vector, shape (2 * total_pts,) - interleaved (x, y) residuals
        """
        N_full, P_star, _, _ = self._build_basis_matrices(t_flat)
        all_data = np.vstack(self.sections_data)
        
        # Compute residual: r = N @ P* - D
        residual_2d = N_full @ P_star - all_data  # (n, 2)
        
        # Store for callback access
        self._last_P_star = P_star
        self._last_rms_error = float(np.sqrt(
            np.sum(residual_2d[:, 0]**2 + residual_2d[:, 1]**2) / self.total_pts
        ))
        
        # Interleaved: [r_x_0, r_y_0, r_x_1, r_y_1, ...]
        return residual_2d.ravel()
    
    def compute_jacobian(self, t_flat: np.ndarray) -> np.ndarray:
        """
        Compute the VarPro Jacobian ∂r/∂t.
        
        J[2*i, j] = ∂r_x_i/∂t_j
        J[2*i+1, j] = ∂r_y_i/∂t_j
        
        The Jacobian has the structure:
            ∂r_i/∂t_j = δ_{ij} * dN_i · P* + N_i · ∂P*/∂t_j
        
        where:
            - δ_{ij} is Kronecker delta (only direct effect when i=j)
            - dN_i is the derivative of basis functions at point i
            - ∂P*/∂t_j is computed via KKT differentiation
        
        Args:
            t_flat: Flattened parameter values, shape (total_pts,)
            
        Returns:
            Jacobian matrix, shape (2 * total_pts, total_pts)
        """
        # Reuse cached N_full/P_star from compute_residual if same t
        N_full, P_star, dN_full, kkt_solver = self._build_basis_matrices(
            t_flat, with_derivatives=True
        )
        all_data = np.vstack(self.sections_data)
        
        n = self.total_pts
        m = self.total_ctrl
        n_c = kkt_solver.n_c
        kkt_size = m + n_c
        
        # Precompute curve derivatives at all points: dN @ P* → (n, 2)
        direct_all = dN_full @ P_star  # shape (n, 2)
        
        # Precompute residuals at all points
        r_all = all_data - N_full @ P_star  # shape (n, 2)
        
        # --- Batched sensitivity: build all n RHS columns at once ---
        # For each t_j, the KKT RHS (ctrl block) is:
        #   rhs_x[:, j] = dN_full[j, :] * r_all[j, 0] - N_full[j, :] * direct_all[j, 0]
        #   rhs_y[:, j] = dN_full[j, :] * r_all[j, 1] - N_full[j, :] * direct_all[j, 1]
        # Vectorized: dN^T * diag(r_x) - N^T * diag(dC_x), shape (m, n)
        RHS_x = dN_full.T * r_all[:, 0] - N_full.T * direct_all[:, 0]  # (m, n)
        RHS_y = dN_full.T * r_all[:, 1] - N_full.T * direct_all[:, 1]  # (m, n)
        
        # Pad with zeros for constraint rows, shape (kkt_size, n)
        RHS_full_x = np.zeros((kkt_size, n))
        RHS_full_y = np.zeros((kkt_size, n))
        RHS_full_x[:m, :] = RHS_x
        RHS_full_y[:m, :] = RHS_y
        
        # Single batched KKT solve for all sensitivities
        dP_all_x = kkt_solver.solve_batched(RHS_full_x)  # (m, n)
        dP_all_y = kkt_solver.solve_batched(RHS_full_y)  # (m, n)
        
        # --- Batched coupling: N @ dP_all for all columns at once ---
        coupling_x = N_full @ dP_all_x  # (n, n)
        coupling_y = N_full @ dP_all_y  # (n, n)
        
        # --- Assemble Jacobian: interleave x/y rows ---
        J = np.zeros((2 * n, n))
        J[0::2, :] = coupling_x  # coupling x: rows 0,2,4,...
        J[1::2, :] = coupling_y  # coupling y: rows 1,3,5,...
        
        # Add direct (diagonal) term: only affects row 2j and 2j+1 for column j
        diag_idx = np.arange(n)
        J[2 * diag_idx, diag_idx] += direct_all[:, 0]
        J[2 * diag_idx + 1, diag_idx] += direct_all[:, 1]
        
        return J
    
    def compute_optimal_control_points(self, t_flat: np.ndarray) -> np.ndarray:
        """
        Compute optimal control points P*(t) for given parameters.
        
        Args:
            t_flat: Flattened parameter values
            
        Returns:
            Control points, shape (total_ctrl, 2)
        """
        t_params = self.unflatten_t(t_flat)
        
        # Build block-diagonal basis matrix
        N_full = np.zeros((self.total_pts, self.total_ctrl))
        pts_offset = 0
        for sec_idx, t_sec in enumerate(t_params):
            n_pts = self.section_sizes[sec_idx]
            ctrl_offset = sec_idx * self.n_ctrl
            
            N_sec = _build_basis_matrix(t_sec, self.knots, self.degree, self.n_ctrl)
            N_full[pts_offset:pts_offset + n_pts, ctrl_offset:ctrl_offset + self.n_ctrl] = N_sec
            pts_offset += n_pts
        
        all_data = np.vstack(self.sections_data)
        C, d = self._build_constraints(self.sections_data)
        
        NtN = N_full.T @ N_full
        
        # Add bending energy smoothing (consistent with _build_basis_matrices)
        if self._S is not None and self.smoothing_weight > 0:
            NtN = NtN + self.smoothing_weight * self._S
        
        kkt_solver = KKTSolver(NtN, C, self.reg)
        
        NtD = N_full.T @ all_data
        d_vals = d if d is not None else None
        return kkt_solver.solve(NtD, d_vals)


# =============================================================================
# Main GN-VarPro Optimizer Class
# =============================================================================

@dataclass
class GNVarProOptimizer(AlgebraicOptimizer):
    """
    Gauss-Newton Variable Projection optimizer for B-spline fitting.
    
    Uses the true VarPro formulation with the reduced Jacobian computed
    analytically, providing quadratic convergence near the solution.
    
    Key features:
        - True Variable Projection: eliminates linear variables analytically
        - Exact reduced Jacobian: ∂r/∂t with coupling through ∂P*/∂t
        - Levenberg-Marquardt algorithm via scipy.optimize.least_squares
        - Full support for continuity constraints (G0/G1/G2/G3)
    
    Example:
        >>> optimizer = GNVarProOptimizer(config=GNVarProConfig(max_iterations=30))
        >>> result = optimizer.fit(spline_config, opt_config, airfoil)
    """
    
    config: GNVarProConfig = field(default_factory=GNVarProConfig)
    
    @property
    def name(self) -> str:
        return "GN-VarPro"
    
    def fit(
        self,
        spline_config: "SplineConfig",
        opt_config: "OptimizationConfig",
        airfoil: "AirfoilData",
        callback: Optional[Callable[[np.ndarray, float], bool]] = None,
    ) -> RawOptimResult:
        """
        Fit splines using Gauss-Newton Variable Projection.
        
        Algorithm:
        1. Initialize t-values with centripetal parameterization
        2. Use scipy.optimize.least_squares with VarPro residual and Jacobian
        3. Extract optimal control points from final t-values
        
        Args:
            spline_config: Spline configuration
            opt_config: Optimization configuration
            airfoil: Airfoil data to fit
            callback: Optional callback(x, error) called each iteration.
                      Return True to stop early.
                      
        Returns:
            RawOptimResult with fitted control points and error
        """
        from ...geometry import centripetal_parametrize
        from ...spline.spline import create_open_uniform_knots
        
        sections = [list(sec) for sec in airfoil.sections]
        n_ctrl = spline_config.num_control_points
        degree = spline_config.degree
        knots = create_open_uniform_knots(degree, n_ctrl)
        num_sections = len(sections)
        
        # Prepare section data as numpy arrays
        sections_data = [np.array(sec, dtype=np.float64) for sec in sections]
        
        # Initialize t-values with centripetal parameterization (better than arc-length)
        if opt_config.custom_parameters is not None:
            t_params = [np.array(p, dtype=np.float64) for p in opt_config.custom_parameters]
        else:
            t_params = [
                np.array(centripetal_parametrize(sec), dtype=np.float64)
                for sec in sections
            ]
        
        # Create VarPro problem
        problem = VarProProblem(
            sections_data=sections_data,
            knots=knots,
            degree=degree,
            n_ctrl=n_ctrl,
            continuity=spline_config.continuity,
            free_junctions=opt_config.optimize_le_position,
            reg=self.config.regularization,
            smoothing_weight=self.config.smoothing_weight,
        )
        
        # Flatten initial t-values
        t0 = problem.flatten_t(t_params)
        
        # Track evaluations and embed callback in residual function
        eval_count = [0]
        last_state = [None]  # Last good parameter vector for recovery after _StopOptimization
        
        # Get max iterations
        max_iters = opt_config.max_iterations if opt_config.max_iterations > 0 else self.config.max_iterations
        
        if self.config.use_monotone_reparam:
            # --- Monotone reparameterization path ---
            # Optimize unconstrained eta (softplus gaps) instead of bounded t.
            # Benefits: structural monotonicity, no bound clipping artifacts,
            # true Levenberg-Marquardt (no bounds needed), fixed endpoints.
            
            eta0, eta_sizes = _sections_t_to_eta(t_params)
            
            def residual_eta(eta_flat):
                """Residual in eta-space: eta -> t -> VarPro residual."""
                t_flat, _ = _sections_eta_to_t(eta_flat, problem.section_sizes)
                r = problem.compute_residual(t_flat)
                eval_count[0] += 1
                
                # Save last good state for recovery after _StopOptimization
                last_state[0] = eta_flat.copy()
                
                if callback is not None:
                    flat_vars = problem._last_P_star.ravel()
                    should_stop = callback(flat_vars, problem._last_rms_error)
                    if should_stop:
                        raise _StopOptimization()
                
                return r
            
            def jacobian_eta(eta_flat):
                """Jacobian in eta-space: J_eta = J_t @ G (chain rule)."""
                t_flat, t_sections = _sections_eta_to_t(eta_flat, problem.section_sizes)
                J_t = problem.compute_jacobian(t_flat)
                
                # Build per-section reparam Jacobian blocks and apply chain rule
                n_total = problem.total_pts
                n_eta_total = len(eta_flat)
                J_eta = np.zeros((2 * n_total, n_eta_total))
                
                t_offset = 0
                eta_offset = 0
                sec_eta_offset = 0
                for s, n_s in enumerate(problem.section_sizes):
                    n_eta_s = n_s - 1
                    eta_sec = eta_flat[sec_eta_offset:sec_eta_offset + n_eta_s]
                    G_s = _build_reparam_jacobian_block(eta_sec, t_sections[s])
                    
                    # J_t[:, t_offset:t_offset+n_s] @ G_s -> J_eta[:, eta_offset:eta_offset+n_eta_s]
                    J_eta[:, eta_offset:eta_offset + n_eta_s] = (
                        J_t[:, t_offset:t_offset + n_s] @ G_s
                    )
                    
                    t_offset += n_s
                    eta_offset += n_eta_s
                    sec_eta_offset += n_eta_s
                
                return J_eta
            
            jac = jacobian_eta if self.config.use_exact_jacobian else '2-point'
            
            try:
                result = least_squares(
                    residual_eta,
                    eta0,
                    jac=jac,
                    method='lm',  # True LM — no bounds needed
                    ftol=self.config.tol_cost,
                    xtol=1e-15,  # Effectively disabled (LM requires > eps)
                    gtol=1e-15,  # Effectively disabled (LM requires > eps)
                    max_nfev=max_iters * (len(eta0) + 1),
                    verbose=self.config.verbose,
                )
                
                t_final, _ = _sections_eta_to_t(result.x, problem.section_sizes)
                nit = eval_count[0]
                
            except _StopOptimization:
                # Cancelled or early-stopped via callback — use last good state
                if last_state[0] is not None:
                    t_final, _ = _sections_eta_to_t(last_state[0], problem.section_sizes)
                else:
                    t_final = t0
                nit = eval_count[0]
                
            except Exception as e:
                if self.config.verbose > 0:
                    print(f"GN-VarPro (monotone) optimization failed: {e}")
                t_final = t0
                nit = 0
        
        else:
            # --- Original bounded t path ---
            bounds_lower = np.zeros(len(t0))
            bounds_upper = np.ones(len(t0))
            
            def residual_with_callback(t_flat):
                """Residual function with embedded callback for error progression."""
                r = problem.compute_residual(t_flat)
                eval_count[0] += 1
                
                # Save last good state for recovery after _StopOptimization
                last_state[0] = t_flat.copy()
                
                if callback is not None:
                    flat_vars = problem._last_P_star.ravel()
                    should_stop = callback(flat_vars, problem._last_rms_error)
                    if should_stop:
                        raise _StopOptimization()
                
                return r
            
            jac = problem.compute_jacobian if self.config.use_exact_jacobian else '2-point'
            
            try:
                result = least_squares(
                    residual_with_callback,
                    t0,
                    jac=jac,
                    bounds=(bounds_lower, bounds_upper),
                    method=self.config.method if self.config.method != 'lm' else 'trf',
                    ftol=self.config.tol_cost,
                    xtol=1e-15,  # Effectively disabled (scales with problem size)
                    gtol=1e-15,  # Effectively disabled (scales with problem size)
                    max_nfev=max_iters * (len(t0) + 1),
                    verbose=self.config.verbose,
                )
                
                t_final = result.x
                nit = eval_count[0]
                
            except _StopOptimization:
                # Cancelled or early-stopped via callback — use last good state
                t_final = last_state[0] if last_state[0] is not None else t0
                nit = eval_count[0]
                
            except Exception as e:
                if self.config.verbose > 0:
                    print(f"GN-VarPro optimization failed: {e}")
                t_final = t0
                nit = 0
        
        # Compute final optimal control points
        P_star = problem.compute_optimal_control_points(t_final)
        
        # Compute final RMS error: sqrt(mean(||r_i||^2))
        r_final = problem.compute_residual(t_final)
        final_error = problem._last_rms_error
        
        # Convert to per-section control point lists
        section_control_points = []
        for sec_idx in range(num_sections):
            ctrl_offset = sec_idx * n_ctrl
            ctrl_pts = P_star[ctrl_offset:ctrl_offset + n_ctrl]
            section_control_points.append([
                (float(ctrl_pts[i, 0]), float(ctrl_pts[i, 1]))
                for i in range(n_ctrl)
            ])
        
        # Flatten control points for output
        flat_vars = P_star.ravel()
        
        return RawOptimResult(
            x=flat_vars,
            fun=final_error,
            nit=nit,
            section_control_points=section_control_points,
        )
    
    def fit_single_section(
        self,
        data: np.ndarray,
        knots: np.ndarray,
        degree: int,
        n_ctrl: int,
        t_init: Optional[np.ndarray] = None,
        C: Optional[np.ndarray] = None,
        d: Optional[np.ndarray] = None,
    ) -> Tuple[np.ndarray, np.ndarray, float]:
        """
        Fit a single B-spline section using GN-VarPro.
        
        Lower-level interface for fitting without the full airfoil context.
        
        Args:
            data: Data points to fit, shape (n_pts, 2)
            knots: Knot vector
            degree: Spline degree
            n_ctrl: Number of control points
            t_init: Initial parameter values, or None for uniform
            C: Constraint matrix, optional
            d: Constraint values, optional
            
        Returns:
            Tuple of (control_points, t_values, final_error)
        """
        from ..models import ContinuityMode
        
        n_pts = len(data)
        
        # Initialize t-values
        if t_init is None:
            t = np.linspace(0.0, 1.0, n_pts)
        else:
            t = t_init.copy()
        
        def residual_func(t_flat: np.ndarray) -> np.ndarray:
            """Compute residual for single section."""
            t_clamped = np.clip(t_flat, 0.0, 1.0)
            N = _build_basis_matrix(t_clamped, knots, degree, n_ctrl)
            
            # Solve for control points
            NtN = N.T @ N + self.config.regularization * np.eye(n_ctrl)
            
            if C is None:
                P_star = np.linalg.solve(NtN, N.T @ data)
            else:
                n_c = C.shape[0]
                KKT = np.zeros((n_ctrl + n_c, n_ctrl + n_c))
                KKT[:n_ctrl, :n_ctrl] = NtN
                KKT[:n_ctrl, n_ctrl:] = C.T
                KKT[n_ctrl:, :n_ctrl] = C
                
                rhs_x = np.concatenate([N.T @ data[:, 0], d[:, 0] if d.ndim > 1 else d])
                rhs_y = np.concatenate([N.T @ data[:, 1], d[:, 1] if d.ndim > 1 else d])
                
                sol_x = np.linalg.solve(KKT, rhs_x)
                sol_y = np.linalg.solve(KKT, rhs_y)
                P_star = np.column_stack([sol_x[:n_ctrl], sol_y[:n_ctrl]])
            
            # Residual
            predicted = N @ P_star
            residual = predicted - data
            return residual.ravel()
        
        def jacobian_func(t_flat: np.ndarray) -> np.ndarray:
            """Compute Jacobian for single section."""
            t_clamped = np.clip(t_flat, 0.0, 1.0)
            N = _build_basis_matrix(t_clamped, knots, degree, n_ctrl)
            dN = _build_basis_derivatives(t_clamped, knots, degree, n_ctrl)
            
            # Solve for control points (no manual reg — KKTSolver adds it)
            NtN = N.T @ N
            
            if C is None:
                kkt_solver = KKTSolver(NtN, None, self.config.regularization)
            else:
                kkt_solver = KKTSolver(NtN, C, self.config.regularization)
            
            NtD = N.T @ data
            d_vals = d if d is not None else None
            P_star = kkt_solver.solve(NtD, d_vals)
            
            # --- Vectorized Jacobian (batched sensitivity) ---
            n_c_local = kkt_solver.n_c
            kkt_size = n_ctrl + n_c_local
            
            direct_all = dN @ P_star  # (n_pts, 2)
            r_all = data - N @ P_star  # (n_pts, 2)
            
            # Build all RHS columns: shape (n_ctrl, n_pts)
            RHS_x = dN.T * r_all[:, 0] - N.T * direct_all[:, 0]
            RHS_y = dN.T * r_all[:, 1] - N.T * direct_all[:, 1]
            
            # Pad for KKT constraints
            RHS_full_x = np.zeros((kkt_size, n_pts))
            RHS_full_y = np.zeros((kkt_size, n_pts))
            RHS_full_x[:n_ctrl, :] = RHS_x
            RHS_full_y[:n_ctrl, :] = RHS_y
            
            # Single batched solve
            dP_all_x = kkt_solver.solve_batched(RHS_full_x)  # (n_ctrl, n_pts)
            dP_all_y = kkt_solver.solve_batched(RHS_full_y)  # (n_ctrl, n_pts)
            
            # Batched coupling
            coupling_x = N @ dP_all_x  # (n_pts, n_pts)
            coupling_y = N @ dP_all_y  # (n_pts, n_pts)
            
            # Assemble interleaved Jacobian
            J = np.zeros((2 * n_pts, n_pts))
            J[0::2, :] = coupling_x
            J[1::2, :] = coupling_y
            
            diag_idx = np.arange(n_pts)
            J[2 * diag_idx, diag_idx] += direct_all[:, 0]
            J[2 * diag_idx + 1, diag_idx] += direct_all[:, 1]
            
            return J
        
        # Run optimization
        bounds_lower = np.zeros(n_pts)
        bounds_upper = np.ones(n_pts)
        
        jac = jacobian_func if self.config.use_exact_jacobian else '2-point'
        
        result = least_squares(
            residual_func,
            t,
            jac=jac,
            bounds=(bounds_lower, bounds_upper),
            method='trf',
            ftol=self.config.tol_cost,
            xtol=self.config.tol_step,
            gtol=self.config.tol_grad,
            max_nfev=self.config.max_iterations * (n_pts + 1),
        )
        
        t_final = result.x
        
        # Compute final control points
        N_final = _build_basis_matrix(t_final, knots, degree, n_ctrl)
        NtN = N_final.T @ N_final + self.config.regularization * np.eye(n_ctrl)
        
        if C is None:
            P_final = np.linalg.solve(NtN, N_final.T @ data)
        else:
            kkt_solver = KKTSolver(NtN, C, self.config.regularization)
            P_final = kkt_solver.solve(N_final.T @ data, d)
        
        # Final error
        r_final = residual_func(t_final)
        final_error = np.sqrt(np.mean(r_final**2) / 2)
        
        return P_final, t_final, final_error
