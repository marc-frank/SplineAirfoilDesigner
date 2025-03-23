"""
Geometry utility functions for SplineAirfoilDesigner.

This module contains functions for geometric operations on airfoils 
such as normalization, rotation, etc.
"""

import numpy as np
from typing import Tuple

def normalize_airfoil(x: np.ndarray, y: np.ndarray) -> Tuple[np.ndarray, np.ndarray]:
    """
    Normalize airfoil coordinates to a chord length of 1 with leading edge at (0,0).
    
    Args:
        x: X coordinates of airfoil points
        y: Y coordinates of airfoil points
        
    Returns:
        Tuple of (normalized_x, normalized_y) arrays
    """
    if len(x) < 2:
        return x, y
        
    # Find min and max x (leading and trailing edge)
    x_min = np.min(x)
    x_max = np.max(x)
    
    # Translate to put leading edge at origin
    x_normalized = x - x_min
    
    # Scale to chord length of 1
    chord_length = x_max - x_min
    if chord_length > 0:
        x_normalized = x_normalized / chord_length
        y_normalized = y / chord_length
    else:
        y_normalized = y
        
    return x_normalized, y_normalized

def rotate_airfoil(x: np.ndarray, y: np.ndarray, angle_deg: float) -> Tuple[np.ndarray, np.ndarray]:
    """
    Rotate airfoil coordinates by specified angle in degrees.
    
    Args:
        x: X coordinates of airfoil points
        y: Y coordinates of airfoil points
        angle_deg: Rotation angle in degrees (positive is counterclockwise)
        
    Returns:
        Tuple of (rotated_x, rotated_y) arrays
    """
    if len(x) < 2:
        return x, y
        
    # Convert to radians
    angle_rad = np.radians(angle_deg)
    
    # Calculate rotation matrix components
    cos_a = np.cos(angle_rad)
    sin_a = np.sin(angle_rad)
    
    # Apply rotation
    x_rotated = x * cos_a - y * sin_a
    y_rotated = x * sin_a + y * cos_a
    
    return x_rotated, y_rotated

def align_to_chord(x: np.ndarray, y: np.ndarray) -> Tuple[np.ndarray, np.ndarray]:
    """
    Align the airfoil to the x-axis by making the chord line horizontal.
    
    Args:
        x: X coordinates of airfoil points
        y: Y coordinates of airfoil points
        
    Returns:
        Tuple of (aligned_x, aligned_y) arrays
    """
    if len(x) < 2:
        return x, y
        
    # Find leading and trailing edge points
    le_idx = np.argmin(x)
    te_idx = np.argmax(x)
    
    # Calculate chord line angle
    dx = x[te_idx] - x[le_idx]
    dy = y[te_idx] - y[le_idx]
    angle = np.arctan2(dy, dx)
    
    # Rotate by negative of the angle to align with x-axis
    return rotate_airfoil(x, y, -np.degrees(angle))

def generate_naca_4digit(code: str, num_points: int = 100) -> Tuple[np.ndarray, np.ndarray]:
    """
    Generate a NACA 4-digit airfoil.
    
    Args:
        code: The 4-digit NACA code (e.g. '0012')
        num_points: Number of points to generate
        
    Returns:
        Tuple of (x, y) coordinate arrays
    """
    # Validate code
    if len(code) != 4:
        raise ValueError("NACA code must be 4 digits")
    
    try:
        # Parse NACA 4-digit parameters
        m = int(code[0]) / 100.0  # Maximum camber
        p = int(code[1]) / 10.0   # Location of maximum camber
        t = int(code[2:]) / 100.0 # Maximum thickness
    except ValueError:
        raise ValueError("Invalid NACA code format")
    
    # Generate x coordinates with cosine spacing for better resolution near LE
    beta = np.linspace(0, np.pi, num_points)
    x = 0.5 * (1 - np.cos(beta))
    
    # Calculate thickness distribution
    y_t = 5 * t * (0.2969 * np.sqrt(x) - 0.1260 * x - 0.3516 * x**2 + 0.2843 * x**3 - 0.1015 * x**4)
    
    # Initialize y coordinates
    y_upper = y_t
    y_lower = -y_t
    
    # Apply camber if needed
    if m > 0:
        y_c = np.zeros_like(x)
        
        # Calculate camber line
        for i, xi in enumerate(x):
            if xi < p:
                y_c[i] = m * (xi / p**2) * (2 * p - xi)
            else:
                y_c[i] = m * ((1 - xi) / (1 - p)**2) * (1 + xi - 2 * p)
        
        # Calculate camber line slope (dyc/dx)
        dyc_dx = np.zeros_like(x)
        for i, xi in enumerate(x):
            if xi < p:
                dyc_dx[i] = (2 * m / p**2) * (p - xi)
            else:
                dyc_dx[i] = (2 * m / (1 - p)**2) * (p - xi)
        
        # Calculate theta - angle of camber line
        theta = np.arctan(dyc_dx)
        
        # Apply camber to the thickness distribution
        x_upper = x - y_t * np.sin(theta)
        y_upper = y_c + y_t * np.cos(theta)
        
        x_lower = x + y_t * np.sin(theta)
        y_lower = y_c - y_t * np.cos(theta)
        
        # Combine upper and lower surfaces
        # We'll go from trailing edge, over the upper surface to the leading edge,
        # then back to the trailing edge along the lower surface
        x_combined = np.concatenate([x_upper[::-1], x_lower[1:]])
        y_combined = np.concatenate([y_upper[::-1], y_lower[1:]])
        
        return x_combined, y_combined
    else:
        # No camber - simple symmetrical airfoil
        x_combined = np.concatenate([x[::-1], x[1:]])
        y_combined = np.concatenate([y_upper[::-1], y_lower[1:]])
        
        return x_combined, y_combined
