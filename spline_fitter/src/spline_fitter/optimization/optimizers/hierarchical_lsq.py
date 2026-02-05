"""
Hierarchical Multi-Resolution B-Spline Fitting Optimizer
=========================================================

Progressive refinement approach that starts with a coarse spline and
refines to the target resolution.

Key Insight
-----------
Most fitting iterations happen at the coarse level where linear system solves
are small and fast. At finer levels, the t-values (parameters) from the
previous level provide an excellent warm start, so only a few iterations
are needed to converge.

Algorithm
---------
1. Fit with n_ctrl=8 (fast, captures global shape)
2. Refine to n_ctrl=12, using t-values from level 1
3. Refine to n_ctrl=16, using t-values from level 2
4. Final fit at target n_ctrl, using t-values from level 3

The t-values from each coarse fit are already close to optimal for the next
level. This dramatically reduces the total number of iterations needed.

Performance
-----------
For a target of 25 control points:
- Direct VarPro at 25 CPs: ~50-100 iterations of large solves
- Hierarchical: ~20 iters at 8 CPs + 10 at 12 + 5 at 16 + 10 at 25
  = 45 iterations total, but most on small, fast systems

The speedup is roughly proportional to the ratio of solve times, which
scales as O(n_ctrl²) for the linear systems.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Callable, List, Optional, Tuple, TYPE_CHECKING

import numpy as np

from .base import AlgebraicOptimizer, RawOptimResult
from .varpro_lsq import VarProLSQOptimizer, VarProConfig
from .constrained_lsq import ConstrainedLSQOptimizer, Parameterization

if TYPE_CHECKING:
    from ..models import (
        AirfoilData,
        ContinuityMode,
        OptimizationConfig,
        PointList,
        SplineConfig,
    )


@dataclass
class HierarchicalConfig:
    """
    Configuration for hierarchical multi-resolution fitting.
    
    Attributes:
        levels: Control point counts at each coarse level (before target).
                Default: [8, 12, 16] for coarse-to-fine progression.
        iterations_per_level: Max iterations at each coarse level.
                              Should decrease as levels get finer (warm-started).
                              Default: [20, 10, 5]
        final_iterations: Max iterations for the final target resolution.
                          Default: 10
        use_direct_init: If True, use DirectLSQ for the coarsest level
                         (fastest possible initialization). If False, use VarPro.
                         Default: True
        varpro_config: Configuration for the VarPro optimizer used at each level.
                       Default: VarProConfig with reasonable defaults.
        gn_polish_iterations: Number of Gauss-Newton VarPro iterations to run
                              as a final polish step. 0 = disabled (default).
                              2-3 iterations typically improves accuracy 10-100x
                              with minimal additional time (~10-50ms).
    """
    levels: List[int] = field(default_factory=lambda: [8, 12, 16])
    iterations_per_level: List[int] = field(default_factory=lambda: [20, 10, 5])
    final_iterations: int = 10
    use_direct_init: bool = True
    varpro_config: VarProConfig = field(default_factory=VarProConfig)
    gn_polish_iterations: int = 0  # 0 = disabled, 2-3 recommended for high precision
    
    def __post_init__(self) -> None:
        """Validate configuration parameters."""
        if len(self.levels) != len(self.iterations_per_level):
            raise ValueError(
                f"levels and iterations_per_level must have same length, "
                f"got {len(self.levels)} and {len(self.iterations_per_level)}"
            )
        if not self.levels:
            raise ValueError("levels must not be empty")
        for i, n in enumerate(self.levels):
            if n < 4:
                raise ValueError(f"levels[{i}] = {n}, but minimum is 4")
        # Levels should be monotonically increasing
        for i in range(len(self.levels) - 1):
            if self.levels[i] >= self.levels[i + 1]:
                raise ValueError(
                    f"levels must be strictly increasing, got {self.levels}"
                )


def _extract_t_values_from_result(
    result: RawOptimResult,
    sections: List[List[Tuple[float, float]]],
    n_ctrl: int,
    degree: int,
) -> List[np.ndarray]:
    """
    Extract t-values (parameter values) from a fit result.
    
    This runs foot-point projection on the fitted spline to get the
    optimal t-values for each data point.
    
    Args:
        result: Fit result containing control points
        sections: Original data points per section
        n_ctrl: Number of control points in the fitted spline
        degree: Spline degree
        
    Returns:
        List of t-value arrays, one per section
    """
    from ...spline.spline import create_open_uniform_knots
    from ..footpoint import iterative_footpoint_projection
    from ...geometry import compute_arc_length_parameters
    from scipy.interpolate import BSpline as ScipyBSpline
    
    ctrl_pts_list = result.section_control_points
    if ctrl_pts_list is None:
        # Fallback: return arc-length parameters
        return [
            np.array(compute_arc_length_parameters(sec), dtype=np.float64)
            for sec in sections
        ]
    
    knots = create_open_uniform_knots(degree, n_ctrl)
    t_values_per_section = []
    
    for sec_idx, (section, ctrl_pts) in enumerate(zip(sections, ctrl_pts_list)):
        data = np.array(section, dtype=np.float64)
        ctrl = np.array(ctrl_pts, dtype=np.float64)
        
        # Create splines
        spline_x = ScipyBSpline(knots, ctrl[:, 0], degree, extrapolate=False)
        spline_y = ScipyBSpline(knots, ctrl[:, 1], degree, extrapolate=False)
        
        # Initialize with arc-length parameters
        t_init = np.array(compute_arc_length_parameters(section), dtype=np.float64)
        
        # Run foot-point projection to get optimal t-values
        t_final, _ = iterative_footpoint_projection(
            t_init, data, spline_x, spline_y,
            max_iter=5, tol=1e-10, use_second_derivative=True
        )
        
        t_values_per_section.append(t_final)
    
    return t_values_per_section


class HierarchicalLSQOptimizer(AlgebraicOptimizer):
    """
    Hierarchical Multi-Resolution B-Spline Fitting Optimizer.
    
    Starts with a coarse spline (few control points) and progressively
    refines to the target number. Most iterations happen at the coarse
    level where solves are fast, and finer levels converge quickly with
    warm-started t-values (parameters).
    
    The progression:
    1. Fit with n_ctrl=8 (fast, captures global shape)
    2. Refine to n_ctrl=12, using t-values from level 1
    3. Refine to n_ctrl=16, using t-values from level 2  
    4. Final fit at target n_ctrl, using t-values from level 3
    
    Key insight: The t-values from the coarse fit are already close to
    optimal. When we increase control points, we just need a few iterations
    to polish the fit.
    
    Example:
        >>> from spline_fitter.optimization.optimizers.hierarchical_lsq import (
        ...     HierarchicalLSQOptimizer, HierarchicalConfig
        ... )
        >>> optimizer = HierarchicalLSQOptimizer()
        >>> result = optimizer.fit(spline_config, opt_config, airfoil)
        
        # Custom levels for very fine target:
        >>> config = HierarchicalConfig(
        ...     levels=[6, 10, 15, 20],
        ...     iterations_per_level=[25, 15, 10, 5],
        ...     final_iterations=15,
        ... )
        >>> optimizer = HierarchicalLSQOptimizer(config=config)
    """
    
    def __init__(self, config: Optional[HierarchicalConfig] = None) -> None:
        """
        Initialize the hierarchical optimizer.
        
        Args:
            config: Configuration for the hierarchical fitting process.
                    Uses defaults if None.
        """
        self._config = config or HierarchicalConfig()
    
    @property
    def name(self) -> str:
        return "Hierarchical LSQ"
    
    def fit(
        self,
        config: "SplineConfig",
        opt_config: "OptimizationConfig",
        airfoil: "AirfoilData",
        callback: Optional[Callable[[np.ndarray, float], bool]] = None,
    ) -> RawOptimResult:
        """
        Fit splines using hierarchical multi-resolution approach.
        
        The algorithm progressively refines from coarse to fine resolution,
        using t-values from coarser levels as warm starts for finer levels.
        
        Args:
            config: Spline configuration (target num_control_points)
            opt_config: Optimization configuration
            airfoil: Airfoil data to fit
            callback: Optional callback(x, error) called after each level.
                      Return True to stop early.
                      
        Returns:
            RawOptimResult with fitted control points at target resolution
        """
        from ..models import SplineConfig, OptimizationConfig
        
        target_n_ctrl = config.num_control_points
        degree = config.degree
        continuity = config.continuity
        
        # Build the level sequence: filter out levels >= target, then append target
        active_levels = [n for n in self._config.levels if n < target_n_ctrl]
        active_iters = self._config.iterations_per_level[:len(active_levels)]
        
        # Add target level
        all_levels = active_levels + [target_n_ctrl]
        all_iters = active_iters + [self._config.final_iterations]
        
        # If target is <= min coarse level, just do a direct fit at target
        if not active_levels:
            # No coarse levels, just fit at target resolution
            varpro = VarProLSQOptimizer(config=self._config.varpro_config)
            level_opt_config = OptimizationConfig(
                optimizer=opt_config.optimizer,
                metric=opt_config.metric,
                max_iterations=self._config.final_iterations,
                smoothing_factor=opt_config.smoothing_factor,
                seed=opt_config.seed,
                early_stop_patience=opt_config.early_stop_patience,
                relative_tolerance=opt_config.relative_tolerance,
                optimize_le_position=opt_config.optimize_le_position,
                custom_parameters=opt_config.custom_parameters,
            )
            return varpro.fit(config, level_opt_config, airfoil, callback)
        
        # Get sections for t-value extraction
        sections = [list(sec) for sec in airfoil.sections]
        
        # Track total iterations across all levels
        total_iterations = 0
        current_t_values: Optional[List[np.ndarray]] = None
        current_result: Optional[RawOptimResult] = None
        
        for level_idx, (n_ctrl_level, max_iter_level) in enumerate(zip(all_levels, all_iters)):
            is_first_level = (level_idx == 0)
            is_final_level = (level_idx == len(all_levels) - 1)
            
            # Create SplineConfig for this level
            level_spline_config = SplineConfig(
                degree=degree,
                num_control_points=n_ctrl_level,
                num_sections=config.num_sections,
                continuity=continuity,
                bbox_scale=config.bbox_scale,
            )
            
            # Create OptimizationConfig for this level
            level_opt_config = OptimizationConfig(
                optimizer=opt_config.optimizer,
                metric=opt_config.metric,
                max_iterations=max_iter_level,
                smoothing_factor=opt_config.smoothing_factor,
                seed=opt_config.seed,
                early_stop_patience=opt_config.early_stop_patience,
                relative_tolerance=opt_config.relative_tolerance,
                optimize_le_position=opt_config.optimize_le_position,
                # Use warm-started t-values from previous level (except first)
                custom_parameters=current_t_values,
            )
            
            # Choose optimizer for this level
            if is_first_level and self._config.use_direct_init:
                # Use centripetal ConstrainedLSQ for fastest possible initialization
                optimizer = ConstrainedLSQOptimizer(parameterization=Parameterization.CENTRIPETAL)
                level_result = optimizer.fit(level_spline_config, level_opt_config, airfoil)
            else:
                # Use VarPro with warm-started t-values
                varpro = VarProLSQOptimizer(config=self._config.varpro_config)
                level_result = varpro.fit(
                    level_spline_config, level_opt_config, airfoil,
                    callback=callback if is_final_level else None,
                )
            
            current_result = level_result
            total_iterations += level_result.nit
            
            # Extract t-values for next level (unless this is the final level)
            if not is_final_level:
                current_t_values = _extract_t_values_from_result(
                    level_result, sections, n_ctrl_level, degree
                )
            
            # Callback at end of each level (not called during VarPro for non-final)
            if callback is not None and not is_final_level:
                try:
                    if callback(level_result.x, level_result.fun):
                        # Early stop requested
                        break
                except Exception:
                    pass
        
        # Return the final result with updated iteration count
        if current_result is None:
            # Should never happen, but handle gracefully
            raise RuntimeError("Hierarchical optimization produced no result")
        
        # Optional GN polish step for high precision
        if self._config.gn_polish_iterations > 0 and current_result is not None:
            try:
                from .gn_varpro import GNVarProOptimizer, GNVarProConfig
                
                # Extract t-values from final result for warm start
                final_t_values = _extract_t_values_from_result(
                    current_result, sections, target_n_ctrl, degree
                )
                
                # Create GN VarPro config with limited iterations
                gn_config = GNVarProConfig(
                    max_iterations=self._config.gn_polish_iterations,
                )
                
                # Run GN polish
                gn_opt_config = OptimizationConfig(
                    optimizer=opt_config.optimizer,
                    metric=opt_config.metric,
                    max_iterations=self._config.gn_polish_iterations,
                    custom_parameters=final_t_values,
                )
                
                gn_optimizer = GNVarProOptimizer(config=gn_config)
                polish_result = gn_optimizer.fit(config, gn_opt_config, airfoil, callback)
                
                # Use polished result if it's better
                if polish_result.fun < current_result.fun:
                    current_result = RawOptimResult(
                        x=polish_result.x,
                        fun=polish_result.fun,
                        nit=total_iterations + polish_result.nit,
                        section_control_points=polish_result.section_control_points,
                    )
                    total_iterations += polish_result.nit
            except ImportError:
                pass  # GN VarPro not available, skip polish
            except Exception:
                pass  # Any error in polish, use hierarchical result
        
        return RawOptimResult(
            x=current_result.x,
            fun=current_result.fun,
            nit=total_iterations,
            section_control_points=current_result.section_control_points,
        )
    
    def fit_with_diagnostics(
        self,
        config: "SplineConfig",
        opt_config: "OptimizationConfig",
        airfoil: "AirfoilData",
    ) -> Tuple[RawOptimResult, List[dict]]:
        """
        Fit splines and return per-level diagnostic information.
        
        This is useful for understanding the hierarchical progression
        and tuning the configuration.
        
        Args:
            config: Spline configuration (target num_control_points)
            opt_config: Optimization configuration
            airfoil: Airfoil data to fit
            
        Returns:
            Tuple of (final_result, level_diagnostics)
            - final_result: RawOptimResult at target resolution
            - level_diagnostics: List of dicts with per-level info:
                - n_ctrl: Control points at this level
                - iterations: Iterations used at this level
                - error: Final error at this level
                - time_ms: Time in milliseconds (if available)
        """
        import time
        from ..models import SplineConfig, OptimizationConfig
        
        target_n_ctrl = config.num_control_points
        degree = config.degree
        continuity = config.continuity
        
        # Build the level sequence
        active_levels = [n for n in self._config.levels if n < target_n_ctrl]
        active_iters = self._config.iterations_per_level[:len(active_levels)]
        all_levels = active_levels + [target_n_ctrl]
        all_iters = active_iters + [self._config.final_iterations]
        
        sections = [list(sec) for sec in airfoil.sections]
        current_t_values: Optional[List[np.ndarray]] = None
        current_result: Optional[RawOptimResult] = None
        diagnostics: List[dict] = []
        total_iterations = 0
        
        for level_idx, (n_ctrl_level, max_iter_level) in enumerate(zip(all_levels, all_iters)):
            is_first_level = (level_idx == 0)
            is_final_level = (level_idx == len(all_levels) - 1)
            
            level_spline_config = SplineConfig(
                degree=degree,
                num_control_points=n_ctrl_level,
                num_sections=config.num_sections,
                continuity=continuity,
                bbox_scale=config.bbox_scale,
            )
            
            level_opt_config = OptimizationConfig(
                optimizer=opt_config.optimizer,
                metric=opt_config.metric,
                max_iterations=max_iter_level,
                smoothing_factor=opt_config.smoothing_factor,
                seed=opt_config.seed,
                early_stop_patience=opt_config.early_stop_patience,
                relative_tolerance=opt_config.relative_tolerance,
                optimize_le_position=opt_config.optimize_le_position,
                custom_parameters=current_t_values,
            )
            
            start_time = time.perf_counter()
            
            if is_first_level and self._config.use_direct_init:
                optimizer = ConstrainedLSQOptimizer(parameterization=Parameterization.CENTRIPETAL)
                level_result = optimizer.fit(level_spline_config, level_opt_config, airfoil)
            else:
                varpro = VarProLSQOptimizer(config=self._config.varpro_config)
                level_result = varpro.fit(level_spline_config, level_opt_config, airfoil)
            
            elapsed_ms = (time.perf_counter() - start_time) * 1000
            
            diagnostics.append({
                'level': level_idx,
                'n_ctrl': n_ctrl_level,
                'iterations': level_result.nit,
                'error': level_result.fun,
                'time_ms': elapsed_ms,
                'is_warm_started': not is_first_level,
            })
            
            current_result = level_result
            total_iterations += level_result.nit
            
            if not is_final_level:
                current_t_values = _extract_t_values_from_result(
                    level_result, sections, n_ctrl_level, degree
                )
        
        if current_result is None:
            raise RuntimeError("Hierarchical optimization produced no result")
        
        final_result = RawOptimResult(
            x=current_result.x,
            fun=current_result.fun,
            nit=total_iterations,
            section_control_points=current_result.section_control_points,
        )
        
        return final_result, diagnostics
