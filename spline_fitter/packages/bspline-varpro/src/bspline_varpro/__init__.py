"""Constrained B-spline curve fitting by Levenberg-Marquardt variable projection."""

from .basis import (
    averaged_knots,
    basis_derivative_matrix,
    basis_matrix,
    bending_energy_matrix,
    centripetal_parameters,
    clamped_knots,
    insert_knot,
    interior_knots,
    open_uniform_knots,
    validate_knots,
)
from . import airfoil, diagnostics
from .constraints import (
    ChainConstraints,
    End,
    Junction,
    build_constraints,
    end_derivative_coefficients,
    parse_junctions,
)
from .fitting import FitResult, fit
from .problem import KKTSolver, VarProProblem

__version__ = "0.3.0"

__all__ = [
    "airfoil",
    "diagnostics",
    "fit",
    "FitResult",
    "VarProProblem",
    "KKTSolver",
    "Junction",
    "End",
    "ChainConstraints",
    "parse_junctions",
    "open_uniform_knots",
    "clamped_knots",
    "interior_knots",
    "validate_knots",
    "averaged_knots",
    "insert_knot",
    "centripetal_parameters",
    "basis_matrix",
    "basis_derivative_matrix",
    "bending_energy_matrix",
    "build_constraints",
    "end_derivative_coefficients",
    "__version__",
]
