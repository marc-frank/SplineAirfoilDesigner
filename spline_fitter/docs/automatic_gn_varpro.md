# Automatic GN VarPro fitting

Choose **GN VARPRO** and leave **Auto-select control points and smoothing**
checked, then press **Fit**. Both manual fields are disabled during automatic
selection. The degree, section split, and junction continuity remain your chosen
design constraints. Automatic selection also runs separately for each airfoil in
batch conversion. Uncheck the option to use a manual fit or parameter sweep.

The status bar reports candidates and folds and then shows the selected count,
smoothing weight, and validation RMS. Cancel stops the search and retains the
previous fit. Project files save the actual selected settings and every candidate's
score/failure; project run details show the validation result and search warnings.
The comparison plot shows the best validation RMS at each control-point count,
with the selected pair marked, so you can inspect the reason for the choice.

## What “best” means

The selected pair minimizes the mean squared geometric error on withheld data,
among the candidates that converge. Minimizing the error on the fitting points
alone rewards unnecessary flexibility and drives smoothing toward zero. Refitted
cross-validation provides a measurable objective for this airfoil. See the
[CMU lecture on model selection and cross-validation](https://www.stat.cmu.edu/~cshalizi/sml/21/lectures/15/lecture-15.html)
for the statistical rationale.

1. Split interior points into three deterministic interleaved folds on every
   section. Each interior point is withheld exactly once. Section endpoints and
   junctions are structural constraints and remain in training, so they do not
   contribute artificially small validation errors.
2. Recompute centripetal initialization using **only the training points**, then
   run the actual constrained LM/VarPro fit for every candidate/fold. Both the
   control points and data parameters are re-estimated. No full-data fit or user
   parameter array is reused in validation.
3. Measure each withheld point's shortest distance to the fitted spline between
   its adjacent training parameters. All real stationary roots and endpoints on
   the intersecting polynomial spans are checked. Restricting to the ordered
   interval prevents a match to an unrelated part of the airfoil.
4. Pool squared distances over all withheld points and folds. Choose the smallest
   score. Only numerical ties (relative tolerance 1e-8, absolute MSE 1e-24) prefer
   fewer control points; no fixed complexity penalty or one-standard-error rule is
   used. There is no target count based on a generic airfoil rule.
5. Refit the selected pair on **all** original points. The reported fit RMS remains
   data error; validation RMS is stored separately.

Points have equal weight, so the criterion follows the input's sampling density.
Fixed endpoints/junctions are assumed trustworthy. Duplicate points within a
section and too-small datasets produce clear errors instead of a fabricated
selection. Held-out validation is conditional on the chosen degree, continuity,
and section split. It estimates coordinate prediction, not aerodynamic performance
or the uncertainty in curvature between observations.

## Search and convergence

By default, every integer control-point count is tested from the minimum allowed
by degree/continuity to the number of points in the **smallest training section**.
Upper and lower surfaces share the selected count and smoothing weight, matching
the existing spline representation. No manually chosen count sets the range.

For each count, smoothing starts at `0, 1e-7, 1e-5, 1e-3, 1e-1, 10` and is refined
for two rounds around that count's best value using geometric midpoints, extending
outward by factors of ten at the boundaries. Zero is evaluated explicitly. These
are search locations, not recommended smoothing values. This is a finite search
over smoothing and a local nonlinear solve, **not a proof of the continuous global
optimum**. The complete search trace makes that limitation inspectable. Increase
`refinement_rounds` or supply denser weights when needed.

Each fold uses 120 LM residual evaluations initially at a tolerance of 1e-8. If it
does not converge, it continues from its fitted parameters with another 480
evaluations. Failed or still-unconverged candidates are excluded and recorded;
if every candidate fails, the operation reports an error. The final full-data fit
uses the normal iteration limit and reports its actual convergence status.
Selection can take several minutes because it performs hundreds of separate fits.

Search warnings identify a winning count at the data-supported ceiling, an
explicitly capped count range, a winning smoothing value at its upper search
boundary, and excluded candidates. A count ceiling means the dataset cannot
validate larger models with this fold scheme, unless an explicit runtime cap was
used. A validation score used to choose a model is not an independent test-set
estimate of its future error.

## Regularized VarPro correction

The inner solve minimizes

`||N(t) P - D||² + lambda * tr(P.T S P) + reg * ||P||²`,

subject to the existing endpoint and junction constraints. `S` is the existing
normalized Gram matrix of parameter second derivatives; it is not an arc-length
curvature penalty. The outer LM residual now includes the matching penalty rows
`R P`, with `R.T R = lambda S + reg I`. Their exact derivatives are included in the
reduced Jacobian as well. Previously the outer objective omitted these rows, so
it could change parameterization to undo the inner smoothing objective. This
correction also applies to manual GN VarPro fits, which can therefore differ from
older results using the same smoothing setting.

Because the data objective is a **sum** of squares, each validation fit uses
`lambda_fold = lambda_full * N_train / N_full`. This preserves the relative
strength of smoothing when refitting on the full dataset. Stability regularization
remains the small existing `1e-12` ridge. GN VarPro now uses solver convergence
instead of GUI patience based solely on unpenalized point error, and its iteration
limit directly bounds LM residual evaluations rather than being multiplied by the
number of parameter variables.

## Python API

```python
from spline_fitter.optimization import (
    run_optimization, SplineConfig, OptimizationConfig,
    OptimizerType, FairnessWeights, AutoFitConfig,
)

# airfoil is an AirfoilData object, e.g. from geometry.create_airfoil_data.
result = run_optimization(
    SplineConfig(degree=5),
    OptimizationConfig(optimizer=OptimizerType.GN_VARPRO, auto_select=True),
    airfoil,
    FairnessWeights(),
    bounds=[],  # GN VarPro uses its algebraic constraints
    selection_progress=lambda message: print(message) or False,
)
print(result.model_selection)
print(result.section_control_points)
```

`OptimizationConfig.auto_select` defaults to `False` for compatibility with existing
API callers and old project files. The GUI enables it by default for GN VarPro.
Optional `auto_fit_config=AutoFitConfig(...)` accepts an explicit runtime cap
`max_control_points`, an exact `control_point_counts` tuple, `smoothing_weights`,
`folds`, `refinement_rounds`, `max_nfev`, and `tolerance`. For selection without a
final fit, use `select_gn_varpro_settings` directly. A `True` return from
`selection_progress` raises `SelectionCancelled`; the ordinary fitting callback
receives only the final full-data fit, whose control-point count may differ from
the original manual setting.

## Reproduce validation

From the repository, with `src` on `PYTHONPATH`:

```text
python -m pytest -q
python scripts/benchmark_auto_fit.py
```

The benchmark uses bundled AG 25 coordinates and clean/noisy NACA 0012 samples.
It writes `docs/auto_fit_benchmark.json`, including the complete search trace and
error against the known noise-free NACA curve. `--quick` checks a smaller explicit
candidate set and `--case` selects an individual benchmark. Benchmark runtimes
depend on BLAS thread settings; small dense systems are usually faster with
`OPENBLAS_NUM_THREADS=1` set before Python starts.

## Validation from this checkout

The complete search ran on September 6–7, 2026 using degree 5, two sections, fixed
junction positions, and G1 continuity. All three final full-data fits converged.
The [saved benchmark trace](auto_fit_benchmark.json) contains every candidate,
including failed or unconverged fits.

| Input | Candidates | Selected CP / section | Smoothing | Validation RMS |
| --- | ---: | ---: | ---: | ---: |
| AG 25, 160 points | 485 | 54 | 3.1623e-5 | 1.8445e-6 |
| Clean NACA 0012, 101 points | 286 | 14 | 3.1623e-8 | 6.8170e-9 |
| NACA 0012 with Gaussian y noise, sigma 2e-4 | 290 | 6 | 1e-5 | 2.1028e-4 |

AG 25 reached the data-supported upper count of 54. Its report explicitly flags
that boundary. The clean and noisy NACA searches both tested counts 6 through 34;
the different selected counts come from their validation scores. The searches
excluded 81, 34, and 43 failed/unconverged candidates respectively, so the optimum
is conditional on successful candidates and the documented numerical budget.

For the synthetic cases, a separate dense sample of the known noise-free curve
checks whether fitting the noisy observations actually recovers the intended
geometry. The reference uses the previous default **settings** (25 CP, smoothing
1e-3), with the same corrected solver in both fits:

| Input | Known-curve RMS, default settings | Known-curve RMS, automatic | Reduction |
| --- | ---: | ---: | ---: |
| Clean NACA 0012 | 6.7445e-8 | 4.3639e-9 | 93.5% |
| Noisy NACA 0012 | 1.4988e-4 | 7.6254e-5 | 49.1% |

The noisy default fit has a *smaller training error* (1.1949e-4 versus 1.7704e-4),
but is farther from the known curve. This is the overfitting distinction that a
training-error sweep misses. These are reproducible examples, not a guarantee of
the same improvement for every airfoil. The NACA searches took about 4.3 and 3.5
minutes with one BLAS thread. The AG 25 wall-clock measurement includes an
overnight pause and is marked as unsuitable for runtime comparison.

All **32 tests** pass. Coverage includes finite-difference checks of the augmented
Jacobian for G0–G3, exact constraints, held-out split coverage and isolation,
sample-count scaling of smoothing, distance minimization, rejection of failed
fits, cancellation, full-data refitting, project round-tripping, and the GUI's
live preview and validation plot. The rendered AG 25 fit and UI were also inspected.
