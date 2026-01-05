"""
Orthogonal Distance Objective
=============================

Accurate error metric that finds the closest point on the curve
to each data point, computing true geometric distance.

This metric searches the entire curve (or a local neighborhood) to
find the parameter value that minimizes distance to each data point,
providing the most accurate measure of fitting quality.

Two variants:
    - ORTHOGONAL: Search entire curve [0, 1] for each point
    - ORTHOGONAL_LOCAL: Search local neighborhood around expected parameter

The computation is parallelized across CPU cores via the parallel module.

Pros:
    - Most accurate geometric error measure
    - Correctly captures shape deviations anywhere on curve

Cons:
    - Expensive (requires scalar optimization per point)
    - Non-smooth objective (can cause optimizer difficulties)
"""

from __future__ import annotations

import math
import numpy as np
from typing import List, Tuple, Optional

from ..parallel import (
    prepare_orthogonal_distance_tasks,
    compute_orthogonal_distances_parallel,
)
from ...spline import BSplineCurve2D

# Type aliases
PointList = List[Tuple[float, float]]


def compute_orthogonal_error(
    curve: BSplineCurve2D,
    section_points: np.ndarray,
    t_params: Optional[np.ndarray] = None,
    local_search: bool = False,
) -> Tuple[float, int]:
    """
    Compute orthogonal (closest-point) distance error.
    
    Finds the closest point on the curve to each data point and
    computes the sum of these minimum distances.
    
    Uses multiprocessing to parallelize the expensive closest-point
    searches across available CPU cores.
    
    Args:
        curve: The B-spline curve to evaluate
        section_points: Data points as (N, 2) array
        t_params: Parameter values for local search bounds (optional)
        local_search: If True, restrict search to neighborhood of t_params
        
    Returns:
        Tuple of (total_error_sum, num_points) for averaging
    """
    n_pts = len(section_points)
    
    # Extract curve data for parallel workers
    knots = curve.knot_vector
    cx = np.array([p[0] for p in curve.control_points])
    cy = np.array([p[1] for p in curve.control_points])
    degree = curve.degree
    
    # Prepare task arguments
    tasks = prepare_orthogonal_distance_tasks(
        knots,
        cx,
        cy,
        degree,
        section_points,
        t_params if local_search else None,
        local_search=local_search,
    )
    
    # Execute in parallel
    dists = compute_orthogonal_distances_parallel(tasks)
    
    # Validate results
    if not dists or any(not math.isfinite(d) for d in dists):
        return (1e6, n_pts)
    
    return (sum(dists), n_pts)


def compute_orthogonal_error_full(
    curve: BSplineCurve2D,
    section_points: np.ndarray,
) -> Tuple[float, int]:
    """
    Compute orthogonal error searching the entire curve.
    
    Convenience wrapper for compute_orthogonal_error with full curve search.
    
    Args:
        curve: The B-spline curve to evaluate
        section_points: Data points as (N, 2) array
        
    Returns:
        Tuple of (total_error_sum, num_points) for averaging
    """
    return compute_orthogonal_error(
        curve,
        section_points,
        t_params=None,
        local_search=False,
    )


def compute_orthogonal_error_local(
    curve: BSplineCurve2D,
    section_points: np.ndarray,
    t_params: np.ndarray,
) -> Tuple[float, int]:
    """
    Compute orthogonal error searching local parameter neighborhoods.
    
    Convenience wrapper for compute_orthogonal_error with local search.
    This restricts the search to the neighborhood between adjacent
    parameter values, providing a balance of accuracy and speed.
    
    Args:
        curve: The B-spline curve to evaluate
        section_points: Data points as (N, 2) array
        t_params: Parameter values defining local search neighborhoods
        
    Returns:
        Tuple of (total_error_sum, num_points) for averaging
    """
    return compute_orthogonal_error(
        curve,
        section_points,
        t_params=t_params,
        local_search=True,
    )
