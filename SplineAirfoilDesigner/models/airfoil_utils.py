"""
Airfoil utility functions for SplineAirfoilDesigner.

This module contains functions for manipulating and analyzing airfoil geometry.
"""

import numpy as np
from typing import Tuple, Dict, List, Optional, Union
from geomdl import BSpline, utilities
from geomdl.fitting import approximate_curve

def calculate_thickness(x: np.ndarray, y: np.ndarray, 
                       num_points: int = 100) -> Tuple[np.ndarray, np.ndarray]:
    """
    Calculate the thickness distribution of an airfoil
    
    Args:
        x: X coordinates of airfoil points
        y: Y coordinates of airfoil points
        num_points: Number of points to calculate thickness at
        
    Returns:
        Tuple of (x_positions, thickness) arrays
    """
    if len(x) < 4:
        return np.array([]), np.array([])
    
    # Sort points to ensure proper ordering from TE to LE and back to TE
    # This assumes the airfoil coordinates are already normalized
    
    # Find the leading edge (minimum x-coordinate)
    le_idx = np.argmin(x)
    
    # Split into upper and lower surfaces
    if le_idx == 0 or le_idx == len(x) - 1:
        # The airfoil might already be in the correct order
        # Find the separation point between upper and lower surfaces
        min_idx = np.argmin(x)
        max_idx = np.argmax(x)
        
        # Sort by x-coordinate in opposite directions for upper and lower surfaces
        upper_indices = np.argsort(x[:min_idx+1])[::-1]  # Reverse sort (TE to LE)
        lower_indices = np.argsort(x[min_idx:])          # Forward sort (LE to TE)
        lower_indices += min_idx  # Adjust indices
        
        x_upper = x[upper_indices]
        y_upper = y[upper_indices]
        x_lower = x[lower_indices]
        y_lower = y[lower_indices]
    else:
        # Split based on leading edge index
        x_upper = np.flip(x[:le_idx+1])  # TE to LE
        y_upper = np.flip(y[:le_idx+1])
        x_lower = x[le_idx:]             # LE to TE
        y_lower = y[le_idx:]
    
    # Create a common set of x-coordinates
    x_common = np.linspace(0, 1, num_points)
    
    # Interpolate upper and lower surfaces to the common x-coordinates
    from scipy.interpolate import interp1d
    
    try:
        upper_interp = interp1d(x_upper, y_upper, kind='cubic', bounds_error=False, fill_value=0)
        lower_interp = interp1d(x_lower, y_lower, kind='cubic', bounds_error=False, fill_value=0)
        
        y_upper_interp = upper_interp(x_common)
        y_lower_interp = lower_interp(x_common)
        
        # Calculate thickness (distance between upper and lower surfaces)
        thickness = y_upper_interp - y_lower_interp
        
        return x_common, thickness
    except:
        # Fallback for simple cases
        thickness = np.zeros_like(x_common)
        return x_common, thickness

