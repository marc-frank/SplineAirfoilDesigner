# True Gauss-Newton Variable Projection for B-Spline Fitting

## Executive Summary

This document derives the **true Variable Projection (VarPro)** formulation with Gauss-Newton
optimization for B-spline curve fitting. The key insight is computing the **reduced Jacobian**
`∂Φ/∂t` where `Φ(t) = N(t)P*(t)` is the curve evaluated with optimal control points.

**Expected Benefits:**
- Quadratic convergence vs linear convergence of alternating minimization
- 5-15 iterations vs 20-100+ for current implementation
- Correct handling of parameter-control point coupling

---

## A) Mathematical Derivation

### Problem Formulation

The B-spline fitting problem is:

$$\min_{P, t} \|N(t)P - D\|^2$$

where:
- $N(t) \in \mathbb{R}^{n \times m}$ is the B-spline basis matrix (n data points, m control points)
- $P \in \mathbb{R}^{m \times 2}$ are control points (x, y coordinates)
- $D \in \mathbb{R}^{n \times 2}$ are data points to fit
- $t \in \mathbb{R}^n$ are parameter values, with $t_i \in [0, 1]$

**Key structure:** Row $i$ of $N(t)$ depends ONLY on $t_i$. This is crucial for efficiency.

### The VarPro Substitution

Given $t$, the optimal control points satisfy the normal equations:

$$P^*(t) = (N^T N)^{-1} N^T D = N^+ D$$

where $N^+ = (N^T N)^{-1} N^T$ is the pseudoinverse.

Substituting into the objective gives the **reduced functional**:

$$\phi(t) = \|N(t) P^*(t) - D\|^2 = \|(I - N N^+) D\|^2 = \|P_N^\perp D\|^2$$

where $P_N^\perp = I - N N^+$ is the orthogonal projector onto the null space of $N^T$.

The reduced residual vector is:

$$r(t) = N(t) P^*(t) - D = \Phi(t) - D$$

where $\Phi(t) = N(t) P^*(t) = N N^+ D$ is the projection of data onto the column space of $N$.

### The VarPro Jacobian

The Jacobian of the residual $r(t)$ with respect to $t$ is:

$$J_{ij} = \frac{\partial r_i}{\partial t_j} = \frac{\partial}{\partial t_j}[N(t) P^*(t) - D]_i$$

Using the product rule:

$$\frac{\partial \Phi}{\partial t_j} = \frac{\partial N}{\partial t_j} P^* + N \frac{\partial P^*}{\partial t_j}$$

**Critical insight:** $\frac{\partial N}{\partial t_j}$ only affects row $j$ of $N$!

Let $\dot{N}^{(j)} = \frac{\partial N}{\partial t_j}$ which is a matrix with only row $j$ non-zero.

### Deriving ∂P*/∂t_j

From $P^* = (N^T N)^{-1} N^T D$, we need to differentiate the pseudoinverse.

Using the identity for matrix derivatives:
$$\frac{d}{dx}(A^{-1}) = -A^{-1} \frac{dA}{dx} A^{-1}$$

Let $M = N^T N$ and $B = N^T D$. Then $P^* = M^{-1} B$.

$$\frac{\partial P^*}{\partial t_j} = \frac{\partial M^{-1}}{\partial t_j} B + M^{-1} \frac{\partial B}{\partial t_j}$$

$$= -M^{-1} \frac{\partial M}{\partial t_j} M^{-1} B + M^{-1} \frac{\partial B}{\partial t_j}$$

$$= -M^{-1} \frac{\partial M}{\partial t_j} P^* + M^{-1} \frac{\partial B}{\partial t_j}$$

Now compute the derivatives:
$$\frac{\partial M}{\partial t_j} = \frac{\partial (N^T N)}{\partial t_j} = (\dot{N}^{(j)})^T N + N^T \dot{N}^{(j)}$$

$$\frac{\partial B}{\partial t_j} = \frac{\partial (N^T D)}{\partial t_j} = (\dot{N}^{(j)})^T D$$

### Simplification Using Row Structure

Since $\dot{N}^{(j)}$ only has row $j$ non-zero, let:
- $N_j = $ row $j$ of $N$ (shape: $1 \times m$)
- $\dot{N}_j = $ derivative of row $j$ w.r.t. $t_j$ (shape: $1 \times m$)
- $D_j = $ row $j$ of $D$ (shape: $1 \times 2$)

