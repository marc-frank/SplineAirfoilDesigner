//! Levenberg-Marquardt on the normal equations.
//!
//! Marquardt scaling with the running maximum of `diag(JᵀJ)`, Nielsen damping
//! updates and MINPACK's ftol / xtol / gtol tests. The normal equations are
//! the model's own until one fails to factor or gives a step that is no
//! number, then those of its dense Jacobian for the rest of the solve.

use nalgebra::{DMatrix, DVector};

use crate::STOPPED;

/// A least-squares model: residual and Jacobian at `x`.
pub trait Model {
    /// The residual, and whether the solve is to stop with this evaluation.
    fn residual(&mut self, x: &DVector<f64>) -> (DVector<f64>, bool);
    fn jacobian(&mut self, x: &DVector<f64>) -> DMatrix<f64>;

    /// `(JᵀJ, Jᵀr)` at `x`, where the residual is `r`: all the solve needs
    /// of the Jacobian. A model that knows its structure can skip `J`; once
    /// what it gives fails to factor, or gives a step that is no number, the
    /// solve takes the dense Jacobian's instead ([`dense_normal_equations`]).
    fn normal_equations(&mut self, x: &DVector<f64>, r: &DVector<f64>) -> (DMatrix<f64>, DVector<f64>) {
        dense_normal_equations(self, x, r)
    }
}

/// `(JᵀJ, Jᵀr)` of the model's dense Jacobian at `x`, where the residual
/// is `r`.
fn dense_normal_equations<M: Model + ?Sized>(model: &mut M, x: &DVector<f64>, r: &DVector<f64>) -> (DMatrix<f64>, DVector<f64>) {
    let jac = model.jacobian(x);
    (jac.transpose() * &jac, jac.transpose() * r)
}

/// Why a solve ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    NotFinite,
    Budget,
    Gradient,
    Cost,
    Step,
    /// The damping reached its limit with no step solved for since the last
    /// one taken (or the start): every factorization of the damped normal
    /// equations failed, or gave a step that is no number.
    Unsolved,
    /// The model asked for the stop.
    Stopped,
}

impl Status {
    pub fn success(self) -> bool {
        matches!(self, Status::Gradient | Status::Cost | Status::Step)
    }

    pub fn message(self) -> &'static str {
        match self {
            Status::NotFinite => "The residual or Jacobian is not finite.",
            Status::Budget => "The maximum number of function evaluations is exceeded.",
            Status::Gradient => "`gtol` termination condition is satisfied.",
            Status::Cost => "`ftol` termination condition is satisfied.",
            Status::Step => "`xtol` termination condition is satisfied.",
            Status::Unsolved => "The damped normal equations could not be solved for a step.",
            Status::Stopped => STOPPED,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Solution {
    /// The last point taken; of a stopped solve the point of the lowest
    /// cost evaluated.
    pub x: DVector<f64>,
    /// Residual evaluations of all runs.
    pub nfev: usize,
    pub status: Status,
}

/// The model asked the solve to stop.
struct Stopped;

/// The model with what the solve keeps of its evaluations.
struct Evaluations<'a> {
    model: &'a mut dyn Model,
    max_nfev: Option<usize>,
    nfev: usize,
    /// Cost (`rᵀr`) and place of the lowest-cost point evaluated.
    best: Option<(f64, DVector<f64>)>,
}

impl Evaluations<'_> {
    fn residual(&mut self, x: &DVector<f64>) -> Result<DVector<f64>, Stopped> {
        let (r, stop) = self.model.residual(x);
        self.nfev += 1;
        let cost = r.norm_squared();
        if self.best.as_ref().is_none_or(|(c, _)| cost < *c) {
            self.best = Some((cost, x.clone()));
        }
        if stop {
            Err(Stopped)
        } else {
            Ok(r)
        }
    }

    /// The normal equations at `x`: the model's own, or with `dense` those
    /// of its dense Jacobian.
    fn linearize(&mut self, x: &DVector<f64>, r: &DVector<f64>, dense: bool) -> (DMatrix<f64>, DVector<f64>) {
        match dense {
            true => dense_normal_equations(self.model, x, r),
            false => self.model.normal_equations(x, r),
        }
    }

    /// Whether the budget holds another evaluation.
    fn affordable(&self) -> bool {
        self.max_nfev.is_none_or(|m| self.nfev < m)
    }
}

const MAX_DAMPING: f64 = 1e20;
const MAX_RESTARTS: usize = 8;

