# Copilot Instructions for Spline Fitter

## Project Overview
B-spline curve fitting tool for airfoil coordinates. PyQt6 GUI with SciPy optimization backends. Fits separate upper/lower splines meeting at the leading edge with configurable geometric continuity (G0-G3).

## Architecture

### Data Flow
```
io.py (parse) → geometry.py (split surfaces) → optimization/ (fit) → spline/ (evaluate) → gui/ui.py (display)
```

### Package Structure
```
src/spline_fitter/
├── __init__.py          # Package API exports
├── io.py                # Airfoil file I/O (Selig/Lednicer formats)
├── geometry.py          # Coordinate processing, splitting, arc-length
├── formatting.py        # Display formatting utilities
├── project_io.py        # Project file save/load (.asfproj)
├── optimization/        # Optimization infrastructure
│   ├── models.py        # Data structures (AirfoilData, SplineConfig, etc.)
│   ├── parallel.py      # Multiprocessing for orthogonal distance
│   └── objective_functions/
│       └── optimization.py  # Optimizer wrappers, objective function
├── spline/              # B-spline mathematics
│   ├── spline.py        # BSplineCurve2D, knot vectors, curvature
│   └── fairness.py      # Smoothness metrics, regularization
└── gui/                 # User interface
    └── ui.py            # PyQt6 main window
```

### Key Module Responsibilities
- **`optimization/models.py`**: Immutable dataclasses and enums. All state flows through these types. See `SplineConfig`, `OptimizationConfig`, `FairnessWeights`.
- **`optimization/objective_functions/optimization.py`**: Converts flat variable vectors ↔ structured control points. Handles continuity constraints in `construct_control_points()`.
- **`spline/spline.py`**: `BSplineCurve2D` wraps SciPy's BSpline for 2D parametric curves. Creates open uniform (clamped) knot vectors.
- **`optimization/parallel.py`**: Lazy-initialized process pool for orthogonal distance computation. Controlled via `AIRFOIL_MP_PROCS` env var.

### Continuity Constraints at Leading Edge
The core challenge is fitting two splines that meet smoothly. `ContinuityMode` (G0/G1/G2/G3) determines how many control points near the LE are constrained vs. optimized. See `ContinuityMode.constrained_control_points` property.

## Development Commands

```powershell
# Install for development
pip install -e ".[dev]"

# Run application
$env:PYTHONPATH = "src"; python -m spline_fitter
# Or after install: spline-fitter

# Run tests
pytest tests/

# Format & lint
black src/ tests/
ruff check src/ tests/
mypy src/
```

## Code Conventions

### Type Aliases (from `models.py`)
```python
Point2D = Tuple[float, float]
PointList = List[Point2D]
Bounds = Tuple[float, float]
```

### Dataclass Pattern
All config/data types are frozen dataclasses with validation in `__post_init__`. Example:
```python
@dataclass(frozen=True)
class SplineConfig:
    degree: int = 5
    num_control_points: int = 25
    # ... validation in __post_init__
```

### Enum Properties Pattern
Enums include domain logic as properties:
```python
class OptimizerType(Enum):
    DE = "de"
    @property
    def is_global(self) -> bool: ...
    @property
    def display_name(self) -> str: ...
```

## Key Implementation Details

### Airfoil Coordinate Format (Selig)
- Coordinates run from upper trailing edge → leading edge → lower trailing edge
- LE normalized to (0,0), TE at (1,0)
- `geometry.split_at_leading_edge()` splits into upper/lower surfaces

### Optimization Variable Layout
Variables are packed flat for scipy optimizers. `construct_control_points()` unpacks based on continuity mode. Each mode constrains different numbers of LE-adjacent control points.

### Error Metrics
- `PARAMETRIC`: Fast, samples at corresponding arc-length parameters
- `ORTHOGONAL`: Accurate, finds closest curve point for each data point (expensive)
- `ORTHOGONAL_LOCAL`: Balanced, searches local parameter neighborhood

### Fairness Regularization
Control polygon metrics (length variance, bending, bunching) + curve energy terms (curvature², curvature gradient). All scale-independent. See `fairness.py`.

## Testing
Test file: `tests/test_spline.py`. Framework: pytest. Run with `pytest tests/`.

## UI Structure
`SplineFitterWindow` uses pyqtgraph for plotting. State stored in `_airfoil`, `_fit_result`. Color scheme in `Colors` class. Settings persisted via `QSettings`.
