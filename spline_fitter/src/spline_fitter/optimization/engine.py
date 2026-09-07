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
    List, Tuple, Optional, Callable, Sequence, Any, Dict
)
import numpy as np

from .models import (
    Point2D, PointList, AirfoilData, SplineConfig, OptimizationConfig,
    FairnessWeights, FitResult, ContinuityMode, OptimizerType, ErrorMetric,
    BoundingBox, IterationRecord, Bounds,
)
from .optimizers import (
    RawOptimResult,
    EarlyStopException,
    get_optimizer,
)
from .constraints import compute_derivative_constraint_coeffs
from ..spline.spline import BSplineCurve2D, create_open_uniform_knots
from ..geometry import compute_arc_length_parameters, interpolate_along_polyline
from ..spline.fairness import compute_fairness_penalty
from .objective_functions.parametric import compute_parametric_error
from .objective_functions.orthogonal import compute_orthogonal_error
from ..formatting import format_error, format_duration, sanitize_filename


# =============================================================================
# Module State for Evaluation Tracking
# =============================================================================

_evaluation_count: int = 0
_iteration_count: int = 0


def reset_iteration_tracking() -> None:
    """Reset the global evaluation counter and iteration counter."""
    global _evaluation_count, _iteration_count
    _evaluation_count = 0
    _iteration_count = 0

# Backwards compatibility alias
reset_evaluation_tracking = reset_iteration_tracking


def get_evaluation_count() -> int:
    """Return the current evaluation count."""
    return _evaluation_count


def increment_evaluation() -> int:
    """Increment and return the evaluation counter (called by objective function)."""
    global _evaluation_count
    _evaluation_count += 1
    return _evaluation_count


def increment_iteration() -> int:
    """Increment and return the iteration counter."""
    global _iteration_count
    _iteration_count += 1
    return _iteration_count


# =============================================================================
# Control Point Construction
# =============================================================================

