"""
Multiprocessing Utilities
=========================

Process pool management for parallelizing expensive computations.

The orthogonal distance computation (finding the closest point on a curve
to each data point) is the bottleneck of spline fitting. This module
provides a managed process pool that parallelizes these computations
across CPU cores.

The pool is lazily initialized and reused across fitting operations.
Proper cleanup is registered via atexit to ensure clean shutdown.
"""

from __future__ import annotations

import os
import math
import atexit
import multiprocessing as mp
from multiprocessing.pool import Pool
from typing import TYPE_CHECKING, Optional, Tuple, Any, List
import numpy as np
from scipy.optimize import minimize_scalar
from scipy.interpolate import BSpline as ScipyBSpline


# =============================================================================
# Module State
# =============================================================================

_pool: Optional[Pool] = None
_pool_size: Optional[int] = None


# =============================================================================
# Pool Management
# =============================================================================

def get_pool(num_processes: Optional[int] = None) -> Pool:
    """
    Get or create the shared process pool.
    
    The pool is lazily created on first access and reused for all
    subsequent calls. Pool size can be controlled via the
    AIRFOIL_MP_PROCS environment variable.
    
    Args:
        num_processes: Number of worker processes. If None, uses
            AIRFOIL_MP_PROCS env var or defaults to CPU count.
            
    Returns:
        The shared multiprocessing Pool instance
    """
    global _pool, _pool_size
    
    if _pool is not None:
        return _pool
    
    # Determine pool size
    if num_processes is None:
        env_val = os.environ.get("AIRFOIL_MP_PROCS", "").strip()
        if env_val:
            try:
                num_processes = max(1, int(env_val))
            except ValueError:
                num_processes = None
    
    if num_processes is None:
        try:
            num_processes = max(1, mp.cpu_count() - 2)
            print(f"Using {num_processes} parallel processes.")
        except Exception:
            num_processes = 1
    
    _pool_size = num_processes
    _pool = mp.Pool(processes=num_processes)
    
    return _pool


def shutdown_pool() -> None:
    """
    Shutdown the process pool cleanly.
    
    This is called automatically at program exit via atexit,
    but can also be called manually for explicit cleanup.
    """
    global _pool, _pool_size
    
    if _pool is not None:
        try:
            _pool.close()
            _pool.join()
        except Exception:
            pass
        finally:
            _pool = None
            _pool_size = None


def get_pool_size() -> int:
    """
    Return the current pool size, or 0 if pool not initialized.
    """
    return _pool_size if _pool_size is not None else 0


# Register cleanup on interpreter exit
atexit.register(shutdown_pool)


# =============================================================================
# Worker Task
# =============================================================================

def _orthogonal_distance_worker(args: Tuple) -> float:
    """
    Compute orthogonal distance from a point to a B-spline curve.
    
    This is the worker function executed in child processes.
    It reconstructs the spline from passed data and finds the
    closest point via bounded scalar minimization.
    
    Args:
        args: Tuple containing:
            - knots: Knot vector (1D array)
            - cx: X control point coefficients
            - cy: Y control point coefficients  
            - degree: Spline degree
            - px, py: Query point coordinates
            - bounds: (t_min, t_max) parameter search bounds
            - tolerance: Minimizer tolerance
            
    Returns:
        Euclidean distance from point to closest curve point
    """
    try:
        knots, cx, cy, degree, px, py, bounds, tolerance = args
        
        # Reconstruct splines in worker process
        spline_x = ScipyBSpline(knots, cx, degree, extrapolate=False)
        spline_y = ScipyBSpline(knots, cy, degree, extrapolate=False)
        
        def squared_distance(t: float) -> float:
            """Squared distance from curve point at t to query point."""
            sx = spline_x(t)
            sy = spline_y(t)
            dx = sx - px
            dy = sy - py
            return dx * dx + dy * dy
        
        # Find minimum distance using bounded Brent's method
        result = minimize_scalar(
            squared_distance,
            bounds=bounds,
            method='bounded',
            options={'xatol': tolerance}
        )
        
        if getattr(result, 'success', False):
            dist_sq = result.fun
        else:
            # Fallback: evaluate at result.x anyway
            t_best = min(max(getattr(result, 'x', 0.5), bounds[0]), bounds[1])
            dist_sq = squared_distance(t_best)
        
        if not math.isfinite(dist_sq):
            return float('inf')
        
        return math.sqrt(max(0.0, dist_sq))
        
    except Exception:
        return float('inf')