/// One run until a convergence test, the damping limit or the budget: the
/// last point taken, its cost and why the run ended.
/// `dense` says whether the normal equations come from the dense Jacobian:
/// the model's own can lose their digits where they are formed by
/// subtracting large terms (VarPro without smoothing and with about as
/// many control points as points, or Bezier curves of high degree), and
/// then fail to factor at all but the largest dampings, or at all. At the
/// first that fails to factor, or gives a step that is no number, the run
/// takes the dense Jacobian's at the same point and damping, and so does
/// the rest of the solve; only where those fail too does the damping grow,
/// which for a finite Jacobian makes them positive definite (`scale` is at
/// least their diagonal).
fn run(model: &mut Evaluations, x0: DVector<f64>, tolerance: f64, dense: &mut bool) -> Result<(DVector<f64>, f64, Status), Stopped> {
    let mut x = x0;
    let mut r = model.residual(&x)?;
    let mut cost = 0.5 * r.norm_squared();

    let (mut a, mut g) = model.linearize(&x, &r, *dense);
    let mut scale: DVector<f64> = a.diagonal().map(|v| v.max(1e-300));
    let (mut mu, mut nu) = (1e-3, 2.0);
    let mut status = Status::Budget;
    // Whether a step was solved for since the last one taken, or the start.
    let mut solved = false;
    while model.affordable() {
        if !(cost.is_finite() && a.iter().all(|v| v.is_finite()) && g.iter().all(|v| v.is_finite())) {
            status = Status::NotFinite;
            break;
        }
        let r_norm = (2.0 * cost).sqrt();
        let max_cosine = (0..g.len())
            .map(|j| {
                let column = a[(j, j)].max(0.0).sqrt();
                if column > 0.0 {
                    g[j].abs() / (column * r_norm)
                } else {
                    0.0
                }
            })
            .fold(0.0, f64::max);
        if r_norm == 0.0 || max_cosine <= tolerance {
            status = Status::Gradient;
            break;
        }
        let mut damped = a.clone();
        for j in 0..scale.len() {
            damped[(j, j)] += mu * scale[j];
        }
        let step = damped.cholesky().map(|c| -c.solve(&g)).filter(|s| s.iter().all(|v| v.is_finite()));
        let Some(step) = step else {
            if !*dense {
                *dense = true;
                (a, g) = model.linearize(&x, &r, true);
                scale = a.diagonal().map(|v| v.max(1e-300));
                continue;
            }
            mu *= nu;
            nu *= 2.0;
            if mu > MAX_DAMPING {
                status = if solved { Status::Step } else { Status::Unsolved };
                break;
            }
            continue;
        };
        solved = true;
        let root = scale.map(f64::sqrt);
        if root.component_mul(&step).norm() <= tolerance * (tolerance + root.component_mul(&x).norm()) {
            status = Status::Step;
            break;
        }
        let x_new = &x + &step;
        let r_new = model.residual(&x_new)?;
        let cost_new = 0.5 * r_new.norm_squared();
        let predicted = -(g.dot(&step) + 0.5 * step.dot(&(&a * &step)));
        let rho = if predicted > 0.0 { (cost - cost_new) / predicted } else { -1.0 };
        if rho > 0.0 && cost_new.is_finite() {
            let actual = if cost > 0.0 { (cost - cost_new) / cost } else { 0.0 };
            x = x_new;
            r = r_new;
            cost = cost_new;
            if actual <= tolerance && predicted / cost.max(1e-300) <= tolerance {
                status = Status::Cost;
                break;
            }
            (a, g) = model.linearize(&x, &r, *dense);
            solved = false;
            scale = scale.zip_map(&a.diagonal(), f64::max);
            mu *= (1.0 / 3.0f64).max(1.0 - (2.0 * rho - 1.0).powi(3));
            nu = 2.0;
        } else {
            mu *= nu;
            nu *= 2.0;
            if mu > MAX_DAMPING {
                status = Status::Step;
                break;
            }
        }
    }
    Ok((x, cost, status))
}