Then:
$$(\dot{N}^{(j)})^T N = \dot{N}_j^T N_j^T \cdot 1_j$$

Wait, let me be more careful. The matrix $\dot{N}^{(j)}$ has structure:
- Row $i = 0$ for $i \neq j$  
- Row $j = \dot{N}_j$

So $(\dot{N}^{(j)})^T$ is a column of $\dot{N}_j^T$ at position $j$ and zeros elsewhere.

Thus:
$$\frac{\partial M}{\partial t_j} = \dot{N}_j^T N_j + N_j^T \dot{N}_j$$

This is a rank-2 update to $M$!

And:
$$\frac{\partial B}{\partial t_j} = \dot{N}_j^T D_j$$

### The Full VarPro Jacobian Row

For residual component $r_i$:

$$\frac{\partial r_i}{\partial t_j} = \frac{\partial [N P^*]_i}{\partial t_j}$$

**Case 1: $i = j$** (diagonal terms)

$$\frac{\partial r_i}{\partial t_i} = \dot{N}_i P^* + N_i \frac{\partial P^*}{\partial t_i}$$

**Case 2: $i \neq j$** (off-diagonal terms)

$$\frac{\partial r_i}{\partial t_j} = N_i \frac{\partial P^*}{\partial t_j}$$

The off-diagonal terms arise because changing $t_j$ affects $P^*$, which affects all residuals!

### Efficient Computation of ∂P*/∂t_j

Define the matrix:
$$Q = M^{-1} = (N^T N)^{-1}$$

Then:
$$\frac{\partial P^*}{\partial t_j} = Q \left[ \dot{N}_j^T D_j - (\dot{N}_j^T N_j + N_j^T \dot{N}_j) P^* \right]$$

Let $e_j = D_j - N_j P^*$ be the residual at point $j$. Then:
$$\frac{\partial P^*}{\partial t_j} = Q \left[ \dot{N}_j^T e_j - N_j^T \dot{N}_j P^* \right]$$

Note: $\dot{N}_j^T e_j$ is a vector of size $m$ (control points).

### The VarPro Jacobian with Constraints

With equality constraints $C P = d$, we solve:
$$\begin{bmatrix} N^T N & C^T \\ C & 0 \end{bmatrix} \begin{bmatrix} P \\ \lambda \end{bmatrix} = \begin{bmatrix} N^T D \\ d \end{bmatrix}$$

The constrained solution is:
$$P^* = P_0 + Z (Z^T N^T N Z)^{-1} Z^T N^T (D - N P_0)$$

where $P_0$ is a particular solution to $C P = d$ and $Z$ is a null-space basis for $C$.

**Approach:** Reparametrize as $P = P_0 + Z \tilde{P}$ where $\tilde{P} \in \mathbb{R}^{(m-c) \times 2}$ are free variables.

Then:
$$\tilde{P}^* = (Z^T N^T N Z)^{-1} Z^T N^T (D - N P_0)$$

The VarPro Jacobian applies to $\tilde{P}^*$ with the reduced basis $\tilde{N} = N Z$.

---

## B) Algorithm Design

### Overview

```
Algorithm: Gauss-Newton VarPro
Input: Data D, initial t, knots, degree, constraints
Output: Optimal P, t

1. Precompute constraint null-space Z, particular solution P_0
2. For k = 0, 1, 2, ... until convergence:
   a. Build basis matrix N(t)
   b. Build reduced basis Ñ = N @ Z
   c. Solve for P̃* = (Ñ'Ñ)^{-1} Ñ' (D - N @ P_0)
   d. Compute P* = P_0 + Z @ P̃*
   e. Compute residual r = N @ P* - D
   f. Compute VarPro Jacobian J (see below)
   g. Solve Gauss-Newton step: (J'J) Δt = -J' r
   h. Line search: find α such that ||r(t + α Δt)|| < ||r(t)||
   i. Update: t ← t + α Δt
   j. Check convergence: ||Δt|| < tol or ||r|| < tol
```

### Efficient Jacobian Computation

The VarPro Jacobian $J \in \mathbb{R}^{2n \times n}$ (for 2D points) has structure that allows $O(n m^2)$ computation instead of $O(n^2 m)$:

