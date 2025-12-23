"""
Optimization Engine
===================

Core optimization infrastructure for spline fitting.

This module provides:
    - Control point construction from optimization variables
    - Objective function for spline fitting
    - Unified optimizer interface supporting multiple algorithms
    - Early stopping and convergence detection
    - Optimization progress logging

The optimization engine handles the translation between the optimizer's
view (a flat vector of real-valued variables) and the spline's view
(structured control points with continuity constraints).
"""

from __future__ import annotations

import os
import math
import time
from datetime import datetime
from typing import (
    List, Tuple, Optional, Callable, Sequence, Any, Dict, NamedTuple
)
import numpy as np
from scipy.optimize import differential_evolution, dual_annealing, basinhopping, minimize

from .models import (
    Point2D, PointList, AirfoilData, SplineConfig, OptimizationConfig,
    FairnessWeights, FitResult, ContinuityMode, OptimizerType, ErrorMetric,
    BoundingBox, EvaluationRecord, Bounds,
)
from .spline import BSplineCurve2D
from .geometry import compute_arc_length_parameters, interpolate_along_polyline
from .fairness import compute_fairness_penalty
from .parallel import (
    compute_orthogonal_distances_parallel,
    prepare_orthogonal_distance_tasks,
)
from .formatting import format_error, format_duration, sanitize_filename


# =============================================================================
# Module State for Evaluation Tracking
# =============================================================================

_evaluation_count: int = 0
_evaluation_history: List[EvaluationRecord] = []
_iteration_count: int = 0


def reset_evaluation_tracking() -> None:
    """Reset the global evaluation counter and history."""
    global _evaluation_count, _evaluation_history, _iteration_count
    _evaluation_count = 0
    _evaluation_history = []
    _iteration_count = 0


def get_evaluation_count() -> int:
    """Return the current evaluation count."""
    return _evaluation_count


def get_evaluation_history() -> List[EvaluationRecord]:
    """Return a copy of the evaluation history."""
    return list(_evaluation_history)


def increment_iteration() -> int:
    """Increment and return the iteration counter."""
    global _iteration_count
    _iteration_count += 1
    return _iteration_count


# =============================================================================
# Optimization Result Type
# =============================================================================

class RawOptimResult(NamedTuple):
    """Raw result from an optimizer before post-processing."""
    x: np.ndarray
    fun: float
    nit: int


# =============================================================================
# Control Point Construction
# =============================================================================

