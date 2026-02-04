"""
Variable Projection (VARPRO) Least-Squares Optimizer
=====================================================

Alternating direction optimizer for separable nonlinear least squares B-spline fitting.

Mathematical Background
-----------------------
The spline fitting problem is:

    min_{P, t} ||C(t; P) - D||²

where:
    - P are control points (enter linearly via basis matrix N)
    - t are parameter values for each data point (enter nonlinearly)
    - D are the data points to fit
    - C(t; P) = N(t) @ P is the curve evaluation

This is a **separable** nonlinear least squares problem because given t,
the optimal P can be computed in closed form via linear least squares:

    P*(t) = (N'N)^{-1} N' D

Algorithm: Alternating Foot-Point Projection
---------------------------------------------
Rather than complex VARPRO Jacobian computation with coupling terms,
we use the simpler and faster Orthogonal Distance Regression (ODR) approach:

1. **P-step**: Given t, solve for optimal P via constrained LSQ
2. **t-step**: Given P, find optimal t via Newton foot-point projection
3. Repeat until convergence

The t-step uses Newton-Raphson on the orthogonality condition:
    f(t_i) = (C(t_i) - D_i) · C'(t_i) = 0
    
Newton update:
    t_new = t - f(t) / f'(t)
    f'(t) = ||C'(t)||² + (C(t) - D) · C''(t)

This converges in 5-20 OUTER iterations (vs 80,000+ with diagonal approximation).

The key insight: The per-point Newton step for foot-point projection correctly
handles the coupling because P* is held fixed during the t-update, and the
orthogonality condition is the exact optimality condition for each t_i given P.

References
----------
- Golub & Pereyra (1973): "The Differentiation of Pseudo-Inverses and Nonlinear
  Least Squares Problems Whose Variables Separate"
- Wang, Pottmann, Liu (2006): "Fitting B-spline curves to point clouds by curvature-based
  squared distance minimization"
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import Callable, List, Optional, Tuple, TYPE_CHECKING

import numpy as np
from scipy.interpolate import BSpline as ScipyBSpline

from .base import AlgebraicOptimizer, RawOptimResult
from .constrained_lsq import ConstrainedLSQOptimizer
from ..footpoint import iterative_footpoint_projection, compute_distances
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
# Data Classes
# =============================================================================

@dataclass
class VarProState:
    """
    Internal state for VARPRO iteration.
    
    Attributes:
        t_params: Current parameter values per section, list of arrays
        control_points: Current optimal control points per section
        residual: Current sum of squared residuals
        grad_norm: Norm of the reduced gradient
        iteration: Current iteration number
    """
    t_params: List[np.ndarray]
    control_points: Optional[List[List[Tuple[float, float]]]]
    residual: float
    grad_norm: float
    iteration: int


# =============================================================================
# Anderson Acceleration
# =============================================================================

def _flatten_t_params(t_params: List[np.ndarray]) -> np.ndarray:
    """
    Flatten a list of per-section t-value arrays into a single vector.
    
    Args:
        t_params: List of t-value arrays, one per section
        
    Returns:
        Flattened vector containing all t-values
    """
    return np.concatenate(t_params)


def _unflatten_t_params(flat_t: np.ndarray, section_sizes: List[int]) -> List[np.ndarray]:
    """
    Unflatten a vector of t-values back into per-section arrays.
    
    Args:
        flat_t: Flattened t-value vector
        section_sizes: Number of points per section
        
    Returns:
        List of t-value arrays, one per section
    """
    t_params = []
    offset = 0
    for size in section_sizes:
        t_params.append(flat_t[offset:offset + size])
        offset += size
    return t_params


def _anderson_acceleration(
    x_history: List[np.ndarray],
    g_history: List[np.ndarray],
    beta: float = 1.0,
) -> Tuple[np.ndarray, bool]:
    """
    Compute Anderson-accelerated iterate using the simplified Type-II formulation.
    
    This uses the more numerically stable approach where we:
    1. Form the residual difference matrix ΔR = [r_k - r_{k-1}, ..., r_k - r_{k-m+1}]
    2. Solve min_γ ||r_k - ΔR @ γ||² (unconstrained least-squares)
    3. Apply the same γ weights to the iterate differences
    4. Compute: x_{k+1} = g_k - Σ γ_j (g_{k-j+1} - g_{k-j})
    
    This avoids the constraint sum(α) = 1 and is the standard formulation
    used in computational chemistry (DIIS) and electronic structure.
    
    Args:
        x_history: List of previous iterates [x_{k-m+1}, ..., x_k]
        g_history: List of g(x) values [g(x_{k-m+1}), ..., g(x_k)]
        beta: Mixing parameter (1.0 = full acceleration, < 1.0 for damping)
        
    Returns:
        Tuple of (accelerated_iterate, success_flag)
        success_flag is False if acceleration should be restarted
    """
    m = len(x_history)
    if m < 2:
        return g_history[-1], True
    
    # Compute residuals: r_i = g(x_i) - x_i
    residuals = [g_history[i] - x_history[i] for i in range(m)]
    r_k = residuals[-1]
    
    # Form matrix of residual differences: ΔR[:, j] = r_k - r_j
    # This has m-1 columns
    n_cols = m - 1
    delta_R = np.column_stack([residuals[-1] - residuals[j] for j in range(n_cols)])
    
    # Solve min_γ ||r_k - ΔR @ γ||² via normal equations
    # This finds γ such that r_k ≈ ΔR @ γ, minimizing the residual
    RtR = delta_R.T @ delta_R
    Rtr = delta_R.T @ r_k
    
    # Regularize for stability (important for near-singular cases)
    trace_RtR = np.trace(RtR)
    reg = 1e-8 * (trace_RtR / n_cols if trace_RtR > 0 else 1.0)
    RtR += reg * np.eye(n_cols)
    
    try:
        gamma = np.linalg.solve(RtR, Rtr)
    except np.linalg.LinAlgError:
        return g_history[-1], False
    
    # Check for numerical issues
    if np.any(~np.isfinite(gamma)) or np.max(np.abs(gamma)) > 1e4:
        return g_history[-1], False
    
    # Compute accelerated iterate: x_{k+1} = g_k - Σ γ_j (g_{k-j+1} - g_{k-j})
    # This can be rewritten as: x_{k+1} = g_k - ΔG @ γ where ΔG has same structure as ΔR
    delta_G = np.column_stack([g_history[-1] - g_history[j] for j in range(n_cols)])
    x_accel = g_history[-1] - delta_G @ gamma
    
    # Apply mixing/damping parameter
    if beta < 1.0:
        x_accel = (1.0 - beta) * g_history[-1] + beta * x_accel
    
    # Safeguard: check if step is reasonable
    accel_step = np.linalg.norm(x_accel - x_history[-1])
    typical_step = np.linalg.norm(r_k)
    
    # Allow somewhat aggressive steps but reject clearly unstable ones
    if typical_step > 1e-15 and accel_step > 100.0 * typical_step:
        return g_history[-1], False
    
    return x_accel, True


@dataclass 
class VarProConfig:
    """
    Configuration for VARPRO algorithm.
    
    Attributes:
        max_iterations: Maximum outer iterations (P-step + t-step cycles)
        tol_param: Convergence tolerance on parameter change (set very small to disable)
        tol_residual: Convergence tolerance on relative residual change (set very small to disable)
        footpoint_iters: Newton iterations for foot-point projection per outer iter
        regularization: Tikhonov regularization for basis matrix
        anderson_depth: History size for Anderson acceleration (0 to disable)
        anderson_beta: Mixing parameter for Anderson update (0 < beta <= 1)
        relaxation: Over-relaxation factor for t-update (1.0 = standard, >1.0 = accelerated)
    """
    max_iterations: int = 1000  # High default - let user control via opt_config
    tol_param: float = 1e-14    # Very strict - effectively disabled
    tol_residual: float = 1e-12 # Very strict - effectively disabled
    footpoint_iters: int = 3    # 3 Newton iterations per outer iteration (typically sufficient)
    regularization: float = 1e-12
    anderson_depth: int = 5     # Anderson acceleration history size (m)
    anderson_beta: float = 1.0  # Mixing parameter for accelerated update
    relaxation: float = 1.8     # Over-relaxation factor (optimal ~1.8 for most problems)


# =============================================================================
# Spline Cache for Reusing BSpline Objects
# =============================================================================

class _SplineCache:
    """
    Cache for reusing BSpline objects to avoid recreation overhead.
    
    Instead of creating new BSpline objects each iteration, we update
    the coefficients of existing objects. This saves allocation and
    initialization costs.
    """
    
    __slots__ = ('_splines_x', '_splines_y', '_knots', '_degree')
    
    def __init__(self, knots: np.ndarray, degree: int, num_sections: int):
        """
        Initialize the cache.
        
        Args:
            knots: Knot vector (same for all sections)
            degree: Spline degree
            num_sections: Number of sections to cache
        """
        self._knots = knots
        self._degree = degree
        self._splines_x: List[Optional[ScipyBSpline]] = [None] * num_sections
        self._splines_y: List[Optional[ScipyBSpline]] = [None] * num_sections
    
    def get_splines(
        self,
        section_idx: int,
        ctrl_pts: np.ndarray,
    ) -> Tuple[ScipyBSpline, ScipyBSpline]:
        """
        Get or create spline objects for a section, updating coefficients.
        
        Args:
            section_idx: Index of the section
            ctrl_pts: Control points, shape (n_ctrl, 2)
            
        Returns:
            Tuple of (spline_x, spline_y) BSpline objects
        """
        spline_x = self._splines_x[section_idx]
        spline_y = self._splines_y[section_idx]
        
        if spline_x is None:
            # First time: create new splines
            spline_x = ScipyBSpline(
                self._knots, ctrl_pts[:, 0], self._degree, extrapolate=False
            )
            spline_y = ScipyBSpline(
                self._knots, ctrl_pts[:, 1], self._degree, extrapolate=False
            )
            self._splines_x[section_idx] = spline_x
            self._splines_y[section_idx] = spline_y
        else:
            # Update coefficients in place
            spline_x.c[:] = ctrl_pts[:, 0]
            spline_y.c[:] = ctrl_pts[:, 1]
        
        return spline_x, spline_y


# =============================================================================
# Core Functions for Alternating Optimization
# =============================================================================

def build_basis_matrix(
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
    # Clamp t-values to valid range
    t_clamped = np.clip(t_values, 0.0, 1.0)
    
    # Use scipy's design_matrix for efficiency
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


def solve_constrained_lsq(
    N: np.ndarray,
    data: np.ndarray,
    C: Optional[np.ndarray] = None,
    d: Optional[np.ndarray] = None,
    reg: float = 1e-12,
) -> np.ndarray:
    """
    Solve constrained least squares: min ||N @ x - data||² s.t. C @ x = d
    
    Uses the KKT system approach for equality constraints.
    
    Args:
        N: Basis matrix, shape (n_pts, n_ctrl)
        data: Data points, shape (n_pts,) or (n_pts, 2)
        C: Constraint matrix, shape (n_constraints, n_ctrl), optional
        d: Constraint values, shape (n_constraints,) or (n_constraints, 2), optional
        reg: Regularization for numerical stability
        
    Returns:
        Optimal control points x, shape (n_ctrl,) or (n_ctrl, 2)
    """
    n_ctrl = N.shape[1]
    
    # Regularized normal equations: (N'N + reg*I) @ x = N' @ data
    NtN = N.T @ N + reg * np.eye(n_ctrl)
    Ntd = N.T @ data
    
    if C is None or len(C) == 0:
        # Unconstrained solve
        return np.linalg.solve(NtN, Ntd)
    
    # Constrained solve via KKT system
    n_c = C.shape[0]
    
    # Build KKT matrix:
    # [N'N  C'] [x]   [N'd]
    # [C    0 ] [λ] = [d  ]
    KKT = np.zeros((n_ctrl + n_c, n_ctrl + n_c))
    KKT[:n_ctrl, :n_ctrl] = NtN
    KKT[:n_ctrl, n_ctrl:] = C.T
    KKT[n_ctrl:, :n_ctrl] = C
    
    if data.ndim == 1:
        rhs = np.concatenate([Ntd, d])
        sol = np.linalg.solve(KKT, rhs)
        return sol[:n_ctrl]
    else:
        # Handle 2D data (x, y coordinates)
        rhs_x = np.concatenate([Ntd[:, 0], d[:, 0] if d.ndim > 1 else d])
        rhs_y = np.concatenate([Ntd[:, 1], d[:, 1] if d.ndim > 1 else d])
        
        sol_x = np.linalg.solve(KKT, rhs_x)
        sol_y = np.linalg.solve(KKT, rhs_y)
        
        return np.column_stack([sol_x[:n_ctrl], sol_y[:n_ctrl]])


def compute_rms_error(
    t_values: np.ndarray,
    data: np.ndarray,
    ctrl_pts: np.ndarray,
    knots: np.ndarray,
    degree: int,
) -> float:
    """
    Compute RMS fitting error using foot-point distances.
    
    Args:
        t_values: Parameter values, shape (n_pts,)
        data: Data points, shape (n_pts, 2)
        ctrl_pts: Control points, shape (n_ctrl, 2)
        knots: Knot vector
        degree: Spline degree
        
    Returns:
        RMS distance error
    """
    spline_x = ScipyBSpline(knots, ctrl_pts[:, 0], degree, extrapolate=False)
    spline_y = ScipyBSpline(knots, ctrl_pts[:, 1], degree, extrapolate=False)
    
    distances = compute_distances(t_values, data, spline_x, spline_y)
    
    if len(distances) == 0:
        return 0.0
    
    return float(np.sqrt(np.mean(distances ** 2)))


def footpoint_update_for_section(
    t_values: np.ndarray,
    data: np.ndarray,
    ctrl_pts: np.ndarray,
    knots: np.ndarray,
    degree: int,
    max_iter: int = 3,
    tol: float = 1e-10,
) -> Tuple[np.ndarray, np.ndarray]:
    """
    Update t-values using Newton foot-point projection for a single section.
    
    This is the t-step of the alternating algorithm.
    
    Args:
        t_values: Current parameter values, shape (n_pts,)
        data: Data points, shape (n_pts, 2)
        ctrl_pts: Control points from P-step, shape (n_ctrl, 2)
        knots: Knot vector
        degree: Spline degree
        max_iter: Newton iterations
        tol: Convergence tolerance
        
    Returns:
        Tuple of (new_t_values, distances)
    """
    spline_x = ScipyBSpline(knots, ctrl_pts[:, 0], degree, extrapolate=False)
    spline_y = ScipyBSpline(knots, ctrl_pts[:, 1], degree, extrapolate=False)
    
    new_t, distances = iterative_footpoint_projection(
        t_values, data, spline_x, spline_y,
        max_iter=max_iter, tol=tol, use_second_derivative=True
    )
    
    return new_t, distances


# =============================================================================
# Multi-Section Support
# =============================================================================

def build_coupled_system(
    section_data: List[dict],
    section_t: List[np.ndarray],
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
    sections: List[List[Tuple[float, float]]],
    continuity: "ContinuityMode",
    free_junctions: bool,
    reg: float = 1e-10,
) -> Tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """
    Build the coupled basis matrix and constraint system for multiple sections.
    
    Args:
        section_data: Per-section data point arrays
        section_t: Per-section parameter values
        knots: Knot vector
        degree: Spline degree
        n_ctrl: Control points per section
        sections: Original section data
        continuity: Continuity mode at junctions
        free_junctions: Whether junction positions are free
        reg: Regularization
        
    Returns:
        Tuple of (N_full, all_data, C, d)
        - N_full: Block-diagonal basis matrix
        - all_data: Stacked data points
        - C: Constraint matrix
        - d: Constraint values
    """
    from ..models import ContinuityMode
    
    num_sections = len(section_data)
    total_ctrl = n_ctrl * num_sections
    
    # Build block-diagonal basis matrix
    total_pts = sum(len(sd) for sd in section_data)
    N_full = np.zeros((total_pts, total_ctrl))
    
    pts_offset = 0
    for sec_idx, sec_pts in enumerate(section_data):
        n_pts = len(sec_pts)
        ctrl_offset = sec_idx * n_ctrl
        
        N_sec = build_basis_matrix(section_t[sec_idx], knots, degree, n_ctrl)
        N_full[pts_offset:pts_offset + n_pts, ctrl_offset:ctrl_offset + n_ctrl] = N_sec
        pts_offset += n_pts
    
    # Stack all data points
    all_data = np.vstack(section_data)
    
    # Build constraint system (same structure as constrained_lsq.py)
    C_rows = []
    d_rows = []
    
    # First section P[0] = TE start
    row = np.zeros(total_ctrl)
    row[0] = 1.0
    C_rows.append(row)
    d_rows.append(np.array(sections[0][0]))
    
    # Last section P[-1] = TE end
    row = np.zeros(total_ctrl)
    row[-1] = 1.0
    C_rows.append(row)
    d_rows.append(np.array(sections[-1][-1]))
    
    # Junction constraints
    for j in range(num_sections - 1):
        junction_pt = np.array(sections[j][-1])
        
        ctrl_offset_j = j * n_ctrl
        ctrl_offset_j1 = (j + 1) * n_ctrl
        
        idx_end_j = ctrl_offset_j + n_ctrl - 1
        idx_start_j1 = ctrl_offset_j1
        
        # Position continuity: P_j[-1] = P_{j+1}[0]
        row = np.zeros(total_ctrl)
        row[idx_end_j] = 1.0
        row[idx_start_j1] = -1.0
        C_rows.append(row)
        d_rows.append(np.array([0.0, 0.0]))
        
        if not free_junctions:
            # Fix junction position
            row = np.zeros(total_ctrl)
            row[idx_end_j] = 1.0
            C_rows.append(row)
            d_rows.append(junction_pt)
        
        # G1 continuity: tangent direction
        if continuity in (ContinuityMode.G1, ContinuityMode.G2, ContinuityMode.G3):
            # Use shared constraint coefficient function
            coef_end_c1, coef_start_c1 = compute_derivative_constraint_coeffs(knots, n_ctrl, degree, 1)
            
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_1_j1 = ctrl_offset_j1 + 1
            
            row = np.zeros(total_ctrl)
            # End of section j: coef_end_c1[0]*P[n-2] + coef_end_c1[1]*P[n-1]
            row[idx_nm1_j] = coef_end_c1[0]
            row[idx_end_j] = coef_end_c1[1]
            # Start of section j+1: -(coef_start_c1[0]*P[0] + coef_start_c1[1]*P[1])
            row[idx_start_j1] = -coef_start_c1[0]
            row[idx_1_j1] = -coef_start_c1[1]
            C_rows.append(row)
            d_rows.append(np.array([0.0, 0.0]))
        
        # G2 continuity: curvature
        if continuity in (ContinuityMode.G2, ContinuityMode.G3) and n_ctrl >= 3:
            coef_end_c2, coef_start_c2 = compute_derivative_constraint_coeffs(knots, n_ctrl, degree, 2)
            
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_nm2_j = ctrl_offset_j + n_ctrl - 3
            idx_1_j1 = ctrl_offset_j1 + 1
            idx_2_j1 = ctrl_offset_j1 + 2
            
            row = np.zeros(total_ctrl)
            # End of section j: coef_end_c2[0]*P[n-3] + coef_end_c2[1]*P[n-2] + coef_end_c2[2]*P[n-1]
            row[idx_nm2_j] = coef_end_c2[0]
            row[idx_nm1_j] = coef_end_c2[1]
            row[idx_end_j] = coef_end_c2[2]
            # Start of section j+1: -(coef_start_c2[0]*P[0] + coef_start_c2[1]*P[1] + coef_start_c2[2]*P[2])
            row[idx_start_j1] = -coef_start_c2[0]
            row[idx_1_j1] = -coef_start_c2[1]
            row[idx_2_j1] = -coef_start_c2[2]
            C_rows.append(row)
            d_rows.append(np.array([0.0, 0.0]))
        
        # G3 continuity: curvature rate
        if continuity == ContinuityMode.G3 and n_ctrl >= 4:
            coef_end_c3, coef_start_c3 = compute_derivative_constraint_coeffs(knots, n_ctrl, degree, 3)
            
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_nm2_j = ctrl_offset_j + n_ctrl - 3
            idx_nm3_j = ctrl_offset_j + n_ctrl - 4
            idx_1_j1 = ctrl_offset_j1 + 1
            idx_2_j1 = ctrl_offset_j1 + 2
            idx_3_j1 = ctrl_offset_j1 + 3
            
            row = np.zeros(total_ctrl)
            # End of section j
            row[idx_nm3_j] = coef_end_c3[0]
            row[idx_nm2_j] = coef_end_c3[1]
            row[idx_nm1_j] = coef_end_c3[2]
            row[idx_end_j] = coef_end_c3[3]
            # Start of section j+1
            row[idx_start_j1] = -coef_start_c3[0]
            row[idx_1_j1] = -coef_start_c3[1]
            row[idx_2_j1] = -coef_start_c3[2]
            row[idx_3_j1] = -coef_start_c3[3]
            C_rows.append(row)
            d_rows.append(np.array([0.0, 0.0]))
    
    C = np.array(C_rows) if C_rows else None
    d = np.array(d_rows) if d_rows else None
    
    return N_full, all_data, C, d


# =============================================================================
# Main VARPRO Optimizer Class
# =============================================================================

class VarProLSQOptimizer(AlgebraicOptimizer):
    """
    Alternating Foot-Point Projection optimizer for B-spline fitting.
    
    Uses the Orthogonal Distance Regression (ODR) algorithm:
    1. P-step: Given t, solve for optimal control points P via constrained LSQ
    2. t-step: Given P, find optimal t via Newton foot-point projection
    
    This converges in 5-20 iterations for typical airfoil fitting problems.
    
    Key features:
        - Separable NLS formulation (P linear, t nonlinear)
        - Newton foot-point projection for t-update (vectorized)
        - Constrained LSQ for P-update
        - Full support for continuity constraints (G0/G1/G2/G3)
    
    Example:
        >>> optimizer = VarProLSQOptimizer(config=VarProConfig(max_iterations=20))
        >>> result = optimizer.fit(spline_config, opt_config, airfoil)
    """
    
    def __init__(self, config: Optional[VarProConfig] = None):
        """
        Initialize the VARPRO optimizer.
        
        Args:
            config: Algorithm configuration. Uses defaults if None.
        """
        self._config = config or VarProConfig()
        self._lsq = ConstrainedLSQOptimizer()
    
    @property
    def name(self) -> str:
        return "VARPRO LSQ"
    
    def fit(
        self,
        config: "SplineConfig",
        opt_config: "OptimizationConfig",
        airfoil: "AirfoilData",
        callback: Optional[Callable[[np.ndarray, float], bool]] = None,
    ) -> RawOptimResult:
        """
        Fit splines using alternating foot-point projection.
        
        Algorithm:
        1. Initialize t-values with arc-length parameterization
        2. Repeat until convergence:
           a. P-step: Solve constrained LSQ for control points given t
           b. t-step: Update t via Newton foot-point projection given P
        
        Args:
            config: Spline configuration
            opt_config: Optimization configuration
            airfoil: Airfoil data to fit
            callback: Optional callback(x, error) called each iteration.
                      Return True to stop early.
                      
        Returns:
            RawOptimResult with fitted control points and error
        """
        from ..models import ContinuityMode
        from ...geometry import compute_arc_length_parameters
        from ...spline.spline import create_open_uniform_knots
        from ..engine import increment_evaluation
        
        sections = [list(sec) for sec in airfoil.sections]
        n_ctrl = config.num_control_points
        degree = config.degree
        knots = create_open_uniform_knots(degree, n_ctrl)
        num_sections = len(sections)
        
        # Initialize t-values with arc-length parameterization
        if opt_config.custom_parameters is not None:
            t_params = [np.array(p, dtype=np.float64) for p in opt_config.custom_parameters]
        else:
            t_params = [
                np.array(compute_arc_length_parameters(sec), dtype=np.float64)
                for sec in sections
            ]
        
        # Prepare section data as numpy arrays
        section_data = [np.array(sec, dtype=np.float64) for sec in sections]
        
        # Configuration
        cfg = self._config
        free_junctions = opt_config.optimize_le_position
        continuity = config.continuity
        
        # Get max iterations from opt_config if set
        max_iters = opt_config.max_iterations if opt_config.max_iterations > 0 else cfg.max_iterations
        
        # Initial state
        best_error = float('inf')
        best_result = None
        best_t_params = None
        prev_error = float('inf')
        converged = False
        convergence_reason = "max_iterations"
        
        # Anderson acceleration state
        anderson_m = cfg.anderson_depth
        section_sizes = [len(sec) for sec in sections]  # For flatten/unflatten
        x_history: List[np.ndarray] = []  # History of t-value vectors
        g_history: List[np.ndarray] = []  # History of g(x) = fixed-point iteration result
        aa_restarts = 0  # Counter for debugging
        
        # Create spline cache to reuse BSpline objects
        spline_cache = _SplineCache(knots, degree, num_sections)
        
        for iteration in range(max_iters):
            increment_evaluation()
            
            # ================================================================
            # P-STEP: Solve for optimal control points given current t-values
            # ================================================================
            
            if num_sections == 1:
                # Single section: simpler handling
                N = build_basis_matrix(t_params[0], knots, degree, n_ctrl)
                data = section_data[0]
                
                # Endpoint constraints
                C = np.zeros((2, n_ctrl))
                C[0, 0] = 1.0
                C[1, -1] = 1.0
                d = np.array([data[0], data[-1]])
                
                # Solve for optimal control points
                ctrl_pts = solve_constrained_lsq(N, data, C, d, cfg.regularization)
                
                # Store per-section control points
                section_ctrl_pts_arrays = [ctrl_pts]
                
            else:
                # Multiple sections: coupled system with continuity constraints
                N_full, all_data, C, d = build_coupled_system(
                    section_data, t_params, knots, degree, n_ctrl,
                    sections, continuity, free_junctions, cfg.regularization
                )
                
                # Solve for optimal control points
                ctrl_pts_flat = solve_constrained_lsq(N_full, all_data, C, d, cfg.regularization)
                
                # Split into per-section arrays
                section_ctrl_pts_arrays = []
                for sec_idx in range(num_sections):
                    ctrl_offset = sec_idx * n_ctrl
                    ctrl_sec = ctrl_pts_flat[ctrl_offset:ctrl_offset + n_ctrl]
                    section_ctrl_pts_arrays.append(ctrl_sec)
            
            # ================================================================
            # t-STEP: Update t-values via Newton foot-point projection
            # ================================================================
            
            new_t_params = []
            total_dist_sq = 0.0
            total_pts = 0
            
            for sec_idx in range(num_sections):
                data = section_data[sec_idx]
                ctrl_pts = section_ctrl_pts_arrays[sec_idx]
                t_current = t_params[sec_idx]
                
                # Get cached splines with updated coefficients
                spline_x, spline_y = spline_cache.get_splines(sec_idx, ctrl_pts)
                
                # Newton foot-point projection using cached splines
                t_projected, distances = iterative_footpoint_projection(
                    t_current, data, spline_x, spline_y,
                    max_iter=cfg.footpoint_iters, tol=cfg.tol_param,
                    use_second_derivative=True
                )
                
                # Apply over-relaxation: t_new = t_old + omega * (t_projected - t_old)
                # omega > 1 takes larger steps, accelerating convergence
                if cfg.relaxation != 1.0:
                    delta_t = t_projected - t_current
                    new_t = t_current + cfg.relaxation * delta_t
                    new_t = np.clip(new_t, 0.0, 1.0)  # Keep in valid range
                else:
                    new_t = t_projected
                
                new_t_params.append(new_t)
                total_dist_sq += np.sum(distances ** 2)
                total_pts += len(data)
            
            # Compute current RMS error
            current_error = math.sqrt(total_dist_sq / total_pts) if total_pts > 0 else float('inf')
            
            # Compute max t-change for convergence check (before acceleration)
            max_t_change = max(
                np.max(np.abs(new_t_params[i] - t_params[i]))
                for i in range(num_sections)
            )
            
            # ================================================================
            # ANDERSON ACCELERATION
            # ================================================================
            if anderson_m > 0:
                # Flatten current and new t-params
                x_k = _flatten_t_params(t_params)
                g_k = _flatten_t_params(new_t_params)
                
                # Add to history
                x_history.append(x_k)
                g_history.append(g_k)
                
                # Keep only the last m entries
                if len(x_history) > anderson_m:
                    x_history.pop(0)
                    g_history.pop(0)
                
                # Compute accelerated iterate if we have enough history
                if len(x_history) >= 2:
                    x_accel, success = _anderson_acceleration(
                        x_history, g_history, beta=cfg.anderson_beta
                    )
                    if not success:
                        # Restart: clear history and use standard update
                        x_history.clear()
                        g_history.clear()
                        t_params = new_t_params
                        aa_restarts += 1
                    else:
                        # Clamp t-values to valid range [0, 1]
                        x_accel = np.clip(x_accel, 0.0, 1.0)
                        # Unflatten back to per-section arrays
                        t_params = _unflatten_t_params(x_accel, section_sizes)
                else:
                    # Not enough history yet, use standard update
                    t_params = new_t_params
            else:
                # No Anderson acceleration, standard update
                t_params = new_t_params
            
            # Convert control points to list format for output
            section_ctrl_pts = []
            for ctrl_pts in section_ctrl_pts_arrays:
                section_ctrl_pts.append([
                    (float(ctrl_pts[i, 0]), float(ctrl_pts[i, 1]))
                    for i in range(n_ctrl)
                ])
            
            # Track best result
            if current_error < best_error:
                best_error = current_error
                best_t_params = [t.copy() for t in t_params]
                best_result = section_ctrl_pts
            
            # Callback
            if callback is not None:
                # Flatten control points for callback
                flat_vars = []
                for ctrl_pts_sec in section_ctrl_pts:
                    for x, y in ctrl_pts_sec:
                        flat_vars.extend([x, y])
                try:
                    if callback(np.array(flat_vars), current_error):
                        converged = True
                        convergence_reason = "callback_stop"
                        break
                except Exception:
                    pass
            
            # ================================================================
            # CONVERGENCE CHECKS - only strict tolerances, no early stopping
            # ================================================================
            
            if math.isfinite(prev_error):
                relative_change = abs(prev_error - current_error) / (prev_error + 1e-16)
                
                # Only stop if we've truly converged to machine precision
                if relative_change < cfg.tol_residual:
                    converged = True
                    convergence_reason = "relative_tolerance"
                    break
            
            # Parameter change convergence (very strict)
            if max_t_change < cfg.tol_param:
                converged = True
                convergence_reason = "parameter_tolerance"
                break
            
            # Early exit when t-values have stabilized (iteration > 5 avoids premature exit)
            if max_t_change < 1e-8 and iteration > 5:
                converged = True
                convergence_reason = "t_change_stabilized"
                break
            
            prev_error = current_error
        
        # Use best result if available
        if best_result is None:
            # Fallback to plain LSQ
            return self._lsq.fit(config, opt_config, airfoil)
        
        # Flatten control points for output
        flat_vars = []
        for ctrl_pts_sec in best_result:
            for x, y in ctrl_pts_sec:
                flat_vars.extend([x, y])
        
        return RawOptimResult(
            x=np.array(flat_vars, dtype=np.float64),
            fun=best_error,
            nit=iteration + 1,
            section_control_points=best_result,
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
        callback: Optional[Callable[[np.ndarray, np.ndarray, float], bool]] = None,
    ) -> Tuple[np.ndarray, np.ndarray, float]:
        """
        Fit a single B-spline section using alternating foot-point projection.
        
        Lower-level interface for fitting without the full airfoil context.
        Useful for testing or custom applications.
        
        Args:
            data: Data points to fit, shape (n_pts, 2)
            knots: Knot vector
            degree: Spline degree
            n_ctrl: Number of control points
            t_init: Initial parameter values, or None for uniform
            C: Constraint matrix, optional
            d: Constraint values, optional
            callback: Optional callback(ctrl_pts, t_values, error) returning True to stop
            
        Returns:
            Tuple of (control_points, t_values, final_error)
            - control_points: shape (n_ctrl, 2)
            - t_values: shape (n_pts,)
            - final_error: RMS fitting error
        """
        cfg = self._config
        n_pts = len(data)
        
        # Initialize t-values
        if t_init is None:
            t = np.linspace(0.0, 1.0, n_pts)
        else:
            t = t_init.copy()
        
        prev_error = float('inf')
        
        for iteration in range(cfg.max_iterations):
            # P-step: Build basis matrix and solve for control points
            N = build_basis_matrix(t, knots, degree, n_ctrl)
            ctrl_pts = solve_constrained_lsq(N, data, C, d, cfg.regularization)
            
            # t-step: Newton foot-point projection
            new_t, distances = footpoint_update_for_section(
                t, data, ctrl_pts, knots, degree,
                max_iter=cfg.footpoint_iters, tol=cfg.tol_param
            )
            
            # Compute error
            current_error = math.sqrt(np.sum(distances ** 2) / n_pts) if n_pts > 0 else 0.0
            
            # Check convergence
            max_t_change = np.max(np.abs(new_t - t))
            t = new_t
            
            # Callback
            if callback is not None:
                if callback(ctrl_pts, t, current_error):
                    break
            
            # Convergence checks
            if math.isfinite(prev_error):
                relative_change = abs(prev_error - current_error) / (prev_error + 1e-16)
                if relative_change < cfg.tol_residual:
                    break
            
            if max_t_change < cfg.tol_param:
                break
            
            prev_error = current_error
        
        # Final P-step to get optimal control points with final t-values
        N = build_basis_matrix(t, knots, degree, n_ctrl)
        ctrl_pts = solve_constrained_lsq(N, data, C, d, cfg.regularization)
        
        # Compute final error using foot-point distances
        final_error = compute_rms_error(t, data, ctrl_pts, knots, degree)
        
        return ctrl_pts, t, final_error