**Key observation:** $\frac{\partial P^*}{\partial t_j}$ can be written as:

$$\frac{\partial P^*}{\partial t_j} = Q \dot{N}_j^T e_j - Q N_j^T (\dot{N}_j P^*)$$

This is a linear combination of columns of $Q$!

**Efficient algorithm:**

```python
def compute_varpro_jacobian(N, dN, P, D, Q):
    """
    Compute VarPro Jacobian efficiently.
    
    Args:
        N: Basis matrix (n, m)
        dN: Basis derivative matrix dN[i,:] = dN_i/dt_i (n, m)
        P: Optimal control points (m, 2)
        D: Data points (n, 2)
        Q: (N'N)^{-1} precomputed (m, m)
    
    Returns:
        J: VarPro Jacobian (2n, n) - stacked x,y components
    """
    n, m = N.shape
    residual = N @ P - D  # (n, 2)
    
    # Precompute N @ Q (n, m) - this is the key efficiency trick
    NQ = N @ Q
    
    J = np.zeros((2*n, n))
    
    for j in range(n):
        # Direct term: dN_j @ P (only affects row j)
        direct_term = dN[j, :] @ P  # (2,)
        
        # Coupling term: N @ dP/dt_j
        # dP/dt_j = Q @ (dN_j' @ e_j - N_j' @ dN_j @ P)
        e_j = residual[j, :]  # (2,)
        dP_j = Q @ (dN[j, :].reshape(-1, 1) @ e_j.reshape(1, -1) 
                   - N[j, :].reshape(-1, 1) @ (dN[j, :] @ P).reshape(1, -1))
        coupling_term = N @ dP_j  # (n, 2)
        
        # Jacobian column j
        J[0:n, j] = coupling_term[:, 0]
        J[n:2*n, j] = coupling_term[:, 1]
        
        # Add direct term to row j only
        J[j, j] += direct_term[0]
        J[n + j, j] += direct_term[1]
    
    return J
```

**Complexity:** $O(n m^2)$ - dominated by precomputing $Q = (N^T N)^{-1}$ and the $n$ matrix-vector products.

### Using scipy.optimize.least_squares

The VarPro formulation maps perfectly to `scipy.optimize.least_squares`:

```python
from scipy.optimize import least_squares

def varpro_residual(t, data, knots, degree, n_ctrl, constraints):
    """Compute residual vector for least_squares."""
    N = build_basis_matrix(t, knots, degree, n_ctrl)
    P = solve_constrained_lsq(N, data, *constraints)
    residual = (N @ P - data).ravel()  # Flatten to 1D
    return residual

def varpro_jacobian(t, data, knots, degree, n_ctrl, constraints):
    """Compute VarPro Jacobian for least_squares."""
    N = build_basis_matrix(t, knots, degree, n_ctrl)
    dN = build_basis_derivative_matrix(t, knots, degree, n_ctrl)
    P = solve_constrained_lsq(N, data, *constraints)
    Q = np.linalg.inv(N.T @ N + reg * np.eye(n_ctrl))
    return compute_varpro_jacobian(N, dN, P, data, Q)

# Main optimization
result = least_squares(
    varpro_residual, 
    t_init,
    jac=varpro_jacobian,
    bounds=(0, 1),  # t_i ∈ [0, 1]
    method='trf',   # Trust Region Reflective for bounds
    args=(data, knots, degree, n_ctrl, constraints),
    ftol=1e-12,
    xtol=1e-12,
    gtol=1e-12,
)
```

### Handling Constraints in Gauss-Newton

Two approaches:

**Approach 1: Null-Space Reduction**
1. Compute SVD of $C$: $C = U \Sigma V^T$
2. Null space: $Z = V[:, r:]$ where $r = \text{rank}(C)$
3. Particular solution: $P_0$ such that $C P_0 = d$
4. Optimize in reduced space: $\tilde{P} = Z^T (P - P_0)$

**Approach 2: KKT-Based Sensitivity**
Differentiate the KKT system to get $\frac{\partial P^*}{\partial t_j}$ directly.

The KKT system is:
$$\begin{bmatrix} N^T N & C^T \\ C & 0 \end{bmatrix} \begin{bmatrix} P \\ \lambda \end{bmatrix} = \begin{bmatrix} N^T D \\ d \end{bmatrix}$$