def construct_control_points(
    variables: np.ndarray,
    config: SplineConfig,
    upper_surface: PointList,
    lower_surface: PointList,
    optimize_le_position: bool = False,
) -> Tuple[PointList, PointList]:
    """
    Construct control points from optimization variables.
    
    This function interprets the flat optimization variable vector
    according to the specified continuity mode and constructs the
    full set of control points for both upper and lower curves.
    
    The control points are arranged so that:
        - Upper curve goes from trailing edge to leading edge
        - Lower curve goes from leading edge to trailing edge
        - Continuity constraints are satisfied at the leading edge
    
    Args:
        variables: Flat array of optimization variables
        config: Spline configuration with continuity mode
        upper_surface: Original upper surface points (for TE location)
        lower_surface: Original lower surface points (for TE location)
        optimize_le_position: If True, extract LE (x, y) from last 2 variables
        
    Returns:
        Tuple of (upper_control_points, lower_control_points)
    """
    degree = config.degree
    n_ctrl = config.num_control_points
    mode = config.continuity
    
    # Fixed endpoints
    te_upper = upper_surface[0] if upper_surface else (1.0, 0.0)
    te_lower = lower_surface[-1] if lower_surface else (1.0, 0.0)
    
    # Leading edge: either from variables (last 2) or fixed at origin
    if optimize_le_position:
        le = (float(variables[-2]), float(variables[-1]))
    else:
        le = (0.0, 0.0)
    
    # Knot span scaling factors for derivative-to-control-point conversion
    delta_u = 1.0 / (n_ctrl - degree)
    lambda_end = delta_u / degree if degree > 0 else 0.0
    alpha_2 = (delta_u ** 2) / (degree * (degree - 1)) if degree > 1 else 0.0
    alpha_3 = (delta_u ** 3) / (degree * (degree - 1) * (degree - 2)) if degree > 2 else 0.0
    
    def unpack_points(flat: Sequence[float]) -> PointList:
        """Convert flat array to list of (x, y) tuples."""
        return [(flat[i], flat[i + 1]) for i in range(0, len(flat), 2)]
    
    # -------------------------------------------------------------------------
    # G0: Position continuity only
    # -------------------------------------------------------------------------
    if mode == ContinuityMode.G0:
        n_free = max(0, n_ctrl - 2)
        f2 = 2 * n_free
        
        upper_free = unpack_points(variables[:f2])
        lower_free = unpack_points(variables[f2:2 * f2])
        
        upper_ctrl = [te_upper] + upper_free + [le]
        lower_ctrl = [le] + lower_free + [te_lower]
        
        return upper_ctrl, lower_ctrl
    
    # -------------------------------------------------------------------------
    # G1: Tangent continuity (shared tangent direction at LE)
    # -------------------------------------------------------------------------
    if mode == ContinuityMode.G1:
        n_free = max(0, n_ctrl - 3)
        f2 = 2 * n_free
        
        upper_free = unpack_points(variables[:f2])
        lower_free = unpack_points(variables[f2:2 * f2])
        
        # Tangent parameters: angle and magnitudes
        theta, s_upper, s_lower = variables[2 * f2:2 * f2 + 3]
        
        # Tangent direction vector
        tangent = (math.cos(theta), math.sin(theta))
        
        # Control points adjacent to LE (for G1 continuity)
        # Upper: point before LE along -tangent direction
        p_upper_n1 = (le[0] - s_upper * tangent[0], 
                      le[1] - s_upper * tangent[1])
        # Lower: point after LE along +tangent direction
        p_lower_1 = (le[0] + s_lower * tangent[0],
                     le[1] + s_lower * tangent[1])
        
        upper_ctrl = [te_upper] + upper_free + [p_upper_n1, le]
        lower_ctrl = [le, p_lower_1] + lower_free + [te_lower]
        
        return upper_ctrl, lower_ctrl
    
    # -------------------------------------------------------------------------
    # G2: Curvature continuity (matching curvature at LE)
    # -------------------------------------------------------------------------
    if mode == ContinuityMode.G2:
        n_free = max(0, n_ctrl - 4)
        f2 = 2 * n_free
        
        upper_free = unpack_points(variables[:f2])
        lower_free = unpack_points(variables[f2:2 * f2])
        
        # Derivative vectors and reparameterization
        d1x, d1y, d2x, d2y, lam, mu = variables[2 * f2:2 * f2 + 6]
        
        D1_upper = (d1x, d1y)  # First derivative at LE for upper curve
        D2_upper = (d2x, d2y)  # Second derivative at LE for upper curve
        
        # Lower derivatives via reparameterization: s_lower = λ * s_upper
        # D1_lower = λ * D1_upper
        # D2_lower = λ² * D2_upper + μ * D1_upper
        D1_lower = (lam * D1_upper[0], lam * D1_upper[1])
        D2_lower = (lam * lam * D2_upper[0] + mu * D1_upper[0],
                    lam * lam * D2_upper[1] + mu * D1_upper[1])
        
        # Upper control points near LE (counting from LE = P_n)
        # P_{n-1} = P_n - λ_end * D1
        p_upper_n1 = (le[0] - lambda_end * D1_upper[0],
                      le[1] - lambda_end * D1_upper[1])
        # P_{n-2} = P_n - 2*λ_end*D1 + α_2*D2
        p_upper_n2 = (le[0] - 2 * lambda_end * D1_upper[0] + alpha_2 * D2_upper[0],
                      le[1] - 2 * lambda_end * D1_upper[1] + alpha_2 * D2_upper[1])
        
        # Lower control points near LE (counting from LE = P_0)
        # P_1 = P_0 + λ_end * D1
        p_lower_1 = (le[0] + lambda_end * D1_lower[0],
                     le[1] + lambda_end * D1_lower[1])
        # P_2 = P_0 + 2*λ_end*D1 + α_2*D2
        p_lower_2 = (le[0] + 2 * lambda_end * D1_lower[0] + alpha_2 * D2_lower[0],
                     le[1] + 2 * lambda_end * D1_lower[1] + alpha_2 * D2_lower[1])
        
        upper_ctrl = [te_upper] + upper_free + [p_upper_n2, p_upper_n1, le]
        lower_ctrl = [le, p_lower_1, p_lower_2] + lower_free + [te_lower]
        
        return upper_ctrl, lower_ctrl
    
    # -------------------------------------------------------------------------
    # G3: Curvature-rate continuity
    # -------------------------------------------------------------------------
    # mode == ContinuityMode.G3
    n_free = max(0, n_ctrl - 5)
    f2 = 2 * n_free
    
    upper_free = unpack_points(variables[:f2])
    lower_free = unpack_points(variables[f2:2 * f2])
    
    # Derivative vectors and reparameterization coefficients
    d1x, d1y, d2x, d2y, d3x, d3y, lam, mu, nu = variables[2 * f2:2 * f2 + 9]
    
    D1_upper = (d1x, d1y)
    D2_upper = (d2x, d2y)
    D3_upper = (d3x, d3y)
    
    # Reparameterization for G3:
    # D1_lower = λ * D1_upper
    # D2_lower = λ² * D2_upper + μ * D1_upper
    # D3_lower = λ³ * D3_upper + 3λμ * D2_upper + ν * D1_upper
    D1_lower = (lam * D1_upper[0], lam * D1_upper[1])
    D2_lower = (lam * lam * D2_upper[0] + mu * D1_upper[0],
                lam * lam * D2_upper[1] + mu * D1_upper[1])
    D3_lower = (lam ** 3 * D3_upper[0] + 3 * lam * mu * D2_upper[0] + nu * D1_upper[0],
                lam ** 3 * D3_upper[1] + 3 * lam * mu * D2_upper[1] + nu * D1_upper[1])
    
    # Upper control points near LE
    p_upper_n1 = (le[0] - lambda_end * D1_upper[0],
                  le[1] - lambda_end * D1_upper[1])
    p_upper_n2 = (le[0] - 2 * lambda_end * D1_upper[0] + alpha_2 * D2_upper[0],
                  le[1] - 2 * lambda_end * D1_upper[1] + alpha_2 * D2_upper[1])
    p_upper_n3 = (le[0] - 3 * lambda_end * D1_upper[0] + 3 * alpha_2 * D2_upper[0] - alpha_3 * D3_upper[0],
                  le[1] - 3 * lambda_end * D1_upper[1] + 3 * alpha_2 * D2_upper[1] - alpha_3 * D3_upper[1])
    
    # Lower control points near LE
    p_lower_1 = (le[0] + lambda_end * D1_lower[0],
                 le[1] + lambda_end * D1_lower[1])
    p_lower_2 = (le[0] + 2 * lambda_end * D1_lower[0] + alpha_2 * D2_lower[0],
                 le[1] + 2 * lambda_end * D1_lower[1] + alpha_2 * D2_lower[1])
    p_lower_3 = (le[0] + 3 * lambda_end * D1_lower[0] + 3 * alpha_2 * D2_lower[0] + alpha_3 * D3_lower[0],
                 le[1] + 3 * lambda_end * D1_lower[1] + 3 * alpha_2 * D2_lower[1] + alpha_3 * D3_lower[1])
    
    upper_ctrl = [te_upper] + upper_free + [p_upper_n3, p_upper_n2, p_upper_n1, le]
    lower_ctrl = [le, p_lower_1, p_lower_2, p_lower_3] + lower_free + [te_lower]
    
    return upper_ctrl, lower_ctrl


