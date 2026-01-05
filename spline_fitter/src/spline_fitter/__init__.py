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
from .optimizers.models import (
    ContinuityMode,
    ContinuityType,
    OptimizerType,
    ErrorMetric,
    AirfoilData,
    SplineConfig,
    OptimizationConfig,
    FairnessWeights,
    FitResult,
    BoundingBox,
    IterationRecord,
    EvaluationRecord,  # Backwards compatibility alias
    OptimizationRun,
    ProjectFile,
    ProjectMetadata,
)

# Spline mathematics
from .spline.spline import (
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
from .optimization.objective_functions.optimization import (
    run_optimization,
    OptimizerErrorLogger,
    construct_control_points,
    generate_initial_guess,
    compute_fitting_error,
)

# Fairness metrics
from .spline.fairness import (
    compute_polygon_metrics,
    compute_curve_energy,
    compute_fairness_penalty,
)

# UI components
from .gui.ui import SplineFitterWindow

# Project file I/O
from .project_io import (
    save_project,
    load_project,
    create_project,
    create_project_metadata,
    create_optimization_run,
    get_run_summary,
)

__all__ = [
    # Version
    "__version__",
    "__author__",
    # Data models
    "ContinuityMode",
    "ContinuityType",
    "OptimizerType", 
    "ErrorMetric",
    "AirfoilData",
    "SplineConfig",
    "OptimizationConfig",
    "FairnessWeights",
    "FitResult",
    "BoundingBox",
    "IterationRecord",
    "EvaluationRecord",  # Backwards compatibility alias
    "OptimizationRun",
    "ProjectFile",
    "ProjectMetadata",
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
    "generate_initial_guess",
    "compute_fitting_error",
    # Fairness
    "compute_polygon_metrics",
    "compute_curve_energy",
    "compute_fairness_penalty",
    # Project I/O
    "save_project",
    "load_project",
    "create_project",
    "create_project_metadata",
    "create_optimization_run",
    "get_run_summary",
    # UI
    "SplineFitterWindow",
]