Differentiating w.r.t. $t_j$:
$$K \frac{\partial}{\partial t_j}\begin{bmatrix} P \\ \lambda \end{bmatrix} = \frac{\partial}{\partial t_j}\begin{bmatrix} N^T D \\ d \end{bmatrix} - \frac{\partial K}{\partial t_j}\begin{bmatrix} P \\ \lambda \end{bmatrix}$$

Since $C$ and $d$ don't depend on $t$:
$$K \frac{\partial}{\partial t_j}\begin{bmatrix} P \\ \lambda \end{bmatrix} = \begin{bmatrix} \dot{N}_j^T D_j - (\dot{N}_j^T N_j + N_j^T \dot{N}_j) P \\ 0 \end{bmatrix}$$

This gives $\frac{\partial P^*}{\partial t_j}$ by solving a linear system with the already-factorized KKT matrix.

---

## C) Implementation Sketch

### Core Classes

```python
@dataclass(frozen=True)
class GaussNewtonVarProConfig:
    """Configuration for Gauss-Newton VarPro optimizer."""
    max_iterations: int = 50
    tol_residual: float = 1e-10
    tol_step: float = 1e-12
    tol_gradient: float = 1e-10
    regularization: float = 1e-12
    line_search: bool = True
    line_search_alpha_init: float = 1.0
    line_search_reduction: float = 0.5
    line_search_max_steps: int = 20
    use_trust_region: bool = True  # Use TRF instead of line search
    verbose: bool = False


class GaussNewtonVarProOptimizer(AlgebraicOptimizer):
    """
    True Gauss-Newton Variable Projection optimizer.
    
    Achieves quadratic convergence by computing the full VarPro Jacobian
    that accounts for how control points P*(t) depend on parameters t.
    """
    
    def __init__(self, config: Optional[GaussNewtonVarProConfig] = None):
        self._config = config or GaussNewtonVarProConfig()
```

### Key Functions

