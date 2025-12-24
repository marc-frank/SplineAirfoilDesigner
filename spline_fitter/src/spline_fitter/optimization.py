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
    FairnessWeights, FitResult, ContinuityMode, ContinuityType, OptimizerType, ErrorMetric,
    BoundingBox, EvaluationRecord, Bounds,
)
from .spline import BSplineCurve2D, create_open_uniform_knots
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
    """Raw result from an optimizer before post-processing.
    
    For iterative optimizers:
        - x: flat optimization variable vector
        - section_control_points: None (computed via construct_control_points)
        
    For algebraic methods:
        - x: flattened control points (for logging compatibility)
        - section_control_points: directly computed control points
    """
    x: np.ndarray
    fun: float
    nit: int
    section_control_points: Optional[List[PointList]] = None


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
    from spline_fitter.spline import create_open_uniform_knots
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
    
    # Determine junction parameter count based on continuity mode and type
    cont_type = config.continuity_type
    is_parametric = (cont_type == ContinuityType.PARAMETRIC)
    
    if mode == ContinuityMode.G0:
        params_per_junction = 0  # Junction point is just the shared endpoint
    elif mode == ContinuityMode.G1:
        if is_parametric:
            params_per_junction = 2  # D1x, D1y (same derivative both sides)
        else:
            params_per_junction = 3  # theta, s_before, s_after (geometric)
    elif mode == ContinuityMode.G2:
        if is_parametric:
            params_per_junction = 4  # D1x, D1y, D2x, D2y
        else:
            params_per_junction = 6  # D1x, D1y, D2x, D2y, lambda, mu
    else:  # G3
        if is_parametric:
            params_per_junction = 6  # D1x, D1y, D2x, D2y, D3x, D3y
        else:
            params_per_junction = 9  # D1x, D1y, D2x, D2y, D3x, D3y, lambda, mu, nu
    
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
                    junction_pt, junction_params, mode, knots, n_ctrl, degree, is_parametric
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
                    junction_pt, junction_params, mode, knots, n_ctrl, degree, is_parametric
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
                    left_junction_pt, left_params, mode, knots, n_ctrl, degree, is_parametric
                )
                
                # Right junction constrained CPs (before junction)
                jp_right_start = junction_var_start + right_junction_idx * params_per_junction
                right_params = variables[jp_right_start:jp_right_start + params_per_junction]
                constrained_right = _compute_junction_cps_before(
                    right_junction_pt, right_params, mode, knots, n_ctrl, degree, is_parametric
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
    is_parametric: bool = False,
) -> PointList:
    """
    Compute constrained control points BEFORE a junction (approaching it).
    
    These are the control points on the incoming curve side, 
    ordered from free region toward the junction.
    
    Uses correct B-spline derivative formulas that account for knot spacing.
    
    Args:
        junction_pt: The junction point (x, y)
        params: Junction parameters from optimizer
        mode: Continuity mode (G1/G2/G3)
        knots: B-spline knot vector
        n_ctrl: Number of control points
        degree: B-spline degree
        is_parametric: If True, use parametric continuity (C^n); if False, geometric (G^n)
    """
    if mode == ContinuityMode.G1:
        if is_parametric:
            # Parametric G1: params = [D1x, D1y]
            d1x, d1y = params
            D1 = (d1x, d1y)
        else:
            # Geometric G1: params = [theta, s_before, s_after]
            theta, s_before, _s_after = params
            D1 = (s_before * math.cos(theta), s_before * math.sin(theta))
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1, None, None, knots, n_ctrl, degree, mode, is_before=True
        )
    
    elif mode == ContinuityMode.G2:
        if is_parametric:
            # Parametric G2: params = [D1x, D1y, D2x, D2y]
            d1x, d1y, d2x, d2y = params
        else:
            # Geometric G2: params = [D1x, D1y, D2x, D2y, lam, mu]
            d1x, d1y, d2x, d2y, _lam, _mu = params
        D1 = (d1x, d1y)
        D2 = (d2x, d2y)
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1, D2, None, knots, n_ctrl, degree, mode, is_before=True
        )
    
    else:  # G3
        if is_parametric:
            # Parametric G3: params = [D1x, D1y, D2x, D2y, D3x, D3y]
            d1x, d1y, d2x, d2y, d3x, d3y = params
        else:
            # Geometric G3: params = [D1x, D1y, D2x, D2y, D3x, D3y, lam, mu, nu]
            d1x, d1y, d2x, d2y, d3x, d3y, _lam, _mu, _nu = params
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
    is_parametric: bool = False,
) -> PointList:
    """
    Compute constrained control points AFTER a junction (leaving it).
    
    These are the control points on the outgoing curve side,
    ordered from junction toward free region.
    
    For geometric continuity, uses reparameterization (lam, mu, nu) to allow
    different parameterization speeds while maintaining geometric smoothness.
    
    For parametric continuity, derivatives match exactly on both sides.
    
    Uses correct B-spline derivative formulas that account for knot spacing.
    
    Args:
        junction_pt: The junction point (x, y)
        params: Junction parameters from optimizer
        mode: Continuity mode (G1/G2/G3)
        knots: B-spline knot vector
        n_ctrl: Number of control points
        degree: B-spline degree
        is_parametric: If True, use parametric continuity (C^n); if False, geometric (G^n)
    """
    if mode == ContinuityMode.G1:
        if is_parametric:
            # Parametric G1: params = [D1x, D1y] - same derivative both sides
            d1x, d1y = params
            D1 = (d1x, d1y)
        else:
            # Geometric G1: params = [theta, s_before, s_after]
            theta, _s_before, s_after = params
            D1 = (s_after * math.cos(theta), s_after * math.sin(theta))
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1, None, None, knots, n_ctrl, degree, mode, is_before=False
        )
    
    elif mode == ContinuityMode.G2:
        if is_parametric:
            # Parametric G2: params = [D1x, D1y, D2x, D2y] - same derivatives both sides
            d1x, d1y, d2x, d2y = params
            D1_after = (d1x, d1y)
            D2_after = (d2x, d2y)
        else:
            # Geometric G2: params = [D1x, D1y, D2x, D2y, lam, mu]
            d1x, d1y, d2x, d2y, lam, mu = params
            D1_before = (d1x, d1y)
            D2_before = (d2x, d2y)
            # Reparameterized derivatives for after junction
            D1_after = (lam * D1_before[0], lam * D1_before[1])
            D2_after = (lam * lam * D2_before[0] + mu * D1_before[0],
                        lam * lam * D2_before[1] + mu * D1_before[1])
        
        return _compute_junction_cps_from_derivatives(
            junction_pt, D1_after, D2_after, None, knots, n_ctrl, degree, mode, is_before=False
        )
    
    else:  # G3
        if is_parametric:
            # Parametric G3: params = [D1x, D1y, D2x, D2y, D3x, D3y] - same derivatives both sides
            d1x, d1y, d2x, d2y, d3x, d3y = params
            D1_after = (d1x, d1y)
            D2_after = (d2x, d2y)
            D3_after = (d3x, d3y)
        else:
            # Geometric G3: params = [D1x, D1y, D2x, D2y, D3x, D3y, lam, mu, nu]
            d1x, d1y, d2x, d2y, d3x, d3y, lam, mu, nu = params
            D1_before = (d1x, d1y)
            D2_before = (d2x, d2y)
            D3_before = (d3x, d3y)
            # Reparameterized derivatives
            D1_after = (lam * D1_before[0], lam * D1_before[1])
            D2_after = (lam * lam * D2_before[0] + mu * D1_before[0],
                        lam * lam * D2_before[1] + mu * D1_before[1])
            D3_after = (lam ** 3 * D3_before[0] + 3 * lam * mu * D2_before[0] + nu * D1_before[0],
                        lam ** 3 * D3_before[1] + 3 * lam * mu * D2_before[1] + nu * D1_before[1])
        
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
    cont_type = config.continuity_type
    is_parametric = (cont_type == ContinuityType.PARAMETRIC)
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
                v_after = get_vector(junction_pt, section_after[1]) if len(section_after) >= 2 else np.array([1.0, 0.0])
                
                if is_parametric:
                    # Parametric G1: D1x, D1y (same derivative both sides)
                    D1 = v_before / lambda_end if lambda_end > 1e-12 else v_before
                    x0.extend([D1[0], D1[1]])
                else:
                    # Geometric G1: theta, s_before, s_after
                    t_before = safe_normalize(v_before)
                    t_after = safe_normalize(v_after)
                    tangent = t_before + t_after
                    mag = float(np.hypot(tangent[0], tangent[1]))
                    if mag > 1e-12:
                        theta = math.atan2(tangent[1] / mag, tangent[0] / mag)
                    else:
                        theta = math.atan2(t_after[1], t_after[0])
                    
                    s_before = float(np.hypot(v_before[0], v_before[1]))
                    s_after = float(np.hypot(v_after[0], v_after[1]))
                    
                    x0.extend([theta, s_before, s_after])
                
            elif mode == ContinuityMode.G2:
                # Estimate derivatives
                v_before = get_vector(section_before[-2], junction_pt) if len(section_before) >= 2 else np.array([1.0, 0.0])
                D1 = v_before / lambda_end if lambda_end > 1e-12 else v_before
                
                if alpha_2 > 1e-12 and len(section_before) >= 3:
                    A = np.array(section_before[-3])
                    D2 = (A - junction_pt + 2 * lambda_end * D1) / alpha_2
                else:
                    D2 = np.array([0.0, 0.0])
                
                if is_parametric:
                    # Parametric G2: D1x, D1y, D2x, D2y
                    x0.extend([D1[0], D1[1], D2[0], D2[1]])
                else:
                    # Geometric G2: D1x, D1y, D2x, D2y, lam, mu
                    x0.extend([D1[0], D1[1], D2[0], D2[1], 1.0, 0.0])  # lam=1, mu=0
                
            else:  # G3
                v_before = get_vector(section_before[-2], junction_pt) if len(section_before) >= 2 else np.array([1.0, 0.0])
                D1 = v_before / lambda_end if lambda_end > 1e-12 else v_before
                
                if alpha_2 > 1e-12 and len(section_before) >= 3:
                    A = np.array(section_before[-3])
                    D2 = (A - junction_pt + 2 * lambda_end * D1) / alpha_2
                else:
                    D2 = np.array([0.0, 0.0])
                
                D3 = np.array([0.0, 0.0])  # Default
                if is_parametric:
                    # Parametric G3: D1, D2, D3
                    x0.extend([D1[0], D1[1], D2[0], D2[1], D3[0], D3[1]])
                else:
                    # Geometric G3: D1, D2, D3, lam, mu, nu
                    x0.extend([D1[0], D1[1], D2[0], D2[1], D3[0], D3[1], 1.0, 0.0, 0.0])
    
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
    global _evaluation_count, _evaluation_history, _iteration_count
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
            n_pts = len(section_arr)
            total_points += n_pts
            
            if metric in (ErrorMetric.ORTHOGONAL, ErrorMetric.ORTHOGONAL_LOCAL):
                # Orthogonal (closest-point) distance
                local_search = (metric == ErrorMetric.ORTHOGONAL_LOCAL)
                
                tasks = prepare_orthogonal_distance_tasks(
                    curve.knot_vector,
                    np.array([p[0] for p in curve.control_points]),
                    np.array([p[1] for p in curve.control_points]),
                    config.degree,
                    section_arr,
                    np.array(t_sec) if local_search else None,
                    local_search=local_search,
                )
                
                dists = compute_orthogonal_distances_parallel(tasks)
                
                if not dists or any(not math.isfinite(d) for d in dists):
                    section_errors.append((1e6, n_pts))
                else:
                    section_errors.append((sum(dists), n_pts))
            else:
                # Parametric (corresponding-point) distance
                t_arr = np.array(t_sec, dtype=np.float64)
                sx, sy = curve.evaluate_array(t_arr)
                
                err = np.hypot(sx - section_arr[:, 0], sy - section_arr[:, 1])
                err_sum = float(np.sum(err))
                
                if np.isfinite(err_sum):
                    section_errors.append((err_sum, n_pts))
                else:
                    section_errors.append((1e6, n_pts))
        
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