# =============================================================================
# Initial Guess Generation
# =============================================================================

def generate_initial_guess(
    config: SplineConfig,
    upper_surface: PointList,
    lower_surface: PointList,
    t_upper: List[float],
    t_lower: List[float],
    bounds: Sequence[Bounds],
    optimize_le_position: bool = False,
) -> np.ndarray:
    """
    Generate a data-driven initial guess for local optimizers.
    
    The guess is constructed by:
        1. Distributing free control points along the original polylines
        2. Estimating derivative vectors from neighboring points
        3. Clamping all values to the provided bounds
    
    Args:
        config: Spline configuration
        upper_surface: Original upper surface points
        lower_surface: Original lower surface points
        t_upper: Arc-length parameters for upper surface
        t_lower: Arc-length parameters for lower surface
        bounds: Variable bounds for clamping
        optimize_le_position: If True, append LE (x, y) initial guess
        
    Returns:
        Initial guess as a numpy array
    """
    degree = config.degree
    n_ctrl = config.num_control_points
    mode = config.continuity
    
    le = np.array([0.0, 0.0])
    
    # Knot scaling factors
    delta_u = 1.0 / (n_ctrl - degree)
    lambda_end = delta_u / degree if degree > 0 else 0.0
    alpha_2 = (delta_u ** 2) / (degree * (degree - 1)) if degree > 1 else 0.0
    alpha_3 = (delta_u ** 3) / (degree * (degree - 1) * (degree - 2)) if degree > 2 else 0.0
    
    def flatten_points(points: PointList) -> List[float]:
        """Flatten list of (x, y) to [x0, y0, x1, y1, ...]."""
        result = []
        for x, y in points:
            result.extend([float(x), float(y)])
        return result
    
    def safe_normalize(v: np.ndarray) -> np.ndarray:
        """Normalize vector, returning unit x if degenerate."""
        mag = float(np.hypot(v[0], v[1]))
        return v / mag if mag > 1e-12 else np.array([1.0, 0.0])
    
    def get_vector(point_a: Point2D, point_b: Point2D) -> np.ndarray:
        """Vector from point_a to point_b."""
        return np.array([point_b[0] - point_a[0], point_b[1] - point_a[1]])
    
    # Sample interior points along polylines
    if mode == ContinuityMode.G0:
        n_free = max(0, n_ctrl - 2)
        t_interior = [i / (n_ctrl - 1) for i in range(1, n_ctrl - 1)]
        upper_free = interpolate_along_polyline(upper_surface, t_upper, t_interior)
        lower_free = interpolate_along_polyline(lower_surface, t_lower, t_interior)
        x0 = flatten_points(upper_free) + flatten_points(lower_free)
        
    elif mode == ContinuityMode.G1:
        n_free = max(0, n_ctrl - 3)
        t_interior = [i / (n_ctrl - 1) for i in range(1, n_ctrl - 2)]
        upper_free = interpolate_along_polyline(upper_surface, t_upper, t_interior)
        lower_free = interpolate_along_polyline(lower_surface, t_lower, t_interior)
        
        # Estimate tangent from neighbors of LE
        v_upper = get_vector(upper_surface[-2], le) if len(upper_surface) >= 2 else np.array([1.0, 0.0])
        v_lower = get_vector(le, lower_surface[1]) if len(lower_surface) >= 2 else np.array([1.0, 0.0])
        
        t_upper_dir = safe_normalize(v_upper)
        t_lower_dir = safe_normalize(v_lower)
        
        # Average tangent direction
        tangent = t_upper_dir + t_lower_dir
        mag = float(np.hypot(tangent[0], tangent[1]))
        if mag <= 1e-12:
            tangent = t_lower_dir if np.hypot(t_lower_dir[0], t_lower_dir[1]) > 1e-12 else t_upper_dir
            theta = math.atan2(tangent[1], tangent[0])
        else:
            theta = math.atan2(tangent[1] / mag, tangent[0] / mag)
        
        s_upper = float(np.hypot(v_upper[0], v_upper[1]))
        s_lower = float(np.hypot(v_lower[0], v_lower[1]))
        
        x0 = flatten_points(upper_free) + flatten_points(lower_free) + [theta, s_upper, s_lower]
        
    elif mode == ContinuityMode.G2:
        n_free = max(0, n_ctrl - 4)
        t_interior = [i / (n_ctrl - 1) for i in range(1, n_ctrl - 3)]
        upper_free = interpolate_along_polyline(upper_surface, t_upper, t_interior)
        lower_free = interpolate_along_polyline(lower_surface, t_lower, t_interior)
        
        # Estimate D1 from nearest neighbor
        v_upper = get_vector(upper_surface[-2], le) if len(upper_surface) >= 2 else np.array([1.0, 0.0])
        D1_upper = v_upper / lambda_end if lambda_end > 1e-12 else v_upper
        
        # Estimate D2 from second neighbor
        if alpha_2 > 1e-12 and len(upper_surface) >= 3:
            A = np.array(upper_surface[-3])
            D2_upper = (A - le + 2 * lambda_end * D1_upper) / alpha_2
        else:
            D2_upper = np.array([0.0, 0.0])
        
        lam = 1.0  # Default reparameterization
        mu = 0.0
        
        x0 = (flatten_points(upper_free) + flatten_points(lower_free) +
              [D1_upper[0], D1_upper[1], D2_upper[0], D2_upper[1], lam, mu])
        
    else:  # G3
        n_free = max(0, n_ctrl - 5)
        t_interior = [i / (n_ctrl - 1) for i in range(1, n_ctrl - 4)]
        upper_free = interpolate_along_polyline(upper_surface, t_upper, t_interior)
        lower_free = interpolate_along_polyline(lower_surface, t_lower, t_interior)
        
        # Estimate derivatives
        v_upper = get_vector(upper_surface[-2], le) if len(upper_surface) >= 2 else np.array([1.0, 0.0])
        D1_upper = v_upper / lambda_end if lambda_end > 1e-12 else v_upper
        
        if alpha_2 > 1e-12 and len(upper_surface) >= 3:
            A = np.array(upper_surface[-3])
            D2_upper = (A - le + 2 * lambda_end * D1_upper) / alpha_2
        else:
            D2_upper = np.array([0.0, 0.0])
        
        if alpha_3 > 1e-12 and len(upper_surface) >= 4:
            B = np.array(upper_surface[-4])
            D3_upper = (le - B + 3 * lambda_end * D1_upper - 3 * alpha_2 * D2_upper) / alpha_3
        else:
            D3_upper = np.array([0.0, 0.0])
        
        lam, mu, nu = 1.0, 0.0, 0.0
        
        x0 = (flatten_points(upper_free) + flatten_points(lower_free) +
              [D1_upper[0], D1_upper[1], D2_upper[0], D2_upper[1],
               D3_upper[0], D3_upper[1], lam, mu, nu])
    
    # Append LE position initial guess if optimizing it
    if optimize_le_position:
        x0 = list(x0) + [0.0, 0.0]  # Start at origin
    
    # Clamp to bounds
    x0_clamped = []
    for i, val in enumerate(x0):
        lo, hi = bounds[i]
        lo = lo if lo is not None else float('-inf')
        hi = hi if hi is not None else float('inf')
        x0_clamped.append(min(max(float(val), float(lo)), float(hi)))
    
    return np.array(x0_clamped, dtype=np.float64)


