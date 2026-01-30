"""
Parameterization Optimizer
==========================

Two-stage optimization: outer optimizer finds optimal parameterization (t values),
inner constrained LSQ fits control points algebraically.
"""

from __future__ import annotations

from typing import Callable, List, Optional, Sequence, TYPE_CHECKING

import numpy as np

from .base import BaseOptimizer, RawOptimResult, EarlyStopException
from .constrained_lsq import ConstrainedLSQOptimizer

if TYPE_CHECKING:
    from ..models import (
        AirfoilData,
        Bounds,
        FairnessWeights,
        OptimizationConfig,
        OptimizerType,
        PointList,
        SplineConfig,
    )


class ParamOptimizer(BaseOptimizer):
    """
    Two-stage parameterization optimizer.
    
    Stage 1 (outer): Optimize parameter (t) values for each data point
    Stage 2 (inner): Constrained LSQ fits control points given t values
    
    The outer objective can minimize:
    - Orthogonal distance (accurate geometric error)
    - Bending energy (smooth curve with low curvature)
    
    Variables are t values for each data point, bounded to [0, 1].
    """
    
    def __init__(
        self,
        outer_optimizer_type: Optional["OptimizerType"] = None,
        objective_mode: str = "orthogonal",  # "orthogonal" or "bending"
        fairness_weights: Optional["FairnessWeights"] = None,
    ):
        """
        Initialize the parameterization optimizer.
        
        Args:
            outer_optimizer_type: Optimizer for the outer loop (default: L-BFGS-B)
            objective_mode: "orthogonal" for distance, "bending" for energy
            fairness_weights: Weights for bending energy computation
        """
        self._outer_optimizer_type = outer_optimizer_type
        self._objective_mode = objective_mode
        self._fairness_weights = fairness_weights
        
        # Will be set during fit()
        self._inner_optimizer = ConstrainedLSQOptimizer()
        self._config: Optional["SplineConfig"] = None
        self._opt_config: Optional["OptimizationConfig"] = None
        self._airfoil: Optional["AirfoilData"] = None
        self._sections: Optional[List[List]] = None
        self._section_sizes: Optional[List[int]] = None
    
    @property
    def name(self) -> str:
        return "Param Optimizer"
    
    @property
    def supports_bounds(self) -> bool:
        return True
    
    @property
    def is_global(self) -> bool:
        return False
    
    @property
    def is_algebraic(self) -> bool:
        # Not purely algebraic - uses iterative outer loop
        return False
    
    def fit(
        self,
        config: "SplineConfig",
        opt_config: "OptimizationConfig",
        airfoil: "AirfoilData",
        outer_optimizer_type: Optional["OptimizerType"] = None,
        objective_mode: str = "orthogonal",
        fairness_weights: Optional["FairnessWeights"] = None,
        callback: Optional[Callable[[np.ndarray, float], bool]] = None,
    ) -> RawOptimResult:
        """
        Fit splines using two-stage parameterization optimization.
        
        Args:
            config: Spline configuration
            opt_config: Optimization configuration
            airfoil: Airfoil data with sections
            outer_optimizer_type: Optimizer for outer loop
            objective_mode: "orthogonal" or "bending"
            fairness_weights: Weights for bending energy
            callback: Optional callback(x, error) returning True to stop
            
        Returns:
            RawOptimResult with computed control points
        """
        from ..models import OptimizerType, OptimizationConfig, ErrorMetric
        from ...spline.spline import BSplineCurve2D
        from ...spline.fairness import compute_fairness_penalty
        from ..objective_functions.orthogonal import compute_orthogonal_error
        from ...geometry import compute_arc_length_parameters
        
        # Store state for objective function
        self._config = config
        self._airfoil = airfoil
        self._objective_mode = objective_mode
        self._fairness_weights = fairness_weights
        
        # Use provided or stored outer optimizer type
        outer_type = outer_optimizer_type or self._outer_optimizer_type
        if outer_type is None:
            outer_type = OptimizerType.L_BFGS_B
        
        # Convert sections to lists
        self._sections = [list(sec) for sec in airfoil.sections]
        self._section_sizes = [len(sec) for sec in self._sections]
        total_points = sum(self._section_sizes)
        
        # Initialize t values with arc-length parameterization
        t_init = []
        for section in self._sections:
            t_params = compute_arc_length_parameters(section)
            t_init.extend(t_params)
        t_init = np.array(t_init, dtype=np.float64)
        
        # Create opt_config for inner LSQ (without custom_parameters initially)
        self._opt_config = OptimizationConfig(
            optimizer=OptimizerType.CONSTRAINED_LSQ,
            metric=opt_config.metric,
            max_iterations=1,
            optimize_le_position=opt_config.optimize_le_position,
            custom_parameters=None,  # Will be set per evaluation
        )
        
        # Define bounds: all t values in [0, 1]
        bounds = [(0.0, 1.0)] * total_points
        
        # Track best result
        best_result: List[Optional[RawOptimResult]] = [None]
        best_error: List[float] = [float('inf')]
        iteration_count: List[int] = [0]
        
        def objective(t_flat: np.ndarray) -> float:
            """Objective function: fit with given t values, return error."""
            iteration_count[0] += 1
            
            # Unpack t values per section
            custom_params = []
            offset = 0
            for size in self._section_sizes:
                section_t = t_flat[offset:offset + size].tolist()
                custom_params.append(section_t)
                offset += size
            
            # Create new opt_config with custom parameters
            inner_opt_config = OptimizationConfig(
                optimizer=OptimizerType.CONSTRAINED_LSQ,
                metric=self._opt_config.metric,
                max_iterations=1,
                optimize_le_position=self._opt_config.optimize_le_position,
                custom_parameters=custom_params,
            )
            
            # Run inner LSQ fit
            try:
                inner_result = self._inner_optimizer.fit(
                    self._config, inner_opt_config, self._airfoil
                )
            except Exception:
                return 1e10
            
            if inner_result.section_control_points is None:
                return 1e10
            
            # Compute objective based on mode
            if self._objective_mode == "bending":
                # Bending energy objective
                error = self._compute_bending_objective(
                    inner_result.section_control_points,
                    custom_params,
                )
            elif self._objective_mode == "parametric":
                # Parametric distance objective (faster, same optimum as orthogonal)
                error = self._compute_parametric_objective(
                    inner_result.section_control_points,
                    custom_params,
                )
            else:
                # Orthogonal distance objective (default)
                error = self._compute_orthogonal_objective(
                    inner_result.section_control_points,
                    custom_params,
                )
            
            # Track best
            if error < best_error[0]:
                best_error[0] = error
                best_result[0] = inner_result
            
            # Call user callback with control points (not t-values) for visualization
            # The GUI expects control point variables, so pass inner_result.x
            if callback is not None and inner_result.x is not None:
                try:
                    if callback(inner_result.x, error):
                        raise EarlyStopException("Callback requested stop")
                except EarlyStopException:
                    raise
                except Exception:
                    pass
            
            return error
        
        # Get outer optimizer (import here to avoid circular import)
        from . import get_optimizer
        outer_optimizer = get_optimizer(outer_type)
        
        # Run outer optimization (no callback - we call it directly in objective)
        try:
            outer_result = outer_optimizer.optimize(
                objective=objective,
                x0=t_init,
                bounds=bounds,
                max_iterations=opt_config.max_iterations,
                callback=None,  # Callback called in objective() with control points
                seed=opt_config.random_seed,  # Returns None if seed < 0
            )
        except EarlyStopException:
            pass
        
        # Return best result found
        if best_result[0] is not None:
            result = best_result[0]
            return RawOptimResult(
                x=result.x,
                fun=best_error[0],
                nit=iteration_count[0],
                section_control_points=result.section_control_points,
            )
        
        # Fallback: run with initial arc-length params
        fallback_result = self._inner_optimizer.fit(
            self._config, self._opt_config, self._airfoil
        )
        return fallback_result
    
    def _compute_orthogonal_objective(
        self,
        section_control_points: List["PointList"],
        t_params: List[List[float]],
    ) -> float:
        """Compute orthogonal distance error."""
        from ...spline.spline import BSplineCurve2D, create_open_uniform_knots
        from ..objective_functions.orthogonal import compute_orthogonal_error
        
        total_error = 0.0
        total_points = 0
        
        for section_idx, ctrl_pts in enumerate(section_control_points):
            # Build curve (note: BSplineCurve2D takes degree first, then control_points)
            knots = create_open_uniform_knots(self._config.degree, len(ctrl_pts))
            curve = BSplineCurve2D(self._config.degree, ctrl_pts, knots)
            
            # Get section points
            section_pts = np.array(self._sections[section_idx], dtype=np.float64)
            section_t = np.array(t_params[section_idx], dtype=np.float64)
            
            # Compute orthogonal error (local search for speed)
            err_sum, n_pts = compute_orthogonal_error(
                curve, section_pts, t_params=section_t, local_search=True
            )
            total_error += err_sum
            total_points += n_pts
        
        return total_error / total_points if total_points > 0 else 1e10
    
    def _compute_parametric_objective(
        self,
        section_control_points: List["PointList"],
        t_params: List[List[float]],
    ) -> float:
        """Compute parametric distance error (pointwise at assigned t-values)."""
        from ...spline.spline import BSplineCurve2D, create_open_uniform_knots
        
        total_error = 0.0
        total_points = 0
        
        for section_idx, ctrl_pts in enumerate(section_control_points):
            # Build curve
            knots = create_open_uniform_knots(self._config.degree, len(ctrl_pts))
            curve = BSplineCurve2D(self._config.degree, ctrl_pts, knots)
            
            # Get section points and t values
            section_pts = np.array(self._sections[section_idx], dtype=np.float64)
            section_t = np.array(t_params[section_idx], dtype=np.float64)
            
            # Compute pointwise distance at assigned t-values
            for i, t in enumerate(section_t):
                pt = curve.evaluate(float(t))
                dx = pt[0] - section_pts[i, 0]
                dy = pt[1] - section_pts[i, 1]
                total_error += np.hypot(dx, dy)
                total_points += 1
        
        return total_error / total_points if total_points > 0 else 1e10
    
    def _compute_bending_objective(
        self,
        section_control_points: List["PointList"],
        t_params: List[List[float]],
    ) -> float:
        """Compute bending energy + fitting error."""
        from ...spline.spline import BSplineCurve2D, create_open_uniform_knots
        from ...spline.fairness import compute_fairness_penalty, compute_curve_energy
        from ..models import FairnessWeights
        
        # Build curves (note: BSplineCurve2D takes degree first, then control_points)
        curves = []
        for ctrl_pts in section_control_points:
            knots = create_open_uniform_knots(self._config.degree, len(ctrl_pts))
            curve = BSplineCurve2D(self._config.degree, ctrl_pts, knots)
            curves.append(curve)
        
        # Compute bending energy
        weights = self._fairness_weights
        if weights is None:
            # Default weights emphasizing bending
            weights = FairnessWeights(
                curvature_squared=1.0,
                curvature_gradient=0.1,
            )
        
        bending_penalty = compute_fairness_penalty(
            section_control_points, curves, weights
        )
        
        # Also add small parametric fitting error to keep curve close to data
        fitting_error = 0.0
        total_points = 0
        
        for section_idx, (curve, ctrl_pts) in enumerate(zip(curves, section_control_points)):
            section_pts = np.array(self._sections[section_idx], dtype=np.float64)
            section_t = np.array(t_params[section_idx], dtype=np.float64)
            
            # Evaluate curve at t values
            for i, t in enumerate(section_t):
                pt = curve.evaluate(float(t))
                dx = pt[0] - section_pts[i, 0]
                dy = pt[1] - section_pts[i, 1]
                fitting_error += np.hypot(dx, dy)
                total_points += 1
        
        avg_fitting_error = fitting_error / total_points if total_points > 0 else 0.0
        
        # Combine: bending + fitting (weighted to keep both relevant)
        return bending_penalty + 10.0 * avg_fitting_error
    
    def optimize(
        self,
        objective: Callable[[np.ndarray], float],
        x0: np.ndarray,
        bounds: Sequence["Bounds"],
        max_iterations: int,
        callback: Optional[Callable[[np.ndarray, float], bool]] = None,
        seed: Optional[int] = None,
    ) -> RawOptimResult:
        """
        Not used directly - use fit() instead.
        
        This method is required by BaseOptimizer but the ParamOptimizer
        should be invoked via its fit() method which handles the two-stage
        optimization internally.
        """
        raise NotImplementedError(
            "ParamOptimizer should be invoked via fit() method, "
            "which handles two-stage optimization internally."
        )