def _compute_derivative_constraint_coeffs(
    knots: np.ndarray,
    n_ctrl: int,
    degree: int,
    order: int,
) -> Tuple[np.ndarray, np.ndarray]:
    """
    Compute constraint coefficients for matching k-th derivative at junction.
    
    For B-splines with clamped ends, the relationship between derivatives and
    control points depends on the knot vector. This function computes the correct
    coefficients for d^k C/du^k at u=0 and u=1.
    
    Args:
        knots: The knot vector
        n_ctrl: Number of control points
        degree: Spline degree
        order: Derivative order (1, 2, or 3)
        
    Returns:
        (coef_end, coef_start) where:
        - coef_end: coefficients for P[n-k-1], ..., P[n-1] at u=1
        - coef_start: coefficients for P[0], ..., P[k] at u=0
    """
    t = knots
    p = degree
    n = n_ctrl
    
    if order == 1:
        # d/du at u=0: coef * (P[1] - P[0])
        # d/du at u=1: coef * (P[n-1] - P[n-2])
        denom_start = t[p + 1] - t[1]
        denom_end = t[n + p - 1] - t[n - 1]
        
        coef_start = np.array([-p / denom_start, p / denom_start])
        coef_end = np.array([-p / denom_end, p / denom_end])
        
        return coef_end, coef_start
        
    elif order == 2:
        # For d²/du² we use the recurrence through Q coefficients
        # At u=0: R_0 = beta*P[0] + (-alpha-beta)*P[1] + alpha*P[2]
        # At u=1: R_{n-3} = delta*P[-3] + (-gamma-delta)*P[-2] + gamma*P[-1]
        
        # Start (u=0) coefficients
        denom_Q0 = t[p + 1] - t[1]
        denom_Q1 = t[p + 2] - t[2]
        denom_R0 = t[p + 1] - t[2]
        
        alpha = (p - 1) * p / (denom_R0 * denom_Q1)
        beta = (p - 1) * p / (denom_R0 * denom_Q0)
        
        coef_start = np.array([beta, -alpha - beta, alpha])
        
        # End (u=1) coefficients
        denom_Qnm2 = t[n + p - 1] - t[n - 1]
        denom_Qnm3 = t[n + p - 2] - t[n - 2]
        denom_Rnm3 = t[n + p - 1] - t[n - 1]
        
        gamma = (p - 1) * p / (denom_Rnm3 * denom_Qnm2)
        delta = (p - 1) * p / (denom_Rnm3 * denom_Qnm3)
        
        coef_end = np.array([delta, -gamma - delta, gamma])
        
        return coef_end, coef_start
        
    elif order == 3:
        # For d³/du³ we extend the recurrence one more level
        # This requires computing S coefficients from R coefficients
        # S_i = (p-2) * (R_{i+1} - R_i) / (t_{i+p+1} - t_{i+3})
        
        # For simplicity, we compute this numerically by evaluating
        # the constraint that makes d³ equal at the junction
        
        # At u=0, d³ depends on P[0], P[1], P[2], P[3]
        # At u=1, d³ depends on P[n-4], P[n-3], P[n-2], P[n-1]
        
        # We need to derive the coefficients through the recurrence:
        # R_i depends on Q_{i+1}, Q_i
        # S_i depends on R_{i+1}, R_i
        
        # Start (u=0):
        denom_Q0 = t[p + 1] - t[1]
        denom_Q1 = t[p + 2] - t[2]
        denom_Q2 = t[p + 3] - t[3]
        denom_R0 = t[p + 1] - t[2]
        denom_R1 = t[p + 2] - t[3]
        denom_S0 = t[p + 1] - t[3]
        
        # Q_i = p / denom_Qi * DP_i
        cQ0 = p / denom_Q0
        cQ1 = p / denom_Q1
        cQ2 = p / denom_Q2
        
        # R_0 = (p-1)/denom_R0 * (Q_1 - Q_0) = (p-1)/denom_R0 * (cQ1*DP_1 - cQ0*DP_0)
        # R_1 = (p-1)/denom_R1 * (Q_2 - Q_1) = (p-1)/denom_R1 * (cQ2*DP_2 - cQ1*DP_1)
        cR0_dp0 = -(p - 1) / denom_R0 * cQ0
        cR0_dp1 = (p - 1) / denom_R0 * cQ1
        cR1_dp1 = -(p - 1) / denom_R1 * cQ1
        cR1_dp2 = (p - 1) / denom_R1 * cQ2
        
        # S_0 = (p-2)/denom_S0 * (R_1 - R_0)
        # S_0 = (p-2)/denom_S0 * (cR1_dp1*DP_1 + cR1_dp2*DP_2 - cR0_dp0*DP_0 - cR0_dp1*DP_1)
        #     = (p-2)/denom_S0 * (-cR0_dp0*DP_0 + (cR1_dp1 - cR0_dp1)*DP_1 + cR1_dp2*DP_2)
        
        scale_S0 = (p - 2) / denom_S0
        cS0_dp0 = scale_S0 * (-cR0_dp0)
        cS0_dp1 = scale_S0 * (cR1_dp1 - cR0_dp1)
        cS0_dp2 = scale_S0 * cR1_dp2
        
        # Now convert from DP coefficients to P coefficients
        # DP_0 = P_1 - P_0, DP_1 = P_2 - P_1, DP_2 = P_3 - P_2
        # S_0 = cS0_dp0*(P_1-P_0) + cS0_dp1*(P_2-P_1) + cS0_dp2*(P_3-P_2)
        #     = -cS0_dp0*P_0 + (cS0_dp0 - cS0_dp1)*P_1 + (cS0_dp1 - cS0_dp2)*P_2 + cS0_dp2*P_3
        
        coef_start = np.array([
            -cS0_dp0,
            cS0_dp0 - cS0_dp1,
            cS0_dp1 - cS0_dp2,
            cS0_dp2
        ])
        
        # End (u=1):
        denom_Qnm2 = t[n + p - 1] - t[n - 1]
        denom_Qnm3 = t[n + p - 2] - t[n - 2]
        denom_Qnm4 = t[n + p - 3] - t[n - 3]
        denom_Rnm3 = t[n + p - 1] - t[n - 1]
        denom_Rnm4 = t[n + p - 2] - t[n - 2]
        denom_Snm4 = t[n + p - 1] - t[n - 1]
        
        cQnm2 = p / denom_Qnm2
        cQnm3 = p / denom_Qnm3
        cQnm4 = p / denom_Qnm4
        
        # R_{n-3} = (p-1)/denom_Rnm3 * (Q_{n-2} - Q_{n-3})
        # R_{n-4} = (p-1)/denom_Rnm4 * (Q_{n-3} - Q_{n-4})
        cRnm3_dpnm2 = (p - 1) / denom_Rnm3 * cQnm2
        cRnm3_dpnm3 = -(p - 1) / denom_Rnm3 * cQnm3
        cRnm4_dpnm3 = (p - 1) / denom_Rnm4 * cQnm3
        cRnm4_dpnm4 = -(p - 1) / denom_Rnm4 * cQnm4
        
        # S_{n-4} = (p-2)/denom_Snm4 * (R_{n-3} - R_{n-4})
        scale_Snm4 = (p - 2) / denom_Snm4
        cSnm4_dpnm4 = scale_Snm4 * (-cRnm4_dpnm4)
        cSnm4_dpnm3 = scale_Snm4 * (cRnm3_dpnm3 - cRnm4_dpnm3)
        cSnm4_dpnm2 = scale_Snm4 * cRnm3_dpnm2
        
        # Convert to P coefficients
        # DP_{n-4} = P[-3] - P[-4], DP_{n-3} = P[-2] - P[-3], DP_{n-2} = P[-1] - P[-2]
        # S_{n-4} = cSnm4_dpnm4*(P[-3]-P[-4]) + cSnm4_dpnm3*(P[-2]-P[-3]) + cSnm4_dpnm2*(P[-1]-P[-2])
        
        coef_end = np.array([
            -cSnm4_dpnm4,
            cSnm4_dpnm4 - cSnm4_dpnm3,
            cSnm4_dpnm3 - cSnm4_dpnm2,
            cSnm4_dpnm2
        ])
        
        return coef_end, coef_start
        
    else:
        raise ValueError(f"Derivative order {order} not supported (must be 1, 2, or 3)")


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
    
    Supports both parametric (C^n) and geometric (G^n) continuity:
    - Parametric: exact derivative matching (d^k/du^k equal on both sides)
    - Geometric: shape properties match (tangent direction, curvature, etc.)
    
    For G1:
    - Parametric: d¹C/du¹ matches exactly on both sides
    - Geometric: tangent direction matches, magnitudes can differ
      Implemented via two-pass method:
      1. Solve with parametric C1 to get initial fit
      2. Compute optimal λ ratio from residual analysis  
      3. Re-solve with scaled constraint d1_after = λ * d1_before
    
    For G2/G3:
    - Parametric: d²C/du², d³C/du³ match exactly
    - Geometric: curvature/curvature-rate match (requires nonlinear constraints,
      so we use parametric internally and note the approximation)
    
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
    cont_type = config.continuity_type
    is_parametric = (cont_type == ContinuityType.PARAMETRIC)
    num_sections = len(sections)
    
    # For G1 geometric, use two-pass approach with λ scaling
    use_lambda_scaling = (mode == ContinuityMode.G1 and not is_parametric)
    lambda_values = [1.0] * (num_sections - 1)  # Default to parametric (λ=1)
    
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
        # For PARAMETRIC (C1): exact derivative matching - d¹C/du¹ equal
        # For GEOMETRIC (G1): tangent direction only - magnitudes can differ
        #
        # The geometric approach uses perpendicular constraints to enforce
        # tangent direction without constraining magnitude, allowing different
        # parameterization speeds on each side of the junction.
        # =====================================================================
        
        if mode in (ContinuityMode.G1, ContinuityMode.G2, ContinuityMode.G3):
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_1_j1 = ctrl_offset_j1 + 1
            
            if is_parametric or mode in (ContinuityMode.G2, ContinuityMode.G3):
                # Parametric C1: exact derivative matching
                # For G2/G3 geometric: we need C1 as a base (curvature matching 
                # requires tangent vectors to be equal, not just direction)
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
            # else: Geometric G1 uses perpendicular constraint (handled below in combined system)
        
        # =====================================================================
        # CURVATURE CONTINUITY (G2+) 
        # =====================================================================
        # For PARAMETRIC (C2): d²C/du² matches exactly on both sides
        # For GEOMETRIC (G2): κ₁ = κ₂ (curvature values match)
        #
        # True geometric G2 (curvature matching) is nonlinear. However, with C1
        # already enforced (tangent vectors equal), C2 implies curvature matching
        # up to sign. This is a good approximation for smooth airfoil curves.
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
    
    # ========================================================================
    # For G1 GEOMETRIC, use two-pass approach with λ scaling.
    # Constraint: d1_after = λ * d1_before (tangent directions equal, magnitudes scaled)
    # Pass 1: λ=1 (parametric) to get initial solution
    # Pass 2: Compute optimal λ and re-solve
    # ========================================================================
    
    if use_lambda_scaling:
        # First, do a parametric solve (λ=1) using the standard separate x/y system
        C = np.array(C_rows) if C_rows else np.zeros((0, total_ctrl))
        c_x_arr = np.array(c_x) if c_x else np.array([])
        c_y_arr = np.array(c_y) if c_y else np.array([])
        n_c = len(C_rows)
        
        # Add C1 constraint for first pass (λ=1)
        C_rows_pass1 = list(C_rows)
        c_x_pass1 = list(c_x)
        c_y_pass1 = list(c_y)
        
        coef_end_c1, coef_start_c1 = _compute_derivative_constraint_coeffs(
            knots, n_ctrl, degree, order=1
        )
        
        for j in range(num_sections - 1):
            ctrl_offset_j = j * n_ctrl
            ctrl_offset_j1 = (j + 1) * n_ctrl
            idx_end_j = ctrl_offset_j + n_ctrl - 1
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_start_j1 = ctrl_offset_j1
            idx_1_j1 = ctrl_offset_j1 + 1
            
            row = np.zeros(total_ctrl)
            row[idx_nm1_j] = coef_end_c1[0]
            row[idx_end_j] = coef_end_c1[1]
            row[idx_start_j1] = -coef_start_c1[0]
            row[idx_1_j1] = -coef_start_c1[1]
            C_rows_pass1.append(row)
            c_x_pass1.append(0.0)
            c_y_pass1.append(0.0)
        
        # Solve pass 1
        C1 = np.array(C_rows_pass1)
        c_x1 = np.array(c_x_pass1)
        c_y1 = np.array(c_y_pass1)
        n_c1 = len(C_rows_pass1)
        
        NtN = N_full.T @ N_full + 1e-10 * np.eye(total_ctrl)
        KKT1 = np.zeros((total_ctrl + n_c1, total_ctrl + n_c1))
        KKT1[:total_ctrl, :total_ctrl] = NtN
        KKT1[:total_ctrl, total_ctrl:] = C1.T
        KKT1[total_ctrl:, :total_ctrl] = C1
        
        rhs_x1 = np.concatenate([N_full.T @ all_pts[:, 0], c_x1])
        rhs_y1 = np.concatenate([N_full.T @ all_pts[:, 1], c_y1])
        
        sol_x1 = solve(KKT1, rhs_x1)
        sol_y1 = solve(KKT1, rhs_y1)
        
        # Compute optimal λ for each junction from the natural fit
        # If we let upper/lower fit separately near LE, what derivative magnitudes 
        # would they have? The ratio gives us λ.
        # 
        # For now, use a simpler approach: compute what λ would minimize residual
        # by comparing the unconstrained derivatives at the junction.
        # 
        # Actually, the cleanest approach is to look at the "pull" from each side.
        # If the upper surface data wants a larger derivative than the lower,
        # λ > 1 lets the lower have a smaller derivative.
        
        # Compute derivatives from pass1 solution
        for j in range(num_sections - 1):
            ctrl_offset_j = j * n_ctrl
            ctrl_offset_j1 = (j + 1) * n_ctrl
            idx_end_j = ctrl_offset_j + n_ctrl - 1
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_start_j1 = ctrl_offset_j1
            idx_1_j1 = ctrl_offset_j1 + 1
            
            # Derivative of section j at end
            d1_before_x = coef_end_c1[0] * sol_x1[idx_nm1_j] + coef_end_c1[1] * sol_x1[idx_end_j]
            d1_before_y = coef_end_c1[0] * sol_y1[idx_nm1_j] + coef_end_c1[1] * sol_y1[idx_end_j]
            
            # Derivative of section j+1 at start  
            d1_after_x = coef_start_c1[0] * sol_x1[idx_start_j1] + coef_start_c1[1] * sol_x1[idx_1_j1]
            d1_after_y = coef_start_c1[0] * sol_y1[idx_start_j1] + coef_start_c1[1] * sol_y1[idx_1_j1]
            
            d1_before = np.array([d1_before_x, d1_before_y])
            d1_after = np.array([d1_after_x, d1_after_y])
            
            # With C1 constraint, these are already equal. To find optimal λ,
            # we need to see what unconstrained fit would give us.
            # Approximate: use data point tangents as proxy for desired derivatives
            t_before = np.array(sections[j][-1]) - np.array(sections[j][-2])
            t_after = np.array(sections[j+1][1]) - np.array(sections[j+1][0])
            
            norm_before = np.linalg.norm(t_before)
            norm_after = np.linalg.norm(t_after)
            
            if norm_before > 1e-10 and norm_after > 1e-10:
                # λ = |d1_after| / |d1_before| such that directions match
                # Use data point tangent ratio as proxy
                lambda_values[j] = norm_after / norm_before
            else:
                lambda_values[j] = 1.0
            
            # Clamp to reasonable range
            lambda_values[j] = max(0.5, min(2.0, lambda_values[j]))
        
        # Pass 2: Solve with scaled constraint d1_after = λ * d1_before
        C_rows_pass2 = list(C_rows)
        c_x_pass2 = list(c_x)
        c_y_pass2 = list(c_y)
        
        for j in range(num_sections - 1):
            lam = lambda_values[j]
            ctrl_offset_j = j * n_ctrl
            ctrl_offset_j1 = (j + 1) * n_ctrl
            idx_end_j = ctrl_offset_j + n_ctrl - 1
            idx_nm1_j = ctrl_offset_j + n_ctrl - 2
            idx_start_j1 = ctrl_offset_j1
            idx_1_j1 = ctrl_offset_j1 + 1
            
            # Constraint: coef_start * P_after = λ * coef_end * P_before
            # => λ * coef_end * P_before - coef_start * P_after = 0
            row = np.zeros(total_ctrl)
            row[idx_nm1_j] = lam * coef_end_c1[0]
            row[idx_end_j] = lam * coef_end_c1[1]
            row[idx_start_j1] = -coef_start_c1[0]
            row[idx_1_j1] = -coef_start_c1[1]
            C_rows_pass2.append(row)
            c_x_pass2.append(0.0)
            c_y_pass2.append(0.0)
        
        # Solve pass 2
        C2 = np.array(C_rows_pass2)
        c_x2 = np.array(c_x_pass2)
        c_y2 = np.array(c_y_pass2)
        n_c2 = len(C_rows_pass2)
        
        KKT2 = np.zeros((total_ctrl + n_c2, total_ctrl + n_c2))
        KKT2[:total_ctrl, :total_ctrl] = NtN
        KKT2[:total_ctrl, total_ctrl:] = C2.T
        KKT2[total_ctrl:, :total_ctrl] = C2
        
        rhs_x2 = np.concatenate([N_full.T @ all_pts[:, 0], c_x2])
        rhs_y2 = np.concatenate([N_full.T @ all_pts[:, 1], c_y2])
        
        sol_x = solve(KKT2, rhs_x2)
        sol_y = solve(KKT2, rhs_y2)
        
        # Extract control points per section
        section_control_points = []
        for section_idx in range(num_sections):
            ctrl_offset = section_idx * n_ctrl
            ctrl_x = sol_x[ctrl_offset:ctrl_offset + n_ctrl]
            ctrl_y = sol_y[ctrl_offset:ctrl_offset + n_ctrl]
            ctrl_pts = [(float(ctrl_x[i]), float(ctrl_y[i])) for i in range(n_ctrl)]
            section_control_points.append(ctrl_pts)
        
        return section_control_points
    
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
    optimizer = opt_config.optimizer
    
    # -------------------------------------------------------------------------
    # Algebraic (Non-Iterative) Methods
    # -------------------------------------------------------------------------
    
    if optimizer.is_algebraic:
        section_ctrl_pts, final_error = run_constrained_lsq_fit(
            config, opt_config, airfoil
        )
        
        # Flatten control points to variable vector for logging compatibility
        flat_vars = []
        for ctrl_pts in section_ctrl_pts:
            for x, y in ctrl_pts:
                flat_vars.extend([x, y])
        
        return RawOptimResult(
            x=np.array(flat_vars, dtype=np.float64),
            fun=final_error,
            nit=1,  # Single "iteration" for algebraic solve
            section_control_points=section_ctrl_pts,
        )
    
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
        config, sections, t_params, bounds,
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