# =============================================================================
# Objective Function
# =============================================================================

def compute_fitting_error(
    variables: np.ndarray,
    config: SplineConfig,
    opt_config: OptimizationConfig,
    upper_surface: PointList,
    lower_surface: PointList,
    t_upper: List[float],
    t_lower: List[float],
    fairness_weights: FairnessWeights,
    optimize_le_position: bool = False,
) -> float:
    """
    Compute the spline fitting objective function.
    
    This is the function minimized by the optimizer. It combines:
        1. Data fitting error (distance from data points to curves)
        2. Fairness regularization (optional smoothness penalties)
    
    Args:
        variables: Current optimization variable vector
        config: Spline configuration
        opt_config: Optimization configuration (metric selection)
        upper_surface: Target upper surface points
        lower_surface: Target lower surface points
        t_upper: Parameter values for upper surface
        t_lower: Parameter values for lower surface
        fairness_weights: Weights for regularization terms
        optimize_le_position: If True, LE position is in variables
        
    Returns:
        Total objective function value
    """
    global _evaluation_count, _evaluation_history, _iteration_count
    _evaluation_count += 1
    
    try:
        # Build curves from current variables
        upper_ctrl, lower_ctrl = construct_control_points(
            variables, config, upper_surface, lower_surface,
            optimize_le_position=optimize_le_position,
        )
        
        upper_curve = BSplineCurve2D(config.degree, upper_ctrl)
        lower_curve = BSplineCurve2D(config.degree, lower_ctrl)
        
        # Convert surfaces to numpy arrays
        upper_arr = np.array(upper_surface, dtype=np.float64)
        lower_arr = np.array(lower_surface, dtype=np.float64)
        
        # Compute data fitting error
        metric = opt_config.metric
        
        if metric in (ErrorMetric.ORTHOGONAL, ErrorMetric.ORTHOGONAL_LOCAL):
            # Orthogonal (closest-point) distance
            local_search = (metric == ErrorMetric.ORTHOGONAL_LOCAL)
            
            # Prepare upper curve tasks
            upper_tasks = prepare_orthogonal_distance_tasks(
                upper_curve.knot_vector,
                np.array([p[0] for p in upper_curve.control_points]),
                np.array([p[1] for p in upper_curve.control_points]),
                config.degree,
                upper_arr,
                np.array(t_upper) if local_search else None,
                local_search=local_search,
            )
            
            # Prepare lower curve tasks
            lower_tasks = prepare_orthogonal_distance_tasks(
                lower_curve.knot_vector,
                np.array([p[0] for p in lower_curve.control_points]),
                np.array([p[1] for p in lower_curve.control_points]),
                config.degree,
                lower_arr,
                np.array(t_lower) if local_search else None,
                local_search=local_search,
            )
            
            # Compute distances in parallel
            upper_dists = compute_orthogonal_distances_parallel(upper_tasks)
            lower_dists = compute_orthogonal_distances_parallel(lower_tasks)
            
            # Check for failures
            if (not upper_dists or not lower_dists or
                    any(not math.isfinite(d) for d in upper_dists + lower_dists)):
                data_error = 1e6
            else:
                upper_mean = sum(upper_dists) / len(upper_dists)
                lower_mean = sum(lower_dists) / len(lower_dists)
                data_error = 0.5 * (upper_mean + lower_mean)
        else:
            # Parametric (corresponding-point) distance
            t_up = np.array(t_upper, dtype=np.float64)
            t_lo = np.array(t_lower, dtype=np.float64)
            
            su_x, su_y = upper_curve.evaluate_array(t_up)
            sl_x, sl_y = lower_curve.evaluate_array(t_lo)
            
            upper_err = np.hypot(su_x - upper_arr[:, 0], su_y - upper_arr[:, 1])
            lower_err = np.hypot(sl_x - lower_arr[:, 0], sl_y - lower_arr[:, 1])
            
            n_total = len(upper_arr) + len(lower_arr)
            total_sum = float(np.sum(upper_err) + np.sum(lower_err))
            
            if np.isfinite(total_sum) and n_total > 0:
                data_error = total_sum / n_total
            else:
                data_error = 1e6
        
        # Compute fairness regularization
        regularization = 0.0
        if fairness_weights.is_enabled:
            try:
                regularization = compute_fairness_penalty(
                    upper_ctrl, lower_ctrl,
                    upper_curve, lower_curve,
                    fairness_weights
                )
            except Exception:
                regularization = 0.0
        
        result = float(data_error) + float(regularization)
        
        # Record evaluation
        _evaluation_history.append(EvaluationRecord(
            evaluation_number=_evaluation_count,
            iteration_number=_iteration_count,
            error_value=result,
        ))
        
        return result
        
    except Exception:
        _evaluation_history.append(EvaluationRecord(
            evaluation_number=_evaluation_count,
            iteration_number=_iteration_count,
            error_value=1e6,
        ))
        return 1e6


