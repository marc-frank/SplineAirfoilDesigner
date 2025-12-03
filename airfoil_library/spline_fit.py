#!/usr/bin/env python3
"""
Backward-Compatibility Wrapper
==============================

This module provides backward compatibility for code that imports from
the old monolithic spline_fit.py file.

The actual implementation has been refactored into the `spline_fitter` package.
See `spline_fitter/` for the new modular structure:

    spline_fitter/
        __init__.py     Package exports
        models.py       Data structures
        spline.py       B-spline mathematics
        geometry.py     Coordinate processing
        optimization.py Fitting engine
        fairness.py     Regularization metrics
        parallel.py     Multiprocessing utilities
        ui.py           PyQt6 GUI
        formatting.py   Display utilities
        __main__.py     CLI entry point

To run the application:
    python -m spline_fitter

Or directly:
    python spline_fit.py
"""

import sys
import warnings

# Emit a deprecation warning when importing from this file directly
warnings.warn(
    "Importing from 'spline_fit' is deprecated. "
    "Use 'from spline_fitter import ...' instead.",
    DeprecationWarning,
    stacklevel=2,
)

# Re-export everything from the new package for backward compatibility
from spline_fitter import *  # noqa: F401, F403
from spline_fitter.ui import SplineFitterWindow
from spline_fitter.models import (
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
from spline_fitter.spline import BSplineCurve2D, create_open_uniform_knots
from spline_fitter.geometry import (
    find_leading_edge_index,
    split_at_leading_edge,
    create_airfoil_data,
    compute_arc_length_parameters,
)
from spline_fitter.optimization import (
    run_optimization,
    OptimizerErrorLogger,
)


def main():
    """Run the Spline Fitter GUI application."""
    from PyQt6.QtWidgets import QApplication
    
    app = QApplication(sys.argv)
    window = SplineFitterWindow()
    window.show()
    sys.exit(app.exec())


# Maintain backward compatibility for direct execution
if __name__ == "__main__":
    main()