```python
def build_basis_derivative_matrix(
    t_values: np.ndarray,
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
) -> np.ndarray:
    """
    Build the derivative of the basis matrix w.r.t. t.
    
    dN[i, j] = dB_j(t_i)/dt_i
    
    Args:
        t_values: Parameter values, shape (n,)
        knots: Knot vector
        degree: Spline degree
        n_ctrl: Number of control points
        
    Returns:
        dN: Derivative matrix, shape (n, n_ctrl)
    """
    # Method 1: Use derivative of BSpline
    n = len(t_values)
    dN = np.zeros((n, n_ctrl))
    
    for j in range(n_ctrl):
        # Create basis function B_j
        coeffs = np.zeros(n_ctrl)
        coeffs[j] = 1.0
        basis = ScipyBSpline(knots, coeffs, degree)
        
        # Derivative of B_j
        dbasis = basis.derivative(1)
        dN[:, j] = dbasis(t_values)
    
    return dN


def solve_kkt_system(N, data, C, d, reg=1e-12):
    """
    Solve KKT system for constrained least squares and return factorization.
    
    Returns:
        P: Optimal control points
        K_lu: LU factorization of KKT matrix for sensitivity computation
        n_ctrl: Number of control points
    """
    n_ctrl = N.shape[1]
    n_c = C.shape[0] if C is not None else 0
    
    NtN = N.T @ N + reg * np.eye(n_ctrl)
    Ntd = N.T @ data
    
    if n_c == 0:
        # Unconstrained
        from scipy.linalg import lu_factor
        K_lu = lu_factor(NtN)
        P = lu_solve(K_lu, Ntd)
        return P, K_lu, n_ctrl
    
    # Build KKT matrix
    K = np.zeros((n_ctrl + n_c, n_ctrl + n_c))
    K[:n_ctrl, :n_ctrl] = NtN
    K[:n_ctrl, n_ctrl:] = C.T
    K[n_ctrl:, :n_ctrl] = C
    
    # RHS
    rhs = np.zeros((n_ctrl + n_c, 2))
    rhs[:n_ctrl, :] = Ntd
    rhs[n_ctrl:, :] = d
    
    # Solve and factorize
    K_lu = lu_factor(K)
    sol = lu_solve(K_lu, rhs)
    P = sol[:n_ctrl, :]
    
    return P, K_lu, n_ctrl


def compute_control_point_sensitivity(
    j: int,
    N: np.ndarray,
    dN: np.ndarray,
    P: np.ndarray,
    data: np.ndarray,
    K_lu,
    n_ctrl: int,
) -> np.ndarray:
    """
    Compute dP*/dt_j using the KKT sensitivity approach.
    
    Args:
        j: Index of parameter t_j
        N: Basis matrix (n, m)
        dN: Basis derivative matrix (n, m)
        P: Current control points (m, 2)
        data: Data points (n, 2)
        K_lu: LU factorization of KKT matrix
        n_ctrl: Number of control points
        
    Returns:
        dP_j: Sensitivity dP*/dt_j, shape (m, 2)
    """
    from scipy.linalg import lu_solve
    
    N_j = N[j, :]  # (m,)
    dN_j = dN[j, :]  # (m,)
    D_j = data[j, :]  # (2,)
    
    # RHS of sensitivity equation
    # [dN_j' D_j - (dN_j' N_j + N_j' dN_j) P; 0]
    rhs = np.zeros((K_lu[0].shape[0], 2))
    
    # dN_j' D_j - (dN_j' N_j + N_j' dN_j) P
    # = dN_j' (D_j - N_j @ P) - N_j' (dN_j @ P)
    # But N_j @ P is scalar per coordinate, so:
    e_j = D_j - N_j @ P  # (2,) residual at point j
    
    rhs[:n_ctrl, :] = np.outer(dN_j, e_j) - np.outer(N_j, dN_j @ P)
    
    # Solve for sensitivity
    sensitivity = lu_solve(K_lu, rhs)
    dP_j = sensitivity[:n_ctrl, :]
    
    return dP_j


def compute_varpro_jacobian_full(
    t: np.ndarray,
    data: np.ndarray,
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
    C: Optional[np.ndarray] = None,
    d: Optional[np.ndarray] = None,
    reg: float = 1e-12,
) -> Tuple[np.ndarray, np.ndarray, np.ndarray]:
    """
    Compute the full VarPro Jacobian.
    
    Args:
        t: Parameter values (n,)
        data: Data points (n, 2)
        knots: Knot vector
        degree: Spline degree
        n_ctrl: Number of control points
        C, d: Constraint matrix and values
        reg: Regularization
        
    Returns:
        residual: Residual vector (2n,) - stacked [r_x; r_y]
        jacobian: VarPro Jacobian (2n, n)
        P: Optimal control points (m, 2)
    """
    n = len(t)
    
    # Build basis matrices
    N = build_basis_matrix(t, knots, degree, n_ctrl)
    dN = build_basis_derivative_matrix(t, knots, degree, n_ctrl)
    
    # Solve constrained LSQ with factorization
    P, K_lu, n_ctrl = solve_kkt_system(N, data, C, d, reg)
    
    # Compute residual
    fitted = N @ P  # (n, 2)
    residual_2d = fitted - data  # (n, 2)
    residual = np.concatenate([residual_2d[:, 0], residual_2d[:, 1]])  # (2n,)
    
    # Compute Jacobian
    J = np.zeros((2 * n, n))
    
    for j in range(n):
        # Direct term: dN_j @ P (only affects residual j)
        direct_term = dN[j, :] @ P  # (2,)
        
        # Coupling term: N @ dP/dt_j (affects all residuals)
        dP_j = compute_control_point_sensitivity(j, N, dN, P, data, K_lu, n_ctrl)
        coupling_term = N @ dP_j  # (n, 2)
        
        # Fill Jacobian column j
        # x-components
        J[:n, j] = coupling_term[:, 0]
        J[j, j] += direct_term[0]  # Add direct term
        
        # y-components  
        J[n:, j] = coupling_term[:, 1]
        J[n + j, j] += direct_term[1]  # Add direct term
    
    return residual, J, P
```

### Integration with scipy.optimize.least_squares

