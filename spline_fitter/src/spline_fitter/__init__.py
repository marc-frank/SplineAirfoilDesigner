"""
Airfoil Spline Fitter
=====================

A professional-grade tool for fitting B-spline curves to airfoil coordinate data.

This package provides:
    - Interactive GUI for airfoil spline fitting with real-time visualization
    - Multiple optimizer backends (Differential Evolution, Basin-hopping, local methods)
    - Configurable geometric continuity constraints (G0, G1, G2, G3) at the leading edge
    - Fairness regularization for aesthetically pleasing control point distributions
    - Batch processing capabilities for converting entire airfoil libraries

Architecture
------------
The package is organized into focused modules:

    models          Data structures (AirfoilData, SplineConfig, etc.)
    spline          Core B-spline mathematics and curve evaluation
    geometry        Coordinate processing and geometric utilities
    optimization    Optimizer wrappers, objectives, and error logging
    fairness        Smoothness metrics and regularization terms
    parallel        Multiprocessing utilities for orthogonal distance computation
    ui              PyQt6-based graphical user interface
    formatting      Display formatting utilities

Example
-------
To run the GUI application:

    python -m spline_fitter

Or programmatically:

    from spline_fitter.ui import SplineFitterWindow
    from PyQt6.QtWidgets import QApplication
    import sys
    
    app = QApplication(sys.argv)
    window = SplineFitterWindow()
    window.show()
    app.exec()
"""

__version__ = "2.0.0"
__author__ = "Airfoil Library Project"

# Core data models
from .models import (
    ContinuityMode,
    OptimizerType,
    ErrorMetric,
    AirfoilData,
    SplineConfig,
    OptimizationConfig,
    FairnessWeights,
    FitResult,
    BoundingBox,
    EvaluationRecord,
)

# Spline mathematics
from .spline import (
    BSplineCurve2D,
    create_open_uniform_knots,
    compute_signed_curvature,
    compute_curvature_derivative,
    compute_arc_length,
)

# Geometry utilities
from .geometry import (
    find_leading_edge_index,
    split_at_leading_edge,
    split_into_sections,
    create_airfoil_data,
    compute_arc_length_parameters,
    interpolate_along_polyline,
    compute_bounding_box,
    compute_optimization_bounds,
)

# Optimization engine
from .optimization import (
    run_optimization,
    OptimizerErrorLogger,
    construct_control_points,
    construct_control_points_n,
    generate_initial_guess,
    generate_initial_guess_n,
    compute_fitting_error,
    compute_fitting_error_n,
)

# Fairness metrics
from .fairness import (
    compute_polygon_metrics,
    compute_curve_energy,
    compute_fairness_penalty,
    compute_fairness_penalty_n,
)

# UI components
from .ui import SplineFitterWindow

__all__ = [
    # Version
    "__version__",
    "__author__",
    # Data models
    "ContinuityMode",
    "OptimizerType", 
    "ErrorMetric",
    "AirfoilData",
    "SplineConfig",
    "OptimizationConfig",
    "FairnessWeights",
    "FitResult",
    "BoundingBox",
    "EvaluationRecord",
    # Spline math
    "BSplineCurve2D",
    "create_open_uniform_knots",
    "compute_signed_curvature",
    "compute_curvature_derivative",
    "compute_arc_length",
    # Geometry
    "find_leading_edge_index",
    "split_at_leading_edge",
    "split_into_sections",
    "create_airfoil_data",
    "compute_arc_length_parameters",
    "interpolate_along_polyline",
    "compute_bounding_box",
    "compute_optimization_bounds",
    # Optimization
    "run_optimization",
    "OptimizerErrorLogger",
    "construct_control_points",
    "construct_control_points_n",
    "generate_initial_guess",
    "generate_initial_guess_n",
    "compute_fitting_error",
    "compute_fitting_error_n",
    # Fairness
    "compute_polygon_metrics",
    "compute_curve_energy",
    "compute_fairness_penalty",
    "compute_fairness_penalty_n",
    # UI
    "SplineFitterWindow",
]