# =============================================================================
# Early Stopping
# =============================================================================

class EarlyStopException(Exception):
    """Raised to signal early termination of optimization."""
    pass


# =============================================================================
# Optimizer Error Logger
# =============================================================================

class OptimizerErrorLogger:
    """
    Logs optimization progress to CSV files for post-analysis.
    
    Each run generates a separate timestamped log file containing
    iteration number, evaluation count, and error value.
    
    Example log file:
        # Optimizer Error Log
        # Run: SD7080
        # Optimizer: de
        # Start Time: 2025-12-03T15:30:27
        iteration,evaluation,error
        1,15,0.002345678901
        2,30,0.001234567890
        ...
    """
    
    DEFAULT_LOG_DIR = os.path.join(os.path.dirname(os.path.dirname(__file__)), "optimizer_logs")
    
    def __init__(self, run_name: str = "unnamed", log_dir: Optional[str] = None):
        """
        Initialize a new logger for an optimization run.
        
        Args:
            run_name: Descriptive name for this run (e.g., airfoil name)
            log_dir: Directory for log files (default: optimizer_logs)
        """
        self.run_name = run_name
        self.start_time = datetime.now()
        self.log_dir = log_dir or self.DEFAULT_LOG_DIR
        
        self.iterations: List[int] = []
        self.evaluations: List[int] = []
        self.errors: List[float] = []
        self.elapsed_times: List[float] = []
        
        self._file_path: Optional[str] = None
    
    def log(self, iteration: int, evaluation: int, error: float, elapsed: float = 0.0) -> None:
        """
        Record an iteration's data.
        
        Args:
            iteration: Iteration number
            evaluation: Cumulative evaluation count
            error: Current best error value
            elapsed: Elapsed time in seconds since optimization start
        """
        self.iterations.append(iteration)
        self.evaluations.append(evaluation)
        self.errors.append(error)
        self.elapsed_times.append(elapsed)
    
    def save(self, optimizer_key: str = "unknown", extra_info: str = "") -> Optional[str]:
        """
        Save the log to a CSV file.
        
        Args:
            optimizer_key: Name of the optimizer used
            extra_info: Additional info for the file header
            
        Returns:
            Path to the saved file, or None if save failed
        """
        if not self.iterations:
            return None
        
        # Ensure log directory exists
        os.makedirs(self.log_dir, exist_ok=True)
        
        # Generate filename
        timestamp = self.start_time.strftime("%Y%m%d_%H%M%S")
        safe_name = sanitize_filename(self.run_name)
        filename = f"{timestamp}_{safe_name}_{optimizer_key}.csv"
        self._file_path = os.path.join(self.log_dir, filename)
        
        try:
            with open(self._file_path, "w", encoding="utf-8") as f:
                # Write header comments
                f.write("# Optimizer Error Log\n")
                f.write(f"# Run: {self.run_name}\n")
                f.write(f"# Optimizer: {optimizer_key}\n")
                f.write(f"# Start Time: {self.start_time.isoformat()}\n")
                if extra_info:
                    f.write(f"# Info: {extra_info}\n")
                f.write(f"# Total Iterations: {len(self.iterations)}\n")
                if self.evaluations:
                    f.write(f"# Total Evaluations: {self.evaluations[-1]}\n")
                if self.errors:
                    f.write(f"# Final Error: {self.errors[-1]:.12e}\n")
                    f.write(f"# Min Error: {min(self.errors):.12e}\n")
                if self.elapsed_times:
                    f.write(f"# Total Time: {self.elapsed_times[-1]:.3f}s\n")
                f.write("#\n")
                f.write("iteration,evaluation,error,elapsed_s\n")
                
                # Write data
                for it, ev, err, t in zip(self.iterations, self.evaluations, self.errors, self.elapsed_times):
                    f.write(f"{it},{ev},{err:.12e},{t:.3f}\n")
            
            return self._file_path
            
        except Exception as e:
            print(f"Failed to save optimizer log: {e}")
            return None
    
    @property
    def file_path(self) -> Optional[str]:
        """Return the path of the saved log file, or None if not saved."""
        return self._file_path