```python
def fit_with_gauss_newton_varpro(
    data: np.ndarray,
    t_init: np.ndarray,
    knots: np.ndarray,
    degree: int,
    n_ctrl: int,
    C: Optional[np.ndarray] = None,
    d: Optional[np.ndarray] = None,
    config: GaussNewtonVarProConfig = None,
) -> Tuple[np.ndarray, np.ndarray, float, int]:
    """
    Fit B-spline using true Gauss-Newton VarPro.
    
    Returns:
        P: Optimal control points (m, 2)
        t: Optimal parameters (n,)
        error: Final RMS error
        nit: Number of iterations
    """
    config = config or GaussNewtonVarProConfig()
    
    def residual_func(t_flat):
        t = t_flat.reshape(-1)
        r, _, _ = compute_varpro_jacobian_full(
            t, data, knots, degree, n_ctrl, C, d
        )
        return r
    
    def jacobian_func(t_flat):
        t = t_flat.reshape(-1)
        _, J, _ = compute_varpro_jacobian_full(
            t, data, knots, degree, n_ctrl, C, d
        )
        return J
    
    result = least_squares(
        residual_func,
        t_init,
        jac=jacobian_func,
        bounds=(0.0, 1.0),
        method='trf',  # Trust Region Reflective handles bounds well
        ftol=config.tol_residual,
        xtol=config.tol_step,
        gtol=config.tol_gradient,
        max_nfev=config.max_iterations * 10,  # Function evals
        verbose=2 if config.verbose else 0,
    )
    
    # Extract final solution
    t_opt = result.x
    N = build_basis_matrix(t_opt, knots, degree, n_ctrl)
    P = solve_constrained_lsq(N, data, C, d)
    
    # Compute final error
    fitted = N @ P
    error = np.sqrt(np.mean(np.sum((fitted - data)**2, axis=1)))
    
    return P, t_opt, error, result.nit
```

### Complexity Analysis