def calculate_camber_line(x: np.ndarray, y: np.ndarray, 
                         num_points: int = 100) -> Tuple[np.ndarray, np.ndarray]:
    """
    Calculate the camber line (mean line) of an airfoil
    
    Args:
        x: X coordinates of airfoil points
        y: Y coordinates of airfoil points
        num_points: Number of points to calculate camber at
        
    Returns:
        Tuple of (x_positions, camber) arrays
    """
    if len(x) < 4:
        return np.array([]), np.array([])
    
    # Find thickness distribution to get upper and lower points
    x_common, _ = calculate_thickness(x, y, num_points)
    
    if len(x_common) == 0:
        return np.array([]), np.array([])
    
    # Find the leading edge (minimum x-coordinate)
    le_idx = np.argmin(x)
    
    # Split into upper and lower surfaces
    if le_idx == 0 or le_idx == len(x) - 1:
        # Find the separation point between upper and lower surfaces
        min_idx = np.argmin(x)
        max_idx = np.argmax(x)
        
        upper_indices = np.argsort(x[:min_idx+1])[::-1]  # Reverse sort (TE to LE)
        lower_indices = np.argsort(x[min_idx:])          # Forward sort (LE to TE)
        lower_indices += min_idx  # Adjust indices
        
        x_upper = x[upper_indices]
        y_upper = y[upper_indices]
        x_lower = x[lower_indices]
        y_lower = y[lower_indices]
    else:
        # Split based on leading edge index
        x_upper = np.flip(x[:le_idx+1])  # TE to LE
        y_upper = np.flip(y[:le_idx+1])
        x_lower = x[le_idx:]             # LE to TE
        y_lower = y[le_idx:]
    
    # Interpolate upper and lower surfaces to the common x-coordinates
    from scipy.interpolate import interp1d
    
    try:
        upper_interp = interp1d(x_upper, y_upper, kind='cubic', bounds_error=False, fill_value=0)
        lower_interp = interp1d(x_lower, y_lower, kind='cubic', bounds_error=False, fill_value=0)
        
        y_upper_interp = upper_interp(x_common)
        y_lower_interp = lower_interp(x_common)
        
        # Calculate camber line as the mean of upper and lower surfaces
        camber = (y_upper_interp + y_lower_interp) / 2.0
        
        return x_common, camber
    except:
        # Fallback
        camber = np.zeros_like(x_common)
        return x_common, camber

def compute_params_curve(points, use_centripetal=True):
    """ Computes parameter values for the data points """
    num_points = len(points)
    params = [0.0]
    dist_sum = 0.0
    for i in range(1, num_points):
        dist = np.linalg.norm(np.array(points[i]) - np.array(points[i-1]))
        if use_centripetal:
            dist = np.sqrt(dist)
        dist_sum += dist
        params.append(dist_sum)
    # Normalize parameters
    params = [p / dist_sum for p in params]
    return params

def fit_control_points(x: np.ndarray, y: np.ndarray, 
                      num_control_points: int = 16, degree: int = 3) -> Tuple[np.ndarray, np.ndarray]:
    """
    Fit B-spline control points to a set of airfoil coordinates using uniform placement.
    
    Args:
        x: X coordinates of airfoil points
        y: Y coordinates of airfoil points
        num_control_points: Number of control points to generate
        degree: Degree of the B-spline curve
        
    Returns:
        Tuple of (control_x, control_y) arrays
    """
    points = np.vstack((x, y)).T.tolist() # Combine x, y into list of points
    num_points = len(points)

    if num_points < 2 or num_control_points <= degree:
        print("Warning: Not enough points or control points for the given degree. Returning empty arrays.")
        return np.array([]), np.array([])

    # Simple uniform placement of control points
    curve = BSpline.Curve()
    curve.degree = degree
    num_cpts = num_control_points

    # Create uniformly spaced parameter values (use centripetal for potentially better distribution)
    use_centripetal = True 
    uk = compute_params_curve(points, use_centripetal)

    # Create initial control points with uniform distribution
    if num_cpts <= num_points:
        # Take evenly spaced points if we have enough data points
        indices = [int(i * (num_points - 1) / (num_cpts - 1)) for i in range(num_cpts)]
        uniform_ctrlpts = [points[idx] for idx in indices]
    else:
        # Uniformly sample parameters if we need more control points than data points
        # This case might need refinement depending on desired behavior
        print("Warning: Requesting more control points than data points. Uniform parameter sampling applied.")
        uniform_ctrlpts = []
        # Make sure to include the first and last points
        uniform_ctrlpts.append(points[0])
        # Generate interior control points by finding points closest to uniform parameters
        for i in range(1, num_cpts - 1):
            param = i / (num_cpts - 1)
            # Find closest uk parameter index
            closest_uk_idx = min(range(len(uk)), key=lambda k_idx: abs(uk[k_idx] - param))
            uniform_ctrlpts.append(points[closest_uk_idx])
        uniform_ctrlpts.append(points[-1])
    
    # Convert back to numpy arrays
    control_pts_array = np.array(uniform_ctrlpts)
    control_x = control_pts_array[:, 0]
    control_y = control_pts_array[:, 1]

    return control_x, control_y
