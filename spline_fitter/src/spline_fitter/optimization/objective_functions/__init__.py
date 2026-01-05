"""
Objective Functions Package
===========================

Objective functions for spline fitting optimization.
"""

from .fitting_error import (
    compute_fitting_error,
    reset_evaluation_count,
    get_evaluation_count,
    increment_evaluation,
)

__all__ = [
    "compute_fitting_error",
    "reset_evaluation_count",
    "get_evaluation_count",
    "increment_evaluation",
]
