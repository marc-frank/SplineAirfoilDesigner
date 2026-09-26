"""Constrained B-spline curve fitting by Levenberg-Marquardt variable projection."""

from .basis import (
    basis_derivative_matrix,
    basis_matrix,
    bending_energy_matrix,
    centripetal_parameters,
    open_uniform_knots,
)
from . import airfoil, diagnostics
from .constraints import build_constraints, end_derivative_coefficients
from .fitting import FitResult, fit
from .problem import KKTSolver, VarProProblem

__version__ = "0.2.0"

__all__ = [
    "airfoil",
    "diagnostics",
    "fit",
    "FitResult",
    "VarProProblem",
    "KKTSolver",
    "open_uniform_knots",
    "centripetal_parameters",
    "basis_matrix",
    "basis_derivative_matrix",
    "bending_energy_matrix",
    "build_constraints",
    "end_derivative_coefficients",
    "__version__",
]