def construct_control_points(
    variables: np.ndarray,
    config: SplineConfig,
    sections: List[PointList],
    optimize_le_position: bool = False,
) -> List[PointList]:
    """
    Construct control points for n curve sections from optimization variables.
    
    This function interprets the flat optimization variable vector
    according to the specified continuity mode and constructs the
    full set of control points for all n sections.
    
    For n=1 (single wrap-around curve):
        - No junctions, just free control points + endpoints
        
    For n>=2:
        - Each section has free control points
        - n-1 junctions with continuity constraint parameters
        - Constraints applied at each junction based on ContinuityMode
    
    Variable layout:
        [section_0_free_pts, section_1_free_pts, ..., section_{n-1}_free_pts,
         junction_0_params, junction_1_params, ..., junction_{n-2}_params]
    
    Args:
        variables: Flat array of optimization variables
        config: Spline configuration with continuity mode
        sections: List of n point lists (original section data for endpoints)
        optimize_le_position: If True, extract LE (x, y) from variables (only for n>=2)
        
    Returns:
        List of n control point lists, one per section
    """
    degree = config.degree
    n_ctrl = config.num_control_points
    mode = config.continuity
    num_sections = len(sections)
    
    # Create knot vector for derivative coefficient computation
    knots = create_open_uniform_knots(degree, n_ctrl)
    
    def unpack_points(flat: Sequence[float]) -> PointList:
        """Convert flat array to list of (x, y) tuples."""
        return [(flat[i], flat[i + 1]) for i in range(0, len(flat), 2)]
    
    # -------------------------------------------------------------------------
    # Special case: n=1 (single wrap-around curve, no junctions)
    # -------------------------------------------------------------------------
    if num_sections == 1:
        # For n=1, all control points are free except endpoints
        section = sections[0]
        start_pt = section[0]
        end_pt = section[-1]
        
        n_free = max(0, n_ctrl - 2)  # Exclude start and end
        f2 = 2 * n_free
        
        free_pts = unpack_points(variables[:f2])
        ctrl_pts = [start_pt] + free_pts + [end_pt]
        
        return [ctrl_pts]
    
    # -------------------------------------------------------------------------
    # General case: n>=2 (junctions with continuity constraints)
    # -------------------------------------------------------------------------
    num_junctions = num_sections - 1
    
    # Number of free control points per section
    # Each section has: [start_endpoint] + [free_pts] + [constrained_junction_pts]
    # For interior sections, both ends have junction constraints
    # For end sections, one end is free (airfoil endpoint), one has junction constraints
    
    n_constrained = mode.constrained_control_points  # CPs constrained at each junction side
    
    # For end sections (first and last):
    #   n_ctrl = 1 (endpoint) + n_free + n_constrained (junction side)
    # For interior sections (if n > 2):
    #   n_ctrl = n_constrained (left junction) + n_free + n_constrained (right junction)
    #   But the shared junction point counts once, so effectively:
    #   n_ctrl = 1 (shared point) + (n_constrained-1) + n_free + (n_constrained-1) + 1
    
    # Simplified: for uniform treatment, each section has some free CPs
    # n_free_per_section = n_ctrl - 1 (endpoint) - (n_constrained - 1) (junction side)
    # But for sections in the middle, both ends are junction-constrained
    
    # Let's use a simpler approach: 
    # - First section: 1 endpoint + n_free + (n_constrained-1) junction CPs + 1 shared junction point
    # - Interior sections: 1 shared junction + (n_constrained-1) + n_free + (n_constrained-1) + 1 shared
    # - Last section: 1 shared junction + (n_constrained-1) + n_free + 1 endpoint
    
    # For simplicity, let's compute n_free for each position
    def get_n_free_for_section(section_idx: int) -> int:
        """Get number of free control points for a section."""
        if num_sections == 1:
            return n_ctrl - 2  # Just endpoints
        elif section_idx == 0:
            # First section: 1 endpoint + n_free + n_constrained junction CPs
            return max(0, n_ctrl - 1 - n_constrained)
        elif section_idx == num_sections - 1:
            # Last section: n_constrained junction CPs + n_free + 1 endpoint
            return max(0, n_ctrl - 1 - n_constrained)
        else:
            # Interior: n_constrained left + n_free + n_constrained right (but shared points)
            return max(0, n_ctrl - 2 * n_constrained + 1)
    
    # Calculate total free point variables
    total_free_pts = sum(get_n_free_for_section(i) for i in range(num_sections))
    free_vars_end = 2 * total_free_pts  # x, y for each point
    
    # Extract free points for each section
    section_free_pts = []
    var_idx = 0
    for i in range(num_sections):
        n_free = get_n_free_for_section(i)
        f2 = 2 * n_free
        section_free_pts.append(unpack_points(variables[var_idx:var_idx + f2]))
        var_idx += f2
    
    # Junction parameters start after free points
    junction_var_start = free_vars_end
    
    # Determine junction parameter count based on continuity mode
    # (Only parametric/C^n continuity is supported)
    if mode == ContinuityMode.G0:
        params_per_junction = 0  # Junction point is just the shared endpoint
    elif mode == ContinuityMode.G1:
        params_per_junction = 2  # D1x, D1y (same derivative both sides)
    elif mode == ContinuityMode.G2:
        params_per_junction = 4  # D1x, D1y, D2x, D2y
    else:  # G3
        params_per_junction = 6  # D1x, D1y, D2x, D2y, D3x, D3y
    
    # For n=2 with optimize_le_position, extract LE from end of variables
    # (This is a special case for backward compatibility with LE optimization)
    le_offset = 2 if optimize_le_position and num_sections >= 2 else 0
    
    # Build control points for each section
    result = []
    
    for section_idx in range(num_sections):
        section = sections[section_idx]
        free_pts = section_free_pts[section_idx]
        
        # Determine endpoints and junction constraints
        if section_idx == 0:
            # First section: starts at airfoil start, ends at first junction
            start_pt = section[0]
            junction_idx = 0
            
            # Get junction point
            if optimize_le_position and num_sections >= 2:
                # For n=2 with LE optimization, junction is the LE
                junction_pt = (float(variables[-2]), float(variables[-1]))
            else:
                # Junction point is the last point of this section
                junction_pt = section[-1]
            
            # Compute constrained CPs at junction end
            if mode == ContinuityMode.G0:
                # Just position continuity
                ctrl_pts = [start_pt] + free_pts + [junction_pt]
            else:
                # Higher continuity - extract junction parameters
                jp_start = junction_var_start + junction_idx * params_per_junction
                junction_params = variables[jp_start:jp_start + params_per_junction]
                
                constrained_end = _compute_junction_cps_before(
                    junction_pt, junction_params, mode, knots, n_ctrl, degree
                )
                ctrl_pts = [start_pt] + free_pts + constrained_end + [junction_pt]
                
        elif section_idx == num_sections - 1:
            # Last section: starts at last junction, ends at airfoil end
            junction_idx = section_idx - 1
            end_pt = section[-1]
            
            # Get junction point (same as end of previous section)
            if optimize_le_position and num_sections == 2:
                junction_pt = (float(variables[-2]), float(variables[-1]))
            else:
                junction_pt = section[0]
            
            # Compute constrained CPs at junction start
            if mode == ContinuityMode.G0:
                ctrl_pts = [junction_pt] + free_pts + [end_pt]
            else:
                jp_start = junction_var_start + junction_idx * params_per_junction
                junction_params = variables[jp_start:jp_start + params_per_junction]
                
                constrained_start = _compute_junction_cps_after(
                    junction_pt, junction_params, mode, knots, n_ctrl, degree
                )
                ctrl_pts = [junction_pt] + constrained_start + free_pts + [end_pt]
        else:
            # Interior section: junction at both ends
            left_junction_idx = section_idx - 1
            right_junction_idx = section_idx
            
            left_junction_pt = section[0]
            right_junction_pt = section[-1]
            
            if mode == ContinuityMode.G0:
                ctrl_pts = [left_junction_pt] + free_pts + [right_junction_pt]
            else:
                # Left junction constrained CPs (after junction)
                jp_left_start = junction_var_start + left_junction_idx * params_per_junction
                left_params = variables[jp_left_start:jp_left_start + params_per_junction]
                constrained_left = _compute_junction_cps_after(
                    left_junction_pt, left_params, mode, knots, n_ctrl, degree
                )
                
                # Right junction constrained CPs (before junction)
                jp_right_start = junction_var_start + right_junction_idx * params_per_junction
                right_params = variables[jp_right_start:jp_right_start + params_per_junction]
                constrained_right = _compute_junction_cps_before(
                    right_junction_pt, right_params, mode, knots, n_ctrl, degree
                )
                
                ctrl_pts = [left_junction_pt] + constrained_left + free_pts + constrained_right + [right_junction_pt]
        
        result.append(ctrl_pts)
    
    return result


def _compute_junction_cps_before(
    junction_pt: Point2D,
    params: np.ndarray,
    mode: ContinuityMode,
    knots: np.ndarray,
    n_ctrl: int,
    degree: int,
) -> PointList:
    """
    Compute constrained control points BEFORE a junction (approaching it).
    
    These are the control points on the incoming curve side, 
    ordered from free region toward the junction.
    
    Uses correct B-spline derivative formulas that account for knot spacing.
    Uses parametric (C^n) continuity where derivatives match exactly.
    
    Args:
        junction_pt: The junction point (x, y)
        params: Junction parameters from optimizer [D1x, D1y, ...]
        mode: Continuity mode (G1/G2/G3)
        knots: B-spline knot vector
        n_ctrl: Number of control points
        degree: B-spline degree
    """
    if mode == ContinuityMode.G1:
        # Parametric G1: params = [D1x, D1y]
        d1x, d1y = params
        D1 = (d1x, d1y)
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1, None, None, knots, n_ctrl, degree, mode, is_before=True
        )
    
    elif mode == ContinuityMode.G2:
        # Parametric G2: params = [D1x, D1y, D2x, D2y]
        d1x, d1y, d2x, d2y = params
        D1 = (d1x, d1y)
        D2 = (d2x, d2y)
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1, D2, None, knots, n_ctrl, degree, mode, is_before=True
        )
    
    else:  # G3
        # Parametric G3: params = [D1x, D1y, D2x, D2y, D3x, D3y]
        d1x, d1y, d2x, d2y, d3x, d3y = params
        D1 = (d1x, d1y)
        D2 = (d2x, d2y)
        D3 = (d3x, d3y)
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1, D2, D3, knots, n_ctrl, degree, mode, is_before=True
        )