# =============================================================================
# Batch Distance Computation
# =============================================================================

OrthogonalDistanceArgs = Tuple[
    np.ndarray,  # knots
    np.ndarray,  # cx
    np.ndarray,  # cy
    int,         # degree
    float,       # px
    float,       # py
    Tuple[float, float],  # bounds
    float,       # tolerance
]


def compute_orthogonal_distances_parallel(
    task_args: List[OrthogonalDistanceArgs],
) -> List[float]:
    """
    Compute orthogonal distances for multiple points in parallel.
    
    Uses the shared process pool to distribute the expensive
    closest-point computations across available CPU cores.
    
    Args:
        task_args: List of argument tuples for _orthogonal_distance_worker
        
    Returns:
        List of distances corresponding to each input task
    """
    if not task_args:
        return []
    
    pool = get_pool()
    
    try:
        distances = pool.map(_orthogonal_distance_worker, task_args)
        return distances
    except Exception:
        # Fallback to sequential execution on pool failure
        return [_orthogonal_distance_worker(args) for args in task_args]


def prepare_orthogonal_distance_tasks(
    curve_knots: np.ndarray,
    curve_cx: np.ndarray,
    curve_cy: np.ndarray,
    degree: int,
    points: np.ndarray,
    t_params: Optional[np.ndarray] = None,
    local_search: bool = False,
    tolerance: float = 1e-4,
) -> List[OrthogonalDistanceArgs]:
    """
    Prepare worker task arguments for a batch of points.
    
    Args:
        curve_knots: Knot vector of the curve
        curve_cx: X control point coefficients
        curve_cy: Y control point coefficients
        degree: Spline degree
        points: Array of shape (N, 2) containing query points
        t_params: Optional parameter values for local search bounds
        local_search: If True, restrict search to neighborhood of t_params
        tolerance: Minimizer tolerance
        
    Returns:
        List of argument tuples ready for parallel execution
    """
    tasks = []
    n_points = len(points)
    
    for i in range(n_points):
        px, py = float(points[i, 0]), float(points[i, 1])
        
        # Determine search bounds
        if local_search and t_params is not None and len(t_params) >= n_points:
            # Restrict to neighborhood of this point's parameter
            if n_points >= 2:
                if i == 0:
                    # First point: search from curve start to next point's param
                    t_lo = 0.0
                    t_hi = float(t_params[1]) if n_points > 1 else 1.0
                elif i == n_points - 1:
                    # Last point: search from previous point's param to curve end
                    t_lo = float(t_params[-2])
                    t_hi = 1.0
                else:
                    # Middle points: search between adjacent params
                    t_lo = float(t_params[i - 1])
                    t_hi = float(t_params[i + 1])
                
                # Ensure proper ordering
                if t_hi < t_lo:
                    t_lo, t_hi = t_hi, t_lo
                
                # Ensure minimum search range (5% of curve) for dense point clouds
                # Plus 25% padding on each side for sparser data
                min_range = 0.05
                span = t_hi - t_lo
                if span < min_range:
                    # Expand to minimum range centered on midpoint
                    mid = 0.5 * (t_lo + t_hi)
                    t_lo = max(0.0, mid - min_range / 2)
                    t_hi = min(1.0, mid + min_range / 2)
                else:
                    # Add 25% padding for wider spans
                    padding = 0.25 * span
                    t_lo = max(0.0, t_lo - padding)
                    t_hi = min(1.0, t_hi + padding)
            else:
                t_lo, t_hi = 0.0, 1.0
        else:
            t_lo, t_hi = 0.0, 1.0
        
        bounds = (max(0.0, t_lo), min(1.0, t_hi))
        
        tasks.append((
            curve_knots,
            curve_cx,
            curve_cy,
            degree,
            px,
            py,
            bounds,
            tolerance,
        ))
    
    return tasks