# =============================================================================
# Optimizer Dispatch
# =============================================================================

def run_optimization(
    config: SplineConfig,
    opt_config: OptimizationConfig,
    airfoil: AirfoilData,
    fairness_weights: FairnessWeights,
    bounds: Sequence[Bounds],
    callback: Optional[Callable[[np.ndarray, float], bool]] = None,
) -> RawOptimResult:
    """
    Run the optimization algorithm to fit splines to airfoil data.
    
    This is the main entry point for the optimization engine. It:
        1. Prepares parameters based on configuration
        2. Dispatches to the appropriate optimizer
        3. Handles early stopping and callbacks
    
    Args:
        config: Spline configuration
        opt_config: Optimization configuration
        airfoil: Airfoil data to fit
        fairness_weights: Regularization weights
        bounds: Variable bounds
        callback: Optional callback(x, error) returning True to stop
        
    Returns:
        RawOptimResult with best solution found
    """
    upper_surface = list(airfoil.upper_surface)
    lower_surface = list(airfoil.lower_surface)
    t_upper = compute_arc_length_parameters(upper_surface)
    t_lower = compute_arc_length_parameters(lower_surface)
    
    optimize_le = opt_config.optimize_le_position
    
    def objective(x):
        return compute_fitting_error(
            x, config, opt_config,
            upper_surface, lower_surface,
            t_upper, t_lower,
            fairness_weights,
            optimize_le_position=optimize_le,
        )
    
    optimizer = opt_config.optimizer
    
    # Prepare common options
    options = {
        "maxiter": opt_config.max_iterations,
        "seed": opt_config.random_seed,
    }
    
    # -------------------------------------------------------------------------
    # Global Optimizers
    # -------------------------------------------------------------------------
    
    if optimizer == OptimizerType.DE:
        # Differential Evolution
        def de_callback(xk, convergence):
            if callback is None:
                return False
            try:
                err = objective(xk)
                return bool(callback(xk, err))
            except Exception:
                return False
        
        result = differential_evolution(
            objective,
            bounds=bounds,
            callback=de_callback,
            maxiter=options["maxiter"],
            seed=options["seed"],
            workers=1,  # Parallelism handled in objective
            updating="deferred",
            polish=False,
            tol=0,
            disp=False,
        )
        
        return RawOptimResult(
            x=np.asarray(result.x, dtype=np.float64),
            fun=float(result.fun) if np.isfinite(result.fun) else float('inf'),
            nit=int(result.nit),
        )
    
    elif optimizer == OptimizerType.DA:
        # Dual Annealing
        def da_callback(x, f, context):
            if callback is None:
                return False
            try:
                return bool(callback(np.asarray(x), float(f)))
            except Exception:
                return False
        
        result = dual_annealing(
            objective,
            bounds=bounds,
            callback=da_callback,
            maxiter=options["maxiter"],
            seed=options["seed"],
        )
        
        return RawOptimResult(
            x=np.asarray(result.x, dtype=np.float64),
            fun=float(result.fun) if np.isfinite(result.fun) else float('inf'),
            nit=int(result.nit),
        )
    
    elif optimizer == OptimizerType.BH:
        # Basin-hopping
        def bh_callback(x, f, accept):
            if callback is None:
                return False
            try:
                return bool(callback(np.asarray(x), float(f)))
            except Exception:
                return False
        
        # Start from midpoint of bounds
        x0 = np.array([(lo + hi) * 0.5 for lo, hi in bounds], dtype=np.float64)
        
        result = basinhopping(
            objective,
            x0=x0,
            niter=options["maxiter"],
            callback=bh_callback,
            seed=options["seed"],
            minimizer_kwargs={"method": "SLSQP", "bounds": bounds},
            disp=False,
        )
        
        return RawOptimResult(
            x=np.asarray(result.x, dtype=np.float64),
            fun=float(result.fun) if np.isfinite(result.fun) else float('inf'),
            nit=int(getattr(result, "niter", 0)),
        )
    
    # -------------------------------------------------------------------------
    # Local Optimizers
    # -------------------------------------------------------------------------
    
    # Generate initial guess
    x0 = generate_initial_guess(
        config, upper_surface, lower_surface, t_upper, t_lower, bounds,
        optimize_le_position=optimize_le,
    )
    
    method_map = {
        OptimizerType.NELDER_MEAD: "Nelder-Mead",
        OptimizerType.POWELL: "Powell",
        OptimizerType.CG: "CG",
        OptimizerType.BFGS: "BFGS",
        OptimizerType.L_BFGS_B: "L-BFGS-B",
        OptimizerType.TNC: "TNC",
        OptimizerType.COBYLA: "COBYLA",
        OptimizerType.SLSQP: "SLSQP",
    }
    
    method_name = method_map.get(optimizer, "Nelder-Mead")
    last_x = x0.copy()
    
    def local_callback(xk):
        nonlocal last_x
        last_x = np.asarray(xk, dtype=np.float64)
        if callback is None:
            return
        try:
            fval = objective(last_x)
            if callback(last_x, fval):
                raise EarlyStopException("Early stop requested")
        except EarlyStopException:
            raise
        except Exception:
            pass
    
    try:
        min_options = {"maxiter": options["maxiter"], "disp": False}
        if method_name == "SLSQP":
            min_options["ftol"] = 0
        
        result = minimize(
            objective,
            x0=x0,
            method=method_name,
            callback=local_callback,
            tol=0,
            options=min_options,
        )
        
        return RawOptimResult(
            x=np.asarray(result.x, dtype=np.float64),
            fun=float(result.fun) if np.isfinite(result.fun) else objective(result.x),
            nit=int(getattr(result, "nit", 0)),
        )
        
    except EarlyStopException:
        # Return best known solution
        try:
            f_best = objective(last_x)
        except Exception:
            f_best = float('inf')
        
        return RawOptimResult(x=last_x, fun=f_best, nit=_iteration_count)