def _compute_junction_cps_after(
    junction_pt: Point2D,
    params: np.ndarray,
    mode: ContinuityMode,
    knots: np.ndarray,
    n_ctrl: int,
    degree: int,
) -> PointList:
    """
    Compute constrained control points AFTER a junction (leaving it).
    
    These are the control points on the outgoing curve side,
    ordered from junction toward free region.
    
    Uses parametric (C^n) continuity where derivatives match exactly on both sides.
    
    Uses correct B-spline derivative formulas that account for knot spacing.
    
    Args:
        junction_pt: The junction point (x, y)
        params: Junction parameters from optimizer [D1x, D1y, ...]
        mode: Continuity mode (G1/G2/G3)
        knots: B-spline knot vector
        n_ctrl: Number of control points
        degree: B-spline degree
    """
    if mode == ContinuityMode.G1:
        # Parametric G1: params = [D1x, D1y] - same derivative both sides
        d1x, d1y = params
        D1 = (d1x, d1y)
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1, None, None, knots, n_ctrl, degree, mode, is_before=False
        )
    
    elif mode == ContinuityMode.G2:
        # Parametric G2: params = [D1x, D1y, D2x, D2y] - same derivatives both sides
        d1x, d1y, d2x, d2y = params
        D1_after = (d1x, d1y)
        D2_after = (d2x, d2y)
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1_after, D2_after, None, knots, n_ctrl, degree, mode, is_before=False
        )
    
    else:  # G3
        # Parametric G3: params = [D1x, D1y, D2x, D2y, D3x, D3y] - same derivatives both sides
        d1x, d1y, d2x, d2y, d3x, d3y = params
        D1_after = (d1x, d1y)
        D2_after = (d2x, d2y)
        D3_after = (d3x, d3y)
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1_after, D2_after, D3_after, knots, n_ctrl, degree, mode, is_before=False
        )


# =============================================================================
# Initial Guess Generation
# =============================================================================

def generate_initial_guess(
    config: SplineConfig,
    sections: List[PointList],
    t_params: List[List[float]],
    bounds: Sequence[Bounds],
    optimize_le_position: bool = False,
) -> np.ndarray:
    """
    Generate a data-driven initial guess for n-section optimization.
    
    Args:
        config: Spline configuration
        sections: List of n section point lists
        t_params: Arc-length parameters for each section
        bounds: Variable bounds for clamping
        optimize_le_position: If True, append LE (x, y) initial guess (n>=2 only)
        
    Returns:
        Initial guess as a numpy array
    """
    degree = config.degree
    n_ctrl = config.num_control_points
    mode = config.continuity
    num_sections = len(sections)
    
    # Knot scaling factors
    delta_u = 1.0 / (n_ctrl - degree)
    lambda_end = delta_u / degree if degree > 0 else 0.0
    alpha_2 = (delta_u ** 2) / (degree * (degree - 1)) if degree > 1 else 0.0
    
    def flatten_points(points: PointList) -> List[float]:
        result = []
        for x, y in points:
            result.extend([float(x), float(y)])
        return result
    
    def get_vector(point_a: Point2D, point_b: Point2D) -> np.ndarray:
        return np.array([point_b[0] - point_a[0], point_b[1] - point_a[1]])
    
    def safe_normalize(v: np.ndarray) -> np.ndarray:
        mag = float(np.hypot(v[0], v[1]))
        return v / mag if mag > 1e-12 else np.array([1.0, 0.0])
    
    # Number of constrained CPs at each junction side
    n_constrained = mode.constrained_control_points
    
    def get_n_free_for_section(section_idx: int) -> int:
        if num_sections == 1:
            return n_ctrl - 2
        elif section_idx == 0 or section_idx == num_sections - 1:
            return max(0, n_ctrl - 1 - n_constrained)
        else:
            return max(0, n_ctrl - 2 * n_constrained + 1)
    
    x0 = []
    
    # Generate free control points for each section
    for section_idx in range(num_sections):
        section = sections[section_idx]
        t_sec = t_params[section_idx]
        n_free = get_n_free_for_section(section_idx)
        
        if n_free > 0:
            # Sample interior points along section polyline
            t_interior = [i / (n_ctrl - 1) for i in range(1, n_free + 1)]
            free_pts = interpolate_along_polyline(section, t_sec, t_interior)
            x0.extend(flatten_points(free_pts))
    
    # Generate junction constraint parameters for n-1 junctions
    if num_sections >= 2:
        for junction_idx in range(num_sections - 1):
            # Junction is at the end of section[junction_idx]
            section_before = sections[junction_idx]
            section_after = sections[junction_idx + 1]
            junction_pt = np.array(section_before[-1])
            
            if mode == ContinuityMode.G0:
                # No extra parameters for G0
                pass
            elif mode == ContinuityMode.G1:
                # Estimate tangent direction at junction
                v_before = get_vector(section_before[-2], junction_pt) if len(section_before) >= 2 else np.array([1.0, 0.0])
                
                # Parametric G1: D1x, D1y (same derivative both sides)
                D1 = v_before / lambda_end if lambda_end > 1e-12 else v_before
                x0.extend([D1[0], D1[1]])
                
            elif mode == ContinuityMode.G2:
                # Estimate derivatives
                v_before = get_vector(section_before[-2], junction_pt) if len(section_before) >= 2 else np.array([1.0, 0.0])
                D1 = v_before / lambda_end if lambda_end > 1e-12 else v_before
                
                if alpha_2 > 1e-12 and len(section_before) >= 3:
                    A = np.array(section_before[-3])
                    D2 = (A - junction_pt + 2 * lambda_end * D1) / alpha_2
                else:
                    D2 = np.array([0.0, 0.0])
                
                # Parametric G2: D1x, D1y, D2x, D2y
                x0.extend([D1[0], D1[1], D2[0], D2[1]])
                
            else:  # G3
                v_before = get_vector(section_before[-2], junction_pt) if len(section_before) >= 2 else np.array([1.0, 0.0])
                D1 = v_before / lambda_end if lambda_end > 1e-12 else v_before
                
                if alpha_2 > 1e-12 and len(section_before) >= 3:
                    A = np.array(section_before[-3])
                    D2 = (A - junction_pt + 2 * lambda_end * D1) / alpha_2
                else:
                    D2 = np.array([0.0, 0.0])
                
                D3 = np.array([0.0, 0.0])  # Default
                # Parametric G3: D1, D2, D3
                x0.extend([D1[0], D1[1], D2[0], D2[1], D3[0], D3[1]])
    
    # Append LE position if optimizing (for n=2 backward compatibility)
    if optimize_le_position and num_sections >= 2:
        x0.extend([0.0, 0.0])
    
    # Clamp to bounds
    x0_clamped = []
    for i, val in enumerate(x0):
        if i < len(bounds):
            lo, hi = bounds[i]
            lo = lo if lo is not None else float('-inf')
            hi = hi if hi is not None else float('inf')
            x0_clamped.append(min(max(float(val), float(lo)), float(hi)))
        else:
            x0_clamped.append(float(val))
    
    return np.array(x0_clamped, dtype=np.float64)


