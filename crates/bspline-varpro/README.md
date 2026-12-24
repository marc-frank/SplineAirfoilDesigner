# bspline-varpro

CAD-grade B-spline curve fitting. Given ordered points, it finds the curve
with the **fewest control points within a maximum deviation**, with
**geometric G1-G3 continuity** where sections meet, and writes it exactly to
**STEP, IGES or DXF**. Built for airfoils; works on any open planar chain.

The solver optimizes the curve parameter of every point and the control
points jointly by **variable projection**: the control points are eliminated
by an equality-constrained least-squares (KKT) solve, and the parameters and
the junction shape parameters are solved by **Levenberg-Marquardt** with the
exact reduced Jacobian. Knots are non-uniform: inserted where the deviation
is largest, moved to where they reduce the error most, and removed where not
needed.

## Example

```rust,no_run
use bspline_varpro::airfoil::{default_tolerance, Naca};
use bspline_varpro::export::{write, Units};
use bspline_varpro::{fit_to_tolerance, ChainOptions, Continuity, Junction, Silent, ToleranceOptions};

fn main() -> bspline_varpro::Result<()> {
    let points = Naca::new("2412", true)?.points(81);
    let sections = vec![points[..81].to_vec(), points[80..].to_vec()];
    let options = ToleranceOptions {
        chain: ChainOptions { continuity: Continuity::All(Junction::new(2, true)?), smoothing: 5e-16, ..Default::default() },
        ..Default::default()
    };
    let tolerance = default_tolerance(&points, None);
    let result = fit_to_tolerance(&sections, tolerance, 5, &options, &mut Silent)?;
    println!("{:?} {:?}", result.num_control_points(), result.max_deviation);
    write("naca2412.step".as_ref(), &result.curves(), 250.0, Units::Millimetre)?;
    Ok(())
}
```

## Tolerance search

1. Start with the fewest control points the junction conditions allow.
   A start count asked for is held between that and the limit.
2. Fit, measure the orthogonal deviation of every point, and refine every
   section that holds a point beyond the tolerance: uniform knots take one
   control point more, free knots a knot at each peak of the tied worst
   deviations, in the worst span that can be split at `min_knot_gap` or the
   spans tied for it (neighbouring tied
   points are one peak, so a span can take more than one, as the two
   trailing-edge ends of an outline in one section do). Repeat until every
   point is within it. A search that cannot get there, because of the limit,
   the knot spacing or the rounds, or that is stopped before, ends on the
   closest of its fits, not on its last.
3. Lower the counts (uniform knots) or remove knots (free knots, least useful
   first) in rounds from one common fit: every section tries a step down,
   the trial of least deviation within the tolerance is kept, and trials
   tied with it are taken together. Where that joint step misses the
   tolerance it counts as a miss of each of them: uniform knots try smaller
   steps, free knots the next knots.

A tie is a tie: deviations that agree to 1e-4 of their size, what the fits'
stopping test resolves, are equal and nothing picks one by its index, so no
section goes first and a symmetric outline gets a symmetric result, whichever
end its points are listed from, as far as its fits are symmetric. Where
rounding turns a fit of a symmetric outline to one side, as fits with G1 to G3
junctions at the search's weak smoothing can, the search goes on from that
fit, and one surface can end with more control points, by the order of the
points (NACA 0012, 61 points a side, two sections, G3, uniform knots, 2e-6:
7 and 9).

Every refit is the same single fit. With free placement the interior knot
positions are unknowns of its Levenberg-Marquardt loop, kept at least
`min_knot_gap` (default 0.05 of a section) apart, or less where the floors
of all a section's spans would take more than half of it (0.025 at 25
control points of degree 5); new knots are not inserted closer than
`min_knot_gap` either.

## Modules

The fits are at the crate's root: `fit`, `fit_at_spacing` (one linear solve
at the parameters of the points' spacing) and `fit_to_tolerance`, with their
options and `FitResult`. The rest is in modules:

| Module | Purpose |
|---|---|
| `basis` | Knot vectors, basis functions (sparse rows), bending energy |
| `curve` | Planar B-spline evaluation and curvature, knot insertion (Boehm) and refinement |
| `chain` | The data of a chain of sections, chain parameters, evaluation at them |
| `constraints` | Junction and end constraints `C(θ) P = d` |
| `reparam` | Softplus reparameterization of monotone parameters and of free knots |
| `diagnostics` | Orthogonal projection, fairness, junction measures |
| `airfoil` | NACA 4- and 5-digit, default tolerance, leading edge, thickness and camber, resampling (with the junctions among the points) |
| `corners` | Corners of ordered points, the smoothest curve through them, the place farthest from a point (`farthest_place`: a point, or one inserted between two that tie) |
| `export` | STEP, IGES, DXF, merging a chain into one curve |
| `mixing` | Weighted mix of chains of sections, exact, on the union of their knots |
| `numfmt` | Number formatting of the file formats |
| `quadrature` | Gauss-Legendre nodes and weights |
