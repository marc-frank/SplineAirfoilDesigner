# bspline-varpro

Least-squares fitting of clamped B-spline curves to ordered points. The curve
parameter of every point and the control points are optimized jointly by
**variable projection** with a **Levenberg-Marquardt** outer solver and the exact
reduced Jacobian. It supports chains of sections with C0-C3 junction
continuity, fixed or free junctions, and bending-energy smoothing.

```bash
pip install bspline-varpro
```

Requires Python 3.9+, NumPy, and SciPy.

## Quick start

```python
import numpy as np
import bspline_varpro as bv

s = np.linspace(0, np.pi, 80)
points = np.column_stack((s, np.sin(s))) + np.random.default_rng(0).normal(0, 1e-3, (80, 2))

result = bv.fit(points, num_control_points=10, degree=3, smoothing=1e-4)

print(result.rms_error, result.success)
curve = result.curves()[0]          # scipy.interpolate.BSpline on [0, 1]
dense = curve(np.linspace(0, 1, 500))
```

### Several sections with junction continuity

Pass a list of point arrays. Each section gets its own B-spline with the same
degree, knot vector, and control-point count. Adjacent sections meet at a
junction where their parametric derivatives up to order `continuity` are equal.

```python
upper, lower = ..., ...                 # (n_upper, 2) and (n_lower, 2) arrays
result = bv.fit(
    [upper, lower],
    num_control_points=25,
    degree=5,
    continuity=2,         # C2: position, first and second derivative match
    fix_junctions=True,   # junction = last point of `upper`; False fits its position
    smoothing=1e-3,
)
result.control_points     # shape (2, 25, 2)
result.parameters         # fitted parameter of each input point, per section
```

The first point of the first section and the last point of the last section are
always interpolated. Points may have any dimension (2D or 3D curves, for example).

### Progress and cancellation

```python
def progress(control_points, rms_error):
    print(rms_error)
    return cancel_requested   # True stops the fit and returns the last state

bv.fit(points, 12, callback=progress)
```

The callback runs after every residual evaluation. After a stop, `success` is
False and `message` is `"Stopped by callback."`.

## `fit` options

| Argument | Default | Meaning |
| --- | --- | --- |
| `num_control_points` | required | Control points per section, at least `degree + 1` |
| `degree` | 3 | Spline degree |
| `continuity` | 1 | Parametric derivative order matched at junctions, 0 to `min(degree, 3)` |
| `fix_junctions` | True | Pin junctions to the data point instead of fitting them |
| `smoothing` | 1e-3 | Bending-energy weight (0 disables it) |
| `regularization` | 1e-12 | Ridge term for a well-posed linear solve |
| `initial_parameters` | centripetal | Start parameters, increasing from 0 to 1 per section |
| `max_nfev` | 200 | Residual evaluation budget |
| `tolerance` | 1e-10 | `ftol`, `xtol`, and `gtol` of the solver |
| `exact_jacobian` | True | Analytic reduced Jacobian, or finite differences if False |
| `verbose` | 0 | Passed to `scipy.optimize.least_squares` |

`FitResult` contains `control_points`, `parameters`, `knots`, `degree`,
`rms_error` (data error only, without the smoothing penalty), `nfev`, `success`,
and `message`. `curves()` returns one `scipy.interpolate.BSpline` per section.

The lower-level `VarProProblem` exposes the reduced residual and Jacobian, and
the optimal control points as functions of the parameters, for use with your own
solver. The basis, knot, and constraint helpers are exported as well.

## Method

For data `D`, parameters `t`, and control points `P`, the fit minimizes

```
||N(t) P - D||² + lambda * P' S P + reg * ||P||²    subject to  C P = d
```

where `N(t)` is the B-spline basis matrix, `S` is the Gram matrix of basis
second derivatives (normalized to trace = number of control points), and `C P = d`
encodes the endpoint, junction, and continuity constraints.

- **Variable projection.** `P` enters linearly. For fixed `t`, the optimal
  `P*(t)` comes from one LU-factored KKT system, leaving a reduced problem in `t`
  alone. The reduced residual includes the penalty rows `R P*(t)` with
  `R'R = lambda S + reg I`, so the outer objective equals the inner one.
- **Exact reduced Jacobian.** `dr/dt_j` contains the direct term (point `j`
  moving along the curve) and the coupling term through `dP*/dt_j`, obtained by
  differentiating the KKT system. All sensitivities come from one batched solve
  with the existing factorization.
- **Monotone parameters.** Each section's parameters are normalized cumulative
  sums of `softplus(eta)`. Unconstrained Levenberg-Marquardt
  (`scipy.optimize.least_squares(method="lm")`) can therefore optimize `eta`
  while the parameters stay ordered and the section ends stay at 0 and 1.

## Limitations

- The objective is nonconvex in the parameters. The solver converges to a local
  minimum near its starting parameterization. Centripetal starts work well for
  typical data, but a poor start can converge to a visibly worse fit. Pass
  `initial_parameters` from a previous fit or coarser model to warm-start.
- Without smoothing, parameters are weakly determined in flat regions. Results
  can then depend on floating-point rounding. A small `smoothing` makes fits
  better conditioned and reproducible.
- Within a section, parameter gaps can collapse to zero, making points share a
  parameter value. Their order is never reversed.
- The penalty uses the parametric second derivative, not arc-length curvature.
- All sections share one uniform clamped knot vector and control-point count.
  Closed or periodic curves are not supported.
- Control-point count and smoothing weight are chosen by the caller. The library
  does not select them automatically.

## References

- G. H. Golub and V. Pereyra, "The Differentiation of Pseudo-Inverses and
  Nonlinear Least Squares Problems Whose Variables Separate", SIAM J. Numer.
  Anal. 10 (1973).
- L. Kaufman, "A variable projection method for solving separable nonlinear
  least squares problems", BIT 15 (1975).
- D. P. O'Leary and B. W. Rust, "Variable projection for nonlinear least
  squares problems", Comput. Optim. Appl. 54 (2013).

## License

MIT
