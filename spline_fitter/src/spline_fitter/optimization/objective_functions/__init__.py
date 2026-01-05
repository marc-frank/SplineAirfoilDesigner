"""
Objective Functions Package
===========================

Optimizer wrappers and objective functions for spline fitting.
"""

from .optimization import (
    run_optimization,
    OptimizerErrorLogger,
    construct_control_points,
    generate_initial_guess,
    compute_fitting_error,
    reset_iteration_tracking,
    get_evaluation_count,
    increment_iteration,
)
from ..optimizers import RawOptimResult, EarlyStopException

__all__ = [
    "run_optimization",
    "OptimizerErrorLogger",
    "construct_control_points",
    "generate_initial_guess",
    "compute_fitting_error",
    "reset_iteration_tracking",
    "get_evaluation_count",
    "increment_iteration",
    "RawOptimResult",
    "EarlyStopException",
]
