"""
Variable Projection Optimizer
=============================

Adapter from the app's optimizer interface to the ``bspline-varpro`` library,
which fits the B-spline sections by Levenberg-Marquardt variable projection.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Callable, Optional, TYPE_CHECKING

import numpy as np
import bspline_varpro

from .base import AlgebraicOptimizer, RawOptimResult

if TYPE_CHECKING:
    from ..models import AirfoilData, OptimizationConfig, SplineConfig


@dataclass
class GNVarProConfig:
    """
    Configuration for the variable projection optimizer.

    Attributes:
        max_iterations: Residual evaluation limit when the optimization config sets none
        regularization: Tikhonov regularization for numerical stability
        smoothing_weight: Weight for bending energy regularization
        use_exact_jacobian: If True, compute exact Jacobian; else use finite diff
        verbose: Verbosity level (0=silent, 1=summary, 2=per-iteration)
        max_nfev: Residual evaluation limit overriding both iteration settings
        tolerance: Solver ftol/xtol/gtol
    """
    max_iterations: int = 50
    regularization: float = 1e-12
    smoothing_weight: float = 1e-3
    use_exact_jacobian: bool = True
    verbose: int = 0
    max_nfev: Optional[int] = None
    tolerance: float = 1e-10


@dataclass
class GNVarProOptimizer(AlgebraicOptimizer):
    """
    Levenberg-Marquardt variable projection optimizer for B-spline fitting.

    Example:
        >>> optimizer = GNVarProOptimizer(config=GNVarProConfig(max_iterations=30))
        >>> result = optimizer.fit(spline_config, opt_config, airfoil)
    """

    config: GNVarProConfig = field(default_factory=GNVarProConfig)

    @property
    def name(self) -> str:
        return "VarPro LM"

    def fit(
        self,
        spline_config: "SplineConfig",
        opt_config: "OptimizationConfig",
        airfoil: "AirfoilData",
        callback: Optional[Callable[[np.ndarray, float], bool]] = None,
    ) -> RawOptimResult:
        """
        Fit splines using variable projection.

        Args:
            spline_config: Spline configuration
            opt_config: Optimization configuration
            airfoil: Airfoil data to fit
            callback: Optional callback(x, error) called on every residual
                      evaluation. Return True to stop early.

        Returns:
            RawOptimResult with fitted control points and error
        """
        from ..engine import increment_evaluation

        def on_evaluation(control_points: np.ndarray, rms_error: float) -> bool:
            increment_evaluation()
            return callback is not None and bool(callback(control_points.ravel(), rms_error))

        max_iters = (opt_config.max_iterations if opt_config.max_iterations > 0
                     else self.config.max_iterations)
        result = bspline_varpro.fit(
            [np.array(sec, dtype=np.float64) for sec in airfoil.sections],
            num_control_points=spline_config.num_control_points,
            degree=spline_config.degree,
            continuity=int(spline_config.continuity.name[1]),
            fix_junctions=not opt_config.optimize_le_position,
            smoothing=self.config.smoothing_weight,
            regularization=self.config.regularization,
            initial_parameters=opt_config.custom_parameters,
            max_nfev=self.config.max_nfev or max_iters,
            tolerance=self.config.tolerance,
            exact_jacobian=self.config.use_exact_jacobian,
            verbose=self.config.verbose,
            callback=on_evaluation,
        )

        return RawOptimResult(
            x=result.control_points.ravel(),
            fun=result.rms_error,
            nit=result.nfev,
            section_control_points=[
                [(float(x), float(y)) for x, y in section] for section in result.control_points
            ],
            parameters=result.parameters,
            success=result.success,
            message=result.message,
        )
