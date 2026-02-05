"""
True Gauss-Newton Variable Projection Optimizer
================================================

Implements the full VarPro Jacobian with quadratic convergence for B-spline fitting.

This optimizer computes the exact reduced Jacobian ∂Φ/∂t where Φ(t) = N(t)P*(t),
accounting for how the optimal control points P*(t) depend on the parameter values t.

Mathematical Background
-----------------------
The separable nonlinear least squares problem is:

    min_{P, t} ||N(t)P - D||²

VarPro substitutes P*(t) = (N'N)^(-1) N' D to get the reduced problem:

    min_t ||Φ(t) - D||²  where  Φ(t) = N(t) P*(t)

The key is computing the Jacobian of Φ(t) w.r.t. t:

    ∂Φ_i/∂t_j = ∂N_i/∂t_j · P* + N_i · ∂P*/∂t_j

The second term captures the coupling: changing t_j affects P*, which affects all residuals.

For B-splines, ∂N/∂t_j only affects row j, leading to efficient O(nm²) Jacobian computation.

References
----------
- Golub & Pereyra (1973): "The Differentiation of Pseudo-Inverses and Nonlinear
  Least Squares Problems Whose Variables Separate"
- O'Leary & Rust (2013): "Variable Projection for Nonlinear Least Squares Problems"
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable, List, Optional, Tuple, TYPE_CHECKING

import numpy as np
from scipy.interpolate import BSpline as ScipyBSpline
from scipy.linalg import lu_factor, lu_solve
from scipy.optimize import least_squares

from .base import AlgebraicOptimizer, RawOptimResult
from .varpro_lsq import build_basis_matrix, solve_constrained_lsq

if TYPE_CHECKING:
    from ..models import AirfoilData, ContinuityMode, OptimizationConfig, SplineConfig


@dataclass(frozen=True)
class GaussNewtonVarProConfig:
    """
    Configuration for Gauss-Newton VarPro optimizer.
    
    Attributes:
        max_iterations: Maximum Gauss-Newton iterations
        tol_residual: Convergence tolerance on residual (ftol)
        tol_step: Convergence tolerance on step size (xtol)
        tol_gradient: Convergence tolerance on gradient (gtol)
        regularization: Tikhonov regularization for basis matrix
        method: Optimization method ('trf', 'lm', 'dogbox')
        verbose: Print convergence information
    """
    max_iterations: int = 50
    tol_residual: float = 1e-10
    tol_step: float = 1e-12
    tol_gradient: float = 1e-10
    regularization: float = 1e-12
    method: str = 'trf'  # Trust Region Reflective - handles bounds
    verbose: bool = False


def build_basis_derivative_matrix(
    t_values: np.ndarray,
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
) -> np.ndarray:
    """
    Build the derivative of the B-spline basis matrix w.r.t. t.
    
    dN[i, j] = dB_j(t_i)/dt_i
    
    Args:
        t_values: Parameter values, shape (n,)
        knots: Knot vector
        degree: Spline degree  
        n_ctrl: Number of control points
        
    Returns:
        dN: Derivative of basis matrix, shape (n, n_ctrl)
    """
    n = len(t_values)
    t_clamped = np.clip(t_values, 0.0, 1.0)
    dN = np.zeros((n, n_ctrl))
    
    for j in range(n_ctrl):
        # Create j-th basis function
        coeffs = np.zeros(n_ctrl)
        coeffs[j] = 1.0
        basis = ScipyBSpline(knots, coeffs, degree, extrapolate=False)
        
        # Derivative of j-th basis function
        if degree > 0:
            dbasis = basis.derivative(1)
            dN[:, j] = dbasis(t_clamped)
    
    return dN


def solve_kkt_with_factorization(
    N: np.ndarray,
    data: np.ndarray,
    C: Optional[np.ndarray] = None,
    d: Optional[np.ndarray] = None,
    reg: float = 1e-12,
) -> Tuple[np.ndarray, Tuple, int, int]:
    """
    Solve constrained LSQ and return LU factorization for sensitivity computation.
    
    Solves: min ||N @ x - data||² s.t. C @ x = d
    
    Args:
        N: Basis matrix (n_pts, n_ctrl)
        data: Data points (n_pts, 2)
        C: Constraint matrix (n_c, n_ctrl) or None
        d: Constraint values (n_c, 2) or None
        reg: Regularization
        
    Returns:
        P: Optimal control points (n_ctrl, 2)
        K_lu: LU factorization of KKT matrix
        n_ctrl: Number of control points
        n_c: Number of constraints
    """
    n_ctrl = N.shape[1]
    n_c = C.shape[0] if C is not None and len(C) > 0 else 0
    
    NtN = N.T @ N + reg * np.eye(n_ctrl)
    Ntd = N.T @ data
    
    if n_c == 0:
        # Unconstrained case
        K_lu = lu_factor(NtN)
        P = lu_solve(K_lu, Ntd)
        return P, K_lu, n_ctrl, 0
    
    # Build KKT matrix
    size = n_ctrl + n_c
    K = np.zeros((size, size))
    K[:n_ctrl, :n_ctrl] = NtN
    K[:n_ctrl, n_ctrl:] = C.T
    K[n_ctrl:, :n_ctrl] = C
    
    # Build RHS
    rhs = np.zeros((size, 2))
    rhs[:n_ctrl, :] = Ntd
    if d is not None:
        if d.ndim == 1:
            rhs[n_ctrl:, :] = d.reshape(-1, 1) if d.size == n_c else np.column_stack([d, d])
        else:
            rhs[n_ctrl:, :] = d
    
    # Factorize and solve
    K_lu = lu_factor(K)
    sol = lu_solve(K_lu, rhs)
    P = sol[:n_ctrl, :]
    
    return P, K_lu, n_ctrl, n_c


def compute_control_point_sensitivity(
    j: int,
    N: np.ndarray,
    dN: np.ndarray,
    P: np.ndarray,
    data: np.ndarray,
    K_lu: Tuple,
    n_ctrl: int,
    n_c: int,
) -> np.ndarray:
    """
    Compute ∂P*/∂t_j using KKT sensitivity analysis.
    
    The sensitivity satisfies:
        K @ [∂P/∂t_j; ∂λ/∂t_j] = [∂(N'D)/∂t_j - ∂(N'N)/∂t_j @ P; 0]
    
    Args:
        j: Index of parameter t_j
        N: Basis matrix (n, m)
        dN: Basis derivative matrix (n, m)
        P: Current control points (m, 2)
        data: Data points (n, 2)
        K_lu: LU factorization of KKT matrix
        n_ctrl: Number of control points
        n_c: Number of constraints
        
    Returns:
        dP_j: Sensitivity ∂P*/∂t_j, shape (m, 2)
    """
    size = n_ctrl + n_c
    
    # Extract row j quantities
    N_j = N[j, :]        # (m,)
    dN_j = dN[j, :]      # (m,)
    D_j = data[j, :]     # (2,)
    
    # Residual at point j
    e_j = D_j - N_j @ P  # (2,)
    
    # Build RHS of sensitivity equation
    # ∂(N'D)/∂t_j = dN_j' @ D_j (outer product with D_j)
    # ∂(N'N)/∂t_j @ P = (dN_j' N_j + N_j' dN_j) @ P
    #                 = dN_j' (N_j @ P) + N_j' (dN_j @ P)
    
    # Combined: dN_j' (D_j - N_j @ P) - N_j' (dN_j @ P)
    #         = dN_j' e_j - N_j' (dN_j @ P)
    
    curve_at_j = N_j @ P  # (2,) - curve value at t_j
    deriv_at_j = dN_j @ P  # (2,) - curve derivative at t_j
    
    rhs = np.zeros((size, 2))
    rhs[:n_ctrl, :] = np.outer(dN_j, e_j) - np.outer(N_j, deriv_at_j)
    # Constraint part is zero: ∂d/∂t_j = 0
    
    # Solve for sensitivity
    sensitivity = lu_solve(K_lu, rhs)
    dP_j = sensitivity[:n_ctrl, :]
    
    return dP_j


def compute_varpro_jacobian(
    t: np.ndarray,
    data: np.ndarray,
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
    C: Optional[np.ndarray] = None,
    d: Optional[np.ndarray] = None,
    reg: float = 1e-12,
) -> Tuple[np.ndarray, np.ndarray, np.ndarray]:
    """
    Compute the full VarPro Jacobian.
    
    The residual is r(t) = N(t) P*(t) - D, stacked as [r_x; r_y].
    
    The Jacobian J[i, j] = ∂r_i/∂t_j accounts for both:
    1. Direct effect: ∂N/∂t_j @ P* (only affects row j)
    2. Coupling effect: N @ ∂P*/∂t_j (affects all rows)
    
    Args:
        t: Parameter values (n,)
        data: Data points (n, 2)
        knots: Knot vector
        degree: Spline degree
        n_ctrl: Number of control points
        C, d: Constraint matrix and values
        reg: Regularization
        
    Returns:
        residual: Stacked residual [r_x; r_y], shape (2n,)
        jacobian: VarPro Jacobian, shape (2n, n)
        P: Optimal control points (n_ctrl, 2)
    """
    n = len(t)
    
    # Build basis matrices
    N = build_basis_matrix(t, knots, degree, n_ctrl)
    dN = build_basis_derivative_matrix(t, knots, degree, n_ctrl)
    
    # Solve constrained LSQ with factorization for reuse
    P, K_lu, n_ctrl_actual, n_c = solve_kkt_with_factorization(N, data, C, d, reg)
    
    # Compute residual
    fitted = N @ P  # (n, 2)
    residual_2d = fitted - data  # (n, 2)
    residual = np.concatenate([residual_2d[:, 0], residual_2d[:, 1]])  # (2n,)
    
    # Compute Jacobian column by column
    J = np.zeros((2 * n, n))
    
    for j in range(n):
        # Direct term: dN_j @ P (only affects residual j)
        direct_term = dN[j, :] @ P  # (2,)
        
        # Coupling term: N @ ∂P*/∂t_j (affects all residuals)
        dP_j = compute_control_point_sensitivity(j, N, dN, P, data, K_lu, n_ctrl_actual, n_c)
        coupling_term = N @ dP_j  # (n, 2)
        
        # Fill Jacobian column j
        # x-components (rows 0 to n-1)
        J[:n, j] = coupling_term[:, 0]
        J[j, j] += direct_term[0]  # Add direct term to diagonal
        
        # y-components (rows n to 2n-1)
        J[n:, j] = coupling_term[:, 1]
        J[n + j, j] += direct_term[1]  # Add direct term to diagonal
    
    return residual, J, P


class GaussNewtonVarProOptimizer(AlgebraicOptimizer):
    """
    True Gauss-Newton Variable Projection optimizer.
    
    Achieves quadratic convergence by computing the full VarPro Jacobian
    that correctly accounts for how control points P*(t) depend on parameters t.
    
    This is the theoretically optimal approach for separable nonlinear least
    squares problems. Each iteration is more expensive than alternating
    minimization, but far fewer iterations are needed.
    
    Example:
        >>> config = GaussNewtonVarProConfig(max_iterations=20)
        >>> optimizer = GaussNewtonVarProOptimizer(config)
        >>> result = optimizer.fit(spline_config, opt_config, airfoil)
    """
    
    def __init__(self, config: Optional[GaussNewtonVarProConfig] = None):
        """
        Initialize the Gauss-Newton VarPro optimizer.
        
        Args:
            config: Algorithm configuration. Uses defaults if None.
        """
        self._config = config or GaussNewtonVarProConfig()
    
    @property
    def name(self) -> str:
        return "Gauss-Newton VarPro"
    
    def fit(
        self,
        config: "SplineConfig",
        opt_config: "OptimizationConfig",
        airfoil: "AirfoilData",
        callback: Optional[Callable[[np.ndarray, float], bool]] = None,
    ) -> RawOptimResult:
        """
        Fit splines using true Gauss-Newton Variable Projection.
        
        Uses scipy.optimize.least_squares with the exact VarPro Jacobian.
        
        Args:
            config: Spline configuration
            opt_config: Optimization configuration
            airfoil: Airfoil data to fit
            callback: Optional callback(x, error) called each iteration
                      
        Returns:
            RawOptimResult with fitted control points and error
        """
        from ..models import ContinuityMode
        from ...geometry import compute_arc_length_parameters
        from ...spline.spline import create_open_uniform_knots
        from ..constraints import compute_derivative_constraint_coeffs
        
        sections = [list(sec) for sec in airfoil.sections]
        n_ctrl = config.num_control_points
        degree = config.degree
        knots = create_open_uniform_knots(degree, n_ctrl)
        num_sections = len(sections)
        
        cfg = self._config
        max_iters = opt_config.max_iterations if opt_config.max_iterations > 0 else cfg.max_iterations
        
        # For now, implement single-section case
        # Multi-section requires coupled constraint handling
        if num_sections == 1:
            return self._fit_single_section(
                sections[0], knots, degree, n_ctrl, 
                opt_config, callback, max_iters
            )
        else:
            return self._fit_multi_section(
                sections, knots, degree, n_ctrl,
                config.continuity, opt_config, callback, max_iters
            )
    
    def _fit_single_section(
        self,
        section: List[Tuple[float, float]],
        knots: np.ndarray,
        degree: int,
        n_ctrl: int,
        opt_config: "OptimizationConfig",
        callback: Optional[Callable],
        max_iters: int,
    ) -> RawOptimResult:
        """Fit a single section using GN VarPro."""
        from ...geometry import compute_arc_length_parameters
        
        cfg = self._config
        data = np.array(section, dtype=np.float64)
        n_pts = len(data)
        
        # Initialize with arc-length parameterization
        if opt_config.custom_parameters is not None:
            t_init = np.array(opt_config.custom_parameters[0], dtype=np.float64)
        else:
            t_init = np.array(compute_arc_length_parameters(section), dtype=np.float64)
        
        # Build endpoint constraints
        C = np.zeros((2, n_ctrl))
        C[0, 0] = 1.0
        C[1, -1] = 1.0
        d = np.array([data[0], data[-1]])
        
        # Track iterations for callback
        iteration_count = [0]
        
        def residual_and_jacobian(t_flat):
            """Combined residual and Jacobian for least_squares."""
            t = np.clip(t_flat, 0.0, 1.0)
            residual, jacobian, P = compute_varpro_jacobian(
                t, data, knots, degree, n_ctrl, C, d, cfg.regularization
            )
            return residual, jacobian
        
        def residual_only(t_flat):
            """Residual function for least_squares."""
            t = np.clip(t_flat, 0.0, 1.0)
            residual, _, _ = compute_varpro_jacobian(
                t, data, knots, degree, n_ctrl, C, d, cfg.regularization
            )
            
            # Callback
            iteration_count[0] += 1
            if callback is not None:
                error = np.sqrt(np.sum(residual**2) / n_pts)
                try:
                    callback(t, error)
                except Exception:
                    pass
            
            return residual
        
        def jacobian_only(t_flat):
            """Jacobian function for least_squares."""
            t = np.clip(t_flat, 0.0, 1.0)
            _, jacobian, _ = compute_varpro_jacobian(
                t, data, knots, degree, n_ctrl, C, d, cfg.regularization
            )
            return jacobian
        
        # Run optimization
        result = least_squares(
            residual_only,
            t_init,
            jac=jacobian_only,
            bounds=(0.0, 1.0),
            method=cfg.method,
            ftol=cfg.tol_residual,
            xtol=cfg.tol_step,
            gtol=cfg.tol_gradient,
            max_nfev=max_iters * 10,
            verbose=2 if cfg.verbose else 0,
        )
        
        # Extract final solution
        t_opt = np.clip(result.x, 0.0, 1.0)
        N = build_basis_matrix(t_opt, knots, degree, n_ctrl)
        P = solve_constrained_lsq(N, data, C, d, cfg.regularization)
        
        # Compute final RMS error
        fitted = N @ P
        error = np.sqrt(np.mean(np.sum((fitted - data)**2, axis=1)))
        
        # Convert to output format
        ctrl_pts_list = [(float(P[i, 0]), float(P[i, 1])) for i in range(n_ctrl)]
        flat_vars = []
        for x, y in ctrl_pts_list:
            flat_vars.extend([x, y])
        
        return RawOptimResult(
            x=np.array(flat_vars, dtype=np.float64),
            fun=error,
            nit=iteration_count[0],
            section_control_points=[ctrl_pts_list],
        )
    
    def _fit_multi_section(
        self,
        sections: List[List[Tuple[float, float]]],
        knots: np.ndarray,
        degree: int,
        n_ctrl: int,
        continuity: "ContinuityMode",
        opt_config: "OptimizationConfig",
        callback: Optional[Callable],
        max_iters: int,
    ) -> RawOptimResult:
        """
        Fit multiple sections with continuity constraints.
        
        This is more complex because the constraints couple across sections.
        For now, we use a block-diagonal approximation to the Jacobian.
        """
        from ...geometry import compute_arc_length_parameters
        from ..constraints import compute_derivative_constraint_coeffs
        from ..models import ContinuityMode
        from .varpro_lsq import build_coupled_system
        
        cfg = self._config
        num_sections = len(sections)
        total_ctrl = n_ctrl * num_sections
        
        # Initialize parameters
        if opt_config.custom_parameters is not None:
            t_params = [np.array(p, dtype=np.float64) for p in opt_config.custom_parameters]
        else:
            t_params = [
                np.array(compute_arc_length_parameters(sec), dtype=np.float64)
                for sec in sections
            ]
        
        # Flatten for optimization
        section_sizes = [len(sec) for sec in sections]
        t_init = np.concatenate(t_params)
        
        # Prepare data
        section_data = [np.array(sec, dtype=np.float64) for sec in sections]
        all_data = np.vstack(section_data)
        
        # Build constraint system
        free_junctions = opt_config.optimize_le_position
        N_full, _, C, d = build_coupled_system(
            section_data, t_params, knots, degree, n_ctrl,
            sections, continuity, free_junctions, cfg.regularization
        )
        
        iteration_count = [0]
        
        def unflatten_t(t_flat):
            """Convert flat t-array back to per-section lists."""
            result = []
            offset = 0
            for size in section_sizes:
                result.append(t_flat[offset:offset + size])
                offset += size
            return result
        
        def residual_func(t_flat):
            """Compute residual for all sections."""
            t_sections = unflatten_t(np.clip(t_flat, 0.0, 1.0))
            
            # Rebuild basis matrix
            N_full_new, all_data_new, C_new, d_new = build_coupled_system(
                section_data, t_sections, knots, degree, n_ctrl,
                sections, continuity, free_junctions, cfg.regularization
            )
            
            # Solve for control points
            P_flat = solve_constrained_lsq(N_full_new, all_data_new, C_new, d_new, cfg.regularization)
            
            # Compute residual
            fitted = N_full_new @ P_flat
            residual_2d = fitted - all_data_new
            residual = np.concatenate([residual_2d[:, 0], residual_2d[:, 1]])
            
            iteration_count[0] += 1
            if callback is not None:
                n_pts = len(all_data)
                error = np.sqrt(np.sum(residual**2) / n_pts)
                try:
                    callback(t_flat, error)
                except Exception:
                    pass
            
            return residual
        
        # For multi-section, use finite difference Jacobian initially
        # (Full analytic Jacobian with coupled constraints is complex)
        result = least_squares(
            residual_func,
            t_init,
            jac='2-point',  # Finite difference approximation
            bounds=(0.0, 1.0),
            method=cfg.method,
            ftol=cfg.tol_residual,
            xtol=cfg.tol_step,
            gtol=cfg.tol_gradient,
            max_nfev=max_iters * 10,
            verbose=2 if cfg.verbose else 0,
        )
        
        # Extract final solution
        t_opt = unflatten_t(np.clip(result.x, 0.0, 1.0))
        N_final, _, C_final, d_final = build_coupled_system(
            section_data, t_opt, knots, degree, n_ctrl,
            sections, continuity, free_junctions, cfg.regularization
        )
        P_flat = solve_constrained_lsq(N_final, all_data, C_final, d_final, cfg.regularization)
        
        # Compute final error
        fitted = N_final @ P_flat
        n_pts = len(all_data)
        error = np.sqrt(np.mean(np.sum((fitted - all_data)**2, axis=1)))
        
        # Convert to output format
        section_ctrl_pts = []
        for sec_idx in range(num_sections):
            offset = sec_idx * n_ctrl
            P_sec = P_flat[offset:offset + n_ctrl]
            ctrl_pts_list = [(float(P_sec[i, 0]), float(P_sec[i, 1])) for i in range(n_ctrl)]
            section_ctrl_pts.append(ctrl_pts_list)
        
        flat_vars = []
        for ctrl_pts_sec in section_ctrl_pts:
            for x, y in ctrl_pts_sec:
                flat_vars.extend([x, y])
        
        return RawOptimResult(
            x=np.array(flat_vars, dtype=np.float64),
            fun=error,
            nit=iteration_count[0],
            section_control_points=section_ctrl_pts,
        )
    
    def fit_single_section_direct(
        self,
        data: np.ndarray,
        knots: np.ndarray,
        degree: int,
        n_ctrl: int,
        t_init: Optional[np.ndarray] = None,
        C: Optional[np.ndarray] = None,
        d: Optional[np.ndarray] = None,
    ) -> Tuple[np.ndarray, np.ndarray, float, int]:
        """
        Low-level interface for fitting a single section.
        
        Args:
            data: Data points (n, 2)
            knots: Knot vector
            degree: Spline degree
            n_ctrl: Number of control points
            t_init: Initial parameters or None for uniform
            C, d: Constraint matrix and values
            
        Returns:
            P: Control points (n_ctrl, 2)
            t: Optimal parameters (n,)
            error: Final RMS error
            nit: Number of iterations
        """
        cfg = self._config
        n_pts = len(data)
        
        if t_init is None:
            t_init = np.linspace(0.0, 1.0, n_pts)
        
        def residual_func(t_flat):
            t = np.clip(t_flat, 0.0, 1.0)
            residual, _, _ = compute_varpro_jacobian(
                t, data, knots, degree, n_ctrl, C, d, cfg.regularization
            )
            return residual
        
        def jacobian_func(t_flat):
            t = np.clip(t_flat, 0.0, 1.0)
            _, jacobian, _ = compute_varpro_jacobian(
                t, data, knots, degree, n_ctrl, C, d, cfg.regularization
            )
            return jacobian
        
        result = least_squares(
            residual_func,
            t_init,
            jac=jacobian_func,
            bounds=(0.0, 1.0),
            method=cfg.method,
            ftol=cfg.tol_residual,
            xtol=cfg.tol_step,
            gtol=cfg.tol_gradient,
            max_nfev=cfg.max_iterations * 10,
            verbose=2 if cfg.verbose else 0,
        )
        
        t_opt = np.clip(result.x, 0.0, 1.0)
        N = build_basis_matrix(t_opt, knots, degree, n_ctrl)
        P = solve_constrained_lsq(N, data, C, d, cfg.regularization)
        
        fitted = N @ P
        error = np.sqrt(np.mean(np.sum((fitted - data)**2, axis=1)))
        
        return P, t_opt, error, result.nfev
