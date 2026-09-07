# Spline Fitter

Professional B-spline curve fitting tool for airfoil coordinate data.

## Features

- **Interactive GUI** for real-time spline fitting visualization
- **Multiple optimizers**: Differential Evolution, Basin-hopping, Dual Annealing, and local methods
- **Geometric continuity**: G0, G1, G2, G3 constraints at the leading edge junction
- **Fairness regularization**: Control polygon smoothness metrics
- **Curvature visualization**: Interactive curvature comb display
- **Batch processing**: Convert entire airfoil libraries
- **Automatic GN VarPro fitting**: jointly select smoothing and control-point count
  for each airfoil using withheld-point validation. Select GN VARPRO, leave the
  automatic option checked, and press Fit. See [method and API details](docs/automatic_gn_varpro.md).

## Installation

```bash
pip install spline-fitter
```

Or for development:

```bash
git clone https://github.com/airfoil-library/spline-fitter.git
cd spline-fitter
pip install -e ".[dev]"
```

## Usage

### GUI Application

```bash
spline-fitter
# or
python -m spline_fitter
```

To launch directly from this source checkout without installing it:

```bash
python -m src.spline_fitter
```

### Programmatic API

```python
from spline_fitter import (
    SplineFitterWindow,
    BSplineCurve2D,
    create_open_uniform_knots,
    run_optimization,
)
from spline_fitter.io import parse_airfoil_data, export_spline_data

# Parse an airfoil file
filename, name, coords, precision = parse_airfoil_data("naca0012.dat")

# Run optimization (see API docs for full options)
# ...
```

## Architecture

The package is organized into focused modules:

| Module | Purpose |
| ------ | ------- |
| `models.py` | Data structures (AirfoilData, SplineConfig, etc.) |
| `spline.py` | B-spline mathematics and curve evaluation |
| `geometry.py` | Coordinate processing and geometric utilities |
| `optimization.py` | Optimizer wrappers and objective functions |
| `fairness.py` | Smoothness metrics and regularization |
| `parallel.py` | Multiprocessing for orthogonal distance computation |
| `ui.py` | PyQt6 graphical user interface |
| `io.py` | Airfoil file parsing and export |
| `formatting.py` | Display formatting utilities |

## License

MIT License