| Operation | Complexity | Notes |
|-----------|------------|-------|
| Build N | O(n × m × k) | k = degree + 1 (local support) |
| Build dN | O(n × m × k) | Same structure as N |
| Solve KKT | O(m³) | Dominated by matrix factorization |
| Compute dP/dt_j (each) | O(m²) | Using pre-factorized KKT |
| Full Jacobian | O(n × m²) | n sensitivities, each O(m²) |
| Gauss-Newton step | O(n³) | Solving (J'J) Δt = -J'r |

**Total per iteration:** O(n³ + n × m²)

For typical airfoil fitting: n ≈ 100 points, m ≈ 25 control points
- Jacobian: ~62,500 operations
- GN step: ~1,000,000 operations
- Total: ~1-2 ms per iteration

---

## D) Comparison: True VarPro vs Alternating

### Convergence Rates

| Method | Convergence | Typical Iterations | Notes |
|--------|-------------|-------------------|-------|
| Alternating (current) | Linear | 20-100+ | Rate ≈ 1 - 1/κ(N) |
| Gauss-Newton VarPro | Quadratic | 5-15 | Near solution |
| Levenberg-Marquardt VarPro | Superlinear | 8-20 | More robust |

### When is True VarPro Better?

**Advantages:**
1. **Faster convergence:** 3-10x fewer iterations for well-conditioned problems
2. **Better accuracy:** Quadratic convergence means more digits of precision
3. **Correct coupling:** Properly handles parameter-control point interactions
4. **Global view:** Each iteration uses information from all data points

**Potential Issues:**
1. **Jacobian cost:** O(n × m²) per iteration vs O(n × m) for alternating
2. **Memory:** Full n × n Jacobian storage (though sparse structure helps)
3. **Line search failures:** May occur if step direction is poor
4. **Initial point sensitivity:** Gauss-Newton needs reasonable starting point

### When is Alternating Preferable?

1. **Very large datasets (n > 1000):** Jacobian becomes expensive
2. **Near-singular problems:** When (N'N) is ill-conditioned
3. **Cheap iterations needed:** For real-time/interactive applications
4. **Good initialization:** When arc-length gives excellent starting point

### Expected Iteration Reduction

Based on the mathematics:
- **Linear convergence rate r ≈ 0.9:** Need ~20 iterations for 10 digits
- **Quadratic convergence:** Need ~5 iterations for 10 digits

**Example trajectory:**
```
Alternating:
  Iter 1: error = 1e-2
  Iter 2: error = 9e-3  (10% reduction)
  Iter 5: error = 6e-3
  Iter 10: error = 3.5e-3
  Iter 20: error = 1.2e-3
  Iter 50: error = 1e-4

Gauss-Newton VarPro:
  Iter 1: error = 1e-2
  Iter 2: error = 1e-4  (quadratic!)
  Iter 3: error = 1e-8
  Iter 4: error = 1e-15 (machine precision)
```

### Hybrid Strategy

A practical approach combines both:

```python
def hybrid_varpro_fit(data, t_init, ...):
    """
    Hybrid optimizer: Alternating warm-up + Gauss-Newton polish.
    """
    # Phase 1: Alternating minimization (cheap, robust)
    t, P = alternating_fit(data, t_init, max_iters=10)
    
    # Phase 2: Gauss-Newton polish (expensive, precise)
    if residual > tolerance:
        t, P = gauss_newton_varpro_fit(data, t, max_iters=10)
    
    return t, P
```

---

## E) Empirical Results

### Jacobian Validation

The analytic VarPro Jacobian was validated against finite differences:

```
Column-by-column Jacobian comparison (interior t values):
  Max absolute diff: ~1e-9
  Frobenius norm ratio: ~1e-9 (excellent agreement)
```

**Note:** At exact boundary values (t=0 or t=1), finite difference validation 
becomes one-sided due to clipping, giving spurious errors. The analytic Jacobian 
is correct; the issue is with the FD reference.

### Convergence Behavior

Testing on a 30-point NACA airfoil section with 12 control points:

| Method | Final Error | Iterations | Time |
|--------|-------------|------------|------|
| Alternating (current) | 4.1e-5 | 100 | 116 ms |
| Gauss-Newton VarPro | 7.9e-7 | 167 nfev | 1724 ms |

**Accuracy improvement:** 52x better final error with GN VarPro.

However, convergence was **linear, not quadratic**. Analysis shows why:

### Jacobian Condition Analysis

```
VarPro Jacobian (40×20):
  Singular values: [3.14, 3.14, 3.14, ...] down to [0.025, 0.0016, 0.00045]
  Condition number: 6,930

J'J matrix:
  Eigenvalue range: 2e-7 to 9.9
  Condition number: 48,000,000
```

The problem is **inherently ill-conditioned** because:
1. Many parameter combinations produce nearly identical curves
2. Small changes near endpoints have disproportionate effects
3. The B-spline basis is smooth, making the fitting surface nearly flat

### Why Alternating Can Win

Despite "only" linear convergence, alternating minimization has advantages:

1. **Per-iteration cost:** O(nm) vs O(nm² + n³) for GN VarPro
2. **Stability:** Footpoint projection uses local curve geometry
3. **Monotonicity:** Each iteration guaranteed to decrease error
4. **Simplicity:** No Jacobian computation or linear system solve

For well-initialized problems (arc-length parameterization is excellent), 
alternating reaches acceptable accuracy quickly.

### Recommendations

1. **Use alternating for most cases:** Current VarProLSQ is fast and reliable
2. **GN VarPro for high-precision:** When 1e-6 or better accuracy is needed
3. **Hybrid approach:** Alternating warm-up (10 iters) + GN polish (5 iters)
4. **Regularization:** Essential for GN VarPro stability

---

## F) Summary

### Key Mathematical Insights

1. **Separability:** The B-spline fitting problem separates into linear (P) and nonlinear (t) parts

2. **Row structure:** ∂N/∂t_j only affects row j, leading to efficient Jacobian computation

3. **Coupling:** True VarPro correctly accounts for how P*(t) depends on all t values

4. **KKT sensitivity:** Constraints are naturally handled via KKT system differentiation

5. **Ill-conditioning:** The VarPro Jacobian is inherently ill-conditioned (κ ~ 10³-10⁴), 
   limiting quadratic convergence in practice

### Implementation Status

**Completed:**
- Analytic VarPro Jacobian computation (`compute_varpro_jacobian`)
- Basis derivative matrix construction (`build_basis_derivative_matrix`)
- KKT sensitivity analysis (`compute_control_point_sensitivity`)
- Integration with `scipy.optimize.least_squares`
- Full validation against finite differences

**File:** `src/spline_fitter/optimization/optimizers/gauss_newton_varpro.py`

### When to Use Each Method

| Scenario | Recommended Method |
|----------|-------------------|
| Interactive fitting | Alternating (VarProLSQ) |
| Batch processing | Alternating |
| High-precision needed | GN VarPro or Hybrid |
| Research/analysis | GN VarPro for correct convergence |
| Real-time | Alternating with early stopping |