# =============================================================================
# Objective Function
# =============================================================================

def compute_fitting_error(
    variables: np.ndarray,
    config: SplineConfig,
    opt_config: OptimizationConfig,
    sections: List[PointList],
    t_params: List[List[float]],
    fairness_weights: FairnessWeights,
    optimize_le_position: bool = False,
) -> float:
    """
    Compute the spline fitting objective function for n sections.
    
    This is the generalized objective function for n curve sections.
    It combines:
        1. Data fitting error (distance from data points to curves)
        2. Fairness regularization (optional smoothness penalties)
    
    Args:
        variables: Current optimization variable vector
        config: Spline configuration
        opt_config: Optimization configuration (metric selection)
        sections: List of n section point lists
        t_params: Parameter values for each section
        fairness_weights: Weights for regularization terms
        optimize_le_position: If True, LE position is in variables
        
    Returns:
        Total objective function value
    """
    global _evaluation_count
    _evaluation_count += 1
    
    try:
        # Build curves from current variables
        section_ctrl_pts = construct_control_points(
            variables, config, sections,
            optimize_le_position=optimize_le_position,
        )
        
        # Create BSpline curves for each section
        curves = [BSplineCurve2D(config.degree, ctrl_pts) for ctrl_pts in section_ctrl_pts]
        
        # Compute data fitting error for each section
        metric = opt_config.metric
        section_errors = []
        total_points = 0
        
        for section_idx, (section, t_sec, curve) in enumerate(zip(sections, t_params, curves)):
            section_arr = np.array(section, dtype=np.float64)
            t_arr = np.array(t_sec, dtype=np.float64)
            n_pts = len(section_arr)
            total_points += n_pts
            
            if metric in (ErrorMetric.ORTHOGONAL, ErrorMetric.ORTHOGONAL_LOCAL):
                # Orthogonal (closest-point) distance
                local_search = (metric == ErrorMetric.ORTHOGONAL_LOCAL)
                error_sum, _ = compute_orthogonal_error(
                    curve, section_arr, t_arr if local_search else None, local_search
                )
                section_errors.append((error_sum, n_pts))
            else:
                # Parametric (corresponding-point) distance
                error_sum, _ = compute_parametric_error(curve, section_arr, t_arr)
                section_errors.append((error_sum, n_pts))
        
        # Compute weighted average error
        if total_points > 0:
            total_error_sum = sum(e[0] for e in section_errors)
            data_error = total_error_sum / total_points
        else:
            data_error = 1e6
        
        # Compute fairness regularization
        regularization = 0.0
        if fairness_weights.is_enabled:
            try:
                regularization = compute_fairness_penalty(
                    section_ctrl_pts, curves, fairness_weights
                )
            except Exception:
                regularization = 0.0
        
        result = float(data_error) + float(regularization)
        
        return result
        
    except Exception:
        return 1e6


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
# Algebraic (Non-Iterative) Spline Fitting
# =============================================================================
# Constrained Least-Squares Spline Fitting
# =============================================================================

