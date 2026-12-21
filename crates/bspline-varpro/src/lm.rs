//! Levenberg-Marquardt on the normal equations.
//!
//! Marquardt scaling with the running maximum of `diag(JᵀJ)`, Nielsen damping
//! updates and MINPACK's ftol / xtol / gtol tests. The normal equations are
//! the model's own until one fails to factor or gives a step that is no
//! number, then those of its dense Jacobian for the rest of the solve.

use nalgebra::{DMatrix, DVector};

/// A progress observer asked the solve to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

/// A least-squares model: residual and Jacobian at `x`.
pub trait Model {
    fn residual(&mut self, x: &DVector<f64>) -> Result<DVector<f64>, Stopped>;
    fn jacobian(&mut self, x: &DVector<f64>) -> Result<DMatrix<f64>, Stopped>;

    /// `(JᵀJ, Jᵀr)` at `x`, where the residual is `r`: all the solve needs
    /// of the Jacobian. A model that knows its structure can skip `J`; once
    /// what it gives fails to factor, or gives a step that is no number, the
    /// solve takes the dense Jacobian's instead ([`dense_normal_equations`]).
    fn normal_equations(&mut self, x: &DVector<f64>, r: &DVector<f64>) -> Result<(DMatrix<f64>, DVector<f64>), Stopped> {
        dense_normal_equations(self, x, r)
    }
}

/// `(JᵀJ, Jᵀr)` of the model's dense Jacobian at `x`, where the residual
/// is `r`.
fn dense_normal_equations<M: Model + ?Sized>(model: &mut M, x: &DVector<f64>, r: &DVector<f64>) -> Result<(DMatrix<f64>, DVector<f64>), Stopped> {
    let jac = model.jacobian(x)?;
    Ok((jac.transpose() * &jac, jac.transpose() * r))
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
        }
    }
}

#[derive(Debug, Clone)]
pub struct Solution {
    pub x: DVector<f64>,
    pub cost: f64,
    pub nfev: usize,
    pub status: Status,
}

const MAX_DAMPING: f64 = 1e20;
const MAX_RESTARTS: usize = 8;

/// The normal equations at `x`: the model's own, or with `dense` those of
/// its dense Jacobian.
fn linearize(model: &mut dyn Model, x: &DVector<f64>, r: &DVector<f64>, dense: bool) -> Result<(DMatrix<f64>, DVector<f64>), Stopped> {
    match dense {
        true => dense_normal_equations(model, x, r),
        false => model.normal_equations(x, r),
    }
}

/// One run until a convergence test, the damping limit or the budget.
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
fn run(model: &mut dyn Model, x0: DVector<f64>, max_nfev: Option<usize>, tolerance: f64, dense: &mut bool) -> Result<Solution, Stopped> {
    let mut x = x0;
    let mut r = model.residual(&x)?;
    let mut nfev = 1;
    let mut cost = 0.5 * r.norm_squared();
    let affordable = |nfev: usize| max_nfev.is_none_or(|m| nfev < m);

    let (mut a, mut g) = linearize(model, &x, &r, *dense)?;
    let mut scale: DVector<f64> = a.diagonal().map(|v| v.max(1e-300));
    let (mut mu, mut nu) = (1e-3, 2.0);
    let mut status = Status::Budget;
    // Whether a step was solved for since the last one taken, or the start.
    let mut solved = false;
    while affordable(nfev) {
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
                (a, g) = linearize(model, &x, &r, true)?;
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
        nfev += 1;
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
            (a, g) = linearize(model, &x, &r, *dense)?;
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
    Ok(Solution { x, cost, nfev, status })
}

/// Levenberg-Marquardt, restarted while it stops on the step test but still
/// improves: after a series of rejected steps the damping grows until the
/// step length triggers xtol in curved valleys, and a restart resets it.
/// `max_nfev` caps the residual evaluations of all runs together. Once the
/// model's normal equations failed to factor, every run takes the dense
/// Jacobian's ([`run`]).
pub fn levenberg_marquardt(model: &mut dyn Model, x0: DVector<f64>, max_nfev: Option<usize>, tolerance: f64) -> Result<Solution, Stopped> {
    let mut x = x0;
    let mut used = 0;
    let mut best = f64::INFINITY;
    let mut solution;
    let mut restarts = 0;
    let mut dense = false;
    loop {
        solution = run(model, x, max_nfev.map(|m| m - used), tolerance, &mut dense)?;
        used += solution.nfev;
        let improved = solution.cost < 0.99 * best;
        best = best.min(solution.cost);
        x = solution.x.clone();
        let budget_left = max_nfev.is_none_or(|m| used < m);
        if solution.status != Status::Step || !improved || !budget_left || restarts == MAX_RESTARTS {
            break;
        }
        restarts += 1;
    }
    solution.nfev = used;
    Ok(solution)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rosenbrock;

    impl Model for Rosenbrock {
        fn residual(&mut self, x: &DVector<f64>) -> Result<DVector<f64>, Stopped> {
            Ok(DVector::from_vec(vec![10.0 * (x[1] - x[0] * x[0]), 1.0 - x[0]]))
        }
        fn jacobian(&mut self, x: &DVector<f64>) -> Result<DMatrix<f64>, Stopped> {
            Ok(DMatrix::from_row_slice(2, 2, &[-20.0 * x[0], 10.0, -1.0, 0.0]))
        }
    }

    #[test]
    fn solves_rosenbrock() {
        let s = levenberg_marquardt(&mut Rosenbrock, DVector::from_vec(vec![-1.2, 1.0]), None, 1e-10).unwrap();
        assert!(s.status.success());
        assert!((s.x[0] - 1.0).abs() < 1e-8 && (s.x[1] - 1.0).abs() < 1e-8);
    }

    /// Rosenbrock whose own normal equations have lost their digits: the
    /// gradient is right, but the matrix is indefinite at every damping up
    /// to the limit (its diagonal, which the damping scales, is 1e-30).
    struct Unfactorable;

    impl Model for Unfactorable {
        fn residual(&mut self, x: &DVector<f64>) -> Result<DVector<f64>, Stopped> {
            Rosenbrock.residual(x)
        }
        fn jacobian(&mut self, x: &DVector<f64>) -> Result<DMatrix<f64>, Stopped> {
            Rosenbrock.jacobian(x)
        }
        fn normal_equations(&mut self, x: &DVector<f64>, r: &DVector<f64>) -> Result<(DMatrix<f64>, DVector<f64>), Stopped> {
            let jac = Rosenbrock.jacobian(x)?;
            Ok((DMatrix::from_row_slice(2, 2, &[1e-30, 1.0, 1.0, 1e-30]), jac.transpose() * r))
        }
    }

    /// Where the model's normal equations cannot be factored, the solve
    /// takes those of its dense Jacobian and goes on to the minimum. It
    /// raised the damping to its limit without a step and ended at the
    /// start, saying the step test was met.
    #[test]
    fn normal_equations_that_cannot_be_factored_give_way_to_the_dense_jacobian() {
        let s = levenberg_marquardt(&mut Unfactorable, DVector::from_vec(vec![-1.2, 1.0]), None, 1e-10).unwrap();
        assert!(s.status.success(), "{:?}", s.status);
        assert!((s.x[0] - 1.0).abs() < 1e-8 && (s.x[1] - 1.0).abs() < 1e-8, "{:?}", s.x);
    }
}
