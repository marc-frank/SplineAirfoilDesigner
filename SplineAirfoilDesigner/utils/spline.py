"""
Spline utility functions for SplineAirfoilDesigner.

This module contains functions for evaluating B-splines and other spline-related operations.
"""

import numpy as np
from geomdl import BSpline, utilities
from typing import Tuple, List, Optional

def evaluate_bspline(control_x: np.ndarray, control_y: np.ndarray,
                     num_points: int = 200, degree: int = 3) -> Tuple[List[float], List[float]]:
    """
    Evaluate a B-spline curve based on control points using geomdl
    
    Args:
        control_x: X coordinates of control points
        control_y: Y coordinates of control points
        num_points: Number of points to generate for the curve
        degree: Degree of the B-spline curve (default: 3 for cubic)
    
    Returns:
        Tuple of (curve_x, curve_y) arrays of curve point coordinates
    """
    # Check if we have enough control points for the specified degree
    if len(control_x) <= degree:
        # Not enough control points, just use straight lines
        return control_x.tolist(), control_y.tolist()
    
    try:
        # Create a BSpline curve instance
        curve = BSpline.Curve()
        
        # Set degree
        curve.degree = degree
        
        # Create control points array from x and y coordinates
        control_points = [[control_x[i], control_y[i], 0.0] for i in range(len(control_x))]
        curve.ctrlpts = control_points
        
        # Use uniform knot vector based on degree and control points
        curve.knotvector = utilities.generate_knot_vector(curve.degree, len(curve.ctrlpts))
        
        # Set evaluation delta (parameter step size)
        curve.delta = 1.0 / (num_points - 1)
        
        # Evaluate curve
        curve.evaluate()
        
        # Extract curve points
        curve_points = curve.evalpts
        curve_x = [pt[0] for pt in curve_points]
        curve_y = [pt[1] for pt in curve_points]
        
        return curve_x, curve_y
    except Exception as e:
        print(f"Error evaluating B-spline using geomdl: {e}")
        # Fallback to linear interpolation
        return control_x.tolist(), control_y.tolist()

def evaluate_bspline_point(control_x: np.ndarray, control_y: np.ndarray, 
                           parameter: float, degree: int = 3) -> Tuple[float, float]:
    """
    Evaluate a single point on a B-spline curve at a specific parameter value
    
    Args:
        control_x: X coordinates of control points
        control_y: Y coordinates of control points
        parameter: Parameter value (0 to 1) at which to evaluate the curve
        degree: Degree of the B-spline curve (default: 3 for cubic)
    
    Returns:
        Tuple of (x, y) coordinates of the point on the curve
    """
    curve_x, curve_y = evaluate_bspline(control_x, control_y, num_points=2, degree=degree)
    
    # For a more accurate evaluation, we should use geomdl's evaluate_single feature
    # This is a simplified version
    try:
        # Create a BSpline curve instance
        curve = BSpline.Curve()
        
        # Set degree
        curve.degree = degree
        
        # Create control points array from x and y coordinates
        control_points = [[control_x[i], control_y[i], 0.0] for i in range(len(control_x))]
        curve.ctrlpts = control_points
        
        # Use uniform knot vector based on degree and control points
        curve.knotvector = utilities.generate_knot_vector(curve.degree, len(curve.ctrlpts))
        
        # Evaluate at the specific parameter
        point = curve.evaluate_single(parameter)
        
        return point[0], point[1]
    except Exception as e:
        print(f"Error evaluating B-spline point using geomdl: {e}")
        # Fallback to linear interpolation
        if len(control_x) > 1:
            idx = int(parameter * (len(control_x) - 1))
            idx = max(0, min(idx, len(control_x) - 2))
            t = parameter * (len(control_x) - 1) - idx
            x = control_x[idx] * (1 - t) + control_x[idx + 1] * t
            y = control_y[idx] * (1 - t) + control_y[idx + 1] * t
            return x, y
        else:
            return control_x[0], control_y[0]