def run_constrained_lsq_fit(
    config: SplineConfig,
    opt_config: OptimizationConfig,
    airfoil: AirfoilData,
) -> Tuple[List[PointList], float]:
    """
    Fit splines using constrained least-squares.
    
    Solves for control points that:
    1. Minimize least-squares fitting error
    2. Fix TE endpoints (first CP of first section, last CP of last section)
    3. Satisfy continuity constraints at junctions (G0/G1/G2)
    
    Junction positions can be either:
    - Fixed to data points (optimize_le_position=False)
    - Free to optimize (optimize_le_position=True)
    
    Args:
        config: Spline configuration
        opt_config: Optimization configuration  
        airfoil: Airfoil data with sections
        
    Returns:
        Tuple of (section_control_points, final_error)
    """
    from scipy.interpolate import BSpline as ScipyBSpline
    from scipy.linalg import solve
    
    sections = [list(sec) for sec in airfoil.sections]
    degree = config.degree
    n_ctrl = config.num_control_points
    mode = config.continuity
    num_sections = len(sections)
    free_junctions = opt_config.optimize_le_position
    
    # Create knot vector (same for all sections)
    knots = create_open_uniform_knots(degree, n_ctrl)
    
    # Precompute basis functions for each section
    section_data = []
    for section_idx, section in enumerate(sections):
        pts = np.array(section, dtype=np.float64)
        n_pts = len(pts)
        
        # Arc-length parameterization
        t_params = compute_arc_length_parameters(section)
        u = np.array(t_params, dtype=np.float64)
        
        # Build basis matrix N[j,i] = N_i(u_j)
        N = np.zeros((n_pts, n_ctrl))
        for i in range(n_ctrl):
            c = np.zeros(n_ctrl)
            c[i] = 1.0
            basis = ScipyBSpline(knots, c, degree)
            N[:, i] = basis(u)
        
        section_data.append({
            'pts': pts,
            'u': u,
            'N': N,
            'n_pts': n_pts,
        })
    
    # Solve based on number of sections
    if num_sections == 1:
        # Single section: just fix endpoints
        section_control_points = _solve_single_section(
            section_data[0], sections[0], n_ctrl
        )
    else:
        # Multiple sections: coupled system with continuity
        section_control_points = _solve_coupled_sections_lsq(
            section_data, sections, config, knots, free_junctions
        )
    
    # Compute final error
    total_error = 0.0
    total_points = 0
    
    for section_idx, (section, ctrl_pts) in enumerate(zip(sections, section_control_points)):
        pts = np.array(section, dtype=np.float64)
        N = section_data[section_idx]['N']
        
        # Predicted points
        ctrl_arr = np.array(ctrl_pts)
        pred_x = N @ ctrl_arr[:, 0]
        pred_y = N @ ctrl_arr[:, 1]
        
        err = np.hypot(pred_x - pts[:, 0], pred_y - pts[:, 1])
        total_error += float(np.sum(err))
        total_points += len(pts)
    
    final_error = total_error / total_points if total_points > 0 else 0.0
    
    return section_control_points, final_error


def _solve_single_section(
    data: Dict[str, Any],
    section: PointList,
    n_ctrl: int,
) -> List[PointList]:
    """Solve single section with fixed endpoints."""
    from scipy.linalg import solve
    
    pts = data['pts']
    N = data['N']
    
    # Endpoint constraints: P[0] = pts[0], P[-1] = pts[-1]
    C = np.zeros((2, n_ctrl))
    C[0, 0] = 1.0
    C[1, -1] = 1.0
    
    c_vals_x = np.array([pts[0, 0], pts[-1, 0]])
    c_vals_y = np.array([pts[0, 1], pts[-1, 1]])
    
    # Build KKT system
    NtN = N.T @ N + 1e-10 * np.eye(n_ctrl)
    n_c = 2
    
    KKT = np.zeros((n_ctrl + n_c, n_ctrl + n_c))
    KKT[:n_ctrl, :n_ctrl] = NtN
    KKT[:n_ctrl, n_ctrl:] = C.T
    KKT[n_ctrl:, :n_ctrl] = C
    
    rhs_x = np.concatenate([N.T @ pts[:, 0], c_vals_x])
    rhs_y = np.concatenate([N.T @ pts[:, 1], c_vals_y])
    
    sol_x = solve(KKT, rhs_x)
    sol_y = solve(KKT, rhs_y)
    
    ctrl_x = sol_x[:n_ctrl]
    ctrl_y = sol_y[:n_ctrl]
    
    ctrl_pts = [(float(ctrl_x[i]), float(ctrl_y[i])) for i in range(n_ctrl)]
    return [ctrl_pts]


# Use shared implementation from constraints module
_compute_derivative_constraint_coeffs = compute_derivative_constraint_coeffs