/// Levenberg-Marquardt, restarted while it stops on the step test but still
/// improves: after a series of rejected steps the damping grows until the
/// step length triggers xtol in curved valleys, and a restart resets it.
/// `max_nfev` caps the residual evaluations of all runs together. Once the
/// model's normal equations failed to factor, every run takes the dense
/// Jacobian's ([`run`]). A stop the model asks for ends the solve at the
/// best point evaluated.
pub fn levenberg_marquardt(model: &mut dyn Model, x0: DVector<f64>, max_nfev: Option<usize>, tolerance: f64) -> Solution {
    let mut model = Evaluations { model, max_nfev, nfev: 0, best: None };
    let mut x = x0;
    let mut best = f64::INFINITY;
    let mut restarts = 0;
    let mut dense = false;
    let status = loop {
        let Ok((end, cost, status)) = run(&mut model, x, tolerance, &mut dense) else {
            x = model.best.expect("a stop comes with an evaluation").1;
            break Status::Stopped;
        };
        x = end;
        let improved = cost < 0.99 * best;
        best = best.min(cost);
        if status != Status::Step || !improved || !model.affordable() || restarts == MAX_RESTARTS {
            break status;
        }
        restarts += 1;
    };
    Solution { x, nfev: model.nfev, status }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rosenbrock;

    impl Model for Rosenbrock {
        fn residual(&mut self, x: &DVector<f64>) -> (DVector<f64>, bool) {
            (DVector::from_vec(vec![10.0 * (x[1] - x[0] * x[0]), 1.0 - x[0]]), false)
        }
        fn jacobian(&mut self, x: &DVector<f64>) -> DMatrix<f64> {
            DMatrix::from_row_slice(2, 2, &[-20.0 * x[0], 10.0, -1.0, 0.0])
        }
    }

    #[test]
    fn solves_rosenbrock() {
        let s = levenberg_marquardt(&mut Rosenbrock, DVector::from_vec(vec![-1.2, 1.0]), None, 1e-10);
        assert!(s.status.success());
        assert!((s.x[0] - 1.0).abs() < 1e-8 && (s.x[1] - 1.0).abs() < 1e-8);
    }

    /// Rosenbrock whose own normal equations have lost their digits: the
    /// gradient is right, but the matrix is indefinite at every damping up
    /// to the limit (its diagonal, which the damping scales, is 1e-30).
    struct Unfactorable;

    impl Model for Unfactorable {
        fn residual(&mut self, x: &DVector<f64>) -> (DVector<f64>, bool) {
            Rosenbrock.residual(x)
        }
        fn jacobian(&mut self, x: &DVector<f64>) -> DMatrix<f64> {
            Rosenbrock.jacobian(x)
        }
        fn normal_equations(&mut self, x: &DVector<f64>, r: &DVector<f64>) -> (DMatrix<f64>, DVector<f64>) {
            (DMatrix::from_row_slice(2, 2, &[1e-30, 1.0, 1.0, 1e-30]), Rosenbrock.jacobian(x).transpose() * r)
        }
    }

    /// Where the model's normal equations cannot be factored, the solve
    /// takes those of its dense Jacobian and goes on to the minimum. It
    /// raised the damping to its limit without a step and ended at the
    /// start, saying the step test was met.
    #[test]
    fn normal_equations_that_cannot_be_factored_give_way_to_the_dense_jacobian() {
        let s = levenberg_marquardt(&mut Unfactorable, DVector::from_vec(vec![-1.2, 1.0]), None, 1e-10);
        assert!(s.status.success(), "{:?}", s.status);
        assert!((s.x[0] - 1.0).abs() < 1e-8 && (s.x[1] - 1.0).abs() < 1e-8, "{:?}", s.x);
    }

    /// Rosenbrock that asks for a stop at its `stop`-th evaluation, and
    /// keeps the points evaluated.
    struct StopsAt {
        stop: usize,
        seen: Vec<DVector<f64>>,
    }

    impl Model for StopsAt {
        fn residual(&mut self, x: &DVector<f64>) -> (DVector<f64>, bool) {
            self.seen.push(x.clone());
            (Rosenbrock.residual(x).0, self.seen.len() == self.stop)
        }
        fn jacobian(&mut self, x: &DVector<f64>) -> DMatrix<f64> {
            Rosenbrock.jacobian(x)
        }
    }

    /// A stopped solve counts the evaluation it stopped with and gives the
    /// best point evaluated, that one included, wherever it is stopped: a
    /// step Rosenbrock's valley makes worse is among the first ten.
    #[test]
    fn a_stopped_solve_ends_at_its_best_point() {
        let mut worse = 0;
        for stop in 1..=10 {
            let mut model = StopsAt { stop, seen: vec![] };
            let s = levenberg_marquardt(&mut model, DVector::from_vec(vec![-1.2, 1.0]), None, 1e-10);
            assert_eq!((s.nfev, s.status, s.status.success(), s.status.message()), (stop, Status::Stopped, false, STOPPED));
            let cost = |x: &DVector<f64>| Rosenbrock.residual(x).0.norm_squared();
            let least = model.seen.iter().map(cost).fold(f64::INFINITY, f64::min);
            assert_eq!(cost(&s.x), least);
            worse += usize::from(cost(&model.seen[stop - 1]) > least);
        }
        assert!(worse > 0);
    }
}