def _compute_junction_cps_from_derivatives(
    junction_pt: Point2D,
    D1: Tuple[float, float],
    D2: Optional[Tuple[float, float]],
    D3: Optional[Tuple[float, float]],
    knots: np.ndarray,
    n_ctrl: int,
    degree: int,
    mode: ContinuityMode,
    is_before: bool,
) -> PointList:
    """
    Compute constrained control points from parametric derivatives.
    
    This function correctly inverts the B-spline derivative formulas to find
    control points that produce the specified derivatives at the junction.
    
    For B-splines with clamped knot vectors, the relationship between
    control points and derivatives depends on the knot spacing:
    
        d¹C/du = coef · [P_boundary, P_adjacent, ...]
        
    We solve for the unknown control points given the known junction point
    and derivative values.
    
    Args:
        junction_pt: The junction point (x, y)
        D1: First derivative (dx/du, dy/du) at junction
        D2: Second derivative (if mode >= G2)
        D3: Third derivative (if mode == G3)
        knots: Knot vector
        n_ctrl: Number of control points
        degree: Spline degree
        mode: Continuity mode
        is_before: True if computing CPs approaching junction (u→1),
                   False if leaving junction (u→0)
    
    Returns:
        List of control points (excluding junction point itself) in order
        from junction toward interior of curve
    """
    jx, jy = junction_pt
    
    if mode == ContinuityMode.G1:
        # Only need first derivative
        coef_end_c1, coef_start_c1 = _compute_derivative_constraint_coeffs(
            knots, n_ctrl, degree, order=1
        )
        
        if is_before:
            # At u=1: d1 = coef_end[0]*P[-2] + coef_end[1]*P[-1]
            # P[-1] is junction point, solve for P[-2]:
            # P[-2] = (d1 - coef_end[1]*P[-1]) / coef_end[0]
            coef = coef_end_c1
            p_adjacent = (
                (D1[0] - coef[1] * jx) / coef[0],
                (D1[1] - coef[1] * jy) / coef[0]
            )
            return [p_adjacent]
        else:
            # At u=0: d1 = coef_start[0]*P[0] + coef_start[1]*P[1]
            # P[0] is junction point, solve for P[1]:
            # P[1] = (d1 - coef_start[0]*P[0]) / coef_start[1]
            coef = coef_start_c1
            p_adjacent = (
                (D1[0] - coef[0] * jx) / coef[1],
                (D1[1] - coef[0] * jy) / coef[1]
            )
            return [p_adjacent]
    
    elif mode == ContinuityMode.G2:
        # Need first and second derivatives
        coef_end_c1, coef_start_c1 = _compute_derivative_constraint_coeffs(
            knots, n_ctrl, degree, order=1
        )
        coef_end_c2, coef_start_c2 = _compute_derivative_constraint_coeffs(
            knots, n_ctrl, degree, order=2
        )
        
        if is_before:
            # At u=1: P[-1] is junction (known)
            # d1 = c1[0]*P[-2] + c1[1]*P[-1]  => P[-2] = (d1 - c1[1]*P[-1]) / c1[0]
            # d2 = c2[0]*P[-3] + c2[1]*P[-2] + c2[2]*P[-1]  => P[-3]
            c1 = coef_end_c1
            c2 = coef_end_c2
            
            p_nm1_x = (D1[0] - c1[1] * jx) / c1[0]
            p_nm1_y = (D1[1] - c1[1] * jy) / c1[0]
            
            p_nm2_x = (D2[0] - c2[2] * jx - c2[1] * p_nm1_x) / c2[0]
            p_nm2_y = (D2[1] - c2[2] * jy - c2[1] * p_nm1_y) / c2[0]
            
            return [(p_nm2_x, p_nm2_y), (p_nm1_x, p_nm1_y)]
        else:
            # At u=0: P[0] is junction (known)
            # d1 = c1[0]*P[0] + c1[1]*P[1]  => P[1]
            # d2 = c2[0]*P[0] + c2[1]*P[1] + c2[2]*P[2]  => P[2]
            c1 = coef_start_c1
            c2 = coef_start_c2
            
            p_1_x = (D1[0] - c1[0] * jx) / c1[1]
            p_1_y = (D1[1] - c1[0] * jy) / c1[1]
            
            p_2_x = (D2[0] - c2[0] * jx - c2[1] * p_1_x) / c2[2]
            p_2_y = (D2[1] - c2[0] * jy - c2[1] * p_1_y) / c2[2]
            
            return [(p_1_x, p_1_y), (p_2_x, p_2_y)]
    
    else:  # G3
        # Need first, second, and third derivatives
        coef_end_c1, coef_start_c1 = _compute_derivative_constraint_coeffs(
            knots, n_ctrl, degree, order=1
        )
        coef_end_c2, coef_start_c2 = _compute_derivative_constraint_coeffs(
            knots, n_ctrl, degree, order=2
        )
        coef_end_c3, coef_start_c3 = _compute_derivative_constraint_coeffs(
            knots, n_ctrl, degree, order=3
        )
        
        if is_before:
            # At u=1: P[-1] is junction (known)
            c1 = coef_end_c1
            c2 = coef_end_c2
            c3 = coef_end_c3
            
            p_nm1_x = (D1[0] - c1[1] * jx) / c1[0]
            p_nm1_y = (D1[1] - c1[1] * jy) / c1[0]
            
            p_nm2_x = (D2[0] - c2[2] * jx - c2[1] * p_nm1_x) / c2[0]
            p_nm2_y = (D2[1] - c2[2] * jy - c2[1] * p_nm1_y) / c2[0]
            
            p_nm3_x = (D3[0] - c3[3] * jx - c3[2] * p_nm1_x - c3[1] * p_nm2_x) / c3[0]
            p_nm3_y = (D3[1] - c3[3] * jy - c3[2] * p_nm1_y - c3[1] * p_nm2_y) / c3[0]
            
            return [(p_nm3_x, p_nm3_y), (p_nm2_x, p_nm2_y), (p_nm1_x, p_nm1_y)]
        else:
            # At u=0: P[0] is junction (known)
            c1 = coef_start_c1
            c2 = coef_start_c2
            c3 = coef_start_c3
            
            p_1_x = (D1[0] - c1[0] * jx) / c1[1]
            p_1_y = (D1[1] - c1[0] * jy) / c1[1]
            
            p_2_x = (D2[0] - c2[0] * jx - c2[1] * p_1_x) / c2[2]
            p_2_y = (D2[1] - c2[0] * jy - c2[1] * p_1_y) / c2[2]
            
            p_3_x = (D3[0] - c3[0] * jx - c3[1] * p_1_x - c3[2] * p_2_x) / c3[3]
            p_3_y = (D3[1] - c3[0] * jy - c3[1] * p_1_y - c3[2] * p_2_y) / c3[3]
            
            return [(p_1_x, p_1_y), (p_2_x, p_2_y), (p_3_x, p_3_y)]


def _solve_coupled_sections_lsq(
    section_data: List[Dict[str, Any]],
    sections: List[PointList],
    config: SplineConfig,
    knots: np.ndarray,
    free_junctions: bool,
) -> List[PointList]:
    """
    Solve all sections as a coupled system with continuity constraints.
    
    Uses parametric (C^n) continuity where exact derivative matching is enforced:
    - C1: d¹C/du¹ matches exactly on both sides
    - C2: d²C/du² matches exactly on both sides
    - C3: d³C/du³ matches exactly on both sides
    
    Args:
        section_data: Precomputed basis matrices and data for each section
        sections: Original point data for each section
        config: Spline configuration
        knots: Knot vector
        free_junctions: If True, junction positions are optimized; if False, fixed to data
    """
    from scipy.linalg import solve
    
    degree = config.degree
    n_ctrl = config.num_control_points
    mode = config.continuity
    num_sections = len(sections)
    
    # Total unknowns: n_ctrl per section
    total_ctrl = n_ctrl * num_sections
    
    # Build block-diagonal basis matrix
    total_pts = sum(d['n_pts'] for d in section_data)
    N_full = np.zeros((total_pts, total_ctrl))
    
    pts_offset = 0
    for section_idx, data in enumerate(section_data):
        n_pts = data['n_pts']
        ctrl_offset = section_idx * n_ctrl
        N_full[pts_offset:pts_offset + n_pts, ctrl_offset:ctrl_offset + n_ctrl] = data['N']
        pts_offset += n_pts
    
    # Collect all data points
    all_pts = np.vstack([d['pts'] for d in section_data])
    
    # Build constraint equations
    C_rows = []
    c_x = []
    c_y = []
    
    # ----- Constraint: First section P[0] = TE start (always fixed) -----
    row = np.zeros(total_ctrl)
    row[0] = 1.0
    C_rows.append(row)
    c_x.append(sections[0][0][0])
    c_y.append(sections[0][0][1])
    
    # ----- Constraint: Last section P[-1] = TE end (always fixed) -----
    row = np.zeros(total_ctrl)
    row[-1] = 1.0
    C_rows.append(row)
    c_x.append(sections[-1][-1][0])
    c_y.append(sections[-1][-1][1])
    
    # ----- Junction constraints -----
    for j in range(num_sections - 1):
        junction_pt = np.array(sections[j][-1])  # Same as sections[j+1][0]
        
        ctrl_offset_j = j * n_ctrl
        ctrl_offset_j1 = (j + 1) * n_ctrl
        
        # Index of last CP in section j and first CP in section j+1
        idx_end_j = ctrl_offset_j + n_ctrl - 1
        idx_start_j1 = ctrl_offset_j1
        
        # Position continuity: P_j[-1] = P_{j+1}[0]
        row = np.zeros(total_ctrl)
        row[idx_end_j] = 1.0
        row[idx_start_j1] = -1.0
        C_rows.append(row)
        c_x.append(0.0)
        c_y.append(0.0)
        
        if not free_junctions:
            # Fix junction to data point
            row = np.zeros(total_ctrl)
            row[idx_end_j] = 1.0
            C_rows.append(row)
            c_x.append(junction_pt[0])
            c_y.append(junction_pt[1])
        
        # =====================================================================
        # TANGENT CONTINUITY (G1+)
        # =====================================================================
        # Parametric (C1): exact derivative matching - d¹C/du¹ equal on both sides
        # =====================================================================
        
        if mode in (ContinuityMode.G1, ContinuityMode.G2, ContinuityMode.G3):
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_1_j1 = ctrl_offset_j1 + 1
            
            # Parametric C1: exact derivative matching
            coef_end_c1, coef_start_c1 = _compute_derivative_constraint_coeffs(
                knots, n_ctrl, degree, order=1
            )
            row = np.zeros(total_ctrl)
            row[idx_nm1_j] = coef_end_c1[0]  # P[-2] coef
            row[idx_end_j] = coef_end_c1[1]   # P[-1] coef
            row[idx_start_j1] = -coef_start_c1[0]  # -P[0] coef
            row[idx_1_j1] = -coef_start_c1[1]      # -P[1] coef
            C_rows.append(row)
            c_x.append(0.0)
            c_y.append(0.0)
        
        # =====================================================================
        # CURVATURE CONTINUITY (G2+) 
        # =====================================================================
        # Parametric (C2): d²C/du² matches exactly on both sides
        # =====================================================================
        
        if mode in (ContinuityMode.G2, ContinuityMode.G3):
            if n_ctrl >= 3:
                idx_nm2_j = ctrl_offset_j + n_ctrl - 3
                idx_2_j1 = ctrl_offset_j1 + 2
                
                # C2 constraint using proper coefficients  
                coef_end_c2, coef_start_c2 = _compute_derivative_constraint_coeffs(
                    knots, n_ctrl, degree, order=2
                )
                row = np.zeros(total_ctrl)
                row[idx_nm2_j] = coef_end_c2[0]   # P[-3] coef
                row[idx_nm1_j] = coef_end_c2[1]   # P[-2] coef
                row[idx_end_j] = coef_end_c2[2]   # P[-1] coef
                row[idx_start_j1] = -coef_start_c2[0]  # -P[0] coef
                row[idx_1_j1] = -coef_start_c2[1]      # -P[1] coef
                row[idx_2_j1] = -coef_start_c2[2]      # -P[2] coef
                C_rows.append(row)
                c_x.append(0.0)
                c_y.append(0.0)
        
        # =====================================================================
        # CURVATURE RATE CONTINUITY (G3)
        # =====================================================================
        
        if mode == ContinuityMode.G3:
            if n_ctrl >= 4:
                idx_nm3_j = ctrl_offset_j + n_ctrl - 4
                idx_3_j1 = ctrl_offset_j1 + 3
                
                # C3 constraint using proper coefficients
                coef_end_c3, coef_start_c3 = _compute_derivative_constraint_coeffs(
                    knots, n_ctrl, degree, order=3
                )
                row = np.zeros(total_ctrl)
                row[idx_nm3_j] = coef_end_c3[0]   # P[-4] coef
                row[idx_nm2_j] = coef_end_c3[1]   # P[-3] coef
                row[idx_nm1_j] = coef_end_c3[2]   # P[-2] coef
                row[idx_end_j] = coef_end_c3[3]   # P[-1] coef
                row[idx_start_j1] = -coef_start_c3[0]  # -P[0] coef
                row[idx_1_j1] = -coef_start_c3[1]      # -P[1] coef
                row[idx_2_j1] = -coef_start_c3[2]      # -P[2] coef
                row[idx_3_j1] = -coef_start_c3[3]      # -P[3] coef
                C_rows.append(row)
                c_x.append(0.0)
                c_y.append(0.0)
    
    # Convert to arrays
    C = np.array(C_rows)
    c_x = np.array(c_x)
    c_y = np.array(c_y)
    n_c = len(C_rows)
    
    # Build and solve KKT system
    NtN = N_full.T @ N_full + 1e-10 * np.eye(total_ctrl)
    
    KKT = np.zeros((total_ctrl + n_c, total_ctrl + n_c))
    KKT[:total_ctrl, :total_ctrl] = NtN
    KKT[:total_ctrl, total_ctrl:] = C.T
    KKT[total_ctrl:, :total_ctrl] = C
    
    rhs_x = np.concatenate([N_full.T @ all_pts[:, 0], c_x])
    rhs_y = np.concatenate([N_full.T @ all_pts[:, 1], c_y])
    
    sol_x = solve(KKT, rhs_x)
    sol_y = solve(KKT, rhs_y)
    
    # Extract control points per section
    section_control_points = []
    for section_idx in range(num_sections):
        ctrl_offset = section_idx * n_ctrl
        ctrl_x = sol_x[ctrl_offset:ctrl_offset + n_ctrl]
        ctrl_y = sol_y[ctrl_offset:ctrl_offset + n_ctrl]
        ctrl_pts = [(float(ctrl_x[i]), float(ctrl_y[i])) for i in range(n_ctrl)]
        section_control_points.append(ctrl_pts)
    
    return section_control_points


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
    param_opt_outer_optimizer: Optional["OptimizerType"] = None,
    orth_lsq_use_local_bounds: bool = True,
    selection_progress: Optional[Callable[[str], bool]] = None,
    auto_fit_config=None,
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
        param_opt_outer_optimizer: Outer optimizer for PARAM_OPT mode
        orth_lsq_use_local_bounds: If True, Orthogonal LSQ uses local bounds
        selection_progress: Automatic-search status callback; return True to cancel.
            Fitting callbacks are reserved for the final full-data fit.
        auto_fit_config: Optional AutoFitConfig search limits and numerical budget.
        
    Returns:
        RawOptimResult with best solution found
    """
    optimizer_type = opt_config.optimizer

    if optimizer_type == OptimizerType.GN_VARPRO and opt_config.auto_select:
        from dataclasses import replace
        from .model_selection import select_gn_varpro_settings
        report = select_gn_varpro_settings(config, opt_config, airfoil,
                                          settings=auto_fit_config, progress=selection_progress)
        selected_config = replace(config, num_control_points=report["num_control_points"])
        selected_options = replace(opt_config, auto_select=False, custom_parameters=None,
                                   smoothing_weight=report["smoothing_weight"])
        result = run_optimization(selected_config, selected_options, airfoil, fairness_weights,
                                  bounds, callback=callback)
        result.model_selection = report
        return result
    
    # Get the optimizer instance
    optimizer = get_optimizer(optimizer_type)
    
    # -------------------------------------------------------------------------
    # Two-Stage Parameterization Optimizer
    # -------------------------------------------------------------------------
    
    if optimizer_type.is_param_optimizer:
        from .optimizers.param_optimizer import ParamOptimizer
        if isinstance(optimizer, ParamOptimizer):
            return optimizer.fit(
                config=config,
                opt_config=opt_config,
                airfoil=airfoil,
                outer_optimizer_type=param_opt_outer_optimizer,
                fairness_weights=fairness_weights,
                callback=callback,
            )
    
    # -------------------------------------------------------------------------
    # Algebraic and Iterative-Algebraic Methods
    # -------------------------------------------------------------------------
    
    # Handle iterative-algebraic methods (with callback support)
    if opt_config.optimizer.is_iterative_algebraic:
        from .optimizers.orthogonal_lsq import OrthogonalLSQOptimizer
        from .optimizers.hierarchical_lsq import HierarchicalLSQOptimizer
        from .optimizers.gn_varpro import GNVarProOptimizer
        
        if isinstance(optimizer, OrthogonalLSQOptimizer):
            return optimizer.fit(
                config,
                opt_config,
                airfoil,
                callback=callback,
            )
        elif isinstance(optimizer, HierarchicalLSQOptimizer):
            return optimizer.fit(
                config,
                opt_config,
                airfoil,
                callback=callback,
            )
        elif isinstance(optimizer, GNVarProOptimizer):
            optimizer.config.smoothing_weight = opt_config.smoothing_weight
            return optimizer.fit(
                config,
                opt_config,
                airfoil,
                callback=callback,
            )
    
    # Handle pure algebraic methods (no iteration)
    if optimizer.is_algebraic:
        from .optimizers.constrained_lsq import ConstrainedLSQOptimizer
        if isinstance(optimizer, ConstrainedLSQOptimizer):
            return optimizer.fit(config, opt_config, airfoil)
        else:
            # Fallback for other algebraic methods
            section_ctrl_pts, final_error = run_constrained_lsq_fit(
                config, opt_config, airfoil
            )
            flat_vars = []
            for ctrl_pts in section_ctrl_pts:
                for x, y in ctrl_pts:
                    flat_vars.extend([x, y])
            return RawOptimResult(
                x=np.array(flat_vars, dtype=np.float64),
                fun=final_error,
                nit=1,
                section_control_points=section_ctrl_pts,
            )
    
    # -------------------------------------------------------------------------
    # Iterative Optimizers (Global and Local)
    # -------------------------------------------------------------------------
    
    # Convert sections to lists and compute arc-length parameters
    sections = [list(sec) for sec in airfoil.sections]
    t_params = [compute_arc_length_parameters(sec) for sec in sections]
    
    optimize_le = opt_config.optimize_le_position
    
    def objective(x):
        return compute_fitting_error(
            x, config, opt_config,
            sections, t_params,
            fairness_weights,
            optimize_le_position=optimize_le,
        )
    
    # Generate initial guess for local optimizers
    x0 = generate_initial_guess(
        config, sections, t_params, bounds,
        optimize_le_position=optimize_le,
    )
    
    # Run the optimizer
    return optimizer.optimize(
        objective=objective,
        x0=x0,
        bounds=bounds,
        max_iterations=opt_config.max_iterations,
        callback=callback,
        seed=opt_config.random_seed,
    )
